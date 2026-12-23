//! Quests: tasks the player does in the real world (the dishes, the trash),
//! written by the player herself and rated 1 to 3 stars by importance.
//! Completing one pays coins, more for more stars.
//!
//! The quest log is part of the `World` and of the save, and it is the part
//! the player would miss most: `Driver::apply` saves after every change.

use crate::constants::*;

/// Importance, 1 to `QUEST_STARS_MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stars(u8);

impl Stars {
    pub fn new(stars: u8) -> Result<Stars, QuestError> {
        if (1..=QUEST_STARS_MAX).contains(&stars) {
            Ok(Stars(stars))
        } else {
            Err(QuestError::StarsInvalid)
        }
    }

    pub fn get(self) -> u8 {
        self.0
    }

    pub fn reward_coins(self) -> u64 {
        QUEST_REWARD_COINS[usize::from(self.0) - 1]
    }
}

/// A quest's name: UTF-8, trimmed, not empty, at most
/// `QUEST_TITLE_BYTES_MAX` bytes, no control characters. Stored inline, so a
/// quest is plain fixed-size data.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct QuestTitle {
    bytes: [u8; QUEST_TITLE_BYTES_MAX],
    length: u8,
}

impl QuestTitle {
    /// Trims surrounding whitespace, then checks the rules above.
    pub fn new(text: &str) -> Result<QuestTitle, QuestError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(QuestError::TitleEmpty);
        }
        if text.len() > QUEST_TITLE_BYTES_MAX {
            return Err(QuestError::TitleTooLong);
        }
        if text.chars().any(char::is_control) {
            return Err(QuestError::TitleInvalid);
        }
        let mut bytes = [0; QUEST_TITLE_BYTES_MAX];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        let title = QuestTitle {
            bytes,
            length: text.len() as u8,
        };
        assert_eq!(title.as_str(), text);
        Ok(title)
    }

    /// For the save decoder: the bytes must already be a title exactly as
    /// `new` would store it, or they are rejected.
    pub fn from_stored(bytes: &[u8]) -> Result<QuestTitle, QuestError> {
        let text = core::str::from_utf8(bytes).map_err(|_| QuestError::TitleInvalid)?;
        let title = QuestTitle::new(text)?;
        if title.as_str() != text {
            return Err(QuestError::TitleInvalid);
        }
        Ok(title)
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..usize::from(self.length)])
            .expect("a title is valid UTF-8 by construction")
    }

    /// The stored form: the text, then zeros up to `QUEST_TITLE_BYTES_MAX`.
    pub fn padded_bytes(&self) -> &[u8; QUEST_TITLE_BYTES_MAX] {
        &self.bytes
    }

    pub fn len(&self) -> usize {
        usize::from(self.length)
    }

    pub fn is_empty(&self) -> bool {
        false
    }
}

impl core::fmt::Debug for QuestTitle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quest {
    pub id: QuestId,
    pub stars: Stars,
    pub title: QuestTitle,
}

