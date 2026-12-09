//! Bloque 3.2a: el estado y los objetos del dibujo, armados desde los comandos del juego.
//!
//! Todavía sin GPU. Lo que hay acá es el trabajo que se puede verificar en la PC: los recursos que
//! el juego crea (`Cmd::CreateBuffer`, `CreateTexture`, `CreateShader`, `CreateDeclaration`, sus
//! subidas y sus destrucciones) quedan descritos con lo que deko3d necesita para hacer el objeto, y
//! cada chunk de paquetes (`Cmd::Packets`) se decodifica con [`d3d9_stream::native::entries`] hasta
//! dejar, por dibujo, la clave de su pipeline y sus enlaces.
//!
//! La 3.2b/c usa estas descripciones para crear los `DkMemBlock`/`DkImage`/`DkPipeline` de verdad;
//! acá nada toca el device, así que el mismo código corre en la PC y se prueba con `cargo test`.
//!
//! El informe ([`Plan::informe`]) es lo que el NRO va a escribir en su log cuando haya device: sirve
//! para saber cuántos objetos y dibujos trajo un frame antes de perseguir por qué no se ve.

pub mod atributos;
pub mod estado;
pub mod objetos;
pub mod pipeline;

pub use estado::{Dibujo, Estado};
pub use objetos::Objetos;
pub use pipeline::Clave;

use d3d9_stream::{Cmd, Data, Handle};

/// Bloque 3.2d: una subida de nivel 0 de una textura conocida, con el veredicto de si deko3d la
/// puede mostrar tal cual. Se anota en el log aunque no sirva: es lo que dice qué texturas sube el
/// juego al principio, de qué tamaño y en qué formato.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubidaTextura {
    pub ancho: u32,
    pub alto: u32,
    /// El `D3DFMT_*` del juego, para el log.
    pub formato: u32,
    /// El camino de deko3d para ese formato, si tiene.
    pub camino: Option<crate::compat::format::Camino>,
    /// Las filas que trae la subida, en píxeles (en los comprimidos el stream las manda en bloques
    /// de 4x4, así que se multiplican por 4).
    pub filas: u32,
    /// Si el stream de paquetes tenía ligada esa textura al llegar la subida.
    pub ligada: bool,
    /// Vacío si sirve; si no, por qué se saltea.
    pub motivo: &'static str,
}

impl SubidaTextura {
    pub fn sirve(&self) -> bool {
        self.motivo.is_empty()
    }
}

/// Bloque 3.2e: un dibujo del juego listo para mandar a deko3d, ya con sus bytes.
///
/// El stream no trae las transformaciones del juego (el modelo las filtra), así que la `mvp` lleva
/// la caja de la posición a la pantalla: el dibujo se ve centrado y del tamaño de media pantalla, que
/// es lo que hace falta para confirmar el camino paquetes → memoria → pipeline.
#[derive(Clone, Debug)]
pub struct DibujoListo {
    /// Los vértices, desde el offset del stream (lo que la GPU va a leer).
    pub vertices: Vec<u8>,
    pub stride: u32,
    pub pos_offset: u32,
    pub pos_floats: u32,
    pub uv_offset: u32,
    pub uv_floats: u32,
    /// Bloque 21: el `D3DPT_*` del dibujo (4 lista, 5 tira, 6 abanico), que viaja hasta deko3d.
    pub primitiva: u32,
    /// Cuántos índices (o vértices) dibujar.
    pub count: u32,
    /// Los bytes del buffer de índices, sin recortar; `None` en los no indexados.
    pub indices: Option<Vec<u8>>,
    pub indice_u32: bool,
    /// El primer índice (o vértice).
    pub primero: u32,
    pub base_vertex: i32,
    /// La matriz que encuadra el lote entero: la comparten todos los dibujos del frame.
    pub mvp: [f32; 16],
    pub textura: bool,
    /// La caja de la posición en las unidades del juego, para el log.
    pub caja: [f32; 4],
    /// Bloque 3.2f: el estado de este dibujo, tal como lo pidió el juego.
    pub clave: Clave,
    /// `[x, y, ancho, alto, minz, maxz]`; los planos como bits de `f32`.
    pub viewport: [u32; 6],
    pub scissor: [i32; 4],
    pub scissor_test: bool,
}

/// Bloque 3.2f: los dibujos del último frame que deko3d puede dibujar, con la matriz que los
/// encuadra a todos juntos. `motivo` dice por qué no se pudo preparar el primero que falló.
#[derive(Debug)]
pub struct Lote {
    pub dibujos: Vec<DibujoListo>,
    /// Cuántos dibujos del frame quedaron afuera (primitiva, bytes, layout, caja).
    pub no_preparados: u32,
    pub motivo: &'static str,
    /// La unión de las cajas de los dibujos del lote.
    pub caja: [f32; 4],
    /// Bloque 23: si la `mvp` del lote es la del juego (las constantes o la `W·V·P`) o la caja de
    /// respaldo.
    pub matriz_del_juego: bool,
    /// Bloque 26: si esa matriz del juego salió de las constantes de vértice `c0..c3` del primer
    /// dibujo (la ortográfica de píxeles) en vez de la `V·P` de `SetTransform`.
    pub de_constantes: bool,
    /// Bloque 23: los registros de constantes de vértice `c0..c15` del primer dibujo del lote, para
    /// el volcado del log.
    pub constantes: [Option<[u32; 4]>; 16],
}

/// Bloque 22: el fondo del frame, tal como lo pide un `Clear` de `D3DCLEAR_TARGET`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fondo {
    /// El color del `Clear`, ya en 0..1.
    pub color: [f32; 3],
    /// Si ese `Clear` toca el target entero (sin rectángulos, o con uno que tapa el viewport de
    /// punta a punta). El que cubre todo el viewport tiene prioridad sobre los parciales.
    pub completo: bool,
}

/// Bloque 23: las tres transformaciones que Direct3D 9 fija con `SetTransform`, tal como las mandó
/// el juego. Direct3D 9 usa vectores fila, así que la del vértice a la pantalla es `W·V·P` en ese
/// orden y sus 16 floats van tal cual al uniform buffer (el `mat4` de GLSL los lee traspuestos, que
/// es justo lo que necesita `mvp * vec4(pos, 1)`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transformadas {
    /// `D3DTS_WORLD` (256).
    pub world: Option<[f32; 16]>,
    /// `D3DTS_VIEW` (2).
    pub view: Option<[f32; 16]>,
    /// `D3DTS_PROJECTION` (3).
    pub proj: Option<[f32; 16]>,
}

/// La matriz identidad: el valor con el que Direct3D 9 crea el device y en el que queda `world`
/// hasta que el juego la cambie (Fallout: New Vegas nunca manda `SetTransform(World)`).
pub const IDENTIDAD: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

impl Transformadas {
    /// La `W·V·P` del lote: `world` vale la identidad cuando el juego no la fijó (el valor por
    /// omisión de Direct3D 9), así que con `view` y `proyección` alcanza. Si falta alguna de esas
    /// dos, `None` y el lote usa la caja de respaldo.
    pub fn wvp(&self) -> Option<[f32; 16]> {
        let world = self.world.unwrap_or(IDENTIDAD);
        Some(multiplicar(&multiplicar(&world, &self.view?), &self.proj?))
    }

    /// Si el lote puede usar la matriz del juego (basta con `view` y `proyección`).
    pub fn las_tres(&self) -> bool {
        self.wvp().is_some()
    }
}

/// Bloque 26: la matriz del lote desde las constantes de vértice `c0..c3` del primer dibujo, en el
/// orden de memoria en que el juego las mandó (los 16 floats van tal cual al uniform, que es lo que
/// `mvp * vec4(pos, 1)` necesita). `None` si falta alguno de los cuatro registros, si algún valor no
/// es finito o si vienen todos en cero.
fn mvp_de_constantes(c: &[Option<[u32; 4]>; 16]) -> Option<[f32; 16]> {
    let mut m = [0f32; 16];
    for fila in 0..4 {
        let words = c[fila]?;
        for (i, w) in words.iter().enumerate() {
            let v = f32::from_bits(*w);
            if !v.is_finite() {
                return None;
            }
            m[fila * 4 + i] = v;
        }
    }
    if m.iter().all(|v| *v == 0.0) {
        return None;
    }
    Some(m)
}

