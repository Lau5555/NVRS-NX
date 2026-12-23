//! Paso 5: lo grabado dentro de una pasada (o de un cómputo), ejecutado en deko3d. Es el
//! codificador del puente del port anterior (`wgpu_deko3d/src/commands.rs`) con una diferencia: en
//! la B lo grabado no trae la disposición del pipeline en cada `set_bind_group`, así que las ranuras
//! de los grupos se resuelven al dibujar, con la disposición del pipeline atado en ese momento
//! (las ranuras del grupo i sólo dependen de los grupos 0..=i: en disposiciones compatibles dan lo
//! mismo).
//!
//! Sólo compila para la consola: en la PC no hay deko3d.

use std::ffi::c_void;

use crate::dk;
use crate::ejecutar::Cuenta;
use crate::ffi;
use crate::grabacion::{OrdenDeComputo, OrdenDePasada};
use crate::nativo::{self, Nat};
use crate::objetos::{BindGroupDk, DisposicionPipelineDk, Ligado, PipelineDk};
use crate::shaders::{Clase, Combinada};

const BANDERAS: [u32; 3] = [dk::DkStageFlag_Vertex, dk::DkStageFlag_Fragment, dk::DkStageFlag_Compute];
const GRUPOS: usize = 8;

/// La disposición vacía de los pipelines sin una (sin recursos).
static VACIA: std::sync::LazyLock<DisposicionPipelineDk> =
    std::sync::LazyLock::new(|| DisposicionPipelineDk { grupos: Vec::new(), inmediatos: 0, ranuras: Default::default() });

struct Estado<'a> {
    cmd: *mut c_void,
    /// El pipeline atado (con objeto nativo); `None` si el último no tenía y sus dibujos se saltean.
    pipeline: Option<&'a PipelineDk>,
    grupos: [Option<(&'a BindGroupDk, &'a [u32])>; GRUPOS],
    /// Grupos por atar sus buffers e imágenes (bit por grupo).
    sucios: u8,
    texturas_sucias: bool,
    /// Las texturas atadas por etapa y cuántas ranuras cubren (no se repite lo que no cambió).
    atadas: [([u32; 32], usize); 3],
    inmediatos: [u8; 256],
    inmediatos_sucios: bool,
    indices: Option<(wgpu::IndexFormat, u64)>,
    /// b222: sólo la etapa de vértices (la pasada previa de profundidad).
    solo_vertices: bool,
}

impl<'a> Estado<'a> {
    fn nuevo(cmd: Nat) -> Self {
        Self {
            cmd: nativo::ptr(cmd),
            pipeline: None,
            grupos: [None; GRUPOS],
            sucios: 0,
            texturas_sucias: false,
            atadas: [([0; 32], 0); 3],
            inmediatos: [0; 256],
            inmediatos_sucios: false,
            indices: None,
            solo_vertices: false,
        }
    }

