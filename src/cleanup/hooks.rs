//! Agent hooks (ideas from disk-jockey, MIT): keep agents from piling up
//! booted devices, and shut down the simulators a session left behind.
//!
//! - `tidegauge hook pre-tool [--simulators N] [--emulators N]`: a Claude
//!   Code PreToolUse hook. It denies a call that would boot one more device
//!   than the cap, and prints nothing otherwise. It never prints "allow",
//!   because that would skip the user's own permission prompts, and it
//!   never blocks on its own failure.
//! - `tidegauge hook session-start` registers the session;
//!   `tidegauge hook session-end` removes it, and when no session is left
//!   shuts down the simulators that were not booted before the first one.
//!   Emulators are not shut down: killing a qemu process from here could
//!   lose an unsaved AVD state, so they are only counted.

use super::pressure::{parse_simctl_booted, Simulator};
use crate::locale::text as l;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{IsTerminal, Read};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SWAP_LIMIT: u64 = 2_000_000_000;
const STALE_SECS: u64 = 24 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Simulator,
    Emulator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub simulators: usize,
    pub emulators: usize,
}

impl Default for Caps {
    fn default() -> Self {
        Caps { simulators: 2, emulators: 1 }
    }
}

fn flag(args: &[&str], name: &str) -> Option<usize> {
    let i = args.iter().position(|a| *a == name)?;
    args.get(i + 1)?.parse().ok()
}

pub fn caps_from(args: &[&str]) -> Caps {
    let d = Caps::default();
    Caps { simulators: flag(args, "--simulators").unwrap_or(d.simulators), emulators: flag(args, "--emulators").unwrap_or(d.emulators) }
}

pub fn session_arg(args: &[&str]) -> Option<String> {
    let i = args.iter().position(|a| *a == "--session")?;
    args.get(i + 1).map(|s| s.to_string()).filter(|s| !s.is_empty())
}

/// Stdin as text, only when it is a pipe or file, and bounded in time.
fn read_stdin() -> String {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return String::new();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::stdin().lock().take(1 << 20).read_to_string(&mut s);
        let _ = tx.send(s);
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default()
}

fn session_from_json(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    v["session_id"].as_str().map(str::to_string).filter(|s| !s.is_empty())
}

// ---------- pre-tool ----------

/// Does this tool call boot a device? Decided from the text alone.
pub fn boot_kind(tool_name: &str, tool_input: &Value) -> Option<Device> {
    if tool_name == "Bash" {
        let cmd = tool_input["command"].as_str()?;
        return bash_boot(cmd);
    }
    if tool_name.contains("boot_sim") || tool_name.contains("build_run_sim") {
        return Some(Device::Simulator);
    }
    None
}

fn bash_boot(cmd: &str) -> Option<Device> {
    let words: Vec<&str> = cmd.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        let base = w.rsplit('/').next().unwrap_or(w);
        if base == "simctl" {
            // `simctl --set x boot ABC`: skip flags (and their value) up to the subcommand.
            let mut j = i + 1;
            while j < words.len() && words[j].starts_with('-') {
                j += 1;
            }
            // A flag's value may sit between the flag and the subcommand.
            for w2 in words.iter().skip(i + 1).take(4) {
                if *w2 == "boot" {
                    return Some(Device::Simulator);
                }
            }
            if words.get(j) == Some(&"boot") {
                return Some(Device::Simulator);
            }
        }
        if base == "emulator" && words.iter().skip(i + 1).any(|a| *a == "-avd" || a.starts_with('@')) {
            return Some(Device::Emulator);
        }
    }
    None
}

fn names_device(text: &str, booted: &[Simulator]) -> bool {
    booted.iter().any(|s| {
        (!s.udid.is_empty() && text.contains(&s.udid))
            || (!s.name.is_empty() && {
                let mut from = 0;
                let mut found = false;
                while let Some(p) = text[from..].find(&s.name) {
                    let start = from + p;
                    let end = start + s.name.len();
                    let before = text[..start].chars().next_back();
                    let after = text[end..].chars().next();
                    if !before.is_some_and(|c| c.is_alphanumeric()) && !after.is_some_and(|c| c.is_alphanumeric() || c == ' ') {
                        found = true;
                        break;
                    }
                    from = end;
                }
                found
            })
    })
}

