//! Squarified treemap layout normalized to `[0.0, 1.0]` coordinates so UI tiles
//! scale smoothly with the window width via relative positioning.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// Original index in the caller's slice.
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub value: u64,
}

/// Lay out `(index, weight)` pairs into non-overlapping normalized rectangles
/// covering `[0, 1] × [0, 1]`. `aspect` is the nominal `width / height` of the
/// container (e.g. `2.2`) so rows choose good visual squareness.
pub fn layout(items: &[(usize, u64)], aspect: f32) -> Vec<Tile> {
    let aspect = aspect.clamp(0.25, 8.0);
    let mut nonzero: Vec<(usize, u64)> = items.iter().copied().filter(|&(_, v)| v > 0).collect();
    if nonzero.is_empty() {
        return Vec::new();
    }
    nonzero.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let total: f64 = nonzero.iter().map(|&(_, v)| v as f64).sum();
    if total <= 0.0 {
        return Vec::new();
    }

    // Work in nominal coordinates `[0, aspect] × [0, 1]` so total area == `aspect`.
    let total_area = aspect as f64;
    let areas: Vec<(usize, u64, f64)> = nonzero
        .into_iter()
        .map(|(idx, val)| (idx, val, (val as f64 / total) * total_area))
        .collect();

    let mut out = Vec::with_capacity(areas.len());
    let mut rx = 0.0f64;
    let mut ry = 0.0f64;
    let mut rw = aspect as f64;
    let mut rh = 1.0f64;

    let mut i = 0usize;
    while i < areas.len() && rw > 1e-9 && rh > 1e-9 {
        let short = rw.min(rh);
        let mut row_end = i + 1;
        let mut row_sum = areas[i].2;
        let mut best = worst_ratio(&areas[i..row_end], row_sum, short);

        while row_end < areas.len() {
            let next_sum = row_sum + areas[row_end].2;
            let cand = worst_ratio(&areas[i..=row_end], next_sum, short);
            if cand <= best {
                row_sum = next_sum;
                best = cand;
                row_end += 1;
            } else {
                break;
            }
        }

        // Lay out this row along the shorter side of the remaining rectangle.
        if rw >= rh {
            let strip_w = (row_sum / rh).min(rw);
            let mut cy = ry;
            for &(idx, val, area) in &areas[i..row_end] {
                let th = if strip_w > 1e-12 {
                    (area / strip_w).min((ry + rh - cy).max(0.0))
                } else {
                    0.0
                };
                out.push(Tile {
                    index: idx,
                    x: (rx / aspect as f64) as f32,
                    y: cy as f32,
                    w: (strip_w / aspect as f64) as f32,
                    h: th as f32,
                    value: val,
                });
                cy += th;
            }
            rx += strip_w;
            rw = (rw - strip_w).max(0.0);
        } else {
            let strip_h = (row_sum / rw).min(rh);
            let mut cx = rx;
            for &(idx, val, area) in &areas[i..row_end] {
                let tw = if strip_h > 1e-12 {
                    (area / strip_h).min((rx + rw - cx).max(0.0))
                } else {
                    0.0
                };
                out.push(Tile {
                    index: idx,
                    x: (cx / aspect as f64) as f32,
                    y: ry as f32,
                    w: (tw / aspect as f64) as f32,
                    h: strip_h as f32,
                    value: val,
                });
                cx += tw;
            }
            ry += strip_h;
            rh = (rh - strip_h).max(0.0);
        }
        i = row_end;
    }
    out
}

fn worst_ratio(row: &[(usize, u64, f64)], sum: f64, short: f64) -> f64 {
    if row.is_empty() || sum <= 0.0 || short <= 0.0 {
        return f64::INFINITY;
    }
    let min_a = row.iter().map(|r| r.2).fold(f64::INFINITY, f64::min);
    let max_a = row.iter().map(|r| r.2).fold(0.0f64, f64::max);
    let s2 = sum * sum;
    let w2 = short * short;
    if min_a <= 0.0 {
        return f64::INFINITY;
    }
    (w2 * max_a / s2).max(s2 / (w2 * min_a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_zero_values_are_omitted() {
        assert!(layout(&[], 2.0).is_empty());
        assert!(layout(&[(0, 0), (1, 0)], 2.0).is_empty());
        let tiles = layout(&[(0, 0), (1, 100), (2, 0)], 2.0);
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].index, 1);
        assert!((tiles[0].x - 0.0).abs() < 1e-5);
        assert!((tiles[0].y - 0.0).abs() < 1e-5);
        assert!((tiles[0].w - 1.0).abs() < 1e-5);
        assert!((tiles[0].h - 1.0).abs() < 1e-5);
    }

    #[test]
    fn tiles_do_not_overlap_and_preserve_area_proportions() {
        let weights = [500u64, 300, 120, 80, 50, 40, 20, 15, 10, 5];
        let input: Vec<(usize, u64)> = weights.iter().copied().enumerate().collect();
        let tiles = layout(&input, 2.2);
        assert_eq!(tiles.len(), weights.len());

        let total_w: f64 = weights.iter().map(|&w| w as f64).sum();
        let mut total_area = 0.0f64;
        for t in &tiles {
            assert!(t.x >= -1e-5 && t.y >= -1e-5);
            assert!(t.x + t.w <= 1.0 + 1e-4);
            assert!(t.y + t.h <= 1.0 + 1e-4);
            assert!(t.w > 0.0 && t.h > 0.0);
            let area = (t.w as f64) * (t.h as f64);
            let expected = t.value as f64 / total_w;
            assert!(
                (area - expected).abs() < 1e-3,
                "tile {} area {} != expected {}",
                t.index,
                area,
                expected
            );
            total_area += area;
        }
        assert!((total_area - 1.0).abs() < 1e-3);

        for a in 0..tiles.len() {
            for b in (a + 1)..tiles.len() {
                let ta = tiles[a];
                let tb = tiles[b];
                let ox = (ta.x + ta.w).min(tb.x + tb.w) - ta.x.max(tb.x);
                let oy = (ta.y + ta.h).min(tb.y + tb.h) - ta.y.max(tb.y);
                assert!(
                    ox <= 1e-4 || oy <= 1e-4,
                    "tiles {} and {} overlap by ({}, {})",
                    ta.index,
                    tb.index,
                    ox,
                    oy
                );
            }
        }
    }
}
