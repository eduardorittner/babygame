//! The inventory's and the village's bridge, like `quests.rs`. The menus
//! are HTML (`web/babygame_inventory.js`): the bag, and the panel of the
//! house she is in. This module carries their taps in as core commands and
//! the state out as JSON. The rules (prices, what each shop sells, where a
//! vehicle parks, who can go in) are in `babygame_core`.
//!
//! Actions arrive as three bytes: op u8 | a u8 | b u8.
//!
//! | op | action           | a        | b     |
//! |----|------------------|----------|-------|
//! | 1  | wear             | item     |       |
//! | 2  | take off         | item     |       |
//! | 3  | summon vehicle   | item     |       |
//! | 4  | put vehicle away |          |       |
//! | 5  | mount/dismount   |          |       |
//! | 6  | call pet         | item     |       |
//! | 7  | send pet home    |          |       |
//! | 8  | feed pet         |          |       |
//! | 9  | enter            | house    |       |
//! | 10 | leave            |          |       |
//! | 11 | buy              | item     |       |
//! | 12 | buy treats       |          |       |
//! | 13 | paint            | item     | paint |
//! | 14 | upgrade          | item     |       |
//! | 15 | place furniture  | item     | slot  |
//! | 16 | remove furniture | slot     |       |
//! | 17 | rotate furniture | slot     |       |
//! | 18 | plant a flower   | plot     |       |
//! | 19 | dig up / pick    | plot     |       |
//!
//! The state (coins, the door she stands at, the bag) changes as she walks
//! and plays, so it is built every frame and sent only when it changed.
//! The mount button's state goes the same way, on its own.
//!
//! Each item's picture is rendered once at startup (`render::thumbnails`)
//! and handed over as RGBA pixels.
//!
//! On desktop there is no menu: the gear still loads and saves, and F gets
//! on and off a vehicle (see `platform.rs`).

use babygame_core::constants::*;
use babygame_core::gear::{ItemId, HOE, ITEMS, PAINTS};
use babygame_core::village::HOUSE_IDS;
use babygame_core::{
    Driver, Flight, GearCommand, GearError, GearOutcome, HouseId, ItemKind, Storage,
    VillageCommand, VillageError, VillageOutcome, World,
};

const ACTION_BYTES: usize = 3;
/// Actions handled per frame: far more than taps, still bounded.
const ACTIONS_PER_FRAME_MAX: u32 = 8;

const OP_WEAR: u8 = 1;
const OP_TAKE_OFF: u8 = 2;
const OP_SUMMON: u8 = 3;
const OP_PUT_AWAY: u8 = 4;
const OP_MOUNT: u8 = 5;
const OP_CALL_PET: u8 = 6;
const OP_SEND_PET_HOME: u8 = 7;
const OP_FEED: u8 = 8;
const OP_ENTER: u8 = 9;
const OP_LEAVE: u8 = 10;
const OP_BUY: u8 = 11;
const OP_BUY_TREATS: u8 = 12;
const OP_PAINT: u8 = 13;
const OP_UPGRADE: u8 = 14;
const OP_PLACE: u8 = 15;
const OP_REMOVE: u8 = 16;
const OP_ROTATE: u8 = 17;
const OP_PLANT: u8 = 18;
const OP_DIG: u8 = 19;

/// The mount button: 0 hidden, 1 "get on", 2 "get off", 3 "land" (in
/// the air), 4 "fly on" (coming down to land).
const MOUNT_HIDDEN: u32 = 0;
const MOUNT_CAN: u32 = 1;
const MOUNT_RIDING: u32 = 2;
const MOUNT_FLYING: u32 = 3;
const MOUNT_LANDING: u32 = 4;

pub struct InventoryMenu {
    mount_shown: Option<u32>,
    /// Where the wardrobe and the table are on screen, in her house.
    spots: Option<crate::render::HomeSpots>,
    /// The state last sent.
    state_shown: String,
}

