//! La tarjeta de la máquina, como el modelo y la tabla de máquina la cuentan.
//!
//! Etapa 2b: todavía no hay device de deko3d que preguntar; se contestan los datos fijos de la
//! consola (Tegra X1) para que el juego elija sus shaders como en una GPU real, no como en un
//! adaptador de software. Los límites finos (muestras, BC, float32 blendable) se ajustan con el
//! device de la etapa 3.

/// Lo que la tabla de máquina toma de la tarjeta.
#[derive(Clone, Debug)]
pub struct CardFacts {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub driver: String,
    pub driver_info: String,
    pub sample_counts: Vec<u32>,
    pub bc: bool,
    pub float32_blendable: bool,
}

/// La tarjeta de la consola.
pub fn card_facts() -> Option<CardFacts> {
    Some(CardFacts {
        name: "NVIDIA Tegra X1 (Nintendo Switch)".to_string(),
        vendor: 0x10de,
        device: 0x0000,
        driver: "deko3d".to_string(),
        driver_info: "nv-rs-switch".to_string(),
        sample_counts: vec![1],
        bc: true,
        float32_blendable: true,
    })
}

/// El adaptador con el que se dibuja (la línea del arranque).
pub fn hardware_adapter() -> Option<String> {
    Some("NVIDIA Tegra X1 (deko3d)".to_string())
}

/// El device que `engine-platform` pide en cada `Present` (`d3d9_wgpu::WgpuBackend::device`): las
/// partes de la luz del frame y los píxeles del back buffer para el reporte de captura. Hasta que
/// el backend tenga su device propio no hay ninguno (`Deko3dBackend::device` contesta `None`).
pub struct Device {
    _privado: (),
}

impl Device {
    pub fn lighting_parts(&self) -> super::scene_light::Parts {
        super::scene_light::Parts {
            ambient_occlusion: false,
            sun_shadows: false,
        }
    }

    pub fn read_surface_pixels(&mut self, _surface: d3d9_stream::Handle) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
}
