//! `BSCubeMapCamera`'s RTTI, destructor, constructor and face set-up (`engine_typed::shader::
//! cube_map_camera`, batch bs-029) against the translations.
//!
//! What stands in: `NiCamera`'s constructor and destructor, `NiFrustum`'s constructor (it writes a
//! recognisable frustum), the vector iterators, the CRT's `tan` (it answers its argument doubled),
//! `NiNew`, the accumulator's constructor and `LookAtWorldPoint`, each logging what it is handed; the
//! interlocked imports count, and the counted objects' slot 4 (their delete) logs.

use super::{ret, set, Native};
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_core::{entry, Engine};
use engine_typed::shader::{self, cube_map_camera};

const LOG: u32 = 0x0e00_0000;
const VT: u32 = 0x0e00_4000;
const DELETE: u32 = 0x00ff_7000;
const ONE: u32 = 0x3f80_0000;

fn log(e: &mut Engine, tag: u32, word: u32) {
    let n = e.mem.u32(LOG);
    if n >= 0x200 {
        return;
    }
    e.mem.set_u32(LOG + 4 + 8 * n, tag);
    e.mem.set_u32(LOG + 8 + 8 * n, word);
    e.mem.set_u32(LOG, n + 1);
}

fn logged<const TAG: u32>(e: &mut Engine, a: &[u32]) -> Ret {
    for (i, w) in a.iter().take(5).enumerate() {
        log(e, TAG | ((i as u32) << 8), *w);
    }
    ret(a.first().copied().unwrap_or(0))
}

fn world(e: &mut Engine) {
    e.map(LOG, 0x5000);
    e.map(0x0103_b000, 0x1000);
    e.map(0x0101_8000, 0x1000);
    e.map(0x011a_9000, 0x1000);
    e.register(0x00fd_f1c4, |e, a| {
        let n = e.mem.u32(a[0]).wrapping_sub(1);
        e.mem.set_u32(a[0], n);
        log(e, 0x40, a[0]);
        ret(n)
    });
    e.register(0x00fd_f1c0, |e, a| {
        let n = e.mem.u32(a[0]).wrapping_add(1);
        e.mem.set_u32(a[0], n);
        log(e, 0x41, a[0]);
        ret(n)
    });
    set(e, VT + 4, DELETE);
    e.register(DELETE, logged::<0x42>);
    for (addr, f) in [
        (
            0x00a7_12f0u32,
            logged::<1> as fn(&mut Engine, &[u32]) -> Ret,
        ),
        (0x00a6_fae0, logged::<2>),
        (0x00ec_782f, logged::<3>),
        (0x00ec_5fce, logged::<4>),
        (0x00b6_60d0, logged::<5>),
    ] {
        e.register(addr, f);
    }
    // The frustum's constructor: six recognisable words and its flag byte.
    e.register(0x00a7_1b70, |e, a| {
        for k in 0..6 {
            e.mem.set_u32(a[0] + 4 * k, 0x4100_0000 + k);
        }
        e.mem.set_u8(a[0] + 0x18, a[1] as u8);
        ret(a[0])
    });
    // `tan`: the double argument doubled.
    e.register(0x00ec_a5d0, |e, a| {
        let angle = f64::from_bits(u64::from(a[0]) | (u64::from(a[1]) << 32));
        log(e, 6, a[1]);
        Ret {
            st0: angle * 2.0,
            ..Ret::default()
        }
    });
    // `NiNew`: a block, or none when the log page's word says so.
    e.register(0x00aa_13e0, |e, a| {
        if e.mem.u32(LOG + 0x4ff0) != 0 {
            return ret(0);
        }
        ret(e.mem.alloc(a[0]))
    });
    // `LookAtWorldPoint`: the point and the up vector logged.
    e.register(0x00a7_01b0, |e, a| {
        for k in 0..3 {
            let p = e.mem.u32(a[1] + 4 * k);
            let u = e.mem.u32(a[2] + 4 * k);
            log(e, 7, p);
            log(e, 8, u);
        }
        log(e, 9, a[2]);
        ret(0)
    });
}

