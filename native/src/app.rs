//! Window ownership, menus and message routing stay on the UI thread.
//! NTP and automation workers only deliver immutable data.
use crate::{
    layer::Layer,
    menu::{self, Action},
    model::{self, City},
    notice,
    pair::Pair,
    panel, profile,
    settings::{self, Settings},
    sync::Sync,
    taskbar::{self, Anchor},
    watch::Watcher,
    wide,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const ICON: u32 = WM_APP + 11;
const OPEN: u32 = WM_APP + 12;
const REDRAW: u32 = WM_APP + 13;
const SYNC: u32 = WM_APP + 41;
const MENU: u32 = WM_APP + 42;
const CITIES: u32 = WM_APP + 43;
const TIMER: usize = 1;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static CLOCK: Cell<HWND> = const { Cell::new(null_mut()) };
    static RECREATED: Cell<u32> = const { Cell::new(0) };
    static QUEUED: Cell<bool> = const { Cell::new(false) };
}

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe fn dark(name: *const u16) -> bool {
    let mut light = 0u32;
    let mut bytes = 4;
    RegGetValueW(
        HKEY_CURRENT_USER,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        name,
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut light as *mut u32).cast(),
        &mut bytes,
    );
    light == 0
}

unsafe fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    r
}

unsafe fn cursor() -> i32 {
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    p.x
}

unsafe fn tray(hwnd: HWND, add: bool) -> bool {
    let mut data = NOTIFYICONDATAW::default();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    if !add {
        return Shell_NotifyIconW(NIM_DELETE, &data) != 0;
    }
    data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    data.uCallbackMessage = ICON;
    data.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
    let title = wide("WorldTime · 原生世界时钟");
    data.szTip[..title.len()].copy_from_slice(&title);
    Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0
}

#[derive(Clone, Copy)]
struct Drag {
    cursor: i32,
    relative: i32,
    prior: i32,
    started: bool,
}

struct App {
    settings: Settings,
    saved: Option<Settings>,
    cities: Vec<City>,
    sync: Sync,
    layer: Layer,
    pair: Pair,
    anchor: Anchor,
    watch: Watcher,
    system_dark: bool,
    app_dark: bool,
    bar: HWND,
    dpi: u32,
    base: i32,
    drag: Option<Drag>,
    has_tray: bool,
    fast_timer: bool,
    isolated: bool,
}

impl App {
    unsafe fn new(settings: Settings, cities: Vec<City>) -> Self {
        Self {
            saved: Some(settings.clone()),
            settings,
            cities,
            sync: Sync::default(),
            layer: Layer::default(),
            pair: Pair::default(),
            anchor: Anchor::default(),
            watch: Watcher::default(),
            system_dark: dark(w!("SystemUsesLightTheme")),
            app_dark: dark(w!("AppsUseLightTheme")),
            bar: null_mut(),
            dpi: 96,
            base: 0,
            drag: None,
            has_tray: false,
            fast_timer: false,
            isolated: false,
        }
    }

    fn reset(&mut self) {
        self.anchor.reset();
        self.layer.invalidate();
    }

    fn save(&mut self) {
        let Some(prior) = &self.saved else { return };
        match settings::save_changes(&profile(), prior, &self.settings) {
            Ok(()) => self.saved = Some(self.settings.clone()),
            Err(err) => notice(&err),
        }
    }

    unsafe fn hide(&mut self, hwnd: HWND) {
        if self.fast_timer {
            SetTimer(hwnd, TIMER, 1000, None);
            self.fast_timer = false;
        }
        self.pair.leave(hwnd);
        if IsWindowVisible(hwnd) != 0 {
            ShowWindow(hwnd, SW_HIDE);
            self.layer.invalidate();
        }
    }

    unsafe fn update_panel(&self) {
        panel::update(
            self.sync.now(),
            self.settings.twelve,
            self.sync.busy(),
            self.sync.last,
        );
    }

