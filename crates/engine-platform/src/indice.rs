//! b227: qué archivos sueltos hay en `Data`, por carpetas, para no preguntárselo a la SD de a uno.
//!
//! Antes de leer algo de un BSA el juego pregunta si está suelto: unas 3.900 preguntas a la tarjeta en
//! una sesión de seis minutos (23/12), a varios milisegundos cada una, muchas con un candado tomado
//! que el hilo principal espera (el de las caras, hasta 0,6 s). Casi todas son por carpetas que no
//! existen. Acá se lista cada carpeta la primera vez que hace falta, y lo que cuelga de una que no
//! está se contesta sin tocar la SD. El juego no escribe en el `Data` del jugador (bloque 106), así
//! que un listado vale toda la corrida.
//!
//! Sólo rutas bajo `\data\` y en ASCII; las demás, y las de una carpeta que no se pudo leer, las
//! contesta el disco como antes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Los nombres de una carpeta, en minúsculas, y si cada uno es una carpeta.
type Nombres = Arc<HashMap<Vec<u8>, bool>>;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Hay {
    Nada,
    Archivo,
    Carpeta,
}

pub(crate) struct Indice(Mutex<Option<HashMap<Vec<u8>, Nombres>>>);

impl Indice {
    pub(crate) const fn nuevo() -> Self {
        Self(Mutex::new(None))
    }

    /// Qué hay en `ruta` (completa, en minúsculas y con `\`); `None` si lo tiene que decir el disco.
    /// `listar` da los nombres de una carpeta que existe, o `None` si no se pudo leer entera.
    pub(crate) fn buscar(
        &self,
        ruta: &[u8],
        listar: &dyn Fn(&[u8]) -> Option<Vec<(Vec<u8>, bool)>>,
    ) -> Option<Hay> {
        const DATA: &[u8] = b"\\data\\";
        let ruta = ruta.strip_suffix(b"\\").unwrap_or(ruta);
        if !ruta.is_ascii() {
            return None;
        }
        let raiz = ruta.windows(DATA.len()).position(|w| w == DATA)? + DATA.len();
        let raro = |p: &[u8]| p.is_empty() || p.ends_with(b".") || p.ends_with(b" ");
        if ruta[raiz..].split(|&b| b == b'\\').any(raro) {
            return None;
        }
        let mut desde = raiz;
        loop {
            let nombres = self.nombres(&ruta[..desde - 1], listar)?;
            let resto = &ruta[desde..];
            let corte = resto.iter().position(|&b| b == b'\\');
            let parte = &resto[..corte.unwrap_or(resto.len())];
            match (nombres.get(parte), corte) {
                (None, _) | (Some(false), Some(_)) => return Some(Hay::Nada),
                (Some(true), None) => return Some(Hay::Carpeta),
                (Some(false), None) => return Some(Hay::Archivo),
                (Some(true), Some(n)) => desde += n + 1,
            }
        }
    }

    fn nombres(
        &self,
        carpeta: &[u8],
        listar: &dyn Fn(&[u8]) -> Option<Vec<(Vec<u8>, bool)>>,
    ) -> Option<Nombres> {
        let tomar = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = tomar().as_ref().and_then(|m| m.get(carpeta)) {
            return Some(n.clone());
        }
        // Sin el candado: otro hilo puede listar la misma, y da lo mismo.
        let mut nombres = HashMap::new();
        for (mut nombre, es_carpeta) in listar(carpeta)? {
            nombre.make_ascii_lowercase();
            // Dos nombres que sólo difieren en mayúsculas: alcanza con que uno sea carpeta.
            *nombres.entry(nombre).or_insert(false) |= es_carpeta;
        }
        let nombres = Arc::new(nombres);
        tomar()
            .get_or_insert_with(HashMap::new)
            .insert(carpeta.to_vec(), nombres.clone());
        Some(nombres)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn contesta_por_carpetas_y_lista_cada_una_una_vez() {
        let listadas = RefCell::new(Vec::new());
        let listar = |c: &[u8]| {
            listadas
                .borrow_mut()
                .push(String::from_utf8(c.to_vec()).unwrap());
            let n = |s: &str, d| (s.as_bytes().to_vec(), d);
            match c {
                b"c:\\fnv\\data" => Some(vec![n("FalloutNV.esm", false), n("Textures", true)]),
                b"c:\\fnv\\data\\textures" => Some(vec![n("uno.dds", false), n("rota", true)]),
                _ => None,
            }
        };
        let i = Indice::nuevo();
        let ver = |r: &str| i.buscar(r.as_bytes(), &listar);
        assert_eq!(ver("c:\\fnv\\data\\falloutnv.esm"), Some(Hay::Archivo));
        assert_eq!(ver("c:\\fnv\\data\\textures"), Some(Hay::Carpeta));
        assert_eq!(ver("c:\\fnv\\data\\textures\\"), Some(Hay::Carpeta));
        assert_eq!(ver("c:\\fnv\\data\\textures\\uno.dds"), Some(Hay::Archivo));
        // Bajo una carpeta que no está, o bajo un archivo: nada, sin listar.
        assert_eq!(ver("c:\\fnv\\data\\meshes\\a\\b.nif"), Some(Hay::Nada));
        assert_eq!(ver("c:\\fnv\\data\\falloutnv.esm\\x"), Some(Hay::Nada));
        assert_eq!(listadas.borrow().len(), 2);
        // Lo que no se pudo leer, lo de afuera de Data y los nombres raros: el disco.
        assert_eq!(ver("c:\\fnv\\data\\textures\\rota\\x.dds"), None);
        for r in [
            "c:\\fnv\\fallout.ini",
            "c:\\fnv\\data",
            "c:\\fnv\\data\\",
            "c:\\fnv\\data\\..\\x",
            "c:\\fnv\\data\\\\x",
            "c:\\fnv\\data\\x.",
        ] {
            assert_eq!(ver(r), None, "{r}");
        }
        assert_eq!(i.buscar(b"c:\\fnv\\data\\caf\xe9.esp", &listar), None);
    }
}
