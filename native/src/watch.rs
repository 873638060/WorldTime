//! Taskbar buttons only. All COM objects stay on a single MTA worker. No
//! event subscriptions, Explorer hooks or synchronous calls from the UI.
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND as UiaWindow;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    AutomationElementMode_None, CUIAutomation8, IUIAutomation2, TreeScope_Descendants,
    TreeScope_Element, UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId,
    UIA_ControlTypePropertyId, UIA_IsOffscreenPropertyId, UIA_ProcessIdPropertyId,
};
use windows_sys::Win32::Foundation::{HWND, RECT};

const REFRESH: Duration = Duration::from_secs(3);
const INITIAL_WAIT: Duration = Duration::from_millis(1800);
const BUSY_RETRY: Duration = Duration::from_millis(250);
type Reading = Result<Vec<[i32; 2]>, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    bar: usize,
    bounds: [i32; 4],
}

impl Target {
    fn new(bar: HWND, area: RECT) -> Self {
        Self {
            bar: bar as usize,
            bounds: [area.left, area.top, area.right, area.bottom],
        }
    }

    fn intersects(self, [l, t, r, b]: [i32; 4]) -> bool {
        let [left, top, right, bottom] = self.bounds;
        l < r && t < b && l < right && r > left && t < bottom && b > top
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

unsafe fn collect(target: Target) -> windows::core::Result<Vec<[i32; 2]>> {
    let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
    uia.SetConnectionTimeout(900)?;
    uia.SetTransactionTimeout(1200)?;
    let root = uia.ElementFromHandle(UiaWindow(target.bar as HWND))?;
    let cache = uia.CreateCacheRequest()?;
    cache.SetTreeScope(TreeScope_Element)?;
    cache.SetAutomationElementMode(AutomationElementMode_None)?;
    for property in [
        UIA_ControlTypePropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_ProcessIdPropertyId,
    ] {
        cache.AddProperty(property)?;
    }
    // One bulk cache request, then local reads. A transiently unavailable
    // property invalidates the snapshot rather than silently dropping a button.
    let condition = uia.CreateTrueCondition()?;
    let elements = root.FindAllBuildCache(TreeScope_Descendants, &condition, &cache)?;
    let mut result = Vec::new();
    for i in 0..elements.Length()? {
        let item = elements.GetElement(i)?;
        if item.CachedControlType()? != UIA_ButtonControlTypeId
            || item.CachedIsOffscreen()?.as_bool()
            || item.CachedProcessId()? as u32 == std::process::id()
        {
            continue;
        }
        let r = item.CachedBoundingRectangle()?;
        if target.intersects([r.left, r.top, r.right, r.bottom]) {
            result.push([r.left, r.right]);
        }
    }
    result.sort_unstable();
    result.dedup();
    Ok(result)
}

struct Job {
    target: Target,
    reply: SyncSender<Reading>,
}

fn work(jobs: Receiver<Job>) {
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    let _apartment = init.map(|_| Apartment).map_err(|e| e.to_string());
    while let Ok(job) = jobs.recv_timeout(Duration::from_secs(30)) {
        let result = match &_apartment {
            Ok(_) => unsafe { collect(job.target) }.map_err(|e| e.to_string()),
            Err(e) => Err(e.clone()),
        };
        let _ = job.reply.try_send(result);
    }
}

// One active and at most one queued request, even if Explorer stops responding.
// The handle is stored as a number, not an owned resource or a COM interface.
fn submit(target: Target) -> Result<Receiver<Reading>, String> {
    let [l, t, r, b] = target.bounds;
    if target.bar == 0 || l >= r || t >= b {
        return Err("Invalid taskbar or area".into());
    }
    static WORKER: Mutex<Option<SyncSender<Job>>> = Mutex::new(None);
    let mut worker = WORKER.try_lock().map_err(|_| "Taskbar reader busy")?;
    let (reply, pending) = sync_channel(1);
    let mut job = Job { target, reply };
    if let Some(sender) = worker.as_ref() {
        match sender.try_send(job) {
            Ok(()) => return Ok(pending),
            Err(TrySendError::Full(_)) => return Err("Taskbar request queue full".into()),
            Err(TrySendError::Disconnected(old)) => job = old,
        }
    }
    let (sender, jobs) = sync_channel(1);
    sender
        .try_send(job)
        .map_err(|_| "Cannot queue taskbar request")?;
    std::thread::Builder::new()
        .name("WorldTime UIA".into())
        .spawn(move || work(jobs))
        .map_err(|e| e.to_string())?;
    *worker = Some(sender);
    Ok(pending)
}

#[derive(Default)]
pub struct Watcher {
    target: Option<Target>,
    waiting: Option<Instant>,
    retry: Option<Instant>,
    pending: Option<Receiver<Reading>>,
    buttons: Vec<[i32; 2]>,
}

impl Watcher {
    pub fn ready(&self) -> bool {
        self.target.is_some()
            && self
                .waiting
                .is_none_or(|since| since.elapsed() >= INITIAL_WAIT)
    }

    fn select(&mut self, target: Target, now: Instant) {
        if self.target != Some(target) {
            self.target = Some(target);
            // Each job owns a one-shot channel. Dropping the receiver rejects
            // stale replies even after a fast A -> B -> A monitor change.
            self.pending = None;
            self.buttons.clear();
            self.waiting.get_or_insert(now);
            self.retry = None;
        }
    }

    fn poll(&mut self, now: Instant) {
        let Some(pending) = &self.pending else { return };
        match pending.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(buttons)) => {
                self.buttons = buttons;
                self.waiting = None;
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                // Preserve the last successful read. On first load, retry
                // briefly before falling back to a tray-only calculation.
                if !self.ready() {
                    self.retry = Some(now + BUSY_RETRY);
                }
            }
        }
        self.pending = None;
    }

