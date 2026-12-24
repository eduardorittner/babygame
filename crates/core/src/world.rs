//! The game state and its one transition function, `World::tick`.
//!
//! The world is a small round planet. The player is a point on its surface
//! (a unit direction from the center) plus an altitude for jumps. The
//! camera's `forward` direction is part of the state, because it decides
//! what "up on the stick" means.
//!
//! On a vehicle she does not walk: she rides, with momentum. The stick sets
//! a wanted direction and speed; the vehicle steers toward that direction
//! a little each tick and speeds up or slows down toward that speed.
//!
//! The village's houses are walls she walks around; inside one, she stays
//! put until she leaves (see `village.rs`). She can only go where the land
//! is open (see `land.rs`), and finishing quests opens more of it. A pet,
//! when out, follows her.

use crate::constants::*;
use crate::fixed::{normalize_wide, Vec3};
use crate::gear::{self, Gear, GearCommand, GearError, GearOutcome, ItemKind, Pet, Vehicle};
use crate::input::Input;
use crate::land::{self, Garden, Track};
use crate::math::isqrt_u64;
use crate::prng::Prng;
use crate::quest::QuestLog;
use crate::village::{self, Home, HouseId, Placed, VillageCommand, VillageError, VillageOutcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    /// Unit vector from the planet's center to the player's feet.
    pub position: Vec3,
    /// Unit vector along the surface: where the camera looks.
    /// Always perpendicular to `position`.
    pub forward: Vec3,
    /// Unit vector along the surface: the last walking direction. Kept in
    /// world terms, not camera terms, so turning the camera does not turn
    /// her. On foot only the character model uses it; while she rides it
    /// is the vehicle's heading, which steering turns and riding follows.
    pub facing: Vec3,
    pub altitude_mu: i32,
    pub velocity_up_mu_per_tick: i32,
    pub grounded: bool,
    /// On the vehicle in `World::gear`.
    pub riding: bool,
    /// Forward speed while riding; 0 on foot.
    pub ride_speed_mu_per_tick: i32,
    /// In a plane: on the ground, flying, or coming down to land.
    pub flight: Flight,
    /// State at the start of the last tick. Not saved: only the renderer
    /// uses it, to interpolate between ticks.
    pub position_prev: Vec3,
    pub forward_prev: Vec3,
    pub altitude_prev_mu: i32,
}

/// A plane's flight. Only a plane leaves `Landed`: it takes off at speed
/// on the runway, climbs to `FLIGHT_ALTITUDE_MU`, and comes down to land
/// anywhere open when she asks (the mount button), holding over roofs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flight {
    #[default]
    Landed,
    Flying,
    Landing,
}

/// What happened during a tick, for effects and sound. Never fed back in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickEvents {
    pub jumped: bool,
    pub landed: bool,
    pub mounted: bool,
    pub dismounted: bool,
    /// She found the bunny on the mountain: it is hers now.
    pub found_bunny: bool,
    /// She finished a lap of the dirt track, in this many ticks.
    pub lap_ticks: Option<u32>,
    /// Her plane left the runway.
    pub took_off: bool,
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
    /// What she has, wears, and has parked. Changed by `apply_gear`
    /// between ticks, and by mounting and riding during them.
    pub gear: Gear,
    /// Lifetime total on vehicles. The renderer turns the wheels with it.
    pub distance_ridden_mu: u64,
    /// The house she is in, if any. Changed by `apply_village`.
    pub inside: Option<HouseId>,
    /// Her house's furniture.
    pub home: Home,
    /// The flowers in the garden.
    pub garden: Garden,
    /// Her laps of the dirt track.
    pub track: Track,
}

