//! nv-rs-switch, versión B: un backend *custom* de wgpu 30 directo sobre deko3d.
//!
//! wgpu 30 con la feature `custom` y ningún backend nativo es sólo la capa que despacha: cada
//! objeto (`wgpu::Device`, `wgpu::Buffer`, …) envuelve uno de los tipos de este crate, que
//! implementan los traits de `wgpu::custom`. No se compilan wgpu-core ni wgpu-hal, así que no hay
//! validación, seguimiento de recursos ni barreras automáticas: el orden y las barreras los decide
//! [`grabacion`] al ejecutar lo grabado.
//!
//! Paso 1 del plan (AGENTS.md, «Dos versiones»): la forma completa, con los recursos guardados en la
//! CPU y lo grabado en listas propias ([`grabacion::Comando`]). La ejecución en deko3d llega en los
//! pasos 2 a 5; hasta entonces `submit` cuenta y descarta.
//!
//! d3d9-wgpu lo toma con el nombre del puente del port anterior (`wgpu_deko3d`), así que además de
//! [`instance`] este crate da lo que el host pide de ahí: [`log_sink`], [`set_present_interval`] y
//! los contadores de [`take_stats`].

use std::sync::atomic::{AtomicU32, Ordering};

mod conv;
#[cfg(target_os = "horizon")]
mod dibujo;
mod desglose;
mod dk;
mod ejecutar;
mod ffi;
mod grabacion;
mod memoria;
mod nativo;
mod objetos;
#[cfg(target_os = "horizon")]
pub mod overlay;
mod paquete;
mod pipelines;
mod previa;
mod riesgos;
#[cfg(target_os = "horizon")]
mod tiempos;
mod shader_cache;
mod shaders;

pub use objetos::Instancia;
/// Plan 6b, E2b: si las texturas de profundidad se pueden cargar (`textureLoad`) desde WGSL.
pub use shaders::{llega_a_glsl, profundidad_legible};

/// La instancia de wgpu sobre deko3d. Es lo único que d3d9-wgpu cambia en Horizon.
pub fn instance() -> wgpu::Instance {
    wgpu::Instance::from_custom(Instancia::nueva())
}

/// El escritor de las marcas del backend; lo instala el binario del juego. Sin escritor, a `stderr`.
pub mod log_sink {
    use std::sync::OnceLock;

    static SINK: OnceLock<fn(&str)> = OnceLock::new();

    pub fn install(sink: fn(&str)) {
        let _ = SINK.set(sink);
    }

    pub(crate) fn write(line: &str) {
        match SINK.get() {
            Some(sink) => sink(line),
            None => eprintln!("{line}"),
        }
    }
}

pub(crate) fn marca(line: &str) {
    log_sink::write(line);
}

thread_local! {
    static CANALES: std::cell::Cell<Option<[u32; 4]>> = const { std::cell::Cell::new(None) };
}

/// Corre `crear` con `canales` como orden de canales (`DkImageSwizzle`: 0 cero, 1 uno, 2 a 5 R, G, B
/// y A) de las vistas de textura que cree en este hilo: wgpu no tiene dónde pedirlo. Sólo para
/// vistas que se leen con un muestreador, nunca para destinos.
pub fn con_canales<R>(canales: [u32; 4], crear: impl FnOnce() -> R) -> R {
    debug_assert!(canales.iter().all(|&c| c <= dk::DkImageSwizzle_Alpha));
    let antes = CANALES.replace(Some(canales));
    let r = crear();
    CANALES.set(antes);
    r
}

pub(crate) fn canales() -> [u32; 4] {
    CANALES.get().unwrap_or([
        dk::DkImageSwizzle_Red,
        dk::DkImageSwizzle_Green,
        dk::DkImageSwizzle_Blue,
        dk::DkImageSwizzle_Alpha,
    ])
}

thread_local! {
    static ALFA: std::cell::Cell<Option<(u32, f32)>> = const { std::cell::Cell::new(None) };
}

/// Corre `crear` con la prueba de alfa de la GPU puesta en los pipelines de dibujo que cree en este
/// hilo: pasa el píxel cuyo alfa (el del primer destino) cumple `compara` (`DkCompareOp`) contra
/// `referencia`. wgpu no tiene dónde pedirla. El sombreador no tiene que hacer la suya.
pub fn con_alfa<R>(compara: u32, referencia: f32, crear: impl FnOnce() -> R) -> R {
    debug_assert!((dk::DkCompareOp_Never..=dk::DkCompareOp_Always).contains(&compara));
    let antes = ALFA.replace(Some((compara, referencia)));
    let r = crear();
    ALFA.set(antes);
    r
}

pub(crate) fn alfa() -> Option<(u32, f32)> {
    ALFA.get()
}

static INTERVALO: AtomicU32 = AtomicU32::new(1);

/// Cada cuántos vblanks presenta la cadena (1 = 60 Hz, 2 = 30 Hz). Lo cambia el límite de FPS del juego.
pub fn set_present_interval(intervalo: u32) {
    INTERVALO.store(intervalo.clamp(1, 3), Ordering::Relaxed);
}

pub fn present_interval() -> u32 {
    INTERVALO.load(Ordering::Relaxed)
}

/// Los contadores que el host vuelca en el log (la línea del bloque 118). Mismos nombres que el
/// puente del port anterior, para comparar corrida contra corrida.
pub const STAT_NAMES: [&str; 15] = [
    "block_create",
    "block_destroy",
    "cmdbuf_create",
    "cmd_free",
    "submit",
    "fence_poll",
    "uniforms",
    "texturas",
    "draws",
    "pipelines",
    "barreras",
    "copias",
    "pasadas",
    "presentes",
    "sin_usar",
];

pub(crate) mod stats {
    use std::sync::atomic::{AtomicU64, Ordering};

    pub(crate) const SUBMIT: usize = 4;
    pub(crate) const DRAWS: usize = 8;
    pub(crate) const PIPELINES: usize = 9;
    pub(crate) const COPIAS: usize = 11;
    pub(crate) const PASADAS: usize = 12;
    pub(crate) const PRESENTES: usize = 13;

    pub(crate) static CUENTA: [AtomicU64; super::STAT_NAMES.len()] = [const { AtomicU64::new(0) }; super::STAT_NAMES.len()];
    pub(crate) static NS: [AtomicU64; super::STAT_NAMES.len()] = [const { AtomicU64::new(0) }; super::STAT_NAMES.len()];

    pub(crate) fn sumar(i: usize, n: u64) {
        CUENTA[i].fetch_add(n, Ordering::Relaxed);
    }
}

/// Las cuentas (veces, nanosegundos) desde la última llamada.
pub fn take_stats() -> [(u64, u64); STAT_NAMES.len()] {
    std::array::from_fn(|i| (stats::CUENTA[i].swap(0, Ordering::Relaxed), stats::NS[i].swap(0, Ordering::Relaxed)))
}

/// Del puente anterior: no hay pozo de chunks ni candado de envío en este backend.
pub fn chunk_pool_limit() -> u32 {
    0
}

pub fn submit_unlocked() -> bool {
    false
}

#[cfg(test)]
mod tests;
