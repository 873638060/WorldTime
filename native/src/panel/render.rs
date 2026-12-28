use super::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub text: u32,
    pub card: u32,
    bg: u32,
    border: u32,
    muted: u32,
    hover: u32,
    accent: u32,
    ink: u32,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        let mut mode = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        unsafe {
            if SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                mode.cbSize,
                (&mut mode as *mut HIGHCONTRASTW).cast(),
                0,
            ) != 0
                && mode.dwFlags & HCF_HIGHCONTRASTON != 0
            {
                let text = canvas::color(GetSysColor(COLOR_WINDOWTEXT));
                let bg = canvas::color(GetSysColor(COLOR_WINDOW));
                return Self {
                    text,
                    card: bg,
                    bg,
                    border: text,
                    muted: text,
                    hover: bg,
                    accent: text,
                    ink: bg,
                };
            }
        }
        if dark {
            Self {
                text: 0xf5f5f5,
                card: 0x2b2b2b,
                bg: 0x202020,
                border: 0x434343,
                muted: 0xb8b8b8,
                hover: 0x3a3a3a,
                accent: 0x60cdff,
                ink: 0x00283c,
            }
        } else {
            Self {
                text: 0x1a1a1a,
                card: 0xffffff,
                bg: 0xf9f9f9,
                border: 0xe0e0e0,
                muted: 0x606060,
                hover: 0xebebeb,
                accent: 0x0067c0,
                ink: 0xffffff,
            }
        }
    }
}

fn offset(value: i32) -> String {
    format!(
        "{}{:02}:{:02}",
        if value < 0 { "−" } else { "+" },
        value.abs() / 60,
        value.abs() % 60
    )
}

fn relative(value: i32) -> String {
    if value == 0 {
        return "与本地相同".to_owned();
    }
    let n = format!("{:.2}", value.abs() as f64 / 60.0);
    format!(
        "{} {} 小时",
        if value < 0 { "慢" } else { "快" },
        n.trim_end_matches('0').trim_end_matches('.')
    )
}

struct Draw<'a> {
    c: &'a mut Canvas,
    p: &'a Panel,
    palette: Palette,
    hits: Vec<(Rect, Action)>,
}

impl Panel {
    pub(super) fn draw(&mut self, c: &mut Canvas) {
        let palette = Palette::new(self.dark);
        let (w, h) = self.size();
        c.round((0, 0, w, h), palette.bg, palette.border, 0);
        let mut d = Draw {
            c,
            p: self,
            palette,
            hits: Vec::new(),
        };
        match self.page {
            Page::Clock => d.clock(),
            Page::List => d.list(),
            Page::Edit => d.edit(),
        }
        if self.max_scroll() > 0
            && (self.page != Page::Clock
                || self.plan.as_ref().is_none_or(|t| t.options().0.is_some()))
        {
            let r @ (x, y, w, h) = self.scrollbar();
            let thumb = (h * self.visible() as i32 / self.count() as i32).max(18);
            let y = y + ((h - thumb) as usize * self.scroll / self.max_scroll()) as i32;
            d.hits.push((r, Action::Scroll));
            d.c.round(
                (x + w / 2 - 2, y, 4, thumb),
                palette.muted,
                palette.muted,
                2,
            );
        }
        self.hits = d.hits;
    }
}

