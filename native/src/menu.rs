//! Native popup tracking and keyboard navigation with the clock's Fluent colors.
use crate::settings::{self, Settings};
use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED,
    ODT_MENU,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open,
    Date,
    Week,
    Twelve,
    TwentyFour,
    Snap,
    Reset,
    Swap,
    Monitor(String),
    Manage,
    Startup,
    Sync,
    Verify,
    Exit,
}

#[derive(Default)]
struct Item {
    name: String,
    glyph: u16,
    checked: bool,
    disabled: bool,
    action: Option<Action>,
    children: Vec<Item>,
}

fn command(name: &str, glyph: u16, action: Action, checked: bool) -> Item {
    Item {
        name: name.into(),
        glyph,
        checked,
        action: Some(action),
        ..Item::default()
    }
}

fn submenu(name: &str, glyph: u16, children: Vec<Item>) -> Item {
    Item {
        name: name.into(),
        glyph,
        children,
        ..Item::default()
    }
}

fn entries(
    s: &Settings,
    joined: bool,
    syncing: bool,
    startup: bool,
    displays: &[(String, bool)],
) -> Vec<Item> {
    use Action::*;
    let separator = Item::default;
    let mut position = vec![
        command("自动吸附", 0, Snap, s.snap),
        separator(),
        command("恢复默认位置", 0, Reset, false),
    ];
    if joined {
        position.push(command("交换时钟和电量条", 0, Swap, false));
    }
    position.push(separator());
    if !displays.iter().any(|(_, primary)| *primary) {
        position.push(command(
            "主显示器",
            0,
            Monitor(String::new()),
            s.monitor.is_empty(),
        ));
    }
    for (device, primary) in displays {
        let (name, target) = if *primary {
            ("主显示器".to_string(), String::new())
        } else {
            (
                format!("显示器 {}", device.rsplit('\\').next().unwrap_or(device)),
                device.clone(),
            )
        };
        let selected = s.monitor == target;
        position.push(command(&name, 0, Monitor(target), selected));
    }
    vec![
        command("世界时钟", 0xe917, Open, false),
        separator(),
        submenu(
            "显示内容",
            0xe8a5,
            vec![
                command("日期", 0, Date, s.date),
                command("星期", 0, Week, s.week),
            ],
        ),
        submenu(
            "时间格式",
            0xe823,
            vec![
                command("24 小时制", 0, TwentyFour, !s.twelve),
                command("12 小时制", 0, Twelve, s.twelve),
            ],
        ),
        submenu("位置", 0xe759, position),
        command("管理城市", 0, Manage, false),
        separator(),
        command("开机自启动", 0xe7e8, Startup, startup),
        Item {
            disabled: syncing,
            ..command("立即校时", 0xe895, Sync, false)
        },
        command("在 time.is 核对", 0xe774, Verify, false),
        separator(),
        command("退出", 0xe8bb, Exit, false),
    ]
}

struct Popup(HMENU);

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe { DestroyMenu(self.0) };
    }
}

struct Theme {
    dpi: i32,
    dark: bool,
    brush: HBRUSH,
    font: HFONT,
    icons: HFONT,
}

impl Drop for Theme {
    fn drop(&mut self) {
        unsafe {
            for object in [self.brush, self.font, self.icons] {
                if !object.is_null() {
                    DeleteObject(object);
                }
            }
        }
    }
}

impl Theme {
    fn px(&self, value: i32) -> i32 {
        (value * self.dpi + 48) / 96
    }

