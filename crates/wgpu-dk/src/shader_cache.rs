//! UAM's output kept on the SD card, so a game compiles a shader on the console only the first time
//! it runs it, as NVK keeps its programs in `sdmc:/.mesa`.
//!
//! A program is a file named by a 128-bit FNV-1a hash of everything that decides UAM's output: the
//! GLSL, the stage, the `libuam.a` this crate links (build.rs hashes it) and [`FORMAT`]. Files are
//! written under a temporary name and renamed into place, and one is used only if its header, key
//! and checksum match. A missing or damaged file, or an SD card error, compiles the shader as if
//! there were no cache, and the error goes to the log.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use crate::desglose::{tomar, Desglose};
use crate::ffi;
use crate::paquete::Paquete;

/// Where the cache lives; delete it to clear it. Each UAM build and [`FORMAT`] gets a directory,
/// so a game built with another UAM neither reads nor evicts this one's programs.
const ROOT: &str = "sdmc:/switch/nv-rs-switch/shader_cache_b";
/// Bump when the file layout or what goes into a key changes.
const FORMAT: u32 = 1;
/// The `libuam.a` this crate links, hashed by build.rs.
const UAM: &str = match option_env!("WGPU_DEKO3D_UAM") {
    Some(u) => u,
    // En la PC no se enlaza libuam: no se compila nada.
    None => "pc",
};
/// nv-rs switch (plan 6b, E1): los pases de codegen del uam de renut-nx (`NVSW_UAM_FLAGS`, el mismo número que
/// lee `dkp_uam.cpp`: decimal o `0x` hexadecimal; sin la variable, 0 = pases apagados). Cambian el DKSH, así que
/// van en la clave y en el nombre del archivo.
pub(crate) fn uam_flags() -> u32 {
    static FLAGS: LazyLock<u32> = LazyLock::new(|| {
        let Ok(v) = std::env::var("NVSW_UAM_FLAGS") else { return 0 };
        let v = v.trim();
        match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
            Some(hex) => u32::from_str_radix(hex, 16).unwrap_or(0),
            None => v.parse().unwrap_or(0),
        }
    });
    *FLAGS
}

const MAGIC: [u8; 8] = *b"DKSHCACH";
/// Magic, format, stage, key, GLSL length, compile time, DKSH length, DKSH checksum.
const HEADER: usize = 64;
/// Not under `wgpu`, which Bevy's default log filter limits to warnings.
const LOG: &str = "deko3d::shader_cache";

/// nv-rs-switch: la carpeta la crea la PC (`scripts/consola.sh preparar`): el NRO no crea
/// carpetas. Cada UAM y [`FORMAT`] llevan su prefijo en el nombre del archivo en vez de una
/// subcarpeta, así un build con otro UAM no lee los programas de este.
static DIR: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let dir = PathBuf::from(ROOT);
    match fs::metadata(&dir) {
        Ok(m) if m.is_dir() => Some(dir),
        _ => {
            log::warn!(target: LOG, "can't use {}: missing; every shader is compiled", dir.display());
            crate::marca(&format!("[wgpu-dk] sin caché de shaders: falta {} (se compila todo)", dir.display()));
            None
        }
    }
});

/// b225: el paquete (`NVSW_SHADER_PAQUETE=0`: un archivo por programa, como antes). `None` también si no
/// se pudo abrir.
static PAQUETE: LazyLock<Option<Paquete>> = LazyLock::new(|| {
    let dir = DIR.as_ref()?;
    if std::env::var("NVSW_SHADER_PAQUETE").is_ok_and(|v| v.trim() == "0") {
        return None;
    }
    let inicio = Instant::now();
    match Paquete::abrir(dir, &format!("paquete-{UAM}.bin")) {
        Ok(p) => {
            let (n, bytes, sueltos) = p.resumen();
            crate::marca(&format!(
                "[wgpu-dk] bloque 225: paquete de shaders con {n} programas ({} KiB) y {sueltos} archivos sueltos, abierto en {:.0} ms",
                bytes >> 10,
                ms(inicio.elapsed())
            ));
            Some(p)
        }
        Err(e) => {
            crate::marca(&format!("[wgpu-dk] bloque 225: sin paquete de shaders ({e}); un archivo por programa"));
            None
        }
    }
});

