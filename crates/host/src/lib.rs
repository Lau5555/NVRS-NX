//! The game's own code, started inside nv-rs.
//!
//! The engine crate holds FalloutNV.exe 1.4.0.525 translated function by
//! function on a model of the game's memory (docs/ENGINE_CRATE.md). This
//! crate starts it for the running game: it finds the player's own
//! FalloutNV.exe in the installation that holds `Data`, refuses any build
//! but 1.4.0.525 (the one every translated address belongs to), maps the
//! executable's data sections (read-only use of the file: nothing is
//! written to the installation, nothing from it is stored), runs the
//! executable's static initializers as `__cinit` does before `WinMain`
//! ([`engine::static_init`]) and the allocator start-up the game runs before
//! any form exists.
//!
//! The engine is not `Send`, `Sync` or `Clone` (its memory and test doubles
//! are `Rc<RefCell<..>>`); a [`Host`] is owned by one thread (nv-viewer's main
//! thread). What it is connected to: docs/ENGINE_CRATE.md
//! ("In the running game").

/// nvrs-01: `eprintln!`/`println!` sin pánico. El macro de std entra en pánico cuando la escritura
/// falla, y en la consola `stdout`/`stderr` dejan de aceptar escrituras a los pocos segundos
/// (`stderr.txt` se queda en ~2.010 B): con `panic = "abort"` eso cierra el proceso entero. Fue el
/// cuelgue del hilo del sonido (`ds-mix`, bloque 86) y el del volcado de hilos (bloque 119). Igual
/// que aquel arreglo: se escribe y se ignora el error. Definido antes de los módulos, vale para
/// todo el crate.
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

macro_rules! println {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}
pub mod cell_entry_wait;
pub mod cell_offsets;
pub mod crash_fixes;
pub mod direct_files;
pub mod draw_thread;
pub mod fader_cover;
pub mod first_profile;
pub mod fixes;
pub mod form_types;
pub mod frame_log;
pub mod full_screen;
pub mod game_file;
pub mod game_ini;
pub mod grid_shift_wait;
pub mod half_loaded_move;
pub mod hitch_log;
pub mod launcher;
pub mod lod_fixes;
pub mod mod_files;
pub mod mod_fit_worn;
pub mod mods_menu;
pub mod native_inflate;
pub mod patch_data;
pub mod pause_backdrop_covers;
pub mod phys_blend;
pub mod player_high_process;
pub mod player_move;
pub mod quit_audio_stop;
pub mod report_place;
pub mod save_out;
pub mod scene_light;
#[cfg(test)]
mod start_up_tests;
pub mod topic_index;
pub mod uncap;

/// Bloque 67: el corte del sonido antes de que libnx desmonte la SD en su `__appExit`; `nvhost` lo
/// registra en `compat::STOP_SOUND`, que `userAppExit` llama con el sistema de archivos montado.
#[cfg(target_os = "horizon")]
pub use engine_platform::stop_sound_for_exit;
/// Switch (b250): what the game's sounds take, for the log.
pub use engine_platform::dsound::kept_bytes as sound_kept_bytes;
#[cfg(target_os = "horizon")]
pub use engine_platform::vorbisfile::timing as ogg_timing;
#[cfg(target_os = "horizon")]
pub use engine_platform::d3d9device::constant_span;
#[cfg(target_os = "horizon")]
pub use engine::engine_typed::culling::compact as cull_compact;

/// Bloque 80: los íconos de los botones con las letras de la Switch. Los botones van por posición
/// (abajo = A de Xbox, derecha = B, izquierda = X, arriba = Y), así que en la posición de la «A»
/// de Xbox está la B de la Switch: los íconos A↔B y X↔Y (y sus `glow_`) se intercambian al crear
/// la textura. Se leen de `Fallout - Textures2.bsa` del `data` (sólo lectura). `decir` recibe una
/// línea por cambio (las primeras 40). Devuelve cuántos pares quedaron instalados.
pub fn cambiar_iconos_del_mando(data: &std::path::Path, decir: fn(&str)) -> Result<usize, String> {
    let ruta = data.join("Fallout - Textures2.bsa");
    let archivo = bsa::Archive::open(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let leer = |nombre: &str| -> Result<Vec<u8>, String> {
        let camino = format!("textures/interface/shared/button/{nombre}.dds");
        let entrada = archivo
            .find(&camino)
            .ok_or_else(|| format!("{camino}: no está en el BSA"))?;
        archivo.read(entrada).map_err(|e| format!("{camino}: {e}"))
    };
    let mut pares: Vec<(String, Vec<u8>, Vec<u8>)> = Vec::new();
    for prefijo in ["general_button_", "glow_general_button_"] {
        for (de, a) in [("a", "b"), ("b", "a"), ("x", "y"), ("y", "x")] {
            let origen = leer(&format!("{prefijo}{de}"))?;
            let destino = leer(&format!("{prefijo}{a}"))?;
            pares.push((format!("{prefijo}{de} -> {prefijo}{a}"), origen, destino));
        }
    }
    let cuantos = pares.len();
    // Bloque 81: los mismos pares con el nivel solo (sin los 128 B de encabezado del DDS: los ocho
    // íconos son 64x64 DXT5 sin mips, 4.224 B = 128 + 4.096), que es lo que recibe `upload_surface`
    // cuando el juego sube la textura con `LockRect`.
    let niveles: Vec<(String, Vec<u8>, Vec<u8>)> = pares
        .iter()
        .filter_map(|(nombre, origen, destino)| {
            let nivel = origen.get(128..)?;
            let otro = destino.get(128..)?;
            Some((nombre.clone(), nivel.to_vec(), otro.to_vec()))
        })
        .collect();
    let dichos_niveles = std::sync::atomic::AtomicU32::new(0);
    d3d9_wgpu::cambiar_niveles(Box::new(move |bytes: &[u8]| {
        let (nombre, _, destino) = niveles
            .iter()
            .find(|(_, origen, _)| origen.as_slice() == bytes)?;
        if dichos_niveles.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
            decir(&format!("[nvhost] bloque 81: ícono {nombre}"));
        }
        Some(destino.clone())
    }));
    let dichos = std::sync::atomic::AtomicU32::new(0);
    engine_platform::d3dx::cambiar_texturas(Box::new(move |bytes: &[u8]| {
        let (nombre, _, destino) = pares.iter().find(|(_, origen, _)| origen.as_slice() == bytes)?;
        if dichos.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
            decir(&format!("[nvhost] bloque 80: ícono {nombre}"));
        }
        Some(destino.clone())
    }));
    Ok(cuantos)
}

use engine::Engine;
use std::path::{Path, PathBuf};

/// The game's translated code, started on the player's executable.
pub struct Host {
    /// Boxed so it never moves: the thread host's coroutines keep the address they were
    /// first handed (`engine::thread_host`), and a game thread started during [`Host::start`]
    /// runs again after the engine went into the `Host`.
    pub engine: Box<Engine>,
    /// The executable whose data sections are mapped.
    pub exe: PathBuf,
    /// What the static initializers' run did (entries run, skipped).
    pub static_init: engine::static_init::Report,
    /// The player's movement through the game's code, and what it
    /// reached that isn't translated ([`player_move`]).
    pub movement: player_move::PlayerMovement,
    /// `NiInit` (`00aa20b0`) at start-up: `None` when it ran to the end, else why
    /// not (not translated yet, or where it stopped; its misses are in
    /// [`Host::movement`] under the stage `niinit`).
    pub ni_init: Option<String>,
    /// What runs when the game's `main` ends its frames (it returned, it called `ExitProcess`, it
    /// stopped: [`player_move::MainEnd`]): called once, from the host call in which they ended
    /// ([`Host::end_if_main_ended`]). The host itself never ends the process; the viewer sets
    /// this to end the run as the original's process ends, with the game's own window.
    pub at_main_end: Option<AtMainEnd>,
}

/// [`Host::at_main_end`]: given the host and how main's frames ended.
pub type AtMainEnd = Box<dyn FnOnce(&Host, player_move::MainEnd)>;

/// A frame of main's still in flight ([`Host::begin_main_frame`]) ends before the engine goes:
/// main's OS thread holds its address until then. An end of main's frames found there goes to
/// [`Host::at_main_end`] as from any other [`Host::join`].
impl Drop for Host {
    fn drop(&mut self) {
        self.join();
    }
}

/// The rows and the built-in extenders, in their order (`start_up_tests` pins it): the rows first,
/// since a row may set a flag an extender reads as it installs (`NV_JIP_INSTALLED` for JIP), and the
/// extenders' wraps go over what the rows registered.
pub(crate) fn install_rows_and_extenders(engine: &mut Engine, choice: &fixes::Choice) {
    // What differs from the exe in this run, registered over the translations (docs/FIXES.md).
    fixes::install(engine, choice);
    // zlib's inflate on the host decoder (unless `NV_NATIVE_INFLATE=0`): the same bytes out, in every
    // preset, since it changes no behaviour, only the time a compressed file takes.
    if native_inflate::wanted() {
        native_inflate::install(engine);
    }
    // Full screen asked is drawn in the borderless window over the monitor, in every preset:
    // nv-rs offers no exclusive full-screen device yet ([`full_screen`]).
    full_screen::install(engine);
    // A card other than the one `FalloutPrefs.ini` names is named there, as the game's launcher
    // names it, in every preset: nv-rs starts no launcher, and `main` stopped its workers for
    // good before asking for one ([`launcher`], issue #935).
    launcher::install(engine);
    // xNVSE built in, in every preset (ADR-0016): after the rows, so its wraps wrap what is
    // registered. Vanilla content calls no extender opcode, and every change it makes to
    // vanilla commands is a row.
    nvse::install(engine);
    // JIP LN NVSE, xNVSE's plugin, right after it: its command slots, answering "not
    // installed" unless the row `NV_JIP_INSTALLED` (on in the fixes preset, set by
    // `fixes::install` above) switched it on (`crates/jip`).
    jip::install(engine);
    // JohnnyGuitar NVSE's editor ids, when their row is on (the fixes preset): xNVSE loads
    // johnnyguitarnvse.dll after jip_nvse.dll (`crates/johnnyguitar`); after JIP, so its light
    // slots stay JIP's.
    johnnyguitar::install(engine);
    // UI Organizer, when its row is on: after JIP, as xNVSE loads ui_organizer.dll after
    // jip_nvse.dll (`crates/uio`).
    uio::install(engine);
}

/// The start-up log's lines on JIP's state, after it installed (`row_on`: its row asked for it;
/// `answers_installed`: it does): none when it is off as asked or on as asked. (With real threads
/// JIP's own data no longer makes a thread wait: its aux variables and item data have their own
/// locks, and xNVSE's string variables (which `AuxVarGetFltCond` reads its name from) theirs. A
/// mod's event script run from another thread (JIP's actor, world and UI event hooks) still takes
/// xNVSE's shared state and waits for the main thread a moment; docs/FIXES.md and the INI row say
/// so, the log does not.)
pub(crate) fn jip_start_lines(row_on: bool, answers_installed: bool) -> Vec<String> {
    let mut lines = Vec::new();
    if row_on && !answers_installed {
        lines.push(
            "JIP LN NVSE: its row is on but JIP installed before reading it: it answers \"not installed\""
                .to_string(),
        );
    }
    lines
}

impl Host {
    /// Starts the game's code for the installation whose `Data` folder is
    /// `data`: its `FalloutNV.exe` ([`engine::exe::installed_exe`]),
    /// checked to be 1.4.0.525 ([`engine::exe::checked_sections`], the check
    /// `engine::exe::verify` makes) and mapped; then the static initializers
    /// ([`engine::static_init::run`], in `__cinit`'s order, the untranslated
    /// ones skipped and counted), the memory manager's among them replaced by
    /// [`start_allocator`] ([`STAND_INS`]); then the game objects forms need
    /// when they are made ([`start_game_objects`]). The error says which file and why (missing,
    /// not a PE file, another build).
    pub fn start(data: &Path) -> Result<Host, String> {
        Host::start_with(data, &fixes::Choice::vanilla())
    }

