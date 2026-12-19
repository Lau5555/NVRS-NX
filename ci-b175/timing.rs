//! b175. Only the heartbeat formats output. Each observation is packed so that
//! draining a window cannot separate its count from its elapsed microseconds.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn enable() {
    ENABLED.store(true, Relaxed);
}

#[derive(Clone, Copy)]
pub(super) enum Path {
    Inline,
    Limit,
    SpawnFailed,
    Cache,
    Worker,
    End,
    Wait,
    Return,
}

const LABELS: [&str; 8] = [
    "directo", "limite", "sin_hilo", "cache", "worker", "fin", "espera", "retorno",
];
// 24 bits for events and 40 for accumulated microseconds per five-second window.
const UNIT: u64 = 1 << 40;
static DATA: [AtomicU64; LABELS.len()] = [const { AtomicU64::new(0) }; LABELS.len()];

pub(super) fn start() -> Option<Instant> {
    ENABLED.load(Relaxed).then(Instant::now)
}

pub(super) fn record(path: Path, since: Option<Instant>) {
    if let Some(t) = since {
        add(&DATA[path as usize], t.elapsed().as_micros() as u64);
    }
}

pub(super) fn interval(path: Path, start: Instant, end: Instant) {
    add(&DATA[path as usize], end.duration_since(start).as_micros() as u64);
}

fn add(counter: &AtomicU64, us: u64) {
    counter.fetch_add(UNIT + us, Relaxed);
}

fn take(counter: &AtomicU64) -> (u64, u64) {
    let value = counter.swap(0, Relaxed);
    (value / UNIT, value % UNIT)
}

pub fn summary() -> String {
    use std::fmt::Write;
    let mut line = String::from("[ogg175] n/us");
    for (label, counter) in LABELS.iter().zip(&DATA) {
        let (n, us) = take(counter);
        let _ = write!(line, " {label}={n}/{us}");
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_count_even_submicrosecond_calls() {
        let counter = AtomicU64::new(0);
        add(&counter, 0);
        add(&counter, 500_001);
        assert_eq!(take(&counter), (2, 500_001));
        assert_eq!(take(&counter), (0, 0));
    }

    #[test]
    fn drains_during_updates_preserve_totals() {
        let counter = AtomicU64::new(0);
        let mut total = (0, 0);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for _ in 0..10000 {
                    add(&counter, 7);
                }
            });
            while !writer.is_finished() {
                let (n, us) = take(&counter);
                assert_eq!(us, 7 * n);
                total.0 += n;
                total.1 += us;
            }
        });
        let (n, us) = take(&counter);
        assert_eq!((total.0 + n, total.1 + us), (10000, 70000));
    }
}
