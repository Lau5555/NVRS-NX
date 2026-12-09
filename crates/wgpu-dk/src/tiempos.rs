//! `NV_B_GPU_TIEMPOS=1` (medición, no comportamiento del juego): el tiempo de GPU de cada comando
//! de un envío (pasada, cómputo, copia), con timestamps de deko3d antes del primero y después de
//! cada uno. Se leen cuando el fence del envío pasa, se suman por etiqueta (la de la pasada, su
//! medida y si tiene profundidad) y cada 4 s va una línea al log con lo más caro, en ms por envío
//! (en el juego hay un envío por frame).
//!
//! Sólo compila para la consola.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use crate::ffi;
use crate::grabacion::Comando;
use crate::nativo::{self, Nat};

const RANURAS: usize = 8192;
const TAM: usize = 16;

pub(crate) fn on() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("NV_B_GPU_TIEMPOS").is_ok_and(|v| v.trim() == "1"))
}

struct Anillo {
    gpu: u64,
    cpu: usize,
    siguiente: usize,
}

#[derive(Default)]
struct Suma {
    ns: u64,
    veces: u64,
    dibujos: u64,
}

struct Total {
    por_etiqueta: HashMap<String, Suma>,
    envios: u64,
    ns: u64,
    desde: Instant,
}

static ANILLO: Mutex<Option<Anillo>> = Mutex::new(None);
static TOTAL: Mutex<Option<Total>> = Mutex::new(None);
/// Las marcas del envío que se está grabando (las toma `enviado`).
static PENDIENTE: Mutex<Option<Marcas>> = Mutex::new(None);

/// Las marcas de un envío: la primera ranura y, por comando, su etiqueta y sus dibujos.
pub(crate) struct Marcas {
    primera: usize,
    cpu: usize,
    comandos: Vec<(String, u64)>,
}

fn anillo() -> Option<(u64, usize)> {
    let mut a = ANILLO.lock().unwrap();
    if a.is_none() {
        let (_nat, gpu, cpu) = nativo::buffer((RANURAS * TAM) as u64, true)?;
        *a = Some(Anillo { gpu, cpu, siguiente: 0 });
    }
    a.as_ref().map(|a| (a.gpu, a.cpu))
}

/// Al empezar a grabar un envío de `n` comandos: reserva `n + 1` ranuras y pone el primer timestamp.
pub(crate) fn empezar(cmd: Nat, n: usize) -> Option<Marcas> {
    if !on() || n + 1 > RANURAS / 4 {
        return None;
    }
    let (gpu, cpu) = anillo()?;
    let primera = {
        let mut a = ANILLO.lock().unwrap();
        let a = a.as_mut()?;
        if a.siguiente + n + 1 > RANURAS {
            a.siguiente = 0;
        }
        let p = a.siguiente;
        a.siguiente += n + 1;
        p
    };
    unsafe { ffi::dkp_report(nativo::ptr(cmd), ffi::COUNTER_TIMESTAMP, gpu + (primera * TAM) as u64) };
    let _ = gpu;
    Some(Marcas { primera, cpu, comandos: Vec::with_capacity(n) })
}

impl Marcas {
    /// Después de grabar el comando `c`.
    pub(crate) fn despues(&mut self, cmd: Nat, c: &Comando) {
        let Some((gpu, _)) = anillo() else {
            return;
        };
        let ranura = self.primera + self.comandos.len() + 1;
        unsafe { ffi::dkp_report(nativo::ptr(cmd), ffi::COUNTER_TIMESTAMP, gpu + (ranura * TAM) as u64) };
        self.comandos.push(etiqueta(c));
    }

    pub(crate) fn guardar(self) {
        *PENDIENTE.lock().unwrap() = Some(self);
    }
}

fn etiqueta(c: &Comando) -> (String, u64) {
    match c {
        Comando::Pasada(p) => {
            let medida = p
                .colores
                .iter()
                .flatten()
                .next()
                .map(|a| &a.vista)
                .or(p.profundidad.as_ref().map(|d| &d.vista))
                .map(|v| {
                    let mip = v.desc.base_mip_level;
                    ((v.textura.tam.width >> mip).max(1), (v.textura.tam.height >> mip).max(1))
                })
                .unwrap_or((0, 0));
            let dibujos = p
                .ordenes
                .iter()
                .filter(|o| {
                    matches!(
                        o,
                        crate::grabacion::OrdenDePasada::Dibujar { .. } | crate::grabacion::OrdenDePasada::DibujarIndexado { .. }
                    )
                })
                .count() as u64;
            let colores = p.colores.iter().flatten().count();
            (
                format!(
                    "{} {}x{} c{}{}",
                    p.etiqueta.as_deref().unwrap_or("pasada"),
                    medida.0,
                    medida.1,
                    colores,
                    if p.profundidad.is_some() { "+z" } else { "" }
                ),
                dibujos,
            )
        }
        Comando::Computo(_) => ("cómputo".into(), 0),
        _ => ("copias y limpiezas".into(), 0),
    }
}