/// Producto de dos matrices de 4x4 guardadas por filas (`c[f][c] = Σ a[f][k]·b[k][c]`).
fn multiplicar(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut m = [0f32; 16];
    for f in 0..4 {
        for c in 0..4 {
            m[f * 4 + c] = (0..4).map(|k| a[f * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    m
}

/// Bloque 27: la pantalla que el juego cree tener. Su render target es de 640x480 y los viewports
/// que manda vienen en esas unidades, aunque la imagen que se presenta sea más grande (1280x720 en
/// la consola).
pub const ANCHO_DEL_JUEGO: u32 = 640;
pub const ALTO_DEL_JUEGO: u32 = 480;

/// Bloque 27: cómo se lleva el rectángulo del juego a la imagen que se presenta. El factor es
/// **uno solo** para X y para Y (el menor de los dos, así entra en las dos puntas) y el
/// desplazamiento lo centra: 640x480 en 1280x720 da x1,50 y (160, 0). Escalar X e Y por separado
/// estiraría la UI, que está pensada en 4:3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Escala {
    pub factor: f32,
    pub x: f32,
    pub y: f32,
}

impl Escala {
    /// El ancho y el alto que ocupa el juego en la pantalla, redondeados.
    pub fn medida(&self) -> [u32; 2] {
        [
            (ANCHO_DEL_JUEGO as f32 * self.factor).round() as u32,
            (ALTO_DEL_JUEGO as f32 * self.factor).round() as u32,
        ]
    }
}

/// Bloque 27: la escala del juego a la pantalla. Sin tamaño (o con uno en cero) no se escala nada.
pub fn escala_de_pantalla(pantalla: [u32; 2]) -> Escala {
    let (ancho, alto) = (pantalla[0] as f32, pantalla[1] as f32);
    if ancho <= 0.0 || alto <= 0.0 {
        return Escala {
            factor: 1.0,
            x: 0.0,
            y: 0.0,
        };
    }
    let por_ancho = ancho / ANCHO_DEL_JUEGO as f32;
    let por_alto = alto / ALTO_DEL_JUEGO as f32;
    let factor = if por_ancho < por_alto {
        por_ancho
    } else {
        por_alto
    };
    Escala {
        factor,
        x: ((ancho - ANCHO_DEL_JUEGO as f32 * factor) / 2.0).max(0.0),
        y: ((alto - ALTO_DEL_JUEGO as f32 * factor) / 2.0).max(0.0),
    }
}

/// Bloque 27: el viewport del juego (`[x, y, ancho, alto, minz, maxz]`) en píxeles de la pantalla.
/// Los planos de z no se tocan.
pub fn viewport_a_pantalla(vp: [u32; 6], e: Escala) -> [u32; 6] {
    [
        (e.x + vp[0] as f32 * e.factor).round() as u32,
        (e.y + vp[1] as f32 * e.factor).round() as u32,
        (vp[2] as f32 * e.factor).round() as u32,
        (vp[3] as f32 * e.factor).round() as u32,
        vp[4],
        vp[5],
    ]
}

/// Bloque 27: el scissor del juego, en píxeles de la pantalla. Se conserva el signo: el recorte de
/// los negativos lo sigue haciendo `present.c`.
pub fn scissor_a_pantalla(sc: [i32; 4], e: Escala) -> [i32; 4] {
    [
        (e.x + sc[0] as f32 * e.factor).round() as i32,
        (e.y + sc[1] as f32 * e.factor).round() as i32,
        (sc[2] as f32 * e.factor).round() as i32,
        (sc[3] as f32 * e.factor).round() as i32,
    ]
}

/// Lo que el juego pidió dibujar: los objetos, el estado y los dibujos del frame en curso.
#[derive(Default)]
pub struct Plan {
    objetos: Objetos,
    estado: Estado,
    /// Los dibujos del frame que se está armando.
    dibujos: Vec<Dibujo>,
    /// Los del último frame cerrado (el último `Present`), para el informe.
    ultimo: Vec<Dibujo>,
    frames: u64,
    /// Bloque 3.2g: el `Clear` con el que el juego limpia su render target, si lo pidió (el fondo
    /// del frame es ese, no el gradiente del selftest). Bloque 22: los que traen rectángulos también
    /// cuentan, y el que cubre el viewport entero gana.
    clear: Option<Fondo>,
    /// Bloque 23: las `SetTransform` que llegaron al plan (world/view/proyección) y cuántas
    /// llegaron en total, para el log.
    transformadas: Transformadas,
    set_transform: u32,
}

impl Plan {
    pub fn new() -> Plan {
        Plan::default()
    }

    pub fn objetos(&self) -> &Objetos {
        &self.objetos
    }

    pub fn estado(&self) -> &Estado {
        &self.estado
    }

    /// Los dibujos del frame en curso.
    pub fn dibujos(&self) -> &[Dibujo] {
        &self.dibujos
    }

    /// Los dibujos del último frame cerrado.
    pub fn ultimo_frame(&self) -> &[Dibujo] {
        &self.ultimo
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Bloque 3.2g: el color del `Clear` del juego, ya en 0..1, o `None` si todavía no limpió.
    /// Bloque 22: es el del `Clear` que cubre el viewport (si lo hay), no el último que llegó.
    pub fn clear(&self) -> Option<[f32; 3]> {
        self.clear.map(|f| f.color)
    }

    /// Bloque 19: las primeras apariciones del `Clear` del juego en un paquete, para el log.
    pub fn clears(&self) -> &[String] {
        &self.estado.clears
    }

    /// Bloque 3.2d: qué es esta subida y si deko3d la puede mostrar tal cual. Sirve para el nivel 0
    /// de una textura de 32 bits con camino (`rgba32`), de al menos 64x64 (una de 16x16 puede ser
    /// una tabla y no se ve nada), con filas y paso de fila coherentes y hasta 4 MiB. `row` es el
    /// paso de fila en bytes; `rows` las filas que trae la subida. `None` si el asa no es de una
    /// textura conocida (una superficie suelta, por ejemplo).
    pub fn subida_textura(&self, nivel: Handle, row: u32, rows: u32) -> Option<SubidaTextura> {
        let (textura, indice) = self.objetos.nivel(nivel)?;
        let t = self.objetos.textura(textura)?;
        let camino = crate::compat::format::camino(t.formato);
        let comprimido = camino.is_some_and(|c| c.comprimido());
        // En un formato comprimido el alto de la subida viene en bloques de 4x4 píxeles.
        let filas = if comprimido {
            rows.saturating_mul(4)
        } else {
            rows
        };
        let bytes_de_fila = match camino {
            Some(c) if c.comprimido() => (t.ancho / 4) * c.bytes_por_bloque(),
            Some(_) => t.ancho * 4,
            None => 0,
        };
        let motivo = if indice != 0 {
            "no es el nivel 0"
        } else if camino.is_none() {
            "formato sin camino todavía"
        } else if t.ancho < 64 || t.alto < 64 {
            "más chica que 64x64"
        } else if t.ancho > 2048 || t.alto > 2048 {
            "más grande que 2048"
        } else if comprimido && (t.ancho % 4 != 0 || t.alto % 4 != 0) {
            "lado no múltiplo de 4"
        } else if filas == 0 || filas > t.alto {
            "filas fuera de rango"
        } else if row < bytes_de_fila {
            "paso de fila corto"
        } else if u64::from(row) * u64::from(rows) > 4 * 1024 * 1024 {
            "más de 4 MiB"
        } else {
            ""
        };
        Some(SubidaTextura {
            ancho: t.ancho,
            alto: t.alto,
            formato: t.formato,
            camino,
            filas,
            ligada: self.estado.texturas.contains(&textura),
            motivo,
        })
    }

    /// Bloque 3.2f: todos los dibujos del último frame cerrado que deko3d puede dibujar con el
    /// shader fijo de la 3.2b (posición + UV + textura), hasta `max`. La `mvp` es una sola para el
    /// lote, y sale en este orden: las constantes `c0..c3` del primer dibujo (bloque 26), la `W·V·P`
    /// de `SetTransform` (bloque 23) y, si no hay ninguna, la caja de todos los dibujos juntos
    /// centrada y llevada a 1,4 unidades de NDC.
    ///
    /// `motivo` dice por qué no se pudo preparar el primero que falló, que es lo que se lee en el
    /// log cuando no queda ninguno.
    pub fn lote(&self, max: usize) -> Lote {
        let mut dibujos = Vec::new();
        let mut no_preparados = 0;
        // Bloque 23: las constantes del primer dibujo que sí se prepara.
        let mut constantes = [None; 16];
        let mut motivo = "";
        let mut caja = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for d in &self.ultimo {
            if dibujos.len() >= max {
                no_preparados += 1;
                continue;
            }
            match self.preparar(d) {
                Ok(listo) => {
                    if dibujos.is_empty() {
                        constantes = d.constantes;
                    }
                    caja[0] = caja[0].min(listo.caja[0]);
                    caja[1] = caja[1].min(listo.caja[1]);
                    caja[2] = caja[2].max(listo.caja[2]);
                    caja[3] = caja[3].max(listo.caja[3]);
                    dibujos.push(listo);
                }
                Err(m) => {
                    no_preparados += 1;
                    if motivo.is_empty() {
                        motivo = m;
                    }
                }
            }
        }
        if self.ultimo.is_empty() {
            motivo = "el frame no trajo dibujos";
        } else if dibujos.is_empty() && motivo.is_empty() {
            motivo = "ningún dibujo sirve";
        }
        let mut matriz_del_juego = false;
        let mut de_constantes = false;
        if dibujos.is_empty() {
            caja = [0.0; 4];
        } else if let Some(mvp) = mvp_de_constantes(&constantes) {
            // Bloque 26: las constantes del dibujo traen la matriz con la que el juego dibuja sus
            // vértices (la ortográfica de píxeles de la UI), así que mandan sobre la `V·P`.
            matriz_del_juego = true;
            de_constantes = true;
            for d in &mut dibujos {
                d.mvp = mvp;
            }
        } else if let Some(mvp) = self.transformadas.wvp() {
            // Bloque 23: las tres `SetTransform` del juego dan la matriz de verdad (la ortográfica
            // de la UI, por ejemplo): el dibujo cae en su lugar y tamaño.
            matriz_del_juego = true;
            for d in &mut dibujos {
                d.mvp = mvp;
            }
        } else {
            // El respaldo: el lado mayor de la caja va a 1,4 NDC y el centro al medio.
            let lado = (caja[2] - caja[0]).max(caja[3] - caja[1]);
            let s = if lado > 1e-9 { 1.4 / lado } else { 1.0 };
            let cx = (caja[0] + caja[2]) * 0.5;
            let cy = (caja[1] + caja[3]) * 0.5;
            let mut mvp = [0f32; 16];
            mvp[0] = s;
            mvp[5] = s;
            mvp[15] = 1.0;
            mvp[12] = -s * cx;
            mvp[13] = -s * cy;
            for d in &mut dibujos {
                d.mvp = mvp;
            }
        }
        Lote {
            dibujos,
            no_preparados,
            motivo,
            caja,
            matriz_del_juego,
            de_constantes,
            constantes,
        }
    }

    /// Bloque 23: cuántas `SetTransform` llegaron y con cuáles de las tres (world, view,
    /// proyección) se quedó el plan.
    pub fn transformadas(&self) -> (u32, Transformadas) {
        (self.set_transform, self.transformadas)
    }

    /// Bloque 23: la `SetTransform` que llegó del juego (`D3DTS_WORLD` 256, `D3DTS_VIEW` 2,
    /// `D3DTS_PROJECTION` 3); las de textura y las demás se cuentan pero no se guardan.
    pub fn poner_transformada(&mut self, estado: u32, matriz: [f32; 16]) {
        self.set_transform += 1;
        match estado {
            256 => self.transformadas.world = Some(matriz),
            2 => self.transformadas.view = Some(matriz),
            3 => self.transformadas.proj = Some(matriz),
            _ => {}
        }
    }

    fn preparar(&self, d: &Dibujo) -> Result<DibujoListo, &'static str> {
        // Bloque 21: la lista, la tira y el abanico son triángulos; deko3d dibuja los tres.
        match d.primitiva {
            4 => {
                if d.count < 3 || d.count % 3 != 0 {
                    return Err("la cuenta no son triángulos");
                }
            }
            5 | 6 => {
                // Una tira o un abanico de `n` vértices son `n - 2` triángulos: con menos de tres
                // vértices no hay ninguno.
                if d.count < 3 {
                    return Err("la cuenta no son triángulos");
                }
            }
            _ => return Err("no es una topología de triángulos"),
        }
        if d.count > 30_000 {
            return Err("más de 30000 índices");
        }
        let Some(f) = d.stream else {
            return Err("sin stream de vértices");
        };
        if f.handle == 0 {
            return Err("sin stream de vértices");
        }
        let stride = f.stride as usize;
        if !(8..=512).contains(&stride) {
            return Err("stride fuera de rango");
        }
        let Some(crudos) = self.objetos.datos(f.handle) else {
            return Err("no se guardaron sus vértices");
        };
        if f.offset as usize >= crudos.len() {
            return Err("el stream arranca más allá de lo guardado");
        }
        let vertices = &crudos[f.offset as usize..];
        let Some(a) = atributos::de_clave(&d.clave, &self.objetos) else {
            return Err("el layout no dice posición y UV");
        };
        if (a.pos_offset + a.pos_floats * 4) as usize > stride
            || (a.uv_offset + a.uv_floats * 4) as usize > stride
        {
            return Err("los atributos no entran en el stride");
        }

        // Los índices, si el dibujo los usa: se guardan enteros y se dibuja el rango pedido, para
        // que la GPU sume `base_vertex` como lo haría Direct3D 9.
        let (indices, indice_u32, primero) = if d.indexado {
            let Some(h) = d.indices else {
                return Err("indexado sin buffer de índices");
            };
            let Some(b) = self.objetos.buffer(h) else {
                return Err("el buffer de índices no está");
            };
            let indice_u32 = match b.formato {
                101 => false,
                102 => true,
                _ => return Err("índices que no son de 16 ni 32 bits"),
            };
            let Some(crudos_i) = self.objetos.datos(h) else {
                return Err("no se guardaron sus índices");
            };
            let ancho = if indice_u32 { 4 } else { 2 };
            let hasta = (d.start as usize + d.count as usize) * ancho;
            if hasta > crudos_i.len() {
                return Err("faltan índices");
            }
            (Some(crudos_i[..hasta].to_vec()), indice_u32, d.start)
        } else {
            (None, false, d.start)
        };

        // La caja de la posición: se lee de los vértices que el dibujo usa, no de todo el buffer.
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        let mut ver = |i: u32| -> Result<(), &'static str> {
            let base = i as usize * stride + a.pos_offset as usize;
            if base + 12 > vertices.len() {
                return Err("faltan vértices");
            }
            let x = f32_en(&vertices[base..]);
            let y = f32_en(&vertices[base + 4..]);
            if x.is_finite() && y.is_finite() {
                min[0] = min[0].min(x);
                min[1] = min[1].min(y);
                max[0] = max[0].max(x);
                max[1] = max[1].max(y);
            }
            Ok(())
        };
        if let Some(b) = &indices {
            let ancho = if indice_u32 { 4 } else { 2 };
            for k in 0..d.count as usize {
                let off = primero as usize * ancho + k * ancho;
                let i = if indice_u32 {
                    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) as i64
                } else {
                    u16::from_le_bytes([b[off], b[off + 1]]) as i64
                } + i64::from(d.base_vertex);
                let Ok(i) = u32::try_from(i) else {
                    return Err("índice negativo");
                };
                ver(i)?;
            }
        } else {
            for k in 0..d.count {
                ver(primero + k)?;
            }
        }
        if !(min[0].is_finite() && max[0].is_finite()) {
            return Err("vértices no finitos");
        }
        let alto = max[1] - min[1];
        if !((max[0] - min[0]).max(alto) > 1e-9) {
            return Err("posición degenerada");
        }
        let textura = d.texturas[0] != 0 && self.objetos.textura(d.texturas[0]).is_some();
        Ok(DibujoListo {
            vertices: vertices.to_vec(),
            stride: f.stride,
            pos_offset: a.pos_offset,
            pos_floats: a.pos_floats,
            uv_offset: a.uv_offset,
            uv_floats: a.uv_floats,
            primitiva: d.primitiva,
            count: d.count,
            indices,
            indice_u32,
            primero,
            base_vertex: d.base_vertex,
            // La pone `lote` cuando ya sabe la caja de todos juntos.
            mvp: [0f32; 16],
            textura,
            caja: [min[0], min[1], max[0], max[1]],
            clave: d.clave,
            viewport: d.viewport,
            scissor: d.scissor,
            scissor_test: d.scissor_test,
        })
    }

    /// Lleva el comando al plan. Los que no son de acá (device, read-backs, queries) los contesta
    /// el backend nulo, como en la etapa 2b.
    pub fn ejecutar(&mut self, cmd: &Cmd<Data<'_>>) {
        match cmd {
            Cmd::CreateBuffer {
                buffer,
                index,
                length,
                usage,
                format,
                ..
            } => self
                .objetos
                .crear_buffer(*buffer, *index, *length, *usage, *format),
            Cmd::CreateTexture {
                texture,
                levels,
                width,
                height,
                usage,
                format,
                ..
            } => {
                let niveles = objetos::palabras(levels);
                self.objetos
                    .crear_textura(*texture, &niveles, *width, *height, *usage, *format);
            }
            Cmd::CreateShader {
                shader,
                pixel,
                tokens,
                ..
            } => {
                let tokens = objetos::palabras(tokens);
                self.objetos.crear_shader(*shader, *pixel, &tokens);
            }
            Cmd::CreateDeclaration {
                declaration,
                elements,
                ..
            } => {
                let elementos = objetos::bytes(elements);
                self.objetos.crear_declaracion(*declaration, &elementos);
            }
            Cmd::UploadBuffer {
                buffer,
                offset,
                data,
                ..
            } => {
                // Bloque 3.2e: además de contarlos, los bytes se guardan (hasta el tope de
                // `objetos::DATOS_MAX`) para poder dibujar uno de estos buffers.
                let bytes = objetos::bytes(data);
                self.objetos.subir_buffer(*buffer, *offset, &bytes);
            }
            Cmd::UploadSurface {
                surface,
                row,
                rows,
                data,
            } => {
                self.objetos.subir_nivel(
                    *surface,
                    u64::from(*row) * u64::from(*rows),
                    data.len() as usize,
                );
            }
            Cmd::Destroy { object } => self.objetos.destruir(*object),
            Cmd::Packets { packets, .. } => {
                let bytes = objetos::bytes(packets);
                let r =
                    self.estado
                        .aplicar(&bytes, &self.objetos, &mut self.dibujos, &mut self.clear);
                if r.is_err() {
                    self.objetos.rechazos += 1;
                }
            }
            Cmd::Clear {
                flags,
                colour,
                rects,
                ..
            } => {
                // Bloque 3.2g: `D3DCLEAR_TARGET` (1) deja el color de fondo del frame. Bloque 22:
                // también cuando viene por rectángulos (el juego limpia en pedazos); el que cubre
                // el viewport entero gana al parcial. Un clear que sólo toca z no cambia el fondo.
                let palabras = rects.as_ref().map(|d| d.to_words());
                anotar_clear(
                    &mut self.clear,
                    *flags,
                    *colour,
                    palabras.as_deref(),
                    self.estado.viewport,
                );
            }
            Cmd::SetTransform { state, matrix, .. } => {
                // Bloque 23: el `Recorder` nativo no mete las transformaciones en los paquetes (se
                // las da sólo al modelo), pero el comando sí llega acá: se cuenta y, si es de las
                // tres de la etapa fija, se guarda para armar la `W·V·P`.
                let palabras = matrix.to_words();
                if palabras.len() >= 16 {
                    let m: [f32; 16] = std::array::from_fn(|i| f32::from_bits(palabras[i]));
                    self.poner_transformada(*state, m);
                }
            }
            Cmd::Present { .. } => {
                self.ultimo = std::mem::take(&mut self.dibujos);
                self.frames += 1;
            }
            _ => {}
        }
    }

    /// Bloque 18 (A0): censo de sólo lectura del último frame cerrado, en líneas para el log.
    ///
    /// No cambia lo que se dibuja: cuenta los tipos de primitiva que pide el juego con sus índices,
    /// dice qué layout y qué offsets tiene el primer dibujo, y muestra sus primeros cuatro vértices
    /// tal como los va a leer el shader fijo. Es lo que distingue una caja plana del juego (`y = 0`)
    /// de un offset mal leído.
    pub fn censo(&self) -> Vec<String> {
        if self.ultimo.is_empty() {
            return Vec::new();
        }
        let mut por_primitiva: Vec<(u32, u32, u64)> = Vec::new();
        let mut total = 0u64;
        for d in &self.ultimo {
            let n = u64::from(d.count.max(d.vertices));
            total += n;
            match por_primitiva.iter_mut().find(|(p, ..)| *p == d.primitiva) {
                Some((_, dibujos, indices)) => {
                    *dibujos += 1;
                    *indices += n;
                }
                None => por_primitiva.push((d.primitiva, 1, n)),
            }
        }
        por_primitiva.sort_by_key(|(p, ..)| *p);
        let tipos: Vec<String> = por_primitiva
            .iter()
            .map(|(p, dibujos, indices)| {
                format!(
                    "{} {}: {} dibujos, {} índices/vértices",
                    nombre_primitiva(*p),
                    p,
                    dibujos,
                    indices
                )
            })
            .collect();
        let mut lineas = vec![format!(
            "censo: {} dibujos, {} índices/vértices; {}",
            self.ultimo.len(),
            total,
            tipos.join("; ")
        )];

        let d = &self.ultimo[0];
        let layout = if d.clave.layout == 0 {
            "ninguno".to_string()
        } else if d.clave.layout_es_fvf {
            format!("FVF 0x{:08x}", d.clave.layout)
        } else {
            format!("declaración 0x{:x}", d.clave.layout)
        };
        // Bloque 20: `count` ya son índices/vértices (el paquete trae la cuenta de primitivas).
        let cuenta = if d.indexado {
            format!(
                "{} índices indexados desde {} sobre {} vértices",
                d.count, d.start, d.vertices
            )
        } else {
            format!("{} vértices", d.count)
        };
        lineas.push(format!(
            "censo: dibujo 1: {} ({}), {}, stride {}, layout {}",
            d.primitiva,
            nombre_primitiva(d.primitiva),
            cuenta,
            d.stride,
            layout
        ));
        let Some(a) = atributos::de_clave(&d.clave, &self.objetos) else {
            lineas.push("censo: el layout del dibujo 1 no dice posición ni UV".to_string());
            return lineas;
        };
        lineas.push(format!(
            "censo: atributos del dibujo 1: posición en {} ({} floats), UV en {} ({} floats)",
            a.pos_offset, a.pos_floats, a.uv_offset, a.uv_floats
        ));
        let Some(f) = d.stream else {
            lineas.push("censo: el dibujo 1 no tiene stream 0".to_string());
            return lineas;
        };
        let Some(crudos) = self.objetos.datos(f.handle) else {
            lineas.push("censo: no se guardaron los vértices del dibujo 1".to_string());
            return lineas;
        };
        let crudos = &crudos[f.offset as usize..];
        let stride = f.stride as usize;
        let mut muestra = String::from("censo: vértices 0..4 del dibujo 1:");
        let mut vistos = 0;
        for i in 0..4usize {
            let base = i * stride;
            if stride == 0 || base + stride > crudos.len() {
                break;
            }
            let v = &crudos[base..];
            let p = leer_floats(v, a.pos_offset, a.pos_floats);
            let uv = leer_floats(v, a.uv_offset, a.uv_floats);
            muestra.push_str(&format!(
                " [{i}] pos ({:.2}, {:.2}, {:.2}) uv ({:.2}, {:.2})",
                p[0], p[1], p[2], uv[0], uv[1]
            ));
            vistos += 1;
        }
        if vistos == 0 {
            muestra.push_str(" (el stream no trae ni un vértice)");
        }
        lineas.push(muestra);
        lineas
    }

    /// El informe del plan en líneas (el log del NRO lo escribe tal cual).
    pub fn informe(&self) -> String {
        let cuentas = self.objetos.cuentas();
        format!(
            "objetos: {} buffers ({:.1} MiB), {} texturas ({} niveles, {:.1} MiB), {} shaders, \
             {} declaraciones; frames {}, último con {} dibujos; rechazos {}",
            cuentas.buffers,
            cuentas.bytes_buffers as f64 / (1024.0 * 1024.0),
            cuentas.texturas,
            cuentas.niveles,
            cuentas.bytes_texturas as f64 / (1024.0 * 1024.0),
            cuentas.shaders,
            cuentas.declaraciones,
            self.frames,
            self.ultimo.len(),
            self.objetos.rechazos,
        )
    }
}

/// Bloque 22: si este `Clear` deja el fondo del frame y con qué color.
///
/// `D3DCLEAR_TARGET` (1) es el que toca el color; los de sólo z/stencil no cuentan. Sin rectángulos
/// el clear es del target entero; con rectángulos cuenta igual (el juego limpia su pantalla por
/// partes), pero **el que cubre el viewport entero tiene prioridad** y después no lo pisa uno
/// parcial.
pub(crate) fn anotar_clear(
    fondo: &mut Option<Fondo>,
    flags: u32,
    colour: u32,
    rects: Option<&[u32]>,
    viewport: [u32; 6],
) {
    if flags & 1 == 0 {
        return;
    }
    let completo = match rects {
        None => true,
        Some(r) => cubre_el_viewport(r, viewport),
    };
    if fondo.is_some_and(|f| f.completo) && !completo {
        return;
    }
    *fondo = Some(Fondo {
        color: color_de_clear(colour),
        completo,
    });
}

/// Bloque 22: si alguno de los rectángulos del `Clear` (`left, top, right, bottom`) tapa el viewport
/// en vigor de punta a punta. Sin viewport conocido no se puede decir que sí.
fn cubre_el_viewport(rects: &[u32], viewport: [u32; 6]) -> bool {
    let (x, y, ancho, alto) = (viewport[0], viewport[1], viewport[2], viewport[3]);
    if ancho == 0 || alto == 0 {
        return false;
    }
    let (derecha, abajo) = (
        u64::from(x) + u64::from(ancho),
        u64::from(y) + u64::from(alto),
    );
    rects.chunks_exact(4).any(|r| {
        u64::from(r[0]) <= u64::from(x)
            && u64::from(r[1]) <= u64::from(y)
            && u64::from(r[2]) >= derecha
            && u64::from(r[3]) >= abajo
    })
}

/// Un `f32` de los primeros cuatro bytes.
fn f32_en(b: &[u8]) -> f32 {
    f32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Bloque 18: el color del `Clear` del juego (`D3DCOLOR` `0xAARRGGBB`) en 0..1.
pub fn color_de_clear(c: u32) -> [f32; 3] {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
    ]
}

/// Bloque 18: el nombre del `D3DPT_*`, para el censo.
fn nombre_primitiva(p: u32) -> &'static str {
    match p {
        1 => "POINTLIST",
        2 => "LINELIST",
        3 => "LINESTRIP",
        4 => "TRIANGLELIST",
        5 => "TRIANGLESTRIP",
        6 => "TRIANGLEFAN",
        _ => "DESCONOCIDA",
    }
}

