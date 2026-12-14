//! Los formatos de textura que el backend puede crear.
//!
//! Etapa 2b: el contador no crea texturas, así que cualquier formato de D3D9 se toma como posible
//! (D3DX no descarta ninguno); la tabla de deko3d entra con las texturas (etapa 3.4). El tipo es el
//! que `engine-platform/utils` consulta con `.is_some()`.

/// Un formato que deko3d puede crear (etapa 3.4 lo llena con la tabla real).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format;

/// El formato de D3D9 `format`, si deko3d lo puede crear.
pub fn format(_format: u32) -> Option<Format> {
    Some(Format)
}

/// Bloque 3.2d: el camino que tiene un formato de textura del juego. Son los que deko3d crea tal
/// cual, sin convertir en la CPU; el resto (16 bits, flotantes, otros DXT) todavía no tiene camino.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camino {
    /// `D3DFMT_A8B8G8R8` / `X8B8G8R8`: R,G,B,A en memoria (`DkImageFormat_RGBA8_Unorm`).
    Rgba8,
    /// `D3DFMT_A8R8G8B8` / `X8R8G8B8`: B,G,R,A en memoria (`DkImageFormat_BGRA8_Unorm`).
    Bgra8,
    /// `DXT1` (`DkImageFormat_RGBA_BC1`).
    Bc1,
    /// `DXT3` (`DkImageFormat_RGBA_BC2`).
    Bc2,
    /// `DXT5` (`DkImageFormat_RGBA_BC3`).
    Bc3,
}

impl Camino {
    /// El código que viaja a `present.c` (tiene que coincidir con `nvp_textura`).
    pub fn codigo(self) -> u32 {
        match self {
            Camino::Rgba8 => 0,
            Camino::Bgra8 => 1,
            Camino::Bc1 => 2,
            Camino::Bc2 => 3,
            Camino::Bc3 => 4,
        }
    }

    /// Si el formato guarda bloques de 4x4 píxeles (el alto de una subida viene en bloques).
    pub fn comprimido(self) -> bool {
        matches!(self, Camino::Bc1 | Camino::Bc2 | Camino::Bc3)
    }

    /// Los bytes de un bloque de 4x4: 8 en BC1, 16 en BC2/BC3.
    pub fn bytes_por_bloque(self) -> u32 {
        match self {
            Camino::Bc1 => 8,
            Camino::Bc2 | Camino::Bc3 => 16,
            Camino::Rgba8 | Camino::Bgra8 => 0,
        }
    }
}

/// Bloque 3.2d: el camino de un formato de textura, si deko3d lo puede crear tal cual.
pub fn camino(format: u32) -> Option<Camino> {
    // Los `D3DFMT_DXT*` son FourCC: 'D','X','T',n en little endian.
    const DXT1: u32 = u32::from_le_bytes(*b"DXT1");
    const DXT3: u32 = u32::from_le_bytes(*b"DXT3");
    const DXT5: u32 = u32::from_le_bytes(*b"DXT5");
    match format {
        // D3DFMT_A8R8G8B8 / X8R8G8B8: en memoria, B G R A.
        21 | 22 => Some(Camino::Bgra8),
        // D3DFMT_A8B8G8R8 / X8B8G8R8: en memoria, R G B A.
        32 | 33 => Some(Camino::Rgba8),
        DXT1 => Some(Camino::Bc1),
        DXT3 => Some(Camino::Bc2),
        DXT5 => Some(Camino::Bc3),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_formatos_del_stream_tienen_el_camino_que_deko3d_necesita() {
        assert_eq!(camino(21), Some(Camino::Bgra8));
        assert_eq!(camino(22), Some(Camino::Bgra8));
        assert_eq!(camino(32), Some(Camino::Rgba8));
        // Los FourCC tal cual llegaron en la consola.
        assert_eq!(camino(827_611_204), Some(Camino::Bc1), "DXT1");
        assert_eq!(camino(861_165_636), Some(Camino::Bc2), "DXT3");
        assert_eq!(camino(894_720_068), Some(Camino::Bc3), "DXT5");
        assert_eq!(camino(23), None, "R5G6B5 todavía no tiene camino");
        assert_eq!(Camino::Bc1.bytes_por_bloque(), 8);
        assert_eq!(Camino::Bc3.bytes_por_bloque(), 16);
    }
}
