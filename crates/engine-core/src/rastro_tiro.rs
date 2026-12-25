//! b259, `NVSW_RASTRO_TIRO=1`: sigue cada toque de ZR desde el mando hasta la bala, para saber dónde se pierde un toque
//! corto con el arma en reposo. Todo queda en memoria; al llegar el toque siguiente, el anterior sale como una línea por
//! [`crate::avisos`]. No cambia nada del juego. Apagado, cada punto cuesta mirar una marca.

use std::fmt::Write;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

/// Si la corrida pidió el rastro.
pub fn encendido() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NVSW_RASTRO_TIRO").is_ok_and(|v| v.trim() == "1"))
}

/// Lo que ve `00948310` al entrar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Control {
    /// El control 4 recién apretado y apretado.
    pub nuevo: bool,
    pub abajo: bool,
    pub cola: u32,
    pub traba: u8,
    pub arma_lista: bool,
    /// La marca `0x3f0` del proceso: con ella el juego descarta el toque.
    pub freno: bool,
    pub accion: u32,
    pub grupo: u32,
}

/// Un intento de empezar el tiro (`00893a40`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intento {
    pub grupo: u32,
    pub empezo: bool,
    /// El estado de las secuencias de las capas 4, 5 y 6 antes de llamar (99: no hay).
    pub capas: [u32; 3],
}

/// Los intentos que se guardan por toque; los demás se cuentan.
const INTENTOS: usize = 4;

/// Los cambios de etapa (acción, grupo o freno) que se guardan por toque.
const PASOS: usize = 12;

struct Toque {
    numero: u32,
    desde: Instant,
    soltado: Option<u128>,
    leido: Option<u128>,
    llamadas: u32,
    primera: Option<(u128, Control)>,
    nuevo: Option<(u128, Control)>,
    /// Cada cambio de (acción, grupo, freno) que vio `00948310`: qué cortó un tiro ya empezado.
    pasos: Vec<(u128, (u32, u32, bool))>,
    intentos: Vec<(u128, Intento)>,
    de_mas: u32,
    balas: Vec<(u128, i32)>,
}

impl Toque {
    fn paso(&mut self, ahora: u128, paso: (u32, u32, bool)) {
        if self.pasos.len() < PASOS && self.pasos.last().map(|p| p.1) != Some(paso) {
            self.pasos.push((ahora, paso));
        }
    }

    fn linea(&self) -> String {
        let mut s = format!("[tiro259] toque {}:", self.numero);
        let ms = |t: Option<u128>| t.map_or("no".to_string(), |t| format!("{t} ms"));
        let _ = write!(s, " soltado {}, leido {}", ms(self.soltado), ms(self.leido));
        let _ = write!(s, ", llamadas {}", self.llamadas);
        for (que, c) in [("primera", self.primera), ("nuevo", self.nuevo)] {
            match c {
                Some((t, c)) => {
                    let _ = write!(
                        s,
                        ", {que} {t} ms (abajo {} cola {} traba {} lista {} freno {} accion {:x} grupo {:x})",
                        u8::from(c.abajo),
                        c.cola,
                        c.traba,
                        u8::from(c.arma_lista),
                        u8::from(c.freno),
                        c.accion,
                        c.grupo
                    );
                }
                None => {
                    let _ = write!(s, ", {que} no");
                }
            }
        }
        for (t, i) in &self.intentos {
            let _ = write!(
                s,
                ", intento {t} ms (grupo {:x} capas {:?} empezo {})",
                i.grupo,
                i.capas,
                u8::from(i.empezo)
            );
        }
        if self.intentos.is_empty() {
            s.push_str(", sin intentos");
        }
        if self.de_mas != 0 {
            let _ = write!(s, " y {} intentos mas", self.de_mas);
        }
        if self.balas.is_empty() {
            s.push_str(", SIN BALA");
        }
        for (t, n) in &self.balas {
            let _ = write!(s, ", bala {t} ms ({n})");
        }
        s.push_str(", pasos");
        for (t, (accion, grupo, freno)) in &self.pasos {
            let _ = write!(s, " {t}:{accion:x}/{grupo:x}{}", if *freno { "F" } else { "" });
        }
        s
    }
}

