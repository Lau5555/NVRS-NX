//! Etapa 3.1: la primera imagen del port en la consola.
//!
//! El backend de [`crate::compat`] sigue contando los paquetes nativos, pero cada `Cmd::Present`
//! del juego termina ahora en una swapchain de deko3d sobre el `NWindow` de libnx: se adquiere una
//! imagen, se limpia a un color que avanza con los frames (así se ve que los frames corren) y se
//! presenta con vsync. El dibujo del juego llega en la etapa 3.2.
//!
//! El trabajo de GPU vive en `native/present.c` (C, contra `deko3d.h` y libnx); acá se lleva el
//! estado y se traducen los resultados a líneas del log del NRO.
//!
//! En la PC no hay deko3d: [`presentar`] no hace nada.

use crate::render::Clave;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

/// Escribe una línea en el log del NRO (el `log` de `nvhost`, que va a la SD).
type Log = fn(&str);

static LOG: OnceLock<Log> = OnceLock::new();

/// Instala el log. El primero vale; sin logger las líneas van a stderr.
pub fn set_log(f: Log) {
    let _ = LOG.set(f);
}

pub(crate) fn log(mensaje: &str) {
    match LOG.get() {
        Some(f) => f(mensaje),
        None => eprintln!("{mensaje}"),
    }
}

/// Bloque 27: la imagen que se presenta, como `ancho << 32 | alto`, la que dio la swapchain. Cero
/// hasta que hay device: sin pantalla no se escala nada.
static PANTALLA: AtomicU64 = AtomicU64::new(0);

/// Bloque 27: el tamaño de la imagen que se presenta, para llevar el viewport del juego a la
/// pantalla. `None` hasta que la swapchain existe (y siempre en la PC, donde no hay deko3d).
pub fn tamano_pantalla() -> Option<[u32; 2]> {
    let v = PANTALLA.load(Ordering::Relaxed);
    (v != 0).then(|| [(v >> 32) as u32, v as u32])
}

/// Bloque 27: la swapchain ya tiene tamaño; lo usa cada lote para escalar el viewport del juego.
#[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
pub(super) fn anotar_pantalla(ancho: u32, alto: u32) {
    PANTALLA.store(((ancho as u64) << 32) | alto as u64, Ordering::Relaxed);
}

#[cfg(target_os = "horizon")]
mod consola {
    use super::log;
    use crate::render::Clave;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    /// Bloque 3.2f: un dibujo del lote, en el formato que `native/present.c` copia tal cual. Tiene
    /// que coincidir campo por campo con el `NvpDibujo` del C (los dos son `repr(C)`), y los
    /// punteros sólo valen durante la llamada a `nvp_dibujos`.
    #[repr(C)]
    struct DibujoGpu {
        vertices: *const u8,
        vertices_bytes: u32,
        indices: *const u8,
        indices_bytes: u32,
        stride: u32,
        pos_offset: u32,
        pos_floats: u32,
        uv_offset: u32,
        uv_floats: u32,
        count: u32,
        primero: u32,
        base_vertex: i32,
        indice_u32: u32,
        textura: u32,
        /// Bloque 21: el `D3DPT_*`; los números de deko3d son los mismos (4 lista, 5 tira, 6 abanico).
        primitiva: u32,
        mvp: [f32; 16],
        vp_x: u32,
        vp_y: u32,
        vp_w: u32,
        vp_h: u32,
        vp_near: f32,
        vp_far: f32,
        sc_x: i32,
        sc_y: i32,
        sc_w: i32,
        sc_h: i32,
        scissor_test: u32,
        cull: u32,
        z_enable: u32,
        z_write: u32,
        z_func: u32,
        alpha_blend: u32,
        src_blend: u32,
        dst_blend: u32,
        blend_op: u32,
        separate_alpha: u32,
        src_blend_alpha: u32,
        dst_blend_alpha: u32,
        color_write: u32,
        alpha_test: u32,
    }

