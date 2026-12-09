//! Los recursos que el juego crea, descritos con lo que deko3d necesita para hacerlos.
//!
//! Acá no hay device: cada `Cmd::Create*` deja la descripción (tamaño, formato, uso, niveles,
//! tokens, elementos) y cada subida suma los bytes que le tocaron. La 3.2b convierte esa
//! descripción en `DkMemBlock`/`DkImage`/`DkShader`; si un comando pide algo imposible (subir más
//! allá del tamaño, subir un nivel que no existe), se cuenta en [`Objetos::rechazos`] y no se toca
//! nada, para que un comando raro del juego no desarme el frame.

use d3d9_stream::{Data, Handle};
use std::collections::HashMap;

/// Un `IDirect3DVertexBuffer9` (`index` false) o un `IDirect3DIndexBuffer9`.
#[derive(Clone, Debug)]
pub struct Buffer {
    pub index: bool,
    pub length: u32,
    pub usage: u32,
    /// El FVF del vértice o el formato del índice (`D3DFMT_INDEX16`/`INDEX32`).
    pub formato: u32,
    /// Los bytes que el juego subió hasta ahora (sin contar las subidas rechazadas).
    pub subido: u64,
}

/// Una `IDirect3DTexture9` (o un cubo, cuando `caras` es 6).
#[derive(Clone, Debug)]
pub struct Textura {
    pub ancho: u32,
    pub alto: u32,
    pub formato: u32,
    pub usage: u32,
    /// Las superficies de nivel, la mayor primero (las asas que el modelo nombró).
    pub niveles: Vec<Handle>,
    /// 1 para una textura, 6 para un cubo (`CreateCubeTexture` no está en el plan de la 3.2).
    pub caras: u32,
    /// Los bytes subidos, sumando todos los niveles.
    pub subido: u64,
}

/// Un `IDirect3DVertexShader9` (`pixel` false) o un `IDirect3DPixelShader9`, con su bytecode.
#[derive(Clone, Debug)]
pub struct Shader {
    pub pixel: bool,
    /// Los tokens de Direct3D 9 tal cual llegaron (el `sm` los lee en la 3.2c).
    pub tokens: Vec<u32>,
    /// La versión del bytecode: 0x0101, 0x0200, 0x0300… (los 16 bits altos del primer token).
    pub version: u16,
}

/// Un `IDirect3DVertexDeclaration9`: los `D3DVERTEXELEMENT9` (8 bytes cada uno).
#[derive(Clone, Debug)]
pub struct Declaracion {
    pub elementos: Vec<u8>,
}

impl Declaracion {
    /// Cuántos elementos tiene, sin contar el `D3DDECL_END` (0xFFFF en el stream).
    pub fn elementos_reales(&self) -> usize {
        self.elementos
            .chunks_exact(8)
            .take_while(|e| u16::from_le_bytes([e[0], e[1]]) != 0xFFFF)
            .count()
    }
}

/// Los totales del frame, para el informe.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cuentas {
    pub buffers: usize,
    pub texturas: usize,
    pub niveles: usize,
    pub shaders: usize,
    pub declaraciones: usize,
    pub bytes_buffers: u64,
    pub bytes_texturas: u64,
}

/// Bloque 3.2e: cuántos bytes se guardan, entre todos los buffers, para poder dibujar uno del juego.
/// Alcanza para el primer dibujo con sus vértices e índices y no deja el heap del juego sin aire.
pub const DATOS_MAX: u64 = 8 * 1024 * 1024;

/// Todo lo que el juego creó y todavía no destruyó.
#[derive(Default)]
pub struct Objetos {
    buffers: HashMap<Handle, Buffer>,
    texturas: HashMap<Handle, Textura>,
    /// Asa de nivel o superficie → (textura, índice del nivel).
    niveles: HashMap<Handle, (Handle, usize)>,
    shaders: HashMap<Handle, Shader>,
    declaraciones: HashMap<Handle, Declaracion>,
    /// Bloque 3.2e: los bytes que se guardaron de cada buffer, desde su comienzo. Sólo se guarda el
    /// prefijo contiguo: lo que necesita el dibujo elegido, no el buffer entero.
    datos: HashMap<Handle, Vec<u8>>,
    /// Cuánto suman esos bytes (el tope es [`DATOS_MAX`]).
    guardados: u64,
    /// Comandos que no se pudieron llevar a cabo (un nivel que no existe, una subida de más).
    pub rechazos: u64,
}

impl Objetos {
    pub fn crear_buffer(&mut self, h: Handle, index: bool, length: u32, usage: u32, formato: u32) {
        self.buffers.insert(
            h,
            Buffer {
                index,
                length,
                usage,
                formato,
                subido: 0,
            },
        );
    }

    pub fn crear_textura(
        &mut self,
        h: Handle,
        niveles: &[Handle],
        ancho: u32,
        alto: u32,
        usage: u32,
        formato: u32,
    ) {
        for (i, nivel) in niveles.iter().enumerate() {
            self.niveles.insert(*nivel, (h, i));
        }
        self.texturas.insert(
            h,
            Textura {
                ancho,
                alto,
                formato,
                usage,
                niveles: niveles.to_vec(),
                caras: 1,
                subido: 0,
            },
        );
    }

