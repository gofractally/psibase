//! Stage 2's scripts (vectors-2.md): the conformance families of the
//! sub-stages built, 2b and 2f, and of rules 19, 20 and 21. INPUTS ONLY, as
//! scenarios.rs: every `expect` and `final` is written by the model; the
//! pinned and hand-computed figures are held by tests/hand2.rs.
//!
//! Every vector here states `config.open`: that makes it a stage 2 vector
//! (vector2.rs). The usual market is stage 1's: 1,000,000,000 base and
//! 100,000,000,000 quote (price 100), fee 1,000 ppm, created by alice at
//! time 1000. The queue's market has 100,000,000 shares, the size of
//! actions-2.md's pin of rule 18s.
//!
//! 20 Dec: the scripts of the old stage 2 margin left with it (readable at
//! 46ddd102b8).

use crate::params::MarginParams;
use crate::scenarios::*;
use crate::vector2::params_json;
use serde_json::{json, Value};

const BAND: u32 = 2;
const QUEUE: u32 = 32;

fn s2(name: &str, rules: &[&str], note: &str, open: u32) -> V {
    let mut v = vec(name, rules, note);
    v.v["config"]["open"] = json!(open);
    v
}

impl V {
    /// The next step is `secs` after the last one.
    fn wait(mut self, secs: u32) -> V {
        self.clock = self.clock - 1 + secs;
        self
    }
    /// The next step is in the block of the last one.
    fn same(mut self) -> V {
        self.clock -= 1;
        self
    }
    /// `config.params`: the defaults new markets start with.
    fn defaults(mut self, fields: &[(&str, u64)]) -> V {
        // Added to what an earlier call set (`wide` after a script's own fields).
        let mut o = match self.v["config"].get("params") {
            Some(Value::Object(o)) => o.clone(),
            _ => serde_json::Map::new(),
        };
        for (name, v) in fields {
            o.insert((*name).into(), json!(v));
        }
        self.v["config"]["params"] = Value::Object(o);
        self
    }
    /// The queue's market: 100,000,000 shares, all alice's.
    fn queue_market(self) -> V {
        self.people()
            .step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1000))
    }
    /// The model after the steps so far (no fault, no invariant checked):
    /// for a script that needs a figure the model alone knows (what a read
    /// answers).
    fn model(&self) -> crate::Model {
        let mut m =
            crate::vector::setup(&self.v).unwrap_or_else(|t| panic!("{}: {t}", self.v["name"]));
        let (mut block, mut block_time) = (0u32, None);
        for step in self.v["steps"].as_array().expect("steps") {
            let time = step["time"].as_u64().expect("time") as u32;
            if block_time != Some(time) {
                block += 1;
                block_time = Some(time);
            }
            m.at_block(block);
            let act =
                crate::vector::action(step["action"].as_str().expect("action"), &step["args"])
                    .expect("an action");
            if let Ok((next, _)) = m.step(time, step["sender"].as_str().expect("sender"), &act) {
                m = next;
            }
        }
        m
    }
    /// The script goes on with steps that need what was found, ALL IN THE
    /// BLOCK the question was asked for (a second later the average has
    /// moved and the line with it).
    fn then(self, f: impl FnOnce(&V) -> Vec<(&'static str, Step)>) -> V {
        let steps = f(&self);
        let mut v = steps
            .into_iter()
            .fold(self, |v, (who, s)| v.step(who, s).same());
        v.clock += 1;
        v
    }
}

fn claim_exit(market: u32) -> Step {
    ("claimExit", json!({ "market": market }))
}
fn cancel_exit(market: u32) -> Step {
    ("cancelExit", json!({ "market": market }))
}
fn poke(market: u32) -> Step {
    ("poke", json!({ "market": market }))
}
fn set_open(bits: u32) -> Step {
    ("setOpen", json!({ "bits": bits }))
}
/// `setParams` with the defaults of actions-2.md P and these fields changed.
fn set_params(market: u32, fields: &[(&str, u64)]) -> Step {
    let mut p = MarginParams::default();
    for (name, v) in fields {
        assert!(p.set(name, *v), "no field {name}");
    }
    (
        "setParams",
        json!({ "market": market, "params": params_json(&p) }),
    )
}

pub fn all() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.extend(bits_and_params());
    out.extend(clock_and_band());
    out.extend(queue());
    out.extend(across());
    out.extend(proportion_entries());
    out.extend(margins());
    out.extend(rates());
    out.extend(covers());
    out.extend(collecting());
    out.extend(cover_limit());
    out.extend(plays());
    out.extend(surcharge());
    out.extend(grid());
    out.extend(found_by_the_service());
    out
}

// ----- margin, part 2 (CONTRACT-NOTES.md, 20 Dec: the declared shapes and their amendment) ----

/// MARGIN, BAND and QUEUE.
const M: u32 = 35;

fn mv(action: &'static str, token: u32, amount: u64) -> Step {
    (
        action,
        json!({ "market": 1, "token": token, "amount": amount.to_string() }),
    )
}
fn sell_m(amount: u64) -> Step {
    take_as(1, 1, SELL, amount, ANY_SELL, 0)
}
fn buy_m(amount: u64) -> Step {
    take_as(1, 1, BUY, amount, ANY_BUY, 0)
}

/// A whole-unit token against one of 8 decimals, `price` quote units a base
/// unit, a million base units in the pool: both sides borrow 1% of it.
fn far(name: &str, price: u64, note: &str) -> (String, Value) {
    let atom = price * 100_000_000;
    s2(name, &["MG4"], note, M)
        .token(1, 0)
        .token(2, 8)
        .fund("alice", 1, 1_000_000)
        .fund("alice", 2, 1_000_000 * atom)
        .fund("bob", 2, 10_000 * atom)
        .fund("carol", 1, 10_000)
        .step("alice", create(1, 2, 1_000_000, 1_000_000 * atom, 1000))
        .step("bob", mv("toMargin", 2, 5_000 * atom))
        .step("bob", sell_m(10_000))
        .wait(600)
        .step("carol", mv("toMargin", 1, 4_000))
        .step("carol", buy_m(10_000))
        .done()
}

// ----- the cover streams -----------------------------------------------------------
//
// ONE DEFINITION, TWO READERS. The judge (`judge/judge.rs`) runs each stream through this
// model and the tested model side by side and compares them after every step; `ex-vec gen`
// writes each stream as the vector `cover-stream-<name>`. The judge also holds that this
// model driven by a vector's own steps ends where its run of the stream left it.

/// One step of a stream. People are numbers into `STREAM_PEOPLE`; a token is 0 (base) or
/// 1 (quote).
#[derive(Clone, Copy, Debug)]
pub enum StreamOp {
    /// Seconds pass with no action.
    Wait(u32),
    Poke(usize),
    /// Who, the token, atoms: spot row to margin row.
    Put(usize, usize, u64),
    /// Margin row to spot row.
    Out(usize, usize, u64),
    /// A margin take: who, base atoms.
    Buy(usize, u64),
    Sell(usize, u64),
    /// A plain take: who, a purchase, base atoms.
    Take(usize, bool, u64),
    /// A resting ask of no margin: who, the price's `m` (quote a base times 4), base atoms.
    Ask(usize, u64, u64),
    /// A resting bid of no margin: who, the price's `m`, base atoms.
    Bid(usize, u64, u64),
    /// The least cover, atoms (`coverMin`; the tested model's `min_order`).
    LeastCover(u32),
    /// The maintenance margin, parts per million, by `setParams`, which covers first what
    /// it makes due (in the tested model the figure is set and a poke follows).
    Line(u32),
}

pub const STREAM_PEOPLE: [&str; 5] = ["lp", "maker", "taker", "lender", "other"];
/// What each person holds of each token as a stream begins.
pub const STREAM_RICH: u64 = 1 << 38;
/// The pool as a stream begins, base and quote, at a fee of 0.1%.
pub const STREAM_POOL: (u64, u64) = (1_000_000_000, 150_000_000_000);
pub const STREAM_MONTH: u32 = 30 * 86_400;

/// The world a stream runs in: the decimals of base and quote, the pool (atoms), what each
/// person holds of each token, and `openMarginPpm` as it is set when the stream begins
/// (none: the default stands, a loan opens at 1.25), and the second the market is made
/// at.
///
/// THE SECOND MATTERS for the deviation alone: its samples stand on whole multiples of
/// `clock::SAMPLE` of chain time, and the tested model's market is always made at one (its
/// clock begins at 0). A market made between two samples begins its running sum as the
/// ruling of 20 Dec has it (`clock::Deviation::at`), which the tested model has no case
/// of: the two then hold different variances from the first price change on, and the bands
/// differ as soon as the deviation leaves its floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamWorld {
    pub precisions: (u8, u8),
    pub pool: (u64, u64),
    pub rich: u64,
    pub open_margin: Option<u32>,
    pub start: u32,
}
/// The cover and no chase streams' world: the opening margin at the line's own figure, so
/// that a loan can stand near its line. Made at second 300, a whole sample, as the plays'
/// world is: the judge compares the deviation's stored figures in these streams too.
pub const COVER_WORLD: StreamWorld = StreamWorld {
    precisions: (4, 4),
    pool: STREAM_POOL,
    rich: STREAM_RICH,
    open_margin: Some(1_000_000),
    start: 300,
};
/// THE PLAYS' WORLD: token 1 stands for BTC (8 decimals), token 2 for USD (4); 1,000 BTC
/// and 54,000,000 USD in the pool (a price of 54,000) at a fee of 0.1%; every parameter at
/// its default. Made at second 300, a whole sample: the plays move the price by whole
/// percents, the deviation leaves its floor, and the judge compares its three figures too.
pub const PLAY_WORLD: StreamWorld = StreamWorld {
    precisions: (8, 4),
    pool: (1_000 * BTC, 54_000_000 * USD),
    rich: 1 << 41,
    open_margin: None,
    start: 300,
};
/// One BTC and one USD of the plays' world, atoms.
pub const BTC: u64 = 100_000_000;
pub const USD: u64 = 10_000;
const MAKER: usize = 1;
const TAKER: usize = 2;
const LENDER: usize = 3;
const OTHER: usize = 4;

/// The price moves a fifth of a percent a block and the average follows before the next
/// (a larger step would meet the surcharge, which the judge's comparison of a take does
/// not read).
fn drift(stream: &mut Vec<StreamOp>, buy: bool, blocks: usize) {
    for _ in 0..blocks {
        stream.extend([
            StreamOp::Take(OTHER, buy, 1_000_000),
            StreamOp::Wait(3_000),
            StreamOp::Poke(MAKER),
        ]);
    }
}

/// The streams: name, what it shows, the steps.
pub fn cover_streams() -> Vec<(&'static str, &'static str, Vec<StreamOp>)> {
    use StreamOp::*;
    let short = [Put(TAKER, 1, 6_000_000), Sell(TAKER, 500_000)];
    let long = [Put(MAKER, 0, 40_500), Buy(MAKER, 500_000)];
    let mut rising = short.to_vec();
    drift(&mut rising, true, 24);
    let mut falling = vec![Put(TAKER, 0, 40_500), Buy(TAKER, 500_000)];
    drift(&mut falling, false, 24);
    let mut interest = short.to_vec();
    for _ in 0..18 {
        interest.extend([Wait(STREAM_MONTH), Poke(MAKER)]);
    }
    let mut loan = short.to_vec();
    drift(&mut loan, true, 16);
    loan.extend([
        Take(OTHER, true, 1_000_000),
        Wait(3_000),
        Take(OTHER, true, 1_000_000),
        Wait(3_000),
        Poke(OTHER),
        Put(MAKER, 1, 30_000_000),
        Sell(MAKER, 1_000_000),
    ]);
    let mut crossing = vec![short[0], LeastCover(4_000_000_000), short[1]];
    crossing.extend(long);
    crossing.push(Line(100_000));
    let mut orders = short.to_vec();
    orders.push(Ask(LENDER, 608, 5_000_000));
    drift(&mut orders, true, 9);
    let mut quiet = short.to_vec();
    quiet.extend(long);
    quiet.extend([Wait(2 * 365 * 86_400), Poke(OTHER)]);
    let groups = vec![
        short[0],
        LeastCover(4_000_000_000),
        short[1],
        Put(LENDER, 1, 6_000_000),
        Sell(LENDER, 500_000),
        Wait(3_000),
        Poke(MAKER),
        Put(OTHER, 1, 4_300_000),
        Sell(OTHER, 300_000),
        Wait(3_000),
        Poke(MAKER),
        Line(100_000),
    ];
    // (The tested model's least cover is its least order too: the ask is placed first.)
    let mut whole_ask = vec![
        Put(TAKER, 1, 7_000_000),
        Ask(LENDER, 608, 1_200_000),
        LeastCover(4_000_000_000),
        short[1],
    ];
    drift(&mut whole_ask, true, 8);
    whole_ask.push(Line(100_000));
    let mut bid = vec![Put(TAKER, 0, 47_000), Buy(TAKER, 500_000)];
    bid.push(Bid(LENDER, 592, 8_000_000));
    drift(&mut bid, false, 8);
    bid.push(Line(100_000));
    vec![
        ("rising", "Base is owed and the price rises a fifth of a percent a block. The one group comes to its line by the average's move and is covered IN PART, block after block, each cover made inside the gap at its first second, for the least that brings the group back; the last ones are raised to the least cover (10,000 atoms and the rounding).", rising),
        ("falling", "Quote is owed and the price falls a fifth of a percent a block: the same of the other token.", falling),
        ("interest", "No price move. Base is owed, somebody pokes once a month, and the rate falls month by month; after about a year interest alone brings the group to its line INSIDE a gap, and the cover is made at that second (event 13's `time`), not at the gap's start or end.", interest),
        ("loan", "A cover in the same action as a plain take (no poke before it), and a cover made BEFORE another person's loan that would have brought the group, left at its line, past it (cause 2; her answer says `covers`).", loan),
        ("crossing", "WHOLE COVERS OF BOTH TOKENS IN ONE ACTION, WITH THE CROSSING. The least cover is set above both debts, so neither can be covered in part (at the default only groups owing 10,000 atoms or less are covered whole). One owes base, one owes quote. The maintenance margin is raised: both are past their lines at once and are covered first, whole: the quote owed is paid by the other's collateral at the pool's price before them and bought from nobody, with no fee; the rest of the base owed is bought from the pool; each row keeps what its cover and charge left.", crossing),
        ("orders", "A COVER THAT BUYS FROM A RESTING ORDER. Base is owed and the price rises into an ask at 152: the take that reaches it leaves the pool at the ask's price, and the cover that falls due next buys from the ask and nothing from the pool (`fromPool` 0). The maker claims after every action and is paid what the cover bought from him.", orders),
        ("groups", "A WHOLE COVER OF SEVERAL GROUPS AND SEVERAL MEMBERS OF ONE TOKEN. Three owe base: two on one step, one on another. The least cover is set above all they owe, and the maintenance margin is raised: both groups are covered whole, first, by ONE purchase from the pool. Each group pays its share of what was sold by what it owed, each member what his units are of his group, and each row keeps its share of what its group has left.", groups),
        ("whole-ask", "A WHOLE COVER THAT BUYS FROM A RESTING ORDER. As `orders`, with the least cover above the debt: the cover that falls due is of the whole position, and buys from the ask.", whole_ask),
        ("bid", "A COVER OF QUOTE OWED THAT BUYS FROM A RESTING BID. Quote is owed and the price falls into a bid at 148: the cover sells the group's base to the bid, and the bid's maker claims the base.", bid),
        ("quiet", "A QUIET MARKET. One owes base, one owes quote, and for two years nobody trades or pokes. The first action after it makes every cover of the gap: each group at the second interest brought it to its line (three events 13 with cause 0 and their own `time`), each for the least that holds to the gap's end, with interest running at the rate that stood when the gap began.", quiet),
    ]
}

/// THE STREAM OF A FORCED COVER AND THE LEVEL LIMIT (settled 25 Dec), in the cover streams'
/// world. Base is owed, 1,000,000 atoms. An ask of 480,000 rests at 152; the price rises
/// into it, a fifth of a percent a block, and the take that reaches it leaves 80,732 of it.
/// A second ask, of 50,000, is placed a quarter further, at 152.25. Then the least cover is
/// set above the debt and the line is raised: the position is covered WHOLE, by one
/// purchase that passes both asks.
///
/// TWO READERS: the judge runs it through this model and the tested model (at the 32
/// levels a market is made with the two agree at every step; with ONE level a purchase
/// this model parts from the tested one at the cover: its finding
/// `a_covers_level_limit_is_this_models_alone`); `ex-vec gen` writes it as
/// `cover-limit-rest-from-pool`, with the configuration at one level.
pub fn cover_limit_stream() -> Vec<StreamOp> {
    use StreamOp::*;
    let mut stream = vec![
        Put(TAKER, 1, 14_000_000),
        Ask(LENDER, 608, 480_000),
        Sell(TAKER, 1_000_000),
    ];
    drift(&mut stream, true, 8);
    // (The tested model's least cover is its least order too: the asks are placed first.)
    stream.extend([
        Ask(LENDER, 609, 50_000),
        LeastCover(4_000_000_000),
        Line(100_000),
    ]);
    stream
}

/// A FORCED COVER AND THE LEVEL LIMIT (settled 25 Dec). One file,
/// `cover-limit-rest-from-pool`: the stream above with the configuration at ONE level
/// (`max_levels` 1), which is a take's top and a cover's purchase's alike.
fn cover_limit() -> Vec<(String, Value)> {
    let note = "A FORCED COVER AND THE LEVEL LIMIT (settled 25 Dec). A cover's purchase buys from at most `max_levels` levels of resting orders, the top of an ordinary order's take; what is then still to buy comes from the pool alone, at the pool's price, and the orders further on stay resting. THE CONFIGURATION IS AT ONE LEVEL. Taker owes 1,000,000 base. Lender's ask of 480,000 rests at 152; the price rises into it a fifth of a percent a block, and the take that reaches it leaves 80,732 of it. Lender places a second ask, 50,000 at 152.25. The least cover is set above the debt and the maintenance margin is raised: taker is covered WHOLE. The purchase buys the 80,732 of the first ask, its one level, and ALL THE REST FROM THE POOL (`fromPool` of event 13), past 152.25: the second ask is not bought from and rests whole (lender's claim of it: `nothing done`). (Planted: the purchase buys from the second ask too, as it did with no limit; the purchase ends at the limit, and the cover is not supplied.) The opening margin is set to the line's own figure so that a loan can stand near its line.";
    let (v, fields) = stream_head(
        &COVER_WORLD,
        "cover-limit-rest-from-pool",
        &["CV2", "CV4"],
        note,
    );
    vec![stream_steps(v.max_levels(1), fields, &cover_limit_stream())]
}

/// THE NO CHASE STREAMS: name, what it shows, the steps. `ex-vec gen` writes each as
/// `chase-<name>`; the judge runs them through both models with the one window (600 s).
/// The rule names: NC1, the row a cover writes (the pool's price before it, or the price
/// still standing where that is further; the price after it; when). NC2, what a trade back
/// pays while the row stands: the no chase bands, or the surcharge's where it is the greater.
pub fn chase_streams() -> Vec<(&'static str, &'static str, Vec<StreamOp>)> {
    use StreamOp::*;
    let mut again = vec![Put(TAKER, 1, 6_000_000), Sell(TAKER, 500_000)];
    // (A poke before each later raise: the block's clock step is made with the margin as
    // it stood, in both models; the tested model has no action that sets the margin, the
    // judge sets its figure and pokes.)
    again.extend([
        Line(100_000),
        Wait(300),
        Poke(MAKER),
        Line(150_000),
        Line(55_000),
        Take(OTHER, true, 1_000_000),
        Wait(600),
        Poke(MAKER),
        Line(200_000),
        Line(55_000),
        Wait(600),
        Poke(MAKER),
    ]);
    // The short, the cover that buys base from the pool (181,584 atoms), the margin back.
    let covered = [
        Put(TAKER, 1, 6_000_000),
        Sell(TAKER, 500_000),
        Line(100_000),
        Line(55_000),
    ];
    let mut inside = covered.to_vec();
    inside.extend([
        Take(OTHER, false, 50_000),
        Wait(300),
        Take(OTHER, false, 50_000),
    ]);
    let mut after = covered.to_vec();
    after.extend([
        Take(OTHER, true, 1_000_000),
        Wait(599),
        Take(OTHER, false, 50_000),
        Wait(1),
        Take(OTHER, false, 50_000),
    ]);
    // A larger short, as far as the fee alone goes; its cover buys some 436,000 base and the
    // average goes with it: the surcharge's bands begin inside the no chase bands.
    let far = vec![
        Put(TAKER, 1, 14_400_000),
        Sell(TAKER, 1_200_000),
        Line(100_000),
        Line(55_000),
        Take(OTHER, false, 4_000_000),
    ];
    vec![
        ("again", "THE CHASE ROW, WRITTEN AGAIN. Base is owed, and the maintenance margin is raised three times; each raise covers the one group in part first, and each cover buys base from the pool. (1) The first cover writes the row of base (event 7): `top` the pool's price before it, `low` its price after it (both as the clock's log), `since` the second. (2) 300 s later, half the window, the second cover: its `top` is not the pool's price before it but the price STILL STANDING from the first row, half way down the straight line from the first `top` to the first `low`, which is further from the pool's. (3) The margin is set back, a purchase lifts the pool's price (it hands the pool quote: no trade back), and exactly 600 s after the second cover the third is made: the second row has just ended and says nothing, so `top` is the pool's price before this cover. (4) The margin is set back and 600 s pass: the file's last read answers the third row, ended.", again),
        ("back-inside", "A TRADE BACK INSIDE THE WINDOW. Base is owed; the maintenance margin is raised and the cover buys base from the pool, then the margin is set back. In the same second another sells 50,000 base: his sale hands the pool the token the cover bought, and is paid the price before the cover, not the pool's: over the market's fee it pays the no chase charge, band by band (sixteen bands between the pool's reserve as the sale begins and the reserve at the price still standing), and the charge is booked as the surcharge. Half the window later the same sale pays less: the price still standing is half way down the line.", inside),
        ("back-after", "A TRADE BACK JUST BEFORE THE WINDOW'S END AND AT IT. As `back-inside`, but a purchase first lifts the pool's price (it hands the pool quote: no charge). 599 s after the cover a sale of 50,000 base still pays the charge, down to the price that stands one second before the end; one second later, at the window's end, the same sale pays the market's fee alone.", after),
        ("back-far", "A TRADE BACK PAST THE PRICE BEFORE THE COVER, WHERE THE SURCHARGE'S BANDS CROSS THE NO CHASE BANDS. A short of 1,200,000 base takes the pool's price as far from the average as the fee alone goes; its cover buys base back, and the average goes with the cover's purchase, so the surcharge's own bands (part 1) begin INSIDE the no chase bands. A sale of 4,000,000 base then pays, at every reserve, the greater of the two: the no chase band where the cover's price is the further, the surcharge's band from where it overtakes, and the surcharge's alone past the price before the cover.", far),
    ]
}

