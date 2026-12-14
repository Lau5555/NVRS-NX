//! La clave de un pipeline: lo que, si cambia, obliga a otro `DkPipeline` de deko3d.
//!
//! Direct3D 9 tiene el estado fijo repartido entre `SetRenderState`, el par de shaders, la
//! declaración de vértices (o el FVF) y el tipo de primitiva. Acá se junta en una clave chica y
//! comparable: dos dibujos con la misma clave comparten pipeline, y la 3.2b la usa de clave de su
//! caché. Los estados que se emiten por comando (viewport, scissor, texturas, constantes) no están
//! en la clave: van al `DkCmdBuf` en cada dibujo.
//!
//! Los números de `D3DRS_*` son los de `d3d9types.h`; los mismos que usan el modelo y los tests de
//! `d3d9-wgpu`.

use crate::render::estado::{Estado, Layout};

/// `D3DRS_ZENABLE`
pub const ZENABLE: u32 = 7;
/// `D3DRS_ZWRITEENABLE`
pub const ZWRITEENABLE: u32 = 14;
/// `D3DRS_ALPHATESTENABLE`
pub const ALPHATESTENABLE: u32 = 15;
/// `D3DRS_SRCBLEND`
pub const SRCBLEND: u32 = 19;
/// `D3DRS_DESTBLEND`
pub const DESTBLEND: u32 = 20;
/// `D3DRS_CULLMODE`
pub const CULLMODE: u32 = 22;
/// `D3DRS_SCISSORTESTENABLE`
pub const SCISSORTESTENABLE: u32 = 174;
/// `D3DRS_ZFUNC`
pub const ZFUNC: u32 = 23;
/// `D3DRS_ALPHAREF`
pub const ALPHAREF: u32 = 24;
/// `D3DRS_ALPHAFUNC`
pub const ALPHAFUNC: u32 = 25;
/// `D3DRS_ALPHABLENDENABLE`
pub const ALPHABLENDENABLE: u32 = 27;
/// `D3DRS_COLORWRITEENABLE`
pub const COLORWRITEENABLE: u32 = 168;
/// `D3DRS_BLENDOP`
pub const BLENDOP: u32 = 171;
/// `D3DRS_SEPARATEALPHABLENDENABLE`
pub const SEPARATEALPHABLENDENABLE: u32 = 206;
/// `D3DRS_SRCBLENDALPHA`
pub const SRCBLENDALPHA: u32 = 207;
/// `D3DRS_DESTBLENDALPHA`
pub const DESTBLENDALPHA: u32 = 208;

/// Los valores por omisión que Direct3D 9 da a los estados de arriba cuando el juego no los toca.
pub const OMISION: &[(u32, u32)] = &[
    (ZENABLE, 1),
    (ZWRITEENABLE, 1),
    (ALPHATESTENABLE, 0),
    (SRCBLEND, 2),
    (DESTBLEND, 1),
    (CULLMODE, 3),
    (ZFUNC, 4),
    (ALPHAREF, 0),
    (ALPHAFUNC, 8),
    (ALPHABLENDENABLE, 0),
    (COLORWRITEENABLE, 0xF),
    (BLENDOP, 1),
    (SEPARATEALPHABLENDENABLE, 0),
    (SRCBLENDALPHA, 2),
    (DESTBLENDALPHA, 1),
];

/// El estado fijo que arma un pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Clave {
    pub shader_vertex: u32,
    pub shader_pixel: u32,
    /// El FVF o la declaración en vigor, con [`Clave::layout_es_fvf`] diciendo cuál.
    pub layout: u32,
    pub layout_es_fvf: bool,
    pub cull: u32,
    pub z_enable: bool,
    pub z_write: bool,
    pub z_func: u32,
    pub alpha_blend: bool,
    pub src_blend: u32,
    pub dst_blend: u32,
    pub blend_op: u32,
    pub separate_alpha: bool,
    pub src_blend_alpha: u32,
    pub dst_blend_alpha: u32,
    pub color_write: u32,
    pub alpha_test: bool,
    pub primitiva: u32,
}

impl Default for Clave {
    /// La clave de un estado recién creado: los valores por omisión de Direct3D 9.
    fn default() -> Self {
        let mut e = Estado::default();
        e.poner_omisiones();
        clave(&e, 4)
    }
}

