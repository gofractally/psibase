//! THE JUDGE: one stream of actions through this model and through the tested model, and
//! every balance and every fill of the two compared, atom by atom.
//!
//! The tested model is the reference of 19 Dec ("the design we tested"): the crate
//! `exchange-margin-model` under `Params::r4()`, read by path and never changed. This file is
//! in no manifest of the repo (the tested model is not in this tree). It is built from a
//! scratch manifest that is not in git, `model/target/judge/crate/Cargo.toml`:
//!
//! ```text
//! [package]  name = "ex-model", version = "0.29.0", edition = "2021", publish = false,
//!            autobins = false, autotests = false, autoexamples = false, autobenches = false
//! [workspace]
//! [features] default = ["vectors"]; vectors = ["dep:serde_json"]
//! [dependencies] serde_json = { version = "=1.0.145", features = ["preserve_order"], optional = true }
//! [dev-dependencies] exchange-margin-model = { path = "<the tested model's folder>" }
//! [lib] path = "../../../src/lib.rs"
//! [[test]] name = "judge", path = "../../../judge/judge.rs"
//! [profile.test] opt-level = 1, debug-assertions = true, overflow-checks = true
//! ```
//!
//! and run from that folder with `cargo test --offline --locked --target aarch64-apple-darwin
//! --target-dir <model>/target/judge/target`. Nothing is written into the tested model's folder.
//!
//! WHAT A STREAM MAY HOLD: time, pokes, takes, resting orders, lend orders, cancels, pool entry
//! and exit. No borrow: the lending rules of this model are being taken back to the tested
//! design and are not compared here.
//!
//! THE MAPPINGS, each made where its function stands below:
//! - PEOPLE: a name here, the same place in the tested model's account list.
//! - TOKENS: BASE is token 1 here and 0 there, QUOTE 2 and 1. Both pools start with the same
//!   atoms; every person starts with the same atoms in both.
//! - TIME: seconds. This model is told the time with each action; the tested model is told how
//!   many seconds passed (`NewBlock`).
//! - PRICE GRID: both grids are ten significant bits. A price `m / 4` (m from 512 to 1023) is
//!   `Ratio { quote: m, base: 4 }` here and tick `3072 + m` there (`tick`).
//! - ORDERS: an order names base atoms here. There it names atoms of the token it holds: the
//!   same base atoms for an ask, `ceil(base * m / 4)` quote atoms for a bid. Orders are placed
//!   post-only here because the tested model refuses an order that crosses.
//! - TAKES: a take names base atoms here ("buy B", "sell S"). The tested model's trade names
//!   what the taker hands over, fee inside. The judge runs our take, then finds by halving the
//!   least the tested model must be handed to move the same base atoms (`least`), and makes
//!   that trade.
//! - MAKERS: paid at once there, by `claim` here. The judge claims every open order after each
//!   take, then compares; before a cancel it does not, and the cancel pays what the order
//!   earned (`unclaimed`). While an order is open a claim here pays whole atoms of what the
//!   order has earned; the taker's rounding atom of each take that filled it in part waits in
//!   the exchange's row. So a maker may hold up to one atom less here per such take
//!   (`waits`); see A PART FILL'S ATOM for where it goes when the order ends.
//! - FEE POTS: the tested model keeps its taker fees as atoms times 2^32 (`fees`); whole atoms
//!   are read from it and the fraction is checked to be nothing.
//! - POOL SHARES: both count the first shares as the base atoms put in. The tested model locks
//!   1,000 of the creator's; here the creator holds them all (`LOCK`).
//!
//! WHAT IS COMPARED AFTER EVERY STEP, and to how many atoms:
//! - every person's balance of both tokens: exact, once the fills' own differences are added
//!   (the two below; each is checked where it arises);
//! - every person's pool shares and the shares in all: exact;
//! - the pool's base: exact; the pool's quote: see THE POOL'S ROUNDING;
//! - the fee pots: exact, once the fee rule's difference is added;
//! - per take: the base moved: exact. The base through the pool: exact in a take through the
//!   pool alone; see THE HAND-OVER. What the orders were paid: each model at the order's
//!   price for its own base atoms. The fee: each model against its own rule.
//!
//! THE DIFFERENCES THE JUDGE FOUND AND CARRIES (reported, mended in neither model; each has
//! a test named `finding_...` below that holds its figures):
//! - A PART FILL'S ATOM. A take that fills an order in part pays the order's price rounded
//!   up to a whole atom. There the maker gets that atom at once. Here a claim pays whole
//!   atoms of what the order earned, and what is left when the level empties goes to the
//!   pool's fee pot (stage 1's rule for a level's dust). The judge finds the atoms in our
//!   pot, as many as the maker is short (`to_the_pot`).
//! - THE HAND-OVER. A pool leg ends before an order where the pool's price reaches the
//!   order's. Here the price is read from the two reserves as the leg leaves them. There it
//!   is read from one reserve and the product the pool keeps (`v_lim`). The two readings can end the
//!   leg one base atom apart; that atom goes through the pool in one and to the order in the
//!   other, and the two pools stay one base atom apart (`shift`).
//! - THE FEE'S BASE. Here the fee is a part of what reaches the pool or the makers, charged on
//!   top and rounded up: `ceil(net * fee / 1,000,000)` (`fee_on_top`). There it is the same
//!   part of what the taker hands over, taken inside it: `ceil(net * fee / (1,000,000 - fee))`
//!   (`fee_inside`). At a fee of 0.1% the tested taker pays about a thousandth of the fee more.
//! - THE POOL'S ROUNDING. Both round every pool leg in the pool's favour. Here the atom stays
//!   in the pool for good (the next leg is priced from the reserves as they stand). There the
//!   pool is priced from a product it keeps (set when the pool is made and when shares
//!   enter), so the atom is given back by the next leg. From equal pools the first leg is the same to the atom; after n legs our pool holds
//!   between 0 and about n quote atoms more (`allowed`), never fewer.
//!
//! THE DIFFERENCES THE JUDGE STOPS AT (a stream that meets one is compared up to it; each has
//! a `finding_...` test with its stream):
//! - FAR FROM THE AVERAGE the tested model adds a surcharge to the fee (r4 section 6). Here
//!   the surcharge is switched off. The streams that agree keep within about 0.2% of the
//!   average, where the tested fee is flat.
//! - THE LEAST LEND ORDER: 10,000 atoms there; a thousandth of the pool's reserve here.
//! - A NEWCOMER AND THE FEE POT: here who enters the pool pays for his part of the fees
//!   already earned; there he pays for his part of the reserves alone.
//! - A LEAVER'S LAST ATOM: a request to leave, the payouts over time and the first collect
//!   agree; after the second collect the leaver holds one base atom more here.

use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::Action2;
use ex_model::{Address, Ledger, Model, Outcome, Pair, Ratio, Token};
use exchange_margin_model::model as tm;
use exchange_margin_model::params::Params;
use serde_json::{json, Value};

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;
const PARTS: u32 = 63;
const PEOPLE: [&str; 5] = ["lp", "maker", "taker", "lender", "other"];
const NAME: [&str; 2] = ["base", "quote"];
/// What every person starts with, of each token, in both models.
const RICH: u64 = 1 << 38;
/// The pool both start with: 150 quote atoms a base atom.
const X0: u64 = 1_000_000_000;
const Y0: u64 = 150_000_000_000;
/// The market's fee here; the tested model's `taker_fee_ppm` is the same number.
const FEE: u32 = 1_000;
/// The shares the tested model locks of the pool's creator.
const LOCK: u64 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// Seconds pass.
    Wait(u32),
    Poke(usize),
    /// Who, base atoms.
    Buy(usize, u64),
    Sell(usize, u64),
    /// Who, the price's `m` (the price is `m / 4`), base atoms.
    Bid(usize, u64, u64),
    Ask(usize, u64, u64),
    LendBid(usize, u64, u64),
    LendAsk(usize, u64, u64),
    /// Who, the price's `m`, the side.
    Cancel(usize, u64, u8),
    /// Who, base atoms: the quote in proportion goes with them.
    Enter(usize, u64),
    /// Who, shares.
    Leave(usize, u64),
    /// Who: takes what leaving has paid so far.
    Collect(usize),
}

/// The tested model's own account of a trade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tested {
    handed: u64,
    fee: u64,
    surcharge: u64,
    out: u64,
    relay_in: u64,
    relay_out: u64,
    book_in: u64,
    book_out: u64,
    stopped: u64,
}

/// One take as both models made it. `ours`: base, quote, fee, the base and the quote of the
/// pool's part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fill {
    buy: bool,
    ours: (u64, u64, u64, u64, u64),
    tested: Tested,
}

#[derive(Default, Debug)]
struct Report {
    fills: Vec<Fill>,
    /// The most quote atoms our pool held above the tested pool after a step.
    drift: i128,
    /// A PART FILL'S ATOM: the atoms that went to our fee pot and to the tested makers.
    to_the_pot: i128,
    /// What both refused, in each one's words.
    refused: Vec<String>,
}

/// OUR fee: a part of what reaches the pool or the makers, on top, rounded up.
fn fee_on_top(net: u64) -> u64 {
    (net as u128 * FEE as u128).div_ceil(1_000_000) as u64
}

