//! La carpeta `mods`, al lado de `Data`: `mods/<Nombre>/...` con lo que iría dentro de `Data`.
//!
//! - [`Lista`]: los mods y los plugins de `Data`, activos o no, en su orden. La usan los menús; se
//!   guarda en `mods/orden.txt`. Más abajo gana. Vale desde el arranque siguiente.
//! - [`Capa`]: hecha una vez al arrancar, dice qué archivo real le toca a una ruta de `Data`. La
//!   consulta la capa de archivos del motor. Nunca se copia ni se cambia nada de `Data`.
//!
//! Sin `orden.txt` no hay capa y el juego arranca como si esto no existiera.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// El maestro sin el que el juego no arranca: siempre primero y activo.
pub const MAESTRO: &str = "FalloutNV.esm";
const ORDEN: &str = "orden.txt";
/// Carpetas que van dentro de `Data`: así se sabe dónde empieza un mod.
const DE_DATA: [&str; 14] = [
    "textures", "meshes", "sound", "music", "menus", "scripts", "nvse", "config", "shaders",
    "video", "lodsettings", "strings", "facegen", "uio",
];

/// 1/1/2012, 1/1/2030 y 1/1/2031: el juego ordena los plugins por fecha, y un archivo suelto le
/// gana al de un BSA sólo si es más nuevo.
const FECHA_PLUGINS: u64 = 1_325_376_000;
const FECHA_BSA: u64 = 1_893_456_000;
const FECHA_SUELTOS: u64 = 1_924_992_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    /// Un `.esm` o `.esp` de `Data`.
    Plugin,
    /// Una carpeta de `mods`.
    Carpeta,
    /// Lo puesto directamente en `mods`, sin una carpeta por mod.
    Suelto,
}

impl Clase {
    fn texto(self) -> &'static str {
        match self {
            Clase::Plugin => "plugin",
            Clase::Carpeta => "carpeta",
            Clase::Suelto => "suelto",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub nombre: String,
    pub clase: Clase,
    pub activo: bool,
}

impl Entrada {
    /// No se apaga ni se mueve.
    pub fn fija(&self) -> bool {
        self.clase == Clase::Plugin && self.nombre.eq_ignore_ascii_case(MAESTRO)
    }

