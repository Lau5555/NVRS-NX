//! `BSOrderedNode` (batch bs-029): a node whose subtree's alphas are grouped around one bound, its
//! static bound (+0xac centre, +0xb8 radius) when the flag byte +0xbc says it has one. Its `OnVisible`
//! (the culling walk, main and the parallel walk's helpers), its copy and clone, and its stream load and
//! save.
//!
//! **Floats.** One product of two stored floats (the static bound's radius times the world scale),
//! stored: plain `f32`, which rounds as the exe at either thread's precision. The copied radius goes
//! through the x87 stack (quiet).

use super::FAMILY;
use engine_core::ptr::Ptr;
use engine_core::x87::x87_quiet_bits;
use engine_core::{args, typed_call, Engine};

/// The static bound's centre and radius, its flag byte, the world transform (+0x68) and scale (+0x98),
/// the node's world bound (+0x20).
const STATIC_CENTER: u32 = 0xac;
const STATIC_RADIUS: u32 = 0xb8;
const HAS_STATIC_BOUND: u32 = 0xbc;
const WORLD_TRANSFORM: u32 = 0x68;
const WORLD_SCALE: u32 = 0x98;
const WORLD_BOUND: u32 = 0x20;
/// The culler's accumulator (+0xc4), the default bound.
const CULLER_ACCUMULATOR: u32 = 0xc4;
const DEFAULT_BOUND: u32 = 0x011f_4288;
/// The `NiNode` copy (`00c5fb60`), the transform's point mapping (`00524c40`), the accumulator's alpha
/// grouping (`00b63500`, `00b63090`), the constructor (`00bc2bd0`), `NiNew` (`00aa13e0`), `NiNode`'s and
/// `NiSphere`'s load and save.
const NODE_COPY_MEMBERS: u32 = 0x00c5_fb60;
const TRANSFORM_POINT: u32 = 0x0052_4c40;
const START_GROUPING_ALPHAS: u32 = 0x00b6_3500;
const STOP_GROUPING_ALPHAS: u32 = 0x00b6_3090;
const ORDERED_NODE_CONSTRUCT: u32 = 0x00bc_2bd0;
const NI_NEW: u32 = 0x00aa_13e0;
const NODE_LOAD_BINARY: u32 = 0x00a5_dd40;
const SPHERE_LOAD_BINARY: u32 = 0x00a6_9ac0;
const NODE_SAVE_BINARY: u32 = 0x00a5_e880;
const SPHERE_SAVE_BINARY: u32 = 0x00eb_5410;
/// The stream's version word (+4; above 0x17 the flag byte is in the file), its input and output files
/// (+0x24c, +0x250), a file's position (+4) and read and write functions (+8, +0xc).
const STREAM_VERSION: u32 = 4;
const LAST_VERSION_WITHOUT_FLAG: u32 = 0x17;
const STREAM_INPUT: u32 = 0x24c;
const STREAM_OUTPUT: u32 = 0x250;
const FILE_POSITION: u32 = 4;
const FILE_READ: u32 = 8;
const FILE_WRITE: u32 = 0xc;

fn get(e: &Engine, base: u32, offset: u32) -> u32 {
    e.mem.u32(base.wrapping_add(offset))
}

fn put(e: &mut Engine, base: u32, offset: u32, value: u32) {
    e.mem.set_u32(base.wrapping_add(offset), value);
}

// Typed from 00bc2c50
/// `BSOrderedNode::CopyMembers`, `thiscall(node, copy, clone process)`: the `NiNode` copy, then the
/// static bound (the radius through the x87 stack) and its flag byte.
pub fn copy_members(e: &mut Engine, this: Ptr, dest: u32, process: u32) {
    let base = this.addr();
    e.call(NODE_COPY_MEMBERS, &args![this, dest, process]);
    let radius = x87_quiet_bits(get(e, base, STATIC_RADIUS));
    let x = get(e, base, STATIC_CENTER);
    put(e, dest, STATIC_CENTER, x);
    let y = get(e, base, STATIC_CENTER + 4);
    put(e, dest, STATIC_CENTER + 4, y);
    let z = get(e, base, STATIC_CENTER + 8);
    put(e, dest, STATIC_RADIUS, radius);
    put(e, dest, STATIC_CENTER + 8, z);
    let flag = e.mem.u8(base.wrapping_add(HAS_STATIC_BOUND));
    e.mem.set_u8(dest.wrapping_add(HAS_STATIC_BOUND), flag);
}

