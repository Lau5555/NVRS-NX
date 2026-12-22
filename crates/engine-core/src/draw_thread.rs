//! The world's draw on a thread of its own (step 2, piece 8: `measure/scope-1111/PLAN.md` (a)): the seam the
//! world pass and the frame call, wired at start-up to the device model's two producers
//! (`engine_platform::d3d9draw`) and the draw family's packet hand-off ([`Hooks`]). Experimental, off in every
//! preset (`NV_DRAW_THREAD`, docs/FIXES.md).
//!
//! The world pass (`00873200`) calls its two halves through [`first_half`] and [`second_half`]. With the switch on
//! for the run, at the first half's call main cuts (the packet copied and handed off, the command stream cut) and
//! posts both halves to the `nv-draw` helper (`crate::real_threads::post_draw`); the second half's call on main is
//! then skipped. Main joins the job ([`finish`]) at the next `Main::OnIdle` entry ([`idle`], before any input is
//! read), and earlier wherever the frame's tail would reach what the draw uses: the entries of the functions
//! `measure/draw-thread/NOTES.md` lists (the world accumulator's later users, a save or a load, the paths that
//! rebuild a light's object lists). On the helper and with nothing posted a join does nothing.
//!
//! **Counters** (with the thread on): main's wait at each join point by its exe address ([`join_waits`]), the
//! job's own run time ([`job_times`]) and the packet's close at the join ([`close_times`]), printed with the
//! overlap counts every 600 posts. `NV_STAGE_TIME` (`crate::stage_time`) gives them per frame too, with the world
//! draw's halves timed wherever they run.
//!
//! **Late joins** (`NV_DRAW_THREAD_LATE=1`, a check's switch like the thread's own; off): main passes the world
//! accumulator's check, the sun query and the rest of the frame's draws ([`LATE_POINTS`]) without a join, so the job
//! runs on beside them until the next point that still joins (the water's and the refraction's passes, the frame's
//! list reset, OnIdle); the counters say how often each was passed.
//!
//! **Off** (no run turned on): [`first_half`] and [`second_half`] are one relaxed load and the call they replace
//! (plus `NV_STAGE_TIME`'s one load); every join point is one relaxed load. No lock, no allocation, nothing
//! registered.
//!
//! **Serial frames:** the draw stays on main (the plain calls) when the interface is drawn between the halves,
//! in V.A.T.S., while the navmesh is drawn, while the loading menu is up, between a save's or a load's start and the
//! next OnIdle, when [`Hooks::serial`] gives a reason (a family the draw needs not direct, a hook or a fix row on
//! the drawing set), when the helper would refuse the job (`crate::real_threads::draw_post_ready`), or when the
//! draw family cuts nothing. A frame whose post is refused after the cut draws on main in the serial order with
//! the packet it cut ([`first_half`]).