/// A counted object (vtable `VT`, count `count`), or none.
fn counted(e: &mut Engine, count: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    let o = e.mem.alloc(0x10);
    set(e, o, VT);
    set(e, o + 4, count);
    o
}

fn camera(e: &mut Engine) -> u32 {
    e.mem.alloc(0x140)
}

#[test]
fn cube_map_camera_rtti() {
    Diff::new(entry!(0x00bd_7610, cube_map_camera::rtti(Ptr) -> u32))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[Input::Word])
        .setup(|_, c| vec![c.word(0)])
        .run()
        .assert_same();
}

#[test]
fn cube_map_camera_destruct() {
    // Each member: none, one reference (deleted) or two (kept).
    Diff::new(entry!(0x00bd_74a0, cube_map_camera::destruct(Ptr)))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1, 2]),
        ])
        .setup(|e, c| {
            world(e);
            let cam = camera(e);
            for face in 0..6 {
                let o = counted(e, if face % 2 == 0 { c.word(0) } else { 1 });
                set(e, cam + 0x118 + 4 * face, o);
            }
            let o = counted(e, c.word(1));
            set(e, cam + 0x130, o);
            let o = counted(e, c.word(2));
            set(e, cam + 0x138, o);
            let o = counted(e, c.word(3));
            set(e, cam + 0x13c, o);
            vec![cam]
        })
        .run()
        .assert_same();
}

#[test]
fn cube_map_camera_construct() {
    // The half field of view (swept, NaN among them), the far distance, the allocation failing.
    Diff::new(entry!(
        0x00bd_8290,
        cube_map_camera::construct(Ptr, u32) -> Ptr
    ))
    .family(&shader::SHADER)
    .main_thread(0)
    .inputs(&[
        Input::Of(&[
            0x3fe9_21fb,
            0x0000_0000,
            0x8000_0000,
            0x7ff8_0000,
            0x7ff0_0000,
            0x47ef_ffff,
        ]),
        Input::Of(&[0x4500_0000, 0x7f80_0001, 0xff80_0000]),
        Input::Flag,
        Input::Word,
    ])
    .setup(|e, c| {
        world(e);
        set(e, 0x0103_b100, 0x5444_2d18);
        set(e, 0x0103_b104, c.word(0));
        set(e, 0x0101_8bfc, c.word(1));
        set(e, LOG + 0x4ff0, c.word(2));
        let cam = camera(e);
        // Leftovers below the pointers (the vector constructor, stood in, leaves those clear).
        for k in 0..0x45 {
            set(e, cam + 4 * k, 0xdead_0000 + k);
        }
        vec![cam, c.word(3)]
    })
    .run()
    .assert_same();
}

#[test]
fn cube_map_camera_setup_transformation() {
    // Every face and one past them; the position and the axes swept (NaNs and infinities among them).
    Diff::new(entry!(
        0x00bd_7200,
        cube_map_camera::setup_transformation(Ptr, u32)
    ))
    .family(&shader::SHADER)
    .main_thread(0)
    .inputs(&[
        Input::Of(&[0, 1, 2, 3, 4, 5, 6, 0xffff_ffff]),
        Input::F32Swept(ONE),
        Input::F32Swept(0x4000_0000),
        Input::F32Swept(0xbf80_0000),
    ])
    .float_sweep(48)
    .setup(|e, c| {
        world(e);
        let cam = camera(e);
        let (p, a, b) = (c.f32(1).to_bits(), c.f32(2).to_bits(), c.f32(3).to_bits());
        for (k, v) in [p, b, a].iter().enumerate() {
            set(e, cam + 0x8c + 4 * k as u32, *v);
        }
        for (axis, words) in [
            (0x011a_946cu32, [a, 0, ONE]),
            (0x011a_9478, [0, b, a]),
            (0x011a_9484, [b, ONE, p]),
        ] {
            for (k, v) in words.iter().enumerate() {
                set(e, axis + 4 * k as u32, *v);
            }
        }
        vec![cam, c.word(0)]
    })
    .run()
    .assert_same();
}
