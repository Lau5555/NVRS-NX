//! b222: la pasada previa de profundidad (`NVSW_PREVIA_Z=1`; apagada de fábrica). Antes de una tanda de
//! pasadas seguidas sobre los mismos adjuntos se dibuja la profundidad de sus dibujos opacos, con el
//! mismo programa de vértices y sin fragmento: la GPU descarta después lo tapado antes de
//! sombrearlo. La idea es de celosia-nx (v52); el código es propio.
//!
//! La imagen no cambia porque sólo van dibujos sin `discard`, sin mezcla, que escriben todos los
//! canales, con comparación menor o igual y sin stencil ni desplazamiento de profundidad: lo que
//! dibujos anteriores dejarían detrás de ellos lo iban a tapar igual. La tanda se corta en el primer
//! dibujo para el que la profundidad ya completa sí cambia el resultado ([`Clase::Corta`]).

use crate::objetos::PipelineDk;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Clase {
    /// Se dibuja sólo en su lugar.
    #[default]
    Nada,
    /// Su profundidad puede ir adelante.
    Va,
    /// Depende de la profundidad que haya al dibujarlo: nada de lo que sigue va adelante.
    Corta,
}

/// 0 apagada; 1 los dibujos que escriben los cuatro canales; 2 también los que sólo escriben RGB.
fn modo() -> u8 {
    static V: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *V.get_or_init(|| match std::env::var("NVSW_PREVIA_Z").as_deref().map(str::trim) {
        Ok("1") => 1,
        Ok("2") => 2,
        _ => 0,
    })
}

pub(crate) fn clase(p: &PipelineDk) -> Clase {
    use wgpu::CompareFunction as C;
    if modo() == 0 {
        return Clase::Nada;
    }
    let Some(ds) = &p.profundidad else {
        return Clase::Nada;
    };
    let compara = ds.depth_compare.unwrap_or(C::Always);
    let escribe = ds.depth_write_enabled.unwrap_or(false);
    if ds.stencil.is_enabled()
        || matches!(compara, C::Greater | C::GreaterEqual | C::NotEqual)
        || (escribe && !matches!(compara, C::Less | C::LessEqual))
        // El conteo de oclusión: cuenta las muestras que pasan en ese momento.
        || p.destinos.iter().skip(1).any(Option::is_some)
    {
        return Clase::Corta;
    }
    let (Some(f), Some(Some(destino))) = (&p.fragmento, p.destinos.first()) else {
        return Clase::Nada;
    };
    let canales = if modo() == 2 { wgpu::ColorWrites::COLOR } else { wgpu::ColorWrites::ALL };
    let va = escribe
        && compara == C::LessEqual
        && !ds.bias.is_enabled()
        && p.multimuestreo.count == 1
        && destino.blend.is_none()
        && destino.write_mask.contains(canales)
        && p.disposicion.as_ref().is_none_or(|d| d.inmediatos == 0)
        && !f.modulo.wgsl.contains("discard")
        // Con la prueba de alfa de la GPU recorta igual que con `discard`, y el fragmento vacío no.
        && p.alfa.is_none()
        && !f.modulo.wgsl.contains("frag_depth");
    if va { Clase::Va } else { Clase::Nada }
}

/// Las pasadas del principio de `lista` que comparten adjuntos y se siguen sin limpiar nada (vacío si
/// está apagada o la primera no tiene color y profundidad).
#[cfg(target_os = "horizon")]
pub(crate) fn grupo(lista: &[crate::grabacion::Comando]) -> &[crate::grabacion::Comando] {
    use crate::grabacion::{Comando, Pasada};
    use wgpu::LoadOp::Load;
    if modo() == 0 {
        return &[];
    }
    fn adjuntos(p: &Pasada) -> Option<(usize, usize)> {
        let [Some(c)] = p.colores.as_slice() else {
            return None;
        };
        Some((c.vista.nativa, p.profundidad.as_ref()?.vista.nativa))
    }
    let Some(Comando::Pasada(primera)) = lista.first() else {
        return &[];
    };
    let Some(de) = adjuntos(primera) else {
        return &[];
    };
    let n = lista[1..]
        .iter()
        .take_while(|c| {
            let Comando::Pasada(p) = c else {
                return false;
            };
            adjuntos(p) == Some(de)
                && p.colores.iter().flatten().all(|c| matches!(c.ops.load, Load))
                && p.profundidad.as_ref().is_some_and(|d| {
                    d.profundidad.as_ref().is_none_or(|o| matches!(o.load, Load))
                        && d.stencil.as_ref().is_none_or(|o| matches!(o.load, Load))
                })
        })
        .count();
    &lista[..n + 1]
}

/// El programa de fragmento vacío, hecho la primera vez.
#[cfg(target_os = "horizon")]
pub(crate) fn vacio_listo() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        let Some(ctx) = crate::nativo::ctx() else {
            return false;
        };
        let hecho = crate::shaders::dksh(crate::ffi::UAM_FRAGMENT, crate::shaders::FRAGMENTO_VACIO, None)
            .is_ok_and(|d| unsafe { crate::ffi::dkp_empty_fragment(crate::nativo::ptr(ctx), d.as_ptr().cast(), d.len()) });
        crate::marca(&format!("[wgpu-dk] pasada previa de profundidad: {}", if hecho { "lista" } else { "sin programa vacío, apagada" }));
        hecho
    })
}

/// Cada 600 tandas, cuántas pasadas y dibujos fueron adelante.
#[cfg(target_os = "horizon")]
pub(crate) fn anotar(pasadas: u64, dibujos: u64) {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static N: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    let n = N[0].fetch_add(1, Relaxed) + 1;
    N[1].fetch_add(pasadas, Relaxed);
    N[2].fetch_add(dibujos, Relaxed);
    if n % 600 == 0 {
        crate::marca(&format!(
            "[wgpu-dk] pasada previa: 600 tandas de {:.1} pasadas y {:.1} dibujos",
            N[1].swap(0, Relaxed) as f64 / 600.0,
            N[2].swap(0, Relaxed) as f64 / 600.0
        ));
    }
}
