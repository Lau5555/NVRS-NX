//! El backend nulo de la etapa 2: decodifica los paquetes nativos y cuenta lo que el backend real
//! va a tener que hacer. No crea device, no dibuja y no toca deko3d.
//!
//! Los conteos se comparten ([`Counts`] es un `Arc<Mutex<_>>` clonable) porque `Stream` se queda
//! con el backend: quien lo armó guarda un clon y lee el informe después de `submit`.

use d3d9_stream::native::{entries, Entry};
use d3d9_stream::{Backend, Cmd, Data, Reply};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard};

/// Lo que el backend contó, por tipo de entrada y por comando. `Clone` comparte los conteos.
#[derive(Clone, Default)]
pub struct Counts(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    packets: u64,
    packet_bytes: u64,
    bad_packets: u64,
    entries: BTreeMap<&'static str, u64>,
    commands: BTreeMap<&'static str, u64>,
    draws: u64,
    vertices: u64,
    presents: u64,
}

impl Counts {
    pub fn new() -> Counts {
        Counts::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Cuántas entradas de ese tipo llegaron (`"RenderStates"`, `"Draw"`, …).
    pub fn entry(&self, name: &str) -> u64 {
        self.lock().entries.get(name).copied().unwrap_or(0)
    }

    /// Cuántos comandos de ese nombre llegaron (`"Packets"`, `"Clear"`, `"Present"`, …).
    pub fn command(&self, name: &str) -> u64 {
        self.lock().commands.get(name).copied().unwrap_or(0)
    }

    pub fn packets(&self) -> u64 {
        self.lock().packets
    }

    pub fn packet_bytes(&self) -> u64 {
        self.lock().packet_bytes
    }

    pub fn bad_packets(&self) -> u64 {
        self.lock().bad_packets
    }

    pub fn draws(&self) -> u64 {
        self.lock().draws
    }

    pub fn vertices(&self) -> u64 {
        self.lock().vertices
    }

    pub fn presents(&self) -> u64 {
        self.lock().presents
    }

    /// El informe, en líneas estables (ordenadas) para poder compararlo entre corridas.
    pub fn text(&self) -> String {
        let g = self.lock();
        let mut s = String::new();
        let _ = writeln!(
            s,
            "paquetes nativos: {} ({} B), rotos: {}",
            g.packets, g.packet_bytes, g.bad_packets
        );
        let total: u64 = g.entries.values().sum();
        let _ = writeln!(s, "entradas: {total}");
        for (name, n) in &g.entries {
            let _ = writeln!(s, "  {name} {n}");
        }
        let total: u64 = g.commands.values().sum();
        let _ = writeln!(s, "comandos: {total}");
        for (name, n) in &g.commands {
            let _ = writeln!(s, "  {name} {n}");
        }
        let _ = writeln!(s, "dibujos: {} (vértices {})", g.draws, g.vertices);
        let _ = writeln!(s, "presentes: {}", g.presents);
        s
    }
}

impl Inner {
    fn entry(&mut self, name: &'static str) {
        *self.entries.entry(name).or_insert(0) += 1;
    }

    fn command(&mut self, name: &'static str) {
        *self.commands.entry(name).or_insert(0) += 1;
    }

    fn draw(&mut self, vertices: u64) {
        self.draws += 1;
        self.vertices = self.vertices.saturating_add(vertices);
    }
}

/// Los vértices que dibuja `primitives` primitivas del tipo `kind` (`D3DPT_*`).
fn vertices(kind: u32, primitives: u32) -> u64 {
    let p = primitives as u64;
    match kind {
        1 => p,         // point list
        2 => 2 * p,     // line list
        3 => p + 1,     // line strip
        4 => 3 * p,     // triangle list
        5 | 6 => p + 2, // triangle strip / fan
        _ => 0,
    }
}

/// El backend de la etapa 2: cuenta los comandos y las entradas de cada paquete nativo.
#[derive(Default)]
pub struct NullBackend {
    counts: Counts,
}

impl NullBackend {
    pub fn new() -> NullBackend {
        NullBackend {
            counts: Counts::new(),
        }
    }

