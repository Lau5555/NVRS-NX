//! El contexto de deko3d (`bridge.c`), el fence de los envíos y lo que espera a la GPU para
//! liberarse.
//!
//! Sin wgpu-core nadie espera a la GPU antes de soltar un recurso: un objeto de wgpu que el juego
//! suelta puede estar en un envío que la GPU todavía no terminó. Por eso los `Drop` de las texturas,
//! vistas, buffers y listas de comandos no liberan: llaman a [`tirar`], que anota el recurso con el
//! último envío hecho, y [`recoger`] (al principio de cada envío) libera lo que la GPU ya pasó.
//!
//! En la PC (los tests) no hay deko3d: el contexto no se abre y todo esto no hace nada.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// Un puntero de `bridge.c` guardado como número (los objetos de wgpu tienen que ser `Send + Sync`;
/// `bridge.c` serializa lo que hace falta).
pub(crate) type Nat = usize;

pub(crate) fn ptr(n: Nat) -> *mut c_void {
    n as *mut c_void
}

#[derive(Debug)]
pub(crate) enum Basura {
    Textura(Nat),
    Vista(Nat),
    Buffer(Nat),
    Comandos(Nat),
    Muestreador(i32),
    Pipeline(Nat),
    PipelineDeComputo(Nat),
}

struct Nativo {
    ctx: Nat,
    fence: Nat,
    /// El valor del último envío (el fence llega a `n` cuando la GPU terminó el envío `n`).
    enviado: AtomicU64,
    basura: Mutex<Vec<(u64, Basura)>>,
    /// Lo que espera a que la GPU pase un envío: los `map_async` y `on_submitted_work_done`.
    avisos: Mutex<Vec<(u64, Aviso)>>,
}

/// Un callback que sale cuando la GPU termina un envío.
pub(crate) type Aviso = Box<dyn FnOnce() + Send + 'static>;

static NATIVO: OnceLock<Option<Nativo>> = OnceLock::new();

/// Abre deko3d la primera vez (al pedir el dispositivo). En la PC, nada.
pub(crate) fn abrir() {
    NATIVO.get_or_init(|| {
        #[cfg(target_os = "horizon")]
        {
            let ctx = unsafe { crate::ffi::dkp_open() } as Nat;
            if ctx == 0 {
                crate::marca("[wgpu-dk] dkp_open falló: sin GPU");
                return None;
            }
            let fence = unsafe { crate::ffi::dkp_fence_create(ptr(ctx)) } as Nat;
            crate::marca("[wgpu-dk] deko3d abierto (backend directo, sin wgpu-core)");
            Some(Nativo { ctx, fence, enviado: AtomicU64::new(0), basura: Mutex::new(Vec::new()), avisos: Mutex::new(Vec::new()) })
        }
        #[cfg(not(target_os = "horizon"))]
        None
    });
}

/// El contexto, o `None` en la PC.
pub(crate) fn ctx() -> Option<Nat> {
    NATIVO.get().and_then(|n| n.as_ref()).map(|n| n.ctx)
}

/// Anota `b` para liberarlo cuando la GPU termine el último envío hecho.
pub(crate) fn tirar(b: Basura) {
    let Some(Some(n)) = NATIVO.get() else {
        return;
    };
    let valor = n.enviado.load(Ordering::Acquire);
    n.basura.lock().unwrap().push((valor, b));
}

#[cfg(target_os = "horizon")]
fn liberar(ctx: Nat, b: Basura) {
    use crate::ffi;
    unsafe {
        match b {
            Basura::Textura(t) => ffi::dkp_texture_free(ptr(t)),
            Basura::Vista(v) => ffi::dkp_view_free(ptr(v)),
            Basura::Buffer(x) => ffi::dkp_buffer_free(ptr(x)),
            Basura::Comandos(c) => ffi::dkp_cmd_free(ptr(c)),
            Basura::Muestreador(s) => ffi::dkp_sampler_free(ptr(ctx), s),
            Basura::Pipeline(p) => ffi::dkp_pipeline_free(ptr(p)),
            Basura::PipelineDeComputo(p) => ffi::dkp_compute_pipeline_free(ptr(p)),
        }
    }
}

/// Lo que la GPU ya terminó: hasta qué envío.
#[cfg(target_os = "horizon")]
fn terminado(n: &Nativo) -> u64 {
    let mut hecho = 0u64;
    if unsafe { crate::ffi::dkp_fence_completed(ptr(n.fence), &mut hecho) } {
        hecho
    } else {
        0
    }
}

/// Saca de `v` lo que tiene valor `<= hecho`.
fn vencidos<T>(v: &Mutex<Vec<(u64, T)>>, hecho: u64) -> Vec<T> {
    let mut b = v.lock().unwrap();
    if b.is_empty() {
        return Vec::new();
    }
    let (listos, quedan): (Vec<_>, Vec<_>) = std::mem::take(&mut *b).into_iter().partition(|(x, _)| *x <= hecho);
    *b = quedan;
    listos.into_iter().map(|(_, x)| x).collect()
}

