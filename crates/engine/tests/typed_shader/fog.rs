//! `BSFogProperty`'s constructor (`engine_typed::shader::fog`, batch bs-029) against the translation.
//!
//! What stands in: the property base constructor and `NiPlane::NiPlane`, each logging what it is
//! handed. The depth factor, distance scale, end distance and default colour are the case's.

use super::{ret, set, Native};
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_core::{entry, Engine};
use engine_typed::shader::{self, fog};

const LOG: u32 = 0x0e10_0000;

fn log(e: &mut Engine, a: &[u32], tag: u32) {
    let n = e.mem.u32(LOG);
    e.mem.set_u32(LOG + 4 + 8 * n, tag);
    e.mem.set_u32(LOG + 8 + 8 * n, a[0]);
    e.mem.set_u32(LOG, n + 1);
}

#[test]
fn fog_property_construct() {
    // The factor (0.83, 0, a NaN, huge), the scale (163840, -1, an infinity), the end distance (a
    // signalling NaN among them) and the depth the base constructor leaves (it is overwritten first).
    Diff::new(entry!(0x00bb_8180, fog::construct(Ptr) -> Ptr))
        .family(&shader::SHADER)
        .main_thread(0)
        .inputs(&[
            Input::Of(&[0x3fea_8f5c, 0, 0x7ff8_0000, 0x47ef_ffff]),
            Input::Of(&[0x4104_0000, 0xbff0_0000, 0x7ff0_0000]),
            Input::Of(&[0x4500_0000, 0x7f80_0001, 0x8000_0000]),
        ])
        .setup(|e, c| {
            e.map(LOG, 0x1000);
            for page in [0x010b_9000u32, 0x0103_a000, 0x0103_1000, 0x011f_4000] {
                e.map(page, 0x1000);
            }
            set(e, 0x010b_9e30, 0x28f5_c28f);
            set(e, 0x010b_9e34, c.word(0));
            set(e, 0x0103_a480, 0);
            set(e, 0x0103_a484, c.word(1));
            set(e, 0x0103_17c4, c.word(2));
            for k in 0..3 {
                set(e, 0x011f_4998 + 4 * k, 0x3e00_0000 + k);
            }
            e.register(0x00a5_c200, |e, a| {
                log(e, a, 1);
                e.mem.set_u32(a[0] + 0x1c, 0x4120_0000);
                ret(a[0])
            });
            e.register(0x00a6_9940, |e, a| {
                log(e, a, 2);
                ret(a[0])
            });
            let property = e.mem.alloc(0x64);
            for k in 0..0x19 {
                set(e, property + 4 * k, 0xdead_0000 + k);
            }
            vec![property]
        })
        .run()
        .assert_same();
}