/// Bloque 152 (port de Switch): en la consola `stderr` deja de llegar a `stderr.txt` segundos después del arranque
/// (d3d9-wgpu `say`), así que las líneas de este módulo van también a `sdmc:/switch/nv-rs-switch/draw.txt`, abierto
/// y cerrado por línea. `eprintln!` del módulo pasa por acá.
pub fn decir(line: &str) {
    #[cfg(not(target_os = "horizon"))]
    {
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), "{line}");
    }
    #[cfg(target_os = "horizon")]
    {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("sdmc:/switch/nv-rs-switch/draw.txt")
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

macro_rules! eprintln {
    ($($t:tt)*) => { decir(&format!($($t)*)) };
}

use crate::real_threads;
use crate::stage_time::{self, Column};
use crate::{args, Engine};
use std::any::Any;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// The world draw's first half (`00b6ba20`, `cdecl(camera, accumulator, third)`).
pub const WORLD_DRAW_FIRST: u32 = 0x00b6_ba20;
/// The world draw's second half (`00b6b930`, the same words).
pub const WORLD_DRAW_SECOND: u32 = 0x00b6_b930;
/// The world pass (`00873200`), which calls both halves.
pub const WORLD_PASS: u32 = 0x0087_3200;

/// The VATS singleton (`011f2250`) and its mode word (+8, what `VATS::GetMode` `0044ddc0` answers): 0 outside
/// V.A.T.S.
const VATS: u32 = 0x011f_2250;
const VATS_MODE: u32 = 8;
/// The navmesh drawing object (`011d6e2c`, what `00552ba0` answers) and its drawing flag (+0x210, what
/// `NavMeshRender::IsDrawing` `00552bb0` answers; `ToggleNavMesh` `005bcfe0` sets it).
const NAVMESH_RENDER: u32 = 0x011d_6e2c;
const NAVMESH_DRAWING: u32 = 0x210;
/// `LoadingMenu::pMe` (`011da0c0`): the loading menu is up.
const LOADING_MENU: u32 = 0x011d_a0c0;
/// The renderer (`011f4748`, `NiDX9Renderer`) and its Direct3D 9 device (+0x288).
const RENDERER: u32 = 0x011f_4748;
/// Bloque 52: el candado del renderizador que se tiene entre la apertura y el cierre de su frame
/// (`20ef7340` con el renderizador en `20ef72c0`; el 49 usó `+0x180`, el candado del modo de render).
const RENDERER_LOCK: u32 = 0x80;
const RENDERER_DEVICE: u32 = 0x288;

/// What the draw family hands from main's cut to the thread that draws, and back (`engine_typed::draw::capture`'s
/// detached packet).
pub type Packet = Box<dyn Any + Send>;

/// What the seam calls outside this crate, set when the run turns the thread on ([`turn_on`]).
#[derive(Clone, Copy)]
pub struct Hooks {
    /// A reason this frame draws on main, from what this crate cannot see (the typed families, the hooks and
    /// fix rows on the drawing set, POISON with real threads), or `None`.
    pub serial: fn(&Engine) -> Option<&'static str>,
    /// Main, at the cut: the packet filled and moved out of main's thread (`cut::cut_for_thread`; `stepped`:
    /// the run's threads are stepped). `None`: nothing to hand off; the frame draws on main.
    pub cut: fn(&mut Engine, camera: u32, accumulator: u32, stepped: bool) -> Option<Packet>,
    /// The thread that draws, before the halves: the packet installed there (`cut::adopt`). `Err` gives it back
    /// when that thread holds one already.
    pub adopt: fn(&mut Engine, Packet) -> Result<(), Packet>,
    /// The thread that drew, after the halves: the packet taken back (`cut::hand_back`).
    pub hand_back: fn(&mut Engine) -> Option<Packet>,
    /// Main, at the join: the packet closed there (`cut::join_handed`: the own state's merge, the holds given back).
    pub join: fn(&mut Engine, Packet),
    /// Main, at the cut: the device's cut (`d3d9draw::draw_cut`). False: no cut; the frame draws on main.
    pub device_cut: fn(&mut Engine, device: u32) -> bool,
    /// The drawing side, at its job's end: its commands complete (`d3d9draw::draw_close`).
    pub device_close: fn(&mut Engine),
    /// Main, at a join: the job joined and the device's join (`d3d9draw::draw_finish`; a panic of the job's comes
    /// back from it).
    pub device_finish: fn(&mut Engine),
}

/// Where the packet goes between main and the job: in before the post, back at the job's end.
#[derive(Default)]
struct Slot {
    packet: Option<Packet>,
    back: Option<Packet>,
    /// The job's own run time (nanoseconds, on the helper), set at its end; none for a job that never ran.
    /// Counted only at a clean join (a stopped job's stop comes back at its join).
    job_ns: Option<u64>,
    /// With the virtual clock (`Engine::repeatable`): how far the job's own clock readings moved the clock (microseconds),
    /// which main's clock moves on by at the join ([`clock_at_post`]).
    clock_moved_us: Option<u64>,
    /// Main's frame ends counted at the post (`Engine::repeatable_frame_ends`): a join after a frame end puts the job's
    /// readings before that frame end's padding (`Engine::advance_clock_for_join`).
    frame_ends_at_post: u64,
}

/// The virtual clock (`NV_REPEATABLE`, the stepped checks) is one per process in the game's eyes, as Windows' is: a
/// reading on the drawing helper must move main's clock as the same reading on main would. So the job starts from main's
/// clock at the post, and main's clock moves on at the join by what the job's readings moved the helper's (main's own
/// readings meanwhile moved main's). Serially the draw's readings come before the tail's, so the tail after the join reads
/// the same times as without the thread; a join after main's frame end (OnIdle) puts them before that frame end's
/// padding, where the serial order has them (`Engine::advance_clock_for_join`). A reading main takes in the tail BEFORE
/// the join still reads the draw's readings fewer microseconds than serially (the draw has not run yet when stepped):
/// what remains of the difference, for the stepped check to show. With the real clock every engine reads the real time
/// and nothing is handed.
fn clock_at_post(e: &Engine) -> Option<(u32, u32)> {
    e.repeatable.then_some((e.clock_ms, e.clock_us))
}

/// The job's engine `w` takes main's clock at the post ([`clock_at_post`]); answers where its clock starts.
fn clock_onto_job(w: &mut Engine, clock: Option<(u32, u32)>) -> u64 {
    if let Some((ms, us)) = clock {
        // The helper's engine may have been made before main's clock turned virtual: it reads the same clock.
        w.repeatable = true;
        w.real_clock = None;
        w.clock_ms = ms;
        w.clock_us = us;
    }
    w.clock_peek_us()
}

/// How far the job's readings moved its clock since `from` (virtual clock only): what main's clock moves on by at the
/// join.
fn clock_moved(w: &Engine, clock: Option<(u32, u32)>, from: u64) -> Option<u64> {
    clock.map(|_| w.clock_peek_us().saturating_sub(from))
}

type SharedSlot = Arc<Mutex<Slot>>;

/// A run that turned the thread on, by its kernel's id (`crate::units::platform::KernelRef::id`: the same in every
/// real thread's engine of the run).
struct Run {
    id: usize,
    hooks: Hooks,
    /// The posted job's slot, until the join.
    pending: Option<SharedSlot>,
    /// The job (or a draw on main with a handed-off packet) took the second half: its call on main is skipped.
    second_taken: bool,
    /// A save or a load started: serial until the next OnIdle.
    save_or_load: bool,
    /// A job was posted in the world pass that is still running on main (until [`world_pass_end`]).
    in_pass: bool,
    /// Joins of posted jobs by the join point that made them (its exe address; 0 for none named), with main's
    /// waits there.
    by_point: Vec<JoinWait>,
    /// The joined jobs' own run times.
    jobs: Times,
    /// Main's time closing the packet at the joins (the own state's merge, the holds given back), part of the
    /// waits.
    closes: Times,
    /// The reasons already noted in the log (each once a run).
    noted: Vec<&'static str>,
    /// The late joins ([`set_late`]): main passes [`LATE_POINTS`] with the job still posted.
    late: bool,
    /// The job being cut or posted keeps every join ([`keep_joins`]): cleared at each cut.
    keeps: bool,
    /// What happened, for the tests: posts, frames drawn on main with a handed-off packet, joins.
    counts: Counts,
    /// Bloque 153 (port de Switch): la consulta del sol del pase que envió el job, corrida en el OnIdle siguiente.
    sol_diferido: Option<[u32; 4]>,
    /// Bloque 42 (Switch, `NVSW_COLA_AYUDANTE=1`): el resto del frame después del pase del mundo
    /// ([`set_tail`]), que el próximo trabajo corre después de las dos mitades.
    tail: Option<Tail>,
    /// El trabajo enviado se llevó la cola: el principal no la corre ([`take_tail_taken`]).
    tail_taken: bool,
    /// Bloque 49: la sección del renderizador pasada al ayudante con el trabajo (0: ninguna).
    section_handed: u32,
    /// Bloque 50: el trabajo mandado y todavía sin unir lleva la cola del frame.
    tail_in_flight: bool,
}

/// Bloque 42: el resto del frame después del pase del mundo, para el ayudante.
pub type Tail = Box<dyn FnOnce(&mut Engine) + Send>;

/// A run's counts ([`counts`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Jobs posted to the helper.
    pub posted: u64,
    /// Cuts drawn on main after all (the device cut or the post refused).
    pub on_main: u64,
    /// Frames drawn serially (a serial condition, or nothing cut).
    pub serial: u64,
    /// Joins of a posted job.
    pub joined: u64,
    /// Of those, joins made before the world pass that posted the job returned: no overlap with the frame's tail.
    pub same_pass: u64,
}

