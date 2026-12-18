//! Minas Gerais: 13 digits, municipality (3), order (6), establishment (2)
//! and 2 check digits.
//!
//! First check digit: insert a `0` after the municipality, weight the 12
//! digits alternately 1 and 2 from the left, add the digits of each
//! product, and take the distance to the next multiple of 10. Second: the
//! first 12 digits weighted 3, 2, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2;
//! remainder 0 or 1 gives 0, otherwise `11 - remainder`.

use crate::digits::{mod11, weighted_sum};

pub(super) const MASK: &str = "###.###.###/####";

fn first(d: &[u8]) -> u8 {
    let padded = d[..3].iter().chain(&[0]).chain(&d[3..11]);
    let sum: u32 = padded
        .enumerate()
        .map(|(i, &digit)| {
            let product = u32::from(digit) * if i % 2 == 0 { 1 } else { 2 };
            product / 10 + product % 10
        })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

fn second(d: &[u8]) -> u8 {
    mod11(weighted_sum(d, &[3, 2, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2]))
}

pub(super) fn generate(random: &mut dyn FnMut(usize) -> Vec<u8>) -> Vec<u8> {
    let mut digits = random(11);
    digits.push(first(&digits));
    digits.push(second(&digits));
    digits
}

pub(super) fn is_valid(d: &[u8]) -> bool {
    d.len() == 13 && d[11] == first(d) && d[12] == second(&d[..12])
}
