//! Windows owns the time-zone database. The shared clock core chooses fold
//! occurrences, compares local calendar dates and validates the taskbar pins.
use crate::clock;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Time::*;

const EPOCH: i64 = 504_911_232_000_000_000; // 1601-01-01 in .NET ticks
const MINUTE: i64 = 600_000_000;
const CITIES: &str = "settings.txt.cities";
type Rules = DYNAMIC_TIME_ZONE_INFORMATION;

#[derive(Clone, Debug, PartialEq)]
pub struct City {
    pub name: String,
    pub zone: String,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LocalTime {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub weekday: i32,
    pub offset: i32,
    pub days: i32,
    pub sun: bool,
}

pub fn zones() -> Vec<Zone> {
    catalog().iter().map(|(zone, _)| zone.clone()).collect()
}

pub fn standard_name(id: &str) -> Option<String> {
    rules(id).map(|zone| text(&zone.StandardName))
}

pub fn local_zone_id() -> String {
    host().map(|z| text(&z.TimeZoneKeyName)).unwrap_or_default()
}

pub fn now_ticks() -> i64 {
    let mut ft = FILETIME::default();
    unsafe { GetSystemTimeAsFileTime(&mut ft) };
    ticks(ft)
}

pub fn local(utc: i64) -> LocalTime {
    let offset = host().and_then(|rules| offset_at(utc, &rules)).unwrap_or(0);
    display(utc, offset, offset).unwrap_or_default()
}

pub fn project(utc: i64, zone: &str) -> Option<LocalTime> {
    display(
        utc,
        offset_at(utc, rules(zone)?)?,
        offset_at(utc, &host()?)?,
    )
}

pub fn resolve(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: bool,
) -> Option<i64> {
    let wall = SYSTEMTIME {
        wYear: year.try_into().ok()?,
        wMonth: month.try_into().ok()?,
        wDay: day.try_into().ok()?,
        wHour: hour.try_into().ok()?,
        wMinute: minute.try_into().ok()?,
        ..SYSTEMTIME::default()
    };
    resolve_in(&wall, &host()?, second)
}

pub fn defaults() -> Vec<City> {
    [
        ("墨西哥城", "Central Standard Time (Mexico)", true),
        ("洛杉矶", "Pacific Standard Time", true),
        ("深圳", "China Standard Time", false),
        ("蒂华纳", "Pacific Standard Time (Mexico)", false),
        ("拉雷多", "Central Standard Time", false),
    ]
    .into_iter()
    .map(|(name, zone, pinned)| City {
        name: name.into(),
        zone: zone.into(),
        pinned,
    })
    .collect()
}

pub fn validate(rows: &[City]) -> Result<(), String> {
    let mut names: Vec<Vec<u16>> = Vec::new();
    let mut groups = Vec::with_capacity(rows.len());
    for row in rows {
        let name = row.name.trim();
        let wide: Vec<u16> = name.encode_utf16().collect();
        if wide.is_empty() || wide.len() > 20 || name.chars().any(char::is_control) {
            return Err("城市名请用 1 至 20 个字符。".into());
        }
        if rules(&row.zone).is_none() {
            return Err(format!("找不到 Windows 时区：{}", row.zone));
        }
        let group = names
            .iter()
            .position(|old| unsafe {
                CompareStringOrdinal(
                    old.as_ptr(),
                    old.len() as i32,
                    wide.as_ptr(),
                    wide.len() as i32,
                    1,
                ) == CSTR_EQUAL
            })
            .unwrap_or(names.len());
        if group == names.len() {
            names.push(wide);
        }
        groups.push((group as i32, row.pinned));
    }
    match clock::validate_cities(&groups) {
        0 => Ok(()),
        1 => Err("请勾选两座任务栏城市。".into()),
        2 => Err("城市名称不能重复。".into()),
        _ => Err("城市名称无效。".into()),
    }
}

pub fn load_cities(folder: &Path) -> Result<Vec<City>, String> {
    let contents = match fs::read_to_string(folder.join(CITIES)) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(defaults()),
        Err(e) => return Err(format!("读取城市列表失败：{e}")),
    };
    let mut rows = Vec::new();
    for (i, line) in contents.trim_start_matches('\u{feff}').lines().enumerate() {
        let mut fields = line.split('\t');
        match (fields.next(), fields.next(), fields.next(), fields.next()) {
            (Some(name), Some(zone), Some(pin @ ("1" | "0")), None) => rows.push(City {
                name: name.trim().to_owned(),
                zone: zone.to_owned(),
                pinned: pin == "1",
            }),
            _ => return Err(format!("城市列表第 {} 行格式无效。", i + 1)),
        }
    }
    validate(&rows)?;
    Ok(rows)
}

