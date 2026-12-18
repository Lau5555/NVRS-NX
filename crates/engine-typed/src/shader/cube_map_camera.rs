//! `BSCubeMapCamera` (batch bs-029): the `NiCamera` the shadow scene lights turn to each of a cube's
//! six faces. Its constructor, destructor, RTTI, face set-up, the accumulation into an object and the
//! two face renderers.
//!
//! **Floats.** Main thread only (the shadow scene lights' set-up): plain `f32`. The face set-up adds
//! or subtracts one stored float from another and negates, each rounded to `float` once, as the exe;
//! the constructor rounds the CRT's `tan` to `float` and negates it. The far distance, the rotation
//! columns and the grey go through the x87 stack (quiet); the second renderer's face angles go to the
//! CRT's `sin` and `cos` as `double`s, the answers rounded to `float` and the sine negated as one.

use super::bs_shader::{clear_pointer, release_reference};
use super::FAMILY;
use engine_core::ptr::Ptr;
use engine_core::x87::{x87_load32, x87_load64, x87_quiet_bits, x87_store32};
use engine_core::{args, typed_call, Engine};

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
        let tangent = crate::anim_keys::narrow(e.call(TAN, &args![angle]).f64());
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
        for (k, v) in (0u32..).zip(point) {
            e.mem.set_u32(at + 4 * k, v.to_bits());
        }
        let up_at = match up {
            Some(up) => {
                for (k, v) in (0u32..).zip(up) {
                    e.mem.set_u32(at + 0xc + 4 * k, v.to_bits());
                }
                at + 0xc
            }
            None => AXIS_C,
        };
        e.call(LOOK_AT_WORLD_POINT, &args![base, at, up_at]);
    });
}

/// The renderer (`011f9508`); the culler's constructor (one word), frustum setter (one word) and
/// destructor; the node update (the address of an update record); the object's accumulation (one word:
/// the culler).
const RENDERER: u32 = 0x011f_9508;
const CULLER_CONSTRUCT: u32 = 0x00a6_9400;
const CULLER_SET_FRUSTUM: u32 = 0x00a6_94a0;
const CULLER_DESTRUCT: u32 = 0x00a6_93e0;
const UPDATE: u32 = 0x00a5_9c60;
const ACCUMULATE: u32 = 0x00b9_d020;

/// The node update with a record of time 0.0 and five clear bytes.
fn update_with_zero_record(e: &mut Engine, node: u32) {
    e.with_stack(0xc, |e, record| {
        e.mem.set_u32(record.addr(), x87_store32(0.0));
        for offset in 4..9u32 {
            e.mem.set_u8(record.addr() + offset, 0);
        }
        e.call(UPDATE, &args![node, record]);
    });
}

/// The `NiPointer` at `slot` set to the word at `source` when they differ (old one released, the source
/// read again, new one held).
fn assign_from(e: &mut Engine, slot: u32, source: u32) {
    if e.mem.u32(slot) == e.mem.u32(source) {
        return;
    }
    release_member(e, slot);
    let new = e.mem.u32(source);
    e.mem.set_u32(slot, new);
    if new != 0 {
        e.call(INTERLOCKED_INCREMENT, &args![new + 4]);
    }
}

