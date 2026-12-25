//! MARGIN, PART 2, AS THE MOCK PLAYS IT: the model with the margin bit
//! open, its events 8, 9, 10, 11, 16 and 17 packed in the declared field
//! order and sent among stage 1's in the fixed order of one action, the
//! position to its account alone, and the reads assumed of the query
//! service (the clock, the parameters, the debt rows, what a person owes,
//! an order's mode, the lines of a person's history).
//!
//! Every figure a test expects is the model's own: its rows, an action's
//! own answer, or one of its functions.

use ex_mock_backends::MockEx;
use ex_model::ledger::{flags, terms, Token};
use ex_model::margin::{self, Debt, Position};
use ex_model::stage2::Action2;
use ex_model::{Action, Address, Answer, Faults, Ledger, OrderInput, Outcome, Ratio};
use psibase::AccountNumber;
use psio::{PsszPack, PsszUnpack};
use serde_json::{json, Value};

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;
const T0: u32 = 1_800_000_000;
const DAY: u32 = 86_400;
/// What a margin sale of 10,000,000 base hands over on the first pool, the surcharge (129,284) and the
/// fee (10,134) on top: the figure of the model's notes.
const SOLD_SHORT: u64 = 10_139_418;

/// The tested model's first pool (1,000,000,000 base, 150,000,000,000 quote,
/// fee 0.1%) made by carol on a chain whose parts 3 are open (the trade
/// protections and margin: all the exchange has); alice and bob hold both
/// tokens at the exchange.
fn chain() -> MockEx {
    let mut ledger = Ledger::default();
    for id in [BASE, QUOTE] {
        ledger
            .create(
                id,
                Token {
                    precision: 4,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        ledger.accepted.insert(id);
        for person in ["alice", "bob", "carol"] {
            ledger
                .issue(&Address::spot(person), id, 1 << 50, terms::SPOT)
                .unwrap();
        }
    }
    let mut chain = MockEx::new(ledger);
    chain.next_block(T0);
    chain
        .act("ex", &Action::Two(Action2::SetOpen { bits: 3 }))
        .unwrap();
    chain
        .act(
            "carol",
            &Action::CreateMarket {
                base: BASE,
                quote: QUOTE,
                base_amount: 1_000_000_000,
                quote_amount: 150_000_000_000,
                fee_ppm: 1_000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .unwrap();
    chain.next_block(T0 + 1);
    chain
}

fn to_margin(token: u32, amount: u64) -> Action {
    Action::ToMargin {
        market: MK,
        token,
        amount,
    }
}

fn take(mode: u8, side: u8, amount: u64) -> Action {
    Action::Take {
        market: MK,
        mode,
        side,
        amount,
        worst_price: if side == BUY {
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
    }
}

/// A margin order: `amount` base at `quarters / 4` quote a base atom.
fn order(side: u8, amount: u64, quarters: u64, kind: u8) -> Action {
    Action::PlaceLimit(OrderInput {
        market: MK,
        mode: 1,
        side,
        amount,
        limit: Ratio {
            quote: quarters,
            base: 4,
        },
        kind,
    })
}

fn said(chain: &mut MockEx, reader: Option<&str>, text: &str) -> Value {
    let whole: Value = serde_json::from_str(&chain.answer(reader, text)).unwrap();
    assert!(whole.get("errors").is_none(), "{whole}");
    whole["data"].clone()
}

/// The numbers of the events of `block` as `reader` is sent them, in order.
fn numbers(chain: &MockEx, block: u32, reader: Option<&str>) -> Vec<u8> {
    chain
        .events(block, reader)
        .iter()
        .map(|body| event_wire::unpack_body(body).expect("a body").1)
        .collect()
}

/// The data of the events numbered `number` of `block` as `reader` is sent them.
fn data(chain: &MockEx, block: u32, reader: Option<&str>, number: u8) -> Vec<Vec<u8>> {
    chain
        .events(block, reader)
        .iter()
        .filter_map(|body| {
            let (_, index, data) = event_wire::unpack_body(body).expect("a body");
            (index == number).then(|| data.to_vec())
        })
        .collect()
}

/// Alice borrows: collateral into her margin row in one block, and a block
/// later (so that the market's clock steps) a margin sale of 10,000,000
/// base: with the fee and the surcharge on top it hands over 10,139,418,
/// all of it lent (the play of the model's notes). Answers the sale's block
/// and its outcome.
fn alice_sells_short(chain: &mut MockEx) -> (u32, Outcome) {
    chain
        .act("alice", &to_margin(QUOTE, 1_000_000_000))
        .unwrap();
    let block = chain.next_block(T0 + 60);
    let out = chain.act("alice", &take(1, SELL, 10_000_000)).unwrap();
    (block, out)
}

// The declared shapes, as a reader of the events unpacks them.
#[derive(PsszPack, PsszUnpack, Debug, PartialEq)]
struct PositionChanged {
    account: AccountNumber,
    market: u32,
    held: [u64; 2],
    token: u32,
    units: u128,
    step: i32,
    principal: u64,
    cost: u64,
    ratio: psio::pssz::Uint256,
}
#[derive(PsszPack, PsszUnpack, Debug, PartialEq)]
struct DebtChanged {
    market: u32,
    token: u32,
    sd: u128,
    shares: u128,
    rate: u128,
    rate_time: u32,
    time: u32,
    earned: u128,
    residual: u128,
    steps: u32,
}
#[derive(PsszPack, PsszUnpack, Debug, PartialEq)]
struct ClockChanged {
    market: u32,
    slow: i64,
    time: u32,
    variance: u128,
    sample: i64,
    sum: i128,
}
#[derive(PsszPack, PsszUnpack, Debug, PartialEq)]
struct OpenChanged {
    open: u32,
    built: u32,
}

fn position(chain: &MockEx, who: &str) -> Option<Position> {
    chain
        .model
        .s2
        .margin
        .positions
        .get(&(who.to_string(), MK))
        .cloned()
}

/// `who` does `action`: what it paid back of their loan (the action's own transfers of that kind), and
/// the part of it that was interest (the payment less what the position's cost fell by).
fn paid_back(chain: &mut MockEx, who: &str, action: &Action) -> (u64, u64) {
    let before = position(chain, who).map_or(0, |p| p.principal);
    let out = chain.act(who, action).unwrap();
    let repaid: u64 = out
        .transfers
        .iter()
        .filter(|t| t.data.w == margin::transfer::REPAY.0)
        .map(|t| t.amount)
        .sum();
    let after = position(chain, who).map_or(0, |p| p.principal);
    (repaid, repaid - (before - after))
}

fn debt(chain: &MockEx, token: u32) -> Debt {
    chain.model.s2.margin.debts[&(MK, token)].clone()
}

#[test]
fn the_events_of_a_margin_action_are_sent_in_the_fixed_order() {
    let mut chain = chain();
    let (block, out) = alice_sells_short(&mut chain);
    let sent = numbers(&chain, block, Some("alice"));
    // The clock's step is said first, the pool before the debt, the debt before the trade, and the
    // sender's position after the trade: 0, 16, 8, 12, 1, 9, 11, 2, 4, 3, 10, 14, 5, 6, 17.
    let order = [0u8, 16, 8, 12, 1, 9, 11, 2, 4, 3, 10, 14, 5, 6, 17];
    let place = |n: &u8| order.iter().position(|o| o == n).unwrap();
    assert!(
        sent.windows(2).all(|w| place(&w[0]) <= place(&w[1])),
        "{sent:?}"
    );
    for number in [8u8, 1, 11, 3, 10] {
        assert!(sent.contains(&number), "{number} is not in {sent:?}");
    }
    assert_eq!(sent.first(), Some(&8), "{sent:?}");
    assert_eq!(sent.last(), Some(&10), "{sent:?}");
    // Nothing of the action is left out: one event sent for each one the model made.
    assert_eq!(
        sent.len(),
        out.events.len() + out.more.events.len(),
        "{sent:?}"
    );
}

#[test]
fn a_position_is_sent_to_its_account_alone_and_a_debt_to_everybody() {
    let mut chain = chain();
    let (block, _) = alice_sells_short(&mut chain);
    for reader in [Some("bob"), None] {
        let sent = numbers(&chain, block, reader);
        assert!(!sent.contains(&10), "{reader:?} is sent {sent:?}");
        assert!(sent.contains(&11), "{reader:?} is sent {sent:?}");
        assert!(sent.contains(&8), "{reader:?} is sent {sent:?}");
    }
    assert!(numbers(&chain, block, Some("alice")).contains(&10));
}

#[test]
fn the_packed_events_unpack_to_the_models_rows() {
    let mut chain = chain();
    // (The chain's first block: the parts were opened and the market made.)
    let opened = data(&chain, 1, None, 17);
    assert_eq!(
        opened
            .iter()
            .map(|d| psio::from_pssz::<OpenChanged>(d).unwrap())
            .collect::<Vec<_>>(),
        [OpenChanged { open: 3, built: 3 }]
    );
    let (block, _) = alice_sells_short(&mut chain);
    let p = position(&chain, "alice").expect("alice owes");
    let held = |token: u32| {
        chain
            .model
            .ledger
            .balance(&Address::margin("alice", MK), token)
    };
    let positions = data(&chain, block, Some("alice"), 10);
    assert_eq!(
        positions
            .iter()
            .map(|d| psio::from_pssz::<PositionChanged>(d).unwrap())
            .collect::<Vec<_>>(),
        [PositionChanged {
            account: AccountNumber::from_exact("alice").unwrap(),
            market: MK,
            held: [held(BASE), held(QUOTE)],
            token: BASE,
            units: p.units,
            step: p.step,
            principal: p.principal,
            cost: p.cost,
            // (No forced cover wrote a figure on her group: the ladder's own stands.)
            ratio: psio::pssz::Uint256::ZERO,
        }]
    );
    assert_eq!((p.principal, held(BASE)), (SOLD_SHORT, 0));
    assert!(p.cost > 0 && held(QUOTE) == 1_000_000_000 + p.cost);
    // The base token's debt row, whole. (The quote's row did not change: nothing is said of it.)
    let d = debt(&chain, BASE);
    let debts = data(&chain, block, None, 11);
    assert_eq!(
        debts
            .iter()
            .map(|d| psio::from_pssz::<DebtChanged>(d).unwrap())
            .collect::<Vec<_>>(),
        [DebtChanged {
            market: MK,
            token: BASE,
            sd: d.sd,
            shares: d.shares,
            rate: d.rate,
            rate_time: d.rate_time,
            time: d.time,
            earned: d.earned,
            residual: d.residual,
            steps: d.steps,
        }]
    );
    assert_eq!((d.sd, d.steps), (margin::fp(SOLD_SHORT), 1));
    let m2 = &chain.model.s2.markets[&MK];
    let clocks = data(&chain, block, None, 8);
    assert_eq!(
        clocks
            .iter()
            .map(|d| psio::from_pssz::<ClockChanged>(d).unwrap())
            .collect::<Vec<_>>(),
        [ClockChanged {
            market: MK,
            slow: m2.slow,
            time: T0 + 60,
            variance: m2.dev.variance,
            sample: m2.dev.sample,
            sum: m2.dev.sum,
        }]
    );
}

/// THE POTS ARE ASKED BY THE NAME THE MODEL'S VECTOR ASKS THEM: the mock answers the vector's own query of a
/// market's surcharge pots, word for word, with the vector's own answer. (The plugin's read of a market is
/// answered by this mock in every test of the plugin: a name the vector does not ask is refused there.)
#[test]
fn the_surcharge_pots_are_read_by_the_models_own_vector_query() {
    let mut chain = chain();
    alice_sells_short(&mut chain);
    let mut finals = Vec::new();
    ex_model::vector2::finals(&chain.model, &mut finals);
    let text = |q: &Value| q["query"].as_str().unwrap_or_default().to_string();
    let pots = finals
        .iter()
        .find(|q| text(q).contains("surcharge"))
        .expect("the model's vector asks a market's surcharge pots");
    assert_eq!(
        said(&mut chain, None, &format!("{{ {} }}", text(pots))),
        pots["answer"],
        "{}",
        text(pots)
    );
}

#[test]
fn the_reads_say_the_parts_the_clock_the_parameters_and_the_debts() {
    let mut chain = chain();
    alice_sells_short(&mut chain);
    let public = said(
        &mut chain,
        None,
        "{ public { config { open built marginOpen } market(id: 1) { surchargePot { base quote } clock { slow time variance sample sum } params { speedPpm openMarginPpm minBorrow rateInitialPpm rateCatchupMax } debts { token sd shares rate rateTime time earned residual steps } } } }",
    );
    assert_eq!(
        public["public"]["config"],
        json!({ "open": 3, "built": 3, "marginOpen": true })
    );
    let market = &public["public"]["market"];
    let (m, m2) = (&chain.model.markets[&MK], &chain.model.s2.markets[&MK]);
    assert!(m.sx > 0, "the sale paid a surcharge");
    assert_eq!(
        market["surchargePot"],
        json!({ "base": m.sx.to_string(), "quote": m.sy.to_string() })
    );
    assert_eq!(
        market["clock"],
        json!({
            "slow": m2.slow.to_string(), "time": T0 + 60, "variance": m2.dev.variance.to_string(),
            "sample": m2.dev.sample.to_string(), "sum": m2.dev.sum.to_string(),
        })
    );
    assert_eq!(
        market["params"],
        json!({ "speedPpm": 50_000, "openMarginPpm": 1_250_000, "minBorrow": 10_000, "rateInitialPpm": 50_000, "rateCatchupMax": 512 })
    );
    let row = |token: u32| {
        let d = debt(&chain, token);
        json!({
            "token": token, "sd": d.sd.to_string(), "shares": d.shares.to_string(), "rate": d.rate.to_string(),
            "rateTime": d.rate_time, "time": d.time, "earned": d.earned.to_string(),
            "residual": d.residual.to_string(), "steps": d.steps,
        })
    };
    assert_eq!(market["debts"], json!([row(BASE), row(QUOTE)]));
    assert_eq!(market["debts"][0]["sd"], margin::fp(SOLD_SHORT).to_string());
    assert_eq!(market["debts"][1]["sd"], "0");
}

const OWED: &str =
    "margin(first: 10) { edges { node { market token units step principal cost } } }";

#[test]
fn what_a_person_owes_is_read_by_them_alone_and_holding_collateral_is_no_row() {
    let mut chain = chain();
    alice_sells_short(&mut chain);
    // Bob holds collateral in his margin row and owes nothing.
    chain.act("bob", &to_margin(QUOTE, 5_000_000)).unwrap();
    let p = position(&chain, "alice").unwrap();
    let alice = said(
        &mut chain,
        Some("alice"),
        &format!("{{ me(user: \"alice\") {{ {OWED} }} }}"),
    );
    assert_eq!(
        alice["me"]["margin"]["edges"],
        json!([{ "node": {
            "market": MK, "token": BASE, "units": p.units.to_string(), "step": p.step,
            "principal": SOLD_SHORT, "cost": p.cost,
        } }])
    );
    let bob = said(
        &mut chain,
        Some("bob"),
        &format!("{{ me(user: \"bob\") {{ {OWED} }} }}"),
    );
    assert_eq!(bob["me"]["margin"]["edges"], json!([]));
}

#[test]
fn an_order_says_its_kind_as_placed_and_its_mode() {
    let mut chain = chain();
    chain
        .act("alice", &to_margin(QUOTE, 4_000_000_000))
        .unwrap();
    // Four orders that rest above the pool's price: on margin and not, of each kind.
    let mut placed = |mode: u8, kind: u8| {
        let input = OrderInput {
            market: MK,
            mode,
            side: SELL,
            amount: 2_000_000,
            limit: Ratio {
                quote: 601,
                base: 4,
            },
            kind,
        };
        match chain
            .act("alice", &Action::PlaceLimit(input))
            .unwrap()
            .result
        {
            Answer::Place(p) => p.order,
            other => panic!("not a placement: {other:?}"),
        }
    };
    let ids = [placed(1, 1), placed(1, 0), placed(0, 1), placed(0, 0)];
    let orders = said(
        &mut chain,
        Some("alice"),
        "{ me(user: \"alice\") { orders(first: 10) { edges { node { id kind mode } } } } }",
    );
    assert_eq!(
        orders["me"]["orders"]["edges"],
        json!([
            { "node": { "id": ids[0], "kind": "POST_ONLY", "mode": "MARGIN" } },
            { "node": { "id": ids[1], "kind": "STANDARD", "mode": "MARGIN" } },
            { "node": { "id": ids[2], "kind": "POST_ONLY", "mode": "SPOT" } },
            { "node": { "id": ids[3], "kind": "STANDARD", "mode": "SPOT" } },
        ])
    );
}

#[test]
fn interest_is_charged_at_the_markets_clock_step_for_the_time_that_passed() {
    let mut chain = chain();
    alice_sells_short(&mut chain);
    let was = debt(&chain, BASE);
    let block = chain.next_block(T0 + 60 + DAY);
    chain
        .act("bob", &Action::Two(Action2::Poke { market: MK }))
        .unwrap();
    let charged = margin::interest(was.sd, was.rate, DAY, Faults::NONE);
    assert!(charged > 0);
    let read = said(
        &mut chain,
        None,
        "{ public { market(id: 1) { debts { token sd earned time } } } }",
    );
    assert_eq!(
        read["public"]["market"]["debts"][0],
        json!({
            "token": BASE, "sd": (was.sd + charged).to_string(), "earned": (was.earned + charged).to_string(),
            "time": T0 + 60 + DAY,
        })
    );
    // The step is said to everybody: the clock, then each token's debt row (a day of rate periods moved
    // both rates).
    assert_eq!(numbers(&chain, block, None), [8, 11, 11]);
    assert_eq!(
        chain.head(),
        block,
        "a block of a clock step alone is a block"
    );
}

const LINES: &str =
    "history(last: 10) { kind market side base quote order mode borrowed repaid interest loanToken to }";

fn lines(chain: &mut MockEx, who: &str) -> Value {
    said(
        chain,
        Some(who),
        &format!("{{ me(user: \"{who}\") {{ {LINES} }} }}"),
    )["me"]["history"]
        .clone()
}

#[test]
fn a_margin_trade_a_loan_at_posting_a_payment_and_a_move_each_leave_their_line() {
    let mut chain = chain();
    let (_, sold) = alice_sells_short(&mut chain);
    let lent = sold.more.lent.expect("a margin take");
    assert_eq!((lent.borrowed, lent.repaid), (SOLD_SHORT, 0));
    let Answer::Take(took) = &sold.result else {
        panic!("not a take")
    };
    // Bob posts a margin order that rests: he borrows now, and nothing trades.
    chain.act("bob", &to_margin(QUOTE, 2_000_000_000)).unwrap();
    let posted = chain.act("bob", &order(SELL, 5_000_000, 601, 0)).unwrap();
    let Answer::Place(resting) = &posted.result else {
        panic!("not a placement")
    };
    assert_eq!(posted.more.lent.unwrap().borrowed, 5_000_000);
    // A day on alice buys 3,000,000 base on margin: it pays part of her loan back, interest in it.
    chain.next_block(T0 + 60 + DAY);
    let before = position(&chain, "alice").unwrap();
    let bought = chain.act("alice", &take(1, BUY, 3_000_000)).unwrap();
    let paid = bought.more.lent.unwrap();
    let after = position(&chain, "alice").unwrap();
    assert!(paid.repaid > 0 && paid.borrowed == 0, "{paid:?}");
    let interest = paid.repaid - (before.principal - after.principal);
    assert!(interest > 0 && interest < paid.repaid, "{interest}");
    let Answer::Take(back) = &bought.result else {
        panic!("not a take")
    };
    chain.next_block(T0 + 61 + DAY);
    assert_eq!(
        lines(&mut chain, "alice"),
        json!([
            { "kind": "TOOK", "market": MK, "side": "BUY", "base": back.base, "quote": back.quote, "order": null,
              "mode": "MARGIN", "borrowed": 0, "repaid": paid.repaid, "interest": interest, "loanToken": BASE,
              "to": null },
            { "kind": "TOOK", "market": MK, "side": "SELL", "base": took.base, "quote": took.quote, "order": null,
              "mode": "MARGIN", "borrowed": SOLD_SHORT, "repaid": 0, "interest": 0, "loanToken": BASE,
              "to": null },
            { "kind": "MOVED", "market": MK, "side": "BUY", "base": 0, "quote": 1_000_000_000, "order": null,
              "mode": "MARGIN", "borrowed": 0, "repaid": 0, "interest": 0, "loanToken": null, "to": "MARGIN" },
        ])
    );
    assert_eq!(
        lines(&mut chain, "bob"),
        json!([
            { "kind": "BORROWED", "market": MK, "side": "SELL", "base": 0, "quote": 0, "order": resting.order,
              "mode": "MARGIN", "borrowed": 5_000_000, "repaid": 0, "interest": 0, "loanToken": BASE,
              "to": null },
            { "kind": "MOVED", "market": MK, "side": "BUY", "base": 0, "quote": 2_000_000_000u64, "order": null,
              "mode": "MARGIN", "borrowed": 0, "repaid": 0, "interest": 0, "loanToken": null, "to": "MARGIN" },
        ])
    );
}

#[test]
fn a_cancel_that_pays_a_loan_back_leaves_its_line_and_a_spot_trade_says_spot() {
    let mut chain = chain();
    chain.act("bob", &to_margin(QUOTE, 2_000_000_000)).unwrap();
    let posted = chain.act("bob", &order(SELL, 5_000_000, 601, 0)).unwrap();
    let Answer::Place(resting) = &posted.result else {
        panic!("not a placement")
    };
    let id = resting.order;
    chain.next_block(T0 + 2);
    // The cancel gives the 5,000,000 base back to the margin row, and they pay the loan back (all but
    // the millionth a payment by parts per million leaves).
    assert_eq!(
        position(&chain, "bob").expect("bob owes").principal,
        5_000_000
    );
    let (repaid, interest) = paid_back(&mut chain, "bob", &Action::Cancel { order: id });
    assert!((4_999_990..=5_000_001).contains(&repaid), "{repaid}");
    chain.act("bob", &take(0, SELL, 1_000_000)).unwrap();
    // (What the payment left in the row pays at the person's next margin action in the market.)
    let (rest, rest_interest) = paid_back(
        &mut chain,
        "bob",
        &Action::ToSpot {
            market: MK,
            token: QUOTE,
            amount: 400_000,
        },
    );
    chain.next_block(T0 + 3);
    let said = lines(&mut chain, "bob");
    assert_eq!(
        said[0],
        json!({ "kind": "MOVED", "market": MK, "side": "BUY", "base": 0, "quote": 400_000, "order": null,
            "mode": "MARGIN", "borrowed": 0, "repaid": rest, "interest": rest_interest, "loanToken": BASE,
            "to": "SPOT" })
    );
    assert_eq!(
        (
            &said[1]["kind"],
            &said[1]["mode"],
            &said[1]["borrowed"],
            &said[1]["loanToken"]
        ),
        (&json!("TOOK"), &json!("SPOT"), &json!(0), &Value::Null)
    );
    assert_eq!(
        said[2],
        json!({ "kind": "PAID", "market": MK, "side": "BUY", "base": 0, "quote": 0, "order": id,
            "mode": "MARGIN", "borrowed": 0, "repaid": repaid, "interest": interest, "loanToken": BASE,
            "to": null })
    );
}

/// WHERE A MOVE WENT is the margin account or the exchange balance, under
/// the numbers they always had; the 3 that once said "to the wallet" has no
/// destination, as any number nobody knows.
#[test]
fn a_line_given_the_number_3_has_no_destination() {
    use ex_mock_backends::ex::to_word;
    assert_eq!(
        [to_word(0), to_word(1), to_word(2), to_word(3), to_word(9)],
        [
            Value::Null,
            json!("MARGIN"),
            json!("SPOT"),
            Value::Null,
            Value::Null
        ]
    );
}
