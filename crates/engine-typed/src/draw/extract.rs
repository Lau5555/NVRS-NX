//! Frame-boundary 64-bit SoA scene extraction (`Extract`) for `NV_NATIVE_RENDERER=1`.
//!
//! Replaces main-thread per-draw Gamebryo setup (`set_world_view_constants`, `eye_pos`, `lights`,
//! `set_shader_constants`, `NiDX9RenderState` setters, and `Chunk::push`) with a flat SoA
//! [`d3d9_stream::scene::ExtractedScene`] pushed to `d3d9-stream` as `Entry::Scene`.
//! Cold draws run through the reference path once while tagging `CaptureNext` + `UpdateDynamic`
//! so the render thread snapshots the exact resolved `DrawPacket` and register banks. Unrecognized
//! shaders, hooks (`HOOKED_DRAW_SET` / non-direct families), particles, and unpacked geometry bail
//! out cleanly in exact stream order.
//!
//! From phaseone's PR #21 (draft, `97d222ec5`). Switch (b210): the operations go inside the native
//! section's packets ([`engine_core::native_renderer`]); a resource that goes takes only its own
//! templates ([`forget_destroyed`]); a template the render thread lacks is captured again
//! ([`d3d9_stream::scene::take_missing`]); and a capture begins its shader's pass again, so that
//! the constants sent only by a pass's first draw (fog, time) are seen.

use super::moved::LightRows;
use super::skinned::{self, SkinRegisters};
use crate::shader::layout::{
    NiDX9Renderer, NiGeometry, NiGeometryData, NiProperty, NiSkinInstance, NiSkinPartition,
    RenderPass,
};
use d3d9_stream::scene::{
    DynamicBindings, ExtractedScene, FrameSceneData, PixelConstant, SceneOp, DRAW_ALPHA,
    DRAW_DIR_LIGHT0, DRAW_HAS_TRANSFORM, DRAW_PASS_244, DRAW_PASS_FC, DRAW_STATIC_OPAQUE,
    DYN_WORLD_3_ROWS, NONE_REG, ONLY_ALPHA, SUN_COLOR_VALID, SUN_DIR_VALID, VERTEX_REGISTER,
};
use engine_core::native_renderer::{self, BailoutReason};
use engine_core::ptr::Ptr;
use engine_core::typed::FamilyId;
use engine_core::{typed_call, Engine};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

/// Families that must be direct (not hooked or disabled) for the native renderer to run.
const REQUIRED_FAMILIES: &[FamilyId] = &[
    crate::shader::FAMILY,
    crate::draw::FAMILY,
    crate::render::FAMILY,
    crate::dispatch::FAMILY,
];

/// Hooked draw-set addresses checked before activating the native renderer on a frame.
const HOOKED_DRAW_SET: &[u32] = &[0x00b5_4090];

/// `NiDX9Renderer` singleton (`011f4748`), camera origin (`011f474c`), and eye (`011fa2a0`).
const RENDERER_SINGLETON: u32 = 0x011f_4748;
const CAMERA_ORIGIN: u32 = 0x011f_474c;
const EYE_POSITION: u32 = 0x011f_a2a0;
const FOG_PARAMETERS: u32 = 0x011f_a280;
const FOG_COLOUR: u32 = 0x011f_a290;
const FOG_FAR_DEFAULT: u32 = 0x010a_d6e0;
const GAME_TIMES: u32 = 0x011f_940c;
const HDR_LIGHT_SCALE: u32 = 0x011f_9184;
const EXTRA_LIGHT_SCALE: u32 = 0x011f_9190;
const CURRENT_SHADER: u32 = 0x011f_fe2c;
const NULL_BOUND: u32 = 0x011f_4288;

/// Static constant buffer addresses recognized in `NiD3DShaderConstantMap` uploads.
const ADDR_EYE_VECTOR: u32 = 0x011f_d894;
const ADDR_EYE_DIRECTION: u32 = 0x011f_d8a4;
const ADDR_SHADOW_PROJECTION: u32 = 0x011f_d968;
const ADDR_LIGHT_VECTORS: u32 = 0x011f_d9a8;
/// Switch (b239): the lights' reaches and directions as they are in the world, the object's cube matrix and its
/// bound's centre less the camera.
const ADDR_LIGHT_DIRECTIONS: u32 = 0x011f_a1f0;
const ADDR_OBJECT_TO_CUBE: u32 = 0x011f_ecc8;
const ADDR_BOUND_CENTRE: u32 = 0x011f_d8b4;
const ADDR_AMBIENT_ROW: u32 = 0x011f_a0c0;
/// Switch (b248): where the near land covers the distant one, from the camera (`HighDetailRange`), and what
/// `geometry::vertex_entry_16` makes it from: the loaded cells' centre and half size, and the exe's 15.0.
const ADDR_DETAIL_RANGE: u32 = 0x011f_a2e0;
const DETAIL_SOURCE: u32 = 0x011f_95f4;
const DETAIL_MARGIN: u32 = 0x0101_5a38;
const ADDR_LIGHT_COLOURS: u32 = 0x011f_a0d0;
/// The colour a point light gets when its property is darkened (`lighting::light_setup`).
const DIMMED_LIGHT: u32 = 0x011f_4998;
const ADDR_L30_AMBIENT: u32 = 0x0120_1b30;
const ADDR_L30_EYE: u32 = 0x0120_1360;
const ADDR_L30_FOG: u32 = 0x0120_1bc0;
const ADDR_SKY_EYE: u32 = 0x011f_f8c8;
/// Switch (b234): the constants that hold nothing of a point light: the object's cube matrix, the fog,
/// the eye, the ambient row and the tint. A pass that sends only these doesn't show one.
const ADDR_LIGHTLESS: [u32; 6] = [
    ADDR_OBJECT_TO_CUBE,
    FOG_PARAMETERS,
    FOG_COLOUR,
    ADDR_EYE_VECTOR,
    ADDR_AMBIENT_ROW,
    0x011f_a2d0,
];
const HDR_FLAG: u32 = 0x011f_941e;
const NO_EXTRA_LIGHT_SCALE: u32 = 0x011f_9427;
const PASS_230_FADE_RUNNING: u32 = 0x011f_94aa;
const PASS_230_START_TIME: u32 = 0x011f_94ac;
const PASS_230_DURATION: u32 = 0x011a_d838;
const PASS_230_TO_X: u32 = 0x011f_962c;
const PASS_230_TO_Y: u32 = 0x011f_9630;

/// Shader vtable slots checked for `ShadowLightShader` compatibility.
const SLOT_GEOMETRY_A: u32 = 0x78;
const SLOT_GEOMETRY_B: u32 = 0x7c;
const SLOT_GEOMETRY_DONE: u32 = 0x8c;
const SLOT_DRAW: u32 = 0x6c;
const SLOT_RENDER_IMMEDIATE: u32 = 0xe0;
const SLOT_BEGIN_PASS: u32 = 0xf0;
const SHADOW_LIGHT_BEGIN_PASS: u32 = 0x00b7_af80;
const SHADOW_LIGHT_GEOM_A: u32 = 0x00b7_d200;
const SHADOW_LIGHT_GEOM_B: u32 = 0x00b7_dab0;
const SHADOW_LIGHT_GEOM_DONE: u32 = 0x00b7_c320;
const STANDARD_PREPARE_STREAMS: u32 = 0x00e8_12f0;
const TRI_SHAPE_RENDER_IMMEDIATE: u32 = 0x00a7_4600;
const TRI_STRIPS_RENDER_IMMEDIATE: u32 = 0x00a7_1d70;

/// Switch (b235): the no-lighting shader (`BSShaderNoLighting`: signs, neons, screens, glows), its slots as
/// the exe's, its property's vtable (`BSShaderNoLightingProperty`, 0x80 bytes) and the registers its vertex
/// map gives the world, the world in the camera and the camera's direction
/// (`shader::unlit_shader::create_constant_maps`).
const UNLIT_SHADER: u32 = 0x010b_b230;
const UNLIT_BEGIN_PASS: u32 = 0x00bc_6970;
const UNLIT_SLOTS: [(u32, u32); 6] = [
    (SLOT_GEOMETRY_A, 0x00bc_8d40),
    (SLOT_GEOMETRY_B, 0x00bc_9a50),
    (0x80, 0x00bc_8ed0),
    (SLOT_GEOMETRY_DONE, 0x00bc_8d90),
    (SLOT_BEGIN_PASS, UNLIT_BEGIN_PASS),
    (SLOT_DRAW, STANDARD_PREPARE_STREAMS),
];
const UNLIT_PROPERTY: u32 = 0x010a_e670;
const UNLIT_WORLD_REG: u16 = 8;
const UNLIT_WORLD_VIEW_REG: u16 = 0x24;
const UNLIT_VIEW_DIR_REG: u16 = 0x29;
/// Switch (b247): the lighting 3.0 shader (`lighting30`), its slots as the exe's, and the constants its passes
/// 0x181 and 0x190 send: the fog, the ambient, the eye from the object, the emittance, the material and the
/// lights (a row for their number, then each one's colour and place).
const LIGHTING30: u32 = 0x010b_a0f8;
const LIGHTING30_BEGIN_PASS: u32 = 0x00bb_e020;
const LIGHTING30_SLOTS: [(u32, u32); 9] = [
    (SLOT_GEOMETRY_A, 0x00bb_e650),
    (SLOT_GEOMETRY_B, 0x00bb_ef90),
    (0x80, 0x00bb_c5c0),
    (SLOT_GEOMETRY_DONE, 0x00bb_eef0),
    (SLOT_BEGIN_PASS, LIGHTING30_BEGIN_PASS),
    (0xfc, 0x00bb_e120),
    (0x13c, 0x00c0_cd80),
    (0x140, 0x00c0_cf10),
    (SLOT_DRAW, STANDARD_PREPARE_STREAMS),
];
const L30_SWITCH_FOG: u32 = 0x0120_13b0;
const L30_EYE_FROM_OBJECT: u32 = 0x0120_1b40;
const L30_EMITTANCE: u32 = 0x0120_1b50;
const L30_MATERIAL: u32 = 0x0120_1b60;
const L30_LIGHTS: u32 = 0x0120_1c70;
/// The texture its pass 0x181 takes beside its property's (`lighting30::stage_constants`).
const L30_TEXTURE: u32 = 0x011f_9530;
/// The renderer's inverse view matrix (`draw::defined`).
const INVERSE_VIEW: u32 = 0xa40;

/// Maximum cached templates before clearing to bound host memory on long sessions.
const MAX_CACHED_TEMPLATES: usize = if cfg!(target_os = "horizon") {
    8_192
} else {
    32_768
};

/// Switch (b231): the shader and alpha property fields a template is checked against, as the
/// statistics name them.
const PROPERTY_FIELDS: [&str; 11] = [
    "objeto",
    "flags +20",
    "flags +24",
    "alfa +28",
    "desvanecido +2c",
    "+30",
    "distancia +34",
    "texturas",
    "pasada 230",
    "flags de alfa",
    "prueba de alfa",
];

/// Switch (b243): what made a template's lights differ, as the statistics name it.
const LIGHT_CHANGES: [&str; 6] = [
    "lista o direccional",
    "material, niebla o desvanecido",
    "color sin fila",
    "lugar sin fila",
    "objeto movido sin fila",
    "sol",
];

/// Fast FxHash-style word-wise hasher for integer draw keys.
#[derive(Default)]
struct FastHash(u64);

const FX_SEED: u64 = 0x517c_c1b7_2722_0a95;

impl FastHash {
    #[inline(always)]
    fn add_word(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(FX_SEED);
    }
}

impl Hasher for FastHash {
    #[inline(always)]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline(always)]
    fn write_u32(&mut self, i: u32) {
        self.add_word(u64::from(i));
    }

    #[inline(always)]
    fn write_u64(&mut self, i: u64) {
        self.add_word(i);
    }

    #[inline(always)]
    fn write_usize(&mut self, i: usize) {
        self.add_word(i as u64);
    }

    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            self.add_word(u64::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]));
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            self.add_word(u64::from(u32::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3],
            ])));
            bytes = &bytes[4..];
        }
        for &b in bytes {
            self.add_word(u64::from(b));
        }
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHash>>;

#[derive(Clone, Copy)]
struct SunInfo {
    light_ptr: u32,
    dir: [f32; 3],
    diffuse: [f32; 3],
    ambient: [f32; 3],
}

/// Lookup key identifying a draw's static shader/geometry/order identity.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct DrawKey {
    geometry: u32,
    pass_type: u32,
    shader: u32,
    order_flags: u32,
}

/// Cached validity signature for a previously captured draw template.
#[derive(Clone, Copy)]
struct CachedDraw {
    /// The first of [`CachedDraw::templates`].
    template_id: u32,
    /// Switch (b245): how many templates the draw is (a skinned one has one a partition), and where what its
    /// skin gives goes.
    parts: u32,
    skin: Option<SkinRegisters>,
    /// Switch (b244): where the property's alpha went, so that a change of it goes with the draw.
    alpha_row: AlphaRow,
    /// Switch (b248): the vertex register of `HighDetailRange`, which changes with the loaded cells.
    range_reg: u16,
    /// Switch (b249): the camera of the capture. The shader compares that range with the piece's place, two rows
    /// (`ObjToCubeSpace`) the template keeps as captured: the range has to be from the same camera, not today's.
    range_camera: [f32; 2],
    model_data: u32,
    buffer_data: u32,
    shader_prop: u32,
    prop_flags: u32,
    prop_flags2: u32,
    alpha_bits: u32,
    fade_bits: u32,
    prop_word_30: u32,
    prop_dist_34: u32,
    tex_sig: u64,
    extra_sig: u64,
    alpha_prop_flags: u16,
    alpha_test_ref: u8,
    hdr_bits: u32,
    light_sig: u64,
    /// Switch (b243): the part of `light_sig` that is the lights' alone (for the statistics), and the point
    /// lights' places, which go with the draw in its light rows.
    lights_alone: u64,
    place_sig: u64,
    /// Switch (b232): the point lights' colours at the capture, and the first pixel register and the
    /// rows they went to (0 rows: they went elsewhere, and a change captures again).
    colour_sig: u64,
    colour_reg: u16,
    colour_rows: u8,
    /// Switch (b234): no constant of the draw came from its point lights, whose signature is then all in
    /// `colour_sig` and doesn't count ([`PointLights::Apart`]).
    unlit: bool,
    /// Switch (b239): the light rows the draw's constants hold, and what they were made with: the object's
    /// place and the fade.
    light_rows: LightRows,
    place: ([f32; 9], [f32; 4]),
    fade: f32,
    base_sun_diffuse: [f32; 3],
    base_sun_ambient: [f32; 3],
    has_dynamic_ambient: bool,
    has_dynamic_diffuse: bool,
    sort_bucket_key: u64,
    draw_flags: u8,
}

impl CachedDraw {
    fn templates(&self) -> std::ops::Range<u32> {
        self.template_id..self.template_id.saturating_add(self.parts)
    }
}

/// Switch (b245): a skinned draw's capture under way: a template for each partition, numbered on from `first`.
#[derive(Default)]
struct SkinCapture {
    first: u32,
    /// 0: the capture is of a draw without a skin.
    parts: u32,
    armed: u32,
    /// The bones' first register, the camera's matrix seen, and something no template can follow.
    bones: Option<u32>,
    camera: bool,
    lost: bool,
    /// The Direct3D 9 objects the partitions' draws name.
    objects: Vec<u32>,
    sun: ([f32; 3], [f32; 3]),
}

/// The distant land's `HighDetailRange` now, as `geometry::vertex_entry_16` makes it: `source` the loaded cells'
/// centre and half size, `camera` the origin the piece's place was sent from (its template's capture).
fn detail_range(source: [f32; 4], camera: [f32; 2], margin: f64) -> [f32; 4] {
    #[allow(clippy::cast_possible_truncation)]
    let less = |v: f32| (f64::from(v) - margin) as f32;
    [
        source[0] - camera[0],
        source[1] - camera[1],
        less(source[2]),
        less(source[3]),
    ]
}

/// Switch (b247): a lighting 3.0 draw's capture under way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct L30Capture {
    on: bool,
    /// It sent a constant no template of this shader follows.
    lost: bool,
    eye: bool,
    /// The first light's colour row, and how many lights there are.
    colours: Option<(u16, u8)>,
}

impl L30Capture {
    /// A constant sent; `out` and `rows` take what follows the object, the camera and the lights.
    fn note(
        &mut self,
        (pixel, register): (bool, u16),
        data: u32,
        count: u32,
        out: &mut DynamicBindings,
        rows: &mut LightRows,
    ) {
        match (data, pixel) {
            (L30_SWITCH_FOG, false) | (ADDR_L30_AMBIENT | L30_EMITTANCE | L30_MATERIAL, true) => {}
            (L30_EYE_FROM_OBJECT, true) if count == 1 => {
                out.eye_ps_reg = register;
                self.eye = true;
            }
            (L30_LIGHTS, true) if self.colours.is_none() && count % 2 == 1 => {
                let lights = count / 2;
                self.lost |= lights > 8;
                self.colours = Some((register + 1, u8::try_from(lights).unwrap_or(0)));
                rows.note_every(2, true, register + 2, 0, lights);
            }
            _ => self.lost = true,
        }
    }

    /// Whether the template can follow a draw with `lights`.
    fn follows(&self, lights: u32) -> bool {
        self.eye && !self.lost && (self.colours).is_some_and(|(_, n)| u32::from(n) == lights)
    }
}

