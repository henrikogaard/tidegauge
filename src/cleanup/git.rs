//! git, read-only and hardened (design D-8), with a time limit on every call.
//!
//! Agents work in these repos while Tidegauge reads them, so `status` must
//! never take `index.lock` (`GIT_OPTIONAL_LOCKS=0`), and a repo's own config
//! must not make git run a program (fsmonitor, hooks). Tidegauge never
//! fetches.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

pub const TIMEOUT: Duration = Duration::from_secs(10);

/// The git to run, or none. `/usr/bin/git` is only a shim that offers to
/// install the Command Line Tools when they are missing, so it is used only
/// when a developer folder exists.
pub fn executable() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let developer = Path::new("/Library/Developer/CommandLineTools/usr/bin/git").exists()
                || Path::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git").exists();
            if developer {
                return Some(PathBuf::from("/usr/bin/git"));
            }
            ["/opt/homebrew/bin/git", "/usr/local/bin/git"]
                .into_iter()
                .map(PathBuf::from)
                .find(|p| p.exists())
        })
        .as_deref()
}

/// A git command in `dir` with the hardened environment.
pub fn command(dir: &Path) -> Option<Command> {
    let mut c = Command::new(executable()?);
    c.arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "color.ui=false",
        ])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_CEILING_DIRECTORIES")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .current_dir("/");
    Some(c)
}

/// Exit code and standard output, or none when git could not run or timed out.
pub fn run_status(dir: &Path, args: &[&str]) -> Option<(i32, String)> {
    let mut c = command(dir)?;
    c.args(args);
    let out = crate::packages::run_command(c, TIMEOUT).ok()?;
    Some((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

/// How long a write (`worktree remove`, `prune`) may take: removing a
/// worktree full of build output can take minutes, and killing git halfway
/// would leave it half deleted.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(600);

/// A write call: exit code 0 within `WRITE_TIMEOUT`.
pub fn write(dir: &Path, args: &[&str]) -> bool {
    let Some(mut c) = command(dir) else { return false };
    c.args(args);
    crate::packages::run_command(c, WRITE_TIMEOUT).is_ok_and(|o| o.status.success())
}

/// Standard output when git exits 0.
pub fn run(dir: &Path, args: &[&str]) -> Option<String> {
    match run_status(dir, args)? {
        (0, out) => Some(out),
        _ => None,
    }
}

/// One record of `git worktree list --porcelain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub path: PathBuf,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
    pub bare: bool,
}

pub fn parse_worktree_list(text: &str) -> Vec<Listed> {
    let mut out = Vec::new();
    let mut cur: Option<Listed> = None;
    for line in text.lines() {
        if line.is_empty() {
            out.extend(cur.take());
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            out.extend(cur.take());
            cur = Some(Listed { path: PathBuf::from(value), ..Default::default() });
            continue;
        }
        let Some(w) = cur.as_mut() else { continue };
        match key {
            "HEAD" => w.head = Some(value.to_string()),
            "branch" => {
                w.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).to_string())
            }
            "detached" => w.detached = true,
            "locked" => w.locked = true,
            "prunable" => w.prunable = true,
            "bare" => w.bare = true,
            _ => {}
        }
    }
    out.extend(cur);
    out
}

/// `git status --porcelain=v1 --ignored=matching`, split into changed lines
/// and ignored paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub changed: Vec<String>,
    pub ignored: Vec<String>,
}

pub fn parse_status(text: &str) -> Status {
    let mut s = Status::default();
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("!! ") {
            s.ignored.push(path.trim_matches('"').to_string());
        } else if line.len() > 3 {
            s.changed.push(line.to_string());
        }
    }
    s
}

pub fn status(dir: &Path) -> Option<Status> {
    run(
        dir,
        &["status", "--porcelain=v1", "--untracked-files=normal", "--ignored=matching"],
    )
    .map(|t| parse_status(&t))
}

pub fn head(dir: &Path) -> Option<String> {
    run(dir, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string())
}