    /// [`Host::start`] with the [`fixes::Choice`] the player's settings give, bound before the
    /// game's first frame.
    pub fn start_with(data: &Path, choice: &fixes::Choice) -> Result<Host, String> {
        // Horizon: todo lo que la capa de plataforma dice de un device, una superficie o un
        // `Present` va por `stderr`, que en el NRO no llega a ningún lado.
        #[cfg(target_os = "horizon")]
        capture_stderr_to_sd();
        let exe = game_exe(data);
        if !exe.is_file() {
            return Err(format!(
                "{}: not found. nv-rs reads the game's own FalloutNV.exe (version \
                 1.4.0.525) from the installation whose Data folder it is given.",
                exe.display()
            ));
        }
        // Linux and macOS: the program builds there, but the game does not run yet. The exe's
        // version is checked first, so a wrong FalloutNV.exe is said as such (status 1, a report
        // asked) and not as the expected stop (review of #631, round 5).
        #[cfg(not(windows))]
        stop_off_windows(&exe, &engine::exe::verify)?;
        start_mark("[start] 2 el exe es el de 1.4.0.525");
        // Linux and macOS: the game's code page, chosen before anything turns a name or a text
        // (the exe's own path, the save guard, the mod files, the INIs the extenders read, the
        // machine table's `GetACP`), so the whole run has one page.
        #[cfg(not(windows))]
        choose_code_page()?;
        start_mark("[start] 3 code page elegida");
        // Off Windows, where the start goes on: what this build is, in the log (and on screen).
        #[cfg(not(windows))]
        eprintln!("{}", first_starts(cfg!(target_arch = "x86_64")));
        // Off Windows the save guard's look at the player's folders starts now, off the frames
        // (nothing on Windows).
        start_mark("[start] 4 save_out::prepare");
        save_out::prepare(data);
        start_mark("[start] 5 Engine::with_exe");
        let mut engine = Box::new(Engine::with_exe(&exe)?);
        start_mark("[start] 6 engine listo");
        // Mods' own files (JIP's INI and file commands) kept beside the saves, never
        // in the game's folder (`mod_files`).
        engine_platform::mod_files::set_folder(&mut engine, mod_files::folder(data));
        // The play loop's patches (`crates/play-patch`, empty on main) replace the entries with
        // the same addresses.
        for (address, function) in play_patch::funcs() {
            engine.register(address, function);
        }
        start_mark("[start] 7 rows y extenders");
        install_rows_and_extenders(&mut engine, choice);
        install_panic_mark();
        start_mark("[start] 8 arranque del juego, de acá en adelante");
        // Lo primero que se pregunta el arranque en la consola: cuánta memoria da libnx sigue
        // quedando. El juego pide sus bloques justo después, y ya no hay marcas hasta el final.
        start_mark(&format!("[start] 8a memoria del proceso: {}", memory_line()));
        eprintln!("{}", choice.describe());
        let jip_state = {
            let jip = engine.ext::<jip::Jip>();
            (jip.row_on, jip.answers_installed)
        };
        for line in jip_start_lines(jip_state.0, jip_state.1) {
            eprintln!("{line}");
        }
        start_mark("[start] 8b jip y sus líneas");
        if let Some(note) = &choice.ini_note {
            eprintln!("{note}");
        }
        if let Some(note) = fixes::play_run_taken_as_test(choice, |name| std::env::var(name).ok()) {
            eprintln!("{note}");
        }
        // Windows told the game is not background work, so a window that is not the active one
        // keeps the full-speed cores (`qos`; `fixes::Choice::not_background`: on by default in
        // every run and preset; `bNotBackground=0` in Fallout.ini's `[nv-rs Threads]` or
        // `NV_NOT_BACKGROUND=0` turns it off). Before any thread of the port's starts: each makes
        // its own call when this turned it on. One line either way.
        eprintln!(
            "{}",
            qos::apply_at_start(choice.not_background, choice.not_background_by)
        );
        start_mark("[start] 8c qos aplicado");
        // The game's clock (`GetTickCount`, `timeGetTime`, `QueryPerformanceCounter`) runs with
        // the real time from here on, `Sleep` moving it on too (`Engine::clock_now_ms`).
        // `NV_REPEATABLE=FRAMES` (a test mode, [`repeatable_frames`]): a virtual clock instead, the
        // threads stepped whatever `NV_THREADS` says, the run ended after FRAMES of main's frames.
        let repeatable = repeatable_frames()?;
        if let Some(frames) = repeatable {
            engine.start_repeatable_clock();
            eprintln!(
                "NV_REPEATABLE: a repeatable run of {frames} main frames: virtual clock, stepped threads, \
                 fixed wall clock and process id, queries waited for, window handles left out of NV_D3D9_RECORD"
            );
        } else {
            engine.start_real_clock();
        }
        start_mark("[start] 8d reloj del juego andando");
        // The system's own pads behind the game's XInput (`engine_platform::xinput`), one line
        // saying which, before the game's start asks for them; none in a repeatable run, which a
        // pad plugged into the machine must not change. The game's Controls settings ("360
        // Controller", vibration) still decide.
        if let Some(line) = take_pads(
            &mut engine,
            repeatable.is_some(),
            engine_platform::xinput::use_system_pads,
        ) {
            eprintln!("{line}");
        }
        // Windows' pointer speed, which the game's menu cursor follows (it reads it at its input
        // start): the player's own on Windows, only read; off Windows, and in a repeatable run (a
        // test, the same on every machine), Windows' default 10. One line.
        if let Some(line) = take_pointer_speed(
            &mut engine.kernel.pointer_speed,
            repeatable.is_some(),
            engine_platform::window::pointer_speed,
        ) {
            eprintln!("{line}");
        }
        start_mark("[start] 8e pads y puntero listos");
        // How the game's threads run (`engine::thread_host::Scheme`), in `NV_THREADS`'s words
        // (`fixes::Choice::threads`: a test without `NV_THREADS` always runs them stepped). In
        // play by default real, side by side (started before the C runtime, below).
        // `NV_THREADS=stepped` runs them one at a time: a signal from the main thread runs the
        // threads it wakes soon after (`NV_WAKE_DELAY` calls later, at main's next platform
        // call), a used-up slice ends at the next blocking call (a wait or sleep; 50 slices at
        // most) and game threads' timed waits time out. `NV_THREADS=slice` keeps the stepped
        // scheme before; `NV_THREADS=` with any of `nowake`, `platformcall` (slices end at any
        // platform call) or `anycall`, `notimeout` changes parts; `shuffle:SEED` draws the
        // switch points from a seed (the race tests).
        engine.kernel.threads.scheme =
            engine::thread_host::Scheme::from_name(Some(if repeatable.is_some() {
                "stepped"
            } else {
                &choice.threads
            }))?;
        if let Some(delay) = std::env::var("NV_WAKE_DELAY")
            .ok()
            .and_then(|v| v.trim().parse().ok())
        {
            engine.kernel.threads.wake_delay = delay;
        }
        // `NV_MOVE_THREADS`: who ran when, printed with the status line (a batch of direct calls
        // checks it against the batch before, ADR-0014).
        if std::env::var_os("NV_MOVE_THREADS").is_some() {
            engine.kernel.threads.order = Some(Vec::new());
        }
        // The game's threads take turns every `NV_SLICE` calls (200000 unless set; 0: only at
        // waits and sleeps), as they would run side by side on Windows
        // (`engine::thread_host::preempt`).
        let slice = std::env::var("NV_SLICE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(200_000u64);
        if slice != 0 {
            engine::thread_host::start_slicing(&mut engine, slice);
        }
        start_mark("[start] 8f esquema de hilos y rodajas");
        // The real Direct3D 9 calls (`NV_D3D9=real`) on a render thread of their own, play's
        // default (`fixes::Choice::render_thread`: a test without `NV_RENDER_THREAD` runs
        // without it); `NV_RENDER_THREAD=0` makes them on the game's threads.
        engine_platform::d3d9real::want_render_thread(&mut engine, choice.render_thread);
        if let Some(dir) = wgpu_cache_path() {
            engine_platform::d3d9real::want_wgpu_cache(&mut engine, dir);
        }
        // The borderless window (`fixes::Choice::borderless`: `NV_BORDERLESS`; else, in a
        // launcher's play run, Fallout.ini's `[nv-rs Display] bBorderless` or play's default, on).
        // A test or script without the variable makes no choice: the window as the game makes it.
        if let Some(on) = choice.borderless {
            engine_platform::d3d9real::want_borderless(on);
        }
        // The frame-rate counter from the start (`fixes::Choice::show_frame_rate`: `NV_SHOW_FPS`; else,
        // in a launcher's play run, Fallout.ini's `[nv-rs Display] bShowFrameRate`; off by default).
        // F11 in the game shows or hides it either way.
        engine_platform::d3d9real::want_frame_rate(choice.show_frame_rate);
        // Who draws (`fixes::Choice::renderer`: in a launcher's play run, Fallout.ini's
        // `[nv-rs Display] sRenderer`, Vulkan by default); `NV_D3D9`, when it names a backend,
        // decides instead. A test or script without `NV_D3D9` makes no choice: nothing draws.
        if let Some(renderer) = choice.renderer {
            use engine_platform::d3d9real::{want_backend, Backends};
            want_backend(match renderer {
                fixes::Renderer::Vulkan => Backends::Wgpu,
                fixes::Renderer::D3d9 => Backends::Real,
            });
        }
        // En Horizon no hay Play.exe ni `NV_SETTINGS`, y `nvhost` no pone `NV_D3D9`: sin elección
        // el run creía no dibujar (`d3d9real::wanted()` falso), así que la tabla de la máquina
        // salía sin monitores (sólo `d3d9-card.tsv`) y el hilo del main moría en el primer
        // `IDirect3D9::GetAdapterModeCount` (`engine-platform/src/d3d9.rs:366`). La consola dibuja
        // con deko3d: wgpu, el único backend que el port tiene allí.
        #[cfg(target_os = "horizon")]
        if choice.renderer.is_none() && std::env::var_os("NV_D3D9").is_none() {
            engine_platform::d3d9real::want_backend(engine_platform::d3d9real::Backends::Wgpu);
            start_mark(
                "[start] 8g.1 renderer de la consola: wgpu (deko3d), sin NV_D3D9 y sin Play.exe",
            );
        }
        // Horizon: al crear el `IDirect3D9` del juego (`d3d9real`'s `direct3d_created`) se pregunta
        // `d3d9_wgpu::hardware_adapter()`, que arma una `wgpu::Instance` normal y en la consola hace
        // panic (`wgpu`'s `instance.rs:65`: ningún backend para el target). Con
        // `NV_WGPU_BACKEND=software` esa función contesta antes de tocar wgpu; el device de la
        // consola no la lee (`Device::new` usa `wgpu_deko3d::instance()` y su propia lista de APIs).
        #[cfg(target_os = "horizon")]
        std::env::set_var("NV_WGPU_BACKEND", "software");
        // From here the run's renderer is chosen: the display part of the machine table may be
        // made ([`display_table_text`] refuses before).
        RENDERER_CHOSEN.store(true, std::sync::atomic::Ordering::Relaxed);
        // The new lighting ([`want_new_lighting`]): set now the renderer is chosen.
        want_new_lighting(&mut engine, choice, engine_platform::d3d9real::backends());
        // The world's still lit objects drawn from kept records (`engine_core::draw_items`, off by default):
        // set before the game makes its device, whose backend is then made for them.
        engine_core::draw_items::set_mode(choice.draw_items);
        if choice.draw_items != engine_core::draw_items::Mode::Off {
            eprintln!(
                "nv-rs: the world's still lit objects drawn from kept records: {:?} (sDrawItems, NV_DRAW_ITEMS)",
                choice.draw_items
            );
        }
        start_mark("[start] 8g backend y opciones de d3d9 elegidos");
        // `NV_SOUND=out`: the game's sound on the player's default device, from when the game
        // makes its DirectSound device on; `NV_SOUND_RECORD=FILE.wav` also records what goes
        // to the device, with a log of what started when (`FILE.log`). Off by default.
        // `NV_SOUND=device` keeps the device's pace instead of the game's clock.
        // A window that is never shown (`NV_D3D9_HIDDEN=1`) is always a test run's: its sound
        // never reaches the speakers ([`sound_choice`]).
        let record = std::env::var_os("NV_SOUND_RECORD").map(std::path::PathBuf::from);
        match sound_choice(
            std::env::var("NV_SOUND").ok().as_deref(),
            record.is_some(),
            std::env::var("NV_D3D9_HIDDEN").ok().as_deref() == Some("1"),
        ) {
            SoundChoice::None => {}
            SoundChoice::Off => eprintln!("sound off: the window is hidden"),
            SoundChoice::Out {
                device_paced,
                muted,
            } => {
                if muted {
                    eprintln!(
                        "sound off: the window is hidden (NV_SOUND_RECORD records the mix; the speakers get silence)"
                    );
                    engine_platform::sound_out::mute_device();
                }
                // La consola: audout toca a su ritmo fijo (48 kHz) y el reloj del juego se adelanta
                // a saltos cuando un frame tarda (`Sleep`), así que seguirlo tira trozos de sonido
                // (`Pace`, más de 100 ms de desfase) y se oye cortado: en el Switch manda el reloj
                // del dispositivo.
                #[cfg(target_os = "horizon")]
                let device_paced = true;
                engine_platform::dsound::want_output(&mut engine, record, device_paced);
            }
        }
        start_mark("[start] 8h sonido elegido");
        // El sonido de la consola: libnx `audout` (48 kHz, dos canales, 16 bits), abierto acá y no
        // en el primer sonido del juego; la marca lo dice, para que `start.txt` distinga «no abrió»
        // de «el juego no pidió sonido».
        #[cfg(target_os = "horizon")]
        {
            if engine_platform::sound_out::audout::start_device() {
                start_mark("[start] 8h.1 audout iniciado");
            } else {
                start_mark("[start] 8h.1 audout no arrancó");
            }
        }
        let mut movement = player_move::PlayerMovement::default();
        // Diagnostics: with `NV_MOVE_PROBE` set, start-up's `__mtinit` and `NiInit` are probe
        // runs too (they go on past misses with zero results and record them all).
        movement.probe = std::env::var_os("NV_MOVE_PROBE").is_some();
        // Real threads (play's default, `fixes::PLAY_THREADS`; `NV_THREADS=real`): the game's
        // threads run side by side from the C runtime's start-up on, as on Windows (the game
        // makes one before `main`), each on its own core (`engine::real_threads`); a diagnostic
        // keeps them stepped. Only with the game's own `main`.
        if engine.kernel.threads.scheme.real && engine.is_translated(WIN_MAIN) {
            // The movement's per-stage diagnostics go on the main thread's engine only, after
            // this: they need stepped threads, as the engine's own do.
            let stepped_only = [
                "NV_MOVE_TRACE",
                "NV_MOVE_CALL_PROFILE",
                "NV_MOVE_CALL_BUDGET",
            ]
            .into_iter()
            .find(|v| std::env::var_os(v).is_some());
            match stepped_only {
                Some(v) => {
                    eprintln!("NV_THREADS=real: {v} needs stepped threads (they run stepped)")
                }
                None => match engine::real_threads::start(&mut engine) {
                    Ok(()) => {
                        eprintln!("threads: real (NV_THREADS=stepped runs them one at a time)")
                    }
                    Err(why) => eprintln!("{why}"),
                },
            }
        }
        // Either way the log says how the threads run (an F12 report carries it).
        if engine.real.is_none() {
            eprintln!("threads: stepped (NV_THREADS=real runs them side by side)");
        }
        start_mark("[start] 8i hilos del juego: esquema aplicado");
        zero_bss(&mut engine);
        start_crt_heap(&mut engine, &mut movement);
        start_mark("[start] 8j CRT heap");
        start_crt_threads(&mut engine, &mut movement);
        start_mark("[start] 8k CRT threads");
        start_crt_io(&mut engine, &mut movement);
        start_mark("[start] 8l CRT io");
        // The machine table before the C initializers: `__get_sse2_info` (`00ed1927`, from
        // the initializer `00ed454f`) asks the processor, which the table answers.
        load_adapter_table(&mut engine, data)?;
        start_cinit_float(&mut engine, &mut movement);
        start_mark("[start] 8m tabla de adaptador y cinit float");
        let static_init = static_init_stepwise(&mut engine, &STAND_INS);
        start_mark("[start] 8n inicializadores estáticos");
        // A skipped initializer leaves its global (a setting among them) unbuilt, silently
        // null for the code that reads it later: a strict run names each one on stderr.
        if !movement.probe {
            for line in static_init.skip_lines(&engine::static_init::table()) {
                eprintln!("static initializer skipped: {line}");
            }
        }
        start_mark("[start] 8o main del juego (o NiInit)");
        let ni_init = if engine.is_translated(WIN_MAIN) {
            // The game's own `main` (`WinMain`, after the CRT start-up above) as its main
            // thread: `NiInit`, the INI files, the window, `Main`, the renderer, the scene
            // graph, the world, then its message loop, one frame per `Host::main_frame`.
            movement.start_main(&mut engine);
            None
        } else {
            let ni_init = start_ni(&mut engine, &mut movement);
            // `main` after `NiInit`: `Main::Main`, the renderer (its FPU side here), the scene
            // graph and `InitTES`'s `TES` (the movement's start-up stages).
            movement.start_up(&mut engine, start_renderer_fpu);
            ni_init
        };
        start_mark("[start] 8p NiInit, renderer, escena y TES");
        // `TES::TES` makes the save/load game singleton (`011ddf38`); when it stopped before
        // that, the host makes it as before ([`start_game_objects`]), for the forms.
        if engine.mem.u32(SAVE_LOAD_GAME) == 0 {
            start_game_objects(&mut engine);
        }
        start_mark("[start] 8q Host listo: vuelve host::start");
        Ok(Host {
            engine,
            exe,
            static_init,
            movement,
            ni_init,
            at_main_end: None,
        })
    }

    /// The start-up diagnostic line.
    pub fn describe(&self) -> String {
        format!(
            "Game code: {} (1.4.0.525), {} translated functions; static initializers: \
             {} run from the table, {} by address, {} by platform code, {} skipped \
             (not translated yet); NiInit: {}.",
            self.exe.display(),
            self.engine.translated_count(),
            self.static_init.rows,
            self.static_init.translated,
            self.static_init.platform,
            self.static_init.skipped(),
            match &self.ni_init {
                None => "ran".to_string(),
                Some(why) => format!("not run ({why})"),
            }
        )
    }
}

/// `NV_REPEATABLE=FRAMES` (a test mode, never play; docs/PLAYTESTING.md): a run that two runs of
/// the same exe with the same settings and scripted input repeat exactly, down to the bytes of
/// `NV_D3D9_RECORD`, ending after FRAMES of main's frames ([`Host::repeatable_end`]). `None`
/// when unset or empty; a value that is not a positive number stops the start.
pub fn repeatable_frames() -> Result<Option<u64>, String> {
    match std::env::var("NV_REPEATABLE") {
        Ok(v) if !v.trim().is_empty() => match v.trim().parse::<u64>() {
            Ok(n) if n > 0 => Ok(Some(n)),
            _ => Err(format!(
                "NV_REPEATABLE={v}: give the number of main frames the run lasts"
            )),
        },
        _ => Ok(None),
    }
}

impl Host {
    /// `NV_REPEATABLE=FRAMES`: true once main's FRAMES frames have run; the Direct3D 9 record
    /// (`NV_D3D9_RECORD`) and the sound's (`NV_SOUND_RECORD`) are written out first, so the
    /// caller can end the process.
    pub fn repeatable_end(&mut self) -> bool {
        static FRAMES: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
        let Some(frames) = *FRAMES.get_or_init(|| repeatable_frames().ok().flatten()) else {
            return false;
        };
        if self.movement.main_frames < frames {
            return false;
        }
        self.join();
        engine_platform::d3d9real::finish_recording(&mut self.engine);
        // The sound's recording too (`NV_SOUND_RECORD`): its WAV headers name every frame.
        engine_platform::dsound::finish_recording(&mut self.engine);
        // The saves the run wrote, all on disk before the process ends (`NV_SAVE_OUT`).
        save_out::finish(&self.engine);
        if let Some(line) = engine::typed::dual_line(&self.engine) {
            eprintln!("{line}");
        }
        eprintln!("NV_REPEATABLE: {frames} main frames run; the run ends");
        true
    }
}


/// nv-rs-deko3d, bloque 110: una línea de la consola del juego, compilada bajo el nombre "Console"
/// en un script temporal y corrida una vez (como el `Console "texto"` de JIP); si compiló.
pub fn ejecutar_linea_de_consola(engine: &mut Engine, texto: &str) -> bool {
    // Bloque 154: primero con el compilador de la consola del juego (`Script::CompileAndRun` con el
    // compilador 1, como la consola de verdad: `coc`, `tgm`, `tcl`... compilan ahí y no como script);
    // si no compila, como script temporal (lo que hacía el 110, que acepta los editor IDs de las
    // funciones de script).
    // Bloque 155: `CompileAndRun` devuelve falso aunque el comando corra (`coc` cargó la celda en
    // la corrida del 154), y correrlo otra vez como script deshacía `tgm`/`tcl` (dos cambios). Con
    // la consola del juego hecha, el comando corre una sola vez ahí; el script sólo si no hay consola.
    let mut linea = texto.as_bytes().to_vec();
    linea.push(0);
    let consola = engine.call(0x0071_b160, &engine_core::args![1u32]).u32();
    if consola != 0 {
        nvse::compile_script::run_script_line2(engine, &linea, 0, false);
        return true;
    }
    jip::script_runner::run_script_source(engine, texto.as_bytes(), b"Console", false)
}

/// Bloque 140: los comandos pendientes y lo que dieron (texto, compiló), para el hilo del host.
static CONSOLA_PENDIENTES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static CONSOLA_HECHOS: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());