    pub fn crear_shader(&mut self, h: Handle, pixel: bool, tokens: &[u32]) {
        // La versión va en los 16 bits bajos del primer token (0xFFFE0200 es vs_2_0).
        let version = tokens.first().map(|t| (*t & 0xFFFF) as u16).unwrap_or(0);
        self.shaders.insert(
            h,
            Shader {
                pixel,
                tokens: tokens.to_vec(),
                version,
            },
        );
    }

    pub fn crear_declaracion(&mut self, h: Handle, elementos: &[u8]) {
        self.declaraciones.insert(
            h,
            Declaracion {
                elementos: elementos.to_vec(),
            },
        );
    }

    /// Una subida de vértices o índices: `data` desde `offset`. false si el buffer no existe o la
    /// subida se pasa del tamaño.
    pub fn subir_buffer(&mut self, h: Handle, offset: u32, data: &[u8]) -> bool {
        let Some(b) = self.buffers.get_mut(&h) else {
            self.rechazos += 1;
            return false;
        };
        if u64::from(offset) + data.len() as u64 > u64::from(b.length) {
            self.rechazos += 1;
            return false;
        }
        b.subido += data.len() as u64;

        // 3.2e: se guarda el comienzo contiguo del buffer. Un lock desde 0 (`D3DLOCK_DISCARD`)
        // reemplaza lo guardado; uno que sigue justo donde termina se agrega; cualquier otro se
        // descarta, así el prefijo nunca queda con un hueco.
        if offset == 0 {
            if let Some(viejo) = self.datos.get(&h) {
                self.guardados -= viejo.len() as u64;
            }
        }
        let libre = (DATOS_MAX - self.guardados) as usize;
        if libre == 0 {
            return true;
        }
        let guardado = self.datos.entry(h).or_default();
        if offset == 0 {
            guardado.clear();
        }
        if offset as usize == guardado.len() {
            let n = data.len().min(libre);
            guardado.extend_from_slice(&data[..n]);
            self.guardados += n as u64;
        }
        true
    }

    /// Bloque 3.2e: los bytes guardados de un buffer desde su comienzo (puede ser menos que lo que el
    /// juego subió). `None` si del buffer no se guardó nada.
    pub fn datos(&self, h: Handle) -> Option<&[u8]> {
        self.datos.get(&h).map(|v| v.as_slice())
    }

    /// La subida de un nivel de textura o de una superficie: `bytes` los que el juego escribió y
    /// `declarados` los que la fila por las filas dicen (para el informe de lo que se subió).
    pub fn subir_nivel(&mut self, nivel: Handle, declarados: u64, bytes: usize) -> bool {
        let Some((textura, _indice)) = self.niveles.get(&nivel).copied() else {
            self.rechazos += 1;
            return false;
        };
        let n = bytes.min(declarados as usize);
        if let Some(t) = self.texturas.get_mut(&textura) {
            t.subido += n as u64;
        }
        true
    }

    /// El objeto destruido; sus niveles dejan de estar.
    pub fn destruir(&mut self, h: Handle) {
        if let Some(t) = self.texturas.remove(&h) {
            for nivel in t.niveles {
                self.niveles.remove(&nivel);
            }
        }
        if let Some(datos) = self.datos.remove(&h) {
            self.guardados -= datos.len() as u64;
        }
        self.buffers.remove(&h);
        self.shaders.remove(&h);
        self.declaraciones.remove(&h);
        self.niveles.remove(&h);
    }

    pub fn buffer(&self, h: Handle) -> Option<&Buffer> {
        self.buffers.get(&h)
    }

    pub fn textura(&self, h: Handle) -> Option<&Textura> {
        self.texturas.get(&h)
    }

    pub fn shader(&self, h: Handle) -> Option<&Shader> {
        self.shaders.get(&h)
    }

    pub fn declaracion(&self, h: Handle) -> Option<&Declaracion> {
        self.declaraciones.get(&h)
    }

    /// De qué textura y nivel es un asa de nivel.
    pub fn nivel(&self, h: Handle) -> Option<(Handle, usize)> {
        self.niveles.get(&h).copied()
    }

    pub fn cuentas(&self) -> Cuentas {
        Cuentas {
            buffers: self.buffers.len(),
            texturas: self.texturas.len(),
            niveles: self.niveles.len(),
            shaders: self.shaders.len(),
            declaraciones: self.declaraciones.len(),
            bytes_buffers: self.buffers.values().map(|b| b.subido).sum(),
            bytes_texturas: self.texturas.values().map(|t| t.subido).sum(),
        }
    }

    pub fn vacio(&self) -> bool {
        self.buffers.is_empty()
            && self.texturas.is_empty()
            && self.shaders.is_empty()
            && self.declaraciones.is_empty()
    }
}

/// Los bytes de un `Data` (copia; en el camino directo puede venir leído a demanda).
pub fn bytes(data: &Data<'_>) -> Vec<u8> {
    match data {
        Data::Bytes(b) => b.to_vec(),
        Data::Read { len, read } => {
            let mut v = vec![0u8; *len as usize];
            read(0, &mut v);
            v
        }
    }
}

