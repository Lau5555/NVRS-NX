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
use engine_core::types::NiTPointerMap;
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
