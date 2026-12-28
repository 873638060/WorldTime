//! Two-row taskbar surface. Windows owns the HWND and its styles. This module
//! owns only the memory DC, its bitmap and the font selected into that DC.
use crate::model::{self, City};
use crate::settings::Settings;
use std::mem::size_of;
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Globalization::{
    GetStringTypeW, C3_ALPHA, C3_NONSPACING, C3_VOWELMARK, CT_CTYPE3,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, UpdateLayeredWindow, SPI_GETHIGHCONTRAST, ULW_ALPHA,
};

const MINUTE: i64 = 600_000_000;

#[derive(Default)]
pub struct Layer {
    frame: Option<Frame>,
    presented: Option<(HWND, i32, i32)>,
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    date: bool,
    week: bool,
    twelve: bool,
    dpi: u32,
    dark: bool,
}

struct Frame {
    minute: i64,
    cities: [City; 2],
    style: Style,
    surface: Surface,
}

impl Layer {
    pub fn measure(
        &mut self,
        utc: i64,
        cities: &[City],
        settings: &Settings,
        dpi: u32,
        dark: bool,
    ) -> Result<(i32, i32), String> {
        let mut pins = cities.iter().filter(|city| city.pinned);
        let (Some(first), Some(second), None) = (pins.next(), pins.next(), pins.next()) else {
            return Err("请勾选两座任务栏城市。".into());
        };
        let style = Style {
            date: settings.date,
            week: settings.week,
            twelve: settings.twelve,
            dpi: if dpi == 0 { 96 } else { dpi.min(960) },
            dark,
        };
        let minute = utc.div_euclid(MINUTE);
        if let Some(f) = &self.frame {
            if minute == f.minute
                && f.style == style
                && &f.cities[0] == first
                && &f.cities[1] == second
            {
                return Ok((f.surface.width, f.surface.height));
            }
        }
        let rows = [cells(utc, first, style)?, cells(utc, second, style)?];
        let surface = Surface::render(rows, style)?;
        let size = (surface.width, surface.height);
        self.frame = Some(Frame {
            minute,
            cities: [first.clone(), second.clone()],
            style,
            surface,
        });
        self.presented = None;
        Ok(size)
    }

    /// # Safety
    /// The caller must own a live WS_EX_LAYERED window on this UI thread.
    pub unsafe fn paint(&mut self, hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
        if self.presented == Some((hwnd, x, y)) {
            return Ok(());
        }
        let s = &self.frame.as_ref().ok_or("时钟尚未完成布局。")?.surface;
        let size = SIZE {
            cx: s.width,
            cy: s.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &size,
            s.dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) == 0
        {
            return Err(format!(
                "UpdateLayeredWindow: {}",
                std::io::Error::last_os_error()
            ));
        }
        self.presented = Some((hwnd, x, y));
        Ok(())
    }

    pub fn invalidate(&mut self) {
        self.presented = None;
        if let Some(f) = &mut self.frame {
            // No i64 tick value divided by MINUTE can equal this sentinel.
            f.minute = i64::MIN;
        }
    }
}

fn short_name(name: &str) -> String {
    if name == "墨西哥城" {
        return "墨城".into();
    }
    if name.chars().count() <= 4 {
        return name.to_owned();
    }
    // Truncate at text-element boundaries, not at UTF-8 or UTF-16 offsets.
    let wide: Vec<_> = name.encode_utf16().collect();
    let mut types = vec![0u16; wide.len()];
    unsafe {
        GetStringTypeW(
            CT_CTYPE3,
            wide.as_ptr(),
            wide.len() as i32,
            types.as_mut_ptr(),
        )
    };
    let mut cursor = 0;
    let mut count = 0;
    for (i, ch) in name.char_indices() {
        // Precomposed Latin letters can carry both ALPHA and NONSPACING.
        let kind = u32::from(types[cursor]);
        let mark = kind & C3_ALPHA == 0 && kind & (C3_NONSPACING | C3_VOWELMARK) != 0;
        if !mark || count == 0 {
            if count == 4 {
                return name[..i].into();
            }
            count += 1;
        }
        cursor += ch.len_utf16();
    }
    name.to_owned()
}

