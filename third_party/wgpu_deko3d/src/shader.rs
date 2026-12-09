//! Validated Naga IR → GLSL 450 with deko3d bindings → DKSH, compiled on the console by UAM.
use std::{
    collections::HashMap,
    ffi::CString,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use naga::back::glsl;
use wgpu_hal as hal;
use wgpu_types as wgt;

use super::ffi;

/// How many shaders UAM has compiled in this process. The first one is what separates "it started"
/// from "it is drawing", and every 50 leaves a mark for a run whose first frame takes minutes.
static COMPILED: AtomicU32 = AtomicU32::new(0);

/// Las marcas van al escritor del puerto ([`crate::log_sink`]): el archivo, su descriptor abierto y
/// su tope son del binario, que es el que sabe cuándo termina el proceso. Se aliasa con el nombre
/// que ya usan las llamadas de acá y las de `lib.rs`.
pub(super) use crate::log_sink::write as mark;
/// Counts one UAM compile and marks the first and every fiftieth, before the compile too: a run
/// whose screen stops says whether it stopped inside UAM (the mark is there and the "compilado"
/// one is missing) or later. This runs only when the shader is not already in the on-disk cache
/// (shader_cache), so the count is compilations, not lookups.
fn count_compile(glsl: usize) -> u32 {
    let n = COMPILED.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || n % 50 == 0 {
        mark(&format!("[deko3d] compilando shader #{n} ({glsl} B de GLSL)"));
    }
    n
}

/// Whether this compile's number is one that leaves marks ([`count_compile`]).
fn counted(n: u32) -> bool {
    n == 1 || n % 50 == 0
}

/// A step of the drawing side that can wait: a pipeline, a big image, a big buffer, a swapchain.
/// Its start goes to the log before it runs and its end with the milliseconds after, so a screen
/// that stops says which step it stopped in. `None` leaves the step out of the log: most images
/// and buffers are small and never wait.
/// La memoria libre del proceso en MiB, de los números del kernel (`svcGetInfo`), si contesta.
#[cfg(target_os = "horizon")]
fn memoria_libre_mib() -> Option<u64> {
    unsafe extern "C" {
        fn svcGetInfo(out: *mut u64, id: u32, handle: u32, id1: u64) -> u32;
    }
    /// libnx's `CUR_PROCESS_HANDLE`, `InfoType_TotalMemorySize` and `InfoType_UsedMemorySize`.
    const CUR_PROCESS: u32 = 0xFFFF_8001;
    const TOTAL: u32 = 6;
    const USED: u32 = 7;
    let (mut total, mut used) = (0u64, 0u64);
    // SAFETY: two queries of this process's own numbers into locals.
    let ok = unsafe { svcGetInfo(&mut total, TOTAL, CUR_PROCESS, 0) } == 0
        && unsafe { svcGetInfo(&mut used, USED, CUR_PROCESS, 0) } == 0;
    (ok && total > used).then(|| (total - used) >> 20)
}

#[cfg(not(target_os = "horizon"))]
fn memoria_libre_mib() -> Option<u64> {
    None
}

/// Bloque 64: `, memoria libre X MiB` para la marca de un paso del dibujo. La corrida del 64 se
/// cierra en el `pipeline gráfico #10` de la carga del exterior, y lo que hay que saber es si ese
/// pedido entra en lo que queda o si el proceso se queda sin aire justo ahí.
fn memoria_en_la_marca() -> String {
    memoria_libre_mib().map_or(String::new(), |mib| format!(", memoria libre {mib} MiB"))
}

pub(super) fn step<T>(what: Option<String>, run: impl FnOnce() -> T) -> T {
    let Some(name) = what else {
        return run();
    };
    // Bloque 142: dos líneas por pipeline o imagen eran ~1.700 escrituras en la SD por sesión
    // desde el hilo de render (abrir, escribir, cerrar: 6,6% de ese hilo en la sesión del 141).
    // Ahora sólo lo que tarda 20 ms o más; todas, con NVSW_DEKO_MARCAS=1 (para un crash).
    let todas = marcas_todas();
    if todas {
        mark(&format!("[deko3d] {name}: empieza{}", memoria_en_la_marca()));
    }
    let started = std::time::Instant::now();
    let out = run();
    let ms = started.elapsed().as_millis();
    if todas || ms >= 20 {
        mark(&format!("[deko3d] {name}: hecho en {ms} ms{}", memoria_en_la_marca()));
    }
    out
}

/// Bloque 142: si se escriben todas las marcas de pipelines, imágenes y shaders (`NVSW_DEKO_MARCAS=1`).
pub(super) fn marcas_todas() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("NVSW_DEKO_MARCAS").is_ok_and(|v| v.trim() == "1"))
}

