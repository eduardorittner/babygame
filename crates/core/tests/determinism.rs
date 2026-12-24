//! Golden runs: fixed seeds, fixed inputs, known final state hashes.
//!
//! CI runs these tests twice, natively and as WebAssembly under wasmtime
//! (`cargo test --target wasm32-wasip1`). The hashes are constants in the
//! source, so both targets must reach the identical state, bit for bit.
//!
//! If you change game rules on purpose, these hashes change: update them,
//! and say so in the commit. If they change by accident, you broke
//! determinism or the save format.

mod support;

use babygame_core::constants::{DOOR_RANGE_MU, STARS_PER_SECTION, TICKS_PER_SECOND};
use babygame_core::gear::{item_by_key, toward, ItemId, BUNNY, HOE, ITEMS, OWNED_ALL};
use babygame_core::land;
use babygame_core::world::surface_chord_mu;
use babygame_core::{
    Driver, GearCommand, HouseId, Input, ItemKind, Prng, Vec3, VillageCommand, World,
};
use support::{Faults, SimClock, SimEntropy, SimInput, SimStorage};

const GOLDEN_SEED: u64 = 20_261_221;
/// Ten minutes of play at 60 ticks per second.
const GOLDEN_TICKS: u32 = 36_000;

// Changed with planes (save format v8): a save now ends with a sky
// section (her flight, the planes' paint and upgrades), so every hash
// moved. Written in the version 7 layout, golden_world, golden_driver and
// golden_village give exactly the hashes before (0x097e_cb54_ba26_3a51,
// 0x43e1_4205_2ab1_697c, 0xfe70_bf79_aeb9_4d3e): nothing else changed
// for them. golden_ride now also takes turns with the three planes
// (driving them on the grass, no runway in area 1), so it rides
// differently; with only the first three vehicles, and owning only the
// 30 items of before, it gives the old 0x2158_1c21_3aab_0bc4 and 927_829
// mu. golden_flight is new.
//
// Changed with the land's five areas (save format v7). The world hash is
// the hash of the save bytes, and a save now has a land section (stars
// earned, garden, track); a new game now starts on the plaza looking at
// her house instead of at a random spot, and only area 1 is open.
// - golden_world: same distance walked. Started where the old random
//   spawn put her, with every area open, and written in the version 6
//   layout, the run hashes to 0xb26d_7f62_a0c1_1d1a, the value before.
// - golden_ride: the same check (with the 29 items that existed then)
//   gives the old 0xe27c_0f45_f685_dfd2 and 970_916 mu ridden.
// - golden_driver: the random walker bumps into a house. House centers
//   are now placed with a full integer sine series instead of a
//   short one (about 2 mm apart), and two shops moved out to the new
//   areas. With the old spot, all areas open, the old house formula and
//   positions, and no bunny to find, the version 6 layout reproduces the
//   old 0x2b3b_60e3_32da_2f64 exactly.
// - golden_village: a new script (five shops, the bunny, the garden).
const GOLDEN_WORLD_HASH: u64 = 0x5d7c_d14d_b922_3f62;
const GOLDEN_WORLD_WALKED_MU: u64 = 1_769_640;
const GOLDEN_DRIVER_HASH: u64 = 0x2e3d_3d2d_1115_6b58;
// Ten minutes of riding every vehicle: see `golden_ride`.
const GOLDEN_RIDE_HASH: u64 = 0x33e6_9eac_01cd_222f;
const GOLDEN_RIDE_RIDDEN_MU: u64 = 764_416;
// A day in the village: see `golden_village`.
const GOLDEN_VILLAGE_HASH: u64 = 0x41b0_b5a3_f741_3e1d;
// A flight from the runway: see `golden_flight`.
const GOLDEN_FLIGHT_HASH: u64 = 0x5baa_4ae1_3087_44bb;

/// Inputs straight from a PRNG, held for 20 ticks each.
fn scripted_run(seed: u64, ticks: u32, world: World) -> World {
    scripted_run_from(seed, 0, ticks, world)
}

