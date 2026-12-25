//! Cuántos cuerpos simula cada paso de física (consola, `NVSW_FISICA_CUENTA=1`; apagado no cuesta más que una lectura).
//! Una línea cada dos segundos, que escribe el hilo del latido: dice si después de una pelea los cuerpos siguen
//! despiertos, y si es porque se mueven o porque comparten isla con uno que se mueve.

use engine_core::prelude::*;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

const WORLD_ACTIVE_ISLANDS: u32 = 0x28;
const WORLD_INACTIVE_COUNT: u32 = 0x38;
const ISLAND_ENTITIES: u32 = 0x48;
const ISLAND_ENTITY_COUNT: u32 = 0x4c;
const ENTITY_MOTION: u32 = 0xe0;
/// `hkpMotion::m_type` de los cuerpos que mueve la animación.
const MOTION_KEYFRAMED: u8 = 4;
/// Las comprobaciones quietas que pide `00cf8da0` para dormir una isla (más de 5).
const STILL_CHECKS: u16 = 5;
const EVERY: Duration = Duration::from_secs(2);

fn encendida() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NVSW_FISICA_CUENTA").is_ok_and(|v| v.trim() == "1"))
}

/// Suma un paso de `world` y, cada dos segundos, deja la línea. La llama el hilo que da el paso, después de darlo.
pub fn tras_paso(e: &Engine, world: u32) {
    if !encendida() || world == 0 {
        return;
    }
    static STATE: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
    let steps = {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let (since, steps) = state.get_or_insert_with(|| (Instant::now(), 0));
        *steps += 1;
        if since.elapsed() < EVERY {
            return;
        }
        let steps = *steps;
        *state = Some((Instant::now(), 0));
        steps
    };
    let islands = e.mem.u32(world + WORLD_ACTIVE_ISLANDS);
    let count = e.mem.u32(world + WORLD_ACTIVE_ISLANDS + 4);
    let (mut bodies, mut keyframed, mut still, mut largest) = (0u32, 0u32, 0u32, 0u32);
    // Islas despiertas donde algunos cuerpos ya están quietos y otros no.
    let mut held = 0u32;
    for index in 0..count {
        let island = e.mem.u32(islands + 4 * index);
        let entities = e.mem.u32(island + ISLAND_ENTITIES);
        let size = e.mem.u32(island + ISLAND_ENTITY_COUNT);
        let mut quiet = 0u32;
        for slot in 0..size {
            let motion = e.mem.u32(entities + 4 * slot) + ENTITY_MOTION;
            if e.mem.u8(motion + 8) == MOTION_KEYFRAMED {
                keyframed += 1;
            }
            let checks = |at: u32| e.mem.u16(motion + at) & 0x7f;
            if checks(0xa).max(checks(0xc)) > STILL_CHECKS {
                quiet += 1;
            }
        }
        bodies += size;
        still += quiet;
        largest = largest.max(size);
        held += u32::from(quiet != 0 && quiet != size);
    }
    let asleep = e.mem.u32(world + WORLD_INACTIVE_COUNT);
    let (searches, reuses) = super::caja::sacar_cuenta();
    engine_core::avisos::dejar(format!(
        "[fisica258] pasos={steps} islas={count} dormidas={asleep} cuerpos={bodies} animados={keyframed} quietos={still} mayor={largest} mezcladas={held} busquedas={searches} ahorradas={reuses}"
    ));
}
