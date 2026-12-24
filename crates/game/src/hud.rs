//! The words over the game: news (an area opening, take-off, the bunny
//! found, a lap), the lap clock, hints, a note when the save could not be
//! used, and the creative-mode tag. On the web they are HTML
//! (`web/babygame_ui.js`), in the menus' rounded font; on desktop, plain
//! text on the canvas.

use babygame_core::constants::TICKS_PER_SECOND;
use babygame_core::{land, BootOutcome, Driver, Flight, Frame, World};

/// How long news stays on screen, in seconds of `get_time`.
const NEWS_SECONDS: f64 = 4.0;
/// How long the note about the save shows, in ticks of play.
const NOTE_TICKS: u64 = TICKS_PER_SECOND as u64 * 5;

pub struct Hud {
    /// Open areas as of the last frame, to notice one opening.
    sections_seen: Option<u8>,
    /// The latest news and until when (`get_time`) it shows.
    news: Option<(String, f64)>,
    creative: bool,
    /// What was last shown, to skip unchanged frames.
    shown: String,
}

impl Hud {
    pub fn new(creative: bool) -> Hud {
        Hud {
            sections_seen: None,
            news: None,
            creative,
            shown: String::new(),
        }
    }

    /// Call once a frame, after drawing the scene.
    pub fn update(&mut self, driver: &Driver, frame: &Frame) {
        let world = driver.world();
        self.note_news(world, frame);
        let note = boot_note(driver).filter(|_| world.tick < NOTE_TICKS);
        let lines = self.lines(world);
        let json = format!(
            "{{\"creative\":{},\"note\":{},\"lines\":[{}]}}",
            self.creative,
            note.map_or("null".to_owned(), quoted),
            lines
                .iter()
                .map(|line| quoted(line))
                .collect::<Vec<_>>()
                .join(",")
        );
        if json != self.shown {
            imp::show(&json);
            self.shown = json;
        }
        imp::draw(self.creative, note, &lines);
    }

    fn note_news(&mut self, world: &World, frame: &Frame) {
        let mut say = |text: String| {
            self.news = Some((text, macroquad::time::get_time() + NEWS_SECONDS));
        };
        let unlocked = world.sections_unlocked();
        if self.sections_seen.is_some_and(|seen| unlocked > seen) {
            say(format!("Área {unlocked} liberada, baby! Vai explorar!"));
        }
        self.sections_seen = Some(unlocked);
        if frame.took_off {
            say("Decolou! Voa, baby!".to_owned());
        }
        if frame.found_bunny {
            say("Você achou um coelhinho! Agora ele é seu.".to_owned());
        }
        if let Some(ticks) = frame.lap_ticks {
            let record = if ticks == world.track.best_lap_ticks {
                " Recorde!"
            } else {
                ""
            };
            say(format!("Volta em {}!{record}", seconds(ticks)));
        }
    }

    /// The centered lines near the top, most recent news first.
    fn lines(&self, world: &World) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some((text, until)) = &self.news {
            if macroquad::time::get_time() < *until {
                lines.push(text.clone());
            }
        }
        let track = &world.track;
        if let Some(lap) = track.lap.filter(|lap| lap.direction != 0) {
            let now = (world.tick - lap.start_tick) as u32;
            let mut clock = format!("volta: {}", seconds(now));
            if track.best_lap_ticks > 0 {
                clock.push_str(&format!(" · recorde: {}", seconds(track.best_lap_ticks)));
            }
            lines.push(clock);
        }
        let player = &world.player;
        let in_a_plane = player.riding
            && world
                .gear
                .vehicle
                .and_then(|vehicle| vehicle.item.item())
                .and_then(|item| item.vehicle)
                .is_some_and(|stats| stats.flies);
        if in_a_plane && player.flight == Flight::Landed && land::on_runway(player.position) {
            lines.push("Acelera tudo na pista pra decolar!".to_owned());
        }
        let unlocked = world.sections_unlocked();
        if world.inside.is_none() && land::at_border(player.position, unlocked) {
            if let Some(missing) = land::stars_to_next_section(world.quests.stars_earned) {
                let (verb, plural) = if missing == 1 { ("", "") } else { ("m", "s") };
                lines.push(format!(
                    "Daqui pra frente ainda tá fechadinho! Falta{verb} {missing} estrelinha{plural} de missões."
                ));
            }
        }
        lines
    }
}

fn boot_note(driver: &Driver) -> Option<&'static str> {
    match driver.boot_outcome() {
        BootOutcome::SaveRejected(_) => {
            Some("O save tava estragado ou velhinho, então começamos um jogo novo.")
        }
        BootOutcome::StorageFailed => Some("Esse navegador não deixa salvar o progresso."),
        BootOutcome::NewGame | BootOutcome::Loaded => None,
    }
}

/// Ticks as seconds with one decimal, Brazilian style: "8,4 s".
fn seconds(ticks: u32) -> String {
    let tenths = u64::from(ticks) * 10 / u64::from(TICKS_PER_SECOND);
    format!("{},{} s", tenths / 10, tenths % 10)
}

/// A JSON string. The text is the game's own, but escape anyway.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(target_arch = "wasm32")]
mod imp {
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Hands the page the words to show, as UTF-8 JSON.
        fn babygame_hud_show(pointer: *const u8, length: u32);
    }

    /// gl.js compares this with the plugin's declared version at startup.
    #[no_mangle]
    pub extern "C" fn babygame_hud_crate_version() -> u32 {
        1
    }

    pub fn show(json: &str) {
        // SAFETY: the JS side only reads `length` bytes from `pointer`
        // during the call.
        unsafe { babygame_hud_show(json.as_ptr(), json.len() as u32) }
    }

    /// The page draws them.
    pub fn draw(_creative: bool, _note: Option<&str>, _lines: &[String]) {}
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use macroquad::prelude::*;

    const TEXT: Color = Color::new(0.27, 0.11, 0.22, 1.0);
    const BACKING: Color = Color::new(1.0, 1.0, 1.0, 0.85);

    pub fn show(_json: &str) {}

    pub fn draw(creative: bool, note: Option<&str>, lines: &[String]) {
        let size = (screen_width().min(screen_height()) * 0.04).clamp(14.0, 22.0);
        let mut y = screen_height() * 0.16;
        let tags = creative.then_some("modo criativo").into_iter().chain(note);
        for (index, tag) in tags.enumerate() {
            label(
                tag,
                12.0,
                12.0 + size + index as f32 * size * 1.6,
                size * 0.8,
            );
        }
        for line in lines {
            let width = measure_text(line, None, size as u16, 1.0).width;
            label(line, (screen_width() - width) / 2.0, y, size);
            y += size * 1.7;
        }
    }

    fn label(text: &str, x: f32, baseline: f32, size: f32) {
        let width = measure_text(text, None, size as u16, 1.0).width;
        draw_rectangle(x - 8.0, baseline - size, width + 16.0, size * 1.4, BACKING);
        draw_text(text, x, baseline, size, TEXT);
    }
}
