//! The batch renderer's construction, destruction and alpha grouping (`engine_typed::shader::batch`,
//! batch bs-029) against the translations: the 16-bit list's push-front, the alpha-group list's and the
//! pass group's constructors and destructors, a persistent list's deleting destructor, the geometry
//! group's constructor and destructor, the `BSBatchRenderer` constructor, `GetRTTI` and destructor, and
//! `StartGroupingAlphas` and `StopGroupingAlphas`.
//!
//! What stands in, on top of the world's: `NiObject`'s constructor and destructor, the instance
//! renderer's, the map's bucket allocation and destructor, the alpha-group list's removal and a batch
//! renderer's deleting destructor (its vtable's slot 0): each answers or allocates and leaves its mark
//! in the call log. The vector iterators, the persistent list's constructor and destructor and
//! `RemoveAll` run (translated on both sides, or the family's own where it holds them).

use super::{list_at, ret, set, world, Common, Native, HALF, ONE, TWO, VT_FN};
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_core::{entry, Engine};
use engine_typed::shader::batch;

const OBJECT_CONSTRUCTOR: u32 = 0x00a5_d3a0;
const OBJECT_DESTRUCTOR: u32 = 0x00a5_d3d0;
const ALLOCATE_BUCKETS: u32 = 0x00aa_1070;
const MAP_DESTRUCTOR: u32 = 0x006e_2150;
const INSTANCE_RENDERER_CONSTRUCTOR: u32 = 0x00bd_9120;
const INSTANCE_RENDERER_DESTRUCTOR: u32 = 0x00bd_9150;
const ALPHA_LIST_REMOVE: u32 = 0x00e7_db70;

/// The stand-ins these tests add: the constructors answer `this`, the bucket allocation a zeroed block,
/// the rest 0; a batch renderer's slot 0 (its deleting destructor) answers 0.
fn lifecycle_stand_ins(e: &mut Engine) {
    for addr in [OBJECT_CONSTRUCTOR, INSTANCE_RENDERER_CONSTRUCTOR] {
        e.register(addr, |_, a| ret(a[0]));
    }
    for addr in [
        OBJECT_DESTRUCTOR,
        MAP_DESTRUCTOR,
        INSTANCE_RENDERER_DESTRUCTOR,
        ALPHA_LIST_REMOVE,
    ] {
        e.register(addr, |_, _| ret(0));
    }
    e.register(ALLOCATE_BUCKETS, |e, a| ret(e.mem.alloc(a[0].max(4))));
    e.register(VT_FN, |_, _| ret(0));
}

/// An alpha-group list (head, tail, count) at `at` holding geometry groups at these distances.
fn alpha_list_at(e: &mut Engine, at: u32, distances: &[u32]) {
    set(e, at, 0);
    let mut prev = 0;
    for distance in distances {
        let group = e.mem.alloc(0x24);
        set(e, group + 0x20, *distance);
        let node = e.mem.alloc(0xc);
        set(e, node + 4, prev);
        set(e, node + 8, group);
        if prev != 0 {
            set(e, prev, node);
        } else {
            set(e, at, node);
        }
        prev = node;
    }
    set(e, at + 4, prev);
    set(e, at + 8, distances.len() as u32);
}

#[test]
fn active_insert_first() {
    Diff::new(entry!(0x00b9_8e20, batch::active_insert_first(Ptr<_>, u32)))
        .common()
        .inputs(&[
            Input::Of(&[0, 7]),
            Input::Of(&[0, 9, 0x1_0009]),
            Input::Of(&[0, 1]),
        ])
        .translation_calls_plainly(&[])
        .float_sweep(0)
        .setup(|e, c| {
            let _ = world(e);
            let head = e.mem.alloc(8);
            e.mem.set_u16(head, c.word(0) as u16);
            if c.word(2) != 0 {
                let next = e.mem.alloc(8);
                e.mem.set_u16(next, 3);
                set(e, head + 4, next);
            }
            let item = e.mem.alloc(4);
            set(e, item, c.word(1));
            vec![head, item]
        })
        .run()
        .assert_same();
}

