//! Paso 4: el pipeline de deko3d de cada pipeline de wgpu (como `create_render_pipeline` y
//! `create_compute_pipeline` del puente del port anterior): los programas de `shaders` y el estado
//! fijo (vértices, rasterizado, profundidad, stencil, mezcla) en un `ffi::PipelineDesc`.
//!
//! Si algo falla, el pipeline queda sin objeto nativo (`nativa == 0`) y el motivo va al log: sus
//! dibujos se saltean y el juego sigue.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::desglose::Desglose;
use crate::nativo::Nat;
use crate::objetos::{Etapa, PipelineDk};
use crate::shaders::{self, Combinada};

/// El pipeline nativo y las texturas combinadas de cada etapa (vértice, fragmento, cómputo).
#[derive(Debug, Default)]
pub(crate) struct Nativo {
    pub nativa: Nat,
    pub computo: bool,
    pub texturas: [Vec<Combinada>; 3],
}

static HECHOS: AtomicU32 = AtomicU32::new(0);
static FALLIDOS: AtomicU32 = AtomicU32::new(0);

/// Los primeros fallos con su motivo, después uno de cada 50.
fn fallo(que: &str, motivo: &str) {
    let n = FALLIDOS.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 20 || n % 50 == 0 {
        crate::marca(&format!("[wgpu-dk] pipeline {que} #{n} sin crear: {motivo}"));
    }
}

fn hecho() {
    let n = HECHOS.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || n % 100 == 0 {
        let (leidos, compilados, seg) = crate::shader_cache::resumen();
        let (mem, sd, naga) = crate::shader_cache::previa_resumen();
        let (lentos, lentos_seg) = crate::desglose::resumen();
        let (cola, escritos, fallidos, sd_seg) = crate::shader_cache::escrituras();
        crate::marca(&format!(
            "[wgpu-dk] {n} pipelines creados ({} sin crear); programas: {leidos} de la caché, {compilados} compilados ({seg:.1} s); \
             etapas sin naga: {mem} en memoria, {sd} de la SD; {naga} por naga; lentos {lentos} ({lentos_seg:.1} s); \
             SD aparte: {escritos}/{cola} escritos, {fallidos} fallidos, {sd_seg:.1} s",
            FALLIDOS.load(Ordering::Relaxed)
        ));
    }
}

/// El GLSL y el DKSH de una etapa: de la caché previa a naga si está, si no por naga.
fn etapa(
    e: &Etapa,
    tipo: naga::ShaderStage,
    uam: i32,
    mapa: &naga::back::glsl::BindingMap,
    des: &Desglose,
) -> Result<(std::sync::Arc<[u8]>, Vec<Combinada>), String> {
    let por_naga = || {
        let Some(m) = e.modulo.naga() else {
            return Err("el módulo no pasó la validación de naga".to_string());
        };
        let g = Desglose::medir(&des.naga, || shaders::glsl(m, e.entrada.as_deref(), tipo, mapa))?;
        Ok((shaders::dksh(uam, &g.texto, Some(des))?, g.texturas))
    };
    if crate::shader_cache::previa_activa() {
        crate::shader_cache::previa(uam, e.modulo.huella, e.entrada.as_deref(), mapa, Some(des), por_naga)
    } else {
        por_naga()
    }
}

/// Cuántos pipelines se crearon y cuántos no (para el log de los envíos).
pub(crate) fn resumen() -> (u32, u32) {
    (HECHOS.load(Ordering::Relaxed), FALLIDOS.load(Ordering::Relaxed))
}

/// Si algún programa del pipeline ata recursos (grupos o inmediatos).
fn usa_recursos(p: &PipelineDk) -> bool {
    [&p.vertices, &p.fragmento, &p.computo].into_iter().flatten().any(|e| match e.modulo.naga() {
        Some(m) => m.module.global_variables.iter().any(|(_, v)| v.binding.is_some() || v.space == naga::AddressSpace::Immediate),
        None => true,
    })
}