    unsafe extern "C" {
        /// El device y la cola de deko3d (`nvp_open` en `native/present.c`); NULL si no hay.
        fn nvp_open() -> *mut c_void;
        /// Las dos imágenes y la swapchain sobre el `NWindow`; deja el tamaño en los punteros.
        fn nvp_swapchain(
            p: *mut c_void,
            nwindow: *mut c_void,
            width: *mut u32,
            height: *mut u32,
        ) -> bool;
        /// Un frame (adquiere, limpia y presenta): el slot, o -1 si no hubo imagen.
        fn nvp_frame(p: *mut c_void, r: f32, g: f32, b: f32) -> i32;
        /// El pipeline fijo del selftest: shaders ya compilados y el triángulo en un memblock.
        fn nvp_triangulo(p: *mut c_void) -> bool;
        /// La primera textura del juego (3.2d): imagen block-linear del tamaño del stream, con su
        /// staging; la copia y la barrera van en el frame. `formato` es el código de
        /// [`crate::compat::format::Camino::codigo`] y `filas` viene en píxeles.
        fn nvp_textura(
            p: *mut c_void,
            ancho: u32,
            alto: u32,
            filas: u32,
            row_bytes: u32,
            formato: u32,
            datos: *const u8,
            largo: u32,
        ) -> bool;
        /// Bloque 3.2f: el lote de dibujos del frame, cada uno con su estado (viewport, scissor,
        /// blend, cull y z). Copia vértices e índices y deja el lote listo para el frame; devuelve
        /// cuántos dibujos aceptó.
        fn nvp_dibujos(p: *mut c_void, dibujos: *const DibujoGpu, n: u32) -> u32;
        fn nvp_close(p: *mut c_void);
    }

    /// El device y la swapchain, con lo que se cuenta para el log.
    pub(super) struct Gpu {
        ptr: *mut c_void,
        frames: u64,
    }

    // SAFETY: el puntero es el `Present` de present.c; lo toca un hilo a la vez, el que tiene el
    // Mutex de `ESTADO`.
    unsafe impl Send for Gpu {}

    /// Lo que hay del lado de la GPU en este momento.
    pub(super) enum Estado {
        /// Todavía no se abrió (o no había ventana cuando se intentó): se reintenta en el próximo
        /// `Cmd::Present`.
        SinArrancar,
        Andando(Gpu),
        /// Falló de una forma que no se arregla reintentando.
        Fallo,
    }

    pub(super) static ESTADO: Mutex<Estado> = Mutex::new(Estado::SinArrancar);

    /// Una textura del juego que llegó antes de que el device estuviera abierto: se guarda (una
    /// sola) y se manda en cuanto hay device, en el próximo `presentar`.
    struct Pendiente {
        ancho: u32,
        alto: u32,
        filas: u32,
        row_bytes: u32,
        /// El código de [`crate::compat::format::Camino::codigo`].
        formato: u32,
        datos: Vec<u8>,
    }

    static PENDIENTE: Mutex<Option<Pendiente>> = Mutex::new(None);

    /// Bloque 3.2f: un dibujo del lote, con sus bytes y el estado que el juego le dio. Se guarda
    /// hasta el `presentar` de su frame, que es quien lo manda a deko3d.
    pub(super) struct PendienteDibujo {
        pub(super) vertices: Vec<u8>,
        pub(super) stride: u32,
        pub(super) pos_offset: u32,
        pub(super) pos_floats: u32,
        pub(super) uv_offset: u32,
        pub(super) uv_floats: u32,
        pub(super) count: u32,
        pub(super) indices: Option<Vec<u8>>,
        pub(super) indice_u32: bool,
        pub(super) primitiva: u32,
        pub(super) primero: u32,
        pub(super) base_vertex: i32,
        pub(super) mvp: [f32; 16],
        pub(super) textura: bool,
        pub(super) viewport: [u32; 6],
        pub(super) scissor: [i32; 4],
        pub(super) scissor_test: bool,
        pub(super) clave: Clave,
    }

    static PENDIENTE_DIBUJOS: Mutex<Vec<PendienteDibujo>> = Mutex::new(Vec::new());
    static AVISO_LOTE: AtomicBool = AtomicBool::new(false);

