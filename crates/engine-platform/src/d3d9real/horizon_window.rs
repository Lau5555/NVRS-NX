//! The game's window on the Nintendo Switch: the window layer of `super` (ADR-0008) over libnx's
//! NWindow, as `win32.rs` is Windows' and `winit_window.rs` is Linux's and macOS'.
//!
//! The console has one screen and no window manager. The game's top-level window and the child
//! window it draws in are both the panel's one NWindow (libnx opened it in `__appInit`, before
//! `main`); each of the game's handles is made known to the drawing side under a number of its
//! own, pointing at the panel (`d3d9_wgpu::register_window`), which is what `winit_window.rs`
//! does with winit's windows. Requests are served on a thread of their own, so the game waits for
//! its window exactly as it does on the other systems.
//!
//! Not here yet, the next steps of the tramo: the pad and the touch screen into the game's
//! DirectInput and XInput state, the console's operation mode sizing the window, and closing the
//! run when the player presses Home.

use super::*;
use d3d9_wgpu::GameWindow;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, HorizonDisplayHandle,
    HorizonWindowHandle, RawDisplayHandle, RawWindowHandle, WindowHandle,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::Receiver;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

unsafe extern "C" {
    /// libnx: the process's default NWindow (the one `__appInit` opened).
    fn nwindowGetDefault() -> *mut c_void;
}

/// The console's screen: 1280x720, the applet's window (docking does not change it).
const SCREEN: (u32, u32) = (1280, 720);
/// The panel's 60 Hz.
const REFRESH_MILLIHERTZ: u32 = 60_000;
/// How often the window thread looks for windows to make when none is asked for (as the Win32
/// window thread waits for messages at most 10 ms before it looks).
const SERVE_EVERY: Duration = Duration::from_millis(10);
/// The first [`RealWindow`] handed out (never 0, which means "no window").
const FIRST_WINDOW: RealWindow = 0x1000;

/// The panel as the drawing side takes a window ([`GameWindow`]): the NWindow, its size and the
/// screen's refresh rate.
struct Panel {
    n_window: NonNull<c_void>,
    size: (u32, u32),
}

// SAFETY: libnx serialises access to the default NWindow, and so does the surface of deko3d; the
// drawing side and the game's threads both hold this one panel.
unsafe impl Send for Panel {}
unsafe impl Sync for Panel {}

impl HasWindowHandle for Panel {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = HorizonWindowHandle::new(self.n_window);
        // SAFETY: the NWindow lives as long as the process; the handle only borrows it.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Horizon(handle)) })
    }
}

impl HasDisplayHandle for Panel {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: nothing to hand over: libnx opened `vi` before `main`.
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Horizon(HorizonDisplayHandle::new()))
        })
    }
}

impl GameWindow for Panel {
    fn client_size(&self) -> Option<(u32, u32)> {
        Some(d3d9_wgpu::nativo::overlay::mode_size().unwrap_or(self.size))
    }
    fn minimised(&self) -> bool {
        false
    }
    fn refresh_millihertz(&self) -> Option<u32> {
        Some(REFRESH_MILLIHERTZ)
    }
}

/// The panel, made once: the console has one.
fn panel() -> Arc<Panel> {
    static PANEL: OnceLock<Arc<Panel>> = OnceLock::new();
    // El mando de la consola se lee desde el primer panel: sus controles son el teclado y el ratón
    // del juego (bloque 29).
    start_pad();
    Arc::clone(PANEL.get_or_init(|| {
        // SAFETY: a call with no arguments, reading the NWindow libnx made.
        let n_window = NonNull::new(unsafe { nwindowGetDefault() })
            .unwrap_or_else(|| no_window("libnx's default NWindow is not there"));
        Arc::new(Panel {
            n_window,
            size: SCREEN,
        })
    }))
}

/// No window can be shown: the run ends with a line saying why (a run without its window would go
/// on drawing nothing).
fn no_window(why: &str) -> ! {
    eprintln!("NV_D3D9={}: {why}: no window, the run ends", tag());
    crate::end_process(1)
}

/// The thread that makes every real window and answers its request.
pub(super) fn window_thread() -> &'static Mutex<std::sync::mpsc::Sender<Request>> {
    static THREAD: OnceLock<Mutex<std::sync::mpsc::Sender<Request>>> = OnceLock::new();
    THREAD.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        if let Err(e) = std::thread::Builder::new()
            .name("nv-d3d9-window".into())
            .spawn(move || serve(rx))
        {
            no_window(&format!("the window thread could not start ({e})"));
        }
        Mutex::new(tx)
    })
}

