//! Pruebas en la PC del paso 1: la API de wgpu despacha a este backend y lo grabado llega entero.

use std::sync::atomic::Ordering;

use crate::stats;

/// Todas las futuras de este backend ya están listas: alcanza con un `poll`.
fn listo<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match f.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(v) => v,
        std::task::Poll::Pending => panic!("wgpu-dk: una futura no estaba lista"),
    }
}

fn dispositivo() -> (wgpu::Device, wgpu::Queue) {
    let instancia = crate::instance();
    let adaptador = listo(instancia.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("adaptador");
    assert!(adaptador.get_info().name.contains("deko3d"));
    listo(adaptador.request_device(&wgpu::DeviceDescriptor {
        required_features: wgpu::Features::TEXTURE_COMPRESSION_BC,
        ..Default::default()
    }))
    .expect("dispositivo")
}

#[test]
fn una_funcion_que_no_esta_se_rechaza() {
    let adaptador = listo(crate::instance().request_adapter(&Default::default())).unwrap();
    let r = listo(adaptador.request_device(&wgpu::DeviceDescriptor {
        required_features: wgpu::Features::SHADER_F64,
        ..Default::default()
    }));
    assert!(r.is_err());
}

#[test]
fn write_buffer_y_el_mapeo_ven_los_mismos_bytes() {
    let (device, queue) = dispositivo();
    let b = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&b, 4, &[1, 2, 3, 4]);
    b.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    let vista = b.slice(..).get_mapped_range().unwrap();
    assert_eq!(&vista[..], &[0, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
    drop(vista);
    b.unmap();
}

#[test]
fn lo_que_se_escribe_mapeado_al_crear_queda_en_el_buffer() {
    let (device, _queue) = dispositivo();
    let b = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 8,
        usage: wgpu::BufferUsages::VERTEX,
        mapped_at_creation: true,
    });
    b.slice(..).get_mapped_range_mut().unwrap().copy_from_slice(&[9; 8]);
    b.unmap();
    let nuestro = b.as_custom::<crate::objetos::Buffer>().unwrap();
    assert_eq!(nuestro.0.leer(0..8), vec![9; 8]);
}

#[test]
fn la_pasada_grabada_llega_con_sus_dibujos_al_submit() {
    let (device, queue) = dispositivo();
    let textura = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 640, height: 480, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let vista = textura.create_view(&Default::default());
    let antes = stats::CUENTA[stats::DRAWS].load(Ordering::Relaxed);
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pasada = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("menú"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &vista,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pasada.set_viewport(0.0, 0.0, 640.0, 480.0, 0.0, 1.0);
        pasada.draw(0..3, 0..1);
        pasada.draw(0..6, 0..1);
    }
    let indice = queue.submit([enc.finish()]);
    let _ = indice;
    assert!(stats::CUENTA[stats::DRAWS].load(Ordering::Relaxed) >= antes + 2);
    assert!(device.poll(wgpu::PollType::wait_indefinitely()).is_ok());
}

