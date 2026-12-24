//! Items: outfits, accessories, vehicles, furniture, pets and pet
//! accessories. The catalog is fixed in code; what the player owns, wears
//! and has out on the planet is part of the `World` and of the save.
//!
//! Items are bought with coins in the village's shops (see `village.rs`),
//! except the bunny, found on the mountain (see `land.rs`). Planes are
//! vehicles that fly: they take off from the runway (see `World::tick`).
//! Outfits and accessories only change how she looks, so the core only
//! keeps which one is on. Vehicles change the rules: each one has its own
//! top speed, acceleration and steering, and riding one replaces walking
//! (see `World::tick`). Upgrades at the garage make a vehicle faster; paint
//! only changes its color. A pet, once called out, follows her around, and
//! gets hungry: treats make it happy again.

use crate::constants::*;
use crate::fixed::{normalize_wide, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Outfit,
    Accessory,
    Vehicle,
    Furniture,
    Pet,
    PetAccessory,
}

/// How a vehicle rides, before upgrades. Speeds in milliunits per tick,
/// steering in hundredths of a radian per tick (approximately, as for the
/// camera).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleStats {
    pub speed_max_mu_per_tick: i32,
    /// Speed gained per tick with the stick held all the way.
    pub acceleration_mu_per_tick: i32,
    pub steer_units_per_tick: i32,
    /// Bicycles and scooters can hop over a bump; the car stays down.
    pub can_hop: bool,
    /// Planes take off from the runway (see `World::tick`).
    pub flies: bool,
}

impl VehicleStats {
    /// The stats after `level` upgrades at the garage: each one adds
    /// `VEHICLE_UPGRADE_SPEED_PERCENT` to the top speed and a little
    /// acceleration.
    pub fn upgraded(self, level: u8) -> VehicleStats {
        assert!(level <= VEHICLE_LEVEL_MAX);
        let percent = 100 + VEHICLE_UPGRADE_SPEED_PERCENT * i32::from(level);
        let stats = VehicleStats {
            speed_max_mu_per_tick: self.speed_max_mu_per_tick * percent / 100,
            acceleration_mu_per_tick: self.acceleration_mu_per_tick + i32::from(level),
            ..self
        };
        assert!(stats.speed_max_mu_per_tick <= VEHICLE_SPEED_MAX_MU_PER_TICK);
        stats
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    /// Stable name the shell uses to find the item's model and text.
    pub key: &'static str,
    /// What it costs in its shop; 0 for what is found, not sold.
    pub price_coins: u64,
    /// `Some` exactly for vehicles.
    pub vehicle: Option<VehicleStats>,
}

const fn item(id: u8, kind: ItemKind, key: &'static str, price_coins: u64) -> Item {
    Item {
        id: ItemId(id),
        kind,
        key,
        price_coins,
        vehicle: None,
    }
}

const fn vehicle(id: u8, key: &'static str, price_coins: u64, stats: VehicleStats) -> Item {
    Item {
        id: ItemId(id),
        kind: ItemKind::Vehicle,
        key,
        price_coins,
        vehicle: Some(stats),
    }
}

use ItemKind::{Accessory, Furniture, Outfit, Pet as PetKind, PetAccessory};

/// Every item in the game. Ids are stored in saves: never renumber one,
/// only add new ones at the end. Prices are in coins (bunnies): a quest
/// pays 10, 25 or 50.
pub const ITEMS: [Item; ITEMS_COUNT] = [
    // Outfits: pink and girly, dark zen, and black-and-pink metal goth.
    item(1, Outfit, "vestido_morango", 60),
    item(2, Outfit, "tutu_bailarina", 60),
    item(3, Outfit, "quimono_zen", 80),
    item(4, Outfit, "tunica_lua", 80),
    item(5, Outfit, "jaqueta_rock", 120),
    item(6, Outfit, "vestido_gotico", 120),
    // Accessories.
    item(7, Accessory, "bolsa_coracao", 30),
    item(8, Accessory, "pelucia_coelhinha", 40),
    item(9, Accessory, "mochila_morcego", 50),
    item(10, Accessory, "oculos_coracao", 40),
    item(11, Accessory, "sombrinha_renda", 60),
    // Vehicles: 9, 7 and 12 m/s against 4 m/s on foot.
    vehicle(
        12,
        "bicicleta",
        150,
        VehicleStats {
            speed_max_mu_per_tick: 150,
            acceleration_mu_per_tick: 4,
            steer_units_per_tick: 7,
            can_hop: true,
            flies: false,
        },
    ),
    vehicle(
        13,
        "patinete",
        120,
        VehicleStats {
            speed_max_mu_per_tick: 117,
            acceleration_mu_per_tick: 5,
            steer_units_per_tick: 9,
            can_hop: true,
            flies: false,
        },
    ),
    vehicle(
        14,
        "carrinho_rosa",
        400,
        VehicleStats {
            speed_max_mu_per_tick: 200,
            acceleration_mu_per_tick: 3,
            steer_units_per_tick: 5,
            can_hop: false,
            flies: false,
        },
    ),
    // Furniture for her house.
    item(15, Furniture, "cama_nuvem", 80),
    item(16, Furniture, "sofa_coracao", 100),
    item(17, Furniture, "mesinha_cha", 40),
    item(18, Furniture, "luminaria_lua", 30),
    item(19, Furniture, "plantinha", 25),
    item(20, Furniture, "tapete_redondo", 35),
    item(21, Furniture, "estante_livros", 70),
    item(22, Furniture, "penteadeira", 90),
    // Pets.
    item(23, PetKind, "gatinho", 200),
    item(24, PetKind, "cachorrinho", 200),
    // Not sold: she finds it on top of the mountain (`land.rs`).
    item(25, PetKind, "coelhinho", 0),
    // Pet accessories.
    item(26, PetAccessory, "coleira_coracao", 30),
    item(27, PetAccessory, "lacinho_pet", 25),
    item(28, PetAccessory, "capinha_pet", 45),
    item(29, PetAccessory, "chapeuzinho_pet", 35),
    // Held like an accessory; with it in hand she gardens.
    item(30, Accessory, "enxada", 20),
    // Planes, sold at the hangar in area 5: they drive like a car on the
    // ground and take off from the runway.
    vehicle(31, "aviaozinho_rosa", 300, plane(170, 3, 5)),
    vehicle(32, "biplano_lilas", 450, plane(185, 3, 6)),
    vehicle(33, "jatinho_gotico", 650, plane(200, 4, 4)),
];

const fn plane(
    speed_max_mu_per_tick: i32,
    acceleration_mu_per_tick: i32,
    steer: i32,
) -> VehicleStats {
    VehicleStats {
        speed_max_mu_per_tick,
        acceleration_mu_per_tick,
        steer_units_per_tick: steer,
        can_hop: false,
        flies: true,
    }
}

/// The bunny on the mountain.
pub const BUNNY: ItemId = ItemId(25);
/// The hoe, for the garden.
pub const HOE: ItemId = ItemId(30);

/// Vehicle colors at the garage. 0 is the vehicle's own color; the shell
/// draws the others by swapping its main color.
pub const PAINTS: [&str; PAINTS_COUNT] = [
    "original",
    "rosa_choque",
    "lilas",
    "menta",
    "preto",
    "azul_bebe",
];

impl ItemId {
    pub fn item(self) -> Option<&'static Item> {
        ITEMS.get(usize::from(self.0).checked_sub(1)?)
    }