/// Times of one kind: how many, their sum and the longest (nanoseconds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    pub count: u64,
    pub total_ns: u64,
    pub max_ns: u64,
}

impl Times {
    fn add(&mut self, ns: u64) {
        self.count += 1;
        self.total_ns += ns;
        self.max_ns = self.max_ns.max(ns);
    }
}

/// Main's waits at one join point ([`join_waits`]): its exe address (0 for none named) and the waits, each from the
/// join's start to the packet closed (the job finished, the device joined, the packet closed on main).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JoinWait {
    pub at: u32,
    pub waits: Times,
    /// With the late joins ([`set_late`]): the times main passed this point with a job posted, without a join.
    pub passed: u64,
}

/// The join points main passes with the job still posted when the run's late joins are on ([`set_late`]): the
/// world accumulator's check (`00b63a90`), the sun query (`006426a0`, inside the world pass and at the end of
/// `00875110`) and the rest of the frame's draws (`00875110`: the first person, the screens and the sun through the
/// world accumulator). What main's passes there change that the drawing side reads or writes goes with the packet: the
/// lists the job draws, every word of them (`take_handed` in the draw family's cut), the batch renderers' pass type
/// ranges, the cursor arrays and the sky shader's values (own blocks), and the values the cut copies.
///
/// Still joining with the late joins on: the water's first person draw (`008746d0`), the refraction normals
/// (`00874920`) and the depth-of-field re-render (`00875e40`), whose passes draw the same skinned geometry as the job
/// (a skin's bone-matrix cache and buffer are written in place by both sides) and borrow from the texture manager's
/// pool; the frame's list reset (`00876850`), `Main::OnIdle` and the other join points. A job that copies the water
/// reflection (the pool again) keeps every join ([`keep_joins`]).
pub const LATE_POINTS: [u32; 3] = [0x00b6_3a90, 0x0064_26a0, 0x0087_5110];

/// The job being cut keeps every join point, [`LATE_POINTS`] too (the draw family's cut, for a job that uses what main's
/// passes there use with no copy of its own: the water reflection's borrow from the texture manager's pool). Cleared at
/// each cut. Nothing for a run that is not on.
pub fn keep_joins(e: &Engine) {
    with_run(e.kernel.id(), |r| r.keeps = true);
}

/// `NV_DRAW_THREAD_LATE=1` (or `on`), read once: a run that turns the drawing thread on starts with the late joins on
/// ([`set_late`]). The thread itself is a check's switch (play refuses it without `NV_DRAW_THREAD_CHECK=1`), so this one
/// is too.
fn late_from_env() -> bool {
    static LATE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LATE.get_or_init(|| {
        matches!(
            std::env::var("NV_DRAW_THREAD_LATE").as_deref(),
            Ok("1") | Ok("on")
        )
    })
}

/// Turns the late joins on or off for `e`'s run (a run that is on; tests): with them on, main passes [`LATE_POINTS`]
/// without joining the posted job, which then runs on beside the rest of the frame until the next join point.
pub fn set_late(e: &Engine, late: bool) {
    with_run(e.kernel.id(), |r| r.late = late);
}

static RUNS: Mutex<Vec<Run>> = Mutex::new(Vec::new());
/// How many runs are on: the off path's one test.
static ON: AtomicUsize = AtomicUsize::new(0);

/// Whether this build holds the drawing side's packet at all: what the draw thread (`NV_DRAW_THREAD`), the kept draw
/// records (`NV_DRAW_ITEMS`) and the detached lists (`NV_DRAW_DETACH`) read the world through. Switch, b202: not in
/// the console's build, where all three are off and asking on every read whether a packet is open was about 4.8 ms
/// of an 88 ms frame (host profile of b200). `NVSW_CAPA_DIBUJO=1` when building puts it back.
pub const PACKETS: bool =
    cfg!(not(target_os = "horizon")) || option_env!("NVSW_CAPA_DIBUJO").is_some();
/// How many runs have a job posted and not joined: the join points' one test.
static POSTED: AtomicUsize = AtomicUsize::new(0);

fn runs() -> MutexGuard<'static, Vec<Run>> {
    RUNS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_run<R>(id: usize, f: impl FnOnce(&mut Run) -> R) -> Option<R> {
    runs().iter_mut().find(|r| r.id == id).map(f)
}

/// Turns the drawing thread on for `e`'s run, with `hooks` (the host's fixes row, before the first frame). A second
/// call replaces the hooks.
pub fn turn_on(e: &Engine, hooks: Hooks) {
    let id = e.kernel.id();
    let mut runs = runs();
    if let Some(run) = runs.iter_mut().find(|r| r.id == id) {
        run.hooks = hooks;
        return;
    }
    runs.push(Run {
        id,
        hooks,
        pending: None,
        second_taken: false,
        save_or_load: false,
        in_pass: false,
        by_point: Vec::new(),
        jobs: Times::default(),
        closes: Times::default(),
        noted: Vec::new(),
        late: late_from_env(),
        keeps: false,
        counts: Counts::default(),
        sol_diferido: None,
        tail: None,
        tail_taken: false,
        section_handed: 0,
        tail_in_flight: false,
    });
    ON.fetch_add(1, Relaxed);
}

/// Turns it off for `e`'s run (tests; a run's end). A job still posted is joined first.
pub fn turn_off(e: &mut Engine) {
    finish(e);
    let id = e.kernel.id();
    let mut runs = runs();
    let before = runs.len();
    runs.retain(|r| r.id != id);
    if runs.len() != before {
        ON.fetch_sub(1, Relaxed);
    }
}

/// Whether the drawing thread is on for `e`'s run.
pub fn is_on(e: &Engine) -> bool {
    ON.load(Relaxed) != 0 && with_run(e.kernel.id(), |_| ()).is_some()
}

/// The run's counts (zero when it is off).
pub fn counts(e: &Engine) -> Counts {
    with_run(e.kernel.id(), |r| r.counts).unwrap_or_default()
}