/// Paso 3: `write_texture` reacomoda las filas del juego a filas alineadas a 256 B, por capa, y la
/// región va en texels enteros de bloque.
#[test]
fn write_texture_reacomoda_las_filas_por_bloque() {
    use crate::grabacion::CopiaDeTextura;
    use crate::memoria::{self, Escritura};
    use crate::objetos::TextureDk;
    let textura = std::sync::Arc::new(TextureDk {
        tam: wgpu::Extent3d { width: 8, height: 8, depth_or_array_layers: 2 },
        mips: 1,
        muestras: 1,
        dimension: wgpu::TextureDimension::D2,
        formato: wgpu::TextureFormat::Bc1RgbaUnorm,
        uso: wgpu::TextureUsages::COPY_DST,
        de_la_pantalla: None,
        nativa: 0,
        propia: false,
    });
    let destino = CopiaDeTextura { textura, mip: 0, origen: wgpu::Origin3d { x: 0, y: 0, z: 1 }, aspecto: wgpu::TextureAspect::All };
    // 2 bloques por fila (16 B útiles) con filas de 20 B, 2 filas de bloques por capa + 1 de relleno,
    // 2 capas, y 4 B de desplazamiento.
    let (fila, filas) = (20usize, 3usize);
    let mut data = vec![0xEEu8; 4 + 2 * filas * fila];
    for c in 0..2 {
        for r in 0..2 {
            let s = 4 + (c * filas + r) * fila;
            for b in 0..16 {
                data[s + b] = (c * 64 + r * 16 + b) as u8;
            }
        }
    }
    let layout = wgpu::TexelCopyBufferLayout { offset: 4, bytes_per_row: Some(fila as u32), rows_per_image: Some(filas as u32) };
    let tam = wgpu::Extent3d { width: 8, height: 8, depth_or_array_layers: 2 };
    let Some(Escritura::Textura { fila: f, filas: n, datos, destino, .. }) = memoria::textura(destino, &data, layout, tam) else {
        panic!("tenía que armar la escritura");
    };
    assert_eq!((f, n, datos.len()), (256, 2, 256 * 2 * 2));
    for c in 0..2 {
        for r in 0..2 {
            let d = (c * 2 + r) * 256;
            assert_eq!(datos[d], (c * 64 + r * 16) as u8);
            assert_eq!(datos[d + 15], (c * 64 + r * 16 + 15) as u8);
            assert_eq!(datos[d + 16], 0, "el relleno de la fila alineada queda en cero");
        }
    }
    // Un mip de 2x2 de BC1 se copia como el bloque entero de 4x4.
    let r = memoria::region(&destino, wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 });
    assert_eq!((r.z, r.width, r.height, r.depth), (1, 4, 4, 1));
    // Datos cortos: no se arma nada.
    assert!(memoria::textura(destino, &data[..30], layout, tam).is_none());
}

/// Paso 4: WGSL → naga → ranuras de la disposición → GLSL 450, con la textura combinada en su ranura.
#[test]
fn el_wgsl_sale_en_glsl_con_sus_ranuras() {
    use crate::objetos::DisposicionDk;
    use crate::shaders;
    let wgsl = r#"
        struct U { m: mat4x4<f32>, c: vec4<f32> }
        @group(0) @binding(0) var<uniform> u: U;
        @group(1) @binding(0) var t: texture_2d<f32>;
        @group(1) @binding(1) var s: sampler;
        struct V { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> }
        @vertex fn vs(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>) -> V {
            return V(u.m * vec4(p, 1.0), uv);
        }
        @fragment fn fs(v: V) -> @location(0) vec4<f32> { return textureSample(t, s, v.uv) * u.c; }
    "#;
    let m = shaders::parsear(wgsl).expect("valida");
    let e = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
    let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let g0 = DisposicionDk {
        entradas: vec![e(0, vf, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None })],
    };
    let g1 = DisposicionDk {
        entradas: vec![
            e(0, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            }),
            e(1, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ],
    };
    let r = shaders::ranuras(&[Some(std::sync::Arc::new(g0)), Some(std::sync::Arc::new(g1))], 0);
    assert!(!r.excedida);
    assert_eq!(r.grupos[0][0].ranuras, [Some(0), Some(0), None]);
    assert_eq!(r.grupos[1][0].ranuras, [None, Some(0), None], "la textura sólo en el fragmento, ranura 0");
    let v = shaders::glsl(&m, Some("vs"), naga::ShaderStage::Vertex, &r.mapas[0]).expect("GLSL de vértices");
    assert!(v.texto.starts_with("#version 450"));
    assert!(v.texturas.is_empty());
    let f = shaders::glsl(&m, None, naga::ShaderStage::Fragment, &r.mapas[1]).expect("GLSL de fragmento (entrada única)");
    assert_eq!(f.texturas.len(), 1);
    assert_eq!(f.texturas[0].ranura, 0);
    assert_eq!(f.texturas[0].muestreador, Some(naga::ResourceBinding { group: 1, binding: 1 }));
    assert!(f.texto.contains("binding = 0"), "{}", f.texto);
}