pub fn save_cities(folder: &Path, rows: &[City]) -> Result<(), String> {
    validate(rows)?;
    write_cities(folder, rows).map_err(|e| format!("保存城市列表失败：{e}"))
}

pub fn self_test() -> Result<(), String> {
    validate(&defaults())?;
    check_windows_times()
}

fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

fn label(id: &str, zone: &Rules) -> String {
    let path = format!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Time Zones\\{id}\0");
    let path: Vec<_> = path.encode_utf16().collect();
    let mut key = null_mut();
    // Use the same localized region list as Windows for city searches.
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) == 0 {
            let mut buf = [0u16; 512];
            let size = std::mem::size_of_val(&buf) as u32;
            let mut bytes = size;
            let ok = RegLoadMUIStringW(
                key,
                w!("MUI_Display"),
                buf.as_mut_ptr(),
                size,
                null_mut(),
                0,
                null(),
            ) == 0
                || RegGetValueW(
                    key,
                    null(),
                    w!("Display"),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut bytes,
                ) == 0;
            RegCloseKey(key);
            if ok && buf[0] != 0 {
                return text(&buf);
            }
        }
    }
    let minutes = zone.Bias.unsigned_abs();
    let sign = if zone.Bias > 0 { '-' } else { '+' };
    format!(
        "(UTC{sign}{:02}:{:02}) {}",
        minutes / 60,
        minutes % 60,
        text(&zone.StandardName)
    )
}

fn catalog() -> &'static [(Zone, Rules)] {
    static CATALOG: OnceLock<Vec<(Zone, Rules)>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut entries = Vec::new();
        for i in 0.. {
            let mut zone = Rules::default();
            if unsafe { EnumDynamicTimeZoneInformation(i, &mut zone) } != 0 {
                break;
            }
            let id = text(&zone.TimeZoneKeyName);
            if !id.is_empty() {
                entries.push((
                    Zone {
                        label: label(&id, &zone),
                        id,
                    },
                    zone,
                ));
            }
        }
        entries.sort_by_key(|(_, zone)| std::cmp::Reverse(zone.Bias));
        entries
    })
}

fn rules(id: &str) -> Option<&'static Rules> {
    catalog()
        .iter()
        .find(|(zone, _)| zone.id.eq_ignore_ascii_case(id))
        .map(|(_, zone)| zone)
}

fn host() -> Option<Rules> {
    let mut zone = Rules::default();
    // Unlike the catalog, the active zone can change while the clock runs.
    (unsafe { GetDynamicTimeZoneInformation(&mut zone) } != TIME_ZONE_ID_INVALID).then_some(zone)
}

fn ticks(ft: FILETIME) -> i64 {
    EPOCH + (i64::from(ft.dwHighDateTime) << 32) + i64::from(ft.dwLowDateTime)
}