pub(crate) fn crear(p: &PipelineDk) -> Nativo {
    // Disposición automática (`layout: None`): nv-rs la usa sólo con programas que no atan nada
    // (los cables finos de las sombras del sol), así que alcanza una vacía.
    let vacia;
    let disp = match &p.disposicion {
        Some(d) => d.as_ref(),
        None if !usa_recursos(p) => {
            vacia = crate::objetos::DisposicionPipelineDk { grupos: Vec::new(), inmediatos: 0, ranuras: Default::default() };
            &vacia
        }
        None => {
            fallo("", "disposición automática con recursos (sin soporte)");
            return Nativo::default();
        }
    };
    if disp.ranuras.excedida {
        fallo("", "la disposición pide más ranuras de las que tiene deko3d");
        return Nativo::default();
    }
    let des = Desglose::default();
    let inicio = std::time::Instant::now();
    let r = if let Some(c) = &p.computo { computo(c, disp, &des) } else { render(p, disp, &des) };
    let que = if p.computo.is_some() { "cómputo" } else { "gráfico" };
    des.informar(que, r.is_ok(), inicio.elapsed());
    match r {
        Ok(n) => {
            hecho();
            n
        }
        Err(e) => {
            fallo(if p.computo.is_some() { "de cómputo" } else { "gráfico" }, &e);
            Nativo::default()
        }
    }
}

fn computo(c: &Etapa, disp: &crate::objetos::DisposicionPipelineDk, des: &Desglose) -> Result<Nativo, String> {
    let (dksh, texturas) = etapa(c, naga::ShaderStage::Compute, crate::ffi::UAM_COMPUTE, &disp.ranuras.mapas[2], des)?;
    let nativa = Desglose::medir(&des.objeto, || objeto_computo(&dksh))?;
    Ok(Nativo { nativa, computo: true, texturas: [Vec::new(), Vec::new(), texturas] })
}

fn render(p: &PipelineDk, disp: &crate::objetos::DisposicionPipelineDk, des: &Desglose) -> Result<Nativo, String> {
    use crate::{conv, dk, ffi};
    let Some(v) = &p.vertices else {
        return Err("sin etapa de vértices".into());
    };
    let (vert, tex_v) = etapa(v, naga::ShaderStage::Vertex, ffi::UAM_VERTEX, &disp.ranuras.mapas[0], des)?;
    let (frag, tex_f) = match &p.fragmento {
        Some(f) => etapa(f, naga::ShaderStage::Fragment, ffi::UAM_FRAGMENT, &disp.ranuras.mapas[1], des)?,
        None => (shaders::dksh(ffi::UAM_FRAGMENT, shaders::FRAGMENTO_VACIO, Some(des))?, Vec::new()),
    };

    let pr = &p.primitiva;
    let mut d = ffi::PipelineDesc {
        vert: vert.as_ptr(),
        vert_size: vert.len(),
        frag: frag.as_ptr(),
        frag_size: frag.len(),
        primitive: conv::primitive(pr.topology),
        restart_enable: 0,
        restart_index: 0,
        cull_mode: match pr.cull_mode {
            None => dk::DkFace_None,
            Some(wgpu::Face::Front) => dk::DkFace_Front,
            Some(wgpu::Face::Back) => dk::DkFace_Back,
        },
        front_face: match pr.front_face {
            wgpu::FrontFace::Ccw => dk::DkFrontFace_CCW,
            wgpu::FrontFace::Cw => dk::DkFrontFace_CW,
        },
        polygon_mode: match pr.polygon_mode {
            wgpu::PolygonMode::Fill => dk::DkPolygonMode_Fill,
            wgpu::PolygonMode::Line => dk::DkPolygonMode_Line,
            wgpu::PolygonMode::Point => dk::DkPolygonMode_Point,
        },
        depth_clamp: u32::from(pr.unclipped_depth),
        depth_bias_enable: 0,
        bias_constant: 0.0,
        bias_slope: 0.0,
        bias_clamp: 0.0,
        depth_test: 0,
        depth_write: 0,
        depth_compare: dk::DkCompareOp_Always,
        stencil_test: 0,
        stencil_front: [0; 4],
        stencil_back: [0; 4],
        stencil_read_mask: 0,
        stencil_write_mask: 0,
        color_count: 0,
        blend_enable_mask: 0,
        write_masks: 0,
        blend: Default::default(),
        alpha_to_coverage: u32::from(p.multimuestreo.alpha_to_coverage_enabled),
        samples: p.multimuestreo.count,
        sample_mask: p.multimuestreo.mask as u32,
        alpha_compare: p.alfa.map_or(dk::DkCompareOp_Always, |a| a.0),
        alpha_ref: p.alfa.map_or(0.0, |a| a.1),
        attrib_count: 0,
        attribs: [ffi::Attrib::default(); 32],
        buffer_count: p.buffers.len().min(16) as u32,
        strides: [0; 16],
        divisors: [0; 16],
    };
    if let Some(f) = pr.strip_index_format {
        d.restart_enable = 1;
        d.restart_index = match f {
            wgpu::IndexFormat::Uint16 => 0xffff,
            wgpu::IndexFormat::Uint32 => 0xffff_ffff,
        };
    }
    for (i, b) in p.buffers.iter().enumerate().take(16) {
        let Some(b) = b else {
            continue;
        };
        d.strides[i] = b.paso as u32;
        d.divisors[i] = u32::from(b.modo == wgpu::VertexStepMode::Instance);
        for a in &b.atributos {
            let Some((size, ty, bgra)) = conv::vertex_format(a.format) else {
                return Err(format!("formato de vértice {:?}", a.format));
            };
            let loc = a.shader_location as usize;
            if loc >= 32 {
                return Err(format!("atributo en la posición {loc}"));
            }
            d.attribs[loc] = ffi::Attrib { buffer: i as u32, offset: a.offset as u32, size, ty, bgra: u32::from(bgra), fixed: 0 };
            d.attrib_count = d.attrib_count.max(loc as u32 + 1);
        }
    }
    // deko3d empareja atributos y entradas por índice: las posiciones sin usar leen una constante.
    for a in &mut d.attribs[..d.attrib_count as usize] {
        if a.size == 0 {
            *a = ffi::Attrib { buffer: 0, offset: 0, size: dk::DkVtxAttribSize_1x32, ty: dk::DkVtxAttribType_Float, bgra: 0, fixed: 1 };
        }
    }
    if let Some(ds) = &p.profundidad {
        d.depth_test = 1;
        d.depth_write = u32::from(ds.depth_write_enabled.unwrap_or(false));
        d.depth_compare = conv::compare(ds.depth_compare.unwrap_or(wgpu::CompareFunction::Always));
        if ds.stencil.is_enabled() {
            d.stencil_test = 1;
            d.stencil_front = conv::stencil_face(&ds.stencil.front);
            d.stencil_back = conv::stencil_face(&ds.stencil.back);
            d.stencil_read_mask = ds.stencil.read_mask;
            d.stencil_write_mask = ds.stencil.write_mask;
        }
        if ds.bias.is_enabled() {
            d.depth_bias_enable = 1;
            d.bias_constant = ds.bias.constant as f32;
            d.bias_slope = ds.bias.slope_scale;
            d.bias_clamp = ds.bias.clamp;
        }
    }
    if p.destinos.len() > 8 {
        return Err("más de 8 destinos de color".into());
    }
    d.color_count = p.destinos.len() as u32;
    for (i, t) in p.destinos.iter().enumerate() {
        let Some(t) = t else {
            continue;
        };
        d.write_masks |= t.write_mask.bits() << (4 * i);
        if let Some(b) = t.blend {
            let f = |x| conv::blend_factor(x).ok_or_else(|| "mezcla de dos fuentes".to_string());
            d.blend_enable_mask |= 1 << i;
            d.blend[i] = ffi::Blend {
                color_op: conv::blend_op(b.color.operation),
                src_color: f(b.color.src_factor)?,
                dst_color: f(b.color.dst_factor)?,
                alpha_op: conv::blend_op(b.alpha.operation),
                src_alpha: f(b.alpha.src_factor)?,
                dst_alpha: f(b.alpha.dst_factor)?,
            };
        }
    }
    let nativa = Desglose::medir(&des.objeto, || objeto_render(&d))?;
    Ok(Nativo { nativa, computo: false, texturas: [tex_v, tex_f, Vec::new()] })
}

