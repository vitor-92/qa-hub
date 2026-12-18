//! Rio de Janeiro: 8 digits `NNNNNNN D`. Digits 1-7 weighted 2, 7, 6, 5,
//! 4, 3, 2; remainder 0 or 1 gives 0, otherwise `11 - remainder`.

use crate::digits::{mod11, weighted_sum};

pub(super) const MASK: &str = "##.###.##-#";

fn check(d: &[u8]) -> u8 {
    mod11(weighted_sum(d, &[2, 7, 6, 5, 4, 3, 2]))
}

pub(super) fn generate(random: &mut dyn FnMut(usize) -> Vec<u8>) -> Vec<u8> {
    let mut digits = random(7);
    digits.push(check(&digits));
    digits
}

pub(super) fn is_valid(d: &[u8]) -> bool {
    d.len() == 8 && d[7] == check(&d[..7])
}