/// Bloque 140: programa `texto` para que corra en el hilo principal del juego, en la próxima vuelta
/// de su bucle (dentro del tick de NVSE), no en el hilo que llama.
pub fn programar_linea_de_consola(texto: &str) {
    let _ = nvse::tick::GANCHO_HOST.set(correr_pendientes);
    CONSOLA_PENDIENTES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(texto.to_string());
}

/// Bloque 140: lo que corrió desde la última llamada (texto, si compiló).
pub fn lineas_de_consola_hechas() -> Vec<(String, bool)> {
    std::mem::take(&mut *CONSOLA_HECHOS.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// b231: una opción del INI cambiada en vivo: el nombre que el motor le da y el valor en 32 bits (un `bool` ocupa un byte).
#[derive(Clone, Copy, Debug)]
pub struct Ajuste {
    pub nombre: &'static str,
    pub valor: u32,
}

static AJUSTES_PENDIENTES: std::sync::Mutex<Vec<Ajuste>> = std::sync::Mutex::new(Vec::new());
static AJUSTES_HECHOS: std::sync::Mutex<Vec<(&'static str, bool)>> = std::sync::Mutex::new(Vec::new());

/// Dónde vive cada opción que se puede cambiar en vivo (el objeto `Setting`: valor en +4, nombre en +8).
const AJUSTES: [(&str, u32); 5] = [
    ("fLODFadeOutMultItems:LOD", 0x011c_3d0c),
    ("fLODFadeOutMultActors:LOD", 0x011c_3ec0),
    ("fLODFadeOutMultObjects:LOD", 0x011c_3d78),
    ("iMaxDecalsPerFrame:Display", 0x011c_5890),
    ("bTaskletActorSceneGraphUpdates:General", 0x011f_1260),
];

/// Programa `ajuste` para el hilo principal del juego, como [`programar_linea_de_consola`].
pub fn programar_ajuste(ajuste: Ajuste) {
    let _ = nvse::tick::GANCHO_HOST.set(correr_pendientes);
    AJUSTES_PENDIENTES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(ajuste);
}

/// Las aplicadas desde la última llamada (nombre, si se pudo).
pub fn ajustes_hechos() -> Vec<(&'static str, bool)> {
    std::mem::take(&mut *AJUSTES_HECHOS.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// Escribe el valor sólo si en esa dirección está la opción de ese nombre.
fn aplicar_ajuste(engine: &mut Engine, ajuste: Ajuste) -> bool {
    let Some(&(_, dir)) = AJUSTES.iter().find(|(nombre, _)| *nombre == ajuste.nombre) else {
        return false;
    };
    let nombre = engine.mem.u32(dir + 8);
    if nombre == 0 || !engine.mem.cstr(nombre).eq_ignore_ascii_case(ajuste.nombre.as_bytes()) {
        return false;
    }
    if ajuste.nombre.starts_with('b') {
        engine.mem.set_u8(dir + 4, u8::from(ajuste.valor != 0));
    } else {
        engine.mem.set_u32(dir + 4, ajuste.valor);
    }
    true
}

fn correr_ajustes(engine: &mut Engine) {
    let lote = std::mem::take(&mut *AJUSTES_PENDIENTES.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    let mut distancias = false;
    for ajuste in lote {
        let ok = aplicar_ajuste(engine, ajuste);
        distancias |= ok && ajuste.nombre.starts_with("fLODFadeOutMult");
        AJUSTES_HECHOS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((ajuste.nombre, ok));
    }
    if distancias {
        // `004506b0`: la tabla de distancias que el juego usa, desde las tres opciones (la misma tabla que su menú).
        engine.call(0x0045_06b0, &engine_core::args![]);
    }
}

fn correr_pendientes(engine: &mut Engine) {
    correr_ajustes(engine);
    let lote = {
        let mut p = CONSOLA_PENDIENTES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if p.is_empty() {
            return;
        }
        std::mem::take(&mut *p)
    };
    for c in lote {
        let ok = ejecutar_linea_de_consola(engine, &c);
        CONSOLA_HECHOS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((c, ok));
    }
}

/// Una marca del arranque, para ver hasta dónde llega en la consola: al archivo en la SD, y a
/// stderr donde hay stderr (el equipo, los tests).
pub(crate) fn start_mark(line: &str) {
    #[cfg(target_os = "horizon")]
    {
        use std::io::Write;
        // Sin `create_dir_all`: el directorio ya existe (lo hace `log` al arrancar) y un `mkdir`
        // por marca, desde varios hilos, se cruzaba con el registro de dispositivos de newlib.
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("sdmc:/switch/nv-rs-switch/start.txt")
        {
            // Bloque 105: con los segundos desde el arranque.
            let _ = writeln!(f, "[+{:.1} s] {line}", engine_core::reloj_de_arranque());
            // Volcado en el acto: el proceso puede morir en el subpaso siguiente.
            let _ = f.flush();
        }
    }
    #[cfg(not(target_os = "horizon"))]
    eprintln!("{line}");
}

/// Redirige `stderr` (el descriptor 2) a `sdmc:/switch/nv-rs-switch/stderr.txt`: un NRO lanzado
/// desde el hbmenu no tiene stdout ni stderr, y con eso se pierde lo que la capa de plataforma
/// dice de por qué no salió un device, una superficie o un `Present`. Se llama al principio del
/// run: lo escrito antes no llega al archivo.
#[cfg(target_os = "horizon")]
fn capture_stderr_to_sd() {
    // Sin `create_dir_all`: el directorio ya está en la SD (y `mkdir` en newlib cae si la lista de
    // dispositivos cambia en ese instante).
    // El encabezado, con un archivo que se abre y se cierra: en fsdev el directorio no toma tamaño
    // ni fecha mientras el archivo sigue abierto, y una corrida que deja el descriptor 2 abierto
    // toda la vida mostraba un `stderr.txt` de 0 bytes y mtime 0 que no se podía ni leer.
    // Sin truncar: fsdev sólo publica el archivo al cerrarlo, así que se abre y se cierra (y así
    // se puede leer con el juego en marcha si algo lo cierra), pero lo que dejó un arranque
    // anterior sigue ahí: cerrar y relanzar varias veces seguidas no borra la corrida que importa.
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("sdmc:/switch/nv-rs-switch/stderr.txt")
    {
        use std::io::Write;
        let _ = writeln!(file, "--- arranque del host ---");
    }
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("sdmc:/switch/nv-rs-switch/stderr.txt")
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
        // SAFETY: `dup2` sobre el descriptor 2 del propio proceso; después el descriptor propio se
        // cierra y el 2 sigue con el mismo archivo abierto.
        unsafe {
            dup2(fd, 2);
        }
        drop(file);
    }
}

/// Fuerza a la SD lo que se escribió por `stderr`: fsdev puede tenerlo en su caché hasta que
/// alguien sincroniza. Se llama donde el host ya escribe sus marcas.
#[cfg(target_os = "horizon")]
pub(crate) fn flush_stderr() {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn fsync(fd: i32) -> i32;
        }
        // SAFETY: sincroniza el descriptor 2, abierto por [`capture_stderr_to_sd`].
        unsafe {
            fsync(2);
        }
    }
}

/// Un panic, al mismo archivo del arranque: en la consola stderr no llega a la SD, y un panic
/// deja el proceso (o su hilo) sin decir por qué. Macro y no función porque el tipo que describe
/// el panic cambió de nombre entre versiones de Rust.
pub(crate) static PANICS_SEEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

macro_rules! panic_mark {
    ($info:expr) => {{
        // Un panic por frame repetiría la línea hasta llenar la SD: se anotan los primeros.
        if $crate::PANICS_SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 400 {
            let info = $info;
            let msg = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "(mensaje no textual)".to_string());
            let at = match info.location() {
                Some(l) => format!("{}:{}", l.file(), l.line()),
                None => "?".to_string(),
            };
            let thread = std::thread::current();
            $crate::start_mark(&format!(
                "[panic] {} en {}: {}",
                thread.name().unwrap_or("(sin nombre)"),
                at,
                msg
            ));
        }
    }};
}
pub(crate) use panic_mark;

/// Que todo panic deje esa marca. Se instala antes que cualquier otro hook, y los que el motor
/// pone después lo encadenan (`player_move::quiet_game_panics`): sin esto, un panic en la consola
/// termina el proceso con un `User Break` de Atmosphere y nada más.
fn install_panic_mark() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            panic_mark!(info);
            before(info);
        }));
    });
}

