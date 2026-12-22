//! Bloque 172. Reloj común para HID, XInput, main y Present. El latido escribe fuera del candado.
//! La siguiente presentación puede corresponder a un cuadro anterior al movimiento.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Default)]
struct Ventana {
    muestras: u64,
    consultas: u64,
    giros: u64,
    aplazados: u64,
    // Máximo en ms y número de frame de main en cada pico.
    hid: (u64, u64),
    consulta: (u64, u64),
    edad: (u64, u64),
    giro: (u64, u64),
    present: (u64, u64),
    n_present: u64,
    swaps: u64,
    perdidos: u64,
    total: (u64, u64),
    // Tramos del mismo giro que produjo el máximo total.
    tramos: [u64; 3],
}

#[derive(Default)]
struct Medida {
    frame: u64,
    hid: Option<u64>,
    consulta: Option<u64>,
    present: Option<u64>,
    referencia: Option<[i16; 2]>,
    cambio: Option<u64>,
    ventana: Ventana,
    pendiente: Option<Giro>,
    cola: [Option<(u32, Giro, u64)>; 16],
    jugador: Jugador,
}

/// b201: el retraso hasta el cuadro que muestra el giro. El juego mueve al jugador (`0086f940`)
/// antes de leer el mando (`0086f390`), así que lo leído en un cuadro se usa en el siguiente. Las
/// medidas de arriba siguen la lectura; éstas siguen el stick que usa el jugador
/// ([`consumir`], justo antes de cada cuadro de `main`) hasta el swap de ese mismo cuadro.
#[derive(Default)]
struct Jugador {
    referencia: Option<[i16; 2]>,
    cambio: Option<u64>,
    /// Cuándo se leyó de HID lo que el juego guardó en su última lectura.
    hid_guardado: Option<u64>,
    pendiente: Option<Giro>,
    cola: [Option<(u32, Giro, u64)>; 16],
    v: VentanaJugador,
}

#[derive(Default)]
struct VentanaJugador {
    cuadros: u64,
    frescos: u64,
    edad_suma: u64,
    edad: u64,
    giros: u64,
    swaps: u64,
    total_suma: u64,
    total: (u64, u64),
    tramos: [u64; 3],
}

fn distancia(a: [i16; 2], b: [i16; 2]) -> u16 {
    a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1]))
}

impl Jugador {
    fn muestra(&mut self, t: u64, stick: [i16; 2]) {
        let Some(referencia) = self.referencia else { return };
        if distancia(referencia, stick) >= 4096 {
            self.cambio.get_or_insert(t);
        } else {
            self.cambio = None;
        }
    }

    fn consumir(&mut self, t: u64, main: u64, stick: [i16; 2], hid: Option<u64>) {
        self.v.cuadros += 1;
        if let Some(hid) = hid {
            let edad = t.saturating_sub(hid);
            self.v.edad_suma += edad;
            self.v.edad = self.v.edad.max(edad);
        }
        let referencia = *self.referencia.get_or_insert(stick);
        // Con la lectura guardada, un cambio reciente todavía no llegó al jugador: sigue pendiente.
        if distancia(referencia, stick) >= 4096 {
            if let Some(hid) = self.cambio.take() {
                self.v.giros += 1;
                self.pendiente = Some(Giro { hid, lectura: t, main });
            }
            self.referencia = Some(stick);
        }
    }

    fn enviar(&mut self, numero: u32, t: u64) {
        self.cola[numero as usize % 16] = self.pendiente.take().map(|g| (numero, g, t));
    }

    fn swap(&mut self, numero: u32, t: u64) {
        let slot = &mut self.cola[numero as usize % 16];
        if !matches!(slot, Some((id, _, _)) if *id == numero) {
            return;
        }
        let Some((_, g, envio)) = slot.take() else { return };
        let total = t.saturating_sub(g.hid);
        self.v.swaps += 1;
        self.v.total_suma += total;
        if total >= self.v.total.0 {
            self.v.total = (total, g.main);
            self.v.tramos = [g.lectura.saturating_sub(g.hid), envio.saturating_sub(g.lectura), t.saturating_sub(envio)];
        }
    }
}

fn pico(max: &mut (u64, u64), ms: u64, frame: u64) {
    if ms > max.0 {
        *max = (ms, frame);
    }
}

struct Giro {
    hid: u64,
    lectura: u64,
    main: u64,
}

impl Medida {
    fn enviar(&mut self, numero: u32, t: u64) {
        self.jugador.enviar(numero, t);
        let slot = &mut self.cola[numero as usize % 16];
        if slot.is_some() {
            self.ventana.perdidos += 1;
        }
        *slot = self.pendiente.take().map(|g| (numero, g, t));
    }

