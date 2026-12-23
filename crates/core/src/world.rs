//! The game state and its one transition function, `World::tick`.
//!
//! The world is a small round planet. The player is a point on its surface
//! (a unit direction from the center) plus an altitude for jumps. The
//! camera's `forward` direction is part of the state, because it decides
//! what "up on the stick" means.

use crate::constants::*;
use crate::fixed::{normalize_wide, Vec3};
use crate::input::Input;
use crate::math::isqrt_u64;
use crate::prng::Prng;
use crate::quest::QuestLog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    /// Unit vector from the planet's center to the player's feet.
    pub position: Vec3,
    /// Unit vector along the surface: where the camera looks.
    /// Always perpendicular to `position`.
    pub forward: Vec3,
    /// Unit vector along the surface: the last walking direction. Kept in
    /// world terms, not camera terms, so turning the camera does not turn
    /// her. Only the character model uses it.
    pub facing: Vec3,
    pub altitude_mu: i32,
    pub velocity_up_mu_per_tick: i32,
    pub grounded: bool,
    /// State at the start of the last tick. Not saved: only the renderer
    /// uses it, to interpolate between ticks.
    pub position_prev: Vec3,
    pub forward_prev: Vec3,
    pub altitude_prev_mu: i32,
}

/// What happened during a tick, for effects and sound. Never fed back in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickEvents {
    pub jumped: bool,
    pub landed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct World {
    pub tick: u64,
    pub prng: Prng,
    pub player: Player,
    /// Lifetime total, the persistent stat on screen.
    pub distance_walked_mu: u64,
    /// The player's real-world quests and the coins they have paid.
    /// Changed only between ticks, by `Driver::apply`.
    pub quests: QuestLog,
}

impl World {
    pub fn new(seed: u64) -> World {
        let mut prng = Prng::new(seed);
        let position = random_direction(&mut prng);
        // Any direction along the surface will do; pick one not parallel
        // to the position so the projection is well defined.
        let hint = if position.y.abs() < ONE / 2 {
            Vec3::UP
        } else {
            Vec3::RIGHT
        };
        let forward = hint.tangent_to(position);
        let world = World {
            tick: 0,
            prng,
            player: Player {
                position,
                forward,
                facing: forward,
                altitude_mu: 0,
                velocity_up_mu_per_tick: 0,
                grounded: true,
                position_prev: position,
                forward_prev: forward,
                altitude_prev_mu: 0,
            },
            distance_walked_mu: 0,
            quests: QuestLog::new(),
        };
        world.assert_invariants();
        world
    }

    pub fn tick(&mut self, input: Input) -> TickEvents {
        input.assert_valid();
        self.assert_invariants();
        let tick_before = self.tick;
        let distance_before = self.distance_walked_mu;

        self.player.position_prev = self.player.position;
        self.player.forward_prev = self.player.forward;
        self.player.altitude_prev_mu = self.player.altitude_mu;
        self.player_turn(input.turn);
        self.player_walk(input);
        let events = self.player_jump_and_fall(input);
        self.tick += 1;

        self.assert_invariants();
        assert_eq!(self.tick, tick_before + 1);
        assert!(self.distance_walked_mu >= distance_before);
        events
    }

    /// Turns the camera (and so the meaning of the stick) about the player's
    /// up axis: forward becomes `forward + right * turn / 100`, normalized,
    /// a turn of atan(turn / 100) radians. That is within 1.3% of
    /// turn / 100 for the per-tick amounts the driver sends.
    fn player_turn(&mut self, turn: i8) {
        if turn == 0 {
            return;
        }
        let player = &mut self.player;
        let forward = player.forward;
        let right = forward.cross(player.position).normalize();
        let units = i64::from(CAMERA_TURN_UNITS_PER_RADIAN);
        let turn = i64::from(turn);
        let turned = Vec3 {
            x: ((i64::from(forward.x) * units + i64::from(right.x) * turn) / units) as i32,
            y: ((i64::from(forward.y) * units + i64::from(right.y) * turn) / units) as i32,
            z: ((i64::from(forward.z) * units + i64::from(right.z) * turn) / units) as i32,
        };
        player.forward = turned.tangent_to(player.position);
    }