/// The deny reason, or None when the call may go on (to the user's prompts).
pub fn decide(kind: Device, booted: &[Simulator], emulators: usize, caps: Caps, input_text: &str, pressure: bool) -> Option<String> {
    let mut reason = match kind {
        Device::Simulator => {
            if booted.len() < caps.simulators || names_device(input_text, booted) {
                return None;
            }
            let list = booted.iter().map(|s| format!("{} ({})", s.name, s.udid)).collect::<Vec<_>>().join(", ");
            format!(
                "{} ({} {} {}): {}. {}",
                l("Simulator cap reached", "Grensen for simulatorer er nådd"),
                booted.len(),
                l("of", "av"),
                caps.simulators,
                if list.is_empty() { "-".to_string() } else { list },
                l("Reuse one of these instead of booting another.", "Bruk en av disse i stedet for å starte en til."),
            )
        }
        Device::Emulator => {
            if emulators < caps.emulators {
                return None;
            }
            format!(
                "{} ({} {} {}). {}",
                l("Emulator cap reached", "Grensen for emulatorer er nådd"),
                emulators,
                l("of", "av"),
                caps.emulators,
                l("Reuse the running emulator instead of starting another.", "Bruk emulatoren som kjører i stedet for å starte en til."),
            )
        }
    };
    if pressure {
        reason.push(' ');
        reason.push_str(l(
            "Memory is under pressure: reuse booted devices and do not start parallel builds.",
            "Minnet er under press: bruk enhetene som allerede kjører, og ikke start parallelle bygg.",
        ));
    }
    Some(reason)
}

pub fn deny_json(reason: &str) -> String {
    json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}).to_string()
}

fn run_text(program: &str, args: &[&str], secs: u64) -> Option<String> {
    let mut c = std::process::Command::new(program);
    c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).current_dir("/");
    let out = crate::packages::run_command(c, Duration::from_secs(secs)).ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn booted_simulators() -> Option<Vec<Simulator>> {
    let t = run_text("/usr/bin/xcrun", &["simctl", "list", "devices", "booted", "-j"], 5)?;
    serde_json::from_str::<Value>(&t).ok()?;
    Some(parse_simctl_booted(&t))
}

fn emulator_count() -> usize {
    let p = super::gate::Procs::read();
    if !p.ok {
        return 0;
    }
    p.list.iter().filter(|p| p.name.starts_with("qemu-system")).count()
}

fn high_pressure() -> bool {
    crate::metrics::swap_used().unwrap_or(0) > SWAP_LIMIT
}

/// `hook pre-tool`: the line to print, if any.
pub fn pre_tool(args: &[&str], stdin: &str) -> Option<String> {
    let v: Value = serde_json::from_str(stdin).ok()?;
    let tool = v["tool_name"].as_str()?;
    let input = &v["tool_input"];
    let kind = boot_kind(tool, input)?;
    let caps = caps_from(args);
    let text = input.to_string();
    let (booted, emulators) = match kind {
        Device::Simulator => (booted_simulators()?, 0),
        Device::Emulator => (Vec::new(), emulator_count()),
    };
    decide(kind, &booted, emulators, caps, &text, high_pressure()).map(|r| deny_json(&r))
}

pub fn run_pre_tool(args: &[&str]) -> i32 {
    if let Some(line) = pre_tool(args, &read_stdin()) {
        println!("{line}");
    }
    0
}

// ---------- sessions ----------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionFile {
    pub sessions: BTreeMap<String, u64>,
    /// Simulators booted when the first session started; None when that
    /// could not be read, and then nothing is ever shut down.
    pub baseline: Option<Vec<String>>,
}

impl SessionFile {
    fn parse(text: &str) -> Self {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        SessionFile {
            sessions: v["sessions"].as_object().map(|o| o.iter().filter_map(|(k, t)| Some((k.clone(), t.as_u64()?))).collect()).unwrap_or_default(),
            baseline: v["baseline"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()),
        }
    }

    fn to_json(&self) -> String {
        json!({"sessions": self.sessions, "baseline": self.baseline}).to_string()
    }

    fn drop_stale(&mut self, now: u64) {
        self.sessions.retain(|_, t| now.saturating_sub(*t) < STALE_SECS);
    }
}

