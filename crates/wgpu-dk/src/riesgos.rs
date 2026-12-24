//! Paso 6: las barreras donde hacen falta, no entre cada comando.
//!
//! Sin wgpu-core nadie lleva el estado de uso de cada recurso; acá se lleva lo mínimo para decidir
//! la barrera, dentro de un envío: qué se escribió y qué se leyó desde la última. Un comando pide
//! barrera si
//! - lee algo escrito (lectura después de escritura),
//! - escribe algo leído (escritura después de lectura), o
//! - escribe algo escrito, salvo que las dos escrituras sean de adjuntos de pasadas: el motor 3D
//!   las mantiene en orden (pasadas seguidas sobre la misma imagen, como hace wgpu-core).
//!
//! Al principio de cada envío va siempre una (lo del envío anterior puede seguir en la GPU y la CPU
//! pudo escribir buffers mapeados). La granularidad es el recurso entero. `NV_B_BARRERAS=todas`
//! vuelve a la barrera entre cada comando del paso 3.
//!
//! b254, `NVSW_BARRERA_LIGERA=1`: entre comandos de los motores 3D y de cómputo alcanza con esperar a que
//! terminen y soltar las cachés de texturas y shaders (los dos escriben y leen por la L2). La completa
//! (frenar la cola entera y soltar la L2) queda para las copias, que no pasan por ella, y para el principio del envío.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::grabacion::{Comando, OrdenDeComputo, OrdenDePasada};
use crate::memoria::Escritura;
use crate::objetos::{BindGroupDk, BufferDk, Ligado, TextureDk};

/// Un recurso: la dirección de su `Arc` (textura o buffer).
pub(crate) type Id = usize;

pub(crate) fn de_textura(t: &Arc<TextureDk>) -> Id {
    Arc::as_ptr(t) as Id
}

pub(crate) fn de_buffer(b: &Arc<BufferDk>) -> Id {
    Arc::as_ptr(b) as Id
}

/// Lo que un comando lee y escribe (`true`: escritura de adjunto de pasada).
#[derive(Debug, Default)]
pub(crate) struct Accesos {
    pub lee: Vec<Id>,
    pub escribe: Vec<(Id, bool)>,
    /// Usa el motor de copias (o algo que no pasa por la L2): su barrera es la completa.
    pub copia: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Riesgos {
    escritos: HashMap<Id, bool>,
    leidos: HashSet<Id>,
    /// Hubo una copia desde la última barrera.
    copiado: bool,
}

impl Riesgos {
    /// Si la barrera antes de `a` puede ser la ligera: ni lo grabado desde la última ni `a` copian.
    pub fn alcanza_ligera(&self, a: &Accesos) -> bool {
        !self.copiado && !a.copia
    }

    /// Si `a` necesita una barrera antes.
    pub fn choca(&self, a: &Accesos) -> bool {
        a.lee.iter().any(|r| self.escritos.contains_key(r))
            || a.escribe.iter().any(|(w, adjunto)| {
                self.leidos.contains(w) || self.escritos.get(w).is_some_and(|antes| !(*adjunto && *antes))
            })
    }

    pub fn barrera(&mut self) {
        self.escritos.clear();
        self.leidos.clear();
        self.copiado = false;
    }

    pub fn anotar(&mut self, a: Accesos) {
        self.copiado |= a.copia;
        self.leidos.extend(a.lee);
        for (w, adjunto) in a.escribe {
            let e = self.escritos.entry(w).or_insert(adjunto);
            *e = *e && adjunto;
        }
    }
}

/// `NV_B_BARRERAS=todas`: la barrera entre cada comando (leído una vez).
pub(crate) fn todas() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("NV_B_BARRERAS").is_ok_and(|v| v.trim() == "todas"))
}

/// `NVSW_BARRERA_LIGERA=1` (leído una vez; por omisión, siempre la completa).
pub(crate) fn ligeras() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("NVSW_BARRERA_LIGERA").is_ok_and(|v| v.trim() == "1"))
}

