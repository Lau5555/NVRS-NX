//! Las respuestas de las consultas de oclusión, leídas sin esperar al hilo de render.
//!
//! Copiado de `d3d9-wgpu/src/answers.rs` (código puro, sin GPU): el backend postea el conteo
//! cuando lo tiene y el lado del juego lo lee cuando pregunta. Etapa 2b: el contador no emite
//! consultas; el tipo queda para que el modelo y el host no cambien.

use d3d9_stream::Handle;
use std::collections::HashMap;
use std::sync::Mutex;

/// Una consulta como el backend la llevó a cabo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// Cuántas consultas hizo el backend en este handle (una destruida y hecha de nuevo ahí es
    /// otra), como el lado del juego cuenta sus `CreateQuery`.
    pub made: u64,
    /// Una consulta de oclusión (las demás las contesta el modelo del device, no acá).
    pub occlusion: bool,
    /// Los `D3DISSUE_END` que el backend llevó a cabo sobre ella.
    pub ends: u64,
    /// El conteo del último, cuando la GPU lo tiene.
    pub count: Option<u32>,
}

/// Las respuestas por handle, compartidas por el backend (que postea) y el lado del juego (que
/// lee).
#[derive(Debug, Default)]
pub struct QueryAnswers(Mutex<HashMap<Handle, Answer>>);

impl QueryAnswers {
    fn with<R>(&self, f: impl FnOnce(&mut HashMap<Handle, Answer>) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn get(&self, query: Handle) -> Option<Answer> {
        self.with(|m| m.get(&query).copied())
    }

    pub fn made(&self, query: Handle, occlusion: bool) {
        self.with(|m| {
            let a = m.entry(query).or_default();
            *a = Answer {
                made: a.made + 1,
                occlusion,
                ends: 0,
                count: None,
            };
        });
    }

    pub fn ended(&self, query: Handle) -> u64 {
        self.with(|m| {
            let a = m.entry(query).or_default();
            a.ends += 1;
            a.count = None;
            a.ends
        })
    }

    pub fn awaits(&self, query: Handle, ends: u64) -> bool {
        self.with(|m| m.get(&query).is_some_and(|a| a.ends == ends))
    }

    pub fn post(&self, query: Handle, ends: u64, count: u32) {
        self.with(|m| {
            if let Some(a) = m.get_mut(&query) {
                if a.ends == ends {
                    a.count = Some(count);
                }
            }
        });
    }
}
