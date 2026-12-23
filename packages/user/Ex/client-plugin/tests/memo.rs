//! WHICH TRANSFER IS WHICH LINE (`memo::decode`), one transfer at a time,
//! each written as the service writes it (`service/src/chain.rs`,
//! `pack_leg`, and `rules.rs`: which rows a leg is between) and with its
//! figures as the service's numbers and as the model's digits in text; and
//! what a line of the exchange's own says (`history::entry`).

use ex_client_plugin::api::live::Entry;
use ex_client_plugin::history::{self, Kind, Line};
use ex_client_plugin::memo::{self, to, what};
use ex_client_plugin::names::number;
use ex_client_plugin::seam_transfers::{Row, Transfer};
use serde_json::{json, Value};

const ME: &str = "alice";
const EX: &str = "ex";
/// A person whose name is hashed: her spelling, and the text of her number.
const LONG: &str = "tkbznonku";
const NUMBER: &str = "#lahl5g6q6hxia";
const TIME: u32 = 1_800_000_123;
const SEQ: u64 = ((TIME as u64) << 32) | 7;
const BASE: u32 = 1;
const QUOTE: u32 = 2;
const SHARE: u32 = 9;

fn row(trustee: &str, beneficiary: &str, kind: u8, tag: u64) -> Row {
    Row {
        trustee: trustee.into(),
        beneficiary: beneficiary.into(),
        kind,
        tag,
    }
}

/// A person's own balance; the exchange's own balance is `own(EX)`.
fn own(a: &str) -> Row {
    row(a, a, 0, 0)
}
/// A person's exchange balance.
fn spot(a: &str) -> Row {
    row(EX, a, 16, 0)
}
/// A person's margin account of a market.
fn margin(a: &str, market: u64) -> Row {
    row(EX, a, 17, market)
}
/// A market's pool, a price level of it, and its row of proceeds.
fn pool(market: u64) -> Row {
    row(EX, EX, 18, market)
}
fn level(market: u64) -> Row {
    row(EX, EX, 19, (market << 32) | (1 << 24) | 5)
}
fn paid(market: u64) -> Row {
    row(EX, EX, 22, market)
}

fn data(said: Value) -> Vec<u8> {
    psio::pjson_json::from_json(&said.to_string()).expect("pjson")
}

fn transfer(token: u32, from: Row, to: Row, units: u64, data: Vec<u8>) -> Transfer {
    Transfer {
        seq: SEQ,
        time: TIME,
        token,
        from,
        to,
        units,
        memo: "her words".into(),
        data,
    }
}

/// The line the transfer is to `who`; none: it is walked past.
fn line_of(who: &str, t: &Transfer) -> Option<Entry> {
    let walked = memo::decode(t, number(who), number(EX));
    assert_eq!(
        (walked.seq, walked.time),
        (SEQ, TIME),
        "walked by its number and time"
    );
    walked.line
}

fn line(t: &Transfer) -> Option<Entry> {
    line_of(ME, t)
}

/// What every line of a transfer says: its number, its time, its token and amount.
fn of(what: &str, token: u32, units: u64) -> Entry {
    Entry {
        seq: SEQ,
        time: TIME,
        token,
        amount: units,
        what: what.into(),
        ..Entry::default()
    }
}

#[test]
fn a_deposit_and_a_withdrawal_are_the_persons_own_transfers_and_carry_no_data() {
    let deposit = Entry {
        memo: "her words".into(),
        incoming: true,
        ..of(what::DEPOSIT, BASE, 500)
    };
    assert_eq!(
        line(&transfer(BASE, own(ME), spot(ME), 500, vec![])),
        Some(deposit.clone())
    );
    // (Paid in for her by somebody else: into her exchange balance all the same.)
    assert_eq!(
        line(&transfer(BASE, own("bob"), spot(ME), 500, vec![])),
        Some(deposit)
    );
    assert_eq!(
        line(&transfer(QUOTE, spot(ME), own(ME), 345, vec![])),
        Some(Entry {
            memo: "her words".into(),
            ..of(what::WITHDRAW, QUOTE, 345)
        })
    );
    // Not hers, or not her exchange balance: no line.
    for (from, to) in [
        (own(ME), own("bob")),
        (own("bob"), spot("bob")),
        (spot("bob"), own("bob")),
        (own(ME), margin(ME, 1)),
        (own(ME), pool(1)),
        (spot(ME), own("bob")),
    ] {
        let t = transfer(BASE, from, to, 5, vec![]);
        assert_eq!(line(&t), None, "{t:?}");
    }
}