/// Whether `e`'s run has a job posted and not joined.
pub fn posted(e: &Engine) -> bool {
    POSTED.load(Relaxed) != 0 && with_run(e.kernel.id(), |r| r.pending.is_some()).unwrap_or(false)
}

/// The world pass's call of the first half, `00b6ba20(camera, accumulator, third)`; `overlay` is the world pass's
/// own word that draws the interface between the halves. Off: that call.
#[inline]
pub fn first_half(e: &mut Engine, camera: u32, accumulator: u32, third: u32, overlay: u8) {
    if ON.load(Relaxed) == 0 {
        call_first(e, camera, accumulator, third);
        return;
    }
    first_half_on(e, camera, accumulator, third, overlay);
}

/// The world pass's call of the second half, `00b6b930(camera, accumulator, third)`: skipped when the posted job
/// (or a draw on main with a handed-off packet) took it. Off: that call.
#[inline]
pub fn second_half(e: &mut Engine, camera: u32, accumulator: u32, third: u32) {
    if ON.load(Relaxed) != 0 {
        let taken = with_run(e.kernel.id(), |r| std::mem::take(&mut r.second_taken));
        if taken == Some(true) {
            return;
        }
    }
    call_second(e, camera, accumulator, third);
}

/// The world draw's first half called on `e`'s thread, timed (`NV_STAGE_TIME`).
#[inline]
fn call_first(e: &mut Engine, camera: u32, accumulator: u32, third: u32) {
    let _time = stage_time::scope(Column::WorldDrawFirst);
    let _direct = real_threads::DirectHalf::begin(e);
    let section = crate::native_draw::Section::begin(e, ON.load(Relaxed) != 0);
    e.call(WORLD_DRAW_FIRST, &args![camera, accumulator, third]);
    section.end(e);
}

/// The world draw's second half called on `e`'s thread, timed (`NV_STAGE_TIME`).
#[inline]
fn call_second(e: &mut Engine, camera: u32, accumulator: u32, third: u32) {
    let _time = stage_time::scope(Column::WorldDrawSecond);
    let _direct = real_threads::DirectHalf::begin(e);
    let section = crate::native_draw::Section::begin(e, ON.load(Relaxed) != 0);
    e.call(WORLD_DRAW_SECOND, &args![camera, accumulator, third]);
    section.end(e);
}

/// Main's wait for the drawing job at a join point: the job joined, the device joined, the packet closed on main.
/// Nothing on the drawing helper, or when the run has no job posted. A panic of the job's comes back here, after
/// the device's join.
#[inline]
pub fn finish(e: &mut Engine) {
    finish_at(e, 0);
}

/// [`finish`] at the entry of the exe function `at` (counted by join point: [`joins_by_point`]).
#[inline]
pub fn finish_at(e: &mut Engine, at: u32) {
    if POSTED.load(Relaxed) == 0 {
        return;
    }
    finish_posted(e, at);
}

static DEFERRED: std::sync::Mutex<Vec<Tail>> = std::sync::Mutex::new(Vec::new());

fn lock_deferred() -> std::sync::MutexGuard<'static, Vec<Tail>> {
    DEFERRED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Bloque 58: en el ayudante, `f` corre en el principal en la unión del trabajo en curso, después de
/// los comandos del ayudante (la presentación del final del frame: el lado del dibujo no presenta).
pub fn defer_to_join(f: Tail) {
    lock_deferred().push(f);
}

/// Bloque 57: lo que el principal le suma al trabajo en curso después de la cola ([`append_to_job`]) y si
/// ya no suma más ([`seal_job`]). Un solo trabajo a la vez en el proceso.
struct Extras {
    queue: std::collections::VecDeque<Tail>,
    sealed: bool,
}

static EXTRAS: std::sync::Mutex<Extras> = std::sync::Mutex::new(Extras {
    queue: std::collections::VecDeque::new(),
    sealed: true,
});
static EXTRAS_MOVED: std::sync::Condvar = std::sync::Condvar::new();

fn extras() -> std::sync::MutexGuard<'static, Extras> {
    EXTRAS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Bloque 57: `NVSW_FIN_AYUDANTE=1`, el final del frame (lo que sigue al render en `0086ff70`) va al
/// trabajo en curso cuando lleva la cola.
fn frame_end_wanted() -> bool {
    static V: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
    switch_on("NVSW_FIN_AYUDANTE", &V)
}

/// Bloque 57: si el final del frame va al ayudante (pedido y con una cola en curso).
pub fn frame_end_to_helper(e: &Engine) -> bool {
    !real_threads::on_draw_helper() && frame_end_wanted() && tail_in_flight(e)
}

/// Bloque 57: suma `f` al trabajo en curso; el ayudante lo corre después de la cola, en orden.
pub fn append_to_job(_e: &Engine, f: Tail) {
    extras().queue.push_back(f);
    EXTRAS_MOVED.notify_all();
}

/// Bloque 57: el principal ya no suma nada al trabajo en curso.
pub fn seal_job(_e: &Engine) {
    extras().sealed = true;
    EXTRAS_MOVED.notify_all();
}

/// Bloque 57: en el ayudante, después de la cola: lo que el principal suma, hasta el sello (o 3 s, con
/// un aviso: el principal nunca selló), fuera del código del juego mientras espera.
fn run_extras(w: &mut Engine) {
    loop {
        let next = real_threads::outside_guest(w, || {
            let mut g = extras();
            loop {
                if let Some(f) = g.queue.pop_front() {
                    return Some(f);
                }
                if g.sealed {
                    return None;
                }
                let (ng, t) = EXTRAS_MOVED
                    .wait_timeout(g, std::time::Duration::from_secs(3))
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                g = ng;
                if t.timed_out() && g.queue.is_empty() && !g.sealed {
                    eprintln!("NV_DRAW_THREAD: bloque 57: 3 s sin sello del principal; el trabajo sigue");
                    return None;
                }
            }
        });
        match next {
            Some(f) => f(w),
            None => return,
        }
    }
}

/// Bloque 57: si `NVSW_CANDADO_COMPARTIDO=1` (leído una vez): sin él, las secciones críticas siguen con su cuenta
/// sin atómicos (el camino caliente de siempre).
pub fn lock_sharing_on() -> bool {
    static V: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
    switch_on("NVSW_CANDADO_COMPARTIDO", &V)
}

