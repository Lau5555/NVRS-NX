//! Paso 3: lo que la cola escribe en la GPU (`write_buffer`, `write_texture` y el cero de los
//! buffers nuevos) y las regiones de copia de las texturas.
//!
//! Como en wgpu-core, lo escrito por la cola queda pendiente y se ejecuta al principio del próximo
//! envío, antes de sus listas: así una escritura no pisa lo que la GPU todavía está leyendo de un
//! frame anterior. Los bytes van a **un** intermedio por envío (memoria sin caché de GPU), que se
//! libera cuando la GPU termina ese envío. Si lo pendiente pasa de [`TOPE`] (la carga sube muchas
//! texturas sin enviar nada), se envía solo, para no juntar cientos de MB.

use std::sync::{Arc, Mutex};

use crate::grabacion::CopiaDeTextura;
use crate::objetos::BufferDk;

/// Bytes pendientes que fuerzan un envío de las escrituras solas.
const TOPE: usize = 32 << 20;

/// Alineación de cada escritura dentro del intermedio (la de filas de copia de wgpu).
const ALINEACION: usize = 256;

#[derive(Debug)]
pub(crate) enum Escritura {
    /// wgpu promete buffers en cero; los que la CPU no escribe al crearse se limpian en la GPU.
    Cero { buffer: Arc<BufferDk> },
    Buffer { buffer: Arc<BufferDk>, desde: u64, datos: Vec<u8> },
    /// `datos` ya viene con filas de `fila` bytes y `filas` filas (de bloques) por capa.
    Textura { destino: CopiaDeTextura, fila: u32, filas: u32, tam: wgpu::Extent3d, datos: Vec<u8> },
}

impl Escritura {
    fn bytes(&self) -> usize {
        match self {
            Escritura::Cero { .. } => 0,
            Escritura::Buffer { datos, .. } | Escritura::Textura { datos, .. } => datos.len(),
        }
    }
}

static PENDIENTES: Mutex<(Vec<Escritura>, usize)> = Mutex::new((Vec::new(), 0));

/// Anota `e` para el próximo envío. Devuelve `true` si lo pendiente pasó el tope (el que llama
/// tiene que enviar, sin candados tomados).
pub(crate) fn anotar(e: Escritura) -> bool {
    let mut p = PENDIENTES.lock().unwrap();
    p.1 += alinear(e.bytes(), ALINEACION);
    p.0.push(e);
    p.1 > TOPE
}

/// Lo pendiente, para grabarlo al principio de un envío.
pub(crate) fn tomar() -> Vec<Escritura> {
    let mut p = PENDIENTES.lock().unwrap();
    p.1 = 0;
    std::mem::take(&mut p.0)
}

pub(crate) fn alinear(n: usize, a: usize) -> usize {
    n.div_ceil(a) * a
}

/// Arma la escritura de un `write_texture`: reacomoda las filas del juego a filas alineadas.
/// `None` si los datos no alcanzan o el formato no tiene tamaño de bloque copiable.
pub(crate) fn textura(destino: CopiaDeTextura, data: &[u8], layout: wgpu::TexelCopyBufferLayout, tam: wgpu::Extent3d) -> Option<Escritura> {
    let f = destino.textura.formato;
    let (bw, bh) = f.block_dimensions();
    let bloque = f.block_copy_size(Some(destino.aspecto)).or_else(|| f.block_copy_size(None))? as usize;
    let (cols, filas, capas) = (tam.width.div_ceil(bw) as usize, tam.height.div_ceil(bh) as usize, tam.depth_or_array_layers as usize);
    let util = cols * bloque;
    let fila = alinear(util, ALINEACION);
    let src_fila = layout.bytes_per_row.map_or(util, |r| r as usize);
    let src_filas = layout.rows_per_image.map_or(filas, |r| r as usize);
    if src_fila < util || src_filas < filas {
        return None;
    }
    let mut datos = vec![0u8; fila * filas * capas];
    for c in 0..capas {
        for r in 0..filas {
            let s = layout.offset as usize + (c * src_filas + r) * src_fila;
            let d = (c * filas + r) * fila;
            datos[d..d + util].copy_from_slice(data.get(s..s + util)?);
        }
    }
    Some(Escritura::Textura { destino, fila: fila as u32, filas: filas as u32, tam, datos })
}