/// The branch merges are judged against: origin's default, else main or master.
pub fn base(repo: &Path) -> Option<String> {
    if let Some(b) = run(repo, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
        let b = b.trim();
        if !b.is_empty() {
            return Some(b.to_string());
        }
    }
    ["origin/main", "origin/master", "main", "master"]
        .into_iter()
        .find(|r| run(repo, &["rev-parse", "--verify", "--quiet", r]).is_some())
        .map(str::to_string)
}

pub fn is_ancestor(dir: &Path, commit: &str, of: &str) -> Option<bool> {
    match run_status(dir, &["merge-base", "--is-ancestor", commit, of])? {
        (0, _) => Some(true),
        (1, _) => Some(false),
        _ => None,
    }
}

/// How a worktree's commits reached the default branch, proven offline using
/// local git history (without needing GitHub API calls).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landed {
    /// Commits are ancestors of the default branch (merge commit or fast-forward).
    Ancestor,
    /// `git merge-tree --write-tree` matches the default branch's tree (squash merge).
    Tree,
    /// Every commit has an equivalent patch in the default branch (rebase merge).
    Patch,
    /// Upstream tracking branch was deleted (`[gone]`); a review hint, not proof.
    Gone,
}

impl Landed {
    /// Whether the branch's work is proven to be in the default branch.
    pub fn complete(self) -> bool {
        matches!(self, Self::Ancestor | Self::Tree | Self::Patch)
    }
}

/// Candidate default-branch refs to check, remote first because it is freshest.
pub fn default_targets(repo: &Path, base: &str) -> Vec<String> {
    let local = base.trim_start_matches("origin/");
    let mut targets = Vec::new();
    for cand in [format!("origin/{local}"), base.to_string(), local.to_string()] {
        if !targets.contains(&cand) && run(repo, &["rev-parse", "--verify", "--quiet", &format!("{cand}^{{commit}}")]).is_some() {
            targets.push(cand);
        }
    }
    targets
}

/// Prove offline whether `head` has landed in `base` (regular merge, squash
/// merge, or rebase merge), or note if its upstream branch is `[gone]`.
pub fn landed(repo: &Path, head: &str, base: &str, branch: Option<&str>) -> Option<Landed> {
    let targets = default_targets(repo, base);
    if targets.iter().any(|t| is_ancestor(repo, head, t) == Some(true)) {
        return Some(Landed::Ancestor);
    }
    if let Some(target) = targets.first() {
        // Bound the content check to branches with 1..=500 unique commits so
        // ancient or unrelated branches never make git do unbounded work.
        let ahead: Option<u64> = run(repo, &["rev-list", "--count", &format!("{target}..{head}")])
            .and_then(|s| s.trim().parse().ok());
        if let Some(1..=500) = ahead {
            // Squash merge proof: simulating merging `head` into `target` leaves
            // `target`'s tree completely unchanged.
            let merged_tree = run(repo, &["merge-tree", "--write-tree", target, head])
                .and_then(|o| o.lines().next().map(|l| l.trim().to_string()))
                .filter(|s| !s.is_empty());
            let target_tree = run(repo, &["rev-parse", &format!("{target}^{{tree}}")])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if merged_tree.is_some() && merged_tree == target_tree {
                return Some(Landed::Tree);
            }
            // Rebase merge proof: `git cherry` skips merge commits, so fail
            // closed if `target..head` has any unique merge commit whose
            // conflict resolution was not already verified by `merge-tree`.
            let merges: Option<u64> = run(repo, &["rev-list", "--merges", "--count", &format!("{target}..{head}")])
                .and_then(|s| s.trim().parse().ok());
            if merges == Some(0) {
                if let Some(cherry) = run(repo, &["cherry", target, head]) {
                    let lines: Vec<&str> = cherry.lines().filter(|l| !l.trim().is_empty()).collect();
                    if !lines.is_empty() && lines.iter().all(|l| l.starts_with('-')) {
                        return Some(Landed::Patch);
                    }
                }
            }
        }
    }
    let branch = branch?;
    let track = run(repo, &["for-each-ref", "--format=%(upstream)|%(upstream:track)", &format!("refs/heads/{branch}")])?;
    let (upstream, state) = track.trim().split_once('|')?;
    (!upstream.is_empty() && state.contains("gone")).then_some(Landed::Gone)
}