fn cells(utc: i64, city: &City, style: Style) -> Result<Vec<Vec<u16>>, String> {
    let t = model::project(utc, &city.zone)
        .ok_or_else(|| format!("无法获取时区时间：{}", city.zone))?;
    let time = if style.twelve {
        format!(
            "{:02}:{:02} {}",
            (t.hour + 11) % 12 + 1,
            t.minute,
            if t.hour < 12 { "上午" } else { "下午" }
        )
    } else {
        format!("{:02}:{:02}", t.hour, t.minute)
    };
    let mut fields = vec![short_name(&city.name), time];
    if style.date {
        fields.push(format!("{:02}-{:02}", t.month, t.day));
    }
    if style.week {
        fields.push(
            ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][t.weekday as usize].into(),
        );
    }
    Ok(fields
        .into_iter()
        .map(|field| field.encode_utf16().collect())
        .collect())
}

fn foreground(dark: bool) -> u32 {
    let mut mode = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..HIGHCONTRASTW::default()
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
            return GetSysColor(COLOR_WINDOWTEXT);
        }
    }
    if dark {
        0xf5f5f5
    } else {
        0x1a1a1a
    }
}

struct Surface {
    dc: HDC,
    font: HFONT,
    bitmap: HBITMAP,
    old_font: HGDIOBJ,
    old_bitmap: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.old_bitmap.is_null() {
                SelectObject(self.dc, self.old_bitmap);
            }
            if !self.old_font.is_null() {
                SelectObject(self.dc, self.old_font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            DeleteDC(self.dc);
        }
    }
}

impl Surface {
    fn render(rows: [Vec<Vec<u16>>; 2], style: Style) -> Result<Self, String> {
        let px = |n: i32| (f64::from(n) * f64::from(style.dpi) / 96.0).round_ties_even() as i32;
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err("CreateCompatibleDC failed".into());
            }
            let mut s = Self {
                dc,
                font: null_mut(),
                bitmap: null_mut(),
                old_font: null_mut(),
                old_bitmap: null_mut(),
                bits: null_mut(),
                width: 0,
                height: 0,
            };
            s.font = CreateFontW(
                -px(12),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                ANTIALIASED_QUALITY.into(),
                DEFAULT_PITCH.into(),
                w!("Microsoft YaHei UI"),
            );
            if s.font.is_null() {
                return Err("CreateFontW failed".into());
            }
            s.old_font = SelectObject(dc, s.font);
            let mut metrics = TEXTMETRICW::default();
            if s.old_font.is_null() || GetTextMetricsW(dc, &mut metrics) == 0 {
                return Err("无法测量时钟字体。".into());
            }
            let inset = px(4);
            let gap = px(8);
            let row_height = px(18).max(metrics.tmHeight + 2);
            let mut x = inset;
            let mut columns = Vec::new();
            for column in 0..rows[0].len() {
                columns.push(x);
                let mut width = 0;
                for row in &rows {
                    let field = &row[column];
                    let mut size = SIZE::default();
                    if GetTextExtentPoint32W(dc, field.as_ptr(), field.len() as i32, &mut size) == 0
                    {
                        return Err("无法计算时钟列宽。".into());
                    }
                    width = width.max(size.cx);
                }
                x += width + 1 + gap;
            }
            s.width = x - gap + inset;
            s.height = 2 * (row_height + inset);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: s.width,
                    biHeight: -s.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..BITMAPINFOHEADER::default()
                },
                ..BITMAPINFO::default()
            };
            let mut bits = null_mut();
            s.bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if s.bitmap.is_null() || bits.is_null() {
                return Err("CreateDIBSection failed".into());
            }
            s.old_bitmap = SelectObject(dc, s.bitmap);
            if s.old_bitmap.is_null()
                || SetBkMode(dc, TRANSPARENT as i32) == 0
                || SetTextColor(dc, 0x00ffffff) == CLR_INVALID
            {
                return Err("无法初始化时钟位图。".into());
            }
            s.bits = bits.cast();
            let count = (s.width * s.height) as usize;
            s.bits.write_bytes(0, count);
            for (i, row) in rows.iter().enumerate() {
                let y = inset + i as i32 * row_height + (row_height - metrics.tmHeight) / 2;
                for (&left, text) in columns.iter().zip(row) {
                    if TextOutW(dc, left, y, text.as_ptr(), text.len() as i32) == 0 {
                        return Err("TextOutW failed".into());
                    }
                }
            }
            if GdiFlush() == 0 {
                return Err("GdiFlush failed".into());
            }
            let color = foreground(style.dark);
            for pixel in std::slice::from_raw_parts_mut(s.bits, count) {
                *pixel = premultiply(*pixel, color);
            }
            Ok(s)
        }
    }

    fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height) as usize) }
    }

    fn preview(&self, path: &Path, dark: bool) -> Result<(), String> {
        let bytes = self.width * self.height * 4;
        let mut out = Vec::with_capacity((54 + bytes) as usize);
        out.extend(b"BM");
        for word in [
            54 + bytes,
            0,
            54,
            40,
            self.width,
            -self.height,
            1 + (32 << 16),
            0,
            bytes,
            0,
            0,
            0,
            0,
        ] {
            out.extend(word.to_le_bytes());
        }
        let bg = if dark { 32 } else { 249 };
        for &pixel in self.pixels() {
            let background = (bg * (255 - (pixel >> 24)) + 127) / 255;
            let rgb = (pixel & 0x00ff_ffff) + background * 0x010101;
            out.extend((0xff00_0000 | rgb).to_le_bytes());
        }
        std::fs::write(path, out).map_err(|e| e.to_string())
    }
}