/// THE TESTED fee: the same part of what the taker hands over, inside it.
fn fee_inside(net: u64) -> u64 {
    (net as u128 * FEE as u128).div_ceil(1_000_000 - FEE as u128) as u64
}

/// The tested model's tick of the price `m / 4`.
fn tick(m: u64) -> i32 {
    3072 + m as i32
}

fn trade_of(t: &tm::Market) -> Option<Tested> {
    t.events.iter().find_map(|e| match e {
        tm::Event::Trade {
            amount,
            fee,
            surcharge,
            out,
            relay_in,
            relay_out,
            book_in,
            book_out,
            stopped,
            ..
        } => Some(Tested {
            handed: *amount,
            fee: *fee,
            surcharge: *surcharge,
            out: *out,
            relay_in: *relay_in,
            relay_out: *relay_out,
            book_in: *book_in,
            book_out: *book_out,
            stopped: *stopped,
        }),
        _ => None,
    })
}

fn same(what: &str, ours: u64, tested: u64) -> Result<(), String> {
    if ours == tested {
        Ok(())
    } else {
        Err(format!("{what}: ours {ours}, tested {tested}"))
    }
}

/// A figure of one model against the rule the judge states for it.
fn by_rule(what: &str, charged: u64, rule: u64) -> Result<(), String> {
    if charged == rule {
        Ok(())
    } else {
        Err(format!("{what}: it is {charged}, the rule gives {rule}"))
    }
}

/// TAKES: whether `reach` holds of the trade the tested model would make of `handed`.
fn reaches(
    t: &tm::Market,
    who: usize,
    sell: usize,
    handed: u64,
    reach: &dyn Fn(&Tested) -> bool,
) -> bool {
    let mut probe = t.clone();
    let trade = tm::Action::Trade {
        acct: who,
        sell,
        amount: handed,
        min_out: 0,
    };
    probe
        .apply(&trade)
        .ok()
        .and_then(|_| trade_of(&probe))
        .is_some_and(|t| reach(&t))
}

/// TAKES: the least the tested model must be handed for `reach` to hold of its trade, found
/// by halving between nothing and `most`.
fn least_handed(
    t: &tm::Market,
    who: usize,
    sell: usize,
    most: u64,
    reach: &dyn Fn(&Tested) -> bool,
) -> Result<u64, String> {
    if !reaches(t, who, sell, most, reach) {
        return Err(format!(
            "the tested model does not move as much, handed up to {most}"
        ));
    }
    let (mut low, mut high) = (0, most);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if reaches(t, who, sell, mid, reach) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(high)
}

struct Both {
    ours: Model,
    t: tm::Market,
    now: u32,
    /// Our open orders: who, the price's `m`, the side, the order's number.
    orders: Vec<(usize, u64, u8, u64)>,
    /// Each one's balances as the stream began: [ours, tested][who][token].
    start: [Vec<[i128; 2]>; 2],
    /// What the fills so far explain of a balance: ours minus tested, [who][token].
    gap: Vec<[i128; 2]>,
    /// MAKERS: the takes that filled an open order of [who], earning [token].
    waits: Vec<[i128; 2]>,
    /// MAKERS: the next step cancels an order, so this take's earnings are left unclaimed
    /// (a cancel pays them); what is unclaimed so, [who][token].
    hold: bool,
    unclaimed: Vec<[i128; 2]>,
    /// THE HAND-OVER: the base atoms the tested pool holds more than ours.
    shift: i128,
    /// THE HAND-OVER: what a maker's order has used less there than here of the token it
    /// holds, [who][token]: his when the order is cancelled.
    later: Vec<[i128; 2]>,
    /// The same of the fee pots: tested minus ours.
    pot_gap: [i128; 2],
    /// THE POOL'S ROUNDING: the base reserves after each pool leg, summed; the same without
    /// the last leg; the entries and exits made.
    legs_sum: u128,
    legs_before: u128,
    moves: i128,
    report: Report,
}

