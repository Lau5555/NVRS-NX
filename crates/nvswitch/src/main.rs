//! nvswitch: el primer build de nv-rs para la Nintendo Switch.
//!
//! No hay motor todavía: lo que se prueba acá es la costura que faltaba. El renderer de nv-rs
//! (`d3d9-wgpu`: el stream de llamadas Direct3D 9 del juego sobre wgpu) se compila para Horizon y
//! crea su dispositivo sobre **deko3d**, la API de GPU de la consola, en vez de Vulkan/NVK. El
//! NWindow de libnx se publica como `RawWindowHandle::Horizon` y la superficie de deko3d presenta
//! ahí.
//!
//! El programa crea el dispositivo como lo hace el juego (`CreateDevice` con la ventana real),
//! enlaza el back buffer, lo limpia con un color y presenta 180 frames. Si la pantalla cambia de
//! color, la costura funciona: el mismo camino que usará el host para dibujar el juego.
//!
//! En el equipo (sin Horizon) el binario no hace nada; sirve para `cargo check`.

use d3d9_stream::{Backend, Cmd, Data};
use d3d9_wgpu::{Output, WgpuBackend};

/// Los símbolos del target de Horizon (`--wrap`) y los que std necesita (sysconf, getrandom).
#[cfg(target_os = "horizon")]
mod compat;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
/// El id con el que la ventana se hace conocida (`register_window`) y el `hDeviceWindow` real.
const WINDOW_ID: isize = 0x2000;
const DEVICE: u32 = 0x1000;
const BACK: u32 = 0x1100;
/// `D3DFMT_A8R8G8B8`.
const A8R8G8B8: u32 = 21;
/// `D3DCLEAR_TARGET`.
const CLEAR_TARGET: u32 = 1;
const FRAMES_PER_COLOUR: u32 = 180;
const FRAMES: u32 = 3 * FRAMES_PER_COLOUR;

#[cfg(target_os = "horizon")]
mod panel {
    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, HorizonDisplayHandle,
        HorizonWindowHandle, RawDisplayHandle, RawWindowHandle, WindowHandle,
    };
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::sync::Arc;

    use d3d9_wgpu::GameWindow;

    unsafe extern "C" {
        /// libnx: la NWindow por defecto del proceso (la que ya abrió `__appInit`).
        pub fn nwindowGetDefault() -> *mut c_void;
    }

    /// El panel de la consola como `GameWindow` de nv-rs: el NWindow, su tamaño fijo (la ventana de
    /// la applet; el dock no la cambia) y los 60 Hz del panel.
    pub struct Panel {
        pub n_window: NonNull<c_void>,
        pub size: (u32, u32),
    }

    // libnx serializa el acceso al NWindow por defecto; la superficie de deko3d también.
    unsafe impl Send for Panel {}
    unsafe impl Sync for Panel {}

    impl HasWindowHandle for Panel {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let handle = HorizonWindowHandle::new(self.n_window);
            // SAFETY: el NWindow vive lo que vive el proceso; el asa no lo presta.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Horizon(handle)) })
        }
    }

    impl HasDisplayHandle for Panel {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            // SAFETY: ninguna conexión que prestar: libnx abrió vi antes de `main`.
            Ok(unsafe {
                DisplayHandle::borrow_raw(RawDisplayHandle::Horizon(HorizonDisplayHandle::new()))
            })
        }
    }

    impl GameWindow for Panel {
        fn client_size(&self) -> Option<(u32, u32)> {
            Some(self.size)
        }
        fn minimised(&self) -> bool {
            false
        }
        fn refresh_millihertz(&self) -> Option<u32> {
            Some(60_000)
        }
    }

    pub fn register() {
        let n_window = NonNull::new(unsafe { nwindowGetDefault() })
            .expect("nwindowGetDefault devolvió null: libnx no abrió la ventana");
        d3d9_wgpu::register_window(
            super::WINDOW_ID,
            Arc::new(Panel {
                n_window,
                size: (super::WIDTH, super::HEIGHT),
            }),
        );
    }
}

/// `D3DPRESENT_PARAMETERS` de 14 palabras como lo llena el modelo del juego: tamaño del back
/// buffer, formato, contador, multisample, swap effect, `hDeviceWindow`, ventana y el resto.
fn present_parameters() -> Vec<u8> {
    let words: [u32; 14] = [
        WIDTH, HEIGHT, A8R8G8B8, 1, 0, 0, 1,
        1, // hDeviceWindow (el modelo manda el real por `CreateDevice.window`)
        1, // Windowed
        0, 0, 0, 0, 0,
    ];
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// Una línea de log: al archivo junto al NRO en la consola, a stdout en el equipo.
///
/// En Horizon no se escribe a stdout: un NRO lanzado desde el hbmenu no tiene consola ni nxlink, así
/// que el `println!` va a un `stdout` sin dispositivo. Todo va al archivo.
fn log(message: &str) {
    #[cfg(not(target_os = "horizon"))]
    println!("{message}");
    #[cfg(target_os = "horizon")]
    {
        use std::io::Write;
        let _ = std::fs::create_dir_all("sdmc:/switch/nv-rs-switch");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("sdmc:/switch/nv-rs-switch/log.txt")
        {
            let _ = writeln!(f, "{message}");
        }
    }
}

/// Los pánicos de un NRO mueren en un diálogo del sistema sin dejar rastro en el log: que queden en
/// el archivo con su mensaje y su ubicación.
#[cfg(target_os = "horizon")]
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| log(&format!("[nvswitch] PÁNICO: {info}"))));
}

fn main() {
    #[cfg(target_os = "horizon")]
    install_panic_hook();
    log("[nvswitch] nv-rs sobre deko3d: arrancando");
    #[cfg(target_os = "horizon")]
    panel::register();

    let mut backend = WgpuBackend::new(Output::Window);
    let present = present_parameters();
    let back = BACK.to_le_bytes();
    let reply = backend.execute(Cmd::CreateDevice {
        device: DEVICE,
        focus: 0,
        window: WINDOW_ID,
        behavior: 0x54, // D3DCREATE_HARDWARE_VERTEXPROCESSING | D3DCREATE_MULTITHREADED
        present: Data::Bytes(&present),
        back_buffers: Data::Bytes(&back),
        depth_stencil: 0,
    });
    log(&format!("[nvswitch] CreateDevice: {reply:?}"));
    if backend.device().is_none() {
        log("[nvswitch] sin dispositivo deko3d; no hay frame que presentar");
        return;
    }

    // Tres franjas de 60 frames, un color cada una: se ve que presenta, no sólo que limpia.
    const COLOURS: [u32; 3] = [0xFF1E90FF, 0xFF32CD32, 0xFFFFA500];
    for frame in 0..FRAMES {
        backend.execute(Cmd::SetRenderTarget {
            device: DEVICE,
            index: 0,
            surface: BACK,
        });
        backend.execute(Cmd::Clear {
            device: DEVICE,
            count: 0,
            rects: None,
            flags: CLEAR_TARGET,
            colour: COLOURS[(frame / FRAMES_PER_COLOUR) as usize],
            z: 1.0f32.to_bits(),
            stencil: 0,
            model: 0,
        });
        backend.execute(Cmd::Present {
            device: DEVICE,
            source: None,
            dest: None,
            window: WINDOW_ID,
            dirty: false,
            model: 0,
            frame: frame + 1,
        });
        if frame % FRAMES_PER_COLOUR == 0 {
            log(&format!("[nvswitch] frame {frame} presentado"));
        }
    }
    log(&format!("[nvswitch] {FRAMES} frames presentados; saliendo"));
}
