//! La página «Mods» del menú principal: qué mods hay, cuáles están activos y en qué orden.
//!
//! No está en FalloutNV.exe. Se arma con lo que el juego ya tiene: una opción más en la lista
//! principal, la lista de opciones de Settings, sus filas (`lb_item_template`, con su letra) y
//! sus botones. Los sonidos los pone el juego al manejar el mando.
//!
//! Cuatro funciones del menú se envuelven (lo hace el crate `host`): [`agregar_opcion`] va después
//! de `CreateMenuElements`, [`clic`] antes de `DoClick`, [`cuadro`] después de `DoIdle` y
//! [`volver`] antes de `ChooseSettings`, que es también adonde «Back» lleva desde una página de
//! opciones.
//!
//! Cada cambio se guarda en el momento, con un aviso corto, y vale desde el próximo arranque.

use engine_core::{args, Engine};
use mods_carpeta::Lista;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// La función de la opción «Mods». No es del juego: queda fuera de su imagen.
pub const ABRIR: u32 = 0x7ff0_0d50;
/// `StartMenu::ChooseSettings`.
pub const ELEGIR_SETTINGS: u32 = 0x007d_0700;

const START_MENU: u32 = 0x011d_aac0;
const OPCIONES: u32 = 0x011d_ab88;

const OPERATOR_NEW: u32 = 0x0040_1000;
const ARRAY_ADD: u32 = 0x007c_b2e0;
const OPCION_NUEVA: u32 = 0x007c_e620;
const TEXTO_DE_AJUSTE: u32 = 0x0040_3df0;
const MENU_FLAGS_TEST: u32 = 0x004a_4080;
const MANDO_ACTIVO: u32 = 0x004b_71d0;
const MENSAJE: u32 = 0x0070_3e80;
const LLENAR_OPCIONES: u32 = 0x007d_42b0;
const FADE: u32 = 0x007d_61e0;
const LISTA_AGREGAR: u32 = 0x007d_6ff0;
const LISTA_HABILITAR: u32 = 0x007d_74f0;
const LISTA_HABILITADA: u32 = 0x007d_7580;
const LISTA_DESMARCAR: u32 = 0x007d_7b50;
const LISTA_RESALTADA: u32 = 0x007a_1910;

const TILE_SET_INT: u32 = 0x0070_0320;
const TILE_GET_FLOAT: u32 = 0x00a0_11b0;
const TILE_SET_STRING: u32 = 0x00a0_1350;
const TILE_HIJO: u32 = 0x00a0_3da0;
const TILE_RASGO: u32 = 0x00a0_0940;
const TILE_VALOR: u32 = 0x00a0_1000;
const VALOR_ACCION_NUMERO: u32 = 0x00a0_9080;
const VALOR_ACCION_RASGO: u32 = 0x00a0_9130;
const VALOR_CALCULAR: u32 = 0x00a0_9410;

const FADE_VALOR: u32 = 0x0101_2054;
const FADE_ALPHA: u32 = 0x8000_0000;
/// «lb_item_template»: la fila con la letra 7 del juego.
const PLANTILLA_FILA: u32 = 0x0107_6e94;
/// «ListItemText»: el texto de la fila.
const TEXTO_FILA: u32 = 0x0107_5760;
/// El texto de `main_version`, que el juego sólo muestra con la ayuda.
const TEXTO_VERSION: u32 = 0x0107_6e68;

const AJUSTE_DEVICE: u32 = 0x011d_2070;
const AJUSTE_DEFAULTS: u32 = 0x011d_42f4;
const AJUSTE_OK: u32 = 0x011d_38b8;

// Dentro del menú.
const LISTA_PRINCIPAL: u32 = 0x84;
const LISTA_OPCIONES: u32 = 0x114;
const BOTON_SUBIR: u32 = 0x38; // «Defaults», X
const BOTON_VOLVER: u32 = 0x3c;
const BOTON_BAJAR: u32 = 0x64; // «Device», Y
const BOTON_ALTERNAR: u32 = 0x7c; // «Redeem code», sin uso en el juego
/// «main_version»: abajo a la izquierda. Lo usa el aviso mientras la página está abierta.
const VERSION: u32 = 0x50;
const TILES: u32 = 0x28;
/// El menú está ocupado y `DoClick` no atiende.
const OCUPADO: u32 = 0x400;
/// Con esto el código 0 no cierra nada.
const SIN_CERRAR: u32 = 0x10_0000;

