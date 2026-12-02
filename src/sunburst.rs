//! Multi-ring radial sunburst layout and polar hit-testing for whole-disk and
//! folder storage visualization (DaisyDisk style).

use crate::locale::text as l;
use crate::storage::{Item, Progress};
use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};

/// Number of concentric depth rings rendered around the center disc.
pub const MAX_DEPTH: usize = 5;
/// Center disc radius as a fraction of the outer sunburst radius.
pub const CENTER_FRAC: f32 = 0.255;
/// Normalized `(inner_radius, outer_radius)` for each concentric depth ring.
pub const RING_STOPS: [(f32, f32); MAX_DEPTH] = [
    (0.255, 0.435),
    (0.435, 0.595),
    (0.595, 0.735),
    (0.735, 0.868),
    (0.868, 1.000),
];
/// Start angle in screen radians: `PI` (9 o'clock), sweeping clockwise over
/// 12 o'clock toward 3 o'clock and around.
pub const START_ANGLE: f64 = PI;

const MIN_ARC_RAD: f64 = 0.018;
const TOP_LEVEL_MAX_NAMED: usize = 10;
const CHILD_MAX_NAMED: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleMode {
    /// Fill the full 360° wheel with used space (keeps sparse drives crisp).
    Fill,
    /// Sweep proportionally to the drive's total capacity, with `free space`
    /// filling the rest of the circle (classic DaisyDisk volume proportion).
    Disk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Normal,
    Smaller,
    HiddenSpace,
    FreeSpace,
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub index: usize,
    /// Depth-0 segment index for bidirectional highlight with the legend table.
    pub top_index: usize,
    pub parent: Option<usize>,
    pub path: Option<PathBuf>,
    pub label: String,
    pub bytes: u64,
    pub depth: usize,
    pub start_angle: f64,
    pub end_angle: f64,
    pub is_dir: bool,
    pub kind: SegmentKind,
    /// 24-bit sRGB color computed for the active dark/light mode.
    pub rgb: u32,
}

#[derive(Clone, Debug)]
pub struct LegendRow {
    pub segment_index: usize,
    pub path: Option<PathBuf>,
    pub label: String,
    pub bytes: u64,
    pub is_dir: bool,
    pub kind: SegmentKind,
    pub rgb: u32,
}

#[derive(Clone, Debug, Default)]
pub struct SunburstLayout {
    pub center_bytes: u64,
    #[allow(dead_code)]
    pub full_circle_bytes: u64,
    pub at_volume_root: bool,
    pub segments: Vec<Segment>,
    pub legend: Vec<LegendRow>,
}

/// Choose the most readable default wheel scale for `progress`: sparse drives
/// (< 30 % used) fill the full circle so folders stay legible, while fuller
/// drives show their true proportion of total disk capacity.
pub fn default_scale(progress: &Progress) -> ScaleMode {
    if let Some(cap) = progress.volume_capacity {
        if cap.total > 0 {
            let frac = cap.used_allocated() as f64 / cap.total as f64;
            if frac >= 0.30 {
                return ScaleMode::Disk;
            }
        }
    }
    ScaleMode::Fill
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Center,
    Segment(usize),
}

fn hsl_to_rgb(hue_deg: f32, sat: f32, light: f32) -> u32 {
    let h = hue_deg.rem_euclid(360.0) / 60.0;
    let s = sat.clamp(0.0, 1.0);
    let l = light.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to_u8 = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (to_u8(r1) << 16) | (to_u8(g1) << 8) | to_u8(b1)
}

