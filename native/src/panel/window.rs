use super::*;

const AUTO_DISMISS: u32 = WM_APP + 101;

pub(super) unsafe fn work_area(anchor: RECT) -> RECT {
    let monitor = MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info) != 0 {
        return info.rcWork;
    }
    RECT {
        left: 0,
        top: 0,
        right: GetSystemMetrics(SM_CXSCREEN),
        bottom: GetSystemMetrics(SM_CYSCREEN),
    }
}

unsafe fn create(mut panel: Panel) -> HWND {
    let class = WNDCLASSW {
        hInstance: GetModuleHandleW(null()),
        lpszClassName: w!("WorldTime.Native.Panel"),
        style: CS_DROPSHADOW,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpfnWndProc: Some(window_proc),
        ..Default::default()
    };
    RegisterClassW(&class);
    let (x, y, w, h) = panel.bounds();
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.lpszClassName,
        w!("世界时钟"),
        WS_POPUP | WS_CLIPCHILDREN,
        x,
        y,
        w,
        h,
        panel.owner,
        null_mut(),
        class.hInstance,
        null(),
    );
    if hwnd.is_null() {
        return hwnd;
    }
    for (attr, value) in [(33, 2i32), (20, panel.dark as i32)] {
        DwmSetWindowAttribute(hwnd, attr, (&value as *const i32).cast(), 4);
    }
    panel.window = hwnd;
    PANEL.with(|slot| *slot.borrow_mut() = Some(panel));
    reflow(hwnd);
    hwnd
}

pub(super) unsafe fn show(panel: Panel) {
    let hwnd = create(panel);
    if hwnd.is_null() {
        return;
    }
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(hwnd);
}

unsafe fn make_inputs(hwnd: HWND, dpi: u32) -> bool {
    let font = canvas::font(px(14, dpi), false, false);
    let mut edits = [null_mut(); 2];
    for (i, edit) in edits.iter_mut().enumerate() {
        *edit = CreateWindowExW(
            0,
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            px(27, dpi),
            px(97 + 74 * i as i32, dpi),
            px(404, dpi),
            px(22, dpi),
            hwnd,
            (101 + i) as _,
            GetModuleHandleW(null()),
            null(),
        );
        if edit.is_null() {
            for input in edits {
                if !input.is_null() {
                    DestroyWindow(input);
                }
            }
            DeleteObject(font);
            return false;
        }
        SendMessageW(*edit, WM_SETFONT, font as usize, 0);
        SendMessageW(*edit, EM_SETLIMITTEXT, if i == 0 { 20 } else { 128 }, 0);
        SetWindowSubclass(*edit, Some(edit_proc), 1, hwnd as usize);
    }
    with_panel(|p| {
        p.edits = edits;
        p.edit_font = font;
    });
    true
}

