//! A geometry decal's projection of one skinned vertex (the vertex loop of `00685ef0`) in one go, for the main
//! thread's precision. The loop projects every vertex of the body an impact hits, with eight calls a vertex; a fight
//! spent about 6 ms a frame there on the console.
//!
//! The steps are the exe's, in its order, on floats: at 24 bits an x87 step on two floats rounds as the float step
//! does, as long as the result is a normal float or an exact zero. A vertex with any other result is refused
//! ([`Projection::vertex`] answers nothing) and goes through the calls.

/// What the vertices share: the target's transform (rotation by rows, translation, scale), the projection's rotation
/// and translation, the decal's direction in the target's space and its size.
pub struct Projection {
    pub rotation: [f32; 9],
    pub translation: [f32; 3],
    pub scale: f32,
    pub projection: [f32; 9],
    pub origin: [f32; 3],
    pub direction: [f32; 3],
    pub size: f32,
}

/// Float steps that remember whether one left the normal floats.
struct Steps {
    sound: bool,
}

impl Steps {
    #[inline(always)]
    fn mul(&mut self, a: f32, b: f32) -> f32 {
        let r = a * b;
        self.sound &= (r.abs() >= f32::MIN_POSITIVE && r.is_finite()) | (a == 0.0) | (b == 0.0);
        r
    }
    #[inline(always)]
    fn add(&mut self, a: f32, b: f32) -> f32 {
        let r = a + b;
        self.sound &= (r.abs() >= f32::MIN_POSITIVE && r.is_finite()) | (r == 0.0);
        r
    }
    #[inline(always)]
    fn div(&mut self, a: f32, b: f32) -> f32 {
        let r = a / b;
        self.sound &= (r.abs() >= f32::MIN_POSITIVE && r.is_finite()) | (a == 0.0);
        r
    }
}