/// The leg of a claim or a cancel that pays an order's proceeds: out of
/// the market's row of them. `text`: the figures as digits in text.
fn proceeds(w: &str, side: u8, order: u64, text: bool) -> Vec<u8> {
    let n = |v: u64| if text { json!(v.to_string()) } else { json!(v) };
    data(
        json!({ "v": 1, "w": w, "mk": 3, "s": side, "m": 17, "x": 2, "o": n(order), "b": n(11), "q": n(22) }),
    )
}

#[test]
fn a_payout_is_the_transfer_out_of_the_markets_proceeds_for_one_order() {
    for text in [false, true] {
        for w in ["claim", "cancel"] {
            // An order that sold: its proceeds are the market's quote token.
            let sold = transfer(QUOTE, paid(3), spot(ME), 880, proceeds(w, 1, 42, text));
            assert_eq!(
                line(&sold),
                Some(Entry {
                    market: Some(3),
                    order: Some(42),
                    incoming: true,
                    quote: Some(880),
                    mode: Some("SPOT".into()),
                    ..of(what::PAYOUT, QUOTE, 880)
                }),
                "{w}, figures as text: {text}"
            );
            // An order that bought: the base token. A margin order's are paid into the margin account.
            let bought = transfer(BASE, paid(3), margin(ME, 3), 70, proceeds(w, 0, 43, text));
            assert_eq!(
                line(&bought),
                Some(Entry {
                    market: Some(3),
                    order: Some(43),
                    incoming: true,
                    base: Some(70),
                    mode: Some("MARGIN".into()),
                    ..of(what::PAYOUT, BASE, 70)
                }),
                "{w}, figures as text: {text}"
            );
        }
    }
}

/// WHAT A CANCEL (and a claim that ends the order) GIVES BACK OF THE ORDER
/// ITSELF comes out of its PRICE LEVEL'S row, under the same word: no
/// payout. Nor is a leg of a trade: what a taker is handed out of a level
/// or the pool, what a taker pays, what a placing puts on a level.
#[test]
fn what_a_cancel_gives_back_and_the_legs_of_a_trade_are_no_payout() {
    let order = |w: &str| proceeds(w, 1, 42, false);
    let no_line = [
        (
            "a cancel's give-back",
            transfer(BASE, level(3), spot(ME), 300, order("cancel")),
        ),
        (
            "a claim's give-back",
            transfer(BASE, level(3), spot(ME), 300, order("claim")),
        ),
        (
            "a margin order's give-back",
            transfer(BASE, level(3), margin(ME, 3), 300, order("cancel")),
        ),
        (
            "a taker handed out of a level",
            transfer(BASE, level(3), spot(ME), 300, order("fill")),
        ),
        (
            "a taker handed out of the pool",
            transfer(BASE, pool(3), spot(ME), 300, order("fill")),
        ),
        (
            "a taker's payment to the makers",
            transfer(QUOTE, spot(ME), paid(3), 300, order("pay")),
        ),
        (
            "a taker's payment to the pool",
            transfer(QUOTE, spot(ME), pool(3), 300, order("pay")),
        ),
        (
            "a placing",
            transfer(BASE, spot(ME), level(3), 300, order("place")),
        ),
        // (Out of the row of proceeds, and not a payout's word: nothing the exchange does today.)
        (
            "a trade's leg out of the proceeds",
            transfer(QUOTE, paid(3), spot(ME), 300, order("fill")),
        ),
        // Another market's row of proceeds than the leg names; another person's payout.
        (
            "proceeds of another market",
            transfer(QUOTE, paid(4), spot(ME), 300, order("claim")),
        ),
        (
            "another person's payout",
            transfer(QUOTE, paid(3), spot("bob"), 300, order("claim")),
        ),
        // A payout names its order and its side.
        (
            "a payout of no order",
            transfer(
                QUOTE,
                paid(3),
                spot(ME),
                300,
                data(json!({ "v": 1, "w": "claim", "mk": 3, "s": 1 })),
            ),
        ),
        (
            "a payout of no side",
            transfer(
                QUOTE,
                paid(3),
                spot(ME),
                300,
                data(json!({ "v": 1, "w": "claim", "mk": 3, "o": 42 })),
            ),
        ),
    ];
    for (which, t) in no_line {
        assert_eq!(line(&t), None, "{which}: {t:?}");
    }
}

