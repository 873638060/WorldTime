//! The portable display settings and the user-selected startup entry have
//! separate lifetimes. Loading or saving a profile never modifies the registry.
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
use windows_sys::Win32::System::Registry::*;

const SHIFT: &str = "settings.txt";
const DISPLAY: &str = "settings.txt.display";
const SCREEN: &str = "settings.txt.screen";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub date: bool,
    pub week: bool,
    pub twelve: bool,
    pub snap: bool,
    pub shift: i32,
    pub monitor: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            date: false,
            week: false,
            twelve: false,
            snap: true,
            shift: 0,
            monitor: String::new(),
        }
    }
}

pub fn load(folder: &Path) -> Settings {
    load_checked(folder).unwrap_or_default()
}

/// Only a missing file means the user has not set a preference yet. A sharing
/// violation, invalid UTF-8 or a malformed value must not become a saved default.
pub fn load_checked(folder: &Path) -> Result<Settings, String> {
    let read = |name: &str| match fs::read_to_string(folder.join(name)) {
        Ok(value) => Ok(Some(value.trim_start_matches('\u{feff}').trim().to_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("无法读取 {name}，{e}")),
    };
    let mut result = Settings::default();
    if let Some(value) = read(SHIFT)? {
        result.shift = value
            .parse()
            .map_err(|_| format!("{SHIFT} 中的位置偏移无效。"))?;
    }
    if let Some(value) = read(SCREEN)? {
        if value.chars().any(char::is_control) {
            return Err(format!("{SCREEN} 中的显示器名称无效。"));
        }
        result.monitor = value;
    }
    if let Some(value) = read(DISPLAY)? {
        let mut fields = value.split(',');
        let invalid = || format!("{DISPLAY} 中的显示设置无效。");
        for flag in [
            &mut result.date,
            &mut result.week,
            &mut result.twelve,
            &mut result.snap,
        ] {
            *flag = match fields.next() {
                Some("1") => true,
                Some("0") => false,
                _ => return Err(invalid()),
            };
        }
        if fields.next().is_some() {
            return Err(invalid());
        }
    }
    Ok(result)
}

fn replace(folder: &Path, name: &str, value: &str) -> io::Result<()> {
    let path = folder.join(name);
    match fs::read(&path) {
        Ok(old) if old == value.as_bytes() => return Ok(()),
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let id = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = folder.join(format!("{name}.{}.{id}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        file.write_all(value.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

pub fn save(folder: &Path, settings: &Settings) -> Result<(), String> {
    persist(folder, None, settings)
}

/// Compare with the last successfully persisted snapshot. Do not read, create
/// or overwrite an unrelated file when a single preference changes.
pub fn save_changes(folder: &Path, prior: &Settings, settings: &Settings) -> Result<(), String> {
    if prior == settings {
        return Ok(());
    }
    persist(folder, Some(prior), settings)
}

fn persist(folder: &Path, prior: Option<&Settings>, settings: &Settings) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| format!("无法创建设置目录：{e}"))?;
    let write = |name, data: &str| {
        replace(folder, name, data).map_err(|e| format!("写入 {name} 失败：{e}"))
    };
    let flags = |s: &Settings| [s.date, s.week, s.twelve, s.snap];
    if prior.is_none_or(|old| old.shift != settings.shift) {
        write(SHIFT, &settings.shift.to_string())?;
    }
    if prior.is_none_or(|old| flags(old) != flags(settings)) {
        write(
            DISPLAY,
            &flags(settings).map(|v| if v { "1" } else { "0" }).join(","),
        )?;
    }
    if prior.is_none_or(|old| old.monitor != settings.monitor) {
        write(SCREEN, &settings.monitor)?;
    }
    Ok(())
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NATIVE: PCWSTR = w!("WorldTime.Native");
const LEGACY: PCWSTR = w!("WorldTime");

struct RunKey(HKEY);

impl Drop for RunKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn registry_error(status: u32) -> String {
    format!(
        "无法访问开机自启动设置：{}",
        io::Error::from_raw_os_error(status as i32)
    )
}

impl RunKey {
    fn open(write: bool, create: bool) -> Result<Option<Self>, String> {
        let mut key = null_mut();
        let access = KEY_QUERY_VALUE | if write { KEY_SET_VALUE } else { 0 };
        let status = unsafe {
            if create {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    RUN,
                    0,
                    null(),
                    REG_OPTION_NON_VOLATILE,
                    access,
                    null(),
                    &mut key,
                    null_mut(),
                )
            } else {
                RegOpenKeyExW(HKEY_CURRENT_USER, RUN, 0, access, &mut key)
            }
        };
        match status {
            0 => Ok(Some(Self(key))),
            ERROR_FILE_NOT_FOUND if !create => Ok(None),
            error => Err(registry_error(error)),
        }
    }

    fn read(&self, name: PCWSTR) -> Result<Option<String>, String> {
        let mut buf = vec![0u16; 32768];
        let mut bytes = (buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                self.0,
                null(),
                name,
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        match status {
            ERROR_FILE_NOT_FOUND => Ok(None),
            0 => {
                let value = &buf[..bytes as usize / 2];
                let value = value.strip_suffix(&[0]).unwrap_or(value);
                String::from_utf16(value)
                    .map(Some)
                    .map_err(|_| "自启路径编码无效。".into())
            }
            error => Err(registry_error(error)),
        }
    }
}

fn exe_path() -> Result<String, String> {
    std::env::current_exe()
        .map_err(|e| format!("未能获取程序路径：{e}"))?
        .into_os_string()
        .into_string()
        .map_err(|_| "当前程序路径编码无效。".into())
}

fn owns_command(command: &str, exe: &str) -> bool {
    let command = command.trim();
    let path = command
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(command);
    if path.is_empty() || path.contains(['"', '\0']) {
        return false;
    }
    let registered: Vec<_> = path.encode_utf16().collect();
    let current: Vec<_> = exe.encode_utf16().collect();
    unsafe {
        CompareStringOrdinal(
            registered.as_ptr(),
            registered.len() as i32,
            current.as_ptr(),
            current.len() as i32,
            1,
        ) == CSTR_EQUAL
    }
}

fn target_exists(command: &str) -> bool {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted
            .split_once('"')
            .is_some_and(|(path, _)| Path::new(path).is_file());
    }
    // Old installations may have written an unquoted absolute path with spaces.
    command
        .to_ascii_lowercase()
        .match_indices(".exe")
        .any(|(i, _)| {
            let (path, tail) = command.split_at(i + 4);
            (tail.is_empty() || tail.starts_with(char::is_whitespace)) && Path::new(path).is_file()
        })
}

pub fn autostart_enabled() -> bool {
    let (Ok(exe), Ok(Some(key))) = (exe_path(), RunKey::open(false, false)) else {
        return false;
    };
    matches!(key.read(NATIVE), Ok(Some(command)) if owns_command(&command, &exe))
}

fn change_needed(
    enable: bool,
    exe: &str,
    native: Option<&str>,
    legacy: Option<&str>,
) -> Result<bool, String> {
    if let Some(value) = native.filter(|value| !owns_command(value, exe)) {
        if target_exists(value) {
            return Err(format!("WorldTime.Native 自启项已由其他程序路径使用，未做修改。\n{value}\n请先在原目录运行 WorldTime 并取消自启。"));
        }
        return Err(format!(
            "WorldTime.Native 自启路径不存在或无法访问，未做修改。\n{value}\n\
             如果移动过程序，请暂时放回原路径，运行后取消自启。也可核对当前用户的注册表项 \
             HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run，确认失效后仅清理 WorldTime.Native 值。"
        ));
    }
    if enable && legacy.is_some_and(target_exists) {
        return Err("旧版 WorldTime 已启用开机自启动，请先在旧版中手动取消。".into());
    }
    Ok(native.is_some() != enable)
}

/// Called only from the explicit startup menu action. Never modify WorldTime
/// or another portable directory's WorldTime.Native registration.
pub fn set_autostart(enable: bool) -> Result<(), String> {
    let exe = exe_path()?;
    let Some(key) = RunKey::open(true, enable)? else {
        return Ok(());
    };
    let entry = key.read(NATIVE)?;
    let legacy = if enable { key.read(LEGACY)? } else { None };
    if !change_needed(enable, &exe, entry.as_deref(), legacy.as_deref())? {
        return Ok(());
    }
    let status = if enable {
        let command: Vec<u16> = format!("\"{exe}\"\0").encode_utf16().collect();
        unsafe {
            RegSetValueExW(
                key.0,
                NATIVE,
                0,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteValueW(key.0, NATIVE) }
    };
    if status != 0 {
        return Err(registry_error(status));
    }
    match key.read(NATIVE)? {
        Some(value) if enable && owns_command(&value, &exe) => Ok(()),
        None if !enable => Ok(()),
        _ => Err("开机自启设置未能通过回读验证。".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::PathBuf;

    fn temporary(name: &str) -> PathBuf {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        let folder = std::env::temp_dir().join(format!(
            "WorldTime-{name}-{}-{}",
            std::process::id(),
            timestamp.as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        folder
    }

    #[test]
    fn legacy_profile_round_trip_isolated_from_other_settings() {
        let dir = temporary("settings");
        assert_eq!(load(&dir), Settings::default());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::write(dir.join(SHIFT), "\u{feff}-120\r\n").unwrap();
        fs::write(dir.join(DISPLAY), "1,0,1,0").unwrap();
        fs::write(dir.join(SCREEN), r"\\.\DISPLAY2").unwrap();
        fs::write(dir.join("settings.txt.pair"), "unchanged").unwrap();
        let original = Settings {
            date: true,
            week: false,
            twelve: true,
            snap: false,
            shift: -120,
            monitor: r"\\.\DISPLAY2".into(),
        };
        assert_eq!(load(&dir), original);
        let updated = Settings {
            week: true,
            shift: 18,
            ..Settings::default()
        };
        save(&dir, &updated).unwrap();
        assert_eq!(load(&dir), updated);
        assert_eq!(fs::read_to_string(dir.join(SHIFT)).unwrap(), "18");
        assert_eq!(fs::read_to_string(dir.join(DISPLAY)).unwrap(), "0,1,0,1");
        assert_eq!(fs::read_to_string(dir.join(SCREEN)).unwrap(), "");
        assert_eq!(
            fs::read_to_string(dir.join("settings.txt.pair")).unwrap(),
            "unchanged"
        );
        for file in [SHIFT, DISPLAY, SCREEN, "settings.txt.pair"] {
            fs::remove_file(dir.join(file)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn invalid_data_falls_back_and_locked_file_is_preserved() {
        let dir = temporary("locked");
        fs::write(dir.join(SHIFT), "invalid").unwrap();
        fs::write(dir.join(DISPLAY), "1,0,bad").unwrap();
        assert!(load_checked(&dir).unwrap_err().contains(SHIFT));
        assert_eq!(load(&dir), Settings::default());
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.join(SHIFT))
            .unwrap();
        assert!(save(&dir, &Settings::default()).is_err());
        drop(lock);
        assert_eq!(fs::read_to_string(dir.join(SHIFT)).unwrap(), "invalid");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_file(dir.join(SHIFT)).unwrap();
        assert!(load_checked(&dir).unwrap_err().contains(DISPLAY));
        fs::remove_file(dir.join(DISPLAY)).unwrap();
        fs::write(dir.join(SCREEN), [0xff, 0xff]).unwrap();
        assert!(load_checked(&dir).unwrap_err().contains(SCREEN));
        fs::remove_file(dir.join(SCREEN)).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn checked_load_distinguishes_missing_and_locked_and_saves_only_changes() {
        let dir = temporary("changes");
        let folder = dir.join("profile");
        let prior = load_checked(&folder).unwrap();
        assert_eq!(prior, Settings::default());
        save_changes(&folder, &prior, &prior).unwrap();
        assert!(!folder.exists());
        fs::create_dir(&folder).unwrap();
        let shift = folder.join(SHIFT);
        fs::write(&shift, "-114").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&shift)
            .unwrap();
        assert!(load_checked(&folder).unwrap_err().contains(SHIFT));
        let moved = Settings {
            shift: -30,
            ..prior.clone()
        };
        assert!(save_changes(&folder, &prior, &moved)
            .unwrap_err()
            .contains(SHIFT));
        let toggled = Settings {
            twelve: true,
            ..prior.clone()
        };
        save_changes(&folder, &prior, &toggled).unwrap();
        assert_eq!(fs::read_to_string(folder.join(DISPLAY)).unwrap(), "0,0,1,1");
        assert!(!folder.join(SCREEN).exists());
        drop(lock);
        // A display change after the initial read failure must not reset shift.
        let selected = Settings {
            monitor: r"\\.\DISPLAY2".into(),
            ..toggled.clone()
        };
        save_changes(&folder, &toggled, &selected).unwrap();
        assert_eq!(
            load_checked(&folder).unwrap(),
            Settings {
                shift: -114,
                ..selected
            }
        );
        for name in [SHIFT, SCREEN, DISPLAY] {
            fs::remove_file(folder.join(name)).unwrap();
        }
        fs::remove_dir(folder).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn startup_ownership_uses_only_simulated_commands_and_files() {
        let dir = temporary("startup paths");
        let old = dir.join("旧版 WorldTime.exe");
        fs::write(&old, []).unwrap();
        let quoted = format!("\"{}\" --minimized", old.display());
        let current = r"C:\Portable Clock\WorldTime.exe";
        let owned = Some(r#""C:\portable clock\WORLDTIME.EXE""#);
        let other = Some(r#""D:\Other\WorldTime.exe""#);
        assert_eq!(change_needed(true, current, owned, None), Ok(false));
        assert_eq!(change_needed(false, current, owned, None), Ok(true));
        assert_eq!(change_needed(false, current, None, None), Ok(false));
        assert!(change_needed(false, current, other, None).is_err());
        assert!(change_needed(true, current, other, None).is_err());
        assert!(!owns_command(&format!("\"{current}\" --extra"), current));
        assert!(change_needed(true, current, None, Some(&quoted)).is_err());
        assert!(change_needed(true, current, None, old.to_str()).is_err());
        let old_command = format!("\"{}\"", old.display());
        let conflict = change_needed(true, current, Some(&old_command), None).unwrap_err();
        assert!(conflict.contains("原目录") && conflict.contains(&old_command));
        fs::remove_file(&old).unwrap();
        assert_eq!(change_needed(true, current, None, Some(&quoted)), Ok(true));
        for enable in [false, true] {
            let missing = change_needed(enable, current, Some(&old_command), None).unwrap_err();
            assert!(missing.contains("无法访问") && missing.contains(&old_command));
            assert!(missing.contains("WorldTime.Native") && missing.contains("HKCU"));
        }
        fs::remove_dir(dir).unwrap();
    }
}
