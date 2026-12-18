//! `BSShader`'s small helpers (`engine_typed::shader::shader_base`, batch bs-029) against the
//! translation.
//!
//! What stands in: the CRT's path and string calls, the shader program and texture stage calls and the
//! memory manager's free, each logging every word it is handed. The renderer state slots
//! (`set_state_slot`, a leaf) run on both sides over a mapped, cleared slot table.

use super::{ret, set, Native};
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_core::typed::leaf;
use engine_core::{entry, AbiFn, Engine};
use engine_typed::shader::{self, shader_base};

const LOG: u32 = 0x0e20_0000;

/// Logs every word a stand-in is handed, under its tag, and answers the first.
fn logged<const TAG: u32>(e: &mut Engine, a: &[u32]) -> Ret {
    for (i, w) in (0u32..).zip(a.iter()) {
        let n = e.mem.u32(LOG);
        if n >= 0x1f0 {
            break;
        }
        e.mem.set_u32(LOG + 4 + 8 * n, TAG | (i << 8));
        e.mem.set_u32(LOG + 8 + 8 * n, *w);
        e.mem.set_u32(LOG, n + 1);
    }
    ret(a.first().copied().unwrap_or(0))
}

/// A stand-in: the address and what runs there.
type StandIn = (u32, fn(&mut Engine, &[u32]) -> Ret);

fn stand_in(e: &mut Engine, stand_ins: &[StandIn]) {
    e.map(LOG, 0x1000);
    for &(addr, f) in stand_ins {
        e.register(addr, f);
    }
}

#[test]
fn construct_and_destruct() {
    // The pass pointer the vector constructor leaves: none, one counted twice, the last count.
    Diff::new(entry!(0x00be_2200, shader_base::construct(Ptr) -> Ptr))
        .family(&leaf::LEAVES)
        .main_thread(0)
        .inputs(&[Input::Of(&[0, 2, 1])])
        .setup(|e, c| {
            stand_in(
                e,
                &[
                    (0x00e7_c6b0, logged::<1>),
                    (0x00ec_782f, logged::<2>),
                    (0x00e8_0190, logged::<3>),
                ],
            );
            let this = shader_object(e);
            pass_at(e, this, c.word(0));
            vec![this]
        })
        .run()
        .assert_same();

    // The same passes held when it is destroyed.
    Diff::new(entry!(0x00be_0f10, shader_base::destruct(Ptr)))
        .family(&leaf::LEAVES)
        .main_thread(0)
        .inputs(&[Input::Of(&[0, 2, 1])])
        .setup(|e, c| {
            stand_in(
                e,
                &[
                    (0x00e8_0190, logged::<3>),
                    (0x00e7_5340, logged::<4>),
                    (0x00ec_5fce, logged::<5>),
                    (0x00e7_c540, logged::<6>),
                ],
            );
            e.map(0x011f_9000, 0x1000);
            set(e, 0x011f_9508, 0x0123_4567);
            let this = shader_object(e);
            pass_at(e, this, c.word(0));
            vec![this]
        })
        .run()
        .assert_same();
}

/// A shader's words, each recognisable.
fn shader_object(e: &mut Engine) -> u32 {
    let this = e.mem.alloc(0x70);
    for k in 0..0x1c {
        set(e, this + 4 * k, 0xdead_0000 + k);
    }
    this
}

/// A pass at the shader's pass pointer (+0x5c) with `count` references, or none.
fn pass_at(e: &mut Engine, this: u32, count: u32) {
    let pass = if count == 0 {
        0
    } else {
        let pass = e.mem.alloc(0x70);
        set(e, pass + 0x64, count);
        pass
    };
    set(e, this + 0x5c, pass);
}

#[test]
fn vertex_shader_construct() {
    Diff::new(entry!(
        0x00be_0b30,
        shader_base::vertex_shader_construct(Ptr, Ptr) -> Ptr
    ))
    .family(&shader::SHADER)
    .main_thread(0)
    .inputs(&[Input::Word])
    .setup(|e, c| {
        stand_in(e, &[(0x00e8_97d0, logged::<1>)]);
        let this = e.mem.alloc(0x40);
        for k in 0..0x10 {
            set(e, this + 4 * k, 0xdead_0000 + k);
        }
        vec![this, c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn make_path() {
    // No path buffer, or one.
    Diff::new(entry!(0x00be_0c00, shader_base::make_path(Ptr, Ptr)))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Flag])
        .setup(|e, c| {
            stand_in(
                e,
                &[
                    (0x00ec_7f1e, logged::<1>),
                    (0x00ec_6bd2, logged::<2>),
                    (0x00ec_825b, logged::<3>),
                ],
            );
            let file = e.mem.alloc(0x20);
            let path = if c.word(0) != 0 {
                e.mem.alloc(0x104)
            } else {
                0
            };
            vec![file, path]
        })
        .run()
        .assert_same();
}

#[test]
fn setup_default_stage() {
    // The index, the mode (3 or another), the sampler value and the filter flag.
    Diff::new(entry!(
        0x00be_0cf0,
        shader_base::setup_default_stage(Ptr, u32, u32, u32, bool)
    ))
    .family(&leaf::LEAVES)
    .main_thread(0)
    .inputs(&[
        Input::Of(&[0, 3]),
        Input::Of(&[3, 0, 2]),
        Input::Word,
        Input::Flag,
    ])
    .setup(|e, c| {
        stand_in(
            e,
            &[
                (0x00e8_8fc0, logged::<1>),
                (0x00e7_de90, logged::<2>),
                (0x00e7_def0, logged::<3>),
            ],
        );
        // The renderer state slot table (all slot 0) and the state block.
        e.map(0x0126_f000, 0x1000);
        let block = e.mem.alloc(0xc0);
        let stage = e.mem.alloc(0x60);
        set(e, stage + 0x10, block);
        set(e, stage + 0x5c, 0x1111_1111);
        vec![stage, c.word(0), c.word(1), c.word(2), c.word(3)]
    })
    .run()
    .assert_same();
}

#[test]
fn compiled_path() {
    // Which of the buffer, source and name are there, the cache root's first byte and the HDR flag.
    Diff::new(entry!(
        0x00be_0dc0,
        shader_base::compiled_path(Ptr, Ptr, Ptr, u32)
    ))
    .family(&shader::SHADER)
    .main_thread(0)
    .inputs(&[Input::Of(&[7, 6, 5, 3]), Input::Flag, Input::Flag])
    .setup(|e, c| {
        stand_in(e, &[(0x00ec_65a6, logged::<1>), (0x00ec_6bd2, logged::<2>)]);
        e.map(0x011f_9000, 0x1000);
        e.mem.set_u8(0x011f_9200, u8::from(c.word(1) != 0));
        e.mem.set_u8(0x011f_941e, u8::from(c.word(2) != 0));
        let which = c.word(0);
        let word = |e: &mut Engine, bit: u32| {
            if which & bit != 0 {
                e.mem.alloc(0x104)
            } else {
                0
            }
        };
        let buffer = word(e, 1);
        let source = word(e, 2);
        let name = word(e, 4);
        vec![buffer, source, name, 0x5555]
    })
    .run()
    .assert_same();
}

#[test]
fn free_data() {
    Diff::new(entry!(0x00be_0e30, shader_base::free_data(u32, u32) -> u32))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Word])
        .setup(|e, c| {
            stand_in(e, &[(0x00aa_4060, logged::<1>)]);
            vec![0x1234, c.word(0)]
        })
        .run()
        .assert_same();
}