    unsafe fn place(&mut self, hwnd: HWND, dropping: bool, swap: bool) {
        let Some(bar) = taskbar::find(&self.settings.monitor) else {
            self.hide(hwnd);
            return;
        };
        if bar.hwnd != self.bar || bar.dpi != self.dpi {
            self.base = 0;
            self.dpi = bar.dpi;
            self.bar = bar.hwnd;
            self.reset();
        }
        if !self.isolated && bar.covered(hwnd) {
            self.hide(hwnd);
            return;
        }
        let Ok((width, height)) = self.layer.measure(
            self.sync.now(),
            &self.cities,
            &self.settings,
            self.dpi,
            self.system_dark,
        ) else {
            self.hide(hwnd);
            return;
        };
        let Some((frame, area, group_area)) = bar.frame(width, height, self.settings.shift) else {
            self.hide(hwnd);
            return;
        };
        self.base = frame.base;
        let snap = self.settings.snap;
        let mut x = frame.x;
        if snap {
            let buttons = self.watch.snapshot(bar.hwnd, area).to_vec();
            let waiting = !self.watch.ready();
            if waiting != self.fast_timer {
                SetTimer(hwnd, TIMER, if waiting { 100 } else { 1000 }, None);
                self.fast_timer = waiting;
            }
            let tracking = self.drag.is_some_and(|d| d.started);
            if waiting && !tracking && !dropping && !swap {
                return;
            }
            let old = self.pair.joined();
            let paired = self.pair.position(
                hwnd, &bar.name, group_area, width, x, snap, tracking, dropping, swap, &buttons,
            );
            if old != self.pair.joined() {
                self.anchor.reset();
            }
            if let Some(px) = paired {
                x = px;
            } else if !tracking {
                let Some(px) = self.anchor.resolve(area, width, x, &buttons) else {
                    self.hide(hwnd);
                    return;
                };
                x = px;
            }
        } else {
            self.pair.leave(hwnd);
        }
        bar.attach(hwnd);
        if self.layer.paint(hwnd, x, frame.y).is_err() {
            self.hide(hwnd);
            return;
        }
        if IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    unsafe fn command(&mut self, hwnd: HWND, action: Action) {
        let reset = matches!(&action, Action::Reset);
        match action {
            Action::Open => {
                panel::toggle(
                    hwnd,
                    rect(hwnd),
                    self.cities.clone(),
                    self.sync.now(),
                    self.settings.twelve,
                    self.app_dark,
                    self.dpi,
                );
                self.update_panel();
                return;
            }
            Action::Manage => {
                panel::manage(
                    hwnd,
                    rect(hwnd),
                    self.cities.clone(),
                    self.app_dark,
                    self.dpi,
                );
                return;
            }
            Action::Sync => {
                self.sync.tick(true);
                self.update_panel();
                return;
            }
            Action::Verify => {
                ShellExecuteW(
                    hwnd,
                    w!("open"),
                    w!("https://time.is/"),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
                return;
            }
            Action::Startup => {
                if let Err(err) = settings::set_autostart(!settings::autostart_enabled()) {
                    notice(&err);
                }
                return;
            }
            Action::Exit => {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                return;
            }
            Action::Date => self.settings.date ^= true,
            Action::Week => self.settings.week ^= true,
            Action::Twelve => self.settings.twelve = true,
            Action::TwentyFour => self.settings.twelve = false,
            Action::Monitor(name) => {
                panel::display_changed();
                self.settings.monitor = name;
                self.pair.leave(hwnd);
                self.bar = null_mut();
            }
            Action::Snap => {
                self.settings.snap ^= true;
                if !self.settings.snap {
                    self.settings.shift = rect(hwnd).left - self.base;
                    self.pair.leave(hwnd);
                    if self.fast_timer {
                        SetTimer(hwnd, TIMER, 1000, None);
                        self.fast_timer = false;
                    }
                }
            }
            Action::Reset => self.settings.shift = 0,
            Action::Swap => {
                self.place(hwnd, false, true);
                return;
            }
        }
        self.reset();
        self.place(hwnd, self.pair.joined() && reset, false);
        self.save();
        self.update_panel();
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let Some((s, joined, busy, dark, dpi)) = with_app(|a| {
        (
            a.settings.clone(),
            a.pair.joined(),
            a.sync.busy(),
            a.app_dark,
            a.dpi,
        )
    }) else {
        return;
    };
    let screens: Vec<_> = taskbar::list()
        .into_iter()
        .map(|b| (b.name, b.primary))
        .collect();
    panel::begin_menu();
    let action = menu::show(hwnd, &s, joined, busy, dark, dpi, &screens);
    panel::end_menu();
    if let Some(action) = action {
        with_app(|app| app.command(hwnd, action));
    }
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let hwnd = CLOCK.get();
    if !hwnd.is_null() && !QUEUED.replace(true) {
        PostMessageW(hwnd, REDRAW, 0, 0);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_MEASUREITEM || msg == WM_DRAWITEM {
        if let Some(r) = menu::message(msg, w, l) {
            return r;
        }
    }
    if msg != 0 && msg == RECREATED.get() {
        with_app(|a| {
            a.has_tray = tray(hwnd, true);
            a.pair.leave(hwnd);
            a.reset();
            a.watch = Watcher::default();
            a.place(hwnd, false, false);
        });
        return 0;
    }
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_CLOSE => {
            panel::close();
            with_app(|a| a.pair.leave(hwnd));
            KillTimer(hwnd, TIMER);
            tray(hwnd, false);
            DestroyWindow(hwnd);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
        }
        WM_TIMER | REDRAW => {
            if msg == REDRAW {
                QUEUED.set(false);
            }
            with_app(|a| {
                if msg == WM_TIMER && !a.isolated {
                    if !a.has_tray {
                        a.has_tray = tray(hwnd, true);
                    }
                    a.sync.tick(false);
                    a.update_panel();
                }
                a.place(hwnd, false, false);
            });
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE | WM_THEMECHANGED | WM_SETTINGCHANGE => {
            with_app(|a| {
                a.system_dark = dark(w!("SystemUsesLightTheme"));
                a.app_dark = dark(w!("AppsUseLightTheme"));
                if msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED {
                    panel::display_changed();
                }
                a.reset();
            });
            PostMessageW(hwnd, REDRAW, 0, 0);
        }
        WM_POWERBROADCAST | WM_TIMECHANGE => {
            if msg == WM_TIMECHANGE
                || matches!(
                    w as u32,
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL
                )
            {
                with_app(|a| {
                    a.sync.reset();
                    a.reset();
                    a.update_panel();
                    a.place(hwnd, false, false);
                });
            }
            return 1;
        }
        OPEN => {
            with_app(|a| a.command(hwnd, Action::Open));
        }
        SYNC => {
            with_app(|a| a.command(hwnd, Action::Sync));
        }
        MENU | WM_CONTEXTMENU => show_menu(hwnd),
        CITIES => {
            with_app(|a| match model::load_cities(&profile()) {
                Ok(rows) => {
                    a.cities = rows;
                    a.reset();
                    a.place(hwnd, false, false);
                }
                Err(msg) => notice(&msg),
            });
        }
        ICON => match l as u32 {
            WM_LBUTTONUP => {
                PostMessageW(hwnd, OPEN, 0, 0);
            }
            WM_RBUTTONUP => {
                PostMessageW(hwnd, MENU, 0, 0);
            }
            _ => {}
        },
        WM_LBUTTONDOWN => {
            with_app(|a| {
                a.drag = Some(Drag {
                    cursor: cursor(),
                    relative: rect(hwnd).left - a.base,
                    prior: a.settings.shift,
                    started: false,
                });
                SetCapture(hwnd);
            });
        }
        WM_MOUSEMOVE if w & 1 == 1 => {
            with_app(|a| {
                if let Some(drag) = a.drag.as_mut() {
                    let dx = cursor() - drag.cursor;
                    if drag.started || dx.abs() >= 5 {
                        drag.started = true;
                        a.settings.shift = drag.relative.saturating_add(dx);
                        a.place(hwnd, false, false);
                    }
                }
            });
        }
        WM_LBUTTONUP => {
            with_app(|a| {
                if let Some(drag) = a.drag.take() {
                    ReleaseCapture();
                    let dx = cursor() - drag.cursor;
                    if !drag.started && dx.abs() < 5 {
                        a.settings.shift = drag.prior;
                        a.place(hwnd, false, false);
                        PostMessageW(hwnd, OPEN, 0, 0);
                    } else {
                        a.settings.shift = drag.relative.saturating_add(dx);
                        a.anchor.reset();
                        a.place(hwnd, true, w & 4 != 0 || GetKeyState(VK_SHIFT as i32) < 0);
                        if a.pair.joined() {
                            // Group placement has its own file. Keep the last
                            // standalone offset for when the battery leaves.
                            a.settings.shift = drag.prior;
                        } else {
                            a.save();
                        }
                    }
                }
            });
        }
        WM_CAPTURECHANGED => {
            with_app(|a| {
                if let Some(drag) = a.drag.take() {
                    a.settings.shift = drag.prior;
                    a.place(hwnd, false, false);
                }
            });
        }
        _ => {
            if msg >= 0xc000
                && with_app(|a| {
                    if a.drag.is_none() && a.pair.message(msg, w, l) {
                        a.place(hwnd, false, false);
                        true
                    } else {
                        false
                    }
                }) == Some(true)
            {
                return 0;
            }
            return DefWindowProcW(hwnd, msg, w, l);
        }
    }
    0
}

pub unsafe fn window(test: bool) -> Result<HWND, String> {
    let instance = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: LoadIconW(instance, 1 as *const u16),
        lpszClassName: w!("WorldTime.Native.Clock"),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return Err(format!(
            "注册时钟窗口失败 {}",
            std::io::Error::last_os_error()
        ));
    }
    let title = if test {
        w!("WorldTime Native Test")
    } else {
        w!("WorldTime")
    };
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.lpszClassName,
        title,
        WS_POPUP,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(format!("创建时钟失败 {}", std::io::Error::last_os_error()));
    }
    Ok(hwnd)
}

pub unsafe fn run() -> Result<(), String> {
    let saved = settings::load_checked(&profile()).map_err(|err| {
        notice(&format!("{err}\n本次暂用默认显示和位置，这两项更改只在本次运行有效。请检查配置文件后重新启动。"));
    }).ok();
    let cities = model::load_cities(&profile()).unwrap_or_else(|e| {
        notice(&format!("载入城市失败，暂用默认列表。{e}"));
        model::defaults()
    });
    let hwnd = window(false)?;
    CLOCK.set(hwnd);
    RECREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    let mut app = App::new(saved.clone().unwrap_or_default(), cities);
    app.saved = saved;
    app.has_tray = tray(hwnd, true);
    app.sync.tick(true);
    APP.with(|a| *a.borrow_mut() = Some(app));
    let hook = SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZEEND,
        null_mut(),
        Some(event),
        0,
        0,
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
    );
    SetTimer(hwnd, TIMER, 1000, None);
    PostMessageW(hwnd, REDRAW, 0, 0);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    CLOCK.set(null_mut());
    if !hook.is_null() {
        UnhookWinEvent(hook);
    }
    APP.with(|a| {
        a.borrow_mut().take();
    });
    Ok(())
}

// Only used by --host-test after it verifies a private desktop and creates
// its own taskbar. Use the product message handlers but no tray or networking.
pub unsafe fn attach_test(hwnd: HWND) {
    let mut app = App::new(Settings::default(), model::defaults());
    app.isolated = true;
    APP.with(|a| *a.borrow_mut() = Some(app));
    SetTimer(hwnd, TIMER, 1000, None);
    PostMessageW(hwnd, REDRAW, 0, 0);
}

pub unsafe fn test_actions(hwnd: HWND) -> Result<(), String> {
    let old = rect(hwnd);
    SendMessageW(hwnd, WM_LBUTTONDOWN, 1, 0);
    SendMessageW(hwnd, WM_TIMER, TIMER, 0);
    let down = rect(hwnd);
    SendMessageW(hwnd, WM_CAPTURECHANGED, 0, 0);
    ReleaseCapture();
    if down.left != old.left {
        return Err("Stationary press changed clock position".into());
    }
    for action in [Action::Date, Action::Week, Action::Twelve] {
        with_app(|a| a.command(hwnd, action));
    }
    let expanded = rect(hwnd);
    let stored = settings::load(&profile());
    if expanded.right - expanded.left <= old.right - old.left
        || expanded.right != old.right
        || !stored.date
        || !stored.week
        || !stored.twelve
    {
        return Err("Host display command, persistence or width anchor".into());
    }
    for action in [
        Action::Date,
        Action::Week,
        Action::TwentyFour,
        Action::Snap,
        Action::Snap,
        Action::Reset,
    ] {
        with_app(|a| a.command(hwnd, action));
    }
    SendMessageW(hwnd, WM_TIMECHANGE, 0, 0);
    if rect(hwnd).left != old.left {
        return Err("Host layout did not return to original position".into());
    }
    Ok(())
}

pub unsafe fn detach_test(hwnd: HWND) {
    KillTimer(hwnd, TIMER);
    APP.with(|a| {
        a.borrow_mut().take();
    });
    DestroyWindow(hwnd);
}