    fn bit(self) -> u64 {
        assert!(self.item().is_some());
        1 << (self.0 - 1)
    }

    /// The position of this vehicle among the vehicles in `ITEMS`.
    pub fn vehicle_index(self) -> Option<usize> {
        index_among(self, ItemKind::Vehicle)
    }

    /// The position of this pet among the pets in `ITEMS`.
    pub fn pet_index(self) -> Option<usize> {
        index_among(self, ItemKind::Pet)
    }

    #[cfg(test)]
    pub fn bit_for_tests(self) -> u64 {
        self.bit()
    }
}

fn index_among(id: ItemId, kind: ItemKind) -> Option<usize> {
    if id.item()?.kind != kind {
        return None;
    }
    ITEMS
        .iter()
        .filter(|item| item.kind == kind)
        .position(|item| item.id == id)
}

pub fn item_by_key(key: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.key == key)
}

/// A vehicle out on the planet: parked, or under her while she rides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vehicle {
    pub item: ItemId,
    /// Unit vector from the planet's center, like the player's position.
    pub position: Vec3,
    /// Unit vector along the surface: where its front points.
    pub heading: Vec3,
}

/// A pet out on the planet, following her.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pet {
    pub item: ItemId,
    pub position: Vec3,
    /// Where it walks (or last walked), along the surface.
    pub heading: Vec3,
}

