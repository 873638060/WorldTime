#![cfg_attr(not(test), windows_subsystem = "windows")]

#[path = "../../rust/src/clock.rs"]
mod clock;
#[path = "../../rust/src/ntp.rs"]
mod ntp;
#[path = "../../rust/src/pairing.rs"]
mod pairing;
#[path = "../../rust/src/placement.rs"]
mod placement;
#[path = "../../rust/src/snap.rs"]
mod snap;

mod app;
mod bench;
mod diagnostics;
mod fixture;
mod layer;
mod menu;
mod model;
mod pair;
mod panel;
mod settings;
mod sync;
mod taskbar;
mod watch;

use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::core::w;
use windows_sys::Win32::{
    Foundation::*,
    System::Threading::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

static PROFILE: OnceLock<PathBuf> = OnceLock::new();

fn profile() -> PathBuf {
    PROFILE
        .get()
        .expect("profile initialized before window creation")
        .clone()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn notice(text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            w!("WorldTime 1.0 · 候选版"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    if mode == "--battery-fixture" {
        let result = unsafe { fixture::peer(&args) };
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if !mode.is_empty() {
        let out = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_owned()))
            .unwrap_or_default();
        let _ = PROFILE.set(out.join(format!("test-profile-{}", std::process::id())));
        let result = unsafe { diagnostics::run(mode, &out) };
        let ok = result.is_ok();
        let report = match result {
            Ok(value) => format!("PASS: {value}\n"),
            Err(err) => format!("FAIL: {err}\n"),
        };
        let name = match mode {
            "--self-test" => "self-test.txt",
            "--pair-e2e" => "pair-e2e.txt",
            "--taskbar-probe" => "taskbar-probe.txt",
            "--window-test" => "window-test.txt",
            "--host-test" => "host-test.txt",
            "--soak-test" => "soak-test.txt",
            "--probe-ntp" => "ntp-probe.txt",
            _ => std::process::exit(2),
        };
        let written = std::fs::write(out.join(name), report).is_ok();
        std::process::exit(if ok && written { 0 } else { 1 });
    }

    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        notice("无法确定当前用户的配置目录。");
        return;
    };
    let _ = PROFILE.set(PathBuf::from(local).join("WorldTime-Dev").join("1.0"));
    unsafe {
        let mutex = CreateMutexW(null_mut(), 0, w!("Local\\WorldTime.Portable"));
        if mutex.is_null() {
            notice("无法创建单实例锁。");
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            notice("WorldTime 已在运行。要试用原生版，请先从托盘退出旧版。");
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if let Err(error) = app::run() {
            notice(&error);
        }
        CloseHandle(mutex);
    }
}
