//! Rule 4b, the read `inProportion(market, token, amount)`, against rule 4
//! itself: every answer is entered through the model's own `enterPool`.
//!
//! WHAT THE ANSWER IS. `G` and `O` are what the pool's ROWS hold of the given
//! token and of the other one (reserve plus fee pot). The answer is the
//! least `other` with
//!
//! ```text
//! amount * O <= other * G            that is  ceil(amount * O / G)
//! ```
//!
//! which is rule 4's own first test read from the other side: with it the
//! GIVEN token is not in excess. So the answer is exactly in proportion, or
//! the OTHER token is over by less than one of its own atoms.
//!
//! WHY NO LEG. Rule 4 converts whole atoms of the token in excess and never
//! past the proportion. An excess under one atom leaves no whole atom to
//! convert: `E = other * G - amount * O < G`, and a leg that gives up
//! `s >= 1` atoms lowers `E` by `s * G` and more. Whatever the book holds.
//!
//! WHAT THE ANSWER IS NOT. It is not "the least amount with which the entry
//! makes no leg". With ONE ATOM LESS the given token is in excess, by at
//! most what one atom of the other is worth, and a leg must take in at
//! least one whole atom of the other (a leg that is paid nothing is not
//! made): that overshoots too. "No leg" holds over a range of amounts; "not
//! in excess" names one of them. Both are asserted below, and where the
//! book lets rule 4's choice be SEEN it is looked at: a best bid that cannot
//! buy an atom (TS G1) is closed and passed over exactly when rule 4 finds
//! BASE in excess. Hence, from the quote side, an answer that is not exact
//! (base over by under an atom) closes such bids; it still makes no leg.
//!
//! WHAT COMES BACK. With `T` shares before the entry, and unless the shares
//! reach the u64's end:
//!
//! ```text
//! returned of the given token  <  G / T + max(2, 2 * G / O)
//! returned of the other token  <  O / T + max(2, 1 + 2 * O / G)
//! ```
//!
//! under one share's price in that token, plus two atoms (each of the row's
//! two figures is paid rounded up) or what two atoms of the other token are
//! worth in it. An amount that does not pay for one share is rule 4's own
//! `too few shares`.

use ex_model::check::{check_invariants, check_state};
use ex_model::clock::slow_at;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::math::{back, can_buy, cmp_price_ratio, min_x, ASK, BID, BUY, MIN_Y, PRICES};
use ex_model::model::{Action, Answer, EnterResult, Event, Gen, Level, Market, Order, OrderInput};
use ex_model::stage2::{Debt, Market2, Queue};
use ex_model::wide::w;
use ex_model::{Address, Ledger, Model, Pair, Price, Ratio, Token};
use std::collections::BTreeMap;

/// The entrant: the account that asks and then enters.
const WHO: &str = "psi";
const TIME: u32 = 1000;
const FEES: [u32; 5] = [0, 1, 1000, 3000, 100_000];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// A number of any LENGTH up to `bits`: the length is drawn first, so
    /// one atom is as likely as 2^60.
    fn sized(&mut self, bits: u32) -> u64 {
        let length = 1 + self.below(bits as u64) as u32;
        (self.next() >> (64 - length)) | 1 << (length - 1)
    }
}

fn token(precision: u8, issuer: &str) -> Token {
    Token {
        precision,
        flags: flags::LISTABLE,
        may_proxy: 0,
        issuer: issuer.into(),
        supply: 0,
        denies_ex: false,
    }
}

