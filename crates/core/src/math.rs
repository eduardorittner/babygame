//! Integer math helpers.

/// Floor of the square root, by the digit-by-digit method: exactly 32
/// iterations for any input, no floats, no data-dependent loop bound.
pub fn isqrt_u64(value: u64) -> u64 {
    let mut remainder = value;
    let mut root: u64 = 0;
    let mut bit: u64 = 1 << 62;
    for _ in 0..32 {
        if remainder >= root + bit {
            remainder -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    // Postconditions: root is the floor of the square root.
    assert!(root * root <= value);
    assert!((root + 1)
        .checked_mul(root + 1)
        .is_none_or(|next| next > value));
    root
}

/// Squared horizontal distance, widened so it cannot overflow.
pub fn distance_squared_xz(ax: i32, az: i32, bx: i32, bz: i32) -> i64 {
    let dx = i64::from(ax) - i64::from(bx);
    let dz = i64::from(az) - i64::from(bz);
    dx * dx + dz * dz
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isqrt_exhaustive_small() {
        for value in 0..100_000u64 {
            let root = isqrt_u64(value);
            assert!(root * root <= value && (root + 1) * (root + 1) > value);
        }
    }

    #[test]
    fn isqrt_edges() {
        assert_eq!(isqrt_u64(u64::MAX), u64::from(u32::MAX));
        assert_eq!(isqrt_u64(1 << 62), 1 << 31);
        assert_eq!(isqrt_u64(20_000), 141);
    }
}