impl Both {
    fn new(faults: Faults) -> Both {
        let mut ledger = Ledger::default();
        for id in [BASE, QUOTE] {
            ledger.tokens.insert(
                id,
                Token {
                    precision: 4,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            );
            ledger.accepted.insert(id);
            for who in PEOPLE {
                ledger.fund(&Address::spot(who), id, RICH, terms::SPOT);
            }
        }
        let mut ours = Model::new(ledger);
        ours.faults = faults;
        ours.apply(
            1,
            PEOPLE[0],
            &Action::CreateMarket {
                base: BASE,
                quote: QUOTE,
                base_amount: X0,
                quote_amount: Y0,
                fee_ppm: FEE,
            },
        )
        .expect("our market");
        ours.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: PARTS }))
            .expect("the parts of stage 2");
        let wallets = vec![[RICH, RICH]; PEOPLE.len()];
        let t = tm::Market::genesis(Params::r4(), &PEOPLE, &wallets, 0, X0, Y0);
        assert_eq!(t.p.taker_fee_ppm, FEE as u64, "one fee in both");
        // THE PRICE GRID's mapping, checked on the prices the streams use.
        for m in [512u64, 599, 600, 601, 1023] {
            assert_eq!(
                t.price(tick(m)),
                (m as u128) << 46,
                "tick {} is {m}/4",
                tick(m)
            );
        }
        let mut b = Both {
            ours,
            t,
            now: 1,
            orders: vec![],
            start: [vec![], vec![]],
            gap: vec![[0; 2]; PEOPLE.len()],
            waits: vec![[0; 2]; PEOPLE.len()],
            hold: false,
            unclaimed: vec![[0; 2]; PEOPLE.len()],
            shift: 0,
            later: vec![[0; 2]; PEOPLE.len()],
            pot_gap: [0; 2],
            legs_sum: 0,
            legs_before: 0,
            moves: 0,
            report: Report::default(),
        };
        b.start = [
            (0..PEOPLE.len()).map(|i| b.held(i)).collect(),
            (0..PEOPLE.len()).map(|i| b.held_there(i)).collect(),
        ];
        b
    }

    /// TOKENS and PEOPLE: a person's two balances here, and there.
    fn held(&self, who: usize) -> [i128; 2] {
        let at = Address::spot(PEOPLE[who]);
        [BASE, QUOTE].map(|token| self.ours.ledger.balance(&at, token) as i128)
    }
    fn held_there(&self, who: usize) -> [i128; 2] {
        [tm::BASE, tm::QUOTE].map(|token| self.t.wallet[who][token] as i128)
    }

    fn pool(&self) -> (u64, u64) {
        let m = &self.ours.markets[&MK];
        (m.x, m.y)
    }

    /// One action in each model. Both take it: our outcome. Both refuse it: nothing (noted).
    /// One alone refuses: a difference.
    fn both(
        &mut self,
        who: usize,
        ours: Action,
        tested: tm::Action,
    ) -> Result<Option<Outcome>, String> {
        let a = self.ours.apply(self.now, PEOPLE[who], &ours);
        let b = self.t.apply(&tested);
        match (a, b) {
            (Ok(out), Ok(())) => Ok(Some(out)),
            (Err(a), Err(b)) => {
                self.report
                    .refused
                    .push(format!("ours: {a}; tested: {}", b.0));
                Ok(None)
            }
            (Ok(_), Err(b)) => Err(format!("we take it, the tested model refuses: {}", b.0)),
            (Err(a), Ok(())) => Err(format!("the tested model takes it, we refuse: {a}")),
        }
    }

    /// ORDERS: base atoms at `m / 4` here; atoms of the held token there.
    fn place(&mut self, who: usize, m: u64, base: u64, side: u8, lend: bool) -> Result<(), String> {
        let (hold, amount) = if side == BUY {
            (tm::QUOTE, (base as u128 * m as u128).div_ceil(4) as u64)
        } else {
            (tm::BASE, base)
        };
        let ours = Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side,
            amount: base,
            limit: Ratio { quote: m, base: 4 },
            kind: if lend { 2 } else { 1 },
        });
        let tested = if lend {
            tm::Action::PostLend {
                acct: who,
                hold,
                tick: tick(m),
                amount,
            }
        } else {
            tm::Action::Post {
                acct: who,
                hold,
                tick: tick(m),
                amount,
            }
        };
        if let Some(out) = self.both(who, ours, tested)? {
            let Answer::Place(r) = out.result else {
                return Err(format!("our answer to an order: {:?}", out.result));
            };
            self.orders.push((who, m, side, r.order));
        }
        Ok(())
    }

    /// TAKES: the least the tested model must be handed for `reach` to hold of its trade.
    fn least(
        &self,
        who: usize,
        sell: usize,
        most: u64,
        reach: impl Fn(&Tested) -> bool,
    ) -> Result<u64, String> {
        least_handed(&self.t, who, sell, most, &reach)
    }

    fn take(&mut self, who: usize, buy: bool, amount: u64) -> Result<(), String> {
        let before = self.pool();
        // The order a take meets first: the lowest ask of a buy, the highest bid of a sell.
        let asks = self
            .orders
            .iter()
            .filter(|o| o.2 == SELL)
            .min_by_key(|o| o.1);
        let bids = self
            .orders
            .iter()
            .filter(|o| o.2 == BUY)
            .max_by_key(|o| o.1);
        let best = if buy { asks } else { bids }.map(|o| (o.0, o.1));
        let ours = Action::Take {
            market: MK,
            mode: 0,
            side: if buy { BUY } else { SELL },
            amount,
            worst_price: if buy {
                Ratio {
                    quote: u64::MAX,
                    base: 1,
                }
            } else {
                Ratio {
                    quote: 1,
                    base: u64::MAX,
                }
            },
            at_least: 0,
        };
        let r = match self.ours.apply(self.now, PEOPLE[who], &ours) {
            Ok(out) => match out.result {
                Answer::Take(r) => r,
                other => return Err(format!("our answer to a take: {other:?}")),
            },
            Err(text) => return Err(format!("we refuse the take: {text}")),
        };
        let after = self.pool();
        // The pool's part of our take, read from the pool itself.
        let (pool_base, pool_quote) = if buy {
            (before.0 - after.0, after.1 - before.1)
        } else {
            (after.0 - before.0, before.1 - after.1)
        };
        if pool_base > 0 {
            self.legs_before = self.legs_sum;
            self.legs_sum += after.0 as u128;
        }
        // MAKERS: ours are paid by claim; every open order is claimed now. A buy fills asks
        // (they earn quote), a sell bids (they earn base).
        for (maker, _, side, order) in self.orders.clone() {
            if !self.hold {
                let _ = self
                    .ours
                    .apply(self.now, PEOPLE[maker], &Action::Claim { order });
            }
            if r.base > pool_base && (side == SELL) == buy {
                self.waits[maker][buy as usize] += 1;
            }
        }
        // TAKES: the same base atoms there.
        let (sell, most) = if buy {
            (tm::QUOTE, r.base.saturating_mul(400))
        } else {
            (tm::BASE, r.base.saturating_mul(2))
        };
        let handed = if buy {
            self.least(who, sell, most, |t| t.out >= r.base)?
        } else {
            self.least(who, sell, most, |t| t.relay_in + t.book_in >= r.base)?
        };
        let trade = tm::Action::Trade {
            acct: who,
            sell,
            amount: handed,
            min_out: 0,
        };
        self.t
            .apply(&trade)
            .map_err(|e| format!("the tested model refuses the trade: {}", e.0))?;
        let t = trade_of(&self.t).ok_or("the tested model made no trade")?;
        self.report.fills.push(Fill {
            buy,
            ours: (r.base, r.quote, r.fee, pool_base, pool_quote),
            tested: t,
        });
        // What the fills explain of the balances and of the pots, before any check of them.
        let (pays, gets) = if buy { (1, 0) } else { (0, 1) };
        let (ours_paid, ours_got) = if buy {
            (r.quote + r.fee, r.base)
        } else {
            (r.base + r.fee, r.quote)
        };
        self.gap[who][pays] += (t.handed - t.stopped) as i128 - ours_paid as i128;
        self.gap[who][gets] += ours_got as i128 - t.out as i128;
        self.pot_gap[pays] += t.fee as i128 - r.fee as i128;
        // THE FILL, part by part.
        same("the take's base", r.base, amount)?;
        if t.surcharge > 0 || t.stopped > 0 {
            return Err(format!(
                "the tested model adds to the fee or stops: surcharge {}, left unfilled {}; here neither, our fee {}",
                t.surcharge, t.stopped, r.fee
            ));
        }
        let (level_quote, there_base, there_pool_base, there_level_base, there_level_quote) = if buy
        {
            (
                r.quote - pool_quote,
                t.out,
                t.relay_out,
                t.book_out,
                t.book_in,
            )
        } else {
            (
                r.quote - pool_quote,
                t.relay_in + t.book_in,
                t.relay_in,
                t.book_in,
                t.book_out,
            )
        };
        same("the take's base", r.base, there_base)?;
        // THE HAND-OVER. A take through the pool alone moves the same base atoms through it
        // in both. Where a pool leg ends before an order the two may end it one base atom
        // apart, and the pools stay that atom apart.
        let level_base = r.base - pool_base;
        let apart = pool_base as i128 - there_pool_base as i128;
        self.shift += if buy { apart } else { -apart };
        if (level_base == 0 && there_level_base == 0 && apart != 0) || self.shift.abs() > 1 {
            return Err(format!(
                "base through the pool: ours {pool_base}, tested {there_pool_base}; the pools are {} base atoms apart after it",
                self.shift
            ));
        }
        // Each model's orders are paid at the order's price for the base atoms it moved
        // through them: rounded up to the maker of an ask, down from the maker of a bid.
        if let Some((maker, m)) = best {
            let at_price = |base: u64| {
                let exact = base as u128 * m as u128;
                (if buy { exact.div_ceil(4) } else { exact / 4 }) as u64
            };
            by_rule(
                "our quote through the orders, at the order's price",
                level_quote,
                at_price(level_base),
            )?;
            by_rule(
                "the tested quote through the orders, at the order's price",
                there_level_quote,
                at_price(there_level_base),
            )?;
            // What the one atom of a hand-over moves between a maker and the pool: what he
            // earned now, and what his order keeps until it is cancelled.
            let (earn, held) = if buy { (1, 0) } else { (0, 1) };
            let (ours_earned, ours_used) = if buy {
                (level_quote, level_base)
            } else {
                (level_base, level_quote)
            };
            self.gap[maker][earn] += ours_earned as i128 - t.book_in as i128;
            if self.hold {
                self.unclaimed[maker][earn] += ours_earned as i128;
            }
            self.later[maker][held] += t.book_out as i128 - ours_used as i128;
        } else {
            same(
                "base through the orders, with no order open",
                level_base + there_level_base,
                0,
            )?;
        }
        // THE FEE'S BASE: each model against its own rule, on its own two parts. (With more
        // than one level in a take each level is a part of its own; the streams keep to one.)
        if r.levels <= 1 {
            let (ours_parts, there_parts) = if buy {
                ([pool_quote, level_quote], [t.relay_in, t.book_in])
            } else {
                ([pool_base, r.base - pool_base], [t.relay_in, t.book_in])
            };
            by_rule(
                "our fee, on top of each part",
                r.fee,
                ours_parts.map(fee_on_top).iter().sum(),
            )?;
            by_rule(
                "the tested fee, inside each part",
                t.fee,
                there_parts.map(fee_inside).iter().sum(),
            )?;
        }
        Ok(())
    }

    fn step(&mut self, op: Op) -> Result<(), String> {
        match op {
            // TIME.
            Op::Wait(secs) => {
                self.now += secs;
                self.t
                    .apply(&tm::Action::NewBlock { dt: secs as u64 })
                    .map_err(|e| e.0.to_string())
            }
            Op::Poke(who) => self
                .both(
                    who,
                    Action::Two(Action2::Poke { market: MK }),
                    tm::Action::Poke { acct: who },
                )
                .map(|_| ()),
            Op::Buy(who, base) => self.take(who, true, base),
            Op::Sell(who, base) => self.take(who, false, base),
            Op::Bid(who, m, base) => self.place(who, m, base, BUY, false),
            Op::Ask(who, m, base) => self.place(who, m, base, SELL, false),
            Op::LendBid(who, m, base) => self.place(who, m, base, BUY, true),
            Op::LendAsk(who, m, base) => self.place(who, m, base, SELL, true),
            Op::Cancel(who, m, side) => {
                let at = self
                    .orders
                    .iter()
                    .position(|o| (o.0, o.1, o.2) == (who, m, side))
                    .ok_or("the stream cancels an order it did not place")?;
                let hold = if side == BUY { tm::QUOTE } else { tm::BASE };
                let ours = Action::Cancel {
                    order: self.orders[at].3,
                };
                if self
                    .both(
                        who,
                        ours,
                        tm::Action::Cancel {
                            acct: who,
                            hold,
                            tick: tick(m),
                        },
                    )?
                    .is_some()
                {
                    self.orders.remove(at);
                    // THE HAND-OVER: what the order used less there comes back less here.
                    let held = (side == BUY) as usize;
                    self.gap[who][held] += std::mem::take(&mut self.later[who][held]);
                    // A PART FILL'S ATOM: the order has ended. The atoms that waited are not
                    // the maker's here: they are in the pool's fee pot, and are looked for
                    // there from now on.
                    if !self.orders.iter().any(|o| (o.0, o.2) == (who, side)) {
                        let k = (side == SELL) as usize;
                        // MAKERS: the cancel has paid what was unclaimed.
                        self.unclaimed[who][k] = 0;
                        let ours = self.held(who)[k] - self.start[0][who][k];
                        let tested = self.held_there(who)[k] - self.start[1][who][k];
                        let off = ours - tested - self.gap[who][k];
                        if off > 0 || off < -self.waits[who][k] {
                            return Err(format!(
                                "{}'s {} after the cancel: ours moved by {ours}, tested by {tested}; the fills explain {} between them, the takes that filled his order up to {} less here",
                                PEOPLE[who], NAME[k], self.gap[who][k], self.waits[who][k]
                            ));
                        }
                        self.gap[who][k] += off;
                        self.pot_gap[k] += off;
                        self.report.to_the_pot -= off;
                        self.waits[who][k] = 0;
                    }
                }
                Ok(())
            }
            // POOL SHARES: we name the base atoms and are told the shares; the tested model is
            // asked for those shares and tells what they cost.
            Op::Enter(who, base) => {
                let ours = Action::EnterInProportion {
                    market: MK,
                    token: BASE,
                    amount: base,
                    at_most: u64::MAX,
                };
                let out = self
                    .ours
                    .apply(self.now, PEOPLE[who], &ours)
                    .map_err(|e| format!("we refuse the entry: {e}"))?;
                let Answer::Enter(e) = out.result else {
                    return Err(format!("our answer to an entry: {:?}", out.result));
                };
                self.t
                    .apply(&tm::Action::AddEquity {
                        acct: who,
                        shares: e.shares,
                    })
                    .map_err(|r| {
                        format!(
                            "the tested model refuses the entry of {} shares: {}",
                            e.shares, r.0
                        )
                    })?;
                let paid = self
                    .t
                    .events
                    .iter()
                    .find_map(|e| match e {
                        tm::Event::EquityAdded { paid, .. } => Some(*paid),
                        _ => None,
                    })
                    .ok_or("the tested model added no shares")?;
                self.moves += 1;
                same("base paid for the shares", e.paid_in.base, paid[tm::BASE])?;
                same(
                    "quote paid for the shares",
                    e.paid_in.quote,
                    paid[tm::QUOTE],
                )
            }
            Op::Leave(who, shares) => {
                self.moves += 1;
                let ours = Action::ExitPool {
                    market: MK,
                    shares,
                    at_least: Pair { base: 0, quote: 0 },
                };
                self.both(who, ours, tm::Action::RequestRedeem { acct: who, shares })
                    .map(|_| ())
            }
            Op::Collect(who) => self
                .both(
                    who,
                    Action::Two(Action2::ClaimExit { market: MK }),
                    tm::Action::ClaimRedeemed { acct: who },
                )
                .map(|_| ()),
        }
    }

    /// THE POOL'S ROUNDING: the most quote atoms our pool may hold above the tested pool.
    /// After a first leg none. Each leg after it keeps less than one base reserve's worth of
    /// product here and none there; an entry or exit rounds once in each.
    fn allowed(&self) -> i128 {
        self.legs_before.div_ceil(self.pool().0 as u128) as i128 + self.moves
    }

    fn compare(&mut self) -> Result<(), String> {
        let share = self.ours.markets[&MK].share_token;
        for (i, who) in PEOPLE.iter().enumerate() {
            let (ours, tested) = (self.held(i), self.held_there(i));
            for k in 0..2 {
                let (ours, tested) = (
                    ours[k] - self.start[0][i][k],
                    tested[k] - self.start[1][i][k],
                );
                // MAKERS: one atom may wait per take that filled an order still open.
                let off = ours - tested - self.gap[i][k];
                if off > 0 || off < -(self.waits[i][k] + self.unclaimed[i][k]) {
                    return Err(format!(
                        "{who}'s {}: ours moved by {ours}, tested by {tested}; the fills explain {} between them, his open orders up to {} less here",
                        NAME[k], self.gap[i][k], self.waits[i][k]
                    ));
                }
            }
            // POOL SHARES.
            let ours = self.ours.ledger.balance(&Address::spot(who), share);
            same(
                &format!("{who}'s shares"),
                ours,
                self.t.eq[i] + if i == 0 { LOCK } else { 0 },
            )?;
        }
        let m = &self.ours.markets[&MK];
        if m.x as i128 + self.shift != self.t.res[tm::BASE] as i128 {
            return Err(format!(
                "the pool's base: ours {}, tested {}; the hand-overs explain {} between them",
                m.x,
                self.t.res[tm::BASE],
                self.shift
            ));
        }
        // THE POOL'S ROUNDING. With the same base in both pools the quote is compared as it
        // stands. A hand-over's atom apart: the tested pool's quote is read from its own
        // product at OUR base reserve.
        let there = if self.shift == 0 {
            self.t.res[tm::QUOTE] as i128
        } else {
            self.t.k.div_ceil(m.x as u128) as i128
        };
        let (drift, allowed) = (m.y as i128 - there, self.allowed());
        if drift < 0 || drift > allowed {
            return Err(format!(
                "the pool's quote: ours {}, tested {there}; ours may hold 0 to {allowed} more",
                m.y
            ));
        }
        for (k, pot) in [m.fx, m.fy].into_iter().enumerate() {
            // FEE POTS: atoms times 2^32 there.
            let (there, fraction) = (self.t.fees[k] >> 32, self.t.fees[k] & ((1 << 32) - 1));
            if there as i128 - pot as i128 != self.pot_gap[k] || fraction != 0 {
                return Err(format!(
                    "the {} fee pot: ours {pot}, tested {there} and {fraction} of 2^32; the fills explain {} between them",
                    NAME[k], self.pot_gap[k]
                ));
            }
        }
        same("the shares in all", m.t, self.t.eq_total)?;
        self.report.drift = self.report.drift.max(drift);
        Ok(())
    }
}

