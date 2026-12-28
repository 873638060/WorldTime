use super::{px, Rect};
use std::{ffi::c_void, mem::size_of, path::Path, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{Foundation::RECT, Graphics::Gdi::*},
};

pub(super) fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

pub(super) unsafe fn font(px: i32, bold: bool, icon: bool) -> HFONT {
    let face = if icon {
        w!("Segoe MDL2 Assets")
    } else {
        w!("Segoe UI")
    };
    CreateFontW(
        -px,
        0,
        0,
        0,
        if bold { 700 } else { 400 },
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        face,
    )
}

/// Top-down 32-bit DIB used for both WM_PAINT and offline previews.
pub(super) struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    pixels: *mut c_void,
    width: i32,
    height: i32,
    dpi: u32,
    fonts: Vec<(i32, bool, bool, HFONT)>,
}

impl Canvas {
    pub unsafe fn new(width: i32, height: i32, dpi: u32) -> Result<Self, String> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err("CreateCompatibleDC failed".into());
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return Err("CreateDIBSection failed".into());
        }
        let original = SelectObject(dc, bitmap);
        if original.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return Err("Cannot select panel bitmap".into());
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        Ok(Self {
            dc,
            bitmap,
            original,
            pixels,
            width,
            height,
            dpi,
            fonts: Vec::new(),
        })
    }

    fn rect(&self, (x, y, w, h): Rect) -> RECT {
        RECT {
            left: px(x, self.dpi),
            top: px(y, self.dpi),
            right: px(x + w, self.dpi),
            bottom: px(y + h, self.dpi),
        }
    }

    pub fn rect_fill(&self, r: Rect, fill: u32) {
        unsafe {
            SetDCBrushColor(self.dc, color(fill));
            FillRect(self.dc, &self.rect(r), GetStockObject(DC_BRUSH));
        }
    }

    pub fn round(&self, r: Rect, fill: u32, border: u32, radius: i32) {
        let r = self.rect(r);
        let d = px(radius * 2, self.dpi);
        unsafe {
            SetDCBrushColor(self.dc, color(fill));
            SetDCPenColor(self.dc, color(border));
            RoundRect(self.dc, r.left, r.top, r.right, r.bottom, d, d);
        }
    }

    pub fn text(&mut self, r: Rect, label: &str, size: i32, bold: bool, rgb: u32, align: u32) {
        if label.is_empty() {
            return;
        }
        let icon = label.starts_with(|ch: char| ('\u{e000}'..='\u{f8ff}').contains(&ch));
        let text = super::wide(label);
        let mut rect = self.rect(r);
        unsafe {
            let face = match self
                .fonts
                .iter()
                .find(|f| (f.0, f.1, f.2) == (size, bold, icon))
            {
                Some(f) => f.3,
                None => {
                    let face = font(px(size, self.dpi), bold, icon);
                    self.fonts.push((size, bold, icon, face));
                    face
                }
            };
            let original = SelectObject(self.dc, face);
            SetTextColor(self.dc, color(rgb));
            DrawTextW(
                self.dc,
                text.as_ptr(),
                -1,
                &mut rect,
                align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(self.dc, original);
        }
    }

    pub unsafe fn blit(&self, dest: HDC) {
        BitBlt(dest, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY);
    }

    pub fn snapshot(&self, path: &Path) -> Result<(), String> {
        let count = self.width * self.height * 4;
        let mut bmp = Vec::with_capacity((count + 54) as usize);
        bmp.extend(b"BM");
        for field in [
            54 + count,
            0,
            54,
            40,
            self.width,
            -self.height,
            1 + (32 << 16),
            0,
            count,
            0,
            0,
            0,
            0,
        ] {
            bmp.extend(field.to_le_bytes());
        }
        unsafe {
            GdiFlush();
            bmp.extend_from_slice(std::slice::from_raw_parts(
                self.pixels.cast::<u8>(),
                count as usize,
            ));
        }
        std::fs::write(path, bmp).map_err(|err| err.to_string())
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.original);
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            for f in &self.fonts {
                DeleteObject(f.3);
            }
        }
    }
}
