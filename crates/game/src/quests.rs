//! The quest menu's bridge. The menu itself is HTML (`web/babygame_quests.js`):
//! iOS only opens the on-screen keyboard for a real text field, and the
//! browser's fonts draw any title ("lavar a louça 🍽️"). This module only
//! carries data: menu actions in, as core commands; the quest list out, as
//! JSON. The rules (limits, rewards) are all in `babygame_core::quest`.
//!
//! Actions arrive as bytes: op u8 | quest id u32 LE | stars u8 | title UTF-8.
//! Ops: 1 add, 2 edit, 3 complete, 4 delete.
//!
//! On desktop there is no menu: the quests still load and save, but nothing
//! shows them.

use babygame_core::quest::QuestLog;
use babygame_core::{
    Driver, QuestCommand, QuestError, QuestId, QuestOutcome, QuestTitle, Stars, Storage,
};

/// Room for an action with a title well past the limit, so an over-long
/// title arrives whole and is refused by the core with a clear reason.
const ACTION_BYTES_MAX: usize = 1024;
/// Actions handled per frame. A person taps far slower; the bound keeps
/// the frame loop bounded whatever the page sends.
const ACTIONS_PER_FRAME_MAX: u32 = 8;

const OP_ADD: u8 = 1;
const OP_EDIT: u8 = 2;
const OP_COMPLETE: u8 = 3;
const OP_DELETE: u8 = 4;

/// What the menu shows after an action.
enum Feedback {
    None,
    Done(QuestOutcome),
    Refused(QuestError),
    /// The action was applied, but storage refused the save.
    NotSaved(QuestOutcome),
}

pub struct QuestMenu {
    buffer: Box<[u8; ACTION_BYTES_MAX]>,
}

impl QuestMenu {
    pub fn new(driver: &Driver) -> QuestMenu {
        let menu = QuestMenu {
            buffer: Box::new([0; ACTION_BYTES_MAX]),
        };
        show(&driver.world().quests, Feedback::None);
        menu
    }

    /// Shows the quests again, as they are now.
    pub fn refresh(&self, driver: &Driver) {
        show(&driver.world().quests, Feedback::None);
    }

    /// True while the menu covers the game: the game ignores input then.
    pub fn is_open(&self) -> bool {
        imp::is_open()
    }

    /// Applies the actions the menu sent since the last frame.
    pub fn update(&mut self, driver: &mut Driver, storage: &mut impl Storage) {
        for _ in 0..ACTIONS_PER_FRAME_MAX {
            let Some(length) = imp::poll(&mut self.buffer[..]) else {
                return;
            };
            let Some(command) = decode_action(&self.buffer[..length]) else {
                // Only a mismatched JS and wasm build could send this.
                continue;
            };
            let saves_failed = driver.stats().saves_failed;
            let feedback = match command.and_then(|command| driver.apply(command, storage)) {
                Err(error) => Feedback::Refused(error),
                Ok(outcome) if driver.stats().saves_failed > saves_failed => {
                    Feedback::NotSaved(outcome)
                }
                Ok(outcome) => Feedback::Done(outcome),
            };
            show(&driver.world().quests, feedback);
        }
    }
}

/// `None` if the bytes are not an action at all; `Some(Err)` if they are,
/// but the title or stars break the core's rules.
fn decode_action(bytes: &[u8]) -> Option<Result<QuestCommand, QuestError>> {
    if bytes.len() < 6 {
        return None;
    }
    let id = QuestId(u32::from_le_bytes(bytes[1..5].try_into().ok()?));
    let stars = || Stars::new(bytes[5]);
    let title = || {
        let text = std::str::from_utf8(&bytes[6..]).map_err(|_| QuestError::TitleInvalid)?;
        QuestTitle::new(text)
    };
    let command = match bytes[0] {
        OP_ADD => title().and_then(|title| {
            Ok(QuestCommand::Add {
                title,
                stars: stars()?,
            })
        }),
        OP_EDIT => title().and_then(|title| {
            Ok(QuestCommand::Edit {
                id,
                title,
                stars: stars()?,
            })
        }),
        OP_COMPLETE => Ok(QuestCommand::Complete { id }),
        OP_DELETE => Ok(QuestCommand::Delete { id }),
        _ => return None,
    };
    Some(command)
}

fn show(log: &QuestLog, feedback: Feedback) {
    imp::show(state_json(log, feedback).as_bytes());
}

