//! `BSFadeNode`'s own small functions (batch bs-029): its type setter, the stream functions that jump to
//! `NiNode`'s, the simple list's clear its room and portal lists use, the most alpha, the fade-node mark,
//! the constructor, destructor, deleting destructor and create function, and the shared alpha property
//! and animation name its static set-up makes and its tear-down releases.
//!
//! **Floats.** None computed: the most alpha rounds the callback's answer to a float as the exe's
//! `FSTP` does, and the constructor copies the default distance through the x87 stack, quiet.

use super::FAMILY;
use engine_core::ptr::Ptr;
use engine_core::x87::{x87_quiet_bits, x87_store32};
use engine_core::{args, typed_call, Engine};

/// `BSFadeNode` fields (PC offsets): the flags (+0x30), the near and far distances (+0xac, +0xb0), the
/// two fades (+0xb4, +0xb8), the bound radius (+0xbc), the time since the update (+0xc0), the type
/// (+0xc4), the user data (+0xcc), the bound array (+0xd0), the room and portal lists (+0xd4, +0xdc).
const FLAGS: u32 = 0x30;
const NEAR: u32 = 0xac;
const FAR: u32 = 0xb0;
const LAST_FADE: u32 = 0xb4;
const CURRENT_FADE: u32 = 0xb8;
const BOUND_RADIUS: u32 = 0xbc;
const TIME_SINCE_UPDATE: u32 = 0xc0;
const MULT_TYPE: u32 = 0xc4;
const USER_DATA: u32 = 0xcc;
const BOUND_ARRAY: u32 = 0xd0;
const PARENT_ROOM_LIST: u32 = 0xd4;
const PARENT_PORTAL_LIST: u32 = 0xdc;
/// The node's size and vtable.
const FADE_NODE_SIZE: u32 = 0xe4;
const FADE_NODE_VTABLE: u32 = 0x010a_8f90;
/// The default distance (`01016970`), the most-alpha callback (`011f9134`), the shared alpha property
/// (`011f9154`) and animation name (`011f913c`), its text, and the empty string's handle.
const DEFAULT_DISTANCE: u32 = 0x0101_6970;
const MAX_ALPHA_ACCESS: u32 = 0x011f_9134;
const FADE_ALPHA: u32 = 0x011f_9154;
const FADE_NODE_ANIM_NAME: u32 = 0x011f_913c;
const FADE_NODE_ANIM_TEXT: u32 = 0x010a_9090;
const EMPTY_STRING_HANDLE: u32 = 0x0109_b220;
/// `NiNode`'s `LoadBinary`, `RegisterStreamables`, `SaveBinary`, `IsEqual`, constructor and destructor.
const NODE_LOAD_BINARY: u32 = 0x00a5_dd40;
const NODE_REGISTER_STREAMABLES: u32 = 0x00a5_e5b0;
const NODE_SAVE_BINARY: u32 = 0x00a5_e880;
const NODE_IS_EQUAL: u32 = 0x00a5_e600;
const NODE_CONSTRUCT: u32 = 0x00a5_ecb0;
const NODE_DESTRUCT: u32 = 0x00a5_e930;
/// `NiAlphaProperty`'s vtable, the property constructor, the fixed string from a text.
const ALPHA_PROPERTY_VTABLE: u32 = 0x0101_62dc;
const PROPERTY_CONSTRUCT: u32 = 0x00a5_c200;
const FIXED_STRING_FROM_TEXT: u32 = 0x00a5_b690;
/// `NiNew` (`cdecl(size)`), the sized delete (`cdecl(block, size)`), the memory manager's allocation and
/// free, the interlocked imports.
const NEW_OBJECT: u32 = 0x00aa_13e0;
const SIZED_DELETE: u32 = 0x00aa_1460;
const MEMORY_MANAGER: u32 = 0x011f_6238;
const MEMORY_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_DEALLOCATE: u32 = 0x00aa_4060;
const INTERLOCKED_INCREMENT: u32 = 0x00fd_f1c0;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;

fn get(e: &Engine, node: u32, field: u32) -> u32 {
    e.mem.u32(node.wrapping_add(field))
}

fn put(e: &mut Engine, node: u32, field: u32, value: u32) {
    e.mem.set_u32(node.wrapping_add(field), value);
}

// Typed from 00b4dec0
/// `BSFadeNode::SetLODMultType` (Xbox PDB), `thiscall(node, type)`: the type stored.
pub fn set_lod_mult_type(e: &mut Engine, this: Ptr, mult_type: u32) {
    put(e, this.addr(), MULT_TYPE, mult_type);
}

// Typed from 00b4dee0
/// `BSFadeNode::LoadBinary` (Xbox PDB), `thiscall(node, stream)`: `NiNode::LoadBinary`.
pub fn load_binary(e: &mut Engine, this: Ptr, stream: u32) {
    e.call(NODE_LOAD_BINARY, &args![this, stream]);
}