/// A state WRITTEN DOWN, not reached: two markets on tokens of their own,
/// every figure of any size up to 2^62 (reserves, either pot, the shares),
/// any precision, any fee. Around each pool's price a book that holds what
/// it likes: bids ABOVE the pool's price and asks BELOW it (better than the
/// pool, on either side), bids that cannot buy an atom, several in a row.
/// The entrant holds all the rest of each token's u64.
fn planted(rng: &mut Rng) -> Model {
    let mut ledger = Ledger::default();
    let mut markets = BTreeMap::new();
    let mut levels = BTreeMap::new();
    let mut orders = BTreeMap::new();
    for mk in 1..=2u32 {
        let (base, quote, share) = (mk * 10 + 1, mk * 10 + 2, mk * 10 + 3);
        let bp = rng.below(9) as u8;
        ledger.tokens.insert(base, token(bp, "issuer"));
        ledger
            .tokens
            .insert(quote, token(rng.below(9) as u8, "issuer"));
        ledger.tokens.insert(share, token(bp, "ex"));
        ledger.accepted.extend([base, quote, share]);
        let x = rng.sized(62).max(min_x(bp) as u64);
        let y = rng.sized(62).max(MIN_Y);
        let mut pot = |of: u64| match rng.below(4) {
            0 => 0,
            1 => 1,
            2 => rng.sized(10).min(of),
            _ => rng.sized(62).min(of),
        };
        let (fx, fy) = (pot(x), pot(y));
        let t = rng.sized(62);
        ledger.fund(&Address::pool(mk), base, x + fx, terms::POOL);
        ledger.fund(&Address::pool(mk), quote, y + fy, terms::POOL);
        ledger.fund(&Address::spot("alice"), share, t, terms::SPOT);
        let mut market = Market {
            base,
            quote,
            bp,
            fee_ppm: FEES[rng.below(5) as usize],
            share_token: share,
            x,
            y,
            fx,
            fy,
            t,
            unclaimed: [0, 0],
            last: None,
            next_g: 0,
        };
        // Three places for bids at and under a centre, three for asks over
        // it; the centre anywhere from four grid prices under the pool's
        // price to four over it.
        if let Some(at) = back(
            BUY,
            Ratio {
                quote: y + fy,
                base: x + fx,
            },
            Faults::NONE,
        ) {
            let centre = at.index() as i64 + rng.below(9) as i64 - 4;
            for k in 0..3i64 {
                for (side, index) in [(BID, centre - k), (ASK, centre + 1 + k)] {
                    if rng.below(2) == 0 || index < 0 || index >= PRICES as i64 {
                        continue;
                    }
                    let p = Price::at(index as u32);
                    // One atom of quote buys nothing at most prices (TS G1).
                    let r = if side == BID && rng.below(2) == 0 {
                        1
                    } else {
                        rng.sized(40)
                    };
                    let g = market.next_g;
                    market.next_g += 1;
                    ledger.fund(
                        &Address::level(mk, side, p.rank()),
                        if side == BID { quote } else { base },
                        r,
                        terms::LEVEL,
                    );
                    let gen = Gen {
                        r,
                        s: r as u128,
                        acc: 0,
                        due: 0,
                        open: true,
                        n: 1,
                        final_r: 0,
                        final_s: 0,
                    };
                    levels.insert(
                        (mk, side, p.rank()),
                        Level {
                            next_g: 0,
                            gens: BTreeMap::from([(g, gen)]),
                        },
                    );
                    let id = orders.len() as u64 + 1;
                    orders.insert(
                        id,
                        Order {
                            owner: "maker".into(),
                            market: mk,
                            side,
                            price: p,
                            g,
                            s: r as u128,
                            acc0: 0,
                            taken: 0,
                            kind: 1,
                        },
                    );
                }
            }
        }
        markets.insert(mk, market);
        for id in [base, quote] {
            let rest = u64::MAX as u128 - ledger.tokens[&id].supply;
            ledger.fund(&Address::spot(WHO), id, rest as u64, terms::SPOT);
        }
    }
    let mut m = Model::new(ledger);
    m.next_market = 3;
    m.next_order = orders.len() as u64 + 1;
    m.max_levels = [1, 2, 32][rng.below(3) as usize];
    (m.markets, m.levels, m.orders) = (markets, levels, orders);
    // Stage 2: a market has its figures from its creation (actions-2.md rule 3):
    // the defaults, the clock at the pool's own price, nothing owed, no queue.
    let params = m.s2.defaults;
    for (id, market) in &m.markets {
        let debt = || Debt {
            rate: params.rate_initial_ppm,
            stepped: TIME,
            ..Debt::default()
        };
        m.s2.markets.insert(
            *id,
            Market2 {
                params,
                time: TIME,
                slow: slow_at(market.x, market.y),
                cover_turn: 1,
                debt: [debt(), debt()],
                queue: Queue::default(),
            },
        );
    }
    m.at_block(1);
    check_state(&m).unwrap_or_else(|t| panic!("a planted state is no state: {t}"));
    m
}

