//! Lo grabado, ejecutado en deko3d: una lista de comandos de `bridge.c` por envío.
//!
//! Orden de un envío: una barrera, las escrituras pendientes de la cola (`memoria`) y las listas
//! del `submit` en orden: copias y clears, pasadas con sus dibujos (`dibujo`) y cómputo. Entre
//! comando y comando va una barrera sólo si hay riesgo (`riesgos`, paso 6).

use std::sync::Mutex;

use crate::grabacion::Comando;
#[cfg(target_os = "horizon")]
use crate::grabacion::Pasada;
use crate::memoria;
use crate::nativo::{self, Nat};

/// Lo ejecutado, para el log.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Cuenta {
    pub envios: u64,
    pub pasadas: u64,
    pub clears: u64,
    pub copias: u64,
    pub escrituras: u64,
    pub bytes: u64,
    pub salteados: u64,
    pub dibujos: u64,
    pub dibujos_salteados: u64,
    pub despachos: u64,
    pub pipelines_sin_objeto: u64,
    pub barreras: u64,
    /// De `barreras`, las ligeras (`riesgos::ligeras`).
    pub ligeras: u64,
}

impl Cuenta {
    const CERO: Self = Self {
        envios: 0,
        pasadas: 0,
        clears: 0,
        copias: 0,
        escrituras: 0,
        bytes: 0,
        salteados: 0,
        dibujos: 0,
        dibujos_salteados: 0,
        despachos: 0,
        pipelines_sin_objeto: 0,
        barreras: 0,
        ligeras: 0,
    };
}

/// Un envío por vez (el `submit` y el envío forzado por el tope de escrituras), con su cuenta.
static ENVIO: Mutex<Cuenta> = Mutex::new(Cuenta::CERO);

/// Envía lo pendiente de la cola y `listas`. Devuelve el número de envío.
///
/// Lo que ya terminó se recoge **antes** de tomar el candado: los avisos de `map_async` pueden
/// volver a entrar a wgpu (y escribir, y forzar otro envío).
pub(crate) fn enviar(listas: Vec<Vec<Comando>>) -> u64 {
    nativo::recoger();
    let mut cuenta = ENVIO.lock().unwrap();
    let escrituras = memoria::tomar();
    if let Some((cmd, extra)) = grabar(&escrituras, &listas, &mut cuenta) {
        nativo::enviar(&[cmd], extra);
        #[cfg(target_os = "horizon")]
        crate::tiempos::enviado();
        #[cfg(target_os = "horizon")]
        crate::tiempos::dibujos_enviados();
    }
    // Los `Arc` de los recursos se sueltan después de enviar: lo que sólo tenían estas listas queda
    // anotado para cuando la GPU termine este envío.
    drop(escrituras);
    drop(listas);
    cuenta.envios += 1;
    let n = cuenta.envios;
    if n == 1 || n % 600 == 0 {
        let (hechos, fallidos) = crate::pipelines::resumen();
        let (leidos, compilados, seg) = crate::shader_cache::resumen();
        #[allow(unused_mut)]
        let mut atados = [0u64; 3];
        #[cfg(target_os = "horizon")]
        unsafe {
            crate::ffi::dkp_bind_stats(atados.as_mut_ptr())
        };
        crate::marca(&format!(
            "[wgpu-dk] pipelines atados {}: {} repetidos sin escribir nada, {} con los shaders ya atados (NVSW_BIND_DIFF)",
            atados[0], atados[1], atados[2]
        ));
        #[allow(unused_mut)]
        let mut programas = [0u64; 4];
        #[cfg(target_os = "horizon")]
        unsafe {
            crate::ffi::dkp_program_stats(programas.as_mut_ptr())
        };
        crate::marca(&format!(
            "[base254] shaders: {} programas ({} KiB) en {} bloques, {} veces compartidos (NVSW_SHADERS_JUNTOS); barreras: {} de {} \
             ligeras (NVSW_BARRERA_LIGERA={}); compresión del color {} (NVSW_COMPRESION)",
            programas[0],
            programas[1] >> 10,
            programas[3],
            programas[2],
            cuenta.ligeras,
            cuenta.barreras,
            u8::from(crate::riesgos::ligeras()),
            if crate::objetos::compresion() { "sí" } else { "no" }
        ));
        crate::marca(&format!(
            "[wgpu-dk] envío {n}: {} pasadas, {} dibujos ({} salteados), {} despachos, {} clears, {} copias, \
             {} escrituras de la cola ({} KiB), {} comandos sin ejecutar, {} pipelines atados sin objeto, {} barreras; \
             pipelines {hechos} creados y {fallidos} no, programas {leidos} de la caché y {compilados} compilados ({seg:.1} s)",
            cuenta.pasadas,
            cuenta.dibujos,
            cuenta.dibujos_salteados,
            cuenta.despachos,
            cuenta.clears,
            cuenta.copias,
            cuenta.escrituras,
            cuenta.bytes >> 10,
            cuenta.salteados,
            cuenta.pipelines_sin_objeto,
            cuenta.barreras
        ));
    }
    n
}