/// Bloque 57: `NVSW_CANDADO_COMPARTIDO=1`, el principal entra como reentrada al candado `section` que
/// tiene el ayudante cuando es el del frame del renderizador pasado con el trabajo en curso.
pub fn lock_shared_with_main(e: &Engine, section: u32) -> bool {
    !real_threads::on_draw_helper()
        && lock_sharing_on()
        && with_run(e.kernel.id(), |r| r.tail_in_flight && r.section_handed == section)
            .unwrap_or(false)
}

/// Bloque 54: si el trabajo mandado y todavía sin unir de esta corrida lleva la cola del frame.
pub fn tail_in_flight(e: &Engine) -> bool {
    with_run(e.kernel.id(), |r| r.tail_in_flight).unwrap_or(false)
}

/// Bloque 50: si hay un trabajo del ayudante mandado y todavía sin unir (en cualquier corrida).
#[inline]
pub fn job_in_flight() -> bool {
    POSTED.load(Relaxed) != 0
}

/// Bloque 50 (Switch): `NVSW_UNION_CANDADO=1`, con la cola del frame en el ayudante, la entrada del
/// principal al candado del renderizador (`[011f4748] + 0x80`) es un punto de unión: en el orden
/// del original ese candado lo toma después del dibujo, así que el dibujo ya terminó.
pub fn join_at_renderer_lock(e: &mut Engine, section: u32) {
    static V: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
    if real_threads::on_draw_helper() || !switch_on("NVSW_UNION_CANDADO", &V) {
        return;
    }
    let renderer = e.mem.u32(RENDERER);
    if renderer == 0 || section != renderer.wrapping_add(RENDERER_LOCK) {
        return;
    }
    if !with_run(e.kernel.id(), |r| r.tail_in_flight).unwrap_or(false) {
        return;
    }
    finish_at(e, section);
}

/// `Main::OnIdle`'s entry.
pub const ON_IDLE: u32 = 0x0086_e650;

/// Bloque 42 (Switch): `NVSW_COLA_AYUDANTE=1`, el resto del frame después del pase del mundo va al
/// trabajo del ayudante ([`set_tail`]); `NVSW_UNION_TARDIA=1`, además el principal no se une en
/// `OnIdle` sino en la próxima unión (la entrada de `008706b0`, después de la lógica del frame
/// siguiente), y la consulta del sol diferida corre ahí ([`late_idle`]).
fn switch_on(name: &str, cell: &std::sync::atomic::AtomicU8) -> bool {
    let mut v = cell.load(Relaxed);
    if v == 2 {
        v = u8::from(std::env::var(name).is_ok_and(|v| v.trim() == "1"));
        cell.store(v, Relaxed);
        eprintln!("NV_DRAW_THREAD: bloque 42: {name} = {}", v == 1);
    }
    v == 1
}

/// `NVSW_COLA_AYUDANTE`: 0 apagado, 1 toda la cola (`1`), 2 sólo la parte 3D (`3d`, bloque 43).
fn tail_mode() -> u8 {
    static V: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(9);
    let mut v = V.load(Relaxed);
    if v == 9 {
        v = match std::env::var("NVSW_COLA_AYUDANTE").as_deref().map(str::trim) {
            Ok("1") => 1,
            Ok("3d") => 2,
            _ => 0,
        };
        V.store(v, Relaxed);
        eprintln!("NV_DRAW_THREAD: bloque 43: NVSW_COLA_AYUDANTE modo {v}");
    }
    v
}

/// Bloque 55: `NVSW_COLA_HASTA=K` (0..=5): al ayudante van los pasos de la parte 3D de la cola
/// anteriores a `K`; el principal se une y hace el resto (para encontrar qué paso deja el 3D negro).
pub fn tail_cut() -> Option<u8> {
    static V: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(99);
    let mut v = V.load(Relaxed);
    if v == 99 {
        v = std::env::var("NVSW_COLA_HASTA")
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .filter(|k| *k <= 5)
            .unwrap_or(98);
        V.store(v, Relaxed);
        eprintln!("NV_DRAW_THREAD: bloque 55: NVSW_COLA_HASTA {v}");
    }
    (v <= 5).then_some(v)
}

/// Bloque 42: si el principal tiene que dejar la cola del frame pedida para el ayudante.
pub fn tail_wanted(e: &Engine) -> bool {
    ON.load(Relaxed) != 0 && (tail_mode() != 0 || tail_cut().is_some()) && is_on(e)
}

/// Bloque 43: con `NVSW_COLA_AYUDANTE=3d`, al ayudante va sólo la parte 3D de la cola; la interfaz,
/// los márgenes y el cierre del frame quedan en el principal.
pub fn tail_3d_only() -> bool {
    tail_mode() == 2
}

fn late_join() -> bool {
    static V: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
    switch_on("NVSW_UNION_TARDIA", &V)
}

/// Bloque 42: deja pedida la cola del frame; el próximo trabajo enviado la corre después de las dos
/// mitades. Si no se envía ninguno (frame en serie, ayudante ocupado), [`take_tail_taken`] da falso
/// y el principal la corre como siempre.
pub fn set_tail(e: &mut Engine, tail: Tail) {
    with_run(e.kernel.id(), |r| {
        r.tail = Some(tail);
        r.tail_taken = false;
    });
}

/// Bloque 42: si el trabajo enviado en este pase se llevó la cola (y la pedida que sobró, fuera).
pub fn take_tail_taken(e: &mut Engine) -> bool {
    with_run(e.kernel.id(), |r| {
        r.tail = None;
        std::mem::take(&mut r.tail_taken)
    })
    .unwrap_or(false)
}

/// Bloque 42: con `NVSW_UNION_TARDIA=1`, la consulta del sol diferida, después de la unión de
/// `008706b0` (el principal ya no se une en `OnIdle`).
pub fn late_idle(e: &mut Engine) {
    if ON.load(Relaxed) == 0 || !late_join() {
        return;
    }
    let sol = with_run(e.kernel.id(), |r| r.sol_diferido.take()).flatten();
    if let Some([object, flag, accumulator, root_child]) = sol {
        e.call(SUN_QUERY, &args![object, flag, accumulator, root_child]);
    }
}

