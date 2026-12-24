//! THE TAPE: a forced cover is a row of it. The number a cover takes and the trade after
//! it; the ring's row for each owed token (side, amounts, price, time, mark) in a read
//! after the block; the pages of the read across a cover's row; the ring's 240; that the
//! step check says a number not taken and a row not kept; and that a cover one of whose
//! amounts is 0 has its number and no row.
//!
//! The figures are those of the plays' files: in play (a) another sells 5 BTC an hour, and
//! the hour's sale that brings the borrower's first forced cover makes the cover first,
//! then its own trade.

mod common;
use ex_model::cover::CoverEvent;
use ex_model::fault::{Fault, Faults};
use ex_model::math::{Px, BUY, SELL};
use ex_model::stage2::Event2;
use ex_model::tape::{Row, Tape, TAPE};
use ex_model::vector::{self, Trouble};
use ex_model::{Action, Event, Model, Outcome, Ratio};

/// A vector file's first `steps` steps as the runner plays them (steps of one second are
/// one block), `faults` planted from the first step on: the model they leave, the block
/// and the second of the last one, and what the last one did.
fn played(name: &str, steps: usize, faults: Faults) -> (Model, u32, u32, Outcome) {
    let v = common::file(name);
    let mut m = vector::setup(&v).unwrap();
    m.faults = faults;
    let (mut block, mut at, mut last) = (0u32, None, None);
    for step in v["steps"].as_array().unwrap().iter().take(steps) {
        let time = step["time"].as_u64().unwrap() as u32;
        if at != Some(time) {
            block += 1;
            at = Some(time);
        }
        m.at_block(block);
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        last = m.apply(time, step["sender"].as_str().unwrap(), &act).ok();
    }
    (
        m,
        block,
        at.unwrap(),
        last.expect("the last step is accepted"),
    )
}

/// A whole file played.
fn whole(name: &str, faults: Faults) -> (Model, u32, u32) {
    let steps = common::file(name)["steps"].as_array().unwrap().len();
    let (m, block, time, _) = played(name, steps, faults);
    (m, block, time)
}

/// The numbers of an action's events 13, in order; of its event 3; and the trade each
/// of its transfers names. (A cover's own transfers name no trade: a hand-over's, which
/// the action makes or leaves to a later one, and what the pool's row pays the orders.
/// They are asserted so here and left out of the list.)
fn numbers(out: &Outcome) -> (Vec<u64>, Option<u64>, Vec<Option<u64>>) {
    assert!(
        out.transfers
            .iter()
            .filter(|t| t.data.w == "cover")
            .all(|t| t.data.t.is_none()),
        "a cover's transfer names a trade"
    );
    let covers = out
        .more
        .events
        .iter()
        .filter_map(|e| match e {
            Event2::Cover(CoverEvent::CoverMade { seq, .. }) => Some(*seq),
            _ => None,
        })
        .collect();
    let trade = out.events.iter().find_map(|e| match e {
        Event::Traded { seq, .. } => Some(*seq),
        _ => None,
    });
    (
        covers,
        trade,
        out.transfers
            .iter()
            .filter(|t| t.data.w != "cover")
            .map(|t| t.data.t)
            .collect(),
    )
}

/// A plain take of `other`.
fn take(m: &mut Model, block: u32, time: u32, buy: bool, base: u64) -> Outcome {
    let worst_price = if buy {
        Ratio {
            quote: u64::MAX,
            base: 1,
        }
    } else {
        Ratio {
            quote: 1,
            base: u64::MAX,
        }
    };
    m.at_block(block);
    m.apply(
        time,
        "other",
        &Action::Take {
            market: 1,
            mode: 0,
            side: if buy { BUY } else { SELL },
            amount: base,
            worst_price,
            at_least: 0,
        },
    )
    .expect("a take")
}

