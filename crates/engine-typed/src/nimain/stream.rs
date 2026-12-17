//! `NiStream`: the Gamebryo model-file loader and saver (`NiStream::Load`, `LoadStream`,
//! `Save`, `SaveStream` and what they run), from the Xbox PDB's `NiMain` unit of the same name
//! (`crates/engine-gamebryo/src/units/nimain/nistream.rs`).
//!
//! The stream reads and writes through an `NiBinaryStream`: slot `+4` of its virtual table says
//! whether it is usable, `+8` seeks, `+0xC` gives the position and `+0x10` sets the endian swap;
//! the object also holds the read function (`+8`) and the write function (`+0xC`) as plain
//! function pointers, which the code calls as `function(stream, buffer, bytes, element sizes,
//! count)`, adding the byte count they return to the stream's position at `+4`.
//!
//! The pooled strings (`NiFixedString`) are handles to the characters; the reference count is
//! the word 8 bytes in front of them, and the handle at `[0109b220]` stands for the empty string
//! (never counted).
//!
//! No float maths: plain Rust over the guest memory.

use crate::image;
use engine_core::ptr::{Inline, Ptr};
use engine_core::types::{NiTArray, NiTPointerMap};
use engine_core::{args, entry, AbiFn, Engine};

/// Import slots of `InterlockedIncrement` and `InterlockedDecrement`.
const INTERLOCKED_INCREMENT: u32 = 0x00fd_f1c0;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;
/// The handle of the empty `NiFixedString`.
const EMPTY_FIXED_STRING: u32 = 0x0109_b220;
/// `NiStream::ms_pkLoaders` (Xbox PDB): the map from class name to the function that creates
/// an object of that class.
const LOADERS: u32 = 0x011f_4784;
/// `NiStream::ms_pkPostProcessFunctions` (Xbox PDB): the array of functions run on every
/// top-level object after a load.
const POST_PROCESS_FUNCTIONS: u32 = 0x011f_4788;
/// `NiStream::bUseDefaultPath` (Xbox PDB): a byte the constructor and the start-up function set
/// to 1.
const USE_DEFAULT_PATH: u32 = 0x011f_4780;

const STRCPY_S: u32 = 0x00ec_65a6;
const STRNCPY_S: u32 = 0x00ec_8d5f;
const STRTOK_S: u32 = 0x00ec_c5f8;
const ATOL: u32 = 0x00ec_a6d3;
const NI_PATH_STANDARDIZE: u32 = 0x00aa_2a00;
/// `NiMemStream`'s constructors over a buffer (`00aa2fb0`) and empty (`00aa2ff0`), its
/// destructor (`00aa2d30`) and the call that takes its buffer (`00aa2d60`).
const NI_MEM_STREAM_CONSTRUCT: u32 = 0x00aa_2fb0;
const NI_MEM_STREAM_CONSTRUCT_EMPTY: u32 = 0x00aa_2ff0;
const NI_MEM_STREAM_DESTRUCT: u32 = 0x00aa_2d30;
const NI_MEM_STREAM_TAKE_BUFFER: u32 = 0x00aa_2d60;
/// `NiTMapBase<..>::GetAt(key, pointer to the result) -> bool` on the loader map and the
/// registration map.
const MAP_GET_AT: u32 = 0x00a5_3c30;
/// `RemoveAt(key)` of the loader map.
const LOADER_MAP_REMOVE_AT: u32 = 0x00e9_1fd0;
/// `BSTexturePalette::SetTexture` (`00a61c50`, cdecl) and `GetTexture` (`00a61b90`, cdecl).
const TEXTURE_PALETTE_SET_TEXTURE: u32 = 0x00a6_1c50;
const TEXTURE_PALETTE_GET_TEXTURE: u32 = 0x00a6_1b90;
/// The dot `GetVersionFromString` splits a version at.
const TEXT_DOT: u32 = 0x0104_4c28;

// Virtual table slots of `NiStream`.
const SLOT_LOAD: u32 = 0x04;
const SLOT_SAVE: u32 = 0x10;
const SLOT_LOAD_STREAM: u32 = 0x3c;
const SLOT_SAVE_STREAM: u32 = 0x40;
/// `RegisterStreamables` of the objects (`NiObject` and its classes).
const OBJECT_SLOT_REGISTER_STREAMABLES: u32 = 0x54;
/// `IsValid` of the binary stream.
const STREAM_SLOT_IS_VALID: u32 = 0x04;

// Constants of the second part.
/// Import slots of `EnterCriticalSection` and `LeaveCriticalSection`.
const ENTER_CRITICAL_SECTION: u32 = 0x00fd_f05c;
const LEAVE_CRITICAL_SECTION: u32 = 0x00fd_f100;
/// The critical section (`NiStream::ms_kCleanupCriticalSection`, Xbox PDB) the stream's clean-up
/// functions hold.
const CLEANUP_CRITICAL_SECTION: u32 = 0x011f_4800;
/// The shared pool the node free list of the maps uses (`0040fbf0` locks it, `[011c5f80]` is the
/// lock, `[011c5f84]` its count, `[011c5f58]` the free list).
const POOL_LOCK: u32 = 0x011c_5f80;
const POOL_LOCK_COUNT: u32 = 0x011c_5f84;
const POOL_FREE_LIST: u32 = 0x011c_5f58;
const POOL_LOCK_FUNCTION: u32 = 0x0040_fbf0;
/// `NiTPointerListBase::AddHead`'s node allocator (`0043a010`).
const POOL_ALLOCATE_NODE: u32 = 0x0043_a010;
/// The memory manager singleton with its `Allocate` and `Deallocate` (`thiscall`, one word).
const MEMORY_MANAGER: u32 = 0x011f_6238;
const MEMORY_MANAGER_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_MANAGER_DEALLOCATE: u32 = 0x00aa_4060;
/// `00aa1070`/`00aa10f0`: the cdecl allocate and free wrappers.
const ALLOCATE: u32 = 0x00aa_1070;
const FREE: u32 = 0x00aa_10f0;
const VECTOR_CONSTRUCTOR_ITERATOR: u32 = 0x0040_1050;
/// `NiFixedString::NiFixedString()` (`007613f0`), the element constructor of the fixed strings.
const FIXED_STRING_CONSTRUCTOR: u32 = 0x0076_13f0;
const NI_FILE_GET_FILE: u32 = 0x00aa_1a20;
/// `NiTLargeArray<NiPointer<NiObject>>::SetAt`, `__thiscall(index, pointer to the NiPointer)`.
const LARGE_ARRAY_SET_AT: u32 = 0x00cc_1a10;
/// `NiTSet<..>::Realloc` (`__thiscall(new capacity)`).
const SET_REALLOC: u32 = 0x00a3_11e0;
/// The `__thiscall(size)` that sizes the object sizes array.
const SIZES_ARRAY_SET_SIZE: u32 = 0x0086_4280;
/// `RemoveAll` of the maps.
const MAP_REMOVE_ALL: u32 = 0x00b6_01a0;
/// The runtime class record of `NiNode`, the class [`fix_old_node_flags`] looks for.
const NODE_CLASS_RECORD: u32 = 0x011f_4280;
/// The "Cannot open file." text and the four bytes `SaveFixedString` writes for an empty string
/// (all ones).
const TEXT_CANNOT_OPEN_FILE: u32 = 0x0109_bd70;
const NO_STRING_INDEX: u32 = 0x0109_bc30;
/// `m_uiLastError`'s "cannot open" code and the size of the error message buffer.
const ERROR_CANNOT_OPEN: u32 = 1;
const ERROR_MESSAGE_SIZE: u32 = 0x104;
/// `DeleteThis` of the reference-counted objects.
const SLOT_DELETE_THIS: u32 = 0x04;
/// `SaveLinkID` of the stream.
const SLOT_SAVE_LINK_ID: u32 = 0x30;
/// `GetRTTI` and `AsNode` of the objects.
const OBJECT_SLOT_GET_RTTI: u32 = 0x08;
const OBJECT_SLOT_AS_NODE: u32 = 0x0c;
/// The binary stream's `Seek` and `GetPosition` slots, and its read and write function pointers.
const STREAM_SLOT_SEEK: u32 = 0x08;
const STREAM_SLOT_GET_POSITION: u32 = 0x0c;
const STREAM_READ_FUNCTION: u32 = 0x08;
const STREAM_WRITE_FUNCTION: u32 = 0x0c;
/// The maps' `Hash`, `KeysEqual` and `SetValue` slots, and `bCopyKeys`, the byte at `+0x10` of the
/// string maps.
const MAP_SLOT_HASH: u32 = 0x04;
const MAP_SLOT_KEYS_EQUAL: u32 = 0x08;
const MAP_SLOT_SET_VALUE: u32 = 0x0c;
const MAP_COPY_KEYS: u32 = 0x10;
/// The virtual tables the destructors write (named by the class the object is, where the code
/// and the Xbox PDB agree; otherwise by role).
const GROUPS_ARRAY_BASE_VTABLE: u32 = 0x0109_bc3c;
const REGISTER_MAP_BASE_VTABLE: u32 = 0x0109_bc64;
const REGISTER_MAP_VTABLE: u32 = 0x0109_bd54;
const LOADER_MAP_ROOT_VTABLE: u32 = 0x0109_bc84;
const LOADER_MAP_MIDDLE_VTABLE: u32 = 0x0109_bca4;
const LOADER_MAP_BASE_VTABLE: u32 = 0x0109_bcc4;
const NAME_MAP_ROOT_VTABLE: u32 = 0x0109_bcec;
const NAME_MAP_MIDDLE_VTABLE: u32 = 0x0109_bd0c;
const NAME_MAP_BASE_VTABLE: u32 = 0x0109_bd2c;