/// Después de `nativo::enviar`: lee los timestamps cuando la GPU termine ese envío.
pub(crate) fn enviado() {
    let Some(m) = PENDIENTE.lock().unwrap().take() else {
        return;
    };
    nativo::cuando_termine(Box::new(move || leer(m)));
}

fn leer(m: Marcas) {
    // El reloj de la GPU de la Switch no cuenta nanosegundos: ns = marcas * 625 / 384 (como yuzu).
    let ts = |i: usize| unsafe { std::ptr::read_volatile((m.cpu + (m.primera + i) * TAM + 8) as *const u64) } * 625 / 384;
    let mut t = TOTAL.lock().unwrap();
    let t = t.get_or_insert_with(|| Total { por_etiqueta: HashMap::new(), envios: 0, ns: 0, desde: Instant::now() });
    let mut antes = ts(0);
    let inicio = antes;
    for (i, (etiqueta, dibujos)) in m.comandos.into_iter().enumerate() {
        let ahora = ts(i + 1);
        let s = t.por_etiqueta.entry(etiqueta).or_default();
        s.ns += ahora.saturating_sub(antes);
        s.veces += 1;
        s.dibujos += dibujos;
        antes = ahora;
    }
    t.ns += antes.saturating_sub(inicio);
    t.envios += 1;
    if t.desde.elapsed().as_secs() >= 4 && t.envios > 0 {
        let e = t.envios as f64;
        let mut v: Vec<_> = t.por_etiqueta.iter().collect();
        v.sort_by(|a, b| b.1.ns.cmp(&a.1.ns));
        let partes: Vec<String> = v
            .iter()
            .take(14)
            .map(|(k, s)| {
                format!(
                    "{k}: {:.2} ms ({:.1} por envío, {:.0} dibujos c/u)",
                    s.ns as f64 / e / 1e6,
                    s.veces as f64 / e,
                    s.dibujos as f64 / s.veces.max(1) as f64
                )
            })
            .collect();
        crate::marca(&format!(
            "[wgpu-dk] gpu: {} envíos, {:.2} ms de GPU por envío; {}",
            t.envios,
            t.ns as f64 / e / 1e6,
            partes.join(" | ")
        ));
        t.por_etiqueta.clear();
        t.envios = 0;
        t.ns = 0;
        t.desde = Instant::now();
    }
}

// ---- Por dibujo: un timestamp al abrir cada pasada y otro después de cada dibujo. El tiempo de un
// dibujo es la diferencia con la marca anterior (incluye el cambio de estado que lo precede). Se suma
// por pipeline y pasada; cada 4 s, una línea con los más caros, y el WGSL de su fragmento va una vez
// a `gpu-shaders.txt` (para saber qué shader del juego es).

const RANURAS_DIB: usize = 32768;

struct Dib {
    gpu: u64,
    cpu: usize,
    siguiente: usize,
    /// Las marcas del envío en curso: ranura y clave (0 = inicio de pasada).
    actual: Vec<(usize, u64)>,
    /// Lo que dice cada clave: pipeline y medida de la pasada.
    nombres: HashMap<u64, (String, std::sync::Arc<crate::objetos::ShaderDk>)>,
    escritos: std::collections::HashSet<u64>,
}

static DIB: Mutex<Option<Dib>> = Mutex::new(None);
static POR_DIBUJO: Mutex<Option<(HashMap<u64, Suma>, u64)>> = Mutex::new(None);

fn marcar(cmd: Nat, clave: u64) -> Option<()> {
    let mut g = DIB.lock().unwrap();
    if g.is_none() {
        let (_nat, gpu, cpu) = nativo::buffer((RANURAS_DIB * TAM) as u64, true)?;
        *g = Some(Dib { gpu, cpu, siguiente: 0, actual: Vec::new(), nombres: HashMap::new(), escritos: Default::default() });
    }
    let d = g.as_mut()?;
    if d.siguiente >= RANURAS_DIB {
        d.siguiente = 0;
    }
    let r = d.siguiente;
    d.siguiente += 1;
    unsafe { ffi::dkp_report(nativo::ptr(cmd), ffi::COUNTER_TIMESTAMP, d.gpu + (r * TAM) as u64) };
    d.actual.push((r, clave));
    Some(())
}

