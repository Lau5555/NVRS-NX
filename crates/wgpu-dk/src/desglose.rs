//! nv-rs switch b199: dónde se va el tiempo de un pipeline lento.
//!
//! En la prueba manual de b197 dos pipelines creados al primer uso tardaron 2059 y 2219 ms y el
//! informe de d3d9-wgpu los puso enteros en «pipelines» (0 ms en módulos): el tiempo está dentro de
//! [`crate::pipelines::crear`]. UAM compiló dos programas en 2,0 s; el resto no tenía desglose.
//!
//! Cada creación lleva un [`Desglose`] por referencia (sin `thread_local`, que el uam de la consola
//! no tolera: bloque 86) y, si tarda al menos `NVSW_PIPE_LENTO_MS` (50 por omisión; `off` lo
//! apaga), deja una línea `[pipe199]` en el log. No cambia qué se compila ni el orden: sólo mide.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// El umbral de la línea por pipeline; `None`: apagado.
static UMBRAL: LazyLock<Option<Duration>> = LazyLock::new(|| {
    match std::env::var("NVSW_PIPE_LENTO_MS").as_deref().map(str::trim) {
        Ok("off") => None,
        Ok(v) => Some(Duration::from_millis(v.parse().unwrap_or(50))),
        Err(_) => Some(Duration::from_millis(50)),
    }
});

static LENTOS: AtomicU32 = AtomicU32::new(0);
static LENTOS_US: AtomicU64 = AtomicU64::new(0);
static SECUENCIA: AtomicU32 = AtomicU32::new(0);

/// Lo que pasó al crear un pipeline. Un solo hilo lo usa (el que crea el pipeline).
#[derive(Default)]
pub(crate) struct Desglose {
    /// Etapas resueltas por la caché previa a naga: en memoria, de la SD, o por naga.
    pub previa_mem: Cell<u8>,
    pub previa_sd: Cell<u8>,
    pub previa_naga: Cell<u8>,
    /// Programas DKSH: ya hechos en esta corrida, leídos de la caché de la SD, compilados por UAM.
    pub dksh_mem: Cell<u8>,
    pub dksh_sd: Cell<u8>,
    pub dksh_uam: Cell<u8>,
    /// Lecturas de la SD (aciertos y faltas de ambas cachés).
    pub sd_lee: Cell<Duration>,
    /// naga: overrides, validación y escritura del GLSL.
    pub naga: Cell<Duration>,
    /// Esperando el turno de UAM (otro hilo compilando) y compilando.
    pub uam_espera: Cell<Duration>,
    pub uam: Cell<Duration>,
    /// Escrituras de la SD (temporal y renombre) de ambas cachés.
    pub sd_escribe: Cell<Duration>,
    /// Esperando los candados de las cachés (`STATS`, `MEMORIA`, `HECHOS`).
    pub candados: Cell<Duration>,
    /// `dkp_pipeline` / `dkp_compute_pipeline`: memoria de código y estado de deko3d.
    pub objeto: Cell<Duration>,
}

impl Desglose {
    pub fn sumar(c: &Cell<Duration>, d: Duration) {
        c.set(c.get() + d);
    }
    pub fn uno(c: &Cell<u8>) {
        c.set(c.get().saturating_add(1));
    }

    /// Lo medido en `c` con lo que tardó `f`.
    pub fn medir<R>(c: &Cell<Duration>, f: impl FnOnce() -> R) -> R {
        let t = Instant::now();
        let r = f();
        Self::sumar(c, t.elapsed());
        r
    }

    /// La línea del log si la creación pasó el umbral, y la cuenta de lentos.
    pub fn informar(&self, que: &str, ok: bool, total: Duration) {
        let Some(umbral) = *UMBRAL else { return };
        if total < umbral {
            return;
        }
        LENTOS.fetch_add(1, Ordering::Relaxed);
        LENTOS_US.fetch_add(total.as_micros() as u64, Ordering::Relaxed);
        let n = SECUENCIA.fetch_add(1, Ordering::Relaxed) + 1;
        let medido = self.sd_lee.get()
            + self.naga.get()
            + self.uam_espera.get()
            + self.uam.get()
            + self.sd_escribe.get()
            + self.candados.get()
            + self.objeto.get();
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let hilo = std::thread::current();
        crate::marca(&format!(
            "[pipe199] n={n} {que} {} total={:.1} hilo={} previa={}/{}/{} dksh={}/{}/{} \
             sd_lee={:.1} naga={:.1} uam_espera={:.1} uam={:.1} sd_escribe={:.1} candados={:.1} objeto={:.1} resto={:.1}",
            if ok { "ok" } else { "fallo" },
            ms(total),
            hilo.name().unwrap_or("?"),
            self.previa_mem.get(),
            self.previa_sd.get(),
            self.previa_naga.get(),
            self.dksh_mem.get(),
            self.dksh_sd.get(),
            self.dksh_uam.get(),
            ms(self.sd_lee.get()),
            ms(self.naga.get()),
            ms(self.uam_espera.get()),
            ms(self.uam.get()),
            ms(self.sd_escribe.get()),
            ms(self.candados.get()),
            ms(self.objeto.get()),
            ms(total.saturating_sub(medido)),
        ));
    }
}

/// Toma `m` y suma la espera a los candados de `d`.
pub(crate) fn tomar<'a, T>(m: &'a Mutex<T>, d: Option<&Desglose>) -> MutexGuard<'a, T> {
    let t = Instant::now();
    let g = m.lock().unwrap();
    if let Some(d) = d {
        Desglose::sumar(&d.candados, t.elapsed());
    }
    g
}

/// Creaciones que pasaron el umbral en esta corrida y sus segundos (para la línea de `hecho`).
pub(crate) fn resumen() -> (u32, f64) {
    (LENTOS.load(Ordering::Relaxed), LENTOS_US.load(Ordering::Relaxed) as f64 / 1e6)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn suma_y_cuenta() {
        let d = Desglose::default();
        Desglose::sumar(&d.uam, Duration::from_millis(3));
        Desglose::sumar(&d.uam, Duration::from_millis(4));
        assert_eq!(d.uam.get(), Duration::from_millis(7));
        for _ in 0..300 {
            Desglose::uno(&d.dksh_uam);
        }
        assert_eq!(d.dksh_uam.get(), u8::MAX);
        let r = Desglose::medir(&d.naga, || 5);
        assert_eq!(r, 5);
        let m = Mutex::new(1);
        assert_eq!(*tomar(&m, Some(&d)), 1);
        assert_eq!(*tomar(&m, None), 1);
    }
}
