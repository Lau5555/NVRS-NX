//! El contador de cuadros por segundo de la ventana y su panel de ajustes.
//!
//! Etapa 2b: no hay contador ni panel; la API queda (F11 no hace nada, el panel nunca se abre) para
//! que la capa de entrada y el mando de la consola no cambien. El panel real vuelve con el
//! renderer (etapa 3) o con el lanzador.

pub fn show(_on: bool) {}

pub fn shown() -> bool {
    false
}

pub fn set_window_device(_on: bool) {}

pub fn window_key(_message: u32, _wparam: usize, _lparam: isize, _shift: bool) -> bool {
    false
}

/// F11: el contador no lo toma (devuelve si el reporte F12 lo tiene que ver).
pub fn key(_down: bool, _repeat: bool, _shift: bool) -> bool {
    false
}

/// El panel de ajustes del mando (`L + R + -` en la consola).
pub mod panel {
    use std::sync::Mutex;

    static DEBUG_PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static SAID: Mutex<Option<String>> = Mutex::new(None);

    /// Las líneas de consola que el panel (sección Debug) pidió correr, para nvhost.
    pub fn debug_take() -> Vec<String> {
        std::mem::take(&mut *DEBUG_PENDING.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Lo que contestó la última línea, para mostrar en el panel.
    pub fn debug_said(line: String) {
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(line);
    }

    pub fn chord(_held: bool) -> bool {
        false
    }

    pub fn open() -> bool {
        false
    }

    pub fn ensure_defaults() {}

    #[allow(clippy::too_many_arguments)]
    pub fn pad(
        _up: bool,
        _down: bool,
        _left: bool,
        _right: bool,
        _a: bool,
        _b: bool,
        _l: bool,
        _r: bool,
        _zl: bool,
        _zr: bool,
    ) {
    }
}