/// Al abrir una pasada de `ancho`x`alto` (después de `dkp_pass`).
pub(crate) fn pasada_empieza(cmd: Nat, ancho: u32, alto: u32) {
    if on() {
        PASADA.store(u64::from(ancho) << 16 | u64::from(alto), std::sync::atomic::Ordering::Relaxed);
        marcar(cmd, 0);
    }
}

static PASADA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Después de un dibujo con `p`.
pub(crate) fn dibujo_hecho(cmd: Nat, p: &crate::objetos::PipelineDk) {
    if !on() {
        return;
    }
    let medida = PASADA.load(std::sync::atomic::Ordering::Relaxed);
    let clave = (p as *const _ as u64).rotate_left(20) ^ medida | 1;
    {
        let mut g = DIB.lock().unwrap();
        if let Some(d) = g.as_mut() {
            if !d.nombres.contains_key(&clave) {
                if let Some(f) = p.fragmento.as_ref() {
                    let v = p.vertices.as_ref().map_or(0, |v| v.modulo.wgsl.len());
                    let nombre = format!(
                        "{}x{} fs{:08x} ({} B, vs {} B)",
                        medida >> 16,
                        medida & 0xffff,
                        crc(&f.modulo.wgsl),
                        f.modulo.wgsl.len(),
                        v
                    );
                    d.nombres.insert(clave, (nombre, f.modulo.clone()));
                }
            }
        }
    }
    marcar(cmd, clave);
}

fn crc(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Junto con `enviado`: las marcas de dibujo de este envío.
pub(crate) fn dibujos_enviados() {
    let Some(actual) = DIB.lock().unwrap().as_mut().map(|d| std::mem::take(&mut d.actual)) else {
        return;
    };
    if actual.is_empty() {
        return;
    }
    nativo::cuando_termine(Box::new(move || leer_dibujos(actual)));
}

fn leer_dibujos(marcas: Vec<(usize, u64)>) {
    let mut g = DIB.lock().unwrap();
    let Some(d) = g.as_mut() else {
        return;
    };
    let ts = |r: usize| unsafe { std::ptr::read_volatile((d.cpu + r * TAM + 8) as *const u64) } * 625 / 384;
    let mut t = POR_DIBUJO.lock().unwrap();
    let (mapa, envios) = t.get_or_insert_with(|| (HashMap::new(), 0));
    *envios += 1;
    let mut antes = None;
    for &(r, clave) in &marcas {
        let ahora = ts(r);
        if clave != 0 {
            if let Some(a) = antes {
                let s = mapa.entry(clave).or_default();
                s.ns += ahora.saturating_sub(a);
                s.veces += 1;
            }
        }
        antes = Some(ahora);
    }
    if *envios >= 100 {
        let e = *envios as f64;
        let mut v: Vec<_> = mapa.iter().collect();
        v.sort_by(|a, b| b.1.ns.cmp(&a.1.ns));
        let mut partes = Vec::new();
        let mut nuevos = String::new();
        for (k, s) in v.iter().take(12) {
            let (nombre, modulo) = d.nombres.get(k).map(|(n, m)| (n.as_str(), Some(m))).unwrap_or(("?", None));
            partes.push(format!(
                "{nombre}: {:.2} ms ({:.1} dibujos por envío, {:.3} ms c/u)",
                s.ns as f64 / e / 1e6,
                s.veces as f64 / e,
                s.ns as f64 / s.veces.max(1) as f64 / 1e6
            ));
            if let Some(m) = modulo {
                if d.escritos.insert(**k) {
                    nuevos.push_str(&format!("===== {nombre}\n{}\n", m.wgsl));
                }
            }
        }
        crate::marca(&format!("[wgpu-dk] gpu por dibujo ({envios} envíos): {}", partes.join(" | ")));
        if !nuevos.is_empty() {
            use std::io::Write;
            if let Ok(mut f) =
                std::fs::OpenOptions::new().create(true).append(true).open("sdmc:/switch/nv-rs-switch/gpu-shaders.txt")
            {
                let _ = f.write_all(nuevos.as_bytes());
            }
        }
        mapa.clear();
        *envios = 0;
    }
}