#[derive(Default)]
struct Stats {
    compiled: u32,
    compiling: Duration,
    read: u32,
    saved: Duration,
}

/// What this launch compiled and read.
static STATS: Mutex<Stats> = Mutex::new(Stats { compiled: 0, compiling: Duration::ZERO, read: 0, saved: Duration::ZERO });

/// The DKSH for `glsl`: read from the cache, or made by `compile` and then stored.
/// `des`: el desglose del pipeline que lo pide (b199): lectura, escritura y candados.
pub fn get_or_compile(
    stage: i32,
    glsl: &str,
    des: Option<&Desglose>,
    compile: impl FnOnce() -> Result<Arc<[u8]>, String>,
) -> Result<Arc<[u8]>, String> {
    let name = match stage {
        ffi::UAM_VERTEX => "vertex",
        ffi::UAM_FRAGMENT => "fragment",
        _ => "compute",
    };
    let flags = uam_flags();
    let key = fnv128(&[
        &FORMAT.to_le_bytes()[..],
        UAM.as_bytes(),
        &flags.to_le_bytes(),
        &stage.to_le_bytes(),
        glsl.as_bytes(),
    ]);
    let path = DIR.as_ref().map(|dir| dir.join(format!("uam-{UAM}-f{flags}-v{FORMAT}-{key:032x}.dksh")));
    if let Some(path) = &path {
        let start = Instant::now();
        let loaded = load(path, key, stage, glsl.len());
        if let Some(des) = des {
            Desglose::sumar(&des.sd_lee, start.elapsed());
        }
        if let Some((dksh, compiled_in)) = loaded {
            let took = start.elapsed();
            if let Some(des) = des {
                Desglose::uno(&des.dksh_sd);
            }
            let mut stats = tomar(&STATS, des);
            stats.read += 1;
            stats.saved += compiled_in.saturating_sub(took);
            log::info!(target: LOG, "{name} {key:032x}: read {} bytes in {:.1} ms instead of compiling for {:.0} ms; \
                       {} read and {} compiled this launch, {:.2} s saved",
                       dksh.len(), ms(took), ms(compiled_in), stats.read, stats.compiled, stats.saved.as_secs_f64());
            return Ok(dksh);
        }
    }

    let start = Instant::now();
    let dksh = compile()?;
    let took = start.elapsed();
    let mut stats = tomar(&STATS, des);
    stats.compiled += 1;
    stats.compiling += took;
    let queued = path.is_some();
    if let Some(path) = path {
        let writing = Instant::now();
        guardar(path, armar(key, stage, glsl.len(), took, &dksh));
        if let Some(des) = des {
            Desglose::sumar(&des.sd_escribe, writing.elapsed());
        }
    }
    log::info!(target: LOG, "{name} {key:032x}: compiled {} bytes of GLSL in {:.0} ms{}; \
               {} read and {} compiled this launch, {:.2} s compiling",
               glsl.len(), ms(took), if queued { " and queued it for the SD" } else { "" },
               stats.read, stats.compiled, stats.compiling.as_secs_f64());
    Ok(dksh)
}

fn load(path: &Path, key: u128, stage: i32, glsl_len: usize) -> Option<(Arc<[u8]>, Duration)> {
    if let Some(paquete) = PAQUETE.as_ref() {
        if let Some(bytes) = paquete.leer((key, stage)) {
            match parse(&bytes, key, stage, glsl_len) {
                Ok(entry) => return Some(entry),
                Err(problem) => {
                    log::warn!(target: LOG, "{key:032x} in the pack {problem}; compiling it again");
                    paquete.olvidar((key, stage));
                }
            }
        }
        if !path.file_name().is_some_and(|n| paquete.puede_estar_suelto(&n.to_string_lossy())) {
            return None;
        }
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!(target: LOG, "reading {}: {e}; compiling instead", path.display());
            return None;
        }
    };
    match parse(&bytes, key, stage, glsl_len) {
        Ok(entry) => {
            if PAQUETE.is_some() {
                // De ahora en más sale del paquete.
                guardar(path.to_path_buf(), bytes);
            }
            Some(entry)
        }
        Err(problem) => {
            log::warn!(target: LOG, "{} {problem}; compiling it again", path.display());
            let _ = fs::remove_file(path);
            None
        }
    }
}

