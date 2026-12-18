//! Direct tests: what a vector cannot express.

use super::bench::*;
use psibase::*;

/// A market of two precision-4 tokens made by alice, with bob funded.
pub fn world(chain: Chain) -> (Bench, AccountNumber, AccountNumber, u32, u32) {
    let mut b = Bench::new(chain);
    let (alice, bob) = (b.account("alice"), b.account("bob"));
    let (base, quote) = (b.token(4, true), b.token(4, true));
    b.fund(alice, base, 2_000_000_000);
    b.fund(alice, quote, 200_000_000_000);
    b.fund(bob, base, 1_000_000_000);
    b.fund(bob, quote, 100_000_000_000);
    (b, alice, bob, base, quote)
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pinned_pool_leg_moves_the_tokens_it_says(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b.create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000).id() as u32;
    b.sound();
    let (had_base, had_quote) = (b.spot(bob, base), b.spot(bob, quote));
    let t = b.take(bob, market, 0, 0, 1_000_000, ratio(801, 8), 0);
    assert_eq!((t.u64("base"), t.u64("quote"), t.u64("fee"), t.u64("levels")), (624_414, 62_480_414, 62_481, 0));
    assert_eq!(t.sent.len(), 2, "one transfer each way for the pool: {:#?}", t.sent);
    assert_eq!(b.spot(bob, base), had_base + 624_414);
    assert_eq!(b.spot(bob, quote), had_quote - 62_542_895);
    let p = b.pool(market);
    assert_eq!((p.x, p.y, p.fx, p.fy), (999_375_586, 100_062_480_414, 0, 62_481));
    b.sound();
    Ok(())
}