    fn swap(&mut self, numero: u32, t: u64) {
        self.jugador.swap(numero, t);
        let slot = &mut self.cola[numero as usize % 16];
        if !matches!(slot,Some((id,_,_)) if *id==numero) {
            return;
        }
        let Some((_, g, envio)) = slot.take() else {
            return;
        };
        let v = &mut self.ventana;
        v.swaps += 1;
        let total = t.saturating_sub(g.hid);
        if total >= v.total.0 {
            v.total = (total, g.main);
            v.tramos = [g.lectura - g.hid, envio - g.lectura, t - envio];
        }
    }

    fn muestra(&mut self, t: u64, stick: [i16; 2]) {
        self.jugador.muestra(t, stick);
        let v = &mut self.ventana;
        v.muestras += 1;
        if let Some(antes) = self.hid.replace(t) {
            pico(&mut v.hid, t.saturating_sub(antes), self.frame);
        }
        // Cambio respecto de la última posición entregada al juego. Ignorar ruido pequeño.
        let anterior = *self.referencia.get_or_insert(stick);
        if anterior[0]
            .abs_diff(stick[0])
            .max(anterior[1].abs_diff(stick[1]))
            >= 4096
        {
            self.cambio.get_or_insert(t);
        } else {
            self.cambio = None;
        }
    }

    fn leer(&mut self, t: u64, stick: [i16; 2], aplazados: u32) {
        let v = &mut self.ventana;
        v.consultas += 1;
        v.aplazados += u64::from(aplazados.count_ones());
        if let Some(antes) = self.consulta.replace(t) {
            pico(&mut v.consulta, t.saturating_sub(antes), self.frame);
        }
        if let Some(antes) = self.hid {
            pico(&mut v.edad, t.saturating_sub(antes), self.frame);
        }
        if let Some(antes) = self.cambio.take() {
            v.giros += 1;
            self.pendiente.get_or_insert(Giro {
                hid: antes,
                lectura: t,
                main: self.frame,
            });
            pico(&mut v.giro, t.saturating_sub(antes), self.frame);
        }
        self.referencia = Some(stick);
    }
}

static RELOJ: OnceLock<(Instant, Mutex<Medida>)> = OnceLock::new();

pub fn iniciar() {
    RELOJ.get_or_init(|| (Instant::now(), Mutex::new(Medida::default())));
}

fn anotar(f: impl FnOnce(&mut Medida, u64)) {
    if let Some((inicio, datos)) = RELOJ.get() {
        if let Ok(mut m) = datos.lock() {
            f(&mut m, inicio.elapsed().as_millis() as u64);
        }
    }
}

pub fn muestra(stick: [i16; 2]) {
    anotar(|m, t| m.muestra(t, stick));
}

pub fn leer(stick: [i16; 2], aplazados: u32) {
    anotar(|m, t| m.leer(t, stick, aplazados));
}

/// b201: `Controls::Poll` guardó la última muestra de HID en el estado del juego.
pub fn guardado() {
    anotar(|m, _| m.jugador.hid_guardado = m.hid);
}

/// b201: empieza un cuadro de `main` y el jugador va a usar `stick`; `fresco` si se acaba de copiar
/// la última muestra de HID, si no es lo que guardó la lectura del cuadro anterior.
pub fn consumir(stick: [i16; 2], fresco: bool) {
    anotar(|m, t| {
        let hid = if fresco { m.hid } else { m.jugador.hid_guardado };
        m.jugador.v.frescos += u64::from(fresco);
        let main = m.frame;
        m.jugador.consumir(t, main, stick, hid);
    });
}

pub fn frame(numero: u64) {
    anotar(|m, _| m.frame = numero);
}

pub fn presentado(numero: u64) {
    anotar(|m, t| {
        if let Some(antes) = m.present.replace(t) {
            pico(&mut m.ventana.present, t.saturating_sub(antes), m.frame);
        }
        m.ventana.n_present = numero;
    });
}

pub fn enviar(numero: u32) {
    anotar(|m, t| m.enviar(numero, t));
}
pub fn swap(numero: u32) {
    anotar(|m, t| m.swap(numero, t));
}