/// A state REACHED by actions only, every one of them checked: two markets
/// of any precision and fee, then sixty takes, orders near the pool's price,
/// cancels, one-token entries and exits. Fees fill both pots; takes walk the
/// pool to levels and into them.
fn built(rng: &mut Rng) -> Model {
    const PEOPLE: [&str; 3] = ["alice", "bob", "carol"];
    let mut ledger = Ledger::default();
    for id in 1..=4u32 {
        ledger
            .tokens
            .insert(id, token(rng.below(9) as u8, "issuer"));
        ledger.accepted.insert(id);
        for who in PEOPLE.into_iter().chain([WHO]) {
            ledger.fund(&Address::spot(who), id, 1 << 58, terms::SPOT);
        }
    }
    let mut m = Model::new(ledger);
    m.at_block(1);
    for (base, quote) in [(1u32, 2u32), (3, 4)] {
        let x0 = rng
            .sized(44)
            .max(min_x(m.ledger.tokens[&base].precision) as u64);
        let y0 = rng.sized(44).max(MIN_Y);
        m.apply(
            TIME,
            "alice",
            &Action::CreateMarket {
                base,
                quote,
                base_amount: x0,
                quote_amount: y0,
                fee_ppm: FEES[rng.below(5) as usize],
            },
        )
        .expect("a market");
    }
    for _ in 0..60 {
        let market = 1 + rng.below(2) as u32;
        let mk = m.markets[&market].clone();
        let mut who = PEOPLE[rng.below(3) as usize];
        let side = rng.below(2) as u8;
        // Within about 3% of the pool's price, either side of it.
        let near = Ratio {
            quote: (mk.y / 1000).max(1) * (970 + rng.below(61)),
            base: (mk.x / 1000).max(1) * 1000,
        };
        let any = [
            Ratio {
                quote: u64::MAX,
                base: 1,
            },
            Ratio {
                quote: 1,
                base: u64::MAX,
            },
        ][side as usize];
        let part = [10, 100, 10_000][rng.below(3) as usize];
        let size = 1 + rng.below((mk.x / part).max(2));
        let act = match rng.below(10) {
            0..=3 => Action::Take {
                market,
                mode: 0,
                side,
                amount: size,
                worst_price: if rng.below(3) == 0 { any } else { near },
                at_least: 0,
            },
            4..=6 => Action::PlaceLimit(OrderInput {
                market,
                mode: 0,
                side,
                amount: size,
                limit: near,
                kind: rng.below(2) as u8,
            }),
            7 => {
                let order = 1 + rng.below(m.next_order);
                if let Some(o) = m.orders.get(&order) {
                    who = PEOPLE.into_iter().find(|p| *p == o.owner).unwrap();
                }
                Action::Cancel { order }
            }
            8 => Action::EnterPool {
                market,
                base: if side == 0 { size } else { 0 },
                quote: if side == 0 {
                    0
                } else {
                    1 + rng.below(mk.y / 10 + 1)
                },
                at_least: 0,
            },
            _ => {
                who = "alice";
                Action::ExitPool {
                    market,
                    shares: 1 + rng.below(mk.t / 50 + 1),
                    at_least: Pair::default(),
                }
            }
        };
        if let Ok((next, out)) = m.step(TIME, who, &act) {
            check_invariants(&m, who, &act, &next, &out)
                .unwrap_or_else(|t| panic!("building a state: {t} ({who} {act:?})"));
            m = next;
        }
    }
    m
}