/// A GLSL combined sampler: the deko3d texture binding it occupies and the WGSL resources it pairs.
#[derive(Debug, Clone, Copy)]
pub struct CombinedTexture {
    pub slot: u8,
    pub texture: naga::ResourceBinding,
    pub sampler: Option<naga::ResourceBinding>,
}

#[derive(Debug)]
pub struct Stage {
    pub dksh: Arc<[u8]>,
    pub textures: Vec<CombinedTexture>,
}

/// Compiled DKSH by stage and GLSL text. Pipelines that share a shader (most of Bevy's) compile it
/// once, and a later launch reads it from the SD card (shader_cache).
#[derive(Debug, Default)]
pub struct Cache(Mutex<HashMap<(i32, String), Arc<[u8]>>>);

/// The most GLSL handed to UAM in one call. `nv50_ir` (Mesa's shader compiler) gives every
/// function a `BitSet` of "basic blocks x values" while it builds the def sets before SSA, and on
/// one interior shader that ask reached the C `malloc` with nothing left to give: `memset` on a
/// null pointer inside `BitSet::allocate` (run 57, entering Goodsprings school). A shader past
/// this size is left uncompiled instead: its pipeline is not created and the game keeps running
/// (a `PipelineError` is what every caller already handles), which beats the console dying.
/// The game's shaders are tens of KiB; only a pathological one gets near this.
const MAX_GLSL: usize = 192 << 10;
/// Past this, the size goes to the log whatever its number: the shaders before the ones that get
/// near [`MAX_GLSL`] are what says how close the game came.
const BIG_GLSL: usize = 48 << 10;

impl Cache {
    pub fn compile(&self, stage: i32, glsl: &str) -> Result<Arc<[u8]>, String> {
        let key = (stage, glsl.to_owned());
        if let Some(dksh) = self.0.lock().unwrap().get(&key) {
            return Ok(dksh.clone());
        }
        if glsl.len() > BIG_GLSL {
            mark(&format!(
                "[deko3d] GLSL de {} KiB (lo normal son decenas)",
                glsl.len() >> 10
            ));
        }
        if glsl.len() > MAX_GLSL {
            let message = format!(
                "{} KiB de GLSL, mas de los {} KiB que se le dan a UAM: no se compila",
                glsl.len() >> 10,
                MAX_GLSL >> 10
            );
            mark(&format!("[deko3d] shader sin compilar: {message}"));
            return Err(message);
        }
        let dksh = super::shader_cache::get_or_compile(stage, glsl, || {
            let n = count_compile(glsl.len());
            let started = std::time::Instant::now();
            let source = CString::new(glsl).map_err(|_| "GLSL contains a NUL byte".to_string())?;
            let mut size = 0;
            let raw = unsafe { ffi::dkp_uam_compile(stage, source.as_ptr(), &mut size) };
            if raw.is_null() {
                return Err("UAM rejected the GLSL (its messages go to stderr)".into());
            }
            let dksh: Arc<[u8]> = Arc::from(unsafe { std::slice::from_raw_parts(raw, size) });
            unsafe { ffi::dkp_uam_free(raw.cast()) };
            if counted(n) {
                mark(&format!(
                    "[deko3d] shader #{n} compilado en {} ms",
                    started.elapsed().as_millis()
                ));
            }
            Ok(dksh)
        })?;
        self.0.lock().unwrap().insert(key, dksh.clone());
        Ok(dksh)
    }

    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

/// The fragment program for pipelines without one (depth-only passes).
pub const EMPTY_FRAGMENT: &str = "#version 450\nvoid main() {}\n";

/// The binding immediates are rewritten to: a uniform buffer the encoder fills per draw.
pub const IMMEDIATES: naga::ResourceBinding = naga::ResourceBinding { group: u32::MAX, binding: 0 };

/// Bloque 162: `DKP_SIN_LIMITES=1` (leído una vez).
fn sin_limites() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("DKP_SIN_LIMITES").is_ok_and(|v| v.trim() == "1"))
}

