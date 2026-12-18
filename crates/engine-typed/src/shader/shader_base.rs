//! `BSShader`'s constructor, destructor and small helpers (batch bs-029): the shader source and compiled
//! file paths, the default texture stage's set-up, the free of a shader's data, the clear of a pass's
//! stage textures, and `NiD3DVertexShader`'s constructor.
//!
//! No float maths: words, bytes and the CRT's string calls.

use super::bs_shader::clear_pass;
use engine_core::ptr::Ptr;
use engine_core::typed::leaf;
use engine_core::{args, typed_call, Engine, Ret};

/// CRT `_splitpath_s`, `strcat_s`, `_makepath_s` and `strcpy_s` (`cdecl`).
const SPLITPATH_S: u32 = 0x00ec_7f1e;
const STRCAT_S: u32 = 0x00ec_6bd2;
const MAKEPATH_S: u32 = 0x00ec_825b;
const STRCPY_S: u32 = 0x00ec_65a6;
/// The shader root path (`011f9308`), the compiled-shader cache root (`011f9200`, used when its first
/// byte is set), the HDR flag (`011f941e`) and the folder it appends (`010bc608`).
const SHADER_ROOT: u32 = 0x011f_9308;
const CACHE_ROOT: u32 = 0x011f_9200;
const HDR: u32 = 0x011f_941e;
const HDR_FOLDER: u32 = 0x010b_c608;
/// The path buffers' size.
const PATH_SIZE: u32 = 0x104;

/// `NiD3DShaderProgram::NiD3DShaderProgram` (renderer, program type) and `NiD3DVertexShader`'s vtable.
const SHADER_PROGRAM_CONSTRUCT: u32 = 0x00e8_97d0;
const VERTEX_SHADER_VTABLE: u32 = 0x010e_f87c;

/// The texture stage's state setter (`thiscall` on its state block at +0x10: state, value, a third
/// word), its mode setter and `NiD3DTextureStage::SetFilterMode`.
const STAGE_STATE: u32 = 0x00e8_8fc0;
const STAGE_MODE: u32 = 0x00e7_de90;
const SET_FILTER_MODE: u32 = 0x00e7_def0;

/// `NiD3DDefaultShader`'s constructor and destructor, `BSShader`'s vtable (no RTTI locator before
/// it), the compiler's vector constructor and destructor iterators with the `NiPointer` element's
/// constructor and the pass pointer's destructor, the renderer (`011f9508`) and its method that
/// forgets a shader (`thiscall`, the shader).
const DEFAULT_SHADER_CONSTRUCT: u32 = 0x00e7_c6b0;
const DEFAULT_SHADER_DESTRUCT: u32 = 0x00e7_c540;
const VTABLE: u32 = 0x010b_c618;
const VECTOR_CONSTRUCT: u32 = 0x00ec_782f;
const VECTOR_DESTRUCT: u32 = 0x00ec_5fce;
const POINTER_CONSTRUCT: u32 = 0x00b5_4620;
const PASS_POINTER_DESTRUCT: u32 = 0x00b7_9930;
const RENDERER: u32 = 0x011f_9508;
const RENDERER_FORGET_SHADER: u32 = 0x00e7_5340;
/// The pass pointer (one element) and the byte after it.
const PASS: u32 = 0x5c;
const PASS_FLAG: u32 = 0x64;

/// The memory manager (`011f6238`), its `Allocate` (`00aa3e40`) and `Deallocate` (`00aa4060`).
const MEMORY_MANAGER: u32 = 0x011f_6238;
const MEMORY_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_DEALLOCATE: u32 = 0x00aa_4060;
/// The include handler's path maker (`cdecl`: base path, file name, out buffer) and
/// `FileFinder::GetFile` (`cdecl`: path, 0, 0x4000, 0x20).
const INCLUDE_PATH: u32 = 0x00af_e830;
const GET_FILE: u32 = 0x00af_df20;
/// `E_FAIL`.
const E_FAIL: u32 = 0x8000_4005;

// Typed from 00be2200
/// `BSShader::BSShader` (Xbox PDB), `thiscall`: the `NiD3DDefaultShader` base, the vtable, the pass
/// pointer constructed (a one-element array) and cleared, the byte after it cleared. Answers `this`.
pub fn construct(e: &mut Engine, this: Ptr) -> Ptr {
    let base = this.addr();
    e.call(DEFAULT_SHADER_CONSTRUCT, &args![base]);
    e.mem.set_u32(base, VTABLE);
    e.call(
        VECTOR_CONSTRUCT,
        &args![
            base + PASS,
            4u32,
            1u32,
            POINTER_CONSTRUCT,
            PASS_POINTER_DESTRUCT
        ],
    );
    clear_pass(e, base + PASS);
    e.mem.set_u8(base + PASS_FLAG, 0);
    this
}

