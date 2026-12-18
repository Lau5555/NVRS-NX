//! `BSFogProperty` (batch bs-029): the scene's fog, an `NiFogProperty` with a start and end distance, a
//! water plane and colour and a power. Its constructor.
//!
//! **Floats.** Main thread only (the scene graph's and the interface's set-up): plain `f32`, the
//! start distance `(1 - depth * 0.83) * 163840` from the exe's two `double`s by [`super::mul_d`]
//! (each step rounded once, as the main thread's 24-bit precision does). The end distance goes through
//! the x87 stack (quiet).

use super::mul_d;
use engine_core::ptr::Ptr;
use engine_core::x87::x87_quiet_bits;
use engine_core::{args, Engine};

/// The property base constructor (`00a5c200`), `NiFogProperty`'s and this class's vtables, the colour
/// the fog starts with (`011f4998`, three words), `NiPlane::NiPlane` (`00a69940`).
const PROPERTY_CONSTRUCT: u32 = 0x00a5_c200;
const NI_FOG_PROPERTY_VTABLE: u32 = 0x010a_0e0c;
const BS_FOG_PROPERTY_VTABLE: u32 = 0x010b_9e38;
const DEFAULT_COLOR: u32 = 0x011f_4998;
const PLANE_CONSTRUCT: u32 = 0x00a6_9940;
/// The `double`s of the start distance (0.83, 163840.0) and the `float` end distance.
const DEPTH_FACTOR: u32 = 0x010b_9e30;
const DISTANCE_SCALE: u32 = 0x0103_a480;
const END_DISTANCE: u32 = 0x0103_17c4;
/// The flags (16 bits), depth, colour, start and end distances, plane, water colour and power.
const FLAGS: u32 = 0x18;
const DEPTH: u32 = 0x1c;
const COLOR: u32 = 0x20;
const START: u32 = 0x2c;
const END: u32 = 0x30;
const PLANE: u32 = 0x3c;
const WATER_COLOR: u32 = 0x54;
const POWER: u32 = 0x60;

// Typed from 00bb8180
/// `BSFogProperty::BSFogProperty` (Xbox PDB), `thiscall(property)`: the property base, as
/// `NiFogProperty` (colour clear, flags 0, depth 1, the default colour), then the plane constructed, the
/// water colour cleared, the start distance from the depth, the end distance, the plane's four floats
/// cleared and the power 1. Answers `this`.
pub fn construct(e: &mut Engine, this: Ptr) -> Ptr {
    let base = this.addr();
    e.call(PROPERTY_CONSTRUCT, &args![base]);
    e.mem.set_u32(base, NI_FOG_PROPERTY_VTABLE);
    for k in 0..3 {
        e.mem.set_u32(base + COLOR + 4 * k, 0);
    }
    e.mem.set_u16(base + FLAGS, 0);
    e.mem.set_u32(base + DEPTH, 1.0f32.to_bits());
    for k in 0..3 {
        let word = e.global::<u32>(DEFAULT_COLOR + 4 * k);
        e.mem.set_u32(base + COLOR + 4 * k, word);
    }
    e.mem.set_u32(base, BS_FOG_PROPERTY_VTABLE);
    e.call(PLANE_CONSTRUCT, &args![base + PLANE]);
    for k in 0..3 {
        e.mem.set_u32(base + WATER_COLOR + 4 * k, 0);
    }
    let factor = f64::from_bits(e.global::<u64>(DEPTH_FACTOR));
    let scale = f64::from_bits(e.global::<u64>(DISTANCE_SCALE));
    let depth = f32::from_bits(e.mem.u32(base + DEPTH));
    let start = mul_d(1.0 - mul_d(depth, factor), scale);
    e.mem.set_u32(base + START, start.to_bits());
    let end = x87_quiet_bits(e.global::<u32>(END_DISTANCE));
    e.mem.set_u32(base + END, end);
    for k in 0..4 {
        e.mem.set_u32(base + PLANE + 4 * k, 0);
    }
    e.mem.set_u32(base + POWER, 1.0f32.to_bits());
    this
}