/// The stream through both. `Err`: the first difference, with its step and the stream.
fn judge(stream: &[Op], faults: Faults) -> Result<Report, String> {
    let mut b = Both::new(faults);
    b.compare()
        .map_err(|e| format!("before the first step: {e}"))?;
    for (i, op) in stream.iter().enumerate() {
        b.hold = matches!(stream.get(i + 1), Some(Op::Cancel(..)));
        b.step(*op)
            .and_then(|_| b.compare())
            .map_err(|e| format!("step {i} ({op:?}): {e}\n  the stream: {stream:?}"))?;
    }
    Ok(b.report)
}

fn agree(stream: &[Op]) -> Report {
    judge(stream, Faults::NONE).unwrap_or_else(|e| panic!("the two differ at {e}"))
}

/// Sizes from 10,000 to 1,000,000 base atoms, the same every run.
fn sizes(seed: u64, n: usize) -> Vec<u64> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            10_000 + (s >> 33) % 990_001
        })
        .collect()
}

const MAKER: usize = 1;
const TAKER: usize = 2;
const LENDER: usize = 3;
const OTHER: usize = 4;

/// Takes through the pool alone, both ways, with time between.
fn pool_stream() -> Vec<Op> {
    let mut s = vec![];
    for (i, size) in sizes(7, 24).into_iter().enumerate() {
        // The pool stays within about 0.1% of where it began: a buy, then a sell of about
        // as much, by two people.
        let who = if i % 4 < 2 { TAKER } else { OTHER };
        s.push(if i % 2 == 0 {
            Op::Buy(who, size / 2)
        } else {
            Op::Sell(who, size / 2)
        });
        s.push(Op::Wait(1 + (size % 900) as u32));
        if i % 5 == 0 {
            s.push(Op::Poke(OTHER));
        }
    }
    s
}

/// An ask a little above the pool and a bid a little below; takes that reach each, in part;
/// what is left cancelled.
fn order_stream(lend: bool) -> Vec<Op> {
    let (who, size) = if lend {
        (LENDER, 1_100_000)
    } else {
        (MAKER, 500_000)
    };
    let (ask, bid) = if lend {
        (Op::LendAsk(who, 601, size), Op::LendBid(who, 599, size))
    } else {
        (Op::Ask(who, 601, size), Op::Bid(who, 599, size))
    };
    vec![
        ask,
        bid,
        Op::Buy(TAKER, 1_000_000),
        Op::Wait(30),
        Op::Buy(OTHER, 200_000),
        Op::Sell(TAKER, 1_200_000),
        Op::Wait(900),
        Op::Poke(OTHER),
        Op::Sell(TAKER, 900_000),
        Op::Cancel(who, 601, SELL),
        Op::Cancel(who, 599, BUY),
        Op::Wait(900),
        Op::Buy(OTHER, 400_000),
    ]
}

/// A request to leave, 600 seconds, a collect, a day, a collect.
fn leave_stream() -> Vec<Op> {
    vec![
        Op::Enter(OTHER, 5_000_000),
        Op::Leave(OTHER, 2_000_000),
        Op::Wait(600),
        Op::Poke(TAKER),
        Op::Collect(OTHER),
        Op::Wait(86_400),
        Op::Poke(TAKER),
        Op::Collect(OTHER),
    ]
}

/// What the judge says of a stream: "agree", or the first difference (its first line).
fn says(stream: &[Op], faults: Faults) -> String {
    match judge(stream, faults) {
        Ok(_) => "agree".into(),
        Err(e) => e.lines().next().unwrap_or_default().to_string(),
    }
}

#[test]
fn one_take_from_equal_pools_is_the_same_to_the_atom() {
    for (i, size) in sizes(1, 48).into_iter().enumerate() {
        let buy = i % 2 == 0;
        let r = agree(&[if buy {
            Op::Buy(TAKER, size)
        } else {
            Op::Sell(TAKER, size)
        }]);
        let (f, t) = (r.fills[0], r.fills[0].tested);
        // The pool's quote is the same atom for atom, and so is what the take moved.
        assert_eq!(r.drift, 0, "size {size}");
        if buy {
            assert_eq!((f.ours.0, f.ours.1), (t.out, t.relay_in), "size {size}");
        } else {
            assert_eq!((f.ours.0, f.ours.1), (t.relay_in, t.out), "size {size}");
        }
        // THE FEE'S BASE, on the one amount both agree on.
        assert_eq!(f.ours.2, fee_on_top(t.relay_in), "size {size}");
        assert_eq!(t.fee, fee_inside(t.relay_in), "size {size}");
    }
}