#[test]
fn clear_stage_textures() {
    // No pass, or a pass of 0, 1, 3 or a negative count of stages; the stages' +0xc marks.
    Diff::new(entry!(
        0x00be_0fb0,
        shader_base::clear_stage_textures(Ptr, u32)
    ))
    .family(&shader::SHADER)
    .main_thread(0)
    .inputs(&[Input::Of(&[0, 1, 2, 3, 4])])
    .setup(|e, c| {
        let count = match c.word(0) {
            1 => 0u32,
            2 => 1,
            4 => 0xffff_ffff,
            _ => 3,
        };
        let array = e.mem.alloc(0xc);
        for (k, mark) in (0u32..).zip([0u32, 1, 2]) {
            let stage = e.mem.alloc(0x10);
            set(e, stage + 8, 0x8800 + k);
            set(e, stage + 0xc, mark);
            set(e, array + 4 * k, stage);
        }
        let pass = e.mem.alloc(0x28);
        set(e, pass + 0x18, count);
        set(e, pass + 0x24, array);
        vec![0, if c.word(0) == 0 { 0 } else { pass }]
    })
    .run()
    .assert_same();
}

#[test]
fn pass_slot() {
    // What the shader's slot +0x128 answers passes through: EAX, EDX and ST0.
    Diff::new((0x00be_0ce0, shader_base::pass_slot_entry as AbiFn))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Word])
        .setup(|e, c| {
            e.map(LOG, 0x1000);
            const SLOT: u32 = 0x00ff_7100;
            let word = c.word(0);
            e.register_double(SLOT, move |e, a| {
                logged::<1>(e, a);
                Ret {
                    eax: word,
                    edx: !word,
                    st0: f64::from(word),
                }
            });
            let vt = e.mem.alloc(0x130);
            set(e, vt + 0x128, SLOT);
            let this = e.mem.alloc(0x70);
            set(e, this, vt);
            set(e, this + 0x5c, 0x0bad_5c5c);
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn include_open() {
    // No file, a file not open, an open file (its size 0x40 or 0).
    Diff::new(entry!(
        0x00be_1eb0,
        shader_base::include_open(u32, u32, u32, u32, Ptr, Ptr) -> u32
    ))
    .family(&shader::SHADER)
    .main_thread(0)
    .inputs(&[Input::Of(&[0, 1, 2, 3])])
    .setup(|e, c| {
        const DELETE: u32 = 0x00ff_7200;
        const SIZE: u32 = 0x00ff_7204;
        const READ: u32 = 0x00ff_7208;
        stand_in(
            e,
            &[
                (0x00af_e830, logged::<1>),
                (DELETE, logged::<2>),
                (0x00aa_3e40, |e, a| {
                    logged::<3>(e, a);
                    ret(e.mem.alloc(a[1].max(4)))
                }),
                (READ, |e, a| {
                    logged::<4>(e, a);
                    ret(a[2].wrapping_sub(1))
                }),
            ],
        );
        let mode = c.word(0);
        let vt = e.mem.alloc(0x30);
        set(e, vt, DELETE);
        set(e, vt + 0x28, SIZE);
        e.register_double(SIZE, move |_, _| ret(if mode == 3 { 0 } else { 0x40 }));
        let file = if mode == 0 { 0 } else { e.mem.alloc(0x30) };
        if file != 0 {
            set(e, file, vt);
            set(e, file + 4, 0x100);
            set(e, file + 8, READ);
            e.mem.set_u8(file + 0x2c, u8::from(mode >= 2));
        }
        e.register_double(0x00af_df20, move |e, a| {
            logged::<5>(e, a);
            ret(file)
        });
        let this = e.mem.alloc(8);
        set(e, this + 4, 0x0123_0000);
        let data = e.mem.alloc(4);
        let size = e.mem.alloc(4);
        vec![this, 1, 0x0456_0000, 0, data, size]
    })
    .run()
    .assert_same();
}
