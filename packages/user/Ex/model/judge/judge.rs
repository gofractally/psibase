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
//!
//! THE PROTECTIONS (the averages, the limit, the surcharge) AND A LEVEL TAKEN WHOLE are not
//! compared by the carried differences above: there the two differ by far more than atoms.
//! The tested model's answers to such streams are written as vectors (`further_streams`), and
//! at the end of this file each of those streams is run through this model alone, beside the
//! vector (`side_by_side`): every step at which the two differ is pinned with the figures of
//! both. That list is what the stage 2 rebuild has to close.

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

/// OUR market as every stream begins: the first pool, made at `at`, every part of stage 2 open.
fn our_market(ledger: Ledger, faults: Faults, at: u32) -> Model {
    let mut ours = Model::new(ledger);
    ours.faults = faults;
    ours.apply(
        at,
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
    ours.apply(at, "ex", &Action::Two(Action2::SetOpen { bits: PARTS }))
        .expect("the parts of stage 2");
    ours
}

/// OUR ledger as every stream begins: both tokens, every person rich in both.
fn our_ledger() -> Ledger {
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
    ledger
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
        let ours = our_market(our_ledger(), faults, 1);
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
// an entry after a fee was earned, leaving, collecting. The reader refuses each.
//
// THE PROTECTIONS (CONTRACT-NOTES.md, "the tested spot protections"). A vector either reads
// them or does not (`Reader.wide`). One that does not is written as before, and the reader
// refuses a take the tested model adds a surcharge to or stops, and a poke: the form has no
// place for them. One that does states them in the form's extension (`HOW_WIDE`, `EXTENDED`):
// a take's surcharge and the pot it is kept in; a take the limit stops (what was filled, what
// was not; read from the trade the tested model makes when it is offered more than it will
// use); a take refused at the limit, in the tested model's words; a poke; and after every
// step the clock (the average, the three figures of the deviation, the two limits). Its
// market is created at second 86,400 (`DAY`).
//
// THE READER'S OWN CHECKS. The mapping code can be wrong where the tested model is right, so
// after every step the reader checks what it read: no atom of either token is lost or made
// between balances, pool, fee pots, surcharge pots and orders; the shares add up; a take's
// balances move by what the tested trade says it took, its parts add up, and one atom less
// handed would not move as much; an order rests at the price it names and offers the base
// atoms it names; no order is listed that the tested model holds no more; a cancel gives back
// what the order offered; an entry costs the atoms it names. Where the protections are read:
// the fee pot and the surcharge pot move by the fee less its surcharge and by the surcharge;
// only the limit's refusal is written as a refusal; the limits read are where the average
// read puts them (worked out again with this model's port of the logarithm and the power);
// the deviation read is what the variance read gives; the last sample and the running sum
// read are what the reader's own count of the price and the seconds gives (`Sampling`).
// `Slip` plants a fault in the reading; each turns one of these red.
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
    /// An order the tested model filled whole is still listed.
    FilledOrderKept,
    /// (The protections.) The surcharge pot is left out.
    SurchargePotForgotten,
    /// (The protections.) A take's surcharge is not read apart from its fee.
    SurchargeNotSplit,
    /// (The protections.) What a stopped take offered is read as what it paid.
    OfferedAsTaken,
    /// (The protections.) Any refusal of the tested model is written as the step's answer.
    AnyRefusalWritten,
    /// (The protections.) The average is read without its last 16 bits.
    SlowNotScaled,
    /// (The protections.) The variance is read as a fee pot is, without 32 bits.
    VarianceScaled,
    /// (The protections.) The last sample is read from the price as it stands.
    SampleIsPrice,
    /// (The protections.) A poke is written and not handed to the tested model.
    PokeNotHanded,
}

/// The tested model's refusal of a take when its pool is at the limit and no order rests.
const AT_THE_LIMIT: &str =
    "trade: nothing fills: the relay is at its speed limit and no order rests beyond it";
/// The tested model's `speed_ppm`, `LQ_PER_PPM`, most amount, sample and floor of a deviation.
const SPEED: i128 = 50_000;
const LQ_PER_PPM: i128 = 6_196;
const MOST: u128 = (1 << 40) - 1;
const SAMPLE: u64 = 300;
const FLOOR: u128 = 2_500 * 6_196;
/// The time a vector that reads the protections creates its market at: a whole day, so that
/// the tested model's clock (0 at creation) and the vector's times cross every whole 300
/// seconds, hour and day together.
const DAY: u32 = 86_400;

/// The clock of the tested model as a vector states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Clock {
    /// The slow average: log2 of the price times 2^48.
    slow: i64,
    variance: u128,
    /// The last sample, and the running sum of the price times the seconds it stood.
    sample: i64,
    sum: i128,
    deviation: u64,
    /// The pool's base reserve where a sell's pool leg stops; its quote reserve where a buy's does.
    limit: [u64; 2],
}

/// THE READER'S OWN COUNT of the two sampling figures, from the price that stood and the
/// seconds it stood (the tested model's rule, model.rs:853-881, without its variance): the
/// reading of `sample` and `sum` is held against it.
#[derive(Clone, Copy, Debug)]
struct Sampling {
    sum: i128,
    last: i64,
    at: u64,
}

impl Sampling {
    /// The first action of a block at `now`; `lq` stood since the last one.
    fn step(&mut self, lq: i64, now: u64) {
        if now == self.at {
            return;
        }
        let (mut t, mut ends) = (self.at, 0);
        loop {
            let end = (t / SAMPLE + 1) * SAMPLE;
            if end > now {
                break;
            }
            if ends == 2 {
                t = now / SAMPLE * SAMPLE;
                break;
            }
            self.sum += lq as i128 * (end - t) as i128;
            self.last = (self.sum / SAMPLE as i128) as i64;
            self.sum = 0;
            t = end;
            ends += 1;
        }
        self.sum += lq as i128 * (now - t) as i128;
        self.at = now;
    }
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
    /// The surcharge pots of base and quote (always read; written where the protections are).
    surcharge: [u128; 2],
    /// Read where the protections are read.
    clock: Option<Clock>,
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
    let mut pool = json!({ "base": s(p[0]), "quote": s(p[1]), "feeBase": s(p[2]), "feeQuote": s(p[3]), "shares": s(p[4]), "product": s(p[5]) });
    if seen.clock.is_some() {
        pool["surchargeBase"] = s(seen.surcharge[0]);
        pool["surchargeQuote"] = s(seen.surcharge[1]);
    }
    o.insert("pool".into(), pool);
    let orders = seen.orders.iter().map(|o| {
        json!({ "order": s(o.0), "account": PEOPLE[o.1], "side": o.3, "kind": if o.4 { 2 } else { 1 },
            "limit": { "quote": s(o.2), "base": "4" }, "offers": s(o.5) })
    });
    o.insert("orders".into(), Value::Array(orders.collect()));
    if let Some(c) = seen.clock {
        o.insert(
            "clock".into(),
            json!({ "slow": s(c.slow), "variance": s(c.variance), "sample": s(c.sample), "sum": s(c.sum),
                "deviation": s(c.deviation), "sellLimit": s(c.limit[0]), "buyLimit": s(c.limit[1]) }),
        );
    }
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
    /// THE PROTECTIONS are read (a surcharge, a take stopped at the limit, a poke, the clock)
    /// and written in the form's extension; without it a stream that meets one is refused.
    wide: bool,
    sampling: Sampling,
}

