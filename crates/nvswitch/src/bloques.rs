//! b236: bloques chicos de memoria guardados por hilo. El `malloc` de newlib tiene un solo candado para
//! todo el proceso; en el casino (perfil de b229) el hilo principal lo esperaba unos 2,2 ms por cuadro, el
//! de render 1,5 y otro 1,5. Acá cada hilo guarda los bloques que suelta y los vuelve a dar, y los que le
//! sobran pasan de a lotes a un depósito común, de donde los toma otro hilo (lo que pide el principal lo
//! suele soltar el de render).
//!
//! Cada bloque sigue siendo uno de `malloc`: se pide del tamaño entero que newlib le daría igual (16n+8), así
//! que guardarlo no gasta memoria de más y se puede devolver suelto. Si algo no está a mano (depósito vacío,
//! lleno u ocupado) se va a `malloc`: nadie espera acá, porque en Horizon girar esperando a un hilo de
//! menor prioridad del mismo núcleo no termina.
//!
//! `NVSW_BLOQUES=0` no guarda nada (los tamaños son los mismos, así que se puede apagar en cualquier momento).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Clases de 16 en 16: la `n` guarda bloques de `16n+8` bytes (24, 40 … 2040).
const CLASES: usize = 128;
const MAYOR: usize = 16 * (CLASES - 1) + 8;
/// Lotes que guarda el depósito de cada clase.
const LOTES: usize = 16;
/// Lo que un hilo puede tener guardado, en bytes.
const TOPE: usize = 512 << 10;

/// La clase de un pedido, si es de los que se guardan.
#[inline(always)]
fn clase(layout: Layout) -> Option<usize> {
    (layout.size() <= MAYOR && layout.align() <= 16).then(|| ((layout.size() + 7) / 16).max(1))
}

#[inline(always)]
const fn bytes(clase: usize) -> usize {
    16 * clase + 8
}

/// Bloques por lote: hasta 4 KiB, entre 2 y 32.
#[inline(always)]
const fn por_lote(clase: usize) -> u32 {
    let n = 4096 / bytes(clase);
    if n > 32 {
        32
    } else {
        n as u32
    }
}

#[inline(always)]
fn disposicion(clase: usize) -> Layout {
    // SAFETY: 16 es potencia de dos y el tamaño no pasa de `MAYOR`.
    unsafe { Layout::from_size_align_unchecked(bytes(clase), 16) }
}

/// Bloques libres enlazados por su primera palabra.
#[derive(Clone, Copy)]
struct Lista {
    primero: *mut u8,
    cuantos: u32,
}

const VACIA: Lista = Lista {
    primero: null_mut(),
    cuantos: 0,
};

impl Lista {
    #[inline(always)]
    unsafe fn poner(&mut self, p: *mut u8) {
        // SAFETY: `p` es un bloque libre de 24 bytes o más, alineado a 16.
        unsafe { p.cast::<*mut u8>().write(self.primero) };
        self.primero = p;
        self.cuantos += 1;
    }
    #[inline(always)]
    unsafe fn sacar(&mut self) -> *mut u8 {
        let p = self.primero;
        // SAFETY: la lista no está vacía y su primera palabra es el siguiente.
        self.primero = unsafe { p.cast::<*mut u8>().read() };
        self.cuantos -= 1;
        p
    }
}

/// Lo guardado por un hilo: por clase, el lote en uso y otro que está lleno o vacío (con uno solo, un hilo
/// que pide y suelta justo en el borde iría al depósito cada vez).
struct Hilo {
    en_uso: [Lista; CLASES],
    otro: [Lista; CLASES],
    bytes: usize,
}

thread_local! {
    // Sin destructor: no registra nada, y anda también mientras el hilo se cierra.
    static HILO: UnsafeCell<Hilo> = const {
        UnsafeCell::new(Hilo { en_uso: [VACIA; CLASES], otro: [VACIA; CLASES], bytes: 0 })
    };
}

/// El depósito de una clase: lotes llenos.
#[repr(align(64))]
struct Deposito {
    ocupado: AtomicBool,
    lotes: UnsafeCell<([*mut u8; LOTES], usize)>,
}

// SAFETY: `lotes` sólo se toca con `ocupado` tomado.
unsafe impl Sync for Deposito {}

static DEPOSITOS: [Deposito; CLASES] = [const {
    Deposito {
        ocupado: AtomicBool::new(false),
        lotes: UnsafeCell::new(([null_mut(); LOTES], 0)),
    }
}; CLASES];