    fn es(&self, clase: Clase, nombre: &str) -> bool {
        self.clase == clase && self.nombre.eq_ignore_ascii_case(nombre)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lista {
    mods: PathBuf,
    pub entradas: Vec<Entrada>,
}

/// La carpeta `mods` de este `Data`.
pub fn carpeta_mods(data: &Path) -> PathBuf {
    data.parent().unwrap_or(data).join("mods")
}

fn extension(nombre: &str) -> String {
    match nombre.rfind('.') {
        Some(p) => nombre[p + 1..].to_ascii_lowercase(),
        None => String::new(),
    }
}

fn es_plugin(nombre: &str) -> bool {
    matches!(extension(nombre).as_str(), "esm" | "esp")
}

/// Los nombres de una carpeta y si cada uno es carpeta, en orden; vacío si no se puede leer.
fn listar(carpeta: &Path) -> Vec<(String, bool)> {
    let mut nombres: Vec<(String, bool)> = std::fs::read_dir(carpeta)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let nombre = e.file_name().into_string().ok()?;
            // `._x` y `.DS_Store` los deja una Mac al copiar.
            (!nombre.starts_with('.')).then(|| (nombre, e.path().is_dir()))
        })
        .collect();
    nombres.sort_by_key(|(n, _)| n.to_ascii_lowercase());
    nombres
}

fn es_de_data(nombre: &str) -> bool {
    DE_DATA.iter().any(|d| d.eq_ignore_ascii_case(nombre))
}

/// Si estos nombres son los del interior de un `Data`.
fn parece_data(nombres: &[(String, bool)]) -> bool {
    nombres.iter().any(|(n, carpeta)| {
        if *carpeta {
            es_de_data(n)
        } else {
            es_plugin(n) || extension(n) == "bsa"
        }
    })
}

/// Dónde empieza lo del mod: la carpeta misma, su `Data`, o la única carpeta que trae.
fn raiz_del_mod(carpeta: &Path) -> PathBuf {
    let mut raiz = carpeta.to_path_buf();
    for _ in 0..3 {
        let nombres = listar(&raiz);
        if parece_data(&nombres) {
            break;
        }
        let carpetas: Vec<&String> = nombres.iter().filter(|n| n.1).map(|n| &n.0).collect();
        let dentro = carpetas
            .iter()
            .find(|n| n.eq_ignore_ascii_case("data"))
            .or(if carpetas.len() == 1 { carpetas.first() } else { None });
        match dentro {
            Some(n) => raiz = raiz.join(n.as_str()),
            None => break,
        }
    }
    raiz
}

/// Las banderas y los maestros que pide un plugin; `None` si no es un plugin sano.
fn cabecera(ruta: &Path) -> Option<(bool, Vec<String>)> {
    let mut archivo = std::fs::File::open(ruta).ok()?;
    let mut cab = [0u8; 24];
    archivo.read_exact(&mut cab).ok()?;
    if &cab[..4] != b"TES4" {
        return None;
    }
    let u32_en = |p: usize| u32::from_le_bytes([cab[p], cab[p + 1], cab[p + 2], cab[p + 3]]);
    let mut datos = Vec::new();
    let largo = u64::from(u32_en(4)).min(1 << 20);
    archivo.take(largo).read_to_end(&mut datos).ok()?;
    let mut maestros = Vec::new();
    let mut resto = &datos[..];
    while resto.len() >= 6 {
        let n = usize::from(u16::from_le_bytes([resto[4], resto[5]]));
        let Some(campo) = resto.get(6..6 + n) else {
            break;
        };
        if &resto[..4] == b"MAST" {
            let fin = campo.iter().position(|&b| b == 0).unwrap_or(n);
            maestros.push(campo[..fin].iter().map(|&b| b as char).collect());
        }
        resto = &resto[6 + n..];
    }
    Some((u32_en(8) & 1 != 0, maestros))
}

/// Los nombres que el juego activa de su `plugins.txt`: toda línea que no empiece con `#`.
fn activos_del_juego(plugins_txt: &Path) -> HashSet<String> {
    let bytes = std::fs::read(plugins_txt).unwrap_or_default();
    bytes
        .split(|&b| b == b'\n' || b == b'\r')
        .filter(|l| !l.is_empty() && l[0] != b'#')
        .map(|l| l.iter().map(|&b| b as char).collect::<String>().to_ascii_lowercase())
        .collect()
}

/// Escribe entero o nada: primero `<ruta>.nuevo` y después el cambio de nombre.
fn escribir(ruta: &Path, texto: &[u8]) -> Result<(), String> {
    let decir = |e: std::io::Error| format!("{}: {e}", ruta.display());
    if let Some(carpeta) = ruta.parent() {
        std::fs::create_dir_all(carpeta).map_err(decir)?;
    }
    let mut nuevo = ruta.as_os_str().to_owned();
    nuevo.push(".nuevo");
    std::fs::write(&nuevo, texto).map_err(decir)?;
    // En la SD un cambio de nombre no pisa el que ya está.
    if std::fs::rename(&nuevo, ruta).is_err() {
        let _ = std::fs::remove_file(ruta);
        std::fs::rename(&nuevo, ruta).map_err(decir)?;
    }
    Ok(())
}

impl Lista {
    /// La lista de esta corrida, leída otra vez del disco.
    pub fn actual() -> Option<Lista> {
        RUTAS.get().map(|(data, plugins_txt)| Lista::leer(data, plugins_txt))
    }