#[test]
fn alpha_list_construct_and_destruct() {
    Diff::new(entry!(
        0x00b9_98e0,
        batch::alpha_list_construct(Ptr<_>) -> u32
    ))
    .common()
    .inputs(&[Input::Word])
    .translation_calls_plainly(&[])
    .float_sweep(0)
    .setup(|e, c| {
        let list = e.mem.alloc(0x10);
        for i in 0..4 {
            set(e, list + 4 * i, c.word(0) ^ i);
        }
        vec![list]
    })
    .run()
    .assert_same();
    Diff::new(entry!(0x00b9_98f0, batch::alpha_list_destruct(Ptr<_>)))
        .common()
        .inputs(&[Input::Of(&[0, 1, 3])])
        .translation_calls_plainly(&[])
        .float_sweep(0)
        .setup(|e, c| {
            let _ = world(e);
            let list = e.mem.alloc(0xc);
            let distances = [ONE, HALF, TWO];
            alpha_list_at(e, list, &distances[..c.word(0) as usize]);
            vec![list]
        })
        .run()
        .assert_same();
}

#[test]
fn pass_group_construct_and_destruct() {
    Diff::new(entry!(
        0x00b9_a530,
        batch::pass_group_construct(Ptr<_>) -> Ptr<_>
    ))
    .common()
    .inputs(&[Input::Of(&[0, 0xcc])])
    .translation_calls_plainly(&[])
    .float_sweep(0)
    .setup(|e, c| {
        let _ = world(e);
        let group = e.mem.alloc(0x68);
        e.mem.write(group, &[c.word(0) as u8; 0x68]);
        vec![group]
    })
    .run()
    .assert_same();
    Diff::new(entry!(
        0x00b9_9bb0,
        batch::pass_group_destruct(Ptr<_>) -> u32
    ))
    .common()
    .inputs(&[Input::Of(&[0, 1, 2])])
    .translation_calls_plainly(&[])
    .float_sweep(0)
    .setup(|e, c| {
        let w = world(e);
        vec![e.mem.u32(w.br + 8) + 0x68 * c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn persistent_list_delete() {
    Diff::new(entry!(
        0x00b9_9b70,
        batch::persistent_list_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .common()
    .inputs(&[Input::Of(&[0, 1, 2, 3]), Input::Of(&[0, 1, 2, 3])])
    .translation_calls_plainly(&[])
    .float_sweep(0)
    .setup(|e, c| {
        let w = world(e);
        let element = e.mem.alloc(0x14);
        list_at(e, element, &w.passes[..c.word(0) as usize]);
        if c.word(0) == 3 {
            // No spare chain.
            set(e, element + 0xc, 0);
        }
        vec![element, c.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn holder_construct_and_destruct() {
    Diff::new(entry!(
        0x00b9_a560,
        batch::holder_construct(Ptr<_>, u32) -> Ptr<_>
    ))
    .common()
    .inputs(&[Input::Of(&[0, 0xcc]), Input::Of(&[1, 4, 6, 0x2f7])])
    .translation_calls_plainly(&[])
    .float_sweep(0)
    .setup(|e, c| {
        let _ = world(e);
        let group = e.mem.alloc(0x24);
        e.mem.write(group, &[c.word(0) as u8; 0x24]);
        vec![group, c.word(1)]
    })
    .run()
    .assert_same();
    Diff::new(entry!(0x00b9_a410, batch::holder_destruct(Ptr<_>)))
        .common()
        .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1])])
        .translation_calls_plainly(&[])
        .float_sweep(0)
        .setup(|e, c| {
            let w = world(e);
            lifecycle_stand_ins(e);
            let holder = w.holders[c.word(0) as usize];
            if c.word(1) != 0 {
                set(e, holder + 8, 0);
            }
            vec![holder]
        })
        .run()
        .assert_same();
}

#[test]
fn renderer_construct() {
    Diff::new(entry!(
        0x00b9_a5b0,
        batch::renderer_construct(Ptr<_>, u32, i32) -> Ptr<_>
    ))
    .common()
    .inputs(&[Input::Of(&[0, 1, 3]), Input::Of(&[99, 100, 101, 5])])
    .translation_calls_plainly(&[])
    .float_sweep(0)
    .setup(|e, c| {
        let _ = world(e);
        lifecycle_stand_ins(e);
        let tls = e.tls();
        set(e, tls + 0x2b4, 0x1234);
        let renderer = e.mem.alloc(0x98);
        vec![renderer, c.word(0), c.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn renderer_rtti() {
    Diff::new(entry!(0x00b9_aa70, batch::renderer_rtti(Ptr<_>) -> u32))
        .common()
        .inputs(&[Input::Word])
        .translation_calls_plainly(&[])
        .float_sweep(0)
        .run()
        .assert_same();
}

#[test]
fn renderer_destruct() {
    Diff::new(entry!(0x00b9_aa80, batch::renderer_destruct(Ptr<_>)))
        .common()
        .inputs(&[Input::Flag, Input::Flag, Input::Flag])
        .translation_calls_plainly(&[0x00b9_9bc0])
        .float_sweep(0)
        .setup(|e, c| {
            let w = world(e);
            lifecycle_stand_ins(e);
            let br = w.br;
            // A holder whose own batch renderer is this one reaches its slot 0 through the vtable the
            // destructor has just stored (`010b7dc8`): a deleting destructor answering 0.
            e.map(0x010b_7000, 0x1000);
            set(e, 0x010b_7dc8, 0x00ff_7f00);
            e.register(0x00ff_7f00, |_, _| ret(0));
            // The four pass groups after their count word, or none (and then no map entries naming
            // them).
            if c.word(0) == 0 {
                set(e, br + 8, 0);
                set(e, br + 0x10, 0);
            } else {
                let block = e.mem.alloc(4 + 0x68 * 4);
                set(e, block, 4);
                list_at(e, block + 4, &w.passes[..2]);
                set(e, block + 4 + 0x64, 2);
                set(e, br + 8, block + 4);
                set(e, br + 0x1c, 4);
            }
            let instance = if c.word(1) != 0 { e.mem.alloc(4) } else { 0 };
            set(e, br + 0x28, instance);
            // The fifteen geometry group slots: some holders, some empty.
            for (i, slot) in (0x3cu32..=0x74).step_by(4).enumerate() {
                let holder = if c.word(2) != 0 && i % 3 == 1 {
                    0
                } else {
                    w.holders[i % 13]
                };
                set(e, br + slot, holder);
            }
            // The two alpha-group lists, after the slots.
            alpha_list_at(e, br + 0x78, &[ONE]);
            alpha_list_at(e, br + 0x84, &[]);
            vec![br]
        })
        .run()
        .assert_same();
}

#[test]
fn start_grouping_alphas() {
    Diff::new(entry!(
        0x00b9_ac80,
        batch::start_grouping_alphas(Ptr<_>, Ptr<_>, u8, Ptr<_>, u8)
    ))
    .common()
    .main_thread(0)
    .inputs(&[
        Input::F32Swept(ONE),
        Input::F32Swept(HALF),
        Input::F32Swept(TWO),
        Input::F32Swept(HALF),
        Input::Of(&[0, 1, 0x100]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1]),
    ])
    .translation_calls_plainly(&[0x00b9_9bc0])
    .float_sweep(64)
    .setup(|e, c| {
        let w = world(e);
        lifecycle_stand_ins(e);
        let br = w.br;
        let point = e.mem.alloc(0x10);
        for i in 0..4 {
            set(e, point + 4 * i as u32, c.f32(i).to_bits());
        }
        // The grouping level: 0, or already grouping.
        set(e, br + 0x34, c.word(7));
        // The alpha-group lists: none, one near group, or a far and a near one.
        let distances: &[u32] = match c.word(6) {
            0 => &[],
            1 => &[0x3dcc_cccd],
            _ => &[0x4120_0000, 0xbf80_0000],
        };
        alpha_list_at(e, br + 0x78, distances);
        alpha_list_at(e, br + 0x84, &distances[..distances.len().min(1)]);
        let camera = if c.word(5) != 0 { w.camera } else { 0 };
        vec![br, point, c.word(4), camera, c.word(8)]
    })
    .run()
    .assert_same();
}

#[test]
fn stop_grouping_alphas() {
    Diff::new(entry!(0x00b9_aec0, batch::stop_grouping_alphas(Ptr<_>)))
        .common()
        .inputs(&[
            Input::Of(&[0, 1, 2, 0xffff_ffff]),
            Input::Of(&[0, 1]),
            Input::Of(&[0, 1]),
        ])
        .translation_calls_plainly(&[])
        .float_sweep(0)
        .setup(|e, c| {
            let w = world(e);
            lifecycle_stand_ins(e);
            let br = w.br;
            set(e, br + 0x34, c.word(0));
            e.mem.set_u8(br + 0x38, 1);
            alpha_list_at(e, br + 0x78, &[ONE]);
            alpha_list_at(e, br + 0x84, &[HALF]);
            // The two current groups: holding passes (16-bit +2) or not.
            for (k, slot) in [0x90u32, 0x94].iter().enumerate() {
                let group = e.mem.alloc(0x24);
                set(e, group + 0xc, 0x010b_7dc0);
                e.mem.set_u16(group + 2, c.word(1 + k) as u16);
                set(e, br + slot, group);
            }
            vec![br]
        })
        .run()
        .assert_same();
}