/// What a frame of menu taps asks of the game, besides commands.
#[derive(Default)]
pub struct Requests {
    /// The mount button was tapped: the next input carries `mount`.
    pub mount: bool,
}

impl InventoryMenu {
    pub fn new() -> InventoryMenu {
        InventoryMenu {
            mount_shown: None,
            spots: None,
            state_shown: String::new(),
        }
    }

    /// True while a menu or a house panel covers the game.
    pub fn is_open(&self) -> bool {
        imp::is_open()
    }

    /// Hands the menu every item's picture.
    pub fn send_thumbnails(&self, thumbnails: &[crate::render::Thumbnail]) {
        for thumbnail in thumbnails {
            imp::thumbnail(
                thumbnail.item.0,
                &thumbnail.rgba,
                thumbnail.width,
                thumbnail.height,
            );
        }
    }

    /// Applies the actions the menus sent since the last frame.
    pub fn update(&mut self, driver: &mut Driver, storage: &mut impl Storage) -> Requests {
        let mut requests = Requests::default();
        let mut buffer = [0u8; ACTION_BYTES];
        for _ in 0..ACTIONS_PER_FRAME_MAX {
            let Some(length) = imp::poll(&mut buffer) else {
                break;
            };
            let Some(action) = decode_action(&buffer[..length]) else {
                // Only a mismatched JS and wasm build could send this.
                continue;
            };
            let saves_failed = driver.stats().saves_failed;
            let feedback = match action {
                Action::Mount => {
                    requests.mount = true;
                    continue;
                }
                Action::Gear(command) => {
                    let result = driver.apply_gear(command, storage);
                    gear_feedback(command, result)
                }
                Action::Village(command) => {
                    let result = driver.apply_village(command, storage);
                    village_feedback(command, result)
                }
            };
            let saved = driver.stats().saves_failed == saves_failed;
            let feedback = feedback.replace(SAVED_PLACEHOLDER, &format!("\"saved\":{saved}"));
            self.show(driver.world(), Some(&feedback));
        }
        requests
    }

    /// Keeps the menus in step with the world. Call once a frame, with
    /// where the wardrobe and the table are when she is home.
    pub fn sync(&mut self, world: &World, spots: Option<crate::render::HomeSpots>) {
        self.spots = spots;
        let state = if world.player.flight == Flight::Flying {
            MOUNT_FLYING
        } else if world.player.flight == Flight::Landing {
            MOUNT_LANDING
        } else if world.player.riding {
            MOUNT_RIDING
        } else if world.can_mount() {
            MOUNT_CAN
        } else {
            MOUNT_HIDDEN
        };
        if self.mount_shown != Some(state) {
            self.mount_shown = Some(state);
            imp::show_mount(state);
        }
        self.show(world, None);
    }

    fn show(&mut self, world: &World, feedback: Option<&str>) {
        let state = state_json(world, self.spots);
        if feedback.is_none() && state == self.state_shown {
            return;
        }
        let json = format!(
            "{{\"state\":{state},\"feedback\":{}}}",
            feedback.unwrap_or("null")
        );
        imp::show(json.as_bytes());
        self.state_shown = state;
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Gear(GearCommand),
    Village(VillageCommand),
    Mount,
}

fn decode_action(bytes: &[u8]) -> Option<Action> {
    let [op, a, b] = bytes.try_into().ok()?;
    let item = ItemId(a);
    let gear = |command| Some(Action::Gear(command));
    let village = |command| Some(Action::Village(command));
    match op {
        OP_WEAR => gear(GearCommand::Wear { item }),
        OP_TAKE_OFF => gear(GearCommand::TakeOff { item }),
        OP_SUMMON => gear(GearCommand::Summon { item }),
        OP_PUT_AWAY => gear(GearCommand::PutAway),
        OP_MOUNT => Some(Action::Mount),
        OP_CALL_PET => gear(GearCommand::CallPet { item }),
        OP_SEND_PET_HOME => gear(GearCommand::SendPetHome),
        OP_FEED => gear(GearCommand::Feed),
        OP_ENTER => village(VillageCommand::Enter {
            house: HouseId::from_code(a)?,
        }),
        OP_LEAVE => village(VillageCommand::Leave),
        OP_BUY => village(VillageCommand::Buy { item }),
        OP_BUY_TREATS => village(VillageCommand::BuyTreats),
        OP_PAINT => village(VillageCommand::Paint { item, paint: b }),
        OP_UPGRADE => village(VillageCommand::Upgrade { item }),
        OP_PLACE => village(VillageCommand::Place { item, slot: b }),
        OP_REMOVE => village(VillageCommand::Remove { slot: a }),
        OP_ROTATE => village(VillageCommand::Rotate { slot: a }),
        OP_PLANT => village(VillageCommand::Plant { plot: a }),
        OP_DIG => village(VillageCommand::Dig { plot: a }),
        _ => None,
    }
}

fn kind_key(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Outfit => "outfit",
        ItemKind::Accessory => "accessory",
        ItemKind::Vehicle => "vehicle",
        ItemKind::Furniture => "furniture",
        ItemKind::Pet => "pet",
        ItemKind::PetAccessory => "pet_accessory",
    }
}

