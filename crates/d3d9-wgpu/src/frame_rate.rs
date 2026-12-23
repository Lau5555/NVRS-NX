//! The frame-rate counter: a small readout in the top-right corner of the game's window, the
//! port's own (not the game's), off until the player presses F11 or `Fallout.ini`'s
//! `[nv-rs Display] bShowFrameRate=1` turns it on from the start ([`show`]).
//!
//! It shows two lines: the frames a second averaged over about half a second, and the longest
//! time between two frames in about the last second ("max 9.3 ms": a stutter shows there even
//! when the average is high). It counts the frames the window was given: the time is taken on
//! the queue thread right after each frame's `present` returns, where the frame reaches the swap
//! chain ([`Meter`]), not when the game's loop turns or the render thread hands the frame on.
//!
//! It is drawn by the wgpu backend into the window's frame after the game's frame is in it and
//! after the window's capture is taken, just before the present ([`Overlay`]): it is never in the
//! back buffer, so never in an F12 report's picture, an `NV_SHOT` capture of the game's frame or
//! of the window's (`wgpu-window-N.bmp`), nor in anything the comparison tools read. Only a
//! backend on the game's window draws it (offscreen ones never do), and the real Direct3D 9
//! fallback has none.
//!
//! Off, a present costs one atomic read and a branch: nothing is measured, made or written. On,
//! each present takes one timestamp under an uncontended lock and draws one instanced quad list
//! from buffers made once; the text and its quads are made again about four times a second.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Whether the counter shows ([`show`], [`window_key`]).
static SHOWN: AtomicBool = AtomicBool::new(false);

/// Shows or hides the counter: the run's default (`Fallout.ini`'s `bShowFrameRate`), set by the
/// host before the game starts.
pub fn show(on: bool) {
    SHOWN.store(on, Ordering::Relaxed);
}

/// Whether the counter shows now.
pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// Whether a wgpu device draws the game's window, so the counter can show: set by the device that
/// owns the window ([`window_device`]). Without one (the real Direct3D 9 fallback, offscreen
/// runs) F11 is the game's like any key ([`window_key`]).
static WINDOW_DEVICES: AtomicUsize = AtomicUsize::new(0);

/// A wgpu device on the game's window was made (`true`) or dropped (`false`): counted, as a
/// device made again (a new device before the old one is dropped) keeps the counter.
pub(crate) fn window_device(made: bool) {
    if made {
        WINDOW_DEVICES.fetch_add(1, Ordering::Relaxed);
    } else if WINDOW_DEVICES.load(Ordering::Relaxed) > 0 {
        // Devices are made and dropped on the render thread, one at a time.
        WINDOW_DEVICES.fetch_sub(1, Ordering::Relaxed);
    }
}

/// As if a wgpu device drew the game's window (`true`) or none did (tests).
#[doc(hidden)]
pub fn set_window_device(on: bool) {
    WINDOW_DEVICES.store(usize::from(on), Ordering::Relaxed);
}

/// The window was activated, the display changed or the machine woke (`crate::window_changed`):
/// the time until the next frame is no frame's, as after a minimised window gave none
/// ([`Meter::no_frame`]).
static GAP: AtomicBool = AtomicBool::new(false);

pub(crate) fn gap() {
    GAP.store(true, Ordering::Relaxed);
}

/// Whether a gap ([`gap`]) came since the last call.
pub(crate) fn take_gap() -> bool {
    GAP.swap(false, Ordering::Relaxed)
}

/// `VK_F11`: the counter's key. The game has no default use for it (its quick save and load are
/// F5 and F9, the Pip-Boy's pages F1 to F3), and Windows does not take it as it takes F10.
pub const KEY: usize = 0x7a;

/// `WM_KEYDOWN`, `WM_KEYUP`, `WM_SYSKEYDOWN`, `WM_SYSKEYUP`.
const KEY_MESSAGES: [u32; 4] = [0x100, 0x101, 0x104, 0x105];

/// A key message of the game's window (`message`, `wparam`, `lparam` as the window procedure
/// gets them; `shift`: a Shift key is held): true when it is the counter's key, which then goes no
/// further (the game never sees it go down or up). Its first press toggles the counter, or with
/// Shift switches the new lighting ([`key`]); the repeats Windows sends while it is held (bit 30 of
/// `lparam`, the key was already down) and its release change nothing. While no wgpu device draws
/// the game's window ([`window_device`]: the real Direct3D 9 fallback has no counter) F11 is not
/// taken: false, and it reaches the game.
pub fn window_key(message: u32, wparam: usize, lparam: isize, shift: bool) -> bool {
    if wparam != KEY || !KEY_MESSAGES.contains(&message) {
        return false;
    }
    let down = message == 0x100 || message == 0x104;
    key(down, lparam & (1 << 30) != 0, shift)
}

/// The counter's key (F11) went down (`repeat`: again while held) or up, from any window layer
/// (the Win32 window's messages through [`window_key`], another layer's key events by its own
/// key codes), `shift` while a Shift key is held: true when it is taken, and so goes no further.
/// Its first press toggles the counter; with Shift, while the new lighting can be switched
/// (`crate::scene_light::switch_key`), it switches the new lighting instead (F11 is the port's
/// key either way, so Shift+F11 takes nothing more from the game or from mods). Repeats and the
/// release change nothing. While no wgpu device draws the game's window ([`window_device`]) it is
/// not taken: false, and it reaches the game.
pub fn key(down: bool, repeat: bool, shift: bool) -> bool {
    if WINDOW_DEVICES.load(Ordering::Relaxed) == 0 {
        return false;
    }
    if down && !repeat && !(shift && crate::scene_light::switch_key().is_some()) {
        SHOWN.fetch_xor(true, Ordering::Relaxed);
    }
    true
}

/// How often the numbers are made again; the average is over the last two such periods, the
/// slowest frame over the last four.
const PERIOD: Duration = Duration::from_millis(250);
const AVERAGED: usize = 2;
const KEPT: usize = 4;

/// One period's frames: how many, their time in all, the longest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Period {
    frames: u32,
    time: Duration,
    longest: Duration,
}

/// What the counter shows: frames a second (whole) and the slowest frame in tenths of a
/// millisecond.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Readout {
    pub fps: u32,
    pub slowest_tenths_ms: u32,
}

/// The presented frames' times: no allocation, a fixed amount of work per frame.
#[derive(Debug, Default)]
pub struct Meter {
    last: Option<Instant>,
    open: Period,
    /// The closed periods, newest at `at - 1` (a ring), `filled` of them.
    done: [Period; KEPT],
    at: usize,
    filled: usize,
    readout: Option<Readout>,
    /// Counts the readouts made: the drawing makes its text again when this changes.
    generation: u64,
    /// Counts the presents timed, kept through a reset (tests: none while the counter is off).
    presents: u64,
}

impl Meter {
    /// A frame reached the swap chain at `now`.
    pub fn presented(&mut self, now: Instant) {
        self.presents += 1;
        if let Some(last) = self.last {
            self.frame(now.saturating_duration_since(last));
        }
        self.last = Some(now);
    }

    /// A frame `time` after the one before.
    pub fn frame(&mut self, time: Duration) {
        let p = &mut self.open;
        p.frames += 1;
        p.time += time;
        p.longest = p.longest.max(time);
        if p.time < PERIOD {
            return;
        }
        self.done[self.at] = std::mem::take(&mut self.open);
        self.at = (self.at + 1) % KEPT;
        self.filled = (self.filled + 1).min(KEPT);
        let newest =
            |n: usize| (1..=n.min(self.filled)).map(|i| self.done[(self.at + KEPT - i) % KEPT]);
        let (frames, nanos) = newest(AVERAGED).fold((0u128, 0u128), |(f, t), p| {
            (f + u128::from(p.frames), t + p.time.as_nanos())
        });
        let longest = newest(KEPT).map(|p| p.longest).max().unwrap_or_default();
        // Rounded to the nearest, halves up.
        let fps = (frames * 2_000_000_000 + nanos) / (2 * nanos.max(1));
        let tenths = (longest.as_nanos() + 50_000) / 100_000;
        self.readout = Some(Readout {
            fps: fps.min(99_999) as u32,
            slowest_tenths_ms: tenths.min(99_999) as u32,
        });
        self.generation += 1;
    }

    /// Everything forgotten: the counter was just turned on, and the time since the last frame
    /// it saw is not a frame's.
    pub fn reset(&mut self) {
        let generation = self.generation + 1;
        *self = Meter {
            generation,
            presents: self.presents,
            ..Meter::default()
        };
    }

    /// The window took no frame (minimised, sized to nothing, lost) or was away ([`gap`]): the
    /// next present only starts the clock, so the time away is not shown as a slow frame. A frame
    /// the game itself was slow to give (a load, a stall) still counts in full: the player saw it.
    pub fn no_frame(&mut self) {
        self.last = None;
    }

    /// The presents timed so far (tests).
    pub fn presents(&self) -> u64 {
        self.presents
    }

    /// The numbers to show (none until the first period ends) and their generation.
    pub fn readout(&self) -> (Option<Readout>, u64) {
        (self.readout, self.generation)
    }
}

/// One line of the readout, made without allocating.
#[derive(Clone, Copy, Default)]
pub struct Line {
    bytes: [u8; 16],
    len: usize,
}