/// What a lighting 3.0 draw's constants and stages come from beside what every lit draw's do
/// (`lighting30::setup_constants`, `stage_textures`): the property's emittance and textures, the first light's
/// direction and alpha, and `frame` ([`FrameGlobals::lighting30`]). `state` is the geometry's properties. `None` for a draw
/// with more than that, or whose lights aren't a directional one and then point ones, as the shader takes them.
fn lighting30_signature(
    e: &Engine,
    state: u32,
    property: u32,
    (count, list): (u32, u32),
    frame: u64,
) -> Option<u64> {
    let word = |at: u32| e.global::<u32>(at);
    if property == 0 || list == 0 || !(1..=8).contains(&count) {
        return None;
    }
    // (Darkened, the point lights get the exe's zero colour.)
    if !(e.global::<f32>(property.wrapping_add(0x6c)) >= 1.0) {
        return None;
    }
    let (material, stencil) = (word(state + 8), word(state + 0x10));
    if material == 0 || (stencil != 0 && super::packet::ni_property_flags(e, stencil) & 1 != 0) {
        return None;
    }
    let mode = super::packet::shader_mode(e);
    if matches!(mode, 8 | 0xa | 0xf) {
        return None;
    }
    let mut h = mix(frame, mode);
    for i in 0..count {
        let pass_light = word(list.wrapping_add(4 * i));
        if pass_light == 0 {
            return None;
        }
        let light = word(pass_light.wrapping_add(0xf8));
        let point = word(pass_light.wrapping_add(0xf4)) & 0xff != 0;
        if light == 0 || point != (i != 0) {
            return None;
        }
        if i == 0 {
            h = mix(h, word(pass_light.wrapping_add(0xd4)));
            for at in [LIGHT_DIR_X_OFF, LIGHT_DIR_Y_OFF, LIGHT_DIR_Z_OFF] {
                h = mix(h, word(light.wrapping_add(at)));
            }
        }
    }
    for at in [0x84, 0x88, 0x8c, 0x90] {
        h = mix(h, word(property.wrapping_add(at)));
    }
    for at in [0xac, 0xb0, 0xb4] {
        let source = word(property.wrapping_add(at));
        h = mix(h, if source == 0 { 0 } else { word(source) });
    }
    Some(h)
}

/// Switch (b245): a skin's partitions as its draw would draw them now.
struct SkinDraw {
    skin: u32,
    /// Each partition drawn and the one whose bones it takes.
    parts: Vec<(u32, u32)>,
    /// Of the partitions and their buffers.
    sig: u32,
}

/// The skin's partitions, or why its draw goes the plain way.
fn skin_draw(
    e: &mut Engine,
    geometry: Ptr<NiGeometry>,
    skin: Ptr<NiSkinInstance>,
    shader: u32,
) -> Result<SkinDraw, &'static str> {
    if !follows_skins() {
        return Err("piel");
    }
    if e.global::<u32>(shader) == UNLIT_SHADER
        || crate::slot_target(e, shader, SLOT_PARTITION) != SKINNED_PARTITION
        || e.mem.u32(shader.wrapping_add(0x38)) != 0
    {
        return Err("piel: shader");
    }
    // As `render::draw::is_skinned` tells a skinned draw from a plain one.
    let data = e.get(geometry, NiGeometry::m_spModelData);
    let partition_data = e.get(skin, NiSkinInstance::m_spSkinPartition);
    if data.is_null() || partition_data.is_null() || e.get(data, NiGeometryData::m_pkBuffData) != 0
    {
        return Err("piel: sin partes");
    }
    let partitions = e.get(partition_data, NiSkinPartition::m_pkPartitions);
    let count = e.get(partition_data, NiSkinPartition::m_uiPartitions);
    if partitions == 0
        || count == 0
        || count as usize > skinned::MAX_PARTS
        || e.mem.u32(partitions.wrapping_add(PARTITION_BUFFER)) == 0
    {
        return Err("piel: sin partes");
    }
    let flags = crate::shader::batch::partition_flags(e, skin);
    let drawn = if flags == 0 {
        skinned::drawn(count, None)
    } else {
        let read = |i: u32| {
            let at = flags.wrapping_add(4 * i);
            (e.mem.u8(at) != 0, e.mem.u8(at.wrapping_add(1)) != 0)
        };
        skinned::drawn(count, Some(&read))
    };
    if drawn.is_empty() {
        return Err("piel: sin partes");
    }
    let mut sig = mix(0xcbf2_9ce4_8422_2325u64, skin.addr());
    let mut parts = Vec::with_capacity(drawn.len());
    for (part, bones) in drawn {
        let [part, bones] =
            [part, bones].map(|i| partitions.wrapping_add(i.wrapping_mul(PARTITION_SIZE)));
        let buffer = e.mem.u32(part.wrapping_add(PARTITION_BUFFER));
        if buffer == 0
            || !crate::shader::state::has_streams(e, Ptr::new(buffer))
            || e.mem.u32(buffer.wrapping_add(0x34)) == 0
            || e.mem.u32(buffer.wrapping_add(0x48)) != 1
        {
            return Err("piel: malla sin empaquetar");
        }
        sig = mix(mix(mix(sig, part), bones), buffer);
        // Where in its buffers the partition is: they are shared, and packing it again may move it.
        for at in [0x30, 0x34, 0x38] {
            sig = mix(sig, e.mem.u32(buffer.wrapping_add(at)));
        }
        parts.push((part, bones));
    }
    #[allow(clippy::cast_possible_truncation)]
    let sig = (sig ^ (sig >> 32)) as u32;
    Ok(SkinDraw {
        skin: skin.addr(),
        parts,
        // (0 is a geometry without a buffer.)
        sig: sig.max(1),
    })
}

/// What a skinned draw's template hit still needs, once out of the state's borrow.
struct SkinHit {
    registers: SkinRegisters,
    template_id: u32,
    sort_bucket_key: u64,
    draw_flags: u8,
    /// [`skinned::at_origin`], and the object's own place, which only the eye's rows take.
    place: ([f32; 9], [f32; 4]),
    own: [f32; 4],
    bound: [f32; 4],
    colours: LightColours,
    moved: MovedRows,
    check: bool,
}

impl SkinHit {
    /// Partition `k` of `draw` as the last draw of `batch`: its template, the camera's and lights' rows as for a
    /// plain draw, and its bones from the skin's matrices (`skin::bone_setup`'s upload).
    fn put(
        &self,
        e: &Engine,
        draw: &SkinDraw,
        k: usize,
        pass_type: u32,
        batch: &mut ExtractedScene,
    ) {
        let (rot, pos_scale) = self.place;
        batch.push_draw(
            self.template_id.wrapping_add(u32::try_from(k).unwrap_or(0)),
            self.sort_bucket_key,
            u16::try_from(pass_type).unwrap_or(0),
            self.draw_flags,
            rot,
            pos_scale,
            self.bound,
        );
        self.colours.put(batch);
        put_moved(self.moved.clone(), batch);
        let shine = self.draw_flags & DRAW_PASS_244 != 0;
        let eye = batch.frame.camera_eye;
        put_moved(Some(self.registers.eye_rows(shine, eye, self.own)), batch);
        let index = u32::try_from(batch.len().saturating_sub(1)).unwrap_or(0);
        let (matrices, bones) = (e.mem.u32(draw.skin.wrapping_add(0x28)), draw.parts[k].1);
        let count = u32::from(e.mem.u16(bones.wrapping_add(PARTITION_BONES)));
        let indices = e.mem.u32(bones.wrapping_add(4));
        batch.pixel_constants.reserve(3 * count as usize);
        for bone in 0..count {
            let from = u32::from(e.mem.u16(indices.wrapping_add(2 * bone)));
            let from = matrices.wrapping_add(from * 0x30);
            for row in 0..3 {
                let at = from.wrapping_add(0x10 * row);
                batch.pixel_constants.push(PixelConstant {
                    draw: index,
                    register: VERTEX_REGISTER
                        | (self.registers.bones + u16::try_from(3 * bone + row).unwrap_or(0)),
                    value: [0u32, 4, 8, 12].map(|word| e.mem.f32(at.wrapping_add(word))),
                });
            }
        }
    }
}

#[derive(Default)]
struct ShaderStat {
    draws: u64,
    hits: u64,
    misses: u64,
    bailouts: u64,
    ns: u64,
}

/// Switch (b244): where a property's alpha (+0x28) goes in a capture's constants, as
/// `geometry::ambient_emittance` leaves it: the fourth word of the ambient row.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct AlphaRow {
    /// The pixel register of the ambient row, with `sent`.
    register: u16,
    sent: bool,
    /// The row's fourth word is the alpha itself, with nothing else in it (a shine's: times [`shine_fade`]).
    plain: bool,
    /// The row also went where it isn't followed.
    lost: bool,
}

impl AlphaRow {
    /// `count` rows sent from `data` on.
    fn note(&mut self, pixel: bool, register: u16, data: u32, count: u32) {
        if self.sent || !pixel || count != 1 || data != ADDR_AMBIENT_ROW {
            self.lost = true;
            return;
        }
        self.register = register;
        self.sent = true;
    }

    /// Whether a draw with another alpha is this capture's with that alpha in its row.
    fn follows(&self) -> bool {
        self.plain && !self.lost
    }
}

/// The fourth word of a draw's ambient row: a shine (0x244 to 0x24b) fades its alpha by its distance, `fade`
/// being [`shine_fade`]'s.
fn alpha_word(pass_type: u32, alpha_bits: u32, fade: u32) -> f32 {
    let alpha = f32::from_bits(alpha_bits);
    if (0x244..=0x24b).contains(&pass_type) {
        alpha * f32::from_bits(fade)
    } else {
        alpha
    }
}

/// Whether a property with this alpha and fade is blended whatever its alpha property says
/// (`accumulator::set_blend_of`), which is all a draw takes from the fade (+0x2c). NaN as the exe: not below.
fn fades(alpha_bits: u32, fade_bits: u32) -> bool {
    1.0 > f32::from_bits(alpha_bits) || 1.0 > f32::from_bits(fade_bits)
}

/// Whether a draw captured with `old` (alpha and fade) can't be drawn with `new` from its template.
fn alpha_breaks(row: &AlphaRow, follow: bool, old: (u32, u32), new: (u32, u32)) -> bool {
    if old == new {
        return false;
    }
    !follow || fades(old.0, old.1) != fades(new.0, new.1) || (old.0 != new.0 && !row.follows())
}

#[derive(Clone, Copy, Default)]
struct FrameGlobals {
    hdr_on: bool,
    no_extra: bool,
    extra_light_scale: f32,
    hdr_light_scale_bits: u32,
    hdr_extra_mix_bits: u32,
    pass_230_steady: bool,
    /// Switch (b235): the fog as the unlit shader takes it ([`unlit_fog`]).
    unlit_fog: u64,
    /// Switch (b247): what the lighting 3.0 draws take from the frame.
    lighting30: u64,
}

fn snapshot_globals(e: &mut Engine) -> FrameGlobals {
    let unlit_fog = unlit_fog(e);
    let mut lighting30 = mix(unlit_fog, e.global::<u32>(L30_TEXTURE));
    lighting30 = mix(
        lighting30,
        e.global::<u32>(crate::shader::lighting::THRESHOLD),
    );
    let hdr_on = e.global::<u8>(HDR_FLAG) != 0;
    let no_extra = e.global::<u8>(NO_EXTRA_LIGHT_SCALE) != 0;
    let extra_bits = e.global::<u32>(EXTRA_LIGHT_SCALE);
    let hdr_bits = e.global::<u32>(HDR_LIGHT_SCALE);
    let pass_230_steady = if e.global::<u8>(PASS_230_FADE_RUNNING) == 0 {
        let elapsed = f64::from(e.global::<f32>(GAME_TIMES) - e.global::<f32>(PASS_230_START_TIME));
        let scale = f64::from(e.global::<f32>(PASS_230_DURATION)) * 5.0;
        scale > 0.0 && elapsed >= scale
    } else {
        false
    };
    FrameGlobals {
        hdr_on,
        no_extra,
        extra_light_scale: f32::from_bits(extra_bits),
        hdr_light_scale_bits: hdr_bits,
        hdr_extra_mix_bits: hdr_bits.wrapping_mul(31).wrapping_add(extra_bits),
        pass_230_steady,
        unlit_fog,
        lighting30: mix(lighting30, u32::from(no_extra)),
    }
}

struct ExtractState {
    active: bool,
    clip_state: u8,
    decal_state: u8,
    sun_light_ptr: u32,
    cached_sun: Option<SunInfo>,
    globals: FrameGlobals,
    /// Per-frame cache of `(shader_vtable, geometry_vtable) -> eligible` (cleared each frame so
    /// dynamically installed hooks are always respected without 6 `slot_target` calls per draw).
    eligible_vtables: FastMap<(u32, u32), bool>,
    captured_dyn: DynamicBindings,
    /// The rows of light colours the capture under way sent to the pixel program, and whether a colour also went elsewhere.
    captured_colours: (u8, bool),
    /// Whether the capture under way sent a constant not in [`ADDR_LIGHTLESS`].
    captured_lit: bool,
    captured_rows: LightRows,
    captured_alpha: AlphaRow,
    captured_skin: SkinCapture,
    captured_l30: L30Capture,
    /// Switch (b248): the vertex register the capture sent `HighDetailRange` to.
    captured_range: u16,
    next_template_id: u32,
    last_destroy_gen: u64,
    cache: FastMap<DrawKey, CachedDraw>,
    /// Switch (b217): draws whose template a light change broke three times within 60 frames, by
    /// key: the light misses counted and the frame of the first, or `u64::MAX` and the frame until
    /// which the draw goes by the reference path. Flickering lights (fires, lamps) change the light
    /// signature every frame, and each recapture costs more than the plain draw: the Prospector
    /// saloon lost 25% with 75 recaptures a frame.
    unstable: FastMap<DrawKey, (u64, u64)>,
    /// The cached draws that name each Direct3D 9 object (some since captured again or gone).
    by_object: FastMap<u32, Vec<(DrawKey, u32)>>,
    /// Batches sent and draws handed over, for the report.
    batches: u64,
    sent: u64,
    forgotten: u64,
    missing: u64,
    batch: ExtractedScene,
    encode_buf: Vec<u8>,
    frame_count: u64,
    frame_items: u64,
    check_count: u64,
    stats_by_vtable: FastMap<u32, ShaderStat>,
    bail_by_pair: FastMap<(u32, u32, &'static str), u64>,
    miss_reasons: [u64; 6], // 0=first, 1=destroy_gen, 2=hdr, 3=light, 4=prop, 5=data/buf
    /// Switch (b231): which of [`PROPERTY_FIELDS`] differed in the captures counted as `prop`.
    property_changes: [u64; PROPERTY_FIELDS.len()],
    /// Switch (b243): what of [`LIGHT_CHANGES`] differed in the captures counted as light.
    light_changes: [u64; LIGHT_CHANGES.len()],
    /// Switch (b232): draws that took their lights' new colours without a capture.
    colours_followed: u64,
    /// Switch (b239): draws given their light rows again, their object having moved.
    moves_followed: u64,
    /// Switch (b244): draws given their alpha or fade without a capture.
    alphas_followed: u64,
    /// Switch (b245): skinned draws drawn from their partitions' templates.
    skins_followed: u64,
}

impl Default for ExtractState {
    fn default() -> Self {
        Self {
            active: false,
            clip_state: 1,
            decal_state: 0,
            sun_light_ptr: 0,
            cached_sun: None,
            globals: FrameGlobals::default(),
            eligible_vtables: FastMap::default(),
            captured_dyn: DynamicBindings::default(),
            captured_colours: (0, false),
            captured_lit: false,
            captured_rows: LightRows::default(),
            captured_alpha: AlphaRow::default(),
            captured_skin: SkinCapture::default(),
            captured_l30: L30Capture::default(),
            captured_range: NONE_REG,
            next_template_id: 1,
            last_destroy_gen: 0,
            cache: FastMap::default(),
            unstable: FastMap::default(),
            by_object: FastMap::default(),
            batches: 0,
            sent: 0,
            forgotten: 0,
            missing: 0,
            batch: ExtractedScene::with_capacity(1024),
            encode_buf: Vec::with_capacity(128 * 1024),
            frame_count: 0,
            frame_items: 0,
            check_count: 0,
            stats_by_vtable: FastMap::default(),
            bail_by_pair: FastMap::default(),
            miss_reasons: [0; 6],
            property_changes: [0; PROPERTY_FIELDS.len()],
            light_changes: [0; LIGHT_CHANGES.len()],
            colours_followed: 0,
            moves_followed: 0,
            alphas_followed: 0,
            skins_followed: 0,
        }
    }
}

static CAPTURING: AtomicBool = AtomicBool::new(false);

/// Fast check read by `constants::set_shader_constants` during cold-draw capture.
#[inline(always)]
pub(crate) fn is_capturing() -> bool {
    CAPTURING.load(Ordering::Relaxed)
}

/// Switch (b226), with `NV_NATIVE_RENDERER_STATS=2`: which constants the draws no template covers send,
/// and how often each differs from the same geometry's last one. What a template must follow by itself
/// (the camera's, the lights') before [`check_vtable_pair`] may let the lighting 3.0 shader in.
static SURVEYING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Survey {
    /// The draw under way: its geometry and pass type.
    draw: (u32, u32),
    /// By geometry, pass type, program and register: the last words' hash.
    last: FastMap<(u32, u32, u32), u64>,
    /// By pass type, program and register: the data's address, the registers, the kind's words, the
    /// times sent and the times changed.
    rows: std::collections::BTreeMap<(u32, u32, u32), (u32, u32, u32, u64, u64)>,
}

thread_local! {
    static SURVEY: RefCell<Survey> = RefCell::new(Survey::default());
}

fn survey_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NV_NATIVE_RENDERER_STATS").is_ok_and(|v| v.trim() == "2"))
}

#[inline(always)]
pub(crate) fn is_surveying() -> bool {
    SURVEYING.load(Ordering::Relaxed)
}

/// One entry of a constant map about to be sent (`predefined`: its value is worked out by the map, so
/// only its words are kept).
pub(crate) fn survey(e: &Engine, entry: u32, predefined: bool) {
    let word = |at: u32| e.mem.u32(entry.wrapping_add(at));
    let (program, register, count) = (word(0x18), word(0x1c), word(0x20));
    let data = if predefined { word(0x24) } else { word(0x30) };
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    if !predefined && data != 0 {
        for k in 0..count.min(64) * 4 {
            hash = mix(
                hash,
                super::capture::own_at::<u32>(e, data.wrapping_add(4 * k)),
            );
        }
    }
    SURVEY.with(|s| {
        let s = &mut *s.borrow_mut();
        let (geometry, pass_type) = s.draw;
        if s.last.len() > 65_536 {
            s.last.clear();
        }
        let at = (program << 16) | (register & 0xffff);
        let old = s.last.insert((geometry, pass_type, at), hash);
        let row =
            s.rows
                .entry((pass_type, program, register))
                .or_insert((data, count, word(0x14), 0, 0));
        row.3 += 1;
        row.4 += u64::from(old.is_some_and(|old| old != hash));
    });
}

/// Runs a draw the plain way with its constants surveyed, when that is asked for.
fn surveyed<R>(e: &mut Engine, draw: (u32, u32), run: impl FnOnce(&mut Engine) -> R) -> R {
    if !survey_on() {
        return run(e);
    }
    SURVEY.with(|s| s.borrow_mut().draw = draw);
    SURVEYING.store(true, Ordering::Relaxed);
    let out = run(e);
    SURVEYING.store(false, Ordering::Relaxed);
    out
}

