//! Render-thread `Prepare -> Queue -> Render` execution for `Entry::Scene`.
//!
//! Cold draws capture a resolved [`NativeTemplate`] directly from `DrawPacket` + active shader
//! registers. Warm frames receive a compact 64-bit SoA [`ExtractedScene`], compute dynamic
//! camera/transform/eye/fog/time constants in native 64-bit Rust (`Prepare`), apply frustum
//! order as given, and submit directly to [`Device::execute_draw`]
//! (`Render`) while leaving `Device::st` and `Device::regs` intact for reference draws.

use super::{Device, DrawPacket, Handle};
use d3d9_stream::scene::{
    DynamicBindings, ExtractedScene, FrameSceneData, PixelConstant, SceneOp, DRAW_DIR_LIGHT0,
    DRAW_HAS_TRANSFORM, DRAW_PASS_244, DRAW_PASS_FC, DYN_WORLD_3_ROWS, NONE_REG, ONLY_ALPHA,
    SUN_COLOR_VALID, SUN_DIR_VALID, VERTEX_REGISTER,
};
use std::sync::Arc;

/// Snapshot of a resolved draw captured on first sight of a `(geometry, pass_type, shader)` key.
pub(super) struct NativeTemplate {
    pub(super) packet: DrawPacket,
    pub(super) dynamic: DynamicBindings,
    pub(super) base_sun_diffuse: [f32; 3],
    pub(super) base_sun_ambient: [f32; 3],
    /// Active vertex/pixel float register slices (`0..fregs*16`) snapshotted at cold draw time.
    pub(super) vsf: Box<[u8]>,
    pub(super) psf: Box<[u8]>,
    pub(super) vsi: [[u32; 4]; 16],
    pub(super) psi: [[u32; 4]; 16],
    pub(super) vsb: [u32; 16],
    pub(super) psb: [u32; 16],
    /// D3D9 handles referenced by this template (used to invalidate on `Cmd::Destroy`).
    pub(super) handles: Vec<Handle>,
}

/// Reusable scratch buffers kept on [`Device`] so `execute_native_scene` does zero per-batch
/// heap allocations for culling and register-bank save/restore.
pub(super) struct NativeSceneScratch {
    saved_vsf: Box<[u8; 4096]>,
    saved_psf: Box<[u8; 4096]>,
}

impl Default for NativeSceneScratch {
    fn default() -> Self {
        Self {
            saved_vsf: Box::new([0u8; 4096]),
            saved_psf: Box::new([0u8; 4096]),
        }
    }
}

impl Device {
    /// Handles [`d3d9_stream::native::Entry::Scene`]: template capture tags, invalidation, and
    /// full `Prepare -> Queue -> Render` execution of an [`ExtractedScene`].
    pub(crate) fn native_scene(&mut self, bytes: &[u8]) {
        let op = match SceneOp::decode(bytes) {
            Ok(op) => op,
            Err(e) => {
                self.warn(format!("native scene decode failed: {e}"));
                return;
            }
        };
        match op {
            SceneOp::CaptureNext {
                template_id,
                dynamic,
                base_sun_diffuse,
                base_sun_ambient,
            } => {
                self.capture_next =
                    Some((template_id, dynamic, base_sun_diffuse, base_sun_ambient));
            }
            SceneOp::UpdateDynamic {
                template_id,
                dynamic,
            } => {
                // If the cold pass emitted zero draws, disarm `capture_next` so no later draw is
                // poisoned by this template ID.
                if self
                    .capture_next
                    .as_ref()
                    .is_some_and(|(id, _, _, _)| *id == template_id)
                {
                    self.capture_next = None;
                }
                if let Some(existing) = self.native_templates.get_mut(&template_id) {
                    if let Some(tpl) = Arc::get_mut(existing) {
                        tpl.dynamic = dynamic;
                    }
                }
            }
            SceneOp::InvalidateTemplates => {
                self.clear_native_templates();
            }
            SceneOp::RetireTemplates(ids) => {
                for id in ids {
                    if self
                        .capture_next
                        .as_ref()
                        .is_some_and(|(armed, _, _, _)| *armed == id)
                    {
                        self.capture_next = None;
                    }
                    self.remove_native_template(id);
                }
            }
            SceneOp::DrawBatch(scene) => {
                self.execute_native_scene(&scene);
            }
            SceneOp::CheckNext(scene) => {
                self.comprobacion.proxima = (scene.len() == 1).then_some(scene);
                self.regs.escritos = Some(Box::new([[false; 256]; 2]));
            }
        }
    }

    /// Captures the resolved [`DrawPacket`] and register banks of the current draw when
    /// `CaptureNext` armed [`Device::capture_next`].
    pub(super) fn maybe_capture_template(&mut self, packet: &DrawPacket) {
        let Some((template_id, dynamic, base_sun_diffuse, base_sun_ambient)) =
            self.capture_next.take()
        else {
            return;
        };
        let mut handles = Vec::with_capacity(12);
        let b = self.b();
        for &h in &b.bound.shaders {
            if h != 0 {
                handles.push(h);
            }
        }
        if b.bound.declaration != 0 && b.bound.declaration != super::UNKNOWN {
            handles.push(b.bound.declaration);
        }
        if packet.sources.bound_indices != 0 {
            handles.push(packet.sources.bound_indices);
        }
        for &(h, _, _) in &packet.sources.bound_streams {
            if h != 0 {
                handles.push(h);
            }
        }
        for &h in &b.bound.textures {
            if h != 0 {
                handles.push(h);
            }
        }
        handles.sort_unstable();
        handles.dedup();

        // Remove any prior handle back-links for this template id.
        self.remove_native_template(template_id);
        for &h in &handles {
            self.native_template_handles
                .entry(h)
                .or_default()
                .insert(template_id);
        }
        let vsf_len = (packet.block.vs.fregs as usize)
            .saturating_mul(16)
            .min(4096);
        let psf_len = (packet.block.ps.fregs as usize)
            .saturating_mul(16)
            .min(4096);
        let tpl = Arc::new(NativeTemplate {
            packet: packet.clone(),
            dynamic,
            base_sun_diffuse,
            base_sun_ambient,
            vsf: self.regs.vsf[..vsf_len].to_vec().into_boxed_slice(),
            psf: self.regs.psf[..psf_len].to_vec().into_boxed_slice(),
            vsi: self.regs.vsi,
            psi: self.regs.psi,
            vsb: self.regs.vsb,
            psb: self.regs.psb,
            handles,
        });
        self.native_templates.insert(template_id, tpl);
    }