/// Curated DaisyDisk-inspired spectrum color for a segment.
///
/// Depth-0 folders progress smoothly from luminous yellow-lime through mint,
/// aqua, sky, and periwinkle blue. Deeper rings gently shift warm-to-cool
/// across siblings (giving the largest leftmost branch a coral/amber outer fan)
/// while keeping `smaller objects` neutral gray and `hidden space` plum purple.
fn segment_rgb(kind: SegmentKind, branch_idx: usize, branch_count: usize, local_t: f32, depth: usize, dark: bool) -> u32 {
    match kind {
        SegmentKind::Smaller => {
            let l = if dark {
                (0.28 + depth as f32 * 0.035).clamp(0.26, 0.44)
            } else {
                (0.76 - depth as f32 * 0.035).clamp(0.58, 0.78)
            };
            hsl_to_rgb(225.0, 0.06, l)
        }
        SegmentKind::HiddenSpace => {
            let h = 286.0 + local_t * 14.0;
            let s = if depth == 0 { 0.42 } else { 0.34 };
            let l = if dark {
                if depth == 0 { 0.42 } else { 0.50 }
            } else if depth == 0 {
                0.50
            } else {
                0.58
            };
            hsl_to_rgb(h, s, l)
        }
        SegmentKind::FreeSpace => {
            if dark { 0x26262a } else { 0xe5e6ea }
        }
        SegmentKind::Normal => {
            // Curated anchor hues for top branches so adjacent top folders are
            // immediately distinct even when only 3–6 folders dominate the disk.
            const ANCHORS: [f32; 10] = [
                64.0,  // warm yellow-lime (e.g. Users)
                142.0, // mint emerald (e.g. Applications)
                182.0, // crisp cyan (e.g. System)
                204.0, // sky azure (e.g. opt)
                220.0, // cornflower blue (e.g. private)
                238.0, // indigo periwinkle (e.g. Library)
                34.0,  // warm amber
                162.0, // seafoam teal
                194.0, // ice blue
                98.0,  // fresh green
            ];
            let base_hue = if branch_idx < ANCHORS.len() {
                ANCHORS[branch_idx]
            } else {
                let frac = branch_idx as f32 / branch_count.max(1) as f32;
                64.0 + frac * 185.0
            };
            let hue = if depth == 0 {
                base_hue
            } else if branch_idx == 0 {
                // Warm coral/orange-to-lime fan on the largest branch's outer rings.
                let span = 62.0;
                let shift = (local_t - 0.42) * span - (depth as f32 - 1.0) * 6.0;
                (base_hue + shift).clamp(12.0, 118.0)
            } else {
                let shift = (local_t - 0.5) * 24.0;
                (base_hue + shift).rem_euclid(360.0)
            };
            let sat = if dark {
                (0.76 - depth as f32 * 0.045).clamp(0.52, 0.80)
            } else {
                (0.66 - depth as f32 * 0.035).clamp(0.46, 0.72)
            };
            let light = if dark {
                (0.64 - depth as f32 * 0.028 + (local_t - 0.5) * 0.05).clamp(0.46, 0.74)
            } else {
                (0.50 + depth as f32 * 0.025 + (local_t - 0.5) * 0.04).clamp(0.42, 0.64)
            };
            hsl_to_rgb(hue, sat, light)
        }
    }
}

fn item_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn dir_allocated(progress: &Progress, dir: &Path) -> u64 {
    if dir == progress.root {
        let sum: u64 = progress.children_of(dir).iter().map(|i| i.allocated).sum();
        return progress.allocated.max(sum);
    }
    if let Some(parent) = dir.parent() {
        if let Some(found) = progress.children_of(parent).iter().find(|i| i.path == dir) {
            return found.allocated;
        }
    }
    progress.children_of(dir).iter().map(|i| i.allocated).sum()
}