impl Line {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

impl std::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.len + s.len();
        if end > self.bytes.len() {
            return Err(std::fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// The readout's two lines: "144 fps" and "max 9.3 ms".
pub fn lines(r: Readout) -> [Line; 2] {
    use std::fmt::Write;
    let (mut a, mut b) = (Line::default(), Line::default());
    let _ = write!(a, "{} fps", r.fps);
    let t = r.slowest_tenths_ms;
    let _ = write!(b, "max {}.{} ms", t / 10, t % 10);
    [a, b]
}

/// The characters the readout uses, in the glyph strip's order (a space is drawn as nothing).
const GLYPHS: &str = "0123456789.fpsmax";

/// The most quads one readout takes: the plate and two lines of at most 16 characters.
const MAX_QUADS: usize = 1 + 2 * 16;
/// A quad: its rectangle in clip space (x, y, width, height), the glyph strip's part it shows
/// (u, v, width, height; u below 0: no texture, the plate), its colour.
const QUAD_FLOATS: usize = 12;
const QUAD_BYTES: usize = QUAD_FLOATS * 4;

/// The quads for `lines` in a `width` by `height` window with glyph cells `cell` (width, height
/// in pixels) of the strip: the dark plate, then each character right-aligned in the top-right
/// corner. Returns how many of `out` were written.
fn layout(
    lines: &[Line; 2],
    (width, height): (u32, u32),
    cell: (u32, u32),
    out: &mut [[f32; QUAD_FLOATS]; MAX_QUADS],
) -> usize {
    let (fw, fh) = (width.max(1) as f32, height.max(1) as f32);
    let (cw, ch) = (cell.0 as f32, cell.1 as f32);
    let count = GLYPHS.chars().count() as f32;
    let pad = (ch / 3.0).round();
    let margin = (ch / 2.0).round();
    let widest = lines.iter().map(|l| l.len).max().unwrap_or(0) as f32;
    let plate = [
        fw - margin - widest * cw - 2.0 * pad,
        margin,
        widest * cw + 2.0 * pad,
        2.0 * ch + 2.0 * pad,
    ];
    let clip = |[x, y, w, h]: [f32; 4]| {
        [
            x / fw * 2.0 - 1.0,
            1.0 - (y + h) / fh * 2.0,
            w / fw * 2.0,
            h / fh * 2.0,
        ]
    };
    let mut n = 0;
    let mut push = |rect: [f32; 4], uv: [f32; 4], colour: [f32; 4]| {
        let mut q = [0.0; QUAD_FLOATS];
        q[..4].copy_from_slice(&clip(rect));
        q[4..8].copy_from_slice(&uv);
        q[8..].copy_from_slice(&colour);
        out[n] = q;
        n += 1;
    };
    push(plate, [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.6]);
    for (row, line) in lines.iter().enumerate() {
        let right = fw - margin - pad;
        let y = margin + pad + row as f32 * ch;
        for (i, c) in line.as_str().chars().enumerate() {
            let Some(g) = GLYPHS.chars().position(|x| x == c) else {
                continue;
            };
            let x = right - (line.len - i) as f32 * cw;
            push(
                [x, y, cw, ch],
                [g as f32 / count, 0.0, 1.0 / count, 1.0],
                [1.0, 1.0, 0.9, 1.0],
            );
        }
    }
    n
}

/// The glyphs' height for a window `height` pixels high: about a 45th of it, from 14 to 48
/// pixels, whatever the game's own interface size.
pub(crate) fn glyph_height(height: u32) -> u32 {
    (height / 45).clamp(14, 48)
}

const SHADER: &str = "
struct Q { rect: vec4<f32>, uv: vec4<f32>, colour: vec4<f32> }
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
@group(0) @binding(2) var<storage, read> qs: array<Q>;
struct V {
    @builtin(position) p: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) plate: f32,
}
@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> V {
    let q = qs[n];
    let c = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    var v: V;
    v.p = vec4<f32>(q.rect.xy + c * q.rect.zw, 0.0, 1.0);
    v.uv = q.uv.xy + vec2<f32>(c.x, 1.0 - c.y) * q.uv.zw;
    v.colour = q.colour;
    v.plate = select(0.0, 1.0, q.uv.x < 0.0);
    return v;
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let a = textureSample(t, s, v.uv).a;
    return vec4<f32>(v.colour.rgb, v.colour.a * mix(a, 1.0, v.plate));
}
";

/// The counter's drawing on one device and window format: its pipeline, the quads' buffer and
/// the glyph strip, made once (the strip again when the window's height changes its size).
pub(crate) struct Overlay {
    pipeline: wgpu::RenderPipeline,
    /// The window format the pipeline is made for.
    pub(crate) format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    quads: wgpu::Buffer,
    /// The glyph strip's height and cell, and the bind group on it.
    strip: Option<(u32, (u32, u32), wgpu::BindGroup)>,
    /// What the quads were last made for: the readout's generation and the window's size.
    made_for: Option<(u64, (u32, u32))>,
    count: u32,
    /// Times drawn (tests).
    pub(crate) drawn: u64,
    /// El panel de ajustes ([`panel`]): sus quads y la imagen de su texto, con el hash que la hizo
    /// (el texto solo se rasteriza cuando cambia: elegir o cambiar un valor).
    panel_quads: wgpu::Buffer,
    panel_image: Option<(u64, (u32, u32), wgpu::BindGroup)>,
    /// The notes, made ahead ([`Overlay::prepare_notes`]).
    notes: Option<Notes>,
}

/// Los quads del panel ([`panel`]): el velo de toda la ventana, su recuadro y su texto.
const PANEL_QUADS: usize = 3;

/// How long a note shows after it is given ([`Overlay::draw_note`]: the new lighting's switch).
pub const NOTE_TIME: Duration = Duration::from_secs(3);

/// Whether a note given to show until `until` shows at `now`.
pub(crate) fn note_shows(until: std::time::Instant, now: std::time::Instant) -> bool {
    now < until
}

/// The notes' drawing, made ahead for one glyph height (on a thread of the device's, with the
/// overlay: no frame makes a texture or a bind group for a note): each text's image size and the
/// bind group on its image, its quads' buffer and the plate and text quads it was last written for
/// (the text, the window's size, whether the counter showed above it).
struct Notes {
    glyph: u32,
    texts: Vec<(&'static str, (u32, u32), wgpu::BindGroup)>,
    quads: wgpu::Buffer,
    written: Option<(&'static str, (u32, u32), bool)>,
}

/// A note's two quads in a `width` by `height` window: its dark plate and its text (`text`: the
/// text image's width and height in pixels), right-aligned with the counter's plate in the
/// top-right corner, glyphs `glyph` pixels high: in the counter's place, or under it while the
/// counter shows (`below`).
fn note_layout(
    text: (u32, u32),
    (width, height): (u32, u32),
    glyph: u32,
    below: bool,
) -> [[f32; QUAD_FLOATS]; 2] {
    let (fw, fh) = (width.max(1) as f32, height.max(1) as f32);
    let ch = glyph as f32;
    let (tw, th) = (text.0 as f32, text.1 as f32);
    let pad = (ch / 3.0).round();
    let margin = (ch / 2.0).round();
    // The counter's plate is two lines high with its padding; the note sits a padding under it.
    let top = if below {
        margin + 2.0 * ch + 3.0 * pad
    } else {
        margin
    };
    let clip = |[x, y, w, h]: [f32; 4]| {
        [
            x / fw * 2.0 - 1.0,
            1.0 - (y + h) / fh * 2.0,
            w / fw * 2.0,
            h / fh * 2.0,
        ]
    };
    let quad = |rect: [f32; 4], uv: [f32; 4], colour: [f32; 4]| {
        let mut q = [0.0; QUAD_FLOATS];
        q[..4].copy_from_slice(&clip(rect));
        q[4..8].copy_from_slice(&uv);
        q[8..].copy_from_slice(&colour);
        q
    };
    [
        quad(
            [
                fw - margin - tw - 2.0 * pad,
                top,
                tw + 2.0 * pad,
                th + 2.0 * pad,
            ],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.6],
        ),
        quad(
            [fw - margin - pad - tw, top + pad, tw, th],
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 0.9, 1.0],
        ),
    ]
}

impl Overlay {
    /// The counter's drawing for the window format `format` (with the driver's `cache`, where
    /// there is one).
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Overlay {
        use wgpu::ShaderStages as S;
        crate::made_here::pipeline();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame rate"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: S::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: S::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: S::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(QUAD_BYTES as u64),
                    },
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frame rate"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("frame rate"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache,
        });
        let quads = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame rate"),
            size: (MAX_QUADS * QUAD_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // El panel tiene sus propios quads: el contador y él pueden verse en el mismo frame.
        let panel_quads = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("settings panel"),
            size: (PANEL_QUADS * QUAD_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Overlay {
            pipeline,
            format,
            layout,
            // Nearest: the glyphs are drawn at their own size.
            sampler: device.create_sampler(&wgpu::SamplerDescriptor::default()),
            quads,
            strip: None,
            made_for: None,
            count: 0,
            drawn: 0,
            panel_quads,
            panel_image: None,
            notes: None,
        }
    }

    /// El panel de ajustes ([`panel`]) sobre el frame que ya tiene el juego (y el contador, si se
    /// ve): un velo oscuro en toda la ventana, su recuadro y su texto, centrados. La imagen del
    /// texto se hace de nuevo sólo cuando el texto cambia (el jugador elige o cambia un valor), no
    /// por frame: un panel abierto cuesta tres quads.
    pub(crate) fn draw_panel(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
        text: &str,
    ) {
        if text.is_empty() {
            return;
        }
        /// La altura de una línea del panel, en píxeles (el mapa de bits la redondea a dos
        /// cellas de 8: 16 píxeles, 12 por carácter).
        const GLYPH: u32 = 18;
        let hash = text_hash(text);
        if !matches!(&self.panel_image, Some((h, _, _)) if *h == hash) {
            if let Some((w, h, px)) = crate::loading::text_image(text, GLYPH, ("Consolas", 700)) {
                crate::made_here::texture();
                let view = crate::loading::texture(device, queue, (w, h, &px));
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("settings panel"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: self.panel_quads.as_entire_binding(),
                        },
                    ],
                });
                self.panel_image = Some((hash, (w, h), group));
            }
        }
        let Some((_, (tw, th), group)) = self.panel_image.as_ref() else {
            return;
        };
        let (tw, th) = (*tw, *th);
        let (fw, fh) = (width.max(1) as f32, height.max(1) as f32);
        let pad = 18.0f32.min(fh / 24.0);
        let x = ((fw - tw as f32) / 2.0).max(0.0);
        let y = ((fh - th as f32) / 2.0).max(0.0);
        let clip = |[x, y, w, h]: [f32; 4]| {
            [
                x / fw * 2.0 - 1.0,
                1.0 - (y + h) / fh * 2.0,
                w / fw * 2.0,
                h / fh * 2.0,
            ]
        };
        // El velo de toda la ventana, el recuadro del panel y su texto.
        let quads: [[[f32; 4]; 3]; PANEL_QUADS] = [
            [clip([0.0, 0.0, fw, fh]), [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.72]],
            [
                clip([x - pad, y - pad, tw as f32 + 2.0 * pad, th as f32 + 2.0 * pad]),
                [-1.0, 0.0, 0.0, 0.0],
                [0.03, 0.04, 0.06, 0.96],
            ],
            [
                clip([x, y, tw as f32, th as f32]),
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 0.92, 1.0],
            ],
        ];
        let mut bytes = [0u8; PANEL_QUADS * QUAD_BYTES];
        for (chunk, quad) in bytes.chunks_exact_mut(QUAD_BYTES).zip(quads.iter()) {
            let (rect, uv, colour) = (&quad[0], &quad[1], &quad[2]);
            for (at, value) in chunk.chunks_exact_mut(4).zip(rect.iter().chain(uv).chain(colour)) {
                at.copy_from_slice(&value.to_le_bytes());
            }
        }
        d3d9_stream::hitch::timed(d3d9_stream::hitch::Call::WriteBuffer, || {
            queue.write_buffer(&self.panel_quads, 0, &bytes)
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("settings panel"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..4, 0..PANEL_QUADS as u32);
        self.drawn += 1;
    }

    /// Makes the notes `texts` ahead for a window whose glyphs are `glyph` pixels high
    /// ([`glyph_height`]): each text drawn into an image (`crate::loading::text_image`, the
    /// counter's font), its texture and bind group, and their quads' buffer. On a thread of the
    /// device's, with the overlay ([`Overlay::new`]); a text no image can be made of is left out.
    pub(crate) fn prepare_notes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        glyph: u32,
        texts: &[&'static str],
    ) {
        let quads = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("note"),
            size: (2 * QUAD_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texts = texts
            .iter()
            .filter_map(|&text| {
                let (w, h, px) = crate::loading::text_image(text, glyph, ("Consolas", 700))?;
                crate::made_here::texture();
                let view = crate::loading::texture(device, queue, (w, h, &px));
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("note"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: quads.as_entire_binding(),
                        },
                    ],
                });
                Some((text, (w, h), group))
            })
            .collect();
        self.notes = Some(Notes {
            glyph,
            texts,
            quads,
            written: None,
        });
    }

    /// The glyph height the notes were made for (none: not made).
    pub(crate) fn notes_glyph(&self) -> Option<u32> {
        self.notes.as_ref().map(|n| n.glyph)
    }

    /// Takes `other`'s notes (made ahead with another overlay of the same format).
    pub(crate) fn take_notes(&mut self, other: Overlay) {
        self.notes = other.notes;
    }

    /// Draws the note `text` into `target`, a `width` by `height` window frame that already holds
    /// the game's frame (and the counter, when it shows: `below`, the note goes under it), after
    /// everything recorded into `encoder` so far, from the notes made ahead
    /// ([`Overlay::prepare_notes`]); its quads written again only when the text, the window's size
    /// or the counter's showing changed. False when the notes were not made for this window's
    /// glyph height (nothing drawn: the device has them made).
    pub(crate) fn draw_note(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        text: &'static str,
        below: bool,
    ) -> bool {
        let glyph = glyph_height(size.1);
        let Some(notes) = self.notes.as_mut().filter(|n| n.glyph == glyph) else {
            return false;
        };
        let Some((_, image, group)) = notes.texts.iter().find(|(t, _, _)| *t == text) else {
            return true;
        };
        if notes.written != Some((text, size, below)) {
            notes.written = Some((text, size, below));
            let mut bytes = [0u8; 2 * QUAD_BYTES];
            let rects = note_layout(*image, size, glyph, below);
            for (b, v) in bytes.chunks_exact_mut(4).zip(rects.iter().flatten()) {
                b.copy_from_slice(&v.to_le_bytes());
            }
            d3d9_stream::hitch::timed(d3d9_stream::hitch::Call::WriteBuffer, || {
                queue.write_buffer(&notes.quads, 0, &bytes)
            });
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("note"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..4, 0..2);
        true
    }

    /// The glyph strip at `height` pixels: its cell and bind group, made when the height changed;
    /// none when Windows' GDI fails (other systems: the port's bitmap font, always drawn).
    fn strip(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        height: u32,
    ) -> Option<(u32, u32)> {
        if let Some((h, cell, _)) = &self.strip {
            if *h == height {
                return Some(*cell);
            }
        }
        self.strip = None;
        // Consolas (and the bitmap font off Windows): every glyph the same width, so the strip's
        // cells are equal.
        let (w, h, px) = crate::loading::text_image(GLYPHS, height, ("Consolas", 700))?;
        let n = GLYPHS.chars().count() as u32;
        let view = crate::loading::texture(device, queue, (w, h, &px));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame rate"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.quads.as_entire_binding(),
                },
            ],
        });
        // The strip is drawn whole; each cell a whole number of pixels wide.
        let cell = (w / n, h);
        self.strip = Some((height, cell, group));
        self.made_for = None;
        Some(cell)
    }

    /// Draws `readout` (with its generation) into `target`, a `width` by `height` window frame
    /// that already holds the game's frame: after everything recorded into `encoder` so far.
    /// Nothing before the first readout. The quads are made again only when the readout or the
    /// window's size changed.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        (readout, generation): (Option<Readout>, u64),
    ) {
        let Some(readout) = readout else { return };
        let Some(cell) = self.strip(device, queue, glyph_height(size.1)) else {
            return;
        };
        if self.made_for != Some((generation, size)) {
            let mut quads = [[0.0f32; QUAD_FLOATS]; MAX_QUADS];
            let n = layout(&lines(readout), size, cell, &mut quads);
            let mut bytes = [0u8; MAX_QUADS * QUAD_BYTES];
            for (b, v) in bytes.chunks_exact_mut(4).zip(quads.iter().flatten()) {
                b.copy_from_slice(&v.to_le_bytes());
            }
            d3d9_stream::hitch::timed(d3d9_stream::hitch::Call::WriteBuffer, || {
                queue.write_buffer(&self.quads, 0, &bytes[..n * QUAD_BYTES])
            });
            self.count = n as u32;
            self.made_for = Some((generation, size));
        }
        let Some((_, _, group)) = &self.strip else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("frame rate"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..4, 0..self.count);
        self.drawn += 1;
    }
}

