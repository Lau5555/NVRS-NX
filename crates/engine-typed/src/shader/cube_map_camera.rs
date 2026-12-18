//! `BSCubeMapCamera` (batch bs-029): the `NiCamera` the shadow scene lights turn to each of a cube's
//! six faces. Its constructor, destructor, RTTI and face set-up.
//!
//! **Floats.** Main thread only (the shadow scene lights' set-up): plain `f32`. The face set-up adds
//! or subtracts one stored float from another and negates, each rounded to `float` once, as the exe;
//! the constructor rounds the CRT's `tan` to `float` and negates it. The far distance goes through the
//! x87 stack (quiet).

use super::bs_shader::{clear_pointer, release_reference};
use engine_core::ptr::Ptr;
use engine_core::x87::x87_quiet_bits;
use engine_core::{args, Engine};

/// The vtable (`010bc470`), what slot 2 answers (`012023e8`).
const VTABLE: u32 = 0x010b_c470;
const RTTI: u32 = 0x0120_23e8;
/// `NiCamera`'s constructor and destructor, `NiFrustum`'s constructor (one word: orthographic), the
/// compiler's vector constructor and destructor iterators with the `NiPointer` element's, the CRT's
/// `tan`, `NiNew`, `BSShaderAccumulator`'s constructor, `InterlockedIncrement` and
/// `NiCamera::LookAtWorldPoint` (the point, the up vector).
const CAMERA_CONSTRUCT: u32 = 0x00a7_12f0;
const CAMERA_DESTRUCT: u32 = 0x00a6_fae0;
const FRUSTUM_CONSTRUCT: u32 = 0x00a7_1b70;
const VECTOR_CONSTRUCT: u32 = 0x00ec_782f;
const VECTOR_DESTRUCT: u32 = 0x00ec_5fce;
const POINTER_CONSTRUCT: u32 = 0x00b5_4620;
const POINTER_DESTRUCT: u32 = 0x0045_cec0;
const TAN: u32 = 0x00ec_a5d0;
const NI_NEW: u32 = 0x00aa_13e0;
const ACCUMULATOR_CONSTRUCT: u32 = 0x00b6_60d0;
const INTERLOCKED_INCREMENT: u32 = 0x00fd_f1c0;
const LOOK_AT_WORLD_POINT: u32 = 0x00a7_01b0;
/// The half field of view (a `double`), the far distance (a `float`), the cube's three axes.
const HALF_FIELD_OF_VIEW: u32 = 0x0103_b100;
const FAR_DISTANCE: u32 = 0x0101_8bfc;
const AXIS_A: u32 = 0x011a_946c;
const AXIS_B: u32 = 0x011a_9478;
const AXIS_C: u32 = 0x011a_9484;
/// The six faces' `NiPointer`s, the constructor's word, the pointers +0x130 and +0x138, the
/// accumulator, the camera's position and view frustum.
const FACES: u32 = 0x118;
const OWNER: u32 = 0x114;
const POINTER_130: u32 = 0x130;
const POINTER_138: u32 = 0x138;
const ACCUMULATOR: u32 = 0x13c;
const POSITION: u32 = 0x8c;
const VIEW_FRUSTUM: u32 = 0xdc;

/// An `NiPointer` member released, not cleared.
fn release_member(e: &mut Engine, member: u32) {
    let object = e.mem.u32(member);
    if object != 0 {
        release_reference(e, object);
    }
}

fn float(e: &Engine, addr: u32) -> f32 {
    f32::from_bits(e.mem.u32(addr))
}

// Typed from 00bd7610
/// Slot 2 of `BSCubeMapCamera`'s vtable, `thiscall` without reading `this`: the address `012023e8`.
pub fn rtti(_e: &mut Engine, _this: Ptr) -> u32 {
    RTTI
}

// Typed from 00bd74a0
/// `BSCubeMapCamera`'s destructor, `thiscall`: the vtable, the six faces, +0x130 and the accumulator
/// released and cleared, then the members' destructors (the accumulator, +0x138, +0x130), the faces'
/// vector destructor and `NiCamera`'s.
pub fn destruct(e: &mut Engine, this: Ptr) {
    let base = this.addr();
    e.mem.set_u32(base, VTABLE);
    for face in 0..6 {
        clear_pointer(e, base + FACES + 4 * face);
    }
    clear_pointer(e, base + POINTER_130);
    clear_pointer(e, base + ACCUMULATOR);
    release_member(e, base + ACCUMULATOR);
    release_member(e, base + POINTER_138);
    release_member(e, base + POINTER_130);
    e.call(
        VECTOR_DESTRUCT,
        &args![base + FACES, 4u32, 6u32, POINTER_DESTRUCT],
    );
    e.call(CAMERA_DESTRUCT, &args![this]);
}

