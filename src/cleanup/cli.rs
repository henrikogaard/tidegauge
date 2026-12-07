//! Cleanup for agents and scripts (FR-25, D-15), without the window:
//!
//! - `tidegauge cleanup status`: free space and what a Balanced cleanup frees.
//! - `tidegauge cleanup worktrees [--merged] [--apply]`: list worktrees and
//!   their state; `--apply` removes the Removable ones (after the recheck).
//! - `tidegauge hook session-start`: one line for an agent's SessionStart
//!   hook when free space is under the limit; silent otherwise.
//! - `tidegauge hook pre-tool` and `hook session-end`: cap booted simulators
//!   and emulators, and shut down the simulators a session left behind
//!   (see `hooks`).
//! - `tidegauge mcp`: an MCP server on stdio with `disk_status`,
//!   `list_worktrees` and `remove_merged_worktrees` (needs `apply: true`),
//!   plus `whats_on_port` and `stop_port` from `ports::cli`.
//! - `tidegauge ports [--json]`: every listening port (`ports::cli`).
//!
//! Tidegauge never edits an agent's config; Settings shows the snippets.

use super::{auto, remove, scan_blocking, Category, Candidate, ScanConfig, WorktreeState};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::atomic::AtomicBool;

/// Handle a command-line mode; None when `args` is not one, so the app starts.
pub fn run(args: &[String]) -> Option<i32> {
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    match words.as_slice() {
        ["cleanup", "status", ..] => Some(print(&status())),
        ["cleanup", "worktrees", rest @ ..] => {
            let merged = rest.contains(&"--merged");
            let apply = rest.contains(&"--apply");
            Some(print(&worktrees(merged, apply)))
        }
        ["cleanup", "builds", rest @ ..] => {
            let apply = rest.contains(&"--apply");
            let wt = rest.iter().position(|a| *a == "--worktree").and_then(|i| rest.get(i + 1)).copied();
            Some(print(&worktree_builds(wt, apply)))
        }
        ["cleanup", "growth", ..] => Some(print(&cleanup_growth())),
        ["hook", "session-start", rest @ ..] => {
            if let Some(line) = session_warning() {
                println!("{line}");
            }
            if let Some(line) = super::hooks::memory_line() {
                println!("{line}");
            }
            super::hooks::session_start(rest);
            Some(0)
        }
        ["hook", "session-end", rest @ ..] => {
            crate::ports::ended::record_from_hook();
            super::hooks::session_end(rest);
            Some(0)
        }
        ["hook", "agent-done", rest @ ..] => {
            super::hooks::agent_done(rest);
            Some(0)
        }
        ["hook", "pre-tool", rest @ ..] => Some(super::hooks::run_pre_tool(rest)),
        ["ports", rest @ ..] => Some(crate::ports::cli::run(rest)),
        ["status", ..] => Some(print(&system_health())),
        ["diagnose", ..] => Some(print(&why_slow())),
        ["mcp", ..] => {
            serve(std::io::stdin().lock(), std::io::stdout().lock());
            Some(0)
        }
        ["cleanup", ..] | ["hook", ..] => {
            eprintln!("usage: tidegauge status | diagnose | cleanup status | cleanup worktrees [--merged] [--apply] | cleanup builds [--worktree PATH] [--apply] | cleanup growth | hook session-start | hook pre-tool [--simulators N] [--emulators N] | hook session-end [--clean-worktree] | hook agent-done [--cwd PATH] | ports [--json] | mcp");
            Some(2)
        }
        _ => None,
    }
}

fn print(v: &Value) -> i32 {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    0
}

fn gb(b: u64) -> f64 {
    (b as f64 / 1e8).round() / 10.
}

