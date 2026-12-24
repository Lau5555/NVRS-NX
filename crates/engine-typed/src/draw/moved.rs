//! Switch (b239): where the lights are from an object that moves, for the draws made from a template
//! ([`super::extract`]). The lit shaders take each light in the object's own space, so a template of a hat, a
//! weapon or anything else carried without a skin holds rows that are wrong as soon as it turns; a
//! directional light's row also carries the object's distance fade.

/// Set in a register for a vertex constant (`d3d9_stream::scene::VERTEX_REGISTER`).
const VERTEX: u16 = 0x100;

/// Which light rows a capture sent, and to which registers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct LightRows {
    /// The first register (with [`VERTEX`] for the vertex program's), its light, how many follow and how many
    /// registers apart.
    list: [(u16, u8, u8, u8); 4],
    len: u8,
    /// Something of the lights' places also went where it isn't followed: a move captures again.
    pub(super) lost: bool,
}

impl LightRows {
    /// `count` rows sent from light `first` on.
    pub(super) fn note(&mut self, pixel: bool, register: u16, first: u32, count: u32) {
        self.note_every(1, pixel, register, first, count);
    }

    /// [`LightRows::note`] for rows `every` registers apart.
    pub(super) fn note_every(
        &mut self,
        every: u8,
        pixel: bool,
        register: u16,
        first: u32,
        count: u32,
    ) {
        let at = usize::from(self.len);
        let (Ok(first), Ok(count)) = (u8::try_from(first), u8::try_from(count)) else {
            self.lost = true;
            return;
        };
        if at == self.list.len() || register >= VERTEX {
            self.lost = true;
            return;
        }
        let register = if pixel { register } else { register | VERTEX };
        self.list[at] = (register, first, count, every);
        self.len += 1;
    }

    /// Whether the draw's constants depend on where its object is through its lights.
    pub(super) fn any(&self) -> bool {
        self.len != 0 || self.lost
    }

    /// Every register and its light, for the lights below `lights`.
    pub(super) fn registers(&self, lights: u32) -> impl Iterator<Item = (u16, u32)> + '_ {
        (self.list[..usize::from(self.len)].iter()).flat_map(
            move |&(register, first, count, every)| {
                (0..count)
                    .map(move |k| {
                        (
                            register + u16::from(k) * u16::from(every),
                            u32::from(first) + u32::from(k),
                        )
                    })
                    .filter(move |&(_, light)| light < lights.min(8))
            },
        )
    }
}

/// `v` turned back into the object's space, by the inverse's rotation and scale.
fn back(rot: &[f32; 9], scale: f32, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| (rot[k] * v[0] + rot[3 + k] * v[1] + rot[6 + k] * v[2]) / scale)
}

/// A point light's row: where it is from the object, and how far it reaches there.
pub(super) fn point(
    rot: &[f32; 9],
    pos_scale: &[f32; 4],
    place: [f32; 3],
    radius: f32,
) -> [f32; 4] {
    let [x, y, z, scale] = *pos_scale;
    let [a, b, c] = back(rot, scale, [place[0] - x, place[1] - y, place[2] - z]);
    [a, b, c, radius / scale]
}

/// A directional light's row: the way to it from the object, one long, and the object's fade.
pub(super) fn directional(
    rot: &[f32; 9],
    pos_scale: &[f32; 4],
    direction: [f32; 3],
    fade: f32,
) -> [f32; 4] {
    let one = |v: [f32; 3]| {
        let long = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if long > 1e-6 {
            v.map(|c| c / long)
        } else {
            [0.0; 3]
        }
    };
    let [a, b, c] = one(back(rot, pos_scale[3], one(direction).map(|c| -c)));
    [a, b, c, fade]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter turn around z (`world = rot * local * scale + place`): the light comes back to where the
    /// object sees it, and one that turns with the object stays the same.
    #[test]
    fn a_light_is_seen_from_the_object() {
        let turn = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let local = [10.0f32, 4.0, -2.0];
        let world: [f32; 3] = std::array::from_fn(|r| {
            (turn[3 * r] * local[0] + turn[3 * r + 1] * local[1] + turn[3 * r + 2] * local[2]) * 2.0
                + [100.0, 200.0, 300.0][r]
        });
        let row = point(&turn, &[100.0, 200.0, 300.0, 2.0], world, 480.0);
        assert_eq!(row, [10.0, 4.0, -2.0, 240.0]);
        let still = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        assert_ne!(
            point(&still, &[100.0, 200.0, 300.0, 2.0], world, 480.0),
            row
        );
    }

    #[test]
    fn a_directional_light_is_one_long_and_carries_the_fade() {
        let turn = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let row = directional(&turn, &[5.0, 6.0, 7.0, 0.5], [0.0, -3.0, 0.0], 0.25);
        assert_eq!(row, [1.0, 0.0, 0.0, 0.25]);
    }

    #[test]
    fn rows_go_to_the_registers_the_capture_used() {
        let mut rows = LightRows::default();
        assert!(!rows.any());
        rows.note(false, 25, 0, 3);
        rows.note(true, 19, 1, 2);
        let got: Vec<_> = rows.registers(2).collect();
        assert_eq!(got, [(0x119, 0), (0x11a, 1), (19, 1)]);
        let mut apart = LightRows::default();
        apart.note_every(2, true, 22, 0, 2);
        assert_eq!(apart.registers(8).collect::<Vec<_>>(), [(22, 0), (24, 1)]);
        assert!(rows.any() && !rows.lost);
        for _ in 0..3 {
            rows.note(true, 40, 0, 1);
        }
        assert!(rows.lost);
    }
}