#[test]
fn a_move_says_where_to_by_its_two_rows() {
    let moved = || data(json!({ "v": 1, "w": "move", "mk": 3 }));
    let to_where = |incoming: bool, to: &str, token: u32, units: u64| Entry {
        market: Some(3),
        incoming,
        to: Some(to.into()),
        mode: Some("MARGIN".into()),
        ..of(what::MOVE, token, units)
    };
    assert_eq!(
        line(&transfer(QUOTE, spot(ME), margin(ME, 3), 2_000, moved())),
        Some(to_where(true, to::MARGIN, QUOTE, 2_000))
    );
    assert_eq!(
        line(&transfer(BASE, margin(ME, 3), spot(ME), 150, moved())),
        Some(to_where(false, to::SPOT, BASE, 150))
    );
    assert_eq!(
        line(&transfer(BASE, margin(ME, 3), own(ME), 150, moved())),
        Some(to_where(false, to::WALLET, BASE, 150))
    );
    // Another market's margin account than the move names, another person's rows, rows a move is not between.
    for (from, to) in [
        (spot(ME), margin(ME, 4)),
        (margin(ME, 4), spot(ME)),
        (spot("bob"), margin("bob", 3)),
        (margin(ME, 3), own("bob")),
        (spot(ME), own(ME)),
        (own(ME), margin(ME, 3)),
    ] {
        let t = transfer(BASE, from, to, 5, moved());
        assert_eq!(line(&t), None, "{t:?}");
    }
}

/// AN ENTRY AND AN EXIT ARE READ FROM THE TRANSFER OF THE SHARES: handed to
/// the person out of the exchange's own balance, and handed back into it.
/// Every transfer of an entry carries both amounts in its note; the
/// transfers of the two tokens (which are not always both there) and of a
/// conversion are no line.
#[test]
fn a_pool_entered_or_left_is_the_transfer_of_the_shares_and_no_other_leg_of_it() {
    for text in [false, true] {
        let n = |v: u64| if text { json!(v.to_string()) } else { json!(v) };
        let note = |w: &str, b: u64, q: u64| {
            data(json!({ "v": 1, "w": w, "mk": 3, "b": n(b), "q": n(q), "f": n(4), "t": n(900) }))
        };
        assert_eq!(
            line(&transfer(
                SHARE,
                own(EX),
                spot(ME),
                7_000,
                note("enter", 100, 200)
            )),
            Some(Entry {
                market: Some(3),
                base: Some(100),
                quote: Some(200),
                mode: Some("SPOT".into()),
                ..of(what::ENTER, SHARE, 7_000)
            }),
            "figures as text: {text}"
        );
        assert_eq!(
            line(&transfer(
                SHARE,
                spot(ME),
                own(EX),
                3_500,
                note("exit", 51, 99)
            )),
            Some(Entry {
                market: Some(3),
                incoming: true,
                base: Some(51),
                quote: Some(99),
                mode: Some("SPOT".into()),
                ..of(what::EXIT, SHARE, 3_500)
            }),
            "figures as text: {text}"
        );
        // An entry of one token alone that nothing was converted for: the other is not said.
        assert_eq!(
            line(&transfer(
                SHARE,
                own(EX),
                spot(ME),
                7_000,
                note("enter", 100, 0)
            ))
            .map(|e| (e.base, e.quote)),
            Some((Some(100), None))
        );
        let no_line = [
            (
                "an entry's base",
                transfer(BASE, spot(ME), pool(3), 100, note("enter", 100, 200)),
            ),
            (
                "an entry's quote",
                transfer(QUOTE, spot(ME), pool(3), 200, note("enter", 100, 200)),
            ),
            (
                "what an entry was paid of a token",
                transfer(QUOTE, pool(3), spot(ME), 9, note("enter", 100, 200)),
            ),
            (
                "a conversion's payment",
                transfer(BASE, spot(ME), paid(3), 30, note("enter", 100, 200)),
            ),
            (
                "an exit's base",
                transfer(BASE, pool(3), spot(ME), 51, note("exit", 51, 99)),
            ),
            (
                "an exit's quote",
                transfer(QUOTE, pool(3), spot(ME), 99, note("exit", 51, 99)),
            ),
            (
                "another person's shares",
                transfer(SHARE, own(EX), spot("bob"), 7_000, note("enter", 100, 200)),
            ),
            (
                "shares handed back by another",
                transfer(SHARE, spot("bob"), own(EX), 7_000, note("exit", 51, 99)),
            ),
        ];
        for (which, t) in no_line {
            assert_eq!(line(&t), None, "{which}: {t:?}");
        }
    }
}

