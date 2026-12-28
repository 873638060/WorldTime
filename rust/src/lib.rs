//! Versioned, synchronous C ABI. No allocation or handle crosses the boundary.
//! Timestamps and corrections are in 100 ns ticks. Offsets are whole minutes.

mod clock;
mod ntp;
pub mod pairing;
mod placement;
mod snap;

use std::panic::catch_unwind;

const UNAVAILABLE: i64 = i64::MIN;

#[no_mangle]
pub extern "C" fn wt_abi() -> i32 {
    3
}

#[repr(C)]
pub struct Projection {
    wall: i64,
    days: i32,
    daytime: i32,
}

#[no_mangle]
pub extern "C" fn wt_project(utc: i64, offset: i32, local: i32) -> Projection {
    let (wall, days, sun) = clock::project(utc, offset, local).unwrap_or((-1, 0, false));
    Projection {
        wall,
        days,
        daytime: i32::from(sun),
    }
}

#[no_mangle]
pub extern "C" fn wt_resolve(wall: i64, count: i32, a: i32, b: i32, second: i32) -> i64 {
    let candidates = [a, b];
    match candidates.get(..count as usize) {
        Some(offsets) => clock::resolve(wall, offsets, second != 0).unwrap_or(-1),
        None => -1,
    }
}

/// # Safety
/// For a positive count the caller pins 2 * count i32s (group, pinned),
/// readable and aligned for the duration of this call only.
#[no_mangle]
pub unsafe extern "C" fn wt_validate(rows: *const i32, count: i32) -> i32 {
    if count == 0 {
        return clock::validate_cities(&[]);
    }
    if rows.is_null() || count < 0 || count as usize > isize::MAX as usize / 8 {
        return -1;
    }
    catch_unwind(|| {
        let values = unsafe { std::slice::from_raw_parts(rows, count as usize * 2) };
        let cities: Vec<_> = values.chunks_exact(2).map(|v| (v[0], v[1] != 0)).collect();
        clock::validate_cities(&cities)
    })
    .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn wt_query_ntp() -> i64 {
    catch_unwind(ntp::query)
        .ok()
        .flatten()
        .unwrap_or(UNAVAILABLE)
}

#[repr(C)]
pub struct SyncResult {
    ticks: i64,
    retry_seconds: i32, // 0 = stale reply, leave the current state untouched
    synced: i32,
}

#[no_mangle]
pub extern "C" fn wt_apply_ntp(request: i32, current: i32, correction: i64) -> SyncResult {
    let value = (correction != UNAVAILABLE).then_some(correction);
    let (ticks, retry_seconds) = ntp::apply(request, current, value).unwrap_or((0, 0));
    SyncResult {
        ticks,
        retry_seconds,
        synced: i32::from(retry_seconds != 0 && value.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_values_and_layout() {
        assert_eq!(std::mem::size_of::<Projection>(), 16);
        assert_eq!(std::mem::size_of::<SyncResult>(), 16);
        assert_eq!(wt_resolve(0, -1, 0, 0, 0), -1);
        assert_eq!(wt_project(0, -1, 0).wall, -1);
        assert_eq!(unsafe { wt_validate(std::ptr::null(), 1) }, -1);
        assert_eq!(wt_apply_ntp(1, 1, UNAVAILABLE).retry_seconds, 300);
        assert_eq!(wt_apply_ntp(1, 2, 42).retry_seconds, 0);
        assert_eq!(wt_apply_ntp(1, 1, 0).synced, 1);
    }
}
