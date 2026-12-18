//! The differential test of `BSFadeNode`'s own small functions (`engine_typed::culling::fade_node`,
//! batch bs-029) against their translations: the type setter, the stream jumps to `NiNode`, the simple
//! list's clear, the most alpha, the fade-node mark, the constructor, destructor, deleting destructor
//! and create function, and the static set-up and tear-down of the shared alpha property and animation
//! name.
//!
//! What stands in: every callee outside the family (`NiNode`'s stream functions, constructor and
//! destructor, `NiNew` and the sized delete, the memory manager, the property constructor, the fixed
//! string, the interlocked imports, the most-alpha callback and the virtual slots), each answering a
//! word the case picks or one it makes, so the call log and memory compare.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::culling::{self, fade_node};

const ONE: u32 = 0x3f80_0000;
/// Stand-in functions past `.text`: a vtable's slots and the most-alpha callback.
const SLOTS: u32 = 0x00ff_5000;
const CALLBACK: u32 = 0x00ff_6000;
/// The word the stand-ins answer (set by a case).
const ANSWER: u32 = 0x0300_0000;

fn ret(eax: u32) -> Ret {
    Ret {
        eax,
        ..Ret::default()
    }
}

fn answer(e: &mut Engine, _: &[u32]) -> Ret {
    ret(e.mem.u32(ANSWER))
}

/// The world every test starts from: the statics' pages, the stand-ins and a vtable whose slots answer
/// [`ANSWER`].
fn world(e: &mut Engine) -> u32 {
    for page in [
        0x0300_0000u32,
        0x0101_6000,
        0x0109_b000,
        0x010a_8000,
        0x011f_6000,
        0x011f_9000,
    ] {
        e.map(page, 0x1000);
    }
    for addr in [
        0x00a5_dd40u32,
        0x00a5_e5b0,
        0x00a5_e880,
        0x00a5_e600,
        0x00a5_ecb0,
        0x00a5_e930,
        0x00a5_c200,
        0x00aa_1460,
        0x00aa_4060,
        0x00fd_f1c0,
    ] {
        e.register(addr, answer);
    }
    e.register(0x00aa_13e0, |e, a| ret(e.mem.alloc(a[0].max(4))));
    e.register(0x00aa_3e40, |e, a| ret(e.mem.alloc(a[1].max(4))));
    e.register(0x00a5_b690, |_, a| ret(a[0] ^ 0x5a5a));
    e.register(0x00fd_f1c4, |e, a| {
        let n = e.mem.u32(a[0]).wrapping_sub(1);
        e.mem.set_u32(a[0], n);
        ret(n)
    });
    e.register(CALLBACK, |e, _| Ret {
        st0: f64::from(f32::from_bits(e.mem.u32(ANSWER + 4))) / 3.0,
        ..Ret::default()
    });
    let vt = e.mem.alloc(0x20);
    for slot in 0..8u32 {
        e.register(SLOTS + 4 * slot, answer);
        e.mem.set_u32(vt + 4 * slot, SLOTS + 4 * slot);
    }
    vt
}

/// A simple list (item, next) at `at` with `depth` nodes after the head, each node's own list one deep.
fn simple_list_at(e: &mut Engine, at: u32, depth: u32) {
    e.mem.set_u32(at, 0x77);
    let mut prev = at;
    for i in 0..depth {
        let node = e.mem.alloc(8);
        e.mem.set_u32(node, 0x100 + i);
        e.mem.set_u32(prev + 4, node);
        prev = node;
    }
}

/// The family named and no float sweep (each test sets its own floats).
trait Culling {
    fn culling(self) -> Diff;
}

impl Culling for Diff {
    fn culling(self) -> Diff {
        self.family(&culling::CULLING).float_sweep(0)
    }
}

#[test]
fn fade_node_setters_and_stream_jumps() {
    Diff::new(entry!(0x00b4_dec0, fade_node::set_lod_mult_type(Ptr, u32)))
        .culling()
        .inputs(&[Input::Of(&[0, 6, 10, 0xffff_ffff])])
        .setup(|e, c| {
            world(e);
            let node = e.mem.alloc(0xe4);
            vec![node, c.word(0)]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00b4_dee0, fade_node::load_binary(Ptr, u32)))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 0x100, 0x1234_5600])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(ANSWER, c.word(0));
            let node = e.mem.alloc(0xe4);
            let stream = e.mem.alloc(0x10);
            vec![node, stream]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00b4_df10, fade_node::save_binary(Ptr, u32)))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 0x100, 0x1234_5600])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(ANSWER, c.word(0));
            let node = e.mem.alloc(0xe4);
            let stream = e.mem.alloc(0x10);
            vec![node, stream]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00b4_df20, fade_node::is_equal(Ptr, u32) -> u32))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 0x100, 0x1234_5600])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(ANSWER, c.word(0));
            let node = e.mem.alloc(0xe4);
            let stream = e.mem.alloc(0x10);
            vec![node, stream]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00b4_def0, fade_node::register_streamables(Ptr, u32) -> bool))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 0x100, 0x1234_5600])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(ANSWER, c.word(0));
            let node = e.mem.alloc(0xe4);
            let stream = e.mem.alloc(0x10);
            vec![node, stream]
        })
        .run()
        .assert_same();
}

