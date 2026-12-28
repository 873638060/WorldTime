use crate::{model, ntp};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Sync {
    revision: i32,
    pending: Option<(i32, Receiver<Option<i64>>)>,
    next: Option<Instant>,
    offset: i64,
    pub last: Option<i64>,
}

impl Sync {
    pub fn now(&self) -> i64 {
        model::now_ticks() + self.offset
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn reset(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.offset = 0;
        self.last = None;
        self.next = None;
    }

    fn apply(&mut self, rev: i32, value: Option<i64>) {
        if let Some((ticks, seconds)) = ntp::apply(rev, self.revision, value) {
            self.offset = ticks;
            self.next = Some(Instant::now() + Duration::from_secs(seconds as u64));
            self.last = value.map(|_| model::now_ticks());
        }
    }

    pub fn tick(&mut self, force: bool) {
        if let Some((rev, rx)) = self.pending.as_ref() {
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => None,
                Ok(v) => v,
            };
            self.apply(*rev, result);
            self.pending = None;
        }
        if !force && self.next.is_some_and(|t| Instant::now() < t) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("WorldTime NTP".into())
            .spawn(move || {
                let _ = tx.send(ntp::query());
            })
            .is_ok()
        {
            self.pending = Some((self.revision, rx));
        } else {
            self.apply(self.revision, None);
        }
    }
}

#[test]
fn time_change_rejects_delayed_reply() {
    let mut sync = Sync::default();
    sync.apply(0, Some(-12345));
    assert!(sync.last.is_some());
    sync.reset();
    sync.apply(0, Some(50));
    assert_eq!(sync.offset, 0);
    assert!(sync.next.is_none());
    sync.apply(1, None);
    assert!(sync.next.unwrap().duration_since(Instant::now()) <= Duration::from_secs(300));
    assert!(sync.last.is_none());
}
