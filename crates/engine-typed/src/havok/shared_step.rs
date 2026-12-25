//! Havok's own multithreaded step in play (Switch b253, to measure): off unless `NVSW_FISICA_HILOS=1`.
//!
//! The game ships with `hkpContinuousSimulation`, which steps every island on one thread. Havok's
//! `hkpMultiThreadedSimulation` is in the exe too (`iSimType:HAVOK` 4) and shares the collision, solver and
//! integration jobs of a step between the stepping thread and a pool. The port kept it off for one reason: the
//! listeners of a contact (`FOCollisionListener`'s sounds, damage and projectile impacts, the character and water
//! listeners) then run on the pool's threads too, beside the stepping thread. Here every listener call and the
//! tidying of its list runs under one lock ([`with_listeners`]), so two of them never overlap.
//!
//! The lock is taken by the calling thread again without waiting (a listener may cause another call), and it is
//! never waited for longer than [`LONGEST_WAIT`]: a listener that waits for something the other thread holds makes
//! that call go on without the lock and be counted, and the game does not stop.

use engine_core::Engine;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The longest a listener call waits for another thread's.
const LONGEST_WAIT: Duration = Duration::from_millis(200);

/// Whether new worlds get the multithreaded step.
pub fn enabled() -> bool {
    #[cfg(target_os = "horizon")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("NVSW_FISICA_HILOS").is_ok_and(|v| v.trim() == "1"))
    }
    #[cfg(not(target_os = "horizon"))]
    false
}

/// A lock its holder can take again: the holder's word (never 0) and how many times it holds it.
pub struct Turn {
    holder: AtomicU32,
    /// Only the holder reads or writes it.
    depth: AtomicU32,
    /// The calls that went on without the lock.
    pub gave_up: AtomicU32,
}

impl Turn {
    pub const fn new() -> Self {
        Self {
            holder: AtomicU32::new(0),
            depth: AtomicU32::new(0),
            gave_up: AtomicU32::new(0),
        }
    }

    /// Takes the lock for `me`; `false` after `longest` without it.
    pub fn enter(&self, me: u32, longest: Duration) -> bool {
        if self.holder.load(Ordering::Relaxed) == me {
            self.depth.fetch_add(1, Ordering::Relaxed);
            return true;
        }
        let mut since = None;
        let mut turns = 0u32;
        while self
            .holder
            .compare_exchange_weak(0, me, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            turns += 1;
            if turns < 200 {
                std::hint::spin_loop();
                continue;
            }
            // The holder may wait for this core: sleep, do not yield (equal priorities only).
            if since.get_or_insert_with(Instant::now).elapsed() >= longest {
                self.gave_up.fetch_add(1, Ordering::Relaxed);
                return false;
            }
            std::thread::sleep(Duration::from_micros(50));
        }
        self.depth.store(1, Ordering::Relaxed);
        true
    }

    /// Gives back one [`Turn::enter`] that answered `true`.
    pub fn leave(&self) {
        if self.depth.fetch_sub(1, Ordering::Relaxed) == 1 {
            self.holder.store(0, Ordering::Release);
        }
    }
}

static LISTENERS: Turn = Turn::new();

/// Runs `f`, a round of listener calls, with no other thread in one. Without the switch, just `f`.
#[inline]
pub fn with_listeners<R>(e: &mut Engine, f: impl FnOnce(&mut Engine) -> R) -> R {
    if !enabled() {
        return f(e);
    }
    // A thread's TLS block is its own and never at 0.
    let me = e.tls();
    let mine = LISTENERS.enter(me, LONGEST_WAIT);
    if !mine {
        let times = LISTENERS.gave_up.load(Ordering::Relaxed);
        if times.is_power_of_two() {
            engine_core::avisos::dejar(format!(
                "[fisica253] un aviso de choque siguio sin su turno ({times} en total)"
            ));
        }
    }
    let result = f(e);
    if mine {
        LISTENERS.leave();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::Turn;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    #[test]
    fn two_threads_never_hold_it_at_once_and_the_holder_takes_it_again() {
        static TURN: Turn = Turn::new();
        static INSIDE: AtomicU32 = AtomicU32::new(0);
        static TOTAL: AtomicU32 = AtomicU32::new(0);
        let threads: Vec<_> = (1..=3)
            .map(|me| {
                std::thread::spawn(move || {
                    for _ in 0..5000 {
                        assert!(TURN.enter(me, Duration::from_secs(10)));
                        assert!(TURN.enter(me, Duration::from_secs(10)));
                        assert_eq!(INSIDE.fetch_add(1, Ordering::SeqCst), 0);
                        let seen = TOTAL.load(Ordering::Relaxed);
                        std::hint::spin_loop();
                        TOTAL.store(seen + 1, Ordering::Relaxed);
                        assert_eq!(INSIDE.fetch_sub(1, Ordering::SeqCst), 1);
                        TURN.leave();
                        TURN.leave();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(TOTAL.load(Ordering::Relaxed), 15000);
        assert_eq!(TURN.gave_up.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_wait_that_lasts_too_long_ends_and_is_counted() {
        let turn = Turn::new();
        assert!(turn.enter(1, Duration::ZERO));
        assert!(!turn.enter(2, Duration::from_millis(5)));
        assert_eq!(turn.gave_up.load(Ordering::Relaxed), 1);
        turn.leave();
        assert!(turn.enter(2, Duration::ZERO));
    }
}
