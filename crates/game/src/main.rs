//! Platform shell. Everything non-deterministic lives here: the real clock,
//! the touch screen, `localStorage`, and the renderer. It holds no game
//! rules; those are in `babygame-core`, which is tested natively and in wasm.

mod geom;
mod hud;
mod inventory;
mod model;
mod palette;
mod platform;
mod quests;
mod render;
mod scenery;
mod storage;

use babygame_core::{Driver, Input, InputSource};
use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "babygame".to_owned(),
        window_width: 900,
        window_height: 600,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

struct NoInput;

impl InputSource for NoInput {
    fn poll(&mut self) -> Input {
        Input::IDLE
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut storage = storage::DeviceStorage::new();
    let mut entropy = platform::DeviceEntropy;
    let mut clock = platform::DeviceClock;
    let mut input = platform::DeviceInput::new();

    let scene = render::Scene::new();
    let mut animation = render::Animation::default();
    let mut driver = Driver::boot(&mut storage, &mut entropy);
    let creative = storage.is_creative();
    if creative {
        driver.unlock_everything(&mut storage);
    }
    let mut hud = hud::Hud::new(creative);
    let mut quest_menu = quests::QuestMenu::new(&driver);
    let mut inventory_menu = inventory::InventoryMenu::new();
    inventory_menu.send_thumbnails(&render::thumbnails(&scene));
    loop {
        let coins = driver.world().quests.coins;
        quest_menu.update(&mut driver, &mut storage);
        if inventory_menu.update(&mut driver, &mut storage).mount {
            input.request_mount();
        }
        let frame = if quest_menu.is_open() || inventory_menu.is_open() {
            // The menu covers the game: she stands still, and a thumb that
            // was on the joystick when the menu opened lets go of it.
            input.release();
            driver.frame(&mut clock, &mut NoInput, &mut storage)
        } else {
            driver.frame(&mut clock, &mut input, &mut storage)
        };
        let spots =
            (driver.world().inside == Some(babygame_core::HouseId::Home)).then(render::home_spots);
        inventory_menu.sync(driver.world(), spots);
        if driver.world().quests.coins != coins {
            // Spent in a shop: the quest menu shows the coins too.
            quest_menu.refresh(&driver);
        }
        render::draw(&scene, &mut animation, &driver, &frame, &input);
        hud.update(&driver, &frame);
        next_frame().await;
    }
}