#[test]
fn golden_world() {
    let world = scripted_run(GOLDEN_SEED, GOLDEN_TICKS, World::new(GOLDEN_SEED));
    println!(
        "world hash {:#018x}, walked {} mu",
        world.state_hash(),
        world.distance_walked_mu
    );
    assert_eq!(world.tick, u64::from(GOLDEN_TICKS));
    assert_eq!(world.state_hash(), GOLDEN_WORLD_HASH);
    assert_eq!(world.distance_walked_mu, GOLDEN_WORLD_WALKED_MU);
}

/// The whole stack (clock pacing, jump latching, autosave) with a chaotic
/// clock, so frame timing quirks are pinned down as well.
#[test]
fn golden_driver() {
    let mut storage = SimStorage::new(GOLDEN_SEED, Faults::default());
    let mut driver = Driver::boot(&mut storage, &mut SimEntropy(GOLDEN_SEED));
    let mut clock = SimClock::new(GOLDEN_SEED, true);
    let mut input = SimInput::new(GOLDEN_SEED);
    for _ in 0..GOLDEN_TICKS {
        driver.frame(&mut clock, &mut input, &mut storage);
    }
    let hash = driver.world().state_hash();
    println!("driver hash {hash:#018x}, tick {}", driver.world().tick);
    assert_eq!(hash, GOLDEN_DRIVER_HASH);
}

/// The script above, on vehicles: every 10 s on foot she summons the next
/// vehicle, and she presses "mount" now and then, so she rides, parks,
/// walks off and gets back on.
#[test]
fn golden_ride() {
    let vehicles: Vec<_> = ITEMS
        .iter()
        .filter(|item| item.kind == ItemKind::Vehicle)
        .map(|item| item.id)
        .collect();
    let mut world = World::new(GOLDEN_SEED);
    // Everything is hers, and the cat comes along for the ride.
    world.gear.owned = OWNED_ALL;
    world.gear.pet_happiness = [60; 3];
    world.gear.outfit = Some(id("vestido_gotico"));
    world
        .apply_gear(GearCommand::CallPet {
            item: id("gatinho"),
        })
        .expect("called");
    let mut prng = Prng::new(GOLDEN_SEED ^ 0x0b1c);
    let mut input = Input::IDLE;
    let (mut mounts, mut summons) = (0, 0);
    for tick in 0..GOLDEN_TICKS {
        if tick % 600 == 0 && !world.player.riding {
            let item = vehicles[summons % vehicles.len()];
            world
                .apply_gear(GearCommand::Summon { item })
                .expect("summoned");
            summons += 1;
        }
        if tick % 20 == 0 {
            input = Input::clamped(
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-20, 20),
                prng.chance(1, 4),
                prng.chance(1, 3),
            );
        }
        let events = world.tick(Input {
            jump: input.jump && tick % 20 == 0,
            mount: input.mount && tick % 20 == 0,
            ..input
        });
        mounts += u32::from(events.mounted);
    }
    println!(
        "ride hash {:#018x}, ridden {} mu, walked {} mu, {mounts} mounts, {summons} summons",
        world.state_hash(),
        world.distance_ridden_mu,
        world.distance_walked_mu,
    );
    assert!(mounts > 10 && summons > 3, "the script barely rode");
    assert_eq!(world.state_hash(), GOLDEN_RIDE_HASH);
    assert_eq!(world.distance_ridden_mu, GOLDEN_RIDE_RIDDEN_MU);
}

fn id(key: &str) -> ItemId {
    item_by_key(key).expect("in the catalog").id
}

/// The stick that walks her straight toward `target`, as a player would.
fn stick_toward(world: &World, target: Vec3) -> Input {
    let player = &world.player;
    let direction = toward(player.position, target);
    let right = player.forward.cross(player.position).normalize();
    let one = i64::from(babygame_core::constants::ONE);
    let axis = |v: i64| (v * 100 / one) as i32;
    Input::clamped(
        axis(direction.dot(right) / one),
        axis(-direction.dot(player.forward) / one),
        0,
        false,
        false,
    )
}

fn walk_to(world: &mut World, target: Vec3, close_mu: i64) {
    for _ in 0..TICKS_PER_SECOND * 120 {
        if surface_chord_mu(world.player.position, target) <= close_mu {
            return;
        }
        world.tick(stick_toward(world, target));
    }
    panic!("never got there");
}

