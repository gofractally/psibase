use psibase::services::token_types::Quantity;

pub fn sqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }

    let mut x = n >> (n.ilog2() / 2);
    let mut y = (x + n / x) / 2;

    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }

    x
}

pub fn mul_div(a: Quantity, b: Quantity, c: Quantity) -> Quantity {
    assert!(c.value > 0, "mul_div division by zero");
    let res = (a.value as u128 * b.value as u128) / (c.value as u128);
    u64::try_from(res).expect("mul_div overflow").into()
}
