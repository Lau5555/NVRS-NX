//! b207: la ruta de medición (`ruta.txt` de la SD con `NVSW_RUTA=1`). El recorrido del bloque 76
//! camina por tiempo, así que cada corrida termina en otro lugar, y sólo conoce una zona. Esta ruta
//! encadena órdenes de la consola del juego (teletransportar, fijar ángulo, hora y clima) con tramos
//! medidos cuadro por cuadro: en el mismo lugar y mirando lo mismo en cada corrida.
//!
//! Una línea por paso; `#` comenta:
//! - `menu S`: S segundos seguidos en el menú principal.
//! - `orden TEXTO`: una línea de consola; sigue cuando el juego la corrió.
//! - `mundo S`: S segundos seguidos en partida, sin menús ni cargas.
//! - `mover S [izq X Y] [der X Y] [boton B]...`: mando puesto S segundos, sin medir.
//! - `medir ETIQUETA S [...]`: lo mismo, midiendo.
//!
//! X e Y van de -1 a 1. Botones: a b x y l r zl zr mas menos, como en el mando. Con la ruta en
//! marcha el mando físico no llega al juego. Sin dependencias del motor: se prueba solo.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mando {
    /// Izquierdo X, Y; derecho X, Y.
    pub sticks: [i16; 4],
    /// Los bits de `HidNpadButton`.
    pub botones: u64,
}

#[derive(Clone, Debug, PartialEq)]
enum Paso {
    Menu(f64),
    Mundo(f64),
    Orden(String),
    Tramo { etiqueta: Option<String>, segundos: f64, mando: Mando },
}

/// Lo que el host ve en un cuadro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pantalla {
    Juego,
    MenuPrincipal,
    Otra,
}

/// Lo que el host tiene que hacer después de un cuadro.
#[derive(Clone, Debug, PartialEq)]
pub enum Accion {
    /// Correr esta línea en la consola del juego y avisar con [`Ruta::orden_hecha`].
    Orden(String),
    /// El mando desde ahora (`None`: el físico).
    Mando(Option<Mando>),
    Linea(String),
    /// Terminó o se cortó: el detalle por cuadro para `ruta.csv`.
    Fin(String),
}

/// Lo que se espera de más antes de cortar la ruta.
const LIMITE: f64 = 240.0;

struct Cuadro {
    tramo: usize,
    ms: f32,
    dibujos: u32,
}

pub struct Ruta {
    pasos: Vec<Paso>,
    actual: usize,
    /// Cuándo empezó el paso actual, y desde cuándo se cumple lo que espera.
    inicio: Option<f64>,
    cumple: Option<f64>,
    orden: Option<bool>,
    ultimo: Option<(f64, u64)>,
    tramos: Vec<String>,
    cuadros: Vec<Cuadro>,
    terminada: bool,
}

fn numero(p: Option<&str>, que: &str) -> Result<f64, String> {
    p.and_then(|p| p.parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("falta {que}"))
}

fn segundos(p: Option<&str>) -> Result<f64, String> {
    let s = numero(p, "los segundos")?;
    if (0.0..=600.0).contains(&s) { Ok(s) } else { Err(format!("{s} segundos fuera de 0..600")) }
}

fn mando<'a>(mut p: impl Iterator<Item = &'a str>) -> Result<Mando, String> {
    let mut m = Mando::default();
    while let Some(que) = p.next() {
        match que {
            "izq" | "der" => {
                let en = if que == "izq" { 0 } else { 2 };
                for i in 0..2 {
                    let v = numero(p.next(), "un eje")?;
                    m.sticks[en + i] = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
                }
            }
            "boton" => {
                let b = p.next().unwrap_or("");
                let bit = ["a", "b", "x", "y", "", "", "l", "r", "zl", "zr", "mas", "menos"]
                    .iter()
                    .position(|n| !n.is_empty() && *n == b)
                    .ok_or_else(|| format!("no conozco el botón «{b}»"))?;
                m.botones |= 1 << bit;
            }
            _ => return Err(format!("no entiendo «{que}»")),
        }
    }
    Ok(m)
}

