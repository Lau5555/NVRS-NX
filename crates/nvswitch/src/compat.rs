//! Los símbolos que el target de Horizon enlaza con `--wrap` y que libnx/newlib no definen.
//!
//! `targets/aarch64-nintendo-horizon.json` pasa `--wrap=threadCreate`, `rename`, `fchmod`,
//! `rmdir`, `nwindowConfigureBuffer`, `nwindowQueueBuffer`, `nwindowReleaseBuffers` y
//! `bqDequeueBuffer`: toda referencia a esas funciones va a `__wrap_<nombre>`, que tiene que
//! existir. En bevy-horizon las implementa `crates/bevy_horizon/src/compat.rs` (con las
//! correcciones del window manager). Acá van las versiones mínimas: pasar la llamada a la función
//! real (`__real_<nombre>`) y las dos correcciones baratas que nv-rs ya necesita (un `fchmod`
//! `ENOSYS` es éxito en Horizon). El resto de ese archivo (puntero de hilo, política de núcleos,
//! formatos del NWindow) es lo que hay que traer cuando entre el host.
//!
//! Además define `sysconf`, `getrandom`, `_getentropy_r`, `_init` y `_fini`, que std y newlib
//! referencian y devkitA64 no trae para Horizon.

#[path = "detached.rs"]
pub mod detached;

use core::ffi::{c_char, c_int, c_long, c_void};

unsafe extern "C" {
    /// newlib/libnx real, con el nombre que les da `--wrap`.
    fn __real_fchmod(fd: c_int, mode: u32) -> c_int;
    fn __real_rename(old: *const c_char, new: *const c_char) -> c_int;
    fn __real_rmdir(path: *const c_char) -> c_int;
    fn __real_nwindowConfigureBuffer(nw: *mut c_void, slot: i32, buf: *mut c_void) -> u32;
    fn __real_nwindowQueueBuffer(nw: *mut c_void, slot: i32, fence: *const c_void) -> u32;
    fn __real_nwindowReleaseBuffers(nw: *mut c_void) -> u32;
    fn __real_bqDequeueBuffer(
        binder: *mut c_void,
        is_async: bool,
        width: u32,
        height: u32,
        format: i32,
        usage: u32,
        slot: *mut i32,
        fence: *mut c_void,
    ) -> u32;
    fn __real_threadCreate(
        t: *mut c_void,
        entry: Option<unsafe extern "C" fn(*mut c_void)>,
        arg: *mut c_void,
        stack_mem: *mut c_void,
        stack_sz: usize,
        prio: c_int,
        cpuid: c_int,
    ) -> u32;

    fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;

    /// newlib, para la estructura que ve cada hilo nuevo (no `Box`: no hay que depender del
    /// allocator del juego dentro de `pthread_create`).
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);

    /// libnx: ChaCha sembrado por el kernel; no necesita sesión de servicio.
    fn randomGet(buf: *mut c_void, len: usize);
    /// libnx: fija el estado de "reproducción de video" del applet, que es lo que impide que el
    /// sistema atenúe y apague la pantalla. libnx lo declara `bool`; acá va como `u8` (1 / 0).
    fn appletSetMediaPlaybackState(state: u8) -> u32;
    fn __errno() -> *mut c_int;
}