#[test]
fn fade_node_simple_list_clear() {
    Diff::new(entry!(0x00b4_df30, fade_node::simple_list_clear(Ptr)))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 2, 4])])
        .setup(|e, c| {
            world(e);
            let list = e.mem.alloc(8);
            simple_list_at(e, list, c.word(0));
            vec![list]
        })
        .run()
        .assert_same();
}

#[test]
fn fade_node_max_alpha() {
    Diff::new(entry!(0x00b4_df80, fade_node::max_alpha(Ptr) -> f32))
        .culling()
        .inputs(&[Input::Flag, Input::F32])
        .setup(|e, c| {
            world(e);
            e.mem
                .set_u32(0x011f_9134, if c.word(0) != 0 { CALLBACK } else { 0 });
            e.mem.set_u32(ANSWER + 4, c.f32(1).to_bits());
            vec![e.mem.alloc(0xe4)]
        })
        .run()
        .assert_same();
}

#[test]
fn fade_node_mark() {
    Diff::new(entry!(0x00b4_dfb0, fade_node::mark_fade_node(u32)))
        .culling()
        .inputs(&[Input::Flag, Input::Flag, Input::Of(&[0, 0x4000, 0x2_0000])])
        .setup(|e, c| {
            let vt = world(e);
            let node = e.mem.alloc(0xe4);
            e.mem.set_u32(node + 0x30, c.word(2));
            e.mem.set_u32(ANSWER, if c.word(1) != 0 { node } else { 0 });
            let object = if c.word(0) != 0 {
                let o = e.mem.alloc(0x10);
                e.mem.set_u32(o, vt);
                o
            } else {
                0
            };
            vec![object]
        })
        .run()
        .assert_same();
}

#[test]
fn fade_node_construct_and_create() {
    Diff::new(entry!(0x00b4_e150, fade_node::construct(Ptr) -> Ptr))
        .culling()
        .inputs(&[
            Input::Of(&[0, 0xcc]),
            Input::Of(&[ONE, 0x4580_0000, 0x7f80_0001]),
        ])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(0x0101_6970, c.word(1));
            let node = e.mem.alloc(0xe4);
            e.mem.write(node, &[c.word(0) as u8; 0xe4]);
            vec![node]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00b4_eaa0, fade_node::create() -> Ptr))
        .culling()
        .inputs(&[Input::Flag])
        .setup(|e, c| {
            world(e);
            if c.word(0) == 0 {
                e.register(0x00aa_13e0, |_, _| ret(0));
            }
            e.mem.set_u32(0x0101_6970, ONE);
            vec![]
        })
        .run()
        .assert_same();
}

#[test]
fn fade_node_destruct() {
    Diff::new(entry!(0x00b4_e1e0, fade_node::destruct(Ptr)))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 3]), Input::Of(&[0, 2])])
        .setup(|e, c| {
            world(e);
            let node = e.mem.alloc(0xe4);
            simple_list_at(e, node + 0xd4, c.word(0));
            simple_list_at(e, node + 0xdc, c.word(1));
            vec![node]
        })
        .run()
        .assert_same();
    Diff::new(entry!(
        0x00b4_ed40,
        fade_node::deleting_destruct(Ptr, u32) -> Ptr
    ))
    .culling()
    .inputs(&[Input::Of(&[0, 2]), Input::Of(&[0, 1, 2, 3])])
    .setup(|e, c| {
        world(e);
        let node = e.mem.alloc(0xe4);
        simple_list_at(e, node + 0xd4, c.word(0));
        vec![node, c.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn fade_node_static_setup_and_teardown() {
    // The old shared property: none, one with references left or its last; the name's allocation working
    // or not. (A failed property allocation writes through address 0x18 in the exe too; not reached.)
    Diff::new(entry!(0x00b4_e270, fade_node::init_sdm()))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 2]), Input::Flag])
        .setup(|e, c| {
            let vt = world(e);
            let old = match c.word(0) {
                0 => 0,
                n => {
                    let o = e.mem.alloc(0x1c);
                    e.mem.set_u32(o, vt);
                    e.mem.set_u32(o + 4, n);
                    o
                }
            };
            e.mem.set_u32(0x011f_9154, old);
            if c.word(1) == 0 {
                e.register(0x00aa_3e40, |_, _| ret(0));
            }
            vec![]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00b4_e380, fade_node::release_sdm()))
        .culling()
        .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2])])
        .setup(|e, c| {
            let vt = world(e);
            let alpha = match c.word(0) {
                0 => 0,
                n => {
                    let o = e.mem.alloc(0x1c);
                    e.mem.set_u32(o, vt);
                    e.mem.set_u32(o + 4, n);
                    o
                }
            };
            e.mem.set_u32(0x011f_9154, alpha);
            e.mem.set_u32(0x0109_b220, 0x0300_0108);
            let name = match c.word(1) {
                0 => 0,
                n => {
                    let name = e.mem.alloc(4);
                    let handle = if n == 1 {
                        0x0300_0108
                    } else {
                        let block = e.mem.alloc(0x10);
                        e.mem.set_u32(block, 2);
                        block + 8
                    };
                    e.mem.set_u32(name, handle);
                    name
                }
            };
            e.mem.set_u32(0x011f_913c, name);
            vec![]
        })
        .run()
        .assert_same();
}
