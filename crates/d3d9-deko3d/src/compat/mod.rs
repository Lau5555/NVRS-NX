//! Lo que `engine-platform` y el host piden del lado del dibujo, para la etapa 2b.
//!
//! El port anterior dibujaba con wgpu sobre deko3d y `d3d9-wgpu` era la dependencia de
//! `engine-platform`. Este port **no usa wgpu**: el backend es deko3d y su estado vive en este
//! crate. Para que `engine-platform` y `host` compilen sin wgpu mientras el backend real todavía no
//! dibuja (etapa 2b), estos módulos conservan la API que el modelo y el host usan, con el trabajo
//! de GPU apagado:
//!
//! - luces y sombras (`scene_light`, `sun_shadow`): guardan el pedido y las palabras de estado,
//!   pero no hay paso de GPU (etapa 3);
//! - `format`: cualquier formato de D3D9 se puede pedir; la tabla real de deko3d entra con las
//!   texturas (etapa 3.4);
//! - `answers`: las respuestas de oclusión, sin esperar al hilo de render (código puro, copiado);
//! - `frame_rate` (su panel), `loading`, `ramp`, `device`: sin contador ni captura por ahora;
//! - `window`: el asa que la capa Horizon publica como `GameWindow` (la misma interfaz que wgpu
//!   tomaba de winit).
//!
//! Lo que no existe acá se nombra en `AGENTS.md`; nada de esto dibuja lo del juego ni miente sobre
//! un device: `Deko3dBackend` es el contador de la etapa 2a, y desde la etapa 3.1 cada
//! `Cmd::Present` termina en el clear + present de [`crate::present`] (una imagen en la consola,
//! todavía sin el dibujo del juego).

pub mod answers;
pub mod device;
pub mod format;
pub mod frame_rate;
pub mod loading;
pub mod ramp;
pub mod scene_light;
pub mod sun_shadow;
pub mod window;

pub use answers::{Answer, QueryAnswers};
pub use window::{register_window, window_changed, GameWindow};

use crate::null::NullBackend;
use d3d9_stream::{Backend, Cmd, Data, Handle, Reply};
use std::sync::Arc;

/// Dónde dibuja el backend: en la ventana del juego o fuera de pantalla (las capturas y el `Tee`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Window,
    Offscreen,
}

/// El backend de deko3d. Etapa 2b: cuenta los paquetes nativos. Bloque 3.2a: además arma, desde los
/// comandos del juego, el estado y los objetos del dibujo ([`crate::render::Plan`]), que la 3.2b
/// convierte en objetos de deko3d. Desde la 3.2f el frame dibuja el lote entero del juego, cada
/// dibujo con su viewport, su scissor y su estado de blend/cull/z.
///
/// La API imita la que `engine-platform` usaba de `d3d9_wgpu` para que el modelo no cambie.
pub struct Deko3dBackend {
    null: NullBackend,
    plan: crate::render::Plan,
    /// Bloque 3.2d: sólo la primera textura del stream va a deko3d (el paso más chico).
    textura_enviada: bool,
    /// Cuántas subidas de nivel 0 se anotaron en el log (el censo del arranque).
    subidas_registradas: u32,
    /// Bloque 3.2f: el lote del frame se manda en cada `Present`. Dos avisos, uno para «todavía no
    /// hay nada» y otro para el primer lote que sí se puede dibujar: antes compartían bandera y el
    /// aviso del frame vacío se comía el del lote bueno.
    vacio_avisado: bool,
    lote_avisado: bool,
    /// Bloque 23: el aviso de las matrices (`3.2h`) y el volcado de las constantes `c0..c15` salen
    /// una sola vez, con el primer lote que tiene geometría.
    matrices_avisadas: bool,
}

impl Deko3dBackend {
    pub fn new(_output: Output) -> Deko3dBackend {
        Deko3dBackend {
            null: NullBackend::new(),
            plan: crate::render::Plan::new(),
            textura_enviada: false,
            subidas_registradas: 0,
            vacio_avisado: false,
            lote_avisado: false,
            matrices_avisadas: false,
        }
    }

