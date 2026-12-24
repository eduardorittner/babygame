//! Deterministic simulation testing: many seeds, each a full play-through
//! with a chaotic clock, a random player and storage that fails, tears and
//! rots. The properties below must hold for every seed.
//!
//! More seeds:   BABYGAME_SEEDS=10000 cargo test --release --test simulation
//! Replay one:   BABYGAME_SEED=1234 cargo test --test simulation

mod support;

use babygame_core::constants::{
    DOOR_RANGE_MU, GARDEN_PLOTS, HOME_SLOTS, ITEMS_COUNT, PAINTS_COUNT, PAINT_PRICE_COINS,
    QUESTS_MAX, TREATS_MAX, TREATS_PER_PACK, TREAT_PACK_PRICE_COINS,
};
use babygame_core::driver::BootOutcome;
use babygame_core::gear::{toward, BUNNY, HOE};
use babygame_core::land;
use babygame_core::village::HOUSE_IDS;
use babygame_core::world::surface_chord_mu;
use babygame_core::{
    Driver, GearCommand, GearError, GearOutcome, HouseId, Input, InputSource, ItemId, ItemKind,
    Prng, QuestCommand, QuestError, QuestId, QuestOutcome, QuestTitle, Stars, Vec3, VillageCommand,
    VillageError, VillageOutcome, World,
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
/// Village taps from wherever she is: mostly refused (she is outside, or
/// far from the door), which must change nothing.
const VILLAGE_COMMAND_ONE_IN_FRAMES: u32 = 60;
/// Now and then she sets off for a house, goes in and shops for a while.
const VISIT_ONE_IN_FRAMES: u32 = 300;
/// Gives up on a walk to a house after this many frames.
const VISIT_FRAMES_MAX: u32 = 4_000;
/// Taps inside a house before she leaves, at most.
const VISIT_TAPS_MAX: i32 = 12;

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
        let mut visit: Option<Visit> = None;
        for _ in 0..frames {
            // Each step may save; a later step's failed save must not
            // count the world it failed to write as saved.
            let before = *driver.world();
            let saves_before = driver.stats().saves_ok;
            match visit.as_mut() {
                Some(walk) if walk.taps_left.is_none() => {
                    let mut steer = Steer(walk.stick(driver.world()));
                    driver.frame(&mut clock, &mut steer, &mut storage);
                }
                _ => {
                    driver.frame(&mut clock, &mut input, &mut storage);
                }
            }
            check_frame(&before, &driver);
            note_save(&driver, saves_before, &mut saved_hash);
            if visit.is_none() && prng.chance(1, VISIT_ONE_IN_FRAMES) {
                visit = Some(Visit::new(&mut prng));
            }
            if let Some(walk) = visit.as_mut() {
                let command = walk.next(&mut prng, driver.world());
                if walk.done {
                    visit = None;
                }
                if let Some(command) = command {
                    let before = *driver.world();
                    let saves_before = driver.stats().saves_ok;
                    let result = driver.apply_village(command, &mut storage);
                    check_village_command(&before, driver.world(), command, result);
                    note_save(&driver, saves_before, &mut saved_hash);
                }
            }
            if prng.chance(1, VILLAGE_COMMAND_ONE_IN_FRAMES) {
                let before = *driver.world();
                let saves_before = driver.stats().saves_ok;
                let command = random_village_command(&mut prng);
                let result = driver.apply_village(command, &mut storage);
                check_village_command(&before, driver.world(), command, result);
                note_save(&driver, saves_before, &mut saved_hash);
            }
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
/// never touch the quests, coins, the house, the garden or what she has
/// and wears (but she may find the bunny), a parked vehicle stays where it
/// was parked, pets only get sadder (but a bunny found is happy), and she
/// never ends a tick inside a house's walls or in a closed area.
fn check_frame(before: &World, driver: &Driver) {
    let after = driver.world();
    assert!(after.tick >= before.tick);
    assert!(after.distance_walked_mu >= before.distance_walked_mu);
    assert!(after.distance_ridden_mu >= before.distance_ridden_mu);
    assert_eq!(after.quests, before.quests);
    assert_eq!((after.inside, after.home), (before.inside, before.home));
    assert_eq!(after.garden, before.garden);
    let (old, new) = (&before.gear, &after.gear);
    let found = !old.owns(BUNNY) && new.owns(BUNNY);
    if found {
        let summit = surface_chord_mu(after.player.position, land::mountain_summit());
        assert!(summit <= i64::from(babygame_core::constants::BUNNY_FIND_RANGE_MU));
    }
    let mut owned_before = old.owned;
    if found {
        owned_before |= 1 << (BUNNY.0 - 1);
    }
    assert_eq!(
        (owned_before, old.outfit, old.accessory, old.pet_accessory),
        (new.owned, new.outfit, new.accessory, new.pet_accessory)
    );
    assert_eq!(
        (old.treats, old.vehicle_custom),
        (new.treats, new.vehicle_custom)
    );
    assert_eq!(old.pet.map(|p| p.item), new.pet.map(|p| p.item));
    let bunny = BUNNY.pet_index().expect("a pet");
    for (index, (old, new)) in old.pet_happiness.iter().zip(new.pet_happiness).enumerate() {
        if found && index == bunny {
            continue;
        }
        assert!(new <= *old, "a pet got happier on its own");
    }
    assert!(land::is_open(
        after.player.position,
        after.sections_unlocked()
    ));
    // Up high in a plane she passes over the roofs.
    let low = after.player.altitude_mu < babygame_core::constants::HOUSE_ROOF_MU;
    if after.tick > before.tick && after.player.position != before.player.position && low {
        for house in HOUSE_IDS {
            let distance = surface_chord_mu(after.player.position, house.center());
            assert!(
                distance >= i64::from(babygame_core::constants::HOUSE_RADIUS_MU) - 10,
                "she walked into a house"
            );
        }
    }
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
    match below(prng, 14) {
        0..=3 => GearCommand::Wear { item },
        4..=5 => GearCommand::TakeOff { item },
        6..=8 => GearCommand::Summon { item },
        9 => GearCommand::PutAway,
        10..=11 => GearCommand::CallPet { item },
        12 => GearCommand::SendPetHome,
        _ => GearCommand::Feed,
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
    assert_eq!((after.inside, after.home), (before.inside, before.home));
    let kind = |item: ItemId| item.item().map(|item| item.kind);
    let outcome = match result {
        Err(error) => {
            assert_eq!(after, before, "a refused command changed the world");
            match (error, command) {
                (GearError::UnknownItem, _) => {}
                (GearError::NotOwned, _) => {}
                (GearError::WrongKind, GearCommand::Wear { item }) => assert!(matches!(
                    kind(item),
                    Some(ItemKind::Vehicle | ItemKind::Furniture | ItemKind::Pet)
                )),
                (GearError::WrongKind, GearCommand::CallPet { item }) => {
                    assert_ne!(kind(item), Some(ItemKind::Pet))
                }
                (GearError::NotAtHome, _) => assert_ne!(before.inside, Some(HouseId::Home)),
                (GearError::Indoors, _) => assert!(before.inside.is_some()),
                (GearError::NoPet, _) => assert!(before.gear.pet.is_none()),
                (GearError::NoTreats, GearCommand::Feed) => assert_eq!(before.gear.treats, 0),
                (GearError::PetFull, GearCommand::Feed) => {}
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
        (GearCommand::CallPet { item }, GearOutcome::PetCalled) => {
            assert_eq!(after.gear.pet.map(|p| p.item), Some(item))
        }
        (GearCommand::SendPetHome, GearOutcome::PetSentHome) => assert!(after.gear.pet.is_none()),
        (GearCommand::Feed, GearOutcome::Fed) => {
            assert_eq!(after.gear.treats + 1, before.gear.treats);
            let pet = before.gear.pet.expect("fed a pet").item;
            assert!(after.gear.happiness(pet) > before.gear.happiness(pet));
        }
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

/// An input source that holds one input: the steering of a visit.
struct Steer(Input);

impl InputSource for Steer {
    fn poll(&mut self) -> Input {
        self.0
    }
}

/// A trip to one house: walk to the plaza, then to the door, go in, tap
/// around, leave.
struct Visit {
    house: HouseId,
    reached_plaza: bool,
    frames_left: u32,
    /// `Some` once inside: taps before leaving.
    taps_left: Option<i32>,
    done: bool,
}

impl Visit {
    fn new(prng: &mut Prng) -> Visit {
        Visit {
            house: HOUSE_IDS[below(prng, HOUSE_IDS.len() as u32) as usize],
            reached_plaza: false,
            frames_left: VISIT_FRAMES_MAX,
            taps_left: None,
            done: false,
        }
    }

    /// The stick toward the plaza, then the door. Gets off a vehicle on
    /// the way: she can't ride in.
    fn stick(&mut self, world: &World) -> Input {
        let position = world.player.position;
        if surface_chord_mu(position, Vec3::UP) < 1_500 {
            self.reached_plaza = true;
        }
        let target = if self.reached_plaza {
            self.house.door()
        } else {
            Vec3::UP
        };
        if surface_chord_mu(position, target) < 300 {
            return Input::IDLE;
        }
        let direction = toward(position, target);
        let right = world.player.forward.cross(position).normalize();
        let one = i64::from(babygame_core::constants::ONE);
        let axis = |v: i64| (v * 100 / one) as i32;
        Input::clamped(
            axis(direction.dot(right) / one),
            axis(-direction.dot(world.player.forward) / one),
            0,
            false,
            world.player.riding && world.player.grounded,
        )
    }

    /// The village command to send after this frame, if any.
    fn next(&mut self, prng: &mut Prng, world: &World) -> Option<VillageCommand> {
        match self.taps_left {
            None => {
                self.frames_left -= 1;
                if self.frames_left == 0 || world.inside.is_some() {
                    self.done = true;
                    return None;
                }
                if world.door_in_reach() == Some(self.house)
                    && surface_chord_mu(world.player.position, self.house.door())
                        <= i64::from(DOOR_RANGE_MU)
                {
                    self.taps_left = Some(prng.range_inclusive(1, VISIT_TAPS_MAX));
                    return Some(VillageCommand::Enter { house: self.house });
                }
                None
            }
            Some(0) => {
                self.done = true;
                Some(VillageCommand::Leave)
            }
            Some(left) => {
                self.taps_left = Some(left - 1);
                if prng.chance(1, 2) {
                    return None;
                }
                Some(shop_command(prng, self.house))
            }
        }
    }
}

/// A tap that makes sense in `house`, most of the time.
fn shop_command(prng: &mut Prng, house: HouseId) -> VillageCommand {
    let sold: Vec<ItemId> = babygame_core::gear::ITEMS
        .iter()
        .filter(|item| house.sells(item))
        .map(|item| item.id)
        .collect();
    let item = if prng.chance(9, 10) {
        sold[below(prng, sold.len() as u32) as usize]
    } else {
        ItemId(below(prng, ITEMS_COUNT as u32 + 2) as u8)
    };
    let slot = below(prng, HOME_SLOTS as u32 + 1) as u8;
    match (house, below(prng, 4)) {
        (_, 0) => VillageCommand::Buy { item },
        (HouseId::PetShop, _) => VillageCommand::BuyTreats,
        (HouseId::Garage | HouseId::Hangar, 1) => VillageCommand::Upgrade { item },
        (HouseId::Garage | HouseId::Hangar, _) => VillageCommand::Paint {
            item,
            paint: below(prng, PAINTS_COUNT as u32 + 1) as u8,
        },
        (HouseId::Home, 1) => VillageCommand::Place { item, slot },
        (HouseId::Home, 2) => VillageCommand::Rotate { slot },
        (HouseId::Home, _) => VillageCommand::Remove { slot },
        (HouseId::Boutique | HouseId::Accessories, _) => VillageCommand::Buy { item },
    }
}

/// Any village command, wherever she is.
fn random_village_command(prng: &mut Prng) -> VillageCommand {
    let house = HOUSE_IDS[below(prng, HOUSE_IDS.len() as u32) as usize];
    let plot = below(prng, GARDEN_PLOTS as u32 + 1) as u8;
    match below(prng, 5) {
        0 => VillageCommand::Enter { house },
        1 => VillageCommand::Leave,
        2 => VillageCommand::Plant { plot },
        3 => VillageCommand::Dig { plot },
        _ => shop_command(prng, house),
    }
}

fn check_village_command(
    before: &World,
    after: &World,
    command: VillageCommand,
    result: Result<VillageOutcome, VillageError>,
) {
    assert!(after.check().is_ok());
    assert_eq!(after.player, before.player, "a shop moved her");
    assert_eq!(
        after.quests.quests().count(),
        before.quests.quests().count()
    );
    let price = |item: ItemId| item.item().map(|item| item.price_coins);
    let outcome = match result {
        Err(error) => {
            assert_eq!(after, before, "a refused command changed the world");
            match (error, command) {
                (VillageError::Outside, _) => assert!(before.inside.is_none()),
                (VillageError::AlreadyInside, _) => assert!(before.inside.is_some()),
                (VillageError::TooFar, VillageCommand::Enter { house }) => assert!(
                    surface_chord_mu(before.player.position, house.door())
                        > i64::from(DOOR_RANGE_MU)
                ),
                (
                    VillageError::TooFar,
                    VillageCommand::Plant { plot } | VillageCommand::Dig { plot },
                ) => assert_ne!(
                    land::plot_near(before.player.position),
                    Some(usize::from(plot))
                ),
                (VillageError::NoHoe, _) => assert_ne!(before.gear.accessory, Some(HOE)),
                (VillageError::PlotTaken, VillageCommand::Plant { plot }) => {
                    assert!(before.garden.plots[usize::from(plot)].is_some())
                }
                (VillageError::Riding, _) => assert!(before.player.riding),
                (VillageError::InTheAir, _) => assert!(!before.player.grounded),
                (VillageError::AlreadyOwned, VillageCommand::Buy { item }) => {
                    assert!(before.gear.owns(item))
                }
                (VillageError::NotEnoughCoins, VillageCommand::Buy { item }) => {
                    assert!(before.quests.coins < price(item).expect("exists"))
                }
                (VillageError::NotEnoughCoins, VillageCommand::BuyTreats) => {
                    assert!(before.quests.coins < TREAT_PACK_PRICE_COINS)
                }
                (VillageError::NotEnoughCoins, VillageCommand::Paint { .. }) => {
                    assert!(before.quests.coins < PAINT_PRICE_COINS)
                }
                (VillageError::TreatsFull, _) => {
                    assert!(before.gear.treats > TREATS_MAX - TREATS_PER_PACK)
                }
                (VillageError::EmptySlot, _) => {}
                (
                    VillageError::UnknownItem
                    | VillageError::WrongHouse
                    | VillageError::NotOwned
                    | VillageError::NotEnoughCoins
                    | VillageError::UnknownPaint
                    | VillageError::SamePaint
                    | VillageError::FullyUpgraded
                    | VillageError::UnknownSlot,
                    _,
                ) => {}
                other => panic!("unexpected refusal: {other:?}"),
            }
            return;
        }
        Ok(outcome) => outcome,
    };
    let spent = before.quests.coins - after.quests.coins;
    match (command, outcome) {
        (VillageCommand::Enter { house }, VillageOutcome::Entered) => {
            assert_eq!(after.inside, Some(house))
        }
        (VillageCommand::Leave, VillageOutcome::Left) => assert_eq!(after.inside, None),
        (VillageCommand::Buy { item }, VillageOutcome::Bought { price_coins }) => {
            assert!(!before.gear.owns(item) && after.gear.owns(item));
            assert_eq!(Some(price_coins), price(item));
            assert_eq!(spent, price_coins);
            assert!(after
                .inside
                .expect("inside")
                .sells(item.item().expect("exists")));
        }
        (VillageCommand::BuyTreats, VillageOutcome::Bought { price_coins }) => {
            assert_eq!(after.gear.treats, before.gear.treats + TREATS_PER_PACK);
            assert_eq!(spent, price_coins);
        }
        (VillageCommand::Paint { item, paint }, VillageOutcome::Painted { price_coins }) => {
            assert_eq!(after.gear.custom(item).paint, paint);
            assert_eq!(spent, price_coins);
        }
        (VillageCommand::Upgrade { item }, VillageOutcome::Upgraded { price_coins }) => {
            assert_eq!(
                after.gear.custom(item).level,
                before.gear.custom(item).level + 1
            );
            assert_eq!(spent, price_coins);
        }
        (VillageCommand::Place { item, slot }, VillageOutcome::Placed) => {
            assert_eq!(after.home.slot_of(item), Some(usize::from(slot)));
            assert_eq!(spent, 0);
        }
        (VillageCommand::Remove { slot }, VillageOutcome::Removed) => {
            assert!(after.home.slots[usize::from(slot)].is_none());
        }
        (VillageCommand::Rotate { slot }, VillageOutcome::Rotated) => {
            let turns =
                |world: &World| world.home.slots[usize::from(slot)].expect("there").rotation;
            assert_eq!(turns(after), (turns(before) + 1) % 4);
        }
        (VillageCommand::Plant { plot }, VillageOutcome::Planted { flower }) => {
            let planted = after.garden.plots[usize::from(plot)].expect("planted");
            assert_eq!((planted.flower, planted.planted_tick), (flower, after.tick));
            assert_eq!(before.gear.accessory, Some(HOE));
        }
        (VillageCommand::Dig { plot }, VillageOutcome::Dug) => {
            assert!(before.garden.plots[usize::from(plot)].is_some());
            assert!(after.garden.plots[usize::from(plot)].is_none());
        }
        mismatch => panic!("outcome does not match its command: {mismatch:?}"),
    }
}

/// How much of the village the simulation reached, so a change that makes
/// the visits silently fail shows up.
#[test]
fn visits_reach_every_shop() {
    let mut entered = [false; babygame_core::constants::HOUSES_COUNT];
    let mut bought = 0;
    for seed in 1..=16u64 {
        let mut prng = Prng::new(seed);
        let mut world = World::new(seed);
        world.quests.coins = 10_000;
        // Every area open, so every shop can be reached.
        world.quests.stars_earned = 40;
        for house in HOUSE_IDS {
            let mut visit = Visit {
                house,
                ..Visit::new(&mut prng)
            };
            for _ in 0..VISIT_FRAMES_MAX * 2 {
                if visit.done {
                    break;
                }
                if visit.taps_left.is_none() {
                    world.tick(visit.stick(&world));
                }
                if let Some(command) = visit.next(&mut prng, &world) {
                    if let (Ok(VillageOutcome::Entered), Some(index)) = (
                        world.apply_village(command),
                        HOUSE_IDS.iter().position(|h| *h == house),
                    ) {
                        entered[index] = true;
                    }
                }
            }
            bought = world.gear.owned.count_ones();
        }
    }
    assert!(entered.iter().all(|&e| e), "some house was never entered");
    assert!(bought > 0, "nothing was ever bought");
}

/// Flights: a plane on the runway, full stick until it takes off, then a
/// random pilot who also asks to land and to fly on. Every tick keeps the
/// world valid (`tick` asserts it), and every few the save round-trips.
#[test]
fn random_flights_stay_valid() {
    use babygame_core::constants::{RUNWAY_HALF_LENGTH_MU, TICKS_PER_SECOND};
    use babygame_core::Flight;
    let seeds = env_u32("BABYGAME_SEEDS", 64).min(64);
    let planes = ["aviaozinho_rosa", "biplano_lilas", "jatinho_gotico"];
    let (mut flights, mut landings) = (0, 0);
    for seed in 1..=u64::from(seeds) {
        let _guard = SeedGuard(seed);
        let mut prng = Prng::new(seed);
        let mut input = SimInput::new(prng.next_u64());
        let mut world = World::new(seed);
        world.quests.stars_earned = 40;
        world.gear.owned = babygame_core::gear::OWNED_ALL;
        let start = land::runway_point(-12_000);
        let ahead = toward(start, land::SOUTH_POLE);
        let player = &mut world.player;
        (player.position, player.position_prev) = (start, start);
        (player.forward, player.forward_prev, player.facing) = (ahead, ahead, ahead);
        let plane = babygame_core::gear::item_by_key(planes[seed as usize % planes.len()])
            .expect("a plane")
            .id;
        world
            .apply_gear(GearCommand::Summon { item: plane })
            .expect("summoned");
        assert!(
            world
                .tick(Input {
                    mount: true,
                    ..Input::IDLE
                })
                .mounted
        );
        let end = land::runway_point(RUNWAY_HALF_LENGTH_MU);
        let mut up = false;
        for _ in 0..TICKS_PER_SECOND * 5 {
            let p = world.player.position;
            let direction = toward(p, end);
            let right = world.player.forward.cross(p).normalize();
            let one = i64::from(babygame_core::constants::ONE);
            let axis = |v: i64| (v * 100 / one) as i32;
            let stick = Input::clamped(
                axis(direction.dot(right) / one),
                axis(-direction.dot(world.player.forward) / one),
                0,
                false,
                false,
            );
            if world.tick(stick).took_off {
                up = true;
                break;
            }
        }
        assert!(up, "never took off");
        flights += 1;
        for frame in 0..TICKS_PER_SECOND * 40 {
            let mut stick = input.poll();
            // The pilot asks to land (or fly on) now and then.
            stick.mount = prng.chance(1, 240);
            let before = world;
            let events = world.tick(stick);
            landings += u32::from(events.landed && before.player.flight == Flight::Landing);
            if world.player.altitude_mu < babygame_core::constants::HOUSE_ROOF_MU {
                for house in HOUSE_IDS {
                    let distance = surface_chord_mu(world.player.position, house.center());
                    assert!(
                        distance >= i64::from(babygame_core::constants::HOUSE_RADIUS_MU) - 10,
                        "low inside a house's walls: {distance} at {}",
                        world.player.altitude_mu
                    );
                }
            }
            if frame % 97 == 0 {
                let decoded = babygame_core::save::decode(&babygame_core::save::encode(&world))
                    .expect("a flight saves");
                assert_eq!(decoded.state_hash(), world.state_hash());
                assert_eq!(decoded.player.flight, world.player.flight);
            }
        }
    }
    assert_eq!(flights, seeds);
    assert!(landings > 0, "nobody ever landed");
}
