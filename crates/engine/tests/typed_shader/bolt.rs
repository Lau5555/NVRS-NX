//! `BoltShader`'s RTTI, pass slot and segment index block (`engine_typed::shader::bolt`, batch
//! bs-029) against the translations.
//!
//! What stands in: the memory manager's allocation (a fresh block, logged) and free (logged), and the
//! shader's slot +0x128. The bolt count, the shader model and the segments per bolt are the case's.

use super::{ret, set, Native};
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_core::{entry, AbiFn, Engine};
use engine_typed::shader::{self, bolt};

const LOG: u32 = 0x0e30_0000;

fn log(e: &mut Engine, tag: u32, word: u32) {
    let n = e.mem.u32(LOG);
    if n >= 0x1f0 {
        return;
    }
    e.mem.set_u32(LOG + 4 + 8 * n, tag);
    e.mem.set_u32(LOG + 8 + 8 * n, word);
    e.mem.set_u32(LOG, n + 1);
}

fn world(e: &mut Engine) {
    e.map(LOG, 0x1000);
    for page in [0x0120_1000u32, 0x011f_9000, 0x011a_e000, 0x0109_9000] {
        e.map(page, 0x1000);
    }
    set(e, 0x0109_9378, 0x4f80_0000);
    e.register(0x00aa_3e40, |e, a| {
        log(e, 1, a[1]);
        ret(e.mem.alloc(a[1].max(4)))
    });
    e.register(0x00aa_4060, |e, a| {
        log(e, 2, a[1]);
        ret(0)
    });
}

#[test]
fn bolt_rtti() {
    Diff::new(entry!(0x00bc_0f70, bolt::rtti(u32) -> u32))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Word])
        .setup(|_, c| vec![c.word(0)])
        .run()
        .assert_same();
}

#[test]
fn bolt_pass_slot() {
    // What the shader's slot +0x128 answers passes through: EAX, EDX and ST0.
    Diff::new((0x00bc_0c70, bolt::bolt_pass_entry as AbiFn))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Word])
        .setup(|e, c| {
            world(e);
            const SLOT: u32 = 0x00ff_7300;
            let word = c.word(0);
            e.register_double(SLOT, move |e, a| {
                log(e, 3, a[1]);
                Ret {
                    eax: word,
                    edx: !word,
                    st0: f64::from(word),
                }
            });
            let vt = e.mem.alloc(0x130);
            set(e, vt + 0x128, SLOT);
            let this = e.mem.alloc(0x194);
            set(e, this, vt);
            set(e, this + 0x168, 0x0bad_0168);
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn bolt_segment_indices() {
    // A block already made, or made now: the bolt count (unset, set), the shader model (below 2, 2,
    // negative) and the segments per bolt (several, one, none).
    Diff::new(entry!(0x00bc_0b70, bolt::get_segment_indices() -> u32))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[
            Input::Flag,
            Input::Of(&[0, 3]),
            Input::Of(&[1, 2, 0xffff_ffff]),
            Input::Of(&[7, 1, 0]),
        ])
        .setup(|e, c| {
            world(e);
            let block = if c.word(0) != 0 { e.mem.alloc(0x10) } else { 0 };
            set(e, 0x0120_1f4c, block);
            set(e, 0x0120_1f50, c.word(1));
            set(e, 0x011f_91c0, c.word(2));
            set(e, 0x011a_e61c, c.word(3));
            vec![]
        })
        .run()
        .assert_same();

    // The block there or not when it is freed.
    Diff::new(entry!(0x00bc_0c50, bolt::free_segment_indices()))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Flag])
        .setup(|e, c| {
            world(e);
            let block = if c.word(0) != 0 { e.mem.alloc(0x10) } else { 0 };
            set(e, 0x0120_1f4c, block);
            vec![]
        })
        .run()
        .assert_same();
}