    /// Bloque 3.2f: todos los dibujos del frame cerrado que deko3d puede dibujar, cada uno con su
    /// viewport, su scissor y su estado de blend/cull/z. Va antes de presentar, así el frame que se
    /// presenta ya es el del juego.
    fn dibujos_del_stream(&mut self) {
        let lote = self.plan.lote(64);
        // Bloque 27: el juego dibuja en 640x480 y la consola presenta 1280x720. El viewport y el
        // scissor se llevan a la pantalla con un factor uniforme y centrados; sin swapchain (en la
        // PC, o antes del device) no hay pantalla y el lote sale tal cual.
        let escala = crate::present::tamano_pantalla().map(crate::render::escala_de_pantalla);
        if lote.dibujos.is_empty() {
            if !self.vacio_avisado {
                self.vacio_avisado = true;
                crate::present::log(&format!(
                    "[deko3d] 3.2f: ningún dibujo del frame se pudo preparar todavía: {}",
                    lote.motivo
                ));
                // Que deko3d se quede con el lote vacío: si no, sigue dibujando el último que llegó.
                crate::present::dibujos_del_juego(&[]);
            }
            return;
        }
        if !self.lote_avisado {
            self.lote_avisado = true;
            crate::present::log(&format!(
                "[deko3d] 3.2f: el frame trajo {} dibujos: {} a deko3d, {} no se pudieron preparar \
                 (caja {:.2}..{:.2} x {:.2}..{:.2})",
                lote.dibujos.len() + lote.no_preparados as usize,
                lote.dibujos.len(),
                lote.no_preparados,
                lote.caja[0],
                lote.caja[2],
                lote.caja[1],
                lote.caja[3],
            ));
            // Bloque 27: el registro del escalado, con los números que van a deko3d.
            if let Some(e) = escala {
                let [ancho, alto] = e.medida();
                crate::present::log(&format!(
                    "[deko3d] 3.2f: el viewport del juego {}x{} se escala x{:.2} a {}x{} en \
                     ({}, {}), centrado en la pantalla",
                    crate::render::ANCHO_DEL_JUEGO,
                    crate::render::ALTO_DEL_JUEGO,
                    e.factor,
                    ancho,
                    alto,
                    e.x.round() as i32,
                    e.y.round() as i32,
                ));
            }
            for (i, d) in lote.dibujos.iter().take(4).enumerate() {
                crate::present::log(&format!(
                    "[deko3d] 3.2f: dibujo {}: vp {},{} {}x{}, scissor {},{},{}x{} (test {}), cull {}, \
                     z {} ({}) escritura {}, blend {}, escritura 0x{:x}, {} índices",
                    i + 1,
                    d.viewport[0],
                    d.viewport[1],
                    d.viewport[2],
                    d.viewport[3],
                    d.scissor[0],
                    d.scissor[1],
                    d.scissor[2],
                    d.scissor[3],
                    if d.scissor_test { "sí" } else { "no" },
                    d.clave.cull,
                    if d.clave.z_enable { "sí" } else { "no" },
                    d.clave.z_func,
                    if d.clave.z_write { "sí" } else { "no" },
                    if d.clave.alpha_blend { "sí" } else { "no" },
                    d.clave.color_write,
                    d.count,
                ));
            }
            if !lote.motivo.is_empty() {
                crate::present::log(&format!(
                    "[deko3d] 3.2f: el primero que no se pudo preparar: {}",
                    lote.motivo
                ));
            }
            // Bloque 18 (A0): censo de sólo lectura del frame, una vez por corrida.
            for linea in self.plan.censo() {
                crate::present::log(&format!("[deko3d] {linea}"));
            }
            // Bloque 19: las primeras apariciones del `Clear` del juego dentro de un paquete.
            for linea in self.plan.clears() {
                crate::present::log(&format!("[deko3d] {linea}"));
            }
            // Bloque 23: de dónde sale la matriz del lote y qué registros de constantes subió el
            // juego, que es donde tiene que estar la ortográfica de la UI si el `SetTransform` no
            // llega.
            self.avisar_matrices(&lote);
        }
        let listos: Vec<crate::present::DibujoDelJuego> = lote
            .dibujos
            .iter()
            .map(|d| crate::present::DibujoDelJuego {
                vertices: &d.vertices,
                stride: d.stride,
                pos_offset: d.pos_offset,
                pos_floats: d.pos_floats,
                uv_offset: d.uv_offset,
                uv_floats: d.uv_floats,
                count: d.count,
                indices: d.indices.as_deref().map(|b| (b, d.indice_u32)),
                primero: d.primero,
                base_vertex: d.base_vertex,
                primitiva: d.primitiva,
                mvp: d.mvp,
                textura: d.textura,
                viewport: escala.map_or(d.viewport, |e| {
                    crate::render::viewport_a_pantalla(d.viewport, e)
                }),
                scissor: escala.map_or(d.scissor, |e| {
                    crate::render::scissor_a_pantalla(d.scissor, e)
                }),
                scissor_test: d.scissor_test,
                clave: d.clave,
            })
            .collect();
        if !crate::present::dibujos_del_juego(&listos) {
            crate::present::log("[deko3d] 3.2f: no hay deko3d para el lote del frame");
        }
    }