/// What was looked at, so that the test can say the generator reached what
/// its header claims.
#[derive(Default, Debug)]
struct Seen {
    reads: u32,
    by_base: u32,
    by_quote: u32,
    /// Reads refused `overflow`, rightly.
    overflow: u32,
    /// Answers the entrant does not hold both amounts of: read only.
    unfunded: u32,
    /// Entries with the answer: in proportion exactly; the other token over
    /// by under an atom; refused `too few shares`.
    exact: u32,
    over: u32,
    too_few: u32,
    /// Entries with one atom less than the answer that were made.
    one_less: u32,
    /// Entries in which rule 4 closed bids that cannot buy: with the answer
    /// (from the quote side, base over), with one atom less (from the base side).
    closed_at_answer: u32,
    closed_one_less: u32,
    /// Entries made beside a bid above the pool's price, an ask below it.
    bid_above: u32,
    ask_below: u32,
    /// Entries of an amount of 2^62 atoms and more; of one atom.
    top: u32,
    one_atom: u32,
    /// Entries whose shares reached the end of the u64 (no bound on what comes back).
    capped: u32,
    /// States in which either pot holds something.
    with_pot: u32,
}

/// The read, as the action of an account that holds nothing: the answer or
/// the refusal. An error where it changed, sent or said anything.
fn read(m: &Model, market: u32, token: u32, amount: u64) -> Result<Result<u64, String>, String> {
    match m.step(
        TIME,
        "nobody",
        &Action::InProportion {
            market,
            token,
            amount,
        },
    ) {
        Ok((next, out)) => {
            if next != *m {
                return Err("4b read: the state changed".into());
            }
            if !out.transfers.is_empty() || !out.events.is_empty() {
                return Err(format!(
                    "4b read: it sent {:?} and said {:?}",
                    out.transfers, out.events
                ));
            }
            match out.result {
                Answer::Amount(v) => Ok(Ok(v)),
                other => Err(format!("4b read: answered {other:?}")),
            }
        }
        Err(text) => Ok(Err(text)),
    }
}

/// Every refusal of the read, in its order: the market, then the token,
/// then the amount.
fn refusals(m: &Model, market: u32) -> Result<(), String> {
    let mk = &m.markets[&market];
    let elsewhere = m.markets[&(3 - market)].base;
    let mut cases = vec![
        (99, mk.base, 5, "no market"),
        (99, 77, 0, "no market"),
        (0, mk.quote, 0, "no market"),
        (market, mk.base, 0, "zero amount"),
        (market, mk.quote, 0, "zero amount"),
    ];
    for stranger in [mk.share_token, elsewhere, 77, 0] {
        cases.extend([
            (market, stranger, 0, "not this market's token"),
            (market, stranger, 5, "not this market's token"),
        ]);
    }
    for (market, token, amount, text) in cases {
        match read(m, market, token, amount)? {
            Err(t) if t == text => {}
            other => {
                return Err(format!(
                "4b refusal: inProportion({market}, {token}, {amount}) is {other:?}, not `{text}`"
            ))
            }
        }
    }
    Ok(())
}

/// The bids rule 4 closes and passes over when it finds BASE in excess: from
/// the best one down, each that cannot buy an atom (TS G1), as far as
/// `max_levels` lets it look.
fn dead_bids(m: &Model, market: u32) -> u32 {
    let mut n = 0;
    for (key, level) in m
        .levels
        .range((market, BID, 0)..=(market, BID, u32::MAX))
        .rev()
    {
        let Some(r) = level.open().map(|g| level.gens[&g].r).filter(|r| *r > 0) else {
            continue;
        };
        if n == m.max_levels || can_buy(r, Price::from_rank(key.2)) {
            break;
        }
        n += 1;
    }
    n
}

struct Entered {
    next: Model,
    r: EnterResult,
    /// Bid generations the entry closed.
    closed: u32,
}

