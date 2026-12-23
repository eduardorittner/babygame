//! One tick's worth of player intent. Plain data: the platform turns
//! keyboard and touch into this, the tests generate it from a seed.

use crate::constants::INPUT_AXIS_MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// -100 (left) ..= 100 (right), percent of full speed.
    pub move_x: i8,
    /// -100 (away from camera) ..= 100 (toward camera).
    pub move_z: i8,
    /// Turns the camera to the right (negative: left), in hundredths of a
    /// radian (approximately: see `World::tick`). An amount, not a rate:
    /// the driver spreads it over the next ticks.
    pub turn: i8,
    /// Jump was pressed. Edge, not level: one press, one jump.
    pub jump: bool,
    /// Get on the vehicle nearby, or off the one she rides. An edge too.
    pub mount: bool,
}

impl Input {
    pub const IDLE: Input = Input {
        move_x: 0,
        move_z: 0,
        turn: 0,
        jump: false,
        mount: false,
    };

    /// For platform code: clamps raw axis values into the valid range, so
    /// a sloppy device reading can never break the core's preconditions.
    pub fn clamped(move_x: i32, move_z: i32, turn: i32, jump: bool, mount: bool) -> Input {
        let max = i32::from(INPUT_AXIS_MAX);
        let input = Input {
            move_x: move_x.clamp(-max, max) as i8,
            move_z: move_z.clamp(-max, max) as i8,
            turn: turn.clamp(-max, max) as i8,
            jump,
            mount,
        };
        input.assert_valid();
        input
    }

    pub fn assert_valid(&self) {
        assert!(self.move_x.unsigned_abs() <= INPUT_AXIS_MAX as u8);
        assert!(self.move_z.unsigned_abs() <= INPUT_AXIS_MAX as u8);
        assert!(self.turn.unsigned_abs() <= INPUT_AXIS_MAX as u8);
    }
}
