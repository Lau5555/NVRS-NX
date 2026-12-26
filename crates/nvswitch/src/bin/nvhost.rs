//! nvhost: arranca el juego en la Switch por el host de nv-rs (`crates/host`), no sólo el camino
//! de dibujo de `nvswitch`.
//!
//! Reusa lo que `nvswitch` ya resolvió para Horizon: `compat.rs` (los `__wrap_*`, `sysconf`,
//! `getrandom`, `pread`/`pwrite`, `_init`/`_fini` y el puntero de hilo antes del primer
//! `thread_local!`) y su `build.rs` (libnx, `sysbase`, `c`, `m`, `gcc`). La ventana la registra la
//! capa de plataforma (`engine-platform`'s `d3d9real/horizon_window.rs`: el NWindow por defecto
//! como panel).
//!
//! La copia del juego se elige con `NV_DATA` (el `Data` de la instalación). Sin la variable, la
//! ruta de las pruebas en Ryujinx, cuyo `sdmc:` es una carpeta de la PC:
//! `sdmc:/switch/fnv-game-link/Data`. En la consola, `sdmc:/nvforever/Data`.
//!
//! Sin teclado ni pad todavía: el juego corre sus frames con la entrada en cero, que es lo que
//! hace falta para ver si arranca y dibuja. Los logs van a `sdmc:/switch/nv-rs-switch/log.txt`,
//! porque un NRO lanzado desde el hbmenu no tiene stdout.

use std::path::{Path, PathBuf};

/// El heap del proceso, contado: los bytes vivos y su pico. Las corridas 49 y 50 murieron
/// cargando un exterior con una asignación de 512 KiB y otra de 200 KiB que el heap no dio, y el
/// número de memoria de `svcGetInfo` que dice el latido es el del sistema entero (3.185 de 3.189
/// MiB desde el frame 0): sin estos dos no hay forma de saber cuánto tenía el heap ni cuánto le
/// faltaba.
#[cfg(target_os = "horizon")]
mod heap {
    use crate::bloques::Bloques;
    use std::alloc::{GlobalAlloc, Layout};
    use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

    /// Los bytes vivos del heap del proceso y el pico que llegó a tener.
    static LIVE: AtomicU64 = AtomicU64::new(0);
    static PEAK: AtomicU64 = AtomicU64::new(0);
    /// La reserva de emergencia ([`hold_reserve`]): su bloque, hasta que se suelta.
    static RESERVE: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
    /// Los bytes que toma la reserva, y los MiB que se dicen en el log del arranque.
    const RESERVE_BYTES: usize = 64 << 20;
    pub const RESERVE_MIB: u64 = (RESERVE_BYTES >> 20) as u64;

    pub struct Counted;

    /// Toma la reserva: 64 MiB del heap guardados para soltarlos en la primera asignación que no
    /// entre (y reintentarla). La corrida 53 murió en `rust_oom` desde el hilo del audio
    /// (`ds_mix::mixer::Voice::fed_by`) con 687 MB de heap vivos, y sin un byte que soltar no quedó
    /// ni el tamaño que faltaba.
    pub fn hold_reserve() {
        let layout = Layout::from_size_align(RESERVE_BYTES, 4096).expect("reserva alineada");
        // SAFETY: el bloque de la reserva, liberado una sola vez en `release_reserve`.
        let p = unsafe { std::alloc::alloc(layout) };
        if !p.is_null() {
            RESERVE.store(p, Ordering::SeqCst);
        }
    }

    /// Suelta la reserva si todavía está, y dice si había algo que soltar.
    pub fn release_reserve() -> bool {
        let p = RESERVE.swap(std::ptr::null_mut(), Ordering::SeqCst);
        if p.is_null() {
            return false;
        }
        let layout = Layout::from_size_align(RESERVE_BYTES, 4096).expect("reserva alineada");
        // SAFETY: el bloque lo dio `hold_reserve` con esta misma disposición y ya no está en la
        // reserva; pasa por este asignador para que el contador de vivos baje.
        unsafe { std::alloc::dealloc(p, layout) };
        true
    }

    /// La reserva de emergencia, en la asignación que no entró: se dice el tamaño (sin asignar nada
    /// para escribirlo), se suelta la reserva y se reintenta una vez.
    unsafe fn retry(layout: Layout, zeroed: bool) -> *mut u8 {
        said_out_of_memory(layout.size());
        if !release_reserve() {
            return std::ptr::null_mut();
        }
        // SAFETY: el contrato del asignador del sistema con la misma disposición.
        let p = if zeroed {
            unsafe { Bloques.alloc_zeroed(layout) }
        } else {
            unsafe { Bloques.alloc(layout) }
        };
        if !p.is_null() {
            grown(layout.size() as u64);
        }
        p
    }

    /// La línea de la asignación que no entró, escrita sin asignar nada: pedir memoria para
    /// contarlo es justo lo que no hay. Va por `write` a stderr, que en Horizon escribe sin buffer
    /// y queda en `stderr.txt`.
    fn said_out_of_memory(bytes: usize) {
        let mut buf = [0u8; 200];
        let mut n = put(&mut buf, b"[nvhost] sin memoria: pedi ");
        n += put_u64(&mut buf[n..], bytes as u64);
        n += put(&mut buf[n..], b" B (vivos ");
        n += put_u64(&mut buf[n..], LIVE.load(Ordering::Relaxed));
        n += put(&mut buf[n..], b" B, pico ");
        n += put_u64(&mut buf[n..], PEAK.load(Ordering::Relaxed));
        n += put(&mut buf[n..], b" B, frame ");
        n += put_u64(&mut buf[n..], crate::FRAMES_SEEN.load(Ordering::Relaxed));
        n += put(&mut buf[n..], b")\n");
        unsafe extern "C" {
            fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize;
        }
        // SAFETY: un `write` del búfer de la pila y de su largo.
        let _ = unsafe { write(2, buf.as_ptr().cast(), n) };
    }

    /// Copia lo que quepa de `text` en `buf` y devuelve los bytes copiados.
    fn put(buf: &mut [u8], text: &[u8]) -> usize {
        let n = text.len().min(buf.len());
        buf[..n].copy_from_slice(&text[..n]);
        n
    }

    /// Escribe `value` en decimal al comienzo de `buf` y devuelve los bytes que puso.
    fn put_u64(buf: &mut [u8], value: u64) -> usize {
        let mut tmp = [0u8; 20];
        let mut i = tmp.len();
        let mut v = value;
        loop {
            i -= 1;
            tmp[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        put(buf, &tmp[i..])
    }

    /// Los bytes vivos y el pico, en bytes.
    pub fn live() -> (u64, u64) {
        (LIVE.load(Ordering::Relaxed), PEAK.load(Ordering::Relaxed))
    }

    /// Bloque 148: la cuenta de bytes vivos es diagnóstico (bloque 54) y ahora viene apagada: cada
    /// asignación del proceso, desde los tres núcleos, tocaba dos atómicos compartidos (la línea de
    /// caché salta entre núcleos) y nunca se midió cuánto costaba. `NVSW_CONTAR_MEMORIA=1` en
    /// `entorno.txt` la enciende (cuenta desde ese momento).
    static CONTAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub fn contar(si: bool) {
        CONTAR.store(si, Ordering::Relaxed);
    }

    /// Suma `n` bytes vivos, y sube el pico si hace falta.
    #[inline]
    fn grown(n: u64) {
        if !CONTAR.load(Ordering::Relaxed) {
            return;
        }
        let live = LIVE.fetch_add(n, Ordering::Relaxed) + n;
        PEAK.fetch_max(live, Ordering::Relaxed);
    }

    /// Resta `n` bytes vivos.
    #[inline]
    fn freed(n: u64) {
        if !CONTAR.load(Ordering::Relaxed) {
            return;
        }
        // Encendida a mitad de corrida, un bloque de antes no se contó: sin bajar de cero.
        let _ = LIVE.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| Some(v.saturating_sub(n)));
    }

    // SAFETY: cada llamada va al asignador del sistema con los mismos argumentos que recibió; lo
    // único que se añade son los dos contadores.
    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: el contrato de `alloc` se cumple tal cual.
            let p = unsafe { Bloques.alloc(layout) };
            if !p.is_null() {
                grown(layout.size() as u64);
                return p;
            }
            // SAFETY: la misma disposición que recibió esta llamada.
            unsafe { retry(layout, false) }
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            // SAFETY: el contrato de `alloc_zeroed` se cumple tal cual.
            let p = unsafe { Bloques.alloc_zeroed(layout) };
            if !p.is_null() {
                grown(layout.size() as u64);
                return p;
            }
            // SAFETY: la misma disposición que recibió esta llamada.
            unsafe { retry(layout, true) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            // SAFETY: el contrato de `realloc` se cumple tal cual.
            let p = unsafe { Bloques.realloc(ptr, layout, new_size) };
            if !p.is_null() {
                freed(layout.size() as u64);
                grown(new_size as u64);
                return p;
            }
            // Un `Vec` que crece es este camino (el hilo del audio de la corrida 53): se dice el
            // tamaño, se suelta la reserva y se reintenta con el bloque viejo, que sigue siendo
            // del llamador si el reintento tampoco entra.
            said_out_of_memory(new_size);
            if !release_reserve() {
                return std::ptr::null_mut();
            }
            // SAFETY: el bloque y su disposición son los que dio este asignador.
            let p = unsafe { Bloques.realloc(ptr, layout, new_size) };
            if !p.is_null() {
                freed(layout.size() as u64);
                grown(new_size as u64);
            }
            p
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            freed(layout.size() as u64);
            // SAFETY: el bloque y su disposición son los que dio este asignador.
            unsafe { Bloques.dealloc(ptr, layout) }
        }
    }

    #[global_allocator]
    static HEAP: Counted = Counted;
}

/// Los bytes vivos del heap y su pico (nada donde no se cuenta).
#[cfg(not(target_os = "horizon"))]
fn heap_live() -> (u64, u64) {
    (0, 0)
}

#[cfg(target_os = "horizon")]
fn heap_live() -> (u64, u64) {
    heap::live()
}

/// Suelta la reserva de emergencia: lo llama `compat` cuando una pila de hilo no entró.
#[cfg(target_os = "horizon")]
fn soltar_reserva() {
    heap::release_reserve();
}

/// El bloque de `scripts/patch.py` con el que se compiló: `log.txt` dice cuál corre, para no
/// mirar la corrida de un build viejo creyendo que es la última.
#[cfg(target_os = "horizon")]
const PARCHE: u32 = 259;

/// Bloque 73: la memoria de transferencia de nvdrv (`__nx_nv_transfermem_size`, weak en libnx con
/// 8 MiB). nvservices guarda ahí lo de cada handle de nvmap, y deko3d hace un `DkMemBlock` por
/// textura: el 72 murió en `dkMemBlockCreate` con 1.781 bloques vivos al cambiar de celda.
#[cfg(target_os = "horizon")]
#[unsafe(no_mangle)]
static __nx_nv_transfermem_size: u32 = 64 << 20;

/// Los símbolos del target de Horizon (`--wrap`) y los que std necesita (sysconf, getrandom,
/// pread).
#[cfg(target_os = "horizon")]
#[path = "../compat.rs"]
mod compat;

/// b236: los bloques chicos guardados por hilo.
#[cfg(target_os = "horizon")]
#[path = "../bloques.rs"]
mod bloques;

/// b207: la ruta de medición (`ruta.txt`).
#[cfg(target_os = "horizon")]
#[path = "../ruta.rs"]
mod ruta;

/// b230: la cola de `log.txt`.
#[cfg(target_os = "horizon")]
#[path = "../registro.rs"]
mod registro;

/// El archivo de marcas del puerto: `log`, `log_al_archivo` y las marcas de la capa deko3d —que
/// llegan por [`d3d9_wgpu::nativo::log_sink`]— escriben por acá, así el tope y el formato son de un solo
/// lugar. Se abre y se cierra por línea: en la SD un archivo abierto para escritura es exclusivo y
/// nadie más puede abrirlo (el FTP de sys-agent contestaba «Device or resource busy»), que es
/// justo lo que hace falta para leer el log mientras el juego corre.
#[cfg(target_os = "horizon")]
mod log_file {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    /// El archivo de marcas. El directorio ya existe en la SD (ver [`Log::open`]).
    const PATH: &str = "sdmc:/switch/nv-rs-switch/log.txt";
    /// Pasado este tamaño el archivo escribe una sola línea diciéndolo y no anota más: una corrida
    /// que compila todos los shaders deja miles de líneas, y lo que hay para entonces es lo que la
    /// SD devuelve después de una muerte de todos modos. La línea que lo dice es la última.
    const LIMIT: u64 = 1 << 20;

    struct Log {
        /// Bytes del archivo, leídos de él al empezar.
        written: u64,
        /// Ya avisó que pasó [`LIMIT`].
        full: bool,
        /// b258: lo que no se pudo escribir porque otro tenía el archivo abierto (leerlo desde la PC alcanza). Va con lo
        /// siguiente; antes se perdía, y una ruta terminada parecía colgada.
        pendiente: String,
    }

    /// Tope de [`Log::pendiente`]: pasado esto se pierde lo nuevo, como antes.
    const PENDIENTE: usize = 256 << 10;

    impl Log {
        fn open() -> Log {
            // Sin `create_dir_all`: newlib llama a `mkdir` sin comprobar el índice que devuelve
            // `FindDevice`, y con la lista de dispositivos cambiando justo ahí ese índice es -1 y
            // el proceso cae leyendo `devoptab_list[-1]`.
            let written = std::fs::metadata(PATH).map_or(0, |meta| meta.len());
            Log { written, full: false, pendiente: String::new() }
        }
    }

    static OPEN: Mutex<Option<Log>> = Mutex::new(None);
    static COLA: super::registro::Cola = super::registro::Cola::new();
    /// Ya hay un hilo que escribe la cola ([`en_segundo_plano`]).
    static APARTE: AtomicBool = AtomicBool::new(false);

    /// Una línea al registro: en el acto hasta que arranca el hilo aparte; después, a la cola.
    pub fn write(line: &str) {
        if APARTE.load(Ordering::Acquire) {
            COLA.agregar(line);
            return;
        }
        // Un pánico con el archivo tomado no puede callar las líneas que vienen.
        let mut slot = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        escribir(&mut slot, line);
    }

    /// b230: desde acá las líneas las escribe un hilo propio, juntas cada 200 ms como mucho, y `aviso.txt` (una copia de lo
    /// mismo) no se escribe más. `NVSW_LOG_DIRECTO=1` deja todo como antes. Un cierre ordenado y un pánico vuelcan lo que
    /// falte; si el proceso muere de golpe se pierden las líneas de los últimos 200 ms.
    pub fn en_segundo_plano() {
        if std::env::var("NVSW_LOG_DIRECTO").is_ok_and(|v| v.trim() == "1") {
            return;
        }
        let hilo = std::thread::Builder::new().name("nv-registro".into()).spawn(|| loop {
            COLA.esperar(std::time::Duration::from_millis(200));
            let mut slot = OPEN.lock().unwrap_or_else(|e| e.into_inner());
            volcar_en(&mut slot);
        });
        if hilo.is_err() {
            return;
        }
        unsafe extern "C" {
            fn atexit(f: extern "C" fn()) -> i32;
        }
        extern "C" fn al_salir() {
            volcar();
        }
        // SAFETY: `al_salir` es una función del binario, sin argumentos ni pánicos.
        unsafe { atexit(al_salir) };
        APARTE.store(true, Ordering::Release);
        d3d9_wgpu::sink::sin_copia();
    }

    fn volcar_en(slot: &mut Option<Log>) {
        let texto = COLA.tomar();
        if !texto.is_empty() {
            escribir(slot, texto.trim_end_matches('\n'));
        }
    }