// PLAY (a), LONG: she owes USD. The file's step 30 (block 28, second 97,500): the other's
// sale of 5 BTC, before which 0.01188781 of her BTC is sold for 502.3158 USD (the fee in
// it): 42,254.70 USD a BTC. The cover's own moment is the gap's first second, 93,900.
const LONG_STEPS: usize = 31;
const LONG_COVER: Row = Row {
    seq: 28 << 32,
    side: SELL,
    base: 1_188_781,
    quote: 5_023_158,
    px: Px {
        m: 2_268_531_728,
        x: -29,
    },
    time: 93_900,
    cover: true,
};
/// The sale itself: 5 BTC for 210,550.8748 USD; the pool then stands at 41,924.65.
const LONG_TRADE: Row = Row {
    seq: 28 << 32 | 1,
    side: SELL,
    base: 500_000_000,
    quote: 2_105_508_748,
    px: Px {
        m: 2_250_812_679,
        x: -29,
    },
    time: 97_500,
    cover: false,
};
/// The sale of the hour before.
const LONG_BEFORE: Row = Row {
    seq: 27 << 32,
    side: SELL,
    base: 500_000_000,
    quote: 2_124_270_601,
    px: Px {
        m: 2_270_824_738,
        x: -29,
    },
    time: 93_900,
    cover: false,
};

// THE SAME BORROWER SHORT: she owes BTC. The file's step 26 (block 24, second 83,100): the
// other's purchase of 5 BTC, before which 624.7742 of her USD buy 0.00915732 BTC back:
// 68,226.75 USD a BTC.
const SHORT_STEPS: usize = 27;
const SHORT_COVER: Row = Row {
    seq: 24 << 32,
    side: BUY,
    base: 915_732,
    quote: 6_247_742,
    px: Px {
        m: 3_662_895_853,
        x: -29,
    },
    time: 79_500,
    cover: true,
};
const SHORT_TRADE: Row = Row {
    seq: 24 << 32 | 1,
    side: BUY,
    base: 500_000_000,
    quote: 3_427_216_845,
    px: Px {
        m: 3_700_734_587,
        x: -29,
    },
    time: 83_100,
    cover: false,
};

/// THE NUMBER. The cover takes the block's next number where it is made; the trade of the
/// same action carries the one after, in its event and in its transfers (the cover's own
/// transfer names no trade). Three covers of one clock step take three numbers, and a
/// trade later in that block the fourth.
#[test]
fn a_cover_takes_the_next_number_and_the_trade_after_it_the_one_after() {
    let long = |f| numbers(&played("play-long", LONG_STEPS, f).3);
    let named = Some(28 << 32 | 1);
    assert_eq!(
        long(Faults::NONE),
        (vec![28 << 32], named, vec![named, named])
    );
    // `cover-stream-quiet`: two years with no action, then one clock step (block 2) makes
    // three covers. A purchase follows in the same block.
    let quiet = |f| {
        let (mut m, block, time, out) = played("cover-stream-quiet", 8, f);
        let after = take(&mut m, block, time, true, 1_000_000);
        (block, numbers(&out).0, numbers(&after).1)
    };
    assert_eq!(
        quiet(Faults::NONE),
        (
            2,
            vec![2 << 32, 2 << 32 | 1, 2 << 32 | 2],
            Some(2 << 32 | 3)
        )
    );
    // Seen red: the number is read and not taken. The trade after a cover gets the
    // cover's number, and so does every cover after the first.
    let f = Faults::one(Fault::TpCoverSeqNotTaken);
    let same = Some(28 << 32);
    assert_eq!(long(f), (vec![28 << 32], same, vec![same, same]));
    assert_eq!(
        quiet(f),
        (2, vec![2 << 32, 2 << 32, 2 << 32], Some(2 << 32))
    );
}

/// The two newest rows of the tape after the block of a play's first cover.
fn after_the_block(play: &str, steps: usize, f: Faults) -> Vec<Row> {
    played(play, steps, f).0.trades(1, Some(2), None)
}

