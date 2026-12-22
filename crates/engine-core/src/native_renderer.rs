//! Opt-in switch and gate of the extracted world scene (`NV_NATIVE_RENDERER=1`, off by default):
//! `engine-typed`'s `draw::extract` sends a draw it has seen before as a template's number and its
//! transform, and the render thread works its constants out.
//!
//! From phaseone's PR #21 (draft, `97d222ec5`), adapted to the Switch port (b210): the scene goes
//! inside the native sections' packets (`NV_NATIVE_DRAW=1`; `d3d9_stream::native::Entry::Scene`)
//! rather than as a Direct3D 9 stream command of its own, so it runs only inside a section, and a
//! resource that goes takes only the templates that name it, not all of them.

use crate::typed::FamilyId;
use crate::Engine;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// What the platform layer does for the extraction ([`install`]).
pub struct Hooks {
    /// An encoded `d3d9_stream::scene::SceneOp` into this thread's open section; false, with nothing
    /// done, without one.
    pub submit: fn(&mut Engine, &[u8]) -> bool,
    /// How many draws this thread's section has recorded (it may start again at 0).
    pub draws: fn(&mut Engine) -> u64,
    /// The objects a draw made now would name, added to the list.
    pub bound: fn(&mut Engine, &mut Vec<u32>),
}

static HOOKS: OnceLock<&'static Hooks> = OnceLock::new();

pub fn install(hooks: &'static Hooks) {
    let _ = HOOKS.set(hooks);
}

pub fn submit_scene(e: &mut Engine, payload: &[u8]) -> bool {
    HOOKS.get().is_some_and(|h| (h.submit)(e, payload))
}

pub fn draws(e: &mut Engine) -> u64 {
    HOOKS.get().map_or(0, |h| (h.draws)(e))
}

pub fn bound(e: &mut Engine, out: &mut Vec<u32>) {
    if let Some(h) = HOOKS.get() {
        (h.bound)(e, out);
    }
}

/// The objects that went since [`take_destroyed`], and their count so far.
static DESTROYED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static DESTROY_GEN: AtomicU64 = AtomicU64::new(1);
/// In [`take_destroyed`]'s list: everything went (a device made or reset, or too many to list).
pub const ALL: u32 = u32::MAX;

/// A forwarded Direct3D 9 object went ([`ALL`]: all of them).
pub fn note_destroyed(object: u32) {
    if !wanted() {
        return;
    }
    let mut d = DESTROYED.lock().unwrap_or_else(|e| e.into_inner());
    if object == ALL || d.len() >= 65_536 {
        d.clear();
        d.push(ALL);
    } else if d.first() != Some(&ALL) {
        d.push(object);
    }
    DESTROY_GEN.fetch_add(1, Relaxed);
}

/// Moves on at every [`note_destroyed`].
#[inline(always)]
pub fn destroy_gen() -> u64 {
    DESTROY_GEN.load(Relaxed)
}

pub fn take_destroyed() -> Vec<u32> {
    std::mem::take(&mut *DESTROYED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `NV_NATIVE_RENDERER` parsed once: 0 uninitialized, 1 off, 2 on.
static SWITCH: AtomicU8 = AtomicU8::new(0);
/// Whether the first reason not to run was logged.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Why a frame goes by the reference path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BailoutReason {
    Disabled,
    NoSection,
    DrawThreadActive,
    KeptDraws,
    HookedDrawSet(u32),
    NonDirectFamily(FamilyId),
    NonZeroRenderMode(u32),
}

/// Parses `NV_NATIVE_RENDERER` (case-insensitive `1`, `on`, `true`). Off when unset or empty.
pub fn parse(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        let t = v.trim();
        t == "1" || t.eq_ignore_ascii_case("on") || t.eq_ignore_ascii_case("true")
    })
}

/// Whether the process environment asked for `NV_NATIVE_RENDERER`.
#[inline(always)]
pub fn wanted() -> bool {
    match SWITCH.load(Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let on = parse(std::env::var("NV_NATIVE_RENDERER").ok().as_deref());
            SWITCH.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
    }
}

/// Whether the extraction may run for `e` in this world half: inside a native section, without the
/// drawing thread or the kept draw records (a replayed record uploads its constants without the
/// calls a capture watches), with the draw families direct and nothing hooked on the draw path.
pub fn check_frame(
    e: &Engine,
    required_families: &[FamilyId],
    hooked_draw_set: &[u32],
) -> Result<(), BailoutReason> {
    if !wanted() {
        return Err(BailoutReason::Disabled);
    }
    if !crate::native_draw::in_section() {
        return Err(BailoutReason::NoSection);
    }
    if crate::draw_thread::is_on(e) {
        return Err(BailoutReason::DrawThreadActive);
    }
    if crate::draw_items::mode() != crate::draw_items::Mode::Off {
        return Err(BailoutReason::KeptDraws);
    }
    for &addr in hooked_draw_set {
        if !e.wraps_at(addr).is_empty() {
            return Err(BailoutReason::HookedDrawSet(addr));
        }
    }
    for &fam in required_families {
        if !e.typed_family_direct(fam) {
            return Err(BailoutReason::NonDirectFamily(fam));
        }
    }
    Ok(())
}

/// A frame went by the reference path; the first time for the run says why.
#[inline]
pub fn record_bailout(reason: BailoutReason) {
    if !REFUSED.load(Relaxed) && !REFUSED.swap(true, Relaxed) {
        log_line(&format!("[escena] apagada en un cuadro: {reason:?}"));
    }
}

/// One line of `escena.txt` on the SD (off the console, the standard error). Never panics.
pub fn log_line(text: &str) {
    #[cfg(target_os = "horizon")]
    {
        use std::io::Write;
        static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
        let mut f = FILE.lock().unwrap_or_else(|e| e.into_inner());
        if f.is_none() {
            *f = std::fs::File::create("sdmc:/switch/nv-rs-switch/escena.txt").ok();
        }
        if let Some(file) = f.as_mut() {
            let _ = writeln!(file, "{text}");
            let _ = file.flush();
        }
    }
    #[cfg(not(target_os = "horizon"))]
    eprintln!("{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_switch_values() {
        assert!(!parse(None));
        assert!(!parse(Some("")));
        assert!(!parse(Some("0")));
        assert!(!parse(Some("off")));
        assert!(parse(Some("1")));
        assert!(parse(Some(" on ")));
        assert!(parse(Some("TRUE")));
    }
}