    unsafe fn new(dpi: u32, dark: bool) -> Option<Self> {
        // System menus honor the user's high-contrast palette and menu font.
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) == 0
            || hc.dwFlags & HCF_HIGHCONTRASTON != 0
        {
            return None;
        }
        let mut t = Self {
            dpi: if dpi == 0 { 96 } else { dpi.min(960) as i32 },
            dark,
            brush: CreateSolidBrush(if dark { 0x202020 } else { 0xf9f9f9 }),
            font: null_mut(),
            icons: null_mut(),
        };
        let height = -t.px(14);
        let font = |face: PCWSTR| {
            CreateFontW(
                height,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                face,
            )
        };
        t.font = font(w!("Segoe UI"));
        t.icons = font(w!("Segoe MDL2 Assets"));
        if t.font.is_null() || t.icons.is_null() || t.brush.is_null() {
            return None;
        }
        Some(t)
    }

    unsafe fn draw(&self, item: &Item, d: &DRAWITEMSTRUCT) -> Option<LRESULT> {
        let dc = d.hDC;
        let saved = SaveDC(dc);
        if saved == 0 {
            return None;
        }
        let r = d.rcItem;
        let px = |n| self.px(n);
        let disabled = item.disabled || d.itemState & (ODS_DISABLED | ODS_GRAYED) != 0;
        FillRect(dc, &r, self.brush);
        let brush = GetStockObject(DC_BRUSH);
        if item.name.is_empty() {
            let y = (r.top + r.bottom) / 2;
            let line = RECT {
                left: r.left + px(10),
                top: y,
                right: r.right - px(10),
                bottom: y + 1,
            };
            SetDCBrushColor(dc, if self.dark { 0x434343 } else { 0xe0e0e0 });
            FillRect(dc, &line, brush);
        } else {
            if !disabled && d.itemState & ODS_SELECTED != 0 {
                let hover = if self.dark { 0x3a3a3a } else { 0xeaeaea };
                SelectObject(dc, brush);
                SelectObject(dc, GetStockObject(DC_PEN));
                SetDCBrushColor(dc, hover);
                SetDCPenColor(dc, hover);
                RoundRect(
                    dc,
                    r.left + px(4),
                    r.top,
                    r.right - px(4),
                    r.bottom,
                    px(8),
                    px(8),
                );
            }
            let color = match (self.dark, disabled) {
                (true, true) => 0xb8b8b8,
                (true, false) => 0xf5f5f5,
                (false, true) => 0x606060,
                (false, false) => 0x1a1a1a,
            };
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color);
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
            let glyph = if item.checked || d.itemState & ODS_CHECKED != 0 {
                0xe73e
            } else {
                item.glyph
            };
            if glyph != 0 {
                SelectObject(dc, self.icons);
                let mut icon = RECT {
                    left: r.left + px(8),
                    right: r.left + px(28),
                    ..r
                };
                DrawTextW(dc, &glyph, 1, &mut icon, flags | DT_CENTER);
            }
            SelectObject(dc, self.font);
            let mut label = RECT {
                left: r.left + px(40),
                right: r.right - px(28),
                ..r
            };
            let text: Vec<_> = item.name.encode_utf16().collect();
            DrawTextW(
                dc,
                text.as_ptr(),
                text.len() as i32,
                &mut label,
                flags | DT_END_ELLIPSIS,
            );
        }
        RestoreDC(dc, saved);
        Some(1)
    }
}

// Store an index in dwItemData. Never interpret data from an unrelated menu
// as a pointer. The active model lives for the synchronous tracking loop only.
const TAG: usize = 0x5754_0000;
struct Model {
    rows: Vec<Item>,
    theme: Option<Theme>,
}
thread_local! {
    static ACTIVE: RefCell<Option<Rc<Model>>> = const { RefCell::new(None) };
}

impl Model {
    unsafe fn build(&mut self, items: Vec<Item>) -> Option<Popup> {
        let handle = CreatePopupMenu();
        if handle.is_null() {
            return None;
        }
        let menu = Popup(handle);
        if let Some(t) = &self.theme {
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND | MIM_STYLE,
                hbrBack: t.brush,
                dwStyle: MNS_NOCHECK,
                ..Default::default()
            };
            if SetMenuInfo(handle, &info) == 0 {
                return None;
            }
        }
        for (pos, mut row) in items.into_iter().enumerate() {
            let child = if row.children.is_empty() {
                None
            } else {
                Some(self.build(std::mem::take(&mut row.children))?)
            };
            let index = self.rows.len();
            let mut label: Vec<_> = row.name.encode_utf16().chain([0]).collect();
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_DATA,
                fType: if self.theme.is_some() {
                    MFT_OWNERDRAW
                } else {
                    MFT_STRING
                },
                wID: index as u32 + 1,
                dwItemData: TAG + index,
                ..Default::default()
            };
            if row.name.is_empty() {
                info.fType |= MFT_SEPARATOR;
            } else {
                info.fMask |= MIIM_STRING;
                info.dwTypeData = label.as_mut_ptr();
                info.cch = label.len() as u32 - 1;
            }
            if row.checked {
                info.fState |= MFS_CHECKED;
            }
            if row.disabled {
                info.fState |= MFS_DISABLED;
            }
            if let Some(popup) = &child {
                info.fMask |= MIIM_SUBMENU;
                info.hSubMenu = popup.0;
            }
            if InsertMenuItemW(handle, pos as u32, 1, &info) == 0 {
                return None;
            }
            // DestroyMenu on the parent now disposes of this submenu too.
            if let Some(popup) = child {
                std::mem::forget(popup);
            }
            self.rows.push(row);
        }
        Some(menu)
    }

    fn action(&self, command: i32) -> Option<Action> {
        let row = self
            .rows
            .get(usize::try_from(command).ok()?.checked_sub(1)?)?;
        if row.disabled {
            return None;
        }
        row.action.clone()
    }
}