// Typed from 00bd7620
/// The camera's accumulation into an object (unnamed), `thiscall(object)`: nothing without one. The
/// rotation columns (+0x68, +0x6c, +0x70, three `float`s each, 0xc apart, through the x87 stack) go to
/// the renderer's slot +0x18c with the position and the frustums (+0xdc, +0x100) when its mode (+0x200)
/// is 1 or 2 and its byte +0x208 is 1; the accumulator (+0x13c) gets its slot +0x8c with the camera and
/// its byte +0x84 set; a culler on the stack (with 0) takes the camera (+0xc) and its frustum after the
/// camera's update; the object accumulates with it, the accumulator's slot +0x90 runs and its count (+4)
/// is raised when below 2; the culler is destroyed.
pub fn accumulate(e: &mut Engine, this: Ptr, object: u32) {
    if object == 0 {
        return;
    }
    let base = this.addr();
    let column = |e: &Engine, first: u32| {
        [0u32, 0xc, 0x18].map(|step| x87_quiet_bits(e.mem.u32(base + first + step)))
    };
    let third = column(e, 0x70);
    let second = column(e, 0x6c);
    let first = column(e, 0x68);
    let renderer = e.global::<u32>(RENDERER);
    let mode = e.mem.u32(renderer + 0x200);
    if (mode == 1 || mode == 2) && e.mem.u8(renderer + 0x208) == 1 {
        e.with_stack(0x24, |e, local| {
            let at = local.addr();
            for (offset, word) in (0u32..)
                .step_by(4)
                .zip(first.iter().chain(&second).chain(&third))
            {
                e.mem.set_u32(at + offset, *word);
            }
            e.vcall(
                renderer,
                0x18c,
                &args![
                    base + POSITION,
                    at,
                    at + 0xc,
                    at + 0x18,
                    base + VIEW_FRUSTUM,
                    base + 0x100
                ],
            );
        });
    }
    let accumulator = e.mem.u32(base + ACCUMULATOR);
    e.vcall(accumulator, 0x8c, &args![this]);
    let accumulator = e.mem.u32(base + ACCUMULATOR);
    e.mem.set_u8(accumulator + 0x84, 1);
    e.with_stack(0x90, |e, culler| {
        let culler = culler.addr();
        e.call(CULLER_CONSTRUCT, &args![culler, 0u32]);
        update_with_zero_record(e, base);
        e.mem.set_u32(culler + 0xc, base);
        e.call(CULLER_SET_FRUSTUM, &args![culler, base + VIEW_FRUSTUM]);
        e.call(ACCUMULATE, &args![object, culler]);
        let accumulator = e.mem.u32(base + ACCUMULATOR);
        e.vcall(accumulator, 0x90, &args![]);
        let accumulator = e.mem.u32(base + ACCUMULATOR);
        if e.mem.u32(accumulator + 4) < 2 {
            e.call(INTERLOCKED_INCREMENT, &args![accumulator + 4]);
        }
        e.call(CULLER_DESTRUCT, &args![culler]);
    });
}

/// What the face renderers reach: `BSRenderedTexture::StopOffscreen`, the targets' begin (two words)
/// and end, the list's set-up (three words), `BSShaderUtil::AccumulateScene` (three words), the
/// accumulator's finish (three words), `BSCullingProcess`'s destructor and vtable, the background
/// colour (`011a9bd0`, four words), the grey (`01017a3c`) and the mode word (`011f91b8`).
const STOP_OFFSCREEN: u32 = 0x00b6_b260;
const BEGIN_TARGETS: u32 = 0x00b6_b8d0;
const END_TARGETS: u32 = 0x00b6_b790;
const LIST_SETUP: u32 = 0x00b7_1360;
const ACCUMULATE_SCENE: u32 = 0x00b6_bee0;
const FINISH: u32 = 0x00b6_c0d0;
const CULLING_DESTRUCT: u32 = 0x004a_0f60;
const CULLING_VTABLE: u32 = 0x0101_e2ec;
const BACKGROUND: u32 = 0x011a_9bd0;
const GREY: u32 = 0x0101_7a3c;
const MODE: u32 = 0x011f_91b8;
/// The list (+0x134) and its face mask (u16 +0x110), its rendered texture (+0x10c).
const LIST: u32 = 0x134;

/// The face's bit, `1 << face` for faces 0 to 5 (the compiler's jump table), else 0.
fn face_bit(face: u32) -> u32 {
    if face < 6 {
        1 << face
    } else {
        0
    }
}

/// Four words handed to the renderer's slot `slot` from a stack block.
fn renderer_colour(e: &mut Engine, slot: u32, words: [u32; 4]) -> [u32; 4] {
    let renderer = e.global::<u32>(RENDERER);
    e.with_stack(0x10, |e, local| {
        for (offset, word) in (0u32..).step_by(4).zip(words) {
            e.mem.set_u32(local.addr() + offset, word);
        }
        e.vcall(renderer, slot, &args![local]);
        [0u32, 4, 8, 0xc].map(|offset| e.mem.u32(local.addr() + offset))
    })
}