// Typed from 00b4def0
/// `BSFadeNode::RegisterStreamables` (Xbox PDB), `thiscall(node, stream)`: whether
/// `NiNode::RegisterStreamables` answered a non-zero byte.
pub fn register_streamables(e: &mut Engine, this: Ptr, stream: u32) -> bool {
    e.call(NODE_REGISTER_STREAMABLES, &args![this, stream]).u8() != 0
}

// Typed from 00b4df10
/// `BSFadeNode::SaveBinary` (Xbox PDB), `thiscall(node, stream)`: `NiNode::SaveBinary`.
pub fn save_binary(e: &mut Engine, this: Ptr, stream: u32) {
    e.call(NODE_SAVE_BINARY, &args![this, stream]);
}

// Typed from 00b4df20
/// `BSFadeNode::IsEqual` (Xbox PDB), `thiscall(node, other)`: `NiNode::IsEqual`'s `EAX` as it is.
pub fn is_equal(e: &mut Engine, this: Ptr, other: u32) -> u32 {
    e.call(NODE_IS_EQUAL, &args![this, other]).u32()
}

// Typed from 00b4df30
/// `BSSimpleList<T>`'s clear, `thiscall(list)`: while the list has a next node, that node is taken out
/// (its next kept), its own list cleared, the node freed and its next linked in; then the item cleared.
pub fn simple_list_clear(e: &mut Engine, this: Ptr) {
    let list = this.addr();
    if get(e, list, 4) != 0 {
        loop {
            let node = get(e, list, 4);
            let next = get(e, node, 4);
            put(e, node, 4, 0);
            let node = get(e, list, 4);
            if node != 0 {
                typed_call!(FAMILY, 0x00b4_df30, simple_list_clear(e, Ptr::new(node)));
                e.call(MEMORY_DEALLOCATE, &args![MEMORY_MANAGER, node]);
            }
            put(e, list, 4, next);
            if next == 0 {
                break;
            }
        }
    }
    put(e, list, 0, 0);
}

// Typed from 00b4df80
/// `thiscall(node)`: the node's most alpha: the callback's answer (`011f9134`, `cdecl(node)`) rounded to
/// a float, or 1.0 without a callback.
pub fn max_alpha(e: &mut Engine, this: Ptr) -> f32 {
    let access = e.global::<u32>(MAX_ALPHA_ACCESS);
    if access != 0 {
        let value = e.call(access, &args![this]).st0;
        f32::from_bits(x87_quiet_bits(x87_store32(value)))
    } else {
        1.0
    }
}

// Typed from 00b4dfb0
/// `cdecl(object)`: when the object is set and its slot 0x10 (`IsFadeNode`) answers a node, flag
/// 0x20000 set in the node's flags.
pub fn mark_fade_node(e: &mut Engine, object: u32) {
    if object == 0 {
        return;
    }
    let node = e.vcall(object, 0x10, &args![]).u32();
    if node != 0 {
        let flags = get(e, node, FLAGS);
        put(e, node, FLAGS, flags | 0x2_0000);
    }
}

// Typed from 00b4e150
/// `BSFadeNode::BSFadeNode` (Xbox PDB), `thiscall(node)`: the `NiNode` constructed (with 0), the vtable,
/// both lists emptied, both distances the default one, flags 0x2c000 cleared, the bound array, type,
/// user data and the four fade floats cleared. Answers `this`.
pub fn construct(e: &mut Engine, this: Ptr) -> Ptr {
    e.call(NODE_CONSTRUCT, &args![this, 0u32]);
    let distance = x87_quiet_bits(e.global::<u32>(DEFAULT_DISTANCE));
    let t = this.addr();
    put(e, t, 0, FADE_NODE_VTABLE);
    for offset in [0xd4, 0xd8, 0xdc, 0xe0] {
        put(e, t, offset, 0);
    }
    put(e, t, NEAR, distance);
    let flags = get(e, t, FLAGS);
    put(e, t, FLAGS, flags & 0xfffd_3fff);
    put(e, t, FAR, distance);
    put(e, t, BOUND_ARRAY, 0);
    put(e, t, LAST_FADE, 0);
    put(e, t, MULT_TYPE, 0);
    put(e, t, CURRENT_FADE, 0);
    put(e, t, USER_DATA, 0);
    put(e, t, BOUND_RADIUS, 0);
    put(e, t, TIME_SINCE_UPDATE, 0);
    this
}