/// La región de una copia de textura en los términos de deko3d: capas (o rebanadas 3D) son
/// profundidad, y el tamaño va en texels enteros de bloque (el «tamaño físico» de wgpu-core).
pub(crate) fn region(c: &CopiaDeTextura, tam: wgpu::Extent3d) -> crate::ffi::Region {
    let (bw, bh) = c.textura.formato.block_dimensions();
    crate::ffi::Region {
        mip: c.mip,
        x: c.origen.x,
        y: c.origen.y,
        z: c.origen.z,
        width: tam.width.div_ceil(bw) * bw,
        height: tam.height.div_ceil(bh) * bh,
        depth: tam.depth_or_array_layers,
    }
}

/// Los pasos de fila y de capa del lado del buffer, en bytes (0: apretado). `rows_per_image` ya
/// cuenta filas de bloques.
pub(crate) fn pasos(d: &wgpu::TexelCopyBufferLayout) -> (u32, u32) {
    let fila = d.bytes_per_row.unwrap_or(0);
    (fila, d.rows_per_image.map_or(0, |r| r * fila))
}

/// Graba `esc` en `cmd`: primero los ceros, una barrera, y después las copias desde un intermedio
/// nuevo. Devuelve el intermedio, que se libera cuando la GPU termine este envío.
#[cfg(target_os = "horizon")]
pub(crate) fn grabar(cmd: crate::nativo::Nat, esc: &[Escritura], cuenta: &mut crate::ejecutar::Cuenta) -> Option<crate::nativo::Basura> {
    use crate::ffi;
    use crate::nativo::{self, Basura};
    let c = nativo::ptr(cmd);
    let mut ceros = false;
    for e in esc {
        if let Escritura::Cero { buffer } = e {
            if buffer.direccion != 0 {
                unsafe { ffi::dkp_clear_buffer(c, buffer.direccion, alinear(buffer.tam as usize, 4) as u64) };
                ceros = true;
            }
        }
    }
    if ceros {
        unsafe { ffi::dkp_barrier(c, crate::dk::DkInvalidateFlags_L2Cache) };
    }
    let total: usize = esc.iter().map(|e| alinear(e.bytes(), ALINEACION)).sum();
    if total == 0 {
        return None;
    }
    let Some((inter, gpu, cpu)) = nativo::buffer(total as u64, true) else {
        crate::objetos::sin_soporte_pub("intermedio de las escrituras de la cola (sin memoria)");
        return None;
    };
    let mut off = 0usize;
    for e in esc {
        let n = e.bytes();
        match e {
            Escritura::Cero { .. } => continue,
            Escritura::Buffer { buffer, desde, datos } => {
                unsafe { std::ptr::copy_nonoverlapping(datos.as_ptr(), (cpu + off) as *mut u8, n) };
                if buffer.direccion != 0 && n != 0 {
                    unsafe { ffi::dkp_copy_buffer(c, gpu + off as u64, buffer.direccion + desde, n as u64) };
                }
            }
            Escritura::Textura { destino, fila, filas, tam, datos } => {
                unsafe { std::ptr::copy_nonoverlapping(datos.as_ptr(), (cpu + off) as *mut u8, n) };
                let nat = destino.textura.nativa;
                if nat != 0 {
                    let r = region(destino, *tam);
                    unsafe { ffi::dkp_copy_buffer_image(c, true, gpu + off as u64, *fila, fila * filas, nativo::ptr(nat), &r) };
                }
            }
        }
        cuenta.escrituras += 1;
        cuenta.bytes += n as u64;
        off += alinear(n, ALINEACION);
    }
    Some(Basura::Buffer(inter))
}