    fn disposicion(&self) -> &'a DisposicionPipelineDk {
        match self.pipeline.and_then(|p| p.disposicion.as_deref()) {
            Some(d) => d,
            None => &VACIA,
        }
    }

    fn pipeline(&mut self, p: &'a PipelineDk, computo: bool) -> bool {
        if p.nativo.nativa == 0 {
            self.pipeline = None;
            return false;
        }
        unsafe {
            if computo {
                ffi::dkp_bind_compute(self.cmd, nativo::ptr(p.nativo.nativa));
            } else {
                ffi::dkp_bind(self.cmd, nativo::ptr(p.nativo.nativa));
            }
        }
        let antes = self.pipeline.and_then(|q| q.disposicion.as_ref()).map(std::sync::Arc::as_ptr);
        let ahora = p.disposicion.as_ref().map(std::sync::Arc::as_ptr);
        self.pipeline = Some(p);
        if antes != ahora {
            self.sucios = u8::MAX;
            self.inmediatos_sucios = true;
        }
        self.texturas_sucias = true;
        true
    }

    fn grupo(&mut self, indice: u32, grupo: &'a Option<std::sync::Arc<BindGroupDk>>, desplazamientos: &'a [u32]) {
        let i = indice as usize;
        if i < GRUPOS {
            self.grupos[i] = grupo.as_deref().map(|g| (g, desplazamientos));
            self.sucios |= 1 << i;
        }
    }

    /// El recurso de un binding de WGSL en los grupos atados.
    fn recurso(&self, b: naga::ResourceBinding) -> Option<&'a Ligado> {
        let (g, _) = self.grupos.get(b.group as usize)?.as_ref()?;
        // En orden de binding (create_bind_group).
        g.entradas.binary_search_by_key(&b.binding, |(n, _)| *n).ok().map(|k| &g.entradas[k].1)
    }

    /// Ata lo que un dibujo o un despacho lee y depende de más de una orden: los buffers e imágenes
    /// de los grupos con la disposición del pipeline, las texturas combinadas con sus muestreadores y
    /// los inmediatos. `etapas`: 0..2 (gráfico) o 2..3 (cómputo).
    fn preparar(&mut self, etapas: std::ops::Range<usize>) {
        let disp = self.disposicion();
        if self.sucios != 0 {
            for i in 0..GRUPOS {
                if self.sucios & (1 << i) == 0 {
                    continue;
                }
                let (Some((g, desp)), Some(ranuras)) = (self.grupos[i], disp.ranuras.grupos.get(i)) else {
                    continue;
                };
                // Las entradas ya vienen en orden de binding: así vienen también los desplazamientos
                // dinámicos.
                let mut dinamicos = desp.iter();
                for (k_entrada, (binding, ligado)) in g.entradas.iter().enumerate() {
                    let Ok(k) = ranuras.binary_search_by_key(binding, |r| r.binding) else {
                        continue;
                    };
                    let r = ranuras[k];
                    match ligado {
                        Ligado::Buffer { buffer, desde, tam } => {
                            let dinamico = g.dinamicos[k_entrada];
                            let extra = if dinamico { u64::from(dinamicos.next().copied().unwrap_or(0)) } else { 0 };
                            if buffer.direccion == 0 {
                                continue;
                            }
                            let tam = tam.unwrap_or(buffer.tam.saturating_sub(*desde)).min(u64::from(u32::MAX)) as u32;
                            let dir = buffer.direccion + desde + extra;
                            for (etapa, ranura) in r.ranuras.iter().enumerate() {
                                let Some(ranura) = ranura else {
                                    continue;
                                };
                                if self.solo_vertices && etapa != 0 {
                                    continue;
                                }
                                unsafe {
                                    match r.clase {
                                        Clase::Uniforme => ffi::dkp_uniform_buffer(self.cmd, BANDERAS[etapa], u32::from(*ranura), dir, tam),
                                        _ => ffi::dkp_storage_buffer(self.cmd, BANDERAS[etapa], u32::from(*ranura), dir, tam),
                                    }
                                }
                            }
                        }
                        Ligado::Vista(v) if r.clase == Clase::Imagen => {
                            if v.slot_storage < 0 {
                                continue;
                            }
                            let asa = v.slot_storage as u32 & 0xfffff;
                            for (etapa, ranura) in r.ranuras.iter().enumerate() {
                                if let Some(ranura) = ranura {
                                    unsafe { ffi::dkp_images(self.cmd, BANDERAS[etapa], u32::from(*ranura), &asa, 1) };
                                }
                            }
                        }
                        _ => self.texturas_sucias = true,
                    }
                }
            }
            self.sucios = 0;
        }
        if self.texturas_sucias {
            self.texturas_sucias = false;
            if let Some(p) = self.pipeline {
                for etapa in etapas.clone() {
                    self.texturas(etapa, &p.nativo.texturas[etapa]);
                }
            }
        }
        if self.inmediatos_sucios && disp.inmediatos != 0 {
            self.inmediatos_sucios = false;
            let tam = disp.inmediatos.min(256);
            let dir = unsafe { ffi::dkp_upload(self.cmd, self.inmediatos.as_ptr().cast(), tam) };
            for etapa in etapas {
                if let Some(ranura) = disp.ranuras.inmediatos[etapa] {
                    unsafe { ffi::dkp_uniform_buffer(self.cmd, BANDERAS[etapa], u32::from(ranura), dir, tam.next_multiple_of(16)) };
                }
            }
        }
    }

    fn texturas(&mut self, etapa: usize, combinadas: &[Combinada]) {
        let mut asas = [0u32; 32];
        let mut n = 0;
        for c in combinadas {
            let Some(Ligado::Vista(v)) = self.recurso(c.textura) else {
                continue;
            };
            if v.slot < 0 {
                continue;
            }
            // Las texturas que sólo se leen con texelFetch van con el muestreador 0.
            let m = match c.muestreador.and_then(|b| self.recurso(b)) {
                Some(Ligado::Sampler(s)) if s.slot >= 0 => s.slot as u32,
                _ => 0,
            };
            let r = c.ranura as usize;
            if r < 32 {
                asas[r] = (v.slot as u32 & 0xfffff) | (m << 20);
                n = n.max(r + 1);
            }
        }
        if n != 0 && (n, &asas[..n]) != (self.atadas[etapa].1, &self.atadas[etapa].0[..n]) {
            unsafe { ffi::dkp_textures(self.cmd, BANDERAS[etapa], 0, asas.as_ptr(), n as u32) };
            self.atadas[etapa] = (asas, n);
        }
    }
}