/// What the garage did to one vehicle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehicleCustom {
    /// Index into `PAINTS`.
    pub paint: u8,
    /// Upgrades bought, 0 ..= `VEHICLE_LEVEL_MAX`.
    pub level: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gear {
    /// Bit `id - 1` is set for each item she has.
    pub owned: u64,
    pub outfit: Option<ItemId>,
    pub accessory: Option<ItemId>,
    /// The one vehicle out of the bag, if any.
    pub vehicle: Option<Vehicle>,
    /// Paint and upgrades, by `ItemId::vehicle_index`.
    pub vehicle_custom: [VehicleCustom; VEHICLES_COUNT],
    /// The one pet out of the house, if any.
    pub pet: Option<Pet>,
    /// What her pets wear (they share it).
    pub pet_accessory: Option<ItemId>,
    /// 0 ..= `PET_HAPPINESS_MAX`, by `ItemId::pet_index`.
    pub pet_happiness: [u8; PETS_COUNT],
    pub treats: u8,
}

/// Every item that exists.
pub const OWNED_ALL: u64 = (1 << ITEMS_COUNT) - 1;
/// The 14 items of the first version, when they were all free: what an
/// old save from before shops is given.
pub const OWNED_BEFORE_SHOPS: u64 = (1 << 14) - 1;

impl Gear {
    /// A new game: nothing yet. Quests pay the coins to buy things.
    pub fn new() -> Gear {
        Gear {
            owned: 0,
            outfit: None,
            accessory: None,
            vehicle: None,
            vehicle_custom: [VehicleCustom::default(); VEHICLES_COUNT],
            pet: None,
            pet_accessory: None,
            pet_happiness: [0; PETS_COUNT],
            treats: 0,
        }
    }

    /// What a save from before shops loads with: the first 14 items.
    pub fn before_shops() -> Gear {
        Gear {
            owned: OWNED_BEFORE_SHOPS,
            ..Gear::new()
        }
    }

    pub fn owns(&self, id: ItemId) -> bool {
        id.item().is_some() && self.owned & id.bit() != 0
    }

    /// Marks an item as hers. Only the shops, and finding the bunny, call
    /// this.
    pub fn give(&mut self, id: ItemId) {
        assert!(!self.owns(id));
        self.owned |= id.bit();
    }

    pub fn is_worn(&self, id: ItemId) -> bool {
        self.outfit == Some(id) || self.accessory == Some(id) || self.pet_accessory == Some(id)
    }

    pub fn custom(&self, vehicle: ItemId) -> VehicleCustom {
        self.vehicle_custom[vehicle.vehicle_index().expect("a vehicle")]
    }

    /// How a vehicle rides now, with its upgrades.
    pub fn stats(&self, vehicle: ItemId) -> VehicleStats {
        let base = vehicle
            .item()
            .and_then(|item| item.vehicle)
            .expect("a vehicle's item is a vehicle");
        base.upgraded(self.custom(vehicle).level)
    }

    pub fn happiness(&self, pet: ItemId) -> u8 {
        self.pet_happiness[pet.pet_index().expect("a pet")]
    }

    /// Checks everything that does not depend on the player.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.owned & !OWNED_ALL != 0 {
            return Err("owns an item that does not exist");
        }
        let slots = [
            (self.outfit, ItemKind::Outfit),
            (self.accessory, ItemKind::Accessory),
            (self.vehicle.map(|v| v.item), ItemKind::Vehicle),
            (self.pet.map(|p| p.item), ItemKind::Pet),
            (self.pet_accessory, ItemKind::PetAccessory),
        ];
        for (slot, kind) in slots {
            let Some(id) = slot else { continue };
            match id.item() {
                None => return Err("an item that does not exist is in use"),
                Some(item) if item.kind != kind => return Err("an item is in the wrong slot"),
                Some(_) if !self.owns(id) => return Err("an item in use is not owned"),
                Some(_) => {}
            }
        }
        if let Some(vehicle) = self.vehicle {
            if !vehicle.position.is_unit() {
                return Err("vehicle is not on the planet's surface");
            }
            if !vehicle.heading.is_unit() || !vehicle.heading.is_orthogonal_to(vehicle.position) {
                return Err("vehicle heading does not lie along the surface");
            }
        }
        if let Some(pet) = self.pet {
            if !pet.position.is_unit() {
                return Err("pet is not on the planet's surface");
            }
            if !pet.heading.is_unit() || !pet.heading.is_orthogonal_to(pet.position) {
                return Err("pet heading does not lie along the surface");
            }
        }
        for custom in self.vehicle_custom {
            if usize::from(custom.paint) >= PAINTS_COUNT {
                return Err("a vehicle has a paint that does not exist");
            }
            if custom.level > VEHICLE_LEVEL_MAX {
                return Err("a vehicle is upgraded past the limit");
            }
        }
        for (index, item) in ITEMS
            .iter()
            .filter(|i| i.kind == ItemKind::Vehicle)
            .enumerate()
        {
            if !self.owns(item.id) && self.vehicle_custom[index] != VehicleCustom::default() {
                return Err("a vehicle she does not own was customized");
            }
        }
        for (index, item) in ITEMS.iter().filter(|i| i.kind == ItemKind::Pet).enumerate() {
            let happiness = self.pet_happiness[index];
            if happiness > PET_HAPPINESS_MAX {
                return Err("a pet is happier than possible");
            }
            if !self.owns(item.id) && happiness != 0 {
                return Err("a pet she does not own has feelings");
            }
        }
        if self.treats > TREATS_MAX {
            return Err("more treats than fit in the jar");
        }
        Ok(())
    }
}