// Typed from 00be0f10
/// `BSShader::~BSShader` (Xbox PDB), `thiscall`: the vtable, the pass pointer cleared, the shader
/// handed to the renderer to forget, the pass pointer array destroyed and the `NiD3DDefaultShader`
/// base destructor.
pub fn destruct(e: &mut Engine, this: Ptr) {
    let base = this.addr();
    e.mem.set_u32(base, VTABLE);
    clear_pass(e, base + PASS);
    let renderer = e.global::<u32>(RENDERER);
    e.call(RENDERER_FORGET_SHADER, &args![renderer, base]);
    e.call(
        VECTOR_DESTRUCT,
        &args![base + PASS, 4u32, 1u32, PASS_POINTER_DESTRUCT],
    );
    e.call(DEFAULT_SHADER_DESTRUCT, &args![base]);
}

// Typed from 00be0b30
/// `NiD3DVertexShader::NiD3DVertexShader` (Xbox PDB), `thiscall(renderer)`: the program base with the
/// renderer and type 0, the byte +0x2c and the words +0x30 to +0x38 cleared, the vtable. Answers `this`.
pub fn vertex_shader_construct(e: &mut Engine, this: Ptr, renderer: Ptr) -> Ptr {
    let base = this.addr();
    e.call(SHADER_PROGRAM_CONSTRUCT, &args![base, renderer, 0u32]);
    e.mem.set_u8(base + 0x2c, 0);
    for offset in [0x30u32, 0x34, 0x38] {
        e.mem.set_u32(base + offset, 0);
    }
    e.mem.set_u32(base, VERTEX_SHADER_VTABLE);
    this
}

// Typed from 00be0c00
/// `BSShader::MakePath` (Xbox PDB), `cdecl(file, path)`: nothing without a path buffer. Otherwise the
/// file name is split (drive 0x10, folder 0x104, name 0x80, extension 8 bytes on the stack), the shader
/// root split into the same drive and a second folder, the file's folder appended to the root's and the
/// path made of the drive, the joined folder, the name and the extension (0x104 bytes).
pub fn make_path(e: &mut Engine, file: Ptr, path: Ptr) {
    if path.addr() == 0 {
        return;
    }
    e.with_stack(0x2a4, |e, frame| {
        let frame = frame.addr();
        let extension = frame;
        let drive = frame + 8;
        let name = frame + 0x18;
        let root_folder = frame + 0x98;
        let file_folder = frame + 0x19c;
        e.call(
            SPLITPATH_S,
            &args![
                file,
                drive,
                0x10u32,
                file_folder,
                PATH_SIZE,
                name,
                0x80u32,
                extension,
                8u32
            ],
        );
        e.call(
            SPLITPATH_S,
            &args![
                SHADER_ROOT,
                drive,
                0x10u32,
                root_folder,
                PATH_SIZE,
                0u32,
                0u32,
                0u32,
                0u32
            ],
        );
        e.call(STRCAT_S, &args![root_folder, PATH_SIZE, file_folder]);
        e.call(
            MAKEPATH_S,
            &args![path, PATH_SIZE, drive, root_folder, name, extension],
        );
    });
}

// Typed from 00be0cf0
/// `BSShader::SetupDefaultStage` (Xbox PDB), `cdecl(stage, index, mode, sampler, filter)`: the index at
/// +4 and as state 0xb, the states 1, 2, 4 and 5 (1, 2, 1, 2), the byte +0x5e cleared, state 0x18 to 0,
/// the stage mode 0 when `mode` is 3 and 3 otherwise, the renderer states 5, 6 and 7 to the sampler
/// value, and the filter mode 6 with the flag, 2 without. The state block (+0x10) is read again before
/// each call.
pub fn setup_default_stage(
    e: &mut Engine,
    stage: Ptr,
    index: u32,
    mode: u32,
    sampler: u32,
    filter: bool,
) {
    let stage = stage.addr();
    let block = e.mem.u32(stage + 0x10);
    e.mem.set_u32(stage + 4, index);
    e.call(STAGE_STATE, &args![block, 0xbu32, index, 0u32]);
    for (state, value) in [(1u32, 1u32), (2, 2), (4, 1), (5, 2)] {
        let block = e.mem.u32(stage + 0x10);
        e.call(STAGE_STATE, &args![block, state, value, 0u32]);
    }
    let block = e.mem.u32(stage + 0x10);
    e.mem.set_u8(stage + 0x5e, 0);
    e.call(STAGE_STATE, &args![block, 0x18u32, 0u32, 0u32]);
    let stage_mode = if mode == 3 { 0u32 } else { 3 };
    e.call(STAGE_MODE, &args![stage, stage_mode]);
    for state in [5u32, 6, 7] {
        let block = e.mem.u32(stage + 0x10);
        typed_call!(
            leaf::FAMILY,
            0x00e8_90c0,
            leaf::set_state_slot(e, block, state, sampler, 0u32, 0u32)
        );
    }
    let filter_mode = u32::from(filter) * 4 + 2;
    e.call(SET_FILTER_MODE, &args![stage, filter_mode]);
}

