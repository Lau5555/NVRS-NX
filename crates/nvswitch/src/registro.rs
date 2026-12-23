//! b230: la cola de `log.txt`. Hasta b229 cada línea abría, escribía y cerraba el archivo en el hilo que la decía: ~60 ms
//! por línea en la SD, con el cuadro esperando (17 pipelines nuevas en un cuadro del casino: más de un segundo). Ahora la
//! línea queda en memoria y un hilo aparte escribe juntas todas las que se juntaron. Sin dependencias del motor: se prueba
//! solo (`rustc --test`).

use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Lo que puede quedar sin escribir. Pasado esto las líneas se descartan y se dice cuántas: un registro no puede llenar la
/// memoria del juego si la SD se cuelga.
const TOPE: usize = 256 << 10;

struct Pendiente {
    texto: String,
    descartadas: u32,
}

pub struct Cola {
    pendiente: Mutex<Pendiente>,
    hay: Condvar,
}

impl Cola {
    pub const fn new() -> Cola {
        Cola { pendiente: Mutex::new(Pendiente { texto: String::new(), descartadas: 0 }), hay: Condvar::new() }
    }

    /// Una línea a la cola; nunca espera a la SD.
    pub fn agregar(&self, linea: &str) {
        let mut p = self.pendiente.lock().unwrap_or_else(|e| e.into_inner());
        if p.texto.len() + linea.len() + 1 > TOPE {
            p.descartadas += 1;
            return;
        }
        p.texto.push_str(linea);
        p.texto.push('\n');
        drop(p);
        self.hay.notify_one();
    }

    /// Todo lo pendiente, en orden (vacío si no hay nada). Quien lo llama tiene que tener tomado el archivo desde antes, para
    /// que dos escritores no crucen el orden.
    pub fn tomar(&self) -> String {
        let mut p = self.pendiente.lock().unwrap_or_else(|e| e.into_inner());
        let mut t = std::mem::take(&mut p.texto);
        if p.descartadas > 0 {
            t.push_str(&format!("[nvhost] bloque 230: {} líneas sin anotar, la SD no daba abasto\n", p.descartadas));
            p.descartadas = 0;
        }
        t
    }

    /// Espera a que haya algo y después `junta` más, para que una ráfaga sea una sola escritura.
    pub fn esperar(&self, junta: Duration) {
        let mut p = self.pendiente.lock().unwrap_or_else(|e| e.into_inner());
        while p.texto.is_empty() && p.descartadas == 0 {
            p = self.hay.wait(p).unwrap_or_else(|e| e.into_inner());
        }
        drop(p);
        std::thread::sleep(junta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn una_rafaga_sale_junta_y_en_orden() {
        let c = Cola::new();
        c.agregar("uno");
        c.agregar("dos");
        c.esperar(Duration::ZERO);
        assert_eq!(c.tomar(), "uno\ndos\n");
        assert_eq!(c.tomar(), "");
    }

    #[test]
    fn pasado_el_tope_descarta_y_lo_dice() {
        let c = Cola::new();
        let larga = "x".repeat(TOPE - 1);
        c.agregar(&larga);
        c.agregar("no entra");
        c.agregar("tampoco");
        let t = c.tomar();
        assert!(t.starts_with(&larga) && t.ends_with("2 líneas sin anotar, la SD no daba abasto\n"), "{}", &t[TOPE - 5..]);
        c.agregar("sigue");
        assert_eq!(c.tomar(), "sigue\n");
    }

    #[test]
    fn varios_hilos_no_pierden_ni_parten_lineas() {
        let c = Arc::new(Cola::new());
        let escritor = {
            let c = c.clone();
            std::thread::spawn(move || {
                let mut todo = String::new();
                while !todo.contains("fin\n") {
                    c.esperar(Duration::from_millis(1));
                    todo.push_str(&c.tomar());
                }
                todo
            })
        };
        let hilos: Vec<_> = (0..4)
            .map(|h| {
                let c = c.clone();
                std::thread::spawn(move || (0..500).for_each(|n| c.agregar(&format!("{h} {n}"))))
            })
            .collect();
        hilos.into_iter().for_each(|h| h.join().unwrap());
        c.agregar("fin");
        let todo = escritor.join().unwrap();
        for h in 0..4 {
            let suyas: Vec<String> = todo.lines().filter(|l| l.starts_with(&format!("{h} "))).map(String::from).collect();
            assert_eq!(suyas, (0..500).map(|n| format!("{h} {n}")).collect::<Vec<_>>());
        }
    }
}