/// Bloque 18: hasta cuatro floats de un vértice, con ceros si el atributo no entra en el stride.
fn leer_floats(v: &[u8], offset: u32, floats: u32) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        if i as u32 >= floats {
            break;
        }
        let b = offset as usize + i * 4;
        if b + 4 <= v.len() {
            *slot = f32_en(&v[b..]);
        }
    }
    out
}

/// Bloque 31: un cuadrante del nivel BC1, tal como lo cuenta [`censo_bc1`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cuadrante {
    /// Los bloques del cuadrante (1.024 en un 256x256).
    pub bloques: u32,
    /// Cuántos traen `c0` o `c1` distintos de cero.
    pub con_datos: u32,
    /// Cuántos están en modo 0 (`c0 <= c1`, el que trae el texel transparente).
    pub modo_0: u32,
    /// El promedio de los `c0` decodificados a 8 bits por canal.
    pub c0: [u8; 3],
    /// Idem de los `c1`.
    pub c1: [u8; 3],
}

/// Bloque 31: un color RGB565 a 8 bits por canal.
fn rgb565(c: u16) -> [u8; 3] {
    let r = u32::from((c >> 11) & 0x1F);
    let g = u32::from((c >> 5) & 0x3F);
    let b = u32::from(c & 0x1F);
    [
        ((r * 255 + 15) / 31) as u8,
        ((g * 255 + 31) / 63) as u8,
        ((b * 255 + 15) / 31) as u8,
    ]
}