    /// Lo que falte escribir, desde este hilo. Espera el archivo hasta un segundo: quien entra en pánico puede tenerlo.
    pub fn volcar() {
        for _ in 0..100 {
            match OPEN.try_lock() {
                Ok(mut slot) => return volcar_en(&mut slot),
                Err(std::sync::TryLockError::Poisoned(e)) => return volcar_en(&mut e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
    }

    /// Una o varias líneas al archivo, volcadas en el acto.
    fn escribir(slot: &mut Option<Log>, line: &str) {
        let log = slot.get_or_insert_with(Log::open);
        if log.full {
            return;
        }
        let line = if log.written > LIMIT {
            log.full = true;
            format!("[nvhost] {PATH} pasó los {} MiB: no se anotan más líneas", LIMIT >> 20)
        } else {
            let mut todo = std::mem::take(&mut log.pendiente);
            todo.push_str(line);
            todo
        };
        let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(PATH)
        else {
            if line.len() < PENDIENTE {
                log.pendiente = line;
                log.pendiente.push('\n');
            }
            return;
        };
        if writeln!(file, "{line}").is_ok() && file.flush().is_ok() {
            log.written += line.len() as u64 + 1;
        }
    }

    /// Que las marcas de la capa deko3d vengan acá: se llama antes de que exista el primer
    /// pipeline.
    pub fn install() {
        d3d9_wgpu::nativo::log_sink::install(write);
        // Lo que el backend de dibujo dice (`d3d9_wgpu::say`: un frame que el juego no ve) va
        // también acá: `aviso.txt` se lee cuando el proceso cerró, `log.txt` se lee en vivo.
        d3d9_wgpu::sink::install(write);
    }
}

/// Una línea de log: al archivo junto al NRO en la consola y a stdout (que en Horizon llega al log
/// del emulador como `|G|`), a stdout en el equipo.
fn log(message: &str) {
    println!("{message}");
    #[cfg(target_os = "horizon")]
    {
        // `log` es lo primero que escribe el binario, así que la capa deko3d ya tiene su escritor
        // antes del primer pipeline (la instalación es idempotente: la primera es la que vale).
        log_file::install();
        log_file::write(message);
    }
}

/// Los pánicos de un NRO mueren en un diálogo del sistema sin dejar rastro: que queden en el
/// archivo con su mensaje y su ubicación.
#[cfg(target_os = "horizon")]
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        log(&format!("[nvhost] PÁNICO: {info}"));
        log_file::volcar();
    }));
}

/// El perfilador del motor (`NV_PROFILE`) contesta «¿dónde está el juego?» cuando un frame no
/// termina: un hilo propio mira cada milisegundo la fase, el hilo del juego que tiene el motor y
/// las funciones del exe del tope de su pila, y cada pocos segundos imprime una tabla. Sus líneas
/// van por `stdout`, que un NRO lanzado desde el hbmenu no manda a ningún archivo: el descriptor 1
/// va a `profile.txt` de la SD (se lee cuando el proceso cerró: fsdev no publica un archivo
/// abierto, igual que `stderr.txt`).
#[cfg(target_os = "horizon")]
fn perfilador_a_la_sd() {
    // Apagado salvo que la SD tenga `perfil.txt`: el perfilador toma una muestra por milisegundo
    // y encarece cada `Engine::call`, y una corrida normal no lo quiere (el arranque se mide sin
    // él). Crear `sdmc:/switch/nv-rs-switch/perfil.txt` y lanzar el juego lo enciende.
    if !std::path::Path::new("sdmc:/switch/nv-rs-switch/perfil.txt").exists() {
        return;
    }
    // Antes de `Host::start`: `Engine::new` lee `NV_PROFILE` una sola vez.
    std::env::set_var("NV_PROFILE", "1");
    std::env::set_var("NV_PROFILE_SECONDS", "3");
    std::env::set_var("NV_PROFILE_TOP", "15");
    // Sin caminar la pila nativa: en esta plataforma no hay tabla de desenrollado que la lea.
    std::env::set_var("NV_PROFILE_STACK", "0");
    // Sin `create_dir_all`: el directorio ya está en la SD.
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("sdmc:/switch/nv-rs-switch/profile.txt")
    else {
        return;
    };
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn dup2(old: i32, new: i32) -> i32;
        }
        let fd = file.as_raw_fd();
        // SAFETY: `dup2` sobre el descriptor 1 del propio proceso; después el descriptor propio se
        // cierra y el 1 sigue con el mismo archivo abierto.
        unsafe {
            dup2(fd, 1);
        }
        drop(file);
    }
}

