//! El estado que un chunk de paquetes deja, y el dibujo que pide cada `Draw`.
//!
//! Es el estado mínimo del que cuelga el pipeline: los `SetRenderState` que la [`Clave`] usa, el
//! par de shaders, la declaración o el FVF, los streams, los índices, las texturas por slot, las
//! constantes por registro y el viewport/scissor. Los estados de etapa y de sampler se guardan tal
//! cual llegan (los usa la 3.2b para armar los samplers); las palabras del puerto y los planos de
//! recorte se anotan y se dejan para después.
//!
//! Cada `Draw`/`DrawIndexed`/`DrawUp` deja un [`Dibujo`] con la clave del pipeline en ese momento y
//! los enlaces: es lo que la 3.2b ejecuta.

use crate::render::objetos::Objetos;
use crate::render::pipeline::{clave, Clave};
use d3d9_stream::native::{entries, BadPacket, Entry};
use d3d9_stream::{Handle, Rect};
use std::collections::HashMap;

/// Cuántos `D3DRS_*` hay (el mayor es `D3DRS_BLENDOPALPHA`).
pub const RS: usize = 256;
/// Los render targets que Direct3D 9 permite.
pub const RENDER_TARGETS: usize = 4;
/// Los slots de textura/sampler.
pub const SLOTS: usize = 8;
/// Los streams de vértices.
pub const STREAMS: usize = 16;

/// Un stream de vértices en vigor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fuente {
    pub handle: Handle,
    pub offset: u32,
    pub stride: u32,
}

/// La declaración de vértices en vigor: ninguna, un FVF o una declaración creada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Layout {
    /// Todavía no se fijó ninguna.
    #[default]
    Ninguno,
    /// `SetFVF`: el código que Direct3D 9 llama FVF.
    Fvf(u32),
    /// `SetVertexDeclaration`: el asa de la declaración.
    Declaracion(Handle),
}

/// Un registro de constantes, como el juego lo mandó.
#[derive(Clone, Debug)]
struct Rango {
    kind: u8,
    start: u32,
    por_registro: u32,
    datos: Vec<u32>,
}

/// Un dibujo con el estado que lo acompaña (lo que la 3.2b ejecuta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dibujo {
    /// `D3DPT_*`: 1 puntos, 2 líneas, 4 triángulos, 5 tira, 6 abanico.
    pub primitiva: u32,
    /// El primer índice o vértice.
    pub start: u32,
    /// Cuántos índices o vértices.
    pub count: u32,
    /// Los vértices del rango (`DrawIndexed` lo dice; en los demás, `count`).
    pub vertices: u32,
    pub indexado: bool,
    /// El stride del stream 0 (el que usa el pipeline fijo).
    pub stride: u32,
    /// Bloque 3.2e: el stream 0 en vigor (asa, offset y stride) y, en los indexados, el buffer de
    /// índices y el desplazamiento de vértices que pide el dibujo.
    pub stream: Option<Fuente>,
    pub indices: Option<Handle>,
    pub base_vertex: i32,
    /// Bloque 3.2f: el viewport en vigor (`[x, y, ancho, alto, minz, maxz]`, los dos planos como
    /// bits de `f32`) y el scissor en `[x, y, ancho, alto]` con su test (bloque 19: el `RECT` del
    /// juego ya restado). Van por dibujo: cada uno puede tener los suyos.
    pub viewport: [u32; 6],
    pub scissor: Rect,
    pub scissor_test: bool,
    pub clave: Clave,
    pub texturas: [Handle; SLOTS],
    pub shader_vertex: Handle,
    pub shader_pixel: Handle,
    /// Bloque 23: los registros de constantes de vértice (`SetVertexShaderConstantF`, kind 0) `c0`
    /// a `c15` que el juego tenía puestos al llegar el `Draw`, tal como los mandó. Es lo que se
    /// vuelca en el log del primer lote con geometría: si el `SetTransform` no llega, la matriz
    /// ortográfica de la UI tiene que estar en alguno de estos registros.
    pub constantes: [Option<[u32; 4]>; 16],
}