impl Reader {
    fn new(slip: Option<Slip>, wide: bool) -> Reader {
        // The tested model is made with its pool: it takes the pool from its creator's
        // wallet, as creating the market does here.
        let wallets = vec![[RICH, RICH]; PEOPLE.len()];
        let t = tm::Market::genesis(Params::r4(), &PEOPLE, &wallets, 0, X0, Y0);
        assert_eq!(
            (
                t.p.speed_ppm as i128,
                t.p.dir.vol_sample,
                t.p.dir.vol_window / t.p.dir.vol_sample
            ),
            (SPEED, SAMPLE, 12),
            "the tested model's limit and sampling are the ones the reader counts with"
        );
        let sampling = Sampling {
            sum: 0,
            last: t.lq(),
            at: t.now,
        };
        Reader {
            t,
            now: if wide { DAY } else { 1 },
            orders: vec![],
            placed: 0,
            slip,
            wide,
            sampling,
        }
    }

    fn slips(&self, slip: Slip) -> bool {
        self.slip == Some(slip)
    }

    /// ORDERS: what an order still offers in the tested model; none when it holds it no more.
    fn offers(&self, who: usize, side: u8, at: i32) -> Option<u64> {
        let hold = if side == BUY { tm::QUOTE } else { tm::BASE };
        let level = self.t.book[hold].get(&at)?;
        level.makers.get(&who).map(|shares| level.size_of(*shares))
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
            (
                number,
                who,
                m,
                side,
                lend,
                self.offers(who, side, at).unwrap_or(0),
            )
        });
        // THE SURCHARGE POTS: atoms times 2^32 there, as the fee pots.
        let surcharge = [tm::BASE, tm::QUOTE].map(|k| {
            if self.slips(Slip::SurchargePotForgotten) {
                0
            } else if self.slips(Slip::PotNotScaled) {
                self.t.surcharge[k]
            } else {
                self.t.surcharge[k] >> 32
            }
        });
        // THE CLOCK: the average is log2 of the price times 2^48 in both.
        let clock = self.wide.then(|| Clock {
            slow: if self.slips(Slip::SlowNotScaled) {
                self.t.avg.slow >> 16
            } else {
                self.t.avg.slow
            },
            variance: if self.slips(Slip::VarianceScaled) {
                self.t.avg.var >> 32
            } else {
                self.t.avg.var
            },
            sample: if self.slips(Slip::SampleIsPrice) {
                self.t.lq()
            } else {
                self.t.avg.last
            },
            sum: self.t.vol_acc,
            deviation: self.t.sigma_q32(),
            limit: [tm::BASE, tm::QUOTE].map(|k| self.t.schedule(k).stop.unwrap_or(0)),
        });
        Seen {
            surcharge,
            clock,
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
            let all = held + seen.pool[k] + seen.pool[2 + k] + seen.surcharge[k] + offered;
            let given = PEOPLE.len() as u128 * RICH as u128;
            if all != given {
                return Err(format!(
                    "the reading loses or makes {} atoms: balances, pool, fee pot and orders hold {all}, the accounts were given {given}",
                    NAME[k]
                ));
            }
        }
        if let Some(o) = seen.orders.iter().find(|o| o.5 == 0) {
            return Err(format!(
                "order {} is listed and the tested model holds it no more",
                o.0
            ));
        }
        if let Some(c) = seen.clock {
            // THE LIMITS, worked out again from the average as read and the pool's product,
            // with this model's port of the tested logarithm and power (`clock.rs`).
            let lk = ex_model::clock::log2_q32(seen.pool[5]) as i128;
            let slow = (c.slow >> 16) as i128;
            let at =
                |e0: i128| ex_model::clock::exp2_int((e0 + SPEED * LQ_PER_PPM) >> 1, MOST) as u64;
            if c.limit != [at(lk - slow), at(lk + slow)] {
                return Err(format!(
                    "the limits read, {:?}, are not where the average read puts them, {:?}",
                    c.limit,
                    [at(lk - slow), at(lk + slow)]
                ));
            }
            // THE DEVIATION, worked out again from the variance as read.
            let deviation = ex_model::clock::isqrt(c.variance * 12).max(FLOOR) as u64;
            if c.deviation != deviation {
                return Err(format!(
                    "the deviation read, {}, is not what the variance read gives, {deviation}",
                    c.deviation
                ));
            }
            // THE SAMPLING, against the reader's own count.
            if (c.sum, c.sample) != (self.sampling.sum, self.sampling.last) {
                return Err(format!(
                    "the sampling read (sum {}, last sample {}) is not the price times the seconds it stood (sum {}, last sample {})",
                    c.sum, c.sample, self.sampling.sum, self.sampling.last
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
                let worst = if buy {
                    json!({ "quote": s(u64::MAX), "base": "1" })
                } else {
                    json!({ "quote": "1", "base": s(u64::MAX) })
                };
                let args = json!({ "market": MK, "mode": 0, "side": if buy { BUY } else { SELL }, "amount": s(base), "worstPrice": worst, "atLeast": "0" });
                let offer = |amount: u64| tm::Action::Trade {
                    acct: who,
                    sell,
                    amount,
                    min_out: 0,
                };
                // THE LIMIT (where the protections are read): what the tested model does when
                // it is offered all of `most`. Past its limit its fill is the same whatever
                // more is offered, so a take it stops is read from that trade.
                let mut part = false;
                if self.wide {
                    let mut probe = self.t.clone();
                    match probe.apply(&offer(most)) {
                        Err(e) => {
                            if e.0 != AT_THE_LIMIT && !self.slips(Slip::AnyRefusalWritten) {
                                return Err(format!(
                                    "the tested model refuses the take for another reason than its limit: {}",
                                    e.0
                                ));
                            }
                            // REFUSED: nothing is kept of a refused action there, its clock
                            // step included.
                            let after = self.see();
                            self.sound(&after)?;
                            let refused = ("refused", Value::String(e.0.into()));
                            return Ok(Some(
                                json!({ "time": self.now, "sender": PEOPLE[who], "action": "take", "args": args, "tested": told(&after, Some(refused)) }),
                            ));
                        }
                        Ok(()) => {
                            let t = trade_of(&probe).ok_or("the tested model made no trade")?;
                            part = t.stopped > 0 && !reach(&t);
                        }
                    }
                }
                let handed = if part {
                    most
                } else {
                    least_handed(&self.t, who, sell, most, &reach)?
                        + self.slips(Slip::TakeNotLeast) as u64
                };
                self.t
                    .apply(&offer(handed))
                    .map_err(|e| format!("the tested model refuses the trade: {}", e.0))?;
                let t = trade_of(&self.t).ok_or("the tested model made no trade")?;
                if !self.wide && refuses && (t.surcharge > 0 || t.stopped > 0) {
                    return Err(format!(
                        "not written from the tested model: it adds a surcharge of {} or stops with {} unfilled (5)",
                        t.surcharge, t.stopped
                    ));
                }
                // What the tested trade says it took is what reached the pool and the makers
                // and the fee; what it was offered beyond that is not in it.
                let net = t.relay_in + t.book_in;
                if t.relay_out + t.book_out != t.out || net + t.fee != t.handed {
                    return Err(format!(
                        "the parts of the tested trade do not add up: {t:?}"
                    ));
                }
                if !part && reaches(&was, who, sell, t.handed - 1, &reach) {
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
                if (part && fb >= base) || (!part && fb != base) {
                    return Err(format!(
                        "the tested trade moves {fb} base atoms, the take names {base}"
                    ));
                }
                // ORDERS: an order filled whole is no order there.
                if !self.slips(Slip::FilledOrderKept) {
                    let held: Vec<bool> = self
                        .orders
                        .iter()
                        .map(|o| self.offers(o.1, o.3, o.5).is_some())
                        .collect();
                    let mut held = held.into_iter();
                    self.orders.retain(|_| held.next().unwrap_or(true));
                }
                let after = self.see();
                let (pays, gets) = if buy { (1, 0) } else { (0, 1) };
                // STOPPED: what was offered and not used is not taken.
                let taken = if self.slips(Slip::OfferedAsTaken) {
                    t.handed + t.stopped
                } else {
                    t.handed
                };
                if before.balances[who][pays] != after.balances[who][pays] + taken
                    || after.balances[who][gets] != before.balances[who][gets] + t.out
                {
                    return Err(
                        "the taker's balances do not move by what the tested trade says".into(),
                    );
                }
                let mut fill = json!({ "base": s(fb), "quote": s(fq), "fee": s(t.fee),
                    "pool": { "base": s(pb), "quote": s(pq) }, "orders": { "base": s(ob), "quote": s(oq) } });
                if self.wide {
                    // THE SURCHARGE: a part of the fee, kept in a pot of its own there.
                    let surcharge = if self.slips(Slip::SurchargeNotSplit) {
                        0
                    } else {
                        t.surcharge
                    };
                    if after.pool[2 + pays] != before.pool[2 + pays] + (t.fee - surcharge) as u128
                        || after.surcharge[pays] != before.surcharge[pays] + surcharge as u128
                    {
                        return Err("the fee pot and the surcharge pot do not move by the fee less its surcharge and by the surcharge".into());
                    }
                    fill["surcharge"] = s(surcharge);
                    fill["unfilled"] = s(base - fb);
                }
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
            // A POKE (where the protections are read): stage 2's `poke`. Its answer is the clock.
            Op::Poke(who) if self.wide => {
                if !self.slips(Slip::PokeNotHanded) {
                    self.t
                        .apply(&tm::Action::Poke { acct: who })
                        .map_err(|e| format!("the tested model refuses the poke: {}", e.0))?;
                }
                (who, "poke", json!({ "market": MK }), None)
            }
            Op::Poke(_) | Op::Leave(..) | Op::Collect(_) => {
                if refuses {
                    return Err("not written from the tested model: a poke is no stage 1 action; leaving and collecting are 8".into());
                }
                return Ok(None);
            }
        };
        // THE CLOCK steps with the first action of a block the tested model takes; the price
        // before it stood since the last.
        self.sampling.step(was.lq(), self.t.now);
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

/// What a vector that reads THE PROTECTIONS says beside `HOW`, and the keys it adds to the
/// form. Why the form is extended there and only there: "tested 1" has no place for a
/// surcharge, for a take the limit stops, for a refusal or for the clock, and those are what
/// the tested model answers in such a stream. A vector without them is written as before.
const HOW_WIDE: [&str; 5] = [
    "THE PROTECTIONS are read in this vector, and it states more than a vector without them: `extended` names the keys added. A driver that does not know them must not call the vector passed.",
    "`fill.fee` is all the taker paid beyond what reached the pool and the makers; `fill.surcharge` is the part of it above the market's fee. The tested model keeps the two in pots of their own: `pool.feeBase` and `pool.feeQuote` hold the fee at the market's rate, `pool.surchargeBase` and `pool.surchargeQuote` the rest.",
    "`fill.unfilled`: the base atoms the take names that were not filled, because the pool stood at its limit and no order rested beyond. Nothing is taken for them. `refused`: the tested model refuses the step, in its own words; a driver expects a refusal and nothing moved.",
    "`clock`, after the step: `slow`, the slow average (log2 of the price, times 2^48); `variance`, `sample` and `sum`, the three figures the deviation is kept in (the variance, the last sample, the running sum of the price times the seconds it stood); `deviation`, what they give; `sellLimit`, the pool's base reserve at which a sell's pool leg stops, and `buyLimit`, its quote reserve at which a buy's does.",
    "The market is created at second 86,400: the tested model's clock is 0 at creation and it samples at every whole 300 seconds of it, so the vector's times and its clock cross every whole 300 seconds, hour and day together. `poke` is stage 2's.",
];
const EXTENDED: [&str; 6] = [
    "fill.surcharge",
    "fill.unfilled",
    "refused",
    "pool.surchargeBase",
    "pool.surchargeQuote",
    "clock",
];

/// The tested model's answers to a stream, as a vector. `wide`: the protections are read.
/// `Err`: what the reader refuses to write, or one of its own checks.
fn tested_vector(
    name: &str,
    note: &str,
    bears: &[&str],
    stream: &[Op],
    slip: Option<Slip>,
    wide: bool,
) -> Result<Value, String> {
    let mut r = Reader::new(slip, wide);
    let first = r.see();
    r.sound(&first)
        .map_err(|e| format!("the market's creation: {e}"))?;
    let create = json!({ "base": BASE, "quote": QUOTE, "baseAmount": s(X0), "quoteAmount": s(Y0), "feePpm": FEE });
    let mut steps = vec![
        json!({ "time": r.now, "sender": PEOPLE[0], "action": "createMarket", "args": create, "tested": told(&first, None) }),
    ];
    for (i, op) in stream.iter().enumerate() {
        if let Some(step) = r.step(*op).map_err(|e| format!("step {i} ({op:?}): {e}"))? {
            steps.push(step);
        }
    }
    let lend = stream
        .iter()
        .any(|op| matches!(op, Op::LendBid(..) | Op::LendAsk(..)));
    let config = if lend || wide {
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
    let mut v = serde_json::Map::new();
    v.insert("v".into(), json!(1));
    v.insert("form".into(), json!("tested 1"));
    v.insert("name".into(), json!(name));
    v.insert("note".into(), json!(note));
    v.insert("made".into(), json!(MADE));
    if wide {
        let how: Vec<&str> = HOW.iter().chain(&HOW_WIDE).copied().collect();
        v.insert("how".into(), json!(how));
        v.insert("bears".into(), json!(bears));
        v.insert("extended".into(), json!(EXTENDED));
    } else {
        v.insert("how".into(), json!(HOW));
        v.insert("bears".into(), json!(bears));
    }
    v.insert("config".into(), config);
    v.insert("tokens".into(), json!(tokens));
    v.insert("accounts".into(), json!(PEOPLE));
    v.insert("funds".into(), json!(funds));
    v.insert("steps".into(), json!(steps));
    Ok(Value::Object(v))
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

/// THE PROTECTIONS and A LEVEL FILLED WHOLE as the tested model answers them: name, note, the
/// letters of CONTRACT-NOTES.md ("the tested spot protections") each bears on, the stream, and
/// whether the protections are read (the form's extension).
#[allow(clippy::type_complexity)]
fn further_streams() -> Vec<(&'static str, &'static str, Vec<&'static str>, Vec<Op>, bool)> {
    vec![
        (
            "tested-ask-filled-whole",
            "One maker's ask at 150.25 taken whole by a buy that goes on through the pool, then a buy through the pool alone: the maker is paid all the taker pays for the order, and the order is gone. No surcharge is reached.",
            vec!["3", "F"],
            vec![
                Op::Ask(MAKER, 601, 300_007),
                Op::Buy(TAKER, 1_150_000),
                Op::Wait(30),
                Op::Buy(OTHER, 200_000),
            ],
            false,
        ),
        (
            "tested-bid-filled-whole",
            "One maker's bid for 300,011 base atoms at 149.75 taken whole by a sell that goes on through the pool. The bid holds 44,926,648 quote atoms; to take them all the taker hands the order 300,012 base atoms, one more than the order names, and the maker gets them. No surcharge is reached.",
            vec!["3", "F"],
            vec![
                Op::Bid(MAKER, 599, 300_011),
                Op::Sell(TAKER, 1_150_000),
                Op::Wait(30),
                Op::Sell(OTHER, 200_000),
            ],
            false,
        ),
        (
            "tested-surcharge-buy",
            "One buy of 4,000,000 base atoms from the first pool: the pool's price goes 0.8% over the average and the part beyond the first 0.25% pays more than the market's fee, band by band.",
            vec!["A", "C"],
            vec![Op::Buy(TAKER, 4_000_000)],
            true,
        ),
        (
            "tested-surcharge-sell",
            "One sell of 4,000,000 base atoms into the first pool: the surcharge is of the base handed over.",
            vec!["A", "C"],
            vec![Op::Sell(TAKER, 4_000_000)],
            true,
        ),
        (
            "tested-surcharge-ask-reached-early",
            "An ask of 300,000 base atoms at 151 and a buy of 2,800,000: where the pool's part pays a surcharge the order is taken before the pool's price reaches 151 (here at 150.79), because it is the cheaper fill for the taker. The buy ends inside the order; the order's part pays the market's fee alone.",
            vec!["C", "F"],
            vec![Op::Ask(MAKER, 604, 300_000), Op::Buy(TAKER, 2_800_000)],
            true,
        ),
        (
            "tested-surcharge-ask-whole",
            "The same ask and a buy of 4,100,000: pool, the ask whole, pool again.",
            vec!["C", "F"],
            vec![Op::Ask(MAKER, 604, 300_000), Op::Buy(TAKER, 4_100_000)],
            true,
        ),
        (
            "tested-surcharge-bid-whole",
            "A bid for 300,011 base atoms at 149 (its quote divides) and a sell of 4,100,000: pool, the bid whole, pool again.",
            vec!["C", "F"],
            vec![Op::Bid(MAKER, 596, 300_011), Op::Sell(TAKER, 4_100_000)],
            true,
        ),
        (
            "tested-limit-buy",
            "Buys past the limit, with time between. A buy of 30,000,000 base atoms is filled up to the limit (5.127% over the average) and the rest is not taken; a second buy in the same block is refused; a sell the other way is taken at the market's fee. A minute later, ten minutes later and an hour after that the average has followed the price and each buy is filled up to where the limit then stands; the deviation has grown with the move, so the surcharge starts later.",
            vec!["A", "B", "C", "E"],
            vec![
                Op::Buy(TAKER, 30_000_000),
                Op::Buy(OTHER, 1_000_000),
                Op::Sell(OTHER, 1_000_000),
                Op::Wait(60),
                Op::Buy(OTHER, 30_000_000),
                Op::Wait(540),
                Op::Poke(OTHER),
                Op::Buy(TAKER, 30_000_000),
                Op::Sell(OTHER, 5_000_000),
                Op::Wait(3_600),
                Op::Buy(TAKER, 30_000_000),
            ],
            true,
        ),
        (
            "tested-limit-sell",
            "Sells past the limit (4.877% under the average), with time between: filled up to the limit, the rest not taken; a second sell in the block refused; a buy the other way taken.",
            vec!["A", "B", "C", "E"],
            vec![
                Op::Sell(TAKER, 40_000_000),
                Op::Sell(OTHER, 1_000_000),
                Op::Buy(OTHER, 1_000_000),
                Op::Wait(300),
                Op::Sell(TAKER, 40_000_000),
                Op::Wait(300),
                Op::Poke(OTHER),
                Op::Wait(7_200),
                Op::Sell(OTHER, 40_000_000),
            ],
            true,
        ),
        (
            "tested-limit-order-beyond",
            "Orders beyond the limit are still filled. An ask of 2,000,000 base atoms at 158 rests beyond it: a buy of 30,000,000 takes the pool's part, the ask whole (before the pool's price reaches it: the surcharge), the pool up to the limit, and stops. An ask of 1,000,000 at 160 placed then is taken by the next buys at the market's fee with the pool standing still; when it is gone the buy stops.",
            vec!["B", "C", "E", "F"],
            vec![
                Op::Ask(MAKER, 632, 2_000_000),
                Op::Buy(TAKER, 30_000_000),
                Op::Ask(MAKER, 640, 1_000_000),
                Op::Buy(OTHER, 500_000),
                Op::Buy(OTHER, 2_000_000),
            ],
            true,
        ),
    ]
}

#[test]
fn the_tested_vectors_are_the_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../vectors/tested");
    let write = std::env::var_os("EX_JUDGE_WRITE").is_some();
    let plain = vector_streams()
        .into_iter()
        .map(|(name, note, bears, stream)| (name, note, bears, stream, false));
    for (name, note, bears, stream, wide) in plain.chain(further_streams()) {
        let v = tested_vector(name, note, &bears, &stream, None, wide)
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
        tested_vector(name, "", &[], &stream, None, false)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let e = tested_vector(name, "", &[], &stream, Some(slip), false)
            .expect_err(&format!("{slip:?} is not seen"));
        assert!(e.contains(says), "{slip:?}: seen, but as: {e}");
    }
}

#[test]
fn a_slip_in_reading_the_protections_turns_one_of_its_checks_red() {
    let streams = further_streams();
    let of = |name: &str| {
        let v = streams.iter().find(|v| v.0 == name).expect("the stream");
        (v.3.clone(), v.4)
    };
    for (slip, name, says) in [
        (
            Slip::FilledOrderKept,
            "tested-ask-filled-whole",
            "order 1 is listed and the tested model holds it no more",
        ),
        (
            Slip::FilledOrderKept,
            "tested-limit-order-beyond",
            "order 1 is listed and the tested model holds it no more",
        ),
        (
            Slip::SurchargePotForgotten,
            "tested-surcharge-buy",
            "the fee pot and the surcharge pot do not move",
        ),
        (
            Slip::SurchargeNotSplit,
            "tested-surcharge-sell",
            "the fee pot and the surcharge pot do not move",
        ),
        (
            Slip::PotNotScaled,
            "tested-surcharge-bid-whole",
            "the fee pot and the surcharge pot do not move",
        ),
        (
            Slip::OfferedAsTaken,
            "tested-limit-buy",
            "the taker's balances do not move",
        ),
        (
            Slip::OfferedAsTaken,
            "tested-limit-sell",
            "the taker's balances do not move",
        ),
        (
            Slip::SlowNotScaled,
            "tested-surcharge-buy",
            "are not where the average read puts them",
        ),
        (
            Slip::VarianceScaled,
            "tested-limit-buy",
            "is not what the variance read gives",
        ),
        (
            Slip::SampleIsPrice,
            "tested-limit-sell",
            "is not the price times the seconds it stood",
        ),
        (
            Slip::PokeNotHanded,
            "tested-limit-buy",
            "step 6 (Poke(4)): the sampling read",
        ),
    ] {
        let (stream, wide) = of(name);
        tested_vector(name, "", &[], &stream, None, wide).unwrap_or_else(|e| panic!("{name}: {e}"));
        let e = tested_vector(name, "", &[], &stream, Some(slip), wide)
            .expect_err(&format!("{slip:?} is not seen"));
        assert!(e.contains(says), "{slip:?}: seen, but as: {e}");
    }
    // A REFUSAL is written only when it is the limit's. The tested model takes no trade of
    // under 10,000 atoms: a sell of 4,000 is refused there for that, and is not written.
    let small = [Op::Sell(TAKER, 4_000)];
    let e = tested_vector("x", "", &[], &small, None, true).expect_err("it is written");
    assert!(
        e.contains("for another reason than its limit: trade: below the least order"),
        "refused, but as: {e}"
    );
    tested_vector("x", "", &[], &small, Some(Slip::AnyRefusalWritten), true)
        .expect("with the slip any refusal is written");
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
        let e = tested_vector("x", "", &[], &stream, None, false).expect_err("it is written");
        assert!(e.contains(says), "refused, but as: {e}");
        // 7 and 8 are not written where the protections are read either.
        if says.ends_with("(7)") || says.ends_with("8") {
            let e = tested_vector("x", "", &[], &stream, None, true).expect_err("it is written");
            assert!(e.contains(says), "refused, but as: {e}");
        }
        // With the planted slip that takes the refusals out, this refusal is not made (the
        // stream is written, or another of the reader's checks stops it).
        let slipped = tested_vector("x", "", &[], &stream, Some(Slip::NothingRefused), false);
        assert!(
            slipped.err().is_none_or(|e| !e.contains(says)),
            "the slip does not move it"
        );
    }
}

// ------------------------------------------------------------------------------------------
// THE FURTHER STREAMS THROUGH THIS MODEL TOO
//
// Each stream of `further_streams` is run through this model as a driver runs a vector, and
// beside it stands what the tested model answered (the vector). Every step at which the two
// differ is pinned below with the figures of both. Nothing of ours is mended: the list is what
// the stage 2 rebuild has to close (and, for the fee's base, the pool's rounding, a part fill's
// atom and the hand-over, the stage 1 alignment). After the first step that differs the two
// stand in different places, so the later steps of a stream differ too; each `finding_...`
// test below holds one kind of difference alone, from equal pools.
// ------------------------------------------------------------------------------------------

/// What one model answered to a step and holds after it, in terms both can be read in.
#[derive(Clone, Debug)]
struct Side {
    /// The step's own answer; "refused" when it is refused (its words are apart).
    answer: String,
    words: Option<String>,
    /// What each person's balances moved by, base and quote.
    moved: Vec<[i128; 2]>,
    pool: [u128; 2],
    /// All that is kept of fees: the fee pots here; the fee pots and the surcharge pots there.
    pots: [u128; 2],
    /// The slow average, where the protections are read.
    slow: Option<i64>,
}

impl Side {
    /// The same answer and the same holdings; the words of a refusal are each model's own.
    fn same(&self, other: &Side) -> bool {
        (&self.answer, &self.moved, self.pool, self.pots, self.slow)
            == (
                &other.answer,
                &other.moved,
                other.pool,
                other.pots,
                other.slow,
            )
    }

    fn line(&self) -> String {
        let mut moved = vec![];
        for (i, m) in self.moved.iter().enumerate() {
            for k in 0..2 {
                if m[k] != 0 {
                    moved.push(format!("{} {:+} {}", PEOPLE[i], m[k], NAME[k]));
                }
            }
        }
        let words = self.words.as_ref().map(|w| format!(" ({w})"));
        let slow = self.slow.map(|s| format!("; average {s}"));
        format!(
            "{}{}; moved: {}; pool {} and {}; pots {} and {}{}",
            self.answer,
            words.unwrap_or_default(),
            if moved.is_empty() {
                "nothing".into()
            } else {
                moved.join(", ")
            },
            self.pool[0],
            self.pool[1],
            self.pots[0],
            self.pots[1],
            slow.unwrap_or_default()
        )
    }
}

fn take_answer(base: u64, quote: u64, fee: u64, pool_base: u64) -> String {
    format!("{base} base for {quote} quote, fee {fee}, {pool_base} of the base through the pool")
}

/// THIS MODEL ALONE on a stream, as a driver runs a vector: every open order is claimed after
/// a take, because the tested model pays makers at once.
struct Ours {
    m: Model,
    now: u32,
    wide: bool,
    /// Who, the price's `m`, the side, our number of the order.
    orders: Vec<(usize, u64, u8, u64)>,
}

impl Ours {
    /// `speed`: the market's `speed_ppm` set to it (and nothing lendable, which rule 21 asks
    /// of a limit that wide); none: the defaults.
    fn new(faults: Faults, wide: bool, speed: Option<u32>) -> Ours {
        let at = if wide { DAY } else { 1 };
        let mut m = our_market(our_ledger(), faults, at);
        if let Some(speed) = speed {
            let mut params = m.s2.markets[&MK].params;
            params.speed_ppm = speed;
            params.debt_limit_ppm = 0;
            m.apply(
                at,
                "ex",
                &Action::Two(Action2::SetParams { market: MK, params }),
            )
            .expect("our limit set");
        }
        Ours {
            m,
            now: at,
            wide,
            orders: vec![],
        }
    }

    fn held(&self) -> Vec<[i128; 2]> {
        PEOPLE
            .iter()
            .map(|who| {
                let at = Address::spot(who);
                [BASE, QUOTE].map(|token| self.m.ledger.balance(&at, token) as i128)
            })
            .collect()
    }

    fn step(&mut self, op: Op) -> Side {
        let before = self.held();
        let pool = self.m.markets[&MK].x;
        let (answer, words) = match op {
            Op::Buy(who, base) | Op::Sell(who, base) => {
                let buy = matches!(op, Op::Buy(..));
                let take = Action::Take {
                    market: MK,
                    mode: 0,
                    side: if buy { BUY } else { SELL },
                    amount: base,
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
                let took = self.m.apply(self.now, PEOPLE[who], &take);
                let through = self.m.markets[&MK].x.abs_diff(pool);
                // MAKERS: claimed after every take; an order with nothing left is gone.
                for o in self.orders.clone() {
                    let _ = self
                        .m
                        .apply(self.now, PEOPLE[o.0], &Action::Claim { order: o.3 });
                }
                let m = &self.m;
                self.orders.retain(|o| m.orders.contains_key(&o.3));
                match took.map(|out| out.result) {
                    Ok(Answer::Take(t)) => (take_answer(t.base, t.quote, t.fee, through), None),
                    Ok(other) => (format!("{other:?}"), None),
                    Err(e) => ("refused".into(), Some(e)),
                }
            }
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
                let place = Action::PlaceLimit(OrderInput {
                    market: MK,
                    mode: 0,
                    side,
                    amount: base,
                    limit: Ratio { quote: m, base: 4 },
                    kind: if lend { 2 } else { 1 },
                });
                match self
                    .m
                    .apply(self.now, PEOPLE[who], &place)
                    .map(|out| out.result)
                {
                    Ok(Answer::Place(r)) => {
                        self.orders.push((who, m, side, r.order));
                        ("rests".into(), None)
                    }
                    Ok(other) => (format!("{other:?}"), None),
                    Err(e) => ("refused".into(), Some(e)),
                }
            }
            Op::Cancel(who, m, side) => {
                let at = self
                    .orders
                    .iter()
                    .position(|o| (o.0, o.1, o.2) == (who, m, side));
                match at.map(|at| {
                    let order = self.orders.remove(at).3;
                    self.m
                        .apply(self.now, PEOPLE[who], &Action::Cancel { order })
                }) {
                    Some(Ok(_)) => ("cancelled".into(), None),
                    Some(Err(e)) => ("refused".into(), Some(e)),
                    None => ("refused".into(), Some("no such order here".into())),
                }
            }
            Op::Poke(who) => {
                match self.m.apply(
                    self.now,
                    PEOPLE[who],
                    &Action::Two(Action2::Poke { market: MK }),
                ) {
                    Ok(_) => ("poked".into(), None),
                    Err(e) => ("refused".into(), Some(e)),
                }
            }
            Op::Wait(_) | Op::Enter(..) | Op::Leave(..) | Op::Collect(_) => {
                unreachable!("not a step of the further streams")
            }
        };
        let after = self.held();
        let m = &self.m.markets[&MK];
        Side {
            answer,
            words,
            moved: (0..PEOPLE.len())
                .map(|i| [0, 1].map(|k| after[i][k] - before[i][k]))
                .collect(),
            pool: [m.x as u128, m.y as u128],
            pots: [m.fx as u128, m.fy as u128],
            slow: self.wide.then(|| self.m.s2.markets[&MK].slow),
        }
    }
}

/// A figure of a vector.
fn figure(v: &Value) -> i128 {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("not a figure: {v}"))
}

/// The tested model's side of a step, read from the vector's step and the one before it.
fn there(step: &Value, before: &Value) -> Side {
    let t = &step["tested"];
    let held = |of: &Value| -> Vec<i128> {
        of["balances"]
            .as_array()
            .expect("balances")
            .iter()
            .map(|b| figure(&b["amount"]))
            .collect()
    };
    let (was, is) = (held(before), held(t));
    let (answer, words) = if let Some(words) = t["refused"].as_str() {
        ("refused".into(), Some(words.to_string()))
    } else if let Some(f) = t.get("fill") {
        let n = |v: &Value| figure(v) as u64;
        let surcharge = f.get("surcharge").map(figure).unwrap_or(0);
        (
            take_answer(
                n(&f["base"]),
                n(&f["quote"]),
                n(&f["fee"]),
                n(&f["pool"]["base"]),
            ),
            (surcharge > 0).then(|| format!("{surcharge} of the fee is surcharge")),
        )
    } else {
        let answer = match step["action"].as_str() {
            Some("placeLimit") => "rests",
            Some("cancel") => "cancelled",
            Some("poke") => "poked",
            other => panic!("not a step of the further streams: {other:?}"),
        };
        (answer.into(), None)
    };
    let pot = |fee: &str, surcharge: &str| {
        (figure(&t["pool"][fee]) + t["pool"].get(surcharge).map(figure).unwrap_or(0)) as u128
    };
    Side {
        answer,
        words,
        moved: (0..PEOPLE.len())
            .map(|i| [0, 1].map(|k| is[2 * i + k] - was[2 * i + k]))
            .collect(),
        pool: [
            figure(&t["pool"]["base"]) as u128,
            figure(&t["pool"]["quote"]) as u128,
        ],
        pots: [
            pot("feeBase", "surchargeBase"),
            pot("feeQuote", "surchargeQuote"),
        ],
        slow: t.get("clock").map(|c| figure(&c["slow"]) as i64),
    }
}

/// Every step of a stream at which this model and the tested one differ, with both sides.
fn side_by_side(stream: &[Op], wide: bool, faults: Faults, speed: Option<u32>) -> Vec<String> {
    let v = tested_vector("x", "", &[], stream, None, wide)
        .unwrap_or_else(|e| panic!("the tested model's side: {e}"));
    let steps = v["steps"].as_array().expect("steps");
    let mut ours = Ours::new(faults, wide, speed);
    let (mut at, mut out) = (1, vec![]);
    for (i, op) in stream.iter().enumerate() {
        if let Op::Wait(secs) = op {
            ours.now += secs;
            continue;
        }
        let here = ours.step(*op);
        let tested = there(&steps[at], &steps[at - 1]["tested"]);
        at += 1;
        if !here.same(&tested) {
            out.push(format!(
                "step {i} {op:?} | here: {} | there: {}",
                here.line(),
                tested.line()
            ));
        }
    }
    out
}

// WHICH KIND OF DIFFERENCE EACH STREAM SHOWS (the letters are those of CONTRACT-NOTES.md, "the
// tested spot protections"; 1 to 4 those of "the tested spot arithmetic"):
// - `tested-ask-filled-whole`: 1, 2 and 3 alone (the fee's base, the pool's rounding, the
//   maker's atom), on a level taken whole.
// - `tested-bid-filled-whole`: F. There the taker hands the order 300,012 base atoms for all
//   of its quote. Here the order takes 300,011 and keeps one quote atom, which goes back to
//   the maker; the base atom goes through the pool and the taker gets 148 quote atoms more.
// - `tested-surcharge-buy`, `-sell`, `-ask-whole`, `-bid-whole`: C. The same base and quote
//   through the same parts; here no surcharge.
// - `tested-surcharge-ask-reached-early`: C, the hand-over. There 2,628,644 base atoms through
//   the pool and 171,356 from the order; here all 2,800,000 through the pool.
// - `tested-limit-buy`, `-sell`, `-order-beyond`: B. Here a buy stops after 12,270,403 base
//   atoms and a sell after 12,739,366; there after 24,688,797 and 25,313,763. From there on
//   the pools stand apart, and with them the average (A) and every later step.
// A stream's first line holds a kind alone; the lines after it are the same kinds from pools
// that already stand apart.

/// Each further stream and the steps at which this model differs from the tested one today.
const PINNED: [(&str, &[&str]); 10] = [
    (
        "tested-ask-filled-whole",
        &[
            "step 1 Buy(2, 1150000) | here: 1150000 base for 172683469 quote, fee 172685, 849993 of the base through the pool; moved: maker +45076051 quote, taker +1150000 base, taker -172856154 quote; pool 999150007 and 150127607417; pots 0 and 172686 | there: 1150000 base for 172683468 quote, fee 172859, 849993 of the base through the pool; moved: maker +45076052 quote, taker +1150000 base, taker -172856327 quote; pool 999150007 and 150127607416; pots 0 and 172859",
            "step 3 Buy(4, 200000) | here: 200000 base for 30057082 quote, fee 30058, 200000 of the base through the pool; moved: other +200000 base, other -30087140 quote; pool 998950007 and 150157664499; pots 0 and 202744 | there: 200000 base for 30057081 quote, fee 30088, 200000 of the base through the pool; moved: other +200000 base, other -30087169 quote; pool 998950007 and 150157664497; pots 0 and 202947",
        ],
    ),
    (
        "tested-bid-filled-whole",
        &[
            "step 1 Sell(2, 1150000) | here: 1150000 base for 172316716 quote, fee 1152, 849989 of the base through the pool; moved: maker +300010 base, maker +1 quote, taker -1151152 base, taker +172316716 quote; pool 1000849989 and 149872609931; pots 1153 and 0 | there: 1150000 base for 172316568 quote, fee 1153, 849988 of the base through the pool; moved: maker +300012 base, taker -1151153 base, taker +172316568 quote; pool 1000849988 and 149872610080; pots 1153 and 0",
            "step 3 Sell(4, 200000) | here: 200000 base for 29943082 quote, fee 200, 200000 of the base through the pool; moved: other -200200 base, other +29943082 quote; pool 1001049989 and 149842666849; pots 1353 and 0 | there: 200000 base for 29943082 quote, fee 201, 200000 of the base through the pool; moved: other -200201 base, other +29943082 quote; pool 1001049988 and 149842666998; pots 1354 and 0",
        ],
    ),
    (
        "tested-surcharge-buy",
        &[
            "step 0 Buy(2, 4000000) | here: 4000000 base for 602409639 quote, fee 602410, 4000000 of the base through the pool; moved: taker +4000000 base, taker -603012049 quote; pool 996000000 and 150602409639; pots 0 and 602410; average 2034731572592640 | there: 4000000 base for 602409639 quote, fee 1262171, 4000000 of the base through the pool (658501 of the fee is surcharge); moved: taker +4000000 base, taker -603671810 quote; pool 996000000 and 150602409639; pots 0 and 1262171; average 2034731572592640",
        ],
    ),
    (
        "tested-surcharge-sell",
        &[
            "step 0 Sell(2, 4000000) | here: 4000000 base for 597609561 quote, fee 4000, 4000000 of the base through the pool; moved: taker -4004000 base, taker +597609561 quote; pool 1004000000 and 149402390439; pots 4000 and 0; average 2034731572592640 | there: 4000000 base for 597609561 quote, fee 8341, 4000000 of the base through the pool (4333 of the fee is surcharge); moved: taker -4008341 base, taker +597609561 quote; pool 1004000000 and 149402390439; pots 8341 and 0; average 2034731572592640",
        ],
    ),
    (
        "tested-surcharge-ask-reached-early",
        &[
            "step 1 Buy(2, 2800000) | here: 2800000 base for 421179303 quote, fee 421180, 2800000 of the base through the pool; moved: taker +2800000 base, taker -421600483 quote; pool 997200000 and 150421179303; pots 0 and 421180; average 2034731572592640 | there: 2800000 base for 421210554 quote, fee 556703, 2628644 of the base through the pool (134937 of the fee is surcharge); moved: maker +25874756 quote, taker +2800000 base, taker -421767257 quote; pool 997371356 and 150395335798; pots 0 and 556703; average 2034731572592640",
        ],
    ),
    (
        "tested-surcharge-ask-whole",
        &[
            "step 1 Buy(2, 4100000) | here: 4100000 base for 617474263 quote, fee 617475, 3800000 of the base through the pool; moved: maker +45300000 quote, taker +4100000 base, taker -618091738 quote; pool 996200000 and 150572174263; pots 0 and 617475; average 2034731572592640 | there: 4100000 base for 617474263 quote, fee 1163031, 3800000 of the base through the pool (544396 of the fee is surcharge); moved: maker +45300000 quote, taker +4100000 base, taker -618637294 quote; pool 996200000 and 150572174263; pots 0 and 1163031; average 2034731572592640",
        ],
    ),
    (
        "tested-surcharge-bid-whole",
        &[
            "step 1 Sell(2, 4100000) | here: 4100000 base for 612542200 quote, fee 4102, 3799989 of the base through the pool; moved: maker +300010 base, taker -4104102 base, taker +612542200 quote; pool 1003799989 and 149432159439; pots 4103 and 0; average 2034731572592640 | there: 4100000 base for 612542201 quote, fee 7688, 3799989 of the base through the pool (3581 of the fee is surcharge); moved: maker +300011 base, taker -4107688 base, taker +612542201 quote; pool 1003799989 and 149432159438; pots 7688 and 0; average 2034731572592640",
        ],
    ),
    (
        "tested-limit-buy",
        &[
            "step 0 Buy(2, 30000000) | here: 12270403 base for 1863425431 quote, fee 1863426, 12270403 of the base through the pool; moved: taker +12270403 base, taker -1865288857 quote; pool 987729597 and 151863425431; pots 0 and 1863426; average 2034731572592640 | there: 24688797 base for 3797064531 quote, fee 91954509, 24688797 of the base through the pool (88065498 of the fee is surcharge); moved: taker +24688797 base, taker -3889019040 quote; pool 975311203 and 153797064531; pots 0 and 91954509; average 2034731572592640",
            "step 1 Buy(4, 1000000) | here: refused (nothing done); moved: nothing; pool 987729597 and 151863425431; pots 0 and 1863426; average 2034731572592640 | there: refused (trade: nothing fills: the relay is at its speed limit and no order rests beyond it); moved: nothing; pool 975311203 and 153797064531; pots 0 and 91954509; average 2034731572592640",
            "step 2 Sell(4, 1000000) | here: 1000000 base for 153594497 quote, fee 1000, 1000000 of the base through the pool; moved: other -1001000 base, other +153594497 quote; pool 988729597 and 151709830934; pots 1000 and 1863426; average 2034731572592640 | there: 1000000 base for 157528756 quote, fee 1002, 1000000 of the base through the pool; moved: other -1001002 base, other +157528756 quote; pool 976311203 and 153639535775; pots 1002 and 91954509; average 2034731572592640",
            "step 4 Buy(4, 30000000) | here: 2065645 base for 317614375 quote, fee 317615, 2065645 of the base through the pool; moved: other +2065645 base, other -317931990 quote; pool 986663952 and 152027445309; pots 1000 and 2181041; average 2035608277115968 | there: 3224316 base for 509083518 quote, fee 15744852, 3224316 of the base through the pool (15220024 of the fee is surcharge); moved: other +3224316 base, other -524828370 quote; pool 973086887 and 154148619293; pots 1002 and 107699361; average 2036585929654912",
            "step 6 Poke(4) | here: poked; moved: nothing; pool 986663952 and 152027445309; pots 1000 and 2181041; average 2041561804636335 | there: poked; moved: nothing; pool 973086887 and 154148619293; pots 1002 and 107699361; average 2048640572535774",
            "step 7 Buy(2, 30000000) | here: 7206236 base for 1118522660 quote, fee 1118523, 7206236 of the base through the pool; moved: taker +7206236 base, taker -1119641183 quote; pool 979457716 and 153145967969; pots 1000 and 3299564; average 2041561804636335 | there: 14336482 base for 2305030496 quote, fee 2307338, 14336482 of the base through the pool; moved: taker +14336482 base, taker -2307337834 quote; pool 958750405 and 156453649789; pots 1002 and 110006699; average 2048640572535774",
            "step 8 Sell(4, 5000000) | here: 5000000 base for 777818922 quote, fee 5000, 5000000 of the base through the pool; moved: other -5005000 base, other +777818922 quote; pool 984457716 and 152368149047; pots 6000 and 3299564; average 2041561804636335 | there: 5000000 base for 811691848 quote, fee 5006, 5000000 of the base through the pool; moved: other -5005006 base, other +811691848 quote; pool 963750405 and 155641957941; pots 6008 and 110006699; average 2048640572535774",
            "step 10 Buy(2, 30000000) | here: 12062295 base for 1890084551 quote, fee 1890085, 12062295 of the base through the pool; moved: taker +12062295 base, taker -1891974636 quote; pool 972395421 and 154258233598; pots 6000 and 5189649; average 2047439064654139 | there: 23747941 base for 3932091967 quote, fee 4392395, 23747941 of the base through the pool (455911 of the fee is surcharge); moved: taker +23747941 base, taker -3936484362 quote; pool 940002464 and 159574049908; pots 6008 and 114399094; average 2064679435341374",
        ],
    ),
    (
        "tested-limit-sell",
        &[
            "step 0 Sell(2, 40000000) | here: 12739366 base for 1886867405 quote, fee 12740, 12739366 of the base through the pool; moved: taker -12752106 base, taker +1886867405 quote; pool 1012739366 and 148113132595; pots 12740 and 0; average 2034731572592640 | there: 25313763 base for 3703319497 quote, fee 613040, 25313763 of the base through the pool (587119 of the fee is surcharge); moved: taker -25926803 base, taker +3703319497 quote; pool 1025313763 and 146296680503; pots 613040 and 0; average 2034731572592640",
            "step 1 Sell(4, 1000000) | here: refused (nothing done); moved: nothing; pool 1012739366 and 148113132595; pots 12740 and 0; average 2034731572592640 | there: refused (trade: nothing fills: the relay is at its speed limit and no order rests beyond it); moved: nothing; pool 1025313763 and 146296680503; pots 613040 and 0; average 2034731572592640",
            "step 2 Buy(4, 1000000) | here: 1000000 base for 146394554 quote, fee 146395, 1000000 of the base through the pool; moved: other +1000000 base, other -146540949 quote; pool 1011739366 and 148259527149; pots 12740 and 146395; average 2034731572592640 | there: 1000000 base for 142824089 quote, fee 142968, 1000000 of the base through the pool; moved: other +1000000 base, other -142967057 quote; pool 1024313763 and 146439504592; pots 613040 and 142968; average 2034731572592640",
            "step 4 Sell(2, 40000000) | here: 5664379 base for 825432534 quote, fee 5665, 5664379 of the base through the pool; moved: taker -5670044 base, taker +825432534 quote; pool 1017403745 and 147434094615; pots 18405 and 146395; average 2030999567860917 | there: 10743781 base for 1520025603 quote, fee 10947, 10743781 of the base through the pool (192 of the fee is surcharge); moved: taker -10754728 base, taker +1520025603 quote; pool 1035057544 and 144919478989; pots 623987 and 142968; average 2027049833318653",
            "step 6 Poke(4) | here: poked; moved: nothing; pool 1017403745 and 147434094615; pots 18405 and 146395; average 2026951661762938 | there: poked; moved: nothing; pool 1035057544 and 144919478989; pots 623987 and 142968; average 2019056068911894",
            "step 8 Sell(4, 40000000) | here: 12961031 base for 1854583847 quote, fee 12962, 12961031 of the base through the pool; moved: other -12973993 base, other +1854583847 quote; pool 1030364776 and 145579510768; pots 31367 and 146395; average 2020718485803030 | there: 26201104 base for 3577874581 quote, fee 46482, 26201104 of the base through the pool (20235 of the fee is surcharge); moved: other -26247586 base, other +3577874581 quote; pool 1061258648 and 141341604408; pots 670469 and 142968; average 2006746855475780",
        ],
    ),
    (
        "tested-limit-order-beyond",
        &[
            "step 1 Buy(2, 30000000) | here: 14270403 base for 2179425431 quote, fee 2179426, 12270403 of the base through the pool; moved: maker +316000000 quote, taker +14270403 base, taker -2181604857 quote; pool 987729597 and 151863425431; pots 0 and 2179426; average 2034731572592640 | there: 26688797 base for 4113064531 quote, fee 92270827, 24688797 of the base through the pool (88065499 of the fee is surcharge); moved: maker +316000000 quote, taker +26688797 base, taker -4205335358 quote; pool 975311203 and 153797064531; pots 0 and 92270827; average 2034731572592640",
            "step 2 Ask(1, 640, 1000000) | here: rests; moved: maker -1000000 base; pool 987729597 and 151863425431; pots 0 and 2179426; average 2034731572592640 | there: rests; moved: maker -1000000 base; pool 975311203 and 153797064531; pots 0 and 92270827; average 2034731572592640",
            "step 3 Buy(4, 500000) | here: 500000 base for 80000000 quote, fee 80000, 0 of the base through the pool; moved: maker +80000000 quote, other +500000 base, other -80080000 quote; pool 987729597 and 151863425431; pots 0 and 2259426; average 2034731572592640 | there: 500000 base for 80000000 quote, fee 80081, 0 of the base through the pool; moved: maker +80000000 quote, other +500000 base, other -80080081 quote; pool 975311203 and 153797064531; pots 0 and 92350908; average 2034731572592640",
            "step 4 Buy(4, 2000000) | here: 500000 base for 80000000 quote, fee 80000, 0 of the base through the pool; moved: maker +80000000 quote, other +500000 base, other -80080000 quote; pool 987729597 and 151863425431; pots 0 and 2339426; average 2034731572592640 | there: 500000 base for 80000000 quote, fee 80081, 0 of the base through the pool; moved: maker +80000000 quote, other +500000 base, other -80080081 quote; pool 975311203 and 153797064531; pots 0 and 92430989; average 2034731572592640",
        ],
    ),
];

#[test]
fn the_further_streams_differ_from_the_tested_model_where_pinned() {
    let streams = further_streams();
    assert_eq!(streams.len(), PINNED.len());
    for ((name, _, _, stream, wide), (pinned_name, pinned)) in streams.iter().zip(PINNED) {
        assert_eq!(*name, pinned_name);
        let found = side_by_side(stream, *wide, Faults::NONE, None);
        assert!(
            found == pinned,
            "{name}: the steps that differ are not the pinned ones:\n{}",
            found.join("\n")
        );
        // A fault planted in this model moves the list.
        let planted = side_by_side(stream, *wide, Faults::one(Fault::TakeFeeNotTaken), None);
        assert!(
            planted != pinned,
            "{name}: a take without its fee is not seen"
        );
    }
}

/// The answers of both to one step from the first pool: ours with `speed` (see `Ours::new`).
fn both_answers(op: Op, faults: Faults, speed: Option<u32>) -> (String, String) {
    let here = Ours::new(faults, true, speed).step(op).answer;
    let v = tested_vector("x", "", &[], &[op], None, true)
        .unwrap_or_else(|e| panic!("the tested model's side: {e}"));
    (here, there(&v["steps"][1], &v["steps"][0]["tested"]).answer)
}

#[test]
fn finding_at_the_same_number_the_limit_still_stands_elsewhere_here() {
    // Our `speed_ppm` set to the tested 50,000: a straight 5% of the price here, e^0.05 on
    // the reserve there (5.127% up, 4.877% down).
    let buy = Op::Buy(TAKER, 30_000_000);
    let sell = Op::Sell(TAKER, 40_000_000);
    assert_eq!(
        both_answers(buy, Faults::NONE, Some(50_000)),
        (
            take_answer(24_099_927, 3_704_261_482, 3_704_262, 24_099_927),
            take_answer(24_688_797, 3_797_064_531, 91_954_509, 24_688_797)
        )
    );
    assert_eq!(
        both_answers(sell, Faults::NONE, Some(50_000)),
        (
            take_answer(25_978_351, 3_798_084_673, 25_979, 25_978_351),
            take_answer(25_313_763, 3_703_319_497, 613_040, 25_313_763)
        )
    );
    for op in [buy, sell] {
        assert_ne!(
            both_answers(op, Faults::one(Fault::BandTwice), Some(50_000)),
            both_answers(op, Faults::NONE, Some(50_000))
        );
    }
}

#[test]
fn finding_a_take_handing_under_ten_thousand_atoms_is_refused_there_alone() {
    let small = Op::Sell(TAKER, 4_000);
    let e = tested_vector("x", "", &[], &[small], None, true).expect_err("it is taken there");
    assert!(
        e.contains("trade: below the least order"),
        "refused, but as: {e}"
    );
    let here = |faults| Ours::new(faults, true, None).step(small).answer;
    assert_eq!(here(Faults::NONE), take_answer(4_000, 599_997, 4, 4_000));
    assert_ne!(
        here(Faults::one(Fault::TakeFeeNotTaken)),
        here(Faults::NONE)
    );
}

#[test]
fn finding_far_from_the_average_an_order_must_be_on_a_coarser_grid_there() {
    // An ask at 631/4, 5.2% over the average. There: refused; one step on, at 632/4, taken.
    let far = |m| tested_vector("x", "", &[], &[Op::Ask(MAKER, m, 300_000)], None, true);
    let e = far(631).expect_err("it rests there");
    assert!(
        e.contains("post: the price is not on the grid at this distance from the average"),
        "refused, but as: {e}"
    );
    far(632).expect("an order on the grid");
    // Here it rests, and a buy that goes past our limit takes it.
    let here = |faults| {
        let mut ours = Ours::new(faults, true, None);
        let rests = ours.step(Op::Ask(MAKER, 631, 300_000)).answer;
        (rests, ours.step(Op::Buy(TAKER, 30_000_000)).answer)
    };
    assert_eq!(
        here(Faults::NONE),
        (
            "rests".to_string(),
            take_answer(12_570_403, 1_910_750_431, 1_910_751, 12_270_403)
        )
    );
    assert_ne!(
        here(Faults::one(Fault::TakeSkipsLevels)),
        here(Faults::NONE)
    );
}

#[test]
fn the_slow_average_is_the_same_in_both() {
    // (Ours, the tested) after each step. A first take leaves equal pools; the average moves
    // with the first action of a later block, from the price that stood.
    let averages = |faults| {
        let mut b = Both::new(faults);
        let mut seen = vec![];
        for op in [
            Op::Buy(TAKER, 1_000_000),
            Op::Wait(600),
            Op::Poke(OTHER),
            Op::Wait(45),
            Op::Sell(OTHER, 300_000),
        ] {
            b.step(op).expect("a step");
            seen.push((b.ours.s2.markets[&MK].slow, b.t.avg.slow));
        }
        seen
    };
    let seen = averages(Faults::NONE);
    let (ours, tested): (Vec<i64>, Vec<i64>) = seen.into_iter().unzip();
    assert_eq!(ours, tested);
    assert_eq!(
        tested,
        [
            2_034_731_572_592_640,
            2_034_731_572_592_640,
            2_035_245_464_977_118,
            2_035_245_464_977_118,
            2_035_267_063_820_745
        ]
    );
    for fault in [Fault::ClockIgnoresGap, Fault::AverageAfterTrade] {
        let (ours, tested): (Vec<i64>, Vec<i64>) = averages(Faults::one(fault)).into_iter().unzip();
        assert_ne!(ours, tested, "{} is not seen", fault.name());
    }
}
