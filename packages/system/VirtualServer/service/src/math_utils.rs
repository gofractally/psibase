use psibase::services::token_types::{Decimal, Precision, Quantity};

pub const PPM: u128 = 1_000_000;

pub fn ratio_to_ppm(num: u64, den: u64) -> u128 {
    (num as u128 * PPM) / (den as u128)
}

// A BILLED QUANTITY NEVER WRAPS AND NEVER DROPS BITS SILENTLY. The
// packages' release build does not check arithmetic, so the rule is in the
// code, line by line: a sum, a product, a difference or a narrowing of
// billed quantities either cannot pass its type, and the line says by what
// bound, or goes through one of these, which fail the transaction with
// `<what> overflow` (`<what> underflow` for a difference below zero).

pub fn add_or_fail(a: u64, b: u64, what: &str) -> u64 {
    a.checked_add(b)
        .unwrap_or_else(|| psibase::abort_message(&format!("{what} overflow")))
}

pub fn mul_or_fail(a: u64, b: u64, what: &str) -> u64 {
    a.checked_mul(b)
        .unwrap_or_else(|| psibase::abort_message(&format!("{what} overflow")))
}

pub fn sub_or_fail(a: u64, b: u64, what: &str) -> u64 {
    a.checked_sub(b)
        .unwrap_or_else(|| psibase::abort_message(&format!("{what} underflow")))
}

/// A 128-bit figure as the 64 bits it is kept in.
pub fn narrow_or_fail(n: u128, what: &str) -> u64 {
    u64::try_from(n).unwrap_or_else(|_| psibase::abort_message(&format!("{what} overflow")))
}

pub fn ppm_to_pct(ppm: u64) -> Decimal {
    Decimal::new(Quantity::new(ppm), Precision::new(4).unwrap())
}