/// El estado del dibujo.
#[derive(Clone, Debug)]
pub struct Estado {
    render: [u32; RS],
    /// Qué `D3DRS_*` fijó el juego (los demás valen su omisión de Direct3D 9).
    tocados: [u64; RS / 64],
    stage: HashMap<u32, u32>,
    sampler: HashMap<u32, u32>,
    pub texturas: [Handle; SLOTS],
    pub shader_vertex: Handle,
    pub shader_pixel: Handle,
    pub layout: Layout,
    pub streams: [Option<Fuente>; STREAMS],
    pub indices: Option<Handle>,
    constantes: Vec<Rango>,
    pub viewport: [u32; 6],
    pub scissor: Rect,
    pub render_targets: [Handle; RENDER_TARGETS],
    pub depth_stencil: Option<Handle>,
    /// Bloque 19: las primeras apariciones del `Clear` del juego dentro de un paquete, tal como
    /// llegan (flags, si trae rectángulos y el color crudo). Dice si el clear llegó al plan o no;
    /// `compat` las escribe una vez por corrida.
    pub clears: Vec<String>,
}

impl Default for Estado {
    fn default() -> Self {
        let mut e = Estado {
            render: [0; RS],
            tocados: [0; RS / 64],
            stage: HashMap::new(),
            sampler: HashMap::new(),
            texturas: [0; SLOTS],
            shader_vertex: 0,
            shader_pixel: 0,
            layout: Layout::Ninguno,
            streams: [None; STREAMS],
            indices: None,
            constantes: Vec::new(),
            viewport: [0; 6],
            scissor: [0, 0, 0, 0],
            render_targets: [0; RENDER_TARGETS],
            depth_stencil: None,
            clears: Vec::new(),
        };
        e.poner_omisiones();
        e
    }
}

impl Estado {
    /// Los valores con los que Direct3D 9 crea un device.
    pub fn poner_omisiones(&mut self) {
        for (rs, valor) in crate::render::pipeline::OMISION {
            self.poner_render(*rs, *valor);
        }
    }

    pub fn poner_render(&mut self, rs: u32, valor: u32) {
        if (rs as usize) < RS {
            self.render[rs as usize] = valor;
            self.tocados[rs as usize / 64] |= 1 << (rs % 64);
        }
    }

    /// El valor en vigor: `None` si el juego nunca lo fijó (vale la omisión).
    pub fn render(&self, rs: u32) -> Option<u32> {
        if (rs as usize) < RS && self.tocados[rs as usize / 64] & (1 << (rs % 64)) != 0 {
            Some(self.render[rs as usize])
        } else {
            None
        }
    }

    /// El valor de un estado de etapa (`stage << 16 | kind`).
    pub fn stage(&self, stage: u32, kind: u32) -> Option<u32> {
        self.stage.get(&(stage << 16 | kind)).copied()
    }

    /// El valor de un estado de sampler (`slot << 16 | kind`).
    pub fn sampler(&self, slot: u32, kind: u32) -> Option<u32> {
        self.sampler.get(&(slot << 16 | kind)).copied()
    }

    /// El registro `registro` de las constantes de `kind` (4 palabras, 1 en las booleanas).
    pub fn constante(&self, kind: u8, registro: u32) -> Option<&[u32]> {
        self.constantes.iter().rev().find_map(|r| {
            if r.kind != kind || registro < r.start {
                return None;
            }
            let i = (registro - r.start) as usize;
            let desde = i * r.por_registro as usize;
            let hasta = desde + r.por_registro as usize;
            r.datos.get(desde..hasta)
        })
    }

    /// Lee un chunk entero. Un chunk roto deja lo leído hasta ahí y devuelve el error.
    ///
    /// Bloque 18: `clear` recibe el fondo del frame cuando el paquete trae un `Clear` de
    /// `D3DCLEAR_TARGET`; desde el bloque 22 también los que vienen con rectángulos, y el que cubre
    /// el viewport entero gana al parcial.
    pub fn aplicar(
        &mut self,
        chunk: &[u8],
        objetos: &Objetos,
        dibujos: &mut Vec<Dibujo>,
        clear: &mut Option<crate::render::Fondo>,
    ) -> Result<(), BadPacket> {
        for entrada in entries(chunk) {
            let entrada = entrada?;
            self.aplicar_entrada(entrada, objetos, dibujos, clear);
        }
        Ok(())
    }