impl Draw<'_> {
    fn button(&mut self, r: Rect, text: &str, action: Action, primary: bool, enabled: bool) {
        let b = self.palette;
        let active = self.p.hot == action || self.p.pressed == action;
        let (bg, fg) = if !enabled {
            (b.hover, b.muted)
        } else if primary {
            (b.accent, b.ink)
        } else if active {
            (b.hover, b.text)
        } else {
            (b.card, b.text)
        };
        let line = if self.p.key_focus == action {
            b.text
        } else if primary {
            bg
        } else {
            b.border
        };
        self.c.round(r, bg, line, 5);
        self.c.text(r, text, 14, false, fg, DT_CENTER);
        if enabled {
            self.hits.push((r, action));
        }
    }

    fn check(&mut self, x: i32, y: i32, on: bool) {
        let b = self.palette;
        let r = (x, y, 18, 18);
        self.c.round(
            r,
            if on { b.accent } else { b.card },
            if on { b.accent } else { b.muted },
            4,
        );
        if on {
            self.c.text(r, "\u{e73e}", 13, true, b.ink, DT_CENTER);
        }
    }

    fn sky(&mut self, x: i32, y: i32, sun: bool) {
        let high_contrast = self.palette.card == self.palette.bg;
        if sun {
            let amber = if high_contrast {
                self.palette.text
            } else {
                0xe08e14
            };
            self.c.round((x - 4, y - 4, 8, 8), amber, amber, 4);
            for (dx, dy) in [
                (7, 0),
                (5, 5),
                (0, 7),
                (-5, 5),
                (-7, 0),
                (-5, -5),
                (0, -7),
                (5, -5),
            ] {
                self.c
                    .round((x + dx - 1, y + dy - 1, 2, 2), amber, amber, 1);
            }
        } else {
            let moon = if high_contrast {
                self.palette.text
            } else if self.p.dark {
                0xb0c4de
            } else {
                0x6a5acd
            };
            self.c.round((x - 7, y - 7, 14, 14), moon, moon, 7);
            self.c.round(
                (x - 3, y - 10, 14, 14),
                self.palette.card,
                self.palette.card,
                7,
            );
        }
    }

    fn planning(&mut self, plan: &Planner) -> Option<i64> {
        let b = self.palette;
        let (first, last) = plan.options();
        self.c.round((16, 79, 208, 28), b.card, b.border, 4);
        let positions = [(21, 40), (69, 22), (99, 22), (135, 22), (163, 22)];
        for (i, (x, w)) in positions.into_iter().enumerate() {
            let r = (x, 82, w, 22);
            let selected = plan.active == i;
            if selected {
                self.c.round(r, b.accent, b.accent, 3);
            }
            self.c.text(
                r,
                &plan.label(i),
                14,
                false,
                if selected { b.ink } else { b.text },
                DT_CENTER,
            );
            self.hits.push((r, Action::Field(i)));
        }
        for (x, s) in [(61, "-"), (91, "-"), (156, ":")] {
            self.c.text((x, 81, 8, 22), s, 13, false, b.text, DT_CENTER);
        }
        for (y, n, glyph) in [(80, 1, "\u{e70e}"), (93, -1, "\u{e70d}")] {
            let r = (194, y, 28, 13);
            self.c.text(r, glyph, 10, false, b.text, DT_CENTER);
            self.hits.push((r, Action::Step(n)));
        }
        if first != last {
            self.check(241, 84, plan.later);
            self.c
                .text((266, 80, 126, 26), "第二次出现", 13, false, b.text, DT_LEFT);
            self.hits.push(((238, 78, 154, 30), Action::Later));
        }
        let knob = 20 + (plan.minutes() * 368 + 719) / 1439;
        self.c.round((20, 121, 368, 4), b.border, b.border, 2);
        self.c
            .round((20, 121, (knob - 20).max(1), 4), b.accent, b.accent, 2);
        for i in 0..=12 {
            self.c.rect_fill((20 + i * 368 / 12, 135, 1, 3), b.muted);
        }
        self.c.round((knob - 5, 114, 10, 18), b.accent, b.accent, 4);
        self.hits.push(((14, 111, 380, 34), Action::Slider));
        if plan.later {
            last
        } else {
            first
        }
    }

    fn clock(&mut self) {
        let p = self.p;
        let b = self.palette;
        let h = p.size().1;
        self.c
            .text((18, 16, 134, 32), "世界时钟", 20, true, b.text, DT_LEFT);
        self.button((154, 16, 92, 32), "管理城市", Action::Manage, false, true);
        self.button(
            (254, 16, 96, 32),
            if p.plan.is_some() {
                "返回实时"
            } else {
                "时间推演"
            },
            Action::Plan,
            false,
            true,
        );
        self.button((360, 16, 32, 32), "×", Action::Close, false, true);
        self.c.text(
            (18, h - 88, 374, 20),
            &p.sync_status(),
            12,
            false,
            b.muted,
            DT_LEFT,
        );
        self.button((16, h - 52, 184, 36), "显示设置", Action::Menu, false, true);
        self.button(
            (208, h - 52, 184, 36),
            if p.syncing {
                "正在校时…"
            } else {
                "立即校时"
            },
            Action::Sync,
            true,
            !p.syncing,
        );
        let instant = match &p.plan {
            None => p.utc,
            Some(plan) => match self.planning(plan) {
                Some(v) => v,
                None => {
                    self.c.text(
                        (18, 52, 374, 20),
                        "此本地时刻因夏令时跳过，请调整时间",
                        12,
                        false,
                        b.accent,
                        DT_LEFT,
                    );
                    return;
                }
            },
        };
        let local = model::local(instant);
        let sub = if p.plan.is_some() {
            format!(
                "推演 · 本机 {:04}-{:02}-{:02} {:02}:{:02} {}",
                local.year,
                local.month,
                local.day,
                local.hour,
                local.minute,
                offset(local.offset)
            )
        } else {
            "各地时间 · 相对本机日期".to_owned()
        };
        self.c
            .text((18, 52, 374, 20), &sub, 12, false, b.muted, DT_LEFT);
        let w = if p.max_scroll() > 0 { 358 } else { 376 };
        for (i, city) in p.rows.iter().skip(p.scroll).take(p.visible()).enumerate() {
            let y = p.clock_top() + i as i32 * 80;
            self.c.round((16, y, w, 72), b.card, b.border, 5);
            self.c
                .text((52, y + 10, 132, 24), &city.name, 14, true, b.text, DT_LEFT);
            let Some(t) = model::project(instant, &city.zone) else {
                self.c.text(
                    (28, y + 38, 280, 20),
                    "无法获取此时区时间",
                    12,
                    false,
                    b.muted,
                    DT_LEFT,
                );
                continue;
            };
            self.sky(37, y + 22, t.sun);
            let delta = format!(
                "UTC{} · {}",
                offset(t.offset),
                relative(t.offset - local.offset)
            );
            self.c
                .text((28, y + 38, 178, 20), &delta, 11, false, b.muted, DT_LEFT);
            let time = if p.twelve {
                format!(
                    "{:02}:{:02} {}",
                    (t.hour + 11) % 12 + 1,
                    t.minute,
                    if t.hour < 12 { "上午" } else { "下午" }
                )
            } else {
                format!("{:02}:{:02}", t.hour, t.minute)
            };
            self.c
                .text((181, y + 5, w - 177, 34), &time, 30, true, b.text, DT_RIGHT);
            let day = match t.days {
                -2 => "前天",
                -1 => "昨天",
                1 => "明天",
                2 => "后天",
                _ => "今天",
            };
            let week = ["日", "一", "二", "三", "四", "五", "六"][t.weekday as usize];
            let date = format!("{} · {:02}-{:02} 周{}", day, t.month, t.day, week);
            self.c.text(
                (206, y + 39, w - 202, 20),
                &date,
                11,
                false,
                b.muted,
                DT_RIGHT,
            );
        }
    }

    fn list(&mut self) {
        let p = self.p;
        let b = self.palette;
        self.c
            .text((19, 15, 218, 36), "管理城市", 20, true, b.text, DT_LEFT);
        self.button(
            (279, 15, 116, 36),
            "＋ 添加城市",
            Action::Edit(None),
            false,
            true,
        );
        self.button((403, 15, 36, 36), "×", Action::Close, false, true);
        let n = p.rows.iter().filter(|c| c.pinned).count();
        let count = format!("勾选两座城市显示在任务栏   ·   已选 {n} / 2");
        self.c.text(
            (19, 55, 418, 22),
            if p.warning.is_empty() {
                &count
            } else {
                &p.warning
            },
            13,
            false,
            if n == 2 && p.warning.is_empty() {
                b.muted
            } else {
                b.accent
            },
            DT_LEFT,
        );
        let w = if p.max_scroll() > 0 { 398 } else { 422 };
        for (slot, city) in p.rows.iter().skip(p.scroll).take(5).enumerate() {
            let i = p.scroll + slot;
            let y = 89 + slot as i32 * 64;
            self.c.round((17, y, w, 56), b.card, b.border, 5);
            self.check(30, y + 19, city.pinned);
            self.hits.push(((22, y, w - 150, 56), Action::Pin(i)));
            self.c.text(
                (62, y + 5, w - 194, 24),
                &city.name,
                15,
                true,
                b.text,
                DT_LEFT,
            );
            let zone = p
                .zones
                .iter()
                .find(|z| z.id == city.zone)
                .map_or(&city.zone, |z| &z.standard);
            self.c
                .text((62, y + 29, w - 194, 20), zone, 12, false, b.muted, DT_LEFT);
            for (j, (action, glyph, enabled)) in [
                (Action::Move(i, -1), "\u{e70e}", i > 0),
                (Action::Move(i, 1), "\u{e70d}", i + 1 < p.rows.len()),
                (Action::Edit(Some(i)), "\u{e70f}", true),
                (Action::Remove(i), "\u{e74d}", true),
            ]
            .into_iter()
            .enumerate()
            {
                let r = (17 + w - 142 + j as i32 * 34, y + 12, 32, 32);
                if enabled {
                    if action == p.hot || action == p.key_focus {
                        self.c.round(r, b.hover, b.hover, 4);
                    }
                    self.hits.push((r, action));
                }
                self.c.text(
                    r,
                    glyph,
                    14,
                    false,
                    if enabled { b.muted } else { b.border },
                    DT_CENTER,
                );
            }
        }
        self.button((17, 427, 104, 36), "恢复默认", Action::Reset, false, true);
        self.button((223, 427, 104, 36), "取消", Action::Close, false, true);
        self.button((335, 427, 104, 36), "保存", Action::Save, true, n == 2);
    }

    fn edit(&mut self) {
        let p = self.p;
        let b = self.palette;
        let title = if p.editor.index.is_some() {
            "编辑城市"
        } else {
            "添加城市"
        };
        self.c
            .text((19, 15, 370, 36), title, 20, true, b.text, DT_LEFT);
        self.button((403, 15, 36, 36), "×", Action::Close, false, true);
        for (i, label) in ["城市名称", "搜索时区 · 输入地区、UTC 偏移或英文时区名"]
            .into_iter()
            .enumerate()
        {
            let y = 89 + i as i32 * 74;
            self.c
                .text((19, y - 26, 420, 22), label, 13, true, b.text, DT_LEFT);
            let r = (17, y, 424, 36);
            self.c.rect_fill(r, b.card);
            let focus = if p.edits[i].is_null() {
                i == 0
            } else {
                unsafe { GetFocus() == p.edits[i] }
            };
            self.c.rect_fill(
                (17, y + 34, 424, 2),
                if focus { b.accent } else { b.border },
            );
            self.hits
                .push((r, if i == 0 { Action::Name } else { Action::Search }));
        }
        // Offline preview has no child HWND. Live fields use native EDIT controls for IME.
        if p.edits[0].is_null() {
            self.c.text(
                (27, 96, 404, 22),
                &p.editor.name,
                14,
                false,
                b.text,
                DT_LEFT,
            );
        }
        self.c.rect_fill((17, 209, 422, 170), b.card);
        for (slot, &idx) in p.editor.matches.iter().skip(p.scroll).take(5).enumerate() {
            let i = p.scroll + slot;
            let r = (17, 209 + 34 * slot as i32, 405, 34);
            let selected = i == p.editor.selected;
            let invert = selected && b.card == b.bg;
            if selected || p.hot == Action::Zone(i) {
                self.c.rect_fill(r, if invert { b.text } else { b.hover });
            }
            self.c.text(
                (27, r.1, 385, 34),
                &p.zones[idx].label,
                14,
                false,
                if invert {
                    b.bg
                } else if selected {
                    b.accent
                } else {
                    b.text
                },
                DT_LEFT,
            );
            self.hits.push((r, Action::Zone(i)));
        }
        self.c
            .text((19, 387, 420, 28), &p.warning, 13, false, b.accent, DT_LEFT);
        self.button((223, 427, 104, 36), "取消", Action::Close, false, true);
        self.button(
            (335, 427, 104, 36),
            "确定",
            Action::Apply,
            true,
            !p.editor.matches.is_empty(),
        );
    }
}