/// `Main::OnIdle`'s entry (`0086e650`): [`finish`], and a save's or a load's serial frames end.
#[inline]
pub fn idle(e: &mut Engine) {
    if ON.load(Relaxed) == 0 {
        return;
    }
    if late_join() && posted(e) {
        with_run(e.kernel.id(), |r| r.save_or_load = false);
        return;
    }
    finish_at(e, ON_IDLE);
    let sol = with_run(e.kernel.id(), |r| {
        r.save_or_load = false;
        r.sol_diferido.take()
    })
    .flatten();
    if let Some([object, flag, accumulator, root_child]) = sol {
        e.call(SUN_QUERY, &args![object, flag, accumulator, root_child]);
    }
}

/// La consulta de oclusión del sol (`006426a0`) al final del pase del mundo.
pub const SUN_QUERY: u32 = 0x0064_26a0;

/// Bloque 153 (port de Switch): con un job del hilo de dibujo pendiente, la consulta del sol del final del pase
/// del mundo (`006426a0`, que entra como punto de unión y hacía esperar a main ahí mismo, sin solapar nada) se
/// guarda y se corre en el OnIdle siguiente, después de unir el job. `true`: quedó guardada (main no la llama).
/// `NVSW_SOL_DIFERIDO=0` la deja como antes.
pub fn diferir_sol(e: &mut Engine, args4: [u32; 4]) -> bool {
    use std::sync::atomic::AtomicU8;
    static PEDIDO: AtomicU8 = AtomicU8::new(2);
    if ON.load(Relaxed) == 0 {
        return false;
    }
    let mut pedido = PEDIDO.load(Relaxed);
    if pedido == 2 {
        pedido = u8::from(std::env::var("NVSW_SOL_DIFERIDO").map_or(true, |v| v.trim() != "0"));
        PEDIDO.store(pedido, Relaxed);
        eprintln!("NV_DRAW_THREAD: bloque 153: consulta del sol diferida al OnIdle: {}", pedido == 1);
    }
    if pedido == 0 {
        return false;
    }
    with_run(e.kernel.id(), |r| {
        if r.pending.is_some() {
            r.sol_diferido = Some(args4);
            true
        } else {
            false
        }
    })
    .unwrap_or(false)
}

/// A save's or a load's entry (`at`): [`finish`], and the world pass draws on main until the next OnIdle (a save's
/// screenshot and a load's frames run the draw sequence inside it).
#[inline]
pub fn save_or_load(e: &mut Engine, at: u32) {
    if ON.load(Relaxed) == 0 {
        return;
    }
    finish_at(e, at);
    with_run(e.kernel.id(), |r| r.save_or_load = true);
}

/// The world pass's end (`00873200` returning): a join after this one overlapped the frame's tail.
#[inline]
pub fn world_pass_end(e: &mut Engine) {
    if ON.load(Relaxed) == 0 {
        return;
    }
    with_run(e.kernel.id(), |r| r.in_pass = false);
}

/// The run's joins of posted jobs by join point (exe address, count), in the order first seen.
pub fn joins_by_point(e: &Engine) -> Vec<(u32, u64)> {
    with_run(e.kernel.id(), |r| {
        r.by_point.iter().map(|j| (j.at, j.waits.count)).collect()
    })
    .unwrap_or_default()
}

/// The run's waits at each join point, in the order first seen.
pub fn join_waits(e: &Engine) -> Vec<JoinWait> {
    with_run(e.kernel.id(), |r| r.by_point.clone()).unwrap_or_default()
}

/// The run's joined jobs' own run times (on the helper).
pub fn job_times(e: &Engine) -> Times {
    with_run(e.kernel.id(), |r| r.jobs).unwrap_or_default()
}

/// The run's times closing the packet at the joins (part of [`join_waits`]).
pub fn close_times(e: &Engine) -> Times {
    with_run(e.kernel.id(), |r| r.closes).unwrap_or_default()
}

/// How often (in posts) the run's overlap counts are printed.
const COUNTS_EVERY: u64 = 600;

#[cold]
#[inline(never)]
fn finish_posted(e: &mut Engine, at: u32) {
    if real_threads::on_draw_helper() {
        return;
    }
    let id = e.kernel.id();
    let Some((slot, hooks, section)) = with_run(id, |r| {
        if r.late && !r.keeps && r.pending.is_some() && LATE_POINTS.contains(&at) {
            point(r, at).passed += 1;
            return None;
        }
        let slot = r.pending.take()?;
        let section = std::mem::take(&mut r.section_handed);
        r.tail_in_flight = false;
        r.counts.joined += 1;
        if std::mem::take(&mut r.in_pass) {
            r.counts.same_pass += 1;
        }
        Some((slot, r.hooks, section))
    })
    .flatten() else {
        return;
    };
    POSTED.fetch_sub(1, Relaxed);
    // Bloque 57: la unión sella el trabajo (el ayudante no espera más agregados).
    seal_job(e);
    let start = Instant::now();
    let joined =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (hooks.device_finish)(e)));
    if section != 0 {
        real_threads::take_section_back_from_draw_helper(e, section);
    }
    // Bloque 58: lo que el ayudante dejó para después de la unión (la presentación: el lado del dibujo no
    // presenta), en el principal, después de sus comandos.
    let deferred = std::mem::take(&mut *lock_deferred());
    for f in deferred {
        f(e);
    }
    let (back, job_ns, clock_moved, ends_at_post) = {
        let mut s = lock_slot(&slot);
        (
            s.back.take(),
            s.job_ns,
            s.clock_moved_us.take(),
            s.frame_ends_at_post,
        )
    };
    if let Some(us) = clock_moved {
        e.advance_clock_for_join(us, ends_at_post);
    }
    // A stopped job's packet is closed here too, on main after the job has ended (the drawing side hands it back with
    // the stop instead of closing it beside main): what the draw did up to its stop lands as serially, and the stop
    // comes back after.
    let mut close_ns = None;
    if let Some(packet) = back {
        let closing = Instant::now();
        (hooks.join)(e, packet);
        close_ns = joined.is_ok().then(|| closing.elapsed().as_nanos() as u64);
    }
    let wait_ns = start.elapsed().as_nanos() as u64;
    with_run(id, |r| {
        point(r, at).waits.add(wait_ns);
        if let Some(ns) = job_ns.filter(|_| joined.is_ok()) {
            r.jobs.add(ns);
        }
        if let Some(ns) = close_ns {
            r.closes.add(ns);
        }
    });
    stage_time::join_wait(at, wait_ns);
    if let Err(payload) = joined {
        std::panic::resume_unwind(payload);
    }
}

