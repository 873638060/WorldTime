//! Physical pixels throughout. An absent notification area is represented by
//! i32::MIN, since zero is a real coordinate on a multi-monitor desktop.
use crate::{pairing, snap};
use std::panic::catch_unwind;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FrameInput {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub screen_top: i32,
    pub screen_bottom: i32,
    pub notify: i32,
    pub primary: i32,
    pub dpi: i32,
    pub width: i32,
    pub height: i32,
    pub shift: i32,
}

#[repr(C)]
#[derive(Debug, PartialEq)]
pub struct Frame {
    pub tray: i32,
    pub base: i32,
    pub x: i32,
    pub y: i32,
}

const HIDDEN: Frame = Frame {
    tray: 0,
    base: 0,
    x: 0,
    y: i32::MIN,
};

#[no_mangle]
pub extern "C" fn wt_frame(f: FrameInput) -> Frame {
    let (left, right) = (i64::from(f.left), i64::from(f.right));
    let (top, bottom) = (i64::from(f.top), i64::from(f.bottom));
    let (w, h) = (i64::from(f.width), i64::from(f.height));
    if w <= 0 || h <= 0 || f.dpi <= 0 || bottom - top < 20 || right - left < w {
        return HIDDEN;
    }
    let y = top + ((bottom - top - h) / 2).max(0);
    if y < i64::from(f.screen_top) || y + h > i64::from(f.screen_bottom) {
        return HIDDEN;
    }
    let tray = if f.notify == i32::MIN {
        let reserve = if f.primary != 0 { 260 } else { 100 };
        right - reserve * i64::from(f.dpi) / 96
    } else {
        i64::from(f.notify)
    };
    let base = tray - w - 8;
    let x = (base + i64::from(f.shift)).clamp(left, right - w);
    match (i32::try_from(tray), i32::try_from(base)) {
        (Ok(tray), Ok(base)) => Frame {
            tray,
            base,
            x: x as i32,
            y: y as i32,
        },
        _ => HIDDEN,
    }
}

#[repr(C)]
#[derive(Debug, PartialEq)]
pub struct Placement {
    x: i32,
    offset: i32,
    status: i32, // 1 placed, 0 no space, -1 malformed buffer or computation error
}

const ERROR: Placement = Placement {
    x: i32::MIN,
    offset: 0,
    status: -1,
};
const NO_SPACE: Placement = Placement {
    x: i32::MIN,
    offset: 0,
    status: 0,
};

unsafe fn input_pairs<'a>(pairs: *const [i32; 2], count: i32) -> Option<&'a [[i32; 2]]> {
    if count == 0 {
        return Some(&[]);
    }
    if count < 0
        || count as usize > isize::MAX as usize / 8
        || pairs.is_null()
        || !pairs.is_aligned()
    {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(pairs, count as usize) })
}

/// # Safety
/// Pairs must provide count aligned, readable [left, right] pairs for this
/// call only. A count of zero allows a null pointer. No HWND crosses this ABI.
#[no_mangle]
pub unsafe extern "C" fn wt_snap(
    left: i32,
    right: i32,
    desired: i32,
    width: i32,
    offset: i32,
    previous_width: i32,
    pairs: *const [i32; 2],
    count: i32,
) -> Placement {
    if previous_width < 0 {
        return ERROR;
    }
    let Some(blocks) = (unsafe { input_pairs(pairs, count) }) else {
        return ERROR;
    };
    let anchor = (previous_width != 0).then_some((offset, previous_width));
    match catch_unwind(|| snap::resolve(left, right, desired, width, anchor, blocks)) {
        Ok(Some((x, offset))) => Placement {
            x,
            offset,
            status: 1,
        },
        Ok(None) => NO_SPACE,
        Err(_) => ERROR,
    }
}

