# Changelog

User-visible changes are recorded here. **Unreleased is not installed by the
published updater.** Entries describe implemented scope, not completion of all
hardware acceptance checks. A merge and a published release are separate events.

## Unreleased

## [0.13.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.13.0) — 2026-12-07

### Added

- **Worktree build-output cleanup & repo organizer:** **Cleanup → Worktrees** now supports state filter pills (**All · Merged · Has builds · Active · In use · Review**), **By repo / List** grouping, a duplication advisor (detecting 3+ worktrees duplicating `target/`, `node_modules/`, or `.build/`), per-worktree Exclude, expandable verified build-folder breakdowns (`target`, `node_modules`, `.build`, custom `-derivedDataPath`), and one-click bulk **Move all idle build output to Trash** while keeping checkouts and branches intact.
- **Target-space presets & Trash shortcut:** Cleanup → Main adds **Free up 10 / 20 / 50 GB** least-regret presets with an immediate vs. Trash reclaim breakdown, clickable lock chips that jump straight to the blocking process in **Ports** or **Apps & processes**, and an **Open Trash** action in the cleanup report card.
- **Offline squash- and rebase-merge detection:** Merged worktrees are now proven locally via `git merge-tree --write-tree` and `git cherry` (plus `[gone]` upstream hints) without waiting on GitHub API calls or rate limits.
- **Automatic `.env` & local config backups with Restore:** Small ignored config files (such as `.env` and `Local.xcconfig`) are backed up to a dated restore folder before removing a merged worktree, with **Show backup** and one-click **Restore files…** in **Recently removed**; local databases and ignored folders still stay in Review.
- **Unified Ports, Menu-bar & `⌘K` worktree integration:** The Ports project workspace drawer now includes per-worktree build sizes plus **Worktrees** and **Clear idle builds** actions, the menu-bar Cleanup banner surfaces merged worktrees / idle build output, and `⌘K` adds **Clear idle worktree builds…** and **Free up 10 / 20 / 50 GB** commands.
- **What grew & cache reappearance tracking:** Completed Cleanup scans persist compact snapshots to highlight the largest project/cache increases in a **What grew** card, and **Recently removed** flags caches that refilled along with their current on-disk size.
- **APFS-accurate fast scanning & FSEvents index:** Directory sizing now uses macOS `getattrlistbulk(2)` with `ATTR_CMNEXT_PRIVATESIZE` so APFS copy-on-write clones aren't double-counted, backed by a persistent FSEvents-invalidated size index.
- **Broader developer & multi-agent coverage:** Discovers worktrees across external mounted `/Volumes/*` folders and additional agent homes (T3 Code, Conductor, Cursor, OpenCode, Windsurf, Superset, etc.), detects structural custom `-derivedDataPath` folders, `$DARWIN_USER_CACHE_DIR/clang/ModuleCache`, old downloaded Claude Code CLI versions, local AI model stores (Ollama, Hugging Face, LM Studio), and large unclassified git-ignored folders, with argv/`CARGO_TARGET_DIR`-scoped build locks.
- **Richer CLI, hooks & MCP:** Added `tidegauge cleanup builds`, `tidegauge cleanup growth`, opt-in `--clean-worktree` / `tidegauge hook agent-done` for landed worktree build sweeps, and `list_cleanup_items`, `preview_cleanup`, `clean_worktree_builds`, `cleanup_growth`, and `list_worktree_backups` MCP tools.

### Fixed

- **Runaway menu-bar hover card:** Stopped mutating `NSStatusBarButton.setToolTip` on every live metric tick (keeping `accessibilityDescription` for VoiceOver), fixing the macOS AppKit bug where the Tidegauge tooltip stuck and followed the mouse pointer across other apps.

## [0.12.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.12.0) — 2026-12-02

### Added

- **Liquid Glass UI & Menu-bar Dropdown:** Added a **Liquid Glass** surface mode in Settings → Look → Transparency using native macOS 26+ `NSGlassEffectView` lensing (with automatic fallback on earlier macOS and full respect for Reduce transparency), a floating inset sidebar rail, specular top-edge card highlights and vertical glass sheen, capsule segmented controls and buttons, a Liquid Glass `⌘K` command bar, and an upgraded menu-bar popover with concentric 18px corners, ambient metric-tinted glass tiles, capsule quick controls, an accented Cleanup banner, and circular footer action orbs.
- **Cleanup UX & Put Back:** Cleanup now groups categories into **Safe to remove**, **Worth a look**, and **Kept** with plain-English descriptions, a three-dot legend under the storage bar, an in-page **Cleanup | Worktrees | Recently removed** switcher, a single anchored bottom action bar, and one-click **Put Back** for items moved to the Trash.
- **Excluded folders, scan roots & quiet reminders:** Settings → Cleanup now lets you pick **Project folders to scan**, add **Excluded folders** that are skipped during scans and refused at removal time, and enable an opt-in read-only **Quiet cleanup reminder** (Weekly or Monthly).
- **System Data & Purgeable space:** Exposes macOS Purgeable space alongside swap, local APFS snapshots, booted simulators, and dev caches in a visual **Where System Data goes** breakdown on Cleanup and the Disk tab.
- **Folder sizes whole-disk Sunburst, Storage Map, drill-down & Large & old:** Folder sizes now visualizes entire mounted disks (**Macintosh HD** and external `/Volumes/*` drives via parallel APFS firmlink-aware scanning) with an interactive multi-ring DaisyDisk-style **Sunburst** chart (plus a **Treemap** toggle), a synchronized right-side breakdown showing `smaller objects…`, `hidden space…` (purgeable + protected/snapshots with Full Disk Access & Cleanup links), `free space`, and `~ free + purgeable`, clickable drill-down breadcrumbs, **Large & old** filters with confirmed Move to Trash + Put Back, **Exact duplicate files** (3-pass SHA-256 with hard-link exclusion and keep-at-least-one protection), and **Cloud** local-copy inspection with verified iCloud Drive **Make online-only**.
- **Unified App Uninstaller & Reset app:** App uninstalling is now integrated directly into **Apps & packages** with real app icons, last-opened age (`kMDItemLastUsedDate`), **Least used** sorting, per-item `~/Library` leftover checkboxes, **Reset app…**, and **Uninstall…** to Trash with Put Back.
- **Extensions & macOS Security:** Startup now includes in-page **Extensions** (read-only Browser, Safari, Quick Look, and Spotlight inventory) and **macOS Security** (read-only FileVault, SIP, Gatekeeper, Application Firewall, and XProtect status with System Settings deep links).
- **Navigation, status & menu bar:** Added sidebar badges (Cleanup reclaimable size, Apps & packages updates, ended agents with leftover processes), a sidebar `⌘K` search button, fuzzy actionable `⌘K` Command Bar (audio device switching, mic/app mute, direct port open, Copy Mac health report, live Cleanup size hint), a **Free space** menu-bar style for Disk, and menu-bar popover quick controls (Keep awake, mic mute, audio output switch, active dev ports, and ended-agent leftover shortcut).
- **Persistent per-app audio memory:** Per-app CoreAudio volume and mute levels are now saved by app name and restored automatically when apps play audio again.
- **Docker / OrbStack / Colima support:** Lists running containers with CPU/memory/ports and confirmed **Stop…** in Ports, and measures & safely prunes unused build cache and dangling images in Cleanup.
- **Developer & AI-agent cockpit:** Clicking a project in Ports opens a unified **Project workspace drawer** combining live ports, active/ended agents, git worktrees, and build output; Agents adds one-click **Clean up after ended agents…**; CLI and MCP add `status` / `diagnose` and read-only `system_health`, `why_slow`, `simulator_status`, and `list_containers` tools.
- **Deeper diagnostics:** Added one-click privacy-safe **Copy Mac health report** in *Why is my Mac slow?* and `⌘K`, **History peak spike attribution** (busiest apps at the peak moment + cleanup events in range), **Battery drain since unplugging**, and on-demand **Connection check** (Router vs. DNS vs. Internet) plus **Session bandwidth by app** on Network.