/// Register a session. `baseline_now` is read only when no session is live.
pub fn add_session(file: &mut SessionFile, id: &str, now: u64, baseline_now: impl FnOnce() -> Option<Vec<String>>) {
    file.drop_stale(now);
    if file.sessions.is_empty() {
        file.baseline = baseline_now();
    }
    file.sessions.insert(id.to_string(), now);
}

/// Remove a session; the udids to shut down when it was the last one.
pub fn end_session(file: &mut SessionFile, id: &str, now: u64, booted_now: &[String]) -> Vec<String> {
    file.drop_stale(now);
    // A session that never registered says nothing about what it booted.
    if file.sessions.remove(id).is_none() || !file.sessions.is_empty() {
        return Vec::new();
    }
    let out = file.baseline.as_deref().map(|b| to_shut_down(b, booted_now)).unwrap_or_default();
    file.baseline = None;
    out
}

pub fn to_shut_down(baseline: &[String], booted_now: &[String]) -> Vec<String> {
    booted_now.iter().filter(|u| !baseline.contains(u)).cloned().collect()
}

fn config_dir() -> PathBuf {
    directories::ProjectDirs::from("no", "ogard", "tidegauge")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join(format!("tidegauge-{}", unsafe { libc::getuid() })))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Read-modify-write the session file under an flock on `<path>.lock`.
pub fn with_file<T>(path: &Path, f: impl FnOnce(&mut SessionFile) -> T) -> Option<T> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok()?;
    }
    let mut lock_name = path.as_os_str().to_owned();
    lock_name.push(".lock");
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(PathBuf::from(lock_name)).ok()?;
    // Bounded wait: poll a non-blocking lock for up to 3 s.
    let mut got = false;
    for _ in 0..30 {
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            got = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !got {
        return None;
    }
    let mut file = SessionFile::parse(&std::fs::read_to_string(path).unwrap_or_default());
    let out = f(&mut file);
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, file.to_json()).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
    unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_UN) };
    Some(out)
}

fn session_path() -> PathBuf {
    config_dir().join("hook-sessions.json")
}

fn booted_udids() -> Option<Vec<String>> {
    booted_simulators().map(|v| v.into_iter().map(|s| s.udid).collect())
}

/// `hook session-start`: register the session. Never fails the hook.
pub fn session_start(args: &[&str]) {
    let id = session_arg(args).or_else(|| session_from_json(&read_stdin()));
    let Some(id) = id else { return };
    // Read simctl before taking the lock, so a slow simctl never makes
    // another session's hook time out unregistered.
    let booted = booted_udids();
    with_file(&session_path(), |f| add_session(f, &id, unix_now(), || booted));
}

/// The extra SessionStart line when swap is high.
pub fn memory_line() -> Option<String> {
    high_pressure().then(|| {
        l(
            "Memory is under pressure (swap over 2 GB). Reuse booted devices and avoid parallel builds.",
            "Minnet er under press (over 2 GB swap). Bruk enhetene som allerede kjører, og unngå parallelle bygg.",
        )
        .to_string()
    })
}

/// `hook session-end`: remove the session and, for the last one, shut down
/// the simulators it left booted. With `--clean-worktree`, also move verified
/// build outputs of a landed worktree to the Trash (requires the opt-in
/// `cleanup_agent_remove` setting).
pub fn session_end(args: &[&str]) {
    let stdin = read_stdin();
    let id = session_arg(args).or_else(|| session_from_json(&stdin));
    if let Some(id) = id {
        let now = unix_now();
        // Unknown booted list: forget the session, shut nothing down.
        let booted = booted_udids();
        let down = with_file(&session_path(), |f| {
            let out = end_session(f, &id, now, booted.as_deref().unwrap_or(&[]));
            if booted.is_none() { Vec::new() } else { out }
        })
        .unwrap_or_default();
        for udid in down {
            let _ = run_text("/usr/bin/xcrun", &["simctl", "shutdown", &udid], 10);
        }
    }
    if args.contains(&"--clean-worktree") {
        let _ = clean_landed_worktree_builds(args, &stdin);
    }
}

/// `hook agent-done` (for Codex `Stop` or Claude `SessionEnd` hooks): when an
/// agent finishes inside a linked worktree whose work has already landed on the
/// default branch, move its verified ignored build outputs to the Trash.
pub fn agent_done(args: &[&str]) {
    let stdin = read_stdin();
    let _ = clean_landed_worktree_builds(args, &stdin);
}