/// The survey's rows since the last report, one line each.
fn survey_report(out: &mut String) {
    use std::fmt::Write;
    SURVEY.with(|s| {
        for ((pass, program, register), (data, count, kind, seen, changed)) in
            std::mem::take(&mut s.borrow_mut().rows)
        {
            let _ = write!(
                out,
                "\n  constante pasada={pass:#05x} {}{register} x{count} de {data:08x} tipo {kind:08x}: {seen} envíos, {changed} distintos",
                if program == 2 { "ps c" } else { "vs c" }
            );
        }
    });
}

/// Records an enabled constant-map upload observed during a cold-draw reference pass.
pub(crate) fn note_constant_upload(program_type: u32, register: u32, data: u32, count: u32) {
    let Ok(reg) = u16::try_from(register) else {
        return;
    };
    if reg >= 256 || count == 0 {
        return;
    }
    let is_pixel = program_type == 2;
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let ExtractState {
            captured_dyn: out,
            captured_colours: colours,
            captured_lit: lit,
            captured_rows: light_rows,
            captured_alpha: alpha,
            captured_skin: skin,
            captured_l30: lighting30,
            captured_range: range,
            ..
        } = &mut *st;
        if lighting30.on {
            return lighting30.note((is_pixel, reg), data, count, out, light_rows);
        }
        if data == ADDR_OBJECT_TO_CUBE && out.flags & 1 == 0 {
            // (With a skin it is the first light's matrix from the camera: `geometry::obj_to_cube`.)
            skin.lost = true;
        }
        if (ADDR_AMBIENT_ROW..ADDR_AMBIENT_ROW + 0x10).contains(&data) {
            alpha.note(is_pixel, reg, data, count);
        }
        if data == ADDR_DETAIL_RANGE && !is_pixel {
            *range = reg;
        }
        *lit |= !ADDR_LIGHTLESS.contains(&data);
        if (ADDR_LIGHT_COLOURS..ADDR_LIGHT_COLOURS + 0x80).contains(&data)
            && !(is_pixel && data == ADDR_LIGHT_COLOURS)
        {
            colours.1 = true;
        }
        if follows_moves() {
            if (ADDR_LIGHT_VECTORS..ADDR_LIGHT_VECTORS + 0xa0).contains(&data) {
                light_rows.note(is_pixel, reg, (data - ADDR_LIGHT_VECTORS) / 0x10, count);
            } else if (ADDR_LIGHT_DIRECTIONS..ADDR_LIGHT_DIRECTIONS + 0x80).contains(&data) {
                light_rows.lost = true;
            } else if data == ADDR_BOUND_CENTRE && !is_pixel && count == 1 {
                out.bound_vs_reg = reg;
            } else if data == ADDR_OBJECT_TO_CUBE && !is_pixel && out.flags & 1 != 0 {
                // (A shine's is the renderer's world matrix by columns: `geometry::obj_to_cube`.)
                match count {
                    3 => {
                        out.world_vs_reg = reg;
                        out.flags |= DYN_WORLD_3_ROWS;
                    }
                    4 => out.world_vs_reg = reg,
                    _ => {}
                }
            }
        }
        match (data, is_pixel) {
            (ADDR_EYE_VECTOR | ADDR_L30_EYE | ADDR_SKY_EYE, false) => out.eye_vs_reg = reg,
            (ADDR_EYE_VECTOR | ADDR_L30_EYE | ADDR_SKY_EYE, true) => out.eye_ps_reg = reg,
            (ADDR_EYE_DIRECTION, false) => out.eye_dir_vs_reg = reg,
            (ADDR_EYE_DIRECTION, true) => out.eye_dir_ps_reg = reg,
            (ADDR_SHADOW_PROJECTION, false) if count >= 4 => out.shadow_proj_vs_reg = reg,
            (ADDR_LIGHT_VECTORS, false) => out.light0_dir_vs_reg = reg,
            (ADDR_LIGHT_VECTORS, true) => out.light0_dir_ps_reg = reg,
            (ADDR_LIGHT_COLOURS, true) => {
                out.light0_col_ps_reg = reg;
                colours.0 = u8::try_from(count).unwrap_or(u8::MAX);
            }
            (ADDR_AMBIENT_ROW | ADDR_L30_AMBIENT, true) => out.ambient_ps_reg = reg,
            // Do not map `ADDR_FOG_COLOURS` (`011fd9b8`, copied from `011a9bd0`) or
            // `ADDR_LAND_FOG_*` (`011fd924`/`011fd934`, zeroed when `land_values` is disabled)
            // to `frame.fog_color` / `frame.fog_params`: overwriting zeroed registers brightens
            // interior walls.
            (FOG_PARAMETERS | ADDR_L30_FOG, false) => out.fog_vs_reg = reg,
            (FOG_PARAMETERS | ADDR_L30_FOG, true) => out.fog_ps_reg = reg,
            (FOG_COLOUR, false) => out.fog_col_vs_reg = reg,
            (FOG_COLOUR, true) => out.fog_col_ps_reg = reg,
            (GAME_TIMES, false) => out.time_vs_reg = reg,
            (GAME_TIMES, true) => out.time_ps_reg = reg,
            _ => {}
        }
    });
}

/// Switch (b244): `geometry::ambient_emittance` made the ambient row for the capture under way; `plain`: its fourth
/// word is the property's alpha as it is.
pub(crate) fn note_alpha_row(plain: bool) {
    STATE.with(|s| s.borrow_mut().captured_alpha.plain = plain);
}

/// Switch (b245): `skin::bone_setup` sent the capture's bones from `register` on.
pub(crate) fn note_bones(register: u32) {
    STATE.with(|s| {
        let skin = &mut s.borrow_mut().captured_skin;
        skin.lost |= skin.bones.is_some_and(|before| before != register);
        skin.bones = Some(register);
    });
}

/// Switch (b245): the capture's draw is sent a value the constant map works out (its number in the exe's list). A
/// skinned draw takes the camera's matrix so (31: view times projection, by columns) or the view's (27); the
/// world's (19, 23) go to it too, but are the last plain draw's.
pub(crate) fn note_predefined(id: u32, register: u32) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.captured_skin.parts == 0 {
            return;
        }
        let register = u16::try_from(register).unwrap_or(NONE_REG);
        match id {
            31 => {
                st.captured_dyn.wvp_vs_reg = register;
                st.captured_skin.camera = register != NONE_REG;
            }
            27 => st.captured_dyn.world_view_vs_reg = register,
            19 | 23 | 33 => {}
            _ => st.captured_skin.lost = true,
        }
    });
}

/// Switch (b245): a partition is about to be drawn in a capture: its template is armed. False for a capture that
/// is not of a skin.
pub(crate) fn capture_partition(e: &mut Engine) -> bool {
    let armed = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let dynamic = st.captured_dyn;
        let skin = &mut st.captured_skin;
        if skin.armed >= skin.parts {
            return None;
        }
        skin.armed += 1;
        Some(SceneOp::CaptureNext {
            template_id: skin.first.wrapping_add(skin.armed - 1),
            dynamic,
            base_sun_diffuse: skin.sun.0,
            base_sun_ambient: skin.sun.1,
        })
    });
    if let Some(op) = &armed {
        submit_op(e, op);
    }
    armed.is_some()
}

/// The partition [`capture_partition`] armed is drawn: the objects its draw named.
pub(crate) fn partition_captured(e: &mut Engine) {
    let mut objects = Vec::with_capacity(32);
    native_renderer::bound(e, &mut objects);
    STATE.with(|s| {
        (s.borrow_mut().captured_skin.objects).append(&mut objects);
    });
}

thread_local! {
    static STATE: RefCell<ExtractState> = RefCell::new(ExtractState::default());
}

#[inline(always)]
fn stats_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("NV_NATIVE_RENDERER_STATS")
            .ok()
            .is_some_and(|v| matches!(v.trim(), "1" | "2" | "on" | "true"))
    })
}

/// Returns true while the current world draw is inside an active native extraction scope.
#[inline(always)]
pub fn is_active() -> bool {
    if !native_renderer::wanted() {
        return false;
    }
    STATE.with(|s| s.borrow().active)
}

/// Begins a native extraction scope at the start of `world_draw_first` (after camera setup).
pub fn begin_world_first(e: &mut Engine, render_mode: u32) {
    if !native_renderer::wanted() {
        return;
    }
    if render_mode != 0 {
        native_renderer::record_bailout(BailoutReason::NonZeroRenderMode(render_mode));
        set_active(false);
        return;
    }
    match native_renderer::check_frame(e, REQUIRED_FAMILIES, HOOKED_DRAW_SET) {
        Ok(()) => {}
        Err(reason) => {
            native_renderer::record_bailout(reason);
            set_active(false);
            return;
        }
    }
    let frame = snapshot_frame(e);
    let globals = snapshot_globals(e);
    forget_destroyed(e);
    let missing = d3d9_stream::scene::take_missing();
    let need_invalidate = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if !missing.is_empty() {
            let gone: std::collections::HashSet<u32> = missing.into_iter().collect();
            let before = st.cache.len();
            st.cache
                .retain(|_, c| !c.templates().any(|id| gone.contains(&id)));
            st.missing += (before - st.cache.len()) as u64;
        }
        let overflow = st.cache.len() > MAX_CACHED_TEMPLATES;
        if overflow {
            st.cache.clear();
            st.by_object.clear();
        }
        st.active = true;
        st.clip_state = 1;
        st.decal_state = 0;
        st.sun_light_ptr = 0;
        st.cached_sun = None;
        st.globals = globals;
        st.eligible_vtables.clear();
        st.batch.clear();
        st.batch.frame = frame;
        st.frame_count += 1;
        st.frame_items = 0;
        overflow
    });
    if need_invalidate {
        submit_op(e, &SceneOp::InvalidateTemplates);
    }
}

/// Forgets the cached draws that name a Direct3D 9 object gone since the last call, and has the
/// render thread retire their templates.
fn forget_destroyed(e: &mut Engine) {
    let now = native_renderer::destroy_gen();
    if STATE.with(|s| std::mem::replace(&mut s.borrow_mut().last_destroy_gen, now)) == now {
        return;
    }
    let gone = native_renderer::take_destroyed();
    if gone.first() == Some(&native_renderer::ALL) {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.cache.clear();
            st.by_object.clear();
        });
        submit_op(e, &SceneOp::InvalidateTemplates);
        return;
    }
    let retired = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let ExtractState {
            cache, by_object, ..
        } = &mut *st;
        let mut retired = Vec::new();
        for object in gone {
            for (key, id) in by_object.remove(&object).unwrap_or_default() {
                if cache.get(&key).is_some_and(|c| c.template_id == id) {
                    if let Some(c) = cache.remove(&key) {
                        retired.extend(c.templates());
                    }
                }
            }
        }
        st.forgotten += retired.len() as u64;
        retired
    });
    if !retired.is_empty() {
        // The draws of this batch may use them: drawn first.
        flush(e);
        submit_op(e, &SceneOp::RetireTemplates(retired));
    }
}

/// Refreshes frame constants at the start of `world_draw_second` (preserving the active scope).
pub fn resume_world_second(e: &mut Engine) {
    if !native_renderer::wanted() {
        return;
    }
    let was_active = STATE.with(|s| s.borrow().active);
    if !was_active {
        return;
    }
    if !engine_core::native_draw::in_section() {
        set_active(false);
        return;
    }
    let frame = snapshot_frame(e);
    let globals = snapshot_globals(e);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.batch.frame = frame;
        st.globals = globals;
        st.cached_sun = None;
    });
}

/// Ends the active extraction scope at the end of `world_draw_second`, flushing pending draws.
pub fn end_world(e: &mut Engine) {
    if !native_renderer::wanted() {
        return;
    }
    flush(e);
    let (frame_items, report) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.active = false;
        let items = st.frame_items;
        let report = if stats_on() && st.frame_count > 0 && st.frame_count % 300 == 0 {
            let mut rows: Vec<(u32, u64, u64, u64, u64, u64)> = st
                .stats_by_vtable
                .iter()
                .map(|(&vt, v)| (vt, v.draws, v.hits, v.misses, v.bailouts, v.ns))
                .collect();
            rows.sort_by_key(|a| std::cmp::Reverse(a.5));
            let mut pairs: Vec<((u32, u32, &'static str), u64)> =
                st.bail_by_pair.iter().map(|(&k, &v)| (k, v)).collect();
            pairs.sort_by_key(|a| std::cmp::Reverse(a.1));
            pairs.truncate(16);
            let miss = st.miss_reasons;
            let changes = st.property_changes;
            let light_changes = std::mem::take(&mut st.light_changes);
            let followed = (
                std::mem::take(&mut st.colours_followed),
                std::mem::take(&mut st.moves_followed),
                std::mem::take(&mut st.alphas_followed),
                std::mem::take(&mut st.skins_followed),
            );
            st.property_changes = [0; PROPERTY_FIELDS.len()];
            st.stats_by_vtable.clear();
            st.bail_by_pair.clear();
            st.miss_reasons = [0; 6];
            let counts = [st.batches, st.sent, st.forgotten, st.missing];
            (st.batches, st.sent, st.forgotten, st.missing) = (0, 0, 0, 0);
            Some((
                st.frame_count,
                st.cache.len(),
                rows,
                pairs,
                miss,
                (changes, light_changes, followed),
                counts,
            ))
        } else {
            None
        };
        (items, report)
    });
    let _ = frame_items;
    if let Some((frames, cached, rows, pairs, miss, (changes, light_changes, followed), counts)) =
        report
    {
        use std::fmt::Write;
        let [batches, sent, forgotten, missing] = counts;
        let per = |n: u64| n as f64 / 300.0;
        let mut t = format!(
            "[escena] cuadro {frames}: {:.1} dibujos por plantilla en {:.1} tandas por cuadro; plantillas {cached}; olvidadas {forgotten}, faltantes {missing}; capturas por: nuevo {} hdr {} luz {} propiedad {} malla {}",
            per(sent), per(batches), miss[0], miss[2], miss[3], miss[4], miss[5]
        );
        let _ = write!(
            t,
            "\n  luces seguidas: {:.1} por cuadro; objetos movidos: {:.1}; alfa seguido: {:.1}; con piel: {:.1}",
            per(followed.0),
            per(followed.1),
            per(followed.2),
            per(followed.3)
        );
        for (field, count) in PROPERTY_FIELDS.iter().zip(changes).filter(|(_, n)| *n > 0) {
            let _ = write!(t, "\n  propiedad {field}: {:.1} por cuadro", per(count));
        }
        for (what, count) in LIGHT_CHANGES
            .iter()
            .zip(light_changes)
            .filter(|(_, n)| *n > 0)
        {
            let _ = write!(t, "\n  luz, {what}: {:.1} por cuadro", per(count));
        }
        for (vt, draws, hits, misses, bailouts, ns) in rows {
            let _ = write!(
                t,
                "\n  vt={vt:08x} por cuadro: {:.1} dibujos, {:.1} plantilla, {:.1} capturas, {:.1} de siempre, {:.3} ms",
                per(draws), per(hits), per(misses), per(bailouts), ns as f64 / 300.0e6
            );
        }
        for ((vt, pt, why), cnt) in pairs {
            let _ = write!(
                t,
                "\n  de siempre vt={vt:08x} pasada={pt:#05x} por {why}: {:.1}",
                per(cnt)
            );
        }
        if survey_on() {
            survey_report(&mut t);
        }
        native_renderer::log_line(&t);
    }
}

/// Updates the tracked clip-plane flag and flushes any pending batch ahead of a clip-state change.
pub fn note_clip_planes(e: &mut Engine, on: u8) {
    if !is_active() {
        return;
    }
    flush(e);
    STATE.with(|s| s.borrow_mut().clip_state = on);
}

/// Updates the tracked decal-pass flag and flushes any pending batch ahead of decal state changes.
pub fn note_decal_state(e: &mut Engine, on: u8) {
    if !is_active() {
        return;
    }
    flush(e);
    STATE.with(|s| s.borrow_mut().decal_state = on);
}

/// Refreshes frame constants after a mid-pass camera hand-off (e.g., water reflection copy).
pub fn refresh_frame(e: &mut Engine) {
    if !is_active() {
        return;
    }
    flush(e);
    let frame = snapshot_frame(e);
    let globals = snapshot_globals(e);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.batch.frame = frame;
        st.globals = globals;
        st.cached_sun = None;
    });
}

/// Suspends native extraction across a secondary scene (`scene_draw`: water reflections,
/// first person, 3D menus, extra cameras) so another camera's draws never mix into the world batch.
pub fn suspended<R>(e: &mut Engine, f: impl FnOnce(&mut Engine) -> R) -> R {
    if !is_active() {
        return f(e);
    }
    flush(e);
    set_active(false);
    let out = f(e);
    let frame = snapshot_frame(e);
    let globals = snapshot_globals(e);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.active = true;
        st.batch.frame = frame;
        st.globals = globals;
        st.cached_sun = None;
    });
    out
}

/// Flushes any accumulated SoA draws into `d3d9-stream` as one `Entry::Scene`.
pub fn flush(e: &mut Engine) {
    if !native_renderer::wanted() {
        return;
    }
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.batch.is_empty() {
            return;
        }
        let n = st.batch.len() as u64;
        st.batches += 1;
        st.sent += n;
        let ExtractState {
            batch,
            encode_buf,
            frame_items,
            ..
        } = &mut *st;
        SceneOp::encode_batch_into(batch, encode_buf);
        let ok = native_renderer::submit_scene(e, encode_buf);
        if ok {
            *frame_items += n;
        } else {
            native_renderer::log_line("[escena] una tanda sin seccion nativa: no se dibujo");
        }
        batch.clear();
    });
}

/// Switch (b226), `NVSW_ESCENA_COMPROBAR=N`: one of every N template draws goes the plain way instead
/// and is compared with its template on the render thread (0: none).
#[inline]
fn check_every() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("NVSW_ESCENA_COMPROBAR")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    })
}

fn set_active(on: bool) {
    STATE.with(|s| s.borrow_mut().active = on);
}

