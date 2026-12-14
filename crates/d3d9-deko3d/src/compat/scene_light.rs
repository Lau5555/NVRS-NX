//! La luz nueva (oclusión ambiental) y sus sombras, del lado del modelo.
//!
//! Etapa 2b: las palabras de estado y los tipos son los mismos que `d3d9-wgpu` daba, para que
//! `engine-platform` y el host compilen y el host pueda elegir el ajuste; el paso de GPU todavía no
//! existe (etapa 3.4). Por eso `Params::from_game` no arma parámetros: sin renderer no hay nada que
//! leer.

use std::sync::atomic::{AtomicBool, Ordering};

/// El estado de transform que lleva los parámetros del frame a la GPU.
pub const STATE: u32 = u32::from_le_bytes(*b"NVAO");
/// El estado de transform que lleva el pedido del interruptor del jugador.
pub const SWITCH_STATE: u32 = u32::from_le_bytes(*b"NVLS");

/// La fuerza de la oclusión por defecto.
pub const STRENGTH: f32 = 0.7;
/// Su rango (el `clamp_strength` lo sostiene).
pub const STRENGTH_RANGE: std::ops::RangeInclusive<f32> = 0.1..=1.0;

pub fn clamp_strength(strength: f32) -> f32 {
    if strength.is_nan() {
        return STRENGTH;
    }
    strength.clamp(*STRENGTH_RANGE.start(), *STRENGTH_RANGE.end())
}

static ON: AtomicBool = AtomicBool::new(false);

pub fn enable(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Las dos partes de la luz nueva, como el jugador las cambia mientras juega.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Parts {
    /// La oclusión ambiental.
    pub ambient_occlusion: bool,
    /// Las sombras del sol (`super::sun_shadow`).
    pub sun_shadows: bool,
}

impl Parts {
    pub const ALL: Parts = Parts {
        ambient_occlusion: true,
        sun_shadows: true,
    };

    pub const EVERY: [Parts; 4] = [
        Parts {
            ambient_occlusion: false,
            sun_shadows: false,
        },
        Parts::ALL,
        Parts {
            ambient_occlusion: false,
            sun_shadows: true,
        },
        Parts {
            ambient_occlusion: true,
            sun_shadows: false,
        },
    ];

    pub fn bits(self) -> u8 {
        u8::from(self.ambient_occlusion) | (u8::from(self.sun_shadows) << 1)
    }

    pub fn from_bits(bits: u8) -> Parts {
        Parts {
            ambient_occlusion: bits & 1 != 0,
            sun_shadows: bits & 2 != 0,
        }
    }

    /// Las palabras de estado del interruptor.
    pub fn to_words(self) -> [u32; 16] {
        let mut w = [0u32; 16];
        w[0] = u32::from(self.bits());
        w
    }

    pub fn from_words(words: &[u32]) -> Option<Parts> {
        words.first().map(|b| Parts::from_bits(*b as u8))
    }
}

static SWITCH: AtomicBool = AtomicBool::new(false);

/// Si el jugador puede cambiar las partes mientras juega.
pub fn allow_switch(_start: Parts) {
    SWITCH.store(true, Ordering::Relaxed);
}

pub fn forbid_switch() {
    SWITCH.store(false, Ordering::Relaxed);
}

pub fn switchable() -> bool {
    SWITCH.load(Ordering::Relaxed)
}

/// Las partes que el jugador pidió en este `Present` (etapa 3.4: el mando las cambia).
pub fn switch_due() -> Option<Parts> {
    None
}

pub fn wanted() -> Parts {
    Parts {
        ambient_occlusion: enabled(),
        sun_shadows: super::sun_shadow::enabled(),
    }
}

/// La línea del reporte de lugar (F12).
pub fn place_line(parts: Option<Parts>) -> String {
    match parts {
        Some(p) => format!(
            "luces: oclusión {}, sombras {}",
            p.ambient_occlusion, p.sun_shadows
        ),
        None => "luces: apagadas".to_string(),
    }
}

/// La cámara y el sol de un frame, como el host los lee del juego.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameView {
    /// El frustum de la cámara a distancia unitaria: izquierda, derecha, arriba, abajo, cerca, lejos.
    pub frustum: [f32; 6],
    pub ortho: bool,
    /// La rotación de la cámara en el mundo, fila por fila.
    pub rotate: [f32; 9],
    /// La posición de la cámara en el mundo.
    pub position: [f32; 3],
    /// Hacia el sol, z arriba.
    pub to_sun: Option<[f32; 3]>,
    /// El color de la luz del sol.
    pub sun_colour: [f32; 3],
    pub interior: bool,
    pub world: u32,
}

/// Un frame de parámetros, como la GPU los recibiría (etapa 3.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub near: f32,
    pub far: f32,
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub sun: [f32; 3],
    pub shadow: f32,
    pub strength: f32,
}

impl Params {
    /// Etapa 2b: sin renderer no hay parámetros que armar.
    pub fn from_game(_g: &GameView) -> Option<Params> {
        None
    }

    pub fn to_words(&self) -> [u32; 16] {
        [0; 16]
    }

    pub fn from_words(_words: &[u32]) -> Option<Params> {
        None
    }
}
