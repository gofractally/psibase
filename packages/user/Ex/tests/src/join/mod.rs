//! THE JOIN: the exchange's client plugin and its terminal view, which so
//! far ran on mocks only, against the REAL `ex`, `ex+1` and `ex+2` on a
//! tester chain with the real token service.
//!
//! - [`rig`]: the chain and the mock kept in step, and the plugin's host
//!   played over the chain.
//! - [`wire`]: every query text the plugin sends, answered by the real
//!   query service and by the mock for the same state; every event as the
//!   chain emitted it against the mock's bytes; the service's `quote`
//!   against the plugin's.
//! - [`fold`]: the plugin over the real chain: its picture kept by the
//!   chain's events against a fresh read; every intent's bytes accepted and
//!   doing what the intent means; the page's queries as the plugin answers
//!   them over the chain and over the mock; the service's `quote` against
//!   the plugin's own.
//!
//! - [`names`]: a person whose name is hashed (its number does not give
//!   the spelling back) trades through the plugin over the chain.
//!
//! - [`package`]: the package as the tester installs it: the page, the
//!   client plugin and the terminal view answered from Files by `ex+1`.
//! - [`walk`]: a person trades on the chain through the terminal view,
//!   key by key.
//!
//! Run: `tests/run.sh join::` (the suite "ex join").

#[path = "../../../client-plugin/tests/common/mod.rs"]
#[allow(dead_code, unused_imports)]
pub mod played;
pub mod rig;

mod fold;
mod names;
mod package;
mod walk;
mod wire;

use ex_model as model;
use played::{limit, take};
use psibase::Chain;
use rig::Rig;

pub const ALICE: &str = "alice1";
pub const BOB: &str = "bob2";
/// (With a k: the rig's people are named for the model and the chain
/// alike, so their account numbers must rise as their names do, and by
/// the numbers of long account names a name in `c` is below one in `b`.
/// `tests/src/people.rs`; the rig refuses people that do not agree.)
pub const CAROL: &str = "karol3";
pub const PEOPLE: [&str; 3] = [ALICE, BOB, CAROL];

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Three people with three tokens in their balances and in the exchange.
pub struct World {
    pub rig: Rig,
    pub base: u32,
    pub quote: u32,
    pub other: u32,
}

impl World {
    /// Three tokens (4, 2 and 0 places) of the issuer; each person holds
    /// 500 000 000 atoms of each and has 1 000 000 000 in the exchange.
    pub fn new(chain: Chain) -> World {
        let mut rig = Rig::new(chain);
        for person in PEOPLE {
            rig.person(person);
        }
        let (base, quote, other) = (rig.token(4), rig.token(2), rig.token(0));
        for person in PEOPLE {
            for token in [base, quote, other] {
                rig.give(person, token, 1_500_000_000);
                rig.deposit(person, token, 1_000_000_000);
            }
        }
        World {
            rig,
            base,
            quote,
            other,
        }
    }

    /// With two markets made by carol: 1 (base/quote, 1 base atom = 2 quote
    /// atoms, fee 0.3%) and 2 (base/other, 2 base atoms = 1, fee 0.1%).
    pub fn with_markets(chain: Chain) -> World {
        let mut w = World::new(chain);
        let (base, quote, other) = (w.base, w.quote, w.other);
        w.rig
            .act(
                CAROL,
                &model::Action::CreateMarket {
                    base,
                    quote,
                    base_amount: 10_000_000,
                    quote_amount: 20_000_000,
                    fee_ppm: 3000,
                },
            )
            .unwrap();
        w.rig
            .act(
                CAROL,
                &model::Action::CreateMarket {
                    base,
                    quote: other,
                    base_amount: 10_000_000,
                    quote_amount: 5_000_000,
                    fee_ppm: 1000,
                },
            )
            .unwrap();
        w
    }

    /// A random action of `who` (the generator of the plugin's own stream
    /// test, client-plugin/tests/stream.rs); none: nothing of that kind to do.
    pub fn action(&self, rng: &mut Rng, who: &str) -> Option<Vec<model::Action>> {
        let chain = &self.rig.mock;
        let market = 1 + rng.below(2) as u32;
        let mid = if market == 1 { 200 } else { 50 };
        let m = &chain.model.markets[&market];
        let mine: Vec<u64> = chain
            .model
            .orders
            .iter()
            .filter(|(_, o)| o.owner == who)
            .map(|(id, _)| *id)
            .collect();
        Some(match rng.below(100) {
            0..=39 => {
                let side = rng.below(2) as u8;
                // Bids below the pool's price and asks above it rest; some cross.
                let away = rng.below(24) as i64 - 3;
                let quote = if side == 0 { mid - away } else { mid + away };
                vec![limit(
                    market,
                    side,
                    2_000 + rng.below(60_000),
                    quote.max(1) as u64,
                    100,
                )]
            }
            40..=64 => {
                let side = rng.below(2) as u8;
                let worst = if side == 0 { (1_000, 1) } else { (1, 1_000) };
                vec![take(
                    market,
                    side,
                    500 + rng.below(120_000),
                    worst.0,
                    worst.1,
                )]
            }
            65..=74 => vec![model::Action::Cancel {
                order: *mine.get(rng.below(mine.len().max(1) as u64) as usize)?,
            }],
            75..=84 => vec![model::Action::Claim {
                order: *mine.get(rng.below(mine.len().max(1) as u64) as usize)?,
            }],
            85..=89 => vec![model::Action::EnterPool {
                market,
                base: rng.below(50_000),
                quote: rng.below(50_000),
                at_least: 0,
            }],
            90..=94 => {
                let held = chain
                    .model
                    .ledger
                    .balance(&model::Address::spot(who), m.share_token);
                vec![model::Action::ExitPool {
                    market,
                    shares: held / (2 + rng.below(8)),
                    at_least: model::Pair { base: 0, quote: 0 },
                }]
            }
            95..=96 => vec![model::Action::CancelAll { market }],
            _ => {
                let token = [self.base, self.quote, self.other][rng.below(3) as usize];
                vec![model::Action::TokensTransfer {
                    token,
                    from: model::Address::wallet(who),
                    to: model::Address::spot(who),
                    amount: 1 + rng.below(5_000),
                }]
            }
        })
    }
}

/// The rig's people are named for the model and the chain alike, so it
/// takes no person whose name and account number disagree with the people
/// it has. Its own three agree by the chain's numbers; under numbers that
/// do not follow the text (a name read from its end) the second of two
/// names is refused and gets no account.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_rig_takes_no_person_whose_name_and_number_disagree(
    chain: Chain,
) -> Result<(), psibase::Error> {
    use super::people::{from_the_end, in_both_orders, number};
    let people: Vec<String> = PEOPLE.iter().map(|p| p.to_string()).collect();
    assert_eq!(in_both_orders(&people, number), Ok(()));

    let mut rig = Rig::new(chain);
    assert!(rig.try_person("ab", from_the_end).is_ok());
    let refused = rig.try_person("ba", from_the_end);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains("ab") && why.contains("ba")),
        "the rig took a second person out of the order of the numbers: {refused:?}"
    );
    assert_eq!(rig.b.accounts.len(), 1, "the refused person has an account");
    assert!(rig.try_person("cz", from_the_end).is_ok());
    Ok(())
}