/// Attempts to handle one plain geometry pass draw via the native 64-bit SoA pipeline (Switch, b245: or a
/// skinned one, [`SkinDraw`]).
///
/// Returns `true` when the draw was extracted (warm hit) or captured and drawn (cold miss).
/// Returns `false` when the draw must run through the untouched reference path (after flushing
/// any preceding extracted batch to preserve strict stream order).
#[allow(clippy::too_many_arguments)]
pub fn try_extract_or_capture<F>(
    e: &mut Engine,
    pass: Ptr<RenderPass>,
    pass_type: u32,
    geometry: Ptr<NiGeometry>,
    shader: u32,
    (first, second, third): (bool, bool, bool),
    run_reference: F,
) -> bool
where
    F: FnOnce(&mut Engine),
{
    if !native_renderer::wanted() {
        return false;
    }
    if STATE.with(|s| s.borrow().last_destroy_gen) != native_renderer::destroy_gen() {
        forget_destroyed(e);
    }
    let t0 = stats_on().then(Instant::now);
    let geom_addr = geometry.addr();
    let vtable = e.global::<u32>(shader);

    enum Probe {
        Inactive,
        /// The plain path, and why (for the statistics).
        Ineligible(&'static str),
        Unpacked,
        Pushed,
        Check(Box<ExtractedScene>),
        Skinned(Box<SkinHit>),
        NeedEndPass {
            template_id: u32,
            sort_bucket_key: u64,
            draw_flags: u8,
            rot: [f32; 9],
            pos_scale: [f32; 4],
            bound: [f32; 4],
            colours: LightColours,
            moved: MovedRows,
        },
        Cold {
            key: DrawKey,
            data_addr: u32,
            buffer: u32,
            shader_prop: u32,
            prop_flags: u32,
            prop_flags2: u32,
            alpha_bits: u32,
            fade_bits: u32,
            prop_word_30: u32,
            prop_dist_34: u32,
            tex_sig: u64,
            extra_sig: u64,
            alpha_prop_flags: u16,
            alpha_test_ref: u8,
            light_sig: u64,
            lights_alone: u64,
            place_sig: u64,
            colour_sig: u64,
            hdr_bits: u32,
            cur_sun_diff: [f32; 3],
            cur_sun_amb: [f32; 3],
            has_dir_sun: bool,
            is_fc_fd: bool,
            sort_flag: u32,
            decal_state: u8,
            points: PointLights,
            place: ([f32; 9], [f32; 4]),
            fade: f32,
        },
    }

    let skin = e.get(geometry, NiGeometry::m_spSkinInstance);
    let skinned = if skin.is_null() {
        None
    } else {
        Some(skin_draw(e, geometry, skin, shader))
    };

    let probe = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if !st.active {
            return Probe::Inactive;
        }
        let skinned = match &skinned {
            Some(Err(why)) => return Probe::Ineligible(*why),
            Some(Ok(draw)) => Some(draw),
            None => None,
        };
        // (0x230 takes the object's own place, 0x10 to 0x13 and 0x231 to 0x233 make their light rows in another way.)
        if skinned.is_some() && matches!(pass_type, 0x10..=0x13 | 0x230..=0x233) {
            return Probe::Ineligible("piel: pasada");
        }
        if matches!(
            pass_type,
            0x102 | 0xca | 0xd1 | 4 | 5 | 0x250 | 0x251 | 0x2f6
        ) {
            return Probe::Ineligible("tipo de pasada");
        }
        if pass_type == 0x230 && !st.globals.pass_230_steady {
            return Probe::Ineligible("pasada 230");
        }

        let unlit_shader = vtable == UNLIT_SHADER;
        if unlit_shader && !(follows_signs() && (0x42..=0x51).contains(&pass_type)) {
            return Probe::Ineligible("sin luz: pasada");
        }
        let lighting30 = vtable == LIGHTING30;
        if lighting30 && !(follows_lighting30() && matches!(pass_type, 0x181 | 0x190)) {
            return Probe::Ineligible("luz 3.0: pasada");
        }

        // Single page-table lookup for the whole NiGeometry object (vtable, controllers, bound,
        // world transform, property state, model data, skin instance).
        let geom_span = e.mem.span(geom_addr);
        let (geom_vtable, controllers, bound_ptr, alpha_prop, shader_prop, data_addr) =
            if let Some(gsp) = geom_span {
                (
                    gsp.u32(0),
                    gsp.u32(OFFSET_CONTROLLERS),
                    gsp.u32(0x20),
                    gsp.u32(NiGeometry::m_PropertyState.off),
                    gsp.u32(NiGeometry::m_PropertyState.off + 0xc),
                    gsp.u32(NiGeometry::m_spModelData.off),
                )
            } else {
                let prop_base = geom_addr.wrapping_add(NiGeometry::m_PropertyState.off);
                (
                    e.global::<u32>(geom_addr),
                    e.mem.u32(geom_addr.wrapping_add(OFFSET_CONTROLLERS)),
                    e.global::<u32>(geom_addr.wrapping_add(0x20)),
                    e.global::<u32>(prop_base),
                    e.global::<u32>(prop_base.wrapping_add(0xc)),
                    e.get(geometry, NiGeometry::m_spModelData).addr(),
                )
            };
        if controllers != 0 {
            return Probe::Ineligible("controlador");
        }
        let vt_ok = match st.eligible_vtables.get(&(vtable, geom_vtable)).copied() {
            Some(ok) => ok,
            None => {
                let ok = check_vtable_pair(e, geometry, shader);
                st.eligible_vtables.insert((vtable, geom_vtable), ok);
                ok
            }
        };
        if !vt_ok {
            return Probe::Ineligible("shader");
        }
        if data_addr == 0 {
            return Probe::Unpacked;
        }
        // Top 4 bits of m_usDirtyFlags hold NiGeometryData consistency flags (e.g. STATIC 0x4000);
        // only the low 12 bits indicate dirty vertex/index streams needing re-pack (`stream.rs:300`).
        let (dirty_flags, buffer) = if let Some(dsp) = e.mem.span(data_addr) {
            let b = dsp.u32(0x0c).to_le_bytes();
            let raw_dirty = u16::from_le_bytes([b[2], b[3]]) & 0x0fff;
            (raw_dirty, dsp.u32(NiGeometryData::m_pkBuffData.off))
        } else {
            let data = Ptr::<NiGeometryData>::new(data_addr);
            (
                e.get(data, NiGeometryData::m_usDirtyFlags) & 0x0fff,
                e.get(data, NiGeometryData::m_pkBuffData),
            )
        };
        // (A skin's buffers are its partitions'; the geometry has none.)
        let (buffer, plain_buffer) = match skinned {
            Some(draw) => (draw.sig, 0),
            None => (buffer, buffer),
        };
        let strip_count = if plain_buffer != 0 {
            if let Some(bsp) = e.mem.span(buffer) {
                if bsp.u32(0x34) != 0 {
                    bsp.u32(0x48)
                } else {
                    1
                }
            } else if e.mem.u32(buffer.wrapping_add(0x34)) != 0 {
                e.mem.u32(buffer.wrapping_add(0x48))
            } else {
                1
            }
        } else {
            1
        };
        if dirty_flags != 0 || buffer == 0 || strip_count != 1 {
            return Probe::Unpacked;
        }

        let (sort_flag, light_count, light_list) = if let Some(psp) = e.mem.span(pass.addr()) {
            let w4 = psp.u32(4).to_le_bytes();
            let w8 = psp.u32(8).to_le_bytes();
            (u32::from(w4[3]), u32::from(w8[1]), psp.u32(0x0c))
        } else {
            (
                u32::from(e.get(pass, RenderPass::ucSortFlag)),
                u32::from(e.mem.u8(pass.addr().wrapping_add(9))),
                e.mem.u32(pass.addr().wrapping_add(0x0c)),
            )
        };
        let decal_state = st.decal_state;
        let order_flags = u32::from(first)
            | (u32::from(second) << 1)
            | (u32::from(third) << 2)
            | (sort_flag << 3)
            | (u32::from(st.clip_state) << 11)
            | (u32::from(decal_state) << 12);
        let key = DrawKey {
            geometry: geom_addr,
            pass_type,
            shader,
            order_flags,
        };

        let (alpha_prop_flags, alpha_test_ref) = if alpha_prop != 0 {
            if let Some(asp) = e.mem.span(alpha_prop) {
                let b = asp.u32(NiProperty::m_usFlags.off).to_le_bytes();
                (u16::from_le_bytes([b[0], b[1]]), b[2])
            } else {
                (
                    e.get(Ptr::<NiProperty>::new(alpha_prop), NiProperty::m_usFlags),
                    e.mem.u8(alpha_prop.wrapping_add(0x1a)),
                )
            }
        } else {
            (0, 0)
        };

        let (prop_flags, prop_flags2, alpha_bits, fade_bits, prop_word_30, prop_dist_34, tex_sig) =
            if shader_prop != 0 {
                let need_dist = (0x244..=0x24b).contains(&pass_type);
                if let Some(sp) = e.mem.span(shader_prop) {
                    (
                        sp.u32(0x20),
                        sp.u32(0x24),
                        sp.u32(0x28),
                        sp.u32(0x2c),
                        sp.u32(0x30),
                        if need_dist { sp.u32(0x34) } else { 0 },
                        // (The unlit property ends before those; its texture is in its own signature.)
                        if unlit_shader {
                            0
                        } else {
                            hash_property_textures_span(e, sp)
                        },
                    )
                } else {
                    (
                        e.global::<u32>(shader_prop.wrapping_add(0x20)),
                        e.global::<u32>(shader_prop.wrapping_add(0x24)),
                        e.global::<u32>(shader_prop.wrapping_add(0x28)),
                        e.global::<u32>(shader_prop.wrapping_add(0x2c)),
                        e.global::<u32>(shader_prop.wrapping_add(0x30)),
                        if need_dist {
                            e.global::<u32>(shader_prop.wrapping_add(0x34))
                        } else {
                            0
                        },
                        if unlit_shader {
                            0
                        } else {
                            hash_property_textures_slow(e, shader_prop)
                        },
                    )
                }
            } else {
                (0, 0, 0, 0, 0, 0, 0)
            };

        // Switch (b234): what a shine takes from its distance is the fade it gives, the same over most of the room.
        let prop_dist_34 = if (0x244..=0x24b).contains(&pass_type) && shader_prop != 0 {
            shine_fade(e, shader_prop, prop_flags, prop_flags2, prop_dist_34)
        } else {
            prop_dist_34
        };
        // Switch (b239): the fade goes in the directional lights' rows; the passes 0x154 to 0x177 fade the lights'
        // colours by it too.
        let known_fade = if follows_moves() && !unlit_shader && shader_prop != 0 {
            super::setups::fade_now(e, shader_prop, prop_flags, prop_flags2)
        } else {
            None
        };
        let fade = known_fade.unwrap_or(1.0);
        let fades_lights = (0x154..=0x177).contains(&pass_type);
        let points = match point_lights(pass_type, prop_flags, prop_flags2) {
            // (A property with a fade of its own: its lights can't be made here.)
            PointLights::Colours if fades_lights && known_fade.is_none() => PointLights::Whole,
            points => points,
        };

        let extra_sig = if pass_type == 0x230 {
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            h = mix(h, e.global::<u32>(PASS_230_TO_X));
            h = mix(h, e.global::<u32>(PASS_230_TO_Y));
            // (b248: the piece's own two values, `geometry::vertex_entry_21`.)
            for at in [0x94, 0x98] {
                h = mix(h, e.global::<u32>(shader_prop.wrapping_add(at)));
            }
            if let Some(gsp) = geom_span {
                h = mix(h, gsp.u32(0x8c));
                h = mix(h, gsp.u32(0x90));
            } else {
                h = mix(h, e.global::<u32>(geom_addr.wrapping_add(0x8c)));
                h = mix(h, e.global::<u32>(geom_addr.wrapping_add(0x90)));
            }
            h
        } else {
            0
        };

        let is_fc_fd = pass_type == 0x0fc || pass_type == 0x0fd;
        let globals = st.globals;
        let state = geom_addr.wrapping_add(NiGeometry::m_PropertyState.off);
        // (With the lights', not the property's: outside the sun and the fog drift, and there the plain way is cheaper.)
        let lighting30_sig = if lighting30 {
            let lights = (light_count, light_list);
            match lighting30_signature(e, state, shader_prop, lights, globals.lighting30) {
                Some(sig) if known_fade.is_some() => sig,
                _ => return Probe::Ineligible("luz 3.0: estado propio"),
            }
        } else {
            0
        };
        let mut lights_alone = 0;
        let (light_sig, colour_sig, place_sig, sun_info) = if unlit_shader {
            let Some(sig) = unlit_signature(e, state, shader_prop, globals.hdr_on) else {
                return Probe::Ineligible("sin luz: estado propio");
            };
            (sig ^ globals.unlit_fog, 0, 0, None)
        } else {
            let (light_sig, colour_sig, place_sig, sun_info) = hash_pass_lights(
                e,
                light_count,
                light_list,
                is_fc_fd,
                points,
                globals.hdr_on,
                globals.no_extra,
                globals.extra_light_scale,
                st.sun_light_ptr,
                st.cached_sun,
            );
            // Switch (b243): a light that moves is followed as an object that moves is, unless told not to.
            let (light_sig, place_sig) = if follows_light_places() {
                (light_sig, place_sig)
            } else {
                (light_sig ^ place_sig.rotate_left(1), 0)
            };
            lights_alone = light_sig;
            let light_sig =
                hash_darkness_and_material(e, light_sig, state, shader_prop, globals.hdr_on);
            (light_sig ^ lighting30_sig, colour_sig, place_sig, sun_info)
        };
        // Switch (b246): a faded point light's colour goes with the draw; a directional one's doesn't.
        let (light_sig, colour_sig) = if !fades_lights {
            (light_sig, colour_sig)
        } else if points == PointLights::Colours && only_point_lights(e, light_count, light_list) {
            (light_sig, mix(colour_sig, fade.to_bits()))
        } else {
            (mix(light_sig, fade.to_bits()), colour_sig)
        };
        let light_fade = if fades_lights { fade } else { 1.0 };
        let mut place = read_world_transform(e, geom_addr, geom_span);
        let own = place.1;
        if skinned.is_some() {
            place = skinned::at_origin(st.batch.frame.camera_origin);
        }
        let has_dir_sun = sun_info.is_some();
        let uses_hdr_light_scale =
            !is_fc_fd && !unlit_shader && (prop_flags & 0x400 != 0) && globals.hdr_on;
        let hdr_bits = if uses_hdr_light_scale {
            globals.hdr_light_scale_bits
        } else if is_fc_fd || has_dir_sun || unlit_shader {
            0
        } else {
            globals.hdr_extra_mix_bits
        };
        let (cur_sun_diff, cur_sun_amb) = if let Some(sun) = sun_info {
            if st.sun_light_ptr == 0 {
                st.sun_light_ptr = sun.light_ptr;
            }
            if st.cached_sun.is_none() && sun.light_ptr == st.sun_light_ptr {
                st.cached_sun = Some(sun);
            }
            if st.batch.frame.sun_valid & SUN_DIR_VALID == 0 {
                st.batch.frame.sun_dir = sun.dir;
                st.batch.frame.sun_valid |= SUN_DIR_VALID;
            }
            if st.batch.frame.sun_valid & SUN_COLOR_VALID == 0 {
                st.batch.frame.sun_diffuse_factor = sun.diffuse;
                st.batch.frame.sun_ambient_factor = sun.ambient;
                st.batch.frame.sun_valid |= SUN_COLOR_VALID;
            }
            (sun.diffuse, sun.ambient)
        } else {
            ([0.0; 3], [0.0; 3])
        };

        let frame = st.frame_count;
        if let Some(&(count, until)) = st.unstable.get(&key) {
            if count == u64::MAX && until > frame {
                return Probe::Ineligible(if skinned.is_some() {
                    "piel: inestable"
                } else {
                    "luz inestable"
                });
            }
        }
        let miss_reason = match st.cache.get(&key) {
            None => Some(0usize),
            Some(c) if c.hdr_bits != hdr_bits => Some(2),
            Some(c) if c.light_sig != light_sig => Some(3),
            Some(c) if c.colour_sig != colour_sig && c.colour_rows == 0 && !c.unlit => Some(3),
            Some(c)
                if has_dir_sun
                    && ((!c.has_dynamic_diffuse
                        && !within_pct(&cur_sun_diff, &c.base_sun_diffuse, 0.001))
                        || (c.has_dynamic_diffuse
                            && !can_scale_rgb(&cur_sun_diff, &c.base_sun_diffuse))
                        || (!c.has_dynamic_ambient
                            && !within_pct(&cur_sun_amb, &c.base_sun_ambient, 0.001))
                        || (c.has_dynamic_ambient
                            && !can_scale_rgb(&cur_sun_amb, &c.base_sun_ambient))) =>
            {
                Some(3)
            }
            Some(c)
                if c.shader_prop != shader_prop
                    || c.prop_flags != prop_flags
                    || c.prop_flags2 != prop_flags2
                    || alpha_breaks(
                        &c.alpha_row,
                        follows_alpha() && !unlit_shader && !lighting30,
                        (c.alpha_bits, c.fade_bits),
                        (alpha_bits, fade_bits),
                    )
                    || c.prop_word_30 != prop_word_30
                    || (c.prop_dist_34 != prop_dist_34
                        && !(follows_fades() && c.alpha_row.follows()))
                    || c.tex_sig != tex_sig
                    || c.extra_sig != extra_sig
                    || c.alpha_prop_flags != alpha_prop_flags
                    || c.alpha_test_ref != alpha_test_ref =>
            {
                Some(4)
            }
            Some(c) if c.model_data != data_addr || c.buffer_data != buffer => Some(5),
            Some(c)
                if (c.light_rows.lost
                    && (c.place != place || c.fade != fade || c.place_sig != place_sig))
                    || (c.place_sig != place_sig && !c.light_rows.any() && !c.unlit) =>
            {
                Some(3)
            }
            Some(c) => {
                let template_id = c.template_id;
                let c_skin = c.skin;
                let sort_bucket_key = c.sort_bucket_key;
                let draw_flags = c.draw_flags;
                let (rot, pos_scale) = place;
                let mut moved = if c.light_rows.any()
                    && (c.place != place || c.fade != fade || c.place_sig != place_sig)
                {
                    moved_light_rows(e, (light_count, light_list), &c.light_rows, &place, fade)
                } else {
                    None
                };
                if c.range_reg != NONE_REG {
                    let source = std::array::from_fn(|k| {
                        e.global::<f32>(DETAIL_SOURCE + 4 * u32::try_from(k).unwrap_or(0))
                    });
                    let margin = e.global::<f64>(DETAIL_MARGIN);
                    let row = detail_range(source, c.range_camera, margin);
                    moved
                        .get_or_insert_with(Vec::new)
                        .push((c.range_reg | VERTEX_REGISTER, row));
                }
                let bound = read_world_bound(e, bound_ptr);
                let colours = if c.colour_sig == colour_sig {
                    LightColours::default()
                } else {
                    point_light_colours(
                        e,
                        (light_count, light_list),
                        shader_prop,
                        globals.hdr_on,
                        (c.colour_reg, if lighting30 { 2 } else { 1 }),
                        c.colour_rows,
                        light_fade,
                    )
                };
                let (alpha_row, old) = (c.alpha_row, (c.alpha_bits, c.fade_bits));
                let old_dist = c.prop_dist_34;
                st.colours_followed += u64::from(c.colour_sig != colour_sig);
                st.moves_followed += u64::from(moved.is_some());
                st.alphas_followed +=
                    u64::from(old != (alpha_bits, fade_bits) || old_dist != prop_dist_34);
                if (old.0 != alpha_bits || old_dist != prop_dist_34) && alpha_row.sent {
                    let row = [alpha_word(pass_type, alpha_bits, prop_dist_34); 4];
                    moved
                        .get_or_insert_with(Vec::new)
                        .push((alpha_row.register | ONLY_ALPHA, row));
                }
                if let (Some(draw), Some(registers)) = (skinned, c_skin) {
                    st.skins_followed += 1;
                    let mut check = false;
                    if check_every() != 0 {
                        st.check_count += 1;
                        check = st.check_count % check_every() == 0;
                    }
                    let fits = (draw.parts.iter()).all(|p| {
                        registers.fit(u32::from(e.mem.u16(p.1.wrapping_add(PARTITION_BONES))))
                    });
                    if !fits {
                        return Probe::Ineligible("piel: huesos");
                    }
                    return Probe::Skinned(Box::new(SkinHit {
                        registers,
                        template_id,
                        sort_bucket_key,
                        draw_flags,
                        place,
                        own,
                        bound,
                        colours,
                        moved,
                        check,
                    }));
                }
                if check_every() != 0 {
                    st.check_count += 1;
                    if st.check_count % check_every() == 0 {
                        let mut one = ExtractedScene::with_capacity(1);
                        one.frame = st.batch.frame;
                        one.push_draw(
                            template_id,
                            sort_bucket_key,
                            u16::try_from(pass_type).unwrap_or(0),
                            draw_flags,
                            rot,
                            pos_scale,
                            bound,
                        );
                        colours.put(&mut one);
                        put_moved(moved, &mut one);
                        return Probe::Check(Box::new(one));
                    }
                }
                if e.global::<u32>(CURRENT_SHADER) == 0 {
                    st.batch.push_draw(
                        template_id,
                        sort_bucket_key,
                        u16::try_from(pass_type).unwrap_or(0),
                        draw_flags,
                        rot,
                        pos_scale,
                        bound,
                    );
                    colours.put(&mut st.batch);
                    put_moved(moved, &mut st.batch);
                    return Probe::Pushed;
                }
                return Probe::NeedEndPass {
                    template_id,
                    sort_bucket_key,
                    draw_flags,
                    rot,
                    pos_scale,
                    bound,
                    colours,
                    moved,
                };
            }
        };

        if let Some(reason) = miss_reason {
            if stats_on() {
                st.miss_reasons[reason] += 1;
                let changed = match st.cache.get(&key) {
                    Some(c) if reason == 4 => [
                        c.shader_prop != shader_prop,
                        c.prop_flags != prop_flags,
                        c.prop_flags2 != prop_flags2,
                        c.alpha_bits != alpha_bits,
                        c.fade_bits != fade_bits,
                        c.prop_word_30 != prop_word_30,
                        c.prop_dist_34 != prop_dist_34,
                        c.tex_sig != tex_sig,
                        c.extra_sig != extra_sig,
                        c.alpha_prop_flags != alpha_prop_flags,
                        c.alpha_test_ref != alpha_test_ref,
                    ],
                    _ => [false; PROPERTY_FIELDS.len()],
                };
                for (count, changed) in st.property_changes.iter_mut().zip(changed) {
                    *count += u64::from(changed);
                }
            }
        }
        if miss_reason == Some(3) {
            if stats_on() {
                if let Some(c) = st.cache.get(&key) {
                    let why = if c.lights_alone != lights_alone {
                        0
                    } else if c.light_sig != light_sig {
                        1
                    } else if c.colour_sig != colour_sig && c.colour_rows == 0 && !c.unlit {
                        2
                    } else if c.place_sig != place_sig {
                        3
                    } else if c.light_rows.lost && (c.place != place || c.fade != fade) {
                        4
                    } else {
                        5
                    };
                    st.light_changes[why] += 1;
                }
            }
            if st.unstable.len() > 8192 {
                st.unstable.clear();
            }
            let entry = st.unstable.entry(key).or_insert((0, frame));
            if entry.0 == u64::MAX || frame.saturating_sub(entry.1) > 60 {
                *entry = (0, frame);
            }
            entry.0 += 1;
            if entry.0 >= 3 {
                *entry = (u64::MAX, frame + 300);
                return Probe::Ineligible("luz inestable");
            }
        }
        Probe::Cold {
            key,
            data_addr,
            buffer,
            shader_prop,
            prop_flags,
            prop_flags2,
            alpha_bits,
            fade_bits,
            prop_word_30,
            prop_dist_34,
            tex_sig,
            extra_sig,
            alpha_prop_flags,
            alpha_test_ref,
            light_sig,
            lights_alone,
            place_sig,
            colour_sig,
            hdr_bits,
            cur_sun_diff,
            cur_sun_amb,
            has_dir_sun,
            is_fc_fd,
            sort_flag,
            decal_state,
            points,
            place,
            fade,
        }
    });

    match probe {
        Probe::Inactive => false,
        Probe::Ineligible(why) => {
            flush(e);
            if let Some(start) = t0 {
                surveyed(e, (geom_addr, pass_type), run_reference);
                STATE.with(|s| {
                    *s.borrow_mut()
                        .bail_by_pair
                        .entry((vtable, pass_type, why))
                        .or_insert(0) += 1;
                });
                record_stat(
                    vtable,
                    false,
                    false,
                    true,
                    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                );
                return true;
            }
            false
        }
        Probe::Unpacked => {
            flush(e);
            if let Some(start) = t0 {
                run_reference(e);
                STATE.with(|s| {
                    *s.borrow_mut()
                        .bail_by_pair
                        .entry((vtable, pass_type, "malla sin empaquetar"))
                        .or_insert(0) += 1;
                });
                record_stat(
                    vtable,
                    false,
                    false,
                    true,
                    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                );
                return true;
            }
            false
        }
        Probe::Pushed => {
            if let Some(start) = t0 {
                record_stat(
                    vtable,
                    true,
                    false,
                    false,
                    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                );
            }
            true
        }
        Probe::Check(one) => {
            flush(e);
            submit_op(e, &SceneOp::CheckNext(one));
            run_reference(e);
            submit_op(
                e,
                &SceneOp::CheckNext(Box::new(ExtractedScene::with_capacity(0))),
            );
            true
        }
        Probe::Skinned(hit) => {
            let Some(Ok(draw)) = &skinned else {
                return false;
            };
            // The skin's matrices, made once a frame whoever asks first.
            let renderer = e.global::<u32>(super::packet::RENDERER);
            typed_call!(
                crate::draw::FAMILY,
                0x00e6_fe30,
                super::skin::bone_matrices(
                    e,
                    Ptr::new(renderer),
                    Ptr::new(draw.skin),
                    Ptr::new(geom_addr.wrapping_add(NiGeometry::m_kWorld.off)),
                    0u8,
                    3u32,
                    1u8
                )
            );
            if hit.check {
                let mut one = ExtractedScene::with_capacity(1);
                one.frame = STATE.with(|s| s.borrow().batch.frame);
                hit.put(e, draw, 0, pass_type, &mut one);
                flush(e);
                submit_op(e, &SceneOp::CheckNext(Box::new(one)));
                run_reference(e);
                submit_op(
                    e,
                    &SceneOp::CheckNext(Box::new(ExtractedScene::with_capacity(0))),
                );
                return true;
            }
            if e.global::<u32>(CURRENT_SHADER) != 0 {
                typed_call!(
                    crate::shader::FAMILY,
                    0x00b9_88e0,
                    crate::shader::batch::end_pass(e)
                );
            }
            STATE.with(|s| {
                let batch = &mut s.borrow_mut().batch;
                for k in 0..draw.parts.len() {
                    hit.put(e, draw, k, pass_type, batch);
                }
            });
            if let Some(start) = t0 {
                record_stat(
                    vtable,
                    true,
                    false,
                    false,
                    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                );
            }
            true
        }
        Probe::NeedEndPass {
            template_id,
            sort_bucket_key,
            draw_flags,
            rot,
            pos_scale,
            bound,
            colours,
            moved,
        } => {
            // Ensure any open reference shader pass ends cleanly before queuing a native SoA span.
            typed_call!(
                crate::shader::FAMILY,
                0x00b9_88e0,
                crate::shader::batch::end_pass(e)
            );
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.batch.push_draw(
                    template_id,
                    sort_bucket_key,
                    u16::try_from(pass_type).unwrap_or(0),
                    draw_flags,
                    rot,
                    pos_scale,
                    bound,
                );
                colours.put(&mut st.batch);
                put_moved(moved, &mut st.batch);
            });
            if let Some(start) = t0 {
                record_stat(
                    vtable,
                    true,
                    false,
                    false,
                    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                );
            }
            true
        }
        Probe::Cold {
            key,
            data_addr,
            buffer,
            shader_prop,
            prop_flags,
            prop_flags2,
            alpha_bits,
            fade_bits,
            prop_word_30,
            prop_dist_34,
            tex_sig,
            extra_sig,
            alpha_prop_flags,
            alpha_test_ref,
            light_sig,
            lights_alone,
            place_sig,
            colour_sig,
            hdr_bits,
            cur_sun_diff,
            cur_sun_amb,
            has_dir_sun,
            is_fc_fd,
            sort_flag,
            decal_state,
            points,
            place,
            fade,
        } => {
            // Cold draw: flush pending SoA batch to keep strict draw order, arm CaptureNext,
            // run reference path once, then attach discovered DynamicBindings.
            flush(e);
            let is_skinned = skinned.is_some();
            let parts = match &skinned {
                Some(Ok(draw)) => u32::try_from(draw.parts.len()).unwrap_or(0),
                _ => 1,
            };
            let template_id = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let id = st.next_template_id;
                st.next_template_id = st.next_template_id.checked_add(parts).unwrap_or(1);
                id
            });
            let mut initial_dyn = DynamicBindings {
                wvp_vs_reg: 0,
                ..Default::default()
            };
            if (0x244..=0x24b).contains(&pass_type) {
                initial_dyn.flags |= 1;
            }
            if is_fc_fd {
                initial_dyn.light0_dir_vs_reg = 0x19;
                initial_dyn.fog_vs_reg = 0xe;
                initial_dyn.fog_col_vs_reg = 0xf;
                initial_dyn.light0_col_ps_reg = 0x3;
            }
            if vtable == UNLIT_SHADER {
                initial_dyn.world_vs_reg = UNLIT_WORLD_REG;
                initial_dyn.view_dir_vs_reg = UNLIT_VIEW_DIR_REG;
                // (`setup_fog` switches its entry on for these alone.)
                if (0x4a..=0x51).contains(&pass_type) {
                    initial_dyn.world_view_vs_reg = UNLIT_WORLD_VIEW_REG;
                }
            }
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.captured_dyn = initial_dyn;
                st.captured_colours = (0, false);
                st.captured_lit = false;
                st.captured_rows = LightRows::default();
                st.captured_alpha = AlphaRow::default();
                st.captured_skin = SkinCapture {
                    first: template_id,
                    parts: if is_skinned { parts } else { 0 },
                    sun: (cur_sun_diff, cur_sun_amb),
                    ..SkinCapture::default()
                };
                st.captured_range = NONE_REG;
                st.captured_l30 = L30Capture {
                    on: vtable == LIGHTING30,
                    ..L30Capture::default()
                };
            });
            // (A skin's are armed one by one: [`capture_partition`].)
            if !is_skinned {
                submit_op(
                    e,
                    &SceneOp::CaptureNext {
                        template_id,
                        dynamic: initial_dyn,
                        base_sun_diffuse: cur_sun_diff,
                        base_sun_ambient: cur_sun_amb,
                    },
                );
            }

            struct CaptureGuard;
            impl Drop for CaptureGuard {
                fn drop(&mut self) {
                    CAPTURING.store(false, Ordering::Relaxed);
                }
            }
            if e.global::<u32>(CURRENT_SHADER) != 0 {
                typed_call!(
                    crate::shader::FAMILY,
                    0x00b9_88e0,
                    crate::shader::batch::end_pass(e)
                );
            }
            let gen_before = native_renderer::destroy_gen();
            let draws_before = native_renderer::draws(e);
            CAPTURING.store(true, Ordering::Relaxed);
            let _capture_guard = CaptureGuard;
            run_reference(e);
            drop(_capture_guard);
            let emitted_draws = native_renderer::draws(e).wrapping_sub(draws_before);

            let seen = STATE.with(|s| std::mem::take(&mut s.borrow_mut().captured_skin));
            let (discovered, (rows, elsewhere), lit, light_rows) = STATE.with(|s| {
                let st = s.borrow();
                let mut d = st.captured_dyn;
                if is_skinned {
                    // The world's rows are the last plain draw's, and no skinned shader reads them.
                    d.world_vs_reg = NONE_REG;
                }
                if d.wvp_vs_reg == NONE_REG {
                    d.wvp_vs_reg = 0;
                }
                let mut light_rows = st.captured_rows;
                // These make their light rows in another way (`geometry::lights_now`).
                light_rows.lost |=
                    light_rows.any() && matches!(pass_type, 0x10..=0x13 | 0x231..=0x233);
                (d, st.captured_colours, st.captured_lit, light_rows)
            });
            let templates = template_id..template_id.saturating_add(parts);
            for template_id in templates.clone() {
                submit_op(
                    e,
                    &SceneOp::UpdateDynamic {
                        template_id,
                        dynamic: discovered,
                    },
                );
            }
            let skin_registers = (seen.bones.and_then(|r| u16::try_from(r).ok()))
                .filter(|_| seen.camera && !seen.lost && seen.armed == parts)
                .map(|bones| SkinRegisters {
                    bones,
                    eye: [discovered.eye_vs_reg, discovered.eye_ps_reg],
                    direction: [discovered.eye_dir_vs_reg, discovered.eye_dir_ps_reg],
                });
            let lighting30 = STATE.with(|s| std::mem::take(&mut s.borrow_mut().captured_l30));
            let pass_lights = u32::from(e.mem.u8(pass.addr().wrapping_add(9)));
            let unfollowed = (is_skinned && skin_registers.is_none())
                || (lighting30.on && !lighting30.follows(pass_lights));
            let (colour_reg, rows) =
                (lighting30.colours).unwrap_or((discovered.light0_col_ps_reg, rows));
            if unfollowed {
                // Not tried again for a while: a capture costs more than the draw.
                STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    let until = st.frame_count + 300;
                    st.unstable.insert(key, (u64::MAX, until));
                });
            }
            // One draw and nothing let go meanwhile, else the template may not be this draw's.
            if unfollowed
                || emitted_draws != u64::from(parts)
                || native_renderer::destroy_gen() != gen_before
            {
                submit_op(e, &SceneOp::RetireTemplates(templates.collect()));
                if let Some(start) = t0 {
                    record_stat(
                        vtable,
                        false,
                        false,
                        true,
                        u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                    );
                }
                return true;
            }

            let is_alpha = second || sort_flag != 0 || decal_state != 0;
            let mut draw_flags = DRAW_HAS_TRANSFORM;
            if is_alpha {
                draw_flags |= DRAW_ALPHA;
            } else {
                draw_flags |= DRAW_STATIC_OPAQUE;
            }
            if (0x244..=0x24b).contains(&pass_type) {
                draw_flags |= DRAW_PASS_244;
            }
            if is_fc_fd {
                draw_flags |= DRAW_PASS_FC;
            }
            if has_dir_sun {
                draw_flags |= DRAW_DIR_LIGHT0;
            }
            let sort_bucket_key = build_sort_key(is_alpha, pass_type, shader, buffer);
            // The row as the draw left it: something else may have written it since.
            let left = super::capture::own_at::<u32>(e, ADDR_AMBIENT_ROW + 0xc);
            let mut alpha_row = STATE.with(|s| s.borrow().captured_alpha);
            alpha_row.lost |= is_fc_fd
                || (alpha_row.sent
                    && left != alpha_word(pass_type, alpha_bits, prop_dist_34).to_bits());
            let entry = CachedDraw {
                template_id,
                parts,
                skin: skin_registers,
                alpha_row,
                range_reg: STATE.with(|s| s.borrow().captured_range),
                range_camera: [CAMERA_ORIGIN, CAMERA_ORIGIN + 4]
                    .map(|at| super::capture::own_at::<f32>(e, at)),
                model_data: data_addr,
                buffer_data: buffer,
                shader_prop,
                prop_flags,
                prop_flags2,
                alpha_bits,
                fade_bits,
                prop_word_30,
                prop_dist_34,
                tex_sig,
                extra_sig,
                alpha_prop_flags,
                alpha_test_ref,
                hdr_bits,
                light_sig,
                lights_alone,
                place_sig,
                colour_sig,
                colour_reg,
                // (With the lights' places in the same signature, the rows alone don't say what changed.)
                colour_rows: if elsewhere || points == PointLights::Apart {
                    0
                } else {
                    rows
                },
                unlit: points == PointLights::Apart && !lit,
                light_rows,
                place,
                fade,
                base_sun_diffuse: cur_sun_diff,
                base_sun_ambient: cur_sun_amb,
                has_dynamic_ambient: discovered.ambient_ps_reg != NONE_REG,
                has_dynamic_diffuse: discovered.light0_col_ps_reg != NONE_REG,
                sort_bucket_key,
                draw_flags,
            };
            let mut objects = seen.objects;
            native_renderer::bound(e, &mut objects);
            objects.sort_unstable();
            objects.dedup();
            let superseded = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let ExtractState {
                    cache, by_object, ..
                } = &mut *st;
                for object in objects {
                    let list = by_object.entry(object).or_default();
                    // A shader's list only grows with captures: the stale ones out as it doubles.
                    if list.len() >= 64 && list.len().is_power_of_two() {
                        list.retain(|(k, id)| cache.get(k).is_some_and(|c| c.template_id == *id));
                    }
                    list.push((key, template_id));
                }
                cache.insert(key, entry)
            });
            if let Some(old) = superseded {
                submit_op(e, &SceneOp::RetireTemplates(old.templates().collect()));
            }
            if let Some(start) = t0 {
                record_stat(
                    vtable,
                    false,
                    true,
                    false,
                    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX),
                );
            }
            true
        }
    }
}

