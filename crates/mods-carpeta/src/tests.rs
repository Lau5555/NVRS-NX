use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

struct Juego(PathBuf);

impl Juego {
    fn nuevo() -> Juego {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let raiz = std::env::temp_dir().join(format!("mods-carpeta-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let j = Juego(raiz);
        j.plugin("Data/FalloutNV.esm", true, &[]);
        j.plugin("Data/DeadMoney.esm", true, &["FalloutNV.esm"]);
        j.poner("Data/DeadMoney.nam", b"");
        j.poner("Data/textures/a.dds", b"data");
        j
    }
    fn poner(&self, ruta: &str, bytes: &[u8]) {
        let ruta = self.0.join(ruta);
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, bytes).unwrap();
    }
    fn plugin(&self, ruta: &str, maestro: bool, maestros: &[&str]) {
        let mut datos = Vec::new();
        for m in maestros {
            datos.extend(b"MAST");
            datos.extend((m.len() as u16 + 1).to_le_bytes());
            datos.extend(m.as_bytes());
            datos.push(0);
        }
        let mut todo = b"TES4".to_vec();
        todo.extend((datos.len() as u32).to_le_bytes());
        todo.extend(u32::from(maestro).to_le_bytes());
        todo.extend([0; 12]);
        todo.extend(datos);
        self.poner(ruta, &todo);
    }
    fn data(&self) -> PathBuf {
        self.0.join("Data")
    }
    fn txt(&self) -> PathBuf {
        self.0.join("local/plugins.txt")
    }
    fn lista(&self) -> Lista {
        Lista::leer(&self.data(), &self.txt())
    }
    fn activar(&self, nombres: &[&str]) {
        let mut l = self.lista();
        for n in nombres {
            let i = l.entradas.iter().position(|e| e.nombre == *n).expect(n);
            assert!(l.alternar(i));
        }
        l.guardar().unwrap();
    }
    fn capa(&self) -> (Capa, Vec<String>) {
        let (c, d) = Capa::preparar(&self.data(), &self.txt());
        (c.expect("una capa"), d)
    }
    fn ruta(&self, dentro: &str) -> Vec<u8> {
        format!("z:{}\\Data\\{dentro}", self.0.display()).replace('/', "\\").to_ascii_lowercase().into_bytes()
    }
    fn lee(&self, c: &Capa, dentro: &str) -> Option<String> {
        c.real(&self.ruta(dentro)).map(|r| std::fs::read_to_string(r).unwrap())
    }
    fn plugins(&self) -> String {
        std::fs::read_to_string(self.txt()).unwrap()
    }
}

impl Drop for Juego {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn nombres(l: &Lista) -> Vec<(&str, bool)> {
    l.entradas.iter().map(|e| (e.nombre.as_str(), e.activo)).collect()
}

#[test]
fn sin_orden_no_hay_capa_ni_se_toca_nada() {
    let j = Juego::nuevo();
    j.poner("mods/Uno/textures/a.dds", b"uno");
    j.poner("local/plugins.txt", b"FalloutNV.esm\r\n");
    assert!(Capa::preparar(&j.data(), &j.txt()).0.is_none());
    assert_eq!(j.plugins(), "FalloutNV.esm\r\n");
    assert_eq!(nombres(&j.lista()), [("FalloutNV.esm", true), ("DeadMoney.esm", true), ("Uno", false)]);
}

#[test]
fn el_de_mas_abajo_gana_y_lo_demas_sale_de_data() {
    let j = Juego::nuevo();
    j.poner("mods/Uno/textures/A.dds", b"uno");
    j.poner("mods/Uno/textures/solo.dds", b"solo");
    j.poner("mods/Dos/Dos v1/Data/textures/a.DDS", b"dos");
    j.activar(&["Uno", "Dos"]);
    let (c, _) = j.capa();
    // "Dos" está antes en orden alfabético: gana "Uno".
    assert_eq!(j.lee(&c, "textures\\a.dds").as_deref(), Some("uno"));
    let mut l = j.lista();
    assert_eq!(l.mover(2, true), Some(3));
    l.guardar().unwrap();
    let (c, _) = j.capa();
    assert_eq!(j.lee(&c, "textures\\a.dds").as_deref(), Some("dos"));
    assert_eq!(j.lee(&c, "\\textures\\\\solo.dds").as_deref(), Some("solo"));
    assert_eq!(j.lee(&c, "textures\\otro.dds"), None);
    let carpetas = c.carpetas(&j.ruta("textures"));
    assert_eq!(carpetas.len(), 2);
    assert!(carpetas[0].ends_with("Data/textures"));
    assert_eq!(c.carpetas(&j.ruta("")).len(), 2);
    assert_eq!(c.real(&j.ruta("")), None);
}

#[test]
fn solo_rutas_completas_de_este_data() {
    let j = Juego::nuevo();
    j.poner("mods/Uno/textures/a.dds", b"uno");
    j.activar(&["Uno"]);
    let (c, _) = j.capa();
    assert_eq!(c.real(b"data\\textures\\a.dds"), None);
    assert_eq!(c.real(b"z:\\otro\\data\\textures\\a.dds"), None);
    let mut pegado = j.ruta("textures\\a.dds");
    let n = pegado.len() - "\\textures\\a.dds".len();
    pegado.insert(n, b'2');
    assert_eq!(c.real(&pegado), None);
    assert_eq!(c.real(&j.ruta("x\\..\\textures\\a.dds")), None);
}

#[test]
fn las_rutas_de_la_sd() {
    let c = Capa { data: donde(Path::new("sdmc:/switch/fnv-game-link/Data")), ..Capa::default() };
    for r in ["z:\\switch\\fnv-game-link\\data\\a.esp", "z:\\sdmc:\\switch\\fnv-game-link\\data\\a.esp"] {
        assert_eq!(c.dentro(r.as_bytes()).as_deref(), Some(&b"a.esp"[..]), "{r}");
    }
}

#[test]
fn plugins_txt_sin_asterisco_y_con_copia() {
    let j = Juego::nuevo();
    j.plugin("mods/Uno/uno.esp", false, &["FalloutNV.esm"]);
    j.plugin("Data/viejo.esp", false, &["FalloutNV.esm"]);
    j.poner("local/plugins.txt", b"viejo.esp\r\n");
    j.activar(&["Uno"]);
    let (c, _) = j.capa();
    assert_eq!(j.plugins(), "FalloutNV.esm\r\nDeadMoney.esm\r\nviejo.esp\r\nuno.esp\r\n");
    assert_eq!(std::fs::read(j.0.join("local/plugins.txt.antes")).unwrap(), b"viejo.esp\r\n");
    let f = |r: &str| c.fecha(&j.0.join(r)).unwrap();
    assert!(f("Data/FalloutNV.esm") < f("Data/viejo.esp"));
    assert!(f("Data/viejo.esp") < f("mods/Uno/uno.esp"));
    j.activar(&["viejo.esp"]);
    j.capa();
    assert!(!j.plugins().contains("viejo"));
}

#[test]
fn cambiar_un_maestro_no_le_cambia_el_lugar() {
    let j = Juego::nuevo();
    j.plugin("Data/HonestHearts.esm", true, &["FalloutNV.esm"]);
    j.poner("Data/HonestHearts.nam", b"");
    for n in ["HonestHearts.esm", "FalloutNV.esm"] {
        j.plugin(&format!("mods/Arreglos/{n}"), true, if n == "FalloutNV.esm" { &[] } else { &["FalloutNV.esm"] });
    }
    // Con otro mod activo está el orden de antes, sin los cambios.
    j.plugin("mods/Zeta/z.esp", false, &["FalloutNV.esm"]);
    j.activar(&["Zeta"]);
    j.capa();
    let antes = j.plugins();
    assert!(antes.contains("HonestHearts"), "{antes}");
    j.activar(&["Arreglos"]);
    let (c, _) = j.capa();
    assert_eq!(j.plugins(), antes);
    let f = |r: &str| c.fecha(&j.0.join(r)).unwrap();
    assert!(j.plugins().starts_with("FalloutNV.esm\r\n"), "{}", j.plugins());
    assert!(f("mods/Arreglos/FalloutNV.esm") < f("Data/DeadMoney.esm"));
    assert_eq!(c.real(&j.ruta("falloutnv.esm")), Some(j.0.join("mods/Arreglos/FalloutNV.esm")));
    // Apagado en la lista, sigue apagado aunque el mod lo traiga.
    j.activar(&["HonestHearts.esm"]);
    j.capa();
    assert!(!j.plugins().contains("HonestHearts"), "{}", j.plugins());
}

#[test]
fn apagar_un_dlc_oculta_su_nam() {
    let j = Juego::nuevo();
    j.activar(&["DeadMoney.esm"]);
    let (c, _) = j.capa();
    assert!(c.oculto(&j.ruta("deadmoney.nam")));
    assert!(!c.oculto(&j.ruta("deadmoney.esm")));
    assert_eq!(j.plugins(), "FalloutNV.esm\r\n");
}

#[test]
fn sin_su_maestro_no_se_carga_ni_el_que_lo_pide() {
    let j = Juego::nuevo();
    j.plugin("mods/Uno/a.esm", true, &["NoEsta.esm"]);
    j.plugin("mods/Uno/b.esp", false, &["FalloutNV.esm", "A.esm"]);
    j.poner("mods/Uno/roto.esp", b"nada");
    j.activar(&["Uno"]);
    let (c, dicho) = j.capa();
    assert_eq!(j.plugins(), "FalloutNV.esm\r\nDeadMoney.esm\r\n");
    assert!(dicho.iter().any(|d| d.contains("falta NoEsta.esm")), "{dicho:?}");
    for n in ["a.esm", "b.esp", "roto.esp"] {
        assert!(c.oculto(&j.ruta(n)), "{n}");
        assert_eq!(c.real(&j.ruta(n)), None);
    }
}

#[test]
fn lo_suelto_en_mods_es_un_mod_y_no_se_lleva_a_los_otros() {
    let j = Juego::nuevo();
    j.poner("mods/textures/a.dds", b"suelto");
    j.poner("mods/Uno/meshes/b.nif", b"uno");
    j.activar(&["mods"]);
    let (c, _) = j.capa();
    assert_eq!(j.lee(&c, "textures\\a.dds").as_deref(), Some("suelto"));
    assert_eq!(c.real(&j.ruta("uno\\meshes\\b.nif")), None);
    assert_eq!(c.real(&j.ruta("orden.txt")), None);
}

#[test]
fn fechas_para_ganarle_a_los_bsa() {
    let j = Juego::nuevo();
    j.poner("mods/Uno/uno.bsa", b"");
    j.poner("mods/Uno/textures/a.dds", b"");
    j.activar(&["Uno"]);
    let (c, _) = j.capa();
    let f = |r: &str| c.fecha(&j.0.join(r));
    assert!(f("mods/Uno/uno.bsa") < f("mods/Uno/textures/a.dds"));
    assert!(f("mods/Uno/uno.bsa").is_some());
    assert_eq!(f("Data/textures/a.dds"), None);
}

#[test]
fn el_maestro_no_se_mueve_ni_se_apaga_y_el_orden_se_conserva() {
    let j = Juego::nuevo();
    j.poner("mods/Uno/textures/a.dds", b"");
    let mut l = j.lista();
    assert!(!l.alternar(0));
    assert_eq!(l.mover(0, true), None);
    assert_eq!(l.mover(1, false), None);
    assert_eq!(l.mover(2, true), None);
    assert_eq!(l.mover(2, false), Some(1));
    assert!(l.alternar(1));
    l.guardar().unwrap();
    assert_eq!(j.lista(), l);
    // Un mod nuevo entra al final y apagado; uno que se borró no estorba.
    j.poner("mods/Nuevo/textures/a.dds", b"");
    std::fs::remove_dir_all(j.0.join("mods/Uno")).unwrap();
    assert_eq!(nombres(&j.lista()), [("FalloutNV.esm", true), ("DeadMoney.esm", true), ("Nuevo", false)]);
}