pub fn resumen() -> Option<String> {
    let (inicio, datos) = RELOJ.get()?;
    let (frame, v, j) = {
        let mut m = datos.lock().ok()?;
        (m.frame, std::mem::take(&mut m.ventana), std::mem::take(&mut m.jugador.v))
    };
    Some(format!(
        "[pad173] t={} main={frame} perf={} hid={} xinput={} giros={} aplazados={} max_ms@main hid={}@{} xinput={}@{} edad={}@{} giro={}@{} present={}@{} swaps={} perdidos={} hid_swap={}@{} tramos_ms={}/{}/{} \
         jug_cuadros={} jug_frescos={} jug_edad_med={} jug_edad_max={} jug_giros={} jug_swaps={} jug_suma={} jug_max={}@{} jug_tramos={}/{}/{}",
        inicio.elapsed().as_millis(), v.n_present, v.muestras, v.consultas, v.giros, v.aplazados,
        v.hid.0, v.hid.1, v.consulta.0, v.consulta.1, v.edad.0, v.edad.1,
        v.giro.0, v.giro.1, v.present.0, v.present.1,v.swaps,v.perdidos,v.total.0,v.total.1,v.tramos[0],v.tramos[1],v.tramos[2],
        j.cuadros, j.frescos, j.edad_suma / j.cuadros.max(1), j.edad, j.giros, j.swaps, j.total_suma,
        j.total.0, j.total.1, j.tramos[0], j.tramos[1], j.tramos[2]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlaciona_el_envio_aunque_cambie_la_ventana() {
        let mut m = Medida::default();
        m.muestra(0, [0, 0]);
        m.muestra(10, [8000, 0]);
        m.leer(25, [8000, 0], 0);
        m.enviar(0, 30);
        m.ventana = Ventana::default();
        m.swap(u32::MAX, 31);
        m.swap(16, 32);
        assert_eq!(m.ventana.swaps, 0);
        m.swap(0, 80);
        m.swap(0, 90);
        assert_eq!(m.ventana.swaps, 1);
        assert_eq!(m.ventana.total.0, 70);
        assert_eq!(m.ventana.tramos, [15, 5, 50]);
    }

    /// El giro llega a HID en 10, el juego lo lee en 50 y presenta en 90 un cuadro que todavía no lo
    /// usa; el jugador lo usa en 100 y se ve en 190. Con el stick fresco se usa en el cuadro anterior.
    #[test]
    fn el_jugador_usa_la_lectura_del_cuadro_anterior() {
        let mut m = Medida::default();
        m.muestra(0, [0, 0]);
        m.jugador.consumir(0, 0, [0, 0], Some(0));
        m.muestra(10, [9000, 0]);
        m.jugador.consumir(20, 1, [0, 0], Some(0));
        m.leer(50, [9000, 0], 0);
        m.enviar(1, 80);
        m.swap(1, 90);
        assert_eq!((m.ventana.total.0, m.jugador.v.swaps), (80, 0));
        m.muestra(95, [9000, 0]);
        m.jugador.consumir(100, 2, [9000, 0], Some(50));
        m.enviar(2, 170);
        m.swap(2, 190);
        assert_eq!((m.jugador.v.giros, m.jugador.v.swaps), (1, 1));
        assert_eq!(m.jugador.v.total, (180, 2));
        assert_eq!(m.jugador.v.tramos, [90, 70, 20]);
        assert_eq!((m.jugador.v.edad, m.jugador.v.edad_suma), (50, 70));

        let mut m = Medida::default();
        m.muestra(0, [0, 0]);
        m.jugador.consumir(0, 0, [0, 0], Some(0));
        m.muestra(10, [9000, 0]);
        m.jugador.consumir(20, 1, [9000, 0], Some(10));
        m.enviar(1, 80);
        m.swap(1, 90);
        assert_eq!(m.jugador.v.total, (80, 1));
    }

    #[test]
    fn un_envio_sin_swap_caduca() {
        let mut m = Medida::default();
        m.muestra(0, [0, 0]);
        m.muestra(1, [8000, 0]);
        m.leer(2, [8000, 0], 0);
        m.enviar(1, 3);
        m.enviar(17, 4);
        m.swap(17, 5);
        assert_eq!(m.ventana.perdidos, 1);
        assert_eq!(m.ventana.swaps, 0);
    }

    #[test]
    fn distingue_espera_del_juego_de_muestra_vieja() {
        let mut m = Medida::default();
        m.muestra(0, [0, 0]);
        m.leer(2, [0, 0], 0);
        m.frame = 8;
        m.muestra(10, [5000, 0]);
        m.muestra(70, [20000, 0]);
        m.leer(75, [20000, 0], 3);
        assert_eq!(m.ventana.giro, (65, 8));
        assert_eq!(m.ventana.edad, (5, 8));
        assert_eq!(m.ventana.consulta, (73, 8));
        assert_eq!(m.ventana.hid, (60, 8));
        assert_eq!(m.ventana.aplazados, 2);
    }

    #[test]
    fn descarta_giro_revertido_y_conserva_el_pendiente_entre_ventanas() {
        let mut m = Medida::default();
        m.muestra(0, [0, i16::MIN]);
        m.muestra(10, [0, i16::MAX]);
        m.muestra(20, [0, i16::MIN]);
        m.leer(21, [0, i16::MIN], 0);
        assert_eq!(m.ventana.giros, 0);
        m.muestra(30, [0, i16::MAX]);
        m.ventana = Ventana::default();
        m.leer(50, [0, i16::MAX], 0);
        assert_eq!(m.ventana.giro.0, 20);
    }
}
