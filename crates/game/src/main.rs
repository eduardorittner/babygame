//! Platform shell. Everything non-deterministic lives here: the real clock,
//! the touch screen, `localStorage`, and the renderer. It holds no game
//! rules; those are in `babygame-core`, which is tested natively and in wasm.

mod model;
mod platform;
mod render;
mod storage;

use babygame_core::Driver;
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

#[macroquad::main(window_conf)]
async fn main() {
    let mut storage = storage::DeviceStorage::new();
    let mut entropy = platform::DeviceEntropy;
    let mut clock = platform::DeviceClock;
    let mut input = platform::DeviceInput::new();

    let scene = render::Scene::new();
    let mut animation = render::Animation::default();
    let mut driver = Driver::boot(&mut storage, &mut entropy);
    loop {
        let frame = driver.frame(&mut clock, &mut input, &mut storage);
        render::draw(&scene, &mut animation, &driver, &frame, &input);
        next_frame().await;
    }
}
