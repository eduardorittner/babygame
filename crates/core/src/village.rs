//! The village: her house and the boutique on the plaza at the planet's
//! north pole, and a shop in each of the next three areas (`land.rs`).
//!
//! - Her house (`Home`, area 1): she decorates it with furniture on a 3 by
//!   3 grid of spots, buys more furniture there, and changes outfits in
//!   its wardrobe (the only place she can).
//! - The boutique (area 1) sells outfits.
//! - The pet shop (area 2) sells pets, pet accessories and treats.
//! - The accessory shop (area 3) sells accessories, the hoe among them.
//! - The garage (area 4) sells vehicles, paints them and upgrades them.
//! - The hangar (area 5) does the same for planes.
//!
//! Each house is a circle on the surface she can't walk or ride into. She
//! goes in through the door, which faces the north pole, when she stands
//! close to it on foot. Inside, the world keeps ticking but she stays put; the
//! shell shows the house's menu until she leaves.
//!
//! Buying, painting, decorating, entering and leaving are commands, like
//! the quest and gear commands: applied between ticks, saved at once, and
//! a refused one changes nothing.

use crate::constants::*;
use crate::fixed::Vec3;
use crate::gear::{self, ItemId, ItemKind};
use crate::land;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HouseId {
    Home,
    Boutique,
    Garage,
    PetShop,
    Accessories,
    Hangar,
}

pub const HOUSE_IDS: [HouseId; HOUSES_COUNT] = [
    HouseId::Home,
    HouseId::Boutique,
    HouseId::Garage,
    HouseId::PetShop,
    HouseId::Accessories,
    HouseId::Hangar,
];

impl HouseId {
    /// The byte a save stores (0 is "outside").
    pub fn code(self) -> u8 {
        match self {
            HouseId::Home => 1,
            HouseId::Boutique => 2,
            HouseId::Garage => 3,
            HouseId::PetShop => 4,
            HouseId::Accessories => 5,
            HouseId::Hangar => 6,
        }
    }

    pub fn from_code(code: u8) -> Option<HouseId> {
        HOUSE_IDS.into_iter().find(|house| house.code() == code)
    }

    /// Stable name for the shell.
    pub fn key(self) -> &'static str {
        match self {
            HouseId::Home => "casa",
            HouseId::Boutique => "boutique",
            HouseId::Garage => "garagem",
            HouseId::PetShop => "pet_shop",
            HouseId::Accessories => "acessorios",
            HouseId::Hangar => "hangar",
        }
    }

    /// Whether this house sells `item`. Things that are found, not
    /// bought (the bunny), cost nothing and are in no shop.
    pub fn sells(self, item: &gear::Item) -> bool {
        item.price_coins > 0 && self.keeps(item)
    }

    /// Whether `item` belongs to this house: what it sells, and the
    /// vehicles it paints and upgrades (planes at the hangar, the others
    /// at the garage).
    pub fn keeps(self, item: &gear::Item) -> bool {
        let flies = item.vehicle.is_some_and(|stats| stats.flies);
        matches!(
            (self, item.kind),
            (HouseId::Home, ItemKind::Furniture)
                | (HouseId::Boutique, ItemKind::Outfit)
                | (HouseId::Accessories, ItemKind::Accessory)
                | (HouseId::PetShop, ItemKind::Pet | ItemKind::PetAccessory)
        ) || (item.kind == ItemKind::Vehicle
            && (self == HouseId::Garage && !flies || self == HouseId::Hangar && flies))
    }

    /// How far from the north pole the house stands, and in which
    /// direction around it, in eighths of a turn from +x toward +z. The
    /// shops out in the other areas stand where the straight way from the
    /// plaza passes no other house.
    fn site(self) -> (i32, i64) {
        match self {
            HouseId::Home => (14_000, 0),
            HouseId::Boutique => (14_000, 2),
            HouseId::PetShop => (36_000, 6),
            HouseId::Accessories => (60_000, 1),
            HouseId::Garage => (84_000, 4),
            // Beside the runway, which runs along the x axis.
            HouseId::Hangar => (108_000, 5),
        }
    }

    /// The middle of the house: a unit vector, like positions.
    pub fn center(self) -> Vec3 {
        let (distance_mu, eighths) = self.site();
        land::surface_point(distance_mu, eighths * land::PI / 4)
    }

    /// The area the house is in.
    pub fn section(self) -> u8 {
        land::section_of(self.center())
    }

    /// The door: on the wall, facing the north pole.
    pub fn door(self) -> Vec3 {
        let center = self.center();
        gear::step_along(center, land::north_at(center), HOUSE_RADIUS_MU)
    }
}