    /// Manda el lote de dibujos que espera el device. Devuelve cuántos aceptó deko3d.
    fn enviar_dibujos(gpu: &Gpu) -> u32 {
        let lote =
            std::mem::take(&mut *PENDIENTE_DIBUJOS.lock().unwrap_or_else(|e| e.into_inner()));
        let mut gpu_dibujos: Vec<DibujoGpu> = Vec::with_capacity(lote.len());
        for d in &lote {
            let indices = d.indices.as_deref().unwrap_or(&[]);
            gpu_dibujos.push(DibujoGpu {
                vertices: d.vertices.as_ptr(),
                vertices_bytes: d.vertices.len() as u32,
                indices: indices.as_ptr(),
                indices_bytes: indices.len() as u32,
                stride: d.stride,
                pos_offset: d.pos_offset,
                pos_floats: d.pos_floats,
                uv_offset: d.uv_offset,
                uv_floats: d.uv_floats,
                count: d.count,
                primero: d.primero,
                base_vertex: d.base_vertex,
                indice_u32: u32::from(d.indice_u32),
                textura: u32::from(d.textura),
                primitiva: d.primitiva,
                mvp: d.mvp,
                vp_x: d.viewport[0],
                vp_y: d.viewport[1],
                vp_w: d.viewport[2],
                vp_h: d.viewport[3],
                vp_near: f32::from_bits(d.viewport[4]),
                vp_far: f32::from_bits(d.viewport[5]),
                sc_x: d.scissor[0],
                sc_y: d.scissor[1],
                sc_w: d.scissor[2],
                sc_h: d.scissor[3],
                scissor_test: u32::from(d.scissor_test),
                cull: d.clave.cull,
                z_enable: u32::from(d.clave.z_enable),
                z_write: u32::from(d.clave.z_write),
                z_func: d.clave.z_func,
                alpha_blend: u32::from(d.clave.alpha_blend),
                src_blend: d.clave.src_blend,
                dst_blend: d.clave.dst_blend,
                blend_op: d.clave.blend_op,
                separate_alpha: u32::from(d.clave.separate_alpha),
                src_blend_alpha: d.clave.src_blend_alpha,
                dst_blend_alpha: d.clave.dst_blend_alpha,
                color_write: d.clave.color_write,
                alpha_test: u32::from(d.clave.alpha_test),
            });
        }
        let aceptados = if gpu_dibujos.is_empty() {
            unsafe { nvp_dibujos(gpu.ptr, std::ptr::null(), 0) }
        } else {
            unsafe { nvp_dibujos(gpu.ptr, gpu_dibujos.as_ptr(), gpu_dibujos.len() as u32) }
        };
        // El lote se manda en cada frame: el log lo cuenta una sola vez.
        if !AVISO_LOTE.swap(true, Ordering::Relaxed) && !lote.is_empty() {
            if aceptados == 0 {
                log(&format!(
                    "[deko3d] 3.2f: deko3d no aceptó ninguno de los {} dibujos del frame",
                    lote.len()
                ));
            } else {
                log(&format!(
                    "[deko3d] 3.2f: dibujos del frame entregados a deko3d: {aceptados} de {}",
                    lote.len()
                ));
            }
        }
        aceptados
    }

    /// Manda la textura que estaba esperando device, si hay una.
    fn enviar_pendiente(gpu: &Gpu) {
        let Some(p) = PENDIENTE.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let aceptada = unsafe {
            nvp_textura(
                gpu.ptr,
                p.ancho,
                p.alto,
                p.filas,
                p.row_bytes,
                p.formato,
                p.datos.as_ptr(),
                p.datos.len() as u32,
            )
        };
        if aceptada {
            log(&format!(
                "[deko3d] 3.2d: textura del juego entregada a deko3d, {}x{} (filas {} de {})",
                p.ancho, p.alto, p.filas, p.alto
            ));
        } else {
            log("[deko3d] 3.2d: deko3d no aceptó la textura del juego");
        }
    }