/// Bloque 31: el censo de un nivel BC1 de 256x256 (`64x64` bloques de 8 B = 32.768 B), en el orden
/// de la memoria: `[sup-izq, sup-der, inf-izq, inf-der]` (las primeras filas del staging son las de
/// arriba). Dice si el atlas trae datos en los cuatro cuadrantes o si media textura viene en cero,
/// que es lo que se ve en pantalla. `None` si los bytes no alcanzan: nunca entra en pánico con otros
/// tamaños.
pub fn censo_bc1(datos: &[u8]) -> Option<[Cuadrante; 4]> {
    const BLOQUES: usize = 64;
    const BYTES_BLOQUE: usize = 8;
    const NECESARIO: usize = BLOQUES * BLOQUES * BYTES_BLOQUE;
    if datos.len() < NECESARIO {
        return None;
    }
    let mut con_datos = [0u32; 4];
    let mut modo_0 = [0u32; 4];
    let mut suma_c0 = [[0u32; 3]; 4];
    let mut suma_c1 = [[0u32; 3]; 4];
    for by in 0..BLOQUES {
        for bx in 0..BLOQUES {
            let i = (by * BLOQUES + bx) * BYTES_BLOQUE;
            let c0 = u16::from_le_bytes([datos[i], datos[i + 1]]);
            let c1 = u16::from_le_bytes([datos[i + 2], datos[i + 3]]);
            // 0 sup-izq, 1 sup-der, 2 inf-izq, 3 inf-der.
            let q = usize::from(bx >= BLOQUES / 2) + 2 * usize::from(by >= BLOQUES / 2);
            if c0 != 0 || c1 != 0 {
                con_datos[q] += 1;
            }
            if c0 <= c1 {
                modo_0[q] += 1;
            }
            let (a, b) = (rgb565(c0), rgb565(c1));
            for canal in 0..3 {
                suma_c0[q][canal] += u32::from(a[canal]);
                suma_c1[q][canal] += u32::from(b[canal]);
            }
        }
    }
    let bloques = (BLOQUES * BLOQUES / 4) as u32;
    let promedio = |s: [u32; 3]| {
        [
            (s[0] / bloques) as u8,
            (s[1] / bloques) as u8,
            (s[2] / bloques) as u8,
        ]
    };
    Some(std::array::from_fn(|q| Cuadrante {
        bloques,
        con_datos: con_datos[q],
        modo_0: modo_0[q],
        c0: promedio(suma_c0[q]),
        c1: promedio(suma_c1[q]),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use d3d9_stream::native::Recorder;

    /// Un frame como el que dibuja un paso del mundo, por el plan.
    fn un_frame(plan: &mut Plan) -> Vec<Dibujo> {
        let mut r = Recorder::new();
        r.set_render_state(7, 1); // D3DRS_ZENABLE
        r.set_render_state(22, 3); // D3DRS_CULLMODE: CW
        r.set_viewport([0, 0, 1280, 720, 0f32.to_bits(), 1f32.to_bits()]);
        r.set_scissor([0, 0, 1280, 720]);
        r.set_shader(false, 0x6000);
        r.set_layout(true, 0x112);
        r.set_stream(0, 0x3000, 0, 32);
        r.set_indices(0x4000);
        r.set_texture(0, 0x5000);
        let constantes: Vec<u8> = (0u32..16).flat_map(|i| i.to_le_bytes()).collect();
        r.set_constants(0, 0, 4, &constantes);
        r.draw(4, 0, 1);
        r.draw_up(4, 1, 12, &[0u8; 36]);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.dibujos().to_vec()
    }

    #[test]
    fn el_frame_de_prueba_llega_a_dos_dibujos() {
        let mut plan = Plan::new();
        let dibujos = un_frame(&mut plan);
        assert_eq!(dibujos.len(), 2, "el frame tiene un Draw y un DrawUp");
        let d = &dibujos[0];
        assert_eq!(d.primitiva, 4, "D3DPT_TRIANGLELIST");
        assert_eq!(d.vertices, 3);
        assert!(d.indexado, "el Draw va indexado: el frame fija índices");
        assert_eq!(d.shader_vertex, 0x6000);
        assert_eq!(d.texturas[0], 0x5000);
        assert_eq!(d.stride, 32);
        assert!(!dibujos[1].indexado, "el DrawUp no usa índices");
        // draw_up(kind, count, stride, vertices): 3 vértices de 12 bytes.
        assert_eq!(dibujos[1].vertices, 3);
        assert_eq!(dibujos[1].stride, 12);
        // El estado quedó como lo dejó el frame.
        assert_eq!(plan.estado().render(7), Some(1));
        assert_eq!(plan.estado().render(22), Some(3));
        assert_eq!(plan.estado().constante(0, 2), Some(&[8, 9, 10, 11][..]));
        // El viewport lleva los planos como palabras: 1.0f en los bits.
        assert_eq!(plan.estado().viewport, [0, 0, 1280, 720, 0, 1f32.to_bits()]);
        assert_eq!(plan.objetos().rechazos, 0);
    }

    #[test]
    fn el_present_cierra_el_frame() {
        let mut plan = Plan::new();
        un_frame(&mut plan);
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });
        assert_eq!(plan.frames(), 1);
        assert_eq!(plan.ultimo_frame().len(), 2);
        assert!(
            plan.dibujos().is_empty(),
            "el frame siguiente empieza vacío"
        );
        assert!(plan.informe().contains("último con 2 dibujos"));
    }

    #[test]
    fn el_clear_del_juego_es_el_fondo_del_frame() {
        let mut plan = Plan::new();
        assert_eq!(
            plan.clear(),
            None,
            "hasta que el juego limpie, no hay fondo suyo"
        );
        // 0xFF102030: A = 0xFF, R = 0x10, G = 0x20, B = 0x30.
        plan.ejecutar(&Cmd::Clear {
            device: 1,
            count: 0,
            rects: None,
            flags: 1, // D3DCLEAR_TARGET
            colour: 0xFF10_2030,
            z: 0,
            stencil: 0,
            model: 1,
        });
        let c = plan.clear().expect("el clear del juego es el fondo");
        assert!((c[0] - 16.0 / 255.0).abs() < 1e-6, "rojo");
        assert!((c[1] - 32.0 / 255.0).abs() < 1e-6, "verde");
        assert!((c[2] - 48.0 / 255.0).abs() < 1e-6, "azul");
        // Un clear que no toca el color (sólo z) no cambia el fondo.
        plan.ejecutar(&Cmd::Clear {
            device: 1,
            count: 0,
            rects: None,
            flags: 2, // D3DCLEAR_ZBUFFER
            colour: 0,
            z: 0,
            stencil: 0,
            model: 1,
        });
        assert!((plan.clear().unwrap()[0] - 16.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn el_clear_por_rectangulos_del_paquete_deja_el_fondo_negro() {
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        r.set_viewport([0, 0, 640, 480, 0f32.to_bits(), 1f32.to_bits()]);
        // El clear que se vio en la 0.21: flags 0x7 y color 0xFF000000 sobre el viewport entero.
        r.clear(Some(&[0, 0, 640, 480]), 7, 0xFF00_0000, 1f32.to_bits(), 0);
        let chunk = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&chunk),
        });
        assert_eq!(plan.clear(), Some([0.0, 0.0, 0.0]), "el fondo es negro");
        let linea = plan.clears().last().expect("el clear se anota");
        assert!(
            linea.contains("rectángulos 1 (0, 0, 640, 480)"),
            "la línea dice cuántos y cuáles: {linea}"
        );
        assert!(linea.contains("color 0xff000000"), "{linea}");
    }

    #[test]
    fn el_clear_que_cubre_el_viewport_gana_al_parcial() {
        let vp = [0, 0, 640, 480, 0, 1f32.to_bits()];
        let mut fondo: Option<Fondo> = None;
        // Un parcial se toma cuando no hay otro (el juego limpia por partes).
        anotar_clear(&mut fondo, 1, 0xFF00_00FF, Some(&[10, 10, 20, 20]), vp);
        assert_eq!(fondo.map(|f| f.completo), Some(false));
        // El que tapa el viewport entero gana y queda marcado como completo.
        anotar_clear(&mut fondo, 1, 0xFF00_0000, Some(&[0, 0, 640, 480]), vp);
        assert_eq!(
            fondo,
            Some(Fondo {
                color: [0.0; 3],
                completo: true
            })
        );
        // Uno parcial después no lo pisa.
        anotar_clear(&mut fondo, 1, 0xFFFF_FFFF, Some(&[1, 1, 2, 2]), vp);
        assert_eq!(
            fondo.map(|f| f.color),
            Some([0.0; 3]),
            "el parcial no pisa al completo"
        );
        // Un clear que sólo toca z no cuenta.
        anotar_clear(&mut fondo, 2, 0xFFFF_FFFF, None, vp);
        assert_eq!(fondo.map(|f| f.completo), Some(true));
        // Sin viewport conocido, un rectángulo no puede decir que tapa todo.
        let mut otro: Option<Fondo> = None;
        anotar_clear(&mut otro, 1, 0xFFFF_FFFF, Some(&[0, 0, 640, 480]), [0; 6]);
        assert_eq!(otro.map(|f| f.completo), Some(false));
    }

    #[test]
    fn el_clear_del_paquete_tambien_es_el_fondo() {
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        // 0xFF102030: A = 0xFF, R = 0x10, G = 0x20, B = 0x30.
        r.clear(None, 1, 0xFF10_2030, 1f32.to_bits(), 0);
        let chunk = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&chunk),
        });
        let c = plan.clear().expect("el clear del paquete es el fondo");
        assert!((c[0] - 16.0 / 255.0).abs() < 1e-6, "rojo");
        assert!((c[1] - 32.0 / 255.0).abs() < 1e-6, "verde");
        assert!((c[2] - 48.0 / 255.0).abs() < 1e-6, "azul");

        // Un clear con rectángulos no cambia el fondo entero.
        let mut r = Recorder::new();
        r.clear(Some(&[0, 0, 10, 10]), 1, 0x00FF_FFFF, 1f32.to_bits(), 0);
        let chunk = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&chunk),
        });
        assert!((plan.clear().unwrap()[0] - 16.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn el_censo_dice_las_primitivas_del_frame() {
        let mut plan = Plan::new();
        un_frame(&mut plan);
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });
        let censo = plan.censo();
        assert!(
            censo[0].contains("2 dibujos, 6 índices/vértices"),
            "{censo:?}"
        );
        assert!(
            censo[0].contains("TRIANGLELIST 4: 2 dibujos, 6 índices/vértices"),
            "{censo:?}"
        );
        assert!(censo[1].contains("FVF 0x00000112"), "{censo:?}");
        assert!(
            censo[1].contains("3 índices indexados desde 0 sobre 3 vértices"),
            "{censo:?}"
        );
        assert!(censo[2].contains("posición en 0 (3 floats)"), "{censo:?}");
    }

    #[test]
    fn el_censo_bc1_dice_que_cuadrantes_traen_datos() {
        // Un nivel BC1 de 256x256 son 64x64 bloques de 8 B, fila mayor.
        let mut datos = vec![0u8; 32_768];
        // La mitad derecha (bx >= 32) con c0 rojo (0xF800) y c1 verde (0x07E0).
        for by in 0..64usize {
            for bx in 32..64usize {
                let i = (by * 64 + bx) * 8;
                datos[i..i + 2].copy_from_slice(&0xF800u16.to_le_bytes());
                datos[i + 2..i + 4].copy_from_slice(&0x07E0u16.to_le_bytes());
            }
        }
        let censo = censo_bc1(&datos).expect("los 32.768 B alcanzan");
        assert_eq!(censo[0].bloques, 1024, "un cuadrante son 1.024 bloques");
        assert_eq!(censo[0].con_datos, 0, "sup-izq viene en cero");
        assert_eq!(censo[2].con_datos, 0, "inf-izq viene en cero");
        assert_eq!(censo[1].con_datos, 1024, "sup-der trae datos");
        assert_eq!(censo[3].con_datos, 1024, "inf-der trae datos");
        assert_eq!(censo[1].c0, [255, 0, 0], "c0 decodificado a rojo 8 bits");
        assert_eq!(censo[1].c1, [0, 255, 0], "c1 decodificado a verde 8 bits");
        assert_eq!(censo[1].modo_0, 0, "c0 > c1: los bloques no son modo 0");
        assert_eq!(censo[0].modo_0, 1024, "c0 = c1 = 0 es modo 0");
        assert!(
            censo_bc1(&[0u8; 1024]).is_none(),
            "con pocos bytes no cuenta"
        );
    }

    #[test]
    fn la_textura_del_stream_se_elige_solo_si_es_mostrable() {
        let mut plan = Plan::new();
        let niveles: Vec<u8> = 0x9000u32.to_le_bytes().to_vec();
        plan.ejecutar(&Cmd::CreateTexture {
            device: 1,
            texture: 0x8000,
            levels: Data::Bytes(&niveles),
            width: 64,
            height: 64,
            usage: 0,
            format: 21, // D3DFMT_A8R8G8B8: BGRA8 en deko3d
            pool: 1,
        });
        let t = plan
            .subida_textura(0x9000, 64 * 4, 64)
            .expect("el asa es de una textura conocida");
        assert_eq!((t.ancho, t.alto), (64, 64));
        assert_eq!(
            t.camino,
            Some(crate::compat::format::Camino::Bgra8),
            "A8R8G8B8 va B,G,R,A en memoria"
        );
        assert_eq!(t.filas, 64, "un formato de 32 bits cuenta filas de píxeles");
        assert!(!t.ligada, "el stream todavía no ligó la textura");
        assert!(t.sirve());
        let chica = plan
            .subida_textura(0x9000, 64 * 4, 65)
            .expect("sigue siendo una textura");
        assert_eq!(chica.motivo, "filas fuera de rango");
        assert_eq!(
            plan.subida_textura(0x9000, 64 * 4 - 4, 64)
                .map(|t| t.motivo),
            Some("paso de fila corto")
        );
        assert!(
            plan.subida_textura(0x9001, 64 * 4, 64).is_none(),
            "ese nivel no existe"
        );

        // Un DXT1 de 256x256 como los que sube el juego: el alto llega en bloques de 4 píxeles y
        // el paso de fila es 256/4 bloques por 8 bytes = 512.
        let dxt1 = u32::from_le_bytes(*b"DXT1");
        let niveles_cubo: Vec<u8> = 0x9002u32.to_le_bytes().to_vec();
        plan.ejecutar(&Cmd::CreateTexture {
            device: 1,
            texture: 0x8001,
            levels: Data::Bytes(&niveles_cubo),
            width: 256,
            height: 256,
            usage: 0,
            format: dxt1,
            pool: 1,
        });
        let dxt = plan
            .subida_textura(0x9002, 512, 64)
            .expect("el asa es de una textura conocida");
        assert_eq!(
            dxt.camino,
            Some(crate::compat::format::Camino::Bc1),
            "DXT1 va por BC1"
        );
        assert_eq!(dxt.filas, 256, "64 bloques son las 256 filas del nivel");
        assert!(dxt.sirve());
        assert_eq!(
            plan.subida_textura(0x9002, 256, 64).map(|t| t.motivo),
            Some("paso de fila corto"),
            "con 8 bytes por bloque, la fila necesita 512"
        );
        assert_eq!(
            plan.subida_textura(0x9002, 512, 65).map(|t| t.motivo),
            Some("filas fuera de rango"),
            "65 bloques son 260 filas y el nivel tiene 256"
        );
    }

    /// Un buffer de 4 vértices con posición y UV, en el formato del FVF `0x102` (XYZ | TEX1).
    fn vertices_de_prueba() -> Vec<u8> {
        let mut v = Vec::new();
        for (x, y) in [(-2.0f32, -1.0f32), (2.0, -1.0), (2.0, 3.0), (-2.0, 3.0)] {
            for f in [x, y, 0.0, 0.0, 1.0] {
                v.extend_from_slice(&f.to_le_bytes());
            }
        }
        v
    }

    #[test]
    fn el_primer_dibujo_del_frame_se_prepara_para_deko3d() {
        let mut plan = Plan::new();
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        let vertices = vertices_de_prueba();
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        let mut r = Recorder::new();
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(4, 0, 1);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });

        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 1, "el Draw del frame sirve");
        assert_eq!(lote.no_preparados, 0);
        let d = &lote.dibujos[0];
        assert_eq!(d.count, 3);
        assert_eq!(d.stride, 20);
        assert_eq!((d.pos_offset, d.pos_floats), (0, 3));
        assert_eq!((d.uv_offset, d.uv_floats), (12, 2));
        assert_eq!(d.primero, 0);
        assert!(d.indices.is_none(), "el Draw no es indexado");
        assert!(!d.textura, "el frame no ligó ninguna textura");
        assert_eq!(d.caja, [-2.0, -1.0, 2.0, 3.0]);
        // La caja entra en NDC centrada: el lado mayor (4) va a 1,4.
        assert!((d.mvp[0] - 0.35).abs() < 1e-6, "escala 1,4 / 4");
        assert!((d.mvp[13] + 0.35).abs() < 1e-6, "centro y = 1");
        assert_eq!(d.mvp[15], 1.0);
    }

    fn identidad() -> [f32; 16] {
        let mut m = [0f32; 16];
        for i in 0..4 {
            m[i * 5] = 1.0;
        }
        m
    }

    fn como_bytes(m: &[f32; 16]) -> Vec<u8> {
        m.iter().flat_map(|f| f.to_bits().to_le_bytes()).collect()
    }

    /// El frame mínimo que ya se prepara: un buffer con los vértices de prueba y un `Draw`.
    fn un_frame_de_un_dibujo(plan: &mut Plan, r: &mut Recorder) {
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        let vertices = vertices_de_prueba();
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(4, 0, 1);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });
    }

    #[test]
    fn las_tres_transformadas_dan_la_matriz_del_lote() {
        // Bloque 23: las tres `SetTransform` de Direct3D 9 dan la `W·V·P` del lote, y el dibujo
        // cae donde el juego dijo (acá: mundo que traslada 100x50 y proyección que escala a la
        // mitad, así que el centro queda en 50x25).
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        let cuatro: Vec<u8> = 0.0015625f32
            .to_bits()
            .to_le_bytes()
            .into_iter()
            .chain([0u8; 12])
            .collect();
        r.set_constants(0, 0, 1, &cuatro);
        un_frame_de_un_dibujo(&mut plan, &mut r);

        let mut world = identidad();
        world[12] = 100.0;
        world[13] = 50.0;
        let mut proj = [0f32; 16];
        proj[0] = 0.5;
        proj[5] = 0.5;
        proj[15] = 1.0;
        for (estado, m) in [(256u32, world), (2, identidad()), (3, proj)] {
            let bytes = como_bytes(&m);
            plan.ejecutar(&Cmd::SetTransform {
                device: 1,
                state: estado,
                matrix: Data::Bytes(&bytes),
            });
        }

        let (llegadas, t) = plan.transformadas();
        assert_eq!(llegadas, 3, "world, view y proyección");
        assert!(t.las_tres());
        let wvp = t.wvp().expect("las tres");
        assert!((wvp[0] - 0.5).abs() < 1e-6, "la proyección escala");
        assert!((wvp[12] - 50.0).abs() < 1e-6, "100 a la mitad");
        assert!((wvp[13] - 25.0).abs() < 1e-6, "50 a la mitad");

        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 1);
        assert!(lote.matriz_del_juego, "la del juego, no la caja");
        assert_eq!(lote.dibujos[0].mvp, wvp);
        // Bloque 23: el vuelco del log sale de las constantes del primer dibujo del lote.
        assert_eq!(
            lote.constantes[0].map(|w| f32::from_bits(w[0])),
            Some(0.0015625),
            "la ortográfica del juego en c0"
        );
        assert_eq!(lote.constantes[1], None);
    }

    #[test]
    fn sin_world_el_lote_usa_v_por_p_con_la_identidad() {
        // Bloque 24: el juego nunca manda `SetTransform(World)`; Direct3D 9 la deja en identidad,
        // así que con view y proyección el lote ya usa la matriz del juego y no la caja.
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        un_frame_de_un_dibujo(&mut plan, &mut r);
        let mut proj = [0f32; 16];
        proj[0] = 0.0020833;
        proj[5] = 0.0027777;
        proj[15] = 1.0;
        for (estado, m) in [(2u32, identidad()), (3, proj)] {
            let bytes = como_bytes(&m);
            plan.ejecutar(&Cmd::SetTransform {
                device: 1,
                state: estado,
                matrix: Data::Bytes(&bytes),
            });
        }
        let (llegadas, t) = plan.transformadas();
        assert_eq!(llegadas, 2, "view y proyección, sin world");
        assert!(t.world.is_none(), "el juego no manda world");
        assert!(t.las_tres(), "la identidad de world alcanza");
        let lote = plan.lote(64);
        assert!(lote.matriz_del_juego, "la del juego, no la caja");
        assert_eq!(lote.dibujos[0].mvp, proj, "vista identidad: V·P es P");
    }

    /// Bloque 26: las constantes `c0..c3` tal como las trajo el primer dibujo en la consola (la
    /// ortográfica de píxeles de la 0.23): x en 2/960, y en 2/720.
    const ORTOGRAFICA: [[f32; 4]; 4] = [
        [0.0020833, 0.0, 0.0, 0.0],
        [0.0, 0.0027777, 0.0, -0.0000011],
        [0.0, 0.0, -0.0001334, 0.2844334],
        [0.0, 0.0, 0.0, 1.0],
    ];

    /// Los 16 floats de una matriz 4x4 en el orden de memoria del juego.
    fn bytes_de(filas: &[[f32; 4]; 4]) -> Vec<u8> {
        filas
            .iter()
            .flat_map(|f| f.iter().flat_map(|v| v.to_le_bytes()))
            .collect()
    }

    #[test]
    fn las_constantes_dan_la_matriz_del_lote_antes_que_v_por_p() {
        // Bloque 26: la `mvp` del lote sale de los 16 floats de `c0..c3` tal como vinieron, sin
        // transponer, y manda sobre la `V·P` aunque ésta también esté.
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        r.set_constants(0, 0, 4, &bytes_de(&ORTOGRAFICA));
        un_frame_de_un_dibujo(&mut plan, &mut r);
        let mut proj = identidad();
        proj[10] = 1.0;
        for (estado, m) in [(2u32, identidad()), (3, proj)] {
            let bytes = como_bytes(&m);
            plan.ejecutar(&Cmd::SetTransform {
                device: 1,
                state: estado,
                matrix: Data::Bytes(&bytes),
            });
        }
        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 1);
        assert!(lote.matriz_del_juego, "es del juego");
        assert!(lote.de_constantes, "salió de c0..c3, no de la V·P");
        let esperado: [f32; 16] = std::array::from_fn(|i| ORTOGRAFICA[i / 4][i % 4]);
        assert_eq!(
            lote.dibujos[0].mvp, esperado,
            "las constantes, en el orden de memoria"
        );
    }

    #[test]
    fn constantes_en_cero_o_no_finitas_vuelven_a_v_por_p() {
        // Bloque 26: si las constantes no sirven (todas en cero o algún valor no finito), el lote
        // no se queda con una matriz rota: vuelve a la `V·P` del juego.
        let mut con_nan = ORTOGRAFICA;
        con_nan[0] = [f32::NAN, 0.0, 0.0, 0.0];
        for (nombre, filas) in [("en cero", [[0f32; 4]; 4]), ("no finita", con_nan)] {
            let mut plan = Plan::new();
            let mut r = Recorder::new();
            r.set_constants(0, 0, 4, &bytes_de(&filas));
            un_frame_de_un_dibujo(&mut plan, &mut r);
            let mut proj = [0f32; 16];
            proj[0] = 0.5;
            proj[5] = 0.5;
            proj[15] = 1.0;
            for (estado, m) in [(2u32, identidad()), (3, proj)] {
                let bytes = como_bytes(&m);
                plan.ejecutar(&Cmd::SetTransform {
                    device: 1,
                    state: estado,
                    matrix: Data::Bytes(&bytes),
                });
            }
            let lote = plan.lote(64);
            assert!(!lote.de_constantes, "{nombre}: no usa las constantes");
            assert!(lote.matriz_del_juego, "{nombre}: la del juego es la V·P");
            assert_eq!(
                lote.dibujos[0].mvp, proj,
                "{nombre}: la vista es identidad, así que V·P es P"
            );
        }
    }

    #[test]
    fn con_una_sola_transformada_el_lote_usa_la_caja() {
        // Bloque 23: si el juego no manda las tres, el lote no inventa la matriz: vuelve a la caja
        // de respaldo de la 3.2e y el log lo dice.
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        un_frame_de_un_dibujo(&mut plan, &mut r);
        let bytes = como_bytes(&identidad());
        plan.ejecutar(&Cmd::SetTransform {
            device: 1,
            state: 256,
            matrix: Data::Bytes(&bytes),
        });
        let (llegadas, t) = plan.transformadas();
        assert_eq!(llegadas, 1);
        assert!(!t.las_tres());
        let lote = plan.lote(64);
        assert!(!lote.matriz_del_juego);
        assert!(
            (lote.dibujos[0].mvp[0] - 0.35).abs() < 1e-6,
            "la caja otra vez"
        );
    }

    #[test]
    fn una_tira_y_un_abanico_tambien_se_preparan() {
        // Bloque 21: el frame del menú de la 0.20 trae 8 dibujos en `TRIANGLESTRIP`; la topología
        // tiene que llegar al dibujo preparado, porque deko3d dibuja tira y abanico igual que la
        // lista. Los números son los del censo real: `4 índices indexados desde 0`.
        let mut plan = Plan::new();
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        let vertices = vertices_de_prueba();
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        let mut r = Recorder::new();
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(5, 0, 2); // una tira de dos triángulos: 4 vértices
        r.draw(6, 0, 2); // un abanico de dos triángulos: 4 vértices
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });

        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 2, "tira y abanico se preparan");
        assert_eq!(lote.no_preparados, 0, "no queda ninguno afuera");
        assert_eq!(lote.dibujos[0].primitiva, 5, "D3DPT_TRIANGLESTRIP");
        assert_eq!(
            lote.dibujos[0].count, 4,
            "dos primitivas son cuatro vértices"
        );
        assert_eq!(lote.dibujos[1].primitiva, 6, "D3DPT_TRIANGLEFAN");
        assert_eq!(lote.dibujos[1].count, 4);
        assert_eq!(lote.dibujos[0].caja, [-2.0, -1.0, 2.0, 3.0]);

        // Una tira de una sola primitiva son tres vértices; sin primitivas no hay triángulo.
        let mut r = Recorder::new();
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(5, 0, 1);
        let packets = r.packets().to_vec();
        let mut plan = Plan::new();
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });
        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 1, "la tira de una primitiva sirve");
        assert_eq!(lote.dibujos[0].count, 3, "una primitiva son tres vértices");
    }

    #[test]
    fn el_rect_del_scissor_sale_como_ancho_y_alto() {
        // Bloque 19: el juego manda `SetScissorRect` como `RECT` (left, top, right, bottom) y el
        // dibujo tiene que salir con x/y/ancho/alto. Los números son los del log de la 0.18.
        let mut plan = Plan::new();
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        let vertices = vertices_de_prueba();
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        let mut r = Recorder::new();
        r.set_render_state(174, 1); // D3DRS_SCISSORTESTENABLE
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.set_scissor([415, 156, 615, 324]);
        r.draw(4, 0, 1);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });

        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 1, "el Draw del frame sirve");
        let d = &lote.dibujos[0];
        assert_eq!(d.scissor, [415, 156, 200, 168], "RECT 415,156,615,324");
        assert!(d.scissor_test, "el test del scissor está prendido");
    }

    #[test]
    fn el_lote_trae_todos_los_dibujos_con_su_estado() {
        let mut plan = Plan::new();
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        let vertices = vertices_de_prueba();
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        let mut r = Recorder::new();
        r.set_render_state(27, 1); // D3DRS_ALPHABLENDENABLE
        r.set_render_state(22, 2); // D3DRS_CULLMODE: CW
        r.set_render_state(174, 1); // D3DRS_SCISSORTESTENABLE
        r.set_viewport([10, 20, 640, 360, 0f32.to_bits(), 1f32.to_bits()]);
        // Bloque 19: el scissor llega como `RECT` (l, t, r, b), no como ancho/alto.
        r.set_scissor([10, 20, 650, 380]);
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(4, 0, 1);
        r.draw(4, 0, 1);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });

        let lote = plan.lote(64);
        assert_eq!(lote.dibujos.len(), 2, "los dos Draw del frame");
        let d = &lote.dibujos[0];
        assert_eq!(d.viewport, [10, 20, 640, 360, 0, 1f32.to_bits()]);
        assert_eq!(d.scissor, [10, 20, 640, 360]);
        assert!(d.scissor_test);
        assert!(d.clave.alpha_blend, "el blend sale de la Clave");
        assert_eq!(d.clave.cull, 2, "D3DCULL_CW");
        assert_eq!(d.mvp, lote.dibujos[1].mvp, "una sola matriz para el lote");
        // El tope del lote: con max 1 queda uno y el otro se cuenta aparte.
        let uno = plan.lote(1);
        assert_eq!(uno.dibujos.len(), 1);
        assert_eq!(uno.no_preparados, 1);
    }

    #[test]
    fn un_dibujo_sin_uv_o_sin_bytes_no_se_elige() {
        let mut plan = Plan::new();
        plan.ejecutar(&Cmd::CreateBuffer {
            device: 1,
            buffer: 0x3000,
            index: false,
            length: 80,
            usage: 0,
            format: 0x102,
            pool: 0,
        });
        // El buffer existe pero no se subió: no hay bytes que dibujar.
        let mut r = Recorder::new();
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(4, 0, 1);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });
        let lote = plan.lote(64);
        assert!(lote.dibujos.is_empty());
        assert_eq!(lote.motivo, "no se guardaron sus vértices");

        // Con bytes pero un FVF sin TEXCOORD, tampoco.
        let vertices = vertices_de_prueba();
        plan.ejecutar(&Cmd::UploadBuffer {
            buffer: 0x3000,
            offset: 0,
            flags: 0,
            data: Data::Bytes(&vertices),
        });
        let mut r = Recorder::new();
        r.set_layout(true, 0x042);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(4, 0, 1);
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        plan.ejecutar(&Cmd::Present {
            device: 1,
            source: None,
            dest: None,
            window: 0,
            dirty: false,
            model: 0,
            frame: 0,
        });
        let lote = plan.lote(64);
        assert!(lote.dibujos.is_empty());
        assert_eq!(lote.motivo, "el layout no dice posición y UV");
    }

    #[test]
    fn la_cuenta_de_primitivas_del_dibujo_se_vuelve_en_vertices() {
        // Bloque 20: el paquete trae `PrimitiveCount` de Direct3D 9; el dibujo guarda índices. Los
        // números del quad del menú que se vio en la 0.19: 2 primitivas y 4 vértices son 6 índices.
        use crate::render::estado::vertices_de;
        assert_eq!(vertices_de(4, 2), 6, "dos triángulos");
        assert_eq!(vertices_de(4, 1), 3);
        assert_eq!(vertices_de(2, 3), 6, "tres líneas");
        assert_eq!(vertices_de(3, 3), 4, "una tira de tres líneas");
        assert_eq!(vertices_de(1, 5), 5, "cinco puntos");
        assert_eq!(vertices_de(5, 2), 4, "una tira de dos triángulos");
        assert_eq!(vertices_de(6, 2), 4, "un abanico de dos triángulos");
        assert_eq!(
            vertices_de(5, 0),
            0,
            "sin primitivas, la tira no ocupa vértices"
        );
        assert_eq!(vertices_de(6, 0), 0, "ni el abanico");
        assert_eq!(vertices_de(3, 0), 0, "ni la tira de líneas");
        assert_eq!(vertices_de(9, 4), 0, "un tipo que no es de Direct3D 9");

        // Y el `Plan` guarda la cuenta ya convertida, no las primitivas.
        let mut plan = Plan::new();
        let mut r = Recorder::new();
        r.set_layout(true, 0x102);
        r.set_stream(0, 0x3000, 0, 20);
        r.draw(4, 0, 2); // dos triángulos: 6 índices
        let packets = r.packets().to_vec();
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&packets),
        });
        let d = &plan.dibujos()[0];
        assert_eq!(d.count, 6, "2 primitivas de TRIANGLELIST son 6 índices");
        assert_eq!(d.vertices, 6);
    }

    #[test]
    fn un_chunk_roto_se_cuenta_y_no_rompe_el_plan() {
        let mut plan = Plan::new();
        let roto = [0xFFu8; 8];
        plan.ejecutar(&Cmd::Packets {
            device: 1,
            packets: Data::Bytes(&roto),
        });
        assert_eq!(plan.objetos().rechazos, 1);
        assert!(plan.dibujos().is_empty());
    }

    #[test]
    fn el_viewport_del_juego_se_centra_en_la_pantalla_de_la_consola() {
        // Bloque 27: el juego dibuja 640x480 y la consola presenta 1280x720: factor x1,50 y 160 px
        // de aire a cada lado, que es lo que se venía viendo recortado en el cuadrante.
        let e = escala_de_pantalla([1280, 720]);
        assert_eq!(
            e,
            Escala {
                factor: 1.5,
                x: 160.0,
                y: 0.0
            }
        );
        assert_eq!(e.medida(), [960, 720]);
        let planos = [0u32, 1f32.to_bits()];
        assert_eq!(
            viewport_a_pantalla([0, 0, 640, 480, planos[0], planos[1]], e),
            [160, 0, 960, 720, planos[0], planos[1]],
            "el viewport del juego va centrado y con los planos intactos"
        );
        assert_eq!(scissor_a_pantalla([0, 0, 640, 480], e), [160, 0, 960, 720]);
        // Una sub-ventana del juego se mueve con el mismo factor.
        assert_eq!(
            scissor_a_pantalla([320, 240, 320, 240], e),
            [640, 360, 480, 360]
        );
    }

    #[test]
    fn sin_pantalla_o_con_la_misma_medida_no_se_escala() {
        // Sin swapchain (o con un tamaño en cero) el viewport sale tal cual; en una pantalla
        // exactamente 640x480 tampoco hay nada que escalar.
        for pantalla in [[0, 0], [640, 480]] {
            let e = escala_de_pantalla(pantalla);
            assert_eq!(e.factor, 1.0, "{pantalla:?}: factor 1");
            assert_eq!(
                viewport_a_pantalla([0, 0, 640, 480, 0, 1f32.to_bits()], e)[0..4],
                [0, 0, 640, 480]
            );
        }
    }

    #[test]
    fn una_pantalla_mas_alta_que_4_3_se_centra_en_vertical() {
        // 1600x1200 es 4:3 exacto (x2,50); 1280x1024 no: manda el ancho y sobra aire arriba y abajo.
        assert_eq!(
            escala_de_pantalla([1600, 1200]),
            Escala {
                factor: 2.5,
                x: 0.0,
                y: 0.0
            }
        );
        let e = escala_de_pantalla([1280, 1024]);
        assert_eq!(e.factor, 2.0);
        assert_eq!(e.x, 0.0);
        assert_eq!(e.y, 32.0, "(1024 - 960) / 2");
    }
}
