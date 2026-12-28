//! The clock owns the layout. The battery reads two properties on the clock
//! after an asynchronous Update. No cross-process SetWindowPos or SendMessage.
use crate::pairing::{Dock, Motion};
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const BATTERY: PCWSTR = w!("KY.Pair1.Battery");
const PEER: PCWSTR = w!("KY.Pair1.Peer");
const TARGET: PCWSTR = w!("KY.Pair1.X");

struct Messages {
    moving: u32,
    drop: u32,
    swap: u32,
    update: u32,
}

fn messages() -> &'static Messages {
    static IDS: OnceLock<Messages> = OnceLock::new();
    IDS.get_or_init(|| unsafe {
        Messages {
            moving: RegisterWindowMessageW(w!("KY.Pair1.Move")),
            drop: RegisterWindowMessageW(w!("KY.Pair1.Drop")),
            swap: RegisterWindowMessageW(w!("KY.Pair1.Swap")),
            update: RegisterWindowMessageW(w!("KY.Pair1.Update")),
        }
    })
}

fn intersects(a: RECT, b: RECT) -> bool {
    a.left < a.right
        && a.top < a.bottom
        && a.left < b.right
        && a.right > b.left
        && a.top < b.bottom
        && a.bottom > b.top
}

unsafe fn visible_rect(hwnd: HWND, area: RECT) -> Option<RECT> {
    let mut r = RECT::default();
    if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || GetWindowRect(hwnd, &mut r) == 0 {
        return None;
    }
    intersects(r, area).then_some(r)
}

struct Search {
    area: RECT,
    found: Option<(HWND, RECT)>,
}

unsafe extern "system" fn find_peer(hwnd: HWND, context: LPARAM) -> i32 {
    let search = &mut *(context as *mut Search);
    if !GetPropW(hwnd, BATTERY).is_null() {
        if let Some(r) = visible_rect(hwnd, search.area) {
            search.found = Some((hwnd, r));
            return 0;
        }
    }
    1
}

struct Remote {
    x: i32,
    release: bool,
    swap: bool,
    received: Instant,
}

#[derive(Default)]
pub struct Pair {
    extra: Vec<[i32; 2]>,
    observed: Option<(Instant, [i32; 4])>,
    peer: HWND,
    dock: Option<Dock>,
    screen: String,
    remote: Option<Remote>,
    // When set, never enumerate actual desktop windows or use live settings.
    simulated: Option<(HWND, RECT)>,
}

impl Pair {
    pub fn joined(&self) -> bool {
        self.dock.is_some()
    }

    pub fn battery(&self) -> HWND {
        self.peer
    }

    fn settings(&self) -> PathBuf {
        let mut root = crate::profile();
        if self.simulated.is_some() {
            root.push(format!("pair-check-{}", std::process::id()));
        }
        root.join("settings.txt.pair")
    }

    fn save(&self, dock: Dock) -> std::io::Result<()> {
        let path = self.settings();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("pair.tmp");
        fs::write(&tmp, dock.encode(&self.screen))?;
        fs::rename(tmp, path)
    }

    unsafe fn find(&self, area: RECT) -> Option<(HWND, RECT)> {
        if let Some((hwnd, r)) = self.simulated {
            return (!GetPropW(hwnd, BATTERY).is_null() && intersects(r, area))
                .then_some((hwnd, r));
        }
        if !self.peer.is_null() && !GetPropW(self.peer, BATTERY).is_null() {
            if let Some(r) = visible_rect(self.peer, area) {
                return Some((self.peer, r));
            }
        }
        let mut search = Search { area, found: None };
        EnumWindows(Some(find_peer), &mut search as *mut Search as LPARAM);
        search.found
    }

    pub unsafe fn leave(&mut self, hwnd: HWND) {
        if self.joined() {
            RemovePropW(hwnd, PEER);
            RemovePropW(hwnd, TARGET);
        }
        self.dock = None;
        self.observed = None;
        self.peer = null_mut();
        self.screen.clear();
        self.remote = None;
    }