    /// Bloque 3.2d: la primera subida de nivel 0 que deko3d puede crear tal cual se manda al device
    /// (imagen block-linear + copy con barrera) y pasa a ocupar la mitad izquierda del triángulo,
    /// en lugar del gradiente sintético.
    fn textura_del_stream(&mut self, surface: Handle, row: u32, rows: u32, data: &Data<'_>) {
        if self.textura_enviada {
            return;
        }
        let Some(t) = self.plan.subida_textura(surface, row, rows) else {
            return;
        };
        // El censo del arranque: qué sube el juego y por qué se saltea lo que no sirve. Se corta a
        // las 24 líneas para que el log no crezca sin fin.
        if self.subidas_registradas < 24 {
            self.subidas_registradas += 1;
            let veredicto = if t.sirve() {
                String::from(" — sirve")
            } else {
                format!(" — se saltea: {}", t.motivo)
            };
            crate::present::log(&format!(
                "[deko3d] 3.2d: subida de nivel 0 0x{surface:x} {}x{} formato {}, filas {} de \
                 {}, ligada en los paquetes: {}{veredicto}",
                t.ancho,
                t.alto,
                t.formato,
                t.filas,
                t.alto,
                if t.ligada { "sí" } else { "no" }
            ));
        }
        if !t.sirve() {
            return;
        }
        let Some(camino) = t.camino else {
            return;
        };
        let datos = crate::render::objetos::bytes(data);
        let necesario = row as usize * rows as usize;
        if datos.len() < necesario {
            return;
        }
        self.textura_enviada = true;
        if crate::present::textura_del_juego(
            t.ancho,
            t.alto,
            t.filas,
            row,
            camino.codigo(),
            &datos[..necesario],
        ) {
            crate::present::log(
                "[deko3d] 3.2d: la textura del juego va en la mitad izquierda; el damero queda a la derecha",
            );
        } else {
            crate::present::log("[deko3d] 3.2d: no hay deko3d para la textura del juego");
        }
        // Bloque 31: el censo del nivel dice si el atlas trae datos en los cuatro cuadrantes o si
        // media textura viene en cero, que es lo que se ve en pantalla. Sólo para el caso que
        // interesa: un BC1 de 256x256 (64x64 bloques de 8 B = 32.768 B). No cambia el render.
        if camino == crate::compat::format::Camino::Bc1 && t.ancho == 256 && t.alto == 256 {
            if let Some(censo) = crate::render::censo_bc1(&datos[..necesario]) {
                let parte = |nombre: &str, q: &crate::render::Cuadrante| {
                    format!(
                        "{nombre} {}/{} con datos (modo 0: {}) c0 ~ ({},{},{})",
                        q.con_datos, q.bloques, q.modo_0, q.c0[0], q.c0[1], q.c0[2]
                    )
                };
                crate::present::log(&format!(
                    "[deko3d] 3.2d: censo BC1 256x256 (64x64 bloques): {} · {} · {} · {}",
                    parte("sup-izq", &censo[0]),
                    parte("sup-der", &censo[1]),
                    parte("inf-izq", &censo[2]),
                    parte("inf-der", &censo[3])
                ));
            }
        }
    }

    /// Bloque 23: una sola vez, con el primer lote que tiene geometría: cuántas `SetTransform`
    /// llegaron, de dónde salió la matriz del lote (constantes, `V·P` o caja) y los registros de
    /// constantes de vértice `c0..c15` del primer dibujo, en dos líneas de ocho.
    fn avisar_matrices(&mut self, lote: &crate::render::Lote) {
        if self.matrices_avisadas {
            return;
        }
        self.matrices_avisadas = true;
        let (llegadas, t) = self.plan.transformadas();
        let si = |b: bool| if b { "sí" } else { "no" };
        crate::present::log(&format!(
            "[deko3d] 3.2h: SetTransform del juego: {llegadas} (world {}, view {}, proyección {})",
            if t.world.is_some() {
                "sí"
            } else {
                "no — se usa la identidad"
            },
            si(t.view.is_some()),
            si(t.proj.is_some()),
        ));
        crate::present::log(&format!(
            "[deko3d] 3.2h: matrices del lote: {}",
            if lote.de_constantes {
                "la del juego (constantes c0..c3)"
            } else if !lote.matriz_del_juego {
                "la caja de respaldo (falta view o proyección)"
            } else if t.world.is_some() {
                "la del juego (W·V·P)"
            } else {
                "la del juego (V·P, world identidad)"
            }
        ));
        // Bloque 24: las matrices crudas, una vez, para compararlas con las constantes `c0..c3`
        // (cuatro filas entre paréntesis, tal como van al uniform buffer).
        for (nombre, m) in [("view", t.view), ("proyección", t.proj), ("V·P", t.wvp())] {
            crate::present::log(&format!("[deko3d] 3.2h: {nombre} {}", matriz_a_texto(&m)));
        }
        let presentes = lote.constantes.iter().filter(|c| c.is_some()).count();
        for mitad in 0..2 {
            let mut linea = format!(
                "[deko3d] 3.2h: constantes de vértice c{}..c{} del primer dibujo ({presentes} de \
                 16 registros):",
                mitad * 8,
                mitad * 8 + 7,
            );
            for (i, c) in lote.constantes[mitad * 8..mitad * 8 + 8].iter().enumerate() {
                let registro = mitad * 8 + i;
                match c {
                    Some(w) => linea.push_str(&format!(
                        " c{registro} ({:.7}, {:.7}, {:.7}, {:.7})",
                        f32::from_bits(w[0]),
                        f32::from_bits(w[1]),
                        f32::from_bits(w[2]),
                        f32::from_bits(w[3]),
                    )),
                    None => linea.push_str(&format!(" c{registro} —")),
                }
            }
            crate::present::log(&linea);
        }
    }

