//! `NiStream`'s natives against their translations: the error code, the loads and saves through
//! a memory or binary stream, the texture palette calls, the link ids, the fixed strings table,
//! the groups, the loader map and the post process array, the version string, the file path,
//! the fixed strings array and the pointer maps' hash.
//!
//! The world: the empty fixed string's handle, the loader map and post process globals, the
//! default path flag, the dot `GetVersionFromString` splits at, the interlocked imports (which
//! count in guest memory) and doubles of the C runtime and the memory streams. A stream is a
//! 0x5c4-byte object whose vtable holds the slots a case calls.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_core::types::{NiTArray, NiTPointerMap};
use engine_typed::nimain::{stream, NIMAIN};

const INTERLOCKED_INCREMENT: u32 = 0x00fd_f1c0;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;
const EMPTY_FIXED_STRING: u32 = 0x0109_b220;
const LOADERS: u32 = 0x011f_4784;
const POST_PROCESS_FUNCTIONS: u32 = 0x011f_4788;
const USE_DEFAULT_PATH: u32 = 0x011f_4780;
const TEXT_DOT: u32 = 0x0104_4c28;
const STRCPY_S: u32 = 0x00ec_65a6;
const STRNCPY_S: u32 = 0x00ec_8d5f;
const STRTOK_S: u32 = 0x00ec_c5f8;
const ATOL: u32 = 0x00ec_a6d3;
const NI_PATH_STANDARDIZE: u32 = 0x00aa_2a00;
const NI_MEM_STREAM_CONSTRUCT: u32 = 0x00aa_2fb0;
const NI_MEM_STREAM_CONSTRUCT_EMPTY: u32 = 0x00aa_2ff0;
const NI_MEM_STREAM_DESTRUCT: u32 = 0x00aa_2d30;
const NI_MEM_STREAM_TAKE_BUFFER: u32 = 0x00aa_2d60;
const MAP_GET_AT: u32 = 0x00a5_3c30;
const LOADER_MAP_REMOVE_AT: u32 = 0x00e9_1fd0;
const TEXTURE_PALETTE_SET_TEXTURE: u32 = 0x00a6_1c50;
const TEXTURE_PALETTE_GET_TEXTURE: u32 = 0x00a6_1b90;

/// The handle the empty fixed string has in these tests, and two counted strings (each with its
/// reference count 8 bytes in front).
const EMPTY: u32 = 0x0109_b400;
const STRING_A: u32 = 0x0109_b410;
const STRING_B: u32 = 0x0109_b420;

// Offsets in `NiStream`.
const GROUPS: u32 = 0x0c8;
const OBJECTS: u32 = 0x1ec;
const TOP_OBJECTS: u32 = 0x21c;
const FIXED_STRINGS: u32 = 0x234;
const ISTR: u32 = 0x24c;
const OSTR: u32 = 0x250;
const LINK_IDS: u32 = 0x254;
const LINK_INDEX: u32 = 0x260;
const LINK_BLOCKS: u32 = 0x264;
const LINK_BLOCK_INDEX: u32 = 0x270;
const LAST_ERROR: u32 = 0x3b8;
const FILE_PATH: u32 = 0x4c0;

// Addresses of the doubles a case puts in a vtable.
const SLOT_TARGET: u32 = 0x0340_0100;
const SLOT_TARGET_2: u32 = 0x0340_0200;
const CREATOR: u32 = 0x0340_0300;

fn world(e: &mut Engine) {
    e.map(0x0109_b000, 0x1000);
    e.map(0x011f_4000, 0x1000);
    e.map(0x0104_4000, 0x1000);
    e.mem.set_u32(EMPTY_FIXED_STRING, EMPTY);
    e.mem.write(TEXT_DOT, b".\0");
    e.mem.set_u32(STRING_A - 8, 3);
    e.mem.set_u32(STRING_B - 8, 5);
    e.register(INTERLOCKED_INCREMENT, |e, a| {
        let v = e.mem.u32(a[0]).wrapping_add(1);
        e.mem.set_u32(a[0], v);
        v.into_ret()
    });
    e.register(INTERLOCKED_DECREMENT, |e, a| {
        let v = e.mem.u32(a[0]).wrapping_sub(1);
        e.mem.set_u32(a[0], v);
        v.into_ret()
    });
}

/// A C string in fresh memory.
fn text(e: &mut Engine, s: &str) -> u32 {
    let at = e.mem.alloc(s.len() as u32 + 1);
    e.mem.write(at, s.as_bytes());
    e.mem.set_u8(at + s.len() as u32, 0);
    at
}

fn c_string(e: &Engine, at: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = at;
    loop {
        let b = e.mem.u8(i);
        if b == 0 {
            return out;
        }
        out.push(b);
        i += 1;
    }
}

/// A stream whose vtable has `slots` (offset, target) filled.
fn ni_stream(e: &mut Engine, slots: &[(u32, u32)]) -> u32 {
    let s = e.mem.alloc(0x5c4);
    let vtable = e.mem.alloc(0x80);
    for &(slot, target) in slots {
        e.mem.set_u32(vtable + slot, target);
    }
    e.mem.set_u32(s, vtable);
    s
}

/// A block of words.
fn words(e: &mut Engine, values: &[u32]) -> u32 {
    let block = e.mem.alloc(4 * values.len() as u32 + 4);
    for (i, v) in values.iter().enumerate() {
        e.mem.set_u32(block + 4 * i as u32, *v);
    }
    block
}

/// Fills an `NiTLargeArray` at `at` with `values` (size and count as given).
fn large_array(e: &mut Engine, at: u32, values: &[u32], size: u32, count: u32) {
    let base = words(e, &[values, &[0; 4]].concat());
    e.mem.set_u32(at + 4, base);
    e.mem.set_u32(at + 8, values.len() as u32 + 4);
    e.mem.set_u32(at + 0xc, size);
    e.mem.set_u32(at + 0x10, count);
    e.mem.set_u32(at + 0x14, 4);
}

#[test]
fn stream_set_last_error() {
    Diff::new(entry!(
        0x00a6_32e0,
        stream::set_last_error(Ptr<stream::NiStream>, u32)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Word])
    .setup(|e, c| vec![ni_stream(e, &[]), c.word(0)])
    .run()
    .assert_same();
}