impl World {
    pub fn new(seed: u64) -> World {
        // She starts on the plaza, looking at her house, so the first thing
        // she sees is home. The seed is for whatever needs chance later.
        let prng = Prng::new(seed);
        let position = land::surface_point(SPAWN_DISTANCE_MU, 0);
        let forward = gear::toward(position, HouseId::Home.center());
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
                riding: false,
                ride_speed_mu_per_tick: 0,
                flight: Flight::Landed,
                position_prev: position,
                forward_prev: forward,
                altitude_prev_mu: 0,
            },
            distance_walked_mu: 0,
            quests: QuestLog::new(),
            gear: Gear::new(),
            distance_ridden_mu: 0,
            inside: None,
            home: Home::new(),
            garden: Garden::new(),
            track: Track::default(),
        };
        world.assert_invariants();
        world
    }

    /// Creative mode, for play testing: every area open, every item hers
    /// (the bunny too, and pets arrive fairly happy), and plenty of coins.
    /// The shell calls it on a separate save, so a real game never sees it.
    pub fn unlock_everything(&mut self) {
        let all_open = (SECTIONS_COUNT as u32 - 1) * STARS_PER_SECTION;
        self.quests.stars_earned = self.quests.stars_earned.max(all_open);
        self.quests.coins = self.quests.coins.max(CREATIVE_COINS);
        for item in gear::ITEMS {
            if self.gear.owns(item.id) {
                continue;
            }
            self.gear.give(item.id);
            if let Some(index) = item.id.pet_index() {
                self.gear.pet_happiness[index] = PET_HAPPINESS_START;
            }
        }
        assert_eq!(usize::from(self.sections_unlocked()), SECTIONS_COUNT);
        self.assert_invariants();
    }

    /// How many of the land's areas are open (1 ..= `SECTIONS_COUNT`).
    pub fn sections_unlocked(&self) -> u8 {
        land::sections_unlocked(self.quests.stars_earned)
    }

    /// Moves a point back into the open land and out of the houses.
    fn confine(&self, position: Vec3) -> Vec3 {
        land::confine(position, self.sections_unlocked())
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
        let mut events = TickEvents::default();
        // Indoors she stands in the house's menu: the stick does nothing.
        if self.inside.is_none() {
            if input.mount {
                self.player_mount_or_dismount(&mut events);
            }
            if self.player.riding {
                self.player_ride(input);
            } else {
                self.player_walk(input);
            }
            self.player_fly(&mut events);
            self.player_jump_and_fall(input, &mut events);
            self.find_bunny(&mut events);
        }
        let on_wheels = self.player.riding && self.player.flight == Flight::Landed;
        events.lap_ticks = self
            .track
            .update(self.player.position, on_wheels, self.tick);
        self.pet_follow();
        self.pet_get_hungry();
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

    /// Where the stick points on the surface, and how far it is tilted
    /// (1 ..= `INPUT_AXIS_MAX`). `None` when it is centered.
    fn stick_direction(&self, input: Input) -> Option<(Vec3, i64)> {
        if input.move_x == 0 && input.move_z == 0 {
            return None;
        }
        let axis_x = i64::from(input.move_x);
        let axis_z = i64::from(input.move_z);
        let axis_max = i64::from(INPUT_AXIS_MAX);
        // Small tilts walk slowly; diagonals are no faster than straight.
        let tilt = (isqrt_u64((axis_x * axis_x + axis_z * axis_z) as u64) as i64).min(axis_max);
        assert!(tilt > 0 && tilt <= axis_max);

        let forward = self.player.forward;
        let right = forward.cross(self.player.position).normalize();
        // Stick up (negative z) walks forward, away from the camera.
        let walk = normalize_wide(
            (i64::from(forward.x) * -axis_z + i64::from(right.x) * axis_x) / axis_max,
            (i64::from(forward.y) * -axis_z + i64::from(right.y) * axis_x) / axis_max,
            (i64::from(forward.z) * -axis_z + i64::from(right.z) * axis_x) / axis_max,
        );
        Some((walk, tilt))
    }

    fn player_walk(&mut self, input: Input) {
        let Some((walk, tilt)) = self.stick_direction(input) else {
            return;
        };
        let axis_max = i64::from(INPUT_AXIS_MAX);
        let unlocked = self.sections_unlocked();
        let player = &mut self.player;
        let forward = player.forward;
        let step = i64::from(PLAYER_STEP_ANGLE) * tilt / axis_max;
        let one = i64::from(ONE);
        let position = land::confine(
            normalize_wide(
                i64::from(player.position.x) + i64::from(walk.x) * step / one,
                i64::from(player.position.y) + i64::from(walk.y) * step / one,
                i64::from(player.position.z) + i64::from(walk.z) * step / one,
            ),
            unlocked,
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

    /// Speeds up or slows down toward the speed the stick asks for, steers
    /// toward where it points, and rolls along the heading.
    fn player_ride(&mut self, input: Input) {
        let vehicle = self.gear.vehicle.expect("riding needs a vehicle");
        let stats = self.gear.stats(vehicle.item);
        let wanted = self.stick_direction(input);
        let unlocked = self.sections_unlocked();
        let mut speed_target = wanted.map_or(0, |(_, tilt)| {
            (i64::from(stats.speed_max_mu_per_tick) * tilt / i64::from(INPUT_AXIS_MAX)) as i32
        });
        let player = &mut self.player;
        // A plane can't stop in the air.
        if player.flight != Flight::Landed {
            speed_target = speed_target.max(FLIGHT_SPEED_MIN_MU_PER_TICK);
        }
        // High up, a plane passes over the houses.
        let over_roofs = player.altitude_mu >= HOUSE_ROOF_MU;
        if let Some((direction, _)) = wanted {
            player.facing = gear::steer(
                player.facing,
                player.position,
                direction,
                stats.steer_units_per_tick,
            );
        }
        let speed = player.ride_speed_mu_per_tick;
        player.ride_speed_mu_per_tick = if speed < speed_target {
            (speed + stats.acceleration_mu_per_tick).min(speed_target)
        } else {
            (speed - VEHICLE_BRAKE_MU_PER_TICK).max(speed_target)
        };
        let speed = player.ride_speed_mu_per_tick;
        assert!((0..=stats.speed_max_mu_per_tick).contains(&speed));
        if speed > 0 {
            let ahead = gear::step_along(player.position, player.facing, speed);
            let position = if over_roofs {
                land::confine_to_sections(ahead, unlocked)
            } else {
                land::confine(ahead, unlocked)
            };
            // The camera swings toward the heading, faster at speed, up to
            // twice as fast as when walking.
            let weight = i64::from(CAMERA_FOLLOW_WEIGHT) * i64::from(PLAYER_SPEED_MU_PER_TICK);
            let pull = i64::from(speed.min(2 * PLAYER_SPEED_MU_PER_TICK));
            let (forward, heading) = (player.forward, player.facing);
            let follow = Vec3 {
                x: ((i64::from(forward.x) * weight + i64::from(heading.x) * pull) / weight) as i32,
                y: ((i64::from(forward.y) * weight + i64::from(heading.y) * pull) / weight) as i32,
                z: ((i64::from(forward.z) * weight + i64::from(heading.z) * pull) / weight) as i32,
            };
            player.forward = follow.tangent_to(position);
            player.facing = heading.tangent_to(position);
            player.position = position;
            self.distance_ridden_mu = self.distance_ridden_mu.saturating_add(speed as u64);
        }
        self.vehicle_follow_player();
    }

    /// While she rides, the vehicle is wherever she is.
    fn vehicle_follow_player(&mut self) {
        assert!(self.player.riding);
        let vehicle = self.gear.vehicle.as_mut().expect("riding needs a vehicle");
        vehicle.position = self.player.position;
        vehicle.heading = self.player.facing;
    }

    /// Gets on the parked vehicle if she is close to it, or off the one
    /// she rides. Only with her feet (or wheels) on the ground. In the air
    /// the same button lands the plane, or, while it comes down, flies on.
    fn player_mount_or_dismount(&mut self, events: &mut TickEvents) {
        match self.player.flight {
            Flight::Landed => {}
            Flight::Flying => {
                self.player.flight = Flight::Landing;
                return;
            }
            Flight::Landing => {
                self.player.flight = Flight::Flying;
                return;
            }
        }
        let Some(vehicle) = self.gear.vehicle else {
            return;
        };
        let unlocked = self.sections_unlocked();
        let player = &mut self.player;
        if !player.grounded {
            return;
        }
        if player.riding {
            // She steps off to the left and the vehicle stays parked.
            let left = player.position.cross(player.facing).normalize();
            let position = land::confine(
                gear::step_along(player.position, left, DISMOUNT_STEP_MU),
                unlocked,
            );
            player.forward = player.forward.tangent_to(position);
            player.facing = player.facing.tangent_to(position);
            player.position = position;
            player.riding = false;
            player.ride_speed_mu_per_tick = 0;
            events.dismounted = true;
        } else if surface_chord_mu(player.position, vehicle.position) <= i64::from(MOUNT_RANGE_MU) {
            player.position = vehicle.position;
            player.forward = player.forward.tangent_to(vehicle.position);
            player.facing = vehicle.heading;
            player.riding = true;
            events.mounted = true;
        }
    }

    /// A plane takes off from the runway at speed, climbs to its height,
    /// and when landing comes down (but not onto a roof).
    fn player_fly(&mut self, events: &mut TickEvents) {
        let flies = self.player.riding
            && self
                .gear
                .vehicle
                .is_some_and(|vehicle| self.gear.stats(vehicle.item).flies);
        let player = &mut self.player;
        if player.flight == Flight::Landed {
            let take_off = flies
                && player.grounded
                && player.ride_speed_mu_per_tick >= TAKEOFF_SPEED_MU_PER_TICK
                && land::on_runway(player.position);
            if !take_off {
                return;
            }
            player.flight = Flight::Flying;
            player.grounded = false;
            events.took_off = true;
        }
        assert!(flies && !player.grounded);
        match player.flight {
            Flight::Landed => unreachable!("handled above"),
            Flight::Flying => {
                player.altitude_mu =
                    (player.altitude_mu + FLIGHT_CLIMB_MU_PER_TICK).min(FLIGHT_ALTITUDE_MU);
            }
            Flight::Landing => {
                let floor = if village::house_under(player.position).is_some() {
                    HOUSE_ROOF_MU
                } else {
                    0
                };
                player.altitude_mu = if player.altitude_mu > floor {
                    (player.altitude_mu - FLIGHT_DESCENT_MU_PER_TICK).max(floor)
                } else {
                    (player.altitude_mu + FLIGHT_CLIMB_MU_PER_TICK).min(floor)
                };
                if player.altitude_mu == 0 {
                    player.flight = Flight::Landed;
                    player.grounded = true;
                    events.landed = true;
                }
            }
        }
    }

    fn player_jump_and_fall(&mut self, input: Input, events: &mut TickEvents) {
        if self.player.flight != Flight::Landed {
            return;
        }
        let can_jump = !self.player.riding
            || self
                .gear
                .vehicle
                .is_some_and(|vehicle| self.gear.stats(vehicle.item).can_hop);
        let player = &mut self.player;
        if input.jump && player.grounded && can_jump {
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
    }

    /// The pet walks after her (or waits at the door of the house she is
    /// in), runs if she got far ahead, and appears at her side if she left
    /// it far behind.
    fn pet_follow(&mut self) {
        let Some(mut pet) = self.gear.pet else {
            return;
        };
        let target = match self.inside {
            Some(house) => house.door(),
            None => self.player.position,
        };
        let distance = surface_chord_mu(pet.position, target);
        let unlocked = self.sections_unlocked();
        if distance > i64::from(PET_TELEPORT_FROM_MU) {
            let behind = negated(self.player.facing).tangent_to(target);
            pet.position = land::confine(gear::step_along(target, behind, PET_FOLLOW_MU), unlocked);
            pet.heading = self.player.facing.tangent_to(pet.position);
        } else if distance > i64::from(PET_FOLLOW_MU) {
            let toward = gear::toward(pet.position, target);
            let speed = if distance > i64::from(PET_RUN_FROM_MU) {
                PET_RUN_MU_PER_TICK
            } else {
                PET_WALK_MU_PER_TICK
            };
            let step = i64::from(speed).min(distance - i64::from(PET_FOLLOW_MU)) as i32;
            pet.position = land::confine(gear::step_along(pet.position, toward, step), unlocked);
            pet.heading = toward.tangent_to(pet.position);
        }
        self.gear.pet = Some(pet);
    }

    /// Walking (or riding) up to the top of the mountain finds the bunny,
    /// once.
    fn find_bunny(&mut self, events: &mut TickEvents) {
        if self.gear.owns(gear::BUNNY) {
            return;
        }
        let distance = surface_chord_mu(self.player.position, land::mountain_summit());
        if distance <= i64::from(BUNNY_FIND_RANGE_MU) {
            self.gear.give(gear::BUNNY);
            let index = gear::BUNNY.pet_index().expect("a pet");
            self.gear.pet_happiness[index] = PET_HAPPINESS_START;
            events.found_bunny = true;
        }
    }

    /// The pet that is out slowly gets hungry for attention.
    fn pet_get_hungry(&mut self) {
        let Some(pet) = self.gear.pet else {
            return;
        };
        if (self.tick + 1).is_multiple_of(PET_HAPPINESS_DECAY_TICKS) {
            let index = pet.item.pet_index().expect("a pet");
            let happiness = &mut self.gear.pet_happiness[index];
            *happiness = happiness.saturating_sub(1);
        }
    }

    /// Applies an inventory command, between ticks. A refused command
    /// changes nothing.
    pub fn apply_gear(&mut self, command: GearCommand) -> Result<GearOutcome, GearError> {
        self.assert_invariants();
        let item_of = |id: gear::ItemId| -> Result<&'static gear::Item, GearError> {
            let item = id.item().ok_or(GearError::UnknownItem)?;
            if !self.gear.owns(id) {
                return Err(GearError::NotOwned);
            }
            Ok(item)
        };
        let at_home = self.inside == Some(HouseId::Home);
        let outcome = match command {
            GearCommand::Wear { item: id } => {
                match item_of(id)?.kind {
                    ItemKind::Outfit if !at_home => return Err(GearError::NotAtHome),
                    ItemKind::Outfit => self.gear.outfit = Some(id),
                    ItemKind::Accessory => self.gear.accessory = Some(id),
                    ItemKind::PetAccessory => self.gear.pet_accessory = Some(id),
                    ItemKind::Vehicle | ItemKind::Furniture | ItemKind::Pet => {
                        return Err(GearError::WrongKind)
                    }
                }
                GearOutcome::Worn
            }
            GearCommand::TakeOff { item: id } => {
                item_of(id)?;
                if self.gear.outfit == Some(id) {
                    if !at_home {
                        return Err(GearError::NotAtHome);
                    }
                    self.gear.outfit = None;
                } else if self.gear.accessory == Some(id) {
                    self.gear.accessory = None;
                } else if self.gear.pet_accessory == Some(id) {
                    self.gear.pet_accessory = None;
                } else {
                    return Err(GearError::NotWorn);
                }
                GearOutcome::TakenOff
            }
            GearCommand::Summon { item: id } => {
                if item_of(id)?.kind != ItemKind::Vehicle {
                    return Err(GearError::WrongKind);
                }
                if self.inside.is_some() {
                    return Err(GearError::Indoors);
                }
                if self.player.riding {
                    return Err(GearError::Riding);
                }
                let player = &self.player;
                let position = self.confine(gear::step_along(
                    player.position,
                    player.facing,
                    VEHICLE_SUMMON_DISTANCE_MU,
                ));
                self.gear.vehicle = Some(Vehicle {
                    item: id,
                    position,
                    heading: player.facing.tangent_to(position),
                });
                GearOutcome::Summoned
            }
            GearCommand::PutAway => {
                if self.gear.vehicle.is_none() {
                    return Err(GearError::NoVehicle);
                }
                if self.player.riding {
                    return Err(GearError::Riding);
                }
                self.gear.vehicle = None;
                GearOutcome::PutAway
            }
            GearCommand::CallPet { item: id } => {
                if item_of(id)?.kind != ItemKind::Pet {
                    return Err(GearError::WrongKind);
                }
                if self.inside.is_some() {
                    return Err(GearError::Indoors);
                }
                let player = &self.player;
                let behind = negated(player.facing);
                let position =
                    self.confine(gear::step_along(player.position, behind, PET_FOLLOW_MU));
                self.gear.pet = Some(Pet {
                    item: id,
                    position,
                    heading: player.facing.tangent_to(position),
                });
                GearOutcome::PetCalled
            }
            GearCommand::SendPetHome => {
                if self.gear.pet.take().is_none() {
                    return Err(GearError::NoPet);
                }
                GearOutcome::PetSentHome
            }
            GearCommand::Feed => {
                let pet = self.gear.pet.ok_or(GearError::NoPet)?;
                if self.gear.treats == 0 {
                    return Err(GearError::NoTreats);
                }
                let index = pet.item.pet_index().expect("a pet");
                let happiness = self.gear.pet_happiness[index];
                if happiness >= PET_HAPPINESS_MAX {
                    return Err(GearError::PetFull);
                }
                self.gear.treats -= 1;
                self.gear.pet_happiness[index] =
                    (happiness + PET_TREAT_HAPPINESS).min(PET_HAPPINESS_MAX);
                GearOutcome::Fed
            }
        };
        self.assert_invariants();
        Ok(outcome)
    }

    /// True when a mount press now would put her on a vehicle.
    pub fn can_mount(&self) -> bool {
        let player = &self.player;
        !player.riding
            && player.grounded
            && self.gear.vehicle.is_some_and(|vehicle| {
                surface_chord_mu(player.position, vehicle.position) <= i64::from(MOUNT_RANGE_MU)
            })
    }

    /// The house whose door she could go in by now, if any.
    pub fn door_in_reach(&self) -> Option<HouseId> {
        let player = &self.player;
        if self.inside.is_some() || player.riding || !player.grounded {
            return None;
        }
        village::door_near(player.position)
    }

    /// Applies a village command (doors, shops, decorating), between
    /// ticks. A refused command changes nothing.
    pub fn apply_village(
        &mut self,
        command: VillageCommand,
    ) -> Result<VillageOutcome, VillageError> {
        self.assert_invariants();
        let coins_before = self.quests.coins;
        let outcome = match command {
            VillageCommand::Enter { house } => {
                if self.inside.is_some() {
                    return Err(VillageError::AlreadyInside);
                }
                if self.player.riding {
                    return Err(VillageError::Riding);
                }
                if !self.player.grounded {
                    return Err(VillageError::InTheAir);
                }
                let distance = surface_chord_mu(self.player.position, house.door());
                if distance > i64::from(DOOR_RANGE_MU) {
                    return Err(VillageError::TooFar);
                }
                self.inside = Some(house);
                VillageOutcome::Entered
            }
            VillageCommand::Leave => {
                self.inside.take().ok_or(VillageError::Outside)?;
                VillageOutcome::Left
            }
            VillageCommand::Buy { item: id } => {
                let house = self.inside.ok_or(VillageError::Outside)?;
                let item = id.item().ok_or(VillageError::UnknownItem)?;
                if !house.sells(item) {
                    return Err(VillageError::WrongHouse);
                }
                if self.gear.owns(id) {
                    return Err(VillageError::AlreadyOwned);
                }
                self.spend(item.price_coins)?;
                self.gear.give(id);
                if let Some(index) = id.pet_index() {
                    self.gear.pet_happiness[index] = PET_HAPPINESS_START;
                }
                VillageOutcome::Bought {
                    price_coins: item.price_coins,
                }
            }
            VillageCommand::BuyTreats => {
                if self.inside.ok_or(VillageError::Outside)? != HouseId::PetShop {
                    return Err(VillageError::WrongHouse);
                }
                if self.gear.treats > TREATS_MAX - TREATS_PER_PACK {
                    return Err(VillageError::TreatsFull);
                }
                self.spend(TREAT_PACK_PRICE_COINS)?;
                self.gear.treats += TREATS_PER_PACK;
                VillageOutcome::Bought {
                    price_coins: TREAT_PACK_PRICE_COINS,
                }
            }
            VillageCommand::Paint { item: id, paint } => {
                let index = self.garage_vehicle(id)?;
                if usize::from(paint) >= PAINTS_COUNT {
                    return Err(VillageError::UnknownPaint);
                }
                if self.gear.vehicle_custom[index].paint == paint {
                    return Err(VillageError::SamePaint);
                }
                self.spend(PAINT_PRICE_COINS)?;
                self.gear.vehicle_custom[index].paint = paint;
                VillageOutcome::Painted {
                    price_coins: PAINT_PRICE_COINS,
                }
            }
            VillageCommand::Upgrade { item: id } => {
                let index = self.garage_vehicle(id)?;
                let level = self.gear.vehicle_custom[index].level;
                if level >= VEHICLE_LEVEL_MAX {
                    return Err(VillageError::FullyUpgraded);
                }
                let price_coins = VEHICLE_UPGRADE_PRICE_COINS[usize::from(level)];
                self.spend(price_coins)?;
                self.gear.vehicle_custom[index].level = level + 1;
                VillageOutcome::Upgraded { price_coins }
            }
            VillageCommand::Place { item: id, slot } => {
                let slot = self.home_slot(slot)?;
                let item = id.item().ok_or(VillageError::UnknownItem)?;
                if item.kind != ItemKind::Furniture {
                    return Err(VillageError::WrongHouse);
                }
                if !self.gear.owns(id) {
                    return Err(VillageError::NotOwned);
                }
                let mut rotation = 0;
                if let Some(old) = self.home.slot_of(id) {
                    rotation = self.home.slots[old].expect("placed").rotation;
                    self.home.slots[old] = None;
                }
                self.home.slots[slot] = Some(Placed { item: id, rotation });
                VillageOutcome::Placed
            }
            VillageCommand::Remove { slot } => {
                let slot = self.home_slot(slot)?;
                self.home.slots[slot]
                    .take()
                    .ok_or(VillageError::EmptySlot)?;
                VillageOutcome::Removed
            }
            VillageCommand::Rotate { slot } => {
                let slot = self.home_slot(slot)?;
                let placed = self.home.slots[slot]
                    .as_mut()
                    .ok_or(VillageError::EmptySlot)?;
                placed.rotation = (placed.rotation + 1) % 4;
                VillageOutcome::Rotated
            }
            VillageCommand::Plant { plot } => {
                let plot = self.garden_plot(plot)?;
                if self.garden.plots[plot].is_some() {
                    return Err(VillageError::PlotTaken);
                }
                let flower = (self.garden.flowers_planted % u32::from(FLOWER_KINDS)) as u8;
                self.garden.plots[plot] = Some(land::Planted {
                    flower,
                    planted_tick: self.tick,
                });
                self.garden.flowers_planted = self.garden.flowers_planted.saturating_add(1);
                VillageOutcome::Planted { flower }
            }
            VillageCommand::Dig { plot } => {
                let plot = self.garden_plot(plot)?;
                self.garden.plots[plot]
                    .take()
                    .ok_or(VillageError::EmptySlot)?;
                VillageOutcome::Dug
            }
        };
        let spent = match outcome {
            VillageOutcome::Bought { price_coins }
            | VillageOutcome::Painted { price_coins }
            | VillageOutcome::Upgraded { price_coins } => price_coins,
            _ => 0,
        };
        assert_eq!(self.quests.coins + spent, coins_before);
        self.assert_invariants();
        Ok(outcome)
    }

    /// Takes coins, or refuses without taking any.
    fn spend(&mut self, price_coins: u64) -> Result<(), VillageError> {
        if self.quests.coins < price_coins {
            return Err(VillageError::NotEnoughCoins);
        }
        self.quests.coins -= price_coins;
        Ok(())
    }

    /// The index of a vehicle she owns, if she is at its workshop: the
    /// garage, or the hangar for a plane.
    fn garage_vehicle(&self, id: gear::ItemId) -> Result<usize, VillageError> {
        let house = self.inside.ok_or(VillageError::Outside)?;
        let item = id.item().ok_or(VillageError::UnknownItem)?;
        let index = id.vehicle_index().ok_or(VillageError::WrongHouse)?;
        if !house.keeps(item) {
            return Err(VillageError::WrongHouse);
        }
        if !self.gear.owns(id) {
            return Err(VillageError::NotOwned);
        }
        Ok(index)
    }

    /// The plot she can garden in: she stands on it, on foot, outside,
    /// with the hoe in hand.
    fn garden_plot(&self, plot: u8) -> Result<usize, VillageError> {
        if self.inside.is_some() {
            return Err(VillageError::AlreadyInside);
        }
        let plot = usize::from(plot);
        if plot >= GARDEN_PLOTS {
            return Err(VillageError::UnknownSlot);
        }
        if self.player.riding {
            return Err(VillageError::Riding);
        }
        if !self.player.grounded {
            return Err(VillageError::InTheAir);
        }
        if land::plot_near(self.player.position) != Some(plot) {
            return Err(VillageError::TooFar);
        }
        if self.gear.accessory != Some(gear::HOE) {
            return Err(VillageError::NoHoe);
        }
        Ok(plot)
    }

    /// The garden plot she stands on, if she could garden there now
    /// (hoe or not).
    pub fn plot_in_reach(&self) -> Option<usize> {
        let player = &self.player;
        if self.inside.is_some() || player.riding || !player.grounded {
            return None;
        }
        land::plot_near(player.position)
    }

    /// A spot in her house, if she is home.
    fn home_slot(&self, slot: u8) -> Result<usize, VillageError> {
        if self.inside.ok_or(VillageError::Outside)? != HouseId::Home {
            return Err(VillageError::WrongHouse);
        }
        let slot = usize::from(slot);
        if slot >= HOME_SLOTS {
            return Err(VillageError::UnknownSlot);
        }
        Ok(slot)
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
        let altitude_max = if player.flight == Flight::Landed {
            PLAYER_ALTITUDE_MAX_MU
        } else {
            FLIGHT_ALTITUDE_MU
        };
        if player.altitude_mu < 0 || player.altitude_mu > altitude_max {
            return Err("altitude outside the possible range");
        }
        if player.grounded && (player.altitude_mu != 0 || player.velocity_up_mu_per_tick != 0) {
            return Err("grounded player in the air");
        }
        let velocity_max = PLAYER_JUMP_VELOCITY_MU_PER_TICK + GRAVITY_MU_PER_TICK;
        if player.velocity_up_mu_per_tick.abs() > velocity_max {
            return Err("player moving up or down too fast");
        }
        self.gear.check()?;
        if player.riding {
            let Some(vehicle) = self.gear.vehicle else {
                return Err("riding without a vehicle");
            };
            if vehicle.position != player.position || vehicle.heading != player.facing {
                return Err("the vehicle she rides is not under her");
            }
            let stats = self.gear.stats(vehicle.item);
            if !(0..=stats.speed_max_mu_per_tick).contains(&player.ride_speed_mu_per_tick) {
                return Err("riding faster than the vehicle goes");
            }
            if !stats.can_hop && !player.grounded && player.flight == Flight::Landed {
                return Err("a vehicle that can't hop is in the air");
            }
            if player.flight != Flight::Landed {
                if !stats.flies {
                    return Err("flying in a vehicle that does not fly");
                }
                if player.grounded || player.altitude_mu == 0 || player.velocity_up_mu_per_tick != 0
                {
                    return Err("flying on the ground");
                }
                if player.ride_speed_mu_per_tick < FLIGHT_SPEED_MIN_MU_PER_TICK {
                    return Err("flying too slow to stay up");
                }
            }
        } else if player.ride_speed_mu_per_tick != 0 {
            return Err("moving at riding speed on foot");
        } else if player.flight != Flight::Landed {
            return Err("flying without a plane");
        }
        if self.inside.is_some() && (player.riding || !player.grounded) {
            return Err("inside a house on a vehicle or in the air");
        }
        let unlocked = self.sections_unlocked();
        if !land::is_open(player.position, unlocked) {
            return Err("she is in an area that is not open");
        }
        if self
            .gear
            .vehicle
            .is_some_and(|vehicle| !land::is_open(vehicle.position, unlocked))
        {
            return Err("the vehicle is in an area that is not open");
        }
        if self
            .gear
            .pet
            .is_some_and(|pet| !land::is_open(pet.position, unlocked))
        {
            return Err("the pet is in an area that is not open");
        }
        self.home.check(&self.gear)?;
        self.garden.check(self.tick)?;
        self.track.check(self.tick, player.riding)?;
        self.quests.check()
    }

    /// For saves from before the land was cut into areas: puts her, her
    /// vehicle and her pet back into the open land and out of the houses
    /// (some moved), and out of a house that is now in a closed area.
    pub fn settle_into_land(&mut self) {
        let unlocked = self.sections_unlocked();
        if self.inside.is_some_and(|house| house.section() > unlocked) {
            self.inside = None;
        }
        let player = &mut self.player;
        let position = land::confine(player.position, unlocked);
        player.forward = player.forward.tangent_to(position);
        player.facing = player.facing.tangent_to(position);
        player.position = position;
        player.position_prev = position;
        player.forward_prev = player.forward;
        if let Some(vehicle) = self.gear.vehicle.as_mut() {
            if player.riding {
                vehicle.position = player.position;
                vehicle.heading = player.facing;
            } else {
                vehicle.position = land::confine(vehicle.position, unlocked);
                vehicle.heading = vehicle.heading.tangent_to(vehicle.position);
            }
        }
        if let Some(pet) = self.gear.pet.as_mut() {
            pet.position = land::confine(pet.position, unlocked);
            pet.heading = pet.heading.tangent_to(pet.position);
        }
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

fn negated(v: Vec3) -> Vec3 {
    Vec3 {
        x: -v.x,
        y: -v.y,
        z: -v.z,
    }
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
    use crate::gear::ItemId;

    /// Every area open, standing on the equator half way between two
    /// houses' directions and looking north: walking straight ahead goes
    /// over both poles without touching a house.
    fn open_world(seed: u64) -> World {
        let mut world = World::new(seed);
        world.quests.stars_earned = 4 * STARS_PER_SECTION;
        let position = land::surface_point(59_690, 3 * land::PI / 4);
        let forward = Vec3::UP.tangent_to(position);
        let player = &mut world.player;
        player.position = position;
        player.position_prev = position;
        player.forward = forward;
        player.forward_prev = forward;
        player.facing = forward;
        world.assert_invariants();
        world
    }

    const FORWARD: Input = Input {
        move_x: 0,
        move_z: -100,
        ..Input::IDLE
    };

    #[test]
    fn a_lap_takes_about_a_minute() {
        let mut world = open_world(1);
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
        let mut world = open_world(2);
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
        let mut world = open_world(6);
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
        let mut world = open_world(7);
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
        let mut world = open_world(3);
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
        let mut straight = open_world(4);
        let mut diagonal = open_world(4);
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
        let mut world = open_world(5);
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

    fn id(key: &str) -> ItemId {
        crate::gear::item_by_key(key).expect("in the catalog").id
    }

    const MOUNT: Input = Input {
        mount: true,
        ..Input::IDLE
    };

    /// A new world where she already owns every item.
    fn rich(seed: u64) -> World {
        let mut world = open_world(seed);
        world.gear.owned = crate::gear::OWNED_ALL;
        world
    }

    /// A world with `vehicle` summoned and her on it.
    fn riding(seed: u64, vehicle: &str) -> World {
        let mut world = rich(seed);
        world
            .apply_gear(GearCommand::Summon { item: id(vehicle) })
            .expect("summoned");
        assert!(world.can_mount());
        assert!(world.tick(MOUNT).mounted);
        assert!(world.player.riding);
        world
    }

    #[test]
    fn riding_builds_up_to_more_than_walking_speed() {
        for key in ["bicicleta", "patinete", "carrinho_rosa"] {
            let mut world = riding(10, key);
            let stats = world.gear.stats(world.gear.vehicle.expect("out").item);
            let start = world.player.position;
            for _ in 0..TICKS_PER_SECOND * 5 {
                world.tick(FORWARD);
            }
            assert_eq!(
                world.player.ride_speed_mu_per_tick,
                stats.speed_max_mu_per_tick
            );
            // Five seconds of walking is 20 m.
            let ridden_mu = surface_chord_mu(world.player.position, start);
            assert!(ridden_mu > 30_000, "{key}: {ridden_mu} mu");
            assert_eq!(world.distance_walked_mu, 0, "{key}: riding is not walking");
            assert_eq!(
                world.gear.vehicle.expect("out").position,
                world.player.position
            );
            // Let go of the stick: it rolls on a bit, then stops.
            let mut ticks = 0;
            while world.player.ride_speed_mu_per_tick > 0 {
                let before = world.player.position;
                world.tick(Input::IDLE);
                if world.player.ride_speed_mu_per_tick > 0 {
                    assert_ne!(world.player.position, before, "{key}: it stopped dead");
                }
                ticks += 1;
                assert!(ticks < 60, "{key}: never stopped");
            }
            assert!(ticks > 10, "{key}: stopped after only {ticks} ticks");
        }
    }

    #[test]
    fn steering_is_gradual() {
        let mut world = riding(11, "bicicleta");
        for _ in 0..60 {
            world.tick(FORWARD);
        }
        let facing = world.player.facing;
        world.tick(Input {
            move_x: 100,
            ..Input::IDLE
        });
        // A bicycle turns atan(0.07), about 4 degrees, in a tick: not 90.
        let cos = world.player.facing.dot(facing) / i64::from(ONE);
        assert!(cos > i64::from(ONE) * 99 / 100, "turned too fast: {cos}");
        assert!(cos < i64::from(ONE) * 9999 / 10_000, "did not turn: {cos}");
    }

    #[test]
    fn mounting_needs_her_close_and_on_the_ground() {
        let mut world = rich(12);
        world
            .apply_gear(GearCommand::Summon {
                item: id("patinete"),
            })
            .expect("summoned");
        // Walk away from it for a second: 4 m.
        for _ in 0..TICKS_PER_SECOND {
            world.tick(Input {
                move_z: 100,
                ..Input::IDLE
            });
        }
        assert!(!world.can_mount());
        assert!(!world.tick(MOUNT).mounted);
        assert!(!world.player.riding);
        // Walk back, jump, and press mount in the air: nothing.
        for _ in 0..TICKS_PER_SECOND {
            world.tick(FORWARD);
        }
        assert!(world.can_mount());
        world.tick(Input {
            jump: true,
            ..Input::IDLE
        });
        assert!(!world.tick(MOUNT).mounted);
        while !world.player.grounded {
            world.tick(Input::IDLE);
        }
        assert!(world.tick(MOUNT).mounted);
    }

    #[test]
    fn getting_off_parks_the_vehicle_beside_her() {
        let mut world = riding(13, "carrinho_rosa");
        for _ in 0..TICKS_PER_SECOND * 2 {
            world.tick(FORWARD);
        }
        let parked_at = world.player.position;
        let events = world.tick(MOUNT);
        assert!(events.dismounted && !world.player.riding);
        assert_eq!(world.player.ride_speed_mu_per_tick, 0);
        let vehicle = world.gear.vehicle.expect("still out");
        assert_eq!(vehicle.position, parked_at);
        let apart_mu = surface_chord_mu(world.player.position, parked_at);
        assert!(
            (apart_mu - i64::from(DISMOUNT_STEP_MU)).abs() < 10,
            "{apart_mu}"
        );
        // On foot she walks at walking speed, and the car stays put.
        world.tick(FORWARD);
        assert_eq!(world.gear.vehicle.expect("still out"), vehicle);
        assert!(world.distance_walked_mu > 0);
        assert!(world.tick(MOUNT).mounted, "she can get right back on");
    }

    #[test]
    fn bicycles_hop_and_cars_do_not() {
        let mut bicycle = riding(14, "bicicleta");
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        assert!(bicycle.tick(jump).jumped);
        assert!(!bicycle.tick(MOUNT).dismounted, "no getting off in the air");
        let mut car = riding(14, "carrinho_rosa");
        assert!(!car.tick(jump).jumped);
        assert!(car.player.grounded);
    }

    #[test]
    fn inventory_commands() {
        let mut world = rich(15);
        let wear = |key| GearCommand::Wear { item: id(key) };
        // Outfits change in the wardrobe at home, accessories anywhere.
        assert_eq!(
            world.apply_gear(wear("tutu_bailarina")),
            Err(GearError::NotAtHome)
        );
        world.inside = Some(HouseId::Home);
        assert_eq!(
            world.apply_gear(wear("tutu_bailarina")),
            Ok(GearOutcome::Worn)
        );
        assert_eq!(world.apply_gear(wear("quimono_zen")), Ok(GearOutcome::Worn));
        assert_eq!(
            world.apply_gear(wear("oculos_coracao")),
            Ok(GearOutcome::Worn)
        );
        assert_eq!(
            world.gear.outfit,
            Some(id("quimono_zen")),
            "one outfit at a time"
        );
        assert_eq!(world.gear.accessory, Some(id("oculos_coracao")));
        let before = world;
        let refused = [
            (wear("bicicleta"), GearError::WrongKind),
            (
                GearCommand::Summon {
                    item: id("tunica_lua"),
                },
                GearError::WrongKind,
            ),
            (
                GearCommand::TakeOff {
                    item: id("tutu_bailarina"),
                },
                GearError::NotWorn,
            ),
            (
                GearCommand::Wear { item: ItemId(99) },
                GearError::UnknownItem,
            ),
            (GearCommand::PutAway, GearError::NoVehicle),
            (
                GearCommand::Summon {
                    item: id("bicicleta"),
                },
                GearError::Indoors,
            ),
            (GearCommand::Feed, GearError::NoPet),
        ];
        for (command, error) in refused {
            assert_eq!(world.apply_gear(command), Err(error));
            assert_eq!(world, before, "a refused command changed the world");
        }
        world.gear.owned &= !id("vestido_gotico").bit_for_tests();
        assert_eq!(
            world.apply_gear(wear("vestido_gotico")),
            Err(GearError::NotOwned)
        );
        assert_eq!(
            world.apply_gear(GearCommand::TakeOff {
                item: id("quimono_zen")
            }),
            Ok(GearOutcome::TakenOff)
        );
        assert_eq!(world.gear.outfit, None);
        world.inside = None;
        assert_eq!(
            world.apply_gear(wear("vestido_morango")),
            Err(GearError::NotAtHome)
        );
        assert_eq!(world.apply_gear(wear("lacinho_pet")), Ok(GearOutcome::Worn));
        assert_eq!(world.gear.pet_accessory, Some(id("lacinho_pet")));

        let mut world = riding(15, "bicicleta");
        let summon = GearCommand::Summon {
            item: id("patinete"),
        };
        assert_eq!(world.apply_gear(summon), Err(GearError::Riding));
        assert_eq!(
            world.apply_gear(GearCommand::PutAway),
            Err(GearError::Riding)
        );
        world.tick(MOUNT);
        assert_eq!(world.apply_gear(summon), Ok(GearOutcome::Summoned));
        assert_eq!(world.gear.vehicle.expect("out").item, id("patinete"));
        assert_eq!(
            world.apply_gear(GearCommand::PutAway),
            Ok(GearOutcome::PutAway)
        );
        assert!(world.gear.vehicle.is_none());
        assert!(!world.tick(MOUNT).mounted);
    }

    /// The stick that walks her straight toward `target`.
    fn stick_toward(world: &World, target: Vec3) -> Input {
        let player = &world.player;
        let toward = gear::toward(player.position, target);
        let right = player.forward.cross(player.position).normalize();
        let one = i64::from(ONE);
        let axis = |v: i64| (v * 100 / one).clamp(-100, 100) as i8;
        Input {
            move_x: axis(toward.dot(right) / one),
            move_z: axis(-toward.dot(player.forward) / one),
            ..Input::IDLE
        }
    }

    /// Walks her to within `close_mu` of `target`; panics if she can't.
    fn walk_to(world: &mut World, target: Vec3, close_mu: i64) {
        for _ in 0..TICKS_PER_SECOND * 120 {
            if surface_chord_mu(world.player.position, target) <= close_mu {
                return;
            }
            world.tick(stick_toward(world, target));
        }
        panic!("never got there");
    }

    /// Walks her to the plaza, then to `house`'s door, and in.
    fn go_into(world: &mut World, house: HouseId) {
        walk_to(world, Vec3::UP, 1_000);
        walk_to(world, house.door(), i64::from(DOOR_RANGE_MU) / 2);
        assert_eq!(world.door_in_reach(), Some(house));
        assert_eq!(
            world.apply_village(VillageCommand::Enter { house }),
            Ok(VillageOutcome::Entered)
        );
    }

    #[test]
    fn houses_are_walls() {
        for house in village::HOUSE_IDS {
            let mut world = open_world(21);
            walk_to(&mut world, Vec3::UP, 1_000);
            // Straight at the middle of the house, for 30 seconds: long
            // enough to reach the garage, 84 m out.
            for _ in 0..TICKS_PER_SECOND * 30 {
                world.tick(stick_toward(&world, house.center()));
                let distance = surface_chord_mu(world.player.position, house.center());
                assert!(distance >= i64::from(HOUSE_RADIUS_MU) - 10, "{distance}");
            }
            // She ends up at the wall, by the door she walked at.
            assert_eq!(world.door_in_reach(), Some(house));
        }
    }

    #[test]
    fn doors_let_her_in_on_foot_only_and_inside_she_stays_put() {
        let mut world = open_world(22);
        let enter = VillageCommand::Enter {
            house: HouseId::Boutique,
        };
        walk_to(&mut world, Vec3::UP, 1_000);
        assert_eq!(world.apply_village(enter), Err(VillageError::TooFar));
        assert_eq!(
            world.apply_village(VillageCommand::Leave),
            Err(VillageError::Outside)
        );
        walk_to(&mut world, HouseId::Boutique.door(), 500);
        world.tick(Input {
            jump: true,
            ..Input::IDLE
        });
        assert_eq!(world.apply_village(enter), Err(VillageError::InTheAir));
        for _ in 0..60 {
            world.tick(Input::IDLE);
        }
        assert_eq!(world.apply_village(enter), Ok(VillageOutcome::Entered));
        assert_eq!(world.apply_village(enter), Err(VillageError::AlreadyInside));
        assert_eq!(world.door_in_reach(), None);
        let position = world.player.position;
        for _ in 0..120 {
            world.tick(Input {
                move_z: -100,
                jump: true,
                mount: true,
                ..Input::IDLE
            });
        }
        assert_eq!(world.player.position, position, "she walked indoors");
        assert!(world.player.grounded);
        assert_eq!(
            world.apply_village(VillageCommand::Leave),
            Ok(VillageOutcome::Left)
        );
        assert_eq!(world.inside, None);
    }

    #[test]
    fn shops_sell_only_their_own_things_for_coins() {
        let mut world = open_world(23);
        let buy = |key| VillageCommand::Buy { item: id(key) };
        assert_eq!(
            world.apply_village(buy("tutu_bailarina")),
            Err(VillageError::Outside)
        );
        go_into(&mut world, HouseId::Boutique);
        assert_eq!(
            world.apply_village(buy("tutu_bailarina")),
            Err(VillageError::NotEnoughCoins)
        );
        world.quests.coins = 100;
        assert_eq!(
            world.apply_village(buy("tutu_bailarina")),
            Ok(VillageOutcome::Bought { price_coins: 60 })
        );
        assert_eq!(world.quests.coins, 40);
        assert!(world.gear.owns(id("tutu_bailarina")));
        let before = world;
        let refused = [
            (buy("tutu_bailarina"), VillageError::AlreadyOwned),
            (buy("bicicleta"), VillageError::WrongHouse),
            (buy("gatinho"), VillageError::WrongHouse),
            (
                VillageCommand::Buy { item: ItemId(0) },
                VillageError::UnknownItem,
            ),
            (VillageCommand::BuyTreats, VillageError::WrongHouse),
            (
                VillageCommand::Place {
                    item: id("cama_nuvem"),
                    slot: 0,
                },
                VillageError::WrongHouse,
            ),
            (buy("bolsa_coracao"), VillageError::WrongHouse),
            (buy("jaqueta_rock"), VillageError::NotEnoughCoins),
        ];
        for (command, error) in refused {
            assert_eq!(world.apply_village(command), Err(error), "{command:?}");
            assert_eq!(world, before, "a refused command changed the world");
        }
        world.quests.coins = 70;
        assert_eq!(
            world.apply_village(buy("vestido_morango")),
            Ok(VillageOutcome::Bought { price_coins: 60 })
        );
        assert_eq!(world.quests.coins, 10);
    }

    #[test]
    fn the_garage_paints_and_upgrades() {
        let mut world = open_world(24);
        world.quests.coins = 2_000;
        go_into(&mut world, HouseId::Garage);
        let bike = id("bicicleta");
        let paint = |paint| VillageCommand::Paint { item: bike, paint };
        let upgrade = VillageCommand::Upgrade { item: bike };
        assert_eq!(world.apply_village(paint(1)), Err(VillageError::NotOwned));
        assert_eq!(
            world.apply_village(VillageCommand::Buy { item: bike }),
            Ok(VillageOutcome::Bought { price_coins: 150 })
        );
        assert_eq!(
            world.apply_village(paint(2)),
            Ok(VillageOutcome::Painted { price_coins: 40 })
        );
        assert_eq!(world.apply_village(paint(2)), Err(VillageError::SamePaint));
        assert_eq!(
            world.apply_village(paint(6)),
            Err(VillageError::UnknownPaint)
        );
        let base = world.gear.stats(bike);
        assert_eq!(
            world.apply_village(upgrade),
            Ok(VillageOutcome::Upgraded { price_coins: 100 })
        );
        assert_eq!(
            world.apply_village(upgrade),
            Ok(VillageOutcome::Upgraded { price_coins: 200 })
        );
        assert_eq!(
            world.apply_village(upgrade),
            Err(VillageError::FullyUpgraded)
        );
        let fast = world.gear.stats(bike);
        assert_eq!(
            fast.speed_max_mu_per_tick,
            base.speed_max_mu_per_tick * 130 / 100
        );
        assert_eq!(world.quests.coins, 2_000 - 150 - 40 - 300);
        assert_eq!(
            world.apply_village(VillageCommand::Paint {
                item: id("tutu_bailarina"),
                paint: 1
            }),
            Err(VillageError::WrongHouse)
        );
    }

    #[test]
    fn she_decorates_her_house() {
        let mut world = open_world(25);
        world.quests.coins = 500;
        go_into(&mut world, HouseId::Home);
        let bed = id("cama_nuvem");
        let place = |item, slot| VillageCommand::Place { item, slot };
        assert_eq!(
            world.apply_village(place(bed, 0)),
            Err(VillageError::NotOwned)
        );
        world
            .apply_village(VillageCommand::Buy { item: bed })
            .expect("furniture is sold at home");
        assert_eq!(
            world.apply_village(place(bed, 4)),
            Ok(VillageOutcome::Placed)
        );
        assert_eq!(
            world.apply_village(VillageCommand::Rotate { slot: 4 }),
            Ok(VillageOutcome::Rotated)
        );
        // Moving keeps how it was turned and empties the old spot.
        assert_eq!(
            world.apply_village(place(bed, 0)),
            Ok(VillageOutcome::Placed)
        );
        assert_eq!(world.home.slots[4], None);
        assert_eq!(world.home.slots[0].expect("placed").rotation, 1);
        assert_eq!(
            world.apply_village(place(bed, HOME_SLOTS as u8)),
            Err(VillageError::UnknownSlot)
        );
        assert_eq!(
            world.apply_village(VillageCommand::Remove { slot: 4 }),
            Err(VillageError::EmptySlot)
        );
        assert_eq!(
            world.apply_village(place(id("tutu_bailarina"), 1)),
            Err(VillageError::WrongHouse)
        );
        assert_eq!(
            world.apply_village(VillageCommand::Remove { slot: 0 }),
            Ok(VillageOutcome::Removed)
        );
        assert_eq!(world.home, Home::new());
        assert!(world.gear.owns(bed), "removed furniture stays hers");
    }

    #[test]
    fn a_pet_follows_her_and_likes_treats() {
        let mut world = open_world(26);
        world.quests.coins = 500;
        go_into(&mut world, HouseId::PetShop);
        let cat = id("gatinho");
        world
            .apply_village(VillageCommand::Buy { item: cat })
            .expect("bought");
        assert_eq!(world.gear.happiness(cat), PET_HAPPINESS_START);
        assert_eq!(
            world.apply_village(VillageCommand::BuyTreats),
            Ok(VillageOutcome::Bought { price_coins: 15 })
        );
        assert_eq!(world.gear.treats, TREATS_PER_PACK);
        assert_eq!(
            world.apply_gear(GearCommand::CallPet { item: cat }),
            Err(GearError::Indoors)
        );
        world.apply_village(VillageCommand::Leave).expect("left");
        assert_eq!(
            world.apply_gear(GearCommand::CallPet { item: cat }),
            Ok(GearOutcome::PetCalled)
        );
        // Walk away from the village for ten seconds: it keeps up.
        walk_to(&mut world, Vec3::UP, 1_000);
        let away = Vec3::RIGHT;
        for _ in 0..TICKS_PER_SECOND * 10 {
            world.tick(stick_toward(&world, away));
            let pet = world.gear.pet.expect("out");
            let distance = surface_chord_mu(pet.position, world.player.position);
            assert!(distance <= i64::from(PET_RUN_FROM_MU), "{distance}");
        }
        assert_eq!(world.apply_gear(GearCommand::Feed), Ok(GearOutcome::Fed));
        assert_eq!(world.gear.treats, TREATS_PER_PACK - 1);
        assert_eq!(
            world.gear.happiness(cat),
            PET_HAPPINESS_START + PET_TREAT_HAPPINESS
        );
        world.apply_gear(GearCommand::Feed).expect("fed");
        assert_eq!(world.gear.happiness(cat), PET_HAPPINESS_MAX);
        assert_eq!(world.apply_gear(GearCommand::Feed), Err(GearError::PetFull));
        // It gets hungry again, slowly.
        let ticks = PET_HAPPINESS_DECAY_TICKS * 3;
        for _ in 0..ticks {
            world.tick(Input::IDLE);
        }
        assert_eq!(world.gear.happiness(cat), PET_HAPPINESS_MAX - 3);
        assert_eq!(
            world.apply_gear(GearCommand::SendPetHome),
            Ok(GearOutcome::PetSentHome)
        );
        assert_eq!(world.apply_gear(GearCommand::Feed), Err(GearError::NoPet));
    }

    #[test]
    fn a_pet_left_far_behind_catches_up_at_once() {
        let mut world = riding(27, "carrinho_rosa");
        world.gear.pet_happiness[0] = PET_HAPPINESS_START;
        world.tick(MOUNT);
        world
            .apply_gear(GearCommand::CallPet {
                item: id("gatinho"),
            })
            .expect("called");
        world.tick(MOUNT);
        assert!(world.player.riding);
        for _ in 0..TICKS_PER_SECOND * 20 {
            world.tick(FORWARD);
            let pet = world.gear.pet.expect("out");
            let distance = surface_chord_mu(pet.position, world.player.position);
            assert!(
                distance <= i64::from(PET_TELEPORT_FROM_MU) + 300,
                "{distance}"
            );
        }
    }

    #[test]
    fn spawn_is_on_the_surface_for_many_seeds() {
        for seed in 0..1_000 {
            World::new(seed).assert_invariants();
        }
    }

    /// The stick that walks (or steers) her along `direction`, a unit
    /// vector along the surface where she stands.
    fn stick_along(world: &World, direction: Vec3) -> Input {
        let player = &world.player;
        let right = player.forward.cross(player.position).normalize();
        let one = i64::from(ONE);
        let axis = |v: i64| (v * 100 / one).clamp(-100, 100) as i8;
        Input {
            move_x: axis(direction.dot(right) / one),
            move_z: axis(-direction.dot(player.forward) / one),
            ..Input::IDLE
        }
    }

    /// Puts her (on foot) at `position`, looking north.
    fn teleport(world: &mut World, position: Vec3) {
        let forward = land::north_at(position);
        let player = &mut world.player;
        player.position = position;
        player.position_prev = position;
        player.forward = forward;
        player.forward_prev = forward;
        player.facing = forward;
        world.assert_invariants();
    }

    fn finish_quest(world: &mut World, stars: u8) {
        use crate::quest::{QuestCommand, QuestOutcome, QuestTitle, Stars};
        let add = QuestCommand::Add {
            title: QuestTitle::new("lavar a louça").expect("valid"),
            stars: Stars::new(stars).expect("valid"),
        };
        let Ok(QuestOutcome::Added { id }) = world.quests.apply(add) else {
            panic!("not added");
        };
        world
            .quests
            .apply(QuestCommand::Complete { id })
            .expect("completed");
    }

    #[test]
    fn creative_mode_unlocks_everything_and_keeps_what_was_there() {
        let mut world = World::new(45);
        world.gear.give(id("gatinho"));
        world.gear.pet_happiness[0] = 7;
        world.unlock_everything();
        assert_eq!(usize::from(world.sections_unlocked()), SECTIONS_COUNT);
        assert_eq!(world.gear.owned, crate::gear::OWNED_ALL);
        assert_eq!(world.quests.coins, CREATIVE_COINS);
        assert_eq!(world.gear.pet_happiness[0], 7);
        assert_eq!(world.gear.pet_happiness[1], PET_HAPPINESS_START);
        // Again: nothing changes.
        let before = world;
        world.unlock_everything();
        assert_eq!(world, before);
        // It saves and loads like any world.
        let loaded = crate::save::decode(&crate::save::encode(&world)).expect("loads");
        assert_eq!(loaded.state_hash(), world.state_hash());
    }

    #[test]
    fn a_new_game_starts_on_the_plaza_looking_at_her_house() {
        let world = World::new(30);
        assert_eq!(world.sections_unlocked(), 1);
        let ahead = gear::step_along(world.player.position, world.player.facing, 3_000);
        let before = surface_chord_mu(world.player.position, HouseId::Home.center());
        assert!(surface_chord_mu(ahead, HouseId::Home.center()) < before - 2_500);
    }

    #[test]
    fn closed_areas_stop_her_and_finished_quests_open_them() {
        let mut world = World::new(31);
        let far_south = land::surface_point(100_000, land::quarter_turns(1) / 2);
        for _ in 0..TICKS_PER_SECOND * 20 {
            world.tick(stick_toward(&world, far_south));
        }
        assert_eq!(land::section_of(world.player.position), 1);
        assert!(land::at_border(world.player.position, 1));
        // Four medium quests are not enough; a fifth opens area 2.
        for _ in 0..4 {
            finish_quest(&mut world, 2);
        }
        assert_eq!(world.sections_unlocked(), 1);
        finish_quest(&mut world, 2);
        assert_eq!(world.sections_unlocked(), 2);
        for _ in 0..TICKS_PER_SECOND * 20 {
            world.tick(stick_toward(&world, far_south));
        }
        assert_eq!(land::section_of(world.player.position), 2);
        assert!(land::at_border(world.player.position, 2));
    }

    #[test]
    fn the_bunny_waits_on_the_mountain_and_is_not_for_sale() {
        let mut world = open_world(32);
        world.quests.coins = 1_000;
        go_into(&mut world, HouseId::PetShop);
        assert_eq!(
            world.apply_village(VillageCommand::Buy {
                item: crate::gear::BUNNY
            }),
            Err(VillageError::WrongHouse)
        );
        world.apply_village(VillageCommand::Leave).expect("left");
        let summit = land::mountain_summit();
        let mut found = 0;
        for _ in 0..TICKS_PER_SECOND * 60 {
            if surface_chord_mu(world.player.position, summit) < 200 {
                break;
            }
            found += u32::from(world.tick(stick_toward(&world, summit)).found_bunny);
        }
        assert_eq!(found, 1);
        assert!(world.gear.owns(crate::gear::BUNNY));
        assert_eq!(
            world.gear.happiness(crate::gear::BUNNY),
            PET_HAPPINESS_START
        );
        // It is a pet like the others: it comes when called.
        assert_eq!(
            world.apply_gear(GearCommand::CallPet {
                item: crate::gear::BUNNY
            }),
            Ok(GearOutcome::PetCalled)
        );
    }

    #[test]
    fn she_plants_flowers_with_the_hoe() {
        let mut world = open_world(33);
        world.quests.coins = 100;
        go_into(&mut world, HouseId::Accessories);
        let hoe = crate::gear::HOE;
        assert_eq!(
            world.apply_village(VillageCommand::Buy { item: hoe }),
            Ok(VillageOutcome::Bought { price_coins: 20 })
        );
        world.apply_village(VillageCommand::Leave).expect("left");
        let plot = land::garden_plot(0);
        walk_to(&mut world, plot, 200);
        assert_eq!(world.plot_in_reach(), Some(0));
        let plant = |plot| VillageCommand::Plant { plot };
        assert_eq!(world.apply_village(plant(0)), Err(VillageError::NoHoe));
        world
            .apply_gear(GearCommand::Wear { item: hoe })
            .expect("in hand");
        assert_eq!(world.apply_village(plant(1)), Err(VillageError::TooFar));
        assert_eq!(
            world.apply_village(plant(9)),
            Err(VillageError::UnknownSlot)
        );
        assert_eq!(
            world.apply_village(plant(0)),
            Ok(VillageOutcome::Planted { flower: 0 })
        );
        assert_eq!(world.apply_village(plant(0)), Err(VillageError::PlotTaken));
        let planted = world.garden.plots[0].expect("planted");
        for _ in 0..2 * FLOWER_STAGE_TICKS {
            world.tick(Input::IDLE);
        }
        assert_eq!(planted.stage(world.tick), 2, "in bloom");
        let dig = VillageCommand::Dig { plot: 0 };
        assert_eq!(world.apply_village(dig), Ok(VillageOutcome::Dug));
        assert_eq!(world.apply_village(dig), Err(VillageError::EmptySlot));
        // The next flower is the next color.
        assert_eq!(
            world.apply_village(plant(0)),
            Ok(VillageOutcome::Planted { flower: 1 })
        );
        assert_eq!(world.garden.flowers_planted, 2);
    }

    #[test]
    fn the_dirt_track_times_her_laps() {
        let mut world = rich(34);
        let center = land::track_center();
        let middle = (TRACK_RADIUS_INNER_MU + TRACK_RADIUS_OUTER_MU) / 2;
        teleport(&mut world, land::offset(center, middle, 0));
        world
            .apply_gear(GearCommand::Summon {
                item: id("bicicleta"),
            })
            .expect("summoned");
        assert!(world.tick(MOUNT).mounted);
        let mut laps = Vec::new();
        for _ in 0..TICKS_PER_SECOND * 60 {
            // Around the ring, leaning back toward its middle line.
            let p = world.player.position;
            let around = center.cross(p).normalize().tangent_to(p);
            let inward = gear::toward(p, center);
            let off = surface_chord_mu(p, center) - i64::from(middle);
            let lean = (off * i64::from(ONE) / 1_500).clamp(-i64::from(ONE), i64::from(ONE));
            let one = i64::from(ONE);
            let direction = normalize_wide(
                i64::from(around.x) + i64::from(inward.x) * lean / one,
                i64::from(around.y) + i64::from(inward.y) * lean / one,
                i64::from(around.z) + i64::from(inward.z) * lean / one,
            )
            .tangent_to(p);
            if let Some(ticks) = world.tick(stick_along(&world, direction)).lap_ticks {
                laps.push(ticks);
            }
        }
        assert!(laps.len() >= 3, "laps {laps:?}");
        assert_eq!(world.track.laps as usize, laps.len());
        assert_eq!(
            world.track.best_lap_ticks,
            *laps.iter().min().expect("laps")
        );
        // About 40 m around at up to 9 m/s: a few seconds a lap.
        assert!(laps.iter().all(|&t| t > TICKS_PER_SECOND * 3), "{laps:?}");
        // Getting off ends the lap.
        world.tick(MOUNT);
        assert_eq!(world.track.lap, None);
    }

    /// Her in a plane on the runway's -x end, facing along it toward the
    /// pole.
    fn in_a_plane_on_the_runway(seed: u64, plane: &str) -> World {
        let mut world = rich(seed);
        let start = land::runway_point(-12_000);
        teleport(&mut world, start);
        let ahead = gear::toward(start, land::SOUTH_POLE);
        let player = &mut world.player;
        player.forward = ahead;
        player.forward_prev = ahead;
        player.facing = ahead;
        world
            .apply_gear(GearCommand::Summon { item: id(plane) })
            .expect("summoned");
        assert!(world.tick(MOUNT).mounted);
        world
    }

    /// Full stick along the runway, toward its +x end.
    fn down_the_runway(world: &World) -> Input {
        let end = land::runway_point(RUNWAY_HALF_LENGTH_MU);
        stick_along(world, gear::toward(world.player.position, end))
    }

    #[test]
    fn planes_take_off_from_the_runway_fly_over_houses_and_land() {
        let mut world = in_a_plane_on_the_runway(40, "aviaozinho_rosa");
        let mut took_off = None;
        for tick in 0..TICKS_PER_SECOND * 4 {
            if world.tick(down_the_runway(&world)).took_off {
                took_off = Some(tick);
                break;
            }
            assert_eq!(world.player.flight, Flight::Landed);
        }
        assert!(took_off.is_some(), "never took off");
        assert!(land::on_runway(world.player.position));
        assert_eq!(world.player.flight, Flight::Flying);
        assert!(!world.player.grounded && world.player.altitude_mu > 0);

        // Up in the air: no getting off, no doors, no stopping, no hops.
        for _ in 0..TICKS_PER_SECOND * 3 {
            world.tick(Input {
                jump: true,
                ..Input::IDLE
            });
        }
        assert_eq!(world.player.altitude_mu, FLIGHT_ALTITUDE_MU);
        assert_eq!(
            world.player.ride_speed_mu_per_tick,
            FLIGHT_SPEED_MIN_MU_PER_TICK
        );
        assert!(world.player.riding && !world.can_mount());
        assert_eq!(world.door_in_reach(), None);

        // High up, she flies right over the hangar.
        let hangar = HouseId::Hangar.center();
        let mut over_the_roof = false;
        for _ in 0..TICKS_PER_SECOND * 20 {
            world.tick(stick_along(
                &world,
                gear::toward(world.player.position, hangar),
            ));
            if village::house_under(world.player.position) == Some(HouseId::Hangar) {
                over_the_roof = true;
                break;
            }
        }
        assert!(over_the_roof, "the hangar's walls stopped a plane up high");

        // Landing over a roof holds above it until she is past.
        world.tick(MOUNT);
        assert_eq!(world.player.flight, Flight::Landing);
        let mut lowest_over_a_roof = i32::MAX;
        let mut landed = false;
        for _ in 0..TICKS_PER_SECOND * 20 {
            let events = world.tick(FORWARD);
            if village::house_under(world.player.position).is_some() {
                lowest_over_a_roof = lowest_over_a_roof.min(world.player.altitude_mu);
            }
            if events.landed {
                landed = true;
                break;
            }
        }
        assert!(landed, "never landed");
        assert!(lowest_over_a_roof >= HOUSE_ROOF_MU, "{lowest_over_a_roof}");
        assert!(village::house_under(world.player.position).is_none());
        assert_eq!(world.player.flight, Flight::Landed);
        assert!(world.player.grounded && world.player.riding);

        // On the ground it stops and she gets off.
        for _ in 0..TICKS_PER_SECOND * 3 {
            world.tick(Input::IDLE);
        }
        assert_eq!(world.player.ride_speed_mu_per_tick, 0);
        assert!(world.tick(MOUNT).dismounted);
    }

    #[test]
    fn coming_down_can_turn_back_into_flying() {
        let mut world = in_a_plane_on_the_runway(41, "jatinho_gotico");
        while !world.tick(down_the_runway(&world)).took_off {}
        for _ in 0..TICKS_PER_SECOND * 3 {
            world.tick(FORWARD);
        }
        world.tick(MOUNT);
        for _ in 0..TICKS_PER_SECOND {
            world.tick(FORWARD);
        }
        assert!(world.player.altitude_mu < FLIGHT_ALTITUDE_MU);
        world.tick(MOUNT);
        assert_eq!(world.player.flight, Flight::Flying);
        for _ in 0..TICKS_PER_SECOND * 2 {
            world.tick(FORWARD);
        }
        assert_eq!(world.player.altitude_mu, FLIGHT_ALTITUDE_MU);
    }

    #[test]
    fn only_planes_on_the_runway_take_off() {
        // A car at full speed down the runway stays on the ground.
        let mut world = in_a_plane_on_the_runway(42, "carrinho_rosa");
        for _ in 0..TICKS_PER_SECOND * 3 {
            assert!(!world.tick(down_the_runway(&world)).took_off);
        }
        assert!(world.player.grounded);
        // A plane at full speed on the grass does too.
        let mut world = rich(43);
        world
            .apply_gear(GearCommand::Summon {
                item: id("biplano_lilas"),
            })
            .expect("summoned");
        assert!(world.tick(MOUNT).mounted);
        for _ in 0..TICKS_PER_SECOND * 4 {
            assert!(!world.tick(FORWARD).took_off);
        }
        assert!(world.player.ride_speed_mu_per_tick > TAKEOFF_SPEED_MU_PER_TICK);
        assert_eq!(world.player.flight, Flight::Landed);
    }

    #[test]
    fn the_hangar_sells_and_paints_planes_and_the_garage_does_not() {
        let mut world = open_world(44);
        world.quests.coins = 5_000;
        let plane = id("aviaozinho_rosa");
        world.inside = Some(HouseId::Garage);
        assert_eq!(
            world.apply_village(VillageCommand::Buy { item: plane }),
            Err(VillageError::WrongHouse)
        );
        world.inside = Some(HouseId::Hangar);
        assert!(world
            .apply_village(VillageCommand::Buy { item: plane })
            .is_ok());
        assert_eq!(
            world.apply_village(VillageCommand::Buy {
                item: id("bicicleta")
            }),
            Err(VillageError::WrongHouse)
        );
        assert!(world
            .apply_village(VillageCommand::Paint {
                item: plane,
                paint: 2
            })
            .is_ok());
        assert!(world
            .apply_village(VillageCommand::Upgrade { item: plane })
            .is_ok());
        world.inside = Some(HouseId::Garage);
        assert_eq!(
            world.apply_village(VillageCommand::Upgrade { item: plane }),
            Err(VillageError::WrongHouse)
        );
        let custom = world.gear.custom(plane);
        assert_eq!((custom.paint, custom.level), (2, 1));
    }
}