// Typed from 00b4e1e0
/// `BSFadeNode::~BSFadeNode`, `thiscall(node)`: the vtable, the room and portal lists cleared, then
/// again in their destructors' order (portals first), and the `NiNode` destructor.
pub fn destruct(e: &mut Engine, this: Ptr) {
    let t = this.addr();
    put(e, t, 0, FADE_NODE_VTABLE);
    let rooms = Ptr::new(t.wrapping_add(PARENT_ROOM_LIST));
    let portals = Ptr::new(t.wrapping_add(PARENT_PORTAL_LIST));
    for list in [rooms, portals, portals, rooms] {
        typed_call!(FAMILY, 0x00b4_df30, simple_list_clear(e, list));
    }
    e.call(NODE_DESTRUCT, &args![this]);
}

// Typed from 00b4ed40
/// `BSFadeNode`'s scalar deleting destructor, `thiscall(node, flags)`: the destructor, then with bit 0
/// the block back (the sized delete, 0xe4 bytes). Answers `this`.
pub fn deleting_destruct(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x00b4_e1e0, destruct(e, this));
    if flags & 1 != 0 {
        e.call(SIZED_DELETE, &args![this, FADE_NODE_SIZE]);
    }
    this
}

// Typed from 00b4eaa0
/// `BSFadeNode`'s create function (no arguments): a new node (0xe4 bytes, constructed), or 0 when the
/// allocation failed.
pub fn create(e: &mut Engine) -> Ptr {
    let block = e.call(NEW_OBJECT, &args![FADE_NODE_SIZE]).u32();
    if block != 0 {
        typed_call!(FAMILY, 0x00b4_e150, construct(e, Ptr::new(block)))
    } else {
        Ptr::new(0)
    }
}

// Typed from 00b4e270
/// `BSFadeNode::InitSDM` (Xbox PDB), no arguments: a new alpha property (0x1c bytes: the property
/// constructor, `NiAlphaProperty`'s vtable, flags 0xec, test reference 0) made the shared one (the old
/// released unless the same, the new referenced), bit 0 of its flags set; the animation name allocated
/// holding "FadeNode Anim" (0 when the allocation failed).
pub fn init_sdm(e: &mut Engine) {
    let property = e.call(NEW_OBJECT, &args![0x1cu32]).u32();
    if property != 0 {
        e.call(PROPERTY_CONSTRUCT, &args![property]);
        put(e, property, 0, ALPHA_PROPERTY_VTABLE);
        e.mem.set_u16(property.wrapping_add(0x18), 0xec);
        e.mem.set_u8(property.wrapping_add(0x1a), 0);
    }
    let old = e.global::<u32>(FADE_ALPHA);
    if old != property {
        if old != 0
            && e.call(INTERLOCKED_DECREMENT, &args![old.wrapping_add(4)])
                .u32()
                == 0
        {
            e.vcall(old, 4, &args![]);
        }
        e.set_global(FADE_ALPHA, property);
        if property != 0 {
            e.call(INTERLOCKED_INCREMENT, &args![property.wrapping_add(4)]);
        }
    }
    let alpha = e.global::<u32>(FADE_ALPHA);
    let flags = e.mem.u16(alpha.wrapping_add(0x18));
    e.mem.set_u16(alpha.wrapping_add(0x18), flags | 1);
    let name = e.call(MEMORY_ALLOCATE, &args![MEMORY_MANAGER, 4u32]).u32();
    if name != 0 {
        let handle = e
            .call(FIXED_STRING_FROM_TEXT, &args![FADE_NODE_ANIM_TEXT])
            .u32();
        put(e, name, 0, handle);
        e.set_global(FADE_NODE_ANIM_NAME, name);
    } else {
        e.set_global(FADE_NODE_ANIM_NAME, 0u32);
    }
}

// Typed from 00b4e380
/// `InitSDM`'s counterpart, no arguments: the shared alpha property released (`DeleteThis` at a count of
/// 0) and cleared when set; the animation name's handle released (its count at handle - 8, unless it is
/// the empty string's) and the name freed; the pointer cleared.
pub fn release_sdm(e: &mut Engine) {
    let alpha = e.global::<u32>(FADE_ALPHA);
    if alpha != 0 {
        if e.call(INTERLOCKED_DECREMENT, &args![alpha.wrapping_add(4)])
            .u32()
            == 0
        {
            e.vcall(alpha, 4, &args![]);
        }
        e.set_global(FADE_ALPHA, 0u32);
    }
    let name = e.global::<u32>(FADE_NODE_ANIM_NAME);
    if name != 0 {
        let handle = get(e, name, 0);
        if handle != e.global::<u32>(EMPTY_STRING_HANDLE) {
            e.call(INTERLOCKED_DECREMENT, &args![handle.wrapping_sub(8)]);
        }
        e.call(MEMORY_DEALLOCATE, &args![MEMORY_MANAGER, name]);
    }
    e.set_global(FADE_NODE_ANIM_NAME, 0u32);
}