/// Los frames de `main` que terminaron: lo que mira el latido.
#[cfg(target_os = "horizon")]
static FRAMES_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Bloque 63: los hilos invitados que este bucle ya dijo en `log.txt` (una línea cada vez que el
/// juego crea más).
#[cfg(target_os = "horizon")]
static HILOS_VISTOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Una línea sólo al archivo del log (el latido no ensucia `profile.txt`).
#[cfg(target_os = "horizon")]
fn log_al_archivo(message: &str) {
    log_file::write(message);
}

// libnx's `svcGetInfo`, the kernel's own numbers of the process (it answers 0 on success).
#[cfg(target_os = "horizon")]
unsafe extern "C" {
    fn svcGetInfo(out: *mut u64, id: u32, handle: u32, id1: u64) -> u32;
}

/// The process's memory, for the heartbeat: `(usada, total)` in MiB, from
/// `InfoType_UsedMemorySize` and `InfoType_TotalMemorySize`. The `Out of Memory` wgpu answered in
/// run 46 came from a heap the exterior world fills, and without the number there is no telling how
/// much was left nor when it ran out.
#[cfg(target_os = "horizon")]
fn memoria_usada() -> Option<(u64, u64)> {
    /// libnx's `CUR_PROCESS_HANDLE`.
    const CUR_PROCESS: u32 = 0xFFFF_8001;
    /// `InfoType_TotalMemorySize` and `InfoType_UsedMemorySize`.
    const TOTAL: u32 = 6;
    const USED: u32 = 7;
    let mut usada = 0u64;
    let mut total = 0u64;
    // SAFETY: two queries of the process's own numbers into locals.
    let ok = unsafe { svcGetInfo(&mut usada, USED, CUR_PROCESS, 0) } == 0
        && unsafe { svcGetInfo(&mut total, TOTAL, CUR_PROCESS, 0) } == 0;
    (ok && total > 0).then(|| (usada >> 20, total >> 20))
}

#[cfg(not(target_os = "horizon"))]
fn memoria_usada() -> Option<(u64, u64)> {
    None
}

/// SHA-256, para decir en el log qué binario corre. Va acá y no en una crate porque el NRO sólo
/// trae lo que necesita, y esto son 40 líneas sin dependencias ni asignaciones por bloque.
#[cfg(target_os = "horizon")]
struct Sha256 {
    estado: [u32; 8],
    largo: u64,
    resto: Vec<u8>,
}

#[cfg(target_os = "horizon")]
impl Sha256 {
    fn new() -> Self {
        Sha256 {
            estado: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            largo: 0,
            resto: Vec::new(),
        }
    }

    fn update(&mut self, mut datos: &[u8]) {
        self.largo += datos.len() as u64;
        if !self.resto.is_empty() {
            let toma = (64 - self.resto.len()).min(datos.len());
            self.resto.extend_from_slice(&datos[..toma]);
            datos = &datos[toma..];
            if self.resto.len() == 64 {
                let bloque: [u8; 64] = self.resto[..].try_into().unwrap();
                self.bloque(&bloque);
                self.resto.clear();
            }
        }
        while datos.len() >= 64 {
            let bloque: [u8; 64] = datos[..64].try_into().unwrap();
            self.bloque(&bloque);
            datos = &datos[64..];
        }
        self.resto.extend_from_slice(datos);
    }

    fn bloque(&mut self, bloque: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                bloque[i * 4],
                bloque[i * 4 + 1],
                bloque[i * 4 + 2],
                bloque[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut h = self.estado;
        for i in 0..64 {
            let s1 = h[4].rotate_right(6) ^ h[4].rotate_right(11) ^ h[4].rotate_right(25);
            let ch = (h[4] & h[5]) ^ (!h[4] & h[6]);
            let t1 = h[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = h[0].rotate_right(2) ^ h[0].rotate_right(13) ^ h[0].rotate_right(22);
            let maj = (h[0] & h[1]) ^ (h[0] & h[2]) ^ (h[1] & h[2]);
            let t2 = s0.wrapping_add(maj);
            h[7] = h[6];
            h[6] = h[5];
            h[5] = h[4];
            h[4] = h[3].wrapping_add(t1);
            h[3] = h[2];
            h[2] = h[1];
            h[1] = h[0];
            h[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            self.estado[i] = self.estado[i].wrapping_add(h[i]);
        }
    }

    fn hex(mut self) -> String {
        let bits = self.largo.wrapping_mul(8);
        let mut relleno = std::mem::take(&mut self.resto);
        relleno.push(0x80);
        let usados = relleno.len() % 64;
        let faltan = if usados <= 56 { 56 - usados } else { 120 - usados };
        relleno.extend(std::iter::repeat(0).take(faltan));
        relleno.extend_from_slice(&bits.to_be_bytes());
        for trozo in relleno.chunks_exact(64) {
            let bloque: [u8; 64] = trozo.try_into().unwrap();
            self.bloque(&bloque);
        }
        let mut dicho = String::with_capacity(64);
        for palabra in self.estado {
            dicho.push_str(&format!("{palabra:08x}"));
        }
        dicho
    }
}

/// El sha256 del NRO que está corriendo, leído de la SD (`sdmc:/switch/nvswitch.nro`, que es donde
/// lo deja el `STOR` del FTP). Cuesta una lectura completa del archivo —unos segundos en la SD— y a
/// cambio la corrida dice en `log.txt` que el binario es el que se verificó, no otro.
#[cfg(target_os = "horizon")]
fn sha_del_nro() -> String {
    use std::io::Read;
    const RUTA: &str = "sdmc:/switch/nvswitch.nro";
    let Ok(mut file) = std::fs::File::open(RUTA) else {
        return format!("{RUTA}: no se pudo abrir");
    };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut total = 0u64;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                h.update(&buf[..n]);
                total += n as u64;
            }
            Err(e) => return format!("{RUTA}: error leyendo ({e}) tras {total} B"),
        }
    }
    format!("{} ({total} B)", h.hex())
}

/// b250: quién tiene la memoria. La partida del 24/12 con la b248 bajó de 1225 a 384 MiB libres en cinco minutos y
/// los números que había (texturas, búferes y espejos de lectura, en `NV_D3D9 wgpu: memoria`) explican la mitad.
/// Sin [`heap_libre`]: `mallinfo` recorre lo libre con el candado de malloc tomado, y esta línea sale del hilo
/// principal. Ese número lo da el latido.
#[cfg(target_os = "horizon")]
fn memoria_por_duenio(e: &engine_core::Engine, frame: u64) -> String {
    unsafe extern "C" {
        fn dkp_live(out: *mut u64);
    }
    let mut placa = [0u64; 2];
    // SAFETY: `dkp_live` (`wgpu-dk/native/bridge.c`) escribe dos números y sólo lee contadores.
    unsafe { dkp_live(placa.as_mut_ptr()) };
    let (sonidos, bytes) = host::sound_kept_bytes(e);
    format!(
        "[nvhost] b250: memoria; placa {} MiB en {} bloques; sonidos {} MiB en {sonidos}; ventana del juego: tope {} MiB, por dar {} MiB (frame {frame})",
        placa[1] >> 20,
        placa[0],
        bytes >> 20,
        e.mem.heap_top() >> 20,
        e.mem.heap_available() >> 20,
    )
}

/// Bloque 168: lo que le queda libre al heap de newlib, para la línea del 115. El kernel cuenta
/// el heap entero como usado desde el arranque («3185 de 3189 MiB»), así que el latido no dice
/// cuánto queda; la partida del 18/12 se cerró a la hora sin un número que mostrara cómo se llenó.
/// `mallinfo` da lo asignado (`uordblks`) y lo libre dentro de lo que ya pidió (`fordblks`); lo que
/// el heap todavía no pidió (`arena` contra el bloque de libnx) también está libre.
#[cfg(target_os = "horizon")]
fn heap_libre() -> String {
    #[repr(C)]
    struct Mallinfo {
        arena: usize,
        ordblks: usize,
        smblks: usize,
        hblks: usize,
        hblkhd: usize,
        usmblks: usize,
        fsmblks: usize,
        uordblks: usize,
        fordblks: usize,
        keepcost: usize,
    }
    unsafe extern "C" {
        fn mallinfo() -> Mallinfo;
        static fake_heap_start: *const u8;
        static fake_heap_end: *const u8;
    }
    let antes = std::time::Instant::now();
    // SAFETY: `mallinfo` toma el candado de malloc y sólo lee; los símbolos los deja libnx.
    let (m, ini, fin) = unsafe { (mallinfo(), fake_heap_start as usize, fake_heap_end as usize) };
    // Mientras dura, los demás hilos que piden memoria esperan: que el registro diga cuánto es.
    let us = antes.elapsed().as_micros();
    let total = fin.saturating_sub(ini);
    let libre = total.saturating_sub(m.arena) + m.fordblks;
    format!(
        ", heap libre {} MiB (en uso {} de {} MiB; contarlo tomó {us} us)",
        libre >> 20,
        m.uordblks >> 20,
        total >> 20
    )
}

/// El techo de la memoria del proceso en una línea del arranque: el bloque que libnx le dio al
/// heap (`fake_heap_start`..`fake_heap_end`) y los números del kernel. La corrida 53 agotó el heap
/// (687 MB vivos, `rust_oom` desde el hilo del audio) y el latido decía «3185 de 3189 MiB» desde el
/// frame 0: `svcSetHeapSize` cuenta el bloque entero como usado, así que sin su tamaño no se sabe
/// cuánto le quedaba al juego.
#[cfg(target_os = "horizon")]
fn techo_de_memoria() -> String {
    unsafe extern "C" {
        static fake_heap_start: *const u8;
        static fake_heap_end: *const u8;
    }
    // SAFETY: dos símbolos de newlib que libnx deja puestos en el arranque, antes de `main`.
    let (ini, fin) = unsafe { (fake_heap_start as usize, fake_heap_end as usize) };
    let heap = if fin > ini { (fin - ini) as u64 >> 20 } else { 0 };
    let (usada, total) = memoria_usada().unwrap_or((0, 0));
    format!(
        "[nvhost] memoria del proceso: heap {heap} MiB (0x{ini:x} a 0x{fin:x}), proceso {usada} de {total} MiB, reserva de emergencia {} MiB",
        heap::RESERVE_MIB
    )
}

/// The heartbeat's words for it (empty where the kernel does not say), with the process heap's
/// live bytes and peak: the two numbers the exterior's load needs (runs 49 and 50 died there with
/// 512 KiB and 200 KiB asked, and nothing said how much the heap had).
/// Bloque 115: la temperatura de la placa y del SoC (`ts`, TMP451), los relojes que la consola
/// tiene de verdad (`clkrst`: CPU, GPU y memoria) y la batería (`psm`). Para ver si las corridas
/// seguidas se calientan y bajan, y si el modo rápido del 111 deja los relojes de fábrica al salir.
#[cfg(target_os = "horizon")]
mod telemetria {
    use std::sync::OnceLock;
    unsafe extern "C" {
        fn tsInitialize() -> u32;
        fn tsOpenSession(s: *mut [u64; 4], device_code: u32) -> u32;
        fn tsSessionGetTemperature(s: *mut [u64; 4], t: *mut f32) -> u32;
        fn clkrstInitialize() -> u32;
        fn clkrstOpenSession(s: *mut [u64; 4], module: u32, unk: u32) -> u32;
        fn clkrstGetClockRate(s: *mut [u64; 4], hz: *mut u32) -> u32;
        fn psmInitialize() -> u32;
        fn psmGetBatteryChargePercentage(out: *mut u32) -> u32;
    }
    struct Sesiones {
        ts: [Option<[u64; 4]>; 2],
        clk: [Option<[u64; 4]>; 3],
        psm: bool,
    }
    // Las sesiones son handles del kernel: se usan desde el hilo del latido, de a una vez.
    unsafe impl Send for Sesiones {}
    unsafe impl Sync for Sesiones {}
    static S: OnceLock<std::sync::Mutex<Sesiones>> = OnceLock::new();

    fn abrir() -> Sesiones {
        let mut s = Sesiones { ts: [None, None], clk: [None, None, None], psm: false };
        unsafe {
            if tsInitialize() == 0 {
                for (i, code) in [0x4100_0001u32, 0x4100_0002].into_iter().enumerate() {
                    let mut b = [0u64; 4];
                    if tsOpenSession(&mut b, code) == 0 {
                        s.ts[i] = Some(b);
                    }
                }
            }
            if clkrstInitialize() == 0 {
                for (i, m) in [0x4000_0001u32, 0x4000_0002, 0x4000_0039].into_iter().enumerate() {
                    let mut b = [0u64; 4];
                    if clkrstOpenSession(&mut b, m, 3) == 0 {
                        s.clk[i] = Some(b);
                    }
                }
            }
            s.psm = psmInitialize() == 0;
        }
        s
    }

    pub fn linea() -> String {
        let m = S.get_or_init(|| std::sync::Mutex::new(abrir()));
        let mut s = match m.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let mut t = ["?".to_string(), "?".to_string()];
        for i in 0..2 {
            if let Some(b) = s.ts[i].as_mut() {
                let mut v = 0f32;
                if unsafe { tsSessionGetTemperature(b, &mut v) } == 0 {
                    t[i] = format!("{v:.1}");
                }
            }
        }
        let mut c = ["?".to_string(), "?".to_string(), "?".to_string()];
        for i in 0..3 {
            if let Some(b) = s.clk[i].as_mut() {
                let mut hz = 0u32;
                if unsafe { clkrstGetClockRate(b, &mut hz) } == 0 {
                    c[i] = format!("{:.1}", hz as f64 / 1e6);
                }
            }
        }
        let mut bat = 0u32;
        let bat = if s.psm && unsafe { psmGetBatteryChargePercentage(&mut bat) } == 0 {
            format!("{bat}%")
        } else {
            "?".into()
        };
        format!(
            "placa {} °C, SoC {} °C, CPU {} MHz, GPU {} MHz, memoria {} MHz, batería {bat}",
            t[0], t[1], c[0], c[1], c[2]
        )
    }
}

/// Bloque 117: perfilador del host (`NVSW_PERFIL_HOST=1` en `entorno.txt`). El de nv-rs sólo ve las
/// funciones del juego; éste ve los hilos nuestros (render, cola y finishing de wgpu, el hilo del
/// juego por dentro del host). Cada 2 ms pausa un hilo por vez (`svcSetThreadActivity`), lee sus
/// registros (`svcGetThreadContext3`) y recorre su cadena de `fp` dentro de la región de su pila
/// (`svcQueryMemory`); con el hilo pausado no reserva memoria ni escribe nada (el pausado puede
/// tener el lock de malloc). Cada 10 s reescribe `perfil-host.txt` con direcciones absolutas y la
/// de `arrancar` como ancla, para resolverlas con addr2line contra el ELF del build.
#[cfg(target_os = "horizon")]
/// Bloque 144: el perfil de PGO del runtime mínimo (`~/fnv/pgo/rt`), escrito en la SD por este
/// hilo. Alterna dos archivos: si el proceso muere mientras escribe uno, el otro queda entero.
/// Bloque 144: lo que el build instrumentado ya no descarta al enlazar (los datos del perfil apuntan
/// a cada función instrumentada, y algunas, de std, llaman a estas). No hay en newlib ni en libnx.
#[cfg(nvsw_pgo)]
mod pgo_posix {
    use core::ffi::{c_char, c_int, c_void};
    const ENOSYS: c_int = 88;
    unsafe extern "C" {
        fn memalign(align: usize, size: usize) -> *mut c_void;
        fn __errno() -> *mut c_int;
    }
    unsafe fn no() -> c_int {
        unsafe { *__errno() = ENOSYS };
        -1
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn posix_memalign(out: *mut *mut c_void, align: usize, size: usize) -> c_int {
        let p = unsafe { memalign(align, size) };
        if p.is_null() {
            return 12;
        }
        unsafe { *out = p };
        0
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn pwrite(_: c_int, _: *const c_void, _: usize, _: i64) -> isize { unsafe { no() as isize } }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn chown(_: *const c_char, _: u32, _: u32) -> c_int { unsafe { no() } }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn lchown(_: *const c_char, _: u32, _: u32) -> c_int { unsafe { no() } }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn fchown(_: c_int, _: u32, _: u32) -> c_int { unsafe { no() } }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn chroot(_: *const c_char) -> c_int { unsafe { no() } }
    #[unsafe(no_mangle)]
    extern "C" fn getppid() -> c_int { 0 }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn mkfifo(_: *const c_char, _: u32) -> c_int { unsafe { no() } }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn pipe(_: *mut c_int) -> c_int { unsafe { no() } }
}

#[cfg(nvsw_pgo)]
mod pgo {
    //! El volcado arma el .profraw con el escritor del propio runtime (`lprofWriteData`) y su
    //! lector de datos de valor: sin él, los registros con sitios de valor (las llamadas
    //! indirectas, el despachador) quedan sin sus datos y llvm-profdata rechaza el archivo como
    //! truncado (lo que pasó con `__llvm_profile_write_buffer`, que no los escribe).
    use core::ffi::{c_int, c_void};

    #[repr(C)]
    struct IoVec {
        data: *const c_void,
        elm_size: usize,
        num_elm: usize,
        use_zero_padding: c_int,
    }
    #[repr(C)]
    struct Writer {
        write: unsafe extern "C" fn(*mut Writer, *mut IoVec, u32) -> u32,
        ctx: *mut c_void,
    }
    unsafe extern "C" {
        fn lprofWriteData(w: *mut Writer, vp: *mut c_void, skip_names: c_int) -> c_int;
        fn lprofGetVPDataReader() -> *mut c_void;
    }
    unsafe extern "C" fn escribir(w: *mut Writer, v: *mut IoVec, n: u32) -> u32 {
        let buf = unsafe { &mut *((*w).ctx as *mut Vec<u8>) };
        for k in 0..n as usize {
            let io = unsafe { &*v.add(k) };
            let len = io.elm_size * io.num_elm;
            if io.data.is_null() {
                buf.resize(buf.len() + len, 0);
            } else {
                buf.extend_from_slice(unsafe { std::slice::from_raw_parts(io.data as *const u8, len) });
            }
        }
        0
    }
    pub fn volcar(n: u64, log: fn(&str)) {
        let t = std::time::Instant::now();
        let mut buf: Vec<u8> = Vec::with_capacity(40 << 20);
        let mut w = Writer { write: escribir, ctx: (&mut buf as *mut Vec<u8>).cast() };
        let rc = unsafe { lprofWriteData(&mut w, lprofGetVPDataReader(), 0) };
        let ruta = format!("sdmc:/switch/nv-rs-switch/pgo-{}.profraw", n % 2);
        let ok = rc == 0 && std::fs::write(&ruta, &buf).is_ok();
        log(&format!(
            "[nvhost] bloque 144: perfil PGO #{n} ({} MB, con datos de valor) en {ruta}: {} en {} ms",
            buf.len() >> 20,
            if ok { "escrito" } else { "FALLÓ" },
            t.elapsed().as_millis()
        ));
    }
}

mod perfil_host {
    use std::collections::HashMap;
    use std::fmt::Write as _;
    unsafe extern "C" {
        fn svcSetThreadActivity(h: u32, paused: u32) -> u32;
        fn svcGetThreadContext3(ctx: *mut Contexto, h: u32) -> u32;
        fn svcGetThreadId(out: *mut u64, h: u32) -> u32;
        fn svcQueryMemory(info: *mut [u64; 5], page: *mut u32, addr: u64) -> u32;
        fn envGetMainThreadHandle() -> u32;
        // Bloque 14: las esperas del núcleo, para guardar la pila de las muestras bloqueadas.
        fn svcArbitrateLock(owner: u32, addr: *mut u32, tag: u32) -> u32;
        fn svcWaitProcessWideKeyAtomic(addr: *mut u32, cv: *mut u32, tag: u32, ns: u64) -> u32;
        fn svcWaitSynchronization(idx: *mut i32, h: *const u32, n: i32, ns: u64) -> u32;
    }
    #[repr(C, align(16))]
    struct Contexto([u64; 128]);
    // b202: con 24, el 90 % de las pilas llegaba al tope y lo inclusivo de las funciones altas quedaba corto.
    const PROFUNDIDAD: usize = 64;

    pub fn arrancar(log: fn(&str)) {
        let _ = std::thread::Builder::new()
            .name("perfil-host".into())
            .stack_size(256 << 10)
            .spawn(move || bucle(log));
        log(&format!("[nvhost] bloque 117: perfilador del host encendido (ancla arrancar = 0x{:x})", arrancar as usize));
    }

    /// La pila de un hilo pausado, por su cadena de `fp`, en `marcos` (pc y lr primero). No pide memoria ni escribe: el
    /// pausado puede tener el candado de malloc.
    unsafe fn leer_pila(h: u32, ctx: &mut Contexto, marcos: &mut [u64; PROFUNDIDAD]) -> usize {
        let mut k = 0usize;
        if unsafe { svcGetThreadContext3(ctx, h) } == 0 {
            let (fp0, lr, sp, pc) = (ctx.0[29], ctx.0[30], ctx.0[31], ctx.0[32]);
            marcos[0] = pc;
            marcos[1] = lr;
            k = 2;
            let mut info = [0u64; 5];
            let mut page = 0u32;
            // Bloque 14: sólo una región mapeada y legible (tipo != 0, permiso de lectura). Con un `sp`
            // fuera de toda región, la consulta contesta el hueco sin mapear que empieza en 0 y el
            // recorrido terminaba leyendo la dirección 0 (Data Abort del perfilador, p14perf2).
            if unsafe { svcQueryMemory(&mut info, &mut page, sp) } == 0 && (info[2] as u32) != 0 && (info[3] as u32) & 1 != 0 && info[0] != 0 {
                let (lo, hi) = (info[0], info[0].saturating_add(info[1]));
                let mut fp = fp0;
                while k < PROFUNDIDAD && fp != 0 && fp >= lo && fp + 16 <= hi && fp % 8 == 0 {
                    let sig = unsafe { (fp as *const u64).read_volatile() };
                    let ret = unsafe { ((fp + 8) as *const u64).read_volatile() };
                    if ret == 0 {
                        break;
                    }
                    if !(k == 2 && ret == lr) {
                        marcos[k] = ret;
                        k += 1;
                    }
                    if sig <= fp {
                        break;
                    }
                    fp = sig;
                }
            }
        }
        k
    }

    /// b240: dónde está cada hilo, una vez, cuando el juego lleva medio minuto sin presentar un cuadro (2 de 5 arranques
    /// de la b238 se trabaron antes de abrir deko3d y el registro no decía en qué). Las direcciones se resuelven con
    /// addr2line contra el ELF del build, restando la diferencia entre `arrancar` de acá y la del ELF.
    pub fn volcar_pilas(log: fn(&str)) {
        let mut propio = 0u64;
        unsafe { svcGetThreadId(&mut propio, 0xFFFF_8000) };
        let principal = unsafe { envGetMainThreadHandle() };
        let mut ctx = Contexto([0; 128]);
        let mut marcos = [0u64; PROFUNDIDAD];
        log(&format!("[nvhost] bloque 240: pilas de los hilos (ancla arrancar = 0x{:x})", arrancar as usize));
        let n = crate::compat::HILOS_N.load(std::sync::atomic::Ordering::Relaxed).min(crate::compat::HILOS.len());
        for idx in 0..=n {
            let h = if idx == 0 { principal } else { crate::compat::HILOS[idx - 1].load(std::sync::atomic::Ordering::Relaxed) };
            let mut id = 0u64;
            // Un hilo que ya terminó deja su handle cerrado: la consulta falla y se saltea.
            if h == 0 || unsafe { svcGetThreadId(&mut id, h) } != 0 || id == propio {
                continue;
            }
            if unsafe { svcSetThreadActivity(h, 1) } != 0 {
                continue;
            }
            // SAFETY: `h` está pausado y es de este proceso.
            let k = unsafe { leer_pila(h, &mut ctx, &mut marcos) };
            unsafe { svcSetThreadActivity(h, 0) };
            let mut l = format!("[nvhost] bloque 240: hilo {idx} (0x{id:x}):");
            for m in &marcos[..k] {
                let _ = write!(l, " {m:x}");
            }
            log(&l);
        }
    }

    fn bucle(log: fn(&str)) {
        let mut propio = 0u64;
        unsafe { svcGetThreadId(&mut propio, 0xFFFF_8000) };
        // b201: no pausar hilos hasta el primer cuadro. Una corrida de b200 (21/12) se trabó en el
        // arranque, antes de abrir deko3d, con el perfilador recién encendido.
        while d3d9_wgpu::latido::presentados() == 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        log("[nvhost] b201: perfilador del host muestreando");
        let principal = unsafe { envGetMainThreadHandle() };
        let mut propio_ex: HashMap<(u16, u64), u32> = HashMap::new();
        let mut inclusivo: HashMap<(u16, u64), u32> = HashMap::new();
        let mut totales: HashMap<u16, u32> = HashMap::new();
        // Bloque 14: pilas enteras de las muestras del hilo del juego paradas en una espera del núcleo
        // (`svcArbitrateLock`, `svcWaitProcessWideKeyAtomic`, `svcWaitSynchronization`): quién lo bloquea.
        let mut cadenas: HashMap<Vec<u64>, u32> = HashMap::new();
        let esperas = [svcArbitrateLock as usize as u64, svcWaitProcessWideKeyAtomic as usize as u64, svcWaitSynchronization as usize as u64];
        let mut ctx = Contexto([0; 128]);
        let mut marcos = [0u64; PROFUNDIDAD];
        let inicio = std::time::Instant::now();
        let mut ultima = 0u64;
        // Bloque 139: el hilo principal por ventanas de medio segundo. Las ventanas con menos frames
        // presentados que NVSW_PERFIL_LENTO (FPS, por defecto 8) se suman aparte, como "hilo 900",
        // para comparar los frames lentos con el promedio (mkdd-nx, OPTIMIZATION.md §7).
        // Bloque 141: el hilo del juego es el 4 de la lista del perfilador (el 0 es el de nvhost,
        // que sólo espera al juego); se cambia con NVSW_PERFIL_HILO.
        let hilo_juego: usize = std::env::var("NVSW_PERFIL_HILO").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(4);
        let umbral: u64 = std::env::var("NVSW_PERFIL_LENTO").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(8);
        // Bloque 143: también el hilo de render (el 6), como "hilo 901", en las mismas ventanas.
        let hilo_render: usize = std::env::var("NVSW_PERFIL_HILO2").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(6);
        let mut ventana: Vec<([u64; PROFUNDIDAD], usize)> = Vec::with_capacity(512);
        let mut ventana2: Vec<([u64; PROFUNDIDAD], usize)> = Vec::with_capacity(512);
        let mut ventana_desde = (std::time::Instant::now(), d3d9_wgpu::latido::presentados());
        let mut lentas = 0u32;
        // b258: las muestras del hilo principal tomadas dentro de los cuadros largos, como "hilo 902" (y las del de
        // NVSW_PERFIL_HILO2, como "hilo 903"). Una ventana de medio
        // segundo diluye un tirón de 100 ms entre diez cuadros normales. Largo: desde NVSW_PERFIL_TIRON ms (80), y menos de
        // 2 s, que ya es una carga.
        let tiron: u128 = std::env::var("NVSW_PERFIL_TIRON").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(80);
        let mut cuadro: Vec<([u64; PROFUNDIDAD], usize)> = Vec::with_capacity(1024);
        let mut cuadro2: Vec<([u64; PROFUNDIDAD], usize)> = Vec::with_capacity(1024);
        let mut cuadro_desde = (std::time::Instant::now(), crate::FRAMES_SEEN.load(std::sync::atomic::Ordering::Relaxed));
        let mut tirones = 0u32;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(2));
            let n = crate::compat::HILOS_N.load(std::sync::atomic::Ordering::Relaxed).min(crate::compat::HILOS.len());
            for idx in 0..=n {
                let h = if idx == 0 { principal } else { crate::compat::HILOS[idx - 1].load(std::sync::atomic::Ordering::Relaxed) };
                if h == 0 {
                    continue;
                }
                let mut id = 0u64;
                if unsafe { svcGetThreadId(&mut id, h) } != 0 || id == propio {
                    continue;
                }
                // --- hilo pausado: nada de memoria nueva ni de E/S hasta reanudarlo ---
                if unsafe { svcSetThreadActivity(h, 1) } != 0 {
                    continue;
                }
                // SAFETY: `h` está pausado y es de este proceso.
                let k = unsafe { leer_pila(h, &mut ctx, &mut marcos) };
                unsafe { svcSetThreadActivity(h, 0) };
                // --- reanudado ---
                if k == 0 {
                    continue;
                }
                let t = idx as u16;
                if idx == hilo_juego && esperas.iter().any(|&f| marcos[0] >= f && marcos[0] < f + 16) {
                    *cadenas.entry(marcos[..k].to_vec()).or_default() += 1;
                }
                if idx == hilo_juego && ventana.len() < ventana.capacity() {
                    ventana.push((marcos, k));
                }
                if idx == hilo_juego && cuadro.len() < cuadro.capacity() {
                    cuadro.push((marcos, k));
                }
                if idx == hilo_render && cuadro2.len() < cuadro2.capacity() {
                    cuadro2.push((marcos, k));
                }
                if idx == hilo_render && ventana2.len() < ventana2.capacity() {
                    ventana2.push((marcos, k));
                }
                *totales.entry(t).or_default() += 1;
                *propio_ex.entry((t, marcos[0])).or_default() += 1;
                let mut vistos: [u64; PROFUNDIDAD] = [0; PROFUNDIDAD];
                for (j, &a) in marcos[..k].iter().enumerate() {
                    if vistos[..j].contains(&a) {
                        continue;
                    }
                    vistos[j] = a;
                    *inclusivo.entry((t, a)).or_default() += 1;
                }
            }
            let visto = crate::FRAMES_SEEN.load(std::sync::atomic::Ordering::Relaxed);
            if visto != cuadro_desde.1 {
                let ms = cuadro_desde.0.elapsed().as_millis();
                if visto == cuadro_desde.1 + 1 && ms >= tiron && ms < 2000 {
                    tirones += 1;
                    for (num, v) in [(902u16, &cuadro), (903u16, &cuadro2)] {
                        for (m, k) in v.iter() {
                            sumar(num, &m[..*k], &mut totales, &mut propio_ex, &mut inclusivo);
                        }
                    }
                }
                cuadro.clear();
                cuadro2.clear();
                cuadro_desde = (std::time::Instant::now(), visto);
            }
            let dura = ventana_desde.0.elapsed();
            if dura >= std::time::Duration::from_millis(500) {
                let ahora = d3d9_wgpu::latido::presentados();
                let frames = ahora.saturating_sub(ventana_desde.1);
                // Frames por segundo de la ventana, por 1000 para no usar flotantes.
                let fps_mil = frames * 1_000_000 / (dura.as_millis().max(1) as u64);
                if frames > 0 && fps_mil < umbral * 1000 {
                    lentas += 1;
                    for (num, v) in [(900u16, &ventana), (901u16, &ventana2)] {
                        for (m, k) in v.iter() {
                            sumar(num, &m[..*k], &mut totales, &mut propio_ex, &mut inclusivo);
                        }
                    }
                }
                ventana.clear();
                ventana2.clear();
                ventana_desde = (std::time::Instant::now(), ahora);
            }
            let seg = inicio.elapsed().as_secs();
            if seg >= ultima + 10 {
                ultima = seg;
                escribir(&totales, &propio_ex, &inclusivo, &cadenas, seg);
                if seg < 15 || seg % 60 < 10 {
                    log(&format!("[nvhost] bloque 117: perfil-host.txt escrito ({} hilos con muestras, {lentas} ventanas lentas, {tirones} cuadros largos)", totales.len()));
                }
            }
        }
    }

    /// Una muestra (la pila, de adentro hacia afuera) a la cuenta del hilo `t`: cada dirección una vez en lo inclusivo.
    fn sumar(t: u16, pila: &[u64], totales: &mut HashMap<u16, u32>, propio: &mut HashMap<(u16, u64), u32>, inclusivo: &mut HashMap<(u16, u64), u32>) {
        *totales.entry(t).or_default() += 1;
        *propio.entry((t, pila[0])).or_default() += 1;
        for (j, &a) in pila.iter().enumerate() {
            if !pila[..j].contains(&a) {
                *inclusivo.entry((t, a)).or_default() += 1;
            }
        }
    }

    fn escribir(totales: &HashMap<u16, u32>, propio: &HashMap<(u16, u64), u32>, inclusivo: &HashMap<(u16, u64), u32>, cadenas: &HashMap<Vec<u64>, u32>, seg: u64) {
        let mut o = String::new();
        let _ = writeln!(o, "ancla arrancar 0x{:x}\nsegundos {seg}", arrancar as usize);
        // Bloque 149: los hilos de `NVSW_PERFIL_COMPLETO` (por defecto el 4, el principal del juego, y
        // las ventanas lentas 900/901) salen con todas sus direcciones propias, no sólo las 40 primeras:
        // el costo del principal está repartido en miles de funciones y hay que poder sumarlo por tipo
        // de código.
        let completos: Vec<u16> = std::env::var("NVSW_PERFIL_COMPLETO").unwrap_or_else(|_| "4".into())
            .split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let completo = |t: u16| t >= 900 || completos.contains(&t);
        let mut hilos: Vec<(u16, u32)> = totales.iter().map(|(&t, &n)| (t, n)).collect();
        // Bloque 139: el "hilo 900" (las ventanas lentas del principal) va siempre primero.
        hilos.sort_by(|a, b| (b.0 >= 900).cmp(&(a.0 >= 900)).then(b.1.cmp(&a.1)));
        // b258: con 64 el corte dejó afuera al hilo de dibujo (hay más de cien, casi todos dormidos y con las mismas muestras).
        for &(t, n) in hilos.iter().take(256) {
            let _ = writeln!(o, "hilo {t} muestras {n}");
            let mut p: Vec<(u64, u32)> = propio.iter().filter(|(k, _)| k.0 == t).map(|(k, &v)| (k.1, v)).collect();
            p.sort_by(|a, b| b.1.cmp(&a.1));
            for (a, v) in p.iter().take(if completo(t) { 60_000 } else { 40 }) {
                let _ = writeln!(o, "P {t} 0x{a:x} {v}");
            }
            let mut q: Vec<(u64, u32)> = inclusivo.iter().filter(|(k, _)| k.0 == t).map(|(k, &v)| (k.1, v)).collect();
            q.sort_by(|a, b| b.1.cmp(&a.1));
            for (a, v) in q.iter().take(if completo(t) { 2_000 } else { 80 }) {
                let _ = writeln!(o, "I {t} 0x{a:x} {v}");
            }
        }
        // Bloque 14: las pilas de las esperas del hilo del juego, las 200 más vistas: "C n dir dir ...".
        let mut c: Vec<(&Vec<u64>, &u32)> = cadenas.iter().collect();
        c.sort_by(|a, b| b.1.cmp(a.1));
        for (pila, n) in c.iter().take(200) {
            let _ = write!(o, "C {n}");
            for a in pila.iter() {
                let _ = write!(o, " 0x{a:x}");
            }
            let _ = writeln!(o);
        }
        let _ = std::fs::write("sdmc:/switch/nv-rs-switch/perfil-host.txt", o);
    }
}

fn memoria() -> String {
    let (vivos, pico) = heap_live();
    memoria_usada().map_or(String::new(), |(usada, total)| {
        format!(
            " (memoria {usada} de {total} MiB, heap {} MB vivos, pico {} MB)",
            vivos / 1_048_576,
            pico / 1_048_576
        )
    })
}

fn ajuste_del_panel(clave: &str) -> Option<String> {
    let section = if clave == "sPreset" { "nv-rs General" } else { "nv-rs Threads" };
    d3d9_wgpu::frame_rate::panel::startup_setting(section, clave)
}

/// El esquema de hilos con el que corre el juego, de los `.ini` que dejó el panel de ajustes:
/// `sPreset` (`vanilla` o `fixes`) y `bSteppedThreads` (1 = un hilo por vez, que es de donde salen
/// los 149-316 ms por frame de la corrida 56; 0 = los hilos del juego en paralelo). Hasta el 58 el
/// log no decía con cuál había corrido.
#[cfg(target_os = "horizon")]
fn decir_esquema_de_hilos() {
    fn valor(rel: &str, clave: &str) -> Option<String> {
        let text = std::fs::read_to_string(rel).ok()?;
        text.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(k, _)| k.trim() == clave)
            .map(|(_, v)| v.trim().to_string())
    }
    // Bloque 60: `NV_PRESET` y `NV_THREADS` mandan sobre `settings.ini` (los aplica `host::fixes`
    // después de leer el archivo), así que la línea tiene que decir el perfil con el que el juego
    // corre de verdad y no el que quedó escrito en la SD.
    let preset = match std::env::var("NV_PRESET") {
        Ok(v) if !v.trim().is_empty() => format!("{} (NV_PRESET)", v.trim()),
        _ => ajuste_del_panel("sPreset").unwrap_or_else(|| "host".to_string()),
    };
    let stepped = match std::env::var("NV_THREADS") {
        Ok(v) if v.trim() == "stepped" => "1 (NV_THREADS=stepped)".to_string(),
        Ok(v) if v.trim() == "real" => "0 (NV_THREADS=real)".to_string(),
        Ok(v) if !v.trim().is_empty() => format!("{} (NV_THREADS)", v.trim()),
        _ => ajuste_del_panel("bSteppedThreads").unwrap_or_else(|| "host".to_string()),
    };
    let hilos = valor("sdmc:/switch/nv-rs-switch/own/game/Documents/My Games/FalloutNV/Fallout.ini", "iNumHWThreads")
        .unwrap_or_else(|| "sin Fallout.ini".to_string());
    let modo = if stepped.starts_with('1') {
        "un hilo por vez"
    } else if stepped.starts_with('0') {
        "hilos del juego en paralelo"
    } else {
        "ver elección del motor"
    };
    log(&format!(
        "[nvhost] hilos: sPreset={preset}, bSteppedThreads={stepped} ({modo}), iNumHWThreads={hilos}"
    ));
}

