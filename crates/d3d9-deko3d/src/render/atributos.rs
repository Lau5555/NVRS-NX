//! Bloque 3.2e: dónde están la posición y la UV dentro de cada vértice.
//!
//! El shader fijo de la 3.2b lee `a_pos` (hasta 3 floats) y `a_uv` (2) con el stride del stream. Para
//! dibujar lo del juego lo único que cambia es el offset de cada atributo y cuántos floats trae, que
//! salen del FVF o de la declaración de vértices en vigor. Se lee una vez, al elegir el dibujo, y no
//! por vértice.
//!
//! Los números son los de `d3d9types.h`; los mismos que usan el modelo y los tests de `d3d9-wgpu`.

use crate::render::objetos::Objetos;
use crate::render::pipeline::Clave;

/// `D3DDECLUSAGE_POSITION`
const USO_POSICION: u8 = 0;
/// `D3DDECLUSAGE_TEXCOORD`
const USO_TEXCOORD: u8 = 5;
/// `D3DDECLTYPE_FLOAT1`: los tipos se cuentan desde acá (FLOAT2 = 1, FLOAT3 = 2, FLOAT4 = 3).
const TIPO_FLOAT1: u8 = 0;

/// Lo que el shader fijo necesita de un vértice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atributos {
    pub pos_offset: u32,
    /// 2, 3 o 4: cuántos floats trae la posición (el shader lee hasta 3).
    pub pos_floats: u32,
    pub uv_offset: u32,
    /// 2, 3 o 4 (el shader lee 2).
    pub uv_floats: u32,
}

/// Los atributos que describe la clave de un dibujo: su FVF o su declaración.
pub fn de_clave(clave: &Clave, objetos: &Objetos) -> Option<Atributos> {
    if clave.layout == 0 {
        return None;
    }
    if clave.layout_es_fvf {
        de_fvf(clave.layout)
    } else {
        objetos.declaracion(clave.layout).and_then(de_declaracion)
    }
}

/// `D3DFVF_*`: la posición primero, después los pesos de mezcla, la normal, el tamaño de punto, los
/// colores y por último las coordenadas de textura (8 bytes cada una).
fn de_fvf(fvf: u32) -> Option<Atributos> {
    let (pos_floats, pesos) = match fvf & 0x00E {
        0x002 => (3, 0), // D3DFVF_XYZ
        0x004 => (4, 0), // D3DFVF_XYZRHW
        0x006 => (3, 1), // D3DFVF_XYZB1
        0x008 => (3, 2), // D3DFVF_XYZB2
        0x00A => (3, 3), // D3DFVF_XYZB3
        0x00C => (3, 4), // D3DFVF_XYZB4
        0x00E => (3, 5), // D3DFVF_XYZB5
        _ => return None,
    };
    // Sin coordenadas de textura el shader fijo no tiene qué muestrear.
    if (fvf & 0xF00) >> 8 == 0 {
        return None;
    }
    let mut uv_offset = pos_floats * 4 + pesos * 4;
    if fvf & 0x010 != 0 {
        uv_offset += 12; // D3DFVF_NORMAL
    }
    if fvf & 0x020 != 0 {
        uv_offset += 4; // D3DFVF_PSIZE
    }
    if fvf & 0x040 != 0 {
        uv_offset += 4; // D3DFVF_DIFFUSE
    }
    if fvf & 0x080 != 0 {
        uv_offset += 4; // D3DFVF_SPECULAR
    }
    Some(Atributos {
        pos_offset: 0,
        pos_floats,
        uv_offset,
        uv_floats: 2,
    })
}

/// `D3DVERTEXELEMENT9` (8 bytes cada uno): stream, offset, tipo, método, uso, índice de uso.
fn de_declaracion(declaracion: &crate::render::objetos::Declaracion) -> Option<Atributos> {
    let mut posicion = None;
    let mut uv = None;
    for e in declaracion.elementos.chunks_exact(8) {
        let stream = u16::from_le_bytes([e[0], e[1]]);
        let offset = u16::from_le_bytes([e[2], e[3]]) as u32;
        let tipo = e[4];
        let uso = e[6];
        let indice = e[7];
        // Sólo el stream 0: es el único que el dibujo ata.
        if stream != 0 || tipo > TIPO_FLOAT1 + 3 {
            continue;
        }
        let floats = u32::from(tipo - TIPO_FLOAT1) + 1;
        if uso == USO_POSICION && indice == 0 && posicion.is_none() {
            posicion = Some((offset, floats));
        } else if uso == USO_TEXCOORD && indice == 0 && uv.is_none() {
            uv = Some((offset, floats));
        }
    }
    let (pos_offset, pos_floats) = posicion?;
    let (uv_offset, uv_floats) = uv?;
    Some(Atributos {
        pos_offset,
        pos_floats,
        uv_offset,
        uv_floats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_fvf_dice_donde_esta_cada_cosa() {
        // XYZ | TEXCOUNT 1: 12 bytes de posición y la UV enseguida.
        assert_eq!(
            de_fvf(0x102),
            Some(Atributos {
                pos_offset: 0,
                pos_floats: 3,
                uv_offset: 12,
                uv_floats: 2
            })
        );
        // XYZ | DIFFUSE | TEXCOUNT 1: el color va antes de la UV.
        assert_eq!(de_fvf(0x142).map(|a| a.uv_offset), Some(16));
        // XYZB1 | NORMAL | TEXCOUNT 1: posición, un peso, normal, UV.
        assert_eq!(de_fvf(0x116).map(|a| a.uv_offset), Some(12 + 4 + 12));
        // XYZ | NORMAL | TEXCOUNT 1: la normal empuja la UV a 24.
        assert_eq!(de_fvf(0x112).map(|a| a.uv_offset), Some(24));
        // XYZRHW lleva w en el cuarto float.
        assert_eq!(
            de_fvf(0x104).map(|a| (a.pos_floats, a.uv_offset)),
            Some((4, 16))
        );
        // Sin coordenadas de textura, el shader fijo no puede dibujarlo.
        assert_eq!(de_fvf(0x042), None, "XYZ | DIFFUSE, sin TEXCOORD");
        assert_eq!(de_fvf(0x000), None, "sin posición");
    }

    #[test]
    fn una_declaracion_da_los_mismos_atributos() {
        let mut elementos = Vec::new();
        let mut elemento = |offset: u16, tipo: u8, uso: u8| {
            elementos.extend_from_slice(&0u16.to_le_bytes()); // stream
            elementos.extend_from_slice(&offset.to_le_bytes());
            elementos.push(tipo);
            elementos.push(0); // method
            elementos.push(uso);
            elementos.push(0); // usage index
        };
        elemento(0, 2, USO_POSICION); // FLOAT3
        elemento(12, 1, USO_TEXCOORD); // FLOAT2
        elementos.extend_from_slice(&0xFFFFu16.to_le_bytes());
        elementos.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let d = crate::render::objetos::Declaracion { elementos };
        assert_eq!(
            de_declaracion(&d),
            Some(Atributos {
                pos_offset: 0,
                pos_floats: 3,
                uv_offset: 12,
                uv_floats: 2
            })
        );

        // Sin TEXCOORD no hay con qué muestrear.
        let mut solos = d.elementos[..8].to_vec();
        solos.extend_from_slice(&0xFFFFu16.to_le_bytes());
        solos.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        assert_eq!(
            de_declaracion(&crate::render::objetos::Declaracion { elementos: solos }),
            None
        );
    }
}