    /// Bloque 3.2d: la textura que subió el stream, camino al device. Si todavía no hay device,
    /// queda en [`PENDIENTE`] y sale en el primer frame que se presente.
    pub(super) fn textura(
        ancho: u32,
        alto: u32,
        filas: u32,
        row_bytes: u32,
        formato: u32,
        datos: &[u8],
    ) -> bool {
        let mut estado = ESTADO.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut pendiente = PENDIENTE.lock().unwrap_or_else(|e| e.into_inner());
            *pendiente = Some(Pendiente {
                ancho,
                alto,
                filas,
                row_bytes,
                formato,
                datos: datos.to_vec(),
            });
        }
        if let Estado::Andando(gpu) = &mut *estado {
            enviar_pendiente(gpu);
        }
        true
    }

    /// Bloque 3.2f: deja el lote del frame para el device. El envío lo hace `presentar`, que es
    /// quien sabe si la GPU está abierta y en qué frame va.
    pub(super) fn dibujos(lote: Vec<PendienteDibujo>) -> bool {
        *PENDIENTE_DIBUJOS.lock().unwrap_or_else(|e| e.into_inner()) = lote;
        true
    }

    /// Abre el device y la swapchain sobre la ventana registrada más reciente.
    fn iniciar() -> Result<Gpu, NoHayVentana> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let ventana = match crate::compat::window::panel() {
            Some(ventana) => ventana,
            // El juego hace su ventana antes del device, pero un Present temprano no puede
            // quedarse con el dibujo apagado para siempre: se reintenta.
            None => return Err(NoHayVentana),
        };
        let Ok(handle) = ventana.window_handle() else {
            log("[deko3d] la ventana registrada no da su asa; no hay imagen");
            return Err(NoHayVentana);
        };
        let RawWindowHandle::Horizon(horizon) = handle.as_raw() else {
            log("[deko3d] el asa de la ventana no es de Horizon; no hay imagen");
            return Err(NoHayVentana);
        };
        let nwindow = horizon.n_window.as_ptr();
        let ptr = unsafe { nvp_open() };
        if ptr.is_null() {
            log("[deko3d] nvp_open no dio device; no hay imagen");
            return Err(NoHayVentana);
        }
        let (mut ancho, mut alto) = (0u32, 0u32);
        if !unsafe { nvp_swapchain(ptr, nwindow, &mut ancho, &mut alto) } {
            log("[deko3d] la swapchain no se pudo armar; no hay imagen");
            unsafe { nvp_close(ptr) };
            return Err(NoHayVentana);
        }
        log(&format!(
            "[deko3d] etapa 3.1: device y swapchain listos, {ancho}x{alto}, 2 imágenes, vsync 1"
        ));
        // Bloque 27: de acá sale el tamaño con el que se escala el viewport del juego.
        super::anotar_pantalla(ancho, alto);
        if unsafe { nvp_triangulo(ptr) } {
            log("[deko3d] etapa 3.2b: shaders del build y triángulo listos (sin z)");
            log("[deko3d] etapa 3.2c: textura 64x64 con descriptor y sampler, y uniform buffer (mvp + tinte)");
            log("[deko3d] etapa 3.2c2: imagen block-linear subida con copy + barrera (izquierda), damero lineal (derecha)");
            log("[deko3d] etapa 3.2d: la primera textura del stream (32 bits o DXT) se crea block-linear y se sube con copy + barrera (mitad izquierda)");
        } else {
            log("[deko3d] la memoria de los shaders, el triángulo, la textura o los descriptores no la dio deko3d");
        }
        Ok(Gpu { ptr, frames: 0 })
    }

    /// Marca que no había ventana todavía (no es un fallo del device).
    struct NoHayVentana;

    /// Un color que avanza con los frames: si la pantalla cambia, los frames llegan.
    fn color(frames: u64) -> (f32, f32, f32) {
        let fase = (frames % 600) as f32 / 600.0;
        (0.1 + 0.8 * (1.0 - fase), 0.1 + 0.8 * fase, 0.4)
    }

    /// Cómo se pinta el fondo del frame, para anotarlo cuando cambia (0: todavía no se sabe).
    static FONDO: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

    /// Presenta un frame (lo llama el backend en cada `Cmd::Present`). `color_juego` es el color del
    /// `Clear` del juego: si está, el fondo es ese; si no, el gradiente del selftest de la 3.1.
    pub(super) fn presentar(color_juego: Option<[f32; 3]>) {
        let mut estado = ESTADO.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*estado, Estado::Fallo) {
            return;
        }
        if matches!(*estado, Estado::SinArrancar) {
            match iniciar() {
                Ok(gpu) => *estado = Estado::Andando(gpu),
                Err(NoHayVentana) => {
                    // Si lo que faltaba era la ventana, se reintenta; si fue deko3d, no.
                    if crate::compat::window::panel().is_none() {
                        return;
                    }
                    *estado = Estado::Fallo;
                    return;
                }
            }
        }
        let Estado::Andando(gpu) = &mut *estado else {
            return;
        };
        // Lo que llegó antes que el device (la textura) sale acá, antes del frame, así el primer
        // frame ya la tiene. El lote de dibujos (3.2f) se manda en cada frame.
        enviar_pendiente(gpu);
        enviar_dibujos(gpu);
        let frames = gpu.frames;
        gpu.frames += 1;
        let fondo: [f32; 3] = match color_juego {
            Some(c) => c,
            None => color(frames).into(),
        };
        let (r, g, b) = (fondo[0], fondo[1], fondo[2]);
        // Bloque 19: una línea por cada cambio de fondo, con el número de frame, para saber si el
        // clear del juego llega al plan (en la 0.18 sólo se vio el gradiente).
        let tipo = if color_juego.is_some() { 1 } else { 2 };
        if FONDO.swap(tipo, Ordering::Relaxed) != tipo {
            log(&format!(
                "[deko3d] 3.2g: fondo del frame {}: {} ({:.3}, {:.3}, {:.3})",
                frames,
                if color_juego.is_some() {
                    "el clear del juego"
                } else {
                    "el gradiente del selftest"
                },
                r,
                g,
                b,
            ));
        }
        if unsafe { nvp_frame(gpu.ptr, r, g, b) } < 0 {
            log("[deko3d] nvp_frame devolvió -1 (swapchain perdida): no se presenta más");
            *estado = Estado::Fallo;
            return;
        }
        if gpu.frames % 600 == 0 {
            log(&format!(
                "[deko3d] {} frames presentados en la consola",
                gpu.frames
            ));
        }
    }
}