/// Envía sólo las escrituras de la cola (cuando pasan el tope).
pub(crate) fn vaciar() {
    enviar(Vec::new());
}

/// Graba las escrituras y las listas en una lista de deko3d nueva. `None` en la PC.
fn grabar(escrituras: &[memoria::Escritura], listas: &[Vec<Comando>], cuenta: &mut Cuenta) -> Option<(Nat, Vec<nativo::Basura>)> {
    let ctx = nativo::ctx()?;
    #[cfg(target_os = "horizon")]
    {
        let cmd = unsafe { crate::ffi::dkp_cmd(nativo::ptr(ctx)) } as Nat;
        if cmd == 0 {
            crate::marca("[wgpu-dk] dkp_cmd: sin memoria para una lista de comandos");
            return None;
        }
        // Lo del envío anterior puede seguir en la GPU y la CPU pudo escribir buffers mapeados: una
        // barrera al principio, siempre.
        barrera(cmd, false);
        cuenta.barreras += 1;
        let mut extra = Vec::new();
        extra.extend(memoria::grabar(cmd, escrituras, cuenta));
        let todas = crate::riesgos::todas();
        let ligeras = crate::riesgos::ligeras() && !todas;
        let mut riesgos = crate::riesgos::Riesgos::default();
        riesgos.anotar(crate::riesgos::de_la_cola(escrituras));
        let mut marcas = crate::tiempos::empezar(cmd, listas.iter().map(Vec::len).sum());
        for lista in listas {
            // b222: hasta qué comando de esta lista llega la última pasada previa de profundidad.
            let mut cubiertas = 0;
            for (i, c) in lista.iter().enumerate() {
                let accesos = crate::riesgos::de(c);
                if todas || riesgos.choca(&accesos) {
                    let ligera = ligeras && riesgos.alcanza_ligera(&accesos);
                    barrera(cmd, ligera);
                    cuenta.barreras += 1;
                    cuenta.ligeras += u64::from(ligera);
                    riesgos.barrera();
                }
                riesgos.anotar(accesos);
                match c {
                    Comando::Pasada(p) => {
                        let grupo = if i >= cubiertas { crate::previa::grupo(&lista[i..]) } else { &[] };
                        cubiertas = cubiertas.max(i + grupo.len());
                        pasada(cmd, p, grupo, cuenta)
                    }
                    Comando::Computo(o) => crate::dibujo::computo(cmd, o, cuenta),
                    Comando::CopiarBuffer { .. }
                    | Comando::LimpiarBuffer { .. }
                    | Comando::CopiarBufferATextura { .. }
                    | Comando::CopiarTexturaABuffer { .. }
                    | Comando::CopiarTexturaATextura { .. } => copia(cmd, c, cuenta),
                    _ => {
                        cuenta.salteados += 1;
                        crate::objetos::sin_soporte_pub(nombre(c));
                    }
                }
                if let Some(m) = marcas.as_mut() {
                    m.despues(cmd, c);
                }
            }
        }
        if let Some(m) = marcas {
            m.guardar();
        }
        Some((cmd, extra))
    }
    #[cfg(not(target_os = "horizon"))]
    {
        let _ = (ctx, escrituras, listas, cuenta);
        None
    }
}