fn paso(linea: &str) -> Result<Paso, String> {
    let mut p = linea.split_whitespace();
    let que = p.next().unwrap_or("");
    let solo = |s: f64, mut p: std::str::SplitWhitespace<'_>| match p.next() {
        None => Ok(s),
        Some(x) => Err(format!("sobra «{x}»")),
    };
    match que {
        "menu" => { let s = segundos(p.next())?; Ok(Paso::Menu(solo(s, p)?)) }
        "mundo" => { let s = segundos(p.next())?; Ok(Paso::Mundo(solo(s, p)?)) }
        "orden" => {
            let t = linea[que.len()..].trim();
            if t.is_empty() { Err("orden vacía".into()) } else { Ok(Paso::Orden(t.into())) }
        }
        "mover" => {
            let segundos = segundos(p.next())?;
            Ok(Paso::Tramo { etiqueta: None, segundos, mando: mando(p)? })
        }
        "medir" => {
            let etiqueta = p.next().filter(|e| e.parse::<f64>().is_err()).ok_or("falta la etiqueta")?;
            let segundos = segundos(p.next())?;
            Ok(Paso::Tramo { etiqueta: Some(etiqueta.into()), segundos, mando: mando(p)? })
        }
        _ => Err(format!("no conozco «{que}»")),
    }
}

/// El valor en la posición `q` (0 a 1) de una lista ordenada.
fn percentil(v: &[f32], q: f64) -> f32 {
    if v.is_empty() { return 0.0; }
    v[((v.len() - 1) as f64 * q).round() as usize]
}

impl Ruta {
    /// Los pasos de `texto`, o la línea que no se entiende.
    pub fn leer(texto: &str) -> Result<Ruta, String> {
        let mut pasos = Vec::new();
        for (n, l) in texto.lines().enumerate() {
            let l = l.split('#').next().unwrap_or("").trim();
            if !l.is_empty() {
                pasos.push(paso(l).map_err(|e| format!("línea {}: {e}", n + 1))?);
            }
        }
        if pasos.is_empty() { return Err("sin pasos".into()); }
        Ok(Ruta { pasos, actual: 0, inicio: None, cumple: None, orden: None, ultimo: None,
            tramos: Vec::new(), cuadros: Vec::new(), terminada: false })
    }

    pub fn pasos(&self) -> usize { self.pasos.len() }

    pub fn terminada(&self) -> bool { self.terminada }

    /// La orden pedida corrió (`ok`: el juego la compiló).
    pub fn orden_hecha(&mut self, ok: bool) {
        if matches!(self.pasos.get(self.actual), Some(Paso::Orden(_))) && self.inicio.is_some() {
            self.orden = Some(ok);
        }
    }

    fn cerrar(&mut self, linea: String, out: &mut Vec<Accion>) {
        self.terminada = true;
        let mut csv = String::from("tramo,ms,dibujos\n");
        for c in &self.cuadros {
            csv.push_str(&format!("{},{:.2},{}\n", self.tramos[c.tramo], c.ms, c.dibujos));
        }
        out.extend([Accion::Mando(None), Accion::Linea(linea), Accion::Fin(csv)]);
    }

    fn resumen(&self, tramo: usize, donde: [f32; 4]) -> String {
        let mut ms: Vec<f32> = Vec::new();
        let mut dibujos = 0u64;
        for c in self.cuadros.iter().filter(|c| c.tramo == tramo) {
            ms.push(c.ms);
            dibujos += u64::from(c.dibujos);
        }
        let n = ms.len().max(1);
        let total: f32 = ms.iter().sum();
        ms.sort_by(f32::total_cmp);
        format!(
            "[ruta207] tramo={} cuadros={} segundos={:.1} fps={:.2} p50={:.1} p95={:.1} p99={:.1} max={:.1} \
             sobre100={} dibujos={:.1} fin={:.0},{:.0},{:.0},{:.3}",
            self.tramos[tramo], ms.len(), total / 1000.0,
            if total > 0.0 { ms.len() as f32 * 1000.0 / total } else { 0.0 },
            percentil(&ms, 0.5), percentil(&ms, 0.95), percentil(&ms, 0.99), percentil(&ms, 1.0),
            ms.iter().filter(|m| **m > 100.0).count(), dibujos as f64 / n as f64,
            donde[0], donde[1], donde[2], donde[3],
        )
    }