/// La memoria del proceso según libnx (la consola): usada y total, en bytes.
#[cfg(target_os = "horizon")]
fn host_memory() -> Option<(u64, u64)> {
    // libnx's kernel/svc.h: `svcGetSystemInfo(out, InfoType, handle, id)`, with
    // `InfoType_TotalMemorySize` 6 and `InfoType_UsedMemorySize` 7. The handle is not used.
    unsafe extern "C" {
        fn svcGetSystemInfo(out: *mut u64, which: u64, handle: u32, id: u64) -> u32;
    }
    let mut used = 0u64;
    let mut total = 0u64;
    let used_ok = unsafe { svcGetSystemInfo(&mut used, 7, 0, 0) } == 0;
    let total_ok = unsafe { svcGetSystemInfo(&mut total, 6, 0, 0) } == 0;
    (used_ok && total_ok).then_some((used, total))
}

/// Lo que dice `[start] 8a`: los números de libnx en la consola, `n/a` en el equipo.
fn memory_line() -> String {
    #[cfg(target_os = "horizon")]
    {
        match host_memory() {
            Some((used, total)) => format!(
                "usada {} MiB de {} MiB (libre {} MiB)",
                used >> 20,
                total >> 20,
                total.saturating_sub(used) >> 20
            ),
            None => "libnx no la informa".to_string(),
        }
    }
    #[cfg(not(target_os = "horizon"))]
    {
        "n/a en el equipo".to_string()
    }
}

/// El arranque de los inicializadores estáticos, uno por uno. En la consola el proceso puede
/// terminar en silencio dentro de uno de ellos: el que lo paró queda dicho por la marca
/// `[start] 8m parado` (índice y dirección), y no hay una línea por inicializador en la SD (17.736
/// aperturas, escrituras y sincronizaciones eran casi todo el arranque: 2,5 minutos). Repite lo que hace
/// [`engine::static_init::run`] —las dos tablas, las filas de la tabla, las traducciones a mano,
/// los sustitutos de plataforma y los saltos—, porque su recorrido no deja ver el paso.
fn static_init_stepwise(
    e: &mut Engine,
    stand_ins: &[engine::static_init::StandIn],
) -> engine::static_init::Report {
    use engine::static_init::{entries, skips, C_TABLE, CPP_TABLE, Report, Skip};
    let rows = engine::static_init::table();
    // Lo que la corrida va a saltar, resuelto antes como `skips` lo resuelve: entrada → callee
    // abierto, o `None` cuando la entrada misma no está traducida.
    let mut skipped: std::collections::HashMap<u32, Option<u32>> = std::collections::HashMap::new();
    for skip in skips(e, &rows, stand_ins) {
        match skip {
            Skip::Open(at) => {
                skipped.insert(at, None);
            }
            Skip::Callee(at, callee) => {
                skipped.insert(at, Some(callee));
            }
        }
    }
    let mut report = Report::default();
    let mut index = 0usize;
    // Como `run`: el gancho de pánico se calla mientras corren los inicializadores (un fallo en
    // una función no traducida se anota en el informe) y se devuelve después.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut c_failed = false;
    for entry in entries(e, C_TABLE) {
        if let Some(answer) =
            static_init_entry(e, &rows, &skipped, stand_ins, entry, &mut report, &mut index)
        {
            if answer != 0 {
                // `_initterm_e`: una respuesta distinta de cero para el arranque.
                report.c_failed = Some((entry, answer));
                c_failed = true;
                break;
            }
        }
    }
    if !c_failed {
        for entry in entries(e, CPP_TABLE) {
            static_init_entry(e, &rows, &skipped, stand_ins, entry, &mut report, &mut index);
        }
    }
    std::panic::set_hook(hook);
    start_mark(&format!(
        "[start] 8m fin: {index} inicializadores ejecutados ({} de la tabla, {} por direccion, {} de plataforma), {} saltados",
        report.rows,
        report.translated,
        report.platform,
        report.skipped()
    ));
    report
}

/// Una entrada de una tabla de inicializadores, con su marca en el log antes de ejecutarla: la
/// misma carrera que `static_init::run_entry` hace sobre una entrada.
fn static_init_entry(
    e: &mut Engine,
    rows: &std::collections::HashMap<u32, engine::static_init::Row>,
    skipped: &std::collections::HashMap<u32, Option<u32>>,
    stand_ins: &[engine::static_init::StandIn],
    entry: u32,
    report: &mut engine::static_init::Report,
    index: &mut usize,
) -> Option<u32> {
    use engine::static_init::Row;
    if let Some(callee) = skipped.get(&entry) {
        match *callee {
            None => report.open.push(entry),
            Some(callee) => report.callee_open.push((entry, callee)),
        }
        return None;
    }
    /// Lo que corre una entrada.
    #[derive(Clone, Copy)]
    enum Work<'a> {
        Stand(fn(&mut Engine)),
        Row(&'a Row),
        Address,
    }
    let work = if let Some((_, f)) = stand_ins.iter().find(|(at, _)| *at == entry) {
        Work::Stand(*f)
    } else if let Some(row) = rows.get(&entry) {
        Work::Row(row)
    } else {
        Work::Address
    };
    *index += 1;
    // Sin una marca por inicializador: cada una abría, escribía y sincronizaba `start.txt` en la
    // SD, y 17.736 de ellas se llevaban casi todo el arranque (2,5 minutos). El inicializador que
    // para el proceso queda dicho por la marca `8m parado`, que se escribe sólo cuando falla.
    let mark = e.guest_stack_mark();
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match work {
        Work::Stand(f) => {
            f(e);
            Some(0)
        }
        Work::Row(Row::Reg { function, global }) => {
            engine::static_init::run_reg(e, *function, *global);
            Some(0)
        }
        Work::Row(Row::Object {
            constructor,
            this,
            destructor,
            args,
        }) => {
            engine::static_init::run_object(e, *constructor, *this, *destructor, args);
            Some(0)
        }
        Work::Row(Row::Const(ops)) => {
            engine::static_init::run_const(e, ops);
            Some(0)
        }
        Work::Address => Some(e.call(entry, &[]).u32()),
    }));
    match out {
        Ok(answer) => {
            match work {
                Work::Stand(_) => report.platform += 1,
                Work::Row(_) => report.rows += 1,
                Work::Address => report.translated += 1,
            }
            answer
        }
        Err(payload) => {
            // La pila del huésped vuelve a donde estaba: el siguiente inicializador corre en ella.
            e.guest_stack_restore(mark);
            let text = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let text = text.lines().next().unwrap_or("").to_string();
            start_mark(&format!(
                "[start] 8m parado en el inicializador {index} (0x{entry:08x}): {text}"
            ));
            report.stopped.push((entry, text));
            None
        }
    }
}
/// The process status `nv-viewer` ends with for [`not_provided_here`]'s stop (sysexits'
/// EX_UNAVAILABLE): the game was found but does not run on this system yet. Expected in the
/// Linux and macOS previews, so play.sh says it needs no report (`NOT_PROVIDED_STATUS` there).
pub const NOT_PROVIDED_STATUS: i32 = 69;

/// The process status for an error of [`Host::start_with`] or [`check_installation`]:
/// [`NOT_PROVIDED_STATUS`] for the stop off Windows (any [`not_provided_on`] refusal: a processor
/// other than x86-64 and Apple silicon, ARM Linux included), 1 for any other.
pub fn error_status(err: &str) -> i32 {
    if err.starts_with(REFUSAL_START) {
        NOT_PROVIDED_STATUS
    } else {
        1
    }
}

/// How every refusal of [`not_provided_on`] begins (and nothing else the start says).
const REFUSAL_START: &str = "nv-rs does not run the game on this system yet: ";

/// The line a Linux start and `--check` say where the start is not refused: what this build is
/// and is not (review of #687).
#[cfg_attr(windows, allow(dead_code))]
const FIRST_STARTS: &str = "nv-rs on this system: built and unit-tested here, but never started \
     with the game's files before. Known to be missing: sounds at rates other than the sound \
     device's are not heard until the game first changes a sound's pitch, pop-up warnings are log \
     lines, a mod's loose HLSL shaders stop the game. Please report any stop with this log.";

/// What a start off Windows says it is: [`FIRST_STARTS`], and on a processor other than x86-64
/// (Apple silicon) that the game's maths there differs from a PC's in the last bits
/// (`engine_core::x87` software path, the quick estimates of `engine_core::estimate`).
#[cfg_attr(windows, allow(dead_code))]
fn first_starts(x86_64: bool) -> String {
    if x86_64 {
        FIRST_STARTS.to_string()
    } else {
        format!(
            "{FIRST_STARTS} On this processor: builds and passes unit tests on Apple silicon; \
             maths differs from a PC's in the last bits in a few functions; never started with \
             the game."
        )
    }
}

/// [`Host::start_with`] and [`check_installation`] off Windows: what is still Windows-only on this
/// system, which refuses every start (and `--check`) instead of a run that would go on without it
/// and fail somewhere less clear. On Linux on x86-64 nothing known is: the game's paths and file
/// listings (`engine_platform::host_paths`), the sound on the speakers, this machine's tables
/// (`engine_platform::machine_table`, the sound's `engine_platform::dsound::fixed_table`), the code
/// pages of the game's languages (`engine_platform::code_page`) and the game's window with its
/// mouse and keyboard (winit, X11 and Wayland) are provided, so the start goes on (built and unit
/// tested there; not yet started with the game's files). Not provided there and not refused: the
/// D3DX shader compiler, which only shaders missing from the game's shader packages reach (a run
/// that reaches it stops there, naming it). macOS goes on too: its window runs on the main thread
/// (`run_on_main_thread`). On Apple silicon (aarch64 on macOS) the start goes on as well: the
/// game's x87 maths runs in software there (`engine_core::x87`, exact except the transcendentals'
/// last bits) and the quick estimates on the measured model (`engine_core::estimate`), so the maths
/// differs from a PC's in the last bits only ([`first_starts`] says so). Any other processor, and
/// ARM Linux, is refused: nothing has been built or tested for them.
#[cfg(any(not(windows), test))]
fn not_provided_here() -> Result<(), String> {
    not_provided_on(std::env::consts::ARCH, std::env::consts::OS)
}

/// The game's code page on Linux and macOS (`engine_platform::code_page`): `NV_CODE_PAGE` (1252
/// unless it names 1250 or 1251), set for the whole run and said in the log. A value that names
/// no provided page stops the start with a line saying which values are taken (the player sees
/// it where the start's errors are shown, not only in the log).
#[cfg(not(windows))]
fn choose_code_page() -> Result<(), String> {
    let page = engine_platform::code_page::chosen(std::env::var("NV_CODE_PAGE").ok().as_deref())?;
    engine_platform::code_page::set_game_page(page);
    eprintln!("code page: {page} (NV_CODE_PAGE)");
    Ok(())
}

/// Off Windows, the start's and `--check`'s stop: `exe` checked by `verify` first (a wrong
/// FalloutNV.exe is said as such, status 1), then [`not_provided_here`] (status 69).
#[cfg(not(windows))]
fn stop_off_windows(
    exe: &Path,
    verify: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    verify(exe)?;
    not_provided_here()
}

/// [`not_provided_here`]'s answer for the processor `arch` on the system `os`
/// (`std::env::consts::ARCH`, `OS`): x86-64 goes on (Linux, macOS), aarch64 on macOS only (Apple
/// silicon: built and unit-tested on CI's Mac); anything else, ARM Linux included (never built
/// or tested), is refused, naming the processor and the system.
#[cfg(any(not(windows), test))]
fn not_provided_on(arch: &str, os: &str) -> Result<(), String> {
    match (arch, os) {
        ("x86_64", _) | ("aarch64", "macos") => Ok(()),
        // Horizon: el juego arranca en la consola (nvhost).
        ("aarch64", "horizon") => Ok(()),
        (arch, os) => Err(format!(
            "{REFUSAL_START}nothing has been built or tested for this processor on this system \
             ({arch}, {os}) yet: x86-64, and Apple silicon on macOS, are"
        )),
    }
}

/// The installation's `FalloutNV.exe` beside the `Data` folder `data`
/// ([`engine::exe::installed_exe`]). Off Windows its name is matched without case by the game's
/// own path rule (`engine_platform::host_paths::stored_name`: the exact name when there, else the
/// first that differs only in case), as the finder and play.sh take a `Data` folder in any case:
/// a copy whose exe was lower-cased (`falloutnv.exe`) is found.
pub fn game_exe(data: &Path) -> PathBuf {
    let exe = engine::exe::installed_exe(data);
    #[cfg(not(windows))]
    if let (Some(name), Some(folder)) =
        (engine_platform::host_paths::stored_name(&exe), exe.parent())
    {
        return folder.join(name);
    }
    exe
}