impl Deposito {
    #[inline]
    fn con<R>(&self, f: impl FnOnce(&mut ([*mut u8; LOTES], usize)) -> R) -> Option<R> {
        if self.ocupado.swap(true, Ordering::Acquire) {
            return None;
        }
        // SAFETY: `ocupado` es de este hilo hasta el `store`.
        let r = f(unsafe { &mut *self.lotes.get() });
        self.ocupado.store(false, Ordering::Release);
        Some(r)
    }
    fn dejar(&self, lote: *mut u8) -> bool {
        self.con(|(lotes, n)| {
            let entra = *n < LOTES;
            if entra {
                lotes[*n] = lote;
                *n += 1;
            }
            entra
        })
        .unwrap_or(false)
    }
    fn llevar(&self) -> Option<*mut u8> {
        self.con(|(lotes, n)| {
            *n = n.checked_sub(1)?;
            Some(lotes[*n])
        })
        .flatten()
    }
}

static APAGADO: AtomicBool = AtomicBool::new(false);
/// Pedidos chicos que fueron a `malloc`, bloques chicos que fueron a `free` y lotes tomados del depósito.
static A_MALLOC: AtomicU64 = AtomicU64::new(0);
static A_FREE: AtomicU64 = AtomicU64::new(0);
static LLEVADOS: AtomicU64 = AtomicU64::new(0);

/// `NVSW_BLOQUES=0`: no guarda ni da más bloques guardados.
#[allow(dead_code)]
pub fn apagar() {
    APAGADO.store(true, Ordering::Relaxed);
}

/// Los pedidos a `malloc`, los `free` y los lotes tomados desde la última vez.
#[allow(dead_code)]
pub fn cuentas() -> (u64, u64, u64) {
    let c = |x: &AtomicU64| x.swap(0, Ordering::Relaxed);
    (c(&A_MALLOC), c(&A_FREE), c(&LLEVADOS))
}

/// El asignador: el del sistema con lo guardado adelante.
pub struct Bloques;

#[cold]
#[inline(never)]
fn a_malloc(clase: usize) -> *mut u8 {
    A_MALLOC.fetch_add(1, Ordering::Relaxed);
    // SAFETY: una disposición válida y no vacía.
    unsafe { System.alloc(disposicion(clase)) }
}

#[cold]
#[inline(never)]
unsafe fn a_free(p: *mut u8, clase: usize) {
    A_FREE.fetch_add(1, Ordering::Relaxed);
    // SAFETY: `p` lo dio `a_malloc` con esta misma clase.
    unsafe { System.dealloc(p, disposicion(clase)) };
}

/// Suelta una lista entera.
unsafe fn soltar(mut lista: Lista, clase: usize) {
    while lista.cuantos != 0 {
        // SAFETY: bloques libres de esa clase, que nadie más tiene.
        unsafe { a_free(lista.sacar(), clase) };
    }
}

/// El lote en uso está vacío: el otro, uno del depósito, o `malloc`.
#[cold]
#[inline(never)]
fn reponer(h: &mut Hilo, clase: usize) -> *mut u8 {
    if h.otro[clase].cuantos != 0 {
        h.en_uso[clase] = std::mem::replace(&mut h.otro[clase], VACIA);
    } else if let Some(primero) = DEPOSITOS[clase].llevar() {
        LLEVADOS.fetch_add(1, Ordering::Relaxed);
        let cuantos = por_lote(clase);
        h.en_uso[clase] = Lista { primero, cuantos };
        h.bytes += bytes(clase) * cuantos as usize;
    } else {
        return a_malloc(clase);
    }
    h.bytes -= bytes(clase);
    // SAFETY: la lista recién puesta no está vacía.
    unsafe { h.en_uso[clase].sacar() }
}

/// El lote en uso está lleno: pasa a ser el otro, y el otro (si estaba lleno) va al depósito.
#[cold]
#[inline(never)]
unsafe fn correr(h: &mut Hilo, clase: usize) {
    let sobra = std::mem::replace(&mut h.otro[clase], h.en_uso[clase]);
    h.en_uso[clase] = VACIA;
    if sobra.cuantos != 0 {
        h.bytes -= bytes(clase) * sobra.cuantos as usize;
        if !DEPOSITOS[clase].dejar(sobra.primero) {
            // SAFETY: el lote ya no es del hilo ni del depósito.
            unsafe { soltar(sobra, clase) };
        }
    }
}