#[test]
fn stream_load_from_buffer() {
    Diff::new(entry!(
        0x00a6_32f0,
        stream::load_from_buffer(Ptr<stream::NiStream>, u32, u32) -> u8
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 0x1_01]), Input::Word, Input::Word])
    .setup(|e, c| {
        world(e);
        e.register(NI_MEM_STREAM_CONSTRUCT, |e, a| {
            e.mem.set_u32(a[0], 0x0109_bf00);
            e.mem.set_u32(a[0] + 0x18, a[2]);
            a[0].into_ret()
        });
        e.register(NI_MEM_STREAM_DESTRUCT, |_, _| Ret::default());
        let result = c.word(0);
        e.register_double(SLOT_TARGET, move |_, _| result.into_ret());
        vec![ni_stream(e, &[(4, SLOT_TARGET)]), c.word(1), c.word(2)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_load_from_stream() {
    Diff::new(entry!(
        0x00a6_3330,
        stream::load_from_stream(Ptr<stream::NiStream>, Ptr) -> u8
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Flag, Input::Of(&[0, 1, 0x2_00])])
    .setup(|e, c| {
        let usable = c.word(0);
        let result = c.word(1);
        e.register_double(SLOT_TARGET, move |_, _| usable.into_ret());
        e.register_double(SLOT_TARGET_2, move |e, a| {
            // What the load sees as its input stream.
            let input = e.mem.u32(a[0] + ISTR);
            e.mem.set_u32(a[0] + LAST_ERROR, input);
            result.into_ret()
        });
        let this = ni_stream(e, &[(0x3c, SLOT_TARGET_2)]);
        e.mem.set_u32(this + ISTR, 0x1234);
        let binary = ni_stream(e, &[(4, SLOT_TARGET)]);
        vec![this, binary]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_save_to_stream() {
    Diff::new(entry!(
        0x00a6_3380,
        stream::save_to_stream(Ptr<stream::NiStream>, Ptr) -> u8
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 0x3_01])])
    .setup(|e, c| {
        let result = c.word(0);
        e.register_double(SLOT_TARGET, move |e, a| {
            let output = e.mem.u32(a[0] + OSTR);
            e.mem.set_u32(a[0] + LAST_ERROR, output);
            result.into_ret()
        });
        let this = ni_stream(e, &[(0x40, SLOT_TARGET)]);
        let binary = e.mem.alloc(0x10);
        vec![this, binary]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_set_texture() {
    Diff::new(entry!(
        0x00a6_33b0,
        stream::set_texture(Ptr<stream::NiStream>, u32)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Word])
    .setup(|e, c| {
        e.register(TEXTURE_PALETTE_SET_TEXTURE, |_, _| Ret::default());
        vec![ni_stream(e, &[]), c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_get_texture() {
    Diff::new(entry!(
        0x00a6_33d0,
        stream::get_texture(Ptr<stream::NiStream>, u32, Ptr) -> u8
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Word, Input::Of(&[0, 1, 0x1_00])])
    .setup(|e, c| {
        let result = c.word(1);
        e.register_double(TEXTURE_PALETTE_GET_TEXTURE, move |e, a| {
            e.mem.set_u32(a[1], a[0] ^ 0x5a5a);
            result.into_ret()
        });
        let out = e.mem.alloc(4);
        vec![ni_stream(e, &[]), c.word(0), out]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_fixed_string_index() {
    Diff::new(entry!(
        0x00a6_33f0,
        stream::fixed_string_index(Ptr<stream::NiStream>, Ptr) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2, 3]), Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world(e);
        let this = ni_stream(e, &[]);
        let table = [STRING_B, EMPTY, STRING_A];
        let size = c.word(1);
        large_array(e, this + FIXED_STRINGS, &table, size, size);
        let handle = match c.word(0) {
            0 => EMPTY,
            1 => STRING_A,
            2 => STRING_B,
            _ => 0x0109_b430,
        };
        vec![this, words(e, &[handle])]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_get_object_from_link_id() {
    Diff::new(entry!(
        0x00a6_3430,
        stream::get_object_from_link_id(Ptr<stream::NiStream>) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        let this = ni_stream(e, &[]);
        let ids = words(e, &[2, u32::MAX, 0]);
        e.mem.set_u32(this + LINK_IDS, ids);
        e.mem.set_u32(this + LINK_INDEX, c.word(0));
        let objects = words(e, &[0x5000, 0x6000, 0x7000]);
        e.mem.set_u32(this + OBJECTS + 4, objects);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_get_number_of_link_ids() {
    Diff::new(entry!(
        0x00a6_3460,
        stream::get_number_of_link_ids(Ptr<stream::NiStream>) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        let this = ni_stream(e, &[]);
        let blocks = words(e, &[7, 0, u32::MAX]);
        e.mem.set_u32(this + LINK_BLOCKS, blocks);
        e.mem.set_u32(this + LINK_BLOCK_INDEX, c.word(0));
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_get_link_id_from_object() {
    Diff::new(entry!(
        0x00a6_3480,
        stream::get_link_id_from_object(Ptr<stream::NiStream>, u32) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 0x5000]), Input::Flag])
    .setup(|e, c| {
        let found = c.word(1);
        e.register_double(MAP_GET_AT, move |e, a| {
            if found != 0 {
                e.mem.set_u32(a[2], a[1] >> 4);
            }
            found.into_ret()
        });
        vec![ni_stream(e, &[]), c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_create_object() {
    Diff::new(entry!(0x00a6_34b0, stream::create_object(u32) -> u32))
        .family(&NIMAIN)
        .inputs(&[Input::Flag, Input::Of(&[0, 0x8000])])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(LOADERS, 0x011f_4900);
            let found = c.word(0);
            e.register_double(MAP_GET_AT, move |e, a| {
                if found != 0 {
                    e.mem.set_u32(a[2], CREATOR);
                }
                found.into_ret()
            });
            let made = c.word(1);
            e.register_double(CREATOR, move |_, _| made.into_ret());
            vec![text(e, "NiNode")]
        })
        .run()
        .assert_same();
}

#[test]
fn stream_get_group_from_id() {
    Diff::new(entry!(
        0x00a6_34e0,
        stream::get_group_from_id(Ptr<stream::NiStream>, u32) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        let this = ni_stream(e, &[]);
        let groups = words(e, &[0x100, 0x200, 0x300]);
        e.mem.set_u32(this + GROUPS + 4, groups);
        vec![this, c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_group_index() {
    Diff::new(entry!(
        0x00a6_34f0,
        stream::group_index(Ptr<stream::NiStream>, u32) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[
        Input::Of(&[0x100, 0x200, 0x300, 0x400]),
        Input::Of(&[0, 2, 3]),
    ])
    .setup(|e, c| {
        let this = ni_stream(e, &[]);
        let groups = words(e, &[0x100, 0x200, 0x300]);
        e.mem.set_u32(this + GROUPS + 4, groups);
        e.mem.set_u16(this + GROUPS + 0xa, c.word(1) as u16);
        vec![this, c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_unregister_loader() {
    Diff::new(entry!(0x00a6_3520, stream::unregister_loader(u32) -> u32))
        .family(&NIMAIN)
        .inputs(&[Input::Word])
        .setup(|e, c| {
            world(e);
            e.mem.set_u32(LOADERS, 0x011f_4900);
            let result = c.word(0);
            e.register_double(LOADER_MAP_REMOVE_AT, move |_, _| result.into_ret());
            vec![text(e, "NiNode")]
        })
        .run()
        .assert_same();
}

#[test]
fn stream_unregister_post_process_function() {
    Diff::new(entry!(
        0x00a6_3540,
        stream::unregister_post_process_function(u32)
    ))
    .family(&NIMAIN)
    .inputs(&[
        Input::Of(&[0, 0x10, 0x20, 0x30, 0x40]),
        Input::Of(&[0, 2, 3]),
    ])
    .setup(|e, c| {
        world(e);
        let array = e.mem.alloc(0x10);
        let base = words(e, &[0x10, 0x20, 0, 0x30]);
        e.mem.set_u32(array + 4, base);
        let size = c.word(1) as u16;
        e.mem.set_u16(array + 0xa, size);
        e.mem.set_u16(array + 0xc, size.saturating_sub(1));
        e.mem.set_u32(POST_PROCESS_FUNCTIONS, array);
        vec![c.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_register_objects() {
    Diff::new(entry!(
        0x00a6_35b0,
        stream::register_objects(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3]), Input::Flag])
    .setup(|e, c| {
        let this = ni_stream(e, &[]);
        let vtable = e.mem.alloc(0x80);
        e.mem.set_u32(vtable + 0x54, SLOT_TARGET);
        let shrinks = c.word(1);
        // Each call notes itself; with the flag the first one drops the last object.
        e.register_double(SLOT_TARGET, move |e, a| {
            let seen = e.mem.u32(a[0] + 8);
            e.mem.set_u32(a[0] + 8, seen + 1);
            let size = e.mem.u32(a[1] + TOP_OBJECTS + 0xc);
            if shrinks != 0 && size > 1 {
                e.mem.set_u32(a[1] + TOP_OBJECTS + 0xc, size - 1);
            }
            Ret::default()
        });
        let objects: Vec<u32> = (0..3)
            .map(|_| {
                let o = e.mem.alloc(0x10);
                e.mem.set_u32(o, vtable);
                o
            })
            .collect();
        let size = c.word(0);
        large_array(e, this + TOP_OBJECTS, &objects, size, size);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_save_to_buffer() {
    Diff::new(entry!(
        0x00a6_35e0,
        stream::save_to_buffer(Ptr<stream::NiStream>, Ptr, Ptr) -> u8
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 0x1_00]), Input::Word])
    .setup(|e, c| {
        let end = c.word(1);
        e.register(NI_MEM_STREAM_CONSTRUCT_EMPTY, |e, a| {
            e.mem.set_u32(a[0], 0x0109_bf00);
            a[0].into_ret()
        });
        e.register(NI_MEM_STREAM_TAKE_BUFFER, |e, a| {
            (e.mem.u32(a[0] + 0x18) ^ 0x8000_0000).into_ret()
        });
        e.register(NI_MEM_STREAM_DESTRUCT, |_, _| Ret::default());
        let result = c.word(0);
        e.register_double(SLOT_TARGET, move |e, a| {
            e.mem.set_u32(a[1] + 0x18, end);
            result.into_ret()
        });
        let this = ni_stream(e, &[(0x10, SLOT_TARGET)]);
        let buffer = e.mem.alloc(4);
        let size = e.mem.alloc(4);
        vec![this, buffer, size]
    })
    .run()
    .assert_same();
}

/// `strtok_s` over guest memory, as the C runtime does it: skips leading delimiters, ends the
/// token with a 0 and keeps the rest in `*context`.
fn strtok_s(e: &mut Engine, a: &[u32]) -> Ret {
    let delimiters = c_string(e, a[1]);
    let mut at = if a[0] != 0 { a[0] } else { e.mem.u32(a[2]) };
    while at != 0 && e.mem.u8(at) != 0 && delimiters.contains(&e.mem.u8(at)) {
        at += 1;
    }
    if at == 0 || e.mem.u8(at) == 0 {
        e.mem.set_u32(a[2], at);
        return 0u32.into_ret();
    }
    let token = at;
    while e.mem.u8(at) != 0 && !delimiters.contains(&e.mem.u8(at)) {
        at += 1;
    }
    if e.mem.u8(at) != 0 {
        e.mem.set_u8(at, 0);
        at += 1;
    }
    e.mem.set_u32(a[2], at);
    token.into_ret()
}

#[test]
fn stream_get_version_from_string() {
    Diff::new(entry!(
        0x00a6_3630,
        stream::get_version_from_string(Ptr) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2, 3, 4])])
    .setup(|e, c| {
        world(e);
        e.register(STRCPY_S, |e, a| {
            let mut s = c_string(e, a[2]);
            s.truncate(a[1] as usize - 1);
            e.mem.write(a[0], &s);
            e.mem.set_u8(a[0] + s.len() as u32, 0);
            0u32.into_ret()
        });
        e.register(STRTOK_S, |e, a| strtok_s(e, a));
        e.register(ATOL, |e, a| {
            let digits = c_string(e, a[0]);
            let n = digits
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .fold(0u32, |n, b| {
                    n.wrapping_mul(10).wrapping_add(u32::from(b - b'0'))
                });
            n.into_ret()
        });
        let version = match c.word(0) {
            0 => "20.2.0.7",
            1 => "1.2.3.4.5",
            2 => "",
            3 => "..4..",
            _ => "300.0",
        };
        vec![text(e, version)]
    })
    .run()
    .assert_same();
}

/// `strncpy_s(destination, size, source, count)` over guest memory.
fn strncpy_s(e: &mut Engine, a: &[u32]) -> Ret {
    let mut s = c_string(e, a[2]);
    s.truncate(a[3].min(a[1] - 1) as usize);
    e.mem.write(a[0], &s);
    e.mem.set_u8(a[0] + s.len() as u32, 0);
    0u32.into_ret()
}

#[test]
fn stream_take_default_path() {
    Diff::new(entry!(
        0x00a6_36b0,
        stream::take_default_path(Ptr<stream::NiStream>, Ptr, u32) -> bool
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Flag, Input::Word])
    .setup(|e, c| {
        world(e);
        e.mem.set_u8(USE_DEFAULT_PATH, c.word(0) as u8);
        e.register(STRNCPY_S, |e, a| strncpy_s(e, a));
        let this = ni_stream(e, &[]);
        e.mem.write(this + FILE_PATH, b"meshes\\clutter\\\0");
        let buffer = e.mem.alloc(0x104);
        vec![this, buffer, c.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_set_file_path() {
    Diff::new(entry!(
        0x00a6_36f0,
        stream::set_file_path(Ptr<stream::NiStream>, Ptr)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        e.register(STRNCPY_S, |e, a| strncpy_s(e, a));
        e.register(NI_PATH_STANDARDIZE, |e, a| {
            let first = e.mem.u8(a[0]);
            e.mem.set_u8(a[0], first.to_ascii_lowercase());
            Ret::default()
        });
        let this = ni_stream(e, &[]);
        e.mem.write(this + FILE_PATH, b"Old\\Path\0");
        let path = match c.word(0) {
            0 => 0,
            1 => text(e, ""),
            _ => text(e, "Meshes/Armor/"),
        };
        vec![this, path]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_fixed_strings_set_at() {
    Diff::new(entry!(
        0x00a6_3730,
        stream::fixed_strings_set_at(Ptr<stream::NiTLargeArray>, u32, Ptr)
    ))
    .family(&NIMAIN)
    .inputs(&[
        Input::Of(&[0, 1, 2, 5]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[2, 3]),
    ])
    .setup(|e, c| {
        world(e);
        let array = e.mem.alloc(0x18);
        let used = c.word(2);
        large_array(e, array, &[STRING_A, EMPTY, STRING_B], used, used - 1);
        let handle = match c.word(1) {
            0 => EMPTY,
            1 => STRING_A,
            _ => STRING_B,
        };
        vec![array, c.word(0), words(e, &[handle])]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_fixed_strings_remove_all() {
    Diff::new(entry!(
        0x00a6_37d0,
        stream::fixed_strings_remove_all(Ptr<stream::NiTLargeArray>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3, 4])])
    .setup(|e, c| {
        world(e);
        let array = e.mem.alloc(0x18);
        let size = c.word(0);
        large_array(e, array, &[STRING_A, EMPTY, STRING_B, STRING_A], size, size);
        vec![array]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_pointer_map_hash() {
    Diff::new(entry!(
        0x00a6_3840,
        stream::pointer_map_hash(Ptr<NiTPointerMap>, u32) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Word, Input::Of(&[1, 37, 0x1_0000])])
    .setup(|e, c| {
        let map = e.mem.alloc(0x10);
        e.mem.set_u32(map + 4, c.word(1));
        vec![map, c.word(0)]
    })
    .run()
    .assert_same();
}

// ---------------------------------------------------------------------------
// Part 2: the maps' destructors and nodes, the loads and saves through a file, the save tables,
// the object arrays and the link ids.

const ENTER_CRITICAL_SECTION: u32 = 0x00fd_f05c;
const LEAVE_CRITICAL_SECTION: u32 = 0x00fd_f100;
const POOL_LOCK: u32 = 0x011c_5f80;
const POOL_LOCK_COUNT: u32 = 0x011c_5f84;
const POOL_FREE_LIST: u32 = 0x011c_5f58;
const POOL_LOCK_FUNCTION: u32 = 0x0040_fbf0;
const POOL_ALLOCATE_NODE: u32 = 0x0043_a010;
const MEMORY_MANAGER_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_MANAGER_DEALLOCATE: u32 = 0x00aa_4060;
const ALLOCATE: u32 = 0x00aa_1070;
const FREE: u32 = 0x00aa_10f0;
const VECTOR_CONSTRUCTOR_ITERATOR: u32 = 0x0040_1050;
const NI_FILE_GET_FILE: u32 = 0x00aa_1a20;
const LARGE_ARRAY_SET_AT: u32 = 0x00cc_1a10;
const SET_REALLOC: u32 = 0x00a3_11e0;
const SIZES_ARRAY_SET_SIZE: u32 = 0x0086_4280;
const MAP_REMOVE_ALL: u32 = 0x00b6_01a0;
const NODE_CLASS_RECORD: u32 = 0x011f_4280;
const NO_STRING_INDEX: u32 = 0x0109_bc30;

// More offsets in `NiStream`.
const FILE_VERSION: u32 = 0x0d8;
const OBJECT_SIZES: u32 = 0x204;
const LOAD_INDEX: u32 = 0x294;

// Where the test binary streams keep their data: the bytes to read and how far they were read,
// and the bytes written and how many.
const DATA: u32 = 0x10;
const READ_AT: u32 = 0x14;
const WRITTEN: u32 = 0x18;
const WRITTEN_LENGTH: u32 = 0x1c;
const READ_FUNCTION: u32 = 0x0340_0400;
const WRITE_FUNCTION: u32 = 0x0340_0500;

/// The doubles the second part's functions call: the allocators (fresh blocks), the frees, the
/// critical sections, the pool lock, `RemoveAll` and the vector constructor iterator (which
/// writes the empty handle in each element).
fn world2(e: &mut Engine) {
    world(e);
    e.map(0x011c_5000, 0x1000);
    for addr in [
        FREE,
        MEMORY_MANAGER_DEALLOCATE,
        ENTER_CRITICAL_SECTION,
        LEAVE_CRITICAL_SECTION,
        POOL_LOCK_FUNCTION,
    ] {
        e.register(addr, |_, _| Ret::default());
    }
    e.register(MAP_REMOVE_ALL, |e, a| {
        e.mem.set_u32(a[0] + 0xc, 0);
        Ret::default()
    });
    e.register(MEMORY_MANAGER_ALLOCATE, |e, a| {
        if a[1] >= 0x1000_0000 {
            return 0u32.into_ret();
        }
        e.mem.alloc(a[1]).into_ret()
    });
    e.register(ALLOCATE, |e, a| e.mem.alloc(a[0].max(1)).into_ret());
    e.register(VECTOR_CONSTRUCTOR_ITERATOR, |e, a| {
        for i in 0..a[2] {
            e.mem.set_u32(a[0] + i * a[1], EMPTY);
        }
        Ret::default()
    });
    e.register(STRCPY_S, |e, a| {
        let s = c_string(e, a[2]);
        e.mem.write(a[0], &s);
        e.mem.set_u8(a[0] + s.len() as u32, 0);
        0u32.into_ret()
    });
    e.register(READ_FUNCTION, |e, a| {
        let at = e.mem.u32(a[0] + READ_AT);
        let data = e.mem.u32(a[0] + DATA);
        let bytes = e.mem.bytes(data + at, a[2]);
        e.mem.write(a[1], &bytes);
        e.mem.set_u32(a[0] + READ_AT, at + a[2]);
        a[2].into_ret()
    });
    e.register(WRITE_FUNCTION, |e, a| {
        let length = e.mem.u32(a[0] + WRITTEN_LENGTH);
        let out = e.mem.u32(a[0] + WRITTEN);
        let bytes = e.mem.bytes(a[1], a[2]);
        e.mem.write(out + length, &bytes);
        e.mem.set_u32(a[0] + WRITTEN_LENGTH, length + a[2]);
        a[2].into_ret()
    });
}

/// A binary stream over `data` (to read) with room for 0x200 written bytes, its vtable holding
/// `slots`.
fn binary_stream(e: &mut Engine, data: &[u8], slots: &[(u32, u32)]) -> u32 {
    let s = ni_stream(e, slots);
    e.mem.set_u32(s + 8, READ_FUNCTION);
    e.mem.set_u32(s + 0xc, WRITE_FUNCTION);
    let at = e.mem.alloc(data.len() as u32 + 4);
    e.mem.write(at, data);
    e.mem.set_u32(s + DATA, at);
    let out = e.mem.alloc(0x200);
    e.mem.set_u32(s + WRITTEN, out);
    s
}

/// The little-endian bytes of some words.
fn le(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A pointer map of `buckets` buckets whose nodes (next, key, value) hold `keys`, one per bucket
/// in turn; `copy` is its `bCopyKeys` byte.
fn pointer_map(e: &mut Engine, buckets: u32, keys: &[u32], copy: u8) -> u32 {
    let map = e.mem.alloc(0x14);
    e.mem.set_u32(map, 0x0109_bf00);
    e.mem.set_u32(map + 4, buckets);
    let table = e.mem.alloc(4 * buckets.max(1));
    e.mem.set_u32(map + 8, table);
    for (i, key) in keys.iter().enumerate() {
        let bucket = table + 4 * (i as u32 % buckets.max(1));
        let node = e.mem.alloc(0xc);
        e.mem.set_u32(node, e.mem.u32(bucket));
        e.mem.set_u32(node + 4, *key);
        e.mem.set_u16(node + 8, i as u16 + 1);
        e.mem.set_u32(bucket, node);
    }
    e.mem.set_u32(map + 0xc, keys.len() as u32);
    e.mem.set_u8(map + 0x10, copy);
    map
}

fn map_destructor_test(entry: (u32, AbiFn)) {
    Diff::new(entry)
        .family(&NIMAIN)
        .inputs(&[Input::Flag, Input::Of(&[0, 1, 3])])
        .setup(|e, c| {
            world2(e);
            let keys: Vec<u32> = [0x10u32, 0x20, 0x30]
                .iter()
                .take(c.word(1) as usize)
                .map(|_| e.mem.alloc(4))
                .collect();
            vec![pointer_map(e, 2, &keys, c.word(0) as u8)]
        })
        .run()
        .assert_same();
}

#[test]
fn stream_loader_map_destruct() {
    map_destructor_test(entry!(
        0x00a6_3850,
        stream::loader_map_destruct(Ptr<NiTPointerMap>)
    ));
}

#[test]
fn stream_name_map_destruct() {
    map_destructor_test(entry!(
        0x00a6_3910,
        stream::name_map_destruct(Ptr<NiTPointerMap>)
    ));
}

#[test]
fn stream_name_map_delete_item() {
    Diff::new(entry!(
        0x00a6_38c0,
        stream::name_map_delete_item(Ptr<NiTPointerMap>, Ptr)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[1, 2])])
    .setup(|e, c| {
        world2(e);
        e.mem.set_u32(POOL_LOCK, 0x77);
        e.mem.set_u32(POOL_LOCK_COUNT, c.word(0));
        e.mem.set_u32(POOL_FREE_LIST, 0x0109_b500);
        let item = words(e, &[0x1234, 0x5678, 0x9abc]);
        vec![0x0109_bf00, item]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_name_map_set_value() {
    Diff::new(entry!(
        0x00a6_3980,
        stream::name_map_set_value(Ptr<NiTPointerMap>, Ptr, u32, u16)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Flag, Input::Of(&[0, 1]), Input::Of(&[7, 0x1_0005])])
    .setup(|e, c| {
        world2(e);
        let map = pointer_map(e, 1, &[], c.word(0) as u8);
        let item = words(e, &[0, 0, 0]);
        let key = if c.word(1) == 0 {
            text(e, "")
        } else {
            text(e, "NiTriShape")
        };
        vec![map, item, key, c.word(2)]
    })
    .run()
    .assert_same();
}

fn scalar_deleting_destructor_test(entry: (u32, AbiFn)) {
    Diff::new(entry)
        .family(&NIMAIN)
        .inputs(&[Input::Of(&[0, 1, 2, 3])])
        .setup(|e, c| {
            world2(e);
            let keys = [e.mem.alloc(4)];
            vec![pointer_map(e, 2, &keys, 1), c.word(0)]
        })
        .run()
        .assert_same();
}

#[test]
fn stream_loader_map_root_delete() {
    scalar_deleting_destructor_test(entry!(
        0x00a6_39e0,
        stream::loader_map_root_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
    ));
}

#[test]
fn stream_loader_map_middle_delete() {
    scalar_deleting_destructor_test(entry!(
        0x00a6_3a20,
        stream::loader_map_middle_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
    ));
}

#[test]
fn stream_name_map_root_delete() {
    scalar_deleting_destructor_test(entry!(
        0x00a6_3a60,
        stream::name_map_root_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
    ));
}

#[test]
fn stream_name_map_middle_delete() {
    scalar_deleting_destructor_test(entry!(
        0x00a6_3aa0,
        stream::name_map_middle_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
    ));
}

#[test]
fn stream_register_map_base_delete() {
    scalar_deleting_destructor_test(entry!(
        0x00a6_3b60,
        stream::register_map_base_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
    ));
}

#[test]
fn stream_register_map_delete() {
    scalar_deleting_destructor_test(entry!(
        0x00a6_3ba0,
        stream::register_map_delete(Ptr<NiTPointerMap>, u32) -> Ptr<NiTPointerMap>
    ));
}

#[test]
fn stream_new_fixed_strings() {
    Diff::new(entry!(0x00a6_3ae0, stream::new_fixed_strings(u32) -> u32))
        .family(&NIMAIN)
        .inputs(&[Input::Of(&[0, 1, 3, 0x4000_0000, 0x0800_0000])])
        .setup(|e, c| {
            world2(e);
            vec![c.word(0)]
        })
        .run()
        .assert_same();
}

#[test]
fn stream_groups_array_delete() {
    Diff::new(entry!(
        0x00a6_3b30,
        stream::groups_array_delete(Ptr<NiTArray>, u32) -> Ptr<NiTArray>
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world2(e);
        let array = e.mem.alloc(0x10);
        e.mem.set_u32(array, 0x0109_bd90);
        let base = words(e, &[1, 2]);
        e.mem.set_u32(array + 4, base);
        vec![array, c.word(0)]
    })
    .run()
    .assert_same();
}

/// A file object for the loads and saves by path: slot 0 deletes it, slot 4 says whether it is
/// usable.
const FILE_DELETE: u32 = 0x0340_0600;
const FILE_IS_VALID: u32 = 0x0340_0700;

fn file_test(entry: (u32, AbiFn), slot: u32) {
    Diff::new(entry)
        .family(&NIMAIN)
        .inputs(&[
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1, 0x1_00]),
            Input::Of(&[0, 1]),
        ])
        .setup(move |e, c| {
            world2(e);
            e.register(STRNCPY_S, |e, a| strncpy_s(e, a));
            e.register(NI_PATH_STANDARDIZE, |_, _| Ret::default());
            e.register(FILE_DELETE, |e, a| {
                e.mem.set_u32(a[0] + 0xc, a[1] + 0x40);
                Ret::default()
            });
            let usable = c.word(0) == 2;
            e.register_double(FILE_IS_VALID, move |_, _| usable.into_ret());
            let file = if c.word(0) == 0 {
                0
            } else {
                ni_stream(e, &[(0, FILE_DELETE), (4, FILE_IS_VALID)])
            };
            e.register_double(NI_FILE_GET_FILE, move |_, _| file.into_ret());
            let result = c.word(1);
            e.register_double(SLOT_TARGET, move |e, a| {
                e.mem.set_u32(a[0] + LAST_ERROR, a[1]);
                result.into_ret()
            });
            let this = ni_stream(e, &[(slot, SLOT_TARGET)]);
            let path = if c.word(2) == 0 {
                text(e, "")
            } else {
                text(e, "Meshes\\Clutter\\Bucket.nif")
            };
            vec![this, path]
        })
        .run()
        .assert_same();
}

#[test]
fn stream_load_from_file() {
    file_test(
        entry!(
            0x00a6_3be0,
            stream::load_from_file(Ptr<stream::NiStream>, Ptr) -> u8
        ),
        4,
    );
}

#[test]
fn stream_save_to_file() {
    file_test(
        entry!(
            0x00a6_40b0,
            stream::save_to_file(Ptr<stream::NiStream>, Ptr) -> u8
        ),
        0x10,
    );
}

const AS_NODE: u32 = 0x0340_0800;
const GET_RTTI: u32 = 0x0340_0900;

/// An object with the flags word at `+0x30`, answering `AsNode` with itself when it has
/// children (the count at `+0xa6`, the array at `+0xa0`) and `GetRTTI` with `class`.
fn scene_object(e: &mut Engine, children: Option<&[u32]>, class: u32) -> u32 {
    let o = e.mem.alloc(0xb0);
    let vtable = e.mem.alloc(0x20);
    e.mem.set_u32(vtable + 8, GET_RTTI);
    e.mem.set_u32(vtable + 0xc, AS_NODE);
    e.mem.set_u32(o, vtable);
    e.mem.set_u32(o + 0x30, 0xffff_0011);
    e.mem.set_u32(o + 0x40, class);
    if let Some(list) = children {
        e.mem.set_u32(o + 0x44, 1);
        let array = words(e, list);
        e.mem.set_u32(o + 0xa0, array);
        e.mem.set_u16(o + 0xa6, list.len() as u16);
    }
    o
}

fn scene_doubles(e: &mut Engine) {
    e.register(AS_NODE, |e, a| {
        (if e.mem.u32(a[0] + 0x44) != 0 { a[0] } else { 0 }).into_ret()
    });
    e.register(GET_RTTI, |e, a| e.mem.u32(a[0] + 0x40).into_ret());
}

#[test]
fn stream_mark_subtree() {
    Diff::new(entry!(
        0x00a6_3cb0,
        stream::mark_subtree(Ptr<stream::NiStream>, Ptr)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        scene_doubles(e);
        let leaf = scene_object(e, None, 0);
        let empty_node = scene_object(e, Some(&[]), 0);
        let inner = scene_object(e, Some(&[leaf]), 0);
        let root = scene_object(e, Some(&[inner, 0, empty_node]), 0);
        let object = match c.word(0) {
            0 => leaf,
            1 => empty_node,
            _ => root,
        };
        vec![ni_stream(e, &[]), object]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_fix_old_node_flags() {
    Diff::new(entry!(
        0x00a6_3d10,
        stream::fix_old_node_flags(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[
        Input::Of(&[0x0401_000b, 0x0401_000c]),
        Input::Of(&[0, 1, 5]),
    ])
    .setup(|e, c| {
        world2(e);
        scene_doubles(e);
        // Class records: a chain that reaches NiNode's through a base, and one that doesn't.
        let derived = words(e, &[0, NODE_CLASS_RECORD]);
        let other = words(e, &[0, 0]);
        let node = scene_object(e, Some(&[]), derived);
        let parented = scene_object(e, Some(&[]), NODE_CLASS_RECORD);
        e.mem.set_u32(parented + 0x18, 0x0109_b600);
        let plain = scene_object(e, None, other);
        let direct = scene_object(e, None, NODE_CLASS_RECORD);
        let this = ni_stream(e, &[]);
        e.mem.set_u32(this + FILE_VERSION, c.word(0));
        let size = c.word(1);
        large_array(
            e,
            this + OBJECTS,
            &[node, 0, parented, plain, direct],
            size,
            size,
        );
        vec![this]
    })
    .run()
    .assert_same();
}

/// A stream saving into a binary stream whose vtable has `slots`.
fn saving_stream(e: &mut Engine, slots: &[(u32, u32)], this_slots: &[(u32, u32)]) -> u32 {
    let output = binary_stream(e, &[], slots);
    let this = ni_stream(e, this_slots);
    e.mem.set_u32(this + OSTR, output);
    this
}

#[test]
fn stream_save_top_level_objects() {
    Diff::new(entry!(
        0x00a6_3d80,
        stream::save_top_level_objects(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world2(e);
        e.register(SLOT_TARGET, |e, a| {
            let output = e.mem.u32(a[0] + OSTR);
            let out = e.mem.u32(output + WRITTEN);
            let length = e.mem.u32(output + WRITTEN_LENGTH);
            e.mem.set_u32(out + length, a[1] ^ 0xffff);
            e.mem.set_u32(output + WRITTEN_LENGTH, length + 4);
            Ret::default()
        });
        let this = saving_stream(e, &[], &[(0x30, SLOT_TARGET)]);
        let size = c.word(0);
        large_array(e, this + TOP_OBJECTS, &[0x5000, 0, 0x7000], size, size);
        vec![this]
    })
    .run()
    .assert_same();
}

const GET_POSITION: u32 = 0x0340_0a00;
const SEEK: u32 = 0x0340_0b00;

fn position_doubles(e: &mut Engine) {
    e.register(GET_POSITION, |e, a| {
        e.mem.u32(a[0] + 4).wrapping_add(0x100).into_ret()
    });
    e.register(SEEK, |e, a| {
        let at = e.mem.u32(a[0] + WRITTEN_LENGTH);
        e.mem
            .set_u32(a[0] + WRITTEN_LENGTH, at.wrapping_add(a[1]) & 0x1ff);
        Ret::default()
    });
}

#[test]
fn stream_pre_save_object_size_table() {
    Diff::new(entry!(
        0x00a6_3df0,
        stream::pre_save_object_size_table(Ptr<stream::NiStream>) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world2(e);
        position_doubles(e);
        let this = saving_stream(e, &[(0xc, GET_POSITION)], &[]);
        let size = c.word(0);
        large_array(e, this + OBJECTS, &[1, 2, 3], size, size);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_save_object_size_table() {
    Diff::new(entry!(
        0x00a6_3e60,
        stream::save_object_size_table(Ptr<stream::NiStream>, u32) -> bool
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3]), Input::Of(&[0x100, 0x104])])
    .setup(|e, c| {
        world2(e);
        position_doubles(e);
        let this = saving_stream(e, &[(8, SEEK), (0xc, GET_POSITION)], &[]);
        let output = e.mem.u32(this + OSTR);
        e.mem.set_u32(output + 4, 0x10);
        e.mem.set_u32(output + WRITTEN_LENGTH, 0x10);
        let size = c.word(0);
        large_array(e, this + OBJECT_SIZES, &[0x30, 0, 0x50], size, size);
        vec![this, c.word(1)]
    })
    .run()
    .assert_same();
}

/// Pooled strings with their length in the word in front of the characters.
fn pooled(e: &mut Engine, s: &str) -> u32 {
    let at = e.mem.alloc(s.len() as u32 + 0x10) + 8;
    e.mem.set_u32(at - 4, s.len() as u32);
    e.mem.write(at, s.as_bytes());
    at
}

#[test]
fn stream_save_fixed_strings() {
    Diff::new(entry!(
        0x00a6_3ee0,
        stream::save_fixed_strings(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world2(e);
        let this = saving_stream(e, &[], &[]);
        let a = pooled(e, "Scene Root");
        let b = pooled(e, "Bip01");
        let size = c.word(0);
        large_array(e, this + FIXED_STRINGS, &[b, EMPTY, a], size, size);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_save_groups() {
    Diff::new(entry!(
        0x00a6_4010,
        stream::save_groups(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2, 3])])
    .setup(|e, c| {
        world2(e);
        let this = saving_stream(e, &[], &[]);
        let g1 = words(e, &[0x40]);
        let g2 = words(e, &[0x80]);
        let groups = words(e, &[0, g1, g2]);
        e.mem.set_u32(this + GROUPS + 4, groups);
        e.mem.set_u16(this + GROUPS + 0xa, c.word(0) as u16);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_save_c_string() {
    Diff::new(entry!(
        0x00a6_4160,
        stream::save_c_string(Ptr<stream::NiStream>, u32)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        world2(e);
        let this = saving_stream(e, &[], &[]);
        let string = match c.word(0) {
            0 => 0,
            1 => text(e, ""),
            _ => text(e, "Armor01"),
        };
        vec![this, string]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_save_fixed_string() {
    Diff::new(entry!(
        0x00a6_41f0,
        stream::save_fixed_string(Ptr<stream::NiStream>, Ptr)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        world2(e);
        e.mem.write(NO_STRING_INDEX, &[0xff; 4]);
        let this = saving_stream(e, &[], &[]);
        large_array(e, this + FIXED_STRINGS, &[STRING_B, STRING_A], 2, 2);
        let handle = match c.word(0) {
            0 => EMPTY,
            1 => STRING_A,
            _ => 0x0109_b430,
        };
        vec![this, words(e, &[handle])]
    })
    .run()
    .assert_same();
}

const DELETE_THIS: u32 = 0x0340_0c00;

/// A counted object whose `DeleteThis` (slot 4) marks it.
fn counted(e: &mut Engine, count: u32) -> u32 {
    let o = e.mem.alloc(0x10);
    let vtable = e.mem.alloc(0x10);
    e.mem.set_u32(vtable + 4, DELETE_THIS);
    e.mem.set_u32(o, vtable);
    e.mem.set_u32(o + 4, count);
    o
}

fn counted_doubles(e: &mut Engine) {
    e.register(DELETE_THIS, |e, a| {
        e.mem.set_u32(a[0] + 8, 0xdead);
        Ret::default()
    });
}

#[test]
fn stream_object_array_remove_all() {
    Diff::new(entry!(
        0x00a6_4250,
        stream::object_array_remove_all(Ptr<stream::NiTLargeArray>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world2(e);
        counted_doubles(e);
        let a = counted(e, 1);
        let b = counted(e, 2);
        let array = e.mem.alloc(0x18);
        let size = c.word(0);
        large_array(e, array, &[a, 0, b], size, size);
        vec![array]
    })
    .run()
    .assert_same();
}

const HASH: u32 = 0x0340_0d00;
const KEYS_EQUAL: u32 = 0x0340_0e00;
const SET_VALUE: u32 = 0x0340_0f00;

#[test]
fn stream_name_map_set_at() {
    Diff::new(entry!(
        0x00a6_43e0,
        stream::name_map_set_at(Ptr<NiTPointerMap>, u32, u32)
    ))
    .family(&NIMAIN)
    .inputs(&[
        Input::Flag,
        Input::Of(&[0x10, 0x30, 0x50]),
        Input::Of(&[3, 0x1_0004]),
    ])
    .setup(|e, c| {
        world2(e);
        e.register(HASH, |e, a| (a[1] % e.mem.u32(a[0] + 4)).into_ret());
        e.register(KEYS_EQUAL, |_, a| (a[1] == a[2]).into_ret());
        e.register(SET_VALUE, |e, a| {
            e.mem.set_u32(a[1] + 4, a[2]);
            e.mem.set_u16(a[1] + 8, a[3] as u16);
            Ret::default()
        });
        e.register(POOL_ALLOCATE_NODE, |e, _| e.mem.alloc(0xc).into_ret());
        let map = pointer_map(e, 2, &[0x10, 0x31, 0x30], c.word(0) as u8);
        let vtable = e.mem.alloc(0x10);
        e.mem.set_u32(vtable + 4, HASH);
        e.mem.set_u32(vtable + 8, KEYS_EQUAL);
        e.mem.set_u32(vtable + 0xc, SET_VALUE);
        e.mem.set_u32(map, vtable);
        vec![map, c.word(1), c.word(2)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_remove_all_objects() {
    Diff::new(entry!(
        0x00a6_44f0,
        stream::remove_all_objects(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 2])])
    .setup(|e, c| {
        world2(e);
        counted_doubles(e);
        let this = ni_stream(e, &[]);
        let size = c.word(0);
        let a = counted(e, 1);
        let b = counted(e, 3);
        large_array(e, this + TOP_OBJECTS, &[a, b], size, size);
        large_array(e, this + FIXED_STRINGS, &[STRING_A, EMPTY], size, size / 2);
        large_array(e, this + OBJECT_SIZES, &[0x40, 0x80], size, size);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_change_object() {
    Diff::new(entry!(
        0x00a6_4550,
        stream::change_object(Ptr<stream::NiStream>, u32)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2])])
    .setup(|e, c| {
        world2(e);
        counted_doubles(e);
        e.register(LARGE_ARRAY_SET_AT, |e, a| {
            let value = e.mem.u32(a[2]);
            let base = e.mem.u32(a[0] + 4);
            e.mem.set_u32(base + 4 * a[1], value);
            Ret::default()
        });
        let this = ni_stream(e, &[]);
        large_array(e, this + OBJECTS, &[0, 0, 0], 3, 0);
        e.mem.set_u32(this + LOAD_INDEX, 1);
        let object = match c.word(0) {
            0 => 0,
            1 => counted(e, 0),
            _ => counted(e, 4),
        };
        vec![this, object]
    })
    .run()
    .assert_same();
}

/// A stream loading from a binary stream over `data`.
fn loading_stream(e: &mut Engine, data: &[u8]) -> u32 {
    let input = binary_stream(e, data, &[]);
    let this = ni_stream(e, &[]);
    e.mem.set_u32(this + ISTR, input);
    this
}

fn set_doubles(e: &mut Engine) {
    e.register(SET_REALLOC, |e, a| {
        let used = e.mem.u32(a[0] + 8);
        let old = e.mem.u32(a[0]);
        let block = e.mem.alloc(4 * a[1]);
        for i in 0..used {
            e.mem.set_u32(block + 4 * i, e.mem.u32(old + 4 * i));
        }
        e.mem.set_u32(a[0], block);
        e.mem.set_u32(a[0] + 4, a[1]);
        Ret::default()
    });
}

/// Fills a `NiTPrimitiveSet` at `at` with `values` and room for `capacity`.
fn primitive_set(e: &mut Engine, at: u32, values: &[u32], capacity: u32) {
    let block = e.mem.alloc(4 * capacity.max(1));
    for (i, v) in values.iter().enumerate() {
        e.mem.set_u32(block + 4 * i as u32, *v);
    }
    e.mem.set_u32(at, if capacity == 0 { 0 } else { block });
    e.mem.set_u32(at + 4, capacity);
    e.mem.set_u32(at + 8, values.len() as u32);
}

#[test]
fn stream_read_link_id() {
    Diff::new(entry!(
        0x00a6_45b0,
        stream::read_link_id(Ptr<stream::NiStream>)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Word])
    .setup(|e, c| {
        world2(e);
        set_doubles(e);
        let this = loading_stream(e, &le(&[c.word(1)]));
        match c.word(0) {
            0 => primitive_set(e, this + LINK_IDS, &[], 0),
            1 => primitive_set(e, this + LINK_IDS, &[5], 1),
            _ => primitive_set(e, this + LINK_IDS, &[5], 4),
        }
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_resolve_link_id() {
    Diff::new(entry!(
        0x00a6_4620,
        stream::resolve_link_id(Ptr<stream::NiStream>) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 2, u32::MAX])])
    .setup(|e, c| {
        world2(e);
        let this = loading_stream(e, &le(&[c.word(0)]));
        large_array(e, this + OBJECTS, &[0x5000, 0x6000, 0x7000], 3, 3);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_read_multiple_link_ids() {
    Diff::new(entry!(
        0x00a6_4670,
        stream::read_multiple_link_ids(Ptr<stream::NiStream>) -> u32
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3])])
    .setup(|e, c| {
        world2(e);
        set_doubles(e);
        let this = loading_stream(e, &le(&[c.word(0), 7, u32::MAX, 9]));
        primitive_set(e, this + LINK_IDS, &[1], 2);
        primitive_set(e, this + LINK_BLOCKS, &[], 0);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_set_number_of_link_ids() {
    Diff::new(entry!(
        0x00a6_4700,
        stream::set_number_of_link_ids(Ptr<stream::NiStream>, u32)
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Flag, Input::Word])
    .setup(|e, c| {
        world2(e);
        set_doubles(e);
        let this = ni_stream(e, &[]);
        let capacity = if c.word(0) == 0 { 1 } else { 3 };
        primitive_set(e, this + LINK_BLOCKS, &[4], capacity);
        vec![this, c.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_load_object_size_table() {
    Diff::new(entry!(
        0x00a6_4740,
        stream::load_object_size_table(Ptr<stream::NiStream>) -> bool
    ))
    .family(&NIMAIN)
    .inputs(&[Input::Of(&[0, 1, 3]), Input::Flag])
    .setup(|e, c| {
        world2(e);
        e.register(SIZES_ARRAY_SET_SIZE, |e, a| {
            let block = e.mem.alloc(4 * a[1].max(1));
            e.mem.set_u32(a[0] + 4, block);
            e.mem.set_u32(a[0] + 8, a[1]);
            Ret::default()
        });
        let this = loading_stream(e, &le(&[0x30, 0, 0x50]));
        let size = c.word(0);
        large_array(e, this + OBJECTS, &[1, 2, 3], size, size);
        // With the flag, the sizes already hold values (one of them non-zero) where the table goes.
        if c.word(1) != 0 {
            large_array(e, this + OBJECT_SIZES, &[9, 9, 0], 3, 2);
        }
        vec![this]
    })
    .run()
    .assert_same();
}