/// Paso 6: las reglas de la barrera (lectura tras escritura, escritura tras lectura, escrituras de
/// motores distintos) y las pasadas seguidas sobre el mismo adjunto, que no la piden.
#[test]
fn la_barrera_va_solo_donde_hay_riesgo() {
    use crate::riesgos::{Accesos, Riesgos};
    let (t, u, b) = (1usize, 2usize, 3usize);
    let mut r = Riesgos::default();
    let pasada_t = || Accesos { lee: vec![b], escribe: vec![(t, true)], copia: false };
    r.anotar(pasada_t());
    assert!(!r.choca(&pasada_t()), "otra pasada sobre el mismo adjunto: sin barrera");
    r.anotar(pasada_t());
    let muestrea_t = Accesos { lee: vec![t], escribe: vec![(u, true)], copia: false };
    assert!(r.choca(&muestrea_t), "leer lo que dibujó la pasada anterior");
    r.barrera();
    r.anotar(muestrea_t);
    let copia_a_t = Accesos { lee: vec![], escribe: vec![(t, false)], copia: false };
    assert!(r.choca(&copia_a_t), "copiar sobre una textura que se está leyendo");
    r.barrera();
    r.anotar(Accesos { lee: vec![], escribe: vec![(u, false)], copia: false });
    assert!(r.choca(&Accesos { lee: vec![], escribe: vec![(u, true)], copia: false }), "dibujar sobre lo que acaba de escribir una copia");
    let otra = Accesos { lee: vec![b], escribe: vec![(t, true)], copia: false };
    assert!(!r.choca(&otra), "recursos distintos: sin barrera");
}

/// b254: la barrera ligera no va si copió algo desde la última barrera, ni antes de una copia.
#[test]
fn la_barrera_ligera_no_toca_las_copias() {
    use crate::riesgos::{Accesos, Riesgos};
    let dibuja = |t| Accesos { lee: vec![], escribe: vec![(t, true)], copia: false };
    let lee = |t| Accesos { lee: vec![t], escribe: vec![(9, true)], copia: false };
    let copia = |t| Accesos { lee: vec![], escribe: vec![(t, false)], copia: true };
    let mut r = Riesgos::default();
    r.anotar(dibuja(1));
    assert!(r.choca(&lee(1)) && r.alcanza_ligera(&lee(1)), "de una pasada a una textura");
    assert!(!r.alcanza_ligera(&copia(1)), "copiar lo recién dibujado");
    // Una copia sin relación con lo que choca también la pide: `bridge.c` va a esperarla igual.
    r.anotar(copia(5));
    assert!(!r.choca(&lee(7)) && r.choca(&lee(1)) && !r.alcanza_ligera(&lee(1)));
    r.barrera();
    r.anotar(dibuja(1));
    assert!(r.alcanza_ligera(&lee(1)), "pasada la completa, vuelve a alcanzar");
}

/// Plan 6b, E2b: la profundidad cargada con `textureLoad` llega a GLSL (como en la luz de escena).
#[test]
fn profundidad_cargada_llega_a_glsl() {
    use crate::shaders;
    let wgsl = "
fn depth_at(xy: vec2<i32>) -> f32 {
    let c = clamp(xy, vec2<i32>(0), vec2<i32>(textureDimensions(depth_tex)) - 1);
    return textureLoad(depth_tex, c, 0);
}
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var ms_tex: texture_depth_multisampled_2d;
@group(0) @binding(3) var sombra: texture_depth_2d;
@group(0) @binding(4) var cmp: sampler_comparison;
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let q = vec2<i32>(p.xy);
    let s = textureSampleCompareLevel(sombra, cmp, p.xy, 0.5);
    let n = f32(textureNumSamples(ms_tex));
    return vec4<f32>(depth_at(q), textureLoad(ms_tex, q, (0)), s, n);
}
";
    let fuente = shaders::profundidad_como_float(wgsl);
    assert!(fuente.contains("var depth_tex: texture_2d<f32>;"), "{fuente}");
    assert!(fuente.contains("var ms_tex: texture_multisampled_2d<f32>;"), "{fuente}");
    assert!(fuente.contains("var sombra: texture_depth_2d;"), "la de comparación queda: {fuente}");
    assert!(fuente.contains("textureLoad(depth_tex, c, 0).x"), "{fuente}");
    assert!(fuente.contains("textureLoad(ms_tex, q, (0)).x"), "{fuente}");

    let m = shaders::parsear(wgsl).expect("valida en naga");
    let mut mapa = naga::back::glsl::BindingMap::default();
    for (b, n) in [(1, 0u8), (2, 1), (3, 2), (4, 2)] {
        mapa.insert(naga::ResourceBinding { group: 0, binding: b }, n);
    }
    let g = shaders::glsl(&m, None, naga::ShaderStage::Fragment, &mapa).expect("GLSL");
    assert!(g.texto.contains("texelFetch"), "{}", g.texto);
    assert!(g.texto.contains("sampler2DMS"), "{}", g.texto);

    // Sin profundidad, el texto queda igual (sin copia).
    assert!(matches!(shaders::profundidad_como_float("fn f() {}"), std::borrow::Cow::Borrowed(_)));
}

