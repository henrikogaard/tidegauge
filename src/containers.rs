//! Docker / OrbStack / Colima container inspection, stopping, and safe cache
//! pruning. Uses absolute trusted CLI locations with strict timeouts and never
//! launches a stopped daemon on its own.

use crate::cleanup::{Candidate, Category, Method, Tier, ToolAction};
use crate::locale::text as l;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub ports: String,
    pub cpu: Option<String>,
    pub mem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DiskUsage {
    pub images_bytes: u64,
    pub images_reclaimable: u64,
    pub containers_bytes: u64,
    pub containers_reclaimable: u64,
    pub volumes_bytes: u64,
    pub build_cache_bytes: u64,
    pub build_cache_reclaimable: u64,
}

impl DiskUsage {
    pub fn total_reclaimable(&self) -> u64 {
        self.images_reclaimable
            .saturating_add(self.containers_reclaimable)
            .saturating_add(self.build_cache_reclaimable)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ContainerSnapshot {
    pub available: bool,
    pub runtime: String,
    pub running: Vec<Container>,
    pub disk: Option<DiskUsage>,
    pub error: Option<String>,
}

/// Locate a trusted `docker` executable without searching arbitrary user PATHs.
pub fn docker_bin() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/docker"),
        PathBuf::from("/usr/local/bin/docker"),
        PathBuf::from("/Applications/OrbStack.app/Contents/MacOS/bin/docker"),
        PathBuf::from("/Applications/Docker.app/Contents/Resources/bin/docker"),
    ];
    if let Some(home) = crate::cleanup::gate::home() {
        candidates.insert(0, home.join(".orbstack/bin/docker"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn run_docker(args: &[&str], timeout_secs: u64) -> Option<String> {
    let bin = docker_bin()?;
    let mut c = std::process::Command::new(bin);
    c.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .current_dir("/");
    let out = crate::packages::run_command(c, Duration::from_secs(timeout_secs)).ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn runtime_name() -> String {
    if let Some(ctx) = run_docker(&["context", "show"], 2) {
        let low = ctx.trim().to_ascii_lowercase();
        if low.contains("orbstack") {
            return "OrbStack".into();
        }
        if low.contains("colima") {
            return "Colima".into();
        }
        if low.contains("rancher") {
            return "Rancher Desktop".into();
        }
    }
    if crate::cleanup::gate::home().is_some_and(|h| h.join(".orbstack/run/docker.sock").exists()) {
        return "OrbStack".into();
    }
    "Docker".into()
}

/// Parse Docker human-readable size strings such as `"1.42GB"`, `"512MB"`,
/// `"128kB"`, `"4.2GiB"`, `"1.2GB (45%)"`, or `"0B"` into bytes.
pub fn parse_size(raw: &str) -> u64 {
    let token = raw.split_whitespace().next().unwrap_or("").trim();
    if token.is_empty() {
        return 0;
    }
    let split = token
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(token.len());
    let num: f64 = token[..split].parse().unwrap_or(0.0);
    if !num.is_finite() || num <= 0.0 {
        return 0;
    }
    let unit = token[split..].trim();
    let mult: f64 = match unit {
        "B" | "" => 1.0,
        "kB" | "KB" => 1_000.0,
        "KiB" => 1_024.0,
        "MB" => 1_000_000.0,
        "MiB" => 1_048_576.0,
        "GB" => 1_000_000_000.0,
        "GiB" => 1_073_741_824.0,
        "TB" => 1_000_000_000_000.0,
        "TiB" => 1_099_511_627_776.0,
        _ => 1.0,
    };
    (num * mult).round().max(0.0) as u64
}

pub fn parse_ps_json(stdout: &str) -> Vec<Container> {
    let mut out = Vec::new();
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(id) = v["ID"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let name = v["Names"].as_str().unwrap_or(id).trim().to_string();
        let image = v["Image"].as_str().unwrap_or("").trim().to_string();
        let status = v["Status"].as_str().unwrap_or("").trim().to_string();
        let ports = v["Ports"].as_str().unwrap_or("").trim().to_string();
        out.push(Container {
            id: id.to_string(),
            name,
            image,
            status,
            ports,
            cpu: None,
            mem: None,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn parse_stats_json(stdout: &str) -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let (Some(id), Some(cpu), Some(mem)) = (
            v["ID"].as_str().map(str::trim),
            v["CPUPerc"].as_str().map(str::trim),
            v["MemUsage"].as_str().map(str::trim),
        ) {
            map.insert(id.to_string(), (cpu.to_string(), mem.to_string()));
        }
    }
    map
}

pub fn parse_df_json(stdout: &str) -> DiskUsage {
    let mut usage = DiskUsage::default();
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let kind = v["Type"].as_str().unwrap_or("");
        let size = parse_size(v["Size"].as_str().unwrap_or(""));
        let reclaimable = parse_size(v["Reclaimable"].as_str().unwrap_or(""));
        match kind {
            "Images" => {
                usage.images_bytes = size;
                usage.images_reclaimable = reclaimable;
            }
            "Containers" => {
                usage.containers_bytes = size;
                usage.containers_reclaimable = reclaimable;
            }
            "Local Volumes" => {
                usage.volumes_bytes = size;
            }
            "Build Cache" => {
                usage.build_cache_bytes = size;
                usage.build_cache_reclaimable = reclaimable;
            }
            _ => {}
        }
    }
    usage
}

/// Inspect running containers and disk usage (bounded; never starts Docker).
pub fn snapshot() -> ContainerSnapshot {
    if docker_bin().is_none() {
        return ContainerSnapshot::default();
    }
    let Some(ps_out) = run_docker(&["ps", "--format", "{{json .}}"], 4) else {
        return ContainerSnapshot::default();
    };
    let runtime = runtime_name();
    let mut running = parse_ps_json(&ps_out);
    if !running.is_empty() {
        if let Some(stats_out) = run_docker(&["stats", "--no-stream", "--format", "{{json .}}"], 5) {
            let stats = parse_stats_json(&stats_out);
            for c in &mut running {
                if let Some((cpu, mem)) = stats.get(&c.id) {
                    c.cpu = Some(cpu.clone());
                    c.mem = Some(mem.clone());
                }
            }
        }
    }
    let disk = run_docker(&["system", "df", "--format", "{{json .}}"], 4).map(|s| parse_df_json(&s));
    ContainerSnapshot {
        available: true,
        runtime,
        running,
        disk,
        error: None,
    }
}

/// Cleanup candidates for Docker/OrbStack build cache and dangling images.
pub fn cleanup_candidates() -> Vec<Candidate> {
    const MIN_BYTES: u64 = 50_000_000; // 50 MB
    let Some(df_out) = run_docker(&["system", "df", "--format", "{{json .}}"], 4) else {
        return Vec::new();
    };
    let df = parse_df_json(&df_out);
    let rt = runtime_name();
    let mut out = Vec::new();
    if df.build_cache_reclaimable >= MIN_BYTES {
        out.push(Candidate {
            id: "docker:builder-prune".into(),
            category: Category::Containers,
            title: format!("{rt} {}", l("build cache", "byggbuffer")),
            detail: l(
                "Unused build layers; recreated on your next image build.",
                "Ubrukte bygglag; opprettes på nytt ved neste bildebygg.",
            )
            .into(),
            paths: Vec::new(),
            watch: Vec::new(),
            bytes: Some(df.build_cache_reclaimable),
            last_used: None,
            tier: Tier::Safe,
            method: Method::Tool(ToolAction::DockerBuilderPrune),
            lock: None,
            state: None,
            fingerprint: Default::default(),
            note: None,
            facts: vec![("runtime", rt.clone())],
        });
    }
    if df.images_reclaimable >= MIN_BYTES {
        out.push(Candidate {
            id: "docker:image-prune".into(),
            category: Category::Containers,
            title: format!("{rt} {}", l("unused images", "ubrukte bilder")),
            detail: l(
                "Dangling images not used by any container. Re-pulled if needed.",
                "Løse bilder som ikke brukes av noen container. Lastes ned på nytt ved behov.",
            )
            .into(),
            paths: Vec::new(),
            watch: Vec::new(),
            bytes: Some(df.images_reclaimable),
            last_used: None,
            tier: Tier::Rebuild,
            method: Method::Tool(ToolAction::DockerImagePrune),
            lock: None,
            state: None,
            fingerprint: Default::default(),
            note: None,
            facts: vec![("runtime", rt)],
        });
    }
    out
}

pub fn valid_container_id(id: &str) -> bool {
    (6..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Gracefully stop one running container via `docker stop <id>`.
pub fn stop_container(id: &str) -> Result<(), String> {
    if !valid_container_id(id) {
        return Err(l("Invalid container identifier.", "Ugyldig container-ID.").into());
    }
    let Some(bin) = docker_bin() else {
        return Err(l("Docker CLI was not found.", "Fant ikke Docker-kommandolinjen.").into());
    };
    let mut c = std::process::Command::new(bin);
    c.args(["stop", id])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .current_dir("/");
    match crate::packages::run_command(c, Duration::from_secs(25)) {
        Ok(o) if o.status.success() => Ok(()),
        _ => Err(l("Could not stop the container.", "Kunne ikke stoppe containeren.").into()),
    }
}

pub fn docker_command(args: &[&str]) -> Result<std::process::Command, String> {
    let bin = docker_bin().ok_or_else(|| l("Docker CLI was not found.", "Fant ikke Docker-kommandolinjen.").to_string())?;
    let mut c = std::process::Command::new(bin);
    c.args(args);
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docker_sizes() {
        assert_eq!(parse_size("0B"), 0);
        assert_eq!(parse_size("512kB"), 512_000);
        assert_eq!(parse_size("250MB"), 250_000_000);
        assert_eq!(parse_size("1.5GB (60%)"), 1_500_000_000);
        assert_eq!(parse_size("2GiB"), 2_147_483_648);
    }

    #[test]
    fn parses_ps_stats_and_df_ndjson() {
        let ps = r#"{"ID":"a1b2c3d4e5f6","Names":"postgres-dev","Image":"postgres:16","Status":"Up 3 hours","Ports":"0.0.0.0:5432->5432/tcp"}
{"ID":"112233445566","Names":"api-local","Image":"node:22","Status":"Up 10 minutes","Ports":""}"#;
        let list = parse_ps_json(ps);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "api-local");
        assert_eq!(list[1].name, "postgres-dev");

        let stats = r#"{"ID":"a1b2c3d4e5f6","CPUPerc":"1.25%","MemUsage":"64MiB / 8GiB"}"#;
        let s = parse_stats_json(stats);
        assert_eq!(s.get("a1b2c3d4e5f6"), Some(&("1.25%".into(), "64MiB / 8GiB".into())));

        let df = r#"{"Type":"Images","Size":"4.5GB","Reclaimable":"2.1GB (46%)"}
{"Type":"Build Cache","Size":"6.2GB","Reclaimable":"5.8GB"}
{"Type":"Local Volumes","Size":"1.2GB","Reclaimable":"0B"}"#;
        let u = parse_df_json(df);
        assert_eq!(u.images_reclaimable, 2_100_000_000);
        assert_eq!(u.build_cache_reclaimable, 5_800_000_000);
        assert_eq!(u.total_reclaimable(), 7_900_000_000);
    }

    #[test]
    fn validates_container_ids_strictly() {
        assert!(valid_container_id("a1b2c3d4e5f6"));
        assert!(!valid_container_id("abc"));
        assert!(!valid_container_id("a1b2c3d4;rm -rf /"));
    }
}