/// # Safety
/// Forward the original parameters from the owner window's message procedure.
pub unsafe fn message(msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_MEASUREITEM | WM_DRAWITEM) || w != 0 || l == 0 {
        return None;
    }
    let model = ACTIVE.with_borrow(Clone::clone)?;
    let t = model.theme.as_ref()?;
    if msg == WM_MEASUREITEM {
        let m = &mut *(l as *mut MEASUREITEMSTRUCT);
        if m.CtlType != ODT_MENU {
            return None;
        }
        let row = model.rows.get(m.itemData.checked_sub(TAG)?)?;
        m.itemWidth = t.px(236) as u32;
        m.itemHeight = t.px(if row.name.is_empty() { 9 } else { 32 }) as u32;
        Some(1)
    } else {
        let d = &*(l as *const DRAWITEMSTRUCT);
        if d.CtlType != ODT_MENU {
            return None;
        }
        let row = model.rows.get(d.itemData.checked_sub(TAG)?)?;
        t.draw(row, d)
    }
}

/// # Safety
/// The owner must remain a live HWND and forward menu draw/measure messages.
/// Tracking runs a nested message loop. Do not hold a mutable application borrow.
pub unsafe fn show(
    owner: HWND,
    settings: &Settings,
    joined: bool,
    syncing: bool,
    dark: bool,
    dpi: u32,
    displays: &[(String, bool)],
) -> Option<Action> {
    let mut cursor = POINT::default();
    if owner.is_null() || ACTIVE.with_borrow(Option::is_some) || GetCursorPos(&mut cursor) == 0 {
        return None;
    }
    let startup = settings::autostart_enabled();
    let rows = || entries(settings, joined, syncing, startup, displays);
    let mut model = Model {
        rows: vec![],
        theme: Theme::new(dpi, dark),
    };
    let menu = model.build(rows()).or_else(|| {
        model.theme = None;
        model.rows.clear();
        model.build(rows())
    })?;
    let model = Rc::new(model);
    ACTIVE.set(Some(model.clone()));
    SetForegroundWindow(owner);
    let id = TrackPopupMenuEx(
        menu.0,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_WORKAREA,
        cursor.x,
        cursor.y,
        owner,
        null(),
    );
    PostMessageW(owner, WM_NULL, 0, 0);
    ACTIVE.take();
    drop(menu);
    model.action(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<(String, bool)> {
        vec![
            (r"\\.\DISPLAY1".into(), true),
            (r"\\.\DISPLAY2".into(), false),
        ]
    }

    #[test]
    fn actions_and_checks_match_the_current_settings() {
        let mut s = Settings::default();
        let rows = entries(&s, false, false, false, &[]);
        assert_eq!(rows[0].action, Some(Action::Open));
        assert!(rows[3].children[0].checked);
        assert!(!rows[3].children[1].checked);
        assert!(rows[4].children[0].checked);
        assert!(!rows[4]
            .children
            .iter()
            .any(|x| x.action == Some(Action::Swap)));
        assert_eq!(
            rows[4].children.last().unwrap().action,
            Some(Action::Monitor(String::new()))
        );
        assert!(!rows[7].checked);
        assert!(!rows[8].disabled);
        s.monitor = screens()[1].0.clone();
        s.twelve = true;
        s.date = true;
        s.snap = false;
        let rows = entries(&s, true, true, true, &screens());
        assert!(rows[2].children[0].checked);
        assert!(!rows[2].children[1].checked);
        assert!(!rows[3].children[0].checked);
        assert!(rows[3].children[1].checked);
        let position = &rows[4].children;
        assert!(!position[0].checked);
        assert_eq!(position[3].action, Some(Action::Swap));
        assert!(!position[5].checked);
        assert!(position[6].checked);
        assert_eq!(position[6].name, "显示器 DISPLAY2");
        assert_eq!(position[6].action, Some(Action::Monitor(s.monitor)));
        assert!(rows[7].checked);
        assert!(rows[8].disabled);
    }

    #[test]
    fn native_menu_structure_without_tracking_or_showing_a_window() {
        unsafe {
            for theme in [None, Theme::new(96, true), Theme::new(144, false)] {
                let mut model = Model {
                    rows: vec![],
                    theme,
                };
                let menu = model
                    .build(entries(&Settings::default(), true, true, true, &screens()))
                    .unwrap();
                assert_eq!(GetMenuItemCount(menu.0), 12);
                assert_eq!(GetMenuItemCount(GetSubMenu(menu.0, 2)), 2);
                assert_eq!(GetMenuItemCount(GetSubMenu(menu.0, 3)), 2);
                assert_eq!(GetMenuItemCount(GetSubMenu(menu.0, 4)), 7);
                let action = |m, index| model.action(GetMenuItemID(m, index) as i32);
                assert_eq!(action(menu.0, 0), Some(Action::Open));
                assert_eq!(action(menu.0, 8), None);
                assert_eq!(action(menu.0, 11), Some(Action::Exit));
                assert_eq!(action(GetSubMenu(menu.0, 4), 3), Some(Action::Swap));
                assert_eq!(
                    action(GetSubMenu(menu.0, 4), 5),
                    Some(Action::Monitor(String::new()))
                );
                assert_eq!(model.action(0), None);
                assert_eq!(model.action(i32::MAX), None);
                assert_ne!(GetMenuState(menu.0, 1, MF_BYPOSITION) & MF_SEPARATOR, 0);
                assert_ne!(GetMenuState(menu.0, 7, MF_BYPOSITION) & MF_CHECKED, 0);
                assert_ne!(GetMenuState(menu.0, 8, MF_BYPOSITION) & MFS_DISABLED, 0);
                if model.theme.is_some() {
                    assert_ne!(GetMenuState(menu.0, 0, MF_BYPOSITION) & MF_OWNERDRAW, 0);
                }
                drop(menu);
            }
        }
    }

    #[test]
    fn owner_measurements_are_scoped_to_the_active_menu() {
        unsafe {
            let Some(theme) = Theme::new(144, false) else {
                return;
            };
            let model = Model {
                rows: entries(&Settings::default(), false, false, false, &screens()),
                theme: Some(theme),
            };
            let mut m = MEASUREITEMSTRUCT {
                CtlType: ODT_MENU,
                itemData: TAG,
                ..Default::default()
            };
            let measure = |m: &mut MEASUREITEMSTRUCT, w| {
                message(WM_MEASUREITEM, w, (m as *mut MEASUREITEMSTRUCT) as LPARAM)
            };
            assert_eq!(measure(&mut m, 0), None);
            ACTIVE.set(Some(Rc::new(model)));
            assert_eq!(measure(&mut m, 0), Some(1));
            assert_eq!((m.itemWidth, m.itemHeight), (354, 48));
            m.itemData = TAG + 1;
            assert_eq!(measure(&mut m, 0), Some(1));
            assert_eq!(m.itemHeight, 14);
            m.itemData = 0;
            assert_eq!(measure(&mut m, 0), None);
            m.itemData = TAG;
            assert_eq!(measure(&mut m, 1), None);
            assert_eq!(message(WM_DRAWITEM, 0, 0), None);
            assert_eq!(message(WM_NULL, 0, 0), None);
            ACTIVE.take();
        }
    }

    #[test]
    fn both_palettes_paint_into_an_offscreen_bitmap_and_restore_the_dc() {
        unsafe {
            for dark in [false, true] {
                let Some(theme) = Theme::new(96, dark) else {
                    return;
                };
                let model = Model {
                    rows: entries(&Settings::default(), false, true, true, &screens()),
                    theme: Some(theme),
                };
                let dc = CreateCompatibleDC(null_mut());
                assert!(!dc.is_null());
                let bitmap = CreateBitmap(236, 32, 1, 32, null());
                assert!(!bitmap.is_null());
                let previous = SelectObject(dc, bitmap);
                let text_color = GetTextColor(dc);
                ACTIVE.set(Some(Rc::new(model)));
                for (index, expected) in [
                    (0, if dark { 0x3a3a3a } else { 0xeaeaea }),
                    (8, if dark { 0x202020 } else { 0xf9f9f9 }),
                ] {
                    let d = DRAWITEMSTRUCT {
                        CtlType: ODT_MENU,
                        itemData: TAG + index,
                        itemState: ODS_SELECTED,
                        hDC: dc,
                        rcItem: RECT {
                            left: 0,
                            top: 0,
                            right: 236,
                            bottom: 32,
                        },
                        ..Default::default()
                    };
                    assert_eq!(
                        message(WM_DRAWITEM, 0, (&d as *const DRAWITEMSTRUCT) as LPARAM),
                        Some(1)
                    );
                    assert_eq!(GetPixel(dc, 180, 16), expected);
                    assert_eq!(GetTextColor(dc), text_color);
                }
                ACTIVE.take();
                SelectObject(dc, previous);
                DeleteObject(bitmap);
                DeleteDC(dc);
            }
        }
    }
}