    fn aplicar_entrada(
        &mut self,
        entrada: Entry<'_>,
        objetos: &Objetos,
        dibujos: &mut Vec<Dibujo>,
        clear: &mut Option<crate::render::Fondo>,
    ) {
        match entrada {
            Entry::RenderStates(pares) => {
                for [rs, valor] in pares.groups::<2>() {
                    self.poner_render(rs, valor);
                }
            }
            Entry::StageStates(pares) => {
                for [clave, valor] in pares.groups::<2>() {
                    self.stage.insert(clave, valor);
                }
            }
            Entry::SamplerStates(pares) => {
                for [clave, valor] in pares.groups::<2>() {
                    self.sampler.insert(clave, valor);
                }
            }
            Entry::Textures(pares) => {
                for [slot, textura] in pares.groups::<2>() {
                    if let Some(t) = self.texturas.get_mut(slot as usize) {
                        *t = textura;
                    }
                }
            }
            Entry::Shader { pixel, shader } => {
                if pixel {
                    self.shader_pixel = shader;
                } else {
                    self.shader_vertex = shader;
                }
            }
            Entry::Layout { fvf, word } => {
                self.layout = if fvf {
                    Layout::Fvf(word)
                } else {
                    Layout::Declaracion(word)
                };
            }
            Entry::Streams(cuatro) => {
                for [stream, handle, offset, stride] in cuatro.groups::<4>() {
                    if let Some(s) = self.streams.get_mut(stream as usize) {
                        *s = Some(Fuente {
                            handle,
                            offset,
                            stride,
                        });
                    }
                }
            }
            Entry::Indices(buffer) => self.indices = Some(buffer),
            Entry::Constants {
                kind,
                start,
                count,
                data,
            } => {
                if count == 0 || data.is_empty() {
                    return;
                }
                let palabras: Vec<u32> = data
                    .chunks_exact(4)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                let por_registro = (palabras.len() / count as usize).max(1) as u32;
                self.constantes.push(Rango {
                    kind,
                    start,
                    por_registro,
                    datos: palabras,
                });
            }
            Entry::Viewport(v) => self.viewport = v,
            Entry::Scissor(r) => self.scissor = r,
            Entry::Draw { kind, start, count } => {
                // Bloque 20: `count` son primitivas; el dibujo guarda índices/vértices.
                let n = vertices_de(kind, count);
                dibujos.push(self.dibujo(kind, start, n, n, self.indices.is_some()))
            }
            Entry::DrawIndexed {
                kind,
                base_vertex,
                min_index,
                vertices,
                start_index,
                count,
            } => {
                // `min_index` no hace falta: el rango de índices que se dibuja ya viene en
                // `start_index`/`count`, y `base_vertex` viaja al dibujo (lo suma la GPU).
                let _ = min_index;
                // Bloque 20: `count` son primitivas; `vertices` es el rango de vértices que declara
                // el juego y se guarda tal cual.
                let n = vertices_de(kind, count);
                let mut d = self.dibujo(kind, start_index, n, vertices, true);
                d.base_vertex = base_vertex;
                dibujos.push(d);
            }
            Entry::DrawUp {
                kind,
                count,
                stride,
                vertices,
            } => {
                let _ = vertices.len();
                // Bloque 20: `count` son primitivas también acá.
                let n = vertices_de(kind, count);
                let mut d = self.dibujo(kind, 0, n, n, false);
                d.stride = stride;
                dibujos.push(d);
            }
            Entry::Target { index, surface } => {
                if let Some(t) = self.render_targets.get_mut(index as usize) {
                    *t = surface;
                }
            }
            Entry::DepthStencil(surface) => self.depth_stencil = Some(surface),
            Entry::Clear {
                flags,
                colour,
                rects,
                ..
            } => {
                // Bloque 18: dentro de una sección nativa el `Clear` del juego viaja acá
                // (`d3d9device::native::clear`), no como `Cmd::Clear`. `D3DCLEAR_TARGET` limpia el
                // color; desde el bloque 22, también cuando viene por rectángulos.
                // Bloque 19: las primeras tres apariciones se anotan tal cual llegan, para saber si
                // el clear del juego entra al plan (la 0.18 sólo mostró el gradiente). Bloque 22: la
                // línea dice cuántos rectángulos trae y las coordenadas de cada uno.
                let palabras = rects.map(|r| (0..r.len()).map(|i| r.get(i)).collect::<Vec<u32>>());
                if self.clears.len() < 3 {
                    let mut linea = format!("clear del paquete: flags 0x{flags:x}, rectángulos ");
                    match &palabras {
                        None => linea.push_str("no"),
                        Some(r) => {
                            let n = r.len() / 4;
                            linea.push_str(&n.to_string());
                            // Hasta 64 rectángulos en la línea, para que el log no crezca sin fin.
                            for rect in r.chunks_exact(4).take(64) {
                                linea.push_str(&format!(
                                    " ({}, {}, {}, {})",
                                    rect[0], rect[1], rect[2], rect[3]
                                ));
                            }
                            if n > 64 {
                                linea.push_str(&format!(" … y {} más", n - 64));
                            }
                        }
                    }
                    linea.push_str(&format!(", color 0x{colour:08x}"));
                    self.clears.push(linea);
                }
                crate::render::anotar_clear(
                    clear,
                    flags,
                    colour,
                    palabras.as_deref(),
                    self.viewport,
                );
            }
            Entry::StretchRect { .. }
            | Entry::QueryIssue { .. }
            | Entry::ClipPlane { .. }
            | Entry::Words { .. } => {
                // La 3.2b: los planos/`StretchRect`/queries llegan con el mundo (etapa 4). Nada de
                // esto cambia el pipeline.
            }
        }
        let _ = objetos;
    }