// Reflow the existing HWNDs in place. Reopening the edit page here would erase
// a partially typed city name, search string or current text selection.
pub(super) unsafe fn resize_for_dpi(hwnd: HWND, dpi: u32) {
    let mut r = RECT::default();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return;
    }
    let work = work_area(r);
    let dpi = Panel::fit_dpi(work, dpi);
    let Some((page, edits, (mut x, mut y, w, h))) = with_panel(|p| {
        p.work = work;
        p.dpi = dpi;
        p.scroll = p.scroll.min(p.max_scroll());
        (p.page, p.edits, p.bounds())
    }) else {
        return;
    };
    if page != Page::Clock {
        x = r.left.min(work.right - w).max(work.left);
        y = r.top.min(work.bottom - h).max(work.top);
    }
    if !edits[0].is_null() {
        let new_font = canvas::font(px(14, dpi), false, false);
        if !new_font.is_null() {
            let old = with_panel(|p| std::mem::replace(&mut p.edit_font, new_font));
            for (i, edit) in edits.into_iter().enumerate() {
                SendMessageW(edit, WM_SETFONT, new_font as usize, 1);
                SetWindowPos(
                    edit,
                    null_mut(),
                    px(27, dpi),
                    px(97 + 74 * i as i32, dpi),
                    px(404, dpi),
                    px(22, dpi),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if let Some(font) = old {
                DeleteObject(font);
            }
        }
    }
    SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn reflow(hwnd: HWND) {
    let Some((page, bounds, dpi, name, previous)) =
        with_panel(|p| (p.page, p.bounds(), p.dpi, p.editor.name.clone(), p.edits))
    else {
        return;
    };
    let title = match page {
        Page::Clock => w!("世界时钟"),
        Page::List => w!("管理城市"),
        Page::Edit => w!("城市和时区"),
    };
    SetWindowTextW(hwnd, title);
    let (x, y, w, h) = bounds;
    let mut r = RECT::default();
    GetWindowRect(hwnd, &mut r);
    let keep = page != Page::Clock && r.right - r.left == w && r.bottom - r.top == h;
    SetWindowPos(
        hwnd,
        null_mut(),
        x,
        y,
        w,
        h,
        SWP_NOZORDER | SWP_NOACTIVATE | if keep { SWP_NOMOVE } else { 0 },
    );
    if page == Page::Edit {
        if previous[0].is_null() && !make_inputs(hwnd, dpi) {
            with_panel(|p| {
                p.change_page(Page::List);
                p.warning = "无法创建输入框".into();
            });
            InvalidateRect(hwnd, null(), 0);
            return;
        }
        let Some([name_box, search]) = with_panel(|p| p.edits) else {
            return;
        };
        // Avoid EN_CHANGE from clearing the preselected time zone.
        SetWindowTextW(name_box, wide(&name).as_ptr());
        SetWindowTextW(search, w!(""));
        ShowWindow(name_box, SW_SHOWNOACTIVATE);
        ShowWindow(search, SW_SHOWNOACTIVATE);
        if IsWindowVisible(hwnd) != 0 {
            SetFocus(name_box);
        }
        SendMessageW(name_box, EM_SETSEL, 0, -1);
    } else if !previous[0].is_null() {
        if IsWindowVisible(hwnd) != 0 {
            SetFocus(hwnd);
        }
        for input in previous {
            ShowWindow(input, SW_HIDE);
        }
    }
    InvalidateRect(hwnd, null(), 0);
}

pub(super) unsafe fn activate(hwnd: HWND, action: Action) {
    let Some((owner, effect)) = with_panel(|p| (p.owner, p.action(action))) else {
        return;
    };
    match effect {
        Effect::Close => {
            DestroyWindow(hwnd);
            return;
        }
        Effect::Notify(id) => {
            PostMessageW(owner, WM_APP + id, 0, 0);
        }
        Effect::Focus(i) => {
            if let Some(input) = with_panel(|p| p.edits[i]) {
                SetFocus(input);
            }
        }
        Effect::Save(rows) => match model::save_cities(&crate::profile(), &rows) {
            Ok(()) => {
                PostMessageW(owner, WM_APP + 43, 0, 0);
                DestroyWindow(hwnd);
                return;
            }
            Err(message) => {
                with_panel(|p| p.warning = message);
            }
        },
        Effect::Reflow => reflow(hwnd),
        Effect::Redraw => {}
    }
    InvalidateRect(hwnd, null(), 0);
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let parent = data as HWND;
    match msg {
        WM_KEYDOWN
            if matches!(
                wp as u16,
                VK_ESCAPE | VK_TAB | VK_RETURN | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT
            ) =>
        {
            PostMessageW(parent, msg, wp, lp);
            return 0;
        }
        WM_CHAR if matches!(wp as u16, VK_ESCAPE | VK_TAB | VK_RETURN) => return 0,
        WM_MOUSEWHEEL => {
            PostMessageW(parent, msg, wp, lp);
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, Some(edit_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

unsafe fn changed(input: HWND) {
    if GetWindowLongW(input, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
        return;
    }
    let mut text = [0u16; 130];
    let len = GetWindowTextW(input, text.as_mut_ptr(), text.len() as i32);
    let value = String::from_utf16_lossy(&text[..len as usize]);
    with_panel(|p| {
        if p.page != Page::Edit {
            return;
        }
        if input == p.edits[0] {
            p.editor.name = value;
            if !p.editor.matches.is_empty() {
                p.warning.clear();
            }
        } else if input == p.edits[1] {
            p.filter(&value, None);
        }
    });
}

fn key(p: &mut Panel, key: u16, shift: bool, focus: HWND) -> Action {
    use Action::*;
    if key == VK_ESCAPE {
        return Close;
    }
    if p.page == Page::Edit {
        match key {
            VK_TAB => return if focus == p.edits[0] { Search } else { Name },
            VK_RETURN => return Apply,
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if p.count() > 0 => {
                let delta = match key {
                    VK_UP => -1,
                    VK_DOWN => 1,
                    VK_PRIOR => -5,
                    _ => 5,
                };
                return Zone(
                    p.editor
                        .selected
                        .saturating_add_signed(delta)
                        .min(p.count() - 1),
                );
            }
            _ => return Idle,
        }
    }
    if key == VK_TAB {
        let actions: Vec<_> = p
            .hits
            .iter()
            .map(|h| h.1)
            .filter(|a| !matches!(a, Scroll | Slider | Step(_) | Field(_)))
            .collect();
        if !actions.is_empty() {
            let len = actions.len();
            let next = actions
                .iter()
                .position(|a| *a == p.key_focus)
                .map(|i| (i + if shift { len - 1 } else { 1 }) % len)
                .unwrap_or(if shift { len - 1 } else { 0 });
            p.key_focus = actions[next];
        }
    } else if matches!(key, VK_RETURN | VK_SPACE) {
        if p.hits.iter().any(|h| h.1 == p.key_focus) {
            return p.key_focus;
        }
        if p.page == Page::List {
            return Save;
        }
    } else if matches!(key, VK_PRIOR | VK_NEXT) {
        let by = p.visible() as isize * if key == VK_PRIOR { -1 } else { 1 };
        p.scroll = p.scroll.saturating_add_signed(by).min(p.max_scroll());
    } else if let Some(plan) = &mut p.plan {
        match key {
            VK_LEFT => plan.select((plan.active + 4) % 5),
            VK_RIGHT => plan.select((plan.active + 1) % 5),
            VK_UP => plan.step(1),
            VK_DOWN => plan.step(-1),
            _ => {}
        }
    }
    Idle
}

fn coords(lp: LPARAM, dpi: u32) -> (i32, i32) {
    (
        (lp as i16) as i32 * 96 / dpi as i32,
        ((lp >> 16) as i16) as i32 * 96 / dpi as i32,
    )
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dest = BeginPaint(hwnd, &mut ps);
    with_panel(|p| {
        let (_, _, w, h) = p.bounds();
        if let Ok(mut c) = Canvas::new(w, h, p.dpi) {
            p.draw(&mut c);
            c.blit(dest);
        }
    });
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(dpi) = with_panel(|p| (p.window == hwnd).then_some(p.dpi)).flatten() else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => paint(hwnd),
        WM_DPICHANGED => resize_for_dpi(hwnd, (wp & 0xffff) as u32),
        WM_SETCURSOR if lp as u16 == HTCLIENT as u16 && wp as HWND == hwnd => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(hwnd, &mut pt);
            let at = (pt.x * 96 / dpi as i32, pt.y * 96 / dpi as i32);
            let cursor = match with_panel(|p| p.hit(at)) {
                None | Some(Action::Idle) => IDC_ARROW,
                Some(Action::Name | Action::Search) => IDC_IBEAM,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), cursor));
            return 1;
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
        }
        WM_NCDESTROY => {
            if let Some(panel) = PANEL.with(|slot| slot.borrow_mut().take()) {
                if !panel.edit_font.is_null() {
                    DeleteObject(panel.edit_font);
                }
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_ACTIVATE => {
            if wp as u16 == WA_INACTIVE as u16 && with_panel(|p| p.may_dismiss()) == Some(true) {
                PostMessageW(hwnd, AUTO_DISMISS, 0, 0);
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        AUTO_DISMISS => {
            if !owns(GetForegroundWindow()) && with_panel(|p| p.may_dismiss()) == Some(true) {
                DestroyWindow(hwnd);
            }
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            let at = (pt.x * 96 / dpi as i32, pt.y * 96 / dpi as i32);
            if with_panel(|p| p.page != Page::Clock && at.1 < 53 && p.hit(at) == Action::Idle)
                == Some(true)
            {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_CTLCOLOREDIT => {
            let b = render::Palette::new(with_panel(|p| p.dark).unwrap_or(false));
            let dc = wp as HDC;
            SetTextColor(dc, canvas::color(b.text));
            SetBkColor(dc, canvas::color(b.card));
            SetDCBrushColor(dc, canvas::color(b.card));
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_COMMAND => {
            if (wp >> 16) as u32 == EN_CHANGE && lp != 0 {
                changed(lp as HWND);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_KEYDOWN => {
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let focus = GetFocus();
            if let Some(action) = with_panel(|p| key(p, wp as u16, shift, focus)) {
                activate(hwnd, action);
            }
        }
        WM_CHAR if (48..=57).contains(&wp) => {
            with_panel(|p| {
                if let Some(plan) = &mut p.plan {
                    plan.type_digit(wp as u8 as char);
                }
            });
            InvalidateRect(hwnd, null(), 0);
        }
        WM_MOUSEMOVE => {
            let at = coords(lp, dpi);
            let changed = with_panel(|p| {
                let before = p.hot;
                p.hot = p.hit(at);
                if matches!(p.pressed, Action::Slider | Action::Scroll) {
                    p.drag(at);
                    return true;
                }
                before != p.hot
            });
            if changed == Some(true) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_MOUSELEAVE => {
            with_panel(|p| p.hot = Action::Idle);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_LBUTTONDOWN => {
            let at = coords(lp, dpi);
            SetFocus(hwnd);
            SetCapture(hwnd);
            with_panel(|p| {
                p.key_focus = Action::Idle;
                p.pressed = p.hit(at);
                p.drag(at);
            });
            InvalidateRect(hwnd, null(), 0);
        }
        WM_CAPTURECHANGED => {
            with_panel(|p| p.pressed = Action::Idle);
        }
        WM_LBUTTONUP => {
            let at = coords(lp, dpi);
            let action = with_panel(|p| {
                let pressed = std::mem::replace(&mut p.pressed, Action::Idle);
                if p.hit(at) == pressed {
                    pressed
                } else {
                    Action::Idle
                }
            });
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            if let Some(a) = action {
                activate(hwnd, a);
            }
        }
        WM_MOUSEWHEEL => {
            let d = (wp >> 16) as i16 as i32;
            with_panel(|p| {
                if matches!(p.hot, Action::Field(_) | Action::Step(_) | Action::Slider) {
                    if let Some(plan) = &mut p.plan {
                        plan.step(d.signum());
                    }
                } else {
                    let rows = if p.page == Page::Edit { 3 } else { 1 };
                    p.scroll = p
                        .scroll
                        .saturating_add_signed(-d.signum() as isize * rows)
                        .min(p.max_scroll());
                }
            });
            InvalidateRect(hwnd, null(), 0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_menu_blocks_queued_dismissal_during_planning() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let mut panel = Panel::new(null_mut(), work, work, model::defaults(), false, 96);
        panel.utc = model::now_ticks();
        unsafe {
            let hwnd = create(panel);
            assert!(!hwnd.is_null() && IsWindowVisible(hwnd) == 0);
            activate(hwnd, Action::Plan);
            with_panel(|p| p.plan.as_mut().unwrap().slide(1258));
            begin_menu();
            begin_menu();
            SendMessageW(hwnd, WM_ACTIVATE, WA_INACTIVE as usize, 0);
            SendMessageW(hwnd, AUTO_DISMISS, 0, 0);
            end_menu();
            SendMessageW(hwnd, AUTO_DISMISS, 0, 0);
            assert_eq!(
                with_panel(|p| p.plan.as_ref().unwrap().minutes()),
                Some(1258)
            );
            end_menu();
            display_changed();
            assert_eq!(IsWindow(hwnd), 0);
        }
    }

    #[test]
    fn hidden_edit_messages_and_teardown() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        for dpi in [96, 144] {
            let mut panel = Panel::new(null_mut(), work, work, model::defaults(), true, dpi);
            panel.utc = model::now_ticks();
            unsafe {
                let hwnd = create(panel);
                assert!(!hwnd.is_null() && owns(hwnd));
                assert_eq!(IsWindowVisible(hwnd), 0);
                let live = model::resolve(2026, 11, 27, 11, 9, false).unwrap();
                update(live, false, true, None);
                assert_eq!(
                    with_panel(|p| p.sync_status()).unwrap(),
                    "正在获取网络时间…"
                );
                update(live + 600_000_000, false, false, Some(live));
                assert_eq!(
                    with_panel(|p| p.sync_status()).unwrap(),
                    "已联网校时 · 11:09"
                );
                update(live, false, false, None);
                assert!(with_panel(|p| p.sync_status().contains("离线")).unwrap());
                activate(hwnd, Action::Manage);
                activate(hwnd, Action::Edit(None));
                let [name, search] = with_panel(|p| p.edits).unwrap();
                assert!(!name.is_null() && !search.is_null());
                assert_eq!(IsWindowVisible(name), 0);
                assert_eq!(IsWindowVisible(search), 0);
                SetWindowTextW(name, w!("隐藏输入测试"));
                SetWindowTextW(search, w!("China Standard Time"));
                SendMessageW(name, EM_SETSEL, 1, 4);
                let target = if dpi == 96 { 144 } else { 96 };
                SendMessageW(hwnd, WM_DPICHANGED, target | (target << 16), 0);
                display_changed();
                assert_eq!(with_panel(|p| p.edits), Some([name, search]));
                assert_eq!(GetWindowTextLengthW(search), 19);
                assert_eq!(
                    SendMessageW(name, windows_sys::Win32::UI::Controls::EM_GETSEL, 0, 0),
                    1 | (4 << 16)
                );
                assert!(with_panel(|p| p.count() > 0 && p.count() < p.zones.len()).unwrap());
                activate(hwnd, Action::Apply);
                let draft = with_panel(|p| (p.rows.clone(), p.scroll));
                display_changed();
                assert_eq!(with_panel(|p| (p.rows.clone(), p.scroll)), draft);
                assert_eq!(
                    with_panel(|p| p.rows.last().unwrap().name.clone()).unwrap(),
                    "隐藏输入测试"
                );
                activate(hwnd, Action::Edit(Some(0)));
                let selected =
                    with_panel(|p| p.zones[p.editor.matches[p.editor.selected]].id.clone());
                assert_eq!(selected, Some(model::defaults()[0].zone.clone()));
                SetWindowTextW(name, w!("取消编辑"));
                SendMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                assert_eq!(with_panel(|p| p.rows[0].name.clone()).unwrap(), "墨西哥城");
                assert_eq!(IsWindowVisible(hwnd), 0);
                close();
                assert!(!owns(hwnd));
                assert_eq!(IsWindow(hwnd) | IsWindow(name) | IsWindow(search), 0);
            }
        }
    }
}