/// Libera lo anotado que la GPU ya pasó y llama a los avisos que ya vencieron (sin candados
/// tomados: un aviso puede volver a entrar a wgpu).
pub(crate) fn recoger() {
    #[cfg(target_os = "horizon")]
    {
        let Some(Some(n)) = NATIVO.get() else {
            return;
        };
        let hecho = terminado(n);
        // Bloque 166: de a un hilo (el de envío y `poll` recogen los dos), así lo tirado se libera
        // en el orden en que se tiró: una vista antes que su textura. Sólo la basura: los avisos
        // pueden volver a entrar a wgpu y quedan afuera.
        {
            static LIBERANDO: Mutex<()> = Mutex::new(());
            let _uno = LIBERANDO.lock().unwrap_or_else(|e| e.into_inner());
            for x in vencidos(&n.basura, hecho) {
                liberar(n.ctx, x);
            }
        }
        for aviso in vencidos(&n.avisos, hecho) {
            aviso();
        }
    }
}

/// Llama a `aviso` cuando la GPU termine todo lo enviado hasta ahora (en el momento si no hay
/// nada pendiente, o en la PC).
pub(crate) fn cuando_termine(aviso: Aviso) {
    let Some(Some(n)) = NATIVO.get() else {
        return aviso();
    };
    let valor = n.enviado.load(Ordering::Acquire);
    #[cfg(target_os = "horizon")]
    if valor <= terminado(n) {
        return aviso();
    }
    n.avisos.lock().unwrap().push((valor, aviso));
}

/// Si queda trabajo enviado que la GPU no terminó.
pub(crate) fn hay_pendiente() -> bool {
    #[cfg(target_os = "horizon")]
    if let Some(Some(n)) = NATIVO.get() {
        return n.enviado.load(Ordering::Acquire) > terminado(n);
    }
    false
}

/// Envía las listas `cmds` con el valor siguiente del fence; devuelve ese valor (0 en la PC). Las
/// listas y `extra` (lo que sólo usa este envío, como el intermedio de las subidas) quedan
/// anotados para liberarse cuando la GPU termine este envío.
pub(crate) fn enviar(cmds: &[Nat], extra: Vec<Basura>) -> u64 {
    let Some(Some(n)) = NATIVO.get() else {
        return 0;
    };
    let valor = n.enviado.load(Ordering::Acquire) + 1;
    #[cfg(target_os = "horizon")]
    {
        let raw: Vec<*const c_void> = cmds.iter().map(|&c| c as *const c_void).collect();
        if !unsafe { crate::ffi::dkp_submit(ptr(n.ctx), raw.as_ptr(), raw.len(), ptr(n.fence), valor) } {
            crate::marca("[wgpu-dk] dkp_submit falló");
        }
    }
    n.enviado.store(valor, Ordering::Release);
    let mut b = n.basura.lock().unwrap();
    for &c in cmds {
        b.push((valor, Basura::Comandos(c)));
    }
    b.extend(extra.into_iter().map(|x| (valor, x)));
    valor
}

/// Espera a que la GPU termine todo lo enviado (al rehacer la cadena, al cerrar o en un `poll` que
/// espera).
pub(crate) fn esperar_todo() {
    #[cfg(target_os = "horizon")]
    if let Some(Some(n)) = NATIVO.get() {
        unsafe { crate::ffi::dkp_wait_idle(ptr(n.ctx)) };
    }
    recoger();
}

/// Un buffer de deko3d: `(nativo, dirección de GPU, dirección de CPU)`. `None` en la PC o sin memoria.
/// `mapeable` va al pozo sin caché de GPU (lecturas de vuelta); los demás también tienen dirección
/// de CPU (`CpuUncached | GpuCached` en `bridge.c`).
pub(crate) fn buffer(tam: u64, mapeable: bool) -> Option<(Nat, u64, usize)> {
    let ctx = ctx()?;
    #[cfg(target_os = "horizon")]
    {
        use crate::ffi;
        let b = unsafe { ffi::dkp_buffer(ptr(ctx), tam, mapeable) } as Nat;
        if b == 0 {
            crate::marca(&format!("[wgpu-dk] sin memoria para un buffer de {tam} B"));
            return None;
        }
        let (gpu, cpu) = unsafe { (ffi::dkp_buffer_address(ptr(b)), ffi::dkp_buffer_data(ptr(b)) as usize) };
        Some((b, gpu, cpu))
    }
    #[cfg(not(target_os = "horizon"))]
    {
        let _ = (ctx, tam, mapeable);
        None
    }
}
