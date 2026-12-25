//! Switch (b255), «leer por adelantado»: un hilo que lee antes que el principal lo que éste va a leer en las próximas
//! pasadas de dibujo.
//!
//! Con las plantillas de extracción, lo que el principal hace por cada objeto es sobre todo leer memoria salteada: la
//! pasada, la geometría, sus propiedades, sus texturas, sus luces. Cada lectura que no está en caché son cientos de
//! ciclos de espera, y los núcleos de la consola comparten la L2: si otro hilo lee esas líneas un rato antes, el
//! principal las encuentra ahí. Este hilo no calcula ni escribe nada en el juego, así que no puede cambiar lo que se
//! ve; si llega tarde o lee un puntero viejo, sólo se pierde esa ayuda. El principal nunca lo espera.
//!
//! Lee con [`Peek`], que sólo entra en la ventana baja (memoria del heap que vive toda la corrida). No se aleja más de
//! [`ventana`] pasadas del principal, para no echar de la caché lo que todavía no se usó.
//!
//! `NVSW_ADELANTO=192` lo enciende: es la distancia. Apagado desde la b258: en la b257 no sumó nada, ni en celdas ni en
//! pelea. Sólo en Horizon.

use crate::mem::Peek;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// Los lotes (`BSBatchRenderer`) que dibuja un pedido, como mucho.
const LOTES: usize = 8;
/// Pasadas que se anotan de una lista, y tipos de pasada de un lote: topes por si se lee basura.
const POR_LISTA: usize = 4096;
const TIPOS: usize = 1024;
/// Cada cuántas pasadas mira dónde va el principal.
const TANDA: u32 = 16;

#[derive(Clone, Copy)]
struct Pedido {
    memoria: Peek,
    lotes: [u32; LOTES],
    /// Los tipos de pasada que se dibujan ahora.
    desde: u32,
    hasta: u32,
    /// El valor de [`VUELTA`] mientras sirve, y el de [`HECHAS`] al pedirlo.
    vuelta: u32,
    hechas: u32,
}

static PEDIDO: Mutex<Option<Pedido>> = Mutex::new(None);
static TIMBRE: Condvar = Condvar::new();
/// Sube en cada pedido y en cada fin: un pedido con otro número ya no sirve.
static VUELTA: AtomicU32 = AtomicU32::new(0);
/// Las pasadas que el principal ya empezó. Sólo él la escribe.
static HECHAS: AtomicU32 = AtomicU32::new(0);
static LEIDAS: AtomicU64 = AtomicU64::new(0);
static TARDE: AtomicU64 = AtomicU64::new(0);
static PEDIDOS: AtomicU64 = AtomicU64::new(0);
static BASURA: AtomicUsize = AtomicUsize::new(0);
static VIVO: AtomicBool = AtomicBool::new(false);

/// Cuántas pasadas puede ir adelante; 0: apagado.
fn ventana() -> u32 {
    static V: OnceLock<u32> = OnceLock::new();
    *V.get_or_init(|| {
        if !cfg!(target_os = "horizon") {
            return 0;
        }
        let v = std::env::var("NVSW_ADELANTO")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        if v != 0 {
            eprintln!("[adelanto] distancia {v} pasadas");
            let hilo = std::thread::Builder::new()
                .name("adelanto".into())
                .stack_size(256 << 10)
                .spawn(cuerpo);
            VIVO.store(hilo.is_ok(), Relaxed);
        }
        v
    })
}

/// El principal va a dibujar los `lotes` (direcciones de `BSBatchRenderer`), tipos de pasada `desde..=hasta`.
pub fn pedir(e: &crate::Engine, lotes: &[u32], desde: u32, hasta: u32) {
    if ventana() == 0 || !VIVO.load(Relaxed) {
        return;
    }
    let Some(memoria) = e.mem.vistazo() else {
        return;
    };
    let mut p = Pedido {
        memoria,
        lotes: [0; LOTES],
        desde,
        hasta,
        vuelta: VUELTA.fetch_add(1, Relaxed).wrapping_add(1),
        hechas: HECHAS.load(Relaxed),
    };
    let mut hay = false;
    for (sitio, &lote) in p.lotes.iter_mut().zip(lotes) {
        *sitio = lote;
        hay |= lote != 0
            && (memoria.word(lote + 0x2c) & 0xffff != 0 || memoria.word(lote + 0x30) != 0);
    }
    if !hay {
        return;
    }
    *PEDIDO.lock().unwrap_or_else(PoisonError::into_inner) = Some(p);
    TIMBRE.notify_one();
}

/// El principal terminó de dibujar lo pedido.
pub fn fin() {
    if VIVO.load(Relaxed) {
        VUELTA.fetch_add(1, Relaxed);
    }
}