#[test]
fn a_stream_of_pool_takes_with_time_and_pokes_agrees() {
    let r = agree(&pool_stream());
    assert_eq!(r.fills.len(), 24);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
}

#[test]
fn takes_through_resting_orders_agree() {
    let r = agree(&order_stream(false));
    // The stream is what its comment says: these takes reach an order, those do not.
    let through: Vec<u64> = r.fills.iter().map(|f| f.tested.book_in.min(1)).collect();
    assert_eq!(through, [1, 1, 0, 1, 0]);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
}

#[test]
fn takes_through_lend_orders_agree() {
    let r = agree(&order_stream(true));
    let through: Vec<u64> = r.fills.iter().map(|f| f.tested.book_in.min(1)).collect();
    assert_eq!(through, [1, 1, 0, 1, 0]);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
}

#[test]
fn entering_the_pool_agrees() {
    agree(&[
        Op::Enter(OTHER, 5_000_000),
        Op::Wait(10),
        Op::Enter(MAKER, 123_457),
    ]);
}

#[test]
fn leaving_the_pool_agrees_up_to_the_last_collect() {
    let all = leave_stream();
    let r = agree(&all[..all.len() - 1]);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
    // The creator leaves with a part of the first shares.
    let r = agree(&[
        Op::Leave(0, 20_000_000),
        Op::Wait(300),
        Op::Poke(TAKER),
        Op::Collect(0),
    ]);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
}

/// The planted faults the judge must see. Each is a fault in OUR model; the stream and the
/// tested model are as in the tests above.
fn seen(stream: &[Op], fault: Fault, says: &str) {
    let e = judge(stream, Faults::one(fault)).expect_err(&format!("{} is not seen", fault.name()));
    assert!(e.contains(says), "{}: seen, but as: {e}", fault.name());
}

#[test]
fn a_fee_rounded_the_other_way_is_seen() {
    for size in sizes(1, 6) {
        seen(
            &[Op::Buy(TAKER, size)],
            Fault::TakeFeeRoundsDown,
            "our fee, on top of each part",
        );
        seen(
            &[Op::Sell(TAKER, size)],
            Fault::TakeFeeRoundsDown,
            "our fee, on top of each part",
        );
    }
    seen(
        &order_stream(false),
        Fault::TakeFeeRoundsDown,
        "our fee, on top of each part",
    );
}

#[test]
fn a_level_skipped_in_a_take_is_seen() {
    seen(
        &order_stream(false),
        Fault::TakeSkipsLevels,
        "base through the pool",
    );
    seen(
        &order_stream(true),
        Fault::TakeSkipsLevels,
        "base through the pool",
    );
}

#[test]
fn the_pools_leg_one_atom_off_is_seen() {
    for size in sizes(1, 6) {
        seen(
            &[Op::Buy(TAKER, size)],
            Fault::PoolBuyRoundsDown,
            "the pool's quote",
        );
        seen(
            &[Op::Sell(TAKER, size)],
            Fault::PoolSellRoundsUp,
            "the pool's quote",
        );
    }
    seen(&pool_stream(), Fault::PoolBuyRoundsDown, "the pool's quote");
    seen(&pool_stream(), Fault::PoolSellRoundsUp, "the pool's quote");
}

#[test]
fn faults_of_orders_entry_and_leaving_are_seen() {
    seen(
        &order_stream(false),
        Fault::TakeBuyRoundsDown,
        "our quote through the orders",
    );
    seen(
        &order_stream(false),
        Fault::TakeSellRoundsUp,
        "our quote through the orders",
    );
    seen(
        &order_stream(false),
        Fault::CancelPaysTwice,
        "step 10 (Cancel(1, 599, 0))",
    );
    seen(
        &order_stream(true),
        Fault::CancelKeepsR,
        "step 9 (Cancel(3, 601, 1))",
    );
    seen(
        &[
            Op::Enter(OTHER, 5_000_000),
            Op::Wait(10),
            Op::Enter(MAKER, 123_457),
        ],
        Fault::EnterProportionSidesSwapped,
        "we refuse the entry",
    );
    let all = leave_stream();
    seen(
        &all[..all.len() - 1],
        Fault::SliceIgnoresGapCap,
        "step 6 (Poke(2)): the pool's base",
    );
}

#[test]
fn finding_the_fee_is_a_part_of_what_is_handed_over_there() {
    // A buy and a sell of 1,000,000 base atoms from the first pool: (our fee, the tested fee).
    let fees = |faults| {
        [Op::Buy(TAKER, 1_000_000), Op::Sell(TAKER, 1_000_000)]
            .map(|op| judge(&[op], faults).map(|r| (r.fills[0].ours.2, r.fills[0].tested.fee)))
    };
    assert_eq!(
        fees(Faults::NONE),
        [Ok((150_151, 150_301)), Ok((1_000, 1_002))]
    );
    assert_ne!(
        fees(Faults::one(Fault::TakeFeeRoundsDown)),
        fees(Faults::NONE)
    );
}

#[test]
fn finding_the_pool_keeps_its_rounding_here() {
    // After the 24 legs of the pool stream our pool holds this many quote atoms more.
    let drift = |faults| judge(&pool_stream(), faults).map(|r| r.drift);
    assert_eq!(drift(Faults::NONE), Ok(12));
    assert_ne!(drift(Faults::one(Fault::PoolSellRoundsUp)), Ok(12));
}

#[test]
fn finding_a_part_fills_atom_goes_to_the_fee_pot_here() {
    let atoms = |faults| judge(&order_stream(false), faults).map(|r| r.to_the_pot);
    assert_eq!(atoms(Faults::NONE), Ok(3));
    assert_ne!(atoms(Faults::one(Fault::DustKept)), Ok(3));
}

#[test]
fn finding_the_pool_hands_over_to_a_bid_one_base_atom_apart() {
    // (ours, tested) base through the pool: the buy that reaches the ask, the sell that
    // reaches the bid.
    let legs = |faults| {
        judge(&order_stream(false), faults).map(|r| {
            let (up, down) = (r.fills[0], r.fills[3]);
            [
                (up.ours.3, up.tested.relay_out),
                (down.ours.3, down.tested.relay_in),
            ]
        })
    };
    assert_eq!(
        legs(Faults::NONE),
        Ok([(832_293, 832_293), (466_669, 466_670)])
    );
    assert_ne!(
        legs(Faults::one(Fault::TakeSkipsLevels)),
        legs(Faults::NONE)
    );
}

/// A finding the judge stops at: its line, and a planted fault of ours that moves it.
fn stops(stream: &[Op], line: &str, fault: Fault) {
    assert_eq!(says(stream, Faults::NONE), line);
    assert_ne!(
        says(stream, Faults::one(fault)),
        line,
        "{} does not move it",
        fault.name()
    );
}

#[test]
fn finding_far_from_the_average_the_tested_model_adds_a_surcharge() {
    stops(
        &[Op::Buy(TAKER, 4_000_000)],
        "step 0 (Buy(2, 4000000)): the tested model adds to the fee or stops: surcharge 658501, left unfilled 0; here neither, our fee 602410",
        Fault::TakeFeeRoundsDown,
    );
    stops(
        &[Op::Sell(TAKER, 4_000_000)],
        "step 0 (Sell(2, 4000000)): the tested model adds to the fee or stops: surcharge 4333, left unfilled 0; here neither, our fee 4000",
        Fault::TakeFeeNotTaken,
    );
}

#[test]
fn finding_a_small_lend_order_is_refused_here_alone() {
    stops(
        &[Op::LendBid(LENDER, 599, 1_000_000)],
        "step 0 (LendBid(3, 599, 1000000)): the tested model takes it, we refuse: lend too small",
        Fault::LendTooSmallOff,
    );
}

#[test]
fn finding_a_newcomer_pays_for_the_fee_pot_here() {
    stops(
        &[Op::Buy(TAKER, 500_000), Op::Enter(OTHER, 5_000_000)],
        "step 1 (Enter(4, 5000000)): quote paid for the shares: ours 750750902, tested 750750526",
        Fault::ProportionWithoutPot,
    );
}

#[test]
fn finding_a_leaver_holds_one_base_atom_more_here_after_the_last_collect() {
    stops(
        &leave_stream(),
        "step 7 (Collect(4)): other's base: ours moved by -4302206, tested by -4302207; the fills explain 0 between them, his open orders up to 0 less here",
        Fault::SliceIgnoresGapCap,
    );
}

