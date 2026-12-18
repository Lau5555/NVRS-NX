//! `BoltShader` (batch bs-029): the lightning bolts' shader. Its RTTI, the slot that hands its pass to
//! +0x128, and the shared segment index block (made on first use, freed).
//!
//! **Floats.** Main thread only (the shader's set-up): the index block's entries are the segment index
//! over the segments per bolt through the x87 stack, each operand and result rounded to `float` as the
//! exe stores them (`x87_*`, under the running thread's control word).

use engine_core::x87::{x87_add, x87_div, x87_load32, x87_m32, x87_quiet_bits, x87_store32};
use engine_core::{args, Engine, Ret};

/// What slot 2 answers (`01201f5c`).
const RTTI: u32 = 0x0120_1f5c;
/// The pass (+0x168).
const PASS: u32 = 0x168;
/// The segment index block (`01201f4c`), the bolt count (`01201f50`, set on first use from the shader
/// model setting `011f91c0`), the segments per bolt (`011ae61c`, signed), the `float` 2^32 added to a
/// negative integer load (`01099378`).
const SEGMENT_INDICES: u32 = 0x0120_1f4c;
const BOLT_COUNT: u32 = 0x0120_1f50;
const SHADER_MODEL: u32 = 0x011f_91c0;
const SEGMENTS: u32 = 0x011a_e61c;
const TWO_TO_32: u32 = 0x0109_9378;
/// The memory manager (`011f6238`), its `Allocate` and `Deallocate`.
const MEMORY_MANAGER: u32 = 0x011f_6238;
const MEMORY_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_DEALLOCATE: u32 = 0x00aa_4060;

// Typed from 00bc0f70
/// Slot 2 of `BoltShader`'s vtable, `thiscall` without reading `this`: the class's record.
pub fn rtti(_e: &mut Engine, _this: u32) -> u32 {
    RTTI
}

// Typed from 00bc0c70
/// Slot 73 of `BoltShader`'s vtable, `thiscall`: `this`'s slot +0x128 with the pass (+0x168), whose
/// EAX, EDX and ST0 are this function's. Uniform form: `this`.
pub fn bolt_pass_entry(e: &mut Engine, words: &[u32]) -> Ret {
    let this = words[0];
    let pass = e.mem.u32(this.wrapping_add(PASS));
    e.vcall(this, 0x128, &args![pass])
}

/// The bolt count, set on first use to 0x4b (shader model below 2, signed) or 0xeb.
pub(super) fn bolt_count(e: &mut Engine) -> u32 {
    let mut count = e.global::<u32>(BOLT_COUNT);
    if count == 0 {
        count = if e.global::<u32>(SHADER_MODEL).cast_signed() < 2 {
            0x4b
        } else {
            0xeb
        };
        e.set_global(BOLT_COUNT, count);
    }
    count
}

// Typed from 00bc0b70
/// `BoltShader::GetSegmentIndices` (Xbox PDB), `cdecl`: the segment index block, made on first use: bolt
/// count times segments per bolt entries of four `float`s from the memory manager (the size saturating
/// on overflow); entry `i` is `(i / m, i / m, (i + 1) / m, (i + 1) / m)`, `i` loaded unsigned and `m`
/// the segments per bolt, each step rounded to `float`.
pub fn get_segment_indices(e: &mut Engine) -> u32 {
    let block = e.global::<u32>(SEGMENT_INDICES);
    if block != 0 {
        return block;
    }
    let count = bolt_count(e).wrapping_mul(e.global::<u32>(SEGMENTS));
    let size = count.wrapping_mul(4).checked_mul(4).unwrap_or(u32::MAX);
    let block = e.call(MEMORY_ALLOCATE, &args![MEMORY_MANAGER, size]).u32();
    e.set_global(SEGMENT_INDICES, block);
    for index in 0..count {
        let mut value = f64::from(index.cast_signed());
        if index.cast_signed() < 0 {
            value = x87_add(value, x87_m32(e.global::<u32>(TWO_TO_32)));
        }
        let value = x87_load32(x87_store32(value));
        let segments = f64::from(e.global::<u32>(SEGMENTS).cast_signed());
        let segments = x87_load32(x87_store32(segments));
        let low = x87_quiet_bits(x87_store32(x87_div(value, segments)));
        let high = x87_quiet_bits(x87_store32(x87_div(x87_add(value, 1.0), segments)));
        let entry = block.wrapping_add(index.wrapping_mul(0x10));
        for (offset, word) in [(0u32, low), (4, low), (8, high), (0xc, high)] {
            e.mem.set_u32(entry.wrapping_add(offset), word);
        }
    }
    e.global::<u32>(SEGMENT_INDICES)
}

// Typed from 00bc0c50
/// The segment index block freed (the memory manager's `Deallocate`) when there is one, and cleared.
pub fn free_segment_indices(e: &mut Engine) {
    let block = e.global::<u32>(SEGMENT_INDICES);
    if block != 0 {
        e.call(MEMORY_DEALLOCATE, &args![MEMORY_MANAGER, block]);
    }
    e.set_global(SEGMENT_INDICES, 0u32);
}
