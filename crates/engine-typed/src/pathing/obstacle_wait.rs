//! Switch (b237): which queued references the obstacle manager looks at again this time.
//!
//! `006c45e0` walks its whole queue each time and searches the 3D tree of every reference whose
//! obstacles it can't add yet. One that never qualifies stays queued and is searched again on every
//! call. Here a reference turned away is left alone for 1, 2, 4 and then 8 calls; a reference seen for
//! the first time is always looked at. Off unless the host asks ([`set`]), so the tests against the
//! original see its own behaviour.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// The longest a reference turned away is left alone, in calls.
const LONGEST: u8 = 8;
/// Calls between two lines of the log, and between two clean-ups of the references not seen again.
const REPORT: u32 = 1800;
const CLEAN: u32 = 256;

static ON: AtomicBool = AtomicBool::new(false);
static LOG: OnceLock<fn(&str)> = OnceLock::new();
static WAITS: Mutex<Option<Waits>> = Mutex::new(None);

/// Turns the waits on (`on`) and, with `log`, a line about them now and then (also with them off, to
/// compare).
pub fn set(on: bool, log: Option<fn(&str)>) {
    ON.store(on, Relaxed);
    if let Some(log) = log {
        let _ = LOG.set(log);
    }
}

#[derive(Clone, Copy)]
struct Wait {
    /// The call from which it is looked at again.
    due: u32,
    /// How many calls the next wait takes.
    next: u8,
}

#[derive(Default)]
struct Waits {
    call: u32,
    turned_away: HashMap<u32, Wait>,
    seen: u64,
    searched: u64,
    rejected: u64,
    micros: u64,
    longest_queue: u32,
}

impl Waits {
    fn begin(&mut self) {
        self.call = self.call.wrapping_add(1);
        if self.call % CLEAN == 0 {
            let call = self.call;
            self.turned_away
                .retain(|_, w| (call.wrapping_sub(w.due) as i32) < CLEAN as i32);
        }
    }

    /// Whether `reference` is looked at in this call.
    fn looks_at(&self, reference: u32) -> bool {
        self.turned_away
            .get(&reference)
            .is_none_or(|w| self.call.wrapping_sub(w.due) as i32 >= 0)
    }

    fn answer(&mut self, reference: u32, taken: bool) {
        if taken {
            self.turned_away.remove(&reference);
            return;
        }
        let call = self.call;
        let w = self
            .turned_away
            .entry(reference)
            .or_insert(Wait { due: call, next: 1 });
        // A wait of `n` leaves `n` calls out.
        w.due = call.wrapping_add(u32::from(w.next) + 1);
        w.next = (w.next * 2).min(LONGEST);
    }
}

/// One call of `006c45e0`. `None` when neither the waits nor the log are on.
pub(super) struct Call {
    start: std::time::Instant,
    queue: u32,
    on: bool,
}

fn with<R>(f: impl FnOnce(&mut Waits) -> R) -> R {
    let mut waits = WAITS.lock().unwrap_or_else(|e| e.into_inner());
    f(waits.get_or_insert_with(Waits::default))
}

impl Call {
    pub(super) fn begin() -> Option<Self> {
        let on = ON.load(Relaxed);
        if !on && LOG.get().is_none() {
            return None;
        }
        with(Waits::begin);
        Some(Call {
            start: std::time::Instant::now(),
            queue: 0,
            on,
        })
    }

    /// Whether the queued `reference`, which has no obstacles yet, is searched in this call.
    pub(super) fn looks_at(&mut self, reference: u32) -> bool {
        self.queue += 1;
        let on = self.on;
        with(|w| {
            w.seen += 1;
            let looks = !on || w.looks_at(reference);
            w.searched += u64::from(looks);
            looks
        })
    }

    /// What the search of `reference` answered: its obstacles were added (`taken`), or not yet.
    pub(super) fn answer(&mut self, reference: u32, taken: bool) {
        let on = self.on;
        with(|w| {
            w.rejected += u64::from(!taken);
            if on {
                w.answer(reference, taken);
            }
        });
    }

    pub(super) fn end(self) {
        let line = with(|w| {
            w.micros += self.start.elapsed().as_micros() as u64;
            w.longest_queue = w.longest_queue.max(self.queue);
            if w.call % REPORT != 0 {
                return None;
            }
            let line = format!(
                "[obstaculos] {REPORT} vueltas: {} en cola, {} revisados, {} sin lugar todavia, {} us, cola mas larga {}",
                w.seen, w.searched, w.rejected, w.micros, w.longest_queue
            );
            (w.seen, w.searched, w.rejected, w.micros, w.longest_queue) = (0, 0, 0, 0, 0);
            Some(line)
        });
        if let (Some(line), Some(log)) = (line, LOG.get()) {
            log(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_turned_away_waits_longer_each_time_up_to_the_longest() {
        let mut w = Waits::default();
        let mut looked = Vec::new();
        for call in 1..=40u32 {
            w.begin();
            if w.looks_at(7) {
                looked.push(call);
                w.answer(7, false);
            }
        }
        // 1, 2, 4, 8, 8, 8 calls left out.
        assert_eq!(looked, [1, 3, 6, 11, 20, 29, 38]);
    }

    #[test]
    fn a_new_reference_and_one_that_was_taken_are_looked_at_at_once() {
        let mut w = Waits::default();
        w.begin();
        w.answer(7, false);
        w.begin();
        assert!(!w.looks_at(7));
        assert!(w.looks_at(8));
        w.answer(7, true);
        assert!(w.looks_at(7));
    }

    #[test]
    fn references_not_seen_again_are_forgotten() {
        let mut w = Waits::default();
        w.begin();
        w.answer(7, false);
        for _ in 0..3 * CLEAN {
            w.begin();
        }
        assert!(w.turned_away.is_empty());
    }

    #[test]
    fn the_call_count_wraps() {
        let mut w = Waits {
            call: u32::MAX - 1,
            ..Waits::default()
        };
        w.begin();
        w.answer(7, false);
        w.begin();
        assert!(!w.looks_at(7));
        w.begin();
        assert!(w.looks_at(7));
    }
}