/// What the exchange says itself, and what is no note of its: walked past.
#[test]
fn a_loans_legs_a_covers_and_a_note_that_is_none_of_the_exchanges_are_no_line() {
    let note = |w: &str| data(json!({ "v": 1, "w": w, "mk": 3, "s": 1, "o": 42, "b": 1, "q": 2 }));
    let no_line = [
        (
            "a loan",
            transfer(BASE, pool(3), margin(ME, 3), 500, note("borrow")),
        ),
        (
            "a loan's payment",
            transfer(BASE, margin(ME, 3), pool(3), 500, note("repay")),
        ),
        (
            "a forced cover",
            transfer(BASE, margin(ME, 3), pool(3), 500, note("cover")),
        ),
        (
            "rounding",
            transfer(BASE, level(3), pool(3), 1, note("dust")),
        ),
        (
            "a word the exchange does not write",
            transfer(QUOTE, paid(3), spot(ME), 5, note("gift")),
        ),
        (
            "a note without its word",
            transfer(
                QUOTE,
                paid(3),
                spot(ME),
                5,
                data(json!({ "v": 1, "mk": 3, "o": 42, "s": 1 })),
            ),
        ),
        (
            "a note without its market",
            transfer(
                QUOTE,
                paid(3),
                spot(ME),
                5,
                data(json!({ "v": 1, "w": "claim", "o": 42, "s": 1 })),
            ),
        ),
        (
            "a note that is no object",
            transfer(QUOTE, paid(3), spot(ME), 5, data(json!("claim"))),
        ),
        (
            "bytes that are no note",
            transfer(QUOTE, paid(3), spot(ME), 5, vec![0xff, 0x00, 0x13]),
        ),
        // (With any bytes at all a transfer is no deposit and no withdrawal: those carry none.)
        (
            "a deposit's rows with a note",
            transfer(BASE, own(ME), spot(ME), 5, note("gift")),
        ),
        (
            "a withdrawal's rows with a note",
            transfer(BASE, spot(ME), own(ME), 5, vec![0xff]),
        ),
    ];
    for (which, t) in no_line {
        assert_eq!(line(&t), None, "{which}: {t:?}");
    }
}

/// AN ACCOUNT OF A TRANSFER IS TEXT, AND THE SAME ACCOUNT COMES IN TWO
/// SPELLINGS: its name, and the `#` text of its number. They are one
/// account, in any mix within one transfer; and another account is not
/// she, whatever its letters.
#[test]
fn the_same_account_in_two_spellings_is_one_account() {
    assert_eq!(number(LONG), number(NUMBER), "the two texts of one account");
    assert_ne!(LONG, NUMBER);
    let each = [LONG, NUMBER];
    let moved = || data(json!({ "v": 1, "w": "move", "mk": 3 }));
    let claimed = || proceeds("claim", 1, 42, false);
    let hers = |trustee: &str, beneficiary: &str| row(trustee, beneficiary, 0, 0);
    for signed_in_as in each {
        for a in each {
            for b in each {
                let which = format!("signed in as {signed_in_as}; the transfer says {a} and {b}");
                let said = |t: &Transfer| line_of(signed_in_as, t).map(|e| e.what);
                assert_eq!(
                    said(&transfer(BASE, hers(a, b), spot(b), 5, vec![])).as_deref(),
                    Some(what::DEPOSIT),
                    "{which}"
                );
                assert_eq!(
                    said(&transfer(BASE, spot(a), hers(b, a), 5, vec![])).as_deref(),
                    Some(what::WITHDRAW),
                    "{which}"
                );
                assert_eq!(
                    said(&transfer(QUOTE, paid(3), spot(a), 5, claimed())).as_deref(),
                    Some(what::PAYOUT),
                    "{which}"
                );
                assert_eq!(
                    said(&transfer(QUOTE, spot(a), margin(b, 3), 5, moved())).as_deref(),
                    Some(what::MOVE),
                    "{which}"
                );
            }
        }
    }
    // Another account: not she, in either spelling of hers.
    for signed_in_as in each {
        assert_eq!(
            line_of(signed_in_as, &transfer(QUOTE, spot(ME), own(ME), 5, vec![])),
            None
        );
        assert_eq!(
            line_of(
                signed_in_as,
                &transfer(QUOTE, paid(3), spot(ME), 5, claimed())
            ),
            None
        );
    }
    // A text that is no account's names nobody: not the person, and not the exchange.
    assert_eq!(
        memo::decode(
            &transfer(BASE, own("Not A Name"), spot("Not A Name"), 5, vec![]),
            0,
            number(EX)
        )
        .line,
        None,
        "nobody is signed in: no transfer is theirs"
    );
}