impl Default for Gear {
    fn default() -> Gear {
        Gear::new()
    }
}

/// What the player asked for in the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearCommand {
    /// Puts on an outfit, accessory or pet accessory, in place of the one
    /// in that slot. Outfits only change at home, in the wardrobe.
    Wear {
        item: ItemId,
    },
    TakeOff {
        item: ItemId,
    },
    /// Brings a vehicle out of the bag, parked just in front of her. One
    /// already out goes back into the bag.
    Summon {
        item: ItemId,
    },
    /// Puts the parked vehicle back in the bag.
    PutAway,
    /// Calls a pet out to follow her. One already out goes home.
    CallPet {
        item: ItemId,
    },
    SendPetHome,
    /// Gives the pet that is out a treat.
    Feed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearOutcome {
    Worn,
    TakenOff,
    Summoned,
    PutAway,
    PetCalled,
    PetSentHome,
    Fed,
}

/// Why a gear command was refused: operating errors (a stale menu, a tap
/// at the wrong moment), never bugs. A refused command changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearError {
    UnknownItem,
    NotOwned,
    /// Wearing a vehicle, or summoning a dress.
    WrongKind,
    NotWorn,
    /// She is riding: the vehicle can't change under her.
    Riding,
    NoVehicle,
    /// Outfits change only in the wardrobe at home.
    NotAtHome,
    /// Vehicles and pets can't be called out inside a house.
    Indoors,
    NoPet,
    NoTreats,
    /// The pet is as happy as it gets and won't eat.
    PetFull,
}

/// Turns a surface distance into the angle around the planet's center, in
/// `ONE` = 1 radian.
pub fn surface_angle(distance_mu: i32) -> i64 {
    i64::from(distance_mu) * i64::from(ONE) / i64::from(PLANET_RADIUS_MU)
}

/// The surface point `distance_mu` away from `position` along `direction`
/// (a unit vector tangent there).
pub fn step_along(position: Vec3, direction: Vec3, distance_mu: i32) -> Vec3 {
    assert!(direction.is_orthogonal_to(position));
    let step = surface_angle(distance_mu);
    let one = i64::from(ONE);
    normalize_wide(
        i64::from(position.x) + i64::from(direction.x) * step / one,
        i64::from(position.y) + i64::from(direction.y) * step / one,
        i64::from(position.z) + i64::from(direction.z) * step / one,
    )
}

/// The direction along the surface at `from` that leads to `to`. The two
/// must be at least a few centimeters apart, and not opposite each other.
/// Projecting the normalized chord, then projecting again, keeps the
/// result accurate for near and far points alike: one projection of a
/// short vector leaves rounding that normalizing magnifies.
pub fn toward(from: Vec3, to: Vec3) -> Vec3 {
    assert!(from.is_unit());
    let chord = normalize_wide(
        i64::from(to.x) - i64::from(from.x),
        i64::from(to.y) - i64::from(from.y),
        i64::from(to.z) - i64::from(from.z),
    );
    let one = i64::from(ONE);
    let along = chord.dot(from) / one;
    let once = normalize_wide(
        i64::from(chord.x) - i64::from(from.x) * along / one,
        i64::from(chord.y) - i64::from(from.y) * along / one,
        i64::from(chord.z) - i64::from(from.z) * along / one,
    );
    once.tangent_to(from)
}