const VISIBLE: u32 = 0xfa3;
const ALPHA: u32 = 0xfa9;
const TARGET: u32 = 0xfaf;
const FONT: u32 = 0xfb9;
const STRING: u32 = 0xfc4;
const USER_0: u32 = 0x1004;
const USER_1: u32 = 0x1005;
const USER_2: u32 = 0x1006;
const USER_3: u32 = 0x1007;

const RESTAR: u32 = 0x7d2;
const MINIMO: u32 = 0x7d5;
const MAXIMO: u32 = 0x7d6;

// Los códigos de `DoClick`.
const CLIC_CERRAR: i32 = 0;
const CLIC_SUBIR: i32 = 4;
const CLIC_VOLVER: i32 = 5;
const CLIC_BAJAR: i32 = 0xf;
const CLIC_ALTERNAR: i32 = 21;

const ACTIVO: i32 = 255;
const APAGADO: i32 = 127;
/// Lo que entra en el ancho de la lista.
const LARGO: usize = 38;

const AVISO: &str = "Changes to your mods will take effect the next time you start the game.";
const AVISO_ERROR: &str = "Your changes to the mods could not be saved.";

/// El aviso corto que sale con cada cambio y el ícono que lo acompaña en la fila.
const GUARDADO: &str = "Mods saved";
const NO_GUARDADO: &str = "Mods could not be saved";
const ICONO_BIEN: &str = r"Interface\Icons\Message Icons\glow_message_vaultboy_very_happy.dds";
const ICONO_MAL: &str = r"Interface\Icons\Message Icons\glow_message_vaultboy_sad.dds";
const DURACION: Duration = Duration::from_millis(2500);
/// La letra de la lista y la que `main_version` trae.
const LETRA_LISTA: i32 = 7;
const LETRA_VERSION: i32 = 3;
/// `user0` de la fila: 0 nada, 2 el ícono de `user1`.
const CON_ICONO: i32 = 2;

static ESTADO: Mutex<Estado> = Mutex::new(Estado::nuevo());

/// La página abierta. `opciones` y `textos` son memoria del juego que se vuelve a usar.
struct Estado {
    abierta: Option<Pagina>,
    opciones: Vec<u32>,
    textos: Vec<(&'static str, u32)>,
}

struct Pagina {
    menu: u32,
    lista: Lista,
    antes: Vec<(String, bool)>,
    /// Si lo último que cambió quedó escrito.
    guardado: bool,
    /// El aviso que se ve: hasta cuándo y en qué fila está el ícono.
    aviso: Option<(Instant, u32)>,
    filas: Vec<u32>,
    /// El `user0` que tenían los botones de subir y bajar.
    previos: [f32; 2],
}

impl Estado {
    const fn nuevo() -> Estado {
        Estado { abierta: None, opciones: Vec::new(), textos: Vec::new() }
    }
}

/// Trabaja con el estado afuera del candado: el juego puede volver a entrar acá.
fn con_estado<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    let tomar = || ESTADO.lock().unwrap_or_else(PoisonError::into_inner);
    let mut s = std::mem::replace(&mut *tomar(), Estado::nuevo());
    let r = f(&mut s);
    *tomar() = s;
    r
}

/// Después de `CreateMenuElements`: agrega «Mods» debajo de «Settings», sólo en el menú principal
/// y sólo si se preparó la carpeta (`mods_carpeta::instalar`).
pub fn agregar_opcion(e: &mut Engine) {
    if mods_carpeta::instalada() {
        con_estado(|s| s.agregar_opcion(e));
    }
}

/// La opción «Mods» ([`ABRIR`]).
pub fn abrir(e: &mut Engine) {
    if let Some(lista) = Lista::actual() {
        con_estado(|s| s.abrir(e, lista));
    }
}

/// Antes de `DoClick`: `true` si el clic era de la página y ya se atendió.
pub fn clic(e: &mut Engine, menu: u32, codigo: i32, tile: u32) -> bool {
    con_estado(|s| s.clic(e, menu, codigo, tile))
}

/// Después de `DoIdle`, en cada cuadro del menú: saca el aviso cuando pasó su tiempo.
pub fn cuadro(e: &mut Engine) {
    con_estado(|s| s.cuadro(e, Instant::now()));
}

