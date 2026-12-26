//! La página contra un menú de mentira: tiles, listas y textos anotados por dobles.
use super::*;
use engine_core::abi::{Ret, RetVal};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

engine_core::assemble!();

const TABLA: u32 = 0x0107_706c;
const RESALTAR: u32 = 0x007d_7670;
const DESPLAZAR: u32 = 0x007a_5e70;

#[derive(Default)]
struct Mundo {
    numeros: HashMap<(u32, u32), i32>,
    textos: HashMap<(u32, u32), Vec<u8>>,
    filas: Vec<(u32, u32)>,
    resaltada: u32,
    /// (operación, tile, rasgo) por valor.
    acciones: Vec<(u32, u32, u32)>,
    fades: Vec<(u32, u32)>,
    mensajes: Vec<Vec<u8>>,
    desplazada: u32,
    banderas: u32,
    raton: bool,
    habilitadas: HashSet<u32>,
    siguiente: u32,
}

type M = Rc<RefCell<Mundo>>;

fn doble(e: &mut Engine, m: &M, a: u32, mut f: impl FnMut(&mut Engine, &mut Mundo, &[u32]) -> u32 + 'static) {
    let m = m.clone();
    e.register_double(a, move |e, a| RetVal::into_ret(f(e, &mut m.borrow_mut(), a)));
}

struct Prueba {
    e: Engine,
    m: M,
    s: Estado,
    menu: u32,
    dir: PathBuf,
}