fn cwd_from(args: &[&str], stdin: &str) -> Option<PathBuf> {
    if let Some(i) = args.iter().position(|a| *a == "--cwd") {
        if let Some(p) = args.get(i + 1).filter(|s| !s.is_empty()) {
            return Some(PathBuf::from(p));
        }
    }
    let v: Value = serde_json::from_str(stdin).ok()?;
    v["cwd"].as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Nearest ancestor (or `dir` itself) that is a linked git worktree (has a `.git` file).
fn nearest_worktree(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let canon = std::fs::canonicalize(dir).ok()?;
    for anc in canon.ancestors() {
        if let Some((main, true)) = super::git::link_target(anc) {
            let main = std::fs::canonicalize(&main).unwrap_or(main);
            if super::git::is_repo_root(&main) {
                return Some((anc.to_path_buf(), main));
            }
        }
    }
    None
}

/// Move verified ignored build outputs of a landed worktree to the Trash.
/// Returns the number of folders moved, or `None` when skipped/ineligible.
pub fn clean_landed_worktree_builds(args: &[&str], stdin: &str) -> Option<usize> {
    if !crate::settings::Settings::load().cleanup_agent_remove {
        return None;
    }
    let cwd = cwd_from(args, stdin)?;
    let (wt, main) = nearest_worktree(&cwd)?;
    let home = super::gate::home()?;
    let cfg = super::ScanConfig::current();
    // Never touch a git-locked worktree or one with uncommitted/unpushed work.
    let listed = super::git::run(&main, &["worktree", "list", "--porcelain"])
        .map(|t| super::git::parse_worktree_list(&t))?;
    if listed
        .iter()
        .find(|w| std::fs::canonicalize(&w.path).ok().as_deref() == Some(wt.as_path()))
        .is_none_or(|w| w.locked)
    {
        return None;
    }
    let status = super::git::status(&wt)?;
    if !status.changed.is_empty() {
        return None;
    }
    if super::git::unpushed(&wt).is_some_and(|n| n > 0) {
        return None;
    }
    let base = super::git::base(&main)?;
    let head = super::git::head(&wt)?;
    let landed = super::git::landed(&main, &head, &base, None)?;
    // Mirror `worktrees::classify`: squash/rebase proofs (Tree/Patch) prove real
    // landed work immediately, while `Ancestor` requires the worktree not to be
    // fresh (so a newly created worktree sitting on `main` is never wiped).
    let proved_squash_or_rebase = matches!(landed, super::git::Landed::Tree | super::git::Landed::Patch);
    let last = super::worktrees::last_used(&wt, super::git::last_commit(&wt));
    let recent = last.is_none_or(|t| super::now() - t < cfg.active_days as i64 * 86_400);
    if !proved_squash_or_rebase && !(landed == super::git::Landed::Ancestor && !recent) {
        return None;
    }
    let my_pid = std::process::id() as i32;
    let mut procs = super::gate::Procs::read();
    if !procs.ok {
        return None;
    }
    // Exclude this hook process itself, any shell/helper wrappers (`sh -c`),
    // and the invoking parent process — matched by `(pid, name)` so PID reuse
    // cannot bypass locks — and carry that exclusion into `remove::run_ignoring_procs`.
    let ignore_procs = hook_ignored_procs(&procs, my_pid);
    procs.list.retain(|p| !ignore_procs.iter().any(|(pid, name)| p.pid == *pid && p.name == *name));
    if procs.user_of(&wt).is_some() {
        return None;
    }
    let wt_title = wt.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let outs: Vec<super::Candidate> = super::worktrees::build_outputs_for(&wt, &wt_title, &home, &cfg.excluded, &cfg.roots, &procs, &cancel)
        .into_iter()
        .filter(|c| c.lock.is_none())
        .collect();
    let outs: Vec<super::Candidate> = super::without_nested(outs.iter().collect()).into_iter().cloned().collect();
    if outs.is_empty() {
        return Some(0);
    }
    let report = super::remove::run_ignoring_procs(outs, &cancel, &super::remove::Progress::default(), &ignore_procs);
    Some(report.removed.len())
}

/// Narrow `(pid, name)` list for the hook process itself, any intervening
/// shell/helper wrappers (`sh -c ...`), and the invoking parent (never PID <= 1).
fn hook_ignored_procs(procs: &super::gate::Procs, my_pid: i32) -> Vec<(i32, String)> {
    let mut out = Vec::new();
    let Some(mut cur) = procs.list.iter().find(|p| p.pid == my_pid) else {
        return out;
    };
    out.push((cur.pid, cur.name.clone()));
    for _ in 0..6 {
        if cur.ppid <= 1 {
            break;
        }
        let Some(parent) = procs.list.iter().find(|p| p.pid == cur.ppid && p.pid != cur.pid) else {
            break;
        };
        out.push((parent.pid, parent.name.clone()));
        if !super::gate::is_helper(&parent.name) {
            break;
        }
        cur = parent;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim(u: &str, n: &str) -> Simulator {
        Simulator { udid: u.into(), name: n.into(), runtime: "iOS 18".into() }
    }
    fn two() -> Vec<Simulator> {
        vec![sim("AAA-1", "iPhone 16"), sim("BBB-2", "iPad Pro")]
    }

    #[test]
    fn hook_ignored_procs_excludes_self_and_parent_only() {
        let p = |pid, ppid, name: &str, cwd: &str| super::super::gate::Proc {
            pid,
            ppid,
            name: name.into(),
            cwd: PathBuf::from(cwd),
            ..Default::default()
        };
        let procs = super::super::gate::Procs {
            list: vec![
                p(100, 80, "tidegauge", "/wt"),
                p(80, 50, "sh", "/wt"),
                p(50, 1, "claude", "/wt"),
                p(200, 1, "node", "/wt"),
            ],
            ok: true,
        };
        let ignored = hook_ignored_procs(&procs, 100);
        assert_eq!(
            ignored,
            vec![(100, "tidegauge".into()), (80, "sh".into()), (50, "claude".into())],
            "walks through sh wrapper to invoking agent without ignoring unrelated processes"
        );
        let mut filtered = procs.clone();
        filtered.list.retain(|pr| !ignored.iter().any(|(pid, name)| pr.pid == *pid && pr.name == *name));
        assert_eq!(filtered.user_of(Path::new("/wt")).as_deref(), Some("node"), "unrelated process in worktree still blocks");
    }

    #[test]
    fn names_device_handles_empty_simulator_fields_without_looping() {
        let bad = vec![sim("", "")];
        assert!(!names_device("xcrun simctl boot CCC", &bad));
        assert!(!names_device(r#"{"device":"iPhone"}"#, &bad));
    }

    #[test]
    fn unrelated_bash_is_no_boot() {
        assert_eq!(boot_kind("Bash", &json!({"command": "cargo test && xcrun simctl list devices"})), None);
        assert_eq!(boot_kind("Bash", &json!({"command": "xcrun simctl shutdown ABC"})), None);
        assert_eq!(boot_kind("Read", &json!({"file_path": "/x"})), None);
    }

    #[test]
    fn detects_simulator_emulator_and_mcp() {
        assert_eq!(boot_kind("Bash", &json!({"command": "xcrun simctl boot ABC"})), Some(Device::Simulator));
        assert_eq!(boot_kind("Bash", &json!({"command": "xcrun   simctl  --set /tmp/x boot ABC"})), Some(Device::Simulator));
        assert_eq!(boot_kind("Bash", &json!({"command": "emulator -avd Pixel_8"})), Some(Device::Emulator));
        assert_eq!(boot_kind("Bash", &json!({"command": "~/Library/Android/sdk/emulator/emulator @Pixel_8 -no-window"})), Some(Device::Emulator));
        assert_eq!(boot_kind("Bash", &json!({"command": "emulator -list-avds"})), None);
        assert_eq!(boot_kind("mcp__xcode__boot_sim", &json!({})), Some(Device::Simulator));
        assert_eq!(boot_kind("mcp__x__build_run_sim", &json!({})), Some(Device::Simulator));
    }

    #[test]
    fn malformed_input_prints_nothing() {
        let a: [&str; 0] = [];
        assert_eq!(pre_tool(&a, "not json"), None);
        assert_eq!(pre_tool(&a, "{}"), None);
        assert_eq!(pre_tool(&a, r#"{"tool_name":"Bash","tool_input":{"command":"ls"}}"#), None);
    }

    #[test]
    fn denies_at_cap_and_lists_devices() {
        let r = decide(Device::Simulator, &two(), 0, Caps::default(), r#"{"command":"xcrun simctl boot CCC"}"#, false).unwrap();
        assert!(r.contains("iPhone 16 (AAA-1)") && r.contains("iPad Pro (BBB-2)"));
        let j: Value = serde_json::from_str(&deny_json(&r)).unwrap();
        assert_eq!(j["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(j["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    }

    #[test]
    fn allows_already_booted_and_under_cap() {
        assert_eq!(decide(Device::Simulator, &two(), 0, Caps::default(), "xcrun simctl boot AAA-1", false), None);
        assert_eq!(decide(Device::Simulator, &two(), 0, Caps::default(), r#"{"device":"iPad Pro"}"#, false), None);
        assert!(decide(Device::Simulator, &two(), 0, Caps::default(), r#"{"device":"iPad Pro Max"}"#, false).is_some());
        assert_eq!(decide(Device::Simulator, &two()[..1], 0, Caps::default(), "simctl boot CCC", false), None);
        assert_eq!(decide(Device::Simulator, &two(), 0, Caps { simulators: 3, emulators: 1 }, "simctl boot CCC", false), None);
    }

    #[test]
    fn emulator_cap_and_pressure() {
        assert!(decide(Device::Emulator, &[], 1, Caps::default(), "emulator -avd X", false).is_some());
        assert_eq!(decide(Device::Emulator, &[], 0, Caps::default(), "emulator -avd X", false), None);
        let plain = decide(Device::Simulator, &two(), 0, Caps::default(), "x", false).unwrap();
        let hot = decide(Device::Simulator, &two(), 0, Caps::default(), "x", true).unwrap();
        assert!(hot.len() > plain.len() && hot.starts_with(&plain));
    }

    #[test]
    fn caps_parse() {
        assert_eq!(caps_from(&["--simulators", "4", "--emulators", "0"]), Caps { simulators: 4, emulators: 0 });
        assert_eq!(caps_from(&["--simulators", "x"]), Caps::default());
    }

    #[test]
    fn session_add_remove_and_stale() {
        let mut f = SessionFile::default();
        add_session(&mut f, "a", 1000, || Some(vec!["U1".into()]));
        add_session(&mut f, "b", 1010, || panic!("baseline only for the first session"));
        assert_eq!(f.baseline, Some(vec!["U1".to_string()]));
        assert_eq!(f.sessions.len(), 2);
        // A day later both are stale: a new session starts over with a new baseline.
        add_session(&mut f, "c", 1010 + STALE_SECS + 5, || Some(vec!["U9".into()]));
        assert_eq!(f.sessions.keys().collect::<Vec<_>>(), vec!["c"]);
        assert_eq!(f.baseline, Some(vec!["U9".to_string()]));
    }

    #[test]
    fn last_session_shuts_down_only_new_simulators() {
        let mut f = SessionFile::default();
        add_session(&mut f, "a", 1000, || Some(vec!["U1".into()]));
        add_session(&mut f, "b", 1001, || None);
        let now = vec!["U1".to_string(), "U2".to_string()];
        assert!(end_session(&mut f, "a", 1002, &now).is_empty(), "another session remains");
        assert_eq!(end_session(&mut f, "b", 1003, &now), vec!["U2".to_string()]);
        assert!(f.sessions.is_empty() && f.baseline.is_none());
        // Never registered, or no baseline was read: nothing is shut down.
        assert!(end_session(&mut SessionFile::default(), "x", 1004, &now).is_empty());
        let mut blind = SessionFile::default();
        add_session(&mut blind, "a", 1000, || None);
        assert!(end_session(&mut blind, "a", 1001, &now).is_empty());
        assert_eq!(to_shut_down(&["U1".into()], &["U1".into()]), Vec::<String>::new());
    }

    #[test]
    fn session_file_roundtrip_under_lock() {
        let dir = std::env::temp_dir().join(format!("tidegauge-hooks-test-{}-{}", std::process::id(), unix_now()));
        let path = dir.join("hook-sessions.json");
        with_file(&path, |f| add_session(f, "s1", 5000, || Some(vec!["U1".into()]))).unwrap();
        let got = with_file(&path, |f| f.clone()).unwrap();
        assert_eq!(got.sessions.get("s1"), Some(&5000));
        assert_eq!(got.baseline, Some(vec!["U1".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
