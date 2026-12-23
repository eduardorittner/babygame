//! Deterministic simulation testing: many seeds, each a full play-through
//! with a chaotic clock, a random player and storage that fails, tears and
//! rots. The properties below must hold for every seed.
//!
//! More seeds:   BABYGAME_SEEDS=10000 cargo test --release --test simulation
//! Replay one:   BABYGAME_SEED=1234 cargo test --test simulation

mod support;

use babygame_core::constants::{ITEMS_COUNT, QUESTS_MAX};
use babygame_core::driver::BootOutcome;
use babygame_core::{
    Driver, GearCommand, GearError, GearOutcome, ItemId, ItemKind, Prng, QuestCommand, QuestError,
    QuestId, QuestOutcome, QuestTitle, Stars, World,
};
use support::{
    env_u32, seed_from_env, Faults, SeedGuard, SimClock, SimEntropy, SimInput, SimStorage,
};

const SESSIONS_PER_SEED: u32 = 6;
const FRAMES_PER_SESSION_MAX: i32 = 3_000;
/// About one menu action every second of play: far more than a person
/// would, so the quest log fills up, empties, and hits its limit.
const QUEST_COMMAND_ONE_IN_FRAMES: u32 = 40;
/// Inventory taps: often enough that vehicles come and go all the time.
const GEAR_COMMAND_ONE_IN_FRAMES: u32 = 50;

#[test]
fn simulate_many_seeds() {
    let seed_first = seed_from_env(1);
    let seed_count = match std::env::var("BABYGAME_SEED") {
        Ok(_) => 1,
        Err(_) => env_u32("BABYGAME_SEEDS", 64),
    };
    for seed in seed_first..seed_first + u64::from(seed_count) {
        simulate(seed);
    }
}

fn simulate(seed: u64) {
    let _guard = SeedGuard(seed);
    let mut prng = Prng::new(seed);
    let faults = Faults {
        read_fails_one_in: 8,
        write_fails_one_in: 6,
        write_torn_one_in: 10,
        bit_rot_one_in: 4_000,
    };
    let mut storage = SimStorage::new(prng.next_u64(), faults);
    let mut clock = SimClock::new(prng.next_u64(), true);
    let mut input = SimInput::new(prng.next_u64());
    // Hash of the world as of the last save that storage accepted.
    let mut saved_hash: Option<u64> = None;

    for _session in 0..SESSIONS_PER_SEED {
        let mut driver = Driver::boot(&mut storage, &mut SimEntropy(prng.next_u64()));
        check_boot(&driver, &storage, saved_hash);
        let frames = prng.range_inclusive(1, FRAMES_PER_SESSION_MAX);
        for _ in 0..frames {
            // Each step may save; a later step's failed save must not
            // count the world it failed to write as saved.
            let before = *driver.world();
            let saves_before = driver.stats().saves_ok;
            driver.frame(&mut clock, &mut input, &mut storage);
            check_frame(&before, &driver);
            note_save(&driver, saves_before, &mut saved_hash);
            if prng.chance(1, QUEST_COMMAND_ONE_IN_FRAMES) {
                let before = *driver.world();
                let saves_before = driver.stats().saves_ok;
                let command = random_quest_command(&mut prng, &before);
                let result = driver.apply(command, &mut storage);
                check_quest_command(&before, &driver, command, result);
                note_save(&driver, saves_before, &mut saved_hash);
            }
            if prng.chance(1, GEAR_COMMAND_ONE_IN_FRAMES) {
                let before = *driver.world();
                let saves_before = driver.stats().saves_ok;
                let command = random_gear_command(&mut prng);
                let result = driver.apply_gear(command, &mut storage);
                check_gear_command(&before, driver.world(), command, result);
                note_save(&driver, saves_before, &mut saved_hash);
            }
            storage.age();
        }
        // Half the time the app is closed cleanly with a final save,
        // half the time it is killed (iOS does this to background tabs).
        if prng.chance(1, 2) {
            let saves_before = driver.stats().saves_ok;
            driver.save(&mut storage);
            if driver.stats().saves_ok > saves_before {
                saved_hash = Some(driver.world().state_hash());
            }
        }
    }
}