/// The run's counts for join point `at`, made the first time it is seen.
fn point(r: &mut Run, at: u32) -> &mut JoinWait {
    let i = match r.by_point.iter().position(|j| j.at == at) {
        Some(i) => i,
        None => {
            r.by_point.push(JoinWait {
                at,
                ..JoinWait::default()
            });
            r.by_point.len() - 1
        }
    };
    &mut r.by_point[i]
}

fn lock_slot(slot: &SharedSlot) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The word at `addr`, 0 where nothing is mapped (the serial tests read exe globals a test world may not map).
fn peek_u32(e: &Engine, addr: u32) -> u32 {
    let mut b = [0u8; 4];
    e.mem
        .try_read(addr, &mut b)
        .map_or(0, |()| u32::from_le_bytes(b))
}

fn peek_u8(e: &Engine, addr: u32) -> u8 {
    let mut b = [0u8; 1];
    e.mem.try_read(addr, &mut b).map_or(0, |()| b[0])
}

/// Why this frame's world draw stays on main, from the game's state, or `None`.
fn serial_reason(e: &Engine, run_save_or_load: bool, overlay: u8) -> Option<&'static str> {
    if overlay != 0 {
        return Some("the interface is drawn between the world draw's halves");
    }
    if peek_u32(e, VATS + VATS_MODE) != 0 {
        return Some("V.A.T.S.");
    }
    let navmesh = peek_u32(e, NAVMESH_RENDER);
    if navmesh != 0 && peek_u8(e, navmesh.wrapping_add(NAVMESH_DRAWING)) != 0 {
        return Some("the navmesh is drawn");
    }
    if peek_u32(e, LOADING_MENU) != 0 {
        return Some("the loading menu is up");
    }
    if run_save_or_load {
        return Some("a save or a load is in progress");
    }
    None
}

/// The run's device (`[[011f4748]+0x288]`).
fn device(e: &Engine) -> u32 {
    let renderer = peek_u32(e, RENDERER);
    if renderer == 0 {
        return 0;
    }
    peek_u32(e, renderer.wrapping_add(RENDERER_DEVICE))
}

/// Notes `reason` in the log once a run, and counts a serial frame.
fn serial(
    e: &mut Engine,
    id: usize,
    reason: Option<&'static str>,
    camera: u32,
    accumulator: u32,
    third: u32,
) {
    with_run(id, |r| {
        r.counts.serial += 1;
        // Bloque 152 (port de Switch): el reparto cada 600 frames en serie, también sin motivo anotado.
        if r.counts.serial % 600 == 1 {
            eprintln!(
                "NV_DRAW_THREAD: bloque 152: posted {}, drawn on main {}, serial {}",
                r.counts.posted, r.counts.on_main, r.counts.serial
            );
        }
        if let Some(reason) = reason {
            if !r.noted.contains(&reason) {
                r.noted.push(reason);
                eprintln!(
                    "NV_DRAW_THREAD: the world drawn on main (first time this run): {reason}"
                );
            }
        }
    });
    call_first(e, camera, accumulator, third);
}

