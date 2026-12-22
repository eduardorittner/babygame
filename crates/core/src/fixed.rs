//! Fixed-point 3D vectors. A direction is a `Vec3` of length `ONE`.
//!
//! Every operation widens to i64 before multiplying, and every division
//! truncates toward zero, which Rust defines identically on every target.

use crate::constants::{ONE, ORTHOGONAL_TOLERANCE, UNIT_LENGTH_TOLERANCE};
use crate::math::isqrt_u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vec3 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// Inputs to `normalize_wide` stay below this, so squares sum within u64.
const WIDE_COMPONENT_MAX: i64 = 1 << 30;

impl Vec3 {
    pub const UP: Vec3 = Vec3 { x: 0, y: ONE, z: 0 };
    pub const RIGHT: Vec3 = Vec3 { x: ONE, y: 0, z: 0 };

    pub fn dot(self, other: Vec3) -> i64 {
        i64::from(self.x) * i64::from(other.x)
            + i64::from(self.y) * i64::from(other.y)
            + i64::from(self.z) * i64::from(other.z)
    }

    /// Cross product, rescaled so two unit inputs give a result of length
    /// at most `ONE`.
    pub fn cross(self, other: Vec3) -> Vec3 {
        let (ax, ay, az) = (i64::from(self.x), i64::from(self.y), i64::from(self.z));
        let (bx, by, bz) = (i64::from(other.x), i64::from(other.y), i64::from(other.z));
        let one = i64::from(ONE);
        Vec3 {
            x: ((ay * bz - az * by) / one) as i32,
            y: ((az * bx - ax * bz) / one) as i32,
            z: ((ax * by - ay * bx) / one) as i32,
        }
    }

    pub fn length(self) -> i64 {
        isqrt_u64(self.dot(self) as u64) as i64
    }

    pub fn is_unit(self) -> bool {
        (self.length() - i64::from(ONE)).abs() <= UNIT_LENGTH_TOLERANCE
    }

    pub fn is_orthogonal_to(self, other: Vec3) -> bool {
        (self.dot(other) / i64::from(ONE)).abs() <= ORTHOGONAL_TOLERANCE
    }

    pub fn normalize(self) -> Vec3 {
        normalize_wide(i64::from(self.x), i64::from(self.y), i64::from(self.z))
    }

    /// The part of `self` perpendicular to the unit vector `normal`,
    /// normalized: the direction `self` points along the surface.
    pub fn tangent_to(self, normal: Vec3) -> Vec3 {
        assert!(normal.is_unit());
        let along = self.dot(normal) / i64::from(ONE);
        let one = i64::from(ONE);
        let result = normalize_wide(
            i64::from(self.x) - i64::from(normal.x) * along / one,
            i64::from(self.y) - i64::from(normal.y) * along / one,
            i64::from(self.z) - i64::from(normal.z) * along / one,
        );
        assert!(result.is_orthogonal_to(normal));
        result
    }
}

/// Inputs are scaled up until their largest component reaches this, so the
/// rounding of the square root (at most 1) is tiny relative to the length.
const NORMALIZE_COMPONENT_MIN: i64 = 1 << 28;

/// Normalizes a vector given with wide components. The input must not be
/// (close to) zero: that would be a bug in the caller, so it is asserted.
pub fn normalize_wide(x: i64, y: i64, z: i64) -> Vec3 {
    assert!(x.abs() < WIDE_COMPONENT_MAX);
    assert!(y.abs() < WIDE_COMPONENT_MAX);
    assert!(z.abs() < WIDE_COMPONENT_MAX);
    assert!(
        x.abs().max(y.abs()).max(z.abs()) >= i64::from(ONE) / 1024,
        "normalizing a near-zero vector"
    );
    // Doubling all components keeps the direction exact. Bounded: the
    // smallest allowed input needs about 14 doublings.
    let (mut x, mut y, mut z) = (x, y, z);
    for _ in 0..32 {
        if x.abs().max(y.abs()).max(z.abs()) >= NORMALIZE_COMPONENT_MIN {
            break;
        }
        x *= 2;
        y *= 2;
        z *= 2;
    }
    assert!(x.abs().max(y.abs()).max(z.abs()) >= NORMALIZE_COMPONENT_MIN);
    let length = isqrt_u64((x * x + y * y + z * z) as u64) as i64;
    let one = i64::from(ONE);
    let result = Vec3 {
        x: (x * one / length) as i32,
        y: (y * one / length) as i32,
        z: (z * one / length) as i32,
    };
    assert!(result.is_unit());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_gives_unit_length() {
        let max = (1 << 29) - 1;
        for (x, y, z) in [
            (1_000_000, 0, 0),
            (3_000_000, 4_000_000, 0),
            (-7_000_000, 2, 9),
            (max, -max, max),
        ] {
            assert!(normalize_wide(x, y, z).is_unit());
        }
        // Short inputs are the hard case: the square root's rounding is
        // large relative to them unless they are scaled up first.
        let short = i64::from(ONE) / 1024;
        for (x, y, z) in [(short, 0, 0), (short, short / 3, -short / 7), (short, 1, 1)] {
            assert!(normalize_wide(x, y, z).is_unit());
        }
    }

    #[test]
    fn cross_of_axes() {
        let forward = Vec3 {
            x: 0,
            y: 0,
            z: -ONE,
        };
        // forward x up = right, for a right-handed system with y up.
        assert_eq!(forward.cross(Vec3::UP), Vec3::RIGHT);
    }

    #[test]
    fn tangent_is_perpendicular() {
        let normal = Vec3 {
            x: ONE,
            y: ONE,
            z: 0,
        }
        .normalize();
        let tangent = Vec3::UP.tangent_to(normal);
        assert!(tangent.is_unit());
        assert!(tangent.is_orthogonal_to(normal));
    }
}
