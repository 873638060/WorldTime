//! WorldTime flyout and city editor. All HWNDs live on the owner UI thread.
//! Actions update a private draft first. Dispatch Win32 commands after releasing
//! the state borrow, since focus, resize, edit and destroy can all re-enter us.
use crate::model::{self, City};
use std::{
    cell::RefCell,
    mem::size_of,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{EM_SETLIMITTEXT, EM_SETSEL, WM_MOUSELEAVE},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
};

#[path = "panel/canvas.rs"]
mod canvas;
#[path = "panel/planner.rs"]
mod planner;
#[path = "panel/render.rs"]
mod render;
#[path = "panel/window.rs"]
mod window;
use canvas::Canvas;
use planner::Planner;

type Rect = (i32, i32, i32, i32);
fn px(n: i32, dpi: u32) -> i32 {
    (n * dpi as i32 + 48) / 96
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn contains((x, y, w, h): Rect, (a, b): (i32, i32)) -> bool {
    a >= x && b >= y && a < x + w && b < y + h
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Clock,
    List,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Idle,
    Close,
    Sync,
    Menu,
    Manage,
    Plan,
    Later,
    Field(usize),
    Step(i32),
    Slider,
    Pin(usize),
    Move(usize, i32),
    Remove(usize),
    Edit(Option<usize>),
    Save,
    Reset,
    Name,
    Search,
    Zone(usize),
    Apply,
    Scroll,
}

enum Effect {
    Redraw,
    Reflow,
    Close,
    Notify(u32),
    Focus(usize),
    Save(Vec<City>),
}

#[derive(Debug, PartialEq)]
enum MenuReturn {
    None,
    Restore(HWND, HWND),
    Dismiss(HWND),
}

#[derive(Default)]
struct Editor {
    index: Option<usize>,
    name: String,
    matches: Vec<usize>,
    selected: usize,
}

struct ZoneChoice {
    id: String,
    label: String,
    standard: String,
    search: String,
}

impl From<model::Zone> for ZoneChoice {
    fn from(zone: model::Zone) -> Self {
        let model::Zone { id, label } = zone;
        let standard = model::standard_name(&id).unwrap_or_else(|| id.clone());
        let search = format!("{label} {id} {standard}")
            .to_lowercase()
            .replace('−', "-");
        Self {
            id,
            label,
            standard,
            search,
        }
    }
}

struct Panel {
    window: HWND,
    owner: HWND,
    edits: [HWND; 2],
    edit_font: HFONT,
    anchor: RECT,
    work: RECT,
    dpi: u32,
    dark: bool,
    rows: Vec<City>,
    zones: Vec<ZoneChoice>,
    page: Page,
    plan: Option<Planner>,
    editor: Editor,
    warning: String,
    utc: i64,
    twelve: bool,
    syncing: bool,
    synced: Option<i64>,
    scroll: usize,
    hits: Vec<(Rect, Action)>,
    pressed: Action,
    hot: Action,
    key_focus: Action,
    menu_depth: u32,
    menu_focus: HWND,
}

impl Panel {
    fn fit_dpi(work: RECT, dpi: u32) -> u32 {
        let max_dpi =
            (96 * (work.right - work.left) / 472).min(96 * (work.bottom - work.top) / 496);
        (if dpi == 0 { 96 } else { dpi }).clamp(48, max_dpi.clamp(48, 768) as u32)
    }

    fn new(owner: HWND, anchor: RECT, work: RECT, rows: Vec<City>, dark: bool, dpi: u32) -> Self {
        Self {
            owner,
            window: null_mut(),
            edits: [null_mut(); 2],
            edit_font: null_mut(),
            anchor,
            work,
            dpi: Self::fit_dpi(work, dpi),
            dark,
            rows,
            utc: 0,
            twelve: false,
            syncing: false,
            synced: None,
            page: Page::Clock,
            zones: Vec::new(),
            plan: None,
            editor: Editor::default(),
            warning: String::new(),
            scroll: 0,
            hits: Vec::new(),
            pressed: Action::Idle,
            hot: Action::Idle,
            key_focus: Action::Idle,
            menu_depth: 0,
            menu_focus: null_mut(),
        }
    }

    fn may_dismiss(&self) -> bool {
        self.page == Page::Clock && self.menu_depth == 0
    }

    fn enter_menu(&mut self, foreground: HWND, focus: HWND) {
        if self.menu_depth == 0 {
            self.menu_focus = if foreground == self.window
                && self.page == Page::Edit
                && !focus.is_null()
                && self.edits.contains(&focus)
            {
                focus
            } else if foreground == self.window || self.page == Page::Clock {
                self.window
            } else {
                null_mut()
            };
        }
        self.menu_depth += 1;
    }

    fn leave_menu(&mut self, foreground: HWND) -> MenuReturn {
        if self.menu_depth == 0 {
            return MenuReturn::None;
        }
        self.menu_depth -= 1;
        if self.menu_depth != 0 {
            return MenuReturn::None;
        }
        let focus = std::mem::replace(&mut self.menu_focus, null_mut());
        if !foreground.is_null() && (foreground == self.owner || foreground == self.window) {
            if !focus.is_null() {
                return MenuReturn::Restore(self.window, focus);
            }
        } else if self.may_dismiss() {
            return MenuReturn::Dismiss(self.window);
        }
        MenuReturn::None
    }

    fn clock_top(&self) -> i32 {
        if self.plan.is_some() {
            156
        } else {
            84
        }
    }

    fn sync_status(&self) -> String {
        if self.syncing {
            return "正在获取网络时间…".into();
        }
        match self.synced {
            Some(utc) => {
                let t = model::local(utc);
                format!("已联网校时 · {:02}:{:02}", t.hour, t.minute)
            }
            None => "使用系统时间 · 离线也可使用".into(),
        }
    }

    fn visible(&self) -> usize {
        if self.page != Page::Clock {
            return 5;
        }
        let room = (self.work.bottom - self.work.top) * 96 / self.dpi as i32;
        let count = (room - 16 - self.clock_top() - 96) / 80;
        self.rows.len().min(count.clamp(1, 5) as usize).max(1)
    }

    fn size(&self) -> (i32, i32) {
        if self.page == Page::Clock {
            (408, self.clock_top() + 96 + 80 * self.visible() as i32)
        } else {
            (456, 480)
        }
    }

    fn bounds(&self) -> Rect {
        let (w, h) = self.size();
        let (w, h, gap) = (px(w, self.dpi), px(h, self.dpi), px(8, self.dpi));
        let r = self.work;
        if self.page != Page::Clock {
            return ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2, w, h);
        }
        let mut y = self.anchor.top - h - gap;
        if y < r.top {
            y = self.anchor.bottom + gap;
        }
        let x = (self.anchor.right - w)
            .min(r.right - gap - w)
            .max(r.left + gap);
        (x, y.min(r.bottom - gap - h).max(r.top + gap), w, h)
    }

    fn count(&self) -> usize {
        if self.page == Page::Edit {
            self.editor.matches.len()
        } else {
            self.rows.len()
        }
    }

    fn max_scroll(&self) -> usize {
        self.count().saturating_sub(self.visible())
    }

    fn reveal(&mut self, index: usize) {
        self.scroll = self
            .scroll
            .min(index)
            .max((index + 1).saturating_sub(self.visible()))
            .min(self.max_scroll());
    }

    fn scrollbar(&self) -> Rect {
        match self.page {
            Page::Clock => (378, self.clock_top(), 14, 80 * self.visible() as i32 - 8),
            Page::List => (423, 89, 16, 312),
            Page::Edit => (423, 209, 16, 170),
        }
    }

    fn hit(&self, at: (i32, i32)) -> Action {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| contains(*r, at))
            .map_or(Action::Idle, |pair| pair.1)
    }

    fn change_page(&mut self, page: Page) {
        self.page = page;
        self.hits.clear();
        self.key_focus = Action::Idle;
        self.hot = Action::Idle;
        self.pressed = Action::Idle;
        self.warning.clear();
        self.scroll = 0;
    }

    fn filter(&mut self, query: &str, selected: Option<&str>) {
        let key = query.trim().to_lowercase().replace('−', "-");
        self.editor.matches = self
            .zones
            .iter()
            .enumerate()
            .filter_map(|(i, zone)| zone.search.contains(&key).then_some(i))
            .collect();
        self.editor.selected = self
            .editor
            .matches
            .iter()
            .position(|&i| Some(self.zones[i].id.as_str()) == selected)
            .unwrap_or(0);
        self.scroll = self
            .editor
            .selected
            .saturating_sub(2)
            .min(self.max_scroll());
        self.warning = if self.editor.matches.is_empty() {
            "未找到匹配时区，请换个关键词。".into()
        } else {
            String::new()
        };
    }

    fn apply_edit(&mut self) -> Result<(), String> {
        let e = &self.editor;
        let zone = *e.matches.get(e.selected).ok_or("请选择时区。")?;
        let name = e.name.trim();
        if name.is_empty() || name.encode_utf16().count() > 20 || name.chars().any(char::is_control)
        {
            return Err("城市名请用 1 至 20 个字符。".into());
        }
        let index = e.index.unwrap_or(self.rows.len());
        if self
            .rows
            .iter()
            .enumerate()
            .any(|(i, c)| i != index && c.name.to_lowercase() == name.to_lowercase())
        {
            return Err("城市名称不能重复。".into());
        }
        let city = City {
            name: name.to_owned(),
            zone: self.zones[zone].id.clone(),
            pinned: self.rows.get(index).is_some_and(|city| city.pinned),
        };
        if index == self.rows.len() {
            self.rows.push(city);
        } else {
            self.rows[index] = city;
        }
        self.change_page(Page::List);
        self.reveal(index);
        Ok(())
    }

    fn action(&mut self, action: Action) -> Effect {
        use Action::*;
        match action {
            Close if self.page == Page::Edit => {
                let index = self.editor.index.unwrap_or(0);
                self.change_page(Page::List);
                self.reveal(index);
                return Effect::Reflow;
            }
            Close => return Effect::Close,
            Sync if !self.syncing => return Effect::Notify(41),
            Menu => return Effect::Notify(42),
            Manage => {
                self.zones = model::zones().into_iter().map(ZoneChoice::from).collect();
                self.plan = None;
                self.change_page(Page::List);
                return Effect::Reflow;
            }
            Plan => {
                self.plan = self.plan.is_none().then(|| Planner::new(self.utc));
                self.scroll = self.scroll.min(self.max_scroll());
                self.hits.clear();
                return Effect::Reflow;
            }
            Field(i) => {
                if let Some(p) = &mut self.plan {
                    p.select(i);
                }
            }
            Step(n) => {
                if let Some(p) = &mut self.plan {
                    p.step(n);
                }
            }
            Later => {
                if let Some(p) = &mut self.plan {
                    p.later = !p.later;
                }
            }
            Edit(index) => {
                self.change_page(Page::Edit);
                let city = index.and_then(|i| self.rows.get(i));
                let zone = city.map_or_else(model::local_zone_id, |c| c.zone.clone());
                self.editor.index = index;
                self.editor.name = city.map_or_else(String::new, |c| c.name.clone());
                self.filter("", Some(&zone));
                return Effect::Reflow;
            }
            Apply => match self.apply_edit() {
                Ok(()) => return Effect::Reflow,
                Err(err) => self.warning = err,
            },
            Name => return Effect::Focus(0),
            Search => return Effect::Focus(1),
            Zone(i) if i < self.count() => {
                self.editor.selected = i;
                self.reveal(i);
            }
            Pin(i) if i < self.rows.len() => self.rows[i].pinned ^= true,
            Move(i, by) if i < self.rows.len() => {
                let other = i.saturating_add_signed(by as isize);
                if other < self.rows.len() {
                    self.rows.swap(i, other);
                    self.reveal(other);
                }
            }
            Remove(i) if i < self.rows.len() => {
                self.rows.remove(i);
                self.scroll = self.scroll.min(self.max_scroll());
            }
            Reset => {
                self.rows = model::defaults();
                self.scroll = 0;
            }
            Save => match model::validate(&self.rows) {
                Ok(()) => return Effect::Save(self.rows.clone()),
                Err(err) => self.warning = err,
            },
            _ => {}
        }
        if self.page == Page::List && action != Save {
            self.warning.clear();
        }
        Effect::Redraw
    }

    fn drag(&mut self, (x, y): (i32, i32)) {
        if self.pressed == Action::Slider {
            if let Some(p) = &mut self.plan {
                p.slide(((x - 20) * 1439 + 184) / 368);
            }
        } else if self.pressed == Action::Scroll {
            let (_, top, _, height) = self.scrollbar();
            let thumb = (height * self.visible() as i32 / self.count().max(1) as i32).max(18);
            let span = (height - thumb).max(1) as usize;
            let y = (y - top - thumb / 2).max(0) as usize;
            self.scroll = ((y * self.max_scroll() + span / 2) / span).min(self.max_scroll());
        }
    }
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

