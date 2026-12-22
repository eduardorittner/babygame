//! The game state and its one transition function, `World::tick`.

use crate::constants::*;
use crate::input::Input;
use crate::math::{distance_squared_xz, isqrt_u64};
use crate::prng::Prng;

/// A position in milliunits. `y` is height above the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vec3 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    pub position: Vec3,
    /// Position at the start of the last tick. Not saved: only the renderer
    /// uses it, to interpolate between ticks.
    pub position_prev: Vec3,
    pub velocity_y_mu_per_tick: i32,
    pub grounded: bool,
}

/// Gems float at a fixed height, so only x and z are state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gem {
    pub x: i32,
    pub z: i32,
}

/// What happened during a tick, for effects and sound. Never fed back in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickEvents {
    pub gems_collected: u32,
    pub jumped: bool,
    pub landed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct World {
    pub tick: u64,
    pub prng: Prng,
    pub player: Player,
    pub gems: [Gem; GEMS_COUNT],
    /// Lifetime total. The number she will care about.
    pub gems_collected: u32,
}

impl World {
    pub fn new(seed: u64) -> World {
        let origin = Vec3::default();
        let mut world = World {
            tick: 0,
            prng: Prng::new(seed),
            player: Player {
                position: origin,
                position_prev: origin,
                velocity_y_mu_per_tick: 0,
                grounded: true,
            },
            gems: [Gem::default(); GEMS_COUNT],
            gems_collected: 0,
        };
        for index in 0..GEMS_COUNT {
            world.gem_respawn(index);
        }
        world.assert_invariants();
        world
    }

    pub fn tick(&mut self, input: Input) -> TickEvents {
        input.assert_valid();
        self.assert_invariants();
        let tick_before = self.tick;
        let collected_before = self.gems_collected;

        self.player.position_prev = self.player.position;
        self.player_move(input);
        let mut events = self.player_jump_and_fall(input);
        events.gems_collected = self.gems_collect();
        self.tick += 1;

        self.assert_invariants();
        assert_eq!(self.tick, tick_before + 1);
        assert!(self.gems_collected >= collected_before);
        events
    }

    fn player_move(&mut self, input: Input) {
        let axis_x = i64::from(input.move_x);
        let axis_z = i64::from(input.move_z);
        // Diagonals must not be faster than straight lines: scale the stick
        // vector down to the unit circle, but never scale small tilts up.
        let length = isqrt_u64((axis_x * axis_x + axis_z * axis_z) as u64) as i64;
        let divisor = length.max(i64::from(INPUT_AXIS_MAX));
        let speed = i64::from(PLAYER_SPEED_MU_PER_TICK);
        let step_x = axis_x * speed / divisor;
        let step_z = axis_z * speed / divisor;
        assert!(step_x.abs() <= speed && step_z.abs() <= speed);

        let bound = ARENA_HALF_MU - PLAYER_RADIUS_MU;
        let position = &mut self.player.position;
        position.x = (position.x + step_x as i32).clamp(-bound, bound);
        position.z = (position.z + step_z as i32).clamp(-bound, bound);
    }

    fn player_jump_and_fall(&mut self, input: Input) -> TickEvents {
        let mut events = TickEvents::default();
        let player = &mut self.player;
        if input.jump && player.grounded {
            player.velocity_y_mu_per_tick = PLAYER_JUMP_VELOCITY_MU_PER_TICK;
            player.grounded = false;
            events.jumped = true;
        }
        if !player.grounded {
            player.position.y += player.velocity_y_mu_per_tick;
            player.velocity_y_mu_per_tick -= GRAVITY_MU_PER_TICK;
            if player.position.y <= 0 {
                player.position.y = 0;
                player.velocity_y_mu_per_tick = 0;
                player.grounded = true;
                events.landed = true;
            }
        }
        events
    }

    fn gems_collect(&mut self) -> u32 {
        let reach = i64::from(PLAYER_RADIUS_MU + GEM_RADIUS_MU);
        let mut collected: u32 = 0;
        for index in 0..GEMS_COUNT {
            let gem = self.gems[index];
            let position = self.player.position;
            if distance_squared_xz(position.x, position.z, gem.x, gem.z) <= reach * reach {
                collected += 1;
                self.gem_respawn(index);
            }
        }
        assert!(collected as usize <= GEMS_COUNT);
        self.gems_collected = self.gems_collected.saturating_add(collected);
        collected
    }