fn parse(bytes: &[u8], key: u128, stage: i32, glsl_len: usize) -> Result<(Arc<[u8]>, Duration), &'static str> {
    let (header, dksh) = bytes.split_at_checked(HEADER).ok_or("is shorter than its header")?;
    let u64_at = |at: usize| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());
    if header[..8] != MAGIC || header[8..12] != FORMAT.to_le_bytes() {
        return Err("is not a cache file of this format");
    }
    if header[12..16] != stage.to_le_bytes() || header[16..32] != key.to_le_bytes() || u64_at(32) != glsl_len as u64 {
        return Err("holds another program");
    }
    if u64_at(48) != dksh.len() as u64 {
        return Err("is truncated");
    }
    if u64_at(56) != fnv64(dksh) {
        return Err("fails its checksum");
    }
    Ok((Arc::from(dksh), Duration::from_nanos(u64_at(40))))
}

/// A cache file: its header and `dksh`.
fn armar(key: u128, stage: i32, glsl_len: usize, took: Duration, dksh: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER + dksh.len());
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&FORMAT.to_le_bytes());
    bytes.extend_from_slice(&stage.to_le_bytes());
    bytes.extend_from_slice(&key.to_le_bytes());
    bytes.extend_from_slice(&(glsl_len as u64).to_le_bytes());
    bytes.extend_from_slice(&(took.as_nanos() as u64).to_le_bytes());
    bytes.extend_from_slice(&(dksh.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&fnv64(dksh).to_le_bytes());
    bytes.extend_from_slice(dksh);
    bytes
}

/// Writes a temporary file and renames it into place, so a reader never sees half a program.
/// Only the writer thread ([`guardar`]) calls it, so no two threads share a temporary file.
fn store(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(paquete) = PAQUETE.as_ref() {
        return paquete.agregar(bytes);
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes)?;
    // libnx's rename (fsFsRenameFile) won't replace a file, such as one another thread stored.
    if fs::rename(&temp, path).is_err() {
        let _ = fs::remove_file(path);
        if let Err(e) = fs::rename(&temp, path) {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
    }
    Ok(())
}

/// b200: lo que espera para ir a la SD. En la FAT de la consola, con miles de archivos en la
/// carpeta, crear uno tardó 365 ms de mediana y hasta 1,1 s (b199, 21/12), y se hacía en el hilo
/// que creaba el pipeline, con el cuadro esperando. Ahora un hilo propio escribe en orden; el
/// pipeline sigue con el programa en memoria. Si el juego se cierra antes, se pierde sólo esa
/// entrada de la caché: el archivo temporal no se renombra y se vuelve a escribir la próxima vez.
struct Escritura {
    path: PathBuf,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Escritor {
    encolados: u32,
    escritos: u32,
    fallidos: u32,
    tiempo: Duration,
}
static ESCRITOR: Mutex<Escritor> = Mutex::new(Escritor { encolados: 0, escritos: 0, fallidos: 0, tiempo: Duration::ZERO });

static COLA: LazyLock<Option<Mutex<mpsc::Sender<Escritura>>>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel::<Escritura>();
    let hilo = std::thread::Builder::new().name("nv-shader-sd".into()).spawn(move || {
        // El paquete se asienta tras 2 s sin escrituras: hacerlo por programa frenaría a los que leen.
        let mut sin_asentar = false;
        loop {
            let e = match rx.recv_timeout(Duration::from_secs(if sin_asentar { 2 } else { 3600 })) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if std::mem::take(&mut sin_asentar) {
                        if let Some(Err(err)) = PAQUETE.as_ref().map(Paquete::asentar) {
                            log::warn!(target: LOG, "flushing the pack: {err}");
                        }
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            let t = Instant::now();
            let r = store(&e.path, &e.bytes);
            sin_asentar = PAQUETE.is_some();
            let mut s = ESCRITOR.lock().unwrap();
            s.tiempo += t.elapsed();
            match r {
                Ok(()) => s.escritos += 1,
                Err(err) => {
                    s.fallidos += 1;
                    let n = s.fallidos;
                    drop(s);
                    log::warn!(target: LOG, "storing {}: {err}", e.path.display());
                    if n <= 10 {
                        crate::marca(&format!("[wgpu-dk] caché de shaders: no se pudo guardar {}: {err}", e.path.display()));
                    }
                }
            }
        }
    });
    match hilo {
        Ok(_) => Some(Mutex::new(tx)),
        Err(err) => {
            crate::marca(&format!("[wgpu-dk] caché de shaders: sin hilo de escritura ({err}); se escribe en el momento"));
            None
        }
    }
});

/// Manda `bytes` a `path` por el hilo de escritura, o lo escribe ya si no hay hilo.
fn guardar(path: PathBuf, bytes: Vec<u8>) {
    ESCRITOR.lock().unwrap().encolados += 1;
    let e = Escritura { path, bytes };
    let e = match COLA.as_ref() {
        Some(tx) => match tx.lock().unwrap().send(e) {
            Ok(()) => return,
            Err(mpsc::SendError(e)) => e,
        },
        None => e,
    };
    let t = Instant::now();
    let r = store(&e.path, &e.bytes);
    let mut s = ESCRITOR.lock().unwrap();
    s.tiempo += t.elapsed();
    match r {
        Ok(()) => s.escritos += 1,
        Err(err) => {
            s.fallidos += 1;
            log::warn!(target: LOG, "storing {}: {err}", e.path.display());
        }
    }
}

/// Escrituras a la SD de esta corrida: encoladas, hechas, fallidas y segundos escribiendo.
pub(crate) fn escrituras() -> (u32, u32, u32, f64) {
    let s = ESCRITOR.lock().unwrap();
    (s.encolados, s.escritos, s.fallidos, s.tiempo.as_secs_f64())
}

fn fnv128(parts: &[&[u8]]) -> u128 {
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    parts.iter().flat_map(|part| part.iter()).fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, &byte| (hash ^ byte as u128).wrapping_mul(PRIME))
}

fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

/// Cuántos programas se leyeron de la SD y cuántos se compilaron en esta corrida, y los segundos
/// compilando (para el log de la B).
pub(crate) fn resumen() -> (u32, u32, f64) {
    let s = STATS.lock().unwrap();
    (s.read, s.compiled, s.compiling.as_secs_f64())
}

// ------------------------------------------------------------------------------------------------
// nv-rs switch (plan 6b, E2a): la caché previa a naga.
//
// Lo de arriba guarda el DKSH por su GLSL, pero para tener el GLSL naga tiene que parsear y validar
// el WGSL entero, procesar overrides y escribir GLSL: decenas de ms por programa en la consola,
// aunque después el DKSH salga de la SD. Lo que sale de una etapa (el DKSH y las texturas
// combinadas que reflejó naga) depende sólo del WGSL, la entrada, la etapa, el mapa de ranuras y el
// traductor (`shaders.rs` y la versión de naga), así que con eso de clave un acierto no toca naga.
// `NVSW_SHADER_PREVIA=0` la apaga (todo pasa por naga, como antes).

use std::collections::HashMap;

use crate::shaders::Combinada;

/// Bump cuando cambie qué entra en la clave o el formato del contenido.
const PRE_FORMAT: u32 = 1;

/// El traductor de WGSL a GLSL: la versión de la traducción ([`crate::shaders::TRADUCCION`]) y la
/// de naga (build.rs). b200: hasta b199 entraba el texto entero de `shaders.rs`, así que cualquier
/// cambio en ese archivo, aunque fuera de diagnóstico, invalidaba toda la caché previa (b199
/// reescribió cada `pre-` al primer uso, 21/12). La prueba `la_traduccion_no_cambio_sin_subir_la_version`
/// (tests.rs) avisa cuando el GLSL de referencia cambia y hay que subir `TRADUCCION`.
static TRADUCTOR: LazyLock<u128> = LazyLock::new(|| {
    fnv128(&[&crate::shaders::TRADUCCION.to_le_bytes(), option_env!("WGPU_DK_NAGA").unwrap_or("?").as_bytes()])
});