/// Moves a point out of any house it is inside, to the nearest spot on
/// that house's wall. Houses don't overlap, so one pass is enough.
pub fn push_out_of_houses(position: Vec3) -> Vec3 {
    for house in HOUSE_IDS {
        let center = house.center();
        let distance = crate::world::surface_chord_mu(position, center);
        if distance >= i64::from(HOUSE_RADIUS_MU) {
            continue;
        }
        // Straight out from the middle, or out the door if she is right
        // at the middle (too close for a direction to mean anything).
        let out = if distance > HOUSE_CENTER_SNAP_MU {
            gear::toward(center, position)
        } else {
            land::north_at(center)
        };
        return gear::step_along(center, out, HOUSE_RADIUS_MU);
    }
    position
}

/// The house whose walls `position` is within, if any.
pub fn house_under(position: Vec3) -> Option<HouseId> {
    HOUSE_IDS.into_iter().find(|house| {
        crate::world::surface_chord_mu(position, house.center()) < i64::from(HOUSE_RADIUS_MU)
    })
}

/// Closer than this to a house's middle, a point is pushed out the door.
const HOUSE_CENTER_SNAP_MU: i64 = 100;

/// The door she is close enough to go in by, if any.
pub fn door_near(position: Vec3) -> Option<HouseId> {
    HOUSE_IDS.into_iter().find(|house| {
        crate::world::surface_chord_mu(position, house.door()) <= i64::from(DOOR_RANGE_MU)
    })
}

/// A piece of furniture on one of the home's spots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub item: ItemId,
    /// Quarter turns, 0 ..= 3.
    pub rotation: u8,
}

/// Her house's furniture, by spot: row-major, 3 by 3, the first row by
/// the back wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Home {
    pub slots: [Option<Placed>; HOME_SLOTS],
}

impl Home {
    pub fn new() -> Home {
        Home {
            slots: [None; HOME_SLOTS],
        }
    }

    pub fn slot_of(&self, item: ItemId) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.is_some_and(|placed| placed.item == item))
    }

    pub fn check(&self, gear: &gear::Gear) -> Result<(), &'static str> {
        for (index, slot) in self.slots.iter().enumerate() {
            let Some(placed) = slot else { continue };
            match placed.item.item() {
                Some(item) if item.kind == ItemKind::Furniture => {}
                _ => return Err("something that is not furniture is in the house"),
            }
            if !gear.owns(placed.item) {
                return Err("furniture she does not own is in the house");
            }
            if placed.rotation > 3 {
                return Err("furniture turned more than three quarters");
            }
            if self.slot_of(placed.item) != Some(index) {
                return Err("the same furniture is in two spots");
            }
        }
        Ok(())
    }
}

impl Default for Home {
    fn default() -> Home {
        Home::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageCommand {
    /// Goes in through the door she stands at.
    Enter {
        house: HouseId,
    },
    Leave,
    /// Buys an item from the shop she is in.
    Buy {
        item: ItemId,
    },
    /// A pack of treats, at the pet shop.
    BuyTreats,
    /// Repaints a vehicle she owns, at the garage.
    Paint {
        item: ItemId,
        paint: u8,
    },
    /// Upgrades a vehicle she owns one level, at the garage.
    Upgrade {
        item: ItemId,
    },
    /// Puts furniture she owns on a spot at home. If it stood elsewhere it
    /// moves; whatever stood on the spot goes back in the bag.
    Place {
        item: ItemId,
        slot: u8,
    },
    /// Puts the furniture on a spot back in the bag.
    Remove {
        slot: u8,
    },
    /// Turns the furniture on a spot a quarter turn.
    Rotate {
        slot: u8,
    },
    /// Plants a flower in the garden plot she stands on, with the hoe in
    /// hand.
    Plant {
        plot: u8,
    },
    /// Digs up the flower in the plot she stands on (picking it, if it
    /// bloomed), with the hoe in hand.
    Dig {
        plot: u8,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageOutcome {
    Entered,
    Left,
    Bought { price_coins: u64 },
    Painted { price_coins: u64 },
    Upgraded { price_coins: u64 },
    Placed,
    Removed,
    Rotated,
    Planted { flower: u8 },
    Dug,
}

/// Why a village command was refused. Operating errors, never bugs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageError {
    UnknownItem,
    /// Not at that house's door.
    TooFar,
    /// She can't ride in, or jump in.
    Riding,
    InTheAir,
    AlreadyInside,
    /// Shopping and decorating happen inside.
    Outside,
    /// This house doesn't sell that, or doesn't do that.
    WrongHouse,
    AlreadyOwned,
    NotOwned,
    NotEnoughCoins,
    TreatsFull,
    UnknownPaint,
    SamePaint,
    FullyUpgraded,
    UnknownSlot,
    EmptySlot,
    /// Gardening needs the hoe in her hand.
    NoHoe,
    /// Something already grows in that plot.
    PlotTaken,
}