pub fn status() -> Value {
    let disk = crate::metrics::disk_stats();
    let cfg = ScanConfig::current();
    let idle = cfg.build_idle_days;
    let scan = scan_blocking(cfg);
    let mut by: Vec<(Category, u64)> = Vec::new();
    let now = super::now();
    let ready = super::without_nested(scan.candidates.iter().filter(|c| c.selectable() && super::Level::Balanced.ticks(c, idle, now)).collect());
    for c in &ready {
        match by.iter_mut().find(|(k, _)| *k == c.category) {
            Some((_, b)) => *b += c.bytes.unwrap_or(0),
            None => by.push((c.category, c.bytes.unwrap_or(0))),
        }
    }
    json!({
        "free_gb": gb(disk.free),
        "purgeable_gb": gb(disk.purgeable),
        "total_gb": gb(disk.total),
        "ready_gb": gb(ready.iter().filter_map(|c| c.bytes).sum()),
        "ready_by_category": by.iter().map(|(k, b)| json!({"category": format!("{k:?}"), "gb": gb(*b)})).collect::<Vec<_>>(),
    })
}

/// Read-only live Mac health snapshot (for `tidegauge status` and MCP `system_health`).
pub fn system_health() -> Value {
    let mut engine = crate::engine::Engine::new();
    engine.sample(None, Default::default());
    let snap = &engine.snap;
    let pressure = match snap.mem.pressure {
        Some(crate::metrics::Pressure::Normal) => "normal",
        Some(crate::metrics::Pressure::Warning) => "warning",
        Some(crate::metrics::Pressure::Critical) => "critical",
        None => "unknown",
    };
    let top_mem: Vec<Value> = {
        let mut apps = snap.apps.clone();
        apps.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
        apps.into_iter()
            .take(5)
            .map(|a| json!({"name": a.name, "mem_gb": gb(a.mem_bytes), "cpu_pct": (a.cpu_pct * 10.).round() / 10.}))
            .collect()
    };
    json!({
        "chip": snap.chip.brand,
        "cores": snap.chip.cores,
        "memory": {
            "used_gb": gb(snap.mem.used),
            "total_gb": gb(snap.mem.total),
            "swap_gb": gb(snap.mem.swap_used),
            "pressure": pressure,
        },
        "disk": {
            "free_gb": gb(snap.disk.free),
            "purgeable_gb": gb(snap.disk.purgeable),
            "used_gb": gb(snap.disk.used),
            "total_gb": gb(snap.disk.total),
        },
        "battery_pct": snap.battery.percent,
        "top_memory_apps": top_mem,
    })
}