    /// Moves gem `index` to a random spot away from the player and the other
    /// gems. Bounded: after the last attempt the candidate is kept even if it
    /// is crowded, which is harmless (it is still inside the arena).
    fn gem_respawn(&mut self, index: usize) {
        assert!(index < GEMS_COUNT);
        let bound = ARENA_HALF_MU - GEM_RADIUS_MU;
        let distance_min = i64::from(GEM_SPAWN_DISTANCE_MIN_MU);
        let mut candidate = Gem::default();
        for _ in 0..GEM_SPAWN_ATTEMPTS_MAX {
            candidate.x = self.prng.range_inclusive(-bound, bound);
            candidate.z = self.prng.range_inclusive(-bound, bound);
            if self.spot_is_clear(index, candidate, distance_min) {
                break;
            }
        }
        self.gems[index] = candidate;
    }

    fn spot_is_clear(&self, index: usize, candidate: Gem, distance_min: i64) -> bool {
        let limit = distance_min * distance_min;
        let player = self.player.position;
        if distance_squared_xz(player.x, player.z, candidate.x, candidate.z) < limit {
            return false;
        }
        for (other_index, other) in self.gems.iter().enumerate() {
            if other_index == index {
                continue;
            }
            if distance_squared_xz(other.x, other.z, candidate.x, candidate.z) < limit {
                return false;
            }
        }
        true
    }

    /// Every invariant of a valid world. Returns the first broken one, so the
    /// same checks serve two purposes: asserting our own logic (`assert_*`)
    /// and rejecting a corrupt save (`save::decode`).
    pub fn check(&self) -> Result<(), &'static str> {
        let player = &self.player;
        let player_bound = ARENA_HALF_MU - PLAYER_RADIUS_MU;
        if player.position.x.abs() > player_bound || player.position.z.abs() > player_bound {
            return Err("player outside the arena");
        }
        if player.position.y < 0 {
            return Err("player below the ground");
        }
        if player.grounded && (player.position.y != 0 || player.velocity_y_mu_per_tick != 0) {
            return Err("grounded player in the air");
        }
        let jump_height_max = PLAYER_JUMP_VELOCITY_MU_PER_TICK * PLAYER_JUMP_VELOCITY_MU_PER_TICK
            / GRAVITY_MU_PER_TICK;
        if player.position.y > jump_height_max {
            return Err("player above the highest possible jump");
        }
        if player.velocity_y_mu_per_tick.abs()
            > PLAYER_JUMP_VELOCITY_MU_PER_TICK + GRAVITY_MU_PER_TICK
        {
            return Err("player falling too fast");
        }
        let gem_bound = ARENA_HALF_MU - GEM_RADIUS_MU;
        if self
            .gems
            .iter()
            .any(|gem| gem.x.abs() > gem_bound || gem.z.abs() > gem_bound)
        {
            return Err("gem outside the arena");
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_is_not_faster() {
        let mut straight = World::new(1);
        let mut diagonal = World::new(1);
        straight.tick(Input {
            move_x: 100,
            move_z: 0,
            jump: false,
        });
        diagonal.tick(Input {
            move_x: 100,
            move_z: 100,
            jump: false,
        });
        let d = diagonal.player.position;
        let d_squared = i64::from(d.x) * i64::from(d.x) + i64::from(d.z) * i64::from(d.z);
        let s = i64::from(straight.player.position.x);
        assert!(d_squared <= s * s);
    }

    #[test]
    fn jump_lands_after_exact_airtime() {
        let mut world = World::new(1);
        let events = world.tick(Input {
            jump: true,
            ..Input::IDLE
        });
        assert!(events.jumped);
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
    fn walls_hold() {
        let mut world = World::new(3);
        for _ in 0..1_000 {
            world.tick(Input {
                move_x: -100,
                move_z: 100,
                jump: false,
            });
        }
        let bound = ARENA_HALF_MU - PLAYER_RADIUS_MU;
        assert_eq!(world.player.position.x, -bound);
        assert_eq!(world.player.position.z, bound);
    }

    #[test]
    fn walking_onto_a_gem_collects_it() {
        let mut world = World::new(9);
        world.gems[0] = Gem { x: 1_000, z: 0 };
        let events = world.tick(Input {
            move_x: 100,
            move_z: 0,
            jump: false,
        });
        assert_eq!(events.gems_collected, 1);
        assert_eq!(world.gems_collected, 1);
        assert_ne!(world.gems[0], Gem { x: 1_000, z: 0 });
    }
}