/// The background colour saved: its words, filled by the renderer's slot +0xb4.
fn save_background(e: &mut Engine) -> [u32; 4] {
    let saved = [0u32, 4, 8, 0xc].map(|offset| e.global::<u32>(BACKGROUND + offset));
    renderer_colour(e, 0xb4, saved)
}

/// The grey background (the grey three times, 1.0) through the renderer's slot +0xac.
fn set_grey(e: &mut Engine) {
    let value = x87_quiet_bits(e.global::<u32>(GREY));
    renderer_colour(e, 0xac, [value, value, value, x87_store32(1.0)]);
}

/// A face's set-up: the transformation, the rendered texture's (+0x130, its +0x30; null without one)
/// face (+0x48) and face texture (`NiPointer` +0x30 from +0x4c + 4 face), then the targets begun with
/// what `StopOffscreen` answers.
fn begin_face(e: &mut Engine, this: Ptr, face: u32) {
    let base = this.addr();
    typed_call!(FAMILY, 0x00bd_7200, setup_transformation(e, this, face));
    let target = e.mem.u32(base + POINTER_130);
    let rendered = if target != 0 {
        e.mem.u32(target + 0x30)
    } else {
        0
    };
    e.mem.set_u32(rendered + 0x48, face);
    assign_from(e, rendered + 0x30, rendered + 4 * face + 0x4c);
    let target = e.mem.u32(base + POINTER_130);
    let group = e.call(STOP_OFFSCREEN, &args![target]).u32();
    e.call(BEGIN_TARGETS, &args![7u32, group]);
}

/// A face in mode 7: with a list, its set-up (0, list, 1.0), the rendered texture taken from it and
/// the accumulation into it.
fn render_face_mode_7(e: &mut Engine, this: Ptr) {
    let base = this.addr();
    let list = e.mem.u32(base + LIST);
    if list == 0 {
        return;
    }
    e.call(LIST_SETUP, &args![0u32, list, x87_store32(1.0)]);
    let list = e.mem.u32(base + LIST);
    assign_from(e, base + POINTER_130, list + 0x10c);
    let list = e.mem.u32(base + LIST);
    typed_call!(FAMILY, 0x00bd_7620, accumulate(e, this, list));
}

/// The culling process on the stack (0xc8 bytes): the culler constructed with 0, the vtable, +0x90 and
/// +0xbc to +0xc4 cleared, the camera at +0xc and its frustum.
fn make_culler(e: &mut Engine, culler: u32, camera: u32) {
    e.call(CULLER_CONSTRUCT, &args![culler, 0u32]);
    e.mem.set_u32(culler, CULLING_VTABLE);
    for offset in [0x90u32, 0xbc, 0xc0, 0xc4] {
        e.mem.set_u32(culler + offset, 0);
    }
    e.mem.set_u32(culler + 0xc, camera);
    e.call(CULLER_SET_FRUSTUM, &args![culler, camera + VIEW_FRUSTUM]);
}