/// THE RING'S ROW. A read after the block answers the cover as a row of the tape, under
/// the trade that followed it: marked, the side and the two amounts by the token owed
/// (quote owed: base was sold; base owed: base was bought), the price what was sold over
/// what was bought as quote a base, the time the cover's own.
#[test]
fn a_read_after_the_block_answers_the_cover_s_row_under_the_trade_s() {
    let long = |f| after_the_block("play-long", LONG_STEPS, f);
    let short = |f| after_the_block("play-short", SHORT_STEPS, f);
    assert_eq!(long(Faults::NONE), [LONG_TRADE, LONG_COVER]);
    assert_eq!(short(Faults::NONE), [SHORT_TRADE, SHORT_COVER]);

    // Seen red, one planted fault at a time.
    let one = Faults::one;
    // The ring keeps no row for a cover: the read answers the trades alone.
    assert_eq!(long(one(Fault::TpCoverNotKept)), [LONG_TRADE, LONG_BEFORE]);
    // The mark, wrong on a cover; wrong on a trade.
    assert_eq!(
        long(one(Fault::TpCoverUnmarked)),
        [
            LONG_TRADE,
            Row {
                cover: false,
                ..LONG_COVER
            }
        ]
    );
    assert_eq!(
        long(one(Fault::TpTradeMarked)),
        [
            Row {
                cover: true,
                ..LONG_TRADE
            },
            LONG_COVER
        ]
    );
    // The side, for each owed token.
    assert_eq!(
        long(one(Fault::TpCoverSideTurned))[1],
        Row {
            side: BUY,
            ..LONG_COVER
        }
    );
    assert_eq!(
        short(one(Fault::TpCoverSideTurned))[1],
        Row {
            side: SELL,
            ..SHORT_COVER
        }
    );
    // The two amounts, for each owed token.
    assert_eq!(
        long(one(Fault::TpCoverAmountsTurned))[1],
        Row {
            base: 5_023_158,
            quote: 1_188_781,
            ..LONG_COVER
        }
    );
    assert_eq!(
        short(one(Fault::TpCoverAmountsTurned))[1],
        Row {
            base: 6_247_742,
            quote: 915_732,
            ..SHORT_COVER
        }
    );
    // The price: the pool's after the action, which is the trade's own.
    assert_eq!(
        long(one(Fault::TpCoverPxOfPool))[1],
        Row {
            px: LONG_TRADE.px,
            ..LONG_COVER
        }
    );
    assert_eq!(
        short(one(Fault::TpCoverPxOfPool))[1],
        Row {
            px: SHORT_TRADE.px,
            ..SHORT_COVER
        }
    );
    // The time: the block's.
    assert_eq!(
        long(one(Fault::TpCoverBlockTime))[1],
        Row {
            time: 97_500,
            ..LONG_COVER
        }
    );
}

/// The tape read page after page, each page asked with the seq of the last row of the one
/// before. (Bounded: a read that repeats a row would go on for ever.)
fn walk(m: &Model, size: u32) -> Vec<Row> {
    let mut all: Vec<Row> = vec![];
    while all.len() < 2 * TAPE {
        let page = m.trades(1, Some(size), all.last().map(|r| r.seq));
        if page.is_empty() {
            break;
        }
        all.extend(page);
    }
    all
}