image! {
    /// `NiTLargeArray<T>` (Xbox PDB), 0x18 bytes: vtable, element pointer and four counts.
    pub struct NiTLargeArray / NiTLargeArrayImage: 0x18 {
        0x00 m_vtable: u32,
        /// `m_pBase` (Xbox PDB): the elements, 4 bytes each here.
        0x04 m_pBase: u32,
        /// `m_uiMaxSize` (Xbox PDB): capacity.
        0x08 m_uiMaxSize: u32,
        /// `m_uiSize` (Xbox PDB): one past the highest used index.
        0x0c m_uiSize: u32,
        /// `m_uiESize` (Xbox PDB): number of non-empty elements.
        0x10 m_uiESize: u32,
        /// `m_uiGrowBy` (Xbox PDB).
        0x14 m_uiGrowBy: u32,
    }

    /// `NiTPrimitiveSet<unsigned int>` (Xbox PDB), 0xc bytes (no vtable).
    pub struct NiTPrimitiveSet / NiTPrimitiveSetImage: 0xc {
        /// `m_pBase` (Xbox PDB).
        0x00 m_pBase: u32,
        /// `m_uiAlloced` (Xbox PDB): capacity.
        0x04 m_uiAlloced: u32,
        /// `m_uiUsed` (Xbox PDB).
        0x08 m_uiUsed: u32,
    }

    /// `NiStream` (Xbox PDB), 0x5c4 bytes; the PC offsets match the PDB's.
    pub struct NiStream / NiStreamImage: 0x5c4 {
        0x000 m_vtable: u32,
        /// `m_BSStreamHeader.uiVersion` (Xbox PDB).
        0x004 m_BSStreamHeader: u32,
        /// `m_BSStreamHeader.pAuthor` (Xbox PDB), 64 characters.
        0x008 pAuthor: [u8; 0x40],
        /// `m_BSStreamHeader.pProcessScript` (Xbox PDB), 64 characters.
        0x048 pProcessScript: [u8; 0x40],
        /// `m_BSStreamHeader.pExportScript` (Xbox PDB), 64 characters.
        0x088 pExportScript: [u8; 0x40],
        /// `m_kGroups` (Xbox PDB): `NiTPrimitiveArray<NiObjectGroup*>`.
        0x0c8 m_kGroups: Inline<NiTArray> = [u8; 0x10],
        /// `m_uiNifFileVersion` (Xbox PDB).
        0x0d8 m_uiNifFileVersion: u32,
        /// `m_uiNifFileUserDefinedVersion` (Xbox PDB).
        0x0dc m_uiNifFileUserDefinedVersion: u32,
        /// `m_acFileName` (Xbox PDB), 260 characters.
        0x0e0 m_acFileName: [u8; 0x104],
        /// `m_bSaveLittleEndian` (Xbox PDB).
        0x1e4 m_bSaveLittleEndian: u8,
        /// `m_bSourceIsLittleEndian` (Xbox PDB).
        0x1e5 m_bSourceIsLittleEndian: u8,
        0x1e6 padding_1e6: [u8; 6],
        /// `m_kObjects` (Xbox PDB): `NiTLargeObjectArray<NiPointer<NiObject>>`.
        0x1ec m_kObjects: Inline<NiTLargeArray> = NiTLargeArrayImage,
        /// `m_kObjectSizes` (Xbox PDB): `NiTLargePrimitiveArray<unsigned int>`.
        0x204 m_kObjectSizes: Inline<NiTLargeArray> = NiTLargeArrayImage,
        /// `m_kTopObjects` (Xbox PDB).
        0x21c m_kTopObjects: Inline<NiTLargeArray> = NiTLargeArrayImage,
        /// `m_kFixedStrings` (Xbox PDB): `NiTLargeObjectArray<NiFixedString>`.
        0x234 m_kFixedStrings: Inline<NiTLargeArray> = NiTLargeArrayImage,
        /// `m_pkIstr` (Xbox PDB): the stream being read.
        0x24c m_pkIstr: u32,
        /// `m_pkOstr` (Xbox PDB): the stream being written.
        0x250 m_pkOstr: u32,
        /// `m_kLinkIDs` (Xbox PDB).
        0x254 m_kLinkIDs: Inline<NiTPrimitiveSet> = NiTPrimitiveSetImage,
        /// `m_uiLinkIndex` (Xbox PDB).
        0x260 m_uiLinkIndex: u32,
        /// `m_kLinkIDBlocks` (Xbox PDB).
        0x264 m_kLinkIDBlocks: Inline<NiTPrimitiveSet> = NiTPrimitiveSetImage,
        /// `m_uiLinkBlockIndex` (Xbox PDB).
        0x270 m_uiLinkBlockIndex: u32,
        /// `m_kRegisterMap` (Xbox PDB): `NiTPointerMap<NiObject const*, unsigned int>`.
        0x274 m_kRegisterMap: Inline<NiTPointerMap> = [u8; 0x10],
        0x284 padding_284: [u8; 8],
        /// `m_eBackgroundLoadStatus` (Xbox PDB).
        0x28c m_eBackgroundLoadStatus: u32,
        0x290 padding_290: u32,
        /// `m_uiLoad` (Xbox PDB): index of the next object to load.
        0x294 m_uiLoad: u32,
        /// `m_uiLink` (Xbox PDB): index of the next object to link.
        0x298 m_uiLink: u32,
        /// `m_uiPostLink` (Xbox PDB): index of the next object to post-link.
        0x29c m_uiPostLink: u32,
        /// `m_pkThread` (Xbox PDB).
        0x2a0 m_pkThread: u32,
        /// `m_pkBGLoadProc` (Xbox PDB).
        0x2a4 m_pkBGLoadProc: u32,
        /// `m_ePriority` (Xbox PDB).
        0x2a8 m_ePriority: u32,
        /// `m_kAffinity` (Xbox PDB), two words.
        0x2ac m_kAffinity: [u32; 2],
        0x2b4 padding_2b4: [u8; 0x104],
        /// `m_uiLastError` (Xbox PDB).
        0x3b8 m_uiLastError: u32,
        /// `m_acLastErrorMessage` (Xbox PDB), 260 characters.
        0x3bc m_acLastErrorMessage: [u8; 0x104],
        /// `m_acFilePath` (Xbox PDB), 260 characters.
        0x4c0 m_acFilePath: [u8; 0x104],
    }
}

// ---------------------------------------------------------------------------
// Helpers shared by the functions of this unit.

fn empty_handle(e: &Engine) -> u32 {
    e.global(EMPTY_FIXED_STRING)
}

/// Counts one more reference to a pooled string.
fn handle_add_ref(e: &mut Engine, handle: u32) {
    e.call(INTERLOCKED_INCREMENT, &args![handle.wrapping_sub(8)]);
}

/// Drops one reference to a pooled string.
fn handle_release(e: &mut Engine, handle: u32) {
    e.call(INTERLOCKED_DECREMENT, &args![handle.wrapping_sub(8)]);
}

// ---------------------------------------------------------------------------

// Typed from 00a632e0
/// `NiStream::SetLastError` (Xbox PDB): stores the error code.
pub fn set_last_error(e: &mut Engine, this: Ptr<NiStream>, error: u32) {
    e.set(this, NiStream::m_uiLastError, error);
}

// Typed from 00a632f0
/// `NiStream::Load` (Xbox PDB) from a memory buffer: wraps the buffer in an `NiMemStream` (a
/// 0x24-byte local) and loads from it through virtual function `+4`, whose result it returns.
pub fn load_from_buffer(e: &mut Engine, this: Ptr<NiStream>, buffer: u32, size: u32) -> u8 {
    e.with_stack(0x24, |e, memory_stream| {
        e.call(NI_MEM_STREAM_CONSTRUCT, &args![memory_stream, buffer, size]);
        let loaded = e.vcall(this.addr(), SLOT_LOAD, &args![memory_stream]).u8();
        e.call(NI_MEM_STREAM_DESTRUCT, &args![memory_stream]);
        loaded
    })
}

// Typed from 00a63330
/// `NiStream::Load` (Xbox PDB) from a binary stream: when the stream says it is usable (slot
/// `+4`) it becomes `m_pkIstr` for the length of the call to `LoadStream` (slot `+0x3c`), whose
/// result is returned. An unusable stream clears `m_pkIstr` and fails.
pub fn load_from_stream(e: &mut Engine, this: Ptr<NiStream>, stream: Ptr) -> u8 {
    let usable = e
        .vcall(stream.addr(), STREAM_SLOT_IS_VALID, &args![])
        .bool();
    if !usable {
        e.set(this, NiStream::m_pkIstr, 0);
        return 0;
    }
    e.set(this, NiStream::m_pkIstr, stream.addr());
    let loaded = e.vcall(this.addr(), SLOT_LOAD_STREAM, &args![]).u8();
    e.set(this, NiStream::m_pkIstr, 0);
    loaded
}