/// What the player asked for. Titles and stars are already validated: the
/// shell builds them with `QuestTitle::new` and `Stars::new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestCommand {
    Add {
        title: QuestTitle,
        stars: Stars,
    },
    Edit {
        id: QuestId,
        title: QuestTitle,
        stars: Stars,
    },
    Complete {
        id: QuestId,
    },
    Delete {
        id: QuestId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestOutcome {
    Added { id: QuestId },
    Edited,
    Completed { reward_coins: u64 },
    Deleted,
}

/// Why a quest command or title was refused. These are operating errors
/// (the player's input, a stale menu), never bugs: a refused command leaves
/// the log unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestError {
    TitleEmpty,
    TitleTooLong,
    TitleInvalid,
    StarsInvalid,
    /// `QUESTS_MAX` quests are open already.
    Full,
    /// No open quest has this id (completed or deleted meanwhile).
    UnknownQuest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuestLog {
    /// Open quests in the order they were added, then unused slots.
    slots: [Option<Quest>; QUESTS_MAX],
    count: usize,
    /// Ids are never reused, so a stale menu can't complete the wrong quest.
    pub next_id: u32,
    pub coins: u64,
    pub quests_completed: u32,
    /// Stars of every quest completed: they open the land's areas
    /// (`land::sections_unlocked`).
    pub stars_earned: u32,
}

impl Default for QuestLog {
    fn default() -> QuestLog {
        QuestLog::new()
    }
}

impl QuestLog {
    pub fn new() -> QuestLog {
        QuestLog {
            slots: [None; QUESTS_MAX],
            count: 0,
            next_id: 1,
            coins: 0,
            quests_completed: 0,
            stars_earned: 0,
        }
    }

    /// For the save decoder: open quests in `slots[..count]`, the rest
    /// `None`. The result still has to pass `check`.
    pub fn from_slots(
        slots: [Option<Quest>; QUESTS_MAX],
        count: usize,
        next_id: u32,
        coins: u64,
        quests_completed: u32,
        stars_earned: u32,
    ) -> QuestLog {
        assert!(count <= QUESTS_MAX);
        QuestLog {
            slots,
            count,
            next_id,
            coins,
            quests_completed,
            stars_earned,
        }
    }

    /// The open quests, oldest first.
    pub fn quests(&self) -> impl Iterator<Item = &Quest> {
        self.slots[..self.count]
            .iter()
            .map(|slot| slot.as_ref().expect("slots before count are used"))
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn get(&self, id: QuestId) -> Option<&Quest> {
        self.quests().find(|quest| quest.id == id)
    }

    pub fn apply(&mut self, command: QuestCommand) -> Result<QuestOutcome, QuestError> {
        self.assert_invariants();
        let coins_before = self.coins;
        let outcome = match command {
            QuestCommand::Add { title, stars } => {
                if self.count == QUESTS_MAX {
                    return Err(QuestError::Full);
                }
                let id = QuestId(self.next_id);
                // 4 billion quests is beyond any lifetime: refusing is enough.
                self.next_id = self.next_id.checked_add(1).ok_or(QuestError::Full)?;
                self.slots[self.count] = Some(Quest { id, stars, title });
                self.count += 1;
                QuestOutcome::Added { id }
            }
            QuestCommand::Edit { id, title, stars } => {
                let index = self.index_of(id)?;
                self.slots[index] = Some(Quest { id, stars, title });
                QuestOutcome::Edited
            }
            QuestCommand::Complete { id } => {
                let quest = self.remove(self.index_of(id)?);
                let reward_coins = quest.stars.reward_coins();
                self.coins = self.coins.saturating_add(reward_coins);
                self.quests_completed = self.quests_completed.saturating_add(1);
                self.stars_earned = self
                    .stars_earned
                    .saturating_add(u32::from(quest.stars.get()));
                QuestOutcome::Completed { reward_coins }
            }
            QuestCommand::Delete { id } => {
                self.remove(self.index_of(id)?);
                QuestOutcome::Deleted
            }
        };
        self.assert_invariants();
        assert!(self.coins >= coins_before, "coins never go down");
        Ok(outcome)
    }

    fn index_of(&self, id: QuestId) -> Result<usize, QuestError> {
        self.quests()
            .position(|quest| quest.id == id)
            .ok_or(QuestError::UnknownQuest)
    }

    /// Removes a quest, keeping the others in order.
    fn remove(&mut self, index: usize) -> Quest {
        assert!(index < self.count);
        let quest = self.slots[index].expect("slots before count are used");
        self.slots.copy_within(index + 1..self.count, index);
        self.count -= 1;
        self.slots[self.count] = None;
        quest
    }

    pub fn check(&self) -> Result<(), &'static str> {
        if self.count > QUESTS_MAX {
            return Err("more quests than the limit");
        }
        if self.slots[..self.count].iter().any(Option::is_none)
            || self.slots[self.count..].iter().any(Option::is_some)
        {
            return Err("quest slots out of order");
        }
        // Ids are issued in increasing order and the list keeps the order
        // quests were added in, so ids strictly increase along it. That
        // also rules out duplicates, in one pass.
        let mut id_previous = 0;
        for quest in self.quests() {
            if quest.id.0 <= id_previous {
                return Err("quest ids out of order or repeated");
            }
            if quest.id.0 >= self.next_id {
                return Err("quest id was never issued");
            }
            if Stars::new(quest.stars.get()).is_err() {
                return Err("quest stars out of range");
            }
            id_previous = quest.id.0;
        }
        if self.next_id == 0 {
            return Err("next quest id is zero");
        }
        Ok(())
    }

    pub fn assert_invariants(&self) {
        if let Err(reason) = self.check() {
            panic!("quest log invariant broken: {reason}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(text: &str) -> QuestTitle {
        QuestTitle::new(text).expect("valid title")
    }

    fn add(log: &mut QuestLog, text: &str, stars: u8) -> QuestId {
        let command = QuestCommand::Add {
            title: title(text),
            stars: Stars::new(stars).expect("valid stars"),
        };
        match log.apply(command) {
            Ok(QuestOutcome::Added { id }) => id,
            other => panic!("add failed: {other:?}"),
        }
    }

    #[test]
    fn titles_are_trimmed_and_checked() {
        assert_eq!(title("  lavar a louça \n").as_str(), "lavar a louça");
        assert_eq!(QuestTitle::new("   "), Err(QuestError::TitleEmpty));
        assert_eq!(QuestTitle::new("a\u{7}b"), Err(QuestError::TitleInvalid));
        let longest = "é".repeat(QUEST_TITLE_BYTES_MAX / 2);
        assert_eq!(title(&longest).len(), QUEST_TITLE_BYTES_MAX);
        assert_eq!(
            QuestTitle::new(&format!("{longest}x")),
            Err(QuestError::TitleTooLong)
        );
        assert!(QuestTitle::from_stored(b" padded").is_err());
        assert!(QuestTitle::from_stored(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn stars_are_one_to_three_and_pay_more_for_more() {
        assert_eq!(Stars::new(0), Err(QuestError::StarsInvalid));
        assert_eq!(Stars::new(4), Err(QuestError::StarsInvalid));
        let rewards: Vec<u64> = (1..=3)
            .map(|s| Stars::new(s).expect("valid").reward_coins())
            .collect();
        assert!(rewards.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn completing_pays_the_reward_and_removes_the_quest() {
        let mut log = QuestLog::new();
        let dishes = add(&mut log, "dishes", 1);
        let trash = add(&mut log, "trash", 3);
        let laundry = add(&mut log, "laundry", 2);
        assert_eq!(
            log.apply(QuestCommand::Complete { id: trash }),
            Ok(QuestOutcome::Completed {
                reward_coins: QUEST_REWARD_COINS[2]
            })
        );
        assert_eq!(log.coins, QUEST_REWARD_COINS[2]);
        assert_eq!(log.quests_completed, 1);
        assert_eq!(log.stars_earned, 3);
        let left: Vec<QuestId> = log.quests().map(|q| q.id).collect();
        assert_eq!(left, [dishes, laundry], "order is kept");
        // A second tap on a stale menu must not pay twice.
        assert_eq!(
            log.apply(QuestCommand::Complete { id: trash }),
            Err(QuestError::UnknownQuest)
        );
        assert_eq!(log.coins, QUEST_REWARD_COINS[2]);
    }

    #[test]
    fn edit_and_delete() {
        let mut log = QuestLog::new();
        let id = add(&mut log, "dishes", 1);
        let edit = QuestCommand::Edit {
            id,
            title: title("all the dishes"),
            stars: Stars::new(2).expect("valid"),
        };
        assert_eq!(log.apply(edit), Ok(QuestOutcome::Edited));
        let quest = log.get(id).expect("still open");
        assert_eq!(
            (quest.title.as_str(), quest.stars.get()),
            ("all the dishes", 2)
        );
        assert_eq!(
            log.apply(QuestCommand::Delete { id }),
            Ok(QuestOutcome::Deleted)
        );
        assert!(log.is_empty());
        assert_eq!(log.coins, 0, "deleting pays nothing");
    }

    #[test]
    fn the_log_has_a_limit_and_ids_are_never_reused() {
        let mut log = QuestLog::new();
        let first = add(&mut log, "first", 1);
        for index in 1..QUESTS_MAX {
            add(&mut log, &format!("quest {index}"), 2);
        }
        let full = QuestCommand::Add {
            title: title("one too many"),
            stars: Stars::new(1).expect("valid"),
        };
        assert_eq!(log.apply(full), Err(QuestError::Full));
        log.apply(QuestCommand::Delete { id: first })
            .expect("delete");
        let again = add(&mut log, "first", 1);
        assert_ne!(again, first);
    }
}