/// Antes de `ChooseSettings`: `true` si se salía de la página, ya cerrada.
pub fn volver(e: &mut Engine) -> bool {
    con_estado(|s| s.volver(e))
}

impl Estado {
    fn agregar_opcion(&mut self, e: &mut Engine) {
        // El menú es nuevo: lo que hubiera de otro ya no existe.
        self.abierta = None;
        let bloque = e.call(OPERATOR_NEW, &args![0x10u32]).u32();
        if bloque == 0 {
            return;
        }
        let texto = self.texto(e, "Mods");
        e.call(OPCION_NUEVA, &args![bloque, texto, ABRIR, 1u32]);
        e.with_stack(4, |e, celda| {
            e.mem.set_u32(celda.addr(), bloque);
            e.call(ARRAY_ADD, &args![OPCIONES, celda]);
        });
        let datos = e.mem.u32(OPCIONES + 4);
        let cantidad = e.mem.u32(OPCIONES + 8);
        let todas: Vec<u32> = (0..cantidad).map(|i| e.mem.u32(datos + 4 * i)).collect();
        if todas.last() != Some(&bloque) {
            return;
        }
        let settings = todas.iter().position(|&o| o != 0 && e.mem.u32(o + 8) == ELEGIR_SETTINGS);
        if let Some(i) = settings {
            let mut orden = todas;
            orden[i + 1..].rotate_right(1);
            for (i, o) in (0u32..).zip(orden) {
                e.mem.set_u32(datos + 4 * i, o);
            }
        }
    }

    fn abrir(&mut self, e: &mut Engine, lista: Lista) {
        let menu = e.global::<u32>(START_MENU);
        if menu == 0 {
            return;
        }
        // Modo 0: ninguna opción del juego. Vacía la lista, la habilita y la muestra.
        e.call(LLENAR_OPCIONES, &args![menu, 0u32]);
        let vacio = self.texto(e, "");
        while self.opciones.len() < lista.entradas.len() {
            let bloque = e.call(OPERATOR_NEW, &args![0x10u32]).u32();
            if bloque == 0 {
                break;
            }
            // Una opción de verdad: el juego le pregunta el tipo. Sin función: la atiende `clic`.
            e.call(OPCION_NUEVA, &args![bloque, vacio, 0u32, 0u32]);
            self.opciones.push(bloque);
        }
        let mut filas = Vec::new();
        for (entrada, &opcion) in lista.entradas.iter().zip(&self.opciones) {
            let fila = con_texto(e, &visible(&entrada.nombre), |e, texto| {
                e.call(
                    LISTA_AGREGAR,
                    &args![menu + LISTA_OPCIONES, opcion, texto, 0u32, PLANTILLA_FILA],
                )
                .u32()
            });
            if fila == 0 {
                break;
            }
            set_int(e, fila, USER_0, 0);
            set_int(e, fila, USER_2, brillo(entrada.activo));
            // El gris: el texto no pasa del `user2` de su fila. `_enabled` no sirve, porque una
            // fila deshabilitada no se puede resaltar.
            let hijo = e.call(TILE_HIJO, &args![fila, TEXTO_FILA]).u32();
            if hijo != 0 {
                limitar(e, hijo, ALPHA, MINIMO, (fila, USER_2));
            }
            filas.push(fila);
        }
        let previos = self.poner_botones(e, menu);
        if let Some(&primera) = filas.first() {
            if e.call(MANDO_ACTIVO, &args![]).bool() {
                resaltar(e, menu, primera);
            }
        }
        let antes = foto(&lista);
        self.abierta = Some(Pagina { menu, lista, antes, guardado: true, aviso: None, filas, previos });
    }