/// The scene path of a face: the accumulator (+0x13c) gets slot +0x8c with the camera and byte +0x84, a
/// culling process holds it while the scene (+0x138) is accumulated and finished, and is destroyed.
/// `hold` makes the culling process's hold (`NiPointer` +0xc4, the first renderer); otherwise its
/// accumulator setter takes it and the count raised here when it was 1 is dropped after.
fn render_scene(e: &mut Engine, this: Ptr, hold: bool) {
    const SET_ACCUMULATOR: u32 = 0x004a_0fd0;
    let base = this.addr();
    let accumulator = e.mem.u32(base + ACCUMULATOR);
    let raised = e.mem.u32(accumulator + 4) == 1;
    if raised {
        e.call(INTERLOCKED_INCREMENT, &args![accumulator + 4]);
    }
    let accumulator = e.mem.u32(base + ACCUMULATOR);
    e.vcall(accumulator, 0x8c, &args![this]);
    let accumulator = e.mem.u32(base + ACCUMULATOR);
    e.mem.set_u8(accumulator + 0x84, 1);
    e.with_stack(0xc8, |e, culler| {
        let culler = culler.addr();
        make_culler(e, culler, base);
        if hold {
            assign_from(e, culler + 0xc4, base + ACCUMULATOR);
        } else {
            let accumulator = e.mem.u32(base + ACCUMULATOR);
            e.call(SET_ACCUMULATOR, &args![culler, accumulator]);
        }
        let scene = e.mem.u32(base + POINTER_138);
        e.call(ACCUMULATE_SCENE, &args![this, scene, culler]);
        let accumulator = e.mem.u32(base + ACCUMULATOR);
        e.call(FINISH, &args![this, accumulator, 0u32]);
        if e.mem.u32(culler + 0xc4) != 0 {
            release_member(e, culler + 0xc4);
            e.mem.set_u32(culler + 0xc4, 0);
        }
        if raised && !hold {
            let accumulator = e.mem.u32(base + ACCUMULATOR);
            release_reference(e, accumulator);
        }
        e.call(CULLING_DESTRUCT, &args![culler]);
    });
}

/// The face rendered unless masked: the camera's update, then the list path in mode 7, else the
/// scene path when there is a scene.
fn render_face(e: &mut Engine, this: Ptr, face: u32, mask: u32, hold: bool) {
    let base = this.addr();
    if face_bit(face) & mask & 0xffff != 0 {
        return;
    }
    update_with_zero_record(e, base);
    if e.global::<u32>(MODE) == 7 {
        render_face_mode_7(e, this);
    } else if e.mem.u32(base + POINTER_138) != 0 {
        render_scene(e, this, hold);
    }
}

/// The face mask from the list (+0x134, u16 +0x110), the background set to grey.
fn grey_mask(e: &mut Engine, base: u32) -> u32 {
    let mask = u32::from(e.mem.u16(e.mem.u32(base + LIST) + 0x110));
    set_grey(e);
    mask
}

// Typed from 00bd77c0
/// The six faces rendered (unnamed), `thiscall`: the background colour saved and, in mode 7
/// (`011f91b8`), set to grey with the list's face mask. Each face: its set-up, then unless masked the
/// camera's update and the list path (mode 7) or the scene path (the culling process holding the
/// accumulator), then the targets ended. The colour is given back last.
pub fn render_faces(e: &mut Engine, this: Ptr) {
    let base = this.addr();
    let saved = save_background(e);
    let mask = if e.global::<u32>(MODE) == 7 {
        grey_mask(e, base)
    } else {
        0
    };
    for face in 0..6u32 {
        begin_face(e, this, face);
        render_face(e, this, face, mask, true);
        e.call(END_TARGETS, &args![]);
    }
    renderer_colour(e, 0xac, saved);
}

/// What the second renderer adds: the render-state setters (two and three words), the image-space
/// shader parameter's constructor, constant map set-up (two words), vertex constant setter (index, four
/// `float`s) and destructor, the image-space manager (`011f91ac`) and its render (six words), the source
/// word `011f9520`, the counter `011ff9f0`, the CRT's `sin` and `cos`, and the face angles (`double`s:
/// 3 pi / 2, pi / 2, pi).
const RENDER_STATE: u32 = 0x00b9_7fa0;
const RENDER_STATE_3: u32 = 0x00b9_7ff0;
const PARAM_CONSTRUCT: u32 = 0x00b8_a9e0;
const PARAM_INIT_CONSTANT_MAP: u32 = 0x00b8_ab10;
const PARAM_SET_VERTEX_CONSTANT: u32 = 0x00b8_a760;
const PARAM_DESTRUCT: u32 = 0x00b8_a8e0;
const IMAGE_SPACE_MANAGER: u32 = 0x011f_91ac;
const IMAGE_SPACE_RENDER: u32 = 0x00b9_75f0;
const SOURCE: u32 = 0x011f_9520;
const COUNTER: u32 = 0x011f_f9f0;
const SIN: u32 = 0x00ec_a0a0;
const COS: u32 = 0x00ec_9f70;
const ANGLE_FACE_0: u32 = 0x0103_0f30;
const ANGLE_FACE_1: u32 = 0x0103_0f38;
const ANGLE_FACE_3: u32 = 0x0101_ff40;