/// The static bound in world space at `sphere` (centre, radius): the centre mapped through the world
/// transform into `scratch` and copied, the radius times the world scale.
fn world_static_bound(e: &mut Engine, this: u32, scratch: u32, sphere: u32) {
    e.call(
        TRANSFORM_POINT,
        &args![
            this.wrapping_add(WORLD_TRANSFORM),
            scratch,
            this.wrapping_add(STATIC_CENTER)
        ],
    );
    let radius =
        f32::from_bits(get(e, this, STATIC_RADIUS)) * f32::from_bits(get(e, this, WORLD_SCALE));
    for k in 0..3u32 {
        let v = get(e, scratch, 4 * k);
        put(e, sphere, 4 * k, v);
    }
    put(e, sphere, 0xc, radius.to_bits());
}

// Typed from 00bc2d70
/// `BSOrderedNode::OnVisible`, `thiscall(node, culler)`: alphas grouped on the culler's accumulator
/// around the static bound in world space (a local) when the node has one, else around its world bound
/// (the default bound when it has none); then `NiNode::OnVisible` and the grouping stopped.
pub fn on_visible(e: &mut Engine, this: Ptr, culler: u32) {
    let base = this.addr();
    let accumulator = get(e, culler, CULLER_ACCUMULATOR);
    e.with_stack(0x1c, |e, locals| {
        let bound = if e.mem.u8(base.wrapping_add(HAS_STATIC_BOUND)) != 0 {
            let sphere = locals.addr() + 0xc;
            world_static_bound(e, base, locals.addr(), sphere);
            sphere
        } else {
            match get(e, base, WORLD_BOUND) {
                0 => DEFAULT_BOUND,
                bound => bound,
            }
        };
        e.call(START_GROUPING_ALPHAS, &args![accumulator, bound, 0u32]);
    });
    typed_call!(
        FAMILY,
        0x00a5_dbe0,
        super::visible::node_on_visible(e, Ptr::new(base), Ptr::new(culler))
    );
    e.call(STOP_GROUPING_ALPHAS, &args![accumulator]);
}

// Typed from 00bc2e00
/// `BSOrderedNode::CreateClone`, `thiscall(node, clone process)`: a new 0xc0-byte node (null when the
/// allocation fails) and the members copied into it. Answers it.
pub fn create_clone(e: &mut Engine, this: Ptr, process: u32) -> u32 {
    let block = e.call(NI_NEW, &args![0xc0u32]).u32();
    let copy = if block != 0 {
        e.call(ORDERED_NODE_CONSTRUCT, &args![block]).u32()
    } else {
        0
    };
    typed_call!(FAMILY, 0x00bc_2c50, copy_members(e, this, copy, process));
    copy
}

// Typed from 00bc2e80
/// `BSOrderedNode::LoadBinary`, `thiscall(node, stream)`: the node, the static bound, then the flag byte
/// read from the stream's input file when its version is above 0x17 (its read function, `cdecl(file,
/// destination, 1, &count, 1)`, the answer added to its position), else 1.
pub fn load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let base = this.addr();
    e.call(NODE_LOAD_BINARY, &args![this, stream]);
    e.call(
        SPHERE_LOAD_BINARY,
        &args![base.wrapping_add(STATIC_CENTER), stream],
    );
    if get(e, stream.addr(), STREAM_VERSION) <= LAST_VERSION_WITHOUT_FLAG {
        e.mem.set_u8(base.wrapping_add(HAS_STATIC_BOUND), 1);
        return;
    }
    let file = get(e, stream.addr(), STREAM_INPUT);
    let read = get(e, file, FILE_READ);
    e.with_stack(4, |e, count| {
        e.mem.set_u32(count.addr(), 1);
        let got = e
            .call(
                read,
                &args![file, base.wrapping_add(HAS_STATIC_BOUND), 1u32, count, 1u32],
            )
            .u32();
        let position = get(e, file, FILE_POSITION);
        put(e, file, FILE_POSITION, position.wrapping_add(got));
    });
}

// Typed from 00bc2ee0
/// `BSOrderedNode::SaveBinary`, `thiscall(node, stream)`: the node, the static bound, and the flag byte
/// written to the stream's output file (its write function, `cdecl(file, source, 1, &count, 1)`, the
/// answer added to its position).
pub fn save_binary(e: &mut Engine, this: Ptr, stream: u32) {
    let base = this.addr();
    e.call(NODE_SAVE_BINARY, &args![this, stream]);
    e.call(
        SPHERE_SAVE_BINARY,
        &args![base.wrapping_add(STATIC_CENTER), stream],
    );
    let file = get(e, stream, STREAM_OUTPUT);
    let write = get(e, file, FILE_WRITE);
    let written = e.with_stack(4, |e, count| {
        e.mem.set_u32(count.addr(), 1);
        e.call(
            write,
            &args![file, base.wrapping_add(HAS_STATIC_BOUND), 1u32, count, 1u32],
        )
        .u32()
    });
    let position = get(e, file, FILE_POSITION);
    put(e, file, FILE_POSITION, position.wrapping_add(written));
}