#[cfg(target_os = "horizon")]
fn objeto_render(d: &crate::ffi::PipelineDesc) -> Result<Nat, String> {
    let ctx = crate::nativo::ctx().ok_or("sin deko3d")?;
    match unsafe { crate::ffi::dkp_pipeline(crate::nativo::ptr(ctx), d) } as Nat {
        0 => Err("deko3d rechazó los programas compilados".into()),
        n => Ok(n),
    }
}

#[cfg(target_os = "horizon")]
fn objeto_computo(dksh: &[u8]) -> Result<Nat, String> {
    let ctx = crate::nativo::ctx().ok_or("sin deko3d")?;
    match unsafe { crate::ffi::dkp_compute_pipeline(crate::nativo::ptr(ctx), dksh.as_ptr(), dksh.len()) } as Nat {
        0 => Err("deko3d rechazó el programa de cómputo".into()),
        n => Ok(n),
    }
}

#[cfg(not(target_os = "horizon"))]
fn objeto_render(_d: &crate::ffi::PipelineDesc) -> Result<Nat, String> {
    Err("sin deko3d en la PC".into())
}

#[cfg(not(target_os = "horizon"))]
fn objeto_computo(_dksh: &[u8]) -> Result<Nat, String> {
    Err("sin deko3d en la PC".into())
}
