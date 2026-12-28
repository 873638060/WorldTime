//! End-to-end KY.Pair1 check. A private desktop is mandatory for both
//! processes. This module never switches the user's input desktop.
use crate::pair::Pair;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::StationsAndDesktops::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const PREFIX: &str = "WorldTimePairFixture_";
const MARKER: PCWSTR = w!("WorldTime.PrivatePairFixture");
const BATTERY: PCWSTR = w!("KY.Pair1.Battery");
const PEER: PCWSTR = w!("KY.Pair1.Peer");
const TARGET: PCWSTR = w!("KY.Pair1.X");
const BATTERY_TITLE: PCWSTR = w!("WorldTime private test battery");
const AREA: RECT = RECT {
    left: 0,
    top: 0,
    right: 1000,
    bottom: 48,
};
const POLL: Duration = Duration::from_millis(5);

// Test-only commands. The child responds with the actual registered Pair1
// messages. ACK confirms that the child moved its own window after Update.
const ACK: u32 = WM_APP + 50;
const MOVE: u32 = WM_APP + 51;
const DROP: u32 = WM_APP + 52;
const SWAP: u32 = WM_APP + 53;
const OFF: u32 = WM_APP + 54;
const ON: u32 = WM_APP + 55;
const STOP: u32 = WM_APP + 56;

fn error(label: &str) -> String {
    format!("{label}: {}", std::io::Error::last_os_error())
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

unsafe fn verify_desktop(expected: &str) -> Result<(), String> {
    let desktop = GetThreadDesktop(GetCurrentThreadId());
    let mut name = [0u16; 128];
    if desktop.is_null()
        || GetUserObjectInformationW(
            desktop,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            std::mem::size_of_val(&name) as u32,
            null_mut(),
        ) == 0
    {
        return Err(error("Get desktop name"));
    }
    let n = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    if !expected.starts_with(PREFIX) || !expected.encode_utf16().eq(name[..n].iter().copied()) {
        return Err("Refusing to run outside the private test desktop".into());
    }
    // Both short-lived test processes must read the same physical coordinates.
    if SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_null() {
        return Err(error("Set fixture DPI context"));
    }
    Ok(())
}

pub(crate) struct Desktop {
    previous: HDESK,
    private: HDESK,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            SetThreadDesktop(self.previous);
            CloseDesktop(self.private);
        }
    }
}

unsafe fn create_desktop(name: &str) -> Result<Desktop, String> {
    let previous = GetThreadDesktop(GetCurrentThreadId());
    if previous.is_null() {
        return Err(error("GetThreadDesktop"));
    }
    let name_w = wide(name);
    let access = DESKTOP_READOBJECTS
        | DESKTOP_WRITEOBJECTS
        | DESKTOP_CREATEWINDOW
        | DESKTOP_CREATEMENU
        | DESKTOP_ENUMERATE;
    let exists = OpenDesktopW(name_w.as_ptr(), 0, 0, access);
    if !exists.is_null() {
        CloseDesktop(exists);
        return Err("Private desktop name already in use".into());
    }
    SetLastError(0);
    let private = CreateDesktopW(name_w.as_ptr(), null(), null(), 0, access, null());
    if private.is_null() {
        return Err(error("CreateDesktopW"));
    }
    let desktop = Desktop { previous, private };
    if GetLastError() == ERROR_ALREADY_EXISTS || SetThreadDesktop(private) == 0 {
        return Err(error("Attach private desktop"));
    }
    verify_desktop(name)?;
    Ok(desktop)
}

pub(crate) unsafe fn private_desktop() -> Result<Desktop, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    create_desktop(&format!("{PREFIX}{}_{nonce}", std::process::id()))
}

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            RemovePropW(self.0, BATTERY);
            RemovePropW(self.0, MARKER);
            DestroyWindow(self.0);
        }
    }
}

unsafe fn owned(hwnd: HWND, pid: u32) -> bool {
    let mut actual = 0;
    !hwnd.is_null()
        && GetWindowThreadProcessId(hwnd, &mut actual) != 0
        && actual == pid
        && GetPropW(hwnd, MARKER) == hwnd
}