/// Las órdenes de una pasada ya abierta (`dkp_pass`).
pub(crate) fn pasada(cmd: Nat, ordenes: &[OrdenDePasada], cuenta: &mut Cuenta) {
    let mut e = Estado::nuevo(cmd);
    for o in ordenes {
        match o {
            OrdenDePasada::Pipeline(p) => {
                if !e.pipeline(p, false) {
                    cuenta.pipelines_sin_objeto += 1;
                }
            }
            OrdenDePasada::BindGroup { indice, grupo, desplazamientos } => e.grupo(*indice, grupo, desplazamientos),
            OrdenDePasada::Indices { buffer, formato, desde, tam: _ } => {
                if buffer.direccion == 0 {
                    continue;
                }
                let dir = buffer.direccion + desde;
                if e.indices != Some((*formato, dir)) {
                    e.indices = Some((*formato, dir));
                    unsafe { ffi::dkp_index_buffer(e.cmd, crate::conv::index_format(*formato), dir) };
                }
            }
            OrdenDePasada::Vertices { ranura, buffer, desde, tam } => {
                let Some(b) = buffer else {
                    continue;
                };
                if b.direccion == 0 {
                    continue;
                }
                let t = tam.unwrap_or(b.tam.saturating_sub(*desde)).min(u64::from(u32::MAX)) as u32;
                unsafe { ffi::dkp_vertex_buffer(e.cmd, *ranura, b.direccion + desde, t) };
            }
            OrdenDePasada::Inmediatos { desde, datos } => {
                let d = *desde as usize;
                if d + datos.len() <= e.inmediatos.len() {
                    e.inmediatos[d..d + datos.len()].copy_from_slice(datos);
                    e.inmediatos_sucios = true;
                }
            }
            OrdenDePasada::ConstanteDeMezcla(c) => {
                let rgba = [c.r as f32, c.g as f32, c.b as f32, c.a as f32];
                unsafe { ffi::dkp_blend_constant(e.cmd, rgba.as_ptr()) };
            }
            OrdenDePasada::Recorte { x, y, ancho, alto } => unsafe { ffi::dkp_scissor(e.cmd, *x, *y, *ancho, *alto) },
            OrdenDePasada::Viewport { x, y, ancho, alto, z_min, z_max } => unsafe {
                ffi::dkp_viewport(e.cmd, *x, *y, *ancho, *alto, *z_min, *z_max)
            },
            OrdenDePasada::ReferenciaDeStencil(r) => unsafe { ffi::dkp_stencil_reference(e.cmd, *r) },
            OrdenDePasada::Dibujar { vertices, instancias } => {
                if e.pipeline.is_none() {
                    cuenta.dibujos_salteados += 1;
                    continue;
                }
                e.preparar(0..2);
                unsafe { ffi::dkp_draw(e.cmd, vertices.len() as u32, instancias.len() as u32, vertices.start, instancias.start) };
                if let Some(p) = e.pipeline {
                    crate::tiempos::dibujo_hecho(cmd, p);
                }
                cuenta.dibujos += 1;
            }
            OrdenDePasada::DibujarIndexado { indices, vertice_base, instancias } => {
                if e.pipeline.is_none() || e.indices.is_none() {
                    cuenta.dibujos_salteados += 1;
                    continue;
                }
                e.preparar(0..2);
                unsafe {
                    ffi::dkp_draw_indexed(e.cmd, indices.len() as u32, instancias.len() as u32, indices.start, *vertice_base, instancias.start)
                };
                if let Some(p) = e.pipeline {
                    crate::tiempos::dibujo_hecho(cmd, p);
                }
                cuenta.dibujos += 1;
            }
            OrdenDePasada::Timestamp { .. } => {}
        }
    }
}

