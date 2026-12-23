//! b225: los programas de la caché de shaders en un solo archivo.
//!
//! En la FAT de la consola abrir un archivo de una carpeta con miles recorre la carpeta: ~50 ms por
//! programa, esté o no (sesión del 23/12: 9,0 de los 13,4 s de hacer 99 pipelines). Acá la carpeta se
//! lista una vez, el paquete se recorre una vez de corrido y queda sólo el índice en memoria; leer un
//! programa es ir a su lugar en un archivo ya abierto. Un programa suelto de antes se lee una última
//! vez y pasa al paquete. Las builds anteriores siguen usando los archivos sueltos, que no se borran.
//!
//! Registro: [`MARCA`], el largo (u32) y los bytes de un archivo de la caché tal cual, con su
//! encabezado, clave y suma. Un final a medias (el juego se cerró escribiendo) se corta al abrir.

use std::{
    collections::{HashMap, HashSet},
    fs::{File, OpenOptions},
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::Mutex,
};

const MARCA: [u8; 4] = *b"NVPK";
/// Ningún programa se acerca: un largo mayor es un archivo dañado.
const MAXIMO: u32 = 4 << 20;

/// Lo que identifica un programa: la clave de 128 bits y la etapa de su encabezado.
pub(crate) type Clave = (u128, i32);

struct Abierto {
    archivo: File,
    indice: HashMap<Clave, (u64, u32)>,
    fin: u64,
}

pub(crate) struct Paquete {
    dentro: Mutex<Abierto>,
    /// Los nombres de la carpeta al arrancar; `None` si no se pudo listar (hay que probar cada uno).
    sueltos: Option<HashSet<String>>,
}

/// La clave y la etapa del encabezado de un archivo de la caché (`shader_cache::armar`).
fn clave_de(bytes: &[u8]) -> Option<Clave> {
    let etapa = i32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?);
    let clave = u128::from_le_bytes(bytes.get(16..32)?.try_into().ok()?);
    Some((clave, etapa))
}

impl Paquete {
    /// Abre (o crea) el paquete y arma los índices.
    pub(crate) fn abrir(carpeta: &Path, nombre: &str) -> io::Result<Self> {
        let mut archivo = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(carpeta.join(nombre))?;
        let largo = archivo.metadata()?.len();
        let mut indice = HashMap::new();
        let mut fin = 0u64;
        {
            let mut lector = BufReader::with_capacity(1 << 20, &mut archivo);
            let mut cabeza = [0u8; 8];
            let mut cuerpo = Vec::new();
            while fin + 8 <= largo {
                lector.read_exact(&mut cabeza)?;
                let n = u32::from_le_bytes([cabeza[4], cabeza[5], cabeza[6], cabeza[7]]);
                if cabeza[..4] != MARCA || n > MAXIMO || fin + 8 + u64::from(n) > largo {
                    break;
                }
                cuerpo.resize(n as usize, 0);
                lector.read_exact(&mut cuerpo)?;
                let Some(clave) = clave_de(&cuerpo) else {
                    break;
                };
                indice.insert(clave, (fin + 8, n));
                fin += 8 + u64::from(n);
            }
        }
        if fin < largo {
            archivo.set_len(fin)?;
        }
        let sueltos = std::fs::read_dir(carpeta)
            .and_then(|d| d.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<io::Result<HashSet<_>>>())
            .ok();
        Ok(Self { dentro: Mutex::new(Abierto { archivo, indice, fin }), sueltos })
    }

    /// Los bytes guardados de `clave`, sin comprobar su suma (lo hace quien los lee).
    pub(crate) fn leer(&self, clave: Clave) -> Option<Vec<u8>> {
        let mut d = self.dentro.lock().unwrap_or_else(|e| e.into_inner());
        let (desde, n) = *d.indice.get(&clave)?;
        let mut bytes = vec![0; n as usize];
        d.archivo.seek(SeekFrom::Start(desde)).ok()?;
        d.archivo.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }

