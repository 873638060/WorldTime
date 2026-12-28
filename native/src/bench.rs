//! Exercise the normal window loop on a private desktop with a synthetic
//! Explorer bar. There is deliberately no real tray, peer or NTP request.
use crate::{app, fixture};
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, ProcessStatus::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

unsafe fn fake(name: PCWSTR, parent: HWND, x: i32, width: i32) -> Result<HWND, String> {
    let instance = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: instance,
        lpszClassName: name,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(format!("Register synthetic bar: {}", GetLastError()));
    }
    let style = if parent.is_null() { WS_POPUP } else { WS_CHILD };
    let hwnd = CreateWindowExW(
        WS_EX_NOACTIVATE,
        name,
        null(),
        style | WS_VISIBLE,
        x,
        0,
        width,
        64,
        parent,
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(format!("Create synthetic bar: {}", GetLastError()));
    }
    Ok(hwnd)
}

unsafe fn cpu() -> Result<u64, String> {
    let mut t = [FILETIME::default(); 4];
    if GetProcessTimes(
        GetCurrentProcess(),
        &mut t[0],
        &mut t[1],
        &mut t[2],
        &mut t[3],
    ) == 0
    {
        return Err("Could not read process time".into());
    }
    Ok(t[2..]
        .iter()
        .map(|x| ((x.dwHighDateTime as u64) << 32) | x.dwLowDateTime as u64)
        .sum())
}

unsafe fn ui_counts() -> (u32, u32) {
    (
        GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS),
        GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS),
    )
}

unsafe fn dispatch() {
    let mut m = MSG::default();
    while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

unsafe fn redraw_batch(hwnd: HWND) {
    for i in 0..500 {
        SendMessageW(hwnd, WM_TIMECHANGE, 0, 0);
        if i % 20 == 0 {
            dispatch();
        }
    }
    dispatch();
}

pub unsafe fn run(long: bool) -> Result<String, String> {
    let _desktop = fixture::private_desktop()?;
    if !FindWindowW(w!("Shell_TrayWnd"), null()).is_null() {
        return Err("Expected empty private desktop".into());
    }
    let bar = fake(w!("Shell_TrayWnd"), null_mut(), 0, 1200)?;
    let _notify = fake(w!("TrayNotifyWnd"), bar, 1000, 200)?;
    let start = Instant::now();
    let hwnd = app::window(true)?;
    app::attach_test(hwnd);
    while start.elapsed() < Duration::from_secs(5) && IsWindowVisible(hwnd) == 0 {
        dispatch();
        std::thread::sleep(Duration::from_millis(5));
    }
    let init = start.elapsed().as_millis();
    let mut r = RECT::default();
    if IsWindowVisible(hwnd) == 0
        || GetWindow(hwnd, GW_OWNER) != bar
        || GetWindowRect(hwnd, &mut r) == 0
        || r.right != 988
    {
        return Err(format!(
            "Unexpected host bounds {}..{} or taskbar ownership",
            r.left, r.right
        ));
    }
    app::test_actions(hwnd)?;
    dispatch();
    let before = ui_counts();
    redraw_batch(hwnd);
    let warm = ui_counts();
    redraw_batch(hwnd);
    let initial = ui_counts();
    if initial.0 > warm.0 + 8 || initial.1 > warm.1 + 8 {
        return Err(format!(
            "GDI/USER growth over second redraw batch: {warm:?}->{initial:?}"
        ));
    }
    let cpu0 = cpu()?;
    let idle = Instant::now();
    let mut samples = vec![initial];
    let duration = if long { 120 } else { 30 };
    while idle.elapsed() < Duration::from_secs(duration) {
        MsgWaitForMultipleObjects(0, null(), 0, 1000, QS_ALLINPUT);
        dispatch();
        if idle.elapsed().as_secs() >= samples.len() as u64 * 10 {
            samples.push(ui_counts());
        }
    }
    let elapsed = idle.elapsed().as_secs_f64();
    let cpu_ms = (cpu()? - cpu0) as f64 / 10000.0;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    if K32GetProcessMemoryInfo(
        GetCurrentProcess(),
        (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
        counters.cb,
    ) == 0
    {
        return Err("Could not read process memory".into());
    }
    let mut final_rect = RECT::default();
    GetWindowRect(hwnd, &mut final_rect);
    app::detach_test(hwnd);
    DestroyWindow(bar);
    if final_rect.right != r.right || final_rect.top != r.top {
        return Err("Position drift in isolated run".into());
    }
    Ok(format!("isolated bar, UIA and clock; no tray/NTP; init={init}ms; idle={elapsed:.3}s; cpu={cpu_ms:.3}ms; one core={:.4}%; working set={:.2}MiB; private={:.2}MiB; GDI/USER after 2x500 redraws={before:?}->{warm:?}->{initial:?}; idle 10s samples={samples:?}; no drift",
        cpu_ms / elapsed / 10.0, counters.WorkingSetSize as f64 / 1048576.0, counters.PrivateUsage as f64 / 1048576.0))
}