/// El toque en curso y cuántos hubo.
struct Rastro {
    actual: Option<Toque>,
    cuantos: u32,
}

impl Rastro {
    const fn nuevo() -> Self {
        Self {
            actual: None,
            cuantos: 0,
        }
    }

    /// Empieza un toque; devuelve la línea del anterior.
    fn apretado(&mut self) -> Option<String> {
        self.cuantos += 1;
        let anterior = self.actual.replace(Toque {
            numero: self.cuantos,
            desde: Instant::now(),
            soltado: None,
            leido: None,
            llamadas: 0,
            primera: None,
            nuevo: None,
            pasos: Vec::new(),
            intentos: Vec::new(),
            de_mas: 0,
            balas: Vec::new(),
        });
        anterior.map(|t| t.linea())
    }

    fn con(&mut self, f: impl FnOnce(&mut Toque, u128)) {
        if let Some(t) = self.actual.as_mut() {
            let ahora = t.desde.elapsed().as_millis();
            f(t, ahora);
        }
    }
}

static RASTRO: Mutex<Rastro> = Mutex::new(Rastro::nuevo());

fn con(f: impl FnOnce(&mut Toque, u128)) {
    if encendido() {
        RASTRO.lock().unwrap_or_else(PoisonError::into_inner).con(f);
    }
}

/// El hilo del mando vio bajar ZR.
pub fn apretado() {
    if !encendido() {
        return;
    }
    let linea = RASTRO
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .apretado();
    if let Some(linea) = linea {
        crate::avisos::dejar(linea);
    }
}

/// El hilo del mando vio subir ZR.
pub fn soltado() {
    con(|t, ahora| {
        t.soltado.get_or_insert(ahora);
    });
}

/// El juego leyó el mando con ZR apretado.
pub fn leido() {
    con(|t, ahora| {
        t.leido.get_or_insert(ahora);
    });
}

/// `00948310` entró: la primera vez después del toque y la primera que ve el control recién apretado.
pub fn control(c: Control) {
    con(|t, ahora| {
        t.llamadas += 1;
        t.paso(ahora, (c.accion, c.grupo, c.freno));
        t.primera.get_or_insert((ahora, c));
        if c.nuevo {
            t.nuevo.get_or_insert((ahora, c));
        }
    });
}

/// El juego intentó empezar un tiro.
pub fn intento(i: Intento) {
    con(|t, ahora| {
        if t.intentos.len() < INTENTOS {
            t.intentos.push((ahora, i));
        } else {
            t.de_mas += 1;
        }
    });
}

/// El arma del jugador tiró.
pub fn bala(cuantas: i32) {
    con(|t, ahora| {
        if t.balas.len() < INTENTOS {
            t.balas.push((ahora, cuantas));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_toque_siguiente_cuenta_lo_que_paso_con_el_anterior() {
        let mut r = Rastro::nuevo();
        r.con(|_, _| panic!("sin toque no hay nada que anotar"));
        assert_eq!(r.apretado(), None);
        r.con(|t, _| t.soltado = Some(60));
        let perdido = r.apretado().unwrap();
        assert!(
            perdido.contains("toque 1: soltado 60 ms, leido no"),
            "{perdido}"
        );
        assert!(
            perdido.contains("nuevo no, sin intentos, SIN BALA"),
            "{perdido}"
        );
        r.con(|t, _| {
            let capas = [1, 99, 2];
            t.intentos.push((
                21,
                Intento {
                    grupo: 0x26,
                    empezo: true,
                    capas,
                },
            ));
            t.balas.push((55, 1));
            for (ahora, accion) in [(21, 2), (40, 2), (90, 3)] {
                t.paso(ahora, (accion, 0x26, accion == 3));
            }
        });
        let tirado = r.apretado().unwrap();
        assert!(
            tirado.contains("intento 21 ms (grupo 26 capas [1, 99, 2] empezo 1), bala 55 ms (1), pasos 21:2/26 90:3/26F"),
            "{tirado}"
        );
        assert!(!tirado.contains("SIN BALA"));
    }
}