/// THE PAGES. Play (a), long, to its end: 39 rows, six of them covers, each under the
/// trade of its action. Whatever the page's size, the pages together are the tape, each
/// row once; a page asked with the seq of the trade above a cover begins with the cover's
/// row, and one asked with the cover's seq begins with the row under it.
#[test]
fn the_pages_of_the_read_neither_skip_nor_repeat_a_cover_s_row() {
    let pages = |f: Faults| {
        let (m, _, _) = whole("play-long", f);
        let tape = m.trades(1, None, None);
        let covers: Vec<usize> = (0..tape.len()).filter(|i| tape[*i].cover).collect();
        let together = [1, 2, 5].map(|size| walk(&m, size) == tape);
        (
            (tape.len(), covers, tape[10..13].to_vec()),
            together,
            m.trades(1, Some(1), Some(LONG_TRADE.seq)),
            m.trades(1, Some(1), Some(LONG_COVER.seq)),
            walk(&m, 2)[..4].iter().map(|r| r.seq).collect::<Vec<_>>(),
        )
    };
    let (tape, together, under_the_trade, under_the_cover, first_four) = pages(Faults::NONE);
    assert_eq!(
        tape,
        (
            39,
            vec![1, 3, 5, 7, 9, 11],
            vec![LONG_TRADE, LONG_COVER, LONG_BEFORE]
        )
    );
    assert_eq!(together, [true, true, true]);
    assert_eq!(under_the_trade, [LONG_COVER]);
    assert_eq!(under_the_cover, [LONG_BEFORE]);
    // (Blocks 33 and 32: a trade over its cover, twice.)
    let newest = [33 << 32 | 1, 33 << 32, 32 << 32 | 1, 32 << 32];
    assert_eq!(first_four, newest);

    // Seen red: `before` answers the row of that seq too. The cover's row is repeated.
    let (_, together, under_the_trade, under_the_cover, first_four) =
        pages(Faults::one(Fault::TpBeforeInclusive));
    assert_eq!(together, [false, false, false]);
    assert_eq!(under_the_trade, [LONG_TRADE]);
    assert_eq!(under_the_cover, [LONG_COVER]);
    assert_eq!(first_four, [newest[0], newest[1], newest[1], newest[2]]);
    // Seen red: `before` passes over the newest row under it. The cover's row is skipped.
    let (_, together, under_the_trade, under_the_cover, first_four) =
        pages(Faults::one(Fault::TpBeforeSkipsOne));
    assert_eq!(together, [false, false, false]);
    assert_eq!(under_the_trade, [LONG_BEFORE]);
    assert_eq!(
        under_the_cover.iter().map(|r| r.seq).collect::<Vec<_>>(),
        [26 << 32]
    );
    assert_eq!(first_four, [newest[0], newest[1], newest[3], 31 << 32 | 1]);
}

/// THE RING'S 240. A cover's row takes a place in the ring as a trade's does, and leaves
/// it as one does. After play (a), long (39 rows: 33 trades, 6 covers) the other one
/// trades on, a row a block: what the ring holds once so many rows were written.
fn ring(written: usize, f: Faults) -> (usize, usize, Row) {
    let (mut m, mut block, time) = whole("play-long", f);
    for n in 39..written {
        block += 1;
        let out = take(&mut m, block, time, n % 2 == 0, 1_000_000);
        // (The premise: the filling makes trades alone, a row each.)
        assert!(numbers(&out).0.is_empty(), "the filling made a cover");
    }
    let tape = walk(&m, 100);
    (
        tape.len(),
        tape.iter().filter(|r| r.cover).count(),
        *tape.last().unwrap(),
    )
}

#[test]
fn a_cover_s_row_takes_a_place_in_the_ring_s_240() {
    // Her purchase, the tape's first row; and the first hourly sale, its second.
    let first = |r: Row| (r.seq, r.side, r.base, r.time);
    let (len, covers, oldest) = ring(240, Faults::NONE);
    assert_eq!(
        (len, covers, first(oldest)),
        (240, 6, (1 << 32, BUY, 10_000_000, 300))
    );
    let (len, covers, oldest) = ring(241, Faults::NONE);
    assert_eq!(
        (len, covers, first(oldest)),
        (240, 6, (2 << 32, SELL, 500_000_000, 3_900))
    );
    // 27 rows are older than her first cover's: 240 + 27 written, and it is the oldest;
    // one more, and it has left like any row, the trade of its action now the oldest.
    assert_eq!(ring(267, Faults::NONE), (240, 6, LONG_COVER));
    assert_eq!(ring(268, Faults::NONE), (240, 5, LONG_TRADE));
    // Seen red: the ring keeps one row more.
    let (len, covers, oldest) = ring(241, Faults::one(Fault::TpRingOneMore));
    assert_eq!(
        (len, covers, first(oldest)),
        (241, 6, (1 << 32, BUY, 10_000_000, 300))
    );
    assert_eq!(
        ring(268, Faults::one(Fault::TpRingOneMore)),
        (241, 6, LONG_COVER)
    );
}