/// Los mismos bytes como palabras de 32 bits.
pub fn palabras(data: &Data<'_>) -> Vec<u32> {
    bytes(data)
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_buffer_cuenta_sus_subidas_y_rechaza_las_de_mas() {
        let mut o = Objetos::default();
        o.crear_buffer(1, false, 1024, 0, 0x112);
        assert!(o.subir_buffer(1, 0, &[1u8; 512]));
        assert!(o.subir_buffer(1, 512, &[2u8; 512]));
        assert!(!o.subir_buffer(1, 1024, &[0u8; 4]), "se pasa del tamaño");
        assert!(!o.subir_buffer(9, 0, &[0u8; 4]), "el buffer no existe");
        assert_eq!(o.rechazos, 2);
        let b = o.buffer(1).unwrap();
        assert_eq!(b.subido, 1024);
        assert_eq!(b.length, 1024);
        assert!(!b.index);
        // 3.2e: los bytes quedan guardados desde el comienzo, en orden.
        let datos = o.datos(1).expect("los bytes quedaron");
        assert_eq!(datos.len(), 1024);
        assert_eq!((datos[0], datos[1023]), (1, 2));
    }

    #[test]
    fn lo_guardado_es_el_prefijo_contiguo_y_se_descarta_lo_demas() {
        let mut o = Objetos::default();
        o.crear_buffer(1, false, 256, 0, 0x112);
        assert!(o.subir_buffer(1, 64, &[7u8; 64]), "no empieza en 0");
        assert_eq!(
            o.datos(1).map(|d| d.len()),
            Some(0),
            "un hueco no se guarda"
        );
        assert!(o.subir_buffer(1, 0, &[3u8; 128]));
        assert_eq!(o.datos(1).map(|d| d.len()), Some(128));
        assert!(o.subir_buffer(1, 128, &[4u8; 128]));
        assert_eq!(o.datos(1).map(|d| d.len()), Some(256));
        // Un lock desde 0 reemplaza el prefijo (lo que hace el juego con los buffers dinámicos).
        assert!(o.subir_buffer(1, 0, &[9u8; 16]));
        assert_eq!(o.datos(1), Some(&[9u8; 16][..]));
        o.destruir(1);
        assert_eq!(o.datos(1), None);
    }

    #[test]
    fn una_textura_mapea_sus_niveles() {
        let mut o = Objetos::default();
        o.crear_textura(0x100, &[0x101, 0x102], 256, 256, 0, 21);
        assert_eq!(o.nivel(0x101), Some((0x100, 0)));
        assert_eq!(o.nivel(0x102), Some((0x100, 1)));
        assert!(o.subir_nivel(0x101, 256 * 256 * 4, 256 * 256 * 4 - 16));
        assert!(!o.subir_nivel(0x200, 0, 16), "el nivel no existe");
        let t = o.textura(0x100).unwrap();
        assert_eq!(t.niveles.len(), 2);
        assert_eq!(t.subido, (256 * 256 * 4 - 16) as u64);
        o.destruir(0x100);
        assert!(o.nivel(0x101).is_none());
        assert!(o.vacio());
        assert_eq!(o.rechazos, 1);
    }

    #[test]
    fn un_shader_guarda_su_version() {
        let mut o = Objetos::default();
        // vs_2_0: 0xFFFE0200
        o.crear_shader(0x300, false, &[0xFFFE_0200, 0x0000_FFFF]);
        let s = o.shader(0x300).unwrap();
        assert_eq!(s.version, 0x0200);
        assert_eq!(s.tokens.len(), 2);
        assert!(!s.pixel);
    }

    #[test]
    fn una_declaracion_cuenta_sus_elementos_sin_el_fin() {
        let mut o = Objetos::default();
        let mut elementos = Vec::new();
        for (i, tipo) in [2u8, 5].iter().enumerate() {
            elementos.extend_from_slice(&0u16.to_le_bytes()); // stream
            elementos.extend_from_slice(&((i * 12) as u16).to_le_bytes()); // offset
            elementos.push(*tipo); // type
            elementos.push(0); // method
            elementos.push(0); // usage
            elementos.push(0); // usage index
        }
        elementos.extend_from_slice(&0xFFFFu16.to_le_bytes());
        elementos.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        o.crear_declaracion(0x400, &elementos);
        assert_eq!(o.declaracion(0x400).unwrap().elementos_reales(), 2);
    }

    #[test]
    fn los_payloads_leidos_a_demanda_se_copian() {
        let origen: Vec<u8> = (0u32..4).flat_map(|i| i.to_le_bytes()).collect();
        let leer = |offset: u32, into: &mut [u8]| {
            into.copy_from_slice(&origen[offset as usize..offset as usize + into.len()]);
        };
        let data = Data::Read {
            len: origen.len() as u32,
            read: &leer,
        };
        assert_eq!(palabras(&data), vec![0, 1, 2, 3]);
        assert_eq!(bytes(&data).len(), 16);
    }
}