/// Turns `heading` toward `wanted` by at most `steer_units` hundredths of a
/// radian (atan of it, exactly), around the up axis `position`. Arrives
/// exactly when `wanted` is within one step.
pub fn steer(heading: Vec3, position: Vec3, wanted: Vec3, steer_units: i32) -> Vec3 {
    assert!(steer_units > 0 && steer_units < STEER_UNITS_PER_RADIAN);
    let one = i64::from(ONE);
    let right = heading.cross(position).normalize();
    let ahead = wanted.dot(heading) / one;
    let side = wanted.dot(right) / one;
    let units = i64::from(STEER_UNITS_PER_RADIAN);
    let steer = i64::from(steer_units);
    // Within one step when ahead and tan(angle) = side / ahead <= steer / units.
    if ahead > 0 && side.abs() * units <= steer * ahead {
        return wanted.tangent_to(position);
    }
    // Straight behind turns right, as good a way round as any.
    let steer = if side >= 0 { steer } else { -steer };
    let turned = Vec3 {
        x: ((i64::from(heading.x) * units + i64::from(right.x) * steer) / units) as i32,
        y: ((i64::from(heading.y) * units + i64::from(right.y) * steer) / units) as i32,
        z: ((i64::from(heading.z) * units + i64::from(right.z) * steer) / units) as i32,
    };
    turned.tangent_to(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_are_their_positions_and_keys_are_unique() {
        for (index, item) in ITEMS.iter().enumerate() {
            assert_eq!(usize::from(item.id.0), index + 1);
            assert_eq!(item.id.item(), Some(item));
            assert_eq!(item_by_key(item.key), Some(item));
            assert_eq!(item.vehicle.is_some(), item.kind == ItemKind::Vehicle);
            assert_eq!(item.price_coins == 0, item.id == BUNNY);
            if let Some(stats) = item.vehicle {
                assert!(stats.speed_max_mu_per_tick > PLAYER_SPEED_MU_PER_TICK);
                // Fully upgraded, still within the limit (it asserts).
                stats.upgraded(VEHICLE_LEVEL_MAX);
                assert!(stats.acceleration_mu_per_tick > 0);
                assert!(stats.steer_units_per_tick > 0);
                assert!(stats.steer_units_per_tick < STEER_UNITS_PER_RADIAN);
                // Planes reach take-off speed and stay down on the ground.
                if stats.flies {
                    assert!(stats.speed_max_mu_per_tick > TAKEOFF_SPEED_MU_PER_TICK);
                    assert!(!stats.can_hop);
                }
            }
        }
        assert_eq!(ItemId(0).item(), None);
        assert_eq!(ItemId(ITEMS_COUNT as u8 + 1).item(), None);
        let count = |kind| ITEMS.iter().filter(|item| item.kind == kind).count();
        assert_eq!(count(ItemKind::Outfit), 6);
        assert_eq!(count(ItemKind::Accessory), 6);
        assert_eq!(count(ItemKind::Vehicle), VEHICLES_COUNT);
        assert_eq!(count(ItemKind::Furniture), 8);
        assert_eq!(count(ItemKind::Pet), PETS_COUNT);
        assert_eq!(count(ItemKind::PetAccessory), 4);
        let bicicleta = item_by_key("bicicleta").expect("in the catalog").id;
        assert_eq!(bicicleta.vehicle_index(), Some(0));
        assert_eq!(bicicleta.pet_index(), None);
        assert_eq!(
            item_by_key("coelhinho").and_then(|i| i.id.pet_index()),
            Some(2)
        );
        assert_eq!(item_by_key("coelhinho").map(|i| i.id), Some(BUNNY));
        assert_eq!(item_by_key("enxada").map(|i| i.id), Some(HOE));
        let flies = |key| {
            item_by_key(key)
                .and_then(|i| i.vehicle)
                .is_some_and(|v| v.flies)
        };
        assert!(flies("jatinho_gotico") && !flies("carrinho_rosa"));
        // Customizations of the first vehicles keep their save positions.
        assert_eq!(
            ITEMS
                .iter()
                .filter(|i| i.vehicle.is_some_and(|v| !v.flies))
                .count(),
            VEHICLES_COUNT_BEFORE_PLANES
        );
    }

    #[test]
    fn steering_turns_a_bounded_amount_and_arrives() {
        let position = Vec3::UP;
        let heading = Vec3::RIGHT;
        let behind = Vec3 {
            x: -ONE,
            y: 0,
            z: 0,
        };
        let mut current = heading;
        let mut ticks = 0;
        while current != behind.tangent_to(position) {
            let next = steer(current, position, behind, 10);
            // Never more than atan(0.1) in a tick: cos stays above 0.995.
            assert!(next.dot(current) / i64::from(ONE) > i64::from(ONE) * 995 / 1000);
            current = next;
            ticks += 1;
            assert!(ticks < 100, "never arrived");
        }
        // Half a turn at atan(0.1) per tick takes about 32 ticks.
        assert!((30..=33).contains(&ticks), "{ticks} ticks");
    }
}