### Fixed

- Low-disk notices in Overview now open **Cleanup** directly and include the ready-to-free total (matching low-disk alerts).

## [0.11.2](https://github.com/henrikogaard/tidegauge/releases/tag/v0.11.2) — 2026-11-22

### Fixed

- Clicking the menu-bar item no longer brings back a closed dashboard. The
  panel opened as it should, but the dashboard window came back with it
  ([#140](https://github.com/henrikogaard/tidegauge/pull/140)).

## [0.11.1](https://github.com/henrikogaard/tidegauge/releases/tag/v0.11.1) — 2026-11-18

### Fixed

- Transparency now shows what is behind the window. The UI toolkit painted a
  solid background under the whole dashboard, so no transparency setting
  ever let the desktop through; while a see-through mode is on, that
  background is now cleared. **Everything** is much clearer (the ground keeps
  30 % of its colour at full amount); grey secondary text adjusts in light
  and dark themes. Sidebar only and Whole window keep text readable over any
  desktop; Everything keeps it readable when the desktop behind is near
  mid-grey, so with a dark theme over a very light desktop, or a light theme
  over a very dark one, lower its amount.

## [0.11.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.11.0) — 2026-11-17

### Added

- Settings → Look → Theme: five colour themes, each with a light and a dark
  version: Graphite (the original look), Ocean, Sand, Forest and High
  contrast. Every theme keeps text at 7:1 contrast and dim text at 4.5:1.
- Transparency has a fourth choice, **Everything**: cards turn see-through
  too, while text, charts and lines stay solid. On a see-through dark window,
  grey secondary text brightens just enough to keep 4.5:1 over the glass, in
  every mode and in the menu-bar panel.

### Fixed

- Transparency looks like a Mac app again. The see-through window and
  menu-bar panel use macOS's own frosted glass, which follows Light and Dark,
  and keep most of their own colour at any amount, so a dark window no
  longer washes out to grey over a light desktop. The sidebar is a little
  clearer than the rest, as in Finder, and cards stay all but solid.
- Settings choices, switches and buttons now work with VoiceOver, Voice
  Control and other accessibility tools. Pressing one that was scrolled out
  of view did nothing before; now it always runs, and never lands on
  whatever else sits at that spot.

## [0.10.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.10.0) — 2026-11-17

### Added

- Settings → Menu bar → Menu-bar colors has a third choice, **By load**:
  readings stay in the menu bar's own colour while all is well and turn
  orange or red only when CPU, memory pressure, battery or free disk space
  reach a warning level.
- Settings → Look → Colors has a **Color-blind safe** palette, from the
  Okabe–Ito colours. Good, caution and warning become blue, orange and
  vermillion, so they never depend on telling red from green; the menu
  bar's warning tints, charts and desktop widgets follow it.
- `tidegauge ports` prints every port your programs listen on, with the process, its project folder, what started it (an agent, Terminal, an editor, Docker or a launchd job) and the address it listens on. A dev server open to your network is marked, with what that means and how to keep it on this Mac. `--json` gives the same as JSON.
- `tidegauge mcp` gains `whats_on_port` and `stop_port`. An agent can stop a dev server only in its own project folder, and only after you turn on "Let agents stop dev servers" in Settings > General > Cleanup.
- The dashboard's Projects page is now **Ports**: every port your programs listen on, grouped by project, with what started each one, Open in browser, Show in Finder and Stop. A dev server open to your network gets a warning that explains what that means. Docker and launchd services say where to stop them instead.
- **Left running:** when an agent session (such as Codex) ends, the Agents page lists the servers and processes it left behind, with one Stop all. The list survives a restart for a day, and the Ports page names their launcher as the ended session. With the SessionEnd hook installed, `tidegauge hook session-end` records the session as it ends, so leftovers are known even if the app was not running.

### Fixed

- AI plans that report money now show it. An account with a balance, such
  as OpenRouter, reads "9.17 USD left" instead of "– left"; an API account
  billed by use, such as OpenAI, reads "60.24 USD · spent, last 30 days"; an
  overdrawn balance shows its minus sign and says so. Two accounts of one
  provider are told apart by the name you gave them in OpenQuota ("Claude ·
  Desktop"), never by an email address, and OpenAI and OpenCode are spelled
  right.
- The dashboard no longer gets lost behind other apps. While its window is
  open, Tidegauge has a Dock icon and a place in ⌘-Tab, and a click on the
  Dock icon brings the window back. Closing the window removes the Dock
  icon again; the menu-bar panel alone never shows one.

## [0.9.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.9.0) — 2026-11-10

### Added

- A Cleanup page, first under Maintenance, finds what agent work and
  developer tools leave behind and frees it after one confirmation:
  - Agent worktrees in `<repo>/.claude/worktrees`, `.worktrees` folders
    and `~/.codex/worktrees`, each marked Removable, Review, Active,
    In use or Orphan. Only a worktree that is merged, has no uncommitted,
    unpushed or local-only files, and that no app is using can be removed,
    and it is removed with `git worktree remove` (never forced); its branch
    stays.
  - Xcode build data whose project is gone, build output (`node_modules`,
    `target`, `.build` and others) in projects idle for 30 days, stale git
    worktree records, more package caches (Gradle, CocoaPods, pip, uv,
    SwiftPM, Go, Playwright), logs, crash reports and agent scratch
    folders. Old installers in Downloads are listed only when switched on.
  - Safe, Balanced and Deep levels pick what goes; you can tick and untick
    rows. Backups, archives, agent history and unfinished worktrees are
    shown but can't be ticked. Anything an app is using waits, with the
    reason shown.
  - "Is it really files?" shows swap, local snapshots (including a staged
    macOS update) and booted simulators, which you can shut down.
  - Settings → General → Cleanup can ask `gh` about squash merges and can
    turn on agent review: your own Claude Code or Codex reads the ticked
    items, read-only, and says keep or clean. Both are off by default.
- Clicking the low-disk alert opens Cleanup.
- Cleanup also lists folders and preferences left in `~/Library` by apps
  whose maker has no app installed any more.
- ⌘⌫ on Cleanup asks to clean up, and ⌘K opens a command bar with every
  page and Cleanup action.
- The menu-bar panel shows "N GB ready to free" after a scan finds 5 GB or
  more, and opens Cleanup.
- Settings → General → Cleanup has new switches, all off by default:
  delete a removed worktree's local branch when git agrees it is merged;
  remove merged worktrees every 30 minutes; and clean up Safe items by
  itself when free space drops under 10, 20 or 50 GB. Each automatic run
  rechecks every item and sends a notification.
- `tidegauge cleanup status`, `tidegauge cleanup worktrees [--merged]
  [--apply]`, `tidegauge hook session-start` and `tidegauge mcp` let
  agents and scripts ask Tidegauge about disk space and merged worktrees.
  Settings has buttons to copy the hook and MCP snippets.
- Agent review works with Claude Code, Codex, opencode, Grok, Mistral
  Vibe, pi and omp, each run read-only.
- Cleanup finds more: Android, Dart and Flutter, Maven, nvm, pyenv, asdf,
  mise and rustup downloads; VS Code, Cursor, Slack, Discord, JetBrains and
  Unity caches (each waits while its app runs); and XcodeBuildMCP
  workspaces untouched for 14 days. Installed toolchains and Android
  emulators are shown but never removed.
- "Is it really files?" shows running Android emulators and Gradle and
  Kotlin daemons with their memory.
- Worktrees on Cleanup lists every worktree, largest first, with its state,
  changes and last use. One with uncommitted work can be moved to the Trash
  after you type its folder name; its commits stay on the branch. Worktrees
  in use, locked by git or orphaned can't be removed.
- Uninstall apps on Cleanup moves an app and the folders it left in
  `~/Library` to the Trash together. Apple's apps, running apps and apps an
  administrator installed can't be picked.
- A new switch lets automatic cleanup also move build output of projects
  idle 14 days to the Trash, oldest first, until free space is back over
  the limit.
- `tidegauge hook pre-tool` stops agents from booting more than 2
  simulators or 1 emulator and names the booted ones to reuse;
  `tidegauge hook session-end` shuts down the simulators agents booted once
  the last session ends; session start also warns when memory is tight.

### Changed

- Known caches moved from Folder sizes to Cleanup.
- Opening Cleanup shows the last result instead of scanning again; a
  running scan shows its progress in the header.
- Cleanup's list is easier to read: the open/close arrow sits in front of
  each group, groups say how many items are selected, items that can't be
  picked show a lock with the reason, "Show" is "Show in Finder", the level
  says what it picks, and the Clean up button sits next to the selected
  total. The confirmation names the three largest items.
- While Cleanup works, the top card shows a progress bar, how many items
  and how many GB are done, the item being cleaned now, and a "Stop after
  this item" button. Each item says Waiting, Cleaning now, Done or
  Skipped, and each group shows how many of its items are done. Before
  you start, "Will clean" lists each group with its size.

### Fixed

- The menu-bar panel's buttons stay visible when it shows "ready to free".
- "In use by sleep" (or another shell helper) now names the program that
  started it, such as the agent.

## [0.8.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.8.0) — 2026-11-08

### Added

- The GPU page shows a work split (how busy the renderer, which draws pixels,
  and the tiler, which works out geometry, were) and "Time at each speed", the
  share of the last two seconds the GPU rested or ran at each clock speed.
  Apps & processes gets a GPU column you can sort by, where the Mac exposes
  GPU time; "Open Apps & processes" from the GPU page opens it sorted by GPU.
- The CPU page shows the highest value each named temperature and fan has
  reached since Tidegauge started, next to the current reading (for example
  "71 °C · max 84 °C"). The raw SMC channels are read only while CPU is open,
  so their maxima cover that visit only and reset when you leave. SMC keys with
  a verified meaning (battery, fans) get a readable label with the raw key
  beside it; other keys keep the controller's own name.
- Apps & processes can sample a process you own, like Activity Monitor's
  Sample Process: a three-second report of what its threads are doing, which
  shows where a hung app is stuck. The Sample button sits on an app with one
  main process and on a selected process. The report is saved in Downloads
  with a button to show it in Finder. Other users' and macOS's protected
  processes are not offered, and the process is checked again right before it
  is sampled.
- Settings → General can write the live readings (CPU, memory and pressure,
  disk and network rates, GPU, battery, temperatures, power and the ten
  busiest apps) to `live.json` in Tidegauge's Application Support folder
  every sampling pass, for scripts. It is off by default, replaces the file
  atomically, and deletes it when switched off.
- The Network page shows latency and packet loss to your router: the current
  round trip, the average and worst of the last 30 probes, the loss share and
  a history strip. One ICMP echo goes to the default gateway every two seconds,
  only while the page is open, and never to an internet host or through a VPN.
- Alerts say what was busy: system CPU, memory, memory pressure, disk,
  network, overheating and thermal alerts list the top three apps for that
  resource with their values, such as "Top: Xcode 310%, Safari 45%".
- Settings → Alerts can run one of your Shortcuts whenever an alert is sent
  (off by default). The Shortcut receives the alert text and category, runs in
  the background with a 60-second limit, runs at most once every 30 seconds,
  and Settings shows the last run's time and result.

## [0.7.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.7.0) — 2026-11-07

### Added

- The GPU page lists the apps using the GPU most, as a share of GPU time,
  from the same macOS counters Activity Monitor's GPU column reads, including
  system processes such as WindowServer that run as another user. Drawing
  windows on screen counts under WindowServer, not under the app whose window
  it is. Virtual Macs expose no such counters, so the list stays empty there
  ([#121](https://github.com/henrikogaard/tidegauge/pull/121)).

## [0.6.2](https://github.com/henrikogaard/tidegauge/releases/tag/v0.6.2) — 2026-10-27

### Fixed

- Desktop widgets no longer get stuck on "Open Tidegauge to start" while
  Tidegauge is running. macOS could go hours without asking the widgets for
  new readings, for example after an update or sleep. Tidegauge now asks
  macOS to refresh them when it starts and when readings resume
  ([#119](https://github.com/henrikogaard/tidegauge/pull/119)).

## [0.6.1](https://github.com/henrikogaard/tidegauge/releases/tag/v0.6.1) — 2026-10-26

### Fixed

- Tidegauge's memory no longer grows by about half a gigabyte a day. Its
  background workers asked macOS for the running apps and Wi-Fi details every
  few seconds without an autorelease pool, so every object macOS handed back
  was kept; after five days one Mac held 3.2 GB, mostly millions of
  running-app records, URLs and strings. Each pass now drains its pool
  ([#117](https://github.com/henrikogaard/tidegauge/pull/117)).

## [0.6.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.6.0) — 2026-10-21

### Added

- Settings is grouped into General, Alerts, Menu bar & panel, Look and About,
  with buttons at the top that jump to each section ([#111](https://github.com/henrikogaard/tidegauge/pull/111)).
- Alerts show whether macOS allows notifications (allowed, banners off, not
  asked yet, or blocked) with a button to fix it, and a "Send test alert"
  button. The heavy-disk (50–2000 MB/s, default 400) and heavy-network (1–500
  MB/s, default 80) alert levels have sliders ([#111](https://github.com/henrikogaard/tidegauge/pull/111)).
- Menu-bar presets "Icon only", "CPU + Memory" and "Full"; the one that matches
  the current readings is marked ([#111](https://github.com/henrikogaard/tidegauge/pull/111)).
- Keyboard shortcuts: ⌘1 to ⌘9 open the first nine sidebar pages, ⌘W closes the
  window, and the sidebar works with Up, Down and Return ([#112](https://github.com/henrikogaard/tidegauge/pull/112)).
- A "needs attention" strip on Overview when something is wrong right now: a
  failing internal disk, serious heat, critical memory pressure, a nearly full
  startup disk, an app whose memory keeps growing, or a battery that needs
  service. It lists up to three issues and opens the page that explains each;
  it is hidden when all is fine ([#113](https://github.com/henrikogaard/tidegauge/pull/113)).

### Changed

- Per-app volume on the Sound page is a slider per app (arrow keys move it),
  with Mute as a toggle; the newest value always wins during a drag ([#112](https://github.com/henrikogaard/tidegauge/pull/112)).
- Disk sizes use decimal units like Finder (a 500 GB disk reads 500 GB), and
  free space includes space macOS can purge on demand. The Disk page has a
  used-versus-free bar, and the Overview Disk card shows activity with free,
  used and total beneath ([#114](https://github.com/henrikogaard/tidegauge/pull/114)).
- AI plans that are not updating stay on Overview and in the menu-bar panel,
  greyed out with "as of 12:01"; a plan is left out only when it was never
  fetched or is over 24 hours old ([#115](https://github.com/henrikogaard/tidegauge/pull/115)).
- The Agents page heads running servers **Dev servers**, listed **By project**
  ([#110](https://github.com/henrikogaard/tidegauge/pull/110)).
- Settings rows have clearer names, and "Reset to icon only" became the "Icon
  only" preset ([#111](https://github.com/henrikogaard/tidegauge/pull/111)).

### Fixed

- On a Mac without a battery the Power card opens a Power page with GPU and
  per-app power (and system power when macOS reports it) instead of an empty
  Battery page, and the panel never ends up without tiles ([#114](https://github.com/henrikogaard/tidegauge/pull/114)).

## [0.5.2](https://github.com/henrikogaard/tidegauge/releases/tag/v0.5.2) — 2026-10-20

### Fixed

- A stuck `lsof` can no longer freeze every reading at zero. On a Mac whose
  kernel left `lsof` hanging in uninterruptible state (`kill -9` does not remove
  it), the sampler waited on it forever and never published a first sample, so
  the menu bar, panel and dashboard showed zeros until a restart, and each
  restart left another stuck `lsof` behind. Listening TCP ports now come
  straight from libproc, which never touches files. The two remaining helper
  tools the sampler or its workers waited on, `system_profiler` (Bluetooth) and
  `nettop`, run with a time limit and are never started again while a previous
  run is still alive. Bluetooth is read on its own thread, so a slow reading
  shows up a sample later instead of delaying the core metrics. The disk
  helpers (`diskutil`, `plutil`, `smartctl`) get the same limit
  ([#108](https://github.com/henrikogaard/tidegauge/pull/108)).

## [0.5.1](https://github.com/henrikogaard/tidegauge/releases/tag/v0.5.1) — 2026-10-19

### Changed

- Starting with the dashboard closed (the login item, or `TIDEGAUGE_HIDDEN=1`)
  no longer builds the dashboard window and its graphics surface, which cost
  about 200 MB for the first two seconds and 57 MB afterwards. The app now
  starts and stays near 26 MB until the dashboard or the menu-bar panel is first
  opened. A normal launch is unchanged
  ([#106](https://github.com/henrikogaard/tidegauge/pull/106)).
- The dashboard shows current numbers the moment it is brought forward. A window
  that had been hidden or behind other windows kept showing what it last drew
  (zeros, on a first launch) for up to five seconds, and a page chosen with
  `TIDEGAUGE_START` could stay unpainted the same way
  ([#106](https://github.com/henrikogaard/tidegauge/pull/106)).

## [0.5.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.5.0) — 2026-10-19

### Added

- Desktop and Notification Center widgets (macOS 14 or later). **Tidegauge
  Reading** is a small widget with a ring and one reading, chosen when you edit
  the widget: CPU, memory, GPU, battery, network or disk. **Tidegauge
  Overview** is a medium widget with four readings and their sparklines and a
  large one with all six. They follow light and dark and Tidegauge's colours,
  read English or Norwegian strings, and show "Open Tidegauge to start" when
  Tidegauge has not written readings for 2 minutes. Tidegauge writes the
  readings to a shared app group folder every 12 seconds, and only while a
  widget exists; nothing leaves the Mac. macOS decides how often a widget is
  redrawn, typically every few minutes
  ([#102](https://github.com/henrikogaard/tidegauge/pull/102)).
- Started by the login item, Tidegauge opens only its menu-bar item and leaves
  the dashboard closed; opening it yourself still shows the window. The
  launch is recognised from the "launched as login item" Apple event macOS
  sends, or a `--login` argument. Existing login items keep working as they
  are. A login launch also skips the move-to-Applications offer
  ([#103](https://github.com/henrikogaard/tidegauge/pull/103)).
- A welcome card on Overview, shown once on the first launch ever (never when
  a settings file already exists, even an unreadable one): show CPU and memory in the menu bar, open
  at login, pick alerts (opens Settings at Alerts), and Done to dismiss it for
  good.
- Hover tips explain memory pressure, wired, compressed, cached, swap, the
  load average, the thermal state and the peak line, and name the icon-only
  buttons in the menu-bar panel footer and page headers.
- Hovering or dragging across the History plot, and the last-hour charts of an
  app in Apps & processes, shows a line with the value and the time at that
  point. The plot has light gridlines, and 7- and 30-day ranges have a tick at
  each local midnight.

### Changed

- "High water" is now "Peak" ("Topp") wherever the app says it.

## [0.4.2](https://github.com/henrikogaard/tidegauge/releases/tag/v0.4.2) — 2026-10-19

### Changed

- Tidegauge itself costs less to run with the window closed. The packaged app
  no longer keeps a full-size copy of its icon in memory (its bundle already
  carries the icon), which took about 100 MB. The audio apps and devices,
  clock speeds, GPU power and per-disk transfer rates are read only while a
  window or the panel shows them (audio and the IOReport readings every 20 to
  30 seconds otherwise, and audio at once whenever an app is held at a
  volume); the menu-bar item updates when a new sample, a click or a saved
  setting arrives instead of every 0.7 seconds; the sensor, disk and `nettop`
  workers sleep until something changes instead of waking every 0.25 to 1
  second; and the closed dashboard checks every 5 seconds instead of every
  second. Which apps are registered with macOS is asked once per process, not
  on every pass. Set `TIDEGAUGE_HIDDEN=1` to start with the dashboard closed,
  for measuring ([#100](https://github.com/henrikogaard/tidegauge/pull/100)).

## [0.4.1](https://github.com/henrikogaard/tidegauge/releases/tag/v0.4.1) — 2026-10-19

### Added

- An About section at the end of Settings shows the app icon, version and
  build, Check for Updates, and links to the project, the author, Buy me a
  coffee and the license. The version and update check moved there from
  General, and the menu-bar menu has an About Tidegauge item that opens it
  ([#96](https://github.com/henrikogaard/tidegauge/pull/96)).

### Changed

- The history database is about a tenth of its size. App names are stored once,
  duplicate indexes are gone, each tick records about 40 apps (the largest and
  busiest, plus any app a running app alert is watching) instead of up to 100,
  and samples older than 24 hours are averaged into five-minute rows. An
  existing history is migrated on first launch and keeps all its apps and
  ranges; the 1 h, 12 h and 24 h views keep full resolution, and exports of data
  older than a day hold the five-minute averages. The file is compacted once
  after the migration and shrinks as old rows go. History no longer scans the
  whole range to list its apps.
- Settings are read from memory for a quarter of a second at a time instead of
  from disk on every request while the window draws; a change from another
  process or a save shows at once.
- The release binary is stripped of symbols, about 4 MB smaller
  ([#97](https://github.com/henrikogaard/tidegauge/pull/97)).
- Tidegauge samples less when nothing is watching. With no window or panel
  open, the process list, apps and agents refresh every 8 seconds instead of
  every 2, and the slow probes rest unless a page or an alert needs them:
  per-app network (`nettop`) runs every 4 seconds on the Network page, every
  10 seconds while the network alert is on, and once a minute otherwise;
  disk details (`diskutil`) refresh only on the Disk page, or every 10 minutes
  while the disk-health alert is on; Bluetooth is read every 20 seconds on its
  page and every 5 minutes otherwise; listening ports (`lsof`) are fresh on
  Projects and Agents and at most 30 seconds old elsewhere; the raw
  temperature channels are read only while the CPU page is open. Fan limits and
  Claude Code session files are read once instead of every sample, and a
  hidden or minimized window no longer redraws. Alerts keep working with every
  window closed. History's busiest-by-network list is coarser while the
  Network page is closed. A window on another Space or fully covered counts as
  hidden ([#98](https://github.com/henrikogaard/tidegauge/pull/98)).

## [0.4.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.4.0) — 2026-10-19

### Added

- Menu-bar readings can show one bar per CPU core (grouped by core type), a
  ring for CPU, memory, free disk space or battery, and a battery gauge with a
  charging bolt. Settings → Menu bar has a Colors choice: Monochrome keeps the
  menu bar's own ink, Colored uses each metric's accent and turns orange or red
  at warning levels ([#86](https://github.com/henrikogaard/tidegauge/pull/86)).
- Opt-in alerts for low battery (level adjustable, 20% by default), battery
  charged, and an internal disk whose SMART status turns to failing. The
  battery alerts are hidden on a Mac without a battery ([#87](https://github.com/henrikogaard/tidegauge/pull/87)).
- The Network page has a Connection card: online or not, the connection type
  (Wi-Fi, Ethernet or VPN), interface, IPv4 and IPv6, and on Wi-Fi the signal
  with a quality word, noise, channel and band, transmit rate and Wi-Fi
  standard. The network's name is not read, so macOS asks for no permission,
  and nothing is sent to check the connection. An opt-in alert says when the
  network has been gone for 10 seconds and when it is back ([#88](https://github.com/henrikogaard/tidegauge/pull/88)).
- Growing memory: an app whose memory climbs steadily for three hours (at
  least 1 GB and half again) is listed on the Memory page with a Quit button
  that asks first, and an opt-in alert says so ([#89](https://github.com/henrikogaard/tidegauge/pull/89)).
- "Why is my Mac slow?" on Overview and in the menu-bar panel. One click says
  in plain words what is slowing the Mac, worst first (memory pressure and
  swap, a busy processor, heat, a nearly full disk, heavy disk activity, Low
  Power Mode or low battery, a long time since restart), with a fix such as
  quitting the top app or opening Folder sizes ([#90](https://github.com/henrikogaard/tidegauge/pull/90)).
- Folder sizes lists known caches over 100 MB (Xcode build data and device
  support, unavailable simulators, Homebrew downloads, npm, pnpm, Yarn and Bun
  caches, Cargo downloads) with a button each. Each action names the folders
  and size first and defaults to Cancel. Cache folders move to the Trash;
  Homebrew and unavailable simulators are cleared by their own commands, which
  the confirmation says cannot be undone. Tidegauge never empties the Trash or
  asks for administrator rights ([#91](https://github.com/henrikogaard/tidegauge/pull/91)).
- Settings → Menu-bar panel can hide the AI plans and Busiest apps sections,
  and Settings → General → App CPU shown as picks a share of the whole Mac
  (default) or of one core ([#92](https://github.com/henrikogaard/tidegauge/pull/92)).
- Settings → Transparency: frosted glass for the main window (sidebar only or
  the whole window) and, separately, the menu-bar panel, with one Amount
  slider. Cards stay mostly opaque so numbers stay readable, and it turns off
  while macOS Reduce transparency is on ([#93](https://github.com/henrikogaard/tidegauge/pull/93)).
- Settings → General → Colors (Tidegauge, macOS accent or Calm) and Charts
  (line, filled or bars). Warning colours stay orange and red ([#94](https://github.com/henrikogaard/tidegauge/pull/94)).

### Changed

- The high CPU, heavy disk and heavy network alerts name the busiest app, and
  clicking an alert brings Tidegauge's window forward ([#87](https://github.com/henrikogaard/tidegauge/pull/87)).
- The connection type is no longer always shown as "Wi-Fi", and the default
  interface is read from macOS's system configuration instead of running
  `route` ([#88](https://github.com/henrikogaard/tidegauge/pull/88)).
- App CPU defaults to a share of the whole Mac (163% on 18 cores reads 9.1%),
  with "<1%" for almost nothing ([#92](https://github.com/henrikogaard/tidegauge/pull/92)).
- The menu-bar panel's last tile takes the full width when the tile count is
  odd, its Network tile reads ↓ download with ↑ upload beside it, and AI plans
  that are not updating are left out of the panel and the Overview strip
  ([#92](https://github.com/henrikogaard/tidegauge/pull/92)).
- Live numbers use digits of equal width so they no longer shift sideways, and
  charts paint about one value per two pixels ([#94](https://github.com/henrikogaard/tidegauge/pull/94)).
- The menu-bar image is redrawn only when what it shows changes ([#86](https://github.com/henrikogaard/tidegauge/pull/86)).

## [0.3.8](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.8) — 2026-10-18

### Added

- New Overview cards for Temperature, Fans and Power, off until chosen in
  Settings → Overview. The menu-bar panel shows the tiles chosen in Settings
  → Menu-bar panel, from CPU, memory, network, disk, GPU, battery,
  temperature, fans and power, and grows or shrinks to fit them
  ([#84](https://github.com/henrikogaard/tidegauge/pull/84)).
- The CPU page shows each core's use, grouped by core type with macOS's own
  names (Super, Performance, Efficiency), and each group's clock speed. The
  GPU page shows the GPU's core count and clock speed. Clock speeds come from
  macOS's performance-state counters and need no special permission
  ([#83](https://github.com/henrikogaard/tidegauge/pull/83)).

### Changed

- The fan bar shows speed as a share of the fan's top speed, as Stats and
  iStat Menus do, so a fan at its lowest speed no longer reads 0%
  ([#82](https://github.com/henrikogaard/tidegauge/pull/82)).

### Fixed

- The label inside Overview's power ring no longer spills over the ring's
  edge ([#82](https://github.com/henrikogaard/tidegauge/pull/82)).

## [0.3.7](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.7) — 2026-10-17

### Removed

- The Neural Engine reading. On an M5 Max with macOS 27 neither macOS's
  energy counters nor `powermetrics` report it, so it never showed anything
  there ([#80](https://github.com/henrikogaard/tidegauge/pull/80)).

## [0.3.6](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.6) — 2026-10-16

### Added

- Chip, SSD and battery temperatures are kept in History (Chip °C, SSD °C,
  Battery °C), and an opt-in alert fires when the chip stays above a chosen
  temperature (95 °C by default) for 30 seconds
  ([#77](https://github.com/henrikogaard/tidegauge/pull/77)).
- Each fan shows where its speed sits between its own lowest and highest
  ([#77](https://github.com/henrikogaard/tidegauge/pull/77)).
- Per-app volume and mute on the Sound page (macOS 14.2 or later), with a
  level meter for each app Tidegauge carries. macOS asks once for permission
  to capture audio; nothing is recorded or saved, and at 100% or when
  Tidegauge quits the app plays on its own again
  ([#78](https://github.com/henrikogaard/tidegauge/pull/78)).

### Fixed

- After sleep, the sensors reconnect instead of relying on connections opened
  before it ([#77](https://github.com/henrikogaard/tidegauge/pull/77)).

## [0.3.5](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.5) — 2026-10-16

### Added

- Started from outside Applications (Downloads, a disk image), Tidegauge
  offers once to move itself there and relaunch, so launch at login and
  updates work. The old copy goes to the Trash; Don't ask again is kept
  ([#75](https://github.com/henrikogaard/tidegauge/pull/75)).
- Measured system power: the whole Mac's draw as its power controller reports
  it, on battery or on the adapter. It shows on the Battery page, in the
  menu bar's power reading and in History. Macs without a battery do not
  report it ([#73](https://github.com/henrikogaard/tidegauge/pull/73)).
- Measured GPU power from macOS's GPU energy counter, on the GPU page and
  Overview's GPU card. Neural Engine power shows too on Macs where its
  energy counter moves ([#73](https://github.com/henrikogaard/tidegauge/pull/73)).
- The Sound page can switch the output and input device, as macOS Sound
  settings do, and controls the input's (microphone's) volume and mute where
  the device allows it ([#74](https://github.com/henrikogaard/tidegauge/pull/74)).

## [0.3.4](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.4) — 2026-10-16

### Added

- The CPU page leads with the temperatures macOS names itself: chip hottest
  and average, SSD and battery. The SMC channel list stays behind Show
  channels, since some of its codes are not temperatures
  ([#62](https://github.com/henrikogaard/tidegauge/pull/62)).
- The Memory page shows macOS's own memory pressure, normal, warning or
  critical in Activity Monitor's colours, and the share of memory macOS counts
  as available. Overview's memory card shows the pressure in place of wired
  memory ([#63](https://github.com/henrikogaard/tidegauge/pull/63)).
- Expanding an app in Apps & processes shows its CPU and memory over the last
  hour, with Open in History for longer ranges. History gains a 1-hour range
  ([#64](https://github.com/henrikogaard/tidegauge/pull/64)).
- An alert for one busy app: when any single app stays above a CPU level
  (80% of one core by default, up to 400%) for five minutes. Off by default;
  turn it on in Settings → Alerts. Each app alerts once until it calms down or
  quits, with its own ten-minute cooldown
  ([#65](https://github.com/henrikogaard/tidegauge/pull/65)).
- Two more opt-in alerts in Settings → Alerts: the startup disk has less than
  10 GB free for a minute, and macOS reports a serious or critical thermal
  state, when it slows the Mac down to cool it
  ([#66](https://github.com/henrikogaard/tidegauge/pull/66)).
- An opt-in memory-pressure alert, when macOS reports warning or critical
  pressure for 20 seconds. While it does, the menu-bar memory reading turns
  orange or red ([#67](https://github.com/henrikogaard/tidegauge/pull/67)).
- An opt-in alert when one app holds more memory than a set amount (4 GB by
  default, 1–64 GB) for five minutes, alongside the one-app CPU alert
  ([#68](https://github.com/henrikogaard/tidegauge/pull/68)).
- Export CSV on the History page saves every recorded sample of what is shown
  (range, source and metric) to a file in Downloads
  ([#69](https://github.com/henrikogaard/tidegauge/pull/69)).
- A keyboard shortcut that opens the menu-bar panel from any app: ⌃⌥⌘T or
  ⌃⌥⌘M in Settings → General → Open the panel. Off by default; it needs no
  Accessibility permission, and a shortcut another app holds is reported
  ([#70](https://github.com/henrikogaard/tidegauge/pull/70)).
- The Battery page charts capacity health per day, kept once a day beyond
  History's 30 days so wear shows over months, with the cycle count's change
  ([#71](https://github.com/henrikogaard/tidegauge/pull/71)).

### Fixed

- Per-app power was about 50 times too low. It now reads macOS's processor
  energy counter and is labelled CPU power, since GPU, display and radio are
  not included ([#61](https://github.com/henrikogaard/tidegauge/pull/61)).
- History recorded only the 60 apps using the most memory, so a busy app with
  little memory had no history. It now also records the busiest apps by CPU,
  disk and network ([#64](https://github.com/henrikogaard/tidegauge/pull/64)).

## [0.3.3](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.3) — 2026-10-16

### Fixed

- On a Mac with a battery, Overview's four bottom cards now make two rows of
  two, so their legends are no longer cut off. The battery card leaves out time
  left and battery flow when there is nothing to show, and shows time to full
  while charging ([#58](https://github.com/henrikogaard/tidegauge/pull/58)).
- Settings are read once and reused until they change, instead of being read
  many times each time the window is drawn
  ([#58](https://github.com/henrikogaard/tidegauge/pull/58)).
- Releases retry stapling when Apple's service drops the connection
  ([#57](https://github.com/henrikogaard/tidegauge/pull/57)).

## [0.3.2](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.2) — 2026-10-16

### Fixed

- The menu-bar panel's footer fits again: Quit was cut off once the update
  button was added. Open Tidegauge keeps its label; updates, Settings and
  Quit are icons ([#56](https://github.com/henrikogaard/tidegauge/pull/56)).

## [0.3.1](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.1) — 2026-10-16

### Added

- Settings → General → Updates shows the installed version and a Check for
  Updates button, and the menu-bar panel has an update button in its footer.
  Since 0.3.0 a left click on the menu-bar item opens the panel, so the update
  check was only in the right-click menu
  ([#55](https://github.com/henrikogaard/tidegauge/pull/55)).

## [0.3.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.3.0) — 2026-10-16

A redesigned window with sidebar navigation, process control that can replace
Activity Monitor for everyday use, coding agents and AI plan usage, a
menu-bar panel, and an in-app language switch. Entries further down that a
later change in this release replaced say so.

### Added

- Sidebar navigation grouped as Live, Work, Over time and Maintenance, with
  live readings beside each metric and Settings pinned at the bottom
  ([#39](https://github.com/henrikogaard/tidegauge/pull/39)).
- Process control in Apps & processes: confirmed Quit and Force Quit for an
  app, a single process, or every process an app left running, with each
  target re-identified by PID, start time, user and program before a signal is
  sent; system-critical processes and Tidegauge itself are refused
  ([#40](https://github.com/henrikogaard/tidegauge/pull/40), [#44](https://github.com/henrikogaard/tidegauge/pull/44)).
- Agents: running coding-agent sessions (Claude Code, Codex, Gemini CLI,
  Cursor Agent, Copilot CLI) with what each started, their memory and CPU, and
  Quit; AI plan usage and pace read from OpenQuota's saved data on this Mac,
  never from your accounts. Development servers show here as a section
  ([#43](https://github.com/henrikogaard/tidegauge/pull/43), [#52](https://github.com/henrikogaard/tidegauge/pull/52)).
- A menu-bar panel: a left click on the Tidegauge item opens live CPU,
  memory, network and disk with their recent curves, AI plans and the busiest
  apps; a right or Control click keeps the menu ([#52](https://github.com/henrikogaard/tidegauge/pull/52), [#53](https://github.com/henrikogaard/tidegauge/pull/53)).
- Settings → General → Language picks System, English or Norsk and switches
  everything at once, the menu-bar menu included ([#51](https://github.com/henrikogaard/tidegauge/pull/51)).
- Every page has one header: a subtitle, its actions, and an ⓘ button whose
  notes hold what the numbers mean and where they stop ([#50](https://github.com/henrikogaard/tidegauge/pull/50)).

### Changed

- Settings is a grouped list with switches for on/off choices and sliders for
  alert thresholds and output volume; Keep awake is a switch with a duration
  ([#51](https://github.com/henrikogaard/tidegauge/pull/51)).
- Apps & packages, Startup and Recent activity share one list row with actions
  on the selected row and "Show more" instead of pages. Startup groups entries
  by app or maker and hides Apple's own behind a switch; packages with an
  update come first. Apps without an icon and background programs show a quiet
  glyph instead of a letter tile ([#51](https://github.com/henrikogaard/tidegauge/pull/51)).
- Recent activity is the "Last minute" view of Apps & processes. Before & after
  is three steps with a result table. Folder sizes opens with quick picks and
  shows size bars. History reloads every minute while open and says when
  recording began ([#52](https://github.com/henrikogaard/tidegauge/pull/52)).
- CPU temperatures lead with the hottest and average reading; the native
  channel list is folded behind a button. Hardware a Mac lacks (no battery) has
  no page or card, readings that are unavailable say so instead of a dash, and
  the Neural Engine section and its guessed core count are gone ([#49](https://github.com/henrikogaard/tidegauge/pull/49),
  [#50](https://github.com/henrikogaard/tidegauge/pull/50)).

### Fixed

- Busy Claude Code sessions no longer show as idle: their session files record
  the start time in UTC ([#49](https://github.com/henrikogaard/tidegauge/pull/49)).
- Both Claude Code installs group as one app, and reverse-DNS programs get a
  readable name ([#49](https://github.com/henrikogaard/tidegauge/pull/49)).
- On newer macOS, which draws status items in another process, the menu-bar
  panel opens under the click and stays open ([#53](https://github.com/henrikogaard/tidegauge/pull/53)).

- Configurable, opt-in alerts with sustained thresholds and independent cooldowns;
  a persisted system/app History browser with visible gaps; safer development
  project Stop confirmation and outcome reporting; timed keep-awake; dashboard
  favorites, compact layout, and tab order/visibility
  ([#24](https://github.com/henrikogaard/tidegauge/pull/24), merged).
- Supported default-media-output volume/mute controls. These do **not** control
  arbitrary apps ([#24](https://github.com/henrikogaard/tidegauge/pull/24), merged).
- App/helper inspection with observed ancestry, remaining-helper explanations,
  normal app Quit, and confirmed selected-helper SIGTERM, with no automatic
  cleanup or bundle-only ownership assumptions. Force Quit came later in this
  release (see Added)
  ([#25](https://github.com/henrikogaard/tidegauge/pull/25), merged).
- Tools: startup registration inspection and System Settings handoff; current
  parent/UID/start-time explanations and possible startup associations; saved
  5/15/30-minute system baselines; recent CPU/disk activity; cancellable read-only
  selected-folder storage inspection
  ([#34](https://github.com/henrikogaard/tidegauge/pull/34), merged).
- Apps & Packages: source filters, sorting, app and managed-package inventory,
  explicit update checks, and guarded single-item manager actions. Fresh identity
  checks, conservative cask eligibility, and explicit uncertainty prevent
  unsupported actions. Standalone apps use Reveal/own-updater guidance
  ([#34](https://github.com/henrikogaard/tidegauge/pull/34), merged).
- On-demand process signing identifier and Team ID, read off the UI thread with
  process identity checks and a bounded session cache. Metadata is **not** a
  signature-validity, developer-identity, or malware verdict
  ([#34](https://github.com/henrikogaard/tidegauge/pull/34), merged).
- Resource activity now reports per-process interrupt-wakeup rates alongside CPU
  and disk I/O, time-weighted over the same 60-second window with its own
  coverage seconds. These are reported kernel counts, not energy use;
  package-idle wakeups remain unvalidated and unavailable, and denied or new
  counters show a dash
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).

### Fixed

- Application metadata now falls back to per-key extraction when whole-file
  `plutil` JSON conversion fails. Valid Info.plist files containing `<data>` or
  `<date>` values no longer produce a parse warning or drop the application
  from the Apps & Packages inventory
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Battery capacity now reads the nested `BatteryData` dictionary used by newer
  Apple silicon firmware, restoring design/full capacities and health where
  the top level exposes only normalized percentages. A present battery with no
  reported health condition reads "No condition reported" instead of
  "Unavailable"
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Temperature channel discovery is bounded to 512 channels instead of 128.
  Because the controller enumerates keys in ASCII order, the old bound
  silently dropped whole `T…` families on hardware with larger inventories.
  The temperature card now renders at most 24 channels, hottest first with
  unavailable channels last, plus an exact shown/total/unavailable caption
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Remaining user-visible English strings are now localized to Norwegian
  Bokmål: overview card stat labels, memory/power breakdown cards, GPU and
  Neural Engine availability text, Bluetooth device kinds and counts, dev-server
  status sentences, session-uptime durations with singular/plural forms, and
  history range chips
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Detail pages now share one template: a hero card with an uppercase caption,
  a 42 px headline value, a 130 px filled chart, and stat triplets, followed
  by sectioned attribution and supplementary content. Disk gains the hero its
  layout lacked, per-app GPU attribution is stated as unavailable instead of
  implied, and Bluetooth and Sound use the same sectioned list anatomy.
  The Neural Engine tab is folded into the GPU page as a section; saved tab
  settings simply skip it. Captions render at 10 px uppercase with correct
  light-mode contrast, and unavailable measurements use a compact empty-state
  card instead of paragraphs. (The footer and the Neural Engine section were
  replaced later in this release by the sidebar and the page header.)
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Homebrew formula actions now verify the keg's `INSTALL_RECEIPT.json` through
  the same trusted, bounded read used for cask metadata. A missing, malformed,
  symlinked, or untrusted receipt keeps the formula in the inventory but
  disables its actions with an explicit reason; touching the receipt after the
  cached snapshot fails preflight before any manager command runs
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Package post-action matching no longer treats a legitimate change to the
  manager prefix directory's size or mtime as proof of failure. Outcome
  confirmation now matches the same installation — identical source category,
  manager and runtime fingerprints, and prefix canonical path, device, inode,
  ownership, and mode — while pre-action checks still require the exact cached
  identity
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Package update confirmation now compares the manager's typed installed
  version instead of the display label, so an ambiguous or unknown version
  (for example multiple retained kegs) can never be reported as a successful
  update even when the manager command exits cleanly
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Homebrew update checks now read the current `current_version` schema, so
  available updates are no longer reported as uninterpretable JSON. Packages
  with an ambiguous installed version also show their managed root path instead
  of a path containing the "Multiple versions" label, and remain read-only
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Startup override detection now validates the complete `launchctl
  print-disabled` output shape instead of accepting any output containing
  quoted lines, so diagnostic noise can no longer be misread as an empty
  override set ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- The temperature card caption now counts every channel as unavailable when the
  sensor sample is stale instead of reporting only the channels that were
  already empty, and per-app metadata parsing shares one time budget between
  the whole-file conversion and the per-key fallback
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- A failed Homebrew inventory scan now explains that the scan is bounded and
  that Refresh installed retries it without changing installed packages
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Chart rendering is unified on two idioms: the Oversikt cards now draw the
  same filled sparkline as the detail tabs instead of a dense bar strip, and
  the shared area chart keeps headroom with a stroked line so a maxed-out or
  constant series (e.g. a full battery) no longer reads as a solid block. The
  Historikk chart marks empty buckets with a faint baseline tick instead of
  leaving an unexplained gap, and a largely empty selected range says so in a
  localized line
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Controls now share one anatomy across the app: bordered 28 px buttons with
  transparent rest state, segmented radio groups for mutually exclusive
  choices (appearance, menu readout styles, History range and metric,
  baseline windows, package source, and process filters). Steppers for alert
  thresholds and output volume were later replaced by sliders. Arrow-only reorder buttons carry
  context-rich localized labels. The Disk hero reports system-wide disk
  activity instead of free capacity, physical capacity moves into the device
  identity card, and APFS volumes share one container header only when the
  reported metadata is consistent — shared space is never summed per volume.
  Projects gains a count summary and a sectioned list with a shared empty
  state; History uses section headers and shared empty states, and every
  truthfulness note now sits behind the page's ⓘ
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Development-server state is now a typed value (working / idle / barely
  used) instead of a parsed localized string, and project and summary counts
  count distinct server processes rather than listening ports. Menu-bar
  label slots are font-measured once per label instead of assuming a fixed
  width, so localized labels such as MINNE and EFF size correctly
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Keyboard activation now prevents the framework-generated second click, so
  Enter/Space invokes actions once and modified activation keys are ignored
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- The Startup list renders in steps so every entry stays reachable and the
  collected inventory is never truncated (grouped with "Show more" since
  {PR(51)})
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Storage scans stop promptly when cancelled mid-walk, verified after real
  metadata traversal rather than only from a pre-set flag. When a scan's
  coverage is unknown — the folder could not be opened or stat'ed, or the scan
  ended with nothing readable — the status row now states that no size totals
  are available instead of presenting them as 0 B
  ([#35](https://github.com/henrikogaard/tidegauge/pull/35), merged).
- Audio mute actions read fresh device state before applying a change.
- App-instance attribution preserves multiple main processes and requires
  observed ancestry before offering remaining-helper Stop.
- Startup override parsing accepts explicit boolean and textual states; absent
  overrides remain unknown.
- Package discovery and cask target validation handle verified installed
  metadata while rejecting mismatched, stale, unsafe, or ambiguous identities.
- English and Norwegian Bokmål UI text no longer mix. Counts read "1 app" or
  "1 prosess" instead of "1 apps"; Norwegian uses a decimal comma and "50 %"
  with a space; battery time uses "t" for hours; menu-bar labels DISK, NETT and
  BATT follow MINNE and EFF; error codes read "feilkode" instead of "OSStatus";
  and terminology is consistent (Bundet, Utnyttelse, Påloggingsobjekter, App,
  anslått, utgangspunkt). A source-level test fails when UI text bypasses the
  locale helpers.

### Boundaries and remaining acceptance

- Direct third-party startup disable/remove/restore remains unavailable.
- Per-app audio routing and manual fan control are not implemented.
- Baselines are system-level; per-app baseline identity and history migration
  are not implemented. Reported interrupt wakeup rates are implemented, but
  package-idle wakeups and energy attribution are not.
- Physical sensor, battery and disk observations were checked on one Mac;
  independent absolute fan RPM readings and idle/load/sleep-wake coverage are
  still pending. Audio control and actual sign-in launch checks remain open.
- The menu-bar panel was checked on one display; panel placement on a second
  display is covered by tests only. A completed Before & after comparison and
  Agents' development-server section with a live server were not exercised.
  Neural Engine usage is not measured.
- Native invalid-signature rejection was verified on hardware using ad-hoc
  signed QA bundles: a valid update installed first, then a size-preservingly
  tampered archive was rejected at signature verification with no update
  applied. The unreachable-feed error/recovery test passed after 0.2.0. No
  production feed, key, or signed artifact was changed for either test.
- Package actions were exercised only against disposable guest Homebrew
  formula fixtures: a genuine 2.12.2 to 2.12.3 upgrade plus stale-identity,
  cancel and removal checks. Retained old kegs correctly left the upgrade
  result unverified instead of claimed. Native cask and npm mutations remain
  unexercised, and host packages were never changed.

See the [roadmap](https://github.com/henrikogaard/tidegauge/issues/12),
[process semantics](docs/PROCESSES.md), and
[release verification](docs/RELEASING.md#upgrade-acceptance).

## [0.2.0](https://github.com/henrikogaard/tidegauge/releases/tag/v0.2.0) — 2026-10-10

First published release; includes the monitoring foundation from the unpublished
0.1.0 candidate below.

### Added

- Persistent System/Light/Dark appearance selection.
- Opt-in native launch-at-login registration and status on macOS 13+.
- Signed, notarized drag-and-drop DMG with an Applications-folder shortcut;
  retained signed ZIP for Sparkle updates.
- Six-bar SVG app artwork and matching monochrome menu-bar icon.
- Native alerts using Tidegauge's name and logo, in English and Norwegian Bokmål.

### Verified delivery

- Signed/notarized artifacts, installation, public downloads, and the real
  0.1.0 candidate → 0.2.0 production-feed Sparkle upgrade, including relaunch and
  bounded settings/History preservation checks. See the
  [release verification report](https://github.com/henrikogaard/tidegauge/releases/download/v0.2.0/VERIFICATION.md).
- This does not establish physical telemetry accuracy, actual sign-in launch,
  or invalid-signature rejection.

Implementation: [#22](https://github.com/henrikogaard/tidegauge/pull/22),
[#23](https://github.com/henrikogaard/tidegauge/pull/23).

## 0.1.0 — unpublished candidate

- Native menu-bar dashboard, English/Norwegian interface, light/dark layouts,
  metric colors, responsive navigation, system/app activity and local History
  recording.
- Read-only hardware-dependent temperatures/fan RPM, per-drive inventory and
  health, and battery health/charging information.
- Production signing, notarization, signed appcast verification, archived
  screenshots, and key-recovery documentation.

This candidate remained a draft; it was used as the baseline for the verified
upgrade to 0.2.0. Its original [candidate notes](docs/RELEASE-0.1.0.md) describe
the validation state at that time, not today's release status.