// Typed from 00be0dc0
/// The compiled shader file's path (unnamed, `BSShader`'s unit), `cdecl(buffer, source, name, _)`:
/// nothing when the buffer, the source path or the name is null. Otherwise the cache root (or the shader
/// root when the cache root is empty) copied into the buffer, the HDR folder appended when the HDR flag is
/// set, then the name.
pub fn compiled_path(e: &mut Engine, buffer: Ptr, source: Ptr, name: Ptr, _unread: u32) {
    let buffer = buffer.addr();
    if buffer == 0 || source.addr() == 0 || name.addr() == 0 {
        return;
    }
    let root = if e.global::<u8>(CACHE_ROOT) != 0 {
        CACHE_ROOT
    } else {
        SHADER_ROOT
    };
    e.call(STRCPY_S, &args![buffer, PATH_SIZE, root]);
    if e.global::<u8>(HDR) != 0 {
        e.call(STRCAT_S, &args![buffer, PATH_SIZE, HDR_FOLDER]);
    }
    e.call(STRCAT_S, &args![buffer, PATH_SIZE, name]);
}

// Typed from 00be0e30
/// A shader vtable slot (unnamed), `thiscall(data)` with `this` unread: gives the data back to the
/// memory manager. Answers 0.
pub fn free_data(e: &mut Engine, _this: u32, data: u32) -> u32 {
    e.call(MEMORY_DEALLOCATE, &args![MEMORY_MANAGER, data]);
    0
}

// Typed from 00be0fb0
/// A shader vtable slot (unnamed; the first at `010af420` slot 74), `thiscall(pass)` with `this` unread:
/// nothing without a pass. Otherwise the texture word (+8) of each of its stages (count +0x18, signed;
/// array +0x24, read for each) whose +0xc is not 1 is cleared.
pub fn clear_stage_textures(e: &mut Engine, _this: Ptr, pass: u32) {
    if pass == 0 {
        return;
    }
    let count = e.mem.u32(pass + 0x18).cast_signed();
    let mut index = 0u32;
    while index.cast_signed() < count {
        let array = e.mem.u32(pass + 0x24);
        let stage = e.mem.u32(array.wrapping_add(4 * index));
        if e.mem.u32(stage + 0xc) != 1 {
            e.mem.set_u32(stage + 8, 0);
        }
        index += 1;
    }
}

// Typed from 00be0ce0
/// A shader vtable slot (unnamed; the first at `010b00e4` slot 73), `thiscall`: `this`'s slot +0x128
/// with the pass (+0x5c), whose EAX, EDX and ST0 are this function's. Uniform form: `this`.
pub fn pass_slot_entry(e: &mut Engine, words: &[u32]) -> Ret {
    let this = words[0];
    let pass = e.mem.u32(this.wrapping_add(PASS));
    e.vcall(this, 0x128, &args![pass])
}

// Typed from 00be1eb0
/// The shader include handler's `Open` (vtable `010bc610` slot 0, `stdcall(this, type, file name,
/// parent, data, size)`): the path made from `this`'s base path (+4) and the file name (a 0x104-byte
/// buffer) and the file got. No file, or one not open (byte +0x2c; then deleted through slot 0 with 1):
/// `E_FAIL`. Otherwise a block of the file's size (slot +0x28) from the memory manager goes to `*data`,
/// the file's read function (+8, `cdecl`: file, block, size, the address of a 1, 1) fills it, its
/// position (+4) moves on, `*size` gets the bytes read and the file is deleted. Answers 0 (`S_OK`).
pub fn include_open(
    e: &mut Engine,
    this: u32,
    _kind: u32,
    file_name: u32,
    _parent: u32,
    data: Ptr,
    size: Ptr,
) -> u32 {
    let base_path = e.mem.u32(this.wrapping_add(4));
    e.with_stack(0x108, |e, frame| {
        let flag = frame.addr();
        let path = flag + 4;
        e.call(INCLUDE_PATH, &args![base_path, file_name, path]);
        let file = e
            .call(GET_FILE, &args![path, 0u32, 0x4000u32, 0x20u32])
            .u32();
        if file == 0 {
            return E_FAIL;
        }
        if e.mem.u8(file + 0x2c) == 0 {
            e.vcall(file, 0, &args![1u32]);
            return E_FAIL;
        }
        let bytes = e.vcall(file, 0x28, &args![]).u32();
        let block = e.call(MEMORY_ALLOCATE, &args![MEMORY_MANAGER, bytes]).u32();
        e.mem.set_u32(data.addr(), block);
        let read = e.mem.u32(file + 8);
        e.mem.set_u32(flag, 1);
        let got = e.call(read, &args![file, block, bytes, flag, 1u32]).u32();
        let position = e.mem.u32(file + 4).wrapping_add(got);
        e.mem.set_u32(file + 4, position);
        e.mem.set_u32(size.addr(), got);
        e.vcall(file, 0, &args![1u32]);
        0
    })
}