/// `enterPool` by the entrant. NO LEG is asserted here: nothing sold,
/// nothing bought, no fee, no level; nothing on the tape; the only
/// transfers are the two payments into the pool and the shares, none of
/// them part of a trade; nothing said but the pool's figures and the bids
/// rule 4 closed. `None`: refused `too few shares`. Any other refusal fails.
fn enter(m: &Model, market: u32, base: u64, quote: u64) -> Result<Option<Entered>, String> {
    let act = Action::EnterPool {
        market,
        base,
        quote,
        at_least: 0,
    };
    let (next, out) = match m.step(TIME, WHO, &act) {
        Ok(done) => done,
        Err(text) if text == "too few shares" => return Ok(None),
        Err(text) => return Err(format!("4b enter: ({base}, {quote}) refused `{text}`")),
    };
    check_invariants(m, WHO, &act, &next, &out)
        .map_err(|t| format!("4b enter: ({base}, {quote}): {t}"))?;
    let Answer::Enter(r) = out.result.clone() else {
        return Err("4b enter: no result".into());
    };
    if r.sold != Pair::default() || r.bought != Pair::default() || r.fee != 0 || r.levels != 0 {
        return Err(format!(
            "4b no leg: ({base}, {quote}) sold {:?}, bought {:?}, fee {}, levels {}",
            r.sold, r.bought, r.fee, r.levels
        ));
    }
    let (mut pools, mut closed) = (0, 0);
    for e in &out.events {
        match e {
            Event::PoolChanged { .. } => pools += 1,
            Event::LevelChanged {
                side: BID,
                open: false,
                ..
            } => closed += 1,
            other => return Err(format!("4b no leg: ({base}, {quote}) said {other:?}")),
        }
    }
    let (mk, me, pool) = (
        &m.markets[&market],
        Address::spot(WHO),
        Address::pool(market),
    );
    let want = vec![
        (mk.base, me.clone(), pool.clone(), r.paid_in.base),
        (mk.quote, me.clone(), pool, r.paid_in.quote),
        (mk.share_token, Address::issuer(), me, r.shares),
    ];
    let sent: Vec<_> = out
        .transfers
        .iter()
        .map(|t| (t.token, t.from.clone(), t.to.clone(), t.amount))
        .collect();
    if pools != 1 || sent != want || out.transfers.iter().any(|t| t.data.t.is_some()) {
        return Err(format!(
            "4b no leg: ({base}, {quote}) sent {:?} and said {:?}",
            out.transfers, out.events
        ));
    }
    Ok(Some(Entered { next, r, closed }))
}

/// `ceil(v * n / d)` of three u64: the product is exact in a u128.
fn part(v: u64, n: u64, d: u64) -> u64 {
    (v as u128 * n as u128).div_ceil(d as u128) as u64
}

/// THE PRICE DOES NOT MOVE, to the atom: after an entry of `sh` shares with
/// no leg each of the pool's four figures is its old value times
/// `(T + sh) / T`, rounded up to the next atom, and that is all the entrant
/// paid; the rest came back.
fn scaled(mk: &Market, given: (u64, u64), e: &Entered, market: u32) -> Result<(), String> {
    let sh = e.r.shares;
    let grown = |v: u64| v + part(v, sh, mk.t);
    let after = &e.next.markets[&market];
    if (after.x, after.y, after.fx, after.fy, after.t)
        != (
            grown(mk.x),
            grown(mk.y),
            grown(mk.fx),
            grown(mk.fy),
            mk.t + sh,
        )
    {
        return Err(format!(
            "4b pool: {mk:?} entered with {sh} shares is {after:?}"
        ));
    }
    let paid = Pair {
        base: part(mk.x, sh, mk.t) + part(mk.fx, sh, mk.t),
        quote: part(mk.y, sh, mk.t) + part(mk.fy, sh, mk.t),
    };
    if e.r.paid_in != paid
        || paid.base > given.0
        || paid.quote > given.1
        || e.r.returned
            != (Pair {
                base: given.0 - paid.base,
                quote: given.1 - paid.quote,
            })
    {
        return Err(format!(
            "4b pool: {given:?} entered: paid in {:?}, returned {:?}; the shares' part is {paid:?}",
            e.r.paid_in, e.r.returned
        ));
    }
    Ok(())
}