/// Build the multi-ring sunburst geometry and synchronized right-side legend
/// for `current_dir` within `progress`.
pub fn build(progress: &Progress, current_dir: &Path, scale: ScaleMode, dark: bool) -> SunburstLayout {
    let at_volume_root =
        progress.whole_disk && current_dir == progress.root && progress.volume_capacity.is_some();
    let hidden_bytes = if at_volume_root {
        progress.hidden_space()
    } else {
        0
    };
    let measured_total = dir_allocated(progress, current_dir);
    let center_bytes = measured_total.saturating_add(hidden_bytes);

    let proportional = at_volume_root && scale == ScaleMode::Disk;
    let (full_circle_bytes, free_bytes, purgeable_bytes) = if at_volume_root {
        let cap = progress.volume_capacity.unwrap();
        let full = if proportional {
            cap.total.max(center_bytes).max(1)
        } else {
            center_bytes.max(1)
        };
        (full, if proportional { cap.statfs_free } else { 0 }, cap.purgeable)
    } else {
        (center_bytes.max(1), 0, 0)
    };

    let mut layout = SunburstLayout {
        center_bytes,
        full_circle_bytes,
        at_volume_root,
        segments: Vec::new(),
        legend: Vec::new(),
    };

    if center_bytes == 0 && free_bytes == 0 {
        return layout;
    }

    let rad_per_byte = TAU / full_circle_bytes as f64;
    let children = progress.children_of(current_dir);

    // Partition depth-0 normal items into named slices + aggregated "smaller objects…".
    let mut named: Vec<&Item> = Vec::new();
    let mut named_bytes = 0u64;
    for item in children {
        if item.allocated == 0 {
            continue;
        }
        let sweep = item.allocated as f64 * rad_per_byte;
        if named.len() < TOP_LEVEL_MAX_NAMED && sweep >= MIN_ARC_RAD {
            named.push(item);
            named_bytes = named_bytes.saturating_add(item.allocated);
        }
    }
    // If every child was tiny (e.g. a very empty volume), still show the largest few
    // as named legend entries so the user sees what's on disk.
    if named.is_empty() {
        for item in children.iter().filter(|i| i.allocated > 0).take(6) {
            named.push(item);
            named_bytes = named_bytes.saturating_add(item.allocated);
        }
    }
    let smaller_bytes = measured_total.saturating_sub(named_bytes);
    let branch_count = named.len();

    let mut angle = START_ANGLE;

    for (branch_idx, item) in named.iter().enumerate() {
        let sweep = (item.allocated as f64 * rad_per_byte).max(0.0);
        if sweep <= 0.0 {
            continue;
        }
        let start = angle;
        let end = (angle + sweep).min(START_ANGLE + TAU);
        angle = end;

        let rgb = segment_rgb(SegmentKind::Normal, branch_idx, branch_count, 0.5, 0, dark);
        let seg_idx = layout.segments.len();
        let label = item_name(&item.path);
        layout.segments.push(Segment {
            index: seg_idx,
            top_index: seg_idx,
            parent: None,
            path: Some(item.path.clone()),
            label: label.clone(),
            bytes: item.allocated,
            depth: 0,
            start_angle: start,
            end_angle: end,
            is_dir: item.is_dir,
            kind: SegmentKind::Normal,
            rgb,
        });
        layout.legend.push(LegendRow {
            segment_index: seg_idx,
            path: Some(item.path.clone()),
            label,
            bytes: item.allocated,
            is_dir: item.is_dir,
            kind: SegmentKind::Normal,
            rgb,
        });

        if item.is_dir && end - start >= MIN_ARC_RAD {
            expand_children(
                progress,
                &item.path,
                item.allocated,
                seg_idx,
                seg_idx,
                branch_idx,
                branch_count,
                1,
                start,
                end,
                dark,
                &mut layout.segments,
            );
        }
    }

    // Aggregated smaller objects slice at depth 0.
    if smaller_bytes > 0 {
        let sweep = smaller_bytes as f64 * rad_per_byte;
        let start = angle;
        let end = (angle + sweep).min(START_ANGLE + TAU);
        angle = end;
        let rgb = segment_rgb(SegmentKind::Smaller, branch_count, branch_count, 0.5, 0, dark);
        let seg_idx = layout.segments.len();
        let label = l("smaller objects…", "mindre objekter…").to_string();
        layout.segments.push(Segment {
            index: seg_idx,
            top_index: seg_idx,
            parent: None,
            path: None,
            label: label.clone(),
            bytes: smaller_bytes,
            depth: 0,
            start_angle: start,
            end_angle: end,
            is_dir: false,
            kind: SegmentKind::Smaller,
            rgb,
        });
        layout.legend.push(LegendRow {
            segment_index: seg_idx,
            path: None,
            label,
            bytes: smaller_bytes,
            is_dir: false,
            kind: SegmentKind::Smaller,
            rgb,
        });
    }

    // Hidden space slice (volume root only): APFS snapshots, purgeable space,
    // and macOS-protected folders.
    if hidden_bytes > 0 {
        let sweep = hidden_bytes as f64 * rad_per_byte;
        let start = angle;
        let end = (angle + sweep).min(START_ANGLE + TAU);
        angle = end;
        let rgb = segment_rgb(SegmentKind::HiddenSpace, 0, 1, 0.0, 0, dark);
        let seg_idx = layout.segments.len();
        let label = l("hidden space…", "skjult plass…").to_string();
        layout.segments.push(Segment {
            index: seg_idx,
            top_index: seg_idx,
            parent: None,
            path: None,
            label: label.clone(),
            bytes: hidden_bytes,
            depth: 0,
            start_angle: start,
            end_angle: end,
            is_dir: false,
            kind: SegmentKind::HiddenSpace,
            rgb,
        });
        layout.legend.push(LegendRow {
            segment_index: seg_idx,
            path: None,
            label,
            bytes: hidden_bytes,
            is_dir: false,
            kind: SegmentKind::HiddenSpace,
            rgb,
        });

        // Subtle second ring inside hidden space splitting purgeable vs protected/snapshots,
        // matching DaisyDisk's multi-band hidden-space sector.
        let hidden_span = end - start;
        if hidden_span >= MIN_ARC_RAD * 2.0 {
            let purge_part = hidden_bytes.min(purgeable_bytes);
            let protected_part = hidden_bytes.saturating_sub(purge_part);
            let mut sub_angle = start;
            if purge_part > 0 {
                let s = hidden_span * (purge_part as f64 / hidden_bytes as f64);
                let sub_end = (sub_angle + s).min(end);
                if sub_end - sub_angle >= MIN_ARC_RAD {
                    let sub_idx = layout.segments.len();
                    layout.segments.push(Segment {
                        index: sub_idx,
                        top_index: seg_idx,
                        parent: Some(seg_idx),
                        path: None,
                        label: l("Purgeable space", "Frigjørbar plass").to_string(),
                        bytes: purge_part,
                        depth: 1,
                        start_angle: sub_angle,
                        end_angle: sub_end,
                        is_dir: false,
                        kind: SegmentKind::HiddenSpace,
                        rgb: segment_rgb(SegmentKind::HiddenSpace, 0, 1, 0.2, 1, dark),
                    });
                }
                sub_angle = sub_end;
            }
            if protected_part > 0 {
                let sub_end = end;
                if sub_end - sub_angle >= MIN_ARC_RAD {
                    let sub_idx = layout.segments.len();
                    layout.segments.push(Segment {
                        index: sub_idx,
                        top_index: seg_idx,
                        parent: Some(seg_idx),
                        path: None,
                        label: l("Protected & snapshots", "Beskyttet og øyeblikksbilder").to_string(),
                        bytes: protected_part,
                        depth: 1,
                        start_angle: sub_angle,
                        end_angle: sub_end,
                        is_dir: false,
                        kind: SegmentKind::HiddenSpace,
                        rgb: segment_rgb(SegmentKind::HiddenSpace, 0, 1, 0.8, 1, dark),
                    });
                }
            }
        }
    }

    // Free space track for the remainder of the disk circle at a volume root.
    if at_volume_root && free_bytes > 0 {
        let remaining = (START_ANGLE + TAU) - angle;
        if remaining >= 0.01 {
            let seg_idx = layout.segments.len();
            layout.segments.push(Segment {
                index: seg_idx,
                top_index: seg_idx,
                parent: None,
                path: None,
                label: l("free space", "ledig plass").to_string(),
                bytes: free_bytes,
                depth: 0,
                start_angle: angle,
                end_angle: START_ANGLE + TAU,
                is_dir: false,
                kind: SegmentKind::FreeSpace,
                rgb: segment_rgb(SegmentKind::FreeSpace, 0, 1, 0.5, 0, dark),
            });
        }
    }

    layout
}