/// What `nv-viewer --check` reports for the installation whose `Data` folder is `data`, without
/// starting anything: an error when its `FalloutNV.exe` is missing or is not 1.4.0.525
/// ([`engine::exe::verify`]), else a line for each thing that decides how the run will go.
pub fn check_installation(data: &Path) -> Result<Vec<String>, String> {
    let exe = game_exe(data);
    if !exe.is_file() {
        return Err(format!("{}: not found", exe.display()));
    }
    // Linux and macOS: the game cannot start there yet, so the check says so, after the exe was
    // found and its version checked (a wrong build is said first); `--check` then ends with
    // [`NOT_PROVIDED_STATUS`] ([`error_status`]), which play.sh says is expected.
    #[cfg(not(windows))]
    stop_off_windows(&exe, &engine::exe::verify)?;
    #[cfg(windows)]
    engine::exe::verify(&exe)?;
    // Off Windows, where the start goes on: the code page the start will take (an unsupported
    // `NV_CODE_PAGE` stops here as it stops the start) and what this build is.
    #[cfg(not(windows))]
    let elsewhere = {
        let page =
            engine_platform::code_page::chosen(std::env::var("NV_CODE_PAGE").ok().as_deref())?;
        vec![
            format!("code page: {page} (NV_CODE_PAGE)"),
            first_starts(cfg!(target_arch = "x86_64")),
        ]
    };
    #[cfg(windows)]
    let elsewhere: Vec<String> = Vec::new();
    let converter = if engine_platform::resampler::tables().is_some() {
        "found"
    } else {
        "not found"
    };
    // Asked under this program's own name: on some devices Windows answers by the name.
    let device = match engine_platform::sound_out::device_mix() {
        None => "none".to_string(),
        Some((rate, layout)) => format!(
            "{rate} Hz, {} channels, speaker mask {:#x}, {}",
            layout.channels,
            layout.mask,
            if layout.provided() {
                "provided".to_string()
            } else {
                format!(
                    "not provided: {}",
                    engine_platform::sound_out::not_provided(layout)
                )
            }
        ),
    };
    let mut lines = vec![
        format!("game: {} is 1.4.0.525", exe.display()),
        format!("sound device: {device}"),
        format!("sound converter tables: {converter}"),
    ];
    lines.extend(elsewhere);
    Ok(lines)
}

/// `main` (Xbox PDB, `0086a850`), the game's `WinMain`.
const WIN_MAIN: u32 = 0x0086_a850;

/// Where the player's Direct3D 9 adapter table is: `NV_D3D9_ADAPTER`, else
/// `%LOCALAPPDATA%\nv-rs\d3d9_adapter.tsv` (made on this machine by `scripts/d3d9-capture`;
/// it describes the player's hardware and stays local).
pub fn adapter_table_path() -> Option<PathBuf> {
    std::env::var_os("NV_D3D9_ADAPTER")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("nv-rs").join("d3d9_adapter.tsv"))
        })
}

/// The machine table's text. On Windows the file at [`adapter_table_path`], when it can be read.
#[cfg(windows)]
pub fn adapter_table_text() -> Option<String> {
    std::fs::read_to_string(adapter_table_path()?).ok()
}

/// The machine table's text. On Linux and macOS the file `NV_D3D9_ADAPTER` names when it is set
/// (a test's table), else the table of this machine (`engine_platform::machine_table`), made once
/// per run from what the system reports, with the game's Documents and AppData inside nv-rs's own
/// folder ([`own_folder`], made here when missing). What could not be answered is said in the log.
/// The display and the card are not in it: [`display_table_text`], made in the start after the
/// renderer choice, so nothing here reads that choice.
#[cfg(not(windows))]
pub fn adapter_table_text() -> Option<String> {
    if let Some(path) = std::env::var_os("NV_D3D9_ADAPTER") {
        return std::fs::read_to_string(path).ok();
    }
    static TABLE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let own = own_folder();
        if let Ok(own) = &own {
            for folder in engine_platform::machine_table::game_folders(own) {
                // En la consola `own` es `/switch/nv-rs-switch/own`, sin `sdmc:` (la tabla lo nombra
                // en `Z:`). newlib **no** rechaza una ruta sin dispositivo: `FindDevice` devuelve -1,
                // `mkdir` no lo comprueba y el proceso cae leyendo `devoptab_list[-1]`. Para el
                // sistema de archivos la carpeta va con `sdmc:`, que es la misma.
                let folder = if cfg!(target_os = "horizon") {
                    std::path::PathBuf::from(format!("sdmc:{}", folder.display()))
                } else {
                    folder
                };
                if let Err(why) = std::fs::create_dir_all(&folder) {
                    eprintln!("machine table: {}: {why}", folder.display());
                }
            }
        }
        let (table, problems) = engine_platform::machine_table::this_machine(own);
        for line in problems {
            eprintln!("{line}");
        }
        table
    });
    Some(table.clone())
}

/// nv-rs's own folder on Linux and macOS (its saves, settings and the game's Documents and
/// AppData): Linux `$XDG_DATA_HOME/nv-rs` (a full path only), else `~/.local/share/nv-rs`; macOS
/// `~/Library/Application Support/nv-rs`. The same rule as `game_folders::own_folder` (#630), which
/// takes this place when it is merged.
#[cfg(not(windows))]
pub fn own_folder() -> Result<PathBuf, String> {
    // Horizon no tiene `HOME`: se usa la carpeta de la SD. `machine_table::folder_lines` la nombra
    // en `Z:` y exige una ruta absoluta, de ahí `/switch/...` sin `sdmc:`: sin ella la tabla sale
    // sin ninguna línea `SHGetFolderPathA` y el juego muere en el primer `CSIDL_LOCAL_APPDATA`
    // (`crates/engine-platform/src/files.rs:1171`: «not captured in the adapter table»).
    if cfg!(target_os = "horizon") {
        return Ok(PathBuf::from("/switch/nv-rs-switch/own"));
    }
    let full = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = full("HOME").ok_or("HOME is not set to a full path")?;
    if cfg!(target_os = "macos") {
        return Ok(home
            .join("Library")
            .join("Application Support")
            .join("nv-rs"));
    }
    Ok(full("XDG_DATA_HOME")
        .unwrap_or_else(|| home.join(".local").join("share"))
        .join("nv-rs"))
}

/// Where the player's D3DX texture cache is: `NV_D3DX_CACHE`, else
/// `%LOCALAPPDATA%\nv-rs\d3dx-cache` (made on this machine by `scripts/d3dx-texture-capture`
/// from the player's own textures; it stays local).
pub fn texture_cache_path() -> Option<PathBuf> {
    std::env::var_os("NV_D3DX_CACHE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("nv-rs").join("d3dx-cache"))
        })
}

/// Runs what the platform layer runs before it ends the process itself (`engine_platform::on_exit`:
/// the copy-out of saves, wgpu's pipeline cache and list), for a host that ends it another way
/// (the viewer at the end of main's frames, the game's own Quit).
pub fn run_exit_hooks() {
    engine_platform::run_exit_hooks();
}

/// Ends the process with `code` once the profiler's sampler has stopped
/// (`engine_platform::end_process`): the viewer ends a run only through here, so no sample is in
/// flight when the process ends (one left the thread ending the process suspended, and the
/// process never ended, 2026-11-11).
pub fn end_process(code: i32) -> ! {
    engine_platform::end_process(code)
}

/// macOS: runs `game` (the whole program after its arguments) on a thread of its own and the
/// game's window layer on the calling thread, the program's main thread, where winit's loop must
/// run there (`engine_platform::d3d9real::run_on_main_thread`). Never returns.
#[cfg(not(windows))]
pub fn run_on_main_thread(game: Box<dyn FnOnce() + Send>) -> ! {
    engine_platform::d3d9real::run_on_main_thread(game)
}

/// Where the wgpu backend keeps the driver's compiled pipelines between runs (`d3d9-wgpu`'s
/// `cache.rs`): `NV_WGPU_CACHE`, which the launcher sets to its `userdata\machine\wgpu-cache`
/// beside the other machine files. Without it nothing is kept: no default in the player's
/// folders, and tests, scripts and agents' runs keep nothing unless they name a folder.
pub fn wgpu_cache_path() -> Option<PathBuf> {
    std::env::var_os("NV_WGPU_CACHE").map(PathBuf::from)
}

/// Gives the Direct3D 9 layer the player's adapter table ([`adapter_table_path`]) before the
/// renderer's start-up asks about the adapter. Without the file nothing is loaded: the first
/// Direct3D 9 query stops that stage and its message says how to capture the table.
/// Off Windows the table is this machine's part ([`adapter_table_text`]) and, after it, the display
/// and card part ([`display_table_text`]), made here: after the run's renderer choice. A card the
/// game cannot draw on refuses the start (the error). In a play run off Windows the first start's
/// profile files are prepared here too, from the whole table ([`first_profile::first_start`]: no
/// Play.exe there), before the game reads them.
#[cfg_attr(windows, allow(unused_variables))]
fn load_adapter_table(e: &mut Engine, data: &Path) -> Result<(), String> {
    if let Some(text) = adapter_table_text() {
        #[cfg(not(windows))]
        let text = match display_table_text()? {
            Some(display) => {
                let text = text + &display;
                if fixes::is_play_run(|name| std::env::var(name).ok()) {
                    if let (Some(documents), Some(game)) =
                        (first_profile::documents_from_table(&text)?, data.parent())
                    {
                        first_profile::first_start(&documents, game, &text)?;
                    }
                }
                text
            }
            None => text,
        };
        engine_platform::d3d9::load_adapter_table(e, &text);
    }
    if let Some(dir) = texture_cache_path() {
        engine_platform::d3dx::set_texture_cache(e, dir);
    }
    Ok(())
}

/// Set once the start has made the run's renderer choice ([`Host::start_with`]): the display part
/// of the machine table asks whether the run draws, which that choice fixes for the whole run, so
/// it must not be made before (review of #681: the settings' reading once made it first).
static RENDERER_CHOSEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// [`display_table_text`]'s guard: an error, never a silent "draws nothing", when the renderer has
/// not been chosen yet.
#[cfg_attr(windows, allow(dead_code))]
fn renderer_chosen_first(chosen: bool) -> Result<(), String> {
    if chosen {
        Ok(())
    } else {
        Err(
            "nv-rs: the machine table's display part was asked for before the run chose its \
             renderer (a start-up order fault in the port)"
                .into(),
        )
    }
}

/// The display and card part of the machine table on Linux and macOS
/// (`engine_platform::machine_table::this_display`), for a run that draws (the renderer chosen by
/// now: `NV_D3D9`, or the run's choice made in [`Host::start_with`] before this): `None` with a
/// test's table (`NV_D3D9_ADAPTER`), which has its own. What could not be answered is said in the
/// log, including when the renderer must decode DXT textures on upload.
#[cfg(not(windows))]
pub fn display_table_text() -> Result<Option<String>, String> {
    renderer_chosen_first(RENDERER_CHOSEN.load(std::sync::atomic::Ordering::Relaxed))?;
    if std::env::var_os("NV_D3D9_ADAPTER").is_some() {
        return Ok(None);
    }
    // Horizon: `this_display(true)` pregunta a wgpu (`d3d9-wgpu`'s `card_facts`), y en la consola
    // eso arma una `wgpu::Instance` normal, que hace panic (`wgpu`'s `instance.rs:65`: «No wgpu
    // backend feature that is implemented for the target platform was enabled»). La parte de la
    // consola se arma aquí abajo, sin wgpu.
    #[cfg(target_os = "horizon")]
    let (text, problems) = horizon_display();
    #[cfg(not(target_os = "horizon"))]
    let (text, problems) =
        engine_platform::machine_table::this_display(engine_platform::d3d9real::wanted());
    for line in problems {
        eprintln!("{line}");
    }
    Ok(Some(text))
}

/// El nombre de la GPU de la consola, en su tarjeta y en sus monitores.
#[cfg(target_os = "horizon")]
const CARD_NAME: &str = "NVIDIA Tegra X1 GPU";

/// La tarjeta de la consola: la GPU de Tegra X1 (Maxwell), la que deko3d dibuja. `d3d9-wgpu`'s
/// `card_facts` no la enumera en Horizon, así que `display_part` sólo pondría los `GetDeviceCaps`
/// de `data/machine/d3d9-card.tsv`, sin ninguna línea `GetAdapterIdentifier` — la primera que
/// pide el renderer (`crates/engine-platform/src/d3d9.rs:366`).
#[cfg(target_os = "horizon")]
fn horizon_card() -> engine_platform::machine_table::Card {
    engine_platform::machine_table::Card {
        name: CARD_NAME.to_string(),
        vendor: 0x10de,
        device: 0x0f00,
        driver: "deko3d".to_string(),
        driver_info: "Nintendo Switch".to_string(),
        // Maxwell: 4x de muestras como máximo, y DXT sí (deko3d da `TEXTURE_COMPRESSION_BC`).
        sample_counts: vec![1, 2, 4],
        bc: true,
        float32_blendable: false,
    }
}

/// La parte de la tabla que la consola no puede preguntarle a wgpu: `this_display(false)` (los
/// `GetDeviceCaps`, chequeos y `Check*` de `data/machine/d3d9-card.tsv`) y, a mano, los monitores
/// (`GetSystemMetrics`, `GetAdapterDisplayMode`, un `GetAdapterModeCount` por formato de
/// `MODE_FORMATS` y `EnumAdapterModes`, desde la pantalla de 1280x720 a 60 Hz) y la tarjeta.
#[cfg(target_os = "horizon")]
fn horizon_display() -> (String, Vec<String>) {
    let (mut text, mut problems) = engine_platform::machine_table::this_display(false);
    let monitors = engine_platform::d3d9real::monitors();
    let count = match &monitors {
        Ok(list) => {
            match engine_platform::machine_table::display::display_lines(list, CARD_NAME) {
                Ok(lines) => text.push_str(&lines),
                Err(why) => problems.push(format!("machine table: no display: {why}")),
            }
            list.len()
        }
        Err(why) => {
            problems.push(format!("machine table: no display: {why}"));
            0
        }
    };
    let card = horizon_card();
    text.push_str(&engine_platform::machine_table::display::card_lines(&card));
    start_mark(&format!(
        "[start] 8m.0 tabla de la consola: {count} monitores, tarjeta {CARD_NAME} (deko3d), \
         GetAdapterIdentifier con flags 0 y 2",
    ));
    // La tabla entera a la SD y un resumen de sus claves en `start.txt`: con eso se ve sin otra
    // corrida qué consultas contesta el juego y cuál falta (cada «not captured» nombra una clave).
    let mut keys: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for line in text.lines() {
        *keys.entry(line.split('\t').next().unwrap_or("")).or_default() += 1;
    }
    let summary: Vec<String> = keys.iter().map(|(k, n)| format!("{k}={n}")).collect();
    // Sin `create_dir_all`: un `mkdir` en newlib no comprueba el índice de dispositivo y cae si
    // fsdev cambia su lista justo en ese momento; el directorio ya existe.
    let written = std::fs::write("sdmc:/switch/nv-rs-switch/table.txt", &text).is_ok();
    start_mark(&format!(
        "[start] 8m.0a tabla de {} bytes a la SD: {written}; claves: {}",
        text.len(),
        summary.join(" ")
    ));
    (text, problems)
}