/// Answers every request with the panel under a number of its own, made known to the drawing side.
/// The console has one window for the game's top-level window and for the child it draws in, so
/// both numbers lead to the same panel, as they lead to the parent's window on X11.
fn serve(rx: Receiver<Request>) {
    let mut next = FIRST_WINDOW;
    // Que `recv_timeout` expire no es el fin del hilo. El juego hace su ventana de arriba y, unos
    // milisegundos después, la hija en la que dibuja; con `while let Ok(..)` el hilo salía al
    // primer hueco de 10 ms sin peticiones, así que la hija se quedaba sin ventana real
    // («the real window could not be made»), `CreateDevice` no hacía el device («CreateDevice:
    // the game's window has no real window») y la consola se quedaba en negro con el bucle del
    // juego corriendo, sin panic ni mensaje del juego.
    loop {
        match rx.recv_timeout(SERVE_EVERY) {
            Ok(request) => {
                let id = next;
                next += 1;
                d3d9_wgpu::register_window(id, Arc::clone(&panel()) as Arc<dyn GameWindow>);
                let _ = request.reply.send(id);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The monitors the machine table takes: the console's one screen, primary, at its own 1280x720
/// and 60 Hz (a borderless window is put on it, and a framed one fitted to it).
pub(super) fn monitors() -> Result<Vec<crate::machine_table::Monitor>, String> {
    let (width, height) = SCREEN;
    Ok(vec![crate::machine_table::Monitor {
        size: SCREEN,
        scale: 1.0,
        refresh_millihertz: Some(REFRESH_MILLIHERTZ),
        modes: vec![crate::machine_table::Mode {
            width,
            height,
            bit_depth: 32,
            refresh_millihertz: REFRESH_MILLIHERTZ,
        }],
        primary: true,
    }])
}

/// The game's main loop runs on the calling thread, which is the program's main thread: the
/// console has no event loop of the system's to hand it to (macOS's case). Never returns, as
/// there: the process ends from the game's side, or when `game` returns.
pub(super) fn run_on_main_thread(game: Box<dyn FnOnce() + Send>) -> ! {
    game();
    crate::end_process(0)
}

/// A liveness mark in nvhost's log (`sdmc:/switch/nv-rs-switch/log.txt`), written and flushed at
/// once: on the console a run that returns to the home menu leaves nothing else behind.
fn mark(line: &str) {
    crate::log_mark(line);
}

/// The game's title: the console has no title bar to put it in. Its window is made here, so this is
/// the first mark of the drawing side.
pub fn window_titled(_e: &mut Engine, _handle: u32, _title: &[u8]) {
    mark("[horizon] window_titled: la ventana del juego creada");
}

/// The game moving or resizing its window: on the console the panel is the screen, and the
/// drawing side stretches the back buffer over it (`D3D9` does the same on Windows when the
/// window is borderless). Nothing to move.
pub fn window_moved(_e: &mut Engine, _handle: u32, _rect: [i32; 4], _flags: u32) {}

/// The number of the panel's window the tests ask about: the first one handed out.
#[cfg(test)]
pub(super) fn first_window() -> RealWindow {
    FIRST_WINDOW
}

// ---------------------------------------------------------------------------------------------
// El mando: los controles de la consola como el teclado y el ratón del juego (bloque 29).

/// `HidNpadStyleSet_NpadStandard`: todos los estilos estándar (Pro Controller, los Joy-Con en
/// modo portátil o en el grip, un Joy-Con suelto).
const NPAD_STYLE_STANDARD: u32 = 0x1f;
/// La máscara de `padInitializeDefault`: `HidNpadIdType_No1` (0) y `HidNpadIdType_Handheld`
/// (0x20).
const NPAD_DEFAULT_MASK: u64 = (1 << 0) | (1 << 0x20);

unsafe extern "C" {
    /// libnx: los estilos que la aplicación lee (`padConfigureInput`); contesta un `Result`.
    fn padConfigureInput(max_players: u32, style_set: u32) -> u32;
    /// libnx: dónde quedó la memoria compartida de hid (nula si no se armó), bloque 64.
    fn hidGetSharedmemAddr() -> *mut u8;
    /// libnx: los mandos de un `PadState`, por máscara de identificadores.
    fn padInitializeWithMask(pad: *mut PadState, mask: u64);
    /// libnx: lee los mandos en un `PadState`.
    fn padUpdate(pad: *mut PadState);
}

/// El `PadState` de libnx, campo por campo (`switch/runtime/pad.h`): los botones de ahora y los de
/// antes, y los dos sticks (x, y; de -32767 a 32767; la y hacia abajo).
#[repr(C)]
#[allow(dead_code)]
struct PadState {
    id_mask: u8,
    active_id_mask: u8,
    read_handheld: bool,
    active_handheld: bool,
    style_set: u32,
    attributes: u32,
    buttons_cur: u64,
    buttons_old: u64,
    sticks: [[i32; 2]; 2],
    gc_triggers: [u32; 2],
}

/// `HidNpadButton_*`: un bit por botón.
const NPAD_A: u64 = 1 << 0;
const NPAD_B: u64 = 1 << 1;
const NPAD_X: u64 = 1 << 2;
const NPAD_Y: u64 = 1 << 3;
const NPAD_STICK_L: u64 = 1 << 4;
const NPAD_STICK_R: u64 = 1 << 5;
const NPAD_L: u64 = 1 << 6;
const NPAD_R: u64 = 1 << 7;
const NPAD_ZL: u64 = 1 << 8;
const NPAD_ZR: u64 = 1 << 9;
const NPAD_PLUS: u64 = 1 << 10;
const NPAD_MINUS: u64 = 1 << 11;
const NPAD_DPAD_LEFT: u64 = 1 << 12;
const NPAD_DPAD_UP: u64 = 1 << 13;
const NPAD_DPAD_RIGHT: u64 = 1 << 14;
const NPAD_DPAD_DOWN: u64 = 1 << 15;

/// Los códigos de tecla de DirectInput (el scan code), los que el juego lee.
const DIK_ESCAPE: u8 = 0x01;
const DIK_1: u8 = 0x02;
const DIK_2: u8 = 0x03;
const DIK_3: u8 = 0x04;
const DIK_4: u8 = 0x05;
const DIK_TAB: u8 = 0x0f;
const DIK_Q: u8 = 0x10;
const DIK_W: u8 = 0x11;
const DIK_E: u8 = 0x12;
const DIK_R: u8 = 0x13;
const DIK_T: u8 = 0x14;
const DIK_RETURN: u8 = 0x1c;
const DIK_LCONTROL: u8 = 0x1d;
const DIK_A: u8 = 0x1e;
const DIK_S: u8 = 0x1f;
const DIK_D: u8 = 0x20;
const DIK_F: u8 = 0x21;
const DIK_V: u8 = 0x2f;
const DIK_SPACE: u8 = 0x39;
const DIK_UP: u8 = 0xc8;
const DIK_LEFT: u8 = 0xcb;
const DIK_RIGHT: u8 = 0xcd;
const DIK_DOWN: u8 = 0xd0;

/// Las teclas que el mando puede pulsar: sólo éstas se sincronizan cada lectura.
const PAD_KEYS: [u8; 22] = [
    DIK_ESCAPE, DIK_1, DIK_2, DIK_3, DIK_4, DIK_TAB, DIK_Q, DIK_W, DIK_E, DIK_R, DIK_T, DIK_RETURN,
    DIK_LCONTROL, DIK_A, DIK_S, DIK_D, DIK_F, DIK_V, DIK_SPACE, DIK_UP, DIK_LEFT,
    DIK_RIGHT,
];
/// `DIK_DOWN`, fuera de la tabla de arriba por su longitud: se añade abajo a mano.
const PAD_KEYS_EXTRA: [u8; 1] = [DIK_DOWN];

/// Cada cuánto se lee el mando: 100 veces por segundo, más que los 60 frames del juego.
const PAD_EVERY: Duration = Duration::from_millis(10);
/// La zona muerta de un stick, en fracción del recorrido (15 %).
const PAD_DEAD: f64 = 0.15;
/// Lo que el stick izquierdo mueve el cursor de un menú, a fondo: 900 px/s.
const PAD_CURSOR: f64 = 0.9;
/// Lo que el stick derecho gira la cámara, a fondo. El 60 movía el puntero del menú ~21 px por
/// cada 100 ms con 0,7 (el juego aplica su propia sensibilidad al ratón relativo): 2,0 pide 2.000
/// px/s, que el juego entrega como los ~60 px por 100 ms que hacen falta para el menú, el Pip-Boy
/// y el inventario.
const PAD_LOOK: f64 = 2.0;
/// Cuánto sigue pulsada una tecla del mando aunque la pulsación durara una sola lectura (10 ms):
/// 80 ms son 2–3 frames a 30 FPS, así el sondeo del juego la ve siempre (bloque 61).
const HOLD_KEY_MS: f64 = 80.0;
/// Lo mismo para el clic izquierdo del ratón: 3 frames (100 ms).
const HOLD_CLICK_MS: f64 = 100.0;

/// Bloque 63: con el mando de la consola como mando Xbox 360 (bloque 62) el juego ya obedece al
/// mando, y las teclas y el ratón del 61 sobran: una pulsación de B mandaba `XINPUT_GAMEPAD_B` y
/// `DIK_ESCAPE` a la vez (dos acciones por pulsación) y cada lectura llenaba la cola Win32 del
/// juego. Apagados por defecto; `NV_PAD_KBM=1` vuelve a encender las dos vías a la vez, como en
/// el 62.
const PAD_KBM: &str = "NV_PAD_KBM";

/// Si las teclas y el ratón del 61 vuelven a ir junto al mando (`NV_PAD_KBM=1`).
fn kbm_activo() -> bool {
    matches!(std::env::var(PAD_KBM), Ok(v) if v.trim() == "1")
}

/// Si el juego está en partida activa (`uncap::screen` = `Play`), que el host pone en cada frame
/// ([`set_in_play`]). El stick izquierdo anda (W/A/S/D) sólo entonces y lleva el cursor en todo lo
/// demás: FalloutNV.exe deja su ratón exclusivo puesto en el menú principal y en la pausa, así que
/// [`super::mouse_exclusive`] no alcanza para distinguir la partida de un menú.
static PLAYING: AtomicBool = AtomicBool::new(false);

/// La primera pulsación real que llega al juego (botón o stick), dicha una sola vez en `log.txt`:
/// hasta el 58 el log sólo decía que el mando se inicializaba, no que la lógica lo recibiera.
static PRIMERA_PULSACION: AtomicBool = AtomicBool::new(false);

/// Dice si el juego está en partida activa: lo llama el host al empezar cada frame, con la misma
/// pregunta que hace el tope de frames (`host::uncap::screen`).
pub fn set_in_play(playing: bool) {
    PLAYING.store(playing, Ordering::Relaxed);
}

/// El estado que dejó [`set_in_play`] (falso hasta el primer frame).
pub fn in_play() -> bool {
    PLAYING.load(Ordering::Relaxed)
}

/// El mando leído, con lo que hay que recordar entre lecturas: el cursor de los menús, que es
/// absoluto (el juego lo recibe como un `WM_MOUSEMOVE`).
struct PadFeed {
    /// El cursor en la pantalla de la consola, en píxeles del cliente.
    cursor: (f64, f64),
    /// Si el panel de ajustes estaba abierto en la lectura anterior (sus teclas se sueltan al
    /// abrirse, para que el juego no se quede caminando detrás del panel).
    panel_was: bool,
    /// Lo que le queda a cada tecla por seguir pulsada aunque el mando ya la haya soltado
    /// ([`HOLD_KEY_MS`]), en milisegundos.
    hold: [f64; 256],
    /// Lo mismo para el clic izquierdo ([`HOLD_CLICK_MS`]).
    click_hold: f64,
    /// Las teclas que vio la lectura anterior: cada cambio se avisa además como mensaje de teclado
    /// (`WM_KEYDOWN`/`WM_KEYUP`, [`avisar_tecla`]).
    last_keys: [bool; 256],
    /// Si el clic izquierdo estaba pulsado en la lectura anterior.
    last_click: bool,
    /// Lo que le queda a cada botón del mando por seguir pulsado, en el orden de
    /// [`BOTONES_XINPUT`] (bloque 62): el juego sondea XInput una vez por frame y un `click` de
    /// sys-agent dura una sola lectura de 10 ms.
    hold_btn: [f64; 16],
}

impl PadFeed {
    fn new() -> Self {
        let (w, h) = SCREEN;
        Self {
            cursor: (f64::from(w) / 2.0, f64::from(h) / 2.0),
            panel_was: false,
            hold: [0.0; 256],
            click_hold: 0.0,
            last_keys: [false; 256],
            last_click: false,
            hold_btn: [0.0; 16],
        }
    }

    /// Una lectura del mando: sus botones y sus sticks, `ms` desde la anterior. Con el ratón del
    /// juego capturado (partida) el stick izquierdo anda y el resto son teclas y clics; con el
    /// ratón libre (menús, diálogos, Pip-Boy, inventario) el stick izquierdo lleva el cursor y A
    /// hace clic.
    fn step(&mut self, buttons: u64, sticks: [[i32; 2]; 2], ms: f64) {
        let held = |bit: u64| buttons & bit != 0;
        // El panel de ajustes (`d3d9_wgpu::frame_rate::panel`): `L + R + -` lo abre y lo cierra en
        // el menú principal y en partida, y mientras está abierto el mando es suyo — el juego no
        // ve ni un botón (ni el cursor se mueve detrás del panel).
        let chord = held(NPAD_L) && held(NPAD_R) && held(NPAD_MINUS);
        let taken = d3d9_wgpu::frame_rate::panel::chord(chord);
        let open = d3d9_wgpu::frame_rate::panel::open();
        if open && !self.panel_was {
            // Se abrió caminando: el juego no puede quedarse con la tecla de antes apretada.
            for &code in PAD_KEYS.iter().chain(PAD_KEYS_EXTRA.iter()) {
                super::input::key(code, false, false, false);
            }
            super::input::button(0, false);
            super::input::button(1, false);
        }
        self.panel_was = open;
        if taken {
            return;
        }
        if open {
            d3d9_wgpu::frame_rate::panel::pad(
                held(NPAD_DPAD_UP),
                held(NPAD_DPAD_DOWN),
                held(NPAD_DPAD_LEFT),
                held(NPAD_DPAD_RIGHT),
                held(NPAD_A),
                held(NPAD_B) || held(NPAD_MINUS),
                // L y R: la pestaña (ajustes del lanzador / mods). ZL y ZR: la prioridad del
                // plugin elegido en la lista de mods.
                held(NPAD_L),
                held(NPAD_R),
                held(NPAD_ZL),
                held(NPAD_ZR),
            );
            return;
        }
        // Bloque 63: el mando ya llega al juego como mando Xbox 360, así que las teclas y el ratón
        // del 61 se apagan aquí: nada de `WM_KEYDOWN`/`WM_KEYUP`, ni clic, ni ratón relativo, ni
        // avisos para la cola del juego. `NV_PAD_KBM=1` las enciende otra vez (el 62 corría así).
        if !kbm_activo() {
            self.publicar_xinput(buttons, sticks, ms);
            return;
        }
        // En partida activa el cursor está oculto y encerrado (el juego hizo su DirectInput mouse
        // exclusivo) y el stick izquierdo anda; en los menús y las pantallas de carga lleva el
        // cursor. Lo dice el host cada frame ([`in_play`]): el ratón exclusivo del juego no
        // distingue el menú principal ni la pausa de la partida.
        let playing = in_play();
        let normalize = |v: i32| (f64::from(v) / 32767.0).clamp(-1.0, 1.0);
        let dead = |v: f64| if v.abs() > PAD_DEAD { v } else { 0.0 };
        let walk_x = dead(normalize(sticks[0][0]));
        // La Y va al revés en los dos sticks: en la corrida 54, ya en el exterior, empujar el
        // izquierdo hacia arriba caminaba hacia atrás y el derecho hacia arriba bajaba la cámara.
        // La X queda como está.
        let walk_y = -dead(normalize(sticks[0][1]));
        let look_x = dead(normalize(sticks[1][0]));
        let look_y = -dead(normalize(sticks[1][1]));
        // Una pulsación de verdad que el juego recibe (el panel de ajustes ya se rindió arriba):
        // la prueba de que el mando llega a la lógica, no sólo al `padUpdate`.
        if (buttons != 0 || walk_x != 0.0 || walk_y != 0.0 || look_x != 0.0 || look_y != 0.0)
            && !PRIMERA_PULSACION.swap(true, Ordering::Relaxed)
        {
            mark(&format!(
                "[horizon] pad: primera pulsación real que recibe el juego (botones 0x{buttons:x}, stick {walk_x:.2}/{walk_y:.2}, camara {look_x:.2}/{look_y:.2}, en partida {playing})"
            ));
        }
        // La cámara: el stick derecho, movimiento relativo del ratón (lo que el juego cuenta).
        if look_x != 0.0 || look_y != 0.0 {
            let (dx, dy) = (
                (look_x * PAD_LOOK * ms) as i32,
                (look_y * PAD_LOOK * ms) as i32,
            );
            if dx != 0 || dy != 0 {
                super::input::moved(dx, dy, 0);
            }
        }
        let mut keys = [false; 256];
        if playing {
            // Andar: el stick izquierdo, W/A/S/D.
            keys[usize::from(DIK_W)] = walk_y < 0.0;
            keys[usize::from(DIK_S)] = walk_y > 0.0;
            keys[usize::from(DIK_A)] = walk_x < 0.0;
            keys[usize::from(DIK_D)] = walk_x > 0.0;
        } else {
            // Menús: el stick izquierdo lleva el cursor sobre la pantalla.
            let (w, h) = SCREEN;
            let (size_w, size_h) = (f64::from(w), f64::from(h));
            self.cursor.0 = (self.cursor.0 + walk_x * PAD_CURSOR * ms).clamp(0.0, size_w);
            self.cursor.1 = (self.cursor.1 + walk_y * PAD_CURSOR * ms).clamp(0.0, size_h);
            super::input::pointed(self.cursor, (size_w, size_h));
        }
        // A: en partida, activar (E); en un menú, clic y Enter.
        keys[usize::from(DIK_E)] = held(NPAD_A) && playing;
        keys[usize::from(DIK_RETURN)] = held(NPAD_A) && !playing;
        // B: el Pip-Boy (Tab) en partida, Escape en un menú; + es siempre el menú de pausa.
        keys[usize::from(DIK_TAB)] = held(NPAD_B) && playing;
        keys[usize::from(DIK_ESCAPE)] = (held(NPAD_B) && !playing) || held(NPAD_PLUS);
        // X recarga, Y salta, R es V.A.T.S. y L el caminar automático.
        keys[usize::from(DIK_R)] = held(NPAD_X);
        keys[usize::from(DIK_SPACE)] = held(NPAD_Y);
        keys[usize::from(DIK_V)] = held(NPAD_R);
        keys[usize::from(DIK_Q)] = held(NPAD_L);
        // Los clics de stick: L3 se agacha (Ctrl), R3 cambia la cámara (F).
        keys[usize::from(DIK_LCONTROL)] = held(NPAD_STICK_L);
        keys[usize::from(DIK_F)] = held(NPAD_STICK_R);
        // - es esperar (T).
        keys[usize::from(DIK_T)] = held(NPAD_MINUS);
        // La cruceta: los accesos rápidos en partida, las flechas en los menús.
        if playing {
            keys[usize::from(DIK_1)] = held(NPAD_DPAD_LEFT);
            keys[usize::from(DIK_2)] = held(NPAD_DPAD_UP);
            keys[usize::from(DIK_3)] = held(NPAD_DPAD_RIGHT);
            keys[usize::from(DIK_4)] = held(NPAD_DPAD_DOWN);
        } else {
            keys[usize::from(DIK_LEFT)] = held(NPAD_DPAD_LEFT);
            keys[usize::from(DIK_UP)] = held(NPAD_DPAD_UP);
            keys[usize::from(DIK_RIGHT)] = held(NPAD_DPAD_RIGHT);
            keys[usize::from(DIK_DOWN)] = held(NPAD_DPAD_DOWN);
        }
        // Bloque 61: una pulsación del mando dura una sola lectura (10 ms) y el juego sondea a 30
        // FPS, así que la tecla se queda abajo [`HOLD_KEY_MS`] aunque el mando ya la haya soltado.
        // Es lo que hace que la cruceta mueva la selección del menú y que A (Return) y B (Escape)
        // lleguen siempre, aunque el panel mande la pulsación en un solo `click`.
        for &code in PAD_KEYS.iter().chain(PAD_KEYS_EXTRA.iter()) {
            let slot = usize::from(code);
            if keys[slot] {
                self.hold[slot] = HOLD_KEY_MS;
            } else if self.hold[slot] > 0.0 {
                self.hold[slot] = (self.hold[slot] - ms).max(0.0);
                keys[slot] = true;
            }
        }
        for &code in PAD_KEYS.iter().chain(PAD_KEYS_EXTRA.iter()) {
            let down = keys[usize::from(code)];
            super::input::key(code, down, false, false);
            if down != self.last_keys[usize::from(code)] {
                self.last_keys[usize::from(code)] = down;
                avisar_tecla(code, down);
            }
        }
        // El ratón: ZR dispara (botón izquierdo), ZL apunta (derecho), y en un menú A hace clic.
        // El clic dura al menos [`HOLD_CLICK_MS`] por la misma razón que las teclas: un clic de una
        // lectura se perdía entre dos frames del menú.
        let click = held(NPAD_ZR) || (held(NPAD_A) && !playing);
        if click {
            self.click_hold = HOLD_CLICK_MS;
        } else if self.click_hold > 0.0 {
            self.click_hold = (self.click_hold - ms).max(0.0);
        }
        let click = click || self.click_hold > 0.0;
        super::input::button(0, click);
        super::input::button(1, held(NPAD_ZL));
        if click != self.last_click {
            self.last_click = click;
            avisar_clic(click);
        }
        self.publicar_xinput(buttons, sticks, ms);
    }
}

impl PadFeed {
    /// Bloque 62: el mismo mando, para el juego como un mando Xbox 360 (`XInputGetState`), que es
    /// lo que lo hace pasar a su interfaz de consola; las pulsaciones se retienen como las teclas,
    /// por la misma razón. Bloque 63: también es el único camino cuando las teclas del 61 están
    /// apagadas.
    fn publicar_xinput(&mut self, buttons: u64, sticks: [[i32; 2]; 2], ms: f64) {
        let mut latched = buttons;
        for (i, &bit) in BOTONES_XINPUT.iter().enumerate() {
            if buttons & bit != 0 {
                self.hold_btn[i] = HOLD_KEY_MS;
            } else if self.hold_btn[i] > 0.0 {
                self.hold_btn[i] = (self.hold_btn[i] - ms).max(0.0);
                latched |= bit;
            }
        }
        publicar_mando(latched, sticks);
    }
}

/// Los bits del mando que se retienen para XInput, en el orden de `PadFeed::hold_btn`.
const BOTONES_XINPUT: [u64; 16] = [
    NPAD_DPAD_UP,
    NPAD_DPAD_DOWN,
    NPAD_DPAD_LEFT,
    NPAD_DPAD_RIGHT,
    NPAD_PLUS,
    NPAD_MINUS,
    NPAD_STICK_L,
    NPAD_STICK_R,
    NPAD_L,
    NPAD_R,
    NPAD_A,
    NPAD_B,
    NPAD_Y,
    NPAD_X,
    NPAD_ZL,
    NPAD_ZR,
];

/// El mando de la consola como el juego lo lee por XInput (bloque 62), ya con las máscaras de
/// `XINPUT_GAMEPAD`. El último estado leído, que `XInputGetState(0)` devuelve.
static MANDO: std::sync::Mutex<Option<super::MandoSwitch>> = std::sync::Mutex::new(None);

/// Ya se dijo en `log.txt` que el juego preguntó por el mando.
static XINPUT_PREGUNTADO: AtomicBool = AtomicBool::new(false);

/// Publica el estado del mando para XInput: los botones (con los bits de la Switch), los dos sticks
/// y los gatillos. Por posición, como un mando de Xbox (bloque 78): B de Switch (abajo) →
/// `XINPUT_GAMEPAD_A` (confirmar), A (derecha) → B (cancelar/Pip-Boy), Y (izquierda) → X, X
/// (arriba) → Y, `+` → Start, `-` → Back, ZL/ZR → los gatillos a fondo. La Y de
/// los sticks pasa tal cual (bloque 74): la de libnx crece hacia arriba, como la de XInput, y el 62
/// la invertía (medido en el 73: arriba caminaba para atrás y miraba para abajo).
fn publicar_mando(buttons: u64, sticks: [[i32; 2]; 2]) {
    use crate::xinput::buttons as x;
    let held = |bit: u64| buttons & bit != 0;
    let mut b = 0u16;
    for (bit, mask) in [
        (NPAD_DPAD_UP, x::DPAD_UP),
        (NPAD_DPAD_DOWN, x::DPAD_DOWN),
        (NPAD_DPAD_LEFT, x::DPAD_LEFT),
        (NPAD_DPAD_RIGHT, x::DPAD_RIGHT),
        (NPAD_PLUS, x::START),
        (NPAD_MINUS, x::BACK),
        (NPAD_STICK_L, x::LEFT_THUMB),
        (NPAD_STICK_R, x::RIGHT_THUMB),
        (NPAD_L, x::LEFT_SHOULDER),
        (NPAD_R, x::RIGHT_SHOULDER),
        (NPAD_B, x::A),
        (NPAD_A, x::B),
        (NPAD_Y, x::X),
        (NPAD_X, x::Y),
    ] {
        if held(bit) {
            b |= mask;
        }
    }
    let axis = |v: i32| v.clamp(-32768, 32767) as i16;
    let mando = super::MandoSwitch {
        buttons: b,
        left_trigger: if held(NPAD_ZL) { 255 } else { 0 },
        right_trigger: if held(NPAD_ZR) { 255 } else { 0 },
        sticks: [
            axis(sticks[0][0]),
            axis(sticks[0][1]),
            axis(sticks[1][0]),
            axis(sticks[1][1]),
        ],
    };
    if let Ok(mut ultimo) = MANDO.lock() {
        // Bloque 169: lo apretado y lo soltado desde la última consulta del juego, para que no se
        // pierda ninguno de los dos (ver [`PULSADOS`]).
        let antes = ultimo.map_or(0, |m| bits_de(&m));
        let ahora = bits_de(&mando);
        PULSADOS.fetch_or(ahora & !antes, Ordering::Relaxed);
        SOLTADOS.fetch_or(antes & !ahora, Ordering::Relaxed);
        // b259 (`NVSW_RASTRO_TIRO=1`): ZR es el bit 17.
        if ahora & !antes & (1 << 17) != 0 {
            engine_core::rastro_tiro::apretado();
        } else if antes & !ahora & (1 << 17) != 0 {
            engine_core::rastro_tiro::soltado();
        }
        d3d9_wgpu::pad_timing::muestra([mando.sticks[2], mando.sticks[3]]);
        *ultimo = Some(mando);
    }
}

/// Bloque 169: los botones de un estado (bits 0..16, máscaras de XInput) y sus gatillos (bit 16
/// el izquierdo, 17 el derecho) en una palabra.
fn bits_de(m: &super::MandoSwitch) -> u32 {
    u32::from(m.buttons) | (u32::from(m.left_trigger != 0) << 16) | (u32::from(m.right_trigger != 0) << 17)
}

/// Bloque 169: el hilo del mando lee cada 10 ms y deja sólo el último estado, y el juego pregunta
/// una vez por frame (60-70 ms a 15 FPS), así que se perdía lo que pasaba entre dos consultas: un
/// toque corto del gatillo (apretado y soltado) no llegaba, y soltarlo y volver a apretarlo se veía
/// como «sigue apretado», sin disparo nuevo (el usuario, 18/12: «un tiro funciona, luego se
/// retrasa»). Cada consulta del juego ve, en orden, lo que pasó desde la anterior: si soltó algo
/// que la consulta anterior vio apretado, ahora lo ve suelto (y apretado en la siguiente si se
/// volvió a apretar); si apretó algo, lo ve apretado aunque ya lo haya soltado. Bits como en
/// [`bits_de`]: apretados desde la última consulta ([`PULSADOS`]) y soltados ([`SOLTADOS`]).
static PULSADOS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static SOLTADOS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Lo que vio la última consulta del juego (bits como en [`bits_de`]).
static VISTO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub fn mando_conectado() -> bool {
    MANDO.lock().is_ok_and(|m| m.is_some())
}

/// El último estado del mando, como `XInputGetState(0)` lo devuelve (`None` antes de la primera
/// lectura).
pub fn mando_actual() -> Option<super::MandoSwitch> {
    let ultimo = MANDO.lock().ok()?;
    let (mut mando, pulsados, soltados) = {
        // Bajo el candado del mando, para que el hilo del mando no sume entre el estado y las marcas.
        ((*ultimo)?, PULSADOS.swap(0, Ordering::Relaxed), SOLTADOS.swap(0, Ordering::Relaxed))
    };
    // Bloque 169 (ver [`PULSADOS`]).
    let visto = VISTO.load(Ordering::Relaxed);
    let ahora = bits_de(&mando);
    // Lo que la consulta anterior vio apretado y se soltó desde entonces: suelto ahora. Si además
    // se volvió a apretar (sigue apretado o hubo una pulsación), apretado en la próxima consulta.
    let suelto = visto & soltados;
    let de_nuevo = suelto & (ahora | pulsados);
    d3d9_wgpu::pad_timing::leer([mando.sticks[2], mando.sticks[3]], de_nuevo);
    drop(ultimo);
    if de_nuevo != 0 {
        PULSADOS.fetch_or(de_nuevo, Ordering::Relaxed);
    }
    let ver = (ahora | pulsados) & !suelto;
    VISTO.store(ver, Ordering::Relaxed);
    mando.buttons = ver as u16;
    mando.left_trigger = if ver & (1 << 16) != 0 { 255 } else { 0 };
    mando.right_trigger = if ver & (1 << 17) != 0 { 255 } else { 0 };
    Some(mando)
}

/// b201: los sticks de la última lectura de HID, sin tocar las marcas de botones ([`PULSADOS`],
/// [`SOLTADOS`], [`VISTO`]), que sólo gasta [`mando_actual`].
pub fn sticks_actuales() -> Option<[i16; 4]> {
    MANDO.lock().ok()?.map(|m| m.sticks)
}

/// La primera vez que el juego pregunta por el mando (`XInputGetState(0)`): una línea en `log.txt`,
/// que es la prueba de que el juego ve el mando de la consola y no sólo el teclado.
pub fn marcar_consulta_xinput(botones: u16) {
    if !XINPUT_PREGUNTADO.swap(true, Ordering::Relaxed) {
        mark(&format!(
            "[horizon] xinput: el juego preguntó por el mando de la consola (XInputGetState(0) contestó 0, botones 0x{botones:04x}); los índices 1..=3 contestan ERROR_DEVICE_NOT_CONNECTED"
        ));
    }
}

/// Los avisos que el mando dejó desde la última vez que el host preguntó (bloque 61): cada tecla y
/// cada clic que cambió, para que el juego los vea también como mensajes de ventana
/// (`WM_KEYDOWN`/`WM_KEYUP`, `WM_LBUTTONDOWN`/`WM_LBUTTONUP`), que es lo que mira su procedimiento
/// de ventana. Se llenan desde este hilo (`PadFeed::step`) y los vacía el host en su turno: la cola
/// del juego sólo se toca desde ahí (`engine_platform::window::post_key`).
static AVISOS: std::sync::Mutex<Vec<super::PadAviso>> = std::sync::Mutex::new(Vec::new());

fn avisar_tecla(code: u8, down: bool) {
    if let Ok(mut avisos) = AVISOS.lock() {
        avisos.push(super::PadAviso::Tecla(code, down));
    }
}

fn avisar_clic(down: bool) {
    if let Ok(mut avisos) = AVISOS.lock() {
        avisos.push(super::PadAviso::Clic(down));
    }
}

/// Lo que el mando cambió desde la última llamada, en orden ([`AVISOS`]).
pub fn take_pad_avisos() -> Vec<super::PadAviso> {
    match AVISOS.lock() {
        Ok(mut avisos) => std::mem::take(&mut *avisos),
        Err(_) => Vec::new(),
    }
}

/// Empieza el hilo del mando, una vez.
fn start_pad() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        d3d9_wgpu::frame_rate::panel::load_settings();
        // Bloque 63: deja dicho en `log.txt` qué vías de entrada quedan vivas.
        mark(if kbm_activo() {
            "[horizon] bloque 63: mando XInput + teclado y ratón del 61 (NV_PAD_KBM=1)"
        } else {
            "[horizon] bloque 63: sólo el mando XInput; teclado y ratón del 61 apagados (NV_PAD_KBM=1 los enciende)"
        });
        // Bloque 64: hid se arma acá, en el hilo que llama (el principal), antes de que el hilo
        // del mando lea nada. Con los hilos del juego en paralelo (`real`) el `padConfigureInput`
        // del hilo del mando dejó la memoria compartida de hid en nulo y el primer `padUpdate`
        // abortó el proceso (`hidGetNpadStatesHandheld` -> `2345-0008`) antes del segundo frame.
        let mut pad: PadState = unsafe { std::mem::zeroed() };
        let rc = unsafe {
            let rc = padConfigureInput(1, NPAD_STYLE_STANDARD);
            padInitializeWithMask(&mut pad, NPAD_DEFAULT_MASK);
            rc
        };
        mark(&format!(
            "[horizon] bloque 64: el pad se arma en el hilo principal (padConfigureInput 0x{rc:08x}); el hilo del mando sólo lee"
        ));
        if let Err(e) = std::thread::Builder::new()
            .name("nv-pad".into())
            .spawn(move || pad_loop(pad))
        {
            mark(&format!("[horizon] pad: el hilo del mando no arrancó ({e})"));
        }
    });
}

/// Lee el mando cada [`PAD_EVERY`] y lo entrega al juego como su teclado y su ratón
/// ([`PadFeed`]). Bloque 64: `pad` y la memoria compartida de hid vienen armados del hilo
/// principal ([`start_pad`]); acá sólo se lee.
fn pad_loop(mut pad: PadState) {
    let mut feed = PadFeed::new();
    let mut recorrido = Recorrido::desde_entorno();
    let mut last = std::time::Instant::now();
    loop {
        std::thread::sleep(PAD_EVERY);
        // Bloque 64: con el proceso cerrando, libnx ya soltó la memoria de hid y `padUpdate` aborta
        // el proceso entero (`2345-0008`), tapando lo que lo cerró: el bucle se para. Sin log: una
        // escritura en `log.txt` desde el cierre muere como el `stat` de esa misma corrida.
        if unsafe { hidGetSharedmemAddr() }.is_null() {
            return;
        }
        // SAFETY: `pad` se inicializó arriba y se actualiza en su sitio.
        unsafe { padUpdate(&mut pad) };
        let now = std::time::Instant::now();
        let ms = now.duration_since(last).as_secs_f64() * 1000.0;
        last = now;
        let mut sticks = pad.sticks;
        if let Some(r) = recorrido.as_mut() {
            r.sticks(now, &mut sticks);
        }
        let mut botones = pad.buttons_cur;
        // b207: con la ruta de medición en marcha el mando es el suyo.
        if let Some((s, b)) = d3d9_wgpu::latido::mando_puesto() {
            let [ix, iy, dx, dy] = s.map(i32::from);
            sticks = [[ix, iy], [dx, dy]];
            botones = b;
        }
        feed.step(botones, sticks, ms);
    }
}

/// Bloque 76: `NVSW_RECORRIDO=1` (o los segundos que dure; 1 = 170) mueve al personaje desde el
/// propio juego, para medir con el mismo recorrido en cada corrida. Hasta el 75 lo hacía la PC por
/// red (`medir.sh RECORRIDO=1`): cada orden era una conexión nueva con su latencia, el ciclo
/// arrancaba cuando el guion pasaba de paso y siempre giraba a la derecha, así que el error de cada
/// giro se sumaba y dos corridas iguales terminaban mirando escenas distintas (15,9 contra 16,9 FPS,
/// el mismo NRO). Como el `input_script` de renut: los tiempos los lleva este hilo (cada 10 ms),
/// empieza cuando el juego ya dibuja el mundo y el ciclo vuelve al punto de partida (dos giros a la
/// derecha, dos a la izquierda), así que el error de un giro no se acumula. Sólo medición: sin la
/// variable no existe.
struct Recorrido {
    duracion: f64,
    fase: FaseRecorrido,
}

enum FaseRecorrido {
    /// Mirando los dibujos por frame una vez por segundo: tres seguidos de más de 600 es el mundo.
    Esperando { muestra: std::time::Instant, presentados: u64, dibujos: u64, seguidos: u32 },
    /// Desde `inicio` (10 s después de ver el mundo, para que asiente).
    Andando { inicio: std::time::Instant },
    Terminado,
}

impl Recorrido {
    /// Avanzar 3 s, volver 3 s, girar 1,2 s y quieto 0,5 s: el ciclo de `medir.sh`.
    const ANDAR: f64 = 3.0;
    const GIRAR: f64 = 1.2;
    const PAUSA: f64 = 0.5;
    const ASENTAR: f64 = 10.0;

    fn desde_entorno() -> Option<Self> {
        let v = std::env::var("NVSW_RECORRIDO").ok()?;
        let n: f64 = v.trim().parse().ok().filter(|n: &f64| *n > 0.0)?;
        let duracion = if n == 1.0 { 170.0 } else { n };
        d3d9_wgpu::latido::recorrido_fase(1);
        Some(Self {
            duracion,
            fase: FaseRecorrido::Esperando {
                muestra: std::time::Instant::now(),
                presentados: d3d9_wgpu::latido::presentados(),
                dibujos: d3d9_wgpu::latido::dibujos(),
                seguidos: 0,
            },
        })
    }

    /// Los sticks del recorrido en `ahora`, encima de los del mando (que sigue andando para los
    /// botones: cerrar el juego, el Pip-Boy).
    fn sticks(&mut self, ahora: std::time::Instant, sticks: &mut [[i32; 2]; 2]) {
        match &mut self.fase {
            FaseRecorrido::Esperando { muestra, presentados, dibujos, seguidos } => {
                if ahora.duration_since(*muestra).as_secs_f64() < 1.0 {
                    return;
                }
                let (p, d) = (d3d9_wgpu::latido::presentados(), d3d9_wgpu::latido::dibujos());
                let frames = p.saturating_sub(*presentados);
                let mundo = frames > 0 && d.saturating_sub(*dibujos) / frames > 600;
                *seguidos = if mundo { *seguidos + 1 } else { 0 };
                (*muestra, *presentados, *dibujos) = (ahora, p, d);
                if *seguidos >= 3 {
                    self.fase = FaseRecorrido::Andando {
                        inicio: ahora + std::time::Duration::from_secs_f64(Self::ASENTAR),
                    };
                }
            }
            FaseRecorrido::Andando { inicio } => {
                let Some(t) = ahora.checked_duration_since(*inicio).map(|d| d.as_secs_f64()) else {
                    return;
                };
                if !matches!(d3d9_wgpu::latido::recorrido(), (2, _)) {
                    d3d9_wgpu::latido::recorrido_fase(2);
                }
                if t >= self.duracion {
                    d3d9_wgpu::latido::recorrido_fase(3);
                    self.fase = FaseRecorrido::Terminado;
                    return;
                }
                let ciclo = 2.0 * Self::ANDAR + Self::GIRAR + Self::PAUSA;
                let n = (t / ciclo) as u64;
                let e = t - n as f64 * ciclo;
                // La y de libnx va hacia arriba (como el `setStick` de sys-agent que usaba la PC).
                if e < Self::ANDAR {
                    sticks[0] = [0, 0x7fff];
                } else if e < 2.0 * Self::ANDAR {
                    sticks[0] = [0, -0x7fff];
                } else if e < 2.0 * Self::ANDAR + Self::GIRAR {
                    // Ciclos 0 y 1 a la derecha, 2 y 3 a la izquierda: cada cuatro vuelve al rumbo.
                    sticks[1] = [if n % 4 < 2 { 0x4000 } else { -0x4000 }, 0];
                }
            }
            FaseRecorrido::Terminado => {}
        }
    }
}