#[allow(clippy::too_many_arguments)]
fn expand_children(
    progress: &Progress,
    dir: &Path,
    parent_bytes: u64,
    parent_seg: usize,
    top_index: usize,
    branch_idx: usize,
    branch_count: usize,
    depth: usize,
    parent_start: f64,
    parent_end: f64,
    dark: bool,
    out: &mut Vec<Segment>,
) {
    if depth >= MAX_DEPTH || parent_bytes == 0 {
        return;
    }
    let children = progress.children_of(dir);
    if children.is_empty() {
        return;
    }
    let parent_span = parent_end - parent_start;
    if parent_span < MIN_ARC_RAD {
        return;
    }
    let child_sum: u64 = children.iter().map(|i| i.allocated).sum();
    let denom = parent_bytes.max(child_sum).max(1) as f64;
    let rad_per_byte = parent_span / denom;

    let mut cur = parent_start;
    let mut shown_bytes = 0u64;
    let mut shown_count = 0usize;

    for item in children {
        if item.allocated == 0 {
            continue;
        }
        let sweep = item.allocated as f64 * rad_per_byte;
        if shown_count >= CHILD_MAX_NAMED || sweep < MIN_ARC_RAD {
            continue;
        }
        let start = cur;
        let end = (cur + sweep).min(parent_end);
        cur = end;
        shown_bytes = shown_bytes.saturating_add(item.allocated);
        shown_count += 1;

        let mid = 0.5 * (start + end);
        let local_t = ((mid - parent_start) / parent_span).clamp(0.0, 1.0) as f32;
        let rgb = segment_rgb(
            SegmentKind::Normal,
            branch_idx,
            branch_count,
            local_t,
            depth,
            dark,
        );
        let seg_idx = out.len();
        out.push(Segment {
            index: seg_idx,
            top_index,
            parent: Some(parent_seg),
            path: Some(item.path.clone()),
            label: item_name(&item.path),
            bytes: item.allocated,
            depth,
            start_angle: start,
            end_angle: end,
            is_dir: item.is_dir,
            kind: SegmentKind::Normal,
            rgb,
        });

        if item.is_dir && end - start >= MIN_ARC_RAD && depth + 1 < MAX_DEPTH {
            expand_children(
                progress,
                &item.path,
                item.allocated,
                seg_idx,
                top_index,
                branch_idx,
                branch_count,
                depth + 1,
                start,
                end,
                dark,
                out,
            );
        }
    }

    // Group remaining small children into a muted gray wedge so parent & child
    // arcs align cleanly without visual gaps.
    let remainder = parent_bytes.saturating_sub(shown_bytes);
    let rem_span = parent_end - cur;
    if remainder > 0 && rem_span >= MIN_ARC_RAD && shown_count > 0 {
        let seg_idx = out.len();
        out.push(Segment {
            index: seg_idx,
            top_index,
            parent: Some(parent_seg),
            path: None,
            label: l("smaller objects…", "mindre objekter…").to_string(),
            bytes: remainder,
            depth,
            start_angle: cur,
            end_angle: parent_end,
            is_dir: false,
            kind: SegmentKind::Smaller,
            rgb: segment_rgb(SegmentKind::Smaller, branch_idx, branch_count, 0.5, depth, dark),
        });
    }
}

