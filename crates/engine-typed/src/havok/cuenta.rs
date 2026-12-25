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
/// Las fichas de choque de una isla: bloques de 0x200 bytes, el último hasta los bytes usados (`00d0d8b0`).
const ISLAND_SECTORS: u32 = 0x5c;
const ISLAND_SECTOR_COUNT: u32 = 0x60;
const ISLAND_BYTES_USED: u32 = 0x58;
const ENTRY_COLLIDABLES: [u32; 2] = [0x10, 0x14];
/// `hkpMotion::m_type` de los cuerpos fijos.
const MOTION_FIXED: u8 = 5;
/// Las capas del juego de los huesos de un personaje vivo y de un cadáver.
const LAYER_BIPED: u32 = 8;
const LAYER_DEAD_BIPED: u32 = 0x1d;
const EVERY: Duration = Duration::from_secs(2);

fn encendida() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NVSW_FISICA_CUENTA").is_ok_and(|v| v.trim() == "1"))
}

/// Los pares de choque de una isla despierta.
#[derive(Default)]
struct Pares {
    todos: u32,
    /// Ninguno de los dos se mueve por la física: el choque no puede empujar a nadie.
    inertes: u32,
    /// De ésos, los de un personaje vivo.
    inertes_vivos: u32,
    /// Los de un cadáver contra algo fijo.
    cadaver_fijo: u32,
}

impl Pares {
    fn sumar(&mut self, e: &Engine, island: u32) {
        let sectors = e.mem.u32(island + ISLAND_SECTORS);
        let count = e.mem.u32(island + ISLAND_SECTOR_COUNT);
        for sector in 0..count {
            let start = e.mem.u32(sectors + 4 * sector);
            let used = if sector + 1 == count {
                e.mem.u32(island + ISLAND_BYTES_USED)
            } else {
                0x200
            };
            let mut at = 0;
            while at < used {
                self.sumar_ficha(e, start + at);
                let size = u32::from(e.mem.u8(start + at + 3));
                if size == 0 {
                    break;
                }
                at += size;
            }
        }
    }

    fn sumar_ficha(&mut self, e: &Engine, entry: u32) {
        let [a, b] = ENTRY_COLLIDABLES.map(|at| {
            let collidable = e.mem.u32(entry + at);
            // El cuerpo dueño empieza a la distancia (con signo) que guarda `+0x10` del collidable.
            let owner = collidable.wrapping_add(e.mem.i8(collidable + 0x10) as i32 as u32);
            let motion = e.mem.u8(owner + ENTITY_MOTION + 8);
            (motion, e.mem.u32(collidable + 0x1c) & 0x7f)
        });
        let inert = |motion: u8| motion == MOTION_KEYFRAMED || motion == MOTION_FIXED;
        self.todos += 1;
        if inert(a.0) && inert(b.0) {
            self.inertes += 1;
            self.inertes_vivos += u32::from(a.1 == LAYER_BIPED || b.1 == LAYER_BIPED);
        }
        let dead_on = |x: (u8, u32), y: (u8, u32)| x.1 == LAYER_DEAD_BIPED && y.0 == MOTION_FIXED;
        self.cadaver_fijo += u32::from(dead_on(a, b) || dead_on(b, a));
    }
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
    let mut pairs = Pares::default();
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
        pairs.sumar(e, island);
        bodies += size;
        still += quiet;
        largest = largest.max(size);
        held += u32::from(quiet != 0 && quiet != size);
    }
    let asleep = e.mem.u32(world + WORLD_INACTIVE_COUNT);
    let (searches, reuses) = super::caja::sacar_cuenta();
    engine_core::avisos::dejar(format!(
        "[fisica258] pasos={steps} islas={count} dormidas={asleep} cuerpos={bodies} animados={keyframed} quietos={still} mayor={largest} mezcladas={held} busquedas={searches} ahorradas={reuses} pares={} inertes={} inertes_vivos={} cadaver_fijo={}",
        pairs.todos, pairs.inertes, pairs.inertes_vivos, pairs.cadaver_fijo
    ));
}