    fn poner_botones(&mut self, e: &mut Engine, menu: u32) -> [f32; 2] {
        let mut previos = [0.0; 2];
        for (i, (boton, texto)) in
            [(BOTON_SUBIR, "Move up"), (BOTON_BAJAR, "Move down")].into_iter().enumerate()
        {
            let tile = e.mem.u32(menu + boton);
            if tile == 0 {
                continue;
            }
            previos[i] = e.call(TILE_GET_FLOAT, &args![tile, USER_0]).f32();
            let texto = self.texto(e, texto);
            set_string(e, tile, texto);
            set_int(e, tile, USER_0, 1);
        }
        let bajar = e.mem.u32(menu + BOTON_BAJAR);
        if bajar != 0 {
            // El juego no deja usar «Device» con el mando: acá sí, mientras `user2` valga 1.
            set_int(e, bajar, USER_2, 1);
            if una_vez(e, bajar) {
                limitar(e, bajar, TARGET, MAXIMO, (bajar, USER_2));
            }
        }
        let alternar = e.mem.u32(menu + BOTON_ALTERNAR);
        if alternar != 0 {
            let texto = self.texto(e, "Toggle");
            set_string(e, alternar, texto);
            let icono = self.rasgo(e, "_xbox_button");
            set_int(e, alternar, icono, 9); // A
            if una_vez(e, alternar) {
                // Un lugar arriba de «Move down».
                let y = self.rasgo(e, "_y");
                let valor = e.call(TILE_VALOR, &args![alternar, y]).u32();
                if valor != 0 {
                    e.call(VALOR_ACCION_NUMERO, &args![valor, RESTAR, 77.0f32]);
                    e.call(VALOR_CALCULAR, &args![valor, 0u32]);
                }
            }
            set_int(e, alternar, VISIBLE, 1);
        }
        fade(e, menu, BOTON_VOLVER, true);
        fade(e, menu, BOTON_ALTERNAR, true);
        previos
    }

    fn clic(&mut self, e: &mut Engine, menu: u32, codigo: i32, tile: u32) -> bool {
        let Some(pagina) = &mut self.abierta else { return false };
        if pagina.menu != menu || codigo == CLIC_VOLVER {
            return false;
        }
        if e.call(MENU_FLAGS_TEST, &args![menu, OCUPADO]).bool() {
            return false;
        }
        if codigo == CLIC_CERRAR && !pagina.filas.contains(&tile) {
            if e.call(MENU_FLAGS_TEST, &args![menu, SIN_CERRAR]).bool() {
                return false;
            }
            // El juego cierra todo el menú: sin aviso, que quedaría encima de otra cosa.
            self.cerrar(e);
            return false;
        }
        if !e.call(LISTA_HABILITADA, &args![menu + LISTA_OPCIONES]).bool() {
            return false;
        }
        let fila = pagina.filas.iter().position(|&f| f == tile);
        // Con el mando manda la fila que se ve resaltada.
        let resaltada = {
            let opcion = e.call(LISTA_RESALTADA, &args![menu + LISTA_OPCIONES]).u32();
            self.opciones.iter().position(|&o| o == opcion).filter(|&i| i < pagina.filas.len())
        };
        if fila.is_some() || codigo == CLIC_ALTERNAR {
            let con_mando = e.call(MANDO_ACTIVO, &args![]).bool();
            let i = if con_mando || fila.is_none() { resaltada.or(fila) } else { fila };
            if let Some(i) = i {
                if pagina.lista.alternar(i) {
                    pagina.pintar(e, i);
                    pagina.guardar();
                    self.avisar(e, i);
                }
            }
            return true;
        }
        if codigo != CLIC_SUBIR && codigo != CLIC_BAJAR {
            return false;
        }
        if let Some(i) = resaltada {
            if let Some(j) = pagina.lista.mover(i, codigo == CLIC_BAJAR) {
                pagina.pintar(e, i);
                pagina.pintar(e, j);
                if let Some(&nueva) = pagina.filas.get(j) {
                    resaltar(e, menu, nueva);
                }
                pagina.guardar();
                self.avisar(e, j);
            }
        }
        true
    }

    /// Muestra que lo último quedó guardado (o que no), con el ícono en la fila `i`.
    fn avisar(&mut self, e: &mut Engine, i: usize) {
        let Some(mut pagina) = self.abierta.take() else { return };
        pagina.sacar_aviso(e);
        let (texto, icono) =
            if pagina.guardado { (GUARDADO, ICONO_BIEN) } else { (NO_GUARDADO, ICONO_MAL) };
        let (texto, icono) = (self.texto(e, texto), self.texto(e, icono));
        let version = e.mem.u32(pagina.menu + VERSION);
        if version != 0 && texto != 0 {
            set_int(e, version, FONT, LETRA_LISTA);
            set_string(e, version, texto);
            set_int(e, version, VISIBLE, 1);
        }
        let fila = pagina.filas.get(i).copied().unwrap_or(0);
        if fila != 0 && icono != 0 {
            e.call(TILE_SET_STRING, &args![fila, USER_1, icono, 1u32]);
            set_int(e, fila, USER_0, CON_ICONO);
        }
        pagina.aviso = Some((Instant::now() + DURACION, fila));
        self.abierta = Some(pagina);
    }