impl Drop for Prueba {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn cstr(e: &Engine, a: u32) -> Vec<u8> {
    (a..).map(|a| e.mem.u8(a)).take_while(|&b| b != 0).collect()
}

fn mundo(nombre: &str) -> Prueba {
    let dir = std::env::temp_dir().join(format!("menu-mods-{}-{nombre}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Data")).unwrap();
    std::fs::create_dir_all(dir.join("mods")).unwrap();
    std::fs::write(dir.join("Data/FalloutNV.esm"), b"").unwrap();
    for x in ["Aaa", "Bbb", "Ccc"] {
        std::fs::create_dir_all(dir.join("mods").join(x)).unwrap();
    }
    let mut e = Engine::new_untyped_for_test();
    let m: M = Rc::default();
    m.borrow_mut().siguiente = 0x100;
    for a in [START_MENU, OPCIONES, FADE_VALOR, TEXTO_VERSION] {
        e.map(a & !0xfff, 0x1000);
    }
    e.mem.set_cstr(TEXTO_VERSION, b"1.4");
    e.put_vtable(TABLA, &[RESALTAR, 0, 0, 0, DESPLAZAR]);
    let menu = e.mem.alloc(0x400);
    e.mem.set_u32(START_MENU, menu);
    e.mem.set_u32(menu + LISTA_OPCIONES, TABLA);
    for (i, b) in [BOTON_SUBIR, BOTON_VOLVER, BOTON_BAJAR, BOTON_ALTERNAR].into_iter().enumerate() {
        e.mem.set_u32(menu + b, 0x10 + i as u32);
    }
    e.mem.set_u32(menu + VERSION, 0x20);
    e.register_double(OPERATOR_NEW, |e, a| {
        let n = a[0];
        RetVal::into_ret(e.mem.alloc(n))
    });
    doble(&mut e, &m, OPCION_NUEVA, |e, _, a| {
        for i in 1..4 {
            e.mem.set_u32(a[0] + 4 * i, a[i as usize]);
        }
        a[0]
    });
    doble(&mut e, &m, ARRAY_ADD, |e, _, a| {
        let n = e.mem.u32(a[0] + 8);
        let donde = e.mem.u32(a[0] + 4) + 4 * n;
        let valor = e.mem.u32(a[1]);
        e.mem.set_u32(donde, valor);
        e.mem.set_u32(a[0] + 8, n + 1);
        0
    });
    // El texto de un ajuste: una letra que lo distingue.
    e.register_double(TEXTO_DE_AJUSTE, |e, a| {
        let t = e.mem.alloc(8);
        let c = match a[0] {
            AJUSTE_DEVICE => b"Device".as_slice(),
            AJUSTE_DEFAULTS => b"Default",
            _ => b"OK",
        };
        e.mem.set_cstr(t, c);
        RetVal::into_ret(t)
    });
    doble(&mut e, &m, MENU_FLAGS_TEST, |_, m, a| u32::from(m.banderas & a[1] != 0));
    doble(&mut e, &m, MANDO_ACTIVO, |_, m, _| u32::from(!m.raton));
    doble(&mut e, &m, MENSAJE, |e, m, a| {
        assert_eq!(a.len(), 10);
        m.mensajes.push(cstr(e, a[0]));
        0
    });
    doble(&mut e, &m, LLENAR_OPCIONES, |_, m, a| {
        assert_eq!(a[1], 0);
        m.filas.clear();
        m.resaltada = 0;
        m.habilitadas.insert(a[0] + LISTA_OPCIONES);
        0
    });
    doble(&mut e, &m, FADE, |_, m, a| {
        m.fades.push((a[1], a[2]));
        0
    });
    doble(&mut e, &m, LISTA_AGREGAR, |e, m, a| {
        assert_eq!(a[4], PLANTILLA_FILA);
        let tile = m.siguiente;
        m.siguiente += 1;
        m.filas.push((tile, a[1]));
        m.textos.insert((tile, STRING), cstr(e, a[2]));
        tile
    });
    doble(&mut e, &m, LISTA_HABILITAR, |_, m, a| {
        m.habilitadas.insert(a[0]);
        0
    });
    doble(&mut e, &m, LISTA_HABILITADA, |_, m, a| u32::from(m.habilitadas.contains(&a[0])));
    doble(&mut e, &m, LISTA_DESMARCAR, |_, _, _| 0);
    doble(&mut e, &m, LISTA_RESALTADA, |_, m, _| {
        m.filas.iter().find(|f| f.0 == m.resaltada).map_or(0, |f| f.1)
    });
    doble(&mut e, &m, RESALTAR, |_, m, a| {
        m.resaltada = a[1];
        1
    });
    doble(&mut e, &m, DESPLAZAR, |_, m, _| {
        m.desplazada = m.resaltada;
        0
    });
    doble(&mut e, &m, TILE_SET_INT, |_, m, a| {
        m.numeros.insert((a[0], a[1]), a[2] as i32);
        0
    });
    let n = m.clone();
    e.register_double(TILE_GET_FLOAT, move |_, a| -> Ret {
        RetVal::into_ret(n.borrow().numeros.get(&(a[0], a[1])).map_or(0.0f32, |&v| v as f32))
    });
    doble(&mut e, &m, TILE_SET_STRING, |e, m, a| {
        m.textos.insert((a[0], a[1]), cstr(e, a[2]));
        0
    });
    doble(&mut e, &m, TILE_HIJO, |_, _, a| a[0] + 0x1000);
    doble(&mut e, &m, TILE_RASGO, |e, _, a| 0x2700 + cstr(e, a[0]).len() as u32);
    doble(&mut e, &m, TILE_VALOR, |_, _, a| (a[0] << 16) | a[1]);
    doble(&mut e, &m, VALOR_ACCION_NUMERO, |_, m, a| {
        m.acciones.push((a[1], a[0], a[2]));
        0
    });
    doble(&mut e, &m, VALOR_ACCION_RASGO, |_, m, a| {
        m.acciones.push((a[1], a[2], a[3]));
        0
    });
    doble(&mut e, &m, VALOR_CALCULAR, |_, _, _| 0);
    Prueba { e, m, s: Estado::nuevo(), menu, dir }
}

impl Prueba {
    fn leer(&self) -> Lista {
        Lista::leer(&self.dir.join("Data"), Path::new(&self.dir.join("plugins.txt")))
    }
    fn abrir(&mut self) {
        let l = self.leer();
        self.s.abrir(&mut self.e, l);
    }
    fn clic(&mut self, codigo: i32, tile: u32) -> bool {
        self.s.clic(&mut self.e, self.menu, codigo, tile)
    }
    fn fila(&self, nombre: &str) -> usize {
        let m = self.m.borrow();
        m.filas.iter().position(|f| m.textos[&(f.0, STRING)] == nombre.as_bytes()).unwrap()
    }
    fn tile(&self, nombre: &str) -> u32 {
        let i = self.fila(nombre);
        self.m.borrow().filas[i].0
    }
    fn resaltar(&mut self, nombre: &str) {
        let t = self.tile(nombre);
        self.m.borrow_mut().resaltada = t;
    }
    fn numero(&self, tile: u32, rasgo: u32) -> i32 {
        self.m.borrow().numeros.get(&(tile, rasgo)).copied().unwrap_or(0)
    }
    fn texto(&self, tile: u32) -> Vec<u8> {
        self.m.borrow().textos[&(tile, STRING)].clone()
    }
}

#[test]
fn la_opcion_queda_debajo_de_settings_y_solo_en_el_menu_principal() {
    let mut p = mundo("opcion");
    let datos = p.e.mem.alloc(0x40);
    p.e.mem.set_u32(OPCIONES + 4, datos);
    p.e.mem.set_u32(OPCIONES + 8, 4);
    let mut antes = Vec::new();
    for (i, f) in [1u32, ELEGIR_SETTINGS, 3, 4].into_iter().enumerate() {
        let o = p.e.mem.alloc(0x10);
        p.e.mem.set_u32(o + 8, f);
        p.e.mem.set_u32(datos + 4 * i as u32, o);
        antes.push(o);
    }
    p.s.agregar_opcion(&mut p.e);
    let ahora: Vec<u32> = (0..5).map(|i| p.e.mem.u32(datos + 4 * i)).collect();
    assert_eq!([ahora[0], ahora[1], ahora[3], ahora[4]], antes[..]);
    let nueva = ahora[2];
    assert_eq!(cstr(&p.e, p.e.mem.u32(nueva + 4)), b"Mods");
    assert_eq!((p.e.mem.u32(nueva + 8), p.e.mem.u32(nueva + 0xc)), (ABRIR, 1));
}

#[test]
fn abre_con_los_nombres_el_gris_y_los_botones() {
    let mut p = mundo("abrir");
    p.abrir();
    assert_eq!(p.fila("FalloutNV"), 0);
    assert_eq!(p.numero(p.tile("FalloutNV"), USER_2), ACTIVO);
    assert_eq!(p.numero(p.tile("Aaa"), USER_2), APAGADO, "un mod nuevo empieza apagado");
    assert_eq!(p.m.borrow().resaltada, p.tile("FalloutNV"));
    let minimos = p.m.borrow().acciones.iter().filter(|a| a.0 == MINIMO).count();
    assert_eq!(minimos, 4);
    assert_eq!(p.texto(0x10), b"Move up");
    assert_eq!(p.texto(0x12), b"Move down");
    assert_eq!(p.texto(0x13), b"Toggle");
    assert_eq!((p.numero(0x10, USER_0), p.numero(0x12, USER_0), p.numero(0x13, VISIBLE)), (1, 1, 1));
    assert_eq!(p.m.borrow().fades, [(5, 1), (21, 1)]);
}

#[test]
fn a_alterna_la_resaltada_y_falloutnv_no_se_apaga() {
    let mut p = mundo("alternar");
    p.abrir();
    let (base, bbb) = (p.tile("FalloutNV"), p.tile("Bbb"));
    p.resaltar("Bbb");
    // Con el mando cuenta la resaltada aunque el juego mande otra fila.
    assert!(p.clic(-1, base));
    assert_eq!((p.numero(bbb, USER_2), p.numero(base, USER_2)), (ACTIVO, ACTIVO));
    assert!(p.clic(CLIC_ALTERNAR, 0x13));
    assert_eq!(p.numero(bbb, USER_2), APAGADO);
    p.resaltar("FalloutNV");
    assert!(p.clic(-1, base));
    assert_eq!(p.numero(base, USER_2), ACTIVO);
    // Con el ratón, la que se toca.
    p.m.borrow_mut().raton = true;
    assert!(p.clic(-1, bbb));
    assert_eq!(p.numero(bbb, USER_2), ACTIVO);
}

#[test]
fn mover_lleva_el_nombre_el_color_y_el_resaltado() {
    let mut p = mundo("mover");
    p.abrir();
    p.resaltar("Aaa");
    p.clic(CLIC_ALTERNAR, 0);
    let i = p.fila("Aaa");
    assert!(p.clic(CLIC_BAJAR, 0x12));
    assert_eq!((p.fila("Aaa"), p.fila("Bbb")), (i + 1, i));
    assert_eq!(p.numero(p.tile("Aaa"), USER_2), ACTIVO);
    assert_eq!(p.numero(p.tile("Bbb"), USER_2), APAGADO);
    assert_eq!(p.m.borrow().resaltada, p.tile("Aaa"));
    assert_eq!(p.m.borrow().desplazada, p.tile("Aaa"));
    assert!(p.clic(CLIC_SUBIR, 0x10));
    assert_eq!(p.fila("Aaa"), i);
    // Arriba está FalloutNV: no pasa, y el clic igual es nuestro.
    assert!(p.clic(CLIC_SUBIR, 0x10));
    assert_eq!((p.fila("FalloutNV"), p.fila("Aaa")), (0, i));
}

/// El juego se puede cerrar desde HOME sin volver atrás: el cambio ya tiene que estar escrito.
#[test]
fn cada_cambio_queda_guardado_sin_salir_de_la_pagina() {
    let mut p = mundo("en-el-momento");
    p.abrir();
    p.resaltar("Aaa");
    let aaa = p.tile("Aaa");
    assert!(p.clic(-1, aaa));
    let estado = |p: &Prueba| -> Vec<(String, bool)> { foto(&p.leer()) };
    assert!(estado(&p).contains(&("Aaa".to_string(), true)));
    let i = p.fila("Aaa");
    p.clic(CLIC_BAJAR, 0x12);
    assert_eq!(estado(&p)[i + 1], ("Aaa".to_string(), true));
    assert!(p.s.abierta.is_some());
}

#[test]
fn el_aviso_de_guardado_sale_y_se_va_solo() {
    let mut p = mundo("aviso");
    p.abrir();
    let ve = |p: &Prueba| (p.numero(0x20, VISIBLE), p.numero(0x20, FONT));
    p.resaltar("FalloutNV");
    p.clic(CLIC_ALTERNAR, 0);
    assert_eq!(ve(&p), (0, 0), "nada cambió: sin aviso");
    p.resaltar("Aaa");
    p.clic(CLIC_ALTERNAR, 0);
    let vieja = p.tile("Aaa");
    assert_eq!((ve(&p), p.texto(0x20)), ((1, LETRA_LISTA), GUARDADO.as_bytes().to_vec()));
    assert_eq!(p.numero(vieja, USER_0), CON_ICONO);
    assert_eq!(p.m.borrow().textos[&(vieja, USER_1)], ICONO_BIEN.as_bytes());
    // El ícono sigue al mod, y el tiempo empieza de nuevo.
    p.clic(CLIC_BAJAR, 0x12);
    let nueva = p.tile("Aaa");
    assert_eq!((p.numero(vieja, USER_0), p.numero(nueva, USER_0)), (0, CON_ICONO));
    let ahora = Instant::now();
    p.s.cuadro(&mut p.e, ahora);
    assert_eq!(ve(&p).0, 1);
    p.s.cuadro(&mut p.e, ahora + DURACION);
    assert_eq!((ve(&p), p.texto(0x20)), ((0, LETRA_VERSION), b"1.4".to_vec()));
    assert_eq!((p.numero(nueva, USER_0), p.numero(nueva, USER_2)), (0, ACTIVO));
    // Volver antes de tiempo también lo saca.
    p.clic(CLIC_ALTERNAR, 0);
    p.s.volver(&mut p.e);
    assert_eq!((ve(&p).0, p.numero(nueva, USER_0)), (0, 0));
}

#[test]
fn si_no_se_puede_guardar_el_aviso_lo_dice() {
    let mut p = mundo("aviso-mal");
    p.abrir();
    std::fs::remove_dir_all(&p.dir).unwrap();
    std::fs::write(&p.dir, b"").unwrap();
    p.resaltar("Aaa");
    p.clic(CLIC_ALTERNAR, 0);
    assert_eq!(p.texto(0x20), NO_GUARDADO.as_bytes());
    let aaa = p.tile("Aaa");
    assert_eq!(p.m.borrow().textos[&(aaa, USER_1)], ICONO_MAL.as_bytes());
    p.s.volver(&mut p.e);
    assert_eq!(p.m.borrow().mensajes, [AVISO_ERROR.as_bytes()]);
    std::fs::remove_file(&p.dir).unwrap();
}

#[test]
fn volver_guarda_avisa_y_repone_los_botones() {
    let mut p = mundo("volver");
    p.m.borrow_mut().numeros.insert((0x12, USER_0), 1);
    p.abrir();
    p.resaltar("Ccc");
    p.clic(CLIC_ALTERNAR, 0);
    p.clic(CLIC_SUBIR, 0);
    assert!(!p.clic(CLIC_VOLVER, 0x11), "volver lo hace el juego");
    assert!(p.s.volver(&mut p.e));
    assert_eq!(p.m.borrow().mensajes, [AVISO.as_bytes()]);
    assert_eq!((p.texto(0x10), p.texto(0x12)), (b"Default".to_vec(), b"Device".to_vec()));
    assert_eq!((p.numero(0x10, USER_0), p.numero(0x12, USER_0), p.numero(0x13, VISIBLE)), (0, 1, 0));
    assert_eq!(p.numero(0x12, USER_2), 0);
    assert!(p.m.borrow().habilitadas.contains(&(p.menu + LISTA_PRINCIPAL)));
    let nombres: Vec<_> = p.leer().entradas.iter().map(|x| (x.nombre.clone(), x.activo)).collect();
    let i = nombres.iter().position(|n| n.0.starts_with("Ccc")).unwrap();
    assert!(nombres[i].1 && nombres[i + 1].0.starts_with("Bbb"), "{nombres:?}");
    // Cerrada: nada de esto es ya de la página.
    assert!(!p.s.volver(&mut p.e));
    assert!(!p.clic(CLIC_SUBIR, 0x10));
}

#[test]
fn sin_cambios_no_avisa_y_se_puede_volver_a_abrir() {
    let mut p = mundo("igual");
    p.abrir();
    p.resaltar("Aaa");
    p.clic(CLIC_ALTERNAR, 0);
    p.clic(CLIC_ALTERNAR, 0);
    let habia = p.dir.join("mods/orden.txt").exists();
    assert!(p.s.volver(&mut p.e));
    assert!(p.m.borrow().mensajes.is_empty());
    assert_eq!(p.dir.join("mods/orden.txt").exists(), habia);
    let (opciones, textos) = (p.s.opciones.clone(), p.s.textos.len());
    p.abrir();
    assert_eq!((p.s.opciones.clone(), p.s.textos.len()), (opciones, textos), "reusa la memoria");
    let una = |op| p.m.borrow().acciones.iter().filter(|a| a.0 == op).count();
    assert_eq!((una(RESTAR), una(MAXIMO)), (1, 1), "los botones no se corren otra vez");
}

#[test]
fn cerrar_el_menu_guarda_sin_aviso() {
    let mut p = mundo("cerrar");
    p.abrir();
    p.resaltar("Aaa");
    p.clic(CLIC_ALTERNAR, 0);
    p.m.borrow_mut().banderas = SIN_CERRAR;
    assert!(!p.clic(CLIC_CERRAR, 0));
    assert!(p.s.abierta.is_some());
    p.m.borrow_mut().banderas = OCUPADO;
    assert!(!p.clic(CLIC_ALTERNAR, 0), "ocupado: decide el juego");
    p.m.borrow_mut().banderas = 0;
    assert!(!p.clic(CLIC_CERRAR, 0));
    assert!(p.s.abierta.is_none() && p.m.borrow().mensajes.is_empty());
    assert!(p.leer().entradas.iter().any(|x| x.nombre.starts_with("Aaa") && x.activo));
}

#[test]
fn los_nombres_entran_en_la_lista() {
    assert_eq!(visible("Mod.v1.ESP"), b"Mod.v1");
    assert_eq!(visible("Versión 1.2"), b"Versi\xf3n 1.2");
    assert_eq!(visible("字"), b"?");
    let largo = visible(&"x".repeat(80));
    assert!(largo.len() == LARGO && largo.ends_with(b"..."));
}