unsafe fn window(title: PCWSTR, x: i32, width: i32) -> Result<Window, String> {
    let hwnd = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        w!("STATIC"),
        title,
        WS_POPUP,
        x,
        4,
        width,
        40,
        null_mut(),
        null_mut(),
        null_mut(),
        null(),
    );
    if hwnd.is_null() {
        return Err(error("Create fixture HWND"));
    }
    let window = Window(hwnd);
    if SetPropW(hwnd, MARKER, hwnd) == 0 {
        return Err(error("Set fixture marker"));
    }
    move_own(hwnd, x)?;
    if IsWindowVisible(hwnd) == 0 {
        return Err("Fixture HWND not visible within private desktop".into());
    }
    Ok(window)
}

unsafe fn move_own(hwnd: HWND, x: i32) -> Result<(), String> {
    if !owned(hwnd, std::process::id())
        || SetWindowPos(
            hwnd,
            null_mut(),
            x,
            4,
            0,
            0,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
        ) == 0
    {
        return Err(error("Move local fixture HWND"));
    }
    Ok(())
}

unsafe fn left(hwnd: HWND) -> Result<i32, String> {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect) == 0 {
        return Err(error("Read fixture rectangle"));
    }
    Ok(rect.left)
}

unsafe fn post(hwnd: HWND, pid: u32, msg: u32, w: WPARAM, l: LPARAM) -> Result<(), String> {
    if msg == 0 || !owned(hwnd, pid) || PostMessageW(hwnd, msg, w, l) == 0 {
        return Err(error("Post fixture message"));
    }
    Ok(())
}

unsafe fn drag_id(command: u32) -> u32 {
    match command {
        MOVE => RegisterWindowMessageW(w!("KY.Pair1.Move")),
        DROP => RegisterWindowMessageW(w!("KY.Pair1.Drop")),
        SWAP => RegisterWindowMessageW(w!("KY.Pair1.Swap")),
        _ => 0,
    }
}

struct Process(HANDLE);
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Only CreateProcessW with a matching private desktop can enter this branch.
pub unsafe fn peer(args: &[String]) -> Result<(), String> {
    if args.len() != 4 || args[1] != "--battery-fixture" {
        return Err("Invalid fixture arguments".into());
    }
    let pid = args[3].parse::<u32>().map_err(|_| "Invalid fixture PID")?;
    let name = &args[2];
    let nonce = name
        .strip_prefix(&format!("{PREFIX}{pid}_"))
        .ok_or("Invalid desktop prefix")?;
    if pid == 0
        || pid == std::process::id()
        || !(16..=24).contains(&nonce.len())
        || !nonce.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("Invalid fixture identity".into());
    }
    verify_desktop(name)?;
    let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
    if parent.is_null() {
        return Err(error("Open fixture parent"));
    }
    let parent = Process(parent);
    let fake = window(BATTERY_TITLE, 784, 120)?;
    let update = RegisterWindowMessageW(w!("KY.Pair1.Update"));
    if update == 0 || SetPropW(fake.0, BATTERY, fake.0) == 0 {
        return Err(error("Publish fake battery"));
    }
    let limit = Instant::now() + Duration::from_secs(25);
    while Instant::now() < limit && WaitForSingleObject(parent.0, 0) == WAIT_TIMEOUT {
        let mut m = MSG::default();
        if PeekMessageW(&mut m, fake.0, 0, 0, PM_REMOVE) == 0 {
            std::thread::sleep(POLL);
            continue;
        }
        if m.message == update {
            let clock = m.wParam as HWND;
            if !owned(clock, pid) || GetPropW(clock, PEER) != fake.0 {
                return Err("Update from an unpaired window".into());
            }
            let x = GetPropW(clock, TARGET) as isize as i32;
            if !(0..=880).contains(&x) {
                return Err("Peer outside fixture bounds".into());
            }
            move_own(fake.0, x)?;
            post(clock, pid, ACK, fake.0 as WPARAM, left(fake.0)? as LPARAM)?;
        } else if (MOVE..=STOP).contains(&m.message) && m.wParam == pid as WPARAM {
            match m.message {
                STOP => return Ok(()),
                OFF => {
                    RemovePropW(fake.0, BATTERY);
                }
                ON => {
                    if SetPropW(fake.0, BATTERY, fake.0) == 0 {
                        return Err(error("Enable fixture snap"));
                    }
                }
                command => {
                    let clock = FindWindowW(w!("STATIC"), w!("WorldTime"));
                    if !owned(clock, pid) || GetPropW(clock, PEER) != fake.0 {
                        return Err("Fixture clock did not opt in".into());
                    }
                    post(clock, pid, drag_id(command), fake.0 as WPARAM, m.lParam)?;
                }
            }
        } else {
            DispatchMessageW(&m);
        }
    }
    Err("Parent exited or fixture lifetime expired".into())
}

