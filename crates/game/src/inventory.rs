//! The inventory menu's bridge, like `quests.rs`. The menu is HTML
//! (`web/babygame_inventory.js`); this module carries its taps in as core
//! commands and the gear out as JSON. The rules (what can be worn, where a
//! vehicle parks, who can mount) are in `babygame_core::gear` and `World`.
//!
//! Actions arrive as two bytes: op u8 | item id u8.
//! Ops: 1 wear, 2 take off, 3 summon, 4 put away, 5 mount or dismount.
//!
//! The menu also shows a "get on" / "get off" button over the game. Its
//! state (hidden, can mount, riding) changes as she walks, so it is sent
//! only when it changes, not with every frame.
//!
//! On desktop there is no menu: the gear still loads and saves, and F gets
//! on and off a vehicle (see `platform.rs`).

use babygame_core::gear::{ItemId, ITEMS};
use babygame_core::{Driver, GearCommand, GearError, GearOutcome, ItemKind, Storage, World};

const ACTION_BYTES: usize = 2;
/// Actions handled per frame: far more than taps, still bounded.
const ACTIONS_PER_FRAME_MAX: u32 = 8;

const OP_WEAR: u8 = 1;
const OP_TAKE_OFF: u8 = 2;
const OP_SUMMON: u8 = 3;
const OP_PUT_AWAY: u8 = 4;
const OP_MOUNT: u8 = 5;

/// The mount button: 0 hidden, 1 "get on", 2 "get off".
const MOUNT_HIDDEN: u32 = 0;
const MOUNT_CAN: u32 = 1;
const MOUNT_RIDING: u32 = 2;

pub struct InventoryMenu {
    mount_shown: Option<u32>,
}

/// What a frame of menu taps asks of the game, besides gear commands.
#[derive(Default)]
pub struct Requests {
    /// The mount button was tapped: the next input carries `mount`.
    pub mount: bool,
}

impl InventoryMenu {
    pub fn new(driver: &Driver) -> InventoryMenu {
        show(driver.world(), None);
        InventoryMenu { mount_shown: None }
    }

    pub fn is_open(&self) -> bool {
        imp::is_open()
    }