    fn dibujo(
        &self,
        primitiva: u32,
        start: u32,
        count: u32,
        vertices: u32,
        indexado: bool,
    ) -> Dibujo {
        Dibujo {
            primitiva,
            start,
            count,
            vertices,
            indexado,
            stride: self.streams[0].map(|s| s.stride).unwrap_or(0),
            stream: self.streams[0],
            indices: self.indices,
            base_vertex: 0,
            viewport: self.viewport,
            // Bloque 19: el `RECT` del juego (`left, top, right, bottom`) queda crudo en el estado;
            // acá pasa a x/y/ancho/alto, que es lo que esperan el log y `present.c`.
            scissor: [
                self.scissor[0],
                self.scissor[1],
                self.scissor[2].saturating_sub(self.scissor[0]),
                self.scissor[3].saturating_sub(self.scissor[1]),
            ],
            scissor_test: self
                .render(crate::render::pipeline::SCISSORTESTENABLE)
                .unwrap_or(0)
                != 0,
            clave: clave(self, primitiva),
            texturas: self.texturas,
            shader_vertex: self.shader_vertex,
            shader_pixel: self.shader_pixel,
            // Bloque 23: el kind 0 son las constantes de vértice en floats (los demás son de
            // píxel, booleanas o enteras), a 4 palabras por registro.
            constantes: std::array::from_fn(|r| {
                self.constante(0, r as u32)
                    .and_then(|palabras| palabras.try_into().ok())
            }),
        }
    }
}

