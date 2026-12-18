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
use engine_core::typed::leaf;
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

/// A counted render target (0x40 bytes) whose +0x30 is the rendered texture the faces write.
fn render_target(e: &mut Engine, count: u32, rendered: u32) -> u32 {
    let o = e.mem.alloc(0x40);
    set(e, o, VT);
    set(e, o + 4, count);
    set(e, o + 0x30, rendered);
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

/// The renderer (`011f9508`), its vtable and the accumulator's two slots.
const RENDERER: u32 = 0x0e00_4800;
const RENDERER_VT: u32 = 0x0e00_4c00;
const FILL_COLOUR: u32 = 0x00ff_7010;

/// What the accumulation and the face renderers reach, each logging what it is handed: the culler,
/// the update, the object's accumulation, the targets, the list set-up, the scene's accumulation and
/// finish, the culling process, the render states, the image-space parameter and render, the
/// renderer's slots (its slot +0xb4 fills the colour), the accumulator's slots, `sin` and `cos`.
fn faces_world(e: &mut Engine, mode: u32) {
    world(e);
    for page in [
        0x011f_9000u32,
        0x011f_f000,
        0x0103_0000,
        0x0101_f000,
        0x0101_7000,
    ] {
        e.map(page, 0x1000);
    }
    for (k, addr) in (0x10u32..).zip([
        0x00a6_9400u32,
        0x00a6_94a0,
        0x00a6_93e0,
        0x00a5_9c60,
        0x00b9_d020,
        0x00b6_b8d0,
        0x00b6_b790,
        0x00b7_1360,
        0x00b6_bee0,
        0x00b6_c0d0,
        0x004a_0f60,
        0x004a_0fd0,
        0x00b9_7fa0,
        0x00b9_7ff0,
        0x00b8_a9e0,
        0x00b8_ab10,
        0x00b8_a760,
        0x00b8_a8e0,
        0x00b9_75f0,
    ]) {
        e.register_double(addr, move |e, a| {
            for w in a.iter().take(7) {
                log(e, k, *w);
            }
            ret(a.first().copied().unwrap_or(0))
        });
    }
    // `StopOffscreen`: a group from the target.
    e.register(0x00b6_b260, |e, a| {
        log(e, 0x30, a[0]);
        ret(a[0] ^ 0x5a5a)
    });
    // `sin` and `cos`: the double argument halved, and plus one.
    for (k, addr, half) in [(0x31u32, 0x00ec_a0a0u32, true), (0x32, 0x00ec_9f70, false)] {
        e.register_double(addr, move |e, a| {
            let angle = f64::from_bits(u64::from(a[0]) | (u64::from(a[1]) << 32));
            log(e, k, a[1]);
            Ret {
                st0: if half { angle * 0.5 } else { angle + 1.0 },
                ..Ret::default()
            }
        });
    }
    for (slot, k) in [(0xb4u32, 0x33u32), (0xac, 0x34), (0x18c, 0x35)] {
        let f = FILL_COLOUR + slot;
        set(e, RENDERER_VT + slot, f);
        e.register_double(f, move |e, a| {
            for w in a.iter().take(7) {
                log(e, k, *w);
            }
            if k == 0x33 {
                for j in 0..4 {
                    e.mem.set_u32(a[1] + 4 * j, 0x3e00_0000 + j);
                }
            }
            ret(0)
        });
    }
    for (slot, k) in [(0x8cu32, 0x36u32), (0x90, 0x37)] {
        let f = FILL_COLOUR + 0x200 + slot;
        set(e, VT + slot, f);
        e.register_double(f, move |e, a| {
            for w in a.iter().take(3) {
                log(e, k, *w);
            }
            ret(0)
        });
    }
    set(e, RENDERER, RENDERER_VT);
    set(e, RENDERER + 0x200, mode);
    set(e, 0x011f_9508, RENDERER);
    set(e, 0x011f_91ac, 0x0bad_91ac);
    set(e, 0x011f_9520, 0x0bad_9520);
    set(e, 0x011f_f9f0, 3);
    set(e, 0x0101_7a3c, 0x7f80_0001);
    for (k, v) in (0u32..).zip([0x4000_0000u32, 0x3f80_0000, 0x3f00_0000, 0xbf80_0000]) {
        set(e, 0x011a_9bd0 + 4 * k, v);
    }
    // 3 pi / 2, pi / 2, pi.
    for (addr, angle) in [
        (0x0103_0f30u32, 3.0 * std::f64::consts::FRAC_PI_2),
        (0x0103_0f38, std::f64::consts::FRAC_PI_2),
        (0x0101_ff40, std::f64::consts::PI),
    ] {
        let bits = angle.to_bits();
        set(e, addr, bits as u32);
        set(e, addr + 4, (bits >> 32) as u32);
    }
}

/// A camera for the face renderers: its rotation columns (`column` in the middle, a signalling NaN
/// among them), a rendered texture with six counted face textures, the list (its face mask, a counted
/// texture), the scene (or none) and the accumulator (its count, its +0x19c).
fn faces_camera(e: &mut Engine, column: u32, mask: u32, scene: bool, count: u32, word: u32) -> u32 {
    let cam = camera(e);
    for k in 0..9u32 {
        let v = match k {
            4 => column,
            7 => 0x7f80_0001,
            _ => 0x3f80_0000 + k,
        };
        set(e, cam + 0x68 + 4 * k, v);
    }
    let rendered = e.mem.alloc(0x70);
    for face in 0..6u32 {
        let o = counted(e, 1 + face % 2);
        set(e, rendered + 0x4c + 4 * face, o);
    }
    let held = counted(e, 2);
    set(e, rendered + 0x30, held);
    let target = render_target(e, 3, rendered);
    set(e, cam + 0x130, target);
    let list = e.mem.alloc(0x120);
    e.mem.set_u16(list + 0x110, mask as u16);
    // The list's texture, which mode 7 makes the camera's target: it renders into the same texture.
    let texture = render_target(e, 1, rendered);
    set(e, list + 0x10c, texture);
    set(e, cam + 0x134, list);
    let scene = if scene { e.mem.alloc(0x10) } else { 0 };
    set(e, cam + 0x138, scene);
    let accumulator = e.mem.alloc(0x1a0);
    set(e, accumulator, VT);
    set(e, accumulator + 4, count);
    set(e, accumulator + 0x19c, word);
    set(e, cam + 0x13c, accumulator);
    cam
}

#[test]
fn cube_map_camera_accumulate() {
    // No object or one; the renderer's mode and byte; the accumulator's count; a column swept.
    Diff::new(entry!(0x00bd_7620, cube_map_camera::accumulate(Ptr, u32)))
        .family(&leaf::LEAVES)
        .goes_by_address(&[0x00bd_7200, 0x00bd_7620])
        .main_thread(0)
        .inputs(&[
            Input::Flag,
            Input::Of(&[0, 1, 2, 3]),
            Input::Flag,
            Input::Of(&[0, 1, 2]),
            Input::Of(&[ONE, 0x7f80_0001, 0xffc0_0000]),
        ])
        .setup(|e, c| {
            faces_world(e, c.word(1));
            e.mem.set_u8(RENDERER + 0x208, u8::from(c.word(2) != 0));
            let cam = faces_camera(e, c.word(4), 0, true, c.word(3), 0);
            let object = if c.word(0) != 0 { e.mem.alloc(0x10) } else { 0 };
            vec![cam, object]
        })
        .run()
        .assert_same();
}

#[test]
fn cube_map_camera_render_faces() {
    // The mode (7 or another), the face mask, a scene or none, the accumulator's count.
    Diff::new(entry!(0x00bd_77c0, cube_map_camera::render_faces(Ptr)))
        .family(&leaf::LEAVES)
        .goes_by_address(&[0x00bd_7200, 0x00bd_7620])
        .main_thread(0)
        .inputs(&[
            Input::Of(&[0, 7]),
            Input::Of(&[0, 0x15, 0x3f]),
            Input::Flag,
            Input::Of(&[1, 2]),
        ])
        .setup(|e, c| {
            faces_world(e, 0);
            set(e, 0x011f_91b8, c.word(0));
            let cam = faces_camera(e, ONE, c.word(1), c.word(2) != 0, c.word(3), 0);
            vec![cam]
        })
        .run()
        .assert_same();
}

#[test]
fn cube_map_camera_render_faces_image_space() {
    // All faces or one (and one past them); the accumulator's +0x19c (7 or not), the mode word, a scene
    // or none, the accumulator's count.
    Diff::new(entry!(
        0x00bd_7bb0,
        cube_map_camera::render_faces_image_space(Ptr, u32)
    ))
    .family(&leaf::LEAVES)
    .goes_by_address(&[0x00bd_7200, 0x00bd_7620])
    .main_thread(0)
    .inputs(&[
        Input::Of(&[0xffff_ffff, 0, 3, 4, 5, 6]),
        Input::Of(&[0, 7]),
        Input::Of(&[0, 7]),
        Input::Flag,
        Input::Of(&[1, 2]),
    ])
    .setup(|e, c| {
        faces_world(e, 0);
        set(e, 0x011f_91b8, c.word(2));
        let cam = faces_camera(e, ONE, 0x22, c.word(3) != 0, c.word(4), c.word(1));
        vec![cam, c.word(0)]
    })
    .run()
    .assert_same();
}