// Typed from 00a63380
/// `NiStream::Save` (Xbox PDB) to a binary stream: it becomes `m_pkOstr` for the length of the
/// call to `SaveStream` (slot `+0x40`), whose `AL` is returned.
pub fn save_to_stream(e: &mut Engine, this: Ptr<NiStream>, stream: Ptr) -> u8 {
    e.set(this, NiStream::m_pkOstr, stream.addr());
    let saved = e.vcall(this.addr(), SLOT_SAVE_STREAM, &args![]).u8();
    e.set(this, NiStream::m_pkOstr, 0);
    saved
}

// Typed from 00a633b0
/// `NiStream::SetTexture` (Xbox PDB): `BSTexturePalette::SetTexture(texture, 0)`; the stream
/// itself (`ECX`) is not used.
pub fn set_texture(e: &mut Engine, _this: Ptr<NiStream>, texture: u32) {
    e.call(TEXTURE_PALETTE_SET_TEXTURE, &args![texture, 0u32]);
}

// Typed from 00a633d0
/// `NiStream::GetTexture` (Xbox PDB): `BSTexturePalette::GetTexture(key, out)`, whose `AL` is
/// returned; the stream itself (`ECX`) is not used.
pub fn get_texture(e: &mut Engine, _this: Ptr<NiStream>, key: u32, out: Ptr) -> u8 {
    e.call(TEXTURE_PALETTE_GET_TEXTURE, &args![key, out]).u8()
}

// Typed from 00a633f0
/// The index of a fixed string (the `NiFixedString` at `string`) in the stream's table of fixed
/// strings: `0xffffffff` for the empty string or when it is not there.
pub fn fixed_string_index(e: &mut Engine, this: Ptr<NiStream>, string: Ptr) -> u32 {
    let handle = e.mem.u32(string.addr());
    if handle == empty_handle(e) {
        return u32::MAX;
    }
    let strings = this.at(NiStream::m_kFixedStrings);
    let count = e.get(strings, NiTLargeArray::m_uiSize);
    let base = e.get(strings, NiTLargeArray::m_pBase);
    (0..count)
        .find(|&index| e.mem.u32(base.wrapping_add(index.wrapping_mul(4))) == handle)
        .unwrap_or(u32::MAX)
}

// Typed from 00a63430
/// `NiStream::GetObjectFromLinkID` (Xbox PDB): takes the next link id of the stream
/// (`m_uiLinkIndex`) and returns the object it names, null for the id `0xffffffff`.
pub fn get_object_from_link_id(e: &mut Engine, this: Ptr<NiStream>) -> u32 {
    let index = e.get(this, NiStream::m_uiLinkIndex);
    e.set(this, NiStream::m_uiLinkIndex, index.wrapping_add(1));
    let ids = e.get(this.at(NiStream::m_kLinkIDs), NiTPrimitiveSet::m_pBase);
    let id = e.mem.u32(ids.wrapping_add(index.wrapping_mul(4)));
    if id == u32::MAX {
        return 0;
    }
    let objects = e.get(this.at(NiStream::m_kObjects), NiTLargeArray::m_pBase);
    e.mem.u32(objects.wrapping_add(id.wrapping_mul(4)))
}

// Typed from 00a63460
/// `NiStream::GetNumberOfLinkIDs` (Xbox PDB): takes the next entry of the link id block counts
/// (`m_uiLinkBlockIndex`).
pub fn get_number_of_link_ids(e: &mut Engine, this: Ptr<NiStream>) -> u32 {
    let index = e.get(this, NiStream::m_uiLinkBlockIndex);
    e.set(this, NiStream::m_uiLinkBlockIndex, index.wrapping_add(1));
    let blocks = e.get(this.at(NiStream::m_kLinkIDBlocks), NiTPrimitiveSet::m_pBase);
    e.mem.u32(blocks.wrapping_add(index.wrapping_mul(4)))
}

// Typed from 00a63480
/// `NiStream::GetLinkIDFromObject` (Xbox PDB): the id the registration map (`m_kRegisterMap`)
/// has for an object, `0xffffffff` for a null object or one that is not registered.
pub fn get_link_id_from_object(e: &mut Engine, this: Ptr<NiStream>, object: u32) -> u32 {
    if object == 0 {
        return u32::MAX;
    }
    e.with_stack(4, |e, id| {
        e.mem.set_u32(id.addr(), u32::MAX);
        let map = this.at(NiStream::m_kRegisterMap);
        e.call(MAP_GET_AT, &args![map, object, id]);
        e.mem.u32(id.addr())
    })
}

// Typed from 00a634b0
/// Creates an object of the class with this name (cdecl): looks the name up in the loader map and
/// returns what the creation function returns, 0 when there is no such class.
pub fn create_object(e: &mut Engine, name: u32) -> u32 {
    e.with_stack(4, |e, function| {
        let loaders = e.mem.u32(LOADERS);
        if !e.call(MAP_GET_AT, &args![loaders, name, function]).bool() {
            return 0;
        }
        let creator = e.mem.u32(function.addr());
        e.call(creator, &args![]).u32()
    })
}

// Typed from 00a634e0
/// `NiStream::GetGroupFromID` (Xbox PDB): element `id` of the groups array.
pub fn get_group_from_id(e: &mut Engine, this: Ptr<NiStream>, id: u32) -> u32 {
    let groups = e.get(this.at(NiStream::m_kGroups), NiTArray::m_pBase);
    e.mem.u32(groups.wrapping_add(id.wrapping_mul(4)))
}

// Typed from 00a634f0
/// The index of a group in the groups array, 0 when it is not there.
pub fn group_index(e: &mut Engine, this: Ptr<NiStream>, group: u32) -> u32 {
    let groups = this.at(NiStream::m_kGroups);
    let count = u32::from(e.get(groups, NiTArray::m_usSize));
    let base = e.get(groups, NiTArray::m_pBase);
    (0..count)
        .find(|&index| e.mem.u32(base.wrapping_add(index.wrapping_mul(4))) == group)
        .unwrap_or(0)
}

// Typed from 00a63520
/// Removes a class name from the loader map (cdecl): `RemoveAt` on `ms_pkLoaders`, whose result
/// is returned.
pub fn unregister_loader(e: &mut Engine, name: u32) -> u32 {
    let loaders = e.mem.u32(LOADERS);
    e.call(LOADER_MAP_REMOVE_AT, &args![loaders, name]).u32()
}

// Typed from 00a63540
/// Removes a function from the post process array (cdecl): the first element equal to it is
/// cleared (the count of used elements goes down by one when it was set) and, when it was the
/// last used slot, the size goes down by one.
pub fn unregister_post_process_function(e: &mut Engine, function: u32) {
    let array = Ptr::<NiTArray>::new(e.mem.u32(POST_PROCESS_FUNCTIONS));
    let size = u32::from(e.get(array, NiTArray::m_usSize));
    let base = e.get(array, NiTArray::m_pBase);
    let Some(index) =
        (0..size).find(|&index| e.mem.u32(base.wrapping_add(index.wrapping_mul(4))) == function)
    else {
        return;
    };
    if index >= u32::from(e.get(array, NiTArray::m_usSize)) {
        return;
    }
    let slot = e
        .get(array, NiTArray::m_pBase)
        .wrapping_add(index.wrapping_mul(4));
    let old = e.mem.u32(slot);
    e.mem.set_u32(slot, 0);
    if old != 0 {
        let count = e.get(array, NiTArray::m_usESize);
        e.set(array, NiTArray::m_usESize, count.wrapping_sub(1));
    }
    let last = e.get(array, NiTArray::m_usSize).wrapping_sub(1);
    if index == u32::from(last) {
        e.set(array, NiTArray::m_usSize, last);
    }
}

// Typed from 00a635b0
/// `NiStream::RegisterObjects` (Xbox PDB): asks every top-level object to register itself and
/// its children with this stream (virtual function `+0x54`, `RegisterStreamables`). The count is
/// read again after each call.
pub fn register_objects(e: &mut Engine, this: Ptr<NiStream>) {
    let top = this.at(NiStream::m_kTopObjects);
    let mut index = 0u32;
    while index < e.get(top, NiTLargeArray::m_uiSize) {
        let base = e.get(top, NiTLargeArray::m_pBase);
        let object = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
        e.vcall(object, OBJECT_SLOT_REGISTER_STREAMABLES, &args![this]);
        index += 1;
    }
}

// Typed from 00a635e0
/// `NiStream::Save` (Xbox PDB) to a memory buffer: saves into an empty `NiMemStream` (a
/// 0x24-byte local) through virtual function `+0x10`, writes the end of the written data
/// (`+0x18`) to `*size` and takes the stream's buffer into `*buffer`. Returns the save's result.
pub fn save_to_buffer(e: &mut Engine, this: Ptr<NiStream>, buffer: Ptr, size: Ptr) -> u8 {
    e.with_stack(0x24, |e, memory_stream| {
        e.call(NI_MEM_STREAM_CONSTRUCT_EMPTY, &args![memory_stream]);
        let saved = e.vcall(this.addr(), SLOT_SAVE, &args![memory_stream]).u8();
        let end = e.mem.u32(memory_stream.addr().wrapping_add(0x18));
        e.mem.set_u32(size.addr(), end);
        let data = e
            .call(NI_MEM_STREAM_TAKE_BUFFER, &args![memory_stream])
            .u32();
        e.mem.set_u32(buffer.addr(), data);
        e.call(NI_MEM_STREAM_DESTRUCT, &args![memory_stream]);
        saved
    })
}