/// WHAT COMES BACK is bounded (the header's two lines), `g` and `o` the
/// rows of the given and of the other token before the entry.
fn bounded(mk: &Market, g: u128, o: u128, back_given: u64, back_other: u64) -> Result<(), String> {
    let (t, two) = (w(mk.t), w(2u64));
    // back_given < g / t + max(2, 2 g / o), times t * o.
    let given = w(back_given).mul(t).mul(w(o));
    let given_ok = given < w(g).mul(w(o)).add(two.mul(t).mul(w(o)))
        || given < w(g).mul(w(o)).add(two.mul(w(g)).mul(t));
    // back_other < o / t + max(2, 1 + 2 o / g), times t * g.
    let other = w(back_other).mul(t).mul(w(g));
    let other_ok = other < w(o).mul(w(g)).add(two.mul(t).mul(w(g)))
        || other < w(o).mul(w(g)).add(t.mul(w(g))).add(two.mul(w(o)).mul(t));
    if !given_ok || !other_ok {
        return Err(format!("4b returned: {back_given} of the given token and {back_other} of the other came back (rows {g} / {o}, {} shares)", mk.t));
    }
    Ok(())
}

/// The whole property for one question.
fn holds(m: &Model, market: u32, token: u32, amount: u64, seen: &mut Seen) -> Result<(), String> {
    let mk = m.markets[&market].clone();
    let from_base = token == mk.base;
    let other = if from_base { mk.quote } else { mk.base };
    // What the pool's ROWS hold: the token service's figures, not the market's.
    let (g, o) = (
        m.ledger.balance(&Address::pool(market), token) as u128,
        m.ledger.balance(&Address::pool(market), other) as u128,
    );
    let said = read(m, market, token, amount)?;
    seen.reads += 1;
    // By arithmetic of the test's own: u64 * u64 is exact in a u128.
    let product = amount as u128 * o;
    let fits = product <= u64::MAX as u128 * g;
    let ans = match said {
        Err(text) if !fits && text == "overflow" => {
            seen.overflow += 1;
            return Ok(());
        }
        Ok(ans) if fits => ans,
        said => {
            return Err(format!(
                "4b answer: {said:?} where the least amount {} a u64",
                if fits { "fits" } else { "does not fit" }
            ))
        }
    };
    // THE STATEMENT OF "LEAST": with the answer the given token is not in
    // excess by rule 4's test, and with one atom less it is.
    if product > ans as u128 * g {
        return Err(format!(
            "4b least: with the answer {ans} the given token is in excess"
        ));
    }
    if ans == 0 || product <= (ans as u128 - 1) * g {
        return Err(format!(
            "4b least: one atom less than the answer {ans} is not in excess either"
        ));
    }
    let exact = product == ans as u128 * g;
    let (base, quote) = if from_base {
        (amount, ans)
    } else {
        (ans, amount)
    };
    let me = Address::spot(WHO);
    if m.ledger.balance(&me, mk.base) < base || m.ledger.balance(&me, mk.quote) < quote {
        seen.unfunded += 1;
        return Ok(());
    }
    let dead = dead_bids(m, market);
    // (1) THE ANSWER ENTERS WITH NO LEG.
    match enter(m, market, base, quote)? {
        Some(e) => {
            // Rule 4 found BASE in excess exactly when the answer is base
            // and not exact: then, and only then, it closed the bids that
            // cannot buy. Otherwise it touched nothing.
            let base_over = !from_base && !exact;
            if e.closed != if base_over { dead } else { 0 } {
                return Err(format!("4b excess: the entry with the answer closed {} bids ({dead} cannot buy; base over: {base_over})", e.closed));
            }
            scaled(&mk, (base, quote), &e, market)?;
            // (3) WHAT COMES BACK.
            let (back_given, back_other) = if from_base {
                (e.r.returned.base, e.r.returned.quote)
            } else {
                (e.r.returned.quote, e.r.returned.base)
            };
            if e.r.shares == u64::MAX - mk.t {
                seen.capped += 1;
            } else {
                bounded(&mk, g, o, back_given, back_other)?;
            }
            *(if exact {
                &mut seen.exact
            } else {
                &mut seen.over
            }) += 1;
            *(if from_base {
                &mut seen.by_base
            } else {
                &mut seen.by_quote
            }) += 1;
            seen.closed_at_answer += (e.closed > 0) as u32;
            seen.top += (amount >= 1 << 62) as u32;
            seen.one_atom += (amount == 1) as u32;
            let price = Ratio {
                quote: (mk.y + mk.fy).max(1),
                base: mk.x + mk.fx,
            };
            seen.bid_above += m.best(market, BID).is_some_and(|(k, _)| {
                cmp_price_ratio(Price::from_rank(k.2), price, Faults::NONE).is_gt()
            }) as u32;
            seen.ask_below += m.best(market, ASK).is_some_and(|(k, _)| {
                cmp_price_ratio(Price::from_rank(k.2), price, Faults::NONE).is_lt()
            }) as u32;
        }
        None => {
            // Rule 4's own refusal: the two amounts do not pay for one share.
            let one = |v: u64| part(v, 1, mk.t) as u128;
            if one(mk.x) + one(mk.fx) <= base as u128 && one(mk.y) + one(mk.fy) <= quote as u128 {
                return Err(format!(
                    "4b enter: ({base}, {quote}) refused `too few shares` and pays for a share"
                ));
            }
            seen.too_few += 1;
        }
    }
    // (2) ONE ATOM LESS: the given token is in excess (asserted above, by
    // arithmetic). Entered, it makes no leg either: "no leg" is not what
    // names the answer. Where it is base that is in excess, rule 4 shows
    // it: it closes the bids that cannot buy.
    let (base, quote) = if from_base {
        (amount, ans - 1)
    } else {
        (ans - 1, amount)
    };
    if let Some(e) = enter(m, market, base, quote)? {
        if e.closed != if from_base { dead } else { 0 } {
            return Err(format!("4b excess: the entry with one atom less closed {} bids ({dead} cannot buy; given base: {from_base})", e.closed));
        }
        seen.one_less += 1;
        seen.closed_one_less += (e.closed > 0) as u32;
    }
    Ok(())
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Amounts of the given token from one atom to the end of the u64: small
/// ones, any length, all the entrant holds, the most whose answer the
/// entrant can pay, the least amount that is in proportion EXACTLY and a
/// multiple of it, and the edge where the answer stops fitting a u64.
fn amounts(rng: &mut Rng, m: &Model, market: u32, token: u32) -> Vec<u64> {
    let mk = &m.markets[&market];
    let other = if token == mk.base { mk.quote } else { mk.base };
    let (g, o) = (
        m.ledger.balance(&Address::pool(market), token) as u128,
        m.ledger.balance(&Address::pool(market), other) as u128,
    );
    let (held, held_other) = (
        m.ledger.balance(&Address::spot(WHO), token),
        m.ledger.balance(&Address::spot(WHO), other),
    );
    let payable = (held_other as u128 * g / o).min(held as u128) as u64;
    let mut out = vec![
        1,
        2,
        rng.sized(12),
        rng.sized(34),
        rng.sized(64),
        held,
        held.saturating_sub(rng.sized(16)),
        payable,
        payable.saturating_sub(rng.sized(8)),
        u64::MAX,
    ];
    let whole = g / gcd(g, o);
    out.extend(
        [whole, whole * (1 + rng.below(1000)) as u128]
            .into_iter()
            .filter_map(|a| u64::try_from(a).ok()),
    );
    let edge = u64::MAX as u128 * g / o;
    if edge < u64::MAX as u128 {
        out.extend([edge as u64, edge as u64 + 1]);
    }
    out.retain(|a| *a > 0);
    out
}

const STATES: u32 = 400;

/// The property over `STATES` states (three written down, then one reached
/// by actions), both markets of each, both tokens, a dozen amounts: the
/// first thing that does not hold, with where.
fn run(faults: Faults) -> Result<Seen, String> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut seen = Seen::default();
    for n in 0..STATES {
        let mut m = if n % 4 == 3 {
            built(&mut rng)
        } else {
            planted(&mut rng)
        };
        m.faults = faults;
        seen.with_pot += m.markets.values().any(|mk| mk.fx > 0 || mk.fy > 0) as u32;
        for market in [1, 2] {
            let mk = m.markets[&market].clone();
            let place = |t: String| format!("{t} (state {n}, market {market}: {mk:?})");
            refusals(&m, market).map_err(place)?;
            for token in [mk.base, mk.quote] {
                for amount in amounts(&mut rng, &m, market, token) {
                    holds(&m, market, token, amount, &mut seen).map_err(|t| {
                        place(format!("{t}; inProportion({market}, {token}, {amount})"))
                    })?;
                }
            }
        }
    }
    Ok(seen)
}