/// Bloque 60: la SD tenía `Fallout.ini` y `FalloutPrefs.ini` escritos por el host (el panel guarda
/// sus tres copias y el primer arranque las completa). Son archivos **a medias** —las secciones de
/// nv-rs y cuatro claves, sin las del juego— y el juego los lee con `GetPrivateProfile*` en su
/// primer frame, que es donde el perfilador lo vio a los 18 s y donde después lee `0x00000028`.
/// Se apartan a `.nvrs-old` antes de lanzarlo, así arranca con sus propios valores (640x480, como
/// la base 57) y el host no los vuelve a crear (`NV_NO_GAME_INI`). Sin `create_dir_all` ni
/// `mkdir`: si la carpeta o los archivos no están, no hay nada que apartar.
/// Bloque 104: copia `Fallout-switch.ini` como el `Fallout.ini` que el juego lee (la carpeta ya
/// existe: sin `create_dir_all`). Lo dice en `log.txt` con el tamaño y el `iNumHWThreads` que lleva.
#[cfg(target_os = "horizon")]
fn poner_fallout_ini_de_la_switch() {
    const DE: &str = "sdmc:/switch/nv-rs-switch/Fallout-switch.ini";
    const A: &str = "sdmc:/switch/nv-rs-switch/own/game/Documents/My Games/FalloutNV/Fallout.ini";
    let texto = match std::fs::read_to_string(DE) {
        Ok(texto) => texto,
        Err(e) => {
            log(&format!("[nvhost] bloque 104: no se pudo leer Fallout-switch.ini: {e}"));
            return;
        }
    };
    let texto = con_ini_de_prueba(con_cache_de_sonido(texto), "Fallout.ini");
    let hilos = texto
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "iNumHWThreads")
        .map_or("(no está)".to_string(), |(_, v)| v.trim().to_string());
    match std::fs::write(A, texto.as_bytes()) {
        Ok(()) => log(&format!(
            "[nvhost] bloque 104: Fallout.ini del juego = Fallout-switch.ini ({} B, iNumHWThreads={hilos})",
            texto.len()
        )),
        Err(e) => log(&format!("[nvhost] bloque 104: no se pudo escribir el Fallout.ini del juego: {e}")),
    }
}