// Typed from 00a63630
/// `NiStream::GetVersionFromString` (Xbox PDB, cdecl): copies the text into a 16-byte local,
/// splits it at dots (`strtok_s`) and packs the numbers into a version, the first in the top
/// byte: "20.2.0.7" is `0x14020007`. The shift count steps down by 8 from 24 and the processor
/// takes it modulo 32, so a fifth number is shifted by 24 again.
pub fn get_version_from_string(e: &mut Engine, text: Ptr) -> u32 {
    e.with_stack(0x14, |e, locals| {
        let copy = locals;
        let context = locals.byte_add(0x10);
        e.call(STRCPY_S, &args![copy, 0x10u32, text]);
        let mut shift: u32 = 0x18;
        let mut version = 0u32;
        let mut token = e.call(STRTOK_S, &args![copy, TEXT_DOT, context]).u32();
        while token != 0 {
            let number = e.call(ATOL, &args![token]).u32();
            version |= number << (shift & 31);
            shift = shift.wrapping_sub(8);
            token = e.call(STRTOK_S, &args![0u32, TEXT_DOT, context]).u32();
        }
        version
    })
}

// Typed from 00a636b0
/// Hands out the default path once: while `bUseDefaultPath` is set, copies the stream's file
/// path (at most 0x103 characters) into the 0x104-byte buffer and clears the flag. The second
/// stack word is not read.
pub fn take_default_path(e: &mut Engine, this: Ptr<NiStream>, buffer: Ptr, _unused: u32) -> bool {
    if e.mem.u8(USE_DEFAULT_PATH) == 0 {
        return false;
    }
    let path = this.byte_add(NiStream::m_acFilePath.off);
    e.call(STRNCPY_S, &args![buffer, 0x104u32, path, 0x103u32]);
    e.mem.set_u8(USE_DEFAULT_PATH, 0);
    true
}

// Typed from 00a636f0
/// Sets the stream's file path: a non-empty text is copied (at most 0x103 characters) and
/// standardized (`NiPath::Standardize`); a null or empty one empties the path.
pub fn set_file_path(e: &mut Engine, this: Ptr<NiStream>, path: Ptr) {
    let destination = this.byte_add(NiStream::m_acFilePath.off);
    if !path.is_null() && e.mem.u8(path.addr()) != 0 {
        e.call(STRNCPY_S, &args![destination, 0x104u32, path, 0x103u32]);
        e.call(NI_PATH_STANDARDIZE, &args![destination]);
    } else {
        e.mem.set_u8(destination.addr(), 0);
    }
}

// Typed from 00a63730
/// `NiTLargeObjectArray<NiFixedString>::SetAt` (instance in this unit): keeps the used size
/// (index + 1 when the index is past it) and the count of non-empty elements, takes a reference
/// on the new string and drops the one on the old, then stores the handle at `*value`.
pub fn fixed_strings_set_at(e: &mut Engine, this: Ptr<NiTLargeArray>, index: u32, value: Ptr) {
    let handle = e.mem.u32(value.addr());
    let empty = empty_handle(e);
    let used = e.get(this, NiTLargeArray::m_uiSize);
    let count = e.get(this, NiTLargeArray::m_uiESize);
    if index >= used {
        e.set(this, NiTLargeArray::m_uiSize, index.wrapping_add(1));
        if handle != empty {
            e.set(this, NiTLargeArray::m_uiESize, count.wrapping_add(1));
        }
    } else {
        let base = e.get(this, NiTLargeArray::m_pBase);
        let old = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
        if handle != empty {
            if old == empty {
                e.set(this, NiTLargeArray::m_uiESize, count.wrapping_add(1));
            }
        } else if old != empty {
            e.set(this, NiTLargeArray::m_uiESize, count.wrapping_sub(1));
        }
    }
    let base = e.get(this, NiTLargeArray::m_pBase);
    let slot = base.wrapping_add(index.wrapping_mul(4));
    if e.mem.u32(slot) != handle {
        if handle != empty_handle(e) {
            handle_add_ref(e, handle);
        }
        let old = e.mem.u32(slot);
        if old != empty_handle(e) {
            handle_release(e, old);
        }
        e.mem.set_u32(slot, handle);
    }
}

// Typed from 00a637d0
/// `NiTLargeObjectArray<NiFixedString>::RemoveAll` (instance in this unit): every non-empty
/// element is replaced by the empty string (its reference dropped), and the size and the count
/// of used elements go to 0. The temporary `NiFixedString` of each assignment is destroyed
/// against the empty handle as it reads then.
pub fn fixed_strings_remove_all(e: &mut Engine, this: Ptr<NiTLargeArray>) {
    if e.get(this, NiTLargeArray::m_uiSize) != 0 {
        let mut empty = empty_handle(e);
        let mut index = 0u32;
        loop {
            let base = e.get(this, NiTLargeArray::m_pBase);
            let slot = base.wrapping_add(index.wrapping_mul(4));
            let handle = e.mem.u32(slot);
            let temporary = empty;
            if handle != empty {
                handle_release(e, handle);
                e.mem.set_u32(slot, empty);
                empty = empty_handle(e);
                if temporary != empty {
                    handle_release(e, temporary);
                    empty = empty_handle(e);
                }
            }
            index = index.wrapping_add(1);
            if index >= e.get(this, NiTLargeArray::m_uiSize) {
                break;
            }
        }
    }
    e.set(this, NiTLargeArray::m_uiSize, 0);
    e.set(this, NiTLargeArray::m_uiESize, 0);
}

// Typed from 00a63840
/// The hash function of the pointer maps: the key modulo the number of buckets. A map without
/// buckets divides by zero, as the processor would trap on.
pub fn pointer_map_hash(e: &mut Engine, this: Ptr<NiTPointerMap>, key: u32) -> u32 {
    key % e.get(this, NiTPointerMap::m_uiHashSize)
}

// ---------------------------------------------------------------------------
// Part 2: the maps' destructors and nodes, the loads and saves through a file, the save tables,
// the object arrays and the link ids.

/// Writes `bytes` from `buffer` to the stream being saved.
fn write_from(e: &mut Engine, this: Ptr<NiStream>, buffer: u32, bytes: u32, element_size: u32) {
    let stream = e.get(this, NiStream::m_pkOstr);
    stream_transfer(
        e,
        stream,
        STREAM_WRITE_FUNCTION,
        buffer,
        bytes,
        element_size,
    );
}

/// Reads `bytes` into `buffer` from the stream being loaded.
fn read_into(e: &mut Engine, this: Ptr<NiStream>, buffer: u32, bytes: u32, element_size: u32) {
    let stream = e.get(this, NiStream::m_pkIstr);
    stream_transfer(e, stream, STREAM_READ_FUNCTION, buffer, bytes, element_size);
}

/// Calls the stream's read or write function pointer once (`function(stream, buffer, bytes,
/// element sizes, 1)`, `sizes` pointing at a local with `element_size`) and adds the byte count it
/// returns to the stream's position.
fn stream_transfer(
    e: &mut Engine,
    stream: u32,
    member: u32,
    buffer: u32,
    bytes: u32,
    element_size: u32,
) {
    e.with_stack(4, |e, sizes| {
        e.mem.set_u32(sizes.addr(), element_size);
        let function = e.mem.u32(stream.wrapping_add(member));
        let done = e
            .call(function, &args![stream, buffer, bytes, sizes, 1u32])
            .u32();
        let position = e.mem.u32(stream.wrapping_add(4));
        e.mem
            .set_u32(stream.wrapping_add(4), position.wrapping_add(done));
    });
}

/// Reads a four-byte value into a zeroed local.
fn read_u32(e: &mut Engine, this: Ptr<NiStream>) -> u32 {
    e.with_stack(4, |e, local| {
        read_into(e, this, local.addr(), 4, 4);
        e.mem.u32(local.addr())
    })
}

/// Writes a four-byte value held in a local.
fn write_u32(e: &mut Engine, this: Ptr<NiStream>, value: u32) {
    e.with_stack(4, |e, local| {
        e.mem.set_u32(local.addr(), value);
        write_from(e, this, local.addr(), 4, 4);
    });
}

fn free(e: &mut Engine, block: u32) {
    e.call(FREE, &args![block]);
}

fn ni_allocate(e: &mut Engine, size: u32) -> u32 {
    e.call(ALLOCATE, &args![size]).u32()
}

/// `MemoryManager::Allocate` on the singleton.
fn manager_allocate(e: &mut Engine, size: u32) -> u32 {
    e.call(MEMORY_MANAGER_ALLOCATE, &args![MEMORY_MANAGER, size])
        .u32()
}

/// `MemoryManager::Deallocate` on the singleton (what `operator delete` does).
fn manager_deallocate(e: &mut Engine, block: u32) {
    e.call(MEMORY_MANAGER_DEALLOCATE, &args![MEMORY_MANAGER, block]);
}