/// La barrera conservadora: espera lo anterior e invalida las cachés de imagen, de shader y la L2
/// (las copias y lo mapeado no pasan por la L2). `bridge.c` junta las seguidas en una. `ligera`: sin la
/// L2, y entonces `bridge.c` espera a los motores 3D y de cómputo sin frenar la cola (`riesgos`).
#[cfg(target_os = "horizon")]
pub(crate) fn barrera(cmd: Nat, ligera: bool) {
    use crate::dk::*;
    let l2 = if ligera { 0 } else { DkInvalidateFlags_L2Cache };
    unsafe { crate::ffi::dkp_barrier(nativo::ptr(cmd), DkInvalidateFlags_Image | DkInvalidateFlags_Shader | l2) };
}

/// Las copias y clears del codificador (como `copy_*` y `clear_buffer` del puente anterior).
#[cfg(target_os = "horizon")]
fn copia(cmd: Nat, c: &Comando, cuenta: &mut Cuenta) {
    use crate::ffi;
    let k = nativo::ptr(cmd);
    let hecho = match c {
        Comando::CopiarBuffer { origen, desde, destino, hasta, tam } => {
            let ok = origen.direccion != 0 && destino.direccion != 0;
            if ok && *tam != 0 {
                unsafe { ffi::dkp_copy_buffer(k, origen.direccion + desde, destino.direccion + hasta, *tam) };
            }
            ok
        }
        Comando::LimpiarBuffer { buffer, desde, tam } => {
            let n = tam.unwrap_or(buffer.tam.saturating_sub(*desde));
            let ok = buffer.direccion != 0;
            if ok && n != 0 {
                let n = memoria::alinear(n as usize, 4) as u64;
                unsafe { ffi::dkp_clear_buffer(k, buffer.direccion + desde, n) };
            }
            ok
        }
        Comando::CopiarBufferATextura { origen, disposicion, destino, tam } => {
            let ok = origen.direccion != 0 && destino.textura.nativa != 0;
            if ok {
                let (fila, capa) = memoria::pasos(disposicion);
                let r = memoria::region(destino, *tam);
                unsafe {
                    ffi::dkp_copy_buffer_image(k, true, origen.direccion + disposicion.offset, fila, capa, nativo::ptr(destino.textura.nativa), &r)
                };
            }
            ok
        }
        Comando::CopiarTexturaABuffer { origen, destino, disposicion, tam } => {
            let ok = origen.textura.nativa != 0 && destino.direccion != 0;
            if ok {
                let (fila, capa) = memoria::pasos(disposicion);
                let r = memoria::region(origen, *tam);
                unsafe {
                    ffi::dkp_copy_buffer_image(k, false, destino.direccion + disposicion.offset, fila, capa, nativo::ptr(origen.textura.nativa), &r)
                };
            }
            ok
        }
        Comando::CopiarTexturaATextura { origen, destino, tam } => {
            let ok = origen.textura.nativa != 0 && destino.textura.nativa != 0;
            if ok {
                let (a, b) = (memoria::region(origen, *tam), memoria::region(destino, *tam));
                unsafe { ffi::dkp_copy_image(k, nativo::ptr(origen.textura.nativa), &a, nativo::ptr(destino.textura.nativa), &b) };
            }
            ok
        }
        _ => false,
    };
    if hecho {
        cuenta.copias += 1;
    } else {
        cuenta.salteados += 1;
    }
}

fn nombre(c: &Comando) -> &'static str {
    match c {
        Comando::CopiarBuffer { .. } => "copia de buffer",
        Comando::CopiarBufferATextura { .. } => "copia de buffer a textura",
        Comando::CopiarTexturaABuffer { .. } => "copia de textura a buffer",
        Comando::CopiarTexturaATextura { .. } => "copia de textura a textura",
        Comando::LimpiarBuffer { .. } => "clear de buffer",
        Comando::LimpiarTextura { .. } => "clear de textura",
        Comando::Pasada(_) => "pasada",
        Comando::Computo(_) => "cómputo (paso 5)",
        Comando::Timestamp { .. } => "timestamp",
        Comando::ResolverConsultas { .. } => "consultas",
    }
}