fn house_json(house: Option<HouseId>) -> String {
    house.map_or("null".to_owned(), |house| format!("\"{}\"", house.key()))
}

fn list(values: impl IntoIterator<Item = String>) -> String {
    values.into_iter().collect::<Vec<_>>().join(",")
}

/// Where the wardrobe and the table are, as JSON, or null.
fn room_json(spots: Option<crate::render::HomeSpots>) -> String {
    spots.map_or("null".to_owned(), |spots| {
        let [left, top, right, bottom] = spots.wardrobe;
        let [x, y] = spots.table;
        format!(
            "{{\"wardrobe\":[{left:.4},{top:.4},{right:.4},{bottom:.4}],\"table\":[{x:.4},{y:.4}]}}"
        )
    })
}

/// The menus' whole state. Keys come from the catalogs: plain ASCII.
fn state_json(world: &World, spots: Option<crate::render::HomeSpots>) -> String {
    let gear = &world.gear;
    let items = list(ITEMS.iter().map(|item| {
        let out = gear.is_worn(item.id)
            || gear.vehicle.is_some_and(|v| v.item == item.id)
            || gear.pet.is_some_and(|p| p.item == item.id)
            || world.home.slot_of(item.id).is_some();
        let shop = HOUSE_IDS.into_iter().find(|house| house.sells(item));
        let mut json = format!(
            "{{\"id\":{},\"key\":\"{}\",\"kind\":\"{}\",\"price\":{},\"owned\":{},\"out\":{out},\"shop\":{}",
            item.id.0,
            item.key,
            kind_key(item.kind),
            item.price_coins,
            gear.owns(item.id),
            house_json(shop),
        );
        if item.id.vehicle_index().is_some() {
            let custom = gear.custom(item.id);
            json.push_str(&format!(
                ",\"paint\":{},\"level\":{}",
                custom.paint, custom.level
            ));
        }
        if item.id.pet_index().is_some() {
            json.push_str(&format!(",\"happiness\":{}", gear.happiness(item.id)));
        }
        json.push('}');
        json
    }));
    let home = list(world.home.slots.iter().map(|slot| match slot {
        Some(placed) => format!("[{},{}]", placed.item.0, placed.rotation),
        None => "null".to_owned(),
    }));
    let paints = list(PAINTS.iter().map(|paint| format!("\"{paint}\"")));
    let upgrade_prices = list(VEHICLE_UPGRADE_PRICE_COINS.map(|price| price.to_string()));
    // The garden plot she stands on, and what grows there (stage 0 to 2).
    let plot = world.plot_in_reach();
    let growing = plot
        .and_then(|plot| world.garden.plots[plot])
        .map_or("null".to_owned(), |planted| {
            planted.stage(world.tick).to_string()
        });
    format!(
        "{{\"items\":[{items}],\"home\":[{home}],\"paints\":[{paints}],\
         \"coins\":{},\"riding\":{},\"inside\":{},\"door\":{},\"treats\":{},\
         \"treats_max\":{TREATS_MAX},\"treat_pack\":{TREATS_PER_PACK},\
         \"treat_pack_price\":{TREAT_PACK_PRICE_COINS},\"paint_price\":{PAINT_PRICE_COINS},\
         \"upgrade_prices\":[{upgrade_prices}],\"happiness_max\":{PET_HAPPINESS_MAX},\
         \"plot\":{},\"growing\":{growing},\"hoe\":{},\"hoe_owned\":{},\"room\":{}}}",
        world.quests.coins,
        world.player.riding,
        house_json(world.inside),
        house_json(world.door_in_reach().filter(|_| world.inside.is_none())),
        gear.treats,
        plot.map_or("null".to_owned(), |plot| plot.to_string()),
        gear.accessory == Some(HOE),
        gear.owns(HOE),
        room_json(spots),
    )
}