#[cfg(target_os = "horizon")]
fn poner_preferencias_de_la_switch() {
    // Bloque 148: las preferencias (resolución, distancias de LOD, reflejos, pasto, sombras) el juego
    // las lee sólo de `FalloutPrefs.ini`, no de `Fallout.ini`: desde el 60 ese archivo se apartaba y
    // el juego corría con sus valores internos (640x480), y lo que el 104 ponía en `Fallout.ini`
    // para esas claves no hacía nada. `FalloutPrefs-switch.ini` junto al NRO, si está, pasa a ser
    // el `FalloutPrefs.ini` del juego.
    const PDE: &str = "sdmc:/switch/nv-rs-switch/FalloutPrefs-switch.ini";
    const PA: &str = "sdmc:/switch/nv-rs-switch/own/game/Documents/My Games/FalloutNV/FalloutPrefs.ini";
    conservar_opciones_del_juego(PDE, &format!("{PA}.nvrs-old"));
    match std::fs::read_to_string(PDE) {
        Ok(texto) => {
            // Bloque 163: `NVSW_RES=960x540` (en `entorno.txt`; medición, apagado por defecto) dibuja
            // el juego a menos píxeles sin tocar `FalloutPrefs-switch.ini`: cambia `iSize W` e
            // `iSize H` sólo en la copia que lee el juego. `Present` estira el back buffer a la
            // pantalla con filtro cuando los tamaños difieren (`d3d9-wgpu`, `blit_into`), así que
            // no hace falta nada más para medir cuánto baja la GPU (el HUD también queda a esa
            // resolución).
            let resolution = std::env::var("NVSW_RES").ok().filter(|s| !s.trim().is_empty())
                .or_else(|| d3d9_wgpu::nativo::overlay::mode_size().map(|(w, h)| format!("{w}x{h}")));
            let texto = match resolution.as_deref().map(str::trim).and_then(|v| v.split_once('x')) {
                Some((w, h)) if w.parse::<u32>().is_ok_and(|w| (320..=1920).contains(&w))
                    && h.parse::<u32>().is_ok_and(|h| (240..=1080).contains(&h)) =>
                {
                    let fin = if texto.contains("\r\n") { "\r\n" } else { "\n" };
                    let mut hecho = (false, false);
                    let mut nuevo: String = texto
                        .lines()
                        .map(|l| match l.split_once('=').map(|(k, _)| k.trim()) {
                            Some("iSize W") => { hecho.0 = true; format!("iSize W={w}") }
                            Some("iSize H") => { hecho.1 = true; format!("iSize H={h}") }
                            _ => l.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(fin);
                    nuevo.push_str(fin);
                    if !(hecho.0 && hecho.1) {
                        log("[nvhost] bloque 163: resolución solicitada pero FalloutPrefs-switch.ini no tiene iSize W/H: queda como está");
                        texto
                    } else {
                        log(&format!("[nvhost] bloque 163: resolución del juego {w}x{h} en la copia temporal"));
                        nuevo
                    }
                }
                Some(_) => {
                    log("[nvhost] bloque 163: NVSW_RES no válido (ANCHOxALTO): queda la resolución del ini");
                    texto
                }
                None => texto,
            };
            let texto = con_ini_de_prueba(texto, "FalloutPrefs.ini");
            let tam = |k: &str| texto.lines().filter_map(|l| l.split_once('=')).find(|(a, _)| a.trim() == k)
                .map_or("-".to_string(), |(_, v)| v.trim().to_string());
            match std::fs::write(PA, texto.as_bytes()) {
                Ok(()) => log(&format!(
                    "[nvhost] bloque 148: FalloutPrefs.ini del juego = FalloutPrefs-switch.ini ({} B, {}x{})",
                    texto.len(), tam("iSize W"), tam("iSize H")
                )),
                Err(e) => log(&format!("[nvhost] bloque 148: no se pudo escribir FalloutPrefs.ini: {e}")),
            }
        }
        Err(e) => log(&format!("[nvhost] bloque 148: no se pudo leer FalloutPrefs-switch.ini: {e}")),
    }
}

/// Bloque 219: lo que el menú de opciones del juego guarda (brillo, volúmenes, subtítulos, HUD,
/// controles, juego) va al `FalloutPrefs.ini` del juego, y cada arranque lo pisaba con
/// `FalloutPrefs-switch.ini`: se perdía al reiniciar. Antes de copiar, las claves de esas secciones
/// que el juego dejó en la sesión anterior (`viejo`, la copia que el bloque 60 apartó) pasan a
/// `FalloutPrefs-switch.ini`. Las gráficas (las del menú rápido) no se tocan.
#[cfg(target_os = "horizon")]
fn conservar_opciones_del_juego(propio: &str, viejo: &str) {
    let (Ok(texto), Ok(juego)) = (std::fs::read_to_string(propio), std::fs::read_to_string(viejo)) else {
        return;
    };
    let (nuevo, cambios) = mezclar_opciones_del_juego(&texto, &juego);
    if cambios == 0 {
        return;
    }
    match std::fs::write(propio, nuevo.as_bytes()) {
        Ok(()) => log(&format!(
            "[nvhost] bloque 219: {cambios} opciones del menú del juego pasadas a FalloutPrefs-switch.ini"
        )),
        Err(e) => log(&format!("[nvhost] bloque 219: no se pudo guardar FalloutPrefs-switch.ini: {e}")),
    }
}

/// Las secciones enteras que maneja el menú de opciones del juego, y las claves sueltas de otras.
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
const OPCIONES_DEL_JUEGO: [&str; 4] = ["Audio", "Controls", "Interface", "GamePlay"];
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
const OPCIONES_SUELTAS: [(&str, &str); 1] = [("Display", "fGamma")];
/// b258: las de `[Audio]` que no son del menú: sin esto, una prueba con `NVSW_INI` las dejaba en `FalloutPrefs-switch.ini`.
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
const NO_SON_DEL_MENU: [&str; 2] = ["iAudioCacheSize", "iMaxSizeForCachedSound"];

/// `propio` con las claves del menú del juego que `juego` tiene con otro valor (o que `propio` no
/// tiene), y cuántas cambiaron. Conserva el fin de línea de `propio`.
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
fn mezclar_opciones_del_juego(propio: &str, juego: &str) -> (String, usize) {
    let quiere = |seccion: &str, clave: &str| {
        OPCIONES_DEL_JUEGO.iter().any(|s| s.eq_ignore_ascii_case(seccion))
            || OPCIONES_SUELTAS
                .iter()
                .any(|(s, k)| s.eq_ignore_ascii_case(seccion) && k.eq_ignore_ascii_case(clave))
    };
    let mut texto = propio.to_string();
    let mut cambios = 0;
    let mut seccion = String::new();
    for linea in juego.lines() {
        let l = linea.trim();
        if let Some(nombre) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            seccion = nombre.trim().to_string();
            continue;
        }
        let Some((clave, valor)) = l.split_once('=') else { continue };
        let (clave, valor) = (clave.trim(), valor.trim());
        if clave.is_empty()
            || l.starts_with(';')
            || !quiere(&seccion, clave)
            || NO_SON_DEL_MENU.iter().any(|k| k.eq_ignore_ascii_case(clave))
        {
            continue;
        }
        if valor_ini(&texto, &seccion, clave).as_deref() == Some(valor) {
            continue;
        }
        texto = poner_ini(&texto, &seccion, clave, valor);
        cambios += 1;
    }
    (texto, cambios)
}

/// El valor de `clave` en `[seccion]` de `texto`.
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
fn valor_ini(texto: &str, seccion: &str, clave: &str) -> Option<String> {
    let mut dentro = false;
    for linea in texto.lines() {
        let l = linea.trim();
        if let Some(nombre) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            dentro = nombre.trim().eq_ignore_ascii_case(seccion);
            continue;
        }
        if dentro {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim().eq_ignore_ascii_case(clave) {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// b258: la caché de sonidos del juego, en la copia que lee. Con sus 256 KB por sonido, 115 de los 132 disparos en primera
/// persona no entran (el juego les suma 0,25 s de silencio) y se leen de la SD en cada tiro: suenan hasta 0,8 s tarde. Con
/// estos valores, 2 lecturas en vez de 32. Un valor distinto del original lo puso el usuario: queda. `NVSW_SONIDO_CACHE=0`
/// deja los del juego.
#[cfg(target_os = "horizon")]
fn con_cache_de_sonido(texto: String) -> String {
    if std::env::var("NVSW_SONIDO_CACHE").is_ok_and(|v| v.trim() == "0") {
        return texto;
    }
    let (nuevo, hechas) = poner_cache_de_sonido(&texto);
    log(&format!("[nvhost] b258: caché de sonidos, {hechas} de 2 claves cambiadas (NVSW_SONIDO_CACHE=0 las deja)"));
    nuevo
}

/// (clave de `[Audio]`, valor original, valor de la consola), en KB.
#[cfg(any(target_os = "horizon", test))]
const CACHE_DE_SONIDO: [(&str, &str, &str); 2] =
    [("iAudioCacheSize", "2048", "16384"), ("iMaxSizeForCachedSound", "256", "2048")];

/// `texto` con [`CACHE_DE_SONIDO`] donde esté el valor original o falte la clave, y cuántas cambió.
#[cfg(any(target_os = "horizon", test))]
fn poner_cache_de_sonido(texto: &str) -> (String, usize) {
    let mut nuevo = texto.to_string();
    let mut hechas = 0;
    for (clave, original, valor) in CACHE_DE_SONIDO {
        if valor_ini(&nuevo, "Audio", clave).is_none_or(|v| v == original) {
            nuevo = poner_ini(&nuevo, "Audio", clave, valor);
            hechas += 1;
        }
    }
    (nuevo, hechas)
}

/// Bloque 224: `NVSW_INI=LOD:fLODFadeOutMultObjects:1.5;General:bUseThreadedAI:1` (en `entorno.txt`;
/// medición) cambia esas claves sólo en las copias que lee el juego, sin tocar las `-switch.ini`. Van
/// a las dos copias: cada clave la lee el motor de una y la otra la ignora.
#[cfg(target_os = "horizon")]
fn con_ini_de_prueba(texto: String, archivo: &str) -> String {
    let Ok(pedido) = std::env::var("NVSW_INI") else {
        return texto;
    };
    let (nuevo, hechas) = aplicar_ini_de_prueba(&texto, &pedido);
    log(&format!("[nvhost] bloque 224: NVSW_INI, {hechas} claves de prueba en la copia de {archivo}: {pedido}"));
    nuevo
}

/// Las claves `Sección:clave:valor` de `pedido`, separadas por `;`, puestas en `texto`, y cuántas.
#[cfg(any(target_os = "horizon", test))]
fn aplicar_ini_de_prueba(texto: &str, pedido: &str) -> (String, usize) {
    let mut nuevo = texto.to_string();
    let mut hechas = 0;
    for parte in pedido.split(';') {
        let mut campos = parte.trim().splitn(3, ':').map(str::trim);
        if let (Some(seccion), Some(clave), Some(valor)) = (campos.next(), campos.next(), campos.next()) {
            if !seccion.is_empty() && !clave.is_empty() {
                nuevo = poner_ini(&nuevo, seccion, clave, valor);
                hechas += 1;
            }
        }
    }
    (nuevo, hechas)
}

/// `texto` con `clave=valor` en `[seccion]`: reemplaza la línea si está, la agrega al final de la
/// sección si no, y agrega la sección al final si falta.
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
fn poner_ini(texto: &str, seccion: &str, clave: &str, valor: &str) -> String {
    let fin = if texto.contains("\r\n") { "\r\n" } else { "\n" };
    let lineas: Vec<&str> = texto.lines().collect();
    let mut salida: Vec<String> = Vec::with_capacity(lineas.len() + 2);
    let mut dentro = false;
    let mut puesto = false;
    let mut ultima_de_la_seccion: Option<usize> = None;
    for linea in &lineas {
        let l = linea.trim();
        if let Some(nombre) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            dentro = nombre.trim().eq_ignore_ascii_case(seccion);
            salida.push(linea.to_string());
            if dentro {
                ultima_de_la_seccion = Some(salida.len());
            }
            continue;
        }
        if dentro && !puesto {
            if let Some((k, _)) = l.split_once('=') {
                if k.trim().eq_ignore_ascii_case(clave) {
                    salida.push(format!("{clave}={valor}"));
                    puesto = true;
                    continue;
                }
            }
        }
        salida.push(linea.to_string());
        if dentro && !l.is_empty() {
            ultima_de_la_seccion = Some(salida.len());
        }
    }
    if !puesto {
        match ultima_de_la_seccion {
            Some(i) => salida.insert(i, format!("{clave}={valor}")),
            None => {
                if salida.last().is_some_and(|l| !l.trim().is_empty()) {
                    salida.push(String::new());
                }
                salida.push(format!("[{seccion}]"));
                salida.push(format!("{clave}={valor}"));
            }
        }
    }
    let mut unido = salida.join(fin);
    unido.push_str(fin);
    unido
}

#[cfg(target_os = "horizon")]
fn apartar_ini_del_host() {
    const DIR: &str = "sdmc:/switch/nv-rs-switch/own/game/Documents/My Games/FalloutNV";
    for nombre in ["Fallout.ini", "FalloutPrefs.ini"] {
        let de = format!("{DIR}/{nombre}");
        if !std::path::Path::new(&de).exists() {
            continue;
        }
        let a = format!("{de}.nvrs-old");
        // El respaldo anterior no se acumula: el que queda es el último que dejó el host.
        let _ = std::fs::remove_file(&a);
        match std::fs::rename(&de, &a) {
            Ok(()) => log(&format!(
                "[nvhost] bloque 60: {nombre} del host apartado a {nombre}.nvrs-old"
            )),
            Err(e) => log(&format!("[nvhost] bloque 60: no se pudo apartar {nombre}: {e}")),
        }
    }
}

/// Un hilo que dice cada 5 s si los frames de `main` siguen avanzando. Una carga de célula pasa
/// dentro de un solo frame de main (el juego dibuja su pantalla de carga ahí), así que «sin
/// frames» no distingue una carga larga de un cuelgue; el perfilador sí: sus tablas siguen
/// saliendo y dicen en qué función está el motor.
#[cfg(target_os = "horizon")]
/// Bloque 40: el frame de main de la última línea de `etapas.txt`.
static ETAPAS_DESDE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn latido() {
    use std::sync::atomic::Ordering::Relaxed;
    // Un archivo abierto una vez y nunca cerrado: en el # 43 y el # 44 la pantalla se paró y con
    // ella se perdieron las líneas del latido, que abría `log.txt` por su ruta cada vez (una
    // apertura nueva se queda esperando si la tarjeta se traba; el descriptor ya abierto, no).
    let mut propio = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("sdmc:/switch/nv-rs-switch/latido.txt")
        .ok();
    let mut avisar = |linea: &str| {
        use std::io::Write;
        // Bloque 60: nada de `eprintln!` desde este hilo. Escribir a `stderr` desde un hilo que no
        // es el principal revienta en libnx (`_write_r` con el `reent` nulo: data abort en
        // 0x0 + 0x20), y el latido habría muerto en su primera línea, antes de dejar nada en
        // `latido.txt` ni en `log.txt`, que es lo único que se lee.
        log_al_archivo(linea);
        if let Some(f) = propio.as_mut() {
            let _ = writeln!(f, "{linea}");
            let _ = f.flush();
        }
    };
    // El arranque (inicializadores estáticos, `NiInit`) tarda: que no cuente como parado.
    std::thread::sleep(std::time::Duration::from_secs(20));
    // El frame que importa es el **presentado** por el backend: es el mismo número que `perf.txt`
    // llama «frame». Los de `main` no sirven para esto: una carga de célula corre entera dentro de
    // un solo `main_frame`, y el latido decía «sigue en el frame 0» con 365 frames presentados.
    let mut last = (d3d9_wgpu::latido::presentados(), std::time::Instant::now());
    let mut avisos = 0u32;
    // Bloque 102: si el dibujo nativo de `main` llegó a abrir una sección. Lo cuenta por `eprintln!`,
    // que en la consola deja de escribirse a los pocos segundos; acá queda en `log.txt`.
    let mut nativo_dicho = false;
    let mut vueltas: u32 = 0;
    // b240: latidos seguidos sin un cuadro nuevo. Latidos y no segundos: con el juego suspendido en HOME el reloj sigue.
    let mut quietos = 0u32;
    let mut recorrido_dicho = (0u8, 0u64);
    loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        vueltas += 1;
        #[cfg(target_os = "horizon")]
        compat::detached::collect();
        // Los avisos que dejó el juego: acá la SD no frena a `main`.
        let (dejados, perdidos) = engine_core::avisos::sacar();
        for linea in &dejados {
            avisar(linea);
        }
        if perdidos != 0 {
            avisar(&format!("[avisos] {perdidos} avisos perdidos: no entraban"));
        }
        #[cfg(target_os = "horizon")]
        if let Some(linea) = d3d9_wgpu::pad_timing::resumen() {
            avisar(&linea);
            avisar(&host::ogg_timing::summary());
            if let Some(linea) = host::constant_span::summary() {
                avisar(&linea);
            }
            let (altas, cierres, errores, llenos) = compat::detached::totals();
            avisar(&format!("[hilos176] detached={altas} cerrados={cierres} errores={errores} sin_cupo={llenos}"));
            // pad_timing se inicia después de cargar entorno.txt. mode() conserva su primera lectura.
            if host::cull_compact::mode() == host::cull_compact::Mode::Check {
                let c = host::cull_compact::check_counts();
                avisar(&format!(
                    "[cull192] walks={} stale={} extra={} missing={} undecided={}",
                    c.walks, c.stale, c.extra, c.missing, c.undecided
                ));
            }
        }
        // Bloque 76: las fases del recorrido desde el juego, dichas acá (el hilo del mando no escribe
        // en la SD: abrir archivos desde otros hilos ya tumbó el proceso, ver `audio.txt`).
        let fase = d3d9_wgpu::latido::recorrido();
        if fase != recorrido_dicho {
            recorrido_dicho = fase;
            let que = match fase.0 {
                1 => "esperando el mundo",
                2 => "andando",
                3 => "terminado",
                _ => "apagado",
            };
            avisar(&format!("[nvhost] bloque 76: recorrido desde el juego {que} (frame presentado {})", fase.1));
        }
        // Bloque 78: las prioridades que `NVSW_PRIORIDADES` puso al arrancar cada hilo.
        for linea in qos::avisos_de_prioridad() {
            avisar(&linea);
        }
        if !nativo_dicho && engine_core::native_draw::ever() {
            nativo_dicho = true;
            log(&format!("[nvhost] bloque 102: el dibujo nativo abrió su primera sección (latido {vueltas}, frame presentado {})", d3d9_wgpu::latido::presentados()));
        }
        // Bloque 115: temperaturas, relojes reales y batería cada 30 s.
        // Bloque 144 (PGO): en el build instrumentado (`--cfg nvsw_pgo`), el perfil a la SD cada
        // 2 minutos, porque cerrar desde HOME mata el proceso sin pasar por ningún final.
        #[cfg(nvsw_pgo)]
        if vueltas % 24 == 0 {
            pgo::volcar(u64::from(vueltas / 24), log);
        }
        if vueltas % 6 == 0 {
            log(&format!("[nvhost] bloque 115: {}{} (frame {})", telemetria::linea(), heap_libre(), FRAMES_SEEN.load(Relaxed)));
            {
                // Bloque 118: lo nativo de deko3d desde la línea anterior (~30 s).
                let st = d3d9_wgpu::nativo::take_stats();
                let mut l = format!("[nvhost] bloque 118: pozo de chunks {}, espera sin candado {} (122), nativo:", d3d9_wgpu::nativo::chunk_pool_limit(), d3d9_wgpu::nativo::submit_unlocked());
                for (i, (n, ns)) in st.iter().enumerate() {
                    l.push_str(&format!(" {} {}x {:.0} ms;", d3d9_wgpu::nativo::STAT_NAMES[i], n, *ns as f64 / 1e6));
                }
                l.push_str(&format!(" (frame {})", FRAMES_SEEN.load(Relaxed)));
                log(&l);
            }
        }
        // Bloque 40: con `NV_STAGE_TIME=1`, los tiempos por etapa del frame (los de `engine_core::stage_time`,
        // que en PC lee el registro de frames del host y acá nadie leía) a `etapas.txt` cada 30 s, en ms por
        // frame de main: el plan de sacar el dibujo del hilo principal necesita la cola del frame paso a paso.
        if vueltas % 6 == 0 && engine_core::stage_time::on() {
            let ahora = FRAMES_SEEN.load(Relaxed);
            let n = ahora.saturating_sub(ETAPAS_DESDE.swap(ahora, Relaxed)).max(1) as f64;
            let v = engine_core::stage_time::take();
            let mut l = format!("frame {ahora} ({n:.0} frames):");
            for (i, (us, calls)) in v.iter().enumerate() {
                if *us > 0.0 || *calls > 0 {
                    l.push_str(&format!(" {}={:.2}ms/{:.1}", engine_core::stage_time::NAMES[i], us / 1000.0 / n, *calls as f64 / n));
                }
            }
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("sdmc:/switch/nv-rs-switch/etapas.txt") {
                use std::io::Write;
                let _ = writeln!(f, "{l}");
            }
        }
        if vueltas % 12 == 0 {
            log(&format!("[nvhost] bloque 103: {} hilos del juego terminaron sin desenrollar (latido {vueltas})", engine_core::real_threads::SALIDAS_SIN_DESENROLLAR.load(Relaxed)));
        }
        if !nativo_dicho && vueltas % 12 == 0 {
            log(&format!("[nvhost] bloque 102: el dibujo nativo todavía no abrió ninguna sección (latido {vueltas}, frame presentado {})", d3d9_wgpu::latido::presentados()));
        }
        let now = std::time::Instant::now();
        let presentados = d3d9_wgpu::latido::presentados();
        let frames = FRAMES_SEEN.load(Relaxed);
        let fps = d3d9_wgpu::latido::fps();
        if presentados != last.0 {
            let parado = now.duration_since(last.1).as_secs();
            if avisos > 0 {
                let linea = format!(
                    "[nvhost] latido: sigue, frame presentado {presentados} (main {frames}) tras {parado} s sin presentar, {fps:.1} FPS medios{}",
                    memoria()
                );
                avisar(&linea);
                avisos = 0;
            }
            last = (presentados, now);
            quietos = 0;
            continue;
        }
        quietos += 1;
        #[cfg(target_os = "horizon")]
        if quietos == 6 {
            perfil_host::volcar_pilas(log);
        }
        let parado = now.duration_since(last.1).as_secs();
        if avisos < 240 {
            // `log.txt` escribe con buffer y se pierde si el proceso sale de golpe: el mismo
            // latido va por stderr, que escribe sin buffer y queda en `stderr.txt`.
            let linea = format!(
                "[nvhost] latido: sin frames presentados hace {parado} s (frame presentado {presentados}, main {frames}, {fps:.1} FPS medios){}",
                memoria()
            );
            avisar(&linea);
            avisos += 1;
        }
    }
}

/// El `Data` de la instalación: `NV_DATA`, o la ruta de las pruebas en Ryujinx.
fn data_folder() -> PathBuf {
    match std::env::var("NV_DATA") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => PathBuf::from("sdmc:/switch/fnv-game-link/Data"),
    }
}

/// La carpeta `mods`, al lado de `Data`: la crea vacía si falta y prepara los mods activos antes de
/// que el juego abra su primer archivo. `NVSW_MODS=0` en `entorno.txt` arranca sin nada de esto.
fn preparar_mods(data: &Path) {
    if std::env::var("NVSW_MODS").is_ok_and(|v| v.trim() == "0") {
        log("[mods] apagado (NVSW_MODS=0)");
        return;
    }
    let own = match host::own_folder() {
        Ok(own) => own,
        Err(e) => return log(&format!("[mods] sin la carpeta propia, no se usan: {e}")),
    };
    let carpeta = mods_carpeta::carpeta_mods(data);
    if let Err(e) = std::fs::create_dir_all(&carpeta) {
        log(&format!("[mods] no se pudo crear {}: {e}", carpeta.display()));
    }
    let plugins = engine_platform::machine_table::plugins_txt(&own, "game");
    for linea in mods_carpeta::instalar(data, &plugins) {
        log(&format!("[mods] {linea}"));
    }
}

/// Bloque 111: el modo rápido de CPU de libnx mientras el juego carga (como `boost.rs` de
/// horizon-nx, que midió 174 s → 88 s). `appletSetCpuBoostMode(FastLoad)` sube la CPU de 1020 a
/// 1785 MHz y baja la GPU al mínimo, así que sólo se usa en el arranque, el menú principal y las
/// pantallas de carga; en el mundo (`Screen::Play`) vuelven los relojes de fábrica.
/// `sin-boost.txt` en la carpeta del port lo apaga, para comparar.
#[cfg(target_os = "horizon")]
mod boost {
    use std::sync::atomic::{AtomicU8, Ordering};
    unsafe extern "C" {
        fn appletSetCpuBoostMode(mode: u32) -> u32;
        fn apmInitialize() -> u32;
        fn apmSetPerformanceConfiguration(mode: u32, conf: u32) -> u32;
    }

    /// Bloque 133: el perfil oficial de portátil con la GPU a 460,8 MHz (CPU 1020, memoria
    /// 1331,2: `0x92220008`), el mismo que pueden pedir los juegos de la tienda; no es un
    /// overclock. Se pide al volver de la carga a los relojes de fábrica, sólo con
    /// `NVSW_GPU=460` en `entorno.txt` (sin eso, la GPU queda en 307,2 como hasta el 132).
    fn gpu_de_portatil(log: &impl Fn(&str)) {
        // Bloque 134: 460,8 por defecto (el A/B del 133 dio 10,9 FPS contra 9,5 a 307,2, con el
        // SoC a 39 °C). `NVSW_GPU=307` deja el perfil de fábrica.
        let pedido = std::env::var("NVSW_GPU").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "460".into());
        let conf = match pedido.trim() {
            "460" => 0x9222_0008u32,
            // Bloque 135: la misma GPU con la memoria a 1600 MHz (perfil oficial de portátil).
            "460m" => 0x9222_0007u32,
            "384" => 0x0002_0004u32,
            _ => return,
        };
        let rc = unsafe {
            let rc = apmInitialize();
            if rc != 0 { rc } else { apmSetPerformanceConfiguration(0, conf) }
        };
        log(&format!("[nvhost] bloque 133: GPU de portátil {pedido} MHz (perfil 0x{conf:08x}, rc 0x{rc:x})"));
    }
    /// 0 sin decidir, 1 permitido, 2 apagado o rechazado.
    static PERMITIDO: AtomicU8 = AtomicU8::new(0);
    /// El modo pedido por última vez (0 normal, 1 FastLoad; 255 ninguno).
    static ACTUAL: AtomicU8 = AtomicU8::new(255);

    pub fn poner(rapido: bool, log: impl Fn(&str)) {
        if PERMITIDO.load(Ordering::Relaxed) == 0 {
            let apagado = std::fs::metadata("sdmc:/switch/nv-rs-switch/sin-boost.txt").is_ok();
            PERMITIDO.store(if apagado { 2 } else { 1 }, Ordering::Relaxed);
            if apagado {
                log("[nvhost] bloque 111: modo rápido de CPU apagado (sin-boost.txt)");
            }
        }
        if PERMITIDO.load(Ordering::Relaxed) != 1 {
            return;
        }
        let modo = u8::from(rapido);
        if ACTUAL.swap(modo, Ordering::Relaxed) == modo {
            return;
        }
        let rc = unsafe { appletSetCpuBoostMode(u32::from(modo)) };
        log(&format!(
            "[nvhost] bloque 111: CPU {} a los {:.1} s (rc 0x{rc:x})",
            if rapido { "en modo rápido (1785 MHz)" } else { "a reloj de fábrica" },
            engine_core::reloj_de_arranque()
        ));
        if rc != 0 {
            PERMITIDO.store(2, Ordering::Relaxed);
        }
        if !rapido && rc == 0 {
            gpu_de_portatil(&log);
        }
    }
}