/// La clave del estado en vigor para un tipo de primitiva (`D3DPT_*`).
pub fn clave(estado: &Estado, primitiva: u32) -> Clave {
    let v = |rs: u32| estado.render(rs).unwrap_or_else(|| omision(rs));
    let (layout, layout_es_fvf) = match estado.layout {
        Layout::Ninguno => (0, false),
        Layout::Fvf(fvf) => (fvf, true),
        Layout::Declaracion(h) => (h, false),
    };
    Clave {
        shader_vertex: estado.shader_vertex,
        shader_pixel: estado.shader_pixel,
        layout,
        layout_es_fvf,
        cull: v(CULLMODE),
        z_enable: v(ZENABLE) != 0,
        z_write: v(ZWRITEENABLE) != 0,
        z_func: v(ZFUNC),
        alpha_blend: v(ALPHABLENDENABLE) != 0,
        src_blend: v(SRCBLEND),
        dst_blend: v(DESTBLEND),
        blend_op: v(BLENDOP),
        separate_alpha: v(SEPARATEALPHABLENDENABLE) != 0,
        src_blend_alpha: v(SRCBLENDALPHA),
        dst_blend_alpha: v(DESTBLENDALPHA),
        color_write: v(COLORWRITEENABLE),
        alpha_test: v(ALPHATESTENABLE) != 0,
        primitiva,
    }
}

/// El valor por omisión de un estado de [`OMISION`].
pub fn omision(rs: u32) -> u32 {
    OMISION
        .iter()
        .find(|(s, _)| *s == rs)
        .map(|(_, v)| *v)
        .unwrap_or(0)
}

/// El vertex shader del triángulo de la 3.2b: el mismo archivo que UAM compila en el build
/// (`shaders/triangulo.vert`), así el GLSL del repo y el `.dksh` del NRO no pueden separarse.
/// GLSL 450 sin uniforms: posición y color por vértice.
pub const SHADER_FIJO_VS: &str = include_str!("../../shaders/triangulo.vert");

/// El fragment shader del mismo pipeline, también el archivo que compila el build.
pub const SHADER_FIJO_PS: &str = include_str!("../../shaders/triangulo.frag");

/// El nombre del shader fijo en el log y en la caché.
pub const SHADER_FIJO: &str = "3.2-triangulo";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_omision_es_la_de_direct3d_9() {
        assert_eq!(omision(ZENABLE), 1);
        assert_eq!(omision(CULLMODE), 3, "D3DCULL_CCW");
        assert_eq!(omision(SRCBLEND), 2, "D3DBLEND_ONE");
        assert_eq!(omision(DESTBLEND), 1, "D3DBLEND_ZERO");
        assert_eq!(omision(ZFUNC), 4, "D3DCMP_LESSEQUAL");
        assert_eq!(omision(COLORWRITEENABLE), 0xF);
    }

    #[test]
    fn la_clave_por_omision_es_estable() {
        let a = Clave::default();
        let b = Clave::default();
        assert_eq!(a, b);
        assert!(a.z_enable && a.z_write && !a.alpha_blend && !a.alpha_test);
        assert_eq!(a.primitiva, 4);
        assert!(!a.layout_es_fvf);
        assert_eq!(a.layout, 0);
    }

    #[test]
    fn cambiar_el_estado_fijo_cambia_la_clave() {
        let mut e = Estado::default();
        e.poner_omisiones();
        let base = clave(&e, 4);

        e.poner_render(ALPHABLENDENABLE, 1);
        let con_blend = clave(&e, 4);
        assert_ne!(base, con_blend, "el blend cambia el pipeline");
        assert!(con_blend.alpha_blend);

        e.poner_render(SRCBLEND, 5); // D3DBLEND_SRCALPHA
        assert_ne!(con_blend, clave(&e, 4));

        // Volver a los valores de omisión devuelve la misma clave; dejar `SRCBLEND` fijado en 5 no
        // la devuelve, porque un estado fijado manda sobre la omisión.
        e.poner_render(ALPHABLENDENABLE, 0);
        assert_ne!(base, clave(&e, 4), "SRCBLEND sigue fijado en 5");
        e.poner_render(SRCBLEND, 2);
        assert_eq!(base, clave(&e, 4), "con las omisiones, la misma clave");
        assert_ne!(base, clave(&e, 5), "otra primitiva, otra clave");

        e.shader_pixel = 0x99;
        assert_ne!(base, clave(&e, 4), "otro pixel shader, otro pipeline");

        e.layout = Layout::Declaracion(0x1400);
        let c = clave(&e, 4);
        assert_eq!(c.layout, 0x1400);
        assert!(!c.layout_es_fvf);
    }
}
