//! Switch (b245): what a skinned draw's templates ([`super::extract`]) take from its skin, apart from the engine: which
//! partitions are drawn with whose bones, and the eye's rows, which alone still name the object's own place.
//!
//! A skinned vertex comes out of its bones already in the world, less the camera's origin, so everything else the
//! shader takes (the camera's matrix, the lights, the shadow's) is as for an object standing unturned at that
//! origin: [`at_origin`].

/// Set in a register for a vertex constant, and where only the fourth word is written
/// (`d3d9_stream::scene::VERTEX_REGISTER`, `ONLY_ALPHA`).
const VERTEX: u16 = 0x100;
const ONLY_FOURTH: u16 = 0x200;
const NONE: u16 = u16::MAX;

/// The most partitions a skin's templates cover, and the registers a program has.
pub(super) const MAX_PARTS: usize = 64;
const REGISTERS: u32 = 256;

/// The place of an object whose vertices are already in the world less `origin`.
pub(super) fn at_origin([x, y, z]: [f32; 3]) -> ([f32; 9], [f32; 4]) {
    (
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        [x, y, z, 1.0],
    )
}

/// The partitions `batch::render_skinned` draws of `count`, each with the one whose bones it is drawn with. `flags`
/// answers for a partition whether it is drawn and whether it starts a run; `None` for a skin without flags, which
/// draws them all, each with its own bones.
pub(super) fn drawn(count: u32, flags: Option<&dyn Fn(u32) -> (bool, bool)>) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let Some(flags) = flags else {
        out.extend((0..count).map(|i| (i, i)));
        return out;
    };
    let mut index = 0;
    while index < count {
        if flags(index).0 {
            let bones = index;
            out.push((index, bones));
            while index + 1 < count && !flags(index + 1).1 {
                index += 1;
                if flags(index).0 {
                    out.push((index, bones));
                }
            }
        }
        index += 1;
    }
    out
}

/// Where a capture sent what a skin's templates give back at each draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SkinRegisters {
    /// The first bone row's vertex register.
    pub(super) bones: u16,
    /// The eye's and its direction's registers, vertex and pixel.
    pub(super) eye: [u16; 2],
    pub(super) direction: [u16; 2],
}

impl SkinRegisters {
    /// Whether `bones` bones, three rows each, fit the registers.
    pub(super) fn fit(&self, bones: u32) -> bool {
        u32::from(self.bones) + 3 * bones <= REGISTERS
    }

    /// The rows `geometry::eye_pos` makes from the object's own `place` and scale, which [`at_origin`] loses: a
    /// shine's direction from the object to the eye, or else the scale by the eye.
    pub(super) fn eye_rows(
        &self,
        shine: bool,
        eye: [f32; 3],
        [x, y, z, scale]: [f32; 4],
    ) -> Vec<(u16, [f32; 4])> {
        let to = |[vertex, pixel]: [u16; 2], bits: u16, row: [f32; 4]| {
            [(vertex, VERTEX), (pixel, 0)]
                .into_iter()
                .filter(|&(register, _)| register != NONE)
                .map(move |(register, stage)| (register | stage | bits, row))
        };
        if !shine {
            if scale == 1.0 {
                return Vec::new();
            }
            return to(self.eye, ONLY_FOURTH, [scale; 4]).collect();
        }
        let way = [eye[0] - x, eye[1] - y, eye[2] - z];
        let long = (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
        let [a, b, c] = if long > 1e-6 {
            way.map(|v| v / long)
        } else {
            [0.0; 3]
        };
        to(self.direction, 0, [a, b, c, 0.0]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `render_skinned`'s own loop, word for word, noting what it sets up and draws.
    fn as_the_exe(count: u32, flags: &dyn Fn(u32) -> (bool, bool)) -> Vec<(u32, u32)> {
        let (mut out, mut index) = (Vec::new(), 0u32);
        while index < count {
            if flags(index).0 {
                let bones = index;
                out.push((index, bones));
                let mut next = index + 1;
                while next < count {
                    if flags(index + 1).1 {
                        break;
                    }
                    index += 1;
                    next += 1;
                    if flags(index).0 {
                        out.push((index, bones));
                    }
                }
            }
            index += 1;
        }
        out
    }

    #[test]
    fn partitions_are_drawn_as_the_plain_path_draws_them() {
        for count in 0..=5u32 {
            for word in 0..1u32 << (2 * count) {
                let flags = |i: u32| (word >> (2 * i) & 1 != 0, word >> (2 * i + 1) & 1 != 0);
                assert_eq!(drawn(count, Some(&flags)), as_the_exe(count, &flags));
            }
        }
        assert_eq!(drawn(3, None), [(0, 0), (1, 1), (2, 2)]);
    }

    #[test]
    fn a_run_shares_the_bones_of_its_first_drawn_partition() {
        // The first of a run is a limb gone: the next one sets its bones up.
        let flags =
            |i: u32| [(false, true), (true, false), (true, false), (true, true)][i as usize];
        assert_eq!(drawn(4, Some(&flags)), [(1, 1), (2, 1), (3, 3)]);
    }

    #[test]
    fn the_eye_keeps_the_objects_own_place_and_scale() {
        let registers = SkinRegisters {
            bones: 44,
            eye: [16, 17],
            direction: [NONE, 0],
        };
        let place = [10.0, 0.0, 0.0, 1.0];
        assert!(registers.eye_rows(false, [0.0; 3], place).is_empty());
        let rows = registers.eye_rows(false, [0.0; 3], [10.0, 0.0, 0.0, 0.5]);
        assert_eq!(rows, [(0x310, [0.5; 4]), (0x211, [0.5; 4])]);
        let rows = registers.eye_rows(true, [13.0, 4.0, 0.0], place);
        assert_eq!(rows, [(0, [0.6, 0.8, 0.0, 0.0])]);
        assert!(registers.fit(18) && registers.fit(70) && !registers.fit(71));
    }
}
