//! Los avisos de diagnóstico del juego en marcha (consola): el hilo que los da los deja en memoria y el del latido los
//! escribe. `eprintln!` va a la SD sin búfer, un acceso por cada pedazo del formato: en el perfil de una pelea (b253)
//! era el 3,4 % del hilo principal con unas 25 líneas en 80 s, cerca de 100 ms cada una.

use std::sync::{Mutex, PoisonError};

/// Cuántos se guardan: si nadie los escribe, los que siguen se cuentan y se pierden.
const MOST: usize = 256;

static WAITING: Mutex<(Vec<String>, u64)> = Mutex::new((Vec::new(), 0));

/// Deja un aviso para el hilo del latido. No toca la SD.
pub fn dejar(aviso: String) {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    if waiting.0.len() < MOST {
        waiting.0.push(aviso);
    } else {
        waiting.1 += 1;
    }
}

/// Los avisos dejados desde la última vez, en orden, y cuántos se perdieron por no entrar.
pub fn sacar() -> (Vec<String>, u64) {
    std::mem::take(&mut *WAITING.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::{dejar, sacar, MOST};

    #[test]
    fn los_avisos_salen_en_orden_y_los_que_no_entran_se_cuentan() {
        let _ = sacar();
        for i in 0..MOST + 3 {
            dejar(i.to_string());
        }
        let (avisos, perdidos) = sacar();
        assert_eq!(avisos.len(), MOST);
        assert_eq!(
            (avisos[0].as_str(), avisos[MOST - 1].as_str()),
            ("0", "255")
        );
        assert_eq!(perdidos, 3);
        assert_eq!(sacar(), (Vec::new(), 0));
    }
}