    /// Lo que el juego pidió dibujar (objetos, estado y dibujos del frame).
    pub fn plan(&self) -> &crate::render::Plan {
        &self.plan
    }

    /// La caché de pipelines del backend (etapa 3.4); por ahora no hay nada que guardar.
    /// El device de deko3d, para `engine-platform` (ver [`device::Device`]). Todavía ninguno.
    pub fn device(&mut self) -> Option<&mut device::Device> {
        None
    }

    pub fn with_cache_dir(self, _dir: std::path::PathBuf) -> Deko3dBackend {
        self
    }

    /// Las respuestas de oclusión del hilo de render (etapa 3.4); el contador no las usa.
    pub fn with_answers(self, _answers: Arc<QueryAnswers>) -> Deko3dBackend {
        self
    }
}

impl Backend for Deko3dBackend {
    fn execute(&mut self, cmd: Cmd<Data<'_>>) -> Reply {
        // Bloque 3.2d: la primera textura que sube el juego sale hacia deko3d. Va antes del plan
        // porque la subida trae los píxeles y el plan sólo cuenta bytes.
        if let Cmd::UploadSurface {
            surface,
            row,
            rows,
            data,
        } = &cmd
        {
            self.textura_del_stream(*surface, *row, *rows, data);
        }
        // Bloque 3.2a: los recursos que el juego crea y lo que pide dibujar quedan en el plan.
        self.plan.ejecutar(&cmd);
        // Etapa 3.1: el final de cada frame presenta en la consola (clear + present). Los paquetes
        // se siguen contando como en la 2a. Bloque 3.2e: antes de presentar sale el primer dibujo
        // del frame que ya se puede dibujar.
        if matches!(cmd, Cmd::Present { .. }) {
            // Etapas 1–2 de nv-rs-switch: sólo el clear del juego y el present (el dibujo del
            // juego entra con el backend de la etapa 3, no con el lote de prueba de nv-rs-directo).
            crate::present::presentar(self.plan.clear());
            crate::latido::presentado(self.null.counts().presents() + 1);
        }
        self.null.execute(cmd)
    }

    fn idle(&mut self) -> bool {
        self.null.idle()
    }
}

/// Bloque 24: una matriz de 4x4 en cuatro filas entre paréntesis, o `sin datos`.
fn matriz_a_texto(m: &Option<[f32; 16]>) -> String {
    let Some(m) = m else {
        return "sin datos".to_string();
    };
    (0..4)
        .map(|f| {
            format!(
                "({:.7}, {:.7}, {:.7}, {:.7})",
                m[f * 4],
                m[f * 4 + 1],
                m[f * 4 + 2],
                m[f * 4 + 3]
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lo que deko3d no tiene que guardar entre corridas (etapa 3.4, la caché de pipelines).
pub fn save_pipeline_caches() {}

/// Un reemplazo de los bytes de un nivel de textura antes de subirlo (el host instala el de los
/// íconos del mando).
pub type CambioDeNivel = Box<dyn Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync>;

static CAMBIO_DE_NIVEL: std::sync::OnceLock<CambioDeNivel> = std::sync::OnceLock::new();

/// Instala el reemplazo (el primero vale).
pub fn cambiar_niveles(cambio: CambioDeNivel) {
    let _ = CAMBIO_DE_NIVEL.set(cambio);
}

/// Los bytes que se suben en lugar de `data`, si el reemplazo instalado los da.
pub fn nivel_cambiado(data: &[u8]) -> Option<Vec<u8>> {
    CAMBIO_DE_NIVEL.get().and_then(|cambio| cambio(data))
}