static PREVIA: LazyLock<bool> = LazyLock::new(|| std::env::var("NVSW_SHADER_PREVIA").map_or(true, |v| v.trim() != "0"));

/// Si la caché previa está prendida (por omisión sí).
pub(crate) fn previa_activa() -> bool {
    *PREVIA
}

/// La huella de un texto (el WGSL de un módulo, una vez al crearlo).
pub(crate) fn huella(texto: &str) -> u128 {
    fnv128(&[texto.as_bytes()])
}

type Etapa = (Arc<[u8]>, Vec<Combinada>);

/// Las etapas ya resueltas en esta corrida (muchos pipelines comparten programa).
static MEMORIA: Mutex<Option<HashMap<u128, Etapa>>> = Mutex::new(None);

#[derive(Default)]
struct Previa {
    memoria: u32,
    sd: u32,
    naga: u32,
}
static PREVIA_STATS: Mutex<Previa> = Mutex::new(Previa { memoria: 0, sd: 0, naga: 0 });

/// Aciertos en memoria, aciertos en la SD y etapas que pasaron por naga en esta corrida.
pub(crate) fn previa_resumen() -> (u32, u32, u32) {
    let s = PREVIA_STATS.lock().unwrap();
    (s.memoria, s.sd, s.naga)
}

fn rb(out: &mut Vec<u8>, b: &naga::ResourceBinding) {
    out.extend_from_slice(&b.group.to_le_bytes());
    out.extend_from_slice(&b.binding.to_le_bytes());
}

fn clave_previa(stage: i32, wgsl: u128, entrada: Option<&str>, mapa: &naga::back::glsl::BindingMap) -> u128 {
    let mut m = Vec::with_capacity(mapa.len() * 9);
    // BTreeMap: en orden, así la misma disposición da la misma clave.
    for (b, n) in mapa {
        rb(&mut m, b);
        m.push(*n);
    }
    let (hay, entrada) = match entrada {
        Some(e) => (1u8, e.as_bytes()),
        None => (0u8, &[][..]),
    };
    fnv128(&[
        &PRE_FORMAT.to_le_bytes()[..],
        &TRADUCTOR.to_le_bytes(),
        UAM.as_bytes(),
        &uam_flags().to_le_bytes(),
        &stage.to_le_bytes(),
        &wgsl.to_le_bytes(),
        &[hay],
        &(entrada.len() as u32).to_le_bytes(),
        entrada,
        &(mapa.len() as u32).to_le_bytes(),
        &m,
    ])
}

/// Combinadas y DKSH en un solo contenido: n, n × (ranura, textura, ¿muestreador?, muestreador), DKSH.
fn codificar(e: &Etapa) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + e.1.len() * 18 + e.0.len());
    out.extend_from_slice(&(e.1.len() as u32).to_le_bytes());
    for c in &e.1 {
        out.push(c.ranura);
        rb(&mut out, &c.textura);
        let m = c.muestreador.unwrap_or(naga::ResourceBinding { group: 0, binding: 0 });
        out.push(u8::from(c.muestreador.is_some()));
        rb(&mut out, &m);
    }
    out.extend_from_slice(&e.0);
    out
}

fn decodificar(b: &[u8]) -> Option<Etapa> {
    let u32_at = |at: usize| b.get(at..at + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap()));
    let n = u32_at(0)? as usize;
    if n > 64 {
        return None;
    }
    let mut at = 4;
    let mut combinadas = Vec::with_capacity(n);
    for _ in 0..n {
        let ranura = *b.get(at)?;
        let textura = naga::ResourceBinding { group: u32_at(at + 1)?, binding: u32_at(at + 5)? };
        let hay = *b.get(at + 9)?;
        let m = naga::ResourceBinding { group: u32_at(at + 10)?, binding: u32_at(at + 14)? };
        combinadas.push(Combinada { ranura, textura, muestreador: (hay != 0).then_some(m) });
        at += 18;
    }
    let dksh = b.get(at..)?;
    if dksh.is_empty() {
        return None;
    }
    Some((Arc::from(dksh), combinadas))
}