fn submit_op(e: &mut Engine, op: &SceneOp) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        op.encode_into(&mut st.encode_buf);
        let _ = native_renderer::submit_scene(e, &st.encode_buf);
    });
}

fn record_stat(vtable: u32, hit: bool, miss: bool, bailout: bool, ns: u64) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let e = st.stats_by_vtable.entry(vtable).or_default();
        e.draws += 1;
        if hit {
            e.hits += 1;
        }
        if miss {
            e.misses += 1;
        }
        if bailout {
            e.bailouts += 1;
        }
        e.ns += ns;
    });
}

/// `NiObjectNET::m_spControllers` (+0x0c, Xbox PDB) and `NiGeometry::m_spSkinInstance` (+0xbc).
const OFFSET_CONTROLLERS: u32 = 0x0c;

/// Switch (b245): the shader's partition set-up (`batch`'s slot, `skin::bone_setup`), and a skin partition's bone
/// count (16 bits), buffer data and size.
const SLOT_PARTITION: u32 = 0x64;
const SKINNED_PARTITION: u32 = 0x00b7_a2c0;
const PARTITION_BONES: u32 = 0x20;
const PARTITION_BUFFER: u32 = 0x28;
const PARTITION_SIZE: u32 = 0x2c;
/// `BSShaderTextureSet`-backed property texture array count (+0xa8), six array pointers (+0xac..+0xc4),
/// and effect texture block (+0xdc -> +0x6c), capped as in `keep.rs`.
const PROP_TEX_COUNT_OFF: u32 = 0xa8;
const PROP_TEX_ARRAYS_OFF: u32 = 0xac;
const PROP_TEX_ARRAY_SLOTS: u32 = 6;
const PROP_TEX_EFFECT_OFF: u32 = 0xdc;
const PROP_TEX_EFFECT_SRC_OFF: u32 = 0x6c;
const MAX_HASHED_TEXTURES: u32 = 16;

