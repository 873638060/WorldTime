//! Windows supplies time-zone rules and case-insensitive name groups.
//! All tick values use .NET's 100 ns units from 0001-01-01.

use std::collections::HashSet;

const MINUTE: i64 = 600_000_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const MAX_TICKS: i64 = 3_155_378_975_999_999_999;

fn offset_ticks(minutes: i32) -> Option<i64> {
    (-840..=840)
        .contains(&minutes)
        .then_some(i64::from(minutes) * MINUTE)
}

fn valid_ticks(ticks: i64) -> Option<i64> {
    (0..=MAX_TICKS).contains(&ticks).then_some(ticks)
}

/// City wall time, calendar-day difference from the host, and daytime flag.
pub fn project(
    utc_ticks: i64,
    offset_minutes: i32,
    local_offset_minutes: i32,
) -> Option<(i64, i32, bool)> {
    valid_ticks(utc_ticks)?;
    let city = valid_ticks(utc_ticks + offset_ticks(offset_minutes)?)?;
    let local = valid_ticks(utc_ticks + offset_ticks(local_offset_minutes)?)?;
    let days = (city / DAY - local / DAY) as i32;
    let daytime = (6 * HOUR..18 * HOUR).contains(&(city % DAY));
    Some((city, days, daytime))
}

/// A skipped wall time has no candidate. During a fold the larger offset
/// yields the earlier UTC instant, regardless of the Windows enumeration order.
pub fn resolve(wall_ticks: i64, offsets: &[i32], second: bool) -> Option<i64> {
    valid_ticks(wall_ticks)?;
    let offset = match *offsets {
        [only] => offset_ticks(only)?,
        [a, b] if a != b => {
            let (a, b) = (offset_ticks(a)?, offset_ticks(b)?);
            if second {
                a.min(b)
            } else {
                a.max(b)
            }
        }
        _ => return None,
    };
    valid_ticks(wall_ticks - offset)
}

/// Each row contains its OrdinalIgnoreCase name group and taskbar pin flag.
/// Invalid names are rejected before list-level checks, as in the city editor.
pub fn validate_cities(rows: &[(i32, bool)]) -> i32 {
    if rows.iter().any(|&(group, _)| group < 0) {
        return 3;
    }
    if rows.iter().filter(|row| row.1).count() != 2 {
        return 1;
    }
    let mut seen = HashSet::with_capacity(rows.len());
    if rows.iter().any(|&(group, _)| !seen.insert(group)) {
        return 2;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAN_15: i64 = 639_040_320_000_000_000; // 2026-01-15 00:00
    const MAR_08: i64 = 639_085_248_000_000_000;
    const JUL_15: i64 = 639_196_704_000_000_000;
    const NOV_01: i64 = 639_290_880_000_000_000;

    #[test]
    fn five_cities_at_0300_utc_relative_to_shenzhen() {
        // Mexico City, Los Angeles, Shenzhen, Tijuana, Laredo.
        for (date, offsets, hours) in [
            (JAN_15, [-360, -480, 480, -480, -360], [21, 19, 11, 19, 21]),
            (JUL_15, [-360, -420, 480, -420, -300], [21, 20, 11, 20, 22]),
        ] {
            for (offset, hour) in offsets.into_iter().zip(hours) {
                let days = if offset < 0 { -1 } else { 0 };
                let wall = date + i64::from(days) * DAY + hour * HOUR;
                assert_eq!(
                    project(date + 3 * HOUR, offset, 480),
                    Some((wall, days, hour == 11))
                );
            }
        }
    }

    #[test]
    fn comparison_uses_calendar_dates_even_across_the_date_line() {
        let instant = JAN_15 + 11 * HOUR;
        assert_eq!(
            project(instant, 840, -720),
            Some((JAN_15 + 25 * HOUR, 2, false))
        );
        assert_eq!(
            project(instant, -720, 840),
            Some((JAN_15 - HOUR, -2, false))
        );
        assert_eq!(project(JAN_15, 0, -1), Some((JAN_15, 1, false)));
    }

    #[test]
    fn day_boundaries_are_exact_in_city_time() {
        for (wall, sun) in [
            (6 * HOUR - 1, false),
            (6 * HOUR, true),
            (18 * HOUR - 1, true),
            (18 * HOUR, false),
        ] {
            let utc = JAN_15 + wall - 345 * MINUTE;
            assert_eq!(project(utc, 345, 0), Some((JAN_15 + wall, 0, sun)));
            assert_eq!(resolve(JAN_15 + wall, &[345], true), Some(utc));
        }
    }

    #[test]
    fn los_angeles_spring_gap() {
        let transition = MAR_08 + 10 * HOUR;
        assert_eq!(
            resolve(MAR_08 + 2 * HOUR - 1, &[-480], false),
            Some(transition - 1)
        );
        for minute in [120, 150, 179] {
            assert_eq!(resolve(MAR_08 + minute * MINUTE, &[], false), None);
        }
        assert_eq!(resolve(MAR_08 + 3 * HOUR, &[-420], false), Some(transition));
    }

    #[test]
    fn los_angeles_fall_fold_and_non_hour_folds() {
        let wall = NOV_01 + 90 * MINUTE;
        for offsets in [[-480, -420], [-420, -480]] {
            assert_eq!(resolve(wall, &offsets, false), Some(NOV_01 + 510 * MINUTE));
            assert_eq!(resolve(wall, &offsets, true), Some(NOV_01 + 570 * MINUTE));
        }
        assert_eq!(resolve(wall, &[630, 660], false), Some(wall - 660 * MINUTE));
        assert_eq!(resolve(wall, &[630, 660], true), Some(wall - 630 * MINUTE));
    }

    #[test]
    fn rejects_unrepresentable_datetimes_and_malformed_candidates() {
        assert_eq!(project(0, 0, 0), Some((0, 0, false)));
        assert_eq!(resolve(MAX_TICKS, &[0], false), Some(MAX_TICKS));
        assert_eq!(project(0, -1, 0), None);
        assert_eq!(project(MAX_TICKS, 0, 1), None);
        assert_eq!(resolve(0, &[1], false), None);
        assert_eq!(resolve(MAX_TICKS, &[-1], false), None);
        for ticks in [i64::MIN, -1, MAX_TICKS + 1, i64::MAX] {
            assert_eq!(project(ticks, 1, 0), None);
            assert_eq!(resolve(ticks, &[1], false), None);
        }
        for offset in [i32::MIN, -841, 841, i32::MAX] {
            assert_eq!(project(JAN_15, offset, 0), None);
            assert_eq!(project(JAN_15, 0, offset), None);
            assert_eq!(resolve(JAN_15, &[0, offset], false), None);
        }
        assert_eq!(resolve(JAN_15, &[0, 0], false), None);
        assert_eq!(resolve(JAN_15, &[0, 60, 120], false), None);
    }

    #[test]
    fn exactly_two_pins_and_distinct_valid_name_groups() {
        assert_eq!(validate_cities(&[(0, true), (7, false), (1, true)]), 0);
        assert_eq!(validate_cities(&[]), 1);
        assert_eq!(validate_cities(&[(0, true), (1, false)]), 1);
        assert_eq!(validate_cities(&[(0, true), (1, true), (2, true)]), 1);
        assert_eq!(validate_cities(&[(1, true), (1, true), (0, false)]), 2);
        assert_eq!(validate_cities(&[(1, true), (0, true), (1, false)]), 2);
        assert_eq!(validate_cities(&[(1, true), (-1, true)]), 3);
    }
}
