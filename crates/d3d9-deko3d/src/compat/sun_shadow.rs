//! Las sombras del sol, del lado del modelo (etapa 2b: sin paso de GPU).
//!
//! Los estados y el encendido son los del port anterior para que el host y `engine-platform`
//! compilen; `Frame::from_game` no arma nada hasta que exista el renderer (etapa 3.4).

use crate::compat::scene_light::GameView;
use std::sync::atomic::{AtomicBool, Ordering};

pub const STATE: u32 = u32::from_le_bytes(*b"NVSS");
pub const VIEW_STATE: u32 = u32::from_le_bytes(*b"NVSV");
pub const BEGIN_STATE: u32 = u32::from_le_bytes(*b"NVSB");
pub const WORLD_STATE: u32 = u32::from_le_bytes(*b"NVSW");

pub fn world_words(world: u32) -> [u32; 16] {
    let mut w = [0u32; 16];
    w[0] = world;
    w
}

static ON: AtomicBool = AtomicBool::new(false);
static CHARACTERS: AtomicBool = AtomicBool::new(true);

pub fn enable(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Si los personajes proyectan sombra (el ajuste del host).
pub fn enable_characters(on: bool) {
    CHARACTERS.store(on, Ordering::Relaxed);
}

pub fn characters() -> bool {
    CHARACTERS.load(Ordering::Relaxed)
}

pub fn enable_debug() {}

/// Los cuerpos que se recuerdan entre frames (etapa 3.4).
pub fn limit_bodies(_limit: usize) {}

pub fn bodies_forgotten() -> u64 {
    0
}

/// Un frame de sombras, como la GPU lo recibiría (etapa 3.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame;

impl Frame {
    /// Etapa 2b: sin renderer no hay sombras que armar.
    pub fn from_game(_g: &GameView) -> Option<Frame> {
        None
    }

    pub fn to_words(&self) -> [u32; 16] {
        [0; 16]
    }
}