fn system_time(value: i64) -> Option<SYSTEMTIME> {
    if !(EPOCH..=3_155_378_975_999_999_999).contains(&value) {
        return None;
    }
    let raw = value - EPOCH;
    let ft = FILETIME {
        dwLowDateTime: raw as u32,
        dwHighDateTime: (raw >> 32) as u32,
    };
    let mut time = SYSTEMTIME::default();
    (unsafe { FileTimeToSystemTime(&ft, &mut time) } != 0).then_some(time)
}

fn wall_ticks(time: &SYSTEMTIME) -> Option<i64> {
    let mut ft = FILETIME::default();
    if time.wYear > 9999 || unsafe { SystemTimeToFileTime(time, &mut ft) } == 0 {
        return None;
    }
    Some(ticks(ft))
}

fn offset_at(utc: i64, zone: &Rules) -> Option<i32> {
    let instant = system_time(utc)?;
    // The Ex API can still apply daylight transitions when only the disabled
    // flag is present. The host's opt-out always means fixed standard time.
    if zone.DynamicDaylightTimeDisabled {
        return zone.Bias.checked_add(zone.StandardBias)?.checked_neg();
    }
    let mut city = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(zone, &instant, &mut city) } == 0 {
        return None;
    }
    // Both SYSTEMTIME values have millisecond precision. Never round an offset
    // against the original 100 ns timestamp.
    Some(((wall_ticks(&city)? - wall_ticks(&instant)?) / MINUTE) as i32)
}

fn display(utc: i64, offset: i32, host_offset: i32) -> Option<LocalTime> {
    let (wall, days, sun) = clock::project(utc, offset, host_offset)?;
    let time = system_time(wall)?;
    Some(LocalTime {
        year: time.wYear.into(),
        month: time.wMonth.into(),
        day: time.wDay.into(),
        hour: time.wHour.into(),
        minute: time.wMinute.into(),
        weekday: time.wDayOfWeek.into(),
        offset,
        days,
        sun,
    })
}

fn resolve_in(wall: &SYSTEMTIME, zone: &Rules, second: bool) -> Option<i64> {
    let value = wall_ticks(wall)?;
    if zone.DynamicDaylightTimeDisabled {
        return clock::resolve(value, &[offset_at(value, zone)?], second);
    }
    let mut annual = TIME_ZONE_INFORMATION::default();
    if unsafe { GetTimeZoneInformationForYear(wall.wYear, zone, &mut annual) } == 0 {
        return None;
    }
    let mut offsets = [0; 2];
    let mut count = 0;
    // A direct local-to-UTC call may normalize a skipped time or pick just
    // one occurrence of a fold. Keep only candidates that round-trip.
    for bias in [annual.StandardBias, annual.DaylightBias] {
        let offset = annual.Bias.checked_add(bias)?.checked_neg()?;
        if offsets[..count].contains(&offset) {
            continue;
        }
        let utc = value - i64::from(offset) * MINUTE;
        if offset_at(utc, zone) == Some(offset) {
            offsets[count] = offset;
            count += 1;
        }
    }
    clock::resolve(value, &offsets[..count], second)
}