/// `InterlockedIncrement` of the reference count at `+4`.
fn add_ref(e: &mut Engine, object: u32) {
    if object != 0 {
        e.call(INTERLOCKED_INCREMENT, &args![object.wrapping_add(4)]);
    }
}

/// `InterlockedDecrement` of the reference count at `+4`; `DeleteThis` (slot 4) runs when it
/// reaches zero.
fn release(e: &mut Engine, object: u32) {
    if object == 0 {
        return;
    }
    let count = e
        .call(INTERLOCKED_DECREMENT, &args![object.wrapping_add(4)])
        .u32();
    if count == 0 {
        e.vcall(object, SLOT_DELETE_THIS, &args![]);
    }
}

/// Appends a value to a `NiTPrimitiveSet<unsigned int>`: doubles the capacity (1 from 0) through
/// `Realloc` when it is full.
fn set_add(e: &mut Engine, set: Ptr<NiTPrimitiveSet>, value: u32) {
    let capacity = e.get(set, NiTPrimitiveSet::m_uiAlloced);
    if e.get(set, NiTPrimitiveSet::m_uiUsed) == capacity {
        let grown = if capacity == 0 {
            1
        } else {
            capacity.wrapping_add(capacity)
        };
        e.call(SET_REALLOC, &args![set, grown]);
    }
    let used = e.get(set, NiTPrimitiveSet::m_uiUsed);
    let base = e.get(set, NiTPrimitiveSet::m_pBase);
    e.mem
        .set_u32(base.wrapping_add(used.wrapping_mul(4)), value);
    e.set(set, NiTPrimitiveSet::m_uiUsed, used.wrapping_add(1));
}

/// The inlined `NiTLargePrimitiveArray<unsigned int>::SetAt` of the object sizes: grows the used
/// size to `index + 1` when the index is past it, keeps the count of non-zero elements, stores the
/// value.
fn sizes_set_at(e: &mut Engine, sizes: Ptr<NiTLargeArray>, index: u32, value: u32) {
    let used = e.get(sizes, NiTLargeArray::m_uiSize);
    let base = e.get(sizes, NiTLargeArray::m_pBase);
    let count = e.get(sizes, NiTLargeArray::m_uiESize);
    if index >= used {
        e.set(sizes, NiTLargeArray::m_uiSize, index.wrapping_add(1));
        if value != 0 {
            e.set(sizes, NiTLargeArray::m_uiESize, count.wrapping_add(1));
        }
    } else {
        let old = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
        if value != 0 {
            if old == 0 {
                e.set(sizes, NiTLargeArray::m_uiESize, count.wrapping_add(1));
            }
        } else if old != 0 {
            e.set(sizes, NiTLargeArray::m_uiESize, count.wrapping_sub(1));
        }
    }
    let base = e.get(sizes, NiTLargeArray::m_pBase);
    e.mem
        .set_u32(base.wrapping_add(index.wrapping_mul(4)), value);
}

/// What the scalar deleting destructors share after their body: frees the object through the
/// memory manager when bit 0 of the flags is set.
fn delete_if_flagged(e: &mut Engine, this: u32, flags: u32) {
    if flags & 1 != 0 {
        manager_deallocate(e, this);
    }
}

/// The body both string-keyed pointer-map destructors share: when the map copies its keys
/// (`+0x10`), frees every node's key (`+4`) bucket by bucket.
fn free_copied_keys(e: &mut Engine, this: Ptr<NiTPointerMap>) {
    if e.mem.u8(this.addr().wrapping_add(MAP_COPY_KEYS)) == 0 {
        return;
    }
    let buckets = e.get(this, NiTPointerMap::m_uiHashSize);
    for bucket in 0..buckets {
        let table = e.get(this, NiTPointerMap::m_ppkHashTable);
        let mut node = e.mem.u32(table.wrapping_add(bucket.wrapping_mul(4)));
        while node != 0 {
            let key = e.mem.u32(node.wrapping_add(4));
            let next = e.mem.u32(node);
            free(e, key);
            node = next;
        }
    }
}

/// A string map's destructor body: frees the copied keys under `base`, then `RemoveAll` under the
/// `middle` and `root` virtual tables, then the bucket array.
fn string_map_destruct(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    base: u32,
    middle: u32,
    root: u32,
) {
    e.mem.set_u32(this.addr(), base);
    free_copied_keys(e, this);
    remove_all_twice(e, this, middle, root);
}

/// `RemoveAll` under each of two virtual tables, then the bucket array freed.
fn remove_all_twice(e: &mut Engine, this: Ptr<NiTPointerMap>, first: u32, second: u32) {
    e.mem.set_u32(this.addr(), first);
    e.call(MAP_REMOVE_ALL, &args![this]);
    remove_all_once(e, this, second);
}

/// `RemoveAll` under one virtual table, then the bucket array freed.
fn remove_all_once(e: &mut Engine, this: Ptr<NiTPointerMap>, vtable: u32) {
    e.mem.set_u32(this.addr(), vtable);
    e.call(MAP_REMOVE_ALL, &args![this]);
    let table = e.get(this, NiTPointerMap::m_ppkHashTable);
    free(e, table);
}

// Typed from 00a63850
/// The destructor body of `NiTStringTemplateMap<NiTPointerMap<char const*, NiObject*(*)()>, ..>`
/// (the loader map): frees the copied keys, then runs the base destructors one level at a time
/// (each writes its virtual table first, as the compiler does, and removes all nodes) and frees
/// the bucket array.
pub fn loader_map_destruct(e: &mut Engine, this: Ptr<NiTPointerMap>) {
    string_map_destruct(
        e,
        this,
        LOADER_MAP_BASE_VTABLE,
        LOADER_MAP_MIDDLE_VTABLE,
        LOADER_MAP_ROOT_VTABLE,
    );
}

// Typed from 00a638c0
/// `NiTPointerMap<char const*, unsigned short>::DeleteItem` (Xbox PDB): gives a node back to the
/// shared pool of twelve-byte nodes. Under the pool lock the node's value (`u16` at `+8`) and key
/// (`+4`) are cleared and it is pushed on the free list; the lock count goes down and the owner is
/// cleared at zero. The map itself (`ECX`) is not used.
pub fn name_map_delete_item(e: &mut Engine, _this: Ptr<NiTPointerMap>, item: Ptr) {
    e.mem.set_u16(item.addr().wrapping_add(8), 0);
    e.call(POOL_LOCK_FUNCTION, &args![POOL_LOCK, 0u32]);
    e.mem.set_u32(item.addr().wrapping_add(4), 0);
    let head = e.mem.u32(POOL_FREE_LIST);
    e.mem.set_u32(item.addr(), head);
    let count = e.mem.u32(POOL_LOCK_COUNT).wrapping_sub(1);
    e.mem.set_u32(POOL_LOCK_COUNT, count);
    e.mem.set_u32(POOL_FREE_LIST, item.addr());
    if count == 0 {
        e.mem.set_u32_release(POOL_LOCK, 0);
    }
}

// Typed from 00a63910
/// The destructor body of `NiTStringTemplateMap<NiTPointerMap<char const*, unsigned short>,
/// unsigned short>` (the type name map of the save): the loader map's with this map's tables.
pub fn name_map_destruct(e: &mut Engine, this: Ptr<NiTPointerMap>) {
    string_map_destruct(
        e,
        this,
        NAME_MAP_BASE_VTABLE,
        NAME_MAP_MIDDLE_VTABLE,
        NAME_MAP_ROOT_VTABLE,
    );
}

// Typed from 00a63980
/// `NiTStringTemplateMap<NiTPointerMap<char const*, unsigned short>, unsigned short>::SetValue`
/// (Xbox PDB): fills a node. A map that copies its keys (`+0x10`) allocates a copy of the key
/// (`strcpy_s` into the Ni allocator's block); the value is the low 16 bits of the third word.
pub fn name_map_set_value(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    item: Ptr,
    key: u32,
    value: u16,
) {
    if e.mem.u8(this.addr().wrapping_add(MAP_COPY_KEYS)) != 0 {
        let mut length = 0u32;
        while e.mem.u8(key.wrapping_add(length)) != 0 {
            length += 1;
        }
        let size = length.wrapping_add(1);
        let copy = ni_allocate(e, size);
        e.mem.set_u32(item.addr().wrapping_add(4), copy);
        e.call(STRCPY_S, &args![copy, size, key]);
    } else {
        e.mem.set_u32(item.addr().wrapping_add(4), key);
    }
    e.mem.set_u16(item.addr().wrapping_add(8), value);
}

// Typed from 00a639e0
/// The scalar deleting destructor of the loader map's root class: its virtual table, `RemoveAll`,
/// the bucket array freed, and the object freed when bit 0 of `flags` is set. Returns `this`.
pub fn loader_map_root_delete(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    flags: u32,
) -> Ptr<NiTPointerMap> {
    remove_all_once(e, this, LOADER_MAP_ROOT_VTABLE);
    delete_if_flagged(e, this.addr(), flags);
    this
}

// Typed from 00a63a20
/// The scalar deleting destructor of the loader map's middle class: `RemoveAll` under the middle
/// and the root virtual tables, the bucket array and the object as above.
pub fn loader_map_middle_delete(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    flags: u32,
) -> Ptr<NiTPointerMap> {
    remove_all_twice(e, this, LOADER_MAP_MIDDLE_VTABLE, LOADER_MAP_ROOT_VTABLE);
    delete_if_flagged(e, this.addr(), flags);
    this
}