// Typed from 00bd7bb0
/// The faces rendered through image space (unnamed), `thiscall(face)` (-1 for all): as
/// [`render_faces`], the grey and mask from the accumulator's +0x19c being 7 and the culling process
/// taking the accumulator through its setter. Then per face: render states (1, 1) and (6, 7, 0), a
/// shader parameter on the stack (constant map (2, 0)) whose vertex constants 0 and 1 are
/// `(cos a, sin a, 0, 0)` and `(-sin a, cos a, 0, 0)` for the face's angle (faces 0 to 3: 3 pi / 2,
/// pi / 2, 0, pi; face 4 none), the image-space render `(0x2f, renderer, source, rendered texture,
/// parameter, 0)` but for face 5, the counter down, render state (0, 0), the targets ended and the
/// parameter destroyed.
pub fn render_faces_image_space(e: &mut Engine, this: Ptr, selected: u32) {
    let base = this.addr();
    let saved = save_background(e);
    let accumulator = e.mem.u32(base + ACCUMULATOR);
    let mask = if e.mem.u32(accumulator + 0x19c) == 7 {
        grey_mask(e, base)
    } else {
        0
    };
    for face in 0..6u32 {
        if selected != u32::MAX && face != selected {
            continue;
        }
        begin_face(e, this, face);
        render_face(e, this, face, mask, false);
        e.call(RENDER_STATE, &args![1u32, 1u32]);
        e.call(RENDER_STATE_3, &args![6u32, 7u32, 0u32]);
        let source = e.global::<u32>(SOURCE);
        e.with_stack(0x90, |e, param| {
            let param = param.addr();
            e.call(PARAM_CONSTRUCT, &args![param]);
            let manager = e.global::<u32>(IMAGE_SPACE_MANAGER);
            let renderer = e.global::<u32>(RENDERER);
            e.call(PARAM_INIT_CONSTANT_MAP, &args![param, 2u32, 0u32]);
            let angle = match face {
                0 => Some(x87_load64(e.global::<u64>(ANGLE_FACE_0))),
                1 => Some(x87_load64(e.global::<u64>(ANGLE_FACE_1))),
                2 => Some(0.0),
                3 => Some(x87_load64(e.global::<u64>(ANGLE_FACE_3))),
                _ => None,
            };
            if let Some(angle) = angle {
                let sine = e.call(SIN, &args![angle]).f64();
                let sine = x87_quiet_bits(x87_store32(sine));
                let cosine = e.call(COS, &args![angle]).f64();
                let cosine = x87_quiet_bits(x87_store32(cosine));
                e.call(
                    PARAM_SET_VERTEX_CONSTANT,
                    &args![param, 0u32, cosine, sine, 0u32, 0u32],
                );
                let minus_sine = x87_store32(-x87_load32(sine));
                e.call(
                    PARAM_SET_VERTEX_CONSTANT,
                    &args![param, 1u32, minus_sine, cosine, 0u32, 0u32],
                );
            }
            if face <= 4 {
                let target = e.mem.u32(base + POINTER_130);
                e.call(
                    IMAGE_SPACE_RENDER,
                    &args![manager, 0x2fu32, renderer, source, target, param, 0u32],
                );
            }
            let count = e.global::<u32>(COUNTER);
            e.set_global(COUNTER, count.wrapping_sub(1));
            e.call(RENDER_STATE, &args![0u32, 0u32]);
            e.call(END_TARGETS, &args![]);
            e.call(PARAM_DESTRUCT, &args![param]);
        });
    }
    renderer_colour(e, 0xac, saved);
}
