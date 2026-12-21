//! Optional Status Monitor and ReverseNX-RT bridge for Horizon.
//! The host owns IPC. A busy or absent service must never hold up the present thread.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

type Size = (u32, u32);

struct Options {
    handheld: Option<Size>,
    docked: Option<Size>,
}

static OPTIONS: OnceLock<Options> = OnceLock::new();
static STATUS: AtomicU32 = AtomicU32::new(0);
static PAGE: Mutex<()> = Mutex::new(());
static LAST: Mutex<Option<(Instant, u32, u32)>> = Mutex::new(None);

thread_local! {
    static SIZES: std::cell::Cell<Option<(u32, u32)>> = const { std::cell::Cell::new(None) };
}

fn dimension(key: &str) -> Option<Size> {
    let raw = std::env::var(key).ok()?;
    let size = raw.trim().split_once('x').and_then(|(w, h)| {
        let pair = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
        matches!(pair, (320..=1920, 240..=1080)).then_some(pair)
    });
    if size.is_none() {
        crate::marca(&format!(
            "[overlay196] {key} invalido, se conserva la ventana"
        ));
    }
    size
}

/// Called once after the launcher has loaded entorno.txt.
pub fn start(enabled: bool) {
    if !enabled {
        return;
    }
    OPTIONS.get_or_init(|| Options {
        handheld: dimension("NVSW_HANDHELD_SIZE"),
        docked: dimension("NVSW_DOCKED_SIZE"),
    });
    poll();
}

/// Poll mode at 10 Hz. Retry missing blocks at most once a second.
pub fn poll() {
    if OPTIONS.get().is_none() {
        return;
    }
    let Ok(mut last) = LAST.try_lock() else {
        return;
    };
    if last.as_ref().is_some_and(|(t, state, _)| {
        let interval = if state & 3 == 3 {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(1)
        };
        t.elapsed() < interval
    }) {
        return;
    }
    let Ok(page) = PAGE.try_lock() else { return };
    let mut status = 0;
    // SAFETY: PAGE serializes both C entry points and status is a writable local.
    let rc = unsafe { crate::ffi::dkp_overlay_poll(&mut status) };
    drop(page);
    STATUS.store(status, Ordering::Release);
    if last
        .as_ref()
        .is_none_or(|&(_, old, code)| (old, code) != (status, rc))
    {
        crate::marca(&format!(
            "[overlay196] FPS={} NXRT={} dock={} sistema={} rc={rc:#x}",
            status & 1,
            (status >> 1) & 1,
            (status >> 2) & 1,
            (status >> 3) & 1
        ));
    }
    *last = Some((Instant::now(), status, rc));
}

/// The game can use this size at startup, and the window can follow changes live.
pub fn mode_size() -> Option<Size> {
    let options = OPTIONS.get()?;
    match STATUS.load(Ordering::Acquire) & 6 {
        2 => options.handheld,
        6 => options.docked,
        _ => None,
    }
}

/// Queue-local dimensions for this exact present.
pub fn sizes(render: Size, output: Size) {
    if OPTIONS.get().is_some() {
        let pack = |(w, h): Size| (w.min(65535) << 16) | h.min(65535);
        SIZES.with(|s| s.set(Some((pack(render), pack(output)))));
    }
}

pub(crate) fn presented() {
    if OPTIONS.get().is_none() {
        return;
    }
    let Some((render, output)) = SIZES.with(|s| s.take()) else {
        return;
    };
    let Ok(_page) = PAGE.try_lock() else { return };
    // SAFETY: PAGE protects the mapping, the block pointers and the tick history.
    unsafe { crate::ffi::dkp_overlay_frame(render, output) };
}