/// Etapa 1 (de nv-rs-directo): `catch_unwind` alrededor de un `panic!`. Si el desenrollado no
/// anda, el proceso aborta acá y el log corta en la línea de «empezando».
fn prueba_desenrollado() -> bool {
    log("[nvhost] etapa 1: prueba de desenrollado (catch_unwind): empezando");
    std::panic::catch_unwind(|| panic!("etapa 1: prueba de desenrollado")).is_err()
}

/// `resume_unwind` desde otro hilo: el camino de `ExitThread` de los hilos del juego.
fn prueba_exit_thread() -> Option<u32> {
    log("[nvhost] etapa 1: prueba de ExitThread (resume_unwind en otro hilo): empezando");
    let hilo = std::thread::spawn(|| {
        std::panic::catch_unwind(|| {
            std::panic::resume_unwind(Box::new(1u32));
        })
        .err()
        .map(|caja| *caja.downcast_ref::<u32>().unwrap_or(&0))
    });
    hilo.join().ok().flatten()
}

/// Registra el `.eh_frame` del ELF en libgcc (de nv-rs-directo, bloque 4): en Horizon no hay
/// `dl_iterate_phdr`, así que `_Unwind_Find_FDE` sólo ve las tablas registradas a mano. Sin esto un
/// pánico que desenrolla aborta el proceso. `__eh_frame_start` lo define el linker script del target.
#[cfg(target_os = "horizon")]
fn registrar_eh_frame() {
    unsafe extern "C" {
        static __eh_frame_start: u8;
        fn __register_frame(begin: *const u8);
    }
    unsafe { __register_frame(core::ptr::addr_of!(__eh_frame_start)) }
}

