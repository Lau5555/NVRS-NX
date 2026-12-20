//! Switch b189. Measure opportunities, never use pointer identity to skip a draw.
//! Only standard draws on the thread running the frame loop participate.
use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Duration;

#[derive(Default)]
struct Window {
    frames: u64,
    calls: [u64; 5],
    nanos: [u64; 5],
}

#[derive(Default)]
struct Tracker {
    started: bool,
    geometry: HashSet<u32>,
    inputs: HashSet<[u32; 3]>,
    passes: HashSet<[u32; 4]>,
    last: Option<[u32; 3]>,
    window: Window,
}

impl Tracker {
    fn begin(&mut self) {
        self.started = true;
        self.geometry.clear();
        self.inputs.clear();
        self.passes.clear();
        self.last = None;
        self.window.frames += 1;
    }

    fn note(&mut self, key: [u32; 4], took: Duration) {
        if !self.started {
            return;
        }
        let [geometry, shader, buffer, _] = key;
        let inputs = [geometry, shader, buffer];
        let hits = [
            true,
            !self.geometry.insert(geometry),
            !self.inputs.insert(inputs),
            !self.passes.insert(key),
            self.last == Some(inputs),
        ];
        self.last = Some(inputs);
        for (i, hit) in hits.into_iter().enumerate() {
            if hit {
                self.window.calls[i] += 1;
                self.window.nanos[i] += took.as_nanos() as u64;
            }
        }
    }
}

thread_local! {
    static TRACKER: RefCell<Tracker> = RefCell::new(Tracker::default());
}

pub(super) fn begin() {
    TRACKER.with(|t| t.borrow_mut().begin());
}

pub(super) fn note(key: [u32; 4], took: Duration) {
    TRACKER.with(|t| t.borrow_mut().note(key, took));
}

pub(super) fn report() -> String {
    // A reporting window can end inside a frame. Keep the per-frame sets.
    let w = TRACKER.with(|t| std::mem::take(&mut t.borrow_mut().window));
    format!(
        "NV_SETUP_TIME: reuse frames={} calls={:?} ns={:?}",
        w.frames, w.calls, w.nanos
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_pass_and_frame_boundaries_are_independent() {
        let mut t = Tracker::default();
        let dt = Duration::from_nanos(7);
        t.note([1, 2, 3, 4], dt);
        t.begin();
        for key in [
            [1, 2, 3, 4],
            [1, 2, 3, 5],
            [1, 2, 8, 5],
            [1, 2, 3, 4],
            [1, 9, 3, 4],
        ] {
            t.note(key, dt);
        }
        t.begin();
        t.note([1, 9, 3, 4], dt);
        assert_eq!(t.window.frames, 2);
        assert_eq!(t.window.calls, [6, 4, 2, 1, 1]);
        assert_eq!(t.window.nanos, [42, 28, 14, 7, 7]);
    }

    #[test]
    fn report_preserves_the_current_frame() {
        begin();
        note([0, 0, 0, 0], Duration::ZERO);
        assert!(report().contains("frames=1 calls=[1, 0, 0, 0, 0]"));
        note([0, 0, 0, 0], Duration::from_nanos(1));
        assert!(report().contains("frames=0 calls=[1, 1, 1, 1, 1]"));
    }
}