// ------------------------------------------------------------------------------------------
// THE TESTED MODEL'S OWN ANSWERS, WRITTEN AS VECTORS (`vectors/tested/*.tvec.json`)
//
// The stage 1 builder builds the spot arithmetic of the tested model against these. A vector
// holds a stream with no borrow and, after every step, what the TESTED model holds: every
// balance, every share count, the pool's figures, every resting order, and each fill. No
// difference is added: these are not what this model answers today.
//
// WHY A FORM OF ITS OWN. A stage 1 vector (`vectors/README.md`) is compared whole: every
// transfer the service sends with its data, every event with every field, the final rows by
// address, the book with each generation's figures. Those are shapes of this service. The
// tested model has none of them (one holding a token, makers paid at once, no generations),
// so it cannot state them, and the stage 1 runner fails a vector that leaves any of them out.
// The form here is the smallest that carries what the tested model does have: the head and the
// steps of a stage 1 vector word for word (`tokens`, `accounts`, `funds`, `time`, `sender`,
// `action`, `args`), so a driver runs them as it runs any vector, and in place of `expect` a
// `tested` object. The files end in `.tvec.json`, which no reader of `.vec.json` picks up.
//
// WHAT IS NOT WRITTEN, because the tested model did not test it (CONTRACT-NOTES.md, 7 and 8):
// an entry after a fee was earned, leaving, collecting. Nor a take the tested model adds a
// surcharge to (5), nor a poke (no stage 1 action). The reader refuses each.
//
// THE READER'S OWN CHECKS. The mapping code can be wrong where the tested model is right, so
// after every step the reader checks what it read: no atom of either token is lost or made
// between balances, pool, fee pots and orders; the shares add up; a take's balances move by
// what the tested trade says, its parts add up, and one atom less handed would not move as
// much; an order rests at the price it names and offers the base atoms it names; a cancel
// gives back what the order offered; an entry costs the atoms it names. `Slip` plants a fault
// in the reading; each turns one of these red.
// ------------------------------------------------------------------------------------------

/// A fault planted in the judge's READING of the tested model: the mapping code, never the
/// tested model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slip {
    /// An order is placed one tick from the price it names.
    TickOneOff,
    /// A bid's quote is rounded down.
    BidRoundsDown,
    /// A take hands one atom more than the least.
    TakeNotLeast,
    /// The creator's locked shares are left out.
    LockForgotten,
    /// The fee pots are read without their scale of 2^32.
    PotNotScaled,
    /// Every balance is read from the next account.
    BalancesShifted,
    /// The reader writes what the tested model did not test.
    NothingRefused,
}

/// What the tested model holds after a step, in the vector's terms.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    balances: Vec<[u64; 2]>,
    shares: Vec<u64>,
    /// Base, quote, the fee pots of base and quote, the shares in all, the kept product.
    pool: [u128; 6],
    /// Number, who, the price's `m`, side, lend, the atoms it still offers.
    orders: Vec<(u64, usize, u64, u8, bool, u64)>,
}

/// A u64 or u128 of a vector: a decimal string.
fn s(n: impl ToString) -> Value {
    Value::String(n.to_string())
}

/// A step's `tested` object: what the step itself answered, then all the tested model holds.
fn told(seen: &Seen, own: Option<(&str, Value)>) -> Value {
    let mut o = serde_json::Map::new();
    if let Some((key, value)) = own {
        o.insert(key.into(), value);
    }
    let mut balances = vec![];
    for (i, b) in seen.balances.iter().enumerate() {
        for (k, token) in [BASE, QUOTE].into_iter().enumerate() {
            balances.push(json!({ "account": PEOPLE[i], "token": token, "amount": s(b[k]) }));
        }
    }
    o.insert("balances".into(), Value::Array(balances));
    let shares = seen
        .shares
        .iter()
        .enumerate()
        .map(|(i, n)| json!({ "account": PEOPLE[i], "amount": s(n) }));
    o.insert("shares".into(), Value::Array(shares.collect()));
    let p = seen.pool;
    o.insert(
        "pool".into(),
        json!({ "base": s(p[0]), "quote": s(p[1]), "feeBase": s(p[2]), "feeQuote": s(p[3]), "shares": s(p[4]), "product": s(p[5]) }),
    );
    let orders = seen.orders.iter().map(|o| {
        json!({ "order": s(o.0), "account": PEOPLE[o.1], "side": o.3, "kind": if o.4 { 2 } else { 1 },
            "limit": { "quote": s(o.2), "base": "4" }, "offers": s(o.5) })
    });
    o.insert("orders".into(), Value::Array(orders.collect()));
    Value::Object(o)
}

/// The tested model alone, read in the vector's terms.
struct Reader {
    t: tm::Market,
    now: u32,
    /// Number, who, the price's `m`, side, lend, the tick it was placed at.
    orders: Vec<(u64, usize, u64, u8, bool, i32)>,
    placed: u64,
    slip: Option<Slip>,
}

impl Reader {
    fn new(slip: Option<Slip>) -> Reader {
        // The tested model is made with its pool: it takes the pool from its creator's
        // wallet, as creating the market does here.
        let wallets = vec![[RICH, RICH]; PEOPLE.len()];
        let t = tm::Market::genesis(Params::r4(), &PEOPLE, &wallets, 0, X0, Y0);
        Reader {
            t,
            now: 1,
            orders: vec![],
            placed: 0,
            slip,
        }
    }

    fn slips(&self, slip: Slip) -> bool {
        self.slip == Some(slip)
    }

    fn see(&self) -> Seen {
        let n = PEOPLE.len();
        let from = |i: usize| {
            if self.slips(Slip::BalancesShifted) {
                (i + 1) % n
            } else {
                i
            }
        };
        // POOL SHARES: the 1,000 the tested model locks are the creator's here.
        let lock = |i: usize| {
            if i == 0 && !self.slips(Slip::LockForgotten) {
                LOCK
            } else {
                0
            }
        };
        // FEE POTS: atoms times 2^32 there.
        let pot = |k: usize| {
            if self.slips(Slip::PotNotScaled) {
                self.t.fees[k]
            } else {
                self.t.fees[k] >> 32
            }
        };
        let orders = self.orders.iter().map(|&(number, who, m, side, lend, at)| {
            let hold = if side == BUY { tm::QUOTE } else { tm::BASE };
            let level = self.t.book[hold].get(&at);
            let offers = level.and_then(|l| l.makers.get(&who).map(|shares| l.size_of(*shares)));
            (number, who, m, side, lend, offers.unwrap_or(0))
        });
        Seen {
            balances: (0..n).map(|i| self.t.wallet[from(i)]).collect(),
            shares: (0..n).map(|i| self.t.eq[i] + lock(i)).collect(),
            pool: [
                self.t.res[tm::BASE] as u128,
                self.t.res[tm::QUOTE] as u128,
                pot(tm::BASE),
                pot(tm::QUOTE),
                self.t.eq_total as u128,
                self.t.k,
            ],
            orders: orders.collect(),
        }
    }

    /// The checks that hold of what was read after every step.
    fn sound(&self, seen: &Seen) -> Result<(), String> {
        for k in 0..2 {
            let held: u128 = seen.balances.iter().map(|b| b[k] as u128).sum();
            // An ask offers base, a bid quote.
            let offered: u128 = seen
                .orders
                .iter()
                .filter(|o| (o.3 == BUY) as usize == k)
                .map(|o| o.5 as u128)
                .sum();
            let all = held + seen.pool[k] + seen.pool[2 + k] + offered;
            let given = PEOPLE.len() as u128 * RICH as u128;
            if all != given {
                return Err(format!(
                    "the reading loses or makes {} atoms: balances, pool, fee pot and orders hold {all}, the accounts were given {given}",
                    NAME[k]
                ));
            }
        }
        let shares: u128 = seen.shares.iter().map(|n| *n as u128).sum();
        if shares != seen.pool[4] {
            return Err(format!("the reading's shares do not add up: the accounts hold {shares}, the pool counts {}", seen.pool[4]));
        }
        Ok(())
    }

