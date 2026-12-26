//! b226: los pipelines que le faltan a la escena se hacen en un hilo aparte (`NVSW_PIPELINE_FONDO=1`).
//!
//! Hacer uno en el dibujo que lo pide frena el cuadro hasta que está: 0,3 a 1,5 s en la consola
//! (sesión del 23/12, 8 de los 12 peores tirones). Acá el dibujo sigue: si le falta sólo la variante
//! sin prueba de alfa (`super::opaque_variants`) toma el pipeline común, que da la misma imagen; si
//! no hay ninguno se saltea, y el objeto aparece cuando el suyo está hecho.
//!
//! Sólo dibujos con profundidad sobre un destino del tamaño de la pantalla: los demás (texturas que
//! se dibujan una sola vez, pasadas de pantalla completa, menús) lo esperan como antes, porque un
//! dibujo de menos ahí no se corrige en el cuadro siguiente.

use super::{
    build_pipeline, create_module, key_state, rs, wgsl, Device, DrawPacket, Map, PKey, Pipe,
    PipeKey, Shader, VKey,
};
use std::sync::{mpsc, Arc};

/// Cuántos se hacen a la vez: UAM los compila de a uno (`wgpu-dk`), así que más no apuran.
const A_LA_VEZ: usize = 2;

/// Lo que vuelve del hilo: los módulos que hizo, para los próximos pipelines, y el pipeline.
struct Hecho {
    vm: Option<(VKey, wgpu::ShaderModule)>,
    pm: Option<(PKey, wgpu::ShaderModule)>,
    pipe: Result<Pipe, String>,
}

pub(super) struct Fondo {
    encendido: bool,
    en_camino: Map<PipeKey, mpsc::Receiver<Hecho>>,
    hilos: crate::joining::Threads,
    hechos: u32,
    salteados: u64,
    con_el_comun: u64,
    /// Lo último dicho, para no repetir la línea.
    dichos: u32,
}

impl Default for Fondo {
    fn default() -> Self {
        Self {
            encendido: std::env::var("NVSW_PIPELINE_FONDO").is_ok_and(|v| v.trim() == "1"),
            en_camino: Map::default(),
            hilos: Default::default(),
            hechos: 0,
            salteados: 0,
            con_el_comun: 0,
            dichos: 0,
        }
    }
}

impl Fondo {
    pub(super) fn terminar(&mut self) {
        self.hilos.join();
    }
}

pub(super) enum Que {
    /// El dibujo lo espera, como antes.
    Esperar,
    /// Se dibuja con el pipeline común.
    Comun,
    /// No se dibuja este cuadro.
    Saltear,
}

impl Device {
    /// Qué hace un dibujo cuyo pipeline `key` no está hecho; si no lo espera, queda pedido.
    pub(super) fn pipeline_de_fondo(&mut self, key: &PipeKey, p: &DrawPacket) -> Que {
        if !self.fondo.encendido || !self.es_de_la_escena(key) {
            return Que::Esperar;
        }
        if !self.fondo.en_camino.contains_key(key)
            && self.fondo.en_camino.len() < A_LA_VEZ
            && !self.pedir(key, p)
        {
            return Que::Esperar;
        }
        if key.opaque {
            let comun = PipeKey {
                opaque: false,
                alpha: None,
                ..key.clone()
            };
            if matches!(self.pipelines.get(&comun), Some((Some(_), _))) {
                self.fondo.con_el_comun += 1;
                return Que::Comun;
            }
        }
        self.fondo.salteados += 1;
        Que::Saltear
    }

    fn es_de_la_escena(&self, key: &PipeKey) -> bool {
        const ZENABLE: usize = key_state(rs::ZENABLE);
        !key.count
            && key.states[ZENABLE] != 0
            && self.out.ds.is_some()
            && self.out.rt[1..].iter().all(Option::is_none)
            && self.out.rt[0]
                .as_ref()
                .is_some_and(|s| self.screen_sized(s.width, s.height))
    }