/// Una pasada: sus adjuntos y clears (como `begin_render_pass` del puente anterior).
#[cfg(target_os = "horizon")]
fn pasada(cmd: Nat, p: &Pasada, previas: &[Comando], cuenta: &mut Cuenta) {
    use crate::{conv, ffi};
    use core::ptr::null_mut;
    if p.colores.len() > 8 {
        crate::objetos::sin_soporte_pub("pasada con más de 8 adjuntos");
        cuenta.salteados += 1;
        return;
    }
    let mut d = ffi::PassDesc {
        colors: [null_mut(); 8],
        color_count: p.colores.len() as u32,
        clear_mask: 0,
        discard_mask: 0,
        clear_values: [[0; 4]; 8],
        depth: null_mut(),
        depth_clear: 0,
        stencil_clear: 0,
        depth_discard: 0,
        depth_value: 0.0,
        stencil_value: 0,
        width: 0,
        height: 0,
        resolves: [null_mut(); 8],
    };
    // El tamaño de la pasada: el del primer adjunto, en su mip.
    let mut tam = None;
    for (i, c) in p.colores.iter().enumerate() {
        let Some(c) = c else {
            continue;
        };
        if c.vista.nativa == 0 {
            cuenta.salteados += 1;
            return;
        }
        d.colors[i] = nativo::ptr(c.vista.nativa);
        if let Some(r) = &c.resolver_en {
            d.resolves[i] = nativo::ptr(r.nativa);
        }
        let formato = c.vista.desc.format.unwrap_or(c.vista.textura.formato);
        if let wgpu::LoadOp::Clear(color) = c.ops.load {
            d.clear_mask |= 1 << i;
            d.clear_values[i] = conv::clear_bits(formato, color);
            cuenta.clears += 1;
        }
        if c.ops.store == wgpu::StoreOp::Discard {
            d.discard_mask |= 1 << i;
        }
        tam.get_or_insert_with(|| medida(&c.vista));
    }
    if let Some(ds) = &p.profundidad {
        if ds.vista.nativa == 0 {
            cuenta.salteados += 1;
            return;
        }
        d.depth = nativo::ptr(ds.vista.nativa);
        let formato = ds.vista.desc.format.unwrap_or(ds.vista.textura.formato);
        let (con_z, con_s) = (formato.has_depth_aspect(), formato.has_stencil_aspect());
        if let (true, Some(ops)) = (con_z, &ds.profundidad) {
            if let wgpu::LoadOp::Clear(v) = ops.load {
                d.depth_clear = 1;
                d.depth_value = v;
                cuenta.clears += 1;
            }
        }
        if let (true, Some(ops)) = (con_s, &ds.stencil) {
            if let wgpu::LoadOp::Clear(v) = ops.load {
                d.stencil_clear = 1;
                d.stencil_value = v;
            }
        }
        // deko3d descarta profundidad y stencil juntos.
        let z_descartada = !con_z || ds.profundidad.as_ref().is_some_and(|o| o.store == wgpu::StoreOp::Discard);
        let s_descartado = !con_s || ds.stencil.as_ref().is_some_and(|o| o.store == wgpu::StoreOp::Discard);
        d.depth_discard = u32::from(z_descartada && s_descartado);
        tam.get_or_insert_with(|| medida(&ds.vista));
    }
    let Some((ancho, alto)) = tam else {
        cuenta.salteados += 1;
        return;
    };
    d.width = ancho;
    d.height = alto;
    unsafe {
        ffi::dkp_pass(nativo::ptr(cmd), &d);
    }
    {
        let v = p.colores.iter().flatten().next().map(|c| &c.vista).or(p.profundidad.as_ref().map(|d| &d.vista));
        let (w, h) = v.map_or((0, 0), |v| medida(v));
        if !previas.is_empty() {
            crate::dibujo::previa(cmd, previas, ancho, alto);
        }
        crate::tiempos::pasada_empieza(cmd, w, h);
    }
    crate::dibujo::pasada(cmd, &p.ordenes, cuenta);
    unsafe {
        ffi::dkp_end_pass(nativo::ptr(cmd));
    }
    cuenta.pasadas += 1;
}

#[cfg(target_os = "horizon")]
fn medida(v: &crate::objetos::VistaDk) -> (u32, u32) {
    let mip = v.desc.base_mip_level;
    ((v.textura.tam.width >> mip).max(1), (v.textura.tam.height >> mip).max(1))
}