/// Lo que escriben las escrituras de la cola (con el motor de copias).
pub(crate) fn de_la_cola(esc: &[Escritura]) -> Accesos {
    let mut a = Accesos { copia: !esc.is_empty(), ..Accesos::default() };
    for e in esc {
        match e {
            Escritura::Cero { buffer } | Escritura::Buffer { buffer, .. } => a.escribe.push((de_buffer(buffer), false)),
            Escritura::Textura { destino, .. } => a.escribe.push((de_textura(&destino.textura), false)),
        }
    }
    a
}

/// Los recursos de un grupo: todo se lee; los buffers de almacenamiento que no son de sólo lectura
/// y las imágenes de almacenamiento también se escriben.
fn del_grupo(g: &BindGroupDk, a: &mut Accesos) {
    for (binding, l) in &g.entradas {
        let ty = g.disposicion.entradas.iter().find(|e| e.binding == *binding).map(|e| e.ty);
        let id = match l {
            Ligado::Buffer { buffer, .. } => de_buffer(buffer),
            Ligado::Vista(v) => de_textura(&v.textura),
            Ligado::Sampler(_) => continue,
        };
        a.lee.push(id);
        let escribe = matches!(
            ty,
            Some(wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, .. })
                | Some(wgpu::BindingType::StorageTexture { .. })
        );
        if escribe {
            a.escribe.push((id, false));
        }
    }
}

pub(crate) fn de(c: &Comando) -> Accesos {
    let mut a = Accesos {
        copia: !matches!(c, Comando::Pasada(_) | Comando::Computo(_) | Comando::Timestamp { .. }),
        ..Accesos::default()
    };
    match c {
        Comando::CopiarBuffer { origen, destino, .. } => {
            a.lee.push(de_buffer(origen));
            a.escribe.push((de_buffer(destino), false));
        }
        Comando::CopiarBufferATextura { origen, destino, .. } => {
            a.lee.push(de_buffer(origen));
            a.escribe.push((de_textura(&destino.textura), false));
        }
        Comando::CopiarTexturaABuffer { origen, destino, .. } => {
            a.lee.push(de_textura(&origen.textura));
            a.escribe.push((de_buffer(destino), false));
        }
        Comando::CopiarTexturaATextura { origen, destino, .. } => {
            a.lee.push(de_textura(&origen.textura));
            a.escribe.push((de_textura(&destino.textura), false));
        }
        Comando::LimpiarBuffer { buffer, .. } => a.escribe.push((de_buffer(buffer), false)),
        Comando::LimpiarTextura { textura, .. } => a.escribe.push((de_textura(textura), false)),
        Comando::Pasada(p) => {
            for c in p.colores.iter().flatten() {
                a.escribe.push((de_textura(&c.vista.textura), true));
                if let Some(r) = &c.resolver_en {
                    a.escribe.push((de_textura(&r.textura), true));
                }
            }
            if let Some(ds) = &p.profundidad {
                a.escribe.push((de_textura(&ds.vista.textura), true));
            }
            for o in &p.ordenes {
                match o {
                    OrdenDePasada::BindGroup { grupo: Some(g), .. } => del_grupo(g, &mut a),
                    OrdenDePasada::Indices { buffer, .. } | OrdenDePasada::Vertices { buffer: Some(buffer), .. } => {
                        a.lee.push(de_buffer(buffer))
                    }
                    _ => {}
                }
            }
        }
        Comando::Computo(ordenes) => {
            for o in ordenes {
                if let OrdenDeComputo::BindGroup { grupo: Some(g), .. } = o {
                    del_grupo(g, &mut a);
                }
            }
        }
        Comando::Timestamp { .. } => {}
        Comando::ResolverConsultas { destino, .. } => a.escribe.push((de_buffer(destino), false)),
    }
    a
}