/// Presenta un frame si hay device; en la PC no hace nada.
#[cfg(target_os = "horizon")]
pub fn presentar(color_juego: Option<[f32; 3]>) {
    consola::presentar(color_juego)
}

/// Bloque 3.2f: un dibujo del lote listo para deko3d, con sus bytes y el estado que le dio el juego.
pub struct DibujoDelJuego<'a> {
    pub vertices: &'a [u8],
    pub stride: u32,
    pub pos_offset: u32,
    pub pos_floats: u32,
    pub uv_offset: u32,
    pub uv_floats: u32,
    pub count: u32,
    /// Bytes de índices y si son de 32 bits; `None` en un dibujo sin índices.
    pub indices: Option<(&'a [u8], bool)>,
    /// El primer índice, o el primer vértice en los no indexados.
    pub primero: u32,
    pub base_vertex: i32,
    /// Bloque 21: el `D3DPT_*` del dibujo, que deko3d dibuja como la misma primitiva.
    pub primitiva: u32,
    pub mvp: [f32; 16],
    pub textura: bool,
    /// `[x, y, ancho, alto, minz, maxz]`; los planos como bits de `f32`.
    pub viewport: [u32; 6],
    pub scissor: [i32; 4],
    pub scissor_test: bool,
    pub clave: Clave,
}

/// Bloque 3.2f: el lote del frame sale hacia deko3d con el pipeline fijo y el estado de cada
/// dibujo. Devuelve true si quedó guardado: el envío a la GPU lo hace el `presentar` de ese frame.
/// En la PC no hay deko3d y devuelve false.
#[cfg(target_os = "horizon")]
pub fn dibujos_del_juego(dibujos: &[DibujoDelJuego<'_>]) -> bool {
    let lote: Vec<consola::PendienteDibujo> = dibujos
        .iter()
        .map(|d| consola::PendienteDibujo {
            vertices: d.vertices.to_vec(),
            stride: d.stride,
            pos_offset: d.pos_offset,
            pos_floats: d.pos_floats,
            uv_offset: d.uv_offset,
            uv_floats: d.uv_floats,
            count: d.count,
            indices: d.indices.map(|(b, _)| b.to_vec()),
            indice_u32: d.indices.is_some_and(|(_, u32s)| u32s),
            primitiva: d.primitiva,
            primero: d.primero,
            base_vertex: d.base_vertex,
            mvp: d.mvp,
            textura: d.textura,
            viewport: d.viewport,
            scissor: d.scissor,
            scissor_test: d.scissor_test,
            clave: d.clave,
        })
        .collect();
    consola::dibujos(lote)
}

/// Bloque 3.2f: sin deko3d no hay lote que mandar.
#[cfg(not(target_os = "horizon"))]
pub fn dibujos_del_juego(_dibujos: &[DibujoDelJuego<'_>]) -> bool {
    false
}

/// Bloque 3.2d: una textura del juego, ya con sus píxeles, para que deko3d la cree block-linear y
/// la suba con copy + barrera. Devuelve true si quedó aceptada: si el device todavía no está
/// abierto, espera al primer frame. En la PC no hay deko3d y devuelve false.
#[cfg(target_os = "horizon")]
pub fn textura_del_juego(
    ancho: u32,
    alto: u32,
    filas: u32,
    row_bytes: u32,
    formato: u32,
    datos: &[u8],
) -> bool {
    consola::textura(ancho, alto, filas, row_bytes, formato, datos)
}

/// Bloque 3.2d: sin deko3d no hay textura que subir.
#[cfg(not(target_os = "horizon"))]
pub fn textura_del_juego(
    _ancho: u32,
    _alto: u32,
    _filas: u32,
    _row_bytes: u32,
    _formato: u32,
    _datos: &[u8],
) -> bool {
    false
}

/// Presenta un frame si hay device; en la PC no hace nada.
#[cfg(not(target_os = "horizon"))]
pub fn presentar(_color_juego: Option<[f32; 3]>) {}
