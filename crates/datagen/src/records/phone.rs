//! Phone numbers with a real area code (DDD) for the state.

use rand::{Rng, RngExt};

use crate::Uf;

fn ddd<R: Rng + ?Sized>(rng: &mut R, uf: Uf) -> u8 {
    let ddds = uf.info().ddds;
    ddds[rng.random_range(0..ddds.len())]
}

/// A mobile number: DDD, then 9 and eight digits, the first of them 6 to 9.
pub(crate) fn mobile<R: Rng + ?Sized>(rng: &mut R, uf: Uf, masked: bool) -> String {
    let ddd = ddd(rng, uf);
    let head = rng.random_range(6..=9);
    let rest = rng.random_range(0..10_000_000u32);
    let number = format!("9{head}{rest:07}");
    if masked {
        format!("({ddd}) {}-{}", &number[..5], &number[5..])
    } else {
        format!("{ddd}{number}")
    }
}

/// A landline: DDD and eight digits starting with 2 to 5.
pub(crate) fn landline<R: Rng + ?Sized>(rng: &mut R, uf: Uf, masked: bool) -> String {
    let ddd = ddd(rng, uf);
    let head = rng.random_range(2..=5);
    let rest = rng.random_range(0..10_000_000u32);
    let number = format!("{head}{rest:07}");
    if masked {
        format!("({ddd}) {}-{}", &number[..4], &number[4..])
    } else {
        format!("{ddd}{number}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_state_area_codes() {
        let mut rng = crate::test_rng(4);
        for _ in 0..50 {
            let phone = mobile(&mut rng, Uf::Rj, false);
            assert_eq!(phone.len(), 11);
            assert!(["21", "22", "24"].contains(&&phone[..2]), "{phone}");
            assert_eq!(&phone[2..3], "9");
        }
        let masked = landline(&mut rng, Uf::Df, true);
        assert!(masked.starts_with("(61) "), "{masked}");
        assert_eq!(masked.len(), "(61) 3333-4444".len());
    }
}