// ---------------------------------------------------------------- the exchange's own lines

fn own_line(kind: Kind) -> Line {
    Line {
        n: 12,
        kind,
        time: TIME,
        market: 3,
        base_token: BASE,
        quote_token: QUOTE,
        side: String::new(),
        base: 0,
        quote: 880,
        fee: 0,
        order: Some(42),
        margin: true,
        borrowed: 0,
        repaid: 500,
        interest: 20,
        loan_token: Some(BASE),
        to: None,
    }
}

/// OF A PAYOUT AND OF A MOVE THE EXCHANGE'S OWN LINE SAYS ONLY WHAT WAS
/// PAID BACK OF A LOAN (what was paid out or moved is the transfer's
/// line): a line of its own, REPAY, of the token owed, with the interest in
/// it; the payout's order, or that it was a move.
#[test]
fn of_a_payout_and_of_a_move_the_exchanges_line_is_what_they_paid_back_of_a_loan() {
    let repaid = |order: Option<u64>, to: Option<&str>| Entry {
        seq: history::order_key(TIME, true, 12),
        time: TIME,
        what: what::REPAY.into(),
        market: Some(3),
        order,
        token: BASE,
        amount: 500,
        incoming: false,
        mode: Some("MARGIN".into()),
        borrowed: Some(0),
        repaid: Some(500),
        interest: Some(20),
        to: to.map(str::to_string),
        loan_token: Some(BASE),
        ..Entry::default()
    };
    assert_eq!(
        history::entry(&own_line(Kind::Paid)),
        repaid(Some(42), None)
    );
    // (A `cancelAll`'s payouts together: no one order.)
    assert_eq!(
        history::entry(&Line {
            order: None,
            ..own_line(Kind::Paid)
        }),
        repaid(None, None)
    );
    assert_eq!(
        history::entry(&Line {
            order: None,
            base: 700,
            quote: 0,
            to: Some("MARGIN".into()),
            ..own_line(Kind::Moved)
        }),
        repaid(None, Some("MARGIN"))
    );
}

/// A line of the exchange's of something a transfer says, and that paid
/// back nothing, is of no kind: it is held (its number and its time) and
/// shown nowhere.
#[test]
fn a_line_of_the_exchanges_that_a_transfer_says_is_of_no_kind() {
    let nothing_back = |kind: Kind, margin: bool| Line {
        margin,
        repaid: 0,
        interest: 0,
        loan_token: None,
        ..own_line(kind)
    };
    let unshown = [
        ("a spot payout", nothing_back(Kind::Paid, false)),
        (
            "a margin payout that paid nothing back",
            nothing_back(Kind::Paid, true),
        ),
        (
            "a move that paid nothing back",
            nothing_back(Kind::Moved, true),
        ),
        ("a pool entered", nothing_back(Kind::Entered, false)),
        ("a pool left", nothing_back(Kind::Exited, false)),
        // (A loan's figures on a line that is not of a margin account: nothing the exchange writes.)
        (
            "a spot payout with a loan's figures",
            Line {
                margin: false,
                ..own_line(Kind::Paid)
            },
        ),
        ("a pool line with a loan's figures", own_line(Kind::Entered)),
    ];
    for (which, l) in unshown {
        assert_eq!(
            history::entry(&l),
            Entry {
                seq: history::order_key(TIME, true, 12),
                time: TIME,
                what: what::NONE.into(),
                ..Entry::default()
            },
            "{which}"
        );
    }
}