/// b200: la huella del GLSL que sale de los shaders de referencia de arriba. Si cambia, cambió la
/// traducción: subir `shaders::TRADUCCION` (la clave de la caché previa) y anotar la huella nueva.
#[test]
fn la_traduccion_no_cambio_sin_subir_la_version() {
    use crate::shaders;
    const ESPERADA: (u32, u64) = (1, 16567105378134141330);
    let wgsl = r#"
        struct U { m: mat4x4<f32>, c: vec4<f32> }
        @group(0) @binding(0) var<uniform> u: U;
        @group(1) @binding(0) var t: texture_2d<f32>;
        @group(1) @binding(1) var s: sampler;
        struct V { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> }
        @vertex fn vs(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>) -> V {
            return V(u.m * vec4(p, 1.0), uv);
        }
        @fragment fn fs(v: V) -> @location(0) vec4<f32> {
            let d = textureDimensions(t);
            return textureSample(t, s, v.uv) * u.c + vec4<f32>(f32(d.x));
        }
        @compute @workgroup_size(8, 8) fn cs(@builtin(global_invocation_id) i: vec3<u32>) {}
    "#;
    let m = shaders::parsear(wgsl).expect("valida");
    let mut mapa = naga::back::glsl::BindingMap::default();
    mapa.insert(naga::ResourceBinding { group: 0, binding: 0 }, 0);
    mapa.insert(naga::ResourceBinding { group: 1, binding: 0 }, 0);
    mapa.insert(naga::ResourceBinding { group: 1, binding: 1 }, 0);
    let mut texto = String::new();
    for (entrada, etapa) in [
        ("vs", naga::ShaderStage::Vertex),
        ("fs", naga::ShaderStage::Fragment),
        ("cs", naga::ShaderStage::Compute),
    ] {
        let g = shaders::glsl(&m, Some(entrada), etapa, &mapa).expect("GLSL");
        texto.push_str(&g.texto);
        for c in &g.texturas {
            texto.push_str(&format!("|{} {:?} {:?}", c.ranura, c.textura, c.muestreador));
        }
    }
    let huella = texto.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    assert_eq!(
        (shaders::TRADUCCION, huella),
        ESPERADA,
        "cambió el GLSL de referencia: si es a propósito, subí shaders::TRADUCCION y poné acá la huella nueva"
    );
}

/// La prueba de alfa pedida vale sólo mientras se crea el pipeline.
#[test]
fn el_alfa_vale_solo_adentro() {
    assert_eq!(crate::alfa(), None);
    crate::con_alfa(crate::dk::DkCompareOp_Gequal, 0.5, || {
        assert_eq!(crate::alfa(), Some((crate::dk::DkCompareOp_Gequal, 0.5)));
        crate::con_alfa(crate::dk::DkCompareOp_Never, 0.0, || assert_eq!(crate::alfa(), Some((1, 0.0))));
        assert_eq!(crate::alfa(), Some((7, 0.5)));
    });
    assert_eq!(crate::alfa(), None);
}

/// El orden de canales pedido vale sólo mientras se crea la vista, y vuelve al anterior.
#[test]
fn los_canales_valen_solo_adentro() {
    assert_eq!(crate::canales(), [2, 3, 4, 5]);
    crate::con_canales([2, 1, 1, 1], || {
        assert_eq!(crate::canales(), [2, 1, 1, 1]);
        crate::con_canales([0, 0, 0, 2], || assert_eq!(crate::canales(), [0, 0, 0, 2]));
        assert_eq!(crate::canales(), [2, 1, 1, 1]);
    });
    assert_eq!(crate::canales(), [2, 3, 4, 5]);
}