impl Projection {
    /// The three words the loop stores for a vertex at `position` with `normal`: its place in the decal's square and
    /// its strength. None: a step left the normal floats, or a word is not finite.
    #[inline(always)]
    pub fn vertex(&self, position: [f32; 3], normal: [f32; 3]) -> Option<[f32; 3]> {
        let finite = |v: &[f32; 3]| v.iter().all(|x| x.is_finite());
        if !finite(&position) || !finite(&normal) {
            return None;
        }
        let mut s = Steps { sound: true };
        let p = position.map(|x| s.mul(x, self.scale));
        // `00a582f0` on one vertex; the order of its sums is the exe's.
        let mut transform = |m: &[f32; 9], t: &[f32; 3], p: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|r| {
                let a = s.mul(m[3 * r], p[0]);
                let a = s.add(a, t[r]);
                let b = s.mul(m[3 * r + 1], p[1]);
                let a = s.add(a, b);
                let b = s.mul(m[3 * r + 2], p[2]);
                s.add(a, b)
            })
        };
        let inner = transform(&self.rotation, &self.translation, p);
        let outer = transform(&self.projection, &self.origin, inner);
        let mut place = |v: f32| {
            let q = s.div(v, self.size);
            s.add(q, 0.5)
        };
        let (x, y) = (place(outer[0]), place(outer[1]));
        let a = s.mul(self.direction[0], normal[0]);
        let b = s.mul(self.direction[1], normal[1]);
        let a = s.add(a, b);
        let b = s.mul(self.direction[2], normal[2]);
        let dot = s.add(a, b);
        let larger = if dot < 0.0 { 0.0 } else { dot };
        // To the tenth power as `00688f10` goes: the second and the eighth.
        let facing = s.add(1.0, -larger);
        let second = s.mul(facing, facing);
        let fourth = s.mul(second, second);
        let eighth = s.mul(fourth, fourth);
        let power = s.mul(second, eighth);
        let far = s.div(outer[2].abs(), 256.0);
        let fade = s.add(1.0, -far);
        let strength = s.mul(fade, power);
        s.sound.then_some([x, y, strength])
    }

    /// Whether every shared word is finite and the size not zero.
    pub fn sound(&self) -> bool {
        let all = [
            &self.rotation[..],
            &self.translation,
            &self.projection,
            &self.origin,
            &self.direction,
        ];
        all.iter().all(|v| v.iter().all(|x| x.is_finite()))
            && self.scale.is_finite()
            && self.size.is_finite()
            && self.size != 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::x87::*;

    /// The loop's own steps, by the x87 helpers its calls use.
    fn by_calls(k: &Projection, p: [f32; 3], n: [f32; 3]) -> [u32; 3] {
        let ld = |v: f32| x87_load32(v.to_bits());
        let m = |v: f32| x87_m32(v.to_bits());
        let st = |v: f64| f32::from_bits(x87_store32(v));
        let p = p.map(|x| f32::from_bits(x87_mul_store32(x.to_bits(), k.scale.to_bits())));
        let run = |r: &[f32; 9], t: &[f32; 3], p: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|i| {
                let a = x87_add(x87_mul(ld(r[3 * i]), ld(p[0])), ld(t[i]));
                let a = x87_add(a, x87_mul(ld(r[3 * i + 1]), ld(p[1])));
                st(x87_add(a, x87_mul(ld(r[3 * i + 2]), ld(p[2]))))
            })
        };
        let inner = run(&k.rotation, &k.translation, p);
        let outer = run(&k.projection, &k.origin, inner);
        let place = |v: f32| x87_store32(x87_add(x87_div(ld(v), m(k.size)), 0.5));
        let bits = |v: [f32; 3]| v.map(f32::to_bits);
        let dot = f32::from_bits(x87_dot3_store32(bits(k.direction), bits(n)));
        let larger = if dot < 0.0 { 0.0f32 } else { dot };
        let facing = st(x87_sub(1.0, f64::from(larger)));
        let (mut result, mut square, mut left) = (1.0f32, facing, 10u32);
        loop {
            if left & 1 != 0 {
                result = st(x87_mul(ld(result), m(square)));
            }
            left >>= 1;
            if left == 0 {
                break;
            }
            square = st(x87_mul(ld(square), m(square)));
        }
        let fade = x87_sub(1.0, x87_div(f64::from(outer[2].abs()), 256.0));
        [
            place(outer[0]),
            place(outer[1]),
            x87_store32(x87_mul(fade, f64::from(result))),
        ]
    }

    #[test]
    fn a_vertex_in_one_go_is_the_calls_vertex() {
        // Main's control word: a float's precision, to the nearest.
        let was = control_word();
        set_control_word(0x007f);
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut unit = move || (next() >> 40) as f32 / (1u32 << 23) as f32 - 1.0;
        let (mut taken, mut refused) = (0u32, 0u32);
        for round in 0..4_000u32 {
            let far = if round % 5 == 0 { 90_000.0 } else { 60.0 };
            let k = Projection {
                rotation: std::array::from_fn(|_| unit()),
                translation: std::array::from_fn(|_| unit() * far),
                scale: if round % 3 == 0 {
                    1.0
                } else {
                    1.0 + unit() * 0.3
                },
                projection: std::array::from_fn(|i| {
                    if round % 7 == 0 && i % 4 != 0 {
                        0.0
                    } else {
                        unit()
                    }
                }),
                origin: [0.0; 3],
                direction: std::array::from_fn(|_| unit()),
                size: 4.0 + unit() * 3.0,
            };
            assert!(k.sound());
            for v in 0..500u32 {
                let mut p: [f32; 3] = std::array::from_fn(|_| unit() * 80.0);
                let mut n: [f32; 3] = std::array::from_fn(|_| unit());
                match v % 50 {
                    0 => p[(v / 50 % 3) as usize] = 0.0,
                    1 => n = [0.0, -0.0, 0.0],
                    2 => n[0] *= 1e-38,
                    3 => p[1] *= 1e-39,
                    4 => p[2] = f32::MAX,
                    5 => n = k.direction,
                    _ => {}
                }
                match k.vertex(p, n) {
                    Some(w) => {
                        assert_eq!(w.map(f32::to_bits), by_calls(&k, p, n), "{p:?} {n:?}");
                        taken += 1;
                    }
                    None => refused += 1,
                }
            }
        }
        set_control_word(was);
        assert!(taken > 1_800_000, "{taken} {refused}");
        assert!(refused > 0);
    }
}