/// Un hash de `text` para saber si la imagen del panel que hay es la suya (FNV-1a de 64 bits; un
/// texto de panel son unos cientos de bytes, una vez).
fn text_hash(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

/// El panel de ajustes del launcher y de los gráficos: `L + R + -` lo abre y lo cierra en el menú
/// principal y en partida, y mientras está abierto el mando es suyo (el juego no ve ni un botón).
/// Arriba/Abajo eligen el parámetro, Izquierda/Derecha cambian el valor (y lo aplican en vivo
/// donde se puede), A aplica y guarda en disco, B o - cierran.
///
/// El panel lee settings.ini, Fallout-switch.ini y FalloutPrefs-switch.ini.
/// Sólo escribe al editar. nvhost copia los dos últimos al perfil del juego.
pub mod panel {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// Las filas, en el orden en que se ven.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Row {
        Profile,
        Preset,
        Resolution,
        FrameLimit,
        FpsCounter,
        Textures,
        Multisample,
        Anisotropy,
        Ambient,
        SunShadows,
        Water,
        Distances,
        GameThreads,
        DrawingThread,
        /// Bloque 219: las opciones de imagen del launcher original (`FalloutPrefs.ini`). «Screen
        /// Effects»: ninguno, Bloom (`[BlurShader] bUseBlurShader`) o HDR (`[BlurShaderHDR]
        /// bDoHighDynamicRange`). Sin la clave, `Fallout_default.ini` deja el Bloom puesto.
        ScreenEffects,
        DepthOfField,
        RadialBlur,
        Decals,
        WaterRefractions,
        WaterDisplacement,
        TransparencyMultisample,
        /// b231: las opciones de INI medidas para el hilo principal.
        AnimationTasks,
    }

    /// Cuántas filas tiene la pestaña de gráficos.
    const ROW_COUNT: usize = 22;
    /// Cuántas filas se ven a la vez: la lista se corre con el cursor.
    const VISIBLE_ROWS: usize = 13;

    const ROWS: [Row; ROW_COUNT] = [
        Row::Profile,
        Row::Preset,
        Row::Resolution,
        Row::FrameLimit,
        Row::FpsCounter,
        Row::Textures,
        Row::Multisample,
        Row::Anisotropy,
        Row::Ambient,
        Row::SunShadows,
        Row::Water,
        Row::Distances,
        Row::GameThreads,
        Row::DrawingThread,
        Row::ScreenEffects,
        Row::DepthOfField,
        Row::RadialBlur,
        Row::Decals,
        Row::WaterRefractions,
        Row::WaterDisplacement,
        Row::TransparencyMultisample,
        Row::AnimationTasks,
    ];

    /// Los valores de cada fila, como se ven. Sin acentos: la fuente del overlay es ASCII.
    const PROFILE: [&str; 4] = ["30 FPS Stock Clocks", "Alto", "Medio", "Bajo"];
    const PRESET: [&str; 2] = ["fixes", "vanilla"];
    const RESOLUTION: [&str; 5] = ["1280x720", "960x544", "1600x900", "1920x1080", "640x480"];
    const LIMITS: [&str; 4] = ["30", "40", "60", "0 (sin limite)"];
    /// Los mismos límites en número, para el pacer del backend.
    const LIMIT_VALUES: [u32; 4] = [30, 40, 60, 0];
    const ONOFF: [&str; 2] = ["OFF", "ON"];
    const TEXTURES: [&str; 2] = ["Alta", "Baja"];
    const MIP_SKIP: [u32; 2] = [0, 2];
    const MULTISAMPLE: [&str; 3] = ["OFF", "2x", "4x"];
    const ANISO: [&str; 4] = ["OFF", "2x", "4x", "8x"];
    const AMBIENT: [&str; 4] = ["OFF", "0.5", "0.7", "1.0"];
    const SHADOWS: [&str; 3] = ["OFF", "Solo entorno", "Entorno + Personajes"];
    /// Bloque 27: `Switch` son las de `FalloutPrefs-switch.ini` (LOD 2,5 / 2,5 / 3,0, pasto 0).
    /// b231: de menor a mayor (antes «Cerca» mostraba más lejos que «Switch»).
    const DISTANCES: [&str; 5] = ["Muy cerca", "Switch", "Cerca", "Media", "Alta"];
    /// Las dos opciones de hilos del launcher de nv-rs (`[nv-rs Threads]`): el índice 0 es el de
    /// fábrica en los dos (hilos en paralelo, `bSteppedThreads=0`; hilo de render propio,
    /// `bRenderThread=1`).
    const GAME_THREADS: [&str; 2] = ["En paralelo", "De a uno (lento)"];
    const DRAWING_THREAD: [&str; 2] = ["Propio", "Hilo principal"];
    const SCREEN_EFFECTS: [&str; 3] = ["Ninguno", "Bloom", "HDR"];
    const RADIAL_BLUR: [&str; 3] = ["OFF", "Bajo", "Alto"];
    /// `iMaxDecalsPerFrame`: el de la Switch (2) y los del launcher.
    const DECALS: [&str; 4] = ["0", "2", "10", "50"];
    const DECAL_VALUES: [u32; 4] = [0, 2, 10, 50];

    /// La resolución de cada valor, en píxeles.
    const LOD_ACTORS: [&str; 5] = ["1.5", "2.5", "6.0", "9.0", "15.0"];
    const LOD_OBJECTS: [&str; 5] = ["1.5", "2.5", "4.0", "6.0", "10.0"];
    const LOD_ITEMS: [&str; 5] = ["3.0", "3.0", "4.0", "6.0", "10.0"];
    const GRASS_FADE: [&str; 5] = ["0.0000", "0.0000", "3000", "5000", "7000"];
    const SIZES: [(u32, u32); 5] = [(1280, 720), (960, 544), (1600, 900), (1920, 1080), (640, 480)];

    fn values(row: Row) -> &'static [&'static str] {
        match row {
            Row::Profile => &PROFILE,
            Row::Preset => &PRESET,
            Row::Resolution => &RESOLUTION,
            Row::FrameLimit => &LIMITS,
            Row::FpsCounter => &ONOFF,
            Row::Textures => &TEXTURES,
            Row::Multisample => &MULTISAMPLE,
            Row::Anisotropy => &ANISO,
            Row::Ambient => &AMBIENT,
            Row::SunShadows => &SHADOWS,
            Row::Water => &ONOFF,
            Row::Distances => &DISTANCES,
            Row::GameThreads => &GAME_THREADS,
            Row::DrawingThread => &DRAWING_THREAD,
            Row::ScreenEffects => &SCREEN_EFFECTS,
            Row::RadialBlur => &RADIAL_BLUR,
            Row::Decals => &DECALS,
            Row::DepthOfField
            | Row::WaterRefractions
            | Row::WaterDisplacement
            | Row::AnimationTasks
            | Row::TransparencyMultisample => &ONOFF,
        }
    }

    fn title(row: Row) -> &'static str {
        match row {
            Row::Profile => "Perfil rapido",
            Row::Preset => "Modo de motor (sPreset)",
            Row::Resolution => "Resolucion (iSize W x H)",
            Row::FrameLimit => "Limite de FPS (iFrameLimit)",
            Row::FpsCounter => "Contador de FPS",
            Row::Textures => "Calidad de texturas",
            Row::Multisample => "Antialiasing (iMultiSample)",
            Row::Anisotropy => "Filtrado anisotropico",
            Row::Ambient => "Oclusion ambiental nv-rs",
            Row::SunShadows => "Sombras solares nv-rs",
            Row::Water => "Reflejos de agua",
            Row::GameThreads => "Hilos del juego",
            Row::DrawingThread => "Hilo de dibujo",
            Row::Distances => "Distancias de vision",
            Row::ScreenEffects => "Efectos de pantalla",
            Row::DepthOfField => "Profundidad de campo",
            Row::RadialBlur => "Desenfoque radial",
            Row::Decals => "Calcomanias por cuadro",
            Row::WaterRefractions => "Refraccion del agua",
            Row::WaterDisplacement => "Ondas del agua",
            Row::TransparencyMultisample => "AA de transparencias",
            Row::AnimationTasks => "Animaciones en tareas",
        }
    }

    /// Si la fila sólo se aplica al reiniciar el juego (el motor lee su INI al arrancar).
    fn restarts(row: Row) -> bool {
        matches!(
            row,
            Row::Profile
                | Row::Preset
                | Row::Ambient
                | Row::SunShadows
                | Row::Resolution
                | Row::Textures
                | Row::Multisample
                | Row::Anisotropy
                | Row::Water
                | Row::GameThreads
                | Row::DrawingThread
                | Row::ScreenEffects
                | Row::DepthOfField
                | Row::RadialBlur
                | Row::WaterRefractions
                | Row::WaterDisplacement
                | Row::TransparencyMultisample
        )
    }

    /// Lo que el panel tiene elegido (el índice de cada fila) y en qué fila está el cursor.
    struct Chosen {
        values: [usize; ROW_COUNT],
        row: usize,
        /// Bloque 28: hay cambios sin guardar (se guardan solos al cerrar o al cambiar de pestaña).
        dirty: [bool; ROW_COUNT],
        // Valores sin entrada en el selector, conservados hasta editar esa fila.
        custom: [Option<String>; ROW_COUNT],
        limit: u32,
    }

    static CHOSEN: Mutex<Option<Chosen>> = Mutex::new(None);
    static OPEN: AtomicBool = AtomicBool::new(false);
    /// Los botones en la lectura anterior (0 arriba, 1 abajo, 2 izquierda, 3 derecha, 4 A, 5 B,
    /// 6 L, 7 R, 8 ZL, 9 ZR y 10 el acorde): el panel anda por flancos, una pulsación cada vez.
    static HELD: Mutex<[bool; 11]> = Mutex::new([false; 11]);
    /// La última línea de estado (lo que dijo el disco al guardar).
    static SAID: Mutex<Option<String>> = Mutex::new(None);
    /// La pestaña que se ve: 0 gráficos, 1 nv-rs (la tabla entera del launcher), 2 mods
    /// (`.esm` / `.esp`), 3 depuración. Se cambia con L y R mientras el panel está abierto.
    static TAB: AtomicUsize = AtomicUsize::new(0);
    /// Bloque 27 (port de Switch): las pestañas (gráficos, nv-rs, mods, depuración).
    const TABS: usize = 4;
    const TAB_LINE: &str =
        " L/R: pestana anterior/siguiente (Graficos, nv-rs, Mods, Debug)   L+R+- cerrar\n";

    /// Bloque 27: la tabla de opciones de nv-rs, la misma que lee el host (`host::game_ini`) y
    /// muestra el launcher en la PC: sección, clave, variable, valor de fábrica y comentario.
    const NVRS_TABLE: &str = include_str!("../../host/data/game_ini.tsv");
    /// Las claves que la pestaña nv-rs no muestra: las que ya están en la de gráficos y las que en
    /// la Switch no hacen nada (ventana sin bordes, renderer, prioridad de fondo de Windows y los
    /// shaders preparados del Direct3D 9 real; el launcher también las esconde fuera de Windows).
    const NVRS_HIDDEN: [&str; 13] = [
        "sPreset",
        "bBorderless",
        "sRenderer",
        "iFrameLimit",
        "bShowFrameRate",
        "bAmbientOcclusion",
        "fAmbientOcclusionStrength",
        "bSunShadows",
        "bSunShadowsCharacters",
        "bSteppedThreads",
        "bRenderThread",
        "bNotBackground",
        "bShaderWarm",
    ];
    const MENU_LIMITS: [&str; 4] = ["0", "30", "60", "120"];

    /// Una opción de la pestaña nv-rs y lo que vale ahora (el `Fallout-switch.ini`, o la de
    /// fábrica si el archivo no la nombra).
    struct NvKey {
        section: String,
        key: String,
        value: String,
        changed: bool,
        overridden: bool,
    }

    struct NvRs {
        list: Vec<NvKey>,
        cursor: usize,
        top: usize,
    }

    static NVRS: Mutex<Option<NvRs>> = Mutex::new(None);

    /// La misma selección de perfil e hilos para nvhost y el menú.
    pub fn startup_setting(section: &str, key: &str) -> Option<String> {
        get(&read(&settings_path()), section, key)
            .or_else(|| get(&read(&fallout_path()), section, key))
    }

    fn load_nvrs() -> NvRs {
        let fallout = read(&fallout_path());
        let settings = read(&settings_path());
        let list = std::iter::once("nv-rs Switch\tbSaltyNX\tNVSW_SALTYNX\t0")
            .chain(NVRS_TABLE.lines())
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .filter_map(|line| {
                let mut field = line.split('\t');
                let section = field.next()?;
                let key = field.next()?;
                let variable = field.next()?;
                let default = field.next()?;
                Some((section, key, default, variable))
            })
            .filter(|(_, key, _, _)| !NVRS_HIDDEN.contains(key))
            .map(|(section, key, default, variable)| NvKey {
                overridden: ENV_KEYS.lock().unwrap_or_else(|e| e.into_inner())
                    .iter().any(|k| k == variable),
                section: section.to_string(),
                key: key.to_string(),
                value: if section == "nv-rs Switch" {
                    get(&settings, section, key).or_else(|| get(&fallout, section, key))
                } else {
                    get(&fallout, section, key).or_else(|| get(&settings, section, key))
                }.unwrap_or_else(|| default.to_string()),
                changed: false,
            })
            .collect();
        NvRs {
            list,
            cursor: 0,
            top: 0,
        }
    }

    /// Los valores por los que pasa una opción con Izquierda/Derecha: las `b` son sí/no, el límite
    /// de los menús unos pocos números; el resto se ve y no se cambia acá.
    fn nvrs_values(key: &str) -> Option<&'static [&'static str]> {
        if key.starts_with('b') {
            Some(&["0", "1"])
        } else if key == "iMenuFrameLimit" {
            Some(&MENU_LIMITS)
        } else {
            None
        }
    }

    /// Un paso del mando en la pestaña nv-rs: Arriba/Abajo eligen, ZL/ZR saltan una página,
    /// Izquierda/Derecha cambian el valor y A guarda lo cambiado en `Fallout-switch.ini` (el
    /// `Fallout.ini` que nvhost le da al juego, de donde el host lee `[nv-rs ...]`) y en
    /// `settings.ini`. Todo se aplica al reiniciar el juego.
    fn pad_nvrs(pressed: &[bool; 11]) -> bool {
        let mut guard = NVRS.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load_nvrs());
        }
        let Some(nv) = guard.as_mut() else {
            return false;
        };
        if nv.list.is_empty() {
            return false;
        }
        let last = nv.list.len() - 1;
        if pressed[0] {
            nv.cursor = if nv.cursor == 0 { last } else { nv.cursor - 1 };
        }
        if pressed[1] {
            nv.cursor = if nv.cursor == last { 0 } else { nv.cursor + 1 };
        }
        if pressed[8] {
            nv.cursor = nv.cursor.saturating_sub(MOD_ROWS);
        }
        if pressed[9] {
            nv.cursor = (nv.cursor + MOD_ROWS).min(last);
        }
        if pressed[2] || pressed[3] {
            let entry = &mut nv.list[nv.cursor];
            match nvrs_values(&entry.key) {
                Some(list) => {
                    let at = list.iter().position(|v| *v == entry.value.trim()).unwrap_or(0);
                    let next = if pressed[2] {
                        (at + list.len() - 1) % list.len()
                    } else {
                        (at + 1) % list.len()
                    };
                    entry.value = list[next].to_string();
                    entry.changed = true;
                }
                None => {
                    *SAID.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(format!("{}: se cambia en el .ini, no desde el panel", entry.key));
                }
            }
        }
        if pressed[4] {
            save_nvrs(nv);
        }
        if nv.cursor < nv.top {
            nv.top = nv.cursor;
        }
        if nv.cursor >= nv.top + MOD_ROWS {
            nv.top = nv.cursor + 1 - MOD_ROWS;
        }
        false
    }

    /// Guarda lo cambiado en la pestaña nv-rs en `Fallout-switch.ini` y en `settings.ini`.
    fn save_nvrs(nv: &mut NvRs) {
        let changed: Vec<&NvKey> = nv.list.iter().filter(|k| k.changed).collect();
        if changed.is_empty() {
            return;
        }
        let files = editable(&fallout_path()).and_then(|f| editable(&settings_path()).map(|s| (f, s)));
        let (mut fallout, mut settings) = match files {
            Ok(files) => files,
            Err(e) => {
                *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("No se pudo leer: {e}"));
                return;
            }
        };
        for k in &changed {
            fallout = set(&fallout, &k.section, &k.key, &k.value);
            settings = set(&settings, &k.section, &k.key, &k.value);
        }
        let n = changed.len();
        let made = write(&fallout_path(), &fallout).and_then(|()| write(&settings_path(), &settings));
        let saved = made.is_ok();
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(match made {
            Ok(()) => format!("guardado: {n} opciones en Fallout-switch.ini (al reiniciar)"),
            Err(e) => format!("no guardo: {e}"),
        });
        if saved {
            for k in nv.list.iter_mut() {
                k.changed = false;
            }
        }
    }

    /// Bloque 28: guarda lo que quedó sin guardar en las pestañas de gráficos y nv-rs. Se llama al
    /// cerrar el panel (B o L + R + -) y al cambiar de pestaña: hasta el 27 sólo guardaba la A de
    /// la misma pestaña, y lo elegido en una se perdía si se guardaba en otra.
    fn save_pending() {
        {
            let mut guard = state_guard();
            if let Some(chosen) = guard.as_mut() {
                if chosen.dirty.contains(&true) && save(chosen).is_ok() {
                    chosen.dirty.fill(false);
                }
            }
        }
        let mut guard = NVRS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(nv) = guard.as_mut() {
            if nv.list.iter().any(|k| k.changed) {
                save_nvrs(nv);
            }
        }
    }

    /// El texto de la pestaña nv-rs.
    fn nvrs_text() -> String {
        let mut guard = NVRS.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load_nvrs());
        }
        let Some(nv) = guard.as_ref() else {
            return String::new();
        };
        let mut out = String::new();
        out.push_str(" AJUSTES DE NV-RS - FALLOUT: NEW VEGAS - 2/4 nv-rs\n");
        out.push_str(TAB_LINE);
        out.push_str(" Arriba/Abajo  ZL/ZR pagina  Izq/Der cambiar  A guardar (y al cerrar)  B cerrar\n");
        out.push_str(" Al reiniciar    + sin guardar    ! definido en entorno.txt al arrancar\n");
        let end = (nv.top + MOD_ROWS).min(nv.list.len());
        for i in nv.top..end {
            let k = &nv.list[i];
            let cursor = if i == nv.cursor { '>' } else { ' ' };
            let section = k.section.trim_start_matches("nv-rs ");
            let value = match (k.key.starts_with('b'), k.value.trim()) {
                (true, "1") => "si",
                (true, _) => "no",
                (false, v) => v,
            };
            let mark = if k.changed { '+' } else { ' ' };
            let env = if k.overridden { '!' } else { ' ' };
            let name: String = format!("{section}: {}", k.key).chars().take(44).collect();
            out.push_str(&format!("{cursor} {name:<44}{value:>6}{mark}{env}\n"));
        }
        if nv.list.len() > MOD_ROWS {
            out.push_str(&format!(" {}-{} de {}\n", nv.top + 1, end, nv.list.len()));
        }
        let said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(line) = said.as_ref() {
            out.push_str(&format!(" {line}\n"));
        }
        out
    }

    /// Bloque 154: una entrada de la pestaña de depuración (`debug.txt`: `Etiqueta | comando`).
    struct DebugEntry {
        label: String,
        command: String,
    }

    struct Debug {
        list: Vec<DebugEntry>,
        cursor: usize,
        top: usize,
    }

    static DEBUG: Mutex<Option<Debug>> = Mutex::new(None);
    /// Las líneas de consola que pidió la pestaña de depuración, para el host (que las corre en el hilo
    /// principal del juego).
    static DEBUG_PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// La lista por defecto: viajes con `coc` (celdas de `FalloutNV.esm` y los DLC) y los comandos de
    /// desarrollador más usados. El jugador la cambia editando `debug.txt` en la SD.
    const DEBUG_DEFAULT: &str = "\
# Pestaña Debug del panel L+R+- : una linea por accion, \"Etiqueta | comando de consola\".
# Los comandos corren en la consola del juego (coc, tgm, tcl, player.additem...).
# Las lineas que empiezan con # se ignoran. Varios comandos en una linea: separalos con ;
Viaje: Goodsprings | coc Goodsprings
Viaje: Primm | coc Primm
Viaje: Novac | coc Novac
Viaje: Camp McCarran | coc CampMcCarranGate
Viaje: Freeside (puerta norte) | coc FreesideNorthGate
Viaje: The Strip (puerta) | coc StripFSGate
Viaje: Strip - Lucky 38 | coc StripLucky38
Viaje: Lucky 38 casino | coc Lucky38CasinoFloor01
Viaje: Presa Hoover | coc HooverDamExt
Viaje: Black Mountain | coc BlackMountain
Viaje: HELIOS One | coc HELIOSOneTower
DLC Dead Money: lobby Sierra Madre (puede romper misiones) | coc NVDLC01Lobby
DLC Honest Hearts: campamento Zion (puede romper misiones) | coc NVDLC02SecSFCamp
DLC Old World Blues: X-8 (puede romper misiones) | coc NVDLC03X8Main
Modo dios on/off | tgm
Atravesar paredes on/off | tcl
IA on/off | tai
Camara libre on/off | tfc
Ocultar interfaz on/off | tm
Hora: mediodia | set gamehour to 12
Hora: medianoche | set gamehour to 0
Tiempo normal (timescale 30) | set timescale to 30
Tiempo lento (timescale 5) | set timescale to 5
+1000 chapas | player.additem f 1000
+1000 XP | rewardxp 1000
Llenar salud | player.resethealth
Matar enemigos cercanos | killall
";

    fn debug_path() -> PathBuf {
        root().join("debug.txt")
    }

    fn load_debug() -> Debug {
        let path = debug_path();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => {
                let _ = write(&path, DEBUG_DEFAULT);
                DEBUG_DEFAULT.to_string()
            }
        };
        let list = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let (label, command) = l.split_once('|')?;
                let (label, command) = (label.trim(), command.trim());
                (!command.is_empty()).then(|| DebugEntry {
                    label: label.to_string(),
                    command: command.to_string(),
                })
            })
            .collect();
        Debug { list, cursor: 0, top: 0 }
    }

    /// Bloque 154: las líneas de consola que pidió la pestaña de depuración desde la última llamada.
    pub fn debug_take() -> Vec<String> {
        std::mem::take(&mut *DEBUG_PENDING.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Bloque 154: el resultado de una línea de la pestaña de depuración, en la línea de estado.
    pub fn debug_said(line: String) {
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(line);
    }

    /// Un paso del mando en la pestaña de depuración: Arriba/Abajo eligen, ZL/ZR saltan una página,
    /// A corre la acción (sus comandos, separados por `;`) y el panel queda abierto.
    fn pad_debug(pressed: &[bool; 11]) -> bool {
        let mut guard = DEBUG.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load_debug());
        }
        let Some(debug) = guard.as_mut() else {
            return false;
        };
        if debug.list.is_empty() {
            return false;
        }
        let last = debug.list.len() - 1;
        if pressed[0] {
            debug.cursor = if debug.cursor == 0 { last } else { debug.cursor - 1 };
        }
        if pressed[1] {
            debug.cursor = if debug.cursor == last { 0 } else { debug.cursor + 1 };
        }
        if pressed[8] {
            debug.cursor = debug.cursor.saturating_sub(MOD_ROWS);
        }
        if pressed[9] {
            debug.cursor = (debug.cursor + MOD_ROWS).min(last);
        }
        if pressed[4] {
            let entry = &debug.list[debug.cursor];
            let mut pending = DEBUG_PENDING.lock().unwrap_or_else(|e| e.into_inner());
            for c in entry.command.split(';').map(str::trim).filter(|c| !c.is_empty()) {
                pending.push(c.to_string());
            }
            *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("pedido: {}", entry.label));
        }
        if debug.cursor < debug.top {
            debug.top = debug.cursor;
        }
        if debug.cursor >= debug.top + MOD_ROWS {
            debug.top = debug.cursor + 1 - MOD_ROWS;
        }
        false
    }

    /// El texto de la pestaña de depuración.
    fn debug_text() -> String {
        let mut guard = DEBUG.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load_debug());
        }
        let Some(debug) = guard.as_ref() else {
            return String::new();
        };
        let mut out = String::new();
        out.push_str(" AJUSTES DE NV-RS - FALLOUT: NEW VEGAS - 4/4 Debug\n");
        out.push_str(TAB_LINE);
        out.push_str(" Arriba/Abajo elegir   ZL/ZR pagina   A ejecutar   B cerrar\n");
        out.push_str(" Lista editable en la SD: switch/nv-rs-deko3d/debug.txt\n");
        if debug.list.is_empty() {
            out.push_str(" debug.txt no tiene acciones\n");
        }
        let end = (debug.top + MOD_ROWS).min(debug.list.len());
        for i in debug.top..end {
            let e = &debug.list[i];
            let cursor = if i == debug.cursor { '>' } else { ' ' };
            let label: String = e.label.chars().take(60).collect();
            out.push_str(&format!("{cursor} {label}\n"));
        }
        if debug.list.len() > MOD_ROWS {
            out.push_str(&format!(" {}-{} de {}\n", debug.top + 1, end, debug.list.len()));
        }
        let said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(line) = said.as_ref() {
            out.push_str(&format!(" {line}\n"));
        }
        out
    }

    /// La raíz del port en la SD, o `NV_SETTINGS_DIR` (una prueba, una copia).
    fn root() -> PathBuf {
        match std::env::var_os("NV_SETTINGS_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from("sdmc:/switch/nv-rs-switch"),
        }
    }

    fn settings_path() -> PathBuf {
        root().join("settings.ini")
    }

    fn profile_dir() -> PathBuf {
        root().join("own/game/Documents/My Games/FalloutNV")
    }

    /// Bloque 27: el panel escribe en las copias de la Switch que nvhost pone como `Fallout.ini` y
    /// `FalloutPrefs.ini` del juego en cada arranque (bloques 104 y 148). Hasta el 26 escribía en
    /// los del juego, y el arranque siguiente los pisaba: nada de lo guardado llegaba.
    fn fallout_path() -> PathBuf {
        root().join("Fallout-switch.ini")
    }

    fn prefs_path() -> PathBuf {
        root().join("FalloutPrefs-switch.ini")
    }

    /// El directorio de plugins del juego: de aquí salen los `.esm` y los `.esp`.
    fn data_dir() -> PathBuf {
        root().join("own/game/Data")
    }

    /// Lo que el juego lee para saber qué plugins carga y en qué orden.
    fn plugins_path() -> PathBuf {
        profile_dir().join("Plugins.txt")
    }

    /// El orden de carga, si el jugador ya lo tenía (el juego lo reescribe él; se mantiene al día
    /// mientras exista).
    fn loadorder_path() -> PathBuf {
        profile_dir().join("loadorder.txt")
    }

    /// Un plugin del directorio `Data`, en el orden en que `Plugins.txt` lo pone.
    struct Mod {
        name: String,
        esm: bool,
        active: bool,
    }

    /// La lista de plugins y en qué fila está el cursor (`top` es la primera que se ve: la lista no
    /// cabe en el panel y se corre con el cursor).
    struct Mods {
        list: Vec<Mod>,
        cursor: usize,
        top: usize,
    }

    static MODS: Mutex<Option<Mods>> = Mutex::new(None);
    /// Cuántos plugins caben a la vez en el panel.
    const MOD_ROWS: usize = 15;
    /// El maestro sin el que el juego no arranca: no se puede apagar.
    const MASTER: &str = "FalloutNV.esm";

    /// Si `name` es un plugin, y si es un maestro (`.esm`) o no (`.esp`).
    fn plugin(name: &str) -> Option<bool> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".esm") {
            Some(true)
        } else if lower.ends_with(".esp") {
            Some(false)
        } else {
            None
        }
    }

    /// Los plugins del directorio `Data`, con los activos que dice `Plugins.txt` y en su orden. No
    /// crea nada: si `Data` no se puede leer la lista sale vacía y el panel lo dice.
    fn load_mods() -> Mods {
        let mut found: Vec<(String, bool)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(data_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some(esm) = plugin(&name) {
                    found.push((name, esm));
                }
            }
        }
        found.sort_by_key(|(name, _)| name.to_ascii_lowercase());
        // El orden de `Plugins.txt` manda (con `*` delante del activo); lo que no está ahí va
        // después, los `.esm` antes que los `.esp`, que es como el juego los necesita.
        let text = read(&plugins_path());
        let mut active: Vec<String> = Vec::new();
        let mut list: Vec<Mod> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (on, name) = match line.strip_prefix('*') {
                Some(rest) => (true, rest.trim()),
                None => (false, line),
            };
            if on {
                active.push(name.to_ascii_lowercase());
            }
            if let Some((found_name, esm)) = found.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
                list.push(Mod { name: found_name.clone(), esm: *esm, active: false });
            }
        }
        for m in &mut list {
            m.active = m.name.eq_ignore_ascii_case(MASTER)
                || active.iter().any(|on| on == &m.name.to_ascii_lowercase());
        }
        for (name, esm) in found {
            if !list.iter().any(|m| m.name.eq_ignore_ascii_case(&name)) {
                list.push(Mod { name, esm, active: false });
            }
        }
        // Los maestros primero: un `.esp` delante de un `.esm` no lo carga el juego. El orden se
        // conserva dentro de cada grupo (la ordenacion es estable).
        list.sort_by_key(|m| !m.esm);
        Mods { list, cursor: 0, top: 0 }
    }

    /// Escribe el orden y los activos en `Plugins.txt` (`*` delante del activo) y, si existe, el
    /// orden en `loadorder.txt` (sin `*`): es lo que el juego lee al arrancar.
    fn save_mods(mods: &Mods) -> Result<(), String> {
        let mut plugins = String::new();
        let mut order = String::new();
        for m in &mods.list {
            if m.active {
                plugins.push('*');
            }
            plugins.push_str(&m.name);
            plugins.push_str("\r\n");
            order.push_str(&m.name);
            order.push_str("\r\n");
        }
        let mut first: Option<String> = None;
        if let Err(e) = write(&plugins_path(), &plugins) {
            first.get_or_insert(e);
        }
        let order_path = loadorder_path();
        if order_path.exists() {
            if let Err(e) = write(&order_path, &order) {
                first.get_or_insert(e);
            }
        }
        let said = match &first {
            Some(e) => format!("no guardo los mods: {e}"),
            None => "mods guardados: Plugins.txt (aplica al reiniciar)".to_string(),
        };
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(said);
        match first {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// La pestaña que se ve (0 gráficos, 1 nv-rs, 2 mods, 3 depuración).
    pub fn tab() -> usize {
        TAB.load(Ordering::Relaxed)
    }

    /// Los vblanks por frame que pide cada límite: a 30 FPS la cadena espera dos (el present deja
    /// de pelear con el juego por el mismo vblank, que es lo que costó el # 55) y en 40, 60 o sin
    /// límite uno, porque un vblank de menos no cambia nada a 30 y duplica el trabajo a 60.
    pub fn frame_limit_vblanks(limit: u32) -> u32 {
        if limit == 30 {
            2
        } else {
            1
        }
    }

    fn read(path: &std::path::Path) -> String {
        std::fs::read(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    }

    /// El valor de `key` en `section` (sin mayúsculas, sin comillas), como el juego lo lee.
    fn get(text: &str, section: &str, key: &str) -> Option<String> {
        let mut inside = false;
        for line in text.lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                inside = name.trim().eq_ignore_ascii_case(section);
                continue;
            }
            if !inside {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case(key) {
                    return Some(v.trim().trim_matches('"').to_string());
                }
            }
        }
        None
    }

    /// `text` con `key=value` en `section`: el valor que ya estaba, o la línea nueva detrás de la
    /// última clave de su sección, o la sección entera al final. CRLF, como los INI del juego.
    fn set(text: &str, section: &str, key: &str, value: &str) -> String {
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut inside = false;
        let mut last = None;
        for (i, raw) in lines.iter().enumerate() {
            let line = raw.trim_start_matches('\u{feff}').trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                inside = name.trim().eq_ignore_ascii_case(section);
                if inside {
                    last = Some(i);
                }
                continue;
            }
            if !inside || line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some((k, _)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case(key) {
                    lines[i] = format!("{key}={value}");
                    return join(&lines);
                }
                last = Some(i);
            }
        }
        match last {
            Some(i) => lines.insert(i + 1, format!("{key}={value}")),
            None => {
                lines.push(format!("[{section}]"));
                lines.push(format!("{key}={value}"));
            }
        }
        join(&lines)
    }

    fn join(lines: &[String]) -> String {
        let mut text = lines.join("\r\n");
        text.push_str("\r\n");
        text
    }

    fn write(path: &std::path::Path, text: &str) -> Result<(), String> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.flush())
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Sólo se usa al seleccionar expresamente un perfil. Texturas e hilos se conservan.
    fn profile_values(index: usize) -> [usize; 14] {
        match index {
            // Perfil, sPreset, resolución, límite, contador, texturas, AA, aniso, AO, sombras,
            // agua, distancias, hilos del juego, hilo de dibujo.
            0 => [0, 0, 4, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0],
            1 => [1, 0, 0, 2, 1, 0, 1, 3, 2, 2, 1, 2, 0, 0],
            2 => [2, 0, 0, 2, 0, 0, 2, 2, 1, 1, 1, 1, 0, 0],
            _ => [3, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        }
    }

    // El arranque registra sólo las variables explícitas, antes de abrir el panel.
    static ENV_ROWS: AtomicUsize = AtomicUsize::new(0);

    static ENV_KEYS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// Anota el nombre de una variable de entorno.txt para marcar la fila correspondiente.
    pub fn note_override(key: &str) {
        ENV_KEYS.lock().unwrap_or_else(|e| e.into_inner()).push(key.to_owned());
        let row = match key {
            "NV_PRESET" => Row::Preset,
            "NVSW_RES" | "NVSW_DOCKED_SIZE" | "NVSW_HANDHELD_SIZE" => Row::Resolution,
            "NV_FRAME_LIMIT" => Row::FrameLimit,
            "NV_SHOW_FPS" => Row::FpsCounter,
            "NVSW_ANISO_MAX" | "NV_WGPU_ANISOTROPY" => Row::Anisotropy,
            "NV_AO" | "NV_AO_STRENGTH" => Row::Ambient,
            "NV_SUN_SHADOWS" | "NV_SUN_SHADOWS_CHARACTERS" => Row::SunShadows,
            "NV_THREADS" => Row::GameThreads,
            "NV_RENDER_THREAD" => Row::DrawingThread,
            _ => return,
        };
        ENV_ROWS.fetch_or(1 << row as usize, Ordering::Relaxed);
    }

    /// b231: una opción del juego que hace efecto sin reiniciar: su nombre en el motor y el valor.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Live {
        Float(&'static str, f32),
        Int(&'static str, i32),
        Bool(&'static str, bool),
    }

    static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());

    /// Lo guardado desde la última llamada que el juego puede tomar en vivo (`nvhost` lo aplica en su hilo).
    pub fn take_live() -> Vec<Live> {
        std::mem::take(&mut *LIVE.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Las filas cambiadas que el motor vuelve a leer mientras se juega. Las demás esperan al reinicio.
    fn live_changes(chosen: &Chosen) -> Vec<Live> {
        let v = &chosen.values;
        let changed = |row: Row| chosen.dirty[row as usize];
        let float = |list: &[&str], i: usize| list[i].parse::<f32>().unwrap_or(0.0);
        let mut out = Vec::new();
        if changed(Row::Distances) {
            out.push(Live::Float("fLODFadeOutMultActors:LOD", float(&LOD_ACTORS, v[11])));
            out.push(Live::Float("fLODFadeOutMultObjects:LOD", float(&LOD_OBJECTS, v[11])));
            out.push(Live::Float("fLODFadeOutMultItems:LOD", float(&LOD_ITEMS, v[11])));
        }
        if changed(Row::Decals) {
            out.push(Live::Int("iMaxDecalsPerFrame:Display", DECAL_VALUES[v[17]] as i32));
        }
        if changed(Row::AnimationTasks) {
            out.push(Live::Bool("bTaskletActorSceneGraphUpdates:General", v[21] == 1));
        }
        out
    }

    #[cfg(test)]
    mod live_tests {
        use super::*;

        fn chosen(cambios: &[(Row, usize)]) -> Chosen {
            let mut c = Chosen {
                values: [0; ROW_COUNT],
                row: 0,
                dirty: [false; ROW_COUNT],
                custom: std::array::from_fn(|_| None),
                limit: 0,
            };
            for &(row, value) in cambios {
                c.values[row as usize] = value;
                c.dirty[row as usize] = true;
            }
            c
        }

        #[test]
        fn rows_are_in_their_own_order() {
            for (i, row) in ROWS.iter().enumerate() {
                assert_eq!(*row as usize, i, "{row:?}");
            }
        }

        #[test]
        fn only_changed_rows_go_live() {
            assert!(live_changes(&chosen(&[])).is_empty());
            assert_eq!(live_changes(&chosen(&[(Row::Resolution, 1)])), []);
            assert_eq!(
                live_changes(&chosen(&[(Row::AnimationTasks, 1), (Row::Resolution, 1)])),
                [Live::Bool("bTaskletActorSceneGraphUpdates:General", true)]
            );
        }

        #[test]
        fn distances_grow_and_what_goes_live_needs_no_restart() {
            for list in [&LOD_ACTORS, &LOD_OBJECTS, &LOD_ITEMS] {
                let v: Vec<f32> = list.iter().map(|x| x.parse().unwrap()).collect();
                assert!(v.windows(2).all(|w| w[0] <= w[1]), "{v:?}");
            }
            assert_eq!(live_changes(&chosen(&[(Row::Distances, 0)]))[1], Live::Float("fLODFadeOutMultObjects:LOD", 1.5));
            for row in ROWS {
                assert!(live_changes(&chosen(&[(row, 0)])).is_empty() || !restarts(row), "{row:?}");
            }
        }
    }

    fn apply(chosen: &Chosen, row: Row) {
        let changed = |r: Row| row == Row::Profile || row == r;
        if changed(Row::FpsCounter) {
            crate::frame_rate::show(chosen.values[4] == 1);
        }
        if changed(Row::Ambient) || changed(Row::SunShadows) {
            let mut parts = crate::scene_light::wanted();
            if changed(Row::Ambient) {
                parts.ambient_occlusion = chosen.values[8] > 0;
            }
            if changed(Row::SunShadows) {
                parts.sun_shadows = chosen.values[9] > 0;
            }
            crate::scene_light::allow_switch(parts);
        }
        #[cfg(target_os = "horizon")]
        if changed(Row::FrameLimit) {
            wgpu_deko3d::set_present_interval(frame_limit_vblanks(LIMIT_VALUES[chosen.values[3]]));
        }
    }

    /// Guarda las tres copias de las elecciones: `settings.ini` (lo que el host lee), `Fallout.ini`
    /// y `FalloutPrefs.ini` (lo que lee el juego).
    fn save(chosen: &Chosen) -> Result<(), String> {
        let made = save_rows(chosen);
        if made.is_ok() {
            LIVE.lock().unwrap_or_else(|e| e.into_inner()).extend(live_changes(chosen));
        }
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(match &made {
            Ok(()) => "Cambios guardados".into(),
            Err(e) => format!("No se guardo todo: {e}"),
        });
        made
    }

    // Un archivo ausente puede crearse. Si existe y no se puede leer, conservarlo.
    fn editable(path: &std::path::Path) -> Result<String, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    fn save_rows(chosen: &Chosen) -> Result<(), String> {
        let v = chosen.values;
        let mut settings = editable(&settings_path())?;
        let mut fallout = editable(&fallout_path())?;
        let mut prefs = editable(&prefs_path())?;
        let mut save_settings = false;
        let mut save_prefs = false;
        let ours = [
            (Row::Profile, "nv-rs General", "sProfile", PROFILE[v[0]].to_string()),
            (Row::Preset, "nv-rs General", "sPreset", PRESET[v[1]].to_string()),
            (Row::FrameLimit, "nv-rs Display", "iFrameLimit", LIMIT_VALUES[v[3]].to_string()),
            (Row::FpsCounter, "nv-rs Display", "bShowFrameRate", u8::from(v[4] == 1).to_string()),
            (Row::Ambient, "nv-rs Display", "bAmbientOcclusion", u8::from(v[8] > 0).to_string()),
            (Row::Ambient, "nv-rs Display",
                "fAmbientOcclusionStrength",
                AMBIENT[v[8].max(1)].to_string(),
            ),
            (Row::SunShadows, "nv-rs Display", "bSunShadows", u8::from(v[9] > 0).to_string()),
            (Row::SunShadows, "nv-rs Display",
                "bSunShadowsCharacters",
                u8::from(v[9] > 1).to_string(),
            ),
            // Bloque 26: las dos filas de hilos (nvhost las lee al arrancar; `entorno.txt` manda).
            (Row::GameThreads, "nv-rs Threads", "bSteppedThreads", u8::from(v[12] == 1).to_string()),
            (Row::DrawingThread, "nv-rs Threads", "bRenderThread", u8::from(v[13] == 0).to_string()),
        ];
        for (row, section, key, value) in &ours {
            if !chosen.dirty[*row as usize] {
                continue;
            }
            save_settings = true;
            settings = set(&settings, section, key, value);
            fallout = set(&fallout, section, key, value);
        }
        // Bloque 27: `bUseThreadedAI`, `iNumHWThreads` e `iMinGrassSize` quedan como los tiene
        // `Fallout-switch.ini` (0, 3 y 80, medidos en la consola); el perfil ya no los pisa.
        let (width, height) = SIZES[v[2]];
        let graphical = [
            (Row::Resolution, "Display", "iSize W", width.to_string()),
            (Row::Resolution, "Display", "iSize H", height.to_string()),
            (Row::Textures, "Display", "iTexMipMapSkip", MIP_SKIP[v[5]].to_string()),
            (Row::Multisample, "Display", "iMultiSample", [0, 2, 4][v[6]].to_string()),
            (Row::Anisotropy, "Display", "iMaxAnisotropy", [1, 2, 4, 8][v[7]].to_string()),
            (Row::Water, "Water", "bUseWaterReflections", u8::from(v[10] == 1).to_string()),
            // Bloque 27: el juego las lee de `[LOD]` y `[Grass]`; en `[Display]` no hacían nada.
            (Row::Distances, "LOD", "fLODFadeOutMultActors", LOD_ACTORS[v[11]].to_string()),
            (Row::Distances, "LOD", "fLODFadeOutMultObjects", LOD_OBJECTS[v[11]].to_string()),
            (Row::Distances, "LOD", "fLODFadeOutMultItems", LOD_ITEMS[v[11]].to_string()),
            (Row::Distances, "Grass", "fGrassStartFadeDistance", GRASS_FADE[v[11]].to_string()),
            // Bloque 219: las opciones de imagen del launcher original.
            (Row::ScreenEffects, "BlurShader", "bUseBlurShader", u8::from(v[14] == 1).to_string()),
            (Row::ScreenEffects, "BlurShaderHDR", "bDoHighDynamicRange", u8::from(v[14] == 2).to_string()),
            (Row::DepthOfField, "Imagespace", "bDoDepthOfField", v[15].to_string()),
            (Row::RadialBlur, "Imagespace", "iRadialBlurLevel", v[16].to_string()),
            (Row::Decals, "Display", "iMaxDecalsPerFrame", DECAL_VALUES[v[17]].to_string()),
            (Row::WaterRefractions, "Water", "bUseWaterRefractions", v[18].to_string()),
            (Row::WaterDisplacement, "Water", "bUseWaterDisplacements", v[19].to_string()),
            (Row::TransparencyMultisample, "Display", "bTransparencyMultisampling", v[20].to_string()),
        ];
        for (row, section, key, value) in &graphical {
            if !chosen.dirty[*row as usize] {
                continue;
            }
            save_prefs = true;
            prefs = set(&prefs, section, key, value);
            fallout = set(&fallout, section, key, value);
        }
        // b231: el juego sólo lee ésta de Fallout.ini.
        if chosen.dirty[Row::AnimationTasks as usize] {
            fallout = set(&fallout, "General", "bTaskletActorSceneGraphUpdates", ["0", "1"][v[21]]);
        }
        if save_settings {
            write(&settings_path(), &settings)?;
        }
        if save_prefs {
            write(&prefs_path(), &prefs)?;
        }
        write(&fallout_path(), &fallout)
    }

    /// Lo elegido, leído de los INI la primera vez.
    fn load() -> Chosen {
        let settings = read(&settings_path());
        let fallout = read(&fallout_path());
        let prefs = read(&prefs_path());
        let pick = |section: &str, key: &str, list: &[&str], from: &str| {
            get(from, section, key)
                .and_then(|value| {
                    list.iter()
                        .position(|candidate| candidate.eq_ignore_ascii_case(&value))
                })
                .unwrap_or(0)
        };
        let num = |section: &str, key: &str, list: &[u32], from: &str| {
            get(from, section, key)
                .and_then(|value| value.parse::<u32>().ok())
                .and_then(|value| list.iter().position(|&candidate| candidate == value))
                .unwrap_or(0)
        };
        // nvhost elige perfil e hilos en settings. Para Display el host prefiere Fallout.
        let from = |section: &str, key: &str| {
            let (first, second) = if section == "nv-rs Display" {
                (&fallout, &settings)
            } else {
                (&settings, &fallout)
            };
            if get(first, section, key).is_some() { first.as_str() } else { second.as_str() }
        };
        let mut values = [0; ROW_COUNT];
        let mut custom: [Option<String>; ROW_COUNT] = std::array::from_fn(|_| None);
        values[1] = pick("nv-rs General", "sPreset", &PRESET, from("nv-rs General", "sPreset"));
        values[0] = pick("nv-rs General", "sProfile", &PROFILE, from("nv-rs General", "sProfile"));
        let limit = get(from("nv-rs Display", "iFrameLimit"), "nv-rs Display", "iFrameLimit")
            .and_then(|s| s.parse::<u32>().ok());
        values[3] = LIMIT_VALUES.iter().position(|&v| Some(v) == limit).unwrap_or(3);
        if limit != Some(LIMIT_VALUES[values[3]]) {
            custom[3] = Some(limit.map_or_else(|| "Sin definir".into(), |v| v.to_string()));
        }
        for (i, key) in [(0, "sProfile"), (1, "sPreset")] {
            let raw = get(from("nv-rs General", key), "nv-rs General", key);
            if !raw.as_ref().is_some_and(|v| v.eq_ignore_ascii_case(self::values(ROWS[i])[values[i]])) {
                custom[i] = Some("Personalizado".into());
            }
        }
        values[4] = num("nv-rs Display", "bShowFrameRate", &[0, 1], from("nv-rs Display", "bShowFrameRate"));
        values[8] = if get(from("nv-rs Display", "bAmbientOcclusion"), "nv-rs Display", "bAmbientOcclusion").as_deref() == Some("1") {
            match get(from("nv-rs Display", "fAmbientOcclusionStrength"), "nv-rs Display", "fAmbientOcclusionStrength").as_deref() {
                Some("0.5") => 1,
                Some("1.0") | Some("1") => 3,
                _ => 2,
            }
        } else {
            0
        };
        values[9] = match get(from("nv-rs Display", "bSunShadows"), "nv-rs Display", "bSunShadows").as_deref() {
            Some("1") => {
                if get(from("nv-rs Display", "bSunShadowsCharacters"), "nv-rs Display", "bSunShadowsCharacters").as_deref() == Some("1") {
                    2
                } else {
                    1
                }
            }
            _ => 0,
        };
        let width = get(&prefs, "Display", "iSize W");
        let height = get(&prefs, "Display", "iSize H");
        if let (Some(w), Some(h)) = (width, height) {
            if let Some(i) = SIZES.iter().position(|&(x, y)| w == x.to_string() && h == y.to_string()) {
                values[2] = i;
            } else {
                custom[2] = Some(format!("{w}x{h}"));
            }
        } else {
            custom[2] = Some("Sin definir".into());
        }
        for (i, key, options) in [
            (5, "iTexMipMapSkip", MIP_SKIP.as_slice()),
            (6, "iMultiSample", &[0, 2, 4][..]),
            (7, "iMaxAnisotropy", &[1, 2, 4, 8][..]),
        ] {
            values[i] = num("Display", key, options, &prefs);
            let raw = get(&prefs, "Display", key);
            if raw.as_ref().and_then(|s| s.parse::<u32>().ok()) != Some(options[values[i]]) {
                custom[i] = Some(raw.map_or_else(|| "Sin definir".into(), |v| format!("INI {v}")));
            }
        }
        values[10] = num("Water", "bUseWaterReflections", &[0, 1], &prefs);
        let distances = [
            ("LOD", "fLODFadeOutMultActors", LOD_ACTORS),
            ("LOD", "fLODFadeOutMultObjects", LOD_OBJECTS),
            ("LOD", "fLODFadeOutMultItems", LOD_ITEMS),
            ("Grass", "fGrassStartFadeDistance", GRASS_FADE),
        ];
        let actual = distances.map(|(section, key, _)| {
            get(&prefs, section, key).and_then(|v| v.parse::<f32>().ok())
        });
        if let Some(index) = (0..DISTANCES.len()).find(|&index| {
            distances.iter().zip(actual).all(|((_, _, options), value)| {
                value.is_some_and(|v| options[index].parse::<f32>().is_ok_and(|x| (x - v).abs() < 0.01))
            })
        }) {
            values[11] = index;
        } else {
            custom[11] = Some("Personalizadas".into());
        }
        for (index, section, key) in [
            (4, "nv-rs Display", "bShowFrameRate"),
            (8, "nv-rs Display", "bAmbientOcclusion"),
            (9, "nv-rs Display", "bSunShadows"),
            (10, "Water", "bUseWaterReflections"),
            (12, "nv-rs Threads", "bSteppedThreads"),
            (13, "nv-rs Threads", "bRenderThread"),
        ] {
            let source = if section == "Water" { prefs.as_str() } else { from(section, key) };
            if get(source, section, key).is_none() {
                custom[index] = Some("Sin definir".into());
            }
        }
        values[12] = usize::from(
            get(from("nv-rs Threads", "bSteppedThreads"), "nv-rs Threads", "bSteppedThreads").as_deref() == Some("1"),
        );
        values[13] = usize::from(
            get(from("nv-rs Threads", "bRenderThread"), "nv-rs Threads", "bRenderThread").as_deref() == Some("0"),
        );
        // Bloque 219. Sin `bUseBlurShader` en el INI vale el de `Fallout_default.ini` (1, Bloom).
        values[14] = if get(&prefs, "BlurShaderHDR", "bDoHighDynamicRange").as_deref() == Some("1") {
            2
        } else if get(&prefs, "BlurShader", "bUseBlurShader").as_deref() == Some("0") {
            0
        } else {
            1
        };
        if get(&prefs, "BlurShader", "bUseBlurShader").is_none()
            && get(&prefs, "BlurShaderHDR", "bDoHighDynamicRange").as_deref() != Some("1")
        {
            custom[14] = Some("Bloom (de fabrica)".into());
        }
        for (index, section, key, options) in [
            (15, "Imagespace", "bDoDepthOfField", &[0u32, 1][..]),
            (16, "Imagespace", "iRadialBlurLevel", &[0, 1, 2][..]),
            (17, "Display", "iMaxDecalsPerFrame", &DECAL_VALUES[..]),
            (18, "Water", "bUseWaterRefractions", &[0, 1][..]),
            (19, "Water", "bUseWaterDisplacements", &[0, 1][..]),
            (20, "Display", "bTransparencyMultisampling", &[0, 1][..]),
        ] {
            values[index] = num(section, key, options, &prefs);
            let raw = get(&prefs, section, key);
            if raw.as_ref().and_then(|s| s.parse::<u32>().ok()) != Some(options[values[index]]) {
                custom[index] = Some(raw.map_or_else(|| "Sin definir".into(), |v| format!("INI {v}")));
            }
        }
        match get(&fallout, "General", "bTaskletActorSceneGraphUpdates").as_deref() {
            Some("0") => values[21] = 0,
            Some("1") => values[21] = 1,
            raw => custom[21] = Some(raw.map_or_else(|| "Sin definir".into(), |v| format!("INI {v}"))),
        }
        Chosen {
            values,
            row: 0,
            dirty: [false; ROW_COUNT],
            custom,
            limit: std::env::var("NV_FRAME_LIMIT").ok()
                .and_then(|s| s.trim().parse::<u32>().ok()).or(limit).unwrap_or(0),
        }
    }

    /// Carga la configuración sin crear archivos ni seleccionar un perfil.
    pub fn load_settings() {
        drop(state_guard());
    }

    /// Si el panel está abierto (el juego no debe ver ningún botón).
    pub fn open() -> bool {
        OPEN.load(Ordering::Relaxed)
    }

    /// `L + R + -` mantenido: abre el panel o lo cierra, una vez por pulsación, y devuelve `true`
    /// mientras el acorde sea suyo: el que lo llamó no manda al juego ni un botón de ese paso (el
    /// `-` que lo abre no puede, además, contar como «cerrar» en el mismo paso).
    pub fn chord(held: bool) -> bool {
        let mut state = HELD.lock().unwrap_or_else(|e| e.into_inner());
        let was = state[10];
        state[10] = held;
        if !held || was {
            return held;
        }
        let now = !OPEN.load(Ordering::Relaxed);
        if !now {
            save_pending();
        }
        OPEN.store(now, Ordering::Relaxed);
        true
    }

    /// Un paso del panel con el mando (`held` de cada botón). Devuelve `true` cuando este paso lo
    /// cerró, para que el que lo llamó no deje pasar la misma pulsación al juego.
    #[allow(clippy::too_many_arguments)]
    pub fn pad(
        up: bool,
        down: bool,
        left: bool,
        right: bool,
        a: bool,
        b: bool,
        l: bool,
        r: bool,
        zl: bool,
        zr: bool,
    ) -> bool {
        let mut state = HELD.lock().unwrap_or_else(|e| e.into_inner());
        let held = [up, down, left, right, a, b, l, r, zl, zr];
        let mut pressed = [false; 11];
        for (i, &now) in held.iter().enumerate() {
            pressed[i] = now && !state[i];
            state[i] = now;
        }
        if pressed[5] {
            save_pending();
            OPEN.store(false, Ordering::Relaxed);
            return true;
        }
        if pressed[6] || pressed[7] {
            save_pending();
        }
        // L y R cambian de pestaña (bloque 154: tres, la última la de depuración).
        if pressed[6] {
            TAB.store((TAB.load(Ordering::Relaxed) + TABS - 1) % TABS, Ordering::Relaxed);
        }
        if pressed[7] {
            TAB.store((TAB.load(Ordering::Relaxed) + 1) % TABS, Ordering::Relaxed);
        }
        if TAB.load(Ordering::Relaxed) == 1 {
            return pad_nvrs(&pressed);
        }
        if TAB.load(Ordering::Relaxed) == 2 {
            return pad_mods(&pressed);
        }
        if TAB.load(Ordering::Relaxed) == 3 {
            return pad_debug(&pressed);
        }
        let mut guard = state_guard();
        let Some(chosen) = guard.as_mut() else {
            return false;
        };
        if pressed[0] {
            chosen.row = (chosen.row + ROWS.len() - 1) % ROWS.len();
        }
        if pressed[1] {
            chosen.row = (chosen.row + 1) % ROWS.len();
        }
        if pressed[2] || pressed[3] {
            let row = ROWS[chosen.row];
            let count = values(row).len();
            let at = chosen.values[chosen.row];
            let next = if chosen.custom[chosen.row].is_some() {
                if pressed[2] { count - 1 } else { 0 }
            } else if pressed[2] {
                (at + count - 1) % count
            } else {
                (at + 1) % count
            };
            chosen.values[chosen.row] = next;
            if row == Row::Profile {
                // Los perfiles no cambian texturas ni hilos elegidos por separado.
                for (i, value) in profile_values(next).into_iter().enumerate().take(12) {
                    if ROWS[i] != Row::Textures {
                        chosen.values[i] = value;
                        chosen.custom[i] = None;
                        chosen.dirty[i] = true;
                    }
                }
            } else {
                chosen.custom[chosen.row] = None;
                chosen.dirty[chosen.row] = true;
            }
            if matches!(row, Row::Profile | Row::FrameLimit) {
                chosen.limit = LIMIT_VALUES[chosen.values[3]];
            }
            apply(chosen, row);
        }
        if pressed[4] && chosen.dirty.contains(&true) && save(chosen).is_ok() {
            chosen.dirty.fill(false);
        }
        false
    }

    /// Un paso del mando en la pestaña de mods: Arriba/Abajo eligen, A activa o desactiva, ZL/ZR
    /// suben y bajan la prioridad en el orden de carga. Cada cambio se guarda en `Plugins.txt` al
    /// momento (y en `loadorder.txt` si existe): el juego los lee al arrancar.
    fn pad_mods(pressed: &[bool; 11]) -> bool {
        let mut guard = MODS.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load_mods());
        }
        let Some(mods) = guard.as_mut() else {
            return false;
        };
        if mods.list.is_empty() {
            return false;
        }
        let last = mods.list.len() - 1;
        if pressed[0] {
            mods.cursor = if mods.cursor == 0 { last } else { mods.cursor - 1 };
        }
        if pressed[1] {
            mods.cursor = if mods.cursor == last { 0 } else { mods.cursor + 1 };
        }
        // ZL/ZR: el plugin cambia de sitio en el orden de carga, sin cruzar la frontera de los
        // maestros (el juego lee un `.esp` por delante de un `.esm` como si no estuviera).
        if pressed[8] || pressed[9] {
            let at = mods.cursor;
            let to = if pressed[8] {
                at.checked_sub(1)
            } else {
                (at + 1 <= last).then_some(at + 1)
            };
            if let Some(to) = to.filter(|&to| mods.list[at].esm == mods.list[to].esm) {
                mods.list.swap(at, to);
                mods.cursor = to;
                let _ = save_mods(mods);
            }
        }
        if pressed[4] {
            if mods.list[mods.cursor].name.eq_ignore_ascii_case(MASTER) {
                *SAID.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some("FalloutNV.esm se queda activo: el juego no arranca sin el".into());
            } else {
                mods.list[mods.cursor].active = !mods.list[mods.cursor].active;
                let _ = save_mods(mods);
            }
        }
        // El cursor se queda a la vista.
        if mods.cursor < mods.top {
            mods.top = mods.cursor;
        }
        if mods.cursor >= mods.top + MOD_ROWS {
            mods.top = mods.cursor + 1 - MOD_ROWS;
        }
        false
    }

    fn state_guard() -> std::sync::MutexGuard<'static, Option<Chosen>> {
        let mut guard = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load());
        }
        guard
    }

    /// El límite de frames pedido, en vivo (0: sin límite).
    pub fn frame_limit() -> u32 {
        let guard = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .map_or(0, |chosen| chosen.limit)
    }

    /// El texto del panel: la cabecera, las dos secciones y una línea por parámetro, con `>` en
    /// la fila elegida y `*` en las que se aplican al reiniciar.
    pub fn text() -> String {
        if TAB.load(Ordering::Relaxed) == 1 {
            return nvrs_text();
        }
        if TAB.load(Ordering::Relaxed) == 2 {
            return mods_text();
        }
        if TAB.load(Ordering::Relaxed) == 3 {
            return debug_text();
        }
        let guard = state_guard();
        let Some(chosen) = guard.as_ref() else {
            return String::new();
        };
        let mut out = String::new();
        out.push_str(" AJUSTES DE NV-RS - FALLOUT: NEW VEGAS - 1/4 Graficos\n");
        out.push_str(TAB_LINE);
        out.push_str(" Arriba/Abajo elegir   Izq/Der cambiar   A guardar (y al cerrar)   B cerrar\n");
        out.push_str(" * reiniciar para aplicar todo    ! definido en entorno.txt al arrancar\n");
        // Bloque 219: con 22 filas la lista no entra; se ve una ventana que sigue al cursor.
        let first = chosen.row.saturating_sub(VISIBLE_ROWS / 2).min(ROW_COUNT - VISIBLE_ROWS);
        let shown = first..first + VISIBLE_ROWS;
        out.push_str(if first > 0 { " ...\n" } else { "\n" });
        for (i, &row) in ROWS.iter().enumerate() {
            if !shown.contains(&i) {
                continue;
            }
            if i == 0 {
                out.push_str(" LANZADOR\n");
            }
            if row == Row::ScreenEffects {
                out.push_str(" IMAGEN (LANZADOR ORIGINAL)\n");
            }
            if row == Row::FrameLimit {
                out.push_str(" GRAFICOS Y RENDIMIENTO\n");
            }
            if row == Row::GameThreads {
                out.push_str(" HILOS\n");
            }
            let cursor = if i == chosen.row { '>' } else { ' ' };
            let env = if ENV_ROWS.load(Ordering::Relaxed) & (1 << row as usize) != 0 { '!' } else { ' ' };
            let star = if restarts(row) { '*' } else { ' ' };
            out.push_str(&format!(
                "{cursor} {:<29}{:>18}{star}{env}\n",
                title(row),
                chosen.custom[i].as_deref().unwrap_or(values(row)[chosen.values[i]])
            ));
        }
        out.push_str(if shown.end < ROW_COUNT { " ...\n" } else { "\n" });
        let said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(line) = said.as_ref() {
            out.push_str(&format!(" {line}\n"));
        }
        out
    }

    /// El texto de la pestaña de mods: la cabecera, los plugins que caben (con `[X]` el activo y
    /// `>` el elegido), cuántos hay de cada clase y el aviso de que se aplica al reiniciar.
    fn mods_text() -> String {
        let mut guard = MODS.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(load_mods());
        }
        let Some(mods) = guard.as_ref() else {
            return String::new();
        };
        let mut out = String::new();
        out.push_str(" AJUSTES DE NV-RS - FALLOUT: NEW VEGAS - 3/4 Mods\n");
        out.push_str(TAB_LINE);
        out.push_str(" Arriba/Abajo elegir   A activar/desactivar   ZL/ZR prioridad   B cerrar\n");
        let masters = mods.list.iter().filter(|m| m.esm).count();
        let plugins = mods.list.len() - masters;
        let active = mods.list.iter().filter(|m| m.active).count();
        out.push_str(&format!(
            " MODS: {masters} .esm, {plugins} .esp, {active} activos\n"
        ));
        if mods.list.is_empty() {
            out.push_str(" No hay .esm ni .esp en own/game/Data\n");
        }
        let end = (mods.top + MOD_ROWS).min(mods.list.len());
        for i in mods.top..end {
            let m = &mods.list[i];
            let cursor = if i == mods.cursor { '>' } else { ' ' };
            let check = if m.active { 'X' } else { ' ' };
            // La fuente del overlay es ASCII y el panel es ancho: lo que no entra se corta.
            let name: String = m.name.chars().take(44).collect();
            out.push_str(&format!("{cursor} [{check}] {name}\n"));
        }
        if mods.list.len() > MOD_ROWS {
            out.push_str(&format!(
                " {}-{} de {}\n",
                mods.top + 1,
                end,
                mods.list.len()
            ));
        }
        out.push_str(" Los cambios se aplican al reiniciar el juego\n");
        let said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(line) = said.as_ref() {
            out.push_str(&format!(" {line}\n"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn text(m: &Meter) -> Option<(String, String)> {
        m.readout()
            .0
            .map(lines)
            .map(|[a, b]| (a.as_str().to_string(), b.as_str().to_string()))
    }

    /// Nothing until the first quarter second is over; then the average over the last two
    /// periods and the slowest frame over the last four, as text.
    #[test]
    fn the_average_and_the_slowest_frame_from_fixed_frame_times() {
        let mut m = Meter::default();
        for _ in 0..24 {
            m.frame(ms(10));
        }
        assert_eq!(text(&m), None, "the first period is not over");
        m.frame(ms(10));
        assert_eq!(text(&m), Some(("100 fps".into(), "max 10.0 ms".into())));
        // A 40 ms stutter among 10 ms frames: the average barely moves, the slowest shows it.
        m.frame(ms(40));
        for _ in 0..22 {
            m.frame(ms(10));
        }
        // The second period ends at 250 ms (22 frames; the last 10 ms frame starts the third):
        // 47 frames in 500 ms.
        assert_eq!(text(&m), Some(("94 fps".into(), "max 40.0 ms".into())));
        // Two more periods of 10 ms frames: the stutter has left the average, not the slowest.
        for _ in 0..50 {
            m.frame(ms(10));
        }
        assert_eq!(text(&m), Some(("100 fps".into(), "max 40.0 ms".into())));
        // A third: still within the last four periods (the last second).
        for _ in 0..25 {
            m.frame(ms(10));
        }
        assert_eq!(text(&m), Some(("100 fps".into(), "max 40.0 ms".into())));
        // A fourth: the stutter's period is the fifth back, out of the last second.
        for _ in 0..25 {
            m.frame(ms(10));
        }
        assert_eq!(text(&m), Some(("100 fps".into(), "max 10.0 ms".into())));
    }

    /// Whole frames a second rounded to the nearest, the slowest frame to a tenth of a ms.
    #[test]
    fn the_numbers_are_rounded_to_whole_frames_and_tenths_of_a_millisecond() {
        let mut m = Meter::default();
        // 6.944 ms frames (144 a second): 37 of them make 256.9 ms.
        for _ in 0..37 {
            m.frame(Duration::from_micros(6_944));
        }
        assert_eq!(text(&m), Some(("144 fps".into(), "max 6.9 ms".into())));
        let mut m = Meter::default();
        // 16.65 ms frames: 16 of them in 266.4 ms, 60.06 a second, show 60; the frame 16.7
        // (16.65 rounds up).
        for _ in 0..16 {
            m.frame(Duration::from_micros(16_650));
        }
        assert_eq!(text(&m), Some(("60 fps".into(), "max 16.7 ms".into())));
        // A long hitch: one frame of 1.5 s.
        let mut m = Meter::default();
        m.frame(ms(1500));
        assert_eq!(text(&m), Some(("1 fps".into(), "max 1500.0 ms".into())));
        let [a, b] = lines(Readout {
            fps: 99_999,
            slowest_tenths_ms: 99_999,
        });
        assert_eq!((a.as_str(), b.as_str()), ("99999 fps", "max 9999.9 ms"));
    }

    /// The meter takes its frames from the presents' times; a reset forgets the time since the
    /// last one (the counter was off), and every readout has a new generation.
    #[test]
    fn presents_make_frames_and_a_reset_forgets_the_gap() {
        let mut m = Meter::default();
        let t0 = Instant::now();
        for i in 0..=25u64 {
            m.presented(t0 + ms(10 * i));
        }
        let (r, g) = m.readout();
        assert_eq!(r.map(|r| r.fps), Some(100));
        m.reset();
        assert_eq!(m.readout(), (None, g + 1));
        // The first present after the reset only starts the clock: the 10 s gap is no frame.
        for i in 0..=25u64 {
            m.presented(t0 + Duration::from_secs(10) + ms(20 * i));
        }
        let (r, g2) = m.readout();
        assert_eq!(
            r,
            Some(Readout {
                fps: 50,
                slowest_tenths_ms: 200
            })
        );
        assert!(g2 > g + 1);
    }

    /// A window that took no frame (minimised) or was away (Alt-Tab): the time until the next
    /// present is not shown as a slow frame; a slow frame the game itself gave still is.
    #[test]
    fn time_away_is_no_frame_but_a_slow_frame_is() {
        let t0 = Instant::now();
        let run = |away: bool| {
            let mut m = Meter::default();
            let mut t = t0;
            for _ in 0..=10 {
                m.presented(t);
                t += ms(10);
            }
            // 8 s without a frame, then 10 ms frames until a period ends.
            if away {
                m.no_frame();
            }
            t += Duration::from_secs(8);
            for _ in 0..=30 {
                m.presented(t);
                t += ms(10);
            }
            m.readout().0.map(|r| r.slowest_tenths_ms)
        };
        assert_eq!(run(true), Some(100), "away: the slowest is a 10 ms frame");
        assert_eq!(
            run(false),
            Some(80_100),
            "a stall the player saw shows in full"
        );
    }

    /// F11 toggles once per press: its repeats while held and its release change nothing, and
    /// every F11 message is taken (the game never sees it); other keys pass and change nothing.
    #[test]
    fn f11_toggles_once_per_press_and_never_reaches_the_game() {
        let _switch = crate::scene_light::SWITCH_TESTS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        show(false);
        let (down, up, sys_down) = (0x100, 0x101, 0x104);
        let repeat = 1 << 30;
        // No wgpu device on the game's window (the real Direct3D 9 draws): F11 is the game's.
        set_window_device(false);
        assert!(!window_key(down, KEY, 0x0057_0001, false));
        assert!(!window_key(
            up,
            KEY,
            0x0057_0001 | repeat | (1 << 31),
            false
        ));
        assert!(!shown(), "no counter to show");
        set_window_device(true);
        assert!(window_key(down, KEY, 0x0057_0001, false));
        assert!(shown());
        for _ in 0..20 {
            assert!(window_key(down, KEY, 0x0057_0001 | repeat, false));
        }
        assert!(shown(), "held: no flutter");
        assert!(window_key(up, KEY, 0x0057_0001 | repeat | (1 << 31), false));
        assert!(shown(), "the release changes nothing");
        assert!(window_key(sys_down, KEY, 0x0057_0001, false));
        assert!(!shown(), "pressed again (with Alt too): off");
        // F12 (the report), F10, Escape and a character pass, and change nothing.
        for vk in [0x7b, 0x79, 0x1b, 0x41] {
            assert!(!window_key(down, vk, 0x0001_0001, false));
            assert!(!window_key(down, vk, 0x0001_0001, true), "with Shift too");
        }
        // Not a key message.
        assert!(!window_key(0x102, KEY, 0, false));
        assert!(!shown());
        // Another window layer's F11 (by its own key codes): the same rules.
        assert!(key(true, false, false));
        assert!(shown());
        assert!(key(true, true, false) && key(false, true, false));
        assert!(shown(), "held and let go: still on");
        assert!(key(true, false, false));
        assert!(!shown());
        // Shift+F11 while the new lighting cannot be switched (the real Direct3D 9, a test run):
        // the counter's, as F11.
        crate::scene_light::forbid_switch();
        assert!(key(true, false, true));
        assert!(shown());
        assert!(key(true, false, true));
        assert!(!shown());
        set_window_device(false);
        assert!(!key(true, false, false));
        assert!(!shown(), "no wgpu device: the game's key");
    }

    /// Shift+F11 switches the new lighting while it can be switched (its first press only), the
    /// counter untouched; plain F11 is still the counter's; with no wgpu device on the game's
    /// window both are the game's and nothing changes.
    #[test]
    fn shift_f11_switches_the_new_lighting() {
        use crate::scene_light::{allow_switch, forbid_switch, wanted, Parts};
        let _switch = crate::scene_light::SWITCH_TESTS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (down, up) = (0x100, 0x101);
        let repeat = 1 << 30;
        show(false);
        set_window_device(true);
        allow_switch(Parts::default());
        assert!(window_key(down, KEY, 0x0057_0001, true));
        assert_eq!(wanted(), Parts::ALL, "from the original's look: all of it");
        assert!(!shown(), "the counter is not touched");
        for _ in 0..5 {
            assert!(window_key(down, KEY, 0x0057_0001 | repeat, true));
        }
        assert!(window_key(up, KEY, 0x0057_0001 | repeat | (1 << 31), true));
        assert_eq!(wanted(), Parts::ALL, "held and let go: one switch");
        // Through another window layer's keys: the next part.
        assert!(key(true, false, true));
        assert_eq!(wanted(), Parts::ALL.next());
        // Plain F11 is the counter's.
        assert!(key(true, false, false));
        assert!(shown());
        assert_eq!(wanted(), Parts::ALL.next());
        assert!(key(true, false, false));
        assert!(!shown());
        // No wgpu device: the game's key, nothing switched.
        set_window_device(false);
        assert!(!key(true, false, true));
        assert_eq!(wanted(), Parts::ALL.next());
        forbid_switch();
    }

    /// The quads: a plate in the top-right corner, then each character right-aligned on its line,
    /// a space drawn as nothing; all inside the window.
    #[test]
    fn the_readout_sits_in_the_top_right_corner() {
        let mut out = [[0.0; QUAD_FLOATS]; MAX_QUADS];
        let l = lines(Readout {
            fps: 144,
            slowest_tenths_ms: 93,
        });
        let n = layout(&l, (1920, 1080), (12, 24), &mut out);
        // "144 fps" has 6 drawn characters, "max 9.3 ms" 8.
        assert_eq!(n, 1 + 6 + 8);
        let px = |q: &[f32; QUAD_FLOATS]| {
            (
                ((q[0] + 1.0) / 2.0 * 1920.0).round(),
                ((1.0 - q[1] - q[3]) / 2.0 * 1080.0).round(),
                (q[2] / 2.0 * 1920.0).round(),
                (q[3] / 2.0 * 1080.0).round(),
            )
        };
        // The plate: 10 characters wide plus 8 pixels each side, 12 pixels from the edges.
        assert_eq!(
            px(&out[0]),
            (1920.0 - 12.0 - 120.0 - 16.0, 12.0, 136.0, 64.0)
        );
        assert!(out[0][4] < 0.0, "the plate takes no glyph");
        // The last character of each line ends 8 pixels inside the plate's right edge.
        assert_eq!(px(&out[6]), (1920.0 - 20.0 - 12.0, 20.0, 12.0, 24.0));
        assert_eq!(px(&out[14]), (1920.0 - 20.0 - 12.0, 44.0, 12.0, 24.0));
        // The 's' of "fps" is the strip's 14th glyph.
        let count = GLYPHS.len() as f32;
        assert_eq!(out[6][4], 13.0 / count);
        assert_eq!(glyph_height(1080), 24);
        assert_eq!(glyph_height(480), 14);
        assert_eq!(glyph_height(2160), 48);
    }

    /// A note shows until its time is up, and not from then on.
    #[test]
    fn a_note_shows_until_its_time_is_up() {
        let now = std::time::Instant::now();
        let until = now + NOTE_TIME;
        assert!(note_shows(until, now));
        assert!(note_shows(until, until - Duration::from_millis(1)));
        assert!(!note_shows(until, until));
        assert!(!note_shows(until, until + Duration::from_secs(1)));
    }

    /// The note's plate and text sit in the top-right corner, right-aligned with the counter's
    /// plate: in its place while the counter is hidden, a padding under it while it shows; the
    /// text inside the plate at its own size, the plate dark and taking no texture.
    #[test]
    fn the_note_sits_under_the_counter() {
        let px = |q: &[f32; QUAD_FLOATS]| {
            (
                ((q[0] + 1.0) / 2.0 * 1920.0).round(),
                ((1.0 - q[1] - q[3]) / 2.0 * 1080.0).round(),
                (q[2] / 2.0 * 1920.0).round(),
                (q[3] / 2.0 * 1080.0).round(),
            )
        };
        // Glyphs 24 high at 1080 lines: a padding of 8, a margin of 12 (the counter's).
        let alone = note_layout((300, 24), (1920, 1080), 24, false);
        assert_eq!(
            px(&alone[0]),
            (1920.0 - 12.0 - 300.0 - 16.0, 12.0, 316.0, 40.0)
        );
        assert_eq!(px(&alone[1]), (1920.0 - 20.0 - 300.0, 20.0, 300.0, 24.0));
        assert!(alone[0][4] < 0.0, "the plate takes no texture");
        assert_eq!(alone[1][4..8], [0.0, 0.0, 1.0, 1.0], "the whole text image");
        // Under the counter's plate (12 down, 64 high: two lines and their padding), a padding
        // between them.
        let below = note_layout((300, 24), (1920, 1080), 24, true);
        assert_eq!(px(&below[0]).1, 12.0 + 64.0 + 8.0);
        assert_eq!(px(&below[0]).0, px(&alone[0]).0);
        assert_eq!(px(&below[1]).1, px(&below[0]).1 + 8.0);
    }
}