#[cold]
#[inline(never)]
fn first_half_on(e: &mut Engine, camera: u32, accumulator: u32, third: u32, overlay: u8) {
    let id = e.kernel.id();
    let Some((hooks, save_or_load)) = with_run(id, |r| (r.hooks, r.save_or_load)) else {
        {
            use std::sync::atomic::AtomicU64;
            static SIN_RUN: AtomicU64 = AtomicU64::new(0);
            let n = SIN_RUN.fetch_add(1, Relaxed) + 1;
            if n <= 3 || n % 600 == 0 {
                eprintln!("NV_DRAW_THREAD: bloque 152: el hilo {id} no tiene corrida registrada ({n} veces)");
            }
        }
        call_first(e, camera, accumulator, third);
        return;
    };
    // A job still posted (a world pass twice in one frame): joined first, so one cut is open at a time.
    finish_at(e, WORLD_PASS);
    if let Some(reason) = serial_reason(e, save_or_load, overlay).or_else(|| (hooks.serial)(e)) {
        return serial(e, id, Some(reason), camera, accumulator, third);
    }
    if !real_threads::draw_post_ready(e) {
        return serial(
            e,
            id,
            Some("the drawing helper takes no job now"),
            camera,
            accumulator,
            third,
        );
    }
    let stepped = e.real.is_none();
    with_run(id, |r| r.keeps = false);
    let Some(packet) = (hooks.cut)(e, camera, accumulator, stepped) else {
        return serial(e, id, None, camera, accumulator, third);
    };
    let device = device(e);
    if !(hooks.device_cut)(e, device) {
        return draw_on_main(e, id, hooks, packet, camera, accumulator, third);
    }
    let slot: SharedSlot = Arc::new(Mutex::new(Slot {
        packet: Some(packet),
        back: None,
        job_ns: None,
        clock_moved_us: None,
        frame_ends_at_post: e.repeatable_frame_ends(),
    }));
    let job_slot = slot.clone();
    let clock = clock_at_post(e);
    // Bloque 42: la cola del frame va con el trabajo (si el principal la dejó pedida).
    let tail = with_run(id, |r| r.tail.take()).flatten();
    let tail_posted = tail.is_some();
    let job: real_threads::DrawJob = Box::new(move |w: &mut Engine| {
        let start = Instant::now();
        let clock_from = clock_onto_job(w, clock);
        let Some(packet) = lock_slot(&job_slot).packet.take() else {
            (hooks.device_close)(w);
            return;
        };
        if (hooks.adopt)(w, packet).is_err() {
            (hooks.device_close)(w);
            panic!("NV_DRAW_THREAD: the drawing helper already held a packet at a new job");
        }
        // Bloque 56: con la cola, el ayudante cierra el paquete él mismo antes de correrla (el estado
        // propio de las mitades vuelve a la memoria del juego, como en el orden original: mitades →
        // cierre → cola); en el 42–55 la cola corría con el paquete abierto, leyendo los valores del
        // corte, y el principal lo cerraba en la unión, mezclando el estado (el 3D negro).
        let mut closed_here = false;
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            call_first(w, camera, accumulator, third);
            call_second(w, camera, accumulator, third);
            if let Some(tail) = tail {
                if let Some(packet) = (hooks.hand_back)(w) {
                    (hooks.join)(w, packet);
                }
                closed_here = true;
                tail(w);
                run_extras(w);
            }
        }));
        crate::conflictos::termina();
        let back = if closed_here { None } else { (hooks.hand_back)(w) };
        // The run time is in the slot before the device's close lets main's join through (counted there only when the
        // join is clean: a stop comes back at it); the frame's column takes only a job that drew to its end.
        let ns = start.elapsed().as_nanos() as u64;
        {
            let mut s = lock_slot(&job_slot);
            s.back = back;
            s.job_ns = Some(ns);
            s.clock_moved_us = clock_moved(w, clock, clock_from);
        }
        if drawn.is_ok() {
            stage_time::job(ns);
        }
        (hooks.device_close)(w);
        if let Err(payload) = drawn {
            std::panic::resume_unwind(payload);
        }
    });
    crate::conflictos::empieza();
    // Bloque 49: con la cola del frame en el trabajo, el candado del renderizador va con ella.
    // Bloque 51: los primeros 40 trabajos con la cola o sin ella, a `pases.txt`.
    {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if N.fetch_add(1, Relaxed) < 40 {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("sdmc:/switch/nv-rs-switch/pases.txt")
            {
                use std::io::Write;
                let _ = writeln!(f, "trabajo con cola {tail_posted}");
            }
        }
    }
    {
        let mut g = extras();
        g.queue.clear();
        g.sealed = !(tail_posted && frame_end_wanted());
    }
    let section = if tail_posted {
        let renderer = e.mem.u32(RENDERER);
        let a = renderer.wrapping_add(RENDERER_LOCK);
        (renderer != 0 && real_threads::hand_section_to_draw_helper(e, a)).then_some(a)
    } else {
        None
    };
    if !real_threads::post_draw(e, job) {
        crate::conflictos::termina();
        if let Some(a) = section {
            real_threads::take_section_back_from_draw_helper(e, a);
        }
        // Refused after the cut: the device's cut closed with nothing in its slot, and the halves drawn on main in
        // the serial order, with the packet that was cut.
        (hooks.device_finish)(e);
        let packet = lock_slot(&slot)
            .packet
            .take()
            .expect("a refused job never ran");
        return draw_on_main(e, id, hooks, packet, camera, accumulator, third);
    }
    let print = with_run(id, |r| {
        r.pending = Some(slot);
        r.second_taken = true;
        r.tail_taken = tail_posted;
        r.section_handed = section.unwrap_or(0);
        r.tail_in_flight = tail_posted;
        r.in_pass = true;
        r.counts.posted += 1;
        (r.counts.posted % COUNTS_EVERY == 1)
            .then(|| (r.counts, r.by_point.clone(), r.jobs, r.closes))
    })
    .flatten();
    POSTED.fetch_add(1, Relaxed);
    if let Some((c, by, jobs, closes)) = print {
        // The overlap achieved so far: joins inside the posting world pass overlapped nothing of the tail.
        let points: Vec<String> = by
            .iter()
            .map(|j| match j.passed {
                0 => format!("{:08x}:{}", j.at, j.waits.count),
                passed => format!("{:08x}:{} (passed {passed})", j.at, j.waits.count),
            })
            .collect();
        eprintln!(
            "NV_DRAW_THREAD: posted {}, joined {} ({} inside the same world pass), drawn on main {} serial {}; joins by point {}",
            c.posted,
            c.joined,
            c.same_pass,
            c.on_main,
            c.serial,
            points.join(" ")
        );
        eprintln!("NV_DRAW_THREAD: {}", times_line(&by, jobs, closes));
    }
}

/// Both halves on main with a packet main cut for a thread (the device's cut or the post refused): adopted here,
/// drawn, handed back and joined at once, in the serial order; the second half's call is then skipped.
fn draw_on_main(
    e: &mut Engine,
    id: usize,
    hooks: Hooks,
    packet: Packet,
    camera: u32,
    accumulator: u32,
    third: u32,
) {
    if (hooks.adopt)(e, packet).is_err() {
        panic!("NV_DRAW_THREAD: main already held a packet at a cut");
    }
    call_first(e, camera, accumulator, third);
    call_second(e, camera, accumulator, third);
    if let Some(back) = (hooks.hand_back)(e) {
        (hooks.join)(e, back);
    }
    with_run(id, |r| {
        r.second_taken = true;
        r.counts.on_main += 1;
        // Bloque 152 (port de Switch): cortes dibujados en main (el corte del device o el envío rechazado).
        if r.counts.on_main % 600 == 1 {
            eprintln!(
                "NV_DRAW_THREAD: bloque 152: drawn on main {}, posted {}, serial {}",
                r.counts.on_main, r.counts.posted, r.counts.serial
            );
        }
    });
}

/// The waits by point, the jobs and the closes in milliseconds (the periodic log line):
/// `waits (count/total ms/longest ms) 0086e650 n/t/l ...; job n/t/l; close n/t/l`.
pub fn times_line(by: &[JoinWait], jobs: Times, closes: Times) -> String {
    let ms = |t: &Times| {
        format!(
            "{}/{:.3}/{:.3}",
            t.count,
            t.total_ns as f64 / 1e6,
            t.max_ns as f64 / 1e6
        )
    };
    let points: Vec<String> = by
        .iter()
        .map(|j| {
            if j.passed == 0 {
                format!("{:08x} {}", j.at, ms(&j.waits))
            } else {
                format!("{:08x} {} passed {}", j.at, ms(&j.waits), j.passed)
            }
        })
        .collect();
    format!(
        "waits (count/total ms/longest ms) {}; job {}; close {}",
        points.join(" "),
        ms(&jobs),
        ms(&closes)
    )
}

#[doc(hidden)]
pub mod testing;

#[cfg(test)]
mod tests;
