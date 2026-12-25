//! La búsqueda de triángulos de un cuerpo contra un terreno o edificio, guardada entre pasos de física
//! (`NVSW_CAJA_TERRENO=1`, apagado). `hkBvTreeAgent3::calcAabbAndQueryTree` (`00d2d4f0`) sabe trabajar con una caja
//! guardada (la agranda al buscar y responde -1 mientras el cuerpo siga adentro) y `hk_agent1n_machine_process`
//! (`00da4aa0`) sabe seguir con los triángulos que ya tiene; el juego (`00d2d890`) pasa 0 y busca en todos los pasos.
//!
//! Una caja que ya no corresponde haría atravesar el piso, por eso:
//! - la palabra libre del registro del agente (`+0xc`: `00da6fa0` sólo escribe las tres primeras y devuelve `+0x10`)
//!   lleva un número que no se repite, viaja con él cuando se mueve de lugar y vuelve a 0 al crearlo y al cambiar los
//!   filtros;
//! - sólo vale con los mismos dos cuerpos y las mismas dos formas;
//! - se busca de nuevo cada [`MOST_USES`] pasos aunque nada se mueva.

use engine_core::Engine;
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Dónde lleva el número el registro del agente.
const TRACK_ID: u32 = 0xc;
const SLOTS: usize = 2048;
/// Los pasos seguidos que se usa una caja sin buscar de nuevo.
const MOST_USES: u8 = 8;

static NEXT_ID: AtomicU32 = AtomicU32::new(1);
static SEARCHES: AtomicU32 = AtomicU32::new(0);
static REUSES: AtomicU32 = AtomicU32::new(0);

/// Los dos cuerpos y sus dos formas.
pub type Owner = [u32; 4];
type Bounds = [u32; 8];

/// Una caja que no contiene nada: obliga a buscar.
const NOTHING: Bounds = {
    let (up, down) = (f32::INFINITY.to_bits(), f32::NEG_INFINITY.to_bits());
    [up, up, up, up, down, down, down, down]
};

#[derive(Clone, Copy)]
struct Slot {
    id: u32,
    owner: Owner,
    uses: u8,
    bounds: Bounds,
}

/// Las cajas de un hilo, por número. Las de agentes que ya no existen se pisan solas.
struct Table(Vec<Slot>);

impl Table {
    fn new() -> Self {
        let empty = Slot {
            id: 0,
            owner: [0; 4],
            uses: 0,
            bounds: NOTHING,
        };
        Table(vec![empty; SLOTS])
    }

    fn slot(&mut self, id: u32) -> &mut Slot {
        &mut self.0[id as usize % SLOTS]
    }

    /// La caja del número `id` si es de `owner` y le quedan usos.
    fn find(&mut self, id: u32, owner: Owner) -> Option<Bounds> {
        let slot = self.slot(id);
        (id != 0 && slot.id == id && slot.owner == owner && slot.uses < MOST_USES)
            .then_some(slot.bounds)
    }

    fn used(&mut self, id: u32) {
        let slot = self.slot(id);
        if slot.id == id {
            slot.uses += 1;
        }
    }

    /// Guarda la caja recién buscada y da su número: el que tenía si el lugar sigue siendo suyo, si no `fresh`.
    fn keep(&mut self, id: u32, owner: Owner, bounds: Bounds, fresh: impl FnOnce() -> u32) -> u32 {
        let id = if id != 0 && self.slot(id).id == id {
            id
        } else {
            fresh()
        };
        *self.slot(id) = Slot {
            id,
            owner,
            uses: 0,
            bounds,
        };
        id
    }
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::new(Table::new());
}

pub fn encendida() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NVSW_CAJA_TERRENO").is_ok_and(|v| v.trim() == "1"))
}

/// El agente de `track` es nuevo o cambió lo que puede tocar: el próximo paso busca.
pub fn olvidar(e: &mut Engine, track: u32) {
    if encendida() && track != 0 {
        e.mem.set_u32(track + TRACK_ID, 0);
    }
}

/// Deja en `at` (32 bytes) la caja guardada del agente, o una que obliga a buscar.
pub fn antes(e: &mut Engine, track: u32, owner: Owner, at: u32) {
    let id = e.mem.u32(track + TRACK_ID);
    let bounds = TABLE
        .with_borrow_mut(|table| table.find(id, owner))
        .unwrap_or(NOTHING);
    for (word, lane) in bounds.into_iter().zip(0u32..) {
        e.mem.set_u32(at + 4 * lane, word);
    }
}

/// Después de `00d2d4f0`, que dejó en `at` la caja agrandada si buscó: `count` es -1 si la guardada alcanzó. Una lista
/// que llenó el lugar (`most`) pudo quedar corta: ésa no se guarda.
pub fn despues(e: &mut Engine, track: u32, owner: Owner, at: u32, count: i32, most: i32) {
    let id = e.mem.u32(track + TRACK_ID);
    if count < 0 {
        REUSES.fetch_add(1, Relaxed);
        TABLE.with_borrow_mut(|table| table.used(id));
        return;
    }
    SEARCHES.fetch_add(1, Relaxed);
    if count >= most - 1 {
        e.mem.set_u32(track + TRACK_ID, 0);
        return;
    }
    let bounds: Bounds = std::array::from_fn(|lane| e.mem.u32(at + 4 * lane as u32));
    let id = TABLE.with_borrow_mut(|table| table.keep(id, owner, bounds, next_id));
    e.mem.set_u32(track + TRACK_ID, id);
}

fn next_id() -> u32 {
    loop {
        let id = NEXT_ID.fetch_add(1, Relaxed);
        if id != 0 {
            return id;
        }
    }
}

/// Las búsquedas hechas y las ahorradas desde la última vez.
pub fn sacar_cuenta() -> (u32, u32) {
    (SEARCHES.swap(0, Relaxed), REUSES.swap(0, Relaxed))
}

#[cfg(test)]
mod tests {
    use super::{MOST_USES, NOTHING, SLOTS, Table};

    const OWNER: [u32; 4] = [1, 2, 3, 4];

    #[test]
    fn una_caja_vale_para_su_agente_y_un_numero_limitado_de_pasos() {
        let mut table = Table::new();
        assert_eq!(table.find(0, [0; 4]), None);
        let id = table.keep(0, OWNER, [7; 8], || 5);
        assert_eq!(id, 5);
        assert_eq!(table.find(5, [1, 2, 3, 9]), None);
        for _ in 0..MOST_USES {
            assert_eq!(table.find(5, OWNER), Some([7; 8]));
            table.used(5);
        }
        assert_eq!(table.find(5, OWNER), None);
        assert_eq!(table.keep(5, OWNER, [8; 8], || unreachable!()), 5);
        assert_eq!(table.find(5, OWNER), Some([8; 8]));
    }

    #[test]
    fn un_lugar_pisado_por_otro_agente_no_sirve_al_primero() {
        let mut table = Table::new();
        let second = 5 + SLOTS as u32;
        table.keep(0, OWNER, [7; 8], || 5);
        table.keep(0, OWNER, [8; 8], || second);
        assert_eq!(table.find(5, OWNER), None);
        table.used(5);
        assert_eq!(table.find(second, OWNER), Some([8; 8]));
        assert_eq!(table.keep(5, OWNER, [9; 8], || 6), 6);
    }

    #[test]
    fn la_caja_vacia_no_contiene_ningun_punto() {
        let lanes = NOTHING.map(f32::from_bits);
        assert!((0..3).all(|lane| !(lanes[lane] <= 0.0) && !(0.0 <= lanes[lane + 4])));
    }
}