    /// Accept only the opted-in peer associated with the current group.
    pub unsafe fn message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        if msg < 0xc000 || !self.joined() || wparam != self.peer as WPARAM {
            return false;
        }
        let ids = messages();
        if (msg != ids.moving && msg != ids.drop && msg != ids.swap)
            || GetPropW(self.peer, BATTERY).is_null()
        {
            return false;
        }
        self.remote = Some(Remote {
            x: lparam as i32,
            release: msg != ids.moving,
            swap: msg == ids.swap,
            received: Instant::now(),
        });
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn position(
        &mut self,
        hwnd: HWND,
        screen: &str,
        area: RECT,
        width: i32,
        proposed: i32,
        enabled: bool,
        dragging: bool,
        dropping: bool,
        swap: bool,
        obstacles: &[[i32; 2]],
    ) -> Option<i32> {
        if !enabled || area.left >= area.right || area.top >= area.bottom {
            self.leave(hwnd);
            return None;
        }
        if dragging && !self.joined() {
            return None;
        }
        let Some((peer, rect)) = self.find(area) else {
            self.leave(hwnd);
            return None;
        };
        if self.joined() && (self.peer != peer || self.screen != screen) {
            self.leave(hwnd);
        }
        let Some(bw) = rect.right.checked_sub(rect.left) else {
            self.leave(hwnd);
            return None;
        };
        let mut remember = false;
        let dock = match self.dock {
            Some(dock) => dock,
            None => {
                if dragging {
                    return None;
                }
                let saved = fs::read_to_string(self.settings())
                    .ok()
                    .and_then(|data| Dock::decode(&data, screen));
                remember = saved.is_none();
                saved.or_else(|| {
                    let visible = if self.simulated.is_some() {
                        None
                    } else {
                        visible_rect(hwnd, area).map(|r| r.left)
                    };
                    Dock::join(visible, proposed, width, rect.left, bw)
                })?
            }
        };

        if dragging
            || dropping
            || swap
            || self
                .remote
                .as_ref()
                .is_some_and(|m| m.received.elapsed() > Duration::from_secs(1))
        {
            self.remote = None;
        }
        let (motion, tracking, release, switch) = if dragging || dropping {
            (Motion::Clock(proposed), dragging, dropping, swap)
        } else if let Some(m) = self.remote.as_ref() {
            (Motion::Battery(m.x), !m.release, m.release, m.swap)
        } else {
            (Motion::Idle, false, swap, swap)
        };
        // Do not treat the other member of the group as a competing widget.
        let bounds = [area.left, area.top, area.right, area.bottom];
        if self.simulated.is_none()
            && self.observed.is_none_or(|(at, last)| {
                last != bounds || (!tracking && at.elapsed() >= Duration::from_secs(3))
            })
        {
            self.extra = crate::taskbar::widgets_except(area, peer);
            self.observed = Some((Instant::now(), bounds));
        }
        let mut all = self.extra.clone();
        all.extend_from_slice(obstacles);
        let Some(placed) = dock.layout(
            [area.left, area.right],
            [width, bw],
            motion,
            tracking,
            switch,
            &all,
        ) else {
            self.leave(hwnd);
            return None;
        };
        self.peer = peer;
        self.dock = Some(dock);
        let ids = messages();
        // Publish the target before enabling the peer. Zero is a real screen
        // coordinate: the peer checks PEER separately before reading TARGET.
        let target_ok = if placed.battery == 0 {
            RemovePropW(hwnd, TARGET);
            true
        } else {
            SetPropW(hwnd, TARGET, placed.battery as isize as HWND) != 0
        };
        if !target_ok
            || ids.update == 0
            || SetPropW(hwnd, PEER, peer) == 0
            || PostMessageW(peer, ids.update, hwnd as WPARAM, 0) == 0
        {
            self.leave(hwnd);
            return None;
        }
        if self.screen != screen {
            self.screen = screen.to_owned();
        }
        if remember || release {
            self.dock = Some(placed.dock);
            let _ = self.save(placed.dock);
        }
        if release {
            self.remote = None;
        }
        Some(placed.clock)
    }
}

/// Exercise real window properties and posted messages on two local test
/// handles. The fake battery is message-only and never shown or repositioned.
pub unsafe fn self_test(hwnd: HWND) -> Result<(), String> {
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid != std::process::id() || !GetPropW(hwnd, PEER).is_null() {
        return Err("Expected an unpaired local test window".into());
    }
    let fake = CreateWindowExW(
        0,
        w!("STATIC"),
        null(),
        0,
        0,
        0,
        1,
        1,
        HWND_MESSAGE,
        null_mut(),
        null_mut(),
        null(),
    );
    if fake.is_null() {
        return Err("Could not create message-only battery".into());
    }
    let area = RECT {
        left: -1000,
        top: 0,
        right: 0,
        bottom: 48,
    };
    let b = RECT {
        left: -216,
        top: 0,
        right: -96,
        bottom: 48,
    };
    let mut pair = Pair {
        simulated: Some((fake, b)),
        ..Pair::default()
    };
    let path = pair.settings();
    let screen = "WorldTime simulation";
    let ids = messages();
    let result = (|| {
        let place = |pair: &mut Pair, proposed: i32| {
            pair.position(
                hwnd,
                screen,
                area,
                80,
                proposed,
                true,
                false,
                false,
                false,
                &[],
            )
        };
        let target = || GetPropW(hwnd, TARGET) as isize as i32;
        if SetPropW(fake, BATTERY, fake) == 0
            || place(&mut pair, -88) != Some(-88)
            || GetPropW(hwnd, PEER) != fake
            || target() != -216
        {
            return Err("Simulated pair activation".into());
        }
        let mut notification = MSG::default();
        if PeekMessageW(&mut notification, fake, ids.update, ids.update, PM_REMOVE) == 0
            || notification.wParam != hwnd as WPARAM
        {
            return Err("Missing Pair1.Update".into());
        }
        if pair.message(ids.moving, hwnd as WPARAM, -800)
            || !pair.message(ids.moving, fake as WPARAM, -800)
            || place(&mut pair, -88) != Some(-672)
            || target() != -800
            || !pair.message(ids.swap, fake as WPARAM, -800)
            || place(&mut pair, -88) != Some(-992)
            || target() != -904
        {
            return Err("Simulated peer drag and swap".into());
        }
        pair.leave(hwnd);
        if !GetPropW(hwnd, PEER).is_null()
            || !GetPropW(hwnd, TARGET).is_null()
            || place(&mut pair, -900) != Some(-992)
            || target() != -904
        {
            return Err("Cleanup and saved order recovery".into());
        }
        if !pair.message(ids.drop, fake as WPARAM, -140)
            || place(&mut pair, -88) != Some(-216)
            || target() != -128
        {
            return Err("Peer drop at tray".into());
        }
        RemovePropW(fake, BATTERY);
        if place(&mut pair, -88).is_some() || pair.joined() || !GetPropW(hwnd, PEER).is_null() {
            return Err("Peer opt-out".into());
        }
        Ok(())
    })();
    pair.leave(hwnd);
    RemovePropW(fake, BATTERY);
    DestroyWindow(fake);
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(path.with_extension("pair.tmp"));
    if let Some(dir) = path.parent() {
        let _ = fs::remove_dir(dir);
    }
    result
}