/// Lo guardado por el hilo que termina vuelve al sistema.
#[allow(dead_code)]
#[inline(never)]
pub fn fin_de_hilo() {
    HILO.with(|h| {
        // SAFETY: sólo este hilo toca lo suyo, y `soltar` no vuelve a entrar acá.
        let h = unsafe { &mut *h.get() };
        for clase in 1..CLASES {
            for lista in [&mut h.en_uso[clase], &mut h.otro[clase]] {
                // SAFETY: la lista deja de ser del hilo antes de soltarse.
                unsafe { soltar(std::mem::replace(lista, VACIA), clase) };
            }
        }
        h.bytes = 0;
    });
}

// SAFETY: cada bloque es de `System`, del tamaño de su clase (al menos el pedido) y alineado a 16; está en
// una sola lista o en manos de quien lo pidió. Lo que no es de una clase va a `System` tal cual.
unsafe impl GlobalAlloc for Bloques {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(clase) = clase(layout) else {
            // SAFETY: el contrato de `alloc`.
            return unsafe { System.alloc(layout) };
        };
        if APAGADO.load(Ordering::Relaxed) {
            return a_malloc(clase);
        }
        HILO.with(|h| {
            // SAFETY: sólo este hilo, y nada de acá adentro vuelve a pedir memoria por este asignador.
            let h = unsafe { &mut *h.get() };
            if h.en_uso[clase].cuantos == 0 {
                return reponer(h, clase);
            }
            h.bytes -= bytes(clase);
            // SAFETY: no está vacía.
            unsafe { h.en_uso[clase].sacar() }
        })
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if clase(layout).is_none() {
            // SAFETY: el contrato de `alloc_zeroed`.
            return unsafe { System.alloc_zeroed(layout) };
        }
        // SAFETY: el contrato de `alloc`; el bloque tiene al menos `size` bytes.
        unsafe {
            let p = self.alloc(layout);
            if !p.is_null() {
                p.write_bytes(0, layout.size());
            }
            p
        }
    }

    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        let Some(clase) = clase(layout) else {
            // SAFETY: el contrato de `dealloc`: lo dio `System` con esta disposición.
            return unsafe { System.dealloc(p, layout) };
        };
        HILO.with(|h| {
            // SAFETY: como en `alloc`.
            let h = unsafe { &mut *h.get() };
            if h.bytes + bytes(clase) > TOPE || APAGADO.load(Ordering::Relaxed) {
                // SAFETY: el bloque es de esta clase.
                return unsafe { a_free(p, clase) };
            }
            // SAFETY: el bloque está libre y es de esta clase.
            unsafe {
                if h.en_uso[clase].cuantos == por_lote(clase) {
                    correr(h, clase);
                }
                h.en_uso[clase].poner(p);
            }
            h.bytes += bytes(clase);
        });
    }

    #[inline]
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, nuevo: usize) -> *mut u8 {
        // SAFETY: el llamador garantiza que `nuevo` con esta alineación es una disposición válida.
        let otra = unsafe { Layout::from_size_align_unchecked(nuevo, layout.align()) };
        match (clase(layout), clase(otra)) {
            // SAFETY: el contrato de `realloc`.
            (None, None) => unsafe { System.realloc(p, layout, nuevo) },
            (Some(a), Some(b)) if a == b => p,
            // SAFETY: el bloque nuevo es otro; se copia lo que entra en los dos.
            _ => unsafe {
                let q = self.alloc(otra);
                if !q.is_null() {
                    q.copy_from_nonoverlapping(p, layout.size().min(nuevo));
                    self.dealloc(p, layout);
                }
                q
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[global_allocator]
    static A: Bloques = Bloques;

    fn azar(x: &mut u64) -> usize {
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        (*x >> 20) as usize
    }

    /// Un bloque con su marca en cada byte.
    struct Marcado(*mut u8, Layout, u8);
    // SAFETY: un bloque de memoria de un solo dueño.
    unsafe impl Send for Marcado {}
    impl Marcado {
        fn nuevo(x: &mut u64) -> Self {
            let n = azar(x) % if azar(x) % 8 == 0 { 5000 } else { 600 } + 1;
            let l = Layout::from_size_align(n, 1 << (azar(x) % 7)).unwrap();
            let ceros = azar(x) % 4 == 0;
            // SAFETY: `n` no es 0.
            let p = unsafe {
                if ceros {
                    A.alloc_zeroed(l)
                } else {
                    A.alloc(l)
                }
            };
            assert!(!p.is_null() && p as usize % l.align() == 0);
            let m = azar(x) as u8;
            // SAFETY: el bloque tiene `n` bytes.
            unsafe {
                assert!(!ceros || (0..n).all(|i| *p.add(i) == 0));
                p.write_bytes(m, n);
            }
            Marcado(p, l, m)
        }
        fn mirar(&self, n: usize) {
            // SAFETY: los primeros `n` bytes son del bloque y están escritos.
            assert!(
                unsafe { (0..n).all(|i| *self.0.add(i) == self.2) },
                "pisado"
            );
        }
        fn cambiar(&mut self, x: &mut u64) {
            let n = azar(x) % 3000 + 1;
            self.mirar(self.1.size());
            // SAFETY: el bloque es de este asignador con esa disposición.
            self.0 = unsafe { A.realloc(self.0, self.1, n) };
            self.mirar(n.min(self.1.size()));
            self.1 = Layout::from_size_align(n, self.1.align()).unwrap();
            unsafe { self.0.write_bytes(self.2, n) };
        }
    }
    impl Drop for Marcado {
        fn drop(&mut self) {
            self.mirar(self.1.size());
            // SAFETY: como en `cambiar`.
            unsafe { A.dealloc(self.0, self.1) };
        }
    }

    /// Ocho hilos piden, agrandan, se pasan bloques en ronda y los sueltan: ninguno se pisa.
    #[test]
    fn nadie_pisa_el_bloque_de_otro() {
        let (tx, mut rx): (Vec<_>, Vec<_>) = (0..8).map(|_| mpsc::channel::<Marcado>()).unzip();
        let hilos: Vec<_> = (0..8usize)
            .map(|k| {
                let (otro, mio) = (tx[(k + 1) % 8].clone(), rx.remove(0));
                std::thread::spawn(move || {
                    let mut x = 0x9e37_79b9_7f4a_7c15u64.wrapping_mul(k as u64 + 1);
                    let mut vivos: Vec<Marcado> = Vec::new();
                    for vuelta in 0..300_000 {
                        match azar(&mut x) % 8 {
                            0..=3 => vivos.push(Marcado::nuevo(&mut x)),
                            4 if !vivos.is_empty() => {
                                let i = azar(&mut x) % vivos.len();
                                vivos[i].cambiar(&mut x);
                            }
                            5 if !vivos.is_empty() => {
                                let i = azar(&mut x) % vivos.len();
                                let _ = otro.send(vivos.swap_remove(i));
                            }
                            _ => {
                                if !vivos.is_empty() {
                                    let i = azar(&mut x) % vivos.len();
                                    drop(vivos.swap_remove(i));
                                }
                            }
                        }
                        while let Ok(b) = mio.try_recv() {
                            drop(b);
                        }
                        if vuelta % 1000 == 0 {
                            vivos.truncate(200);
                        }
                    }
                    drop(vivos);
                    let guardado = HILO.with(|h| unsafe {
                        let h = &*h.get();
                        let suma: usize = (1..CLASES)
                            .map(|c| (h.en_uso[c].cuantos + h.otro[c].cuantos) as usize * bytes(c))
                            .sum();
                        assert_eq!(suma, h.bytes);
                        h.bytes
                    });
                    assert!(guardado <= TOPE + 8192);
                    fin_de_hilo();
                })
            })
            .collect();
        drop(tx);
        for h in hilos {
            h.join().unwrap();
        }
    }

    /// Uno pide y otro suelta, como el principal y el de render: los lotes vuelven por el depósito.
    #[test]
    fn lo_que_suelta_otro_hilo_vuelve() {
        let (tx, rx) = mpsc::sync_channel::<Vec<Marcado>>(1);
        let suelta = std::thread::spawn(move || rx.into_iter().for_each(drop));
        let l = Layout::from_size_align(100, 8).unwrap();
        for _ in 0..2000 {
            let lote = (0..200)
                .map(|_| {
                    // SAFETY: 100 bytes, escritos enteros.
                    let p = unsafe { A.alloc(l) };
                    unsafe { p.write_bytes(7, 100) };
                    Marcado(p, l, 7)
                })
                .collect();
            tx.send(lote).unwrap();
        }
        drop(tx);
        suelta.join().unwrap();
        let llevados = LLEVADOS.load(Ordering::Relaxed);
        println!(
            "lotes tomados del depósito: {llevados} (400000 pedidos en lotes de {})",
            por_lote(6)
        );
        assert!(llevados > 3000);
    }

    #[test]
    fn las_clases_cubren_su_tamano() {
        for n in 0..=MAYOR {
            let c = clase(Layout::from_size_align(n, 8).unwrap()).unwrap();
            assert!(c < CLASES && bytes(c) >= n && (n <= 24 || bytes(c - 1) < n));
            assert!(por_lote(c) >= 2);
        }
        assert!(clase(Layout::from_size_align(MAYOR + 1, 8).unwrap()).is_none());
        assert!(clase(Layout::from_size_align(64, 32).unwrap()).is_none());
    }
}