    fn cuadro(&mut self, e: &mut Engine, ahora: Instant) {
        let Some(pagina) = &mut self.abierta else { return };
        if pagina.aviso.is_some_and(|(hasta, _)| ahora >= hasta)
            && e.global::<u32>(START_MENU) == pagina.menu
        {
            pagina.sacar_aviso(e);
        }
    }

    fn volver(&mut self, e: &mut Engine) -> bool {
        let menu = e.global::<u32>(START_MENU);
        if self.abierta.as_ref().is_none_or(|p| p.menu != menu) {
            return false;
        }
        let aviso = self.cerrar(e);
        e.call(LISTA_HABILITAR, &args![menu + LISTA_PRINCIPAL, 1u32]);
        e.call(LISTA_DESMARCAR, &args![menu + LISTA_PRINCIPAL, 1u32]);
        fade(e, menu, BOTON_VOLVER, false);
        if let Some(aviso) = aviso {
            let aviso = self.texto(e, aviso);
            let ok = e.call(TEXTO_DE_AJUSTE, &args![AJUSTE_OK]).u32();
            e.call(
                MENSAJE,
                &args![aviso, 0u32, 0u32, 0u32, 0u32, 0x12u32, 0.0f32, 0.0f32, ok, 0u32],
            );
        }
        true
    }

    /// Guarda si algo cambió y deja los botones como estaban. Devuelve el aviso que corresponde.
    fn cerrar(&mut self, e: &mut Engine) -> Option<&'static str> {
        let mut pagina = self.abierta.take()?;
        pagina.sacar_aviso(e);
        let botones = [(BOTON_SUBIR, AJUSTE_DEFAULTS), (BOTON_BAJAR, AJUSTE_DEVICE)];
        for ((boton, ajuste), previo) in botones.into_iter().zip(pagina.previos) {
            let tile = e.mem.u32(pagina.menu + boton);
            if tile != 0 {
                let texto = e.call(TEXTO_DE_AJUSTE, &args![ajuste]).u32();
                set_string(e, tile, texto);
                set_int(e, tile, USER_0, previo as i32);
            }
        }
        let bajar = e.mem.u32(pagina.menu + BOTON_BAJAR);
        if bajar != 0 {
            set_int(e, bajar, USER_2, 0);
        }
        let alternar = e.mem.u32(pagina.menu + BOTON_ALTERNAR);
        if alternar != 0 {
            set_int(e, alternar, VISIBLE, 0);
        }
        if pagina.guardado && foto(&pagina.lista) == pagina.antes {
            return None;
        }
        // Ya se guardó con cada cambio; si falló, se prueba otra vez.
        Some(if pagina.guardado || pagina.lista.guardar().is_ok() { AVISO } else { AVISO_ERROR })
    }

    /// Un texto fijo en memoria del juego; se pide una sola vez.
    fn texto(&mut self, e: &mut Engine, texto: &'static str) -> u32 {
        if let Some(&(_, donde)) = self.textos.iter().find(|(t, _)| *t == texto) {
            return donde;
        }
        let donde = e.call(OPERATOR_NEW, &args![texto.len() as u32 + 1]).u32();
        if donde != 0 {
            e.mem.set_cstr(donde, texto.as_bytes());
            self.textos.push((texto, donde));
        }
        donde
    }

    /// El número de un rasgo propio de los menús del juego.
    fn rasgo(&mut self, e: &mut Engine, nombre: &'static str) -> u32 {
        let nombre = self.texto(e, nombre);
        e.call(TILE_RASGO, &args![nombre, -1i32]).u32()
    }
}

impl Pagina {
    /// Con cada cambio, como el menú rápido: el juego se puede cerrar desde HOME sin volver atrás.
    fn guardar(&mut self) {
        let hecho = self.lista.guardar();
        if let Err(error) = &hecho {
            eprintln!("mods: no se pudo guardar el orden: {error}");
        }
        self.guardado = hecho.is_ok();
    }

