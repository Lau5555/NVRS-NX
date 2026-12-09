//! La ventana del juego, como el lado del dibujo la necesita.
//!
//! Es la misma interfaz que `d3d9-wgpu` tomaba de winit (`GameWindow`): las asas para la superficie,
//! el tamaño del área de cliente, si está minimizada y la frecuencia del monitor. En la consola la
//! publica `engine-platform/src/d3d9real/horizon_window.rs` sobre el NWindow de libnx.

use std::sync::{Arc, Mutex, OnceLock};

/// Una ventana del juego.
pub trait GameWindow:
    raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + Send + Sync
{
    /// El tamaño del área de cliente en píxeles reales; `None` donde no se puede leer.
    fn client_size(&self) -> Option<(u32, u32)>;

    /// Si no se ve ningún cuadro en ella (minimizada u oculta).
    fn minimised(&self) -> bool;

    /// La frecuencia del monitor en milésimas de hertz; `None` donde el sistema no la dice.
    fn refresh_millihertz(&self) -> Option<u32>;

    /// macOS: la `CAMetalLayer` de la ventana (en la consola y en Linux, `None`).
    fn metal_layer(&self) -> Option<std::ptr::NonNull<std::ffi::c_void>> {
        None
    }
}

type Registry = (std::collections::HashMap<isize, Arc<dyn GameWindow>>, isize);

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    static WINDOWS: OnceLock<Mutex<Registry>> = OnceLock::new();
    WINDOWS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// La capa de ventana hizo de `window` la ventana real `id` (nunca 0).
pub fn register_window(id: isize, window: Arc<dyn GameWindow>) {
    let mut r = registry();
    r.0.insert(id, window);
    r.1 = id;
}

/// La capa de ventana cambió (se activó, se mostró de nuevo, cambió su escala).
pub fn window_changed() {}

/// La ventana que la capa de ventana publicó por última vez (la más reciente): la que el dibujo
/// toma para su swapchain. `None` hasta que el juego crea su ventana.
pub fn panel() -> Option<Arc<dyn GameWindow>> {
    let r = registry();
    r.0.get(&r.1).cloned()
}