/// El principal empieza una pasada.
#[inline(always)]
pub fn una_pasada() {
    HECHAS.store(HECHAS.load(Relaxed).wrapping_add(1), Relaxed);
}

fn cuerpo() {
    let mut items = Vec::with_capacity(POR_LISTA);
    loop {
        let p = {
            let mut g = PEDIDO.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if let Some(p) = g.take() {
                    break p;
                }
                g = TIMBRE.wait(g).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let ancho = ventana();
        recorrer(&p, &mut items, |leidas| loop {
            if VUELTA.load(Relaxed) != p.vuelta {
                return Paso::Basta;
            }
            #[allow(clippy::cast_possible_wrap)] // una distancia con signo
            let ventaja = leidas.wrapping_sub(HECHAS.load(Relaxed).wrapping_sub(p.hechas)) as i32;
            if ventaja < 0 {
                return Paso::Tarde;
            }
            if ventaja.unsigned_abs() < ancho {
                return Paso::Lee;
            }
            std::thread::sleep(Duration::from_micros(100));
        });
        let n = PEDIDOS.fetch_add(1, Relaxed) + 1;
        if n % 65_536 == 0 {
            eprintln!(
                "[adelanto] {n} pedidos: {} pasadas leídas, {} tarde",
                LEIDAS.load(Relaxed),
                TARDE.load(Relaxed)
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Paso {
    Lee,
    /// El principal ya pasó por acá: se saltean hasta alcanzarlo.
    Tarde,
    Basta,
}

/// Recorre las pasadas del pedido en el orden en que se dibujan, lote por lote.
fn recorrer(p: &Pedido, items: &mut Vec<u32>, mut paso: impl FnMut(u32) -> Paso) {
    let m = p.memoria;
    let mut cuenta = 0u32;
    let mut ahora = Paso::Lee;
    let mut nada = 0u32;
    for lote in p.lotes.into_iter().filter(|&l| l != 0) {
        let mut activo = lote + 0x2c;
        for _ in 0..TIPOS {
            let tipo = m.word(activo) & 0xffff;
            if tipo > p.hasta {
                break;
            }
            if tipo != 0 && tipo >= p.desde {
                if let Some(grupo) = grupo_de(m, lote, tipo) {
                    for lista in 0..5u32 {
                        let en = m
                            .word(lote + 8)
                            .wrapping_add(grupo.wrapping_mul(0x68))
                            .wrapping_add(lista * 0x14);
                        // Primero los nodos: el principal los va soltando a medida que dibuja.
                        items.clear();
                        let mut nodo = m.word(en.wrapping_add(4));
                        while nodo != 0 && items.len() < POR_LISTA {
                            items.push(m.word(nodo.wrapping_add(8)));
                            nodo = m.word(nodo);
                        }
                        for &pasada in items.iter() {
                            if cuenta % TANDA == 0 {
                                ahora = paso(cuenta);
                                if ahora == Paso::Basta {
                                    BASURA.store(nada as usize, Relaxed);
                                    return;
                                }
                            }
                            cuenta += 1;
                            if ahora == Paso::Lee {
                                nada ^= leer_pasada(m, pasada);
                                LEIDAS.fetch_add(1, Relaxed);
                            } else {
                                TARDE.fetch_add(1, Relaxed);
                            }
                        }
                    }
                }
            }
            activo = m.word(activo.wrapping_add(4));
            if activo == 0 {
                break;
            }
        }
    }
    // Lo leído se usa en algo, para que el compilador no saque las lecturas.
    BASURA.store(nada as usize, Relaxed);
}

/// El grupo del tipo de pasada `tipo` (el mapa del lote en +0xc: cubetas en +4, tabla en +8; nodo: sigue, clave, valor).
fn grupo_de(m: Peek, lote: u32, tipo: u32) -> Option<u32> {
    let (cubetas, tabla) = (m.word(lote + 0x10), m.word(lote + 0x14));
    if cubetas == 0 || cubetas > 0x4000 || tabla == 0 {
        return None;
    }
    let mut nodo = m.word(tabla + 4 * (tipo % cubetas));
    for _ in 0..256 {
        if nodo == 0 {
            return None;
        }
        if m.word(nodo.wrapping_add(4)) == tipo {
            return Some(m.word(nodo.wrapping_add(8)) & 0xffff);
        }
        nodo = m.word(nodo);
    }
    None
}

/// Lee lo que `try_extract_or_capture` (`engine-typed/src/draw/extract.rs`) mira de una pasada.
fn leer_pasada(m: Peek, pasada: u32) -> u32 {
    let w = |a: u32, mas: u32| {
        if a == 0 {
            0
        } else {
            m.word(a.wrapping_add(mas))
        }
    };
    let geometria = w(pasada, 0);
    if geometria == 0 {
        return 0;
    }
    let mut x = w(geometria, 0) ^ w(geometria, 0x40) ^ w(geometria, 0x68) ^ w(geometria, 0x90);
    x ^= w(w(geometria, 0x20), 0) ^ w(w(geometria, 0x9c), 0x18);
    let propiedad = w(geometria, 0xa8);
    x ^= w(propiedad, 0x20) ^ w(propiedad, 0x6c) ^ w(propiedad, 0xa8);
    for k in 0..6 {
        x ^= w(w(propiedad, 0xac + 4 * k), 0);
    }
    let datos = w(geometria, 0xb8);
    let malla = w(datos, 0x34);
    x ^= w(datos, 0x0c) ^ w(malla, 0x34) ^ w(malla, 0x48);
    let piel = w(geometria, 0xbc);
    x ^= w(piel, 8) ^ w(piel, 0x34);
    let (cuantas, luces) = ((w(pasada, 8) >> 8) & 0xff, w(pasada, 0xc));
    for k in 0..cuantas.min(8) {
        let de_escena = w(luces, 4 * k);
        let luz = w(de_escena, 0xf8);
        x ^= w(de_escena, 0xd0) ^ w(luz, 0x8c) ^ w(luz, 0xc4) ^ w(luz, 0xf0);
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOTE: u32 = 0x2_0000;

    /// Una memoria con un lote de dos tipos de pasada (5: tres pasadas en la lista 1; 9: una en la 0).
    fn escena() -> Vec<u8> {
        let mut m = vec![0u8; 0x6_0000];
        let mut pon =
            |a: u32, v: u32| m[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
        pon(LOTE + 8, 0x3_0000);
        pon(LOTE + 0x10, 7);
        pon(LOTE + 0x14, 0x2_1000);
        pon(LOTE + 0x2c, 5);
        pon(LOTE + 0x30, 0x2_2000);
        pon(0x2_2000, 9);
        for (nodo, tipo, grupo) in [(0x2_3000, 5u32, 1), (0x2_3100, 9, 0)] {
            pon(0x2_1000 + 4 * (tipo % 7), nodo);
            pon(nodo + 4, tipo);
            pon(nodo + 8, grupo);
        }
        pon(0x3_0000 + 0x68 + 0x14 + 4, 0x4_0000);
        for k in 0..3 {
            let nodo = 0x4_0000 + 0x10 * k;
            pon(nodo, if k < 2 { nodo + 0x10 } else { 0 });
            pon(nodo + 8, 0x5_0000 + 0x10 * k);
            pon(0x5_0000 + 0x10 * k, 0x5_1000);
        }
        pon(0x3_0000 + 4, 0x4_1000);
        pon(0x4_1000 + 8, 0x5_0100);
        m
    }

    fn pedido(m: &[u8], desde: u32, hasta: u32) -> Pedido {
        let mut lotes = [0; LOTES];
        lotes[1] = LOTE;
        Pedido {
            memoria: Peek::of(m),
            lotes,
            desde,
            hasta,
            vuelta: 0,
            hechas: 0,
        }
    }

    /// Recorre las pasadas de los tipos pedidos y nada más, y para cuando se le dice.
    #[test]
    fn walks_the_passes_of_the_types_asked() {
        let m = escena();
        let vistas = |desde, hasta, tope: u32| {
            let mut items = Vec::new();
            let antes = LEIDAS.load(Relaxed);
            let mut veces = 0;
            recorrer(&pedido(&m, desde, hasta), &mut items, |_| {
                veces += 1;
                if veces > tope {
                    Paso::Basta
                } else {
                    Paso::Lee
                }
            });
            LEIDAS.load(Relaxed) - antes
        };
        assert_eq!(vistas(1, 0x2f1, 99), 4);
        assert_eq!(vistas(1, 8, 99), 3);
        assert_eq!(vistas(6, 0x2f1, 99), 1);
        assert_eq!(vistas(1, 0x2f1, 0), 0);
    }

    /// Punteros a cualquier lado y listas en círculo: termina y no lee fuera.
    #[test]
    fn garbage_ends() {
        let mut m = escena();
        m[0x4_0020..0x4_0024].copy_from_slice(&0x4_0000u32.to_le_bytes());
        m[0x5_0000..0x5_0004].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
        m[0x2_2004..0x2_2008].copy_from_slice(&(LOTE + 0x2c).to_le_bytes());
        let mut items = Vec::new();
        let mut veces = 0;
        recorrer(&pedido(&m, 1, 0x2f1), &mut items, |_| {
            veces += 1;
            if veces > 2000 {
                Paso::Basta
            } else {
                Paso::Tarde
            }
        });
        assert_eq!(leer_pasada(Peek::of(&m), 0x7fff_0000), 0);
    }
}