fn with_panel<T>(f: impl FnOnce(&mut Panel) -> T) -> Option<T> {
    PANEL.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

pub unsafe fn owns(hwnd: HWND) -> bool {
    !hwnd.is_null() && with_panel(|p| p.window == hwnd || p.edits.contains(&hwnd)).unwrap_or(false)
}

pub unsafe fn close() {
    if let Some(hwnd) = with_panel(|p| p.window) {
        DestroyWindow(hwnd);
    }
}

/// A clock flyout is anchored to the overlay. The editor is an independent,
/// movable draft and must survive monitor removal, switching and DPI changes.
pub unsafe fn display_changed() {
    match with_panel(|p| (p.page, p.window)) {
        Some((Page::Clock, hwnd)) => {
            DestroyWindow(hwnd);
        }
        Some((_, hwnd)) => window::resize_for_dpi(hwnd, GetDpiForWindow(hwnd)),
        None => {}
    }
}

/// TrackPopupMenuEx runs a nested message pump while the overlay owns focus.
/// Protect both immediate deactivations and dismissals already in the queue.
pub unsafe fn begin_menu() {
    let foreground = GetForegroundWindow();
    let focus = GetFocus();
    with_panel(|p| p.enter_menu(foreground, focus));
}

pub unsafe fn end_menu() {
    let foreground = GetForegroundWindow();
    match with_panel(|p| p.leave_menu(foreground)) {
        Some(MenuReturn::Restore(hwnd, focus)) if IsWindowVisible(hwnd) != 0 => {
            if foreground != hwnd {
                SetForegroundWindow(hwnd);
            }
            if GetForegroundWindow() == hwnd && owns(focus) && IsWindowVisible(focus) != 0 {
                SetFocus(focus);
            }
        }
        Some(MenuReturn::Dismiss(hwnd)) => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

pub unsafe fn toggle(
    owner: HWND,
    anchor: RECT,
    cities: Vec<City>,
    utc: i64,
    twelve: bool,
    dark: bool,
    dpi: u32,
) {
    if let Some((hwnd, page)) = with_panel(|p| (p.window, p.page)) {
        // Do not discard an unsaved city draft when the overlay is clicked.
        if page == Page::Clock {
            close();
        } else {
            SetForegroundWindow(hwnd);
        }
        return;
    }
    let mut panel = Panel::new(owner, anchor, window::work_area(anchor), cities, dark, dpi);
    panel.utc = utc;
    panel.twelve = twelve;
    window::show(panel);
}

pub unsafe fn manage(owner: HWND, anchor: RECT, cities: Vec<City>, dark: bool, dpi: u32) {
    if let Some(hwnd) = with_panel(|p| p.window) {
        if with_panel(|p| p.page) == Some(Page::Clock) {
            window::activate(hwnd, Action::Manage);
        }
        SetForegroundWindow(hwnd);
        return;
    }
    let mut panel = Panel::new(owner, anchor, window::work_area(anchor), cities, dark, dpi);
    panel.action(Action::Manage);
    window::show(panel);
}

pub unsafe fn update(utc: i64, twelve: bool, syncing: bool, synced: Option<i64>) {
    let repaint = with_panel(|p| {
        let changed = (p.plan.is_none() && p.utc / 600_000_000 != utc / 600_000_000)
            || p.twelve != twelve
            || p.syncing != syncing
            || p.synced != synced;
        p.utc = utc;
        p.twelve = twelve;
        p.syncing = syncing;
        p.synced = synced;
        (p.page == Page::Clock && changed).then_some(p.window)
    });
    if let Some(Some(hwnd)) = repaint {
        InvalidateRect(hwnd, null(), 0);
    }
}

/// No live window, settings, network or owner notifications are used in this test.
pub unsafe fn self_test(owner: HWND, out: &Path) -> Result<(), String> {
    let work = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };
    let anchor = RECT {
        left: -360,
        top: 1040,
        right: -240,
        bottom: 1080,
    };
    for (dpi, dark) in [(96, false), (96, true), (144, false), (144, true)] {
        let mut panel = Panel::new(owner, anchor, work, model::defaults(), dark, dpi);
        panel.utc =
            model::resolve(2026, 11, 27, 11, 9, false).ok_or("Cannot resolve preview time")?;
        let preview = |p: &mut Panel, name: &str| -> Result<(), String> {
            let (x, y, w, h) = p.bounds();
            if x < work.left || x + w > work.right || y < work.top || y + h > work.bottom {
                return Err("Flyout leaves the monitor work area".into());
            }
            let mut c = Canvas::new(w, h, dpi)?;
            p.draw(&mut c);
            let theme = if dark { "dark" } else { "light" };
            let scale = if dpi == 96 { "" } else { "-150" };
            c.snapshot(&out.join(format!("{name}-{theme}{scale}.bmp")))
        };
        preview(&mut panel, "flyout")?;
        panel.synced = Some(panel.utc);
        if panel.sync_status() != "已联网校时 · 11:09" {
            return Err("Bad local sync time".into());
        }
        panel.synced = None;
        if !panel.sync_status().contains("离线") {
            return Err("Stale network status".into());
        }
        panel.action(Action::Plan);
        panel.utc += 3 * 60 * 600_000_000;
        if panel.plan.as_ref().map(Planner::minutes) != Some(11 * 60 + 9) {
            return Err("Unfrozen plan".into());
        }
        preview(&mut panel, "plan")?;
        panel.action(Action::Plan);
        if panel.plan.is_some() {
            return Err("Return to live failed".into());
        }
        panel.action(Action::Manage);
        preview(&mut panel, "cities")?;
        panel.action(Action::Edit(Some(0)));
        preview(&mut panel, "edit")?;
        panel.action(Action::Close);
        exercise_draft(&mut panel)?;
    }
    Ok(())
}

fn exercise_draft(p: &mut Panel) -> Result<(), String> {
    let original = p.rows.clone();
    p.action(Action::Move(0, 1));
    if !p.rows[1].pinned || p.rows[1].name != original[0].name {
        return Err("City move".into());
    }
    p.action(Action::Edit(None));
    p.filter("no such time zone", None);
    if p.apply_edit().is_ok() {
        return Err("Accepted missing zone".into());
    }
    p.filter("china standard time", Some("China Standard Time"));
    p.editor.name = p.rows[0].name.clone();
    if p.apply_edit().is_ok() {
        return Err("Accepted duplicate".into());
    }
    p.editor.name = "测试城市".into();
    p.apply_edit()?;
    if p.rows.len() != 6 || p.rows[5].zone != "China Standard Time" {
        return Err("City add".into());
    }
    p.action(Action::Edit(Some(5)));
    p.editor.name = "改名".into();
    p.apply_edit()?;
    if p.rows[5].name != "改名" {
        return Err("City rename".into());
    }
    p.action(Action::Pin(0));
    if matches!(p.action(Action::Save), Effect::Save(_)) {
        return Err("Accepted one pin".into());
    }
    p.action(Action::Pin(5));
    if !matches!(p.action(Action::Save), Effect::Save(_)) {
        return Err("Rejected two pins".into());
    }
    p.action(Action::Remove(5));
    if p.rows.len() != 5 {
        return Err("City remove".into());
    }
    p.action(Action::Reset);
    if p.rows != original {
        return Err("Reset city list".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_returns_only_to_our_foreground_window() {
        // These IDs exercise the focus decision without activating any HWND.
        let (owner, hwnd, outside, edit) = (
            1usize as HWND,
            2usize as HWND,
            3usize as HWND,
            4usize as HWND,
        );
        let mut p = Panel::new(
            owner,
            RECT::default(),
            RECT::default(),
            model::defaults(),
            false,
            96,
        );
        p.window = hwnd;
        p.enter_menu(hwnd, hwnd);
        p.enter_menu(owner, owner);
        assert!(!p.may_dismiss());
        assert_eq!(p.leave_menu(owner), MenuReturn::None);
        assert!(!p.may_dismiss());
        assert_eq!(p.leave_menu(owner), MenuReturn::Restore(hwnd, hwnd));
        assert!(p.may_dismiss());
        p.enter_menu(hwnd, hwnd);
        assert_eq!(p.leave_menu(outside), MenuReturn::Dismiss(hwnd));
        p.page = Page::Edit;
        p.edits[1] = edit;
        p.enter_menu(hwnd, edit);
        assert_eq!(p.leave_menu(owner), MenuReturn::Restore(hwnd, edit));
        p.enter_menu(hwnd, edit);
        assert_eq!(p.leave_menu(outside), MenuReturn::None);
        p.enter_menu(outside, null_mut());
        assert_eq!(p.leave_menu(owner), MenuReturn::None);
    }

    #[test]
    fn draft_validation() {
        let mut p = Panel::new(
            null_mut(),
            RECT::default(),
            RECT::default(),
            model::defaults(),
            false,
            96,
        );
        p.action(Action::Manage);
        exercise_draft(&mut p).unwrap();
    }

    #[test]
    fn offscreen_pages_and_hit_targets() {
        let work = RECT {
            left: -1280,
            top: 0,
            right: 0,
            bottom: 720,
        };
        let mut p = Panel::new(null_mut(), work, work, model::defaults(), true, 144);
        p.utc = model::now_ticks();
        let check = |p: &mut Panel, action| {
            let (_, _, w, h) = p.bounds();
            let mut c = unsafe { Canvas::new(w, h, p.dpi).unwrap() };
            p.draw(&mut c);
            assert!(p.hits.iter().any(|h| h.1 == action));
            let (w, h) = p.size();
            for &((x, y, dx, dy), expected) in &p.hits {
                assert!(x >= 0 && y >= 0 && x + dx <= w && y + dy <= h);
                assert_eq!(p.hit((x + dx / 2, y + dy / 2)), expected);
            }
        };
        check(&mut p, Action::Plan);
        p.action(Action::Plan);
        check(&mut p, Action::Slider);
        assert!(p.max_scroll() > 0);
        p.action(Action::Manage);
        check(&mut p, Action::Edit(Some(0)));
        p.action(Action::Edit(Some(0)));
        check(&mut p, Action::Apply);
        if let Some(out) = std::env::var_os("WORLDTIME_PANEL_TEST_PREVIEWS") {
            unsafe {
                self_test(null_mut(), Path::new(&out)).unwrap();
            }
        }
    }
}