fn write_cities(folder: &Path, rows: &[City]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let temp = folder.join(format!(
        "{CITIES}.{}.{}.tmp",
        std::process::id(),
        now_ticks()
    ));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        for row in rows {
            write!(
                file,
                "{}\t{}\t{}\r\n",
                row.name.trim(),
                row.zone,
                u8::from(row.pinned)
            )?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, folder.join(CITIES))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn check_windows_times() -> Result<(), String> {
    let winter = 639_040_320_000_000_000 + 180 * MINUTE; // 2026-01-15 03:00 UTC
    let summer = 639_196_704_000_000_000 + 180 * MINUTE;
    let cities = defaults();
    for (utc, expected) in [
        (winter, [-360, -480, 480, -480, -360]),
        (summer, [-360, -420, 480, -420, -300]),
    ] {
        for (city, offset) in cities.iter().zip(expected) {
            let time =
                project(utc, &city.zone).ok_or_else(|| format!("时区不可用：{}", city.zone))?;
            if time.offset != offset || time.day != if offset < 0 { 14 } else { 15 } {
                return Err(format!(
                    "Windows 时区规则与预期不符：{}，偏移 {} 分钟",
                    city.zone, time.offset
                ));
            }
        }
    }
    let la = rules("Pacific Standard Time").ok_or("缺少洛杉矶时区")?;
    let gap = SYSTEMTIME {
        wYear: 2026,
        wMonth: 3,
        wDay: 8,
        wHour: 2,
        wMinute: 30,
        ..SYSTEMTIME::default()
    };
    let fold = SYSTEMTIME {
        wMonth: 11,
        wDay: 1,
        wHour: 1,
        ..gap
    };
    let midnight = 639_290_880_000_000_000;
    if resolve_in(&gap, la, false).is_some()
        || resolve_in(&fold, la, false) != Some(midnight + 510 * MINUTE)
        || resolve_in(&fold, la, true) != Some(midnight + 570 * MINUTE)
    {
        return Err("洛杉矶夏令时跳时或重复时刻检查失败".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    #[test]
    fn windows_catalog_and_default_cities() {
        self_test().unwrap();
        let entries = zones();
        assert!(entries.len() > 50);
        assert!(entries.iter().all(|z| !z.label.is_empty()));
        assert!(entries.iter().any(|z| z.id == local_zone_id()));
        assert!(!standard_name("China Standard Time").unwrap().is_empty());
        assert_eq!(project(now_ticks(), "wrong-zone-id"), None);
    }

    #[test]
    fn machine_clock_round_trips_to_the_correct_occurrence() {
        let current = now_ticks();
        let t = local(current);
        assert_eq!(t.days, 0);
        let utc = current - current % MINUTE;
        assert!([false, true].into_iter().any(|second| {
            resolve(t.year, t.month, t.day, t.hour, t.minute, second) == Some(utc)
        }));
        assert_eq!(resolve(2026, 2, 29, 11, 30, false), None);
        assert_eq!(resolve(2026, 12, 1, 24, 0, false), None);
        assert_eq!(resolve(-1, 1, 1, 1, 1, false), None);
        assert_eq!(project(i64::MIN, "UTC"), None);
        assert_eq!(project(i64::MAX, "UTC"), None);
    }

    #[test]
    fn calendar_midnight_half_hour_and_submillisecond_precision() {
        let midnight = 639_040_320_000_000_000;
        let t = project(midnight + 1, "India Standard Time").unwrap();
        assert_eq!((t.offset, t.hour, t.minute, t.weekday), (330, 5, 30, 4));
        assert!(!t.sun);
        assert!(
            project(midnight + 30 * MINUTE, "India Standard Time")
                .unwrap()
                .sun
        );
        let t = project(midnight - 1, "UTC").unwrap();
        assert_eq!((t.day, t.hour, t.minute, t.weekday), (14, 23, 59, 3));
        let t = display(midnight, -480, 480).unwrap();
        assert_eq!((t.days, t.day, t.hour), (-1, 14, 16));
    }

    #[test]
    fn historical_mexico_city_rules_follow_the_requested_year() {
        let summer = SYSTEMTIME {
            wYear: 2021,
            wMonth: 7,
            wDay: 15,
            wHour: 12,
            ..SYSTEMTIME::default()
        };
        let zone = rules("Central Standard Time (Mexico)").unwrap();
        let old = wall_ticks(&summer).unwrap();
        assert_eq!(offset_at(old, zone), Some(-300));
        assert_eq!(resolve_in(&summer, zone, false), Some(old + 300 * MINUTE));
        let recent = SYSTEMTIME {
            wYear: 2026,
            ..summer
        };
        let utc = wall_ticks(&recent).unwrap();
        assert_eq!(offset_at(utc, zone), Some(-360));
        assert_eq!(resolve_in(&recent, zone, true), Some(utc + 360 * MINUTE));
    }

    #[test]
    fn los_angeles_transition_minute_boundaries() {
        let zone = rules("Pacific Standard Time").unwrap();
        let gap = 639_085_248_000_000_000 + 600 * MINUTE;
        let fold = 639_290_880_000_000_000 + 540 * MINUTE;
        for (transition, before, after) in [(gap, -480, -420), (fold, -420, -480)] {
            assert_eq!(offset_at(transition - 1, zone), Some(before));
            assert_eq!(offset_at(transition, zone), Some(after));
        }
    }

    #[test]
    fn all_installed_zones_round_trip_in_both_seasons() {
        for (description, zone) in catalog() {
            for utc in [639_040_320_000_000_000, 639_196_704_000_000_000] {
                let offset = offset_at(utc, zone).unwrap();
                let wall = system_time(utc + i64::from(offset) * MINUTE).unwrap();
                assert!(
                    [false, true]
                        .into_iter()
                        .any(|second| { resolve_in(&wall, zone, second) == Some(utc) }),
                    "{} at {utc}",
                    description.id
                );
            }
        }
    }

    #[test]
    fn standard_time_only_is_respected_when_dst_is_disabled() {
        // Only modify the local copy of the rule passed to the conversion API.
        let mut zone = *rules("Pacific Standard Time").unwrap();
        zone.DynamicDaylightTimeDisabled = true;
        let summer = 639_196_704_000_000_000;
        assert_eq!(offset_at(summer, &zone), Some(-480));
        let wall = system_time(summer - 480 * MINUTE).unwrap();
        assert_eq!(resolve_in(&wall, &zone, false), Some(summer));
    }

    #[test]
    fn names_use_utf16_and_ordinal_case_insensitive_matching() {
        let mut rows = defaults();
        rows[0].name = " Test ".into();
        rows[1].name = "test".into();
        assert!(validate(&rows).is_err());
        rows[1].name = "🌎".repeat(10);
        assert!(validate(&rows).is_ok());
        rows[1].name.push('x');
        assert!(validate(&rows).is_err());
        rows[1].name = "a\tb".into();
        assert!(validate(&rows).is_err());
        rows[1].name = " \t".into();
        assert!(validate(&rows).is_err());
    }

    #[test]
    fn compatible_file_round_trip_and_failed_writes_leave_original_intact() {
        let dir = std::env::temp_dir().join(format!(
            "WorldTime-model-{}-{}",
            std::process::id(),
            now_ticks()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join(CITIES);
        assert_eq!(load_cities(&dir).unwrap(), defaults());
        fs::write(
            &path,
            "\u{feff}北京\tChina Standard Time\t1\r\n纽约\tEastern Standard Time\t1\r\n",
        )
        .unwrap();
        let legacy = load_cities(&dir).unwrap();
        assert_eq!(
            (legacy[0].name.as_str(), legacy[1].name.as_str()),
            ("北京", "纽约")
        );
        let mut custom = defaults();
        custom.reverse();
        custom[0].pinned = true;
        custom[4].pinned = false;
        save_cities(&dir, &custom).unwrap();
        assert_eq!(load_cities(&dir).unwrap(), custom);
        assert!(fs::read_to_string(&path)
            .unwrap()
            .starts_with("拉雷多\tCentral Standard Time\t1\r\n"));
        custom[1].pinned = true;
        assert!(save_cities(&dir, &custom).is_err());
        custom[1].pinned = false;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(save_cities(&dir, &legacy).is_err());
        drop(lock);
        assert_eq!(load_cities(&dir).unwrap(), custom);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        for corrupt in [
            "missing-columns",
            "bad\tUTC\t2",
            "bad\tmissing-id\t1\ngood\tUTC\t1",
        ] {
            fs::write(&path, corrupt).unwrap();
            assert!(load_cities(&dir).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), corrupt);
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