    /// Compares `p`, about to be drawn the plain way, with its template's draw
    /// ([`SceneOp::CheckNext`]): the constants its shaders name, its textures, buffers and states.
    pub(super) fn comprobar_plantilla(&mut self, p: &DrawPacket) {
        let Some(scene) = self.comprobacion.proxima.take() else {
            return;
        };
        let escritos = self.regs.escritos.take();
        let Some(tpl) = self.native_templates.get(&scene.template_ids[0]).cloned() else {
            return;
        };
        let mut vsf = Box::new([0u8; 4096]);
        let mut psf = Box::new([0u8; 4096]);
        vsf[..tpl.vsf.len()].copy_from_slice(&tpl.vsf);
        psf[..tpl.psf.len()].copy_from_slice(&tpl.psf);
        apply_dynamic_constants(
            &scene.frame,
            &tpl.dynamic,
            &tpl.base_sun_diffuse,
            &tpl.base_sun_ambient,
            scene.flags[0],
            &scene.world_rot[0],
            &scene.world_pos_scale[0],
            &scene.world_bound[0],
            tpl.vsf.len(),
            tpl.psf.len(),
            &mut vsf,
            &mut psf,
            &mut [false; 2],
        );
        for c in &scene.pixel_constants {
            write_constant((&mut vsf, tpl.vsf.len()), (&mut psf, tpl.psf.len()), c);
        }
        let pasada = scene.pass_types[0];
        let c = &mut self.comprobacion;
        c.vistos += 1;
        let t = &tpl.packet;
        if t.block.key != p.block.key {
            if t.block.key.states == p.block.key.states {
                c.anotar(
                    pasada,
                    "clave del pipeline sin contar estados".into(),
                    [0.0; 4],
                    [1.0; 4],
                );
            }
            for (k, (a, b)) in (t.block.key.states.iter())
                .zip(&p.block.key.states)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
            {
                // La mezcla no cuenta con ella apagada en los dos: queda la de otro dibujo.
                let mezcla = [
                    super::rs::SRCBLEND,
                    super::rs::DESTBLEND,
                    super::rs::BLENDOP,
                ]
                .contains(&super::PIPELINE_STATES[k]);
                let apagada = |x: &DrawPacket| {
                    x.block.key.states[super::key_state(super::rs::ALPHABLENDENABLE)] == 0
                };
                if mezcla && apagada(t) && apagada(p) {
                    continue;
                }
                let v = |x: u32| [x as f32, 0.0, 0.0, 0.0];
                c.anotar(
                    pasada,
                    format!("estado {}", super::PIPELINE_STATES[k]),
                    v(*a),
                    v(*b),
                );
            }
        }
        for (etapa, programa, plantilla, real, enteros, logicos) in [
            (
                "vs",
                &p.block.vs.program,
                &vsf,
                &self.regs.vsf,
                (&tpl.vsi, &self.regs.vsi),
                (&tpl.vsb, &self.regs.vsb),
            ),
            (
                "ps",
                &p.block.ps.program,
                &psf,
                &self.regs.psf,
                (&tpl.psi, &self.regs.psi),
                (&tpl.psb, &self.regs.psb),
            ),
        ] {
            for k in &programa.constants {
                for r in k.index..k.index.saturating_add(k.count) {
                    let en = usize::from(r);
                    let nombre = || format!("{etapa} {}[{}] c{r}", k.name, r - k.index);
                    match k.set {
                        2 if en < 256 => {
                            let lee = |b: &[u8; 4096]| -> [f32; 4] {
                                std::array::from_fn(|i| {
                                    let at = en * 16 + 4 * i;
                                    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
                                })
                            };
                            let (a, b) = (lee(plantilla), lee(real));
                            if a.map(f32::to_bits) != b.map(f32::to_bits) {
                                // Un registro que el dibujo normal no puso trae lo de otro dibujo: o el
                                // sombreador no lo usa, o el juego sabe que ya estaba bien.
                                let puesto = escritos
                                    .as_ref()
                                    .is_none_or(|x| x[usize::from(etapa == "ps")][en]);
                                let que = if puesto {
                                    nombre()
                                } else {
                                    format!("(no puesto) {}", nombre())
                                };
                                c.anotar(pasada, que, a, b);
                            }
                        }
                        1 if en < 16 && enteros.0[en] != enteros.1[en] => c.anotar(
                            pasada,
                            nombre(),
                            enteros.0[en].map(|x| x as f32),
                            enteros.1[en].map(|x| x as f32),
                        ),
                        0 if en < 16 && logicos.0[en] != logicos.1[en] => {
                            c.anotar(
                                pasada,
                                nombre(),
                                [logicos.0[en] as f32; 4],
                                [logicos.1[en] as f32; 4],
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
        for (slot, (a, b)) in t.textures.iter().zip(&p.textures).enumerate() {
            let v = |x: &Option<Arc<super::Tex>>| {
                x.as_ref().map_or([0.0; 4], |x| {
                    [x.id as f32, x.width as f32, x.height as f32, 0.0]
                })
            };
            if a.as_ref().map(|x| x.id) != b.as_ref().map(|x| x.id) {
                let nombre = (p.block.ps.program.constants.iter())
                    .find(|k| k.set == 3 && usize::from(k.index) == slot)
                    .map_or("", |k| k.name.as_str());
                c.anotar(pasada, format!("textura {slot} {nombre}"), v(a), v(b));
            }
            let (a, b) = (t.sampler_keys[slot], p.sampler_keys[slot]);
            if a != b {
                c.anotar(
                    pasada,
                    format!("muestreo {slot}"),
                    [a as f32; 4],
                    [b as f32; 4],
                );
            }
        }
        let sueltos = [
            (
                "vista",
                t.viewport.map(f32::from_bits)[2..6] != p.viewport.map(f32::from_bits)[2..6],
            ),
            ("recorte", t.scissor != p.scissor),
            ("plantilla de estarcido", t.stencil != p.stencil),
            ("factor de mezcla", t.blend != p.blend),
            ("alfa a cobertura", t.atoc != p.atoc),
            (
                "buffers",
                t.sources.bound_streams != p.sources.bound_streams
                    || t.sources.bound_indices != p.sources.bound_indices,
            ),
            (
                "rango",
                (t.base_vertex, t.start, t.n, t.kind) != (p.base_vertex, p.start, p.n, p.kind),
            ),
            (
                "prueba de alfa",
                (t.header.alpha_test || p.header.alpha_test)
                    && (t.header.alpha_test, t.header.alpha_func, t.header.alpha_ref)
                        != (p.header.alpha_test, p.header.alpha_func, p.header.alpha_ref),
            ),
        ];
        for (nombre, distinto) in sueltos {
            if distinto {
                c.anotar(pasada, nombre.into(), [0.0; 4], [1.0; 4]);
            }
        }
        if c.vistos % 2000 == 0 {
            c.decir();
        }
    }

    pub(super) fn invalidate_native_templates_for_handle(&mut self, handle: Handle) {
        if let Some(ids) = self.native_template_handles.remove(&handle) {
            for id in ids {
                self.native_templates.remove(&id);
            }
        }
    }

    pub(super) fn clear_native_templates(&mut self) {
        self.native_templates.clear();
        self.native_template_handles.clear();
        self.capture_next = None;
    }

    fn remove_native_template(&mut self, id: u32) {
        if let Some(old) = self.native_templates.remove(&id) {
            for &h in &old.handles {
                if let Some(set) = self.native_template_handles.get_mut(&h) {
                    set.remove(&id);
                }
            }
        }
    }

    /// Runs `Prepare -> Queue -> Render` for one [`ExtractedScene`] batch without modifying
    /// `Device::st` or leaking register state into subsequent reference draws.
    fn execute_native_scene(&mut self, scene: &ExtractedScene) {
        let count = scene.len();
        if count == 0 {
            return;
        }
        if self.listed_new {
            self.prepare_listed();
        }

        // Take scratch by value so borrows never conflict with `&mut self` during `execute_draw`.
        let mut scratch = std::mem::take(&mut self.native_scratch);

        // The PR's culling step is left out: its planes are never sent (`frustum_valid` 0).

        // Save Device::regs into pooled scratch so reference draws after this batch see identical
        // register state with zero heap allocations.
        scratch.saved_vsf.copy_from_slice(&self.regs.vsf[..]);
        scratch.saved_psf.copy_from_slice(&self.regs.psf[..]);
        let saved_vsi = self.regs.vsi;
        let saved_psi = self.regs.psi;
        let saved_vsb = self.regs.vsb;
        let saved_psb = self.regs.psb;
        let saved_header = self.regs.header;
        let saved_header_gen = self.regs.header_gen;

        // Stage 2 (Prepare) + Stage 4 (Render): preserve Gamebryo front-to-back submission order
        // (faster than re-sorting on 1080p and 4K 8x MSAA), materialize dynamic constants into
        // self.regs, and submit each resolved template DrawPacket directly to execute_draw.
        let mut last_tpl_id = u32::MAX;
        let mut constants = scene.pixel_constants.iter().peekable();
        let mut current_tpl: Option<Arc<NativeTemplate>> = None;
        for idx in 0..count {
            let tpl_id = scene.template_ids[idx];
            if tpl_id != last_tpl_id {
                current_tpl = self.native_templates.get(&tpl_id).cloned();
            }
            let Some(tpl) = current_tpl.as_ref() else {
                d3d9_stream::scene::note_missing(tpl_id);
                last_tpl_id = u32::MAX;
                continue;
            };
            let vlen = tpl.vsf.len();
            let plen = tpl.psf.len();
            if tpl_id != last_tpl_id {
                if vlen > 0 && self.regs.vsf[..vlen] != *tpl.vsf {
                    self.regs.vsf[..vlen].copy_from_slice(&tpl.vsf);
                    self.regs.dirty[0] = true;
                }
                if plen > 0 && self.regs.psf[..plen] != *tpl.psf {
                    self.regs.psf[..plen].copy_from_slice(&tpl.psf);
                    self.regs.dirty[1] = true;
                }
                if self.regs.vsi != tpl.vsi || self.regs.vsb != tpl.vsb {
                    self.regs.vsi = tpl.vsi;
                    self.regs.vsb = tpl.vsb;
                    self.regs.header_dirty[0] = true;
                    self.regs.dirty[0] = true;
                }
                if self.regs.psi != tpl.psi || self.regs.psb != tpl.psb {
                    self.regs.psi = tpl.psi;
                    self.regs.psb = tpl.psb;
                    self.regs.header_dirty[1] = true;
                    self.regs.dirty[1] = true;
                }
                last_tpl_id = tpl_id;
            } else if plen > 0 {
                if tpl.dynamic.light0_col_ps_reg != NONE_REG {
                    let off = usize::from(tpl.dynamic.light0_col_ps_reg) * 16;
                    if off + 16 <= plen {
                        self.regs.psf[off..off + 16].copy_from_slice(&tpl.psf[off..off + 16]);
                    }
                }
                if tpl.dynamic.ambient_ps_reg != NONE_REG {
                    let off = usize::from(tpl.dynamic.ambient_ps_reg) * 16;
                    if off + 16 <= plen {
                        self.regs.psf[off..off + 16].copy_from_slice(&tpl.psf[off..off + 16]);
                    }
                }
            }
            apply_dynamic_constants(
                &scene.frame,
                &tpl.dynamic,
                &tpl.base_sun_diffuse,
                &tpl.base_sun_ambient,
                scene.flags[idx],
                &scene.world_rot[idx],
                &scene.world_pos_scale[idx],
                &scene.world_bound[idx],
                tpl.vsf.len(),
                tpl.psf.len(),
                &mut self.regs.vsf,
                &mut self.regs.psf,
                &mut self.regs.dirty,
            );
            while let Some(c) = constants.next_if(|c| c.draw as usize <= idx) {
                if c.draw as usize == idx {
                    let regs = &mut self.regs;
                    let stage = write_constant((&mut regs.vsf, vlen), (&mut regs.psf, plen), c);
                    regs.dirty[stage] = true;
                    // The next draw takes its template's registers whole.
                    last_tpl_id = u32::MAX;
                }
            }
            self.execute_draw(&tpl.packet, None);
        }

        // Restore Device::regs cleanly so Device::st and subsequent reference draws stay exact.
        self.regs.vsf.copy_from_slice(&scratch.saved_vsf[..]);
        self.regs.psf.copy_from_slice(&scratch.saved_psf[..]);
        self.regs.vsi = saved_vsi;
        self.regs.psi = saved_psi;
        self.regs.vsb = saved_vsb;
        self.regs.psb = saved_psb;
        self.regs.header = saved_header;
        self.regs.header_gen = saved_header_gen;
        self.regs.dirty = [true; 2];
        self.regs.header_dirty = [true; 2];
        self.native_scratch = scratch;
    }
}

/// b226: lo que difiere entre las plantillas y el camino de siempre (`NVSW_ESCENA_COMPROBAR=N`: uno
/// de cada N dibujos por plantilla va por el de siempre y se compara).
#[derive(Default)]
pub(super) struct Comprobacion {
    proxima: Option<Box<ExtractedScene>>,
    vistos: u64,
    filas: std::collections::BTreeMap<(u16, String), Diferencia>,
}

#[derive(Default)]
struct Diferencia {
    veces: u64,
    /// Las que pasan de 1 en 1000.
    grandes: u64,
    /// La mayor: la plantilla y el dibujo de siempre.
    cuanto: f32,
    ejemplo: ([f32; 4], [f32; 4]),
}

impl Comprobacion {
    pub(super) fn espera(&self) -> bool {
        self.proxima.is_some()
    }

    fn anotar(&mut self, pasada: u16, que: String, plantilla: [f32; 4], real: [f32; 4]) {
        let d = self.filas.entry((pasada, que)).or_default();
        let cuanto = (plantilla.iter().zip(&real))
            .map(|(a, b)| (a - b).abs() / a.abs().max(b.abs()).max(1e-3))
            .fold(0.0, f32::max);
        d.veces += 1;
        d.grandes += u64::from(cuanto > 1e-3);
        if d.veces == 1 || cuanto > d.cuanto {
            d.cuanto = cuanto;
            d.ejemplo = (plantilla, real);
        }
    }

    fn decir(&mut self) {
        use std::fmt::Write;
        let mut t = format!(
            "[escena] comprobados {} dibujos por plantilla; {} cosas distintas",
            self.vistos,
            self.filas.len()
        );
        let mut filas: Vec<_> = self.filas.iter().collect();
        filas.sort_by_key(|(_, d)| std::cmp::Reverse((d.grandes, d.veces)));
        for ((pasada, que), d) in filas.into_iter().take(60) {
            let _ = write!(
                t,
                "\n  pasada {pasada:#05x} {que}: {} veces, {} grandes; plantilla {:?}, real {:?}",
                d.veces, d.grandes, d.ejemplo.0, d.ejemplo.1
            );
        }
        crate::say(&t);
    }
}

/// Pure 64-bit native Rust `Prepare` math matching `accumulator::make_matrix`,
/// `D3DXMatrixMultiplyTranspose`, `dispatch::math::inverse_4x4`, `geometry::eye_pos`,
/// and `geometry::shadow_proj`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_dynamic_constants(
    frame: &FrameSceneData,
    dyn_bind: &DynamicBindings,
    base_sun_diffuse: &[f32; 3],
    base_sun_ambient: &[f32; 3],
    flags: u8,
    rot: &[f32; 9],
    pos_scale: &[f32; 4],
    bound: &[f32; 4],
    vsf_limit: usize,
    psf_limit: usize,
    vsf: &mut [u8; 4096],
    psf: &mut [u8; 4096],
    dirty: &mut [bool; 2],
) {
    let has_xform = flags & DRAW_HAS_TRANSFORM != 0;
    if has_xform && dyn_bind.wvp_vs_reg != NONE_REG {
        let world = make_world_matrix(rot, pos_scale, &frame.camera_origin);
        let wvp_t = mat4_mul_transpose(&world, &frame.view_proj);
        write_reg_mat4(vsf, vsf_limit, dyn_bind.wvp_vs_reg, &wvp_t);
        dirty[0] = true;
    }

    if has_xform && (dyn_bind.world_vs_reg != NONE_REG || dyn_bind.world_view_vs_reg != NONE_REG) {
        let world = make_world_matrix(rot, pos_scale, &frame.camera_origin);
        let rows = std::array::from_fn(|k| world[4 * (k % 4) + k / 4]);
        if dyn_bind.flags & DYN_WORLD_3_ROWS != 0 {
            for (r, row) in (0u16..3).zip(rows.chunks_exact(4)) {
                let row = std::array::from_fn(|k| row[k]);
                write_reg_vec4(
                    vsf,
                    vsf_limit,
                    dyn_bind.world_vs_reg.saturating_add(r),
                    &row,
                );
            }
        } else {
            write_reg_mat4(vsf, vsf_limit, dyn_bind.world_vs_reg, &rows);
        }
        let rows = mat4_mul_transpose(&world, &frame.view);
        write_reg_mat4(vsf, vsf_limit, dyn_bind.world_view_vs_reg, &rows);
        dirty[0] = true;
    }
    if dyn_bind.view_dir_vs_reg != NONE_REG {
        write_reg_vec4(vsf, vsf_limit, dyn_bind.view_dir_vs_reg, &frame.view_dir);
        dirty[0] = true;
    }

    if dyn_bind.bound_vs_reg != NONE_REG {
        let o = &frame.camera_origin;
        let w = read_reg_w(vsf, dyn_bind.bound_vs_reg);
        let centre = [bound[0] - o[0], bound[1] - o[1], bound[2] - o[2], w];
        write_reg_vec4(vsf, vsf_limit, dyn_bind.bound_vs_reg, &centre);
        dirty[0] = true;
    }

    let need_inv = has_xform
        && ((dyn_bind.eye_vs_reg != NONE_REG || dyn_bind.eye_ps_reg != NONE_REG)
            && !((flags & DRAW_PASS_244 != 0) || (dyn_bind.flags & 1 != 0))
            || ((dyn_bind.light0_dir_vs_reg != NONE_REG
                || dyn_bind.light0_dir_ps_reg != NONE_REG)
                && (frame.sun_valid & SUN_DIR_VALID != 0)
                && (flags & (DRAW_DIR_LIGHT0 | DRAW_PASS_FC) != 0)));
    let inv_m = if need_inv {
        inverse_transform_4x4(rot, pos_scale)
    } else {
        [0.0; 16]
    };

    if has_xform && (dyn_bind.eye_vs_reg != NONE_REG || dyn_bind.eye_ps_reg != NONE_REG) {
        let (eye_vec, eye_dir) = if (flags & DRAW_PASS_244 != 0) || (dyn_bind.flags & 1 != 0) {
            let mut dx = frame.camera_eye[0] - pos_scale[0];
            let mut dy = frame.camera_eye[1] - pos_scale[1];
            let mut dz = frame.camera_eye[2] - pos_scale[2];
            let len = (dx * dx + dy * dy + dz * dz).sqrt();
            if len > 1e-6 {
                let inv = 1.0 / len;
                dx *= inv;
                dy *= inv;
                dz *= inv;
            } else {
                dx = 0.0;
                dy = 0.0;
                dz = 0.0;
            }
            let shifted = [
                frame.camera_eye[0] - frame.camera_origin[0],
                frame.camera_eye[1] - frame.camera_origin[1],
                frame.camera_eye[2] - frame.camera_origin[2],
                1.0,
            ];
            (shifted, Some([dx, dy, dz, 0.0]))
        } else {
            let transformed = vec3_transform_coord(&frame.camera_eye, &inv_m);
            (
                [transformed[0], transformed[1], transformed[2], pos_scale[3]],
                None,
            )
        };
        if dyn_bind.eye_vs_reg != NONE_REG {
            write_reg_vec4(vsf, vsf_limit, dyn_bind.eye_vs_reg, &eye_vec);
            dirty[0] = true;
        }
        if dyn_bind.eye_ps_reg != NONE_REG {
            write_reg_vec4(psf, psf_limit, dyn_bind.eye_ps_reg, &eye_vec);
            dirty[1] = true;
        }
        if let Some(dir) = eye_dir {
            if dyn_bind.eye_dir_vs_reg != NONE_REG {
                write_reg_vec4(vsf, vsf_limit, dyn_bind.eye_dir_vs_reg, &dir);
                dirty[0] = true;
            }
            if dyn_bind.eye_dir_ps_reg != NONE_REG {
                write_reg_vec4(psf, psf_limit, dyn_bind.eye_dir_ps_reg, &dir);
                dirty[1] = true;
            }
        }
    }

    if has_xform
        && (dyn_bind.light0_dir_vs_reg != NONE_REG || dyn_bind.light0_dir_ps_reg != NONE_REG)
        && (frame.sun_valid & SUN_DIR_VALID != 0)
        && (flags & (DRAW_DIR_LIGHT0 | DRAW_PASS_FC) != 0)
    {
        let out = if flags & DRAW_PASS_FC != 0 {
            // `accumulator::set_light_direction` (`00b7c7b0`): transform `-dir` by `inv_m` as normal.
            let neg = [-frame.sun_dir[0], -frame.sun_dir[1], -frame.sun_dir[2]];
            vec3_transform_normal(&neg, &inv_m)
        } else {
            // `lighting::light_setup` + `geometry::lights_now`: unitize `dir`, transform `-dir`, normalize.
            let u = normalize3(&frame.sun_dir);
            let neg = [-u[0], -u[1], -u[2]];
            let t = vec3_transform_normal(&neg, &inv_m);
            normalize3(&t)
        };
        if dyn_bind.light0_dir_vs_reg != NONE_REG {
            let prev_w = read_reg_w(vsf, dyn_bind.light0_dir_vs_reg);
            write_reg_vec4(
                vsf,
                vsf_limit,
                dyn_bind.light0_dir_vs_reg,
                &[out[0], out[1], out[2], prev_w],
            );
            dirty[0] = true;
        }
        if dyn_bind.light0_dir_ps_reg != NONE_REG {
            let prev_w = read_reg_w(psf, dyn_bind.light0_dir_ps_reg);
            write_reg_vec4(
                psf,
                psf_limit,
                dyn_bind.light0_dir_ps_reg,
                &[out[0], out[1], out[2], prev_w],
            );
            dirty[1] = true;
        }
    }

    if (frame.sun_valid & SUN_COLOR_VALID != 0) && (flags & DRAW_DIR_LIGHT0 != 0) {
        if dyn_bind.light0_col_ps_reg != NONE_REG {
            scale_reg_rgb(
                psf,
                psf_limit,
                dyn_bind.light0_col_ps_reg,
                &frame.sun_diffuse_factor,
                base_sun_diffuse,
            );
            dirty[1] = true;
        }
        if dyn_bind.ambient_ps_reg != NONE_REG {
            scale_reg_rgb(
                psf,
                psf_limit,
                dyn_bind.ambient_ps_reg,
                &frame.sun_ambient_factor,
                base_sun_ambient,
            );
            dirty[1] = true;
        }
    }

    if has_xform && dyn_bind.shadow_proj_vs_reg != NONE_REG {
        let sp = [
            rot[0],
            rot[1],
            rot[2],
            pos_scale[0],
            rot[3],
            rot[4],
            rot[5],
            pos_scale[1],
            rot[6],
            rot[7],
            rot[8],
            pos_scale[2],
            0.0,
            0.0,
            0.0,
            pos_scale[3],
        ];
        write_reg_mat4(vsf, vsf_limit, dyn_bind.shadow_proj_vs_reg, &sp);
        dirty[0] = true;
    }

    if dyn_bind.fog_vs_reg != NONE_REG {
        write_reg_vec4(vsf, vsf_limit, dyn_bind.fog_vs_reg, &frame.fog_params);
        dirty[0] = true;
    }
    if dyn_bind.fog_ps_reg != NONE_REG {
        write_reg_vec4(psf, psf_limit, dyn_bind.fog_ps_reg, &frame.fog_params);
        dirty[1] = true;
    }
    if dyn_bind.fog_col_vs_reg != NONE_REG {
        let prev_w = read_reg_w(vsf, dyn_bind.fog_col_vs_reg);
        write_reg_vec4(
            vsf,
            vsf_limit,
            dyn_bind.fog_col_vs_reg,
            &[
                frame.fog_color[0],
                frame.fog_color[1],
                frame.fog_color[2],
                prev_w,
            ],
        );
        dirty[0] = true;
    }
    if dyn_bind.fog_col_ps_reg != NONE_REG {
        let prev_w = read_reg_w(psf, dyn_bind.fog_col_ps_reg);
        write_reg_vec4(
            psf,
            psf_limit,
            dyn_bind.fog_col_ps_reg,
            &[
                frame.fog_color[0],
                frame.fog_color[1],
                frame.fog_color[2],
                prev_w,
            ],
        );
        dirty[1] = true;
    }
    if dyn_bind.time_vs_reg != NONE_REG {
        write_reg_vec4(vsf, vsf_limit, dyn_bind.time_vs_reg, &frame.game_times);
        dirty[0] = true;
    }
    if dyn_bind.time_ps_reg != NONE_REG {
        write_reg_vec4(psf, psf_limit, dyn_bind.time_ps_reg, &frame.game_times);
        dirty[1] = true;
    }
}

/// Exact `f64`-rounded world matrix matching `accumulator::make_matrix` (`00b71a40`).
#[inline]
pub(crate) fn make_world_matrix(
    rot: &[f32; 9],
    pos_scale: &[f32; 4],
    origin: &[f32; 3],
) -> [f32; 16] {
    let scale = f64::from(pos_scale[3]);
    let mut out = [0.0f32; 16];
    for row in 0..3usize {
        for col in 0..3usize {
            out[4 * row + col] = (f64::from(rot[row + 3 * col]) * scale) as f32;
        }
        out[4 * row + 3] = 0.0;
    }
    for i in 0..3usize {
        out[12 + i] = (f64::from(pos_scale[i]) - f64::from(origin[i])) as f32;
    }
    out[15] = 1.0;
    out
}

/// Row-major `transpose(a * b)` matching `D3DXMatrixMultiplyTranspose`.
///
/// Switch (b223): bit for bit, in the DLL's order of sums (`engine-platform`'s `d3dx::multiply`: rows
/// 0 and 3 add in pairs). A wall's other passes go by the plain path, and one bit of difference here
/// put them in front of or behind each other in stripes (seen in the Prospector saloon).
#[inline]
pub(crate) fn mat4_mul_transpose(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for r in 0..4usize {
        let a0 = a[4 * r];
        let a1 = a[4 * r + 1];
        let a2 = a[4 * r + 2];
        let a3 = a[4 * r + 3];
        for c in 0..4usize {
            let p = [a0 * b[c], a1 * b[4 + c], a2 * b[8 + c], a3 * b[12 + c]];
            out[4 * c + r] = if r == 0 || r == 3 {
                (p[0] + p[1]) + (p[2] + p[3])
            } else {
                ((p[0] + p[1]) + p[2]) + p[3]
            };
        }
    }
    out
}

/// Exact inverse 4x4 matrix matching `dispatch::math::inverse_4x4` (`00c4c2d0`, unskinned).
#[inline]
pub(crate) fn inverse_transform_4x4(rot: &[f32; 9], pos_scale: &[f32; 4]) -> [f32; 16] {
    let inv_s = 1.0f32 / pos_scale[3];
    // Transpose of rot: t_rot[r*3 + c] = rot[c*3 + r].
    let neg_t = [-pos_scale[0], -pos_scale[1], -pos_scale[2]];
    let mut inv_t = [0.0f32; 3];
    for r in 0..3usize {
        let rotated = rot[r] * neg_t[0] + rot[3 + r] * neg_t[1] + rot[6 + r] * neg_t[2];
        inv_t[r] = rotated * inv_s;
    }
    let mut out = [0.0f32; 16];
    for col in 0..3usize {
        for row in 0..3usize {
            // t_rot[row*3 + col] = rot[col*3 + row].
            out[col * 4 + row] = rot[col * 3 + row] * inv_s;
        }
        out[col * 4 + 3] = 0.0;
    }
    out[12] = inv_t[0];
    out[13] = inv_t[1];
    out[14] = inv_t[2];
    out[15] = 1.0;
    out
}

/// Row-vector `D3DXVec3TransformCoord(v, m)`.
#[inline]
pub(crate) fn vec3_transform_coord(v: &[f32; 3], m: &[f32; 16]) -> [f32; 3] {
    let x = v[0] * m[0] + v[1] * m[4] + v[2] * m[8] + m[12];
    let y = v[0] * m[1] + v[1] * m[5] + v[2] * m[9] + m[13];
    let z = v[0] * m[2] + v[1] * m[6] + v[2] * m[10] + m[14];
    let w = v[0] * m[3] + v[1] * m[7] + v[2] * m[11] + m[15];
    if w != 0.0 && w != 1.0 {
        let inv = 1.0 / w;
        [x * inv, y * inv, z * inv]
    } else {
        [x, y, z]
    }
}

/// Row-vector `D3DXVec3TransformNormal(v, m)`.
#[inline]
pub(crate) fn vec3_transform_normal(v: &[f32; 3], m: &[f32; 16]) -> [f32; 3] {
    [
        v[0] * m[0] + v[1] * m[4] + v[2] * m[8],
        v[0] * m[1] + v[1] * m[5] + v[2] * m[9],
        v[0] * m[2] + v[1] * m[6] + v[2] * m[10],
    ]
}

#[inline]
fn normalize3(v: &[f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        let inv = 1.0 / len;
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 0.0, 0.0]
    }
}

#[inline]
fn scale_reg_rgb(bank: &mut [u8; 4096], limit: usize, reg: u16, cur: &[f32; 3], base: &[f32; 3]) {
    let offset = usize::from(reg) * 16;
    if offset + 12 > limit.min(bank.len()) {
        return;
    }
    for k in 0..3usize {
        let b = base[k];
        let c = cur[k];
        if b > 1e-6 && c != b {
            let slot = offset + 4 * k;
            let orig = f32::from_le_bytes(bank[slot..slot + 4].try_into().unwrap());
            let scaled = orig * (c / b);
            bank[slot..slot + 4].copy_from_slice(&scaled.to_le_bytes());
        }
    }
}

#[inline]
fn read_reg_w(bank: &[u8; 4096], reg: u16) -> f32 {
    let base = usize::from(reg) * 16 + 12;
    if base + 4 <= bank.len() {
        f32::from_le_bytes(bank[base..base + 4].try_into().unwrap())
    } else {
        0.0
    }
}

#[inline]
fn write_reg_vec4(bank: &mut [u8; 4096], limit: usize, reg: u16, v: &[f32; 4]) {
    let base = usize::from(reg) * 16;
    if base + 16 <= limit.min(bank.len()) {
        for (k, &f) in v.iter().enumerate() {
            bank[base + 4 * k..base + 4 * k + 4].copy_from_slice(&f.to_le_bytes());
        }
    }
}

/// Writes a draw's own constant in its stage's registers, and says which stage (0 vertex, 1 pixel).
#[inline]
fn write_constant(
    (vsf, vsf_limit): (&mut [u8; 4096], usize),
    (psf, psf_limit): (&mut [u8; 4096], usize),
    c: &PixelConstant,
) -> usize {
    let (bank, limit, stage) = if c.register & VERTEX_REGISTER != 0 {
        (vsf, vsf_limit, 0)
    } else {
        (psf, psf_limit, 1)
    };
    let register = c.register & !(VERTEX_REGISTER | ONLY_ALPHA);
    if c.register & ONLY_ALPHA != 0 {
        let at = usize::from(register) * 16 + 12;
        if at + 4 <= limit.min(bank.len()) {
            bank[at..at + 4].copy_from_slice(&c.value[3].to_le_bytes());
        }
    } else {
        write_reg_vec4(bank, limit, register, &c.value);
    }
    stage
}

#[inline]
fn write_reg_mat4(bank: &mut [u8; 4096], limit: usize, reg: u16, m: &[f32; 16]) {
    let base = usize::from(reg) * 16;
    if base + 64 <= limit.min(bank.len()) {
        for (k, &f) in m.iter().enumerate() {
            bank[base + 4 * k..base + 4 * k + 4].copy_from_slice(&f.to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_alpha(vsf: &mut [u8; 4096], psf: &mut [u8; 4096]) -> usize {
        let c = PixelConstant {
            draw: 0,
            register: ONLY_ALPHA | 19,
            value: [0.5; 4],
        };
        write_constant((vsf, 4096), (psf, 4096), &c)
    }

    fn read_vec4(bank: &[u8; 4096], reg: u16) -> [f32; 4] {
        let base = usize::from(reg) * 16;
        std::array::from_fn(|k| {
            f32::from_le_bytes(bank[base + 4 * k..base + 4 * k + 4].try_into().unwrap())
        })
    }

    #[test]
    fn world_matrix_and_inverse_transform_round_trip_eye_position() {
        // 90-degree Z rotation, translation (10, 20, 30), scale 2.0.
        let rot = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let pos_scale = [10.0, 20.0, 30.0, 2.0];
        let origin = [10.0, 20.0, 30.0];
        let world = make_world_matrix(&rot, &pos_scale, &origin);
        assert_eq!(world[12..16], [0.0, 0.0, 0.0, 1.0]);

        // Eye at world (12, 24, 36): in local space, delta=(2,4,6), R^T*delta=(4,-2,6), /2=(2,-1,3).
        let inv = inverse_transform_4x4(&rot, &pos_scale);
        let eye_local = vec3_transform_coord(&[12.0, 24.0, 36.0], &inv);
        assert!((eye_local[0] - 2.0).abs() < 1e-5);
        assert!((eye_local[1] - (-1.0)).abs() < 1e-5);
        assert!((eye_local[2] - 3.0).abs() < 1e-5);
    }

    /// b223: the sums in the order of `engine-platform`'s `d3dx::multiply`, over many matrices.
    #[test]
    fn the_view_projection_product_is_the_plain_paths_bit_for_bit() {
        let mut seed = 0x2545_f491u32;
        let mut next = |scale: f32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32 - 0.5) * scale
        };
        let mut old_order_differs = 0;
        for _ in 0..2000 {
            let mut a: [f32; 16] =
                std::array::from_fn(|i| next(if i >= 12 { 4000.0 } else { 2.0 }));
            (a[3], a[7], a[11], a[15]) = (0.0, 0.0, 0.0, 1.0);
            let b: [f32; 16] = std::array::from_fn(|i| next(if i >= 12 { 9000.0 } else { 3.0 }));
            let ours = mat4_mul_transpose(&a, &b);
            for i in 0..4 {
                for j in 0..4 {
                    let p: [f32; 4] = std::array::from_fn(|k| a[4 * i + k] * b[4 * k + j]);
                    let plain = if i == 0 || i == 3 {
                        (p[0] + p[1]) + (p[2] + p[3])
                    } else {
                        ((p[0] + p[1]) + p[2]) + p[3]
                    };
                    assert_eq!(ours[4 * j + i].to_bits(), plain.to_bits());
                    let old = p[0] + p[1] + p[2] + p[3];
                    old_order_differs += u32::from(old.to_bits() != plain.to_bits());
                }
            }
        }
        println!("words the order before b223 made otherwise: {old_order_differs} of 32000");
        assert!(old_order_differs > 0);
    }

    /// The unlit shader's matrices: the world less the origin by columns, the same seen from the camera, and
    /// the camera's direction as it comes; a shader that reads fewer registers takes none of them.
    #[test]
    fn apply_dynamic_constants_writes_the_unlit_matrices() {
        let mut view = [0.0; 16];
        for k in 0..4 {
            view[5 * k] = 1.0;
        }
        view[12] = 100.0;
        let frame = FrameSceneData {
            camera_origin: [1.0, 2.0, 3.0],
            view,
            view_dir: [0.0, 0.6, 0.8, 0.0],
            ..Default::default()
        };
        let dyn_bind = DynamicBindings {
            world_vs_reg: 8,
            world_view_vs_reg: 0x24,
            view_dir_vs_reg: 0x29,
            ..Default::default()
        };
        let rot = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let run = |limit: usize| {
            let (mut vsf, mut psf) = ([0u8; 4096], [0u8; 4096]);
            apply_dynamic_constants(
                &frame,
                &dyn_bind,
                &[0.0; 3],
                &[0.0; 3],
                DRAW_HAS_TRANSFORM,
                &rot,
                &[3.0, 5.0, 7.0, 2.0],
                &[0.0; 4],
                limit,
                0,
                &mut vsf,
                &mut psf,
                &mut [false; 2],
            );
            let row = |r: usize| -> [f32; 4] {
                std::array::from_fn(|i| {
                    let at = 16 * r + 4 * i;
                    f32::from_le_bytes(vsf[at..at + 4].try_into().unwrap())
                })
            };
            [8, 9, 10, 11, 0x24, 0x29].map(row)
        };
        assert_eq!(
            run(4096),
            [
                [0.0, -2.0, 0.0, 2.0],
                [2.0, 0.0, 0.0, 3.0],
                [0.0, 0.0, 2.0, 4.0],
                [0.0, 0.0, 0.0, 1.0],
                [0.0, -2.0, 0.0, 102.0],
                [0.0, 0.6, 0.8, 0.0],
            ]
        );
        assert_eq!(run(8 * 16), [[0.0; 4]; 6]);
    }

    #[test]
    fn apply_dynamic_constants_writes_wvp_eye_fog_and_time_slots() {
        let frame = FrameSceneData {
            view_proj: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            camera_origin: [1.0, 2.0, 3.0],
            camera_eye: [4.0, 6.0, 8.0],
            fog_params: [10.0, 500.0, 1.0, 0.5],
            fog_color: [0.2, 0.3, 0.4, 1.0],
            game_times: [12.5, 0.0, 0.0, 0.0],
            ..Default::default()
        };

        let dyn_bind = DynamicBindings {
            wvp_vs_reg: 0,
            eye_vs_reg: 9,
            eye_ps_reg: 5,
            fog_vs_reg: 14,
            fog_col_ps_reg: 15,
            time_vs_reg: 20,
            ..Default::default()
        };
        let rot = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let pos_scale = [3.0, 5.0, 7.0, 1.0];
        let mut vsf = [0u8; 4096];
        let mut psf = [0u8; 4096];
        psf[15 * 16 + 12..15 * 16 + 16].copy_from_slice(&1.0f32.to_le_bytes());
        let mut dirty = [false; 2];

        apply_dynamic_constants(
            &frame,
            &dyn_bind,
            &[1.0, 1.0, 1.0],
            &[1.0, 1.0, 1.0],
            DRAW_HAS_TRANSFORM,
            &rot,
            &pos_scale,
            &[0.0; 4],
            4096,
            4096,
            &mut vsf,
            &mut psf,
            &mut dirty,
        );
        assert!(dirty[0] && dirty[1]);
        // WVP transposed has camera-relative translation (2, 3, 4) in column 3 of rows 0..2.
        assert_eq!(read_vec4(&vsf, 0), [1.0, 0.0, 0.0, 2.0]);
        assert_eq!(read_vec4(&vsf, 1), [0.0, 1.0, 0.0, 3.0]);
        assert_eq!(read_vec4(&vsf, 2), [0.0, 0.0, 1.0, 4.0]);
        assert_eq!(read_vec4(&vsf, 3), [0.0, 0.0, 0.0, 1.0]);
        // Eye in local space: (4-3, 6-5, 8-7) = (1, 1, 1), w = scale = 1.0.
        assert_eq!(read_vec4(&vsf, 9), [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(read_vec4(&psf, 5), [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(read_vec4(&vsf, 14), frame.fog_params);
        assert_eq!(read_vec4(&psf, 15), frame.fog_color);
        assert_eq!(read_vec4(&vsf, 20), frame.game_times);
    }

    /// A shine's object-to-cube matrix takes three rows of the world's and leaves the next register; the bound's
    /// centre goes less the camera and keeps its fourth word; a draw's own constant goes to its stage.
    #[test]
    fn a_shine_follows_its_object_and_a_constant_its_stage() {
        let frame = FrameSceneData {
            camera_origin: [1.0, 2.0, 3.0],
            ..Default::default()
        };
        let dyn_bind = DynamicBindings {
            world_vs_reg: 8,
            bound_vs_reg: 24,
            flags: 1 | DYN_WORLD_3_ROWS,
            ..Default::default()
        };
        let (mut vsf, mut psf) = ([0u8; 4096], [0u8; 4096]);
        write_reg_vec4(&mut vsf, 4096, 11, &[9.0; 4]);
        write_reg_vec4(&mut vsf, 4096, 24, &[0.0, 0.0, 0.0, 6.0]);
        apply_dynamic_constants(
            &frame,
            &dyn_bind,
            &[0.0; 3],
            &[0.0; 3],
            DRAW_HAS_TRANSFORM,
            &[0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            &[3.0, 5.0, 7.0, 2.0],
            &[11.0, 12.0, 13.0, 50.0],
            4096,
            4096,
            &mut vsf,
            &mut psf,
            &mut [false; 2],
        );
        assert_eq!(
            [8, 9, 10, 11, 24].map(|r| read_vec4(&vsf, r)),
            [
                [0.0, -2.0, 0.0, 2.0],
                [2.0, 0.0, 0.0, 3.0],
                [0.0, 0.0, 2.0, 4.0],
                [9.0; 4],
                [10.0, 10.0, 10.0, 6.0],
            ]
        );
        let mut put = |register: u16| {
            let c = PixelConstant {
                draw: 0,
                register,
                value: [1.0, 2.0, 3.0, 4.0],
            };
            write_constant((&mut vsf, 4096), (&mut psf, 4096), &c)
        };
        assert_eq!([put(VERTEX_REGISTER | 26), put(19)], [0, 1]);
        assert_eq!(read_vec4(&vsf, 26), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(read_vec4(&psf, 19), [1.0, 2.0, 3.0, 4.0]);
        psf[19 * 16 + 12..20 * 16].copy_from_slice(&9.0f32.to_le_bytes());
        assert_eq!(put_alpha(&mut vsf, &mut psf), 1);
        assert_eq!(read_vec4(&psf, 19), [1.0, 2.0, 3.0, 0.5]);
        // A skinned object's scale, in a vertex register.
        let scale = PixelConstant {
            draw: 0,
            register: VERTEX_REGISTER | ONLY_ALPHA | 26,
            value: [2.0; 4],
        };
        let stage = write_constant((&mut vsf, 4096), (&mut psf, 4096), &scale);
        assert_eq!(stage, 0);
        assert_eq!(read_vec4(&vsf, 26), [1.0, 2.0, 3.0, 2.0]);
    }
}