/// A day in the village with every area open: she walks to each house
/// by way of the plaza, goes in, shops, decorates and changes clothes, and
/// the dog she buys follows her to the next house. Then she climbs the
/// mountain for the bunny, plants flowers with the hoe, and rides.
#[test]
fn golden_village() {
    let mut world = World::new(GOLDEN_SEED);
    world.quests.coins = 3_000;
    world.quests.stars_earned = 4 * STARS_PER_SECTION;
    let visits: [(HouseId, &[VillageCommand]); 5] = [
        (
            HouseId::Boutique,
            &[VillageCommand::Buy {
                item: id("vestido_gotico"),
            }],
        ),
        (
            HouseId::PetShop,
            &[
                VillageCommand::Buy {
                    item: id("cachorrinho"),
                },
                VillageCommand::Buy {
                    item: id("capinha_pet"),
                },
                VillageCommand::BuyTreats,
            ],
        ),
        (
            HouseId::Accessories,
            &[
                VillageCommand::Buy {
                    item: id("mochila_morcego"),
                },
                VillageCommand::Buy { item: HOE },
            ],
        ),
        (
            HouseId::Garage,
            &[
                VillageCommand::Buy {
                    item: id("patinete"),
                },
                VillageCommand::Paint {
                    item: id("patinete"),
                    paint: 4,
                },
                VillageCommand::Upgrade {
                    item: id("patinete"),
                },
            ],
        ),
        (
            HouseId::Home,
            &[
                VillageCommand::Buy {
                    item: id("sofa_coracao"),
                },
                VillageCommand::Buy {
                    item: id("plantinha"),
                },
                VillageCommand::Place {
                    item: id("sofa_coracao"),
                    slot: 1,
                },
                VillageCommand::Place {
                    item: id("plantinha"),
                    slot: 6,
                },
                VillageCommand::Rotate { slot: 6 },
            ],
        ),
    ];
    for (house, commands) in visits {
        walk_to(&mut world, Vec3::UP, 1_000);
        walk_to(&mut world, house.door(), i64::from(DOOR_RANGE_MU) / 2);
        world
            .apply_village(VillageCommand::Enter { house })
            .expect("entered");
        for &command in commands {
            world.apply_village(command).expect("applied");
        }
        for _ in 0..TICKS_PER_SECOND * 5 {
            world.tick(Input::IDLE);
        }
        if house == HouseId::Home {
            for key in ["vestido_gotico", "mochila_morcego"] {
                world
                    .apply_gear(GearCommand::Wear { item: id(key) })
                    .expect("worn");
            }
        }
        world.apply_village(VillageCommand::Leave).expect("left");
        if house == HouseId::PetShop {
            for command in [
                GearCommand::CallPet {
                    item: id("cachorrinho"),
                },
                GearCommand::Wear {
                    item: id("capinha_pet"),
                },
                GearCommand::Feed,
            ] {
                world.apply_gear(command).expect("applied");
            }
        }
    }
    // Up the mountain: the bunny is hers.
    walk_to(&mut world, land::mountain_summit(), 300);
    assert!(world.gear.owns(BUNNY));
    // Hoe in hand, three flowers in a row.
    world
        .apply_gear(GearCommand::Wear { item: HOE })
        .expect("in hand");
    for plot in 0..3 {
        walk_to(&mut world, land::garden_plot(plot), 200);
        world
            .apply_village(VillageCommand::Plant { plot: plot as u8 })
            .expect("planted");
    }
    // And a ride around the planet on the upgraded black scooter.
    world
        .apply_gear(GearCommand::Summon {
            item: id("patinete"),
        })
        .expect("summoned");
    world.tick(Input {
        mount: true,
        ..Input::IDLE
    });
    world = scripted_run(GOLDEN_SEED, TICKS_PER_SECOND * 60, world);
    println!(
        "village hash {:#018x}, tick {}, coins {}, ridden {} mu",
        world.state_hash(),
        world.tick,
        world.quests.coins,
        world.distance_ridden_mu,
    );
    assert_eq!(
        world.quests.coins,
        3_000 - 120 - 200 - 45 - 15 - 50 - 20 - 120 - 40 - 100 - 100 - 25
    );
    assert_eq!(world.garden.flowers_planted, 3);
    assert_eq!(world.state_hash(), GOLDEN_VILLAGE_HASH);
}