/// True when `seg_idx` is `active_idx`, an ancestor of `active_idx`, or a
/// descendant of `active_idx` (used to highlight the whole hovered branch).
pub fn is_in_branch(layout: &SunburstLayout, active_idx: usize, seg_idx: usize) -> bool {
    if active_idx == seg_idx {
        return true;
    }
    // Check if seg_idx is an ancestor of active_idx.
    let mut cur = layout.segments.get(active_idx).and_then(|s| s.parent);
    while let Some(p) = cur {
        if p == seg_idx {
            return true;
        }
        cur = layout.segments.get(p).and_then(|s| s.parent);
    }
    // Check if active_idx is an ancestor of seg_idx.
    let mut cur = layout.segments.get(seg_idx).and_then(|s| s.parent);
    while let Some(p) = cur {
        if p == active_idx {
            return true;
        }
        cur = layout.segments.get(p).and_then(|s| s.parent);
    }
    false
}

/// Polar hit-test relative to the sunburst center `(dx, dy)` in CSS pixels.
pub fn hit_test(layout: &SunburstLayout, dx: f32, dy: f32, outer_radius: f32) -> Hit {
    if outer_radius <= 1.0 {
        return Hit::None;
    }
    let dist = dx.hypot(dy);
    let norm = dist / outer_radius;
    if norm <= CENTER_FRAC {
        return Hit::Center;
    }
    if norm > 1.0 {
        return Hit::None;
    }
    let Some(depth) = RING_STOPS
        .iter()
        .position(|(r_in, r_out)| norm >= *r_in && norm <= *r_out)
    else {
        return Hit::None;
    };
    let mut angle = (dy as f64).atan2(dx as f64);
    while angle < START_ANGLE {
        angle += TAU;
    }
    while angle >= START_ANGLE + TAU {
        angle -= TAU;
    }
    for seg in &layout.segments {
        if seg.depth == depth && angle >= seg.start_angle && angle <= seg.end_angle {
            return Hit::Segment(seg.index);
        }
    }
    Hit::None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::VolumeCapacity;
    use std::collections::HashMap;

    fn sample_disk_progress() -> Progress {
        let root = PathBuf::from("/");
        let users = PathBuf::from("/Users");
        let henrik = PathBuf::from("/Users/henrik");
        let apps = PathBuf::from("/Applications");
        let sys = PathBuf::from("/System");
        let mut children = HashMap::new();
        children.insert(
            root.clone(),
            vec![
                Item { path: users.clone(), allocated: 200_000_000_000, logical: 200_000_000_000, mtime: None, files: 1000, is_dir: true },
                Item { path: apps.clone(), allocated: 60_000_000_000, logical: 60_000_000_000, mtime: None, files: 500, is_dir: true },
                Item { path: sys.clone(), allocated: 40_000_000_000, logical: 40_000_000_000, mtime: None, files: 400, is_dir: true },
            ],
        );
        children.insert(
            users.clone(),
            vec![
                Item { path: henrik.clone(), allocated: 180_000_000_000, logical: 180_000_000_000, mtime: None, files: 900, is_dir: true },
                Item { path: PathBuf::from("/Users/Shared"), allocated: 20_000_000_000, logical: 20_000_000_000, mtime: None, files: 100, is_dir: true },
            ],
        );
        children.insert(
            henrik.clone(),
            vec![
                Item { path: PathBuf::from("/Users/henrik/Library"), allocated: 120_000_000_000, logical: 120_000_000_000, mtime: None, files: 600, is_dir: true },
                Item { path: PathBuf::from("/Users/henrik/Movies"), allocated: 60_000_000_000, logical: 60_000_000_000, mtime: None, files: 300, is_dir: true },
            ],
        );
        Progress {
            root,
            whole_disk: true,
            volume_name: Some("Macintosh HD".into()),
            volume_capacity: Some(VolumeCapacity {
                total: 1_000_000_000_000,
                statfs_free: 500_000_000_000,
                finder_free: 630_000_000_000,
                purgeable: 130_000_000_000,
            }),
            allocated: 300_000_000_000,
            logical: 300_000_000_000,
            files: 1900,
            finished: true,
            children,
            ..Default::default()
        }
    }

    #[test]
    fn volume_root_layout_has_valid_angles_nested_rings_and_hidden_space() {
        let p = sample_disk_progress();
        assert_eq!(default_scale(&p), ScaleMode::Disk);
        let layout = build(&p, Path::new("/"), ScaleMode::Disk, true);
        assert!(layout.at_volume_root);
        // 300 GB measured + 200 GB hidden = 500 GB used out of 1 TB total.
        assert_eq!(layout.center_bytes, 500_000_000_000);
        assert_eq!(layout.full_circle_bytes, 1_000_000_000_000);

        // Legend includes Users, Applications, System, and hidden space.
        assert!(layout.legend.iter().any(|r| r.label == "Users"));
        assert!(layout.legend.iter().any(|r| r.kind == SegmentKind::HiddenSpace && r.bytes == 200_000_000_000));

        // Every segment stays inside [START_ANGLE, START_ANGLE + TAU] and
        // every child stays strictly inside its parent's angular span.
        for seg in &layout.segments {
            assert!(seg.start_angle >= START_ANGLE - 1e-9);
            assert!(seg.end_angle <= START_ANGLE + TAU + 1e-9);
            assert!(seg.end_angle >= seg.start_angle);
            if let Some(parent_idx) = seg.parent {
                let parent = &layout.segments[parent_idx];
                assert_eq!(seg.depth, parent.depth + 1);
                assert!(seg.start_angle >= parent.start_angle - 1e-9);
                assert!(seg.end_angle <= parent.end_angle + 1e-9);
            }
        }

        // No overlapping segments on the same depth ring.
        for depth in 0..MAX_DEPTH {
            let mut ring: Vec<&Segment> = layout.segments.iter().filter(|s| s.depth == depth).collect();
            ring.sort_by(|a, b| a.start_angle.total_cmp(&b.start_angle));
            for w in ring.windows(2) {
                assert!(
                    w[0].end_angle <= w[1].start_angle + 1e-9,
                    "overlap on depth {depth}: {:?} vs {:?}",
                    w[0].label,
                    w[1].label
                );
            }
        }

        // Depth 2 (/Users/henrik/Library) exists.
        assert!(layout.segments.iter().any(|s| s.depth == 2 && s.label == "Library"));
    }

    #[test]
    fn subfolder_zoom_fills_full_circle_without_hidden_or_free_space() {
        let p = sample_disk_progress();
        let layout = build(&p, Path::new("/Users"), ScaleMode::Disk, true);
        assert!(!layout.at_volume_root);
        assert_eq!(layout.center_bytes, 200_000_000_000);
        assert!(!layout.segments.iter().any(|s| s.kind == SegmentKind::HiddenSpace));
        assert!(!layout.segments.iter().any(|s| s.kind == SegmentKind::FreeSpace));
        let depth0_span: f64 = layout
            .segments
            .iter()
            .filter(|s| s.depth == 0)
            .map(|s| s.end_angle - s.start_angle)
            .sum();
        assert!((depth0_span - TAU).abs() < 1e-6);
    }

    #[test]
    fn polar_hit_test_hits_center_rings_and_outside() {
        let p = sample_disk_progress();
        let layout = build(&p, Path::new("/"), ScaleMode::Disk, true);
        let r = 160.0f32;
        assert_eq!(hit_test(&layout, 0.0, 0.0, r), Hit::Center);
        assert_eq!(hit_test(&layout, 10.0, -10.0, r), Hit::Center);
        assert_eq!(hit_test(&layout, r + 5.0, 0.0, r), Hit::None);

        // Midpoint of Users (depth 0) should hit Users.
        let users = layout.segments.iter().find(|s| s.depth == 0 && s.label == "Users").unwrap();
        let mid_a = 0.5 * (users.start_angle + users.end_angle);
        let mid_r = 0.5 * (RING_STOPS[0].0 + RING_STOPS[0].1) * r;
        let hit = hit_test(&layout, mid_r * mid_a.cos() as f32, mid_r * mid_a.sin() as f32, r);
        assert_eq!(hit, Hit::Segment(users.index));

        // Midpoint of /Users/henrik/Library (depth 2) should hit Library and
        // relate cleanly up to Users via is_in_branch.
        let lib = layout.segments.iter().find(|s| s.depth == 2 && s.label == "Library").unwrap();
        let mid_a = 0.5 * (lib.start_angle + lib.end_angle);
        let mid_r = 0.5 * (RING_STOPS[2].0 + RING_STOPS[2].1) * r;
        let hit = hit_test(&layout, mid_r * mid_a.cos() as f32, mid_r * mid_a.sin() as f32, r);
        assert_eq!(hit, Hit::Segment(lib.index));
        assert!(is_in_branch(&layout, lib.index, users.index));
        assert!(is_in_branch(&layout, users.index, lib.index));
    }

    #[test]
    fn fill_scale_mode_fills_full_circle_on_sparse_disk() {
        let mut p = sample_disk_progress();
        p.volume_capacity = Some(VolumeCapacity {
            total: 2_000_000_000_000,
            statfs_free: 1_700_000_000_000,
            finder_free: 1_700_000_000_000,
            purgeable: 0,
        });
        assert_eq!(default_scale(&p), ScaleMode::Fill);
        let layout = build(&p, Path::new("/"), ScaleMode::Fill, true);
        assert!(layout.at_volume_root);
        assert!(!layout.segments.iter().any(|s| s.kind == SegmentKind::FreeSpace));
        let depth0_span: f64 = layout
            .segments
            .iter()
            .filter(|s| s.depth == 0)
            .map(|s| s.end_angle - s.start_angle)
            .sum();
        assert!((depth0_span - TAU).abs() < 1e-6);
    }
}
