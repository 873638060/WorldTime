//! Diagnostics use a test-only profile next to the executable. They never
//! register a startup entry or write to a running clock.
use crate::{
    app, fixture, layer, model, ntp, pair, panel, profile, settings, snap, taskbar, watch,
};
use std::{
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::core::w;
use windows_sys::Win32::{
    Foundation::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

pub unsafe fn run(mode: &str, out: &Path) -> Result<String, String> {
    match mode {
        "--host-test" | "--soak-test" => crate::bench::run(mode == "--soak-test"),
        "--pair-e2e" => {
            fixture::run()?;
            Ok("private desktop; two processes; KY.Pair1 both launch orders, drag, swap, restart, detach".into())
        }
        "--window-test" => {
            let _desktop = fixture::private_desktop()?;
            let hwnd = app::window(true)?;
            let result = windows(hwnd);
            panel::close();
            DestroyWindow(hwnd);
            result
        }
        "--self-test" => {
            let _desktop = fixture::private_desktop()?;
            model::self_test()?;
            let rows = model::defaults();
            model::save_cities(&profile(), &rows)?;
            let prefs = settings::Settings {
                shift: -124,
                week: true,
                ..Default::default()
            };
            settings::save(&profile(), &prefs)?;
            if model::load_cities(&profile())? != rows || settings::load(&profile()) != prefs {
                return Err("Configuration round-trip".into());
            }
            let hwnd = app::window(true)?;
            let result = (|| {
                pair::self_test(hwnd)?;
                panel::self_test(hwnd, out)?;
                layer::self_test(out)?;
                Ok(format!(
                    "native Win32; Windows zones={}; time, DST, config, KY.Pair1, layer and panel",
                    model::zones().len()
                ))
            })();
            DestroyWindow(hwnd);
            result
        }
        "--taskbar-probe" => {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let bars = taskbar::list();
            if bars.is_empty() {
                return Err("No visible horizontal taskbar".into());
            }
            let mut report = String::new();
            for bar in bars {
                let mut layer = layer::Layer::default();
                let (width, height) = layer.measure(
                    model::now_ticks(),
                    &model::defaults(),
                    &settings::Settings::default(),
                    bar.dpi,
                    true,
                )?;
                let (frame, area, _) = bar.frame(width, height, 0).ok_or("Hidden taskbar")?;
                let buttons = watch::probe(bar.hwnd, area)?;
                let mut obstacles = taskbar::widgets(area);
                obstacles.extend_from_slice(&buttons);
                let result = snap::resolve(area.left, area.right, frame.x, width, None, &obstacles);
                if let Some((x, _)) = result {
                    if obstacles
                        .iter()
                        .any(|[l, r]| x < *r + 8 && x + width > *l - 8)
                    {
                        return Err("Probe overlaps a widget".into());
                    }
                }
                report += &format!(
                    "read-only {} DPI {}, {} buttons, {} obstacles, {}x{}, x={:?}; ",
                    bar.name,
                    bar.dpi,
                    buttons.len(),
                    obstacles.len(),
                    width,
                    height,
                    result.map(|p| p.0)
                );
            }
            Ok(report)
        }
        "--probe-ntp" => ntp::query()
            .map(|v| format!("display-only NTP sample {v} ticks"))
            .ok_or_else(|| "NTP unavailable".to_string()),
        _ => Err("Unknown diagnostic".into()),
    }
}

unsafe fn drain() {
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn windows(hwnd: HWND) -> Result<String, String> {
    let required = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
    if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & required != required {
        return Err("Incorrect overlay style".into());
    }
    let mut surface = layer::Layer::default();
    let prefs = settings::Settings::default();
    let rows = model::defaults();
    let utc = model::now_ticks();
    let mut bounds = RECT::default();
    for i in 0..100 {
        let dpi = [96, 144, 192][i % 3];
        let (width, height) = surface.measure(utc, &rows, &prefs, dpi, i % 2 == 0)?;
        let x = 50 + 2 * i as i32;
        surface.paint(hwnd, x, 200)?;
        if i == 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        drain();
        if GetWindowRect(hwnd, &mut bounds) == 0
            || bounds.left != x
            || bounds.top != 200
            || bounds.right != x + width
            || bounds.bottom != 200 + height
        {
            return Err(format!("Layered frame {i} bounds"));
        }
    }
    for i in 0..30 {
        if i % 2 == 0 {
            panel::toggle(hwnd, bounds, rows.clone(), utc, false, true, 96);
        } else {
            panel::manage(hwnd, bounds, rows.clone(), false, 144);
        }
        let opened = FindWindowW(w!("WorldTime.Native.Panel"), null());
        if !panel::owns(opened) || IsWindowVisible(opened) == 0 {
            return Err(format!("Panel cycle {i} did not open"));
        }
        panel::update(utc, true, false, Some(utc));
        drain();
        panel::close();
        drain();
        if IsWindow(opened) != 0 || panel::owns(opened) {
            return Err(format!("Panel cycle {i} did not close"));
        }
    }
    Ok("private desktop; 100 real layered HWND uploads, 96/144/192 DPI; 30 panel cycles".into())
}
