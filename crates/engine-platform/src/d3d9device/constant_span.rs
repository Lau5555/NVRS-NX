//! Switch b198: one mapping check for up to four float registers.
//! Keep the ordinary device path independent for NV_NATIVE_DRAW_CHECK.
use d3d9_stream::native::Recorder;
use engine_core::Mem;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Check,
    On,
}

static MODE: OnceLock<Mode> = OnceLock::new();
static CHECKED: AtomicU64 = AtomicU64::new(0);
static FALLBACK: AtomicU64 = AtomicU64::new(0);
static DIFFERENT: AtomicU64 = AtomicU64::new(0);

/// Called after nvhost has read entorno.txt.
pub fn init() -> Mode {
    *MODE.get_or_init(|| match std::env::var("NVSW_CONST_SPAN").as_deref() {
        Ok("check") => Mode::Check,
        Ok("on") => Mode::On,
        _ => Mode::Off,
    })
}

pub fn summary() -> Option<String> {
    (MODE.get() == Some(&Mode::Check)).then(|| {
        format!(
            "[const198] checked={} fallback={} different={}",
            CHECKED.load(Relaxed),
            FALLBACK.load(Relaxed),
            DIFFERENT.load(Relaxed)
        )
    })
}

#[inline(always)]
fn copy<const N: usize>(span: engine_core::mem::Span<'_>, out: &mut [u32]) {
    let dst: &mut [u32; N] = out.try_into().expect("register word count");
    for (i, word) in dst.iter_mut().enumerate() {
        *word = span.u32(4 * i as u32);
    }
}

/// False leaves the recorder untouched. Span refuses tracked or unmapped pages.
/// Never keep a span across an engine call, a callback into the game or a draw.
#[inline]
pub(super) fn record(
    rec: &mut Recorder,
    mem: &Mem,
    kind: u8,
    start: u32,
    count: u32,
    at: u32,
) -> bool {
    let mode = MODE.get().copied().unwrap_or(Mode::Off);
    if mode == Mode::Off || !matches!(kind, 0 | 3) || !(1..=4).contains(&count) {
        return false;
    }
    let Some(span) = mem.span(at) else {
        if mode == Mode::Check {
            FALLBACK.fetch_add(1, Relaxed);
        }
        return false;
    };
    let words = count as usize * 4;
    rec.set_constants_with(kind, start, count, words, |out| {
        match count {
            1 => copy::<4>(span, out),
            2 => copy::<8>(span, out),
            3 => copy::<12>(span, out),
            4 => copy::<16>(span, out),
            _ => unreachable!(),
        }
        if mode == Mode::Check {
            compare(mem, at, out);
        }
    });
    true
}

// Feed only the reference words to the renderer during validation.
#[cold]
fn compare(mem: &Mem, at: u32, out: &mut [u32]) {
    let mut bytes = [0u8; 64];
    let used = &mut bytes[..out.len() * 4];
    mem.read(at, used);
    let mut different = false;
    for (word, raw) in out.iter_mut().zip(used.chunks_exact(4)) {
        let reference = u32::from_le_bytes(raw.try_into().unwrap());
        different |= *word != reference;
        *word = reference;
    }
    if different {
        DIFFERENT.fetch_add(1, Relaxed);
    }
    CHECKED.fetch_add(1, Relaxed);
}