/// b222: la profundidad de los dibujos opacos de `pasadas` (comandos seguidos sobre los mismos
/// adjuntos, [`crate::previa::grupo`]), antes de dibujar la primera, que ya está abierta. Después la
/// GPU descarta lo tapado antes de sombrearlo. Los estados se atan recién en un dibujo que va.
pub(crate) fn previa(cmd: Nat, pasadas: &[crate::grabacion::Comando], ancho: u32, alto: u32) {
    use crate::previa::Clase;
    let mut e = Estado::nuevo(cmd);
    e.solo_vertices = true;
    let mut empezada = false;
    let mut dibujos = 0u64;
    'todo: for c in pasadas {
        let crate::grabacion::Comando::Pasada(p) = c else {
            break;
        };
        let mut actual: Option<&PipelineDk> = None;
        let mut atado: *const PipelineDk = std::ptr::null();
        let mut vertices: [Option<(u64, u32)>; 16] = [None; 16];
        let mut vertices_sucios = 0u16;
        let mut indices = None;
        let mut vista = [0.0, 0.0, ancho as f32, alto as f32, 0.0, 1.0];
        let mut recorte = [0, 0, ancho, alto];
        let mut region_sucia = true;
        for o in &p.ordenes {
            match o {
                OrdenDePasada::Pipeline(p) => actual = Some(p),
                OrdenDePasada::BindGroup { indice, grupo, desplazamientos } => e.grupo(*indice, grupo, desplazamientos),
                OrdenDePasada::Indices { buffer, formato, desde, tam: _ } => {
                    if buffer.direccion != 0 {
                        indices = Some((*formato, buffer.direccion + desde));
                    }
                }
                OrdenDePasada::Vertices { ranura, buffer, desde, tam } => {
                    let Some(b) = buffer.as_ref().filter(|b| b.direccion != 0) else {
                        continue;
                    };
                    let r = *ranura as usize;
                    if r >= vertices.len() {
                        break 'todo;
                    }
                    let t = tam.unwrap_or(b.tam.saturating_sub(*desde)).min(u64::from(u32::MAX)) as u32;
                    vertices[r] = Some((b.direccion + desde, t));
                    vertices_sucios |= 1 << r;
                }
                OrdenDePasada::Recorte { x, y, ancho, alto } => {
                    recorte = [*x, *y, *ancho, *alto];
                    region_sucia = true;
                }
                OrdenDePasada::Viewport { x, y, ancho, alto, z_min, z_max } => {
                    vista = [*x, *y, *ancho, *alto, *z_min, *z_max];
                    region_sucia = true;
                }
                OrdenDePasada::Dibujar { .. } | OrdenDePasada::DibujarIndexado { .. } => {
                    let Some(p) = actual else {
                        continue;
                    };
                    match p.previa {
                        Clase::Nada => continue,
                        Clase::Corta => break 'todo,
                        Clase::Va => {}
                    }
                    let indexado = matches!(o, OrdenDePasada::DibujarIndexado { .. });
                    if p.nativo.nativa == 0 || (indexado && indices.is_none()) {
                        continue;
                    }
                    if !empezada {
                        if !crate::previa::vacio_listo() {
                            return;
                        }
                        empezada = true;
                        unsafe { ffi::dkp_depth_only(e.cmd, true, ancho, alto) };
                    }
                    if !std::ptr::eq(atado, p) {
                        atado = p;
                        e.pipeline(p, false);
                    }
                    if region_sucia {
                        region_sucia = false;
                        unsafe {
                            ffi::dkp_viewport(e.cmd, vista[0], vista[1], vista[2], vista[3], vista[4], vista[5]);
                            ffi::dkp_scissor(e.cmd, recorte[0], recorte[1], recorte[2], recorte[3]);
                        }
                    }
                    while vertices_sucios != 0 {
                        let r = vertices_sucios.trailing_zeros();
                        vertices_sucios &= vertices_sucios - 1;
                        if let Some((dir, t)) = vertices[r as usize] {
                            unsafe { ffi::dkp_vertex_buffer(e.cmd, r, dir, t) };
                        }
                    }
                    e.preparar(0..1);
                    match o {
                        OrdenDePasada::Dibujar { vertices, instancias } => unsafe {
                            ffi::dkp_draw(e.cmd, vertices.len() as u32, instancias.len() as u32, vertices.start, instancias.start)
                        },
                        OrdenDePasada::DibujarIndexado { indices: rango, vertice_base, instancias } => {
                            if e.indices != indices {
                                e.indices = indices;
                                if let Some((formato, dir)) = indices {
                                    unsafe { ffi::dkp_index_buffer(e.cmd, crate::conv::index_format(formato), dir) };
                                }
                            }
                            unsafe {
                                ffi::dkp_draw_indexed(e.cmd, rango.len() as u32, instancias.len() as u32, rango.start, *vertice_base, instancias.start)
                            };
                        }
                        _ => {}
                    }
                    dibujos += 1;
                }
                _ => {}
            }
        }
    }
    if empezada {
        unsafe { ffi::dkp_depth_only(e.cmd, false, ancho, alto) };
    }
    crate::previa::anotar(pasadas.len() as u64, dibujos);
}

/// Un cómputo: sus despachos, con una barrera después de cada uno (lo que escribe uno lo puede
/// leer el siguiente; las barreras finas son el paso 6).
pub(crate) fn computo(cmd: Nat, ordenes: &[OrdenDeComputo], cuenta: &mut Cuenta) {
    let mut e = Estado::nuevo(cmd);
    for o in ordenes {
        match o {
            OrdenDeComputo::Pipeline(p) => {
                if !e.pipeline(p, true) {
                    cuenta.pipelines_sin_objeto += 1;
                }
            }
            OrdenDeComputo::BindGroup { indice, grupo, desplazamientos } => e.grupo(*indice, grupo, desplazamientos),
            OrdenDeComputo::Despachar([x, y, z]) => {
                if e.pipeline.is_none() {
                    cuenta.dibujos_salteados += 1;
                    continue;
                }
                e.preparar(2..3);
                unsafe {
                    ffi::dkp_dispatch(e.cmd, *x, *y, *z);
                    ffi::dkp_barrier(e.cmd, dk::DkInvalidateFlags_Image | dk::DkInvalidateFlags_Shader | dk::DkInvalidateFlags_L2Cache);
                }
                cuenta.despachos += 1;
            }
        }
    }
}