/// Records the world as saved if storage accepted a write since
/// `saves_before`.
fn note_save(driver: &Driver, saves_before: u32, saved_hash: &mut Option<u64>) {
    if driver.stats().saves_ok > saves_before {
        *saved_hash = Some(driver.world().state_hash());
    }
}

/// The world never goes back in time, the distances never drop, ticks
/// never touch the quests or what she wears, and a parked vehicle stays
/// where it was parked.
fn check_frame(before: &World, driver: &Driver) {
    let after = driver.world();
    assert!(after.tick >= before.tick);
    assert!(after.distance_walked_mu >= before.distance_walked_mu);
    assert!(after.distance_ridden_mu >= before.distance_ridden_mu);
    assert_eq!(after.quests, before.quests);
    let (old, new) = (&before.gear, &after.gear);
    assert_eq!(
        (old.owned, old.outfit, old.accessory),
        (new.owned, new.outfit, new.accessory)
    );
    assert_eq!(
        old.vehicle.map(|v| v.item),
        new.vehicle.map(|v| v.item),
        "a tick swapped the vehicle"
    );
    if !before.player.riding && !after.player.riding {
        assert_eq!(old.vehicle, new.vehicle, "a parked vehicle moved");
    }
    if !after.player.riding {
        assert_eq!(after.distance_ridden_mu, before.distance_ridden_mu);
    }
    assert!(after.check().is_ok());
}

/// Any item id, including ones past the catalog, with any command.
fn random_gear_command(prng: &mut Prng) -> GearCommand {
    let item = ItemId(below(prng, ITEMS_COUNT as u32 + 2) as u8);
    match below(prng, 10) {
        0..=3 => GearCommand::Wear { item },
        4..=5 => GearCommand::TakeOff { item },
        6..=8 => GearCommand::Summon { item },
        _ => GearCommand::PutAway,
    }
}

fn check_gear_command(
    before: &World,
    after: &World,
    command: GearCommand,
    result: Result<GearOutcome, GearError>,
) {
    assert!(after.check().is_ok());
    assert_eq!(after.player, before.player, "the inventory moved her");
    assert_eq!(after.quests, before.quests);
    let kind = |item: ItemId| item.item().map(|item| item.kind);
    let outcome = match result {
        Err(error) => {
            assert_eq!(after, before, "a refused command changed the world");
            match (error, command) {
                (GearError::UnknownItem, _) => {}
                (GearError::WrongKind, GearCommand::Wear { item }) => {
                    assert_eq!(kind(item), Some(ItemKind::Vehicle))
                }
                (GearError::WrongKind, GearCommand::Summon { item }) => {
                    assert_ne!(kind(item), Some(ItemKind::Vehicle))
                }
                (GearError::NotWorn, GearCommand::TakeOff { item }) => {
                    assert!(!before.gear.is_worn(item))
                }
                (GearError::Riding, _) => assert!(before.player.riding),
                (GearError::NoVehicle, GearCommand::PutAway) => {
                    assert!(before.gear.vehicle.is_none())
                }
                other => panic!("unexpected refusal: {other:?}"),
            }
            return;
        }
        Ok(outcome) => outcome,
    };
    match (command, outcome) {
        (GearCommand::Wear { item }, GearOutcome::Worn) => assert!(after.gear.is_worn(item)),
        (GearCommand::TakeOff { item }, GearOutcome::TakenOff) => {
            assert!(before.gear.is_worn(item) && !after.gear.is_worn(item))
        }
        (GearCommand::Summon { item }, GearOutcome::Summoned) => {
            assert_eq!(after.gear.vehicle.map(|v| v.item), Some(item));
            // Parked inside mount range: she can hop right on.
            assert!(after.can_mount() || !after.player.grounded);
        }
        (GearCommand::PutAway, GearOutcome::PutAway) => assert!(after.gear.vehicle.is_none()),
        mismatch => panic!("outcome does not match its command: {mismatch:?}"),
    }
}

