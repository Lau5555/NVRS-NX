//! The differential test of `BSOrderedNode` (`engine_typed::culling::ordered_node`, batch bs-029)
//! against its translations: `OnVisible`, `CopyMembers`, `CreateClone`, `LoadBinary` and `SaveBinary`.
//!
//! What stands in: the accumulator's alpha grouping, the transform's point mapping, the `NiNode` copy,
//! load and save, `NiSphere`'s load and save, the constructor, `NiNew` and the stream files' read and
//! write functions, each logging what it is handed into memory. `NiNode::OnVisible` runs (the culling
//! family's), over a node without a world bound or children, so it returns at once on both sides.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::culling::{self, ordered_node};

const LOG: u32 = 0x0300_0000;
const READ_FN: u32 = 0x00ff_6000;
const WRITE_FN: u32 = 0x00ff_6004;
const ONE: u32 = 0x3f80_0000;

fn ret(eax: u32) -> Ret {
    Ret {
        eax,
        ..Ret::default()
    }
}

fn log(e: &mut Engine, tag: u32, word: u32) {
    let n = e.mem.u32(LOG);
    if n >= 0x300 {
        return;
    }
    e.mem.set_u32(LOG + 4 + 8 * n, tag);
    e.mem.set_u32(LOG + 8 + 8 * n, word);
    e.mem.set_u32(LOG, n + 1);
}

fn logged<const TAG: u32>(e: &mut Engine, a: &[u32]) -> Ret {
    for (i, w) in a.iter().enumerate() {
        log(e, TAG | ((i as u32) << 16), *w);
    }
    ret(e.mem.u32(LOG + 0x1f00 + 4 * (TAG & 0x3f)))
}

/// The stand-ins and the statics' pages.
fn world(e: &mut Engine) {
    e.map(LOG, 0x2000);
    e.map(0x011f_4000, 0x1000);
    for (addr, f) in [
        (
            0x00b6_3500u32,
            logged::<1> as fn(&mut Engine, &[u32]) -> Ret,
        ),
        (0x00b6_3090, logged::<2>),
        (0x00c5_fb60, logged::<3>),
        (0x00a5_dd40, logged::<4>),
        (0x00a6_9ac0, logged::<5>),
        (0x00a5_e880, logged::<6>),
        (0x00eb_5410, logged::<7>),
    ] {
        e.register(addr, f);
    }
    // The transform's point mapping (`thiscall(transform, out, point)`): the point plus the
    // transform's first three words, into `out`.
    e.register(0x0052_4c40, |e, a| {
        for k in 0..3 {
            let p = f32::from_bits(e.mem.u32(a[2] + 4 * k));
            let t = f32::from_bits(e.mem.u32(a[0] + 4 * k));
            e.mem.set_u32(a[1] + 4 * k, (p + t).to_bits());
        }
        ret(a[1])
    });
    // The constructor answers the block; `NiNew` a fresh one.
    e.register(0x00bc_2bd0, |_, a| ret(a[0]));
    e.register(0x00aa_13e0, |e, a| ret(e.mem.alloc(a[0].max(4))));
    // The files' read and write: the byte moved, the count word logged, the answer from the log page.
    e.register(READ_FN, |e, a| {
        log(e, 0x100, e.mem.u32(a[3]));
        e.mem.set_u8(a[1], 0x5a);
        ret(e.mem.u32(LOG + 0x1ff0))
    });
    e.register(WRITE_FN, |e, a| {
        log(e, 0x200, u32::from(e.mem.u8(a[1])));
        log(e, 0x201, e.mem.u32(a[3]));
        ret(e.mem.u32(LOG + 0x1ff0))
    });
}

/// An ordered node: the static bound (centre, radius), its flag byte, the world transform and scale.
fn node(e: &mut Engine, flag: u32, radius: u32, scale: u32) -> u32 {
    let n = e.mem.alloc(0xc0);
    for (k, v) in [ONE, 0x4000_0000, 0x4040_0000].iter().enumerate() {
        e.mem.set_u32(n + 0x68 + 4 * k as u32, *v);
        e.mem.set_u32(n + 0xac + 4 * k as u32, *v ^ 0x0080_0000);
    }
    e.mem.set_u32(n + 0xb8, radius);
    e.mem.set_u32(n + 0x98, scale);
    e.mem.set_u8(n + 0xbc, flag as u8);
    n
}