// Typed from 00a63a60
/// `NiTMapBase<NiTPointerAllocator<unsigned int>, char const*, unsigned short>`'s scalar deleting
/// destructor (Xbox PDB): the name map's root virtual table, `RemoveAll`, the bucket array freed,
/// the object freed when bit 0 of `flags` is set.
pub fn name_map_root_delete(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    flags: u32,
) -> Ptr<NiTPointerMap> {
    remove_all_once(e, this, NAME_MAP_ROOT_VTABLE);
    delete_if_flagged(e, this.addr(), flags);
    this
}

// Typed from 00a63aa0
/// `NiTPointerMap<char const*, unsigned short>`'s scalar deleting destructor (Xbox PDB):
/// `RemoveAll` under the name map's middle and root virtual tables, then as above.
pub fn name_map_middle_delete(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    flags: u32,
) -> Ptr<NiTPointerMap> {
    remove_all_twice(e, this, NAME_MAP_MIDDLE_VTABLE, NAME_MAP_ROOT_VTABLE);
    delete_if_flagged(e, this.addr(), flags);
    this
}

// Typed from 00a63ae0
/// Allocates an array of `count` `NiFixedString`s the way `new[]` does: the count in front, the
/// elements constructed through the vector constructor iterator. Returns the first element, null
/// when the allocation fails. The byte size saturates to `0xffffffff` on overflow.
pub fn new_fixed_strings(e: &mut Engine, count: u32) -> u32 {
    let total = count.saturating_mul(4).saturating_add(4);
    let block = manager_allocate(e, total);
    if block == 0 {
        return 0;
    }
    e.mem.set_u32(block, count);
    let first = block.wrapping_add(4);
    e.call(
        VECTOR_CONSTRUCTOR_ITERATOR,
        &args![first, 4u32, count, FIXED_STRING_CONSTRUCTOR],
    );
    first
}

// Typed from 00a63b30
/// The scalar deleting destructor of the groups array's base class: its virtual table, the
/// element array freed, the object freed when bit 0 of `flags` is set. Returns `this`.
pub fn groups_array_delete(e: &mut Engine, this: Ptr<NiTArray>, flags: u32) -> Ptr<NiTArray> {
    let base = e.get(this, NiTArray::m_pBase);
    e.mem.set_u32(this.addr(), GROUPS_ARRAY_BASE_VTABLE);
    free(e, base);
    delete_if_flagged(e, this.addr(), flags);
    this
}

// Typed from 00a63b60
/// The scalar deleting destructor of the registration map's base class: its virtual table,
/// `RemoveAll`, the bucket array freed, the object freed when bit 0 of `flags` is set.
pub fn register_map_base_delete(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    flags: u32,
) -> Ptr<NiTPointerMap> {
    remove_all_once(e, this, REGISTER_MAP_BASE_VTABLE);
    delete_if_flagged(e, this.addr(), flags);
    this
}

// Typed from 00a63ba0
/// The scalar deleting destructor of the registration map (the type of `m_kRegisterMap`):
/// `RemoveAll` under its virtual table and its base's, then as above.
pub fn register_map_delete(
    e: &mut Engine,
    this: Ptr<NiTPointerMap>,
    flags: u32,
) -> Ptr<NiTPointerMap> {
    remove_all_twice(e, this, REGISTER_MAP_VTABLE, REGISTER_MAP_BASE_VTABLE);
    delete_if_flagged(e, this.addr(), flags);
    this
}

/// What the loads and saves through a path start with: the standardized path as the stream's
/// file name and, when not empty, as its file path; then the file opened with `mode`.
fn open_file(e: &mut Engine, this: Ptr<NiStream>, path: Ptr, mode: u32) -> u32 {
    let name = this.byte_add(NiStream::m_acFileName.off);
    e.call(STRCPY_S, &args![name, 0x104u32, path]);
    e.call(NI_PATH_STANDARDIZE, &args![name]);
    set_file_path(e, this, name);
    e.call(NI_FILE_GET_FILE, &args![name, mode, 0x8000u32])
        .u32()
}

// Typed from 00a63be0
/// `NiStream::Load` (Xbox PDB) from a file path: stores the standardized path as the stream's
/// file name and, when not empty, as its file path, opens the file (`NiFile::GetFile(name, 0,
/// 0x8000)`) and, when it opens and says it is usable, loads from it through virtual function
/// `+4` and deletes it. Otherwise the error is 1, "Cannot open file.", and the result false.
pub fn load_from_file(e: &mut Engine, this: Ptr<NiStream>, path: Ptr) -> u8 {
    let file = open_file(e, this, path, 0);
    if file != 0 {
        if e.vcall(file, STREAM_SLOT_IS_VALID, &args![]).bool() {
            let loaded = e.vcall(this.addr(), SLOT_LOAD, &args![file]).u8();
            e.vcall(file, 0, &args![1u32]);
            return loaded;
        }
        e.vcall(file, 0, &args![1u32]);
    }
    e.set(this, NiStream::m_uiLastError, ERROR_CANNOT_OPEN);
    let message = this.byte_add(NiStream::m_acLastErrorMessage.off);
    e.call(
        STRCPY_S,
        &args![message, ERROR_MESSAGE_SIZE, TEXT_CANNOT_OPEN_FILE],
    );
    0
}

// Typed from 00a63cb0
/// Marks an object and everything below it: the flags word at `+0x30` gets bit 4 cleared and bits
/// 1 to 3 set, then the same for each non-null child of the node the object answers to virtual
/// function `+0xc` (`AsNode`; the child count is the `u16` at `+0xa6`, the children at `+0xa0`,
/// both read again each pass). The stream (`ECX`) is only passed on.
pub fn mark_subtree(e: &mut Engine, this: Ptr<NiStream>, object: Ptr) {
    let flags_at = object.addr().wrapping_add(0x30);
    let flags = e.mem.u32(flags_at);
    e.mem.set_u32(flags_at, (flags & 0xffff_ffef) | 0xe);
    let node = e.vcall(object.addr(), OBJECT_SLOT_AS_NODE, &args![]).u32();
    if node == 0 {
        return;
    }
    let mut index = 0u32;
    while index < u32::from(e.mem.u16(node.wrapping_add(0xa6))) {
        let children = e.mem.u32(node.wrapping_add(0xa0));
        let child = e.mem.u32(children.wrapping_add(index.wrapping_mul(4)));
        if child != 0 {
            mark_subtree(e, this, Ptr::new(child));
        }
        index += 1;
    }
}

// Typed from 00a63d10
/// For files older than version `0x0401000c`, marks ([`mark_subtree`]) every loaded object whose
/// class chain (virtual function `+8`, then the base class link at `+4`) reaches `NiNode`'s class
/// record and whose word at `+0x18` is 0.
pub fn fix_old_node_flags(e: &mut Engine, this: Ptr<NiStream>) {
    if e.get(this, NiStream::m_uiNifFileVersion) >= 0x0401_000c {
        return;
    }
    let objects = this.at(NiStream::m_kObjects);
    let mut index = 0u32;
    while index < e.get(objects, NiTLargeArray::m_uiSize) {
        let base = e.get(objects, NiTLargeArray::m_pBase);
        let object = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
        if object != 0 {
            let mut class = e.vcall(object, OBJECT_SLOT_GET_RTTI, &args![]).u32();
            while class != 0 {
                if class == NODE_CLASS_RECORD {
                    if e.mem.u32(object.wrapping_add(0x18)) == 0 {
                        mark_subtree(e, this, Ptr::new(object));
                    }
                    break;
                }
                class = e.mem.u32(class.wrapping_add(4));
            }
        }
        index += 1;
    }
}

// Typed from 00a63d80
/// `NiStream::SaveTopLevelObjects` (Xbox PDB): writes the number of top-level objects, then asks
/// the stream (virtual function `+0x30`, `SaveLinkID`) to write the link id of each.
pub fn save_top_level_objects(e: &mut Engine, this: Ptr<NiStream>) {
    let top = this.at(NiStream::m_kTopObjects);
    let count = e.get(top, NiTLargeArray::m_uiSize);
    write_u32(e, this, count);
    for index in 0..count {
        let base = e.get(top, NiTLargeArray::m_pBase);
        let object = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
        e.vcall(this.addr(), SLOT_SAVE_LINK_ID, &args![object]);
    }
}

// Typed from 00a63df0
/// `NiStream::PreSaveObjectSizeTable` (Xbox PDB): remembers the position of the output stream
/// (its virtual function `+0xc`) and writes a zero for each object, room for the table of sizes.
/// Returns the position.
pub fn pre_save_object_size_table(e: &mut Engine, this: Ptr<NiStream>) -> u32 {
    let stream = e.get(this, NiStream::m_pkOstr);
    let position = e.vcall(stream, STREAM_SLOT_GET_POSITION, &args![]).u32();
    let count = e.get(this.at(NiStream::m_kObjects), NiTLargeArray::m_uiSize);
    for _ in 0..count {
        write_u32(e, this, 0);
    }
    position
}