/// La etapa de UAM `stage` del WGSL de huella `wgsl`: de esta corrida, de la SD (sin naga) o hecha
/// por `hacer` (naga, y el DKSH de la caché de abajo o de UAM) y guardada.
pub(crate) fn previa(
    stage: i32,
    wgsl: u128,
    entrada: Option<&str>,
    mapa: &naga::back::glsl::BindingMap,
    des: Option<&Desglose>,
    hacer: impl FnOnce() -> Result<Etapa, String>,
) -> Result<Etapa, String> {
    let key = clave_previa(stage, wgsl, entrada, mapa);
    if let Some(e) = tomar(&MEMORIA, des).get_or_insert_with(HashMap::new).get(&key) {
        PREVIA_STATS.lock().unwrap().memoria += 1;
        if let Some(des) = des {
            Desglose::uno(&des.previa_mem);
        }
        return Ok(e.clone());
    }
    // En el encabezado: la etapa marcada como previa, y sin largo de fuente.
    let tag = 0x100 | stage;
    let flags = uam_flags();
    let path = DIR.as_ref().map(|dir| dir.join(format!("pre-{UAM}-f{flags}-v{PRE_FORMAT}-{key:032x}.dksh")));
    if let Some(path) = &path {
        let leyendo = Instant::now();
        let leido = load(path, key, tag, 0);
        if let Some(des) = des {
            Desglose::sumar(&des.sd_lee, leyendo.elapsed());
        }
        if let Some((contenido, _)) = leido {
            if let Some(e) = decodificar(&contenido) {
                PREVIA_STATS.lock().unwrap().sd += 1;
                if let Some(des) = des {
                    Desglose::uno(&des.previa_sd);
                }
                tomar(&MEMORIA, des).get_or_insert_with(HashMap::new).insert(key, e.clone());
                return Ok(e);
            }
            let _ = fs::remove_file(path);
        }
    }
    let start = Instant::now();
    let e = hacer()?;
    let took = start.elapsed();
    PREVIA_STATS.lock().unwrap().naga += 1;
    if let Some(des) = des {
        Desglose::uno(&des.previa_naga);
    }
    if let Some(path) = path {
        // b200: al hilo de escritura (ver [`Escritura`]).
        let escribiendo = Instant::now();
        guardar(path, armar(key, tag, 0, took, &codificar(&e)));
        if let Some(des) = des {
            Desglose::sumar(&des.sd_escribe, escribiendo.elapsed());
        }
    }
    tomar(&MEMORIA, des).get_or_insert_with(HashMap::new).insert(key, e.clone());
    Ok(e)
}

#[cfg(test)]
mod pruebas_previa {
    use super::*;

    #[test]
    fn ida_y_vuelta_y_clave() {
        let e: Etapa = (
            Arc::from(&[1u8, 2, 3, 4][..]),
            vec![
                Combinada { ranura: 3, textura: naga::ResourceBinding { group: 1, binding: 2 }, muestreador: None },
                Combinada {
                    ranura: 7,
                    textura: naga::ResourceBinding { group: 2, binding: 0 },
                    muestreador: Some(naga::ResourceBinding { group: 2, binding: 1 }),
                },
            ],
        );
        let d = decodificar(&codificar(&e)).expect("decodifica");
        assert_eq!(&*d.0, &*e.0);
        assert_eq!(d.1, e.1);
        assert!(decodificar(&codificar(&(Arc::from(&[][..]), Vec::new()))).is_none());

        let mut mapa = naga::back::glsl::BindingMap::default();
        mapa.insert(naga::ResourceBinding { group: 0, binding: 1 }, 4);
        let a = clave_previa(0, 9, Some("vs"), &mapa);
        assert_eq!(a, clave_previa(0, 9, Some("vs"), &mapa));
        assert_ne!(a, clave_previa(4, 9, Some("vs"), &mapa));
        assert_ne!(a, clave_previa(0, 10, Some("vs"), &mapa));
        assert_ne!(a, clave_previa(0, 9, None, &mapa));
        mapa.insert(naga::ResourceBinding { group: 0, binding: 2 }, 5);
        assert_ne!(a, clave_previa(0, 9, Some("vs"), &mapa));
    }
}