/// Checks whether `(geometry, shader)` vtables use the verified `ShadowLightShader` standard
/// setup with no wrapped `BeginPass` hook.
#[inline]
fn check_vtable_pair(e: &Engine, geometry: Ptr<NiGeometry>, shader: u32) -> bool {
    if !matches!(
        crate::slot_target(e, geometry.addr(), SLOT_RENDER_IMMEDIATE),
        TRI_SHAPE_RENDER_IMMEDIATE | TRI_STRIPS_RENDER_IMMEDIATE
    ) {
        return false;
    }
    if e.global::<u32>(shader) == UNLIT_SHADER {
        return e.wraps_at(UNLIT_BEGIN_PASS).is_empty()
            && UNLIT_SLOTS
                .iter()
                .all(|&(slot, target)| crate::slot_target(e, shader, slot) == target);
    }
    if e.global::<u32>(shader) == LIGHTING30 {
        return e.wraps_at(LIGHTING30_BEGIN_PASS).is_empty()
            && LIGHTING30_SLOTS
                .iter()
                .all(|&(slot, target)| crate::slot_target(e, shader, slot) == target);
    }
    crate::slot_target(e, shader, SLOT_BEGIN_PASS) == SHADOW_LIGHT_BEGIN_PASS
        && e.wraps_at(SHADOW_LIGHT_BEGIN_PASS).is_empty()
        && crate::slot_target(e, shader, SLOT_GEOMETRY_A) == SHADOW_LIGHT_GEOM_A
        && crate::slot_target(e, shader, SLOT_GEOMETRY_B) == SHADOW_LIGHT_GEOM_B
        && crate::slot_target(e, shader, SLOT_GEOMETRY_DONE) == SHADOW_LIGHT_GEOM_DONE
        && crate::slot_target(e, shader, SLOT_DRAW) == STANDARD_PREPARE_STREAMS
}

/// Fast-path texture hash reusing an already-validated `Mem::span(shader_prop)`.
#[inline]
fn hash_property_textures_span(e: &Engine, sp: engine_core::mem::Span<'_>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let count = (sp.u32(PROP_TEX_COUNT_OFF) & 0xffff).min(MAX_HASHED_TEXTURES);
    h = mix(h, count);
    for slot in 0..PROP_TEX_ARRAY_SLOTS {
        let arr = sp.u32(PROP_TEX_ARRAYS_OFF + 4 * slot);
        h = mix(h, arr);
        if arr != 0 && count > 0 {
            if let Some(asp) = e.mem.span(arr) {
                for i in 0..count {
                    h = mix(h, asp.u32(4 * i));
                }
            } else {
                let mut word_bytes = [0u8; 4];
                for i in 0..count {
                    if e.mem
                        .try_read(arr.wrapping_add(4 * i), &mut word_bytes)
                        .is_ok()
                    {
                        h = mix(h, u32::from_le_bytes(word_bytes));
                    }
                }
            }
        }
    }
    let effect = sp.u32(PROP_TEX_EFFECT_OFF);
    h = mix(h, effect);
    if effect != 0 {
        if let Some(esp) = e.mem.span(effect) {
            h = mix(h, esp.u32(PROP_TEX_EFFECT_SRC_OFF));
        } else {
            let mut word_bytes = [0u8; 4];
            if e.mem
                .try_read(
                    effect.wrapping_add(PROP_TEX_EFFECT_SRC_OFF),
                    &mut word_bytes,
                )
                .is_ok()
            {
                h = mix(h, u32::from_le_bytes(word_bytes));
            }
        }
    }
    h
}

/// Fallback texture hash when `shader_prop` does not lie in a fast-mapped `Mem::span`.
#[cold]
fn hash_property_textures_slow(e: &Engine, shader_prop: u32) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut count_bytes = [0u8; 2];
    let count = if e
        .mem
        .try_read(
            shader_prop.wrapping_add(PROP_TEX_COUNT_OFF),
            &mut count_bytes,
        )
        .is_ok()
    {
        u32::from(u16::from_le_bytes(count_bytes)).min(MAX_HASHED_TEXTURES)
    } else {
        0
    };
    h = mix(h, count);
    let mut word_bytes = [0u8; 4];
    for slot in 0..PROP_TEX_ARRAY_SLOTS {
        let arr = if e
            .mem
            .try_read(
                shader_prop.wrapping_add(PROP_TEX_ARRAYS_OFF + 4 * slot),
                &mut word_bytes,
            )
            .is_ok()
        {
            u32::from_le_bytes(word_bytes)
        } else {
            0
        };
        h = mix(h, arr);
        if arr != 0 {
            for i in 0..count {
                if e.mem
                    .try_read(arr.wrapping_add(4 * i), &mut word_bytes)
                    .is_ok()
                {
                    h = mix(h, u32::from_le_bytes(word_bytes));
                }
            }
        }
    }
    if e.mem
        .try_read(
            shader_prop.wrapping_add(PROP_TEX_EFFECT_OFF),
            &mut word_bytes,
        )
        .is_ok()
    {
        let effect = u32::from_le_bytes(word_bytes);
        h = mix(h, effect);
        if effect != 0
            && e.mem
                .try_read(
                    effect.wrapping_add(PROP_TEX_EFFECT_SRC_OFF),
                    &mut word_bytes,
                )
                .is_ok()
        {
            h = mix(h, u32::from_le_bytes(word_bytes));
        }
    }
    h
}

fn snapshot_frame(e: &mut Engine) -> FrameSceneData {
    let mut frame = FrameSceneData::default();
    let renderer = e.global::<u32>(RENDERER_SINGLETON);
    if renderer != 0 {
        let view_base = renderer.wrapping_add(NiDX9Renderer::m_kView.off);
        for (i, dst) in (0u32..).zip(frame.view_proj.iter_mut()) {
            *dst = e.global::<f32>(view_base.wrapping_add(i * 4));
        }
        let view = renderer.wrapping_add(NiDX9Renderer::m_kViewMatrix.off);
        for (i, dst) in (0u32..).zip(frame.view.iter_mut()) {
            *dst = e.global::<f32>(view.wrapping_add(i * 4));
        }
        let direction = renderer.wrapping_add(INVERSE_VIEW + 0x20);
        for (i, dst) in (0u32..).zip(frame.view_dir.iter_mut()) {
            *dst = e.global::<f32>(direction.wrapping_add(i * 4));
        }
    }
    for (i, dst) in (0u32..).zip(frame.camera_origin.iter_mut()) {
        *dst = e.global::<f32>(CAMERA_ORIGIN.wrapping_add(i * 4));
    }
    for (i, dst) in (0u32..).zip(frame.camera_eye.iter_mut()) {
        *dst = e.global::<f32>(EYE_POSITION.wrapping_add(i * 4));
    }
    let fog_index = u32::from(super::packet::fog_index(e));
    let fog: u32 = typed_call!(
        super::FAMILY,
        0x00b5_5520,
        super::passes::fog_property(e, fog_index)
    );
    if fog != 0 {
        let near = f32::from_bits(super::packet::fog_field(e, fog, 0x2c));
        let far = f32::from_bits(super::packet::fog_field(e, fog, 0x30));
        let power = f32::from_bits(super::packet::fog_field(e, fog, 0x60));
        if far == 0.0 && near == 0.0 {
            frame.fog_params = [e.global::<f32>(FOG_FAR_DEFAULT), 0.0, 0.0, 0.0];
            for (i, dst) in (0u32..).zip(frame.fog_color.iter_mut()) {
                *dst = f32::from_bits(super::packet::fog_colour_word(e, i));
            }
        } else {
            frame.fog_params = [far, far - near, power, 0.0];
            frame.fog_color = [
                f32::from_bits(super::packet::fog_field(e, fog, 0x20)),
                f32::from_bits(super::packet::fog_field(e, fog, 0x24)),
                f32::from_bits(super::packet::fog_field(e, fog, 0x28)),
                0.0,
            ];
        }
    } else {
        for (i, dst) in (0u32..).zip(frame.fog_params.iter_mut()) {
            *dst = e.global::<f32>(FOG_PARAMETERS.wrapping_add(i * 4));
        }
        for (i, dst) in (0u32..).zip(frame.fog_color.iter_mut()) {
            *dst = e.global::<f32>(FOG_COLOUR.wrapping_add(i * 4));
        }
    }
    for (i, dst) in (0u32..).zip(frame.game_times.iter_mut()) {
        *dst = e.global::<f32>(GAME_TIMES.wrapping_add(i * 4));
    }
    frame.hdr_scale = e.global::<f32>(HDR_LIGHT_SCALE);
    frame.sun_valid = 0;
    frame.frustum_valid = 0;
    frame
}

#[inline]
fn read_world_transform(
    e: &Engine,
    geometry: u32,
    geom_span: Option<engine_core::mem::Span<'_>>,
) -> ([f32; 9], [f32; 4]) {
    if let Some(sp) = geom_span {
        let rot = [
            f32::from_bits(sp.u32(0x68)),
            f32::from_bits(sp.u32(0x6c)),
            f32::from_bits(sp.u32(0x70)),
            f32::from_bits(sp.u32(0x74)),
            f32::from_bits(sp.u32(0x78)),
            f32::from_bits(sp.u32(0x7c)),
            f32::from_bits(sp.u32(0x80)),
            f32::from_bits(sp.u32(0x84)),
            f32::from_bits(sp.u32(0x88)),
        ];
        let pos_scale = [
            f32::from_bits(sp.u32(0x8c)),
            f32::from_bits(sp.u32(0x90)),
            f32::from_bits(sp.u32(0x94)),
            f32::from_bits(sp.u32(0x98)),
        ];
        return (rot, pos_scale);
    }
    let base = geometry.wrapping_add(0x68);
    let mut rot = [0.0f32; 9];
    for (i, dst) in (0u32..).zip(rot.iter_mut()) {
        *dst = e.global::<f32>(base.wrapping_add(i * 4));
    }
    let mut pos_scale = [0.0f32; 4];
    for (i, dst) in (0u32..).zip(pos_scale.iter_mut()) {
        *dst = e.global::<f32>(base.wrapping_add(0x24 + i * 4));
    }
    (rot, pos_scale)
}

#[inline]
fn read_world_bound(e: &Engine, bound_ptr: u32) -> [f32; 4] {
    let ptr = if bound_ptr == 0 {
        NULL_BOUND
    } else {
        bound_ptr
    };
    if let Some(sp) = e.mem.span(ptr) {
        return [
            f32::from_bits(sp.u32(0)),
            f32::from_bits(sp.u32(4)),
            f32::from_bits(sp.u32(8)),
            f32::from_bits(sp.u32(12)),
        ];
    }
    let mut out = [0.0f32; 4];
    for (i, dst) in (0u32..).zip(out.iter_mut()) {
        *dst = e.global::<f32>(ptr.wrapping_add(i * 4));
    }
    out
}

/// Returns true when every channel of `cur` stays within `tol` relative error of `base`.
#[inline]
fn within_pct(cur: &[f32; 3], base: &[f32; 3], tol: f32) -> bool {
    for k in 0..3 {
        let c = cur[k];
        let b = base[k];
        if b <= 1e-6 {
            if c > 1e-6 {
                return false;
            }
        } else if (c - b).abs() > b * tol {
            return false;
        }
    }
    true
}

/// Returns true when `scale_reg_rgb` can rescale `base` to `cur` accurately (non-zero base
/// channels within `[0.5x, 2.0x]` of captured value, avoiding division by near-zero).
#[inline]
fn can_scale_rgb(cur: &[f32; 3], base: &[f32; 3]) -> bool {
    for k in 0..3 {
        let c = cur[k];
        let b = base[k];
        if b <= 1e-6 {
            if c > 1e-6 {
                return false;
            }
        } else if c < b * 0.5 || c > b * 2.0 {
            return false;
        }
    }
    true
}

/// `NiLight` / `NiDirectionalLight` / `NiPointLight` field offsets read for light hashing and sun extraction.
const LIGHT_POS_X_OFF: u32 = 0x8c;
const LIGHT_POS_Y_OFF: u32 = 0x90;
const LIGHT_POS_Z_OFF: u32 = 0x94;
const LIGHT_DIMMER_OFF: u32 = 0xc4;
const LIGHT_AMBIENT_R_OFF: u32 = 0xc8;
const LIGHT_AMBIENT_G_OFF: u32 = 0xcc;
const LIGHT_AMBIENT_B_OFF: u32 = 0xd0;
const LIGHT_DIFFUSE_R_OFF: u32 = 0xd4;
const LIGHT_DIFFUSE_G_OFF: u32 = 0xd8;
const LIGHT_DIFFUSE_B_OFF: u32 = 0xdc;
const LIGHT_RADIUS_OFF: u32 = 0xe0;
const LIGHT_DIR_X_OFF: u32 = 0xf0;
const LIGHT_DIR_Y_OFF: u32 = 0xf4;
const LIGHT_DIR_Z_OFF: u32 = 0xf8;

/// Reads directional sun light `(dir, diffuse_factor, ambient_factor)` scaled by `strength`
/// (capped to 1.0 without HDR) and `EXTRA_LIGHT_SCALE` on diffuse in `(base * strength) * extra`
/// order, matching `shader::lighting::light_setup`.
#[inline]
fn read_sun_info(
    e: &Engine,
    light: u32,
    hdr_on: bool,
    no_extra: bool,
    extra_light_scale: f32,
) -> SunInfo {
    let mut strength = e.global::<f32>(light.wrapping_add(LIGHT_DIMMER_OFF));
    if !hdr_on && strength > 1.0 {
        strength = 1.0;
    }
    let amb = [
        e.global::<f32>(light.wrapping_add(LIGHT_AMBIENT_R_OFF)) * strength,
        e.global::<f32>(light.wrapping_add(LIGHT_AMBIENT_G_OFF)) * strength,
        strength * e.global::<f32>(light.wrapping_add(LIGHT_AMBIENT_B_OFF)),
    ];
    let mut diff = [
        e.global::<f32>(light.wrapping_add(LIGHT_DIFFUSE_R_OFF)) * strength,
        e.global::<f32>(light.wrapping_add(LIGHT_DIFFUSE_G_OFF)) * strength,
        strength * e.global::<f32>(light.wrapping_add(LIGHT_DIFFUSE_B_OFF)),
    ];
    if hdr_on && !no_extra {
        for c in &mut diff {
            *c *= extra_light_scale;
        }
    }
    let dir = [
        e.global::<f32>(light.wrapping_add(LIGHT_DIR_X_OFF)),
        e.global::<f32>(light.wrapping_add(LIGHT_DIR_Y_OFF)),
        e.global::<f32>(light.wrapping_add(LIGHT_DIR_Z_OFF)),
    ];
    SunInfo {
        light_ptr: light,
        dir,
        diffuse: diff,
        ambient: amb,
    }
}

const DIR_LIGHT_HASH_OFFS: [u32; 10] = [
    LIGHT_DIMMER_OFF,
    LIGHT_AMBIENT_R_OFF,
    LIGHT_AMBIENT_G_OFF,
    LIGHT_AMBIENT_B_OFF,
    LIGHT_DIFFUSE_R_OFF,
    LIGHT_DIFFUSE_G_OFF,
    LIGHT_DIFFUSE_B_OFF,
    LIGHT_DIR_X_OFF,
    LIGHT_DIR_Y_OFF,
    LIGHT_DIR_Z_OFF,
];

/// [`POINT_LIGHT_HASH_OFFS`] in two: where the light is and how far it reaches, and its colour (its
/// ambient colour is read for no point light).
const POINT_LIGHT_PLACE_OFFS: [u32; 4] = [
    LIGHT_POS_X_OFF,
    LIGHT_POS_Y_OFF,
    LIGHT_POS_Z_OFF,
    LIGHT_RADIUS_OFF,
];
const POINT_LIGHT_COLOUR_OFFS: [u32; 4] = [
    LIGHT_DIMMER_OFF,
    LIGHT_DIFFUSE_R_OFF,
    LIGHT_DIFFUSE_G_OFF,
    LIGHT_DIFFUSE_B_OFF,
];

