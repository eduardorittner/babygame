//! Items: outfits, accessories and vehicles. The catalog is fixed in code;
//! what the player owns, wears and has parked on the planet is part of the
//! `World` and of the save.
//!
//! Outfits and accessories only change how she looks, so the core only
//! keeps which one is on. Vehicles change the rules: each one has its own
//! top speed, acceleration and steering, and riding one replaces walking
//! (see `World::tick`). A vehicle is summoned from the inventory next to
//! her, and she gets on (mounts) when she is close enough to it.

use crate::constants::*;
use crate::fixed::{normalize_wide, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Outfit,
    Accessory,
    Vehicle,
}

/// How a vehicle rides. Speeds in milliunits per tick, steering in
/// hundredths of a radian per tick (approximately, as for the camera).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleStats {
    pub speed_max_mu_per_tick: i32,
    /// Speed gained per tick with the stick held all the way.
    pub acceleration_mu_per_tick: i32,
    pub steer_units_per_tick: i32,
    /// Bicycles and scooters can hop over a bump; the car stays down.
    pub can_hop: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    /// Stable name the shell uses to find the item's model and text.
    pub key: &'static str,
    /// `Some` exactly for vehicles.
    pub vehicle: Option<VehicleStats>,
}

const fn wearable(id: u8, kind: ItemKind, key: &'static str) -> Item {
    Item {
        id: ItemId(id),
        kind,
        key,
        vehicle: None,
    }
}

const fn vehicle(id: u8, key: &'static str, stats: VehicleStats) -> Item {
    Item {
        id: ItemId(id),
        kind: ItemKind::Vehicle,
        key,
        vehicle: Some(stats),
    }
}

/// Every item in the game. Ids are stored in saves: never renumber one,
/// only add new ones at the end.
pub const ITEMS: [Item; ITEMS_COUNT] = [
    // Outfits: pink and girly, dark zen, and black-and-pink metal goth.
    wearable(1, ItemKind::Outfit, "vestido_morango"),
    wearable(2, ItemKind::Outfit, "tutu_bailarina"),
    wearable(3, ItemKind::Outfit, "quimono_zen"),
    wearable(4, ItemKind::Outfit, "tunica_lua"),
    wearable(5, ItemKind::Outfit, "jaqueta_rock"),
    wearable(6, ItemKind::Outfit, "vestido_gotico"),
    // Accessories.
    wearable(7, ItemKind::Accessory, "bolsa_coracao"),
    wearable(8, ItemKind::Accessory, "pelucia_coelhinha"),
    wearable(9, ItemKind::Accessory, "mochila_morcego"),
    wearable(10, ItemKind::Accessory, "oculos_coracao"),
    wearable(11, ItemKind::Accessory, "sombrinha_renda"),
    // Vehicles: 9, 7 and 12 m/s against 4 m/s on foot.
    vehicle(
        12,
        "bicicleta",
        VehicleStats {
            speed_max_mu_per_tick: 150,
            acceleration_mu_per_tick: 4,
            steer_units_per_tick: 7,
            can_hop: true,
        },
    ),
    vehicle(
        13,
        "patinete",
        VehicleStats {
            speed_max_mu_per_tick: 117,
            acceleration_mu_per_tick: 5,
            steer_units_per_tick: 9,
            can_hop: true,
        },
    ),
    vehicle(
        14,
        "carrinho_rosa",
        VehicleStats {
            speed_max_mu_per_tick: VEHICLE_SPEED_MAX_MU_PER_TICK,
            acceleration_mu_per_tick: 3,
            steer_units_per_tick: 5,
            can_hop: false,
        },
    ),
];

impl ItemId {
    pub fn item(self) -> Option<&'static Item> {
        ITEMS.get(usize::from(self.0).checked_sub(1)?)
    }

    fn bit(self) -> u32 {
        assert!(self.item().is_some());
        1 << (self.0 - 1)
    }

    #[cfg(test)]
    pub fn bit_for_tests(self) -> u32 {
        self.bit()
    }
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

impl Vehicle {
    pub fn stats(&self) -> VehicleStats {
        self.item
            .item()
            .and_then(|item| item.vehicle)
            .expect("a vehicle's item is a vehicle")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gear {
    /// Bit `id - 1` is set for each item she has.
    pub owned: u32,
    pub outfit: Option<ItemId>,
    pub accessory: Option<ItemId>,
    /// The one vehicle out of the bag, if any.
    pub vehicle: Option<Vehicle>,
}

/// Everything in the catalog: what a new game, and an old save from
/// before items, starts with.
pub const OWNED_STARTER: u32 = (1 << ITEMS_COUNT) - 1;

impl Gear {
    pub fn starter() -> Gear {
        Gear {
            owned: OWNED_STARTER,
            outfit: None,
            accessory: None,
            vehicle: None,
        }
    }

    pub fn owns(&self, id: ItemId) -> bool {
        id.item().is_some() && self.owned & id.bit() != 0
    }

    pub fn is_worn(&self, id: ItemId) -> bool {
        self.outfit == Some(id) || self.accessory == Some(id)
    }

    /// Checks everything that does not depend on the player.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.owned & !OWNED_STARTER != 0 {
            return Err("owns an item that does not exist");
        }
        let slots = [
            (self.outfit, ItemKind::Outfit),
            (self.accessory, ItemKind::Accessory),
            (self.vehicle.map(|v| v.item), ItemKind::Vehicle),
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
        Ok(())
    }
}

/// What the player asked for in the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearCommand {
    /// Puts on an outfit or accessory, in place of the one in that slot.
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearOutcome {
    Worn,
    TakenOff,
    Summoned,
    PutAway,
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
            if let Some(stats) = item.vehicle {
                assert!(stats.speed_max_mu_per_tick > PLAYER_SPEED_MU_PER_TICK);
                assert!(stats.speed_max_mu_per_tick <= VEHICLE_SPEED_MAX_MU_PER_TICK);
                assert!(stats.acceleration_mu_per_tick > 0);
                assert!(stats.steer_units_per_tick > 0);
                assert!(stats.steer_units_per_tick < STEER_UNITS_PER_RADIAN);
            }
        }
        assert_eq!(ItemId(0).item(), None);
        assert_eq!(ItemId(ITEMS_COUNT as u8 + 1).item(), None);
        let count = |kind| ITEMS.iter().filter(|item| item.kind == kind).count();
        assert_eq!(count(ItemKind::Outfit), 6);
        assert_eq!(count(ItemKind::Accessory), 5);
        assert_eq!(count(ItemKind::Vehicle), 3);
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