    /// Lo que hay ahora: el orden y los activos de `orden.txt`; lo que no figura ahí va al final,
    /// un plugin de `Data` como lo tiene el juego (`plugins_txt`, o su `.nam`) y un mod, apagado.
    pub fn leer(data: &Path, plugins_txt: &Path) -> Lista {
        let mods = carpeta_mods(data);
        let en_data = listar(data);
        let del_juego = activos_del_juego(plugins_txt);
        let con_nam: HashSet<String> = en_data
            .iter()
            .filter(|(n, _)| extension(n) == "nam")
            .map(|(n, _)| n[..n.len() - 4].to_ascii_lowercase())
            .collect();
        // Como los ordena hoy el juego: maestros primero, y por fecha.
        let mut plugins: Vec<(bool, SystemTime, Entrada)> = en_data
            .iter()
            .filter(|(n, carpeta)| !carpeta && es_plugin(n))
            .map(|(n, _)| {
                let ruta = data.join(n);
                let maestro = cabecera(&ruta).is_some_and(|c| c.0);
                let fecha = std::fs::metadata(&ruta).and_then(|m| m.modified());
                let bajo = n.to_ascii_lowercase();
                let activo = del_juego.contains(&bajo) || con_nam.contains(&bajo[..bajo.len() - 4]);
                let entrada = Entrada { nombre: n.clone(), clase: Clase::Plugin, activo };
                (!maestro, fecha.unwrap_or(UNIX_EPOCH), entrada)
            })
            .collect();
        plugins.sort_by_key(|p| (p.0, p.1));
        let mut hay: Vec<Entrada> = plugins.into_iter().map(|p| p.2).collect();
        let en_mods = listar(&mods);
        if parece_data(&en_mods) {
            hay.push(Entrada {
                nombre: "mods".into(),
                clase: Clase::Suelto,
                activo: false,
            });
        }
        hay.extend(en_mods.into_iter().filter(|(n, c)| *c && !es_de_data(n)).map(|(nombre, _)| {
            Entrada { nombre, clase: Clase::Carpeta, activo: false }
        }));

        let texto = std::fs::read_to_string(mods.join(ORDEN)).unwrap_or_default();
        let mut entradas: Vec<Entrada> = Vec::with_capacity(hay.len());
        for linea in texto.lines() {
            let Some((activo, clase, nombre)) = leer_linea(linea) else {
                continue;
            };
            if let Some(p) = hay.iter().position(|e| e.es(clase, nombre)) {
                let mut entrada = hay.remove(p);
                entrada.activo = activo;
                entradas.push(entrada);
            }
        }
        entradas.extend(hay);
        if let Some(p) = entradas.iter().position(Entrada::fija) {
            let mut maestro = entradas.remove(p);
            maestro.activo = true;
            entradas.insert(0, maestro);
        }
        Lista { mods, entradas }
    }

    /// Activa o desactiva; `false` si esa no se puede.
    pub fn alternar(&mut self, i: usize) -> bool {
        match self.entradas.get_mut(i) {
            Some(e) if !e.fija() => {
                e.activo = !e.activo;
                true
            }
            _ => false,
        }
    }

    /// La sube o la baja un lugar; dice dónde quedó, o `None` si no se puede.
    pub fn mover(&mut self, i: usize, abajo: bool) -> Option<usize> {
        let j = if abajo { i.checked_add(1)? } else { i.checked_sub(1)? };
        if self.entradas.get(i)?.fija() || self.entradas.get(j)?.fija() {
            return None;
        }
        self.entradas.swap(i, j);
        Some(j)
    }