    /// Un backend que suma a conteos que ya existen (el que arma el stream guarda este clon).
    pub fn with(counts: Counts) -> NullBackend {
        NullBackend { counts }
    }

    pub fn counts(&self) -> Counts {
        self.counts.clone()
    }
}

impl Backend for NullBackend {
    fn execute(&mut self, cmd: Cmd<Data<'_>>) -> Reply {
        {
            let mut g = self.counts.lock();
            g.command(cmd.name());
            match &cmd {
                Cmd::Packets { packets, .. } => {
                    let bytes = packets.bytes();
                    g.packets += 1;
                    g.packet_bytes += bytes.len() as u64;
                    for entry in entries(bytes.as_ref()) {
                        let Ok(entry) = entry else {
                            g.bad_packets += 1;
                            break;
                        };
                        match entry {
                            Entry::RenderStates(_) => g.entry("RenderStates"),
                            Entry::StageStates(_) => g.entry("StageStates"),
                            Entry::SamplerStates(_) => g.entry("SamplerStates"),
                            Entry::Textures(_) => g.entry("Textures"),
                            Entry::Shader { .. } => g.entry("Shader"),
                            Entry::Layout { .. } => g.entry("Layout"),
                            Entry::Streams(_) => g.entry("Streams"),
                            Entry::Indices(_) => g.entry("Indices"),
                            Entry::Constants { .. } => g.entry("Constants"),
                            Entry::Viewport(_) => g.entry("Viewport"),
                            Entry::Scissor(_) => g.entry("Scissor"),
                            Entry::ClipPlane { .. } => g.entry("ClipPlane"),
                            Entry::Draw { kind, count, .. } => {
                                g.entry("Draw");
                                let n = vertices(kind, count);
                                g.draw(n);
                            }
                            Entry::DrawIndexed { kind, count, .. } => {
                                g.entry("DrawIndexed");
                                let n = vertices(kind, count);
                                g.draw(n);
                            }
                            Entry::DrawUp { kind, count, .. } => {
                                g.entry("DrawUp");
                                let n = vertices(kind, count);
                                g.draw(n);
                            }
                            Entry::Target { .. } => g.entry("Target"),
                            Entry::DepthStencil(_) => g.entry("DepthStencil"),
                            Entry::Clear { .. } => g.entry("Clear"),
                            Entry::StretchRect { .. } => g.entry("StretchRect"),
                            Entry::QueryIssue { .. } => g.entry("QueryIssue"),
                            Entry::Words { .. } => g.entry("Words"),
                        }
                    }
                }
                Cmd::DrawPrimitive { kind, count, .. } => {
                    let n = vertices(*kind, *count);
                    g.draw(n);
                }
                Cmd::DrawIndexedPrimitive { kind, count, .. } => {
                    let n = vertices(*kind, *count);
                    g.draw(n);
                }
                Cmd::DrawPrimitiveUp { kind, count, .. } => {
                    let n = vertices(*kind, *count);
                    g.draw(n);
                }
                Cmd::Present { .. } => g.presents += 1,
                _ => {}
            }
        }
        // Etapa 2b: el juego tiene que seguir hasta el menú aunque no se dibuje, así que el device
        // "existe" (sin objeto nativo). La etapa 3 contesta con el device de deko3d de verdad.
        match &cmd {
            Cmd::CreateDevice { .. } => Reply::Device {
                created: true,
                native: None,
            },
            Cmd::ReadSurface { .. } => Reply::Bytes(None),
            Cmd::GetRenderTargetData { .. } => Reply::Rows(None),
            Cmd::QueryGetData { .. } => Reply::Query(None),
            _ => Reply::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d3d9_stream::native::Recorder;
    use d3d9_stream::Stream;

    fn frame() -> Vec<u8> {
        let mut r = Recorder::new();
        r.set_render_state(7, 1);
        r.set_render_state(22, 1);
        r.set_viewport([0, 0, 1280, 720, 0f32.to_bits(), 1f32.to_bits()]);
        r.set_scissor([0, 0, 1280, 720]);
        r.set_shader(false, 0x6000);
        r.set_layout(true, 0x112);
        r.set_stream(0, 0x3000, 0, 32);
        r.set_indices(0x4000);
        r.set_texture(0, 0x5000);
        let constants: Vec<u8> = (0u32..16).flat_map(|i| i.to_le_bytes()).collect();
        r.set_constants(0, 0, 4, &constants);
        // D3DPT_TRIANGLELIST, una primitiva: un triángulo. `DrawPrimitiveUp` deja el stream 0
        // vacío: el paquete siguiente lo dice (2 entradas Streams).
        r.draw(4, 0, 1);
        r.draw_up(4, 1, 12, &[0u8; 36]);
        r.packets().to_vec()
    }

    #[test]
    fn un_frame_nativo_pasa_por_el_stream_y_se_cuenta() {
        let bytes = frame();
        let counts = Counts::new();
        let backend = NullBackend::with(counts.clone());
        let mut stream = Stream::direct(Box::new(backend));
        let reply = stream.submit(Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&bytes),
        });
        assert!(matches!(reply, Reply::None));
        stream.submit(Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });

        assert_eq!(counts.packets(), 1);
        assert!(counts.packet_bytes() > 0);
        assert_eq!(counts.bad_packets(), 0);
        assert_eq!(counts.entry("RenderStates"), 1);
        assert_eq!(counts.entry("Viewport"), 1);
        assert_eq!(counts.entry("Scissor"), 1);
        assert_eq!(counts.entry("Shader"), 1);
        assert_eq!(counts.entry("Layout"), 1);
        assert_eq!(
            counts.entry("Streams"),
            2,
            "el stream 0 queda vacío tras DrawUp"
        );
        assert_eq!(counts.entry("Indices"), 1);
        assert_eq!(counts.entry("Textures"), 1);
        assert_eq!(counts.entry("Constants"), 1);
        assert_eq!(counts.entry("Draw"), 1);
        assert_eq!(counts.entry("DrawUp"), 1);
        assert_eq!(counts.draws(), 2);
        assert_eq!(counts.vertices(), 6);
        assert_eq!(counts.command("Packets"), 1);
        assert_eq!(counts.command("Present"), 1);
        assert_eq!(counts.presents(), 1);

        let text = counts.text();
        assert!(text.contains("paquetes nativos: 1"), "{text}");
        assert!(text.contains("RenderStates 1"), "{text}");
    }

    #[test]
    fn los_comandos_de_dibujo_tambien_cuentan() {
        let counts = Counts::new();
        let mut backend = NullBackend::with(counts.clone());
        backend.execute(Cmd::DrawPrimitive {
            device: 1,
            kind: 4,
            start: 0,
            count: 2,
        });
        backend.execute(Cmd::DrawPrimitiveUp {
            device: 1,
            kind: 5,
            count: 1,
            stride: 12,
            vertices: Data::Bytes(&[0u8; 36]),
        });
        assert_eq!(counts.draws(), 2);
        assert_eq!(counts.vertices(), 9);
        assert_eq!(counts.command("DrawPrimitive"), 1);
        assert_eq!(counts.command("DrawPrimitiveUp"), 1);
    }

    #[test]
    fn un_paquete_roto_se_anota_y_no_se_sigue_leyendo() {
        let counts = Counts::new();
        let mut backend = NullBackend::with(counts.clone());
        // Una entrada de un tipo que no existe: ni cero paquetes bien leídos ni pánico.
        backend.execute(Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&[0xFF, 0, 0, 0]),
        });
        assert_eq!(counts.packets(), 1);
        assert_eq!(counts.bad_packets(), 1);
        assert_eq!(counts.entry("Draw"), 0);
    }

    #[test]
    fn el_device_nulo_existe_para_que_el_juego_siga() {
        let mut backend = NullBackend::new();
        let reply = backend.execute(Cmd::CreateDevice {
            device: 1,
            focus: 0,
            window: 0,
            behavior: 0,
            present: Data::Bytes(&[0u8; 56]),
            back_buffers: Data::Bytes(&[0u8; 4]),
            depth_stencil: 0,
        });
        assert!(matches!(reply, Reply::Device { created: true, .. }));
    }
}