pub fn compile(
    cache: &Cache,
    stage: &hal::ProgrammableStage<'_, super::ShaderModule>,
    kind: naga::ShaderStage,
    binding_map: &glsl::BindingMap,
) -> Result<Stage, hal::PipelineError> {
    let mask = match kind {
        naga::ShaderStage::Vertex => wgt::ShaderStages::VERTEX,
        naga::ShaderStage::Fragment => wgt::ShaderStages::FRAGMENT,
        _ => wgt::ShaderStages::COMPUTE,
    };
    let error = |message: String| hal::PipelineError::Linkage(mask, message);
    let shader = &stage.module.0;
    let (mut module, mut info) = naga::back::pipeline_constants::process_overrides(
        &shader.module, &shader.info, Some((kind, stage.entry_point)), stage.constants,
    ).map_err(|e| hal::PipelineError::PipelineConstants(mask, e.to_string()))?;

    // deko3d has no push constants: immediates become a uniform buffer the encoder fills.
    if module.global_variables.iter().any(|(_, var)| var.space == naga::AddressSpace::Immediate) {
        let owned = module.to_mut();
        for (_, var) in owned.global_variables.iter_mut() {
            if var.space == naga::AddressSpace::Immediate {
                var.space = naga::AddressSpace::Uniform;
                var.binding = Some(IMMEDIATES);
            }
        }
        let validated = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(owned)
            .map_err(|e| error(format!("immediates as a uniform buffer: {}", e.emit_to_string(""))))?;
        info = std::borrow::Cow::Owned(validated);
    }

    let options = glsl::Options {
        version: glsl::Version::Desktop(450),
        // deko3d's device uses wgpu's conventions (upper-left origin, 0..1 depth), so no
        // coordinate adjustment. Draw parameters make instance_index include first_instance.
        writer_flags: glsl::WriterFlags::DRAW_PARAMETERS,
        binding_map: binding_map.clone(),
        zero_initialize_workgroup_memory: stage.zero_initialize_workgroup_memory,
    };
    let pipeline = glsl::PipelineOptions { shader_stage: kind, entry_point: stage.entry_point.to_owned(), multiview: None };
    // Bloque 162 (Switch): DKP_SIN_LIMITES=1 genera el GLSL sin controles de límites (cada índice
    // recortado con min() y cada lectura de búfer dentro de un if). Las constantes de D3D9 se leen
    // de un búfer con índice dinámico, así que en los píxeles cada constante pagaba un control.
    // Apagado por defecto hasta medirlo (diálogo con Victor y escena fija).
    let bounds = if sin_limites() {
        naga::proc::BoundsCheckPolicies {
            index: naga::proc::BoundsCheckPolicy::Unchecked,
            buffer: naga::proc::BoundsCheckPolicy::Unchecked,
            image_load: naga::proc::BoundsCheckPolicy::Unchecked,
            binding_array: naga::proc::BoundsCheckPolicy::Unchecked,
        }
    } else {
        naga::proc::BoundsCheckPolicies {
            index: naga::proc::BoundsCheckPolicy::Restrict,
            buffer: naga::proc::BoundsCheckPolicy::ReadZeroSkipWrite,
            image_load: naga::proc::BoundsCheckPolicy::ReadZeroSkipWrite,
            binding_array: naga::proc::BoundsCheckPolicy::Restrict,
        }
    };
    let mut source = String::new();
    glsl::Writer::new(&mut source, &module, &info, &options, &pipeline, bounds)
        .and_then(|mut writer| writer.write())
        .map_err(|e| error(format!("GLSL for {}: {e}", stage.entry_point)))
        .and_then(|reflection| finish(cache, kind, stage.entry_point, &module, binding_map, reflection, source, error))
}