struct Child {
    process: Process,
    pid: u32,
    hwnd: HWND,
}

impl Drop for Child {
    fn drop(&mut self) {
        unsafe {
            let handle = self.process.0;
            if WaitForSingleObject(handle, 0) == WAIT_TIMEOUT {
                let _ = self.command(STOP, 0);
                if WaitForSingleObject(handle, 750) == WAIT_TIMEOUT {
                    // Only the handle returned by this fixture's CreateProcessW.
                    TerminateProcess(handle, 2);
                    WaitForSingleObject(handle, 1000);
                }
            }
        }
    }
}

impl Child {
    unsafe fn start(name: &str) -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut app: Vec<u16> = exe.as_os_str().encode_wide().collect();
        let mut cmd = vec![b'"' as u16];
        cmd.extend_from_slice(&app);
        cmd.extend(wide(&format!(
            "\" --battery-fixture {name} {}",
            std::process::id()
        )));
        app.push(0);
        let mut desktop = wide(name);
        let start = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            lpDesktop: desktop.as_mut_ptr(),
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        if CreateProcessW(
            app.as_ptr(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW,
            null(),
            null(),
            &start,
            &mut info,
        ) == 0
        {
            return Err(error("Launch fixture process"));
        }
        CloseHandle(info.hThread);
        let mut child = Self {
            process: Process(info.hProcess),
            pid: info.dwProcessId,
            hwnd: null_mut(),
        };
        let mut found = null_mut();
        child.wait("startup", || {
            found = FindWindowW(w!("STATIC"), BATTERY_TITLE);
            owned(found, child.pid) && GetPropW(found, BATTERY) == found
        })?;
        child.hwnd = found;
        Ok(child)
    }