/// `NiInit` (`00aa20b0`), which `main` calls with 0 at `0086a9f8`, after the
/// static initializers and before `InitTES`: the Gamebryo libraries' start-up
/// (the allocator holder kept, `00aa3050`, NiMain's pre-init hook, every
/// registered library's init). Run through the movement's miss recorder
/// (stage `niinit`) so a stop is recorded and start-up goes on; `None` when it
/// ran to the end. Nothing of it is done twice by [`start_allocator`]: with
/// the holder at `011f6118` already made (by `00866690` in the game, by
/// [`start_allocator`] here) `NiInit` keeps it, and `00aa2020`, which both
/// call, runs twice in the game too (`00866690` and `NiInit`'s `00aa3050`).
pub fn start_ni(e: &mut Engine, movement: &mut player_move::PlayerMovement) -> Option<String> {
    const NI_INIT: u32 = 0x00aa_20b0;
    if !e.is_translated(NI_INIT) {
        return Some("00aa20b0 not translated yet".into());
    }
    movement
        .guarded(e, "niinit", |e| {
            e.call(NI_INIT, &[0]);
            Ok(())
        })
        .err()
}

/// The CRT's thread start-up `__mtinit` (`00ed1327`) where `mainCRTStartup` runs it: after the
/// heap's start-up and before `__cinit` runs the static initializers (the CRT heap is the
/// engine's, platform). Through the movement's miss recorder (stage `crt`); a stop is kept and
/// start-up goes on.
pub fn start_crt_threads(e: &mut Engine, movement: &mut player_move::PlayerMovement) {
    const MTINIT: u32 = 0x00ed_1327;
    let _ = movement.guarded(e, "crt", |e| {
        e.call(MTINIT, &[]);
        Ok(())
    });
}

/// The first step of `mainCRTStartup` (`00ecc3ca`): `_heap_init(1)` (`00eddb6a`), which
/// makes `_crtheap` (`HeapCreate`; the CRT's allocations themselves are the engine's heap,
/// platform); `__mtinitlocknum` and `_malloc` end the program while it is 0. A failure (0)
/// would end the process (`fast_error_exit(0x1c)`); here it is reported by the miss recorder
/// (stage `crt`) and start-up goes on.
pub fn start_crt_heap(e: &mut Engine, movement: &mut player_move::PlayerMovement) {
    const HEAP_INIT: u32 = 0x00ed_db6a;
    let _ = movement.guarded(e, "crt", |e| {
        if e.call(HEAP_INIT, &[1]).u32() == 0 {
            return Err("_heap_init answered 0".to_string());
        }
        Ok(())
    });
}

/// What `mainCRTStartup` runs after `__mtinit` (from `00ecc3ee`): `_RTC_Initialize`
/// (`00eddb1e`) and `_ioinit` (`00ed7e18`, the handle table the CRT's files use; its failure
/// would end the process with `_amsg_exit(0x1b)`, here it is reported by the miss recorder).
/// The command line and environment steps after them (`GetCommandLineA`,
/// `__crtGetEnvironmentStringsA`, `_setargv`, `_setenvp`) are not run yet. Through the
/// movement's miss recorder (stage `crt`); a stop is kept and start-up goes on.
pub fn start_crt_io(e: &mut Engine, movement: &mut player_move::PlayerMovement) {
    const RTC_INITIALIZE: u32 = 0x00ed_db1e;
    const IOINIT: u32 = 0x00ed_7e18;
    let _ = movement.guarded(e, "crt", |e| {
        e.call(RTC_INITIALIZE, &[]);
        let answer = e.call(IOINIT, &[]).i32();
        if answer < 0 {
            return Err(format!("_ioinit answered {answer}"));
        }
        Ok(())
    });
}

/// `_FPinit` (`010f1f1c`, in `.rdata`): the address of `_fpmath` (`00ec5f4d`) in the exe.
const FP_INIT: u32 = 0x010f_1f1c;
/// `__initp_misc_cfltcvt_tab` (`00ed248e`).
const INITP_MISC_CFLTCVT_TAB: u32 = 0x00ed_248e;

/// The head of `__cinit` (`00eccd14`), before its initializer tables, in its order:
/// `if (_FPinit != NULL && _IsNonwritableInCurrentImage(&_FPinit)) (*_FPinit)(floatflag)`,
/// then `__initp_misc_cfltcvt_tab`. `mainCRTStartup` passes `floatflag` 1 (`PUSH EBX` with
/// EBX 1 at `00ecc43e`). `_IsNonwritableInCurrentImage` (`00eddcc0`) is true in the game
/// (`_FPinit` lies in the image's read-only `.rdata`), so the call is made when the pointer
/// is set. `_fpmath` fills `_cfltcvt_tab` (`sscanf`'s `%f` goes through it), runs the
/// Pentium `FDIV` test and sets the default precision. Through the movement's miss recorder
/// (stage `crt`); a stop is kept and start-up goes on.
pub fn start_cinit_float(e: &mut Engine, movement: &mut player_move::PlayerMovement) {
    let _ = movement.guarded(e, "crt", |e| {
        let fp_init = e.mem.u32(FP_INIT);
        if fp_init != 0 {
            e.call(fp_init, &[1]);
        }
        e.call(INITP_MISC_CFLTCVT_TAB, &[]);
        Ok(())
    });
}

/// What creating the renderer's Direct3D device does to the main thread's FPU,
/// at the point `main` creates it: `0086b028` calls `0086d500`, whose `Init`
/// (`004da670`) creates the renderer at `004daa4c` (`NiDX9Renderer::Create`
/// `00e76210` → `NiDX9Renderer::Initialize` `00e72e60` → `CreateDevice`), after
/// `NiInit` (`0086a9f8`) and before `InitTES` (`0086b0e8`) and the AI threads
/// (`0086b12d`). The game's behaviour flags never hold
/// `D3DCREATE_FPU_PRESERVE` (`engine::units::platform::direct3d_device_created`),
/// so from here on the main thread runs at 24-bit precision (control word
/// `0x007F`, measured), as the player's mover and the character controller do
/// in the game; threads made later start at `0x027F`. The device itself is the
/// viewer's (platform).
pub fn start_renderer_fpu(e: &mut Engine) {
    engine::units::platform::direct3d_device_created(e, 0);
}

/// The save/load game singleton `BGSSaveLoadGame::Create` (`00847480`) stores (`011ddf38`).
const SAVE_LOAD_GAME: u32 = 0x011d_df38;

/// The objects of the game's start-up (`WinMain`) that making forms needs,
/// made by the game's own code. Today one: `BGSSaveLoadGame::Create`
/// (Xbox PDB, `00847480`), which `TES::TES` (`0044fb20`) calls: the save/load
/// game singleton at `011ddf38`, which every form constructor that records a
/// change (`TESForm` `00484b60`/`00484b90` → `BGSSaveLoadGame::AddChange`
/// `0084a690`) reads; the game makes it before it loads any form. The rest
/// of `TES::TES` doesn't run: eight of its callees aren't translated
/// (`00c44980`, `004ba280`, `00528cb0`, `00626fd0`, `0084fc70`, `00856380`,
/// `00c3da50`, `00624bf0`).
pub fn start_game_objects(e: &mut Engine) {
    e.call(0x0084_7480, &[]);
}

/// `__initstdio` (`00ecdf4a`, LIBCMT `_file.c`), la tercera entrada C que `_initterm_e` corre
/// (el motor la traduce en `units/crt/startup.rs`), con una marca por subpaso: en la consola el
/// proceso terminaba dentro de ella sin decir dónde. Hace lo mismo que la original: `_nstream`
/// (`01271a80`) a 512 cuando es 0 (20 como mínimo), `__calloc_crt(_nstream, 4)` para `__piob`
/// (`01270a70`), los 20 `_iob` (`011c1a08..011c1c88`) enlazados en él y los streams sin handle de
/// `_ioinfo` (`01270960`) a -2. Antes de leer la tabla de handles se mira que cada puntero caiga
/// en una de las dos ventanas del huésped: uno nulo o de fuera deja los 20 streams sin handle en
/// vez de desreferenciarlo.
pub fn start_initstdio(e: &mut Engine) {
    const NSTREAM: u32 = 0x0127_1a80;
    const PIOB: u32 = 0x0127_0a70;
    const PIOINFO: u32 = 0x0127_0960;
    const NHANDLE: u32 = 0x0127_094c;
    const IOB: u32 = 0x011c_1a08;
    const IOB_END: u32 = 0x011c_1c88;
    /// `__calloc_crt` (cdecl: count, size), de la misma LIBCMT.
    const CALLOC_CRT: u32 = 0x00ed_0d24;

    /// Si `len` bytes desde `a` caben en alguna de las dos ventanas del huésped.
    fn in_guest(a: u32, len: u32) -> bool {
        match a.checked_add(len) {
            Some(end) => (a < 0x4000_0000 && end <= 0x4000_0000)
                || (0x7e00_0000 <= a && end <= 0x8000_0000),
            None => false,
        }
    }

    let mut count = e.mem.u32(NSTREAM);
    start_mark(&format!("[start] 8m.3a _nstream = 0x{count:08x}"));
    // En Windows aquí vale 0 (`.bss`): 512 streams. Un valor fuera de rango es memoria sin
    // inicializar —la consola leyó 0x14fc2484 y pidió 1,41 GB—: se registra y se usa 0.
    if count != 0 && !(0x14..=0x1_0000).contains(&count) {
        start_mark(&format!(
            "[start] 8m.3a _nstream = 0x{count:08x} fuera de 0x14..=0x10000: basura, se usa 0 (512 streams)"
        ));
        count = 0;
    }
    if count == 0 {
        count = 0x200;
        e.mem.set_u32(NSTREAM, count);
    } else if (count as i32) < 0x14 {
        count = 0x14;
        e.mem.set_u32(NSTREAM, count);
    }
    start_mark(&format!("[start] 8m.3a _nstream queda en 0x{count:08x}"));

    start_mark(&format!(
        "[start] 8m.3b llamando __calloc_crt(0x{count:08x}, 4)"
    ));
    let mut table = e.call(CALLOC_CRT, &[count, 4]).u32();
    e.mem.set_u32(PIOB, table);
    start_mark(&format!("[start] 8m.3b __piob = 0x{table:08x}"));
    if table == 0 {
        // Como la original: 20 streams y, si tampoco hay memoria, la respuesta 0x1a.
        count = 0x14;
        table = e.call(CALLOC_CRT, &[count, 4]).u32();
        e.mem.set_u32(PIOB, table);
        start_mark(&format!(
            "[start] 8m.3b sin memoria para 512 streams: __piob = 0x{table:08x}"
        ));
    }
    if table == 0 {
        start_mark("[start] 8m.3b fallo: no hay __piob (la original contesta 0x1a)");
        return;
    }

    let mut stream = IOB;
    let mut offset = 0u32;
    while stream < IOB_END {
        e.mem.set_u32(table.wrapping_add(offset), stream);
        stream += 0x20;
        offset += 4;
    }
    start_mark(&format!(
        "[start] 8m.3c {} _iob enlazados en __piob (0x{offset:x} bytes)",
        offset / 4
    ));

    let block = e.mem.u32(PIOINFO);
    start_mark(&format!(
        "[start] 8m.3d _ioinfo = 0x{block:08x}, _nhandle = 0x{:08x}",
        e.mem.u32(NHANDLE)
    ));
    if block == 0 || !in_guest(block, 0x500) {
        start_mark(&format!(
            "[start] 8m.3d _ioinfo fuera del huésped (0x{block:08x}): los 20 streams quedan sin handle (-2)"
        ));
        let mut file = IOB + 0x10;
        while file < IOB + 0x70 {
            e.mem.set_u32(file, 0xffff_fffe);
            file += 0x20;
        }
        start_mark("[start] 8m.3d streams marcados -2 sin leer la tabla");
        return;
    }
    let mut index = 0u32;
    let mut file = IOB + 0x10;
    while file < IOB + 0x70 {
        let slot = e
            .mem
            .u32(PIOINFO.wrapping_add(4 * (((index as i32) >> 5) as u32)));
        let handle = if slot != 0 && in_guest(slot, 0x40) {
            e.mem.u32(slot.wrapping_add((index & 0x1f) << 6))
        } else {
            start_mark(&format!(
                "[start] 8m.3d bloque {} de _ioinfo nulo o fuera del huésped (0x{slot:08x})",
                index >> 5
            ));
            0xffff_ffff
        };
        if handle == 0xffff_ffff || handle == 0xffff_fffe || handle == 0 {
            e.mem.set_u32(file, 0xffff_fffe);
        }
        start_mark(&format!(
            "[start] 8m.3d stream {index}: handle 0x{handle:08x}"
        ));
        file += 0x20;
        index += 1;
    }
    start_mark(&format!("[start] 8m.3d {index} streams revisados"));
}

/// El `.bss` de FalloutNV.exe 1.4.0.525, a cero antes de que corra ningún inicializador: en
/// `.data` (va `01183000`, vsize `0xeea9c`) los bytes del archivo llegan hasta `011c3200`, y de
/// ahí a `01271a9c` el juego espera ceros. El motor mapea las secciones pero no pone a cero ese
/// tramo: en la consola `_nstream` (`01271a80`, el último dword del `.bss`) se leyó como
/// `0x14fc2484` y `__initstdio` pidió `__calloc_crt(0x14fc2484, 4)` —1,41 GB— y el proceso murió
/// allí. Recordatorio para cuando se vuelva a tocar `engine-core`: poner a cero la ventana baja
/// entera al mapearla (`mem.rs`, `0..0x40000000`); esto sólo cubre el `.bss` de las secciones del
/// ejecutable.
fn zero_bss(e: &mut Engine) {
    const BSS: (u32, u32) = (0x011c_3200, 0x0127_1a9c);
    let zeros = [0u8; 0x1000];
    let mut at = BSS.0;
    while at < BSS.1 {
        let n = (BSS.1 - at).min(zeros.len() as u32) as usize;
        e.mem.write(at, &zeros[..n]);
        at += n as u32;
    }
    start_mark(&format!(
        "[start] 8i2 .bss del exe a cero: 0x{:08x}..0x{:08x} ({} KiB)",
        BSS.0,
        BSS.1,
        (BSS.1 - BSS.0) >> 10
    ));
}