/// A stream as a vector's steps, in the world the judge runs it in: the five people with
/// `STREAM_RICH` of each token, the pool of `STREAM_POOL`, every part open, the opening
/// margin at the line's own figure (so that a position can stand near its line), all at
/// the world's first second. Steps with no wait between them are one block.
fn stream_vector(name: &str, note: &str, stream: &[StreamOp]) -> (String, Value) {
    let rules: &[&str] = if ["crossing", "groups", "whole-ask"].contains(&name) {
        &["CV1", "CV2", "CV3", "CV4"]
    } else {
        &["CV1", "CV2", "CV3"]
    };
    stream_file(
        &format!("cover-stream-{name}"),
        rules,
        "COVER",
        note,
        stream,
    )
}

/// The same for any family of streams: the file's name, its rule names, and the family's
/// word in the note.
fn stream_file(
    file: &str,
    rules: &[&str],
    family: &str,
    note: &str,
    stream: &[StreamOp],
) -> (String, Value) {
    let note = format!("{note} (ONE OF THE {family} STREAMS: the judge runs these same steps through this model and the tested model and compares them after every step; the opening margin is set to the line's own figure so that a loan can stand near its line.)");
    stream_file_in(&COVER_WORLD, file, rules, &note, stream)
}

/// A stream's file begun: the tokens, the people, the pool, the opening margin where the
/// world sets one, the first clock step; all at the world's first second. With it the
/// parameters set so far.
fn stream_head(
    world: &StreamWorld,
    file: &str,
    rules: &[&str],
    note: &str,
) -> (V, Vec<(&'static str, u64)>) {
    let mut v = s2(file, rules, note, M)
        .token(1, world.precisions.0)
        .token(2, world.precisions.1);
    v.clock = world.start;
    for who in STREAM_PEOPLE {
        v = v.fund(who, 1, world.rich).fund(who, 2, world.rich);
    }
    let mut fields = vec![];
    v = v
        .step("lp", create(1, 2, world.pool.0, world.pool.1, 1000))
        .same();
    if let Some(ppm) = world.open_margin {
        fields.push(("openMarginPpm", ppm as u64));
        v = v.step("ex", set_params(1, &fields)).same();
    }
    (v.step("lp", poke(1)).same(), fields)
}

/// A stream's step as the action a file holds: who sends it and what. None: a wait.
fn op_step(
    op: StreamOp,
    fields: &mut Vec<(&'static str, u64)>,
    orders: &mut Vec<(usize, u64)>,
) -> Option<(&'static str, Step)> {
    Some(match op {
        StreamOp::Wait(_) => return None,
        StreamOp::Poke(who) => (STREAM_PEOPLE[who], poke(1)),
        StreamOp::Put(who, token, amount) => {
            (STREAM_PEOPLE[who], mv("toMargin", [1, 2][token], amount))
        }
        StreamOp::Out(who, token, amount) => {
            (STREAM_PEOPLE[who], mv("toSpot", [1, 2][token], amount))
        }
        StreamOp::Buy(who, base) => (STREAM_PEOPLE[who], buy_m(base)),
        StreamOp::Sell(who, base) => (STREAM_PEOPLE[who], sell_m(base)),
        StreamOp::Take(who, true, base) => (STREAM_PEOPLE[who], take(1, BUY, base, ANY_BUY, 0)),
        StreamOp::Take(who, false, base) => (STREAM_PEOPLE[who], take(1, SELL, base, ANY_SELL, 0)),
        StreamOp::Ask(who, m, base) => {
            orders.push((who, orders.len() as u64 + 1));
            (STREAM_PEOPLE[who], order(1, 0, SELL, base, (m, 4), 1))
        }
        StreamOp::Bid(who, m, base) => {
            orders.push((who, orders.len() as u64 + 1));
            (STREAM_PEOPLE[who], order(1, 0, BUY, base, (m, 4), 1))
        }
        StreamOp::LeastCover(atoms) => {
            fields.push(("coverMin", atoms as u64));
            ("ex", set_params(1, fields))
        }
        StreamOp::Line(ppm) => {
            fields.push(("maintMarginPpm", ppm as u64));
            ("ex", set_params(1, fields))
        }
    })
}

/// A stream as a vector's steps in its world. Steps with no wait between them are one
/// block.
fn stream_file_in(
    world: &StreamWorld,
    file: &str,
    rules: &[&str],
    note: &str,
    stream: &[StreamOp],
) -> (String, Value) {
    let (v, fields) = stream_head(world, file, rules, note);
    stream_steps(v, fields, stream)
}

/// A stream's steps after its file's head, and the file done.
fn stream_steps(
    mut v: V,
    mut fields: Vec<(&'static str, u64)>,
    stream: &[StreamOp],
) -> (String, Value) {
    // The orders resting: their makers claim after every action, as the judge does.
    let mut orders: Vec<(usize, u64)> = vec![];
    for op in stream {
        let Some((who, step)) = op_step(*op, &mut fields, &mut orders) else {
            let StreamOp::Wait(secs) = *op else {
                unreachable!()
            };
            v.clock += secs;
            continue;
        };
        v = v.step(who, step).same();
        for (maker, number) in &orders {
            v = v.step(STREAM_PEOPLE[*maker], claim(*number)).same();
        }
    }
    v.done()
}

// ----- the plays ---------------------------------------------------------------------------
//
// THE PLAYS: what a trader meets, as streams in the plays' world (BTC and USD, every
// parameter at its default: a loan opens at 1.25). ONE DEFINITION, TWO READERS, as the cover
// streams: the judge runs each through this model and the tested model and compares them
// after every step; `ex-vec gen` writes each as `play-<name>`. The notes quote figures that
// the files hold.
//
// A play is BUILT with this model run beside it (no fault planted), because its next step
// needs a figure the model alone knows: the least of his own a loan needs, the sale that
// ends at the limit, the hour before a cover. What comes out is a plain list of steps.

/// This model as a stream's steps so far left it.
#[derive(Clone)]
struct StreamState {
    m: crate::Model,
    now: u32,
    /// The block of the last step, and its second.
    block: u32,
    at: u32,
    fields: Vec<(&'static str, u64)>,
    orders: Vec<(usize, u64)>,
}

impl StreamState {
    /// One step (not a wait), as the file's runner makes it.
    fn apply(&mut self, op: StreamOp) -> Result<crate::Outcome, String> {
        let (who, step) = op_step(op, &mut self.fields, &mut self.orders).expect("an action");
        let act = crate::vector::action(step.0, &step.1)?;
        if self.now != self.at {
            self.block += 1;
            self.at = self.now;
        }
        self.m.at_block(self.block);
        let (next, out) = self.m.step(self.now, who, &act)?;
        self.m = next;
        Ok(out)
    }
}

/// A play being written.
#[derive(Clone)]
struct Driver {
    st: StreamState,
    ops: Vec<StreamOp>,
}

impl Driver {
    fn new() -> Driver {
        let (v, fields) = stream_head(&PLAY_WORLD, "play", &[], "");
        let st = StreamState {
            m: v.model(),
            now: PLAY_WORLD.start,
            block: 1,
            at: PLAY_WORLD.start,
            fields,
            orders: vec![],
        };
        Driver { st, ops: vec![] }
    }
    fn wait(&mut self, secs: u32) {
        self.st.now += secs;
        self.ops.push(StreamOp::Wait(secs));
    }
    /// The next step of the play: it is made, and what it did is answered.
    fn op(&mut self, op: StreamOp) -> crate::Outcome {
        let out = self.st.apply(op).unwrap_or_else(|e| {
            panic!("a play's step {} ({op:?}) is refused: {e}", self.ops.len())
        });
        self.ops.push(op);
        out
    }
    /// What these steps (waits among them) would do from now: the state they leave and
    /// what the last one did. Nothing is kept.
    fn peek(&self, ops: &[StreamOp]) -> Result<(StreamState, crate::Outcome), String> {
        let mut st = self.st.clone();
        let mut last = None;
        for op in ops {
            if let StreamOp::Wait(secs) = *op {
                st.now += secs;
            } else {
                last = Some(st.apply(*op)?);
            }
        }
        Ok((st, last.expect("a step")))
    }
    fn step_of(&self, who: usize) -> Option<i32> {
        let key = (STREAM_PEOPLE[who].to_string(), 1);
        self.st.m.s2.margin.positions.get(&key).map(|p| p.step)
    }
    /// What `who` owes now, in units (the read `position`): 0 where nothing is owed.
    fn units_of(&self, who: usize) -> u128 {
        units_now(&self.st.m, who)
    }
    /// All the USD owed, atoms; and the rate it bears.
    fn usd_owed(&self) -> u64 {
        let debts = &self.st.m.s2.margin.debts;
        debts.get(&(1, 2)).map_or(0, |d| (d.sd >> 32) as u64)
    }
    fn usd_rate(&self) -> u128 {
        self.st.m.s2.margin.debts[&(1, 2)].rate
    }
}

/// The forced covers an action made.
fn covers_made(out: &crate::Outcome) -> usize {
    let made = |e: &&crate::stage2::Event2| {
        matches!(
            e,
            crate::stage2::Event2::Cover(crate::cover::CoverEvent::CoverMade { .. })
        )
    };
    out.more.events.iter().filter(made).count()
}

/// What `who` owes in market 1, in units, as the read `position` answers it: a cover
/// writes the group's record and no position, and sends the account nothing until it is
/// handed over.
fn units_now(m: &crate::Model, who: usize) -> u128 {
    m.position(STREAM_PEOPLE[who], 1).map_or(0, |n| n.units)
}

/// Whether an action's covers took of `who`'s position: the action made a cover, and
/// `who` owes fewer units after it than the `before` it owed.
fn covered(out: &crate::Outcome, before: u128, after: u128) -> usize {
    (covers_made(out) > 0 && after < before) as usize
}

/// The least USD of his own, in multiples of `by` atoms, with which `who`'s margin take is
/// accepted now; and what the take then borrows. None: no sum up to 16,384 times `by` is
/// enough.
fn least_own(d: &Driver, who: usize, take: StreamOp, by: u64) -> Option<(u64, u64)> {
    let with = |n: u64| {
        let done = if n == 0 {
            d.peek(&[take])
        } else {
            d.peek(&[StreamOp::Put(who, 1, n * by), take])
        };
        done.ok()
            .map(|(_, out)| out.more.lent.map_or(0, |l| l.borrowed))
    };
    const MOST: u64 = 1 << 14;
    with(MOST)?;
    let (mut lo, mut hi) = (0, MOST);
    if with(0).is_some() {
        hi = 0;
    }
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if with(mid).is_some() {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some((hi * by, with(hi)?))
}

/// The largest plain take of base (a purchase, or a sale) that the limit lets through whole
/// now. 0: there is no room.
fn to_the_limit(d: &Driver, who: usize, buy: bool) -> u64 {
    let whole = |a: u64| {
        d.peek(&[StreamOp::Take(who, buy, a)])
            .is_ok_and(|(_, out)| out.more.take.as_ref().map_or(true, |t| t.stopped == 0))
    };
    let (mut lo, mut hi) = (0, d.st.m.markets[&1].x);
    if whole(hi) {
        return hi;
    }
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if whole(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Hour after hour the other one sells 5 BTC (or buys them): about 1% in the price each
/// time. Until so many covers were made.
fn hourly(d: &mut Driver, buy: bool, covers: usize) {
    let mut made = 0;
    for _ in 0..80 {
        if made >= covers {
            return;
        }
        d.wait(3_600);
        made += covers_made(&d.op(StreamOp::Take(OTHER, buy, 5 * BTC)));
    }
    panic!("a play: {made} covers in 80 hours, {covers} looked for");
}

/// (a) ONE LONG WITH A LOAN. She buys 0.1 BTC and borrows exactly 4,000 USD of what it
/// costs; then the price falls about 1% an hour until six covers were made.
fn play_long() -> Vec<StreamOp> {
    use StreamOp::*;
    let mut d = Driver::new();
    let base = BTC / 10;
    let (_, out) = d.peek(&[Take(OTHER, true, base)]).expect("a purchase");
    let crate::model::Answer::Take(r) = out.result else {
        panic!("a take's answer")
    };
    d.op(Put(TAKER, 1, r.quote + r.fee - 4_000 * USD));
    let out = d.op(Buy(TAKER, base));
    assert_eq!(
        out.more.lent.map(|l| l.borrowed),
        Some(4_000 * USD),
        "she owes 4,000 USD"
    );
    hourly(&mut d, false, 6);
    d.ops
}

/// (a) THE SAME BORROWER SHORT. She sells 0.1 BTC that she borrows, with the least USD of
/// her own (in hundreds) beside what the sale brings; then the price rises about 1% an hour
/// until six covers were made.
fn play_short() -> Vec<StreamOp> {
    use StreamOp::*;
    let mut d = Driver::new();
    let sell = Sell(TAKER, BTC / 10);
    let (own, _) = least_own(&d, TAKER, sell, 100 * USD).expect("a short opens");
    d.op(Put(TAKER, 1, own));
    d.op(sell);
    hourly(&mut d, true, 6);
    d.ops
}

/// One opens a long: `base` BTC bought with the least USD of his own, in multiples of
/// `by`, with which the loan opens. None: no loan of that size is accepted (the debt
/// limit). What he put in.
fn open_long(d: &mut Driver, who: usize, base: u64, by: u64) -> Option<u64> {
    let buy = StreamOp::Buy(who, base);
    let (own, _) = least_own(d, who, buy, by)?;
    if own > 0 {
        d.op(StreamOp::Put(who, 1, own));
    }
    d.op(buy);
    Some(own)
}

/// What a BTC bought on a loan at 1.25 borrows, about: four fifths of 54,000 USD.
const A_BTC_BORROWS: u64 = 43_200 * USD;

/// One round of a loan: `he` buys `size` BTC with `own` USD more of his own, and the other
/// one sells the same BTC in the same second, so that the price stands where it stood.
fn round(d: &mut Driver, he: usize, size: u64, own: u64) {
    if own > 0 {
        d.op(StreamOp::Put(he, 1, own));
    }
    d.op(StreamOp::Buy(he, size));
    d.op(StreamOp::Take(OTHER, false, size));
}

/// LOANS IN ROUNDS, the borrowers in turn, each round of at most 15 BTC with the least of
/// his own (in hundreds of USD), until `target` USD are owed in all.
fn lend_out(d: &mut Driver, who: &[usize], target: u64) {
    for n in 0..100 {
        let left = target.saturating_sub(d.usd_owed());
        let size = (15 * BTC).min((left as u128 * BTC as u128 / A_BTC_BORROWS as u128) as u64);
        if size < BTC / 100 {
            return;
        }
        let he = who[n % who.len()];
        let (own, _) = least_own(d, he, StreamOp::Buy(he, size), 100 * USD).expect("a round");
        round(d, he, size, own);
    }
    panic!("a play: the loans do not end");
}

/// LOANS TO THE DEBT LIMIT (half the pool's USD), three borrowers. The more is owed in
/// all, the more of his own a loan needs, and a step holds only so much debt: so each puts
/// in BTC of his own first (`own`, a fifth more, a fifth more again: a step each), and then
/// they buy 20 BTC a round in turn, all of it on loans, until under 58,000 USD are left
/// to the limit. None: a round is refused.
fn lent_to_the_limit(d: &Driver, who: &[usize; 3], own: u64) -> Option<Driver> {
    let mut d = d.clone();
    for (he, part) in who.iter().zip([100, 120, 144]) {
        d.op(StreamOp::Put(*he, 0, own / 100 * part));
    }
    let limit = PLAY_WORLD.pool.1 / 2;
    for n in 0..60 {
        let left = limit.saturating_sub(d.usd_owed());
        let size = (20 * BTC).min((left as u128 * BTC as u128 / (58_000 * USD) as u128) as u64);
        if size < BTC {
            return Some(d);
        }
        let buy = StreamOp::Buy(who[n % 3], size);
        d.peek(&[buy]).ok()?;
        d.op(buy);
        d.op(StreamOp::Take(OTHER, false, size));
    }
    None
}

/// The same with the least BTC of their own, in tens, with which no round is refused.
fn lend_to_the_limit(d: &mut Driver, who: &[usize; 3]) {
    let with = |tens: u64| lent_to_the_limit(d, who, tens * 10 * BTC);
    let (mut lo, mut hi) = (0, 600);
    assert!(
        with(hi).is_some(),
        "a play: 6,000 BTC of his own are not enough"
    );
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if with(mid).is_some() {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    *d = with(hi).expect("found");
}

/// The price falls about 1% an hour (the other one sells a two-hundredth of the pool's BTC:
/// 5 BTC at first) for as long as nothing would fall due in the hour after: when this
/// returns no cover is due, and the next such fall would bring one.
fn fall_to_the_point(d: &mut Driver) {
    use StreamOp::*;
    for _ in 0..300 {
        let fall = Take(OTHER, false, d.st.m.markets[&1].x / 200);
        let (_, out) = d
            .peek(&[Wait(3_600), fall, Wait(3_600), Poke(OTHER)])
            .expect("two hours on");
        if covers_made(&out) > 0 {
            return;
        }
        d.wait(3_600);
        assert_eq!(
            covers_made(&d.op(fall)),
            0,
            "a play: a cover before the point"
        );
    }
    panic!("a play: no cover in 300 hours of falling");
}

/// (b) THREE BORROWERS. Ann buys 0.2 BTC and Bea 0.1, each with the least of her own with
/// which the loan opens: the same safety margin. Cyd buys 0.2 BTC with about 6% more of
/// his own than Ann. Then the price falls about 1% an hour until Cyd was covered twice.
fn play_three() -> Vec<StreamOp> {
    use StreamOp::*;
    let mut d = Driver::new();
    let ann = open_long(&mut d, TAKER, BTC / 5, 100 * USD).expect("ann's loan");
    open_long(&mut d, MAKER, BTC / 10, 50 * USD).expect("bea's loan");
    assert_eq!(d.step_of(MAKER), d.step_of(TAKER), "the same safety margin");
    d.op(Put(LENDER, 1, ann * 106 / 100));
    d.op(Buy(LENDER, BTC / 5));
    assert_ne!(d.step_of(LENDER), d.step_of(TAKER), "truly safer");
    let mut his = 0;
    for _ in 0..80 {
        if his >= 2 {
            return d.ops;
        }
        d.wait(3_600);
        let before = d.units_of(LENDER);
        let out = d.op(Take(OTHER, false, 5 * BTC));
        his += covered(&out, before, d.units_of(LENDER));
    }
    panic!("a play: cyd is covered {his} times in 80 hours");
}

/// (c) THE LARGE FORCED SALE, up to the fall: three borrowers owe `target` USD in all, each
/// at the least of his own, on one step (None: they owe all the debt limit allows, a step
/// each); the price falls about 1% an hour to just above the first point;
/// then, in ONE block, the largest sale the speed limit lets through whole.
fn sale_head(target: Option<u64>) -> Driver {
    let mut d = Driver::new();
    match target {
        Some(target) => {
            lend_out(&mut d, &[TAKER, MAKER, LENDER], target);
            let steps = [TAKER, MAKER, LENDER].map(|w| d.step_of(w));
            assert!(
                steps[0] == steps[1] && steps[1] == steps[2],
                "one step: {steps:?}"
            );
        }
        None => lend_to_the_limit(&mut d, &[TAKER, MAKER, LENDER]),
    }
    fall_to_the_point(&mut d);
    d.wait(3_600);
    let most = to_the_limit(&d, OTHER, false);
    let out = d.op(StreamOp::Take(OTHER, false, most));
    assert_eq!(covers_made(&out), 0, "a play: a cover before the fall");
    d
}

/// (c) After the fall NOBODY ACTS FOR A DAY; then one clock step, and another an hour
/// later. Or, beside it, somebody steps the clock EVERY HOUR of those twenty-five.
fn play_sale(target: Option<u64>, hourly: bool) -> Vec<StreamOp> {
    use StreamOp::*;
    let mut d = sale_head(target);
    if hourly {
        for _ in 0..25 {
            d.wait(3_600);
            d.op(Poke(OTHER));
        }
    } else {
        d.wait(86_400);
        let out = d.op(Poke(OTHER));
        assert!(covers_made(&out) > 0, "a play: the day's first step covers");
        d.wait(3_600);
        d.op(Poke(OTHER));
    }
    d.ops
}

/// (d) INTEREST ALONE AT THE TOP RATE, the price standing still. One with 2,000 BTC of his
/// own borrows 40% of the pool's USD (he buys 20 BTC twenty times, the other one selling
/// them back): the lent part is far above the rate's target, and with a clock step a day
/// the rate climbs to its top. Then Ann buys 0.1 BTC with the least of her own, to the
/// dollar. A clock step a day while nothing of hers falls due the day after, then one an
/// hour: the first cover, and three hours more.
fn play_interest() -> Vec<StreamOp> {
    use StreamOp::*;
    let mut d = Driver::new();
    d.op(Put(LENDER, 0, 2_000 * BTC));
    for _ in 0..15 {
        d.op(Buy(LENDER, 20 * BTC));
        d.op(Take(OTHER, false, 20 * BTC));
    }
    let top = crate::margin::per_year(crate::margin::PositionParams::default().rate_ceiling_ppm);
    for day in 0.. {
        if d.usd_rate() >= top {
            break;
        }
        assert!(day < 60, "a play: the rate is not at its top in 60 days");
        d.wait(86_400);
        d.op(Poke(OTHER));
    }
    open_long(&mut d, TAKER, BTC / 10, USD).expect("ann's loan");
    for (step, most) in [(86_400, 400), (3_600, 30)] {
        for n in 0.. {
            assert!(n < most, "a play: no cover of hers");
            let (after, out) = d.peek(&[Wait(step), Poke(OTHER)]).expect("a clock step");
            if covered(&out, d.units_of(TAKER), units_now(&after.m, TAKER)) > 0 {
                break;
            }
            d.wait(step);
            d.op(Poke(OTHER));
        }
    }
    for _ in 0..4 {
        d.wait(3_600);
        d.op(Poke(OTHER));
    }
    assert!(d.usd_rate() >= top, "a play: the rate left its top");
    d.ops
}

/// (e) THE FASTEST FALL. Ann buys 0.1 BTC with the least of her own, to the dollar. The
/// price falls about 1% an hour to just above her point. Then a block every ten seconds
/// for twenty minutes, and in each the other one sells all that the speed limit lets
/// through whole (a clock step where that is under a thousandth of a BTC). An hour after
/// the last, one clock step more.
fn play_fast() -> Vec<StreamOp> {
    use StreamOp::*;
    let mut d = Driver::new();
    open_long(&mut d, TAKER, BTC / 10, USD).expect("ann's loan");
    fall_to_the_point(&mut d);
    for block in 0..120 {
        d.wait(if block == 0 { 3_600 } else { 10 });
        let most = to_the_limit(&d, OTHER, false);
        if most >= BTC / 1_000 {
            d.op(Take(OTHER, false, most));
        } else {
            d.op(Poke(OTHER));
        }
    }
    d.wait(3_600);
    d.op(Poke(OTHER));
    d.ops
}

/// This model as a play's first `ops` steps leave it (waits counted), `faults` planted
/// from the market's making on; and the chain time then.
pub fn play_model(name: &str, ops: usize, faults: crate::fault::Faults) -> (crate::Model, u32) {
    play_model_then(name, ops, faults, &[])
}

/// The same, with the steps of `then` made after them as a play's own steps are made.
pub fn play_model_then(
    name: &str,
    ops: usize,
    faults: crate::fault::Faults,
    then: &[StreamOp],
) -> (crate::Model, u32) {
    let play = play_streams().iter().find(|p| p.0 == name).expect("a play");
    let mut d = Driver::new();
    d.st.m.faults = faults;
    for op in play.2[..ops].iter().chain(then) {
        match *op {
            StreamOp::Wait(secs) => d.wait(secs),
            op => {
                d.op(op);
            }
        }
    }
    (d.st.m, d.st.now)
}

/// A STREAM WALKED in its world, `faults` planted from the market's making on and the
/// parameters `set` (schema names) set before its first step: every action of it is made
/// as a file's runner makes it, the makers' claims after each among them, and `see` is
/// shown the state before the action, the chain time, who sent it, and what came of it
/// (the state it left and its outcome, or its refusal). Answers the state the stream
/// leaves and the chain time then.
pub fn walk(
    world: &StreamWorld,
    stream: &[StreamOp],
    faults: crate::fault::Faults,
    set: &[(&'static str, u64)],
    see: &mut dyn FnMut(
        &crate::Model,
        u32,
        &str,
        &crate::model::Action,
        &Result<(crate::Model, crate::Outcome), String>,
    ),
) -> (crate::Model, u32) {
    let (v, mut fields) = stream_head(world, "walk", &[], "");
    let mut st = StreamState {
        m: v.model(),
        now: world.start,
        block: 1,
        at: world.start,
        fields: vec![],
        orders: vec![],
    };
    st.m.faults = faults;
    let mut orders: Vec<(usize, u64)> = vec![];
    let mut send = |st: &mut StreamState, who: &str, step: Step| {
        let act = crate::vector::action(step.0, &step.1).expect("an action");
        if st.now != st.at {
            st.block += 1;
            st.at = st.now;
        }
        st.m.at_block(st.block);
        let done = st.m.step(st.now, who, &act);
        see(&st.m, st.now, who, &act, &done);
        if let Ok((next, _)) = done {
            st.m = next;
        }
    };
    if !set.is_empty() {
        fields.extend(set.iter().copied());
        send(&mut st, "ex", set_params(1, &fields));
    }
    for op in stream {
        let Some((who, step)) = op_step(*op, &mut fields, &mut orders) else {
            let StreamOp::Wait(secs) = *op else {
                unreachable!()
            };
            st.now += secs;
            continue;
        };
        send(&mut st, who, step);
        for (maker, number) in &orders {
            send(&mut st, STREAM_PEOPLE[*maker], claim(*number));
        }
    }
    (st.m, st.now)
}

/// The plays: name, what it shows, the steps. Built once a process.
pub fn play_streams() -> &'static [(&'static str, String, Vec<StreamOp>)] {
    static PLAYS: std::sync::OnceLock<Vec<(&'static str, String, Vec<StreamOp>)>> =
        std::sync::OnceLock::new();
    PLAYS.get_or_init(|| {
        let mut plays = vec![
            ("long", "PLAY (a), LONG. One buys 0.1 BTC at 54,000 and borrows exactly 4,000 USD of what it costs. Then another sells 5 BTC an hour, about 1% in the price each time. In the hour in which the average price passes her point a first part of her BTC is sold to pay back part of the loan (events 13 and 15; her event 10), and again in each hour after it, six times in all.".to_string(), play_long()),
            ("short", "PLAY (a), SHORT. The same borrower sells 0.1 BTC that she borrows, with the least USD of her own, in hundreds, with which the loan opens. Then another buys 5 BTC an hour, about 1% in the price each time. In the hour in which the average price passes her point a first part of her USD buys BTC back, and again in each hour after it, six times in all.".to_string(), play_short()),
            ("three", "PLAY (b), THREE BORROWERS. Taker buys 0.2 BTC and maker 0.1, each with the least USD of their own with which the loan opens (in hundreds, in fifties): the same safety margin, one owing twice the other. Lender buys 0.2 BTC with 6% more of his own than taker: a safer step. Then another sells 5 BTC an hour, about 1% in the price each time. The two with the same safety margin are covered together, each by what he owes (event 13 names both, an event 15 each); the safer one later and alone; until he was covered twice.".to_string(), play_three()),
        ];
        // (c) The pool's reserve of USD is 54,000,000.
        for (name, target, owed) in [
            ("sale-1p5", Some(810_000 * USD), "1.5% of the pool's USD (810,000)"),
            ("sale-3p6", Some(1_944_000 * USD), "3.6% of the pool's USD (1,944,000)"),
            ("sale-10", Some(5_400_000 * USD), "10% of the pool's USD (5,400,000)"),
            ("sale-limit", None, "ALL THE DEBT LIMIT ALLOWS (half the pool's USD)"),
        ] {
            let loans = if target.is_some() {
                format!("Taker, maker and lender owe {owed} between them, each at the least USD of his own (in hundreds) with which his loan opens: they bought BTC in turn, at most 15 at a time, another selling the same BTC back each time.")
            } else {
                format!("Taker, maker and lender owe {owed} between them. The more is owed in all, the more of his own a loan needs, and one step holds only so much: each first puts in BTC of his own (the least, in tens, with which no round is refused; the second a fifth more, the third a fifth more again), then they buy 20 BTC a round in turn, all of it on loans, another selling the same BTC back each time.")
            };
            let head = format!("THE LARGE FORCED SALE. {loans} Then that other sells a two-hundredth of the pool's BTC an hour, about 1% in the price each time, to just above the first point; and then, in ONE block, the largest sale the speed limit lets through whole.");
            plays.push((name, format!("PLAY (c), {head} NOBODY ACTS FOR A DAY: the first clock step after it makes every cover that fell due meanwhile (the step before the last), and a clock step an hour later shows what is left to do."), play_sale(target, false)));
            let hourly = match name {
                "sale-1p5" => "sale-1p5-hourly",
                "sale-3p6" => "sale-3p6-hourly",
                "sale-10" => "sale-10-hourly",
                _ => "sale-limit-hourly",
            };
            plays.push((hourly, format!("PLAY (c), {head} SOMEBODY STEPS THE CLOCK EVERY HOUR for twenty-five hours: the same fall as in play-{name}, beside it."), play_sale(target, true)));
        }
        plays.push(("interest", "PLAY (d), INTEREST ALONE AT THE TOP RATE, the price standing still. Lender puts in 2,000 BTC of his own and buys 20 BTC twenty times on loans, another selling them back: 40% of the pool's USD is lent, far above the rate's target, and with a clock step a day the rate climbs to its top (500% a year). Then taker buys 0.1 BTC with the least USD of her own, to the dollar. A clock step a day while nothing of hers falls due the day after, then one an hour: her first cover, and three hours more.".to_string(), play_interest()));
        plays.push(("fast", "PLAY (e), THE FASTEST FALL. Taker buys 0.1 BTC with the least USD of her own, to the dollar. Another sells a two-hundredth of the pool's BTC an hour, about 1% in the price each time, to just above her point. Then a block every ten seconds for twenty minutes, and in each that other sells all that the speed limit lets through whole. An hour after the last block, one clock step more.".to_string(), play_fast()));
        plays
    })
}

/// The plays as files, `play-<name>`.
fn plays() -> Vec<(String, Value)> {
    play_streams()
        .iter()
        .map(|(name, note, stream)| {
            let note = format!("{note} (ONE OF THE PLAYS: the judge runs these same steps through this model and the tested model and compares them after every step. Token 1 stands for BTC, 8 decimals; token 2 for USD, 4 decimals. The pool begins with 1,000 BTC and 54,000,000 USD; every parameter is at its default; the market is made at second 300, a whole sample of the deviation, as the tested model's market always is.)");
            stream_file_in(
                &PLAY_WORLD,
                &format!("play-{name}"),
                &["CV1", "CV2", "CV3"],
                &note,
                stream,
            )
        })
        .collect()
}

/// AN ACTION COLLECTS FOR ITS OWN PAYMENT (covers by the group's record; the owner's fourth
/// condition, 22 Dec). One file, `cover-collect-for-payment`: a pool of 1,000,000 base and
/// 150,000,000 quote beside orders fifty times its size, its quote lent out; twenty-four
/// who owe base, one group, are covered in part, and the cover buys from the asks. The
/// script asks the model for the figures it needs (what a sale needs collected) and holds
/// that each step is answered as its note says, so the file cannot lose its point unseen.
fn collecting() -> Vec<(String, Value)> {
    use crate::cover::text::{COLLECTING, TOO_LARGE};
    use crate::model::Answer;
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let note = "AN ACTION COLLECTS FOR ITS OWN PAYMENT, AND AT THE MOST IT MAY COLLECT IT IS ACCEPTED AS A COLLECTION ONLY: COLLECTED, NOT DONE (the owner's fourth condition, 22 Dec, and the rule settled 25 Dec; `collectMost`, 64 by default). A pool of 1,000,000 base and 150,000,000 quote; cyd's bid and ask of 50,000,000 base rest a quarter either side of its price (orders 1 and 2). Twenty-four borrow half the pool's base between them, each the same with the same collateral: one group; four borrow nearly all its quote. The owner claims what the loans' trades earned his orders. Ten minutes later the line is raised (`maintMarginPpm` 400,000) and the group is covered in part: the cover buys base from the ask, and the pool's row pays the ask's owner as far as it reaches; the rest it owes the orders' row, and is owed by the twenty-four, who hand over later (one in each action that names the market: `sweep` 1). Then, the bid cancelled so that a sale is paid by the pool alone: (1) with `sweep` 0 and `collectMost` 0 the market collects nothing, and dave's sale of 10,000 base is REFUSED WHOLE, `pool is still collecting from covered borrowers: try again shortly`: there is nobody it may hand over for, and the pool's row holds nothing (what was handed over so far went to the orders' row first); (2) with `sweep` 1 and `collectMost` 1 the same sale is ACCEPTED AS A COLLECTION ONLY: its answer is `{\"collected\": 1}`, the one hand-over it made is kept (its transfer and event 15), and nothing of the sale is done: no transfer of dave's, no trade; (3) with `collectMost` three under what the sale's payment needs it is a collection only again, `{\"collected\": n}` with that many, more than one, all kept; (4) with `sweep` 0 and `collectMost` 0 again (the action that sets them hands over for one itself, as every action does while `sweep` is 1), the sale is refused whole with the other text, `order too large to fill in one go right now: a smaller one will go`: the pool's row holds something now, not enough, and nobody may be handed over for; (5) with the figures of (3) again and SENT AGAIN, the same sale GOES: its action hands over first for the two its payment still needs and no more, one more than the one every action collects (their transfers and events 15 come before its own), and is paid in full at the price and the amounts it has with nobody behind; (6) with `collectMost` back at 64, a sale of 14,000 is refused `pool is lent out`, at once and with nothing collected: all that the covered still owe the row would not pay it, the rest is lent. So `collected` always says at least one, and an action answered so is to be sent again. A CLAIM IS PAID AS FAR AS THE ROW THE ORDERS ARE PAID FROM REACHES (the owner, 22 Dec), and is never refused whole for it: with `collectMost` 1, after (2), cyd's claim of order 2 hands over for one and is paid what the row then holds; the rest stays claimable on the order (the order's `unpaid`, which event 18, `orderUnpaid`, says, right after the order's event 4; the final `me.orders` answer of a stage 2 file has `unpaid` after `claimable`); his claim at the end pays it (event 18 says 0).";
    let borrowers: Vec<String> = (1..=24).map(|i| format!("b{i:02}")).collect();
    let lenders = ["q1", "q2", "q3", "q4"];
    let mut fields: Vec<(&str, u64)> = vec![
        ("openMarginPpm", 1_000_000),
        ("debtLimitPpm", 0),
        ("stepCapPpm", 0),
        ("coverMin", 1),
    ];
    let mut v = s2("cover-collect-for-payment", &["MG1", "CV1", "CV2"], note, M)
        .token(1, 4)
        .token(2, 4);
    let people = ["alice", "cyd", "dave"].into_iter().chain(lenders);
    for who in people.chain(borrowers.iter().map(String::as_str)) {
        v = v.fund(who, 1, 1 << 44).fund(who, 2, 1 << 44);
    }
    v = v
        .step("alice", create(1, 2, 1_000_000, 150_000_000, 1000))
        .step("ex", set_params(1, &fields))
        .step("cyd", limit(1, BUY, 50_000_000, (599, 4)))
        .step("cyd", limit(1, SELL, 50_000_000, (601, 4)));
    let loan = 500_000 / borrowers.len() as u64;
    for (i, b) in borrowers.iter().enumerate() {
        v = v
            .step(b, mv("toMargin", 2, 528 * loan))
            .step(b, sell_m(loan));
        // (A quarter of them, then one who borrows quote: the price goes to and fro
        // between the two orders.)
        if (i + 1) % 6 == 0 {
            let q = lenders[(i + 1) / 6 - 1];
            v = v
                .step(q, mv("toMargin", 1, 4_000_000_000))
                .step(q, buy_m(246_000));
        }
    }
    v = v.step("cyd", claim(1)).step("cyd", claim(2)).wait(600);
    fields.push(("maintMarginPpm", 400_000));
    v = v.step("ex", set_params(1, &fields)).step("cyd", cancel(1));
    // The market's figures with how many every action hands over for (`sweep`) and the
    // most one action may (`collectMost`).
    let with = |fields: &[(&'static str, u64)], sweep: u64, most: u64| {
        let mut all = fields.to_vec();
        all.push(("sweep", sweep));
        all.push(("collectMost", most));
        set_params(1, &all)
    };
    let (small, large) = (
        take(1, SELL, 10_000, ANY_SELL, 0),
        take(1, SELL, 14_000, ANY_SELL, 0),
    );
    // What dave's sale is answered, and for how many it handed over.
    let sold = |m: &crate::Model, now: u32, s: &Step| {
        m.step(now, "dave", &act(s))
            .map(|(next, out)| (next, out.result, out.more.handed.len() as u64))
    };
    let said = |m: &crate::Model, now: u32, s: &Step| sold(m, now, s).map(|(_, said, _)| said);
    let set = |m: &crate::Model, now: u32, s: &Step| {
        m.step(now, "ex", &act(s)).expect("the parameters").0
    };
    let unpaid = |m: &crate::Model| m.orders[&2].unpaid;
    v = v.then(|v| {
        let (m, now) = (v.model(), v.clock);
        // (1) Nothing may be collected: refused whole.
        let none = with(&fields, 0, 0);
        let m1 = set(&m, now, &none);
        assert_eq!(said(&m1, now, &small), Err(COLLECTING.to_string()));
        // (2) One may be: a collection only, kept.
        let one = with(&fields, 1, 1);
        let m2 = set(&m1, now, &one);
        let (m3, answer, handed) = sold(&m2, now, &small).expect("a collection only");
        assert_eq!((answer, handed), (Answer::Collected(1), 1));
        // (The owner's claim is paid in part, and the rest stays on his order.)
        let m4 = m3.step(now, "cyd", &act(&claim(2))).expect("the claim").0;
        assert!(unpaid(&m3) == 0 && unpaid(&m4) > 0, "{}", unpaid(&m4));
        vec![
            ("ex", none),
            ("dave", small.clone()),
            ("ex", one),
            ("dave", small.clone()),
            ("cyd", claim(2)),
        ]
    });
    v = v.then(|v| {
        let (m, now) = (v.model(), v.clock);
        // (3) What the sale's payment needs collected, the one every action collects
        // among it; with three fewer allowed it is a collection only.
        let all = set(&m, now, &with(&fields, 1, 64));
        let (_, answer, needs) = sold(&all, now, &small).expect("the sale, all it needs collected");
        assert!(
            !matches!(answer, Answer::Collected(_)) && needs >= 6,
            "{answer:?}, {needs}"
        );
        let under = with(&fields, 1, needs - 3);
        let m1 = set(&m, now, &under);
        let (m2, answer, handed) = sold(&m1, now, &small).expect("a collection only");
        assert_eq!(
            (answer, handed),
            (Answer::Collected(needs as u32 - 3), needs - 3)
        );
        // (4) Nothing may be collected, and the pool's row holds something, not enough:
        // refused whole, with the other text. (The action that sets the figures hands
        // over for one itself, as every action does while `sweep` is 1.)
        let none = with(&fields, 0, 0);
        let m3 = set(&m2, now, &none);
        assert_eq!(said(&m3, now, &small), Err(TOO_LARGE.to_string()));
        // (5) Sent again as in (3), the sale hands over for the two its payment still
        // needs, one more than the one every action collects, and no more; and goes.
        let m4 = set(&m3, now, &under);
        let (m5, answer, handed) = sold(&m4, now, &small).expect("the sale sent again");
        assert!(
            !matches!(answer, Answer::Collected(_)) && handed == 2,
            "{answer:?}, {handed}"
        );
        // (6) All that the covered still owe would not pay the larger one.
        let back = with(&fields, 1, 64);
        let m6 = set(&m5, now, &back);
        assert_eq!(
            said(&m6, now, &large),
            Err(crate::margin::text::LENT_OUT.to_string())
        );
        // (The owner's next claim pays what the first left unpaid.)
        let m7 = m6.step(now, "cyd", &act(&claim(2))).expect("the claim").0;
        assert!(unpaid(&m6) > 0 && unpaid(&m7) == 0, "{}", unpaid(&m7));
        vec![
            ("ex", under.clone()),
            ("dave", small.clone()),
            ("ex", none),
            ("dave", small.clone()),
            ("ex", under),
            ("dave", small.clone()),
            ("ex", back),
            ("dave", large.clone()),
            ("cyd", claim(2)),
        ]
    });
    vec![v.done()]
}

/// A DEPOSIT AFTER COVERS IN PART (the owner's ruling by the coordinator, 22 Dec: filed no
/// lower than the cover left him). One file, `cover-deposit-after-covers`. The script asks
/// the model for the figures it needs (the least quote that files each of the two on the
/// one step; the least deposit that reaches the next step, by the rule before, planted)
/// and holds that each raise of the line covers the group in part and that each deposit
/// does what the note says, so the file cannot lose its point unseen.
fn deposit_after_covers() -> (String, Value) {
    use crate::fault::{Fault, Faults};
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let step_of = |m: &crate::Model, who: &str| {
        let p = m.s2.margin.positions.get(&(who.to_string(), 1));
        p.map(|p| (p.step, p.round))
    };
    let note = "A DEPOSIT OF COLLATERAL AFTER FORCED COVERS IN PART IS ALWAYS ACCEPTED (the owner's ruling, 22 Dec: filed no lower than the cover left him; the tested design accepts every deposit). The opening margin is set to the line's own figure. (1) Bob sells 1,000,000 base he borrows with the least quote of his own that files him on the step 12,000,000 would (his row then holds next to nothing his step does not count); carol the same, on bob's step: one group of two. (2) Ten minutes later the maintenance margin is raised to 0.12, and ten minutes after that to 0.15: each raise covers the group in part (events 13, 11, the pool's, 8), and the action hands over for one of the two (event 15, the transfer). The figure a cover writes for the group is the raised line's own, between two steps of the ladder; after the second it is past the group's own step, and the ladder's step under it would stand under the line. (3) Bob puts 1 atom of quote into his margin row, then 10,000, then all but one atom of what reaches the next step of the ladder: each is ACCEPTED and leaves him ON THE GROUP HE STOOD ON, at the figure the cover wrote, exactly as his hand-over left him (his own action hands over for him first: event 15 and its transfer in the first of them; the second hands over for carol, the collection): his event 10 says the same step, the same units and the same `ratio`, and more in his margin row; nobody else is moved, and what he put in lies in his margin row, his own, counted for nothing yet. (4) One atom more reaches the next step of the ladder: he is filed there (event 11: two steps in use; event 10: that step, `ratio` 0), counted for all his row holds, as one deposit of the whole would have filed him. (5) Ten minutes later the line is raised to 0.16: carol, alone on the group now, is covered in part again; bob, a step higher, is not. (Planted: a deposit filed by the ladder as before the ruling is refused `under the maintenance margin` at (3); one that never files him higher leaves him on his group at (4), to be covered with carol at (5).)";
    let line = |ppm: u64| set_params(1, &[("openMarginPpm", 1_000_000), ("maintMarginPpm", ppm)]);
    let quote = |amount: u64| mv("toMargin", 2, amount);
    // The least quote of his own with which `who`'s sale of 1,000,000 base he borrows is
    // filed on the step 12,000,000 files bob on: his row then holds next to nothing that
    // the step does not count.
    let least_own = |v: &V, who: &'static str| {
        let (m, now) = (v.model(), v.clock);
        let files = |own: u64| {
            let m1 = m.step(now, who, &act(&quote(own))).ok()?.0;
            let m2 = m1.step(now, who, &act(&sell_m(1_000_000))).ok()?.0;
            step_of(&m2, who)
        };
        let target = match step_of(&m, "bob") {
            Some(stands) => stands,
            None => files(12_000_000).expect("the loan opens"),
        };
        // (The second sale is at a lower price: it needs a little more.)
        let (mut lo, mut hi) = (1u64, 24_000_000);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if files(mid).is_some_and(|s| s >= target) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        assert_eq!(files(lo), Some(target), "{who} with {lo} of his own");
        vec![(who, quote(lo)), (who, sell_m(1_000_000))]
    };
    let mut v = s2("cover-deposit-after-covers", &["CV2", "MG4"], note, M)
        .usual()
        .step("ex", set_params(1, &[("openMarginPpm", 1_000_000)]))
        .then(|v| least_own(v, "bob"))
        .same()
        .then(|v| least_own(v, "carol"));
    for ppm in [120_000, 150_000] {
        v = v.wait(600).then(|v| {
            let (m, now) = (v.model(), v.clock);
            let (_, out) = m.step(now, "ex", &act(&line(ppm))).expect("the line");
            let parts = out.more.cover_steps.iter().filter(|c| c.num > 0);
            assert_eq!(
                parts.count(),
                1,
                "the raise to {ppm} covers the group in part"
            );
            vec![("ex", line(ppm))]
        });
    }
    v = v.same().then(|v| {
        let (m, now) = (v.model(), v.clock);
        let stood = step_of(&m, "bob").expect("bob owes");
        assert_eq!(step_of(&m, "carol"), Some(stood), "one group of two");
        // The least that reaches the next step: by the rule before the ruling.
        let mut before = m.clone();
        before.faults = Faults::one(Fault::DpOff);
        let reaches = |amount: u64| before.step(now, "bob", &act(&quote(amount))).is_ok();
        let (mut lo, mut hi) = (1u64, 1 << 30);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if reaches(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        assert!(lo > 10_003, "{lo} atoms reach the next step");
        // Each of the three leaves him where he stood; the atom after them files him higher.
        let puts = [1, 10_000, lo - 10_002, 1];
        let mut at = m;
        for (i, amount) in puts.iter().enumerate() {
            at = at
                .step(now, "bob", &act(&quote(*amount)))
                .expect("a deposit")
                .0;
            let higher = step_of(&at, "bob").is_some_and(|s| s.0 > stood.0);
            assert_eq!(higher, i == 3, "the deposit {i} of {puts:?}");
        }
        puts.iter().map(|amount| ("bob", quote(*amount))).collect()
    });
    v = v.wait(600).then(|v| {
        let (m, now) = (v.model(), v.clock);
        let (_, out) = m.step(now, "ex", &act(&line(160_000))).expect("the line");
        let covered: Vec<u32> = out.more.cover_steps.iter().map(|c| c.members).collect();
        assert_eq!(covered, [1], "carol's group alone is covered");
        vec![("ex", line(160_000))]
    });
    v.done()
}

/// The least quote of his own with which `who`'s margin sale of 1,000,000 base he borrows
/// files him on `target` (none: on the step 12,000,000 would file him on): the two steps.
fn own_and_sale(v: &V, who: &'static str, target: Option<(i32, u32)>) -> Vec<(&'static str, Step)> {
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let (m, now) = (v.model(), v.clock);
    let files = |own: u64| {
        let m1 = m.step(now, who, &act(&mv("toMargin", 2, own))).ok()?.0;
        let m2 = m1.step(now, who, &act(&sell_m(1_000_000))).ok()?.0;
        let p = m2.s2.margin.positions.get(&(who.to_string(), 1))?;
        Some((p.step, p.round))
    };
    let target = target
        .or_else(|| files(12_000_000))
        .expect("the loan opens");
    let (mut lo, mut hi) = (1u64, 24_000_000);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if files(mid).is_some_and(|s| s >= target) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    assert_eq!(files(lo), Some(target), "{who} with {lo} of his own");
    vec![(who, mv("toMargin", 2, lo)), (who, sell_m(1_000_000))]
}

/// `cover-payment-after-covers`: his own actions that make him no weaker, after covers in
/// part, leave him on the group he stood on (the ruling of 22 Dec by the coordinator: the
/// model is brought to the tested design, which accepts every payment back and leaves its
/// member on his level with fewer units).
fn payment_after_covers() -> (String, Value) {
    use crate::fault::{Fault, Faults};
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let position =
        |m: &crate::Model, who: &str| m.s2.margin.positions.get(&(who.to_string(), 1)).cloned();
    let step_of = move |m: &crate::Model, who: &str| position(m, who).map(|p| (p.step, p.round));
    let note = "A PAYMENT BACK AFTER FORCED COVERS IN PART IS ALWAYS ACCEPTED AND LEAVES HIM ON THE GROUP HE STOOD ON (the ruling of 22 Dec: the tested design accepts every payment back and leaves its member on his level with fewer units; before it, every such action was refused `under the maintenance margin` until it was large enough to reach the next step of the ladder). The opening margin is set to the line's own figure, and the least loan to 100 atoms. (1) Bob sells 1,000,000 base he borrows with the least quote of his own that files him on the step 12,000,000 would (his row then holds next to nothing his step does not count); carol the same, on bob's step: one group of two. Bob then puts a little more quote into his margin row and posts a margin ask of 100 base far over the price (order 1: the loan is made as it is posted, and the base rests in the order); he stays on his step. (2) Ten minutes later the maintenance margin is raised to 0.12, and ten minutes after that to 0.15: each raise covers the group in part (events 13, 11, the pool's, 8), and the action hands over for one of the two. The figure a cover writes for the group is the raised line's own, between two steps of the ladder; after the second it is past the group's own step, and the ladder's step under it would stand under the line. (3) Bob moves 1 atom of base, the token he owes, into his margin row (his own action hands over for him first: event 15 and its transfer): it pays back one part in a million of his units (transfer `repay`, event 11). (4) He cancels order 1: the 100 base that rested come back to his margin row and pay back. (5) He moves 100 atoms of base in: they pay back. (6) A margin take of his buys 1,000 base with the quote of his margin row: all of it pays back. EACH IS ACCEPTED AND LEAVES HIM ON THE GROUP HE STOOD ON, at the figure the cover wrote, with the units he has left: his event 10 says the same step, fewer units and the same `ratio`; he is counted for exactly those units at that figure, and the collateral this frees lies in his margin row, his own, counted for nothing until it reaches a step. Carol is not moved, and the group's units fall by exactly what he paid back. (7) Ten minutes later the line is raised to 0.16: the group, both of them still, is covered in part again. (Planted: by the rule before, where only a deposit of collateral left him on his group, the move at (3) is refused `under the maintenance margin`.)";
    let line = |ppm: u64| {
        let fields = [
            ("openMarginPpm", 1_000_000),
            ("minBorrow", 100),
            ("maintMarginPpm", ppm),
        ];
        set_params(1, &fields)
    };
    let mut v = s2("cover-payment-after-covers", &["CV2", "MG4"], note, M)
        .usual()
        .step(
            "ex",
            set_params(1, &[("openMarginPpm", 1_000_000), ("minBorrow", 100)]),
        )
        .then(|v| own_and_sale(v, "bob", None))
        .same()
        .then(|v| own_and_sale(v, "carol", step_of(&v.model(), "bob")))
        .then(|v| {
            // The least quote more, by thousands, with which bob's margin ask of 100 base
            // far over the price rests (order 1) and leaves him on his step.
            let (m, now) = (v.model(), v.clock);
            let stood = step_of(&m, "bob").expect("bob owes");
            let ask = order(1, 1, SELL, 100, p(880), 0);
            let mut said = vec![];
            for own in (1..60).map(|i| i * 1_000u64) {
                let put = mv("toMargin", 2, own);
                let m1 = m.step(now, "bob", &act(&put)).expect("a deposit").0;
                match m1.step(now, "bob", &act(&ask)) {
                    Ok((m2, _)) if m2.orders.contains_key(&1) => {
                        if step_of(&m2, "bob") == Some(stood) {
                            return vec![("bob", put), ("bob", ask)];
                        }
                        said.push(format!("{own}: on {:?}", step_of(&m2, "bob")));
                    }
                    Ok(_) => said.push(format!("{own}: no order 1")),
                    Err(t) => said.push(format!("{own}: {t}")),
                }
            }
            said.dedup_by_key(|t| t.split(": ").nth(1).map(str::to_string));
            panic!("no quote more lets bob's ask rest and leaves him on {stood:?}: {said:?}");
        });
    for ppm in [120_000, 150_000] {
        v = v.wait(600).then(|v| {
            let (m, now) = (v.model(), v.clock);
            let (_, out) = m.step(now, "ex", &act(&line(ppm))).expect("the line");
            let parts = out.more.cover_steps.iter().filter(|c| c.num > 0);
            assert_eq!(
                parts.count(),
                1,
                "the raise to {ppm} covers the group in part"
            );
            vec![("ex", line(ppm))]
        });
    }
    v = v.same().then(|v| {
        let (m, now) = (v.model(), v.clock);
        let stood = step_of(&m, "bob").expect("bob owes");
        assert_eq!(step_of(&m, "carol"), Some(stood), "one group of two");
        let units = |m: &crate::Model| position(m, "bob").expect("bob owes").units;
        let acts = [
            mv("toMargin", 1, 1),
            cancel(1),
            mv("toMargin", 1, 100),
            buy_m(1_000),
        ];
        let mut at = m;
        for (i, a) in acts.iter().enumerate() {
            // By the rule before (only a deposit of collateral left him on his group).
            let mut before = at.clone();
            before.faults = Faults::one(Fault::RpOff);
            assert_eq!(
                before.step(now, "bob", &act(a)).err().as_deref(),
                Some(crate::margin::text::PAST_LINE),
                "the action {i}, by the rule before"
            );
            let had = units(&at);
            at = match at.step(now, "bob", &act(a)) {
                Ok((next, _)) => next,
                Err(t) => panic!("the action {i} is refused: {t}"),
            };
            assert_eq!(step_of(&at, "bob"), Some(stood), "after the action {i}");
            assert!(units(&at) < had, "the action {i} pays back");
        }
        acts.into_iter().map(|a| ("bob", a)).collect()
    });
    v = v.wait(600).then(|v| {
        let (m, now) = (v.model(), v.clock);
        let (_, out) = m.step(now, "ex", &act(&line(160_000))).expect("the line");
        let covered: Vec<u32> = out.more.cover_steps.iter().map(|c| c.members).collect();
        assert_eq!(covered, [2], "the group of two is covered again");
        vec![("ex", line(160_000))]
    });
    v.done()
}

/// `cover-withdrawal-after-covers`: what no group counts goes back to his wallet, also
/// while he stands at the figure a cover wrote (the owner, 18 Dec: "margin to wallet is also
/// allowed on same invariants"; the ruling of 22 Dec by the coordinator: in the tested
/// design those atoms never left his wallet).
fn withdrawal_after_covers() -> (String, Value) {
    use crate::fault::{Fault, Faults};
    use crate::margin::text::IN_USE;
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let position =
        |m: &crate::Model, who: &str| m.s2.margin.positions.get(&(who.to_string(), 1)).cloned();
    let step_of = move |m: &crate::Model, who: &str| position(m, who).map(|p| (p.step, p.round));
    let note = "WHAT NO GROUP COUNTS GOES BACK TO HIS WALLET, ALSO WHILE HE STANDS AT THE FIGURE A FORCED COVER WROTE (the owner, 18 Dec: margin to wallet is also allowed on the same invariants; the ruling of 22 Dec: in the tested design atoms that reach no level never left his wallet; before it, every move out of his margin row was refused `collateral in use` there). The opening margin is set to the line's own figure. (1) Bob sells 1,000,000 base he borrows with the least quote of his own that files him on the step 12,000,000 would (his row then holds next to nothing his step does not count); carol the same, on bob's step: one group of two. (2) Ten minutes later the maintenance margin is raised to 0.12, and ten minutes after that to 0.15: each raise covers the group in part (events 13, 11, the pool's, 8), and the action hands over for one of the two. The figure a cover writes for the group is the raised line's own, between two steps of the ladder; after the second it is past the group's own step, and the ladder's step under it would stand under the line. (3) Bob puts 10,000 atoms of quote into his margin row (his own action hands over for him first: event 15 and its transfer): he stands on his group as his hand-over left him, and the atoms lie in his margin row, his own, counted for nothing. (4) He moves 4,000 atoms of quote back to his spot row, and then ALL THE REST THAT HIS MARGIN ROW HOLDS AND HIS POSITION DOES NOT COUNT: each move is ACCEPTED AND LEAVES HIM AS HE STOOD: his event 10 says the same step, the same units and the same `ratio`, and less in his margin row; what is counted for him, his group's figure, its units and the atoms it keeps for roundings are as before the move, and nobody else is moved by it (an action of his may hand over for carol, the collection, as any action does). (5) One atom more is an atom that his position counts: refused `collateral in use`, as before. (6) Ten minutes later the line is raised to 0.16: the group, both of them still, is covered in part again. (Planted: by the rule before, the first move at (4) is refused `collateral in use`; with one counted atom let out, the move at (5) is accepted.)";
    let line = |ppm: u64| set_params(1, &[("openMarginPpm", 1_000_000), ("maintMarginPpm", ppm)]);
    let out = |amount: u64| mv("toSpot", 2, amount);
    let mut v = s2("cover-withdrawal-after-covers", &["CV2", "MG4"], note, M)
        .usual()
        .step("ex", set_params(1, &[("openMarginPpm", 1_000_000)]))
        .then(|v| own_and_sale(v, "bob", None))
        .same()
        .then(|v| own_and_sale(v, "carol", step_of(&v.model(), "bob")));
    for ppm in [120_000, 150_000] {
        v = v.wait(600).then(|v| {
            let (m, now) = (v.model(), v.clock);
            let (_, out) = m.step(now, "ex", &act(&line(ppm))).expect("the line");
            let parts = out.more.cover_steps.iter().filter(|c| c.num > 0);
            assert_eq!(
                parts.count(),
                1,
                "the raise to {ppm} covers the group in part"
            );
            vec![("ex", line(ppm))]
        });
    }
    v = v.same().then(|v| {
        let (m, now) = (v.model(), v.clock);
        let stood = step_of(&m, "bob").expect("bob owes");
        assert_eq!(step_of(&m, "carol"), Some(stood), "one group of two");
        // How he stands (step, group, units, what is counted for him), and what his margin
        // row holds of his collateral beyond that.
        let stands = |m: &crate::Model| {
            let p = position(m, "bob").expect("bob owes");
            (p.step, p.round, p.units, p.held)
        };
        let free =
            |m: &crate::Model| m.ledger.balance(&crate::Address::margin("bob", 1), 2) - stands(m).3;
        let put = mv("toMargin", 2, 10_000);
        let had = m.step(now, "bob", &act(&put)).expect("the deposit").0;
        let as_stood = stands(&had);
        assert_eq!(
            (as_stood.0, as_stood.1),
            stood,
            "the deposit leaves him there"
        );
        // By the rule before, nothing of it leaves again.
        let mut before = had.clone();
        before.faults = Faults::one(Fault::OutOff);
        assert_eq!(
            before.step(now, "bob", &act(&out(4_000))).err().as_deref(),
            Some(IN_USE),
            "by the rule before"
        );
        let part = had.step(now, "bob", &act(&out(4_000))).expect("a part").0;
        let rest = free(&part);
        assert!(rest >= 6_000, "{rest} atoms are not counted");
        let all = part.step(now, "bob", &act(&out(rest))).expect("the rest").0;
        assert_eq!(
            (stands(&part), stands(&all), free(&all)),
            (as_stood, as_stood, 0),
            "he stands as he stood"
        );
        // One atom more is one his position counts.
        assert_eq!(
            all.step(now, "bob", &act(&out(1))).err().as_deref(),
            Some(IN_USE),
            "one atom more"
        );
        let mut wrong = all.clone();
        wrong.faults = Faults::one(Fault::OutCountedAtom);
        let leaves = wrong.step(now, "bob", &act(&out(1)));
        assert!(
            leaves.is_ok(),
            "a counted atom, planted: {:?}",
            leaves.err()
        );
        [put, out(4_000), out(rest), out(1)]
            .into_iter()
            .map(|a| ("bob", a))
            .collect()
    });
    v = v.wait(600).then(|v| {
        let (m, now) = (v.model(), v.clock);
        let (_, out) = m.step(now, "ex", &act(&line(160_000))).expect("the line");
        let covered: Vec<u32> = out.more.cover_steps.iter().map(|c| c.members).collect();
        assert_eq!(covered, [2], "the group of two is covered again");
        vec![("ex", line(160_000))]
    });
    v.done()
}

/// Forced covers (margin, part 3). The rule names: CV1 when a cover is made, CV2 how much
/// (the least part, and the exact collateral a unit written on the step), CV3 the charge,
/// CV4 the whole cover and the crossing, CV5 filing meets a written ratio.
fn covers() -> Vec<(String, Value)> {
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let position =
        |m: &crate::Model, who: &str| m.s2.margin.positions.get(&(who.to_string(), 1)).cloned();
    let mut out = vec![];
    out.push(
        s2("cover-filing-written-ratio", &["CV1", "CV2", "CV3", "CV5", "MG4"], "FILING MEETS A WRITTEN RATIO (the coordinator's reading of the design's point 4, not the owner's words). The opening margin is set to the line's own figure, so that a loan can stand near its line. (1) Bob puts in the least quote with which a margin sale of 10,000,000 base is accepted. (2) Carol's loan of 50,000,000 base would bring bob's group past its line: bob is covered FIRST, in part, from the pool as it stood (events 13 with cause 2 and 15; event 11 the debt; the pool's event; event 8, the average going with the cover's purchase), and his event 10 carries `ratio`: the exact collateral a unit the cover left his group, written on its step, above the ladder's figure of that step. Then her loan is made. (3) Carol buys back all she owes. (4) Alice sells, the price falls a little, and fifty minutes later the average has followed. (5) Dave borrows 100,000 base with just the quote that the ladder alone would file on bob's step: his collateral a unit is under what is written there, so he is filed on the NEXT STEP DOWN (his event 10: that step, `ratio` 0), and bob's group keeps its one member. (Planted: he is filed on bob's step, counted for more than his row holds.)", M)
            .usual()
            .step("ex", set_params(1, &[("openMarginPpm", 1_000_000)]))
            .then(|v| {
                let (m, now) = (v.model(), v.clock);
                let sale = sell_m(10_000_000);
                for c in (1..4_000).map(|i| i * 1_000_000u64) {
                    let put = mv("toMargin", 2, c);
                    let Ok((m1, _)) = m.step(now, "bob", &act(&put)) else {
                        continue;
                    };
                    if m1.step(now, "bob", &act(&sale)).is_ok() {
                        return vec![("bob", put), ("bob", sale)];
                    }
                }
                panic!("no collateral is enough for bob's loan");
            })
            .step("carol", mv("toMargin", 2, 30_000_000_000))
            .step("carol", sell_m(50_000_000))
            .then(|v| {
                let m = v.model();
                let p = position(&m, "carol").expect("carol owes");
                let d = &m.s2.margin.debts[&(1, p.token)];
                let owes = crate::margin::owed(p.units, d.sd, d.shares);
                vec![("carol", buy_m(owes + owes / 500))]
            })
            .step("alice", take(1, SELL, 14_000_000, ANY_SELL, 0))
            .wait(3_000)
            .step("alice", poke(1))
            .same()
            .then(|v| {
                let (m, now) = (v.model(), v.clock);
                let bob = position(&m, "bob").expect("bob owes");
                let loan = sell_m(100_000);
                for c in (1..2_000).map(|i| i * 10_000u64) {
                    let put = mv("toMargin", 2, c);
                    let Ok((m1, _)) = m.step(now, "dave", &act(&put)) else {
                        continue;
                    };
                    let Ok((m2, _)) = m1.step(now, "dave", &act(&loan)) else {
                        continue;
                    };
                    let dave = position(&m2, "dave").expect("dave owes");
                    let held = m2.ledger.balance(&crate::Address::margin("dave", 1), 2);
                    // What the ladder alone says: bob's step. Where he stands: the next down.
                    let alone = crate::margin::file(dave.units, held, crate::fault::Faults::NONE);
                    if alone == Some(bob.step) && dave.step == bob.step - crate::margin::LADDER_STRIDE {
                        return vec![("dave", put), ("dave", loan)];
                    }
                }
                panic!("no collateral files dave under bob's written ratio");
            })
            .done(),
    );
    out.push(deposit_after_covers());
    out.push(payment_after_covers());
    out.push(withdrawal_after_covers());
    for (name, note, stream) in cover_streams() {
        out.push(stream_vector(name, note, &stream));
    }
    for (name, note, stream) in chase_streams() {
        let rules: &[&str] = if name.starts_with("back-") {
            &["NC1", "NC2"]
        } else {
            &["NC1"]
        };
        out.push(stream_file(
            &format!("chase-{name}"),
            rules,
            "NO CHASE",
            note,
            &stream,
        ));
    }
    out
}

// ----- a rate and a bound `setParams` moved past it (CONTRACT-NOTES.md, 23 Dec): the family `rate` ----

/// `margin-rate` as far as its poke at 15401: bob owes a little of the base
/// and its rate stands at about 4.07% a year.
fn rate_play(name: &str, note: &str) -> V {
    let note = format!("{note} (The steps of `margin-rate` as far as its poke at 15401 come first: bob owes a little of the base, about 1% of the reserve, and its rate stands at about 4.07% a year. A period is an hour.)");
    s2(name, &["MG7"], &note, M)
        .usual()
        .wait(3 * 3600)
        .step("carol", poke(1))
        .step("bob", mv("toMargin", 2, 500_000_000))
        .step("bob", sell_m(10_000_000))
        .step("carol", poke(1))
        .wait(3_598)
        .step("carol", poke(1))
}

fn rates() -> Vec<(String, Value)> {
    // The ceiling and the start at 3% a year; the debt limit at 0.9% of the
    // reserve, under what is lent.
    const LOW: [(&str, u64); 2] = [("rateCeilingPpm", 30_000), ("rateInitialPpm", 30_000)];
    const LIMIT: (&str, u64) = ("debtLimitPpm", 9_000);
    // A poke an hour, `n` times.
    let hours = |v: V, n: u32| (0..n).fold(v, |v, _| v.wait(3_600).step("carol", poke(1)));
    vec![
        hours(
            hours(
                rate_play("rate-over-a-lowered-ceiling", "A RATE OVER A LOWERED CEILING COMES DOWN ONE STEP A PERIOD, AND NOT BY `setParams` ITSELF. `ex` lowers the ceiling and the start to 3% a year, in a second in which somebody has already poked the market: the rate stays as it is in that action. Little is borrowed, so each period that passes takes it down one step of 5%: six periods bring it inside its bounds, where it goes on as ever, and three quiet periods are three steps at once. Then `ex` sets the part of the reserve lent at which the rate stands still to 0.5%, under what is lent: the rate climbs a step a period up to the ceiling and stays there.")
                    .step("carol", poke(1))
                    .same()
                    .step("ex", set_params(1, &LOW)),
                7,
            )
            .wait(3 * 3_600)
            .step("carol", poke(1))
            .step("ex", set_params(1, &[LOW[0], LOW[1], ("rateTargetPpm", 5_000)]))
            .wait(3_599)
            .step("carol", poke(1)),
            6,
        )
        .done(),
        hours(
            hours(
                rate_play("rate-at-the-debt-limit-over-the-ceiling", "A RATE OVER A LOWERED CEILING STAYS WHERE IT STANDS WHILE THE DEBT IS AT ITS LIMIT: IT DOES NOT CLIMB. `ex` lowers the ceiling and the start to 3% a year and sets the debt limit to 0.9% of the reserve, under what is lent. At the limit the rate would take its largest step up each period; over the ceiling it is held to where it stands, period after period. With the limit back at its default it comes down a step a period.")
                    .step("ex", set_params(1, &[LOW[0], LOW[1], LIMIT])),
                3,
            )
            .step("ex", set_params(1, &LOW))
            .wait(3_599)
            .step("carol", poke(1)),
            1,
        )
        .done(),
        hours(
            rate_play("rate-under-a-raised-floor", "A RATE UNDER A RAISED FLOOR IS LIFTED TO THE FLOOR BY THE FIRST PERIOD THAT PASSES. `ex` raises the floor and the start to 6% a year. Nothing moves in that action, nor in a poke a second later in the same period. The first period that passes lifts the rate to the floor at once, though little is borrowed, and it stays there.")
                .step("ex", set_params(1, &[("rateFloorPpm", 60_000), ("rateInitialPpm", 60_000)]))
                .step("carol", poke(1))
                .wait(3_599)
                .step("carol", poke(1)),
            1,
        )
        .done(),
        hours(
            rate_play("rate-step-in-the-action-that-moves-the-bound", "THE ACTION THAT MOVES A BOUND TAKES ITS OWN CLOCK STEP BY THE OLD SETTINGS (C1). `ex` sets the debt limit to 0.9% of the reserve, under what is lent, and an hour later, as the first action after the period's end, lowers the ceiling and the start to 3% a year. That action begins with the market's clock step, which is taken with the settings as they were: the rate takes its largest step up, to about 4.28%, over the ceiling the same action then sets. From there it stays where it stands.")
                .step("ex", set_params(1, &[LIMIT]))
                .wait(3_600)
                .step("ex", set_params(1, &[LOW[0], LOW[1], LIMIT])),
            2,
        )
        .done(),
    ]
}

fn margins() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("margin-sell-borrows", &["MG1", "MG2", "MG3", "MG4", "MG5", "MG7"], "A margin sell of base the margin row does not hold: what the row lacks is borrowed from the pool's row first (`borrowed` in the answer, transfer `borrow`), the quote it brings stays in bob's own margin row as his collateral, and events 11 and 10 say the debt and his position (filed at the step at or under his collateral). What backs the loan does not leave (`collateral in use`); what is free does, to spot, and from spot to his own balance by his own transfer (the way out to the wallet is these two steps: no single action does both). A move names one of the market's two tokens and no more than the row holds. A resting bid that would borrow quote while he owes base is `owes the other token`. An hour later the debt has grown by the second and the rate has stepped. The opposite trade pays back first, by parts per million of his units (the tested model's form: what is not applied stays his, in the row); a move of the token owed into the margin row pays back too; a purchase of more than he owes closes the position and the rest stays in his row.", M)
            .usual()
            .step("bob", mv("toMargin", 2, 500_000_000))
            .step("bob", sell_m(10_000_000))
            .step("bob", mv("toSpot", 2, 400_000_000))
            .step("bob", mv("toSpot", 2, 1_000_000))
            .step("bob", mv("toSpot", 2, 1_000_000))
            .step("bob", move_tokens(2, "ex.bob.16.0", "bob.bob.0.0", 1_000_000))
            .step("bob", mv("toSpot", 1, 1))
            .step("bob", mv("toMargin", 7, 1))
            .step("bob", order(1, 1, BUY, 30_000_000, p(780), 0))
            .wait(3600)
            .step("carol", poke(1))
            .step("bob", buy_m(3_000_000))
            .wait(60)
            .step("bob", mv("toMargin", 1, 2_000_000))
            .step("bob", buy_m(6_000_000))
            .done(),
    );
    out.push(
        s2("margin-buy-borrows", &["MG3", "MG4", "MG5"], "A margin purchase with more quote than the margin row holds: the quote is borrowed, the base bought stays in carol's margin row beside the 4,000,000 she put in, and she owes quote. A day later a move of quote into the margin row pays part back (interest first in the figure owed, the tested model's units), a margin sale of her base pays more, and a last move pays all that is left: no position, and what is over stays in her row.", M)
            .usual()
            .step("carol", mv("toMargin", 1, 4_000_000))
            .step("carol", buy_m(10_000_000))
            .wait(86_400)
            .step("carol", mv("toMargin", 2, 300_000_000))
            .step("carol", sell_m(5_000_000))
            .step("carol", mv("toMargin", 2, 400_000_000))
            .done(),
    );
    out.push(
        s2("margin-loan-refusals", &["MG5", "21"], "The tested model's tests of a loan, each refused in its turn. `under the opening margin`: 300,000,000 quote beside the sale's proceeds is under 1.25 against the pool before the trade; with 200,000,000 more it passes. `borrow too small`: carol's row lacks under 10,000 atoms of what she sells. `over the debt limit` (set to 1.1% of the reserve) and `step full` (a step's capacity set to a thousandth): dave's loan beside bob's. `needs more collateral: N` (one occupied step allowed, so no step is free): carol's collateral is under what bob's group counts for her loan, and she is told how many atoms more join it. `bad params`: `stepsMax` 17, one over the most groups of borrowers a token may have; 16, the most and what a market is made with, is taken with the next change. `under the maintenance margin`: with the 1.25 set to 1 the opening test is the line itself at the pool's price; the sales have left the pool under the slow average, and alice's resting margin ask passes at the pool and not at the average (her collateral is found by the script between the two).", M)
            .usual()
            .step("bob", mv("toMargin", 2, 300_000_000))
            .step("bob", sell_m(10_000_000))
            .step("bob", mv("toMargin", 2, 200_000_000))
            .step("bob", sell_m(10_000_000))
            .step("carol", mv("toMargin", 2, 100_000_000))
            .step("carol", mv("toMargin", 1, 2_056_000))
            .step("carol", sell_m(2_000_000))
            .step("ex", set_params(1, &[("debtLimitPpm", 11_000)]))
            .step("dave", mv("toMargin", 2, 5_000_000_000))
            .step("dave", sell_m(10_000_000))
            .step("ex", set_params(1, &[("stepCapPpm", 1_000)]))
            .step("dave", sell_m(10_000_000))
            .step("ex", set_params(1, &[("stepsMax", 1)]))
            .step("carol", sell_m(12_000_000))
            .step("ex", set_params(1, &[("stepsMax", 17)]))
            .step("ex", set_params(1, &[("openMarginPpm", 1_000_000), ("stepsMax", 16)]))
            .then(|v| {
                let (m, now) = (v.model(), v.clock);
                let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
                let ask = order(1, 1, SELL, 1_000_000, p(800), 0);
                for c in (1..4_000).map(|i| i * 50_000u64) {
                    let put = mv("toMargin", 2, c);
                    let Ok((m1, _)) = m.step(now, "alice", &act(&put)) else {
                        continue;
                    };
                    if m1.step(now, "alice", &act(&ask)).err().as_deref()
                        == Some(crate::margin::text::PAST_LINE)
                    {
                        return vec![("alice", put), ("alice", ask)];
                    }
                }
                panic!("no collateral leaves a loan between the two tests");
            })
            .done(),
    );
    out.push(
        s2("margin-order", &["MG6", "MG1"], "A margin order borrows WHEN IT IS POSTED: bob's ask of 5,000,000 base he does not hold takes the loan from the pool's row at once (answer `borrowed`, kind 2 in the order's row and event 4), backed by his margin row alone at 1.25, and interest runs from that second. Cancelled in the same block, what rested returns to the margin row and pays the loan back whole. Posted again, ten minutes later carol buys through it; his claim lands in his MARGIN row, and he owes the base as before. Counted collateral never rests: a resting bid that would take most of his quote out of the row is `collateral in use`; one funded by the free part rests. A margin order placed POST_ONLY rests beside it, and both are open at the end: the final answer says each order's `kind` AS IT WAS PLACED (order 3 STANDARD, order 4 POST_ONLY) and its `mode` MARGIN apart, whatever number the rows and event 4 keep for a margin order (2 and 3).", M)
            .usual()
            .step("bob", mv("toMargin", 2, 1_000_000_000))
            .step("bob", order(1, 1, SELL, 5_000_000, p(801), 0))
            .same()
            .step("bob", cancel(1))
            .step("bob", order(1, 1, SELL, 5_000_000, p(801), 0))
            .wait(600)
            .step("carol", take(1, BUY, 8_000_000, ANY_BUY, 0))
            .step("bob", claim(2))
            .step("bob", order(1, 1, BUY, 14_000_000, p(780), 0))
            .step("bob", order(1, 1, BUY, 1_000_000, p(780), 0))
            .step("bob", order(1, 1, BUY, 1_000_000, p(776), 1))
            .done(),
    );
    out.push(
        s2("margin-rate", &["MG7"], "Interest by the second and the rate. Three hours with nothing lent: three steps of 5% of the rate down. A loan; one second later a poke charges one second of interest (event 11: `sd`, `earned` and `time`); 3,598 seconds later the hour's rest and a rate step. With the debt at its limit (set to 0.9% of the reserve) the rate takes its largest step UP each period whatever is lent. A day later, the limit back at its default, a second borrower's units are rounded against him, so the first owes no more for it.", M)
            .usual()
            .wait(3 * 3600)
            .step("carol", poke(1))
            .step("bob", mv("toMargin", 2, 500_000_000))
            .step("bob", sell_m(10_000_000))
            .step("carol", poke(1))
            .wait(3_598)
            .step("carol", poke(1))
            .step("ex", set_params(1, &[("debtLimitPpm", 9_000)]))
            .wait(3_600)
            .step("carol", poke(1))
            .step("ex", set_params(1, &[]))
            .wait(86_400)
            .step("dave", mv("toMargin", 2, 500_000_000))
            .step("dave", sell_m(3_333_333))
            .done(),
    );
    out.push(
        s2("margin-interest-share", &["MG7", "4b", "4c"], "WHO IS PAID THE INTEREST: the pool (the tested model books it to the pool's equity, outside the curve). A share's worth counts the interest charged so far as it counts the fee pot: after a year of interest on bob's loan, rule 4b's read answers less quote for a base atom than the reserves and pots alone would give, and dave's entry by rule 4c pays for his part of the interest into the fee pot. What a leaver is handed of it is not in this part.", M)
            .usual()
            .step("bob", mv("toMargin", 2, 1_000_000_000))
            .step("bob", sell_m(10_000_000))
            .wait(31_536_000)
            .step("carol", poke(1))
            .step("dave", proportion(1, 1, 100_000_000))
            .step("dave", enter_in(1, 1, 100_000_000, u64::MAX))
            .done(),
    );
    out.push(
        s2("margin-pool-before-trade", &["MG5"], "THE TESTS OF A LOAN READ THE POOL AS THE ACTION FOUND IT, before the action's own trade. A margin sale adds base to the pool and a margin purchase adds quote: read after the trade, the reserve of the token borrowed is the larger and the same loan passes with less behind it. Bob puts in ONE ATOM less quote than the least with which his margin sale of 20,000,000 base passes the opening test against the pool before the sale: `under the opening margin` (against the pool after the sale it would pass); with the atom it is taken. Then carol, with base, for a margin purchase of 20,000,000 base, which borrows quote: the same, on the other reserve. The script finds each least amount by the model and holds that the reading after the trade would have passed the refused one.", M)
            .usual()
            .then(|v| pool_before(v, "bob", 2, sell_m(20_000_000)))
            .then(|v| pool_before(v, "carol", 1, buy_m(20_000_000)))
            .done(),
    );
    out.push(
        s2("margin-order-fetches", &["MG6"], "WHAT A LOAN THAT RESTS WILL FETCH, AND A LOAN SPLIT BETWEEN WHAT TRADES AND WHAT RESTS (`margin::fetched_at`, `margin::loan_split`). Three margin orders at prices where the arithmetic does not come out even. (1) Bob's ask of 5,000,001 base at 100.875 rests on a loan of all of it: at that price it will sell for 504,375,100.875 quote, and what his position cost says 504,375,100, rounded DOWN (event 10). (2) Carol's bid for 1,000,001 base at 99.125 offers 99,125,099.125 quote, rounded up to 99,125,100, all of it lent: at that price they buy 1,000,001.0088 base, and her cost says 1,000,001, rounded DOWN. (3) Dave holds 100,000,000 quote in his margin row and bids for 6,000,001 base at 100.5, placed STANDARD: 2,490,663 are bought from the pool at once for 250,009,230 quote, fee inside, and 3,509,338 rest, offering 352,688,469. He lacks 502,697,699 and borrows them. HIS OWN 100,000,000 TRADE FIRST: of the loan 150,009,230 trade and 352,688,469 rest. The part that traded fetched floor(2,490,663 x 150,009,230 / 250,009,230) = 1,494,434 base and the part that rests will fetch 3,509,338: his cost says 5,003,772. (Planted, each seen in this file: a resting ask's loan rounded up, bob's cost 504,375,101; a resting bid's rounded up, carol's 1,000,002; the loan trading before the row's own funds, dave's 5,004,976; the whole loan counted to the part that rests, dave's 5,001,967.)", M)
            .usual()
            .step("bob", mv("toMargin", 2, 1_000_000_000))
            .step("bob", order(1, 1, SELL, 5_000_001, p(807), 1))
            .step("carol", mv("toMargin", 1, 20_000_000))
            .step("carol", order(1, 1, BUY, 1_000_001, p(793), 1))
            .step("dave", mv("toMargin", 1, 20_000_000))
            .step("dave", mv("toMargin", 2, 100_000_000))
            .step("dave", order(1, 1, BUY, 6_000_001, p(804), 0))
            .done(),
    );
    out.push(
        s2("margin-lent-out", &["MG1", "MG3"], "THE POOL'S ROW CANNOT PAY WHAT IT HAS LENT (`pool is lent out`). A group's capacity is set off (`stepCapPpm` 0), so that one loan can be half the pool. Bob's ask of 500,000,000 base rests on a loan of all of it, backed by 300,000,000,000 quote: the base leaves the pool's row for his order's level, and the row holds 500,000,000 where the pool's books say 1,000,000,000. Carol asks for a loan of 500,000,001, one atom more than the row holds: `pool is lent out`, before any test of her loan. For 500,000,000, which the row holds, the transfer could be made, and her loan is refused by its own test: `under the opening margin` (with the whole reserve lent nothing is left to buy the debt back from). (Planted: the row is not held to what it has; the ledger's own `insufficient funds` is met instead.)", M)
            .defaults(&[("stepCapPpm", 0)])
            .usual()
            .step("bob", mv("toMargin", 2, 300_000_000_000))
            .step("bob", order(1, 1, SELL, 500_000_000, p(801), 1))
            .step("carol", mv("toMargin", 2, 300_000_000_000))
            .step("carol", order(1, 1, SELL, 500_000_001, p(802), 1))
            .step("carol", order(1, 1, SELL, 500_000_000, p(802), 1))
            .done(),
    );
    out.push(far("margin-far-near-one", 1, "THE LADDER BEYOND THE TESTED ONE (the coordinator's decision of 20 Dec). A whole-unit token against one of 8 decimals at a price near 1: an atom of the one is 100,000,000 atoms of the other, outside the tested ladder's factor of 1,059. Bob owes base (step 1,888), carol owes quote (step -1,818): each is filed at the step at or under their collateral, by the tested recurrence carried on."));
    out.push(far("margin-far-atom-ratio", 33_333, "THE LADDER BEYOND THE TESTED ONE, far out: 3.3e12 atoms of the one token for an atom of the other, the atom ratio of tokens of 18 and 2 decimals at a price of 3,000 (Tokens allows at most 8 decimals, so the pair here is 0 and 8 decimals at 33,333). Bob owes base (step 2,936), carol owes quote (step -2,864)."));
    out
}

/// For `margin-pool-before-trade`: `who` puts in the margin row ONE ATOM less of
/// `token` than the least with which the margin take `trade` passes the tests of a
/// loan, and is refused; puts the atom in, and is taken. The least amount is found by
/// the model; the script holds too that the refused take WOULD pass with the pool
/// read after its own trade, so the file cannot lose its point unseen.
fn pool_before(v: &V, who: &'static str, token: u32, trade: Step) -> Vec<(&'static str, Step)> {
    use crate::fault::{Fault, Faults};
    let (m, now) = (v.model(), v.clock);
    let act = |s: &Step| crate::vector::action(s.0, &s.1).expect("an action");
    let with = |c: u64| {
        m.step(now, who, &act(&mv("toMargin", token, c)))
            .expect("the move")
            .0
    };
    let passes = |c: u64| with(c).step(now, who, &act(&trade)).is_ok();
    let (mut short, mut enough) = (1u64, 1u64 << 43);
    assert!(!passes(short) && passes(enough), "no least amount");
    while enough - short > 1 {
        let mid = short + (enough - short) / 2;
        if passes(mid) {
            enough = mid;
        } else {
            short = mid;
        }
    }
    let before = with(short);
    assert_eq!(
        before.step(now, who, &act(&trade)).err().as_deref(),
        Some(crate::margin::text::UNDER_OPENING)
    );
    let mut after = before.clone();
    after.faults = Faults::one(Fault::MgPoolAfterTrade);
    assert!(
        after.step(now, who, &act(&trade)).is_ok(),
        "read after the trade, the pool refuses the same take: the two readings do not differ here"
    );
    vec![
        (who, mv("toMargin", token, short)),
        (who, trade.clone()),
        (who, mv("toMargin", token, 1)),
        (who, trade),
    ]
}

// ----- rules 20 and 21 ----------------------------------------------------------

fn bits_and_params() -> Vec<(String, Value)> {
    let mut out = vec![];
    let mut v = s2("open-bits-each", &["20"], "Rule 20 on a build that has MARGIN (1), BAND (2) and QUEUE (32): only `ex`; each bit the build lacks is `not built` (4, 8, 16, 64, 128, 256, 512; 1024, which is no part; and a bit it lacks beside ones it has); MARGIN alone is `missing part` (it needs BAND); each bit it has opens (event 17 says `open` and `built`); BAND, QUEUE and MARGIN are never cleared once set (`missing part`); the same bits again are accepted.", 0)
        .step("bob", set_open(2));
    for part in [4, 8, 16, 64, 128, 256, 512, 1024, 34 | 4, 1] {
        v = v.step("ex", set_open(part));
    }
    for bits in [0, 2, 0, 32, 34, 2, 32, 34, 35, 34, 35] {
        v = v.step("ex", set_open(bits));
    }
    out.push(v.done());

    out.push(
        s2("open-bits-closed-texts", &["20", "5", "9", "12"], "Every closed part's refusal text this build can give. With nothing open: `claimExit` and `cancelExit` answer `not open`; `exitPool` is stage 1's rule 5 (paid at once); a take is not bounded by any band (it moves the pool 10% in one leg, `stopped` 0). `poke` needs no part. Everything of margin answers stage 1's `margin not open` (rule 12, and the `mode` of rules 6 and 9), before and after BAND and QUEUE are opened: bit 1 stays closed.", 0)
            .usual()
            .step("bob", margin("toMargin"))
            .step("bob", margin("toSpot"))
            .step("bob", take_as(1, 1, BUY, 1000, ANY_BUY, 0))
            .step("bob", order(1, 1, BUY, 1000, p(790), 0))
            .step("alice", claim_exit(1))
            .step("alice", cancel_exit(1))
            .step("alice", exit(1, 1_000_000, (0, 0)))
            .step("bob", take(1, BUY, 46_000_000, ANY_BUY, 0))
            .step("carol", poke(1))
            .step("ex", set_open(BAND | QUEUE))
            .step("bob", margin("toMargin"))
            .step("bob", take_as(1, 1, BUY, 1000, ANY_BUY, 0))
            .step("bob", order(1, 1, BUY, 1000, p(790), 0))
            .done(),
    );

    out.push(
        s2("params-set", &["21", "P", "C1", "3"], "Rule 21: only `ex`; `no market`; a market's params change and event 16 says all of them; market 0 sets the defaults, which the next `createMarket` copies (its events 16 and 8 come after its event 0). C1 runs FIRST with the old values: bob moves the pool, ten minutes pass, and the `setParams` that shortens `slow_window` to 60 s moves the average over those ten minutes by the old window of 600 s (event 8), not the new one.", BAND)
            .usual()
            .step("bob", set_params(1, &[]))
            .step("ex", set_params(9, &[]))
            .step("ex", set_params(1, &[("speedPpm", 20_000), ("exitRatePpm", 100_000)]))
            .step("ex", set_params(0, &[("slowWindow", 300), ("exitGapCap", 300)]))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .step("bob", take(1, BUY, 5_000_000, ANY_BUY, 0))
            .wait(600)
            .step("ex", set_params(1, &[("slowWindow", 60)]))
            .wait(600)
            .step("carol", poke(1))
            .done(),
    );

    // Rule 21's conditions, one step inside and one outside each.
    let ok: &[&[(&str, u64)]] = &[
        &[("slowWindow", 1), ("exitDay", 1), ("exitGenerationsMax", 1)],
        &[("exitGenerationsMax", 32)],
        &[("exitRatePpm", 1_000_000)],
        &[("surchargeCapPpm", 500_000), ("deviationFloorPpm", 0)],
        &[("speedPpm", 0), ("exitRatePpm", 0), ("exitGapCap", 0)],
    ];
    let bad: &[(&str, u64)] = &[
        ("slowWindow", 0),
        ("exitDay", 0),
        ("exitRatePpm", 1_000_001),
        ("exitGenerationsMax", 0),
        ("exitGenerationsMax", 33),
        ("surchargeCapPpm", 500_001),
    ];
    let mut v = s2(
        "params-bad-each",
        &["21", "P"],
        "Rule 21's `bad params`, each condition this build asks one step outside (refused) and at its edge (accepted), on the defaults (market 0): `slow_window` and `exit_day` at least 1; `exit_rate_ppm` at most 1,000,000; `exit_generations_max` from 1 to 32; `surcharge_cap_ppm` at most 500,000. `speed_ppm` 0 (the band off), a rate of 0, a gap cap of 0 and a deviation floor of 0 are taken.",
        0,
    );
    for fields in bad {
        v = v.step("ex", set_params(0, &[*fields]));
    }
    for fields in ok {
        v = v.step("ex", set_params(0, fields));
    }
    out.push(v.done());
    out
}

// ----- 2b: the clock and the band ---------------------------------------------------

fn clock_and_band() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("clock-average", &["C1", "C2", "19", "3"], "C1 and C2. `createMarket` starts the average at the pool's price (event 8: `slow` = lq << 16). Bob's take a second later runs the clock step first: the average is fed the price the LAST action of an earlier block left, which is still the starting price, so `slow` stays and only `time` moves; the take then moves the pool. Carol's take ten seconds later feeds the average the price bob left, before her own trade. A second action in the same block runs no clock step (no event 8). Then `poke` after 1 s, after 600 s (the window) and after a year: the average ends exactly at the pool's price. The two reserves at which the pool stops (`sellLimit`, `buyLimit`) are in the final answers.", BAND)
            .usual()
            .step("bob", take(1, BUY, 5_000_000, ANY_BUY, 0))
            .wait(10)
            .step("carol", take(1, BUY, 3_000_000, ANY_BUY, 0))
            .same()
            .step("dave", poke(1))
            .step("dave", poke(1))
            .wait(600)
            .step("dave", poke(1))
            .wait(31_536_000)
            .step("dave", poke(1))
            .step("dave", poke(9))
            .done(),
    );

    out.push(
        s2("clock-first-sample", &["C2", "3"], "THE FIRST SAMPLE OF A MARKET MADE BETWEEN TWO WHOLE SAMPLES, and the deviation's three figures in event 8 (`variance`, `sample`, `sum`). The coordinator's ruling of 20 Dec (not the tested model's, whose clock starts at 0, and not the owner's words; told to the owner): the running sum starts as if the pool had stood at its first price since the sample began. Chain time is cut in samples of 300 s. Alice makes the market at 1,190, ten seconds before the sample's end at 1,200: `sum` is 290 times the price's logarithm 28,535,145,055, that is 8,275,192,065,950; no variance; the last sample is the price. Bob's take at 1,195 runs the clock step first (`sum` 8,417,867,791,225, 295 seconds of the first price) and moves the price. Dave's poke at 1,200 ends the sample: `sample` 28,536,180,366 is the price weighted by the seconds it stood (295 at the first, 5 at the second), the variance 89,322,405,560 is a twelfth of the square of that small change, and one deviation is at its floor, 15,490,000 (0.25% of the price). His poke at 1,500 ends the next sample at the price bob left: `sample` 28,597,263,761, variance 311,013,640,932,265, one deviation 61,091,437 (the final answers; nearly 1% of the price). A build that starts the sum at nothing reads a first sample of 952,206,813, thirty times too low, and one deviation of 27,582,938,241, the price 86 times over, which the variance then loses only a twelfth of each sample.", BAND)
            .at(1_190)
            .usual()
            .wait(5)
            .step("bob", take(1, BUY, 5_000_000, ANY_BUY, 0))
            .wait(5)
            .step("dave", poke(1))
            .wait(300)
            .step("dave", poke(1))
            .done(),
    );

    // The logarithm, the power and the average through what a driver can see.
    let mut v = s2("clock-gaps", &["C2", "9b"], "`log2_q32`, `pow_q64`, `ema` and `exp2_int` as a service shows them: three markets of very different prices and sizes (100 at precision 4; 140 with a base of precision 0; 0.0000225 with a base of precision 8), each pushed to its limit, then the clock stepped over gaps of 1, 2, 3, 7, 59, 60, 61, 599, 600, 601, 3,600, 86,400, 1,000,000 seconds and a year, with a push back to the limit in between. Every event 8 pins the average; the final answers pin the two reserves at which the pool stops (`sellLimit`, `buyLimit`). (The functions on the paper model's own inputs: vectors/clock-functions.txt, held by the model's tests/clock.rs.)", BAND)
        // (Takes under the default least take are part of this script: it plays at 1.)
            .min_take(1)
            .people()
        .token(3, 0)
        .token(4, 8)
        .fund("alice", 3, 1_000_000_000)
        .fund("alice", 4, 1_000_000_000_000)
        .fund("bob", 3, 1_000_000_000)
        .fund("bob", 4, 1_000_000_000_000)
        .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
        .same()
        .step("alice", create(3, 2, 50_000, 7_000_000, 3000))
        .same()
        .step("alice", create(4, 1, 4_000_000_000, 90_000, 0));
    for (i, gap) in [
        1u32, 2, 3, 7, 59, 60, 61, 599, 600, 601, 3_600, 86_400, 1_000_000, 31_536_000,
    ]
    .into_iter()
    .enumerate()
    {
        let side = if i % 3 == 2 { SELL } else { BUY };
        let any = if side == BUY { ANY_BUY } else { ANY_SELL };
        v = v
            .wait(gap)
            .step("bob", take(1, side, 400_000_000, any, 0))
            .same()
            .step("bob", take(2, side, 20_000, any, 0))
            .same()
            .step("bob", take(3, side, 2_000_000_000, any, 0));
    }
    out.push(v.done());

    out.push(
        s2("band-edge", &["9b", "I14", "9"], "9b in the tested form, one atom either side. The limit is a RESERVE: a buy stops where the quote reserve reaches the square root of the kept product times the slow average times e^(speedPpm / 10^6), a sell where the base reserve reaches the same with the average turned over; at the default 50,000 the pool's price stops 5.127% over the average and 4.877% under it. For the usual pool at its starting price that is 102,531,376,354 quote and 1,025,313,763 base (`buyLimit`, `sellLimit` in the final answers). Markets 1 and 2 are the same pool (fees 1,000 and 1,001 ppm). The largest buy whose cost leaves the quote reserve at or under the limit is 24,688,797 base (2,531,376,337 quote; one base atom more would cost 2,531,376,442). In market 1 a take of exactly that fills whole and pays its cost (`stopped` 0; the reserve ends 17 atoms under the limit). In market 2 a take of one atom more is cut by the limit: it gets the same 24,688,797 base, pays what takes the quote reserve to the limit exactly, 2,531,376,354, and the atom is returned (`stopped` 3: the limit left pool trade undone). A second buy in the same block finds the pool at its limit: `nothing done`, in market 1 too (one base atom costs more than the 17 quote atoms of room). Markets 3 and 4 the same for a sell: 25,313,763 base takes the base reserve to the limit exactly. A sell from the upper limit, toward the average, trades.", BAND)
            // (Takes under the default least take are part of this script: it plays at 1.)
            .min_take(1)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1002))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1003))
            .step("bob", take(1, BUY, BAND_BUY, ANY_BUY, 0))
            .same()
            .step("bob", take(2, BUY, BAND_BUY + 1, ANY_BUY, 0))
            .same()
            .step("bob", take(2, BUY, 1, ANY_BUY, 0))
            .same()
            .step("bob", take(1, BUY, 1, ANY_BUY, 0))
            .same()
            .step("bob", take(3, SELL, BAND_SELL, ANY_SELL, 0))
            .same()
            .step("bob", take(4, SELL, BAND_SELL + 1, ANY_SELL, 0))
            .same()
            .step("bob", take(4, SELL, 1, ANY_SELL, 0))
            .same()
            .step("bob", take(2, SELL, 1000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("band-level-beyond", &["9b", "I14", "9", "6"], "9b bounds the pool leg ONLY. Carol's ask at 106 and dave's bid at 94 lie beyond the limit (105.127 and 95.123 at the default 50,000). Bob's buy takes the pool to its limit (the quote reserve at 102,531,376,354 exactly) and then fills carol's ask at 106 whole; what is left cannot trade with the pool and is returned (`stopped` 3). In market 2 the same on the sell side through dave's bid. ", BAND)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("carol", post(1, SELL, 5_000_000, p(848)))
            .step("dave", post(2, BUY, 5_000_000, p(752)))
            .step("bob", take(1, BUY, 40_000_000, ANY_BUY, 0))
            .step("bob", take(2, SELL, 40_000_000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("band-beyond-toward", &["9b", "I14", "21", "C2"], "A pool beyond its limit trades only toward the average. Bob takes the pool to the limit, 5.127% above the average; `ex` then narrows the limit to 1.005% (`speed_ppm` 10,000), which leaves the pool beyond it. A buy does nothing (`nothing done`). A sell trades, toward the average, and is itself stopped where the base reserve reaches the lower limit (1,005,012,254, 0.995% under the average): `stopped` 3. Ten minutes later the average has moved toward the pool and the same sell trades again.", BAND)
            .usual()
            .step("bob", take(1, BUY, 40_000_000, ANY_BUY, 0))
            .same()
            .step("ex", set_params(1, &[("speedPpm", 10_000)]))
            .same()
            .step("bob", take(1, BUY, 1000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, SELL, 200_000_000, ANY_SELL, 0))
            .same()
            .step("bob", take(1, SELL, 1000, ANY_SELL, 0))
            .wait(600)
            .step("bob", take(1, SELL, 200_000_000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("band-follows-average", &["9b", "C2", "I14"], "The limit is measured from the AVERAGE, not from the pool. Bob buys to the limit; a second buy in the block is `nothing done`. A minute later the average has moved a tenth of the way toward the pool and a buy trades that much further (2,319,283 base); after a day the average is at the pool's price and a buy trades a whole limit further (24,022,000 base).", BAND)
            .usual()
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .wait(60)
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .wait(86_400)
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .done(),
    );

    out.push(
        s2("band-enter-and-order", &["9b", "4", "6", "I14"], "9b on every pool leg, not only a take's. Bob enters the pool with base alone: the conversion sells base to the pool only as far as the limit (25,313,763 base: the base reserve at 1,025,313,763 exactly), the entry takes what proportion that leaves, and the rest of his base is returned. Carol's limit order far above the market buys from the pool to the limit (she pays what takes the quote reserve there, 2,531,376,354) and its remainder, which would cross the pool's price, is returned (stage 1's rule for a remainder; the limit does not make it rest).", BAND)
            .usual()
            .step("bob", enter(1, 400_000_000, 0, 0))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("carol", limit(2, BUY, 100_000_000, p(896)))
            .done(),
    );

    out.push(
        s2("band-speed-zero", &["9b", "P"], "`speed_ppm` 0 is the limit switched off for that market: with the protections open a take moves the pool's price 10% in one leg (`stopped` 0), and `sellLimit` and `buyLimit` answer 0. (`config.params` sets the defaults a new market copies.)", BAND)
            .defaults(&[("speedPpm", 0)])
            .usual()
            .step("bob", take(1, BUY, 46_000_000, ANY_BUY, 0))
            .done(),
    );
    out
}

// ----- part 1 (c): the surcharge by bands, its pot, event 9 -------------------------------

/// Two takes the service's builder found no file for (20 Dec): an order resting past the
/// pool's stop, and a take the level limit ends.
fn found_by_the_service() -> Vec<(String, Value)> {
    let two_asks = |v: V| {
        v.usual()
            .step("carol", post(1, SELL, 1_000_000, p(808)))
            .step("carol", post(1, SELL, 1_000_000, p(816)))
            .step("bob", take(1, BUY, 13_000_000, ANY_BUY, 0))
            .done()
    };
    vec![
        s2("band-level-past-stop", &["9b", "I14", "9"], "Found by the service's builder (a fault planted there that every file passed): AN ORDER RESTING PAST THE POOL'S STOP. Carol's ask at 110 and dave's bid at 90 rest further out than the pool goes in a take: its limit is at 105.127 and 95.123 (the default 50,000), and near the limit the pool charges up to 3% on top, so an order within about 8% of the average is handed over BEFORE the pool stops (`band-level-beyond`, orders at 106 and 94) and one further out only after. Bob's buy of 40,000,000 takes the pool to its limit, to the atom the take `band-beyond-toward` begins with (24,688,797 base for 2,531,376,354, fee 61,303,008 of which 58,710,334 surcharge; the quote reserve at 102,531,376,354), and THEN carol's ask whole with the pool standing there: 5,000,000 for 550,000,000 and the market's fee on it, 550,551. The take says 29,688,797 base for 3,081,376,354, fee 61,853,559, levels 1, `stopped` 3; the other 10,311,203 cannot be bought. In market 2 (fee 1,001) the same on the sell side: the pool takes 25,313,763 base (its base reserve at 1,025,313,763) for 2,468,879,665, then dave's bid whole, 5,000,000 for 450,000,000: 30,313,763 base for 2,918,879,665, levels 1, `stopped` 3.", BAND)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("carol", post(1, SELL, 5_000_000, p(880)))
            .step("dave", post(2, BUY, 5_000_000, p(720)))
            .step("bob", take(1, BUY, 40_000_000, ANY_BUY, 0))
            .step("bob", take(2, SELL, 40_000_000, ANY_SELL, 0))
            .done(),
        two_asks(s2("stopped-level-limit", &["9"], "Found by the service's builder (a fault planted there that every file passed): A TAKE THE LEVEL LIMIT ENDS WITH BASE LEFT says `stopped` 1. The protections are closed, the configuration allows two levels a take (`max_levels` 2), carol's asks of 1,000,000 rest at 101 and at 102. Bob's buy of 13,000,000 takes the pool up to 101 (its base reserve at 995,037,191), the first ask, the pool up to 102 (990,147,543), the second ask, and ends there: 11,852,457 of the 13,000,000 for 1,198,049,382 (995,049,382 to the pool, 203,000,000 to carol), fee 1,199,252, levels 2, `stopped` 1. The other 1,147,543 are not bought.", 0).max_levels(2)),
        two_asks(s2("stopped-level-limit-enough", &["9"], "The take of `stopped-level-limit` with the 32 levels a configuration begins with: after the second ask the pool goes on (its base reserve to 989,000,000) and the take is whole: 13,000,000 for 1,315,234,581, fee 1,316,555, levels 2, `stopped` 0. The level limit is this model's own rule (stage 1's): the tested model has none, and it is this take, at 32 levels and on the tested model's own pool, that the judge runs beside it (`tested/tested-two-orders-on-the-way`).", 0)),
    ]
}

/// Part 1 (d): the grid far from the slow average.
fn grid() -> Vec<(String, Value)> {
    vec![
        s2("grid-far", &["9b"], "Part 1 (d), THE GRID FAR FROM THE AVERAGE (the tested model's). An order's price has a ten-bit mantissa. Within 1% of the slow average it may use all ten bits; one fewer for each doubling of the distance (over 1%: nine, over 2%: eight, over 4%: seven, over 8%: six, over 16%: five), never under four. A price that may have b bits has a mantissa whose last 10 - b bits are zero. The average is 100. (1) Carol's ask at 100.125 (mantissa 801, odd) rests: 0.125% away. (2) Her ask at 105.5 (844) is refused: 5.5% away a price may have seven bits, and 844 is not a multiple of 8. (3) At 106 (848) it rests. (4) Dave's bid at 94.5 (756), 5.5% under, is refused; (5) so is his limit order at that price, which could trade first: the price is asked before anything else is done with the order; (6) at 94 (752) his bid rests.", BAND)
            .usual()
            .step("carol", post(1, SELL, 1_000_000, p(801)))
            .step("carol", post(1, SELL, 1_000_000, p(844)))
            .step("carol", post(1, SELL, 1_000_000, p(848)))
            .step("dave", post(1, BUY, 1_000_000, p(756)))
            .step("dave", limit(1, BUY, 1_000_000, p(756)))
            .step("dave", post(1, BUY, 1_000_000, p(752)))
            .done(),
        s2("grid-from-the-average", &["9b", "C2"], "Part 1 (d), the grid's distance is measured from the SLOW AVERAGE, not from the pool. (1) Bob's buy takes the pool's price to 104.12 in one block; the average is still 100. (2) Carol's ask at 105.5 is 1.3% from the pool but 5.5% from the average: refused.", BAND)
            .usual()
            .step("bob", take(1, BUY, 20_000_000, ANY_BUY, 0))
            .same()
            .step("carol", post(1, SELL, 1_000_000, p(844)))
            .done(),
        s2("grid-closed", &["9b"], "Part 1 (d), the grid belongs to bit 2: in a market whose protections are closed an ask at 105.5 rests as in stage 1.", 0)
            .usual()
            .step("carol", post(1, SELL, 1_000_000, p(844)))
            .done(),
    ]
}

fn surcharge() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("surcharge-buy", &["9b", "9", "C2"], "Part 1 (c), THE SURCHARGE BY BANDS, a buy. Far from the slow average a pool leg pays more than the market's fee. Within one deviation of the average (here the deviation is at its floor, 0.25% of the price) it pays the fee alone; beyond, the reserve of the token handed in is cut in bands, four to a deviation, each with its rate: the fee and a surcharge that doubles with every deviation further out, together at most `surchargeCapPpm` (30,000). A leg ends where its band ends and the next goes on at the next band's rate; each pays `ceil(part * rate / (1,000,000 - rate))` on top, of which `floor(that * feePpm / rate)` is the market's and goes to the fee pot, the rest to the surcharge pot. (1) Bob buys 4,000,000 base: the quote reserve goes from 100,000,000,000 to 100,401,606,426, through the fee's own stretch and nine bands with a surcharge (the first begins at 100,125,071,528); he pays 401,606,426 and 841,448 on top: 402,446 to the fee pot and 439,002 to the surcharge pot. The answer's `fee` is all of it, `surcharge` its part; event 9 says the pot, right after event 1. (2) In the same block 100,000 base more, from further out: 52,391 on top of 10,081,495, of it 42,258 surcharge. (3) A sell, toward the average: the fee alone (1,002 base on 1,000,000). (4) Ten minutes later the average has followed the pool and the deviation has grown: a buy of 1,000,000 pays the fee alone (100,825).", BAND)
            .usual()
            .step("bob", take(1, BUY, 4_000_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, BUY, 100_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, SELL, 1_000_000, ANY_SELL, 0))
            .wait(600)
            .step("bob", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .done(),
    );
    out.push(
        s2("surcharge-sell", &["9b", "9"], "Part 1 (c), the surcharge by bands, a sell: the same bands over the BASE reserve (the first with a surcharge begins at 1,001,250,715). (1) Bob sells 4,000,000 base: 8,341 base on top, 4,008 to the fee pot and 4,333 to the surcharge pot. (2) 100,000 more in the block: 506 on top, 406 of it surcharge. (3) A buy back, toward the average: the fee alone (99,384 quote).", BAND)
            .usual()
            .step("bob", take(1, SELL, 4_000_000, ANY_SELL, 0))
            .same()
            .step("bob", take(1, SELL, 100_000, ANY_SELL, 0))
            .same()
            .step("bob", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .done(),
    );
    out.push(
        s2("surcharge-cap", &["9b", "9", "6", "I14"], "Part 1 (c), the surcharge to its cap, an order on the way, and a limit order's pool leg. (1) Carol's ask of 2,000,000 at 101 rests. (2) Bob buys 40,000,000: the pool sells 24,688,797 base through every band (30,000 ppm, the cap, from the quote reserve 100,721,300,879 on) as far as the limit; carol's ask is filled on the way at the market's fee alone (an order's fill never pays a surcharge); 26,688,797 base in all for 2,733,376,354 quote and 61,505,211 on top, 58,710,335 of it surcharge; the rest of his amount is returned (`stopped` 3). (3) Dave's limit order sells 60,000,000 at 90 or better: its pool leg goes toward the average at the fee alone, then beyond it through the bands of the other side down to the lower limit: 49,959,842 base and 637,686 base on top, 587,094 of it surcharge (a limit order's answer has `fee` alone; event 9 says the pot); the remainder, which would cross, is returned.", BAND)
            .usual()
            .step("carol", post(1, SELL, 2_000_000, p(808)))
            .step("bob", take(1, BUY, 40_000_000, ANY_BUY, 0))
            .step("dave", limit(1, SELL, 60_000_000, p(720)))
            .done(),
    );
    out.push(
        s2("surcharge-pot-shares", &["4", "4b", "4c"], "Part 1 (c), THE SURCHARGE POT IN A SHARE'S WORTH: every rule that reads or moves a fee pot for a share does the same to the surcharge pot, each pot rounded by itself. (1) Bob's buy of 10,000,000 base leaves 13,228,906 quote in the surcharge pot and 1,024,349 in the fee pot. (2) The read for 1,000,000 base answers 102,044,803 quote: 1,000,000 base buy 1,010,101 of the 1,000,000,000 shares, and those owe their part of the quote reserve (102,030,405), of the fee pot (1,035) and of the surcharge pot (13,363), each rounded up by itself. (3) Carol enters with 1,000,000 base in proportion: 1,010,101 shares; of her 102,044,803 quote 13,363 pay for her part of the surcharge pot (13,228,906 to 13,242,269; event 9). (4) Alice leaves with 500,000,000 of the 1,001,010,101 shares (the exit queue is not open in this market, she leaves at once): she is paid her part of the reserve, of the fee pot and of the surcharge pot, each rounded down by itself; the pot falls to 6,627,816.", BAND)
            .usual()
            .step("bob", take(1, BUY, 10_000_000, ANY_BUY, 0))
            .same()
            .step("erin", proportion(1, 1, 1_000_000))
            .same()
            .step("carol", enter_in(1, 1, 1_000_000, u64::MAX))
            .same()
            .step("alice", exit(1, 500_000_000, (0, 0)))
            .done(),
    );
    out.push(
        s2("surcharge-pot-queue", &["18", "18s", "I12"], "Part 1 (c), the surcharge pot and the exit queue. (1) Bob's buy leaves 13,228,906 quote in the surcharge pot. (2) Alice asks to leave with half the pool's shares. (3) Ten minutes later a `poke`'s clock step retires 347,222 shares: the slice puts aside for her their part of the reserve, of the fee pot AND of the surcharge pot (13,228,906 to 13,224,313: 18s and I12 hold for it as for the fee pot). (4) Ten minutes later the next slice. (5) She claims what the two slices put aside.", BAND | QUEUE)
            .usual()
            .step("bob", take(1, BUY, 10_000_000, ANY_BUY, 0))
            .step("alice", exit(1, 500_000_000, (0, 0)))
            .wait(600)
            .step("bob", poke(1))
            .wait(600)
            .step("bob", poke(1))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );
    out.push(
        s2("surcharge-enter-conversion", &["4", "9b"], "Part 1 (c), the conversion of a one-sided entry is a pool leg like a take's: it pays the rate of each band it crosses. (1) Bob enters with 3,000,000,000 quote alone: the conversion buys 14,531,782 base for 1,474,606,866 quote, away from the average and through the bands: `fee` 28,619,416, the surcharge in it (the answer has no part for it; event 9 says the pot, which also holds what his new shares paid for their part of it). (2) Carol enters with 30,000,000 base alone: her conversion sells toward the average and pays the market's fee alone (14,899 base).", BAND)
            .usual()
            .step("bob", enter(1, 0, 3_000_000_000, 0))
            .step("carol", enter(1, 30_000_000, 0, 0))
            .done(),
    );
    out.push(
        s2("surcharge-hand-over", &["9", "9b"], "Part 1 (c), THE HAND-OVER THAT KNOWS THE FEE (the tested model's). An order's fill pays the market's fee alone; where the pool's band charges more, the pool is left for the order earlier: once the pool's price with its band's rate is no better than the order's price with the market's fee. For an ask at `p` that is the base reserve `isqrt(floor(floor(K / p) * (1,000,000 - feePpm) / (1,000,000 - rate))) + 1`, never under the hand-over by the price alone. (1) Carol's ask of 2,000,000 at 101 rests. (2) Bob buys 4,500,000: the pool sells 3,465,386 base, as far as the base reserve 996,534,614, where its band charges 4,000 ppm: isqrt(floor(990,099,009,900,990,099 * 999,000 / 996,000)) + 1. The other 1,034,614 come from carol's ask at 101 and the market's fee. By the price alone the pool would sell down to the reserve 995,037,191: all 4,500,000 through the pool, at up to 8,000 ppm, and carol not reached.", BAND)
            .usual()
            .step("carol", post(1, SELL, 2_000_000, p(808)))
            .step("bob", take(1, BUY, 4_500_000, ANY_BUY, 0))
            .done(),
    );
    out.push(
        s2("surcharge-hand-over-bid", &["9", "9b"], "Part 1 (c), the hand-over that knows the fee, a sell before a bid: the quote reserve `isqrt(floor(floor(K * p) * (1,000,000 - feePpm) / (1,000,000 - rate))) + 1`. (1) Carol's bid for 2,000,000 at 99 rests. (2) Bob sells 4,500,000: the limit is the quote reserve 99,648,478,549 (the band charges 4,000 ppm), so the pool buys 3,527,615 base, up to the base reserve ceil(K / limit) = 1,003,527,615; the other 972,385 go to carol's bid at 99.", BAND)
            .usual()
            .step("carol", post(1, BUY, 2_000_000, p(792)))
            .step("bob", take(1, SELL, 4_500_000, ANY_SELL, 0))
            .done(),
    );
    out.push(
        s2("surcharge-enter-hand-over", &["4", "9b"], "Part 1 (c), the conversion of a one-sided entry is handed over to an order by the same rule as a take. (1) Carol's ask of 2,000,000 at 101 rests. (2) Bob enters with 1,000,000,000 quote alone: the conversion buys 3,465,386 base from the pool, as far as the base reserve 996,534,614 (`surcharge-hand-over`'s figure), and the other 1,499,988 from carol's ask; 4,965,374 base go in with the quote left.", BAND)
            .usual()
            .step("carol", post(1, SELL, 2_000_000, p(808)))
            .step("bob", enter(1, 0, 1_000_000_000, 0))
            .done(),
    );
    out.push(
        s2("surcharge-fee-over-cap", &["9b", "P"], "A MARKET WHOSE FEE IS OVER THE CAP (the owner, 22 Dec: \"a trade never pays less than the market's fee. Wherever the fee is under the cap this is the same as tested.\"). What a pool leg pays is THE LARGER OF THE MARKET'S FEE AND (fee plus surcharge, held to `surchargeCapPpm`). Here the fee is 50,000 ppm and the cap the default 30,000: fee and surcharge held to the cap would be 30,000, under the fee, so every pool leg pays the fee, 50,000 ppm, at any distance from the average, and no part of it is surcharge. (1) A buy of 1,000,000 base from the average, AWAY from it: 5,268,427 on top of 100,100,101 quote (50,000 ppm of the 105,368,528 bob hands over), all of it to the fee pot. (The tested figure alone, `min(fee + surcharge, cap)`, charged 3,095,880 here: the cap, less than the fee.) (2) A sell of 500,000 back, TOWARD the average, pays the fee as it always did: 26,316 on top of 500,000 base. (3) 10,000,000 base more, far out (the quote reserve at 101,061,141,991, 1.06% over the average, where a market at the usual fee has long been at its cap): the fee still, 53,216,684 on top of 1,011,116,978, and the surcharge pot stays empty. A cap set under a market's fee, 0 included, gives the fee in the same way: `surcharge-cap-under-fee`.", BAND)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 50_000))
            .step("bob", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, SELL, 500_000, ANY_SELL, 0))
            .same()
            .step("bob", take(1, BUY, 10_000_000, ANY_BUY, 0))
            .done(),
    );
    out.push(
        s2("surcharge-cap-under-fee", &["9b", "21", "P"], "A CAP SET UNDER THE MARKET'S FEE GIVES THE FEE, 0 included (the owner, 22 Dec: \"a trade never pays less than the market's fee\"; what a pool leg pays is the larger of the market's fee and (fee plus surcharge, held to `surchargeCapPpm`)). The usual market, fee 1,000 ppm. (1) `ex` sets the market's `surchargeCapPpm` to 0 (rule 21 accepts it: the cap has no least). (2) Bob buys 1,000,000 base from the average, AWAY from it: 100,201 on top of 100,100,101 quote, the market's fee (1,000 ppm of the 100,200,302 he hands over). (The tested figure alone charged nothing on top here: fee and surcharge held to a cap of 0.) (3) 10,000,000 base more, far out: the fee still, 1,013,148 on top of 1,012,134,480, and no surcharge: with the cap under the fee there is none in this market. (4) A sell of 500,000 back toward the average: the fee, 501 base. The same in a market whose fee is over the default cap: `surcharge-fee-over-cap`.", BAND)
            .usual()
            .step("ex", set_params(1, &[("surchargeCapPpm", 0)]))
            .same()
            .step("bob", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, BUY, 10_000_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, SELL, 500_000, ANY_SELL, 0))
            .done(),
    );
    out
}

/// 9b's limit on the usual pool at its starting price (tests/hand2.rs works both out again
/// with its own arithmetic): the quote reserve stops at 102,531,376,354 and the base reserve
/// at 1,025,313,763.
const BAND_BUY: u64 = 24_688_797;
const BAND_SELL: u64 = 25_313_763;

// ----- 2f: the exit queue -------------------------------------------------------------

fn queue() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("exit-queue-pin", &["18", "18s", "C5", "I5'", "I12", "I1'"], "Rule 18 and the pin of 18s. Alice asks to leave with 50,000,000 of the pool's 100,000,000 shares: they go SPOT -> QUEUE, generation 1 opens, nothing is paid. Ten minutes later a `poke` runs the slice: 50,000 ppm a day of 100,000,000 shares over 600 s is 34,722 shares (num = 3 * 10^15) and 19,200,000,000 is carried. One second later the carry shows: 58 shares, where whole shares a second with nothing carried would be 57. The slice sends no transfer; both reserves and both pots fall by the same part, so the price stays.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("bob", poke(1))
            .wait(600)
            .step("bob", poke(1))
            .step("bob", poke(1))
            .same()
            .step("bob", poke(1))
            .done(),
    );

    let mut v = s2("exit-queue-small-pool", &["18", "18s", "C5"], "The carried fraction ([model rep:L37]: with whole shares only, a small pool never paid). A pool of 1,000,000 shares pays 0.5787 of a share a second. Poked every second for twelve seconds it retires 0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0 shares: six, with 0.944 of a share carried (6.944 by the rate, which falls with the shares), where a slice that drops its fraction would retire none.", QUEUE).people().step("alice", create(1, 2, 1_000_000, 100_000_000, 1000)).step("alice", exit(1, 1000, (0, 0)));
    for _ in 0..12 {
        v = v.step("bob", poke(1));
    }
    out.push(v.done());

    let mut v = s2(
        "exit-queue-steps-equal",
        &["18s", "C5", "I12"],
        "600 steps of 1 s against one of 600 s. Markets 1 and 2 are the same pool of 100,000,000 shares with 50,000,000 waiting. Market 1 is poked every second for 600 seconds, market 2 once at the end. Market 2 retires 34,722. Market 1 retires 34,716: no fraction is lost to the steps (each second's remainder is carried), and the 6 shares of difference are the rule itself, which takes each slice from the shares the pool has THEN (`T` falls with every slice).",
        QUEUE,
    )
    .people()
    .step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1000))
    .same()
    .step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1001))
    .same()
    .step("alice", exit(1, 50_000_000, (0, 0)))
    .same()
    .step("alice", exit(2, 50_000_000, (0, 0)));
    for _ in 0..600 {
        v = v.step("bob", poke(1));
    }
    out.push(v.same().step("bob", poke(2)).done());

    out.push(
        s2("exit-queue-gap-cap", &["18s", "C5", "I12", "P"], "`exit_gap_cap`: after a quiet day one action pays 600 seconds' worth (34,722 shares), not the day's 5,000,000; the rest of the gap is lost to the queue. The next second pays one second's.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .wait(86_400)
            .step("bob", poke(1))
            .step("bob", poke(1))
            .done(),
    );

    out.push(
        s2("exit-queue-two-leavers", &["18", "18s", "18b", "I12"], "Two leavers, pro rata. Alice asks to leave with 30,000,000 shares; after one slice of 600 s bob, who entered the pool before, asks to leave with 10,000,000 and gets stake units at the queue's rate then (floor(shares * QS / QR), so his units stand for the same shares each as alice's). Two more slices are shared by stake. Both claim: each is paid floor(stake * (qacc - acc0) / 2^160) and burns the retired shares that are theirs; alice's second claim in the block is `nothing to claim`.", QUEUE)
            .queue_market()
            .step("bob", enter(1, 20_000_000, 2_000_000_000, 0))
            .step("alice", exit(1, 30_000_000, (0, 0)))
            .wait(600)
            .step("bob", exit(1, 10_000_000, (0, 0)))
            .wait(600)
            .step("carol", poke(1))
            .wait(600)
            .step("alice", claim_exit(1))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-queue-second-generation", &["18", "18s", "18b", "I5'", "I12"], "A second generation. Bob's 20,000 shares are retired whole by one slice (34,722 a slice of ten minutes are allowed): generation 1 closes with nothing waiting. Carol's request then opens generation 2 with `paid_at` at that moment and nothing carried. Bob asks to leave again without having claimed: what generation 1 paid him is moved to `owed` in his row, the row joins generation 2, and generation 1, now without rows, is swept (its event 12 says it is gone). His claim pays `owed` and what generation 2 has paid since, and burns the retired shares that are his: the 20,000 of generation 1 and his part of generation 2's.", QUEUE)
            .queue_market()
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .step("carol", enter(1, 1_000_000, 100_000_000, 0))
            .step("bob", exit(1, 20_000, (0, 0)))
            .wait(600)
            .step("dave", poke(1))
            .wait(100)
            .step("carol", exit(1, 500_000, (0, 0)))
            .wait(300)
            .step("bob", exit(1, 300_000, (0, 0)))
            .wait(600)
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-queue-floors", &["18s", "C5", "I6", "P"], "The floor. A pool of 10,100 shares (10,100 base, 2,070 quote) whose only holder asks to leave with all of them, at a rate that would let every waiting share go in one second (`exit_rate_ppm` 1,000,000, `exit_day` 1). The slice is cut to the most that leaves both reserves at stage 1's least, one atom of each: 10,099 of the 10,100 shares. What is cut waits, it is not lost: the queue keeps one share, and the next slice retires nothing while the pool stands at its floor. Carol's entry then lifts the pool (at the price it stands at, one base atom a quote atom: 410 of each for 410 shares, 1,590 base returned), and her new money nets the last waiting share at once. (Planted: a slice takes a reserve to nothing.)", QUEUE)
            .defaults(&[("exitRatePpm", 1_000_000), ("exitDay", 1)])
            .people()
            .step("alice", create(1, 2, 10_100, 2_070, 1000))
            .step("alice", exit(1, 10_100, (0, 0)))
            .step("bob", poke(1))
            .step("bob", poke(1))
            .step("carol", enter(1, 2_000, 410, 0))
            .step("bob", poke(1))
            .done(),
    );

    let mut v = s2(
        "exit-queue-late-joiner",
        &["18", "18s", "18b", "18c", "4n", "I12"],
        "Netting to one share, then a joiner (the set-up package A2 reported against the first text of rule 18, where `qacc` had 64 fraction bits: it left bob NO base and 99.8% of the quote for 70,809 retired shares). Alice asks to leave with 10,000,000 shares and in the same block enters with the value of 9,999,999: 4n retires all but ONE of her waiting shares, and the generation keeps `QS` = 10,000,000 * 2^32 units for `QR` = 1. Bob then asks to leave with 2,000,000 shares and gets 2,000,000 * 10,000,000 * 2^32 units, far under the bound of 2^112: he joins generation 1. Twenty slices of a minute retire 70,809 of the waiting shares. Each puts aside about 3,541 base and 354,100 quote and states them in `qacc` to 2^-160 of an atom per unit (the remainder is carried), so bob's claim pays his part by stake of ALL of it, 2,000,000 of every 2,000,001, short by under an atom a token: the set-up cost him nothing and gained alice nothing. He cancels: the shares still waiting come back. When alice's row, the last, goes, what is swept to the fee pot is the atoms the two floors left, no more.",
        QUEUE,
    )
    .queue_market()
    .step("bob", enter(1, 2_000_000, 200_000_000, 0))
    .step("alice", exit(1, 10_000_000, (0, 0)))
    .same()
    .step("alice", enter(1, 9_999_999, 999_999_900, 0))
    .same()
    .step("alice", claim_exit(1))
    .same()
    .step("bob", exit(1, 2_000_000, (0, 0)));
    for _ in 0..20 {
        v = v.wait(60).step("carol", poke(1));
    }
    out.push(
        v.same()
            .step("bob", claim_exit(1))
            .same()
            .step("bob", cancel_exit(1))
            .same()
            .step("alice", cancel_exit(1))
            .done(),
    );

    let mut v = s2(
        "exit-queue-last-joiner",
        &["18", "18s", "18b", "21", "I12"],
        "A joiner in the last hundredth of a percent of a generation, with a slice every second (honest use; under the first text of rule 18 such a joiner lost about a fifth of each slice to the fee pot). Alice asks to leave with 10,201,000 shares. With a fast rate (all shares in 100 s) one slice of ten seconds retires 10,200,000 of them, a tenth of the pool's 102,000,000: 1,000 wait, each standing for 10,201 times the units of a fresh share. The operator sets the rate back to 5% a day. Bob asks to leave with 2,000,000 shares and joins the generation at 2,000 times alice's remaining stake. Twenty slices of one second retire about 53 shares each, 53 base and 5,300 quote put aside a slice. Bob's claim pays his part by stake of each, 2,000 of every 2,001 units, short by under one atom a token for the whole of it.",
        QUEUE,
    )
    .defaults(&[("exitRatePpm", 1_000_000), ("exitDay", 100)])
    .queue_market()
    .step("bob", enter(1, 2_000_000, 200_000_000, 0))
    .step("alice", exit(1, 10_201_000, (0, 0)))
    .wait(10)
    .step("ex", set_params(1, &[]))
    .same()
    .step("bob", exit(1, 2_000_000, (0, 0)));
    for _ in 0..20 {
        v = v.step("carol", poke(1));
    }
    out.push(
        v.same()
            .step("bob", claim_exit(1))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );

    // Rule 18's bound, 2^112 stake units, needs a generation drained far: a
    // pool of 4 * 10^12 shares (one share an atom of each token) in which a
    // request of 2^40 shares is netted to one share by its own entry.
    const POOL: u64 = 4_000_000_000_000;
    const BIG: u64 = 40_000_000_000_000;
    const TWO40: u64 = 1 << 40;
    let big = |name: &str, rules: &[&str], note: &str| {
        let mut v = s2(name, rules, note, QUEUE).token(1, 4).token(2, 4);
        for who in ["alice", "bob", "carol"] {
            v = v.fund(who, 1, BIG).fund(who, 2, BIG);
        }
        v
    };
    // Alice's request of 2^40 shares, netted to one: `QS` = 2^72 for `QR` = 1.
    let drained = |v: V, market: u32| {
        v.step("alice", exit(market, TWO40, (0, 0)))
            .same()
            .step("alice", enter(market, TWO40 - 1, TWO40 - 1, 0))
    };

    let mut v = big(
        "exit-queue-bound",
        &["18", "18s", "18b", "4n", "I12"],
        "Rule 18's bound, one share either side. A generation takes a request only while its stake units stay under 2^112 (then what a slice cannot state in `qacc`, which counts 2^-160 of an atom per unit, is under 2^-48 of an atom). Markets 1 and 2 are the same pool. In each alice asks to leave with 2^40 shares and nets all but one by her own entry: 2^72 units for one waiting share. Bob's request of 2^40 - 2 shares in market 1 gets (2^40 - 2) * 2^72 units: with alice's that is 2^112 - 2^72, under the bound, and he joins generation 1. His request of 2^40 - 1 shares in market 2 would make it 2^112 exactly: generation 1 is closed to joiners and his request opens generation 2, at 2^32 units a share. A minute later one slice is split over what waits: in market 2, alice's one share of generation 1 (the share a slice cannot split goes to the oldest generation) and the rest from generation 2. At the bound itself, in market 1, bob's claim still pays his part to the atom.",
    )
    .step("alice", create(1, 2, POOL, POOL, 1000))
    .same()
    .step("alice", create(1, 2, POOL, POOL, 1001))
    .same()
    .step("bob", enter(1, TWO40, TWO40, 0))
    .same()
    .step("bob", enter(2, TWO40, TWO40, 0));
    v = drained(v.same(), 1);
    v = drained(v.same(), 2);
    out.push(
        v.same()
            .step("bob", exit(1, TWO40 - 2, (0, 0)))
            .same()
            .step("bob", exit(2, TWO40 - 1, (0, 0)))
            .wait(60)
            .step("carol", poke(1))
            .same()
            .step("carol", poke(2))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("bob", claim_exit(2))
            .same()
            .step("alice", claim_exit(2))
            .done(),
    );

    let v = big(
        "exit-queue-busy",
        &["18", "18s", "21", "P", "I13"],
        "`exit queue busy`: the work of a slice is bounded by `exit_generations_max`, here 1. Alice's request is netted to one share, which leaves generation 1 closed to a joiner of 2^40 - 1 shares (rule 18's bound). Carol's small request still fits and joins it. Bob's does not fit and would open a second generation while shares wait in the first: refused in words, and nothing changes. A second later the slice retires what waits in generation 1 (the rate allows 2,912 shares; two wait), and the same request opens generation 2.",
    )
    .defaults(&[("exitGenerationsMax", 1)])
    .step("alice", create(1, 2, POOL, POOL, 1000))
    .same()
    .step("bob", enter(1, TWO40, TWO40, 0))
    .same()
    .step("carol", enter(1, 1000, 1000, 0));
    out.push(
        drained(v.same(), 1)
            .same()
            .step("carol", exit(1, 1, (0, 0)))
            .same()
            .step("bob", exit(1, TWO40 - 1, (0, 0)))
            .step("bob", exit(1, TWO40 - 1, (0, 0)))
            .done(),
    );

    const TWO30: u64 = 1 << 30;
    const TWO20: u64 = 1 << 20;
    let v = big(
        "exit-queue-generations",
        &["18", "18s", "18b", "18c", "4n", "I5'", "I12", "I13"],
        "Two generations with shares waiting, and a row that moves. Alice's request of 2^40 shares is netted to one; dave's request of 3 shares joins her generation (3 * 2^72 units); she asks again with 2^30 and nets all but 2^20: generation 1 now holds 2^20 + 4 waiting shares at about 2^82 units a share. Carol's request of 2^30 shares would carry it past 2^112 units: it opens generation 2. Every slice is then split over the two pro rata to the shares waiting in each (about 1 to 1,024), every share retired is paid for at the same figures of the pool, and each generation's part goes to its own rows by stake; the share a slice cannot split goes to the older. Bob's request joins generation 2, the newest. Alice asks to leave with 1,000 shares more: her row is in generation 1, which takes no joiners, so the shares of it that still wait leave generation 1 with her (no transfer: they stay in the queue's row) and she joins generation 2 with both; what she had earned goes along as `owed`. Generation 1 keeps dave's row, his 3 waiting shares less what slices retired and what was put aside for him: nothing of his changes by her move. All four claim after another slice; bob then cancels.",
    )
    .fund("dave", 1, BIG)
    .fund("dave", 2, BIG)
    .step("alice", create(1, 2, POOL, POOL, 1000))
    .same()
    .step("bob", enter(1, TWO30, TWO30, 0))
    .same()
    .step("carol", enter(1, 2 * TWO30, 2 * TWO30, 0))
    .same()
    .step("dave", enter(1, 1000, 1000, 0));
    out.push(
        drained(v.same(), 1)
            .same()
            .step("dave", exit(1, 3, (0, 0)))
            .same()
            .step("alice", exit(1, TWO30, (0, 0)))
            .same()
            .step("alice", enter(1, TWO30 - TWO20, TWO30 - TWO20, 0))
            .same()
            .step("carol", exit(1, TWO30, (0, 0)))
            .wait(60)
            .step("bob", poke(1))
            .same()
            .step("bob", exit(1, TWO20, (0, 0)))
            .wait(7)
            .step("alice", exit(1, 1000, (0, 0)))
            .wait(60)
            .step("alice", claim_exit(1))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("dave", claim_exit(1))
            .same()
            .step("bob", cancel_exit(1))
            .done(),
    );

    // Three generations with shares waiting: 128, 128 and 2^44.
    const TWO44: u64 = 1 << 44;
    let mut v = s2(
        "exit-queue-three-generations",
        &["18", "18s", "18b", "4n", "I12", "I13"],
        "Three generations with shares waiting, and a slice that leaves two shares over. A pool of 5 * 2^44 shares, one atom of each token a share; `exit_rate_ppm` 160,000. Alice's request of 2^44 shares is netted to 256 (2^68 units a share); bob's 2^43 still join (2^111 + 2^76 units); carol's 2^43 would pass 2^112 and open generation 2. Carol's entry nets 2^44 of the 2^44 + 256 that wait, pro rata: 128 shares are left in each. Dave's request of 2^44 shares would be 2^112 units in generation 2 by itself: generation 3. Ten minutes later the rate allows 97,734,366,913 shares. Pro rata to 128, 128 and 2^44 waiting that is 0.71, 0.71 and 97,734,366,911.58: two shares cannot be split, and they go one each to the oldest generations: 1, 1 and 97,734,366,911. Each generation's part is paid at the same figures of the pool and goes to its rows by stake.",
        QUEUE,
    )
    .token(1, 4)
    .token(2, 4)
    .defaults(&[("exitRatePpm", 160_000)]);
    for who in ["alice", "bob", "carol", "dave"] {
        v = v.fund(who, 1, 1 << 48).fund(who, 2, 1 << 48);
    }
    out.push(
        v.step("alice", create(1, 2, 2 * TWO44, 2 * TWO44, 1000))
            .same()
            .step("bob", enter(1, TWO44, TWO44, 0))
            .same()
            .step("carol", enter(1, TWO44, TWO44, 0))
            .same()
            .step("dave", enter(1, TWO44, TWO44, 0))
            .same()
            .step("alice", exit(1, TWO44, (0, 0)))
            .same()
            .step("alice", enter(1, TWO44 - 256, TWO44 - 256, 0))
            .same()
            .step("bob", exit(1, TWO44 / 2, (0, 0)))
            .same()
            .step("carol", exit(1, TWO44 / 2, (0, 0)))
            .same()
            .step("carol", enter(1, TWO44, TWO44, 0))
            .same()
            .step("dave", exit(1, TWO44, (0, 0)))
            .wait(600)
            .step("alice", poke(1))
            .same()
            .step("alice", claim_exit(1))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("dave", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-queue-carry-after-params", &["18s", "21", "I12", "C5"], "Found by the stream of model/tests/fuzz2.rs (seed 11, flavour 3, step 646) and reduced. The carried fraction is a numerator over `exit_day * PPM`. After one second the queue has retired 57 shares and carries 0.87 of one, counted in a day of 86,400 s: 75,200,000,000. The operator then sets `exit_day` to 1. Kept, that carry would be worth 75,200 shares under the new day, and the next second's slice would retire them on top of the 4,999,997 the rate allows (I12). So `setParams` drops the carry when `exit_day` changes: the slice is 4,999,997.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .step("bob", poke(1))
            .same()
            .step("ex", set_params(1, &[("exitDay", 1)]))
            .step("bob", poke(1))
            .done(),
    );

    out.push(
        s2("exit-queue-refusals", &["18"], "Rule 18's refusals: `no market`; `insufficient shares` for nothing and for more than the spot row holds. `atLeast` is not read: a request whose `atLeast` stage 1 would refuse (`too little`) is accepted, because nothing is paid at the request.", QUEUE)
            .queue_market()
            .step("alice", exit(9, 1000, (0, 0)))
            .step("alice", exit(1, 0, (0, 0)))
            .step("bob", exit(1, 1, (0, 0)))
            .step("alice", exit(1, 100_000_001, (0, 0)))
            .step("alice", exit(1, 1000, (u64::MAX, u64::MAX)))
            .done(),
    );

    out.push(
        s2("exit-net-entry", &["4n", "18s", "I5'", "I12", "4"], "4n: new money nets first. Alice waits with 50,000,000 shares. Bob enters in proportion and is minted 1,000,000 shares; at once, with no rate and no waiting, a slice of 1,000,000 of the waiting shares is retired at the pool's value per share then: the pool ends with the shares, reserves and price it had before he came (to the rounding of his entry), alice's money is put aside for her claim, and bob's shares are his. Carol then enters with more than is waiting: every waiting share is retired and the generation closes. No transfer is sent to alice; she claims.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .same()
            .step("carol", enter(1, 60_000_000, 6_000_000_000, 0))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-net-entry-rounded", &["4n", "18s", "I5'", "I6", "4c"], "4n where a share is not a whole number of atoms: the product is set again. Bob's take leaves the pool 98,765,433 base against 100,000,000 shares. Alice then waits with 50,000,000 shares. Carol enters in proportion with 1,000,000 base: she is minted 1,012,499 shares (one more would cost 1,000,001) and pays in what they cost rounded UP; at once as many waiting shares are retired and what they are worth is put aside for alice rounded DOWN. The share count is what it was; an atom of base and an atom of quote stay in the pool, and the pool's kept product is set again from the reserves as they then stand (an entry and an exit both set it; no trade moved it). (Planted: the slice leaves the product as the entry set it.)", QUEUE)
            .queue_market()
            .step("bob", take(1, BUY, 1_234_567, ANY_BUY, 0))
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("carol", enter_in(1, 1, 1_000_000, u64::MAX))
            .done(),
    );

    out.push(
        s2("exit-claim-payments", &["18b", "18s", "I5'", "I12", "I1'", "I13"], "Rule 18b. Before any slice a claim has nothing to pay and nothing to burn: `nothing to claim`. After the slice of the pin alice's claim pays her part of both tokens POOL -> SPOT (`data.w` = `exit`) and burns the 34,722 retired shares (QUEUE -> ISSUER, then the burn): supply = T + RETIRED before and after (I5'). A second claim in the block is `nothing to claim`. Carol has no exit: `no exit`. The row stays while shares of it wait; event 14 says its `taken` and `burnt`.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("alice", claim_exit(1))
            .wait(600)
            .step("bob", poke(1))
            .same()
            .step("alice", claim_exit(1))
            .same()
            .step("alice", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("alice", claim_exit(9))
            .done(),
    );

    out.push(
        s2("exit-claim-cancel", &["18c", "18b", "I5'", "I12", "I13"], "Rule 18c. After one slice alice cancels: she is paid for the 34,722 shares already retired (18b's payment), those are burnt, and the 49,965,278 shares still waiting go back QUEUE -> SPOT: four transfers, the most the rule sends. Her row is gone (event 14: stake 0, nothing owed), the generation is closed and swept, and the atom rounding left of what the slice put aside goes to the fee pot. `cancelExit` again: `no exit`. Bob's cancel before any slice returns all his shares and pays nothing. Then alice and bob both ask to leave, in one generation; after a slice bob cancels: he is paid his part of what the slice put aside, the shares of his that still wait go back (his part of what waits, rounded down), and his stake leaves the generation's units. Alice's row, her waiting shares and what was put aside for her stay as they were.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .wait(600)
            .step("alice", cancel_exit(1))
            .same()
            .step("alice", cancel_exit(1))
            .same()
            .step("alice", cancel_exit(9))
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .step("bob", exit(1, 400_000, (0, 0)))
            .same()
            .step("bob", cancel_exit(1))
            .same()
            .step("alice", exit(1, 1_000_000, (0, 0)))
            .same()
            .step("bob", exit(1, 400_000, (0, 0)))
            .wait(600)
            .step("bob", cancel_exit(1))
            .done(),
    );

    out.push(
        s2("exit-claim-dust", &["18b", "18c", "18s", "I12", "I1'"], "The dust of a closed generation. Three leavers with 7, 11 and 13 shares are retired whole by one slice; each stake's part is rounded down, so the generation was put aside more than its rows can claim. Each claim removes its row (a closed generation has nothing waiting); the last one sweeps what rounding left into the fee pot (as E5) and the generation is gone. Part of a request cancelled while it waits returns: dave cancels in the open generation after a slice took some of his shares.", QUEUE)
            .queue_market()
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .step("carol", enter(1, 1_000_000, 100_000_000, 0))
            .step("dave", enter(1, 1_000_000, 100_000_000, 0))
            .step("alice", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .step("bob", exit(1, 7, (0, 0)))
            .same()
            .step("carol", exit(1, 11, (0, 0)))
            .same()
            .step("dave", exit(1, 13, (0, 0)))
            .wait(5)
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("dave", claim_exit(1))
            .step("dave", exit(1, 100_000, (0, 0)))
            .wait(60)
            .step("dave", cancel_exit(1))
            .done(),
    );
    out
}

// ----- all sub-stages --------------------------------------------------------------------

/// The same steps with `gap` seconds between blocks, on a market where
/// nobody is leaving: C1 has only the average to move.
fn timeless2(name: &str, gap: u32) -> (String, Value) {
    let steps: Vec<(&str, Step)> = vec![
        ("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000)),
        ("carol", take(1, BUY, 624_414, p(801), 0)),
        ("bob", post(1, SELL, 1001, p(801))),
        ("bob", post(1, BUY, 1000, p(799))),
        ("dave", limit(1, BUY, 2_000_000, p(802))),
        ("carol", take(1, SELL, 3_000_000, p(799), 0)),
        ("dave", enter(1, 1_000_000, 0, 0)),
        ("bob", claim(1)),
        ("bob", claim(2)),
        ("dave", cancel_all(1)),
        ("bob", post(1, BUY, 1000, p(798))),
        ("dave", poke(1)),
        ("erin", poke(1)),
        ("carol", take(1, SELL, 3_000_000, p(798), 0)),
        ("bob", claim(4)),
        ("bob", cancel(4)),
    ];
    let mut v = s2(name, &["T0", "C1", "C2", "9", "4", "6", "7", "8", "19"], "timeless-2: the same sixteen steps as the other `timeless-2-…-apart` vector with a different gap between blocks (a second, five years), on a market with the band and the queue open, where nobody is leaving. Results, refusals, transfers and every event but C1's own (8) are the same in both; only the times and the average differ (tests/hand2.rs compares the two files as the model answers them). The trades are small enough to stay inside the limit whether the average has followed the pool (five years) or not (a second). The surcharge is priced from the clock's average and deviation, so with it the two would differ by C1's own doing: `surchargeCapPpm` is set to the market's fee here, which leaves no surcharge.", BAND | QUEUE).defaults(&[("surchargeCapPpm", 1_000)]).people();
    for (i, (who, s)) in steps.into_iter().enumerate() {
        if i > 0 {
            v = v.wait(gap);
        }
        v = v.step(who, s);
    }
    v.done()
}

fn across() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(timeless2("timeless-2-a-second-apart", 1));
    out.push(timeless2("timeless-2-five-years-apart", 157_680_000));
    out.push(
        s2("timeless-2-untouched", &["T0", "C1", "C5", "18s", "19"], "timeless-2: nothing of a market changes without an action that names it. Markets 1 and 2 are two pools of the same pair. In market 2 alice has asked to leave with a fifth of the pool (the queue). Two days pass in which every action names market 1: carol's trades and dave's `poke`. None of them sends an event of market 2 or moves a figure of it: its clock and its queue stand as they were (no slice paid). Then one `poke` of market 2: its clock step runs for the whole gap at once, bounded as C1 says: the average takes the two days and the queue is paid `exit_gap_cap` (ten minutes) of slices. (Planted: an action steps the clock of every market, a sweep: market 2's events come with carol's first trade in market 1.)", BAND | QUEUE)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .step("alice", exit(2, 200_000_000, (0, 0)))
            .wait(86_400)
            .step("carol", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .step("dave", poke(1))
            .wait(86_400)
            .step("carol", take(1, SELL, 1_000_000, ANY_SELL, 0))
            .step("dave", poke(2))
            .step("alice", claim_exit(2))
            .done(),
    );
    out.push(
        s2("events-2-every-event", &["3", "18", "18s", "18b", "18c", "4n", "19", "20", "21", "C1"], "live-2.md over the events this build sends (8, 12, 14, 16, 17), in the fixed order among stage 1's: a picture built from one read and then only events equals a fresh read after every step (tests/live2.rs plays every stage 2 vector so; this one holds each event at least twice). 17 at `setOpen`; 0, 16, 8 at `createMarket`; 8 at the first action of a block, also when the average did not move; 12 and 14 at a request to leave; 12 alone at each slice (no personal event: derivation 7); 12 and 14 at a claim and at a cancel; 16 at `setParams`.", 0)
            .queue_market()
            .step("ex", set_open(BAND))
            .step("ex", set_open(BAND | QUEUE))
            .step("alice", exit(1, 20_000_000, (0, 0)))
            .step("carol", poke(1))
            .wait(600)
            .step("bob", enter(1, 500_000, 50_300_000, 0))
            .step("alice", claim_exit(1))
            .step("ex", set_params(1, &[("exitRatePpm", 100_000)]))
            .wait(600)
            .step("alice", cancel_exit(1))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .done(),
    );
    out.push(
        s2("bounds-worst-cases", &["I13", "18", "18b", "18c", "19", "C1"], "I13, the worst case of each row of actions-2.md section 6 that 2b and 2f have. The clock step sends nothing, also when it runs a slice (`poke`: 0 transfers); `exitPool` 1; `claimExit` 3 (two payments and the shares to burn); `cancelExit` 4.", BAND | QUEUE)
            .queue_market()
            .step("alice", exit(1, 20_000_000, (0, 0)))
            .wait(600)
            .step("dave", poke(1))
            .step("alice", claim_exit(1))
            .wait(600)
            .step("alice", cancel_exit(1))
            .done(),
    );
    out
}

// ----- rule 4c under stage 2 -----------------------------------------------------------

fn proportion_entries() -> Vec<(String, Value)> {
    let mut out = vec![];
    // The clock step alone moves the proportion between a read and the entry.
    let v = s2("proportion-enter-clock", &["4c", "4b", "4", "C1", "C5", "19"], "Rule 4c under stage 2, THE CLOCK STEP BETWEEN A READ AND THE ENTRY: `enterInProportion` makes the action's clock step FIRST and reads its figure from the rows that leaves. The clock step's slice of the exit queue takes the same part of both reserves and of both pots, each rounded down by itself, so the proportion moves by what the four floors leave: a few atoms on an amount ten times the pool. Bob's sale leaves a fee in the base pot; alice waits with half the shares. (1) Erin reads `inProportion(1, quote, 100,000,000,000)`: 1,060,930,942 base. Ten minutes pass. (2) Carol enters FROM QUOTE with that amount and `atMost` = the read's answer: her entry's clock step retires 34,722 waiting shares and the figure of base ROSE by 7 atoms: `too much`, and nothing stands. (3) Erin reads again in that block: the answer of (1) still (a refused action changed nothing, and a read steps no clock). (4) Dave's `poke` makes the clock step. (5) Erin reads: 1,060,930,949. (6) Carol enters from quote with that answer, same block: no second clock step (C1 is once a block time): accepted, nothing sold or bought, and her new money nets against the queue (4n). (Planted: the figure read before the clock step: (2) is accepted with the figure of rows the action itself then moves.)", QUEUE)
        .queue_market()
        .step("bob", take(1, SELL, 3_000_000, ANY_SELL, 0))
        .step("alice", exit(1, 50_000_000, (0, 0)))
        .same();
    let base = v
        .model()
        .in_proportion(1, 2, 100_000_000_000)
        .expect("the read");
    out.push(
        v.step("erin", proportion(1, 2, 100_000_000_000))
            .wait(600)
            .step("carol", enter_in(1, 2, 100_000_000_000, base))
            .same()
            .step("erin", proportion(1, 2, 100_000_000_000))
            .same()
            .step("dave", poke(1))
            .same()
            .then(|v| {
                let base = v
                    .model()
                    .in_proportion(1, 2, 100_000_000_000)
                    .expect("the read");
                vec![
                    ("erin", proportion(1, 2, 100_000_000_000)),
                    ("carol", enter_in(1, 2, 100_000_000_000, base)),
                ]
            })
            .done(),
    );
    // 4n: an entry in proportion nets against the exit queue first, as `enterPool`.
    out.push(
        s2("proportion-enter-netted", &["4c", "4n", "18s", "I5'", "I12"], "Rule 4c under stage 2 and 4n: new money nets first, as for `enterPool` (the state of `exit-net-entry`). Alice waits with 50,000,000 shares. (1) Bob enters in proportion from BASE with 1,000,000: he is minted the shares the two amounts pay for and his result says them and `paidIn`, as with nobody waiting; at once a slice of as many of the waiting shares is retired at the pool's value per share then, and the pool ends with the shares, reserves and price it had before he came (to the rounding of his entry); alice's money is put aside for her claim. (2) Carol enters in proportion from QUOTE with 6,000,000,000 and no bound: more than is waiting: every waiting share is retired and the generation closes. (3) Alice claims. No trade anywhere. (Planted: an entry in proportion that does not net.)", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .then(|v| {
                let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
                vec![("bob", enter_in(1, 1, 1_000_000, n))]
            })
            .same()
            .step("carol", enter_in(1, 2, 6_000_000_000, u64::MAX))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );
    // (6): the bound of the band, for trade through the pool between a read and the entry.
    out.push(
        s2("proportion-enter-band-edge", &["4c", "4b", "9b", "C2"], "Rule 4c under stage 2, AT THE BOUND OF THE LIMIT (the coordinator's point 6; the one case with a bound from the market's parameters): between a read and the entry in ONE BLOCK, other people's trade THROUGH THE POOL moves the pool's price by no more than `(1,000,000 + speedPpm) / (1,000,000 - speedPpm)` (the limit's two ends lie e^(speedPpm / 10^6) over and under the average, a ratio of e^(2 * speedPpm / 10^6) between them, which is under that fraction for every speed: at 50,000, 1.10517 under 1,050,000 / 950,000 = 1.10526), and what that trade pays on top, into the fee pot and the surcharge pot, adds no more than `surchargeCapPpm / (1,000,000 - surchargeCapPpm)` of what was paid into the pool over the pool's row (the most a pool leg pays is `surchargeCapPpm` of what the taker hands over, while the market's fee is not over it). ONE BLOCK: (1) alice sells base until the limit stops her (the pool at its lower limit); (2), (3) erin reads for 1,000,000 base and for 100,000,000 quote; (4) bob buys base until the limit stops him (the pool at its upper limit); (5) alice enters from BASE with `atMost` = the read's answer: `too much`; (6) with `atMost` = the read's answer times 1,050,000 / 950,000 times 1,000,000 / 970,000, rounded down, and one atom: accepted; what she pays is the pool's proportion as bob's one crossing left it (the two limits' ratio, 1.10516, and what he paid on top, in the two pots); (7) from QUOTE with `atMost` = the read's answer: the figure of base FELL: accepted. (The fees of trade through levels are bounded by the book alone.)", BAND)
            .usual()
            .step("alice", take(1, SELL, 500_000_000, ANY_SELL, 0))
            .same()
            .then(|v| {
                let m = v.model();
                let quote = m.in_proportion(1, 1, 1_000_000).expect("the read");
                let base = m.in_proportion(1, 2, 100_000_000).expect("the read");
                // The bound: (PPM + speed) / (PPM - speed) * PPM / (PPM - cap), and the atom.
                let most = (quote as u128 * 1_050_000 * 1_000_000 / (950_000u128 * 970_000)) as u64 + 1;
                vec![
                    ("erin", proportion(1, 1, 1_000_000)),
                    ("erin", proportion(1, 2, 100_000_000)),
                    ("bob", take(1, BUY, 500_000_000, ANY_BUY, 0)),
                    ("alice", enter_in(1, 1, 1_000_000, quote)),
                    ("alice", enter_in(1, 1, 1_000_000, most)),
                    ("alice", enter_in(1, 2, 100_000_000, base)),
                ]
            })
            .done(),
    );
    out
}