const POINT_LIGHT_HASH_OFFS: [u32; 11] = [
    LIGHT_POS_X_OFF,
    LIGHT_POS_Y_OFF,
    LIGHT_POS_Z_OFF,
    LIGHT_DIMMER_OFF,
    LIGHT_AMBIENT_R_OFF,
    LIGHT_AMBIENT_G_OFF,
    LIGHT_AMBIENT_B_OFF,
    LIGHT_DIFFUSE_R_OFF,
    LIGHT_DIFFUSE_G_OFF,
    LIGHT_DIFFUSE_B_OFF,
    LIGHT_RADIUS_OFF,
];

#[inline]
fn hash_dir_light(e: &Engine, mut h: u64, light: u32) -> u64 {
    if let Some(lsp) = e.mem.span(light) {
        for off in DIR_LIGHT_HASH_OFFS {
            h = mix(h, lsp.u32(off));
        }
    } else {
        for off in DIR_LIGHT_HASH_OFFS {
            h = mix(h, e.mem.u32(light.wrapping_add(off)));
        }
    }
    h
}

#[inline]
fn hash_point_light(e: &Engine, mut h: u64, light: u32) -> u64 {
    if let Some(lsp) = e.mem.span(light) {
        for off in POINT_LIGHT_HASH_OFFS {
            h = mix(h, lsp.u32(off));
        }
    } else {
        for off in POINT_LIGHT_HASH_OFFS {
            h = mix(h, e.mem.u32(light.wrapping_add(off)));
        }
    }
    h
}

/// Switch (b232): what the colours of a pass's point lights are made of ([`point_light_colours`]).
#[derive(Clone, Copy, Default)]
struct LightColours {
    rows: [(u16, [f32; 4]); 8],
    len: usize,
}

impl LightColours {
    /// Gives them to the batch's last draw.
    fn put(&self, batch: &mut ExtractedScene) {
        let draw = u32::try_from(batch.len().saturating_sub(1)).unwrap_or(0);
        for &(register, value) in &self.rows[..self.len] {
            batch.pixel_constants.push(PixelConstant {
                draw,
                register,
                value,
            });
        }
    }
}

/// Switch (b239): the light rows of an object that moved or fades since its capture; `None` for one that
/// didn't, as nearly all.
type MovedRows = Option<Vec<(u16, [f32; 4])>>;

/// Gives them to the batch's last draw.
fn put_moved(rows: MovedRows, batch: &mut ExtractedScene) {
    let draw = u32::try_from(batch.len().saturating_sub(1)).unwrap_or(0);
    for (register, value) in rows.into_iter().flatten() {
        batch.pixel_constants.push(PixelConstant {
            draw,
            register,
            value,
        });
    }
}

/// The rows of `rows` as `geometry::lights` makes them for an object at `place` with `fade`.
fn moved_light_rows(
    e: &Engine,
    (count, list): (u32, u32),
    rows: &LightRows,
    (rot, pos_scale): &([f32; 9], [f32; 4]),
    fade: f32,
) -> MovedRows {
    let mut out = Vec::with_capacity(8);
    for (register, i) in rows.registers(count) {
        let pass_light = e.mem.u32(list.wrapping_add(4 * i));
        if pass_light == 0 {
            continue;
        }
        let light = e.mem.u32(pass_light.wrapping_add(0xf8));
        if light == 0 {
            continue;
        }
        let read = |at: u32| e.mem.f32(light.wrapping_add(at));
        let row = if e.mem.u32(pass_light.wrapping_add(0xf4)) & 0xff != 0 {
            let place = [LIGHT_POS_X_OFF, LIGHT_POS_Y_OFF, LIGHT_POS_Z_OFF];
            let place = std::array::from_fn(|k| {
                let offset = super::packet::scene_camera_position(e, u32::try_from(k).unwrap_or(0));
                f32::from_bits(offset) + read(place[k])
            });
            super::moved::point(rot, pos_scale, place, read(LIGHT_RADIUS_OFF))
        } else {
            let direction = [LIGHT_DIR_X_OFF, LIGHT_DIR_Y_OFF, LIGHT_DIR_Z_OFF].map(read);
            super::moved::directional(rot, pos_scale, direction, fade)
        };
        out.push((register, row));
    }
    Some(out)
}

/// Switch (b239), `NVSW_PLANTILLA_SIGUE=0`: a template's lights, cube matrix and bound stay where its object
/// was, as before.
fn follows_moves() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("NVSW_PLANTILLA_SIGUE").is_ok_and(|v| v.trim() == "0"))
}

/// Switch (b243), `NVSW_LUZ_MUEVE=0`: a point light that moves makes its draws be captured again, as before.
/// Its place reaches a draw through the rows [`moved_light_rows`] makes, so it needs [`follows_moves`].
fn follows_light_places() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        follows_moves() && !std::env::var("NVSW_LUZ_MUEVE").is_ok_and(|v| v.trim() == "0")
    })
}

/// Switch (b232), `NVSW_LUCES_PLANTILLA=0`: a point light's colour makes its draws be captured again,
/// as before.
fn follows_lights() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("NVSW_LUCES_PLANTILLA").is_ok_and(|v| v.trim() == "0"))
}

/// Switch (b234), `NVSW_REFLEJOS_PLANTILLA=0`: the shines (passes 0x244 to 0x24b) are captured again with every
/// step of the camera and every change of a light near them, as before.
fn follows_shines() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("NVSW_REFLEJOS_PLANTILLA").is_ok_and(|v| v.trim() == "0"))
}

/// Switch (b244), `NVSW_ALFA_PLANTILLA=0`: a lit draw whose property's alpha or fade changes is captured again, as
/// before.
fn follows_alpha() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("NVSW_ALFA_PLANTILLA").is_ok_and(|v| v.trim() == "0"))
}

/// Switch (b246), `NVSW_FUNDIDO_PLANTILLA=0`: the passes that fade their lights (0x154 to 0x177) and a shine whose
/// distance's fade changes are captured again, as before.
fn follows_fades() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        follows_moves() && !std::env::var("NVSW_FUNDIDO_PLANTILLA").is_ok_and(|v| v.trim() == "0")
    })
}

/// Switch (b245), `NVSW_PIEL_PLANTILLA=0`: the skinned draws go the plain way, as before. Their lights follow the
/// camera through [`moved_light_rows`], so they need [`follows_moves`].
pub(crate) fn follows_skins() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        follows_moves() && !std::env::var("NVSW_PIEL_PLANTILLA").is_ok_and(|v| v.trim() == "0")
    })
}

/// Switch (b247), `NVSW_LUZ30_PLANTILLA=0`: the lighting 3.0 draws go the plain way, as before. The eye and the
/// lights reach them from the object's place, so they need [`follows_moves`].
fn follows_lighting30() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        follows_moves() && !std::env::var("NVSW_LUZ30_PLANTILLA").is_ok_and(|v| v.trim() == "0")
    })
}

/// Switch (b235), `NVSW_CARTELES_PLANTILLA=0`: the unlit draws (signs, neons, screens) go the plain way, as
/// before.
fn follows_signs() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("NVSW_CARTELES_PLANTILLA").is_ok_and(|v| v.trim() == "0"))
}

/// The fog as `no_lighting::setup_fog` stages it: the fog property's distances, power and colour, and what
/// it takes instead where both distances are 0.
fn unlit_fog(e: &mut Engine) -> u64 {
    let index = u32::from(super::packet::fog_index(e));
    let fog: u32 = typed_call!(
        super::FAMILY,
        0x00b5_5520,
        super::passes::fog_property(e, index)
    );
    if fog == 0 {
        return 0;
    }
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for at in [0x2c, 0x30, 0x60, 0x20, 0x24, 0x28] {
        h = mix(h, super::packet::fog_field(e, fog, at));
    }
    h = mix(h, e.global::<u32>(FOG_FAR_DEFAULT));
    (0..4).fold(h, |h, k| mix(h, super::packet::fog_colour_word(e, k)))
}

/// What an unlit draw's constants and stage come from beside its flags, alpha, transform and fog
/// (`no_lighting::material_constants`, `setup_textures`, the falloff): the material's colour and scale, the
/// HDR switch, and the property's texture, clamp and falloff (+0x60 to +0x7c). `state` is the geometry's
/// properties. `None` for a draw with more than that: a texture that moves, a stencil, no material, or a
/// property of another class.
fn unlit_signature(e: &Engine, state: u32, property: u32, hdr_on: bool) -> Option<u64> {
    let word = |at: u32| e.global::<u32>(at);
    if property == 0 || word(property) != UNLIT_PROPERTY {
        return None;
    }
    let (material, stencil, texturing) = (word(state + 8), word(state + 0x10), word(state + 0x14));
    if material == 0 || (stencil != 0 && super::packet::ni_property_flags(e, stencil) & 1 != 0) {
        return None;
    }
    if texturing != 0 && word(texturing.wrapping_add(0x20)) != 0 {
        let map = super::packet::first_texture_map(e, texturing);
        if map != 0 && super::packet::map_transform(e, map) != 0 {
            return None;
        }
    }
    let mut source = super::packet::material_colour(e, material);
    if source == 0 {
        source = material.wrapping_add(0x28);
    }
    let mut h = mix(0xcbf2_9ce4_8422_2325, u32::from(hdr_on));
    for k in 0..3 {
        h = mix(h, super::packet::colour_word(e, source, k));
    }
    h = mix(h, super::packet::material_scale(e, material));
    for k in 0..8 {
        h = mix(h, word(property + 0x60 + 4 * k));
    }
    Some(h)
}

/// Where a pass's point lights go in its signatures ([`hash_pass_lights`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointLights {
    /// With the rest: any change captures again.
    Whole,
    /// Their colours apart: the pass uses them only in their rows, which go with the draw.
    Colours,
    /// All of them apart: the pass may use nothing of them ([`CachedDraw::unlit`]).
    Apart,
}

/// Whether every light of a pass's list is a point light.
fn only_point_lights(e: &Engine, count: u32, list: u32) -> bool {
    (0..count.min(16)).all(|i| {
        let light = e.mem.u32(list.wrapping_add(4 * i));
        light != 0 && e.mem.u32(light.wrapping_add(0xf4)) & 0xff != 0
    })
}

/// How a pass of `pass_type`, with its property's two flag words, uses its point lights. The ones that fade a
/// light by the property (0x154 to 0x177) have the fade in its colour (b246). Whole: the shines (0x244 to 0x24b) that take a
/// luminance and the first light (`shader::geometry::ambient_emittance`: second flags 0x8000, first
/// without 0x20000).
fn point_lights(pass_type: u32, flags: u32, flags2: u32) -> PointLights {
    match pass_type {
        0x244..=0x24b if follows_shines() && (flags2 & 0x8000 == 0 || flags & 0x2_0000 != 0) => {
            PointLights::Apart
        }
        0x154..=0x177 if !follows_fades() => PointLights::Whole,
        0x0fc | 0x0fd | 0x230 | 0x244..=0x24b => PointLights::Whole,
        _ if follows_lights() => PointLights::Colours,
        _ => PointLights::Whole,
    }
}

/// The word a shine's template is checked against for its `distance` from the camera: the fade it gives,
/// or the distance itself for a property with another fade of its own.
fn shine_fade(e: &Engine, property: u32, flags: u32, flags2: u32, distance: u32) -> u32 {
    use super::group_c::{fade_at, DISTANCE_FADE, SLOT_DISTANCE_FADE};
    if follows_shines() && crate::slot_target(e, property, SLOT_DISTANCE_FADE) == DISTANCE_FADE {
        fade_at(e, flags, flags2, f32::from_bits(distance)).to_bits()
    } else {
        distance
    }
}

/// The colour rows of a pass's point lights, from `register` on and `rows` at most, as
/// `lighting::light_setup` makes them, `every` registers apart; `fade`: what the pass fades them by.
fn point_light_colours(
    e: &Engine,
    (count, list): (u32, u32),
    shader_prop: u32,
    hdr_on: bool,
    (register, every): (u16, u16),
    rows: u8,
    fade: f32,
) -> LightColours {
    let mut out = LightColours::default();
    let scale = e.global::<f32>(shader_prop.wrapping_add(0x6c));
    for i in 0..count.min(u32::from(rows)).min(8) {
        let pass_light = e.mem.u32(list.wrapping_add(4 * i));
        if pass_light == 0 || e.mem.u32(pass_light.wrapping_add(0xf4)) & 0xff == 0 {
            continue;
        }
        let light = e.mem.u32(pass_light.wrapping_add(0xf8));
        if light == 0 {
            continue;
        }
        let [weight, alpha] = [0xd0u32, 0xd4].map(|at| e.mem.f32(pass_light.wrapping_add(at)));
        let mut strength = e.mem.f32(light.wrapping_add(LIGHT_DIMMER_OFF));
        if !hdr_on && strength > 1.0 {
            strength = 1.0;
        }
        let colour = [
            LIGHT_DIFFUSE_R_OFF,
            LIGHT_DIFFUSE_G_OFF,
            LIGHT_DIFFUSE_B_OFF,
        ]
        .map(|at| e.mem.f32(light.wrapping_add(at)) * strength * scale * weight);
        let [r, g, b] = if scale < 1.0 {
            [0u32, 4, 8].map(|at| e.global::<f32>(DIMMED_LIGHT.wrapping_add(at)))
        } else {
            colour
        };
        out.rows[out.len] = (
            register.wrapping_add(u16::try_from(i).unwrap_or(0) * every),
            [r * fade, g * fade, b * fade, alpha],
        );
        out.len += 1;
    }
    out
}

/// Hashes the pass's active lights so light additions, point-light movement, or secondary light
/// changes invalidate the template, while directional light 0's world direction and smoothly
/// drifting time-of-day diffuse/ambient colors are extracted into `FrameSceneData` for `Prepare`.
/// Answers the draw's signature, its point lights' colours' and their places' ([`PointLights::Colours`]).
#[allow(clippy::too_many_arguments)]
fn hash_pass_lights(
    e: &Engine,
    count: u32,
    list: u32,
    is_fc_fd: bool,
    points: PointLights,
    hdr_on: bool,
    no_extra: bool,
    extra_light_scale: f32,
    active_sun_ptr: u32,
    cached_sun: Option<SunInfo>,
) -> (u64, u64, u64, Option<SunInfo>) {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut colours = h;
    let mut places = h;
    if points == PointLights::Apart {
        colours ^= u64::from(count);
    } else {
        h ^= u64::from(count);
    }
    let mut sun_info = None;
    let sun_or_read = |light: u32| -> SunInfo {
        if let Some(sun) = cached_sun {
            if sun.light_ptr == light {
                return sun;
            }
        }
        read_sun_info(e, light, hdr_on, no_extra, extra_light_scale)
    };
    if is_fc_fd {
        if list != 0 {
            let ssl = e.mem.u32(list);
            h = mix(h, ssl);
            if ssl != 0 {
                let (w_d0, light) = if let Some(ssp) = e.mem.span(ssl) {
                    (ssp.u32(0xd0), ssp.u32(0xf8))
                } else {
                    (
                        e.mem.u32(ssl.wrapping_add(0xd0)),
                        e.mem.u32(ssl.wrapping_add(0xf8)),
                    )
                };
                h = mix(h, w_d0);
                h = mix(h, light);
                if light != 0 && (active_sun_ptr == 0 || light == active_sun_ptr) {
                    sun_info = Some(sun_or_read(light));
                } else if light != 0 {
                    h = hash_dir_light(e, h, light);
                }
            }
        }
        return (h, colours, places, sun_info);
    }
    if count == 0 || list == 0 {
        return (h, colours, places, None);
    }
    let n = count.min(16);
    let list_span = e.mem.span(list);
    for i in 0..n {
        let ssl = if let Some(lsp) = list_span {
            lsp.u32(i * 4)
        } else {
            e.mem.u32(list.wrapping_add(i * 4))
        };
        if ssl == 0 {
            h = mix(h, ssl);
            continue;
        }
        let (w_d0, w_f4, light) = if let Some(ssp) = e.mem.span(ssl) {
            (ssp.u32(0xd0), ssp.u32(0xf4), ssp.u32(0xf8))
        } else {
            (
                e.mem.u32(ssl.wrapping_add(0xd0)),
                e.mem.u32(ssl.wrapping_add(0xf4)),
                e.mem.u32(ssl.wrapping_add(0xf8)),
            )
        };
        let is_point = (w_f4 & 0xff) != 0;
        if is_point && points == PointLights::Apart {
            for word in [ssl, w_f4, light, w_d0, e.mem.u32(ssl.wrapping_add(0xd4))] {
                colours = mix(colours, word);
            }
            if light != 0 {
                colours = hash_point_light(e, colours, light);
            }
            continue;
        }
        h = mix(h, ssl);
        h = mix(h, w_f4);
        h = mix(h, light);
        if light == 0 {
            continue;
        }
        if is_point && points == PointLights::Colours {
            let words = |off: u32| e.mem.u32(light.wrapping_add(off));
            for off in POINT_LIGHT_PLACE_OFFS {
                places = mix(places, words(off));
            }
            colours = mix(colours, w_d0);
            colours = mix(colours, e.mem.u32(ssl.wrapping_add(0xd4)));
            for off in POINT_LIGHT_COLOUR_OFFS {
                colours = mix(colours, words(off));
            }
            continue;
        }
        h = mix(h, w_d0);
        if is_point {
            h = hash_point_light(e, h, light);
        } else if i == 0 && (active_sun_ptr == 0 || light == active_sun_ptr) {
            // Directional light 0 matching the frame's primary sun light: hash per-object weight
            // (`ssl+0xd0`) and extract global sun direction + linear color factors.
            sun_info = Some(sun_or_read(light));
        } else {
            h = hash_dir_light(e, h, light);
        }
    }
    (h, colours, places, sun_info)
}

/// Switch (b226): what the lights' and the ambient's constants also come from and the template did
/// not follow: the property's forced darkness (+0x6c, which `lighting::light_setup` multiplies every
/// light by), and the material's emissive colour with its scale (`accumulator::accumulate_light_color`
/// and `group_c::material_colour_constant`), when it has one.
fn hash_darkness_and_material(
    e: &Engine,
    mut h: u64,
    state: u32,
    shader_prop: u32,
    hdr_on: bool,
) -> u64 {
    if shader_prop != 0 {
        h = mix(h, e.global::<u32>(shader_prop.wrapping_add(0x6c)));
    }
    let material = e.global::<u32>(state.wrapping_add(8));
    // Switch (b239): the toggles' green and blue (`accumulator::set_tint`): whether there is a fog property, and
    // the material's shine.
    if follows_moves() {
        let fog = super::packet::scene_fog_property(e, u32::from(super::packet::fog_index(e)));
        h = mix(h, u32::from(fog != 0));
        if material != 0 {
            h = mix(h, e.global::<u32>(material.wrapping_add(0x38)));
        }
    }
    if material == 0 {
        return h;
    }
    let mut source = super::packet::material_colour(e, material);
    if source == 0 {
        source = material.wrapping_add(0x28);
    }
    let colour = [0u32, 1, 2].map(|k| super::packet::colour_word(e, source, k));
    if colour == [0u32, 1, 2].map(|k| super::packet::neutral_colour_word(e, k)) {
        return h;
    }
    h = colour.into_iter().fold(h, mix);
    h = mix(h, super::packet::material_scale(e, material));
    if hdr_on {
        h = mix(h, super::packet::hdr_effect_scale(e));
    }
    h
}