#[test]
fn same_seed_same_world_at_every_step() {
    let mut a = World::new(7);
    let mut b = World::new(7);
    for checkpoint in 0..50 {
        a = scripted_run(checkpoint, 500, a);
        b = scripted_run(checkpoint, 500, b);
        assert_eq!(
            a.state_hash(),
            b.state_hash(),
            "diverged at checkpoint {checkpoint}"
        );
    }
}

#[test]
fn different_seeds_differ() {
    let a = scripted_run(1, 1_000, World::new(1));
    let b = scripted_run(1, 1_000, World::new(2));
    assert_ne!(a.state_hash(), b.state_hash());
}

/// Quitting and reopening the game must not change the future.
#[test]
fn save_and_resume_is_seamless() {
    let half = GOLDEN_TICKS / 2;
    let continuous = scripted_run(9, GOLDEN_TICKS, World::new(9));

    let first_half = scripted_run(9, half, World::new(9));
    let bytes = babygame_core::save::encode(&first_half);
    let resumed = babygame_core::save::decode(&bytes).expect("valid save");
    let both_halves = scripted_run_from(9, half, GOLDEN_TICKS, resumed);
    assert_eq!(both_halves.state_hash(), continuous.state_hash());
}

/// Runs the input script up to `end`, applying only ticks from `start` on,
/// so a resumed world sees the same inputs as an uninterrupted one.
fn scripted_run_from(seed: u64, start: u32, end: u32, mut world: World) -> World {
    let mut prng = Prng::new(seed ^ 0x5eed);
    let mut input = Input::IDLE;
    for tick in 0..end {
        if tick % 20 == 0 {
            input = Input::clamped(
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-20, 20),
                prng.chance(1, 4),
                false,
            );
        }
        if tick >= start {
            world.tick(Input {
                jump: input.jump && tick % 20 == 0,
                ..input
            });
        }
    }
    world
}

/// The jet down the runway until it takes off, two minutes of a pilot
/// steering at random who asks to land now and then (and to fly on), and
/// then down for good.
#[test]
fn golden_flight() {
    use babygame_core::constants::RUNWAY_HALF_LENGTH_MU;
    use babygame_core::Flight;
    let mut world = World::new(GOLDEN_SEED);
    world.quests.stars_earned = 4 * STARS_PER_SECTION;
    world.gear.owned = OWNED_ALL;
    let start = land::runway_point(-12_000);
    let ahead = toward(start, land::SOUTH_POLE);
    let player = &mut world.player;
    (player.position, player.position_prev) = (start, start);
    (player.forward, player.forward_prev, player.facing) = (ahead, ahead, ahead);
    world
        .apply_gear(GearCommand::Summon {
            item: id("jatinho_gotico"),
        })
        .expect("summoned");
    const MOUNT: Input = Input {
        mount: true,
        ..Input::IDLE
    };
    assert!(world.tick(MOUNT).mounted);
    let end = land::runway_point(RUNWAY_HALF_LENGTH_MU);
    while !world.tick(stick_toward(&world, end)).took_off {
        assert!(
            world.tick < u64::from(TICKS_PER_SECOND) * 5,
            "never took off"
        );
    }
    let mut prng = Prng::new(GOLDEN_SEED ^ 0xa1e0);
    let mut input = Input::IDLE;
    let mut landings = 0;
    for tick in 0..TICKS_PER_SECOND * 120 {
        if tick % 30 == 0 {
            input = Input::clamped(
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-20, 20),
                false,
                prng.chance(1, 8),
            );
        }
        let events = world.tick(Input {
            mount: input.mount && tick % 30 == 0 && world.player.flight != Flight::Landed,
            ..input
        });
        landings += u32::from(events.landed);
    }
    if world.player.flight == Flight::Flying {
        world.tick(MOUNT);
    }
    while world.player.flight != Flight::Landed {
        world.tick(Input::IDLE);
    }
    println!(
        "flight hash {:#018x}, ridden {} mu, {landings} landings",
        world.state_hash(),
        world.distance_ridden_mu,
    );
    assert_eq!(world.player.flight, Flight::Landed);
    assert!(landings >= 1, "the pilot never came down on her own");
    assert_eq!(world.state_hash(), GOLDEN_FLIGHT_HASH);
}