    /// One step of a stream: the vector's step, or nothing for time passing.
    fn step(&mut self, op: Op) -> Result<Option<Value>, String> {
        let before = self.see();
        let was = self.t.clone();
        let refuses = !self.slips(Slip::NothingRefused);
        let (who, action, args, own) = match op {
            // TIME.
            Op::Wait(secs) => {
                self.now += secs;
                self.t
                    .apply(&tm::Action::NewBlock { dt: secs as u64 })
                    .map_err(|e| e.0.to_string())?;
                return Ok(None);
            }
            // TAKES.
            Op::Buy(who, base) | Op::Sell(who, base) => {
                let buy = matches!(op, Op::Buy(..));
                let (sell, most) = if buy {
                    (tm::QUOTE, base.saturating_mul(400))
                } else {
                    (tm::BASE, base.saturating_mul(2))
                };
                let reach = |t: &Tested| {
                    if buy {
                        t.out >= base
                    } else {
                        t.relay_in + t.book_in >= base
                    }
                };
                let handed = least_handed(&self.t, who, sell, most, &reach)?
                    + self.slips(Slip::TakeNotLeast) as u64;
                let trade = tm::Action::Trade {
                    acct: who,
                    sell,
                    amount: handed,
                    min_out: 0,
                };
                self.t
                    .apply(&trade)
                    .map_err(|e| format!("the tested model refuses the trade: {}", e.0))?;
                let t = trade_of(&self.t).ok_or("the tested model made no trade")?;
                if refuses && (t.surcharge > 0 || t.stopped > 0) {
                    return Err(format!(
                        "not written from the tested model: it adds a surcharge of {} or stops with {} unfilled (5)",
                        t.surcharge, t.stopped
                    ));
                }
                let net = t.relay_in + t.book_in;
                if t.relay_out + t.book_out != t.out || net + t.fee + t.stopped != t.handed {
                    return Err(format!(
                        "the parts of the tested trade do not add up: {t:?}"
                    ));
                }
                if reaches(&was, who, sell, t.handed - 1, &reach) {
                    return Err(format!(
                        "the take is not the least: handed {}, one atom less moves as much",
                        t.handed
                    ));
                }
                // In the vector's terms: base and quote moved, then the pool's and the orders' parts.
                let (fb, fq, pb, pq, ob, oq) = if buy {
                    (t.out, net, t.relay_out, t.relay_in, t.book_out, t.book_in)
                } else {
                    (net, t.out, t.relay_in, t.relay_out, t.book_in, t.book_out)
                };
                if fb != base {
                    return Err(format!(
                        "the tested trade moves {fb} base atoms, the take names {base}"
                    ));
                }
                let after = self.see();
                let (pays, gets) = if buy { (1, 0) } else { (0, 1) };
                if before.balances[who][pays] != after.balances[who][pays] + (t.handed - t.stopped)
                    || after.balances[who][gets] != before.balances[who][gets] + t.out
                {
                    return Err(
                        "the taker's balances do not move by what the tested trade says".into(),
                    );
                }
                let worst = if buy {
                    json!({ "quote": s(u64::MAX), "base": "1" })
                } else {
                    json!({ "quote": "1", "base": s(u64::MAX) })
                };
                let args = json!({ "market": MK, "mode": 0, "side": if buy { BUY } else { SELL }, "amount": s(base), "worstPrice": worst, "atLeast": "0" });
                let fill = json!({ "base": s(fb), "quote": s(fq), "fee": s(t.fee),
                    "pool": { "base": s(pb), "quote": s(pq) }, "orders": { "base": s(ob), "quote": s(oq) } });
                (who, "take", args, Some(("fill", fill)))
            }
            // ORDERS.
            Op::Bid(who, m, base)
            | Op::Ask(who, m, base)
            | Op::LendBid(who, m, base)
            | Op::LendAsk(who, m, base) => {
                let side = if matches!(op, Op::Bid(..) | Op::LendBid(..)) {
                    BUY
                } else {
                    SELL
                };
                let lend = matches!(op, Op::LendBid(..) | Op::LendAsk(..));
                let exact = base as u128 * m as u128;
                let quote = if self.slips(Slip::BidRoundsDown) {
                    exact / 4
                } else {
                    exact.div_ceil(4)
                };
                let (hold, amount) = if side == BUY {
                    (tm::QUOTE, quote as u64)
                } else {
                    (tm::BASE, base)
                };
                let at = tick(m) + self.slips(Slip::TickOneOff) as i32;
                let post = if lend {
                    tm::Action::PostLend {
                        acct: who,
                        hold,
                        tick: at,
                        amount,
                    }
                } else {
                    tm::Action::Post {
                        acct: who,
                        hold,
                        tick: at,
                        amount,
                    }
                };
                self.t
                    .apply(&post)
                    .map_err(|e| format!("the tested model refuses the order: {}", e.0))?;
                self.placed += 1;
                self.orders.push((self.placed, who, m, side, lend, at));
                if self.t.price(at) != (m as u128) << 46 {
                    return Err(format!("the order rests at another price in the tested model than the {m}/4 it names"));
                }
                let after = self.see();
                let offers = after.orders.last().expect("the order").5;
                let buys = if side == BUY {
                    (offers as u128 * 4 / m as u128) as u64
                } else {
                    offers
                };
                if buys != base {
                    return Err(format!("the order offers {offers} atoms, {buys} base atoms at its price, not the {base} it names"));
                }
                if before.balances[who][hold] != after.balances[who][hold] + offers {
                    return Err("the maker's balance does not move by what the order offers".into());
                }
                let order = json!({ "market": MK, "mode": 0, "side": side, "amount": s(base),
                    "limit": { "quote": s(m), "base": "4" }, "kind": if lend { 2 } else { 1 } });
                (
                    who,
                    "placeLimit",
                    json!({ "order": order }),
                    Some(("order", s(self.placed))),
                )
            }
            Op::Cancel(who, m, side) => {
                let i = self
                    .orders
                    .iter()
                    .position(|o| (o.1, o.2, o.3) == (who, m, side));
                let i = i.ok_or("the stream cancels an order it did not place")?;
                let (number, at) = (self.orders[i].0, self.orders[i].5);
                let hold = if side == BUY { tm::QUOTE } else { tm::BASE };
                let cancel = tm::Action::Cancel {
                    acct: who,
                    hold,
                    tick: at,
                };
                self.t
                    .apply(&cancel)
                    .map_err(|e| format!("the tested model refuses the cancel: {}", e.0))?;
                self.orders.remove(i);
                let after = self.see();
                if after.balances[who][hold] != before.balances[who][hold] + before.orders[i].5 {
                    return Err("the cancel does not give back what the order offered".into());
                }
                (who, "cancel", json!({ "order": s(number) }), None)
            }
            // POOL SHARES: the entry names base atoms; the tested model is asked for the shares
            // they are worth, and must charge those base atoms.
            Op::Enter(who, base) => {
                if refuses && self.t.fees != [0, 0] {
                    return Err(
                        "not written from the tested model: an entry after a fee was earned (7)"
                            .into(),
                    );
                }
                let shares =
                    (base as u128 * self.t.eq_total as u128 / self.t.res[tm::BASE] as u128) as u64;
                let enter = tm::Action::AddEquity { acct: who, shares };
                self.t
                    .apply(&enter)
                    .map_err(|e| format!("the tested model refuses the entry: {}", e.0))?;
                let paid = self.t.events.iter().find_map(|e| match e {
                    tm::Event::EquityAdded { paid, .. } => Some(*paid),
                    _ => None,
                });
                let paid = paid.ok_or("the tested model added no shares")?;
                let after = self.see();
                if refuses && paid[tm::BASE] != base {
                    return Err(format!(
                        "the entry does not mean the same in both: {shares} shares cost {} base atoms there, it names {base}",
                        paid[tm::BASE]
                    ));
                }
                if (0..2).any(|k| before.balances[who][k] != after.balances[who][k] + paid[k])
                    || after.shares[who] != before.shares[who] + shares
                {
                    return Err("the entrant's balances or shares do not move by what the tested entry says".into());
                }
                let args = json!({ "market": MK, "token": BASE, "amount": s(base), "atMost": s(u64::MAX) });
                let entered = json!({ "shares": s(shares), "base": s(paid[tm::BASE]), "quote": s(paid[tm::QUOTE]) });
                (who, "enterInProportion", args, Some(("entered", entered)))
            }
            Op::Poke(_) | Op::Leave(..) | Op::Collect(_) => {
                if refuses {
                    return Err("not written from the tested model: a poke is no stage 1 action; leaving and collecting are 8".into());
                }
                return Ok(None);
            }
        };
        let after = self.see();
        self.sound(&after)?;
        Ok(Some(
            json!({ "time": self.now, "sender": PEOPLE[who], "action": action, "args": args, "tested": told(&after, own) }),
        ))
    }
}

const MADE: &str = "by model/judge/judge.rs from the tested model (exchange-margin-model at 43d171db86, Params::r4()); never edited by hand";
const HOW: [&str; 6] = [
    "This vector holds what the TESTED model answers, not what this model answers today. A driver runs `steps` as it runs a stage 1 vector's (the same `tokens`, `accounts`, `funds`, `time`, `sender`, `action`, `args`) and compares what `tested` states after each step. Nothing else is stated: no transfers, no events, no rows.",
    "`balances`: every account's spot balance of both tokens. The tested model pays a maker when his order is filled: a driver claims every open order after a take before it compares.",
    "`shares`: every account's pool shares; the 1,000 the tested model locks are counted as the creator's. `pool`: the reserves, the fee pots, the shares in all, and `product`, the product the pool is priced from.",
    "`orders`: every order still resting, with the atoms it still offers of the token it offers. Orders are numbered from 1 in the order they are placed.",
    "`fill` of a take: the base and quote moved (the fee is not in them), the fee, and the parts that went through the pool and through the orders. `entered`: the shares an entry gave and what it cost. `order`: the number of the order placed.",
    "Every u64 and u128 is a decimal string, as in a stage 1 vector.",
];

/// The tested model's answers to a stream, as a vector. `Err`: what the reader refuses to
/// write, or one of its own checks.
fn tested_vector(
    name: &str,
    note: &str,
    bears: &[&str],
    stream: &[Op],
    slip: Option<Slip>,
) -> Result<Value, String> {
    let mut r = Reader::new(slip);
    let first = r.see();
    r.sound(&first)
        .map_err(|e| format!("the market's creation: {e}"))?;
    let create = json!({ "base": BASE, "quote": QUOTE, "baseAmount": s(X0), "quoteAmount": s(Y0), "feePpm": FEE });
    let mut steps = vec![
        json!({ "time": 1, "sender": PEOPLE[0], "action": "createMarket", "args": create, "tested": told(&first, None) }),
    ];
    for (i, op) in stream.iter().enumerate() {
        if let Some(step) = r.step(*op).map_err(|e| format!("step {i} ({op:?}): {e}"))? {
            steps.push(step);
        }
    }
    let lend = stream
        .iter()
        .any(|op| matches!(op, Op::LendBid(..) | Op::LendAsk(..)));
    let config = if lend {
        json!({ "max_levels": 32, "open": PARTS })
    } else {
        json!({ "max_levels": 32 })
    };
    let tokens: Vec<Value> = [BASE, QUOTE]
        .iter()
        .map(|id| json!({ "id": id, "precision": 4, "listable": true }))
        .collect();
    let mut funds = vec![];
    for who in PEOPLE {
        for token in [BASE, QUOTE] {
            funds.push(json!({ "account": who, "token": token, "spot": s(RICH) }));
        }
    }
    Ok(
        json!({ "v": 1, "form": "tested 1", "name": name, "note": note, "made": MADE, "how": HOW, "bears": bears,
        "config": config, "tokens": tokens, "accounts": PEOPLE, "funds": funds, "steps": steps }),
    )
}