fn main() {
    // Bloque 105: el reloj de las marcas de `start.txt` empieza acá.
    let _ = engine_core::reloj_de_arranque();
    #[cfg(target_os = "horizon")]
    {
        registrar_eh_frame();
        install_panic_hook();
    }
    log(&format!("[nvhost] nv-rs-switch 0.{PARCHE}: arrancando (bloque {PARCHE})"));
    let desenrolla = prueba_desenrollado();
    log(&format!(
        "[nvhost] etapa 1: el desenrollado {}",
        if desenrolla { "funciona" } else { "NO funciona" }
    ));
    match prueba_exit_thread() {
        Some(c) => log(&format!("[nvhost] etapa 1: resume_unwind en otro hilo, atrapado ({c})")),
        None => log("[nvhost] etapa 1: resume_unwind en otro hilo NO se pudo atrapar"),
    }
    // Bloque 111: la carga del juego (unos 55 s hasta el menú) con la CPU en modo rápido.
    #[cfg(target_os = "horizon")]
    boost::poner(true, |l| log(l));
    // Bloque 64: el camino de salida queda marcado, con el hilo que lo pide (`end_process` lo dice
    // en `stderr.txt` y este atexit en `log.txt`), y el hilo principal se nombra para comparar.
    #[cfg(target_os = "horizon")]
    {
        compat::watch_exit_path();
        // Bloque 67: si el cierre viene de libnx, que antes de desmontar la SD pare los hilos del
        // sonido y los espere (`compat` lo hace en `userAppExit`, el primero que llama `__appExit`).
        let _ = compat::STOP_SOUND.set(host::stop_sound_for_exit);
        let _ = compat::FIN_DE_HILO.set(bloques::fin_de_hilo);
        log(&format!(
            "[nvhost] bloque 64: el hilo principal es 0x{:x}",
            compat::hilo_actual()
        ));
        // Bloque 78: la prioridad del principal, para leer junto con la de los hilos que cambia
        // `NVSW_PRIORIDADES` (los nuevos nacen en 0x3b, bloque 93).
        {
            unsafe extern "C" {
                fn svcGetThreadPriority(out: *mut i32, handle: u32) -> u32;
            }
            let mut prio = -1i32;
            // SAFETY: el pseudo-handle del hilo actual; `prio` vive en esta pila.
            let rc = unsafe { svcGetThreadPriority(&mut prio, 0xFFFF_8000) };
            log(&format!(
                "[nvhost] bloque 78: el hilo principal tiene prioridad 0x{prio:x} (resultado {rc:#x})"
            ));
        }
        // Bloque 73: lo que va a pedir libnx al abrir nvdrv (el símbolo que quedó en el link).
        log(&format!(
            "[nvhost] bloque 73: memoria de transferencia de nvdrv {} MiB",
            unsafe { core::ptr::read_volatile(&raw const __nx_nv_transfermem_size) } >> 20
        ));
    }



    // El perfilador primero: `Host::start` (y su `Engine::new`) lee `NV_PROFILE` una sola vez.
    #[cfg(target_os = "horizon")]
    perfilador_a_la_sd();
    // (El bloque # 38 fijaba acá `NV_THREADS=real`; no tomaba efecto —el esquema lo decide el
    // preset, `threads: stepped`— y se retiró para no dejar una variable de menos en el medio del
    // diagnóstico del audio.)
    // El techo de la memoria y la reserva de emergencia, antes de que el juego asigne nada.
    #[cfg(target_os = "horizon")]
    {
        heap::hold_reserve();
        // La reserva, a mano del hilo que no entra ([`compat::RELEASE_RESERVE`]): una pila de 64
        // MiB que libnx no puede ubicar fue el pánico de la corrida 54 (`thread_host.rs:1057`).
        let _ = compat::RELEASE_RESERVE.set(soltar_reserva);
        log(&techo_de_memoria());
    }
    #[cfg(target_os = "horizon")]
    log(&format!("[nvhost] build del parche {PARCHE}"));
    // Bloque 64: el sha256 del NRO que corre, leído del archivo de la SD. Lo que se verificó
    // por FTP y lo que corre tienen que ser el mismo binario, y hasta ahora el log no lo decía.
    #[cfg(target_os = "horizon")]
    log(&format!("[nvhost] bloque 64: sha del NRO {}", sha_del_nro()));
    #[cfg(target_os = "horizon")]
    {
        // El perfil explícito de entorno.txt se aplica después.
        if let Some(preset) = ajuste_del_panel("sPreset") {
            let preset = preset.to_ascii_lowercase();
            if matches!(preset.as_str(), "fixes" | "vanilla") {
                std::env::set_var("NV_PRESET", preset);
            }
        }
        if let Some(mode) = ajuste_del_panel("bSteppedThreads") {
            match mode.as_str() {
                "1" => std::env::set_var("NV_THREADS", "stepped"),
                "0" => std::env::set_var("NV_THREADS", "real"),
                _ => {}
            }
        }
        // Bloque 27: la corrida es una partida del launcher (`host::fixes::is_play_run`): sólo así
        // el host lee las claves `[nv-rs ...]` del `Fallout.ini` del juego (la copia de
        // `Fallout-switch.ini`, donde guarda el panel). Sin esto se ignoraban todas las de la
        // pestaña nv-rs y las de gráficos que son de nv-rs (límite, contador, AO, sombras).
        if std::env::var_os("NV_SETTINGS").is_none() {
            std::env::set_var("NV_SETTINGS", "sdmc:/switch/nv-rs-switch/settings.ini");
        }
        // Bloque 161: la lista de pipelines de `d3d9-wgpu` (la que trae nv-rs, `data/pipelines.txt`,
        // y la que va sumando cada partida) sólo se lee con `NV_WGPU_CACHE`, que en la PC pone el
        // launcher. Sin ella la Switch hacía antes del menú sólo los módulos (763), y cada pipeline
        // nuevo compilaba con UAM en el dibujo que lo pedía: 0,7 s de media y hasta 4,5 s de
        // congelamiento (VATS, zonas nuevas; corrida del 17/12). Con la lista, los pipelines que ya
        // se vieron se hacen antes de jugar (y su DKSH queda en `shader_cache_b`). La carpeta la crea
        // la PC (`corrida.py preparar`, o un MKD por FTP); `NVSW_LISTA=0` la apaga.
        if std::env::var_os("NV_WGPU_CACHE").is_none()
            && std::env::var("NVSW_LISTA").as_deref() != Ok("0")
        {
            std::env::set_var("NV_WGPU_CACHE", "sdmc:/switch/nv-rs-switch/wgpu-cache");
        }
        // El host no crea ni completa los `.ini` del juego en esta corrida (`first_profile` se
        // salta con esta variable): los que haya los escribió el panel y el juego no los lee.
        std::env::set_var("NV_NO_GAME_INI", "1");
        // Bloque 125: las partidas que guarda el juego se quedan en la memoria de nv-rs
        // (`engine_platform::files::Disk`) y se perdían al cerrar. `NV_SAVE_OUT` las copia (.fos y
        // .nvse, temporal y rename) a la carpeta Saves de la SD, de donde el juego las lee al
        // arrancar. `entorno.txt` puede pisarlo.
        std::env::set_var(
            "NV_SAVE_OUT",
            "sdmc:/switch/nv-rs-switch/own/game/Documents/My Games/FalloutNV/Saves",
        );
        // Bloque 100: la base nueva (nv-rs main@a3ec639, 1/12/2026) con los cambios del 96 fusionados.
        // `main` enciende por defecto el dibujo nativo del mundo (`NV_NATIVE_DRAW`, sólo con wgpu, que
        // es lo único que usa la consola); esta primera corrida lo apaga para compararse pareja con
        // el 96, y se enciende en un bloque aparte.
        // Bloque 101: el dibujo nativo de `main` encendido (su valor por defecto): el 100 lo apagó para
        // compararse con el 96 (escena fija 5,8 FPS / 172 ms). `NV_NATIVE_DRAW=0` en el entorno lo
        // vuelve a apagar.
        log("[nvhost] bloque 100: base nueva nv-rs main@a3ec639; bloque 101: dibujo nativo encendido (valor por defecto de main)");
        // La página «Mods» del menú principal: va encendida; `NV_MODS_MENU=0` en `entorno.txt` la apaga.
        std::env::set_var("NV_MODS_MENU", "1");
        // Bloque 113: `entorno.txt` de la SD, líneas `CLAVE=valor` (`#` comenta), puestas en el
        // entorno después de las de arriba (pueden pisarlas): para probar las opciones de nv-rs
        // (`NV_PAR_TASKS`, `NV_PAR_BONES`…) sin compilar otra vez.
        if let Ok(texto) = std::fs::read_to_string("sdmc:/switch/nv-rs-switch/entorno.txt") {
            for linea in texto.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
                if let Some((k, v)) = linea.split_once('=') {
                    std::env::set_var(k.trim(), v.trim());
                    if !v.trim().is_empty() {
                        d3d9_wgpu::frame_rate::panel::note_override(k.trim());
                    }
                    log(&format!("[nvhost] bloque 113: entorno {}={}", k.trim(), v.trim()));
                }
            }
        }
        // b259: una partida que la corrida anterior apartó y no llegó a reemplazar vuelve a su nombre, antes de que el
        // juego las liste. También el `.ini` de la carpeta de arriba.
        if let Some(saves) = std::env::var_os("NV_SAVE_OUT").map(std::path::PathBuf::from) {
            for dir in [Some(saves.as_path()), saves.parent()].into_iter().flatten() {
                for name in host::save_out::restore_replaced(dir) {
                    log(&format!("[guardado259] recuperado {name}: la copia anterior se cortó"));
                }
            }
        }
        let overlays = std::env::var("NVSW_SALTYNX").ok().filter(|s| !s.trim().is_empty())
            .or_else(|| d3d9_wgpu::frame_rate::panel::startup_setting("nv-rs Switch", "bSaltyNX"));
        d3d9_wgpu::nativo::overlay::start(overlays.is_some_and(|v| v.trim() == "1"));
        log_file::en_segundo_plano();
        let _ = std::thread::Builder::new().name("nv-latido".into()).spawn(latido);
        #[cfg(target_os = "horizon")]
        log(&format!("[const198] modo efectivo {:?}", host::constant_span::init()));
        let modo = host::cull_compact::mode();
        log(&format!("[cull192] modo efectivo {modo:?}"));
        if std::env::var("NV_CULL_COMPACT").as_deref() == Ok("1") {
            log("[cull192] 1 equivale a off. Usar check para verificar u on para medir.");
        }
        // Bloque 25: giro de `mutexLock` antes de dormir (`compat::__wrap_mutexLock`).
        let giro_us: u64 = std::env::var("NVSW_MUTEX_GIRO_US").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0).min(1000);
        compat::MUTEX_GIRO_TICKS.store(giro_us * 192 / 10, std::sync::atomic::Ordering::Relaxed);
        log(&format!("[nvhost] bloque 25: mutexLock gira {giro_us} µs antes de dormir ({} ticks)", giro_us * 192 / 10));
        // Bloque 148: la línea vieja del 60 («vanilla, hilos de a uno») ya no era cierta desde el 103
        // y el 134; la que manda es la de `hilos:` más abajo.
        heap::contar(std::env::var("NVSW_CONTAR_MEMORIA").is_ok_and(|v| v.trim() == "1"));
        if std::env::var("NVSW_BLOQUES").is_ok_and(|v| v.trim() == "0") {
            bloques::apagar();
            log("[nvhost] bloque 236: NVSW_BLOQUES=0, sin bloques guardados por hilo");
        }
        log(&format!(
            "[nvhost] bloque 148: perfil NV_PRESET={}, hilos NV_THREADS={}, cuenta de memoria {}",
            std::env::var("NV_PRESET").unwrap_or_default(),
            std::env::var("NV_THREADS").unwrap_or_default(),
            if std::env::var("NVSW_CONTAR_MEMORIA").is_ok_and(|v| v.trim() == "1") { "encendida" } else { "apagada" }
        ));
        // Bloque 61: el mando manda teclas al juego (D-Pad = flechas, A = Return, B = Escape,
        // sostenidas 80 ms para que el sondeo a 30 FPS las vea), el clic dura 100 ms y el ratón
        // relativo del stick derecho va a ~60 px por 100 ms. El perfil no cambia: esta corrida mide
        // la línea base 3D de Goodsprings tal cual la dejó el 60.
        log("[nvhost] bloque 61: D-Pad = flechas, A = Return, B = Escape (80 ms) y clic de 100 ms; stick derecho a 60 px por 100 ms");
        // Bloque 62: el mando de la consola se ofrece al juego como un mando Xbox 360
        // (`XInputGetState`, usuario 0), que es lo que lo hace pasar a su interfaz de consola
        // (menú, Pip-Boy e inventario sin cursor de ratón). Las teclas del 61 quedan de respaldo.
        log("[nvhost] bloque 62: el mando de la consola se ofrece como XInput (usuario 0); las teclas del 61 quedan de respaldo");
        // Bloque 63: con el juego ya en su interfaz de consola, el teclado y el ratón del 61 sobran:
        // una pulsación de B mandaba a la vez `XINPUT_GAMEPAD_B` y `DIK_ESCAPE` (dos acciones) y cada
        // lectura de 10 ms llenaba la cola Win32 del juego. Sólo queda el atajo del panel (L+R+-).
        // `NV_PAD_KBM=1` enciende las dos vías a la vez, como en el 62.
        log("[nvhost] bloque 63: el mando es sólo XInput; las teclas y el ratón del 61 quedan apagados (NV_PAD_KBM=1 los enciende)");
        // Bloque 64: la entrada a libnx/newlib desde los hilos del juego. `compat::thread_start`
        // le da a cada hilo su `struct _reent` antes de correr; sin eso, la primera llamada que
        // escribe `errno` desde un hilo secundario (`lstat` de `host_folders`) moría con un Data
        // Abort en 0x0 y el juego no pasaba de la primera imagen.
        log("[nvhost] bloque 64: cada hilo del juego recibe su struct _reent de newlib antes de correr (sin él, lstat/stat/errno desde un hilo secundario morían con Data Abort en 0x0)");
        apartar_ini_del_host();
        // Bloque 104: el `Fallout.ini` del juego sale de `sdmc:/switch/nv-rs-switch/Fallout-switch.ini`
        // cuando está (el `Fallout_default.ini` del juego con los cambios de la Switch); sin ese
        // archivo el juego arranca con sus valores internos, como desde el 60.
        poner_fallout_ini_de_la_switch();
        poner_preferencias_de_la_switch();
    }
    #[cfg(target_os = "horizon")]
    decir_esquema_de_hilos();
    log("[nvhost] nv-rs: arrancando el host");

    let data = data_folder();
    log(&format!("[nvhost] Data: {}", data.display()));
    preparar_mods(&data);
    // Bloque 80: los íconos de los botones con las letras de la Switch (A↔B, X↔Y), antes de que el
    // juego cree la primera textura.
    match host::cambiar_iconos_del_mando(&data, log) {
        Ok(n) => log(&format!("[nvhost] bloque 80: {n} íconos del mando listos para cambiar (A<->B, X<->Y)")),
        Err(e) => log(&format!("[nvhost] bloque 80: los íconos quedan como Xbox: {e}")),
    }
    // La elección de arreglos del jugador: la de fábrica (`vanilla`), que es la que usa
    // `Host::start`; leer el Fallout.ini del jugador es un paso aparte.
    //
    // Bloque 63: `Host::start` es `start_with(.., Choice::vanilla())` y `Choice::vanilla()` deja los
    // hilos en `stepped`: `NV_THREADS=real` no llegaba al motor y la corrida con el teclado apagado
    // siguió siendo de un hilo por vez (`stderr.txt`: «threads: stepped (NV_THREADS=real runs them
    // side by side)») aunque `log.txt` dijera `real`. El esquema se fija al armar el `Engine`, así
    // que la elección se arma acá con los hilos que pide `NV_THREADS` y el resto del perfil igual
    // que el 62, que es contra lo que se mide.
    //
    // Bloque 151: hasta acá la elección salía de `Choice::vanilla()` y `NV_PRESET` y las variables de
    // cada arreglo (`NV_HAVOK_REFS`, `NV_DRAW_THREAD`, `NV_GRID_STEPS`...) no llegaban al motor:
    // `stderr.txt` decía «Preset vanilla: no fix on» en todas las corridas aunque el log dijera
    // `NV_PRESET=fixes`. Ahora se lee como en PC (`Choice::read`: el preset y los arreglos del
    // entorno), y los hilos y el hilo de render se fijan igual que antes. `NVSW_ELECCION=vanilla`
    // vuelve a lo de antes.
    let mut choice = if std::env::var("NVSW_ELECCION").is_ok_and(|v| v.trim() == "vanilla") {
        log("[nvhost] bloque 151: elección de arreglos vanilla (NVSW_ELECCION=vanilla)");
        host::fixes::Choice::vanilla()
    } else {
        match host::fixes::Choice::read() {
            Ok(c) => c,
            Err(e) => {
                log(&format!("[nvhost] bloque 151: no se pudo leer la elección de arreglos ({e}): vanilla"));
                host::fixes::Choice::vanilla()
            }
        }
    };
    if let Ok(hilos) = std::env::var("NV_THREADS") {
        if !hilos.trim().is_empty() {
            choice.threads = hilos;
        }
    }
    log(&format!(
        "[nvhost] bloque 63: esquema de hilos que recibe el motor: {}",
        choice.threads
    ));
    // Bloque 91: las llamadas de D3D9 en un hilo de render propio (en PC es el modo de juego): el
    // frame se graba y se envía mientras el juego sigue con el siguiente, y las consultas de
    // oclusión no esperan a la GPU.
    //
    // Bloque 26: deja de ser fijo. `NV_RENDER_THREAD` (`entorno.txt`) manda; si no está, la fila
    // «Hilo de dibujo» del panel (`bRenderThread` en `settings.ini`, `0` = en el hilo del juego);
    // sin ninguna de las dos, encendido como desde el 91.
    let (render_thread, de_donde) = match std::env::var("NV_RENDER_THREAD") {
        Ok(v) if !v.trim().is_empty() => (v.trim() != "0", "NV_RENDER_THREAD"),
        _ => match ajuste_del_panel("bRenderThread") {
            Some(v) => (v != "0", "bRenderThread del panel"),
            None => (choice.render_thread, "host"),
        },
    };
    choice.render_thread = render_thread;
    log(&format!(
        "[nvhost] bloque 26: hilo de render {} (render_thread = {render_thread}, {de_donde})",
        if render_thread { "encendido" } else { "apagado: las llamadas de D3D9 van en el hilo del juego" }
    ));
    log(&format!("[nvhost] bloque 151: {}", choice.describe()));
    // Bloque 27: si el `Fallout.ini` del juego entró (partida del launcher) o por qué no.
    match host::fixes::play_run_taken_as_test(&choice, |name| std::env::var(name).ok()) {
        Some(why) => log(&format!("[nvhost] bloque 27: las claves [nv-rs ...] del Fallout.ini NO se leen: {why}")),
        None if std::env::var_os("NV_SETTINGS").is_some() => {
            log("[nvhost] bloque 27: partida del launcher: se leen las claves [nv-rs ...] del Fallout.ini")
        }
        None => log("[nvhost] bloque 27: sin NV_SETTINGS: las claves [nv-rs ...] del Fallout.ini no se leen"),
    }
    let started = host::Host::start_with(&data, &choice);
    // Qué devolvió exactamente `host::start`: el host listo, o el `Err` del host con su mensaje.
    // Un `Ok` seguido de la vuelta al hbmenu y un `Err` dicen cosas distintas: el primero deja al
    // motor vivo sin frames, el segundo lo termina antes de empezar.
    match &started {
        Ok(_) => log("[nvhost] host::start terminó: Ok(host)"),
        Err(e) => log(&format!("[nvhost] host::start terminó: Err({e:?})")),
    }
    let mut game = match started {
        Ok(host) => host,
        Err(e) => {
            log(&format!("[nvhost] error: {e}"));
            host::end_process(host::error_status(&e));
        }
    };
    log(&format!("[nvhost] {}", game.describe()));
    // El final de `main` del juego cierra la corrida, como en `nv-viewer`: con el estado que el
    // juego devolvió, el de su `ExitProcess` o 3 si se detuvo (un fallo, una función sin traducir,
    // una llamada que la plataforma no provee), después de los ganchos de salida.
    game.at_main_end = Some(Box::new(|_game, end: host::player_move::MainEnd| {
        // Bloque 64: qué final fue (un `Returned`, el `ExitProcess` del juego o una parada) y desde
        // qué hilo, antes de que `end_process` cierre el proceso.
        #[cfg(target_os = "horizon")]
        log(&format!(
            "[nvhost] bloque 64: el main del juego termina: {end:?} (hilo 0x{:x})",
            compat::hilo_actual()
        ));
        host::run_exit_hooks();
        host::end_process(end.status());
    }));
    game.end_if_main_ended();

    // Bloque 64: la reserva de emergencia vuelve al heap **antes del primer frame**. En el 57
    // volvía en el frame 60, y la corrida del 64 no llega al frame 1: los 64 MiB quedaban tomados
    // justo cuando el mundo pide su primera tanda de texturas (el #10 del pipeline). El `rust_oom`
    // del audio que la reserva cubría está cerrado en `ds-mix` (tope y `try_reserve`, # 56), y el
    // `malloc` de C de `nv50_ir` no puede tocar memoria de Rust igual.
    #[cfg(target_os = "horizon")]
    if heap::release_reserve() {
        log("[nvhost] bloque 64: reserva de emergencia devuelta al heap (64 MiB) antes del primer frame");
    }
    // b201: le da al jugador los sticks de ahora y no los del cuadro anterior. Prendido desde la b252 (`NVSW_STICK_FRESCO=0`
    // lo apaga): en el salón, 198 y 200 ms del stick a la pantalla contra 220 y 231, con los mismos FPS.
    let stick_fresco = !std::env::var("NVSW_STICK_FRESCO").is_ok_and(|v| v.trim() == "0");
    log(&format!("[stick201] modo efectivo {}", if stick_fresco { "On" } else { "Off" }));
    // Los frames de `main`. Sin entrada por ahora: el juego avanza con teclas y mouse en cero.
    let mut frames: u64 = 0;
    let log_cada: u64 = std::env::var("NVSW_LOG_CADA").ok().and_then(|v| v.parse().ok()).filter(|&n| n > 0).unwrap_or(600); // bloque 131: por defecto cada 600 (A/B del 129: lógica 87 → 70 ms)
    let pausa_us: u64 = std::env::var("NVSW_PAUSA_US").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    log(&format!("[nvhost] bloque 116: marca de frame cada {log_cada} frames, pausa entre frames {pausa_us} µs"));
    #[cfg(target_os = "horizon")]
    if std::env::var("NVSW_PERFIL_HOST").is_ok_and(|v| v.trim() == "1") {
        perfil_host::arrancar(log);
    }
    // b233: `NVSW_ATAJOS_233=0` apaga la matriz de a cuatro y la memoria de los `dynamic_cast` (para medir
    // contra lo de antes); `NVSW_MATRICES_COMPROBAR=1` compara la primera con la de siempre, en este
    // procesador, y la apaga si una sola da distinto.
    if std::env::var("NVSW_ATAJOS_233").is_ok_and(|v| v.trim() == "0") {
        engine_core::x87::set_batched(false);
        log("[nvhost] bloque 233: atajos apagados");
    }
    // b237: las referencias que todavía no pueden ser obstáculo se revisan cada vez menos seguido, y el
    // resto de una división va directo. `=0` apaga cada una; con `NVSW_TIRONES` se cuenta la cola.
    let prendido = |v: &str| !std::env::var(v).is_ok_and(|x| x.trim() == "0");
    let contar = std::env::var("NVSW_TIRONES").is_ok_and(|v| v.trim() != "0");
    host::atajos_237(prendido("NVSW_COLA_OBSTACULOS"), prendido("NVSW_FMOD_DIRECTO"), contar.then_some(log as fn(&str)));
    // b238: `NVSW_CAMINO_FONDO=1` pide de fondo el camino de un personaje que se acerca (el tirón de ~200 ms).
    let de_fondo = std::env::var("NVSW_CAMINO_FONDO").is_ok_and(|v| v.trim() == "1");
    host::caminos_238(de_fondo, contar.then_some(log as fn(&str)));
    if std::env::var("NVSW_MATRICES_COMPROBAR").is_ok_and(|v| v.trim() == "1") {
        match engine_core::x87::x87_transform_product_check(60_000) {
            Ok((hechas, dejadas)) => log(&format!(
                "[nvhost] bloque 233: matrices iguales: {hechas} comparadas, {dejadas} por el camino de siempre"
            )),
            Err(e) => {
                engine_core::x87::set_batched(false);
                log(&format!("[nvhost] bloque 233: MATRICES DISTINTAS, atajos apagados: {e}"));
            }
        }
    }
    // Bloque 110: `comandos.txt` de la SD, líneas «SEGUNDOS comando» (segundos desde el arranque
    // del proceso; `#` comenta): cada comando corre una vez en la consola del juego, entre dos
    // frames de main, cuando pasa su tiempo. Sin el archivo, nada.
    #[cfg(target_os = "horizon")]
    let mut comandos: Vec<(f64, String)> = std::fs::read_to_string("sdmc:/switch/nv-rs-switch/comandos.txt")
        .map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .filter_map(|l| {
                    let (s, c) = l.split_once(char::is_whitespace)?;
                    Some((s.parse::<f64>().ok()?, c.trim().to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    #[cfg(target_os = "horizon")]
    if !comandos.is_empty() {
        log(&format!("[nvhost] bloque 110: {} comandos de consola programados", comandos.len()));
    }
    // b207: `NVSW_RUTA=1` recorre `ruta.txt` y mide cada tramo cuadro por cuadro ([`ruta`]).
    #[cfg(target_os = "horizon")]
    let mut ruta: Option<ruta::Ruta> = None;
    #[cfg(target_os = "horizon")]
    let mut orden_de_ruta = String::new();
    #[cfg(target_os = "horizon")]
    if std::env::var("NVSW_RUTA").is_ok_and(|v| v.trim() == "1") {
        match std::fs::read_to_string("sdmc:/switch/nv-rs-switch/ruta.txt")
            .map_err(|e| e.to_string())
            .and_then(|t| ruta::Ruta::leer(&t))
        {
            Ok(r) => {
                log(&format!("[ruta207] {} pasos", r.pasos()));
                ruta = Some(r);
            }
            Err(e) => log(&format!("[ruta207] cortada: ruta.txt: {e}")),
        }
    }
    // Bloque 170: el registro de tirones de nv-rs (`host::hitch_log`): una línea por frame que se
    // nota como salto, con la causa probable y dónde se fue el tiempo. En la PC lo arranca su bucle
    // de frames; acá nadie lo creaba, así que `NVSW_TIRONES` (el archivo de sus líneas, bloque 35)
    // quedaba vacío. Sólo con `NVSW_TIRONES` puesto: sin él no se cuenta nada (los contadores se
    // encienden con el registro).
    let mut tirones = std::env::var("NVSW_TIRONES")
        .is_ok_and(|v| !v.trim().is_empty())
        .then(host::hitch_log::HitchLog::from_env)
        .flatten();
    if tirones.is_some() {
        #[cfg(target_os = "horizon")]
        d3d9_wgpu::pad_timing::iniciar();
        #[cfg(target_os = "horizon")]
        host::ogg_timing::enable();
        log("[nvhost] bloque 170: registro de tirones encendido (NVSW_TIRONES)");
    }
    loop {
        game.set_keys_down(&[]);
        game.mouse([0; 3], [false; 8]);
        // b201: el cuadro mueve al jugador antes de leer el mando (`engine_platform::xinput::before_main_frame`).
        game.before_main_frame(stick_fresco);
        if !game.main_frame() {
            break;
        }
        frames += 1;
        if let Some(t) = tirones.as_mut() {
            t.record(&mut game.engine, None);
            #[cfg(target_os = "horizon")]
            d3d9_wgpu::pad_timing::frame(frames);
        }
        // Lo que mira el latido: un frame que no termina deja este número quieto.
        #[cfg(target_os = "horizon")]
        FRAMES_SEEN.store(frames, std::sync::atomic::Ordering::Relaxed);
        #[cfg(target_os = "horizon")]
        d3d9_wgpu::nativo::overlay::poll();
        // Bloque 111: rápido en las cargas. Bloque 166: sólo en las cargas y el menú principal; antes
        // también en VATS, el Pip-Boy y los diálogos (cuentan como menú), que subían la CPU a 1785
        // sin que el usuario pidiera OC. `NVSW_BOOST_MENUS=1` vuelve a lo de antes.
        #[cfg(target_os = "horizon")]
        boost::poner(
            match host::uncap::screen(&game.engine) {
                host::uncap::Screen::Play => false,
                host::uncap::Screen::Loading => true,
                host::uncap::Screen::Menu => host::uncap::main_menu(&game.engine) || boost_en_menus(),
            },
            |l| log(l),
        );
        #[cfg(target_os = "horizon")]
        while comandos.first().is_some_and(|(s, _)| engine_core::reloj_de_arranque() >= *s) {
            let (s, c) = comandos.remove(0);
            // Bloque 140: al hilo principal del juego (correrlo acá lo cerraba).
            host::programar_linea_de_consola(&c);
            log(&format!(
                "[nvhost] bloque 140: consola «{c}» programada a los {:.1} s (pedida a los {s} s, frame {frames})",
                engine_core::reloj_de_arranque()
            ));
        }
        // b231: las opciones del menú rápido que el juego toma en vivo, en su hilo principal.
        #[cfg(target_os = "horizon")]
        {
            use d3d9_wgpu::frame_rate::panel::Live;
            for cambio in d3d9_wgpu::frame_rate::panel::take_live() {
                let (nombre, valor) = match cambio {
                    Live::Float(n, v) => (n, v.to_bits()),
                    Live::Int(n, v) => (n, v as u32),
                    Live::Bool(n, v) => (n, u32::from(v)),
                };
                host::programar_ajuste(host::Ajuste { nombre, valor });
            }
            for (nombre, ok) in host::ajustes_hechos() {
                log(&format!("[nvhost] bloque 231: {nombre} {}", if ok { "aplicada en vivo" } else { "sin aplicar: no está donde se esperaba" }));
            }
        }
        // Bloque 154: lo que pidió la pestaña Debug del panel, a la misma cola (hilo principal del juego).
        #[cfg(target_os = "horizon")]
        for c in d3d9_wgpu::frame_rate::panel::debug_take() {
            host::programar_linea_de_consola(&c);
            log(&format!("[nvhost] bloque 154: panel Debug pidió «{c}»"));
        }
        #[cfg(target_os = "horizon")]
        for (c, ok) in host::lineas_de_consola_hechas() {
            if let Some(r) = ruta.as_mut().filter(|_| c == orden_de_ruta) {
                r.orden_hecha(ok);
            }
            log(&format!(
                "[nvhost] bloque 140: consola «{c}» a los {:.1} s: {}",
                engine_core::reloj_de_arranque(),
                if ok { "compiló y corrió" } else { "no compiló" }
            ));
            d3d9_wgpu::frame_rate::panel::debug_said(format!(
                "{c}: {}",
                if ok { "hecho" } else { "no compilo" }
            ));
        }
        #[cfg(target_os = "horizon")]
        if let Some(r) = ruta.as_mut() {
            let pantalla = match host::uncap::screen(&game.engine) {
                host::uncap::Screen::Play => ruta::Pantalla::Juego,
                host::uncap::Screen::Menu if host::uncap::main_menu(&game.engine) => ruta::Pantalla::MenuPrincipal,
                _ => ruta::Pantalla::Otra,
            };
            // El jugador (`011dea3c`): el ángulo z en +0x2c y la posición desde +0x30.
            let donde = match game.engine.mem.u32(0x011d_ea3c) {
                0 => [0.0; 4],
                p => [0x30u32, 0x34, 0x38, 0x2c].map(|o| game.engine.mem.f32(p + o)),
            };
            for a in r.cuadro(engine_core::reloj_de_arranque(), pantalla, d3d9_wgpu::latido::dibujos(), donde) {
                match a {
                    ruta::Accion::Orden(t) => {
                        host::programar_linea_de_consola(&t);
                        orden_de_ruta = t;
                    }
                    ruta::Accion::Mando(m) => d3d9_wgpu::latido::poner_mando(m.map(|m| (m.sticks, m.botones))),
                    ruta::Accion::Linea(l) => log(&l),
                    // Al final, para no escribir en la SD durante un tramo.
                    ruta::Accion::Fin(csv) => {
                        if let Err(e) = std::fs::write("sdmc:/switch/nv-rs-switch/ruta.csv", csv) {
                            log(&format!("[ruta207] ruta.csv: {e}"));
                        }
                    }
                }
            }
            if r.terminada() {
                ruta = None;
            }
        }
        // Bloque 64: una marca por frame. La corrida que se cerró en el #10 no dejó rastro en
        // ninguna salida, así que lo único que puede decir dónde quedó es el último frame vivo.
        // Bloque 114: la marca cada 600 frames, no en cada uno. Cada línea abre, escribe, vacía y
        // cierra `log.txt` en la SD desde este hilo (el que hace avanzar los frames del juego): eran
        // ~1.900 escrituras por corrida compitiendo con las lecturas del juego. El latido sigue
        // viendo `FRAMES_SEEN` en cada frame.
        // Bloque 116: las dos cosas se eligen desde `entorno.txt` para medirlas: `NVSW_LOG_CADA`
        // (frames entre marcas; 1 = cada frame, como hasta el 113; por defecto 600) y `NVSW_PAUSA_US`
        // (una pausa entre frames, sin tocar la SD; por defecto 0).
        if frames % log_cada == 0 {
            log(&format!("[nvhost] frame {frames}"));
            #[cfg(target_os = "horizon")]
            log(&memoria_por_duenio(&game.engine, frames));
            // b233: el pase del turno entre el juego y este bucle, promedio por cuadro.
            #[cfg(target_os = "horizon")]
            if tirones.is_some() {
                let (pedidos, sueltos, lotes) = bloques::cuentas();
                log(&format!("[nvhost] bloque 236: de los bloques chicos, desde la línea anterior: {pedidos} a malloc, {sueltos} a free, {lotes} lotes de otro hilo (frame {})", FRAMES_SEEN.load(std::sync::atomic::Ordering::Relaxed)));
            }
            if let Some(pase) = tirones.as_mut().and_then(|t| t.take_gap_average()) {
                log(&format!("[nvhost] bloque 233: pase entre cuadros {pase}"));
            }
        }
        if pausa_us > 0 {
            std::thread::sleep(std::time::Duration::from_micros(pausa_us));
        }
        // Bloque 63: cuántos hilos invitados creó el juego y con qué pila. El 62 murió una vez con
        // `OutOfMemory` al crear una corrutina de 64 MiB (`thread_host.rs:1057`); ahora la reserva
        // baja a 1 MiB (512 y 256 si el sistema no la da) y esto lo deja dicho en `log.txt`.
        #[cfg(target_os = "horizon")]
        {
            let (creados, kib, reducidas) = game.engine.corrutinas();
            if creados != HILOS_VISTOS.swap(creados, std::sync::atomic::Ordering::Relaxed) {
                log(&format!(
                    "[nvhost] bloque 63: el juego tiene {creados} hilos invitados con pila de {kib} KiB ({reducidas} con la pila reducida por falta de memoria)"
                ));
            }
        }
        if game.repeatable_end() {
            host::end_process(0);
        }
    }
    log(&format!("[nvhost] {frames} frames; main terminó"));
    host::end_process(0);
}

/// Bloque 166: `NVSW_BOOST_MENUS=1` (en `entorno.txt`) vuelve a pedir el modo rápido en todos los
/// menús (VATS, Pip-Boy, diálogos), como antes del 166. Leído una vez.
#[cfg(target_os = "horizon")]
fn boost_en_menus() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("NVSW_BOOST_MENUS").is_ok_and(|v| v.trim() == "1"))
}

#[cfg(test)]
mod pruebas_opciones_del_juego {
    use super::*;

    /// Brillo y volumen del menú del juego pasan; la resolución y las secciones gráficas, no.
    #[test]
    fn pasan_las_opciones_del_menu_y_no_las_graficas() {
        let propio = "[Display]\r\niSize W=1280\r\nfGamma=1.0000\r\n\r\n[Water]\r\nbUseWaterReflections=0\r\n";
        let juego = "[Display]\niSize W=640\nfGamma=1.2500\n[Audio]\nfDefaultMusicVolume=0.3000\n[Water]\nbUseWaterReflections=1\n";
        let (nuevo, cambios) = mezclar_opciones_del_juego(propio, juego);
        assert_eq!(cambios, 2);
        assert_eq!(valor_ini(&nuevo, "Display", "fGamma").as_deref(), Some("1.2500"));
        assert_eq!(valor_ini(&nuevo, "Display", "iSize W").as_deref(), Some("1280"));
        assert_eq!(valor_ini(&nuevo, "Water", "bUseWaterReflections").as_deref(), Some("0"));
        assert_eq!(valor_ini(&nuevo, "Audio", "fDefaultMusicVolume").as_deref(), Some("0.3000"));
        assert!(!nuevo.contains("\r\n\n") && nuevo.ends_with("\r\n"));
    }

    /// Lo que ya coincide no cuenta como cambio.
    /// Bloque 224: cambia la clave que está, agrega la que falta y deja el resto igual.
    #[test]
    fn la_cache_de_sonido_respeta_lo_que_puso_el_usuario() {
        let ini = "[Audio]\r\niAudioCacheSize=2048\r\niMaxSizeForCachedSound=512\r\n";
        let (n, hechas) = super::poner_cache_de_sonido(ini);
        assert_eq!((n.as_str(), hechas), ("[Audio]\r\niAudioCacheSize=16384\r\niMaxSizeForCachedSound=512\r\n", 1));
        let (n, hechas) = super::poner_cache_de_sonido("[General]\nx=1\n");
        assert_eq!(hechas, 2);
        assert_eq!(super::valor_ini(&n, "Audio", "iMaxSizeForCachedSound").as_deref(), Some("2048"));
        // Y no pasan de la copia del juego al archivo del usuario; las del menú, sí.
        let (n, cambios) = super::mezclar_opciones_del_juego("", "[Audio]\niAudioCacheSize=16384\nfMusicVolume=0.5\n");
        assert_eq!(cambios, 1);
        assert!(n.contains("fMusicVolume=0.5") && !n.contains("iAudioCacheSize"));
    }

    #[test]
    fn las_claves_de_prueba_van_en_su_seccion() {
        let ini = "[LOD]\nfA=5\nfB=2\n[General]\nfA=9\n";
        let (n, hechas) = super::aplicar_ini_de_prueba(ini, "LOD:fA:1.5; General:bHilos:1;mal;");
        assert_eq!(hechas, 2);
        assert_eq!(super::valor_ini(&n, "LOD", "fA").as_deref(), Some("1.5"));
        assert_eq!(super::valor_ini(&n, "LOD", "fB").as_deref(), Some("2"));
        assert_eq!(super::valor_ini(&n, "General", "fA").as_deref(), Some("9"));
        assert_eq!(super::valor_ini(&n, "General", "bHilos").as_deref(), Some("1"));
        assert_eq!(super::aplicar_ini_de_prueba(ini, "").0, ini);
    }

    #[test]
    fn sin_diferencias_no_hay_cambios() {
        let propio = "[Audio]\nfDefaultMusicVolume=0.3000\n";
        assert_eq!(mezclar_opciones_del_juego(propio, propio).1, 0);
    }
}