    /// Deja la fila y `main_version` como estaban.
    fn sacar_aviso(&mut self, e: &mut Engine) {
        let Some((_, fila)) = self.aviso.take() else { return };
        if fila != 0 {
            set_int(e, fila, USER_0, 0);
        }
        let version = e.mem.u32(self.menu + VERSION);
        if version != 0 {
            set_int(e, version, VISIBLE, 0);
            set_int(e, version, FONT, LETRA_VERSION);
            set_string(e, version, TEXTO_VERSION);
        }
    }

    /// Pone en la fila `i` el nombre y el color de la entrada `i`.
    fn pintar(&self, e: &mut Engine, i: usize) {
        if let (Some(entrada), Some(&fila)) = (self.lista.entradas.get(i), self.filas.get(i)) {
            con_texto(e, &visible(&entrada.nombre), |e, texto| set_string(e, fila, texto));
            set_int(e, fila, USER_2, brillo(entrada.activo));
        }
    }
}

fn foto(lista: &Lista) -> Vec<(String, bool)> {
    lista.entradas.iter().map(|x| (x.nombre.clone(), x.activo)).collect()
}

fn brillo(activo: bool) -> i32 {
    if activo {
        ACTIVO
    } else {
        APAGADO
    }
}

/// El nombre como lo dibuja la letra del juego (Latin-1), sin la extensión y recortado.
fn visible(nombre: &str) -> Vec<u8> {
    let corto = match nombre.rsplit_once('.') {
        Some((n, x)) if x.eq_ignore_ascii_case("esm") || x.eq_ignore_ascii_case("esp") => n,
        _ => nombre,
    };
    let letra = |c: char| match u32::from(c) {
        n @ (0x20..=0x7e | 0xa1..=0xff) => n as u8,
        _ => b'?',
    };
    let mut v: Vec<u8> = corto.chars().map(letra).collect();
    if v.len() > LARGO {
        v.truncate(LARGO - 3);
        v.extend(b"...");
    }
    v
}

/// Un texto que el juego copia enseguida.
fn con_texto<R>(e: &mut Engine, texto: &[u8], f: impl FnOnce(&mut Engine, u32) -> R) -> R {
    e.with_stack(LARGO as u32 + 2, |e, donde| {
        e.mem.set_cstr(donde.addr(), texto);
        f(e, donde.addr())
    })
}

fn set_int(e: &mut Engine, tile: u32, rasgo: u32, valor: i32) {
    e.call(TILE_SET_INT, &args![tile, rasgo, valor]);
}

fn set_string(e: &mut Engine, tile: u32, texto: u32) {
    e.call(TILE_SET_STRING, &args![tile, STRING, texto, 1u32]);
}

/// Suma a `rasgo` una operación con otro rasgo, que se recalcula sola cuando ese cambia.
fn limitar(e: &mut Engine, tile: u32, rasgo: u32, operacion: u32, con: (u32, u32)) {
    let valor = e.call(TILE_VALOR, &args![tile, rasgo]).u32();
    if valor != 0 {
        e.call(VALOR_ACCION_RASGO, &args![valor, operacion, con.0, con.1]);
        e.call(VALOR_CALCULAR, &args![valor, 0u32]);
    }
}

/// `true` la primera vez para ese tile. La marca vive en él y se va con el menú.
fn una_vez(e: &mut Engine, tile: u32) -> bool {
    let nueva = e.call(TILE_GET_FLOAT, &args![tile, USER_3]).f32() != 1.0;
    if nueva {
        set_int(e, tile, USER_3, 1);
    }
    nueva
}

fn fade(e: &mut Engine, menu: u32, boton: u32, mostrar: bool) {
    let valor = e.global::<f32>(FADE_VALOR);
    let indice = (boton - TILES) / 4;
    e.call(FADE, &args![menu, indice, u32::from(mostrar), FADE_ALPHA, valor]);
}

/// Resalta una fila y corre la lista hasta que se vea.
fn resaltar(e: &mut Engine, menu: u32, fila: u32) {
    e.vcall(menu + LISTA_OPCIONES, 0, &args![fila]);
    e.vcall(menu + LISTA_OPCIONES, 0x10, &args![]);
}

#[cfg(test)]
mod pruebas;