    fn player_walk(&mut self, input: Input) {
        if input.move_x == 0 && input.move_z == 0 {
            return;
        }
        let axis_x = i64::from(input.move_x);
        let axis_z = i64::from(input.move_z);
        let axis_max = i64::from(INPUT_AXIS_MAX);
        // Small tilts walk slowly; diagonals are no faster than straight.
        let tilt = (isqrt_u64((axis_x * axis_x + axis_z * axis_z) as u64) as i64).min(axis_max);
        assert!(tilt > 0 && tilt <= axis_max);

        let player = &mut self.player;
        let forward = player.forward;
        let right = forward.cross(player.position).normalize();
        // Stick up (negative z) walks forward, away from the camera.
        let walk = normalize_wide(
            (i64::from(forward.x) * -axis_z + i64::from(right.x) * axis_x) / axis_max,
            (i64::from(forward.y) * -axis_z + i64::from(right.y) * axis_x) / axis_max,
            (i64::from(forward.z) * -axis_z + i64::from(right.z) * axis_x) / axis_max,
        );

        let step = i64::from(PLAYER_STEP_ANGLE) * tilt / axis_max;
        let one = i64::from(ONE);
        let position = normalize_wide(
            i64::from(player.position.x) + i64::from(walk.x) * step / one,
            i64::from(player.position.y) + i64::from(walk.y) * step / one,
            i64::from(player.position.z) + i64::from(walk.z) * step / one,
        );

        // The camera swings lazily toward the walking direction. Re-projecting
        // onto the new surface also carries `forward` along as we move.
        let weight = i64::from(CAMERA_FOLLOW_WEIGHT);
        let follow = Vec3 {
            x: ((i64::from(forward.x) * weight + i64::from(walk.x) * tilt / axis_max) / weight)
                as i32,
            y: ((i64::from(forward.y) * weight + i64::from(walk.y) * tilt / axis_max) / weight)
                as i32,
            z: ((i64::from(forward.z) * weight + i64::from(walk.z) * tilt / axis_max) / weight)
                as i32,
        };
        player.forward = follow.tangent_to(position);
        player.facing = walk.tangent_to(position);
        player.position = position;

        let distance_mu = i64::from(PLAYER_SPEED_MU_PER_TICK) * tilt / axis_max;
        self.distance_walked_mu = self.distance_walked_mu.saturating_add(distance_mu as u64);
    }

    fn player_jump_and_fall(&mut self, input: Input) -> TickEvents {
        let mut events = TickEvents::default();
        let player = &mut self.player;
        if input.jump && player.grounded {
            player.velocity_up_mu_per_tick = PLAYER_JUMP_VELOCITY_MU_PER_TICK;
            player.grounded = false;
            events.jumped = true;
        }
        if !player.grounded {
            player.altitude_mu += player.velocity_up_mu_per_tick;
            player.velocity_up_mu_per_tick -= GRAVITY_MU_PER_TICK;
            if player.altitude_mu <= 0 {
                player.altitude_mu = 0;
                player.velocity_up_mu_per_tick = 0;
                player.grounded = true;
                events.landed = true;
            }
        }
        events
    }

    /// Every invariant of a valid world. Returns the first broken one, so the
    /// same checks serve two purposes: asserting our own logic (`assert_*`)
    /// and rejecting a corrupt save (`save::decode`).
    pub fn check(&self) -> Result<(), &'static str> {
        let player = &self.player;
        if !player.position.is_unit() {
            return Err("player position is not on the planet's surface");
        }
        if !player.forward.is_unit() {
            return Err("camera forward is not a unit vector");
        }
        if !player.forward.is_orthogonal_to(player.position) {
            return Err("camera forward does not lie along the surface");
        }
        if !player.facing.is_unit() {
            return Err("facing is not a unit vector");
        }
        if !player.facing.is_orthogonal_to(player.position) {
            return Err("facing does not lie along the surface");
        }
        if player.altitude_mu < 0 || player.altitude_mu > PLAYER_ALTITUDE_MAX_MU {
            return Err("altitude outside the possible range");
        }
        if player.grounded && (player.altitude_mu != 0 || player.velocity_up_mu_per_tick != 0) {
            return Err("grounded player in the air");
        }
        let velocity_max = PLAYER_JUMP_VELOCITY_MU_PER_TICK + GRAVITY_MU_PER_TICK;
        if player.velocity_up_mu_per_tick.abs() > velocity_max {
            return Err("player moving up or down too fast");
        }
        self.quests.check()
    }

    pub fn assert_invariants(&self) {
        if let Err(reason) = self.check() {
            panic!("world invariant broken at tick {}: {reason}", self.tick);
        }
    }

    /// Hash of the full persistent state. Equal hashes on native and wasm
    /// mean both targets ran the exact same simulation.
    pub fn state_hash(&self) -> u64 {
        crate::hash::fnv1a_64(&crate::save::encode(self))
    }
}

/// A uniformly random direction: rejection-sample the unit ball, then
/// normalize. Bounded: falls back to straight up if every attempt misses.
fn random_direction(prng: &mut Prng) -> Vec3 {
    let one = i64::from(ONE);
    for _ in 0..SPAWN_ATTEMPTS_MAX {
        let x = i64::from(prng.range_inclusive(-ONE, ONE));
        let y = i64::from(prng.range_inclusive(-ONE, ONE));
        let z = i64::from(prng.range_inclusive(-ONE, ONE));
        let length_squared = x * x + y * y + z * z;
        // Inside the ball (uniform), and not so short that rounding matters.
        if length_squared <= one * one && length_squared >= one * one / 16 {
            return normalize_wide(x, y, z);
        }
    }
    Vec3::UP
}

