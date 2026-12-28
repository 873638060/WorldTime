//! Single-widget taskbar snapping in physical pixels. Window discovery and the
//! decision to reset the anchor remain with the host.

const GAP: i64 = 8;

fn fit(left: i64, right: i64, desired: i64, width: i64, obstacles: &[[i32; 2]]) -> Option<i64> {
    // Index collisions separately. Enumerating candidates in sorted order
    // would change which obstacle wins a tie.
    let mut prefix = obstacles.to_vec();
    prefix.sort_unstable();
    let mut max_end = i32::MIN;
    for [start, end] in &mut prefix {
        if *start >= *end {
            return None;
        }
        max_end = max_end.max(*end);
        *end = max_end;
    }

    let edges = [left + GAP, right - width - GAP];
    let neighbors = obstacles
        .iter()
        .flat_map(|&[start, end]| [i64::from(start) - width - GAP, i64::from(end) + GAP]);
    edges
        .into_iter()
        .chain(neighbors)
        .filter(|&x| {
            if x < left || x + width > right {
                return false;
            }
            // Exactly GAP pixels is legal on either side. Among all obstacles
            // starting before the cutoff only the greatest end can matter.
            let n = prefix.partition_point(|b| i64::from(b[0]) - GAP < x + width);
            n == 0 || i64::from(prefix[n - 1][1]) + GAP <= x
        })
        .min_by_key(|&x| (x - desired).abs()) // first minimum, like Fit's strict '<'
}

/// Returns (visible x, unclamped offset from left). On failure the caller
/// keeps the previous anchor, including its previous width.
pub fn resolve(
    left: i32,
    right: i32,
    desired: i32,
    width: i32,
    anchor: Option<(i32, i32)>,
    obstacles: &[[i32; 2]],
) -> Option<(i32, i32)> {
    let (left, right, width) = (i64::from(left), i64::from(right), i64::from(width));
    if width <= 0 || width > right - left {
        return None;
    }
    let offset = match anchor {
        // A neighboring widget can move in response to us. Never re-scan it
        // while anchored. Preserve our right edge across temporary clipping.
        Some((offset, previous_width)) if previous_width > 0 => {
            i64::from(offset) + i64::from(previous_width) - width
        }
        Some(_) => return None,
        None => fit(left, right, i64::from(desired), width, obstacles)? - left,
    };
    let x = (left + offset).clamp(left, right - width);
    // The existing WinForms caller reserves Int32.MinValue for no space.
    if x == i64::from(i32::MIN) {
        return None;
    }
    Some((i32::try_from(x).ok()?, i32::try_from(offset).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_exact_eight_pixel_clearance() {
        assert_eq!(resolve(0, 108, 9, 100, None, &[]), Some((8, 8)));
        assert_eq!(resolve(0, 107, 9, 100, None, &[]), None);
        assert_eq!(
            resolve(0, 300, 0, 80, None, &[[0, 80], [176, 300]]),
            Some((88, 88))
        );
        assert_eq!(resolve(0, 300, 0, 80, None, &[[0, 80], [175, 300]]), None);
        assert_eq!(
            resolve(0, 600, 220, 80, None, &[[200, 300]]),
            Some((308, 308))
        );
    }

    #[test]
    fn negative_screen_coordinates_keep_a_relative_offset() {
        assert_eq!(resolve(-1800, 0, -500, 324, None, &[]), Some((-332, 1468)));
        assert_eq!(
            resolve(-1000, 0, -390, 80, None, &[[-300, -200]]),
            Some((-388, 612))
        );
    }

    #[test]
    fn ties_follow_edges_then_original_obstacle_order() {
        assert_eq!(resolve(0, 400, 160, 80, None, &[]), Some((8, 8)));
        // Left edge at 8 ties the first obstacle's left candidate at 112.
        assert_eq!(resolve(0, 800, 60, 80, None, &[[200, 300]]), Some((8, 8)));
        let a = [200, 300];
        let b = [500, 600];
        assert_eq!(resolve(0, 800, 360, 80, None, &[a, b]), Some((308, 308)));
        assert_eq!(resolve(0, 800, 360, 80, None, &[b, a]), Some((412, 412)));
        assert_eq!(resolve(0, 800, 210, 80, None, &[a]), Some((112, 112)));
    }

    #[test]
    fn wider_earlier_obstacle_still_blocks_nested_edges() {
        let blocks = [[350, 375], [200, 500], [501, 560], [350, 375]];
        assert_eq!(resolve(0, 800, 383, 80, None, &blocks), Some((568, 568)));
    }

    #[test]
    fn anchored_frames_ignore_changes_until_reset() {
        let initial = resolve(0, 1000, 610, 80, None, &[[700, 800]]);
        assert_eq!(initial, Some((612, 612)));
        let anchor = Some((612, 80));
        for i in 0..10_000 {
            let other = 696 - i % 8;
            assert_eq!(
                resolve(0, 1000, i, 80, anchor, &[[612, 692], [other, other + 80]]),
                initial
            );
        }
        assert_eq!(resolve(0, 1000, 820, 140, anchor, &[]), Some((552, 552)));
        assert_eq!(
            resolve(0, 1000, 820, 80, None, &[[700, 800]]),
            Some((808, 808))
        );
    }

    #[test]
    fn resize_restores_unclamped_position_on_both_sides() {
        let (x, clipped) = resolve(-100, 900, 0, 140, Some((8, 80)), &[]).unwrap();
        assert_eq!((x, clipped), (-100, -52));
        assert_eq!(
            resolve(-100, 900, 0, 80, Some((clipped, 140)), &[]),
            Some((-92, 8))
        );
        assert_eq!(
            resolve(0, 500, 0, 80, Some((612, 80)), &[]),
            Some((420, 612))
        );
        assert_eq!(
            resolve(0, 1000, 0, 80, Some((612, 80)), &[]),
            Some((612, 612))
        );
    }

    #[test]
    fn invalid_dimensions_obstacles_and_excess_width() {
        assert_eq!(resolve(0, 100, 10, 0, None, &[]), None);
        assert_eq!(resolve(100, 0, 10, 80, None, &[]), None);
        assert_eq!(resolve(0, 100, 10, 101, None, &[]), None);
        assert_eq!(resolve(0, 100, 10, 101, Some((8, 80)), &[]), None);
        assert_eq!(resolve(0, 100, 10, 80, Some((8, 0)), &[]), None);
        assert_eq!(resolve(0, 100, 10, 80, None, &[[40, 40]]), None);
        assert_eq!(resolve(0, 100, 10, 80, None, &[[40, 30]]), None);
    }

    #[test]
    fn extreme_coordinates_do_not_wrap() {
        let (lo, hi) = (i32::MIN, i32::MAX);
        assert_eq!(
            resolve(lo, lo + 100, hi, 80, None, &[]),
            Some((lo + 12, 12))
        );
        assert_eq!(resolve(hi - 100, hi, lo, 80, None, &[]), Some((hi - 92, 8)));
        assert_eq!(resolve(lo, hi, 0, 80, None, &[[lo, hi]]), None);
        assert_eq!(resolve(lo, lo + 100, 0, 100, Some((0, 100)), &[]), None);
        assert_eq!(resolve(0, 100, 0, 80, Some((hi, 81)), &[]), None);
        assert_eq!(resolve(0, 100, 0, 80, Some((lo, 79)), &[]), None);
        assert_eq!(resolve(lo, hi, hi, 80, None, &[]), None); // offset exceeds i32
    }
}