const TITLES: [&str; 6] = [
    "lavar a louça",
    "take out the trash",
    "laundry 🧺",
    "water the plants",
    "  call grandma  ",
    "x",
];

/// A number in 0..n.
fn below(prng: &mut Prng, n: u32) -> u32 {
    assert!(n > 0 && n <= i32::MAX as u32);
    prng.range_inclusive(0, n as i32 - 1) as u32
}

/// Mostly sensible commands, plus the stale ones a slow or double-tapped
/// menu sends: ids that were completed or deleted, or never existed.
fn random_quest_command(prng: &mut Prng, world: &World) -> QuestCommand {
    let title = QuestTitle::new(TITLES[below(prng, TITLES.len() as u32) as usize]).expect("valid");
    let stars = Stars::new(prng.range_inclusive(1, 3) as u8).expect("valid");
    let open: Vec<QuestId> = world.quests.quests().map(|quest| quest.id).collect();
    let id = if !open.is_empty() && prng.chance(4, 5) {
        open[below(prng, open.len() as u32) as usize]
    } else {
        QuestId(below(prng, world.quests.next_id + 2))
    };
    match below(prng, 10) {
        0..=4 => QuestCommand::Add { title, stars },
        5..=6 => QuestCommand::Complete { id },
        7..=8 => QuestCommand::Edit { id, title, stars },
        _ => QuestCommand::Delete { id },
    }
}

fn check_quest_command(
    before: &World,
    driver: &Driver,
    command: QuestCommand,
    result: Result<QuestOutcome, QuestError>,
) {
    let (old, new) = (&before.quests, &driver.world().quests);
    assert!(new.coins >= old.coins);
    assert!(new.len() <= QUESTS_MAX);
    let outcome = match result {
        Err(error) => {
            assert_eq!(
                driver.world(),
                before,
                "a refused command changed the world"
            );
            match error {
                QuestError::Full => assert_eq!(old.len(), QUESTS_MAX),
                QuestError::UnknownQuest => {}
                other => panic!("validated input refused: {other:?}"),
            }
            return;
        }
        Ok(outcome) => outcome,
    };
    match (command, outcome) {
        (QuestCommand::Add { title, stars }, QuestOutcome::Added { id }) => {
            assert_eq!(new.len(), old.len() + 1);
            assert!(old.get(id).is_none(), "an id was reused");
            let quest = new.get(id).expect("added");
            assert_eq!((quest.title, quest.stars), (title, stars));
        }
        (QuestCommand::Complete { id }, QuestOutcome::Completed { reward_coins }) => {
            let quest = old.get(id).expect("completed an open quest");
            assert_eq!(reward_coins, quest.stars.reward_coins());
            assert_eq!(new.coins, old.coins + reward_coins);
            assert_eq!(new.quests_completed, old.quests_completed + 1);
            assert!(new.get(id).is_none());
        }
        (QuestCommand::Edit { id, title, stars }, QuestOutcome::Edited) => {
            let quest = new.get(id).expect("edited an open quest");
            assert_eq!((quest.title, quest.stars), (title, stars));
            assert_eq!(new.len(), old.len());
        }
        (QuestCommand::Delete { id }, QuestOutcome::Deleted) => {
            assert!(old.get(id).is_some() && new.get(id).is_none());
            assert_eq!(new.coins, old.coins);
        }
        mismatch => panic!("outcome does not match its command: {mismatch:?}"),
    }
}

/// Loading restores exactly the last accepted save, unless storage was
/// damaged since, in which case the damage is detected, never loaded.
fn check_boot(driver: &Driver, storage: &SimStorage, saved_hash: Option<u64>) {
    match driver.boot_outcome() {
        BootOutcome::Loaded => {
            assert!(!storage.damaged, "loaded a damaged save");
            assert_eq!(Some(driver.world().state_hash()), saved_hash);
        }
        BootOutcome::NewGame => assert!(storage.stored.is_empty()),
        BootOutcome::SaveRejected(_) => assert!(storage.damaged, "rejected a good save"),
        BootOutcome::StorageFailed => {}
    }
}