    unsafe fn wait(&self, step: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until {
            if WaitForSingleObject(self.process.0, 0) != WAIT_TIMEOUT {
                return Err(format!("Battery fixture exited during {step}"));
            }
            if done() {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
        Err(format!("Timed out waiting for fixture {step}"))
    }

    unsafe fn command(&self, msg: u32, x: i32) -> Result<(), String> {
        post(
            self.hwnd,
            self.pid,
            msg,
            std::process::id() as WPARAM,
            x as LPARAM,
        )
    }

    unsafe fn receive(&self, clock: HWND, id: u32) -> Result<MSG, String> {
        let mut m = MSG::default();
        self.wait("message", || {
            PeekMessageW(&mut m, clock, id, id, PM_REMOVE) != 0
        })?;
        if m.message != id || m.wParam != self.hwnd as WPARAM {
            return Err("Incorrect fixture reply".into());
        }
        Ok(m)
    }

    unsafe fn stop(self) -> Result<(), String> {
        self.command(STOP, 0)?;
        let mut code = 0;
        if WaitForSingleObject(self.process.0, 2000) != WAIT_OBJECT_0
            || GetExitCodeProcess(self.process.0, &mut code) == 0
            || code != 0
        {
            return Err("Battery fixture did not exit cleanly".into());
        }
        Ok(())
    }
}

struct Clock {
    window: Window,
    state: Pair,
    screen: String,
}
impl Drop for Clock {
    fn drop(&mut self) {
        unsafe {
            self.state.leave(self.window.0);
        }
    }
}

impl Clock {
    unsafe fn new(name: &str, x: i32) -> Result<Self, String> {
        Ok(Self {
            window: window(w!("WorldTime"), x, 80)?,
            state: Pair::default(),
            screen: name.into(),
        })
    }

    unsafe fn separate(&mut self, enabled: bool) -> Result<(), String> {
        let h = self.window.0;
        if self
            .state
            .position(
                h,
                &self.screen,
                AREA,
                80,
                912,
                enabled,
                false,
                false,
                false,
                &[],
            )
            .is_some()
            || self.state.joined()
            || !GetPropW(h, PEER).is_null()
            || !GetPropW(h, TARGET).is_null()
        {
            return Err("Expected independent clock and cleared properties".into());
        }
        Ok(())
    }

    unsafe fn check(
        &mut self,
        child: &Child,
        input: u32,
        x: i32,
        expected: (i32, i32),
    ) -> Result<(), String> {
        let h = self.window.0;
        if input >= MOVE {
            child.command(input, x)?;
            let m = child.receive(h, drag_id(input))?;
            if !self.state.message(m.message, m.wParam, m.lParam) {
                return Err("Rejected peer motion".into());
            }
        }
        let cx = self
            .state
            .position(
                h,
                &self.screen,
                AREA,
                80,
                x,
                true,
                input == WM_MOUSEMOVE,
                input == WM_LBUTTONUP,
                false,
                &[],
            )
            .ok_or("Expected a group position")?;
        move_own(h, cx)?;
        let ack = child.receive(h, ACK)?;
        let actual = (left(h)?, left(child.hwnd)?);
        if actual != expected
            || ack.lParam != actual.1 as LPARAM
            || self.state.battery() != child.hwnd
            || GetPropW(h, PEER) != child.hwnd
            || GetPropW(h, TARGET) as isize as i32 != actual.1
        {
            return Err(format!(
                "Input {input} at {x}: expected {expected:?}, got {actual:?}"
            ));
        }
        Ok(())
    }
}

unsafe fn exercise(name: &str) -> Result<(), String> {
    let mut clock = Clock::new(name, 912)?;
    clock.separate(true)?;
    let child = Child::start(name)?;
    clock.check(&child, 0, 912, (912, 784))?;
    clock.check(&child, WM_MOUSEMOVE, 400, (400, 272))?;
    clock.check(&child, WM_LBUTTONUP, 400, (136, 8))?;
    clock.check(&child, MOVE, 600, (728, 600))?;
    clock.check(&child, SWAP, 600, (784, 872))?;
    drop(clock);
    child.stop()?;

    // Restart both in reverse order, far outside the 24 px join threshold.
    let child = Child::start(name)?;
    let mut clock = Clock::new(name, 100)?;
    clock.check(&child, 0, 100, (784, 872))?;
    clock.check(&child, MOVE, 250, (162, 250))?;
    clock.check(&child, DROP, 250, (8, 96))?;
    child.command(OFF, 0)?;
    child.wait("battery snap off", || {
        GetPropW(child.hwnd, BATTERY).is_null()
    })?;
    clock.separate(true)?;
    child.command(ON, 0)?;
    child.wait("battery snap on", || {
        GetPropW(child.hwnd, BATTERY) == child.hwnd
    })?;
    clock.check(&child, 0, 912, (8, 96))?;
    clock.separate(false)?;
    clock.check(&child, 0, 912, (8, 96))?;
    child.stop()?;
    clock.separate(true)
}

pub unsafe fn run() -> Result<(), String> {
    let path = crate::profile().join("settings.txt.pair");
    if path.exists() && !std::fs::read_to_string(&path).is_ok_and(|s| s.starts_with(PREFIX)) {
        return Err("Fixture profile contains non-test pair settings".into());
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let name = format!("{PREFIX}{}_{nonce}", std::process::id());
    let _desktop = create_desktop(&name)?;
    exercise(&name)
}
