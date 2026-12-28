//! KY.Pair1 geometry and persistence. Both windows use physical pixels.

const GAP: i64 = 8;
const JOIN_DISTANCE: i64 = 24;

/// Choose the nearest free interval for the whole group. During tracking
/// clamp to its interior, otherwise dock on one of its two outer edges.
pub fn fit(
    left: i32,
    right: i32,
    width: i32,
    desired: i32,
    tracking: bool,
    preferred: Option<bool>,
    obstacles: &[[i32; 2]],
) -> Option<(i32, bool)> {
    let mut lo = i64::from(left) + GAP;
    let width = i64::from(width);
    let limit = i64::from(right) - width - GAP;
    if width <= 0 || lo > limit {
        return None;
    }
    let mut sorted: Vec<_> = obstacles
        .iter()
        .copied()
        .filter(|&[start, end]| start < end && end > left && start < right)
        .collect();
    sorted.sort_unstable();
    let desired = i64::from(desired);
    let mut best = None;
    let mut distance = i64::MAX;
    // The final sentinel closes the last interval without another allocation.
    for [start, end] in sorted.into_iter().chain([[right, right]]) {
        let hi = (i64::from(start) - GAP - width).min(limit);
        if lo <= hi {
            let clamped = desired.clamp(lo, hi);
            let d = (desired - clamped).abs();
            if d < distance {
                distance = d;
                let at_left = preferred.unwrap_or((desired - lo).abs() < (desired - hi).abs());
                let x = if tracking {
                    clamped
                } else if at_left {
                    lo
                } else {
                    hi
                };
                best = Some((x as i32, at_left));
            }
        }
        lo = lo.max(i64::from(end) + GAP);
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dock {
    pub clock_first: bool,
    pub left_edge: bool,
    /// Relative to the monitor left edge, or -1 to follow a moving tray.
    pub offset: i32,
}

#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Idle,
    Clock(i32),
    Battery(i32),
}

#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub clock: i32,
    pub battery: i32,
    pub dock: Dock,
}

impl Dock {
    pub fn decode(text: &str, screen: &str) -> Option<Self> {
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        if lines.next()? != screen {
            return None;
        }
        let clock_first = match lines.next()? {
            "clock" => true,
            "battery" => false,
            _ => return None,
        };
        let left_edge = match lines.next()? {
            "left" => true,
            "right" => false,
            _ => return None,
        };
        let offset = lines.next()?.trim().parse().ok()?;
        if !(-1..1_000_000).contains(&offset) || lines.next().is_some() {
            return None;
        }
        Some(Self {
            clock_first,
            left_edge,
            offset,
        })
    }

    pub fn encode(self, screen: &str) -> String {
        format!(
            "{}\r\n{}\r\n{}\r\n{}\r\n",
            screen,
            if self.clock_first { "clock" } else { "battery" },
            if self.left_edge { "left" } else { "right" },
            self.offset
        )
    }

    /// Check both the visible and requested clock positions because the
    /// process launched first may already have snapped away from the other.
    pub fn join(
        visible: Option<i32>,
        proposed: i32,
        clock_width: i32,
        battery_x: i32,
        battery_width: i32,
    ) -> Option<Self> {
        if clock_width <= 0 || battery_width <= 0 {
            return None;
        }
        let (b, bw, cw) = (
            i64::from(battery_x),
            i64::from(battery_width),
            i64::from(clock_width),
        );
        let x = visible
            .into_iter()
            .chain([proposed])
            .map(i64::from)
            .find(|&x| x <= b + bw + JOIN_DISTANCE && x + cw >= b - JOIN_DISTANCE)?;
        Some(Self {
            clock_first: x + cw / 2 < b + bw / 2,
            left_edge: false,
            offset: -1,
        })
    }

