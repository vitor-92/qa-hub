//! São Paulo, industry and commerce: 12 digits `NNNNNNNN D NN D`.
//!
//! First check digit (9th position): digits 1-8 weighted 1, 3, 4, 5, 6, 7,
//! 8, 10. Second (12th): digits 1-11 weighted 3, 2, 10, 9, 8, 7, 6, 5, 4,
//! 3, 2. Each is the rightmost digit of `sum mod 11`. Rural producer
//! numbers (starting with `P`) are not supported.

use crate::digits::weighted_sum;

pub(super) const MASK: &str = "###.###.###.###";

fn first(d: &[u8]) -> u8 {
    (weighted_sum(d, &[1, 3, 4, 5, 6, 7, 8, 10]) % 11 % 10) as u8
}

fn second(d: &[u8]) -> u8 {
    (weighted_sum(d, &[3, 2, 10, 9, 8, 7, 6, 5, 4, 3, 2]) % 11 % 10) as u8
}

pub(super) fn generate(random: &mut dyn FnMut(usize) -> Vec<u8>) -> Vec<u8> {
    let mut digits = random(8);
    digits.push(first(&digits));
    digits.extend(random(2));
    digits.push(second(&digits));
    digits
}

pub(super) fn is_valid(d: &[u8]) -> bool {
    d.len() == 12 && d[8] == first(&d[..8]) && d[11] == second(&d[..11])
}