    /// Applies the actions the menu sent since the last frame.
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
            let command = match action {
                Action::Mount => {
                    requests.mount = true;
                    continue;
                }
                Action::Gear(command) => command,
            };
            let saves_failed = driver.stats().saves_failed;
            let result = driver.apply_gear(command, storage);
            let saved = driver.stats().saves_failed == saves_failed;
            show(driver.world(), Some((command, result, saved)));
        }
        requests
    }

    /// Keeps the mount button in step with the world. Call once a frame.
    pub fn sync_mount_button(&mut self, world: &World) {
        let state = if world.player.riding {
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
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Gear(GearCommand),
    Mount,
}

fn decode_action(bytes: &[u8]) -> Option<Action> {
    let [op, id] = bytes.try_into().ok()?;
    let item = ItemId(id);
    let command = match op {
        OP_WEAR => GearCommand::Wear { item },
        OP_TAKE_OFF => GearCommand::TakeOff { item },
        OP_SUMMON => GearCommand::Summon { item },
        OP_PUT_AWAY => GearCommand::PutAway,
        OP_MOUNT => return Some(Action::Mount),
        _ => return None,
    };
    Some(Action::Gear(command))
}

type Applied = (GearCommand, Result<GearOutcome, GearError>, bool);

fn show(world: &World, applied: Option<Applied>) {
    imp::show(state_json(world, applied).as_bytes());
}

/// The menu's whole state. Keys come from the catalog: plain ASCII.
fn state_json(world: &World, applied: Option<Applied>) -> String {
    let gear = &world.gear;
    let mut json = String::from("{\"items\":[");
    for (index, item) in ITEMS.iter().enumerate() {
        let kind = match item.kind {
            ItemKind::Outfit => "outfit",
            ItemKind::Accessory => "accessory",
            ItemKind::Vehicle => "vehicle",
        };
        let out = gear.is_worn(item.id) || gear.vehicle.is_some_and(|v| v.item == item.id);
        json.push_str(if index == 0 { "" } else { "," });
        json.push_str(&format!(
            "{{\"id\":{},\"key\":\"{}\",\"kind\":\"{kind}\",\"owned\":{},\"out\":{out}}}",
            item.id.0,
            item.key,
            gear.owns(item.id),
        ));
    }
    json.push_str(&format!("],\"riding\":{},", world.player.riding));
    json.push_str("\"feedback\":");
    json.push_str(&match applied {
        None => "null".to_owned(),
        Some((_, Err(error), _)) => {
            format!(
                "{{\"kind\":\"refused\",\"message\":\"{}\"}}",
                message(error)
            )
        }
        Some((command, Ok(outcome), saved)) => {
            let (kind, item) = match (command, outcome) {
                (GearCommand::Summon { item }, _) => ("summoned", item.0),
                (GearCommand::Wear { item }, _) => ("worn", item.0),
                (GearCommand::TakeOff { item }, _) => ("taken_off", item.0),
                (GearCommand::PutAway, _) => ("put_away", 0),
            };
            format!("{{\"kind\":\"{kind}\",\"item\":{item},\"saved\":{saved}}}")
        }
    });
    json.push('}');
    json
}

fn message(error: GearError) -> &'static str {
    match error {
        GearError::UnknownItem => "Esse item não existe mais, baby.",
        GearError::NotOwned => "Você ainda não tem esse, baby.",
        GearError::WrongKind => "Esse não dá pra usar assim.",
        GearError::NotWorn => "Você já tirou esse.",
        GearError::Riding => "Desce do veículo primeiro, baby.",
        GearError::NoVehicle => "Não tem nenhum veículo por aqui.",
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Hands the menu its state as UTF-8 JSON.
        fn babygame_inventory_show(pointer: *const u8, length: u32);
        /// Sets the mount button: 0 hidden, 1 get on, 2 get off.
        fn babygame_inventory_show_mount(state: u32);
        /// Copies the oldest queued action into the buffer and returns its
        /// length; 0 if none is queued, -1 if it did not fit (dropped).
        fn babygame_inventory_poll(pointer: *mut u8, capacity: u32) -> i32;
        /// 1 while the menu is open.
        fn babygame_inventory_is_open() -> u32;
    }

    /// gl.js compares this with the plugin's declared version at startup.
    #[no_mangle]
    pub extern "C" fn babygame_inventory_crate_version() -> u32 {
        1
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
            decode_action(&[OP_WEAR, 3]),
            Some(Action::Gear(GearCommand::Wear { item: ItemId(3) }))
        );
        assert_eq!(decode_action(&[OP_MOUNT, 0]), Some(Action::Mount));
        assert_eq!(
            decode_action(&[OP_PUT_AWAY, 0]),
            Some(Action::Gear(GearCommand::PutAway))
        );
        assert_eq!(decode_action(&[9, 1]), None);
        assert_eq!(decode_action(&[OP_WEAR]), None);
    }

    #[test]
    fn json_lists_every_item_and_what_is_out() {
        let mut world = World::new(1);
        let dress = item_by_key("tutu_bailarina").expect("in the catalog").id;
        let command = GearCommand::Wear { item: dress };
        let result = world.apply_gear(command);
        let json = state_json(&world, Some((command, result, true)));
        assert_eq!(json.matches("\"key\":").count(), ITEMS.len());
        assert!(
            json.contains(r#""key":"tutu_bailarina","kind":"outfit","owned":true,"out":true"#),
            "{json}"
        );
        assert!(
            json.contains(r#""kind":"worn","item":2,"saved":true"#),
            "{json}"
        );
        let refused = (GearCommand::PutAway, Err(GearError::NoVehicle), true);
        assert!(state_json(&world, Some(refused)).contains("\"refused\""));
    }
}