/// Straight-line distance between two surface points, in milliunits.
/// Close to the walking distance for nearby points.
pub fn surface_chord_mu(a: Vec3, b: Vec3) -> i64 {
    let difference = Vec3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    };
    difference.length() * i64::from(PLANET_RADIUS_MU) / i64::from(ONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORWARD: Input = Input {
        move_x: 0,
        move_z: -100,
        ..Input::IDLE
    };

    #[test]
    fn a_lap_takes_about_a_minute() {
        let mut world = World::new(1);
        let start = world.player.position;
        let mut lap_ticks = None;
        for tick in 1..=TICKS_PER_SECOND * 120 {
            world.tick(FORWARD);
            let far_enough = tick > TICKS_PER_SECOND * 10;
            if far_enough && surface_chord_mu(world.player.position, start) < 500 {
                lap_ticks = Some(tick);
                break;
            }
        }
        let seconds = lap_ticks.expect("never came back around") / TICKS_PER_SECOND;
        assert!((50..=70).contains(&seconds), "a lap took {seconds} s");
    }

    #[test]
    fn walking_forward_keeps_the_heading() {
        let mut world = World::new(2);
        for _ in 0..600 {
            let forward_before = world.player.forward;
            world.tick(FORWARD);
            // Carried along a great circle: forward only tilts with the
            // surface, it does not swing sideways.
            let right = forward_before.cross(world.player.position_prev).normalize();
            assert!(world.player.forward.is_orthogonal_to(right));
        }
    }

    #[test]
    fn turning_the_camera_does_not_turn_her() {
        let mut world = World::new(6);
        world.tick(Input {
            move_x: 100,
            ..Input::IDLE
        });
        let facing = world.player.facing;
        let forward = world.player.forward;
        let turn = Input {
            turn: 10,
            ..Input::IDLE
        };
        for _ in 0..20 {
            world.tick(turn);
        }
        assert_eq!(world.player.facing, facing);
        assert_eq!(world.player.position, world.player.position_prev);
        // Twenty turns of atan(0.1) are 1.99 radians: past a right angle.
        assert!(forward.dot(world.player.forward) < 0);
        // Turning back the same amount comes back to the same view.
        for _ in 0..20 {
            world.tick(Input {
                turn: -10,
                ..Input::IDLE
            });
        }
        let cos = forward.dot(world.player.forward) / i64::from(ONE);
        assert!(
            cos > i64::from(ONE) - i64::from(ONE) / 1_000_000,
            "cos {cos}"
        );
        assert_eq!(world.player.facing, facing);
    }

    #[test]
    fn a_turn_to_the_right_then_up_walks_right() {
        let mut world = World::new(7);
        let right_before = world.player.forward.cross(world.player.position);
        for _ in 0..16 {
            world.tick(Input {
                turn: 10,
                ..Input::IDLE
            });
        }
        // 16 * atan(0.1) is about 91 degrees: forward now points right.
        world.tick(FORWARD);
        let along_right = world.player.facing.dot(right_before) / i64::from(ONE);
        assert!(along_right > i64::from(ONE) * 99 / 100, "{along_right}");
    }

    #[test]
    fn holding_sideways_walks_in_a_circle() {
        let mut world = World::new(3);
        let start = world.player.position;
        let sideways = Input {
            move_x: 100,
            move_z: 0,
            ..Input::IDLE
        };
        let mut closest_mu = i64::MAX;
        for tick in 0..TICKS_PER_SECOND * 10 {
            world.tick(sideways);
            if tick > TICKS_PER_SECOND * 2 {
                closest_mu = closest_mu.min(surface_chord_mu(world.player.position, start));
            }
        }
        assert!(
            closest_mu < 1_000,
            "the circle never closed: {closest_mu} mu"
        );
    }

    #[test]
    fn diagonal_is_not_faster() {
        let mut straight = World::new(4);
        let mut diagonal = World::new(4);
        let start = straight.player.position;
        straight.tick(Input {
            move_x: 100,
            move_z: 0,
            ..Input::IDLE
        });
        diagonal.tick(Input {
            move_x: 100,
            move_z: -100,
            ..Input::IDLE
        });
        let straight_mu = surface_chord_mu(straight.player.position, start);
        let diagonal_mu = surface_chord_mu(diagonal.player.position, start);
        assert!((straight_mu - diagonal_mu).abs() <= 1);
        assert_eq!(straight.distance_walked_mu, diagonal.distance_walked_mu);
    }

    #[test]
    fn jump_lands_after_exact_airtime() {
        let mut world = World::new(5);
        assert!(
            world
                .tick(Input {
                    jump: true,
                    ..Input::IDLE
                })
                .jumped
        );
        let airtime_ticks = 2 * PLAYER_JUMP_VELOCITY_MU_PER_TICK / GRAVITY_MU_PER_TICK;
        let mut landed_at = None;
        for tick in 1..=airtime_ticks + 1 {
            if world.tick(Input::IDLE).landed {
                landed_at = Some(tick);
                break;
            }
        }
        assert_eq!(landed_at, Some(airtime_ticks));
        assert!(world.player.grounded);
    }

    #[test]
    fn spawn_is_on_the_surface_for_many_seeds() {
        for seed in 0..1_000 {
            World::new(seed).assert_invariants();
        }
    }
}