// Typed from 00a63e60
/// `NiStream::SaveObjectSizeTable` (Xbox PDB): goes back to the position the room was reserved at
/// (virtual function `+8` of the output stream, with the distance from where it is now) and writes
/// the size of each object. Always true.
pub fn save_object_size_table(e: &mut Engine, this: Ptr<NiStream>, position: u32) -> bool {
    let stream = e.get(this, NiStream::m_pkOstr);
    let current = e.vcall(stream, STREAM_SLOT_GET_POSITION, &args![]).u32();
    let stream = e.get(this, NiStream::m_pkOstr);
    e.vcall(
        stream,
        STREAM_SLOT_SEEK,
        &args![position.wrapping_sub(current)],
    );
    let sizes = this.at(NiStream::m_kObjectSizes);
    let count = e.get(sizes, NiTLargeArray::m_uiSize);
    for index in 0..count {
        let base = e.get(sizes, NiTLargeArray::m_pBase);
        let size = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
        write_u32(e, this, size);
    }
    true
}

// Typed from 00a63ee0
/// Writes the table of fixed strings: the count, the length of the longest string, then for each
/// its length and its characters (the length is the word in front of the characters). The loop
/// counters are 16-bit.
pub fn save_fixed_strings(e: &mut Engine, this: Ptr<NiStream>) {
    let strings = this.at(NiStream::m_kFixedStrings);
    let count = e.get(strings, NiTLargeArray::m_uiSize);
    write_u32(e, this, count);
    let mut longest = 0u32;
    if e.get(strings, NiTLargeArray::m_uiSize) != 0 {
        let mut counter = 0u32;
        let mut index = 0u32;
        loop {
            let base = e.get(strings, NiTLargeArray::m_pBase);
            let handle = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
            if handle != empty_handle(e) {
                longest = longest.max(e.mem.u32(handle.wrapping_sub(4)));
            }
            counter = counter.wrapping_add(1);
            index = counter & 0xffff;
            if index >= e.get(strings, NiTLargeArray::m_uiSize) {
                break;
            }
        }
    }
    write_u32(e, this, longest);
    if e.get(strings, NiTLargeArray::m_uiSize) != 0 {
        let mut counter = 0u32;
        let mut index = 0u32;
        loop {
            let base = e.get(strings, NiTLargeArray::m_pBase);
            let handle = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
            let length = if handle == empty_handle(e) {
                0
            } else {
                e.mem.u32(handle.wrapping_sub(4))
            };
            write_u32(e, this, length);
            write_from(e, this, handle, length, 1);
            counter = counter.wrapping_add(1);
            index = counter & 0xffff;
            if index >= e.get(strings, NiTLargeArray::m_uiSize) {
                break;
            }
        }
    }
}

// Typed from 00a64010
/// Writes the groups: their number (one less than the array holds, since element 0 is unused)
/// and the first word of each group from element 1 on (their sizes).
pub fn save_groups(e: &mut Engine, this: Ptr<NiStream>) {
    let groups = this.at(NiStream::m_kGroups);
    let count = u32::from(e.get(groups, NiTArray::m_usSize));
    write_u32(e, this, count.wrapping_sub(1));
    if 1 < e.get(groups, NiTArray::m_usSize) {
        let mut index = 1u32;
        loop {
            let base = e.get(groups, NiTArray::m_pBase);
            let group = e.mem.u32(base.wrapping_add(index.wrapping_mul(4)));
            let first = e.mem.u32(group);
            write_u32(e, this, first);
            index += 1;
            if index >= u32::from(e.get(groups, NiTArray::m_usSize)) {
                break;
            }
        }
    }
}

// Typed from 00a640b0
/// `NiStream::Save` (Xbox PDB) to a file path: like [`load_from_file`] (the file is opened with
/// `NiFile::GetFile(name, 1, 0x8000)` and saved to through virtual function `+0x10`), but a file
/// that cannot be opened only makes it return false, with no error recorded.
pub fn save_to_file(e: &mut Engine, this: Ptr<NiStream>, path: Ptr) -> u8 {
    let file = open_file(e, this, path, 1);
    if file == 0 {
        return 0;
    }
    if !e.vcall(file, STREAM_SLOT_IS_VALID, &args![]).bool() {
        e.vcall(file, 0, &args![1u32]);
        return 0;
    }
    let saved = e.vcall(this.addr(), SLOT_SAVE, &args![file]).u8();
    e.vcall(file, 0, &args![1u32]);
    saved
}

// Typed from 00a64160
/// Writes a C string: its length (0 for a null pointer), then, when it is not 0, the characters
/// without the terminator.
pub fn save_c_string(e: &mut Engine, this: Ptr<NiStream>, string: u32) {
    let mut length = 0u32;
    if string != 0 {
        while e.mem.u8(string.wrapping_add(length)) != 0 {
            length += 1;
        }
    }
    write_u32(e, this, length);
    if length != 0 {
        write_from(e, this, string, length, 1);
    }
}

// Typed from 00a641f0
/// `NiStream::SaveFixedString` (Xbox PDB): writes the index of the fixed string at `string` in
/// the table, or four bytes of ones for the empty string.
pub fn save_fixed_string(e: &mut Engine, this: Ptr<NiStream>, string: Ptr) {
    if e.mem.u32(string.addr()) == empty_handle(e) {
        write_from(e, this, NO_STRING_INDEX, 4, 4);
        return;
    }
    let index = fixed_string_index(e, this, string);
    write_u32(e, this, index);
}

// Typed from 00a64250
/// `NiTLargeArray<NiPointer<NiObject>>::RemoveAll` (instance in this unit): drops the array's
/// reference on every object (deleting those whose count reaches 0), clears the slots, and sets
/// the count of used elements and the size to 0.
pub fn object_array_remove_all(e: &mut Engine, this: Ptr<NiTLargeArray>) {
    let mut index = 0u32;
    while index < e.get(this, NiTLargeArray::m_uiSize) {
        let base = e.get(this, NiTLargeArray::m_pBase);
        let slot = base.wrapping_add(index.wrapping_mul(4));
        let object = e.mem.u32(slot);
        if object != 0 {
            release(e, object);
            e.mem.set_u32(slot, 0);
        }
        index += 1;
    }
    e.set(this, NiTLargeArray::m_uiESize, 0);
    e.set(this, NiTLargeArray::m_uiSize, 0);
}

// Typed from 00a643e0
/// `NiTMapBase<NiTPointerAllocator<unsigned int>, char const*, unsigned short>::SetAt` (Xbox
/// PDB): sets the value of a key. The hash and the comparison are virtual functions of the map
/// (`+4`, `+8`); an existing node keeps its key when the map copies keys, otherwise gets the new
/// one. A new node comes from the pool (on the map's allocator at `+0xc`), is filled by
/// `SetValue` (`+0xc`) and put at the head of its bucket.
pub fn name_map_set_at(e: &mut Engine, this: Ptr<NiTPointerMap>, key: u32, value: u32) {
    let hash = e.vcall(this.addr(), MAP_SLOT_HASH, &args![key]).u32();
    let table = e.get(this, NiTPointerMap::m_ppkHashTable);
    let mut node = e.mem.u32(table.wrapping_add(hash.wrapping_mul(4)));
    while node != 0 {
        let node_key = e.mem.u32(node.wrapping_add(4));
        let equal = e
            .vcall(this.addr(), MAP_SLOT_KEYS_EQUAL, &args![key, node_key])
            .bool();
        if equal {
            if e.mem.u8(this.addr().wrapping_add(MAP_COPY_KEYS)) == 0 {
                e.mem.set_u32(node.wrapping_add(4), key);
            }
            e.mem.set_u16(node.wrapping_add(8), value as u16);
            return;
        }
        node = e.mem.u32(node);
    }
    let allocator = this.addr().wrapping_add(0xc);
    let item = e.call(POOL_ALLOCATE_NODE, &args![allocator]).u32();
    e.vcall(this.addr(), MAP_SLOT_SET_VALUE, &args![item, key, value]);
    let table = e.get(this, NiTPointerMap::m_ppkHashTable);
    let head = e.mem.u32(table.wrapping_add(hash.wrapping_mul(4)));
    e.mem.set_u32(item, head);
    let table = e.get(this, NiTPointerMap::m_ppkHashTable);
    e.mem
        .set_u32(table.wrapping_add(hash.wrapping_mul(4)), item);
    let count = e.get(this, NiTPointerMap::m_uiCount);
    e.set(this, NiTPointerMap::m_uiCount, count.wrapping_add(1));
}

/// Enters the stream clean-up critical section.
fn enter_cleanup(e: &mut Engine) {
    e.call(ENTER_CRITICAL_SECTION, &args![CLEANUP_CRITICAL_SECTION]);
}

/// Leaves the stream clean-up critical section.
fn leave_cleanup(e: &mut Engine) {
    e.call(LEAVE_CRITICAL_SECTION, &args![CLEANUP_CRITICAL_SECTION]);
}

// Typed from 00a644f0
/// `NiStream::RemoveAllObjects` (Xbox PDB): under the clean-up critical section, empties the
/// top-level objects, the fixed strings and the sizes.
pub fn remove_all_objects(e: &mut Engine, this: Ptr<NiStream>) {
    enter_cleanup(e);
    object_array_remove_all(e, this.at(NiStream::m_kTopObjects));
    fixed_strings_remove_all(e, this.at(NiStream::m_kFixedStrings));
    let sizes = this.at(NiStream::m_kObjectSizes);
    let count = e.get(sizes, NiTLargeArray::m_uiSize);
    for index in 0..count {
        let base = e.get(sizes, NiTLargeArray::m_pBase);
        e.mem.set_u32(base.wrapping_add(index.wrapping_mul(4)), 0);
    }
    e.set(sizes, NiTLargeArray::m_uiSize, 0);
    e.set(sizes, NiTLargeArray::m_uiESize, 0);
    leave_cleanup(e);
}