/// The static initializers nv-rs runs its own code for. Entry `00fb66a0`
/// constructs the `MemoryManager` (Xbox PDB) singleton at `011f6238`
/// (`00aa3880`): its fields, a memory check, `MemoryManager::Initialize`,
/// the Ni allocator set-up `00866690` and `00aa58d0`. The memory manager is
/// platform (the engine's heap, `Mem`), so in its place, at the same point of
/// the table, runs the allocator set-up of `00866690` ([`start_allocator`]),
/// which the settings' maps need (`00aa1070` allocates through `011f6080`).
///
/// Entry `00ecdf4a` (`__initstdio`) runs [`start_initstdio`], the same work with a mark per
/// sub-step and the handle table checked before it is read: the console's start ended inside
/// it without saying where (`[start] 8m.3`).
pub const STAND_INS: [engine::static_init::StandIn; 2] = [
    (0x00fb_66a0, start_allocator),
    (0x00ec_df4a, start_initstdio),
];

/// The Ni allocator set-up of `00866690` (called by the memory manager's
/// constructor, `00aa3880`), as the engine's probes and the opt-in
/// interpreter (`crates/engine/tests/real_scda.rs`) run it: `operator new` (`00401000`) of the holder (8 bytes) and of a
/// `BSNiAllocator` (Xbox PDB, 4 bytes) that `00aa2230` gives its vtable,
/// the holder made by `00aa21d0` (allocator stored, byte +4 cleared) and
/// stored at `011f6118`, then `00aa2020`, which resolves that allocator and
/// calls its `Initialize` (slot +0x1c). (`00866690` ends with a call to a
/// library singleton's slot +4 that is not reproduced.)
pub fn start_allocator(e: &mut Engine) {
    // `00aa3880` on the memory manager (`011f6238`), the parts that are game objects and not the
    // heaps: `kThreadScrapHeapMap` (+0x114: `00aa47e0(map, 0x25)`, then its vtable `010a25f8`),
    // which `MemoryManager::GetThreadScrapHeap` (`00aa42e0`) looks the threads up in.
    e.call(0x00aa_47e0, &[0x011f_6238 + 0x114, 0x25]);
    e.mem.set_u32(0x011f_6238 + 0x114, 0x010a_25f8);
    // `00866690`: `operator new(8)` for the holder, `operator new(4)` for the
    // allocator and its constructor `00aa2230`, the holder's constructor
    // `00aa21d0`, the store at `011f6118`, then `00aa2020`. (Its null checks
    // after each `operator new` never fail on the engine's heap.)
    let holder = e.call(0x0040_1000, &[8]).u32();
    let allocator = e.call(0x0040_1000, &[4]).u32();
    let allocator = e.call(0x00aa_2230, &[allocator]).u32();
    let holder = e.call(0x00aa_21d0, &[holder, allocator]).u32();
    e.mem.set_u32(0x011f_6118, holder);
    e.call(0x00aa_2020, &[]);
    // Not reproduced: `00866690`'s last call, slot +4 of the singleton
    // `00af2640` answers with (0, 0, 0), and the heap set-up of `00aa3880` (the
    // memory manager's heaps are platform).
    // `00aa3880`'s last step: the scrap-heap manager (`00aa58d0`).
    e.call(0x00aa_58d0, &[]);
}

/// What a run's sound does ([`sound_choice`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoundChoice {
    /// No output asked for (`NV_SOUND` unset or another value): silent.
    None,
    /// Output asked for under a hidden window, nothing recorded: silent, said once.
    Off,
    /// Output: on the device's own pace or the game's clock; muted, the device is fed silence
    /// (a hidden window's recording).
    Out { device_paced: bool, muted: bool },
}

/// The sound of a run with `NV_SOUND` = `sound`, `record` (`NV_SOUND_RECORD` set) and `hidden`
/// (`NV_D3D9_HIDDEN=1`): `out` or `device` is output, but never on the speakers under a hidden
/// window, which is always a test's (the maintainer heard a hidden test's menu music, 2026-11-11):
/// there it is off, or with a recording muted (the mix still made and written to the file).
fn sound_choice(sound: Option<&str>, record: bool, hidden: bool) -> SoundChoice {
    // Un archivo en la SD apaga el sonido sin recompilar (`sdmc:/switch/nv-rs-switch/sin-sonido.txt`):
    // separa un cierre del sonido de uno del resto del port.
    #[cfg(target_os = "horizon")]
    if std::path::Path::new("sdmc:/switch/nv-rs-switch/sin-sonido.txt").exists() {
        return SoundChoice::None;
    }
    let device_paced = match sound {
        Some("out") => false,
        Some("device") => true,
        // En la consola el sonido va por audout desde el arranque: no hay `NV_SOUND` que poner
        // (un NRO lanzado del hbmenu no tiene variables), así que suena como `out`.
        #[cfg(target_os = "horizon")]
        None => false,
        _ => return SoundChoice::None,
    };
    if hidden && !record {
        return SoundChoice::Off;
    }
    SoundChoice::Out {
        device_paced,
        muted: hidden,
    }
}

/// The new lighting, once the renderer is chosen (`backends`, `engine_platform::d3d9real::backends`):
/// the ambient occlusion (`fixes::Choice::ambient_occlusion`: `NV_AO`; else, in a launcher's play
/// run, Fallout.ini's `[nv-rs Display] bAmbientOcclusion`; off by default) at its strength
/// (`fAmbientOcclusionStrength`, `NV_AO_STRENGTH`), and the sun shadows
/// (`fixes::Choice::sun_shadows`: `NV_SUN_SHADOWS`; else `bSunShadows`; off by default), characters
/// casting too (`bSunShadowsCharacters`, on by default, in place of the game's own actor shadows).
///
/// Where wgpu alone draws (Vulkan, `NV_D3D9` naming wgpu or the play default) the player can switch
/// them while playing (Shift+F11, `engine_platform::d3d9real::want_lighting_switch`): the choice is
/// the start, and both are installed whatever it is; a frame with both off records nothing for
/// them, so it is what it was. The sun light from the sky's discs (`bSunLightFromSky`, on by
/// default; [`light_from_sky_wanted`]) turns the game's sun light to come from the sun disc by day
/// and the moon by night while the sun shadows draw (`sun_shadows_drawn`, asked each frame: the
/// shadows on and wgpu still drawing, false once the real Direct3D 9 took over at the device's
/// making), so the lit sides, the game's actor shadows and the sun shadows agree with the sky.
///
/// Anywhere else (the real Direct3D 9, which draws neither, or no backend: a test or script) they
/// are as the choice says from the start, and installed only when on: off, nothing is installed,
/// read or recorded, and the game's light is the exe's.
fn want_new_lighting(
    engine: &mut Engine,
    choice: &fixes::Choice,
    backends: Option<engine_platform::d3d9real::Backends>,
) {
    use engine_platform::d3d9real as real;
    // Set before the device is made.
    d3d9_wgpu::sun_shadow::enable_characters(choice.sun_shadow_characters);
    if backends == Some(real::Backends::Wgpu) {
        let start = d3d9_wgpu::scene_light::Parts {
            ambient_occlusion: choice.ambient_occlusion,
            sun_shadows: choice.sun_shadows,
        };
        real::want_lighting_switch(
            scene_light::read_now,
            start,
            choice.ambient_occlusion_strength,
        );
        eprintln!(
            "nv-rs: new lighting: ambient occlusion {} (strength {}), sun shadows {} (characters cast: {}); Shift+F11 switches them in the game",
            if start.ambient_occlusion { "on" } else { "off" },
            choice.ambient_occlusion_strength,
            if start.sun_shadows { "on" } else { "off" },
            choice.sun_shadow_characters,
        );
        if light_from_sky_wanted(choice, backends) {
            engine::sky_sun::want_light_from_sky(engine, real::sun_shadows_drawn);
            eprintln!("nv-rs: the sun light comes from the sun and moon discs while the sun shadows are on (bSunLightFromSky)");
        }
        return;
    }
    // One reader for both: with the sun shadows on, the sun is the sun light the lit shaders take;
    // off, the sun disc's place, as before.
    let reader: fn(&engine_platform::Engine) -> Option<real::SceneView> = if choice.sun_shadows {
        scene_light::read_lit
    } else {
        scene_light::read
    };
    if choice.ambient_occlusion {
        real::want_scene_light(reader, choice.ambient_occlusion_strength);
        eprintln!(
            "nv-rs: new lighting on (ambient occlusion at strength {}; Vulkan only)",
            choice.ambient_occlusion_strength
        );
    }
    if choice.sun_shadows {
        real::want_sun_shadows(reader);
        eprintln!("nv-rs: sun shadows on (Vulkan only; in the game's lighting, or the engineers' overlay with NV_SUN_SHADOWS=debug); characters cast: {} (bSunShadowsCharacters)", choice.sun_shadow_characters);
    }
}

/// Whether the sun light from the sky's discs is installed (`sun::LightFromSky`): `bSunLightFromSky`
/// is on (`fixes::Choice::sun_light_from_sky`) and wgpu alone is asked to draw (`backends`,
/// `engine_platform::d3d9real::backends`), where the sun shadows can be on (from the start or by the
/// player's switch); the light then turns only while they draw ([`want_new_lighting`]). Anything
/// else: the exe's light.
fn light_from_sky_wanted(
    choice: &fixes::Choice,
    backends: Option<engine_platform::d3d9real::Backends>,
) -> bool {
    choice.sun_light_from_sky && backends == Some(engine_platform::d3d9real::Backends::Wgpu)
}

/// Windows' pointer speed for the game's registry read, into `slot` (the kernel's
/// `pointer_speed`): what `read` (the platform's read, `engine_platform::window::pointer_speed`)
/// answers, with its log line, in a run that is not repeatable; in a repeatable one (a test, the
/// same on every machine) nothing is read and the game gets Windows' default 10.
fn take_pointer_speed(
    slot: &mut Option<engine_platform::PointerSpeed>,
    repeatable: bool,
    read: impl FnOnce() -> (Option<engine_platform::PointerSpeed>, String),
) -> Option<String> {
    if repeatable {
        return None;
    }
    let (speed, line) = read();
    *slot = speed;
    Some(line)
}

/// Whether a run takes the system's own pads: every run but a repeatable one (a test route, the
/// same on every machine), which a pad plugged into the machine must not change.
fn system_pads_wanted(repeatable: bool) -> bool {
    !repeatable
}

/// The system's pads behind the game's XInput, put in by `open` (the platform's,
/// `engine_platform::xinput::use_system_pads`), with its log line, when the run wants them
/// ([`system_pads_wanted`]); a repeatable run opens nothing and every user stays "not connected".
fn take_pads(
    engine: &mut Engine,
    repeatable: bool,
    open: impl FnOnce(&mut Engine) -> String,
) -> Option<String> {
    system_pads_wanted(repeatable).then(|| open(engine))
}

/// Switch (b237): los atajos de la cola de obstáculos (`cola`; `log`, su línea de cuentas) y del resto de
/// una división (`fmod`), que están en `engine-typed` y nvhost prende al arrancar.
pub fn atajos_237(cola: bool, fmod: bool, log: Option<fn(&str)>) {
    engine::engine_typed::pathing::obstacle_wait::set(cola, log);
    engine::engine_typed::crt::math::set_fmod_in_place(fmod);
}

/// Switch (b238): el camino de un personaje que se acerca, pedido de fondo (`actor_mover.rs`).
pub fn caminos_238(de_fondo: bool, log: Option<fn(&str)>) {
    engine::engine_typed::ai::actor_mover::set_path_in_background(de_fondo, log);
}

#[cfg(test)]
mod tests {
    /// The system's pads (review of #781): a play run puts the opened source behind the game's
    /// XInput, so it answers for user 0; a repeatable run never opens it and every user is "not
    /// connected", whatever pad is plugged in.
    #[test]
    fn a_play_run_takes_the_systems_pads_and_a_repeatable_run_none() {
        use engine_platform::xinput::{self, PadSource};
        /// One pad as user 0.
        struct One;
        impl PadSource for One {
            fn get_state(&mut self, user: u32, state: &mut [u8; 16]) -> u32 {
                if user == 0 {
                    *state = [7; 16];
                    xinput::ERROR_SUCCESS
                } else {
                    xinput::ERROR_DEVICE_NOT_CONNECTED
                }
            }
            fn set_state(&mut self, _: u32, _: &[u8; 4]) -> u32 {
                xinput::ERROR_SUCCESS
            }
        }
        assert!(super::system_pads_wanted(false));
        assert!(!super::system_pads_wanted(true));
        for repeatable in [false, true] {
            let mut e = engine::Engine::new();
            let state = e.mem.alloc(16);
            let mut opened = false;
            let line = super::take_pads(&mut e, repeatable, |e| {
                opened = true;
                xinput::set_source(e, Some(Box::new(One)));
                "pads".to_string()
            });
            assert_eq!(opened, !repeatable);
            assert_eq!(line.is_some(), !repeatable);
            for user in 0..xinput::USERS {
                let want = if user == 0 && !repeatable {
                    xinput::ERROR_SUCCESS
                } else {
                    xinput::ERROR_DEVICE_NOT_CONNECTED
                };
                let answer = xinput::xinput_get_state(&mut e, user, engine::Ptr::new(state));
                assert_eq!(answer, want, "repeatable {repeatable}, user {user}");
            }
        }
    }