/// The menu's whole state. Titles need only `"` and `\` escaped: the core
/// refuses control characters.
fn state_json(log: &QuestLog, feedback: Feedback) -> String {
    // The land opens with stars: which areas are open, and how many
    // stars the next one still needs.
    let missing = babygame_core::land::stars_to_next_section(log.stars_earned)
        .map_or("null".to_owned(), |stars| stars.to_string());
    let mut json = format!(
        "{{\"coins\":{},\"completed\":{},\"area\":{},\"areas\":{},\"stars_missing\":{missing},\"quests\":[",
        log.coins,
        log.quests_completed,
        babygame_core::land::sections_unlocked(log.stars_earned),
        babygame_core::constants::SECTIONS_COUNT
    );
    for (index, quest) in log.quests().enumerate() {
        let title = quest
            .title
            .as_str()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        json.push_str(if index == 0 { "" } else { "," });
        json.push_str(&format!(
            "{{\"id\":{},\"stars\":{},\"reward\":{},\"title\":\"{title}\"}}",
            quest.id.0,
            quest.stars.get(),
            quest.stars.reward_coins(),
        ));
    }
    json.push_str("],\"feedback\":");
    json.push_str(&match feedback {
        Feedback::None => "null".to_owned(),
        Feedback::Done(outcome) => outcome_json(outcome, true),
        Feedback::NotSaved(outcome) => outcome_json(outcome, false),
        Feedback::Refused(error) => format!(
            "{{\"kind\":\"refused\",\"message\":\"{}\"}}",
            message(error)
        ),
    });
    json.push('}');
    json
}

fn outcome_json(outcome: QuestOutcome, saved: bool) -> String {
    let (kind, reward) = match outcome {
        QuestOutcome::Added { .. } => ("added", 0),
        QuestOutcome::Edited => ("edited", 0),
        QuestOutcome::Completed { reward_coins } => ("completed", reward_coins),
        QuestOutcome::Deleted => ("deleted", 0),
    };
    format!("{{\"kind\":\"{kind}\",\"reward\":{reward},\"saved\":{saved}}}")
}

fn message(error: QuestError) -> &'static str {
    match error {
        QuestError::TitleEmpty => "Dá um nome pra missão primeiro, baby.",
        QuestError::TitleTooLong => "Eita, esse nome ficou grandão. Tenta um mais curtinho.",
        QuestError::TitleInvalid => "Esse nome tem umas letrinhas que não dá pra salvar.",
        QuestError::StarsInvalid => "Escolhe 1, 2 ou 3 estrelas.",
        QuestError::Full => "Sua lista tá cheinha! Termina ou apaga uma missão antes.",
        QuestError::UnknownQuest => "Essa missão já sumiu.",
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Hands the menu its state as UTF-8 JSON.
        fn babygame_quests_show(pointer: *const u8, length: u32);
        /// Copies the oldest queued action into the buffer and returns its
        /// length; 0 if none is queued, -1 if it did not fit (dropped).
        fn babygame_quests_poll(pointer: *mut u8, capacity: u32) -> i32;
        /// 1 while the menu is open.
        fn babygame_quests_is_open() -> u32;
    }

    /// gl.js compares this with the plugin's declared version at startup.
    #[no_mangle]
    pub extern "C" fn babygame_quests_crate_version() -> u32 {
        1
    }

    pub fn show(json: &[u8]) {
        // SAFETY: the JS side only reads `length` bytes from `pointer`
        // during the call.
        unsafe { babygame_quests_show(json.as_ptr(), json.len() as u32) }
    }

    pub fn poll(buffer: &mut [u8]) -> Option<usize> {
        // SAFETY: the JS side writes at most `capacity` bytes into the
        // buffer, which lives for the whole call.
        let result = unsafe { babygame_quests_poll(buffer.as_mut_ptr(), buffer.len() as u32) };
        match usize::try_from(result) {
            Ok(0) | Err(_) => None,
            Ok(length) => Some(length.min(buffer.len())),
        }
    }

    pub fn is_open() -> bool {
        // SAFETY: no arguments, no memory shared.
        unsafe { babygame_quests_is_open() == 1 }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    pub fn show(_json: &[u8]) {}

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

    fn action(op: u8, id: u32, stars: u8, title: &str) -> Vec<u8> {
        let mut bytes = vec![op];
        bytes.extend(id.to_le_bytes());
        bytes.push(stars);
        bytes.extend(title.as_bytes());
        bytes
    }

    #[test]
    fn actions_decode_into_commands() {
        let add = decode_action(&action(OP_ADD, 0, 3, " lavar a louça ")).expect("an action");
        let QuestCommand::Add { title, stars } = add.expect("valid") else {
            panic!("not an add");
        };
        assert_eq!((title.as_str(), stars.get()), ("lavar a louça", 3));
        assert_eq!(
            decode_action(&action(OP_COMPLETE, 7, 0, "")),
            Some(Ok(QuestCommand::Complete { id: QuestId(7) }))
        );
        assert_eq!(
            decode_action(&action(OP_ADD, 0, 4, "x")),
            Some(Err(QuestError::StarsInvalid))
        );
        assert_eq!(
            decode_action(&action(OP_ADD, 0, 1, "   ")),
            Some(Err(QuestError::TitleEmpty))
        );
        assert_eq!(decode_action(&[OP_ADD, 0]), None);
        assert_eq!(decode_action(&action(9, 0, 1, "x")), None);
    }

    #[test]
    fn titles_are_escaped_in_the_json() {
        let mut log = QuestLog::new();
        let title = QuestTitle::new(r#"say "hi" \o/"#).expect("valid");
        let stars = Stars::new(2).expect("valid");
        log.apply(QuestCommand::Add { title, stars })
            .expect("added");
        let json = state_json(&log, Feedback::None);
        assert!(json.contains(r#""title":"say \"hi\" \\o/""#), "{json}");
        assert!(json.contains(r#""reward":25"#), "{json}");
    }
}