    /// Después de cada cuadro: la hora en segundos, qué se ve, los dibujos hechos hasta ahora y dónde
    /// está el jugador (x, y, z y el ángulo z).
    pub fn cuadro(&mut self, ahora: f64, pantalla: Pantalla, dibujos: u64, donde: [f32; 4]) -> Vec<Accion> {
        let mut out = Vec::new();
        if self.terminada { return out; }
        let antes = self.ultimo.replace((ahora, dibujos));
        let nuevo = self.inicio.is_none();
        let inicio = *self.inicio.get_or_insert(ahora);
        let Some(paso) = self.pasos.get(self.actual).cloned() else {
            self.cerrar("[ruta207] terminada".into(), &mut out);
            return out;
        };
        let listo = match &paso {
            Paso::Menu(s) | Paso::Mundo(s) => {
                let quiere = if matches!(paso, Paso::Menu(_)) { Pantalla::MenuPrincipal } else { Pantalla::Juego };
                if pantalla == quiere {
                    ahora - *self.cumple.get_or_insert(ahora) >= *s
                } else {
                    self.cumple = None;
                    false
                }
            }
            Paso::Orden(t) => {
                if nuevo {
                    self.orden = None;
                    out.push(Accion::Orden(t.clone()));
                }
                match self.orden {
                    Some(false) => {
                        self.cerrar(format!("[ruta207] cortada: no compiló «{t}»"), &mut out);
                        return out;
                    }
                    hecha => hecha.is_some(),
                }
            }
            Paso::Tramo { etiqueta, segundos, mando } => {
                if nuevo {
                    out.push(Accion::Mando(Some(mando.clone())));
                    if let Some(e) = etiqueta { self.tramos.push(e.clone()); }
                } else if etiqueta.is_some() {
                    if pantalla != Pantalla::Juego {
                        let e = etiqueta.as_deref().unwrap_or("");
                        self.cerrar(format!("[ruta207] cortada: menú o carga durante «{e}»"), &mut out);
                        return out;
                    }
                    if let Some((t, d)) = antes {
                        self.cuadros.push(Cuadro {
                            tramo: self.tramos.len() - 1,
                            ms: ((ahora - t) * 1000.0) as f32,
                            dibujos: u32::try_from(dibujos.saturating_sub(d)).unwrap_or(u32::MAX),
                        });
                    }
                }
                let listo = !nuevo && ahora - inicio >= *segundos;
                if listo {
                    out.push(Accion::Mando(Some(Mando::default())));
                    if etiqueta.is_some() {
                        out.push(Accion::Linea(self.resumen(self.tramos.len() - 1, donde)));
                    }
                }
                listo
            }
        };
        if listo {
            self.actual += 1;
            self.inicio = None;
            self.cumple = None;
        } else if ahora - inicio > LIMITE && !matches!(paso, Paso::Tramo { .. }) {
            self.cerrar(format!("[ruta207] cortada: {LIMITE:.0} s esperando {paso:?}"), &mut out);
        }
        out
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const AQUI: [f32; 4] = [1.0, 2.0, 3.0, 0.5];

    #[test]
    fn lee_los_pasos_y_dice_que_linea_falla() {
        let r = Ruta::leer("# nada\nmenu 5\norden player.moveto 000cdefd # Helios\nmundo 8\n\
            mover 1.5 der 0.5 0\nmedir helios 20 izq 0 1 der -1 0.25 boton zr boton a\n").unwrap();
        assert_eq!(r.pasos(), 5);
        assert_eq!(r.pasos[1], Paso::Orden("player.moveto 000cdefd".into()));
        let Paso::Tramo { etiqueta, segundos, mando } = &r.pasos[4] else { panic!() };
        assert_eq!((etiqueta.as_deref(), *segundos), (Some("helios"), 20.0));
        assert_eq!(mando.sticks, [0, 32767, -32767, 8191]);
        assert_eq!(mando.botones, (1 << 9) | 1);
        for (t, que) in [("menu", "línea 1: falta los"), ("mundo 5 6", "sobra"), ("\nbailar 3", "línea 2: no conozco"),
            ("orden", "vacía"), ("medir 20", "etiqueta"), ("mover 9 boton home", "botón"), ("mover 700", "fuera"),
            ("mover 3 izq 1", "eje"), ("# sólo\n", "sin pasos"), ("menu nan", "falta")] {
            let e = Ruta::leer(t).err().unwrap_or_default();
            assert!(e.contains(que), "{t:?}: {e}");
        }
    }

    fn lineas(a: &[Accion]) -> Vec<&str> {
        a.iter().filter_map(|a| if let Accion::Linea(l) = a { Some(l.as_str()) } else { None }).collect()
    }

    #[test]
    fn recorre_la_ruta_y_mide_solo_el_tramo() {
        let mut r = Ruta::leer("menu 1\norden load X\nmundo 1\nmedir a 1 izq 0 1").unwrap();
        // El menú tiene que durar 1 s seguido: la interrupción empieza de nuevo.
        assert!(r.cuadro(0.0, Pantalla::MenuPrincipal, 0, AQUI).is_empty());
        r.cuadro(0.5, Pantalla::Otra, 0, AQUI);
        r.cuadro(0.6, Pantalla::MenuPrincipal, 0, AQUI);
        r.cuadro(1.2, Pantalla::MenuPrincipal, 0, AQUI);
        assert_eq!(r.actual, 0);
        r.cuadro(1.6, Pantalla::MenuPrincipal, 0, AQUI);
        assert_eq!(r.actual, 1);
        assert_eq!(r.cuadro(1.7, Pantalla::MenuPrincipal, 0, AQUI), [Accion::Orden("load X".into())]);
        assert!(r.cuadro(1.8, Pantalla::Otra, 0, AQUI).is_empty(), "la orden se pide una vez");
        r.orden_hecha(true);
        r.cuadro(1.9, Pantalla::Juego, 0, AQUI);
        r.cuadro(2.0, Pantalla::Juego, 0, AQUI);
        r.cuadro(3.0, Pantalla::Juego, 100, AQUI);
        let m = Mando { sticks: [0, 32767, 0, 0], botones: 0 };
        assert_eq!(r.cuadro(3.1, Pantalla::Juego, 200, AQUI), [Accion::Mando(Some(m))]);
        // Diez cuadros de 100 ms y 50 dibujos; el que puso el mando no cuenta.
        let mut a = Vec::new();
        for i in 1..=10 {
            a = r.cuadro(3.1 + 0.1001 * f64::from(i), Pantalla::Juego, 200 + 50 * i as u64, AQUI);
        }
        assert_eq!(a[0], Accion::Mando(Some(Mando::default())));
        let l = lineas(&a)[0].to_string();
        assert!(l.contains("tramo=a cuadros=10 ") && l.contains("fps=9.99") && l.contains("dibujos=50.0"), "{l}");
        assert!(l.contains("p50=100.1") && l.contains("sobre100=10") && l.contains("fin=1,2,3,0.500"), "{l}");
        let a = r.cuadro(5.0, Pantalla::Juego, 900, AQUI);
        assert_eq!(a[0], Accion::Mando(None));
        assert_eq!(lineas(&a), ["[ruta207] terminada"]);
        let Accion::Fin(csv) = &a[2] else { panic!() };
        assert_eq!(csv.lines().count(), 11);
        assert!(csv.contains("\na,100.10,50\n"));
        assert!(r.terminada() && r.cuadro(6.0, Pantalla::Juego, 900, AQUI).is_empty());
    }

    #[test]
    fn se_corta_y_suelta_el_mando() {
        let corta = |texto: &str, f: &dyn Fn(&mut Ruta) -> Vec<Accion>, que: &str| {
            let mut r = Ruta::leer(texto).unwrap();
            let a = f(&mut r);
            assert!(lineas(&a)[0].contains(que), "{a:?}");
            assert!(a.contains(&Accion::Mando(None)) && r.terminada());
        };
        corta("orden malo", &|r| {
            r.cuadro(0.0, Pantalla::Juego, 0, AQUI);
            r.orden_hecha(false);
            r.cuadro(0.1, Pantalla::Juego, 0, AQUI)
        }, "no compiló «malo»");
        corta("mundo 5", &|r| {
            r.cuadro(0.0, Pantalla::Otra, 0, AQUI);
            r.cuadro(241.0, Pantalla::Otra, 0, AQUI)
        }, "esperando Mundo");
        corta("medir a 9", &|r| {
            r.cuadro(0.0, Pantalla::Juego, 0, AQUI);
            r.cuadro(0.1, Pantalla::Otra, 0, AQUI)
        }, "carga durante «a»");
    }

    #[test]
    fn los_percentiles() {
        let v: Vec<f32> = (1..=100).map(|i| i as f32).collect();
        assert_eq!([percentil(&v, 0.0), percentil(&v, 0.95), percentil(&v, 1.0)], [1.0, 95.0, 100.0]);
        assert_eq!(percentil(&[], 0.5), 0.0);
    }
}