/// Top-level git-ignored directories inside `dir` (without descending into them).
pub fn ignored_dirs(dir: &Path) -> Vec<PathBuf> {
    let Some(mut c) = command(dir) else { return Vec::new() };
    c.args(["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"]);
    let Ok(out) = crate::packages::run_command(c, TIMEOUT) else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    out.stdout
        .split(|&b| b == 0)
        .filter(|entry| entry.ends_with(b"/") && entry.len() > 1)
        .map(|entry| dir.join(OsStr::from_bytes(&entry[..entry.len() - 1])))
        .collect()
}

/// Commits on HEAD that its upstream lacks; none when there is no upstream.
pub fn unpushed(dir: &Path) -> Option<u32> {
    run(dir, &["rev-list", "--count", "@{u}..HEAD"]).and_then(|s| s.trim().parse().ok())
}

pub fn last_commit(dir: &Path) -> Option<i64> {
    run(dir, &["log", "-1", "--format=%ct"]).and_then(|s| s.trim().parse().ok())
}

/// Whether `rel` (inside `repo`) is ignored by git.
pub fn is_ignored(repo: &Path, rel: &str) -> Option<bool> {
    match run_status(repo, &["check-ignore", "-q", "--", rel])? {
        (0, _) => Some(true),
        (1, _) => Some(false),
        _ => None,
    }
}

/// Whether git tracks any file under `rel`.
pub fn tracks_any(repo: &Path, rel: &str) -> Option<bool> {
    run(repo, &["ls-files", "--", rel]).map(|s| !s.trim().is_empty())
}