    /// Agrega un programa al final; si ya había uno con esa clave, vale éste.
    pub(crate) fn agregar(&self, bytes: &[u8]) -> io::Result<()> {
        let clave = clave_de(bytes).ok_or_else(|| io::Error::other("sin encabezado"))?;
        let n = u32::try_from(bytes.len()).ok().filter(|&n| n <= MAXIMO).ok_or_else(|| io::Error::other("demasiado grande"))?;
        let mut registro = Vec::with_capacity(8 + bytes.len());
        registro.extend_from_slice(&MARCA);
        registro.extend_from_slice(&n.to_le_bytes());
        registro.extend_from_slice(bytes);
        let mut d = self.dentro.lock().unwrap_or_else(|e| e.into_inner());
        let fin = d.fin;
        d.archivo.seek(SeekFrom::Start(fin))?;
        // Si falla a medias, `fin` no se mueve: el próximo escribe encima, y al abrir se corta.
        d.archivo.write_all(&registro)?;
        d.indice.insert(clave, (fin + 8, n));
        d.fin = fin + registro.len() as u64;
        Ok(())
    }

    /// Lleva a la SD lo escrito.
    pub(crate) fn asentar(&self) -> io::Result<()> {
        self.dentro.lock().unwrap_or_else(|e| e.into_inner()).archivo.sync_data()
    }

    /// Olvida un programa que no pasó la comprobación.
    pub(crate) fn olvidar(&self, clave: Clave) {
        self.dentro.lock().unwrap_or_else(|e| e.into_inner()).indice.remove(&clave);
    }

    /// Si vale la pena buscar el archivo suelto `nombre`.
    pub(crate) fn puede_estar_suelto(&self, nombre: &str) -> bool {
        self.sueltos.as_ref().is_none_or(|s| s.contains(nombre))
    }

    /// Programas en el paquete, sus bytes y archivos en la carpeta, para el log.
    pub(crate) fn resumen(&self) -> (usize, u64, usize) {
        let d = self.dentro.lock().unwrap_or_else(|e| e.into_inner());
        (d.indice.len(), d.fin, self.sueltos.as_ref().map_or(0, HashSet::len))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn programa(clave: u128, etapa: i32, relleno: u8, n: usize) -> Vec<u8> {
        let mut b = vec![0u8; 64];
        b[12..16].copy_from_slice(&etapa.to_le_bytes());
        b[16..32].copy_from_slice(&clave.to_le_bytes());
        b.resize(64 + n, relleno);
        b
    }

    #[test]
    fn guarda_reabre_corta_el_final_a_medias_y_sigue() {
        let dir = std::env::temp_dir().join(format!("nvpk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archivo = dir.join("p.bin");
        let _ = std::fs::remove_file(&archivo);
        std::fs::write(dir.join("uam-viejo.dksh"), b"x").unwrap();
        let (a, b, a2) = (programa(1, 0, 7, 100), programa(2, 1, 8, 0), programa(1, 0, 9, 50));
        {
            let p = Paquete::abrir(&dir, "p.bin").unwrap();
            assert!(p.leer((1, 0)).is_none());
            p.agregar(&a).unwrap();
            p.agregar(&b).unwrap();
            assert_eq!(p.leer((1, 0)).unwrap(), a);
            assert!(p.leer((1, 1)).is_none(), "la etapa es parte de la clave");
            p.agregar(&a2).unwrap();
            p.asentar().unwrap();
            assert_eq!(p.leer((1, 0)).unwrap(), a2);
            assert!(p.puede_estar_suelto("uam-viejo.dksh") && !p.puede_estar_suelto("uam-otro.dksh"));
        }
        let bueno = std::fs::metadata(&archivo).unwrap().len();
        // Un registro cortado al final, como si el juego se cerrara escribiendo.
        let mut f = OpenOptions::new().append(true).open(&archivo).unwrap();
        f.write_all(b"NVPK\x00\x10\x00\x00mitad").unwrap();
        drop(f);
        let p = Paquete::abrir(&dir, "p.bin").unwrap();
        assert_eq!(std::fs::metadata(&archivo).unwrap().len(), bueno);
        assert_eq!((p.leer((1, 0)).unwrap(), p.leer((2, 1)).unwrap()), (a2, b.clone()));
        p.olvidar((2, 1));
        assert!(p.leer((2, 1)).is_none());
        p.agregar(&b).unwrap();
        drop(p);
        assert_eq!(Paquete::abrir(&dir, "p.bin").unwrap().resumen().0, 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