fn without_pokes(stream: Vec<Op>) -> Vec<Op> {
    stream
        .into_iter()
        .filter(|op| !matches!(op, Op::Poke(_)))
        .collect()
}

/// The streams written as vectors: name, note, the numbers of CONTRACT-NOTES.md ("the tested
/// spot arithmetic") each bears on, the stream.
fn vector_streams() -> Vec<(&'static str, &'static str, Vec<&'static str>, Vec<Op>)> {
    vec![
        (
            "tested-first-buy",
            "One buy of 1,000,000 base atoms from the first pool: the fee as a part of what is handed over, the pool leg from the kept product.",
            vec!["1", "2"],
            vec![Op::Buy(TAKER, 1_000_000)],
        ),
        (
            "tested-first-sell",
            "One sell of 1,000,000 base atoms into the first pool: the fee is of the base handed over.",
            vec!["1", "2"],
            vec![Op::Sell(TAKER, 1_000_000)],
        ),
        (
            "tested-pool-legs",
            "24 takes through the pool alone by two people, buys and sells in turn, with time between. After every leg the pool's quote is the kept product over its base, rounded up: an atom one leg rounds is given back by the next.",
            vec!["1", "2"],
            without_pokes(pool_stream()),
        ),
        (
            "tested-orders-as-found",
            "The judge's order stream: an ask at 150.25 and a bid at 149.75 by one maker, a buy that reaches the ask, a buy inside it, a sell through the pool, a sell that reaches the bid, both orders cancelled, a last buy. The maker is paid all the taker pays for the order's part. The sell that reaches the bid moves 466,670 base atoms through the pool.",
            vec!["1", "2", "3", "4"],
            without_pokes(order_stream(false)),
        ),
        (
            "tested-orders-in-part",
            "As tested-orders-as-found with sizes that do not divide: the bid's quote and every part fill round.",
            vec!["1", "2", "3", "4"],
            vec![
                Op::Ask(MAKER, 601, 500_001),
                Op::Bid(MAKER, 599, 500_001),
                Op::Buy(TAKER, 1_000_000),
                Op::Wait(30),
                Op::Buy(OTHER, 200_003),
                Op::Sell(TAKER, 1_200_000),
                Op::Wait(900),
                Op::Sell(TAKER, 900_000),
                Op::Cancel(MAKER, 601, SELL),
                Op::Cancel(MAKER, 599, BUY),
                Op::Wait(900),
                Op::Buy(OTHER, 400_000),
            ],
        ),
        (
            "tested-hand-over",
            "Four takes that each go from the pool to an order: two buys that reach an ask at 150.25, two sells that reach a bid at 150. Each order is cancelled after its take.",
            vec!["2", "3", "4"],
            vec![
                Op::Ask(MAKER, 601, 300_007),
                Op::Buy(TAKER, 900_000),
                Op::Cancel(MAKER, 601, SELL),
                Op::Wait(600),
                Op::Bid(MAKER, 600, 300_011),
                Op::Sell(TAKER, 950_000),
                Op::Cancel(MAKER, 600, BUY),
                Op::Wait(600),
                Op::Ask(MAKER, 601, 250_003),
                Op::Buy(OTHER, 1_000_000),
                Op::Cancel(MAKER, 601, SELL),
                Op::Wait(600),
                Op::Bid(MAKER, 600, 250_001),
                Op::Sell(OTHER, 1_050_000),
                Op::Cancel(MAKER, 600, BUY),
            ],
        ),
        (
            "tested-lend-orders-in-part",
            "Lend orders taken as resting orders are: a lend ask at 150.25 and a lend bid at 149.75, taken in part and cancelled. Nobody borrows. It needs stage 2's lend orders (`config.open`).",
            vec!["1", "2", "3", "4"],
            vec![
                Op::LendAsk(LENDER, 601, 1_100_003),
                Op::LendBid(LENDER, 599, 1_100_001),
                Op::Buy(TAKER, 1_000_000),
                Op::Wait(30),
                Op::Buy(OTHER, 200_003),
                Op::Sell(TAKER, 1_200_000),
                Op::Wait(900),
                Op::Sell(TAKER, 900_000),
                Op::Cancel(LENDER, 601, SELL),
                Op::Cancel(LENDER, 599, BUY),
            ],
        ),
        (
            "tested-entry-first",
            "Two entries in proportion before any fee is earned, then pool legs: the product the pool is priced from is set again by each entry.",
            vec!["2"],
            vec![
                Op::Enter(OTHER, 5_000_000),
                Op::Wait(10),
                Op::Enter(MAKER, 123_457),
                Op::Buy(TAKER, 300_000),
                Op::Wait(60),
                Op::Sell(TAKER, 450_000),
                Op::Buy(OTHER, 99_999),
            ],
        ),
    ]
}

#[test]
fn the_tested_vectors_are_the_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../vectors/tested");
    let write = std::env::var_os("EX_JUDGE_WRITE").is_some();
    for (name, note, bears, stream) in vector_streams() {
        let v = tested_vector(name, note, &bears, &stream, None)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let text = ex_model::vector::to_text(&v);
        let file = dir.join(format!("{name}.tvec.json"));
        if write {
            std::fs::create_dir_all(&dir).expect("the folder");
            std::fs::write(&file, &text).expect("the file");
        }
        let there = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(
            there == text,
            "{name}: the file is not what the judge writes now (EX_JUDGE_WRITE=1 writes it)"
        );
    }
}

#[test]
fn the_vector_streams_are_streams_the_judge_compares() {
    for (name, _, _, stream) in vector_streams() {
        judge(&stream, Faults::NONE).unwrap_or_else(|e| panic!("{name}: the two differ at {e}"));
        seen(
            &stream,
            Fault::TakeFeeNotTaken,
            "our fee, on top of each part",
        );
    }
}

#[test]
fn a_slip_in_the_reading_turns_one_of_its_checks_red() {
    let streams = vector_streams();
    let of = |name: &str| {
        streams
            .iter()
            .find(|v| v.0 == name)
            .expect("the stream")
            .3
            .clone()
    };
    for (slip, name, says) in [
        (
            Slip::TickOneOff,
            "tested-orders-in-part",
            "the order rests at another price",
        ),
        (
            Slip::BidRoundsDown,
            "tested-orders-in-part",
            "base atoms at its price, not the 500001 it names",
        ),
        (
            Slip::TakeNotLeast,
            "tested-first-buy",
            "the take is not the least",
        ),
        (
            Slip::TakeNotLeast,
            "tested-first-sell",
            "the take is not the least",
        ),
        (
            Slip::LockForgotten,
            "tested-first-buy",
            "the reading's shares do not add up",
        ),
        (
            Slip::PotNotScaled,
            "tested-pool-legs",
            "the reading loses or makes quote atoms",
        ),
        (
            Slip::BalancesShifted,
            "tested-pool-legs",
            "the taker's balances do not move",
        ),
    ] {
        let stream = of(name);
        tested_vector(name, "", &[], &stream, None).unwrap_or_else(|e| panic!("{name}: {e}"));
        let e = tested_vector(name, "", &[], &stream, Some(slip))
            .expect_err(&format!("{slip:?} is not seen"));
        assert!(e.contains(says), "{slip:?}: seen, but as: {e}");
    }
}

#[test]
fn the_reader_writes_nothing_the_tested_model_did_not_test() {
    for (stream, says) in [
        (
            vec![Op::Buy(TAKER, 500_000), Op::Enter(OTHER, 5_000_000)],
            "an entry after a fee was earned (7)",
        ),
        (leave_stream(), "leaving and collecting are 8"),
        (
            vec![Op::Buy(TAKER, 4_000_000)],
            "it adds a surcharge of 658501",
        ),
        (
            vec![Op::Buy(TAKER, 100_000), Op::Poke(OTHER)],
            "a poke is no stage 1 action",
        ),
    ] {
        let e = tested_vector("x", "", &[], &stream, None).expect_err("it is written");
        assert!(e.contains(says), "refused, but as: {e}");
        // With the planted slip that takes the refusals out, this refusal is not made (the
        // stream is written, or another of the reader's checks stops it).
        let slipped = tested_vector("x", "", &[], &stream, Some(Slip::NothingRefused));
        assert!(
            slipped.err().is_none_or(|e| !e.contains(says)),
            "the slip does not move it"
        );
    }
}