/// The main repo a linked worktree's `.git` file points to, and whether that
/// record still exists. None when `.git` is not a worktree link.
pub fn link_target(worktree: &Path) -> Option<(PathBuf, bool)> {
    let meta = std::fs::symlink_metadata(worktree.join(".git")).ok()?;
    if !meta.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(worktree.join(".git")).ok()?;
    let gitdir = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
    let gitdir = if gitdir.is_absolute() { gitdir } else { worktree.join(gitdir) };
    // <main>/.git/worktrees/<name>
    let main = gitdir.parent()?.parent()?.parent()?.to_path_buf();
    Some((main, gitdir.exists()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_worktree_list() {
        let text = "worktree /r\nHEAD aaa\nbranch refs/heads/main\n\nworktree /r/.claude/worktrees/x\nHEAD bbb\nbranch refs/heads/claude/x\nlocked\n\nworktree /gone\nHEAD ccc\ndetached\nprunable gitdir file points to non-existent location\n";
        let l = parse_worktree_list(text);
        assert_eq!(l.len(), 3);
        assert_eq!(l[1].branch.as_deref(), Some("claude/x"));
        assert!(l[1].locked);
        assert!(l[2].detached && l[2].prunable);
    }

    #[test]
    fn parses_status() {
        let s = parse_status(" M a.rs\n?? new.txt\n!! node_modules/\n!! .env\n");
        assert_eq!(s.changed.len(), 2);
        assert_eq!(s.ignored, vec!["node_modules/", ".env"]);
    }

    #[test]
    fn landed_proves_squash_and_rebase_merges_offline() {
        use super::super::test_support::*;
        let dir = temp("git-landed");
        let r = repo(&dir, "app");

        // 1. Squash merge into main (head is NOT an ancestor of main).
        let w_sq = worktree(&r, "feat-squash");
        let h_sq = head(&w_sq).unwrap();
        git(&r, &["merge", "--squash", "feat-squash"]);
        git(&r, &["commit", "-qm", "squash feat-squash"]);
        git(&r, &["push", "-q", "origin", "main"]);
        assert_eq!(is_ancestor(&r, &h_sq, "origin/main"), Some(false));
        assert_eq!(landed(&r, &h_sq, "origin/main", Some("feat-squash")), Some(Landed::Tree));

        // 2. Rebase / cherry-pick merge (advance main first so the cherry-picked
        //    commit gets a distinct parent and SHA from `feat-rebase`).
        let w_rb = worktree(&r, "feat-rebase");
        let h_rb = head(&w_rb).unwrap();
        std::fs::write(r.join("other.txt"), "main moved\n").unwrap();
        git(&r, &["add", "."]);
        git(&r, &["commit", "-qm", "advance main"]);
        git(&r, &["cherry-pick", &h_rb]);
        git(&r, &["push", "-q", "origin", "main"]);
        assert_eq!(is_ancestor(&r, &h_rb, "origin/main"), Some(false));
        let kind = landed(&r, &h_rb, "origin/main", Some("feat-rebase"));
        assert!(matches!(kind, Some(Landed::Tree | Landed::Patch)), "got {kind:?}");

        // 3. Unmerged worktree stays None.
        let w_open = worktree(&r, "feat-open");
        let h_open = head(&w_open).unwrap();
        assert_eq!(landed(&r, &h_open, "origin/main", Some("feat-open")), None);
    }

    #[test]
    fn landed_rejects_unverified_merge_commit_even_when_cherry_is_all_negative() {
        use super::super::test_support::*;
        let dir = temp("git-merge-cherry");
        let r = repo(&dir, "app");

        // Create a conflicting side branch `side` and advance `main` on the same file.
        let side = worktree(&r, "side");
        std::fs::write(side.join("README.md"), "side change\n").unwrap();
        git(&side, &["add", "README.md"]);
        git(&side, &["commit", "-qm", "side change"]);

        // Branch `feat` starts from initial main, then merges `side` with a custom resolution.
        let feat = worktree(&r, "feat");
        std::fs::write(feat.join("README.md"), "feat base\n").unwrap();
        git(&feat, &["add", "README.md"]);
        git(&feat, &["commit", "-qm", "feat base"]);

        // On main, advance README.md with a different resolution of `side`.
        std::fs::write(r.join("README.md"), "main version\n").unwrap();
        git(&r, &["add", "README.md"]);
        git(&r, &["commit", "-qm", "main version"]);
        let _ = std::process::Command::new(executable().unwrap())
            .args(["-C", r.to_str().unwrap(), "merge", "-q", "side"])
            .status();
        std::fs::write(r.join("README.md"), "main+side resolution\n").unwrap();
        git(&r, &["add", "README.md"]);
        git(&r, &["commit", "-qm", "merge side into main"]);

        // In feat, merge `side` with a DIFFERENT resolution, then make an equivalent non-merge commit on both.
        let _ = std::process::Command::new(executable().unwrap())
            .args(["-C", feat.to_str().unwrap(), "merge", "-q", "side"])
            .status();
        std::fs::write(feat.join("README.md"), "UNLANDED feat+side resolution\n").unwrap();
        git(&feat, &["add", "README.md"]);
        git(&feat, &["commit", "-qm", "merge side into feat"]);

        // Cherry-pick feat's non-merge commits onto main so `git cherry main feat` is all `-`.
        for sha in run(&r, &["rev-list", "--no-merges", "--reverse", "main..feat"]).unwrap().lines() {
            let _ = std::process::Command::new(executable().unwrap())
                .args(["-C", r.to_str().unwrap(), "cherry-pick", "--no-commit", sha])
                .status();
            std::fs::write(r.join("README.md"), "main+side resolution\n").unwrap();
            let _ = git(&r, &["add", "."]);
            let _ = std::process::Command::new(executable().unwrap())
                .args([
                    "-C", r.to_str().unwrap(),
                    "-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false",
                    "commit", "-qm", "equivalent patch",
                ])
                .status();
        }
        // Add a fresh identical non-merge commit on both branches so `cherry` is non-empty and all `-`.
        std::fs::write(feat.join("extra.txt"), "same\n").unwrap();
        git(&feat, &["add", "extra.txt"]);
        git(&feat, &["commit", "-qm", "extra"]);
        std::fs::write(r.join("extra.txt"), "same\n").unwrap();
        git(&r, &["add", "extra.txt"]);
        git(&r, &["commit", "-qm", "extra"]);
        git(&r, &["push", "-q", "origin", "main"]);

        let h_feat = head(&feat).unwrap();
        assert_eq!(
            landed(&r, &h_feat, "origin/main", Some("feat")),
            None,
            "unique merge commit with unlanded conflict resolution must fail closed"
        );
    }
}