/// # Safety
/// The input buffer follows the same lifetime and alignment rules as wt_snap.
/// For paired placement the offset field carries the left-edge flag.
#[no_mangle]
pub unsafe extern "C" fn wt_pair_fit(
    left: i32,
    right: i32,
    width: i32,
    desired: i32,
    tracking: i32,
    preferred: i32,
    pairs: *const [i32; 2],
    count: i32,
) -> Placement {
    let Some(blocks) = (unsafe { input_pairs(pairs, count) }) else {
        return ERROR;
    };
    let edge = match preferred {
        -1 => None,
        0 => Some(false),
        1 => Some(true),
        _ => return ERROR,
    };
    match catch_unwind(|| pairing::fit(left, right, width, desired, tracking != 0, edge, blocks)) {
        Ok(Some((x, side))) => Placement {
            x,
            offset: i32::from(side),
            status: 1,
        },
        Ok(None) => NO_SPACE,
        Err(_) => ERROR,
    }
}

#[no_mangle]
pub extern "C" fn wt_pair_join(cx: i32, x: i32, width: i32, bx: i32, bw: i32) -> i32 {
    pairing::Dock::join(Some(cx), x, width, bx, bw)
        .map(|dock| i32::from(dock.clock_first))
        .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: FrameInput = FrameInput {
        left: -1920,
        top: -48,
        right: 0,
        bottom: 0,
        screen_top: -1080,
        screen_bottom: 0,
        notify: i32::MIN,
        primary: 0,
        dpi: 144,
        width: 140,
        height: 40,
        shift: 0,
    };

    #[test]
    fn frame_reserves_tray_and_centers_vertically() {
        assert_eq!(
            wt_frame(BASE),
            Frame {
                tray: -150,
                base: -298,
                x: -298,
                y: -44
            }
        );
        assert_eq!(wt_frame(FrameInput { primary: 1, ..BASE }).tray, -390);
        assert_eq!(wt_frame(FrameInput { notify: 0, ..BASE }).x, -148);
        assert_eq!(
            wt_frame(FrameInput {
                notify: -256,
                ..BASE
            })
            .x,
            -404
        );
    }

    #[test]
    fn drag_is_clamped_even_for_extreme_saved_shifts() {
        assert_eq!(
            wt_frame(FrameInput {
                shift: i32::MAX,
                ..BASE
            })
            .x,
            -140
        );
        assert_eq!(
            wt_frame(FrameInput {
                shift: i32::MIN,
                ..BASE
            })
            .x,
            -1920
        );
    }

    #[test]
    fn hide_invisible_and_too_small_taskbars() {
        assert_eq!(
            wt_frame(FrameInput {
                width: 1921,
                ..BASE
            }),
            HIDDEN
        );
        assert_eq!(wt_frame(FrameInput { height: 49, ..BASE }), HIDDEN);
        assert_eq!(wt_frame(FrameInput { top: -19, ..BASE }), HIDDEN);
        assert_eq!(
            wt_frame(FrameInput {
                screen_top: -43,
                ..BASE
            }),
            HIDDEN
        );
    }

    #[test]
    fn ffi_status_and_memory_layout() {
        assert_eq!(std::mem::size_of::<FrameInput>(), 48);
        assert_eq!(std::mem::size_of::<Frame>(), 16);
        assert_eq!(std::mem::size_of::<Placement>(), 12);
        let null = std::ptr::null();
        unsafe {
            assert_eq!(wt_snap(0, 960, 0, 80, 0, 0, null, 1), ERROR);
            assert_eq!(wt_snap(0, 960, 0, 80, 0, 0, null, -1), ERROR);
            assert_eq!(wt_snap(0, 50, 0, 80, 0, 0, null, 0), NO_SPACE);
            assert_eq!(wt_snap(-8, 960, 0, 80, 0, 0, null, 0).x, 0);
            assert_eq!(wt_snap(-8, 960, 0, 100, 80, 80, null, 0).offset, 60);
        }
    }
}