/// Read-only slow-Mac diagnosis (for `tidegauge diagnose` and MCP `why_slow`).
pub fn why_slow() -> Value {
    let mut engine = crate::engine::Engine::new();
    engine.sample(None, Default::default());
    let findings = crate::diagnose::diagnose(&engine.snap);
    json!({
        "findings": findings.iter().map(|f| json!({
            "severity": format!("{:?}", f.severity),
            "title": f.title,
            "text": f.text,
            "detail": f.detail,
            "apps": f.apps.iter().map(|a| json!({"name": a.name, "value": a.value})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// Booted simulators, Android emulators, build daemons, swap and local snapshots.
pub fn simulator_status() -> Value {
    let p = super::pressure::read();
    json!({
        "swap_gb": p.swap_used.map(gb),
        "purgeable_gb": gb(p.purgeable),
        "local_snapshots": p.snapshots,
        "update_snapshots": p.update_snapshots,
        "booted_simulators": p.simulators.iter().map(|s| json!({
            "udid": s.udid,
            "name": s.name,
            "runtime": s.runtime,
        })).collect::<Vec<_>>(),
        "helpers": p.helpers.iter().map(|h| json!({
            "kind": format!("{:?}", h.kind),
            "mem_gb": gb(h.bytes),
        })).collect::<Vec<_>>(),
    })
}

fn worktree_json(c: &Candidate) -> Value {
    json!({
        "path": c.paths.first().map(|p| p.display().to_string()),
        "title": c.title,
        "state": c.state.map(|s| format!("{s:?}")),
        "why": c.detail,
        "gb": c.bytes.map(gb),
        "lock": c.lock,
    })
}

pub fn worktrees(merged_only: bool, apply: bool) -> Value {
    let scan = scan_blocking(ScanConfig { only_worktrees: true, ..ScanConfig::current() });
    let all: Vec<&Candidate> = scan.candidates.iter().filter(|c| c.category == Category::AgentWorktrees && c.state.is_some()).collect();
    let listed: Vec<Value> = all
        .iter()
        .filter(|c| !merged_only || c.state == Some(WorktreeState::Removable))
        .map(|c| worktree_json(c))
        .collect();
    if !apply {
        return json!({ "worktrees": listed, "applied": false });
    }
    if !crate::settings::Settings::load().cleanup_agent_remove {
        return json!({
            "worktrees": listed,
            "applied": false,
            "error": "Removing is off. Turn on \"Let agents remove merged worktrees\" in Tidegauge Settings > General > Cleanup.",
        });
    }
    let plan = auto::merged_plan(&scan.candidates);
    let r = remove::run(plan, &AtomicBool::new(false), &remove::Progress::default());
    json!({
        "worktrees": listed,
        "applied": true,
        "removed": r.removed,
        "backups": r.backups.iter().map(|b| json!({"id": b.id, "label": b.label, "dir": b.backup_dir.display().to_string(), "files": b.files.len()})).collect::<Vec<_>>(),
        "skipped": r.skipped.iter().map(|(w, why)| json!({"title": w, "why": why})).collect::<Vec<_>>(),
        "freed_gb": gb(r.freed_bytes),
    })
}

/// List or clear verified ignored build outputs inside idle worktrees (keeping
/// each worktree and branch intact). Dry-run unless `apply` is true AND
/// `cleanup_agent_remove` is turned on in Settings.
pub fn worktree_builds(worktree_filter: Option<&str>, apply: bool) -> Value {
    if let Some(f) = worktree_filter {
        if f.trim().is_empty() {
            return json!({
                "builds": [],
                "total_gb": 0.0,
                "applied": false,
                "error": "Worktree filter cannot be empty; omit it to list all idle worktrees.",
            });
        }
    }
    let cfg = ScanConfig::current();
    let active_days = cfg.active_days;
    let scan = scan_blocking(ScanConfig { only_worktrees: true, ..cfg });
    let now = super::now();
    let filter_canon = worktree_filter.and_then(|f| std::fs::canonicalize(f).ok());
    let mut matching: Vec<Candidate> = Vec::new();
    for wt in scan.candidates.iter().filter(|c| c.category == Category::AgentWorktrees) {
        let Some(list) = scan.worktree_builds.get(&wt.id) else { continue };
        if !super::is_idle_worktree_for_builds(wt, active_days, now) {
            continue;
        }
        if let Some(filter) = worktree_filter {
            let matches_wt = wt.id == filter
                || wt.title == filter
                || wt.paths.iter().any(|p| {
                    p == std::path::Path::new(filter)
                        || filter_canon.as_deref() == Some(p.as_path())
                        || p.file_name().and_then(|n| n.to_str()) == Some(filter)
                });
            if !matches_wt {
                continue;
            }
        }
        matching.extend(list.iter().cloned());
    }
    matching = super::without_nested(matching.iter().collect()).into_iter().cloned().collect();
    matching.sort_by_key(|c| std::cmp::Reverse(c.bytes.unwrap_or(0)));
    let listed: Vec<Value> = matching
        .iter()
        .map(|c| {
            json!({
                "path": c.paths.first().map(|p| p.display().to_string()),
                "title": c.title,
                "gb": c.bytes.map(gb),
                "lock": c.lock,
                "selectable": c.selectable(),
            })
        })
        .collect();
    let total_gb = gb(matching.iter().filter_map(|c| c.bytes).sum());
    if !apply {
        return json!({ "builds": listed, "total_gb": total_gb, "applied": false });
    }
    if !crate::settings::Settings::load().cleanup_agent_remove {
        return json!({
            "builds": listed,
            "total_gb": total_gb,
            "applied": false,
            "error": "Removing is off. Turn on \"Let agents remove merged worktrees\" in Tidegauge Settings > General > Cleanup.",
        });
    }
    let plan: Vec<Candidate> = matching.into_iter().filter(|c| c.selectable()).collect();
    let r = remove::run(plan, &AtomicBool::new(false), &remove::Progress::default());
    json!({
        "builds": listed,
        "applied": true,
        "removed": r.removed,
        "skipped": r.skipped.iter().map(|(w, why)| json!({"title": w, "why": why})).collect::<Vec<_>>(),
        "trashed_gb": gb(r.trashed_bytes),
        "freed_gb": gb(r.freed_bytes),
    })
}

/// Filterable list of Cleanup items across categories and tiers.
pub fn list_cleanup_items(args: &Value) -> Value {
    let scan = scan_blocking(ScanConfig::current());
    let cat_f = args["category"].as_str().map(str::to_lowercase);
    let tier_f = args["tier"].as_str().map(str::to_lowercase);
    let proj_f = args["project"].as_str().map(str::to_lowercase);
    let min_bytes = args["min_mb"].as_u64().unwrap_or(0).saturating_mul(1_048_576);
    let limit = args["limit"].as_u64().unwrap_or(30).min(200) as usize;

    let mut items: Vec<&Candidate> = scan
        .candidates
        .iter()
        .filter(|c| c.bytes.unwrap_or(0) >= min_bytes)
        .filter(|c| cat_f.as_ref().is_none_or(|f| format!("{:?}", c.category).to_lowercase().contains(f)))
        .filter(|c| tier_f.as_ref().is_none_or(|f| format!("{:?}", c.tier).to_lowercase() == *f))
        .filter(|c| {
            proj_f.as_ref().is_none_or(|f| {
                c.title.to_lowercase().contains(f)
                    || c.paths.iter().any(|p| p.display().to_string().to_lowercase().contains(f))
            })
        })
        .collect();
    items.sort_by_key(|c| std::cmp::Reverse(c.bytes.unwrap_or(0)));
    let total = items.len();
    let shown: Vec<Value> = items
        .into_iter()
        .take(limit)
        .map(|c| {
            json!({
                "id": c.id,
                "category": format!("{:?}", c.category),
                "tier": format!("{:?}", c.tier),
                "title": c.title,
                "detail": c.detail,
                "path": c.paths.first().map(|p| p.display().to_string()),
                "gb": c.bytes.map(gb),
                "lock": c.lock,
                "selectable": c.selectable(),
            })
        })
        .collect();
    json!({ "total": total, "items": shown })
}

/// Preview what Safe, Balanced, or Deep cleanup would select without removing anything.
pub fn preview_cleanup(level_name: Option<&str>) -> Value {
    let level = match level_name.unwrap_or("balanced").to_lowercase().as_str() {
        "safe" => super::Level::Safe,
        "deep" => super::Level::Deep,
        _ => super::Level::Balanced,
    };
    let cfg = ScanConfig::current();
    let idle = cfg.build_idle_days;
    let scan = scan_blocking(cfg);
    let now = super::now();
    let ready = super::without_nested(
        scan.candidates
            .iter()
            .filter(|c| c.selectable() && level.ticks(c, idle, now))
            .collect(),
    );
    let total_gb = gb(ready.iter().filter_map(|c| c.bytes).sum());
    json!({
        "level": format!("{level:?}"),
        "count": ready.len(),
        "total_gb": total_gb,
        "items": ready.iter().take(50).map(|c| json!({
            "title": c.title,
            "category": format!("{:?}", c.category),
            "gb": c.bytes.map(gb),
            "path": c.paths.first().map(|p| p.display().to_string()),
        })).collect::<Vec<_>>(),
    })
}

/// What grew since the previous completed scan plus any recently removed
/// caches that reappeared on disk.
pub fn cleanup_growth() -> Value {
    let growth = super::growth::latest();
    let records = super::history::load();
    let reappeared_map = super::history::check_reappeared(&records);
    let reappeared: Vec<Value> = records
        .iter()
        .filter_map(|r| {
            let now_b = *reappeared_map.get(&r.id)?;
            Some(json!({
                "title": r.title,
                "category": r.category,
                "removed_gb": gb(r.bytes),
                "now_gb": gb(now_b),
                "removed_at": r.removed_at,
            }))
        })
        .collect();
    json!({
        "growth": growth.map(|g| json!({
            "since": g.since,
            "total_grew_gb": gb(g.total_grew),
            "items": g.items.iter().take(15).map(|i| json!({
                "title": i.title,
                "category": i.category,
                "prev_gb": gb(i.prev_bytes),
                "now_gb": gb(i.now_bytes),
                "delta_gb": gb(i.delta_bytes),
                "path": i.path.as_ref().map(|p| p.display().to_string()),
            })).collect::<Vec<_>>(),
        })),
        "reappeared": reappeared,
    })
}

/// Backups of small ignored config files (`.env`, `Local.xcconfig`, etc.) saved
/// before worktree removals.
pub fn list_worktree_backups() -> Value {
    let backups = super::backup::load();
    json!({
        "backups": backups.iter().take(50).map(|b| json!({
            "id": b.id,
            "at": b.at,
            "label": b.label,
            "source": b.source.display().to_string(),
            "backup_dir": b.backup_dir.display().to_string(),
            "files": b.files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "bytes": b.bytes,
        })).collect::<Vec<_>>(),
    })
}

/// The SessionStart line, or none when there is room.
pub fn session_warning() -> Option<String> {
    let limit = crate::settings::Settings::load().cleanup_auto_limit_gb.max(1) as u64 * 1_000_000_000;
    let free = crate::metrics::disk_stats().free;
    (free < limit).then(|| {
        format!(
            "Disk space is low: {} GB free. Reuse booted simulators, avoid parallel builds, and run `tidegauge cleanup worktrees --merged --apply` from a main checkout to remove merged worktrees.",
            gb(free)
        )
    })
}

fn tools() -> Value {
    let mut all = json!([
        {"name": "disk_status", "description": "Free and purgeable disk space and what a balanced cleanup would free, by category.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "list_worktrees", "description": "Agent worktrees with their state (Removable, Review, Active, InUse, Orphan) and size.", "inputSchema": {"type": "object", "properties": {"merged_only": {"type": "boolean"}}}},
        {"name": "remove_merged_worktrees", "description": "Remove worktrees that are merged, clean, pushed and unused, with git; branches stay. Without apply=true it only lists them.", "inputSchema": {"type": "object", "properties": {"apply": {"type": "boolean"}}}},
        {"name": "system_health", "description": "Read-only live Mac health: chip, memory pressure, swap, free and purgeable disk space, battery, and top memory apps.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "why_slow", "description": "Run Tidegauge's slow-Mac diagnosis and return every active warning or notice with the apps behind it.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "simulator_status", "description": "List booted iOS simulators, running Android emulators, Gradle/Kotlin build daemons, swap, and local APFS snapshots.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "list_containers", "description": "List running Docker / OrbStack / Colima containers and reclaimable image/build-cache disk space.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "list_cleanup_items", "description": "List cleanup candidates filtered by category, tier (safe/rebuild/keep), project text, or minimum size in MB.", "inputSchema": {"type": "object", "properties": {"category": {"type": "string"}, "tier": {"type": "string", "enum": ["safe", "rebuild", "keep"]}, "project": {"type": "string"}, "min_mb": {"type": "integer"}, "limit": {"type": "integer"}}}},
        {"name": "preview_cleanup", "description": "Dry-run preview of what a safe, balanced, or deep cleanup would select and how many GB it frees.", "inputSchema": {"type": "object", "properties": {"level": {"type": "string", "enum": ["safe", "balanced", "deep"]}}}},
        {"name": "clean_worktree_builds", "description": "List or move verified ignored build folders (target, node_modules, .build, custom DerivedData) inside idle worktrees to the Trash while keeping each worktree and branch. Dry run unless apply=true.", "inputSchema": {"type": "object", "properties": {"worktree": {"type": "string"}, "apply": {"type": "boolean"}}}},
        {"name": "cleanup_growth", "description": "Show which projects and caches grew most since the previous scan, plus recently cleared caches that reappeared on disk.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "list_worktree_backups", "description": "List backed-up local config files (.env, Local.xcconfig, etc.) saved before merged worktrees were removed.", "inputSchema": {"type": "object", "properties": {}}}
    ]);
    if let Some(list) = all.as_array_mut() {
        list.extend(crate::ports::cli::mcp_tools());
    }
    all
}

/// One JSON-RPC message in, at most one out.
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg["method"].as_str().unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "tidegauge", "version": env!("CARGO_PKG_VERSION")},
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let args = &msg["params"]["arguments"];
            let out = match msg["params"]["name"].as_str() {
                Some("disk_status") => status(),
                Some("list_worktrees") => worktrees(args["merged_only"].as_bool().unwrap_or(false), false),
                Some("remove_merged_worktrees") => worktrees(true, args["apply"].as_bool() == Some(true)),
                Some("system_health") => system_health(),
                Some("why_slow") => why_slow(),
                Some("simulator_status") => simulator_status(),
                Some("list_containers") => serde_json::to_value(crate::containers::snapshot()).unwrap_or_else(|_| json!({})),
                Some("list_cleanup_items") => list_cleanup_items(args),
                Some("preview_cleanup") => preview_cleanup(args["level"].as_str()),
                Some("clean_worktree_builds") => worktree_builds(args["worktree"].as_str(), args["apply"].as_bool() == Some(true)),
                Some("cleanup_growth") => cleanup_growth(),
                Some("list_worktree_backups") => list_worktree_backups(),
                Some(name) if crate::ports::cli::is_tool(name) => match crate::ports::cli::mcp_call(name, args) {
                    Ok(v) => v,
                    Err(why) => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": why}})),
                },
                _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": "unknown tool"}})),
            };
            json!({"content": [{"type": "text", "text": out.to_string()}]})
        }
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn serve(mut input: impl BufRead, mut output: impl Write) {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match input.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        // A line that is not UTF-8 or not JSON is skipped, not fatal.
        let line = String::from_utf8_lossy(&buf);
        let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else { continue };
        if let Some(reply) = handle(&msg) {
            let _ = writeln!(output, "{reply}");
            let _ = output.flush();
        }
    }
}

/// The snippets Settings shows for an agent's config.
pub fn snippets() -> (String, String) {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "/Applications/Tidegauge.app/Contents/MacOS/tidegauge".into());
    let hook = |sub: &str, timeout: u32| json!({"type": "command", "command": format!("\"{exe}\" hook {sub}"), "timeout": timeout});
    let hooks = json!({"hooks": {
        "SessionStart": [{"hooks": [hook("session-start", 10)]}],
        "PreToolUse": [{"matcher": "Bash|mcp__.*", "hooks": [hook("pre-tool", 5)]}],
        "SessionEnd": [{"hooks": [hook("session-end", 15)]}],
    }});
    let mcp = json!({"mcpServers": {"tidegauge": {"command": exe, "args": ["mcp"]}}});
    (
        serde_json::to_string_pretty(&hooks).unwrap_or_default(),
        serde_json::to_string_pretty(&mcp).unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_lists_tools_and_rejects_unknown() {
        let init = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        let list = handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            vec![
                "disk_status",
                "list_worktrees",
                "remove_merged_worktrees",
                "system_health",
                "why_slow",
                "simulator_status",
                "list_containers",
                "list_cleanup_items",
                "preview_cleanup",
                "clean_worktree_builds",
                "cleanup_growth",
                "list_worktree_backups",
                "whats_on_port",
                "stop_port",
            ]
        );
        let bad = handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "rm_rf"}})).unwrap();
        assert!(bad["error"].is_object());
        assert!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none(), "no reply to a notification");
    }

    #[test]
    fn mcp_survives_bad_lines() {
        let input: &[u8] = b"\xff\xfe not json\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n";
        let mut out = Vec::new();
        serve(input, &mut out);
        assert!(String::from_utf8(out).unwrap().contains("\"id\":7"));
    }

    #[test]
    fn cli_ignores_app_arguments() {
        assert_eq!(run(&["tidegauge".into()]), None);
        assert_eq!(run(&["tidegauge".into(), "-psn_0_1".into()]), None);
        assert_eq!(run(&["tidegauge".into(), "cleanup".into(), "nope".into()]), Some(2));
    }
}
