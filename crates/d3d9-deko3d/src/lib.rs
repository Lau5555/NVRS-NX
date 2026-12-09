//! El backend deko3d del port directo: qué hace con los paquetes nativos del dibujo.
//!
//! nv-rs ya no manda el dibujo como llamadas de Direct3D 9: `engine-core`'s `native_draw` escribe
//! **paquetes** (`d3d9_stream::native`) con los cambios de estado y los dibujos de cada paso del
//! frame, y los entrega como `Cmd::Packets`. El lado del render los decodifica con
//! `d3d9_stream::native::entries` y dibuja. Ese es el contrato de este crate:
//!
//! ```text
//! Stream::submit(Cmd::Packets) -> Backend::execute -> entries() -> estado + dibujos
//! ```
//!
//! Etapa 2: [`NullBackend`] los cuenta (por tipo de entrada, por comando, dibujos y vértices) y
//! escribe el informe, sin crear nada de deko3d todavía. Sirve para probar el seam en la consola y
//! en la PC antes de que exista device: [`selftest`] arma un frame con el `Recorder` real de
//! upstream, lo pasa por `Stream::direct` y compara los conteos.
//!
//! Etapa 3: el backend real (`device/`, `shader/`, `texture.rs`, …) hace lo mismo con deko3d. El
//! contador se queda como `NV_D3D9_DEKO3D_COUNT=1` para comparar contra el dibujo real.
//!
//! Etapa 3.1 (en curso): [`present`] abre el device y una swapchain de deko3d sobre el `NWindow` de
//! libnx y limpia cada frame a un color que avanza, así la consola muestra imagen antes de que
//! exista el dibujo del juego.

pub mod compat;
pub mod null;
pub mod present;
pub mod render;
pub mod selftest;

pub use compat::cambiar_niveles;
pub use compat::device::hardware_adapter;
pub use compat::window::{register_window, window_changed, GameWindow};
pub use compat::{
    answers, device, format, frame_rate, loading, ramp, save_pipeline_caches, scene_light,
    sun_shadow, window, Deko3dBackend, Output, QueryAnswers,
};
pub use null::{Counts, NullBackend};
/// El backend con el nombre que usa `engine-platform` (`d3d9_wgpu::WgpuBackend`).
pub type WgpuBackend = Deko3dBackend;

/// Del port anterior (`d3d9-wgpu`): el escritor de las líneas del backend en `log.txt`.
pub mod sink {
    use std::sync::OnceLock;

    static SINK: OnceLock<fn(&str)> = OnceLock::new();

    /// Instala el escritor; el primero vale (idempotente, como [`crate::device`] lo llama en cada
    /// línea del arranque).
    pub fn install(write: fn(&str)) {
        let _ = SINK.set(write);
    }

    /// `text` al escritor, si hay uno instalado.
    pub fn line(text: &str) {
        if let Some(write) = SINK.get() {
            write(text);
        }
    }

    /// Si el binario ya instaló su escritor: en la consola sí (`nvhost` lo hace antes de crear el
    /// dispositivo), en el escritorio y en los tests puede no haber ninguno.
    pub fn installed() -> bool {
        SINK.get().is_some()
    }
}

/// Del port anterior: los frames presentados y los FPS de `perf.txt`, para el latido de nvhost.
pub mod latido {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

    /// El `presents` del device: el mismo número que `perf.txt` llama «frame».
    static PRESENTADOS: AtomicU64 = AtomicU64::new(0);
    /// Los FPS medios de la última línea de `perf.txt`, en décimas (0 hasta la primera).
    static FPS: AtomicU32 = AtomicU32::new(0);

    /// Los frames presentados hasta ahora.
    pub fn presentados() -> u64 {
        PRESENTADOS.load(Ordering::Relaxed)
    }

    /// Los FPS medios de la última ventana de `perf.txt` (0,0 hasta la primera).
    pub fn fps() -> f32 {
        FPS.load(Ordering::Relaxed) as f32 / 10.0
    }

    /// El frame que `perf.txt` va a llamar así.
    pub fn presentado(presents: u64) {
        PRESENTADOS.store(presents, Ordering::Relaxed);
    }

    /// Los FPS medios que acaba de anotar `perf.txt`.
    pub fn fps_medios(fps: f64) {
        FPS.store((fps * 10.0).round() as u32, Ordering::Relaxed);
    }
}

/// Los contadores nativos del backend, con la forma que el host leía de `wgpu_deko3d` (bloques
/// 118–123 del port anterior). Hasta que el device los llene, todo en cero.
pub mod nativo {
    pub mod log_sink {
        /// El escritor de las líneas nativas: el mismo de [`crate::sink`].
        pub fn install(write: fn(&str)) {
            crate::sink::install(write);
        }
    }
    pub const STAT_NAMES: [&str; 15] = [
        "block_create", "block_destroy", "cmdbuf_create", "cmd_free", "submit", "fence_poll",
        "fence_wait", "listas", "pases", "pipelines", "indices", "uniforms", "texturas", "draws",
        "barreras_full",
    ];
    pub fn chunk_pool_limit() -> u32 {
        0
    }
    pub fn submit_unlocked() -> bool {
        false
    }
    /// `(llamadas, ns)` por operación desde la llamada anterior.
    pub fn take_stats() -> [(u64, u64); STAT_NAMES.len()] {
        [(0, 0); STAT_NAMES.len()]
    }
}