    /// Manda a hacer el pipeline de `key`; falso si no se puede (lo hace el dibujo).
    fn pedir(&mut self, key: &PipeKey, p: &DrawPacket) -> bool {
        let r = &p.block;
        let (vs, ps): (Arc<Shader>, Arc<Shader>) = (r.vs.clone(), r.ps.clone());
        self.collect_modules();
        let (vkey, pkey) = self.module_keys(key, &vs, &ps, &r.link.inputs, self.storage_regs);
        let (vm, pm) = match (self.vs_modules.get(&vkey), self.ps_modules.get(&pkey)) {
            // Uno ya rechazado: el camino de siempre lo dice y lo guarda.
            (Some(None), _) | (_, Some(None)) => return false,
            (v, p) => (v.cloned().flatten(), p.cloned().flatten()),
        };
        let samplers: Vec<(u32, u8, bool)> =
            r.samplers.as_slice().iter().map(|(k, _)| *k).collect();
        let forma =
            self.pipeline_shape(key, &ps, vkey.5, &r.link.attributes, p.topology, &samplers);
        let device = self.device.clone();
        let cache = self.pipeline_cache.as_ref().map(|c| c.cache.clone());
        let (tx, rx) = mpsc::channel();
        let hilo = std::thread::Builder::new()
            .name("nv-wgpu-pipeline".into())
            .spawn(move || {
                let modulo = |shader: &Shader, link: &wgsl::Link| -> Result<_, String> {
                    let fuente = wgsl::convert(&shader.program, link).map_err(|e| e.to_string())?;
                    create_module(&device, fuente)
                };
                let (mut vm_hecho, mut pm_hecho) = (None, None);
                let pipe = (|| {
                    let vm = match vm {
                        Some(m) => m,
                        None => {
                            let m = modulo(&vs, &vertex_link(&vkey))?;
                            vm_hecho = Some((vkey, m.clone()));
                            m
                        }
                    };
                    let pm = match pm {
                        Some(m) => m,
                        None => {
                            let m = modulo(&ps, &pixel_link(&pkey))?;
                            pm_hecho = Some((pkey, m.clone()));
                            m
                        }
                    };
                    let job = forma(vm, pm);
                    build_pipeline(&device, cache.as_ref(), &job).map(|p| (p, job.group_layouts))
                })();
                let _ = tx.send(Hecho {
                    vm: vm_hecho,
                    pm: pm_hecho,
                    pipe,
                });
            });
        let Ok(hilo) = hilo else {
            return false;
        };
        self.fondo.hilos.push(hilo);
        self.fondo.en_camino.insert(key.clone(), rx);
        true
    }

    /// Los pipelines terminados, a la caché (cada cuadro, vuelva o no su dibujo).
    pub(super) fn juntar_fondo(&mut self) {
        if self.fondo.en_camino.is_empty() {
            return;
        }
        let mut listos = Vec::new();
        self.fondo.en_camino.retain(|key, rx| match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Ok(h) => {
                listos.push((key.clone(), Some(h)));
                false
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                listos.push((key.clone(), None));
                false
            }
        });
        for (key, hecho) in listos {
            let pipe = match hecho {
                Some(h) => {
                    if let Some((k, m)) = h.vm {
                        self.vs_modules.entry(k).or_insert(Some(m));
                    }
                    if let Some((k, m)) = h.pm {
                        self.ps_modules.entry(k).or_insert(Some(m));
                    }
                    h.pipe
                }
                None => Err("su hilo terminó sin hacerlo".into()),
            };
            let pipe = pipe
                .map_err(|e| self.warn(format!("a pipeline made in the background: {e}")))
                .ok();
            self.fondo.hechos += 1;
            if let Some(c) = &self.pipeline_cache {
                c.touched(self.presents);
            }
            self.pipelines.entry(key).or_insert((pipe, 0));
        }
        if self.fondo.en_camino.is_empty() && self.fondo.hechos >= self.fondo.dichos + 10 {
            self.fondo.dichos = self.fondo.hechos;
            crate::say(&format!(
                "NV_D3D9 wgpu: bloque 226: {} pipelines hechos aparte; {} dibujos salteados y {} con el pipeline común mientras tanto (present {})",
                self.fondo.hechos, self.fondo.salteados, self.fondo.con_el_comun, self.presents
            ));
        }
    }
}

/// Cómo se enlaza el módulo de vértices de `k`.
pub(super) fn vertex_link(k: &VKey) -> wgsl::Link {
    wgsl::Link {
        inputs: k.1.clone(),
        // Every varying at the centroid, whatever the pixel shader declares: no varying is
        // extrapolated outside a thin triangle on a multisampled target (the white orbs; the
        // converter's module documentation).
        centroid: wgsl::centroid_everywhere(k.2.len()),
        varyings: k.2.clone(),
        clip: k.3,
        count: false,
        opaque: false,
        fixed: k.4,
        storage: k.5,
    }
}

/// Cómo se enlaza el módulo de píxeles de `k`.
pub(super) fn pixel_link(k: &PKey) -> wgsl::Link {
    wgsl::Link {
        inputs: Vec::new(),
        centroid: wgsl::centroid_everywhere(k.1.len()),
        varyings: k.1.clone(),
        clip: k.3,
        count: k.2,
        opaque: k.6,
        fixed: k.4,
        storage: k.5,
    }
}