// GDI's high byte is undefined after TextOut. Use white-on-black coverage to
// build BGRA from a COLORREF. A background alpha of 1 keeps drag hit-testing.
fn premultiply(mask: u32, color: u32) -> u32 {
    let a = ((mask & 255) + ((mask >> 8) & 255) + ((mask >> 16) & 255) + 1) / 3;
    let component = |shift: u32| (((color >> shift) & 255) * a + 127) / 255;
    (a.max(1) << 24) | (component(0) << 16) | (component(8) << 8) | component(16)
}

pub fn self_test(out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let cities = model::defaults();
    let utc = 639_040_320_000_000_000 + 1145 * MINUTE; // 2026-01-15 19:05 UTC
    let mut layer = Layer::default();
    let rich = Settings {
        date: true,
        week: true,
        twelve: true,
        ..Settings::default()
    };
    let compact = layer.measure(utc, &cities, &Settings::default(), 96, true)?;
    for (dark, name) in [(false, "light"), (true, "dark")] {
        let mut previous = compact;
        for (dpi, percent) in [(96, 100), (144, 150)] {
            let size = layer.measure(utc, &cities, &rich, dpi, dark)?;
            if size.0 <= previous.0 || (dpi > 96 && size.1 <= previous.1) {
                return Err("时钟缩放检查失败。".into());
            }
            let surface = &layer.frame.as_ref().ok_or("时钟位图缺失。")?.surface;
            let pixels = surface.pixels();
            if pixels[0] != 0x0100_0000
                || !pixels
                    .chunks(pixels.len() / 2)
                    .all(|row| row.iter().any(|pixel| pixel >> 24 > 128))
            {
                return Err("时钟文字或透明度检查失败。".into());
            }
            surface.preview(&out.join(format!("layer-{name}-{percent}.bmp")), dark)?;
            previous = size;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAN_15: i64 = 639_040_320_000_000_000;

    #[test]
    fn taskbar_abbreviations_and_chinese_time_formats() {
        assert_eq!(short_name("墨西哥城"), "墨城");
        assert_eq!(short_name("墨西哥城东"), "墨西哥城");
        assert_eq!(short_name("A🌐BéC"), "A🌐Bé");
        assert_eq!(short_name("XYZe\u{301}f"), "XYZe\u{301}");
        let cities = model::defaults();
        let style = Style {
            date: true,
            week: true,
            twelve: true,
            dpi: 96,
            dark: false,
        };
        let fields = |utc, style| {
            cells(utc, &cities[0], style)
                .unwrap()
                .into_iter()
                .map(|text| String::from_utf16(&text).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            fields(JAN_15 + 360 * MINUTE, style),
            ["墨城", "12:00 上午", "01-15", "周四"]
        );
        assert_eq!(
            fields(JAN_15 + 1080 * MINUTE, style),
            ["墨城", "12:00 下午", "01-15", "周四"]
        );
        assert_eq!(
            fields(
                JAN_15,
                Style {
                    date: false,
                    twelve: false,
                    ..style
                }
            ),
            ["墨城", "18:00", "周三"]
        );
    }

    #[test]
    fn coverage_is_premultiplied_and_empty_background_is_clickable() {
        assert_eq!(premultiply(0xff000000, 0x112233), 0x01000000);
        assert_eq!(premultiply(0x00ffffff, 0x112233), 0xff332211);
        assert_eq!(premultiply(0x00808080, 0x112233), 0x801a1109);
        for a in 0..=255 {
            let pixel = premultiply(a * 0x010101, 0xff8018);
            for channel in [0, 8, 16] {
                assert!(((pixel >> channel) & 255) <= pixel >> 24);
            }
        }
    }

    #[test]
    fn cached_surface_survives_ticks_and_moves_but_not_visual_changes() {
        let mut layer = Layer::default();
        let mut cities = model::defaults();
        let mut settings = Settings::default();
        let dc = |l: &Layer| l.frame.as_ref().unwrap().surface.dc;
        let size = layer.measure(JAN_15, &cities, &settings, 96, true).unwrap();
        let first = dc(&layer);
        for i in 0..60 {
            settings.shift = i;
            let instant = JAN_15 + i64::from(i) * 10_000_000;
            assert_eq!(
                layer
                    .measure(instant, &cities, &settings, 96, true)
                    .unwrap(),
                size
            );
            assert_eq!(dc(&layer), first);
        }
        let instant = JAN_15 + MINUTE;
        layer
            .measure(instant, &cities, &settings, 96, true)
            .unwrap();
        assert_ne!(dc(&layer), first);
        let second = dc(&layer);
        layer
            .measure(instant, &cities, &settings, 96, false)
            .unwrap();
        assert_ne!(dc(&layer), second);
        cities[0].name = "测试名称".into();
        let wider = layer
            .measure(instant, &cities, &settings, 96, false)
            .unwrap();
        assert!(wider.0 > size.0);
        let changed = dc(&layer);
        layer.invalidate();
        layer
            .measure(instant, &cities, &settings, 96, false)
            .unwrap();
        assert_ne!(dc(&layer), changed);
        cities[2].pinned = true;
        assert!(layer
            .measure(instant, &cities, &settings, 96, false)
            .is_err());
    }

    #[test]
    fn offscreen_previews_have_two_rows_and_correct_dpi() {
        let dir = std::env::temp_dir().join(format!(
            "WorldTime-layer-{}-{}",
            std::process::id(),
            model::now_ticks()
        ));
        std::fs::create_dir(&dir).unwrap();
        self_test(&dir).unwrap();
        for theme in ["dark", "light"] {
            for (percent, min_height) in [(100, 44), (150, 66)] {
                let path = dir.join(format!("layer-{theme}-{percent}.bmp"));
                let bytes = std::fs::read(&path).unwrap();
                assert_eq!(&bytes[..2], b"BM");
                let height = -i32::from_le_bytes(bytes[22..26].try_into().unwrap());
                assert!(height >= min_height);
                std::fs::remove_file(path).unwrap();
            }
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