/// Bloque 20: el `count` de un dibujo es la cuenta de **primitivas** de Direct3D 9
/// (`PrimitiveCount`), no de índices o vértices. Devuelve los índices/vértices que ocupa esa cuenta
/// según el tipo (`D3DPT_*`: 1 puntos, 2 líneas, 3 tira de líneas, 4 triángulos, 5 tira, 6 abanico).
/// Una tira o un abanico sin primitivas no ocupa ningún vértice, y un tipo fuera de Direct3D 9
/// tampoco.
pub fn vertices_de(kind: u32, primitivas: u32) -> u32 {
    match kind {
        1 => primitivas,
        2 => primitivas.saturating_mul(2),
        3 => {
            if primitivas == 0 {
                0
            } else {
                primitivas.saturating_add(1)
            }
        }
        4 => primitivas.saturating_mul(3),
        5 | 6 => {
            if primitivas == 0 {
                0
            } else {
                primitivas.saturating_add(2)
            }
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::pipeline::{ALPHABLENDENABLE, SRCBLEND, ZENABLE};

    fn estado() -> Estado {
        Estado::default()
    }

    #[test]
    fn arranca_con_las_omisiones_de_direct3d_9() {
        let e = estado();
        assert_eq!(e.render(ZENABLE), Some(1));
        assert_eq!(e.render(ALPHABLENDENABLE), Some(0));
        assert_eq!(e.layout, Layout::Ninguno);
        assert!(e.indices.is_none());
        assert_eq!(e.constante(0, 0), None);
    }

    #[test]
    fn un_estado_que_el_juego_no_toca_vale_su_omision() {
        let mut e = estado();
        // El juego nunca fijó ALPHABLENDENABLE: `render` lo dice, y la clave usa 0.
        let mut crudo = Estado::default();
        crudo.tocados = [0; RS / 64];
        crudo.poner_render(ZENABLE, 1);
        assert_eq!(crudo.render(ALPHABLENDENABLE), None);
        assert_eq!(clave(&crudo, 4).alpha_blend, false);
        e.poner_render(SRCBLEND, 5);
        assert_eq!(e.render(SRCBLEND), Some(5));
    }

    #[test]
    fn las_constantes_se_leen_por_registro_y_la_ultima_gana() {
        let mut e = estado();
        let mut dibujos = Vec::new();
        let objetos = Objetos::default();
        let mut r = d3d9_stream::native::Recorder::new();
        let a: Vec<u8> = (0u32..16).flat_map(|i| i.to_le_bytes()).collect();
        r.set_constants(0, 0, 4, &a);
        let b: Vec<u8> = (100u32..104).flat_map(|i| i.to_le_bytes()).collect();
        r.set_constants(0, 1, 1, &b);
        let chunk = r.packets().to_vec();
        let mut clear = None;
        e.aplicar(&chunk, &objetos, &mut dibujos, &mut clear)
            .unwrap();
        assert_eq!(e.constante(0, 0), Some(&[0, 1, 2, 3][..]));
        assert_eq!(e.constante(0, 1), Some(&[100, 101, 102, 103][..]));
        assert_eq!(e.constante(0, 3), Some(&[12, 13, 14, 15][..]));
    }

    #[test]
    fn el_dibujo_se_lleva_las_constantes_de_vertice_c0_a_c15() {
        // Bloque 23: si el `SetTransform` no llega, la matriz ortográfica de la UI tiene que estar
        // en alguno de estos registros; el dibujo se los lleva tal como los puso el juego.
        let mut e = estado();
        let mut dibujos = Vec::new();
        let objetos = Objetos::default();
        let mut r = d3d9_stream::native::Recorder::new();
        let mut cuatro: Vec<u8> = 0.0015625f32.to_bits().to_le_bytes().to_vec();
        cuatro.extend_from_slice(&[0u8; 12]);
        r.set_constants(0, 0, 1, &cuatro);
        r.draw(4, 0, 1);
        let chunk = r.packets().to_vec();
        e.aplicar(&chunk, &objetos, &mut dibujos, &mut None)
            .unwrap();
        assert_eq!(dibujos.len(), 1);
        assert_eq!(
            dibujos[0].constantes[0].map(|w| f32::from_bits(w[0])),
            Some(0.0015625)
        );
        assert_eq!(dibujos[0].constantes[1], None, "c1 no llegó");
        assert_eq!(dibujos[0].constantes[15], None);
    }

    #[test]
    fn un_chunk_con_un_comando_desconocido_corta_ahi() {
        let mut e = estado();
        let mut dibujos = Vec::new();
        let objetos = Objetos::default();
        // Primera palabra: kind 0xFF, no es ningún entry.
        let roto = [0xFFu8, 0, 0, 0, 1, 0, 0, 0];
        assert!(e.aplicar(&roto, &objetos, &mut dibujos, &mut None).is_err());
        assert!(dibujos.is_empty());
    }
}
