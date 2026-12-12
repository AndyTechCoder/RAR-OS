//! Binary32 words without enabling a floating-point execution context.
#![forbid(unsafe_code)]
use super::super::{Error, Result};

const FRACTION: u32 = (1 << 23) - 1;

/// Every admitted M7 estimate is an exact integer with at most 20 bits.
/// Normalize it so the leading one falls in the implicit significand bit.
pub(super) fn accuracy(meters: u32) -> Result<i32> {
    if !(1..=1_000_000).contains(&meters) {
        return Err(Error::Bounds);
    }
    let exponent = 31 - meters.leading_zeros();
    let fraction = (meters << (23 - exponent)) & FRACTION;
    Ok((((127 + exponent) << 23) | fraction) as i32)
}

/// Truncate, including signed subnormals, and saturate at i32 bounds.
pub(super) fn to_int(raw: i32) -> i32 {
    let word = raw as u32;
    let power = (word >> 23) & 255;
    let fraction = word & FRACTION;
    if power < 127 || (power == 255 && fraction != 0) {
        return 0;
    }
    if power >= 127 + 31 {
        return if raw < 0 { i32::MIN } else { i32::MAX };
    }
    let mantissa = (1 << 23) | fraction;
    let amount = if power >= 150 {
        mantissa << (power - 150)
    } else {
        mantissa >> (150 - power)
    } as i32;
    if raw < 0 { -amount } else { amount }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_admitted_radius_is_exact() {
        for meters in 1..=1_000_000 {
            let raw = accuracy(meters).unwrap();
            assert_eq!(raw as u32, (meters as f32).to_bits());
            assert_eq!(to_int(raw), meters as i32);
        }
        for invalid in [0, 1_000_001, u32::MAX] {
            assert_eq!(accuracy(invalid), Err(Error::Bounds));
        }
    }

    #[test]
    fn conversion_agrees_with_independent_native_float_operations() {
        let compare = |bits: u32| {
            assert_eq!(
                to_int(bits as i32),
                f32::from_bits(bits) as i32,
                "{bits:08x}"
            )
        };
        for power in 0..512 {
            for tail in [0, 1, 2, 0x400000, 0x7ffffe, 0x7fffff] {
                compare((power << 23) | tail);
            }
        }
        for n in [
            0.,
            -0.,
            0.999,
            19.875,
            -19.875,
            2147483520.,
            2147483648.,
            -2147483648.,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ] {
            compare(n.to_bits());
        }
        let mut bits = 0x6237_a72bu32;
        for _ in 0..131072 {
            bits = bits.wrapping_mul(1664525).wrapping_add(1013904223);
            compare(bits);
        }
    }
}