/// Stands for whether the save worked; `update` fills it in.
const SAVED_PLACEHOLDER: &str = "\"saved\":null";

fn done(kind: &str, item: u8) -> String {
    format!("{{\"kind\":\"{kind}\",\"item\":{item},{SAVED_PLACEHOLDER}}}")
}

fn refused(message: &str) -> String {
    format!("{{\"kind\":\"refused\",\"message\":\"{message}\"}}")
}

fn gear_feedback(command: GearCommand, result: Result<GearOutcome, GearError>) -> String {
    let outcome = match result {
        Err(error) => return refused(gear_message(error)),
        Ok(outcome) => outcome,
    };
    let item = match command {
        GearCommand::Wear { item }
        | GearCommand::TakeOff { item }
        | GearCommand::Summon { item }
        | GearCommand::CallPet { item } => item.0,
        GearCommand::PutAway | GearCommand::SendPetHome | GearCommand::Feed => 0,
    };
    let kind = match outcome {
        GearOutcome::Worn => "worn",
        GearOutcome::TakenOff => "taken_off",
        GearOutcome::Summoned => "summoned",
        GearOutcome::PutAway => "put_away",
        GearOutcome::PetCalled => "pet_called",
        GearOutcome::PetSentHome => "pet_sent_home",
        GearOutcome::Fed => "fed",
    };
    done(kind, item)
}

fn village_feedback(
    command: VillageCommand,
    result: Result<VillageOutcome, VillageError>,
) -> String {
    let outcome = match result {
        Err(error) => return refused(village_message(error)),
        Ok(outcome) => outcome,
    };
    let item = match command {
        VillageCommand::Buy { item }
        | VillageCommand::Paint { item, .. }
        | VillageCommand::Upgrade { item }
        | VillageCommand::Place { item, .. } => item.0,
        VillageCommand::Enter { .. }
        | VillageCommand::Leave
        | VillageCommand::BuyTreats
        | VillageCommand::Remove { .. }
        | VillageCommand::Rotate { .. }
        | VillageCommand::Plant { .. }
        | VillageCommand::Dig { .. } => 0,
    };
    let kind = match outcome {
        VillageOutcome::Entered => "entered",
        VillageOutcome::Left => "left",
        VillageOutcome::Bought { .. } => "bought",
        VillageOutcome::Painted { .. } => "painted",
        VillageOutcome::Upgraded { .. } => "upgraded",
        VillageOutcome::Placed => "placed",
        VillageOutcome::Removed => "removed",
        VillageOutcome::Rotated => "rotated",
        VillageOutcome::Planted { .. } => "planted",
        VillageOutcome::Dug => "dug",
    };
    done(kind, item)
}

