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
    ]
}