trait Culling {
    fn culling(self) -> Diff;
}

impl Culling for Diff {
    fn culling(self) -> Diff {
        self.family(&culling::CULLING).allow_nan_payloads()
    }
}

#[test]
fn ordered_node_on_visible() {
    // The flag (the static bound or the node's world bound); the world bound set or not (the default
    // bound); the radius and the world scale swept.
    Diff::new(entry!(0x00bc_2d70, ordered_node::on_visible(Ptr, u32)))
        .culling()
        .local_at(0x00b6_3500, 1, 0x10)
        .local_at(0x0052_4c40, 1, 0xc)
        .inputs(&[
            Input::Flag,
            Input::Flag,
            Input::F32Swept(0x4120_0000),
            Input::F32Swept(ONE),
        ])
        .float_sweep(64)
        .setup(|e, c| {
            world(e);
            let n = node(e, c.word(0), c.f32(2).to_bits(), c.f32(3).to_bits());
            if c.word(1) != 0 {
                // A world bound of radius 0: `NiNode::OnVisible` stops there.
                let bound = e.mem.alloc(0x10);
                e.mem.set_u32(n + 0x20, bound);
            }
            let culler = e.mem.alloc(0xd0);
            e.mem.set_u32(culler + 0xc4, 0x0a00_0000);
            vec![n, culler]
        })
        .run()
        .assert_same();
}

#[test]
fn ordered_node_copy_and_clone() {
    Diff::new(entry!(
        0x00bc_2c50,
        ordered_node::copy_members(Ptr, u32, u32)
    ))
    .culling()
    .inputs(&[Input::Flag, Input::Of(&[ONE, 0x7f80_0001, 0xff80_0000])])
    .setup(|e, c| {
        world(e);
        let n = node(e, c.word(0), c.word(1), ONE);
        let copy = e.mem.alloc(0xc0);
        vec![n, copy, 0x0b00_0000]
    })
    .run()
    .assert_same();
    Diff::new(entry!(
        0x00bc_2e00,
        ordered_node::create_clone(Ptr, u32) -> u32
    ))
    .culling()
    .inputs(&[Input::Flag])
    .setup(|e, c| {
        world(e);
        let n = node(e, c.word(0), 0x4120_0000, ONE);
        vec![n, 0x0b00_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn ordered_node_load_and_save() {
    // The stream version (at, below and above 0x17); the file's answer.
    Diff::new(entry!(0x00bc_2e80, ordered_node::load_binary(Ptr, Ptr)))
        .culling()
        .local_at(READ_FN, 3, 4)
        .inputs(&[Input::Of(&[0x17, 0, 0x18, 0x1400_0000]), Input::Of(&[1, 0])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(LOG + 0x1ff0, c.word(1));
            let n = node(e, 0, ONE, ONE);
            let file = e.mem.alloc(0x10);
            e.mem.set_u32(file + 4, 0x40);
            e.mem.set_u32(file + 8, READ_FN);
            let stream = e.mem.alloc(0x260);
            e.mem.set_u32(stream + 4, c.word(0));
            e.mem.set_u32(stream + 0x24c, file);
            vec![n, stream]
        })
        .run()
        .assert_same();
    Diff::new(entry!(0x00bc_2ee0, ordered_node::save_binary(Ptr, u32)))
        .culling()
        .local_at(WRITE_FN, 3, 4)
        .inputs(&[Input::Flag, Input::Of(&[1, 0])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(LOG + 0x1ff0, c.word(1));
            let n = node(e, c.word(0), ONE, ONE);
            let file = e.mem.alloc(0x10);
            e.mem.set_u32(file + 4, 0x40);
            e.mem.set_u32(file + 0xc, WRITE_FN);
            let stream = e.mem.alloc(0x260);
            e.mem.set_u32(stream + 0x250, file);
            vec![n, stream]
        })
        .run()
        .assert_same();
}
