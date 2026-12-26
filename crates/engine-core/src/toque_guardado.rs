//! b260: un toque de ZR que cae justo cuando el arma vuelve a reposo no se pierde. `00893a40` rechaza el tiro mientras la
//! animación de reposo todavía se mezcla (estado distinto de 1) y el juego olvida el toque. Aquí se guarda ese toque y se
//! vuelve a presentar una sola vez, apenas las capas quedan listas y dentro de [`PLAZO`]. `NVSW_TOQUE_GUARDADO=0` lo apaga.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Lo que vale un toque guardado. En tiempo real: un menú abierto en el medio lo vence.
pub const PLAZO: Duration = Duration::from_millis(400);
/// La secuencia ya terminó de mezclarse, y la capa no tiene secuencia.
const LISTA: u32 = 1;
const SIN_SECUENCIA: u32 = 99;

pub fn encendido() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("NVSW_TOQUE_GUARDADO").is_ok_and(|v| v.trim() == "0"))
}

/// El arma como está en este cuadro.
#[derive(Clone, Copy, Debug)]
pub struct Arma {
    pub arma: u32,
    /// Afuera, en una animación de reposo, sin recarga ni traba, y sin nada que frene el ataque.
    pub en_reposo: bool,
    /// Los estados de las capas 4, 5 y 6.
    pub capas: [u32; 3],
}

impl Arma {
    fn lista(&self) -> bool {
        self.capas[0] == LISTA
            && self.capas[1..]
                .iter()
                .all(|c| matches!(*c, LISTA | SIN_SECUENCIA))
    }
}

#[derive(Debug)]
struct Guardado(Option<(Instant, u32)>);

impl Guardado {
    fn rechazado(&mut self, ahora: Instant, a: Arma) {
        self.0 = (a.arma != 0 && a.en_reposo && a.capas[0] != SIN_SECUENCIA && !a.lista())
            .then_some((ahora, a.arma));
    }

    fn repetir(&mut self, ahora: Instant, a: Arma) -> bool {
        let Some((desde, arma)) = self.0 else {
            return false;
        };
        if arma != a.arma || !a.en_reposo || ahora.duration_since(desde) > PLAZO {
            self.0 = None;
            return false;
        }
        if a.lista() {
            self.0 = None;
            return true;
        }
        false
    }
}

static GUARDADO: Mutex<Guardado> = Mutex::new(Guardado(None));

fn con<R>(f: impl FnOnce(&mut Guardado) -> R) -> R {
    f(&mut GUARDADO.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Si hay un toque esperando.
pub fn hay() -> bool {
    encendido() && con(|g| g.0.is_some())
}

/// El juego rechazó el tiro de un toque nuevo con el arma así: se guarda sólo si fue por la mezcla.
pub fn rechazado(a: Arma) {
    con(|g| g.rechazado(Instant::now(), a));
}

/// Si el toque guardado se presenta en este cuadro. Al devolver `true` ya no queda guardado.
pub fn repetir(a: Arma) -> bool {
    con(|g| g.repetir(Instant::now(), a))
}

pub fn olvidar() {
    con(|g| g.0 = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEZCLA: Arma = Arma {
        arma: 7,
        en_reposo: true,
        capas: [2, 2, 2],
    };
    const LISTO: Arma = Arma {
        arma: 7,
        en_reposo: true,
        capas: [1, 99, 1],
    };
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn se_presenta_una_sola_vez_al_quedar_lista() {
        let (t, mut g) = (Instant::now(), Guardado(None));
        g.rechazado(t, MEZCLA);
        assert!(!g.repetir(t + ms(40), MEZCLA));
        assert!(g.repetir(t + ms(80), LISTO));
        assert!(!g.repetir(t + ms(120), LISTO));
    }

    #[test]
    fn se_olvida_si_vence_cambia_el_arma_o_deja_el_reposo() {
        let t = Instant::now();
        for (despues, a) in [
            (401, LISTO),
            (80, Arma { arma: 8, ..LISTO }),
            (
                80,
                Arma {
                    en_reposo: false,
                    ..LISTO
                },
            ),
        ] {
            let mut g = Guardado(None);
            g.rechazado(t, MEZCLA);
            assert!(!g.repetir(t + ms(despues), a));
            assert!(!g.repetir(t + ms(90), LISTO), "quedó guardado");
        }
    }

    #[test]
    fn un_rechazo_por_otra_causa_no_se_guarda() {
        let t = Instant::now();
        for a in [
            LISTO,
            Arma { arma: 0, ..MEZCLA },
            Arma {
                en_reposo: false,
                ..MEZCLA
            },
            Arma {
                capas: [99; 3],
                ..MEZCLA
            },
        ] {
            let mut g = Guardado(None);
            g.rechazado(t, a);
            assert!(!g.repetir(t + ms(40), LISTO));
        }
    }
}
