//! Windows observations are collected here. Geometry and anchoring use the
//! same Rust algorithms that were compared against the C# host.
use crate::{
    panel,
    placement::{self, FrameInput},
    snap,
};
use std::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

pub struct Bar {
    pub hwnd: HWND,
    pub name: String,
    pub rect: RECT,
    pub screen: RECT,
    pub dpi: u32,
    pub primary: bool,
    notify: Option<i32>,
}

fn text(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|&x| x == 0).unwrap_or(v.len())])
}

unsafe fn inspect(hwnd: HWND, primary: bool) -> Option<Bar> {
    let mut r = RECT::default();
    if hwnd.is_null()
        || IsWindowVisible(hwnd) == 0
        || GetWindowRect(hwnd, &mut r) == 0
        || r.right - r.left <= r.bottom - r.top
        || r.bottom - r.top < 20
    {
        return None;
    }
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(monitor, &mut info.monitorInfo) == 0 {
        return None;
    }
    let h = FindWindowExW(hwnd, null_mut(), w!("TrayNotifyWnd"), null());
    let mut n = RECT::default();
    let notify = (!h.is_null() && GetWindowRect(h, &mut n) != 0).then_some(n.left);
    let dpi = GetDpiForWindow(hwnd);
    Some(Bar {
        hwnd,
        name: text(&info.szDevice),
        rect: r,
        screen: info.monitorInfo.rcMonitor,
        dpi: if dpi == 0 { 96 } else { dpi },
        primary,
        notify,
    })
}

pub unsafe fn list() -> Vec<Bar> {
    let mut bars = Vec::new();
    if let Some(bar) = inspect(FindWindowW(w!("Shell_TrayWnd"), null()), true) {
        bars.push(bar);
    }
    let mut h = null_mut();
    loop {
        h = FindWindowExW(null_mut(), h, w!("Shell_SecondaryTrayWnd"), null());
        if h.is_null() {
            break;
        }
        if let Some(bar) = inspect(h, false) {
            bars.push(bar);
        }
    }
    bars
}

pub unsafe fn find(name: &str) -> Option<Bar> {
    if !name.is_empty() {
        if let Some(b) = list().into_iter().find(|b| b.name == name) {
            return Some(b);
        }
    }
    inspect(FindWindowW(w!("Shell_TrayWnd"), null()), true)
}

fn shell(h: HWND) -> bool {
    let mut buf = [0; 96];
    unsafe {
        GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32);
    }
    matches!(
        text(&buf).as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "XamlExplorerHostIslandWindow"
            | "ControlCenterWindow"
    )
}

impl Bar {
    pub unsafe fn covered(&self, hwnd: HWND) -> bool {
        let fg = GetForegroundWindow();
        if fg.is_null() || fg == self.hwnd || fg == hwnd || panel::owns(fg) || shell(fg) {
            return false;
        }
        let mut r = RECT::default();
        GetWindowRect(fg, &mut r) != 0
            && r.left <= self.screen.left
            && r.top <= self.screen.top
            && r.right >= self.screen.right
            && r.bottom >= self.screen.bottom
    }

    pub fn frame(
        &self,
        width: i32,
        height: i32,
        shift: i32,
    ) -> Option<(placement::Frame, RECT, RECT)> {
        let r = self.rect;
        let f = placement::wt_frame(FrameInput {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
            screen_top: self.screen.top,
            screen_bottom: self.screen.bottom,
            notify: self.notify.unwrap_or(i32::MIN),
            primary: i32::from(self.primary),
            dpi: self.dpi as i32,
            width,
            height,
            shift,
        });
        if f.y == i32::MIN {
            return None;
        }
        let mut area = r;
        area.right = f.tray - 4;
        let mut pair = area;
        if self.notify.is_none() {
            pair.right = pair.right.min(r.right - 140.max((r.right - r.left) / 8));
        }
        Some((f, area, pair))
    }

    // This is a top-level tool window; only its owner is changed.
    pub unsafe fn attach(&self, clock: HWND) {
        if GetWindow(clock, GW_OWNER) != self.hwnd {
            SetWindowLongPtrW(clock, GWLP_HWNDPARENT, self.hwnd as isize);
        }
        let top = |h| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
        let wants = top(self.hwnd);
        if wants != top(clock) {
            SetWindowPos(
                clock,
                if wants { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
}

struct Scan {
    area: RECT,
    skip: HWND,
    result: Vec<[i32; 2]>,
}

unsafe extern "system" fn widget(h: HWND, param: LPARAM) -> i32 {
    let scan = &mut *(param as *mut Scan);
    let a = scan.area;
    let mut r = RECT::default();
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if h != scan.skip
        && pid != std::process::id()
        && IsWindowVisible(h) != 0
        && GetWindowRect(h, &mut r) != 0
        && r.right > a.left
        && r.left < a.right
        && r.bottom > a.top
        && r.top < a.bottom
        && r.right > r.left
        && r.right - r.left < (a.right - a.left) * 3 / 4
        && r.bottom > r.top
        && r.bottom - r.top <= a.bottom - a.top + 8
        && !shell(h)
    {
        scan.result.push([r.left, r.right]);
    }
    1
}

pub unsafe fn widgets(area: RECT) -> Vec<[i32; 2]> {
    widgets_except(area, null_mut())
}

pub unsafe fn widgets_except(area: RECT, skip: HWND) -> Vec<[i32; 2]> {
    let mut scan = Scan {
        area,
        skip,
        result: Vec::new(),
    };
    EnumWindows(Some(widget), &mut scan as *mut Scan as LPARAM);
    scan.result
}

#[derive(Default)]
pub struct Anchor {
    at: Option<(i32, i32)>,
    bounds: [i32; 4],
    other: Vec<[i32; 2]>,
    last: Option<(i32, Vec<[i32; 2]>, Option<i32>)>,
}

impl Anchor {
    pub fn reset(&mut self) {
        self.at = None;
        self.last = None;
    }

    pub unsafe fn resolve(
        &mut self,
        area: RECT,
        width: i32,
        desired: i32,
        buttons: &[[i32; 2]],
    ) -> Option<i32> {
        let key = [area.left, area.right, area.top, area.bottom];
        if self.bounds != key {
            self.reset();
            self.bounds = key;
        }
        if let Some((w, icons, result)) = &self.last {
            if *w == width && icons == buttons {
                return *result;
            }
        }
        if self.at.is_none() {
            self.other = widgets(area);
        }
        let mut occupied = self.other.clone();
        occupied.extend_from_slice(buttons);
        let (x, offset) = snap::resolve(area.left, area.right, desired, width, self.at, &occupied)?;
        self.at = Some((offset, width));
        // A taskbar button can displace us only temporarily. Moving third-party
        // widgets must not repeatedly pull the stored position back and forth.
        let result = if buttons.iter().any(|&[l, r]| x < r + 8 && x + width > l - 8) {
            snap::resolve(area.left, area.right, x, width, None, &occupied).map(|p| p.0)
        } else {
            Some(x)
        };
        self.last = Some((width, buttons.to_vec(), result));
        result
    }
}