    /// Use the original order to interpret the pointer, then swap in place.
    /// Persist the returned dock only on initial join, release or explicit swap.
    pub fn layout(
        self,
        area: [i32; 2],
        sizes: [i32; 2],
        motion: Motion,
        tracking: bool,
        swap: bool,
        obstacles: &[[i32; 2]],
    ) -> Option<Placement> {
        let [left, right] = area;
        let [cw, bw] = sizes.map(i64::from);
        if cw <= 0 || bw <= 0 {
            return None;
        }
        let total = i32::try_from(cw + GAP + bw).ok()?;
        let tray = i64::from(right) - i64::from(total) - GAP;
        let desired = match motion {
            Motion::Idle if self.offset == -1 => tray,
            Motion::Idle => i64::from(left) + i64::from(self.offset),
            Motion::Clock(x) => i64::from(x) - if self.clock_first { 0 } else { bw + GAP },
            Motion::Battery(x) => i64::from(x) - if self.clock_first { cw + GAP } else { 0 },
        };
        let desired = desired.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let preferred = matches!(motion, Motion::Idle).then_some(self.left_edge);
        let (start, left_edge) = fit(left, right, total, desired, tracking, preferred, obstacles)?;
        let clock_first = self.clock_first ^ swap;
        let offset = if !left_edge && i64::from(start) == tray {
            -1
        } else {
            start.checked_sub(left)?
        };
        let dock = Self {
            clock_first,
            left_edge,
            offset,
        };
        let clock = if clock_first {
            start
        } else {
            start + (bw + GAP) as i32
        };
        let battery = if clock_first {
            start + (cw + GAP) as i32
        } else {
            start
        };
        Some(Placement {
            clock,
            battery,
            dock,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: Dock = Dock {
        clock_first: false,
        left_edge: false,
        offset: -1,
    };

    #[test]
    fn reference_fits_follow_outer_edges_and_drag() {
        let icons = [[994, 1567]];
        let f = |x, tracking| fit(0, 2203, 324, x, tracking, None, &icons);
        assert_eq!(f(1748, false), Some((1871, false)));
        assert_eq!(f(1610, false), Some((1575, true)));
        assert_eq!(f(1748, true), Some((1748, false)));
        assert_eq!(
            fit(-1800, 0, 324, -500, false, None, &icons),
            Some((-332, false))
        );
        assert_eq!(fit(0, 2203, 2300, 0, false, None, &icons), None);
    }

    #[test]
    fn merged_obstacles_ties_and_exact_clearance() {
        let blocks = [[200, 380], [0, 84], [45, 100], [20, 21], [230, 300]];
        assert_eq!(
            fit(0, 380, 84, 110, false, None, &blocks),
            Some((108, false))
        );
        assert_eq!(fit(0, 380, 85, 110, false, None, &blocks), None);
        assert_eq!(fit(0, 400, 80, 160, false, None, &[]), Some((312, false)));
        assert_eq!(
            fit(0, 400, 80, 300, false, Some(true), &[]),
            Some((8, true))
        );
        assert_eq!(
            fit(0, 400, 80, 160, false, None, &[[180, 220]]),
            Some((92, false))
        );
    }

    #[test]
    fn activation_distance_and_start_order() {
        assert!(Dock::join(None, 95, 80, 200, 120).is_none());
        assert!(Dock::join(None, 96, 80, 200, 120).unwrap().clock_first);
        assert!(Dock::join(Some(850), 96, 80, 200, 120).unwrap().clock_first);
        assert!(!Dock::join(Some(344), 96, 80, 200, 120).unwrap().clock_first);
        assert!(Dock::join(None, 345, 80, 200, 120).is_none());
    }

    #[test]
    fn both_drag_sources_and_swap_keep_group_together() {
        for clock_first in [true, false] {
            let state = Dock {
                clock_first,
                ..RIGHT
            };
            let (cx, bx) = if clock_first { (300, 388) } else { (428, 300) };
            for input in [Motion::Clock(cx), Motion::Battery(bx)] {
                let place = |tracking, swap| {
                    state
                        .layout([0, 1000], [80, 120], input, tracking, swap, &[])
                        .unwrap()
                };
                let moving = place(true, false);
                assert_eq!((moving.clock, moving.battery), (cx, bx));
                let release = place(false, true);
                assert_eq!(release.dock.clock_first, !clock_first);
                assert_eq!(release.dock.offset, 8);
                assert!(release.dock.left_edge);
                let swapped = if clock_first { (136, 8) } else { (8, 96) };
                assert_eq!((release.clock, release.battery), swapped);
            }
        }
    }

    #[test]
    fn tray_and_saved_edge_follow_resize_on_negative_monitor() {
        let place = |state: Dock, right| {
            state
                .layout([-1000, right], [80, 120], Motion::Idle, false, false, &[])
                .unwrap()
        };
        let initial = place(RIGHT, 0);
        assert_eq!(initial.dock, RIGHT);
        assert_eq!(initial.clock, -88);
        assert_eq!(place(initial.dock, -100).clock, -188);
        let left = Dock {
            offset: 8,
            left_edge: true,
            ..RIGHT
        };
        assert_eq!(place(left, -100).battery, -992);
        let blocked = RIGHT
            .layout(
                [0, 1000],
                [80, 120],
                Motion::Idle,
                false,
                false,
                &[[700, 1000]],
            )
            .unwrap();
        assert_eq!(blocked.dock.offset, 484);
    }

    #[test]
    fn settings_roundtrip_and_invalid_records() {
        let text = RIGHT.encode("monitor1");
        assert_eq!(Dock::decode(&text, "monitor1"), Some(RIGHT));
        assert_eq!(
            Dock::decode(&format!("\u{feff}{text}"), "monitor1"),
            Some(RIGHT)
        );
        assert_eq!(Dock::decode(&text, "monitor2"), None);
        for invalid in ["-2", "1000000", "1\nmore", "abc"] {
            assert_eq!(Dock::decode(&text.replace("-1", invalid), "monitor1"), None);
        }
    }

    #[test]
    fn dimensions_do_not_wrap() {
        let (lo, hi) = (i32::MIN, i32::MAX);
        assert_eq!(
            fit(lo, lo + 116, 100, hi, false, None, &[]),
            Some((lo + 8, false))
        );
        assert_eq!(fit(hi - 115, hi, 100, lo, false, None, &[]), None);
        assert_eq!(fit(0, 500, 0, 0, false, None, &[]), None);
        assert!(RIGHT
            .layout([0, hi], [hi, 200], Motion::Idle, false, false, &[])
            .is_none());
    }
}