// Typed from 00bd8290
/// `BSCubeMapCamera::BSCubeMapCamera`, `thiscall(camera, owner)`: `NiCamera`'s constructor, the faces'
/// pointers, the vtable, the pointers cleared and `owner` kept; a default frustum with left and bottom
/// `-tan`, right and top `tan` of the half field of view, near 1 and far the far distance; a new
/// accumulator (0x280 bytes, `(0x63, 1, 0x2f7)`, none when the allocation fails) held at +0x13c.
/// Returns `this`.
pub fn construct(e: &mut Engine, this: Ptr, owner: u32) -> Ptr {
    let base = this.addr();
    e.call(CAMERA_CONSTRUCT, &args![this]);
    e.mem.set_u32(base, VTABLE);
    e.call(
        VECTOR_CONSTRUCT,
        &args![
            base + FACES,
            4u32,
            6u32,
            POINTER_CONSTRUCT,
            POINTER_DESTRUCT
        ],
    );
    e.mem.set_u32(base + POINTER_130, 0);
    e.mem.set_u32(base + POINTER_138, 0);
    e.mem.set_u32(base + ACCUMULATOR, 0);
    e.mem.set_u32(base + OWNER, owner);
    for face in 0..6 {
        clear_pointer(e, base + FACES + 4 * face);
    }
    clear_pointer(e, base + POINTER_130);
    clear_pointer(e, base + POINTER_138);
    e.with_stack(0x1c, |e, frustum| {
        e.call(FRUSTUM_CONSTRUCT, &args![frustum, 0u32]);
        let angle = f64::from_bits(e.global::<u64>(HALF_FIELD_OF_VIEW));
        let tangent = e.call(TAN, &args![angle]).f64() as f32;
        let f = frustum.addr();
        let negative = x87_quiet_bits((-tangent).to_bits());
        let tangent = x87_quiet_bits(tangent.to_bits());
        e.mem.set_u32(f, negative);
        e.mem.set_u32(f + 4, tangent);
        e.mem.set_u32(f + 8, tangent);
        e.mem.set_u32(f + 0xc, negative);
        e.mem.set_u32(f + 0x10, 1.0f32.to_bits());
        e.mem
            .set_u32(f + 0x14, x87_quiet_bits(e.global::<u32>(FAR_DISTANCE)));
        let bytes = e.mem.bytes(f, 0x1c);
        e.mem.write(base + VIEW_FRUSTUM, &bytes);
    });
    let block = e.call(NI_NEW, &args![0x280u32]).u32();
    let accumulator = if block == 0 {
        0
    } else {
        e.call(
            ACCUMULATOR_CONSTRUCT,
            &args![block, 0x63u32, 1u32, 0x2f7u32],
        )
        .u32()
    };
    let old = e.mem.u32(base + ACCUMULATOR);
    if old != accumulator {
        if old != 0 {
            release_reference(e, old);
        }
        e.mem.set_u32(base + ACCUMULATOR, accumulator);
        if accumulator != 0 {
            e.call(INTERLOCKED_INCREMENT, &args![accumulator + 4]);
        }
    }
    this
}

// Typed from 00bd7200
/// `BSCubeMapCamera::SetupTransformation`, `thiscall(camera, face)`: looks at the position moved along
/// a cube axis (A, B, C): face 0 at `pos - A` with up `-B`, 1 at `A + pos` with up `-B`, 2 at `pos - B`
/// with up C itself (its address), 3 at `pos + B` with up `-C`, 4 at `pos - C` and 5 at `pos + C` with
/// up `-B`. Other faces do nothing.
pub fn setup_transformation(e: &mut Engine, this: Ptr, face: u32) {
    let base = this.addr();
    let position = base + POSITION;
    let negated = |e: &Engine, axis: u32| [0u32, 4, 8].map(|k| -float(e, axis + k));
    let moved = |e: &Engine, axis: u32, subtract: bool| {
        [0u32, 4, 8].map(|k| {
            let (p, a) = (float(e, position + k), float(e, axis + k));
            if subtract {
                p - a
            } else {
                p + a
            }
        })
    };
    let (point, up) = match face {
        0 => (moved(e, AXIS_A, true), Some(negated(e, AXIS_B))),
        1 => {
            let up = negated(e, AXIS_B);
            let x = float(e, AXIS_A) + float(e, position);
            let y = float(e, position + 4) + float(e, AXIS_A + 4);
            let z = float(e, position + 8) + float(e, AXIS_A + 8);
            ([x, y, z], Some(up))
        }
        2 => (moved(e, AXIS_B, true), None),
        3 => (moved(e, AXIS_B, false), Some(negated(e, AXIS_C))),
        4 => (moved(e, AXIS_C, true), Some(negated(e, AXIS_B))),
        5 => (moved(e, AXIS_C, false), Some(negated(e, AXIS_B))),
        _ => return,
    };
    e.with_stack(0x18, |e, local| {
        let at = local.addr();
        for (k, v) in point.iter().enumerate() {
            e.mem.set_u32(at + 4 * k as u32, v.to_bits());
        }
        let up_at = match up {
            Some(up) => {
                for (k, v) in up.iter().enumerate() {
                    e.mem.set_u32(at + 0xc + 4 * k as u32, v.to_bits());
                }
                at + 0xc
            }
            None => AXIS_C,
        };
        e.call(LOOK_AT_WORLD_POINT, &args![base, at, up_at]);
    });
}
