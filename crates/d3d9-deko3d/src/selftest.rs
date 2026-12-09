//! La prueba de la etapa 2: un frame armado con el `Recorder` real de upstream (los mismos
//! paquetes que escribe `native_draw`), pasado por `Stream::direct` y contado. Es lo que corre el
//! NRO en la consola; en la PC lo corre `cargo test`.
//!
//! Lo que se comprueba no es el dibujo (no hay device todavía) sino el contrato: los paquetes se
//! decodifican enteros, cada tipo de entrada llega, los dibujos y sus vértices se cuentan, y el
//! `Present` también.

use crate::null::NullBackend;
use d3d9_stream::native::Recorder;
use d3d9_stream::{Cmd, Data, Stream};

/// Qué dio la prueba: el informe del contador y las diferencias contra lo esperado.
pub struct SelfTest {
    pub report: String,
    pub failures: Vec<String>,
}

impl SelfTest {
    pub fn ok(&self) -> bool {
        self.failures.is_empty()
    }

    /// El veredicto en una línea, para el log del NRO.
    pub fn verdict(&self) -> String {
        if self.ok() {
            "OK".to_string()
        } else {
            format!("FALLÓ: {}", self.failures.join("; "))
        }
    }
}

/// Arma un frame con lo que dibuja un paso del mundo (estados, shader, layout, stream, índices,
/// textura, constantes, un `Draw`, un `DrawPrimitiveUp`) y lo pasa por el stream.
pub fn run() -> SelfTest {
    let mut r = Recorder::new();
    r.set_render_state(7, 1); // D3DRS_ZENABLE
    r.set_render_state(22, 1); // D3DRS_CULLMODE
    r.set_viewport([0, 0, 1280, 720, 0f32.to_bits(), 1f32.to_bits()]);
    r.set_scissor([0, 0, 1280, 720]);
    r.set_shader(false, 0x6000);
    r.set_layout(true, 0x112);
    r.set_stream(0, 0x3000, 0, 32);
    r.set_indices(0x4000);
    r.set_texture(0, 0x5000);
    let constants: Vec<u8> = (0u32..16).flat_map(|i| i.to_le_bytes()).collect();
    r.set_constants(0, 0, 4, &constants);
    r.draw(4, 0, 1); // D3DPT_TRIANGLELIST, una primitiva: un triángulo
    r.draw_up(4, 1, 12, &[0u8; 36]); // otro, desde memoria
    let packets = r.packets().to_vec();

    let backend = NullBackend::new();
    let counts = backend.counts();
    let mut stream = Stream::direct(Box::new(backend));
    stream.submit(Cmd::Packets {
        device: 1,
        packets: Data::Bytes(&packets),
    });
    stream.submit(Cmd::Clear {
        device: 1,
        count: 0,
        rects: None,
        flags: 1 | 2,
        colour: 0x0010_2030,
        z: 1f32.to_bits(),
        stencil: 0,
        model: 0,
    });
    stream.submit(Cmd::DrawPrimitive {
        device: 1,
        kind: 5,
        start: 0,
        count: 1,
    });
    stream.submit(Cmd::Present {
        device: 1,
        source: None,
        dest: None,
        window: 0,
        dirty: false,
        model: 0,
        frame: 0,
    });

    let mut failures = Vec::new();
    let mut check = |what: &str, got: u64, want: u64| {
        if got != want {
            failures.push(format!("{what}: {got} en vez de {want}"));
        }
    };
    check("paquetes", counts.packets(), 1);
    check("paquetes rotos", counts.bad_packets(), 0);
    for (name, want) in [
        ("RenderStates", 1),
        ("Viewport", 1),
        ("Scissor", 1),
        ("Shader", 1),
        ("Layout", 1),
        ("Streams", 2),
        ("Indices", 1),
        ("Textures", 1),
        ("Constants", 1),
        ("Draw", 1),
        ("DrawUp", 1),
    ] {
        check(name, counts.entry(name), want);
    }
    for (name, want) in [
        ("Packets", 1),
        ("Clear", 1),
        ("DrawPrimitive", 1),
        ("Present", 1),
    ] {
        check(name, counts.command(name), want);
    }
    check("dibujos", counts.draws(), 3);
    check("vértices", counts.vertices(), 9);
    check("presentes", counts.presents(), 1);

    SelfTest {
        report: counts.text(),
        failures,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn el_frame_de_la_etapa_2_se_cuenta_entero() {
        let st = super::run();
        assert!(st.ok(), "{}", st.report);
        assert!(st.report.contains("entradas: 12"), "{}", st.report);
    }
}