// newlib <sys/errno.h>
const ENOSYS: c_int = 88;
const EFAULT: c_int = 14;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_fchmod(fd: c_int, mode: u32) -> c_int {
    let rc = unsafe { __real_fchmod(fd, mode) };
    // Los sistemas de archivos de Horizon no tienen bits de permiso: `fs::copy` de std llama
    // `fchmod` y se quedaría con un archivo vacío si el ENOSYS saliera.
    if rc == -1 && unsafe { *__errno() } == ENOSYS {
        return 0;
    }
    rc
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_rename(old: *const c_char, new: *const c_char) -> c_int {
    unsafe { __real_rename(old, new) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_rmdir(path: *const c_char) -> c_int {
    unsafe { __real_rmdir(path) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_nwindowConfigureBuffer(
    nw: *mut c_void,
    slot: i32,
    buf: *mut c_void,
) -> u32 {
    unsafe { __real_nwindowConfigureBuffer(nw, slot, buf) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_nwindowQueueBuffer(
    nw: *mut c_void,
    slot: i32,
    fence: *const c_void,
) -> u32 {
    unsafe { __real_nwindowQueueBuffer(nw, slot, fence) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_nwindowReleaseBuffers(nw: *mut c_void) -> u32 {
    unsafe { __real_nwindowReleaseBuffers(nw) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_bqDequeueBuffer(
    binder: *mut c_void,
    is_async: bool,
    width: u32,
    height: u32,
    format: i32,
    usage: u32,
    slot: *mut i32,
    fence: *mut c_void,
) -> u32 {
    unsafe {
        __real_bqDequeueBuffer(
            binder, is_async, width, height, format, usage, slot, fence,
        )
    }
}

unsafe extern "C" {
    /// libsysbase (<sys/iosupport.h>): el índice del dispositivo de `path`, -1 si la ruta no tiene
    /// ninguno (`sdmc:`, `nand:`… son los que registra libnx).
    fn FindDevice(path: *const c_char) -> c_int;
    /// El `_stat_r` de verdad: libsysbase lo define y `--wrap=_stat_r` le da este nombre.
    fn __real__stat_r(r: *mut c_void, path: *const c_char, st: *mut c_void) -> c_int;
    /// Bloque 85: la tabla de dispositivos de libsysbase (`devoptab_list[STD_MAX]`, 35 entradas).
    static devoptab_list: [*const u8; 35];
}

// newlib <sys/errno.h>
const ENOENT: c_int = 2;

/// Bloque 84: cuántas rutas sin dispositivo se anotaron (se cortan en 20).
static SIN_DEVICE_DICHAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Bloque 84: `_stat_r` de newlib con una ruta que no tiene dispositivo.
///
/// `_stat_r` de libsysbase saca el dispositivo con `FindDevice(path)` y, cuando la ruta no tiene
/// ninguno, sigue con `devoptab_list[-1]`: lee fuera de la tabla y el proceso muere con `2168-0002
/// Data Abort` en 0x40 (corrida del 83: `_stat_r` <- `std::sys::fs::metadata` <-
/// `engine_platform::files::attributes` <- `get_file_attributes_a` <- `crt::access_s` <-
/// `engine_bs` `file_finder_get_file_ov2` <- `bsshader::compile_hlsl`). Acá, si no hay dispositivo,
/// se anota la ruta en `log.txt` y se contesta -1 con `ENOENT`, sin llamar al real; si lo hay, va al
/// real. `r` y `st` van como punteros opacos: no se leen. La línea sale con `open`/`write`/`close`
/// de libc y no con `std`, que vuelve a llamar a `stat`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap__stat_r(
    r: *mut c_void,
    path: *const c_char,
    st: *mut c_void,
) -> c_int {
    if path.is_null() {
        unsafe { *__errno() = EFAULT };
        return -1;
    }
    // Bloque 85: lo del `_stat_r` real, con una sola lectura de la entrada del dispositivo. Si
    // otro hilo la vació entre `FindDevice` y el uso (el crash del 83: índice 3, entrada nula), se
    // contesta como sin dispositivo en vez de leer `NULL->stat_r`.
    let dev = unsafe { FindDevice(path) };
    if (0..35).contains(&dev) {
        let tabla = (&raw const devoptab_list).cast::<*const u8>();
        let entrada = unsafe { core::ptr::read_volatile(tabla.add(dev as usize)) };
        if !entrada.is_null() {
            let stat_r = unsafe { core::ptr::read_volatile(entrada.add(64).cast::<usize>()) };
            if stat_r == 0 {
                unsafe { *__errno() = ENOSYS };
                return -1;
            }
            let datos = unsafe { core::ptr::read_volatile(entrada.add(176).cast::<*mut c_void>()) };
            unsafe { r.cast::<u8>().add(568).cast::<*mut c_void>().write(datos) };
            let stat_r: unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void) -> c_int =
                unsafe { core::mem::transmute(stat_r) };
            return unsafe { stat_r(r, path, st) };
        }
    }
    let cuantas = SIN_DEVICE_DICHAS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if cuantas < 20 {
        let mut line = [0u8; 320];
        let mut at = texto_a(&mut line, 0, b"[nvhost] bloque 84: stat sin dispositivo: ");
        let mut n = 0usize;
        while n < 240 {
            let byte = unsafe { *path.add(n) };
            if byte == 0 {
                break;
            }
            line[at + n] = byte as u8;
            n += 1;
        }
        at += n;
        at = texto_a(&mut line, at, b" (hilo 0x");
        at = hex_a(&mut line, at, hilo_actual() as usize);
        line[at] = b')';
        line[at + 1] = b'\n';
        unsafe { log_line(&line[..at + 2]) };
    } else if cuantas == 20 {
        unsafe {
            log_line(b"[nvhost] bloque 84: hay mas rutas sin dispositivo (no se anotan)\n")
        };
    }
    unsafe { *__errno() = ENOENT };
    -1
}

/// Lo que un hilo nuevo corre primero: el puntero de hilo, y después la entry de quien lo creó.
struct ThreadStart {
    entry: Option<unsafe extern "C" fn(*mut c_void)>,
    arg: *mut c_void,
    /// Bloque 93: (núcleo ideal, máscara) que el hilo vuelve a ponerse al arrancar.
    placement: Option<(i32, u32)>,
}

unsafe extern "C" {
    /// Bloque 93: la máscara de núcleos del proceso (`svcGetInfo(InfoType_CoreMask)`) y la del hilo.
    fn svcGetInfo(out: *mut u64, id0: u32, handle: u32, id1: u64) -> u32;
    fn svcSetThreadCoreMask(handle: u32, preferred_core: i32, affinity_mask: u32) -> u32;
}

/// Bloque 93: el siguiente núcleo de aplicación para un hilo nuevo (empieza en 1, como bevy-horizon).
static PROXIMO_NUCLEO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
/// Bloque 93: cuántos hilos ubicados se dijeron en log.txt.
static UBICADOS_DICHOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Bloque 138: la máscara de `NVSW_NUCLEOS` (dígitos 0-2); 0 = sin pedido. Se lee en cada hilo
/// nuevo (son pocos), así vale aunque `entorno.txt` se cargue después de los primeros.
/// Bloque 150: `NVSW_NUCLEO3=1` suma el cuarto núcleo (el 3, el del sistema) a los hilos nuevos cuando el
/// proceso lo tiene (un forwarder de sphaira con «CPU Cores: 4»). El principal sigue en el 0. Apagado por
/// defecto: el núcleo 3 se comparte con los servicios del sistema.
fn nucleo3_pedido() -> bool {
    std::env::var("NVSW_NUCLEO3").is_ok_and(|v| v.trim() == "1")
}

/// Bloque 150: la máscara de núcleos del proceso se dice una vez en el log.
static MASCARA_DICHA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn nucleos_pedidos() -> u32 {
    let mut m = 0u32;
    if let Ok(texto) = std::env::var("NVSW_NUCLEOS") {
        for c in texto.bytes() {
            if (b'0'..=b'3').contains(&c) {
                m |= 1 << (c - b'0');
            }
        }
    }
    m
}

/// `MAKERESULT(Module_Libnx, LibnxError_OutOfMemory)`, lo que libnx devuelve cuando no hay memoria.
const LIBNX_OUT_OF_MEMORY: u32 = 345 | (2 << 9);

/// Rust ubica la TLS de cada hilo (local-exec) en `TPIDR_EL0` + un offset fijo, y libnx no lo
/// escribe: lo deja en 0 y el primer `thread_local!` del hilo lee sobre la dirección 0 (el fallo
/// que se ve como "invalid memory access at 0xE90"). libnx guarda el puntero bueno en
/// `ThreadVars.tls_tp`, a `0x1F8` de la página de TLS del kernel por hilo (`TPIDRRO_EL0`), y lo
/// llena en `_EntryWrap` antes de correr nuestra entry. El kernel guarda `TPIDR_EL0` por hilo: se
/// fija una vez por hilo.
///
/// Nada de `thread_local!` acá: LLVM trata el puntero de hilo como constante y puede leerlo antes
/// del `msr`.
#[inline(never)]
fn set_thread_pointer() {
    unsafe {
        core::arch::asm!(
            "mrs {tp}, tpidrro_el0",
            "ldr {tp}, [{tp}, #0x1f8]",
            "msr tpidr_el0, {tp}",
            tp = out(reg) _,
            options(nostack, preserves_flags),
        );
    }
}

/// Bloque 64: la `ThreadVars` que libnx pone en la página de TLS del kernel de cada hilo
/// (`TPIDRRO_EL0`) y el `struct _reent` de newlib que **no** arma para los hilos nuevos.
///
/// `std::thread::spawn` llega a `pthread_create` (newlib) -> `__syscall_thread_create` (libnx)
/// -> `threadCreate`; libnx deja el `magic`, el `thread_ptr` y el `tls_tp` de la `ThreadVars`,
/// pero `reent` queda en 0: `newlibSetup` sólo lo llena para el hilo principal y `__thread_entry`
/// no lo toca. Con `reent` nulo, `__getreent()` contesta 0 y la primera llamada de libnx que
/// escribe `errno` desde un hilo del juego muere con `2168-0002 Data Abort` en 0x0 (corrida del
/// 63: `engine_bs` -> `real_threads::sync::wait` -> `host_paths::host_folders` -> `lstat`).
///
/// Acá cada hilo nuevo recibe el suyo antes de correr su entry, como `_REENT_INIT_PTR` de
/// `_REENT_SMALL`: a cero y `_stdin`/`_stdout`/`_stderr` a `__sf[0..2]`. Sale de un bloque
/// propio (no del `malloc` del juego, que también pasa por newlib) y no se libera.
const TV_OFF: usize = 0x1e0;
const TV_MAGIC: u32 = 0x2154_5624;
const TV_REENT: usize = 0x10;
/// `sizeof(struct _reent)` con el `_REENT_SMALL` de devkitA64 (medido con su `gcc`).
const REENT_SIZE: usize = 0x240;
/// `_stdin`, `_stdout` y `_stderr`, uno detrás del otro.
const REENT_STDIN: usize = 0x08;
/// `sizeof(__FILE)`, el elemento de `__sf`.
const SF_SIZE: usize = 0xb8;
/// Ranuras del pozo de `_reent`: una por **región de TLS distinta**, no por hilo creado. El kernel le
/// vuelve a dar la región de un hilo muerto al siguiente que se crea, así que la ranura se recicla con
/// ella ([`reent_slot`]) y una corrida larga (una pista de sonido o de música crea y entierra
/// su decodificador) no agota el pozo. Cada ranura es de 0x240 B.
const REENTS: usize = 512;
/// Lo que mide la región de TLS que el kernel le da a cada hilo. b241: son 0x200 bytes, ocho hilos por página de
/// 0x1000; hasta la b240 la ranura iba por página, así que hasta ocho hilos vivos compartían un `_reent` (`errno`,
/// `deviceData`) y cada hilo nuevo lo ponía a cero con los otros usándolo.
const TLS_REGION: usize = 0x200;

#[repr(align(16))]
struct ReentPool([u8; REENT_SIZE * REENTS]);

/// Los `struct _reent` de los hilos, de a uno ([`newlib_reent`]).
static mut REENT_POOL: ReentPool = ReentPool([0; REENT_SIZE * REENTS]);
/// La región de TLS de cada ranura entregada, para reconocerla si el hilo vuelve ([`reent_slot`]).
static mut REENT_REGIONS: [usize; REENTS] = [0; REENTS];
/// Cuántas ranuras se entregaron: las primeras [`REENT_USED`] de [`REENT_REGIONS`].
static REENT_USED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// El candado del reparto: los hilos del juego se crean de a varios a la vez.
static REENT_TAKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "C" {
    /// newlib: los tres `FILE` de los flujos estándar (`__FILE __sf[3]`).
    static __sf: u8;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
}

// newlib <fcntl.h>
const O_WRONLY: c_int = 0x0001;
const O_CREAT: c_int = 0x0200;
const O_APPEND: c_int = 0x0008;

unsafe extern "C" {
    /// libc: lo que corre en el `exit()` del proceso.
    fn atexit(cb: extern "C" fn()) -> c_int;
    /// libnx: el id del hilo del kernel, el número que lista el reporte de Atmosphère.
    fn svcGetThreadId(out: *mut u64, handle: u32) -> u32;
    /// Bloque 68: las tres salidas de la libc, con el nombre que les da el `--wrap` del target.
    fn __real_abort() -> !;
    fn __real_exit(code: c_int) -> !;
    fn __real__exit(code: c_int) -> !;
}

/// Una línea fija en `log.txt`, escrita con `open`/`write`/`close` de libc: ni `std` (el hilo
/// todavía no tiene armada su TLS de Rust) ni `format!` (no hay allocator que usar acá).
unsafe fn log_line(line: &[u8]) {
    let path = c"sdmc:/switch/nv-rs-switch/log.txt";
    let mode: c_int = 0o666;
    let fd = unsafe { open(path.as_ptr(), O_WRONLY | O_CREAT | O_APPEND, mode) };
    if fd >= 0 {
        unsafe {
            write(fd, line.as_ptr().cast(), line.len());
            close(fd);
        }
    }
}

/// Un número en hex, sin `format!` (esto corre antes de que el hilo tenga su TLS de Rust).
fn hex_a(line: &mut [u8], mut at: usize, value: usize) -> usize {
    let mut visto = false;
    for shift in (0..16).rev() {
        let d = ((value >> (shift * 4)) & 0xf) as u8;
        if d != 0 || visto || shift == 0 {
            visto = true;
            line[at] = if d < 10 { b'0' + d } else { b'a' + (d - 10) };
            at += 1;
        }
    }
    at
}

/// Un número en decimal, sin `format!`.
fn dec_a(line: &mut [u8], mut at: usize, mut value: usize) -> usize {
    let mut digitos = [0u8; 20];
    let mut n = 0;
    while n == 0 || value != 0 {
        digitos[n] = b'0' + (value % 10) as u8;
        value /= 10;
        n += 1;
    }
    for i in (0..n).rev() {
        line[at] = digitos[i];
        at += 1;
    }
    at
}

/// Un texto fijo a la línea.
fn texto_a(line: &mut [u8], mut at: usize, texto: &[u8]) -> usize {
    line[at..at + texto.len()].copy_from_slice(texto);
    at + texto.len()
}

/// Bloque 64: la ranura de [`REENT_POOL`] para el hilo de esta región de TLS, con `true` si la
/// ranura ya era suya y `false` si es nueva. `None` sólo si el pozo se llenó de regiones distintas.
///
/// libnx no le da una página de TLS nueva a cada hilo: la de un hilo que muere vuelve al pozo del
/// kernel y se la lleva el siguiente, así que el decodificador de la pista 12 cae en la misma
/// página que el de la 3. Sin esta tabla, cada decodificador gastaba una ranura de las [`REENTS`] y
/// una corrida larga se quedaba sin `_reent` en algún hilo.
unsafe fn reent_slot(region: usize) -> Option<(usize, bool)> {
    use std::sync::atomic::Ordering;
    while REENT_TAKE.swap(true, Ordering::Acquire) {
        core::hint::spin_loop();
    }
    let usadas = REENT_USED.load(Ordering::Relaxed);
    let mut out = None;
    for i in 0..usadas {
        // SAFETY: `i < usadas <= REENTS`.
        if unsafe { REENT_REGIONS[i] } == region {
            out = Some((i, true));
            break;
        }
    }
    if out.is_none() && usadas < REENTS {
        // SAFETY: `usadas < REENTS`.
        unsafe { REENT_REGIONS[usadas] = region };
        REENT_USED.store(usadas + 1, Ordering::Relaxed);
        out = Some((usadas, false));
    }
    REENT_TAKE.store(false, Ordering::Release);
    out
}

/// Bloque 64: le pone al hilo que llama el `_reent` que libnx no le arma (ver [`TV_OFF`]) y deja
/// en `log.txt` una línea por hilo con el id, su `ThreadVars`, el magic que se encontró y la ranura
/// que le tocó.
///
/// El magic ya **no** decide si se instala: la corrida del 64 enseñó que hay hilos (el del sonido)
/// que llegan acá sin el magic puesto y después mueren en `_write_r` con falta en 0x0+0x20, que es
/// `_reent` nulo. Se instala siempre que haya página de TLS, y si el magic no está se dice en la
/// línea: la `ThreadVars` vive en el final de la página de TLS del propio hilo, así que escribir en
/// su `reent` no puede tocar a nadie más.
unsafe fn newlib_reent() {
    let tp: usize;
    unsafe {
        core::arch::asm!("mrs {}, tpidrro_el0", out(reg) tp, options(nostack, preserves_flags));
    }
    // Sin página de TLS no hay dónde escribir: el hilo corre como antes.
    if tp == 0 {
        return;
    }
    let tv = tp + TV_OFF;
    let magic = unsafe { core::ptr::read_volatile(tv as *const u32) };
    let slot = (tv + TV_REENT) as *mut *mut u8;
    // La región de TLS es la identidad del hilo para el kernel: si se la da a otro hilo más
    // adelante, ese hilo encuentra en la tabla su misma ranura y la reusa.
    let region = tv & !(TLS_REGION - 1);
    let taken = unsafe { reent_slot(region) };
    let r = match taken {
        Some((n, _)) => {
            // SAFETY: `n < REENTS` lo garantiza `reent_slot`, y una región de TLS es de un solo
            // hilo vivo a la vez.
            let block = unsafe { core::ptr::addr_of_mut!(REENT_POOL.0) }.cast::<u8>();
            let r = unsafe { block.add(n * REENT_SIZE) };
            unsafe {
                // Se arma como `_REENT_INIT_PTR` también cuando se recicla: el hilo anterior de la
                // región pudo dejar `errno` puesto o un `__FILE` a medio abrir.
                core::ptr::write_bytes(r, 0, REENT_SIZE);
                let sf = core::ptr::addr_of!(__sf);
                for i in 0..3 {
                    let file = sf.wrapping_add(i * SF_SIZE) as *mut u8;
                    core::ptr::write(r.wrapping_add(REENT_STDIN + i * 8).cast::<*mut u8>(), file);
                }
                // Se pisa lo que haya: libnx no le pone `_reent` a los hilos que crea (queda 0) y la
                // página la llena el kernel, así que cualquier otro valor es basura o el
                // `impure_data` global, y ninguno de los dos sirve para un hilo del juego.
                core::ptr::write_volatile(slot, r);
            }
            r
        }
        None => core::ptr::null_mut(),
    };
    // Una línea por hilo, escrita después de instalar (así la libc de esta línea ya tiene su
    // `_reent`) y sin `std`: nada de `format!` ni allocator.
    let mut line = [0u8; 256];
    let mut at = texto_a(&mut line, 0, b"[nvhost] bloque 64: hilo 0x");
    at = hex_a(&mut line, at, hilo_actual() as usize);
    at = texto_a(&mut line, at, b" _reent 0x");
    at = hex_a(&mut line, at, r as usize);
    at = texto_a(&mut line, at, b" (ThreadVars 0x");
    at = hex_a(&mut line, at, tv);
    at = texto_a(&mut line, at, b", magic 0x");
    at = hex_a(&mut line, at, magic as usize);
    at = texto_a(
        &mut line,
        at,
        if magic == TV_MAGIC {
            b", magic ok".as_slice()
        } else {
            b", SIN magic".as_slice()
        },
    );
    at = texto_a(&mut line, at, b"), ranura ");
    at = match taken {
        Some((n, reciclada)) => {
            let at = dec_a(&mut line, at, n);
            let como = if reciclada { b" reciclada".as_slice() } else { b" nueva".as_slice() };
            texto_a(&mut line, at, como)
        }
        None => texto_a(&mut line, at, b"ninguna (pozo lleno)"),
    };
    line[at] = b'\n';
    unsafe { log_line(&line[..=at]) };
}

/// Bloque 64: el id del hilo del kernel que llama, el mismo número que lista el reporte de
/// Atmosphère.
pub fn hilo_actual() -> u64 {
    let mut id = 0u64;
    unsafe { svcGetThreadId(&mut id, 0xFFFF_8000) };
    id
}

/// Bloque 64: la marca del paso por el `exit()` de libc, con el hilo que lo pide: ni `std` ni
/// `format!` (corre en el atexit, con la libc desmontándose, y sin allocator que usar).
extern "C" fn paso_por_exit() {
    let mut line = [0u8; 96];
    let head: &[u8] = b"[nvhost] bloque 64: el proceso pasa por exit() de la libc, hilo 0x";
    line[..head.len()].copy_from_slice(head);
    let mut at = head.len();
    let tid = hilo_actual();
    let mut visto = false;
    for shift in (0..16).rev() {
        let d = ((tid >> (shift * 4)) & 0xf) as u8;
        if d != 0 || visto || shift == 0 {
            visto = true;
            line[at] = if d < 10 { b'0' + d } else { b'a' + (d - 10) };
            at += 1;
        }
    }
    line[at] = b'\n';
    unsafe { log_line(&line[..=at]) };
}

/// Bloque 64: deja dicho si el proceso sale por el `exit()` de la libc, que es lo que desmonta los
/// devoptab y hace reventar a los hilos que sigan llamando a libc. Sin esta marca, el proceso no
/// salió por `exit()`: lo cerró un `abort`/`__appExit` de libnx.
pub fn watch_exit_path() {
    unsafe { atexit(paso_por_exit) };
}

/// Bloque 68: la marca de una salida que no pasa por `end_process` ni por los atexit: el hilo, el
/// estado y la dirección de quien la pidió (`x30` al entrar en el `__wrap_*`, el regreso a su
/// llamador). Con el ELF del build que corrió, `addr2line` la convierte en archivo:línea. Ni `std`
/// ni `format!`: se está saliendo del proceso.
unsafe fn marca_salida(que: &[u8], codigo: Option<i32>, ra: usize) {
    let mut line = [0u8; 192];
    let mut at = texto_a(&mut line, 0, b"[nvhost] bloque 68: ");
    at = texto_a(&mut line, at, que);
    if let Some(code) = codigo {
        at = texto_a(&mut line, at, b"(");
        let (signo, valor) = if code < 0 {
            (b"-".as_slice(), (code as i64).unsigned_abs() as usize)
        } else {
            (b"".as_slice(), code as usize)
        };
        at = texto_a(&mut line, at, signo);
        at = dec_a(&mut line, at, valor);
        at = texto_a(&mut line, at, b")");
    }
    at = texto_a(&mut line, at, b" hilo 0x");
    at = hex_a(&mut line, at, hilo_actual() as usize);
    at = texto_a(&mut line, at, b" desde 0x");
    at = hex_a(&mut line, at, ra);
    at = texto_a(&mut line, at, b" (ancla 0x");
    at = hex_a(&mut line, at, ancla_salida());
    at = texto_a(&mut line, at, b")\n");
    unsafe { log_line(&line[..at]) }
}

/// La dirección de esta función: el ancla con la que se pasa una `desde 0x…` del runtime a una del
/// ELF (`nm` da la de acá, y la diferencia es la base con la que se cargó el NRO).
#[inline(never)]
fn ancla_salida() -> usize {
    let f: fn() -> usize = ancla_salida;
    f as usize
}

/// Bloque 69: `abort()` con la pila de quien lo pidió. La marca del 68 dio `abort()` desde el
/// `udf` que sigue al `bl __wrap_abort` dentro de `std::sys::pal::unix::abort_internal`: ese
/// regreso no dice quién llamó. El marco de arriba es el de `std::process::abort` (arma `x29`), y
/// su `[fp + 8]` es el regreso de quien pidió el abort. `__wrap_abort` pasa a ser un trampolín en
/// asm porque el `x29` hay que leerlo antes de que el prólogo de una función de Rust lo use.
core::arch::global_asm!(
    r#".pushsection .text.marca_abort,"ax",%progbits"#,
    r#".global __wrap_abort"#,
    r#".type __wrap_abort, %function"#,
    r#"__wrap_abort:"#,
    r#"mov x0, x29"#,
    r#"mov x1, x30"#,
    r#"b marca_abort"#,
    r#".size __wrap_abort, . - __wrap_abort"#,
    r#".popsection"#,
);

/// Bloque 69: los marcos de la pila desde `fp`, en `log.txt`. Se corta en el primero que no parezca
/// un marco (alineado a 16, más alto que `sp` y dentro de la pila): un `fp` roto no puede terminar
/// en un Data Abort que se lleve la respuesta. El 70 sube de seis a veinte: con seis la cadena
/// terminaba dentro de `std::panic::resume_unwind`, y lo que hay que nombrar es quien lo llamó.
unsafe fn marcos_salida(fp: usize) {
    let sp: usize;
    unsafe {
        core::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags));
    }
    let limite = sp.saturating_add(64 << 20);
    let mut marco = fp;
    let mut n = 0usize;
    while n < 20 && marco % 16 == 0 && marco > sp && marco < limite {
        let siguiente = unsafe { (marco as *const usize).read() };
        let regreso = unsafe { ((marco + 8) as *const usize).read() };
        let mut line = [0u8; 128];
        let mut at = texto_a(&mut line, 0, b"[nvhost] bloque 70: abort() marco ");
        at = dec_a(&mut line, at, n);
        at = texto_a(&mut line, at, b" regreso 0x");
        at = hex_a(&mut line, at, regreso);
        at = texto_a(&mut line, at, b" fp 0x");
        at = hex_a(&mut line, at, marco);
        at = texto_a(&mut line, at, b"\n");
        unsafe { log_line(&line[..at]) }
        if siguiente <= marco {
            break;
        }
        marco = siguiente;
        n += 1;
    }
}

/// Bloque 69: el destino del trampolín: la marca del 68 con el regreso, la pila, y el `abort()` de
/// verdad.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn marca_abort(fp: usize, ra: usize) -> ! {
    unsafe { marca_salida(b"abort()", None, ra) };
    unsafe { marcos_salida(fp) };
    unsafe { __real_abort() }
}

/// El trampolín llega por asm: sin esto el enlazador puede no ver que se usa.
#[used]
static MARCA_ABORT: unsafe extern "C" fn(usize, usize) -> ! = marca_abort;

/// `exit(code)` de la libc: el de Rust (`std::process::exit`) y el de C.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn __wrap_exit(code: c_int) -> ! {
    let ra: usize;
    unsafe {
        core::arch::asm!("mov {}, x30", out(reg) ra, options(nomem, nostack, preserves_flags));
    }
    unsafe { marca_salida(b"exit", Some(code), ra) };
    unsafe { __real_exit(code) }
}

/// `_exit(code)`: se salta los atexit, que es lo que llama `abort()` en newlib y el C que no quiere
/// correr destructores.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn __wrap__exit(code: c_int) -> ! {
    let ra: usize;
    unsafe {
        core::arch::asm!("mov {}, x30", out(reg) ra, options(nomem, nostack, preserves_flags));
    }
    unsafe { marca_salida(b"_exit", Some(code), ra) };
    unsafe { __real__exit(code) }
}

/// Bloque 67: lo que hay que parar antes de que el proceso se cierre: el hilo del sonido, que si no
/// sigue escribiendo con el sistema de archivos ya desmontado.
pub static STOP_SOUND: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();


/// Todo hilo de nuevo-rs es de libnx: `std::thread::spawn` -> `pthread_create` (newlib) ->
/// `__syscall_thread_create` (libnx) -> `threadCreate`, y el target enlaza con
/// `--wrap=threadCreate`. Por acá pasan todos, así que cada uno arranca en [`thread_start`], que le
/// fija `TPIDR_EL0` y el `_reent` antes de su entry.
unsafe extern "C" fn thread_start(start: *mut c_void) {
    set_thread_pointer();
    // Bloque 64: el `_reent` del hilo, antes de cualquier llamada a libnx/newlib.
    unsafe { newlib_reent() };
    let start = start.cast::<ThreadStart>();
    // malloc, no Box: no depende del `#[global_allocator]` del juego.
    let ThreadStart { entry, arg, placement } = unsafe { start.read() };
    unsafe { free(start.cast()) };
    // Bloque 93: pthread_create le ensanchó la máscara antes de arrancarlo; se vuelve a poner.
    if let Some((nucleo, mascara)) = placement {
        unsafe { svcSetThreadCoreMask(0xFFFF_8000, nucleo, mascara) };
    }
    if let Some(entry) = entry {
        unsafe { entry(arg) }
    }
    // b236: lo que el hilo guardó vuelve al sistema (en otra función: ver `set_thread_pointer`).
    if let Some(fin) = FIN_DE_HILO.get() {
        fin();
    }
}

/// b236: lo que hay que hacer cuando un hilo termina (`bloques::fin_de_hilo`). Vacía en el binario de dibujo.
pub static FIN_DE_HILO: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// El heap de la reserva de emergencia (`nvhost`'s `heap`), si el programa la tiene: se suelta
/// antes de pedir una pila más chica. Vacía en el binario de dibujo, que no la toma.
pub static RELEASE_RESERVE: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// `threadCreate` con reintentos. En libnx, `threadCreate` toma la pila del heap
/// (`__libnx_aligned_alloc`; los hilos del juego pedían 64 MiB cada uno, 1 MiB desde el bloque 63) y después la ubica en la
/// región de pilas probando hasta 512 direcciones al azar: con el heap del proceso justo (3.091 de
/// 3.189 MiB en la corrida 54), cualquiera de las dos puede no entrar y la corrida muere en
/// `thread_host.rs:1057` con `Os { code: 12 }` -> `__appExit` -> el `svcBreak` del mando. Acá se
/// reintenta la pila pedida (la dirección al azar cambia en cada llamada), se suelta la reserva de
/// 64 MiB del # 54, y se prueba con la mitad hasta 8 MiB: un hilo con menos pila es mejor que el
/// pánico que cierra el proceso entero.
unsafe fn create_with_stack(
    t: *mut c_void,
    start: *mut ThreadStart,
    stack_mem: *mut c_void,
    stack_sz: usize,
    prio: c_int,
    cpuid: c_int,
) -> u32 {
    let mut tries = [stack_sz; 4];
    let mut n = 2;
    // Con la pila puesta por el llamador (none en este port) no se cambia el tamaño: es su bloque.
    if stack_mem.is_null() {
        let mut size = stack_sz;
        while n < tries.len() && size > (8 << 20) {
            size /= 2;
            tries[n] = size;
            n += 1;
        }
    }
    let mut rc = LIBNX_OUT_OF_MEMORY;
    for i in 0..n {
        rc = unsafe {
            __real_threadCreate(
                t,
                Some(thread_start),
                start.cast(),
                stack_mem,
                tries[i],
                prio,
                cpuid,
            )
        };
        if rc != LIBNX_OUT_OF_MEMORY {
            return rc;
        }
        if i + 1 == n {
            break;
        }
        if let Some(free_reserve) = RELEASE_RESERVE.get() {
            free_reserve();
        }
        // nvrs-01: sin pánico si `stderr` ya no acepta escrituras.
        {
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "[nvhost] hilo: la pila de {} MiB no entro ({rc:#x}): reintento con {} MiB",
                tries[i] >> 20,
                tries[i + 1] >> 20
            );
        }
    }
    rc
}

/// Bloque 25 (idea de NoXblivion): en libnx, `mutexLock` con el mutex tomado entra directo a
/// `svcArbitrateLock` y el hilo duerme; despertarlo cuesta ~17 µs. Con `NVSW_MUTEX_GIRO_US=N` en
/// `entorno.txt` el `mutexLock` (el de libnx, el de los locks de newlib y los mutex de std, que
/// pasan todos por él) prueba `mutexTryLock` durante N µs antes de dormir. Con 0 (por omisión) es
/// el de siempre. Lo fija `nvhost` después de leer el entorno, en ticks del contador del sistema
/// (19,2 MHz); no se lee el entorno acá porque el entorno mismo toma un mutex.
pub static MUTEX_GIRO_TICKS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

unsafe extern "C" {
    fn __real_mutexLock(m: *mut u32);
    fn mutexTryLock(m: *mut u32) -> bool;
}

#[inline(always)]
fn ticks() -> u64 {
    let t: u64;
    unsafe { core::arch::asm!("mrs {}, cntpct_el0", out(reg) t, options(nomem, nostack)) };
    t
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_mutexLock(m: *mut u32) {
    let giro = MUTEX_GIRO_TICKS.load(core::sync::atomic::Ordering::Relaxed);
    if giro != 0 {
        let fin = ticks() + giro;
        loop {
            if unsafe { mutexTryLock(m) } {
                return;
            }
            if ticks() >= fin {
                break;
            }
            core::hint::spin_loop();
        }
    }
    unsafe { __real_mutexLock(m) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_threadCreate(
    t: *mut c_void,
    entry: Option<unsafe extern "C" fn(*mut c_void)>,
    arg: *mut c_void,
    stack_mem: *mut c_void,
    stack_sz: usize,
    prio: c_int,
    cpuid: c_int,
) -> u32 {
    detached::collect();
    let start = unsafe { malloc(core::mem::size_of::<ThreadStart>()) }.cast::<ThreadStart>();
    if start.is_null() {
        return LIBNX_OUT_OF_MEMORY;
    }
    // Bloque 93: un hilo con el núcleo por defecto (-2) va al siguiente núcleo de aplicación, con
    // los tres de máscara, en vez de quedar con todos los demás en el núcleo por defecto.
    let mut placement: Option<(i32, u32)> = None;
    let mut nucleo_de_creacion = cpuid;
    if cpuid == -2 {
        let mut del_proceso = 0u64;
        if unsafe { svcGetInfo(&mut del_proceso, 0, 0xFFFF_8001, 0) } == 0 {
            let tope = if nucleo3_pedido() { 0b1111 } else { 0b0111 };
            let mut mascara = (del_proceso & tope) as u32;
            if !MASCARA_DICHA.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let mut line = [0u8; 160];
                let mut at = texto_a(&mut line, 0, b"[nvhost] bloque 150: mascara de nucleos del proceso 0x");
                at = hex_a(&mut line, at, del_proceso as usize);
                at = texto_a(&mut line, at, if nucleo3_pedido() { b", NVSW_NUCLEO3=1: hilos nuevos en 0x".as_slice() } else { b", hilos nuevos en 0x".as_slice() });
                at = hex_a(&mut line, at, mascara as usize);
                line[at] = b'\n';
                unsafe { log_line(&line[..at + 1]) };
            }
            // Bloque 138: NVSW_NUCLEOS (p. ej. "12") deja fuera de los hilos nuevos los núcleos que
            // no nombra; el principal sigue en el 0 y así lo tiene para él solo.
            let pedida = nucleos_pedidos();
            if pedida & mascara != 0 {
                mascara &= pedida;
            }
            if mascara != 0 {
                let k = PROXIMO_NUCLEO.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    % mascara.count_ones();
                let mut nucleo = 0i32;
                let mut vistos = 0u32;
                for n in 0..4 {
                    if mascara & (1 << n) != 0 {
                        if vistos == k {
                            nucleo = n;
                            break;
                        }
                        vistos += 1;
                    }
                }
                placement = Some((nucleo, mascara));
                nucleo_de_creacion = nucleo;
            }
        }
    }
    unsafe { start.write(ThreadStart { entry, arg, placement }) };
    let rc = unsafe { create_with_stack(t, start, stack_mem, stack_sz, prio, nucleo_de_creacion) };
    if rc != 0 {
        unsafe { free(start.cast()) };
    } else {
        // Bloque 117: el handle de cada hilo creado, para el perfilador del host.
        let h = unsafe { t.cast::<u32>().read() };
        let i = HILOS_N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if i < HILOS.len() {
            HILOS[i].store(h, std::sync::atomic::Ordering::Relaxed);
        }
    }
    if let (0, Some((nucleo, mascara))) = (rc, placement) {
        // `Thread.handle` es el primer campo de `Thread` (switch/kernel/thread.h).
        let handle = unsafe { t.cast::<u32>().read() };
        let puesto = unsafe { svcSetThreadCoreMask(handle, nucleo, mascara) };
        if UBICADOS_DICHOS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
            let mut line = [0u8; 160];
            let mut at = texto_a(&mut line, 0, b"[nvhost] bloque 93: hilo nuevo en el nucleo ");
            at = hex_a(&mut line, at, nucleo as usize);
            at = texto_a(&mut line, at, b", mascara 0x");
            at = hex_a(&mut line, at, mascara as usize);
            at = texto_a(&mut line, at, b", prioridad 0x");
            at = hex_a(&mut line, at, prio as usize);
            at = texto_a(&mut line, at, b", resultado 0x");
            at = hex_a(&mut line, at, puesto as usize);
            line[at] = b'\n';
            unsafe { log_line(&line[..at + 1]) };
        }
    }
    rc
}

/// Bloque 117: los handles de los hilos que creó el proceso (en orden de creación).
pub static HILOS: [std::sync::atomic::AtomicU32; 256] = [const { std::sync::atomic::AtomicU32::new(0) }; 256];
pub static HILOS_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// crti.o/crtn.o no se enlazan (el target no usa switch.specs); libnx los llama igual.
#[unsafe(no_mangle)]
pub extern "C" fn _init() {}

/// libnx llama este hook débil al final de `__appInit`: servicios arriba, sdmc montado, y todavía
/// sin constructores, sin runtime de Rust y sin `main`.
///
/// Rust ubica la TLS de cada hilo (local-exec) en `TPIDR_EL0` + un offset fijo. libnx nunca escribe
/// `TPIDR_EL0`, así que queda en 0 y el primer `thread_local!` de std (`rt::init`, que corre antes de
/// `main`) lee en `0x5b8` y el proceso muere con un Data Abort. El puntero bueno está en
/// `ThreadVars.tls_tp`, a `0x1F8` de la página de TLS por hilo del kernel (`TPIDRRO_EL0`), y libnx
/// lo llena para el hilo principal en `newlibSetup`. El kernel guarda `TPIDR_EL0` por hilo, así que
/// cada hilo nuevo lo fija una vez (libnx lo hace en `_EntryWrap`).
///
/// Nada de `thread_local!` en lo que corra desde acá: LLVM trata el puntero de hilo como constante y
/// puede leerlo antes del `msr`.
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn userAppInit() {
    set_thread_pointer();
    // La pantalla se queda encendida mientras el proceso viva: el arranque del juego tarda
    // minutos y, sin esto, la consola se atenúa y se duerme antes del primer frame.
    unsafe {
        appletSetMediaPlaybackState(1);
    }
}

/// libnx llama este hook débil al empezar su `__appExit`, **antes** de desmontar nada: es el
/// último momento con la SD montada y, por eso, donde se para el hilo del sonido (bloque 67).
/// Detrás de este hook, la `__appExit` de libnx hace `fsdevUnmountAll()`, `fsExit()`, `timeExit()`,
/// `hidExit()`, `appletExit()` y `smExit()`, y `__libnx_exit` vuelve al loader con `__nx_exit()`.
///
/// Bloque 67: también es la marca de quién cierra el proceso. Reemplazar `__appExit` entera (es
/// weak en `libnx.a`) era la otra opción, y se descartó al leer la de libnx: se habría llevado
/// puesto ese teardown y el `__nx_exit` que devuelve el control, para terminar en un
/// `svcExitProcess` a secas.
#[unsafe(no_mangle)]
pub extern "C" fn userAppExit() {
    // La marca en `log.txt`, sin `std` ni `format!`: el proceso está saliendo.
    let mut line = [0u8; 160];
    let head: &[u8] = b"[nvhost] bloque 67: el proceso se cierra (__appExit de libnx), hilo 0x";
    line[..head.len()].copy_from_slice(head);
    let at = hex_a(&mut line, head.len(), hilo_actual() as usize);
    line[at] = b'\n';
    unsafe { log_line(&line[..=at]) }
    // El hilo del sonido, parado y esperado antes de que `__appExit` desmonte la SD: si no, sigue
    // escribiendo en `audio.txt` con el devoptab ido y muere en `_write_r` (0x0+0x20).
    if let Some(stop) = STOP_SOUND.get() {
        stop();
    }
    // La pantalla vuelve a poder atenuarse como en cualquier app.
    unsafe {
        appletSetMediaPlaybackState(0);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn _fini() {}

// los `whence` de newlib <unistd.h>
const SEEK_SET: c_int = 0;
const SEEK_CUR: c_int = 1;

// newlib de devkitA64 no tiene `pread` (ni lo declara ni lo define: `nm` sobre libc.a no da el
// símbolo) y std lo pide: el objeto de `<std::fs::File as std::os::unix::fs::FileExt>::read_at`
// viaja en la CGU de std que el link sí usa, así que hay que definirlo. Se arma sobre `lseek` +
// `read`, que es lo único que newlib ofrece por descriptor; el lock hace que dos `pread` sobre el
// mismo archivo no se pisen el offset temporal.
// b253: uno por descriptor (dos descriptores que caen en el mismo lugar esperan de más, nada peor). Con uno solo para
// todos, quedaba tomado mientras la SD respondía, y el hilo principal esperaba la textura que leía otro hilo para leer
// un registro de otro archivo. El servicio de archivos atiende tres sesiones a la vez (`__nx_fs_num_sessions`).
static POSITION: [std::sync::Mutex<()>; 64] = [const { std::sync::Mutex::new(()) }; 64];

/// Corre `op` con el descriptor en `offset` y devuelve la posición como estaba (POSIX: `pread` no
/// mueve el offset del archivo).
unsafe fn at_offset(fd: c_int, offset: i64, op: impl FnOnce(c_int) -> isize) -> isize {
    let _guard = POSITION[fd as usize % POSITION.len()]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let here = unsafe { lseek(fd, 0, SEEK_CUR) };
    if here < 0 || unsafe { lseek(fd, offset, SEEK_SET) } < 0 {
        return -1;
    }
    let n = op(fd);
    unsafe { lseek(fd, here, SEEK_SET) };
    n
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pread(
    fd: c_int,
    buf: *mut c_void,
    count: usize,
    offset: i64,
) -> isize {
    unsafe { at_offset(fd, offset, |fd| read(fd, buf, count)) }
}

// newlib <sys/unistd.h>
const _SC_PAGESIZE: c_int = 8;
const _SC_NPROCESSORS_CONF: c_int = 9;
const _SC_NPROCESSORS_ONLN: c_int = 10;

#[unsafe(no_mangle)]
pub extern "C" fn sysconf(name: c_int) -> c_long {
    match name {
        _SC_PAGESIZE => 0x1000,
        // Las aplicaciones corren en los núcleos 0-2; el 3 es del sistema.
        _SC_NPROCESSORS_CONF | _SC_NPROCESSORS_ONLN => 3,
        _ => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn getrandom(buf: *mut u8, buflen: usize, _flags: u32) -> isize {
    if buflen == 0 {
        return 0;
    }
    if buf.is_null() {
        unsafe { *__errno() = EFAULT };
        return -1;
    }
    unsafe { randomGet(buf.cast(), buflen) };
    buflen as isize
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn _getentropy_r(
    reent: *mut c_int,
    buf: *mut c_void,
    buflen: usize,
) -> c_int {
    if buflen == 0 {
        return 0;
    }
    if buf.is_null() {
        // `struct _reent` empieza con su `_errno`.
        if !reent.is_null() {
            unsafe { *reent = EFAULT };
        }
        return -1;
    }
    unsafe { randomGet(buf, buflen) };
    0
}