    pub fn snapshot(&mut self, bar: HWND, area: RECT) -> &[[i32; 2]] {
        let target = Target::new(bar, area);
        let now = Instant::now();
        self.select(target, now);
        self.poll(now);
        if self.pending.is_none() && self.retry.is_none_or(|t| now >= t) {
            self.pending = submit(target).ok();
            self.retry = Some(
                now + if self.pending.is_some() {
                    REFRESH
                } else {
                    BUSY_RETRY
                },
            );
        }
        &self.buttons
    }
}

/// Synchronous diagnostic for a caller outside the window message loop.
pub fn probe(bar: HWND, area: RECT) -> Result<Vec<[i32; 2]>, String> {
    submit(Target::new(bar, area))?
        .recv_timeout(Duration::from_secs(4))
        .map_err(|e| format!("Taskbar UIA: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Target = Target {
        bar: 1,
        bounds: [-1920, 1032, 0, 1080],
    };

    #[test]
    fn only_intersecting_nonempty_controls_are_retained() {
        assert!(LEFT.intersects([-1, 1040, 36, 1050]));
        assert!(!LEFT.intersects([0, 1040, 36, 1050]));
        assert!(!LEFT.intersects([-20, 1000, -10, 1032]));
        assert!(!LEFT.intersects([-10, 1050, -10, 1060]));
    }

    #[test]
    fn handle_and_bounds_changes_discard_inflight_results() {
        let mut w = Watcher::default();
        let now = Instant::now();
        w.select(LEFT, now);
        for changed in [
            Target { bar: 2, ..LEFT },
            Target {
                bounds: [-1920, 1032, -20, 1080],
                ..LEFT
            },
        ] {
            let (tx, rx) = sync_channel(1);
            w.pending = Some(rx);
            w.buttons.push([-100, -90]);
            w.select(changed, now);
            w.select(LEFT, now);
            assert!(tx.try_send(Ok(vec![[-80, -60]])).is_err());
            assert!(w.buttons.is_empty());
        }
    }

    #[test]
    fn timeout_fallback_and_failed_refresh_preserve_last_good_read() {
        let mut w = Watcher::default();
        let now = Instant::now();
        assert!(!w.ready());
        w.select(LEFT, now - INITIAL_WAIT);
        assert!(w.ready());
        for reading in [Ok(vec![[-120, -80]]), Err("Explorer restarted".into())] {
            let (tx, rx) = sync_channel(1);
            w.pending = Some(rx);
            tx.try_send(reading).unwrap();
            w.poll(now);
            assert_eq!(w.buttons, [[-120, -80]]);
            assert!(w.ready());
        }
        w.select(Target { bar: 2, ..LEFT }, now);
        assert!(!w.ready());
        assert!(w.buttons.is_empty());
    }
}
