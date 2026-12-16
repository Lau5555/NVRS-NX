//! Bloque 44 (Switch, diagnóstico de la fase B, no para jugar): `NVSW_CONFLICTOS=1`, junto con
//! `NVSW_MEM_CHECADA=1` (que manda toda lectura y escritura por el camino con tabla,
//! [`crate::mem`]). Mientras el ayudante de dibujo tiene un trabajo en curso ([`empieza`] al
//! mandarlo, [`termina`] al final del trabajo), se anota cada línea de 32 bytes que lee el ayudante
//! y cada una que escribe otro hilo (el principal o los de carga).
//!
//! Hay conflicto cuando una línea la lee el ayudante y la escribe otro hilo en el mismo trabajo, en
//! cualquier orden: el ayudante leyó un valor que el otro hilo cambió (o iba a cambiar) mientras
//! dibujaba. Es lo que tiene que cubrir el paquete del corte para que el principal siga de largo.
//! Cada conflicto nuevo (por línea y lado, los primeros [`MAX`]) va a
//! `sdmc:/switch/nv-rs-switch/conflictos.txt` con la pila nativa del hilo que lo encuentra, anclada
//! en [`crate::mem::native_trace_to_file`] como la traza de fallos (se resuelve con `addr2line`
//! contra el ELF).
//!
//! Sin la variable, un `AtomicBool` en falso: el camino con tabla sólo lo prueba cuando la lectura
//! sin tabla está apagada.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Líneas de 32 bytes.
const LINE_BITS: u32 = 5;
/// Hasta el final del heap bajo (`HEAP_LOW_END`): más arriba están las pilas y la TLS de los
/// ayudantes (área de la plataforma), que no se comparten.
const END: u32 = 0x7e00_0000;
const WORDS: usize = (END >> LINE_BITS) as usize / 64;
/// Conflictos anotados como mucho (cada uno con su pila).
const MAX: u32 = 300;

static PEDIDO: AtomicU8 = AtomicU8::new(2);
static ACTIVO: AtomicBool = AtomicBool::new(false);
static TRABAJOS: AtomicU32 = AtomicU32::new(0);
static ANOTADOS: AtomicU32 = AtomicU32::new(0);
static LEIDAS: OnceLock<Box<[AtomicU64]>> = OnceLock::new();
static ESCRITAS: OnceLock<Box<[AtomicU64]>> = OnceLock::new();
static VISTOS: Mutex<Vec<(bool, u32)>> = Mutex::new(Vec::new());

/// Si el diagnóstico está pedido.
pub fn on() -> bool {
    let mut p = PEDIDO.load(Relaxed);
    if p == 2 {
        p = u8::from(std::env::var("NVSW_CONFLICTOS").is_ok_and(|v| v.trim() == "1"));
        PEDIDO.store(p, Relaxed);
        if p == 1 {
            eprintln!("[engine-core] bloque 44: NVSW_CONFLICTOS=1 (líneas de 32 bytes del ayudante contra los otros hilos)");
        }
    }
    p == 1
}

/// Si hay un trabajo del ayudante en curso (la única prueba del camino de memoria).
#[inline(always)]
pub fn activo() -> bool {
    ACTIVO.load(Relaxed)
}

