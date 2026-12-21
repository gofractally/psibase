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