#[allow(clippy::too_many_arguments)]
fn finish(
    cache: &Cache,
    kind: naga::ShaderStage,
    entry_point: &str,
    module: &naga::Module,
    binding_map: &glsl::BindingMap,
    reflection: glsl::ReflectionInfo,
    source: String,
    error: impl Fn(String) -> hal::PipelineError,
) -> Result<Stage, hal::PipelineError> {
    let mut textures: Vec<CombinedTexture> = Vec::new();
    for mapping in reflection.texture_mapping.values() {
        let var = &module.global_variables[mapping.texture];
        // Storage images bind by their own slots; only sampled textures pair with samplers.
        if matches!(module.types[var.ty].inner, naga::TypeInner::Image { class: naga::ImageClass::Storage { .. }, .. }) {
            continue;
        }
        let binding = |handle: naga::Handle<naga::GlobalVariable>| module.global_variables[handle].binding.clone().expect("bound resource");
        let texture = binding(mapping.texture);
        let sampler = mapping.sampler.map(binding);
        let slot = binding_map[&texture];
        // GLSL combines each texture with its sampler at the texture's binding. A texture
        // sampled through two samplers would need two bindings.
        if let Some(other) = textures.iter().find(|t| t.slot == slot) {
            if other.sampler != sampler {
                return Err(error(format!("{entry_point}: one texture used with two samplers")));
            }
            continue;
        }
        textures.push(CombinedTexture { slot, texture, sampler });
    }

    let (uam_stage, name) = match kind {
        naga::ShaderStage::Vertex => (ffi::UAM_VERTEX, "vertex"),
        naga::ShaderStage::Fragment => (ffi::UAM_FRAGMENT, "fragment"),
        _ => (ffi::UAM_COMPUTE, "compute"),
    };
    // Bloque 65: una línea por etapa **antes** de compilar y otra después. Los pipelines se arman
    // compilando primero y marcando después (`create_render_pipeline`), así que un shader que mata
    // al proceso no deja ni el "pipeline gráfico #N: empieza": con estas dos líneas, la última del
    // log es el shader que se estaba compilando, con su tamaño y la memoria que quedaba.
    let todas = marcas_todas();
    if todas {
        mark(&format!(
            "[deko3d] shader {name} {entry_point}: {} KiB de GLSL, compilando{}",
            source.len() >> 10,
            memoria_en_la_marca()
        ));
    }
    let started = std::time::Instant::now();
    let dksh = match cache.compile(uam_stage, &source) {
        Ok(dksh) => {
            let ms = started.elapsed().as_millis();
            if todas || ms >= 20 {
                mark(&format!(
                    "[deko3d] shader {name} {entry_point}: listo en {ms} ms, {} KiB de DKSH ({} KiB de GLSL)",
                    dksh.len() >> 10,
                    source.len() >> 10
                ));
            }
            dksh
        }
        Err(e) => {
            mark(&format!(
                "[deko3d] shader {name} {entry_point}: NO se compila: {e} ({}) KiB de GLSL)",
                source.len() >> 10
            ));
            log::error!("{entry_point} {name}: {e}\n{source}");
            return Err(error(format!("{entry_point}: {e}")));
        }
    };
    Ok(Stage { dksh, textures })
}