    /// Escribe `mods/orden.txt`. El `plugins.txt` del juego se rehace al arrancar ([`Capa`]).
    pub fn guardar(&self) -> Result<(), String> {
        let mut texto = String::from(
            "# Mods del port: [x] activo, [ ] apagado. Mas abajo gana. Borrar este archivo los apaga todos.\r\n",
        );
        for e in &self.entradas {
            let marca = if e.activo { 'x' } else { ' ' };
            texto.push_str(&format!("[{marca}] {}: {}\r\n", e.clase.texto(), e.nombre));
        }
        escribir(&self.mods.join(ORDEN), texto.as_bytes())
    }
}

fn leer_linea(linea: &str) -> Option<(bool, Clase, &str)> {
    let linea = linea.trim_start_matches('\u{feff}').trim();
    let (activo, resto) = match linea.get(..3)? {
        "[x]" | "[X]" => (true, &linea[3..]),
        "[ ]" => (false, &linea[3..]),
        _ => return None,
    };
    let (clase, nombre) = resto.split_once(':')?;
    let clase = match clase.trim() {
        "plugin" => Clase::Plugin,
        "carpeta" => Clase::Carpeta,
        "suelto" => Clase::Suelto,
        _ => return None,
    };
    Some((activo, clase, nombre.trim()))
}

/// Un nombre real como lo dice el juego: página 1252, en minúsculas. `None` si no se puede escribir.
fn clave(nombre: &str) -> Option<Vec<u8>> {
    nombre
        .chars()
        .map(|c| match u32::from(c) {
            n @ (0x20..=0x7e | 0xa0..=0xff) => Some((n as u8).to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

/// Lo que los mods activos ponen encima de `Data`.
#[derive(Default)]
pub struct Capa {
    /// Dónde está `Data` como lo dice el juego, sin la unidad: `\switch\...\data`.
    data: Vec<u8>,
    mods: PathBuf,
    /// Cada carpeta real de los mods activos.
    reales: Vec<PathBuf>,
    /// Ruta dentro de `Data` → en qué carpeta real está y con qué nombre.
    archivos: HashMap<Vec<u8>, (u32, Box<str>)>,
    /// Carpeta dentro de `Data` → las reales, primero la que gana.
    carpetas: HashMap<Vec<u8>, Vec<u32>>,
    /// Lo que el juego no tiene que ver.
    ocultos: HashSet<Vec<u8>>,
    /// La fecha de cada plugin, según su lugar en la lista.
    plugins: HashMap<Vec<u8>, u64>,
    /// La de los BSA de cada mod.
    bsa: HashMap<Vec<u8>, u64>,
}

fn unir(carpeta: &[u8], nombre: &[u8]) -> Vec<u8> {
    if carpeta.is_empty() {
        nombre.to_vec()
    } else {
        [carpeta, b"\\", nombre].concat()
    }
}

impl Capa {
    /// La capa de los mods activos, con lo que hay que decir en el registro. `None` si no hay
    /// `orden.txt`. También deja el `plugins.txt` del juego con los plugins activos (sólo si
    /// cambió; el que había la primera vez queda como `plugins.txt.antes`).
    pub fn preparar(data: &Path, plugins_txt: &Path) -> (Option<Capa>, Vec<String>) {
        let mods = carpeta_mods(data);
        if !mods.join(ORDEN).is_file() {
            return (None, vec![]);
        }
        let mut dicho = Vec::new();
        let lista = Lista::leer(data, plugins_txt);
        let mut capa = Capa { data: donde(data), mods: mods.clone(), ..Capa::default() };
        // Nombre, ruta y maestros de cada plugin activo, en orden.
        let mut activos: Vec<(String, PathBuf)> = Vec::new();
        let mut apagados: Vec<String> = Vec::new();
        // Un mod que trae un plugin de `Data` cambia el archivo, no su lugar ni si está activo: con
        // los maestros del juego en otro orden, las partidas no encuentran sus cosas.
        let de_data: HashSet<String> = lista
            .entradas
            .iter()
            .filter(|e| e.clase == Clase::Plugin)
            .map(|e| e.nombre.to_ascii_lowercase())
            .collect();
        let mut cambiados: HashMap<String, PathBuf> = HashMap::new();
        for (lugar, e) in lista.entradas.iter().enumerate() {
            let lugar = lugar as u64;
            if e.clase == Clase::Plugin {
                let Some(k) = clave(&e.nombre) else { continue };
                capa.plugins.insert(k.clone(), FECHA_PLUGINS + lugar * 3_600);
                if e.activo {
                    activos.push((e.nombre.clone(), data.join(&e.nombre)));
                } else {
                    capa.ocultos.insert([&k[..k.len() - 4], b".nam"].concat());
                    apagados.push(e.nombre.clone());
                }
                continue;
            }
            if !e.activo {
                continue;
            }
            let raiz = match e.clase {
                Clase::Suelto => mods.clone(),
                _ => raiz_del_mod(&mods.join(&e.nombre)),
            };
            let antes = capa.archivos.len();
            let mut saltados = 0;
            capa.recorrer(&raiz, b"", e.clase == Clase::Suelto, lugar, 0, &mut saltados);
            dicho.push(format!(
                "mods: {}: {} archivos nuevos{}",
                e.nombre,
                capa.archivos.len() - antes,
                if saltados > 0 {
                    format!(", {saltados} con un nombre que el juego no puede leer")
                } else {
                    String::new()
                }
            ));
            let mut suyos: Vec<(bool, SystemTime, String)> = listar(&raiz)
                .into_iter()
                .filter(|(n, c)| !c && es_plugin(n) && clave(n).is_some())
                .map(|(n, _)| {
                    let fecha = std::fs::metadata(raiz.join(&n)).and_then(|m| m.modified());
                    (extension(&n) != "esm", fecha.unwrap_or(UNIX_EPOCH), n)
                })
                .collect();
            suyos.sort();
            for (i, (_, _, nombre)) in suyos.into_iter().enumerate() {
                let minusculas = nombre.to_ascii_lowercase();
                if de_data.contains(&minusculas) {
                    cambiados.insert(minusculas, raiz.join(&nombre));
                    continue;
                }
                let k = clave(&nombre).unwrap_or_default();
                let fecha = FECHA_PLUGINS + lugar * 3_600 + 1 + (i as u64).min(1_700) * 2;
                capa.plugins.insert(k, fecha);
                activos.retain(|(n, _)| !n.eq_ignore_ascii_case(&nombre));
                activos.push((nombre.clone(), raiz.join(&nombre)));
            }
        }
        for (nombre, ruta) in &mut activos {
            if let Some(nueva) = cambiados.remove(&nombre.to_ascii_lowercase()) {
                *ruta = nueva;
            }
        }
        capa.sacar_los_que_no_cargan(&mut activos, &apagados, &mut dicho);
        if let Err(e) = escribir_plugins(plugins_txt, &activos) {
            dicho.push(format!("mods: no se pudo escribir la lista de plugins: {e}"));
        }
        dicho.push(format!(
            "mods: {} plugins activos, {} archivos en {} carpetas",
            activos.len(),
            capa.archivos.len(),
            capa.reales.len()
        ));
        (Some(capa), dicho)
    }

    /// Al juego que le falta un maestro no arranca: ese plugin queda afuera, y los que lo piden.
    /// Un maestro que está en `Data` pero apagado lo activa el juego solo.
    fn sacar_los_que_no_cargan(
        &mut self,
        activos: &mut Vec<(String, PathBuf)>,
        apagados: &[String],
        dicho: &mut Vec<String>,
    ) {
        let cabeceras: HashMap<PathBuf, Option<(bool, Vec<String>)>> =
            activos.iter().map(|(_, r)| (r.clone(), cabecera(r))).collect();
        loop {
            let hay: HashSet<String> = activos
                .iter()
                .map(|a| &a.0)
                .chain(apagados)
                .map(|n| n.to_ascii_lowercase())
                .collect();
            let malo = activos.iter().enumerate().find_map(|(i, (nombre, ruta))| {
                if nombre.eq_ignore_ascii_case(MAESTRO) {
                    return None;
                }
                match cabeceras.get(ruta)? {
                    None => Some((i, "no se puede leer".to_string())),
                    Some((_, maestros)) => maestros
                        .iter()
                        .find(|m| !hay.contains(&m.to_ascii_lowercase()))
                        .map(|m| (i, format!("falta {m}"))),
                }
            });
            let Some((i, motivo)) = malo else { return };
            let (nombre, _) = activos.remove(i);
            dicho.push(format!("mods: {nombre} no se carga: {motivo}"));
            if let Some(k) = clave(&nombre) {
                self.ocultos.insert([&k[..k.len() - 4], b".nam"].concat());
                self.archivos.remove(&k);
                self.ocultos.insert(k);
            }
        }
    }

    fn recorrer(
        &mut self,
        real: &Path,
        dentro: &[u8],
        suelto: bool,
        lugar: u64,
        hondo: usize,
        saltados: &mut usize,
    ) {
        let numero = self.reales.len() as u32;
        self.reales.push(real.to_path_buf());
        self.carpetas.entry(dentro.to_vec()).or_default().insert(0, numero);
        for (nombre, es_carpeta) in listar(real) {
            // En `mods` misma están también los otros mods.
            if suelto
                && !(if es_carpeta {
                    es_de_data(&nombre)
                } else {
                    es_plugin(&nombre) || matches!(extension(&nombre).as_str(), "bsa" | "nam")
                })
            {
                continue;
            }
            let Some(k) = clave(&nombre) else {
                *saltados += 1;
                continue;
            };
            let ruta = unir(dentro, &k);
            if es_carpeta {
                if hondo < 24 {
                    self.recorrer(&real.join(&nombre), &ruta, false, lugar, hondo + 1, saltados);
                }
                continue;
            }
            if extension(&nombre) == "bsa" {
                self.bsa.insert(k, FECHA_BSA + lugar * 60);
            }
            self.archivos.insert(ruta, (numero, nombre.into_boxed_str()));
        }
    }

    /// Lo que `ruta` (completa, en minúsculas y con `\`) es dentro de `Data`: vacío, `Data` misma.
    fn dentro(&self, ruta: &[u8]) -> Option<Vec<u8>> {
        let resto = match ruta {
            [_, b':', resto @ ..] => resto,
            _ => return None,
        };
        let resto = resto.strip_prefix(b"\\sdmc:").unwrap_or(resto);
        let resto = resto.strip_prefix(&self.data[..])?;
        if !matches!(resto.first(), None | Some(b'\\')) {
            return None;
        }
        let partes: Vec<&[u8]> =
            resto.split(|&b| b == b'\\').filter(|p| !p.is_empty() && *p != b".").collect();
        (!partes.contains(&&b".."[..])).then(|| partes.join(&b'\\'))
    }

    /// El archivo o la carpeta de un mod que le toca a `ruta`; `None`: lo de `Data`.
    pub fn real(&self, ruta: &[u8]) -> Option<PathBuf> {
        let dentro = self.dentro(ruta)?;
        if let Some((carpeta, nombre)) = self.archivos.get(&dentro) {
            return Some(self.reales[*carpeta as usize].join(&**nombre));
        }
        // `Data` misma sigue siendo `Data`.
        if dentro.is_empty() {
            return None;
        }
        let primera = *self.carpetas.get(&dentro)?.first()?;
        Some(self.reales[primera as usize].clone())
    }

    /// Las carpetas de los mods que se juntan con la de `Data` en `ruta`, primero la que gana.
    pub fn carpetas(&self, ruta: &[u8]) -> Vec<PathBuf> {
        self.dentro(ruta)
            .and_then(|d| self.carpetas.get(&d))
            .map(|todas| todas.iter().map(|&n| self.reales[n as usize].clone()).collect())
            .unwrap_or_default()
    }

    /// Si el juego no tiene que ver `ruta`.
    pub fn oculto(&self, ruta: &[u8]) -> bool {
        !self.ocultos.is_empty() && self.dentro(ruta).is_some_and(|d| self.ocultos.contains(&d))
    }

    /// La fecha que se le dice al juego de este archivo real, si no es la suya.
    pub fn fecha(&self, real: &Path) -> Option<SystemTime> {
        let nombre = real.file_name()?.to_str()?;
        let carpeta = real.parent()?;
        let de_un_mod = real.starts_with(&self.mods);
        let segundos = if es_plugin(nombre)
            && (de_un_mod || carpeta.file_name()?.eq_ignore_ascii_case("data"))
        {
            *self.plugins.get(&clave(nombre)?)?
        } else if !de_un_mod {
            return None;
        } else if extension(nombre) == "bsa" {
            *self.bsa.get(&clave(nombre)?)?
        } else {
            FECHA_SUELTOS
        };
        Some(UNIX_EPOCH + Duration::from_secs(segundos))
    }
}

/// `Data` como la dice el juego, sin la unidad ni el `sdmc:`.
fn donde(data: &Path) -> Vec<u8> {
    let texto = data.to_string_lossy().replace('/', "\\");
    let texto = texto.trim_end_matches('\\');
    let texto = texto.strip_prefix("sdmc:").unwrap_or(texto);
    texto.to_ascii_lowercase().into_bytes()
}

fn escribir_plugins(ruta: &Path, activos: &[(String, PathBuf)]) -> Result<(), String> {
    let mut texto = Vec::new();
    for (nombre, _) in activos {
        texto.extend(nombre.chars().map(|c| c as u8));
        texto.extend(b"\r\n");
    }
    match std::fs::read(ruta) {
        Ok(habia) if habia == texto => return Ok(()),
        Ok(habia) => {
            let mut antes = ruta.as_os_str().to_owned();
            antes.push(".antes");
            if !Path::new(&antes).exists() {
                escribir(Path::new(&antes), &habia)?;
            }
        }
        Err(_) => {}
    }
    escribir(ruta, &texto)
}

static CAPA: OnceLock<Capa> = OnceLock::new();
/// `Data` y el `plugins.txt` de esta corrida, para los menús.
static RUTAS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();

/// Prepara la capa de esta corrida; va antes de que el juego abra su primer archivo.
pub fn instalar(data: &Path, plugins_txt: &Path) -> Vec<String> {
    let _ = RUTAS.set((data.to_path_buf(), plugins_txt.to_path_buf()));
    let (capa, dicho) = Capa::preparar(data, plugins_txt);
    if let Some(capa) = capa {
        let _ = CAPA.set(capa);
    }
    dicho
}

/// Si esta corrida pasó por [`instalar`]: sin eso no hay menús de mods.
pub fn instalada() -> bool {
    RUTAS.get().is_some()
}

/// La capa de esta corrida, si hay.
#[inline]
pub fn capa() -> Option<&'static Capa> {
    CAPA.get()
}

#[cfg(test)]
mod tests;