fn gear_message(error: GearError) -> &'static str {
    match error {
        GearError::UnknownItem => "Esse item não existe mais, baby.",
        GearError::NotOwned => "Você ainda não tem esse, baby.",
        GearError::WrongKind => "Esse não dá pra usar assim.",
        GearError::NotWorn => "Você já tirou esse.",
        GearError::Riding => "Desce do veículo primeiro, baby.",
        GearError::NoVehicle => "Não tem nenhum veículo por aqui.",
        GearError::NotAtHome => "Roupinha só se troca no guarda-roupa de casa, baby.",
        GearError::Indoors => "Aqui dentro não cabe, baby. Lá fora!",
        GearError::NoPet => "Nenhum bichinho tá com você agora.",
        GearError::NoTreats => "Acabaram os petiscos. Tem no Pet Shop!",
        GearError::PetFull => "Seu bichinho tá cheinho e feliz!",
    }
}

fn village_message(error: VillageError) -> &'static str {
    match error {
        VillageError::UnknownItem => "Esse item não existe mais, baby.",
        VillageError::TooFar => "Chega mais pertinho, baby.",
        VillageError::Riding => "Desce do veículo pra entrar, baby.",
        VillageError::InTheAir => "Espera pousar, baby!",
        VillageError::AlreadyInside => "Você já tá aqui dentro.",
        VillageError::Outside => "Isso é lá dentro, baby.",
        VillageError::WrongHouse => "Aqui não tem isso, baby.",
        VillageError::AlreadyOwned => "Você já tem esse, baby!",
        VillageError::NotOwned => "Você ainda não tem esse, baby.",
        VillageError::NotEnoughCoins => "Faltam coelhinhas, baby. Faz umas missões!",
        VillageError::TreatsFull => "Sua bolsinha de petiscos tá cheia!",
        VillageError::UnknownPaint => "Essa cor não existe.",
        VillageError::SamePaint => "Ele já é dessa cor, baby.",
        VillageError::FullyUpgraded => "Já tá turbinado no máximo!",
        VillageError::UnknownSlot => "Esse cantinho não existe.",
        VillageError::EmptySlot => "Não tem nada nesse cantinho.",
        VillageError::NoHoe => "Segura a enxada primeiro, baby! Tem na loja de acessórios.",
        VillageError::PlotTaken => "Já tem florzinha crescendo aqui.",
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Hands the menus their state as UTF-8 JSON.
        fn babygame_inventory_show(pointer: *const u8, length: u32);
        /// Sets the mount button: 0 hidden, 1 get on, 2 get off.
        fn babygame_inventory_show_mount(state: u32);
        /// An item's picture: `width` by `height` RGBA pixels, top row
        /// first.
        fn babygame_inventory_thumbnail(
            item: u32,
            pointer: *const u8,
            length: u32,
            width: u32,
            height: u32,
        );
        /// Copies the oldest queued action into the buffer and returns its
        /// length; 0 if none is queued, -1 if it did not fit (dropped).
        fn babygame_inventory_poll(pointer: *mut u8, capacity: u32) -> i32;
        /// 1 while a menu or a house panel is open.
        fn babygame_inventory_is_open() -> u32;
    }

    /// gl.js compares this with the plugin's declared version at startup.
    #[no_mangle]
    pub extern "C" fn babygame_inventory_crate_version() -> u32 {
        3
    }

    pub fn show(json: &[u8]) {
        // SAFETY: the JS side only reads `length` bytes from `pointer`
        // during the call.
        unsafe { babygame_inventory_show(json.as_ptr(), json.len() as u32) }
    }

    pub fn show_mount(state: u32) {
        // SAFETY: no memory shared.
        unsafe { babygame_inventory_show_mount(state) }
    }

    pub fn thumbnail(item: u8, pixels: &[u8], width: u32, height: u32) {
        // SAFETY: the JS side copies the `length` bytes during the call.
        unsafe {
            babygame_inventory_thumbnail(
                u32::from(item),
                pixels.as_ptr(),
                pixels.len() as u32,
                width,
                height,
            )
        }
    }

    pub fn poll(buffer: &mut [u8]) -> Option<usize> {
        // SAFETY: the JS side writes at most `capacity` bytes into the
        // buffer, which lives for the whole call.
        let result = unsafe { babygame_inventory_poll(buffer.as_mut_ptr(), buffer.len() as u32) };
        match usize::try_from(result) {
            Ok(0) | Err(_) => None,
            Ok(length) => Some(length.min(buffer.len())),
        }
    }

    pub fn is_open() -> bool {
        // SAFETY: no arguments, no memory shared.
        unsafe { babygame_inventory_is_open() == 1 }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    pub fn show(_json: &[u8]) {}

    pub fn show_mount(_state: u32) {}

    pub fn thumbnail(_item: u8, _pixels: &[u8], _width: u32, _height: u32) {}

    pub fn poll(_buffer: &mut [u8]) -> Option<usize> {
        None
    }

    pub fn is_open() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babygame_core::gear::item_by_key;

    #[test]
    fn actions_decode() {
        assert_eq!(
            decode_action(&[OP_WEAR, 3, 0]),
            Some(Action::Gear(GearCommand::Wear { item: ItemId(3) }))
        );
        assert_eq!(decode_action(&[OP_MOUNT, 0, 0]), Some(Action::Mount));
        assert_eq!(
            decode_action(&[OP_PUT_AWAY, 0, 0]),
            Some(Action::Gear(GearCommand::PutAway))
        );
        assert_eq!(
            decode_action(&[OP_ENTER, HouseId::Garage.code(), 0]),
            Some(Action::Village(VillageCommand::Enter {
                house: HouseId::Garage
            }))
        );
        assert_eq!(decode_action(&[OP_ENTER, 99, 0]), None);
        assert_eq!(
            decode_action(&[OP_ENTER, HouseId::Accessories.code(), 0]),
            Some(Action::Village(VillageCommand::Enter {
                house: HouseId::Accessories
            }))
        );
        assert_eq!(
            decode_action(&[OP_PLANT, 4, 0]),
            Some(Action::Village(VillageCommand::Plant { plot: 4 }))
        );
        assert_eq!(
            decode_action(&[OP_DIG, 2, 0]),
            Some(Action::Village(VillageCommand::Dig { plot: 2 }))
        );
        assert_eq!(
            decode_action(&[OP_PAINT, 12, 4]),
            Some(Action::Village(VillageCommand::Paint {
                item: ItemId(12),
                paint: 4
            }))
        );
        assert_eq!(
            decode_action(&[OP_PLACE, 15, 8]),
            Some(Action::Village(VillageCommand::Place {
                item: ItemId(15),
                slot: 8
            }))
        );
        assert_eq!(
            decode_action(&[OP_ROTATE, 2, 0]),
            Some(Action::Village(VillageCommand::Rotate { slot: 2 }))
        );
        assert_eq!(decode_action(&[99, 1, 0]), None);
        assert_eq!(decode_action(&[OP_WEAR, 1]), None);
    }

    #[test]
    fn json_lists_every_item_and_what_is_out() {
        let mut world = World::new(1);
        let bag = item_by_key("bolsa_coracao").expect("in the catalog").id;
        world.gear.give(bag);
        let command = GearCommand::Wear { item: bag };
        let feedback = gear_feedback(command, world.apply_gear(command));
        let json = state_json(&world, None);
        assert_eq!(json.matches("\"key\":").count(), ITEMS.len());
        assert!(
            json.contains(
                r#""key":"bolsa_coracao","kind":"accessory","price":30,"owned":true,"out":true"#
            ),
            "{json}"
        );
        assert!(json.contains(r#""inside":null"#), "{json}");
        assert!(json.contains(r#""home":[null,"#), "{json}");
        assert!(json.contains(r#""paint":0,"level":0"#), "{json}");
        assert_eq!(feedback, done("worn", bag.0));
        assert!(gear_feedback(GearCommand::PutAway, Err(GearError::NoVehicle)).contains("refused"));
        assert!(
            village_feedback(VillageCommand::Leave, Err(VillageError::Outside)).contains("refused")
        );
    }
}
