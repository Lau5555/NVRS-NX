//! Which actors take their new pose in a frame (Switch b253, to measure): off unless `NVSW_POSE_LEJOS=1`.
//!
//! The AI threads advance every actor's animation (its times, sounds, hits and movement); main then applies the pose
//! to the bones (`0096c970`, 6 to 7 ms a frame on the street). An actor far away, or well outside the picture, can
//! take its pose every other frame with nothing to see. Only the pose waits: what the animation decides does not.
//!
//! The distance is measured as it looks on the screen: with the view narrowed (a scope, iron sights) an actor counts
//! as nearer by as much as it is drawn larger. The turns are spread over the actors, so a frame does not take them
//! all.

/// The distances are the ones of a view this wide: the tangent of half the game's 75 degrees.
const PLAIN_VIEW: f32 = 0.767;
/// From here (game units; 70 are a metre) an actor in the picture takes its pose every other frame: one walking
/// across at 100 units a second moves under 2 pixels of 1280 between two poses at 20 FPS.
const FAR: f32 = 3000.0;
/// An actor out of the picture and further than this too: near ones can reach the player.
const UNSEEN: f32 = 1000.0;
/// The cosine of the angle from the look axis past which an actor is out of the picture for certain: 70 degrees,
/// where the corners of the picture are at 42, so one that comes in while the player turns had its turn before.
const UNSEEN_COSINE: f32 = 0.342;
/// The room an actor takes around its place: a creature's limbs near the edge of the picture.
const ROOM: f32 = 200.0;

/// The camera of the last picture.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub position: [f32; 3],
    /// The look axis, of length 1.
    pub look: [f32; 3],
    /// The tangent of half the horizontal view.
    pub half_width: f32,
}

/// Whether an actor at `place` may take its pose every other frame.
pub fn may_wait(view: &View, place: [f32; 3]) -> bool {
    let to = [0, 1, 2].map(|i| place[i] - view.position[i]);
    let squared = to[0] * to[0] + to[1] * to[1] + to[2] * to[2];
    let distance = squared.sqrt();
    // Also what a NaN anywhere answers: every frame.
    if !(distance.is_finite() && view.half_width > 0.0 && view.half_width.is_finite()) {
        return false;
    }
    let seen_from = distance * (view.half_width / PLAIN_VIEW).min(1.0);
    if seen_from > FAR {
        return true;
    }
    let along = to[0] * view.look[0] + to[1] * view.look[1] + to[2] * view.look[2];
    distance > UNSEEN && view.half_width <= 1.0 && along + ROOM < distance * UNSEEN_COSINE
}

/// Whether actor `id` has its turn in `frame`. Actors are blocks of the game's heap: their low bits are alike.
pub fn has_turn(id: u32, frame: u32) -> bool {
    let mixed = (id >> 4).wrapping_mul(0x9e37_79b1) >> 31;
    (mixed ^ frame) & 1 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const AHEAD: View = View {
        position: [0.0, 0.0, 0.0],
        look: [1.0, 0.0, 0.0],
        half_width: 0.767,
    };

    #[test]
    fn near_actors_in_the_picture_never_wait() {
        for x in [10.0, 500.0, 2900.0] {
            assert!(!may_wait(&AHEAD, [x, 0.0, 0.0]));
            // The edge of the picture.
            assert!(!may_wait(&AHEAD, [x * 0.79, x * 0.61, 0.0]));
        }
    }

    #[test]
    fn far_ones_and_unseen_ones_wait() {
        assert!(may_wait(&AHEAD, [3100.0, 0.0, 0.0]));
        assert!(may_wait(&AHEAD, [-1500.0, 0.0, 0.0]));
        assert!(may_wait(&AHEAD, [0.0, 1500.0, 0.0]));
        // Behind, but near enough to strike.
        assert!(!may_wait(&AHEAD, [-600.0, 0.0, 0.0]));
    }

    #[test]
    fn a_scope_brings_them_near_and_a_wide_view_does_not_send_them_away() {
        let scope = View {
            half_width: 0.767 / 4.0,
            ..AHEAD
        };
        assert!(!may_wait(&scope, [9000.0, 0.0, 0.0]));
        assert!(may_wait(&scope, [13000.0, 0.0, 0.0]));
        let wide = View {
            half_width: 1.5,
            ..AHEAD
        };
        assert!(!may_wait(&wide, [2900.0, 0.0, 0.0]));
        assert!(!may_wait(&wide, [0.0, 1500.0, 0.0]));
    }

    #[test]
    fn a_broken_camera_makes_no_one_wait() {
        for bad in [f32::NAN, f32::INFINITY] {
            let view = View {
                position: [bad, 0.0, 0.0],
                ..AHEAD
            };
            assert!(!may_wait(&view, [5000.0, 0.0, 0.0]));
            let view = View {
                half_width: bad,
                ..AHEAD
            };
            assert!(!may_wait(&view, [5000.0, 0.0, 0.0]));
        }
        let view = View {
            half_width: 0.0,
            ..AHEAD
        };
        assert!(!may_wait(&view, [5000.0, 0.0, 0.0]));
    }

    #[test]
    fn each_actor_has_every_other_frame_and_they_are_spread() {
        let mut first = 0;
        for i in 0..200u32 {
            let id = 0x1a00_0000 + i * 0x1c0;
            assert_ne!(has_turn(id, 7), has_turn(id, 8));
            assert_eq!(has_turn(id, 7), has_turn(id, 9));
            assert_eq!(has_turn(id, u32::MAX), has_turn(id, 1));
            first += u32::from(has_turn(id, 0));
        }
        assert!((60..=140).contains(&first), "{first}");
    }
}