fn tabla(t: &'static OnceLock<Box<[AtomicU64]>>) -> &'static [AtomicU64] {
    t.get_or_init(|| (0..WORDS).map(|_| AtomicU64::new(0)).collect())
}

/// El principal manda un trabajo al ayudante: las dos tablas en cero y el diagnóstico activo.
pub fn empieza() {
    if !on() || ANOTADOS.load(Relaxed) >= MAX {
        return;
    }
    for t in [tabla(&LEIDAS), tabla(&ESCRITAS)] {
        for w in t {
            w.store(0, Relaxed);
        }
    }
    let n = TRABAJOS.fetch_add(1, Relaxed);
    if n % 300 == 0 {
        anotar_texto(&format!("trabajo {n}"));
    }
    ACTIVO.store(true, Relaxed);
}

/// El trabajo del ayudante terminó.
pub fn termina() {
    ACTIVO.store(false, Relaxed);
}

/// Marca las líneas de `[a, a + n)` en `mia` y devuelve la primera que ya estaba en `otra`.
fn marcar(a: u32, n: usize, mia: &'static OnceLock<Box<[AtomicU64]>>, otra: &'static OnceLock<Box<[AtomicU64]>>) -> Option<u32> {
    if a >= END {
        return None;
    }
    let (mia, otra) = (tabla(mia), tabla(otra));
    let last = a.saturating_add(n.max(1) as u32 - 1).min(END - 1);
    let mut hallada = None;
    for line in (a >> LINE_BITS)..=(last >> LINE_BITS) {
        let (w, bit) = ((line / 64) as usize, 1u64 << (line % 64));
        if mia[w].load(Relaxed) & bit == 0 {
            mia[w].fetch_or(bit, Relaxed);
        }
        if hallada.is_none() && otra[w].load(Relaxed) & bit != 0 {
            hallada = Some(line << LINE_BITS);
        }
    }
    hallada
}

/// Una lectura del ayudante con un trabajo en curso.
#[cold]
#[inline(never)]
pub fn lectura(a: u32, n: usize) {
    if let Some(line) = marcar(a, n, &LEIDAS, &ESCRITAS) {
        conflicto(false, line, a);
    }
}

/// Una escritura de otro hilo con un trabajo del ayudante en curso.
#[cold]
#[inline(never)]
pub fn escritura(a: u32, n: usize) {
    if let Some(line) = marcar(a, n, &ESCRITAS, &LEIDAS) {
        conflicto(true, line, a);
    }
}

fn conflicto(escribe: bool, line: u32, a: u32) {
    if ANOTADOS.load(Relaxed) >= MAX {
        return;
    }
    {
        let mut v = VISTOS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if v.contains(&(escribe, line)) {
            return;
        }
        v.push((escribe, line));
    }
    ANOTADOS.fetch_add(1, Relaxed);
    let que = if escribe {
        "otro hilo escribe lo que el ayudante ya leyó"
    } else {
        "el ayudante lee lo que otro hilo ya escribió"
    };
    let pila = pila_nativa();
    let mut linea = format!(
        "conflicto {a:08x} (línea {line:08x}): {que}; hilo {:?}; ancla native_trace_to_file={:#x} pila",
        std::thread::current().name().unwrap_or("?"),
        crate::mem::native_trace_to_file as *const () as usize
    );
    for ip in &pila {
        linea.push_str(&format!(" {ip:#x}"));
    }
    anotar_texto(&linea);
}

fn anotar_texto(linea: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("sdmc:/switch/nv-rs-switch/conflictos.txt")
    {
        let _ = writeln!(f, "{linea}");
    }
}

/// Las direcciones de vuelta nativas de este hilo (las primeras 40), como la traza de fallos.
fn pila_nativa() -> Vec<usize> {
    use std::os::raw::{c_int, c_void};
    extern "C" {
        fn _Unwind_Backtrace(
            trace: extern "C" fn(*mut c_void, *mut c_void) -> c_int,
            arg: *mut c_void,
        ) -> c_int;
        fn _Unwind_GetIP(ctx: *mut c_void) -> usize;
    }
    extern "C" fn each(ctx: *mut c_void, arg: *mut c_void) -> c_int {
        // SAFETY: `arg` is the `Vec` below, alive for the walk.
        let ips = unsafe { &mut *(arg as *mut Vec<usize>) };
        // SAFETY: `ctx` is the unwinder's context for this frame.
        ips.push(unsafe { _Unwind_GetIP(ctx) });
        if ips.len() >= 40 {
            5 // _URC_END_OF_STACK
        } else {
            0 // _URC_NO_REASON
        }
    }
    let mut ips: Vec<usize> = Vec::with_capacity(40);
    // SAFETY: `each` only pushes into `ips`.
    unsafe { _Unwind_Backtrace(each, &mut ips as *mut Vec<usize> as *mut c_void) };
    ips
}