    /// A play run (not repeatable) takes the platform's read of the pointer speed into the
    /// kernel, with its line; a repeatable run reads nothing and keeps Windows' default.
    #[test]
    fn a_play_run_takes_the_players_pointer_speed() {
        use engine_platform::PointerSpeed;
        let four = || PointerSpeed::Value {
            kind: 1,
            data: b"4\0".to_vec(),
        };
        let mut slot = None;
        let line = super::take_pointer_speed(&mut slot, false, || (Some(four()), "line".into()));
        assert_eq!(slot, Some(four()));
        assert_eq!(line.as_deref(), Some("line"));
        let mut slot = None;
        let line =
            super::take_pointer_speed(&mut slot, true, || panic!("read in a repeatable run"));
        assert_eq!((slot, line), (None, None));
        let mut slot = None;
        let missing = || (Some(PointerSpeed::Missing(2)), "not set".into());
        super::take_pointer_speed(&mut slot, false, missing);
        assert_eq!(slot, Some(PointerSpeed::Missing(2)));
    }

    /// The light from the sky is installed only with the key on and wgpu alone drawing, whether
    /// the sun shadows start on or not (the player can switch them on; the light turns only while
    /// they draw): with the key off, the real Direct3D 9, both, or no backend, nothing is installed
    /// and the game's light is the exe's.
    #[test]
    fn the_light_from_the_sky_is_installed_only_on_wgpu() {
        use engine_platform::d3d9real::Backends;
        let wgpu = Some(Backends::Wgpu);
        let mut choice = super::fixes::Choice::vanilla();
        assert!(choice.sun_light_from_sky && !choice.sun_shadows);
        assert!(super::light_from_sky_wanted(&choice, wgpu), "switchable");
        choice.sun_shadows = true;
        assert!(super::light_from_sky_wanted(&choice, wgpu));
        for other in [Some(Backends::Real), Some(Backends::RealAndWgpu), None] {
            assert!(!super::light_from_sky_wanted(&choice, other), "{other:?}");
        }
        choice.sun_light_from_sky = false;
        assert!(!super::light_from_sky_wanted(&choice, wgpu));
    }

    /// Off Windows the start goes on on x86-64 (Linux, macOS) and on Apple silicon (aarch64 on
    /// macOS); another processor or ARM Linux is refused, naming both. A start on a processor
    /// other than x86-64 says that the maths differs from a PC's in the last bits.
    #[test]
    fn a_start_off_windows_goes_on_for_x86_64_and_apple_silicon_only() {
        assert_eq!(super::not_provided_on("x86_64", "linux"), Ok(()));
        assert_eq!(super::not_provided_on("x86_64", "macos"), Ok(()));
        assert_eq!(super::not_provided_on("aarch64", "macos"), Ok(()));
        for (arch, os) in [
            ("aarch64", "linux"),
            ("riscv64", "linux"),
            ("powerpc64", "linux"),
            ("x86", "linux"),
            ("arm", "linux"),
        ] {
            let why = super::not_provided_on(arch, os).unwrap_err();
            assert!(why.starts_with(super::REFUSAL_START), "{why}");
            assert!(why.contains(&format!("({arch}, {os})")), "{why}");
            // Nothing that is provided now is named as missing.
            for gone in [
                "x87",
                "RSQRTSS",
                "window",
                "main thread",
                "tables",
                "code page",
            ] {
                assert!(!why.contains(gone), "{gone}: {why}");
            }
        }
        assert_eq!(
            super::not_provided_here(),
            super::not_provided_on(std::env::consts::ARCH, std::env::consts::OS)
        );
        assert_eq!(super::first_starts(true), super::FIRST_STARTS);
        let arm = super::first_starts(false);
        assert!(arm.starts_with(super::FIRST_STARTS), "{arm}");
        assert!(
            arm.contains("builds and passes unit tests on Apple silicon"),
            "{arm}"
        );
        assert!(
            arm.contains("maths differs from a PC's in the last bits in a few functions"),
            "{arm}"
        );
        assert!(arm.contains("never started with the game"), "{arm}");
    }

    /// A scratch installation whose FalloutNV.exe is two bytes (enough to be found).
    #[cfg(not(windows))]
    fn scratch_installation(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nv-host-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::write(dir.join("FalloutNV.exe"), b"MZ").unwrap();
        dir
    }

    /// The refusal is made before the exe is mapped, after its version is checked (review of #631,
    /// round 5): a start with a file that is not FalloutNV.exe 1.4.0.525 says so (status 1, a
    /// report asked), not the expected stop; with the right exe (a check that passes) it stops
    /// with the refusal.
    #[cfg(not(windows))]
    #[test]
    fn a_start_off_windows_checks_the_version_then_stops_with_the_refusal() {
        let dir = scratch_installation("refusal");
        let err = super::Host::start(&dir.join("Data")).err().unwrap();
        assert_ne!(Some(err.clone()), super::not_provided_here().err());
        assert!(err.contains("1.4.0.525"), "{err}");
        assert_eq!(super::error_status(&err), 1);
        let exe = dir.join("FalloutNV.exe");
        assert_eq!(
            super::stop_off_windows(&exe, &|_| Ok(())),
            super::not_provided_here()
        );
        assert_eq!(
            super::stop_off_windows(&exe, &|_| Err("another build".into())),
            Err("another build".to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review of #631 (round 2): `nv-viewer --check` off Windows checks the exe's version FIRST
    /// (a file that is not FalloutNV.exe 1.4.0.525 is said as such, status 1), and only then
    /// stops as the start does; with no exe it says that.
    #[cfg(not(windows))]
    #[test]
    fn the_installation_check_off_windows_checks_the_version_first() {
        let dir = scratch_installation("check");
        let err = super::check_installation(&dir.join("Data")).unwrap_err();
        assert_ne!(Some(err.clone()), super::not_provided_here().err());
        assert!(err.contains("1.4.0.525"), "{err}");
        assert_eq!(super::error_status(&err), 1);
        let _ = std::fs::remove_dir_all(&dir);
        let missing = super::check_installation(&dir.join("Data")).unwrap_err();
        assert!(missing.ends_with("FalloutNV.exe: not found"), "{missing}");
    }

    /// The order of the start off Windows (review of #681): the settings' reading (which finds
    /// `Fallout.ini` through the Documents folder) comes before the run's renderer choice, and must
    /// not fix the choice to "draws nothing". Run in a child process of its own, as the choice is
    /// the process's.
    #[cfg(not(windows))]
    #[test]
    fn the_settings_reading_leaves_the_renderer_choice_to_the_start() {
        const CHILD: &str = "NV_HOST_TEST_CHOICE_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let _ = crate::fixes::Choice::read_with(false);
            assert!(crate::game_ini::path().is_some());
            engine_platform::d3d9real::want_backend(engine_platform::d3d9real::Backends::Wgpu);
            assert!(engine_platform::d3d9real::wanted());
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::the_settings_reading_leaves_the_renderer_choice_to_the_start",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env_remove("NV_D3D9")
            .env_remove("NV_D3D9_ADAPTER")
            .env("HOME", std::env::temp_dir())
            .env_remove("XDG_DATA_HOME")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
        // The machine's part was not made by the settings' reading: no window system or card
        // was asked there (those lines come only from the start's display part).
        assert!(!text.contains("machine table: no display"), "{text}");
    }

    /// Review of #631 (round 2): the start's expected stop off Windows ends with a status of its
    /// own (play.sh says it needs no report); any other error with 1.
    #[cfg(not(windows))]
    #[test]
    fn the_expected_stop_off_windows_has_its_own_status() {
        let dir = scratch_installation("status");
        // The right exe (a version check that passes), as the start makes the stop: where a stop
        // is left (a processor other than x86-64 and Apple silicon) it has its own status; elsewhere the start
        // goes on.
        let stop = super::stop_off_windows(&dir.join("FalloutNV.exe"), &|_| Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
        match stop {
            Err(err) => assert_eq!(super::error_status(&err), super::NOT_PROVIDED_STATUS),
            Ok(()) => {
                // Held in a binding: a `cfg!` asserted directly is a constant to clippy where it
                // is true (macOS on Apple silicon: `assertions_on_constants`).
                let provided = cfg!(any(
                    target_arch = "x86_64",
                    all(target_arch = "aarch64", target_os = "macos")
                ));
                assert!(provided, "the start went on where nothing is built");
            }
        }
        assert_eq!(super::NOT_PROVIDED_STATUS, 69);
        assert_eq!(super::error_status("FalloutNV.exe: not found"), 1);
    }

    /// Every refusal (a processor other than x86-64 and Apple silicon, ARM Linux included) has the
    /// expected stop's status; any other error 1.
    #[test]
    fn every_refusal_has_the_expected_stops_status() {
        for (arch, os) in [("riscv64", "linux"), ("aarch64", "linux")] {
            let why = super::not_provided_on(arch, os).unwrap_err();
            assert_eq!(
                super::error_status(&why),
                super::NOT_PROVIDED_STATUS,
                "{why}"
            );
        }
        assert_eq!(super::NOT_PROVIDED_STATUS, 69);
        assert_eq!(super::error_status("FalloutNV.exe: not found"), 1);
        assert_eq!(
            super::error_status("NV_CODE_PAGE=932: give 1252 (English, ...)"),
            1
        );
        assert!(!super::FIRST_STARTS.starts_with(super::REFUSAL_START));
    }

    /// The display part of the machine table is made only after the renderer choice: before it,
    /// an error naming the order, never a table that silently says the run draws nothing.
    #[test]
    fn the_display_part_waits_for_the_renderer_choice() {
        let why = super::renderer_chosen_first(false).unwrap_err();
        assert!(why.contains("before the run chose its renderer"), "{why}");
        assert_eq!(super::renderer_chosen_first(true), Ok(()));
    }

    #[test]
    fn a_hidden_window_never_plays_on_the_speakers() {
        use super::{sound_choice, SoundChoice};
        let out = |device_paced, muted| SoundChoice::Out {
            device_paced,
            muted,
        };
        assert_eq!(sound_choice(None, false, false), SoundChoice::None);
        assert_eq!(sound_choice(Some("other"), true, true), SoundChoice::None);
        assert_eq!(sound_choice(Some("out"), false, false), out(false, false));
        assert_eq!(sound_choice(Some("device"), true, false), out(true, false));
        assert_eq!(sound_choice(Some("out"), false, true), SoundChoice::Off);
        assert_eq!(sound_choice(Some("device"), false, true), SoundChoice::Off);
        assert_eq!(sound_choice(Some("out"), true, true), out(false, true));
    }

    use super::*;

    /// `NiInit` runs when translated, through the miss recorder: a stop is
    /// kept (with its misses under `niinit`) and start-up goes on.
    #[test]
    fn ni_init_runs_through_the_recorder_or_says_why_not() {
        let mut e = Engine::new();
        let mut movement = player_move::PlayerMovement::default();
        e.register(0x00aa_20b0, |e, a| {
            assert_eq!(a, [0]);
            e.call(0x00ab_cdef, &[])
        });
        let why = start_ni(&mut e, &mut movement).expect("stopped");
        assert!(why.starts_with("open function 00abcdef"), "{why}");
        assert_eq!(movement.misses[&0x00ab_cdef].stage, "niinit");
        e.register(0x00aa_20b0, |_, _| engine::Ret::default());
        assert_eq!(start_ni(&mut e, &mut movement), None);
    }

    /// `__cinit`'s head calls `_fpmath(1)` through `_FPinit` and then encodes the table.
    #[test]
    fn the_cinit_float_set_up_runs_fpmath_then_encodes_the_table() {
        let mut e = Engine::new();
        let mut movement = player_move::PlayerMovement::default();
        e.mem.map(0x010f_1000, 0x1000);
        e.mem.set_u32(FP_INIT, 0x00ec_5f4d);
        let calls = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = calls.clone();
        e.register_double(0x00ec_5f4d, move |_, a| {
            log.borrow_mut().push((0x00ec_5f4d, a.to_vec()));
            engine::Ret::default()
        });
        let log = calls.clone();
        e.register_double(INITP_MISC_CFLTCVT_TAB, move |_, a| {
            log.borrow_mut().push((INITP_MISC_CFLTCVT_TAB, a.to_vec()));
            engine::Ret::default()
        });
        start_cinit_float(&mut e, &mut movement);
        assert_eq!(
            *calls.borrow(),
            vec![(0x00ec_5f4d, vec![1]), (INITP_MISC_CFLTCVT_TAB, vec![])]
        );
        assert!(movement.misses.is_empty());
    }

    /// After the renderer's start-up point the main thread computes at 24-bit
    /// precision (0x007F), as measured in the game.
    #[test]
    fn the_renderer_start_up_sets_24_bit_precision_on_the_main_thread() {
        let mut e = Engine::new();
        assert_eq!(engine::x87::control_word(), 0x027f);
        start_renderer_fpu(&mut e);
        assert_eq!(engine::units::crt::x87_control_word(&mut e), 0x007f);
        assert_eq!(engine::x87::x87_div(1.0, 3.0), f64::from(1.0f32 / 3.0));
    }

    #[test]
    fn an_installation_without_the_executable_is_refused_by_path() {
        let data = std::env::temp_dir()
            .join("nv-rs-host-test-no-game")
            .join("Data");
        let err = match Host::start(&data) {
            Ok(_) => panic!("started without an executable"),
            Err(err) => err,
        };
        assert!(err.contains("FalloutNV.exe: not found"), "{err}");
        assert!(err.contains("1.4.0.525"), "{err}");
    }

    /// With `NV_EXE` set to an installed FalloutNV.exe 1.4.0.525: the game
    /// code starts on its folder, the allocator holder is in place and
    /// `operator new` hands out memory.
    #[test]
    fn starts_on_the_installed_executable_when_given() {
        let Some(path) = std::env::var("NV_EXE").ok().filter(|p| !p.is_empty()) else {
            return;
        };
        let exe = PathBuf::from(path);
        let data = exe.parent().unwrap().join("Data");
        let mut host = Host::start(&data).unwrap();
        assert_eq!(host.exe, exe);
        assert_ne!(host.engine.mem.u32(0x011f_6118), 0);
        let block = host.engine.call(0x0040_1000, &[0x20]).u32();
        assert_ne!(block, 0);
        assert!(host.describe().contains("1.4.0.525"));
    }
}