#[inline(always)]
fn mix(mut h: u64, word: u32) -> u64 {
    h ^= u64::from(word);
    h.wrapping_mul(0x0100_0000_01b3)
}

/// Builds a 64-bit sort key grouping opaque draws by `(pass_type, shader, buffer)`.
#[inline]
fn build_sort_key(is_alpha: bool, pass_type: u32, shader: u32, buffer: u32) -> u64 {
    if is_alpha {
        (4u64 << 60) | u64::from(pass_type & 0xffff)
    } else {
        let bucket = 1u64 << 60;
        let pipe = u64::from(pass_type & 0xffff) << 44;
        let mat = u64::from((shader >> 4) & 0xffff) << 28;
        let mesh = u64::from((buffer >> 4) & 0xfff) << 16;
        bucket | pipe | mat | mesh
    }
}

#[cfg(test)]
mod extract_tests {
    use super::*;

    /// `check_vtable_pair` requires `SHADOW_LIGHT_BEGIN_PASS` (`0x00b7_af80`) in slot `0xf0`
    /// alongside the standard `ShadowLightShader` geometry slots and `NiTriShape`/`NiTriStrips`.
    #[test]
    fn check_vtable_pair_requires_shadow_light_begin_pass() {
        let mut e = Engine::new();
        let g_vt = e.mem.alloc(0x100);
        let s_vt = e.mem.alloc(0x120);
        let geom = e.mem.alloc(0x10);
        let shader = e.mem.alloc(0x10);
        e.mem.set_u32(geom, g_vt);
        e.mem.set_u32(shader, s_vt);
        e.mem
            .set_u32(g_vt + SLOT_RENDER_IMMEDIATE, TRI_SHAPE_RENDER_IMMEDIATE);
        e.mem
            .set_u32(s_vt + SLOT_BEGIN_PASS, SHADOW_LIGHT_BEGIN_PASS);
        e.mem.set_u32(s_vt + SLOT_GEOMETRY_A, SHADOW_LIGHT_GEOM_A);
        e.mem.set_u32(s_vt + SLOT_GEOMETRY_B, SHADOW_LIGHT_GEOM_B);
        e.mem
            .set_u32(s_vt + SLOT_GEOMETRY_DONE, SHADOW_LIGHT_GEOM_DONE);
        e.mem.set_u32(s_vt + SLOT_DRAW, STANDARD_PREPARE_STREAMS);
        assert!(check_vtable_pair(&e, Ptr::new(geom), shader));
        e.mem
            .set_u32(s_vt + SLOT_BEGIN_PASS, SHADOW_LIGHT_BEGIN_PASS + 0x10);
        assert!(!check_vtable_pair(&e, Ptr::new(geom), shader));
    }

    /// The test of the distant land's vertex shader (`SLS2002`), a point of the land in a template captured from
    /// `sent`: is it hidden? Its place keeps the capture's camera.
    fn hidden(point: [f32; 2], sent: [f32; 2], row: [f32; 4]) -> bool {
        (0..2).all(|k| (point[k] - sent[k] - row[k]).abs() < row[k + 2])
    }

    /// The player walks and new cells load: the land under the loaded ones hides, and only that one.
    #[test]
    fn the_distant_land_hides_under_the_near_one() {
        let sent = [4000.0, -8000.0];
        for cells in [
            [4096.0, -8192.0, 6144.0, 6144.0],
            [20480.0, -8192.0, 6144.0, 6144.0],
        ] {
            let row = detail_range(cells, sent, 15.0);
            for (x, inside) in [
                (0.0, true),
                (6100.0, true),
                (-6100.0, true),
                (6200.0, false),
            ] {
                assert_eq!(hidden([cells[0] + x, cells[1]], sent, row), inside);
            }
        }
        // (b248: from the camera of a later frame the ground at the player's feet came out.)
        let cells = [20480.0, -8192.0, 6144.0, 6144.0];
        let later = detail_range(cells, [20000.0, -8000.0], 15.0);
        assert!(!hidden([20000.0, -8000.0], sent, later));
    }

    /// The two lights of a pass 0x181: their number in c20, then each one's colour and place.
    #[test]
    fn a_lighting30_capture_finds_its_rows() {
        let (mut out, mut rows) = (DynamicBindings::default(), LightRows::default());
        let mut seen = L30Capture::default();
        for (pixel, register, data, count) in [
            (false, 44, L30_SWITCH_FOG, 2),
            (true, 0, ADDR_L30_AMBIENT, 1),
            (true, 1, L30_EYE_FROM_OBJECT, 1),
            (true, 2, L30_EMITTANCE, 1),
            (true, 3, L30_MATERIAL, 1),
            (true, 20, L30_LIGHTS, 5),
        ] {
            seen.note((pixel, register), data, count, &mut out, &mut rows);
        }
        assert!(seen.follows(2) && !seen.follows(3));
        assert_eq!((seen.colours, out.eye_ps_reg), (Some((21, 2)), 1));
        // The renderer scales neither the sun's colour nor the ambient here.
        assert_eq!(
            (out.light0_col_ps_reg, out.ambient_ps_reg),
            (NONE_REG, NONE_REG)
        );
        assert_eq!(rows.registers(2).collect::<Vec<_>>(), [(22, 0), (24, 1)]);
        seen.note((true, 9), ADDR_L30_EYE, 1, &mut out, &mut rows);
        assert!(!seen.follows(2));
    }

    #[test]
    fn a_lighting30_draw_has_a_directional_light_and_then_point_ones() {
        let mut e = Engine::new();
        let state = e.mem.alloc(0x20);
        let property = e.mem.alloc(0x100);
        let material = e.mem.alloc(0x50);
        let list = e.mem.alloc(8);
        let lights = [e.mem.alloc(0x100), e.mem.alloc(0x100)];
        let pass_lights = [e.mem.alloc(0x100), e.mem.alloc(0x100)];
        e.mem.set_u32(state + 8, material);
        e.mem.set_f32(property + 0x6c, 1.0);
        for (i, at) in [(0, list), (1, list + 4)] {
            e.mem.set_u32(at, pass_lights[i]);
            e.mem.set_u32(pass_lights[i] + 0xf8, lights[i]);
        }
        e.mem.set_u32(pass_lights[1] + 0xf4, 1);
        let sig = |e: &Engine| lighting30_signature(e, state, property, (2, list), 7);
        let first = sig(&e);
        assert!(first.is_some());
        // The point light goes with the draw; the glow of the property doesn't.
        e.mem.set_f32(lights[1] + LIGHT_POS_X_OFF, 5.0);
        assert_eq!(sig(&e), first);
        e.mem.set_f32(property + 0x84, 0.5);
        assert_ne!(sig(&e), first);
        e.mem.set_u32(pass_lights[0] + 0xf4, 1);
        assert_eq!(sig(&e), None);
        e.mem.set_u32(pass_lights[0] + 0xf4, 0);
        e.mem.set_f32(property + 0x6c, 0.5);
        assert_eq!(sig(&e), None);
    }

    /// A flickering point light changes the colours' signature and not the draw's; its row is the
    /// colour times the strength, the property's darkness and the pass light's weight.
    #[test]
    fn a_point_lights_colour_is_apart_from_its_place() {
        let mut e = Engine::new();
        let light = e.mem.alloc(0x100);
        let pass_light = e.mem.alloc(0x100);
        let list = e.mem.alloc(0x10);
        let property = e.mem.alloc(0x80);
        e.mem.set_u32(list, pass_light);
        e.mem.set_u32(pass_light + 0xf4, 1);
        e.mem.set_u32(pass_light + 0xf8, light);
        e.mem.set_f32(pass_light + 0xd0, 0.5);
        e.mem.set_f32(pass_light + 0xd4, 0.75);
        e.mem.set_f32(property + 0x6c, 1.0);
        e.mem.set_f32(light + LIGHT_DIMMER_OFF, 2.0);
        e.mem.set_f32(light + LIGHT_DIFFUSE_R_OFF, 0.8);
        let sigs = |e: &Engine| {
            let points = PointLights::Colours;
            let (h, c, p, _) =
                hash_pass_lights(e, 1, list, false, points, true, false, 1.0, 0, None);
            (h, c, p)
        };
        let before = sigs(&e);
        let row = point_light_colours(&e, (1, list), property, true, (3, 1), 2, 1.0);
        assert_eq!(
            (row.len, row.rows[0]),
            (1, (3, [0.8 * 2.0 * 0.5, 0.0, 0.0, 0.75]))
        );
        let row = point_light_colours(&e, (1, list), property, false, (3, 1), 2, 1.0);
        assert_eq!(row.rows[0].1[0], 0.8 * 0.5);
        // Faded, but for what isn't colour.
        let row = point_light_colours(&e, (1, list), property, false, (3, 1), 2, 0.5);
        assert_eq!(row.rows[0].1, [0.8 * 0.5 * 0.5, 0.0, 0.0, 0.75]);
        assert!(only_point_lights(&e, 1, list));
        e.mem.set_u32(pass_light + 0xf4, 0x100);
        assert!(!only_point_lights(&e, 1, list));
        e.mem.set_u32(pass_light + 0xf4, 1);
        e.mem.set_f32(light + LIGHT_DIMMER_OFF, 1.0);
        let dimmer = sigs(&e);
        assert_eq!(before.0, dimmer.0);
        assert_ne!(before.1, dimmer.1);
        e.mem.set_f32(light + LIGHT_POS_X_OFF, 4.0);
        assert_eq!(sigs(&e).0, before.0);
        assert_ne!(sigs(&e).2, before.2);
        // A shine keeps all of it out of the draw's signature, the number of lights too.
        let apart = |e: &Engine, n: u32| {
            let points = PointLights::Apart;
            let (h, c, _, _) =
                hash_pass_lights(e, n, list, false, points, true, false, 1.0, 0, None);
            (h, c)
        };
        let (near, none) = (apart(&e, 1), apart(&e, 0));
        assert_eq!(near.0, none.0);
        assert_ne!(near.1, none.1);
        e.mem.set_f32(light + LIGHT_POS_X_OFF, 5.0);
        assert_eq!(apart(&e, 1).0, near.0);
        assert_ne!(apart(&e, 1).1, near.1);
    }

    /// A skin of two partitions, the second in the run of the first: a template each, both with the first's bones,
    /// from the skin's matrices by the partition's indices.
    #[test]
    fn a_skins_partitions_take_their_bones_from_its_matrices() {
        let mut e = Engine::new();
        let [skin, partitions, matrices, indices] =
            [0x40, 0x58, 0x90, 0x10].map(|n| e.mem.alloc(n));
        e.mem.set_u32(skin + 0x28, matrices);
        e.mem.set_u32(partitions + 4, indices);
        e.mem.set_u16(partitions + PARTITION_BONES, 2);
        e.mem.set_u16(indices, 2);
        for k in 0..36u16 {
            e.mem.set_f32(matrices + 4 * u32::from(k), f32::from(k));
        }
        let draw = SkinDraw {
            skin,
            parts: vec![(partitions, partitions), (partitions + 0x2c, partitions)],
            sig: 1,
        };
        let hit = SkinHit {
            registers: SkinRegisters {
                bones: 0x2c,
                eye: [0x10, NONE_REG],
                direction: [NONE_REG; 2],
            },
            template_id: 7,
            sort_bucket_key: 0,
            draw_flags: DRAW_HAS_TRANSFORM,
            place: skinned::at_origin([1.0, 2.0, 3.0]),
            own: [0.0, 0.0, 0.0, 2.0],
            bound: [0.0; 4],
            colours: LightColours::default(),
            moved: None,
            check: false,
        };
        let mut batch = ExtractedScene::with_capacity(2);
        for k in 0..2 {
            hit.put(&e, &draw, k, 0x116, &mut batch);
        }
        assert_eq!(batch.template_ids, [7, 8]);
        assert_eq!(batch.world_pos_scale[1], [1.0, 2.0, 3.0, 1.0]);
        // The scale by the eye, then two bones of three rows.
        let of = |k: u32| {
            (batch.pixel_constants.iter())
                .filter(|c| c.draw == k)
                .map(|c| (c.register, c.value[0]))
                .collect::<Vec<_>>()
        };
        let rows = [
            (VERTEX_REGISTER | ONLY_ALPHA | 0x10, 2.0),
            (0x12c, 24.0),
            (0x12d, 28.0),
            (0x12e, 32.0),
            (0x12f, 0.0),
            (0x130, 4.0),
            (0x131, 8.0),
        ];
        assert_eq!(of(0), rows);
        assert_eq!(of(1), rows);
    }

    /// A fading draw keeps its template while it stays blended (or not) and its alpha's row is known.
    #[test]
    fn a_fade_keeps_the_template_until_the_blending_changes() {
        let [one, half, less] = [1.0f32, 0.5, 0.25].map(f32::to_bits);
        let mut row = AlphaRow {
            plain: true,
            ..AlphaRow::default()
        };
        row.note(true, 1, ADDR_AMBIENT_ROW, 1);
        assert!(row.follows() && row.sent && row.register == 1);
        assert!(!alpha_breaks(&row, true, (half, one), (less, one)));
        assert!(!alpha_breaks(&row, true, (one, half), (one, less)));
        assert!(alpha_breaks(&row, true, (one, one), (half, one)));
        assert!(alpha_breaks(&row, true, (one, half), (one, one)));
        assert!(alpha_breaks(&row, false, (half, one), (less, one)));
        // Sent twice, or made of more than the alpha: the fade alone is followed.
        row.note(false, 4, ADDR_AMBIENT_ROW, 1);
        assert!(alpha_breaks(&row, true, (half, one), (less, one)));
        assert!(!alpha_breaks(&row, true, (one, half), (one, less)));
        assert!(!AlphaRow::default().follows());
        assert!(!fades(f32::NAN.to_bits(), one));
    }

    /// An unlit draw's signature follows its material and texture; one whose texture moves has none.
    #[test]
    fn an_unlit_draw_follows_its_colour_and_texture() {
        let mut e = Engine::new();
        let state = e.mem.alloc(0x18);
        let property = e.mem.alloc(0x80);
        let material = e.mem.alloc(0x50);
        let texturing = e.mem.alloc(0x40);
        let maps = e.mem.alloc(0x10);
        let map = e.mem.alloc(0x10);
        let sig = |e: &Engine| unlit_signature(e, state, property, true);
        assert_eq!(sig(&e), None);
        e.mem.set_u32(property, UNLIT_PROPERTY);
        assert_eq!(sig(&e), None);
        e.mem.set_u32(state + 8, material);
        let first = sig(&e).unwrap();
        e.mem.set_u32(material + 0x28, 0x3f00_0000);
        let red = sig(&e).unwrap();
        assert_ne!(first, red);
        e.mem.set_u32(property + 0x60, 0x1234);
        assert_ne!(sig(&e).unwrap(), red);
        e.mem.set_u32(state + 0x14, texturing);
        e.mem.set_u32(texturing + 0x20, maps);
        e.mem.set_u32(maps, map);
        assert!(sig(&e).is_some());
        e.mem.set_u32(map + 0xc, 0x5678);
        assert_eq!(sig(&e), None);
    }

    /// The shines that take the first light's luminance keep their lights in the signature.
    #[test]
    fn a_shine_with_a_luminance_keeps_its_lights() {
        assert_eq!(point_lights(0x248, 0, 0), PointLights::Apart);
        assert_eq!(point_lights(0x248, 0, 0x8000), PointLights::Whole);
        assert_eq!(point_lights(0x248, 0x2_0000, 0x8000), PointLights::Apart);
        assert_eq!(point_lights(0x160, 0, 0), PointLights::Colours);
        let [one, half] = [1.0f32, 0.5].map(f32::to_bits);
        assert_eq!(alpha_word(0x248, half, half), 0.25);
        assert_eq!(alpha_word(0x116, half, 0), 0.5);
        assert_eq!(alpha_word(0x24b, one, half), 0.5);
        assert_eq!(point_lights(0x116, 0, 0), PointLights::Colours);
    }

    /// `read_sun_info` applies `extra_light_scale` only to diffuse (when HDR is on and
    /// `NO_EXTRA_LIGHT_SCALE` is clear) in `(base * strength) * extra` order, leaving ambient
    /// scaled by `strength` alone, matching `shader::lighting::light_setup`.
    #[test]
    fn read_sun_info_scales_diffuse_only_by_extra_light_scale() {
        let mut e = Engine::new();
        let light = e.mem.alloc(0x100);
        let base_r = 0.7f32;
        let strength = 1.3f32;
        let extra = 1.9f32;
        assert_ne!(
            ((base_r * strength) * extra).to_bits(),
            (base_r * (strength * extra)).to_bits(),
            "test inputs must distinguish multiplication order"
        );
        e.mem.set_f32(light + LIGHT_DIMMER_OFF, strength);
        e.mem.set_f32(light + LIGHT_AMBIENT_R_OFF, 0.25);
        e.mem.set_f32(light + LIGHT_AMBIENT_G_OFF, 0.5);
        e.mem.set_f32(light + LIGHT_AMBIENT_B_OFF, 0.75);
        e.mem.set_f32(light + LIGHT_DIFFUSE_R_OFF, base_r);
        e.mem.set_f32(light + LIGHT_DIFFUSE_G_OFF, 0.25);
        e.mem.set_f32(light + LIGHT_DIFFUSE_B_OFF, 0.125);
        let hdr = read_sun_info(&e, light, true, false, extra);
        assert_eq!(hdr.ambient[0].to_bits(), (0.25 * strength).to_bits());
        assert_eq!(
            hdr.diffuse[0].to_bits(),
            ((base_r * strength) * extra).to_bits()
        );
        let ldr = read_sun_info(&e, light, false, false, extra);
        assert_eq!(ldr.ambient, [0.25, 0.5, 0.75]);
        assert_eq!(ldr.diffuse, [base_r, 0.25, 0.125]);
    }
}