// Typed from 00a64550
/// `NiStream::ChangeObject` (Xbox PDB): puts an object (counted) in the slot of the objects array
/// that is being loaded (`m_uiLoad`).
pub fn change_object(e: &mut Engine, this: Ptr<NiStream>, object: u32) {
    add_ref(e, object);
    let index = e.get(this, NiStream::m_uiLoad);
    e.with_stack(4, |e, holder| {
        e.mem.set_u32(holder.addr(), object);
        let objects = this.at(NiStream::m_kObjects);
        e.call(LARGE_ARRAY_SET_AT, &args![objects, index, holder]);
    });
    release(e, object);
}

// Typed from 00a645b0
/// `NiStream::ReadLinkID` (Xbox PDB): reads a link id and adds it to the set of link ids.
pub fn read_link_id(e: &mut Engine, this: Ptr<NiStream>) {
    let id = read_u32(e, this);
    set_add(e, this.at(NiStream::m_kLinkIDs), id);
}

// Typed from 00a64620
/// `NiStream::ResolveLinkID` (Xbox PDB): reads a link id and returns the object it names, null
/// for the id `0xffffffff`.
pub fn resolve_link_id(e: &mut Engine, this: Ptr<NiStream>) -> u32 {
    let id = read_u32(e, this);
    if id == u32::MAX {
        return 0;
    }
    let base = e.get(this.at(NiStream::m_kObjects), NiTLargeArray::m_pBase);
    e.mem.u32(base.wrapping_add(id.wrapping_mul(4)))
}

// Typed from 00a64670
/// `NiStream::ReadMultipleLinkIDs` (Xbox PDB): reads a count, records it in the set of block
/// sizes, and reads that many link ids. Answers the count, which `NiFlipController::LoadBinary`
/// (`00a4f6b3`) keeps: the code leaves its count local in `EAX` on both paths.
pub fn read_multiple_link_ids(e: &mut Engine, this: Ptr<NiStream>) -> u32 {
    let count = read_u32(e, this);
    set_add(e, this.at(NiStream::m_kLinkIDBlocks), count);
    for _ in 0..count {
        read_link_id(e, this);
    }
    count
}

// Typed from 00a64700
/// `NiStream::SetNumberOfLinkIDs` (Xbox PDB): adds a block size to the set of block sizes.
pub fn set_number_of_link_ids(e: &mut Engine, this: Ptr<NiStream>, count: u32) {
    set_add(e, this.at(NiStream::m_kLinkIDBlocks), count);
}

// Typed from 00a64740
/// `NiStream::LoadObjectSizeTable` (Xbox PDB): sizes the table to the number of objects, then
/// reads one size per object. Always true.
pub fn load_object_size_table(e: &mut Engine, this: Ptr<NiStream>) -> bool {
    let sizes = this.at(NiStream::m_kObjectSizes);
    let objects = this.at(NiStream::m_kObjects);
    let count = e.get(objects, NiTLargeArray::m_uiSize);
    e.call(SIZES_ARRAY_SET_SIZE, &args![sizes, count]);
    let mut index = 0u32;
    while index < e.get(objects, NiTLargeArray::m_uiSize) {
        let size = read_u32(e, this);
        sizes_set_at(e, sizes, index, size);
        index += 1;
    }
    true
}

/// The family's functions in this unit, by exe address.
pub fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x00a6_32e0, set_last_error(Ptr<NiStream>, u32)),
        entry!(0x00a6_32f0, load_from_buffer(Ptr<NiStream>, u32, u32) -> u8),
        entry!(0x00a6_3330, load_from_stream(Ptr<NiStream>, Ptr) -> u8),
        entry!(0x00a6_3380, save_to_stream(Ptr<NiStream>, Ptr) -> u8),
        entry!(0x00a6_33b0, set_texture(Ptr<NiStream>, u32)),
        entry!(0x00a6_33d0, get_texture(Ptr<NiStream>, u32, Ptr) -> u8),
        entry!(0x00a6_33f0, fixed_string_index(Ptr<NiStream>, Ptr) -> u32),
        entry!(0x00a6_3430, get_object_from_link_id(Ptr<NiStream>) -> u32),
        entry!(0x00a6_3460, get_number_of_link_ids(Ptr<NiStream>) -> u32),
        entry!(
            0x00a6_3480,
            get_link_id_from_object(Ptr<NiStream>, u32) -> u32
        ),
        entry!(0x00a6_34b0, create_object(u32) -> u32),
        entry!(0x00a6_34e0, get_group_from_id(Ptr<NiStream>, u32) -> u32),
        entry!(0x00a6_34f0, group_index(Ptr<NiStream>, u32) -> u32),
        entry!(0x00a6_3520, unregister_loader(u32) -> u32),
        entry!(0x00a6_3540, unregister_post_process_function(u32)),
        entry!(0x00a6_35b0, register_objects(Ptr<NiStream>)),
        entry!(0x00a6_35e0, save_to_buffer(Ptr<NiStream>, Ptr, Ptr) -> u8),
        entry!(0x00a6_3630, get_version_from_string(Ptr) -> u32),
        entry!(
            0x00a6_36b0,
            take_default_path(Ptr<NiStream>, Ptr, u32) -> bool
        ),
        entry!(0x00a6_36f0, set_file_path(Ptr<NiStream>, Ptr)),
        entry!(
            0x00a6_3730,
            fixed_strings_set_at(Ptr<NiTLargeArray>, u32, Ptr)
        ),
        entry!(0x00a6_37d0, fixed_strings_remove_all(Ptr<NiTLargeArray>)),
        entry!(
            0x00a6_3840,
            pointer_map_hash(Ptr<NiTPointerMap>, u32) -> u32
        ),
        entry!(0x00a6_3850, loader_map_destruct(Ptr<NiTPointerMap>)),
        entry!(0x00a6_38c0, name_map_delete_item(Ptr<NiTPointerMap>, Ptr)),
        entry!(0x00a6_3910, name_map_destruct(Ptr<NiTPointerMap>)),
        entry!(
            0x00a6_3980,
            name_map_set_value(Ptr<NiTPointerMap>, Ptr, u32, u16)
        ),
        entry!(
            0x00a6_39e0,
            loader_map_root_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
        ),
        entry!(
            0x00a6_3a20,
            loader_map_middle_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
        ),
        entry!(
            0x00a6_3a60,
            name_map_root_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
        ),
        entry!(
            0x00a6_3aa0,
            name_map_middle_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
        ),
        entry!(0x00a6_3ae0, new_fixed_strings(u32) -> u32),
        entry!(
            0x00a6_3b30,
            groups_array_delete(Ptr<NiTArray>, u32) -> Ptr<NiTArray>
        ),
        entry!(
            0x00a6_3b60,
            register_map_base_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
        ),
        entry!(
            0x00a6_3ba0,
            register_map_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
        ),
        entry!(0x00a6_3be0, load_from_file(Ptr<NiStream>, Ptr) -> u8),
        entry!(0x00a6_3cb0, mark_subtree(Ptr<NiStream>, Ptr)),
        entry!(0x00a6_3d10, fix_old_node_flags(Ptr<NiStream>)),
        entry!(0x00a6_3d80, save_top_level_objects(Ptr<NiStream>)),
        entry!(
            0x00a6_3df0,
            pre_save_object_size_table(Ptr<NiStream>) -> u32
        ),
        entry!(
            0x00a6_3e60,
            save_object_size_table(Ptr<NiStream>, u32) -> bool
        ),
        entry!(0x00a6_3ee0, save_fixed_strings(Ptr<NiStream>)),
        entry!(0x00a6_4010, save_groups(Ptr<NiStream>)),
        entry!(0x00a6_40b0, save_to_file(Ptr<NiStream>, Ptr) -> u8),
        entry!(0x00a6_4160, save_c_string(Ptr<NiStream>, u32)),
        entry!(0x00a6_41f0, save_fixed_string(Ptr<NiStream>, Ptr)),
        entry!(0x00a6_4250, object_array_remove_all(Ptr<NiTLargeArray>)),
        entry!(0x00a6_43e0, name_map_set_at(Ptr<NiTPointerMap>, u32, u32)),
        entry!(0x00a6_44f0, remove_all_objects(Ptr<NiStream>)),
        entry!(0x00a6_4550, change_object(Ptr<NiStream>, u32)),
        entry!(0x00a6_45b0, read_link_id(Ptr<NiStream>)),
        entry!(0x00a6_4620, resolve_link_id(Ptr<NiStream>) -> u32),
        entry!(0x00a6_4670, read_multiple_link_ids(Ptr<NiStream>) -> u32),
        entry!(0x00a6_4700, set_number_of_link_ids(Ptr<NiStream>, u32)),
        entry!(0x00a6_4740, load_object_size_table(Ptr<NiStream>) -> bool),
    ]
}