/// THE STEP CHECK holds the same of every accepted step (the vectors' runner and the
/// random streams run it): each row of the action carries the block's next number, the
/// block's count goes on by as many, and the rings hold the rows.
#[test]
fn the_step_check_says_a_number_not_taken_and_a_row_not_kept() {
    let says = |file: &str, fault| match vector::write(&common::file(file), Faults::one(fault)) {
        Err(Trouble::Invariant(step, text)) => (step, text),
        other => panic!("{file} with {fault:?}: {other:?}"),
    };
    // A cover and then the action's own trade: the trade carries the cover's number.
    assert_eq!(
        says("play-long", Fault::TpCoverSeqNotTaken),
        (
            30,
            "the tape: the action's number 1 is 120259084288; the block's next is 120259084289"
                .to_string()
        )
    );
    // A clock step that makes one cover and no trade: the block's count stands still.
    assert_eq!(
        says("play-interest", Fault::TpCoverSeqNotTaken),
        (
            58,
            "the tape: the action took numbers: 1; the block's count went from 0 to 0".to_string()
        )
    );
    assert_eq!(
        says("play-long", Fault::TpCoverNotKept),
        (
            30,
            "the tape: the rings do not hold the rows of the action's events 13 and 3 after the ones they held".to_string()
        )
    );
}

/// NO ROW WHERE EITHER AMOUNT IS 0: a price of 0 is never on the tape. The cover has its
/// number all the same, and the tape then has no row of that number. No play makes such
/// a cover (one crossed whole against the other token's cover for less than an atom
/// would be one), so the function that makes a row from an event 13 is called here, and
/// a ring is written through it: a trade, the cover (the block's number 1), a trade.
#[test]
fn a_cover_with_an_amount_of_nothing_has_its_number_and_no_row() {
    let number = 9 << 32 | 1;
    // Market 1's base token is 1. Quote owed (token 2): nothing sold, nothing bought;
    // base owed: nothing sold, nothing bought.
    let made = |f| {
        [(2, 5, 0), (2, 0, 5), (1, 5, 0), (1, 0, 5)]
            .map(|(token, bought, sold)| Row::of_cover(1, token, 7, bought, sold, number, f))
    };
    assert_eq!(made(Faults::NONE), [None, None, None, None]);

    let px = Px { m: 1 << 31, x: -30 };
    let below = Row::of_trade(9 << 32, BUY, 10, 20, px, 7);
    let above = Row::of_trade(9 << 32 | 2, SELL, 10, 20, px, 7);
    // The whole tape; the page under the trade above; the page asked with the missing
    // number itself.
    let ring = |f| {
        let mut tape = Tape::default();
        tape.write(Some(below), f);
        tape.write(Row::of_cover(1, 2, 7, 5, 0, number, f), f);
        tape.write(Some(above), f);
        (
            tape.page(None, None, f),
            tape.page(Some(1), Some(above.seq), f),
            tape.page(Some(1), Some(number), f),
        )
    };
    assert_eq!(
        ring(Faults::NONE),
        (vec![above, below], vec![below], vec![below])
    );

    // Seen red: the row is made anyway, at a price of 0, and the pages answer it.
    let f = Faults::one(Fault::TpCoverZeroRowKept);
    let zero = |side, base, quote| Row {
        seq: number,
        side,
        base,
        quote,
        px: Px { m: 0, x: 0 },
        time: 7,
        cover: true,
    };
    assert_eq!(
        made(f),
        [
            Some(zero(SELL, 0, 5)),
            Some(zero(SELL, 5, 0)),
            Some(zero(BUY, 5, 0)),
            Some(zero(BUY, 0, 5))
        ]
    );
    assert_eq!(
        ring(f),
        (
            vec![above, zero(SELL, 0, 5), below],
            vec![zero(SELL, 0, 5)],
            vec![below]
        )
    );
    // The page's edge where the number between two rows has none, seen red by the two
    // faults of `before`: the trade above repeated; the trade below passed over.
    assert_eq!(
        ring(Faults::one(Fault::TpBeforeInclusive)),
        (vec![above, below], vec![above], vec![below])
    );
    assert_eq!(
        ring(Faults::one(Fault::TpBeforeSkipsOne)),
        (vec![above, below], vec![], vec![])
    );
}