#[test]
fn the_answer_is_the_least_not_in_excess_and_enters_with_no_leg() {
    let seen = run(Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
    println!("{seen:#?}");
    // The generator reached what the header claims: it is not a stream of
    // refusals, nor of exact ratios, nor of empty books.
    let least = [
        (
            "entries with an answer that is over by under an atom",
            seen.over,
            3000,
        ),
        ("entries with an exact answer", seen.exact, 500),
        ("entries from the base side", seen.by_base, 1500),
        ("entries from the quote side", seen.by_quote, 1500),
        ("entries with one atom less", seen.one_less, 3000),
        ("entries of 2^62 atoms and more", seen.top, 100),
        ("entries of one atom", seen.one_atom, 100),
        (
            "entries beside a bid above the pool's price",
            seen.bid_above,
            300,
        ),
        (
            "entries beside an ask below the pool's price",
            seen.ask_below,
            300,
        ),
        (
            "entries with the answer that closed bids that cannot buy",
            seen.closed_at_answer,
            100,
        ),
        (
            "entries with one atom less that closed them",
            seen.closed_one_less,
            100,
        ),
        ("answers refused `too few shares`", seen.too_few, 20),
        ("reads refused `overflow`", seen.overflow, 500),
        ("states with something in a pot", seen.with_pot, 250),
    ];
    for (what, n, at_least) in least {
        assert!(n >= at_least, "{what}: {n}");
    }
}

/// No vanity: with each fault planted in the read, the same run reports it.
#[test]
fn each_planted_fault_of_the_read_is_found() {
    let cases: [(Fault, &[&str]); 8] = [
        (Fault::ProportionRoundsDown, &["4b least: with the answer"]),
        (Fault::ProportionWithoutPot, &["4b least", "4b answer"]),
        (Fault::ProportionSidesSwapped, &["4b least", "4b answer"]),
        (Fault::ProportionOfFirstMarket, &["4b least", "4b answer"]),
        (Fault::ProportionAnyToken, &["4b refusal"]),
        (Fault::ProportionZeroAnswered, &["4b refusal"]),
        (Fault::ProportionNarrowed, &["4b answer"]),
        (Fault::ProportionSaysPool, &["4b read"]),
    ];
    for (fault, expected) in cases {
        let text = run(Faults::one(fault))
            .err()
            .unwrap_or_else(|| panic!("{fault:?}: the property holds with the fault planted"));
        println!("{fault:?}: {}", &text[..text.len().min(120)]);
        assert!(
            expected.iter().any(|e| text.starts_with(e)),
            "{fault:?}: expected one of {expected:?}, got {text}"
        );
    }
}
