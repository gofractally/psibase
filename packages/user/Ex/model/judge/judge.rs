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
//! WHAT A STREAM MAY HOLD: time, pokes, takes, resting orders, cancels, pool entry and exit. No
//! lend order and no borrow: this model has neither until borrowing and lending are built in
//! the tested shape, and each of those parts brings its own streams here.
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
//!   earned (`unclaimed`).
//! - FEE POTS: the tested model keeps its taker fees as atoms times 2^32 (`fees`); whole atoms
//!   are read from it and the fraction is checked to be nothing.
//! - POOL SHARES: both count the first shares as the base atoms put in. The tested model locks
//!   1,000 of the creator's; here the creator holds them all (`LOCK`).
//!
//! WHAT IS COMPARED AFTER EVERY STEP: ALL OF IT, TO THE ATOM. Every person's balance of both
//! tokens; every person's pool shares and the shares in all; the pool's base and quote and the
//! product it is priced from; the fee pots. Per take: the base moved, the base and the quote
//! through the pool and through the orders, the fee, what the taker hands over and what he
//! gets. (Until 20 Dec the judge carried four differences here: the fee's base, the pool's
//! rounding, a part fill's atom, the hand-over. Stage 1 was aligned to the tested model on all
//! four, point 6 of its notes, and they are gone from this file.)
//!
//! THE ONE DIFFERENCE OF ATOMS THAT STAYS, pinned in
//! `finding_several_makers_at_one_price_are_paid_the_rounding_differently`:
//! SEVERAL MAKERS AT ONE PRICE. There each maker is paid his part of a fill at once, rounded
//! down, and what the rounding leaves is kept by the market. Here each is paid by his shares
//! at his claim and the atoms the rounding leaves go to the maker who is last in the
//! generation. With one maker a price the two are the same to the atom, and the streams the
//! judge compares whole keep one maker a price.
//!
//! THE DIFFERENCES THE JUDGE STOPS AT (a stream that meets one is compared up to it; each has
//! a `finding_...` test with its stream):
//! - FAR FROM THE AVERAGE the tested model adds a surcharge to the fee (r4 section 6). Here
//!   the surcharge is switched off. The streams that agree keep within about 0.2% of the
//!   average, where the tested fee is flat.
//! - A NEWCOMER AND THE FEE POT: here who enters the pool pays for his part of the fees
//!   already earned; there he pays for his part of the reserves alone.
//! - A LEAVER'S LAST ATOM: a request to leave, the payouts over time and the first collect
//!   agree; after the second collect the leaver holds one base atom more here.
//!
//! THE PROTECTIONS (the averages, the limit, the surcharge): the tested model's answers to
//! such streams are written as vectors (`further_streams`), and at the end of this file each
//! of those streams is run through this model alone, beside the vector (`side_by_side`):
//! every step at which the two differ is pinned with the figures of both. That list is what
//! the stage 2 rebuild has to close.
//!
//! MARGIN AND FORCED COVERS BY THE GROUP'S RECORD (22 Dec). A cover here writes its group's
//! record and no member's row; the tested model covers member by member. So the judge reads
//! every person's position by THE READ (`Model::position`: the row brought to date against
//! its group's record, never the row) and compares it with the tested model's member after
//! every step (`compare_margin`); each cover of a group with the tested model's cover of
//! that level (`group_covers`); each hand-over with the tested model's member as its own
//! lines have him by then (`hand_overs`). With one cover between two hand-overs every
//! figure is the tested model's, to the atom; where a hand-over or a read answers for more
//! covers, inside EXACTLY the bounds of the notes, and for each bound a fault is planted
//! one unit or one atom outside it (`a_fault_one_outside_each_bound_is_seen`).
//!
//! WHERE THE TESTED MODEL'S SIDE IS SET so that the two can be compared, one place each:
//! - THE ROUNDING ALLOWANCE (the tested model has none): `as_the_tested_model_counts`.
//! - THE JOIN OF A GROUP IN USE (the tested model refuses, or takes a new level):
//!   `joined`.
//! - ONE ROUNDING FOR SEVERAL COVERS (the tested model rounds its member at each cover):
//!   `the_row_as_written`, `what_a_whole_cover_left`; its member as its own lines have him:
//!   `read_cover`.
//! - THE GROUPS OF BORROWERS A TOKEN (16 here since 25 Dec, the most a market may have; the
//!   tested model's `Params::r4()` has 32 and no top; both hold the groups in use to it and
//!   count a cover's rounds from it): `with_in`, where both models are made.
//!
//! THE FINDINGS OF 22 DEC (the owner's to rule; AS BUILT STANDS; no bound was widened):
//! - A GROUP OF SEVERAL COVERED AGAIN BEFORE ALL OF ITS MEMBERS HAVE HANDED OVER starts
//!   under the members' sum, which is the tested model's start, and its members keep atoms
//!   fewer, all to the pool's rounding: `finding_a_group_of_several_covered_again_...`.
//! - A MEMBER'S PART OF WHAT A COVER BOUGHT (his event's figure) can be an atom under his
//!   part by the tested model's level: `finding_a_members_part_of_what_a_cover_bought_...`.
//!
//! THE FINDING OF 25 DEC (settled that day; AS BUILT STANDS):
//! - A FORCED COVER AND THE LEVEL LIMIT. The tested model's cover buys from every order on
//!   its way. Here one purchase buys from at most `max_levels` levels of resting orders, a
//!   take's top (the level limit is this model's alone, for a take as for a cover), and the
//!   rest from the pool alone, at the pool's price. No stream and no play of the judge has a
//!   cover past 32 levels, so all of them agree as before; the stream made for it agrees at
//!   32 levels and parts at the cover at one level, both covers pinned:
//!   `a_covers_level_limit_is_this_models_alone`.
//!
//! NOT JUDGED, each with its reason (nothing is passed over in silence):
//! - THE SEVEN PLAYS OF `BEHIND`, STEP FOR STEP, FROM THE STEP OF THE FIRST FINDING ON: the
//!   tested model's state is atoms apart from there. They are judged step for step up to
//!   it, and held from their first step to their last by the model alone: every invariant,
//!   the finding's bound for every member at every cover, and every covering action against
//!   the same action from the members' sum
//!   (`the_plays_of_the_finding_are_held_past_it_by_the_model_alone`).
//! - WITH NOBODY COLLECTING (`sweep` 0): the same seven plays, for the same finding
//!   (met at the group's second cover); each is held to part from the tested model, so the
//!   list cannot outlive its reason.
//! - "NEVER FEWER UNITS THAN HAD EVERY COVER ROUNDED HIM DOWN": the tested model has no
//!   such figure (it rounds its member up at each cover). Held by the model's own proof
//!   (`tests/common/per_borrower.rs`).
//! - A MEMBER WHOSE ROW KEEPS ATOMS FEWER THAN THE TESTED MODEL'S ROUNDING WOULD HAVE HANDED
//!   BACK TO HIM, WHO THEN ACTS FOR HIMSELF: the tested model has no figure for a member's
//!   collateral but what his units count, so its member cannot be set to his row. An error
//!   names him (`the_row_as_written`); no stream meets it.
//! - ANY STREAM WITH THE ROUNDING ALLOWANCE at another figure than nothing, the defaults
//!   among them (`as_the_tested_model_counts`).
//! - WHOM THE COLLECTION TAKES, and that it skips nobody: a read answers the same whether
//!   the collection has come or not, so no comparison of positions can see it. Held by the
//!   model's own tests (`tests/cover_accounting.rs`).
//! - WHAT THE TESTED MODEL WOULD HAVE DONE OF ITSELF WHERE THIS MODEL JOINS, and this
//!   model's own refusal where every group in use counts more than he has (`joined`).

use ex_model::clock::{self, Deviation};
use ex_model::cover::CoverEvent;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::params::MarginParams;
use ex_model::stage2::{Action2, Event2};
use ex_model::wide::w;
use ex_model::{Address, Ledger, Model, Outcome, Pair, Ratio, Token};
use exchange_margin_model::model as tm;
use exchange_margin_model::params::Params;
use serde_json::{json, Value};

/// The model's own proof of the group accounting (the member-by-member lines, the tested
/// design's start, the walk that holds a stream to them): the judge holds the plays of the
/// finding to it from the step of the finding on.
#[path = "../tests/common/per_borrower.rs"]
mod per_borrower;

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;
/// Every part of stage 2 this model has: the trade protections (2) and the exit queue (32).
const PARTS: u32 = 34;
/// What a tested file that reads the protections asks of an engine: their bit alone.
const PROTECTIONS: u32 = 2;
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
    /// What both refused, in each one's words.
    refused: Vec<String>,
}

/// THE FEE of both: the market's part of what the taker hands over, inside it, on what
/// reaches the pool or the makers.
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
    our_market_of(ledger, faults, at, (X0, Y0))
}

/// The same with another pool.
fn our_market_of(ledger: Ledger, faults: Faults, at: u32, pool: (u64, u64)) -> Model {
    let mut ours = Model::new(ledger);
    ours.faults = faults;
    ours.apply(
        at,
        PEOPLE[0],
        &Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: pool.0,
            quote_amount: pool.1,
            fee_ppm: FEE,
            // The tested model has no short names: none is given here, and the comparison
            // reads nothing of them (nothing to compare, no finding).
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .expect("our market");
    ours.apply(at, "ex", &Action::Two(Action2::SetOpen { bits: PARTS }))
        .expect("the parts of stage 2");
    ours
}

/// OUR ledger as every stream begins: both tokens, every person rich in both.
fn our_ledger() -> Ledger {
    our_ledger_of((4, 4), RICH)
}

/// The same with other decimals (base, quote) and other riches.
fn our_ledger_of(precisions: (u8, u8), rich: u64) -> Ledger {
    let mut ledger = Ledger::default();
    for (id, precision) in [(BASE, precisions.0), (QUOTE, precisions.1)] {
        ledger.tokens.insert(
            id,
            Token {
                precision,
                flags: flags::LISTABLE,
                may_proxy: 0,
                issuer: "issuer".into(),
                supply: 0,
                denies_ex: false,
            },
        );
        ledger.accepted.insert(id);
        for who in PEOPLE {
            ledger.fund(&Address::spot(who), id, rich, terms::SPOT);
        }
    }
    ledger
}

struct Both {
    ours: Model,
    t: tm::Market,
    now: u32,
    /// How far our clock is ahead of the tested model's, whose market is always made at
    /// second 0: the second ours was made at.
    ahead: u32,
    /// Our open orders: who, the price's `m`, the side, the order's number.
    orders: Vec<(usize, u64, u8, u64)>,
    /// Each one's balances as the stream began: [ours, tested][who][token].
    start: [Vec<[i128; 2]>; 2],
    /// MAKERS: the next step cancels an order, so this take's earnings are left unclaimed
    /// (a cancel pays them); what is unclaimed so, [who][token].
    hold: bool,
    unclaimed: Vec<[i128; 2]>,
    report: Report,
    /// MARGIN: the `mode` of our takes (1 in a margin stream's takes), and whether our last
    /// take paid debt back.
    mode: u8,
    repaid: bool,
    /// COVERS: the forced covers each has made since the stream's last step, [ours, tested].
    made: [Vec<Made>; 2],
    /// NO CHASE (the cover streams): the tested model's surcharge of a take is read and
    /// compared, the surcharge of part 1 and the no chase charge as one figure, as both
    /// book it; the chase rows and the bands a pool leg pays are compared after every step.
    /// `backs`: the steps at which a take handed the pool a token whose chase row stood
    /// there. `paid`: every take's step and the surcharge in our fee.
    chase: bool,
    backs: Vec<usize>,
    paid: Vec<(usize, u64)>,
    /// The surcharge in the fee of our last take.
    sur: u64,
    /// COVERS BY THE GROUP'S RECORD: what each of our covers did to each group and what each
    /// hand-over wrote (who, and the one arithmetic's answer), in the order made, since the
    /// stream's last step (`Outcome.more.cover_steps`, `handed`).
    groups: Vec<ex_model::cover::StepCover>,
    handed: Vec<(usize, ex_model::margin::Now)>,
    /// THE TESTED MODEL'S COVERS, MEMBER BY MEMBER (`read_cover`): each of its covers of a
    /// level since the stream's last step, beside our cover of that group; how many of our
    /// covers it has answered; and what could not be read as a cover of ours.
    covered: Vec<Group>,
    paired: usize,
    misread: Option<String>,
    /// Each person as the tested model's own lines have him since his row here was last
    /// written (`Line`).
    lines: Vec<Line>,
    /// How many units the tested model's member stands above the row this model last wrote
    /// for each person (a hand-over that answered for more than one cover rounded him once,
    /// the tested model at every cover), and the atoms of collateral its rounding would have
    /// handed him back since.
    lead: Vec<u128>,
    back: Vec<u64>,
    /// What each person's read keeps fewer than the tested model's member counts, atoms of
    /// each token, as the last comparison found it inside its bound: the pool's here.
    short: Vec<[i128; 2]>,
    /// The steps whose collateral a unit a cover of a group of several wrote.
    spare_ratio: std::collections::BTreeSet<(usize, i32)>,
    /// What the comparisons have seen (measurements).
    seen: Saw,
    /// THE BLOCK our action is in, counted as a file's runner counts it (a new one when
    /// the time has moved): a cover's number on the tape begins with it.
    block: u32,
    at: u32,
}

/// One of the tested model's covers of one of its members, read from its own figures.
#[derive(Clone, Debug)]
struct Part {
    /// The number of OUR cover it is the tested model's side of.
    seq: u64,
    /// His part of what the cover bought and of its charge: by his units of his level's.
    bought: u64,
    charged: u64,
    /// His units before it, and what it took of them (all, when his level was covered whole).
    units: u128,
    covered: u128,
    /// Covered whole: his level's units and what the cover left of its collateral.
    whole: Option<(u128, u64)>,
}

/// A PERSON AS THE TESTED MODEL'S MEMBER-BY-MEMBER LINES HAVE HIM since this model last
/// wrote his row. `units`: its member after the covers a hand-over here has answered for.
/// `parts`: its covers of him no hand-over has answered for yet. WHAT THE LOAN COST is no
/// figure of the tested model (it keeps a member's level and units and nothing else): the
/// judge carries `principal` and `cost` for its member, cut as at a payment of the units
/// ITS cover took of him (`margin::paid_part`), from the row as this model last wrote it
/// (`then`, with the row's units).
#[derive(Clone, Debug, Default)]
struct Line {
    units: u128,
    cost: (u64, u64),
    then: (u64, u64, u128),
    parts: Vec<Part>,
}

/// One cover of one group in both: ours (`g`), and the tested model's level beside it (the
/// units its members were covered in all, the debt bought, what it cost the level, what was
/// left of the level's collateral, the charge), how many members, and how many of them the
/// tested model held above the row this model last wrote.
#[derive(Clone, Debug)]
struct Group {
    g: ex_model::cover::StepCover,
    units: u128,
    debt: u64,
    charge: u64,
    surplus: u64,
    penalty: u64,
    members: u32,
    above: u32,
}

/// WHAT THE COMPARISONS OF POSITIONS SAW: measurements, printed by
/// `what_the_judge_saw`. No test holds a count for assurance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Saw {
    /// Steps after which the two were compared.
    steps: u64,
    /// Covers of a group, and the most members one had.
    covers: u64,
    members_most: u32,
    /// Hand-overs; those that answered for more than one cover; the most covers one
    /// answered for.
    hand_overs: u64,
    many: u64,
    covers_most: u32,
    /// The most covers a position's read answered for after a step.
    reads_most: u32,
    /// The most units a position stood under the tested model's member; how many
    /// comparisons after a step found one under it, and how many hand-overs left one so.
    units_fewer: u128,
    units_times: u64,
    handed_fewer: u64,
    /// The most atoms of collateral a position kept fewer than the tested model's member.
    atoms_fewer: u64,
    atoms_times: u64,
    /// The most `principal` or `cost` came out lower than by the tested model's units.
    cost_lower: u64,
    /// The most a hand-over's part of what the covers bought or charged differed.
    part_off: u64,
    /// The most units a cover took fewer than the tested model's members add up to.
    spare_most: u128,
    /// Times the tested model's member was set to the row this model wrote.
    sets: u64,
}

impl Saw {
    fn add(&mut self, o: &Saw) {
        self.steps += o.steps;
        self.covers += o.covers;
        self.members_most = self.members_most.max(o.members_most);
        self.hand_overs += o.hand_overs;
        self.many += o.many;
        self.covers_most = self.covers_most.max(o.covers_most);
        self.reads_most = self.reads_most.max(o.reads_most);
        self.units_fewer = self.units_fewer.max(o.units_fewer);
        self.units_times += o.units_times;
        self.handed_fewer += o.handed_fewer;
        self.atoms_fewer = self.atoms_fewer.max(o.atoms_fewer);
        self.atoms_times += o.atoms_times;
        self.cost_lower = self.cost_lower.max(o.cost_lower);
        self.part_off = self.part_off.max(o.part_off);
        self.spare_most = self.spare_most.max(o.spare_most);
        self.sets += o.sets;
    }
}

fn floor_of(a: u128, b: u128, d: u128) -> u128 {
    w(a).mul(w(b))
        .div_floor(w(d.max(1)))
        .to_u128()
        .expect("it fits")
}
fn ceil_of(a: u128, b: u128, d: u128) -> u128 {
    w(a).mul(w(b))
        .div_ceil(w(d.max(1)))
        .to_u128()
        .expect("it fits")
}

/// A forced cover as each model tells it (our event 13; the tested model's `Batch`): the
/// token owed, why and when, the atoms bought and sold, the fee and the charge, what the
/// pool supplied and what the other token's covers paid, the part in parts per million (0:
/// whole), and how many positions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Made {
    token: usize,
    cause: u8,
    time: u32,
    bought: u64,
    sold: u64,
    fee: u64,
    charge: u64,
    from_pool: u64,
    crossed: u64,
    part_ppm: u32,
    accounts: u32,
}

impl Both {
    fn new(faults: Faults) -> Both {
        Both::with(faults, Params::r4())
    }

    /// OUR action, and the covers it made.
    fn here(&mut self, who: &str, action: &Action) -> Result<Outcome, String> {
        if self.now != self.at {
            (self.block, self.at) = (self.block + 1, self.now);
        }
        self.ours.at_block(self.block);
        let out = self.ours.apply(self.now, who, action)?;
        self.groups.extend(out.more.cover_steps.iter().cloned());
        for (_, whose, now) in &out.more.handed {
            let i = PEOPLE.iter().position(|p| p == whose).expect("a person");
            self.handed.push((i, now.clone()));
        }
        for e in &out.more.events {
            if let Event2::Cover(CoverEvent::CoverMade {
                token,
                cause,
                time,
                bought,
                sold,
                fee,
                charge,
                from_pool,
                crossed,
                part_ppm,
                accounts,
                ..
            }) = e
            {
                self.made[0].push(Made {
                    token: (*token == QUOTE) as usize,
                    cause: *cause,
                    time: *time,
                    bought: *bought,
                    sold: *sold,
                    fee: *fee,
                    charge: *charge,
                    from_pool: *from_pool,
                    crossed: *crossed,
                    part_ppm: *part_ppm,
                    accounts: *accounts,
                });
            }
        }
        Ok(out)
    }

    /// THE TESTED MODEL's action, and the covers it made. CAUSE: its "interest" is our 0 (a
    /// cover inside the gap, at the second its `VirtualLiquidation` names), "time" and
    /// "redemption" our 1 (the clock step), every action's own our 2. THE CHARGE is its
    /// levels' `penalty`. HOW MANY: the members its levels had before the action.
    fn there(&mut self, action: &tm::Action) -> Result<(), tm::Refusal> {
        let members: Vec<std::collections::BTreeMap<i32, u32>> = (0..2)
            .map(|d| {
                let levels = self.t.debt[d].levels.iter();
                levels.map(|(l, v)| (*l, v.members.len() as u32)).collect()
            })
            .collect();
        // Who stands where there, before its action: what its covers are read against.
        let mut stand: [std::collections::BTreeMap<i32, Vec<(usize, u128)>>; 2] =
            Default::default();
        for d in 0..2 {
            for (who, p) in self.t.debt[d].pos.iter().enumerate() {
                if let Some(p) = p {
                    stand[d].entry(p.level).or_default().push((who, p.units));
                }
            }
        }
        let mover = match action {
            tm::Action::Borrow { acct, .. }
            | tm::Action::Repay { acct, .. }
            | tm::Action::SetLevel { acct, .. } => Some(*acct),
            _ => None,
        };
        self.t.apply(action)?;
        let events = self.t.events.clone();
        let mut read = false;
        for e in &events {
            if let tm::Event::Batch(b) = e {
                self.read_cover(b, &mut stand);
                read = true;
            }
        }
        // The reading holds: its lines leave every member where the tested model has him
        // (but the one whose own action moved him after its covers).
        for d in 0..2 {
            for (tick, members) in &stand[d] {
                for (who, units) in members {
                    let is = self.t.debt[d].pos[*who]
                        .as_ref()
                        .map(|p| (p.level, p.units));
                    if read && mover != Some(*who) && is != Some((*tick, *units)) {
                        self.misread.get_or_insert(format!(
                            "the judge's reading of the tested model's covers: {} stands at {is:?} there, the lines read leave him {units} units on {tick}",
                            PEOPLE[*who]
                        ));
                    }
                }
            }
        }
        let mut at = None;
        for e in &events {
            match e {
                tm::Event::VirtualLiquidation { at: secs, gap, .. } => {
                    at = Some(self.now - *gap as u32 + *secs as u32)
                }
                tm::Event::Batch(b) => {
                    let cause = match b.cause {
                        "interest" => 0,
                        "time" | "redemption" => 1,
                        _ => 2,
                    };
                    let count = |l: &tm::BatchLevel| members[b.side].get(&l.tick).copied();
                    self.made[1].push(Made {
                        token: b.side,
                        cause,
                        time: if cause == 0 {
                            at.expect("a cover inside a gap names its second")
                        } else {
                            self.now
                        },
                        bought: b.bought,
                        sold: b.sold,
                        fee: b.fee,
                        charge: b.levels.iter().map(|l| l.penalty).sum(),
                        from_pool: b.from_relay,
                        crossed: b.crossed,
                        part_ppm: b.partial_ppm,
                        accounts: b.levels.iter().map(|l| count(l).unwrap_or(0)).sum(),
                    });
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// THE TESTED MODEL'S COVER, MEMBER BY MEMBER, read from its own figures (the one
    /// place). It tells a cover by level (`BatchLevel`: the units its members were covered
    /// in all, the debt bought, the charge, what was left) and no member's part. Its line
    /// for a member is `floor(units * num / 2^20)` of his units, with `num` the part of OUR
    /// cover of that group (the `n`-th level it covers is the `n`-th group we covered): the
    /// reading is held to its own figures at once (the members' parts add up to the units
    /// its level says were covered) and after its action (every member stands where the
    /// lines leave him, `there`). His part of what the cover bought and charged is by his
    /// units of his level's, rounded down.
    fn read_cover(
        &mut self,
        b: &tm::Batch,
        stand: &mut [std::collections::BTreeMap<i32, Vec<(usize, u128)>>; 2],
    ) {
        for l in &b.levels {
            let whole = b.partial_ppm == 0;
            let g = self.groups.get(self.paired).cloned();
            self.paired += 1;
            let was = stand[b.side].remove(&l.tick);
            let (Some(g), Some(was)) = (g, was) else {
                self.misread.get_or_insert(format!(
                    "the tested model covers its {} level {} and we covered no group beside it",
                    NAME[b.side], l.tick
                ));
                continue;
            };
            if ((g.token == QUOTE) as usize, g.step, g.num == 0) != (b.side, l.tick, whole) {
                self.misread.get_or_insert(format!(
                    "the tested model covers its {} level {} (whole: {whole}) where we covered {:?}",
                    NAME[b.side], l.tick, g
                ));
                continue;
            }
            let all: u128 = was.iter().map(|m| m.1).sum();
            let above = was.iter().filter(|m| self.lead[m.0] > 0).count() as u32;
            let (mut keep, mut sum) = (vec![], 0u128);
            for &(who, units) in &was {
                let covered = if whole {
                    units
                } else {
                    floor_of(units, g.num as u128, ex_model::cover::GRAIN as u128)
                };
                sum += covered;
                self.lines[who].parts.push(Part {
                    seq: g.seq,
                    bought: floor_of(l.debt as u128, units, all) as u64,
                    charged: floor_of(l.penalty as u128, units, all) as u64,
                    units,
                    covered,
                    whole: whole.then_some((all, l.surplus)),
                });
                if units > covered {
                    keep.push((who, units - covered));
                }
            }
            if !whole {
                if sum != l.units {
                    self.misread.get_or_insert(format!(
                        "the judge's reading of the tested model's covers: its {} level {} was covered {} units; {} of 2^20 of each member gives {sum}",
                        NAME[b.side], l.tick, l.units, g.num
                    ));
                }
                stand[b.side].insert(l.tick, keep);
            }
            self.covered.push(Group {
                g,
                units: l.units,
                debt: l.debt,
                charge: l.charge,
                surplus: l.surplus,
                penalty: l.penalty,
                members: was.len() as u32,
                above,
            });
        }
    }

    fn with(faults: Faults, params: Params) -> Both {
        Both::with_in(faults, params, &COVER_WORLD)
    }

    /// Both models as a stream of `world` begins (its opening margin is `covers_in`'s).
    fn with_in(faults: Faults, params: Params, world: &StreamWorld) -> Both {
        let ledger = our_ledger_of(world.precisions, world.rich);
        let ours = our_market_of(ledger, faults, world.start, world.pool);
        let wallets = vec![[world.rich, world.rich]; PEOPLE.len()];
        // THE GROUPS A TOKEN, the one place (settled 25 Dec). A market is made here with 16
        // groups of borrowers a token and may have no more; the tested model's `Params::r4()`
        // has 32 and no top. Both hold the groups in use to the figure and count a cover's
        // rounds from it (`2 S + 8`, `4 S + 8`), so the tested model is made with this
        // market's own.
        let mut params = params;
        params.max_ratio_levels = ours.s2.markets[&MK].params.pos.steps_max as usize;
        assert_eq!(params.max_ratio_levels, 16, "the groups a token, in both");
        let t = tm::Market::genesis(params, &PEOPLE, &wallets, 0, world.pool.0, world.pool.1);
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
            now: world.start,
            ahead: world.start,
            orders: vec![],
            start: [vec![], vec![]],
            hold: false,
            unclaimed: vec![[0; 2]; PEOPLE.len()],
            report: Report::default(),
            mode: 0,
            repaid: false,
            made: [vec![], vec![]],
            chase: false,
            backs: vec![],
            paid: vec![],
            sur: 0,
            groups: vec![],
            handed: vec![],
            covered: vec![],
            paired: 0,
            misread: None,
            lines: vec![Line::default(); PEOPLE.len()],
            lead: vec![0; PEOPLE.len()],
            back: vec![0; PEOPLE.len()],
            short: vec![[0; 2]; PEOPLE.len()],
            spare_ratio: Default::default(),
            seen: Saw::default(),
            block: 1,
            at: world.start,
        };
        b.start = [
            (0..PEOPLE.len()).map(|i| b.held(i)).collect(),
            (0..PEOPLE.len()).map(|i| b.held_there(i)).collect(),
        ];
        b
    }

    /// TOKENS and PEOPLE: a person's two balances here, and there.
    /// CUSTODY, the one allowance a margin stream needs: here a person's collateral stays
    /// in their own margin row; the tested model takes the counted part out of the wallet
    /// and holds it for the level. So: spot plus margin rows here, the wallet plus what the
    /// level holds for the person there.
    fn held(&self, who: usize) -> [i128; 2] {
        let (spot, margin) = (Address::spot(PEOPLE[who]), Address::margin(PEOPLE[who], MK));
        let l = &self.ours.ledger;
        let mut held = [BASE, QUOTE]
            .map(|token| l.balance(&spot, token) as i128 + l.balance(&margin, token) as i128);
        // COVERS BY THE GROUP'S RECORD: what a covered row has yet to hand the pool's row is
        // in the row still and is not the person's (the read `position`, its `owes`).
        if let Some(now) = self.ours.position(PEOPLE[who], MK) {
            held[(now.token != QUOTE) as usize] -= now.owes as i128;
        }
        held
    }
    fn held_there(&self, who: usize) -> [i128; 2] {
        let mut held = [tm::BASE, tm::QUOTE].map(|token| self.t.wallet[who][token] as i128);
        for d in 0..2 {
            if let Some(p) = &self.t.debt[d].pos[who] {
                held[1 - d] += self.t.locked_at(d, p.units, p.level) as i128;
            }
        }
        held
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
        let a = self.here(PEOPLE[who], &ours);
        let b = self.there(&tested);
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
    fn place(&mut self, who: usize, m: u64, base: u64, side: u8) -> Result<(), String> {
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
            kind: 1,
        });
        let tested = tm::Action::Post {
            acct: who,
            hold,
            tick: tick(m),
            amount,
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
            mode: self.mode,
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
        let had = self.made[0].len();
        let (r, lent, sur) = match self.here(PEOPLE[who], &ours) {
            Ok(out) => match out.result {
                Answer::Take(r) => (r, out.more.lent, out.more.take.map_or(0, |t| t.surcharge)),
                other => return Err(format!("our answer to a take: {other:?}")),
            },
            Err(text) => return Err(format!("we refuse the take: {text}")),
        };
        self.sur = sur;
        // A LOAN (margin): the same atoms there, at the step we filed, BEFORE the trade (the
        // tested model's tests of a loan read the pool before the trade, as ours do).
        if let Some(l) = lent.filter(|l| l.borrowed > 0) {
            let (d, _, step) = self
                .position(who)
                .ok_or("we borrowed and have no position")?;
            self.there(&tm::Action::Borrow {
                acct: who,
                debt: d,
                amount: l.borrowed,
                level: step,
            })
            .map_err(|e| format!("the tested model refuses the loan: {}", e.0))?;
        }
        self.repaid = lent.is_some_and(|l| l.repaid > 0);
        // COVERS made in the same action, before the take: the pool the take found is the
        // pool as they left it (a cover buys the token owed and pays in the other, the fee
        // apart).
        let mut before = before;
        for made in &self.made[0][had..] {
            if made.from_pool != made.bought {
                return Err("a cover through the orders in a take's own action: this comparison of a take does not read it".to_string());
            }
            let paid = made.sold - made.fee;
            if made.token == 0 {
                before = (before.0 - made.bought, before.1 + paid);
            } else {
                before = (before.0 + paid, before.1 - made.bought);
            }
        }
        let after = self.pool();
        // The pool's part of our take, read from the pool itself.
        let (pool_base, pool_quote) = if buy {
            (before.0 - after.0, after.1 - before.1)
        } else {
            (after.0 - before.0, before.1 - after.1)
        };
        // MAKERS: ours are paid by claim; every open order is claimed now. A buy fills asks
        // (they earn quote), a sell bids (they earn base).
        if !self.hold {
            self.claims();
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
        // THE SPEED LIMIT CUT OUR TAKE (a play's sale sized to the limit as it stood with the
        // rounding allowance, `as_the_tested_model_counts`): the tested model, handed twice
        // as much from the same state, stops at the same atom. The take is then compared as
        // far as both filled it.
        if self.chase && r.base < amount {
            let mut asked = self.t.clone();
            let twice = tm::Action::Trade {
                acct: who,
                sell,
                amount: handed.saturating_mul(2),
                min_out: 0,
            };
            let filled = asked.apply(&twice).ok().and_then(|_| trade_of(&asked));
            let stops = filled.map(|t| {
                let base = if buy { t.out } else { t.relay_in + t.book_in };
                (base, t.stopped > 0)
            });
            if stops != Some((r.base, true)) {
                return Err(format!(
                    "the limit: ours stops the take at {} of {amount}; the tested model, handed twice as much (base filled, stopped): {stops:?}",
                    r.base
                ));
            }
        }
        self.there(&trade)
            .map_err(|e| format!("the tested model refuses the trade: {}", e.0))?;
        let t = trade_of(&self.t).ok_or("the tested model made no trade")?;
        self.report.fills.push(Fill {
            buy,
            ours: (r.base, r.quote, r.fee, pool_base, pool_quote),
            tested: t,
        });
        // THE FILL, part by part: the same atoms in both.
        if !(self.chase && r.base < amount) {
            same("the take's base", r.base, amount)?;
        }
        if self.chase {
            // THE COVER STREAMS read the surcharge (not a take the limit stops).
            if t.stopped > 0 {
                return Err(format!(
                    "the tested model stops: left unfilled {}; this comparison does not read it",
                    t.stopped
                ));
            }
            same("the surcharge in the take's fee", sur, t.surcharge)?;
        } else if t.surcharge > 0 || t.stopped > 0 {
            return Err(format!(
                "the tested model adds to the fee or stops: surcharge {}, left unfilled {}; this comparison reads neither, our fee {}",
                t.surcharge, t.stopped, r.fee
            ));
        }
        let (there_base, there_pool, there_orders) = if buy {
            (t.out, (t.relay_out, t.relay_in), (t.book_out, t.book_in))
        } else {
            (
                t.relay_in + t.book_in,
                (t.relay_in, t.relay_out),
                (t.book_in, t.book_out),
            )
        };
        same("the take's base", r.base, there_base)?;
        same("base through the pool", pool_base, there_pool.0)?;
        same("quote through the pool", pool_quote, there_pool.1)?;
        let (level_base, level_quote) = (r.base - pool_base, r.quote - pool_quote);
        same("base through the orders", level_base, there_orders.0)?;
        same("quote through the orders", level_quote, there_orders.1)?;
        same("the take's fee", r.fee, t.fee)?;
        let (ours_paid, ours_got) = if buy {
            (r.quote + r.fee, r.base)
        } else {
            (r.base + r.fee, r.quote)
        };
        same("what the taker hands over", ours_paid, t.handed)?;
        same("what the taker gets", ours_got, t.out)?;
        // MAKERS: what this take earned the one maker it reached, if his claim was held back.
        if let (true, Some((maker, _))) = (self.hold && level_base > 0, best) {
            let earned = if buy { level_quote } else { level_base };
            self.unclaimed[maker][buy as usize] += earned as i128;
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
            Op::Bid(who, m, base) => self.place(who, m, base, BUY),
            Op::Ask(who, m, base) => self.place(who, m, base, SELL),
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
                    // MAKERS: the cancel has paid what the order earned and was not claimed.
                    self.unclaimed[who][(side == SELL) as usize] = 0;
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
                same("base paid for the shares", e.paid_in.base, paid[tm::BASE])?;
                same(
                    "quote paid for the shares",
                    e.paid_in.quote,
                    paid[tm::QUOTE],
                )
            }
            Op::Leave(who, shares) => {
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

    fn compare(&mut self) -> Result<(), String> {
        let share = self.ours.markets[&MK].share_token;
        for (i, who) in PEOPLE.iter().enumerate() {
            let (ours, tested) = (self.held(i), self.held_there(i));
            for k in 0..2 {
                let (ours, tested) = (
                    ours[k] - self.start[0][i][k],
                    tested[k] - self.start[1][i][k],
                );
                // MAKERS: what an order earned and a cancel is about to pay.
                // COVERS: and what his position keeps fewer than the tested model's member,
                // found inside its bound by the comparison of positions (`compare_margin`).
                if ours + self.unclaimed[i][k] + self.short[i][k] != tested {
                    let under = match self.short[i][k] {
                        0 => String::new(),
                        n => format!("; his position keeps fewer inside its bound: {n}"),
                    };
                    return Err(format!(
                        "{who}'s {}: ours moved by {ours}, tested by {tested}; held back for the cancel that follows: {}{under}",
                        NAME[k], self.unclaimed[i][k]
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
        same("the pool's base", m.x, self.t.res[tm::BASE])?;
        same("the pool's quote", m.y, self.t.res[tm::QUOTE])?;
        if m.k != self.t.k {
            return Err(format!(
                "the product the pool is priced from: ours {}, tested {}",
                m.k, self.t.k
            ));
        }
        for (k, pot) in [m.fx, m.fy].into_iter().enumerate() {
            // FEE POTS: atoms times 2^32 there. COVERS: a cover's charge is the pool's in both;
            // there it is kept apart (`penalty`), here it goes to the fee pot with the fee.
            let all = self.t.fees[k] + self.t.penalty[k];
            let (there, fraction) = (all >> 32, all & ((1 << 32) - 1));
            if there != pot as u128 || fraction != 0 {
                return Err(format!(
                    "the {} fee pot: ours {pot}, tested {there} and {fraction} of 2^32",
                    NAME[k]
                ));
            }
        }
        // THE SURCHARGE POTS: atoms times 2^32 there, as the fee pots (empty in the streams
        // that decline a take with a surcharge).
        for (k, pot) in [m.sx, m.sy].into_iter().enumerate() {
            let all = self.t.surcharge[k];
            let (there, fraction) = (all >> 32, all & ((1 << 32) - 1));
            if there != pot as u128 || fraction != 0 {
                return Err(format!(
                    "the {} surcharge pot: ours {pot}, tested {there} and {fraction} of 2^32",
                    NAME[k]
                ));
            }
        }
        same("the shares in all", m.t, self.t.eq_total)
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
fn order_stream() -> Vec<Op> {
    let (who, size) = (MAKER, 500_000);
    vec![
        Op::Ask(who, 601, size),
        Op::Bid(who, 599, size),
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
        // What the take moved is the same atom for atom, and the fee is the stated part of
        // what the taker hands over.
        if buy {
            assert_eq!((f.ours.0, f.ours.1), (t.out, t.relay_in), "size {size}");
        } else {
            assert_eq!((f.ours.0, f.ours.1), (t.relay_in, t.out), "size {size}");
        }
        assert_eq!(f.ours.2, fee_inside(t.relay_in), "size {size}");
        assert_eq!(t.fee, f.ours.2, "size {size}");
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
    let r = agree(&order_stream());
    // The stream is what its comment says: these takes reach an order, those do not.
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

// ----- margin, part 2: streams with loans --------------------------------------------------
//
// THE MAPPINGS (margin), each made where its function stands:
// - CUSTODY, the one allowance: `held` and `held_there` above.
// - A LOAN: here a margin take borrows what its margin row lacks and trades, in one action,
//   and files the position from the margin row. There: `Borrow` of the same atoms at the step
//   this model filed, before the trade (in `take`), then the trade.
// - A PAYMENT: here the opposite margin trade, or a move of the token owed into the margin
//   row, pays back by parts per million of the units. There: the trade, then `Repay` with the
//   parts per million that remove the same units; all of them is a million (`settle_there`).
// - FILING: here the person's own action files the position again. There: `SetLevel` to the
//   step this model filed, when it differs (`settle_there`).
// - TIME: the tested model charges interest when the block comes; this model at the first
//   action of a later second. A stream never lets time pass twice with no action between, and
//   the debt, the rate and the interest earned are compared after that action.
// - This model's 1.25 is not the tested model's: the streams stay far above both, so every
//   action is accepted by both. NOT in the streams: refused actions, margin orders (the loan
//   when the order is posted is this exchange's own), forced covers.

/// A step of a margin stream: the model crate's own (`scenarios2::StreamOp`), so that the
/// cover streams the judge compares are the ones `ex-vec gen` writes as vectors.
use ex_model::scenarios2::StreamOp as MOp;
use ex_model::scenarios2::{StreamWorld, COVER_WORLD, PLAY_WORLD};

impl Both {
    /// Both models as a margin stream begins: ours with bit 1 open too, and its clock
    /// stepped once so that the debt rows are made in the second the tested market is.
    fn margin(faults: Faults) -> Both {
        let mut b = Both::new(faults);
        b.ours
            .apply(1, "ex", &Action::Two(Action2::SetOpen { bits: PARTS | 1 }))
            .expect("margin opens");
        b.as_the_tested_model_counts(None, None);
        b.ours
            .apply(1, PEOPLE[0], &Action::Two(Action2::Poke { market: MK }))
            .expect("the first clock step");
        b
    }

    /// Our position: the token owed (0 base, 1 quote), its units, its step. THE READ
    /// `position` (the row brought to date against its group's record), never the row. None:
    /// no row, or its group was covered whole and nothing is owed.
    fn position(&self, who: usize) -> Option<(usize, u128, i32)> {
        self.ours
            .position(PEOPLE[who], MK)
            .filter(|p| p.units > 0)
            .map(|p| ((p.token == QUOTE) as usize, p.units, p.step))
    }

    /// After our action: the tested model pays back the units we paid back (`paid`: our
    /// action did pay), and stands on the step we filed.
    fn settle_there(&mut self, who: usize, paid: bool) -> Result<(), String> {
        let ours = self.position(who);
        for d in 0..2 {
            let Some(there) = self.t.debt[d].pos[who].clone() else {
                continue;
            };
            let left = match ours {
                Some((token, units, _)) if token == d => units,
                _ => 0,
            };
            if left == there.units {
                continue;
            }
            if !paid || left > there.units {
                return Err(format!(
                    "{}'s units of {} debt: ours {left}, tested {}",
                    PEOPLE[who], NAME[d], there.units
                ));
            }
            let n = there.units - left;
            let ppm = if left == 0 {
                1_000_000
            } else {
                (n * 1_000_000).div_ceil(there.units)
            };
            if left != 0 && there.units * ppm / 1_000_000 != n {
                return Err(format!(
                    "no parts per million remove the {n} units we removed of {}",
                    there.units
                ));
            }
            self.there(&tm::Action::Repay {
                acct: who,
                debt: d,
                ppm: ppm as u32,
            })
            .map_err(|e| format!("the tested model refuses the payment: {}", e.0))?;
        }
        if let Some((d, _, step)) = ours {
            match self.t.debt[d].pos[who].clone() {
                Some(p) if p.level != step => self
                    .there(&tm::Action::SetLevel {
                        acct: who,
                        debt: d,
                        level: step,
                    })
                    .map_err(|e| format!("the tested model refuses the step {step}: {}", e.0))?,
                Some(_) => {}
                None => {
                    return Err(format!(
                        "{} owes here and not in the tested model",
                        PEOPLE[who]
                    ))
                }
            }
        }
        Ok(())
    }

    fn moved(&mut self, who: usize, token: usize, amount: u64, into: bool) -> Result<(), String> {
        self.the_row_as_written(who)?;
        let owes = self.position(who).map(|p| p.0);
        let (market, token_id) = (MK, [BASE, QUOTE][token]);
        let action = if into {
            Action::ToMargin {
                market,
                token: token_id,
                amount,
            }
        } else {
            Action::ToSpot {
                market,
                token: token_id,
                amount,
            }
        };
        self.here(PEOPLE[who], &action)
            .map_err(|e| format!("we refuse the move: {e}"))?;
        // A move of the token owed into the margin row pays back.
        self.settle_there(who, into && owes == Some(token))
    }

    /// One step of a margin stream in both models.
    fn op(&mut self, op: MOp) -> Result<(), String> {
        match op {
            MOp::Wait(secs) => self.step(Op::Wait(secs)),
            MOp::Poke(who) => self.step(Op::Poke(who)),
            MOp::Put(who, token, amount) => self.moved(who, token, amount, true),
            MOp::Out(who, token, amount) => self.moved(who, token, amount, false),
            MOp::Buy(who, base) => self.margin_take(who, true, base),
            MOp::Sell(who, base) => self.margin_take(who, false, base),
            MOp::Take(who, buy, base) => self.take(who, buy, base),
            MOp::Ask(who, m, base) => self.place(who, m, base, SELL),
            MOp::Bid(who, m, base) => self.place(who, m, base, BUY),
            MOp::LeastCover(atoms) => self.least_cover(atoms),
            MOp::Line(ppm) => self.line(ppm),
        }
    }

    /// MAKERS: ours are paid by claim, and a cover fills orders as a take does: every open
    /// order is claimed after each action (not after a wait: the claim would be the block's
    /// first action here and no action there). A claim that pays nothing is refused; one
    /// that is taken may hand over for the covered (its collection), which is noted.
    fn claims(&mut self) {
        for (maker, _, _, order) in self.orders.clone() {
            let _ = self.here(PEOPLE[maker], &Action::Claim { order });
        }
    }

    fn margin_take(&mut self, who: usize, buy: bool, base: u64) -> Result<(), String> {
        self.the_row_as_written(who)?;
        self.mode = 1;
        let done = self.take(who, buy, base);
        self.mode = 0;
        done?;
        self.settle_there(who, self.repaid)
    }

    /// WHERE THE TESTED MODEL'S SIDE IS SET FOR THE HAND-OVER (the one place; with
    /// `what_a_whole_cover_left`, below). A hand-over that answers for `k` covers rounds a
    /// member's units once where the tested model rounded them `k` times: his row can stand
    /// up to `k - 1` units under its member (held to exactly that, `hand_overs`), and the
    /// units no member answers for stay in the group's until its last member leaves the
    /// step, when they leave the token's units (a choice of this build; the tested model
    /// has no such units). Nothing is set while he stands: its member goes on from where it
    /// is, and every comparison allows him the units it found him under it. WHEN HE ACTS
    /// FOR HIMSELF (a move, a margin take: he leaves his step here and is filed anew), its
    /// member is set to the row this model wrote: the units fewer, out of its level and out
    /// of the token's units; the collateral its level counted for them to its rounding (the
    /// pool's, as here). From there the two are compared to the atom again.
    ///
    /// NOT JUDGED (an error names it, nothing is passed over): a member whose row keeps
    /// fewer atoms than the tested model's level would count for his units (its rounding
    /// would have handed them back; it has no figure for a member's collateral but what his
    /// units count) acts for himself.
    fn the_row_as_written(&mut self, who: usize) -> Result<(), String> {
        let Some(now) = self.ours.position(PEOPLE[who], MK).filter(|p| p.units > 0) else {
            return Ok(());
        };
        let d = (now.token == QUOTE) as usize;
        let Some(p) = self.t.debt[d].pos[who].clone() else {
            return Ok(());
        };
        if self.back[who] > 0 {
            return Err(format!(
                "NOT JUDGED: {} acts for himself with {} atoms the tested model's rounding would have handed back to him",
                PEOPLE[who], self.back[who]
            ));
        }
        // (Held inside its bound by the last comparison.)
        let fewer = p.units.saturating_sub(now.units);
        if fewer == 0 {
            return Ok(());
        }
        let before = self.t.locked_at(d, p.units, p.level);
        let after = self.t.locked_at(d, now.units, p.level);
        let debt = &mut self.t.debt[d];
        debt.pos[who] = Some(tm::Pos {
            level: p.level,
            units: now.units,
        });
        debt.shares -= fewer;
        let level = debt.levels.get_mut(&p.level).expect("his level");
        level.units -= fewer;
        level.locked -= before - after;
        self.t.surplus_dust[1 - d] += ex_model::margin::fp(before - after);
        (self.lead[who], self.lines[who].units) = (0, now.units);
        self.seen.sets += 1;
        Ok(())
    }

    /// The same for a member covered WHOLE: the tested model paid him his part of what the
    /// cover left at the cover; his hand-over here left him `less` atoms fewer (held inside
    /// its bound, `hand_overs`). They are taken from its wallet to its rounding.
    fn what_a_whole_cover_left(&mut self, who: usize, token: usize, less: u64) {
        if less > 0 {
            self.t.wallet[who][token] -= less;
            self.t.surplus_dust[token] += ex_model::margin::fp(less);
            self.seen.sets += 1;
        }
    }

    /// EACH COVER OF A GROUP against the tested model's cover of that level: the debt
    /// bought, what it cost the group and the charge, to the atom; and
    /// - THE UNITS (a cover in part): this model keeps spare units for its members'
    ///   roundings, at most one a member but one: it takes at most `members - 1` units
    ///   fewer than the tested model's members add up to (and one more for each member the
    ///   tested model holds above this model's row);
    /// - THE COLLATERAL A UNIT IT WROTE: the tested model's own formula on what ITS cover
    ///   left its level and on this group's units kept. (A group of one: the tested
    ///   model's figure itself, which the comparison of the steps holds.)
    /// - A WHOLE COVER: what it left of the group's collateral.
    fn group_covers(&mut self) -> Result<(), String> {
        if self.paired != self.groups.len() {
            return Err(format!(
                "the groups covered: ours {}, the tested model's levels {}",
                self.groups.len(),
                self.paired
            ));
        }
        for c in std::mem::take(&mut self.covered) {
            let (g, n) = (&c.g, c.members);
            let of = format!("{} step {}", NAME[(g.token == QUOTE) as usize], g.step);
            same(
                &format!("the members of the group covered on the {of}"),
                g.members as u64,
                n as u64,
            )?;
            same(
                &format!("what the cover of the {of} bought"),
                g.bought,
                c.debt,
            )?;
            same(
                &format!("what the cover of the {of} cost the group"),
                g.cost,
                c.charge,
            )?;
            same(
                &format!("the charge of the cover of the {of}"),
                g.charge,
                c.penalty,
            )?;
            if g.num == 0 {
                same(
                    &format!("what the whole cover of the {of} left"),
                    g.surplus,
                    c.surplus,
                )?;
            } else {
                let most = (n as u128 - 1) + c.above as u128;
                if c.units > g.covered + most {
                    return Err(format!(
                        "the units the cover of the {of} took: ours {}, the tested model's members add up to {} (fewer by at most {most})",
                        g.covered, c.units
                    ));
                }
                self.seen.spare_most = self.seen.spare_most.max(c.units.saturating_sub(g.covered));
                let keep = g.units - g.covered;
                let formula = w(((c.surplus - n as u64) as u128) << 64)
                    .div_floor(w(keep))
                    .shl(ex_model::margin::FINE);
                if g.written != formula {
                    return Err(format!(
                        "the collateral a unit the cover of the {of} wrote: ours {:?} over 2^64; the tested model's formula on what its cover left its level ({} atoms, {n} members) and the group's {keep} units: {:?}",
                        g.written.shr(64).to_u128(),
                        c.surplus,
                        formula.shr(64).to_u128()
                    ));
                }
                if n > 1 {
                    self.spare_ratio
                        .insert(((g.token == QUOTE) as usize, g.step));
                }
            }
            self.seen.covers += 1;
            self.seen.members_most = self.seen.members_most.max(n);
        }
        Ok(())
    }

    /// EACH HAND-OVER against the tested model's member as its own lines have him at that
    /// cover (`Line`; a hand-over answers for the covers up to its own number). For `k`
    /// covers, EXACTLY the bounds of the notes (22 Dec, "THE ROUNDINGS"):
    /// - units: never more than the tested model's; fewer by at most `k - 1` (and what the
    ///   last comparison found him under it: its member was not set since);
    /// - `principal`, `cost`: never more than by the tested model's units covered; lower by
    ///   at most `k - 1` and the part of the units he holds fewer;
    /// - his part of what the covers bought and of their charge: within `k - 1` atoms;
    /// - covered whole: what he keeps of what the cover left: never more; fewer by the part
    ///   of the units he answers fewer for, and what would have been handed back to him.
    /// `k = 1`: every figure to the atom. (His counted collateral while he stands is held
    /// against the tested model's level after every step, `compare_margin`.)
    /// Answers, for each who still stands, the collateral his row held before the hand-over.
    fn hand_overs(&mut self) -> Result<Vec<(usize, u64)>, String> {
        let mut stands = vec![];
        for (who, now) in std::mem::take(&mut self.handed) {
            let name = PEOPLE[who];
            let k = now.covers;
            let mut line = std::mem::take(&mut self.lines[who]);
            let n = line.parts.iter().take_while(|p| p.seq <= now.seq).count();
            let parts: Vec<Part> = line.parts.drain(..n).collect();
            if k == 0 || k as usize != parts.len() {
                return Err(format!(
                    "{name}'s hand-over answers for {k} covers; the tested model covered him {} times since his row was written",
                    parts.len()
                ));
            }
            let (mut bought, mut charged, mut whole) = (0u64, 0u64, None);
            for p in &parts {
                bought += p.bought;
                charged += p.charged;
                line.cost.0 -=
                    ex_model::margin::paid_part(line.cost.0, p.covered, p.units, Faults::NONE);
                line.cost.1 -=
                    ex_model::margin::paid_part(line.cost.1, p.covered, p.units, Faults::NONE);
                line.units = p.units - p.covered;
                if let Some((all, surplus)) = p.whole {
                    whole = Some((p.units, all, surplus));
                }
            }
            let (ours, tested) = match whole {
                Some((stood, _, _)) => (now.answers, stood),
                None => (now.units, line.units),
            };
            let allowed = self.lead[who] + (k as u128 - 1);
            let fewer = tested
                .checked_sub(ours)
                .filter(|f| *f <= allowed && (whole.is_none() || now.units == 0))
                .ok_or_else(|| {
                    format!(
                        "{name}'s units at a hand-over for {k} covers: ours {ours}, tested {tested} (never more; fewer by at most {allowed})"
                    )
                })?;
            for (what, was, is, then) in [
                ("principal", line.cost.0, now.principal, line.then.0),
                ("cost", line.cost.1, now.cost, line.then.1),
            ] {
                let most = (k as u128 - 1) + ceil_of(then as u128, fewer, line.then.2);
                let lower = was.checked_sub(is).filter(|d| *d as u128 <= most).ok_or_else(|| {
                    format!(
                        "{name}'s {what} at a hand-over for {k} covers: ours {is}; by the tested model's units covered {was} (never more; lower by at most {most})"
                    )
                })?;
                self.seen.cost_lower = self.seen.cost_lower.max(lower);
            }
            for (what, is, was) in [
                ("bought", now.repaid, bought),
                ("charged", now.charge, charged),
            ] {
                if is.abs_diff(was) > k as u64 - 1 {
                    return Err(format!(
                        "{name}'s part of what {k} covers {what}: ours {is}; by his units of the tested model's levels {was} (within {})",
                        k - 1
                    ));
                }
                self.seen.part_off = self.seen.part_off.max(is.abs_diff(was));
            }
            let s = &mut self.seen;
            s.hand_overs += 1;
            s.many += (k > 1) as u64;
            s.covers_most = s.covers_most.max(k);
            s.units_fewer = s.units_fewer.max(fewer);
            s.handed_fewer += (fewer > 0) as u64;
            if let Some((stood, all, surplus)) = whole {
                let left = floor_of(surplus as u128, stood, all) as u64;
                let most = ceil_of(surplus as u128, fewer, all) as u64
                    + left.saturating_sub(now.keeps + now.owes);
                let less = left.checked_sub(now.keeps).filter(|l| *l <= most).ok_or_else(|| {
                    format!(
                        "what the whole cover left {name}: his row keeps {}, the tested model paid him {left} (never more; fewer by at most {most})",
                        now.keeps
                    )
                })?;
                s.atoms_fewer = s.atoms_fewer.max(less);
                let token = (now.token != QUOTE) as usize;
                self.what_a_whole_cover_left(who, token, less);
                self.lead[who] = 0;
                if !line.parts.is_empty() {
                    return Err(format!(
                        "{name} was covered whole and the tested model covered him again"
                    ));
                }
                line = Line::default();
            } else {
                self.lead[who] = fewer;
                line.cost = (now.principal, now.cost);
                line.then = (now.principal, now.cost, now.units);
                stands.push((who, now.keeps + now.owes));
            }
            self.lines[who] = line;
        }
        Ok(stands)
    }

    /// MARGIN, after every step: each token's debt, its steps, and EVERY PERSON'S POSITION
    /// AS IT TRULY IS NOW (the read `position`, never the row) against the tested model's
    /// member. `charged`: both have charged interest up to now (TIME, above).
    ///
    /// A POSITION. Its step; its units: never more than the tested model's member, fewer by
    /// at most what the last hand-over left him under it and `k - 1` for the `k` covers the
    /// read answers for (one cover, and none: to the unit). ITS COUNTED COLLATERAL: never
    /// more than the tested model's level counts for its member; fewer by no more than the
    /// collateral of the units he holds fewer, and by what its rounding would have handed
    /// back to him (nothing is handed back here). WHAT HE OWES, atoms: the same.
    ///
    /// A STEP. Who stands on it; whether a cover wrote its collateral a unit, and the figure
    /// (but where a cover of a group of several wrote it: held at the cover, `group_covers`).
    /// Its units: the tested model's level's and the units no member answers for (a group
    /// of one: the level's, to the unit). Its counted collateral: what its members keep,
    /// and while some of them have not handed over, at most the atoms it keeps for their
    /// roundings; the tested model's level counts what ITS members count.
    ///
    /// A TOKEN'S DEBT. Its units: the tested model's and the units its steps keep that no
    /// member answers for. With none of those: the debt, the interest earned, to the last
    /// bit. With some: the debt is theirs too, and what is held is every borrower's debt in
    /// atoms and the rounding below. The rate, always.
    ///
    /// THE ROUNDING (one figure here, `residual`; two there, `residual` and
    /// `surplus_dust`): what this model booked and the atoms its groups still keep for
    /// their members' roundings are what the tested model booked, the atoms its members
    /// count more than ours keep, and the debt of the units no member answers for.
    fn compare_margin(&mut self, charged: bool) -> Result<(), String> {
        if let Some(e) = self.misread.take() {
            return Err(e);
        }
        self.group_covers()?;
        let stands = self.hand_overs()?;
        self.seen.steps += 1;
        let book = &self.ours.s2.margin;
        let (mut lead, mut back, mut lines) =
            (self.lead.clone(), self.back.clone(), self.lines.clone());
        let mut short = vec![[0i128; 2]; PEOPLE.len()];
        let mut seen = self.seen;
        // Atoms of each token: what our groups still keep for roundings; what the tested
        // model's members count more than ours keep; and the debt of the spare units.
        let (mut pending, mut under, mut spare_debt) = ([0u64; 2], [0u64; 2], [0i128; 2]);
        for (d, token) in [BASE, QUOTE].into_iter().enumerate() {
            let c = 1 - d;
            let (ours, there) = (&book.debts[&(MK, token)], &self.t.debt[d]);
            // Each step's members: what they keep, their units, the atoms under.
            let mut sums: std::collections::BTreeMap<i32, (u64, u128, u64)> = Default::default();
            for who in 0..PEOPLE.len() {
                let name = PEOPLE[who];
                let row = book.positions.get(&(name.to_string(), MK));
                let read = self
                    .ours
                    .position(name, MK)
                    .filter(|p| (p.token == QUOTE) as usize == d);
                let member = there.pos[who].as_ref();
                match (read.as_ref().filter(|p| p.units > 0), member) {
                    (None, None) => {
                        // Covered whole and not handed over: what the cover left him.
                        let (Some(r), Some(row)) = (&read, row) else {
                            continue;
                        };
                        let part = lines[who]
                            .parts
                            .iter()
                            .find_map(|p| p.whole.map(|w| (p.units, w)));
                        let Some((stood, (all, surplus))) = part else {
                            return Err(format!(
                                "{name} was covered whole here and not in the tested model"
                            ));
                        };
                        let allowed = lead[who] + (r.covers as u128).saturating_sub(1);
                        let fewer = stood.checked_sub(r.answers).filter(|f| *f <= allowed).ok_or_else(|| {
                            format!(
                                "{name}'s units as a whole cover found them: ours {}, tested {stood} (never more; fewer by at most {allowed})",
                                r.answers
                            )
                        })?;
                        let left = floor_of(surplus as u128, stood, all) as u64;
                        let most = ceil_of(surplus as u128, fewer, all) as u64
                            + left.saturating_sub(r.keeps + r.owes);
                        let less = left.checked_sub(r.keeps).filter(|l| *l <= most).ok_or_else(|| {
                            format!(
                                "what the whole cover left {name}: his row keeps {}, the tested model paid him {left} (never more; fewer by at most {most})",
                                r.keeps
                            )
                        })?;
                        short[who][c] = less as i128;
                        under[c] += less;
                        seen.units_fewer = seen.units_fewer.max(fewer);
                        seen.units_times += (fewer > 0) as u64;
                        seen.atoms_fewer = seen.atoms_fewer.max(less);
                        seen.atoms_times += (less > 0) as u64;
                        // (What his closed group still keeps for him is counted below.)
                        let _ = row;
                    }
                    (Some(r), Some(p)) => {
                        if r.step != p.level {
                            return Err(format!(
                                "the {} steps: {name} stands on {} here and on {} in the tested model",
                                NAME[d], r.step, p.level
                            ));
                        }
                        if r.covers as usize != lines[who].parts.len() {
                            return Err(format!(
                                "{name}'s position answers for {} covers; the tested model covered him {} times since his row was written",
                                r.covers,
                                lines[who].parts.len()
                            ));
                        }
                        let allowed = lead[who] + (r.covers as u128).saturating_sub(1);
                        let fewer = p.units.checked_sub(r.units).filter(|f| *f <= allowed).ok_or_else(|| {
                            format!(
                                "{name}'s units of {} debt: ours {}, tested {} (never more; fewer by at most {allowed})",
                                NAME[d], r.units, p.units
                            )
                        })?;
                        let ratio = book.ratio(MK, token, r.step, Faults::NONE);
                        let lock = self.t.locked_at(d, p.units, p.level);
                        let for_fewer = match fewer {
                            0 => 0,
                            _ => ex_model::margin::counted(fewer, ratio).ok_or("overflow")?,
                        };
                        // What the tested model's rounding would have handed back: to a
                        // row still behind, now; to one a hand-over of this step wrote,
                        // from here on.
                        let mut now_back = 0;
                        if r.covers > 0 {
                            now_back = lock.saturating_sub(r.keeps + r.owes);
                        } else if let Some((_, then)) = stands.iter().rev().find(|h| h.0 == who) {
                            back[who] += lock.saturating_sub(*then);
                        }
                        let most = for_fewer + back[who] + now_back;
                        let less = lock.checked_sub(r.keeps).filter(|l| *l <= most).ok_or_else(|| {
                            format!(
                                "{name}'s collateral counted on the {} step {}: ours {}, tested {lock} (never more; fewer by at most {most})",
                                NAME[d], r.step, r.keeps
                            )
                        })?;
                        if charged {
                            let a = ex_model::margin::owed(r.units, ours.sd, ours.shares);
                            let b = ex_model::margin::owed(p.units, there.sd, there.shares);
                            if a > b || (fewer == 0 && a != b) {
                                return Err(format!(
                                    "what {name} owes of {}: ours {a}, tested {b}",
                                    NAME[d]
                                ));
                            }
                        }
                        short[who][c] = less as i128;
                        under[c] += less;
                        let sum = sums.entry(r.step).or_default();
                        (sum.0, sum.1, sum.2) = (sum.0 + r.keeps, sum.1 + r.units, sum.2 + less);
                        seen.units_fewer = seen.units_fewer.max(fewer);
                        seen.units_times += (fewer > 0) as u64;
                        seen.atoms_fewer = seen.atoms_fewer.max(less);
                        seen.atoms_times += (less > 0) as u64;
                        seen.reads_most = seen.reads_most.max(r.covers);
                        if r.covers == 0 {
                            // Up to date: the tested model's lines go on from its member,
                            // what the loan cost from the row.
                            let row = row.expect("a position has a row");
                            lead[who] = fewer;
                            lines[who].units = p.units;
                            lines[who].cost = (row.principal, row.cost);
                            lines[who].then = (row.principal, row.cost, row.units);
                        }
                    }
                    (a, b) => {
                        return Err(format!(
                        "the {} steps: {name} stands at {:?} here and at {:?} in the tested model",
                        NAME[d],
                        a.map(|r| (r.step, r.units)),
                        b.map(|p| (p.level, p.units))
                    ))
                    }
                }
            }
            // THE STEPS.
            let spare = ours.shares.checked_sub(there.shares).ok_or_else(|| {
                format!(
                    "the {} debt's units: ours {}, tested {}",
                    NAME[d], ours.shares, there.shares
                )
            })?;
            let steps: Vec<(i32, &ex_model::margin::Step)> = book
                .steps
                .range((MK, token, i32::MIN)..=(MK, token, i32::MAX))
                .map(|((_, _, step), s)| (*step, s))
                .collect();
            let (here, levels): (Vec<i32>, Vec<i32>) = (
                steps.iter().map(|s| s.0).collect(),
                there.levels.keys().copied().collect(),
            );
            if here != levels {
                return Err(format!(
                    "the {} steps: ours {here:?}, tested {levels:?}",
                    NAME[d]
                ));
            }
            let mut over = 0u128;
            for ((step, s), l) in steps.iter().zip(there.levels.values()) {
                let (keeps, units, less) = sums.get(step).copied().unwrap_or_default();
                if s.members as usize != l.members.len() {
                    return Err(format!(
                        "the {} steps: on step {step} stand {} here and {} in the tested model",
                        NAME[d],
                        s.members,
                        l.members.len()
                    ));
                }
                let written = !self.spare_ratio.contains(&(d, *step));
                if s.ratio.is_zero() != (l.ratio == 0) || (written && s.ratio != w(l.ratio).shl(64))
                {
                    return Err(format!(
                        "the exact collateral a unit on the {} step {step}: ours {:?}, tested {} times 2^64",
                        NAME[d], s.ratio, l.ratio
                    ));
                }
                let more = s
                    .units
                    .checked_sub(l.units)
                    .filter(|m| s.members > 1 || *m == 0)
                    .ok_or_else(|| {
                        format!(
                            "the {} steps: the units of step {step}: ours {}, tested {}",
                            NAME[d], s.units, l.units
                        )
                    })?;
                over += more;
                let ratio = book.ratio(MK, token, *step, Faults::NONE);
                let kept = s.locked.checked_sub(keeps);
                let most = match (s.behind, s.units.saturating_sub(units)) {
                    (0, _) => 0,
                    (_, 0) => s.slack,
                    (_, spare) => {
                        s.slack + ex_model::margin::counted(spare, ratio).ok_or("overflow")?
                    }
                };
                let kept = kept.filter(|k| *k <= most).ok_or_else(|| {
                    format!(
                        "the {} steps: step {step} counts {} and its members keep {keeps} (it keeps for their roundings at most {most})",
                        NAME[d], s.locked
                    )
                })?;
                if l.locked != keeps + less {
                    return Err(format!(
                        "the {} steps: the tested model's level {step} counts {}; its members here keep {keeps} and stand {less} atoms under its members",
                        NAME[d], l.locked
                    ));
                }
                pending[c] += kept;
            }
            if over != spare {
                return Err(format!(
                    "the {} debt's units: ours {} are {spare} more than the tested model's; the steps keep {over} that no member answers for",
                    NAME[d], ours.shares
                ));
            }
            // The groups covered whole: what they still keep for members who have not
            // handed over is theirs or the pool's rounding.
            for ((_, _, step, round), cl) in book
                .closed
                .range((MK, token, i32::MIN, 0)..=(MK, token, i32::MAX, u32::MAX))
            {
                let mut keeps = 0u64;
                for name in PEOPLE {
                    let row = book.positions.get(&(name.to_string(), MK));
                    if row.is_some_and(|p| (p.token, p.step, p.round) == (token, *step, *round)) {
                        keeps += self.ours.position(name, MK).map_or(0, |r| r.keeps);
                    }
                }
                pending[c] += cl.left.checked_sub(keeps).ok_or_else(|| {
                    format!(
                        "the {} steps: the group covered whole on step {step} has {} left and its members keep {keeps}",
                        NAME[d], cl.left
                    )
                })?;
            }
            let differ = |what: &str, a: u128, b: u128| {
                Err(format!("the {} {what}: ours {a}, tested {b}", NAME[d]))
            };
            if charged && spare == 0 && ours.sd != there.sd {
                return differ("debt", ours.sd, there.sd);
            }
            if charged && ours.sd < there.sd {
                return differ("debt", ours.sd, there.sd);
            }
            // (Our market was made in the world's first second, the tested one in second 0.)
            let since = there.rate_time + self.ahead as u64;
            if charged && (ours.rate, ours.rate_time as u64) != (there.rate, since) {
                return Err(format!(
                    "the {} rate: ours {} since {}, tested {} since {} (and the {} s ours began after)",
                    NAME[d], ours.rate, ours.rate_time, there.rate, there.rate_time, self.ahead
                ));
            }
            if charged && spare == 0 && ours.earned != self.t.equity_interest[d] {
                return differ("interest earned", ours.earned, self.t.equity_interest[d]);
            }
            if spare > 0 {
                spare_debt[d] = (ours.sd as i128 - there.sd as i128)
                    - (ours.earned as i128 - self.t.equity_interest[d] as i128);
            }
        }
        // THE ROUNDING of each token.
        for (d, token) in [BASE, QUOTE].into_iter().enumerate() {
            let ours = book.debts[&(MK, token)].residual + ex_model::margin::fp(pending[d]);
            let tested =
                self.t.residual[d] + self.t.surplus_dust[d] + ex_model::margin::fp(under[d]);
            // (With units no member answers for, their debt is in it; compared when both
            // have charged interest up to now.)
            if spare_debt[d] != 0 && !charged {
                continue;
            }
            if ours as i128 != tested as i128 + spare_debt[d] {
                return Err(format!(
                    "the {} rounding of payments and covers: ours {} with the {} atoms its groups keep for their members' roundings; tested {} with the {} atoms its members count more and {} of debt no member answers for",
                    NAME[d],
                    ours,
                    pending[d],
                    tested,
                    under[d],
                    spare_debt[d]
                ));
            }
        }
        (self.lead, self.back, self.lines, self.short, self.seen) =
            (lead, back, lines, short, seen);
        // The steps gone take their mark with them.
        let book = &self.ours.s2.margin;
        self.spare_ratio
            .retain(|(d, step)| book.steps.contains_key(&(MK, [BASE, QUOTE][*d], *step)));
        (self.groups, self.paired) = (vec![], 0);
        Ok(())
    }
}

/// A margin stream through both. `Err`: the first difference, with its step.
fn judge_margin(stream: &[MOp], faults: Faults) -> Result<(), String> {
    let mut b = Both::margin(faults);
    let mut charged = true;
    for (i, op) in stream.iter().enumerate() {
        if let MOp::Wait(_) = *op {
            assert!(charged, "time passes twice with no action between");
            charged = false;
        }
        let done = b.op(*op);
        charged |= !matches!(op, MOp::Wait(_));
        done.and_then(|_| b.compare_margin(charged))
            .and_then(|_| b.compare())
            .map_err(|e| format!("step {i} ({op:?}): {e}"))?;
    }
    Ok(())
}

/// Owing base: two borrowers, interest, a rate that steps, payments in part and in whole,
/// collateral taken out.
fn short_stream() -> Vec<MOp> {
    use MOp::*;
    vec![
        Put(TAKER, 1, 200_000_000),
        Sell(TAKER, 500_000),
        Wait(3_000),
        Poke(OTHER),
        Put(OTHER, 1, 100_000_000),
        Sell(OTHER, 300_000),
        Wait(86_400),
        Poke(MAKER),
        Buy(TAKER, 200_000),
        Out(TAKER, 1, 20_000_000),
        Wait(600),
        Buy(TAKER, 400_000),
        Wait(7_200),
        Buy(OTHER, 400_000),
    ]
}

/// Owing quote: a purchase with borrowed quote, a move of quote that pays part back, a sale
/// that pays more, a move that pays all.
fn long_stream() -> Vec<MOp> {
    use MOp::*;
    vec![
        Put(MAKER, 0, 400_000),
        Buy(MAKER, 500_000),
        Wait(5_000),
        Put(MAKER, 1, 20_000_000),
        Wait(600),
        Sell(MAKER, 300_000),
        Wait(90_000),
        Put(MAKER, 1, 100_000_000),
    ]
}

#[test]
fn margin_streams_agree_with_the_tested_model() {
    for stream in [short_stream(), long_stream()] {
        judge_margin(&stream, Faults::NONE).unwrap_or_else(|e| panic!("the two differ at {e}"));
    }
}

/// Each comparison of a margin stream, seen red from a fault planted in OUR model.
#[test]
fn margin_faults_are_seen() {
    for (fault, says) in [
        (Fault::MgCollateralPooled, "taker's quote"),
        (Fault::MgInterestByTheHour, "what taker owes of base:"),
        (Fault::MgUnitsRoundDown, "units of base debt"),
        (Fault::MgRateOneStep, "the base rate"),
        (Fault::MgInterestNotBooked, "the base interest earned"),
        (Fault::MgResidualDropped, "the base rounding of payments"),
        (Fault::MgStepNotLeft, "the base steps"),
        (Fault::MgPaymentRoundsUp, "parts per million"),
    ] {
        let e = judge_margin(&short_stream(), Faults::one(fault))
            .expect_err(&format!("{} is not seen", fault.name()));
        assert!(e.contains(says), "{}: seen, but as: {e}", fault.name());
    }
}

// ----- margin, part 3: forced covers ------------------------------------------------------
//
// THE TESTED MODEL RUNS WITH ITS OWN FIGURES (`Params::r4()`), its no chase window with them
// (600 s, which is this model's `chaseWindow`).
// - THE OPENING MARGIN. This exchange's 1.25 is its own, and under it no position comes to
//   its line in a stream of a few steps. `openMarginPpm` is set to 1,000,000 here: a loan is
//   then held to the tested model's own bound for a new loan, and a position can stand near
//   its line.
// - A COVER: after every step the covers each model made in it are compared, figure for
//   figure (`Made`), with all that the margin comparison reads (the debt, the steps with the
//   exact collateral a unit a cover in part wrote, who stands where, every person's holdings
//   under the custody allowance, the pool, the fee pots) and the slow average, which goes
//   with a cover's purchases.
// - THE DEVIATION: its three stored figures and the deviation, after every step, in a world
//   whose market is made at a whole sample: the plays' world and the cover streams', both
//   made at second 300. The tested model's market is always made at second 0. (A market
//   made between two samples begins its first sample as ruled on 20 Dec, a case the tested
//   model does not have; that rule has its own vector and hand test.)
// - NO CHASE: after every step the chase row of each token (the tested model's clock begins
//   before ours by the second ours was made at) and, after every action, the bands a pool
//   leg pays for each token handed in: the surcharge's and the no chase bands, the greater
//   at every reserve. A take's surcharge is the tested model's, and the surcharge pots.
// - THE CHARGE and THE ROUNDING: one pot and one figure a token here (the fee pot; the debt
//   row's `residual`), two each there (`fees` and `penalty`; `residual` and `surplus_dust`).
// - A COVER AND ITS MEMBERS (22 Dec): a cover here writes its group's record alone, and each
//   member is brought to date by his hand-over (his own next action, or the collection). The
//   tested model's cover is read member by member where it is made (`read_cover`), each
//   cover of a group is held to it (`group_covers`), each hand-over to its member as those
//   lines have him (`hand_overs`), and after every step every position as THE READ answers
//   it (`compare_margin`). The file's head says where the tested model's side is set and
//   what is not judged.

impl Both {
    fn covers(faults: Faults) -> Both {
        Both::covers_in(faults, &COVER_WORLD)
    }

    /// The same in any stream's world: the opening margin is set where the world sets one
    /// (the cover streams: the line's own figure) and is the default where it sets none (the
    /// plays: 1.25, which the tested model does not have; its own bound for a new loan is
    /// the weaker, and it files the loan on the step this model filed it on).
    fn covers_in(faults: Faults, world: &StreamWorld) -> Both {
        Both::covers_at(faults, world, None)
    }

    /// The same with `sweep` set (None: its default). The tested model has no collection:
    /// its member is covered at the cover, whoever acts. `sweep` 0 here: nobody collects,
    /// a position is brought to date by its owner's own action alone, and its read answers
    /// for every cover since.
    fn covers_at(faults: Faults, world: &StreamWorld, sweep: Option<u32>) -> Both {
        let params = Params::r4();
        assert_eq!(params.nochase_window, 600);
        let mut b = Both::with_in(faults, params, world);
        b.chase = true;
        assert_eq!(
            b.ours.s2.markets[&MK].params.cover.chase_window as u64, 600,
            "one window in both"
        );
        b.ours
            .apply(1, "ex", &Action::Two(Action2::SetOpen { bits: PARTS | 1 }))
            .expect("margin opens");
        b.as_the_tested_model_counts(world.open_margin, sweep);
        b.ours
            .apply(1, PEOPLE[0], &Action::Two(Action2::Poke { market: MK }))
            .expect("the first clock step");
        b
    }

    /// THE ROUNDING ALLOWANCE, the one place. The tested model has none: it counts all the
    /// collateral a level holds, for exactly what its members owe, and nothing in it can be
    /// set to count atoms fewer or an atom of debt more. So THIS model is run with
    /// `roundingAtoms` 0 and `roundingDebt` 0, where its filing and its covers are the tested
    /// model's own figures, and the two are compared so. NOT JUDGED: any stream with the
    /// allowance at another figure, the defaults (3 and 1) among them: a cover in part keeps
    /// the allowance aside and writes another collateral a unit than the tested model's, so
    /// the two part at the first cover. What the allowance does is held by the model's own
    /// tests (`tests/rounding.rs`, the plays of `tests/margin.rs`). The vectors' files have
    /// the allowance: each is tied to its stream step for step (`file_ends_elsewhere`), and
    /// the judged run is that stream with the allowance at nothing.
    ///
    /// A PLAY'S SALE SIZED TO THE SPEED LIMIT (`fast`) was sized with the allowance at its
    /// defaults: with it at nothing the limit cuts that take a few atoms short. The take is
    /// then compared as it was filled, and the tested model is held to stop at the same
    /// atom (`take`: handed twice as much, it fills exactly that and no more).
    ///
    /// (With it, the opening margin of the stream's world, where it sets one.)
    fn as_the_tested_model_counts(&mut self, open_margin: Option<u32>, sweep: Option<u32>) {
        let mut params = self.ours.s2.markets[&MK].params;
        (params.cover.rounding_atoms, params.cover.rounding_debt) = (0, 0);
        if let Some(sweep) = sweep {
            params.cover.sweep = sweep;
        }
        if let Some(ppm) = open_margin {
            params.pos.open_margin_ppm = ppm;
        }
        self.ours
            .apply(
                1,
                "ex",
                &Action::Two(Action2::SetParams { market: MK, params }),
            )
            .expect("the allowance at nothing, the opening margin");
    }

    fn our_params(&mut self, set: impl FnOnce(&mut MarginParams)) -> Result<(), String> {
        let mut params = self.ours.s2.markets[&MK].params;
        set(&mut params);
        let action = Action::Two(Action2::SetParams { market: MK, params });
        self.here("ex", &action)
            .map(|_| ())
            .map_err(|e| format!("we refuse the parameters: {e}"))
    }

    fn least_cover(&mut self, atoms: u32) -> Result<(), String> {
        self.our_params(|p| p.cover.cover_min = atoms)?;
        self.t.p.min_order = atoms as u64;
        Ok(())
    }

    fn line(&mut self, ppm: u32) -> Result<(), String> {
        self.our_params(|p| p.pos.maint_margin_ppm = ppm)?;
        self.t.p.maint_margin_ppm = ppm as u64;
        self.there(&tm::Action::Poke { acct: 0 })
            .map_err(|e| format!("the tested model refuses the poke: {}", e.0))
    }

    fn compare_covers(&self) -> Result<(), String> {
        if self.made[0] != self.made[1] {
            return Err(format!(
                "the covers made: ours {:?}, tested {:?}",
                self.made[0], self.made[1]
            ));
        }
        let (ours, tested) = (self.ours.s2.markets[&MK].slow, self.t.avg.slow);
        if ours != tested {
            return Err(format!("the slow average: ours {ours}, tested {tested}"));
        }
        // THE DEVIATION's three stored figures and the deviation itself, where our market
        // was made at a whole sample as the tested model's always is: every stream's world.
        // (Made between two samples ours begins its running sum as ruled on 20 Dec, a case
        // the tested model does not have.)
        if self.ahead % clock::SAMPLE == 0 {
            let dev = &self.ours.s2.markets[&MK].dev;
            let ours = (dev.variance, dev.sample, dev.sum, dev.one(2_500));
            let tested = (
                self.t.avg.var,
                self.t.avg.last,
                self.t.vol_acc,
                self.t.sigma_q32(),
            );
            if ours != tested {
                return Err(format!(
                    "the deviation (variance, sample, sum, one deviation): ours {ours:?}, tested {tested:?}"
                ));
            }
        }
        // NO CHASE: the row a cover wrote (the tested model's clock begins as far before
        // ours as our market was made after second 0).
        for (d, token, of) in [(tm::BASE, BASE, "base"), (tm::QUOTE, QUOTE, "quote")] {
            let ours = self.ours.s2.margin.chases.get(&(MK, token));
            let ours = ours.map(|c| (c.top, c.low, c.since as u64));
            let tested = self.t.nc[d].map(|n| (n.top, n.low, n.t0 + self.ahead as u64));
            if ours != tested {
                return Err(format!(
                    "the chase row of {of} (top, low, since): ours {ours:?}, tested {tested:?}"
                ));
            }
        }
        Ok(())
    }

    /// THE BANDS a pool leg pays, for each token handed in: this model's read against the
    /// tested model's schedule, band for band. (After an action: this model steps its clock
    /// with a second's first action, the tested model with the block.)
    fn compare_bands(&self) -> Result<(), String> {
        for (token, base_in, of) in [(tm::BASE, true, "base"), (tm::QUOTE, false, "quote")] {
            let tested = self.t.schedule(token).bands;
            let here = self.ours.bands(MK, base_in, self.now);
            if here != tested {
                let at = (0..here.len().max(tested.len()))
                    .find(|n| here.get(*n) != tested.get(*n))
                    .expect("they differ");
                return Err(format!(
                    "the bands {of} handed in pays: band {at} ours {:?} of {}, tested {:?} of {}",
                    here.get(at),
                    here.len(),
                    tested.get(at),
                    tested.len()
                ));
            }
        }
        Ok(())
    }
}

/// A stream with forced covers through both. `Ok`: the covers made, with the step that
/// made each. `Err`: the first difference, with its step.
fn judge_covers(stream: &[MOp], faults: Faults) -> Result<Vec<(usize, Made)>, String> {
    run_covers(stream, faults).map(|(made, _)| made)
}

/// The same, with both models as the stream left them.
fn run_covers(stream: &[MOp], faults: Faults) -> Result<(Vec<(usize, Made)>, Both), String> {
    run_stream(&COVER_WORLD, stream, faults)
}

/// A stream of any world through both.
fn run_stream(
    world: &StreamWorld,
    stream: &[MOp],
    faults: Faults,
) -> Result<(Vec<(usize, Made)>, Both), String> {
    run_stream_at(world, stream, faults, None)
}

/// The same with `sweep` set (None: its default).
fn run_stream_at(
    world: &StreamWorld,
    stream: &[MOp],
    faults: Faults,
    sweep: Option<u32>,
) -> Result<(Vec<(usize, Made)>, Both), String> {
    run_stream_from(Both::covers_at(faults, world, sweep), stream)
}

/// A stream through both as `b` has them.
fn run_stream_from(mut b: Both, stream: &[MOp]) -> Result<(Vec<(usize, Made)>, Both), String> {
    let mut charged = true;
    let mut all = vec![];
    for (i, op) in stream.iter().enumerate() {
        if let MOp::Wait(_) = *op {
            assert!(charged, "time passes twice with no action between");
            charged = false;
        }
        let done = b.op(*op);
        // NO CHASE: a take hands the pool quote (a purchase) or base (a sale). Where the
        // chase row of that token stands now, it stood for this take (covers come before
        // an action's own effect, and time does not pass inside one).
        if let MOp::Buy(_, _) | MOp::Sell(_, _) | MOp::Take(_, _, _) = *op {
            let buy = matches!(*op, MOp::Buy(_, _) | MOp::Take(_, true, _));
            let handed = if buy { tm::QUOTE } else { tm::BASE };
            if b.t.nc_now(handed).is_some() {
                b.backs.push(i);
            }
            b.paid.push((i, b.sur));
        }
        charged |= !matches!(op, MOp::Wait(_));
        if charged {
            b.claims();
        }
        // The covers' own figures first, so that a difference is named by what made it.
        done.and_then(|_| b.compare_covers())
            .and_then(|_| b.compare_margin(charged))
            .and_then(|_| b.compare())
            .and_then(|_| if charged { b.compare_bands() } else { Ok(()) })
            .map_err(|e| format!("step {i} ({op:?}): {e}"))?;
        all.extend(b.made[0].drain(..).map(|made| (i, made)));
        b.made[1].clear();
    }
    Ok((all, b))
}

/// THE COVER STREAMS, defined once in the model crate (`scenarios2::cover_streams`).
fn cover_streams() -> Vec<(&'static str, Vec<MOp>)> {
    ex_model::scenarios2::cover_streams()
        .into_iter()
        .map(|(name, _, stream)| (name, stream))
        .collect()
}
const MONTH: u32 = ex_model::scenarios2::STREAM_MONTH;

#[test]
fn cover_streams_agree_with_the_tested_model() {
    for (name, stream) in cover_streams() {
        let made = judge_covers(&stream, Faults::NONE)
            .unwrap_or_else(|e| panic!("{name}: the two differ at {e}"));
        // What each stream is there to reach (its premise, not the comparison).
        let parts: Vec<&(usize, Made)> = made.iter().filter(|(_, m)| m.part_ppm > 0).collect();
        let reached = match name {
            // The same group covered in part twice and more, of each token.
            "rising" => parts.iter().filter(|(_, m)| m.token == 0).count() >= 2,
            "falling" => parts.iter().filter(|(_, m)| m.token == 1).count() >= 2,
            // A cover inside a gap at a second that is not the gap's first.
            "interest" => made
                .iter()
                .any(|(_, m)| m.cause == 0 && (m.time - 1) % MONTH != 0),
            // A cover made before the action that made it due.
            "loan" => made.iter().any(|(_, m)| m.cause == 2),
            // Whole covers of both tokens in the one step, each paid in part by the other.
            "crossing" => {
                let whole = |token: usize| {
                    made.iter().any(|(_, m)| {
                        m.token == token && m.part_ppm == 0 && m.crossed > 0 && m.cause == 2
                    })
                };
                made.len() == 2 && whole(0) && whole(1)
            }
            // A cover that the pool did not supply alone.
            "orders" => made
                .iter()
                .any(|(_, m)| m.from_pool < m.bought && m.crossed == 0),
            // One whole cover of three people's base, in two groups (one of two members).
            "groups" => {
                let (_, before) = run_covers(&stream[..stream.len() - 1], Faults::NONE)
                    .unwrap_or_else(|e| panic!("{name}: the two differ at {e}"));
                let book = &before.ours.s2.margin;
                let steps: std::collections::BTreeSet<i32> =
                    book.positions.values().map(|p| p.step).collect();
                book.positions.len() == 3
                    && steps.len() == 2
                    && made.len() == 1
                    && made[0].1.part_ppm == 0
                    && made[0].1.accounts == 3
            }
            // A whole cover that an order and the pool supplied together.
            "whole-ask" => made.iter().any(|(_, m)| {
                m.part_ppm == 0 && m.crossed == 0 && m.from_pool > 0 && m.from_pool < m.bought
            }),
            // A cover of quote owed that the pool did not supply alone.
            "bid" => made
                .iter()
                .any(|(_, m)| m.token == 1 && m.from_pool < m.bought && m.crossed == 0),
            // Covers of both tokens inside the one gap, at different seconds.
            _ => {
                let at = |token: usize| {
                    made.iter()
                        .find(|(_, m)| m.token == token && m.cause == 0)
                        .map(|(step, m)| (*step, m.time))
                };
                matches!((at(0), at(1)), (Some(a), Some(b)) if a.0 == b.0 && a.1 != b.1)
            }
        };
        assert!(reached, "{name} does not reach its cover: {made:?}");
    }
}

fn chase_streams() -> Vec<(&'static str, Vec<MOp>)> {
    ex_model::scenarios2::chase_streams()
        .into_iter()
        .map(|(name, _, stream)| (name, stream))
        .collect()
}

/// NO CHASE. Both models run every cover stream and every no chase stream with the one
/// window (600 s). After every step the chase row of each token is the tested model's, and
/// after every action the bands a pool leg pays (`compare_covers`, `compare_bands`), with
/// all a cover stream compares; a take's surcharge and the surcharge pots are the tested
/// model's. What the streams are there to reach is said here: the rows written, the takes
/// that hand the pool a token whose row stands (trades back), and what each paid.
#[test]
fn no_chase_agrees_with_the_tested_model() {
    let mut wrote = vec![];
    let mut back = vec![];
    let mut paid = vec![];
    for (name, stream) in cover_streams().into_iter().chain(chase_streams()) {
        let (_, b) = run_covers(&stream, Faults::NONE)
            .unwrap_or_else(|e| panic!("{name}: the two differ at {e}"));
        let rows: Vec<u32> = b.ours.s2.margin.chases.keys().map(|k| k.1).collect();
        wrote.push((name, rows));
        if !b.backs.is_empty() {
            back.push((name, b.backs.clone(), stream.len()));
        }
        let charged: Vec<(usize, u64)> = b.paid.iter().copied().filter(|p| p.1 > 0).collect();
        if !charged.is_empty() {
            paid.push((name, charged));
        }
    }
    // What the streams are there to reach: a row of each token, of both in one stream,
    // and none where the pool supplied nothing of a cover.
    for (name, rows) in [
        ("rising", vec![BASE]),
        ("falling", vec![QUOTE]),
        ("quiet", vec![BASE, QUOTE]),
        ("bid", vec![]),
        ("again", vec![BASE]),
    ] {
        assert!(
            wrote.contains(&(name, rows.clone())),
            "{name}: not rows of {rows:?}: {wrote:?}"
        );
    }
    // THE TRADES BACK inside a window: `loan`'s last step (the cover made before her loan
    // bought base; her own sale hands the pool base); both sales of `back-inside`; of
    // `back-after` the sale 599 s after the cover and not the one at the window's end (step
    // 8); `back-far`'s one sale.
    assert_eq!(
        back,
        [
            ("loan", vec![56], 57),
            ("back-inside", vec![4, 6], 7),
            ("back-after", vec![6], 9),
            ("back-far", vec![4], 5),
        ],
        "the trades back inside a window"
    );
    // WHAT A TAKE PAID OVER THE MARKET'S FEE, atoms: every take of every stream that paid
    // any. Each is a trade back, and each trade back paid.
    assert_eq!(
        paid,
        [
            ("loan", vec![(56, 16)]),
            ("back-inside", vec![(4, 20), (6, 16)]),
            ("back-after", vec![(6, 101)]),
            ("back-far", vec![(4, 11_873)]),
        ],
        "what the takes paid over the fee"
    );
}

/// The no chase comparisons, seen red from a fault planted in OUR model. THE ROW: of each
/// token not written; in `again` the top not kept where it is the further. THE LINE (the
/// fall not straight, the window's end): by the bands of the first action inside the window
/// and at its end, and by what a trade back pays half way and at the end. THE BANDS: a band
/// off by one; the surcharge's band dropped where it is the greater; laid out again as a
/// take goes on.
#[test]
fn chase_faults_are_seen() {
    let streams: Vec<_> = cover_streams().into_iter().chain(chase_streams()).collect();
    for (name, fault, says) in [
        (
            "rising",
            Fault::ChaseNotWritten,
            "the chase row of base (top, low, since): ours None",
        ),
        (
            "falling",
            Fault::ChaseNotWritten,
            "the chase row of quote (top, low, since): ours None",
        ),
        (
            "again",
            Fault::ChaseTopForgotten,
            "step 5 (Line(150000)): the chase row of base",
        ),
        (
            "again",
            Fault::ChaseFallNotStraight,
            "step 4 (Poke(1)): the bands base handed in pays: band 1 ours Some((1000318416, 1363)) of 38, tested Some((1000318416, 1182)) of 38",
        ),
        (
            "again",
            Fault::ChaseWindowOff,
            "step 9 (Poke(1)): the bands base handed in pays: band 1 ours Some((999213827, 2999)) of 38, tested Some((1000719991, 1189)) of 21",
        ),
        // (Sixteen atoms of surcharge either way, an atom a band and three a band of six: the
        // fee tells them apart.)
        (
            "back-inside",
            Fault::ChaseFallNotStraight,
            "step 6 (Take(4, false, 50000)): the take's fee: ours 64, tested 58",
        ),
        (
            "back-after",
            Fault::ChaseWindowOff,
            "step 8 (Take(4, false, 50000)): the surcharge in the take's fee",
        ),
        (
            "back-inside",
            Fault::ChaseBandOffByOne,
            "step 2 (Line(100000)): the bands base handed in pays",
        ),
        (
            "back-far",
            Fault::ChaseDropsSurcharge,
            "step 2 (Line(100000)): the bands base handed in pays",
        ),
        (
            "back-far",
            Fault::ChaseBandsEachRound,
            "step 4 (Take(4, false, 4000000)): the surcharge in the take's fee",
        ),
    ] {
        let stream = &streams.iter().find(|s| s.0 == name).expect("a stream").1;
        let e = run_covers(stream, Faults::one(fault))
            .map(|_| ())
            .expect_err(&format!("{} is not seen in {name}", fault.name()));
        assert!(e.contains(says), "{}: seen, but as: {e}", fault.name());
    }
}

/// A ROW FAR FROM THE POOL'S PRICE, as no stream's cover leaves one (the limit stops a pool
/// leg long before): the price before the cover a sixteenth of the pool's. The same row is
/// put into both models, and the bands are compared.
fn far_row_differs(faults: Faults) -> Option<String> {
    let mut b = Both::covers(faults);
    let low = (b.ours.s2.markets[&MK].slow >> 16) as i64;
    let top = low - (4 << 32);
    b.t.nc[tm::BASE] = Some(tm::NoChase {
        top,
        low,
        t0: (b.now - b.ahead) as u64,
    });
    let row = ex_model::cover::Chase {
        top,
        low,
        since: b.now,
    };
    b.ours.s2.margin.chases.insert((MK, BASE), row);
    b.compare_covers().and_then(|_| b.compare_bands()).err()
}

/// THE CAP: a no chase band pays at most 900,000 ppm in both (the tested `nc_sched`'s
/// `.min(900_000)`). Seen red from the cap taken out of OUR model: the first band is then
/// the market's fee and the fifteen sixteenths that bring a sixteenth's price to the pool's.
#[test]
fn a_far_row_is_capped_as_the_tested_model_caps_it() {
    assert_eq!(far_row_differs(Faults::NONE), None);
    let e = far_row_differs(Faults::one(Fault::ChaseCapOff)).expect("ChaseCapOff is not seen");
    assert!(
        e.contains("the bands base handed in pays: band 1 ours Some((1000000000, 938500)) of ")
            && e.contains("tested Some((1000000000, 900000)) of "),
        "ChaseCapOff: seen, but as: {e}"
    );
}

/// Each comparison of a cover stream, seen red from a fault planted in OUR model: the covers
/// made, the exact collateral a unit, the slow average, a person's holdings, a take's parts,
/// the fee pots with the charge, the rounding of payments and covers.
#[test]
fn cover_faults_are_seen() {
    let streams = cover_streams();
    for (name, fault, says) in [
        // (The deviation is compared in the cover streams' world too.)
        (
            "rising",
            Fault::DeviationNotStepped,
            "the deviation (variance, sample, sum, one deviation)",
        ),
        ("rising", Fault::CvAlwaysWhole, "the covers made"),
        ("rising", Fault::CvRatioNotWritten, "the covers made"),
        (
            "rising",
            Fault::CvRatioNoHair,
            "the collateral a unit the cover of the base step 510 wrote",
        ),
        ("rising", Fault::CvChargeDropped, "charge: 0"),
        ("falling", Fault::CvChargeDoubled, "the covers made"),
        ("falling", Fault::CvDueSkipped, "the covers made: ours []"),
        ("rising", Fault::CvAtPoolPrice, "the covers made"),
        ("interest", Fault::CvAverageStays, "the slow average"),
        ("interest", Fault::CvGapIgnored, "cause: 1"),
        ("falling", Fault::CvCollateralStays, "taker's base"),
        ("loan", Fault::CvAfterAction, "quote through the pool"),
        ("crossing", Fault::CvNoCross, "the covers made"),
        ("crossing", Fault::CvFeeOnCrossed, "the covers made"),
        (
            "crossing",
            Fault::CvSurplusTaken,
            "what the whole cover left taker: his row keeps 0",
        ),
        ("crossing", Fault::CvChargeNotBooked, "fee pot"),
        ("rising", Fault::CvChargeNotBooked, "fee pot"),
        (
            "rising",
            Fault::CvDustNotBooked,
            "rounding of payments and covers",
        ),
        ("orders", Fault::CvFillsUnpaid, "lender's quote"),
        // (The smaller group cannot pay an equal share: the alarm.)
        (
            "groups",
            Fault::CvCostEvenly,
            "we refuse the parameters: fault: cover short",
        ),
        (
            "groups",
            Fault::CvSurplusToFirst,
            "what the whole cover left lender: his row keeps 9822328, the tested model paid him 4911164",
        ),
        ("whole-ask", Fault::CvFillsUnpaid, "lender's quote"),
        ("bid", Fault::CvFillsUnpaid, "lender's base"),
        // (Interest for two years charged at once leaves the group short: the alarm.)
        (
            "quiet",
            Fault::CvGapIgnored,
            "we refuse: fault: cover short",
        ),
    ] {
        let stream = &streams.iter().find(|s| s.0 == name).expect("a stream").1;
        let e = judge_covers(stream, Faults::one(fault))
            .expect_err(&format!("{} is not seen in {name}", fault.name()));
        assert!(e.contains(says), "{}: seen, but as: {e}", fault.name());
    }
}

/// This model set up as a stage 2 vector says and driven by the vector's own steps, each
/// accepted or refused as the file expects.
fn driven(v: &Value, faults: Faults) -> Result<Model, String> {
    let mut m = ex_model::vector::setup(v)?;
    m.faults = faults;
    let (mut block, mut block_time) = (0u32, None);
    for (i, step) in v["steps"].as_array().ok_or("steps")?.iter().enumerate() {
        let time = step["time"].as_u64().ok_or("time")? as u32;
        if block_time != Some(time) {
            block += 1;
            block_time = Some(time);
        }
        m.at_block(block);
        let action = step["action"].as_str().ok_or("action")?;
        let act = ex_model::vector::action(action, &step["args"])?;
        let refused = step["expect"]["refused"].as_str();
        match (
            m.step(time, step["sender"].as_str().ok_or("sender")?, &act),
            refused,
        ) {
            (Ok((next, _)), None) => m = next,
            (Err(t), Some(text)) if t == text => {}
            (Ok(_), Some(text)) => {
                return Err(format!(
                    "step {i} ({action}) is accepted; the file says `{text}`"
                ))
            }
            (Err(t), _) => {
                return Err(format!(
                    "step {i} ({action}): `{t}`; the file says {refused:?}"
                ))
            }
        }
    }
    Ok(m)
}

/// Everything in which this model, driven by the vector of a stream, does not end where the
/// judge's run of that stream left this model: each line begins with what differs.
fn vector_ends_elsewhere(name: &str, stream: &[MOp], faults: Faults) -> Vec<String> {
    file_ends_elsewhere(
        &COVER_WORLD,
        &format!("cover-stream-{name}"),
        stream,
        faults,
    )
}

/// The same for any stream's file, in its world.
fn file_ends_elsewhere(
    world: &StreamWorld,
    name: &str,
    stream: &[MOp],
    faults: Faults,
) -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../vectors/stage2");
    let file = dir.join(format!("{name}.vec.json"));
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) => return vec![format!("no vector file: {e}")],
    };
    let v: Value = serde_json::from_str(&text).expect("the file is JSON");
    let there = match driven(&v, faults) {
        Ok(m) => m,
        Err(e) => return vec![format!("the steps: {e}")],
    };
    // THE FILE HAS THE ROUNDING ALLOWANCE (every parameter at its default) and the judged
    // run has none (`as_the_tested_model_counts`). So the tie has two links: the file's own
    // steps end where this model ends when it is walked through the stream with the file's
    // parameters (here); and the judged run ends where the same walk ends with the
    // allowance at nothing (`the_judged_runs_are_the_streams_with_no_allowance`).
    ends_elsewhere(&walked(world, stream, Faults::NONE, &[]), &there)
}

/// The allowance at nothing, as a stream's walk sets it.
const NO_ALLOWANCE: [(&str, u64); 2] = [("roundingAtoms", 0), ("roundingDebt", 0)];

/// This model alone, walked through a stream of `world` as a file's runner drives it
/// (`scenarios2::walk`), `set` set before the first step.
fn walked(
    world: &StreamWorld,
    stream: &[MOp],
    faults: Faults,
    set: &[(&'static str, u64)],
) -> Model {
    ex_model::scenarios2::walk(world, stream, faults, set, &mut |_, _, _, _, _| {}).0
}

/// Everything in which `there` (the vector's, or the walk's) does not end where `here` (the
/// judge's) ended: the market, its clock and parameters, the whole margin book, every
/// person's spot and margin rows. Each line begins with what differs.
fn ends_elsewhere(here: &Model, there: &Model) -> Vec<String> {
    let mut differ = Vec::new();
    if here.markets[&MK] != there.markets[&MK] {
        differ.push(format!(
            "the market: the judge's {:?}, the vector's {:?}",
            here.markets[&MK], there.markets[&MK]
        ));
    }
    if here.s2.markets[&MK] != there.s2.markets[&MK] {
        differ.push(format!(
            "the market's clock and parameters: the judge's {:?}, the vector's {:?}",
            here.s2.markets[&MK], there.s2.markets[&MK]
        ));
    }
    if here.s2.margin != there.s2.margin {
        differ.push(format!(
            "the margin book: the judge's {:?}, the vector's {:?}",
            here.s2.margin, there.s2.margin
        ));
    }
    for who in PEOPLE {
        for (token, of) in [(BASE, "base"), (QUOTE, "quote")] {
            for (row, kind) in [
                (Address::spot(who), "spot"),
                (Address::margin(who, MK), "margin"),
            ] {
                let (a, b) = (
                    here.ledger.balance(&row, token),
                    there.ledger.balance(&row, token),
                );
                if a != b {
                    differ.push(format!(
                        "{who}'s {kind} {of}: the judge's {a}, the vector's {b}"
                    ));
                }
            }
        }
    }
    differ
}

/// THE COVER VECTORS ARE THE STREAMS THE JUDGE COMPARES. `ex-vec gen` writes
/// `stage2/cover-stream-<name>` from the same definitions (`scenarios2::cover_streams`).
/// This model, set up as the file says and driven by the file's own steps, ends where the
/// stream's walk with the file's parameters ends (and the judged run where that walk ends
/// with the allowance at nothing: `file_ends_elsewhere`): the market, its clock and
/// parameters, the whole margin book, every person's spot and margin rows. (That a file's
/// `expect` is what this model answers is `ex-vec check`'s.) And each comparison is seen
/// red: with a fault planted in the model the file drives, that thing ends elsewhere.
#[test]
fn the_cover_vectors_are_the_streams_the_judge_compares() {
    let streams = cover_streams();
    for (name, stream) in &streams {
        let differ = vector_ends_elsewhere(name, stream, Faults::NONE);
        assert!(differ.is_empty(), "{name}: {}", differ.join("\n"));
    }
    for (name, fault, says) in [
        ("rising", Fault::CvChargeNotBooked, "the market:"),
        (
            "interest",
            Fault::CvAverageStays,
            "the market's clock and parameters:",
        ),
        ("rising", Fault::CvRatioNoHair, "the margin book:"),
        ("falling", Fault::CvCollateralStays, "taker's margin base:"),
        (
            "orders",
            Fault::CvFillsUnpaid,
            "the steps: step 38 (claim): `insufficient funds`",
        ),
        ("rising", Fault::CvAtPoolPrice, "other's spot quote:"),
    ] {
        let stream = &streams.iter().find(|s| s.0 == name).expect("a stream").1;
        let differ = vector_ends_elsewhere(name, stream, Faults::one(fault));
        let short: Vec<&str> = differ.iter().map(|d| &d[..d.len().min(60)]).collect();
        assert!(
            differ.iter().any(|d| d.starts_with(says)),
            "{} in {name}: not seen as `{says}` but as {short:#?}",
            fault.name()
        );
    }
    // The no chase streams' files (`chase-<name>`).
    for (name, stream) in chase_streams() {
        let file = format!("chase-{name}");
        let differ = file_ends_elsewhere(&COVER_WORLD, &file, &stream, Faults::NONE);
        assert!(differ.is_empty(), "{file}: {}", differ.join("\n"));
        let differ = file_ends_elsewhere(
            &COVER_WORLD,
            &file,
            &stream,
            Faults::one(Fault::ChaseNotWritten),
        );
        assert!(
            differ.iter().any(|d| d.starts_with("the margin book:")),
            "ChaseNotWritten in {file}: not seen in the margin book"
        );
    }
}

// ----- the plays -----------------------------------------------------------------------------

/// THE PLAYS, defined once in the model crate (`scenarios2::play_streams`): BTC and USD,
/// every parameter at its default.
fn play_streams() -> Vec<(&'static str, Vec<MOp>)> {
    ex_model::scenarios2::play_streams()
        .iter()
        .map(|(name, _, stream)| (*name, stream.clone()))
        .collect()
}

/// A play through both models: the covers made, with their steps, and both as it left them.
fn run_play(name: &str, faults: Faults) -> Result<(Vec<(usize, Made)>, Both), String> {
    let plays = play_streams();
    let stream = &plays.iter().find(|p| p.0 == name).expect("a play").1;
    run_stream(&PLAY_WORLD, stream, faults)
}

/// THE PLAYS AGREE WITH THE TESTED MODEL after every step: all a cover stream compares (the
/// covers made, the debts, who stands where, every holding, the pool, the pots, the average,
/// the chase rows, the bands, a take's surcharge) and the deviation's stored figures. What
/// each play is there to show is said here as its premise.
#[test]
fn the_plays_agree_with_the_tested_model() {
    let mut wrong = vec![];
    for (name, stream) in play_streams() {
        // (The plays of `BEHIND`: as far as the step before the finding; the rest of each
        // is `the_plays_of_the_finding_are_held_past_it_by_the_model_alone`'s.)
        let upto = BEHIND.iter().find(|b| b.0 == name).map(|b| b.1);
        let stream = &stream[..upto.unwrap_or(stream.len())];
        let (made, b) = match run_stream(&PLAY_WORLD, stream, Faults::NONE) {
            Ok(done) => done,
            Err(e) => {
                wrong.push(format!("{name}: the two differ at {e}"));
                continue;
            }
        };
        let parts = |from: usize, of: usize| {
            made[from..]
                .iter()
                .all(|(_, m)| m.token == of && m.part_ppm > 0)
        };
        let who: Vec<u32> = made.iter().map(|(_, m)| m.accounts).collect();
        let owed = b.ours.s2.margin.debts[&(MK, QUOTE)].sd;
        let reached = match name {
            // Six covers in part of the one position, of USD owed; of BTC owed.
            "long" => made.len() == 6 && parts(0, 1),
            "short" => made.len() == 6 && parts(0, 0),
            // The two with one safety margin together, as far as judged: their first cover.
            // (The whole play: twice; then the third with them.)
            "three" => who == [2] && parts(0, 1),
            // A day of quiet: ONE cover of a large part (a tenth and more of what the
            // covered owe), and an hour later only a least one.
            "sale-limit" => {
                made.len() == 2
                    && parts(0, 1)
                    && made[0].1.part_ppm >= 100_000
                    && made[1].1.part_ppm < 100
            }
            // The clock stepped every hour: the first hour's cover is as large, and one
            // follows in each of the twenty-four hours after it.
            "sale-limit-hourly" => made.len() == 25 && parts(0, 1) && made[0].1.part_ppm >= 100_000,
            // The three in one group, as far as judged: their first cover, a large part.
            _ if upto.is_some() => {
                made.len() == 1 && who == [3] && parts(0, 1) && made[0].1.part_ppm >= 100_000
            }
            // Interest alone: small covers hour after hour, the rate at its top.
            "interest" => {
                made.len() == 4
                    && parts(0, 1)
                    && made.iter().all(|(_, m)| m.part_ppm < 5_000)
                    && b.ours.s2.margin.debts[&(MK, QUOTE)].rate
                        == ex_model::margin::per_year(5_000_000)
            }
            // Block after block, thirty-six covers, until nothing is owed.
            "fast" => made.len() == 36 && made.iter().all(|(_, m)| m.token == 1) && owed == 0,
            _ => panic!("{name}: a play with no premise"),
        };
        if !reached {
            wrong.push(format!(
                "{name} does not show what it is there to show: {owed} owed, {made:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // THE DEVIATION'S COMPARISON, seen red: the clock step leaves its figures as they were.
    let seen = run_play("long", Faults::one(Fault::DeviationNotStepped))
        .err()
        .unwrap_or_default();
    assert!(
        seen.contains("the deviation (variance, sample, sum, one deviation)"),
        "the deviation not stepped is seen as: {seen}"
    );
}

/// THE PLAY FILES ARE THE PLAYS THE JUDGE COMPARES, as the cover stream files are; and each
/// file is seen red from a fault planted in the model the file drives: the fault and what
/// ends elsewhere.
#[test]
fn the_play_vectors_are_the_plays_the_judge_compares() {
    let plays = play_streams();
    for (name, stream) in &plays {
        let file = format!("play-{name}");
        let differ = file_ends_elsewhere(&PLAY_WORLD, &file, stream, Faults::NONE);
        assert!(differ.is_empty(), "{file}: {}", differ.join("\n"));
    }
    let mut wrong = vec![];
    for (name, fault, says) in [
        ("long", Fault::CvChargeDropped, "the market:"),
        ("short", Fault::CvChargeDoubled, "the market:"),
        ("three", Fault::CvRatioNotWritten, "the market:"),
        ("sale-1p5", Fault::CvAverageStays, "the market:"),
        ("sale-1p5-hourly", Fault::CvRatioNoHair, "the market:"),
        ("sale-3p6", Fault::CvAtPoolPrice, "the market:"),
        ("sale-3p6-hourly", Fault::CvChargeNotBooked, "the market:"),
        ("sale-10", Fault::CvCollateralStays, "maker's margin base:"),
        ("sale-10-hourly", Fault::CvDueSkipped, "the market:"),
        ("sale-limit", Fault::CvAlwaysWhole, "the market:"),
        (
            "sale-limit-hourly",
            Fault::CvDustNotBooked,
            "the margin book:",
        ),
        ("interest", Fault::CvGapIgnored, "the market:"),
        // (The last cover of the fastest fall is whole, and leaves her a remnant.)
        ("fast", Fault::CvSurplusTaken, "taker's margin base:"),
    ] {
        let stream = &plays.iter().find(|p| p.0 == name).expect("a play").1;
        let file = format!("play-{name}");
        let differ = file_ends_elsewhere(&PLAY_WORLD, &file, stream, Faults::one(fault));
        let short: Vec<&str> = differ.iter().map(|d| &d[..d.len().min(60)]).collect();
        if !differ.iter().any(|d| d.starts_with(says)) {
            wrong.push(format!(
                "{} in {file}: not seen as `{says}` but as {short:?}",
                fault.name()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// THE JUDGED RUNS ARE THE STREAMS WITH NO ALLOWANCE (the second link of the tie between a
/// file and what the judge compares, `file_ends_elsewhere`): every cover stream, no chase
/// stream and play, as the judge ran it against the tested model, left this model where the
/// same stream's walk leaves it with `roundingAtoms` and `roundingDebt` at 0. Seen red: the
/// walk with the allowance at its defaults, and the walk of a model with a fault planted.
#[test]
fn the_judged_runs_are_the_streams_with_no_allowance() {
    let mut all: Vec<(&StreamWorld, &str, Vec<MOp>)> = vec![];
    for (name, stream) in cover_streams().into_iter().chain(chase_streams()) {
        all.push((&COVER_WORLD, name, stream));
    }
    for (name, stream) in play_streams() {
        all.push((&PLAY_WORLD, name, stream));
    }
    let mut wrong = vec![];
    for (world, name, stream) in &all {
        // (A play of `BEHIND`: as far as it is judged step for step.)
        let upto = BEHIND.iter().find(|b| b.0 == *name).map(|b| b.1);
        let stream = &stream[..upto.unwrap_or(stream.len())];
        let (_, b) = run_stream(world, stream, Faults::NONE)
            .unwrap_or_else(|e| panic!("{name}: the two differ at {e}"));
        let differ = ends_elsewhere(&b.ours, &walked(world, stream, Faults::NONE, &NO_ALLOWANCE));
        if !differ.is_empty() {
            let short: Vec<&str> = differ.iter().map(|d| &d[..d.len().min(200)]).collect();
            wrong.push(format!("{name}: {short:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let (world, _, stream) = all.iter().find(|s| s.1 == "rising").expect("a stream");
    let (_, b) = run_stream(world, stream, Faults::NONE).expect("it agreed above");
    for (faults, set, says) in [
        (Faults::NONE, &[][..], "the margin book:"),
        (
            Faults::one(Fault::CvChargeNotBooked),
            &NO_ALLOWANCE[..],
            "the market:",
        ),
    ] {
        let differ = ends_elsewhere(&b.ours, &walked(world, stream, faults, set));
        assert!(
            differ.iter().any(|d| d.starts_with(says)),
            "a walk that is not the judged run is not seen as `{says}`"
        );
    }
}

// ----- the finding of 22 Dec: a group of several covered again before all handed over -----

/// THE PLAYS WITH SEVERAL BORROWERS IN ONE GROUP (`three`: two in one; the six sales: three
/// in one), and where each parts from the tested model: the step, and what the judge says
/// there (`finding_a_group_of_several...`). Each is judged step for step as far as the
/// step before. (`three` joined the list with the collection at ONE an action, 22 Dec:
/// with two an action both of its group had handed over before their second cover.)
const BEHIND: [(&str, usize, &str); 7] = [
    ("three", 61, "quote through the pool"),
    (
        "sale-1p5",
        61,
        "the collateral a unit the cover of the quote step -138 wrote",
    ),
    (
        "sale-1p5-hourly",
        61,
        "the collateral a unit the cover of the quote step -138 wrote",
    ),
    (
        "sale-3p6",
        68,
        "the collateral a unit the cover of the quote step -134 wrote",
    ),
    ("sale-3p6-hourly", 68, "the covers made"),
    (
        "sale-10",
        93,
        "the collateral a unit the cover of the quote step -120 wrote",
    ),
    (
        "sale-10-hourly",
        93,
        "the collateral a unit the cover of the quote step -120 wrote",
    ),
];

/// A play of `BEHIND` through both with nothing compared: the first step whose covers are
/// not the same in both, and the two (ours, the tested model's).
fn first_cover_apart(name: &str) -> Option<(usize, Vec<Made>, Vec<Made>)> {
    let plays = play_streams();
    let stream = &plays.iter().find(|p| p.0 == name).expect("a play").1;
    let mut b = Both::covers_in(Faults::NONE, &PLAY_WORLD);
    for (i, op) in stream.iter().enumerate() {
        b.op(*op).ok()?;
        if !matches!(op, MOp::Wait(_)) {
            b.claims();
        }
        if b.made[0] != b.made[1] {
            return Some((i, b.made[0].clone(), b.made[1].clone()));
        }
        (b.made, b.groups, b.handed, b.covered, b.paired) =
            ([vec![], vec![]], vec![], vec![], vec![], 0);
    }
    None
}

/// FINDING (22 Dec; the owner's to rule, AS BUILT STANDS): A GROUP OF SEVERAL MEMBERS THAT
/// IS COVERED AGAIN BEFORE ALL OF THEM HAVE HANDED OVER IS COUNTED FOR ATOMS FEWER THAN THE
/// TESTED MODEL COUNTS IT FOR. The tested model starts a cover from the sum of its members'
/// own counted collateral. This model's cover reads the group's record alone, and of a
/// member who has not handed over the record cannot say what he will keep (each is rounded
/// up): it starts from what the group holds for certain, the record less the atoms kept
/// for the members' roundings, one a member but one. What is true, in four points (each
/// held at every cover by the model's own proof, `tests/common/per_borrower.rs`):
/// 1. A group of one, and a group all of whose members have handed over: the cover starts
///    from the members' sum, the tested model's to the atom (every other stream and play
///    the judge runs).
/// 2. A group of several covered again before all its members have handed over: the cover
///    starts UNDER the members' sum by at most `members - 1` atoms for this cover, and by
///    the atoms its members still behind already stand under the tested model's figure
///    from the covers before (it carries while somebody stays behind, and ends when all
///    have handed over: point 1).
/// 3. Each member then keeps never more than the tested model's member, and fewer by at
///    most his share of that difference, rounded up.
/// 4. All of it goes to the pool's rounding, never to a borrower.
///
/// THE PLAY (`sale-3p6`, the allowance at nothing, the collection at its default of one an
/// action): three owe USD in one group. Step 66, a clock step: its first cover in part;
/// the action's collection hands over for one of the three. Step 68, a clock step an hour
/// later: its second cover, with two behind. The tested model's level counts 2 atoms more
/// than this model's cover starts from, and after it all three keep ONE atom of BTC fewer
/// than the tested model's members (maker and lender with the tested model's units; taker
/// one unit under it). (With the collection at 2, as it was when this was found, one was
/// behind at the second cover, and the figures were the same.)
///
/// WHAT FOLLOWS in the same plays: counted for atoms fewer, the group's next cover comes
/// earlier or larger than in the tested model's own run (pinned below), and from there the
/// two cannot be compared step for step: the plays are held from there by the model alone
/// (`the_plays_of_the_finding_are_held_past_it_by_the_model_alone`).
#[test]
fn finding_a_group_of_several_covered_again_before_all_handed_over_is_counted_atoms_fewer() {
    let plays = play_streams();
    for (name, step, says) in BEHIND {
        let stream = &plays.iter().find(|p| p.0 == name).expect("a play").1;
        let said = run_stream(&PLAY_WORLD, stream, Faults::NONE)
            .err()
            .unwrap_or_default();
        assert!(
            said.starts_with(&format!("step {step} (")) && said.contains(says),
            "{name}: the finding is not where it was: {said}"
        );
    }
    // THE PLAY, figure for figure.
    let stream = &plays.iter().find(|p| p.0 == "sale-3p6").expect("a play").1;
    let (_, mut b) = run_stream(&PLAY_WORLD, &stream[..68], Faults::NONE).expect("so far the same");
    let group = b.ours.s2.margin.steps[&(MK, QUOTE, -134)].clone();
    let level = b.t.debt[tm::QUOTE].levels[&-134].locked;
    assert_eq!(
        (group.members, group.behind, group.slack, level - (group.locked - group.slack)),
        (3, 2, 2, 2),
        "three in the group, two behind, two atoms kept for their roundings: the cover starts two atoms under the tested model's level"
    );
    b.op(stream[68]).expect("the clock step");
    let keeps: Vec<(u64, u64, bool)> = [MAKER, TAKER, 3]
        .into_iter()
        .map(|who| {
            let ours = b.ours.position(PEOPLE[who], MK).expect("a position");
            let p = b.t.debt[tm::QUOTE].pos[who].clone().expect("a member");
            (
                ours.keeps,
                b.t.locked_at(tm::QUOTE, p.units, p.level),
                ours.units == p.units,
            )
        })
        .collect();
    assert_eq!(
        keeps,
        [
            (1_025_628_037, 1_025_628_038, true),
            (1_256_841_925, 1_256_841_926, false),
            (980_626_888, 980_626_889, true),
        ],
        "maker, taker, lender: what each keeps here, what the tested model's member counts, whether with the same units (taker stands one unit of 298,536,769,054,145 under it)"
    );
    // WHAT FOLLOWS: the first cover that is not the tested model's, in the plays stepped
    // every hour: (the step; our second and the tested model's; what each bought).
    let apart = |name: &str| {
        let (step, ours, tested) = first_cover_apart(name).expect("they part");
        (
            step,
            (ours[0].time, tested[0].time),
            (ours[0].bought, tested[0].bought),
        )
    };
    assert_eq!(
        apart("sale-1p5-hourly"),
        (65, (94_036, 94_044), (73_030, 73_030)),
        "eight seconds earlier"
    );
    assert_eq!(
        apart("sale-3p6-hourly"),
        (68, (83_100, 83_100), (15_242_758, 15_231_458)),
        "one part of 2^20 larger"
    );
    assert_eq!(
        apart("sale-10-hourly"),
        (99, (90_333, 90_334), (1_245_737, 1_245_737)),
        "a second earlier"
    );
}

/// Every stream and play, with its world.
fn all_streams() -> Vec<(&'static StreamWorld, &'static str, Vec<MOp>)> {
    let mut all: Vec<(&StreamWorld, &str, Vec<MOp>)> = vec![];
    for (name, stream) in cover_streams().into_iter().chain(chase_streams()) {
        all.push((&COVER_WORLD, name, stream));
    }
    for (name, stream) in play_streams() {
        all.push((&PLAY_WORLD, name, stream));
    }
    all
}

/// THE OWNER ACTS AFTER HIS COVERS: a cover stream of each token owed, and at its end the
/// borrower puts collateral in (his own action: his position is brought to date and filed
/// anew), a minute passes, and the clock is stepped. With nobody collecting his hand-over
/// answers for every cover of the stream.
fn owner_streams() -> Vec<(&'static StreamWorld, &'static str, Vec<MOp>)> {
    let covers = cover_streams();
    let of = |name: &str| {
        covers
            .iter()
            .find(|s| s.0 == name)
            .expect("a stream")
            .1
            .clone()
    };
    let then = |token: usize, amount: u64| {
        [
            MOp::Put(TAKER, token, amount),
            MOp::Wait(60),
            MOp::Poke(OTHER),
        ]
    };
    let mut rising = of("rising");
    rising.extend(then(1, 1_000_000));
    let mut falling = of("falling");
    falling.extend(then(0, 10_000));
    vec![
        (&COVER_WORLD, "rising-then", rising),
        (&COVER_WORLD, "falling-then", falling),
    ]
}

/// NOBODY COLLECTS (`sweep` 0): every stream and play again, the positions brought to date
/// by their owners' own actions alone. After every step each position's READ answers for
/// all the covers since its row was written, and is held to the bounds of that many
/// (`compare_margin`); when the owner acts, the tested model's member is set to the row
/// written (`the_row_as_written`), and the two go on to the atom. What the runs are there
/// to reach is said as their premise: reads that answer for more than one cover, a
/// position found units under the tested model's member, and a member set.
///
/// NOT JUDGED WITH `sweep` 0, each for the finding (a group of several covered again
/// before all of its members have handed over; with nobody collecting, at its second
/// cover): the plays of `BEHIND`. Each is held to part from the tested
/// model, so that the list cannot outlive its reason.
#[test]
fn the_streams_agree_with_the_tested_model_when_nobody_collects() {
    let several = BEHIND.map(|b| b.0);
    let (mut sum, mut wrong) = (Saw::default(), vec![]);
    // (The streams in which the owner acts after his covers: as built, too.)
    for (world, name, stream) in owner_streams() {
        if let Err(e) = run_stream(world, &stream, Faults::NONE) {
            wrong.push(format!("{name}: the two differ at {e}"));
        }
    }
    for (world, name, stream) in all_streams().into_iter().chain(owner_streams()) {
        let done = run_stream_at(world, &stream, Faults::NONE, Some(0));
        match (done, several.contains(&name)) {
            (Ok((_, b)), false) => {
                sum.add(&b.seen);
                let differ = ends_elsewhere(
                    &b.ours,
                    &walked(world, &stream, Faults::NONE, &NOBODY_COLLECTS),
                );
                if !differ.is_empty() {
                    wrong.push(format!("{name}: the judged run is not the stream's walk"));
                }
            }
            (Err(_), true) => {}
            (Ok(_), true) => wrong.push(format!("{name}: agrees, and is listed as not judged")),
            (Err(e), _) => wrong.push(format!("{name}: the two differ at {e}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        sum.covers_most > 2 && sum.handed_fewer > 0 && sum.sets > 0 && sum.reads_most > 2,
        "the runs do not reach what they are there for: {sum:?}"
    );
}

/// The allowance at nothing and nobody collecting, as a stream's walk sets them.
const NOBODY_COLLECTS: [(&str, u64); 3] = [("roundingAtoms", 0), ("roundingDebt", 0), ("sweep", 0)];

/// WHAT THE JUDGE SAW (printed; run with `--ignored --nocapture`): over every stream and
/// play it compares step for step (the plays of `BEHIND` as far as the step before the
/// finding), how many steps were compared, how many covers and hand-overs, how many
/// hand-overs answered for more than one cover, and the largest difference of each figure.
#[test]
#[ignore]
fn what_the_judge_saw() {
    let mut all: Vec<(&StreamWorld, &str, Vec<MOp>)> = vec![];
    for (name, stream) in cover_streams().into_iter().chain(chase_streams()) {
        all.push((&COVER_WORLD, name, stream));
    }
    for (name, stream) in play_streams() {
        all.push((&PLAY_WORLD, name, stream));
    }
    let mut sum = Saw::default();
    for (world, name, stream) in &all {
        let upto = BEHIND.iter().find(|b| b.0 == *name).map(|b| b.1);
        let stream = &stream[..upto.unwrap_or(stream.len())];
        let (_, b) = run_stream(world, stream, Faults::NONE)
            .unwrap_or_else(|e| panic!("{name}: the two differ at {e}"));
        println!("{name}: {} of its steps; {:?}", stream.len(), b.seen);
        sum.add(&b.seen);
    }
    println!("IN ALL, as built (the collection at its default): {sum:?}");
    let mut sum = Saw::default();
    all.extend(owner_streams());
    for (world, name, stream) in &all {
        match run_stream_at(world, stream, Faults::NONE, Some(0)) {
            Ok((_, b)) => {
                println!("{name}, nobody collecting: {:?}", b.seen);
                sum.add(&b.seen);
            }
            Err(e) => println!(
                "{name}, nobody collecting: NOT JUDGED past {}",
                &e[..e.len().min(110)]
            ),
        }
    }
    println!("IN ALL, sweep 0: {sum:?}");
    for (name, _, _) in BEHIND {
        for set in [&NO_ALLOWANCE[..], &[][..]] {
            let done = held_past_the_finding(name, Faults::NONE, set)
                .unwrap_or_else(|e| panic!("{name}, {set:?}: {e}"));
            let s = done.reference.seen;
            println!(
                "{name}, whole, the allowance {}: {} covers before all had handed over; a start at most {} under the members' sum; a member at most {} under the tested design's line, the group together {}; a row written at most {} under it; {:?}",
                if set.is_empty() { "at its defaults" } else { "at nothing" },
                s.again, s.start_under, s.under_most, s.under_group, s.under_handed, done.ahead
            );
        }
    }
}

/// The last three figures of a line of the judge: ours, the tested model's, the bound.
fn figures(line: &str) -> (i128, i128, i128) {
    let mut all: Vec<i128> = vec![];
    let mut digits = String::new();
    for c in line.chars().chain([' ']) {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if !digits.is_empty() {
            all.push(digits.parse().expect("a figure"));
            digits.clear();
        }
    }
    let n = all.len();
    assert!(n >= 3, "no three figures in: {line}");
    (all[n - 3], all[n - 2], all[n - 1])
}

/// EVERY BOUND IS AS TIGHT AS THE NOTES STATE. For each bound a fault planted in the model
/// that puts ONE figure exactly one unit or one atom outside it: the judge's own line for
/// that figure turns red, and the line's figures are read back: ours is one over the
/// tested model's where the bound is "never more", and under it by the bound and one where
/// it is "fewer by at most". (A bound wider by one would leave each of these green.)
///
/// With one cover between (`k = 1`) every bound is nothing: one off is red. With two
/// (`quiet`: the taker is covered twice before anybody acts) the bounds are `k - 1` units,
/// the collateral of the unit fewer, `k - 1` atoms and the part of the unit fewer, and
/// `k - 1` atoms of his part of what the covers bought: the faults for more than one cover
/// add to what the two covers themselves left (a unit, nothing, an atom, an atom under).
#[test]
fn a_fault_one_outside_each_bound_is_seen() {
    let all = all_streams();
    // (the fault; the stream; `sweep`; the line; ours is OVER the tested model's)
    let cases: [(Fault, &str, Option<u32>, &str, bool); 20] = [
        // THE UNITS: never more; at most k - 1 fewer.
        (
            Fault::CaUnitOver,
            "three",
            None,
            "maker's units at a hand-over for 1 covers",
            true,
        ),
        (
            Fault::CaUnitsRoundDown,
            "rising",
            None,
            "taker's units at a hand-over for 1 covers",
            false,
        ),
        (
            Fault::CaManyUnitFewer,
            "quiet",
            None,
            "taker's units at a hand-over for 2 covers",
            false,
        ),
        (
            Fault::CaUnitsRoundDown,
            "rising",
            Some(0),
            "taker's units of base debt",
            false,
        ),
        (
            Fault::CaManyUnitFewer,
            "quiet",
            Some(0),
            "taker's units of base debt",
            false,
        ),
        // THE COLLATERAL HIS ROW KEEPS: never more; fewer by the collateral of the units
        // he holds fewer.
        (
            Fault::CaAtomBack,
            "rising",
            Some(0),
            "taker's collateral counted on the base step 510",
            true,
        ),
        (
            Fault::CaAtomBack,
            "sale-1p5",
            None,
            "maker's collateral counted on the quote step -138",
            true,
        ),
        (
            Fault::CaAtomTaken,
            "rising",
            None,
            "taker's collateral counted on the base step 510",
            false,
        ),
        (
            Fault::CaManyAtomsTaken,
            "quiet",
            None,
            "taker's collateral counted on the base step 510",
            false,
        ),
        // ... of a group covered whole: his part of what the cover left.
        (
            Fault::CaLeftOver,
            "whole-ask",
            Some(0),
            "what the whole cover left taker",
            true,
        ),
        (
            Fault::CaLeftUnder,
            "whole-ask",
            None,
            "what the whole cover left taker",
            false,
        ),
        // PRINCIPAL AND COST: never more; lower by at most k - 1 and the part of the
        // units he holds fewer.
        (
            Fault::CaPrincipalOver,
            "rising",
            None,
            "taker's principal at a hand-over for 1 covers",
            true,
        ),
        (
            Fault::MgPartRoundsUp,
            "rising",
            None,
            "taker's principal at a hand-over for 1 covers",
            false,
        ),
        (
            Fault::CaManyPrincipalLower,
            "quiet",
            None,
            "taker's principal at a hand-over for 2 covers",
            false,
        ),
        (
            Fault::CaCostLower,
            "rising",
            None,
            "taker's cost at a hand-over for 1 covers",
            false,
        ),
        // HIS PART OF WHAT THE COVERS BOUGHT AND CHARGED: within k - 1.
        (
            Fault::CaPartOver,
            "rising",
            None,
            "taker's part of what 1 covers bought",
            true,
        ),
        (
            Fault::CaChargePartOver,
            "rising",
            None,
            "taker's part of what 1 covers charged",
            true,
        ),
        (
            Fault::CaManyPartUnder,
            "quiet",
            None,
            "taker's part of what 2 covers bought",
            false,
        ),
        // THE UNITS A COVER TAKES: at most one a member but one fewer than the tested
        // model's members add up to.
        (
            Fault::CaSpareOver,
            "rising",
            None,
            "the units the cover of the base step 510 took",
            false,
        ),
        (
            Fault::CaSpareOver,
            "three",
            None,
            "the units the cover of the quote step",
            false,
        ),
    ];
    let mut wrong = vec![];
    for (fault, name, sweep, line, over) in cases {
        let (world, _, stream) = all.iter().find(|s| s.1 == name).expect("a stream");
        let upto = BEHIND
            .iter()
            .find(|b| b.0 == name)
            .map_or(stream.len(), |b| b.1);
        let stream = &stream[..upto];
        if let Err(e) = run_stream_at(world, stream, Faults::NONE, sweep) {
            wrong.push(format!("{name}, no fault: {e}"));
            continue;
        }
        let said = match run_stream_at(world, stream, Faults::one(fault), sweep) {
            Ok(_) => {
                wrong.push(format!("{fault:?} on {name}: not seen"));
                continue;
            }
            Err(e) => e,
        };
        if !said.contains(line) {
            wrong.push(format!("{fault:?} on {name}: seen by another line: {said}"));
            continue;
        }
        let (ours, tested, bound) = figures(&said);
        let outside = if over {
            ours - tested
        } else {
            tested - ours - bound
        };
        if outside != 1 {
            wrong.push(format!(
                "{fault:?} on {name}: {outside} outside its bound, not one: {said}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// ----- the join of a group in use ----------------------------------------------------------

/// THE JOIN OF A GROUP IN USE, the one place. With every step of a token in use
/// (`stepsMax`) a filing that would need another JOINS the nearest group in use that counts
/// less collateral than it has; what it holds beyond that group's count is not counted.
/// The tested model has no join: past its cap (`max_ratio_levels`) it refuses a loan that
/// needs a new level, and lets any other filing take one. That is a difference by design.
///
/// HOW THE TESTED MODEL'S SIDE IS SET: it is told the step this model filed, as for every
/// loan and every filing (`Borrow`, `SetLevel`: the mappings of margin, above). A level in
/// use takes a member at any count, so its member stands on the level this model's joined,
/// counted at that level's figure as here, and the two are compared as everywhere: to the
/// atom. Both run with ONE step a token: taker borrows, maker with half as much collateral
/// again a unit joins his group; the line is raised and the group of two is covered in
/// part twice.
///
/// NOT JUDGED: what the tested model would have done of itself where this model joins
/// (refuse the loan with its `position: ratio level cap`), and this model's own refusal
/// where every group in use counts more than he has (`needs more collateral: N`; the
/// tested model has no such figure). The model's own tests hold both (`tests/margin.rs`).
fn joined(faults: Faults, makers: u64) -> Result<Both, String> {
    let (_, b) = run_stream_from(one_step_a_token(faults)?, &join_stream(makers))?;
    Ok(b)
}

/// Both with ONE step a token (here) and one level a token (the tested model).
fn one_step_a_token(faults: Faults) -> Result<Both, String> {
    let mut b = Both::covers_at(faults, &COVER_WORLD, None);
    b.our_params(|p| p.pos.steps_max = 1)?;
    b.t.p.max_ratio_levels = 1;
    Ok(b)
}

/// Taker borrows; maker, borrowing `makers`, joins his group; the line is raised twice.
fn join_stream(makers: u64) -> [MOp; 12] {
    [
        MOp::Put(TAKER, 1, 6_000_000),
        MOp::Sell(TAKER, 500_000),
        MOp::Put(MAKER, 1, 18 * makers),
        MOp::Sell(MAKER, makers),
        MOp::Wait(300),
        MOp::Poke(OTHER),
        MOp::Line(100_000),
        MOp::Wait(300),
        MOp::Poke(OTHER),
        MOp::Line(150_000),
        MOp::Wait(300),
        MOp::Poke(OTHER),
    ]
}

#[test]
fn a_borrower_who_joins_a_group_in_use_stands_where_the_tested_model_is_told() {
    let b = joined(Faults::NONE, 300_000).unwrap_or_else(|e| panic!("the two differ at {e}"));
    // What the stream is there to reach: one step, two on it, covered as a group of two.
    let (taker, maker) = (b.position(TAKER), b.position(MAKER));
    assert!(
        taker.is_some() && taker.map(|p| (p.0, p.2)) == maker.map(|p| (p.0, p.2)),
        "the two do not stand on one step: {taker:?}, {maker:?}"
    );
    assert_eq!(b.t.debt[0].levels.len(), 1, "one level in the tested model");
    assert!(
        b.seen.members_most == 2 && b.seen.covers >= 2,
        "the group of two was not covered twice: {:?}",
        b.seen
    );
    // No vanity: with the cap not held he takes a step of his own, and the tested model,
    // told that step with one level at most, refuses the loan.
    let said = joined(Faults::one(Fault::MgStepsMaxOff), 300_000).err();
    assert_eq!(
        said.as_deref(),
        Some("step 3 (Sell(1, 300000)): the tested model refuses the loan: position: ratio level cap"),
        "MgStepsMaxOff is planted"
    );
}

/// FINDING (22 Dec, by the stream above with two EQUAL loans; the owner's to rule, AS BUILT
/// STANDS): IN A GROUP OF SEVERAL A MEMBER'S PART OF WHAT A COVER BOUGHT (the figure of his
/// event 15) CAN BE ONE ATOM UNDER HIS PART BY THE TESTED MODEL'S LEVEL, WITH ONE COVER
/// BETWEEN. The notes say "the same for one cover". A group of several keeps units no
/// member answers for (one a member but one, for its members' roundings), and a member's
/// part is by his units of ALL the group's units; the tested model's level has its
/// members' units alone. The two are the same atom unless his part is a whole number of
/// atoms to within the part of those spare units (a few millionths of an atom here): then
/// this model's is the atom under. Two members with the SAME units and an even number of
/// atoms bought is such a case, and certain.
///
/// THE PLAY: taker and maker each borrow 500,000 base in the same second (one step a
/// token: maker joins taker's group; the same units). Step 6, the line is raised: the
/// group's first cover, and both are handed over for. Step 9, raised again: the cover buys
/// 208,348 atoms; the tested model's part for maker is 104,174, his event here says 104,173.
/// Only the event's figure: his units, his collateral and what his loan cost agree.
#[test]
fn finding_a_members_part_of_what_a_cover_bought_is_an_atom_under_at_an_exact_share() {
    let said = joined(Faults::NONE, 500_000).err().unwrap_or_default();
    assert_eq!(
        said,
        "step 9 (Line(150000)): maker's part of what 1 covers bought: ours 104173; by his units of the tested model's levels 104174 (within 0)"
    );
    // The cover of that step itself is the same in both, and what it bought is twice the
    // tested model's part: maker's part is a whole number of atoms.
    let mut b = one_step_a_token(Faults::NONE).expect("both");
    for op in &join_stream(500_000)[..9] {
        b.op(*op).expect("so far");
        if !matches!(op, MOp::Wait(_)) {
            b.claims();
        }
    }
    b.made[0].clear();
    b.made[1].clear();
    b.op(join_stream(500_000)[9]).expect("the line is raised");
    let bought = |made: &[Made]| made.iter().map(|c| c.bought).collect::<Vec<_>>();
    assert_eq!(
        (bought(&b.made[0]), bought(&b.made[1])),
        (vec![208_348], vec![208_348]),
        "what the second cover bought, here and in the tested model"
    );
}

// ----- a deposit after covers in part --------------------------------------------------------

/// THE WORLD OF THE PIN (the model's own play, `tests/cover_accounting.rs`
/// `three_covered_in_part`) AS FAR AS THE TESTED MODEL TAKES IT. The pin's pool is a
/// thousand times the streams', so that three loans of about a millionth of it stand on
/// one step; the tested model's amounts end at 2^40 - 1 atoms, so the pool here is seven
/// times the streams' (1,050,000,000,000 quote), the largest whole multiple it takes. The
/// same loans, the same raises of the line; the opening margin at the line's own figure.
/// (And the allowance at nothing, as in every judged run: the figures here are not the
/// pin's own to the atom.)
const PIN_WORLD: StreamWorld = StreamWorld {
    precisions: (4, 4),
    pool: (7_000_000_000, 1_050_000_000_000),
    rich: 1 << 41,
    open_margin: Some(1_000_000),
    start: 300,
};

/// The three of the pin and what each borrows, base atoms: taker is its `m1` (the third
/// is "lender", the fourth of `PEOPLE`).
const PIN: [(usize, u64); 3] = [(TAKER, 1_000_003), (MAKER, 2_500_001), (3, 777_777)];

/// THE PLAY OF THE PIN up to the deposit: the first `members` of the three sell base they
/// borrow, each with eighteen times as much quote of his own (one step); then the line is
/// raised once for each of `covers` covers in part, ten minutes apart (0.12, 0.135, ...;
/// a clock step first, so that both have charged the ten minutes before the line moves).
/// `settled`: after each raise everybody is handed over for (a poke each: the collection
/// takes one an action), so that no cover finds a member behind. Not `settled`: the play
/// is run with nobody collecting, and every cover after the first finds all behind.
fn pin_stream(members: usize, covers: u32, settled: bool) -> Vec<MOp> {
    let mut stream = vec![];
    for (who, size) in &PIN[..members] {
        stream.push(MOp::Put(*who, 1, 18 * size));
        stream.push(MOp::Sell(*who, *size));
    }
    // (A cover of any size is made, as in the pin.)
    stream.push(MOp::LeastCover(1));
    for i in 0..covers {
        stream.extend(raised(members, i, settled));
    }
    stream
}

/// Ten minutes on, a clock step; the line is raised for the cover after `i` covers; and,
/// `settled`, everybody is handed over for.
fn raised(members: usize, i: u32, settled: bool) -> Vec<MOp> {
    let mut stream = vec![
        MOp::Wait(600),
        MOp::Poke(OTHER),
        MOp::Line(120_000 + 15_000 * i),
    ];
    if settled {
        stream.extend(std::iter::repeat_n(MOp::Poke(OTHER), members));
    }
    stream
}

/// THE LEAST DEPOSIT OF QUOTE THAT REACHES THE NEXT STEP OF THE LADDER for taker as both
/// stand: found by this model with the rule before 22 Dec, 08:30 planted (`DpOff`: a
/// deposit filed by the ladder, refused under the figure the cover wrote), on a copy.
fn least_that_reaches_a_step(b: &Both) -> u64 {
    let mut m = b.ours.clone();
    m.faults = Faults::one(Fault::DpOff);
    let puts = |amount: u64| {
        let action = Action::ToMargin {
            market: MK,
            token: QUOTE,
            amount,
        };
        m.step(b.now, PEOPLE[TAKER], &action).is_ok()
    };
    let (mut lo, mut hi) = (1u64, 1 << 34);
    assert!(puts(hi), "no deposit reaches a step");
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if puts(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// Taker as each model has him: (this model's read: the step, the units, the collateral
/// counted), (the tested model's member: the level, the units, what its level counts for
/// them).
type Stands = ((i32, u128, u64), (i32, u128, u64));

fn taker_stands(b: &Both) -> Option<Stands> {
    let r = b.ours.position(PEOPLE[TAKER], MK)?;
    let p = b.t.debt[0].pos[TAKER]?;
    Some((
        (r.step, r.units, r.keeps),
        (p.level, p.units, b.t.locked_at(0, p.units, p.level)),
    ))
}

/// What a play of the deposit left: the least deposit that reached the next step, the
/// atoms put in, taker before the deposit and after it, the later cover as both made it
/// (the judge held the two the same), and both models.
struct Deposited {
    least: u64,
    put: u64,
    before: Stands,
    after: Stands,
    later: Vec<Made>,
    both: Both,
}

/// ONE PLAY OF THE DEPOSIT THROUGH BOTH, step for step: `pin_stream`, then taker puts in
/// `amount(least)` atoms of quote (his collateral), then the line is raised once more (the
/// later cover of his group) and, `settled`, everybody is handed over for. After every
/// step all that the judge compares everywhere: every cover's own figures, every position
/// (the step against the level, the units, the collateral counted against what the tested
/// model's level counts for them), every level's count, every balance, the pool.
///
/// THE TESTED MODEL'S SIDE OF A DEPOSIT: it has no margin row and no deposit. Collateral
/// is what a level counts for a member's units, taken from his wallet when he joins the
/// level; all else he holds is his wallet's. So a deposit that leaves him on his group is
/// NO ACTION there (his member stays on its level with its units, and what he put in is
/// in his wallet still: the judge counts his spot row and his margin row together, as
/// everywhere); one that files him on a higher step is its `SetLevel` to that step, as
/// for every filing (`settle_there`).
fn deposited(
    faults: Faults,
    members: usize,
    covers: u32,
    settled: bool,
    amount: impl Fn(u64) -> u64,
) -> Result<Deposited, String> {
    // (Not `settled`: nobody collects, `sweep` 0.)
    let b = Both::covers_at(faults, &PIN_WORLD, (!settled).then_some(0));
    let (_, b) = run_stream_from(b, &pin_stream(members, covers, settled))
        .map_err(|e| format!("before the deposit: {e}"))?;
    let least = least_that_reaches_a_step(&b);
    let put = amount(least);
    if put == 0 {
        return Err(format!(
            "no deposit is under the next step: {least} reaches it"
        ));
    }
    let before = taker_stands(&b).ok_or("before the deposit: taker has no position")?;
    let (_, b) = run_stream_from(b, &[MOp::Put(TAKER, 1, put)])
        .map_err(|e| format!("the deposit of {put}: {e}"))?;
    let after = taker_stands(&b).ok_or("after the deposit: taker has no position")?;
    let (made, both) = run_stream_from(b, &raised(members, covers, settled))
        .map_err(|e| format!("after the deposit of {put}: {e}"))?;
    Ok(Deposited {
        least,
        put,
        before,
        after,
        later: made.into_iter().map(|(_, made)| made).collect(),
        both,
    })
}

/// The least deposit that reaches the next step after the play of the pin, in this world.
fn least_after(members: usize, covers: u32) -> u64 {
    let b = Both::covers_at(Faults::NONE, &PIN_WORLD, None);
    let (_, b) = run_stream_from(b, &pin_stream(members, covers, true)).expect("the play");
    least_that_reaches_a_step(&b)
}

/// A DEPOSIT AFTER COVERS IN PART STANDS WHERE THE TESTED MODEL'S MEMBER STANDS (the
/// owner's ruling by the coordinator, 22 Dec: filed no lower than the cover left him).
/// The tested model accepts every deposit and files nothing for it. Here a deposit that
/// does not reach the next step of the ladder leaves him on the group he stood on, at the
/// figure the cover wrote.
///
/// THE STATES, each with everybody handed over for after every cover (so that no cover
/// finds a member behind, and the two are compared to the atom throughout): the three of
/// the pin after two covers in part; taker alone, a group of one, after two. IN EACH, for
/// 1, 10 and 10,000 atoms and for one atom less than reaches the next step (the largest
/// the rule before refused: 665,674 atoms for the three, 681,847 for the one), the whole
/// play is the same in both, step for step: the deposit is accepted; his step, his units
/// and his counted collateral are what they were, and the tested model's member is where
/// it was; the later cover takes the same of his group in both, to the atom; and so does
/// each hand-over after it.
///
/// A DEPOSIT THAT REACHES THE NEXT STEP files him there in both, as it did before the
/// ruling: taker alone after two covers; and the three after ONE cover, where his row
/// already holds what the next step counts and one atom reaches it (no deposit there is
/// under the next step). For the three after two covers see the finding below.
#[test]
fn a_deposit_after_covers_in_part_stands_where_the_tested_models_member_stands() {
    for (state, members, covers, least) in [
        ("three after two covers", 3usize, 2u32, 665_675u64),
        ("one alone after two covers", 1, 2, 681_848),
    ] {
        assert_eq!(
            least_after(members, covers),
            least,
            "{state}: the least deposit that reaches the next step"
        );
        for put in [1, 10, 10_000, least - 1] {
            let d = deposited(Faults::NONE, members, covers, true, |_| put)
                .unwrap_or_else(|e| panic!("{state}, {put} atoms: the two differ: {e}"));
            assert_eq!(
                (d.before, d.before.0 .0, d.before.0 .1),
                (d.after, d.after.1 .0, d.after.1 .1),
                "{state}, {put} atoms: taker before the deposit and after it; his step and \
                 units against the tested model's level and units"
            );
            // What the play is there to reach: a later cover in part of his group.
            assert!(
                d.later
                    .iter()
                    .any(|c| c.part_ppm > 0 && c.accounts == members as u32),
                "{state}, {put} atoms: no later cover in part of the group: {:?}",
                d.later
            );
        }
    }
    for (state, members, covers, least) in [
        ("one alone after two covers", 1usize, 2u32, 681_848u64),
        ("three after one cover", 3, 1, 1),
    ] {
        let d = deposited(Faults::NONE, members, covers, true, |least| least)
            .unwrap_or_else(|e| panic!("{state}, the least that reaches: the two differ: {e}"));
        assert!(
            d.put == least && d.after.0 .0 > d.before.0 .0 && d.after.0 .0 == d.after.1 .0,
            "{state}: {} atoms do not file him higher in both: {:?}, then {:?}",
            d.put,
            d.before,
            d.after
        );
    }
    // No vanity. The rule before (a deposit filed by the ladder): this model refuses what
    // the tested model has no refusal for. An atom of what he put in counted as his
    // group's: his counted collateral is one more than the tested model's level counts.
    // An atom of the pool's row paid into his margin row: he holds an atom more than the
    // tested model's wallet and level say, an atom he did not put in.
    let said = |fault: Fault| {
        deposited(Faults::one(fault), 3, 2, true, |_| 1)
            .err()
            .unwrap_or_else(|| panic!("{fault:?} is planted and the two agree"))
    };
    assert_eq!(
        said(Fault::DpOff),
        "the deposit of 1: step 0 (Put(2, 1, 1)): we refuse the move: under the maintenance margin"
    );
    assert_eq!(
        said(Fault::DpAtomCounted),
        "the deposit of 1: step 0 (Put(2, 1, 1)): taker's collateral counted on the base step 514: ours 135952497, tested 135952496 (never more; fewer by at most 0)"
    );
    assert_eq!(
        said(Fault::DpAtomGained),
        "the deposit of 1: step 0 (Put(2, 1, 1)): taker's quote: ours moved by 119351707, tested by 119351706; held back for the cancel that follows: 0"
    );
}

/// FINDING (22 Dec, met by the play of the deposit; NOT OF THE DEPOSIT: the same with the
/// rule before planted, `DpOff`; the owner's to rule, AS BUILT STANDS): IN A GROUP OF
/// SEVERAL THAT KEEPS A UNIT NO MEMBER ANSWERS FOR, A MEMBER'S COUNTED COLLATERAL AFTER A
/// COVER CAN BE ONE ATOM UNDER THE TESTED MODEL'S MEMBER, WITH EVERYBODY HANDED OVER. The
/// figure a cover writes is what is left over the units kept; this model's group keeps the
/// units its members' roundings left spare (one here), the tested model's level its
/// members' units alone. The two figures give a member the same atom unless his count is
/// a whole number of atoms to within the part of those units: then this model's is the
/// atom under. The atom stays in the group's count (the two count the same for the group)
/// and is the pool's rounding once all have handed over. Never an atom more for him.
///
/// THE PLAY: the three of the pin after two covers, everybody handed over for; taker puts
/// in the least that reaches the next step (665,675) and is filed there, in both; ten
/// minutes on the line is raised to 0.15 and the two who remain are covered: the same
/// cover in both (257,483 bought). What is left over the tested model's 154,332,144,603
/// units counts 310,390,940.0006 atoms for maker, rounded up 310,390,941; over this
/// model's 154,332,144,604 it counts 310,390,939.9986, rounded up 310,390,940.
#[test]
fn finding_a_member_is_counted_an_atom_under_where_his_count_is_whole_to_within_a_spare_unit() {
    for faults in [Faults::NONE, Faults::one(Fault::DpOff)] {
        let said = deposited(faults, 3, 2, true, |least| least).err();
        assert_eq!(
            said.as_deref(),
            Some("after the deposit of 665675: step 2 (Line(150000)): maker's collateral counted on the base step 514: ours 310390940, tested 310390941 (never more; fewer by at most 0)"),
            "{faults:?}"
        );
    }
    // The cover of that step itself is the same in both, the two groups count the same,
    // and this model's keeps one unit that no member answers for.
    let b = Both::covers_at(Faults::NONE, &PIN_WORLD, None);
    let (_, b) = run_stream_from(b, &pin_stream(3, 2, true)).expect("the play");
    let least = least_that_reaches_a_step(&b);
    let before = [MOp::Put(TAKER, 1, least), MOp::Wait(600), MOp::Poke(OTHER)];
    let (_, mut b) = run_stream_from(b, &before).expect("the deposit");
    b.op(MOp::Line(150_000)).expect("the line is raised");
    assert_eq!(
        b.made[0], b.made[1],
        "the cover, here and in the tested model"
    );
    let (group, level) = (
        &b.ours.s2.margin.steps[&(MK, BASE, 514)],
        &b.t.debt[0].levels[&514],
    );
    assert_eq!(
        (group.units, group.locked, level.units, level.locked),
        (154_332_144_604, 406_956_912, 154_332_144_603, 406_956_912),
        "the group's units and count, here and in the tested model"
    );
}

/// THE MEASUREMENT (printed; `--ignored --nocapture`; it holds nothing): each play of the
/// deposit as both models leave it, and the play with nobody collecting (nobody is handed
/// over for between the covers: the second cover finds all three behind).
#[test]
#[ignore]
fn what_a_deposit_after_covers_in_part_leaves_in_both() {
    for (state, members, covers, settled) in [
        (
            "three after two covers, all handed over",
            3usize,
            2u32,
            true,
        ),
        ("one alone after two covers", 1, 2, true),
        ("three after one cover, all handed over", 3, 1, true),
        ("three after two covers, nobody collecting", 3, 2, false),
        ("three after one cover, nobody collecting", 3, 1, false),
    ] {
        let amounts: [(&str, fn(u64) -> u64); 5] = [
            ("1", |_| 1),
            ("10", |_| 10),
            ("10,000", |_| 10_000),
            ("one under the next step", |least| least - 1),
            ("the least that reaches the next step", |least| least),
        ];
        for (name, amount) in amounts {
            match deposited(Faults::NONE, members, covers, settled, amount) {
                Ok(d) => println!(
                    "{state}, {name}: the least that reaches the next step is {}; he puts in \
                     {}; before (step, units, counted) here {:?}, tested {:?}; after here \
                     {:?}, tested {:?}; the later covers {:?}; the judge saw {:?}",
                    d.least,
                    d.put,
                    d.before.0,
                    d.before.1,
                    d.after.0,
                    d.after.1,
                    d.later,
                    d.both.seen
                ),
                Err(e) => println!("{state}, {name}: {e}"),
            }
        }
    }
}

/// Both sides of the base debt as they stand: this model's groups (step, units, count,
/// members, behind, kept for roundings) and each member's read (units, keeps, owes, covers
/// to answer for); the tested model's levels (level, units, count, members) and each
/// member (units, what its level counts for them).
fn base_debt_in_both(b: &Both) -> String {
    let book = &b.ours.s2.margin;
    let groups: Vec<_> = book
        .steps
        .range((MK, BASE, i32::MIN)..=(MK, BASE, i32::MAX))
        .map(|((_, _, step), s)| (*step, s.units, s.locked, s.members, s.behind, s.slack))
        .collect();
    let reads: Vec<_> = PEOPLE
        .iter()
        .filter_map(|who| {
            let r = b.ours.position(who, MK)?;
            Some((*who, r.step, r.units, r.keeps, r.owes, r.covers))
        })
        .collect();
    let levels: Vec<_> = b.t.debt[0]
        .levels
        .iter()
        .map(|(level, l)| (*level, l.units, l.locked, l.members.len()))
        .collect();
    let members: Vec<_> = (0..PEOPLE.len())
        .filter_map(|who| {
            let p = b.t.debt[0].pos[who]?;
            Some((
                PEOPLE[who],
                p.level,
                p.units,
                b.t.locked_at(0, p.units, p.level),
            ))
        })
        .collect();
    format!(
        "here: groups {groups:?}, reads {reads:?}; tested: levels {levels:?}, members {members:?}"
    )
}

/// THE MEASUREMENT (printed; `--ignored --nocapture`; it holds nothing): the three of the
/// pin after two covers, everybody handed over for; taker puts in the least that reaches
/// the next step and is filed there (as before 22 Dec, 08:30: the same with `DpOff`
/// planted); then the line is raised again. Both sides before that raise and after it.
#[test]
#[ignore]
fn what_the_cover_after_a_member_filed_higher_leaves_in_both() {
    for faults in [Faults::NONE, Faults::one(Fault::DpOff)] {
        let b = Both::covers_at(faults, &PIN_WORLD, None);
        let (_, b) = run_stream_from(b, &pin_stream(3, 2, true)).expect("the play");
        let least = least_that_reaches_a_step(&b);
        println!(
            "{faults:?}: before the deposit of {least}: {}",
            base_debt_in_both(&b)
        );
        let (_, mut b) = run_stream_from(
            b,
            &[MOp::Put(TAKER, 1, least), MOp::Wait(600), MOp::Poke(OTHER)],
        )
        .expect("the deposit");
        println!("{faults:?}: before the raise: {}", base_debt_in_both(&b));
        let done = b.op(MOp::Line(150_000));
        b.claims();
        println!(
            "{faults:?}: after the raise ({done:?}): {}",
            base_debt_in_both(&b)
        );
        let made = b.made.clone();
        let compared = b.compare_covers().and_then(|_| b.compare_margin(true));
        println!(
            "{faults:?}: the covers here {:?}, tested {:?}; the comparison: {compared:?}",
            made[0], made[1]
        );
    }
}

// ----- his other actions after covers in part ------------------------------------------------

/// THE MEASUREMENT (printed; `--ignored --nocapture`; it holds nothing): WHAT THE TESTED
/// MODEL ALONE ANSWERS a borrower covered in part, asked on a copy of its side as each play
/// of the pin leaves it. A payment back of a part of what he owes (`Repay`, by parts in a
/// million of his units, from one); a purchase of the token owed and the payment with it
/// (its buy-back: two actions); a move a level down (its withdrawal of collateral) and a
/// level up; a loan more on his level. For each: accepted or its refusal, and taker before
/// and after (his level, his units, what the level counts for them; his wallet).
///
/// The tested model has no margin order (the loan of an order as it is posted is this
/// exchange's own) and pays the makers of an order as it fills, into the wallet: it has
/// no cancel and no claim that files a position. And it has no borrower who is behind:
/// its members are brought to date by the cover itself, so with nobody collecting here
/// its side is the same as with everybody handed over for.
#[test]
#[ignore]
fn what_the_tested_model_answers_a_borrower_covered_in_part() {
    for (state, members, covers, settled) in [
        (
            "three after two covers, all handed over",
            3usize,
            2u32,
            true,
        ),
        ("three after one cover, all handed over", 3, 1, true),
        ("one alone after two covers", 1, 2, true),
        ("three after one cover, nobody collecting", 3, 1, false),
    ] {
        let b = Both::covers_at(Faults::NONE, &PIN_WORLD, (!settled).then_some(0));
        let b = match run_stream_from(b, &pin_stream(members, covers, settled)) {
            Ok((_, b)) => b,
            Err(e) => {
                println!("{state}: the play: {e}");
                continue;
            }
        };
        let stands = |t: &tm::Market| {
            let p = t.debt[0].pos[TAKER]?;
            Some((p.level, p.units, t.locked_at(0, p.units, p.level)))
        };
        let level = stands(&b.t).expect("taker owes").0;
        let ask = |what: &str, actions: &[tm::Action]| {
            let mut t = b.t.clone();
            let mut said = "ACCEPTED".to_string();
            for a in actions {
                if let Err(e) = t.apply(a) {
                    said = format!("REFUSED `{}`", e.0);
                    break;
                }
            }
            println!(
                "{state}: taker {what}: {said}; (level, units, counted) {:?} -> {:?}; his \
                 wallet (base, quote) {:?} -> {:?}; the level's ratio {:?} -> {:?}",
                stands(&b.t),
                stands(&t),
                b.t.wallet[TAKER],
                t.wallet[TAKER],
                b.t.debt[0].levels.get(&level).map(|l| l.ratio),
                t.debt[0].levels.get(&level).map(|l| l.ratio),
            );
        };
        let repay = |ppm: u32| tm::Action::Repay {
            acct: TAKER,
            debt: 0,
            ppm,
        };
        for ppm in [1u32, 10, 1_000, 100_000, 500_000, 1_000_000] {
            ask(
                &format!("pays back {ppm} parts in a million"),
                &[repay(ppm)],
            );
        }
        let buys = tm::Action::Trade {
            acct: TAKER,
            sell: 1,
            amount: 2_000_000,
            min_out: 0,
        };
        ask(
            "buys base for 2,000,000 quote and pays back 10,000 parts in a million",
            &[buys, repay(10_000)],
        );
        let moves = |level: i32| tm::Action::SetLevel {
            acct: TAKER,
            debt: 0,
            level,
        };
        ask("moves a level down", &[moves(level - 2)]);
        ask("moves a level up", &[moves(level + 2)]);
        let borrows = tm::Action::Borrow {
            acct: TAKER,
            debt: 0,
            amount: 100_000,
            level,
        };
        ask("borrows 100,000 base more on his level", &[borrows]);
    }
}

/// What a play of one of his other actions left: taker before the action and after it,
/// the later cover as both made it, and both models.
struct Acted {
    before: Stands,
    after: Stands,
    later: Vec<Made>,
    both: Both,
}

/// THE MOST QUOTE TAKER CAN TAKE OUT of his margin row and stay on his step, as both
/// stand (all that his step does not count): found by this model on a copy.
fn most_that_leaves(b: &Both) -> u64 {
    let step_in = |m: &Model| m.position(PEOPLE[TAKER], MK).map(|r| r.step);
    let stands = step_in(&b.ours);
    let leaves = |amount: u64| {
        let action = Action::ToSpot {
            market: MK,
            token: QUOTE,
            amount,
        };
        b.ours
            .step(b.now, PEOPLE[TAKER], &action)
            .is_ok_and(|(m, _)| step_in(&m) == stands)
    };
    let (mut lo, mut hi) = (0u64, 1 << 34);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if leaves(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// ONE PLAY OF AN ACTION OF HIS OWN THROUGH BOTH, step for step: `pin_stream`, then
/// taker's `op` (a payment back: the token owed into his margin row, `Put` of base; a
/// buy-back: a margin take that buys base, `Buy`), then the line is raised once more and,
/// `settled`, everybody is handed over for. `bare`: once all have borrowed, taker takes
/// out all that his step does not count (so that what a cover leaves in his row reaches
/// no higher step). After every step all that the judge compares everywhere. THE TESTED
/// MODEL'S SIDE: the trade, if any, from his wallet, then `Repay` with the parts in a
/// million that remove the units this model removed, and `SetLevel` only where this
/// model filed him on another step (`settle_there`).
fn acted(
    faults: Faults,
    members: usize,
    covers: u32,
    settled: bool,
    bare: bool,
    op: MOp,
) -> Result<Acted, String> {
    let b = Both::covers_at(faults, &PIN_WORLD, (!settled).then_some(0));
    let stream = pin_stream(members, covers, settled);
    let (loans, rest) = stream.split_at(2 * members);
    let (_, mut b) = run_stream_from(b, loans).map_err(|e| format!("the loans: {e}"))?;
    if bare {
        let spare = most_that_leaves(&b);
        if spare == 0 {
            return Err("the loans: his step counts all his row holds".into());
        }
        (_, b) = run_stream_from(b, &[MOp::Out(TAKER, 1, spare)])
            .map_err(|e| format!("what his step does not count leaves: {e}"))?;
    }
    let (_, b) = run_stream_from(b, rest).map_err(|e| format!("before the action: {e}"))?;
    let before = taker_stands(&b).ok_or("before the action: taker has no position")?;
    let (_, b) = run_stream_from(b, &[op]).map_err(|e| format!("the action: {e}"))?;
    let after = taker_stands(&b).ok_or("after the action: taker has no position")?;
    let (made, both) = run_stream_from(b, &raised(members, covers, settled))
        .map_err(|e| format!("after the action: {e}"))?;
    Ok(Acted {
        before,
        after,
        later: made.into_iter().map(|(_, made)| made).collect(),
        both,
    })
}

/// The actions of the plays: payments back of 1, 100 and 1,000 atoms of base by a move
/// (one atom is one part in a million of what he owes here), and margin takes that buy
/// 1,000 and 5,000 atoms of base.
fn his_small_actions() -> [(&'static str, MOp); 5] {
    [
        ("pays back 1 atom", MOp::Put(TAKER, 0, 1)),
        ("pays back 100 atoms", MOp::Put(TAKER, 0, 100)),
        ("pays back 1,000 atoms", MOp::Put(TAKER, 0, 1_000)),
        ("buys back 1,000 atoms", MOp::Buy(TAKER, 1_000)),
        ("buys back 5,000 atoms", MOp::Buy(TAKER, 5_000)),
    ]
}

/// A PAYMENT BACK AND A BUY-BACK AFTER COVERS IN PART LEAVE HIM WHERE THE TESTED MODEL'S
/// MEMBER STANDS (the ruling of 22 Dec by the coordinator: the model is brought to the
/// tested design). The tested model accepts every `Repay` and leaves its member on his
/// level with the units left, counted at the level's figure
/// (`what_the_tested_model_answers_a_borrower_covered_in_part` prints its answers). Here
/// such an action that reaches no higher step leaves him on the group he stood on, with
/// the units he has left, counted at the figure the cover wrote.
///
/// THE STATES, each with everybody handed over for after every cover: the three of the
/// pin after two covers in part; taker alone after two; the three after one, where taker
/// took out before it all that his step did not count. IN EACH, for every action of
/// `his_small_actions`, the whole play is the same in both, step for step: the action is
/// accepted; he stands on the step he stood on with fewer units, the tested model's units
/// to the unit, counted for what its level counts for them to the atom; the later cover
/// takes the same of his group in both; and so does each hand-over after it.
///
/// WHERE HIS ROW ALREADY HOLDS WHAT THE NEXT STEP COUNTS (the three after one cover as the
/// pin's play leaves them: one atom put in reaches it) every action of his files him on
/// that step, as it did before the ruling and as a deposit does: the tested model's
/// member is brought there by its own move a level up, which it accepts in that state,
/// and the two are the same to the atom.
#[test]
fn a_payment_back_after_covers_in_part_stands_where_the_tested_models_member_stands() {
    for (state, members, covers, bare) in [
        ("three after two covers", 3usize, 2u32, false),
        ("one alone after two covers", 1, 2, false),
        (
            "three after one cover, nothing spare in his row",
            3,
            1,
            true,
        ),
    ] {
        for (what, op) in his_small_actions() {
            let d = acted(Faults::NONE, members, covers, true, bare, op)
                .unwrap_or_else(|e| panic!("{state}, taker {what}: the two differ: {e}"));
            assert!(
                d.after.0 == d.after.1
                    && d.after.0 .0 == d.before.0 .0
                    && d.after.0 .1 < d.before.0 .1,
                "{state}, taker {what}: (step, units, counted) here and in the tested model \
                 {:?}; before {:?}",
                d.after,
                d.before
            );
            // What the play is there to reach: a later cover in part of his group.
            assert!(
                d.later
                    .iter()
                    .any(|c| c.part_ppm > 0 && c.accounts == members as u32),
                "{state}, taker {what}: no later cover in part of the group: {:?}",
                d.later
            );
        }
    }
    for (what, op) in his_small_actions() {
        let d = acted(Faults::NONE, 3, 1, true, false, op)
            .unwrap_or_else(|e| panic!("three after one cover, taker {what}: the two differ: {e}"));
        assert!(
            d.after.0 == d.after.1 && d.after.0 .0 > d.before.0 .0 && d.after.0 .1 < d.before.0 .1,
            "three after one cover, taker {what}: he is not filed higher in both: {:?}; \
             before {:?}",
            d.after,
            d.before
        );
    }
    // No vanity. The rule of 08:30 (only a deposit leaves him on his group): this model
    // refuses what the tested model accepts. An atom more counted than his units at the
    // group's figure: one more than the tested model's level counts. An atom of the
    // pool's row paid into his margin row: an atom more than its wallet and level say.
    // The group keeps the units he paid back: more units than the tested model's debt.
    let said = |fault: Fault, op: MOp| {
        acted(Faults::one(fault), 3, 2, true, false, op)
            .err()
            .unwrap_or_else(|| panic!("{fault:?} is planted and the two agree"))
    };
    let (pays, buys) = (MOp::Put(TAKER, 0, 100), MOp::Buy(TAKER, 1_000));
    assert_eq!(
        said(Fault::RpOff, pays),
        "the action: step 0 (Put(2, 0, 100)): we refuse the move: under the maintenance margin"
    );
    assert_eq!(
        said(Fault::RpOff, buys),
        "the action: step 0 (Buy(2, 1000)): we refuse the take: under the maintenance margin"
    );
    assert_eq!(
        said(Fault::RpAtomKept, pays),
        "the action: step 0 (Put(2, 0, 100)): taker's collateral counted on the base step 514: ours 135935503, tested 135935502 (never more; fewer by at most 0)"
    );
    assert_eq!(
        said(Fault::RpAtomKept, buys),
        "the action: step 0 (Buy(2, 1000)): taker's collateral counted on the base step 514: ours 135782012, tested 135782011 (never more; fewer by at most 0)"
    );
    assert_eq!(
        said(Fault::DpAtomGained, pays),
        "the action: step 0 (Put(2, 0, 100)): taker's quote: ours moved by 119351707, tested by 119351706; held back for the cancel that follows: 0"
    );
    assert_eq!(
        said(Fault::DpAtomGained, buys),
        "the action: step 0 (Buy(2, 1000)): taker's quote: ours moved by 119201701, tested by 119201700; held back for the cancel that follows: 0"
    );
    assert_eq!(
        said(Fault::RpUnitsStay, pays),
        "the action: step 0 (Put(2, 0, 100)): the base debt's units: ours 223432620119 are 1 more than the tested model's; the steps keep 6529085 that no member answers for"
    );
}

/// THE MEASUREMENT (printed; `--ignored --nocapture`; it holds nothing): each play of his
/// small actions as both models leave it, also with nobody collecting (somebody behind),
/// and what each planted fault says.
#[test]
#[ignore]
fn what_a_payment_back_after_covers_in_part_leaves_in_both() {
    for (state, members, covers, settled, bare) in [
        (
            "three after two covers, all handed over",
            3usize,
            2u32,
            true,
            false,
        ),
        ("one alone after two covers", 1, 2, true, false),
        ("three after one cover, all handed over", 3, 1, true, false),
        (
            "three after one cover, nothing spare in his row",
            3,
            1,
            true,
            true,
        ),
        (
            "three after two covers, nobody collecting",
            3,
            2,
            false,
            false,
        ),
        (
            "three after one cover, nobody collecting",
            3,
            1,
            false,
            false,
        ),
    ] {
        for (what, op) in his_small_actions() {
            match acted(Faults::NONE, members, covers, settled, bare, op) {
                Ok(d) => println!(
                    "{state}, taker {what}: before (step, units, counted) here {:?}, tested \
                     {:?}; after here {:?}, tested {:?}; the later covers {:?}; the judge saw {:?}",
                    d.before.0, d.before.1, d.after.0, d.after.1, d.later, d.both.seen
                ),
                Err(e) => println!("{state}, taker {what}: {e}"),
            }
        }
    }
    for fault in [
        Fault::RpOff,
        Fault::RpAtomKept,
        Fault::DpAtomGained,
        Fault::RpUnitsStay,
    ] {
        for (what, op) in [
            ("pays back 100 atoms", MOp::Put(TAKER, 0, 100)),
            ("buys back 1,000 atoms", MOp::Buy(TAKER, 1_000)),
        ] {
            for (state, members) in [("three", 3usize), ("one alone", 1)] {
                println!(
                    "{fault:?}, {state} after two covers, taker {what}: {:?}",
                    acted(Faults::one(fault), members, 2, true, false, op)
                        .err()
                        .unwrap_or("the two agree".into())
                );
            }
        }
    }
}

// ----- what no group counts goes back to his wallet ------------------------------------------

/// ONE PLAY OF "PUT IN UNDER A STEP, LATER TAKEN OUT" THROUGH BOTH, step for step:
/// `pin_stream` with everybody handed over for; taker puts `x` atoms of quote into his
/// margin row (0: he pokes instead); `between`: the line is raised once more and everybody
/// is handed over for, a cover of his group between the two moves; taker moves `out` atoms
/// of quote back to his spot row (0: he pokes instead); the line is raised once more and
/// everybody is handed over for. After every step all that the judge compares everywhere.
/// THE TESTED MODEL'S SIDE of both moves is no action: there the atoms never left his
/// wallet (the judge counts his spot row and his margin row together against it).
fn put_then_out(
    faults: Faults,
    members: usize,
    covers: u32,
    x: u64,
    between: bool,
    out: u64,
) -> Result<Both, String> {
    let b = Both::covers_at(faults, &PIN_WORLD, None);
    let (_, b) = run_stream_from(b, &pin_stream(members, covers, true))
        .map_err(|e| format!("before the moves: {e}"))?;
    // (Where he does not move, a poke of his stands in its place: the same actions go by
    // in the play that the moves are compared with.)
    let (mut stream, mut raises) = (vec![], covers);
    stream.push(match x {
        0 => MOp::Poke(TAKER),
        x => MOp::Put(TAKER, 1, x),
    });
    if between {
        stream.extend(raised(members, raises, true));
        raises += 1;
    }
    stream.push(match out {
        0 => MOp::Poke(TAKER),
        out => MOp::Out(TAKER, 1, out),
    });
    stream.extend(raised(members, raises, true));
    let (_, b) = run_stream_from(b, &stream).map_err(|e| format!("the play: {e}"))?;
    Ok(b)
}

/// Where two plays ended differently: the margin book, the ledger's rows, the tested
/// model's state (empty: the same in all three).
fn ended_apart(a: &Both, b: &Both) -> Vec<String> {
    let mut apart = vec![];
    if a.ours.s2.margin != b.ours.s2.margin {
        apart.push(format!(
            "the margin book (taker {:?} and {:?})",
            taker_stands(a),
            taker_stands(b)
        ));
    }
    if a.ours.ledger != b.ours.ledger {
        let rows = |m: &Model| -> Vec<String> {
            let held = m.ledger.rows.iter();
            held.map(|(k, r)| format!("{k:?}: {}", r.amount)).collect()
        };
        let (here, there) = (rows(&a.ours), rows(&b.ours));
        let differ: Vec<&String> = here.iter().filter(|r| !there.contains(r)).collect();
        apart.push(format!("the ledger ({differ:?})"));
    }
    if a.t != b.t {
        apart.push("the tested model's state".into());
    }
    apart
}

/// WHAT HE PUT IN UNDER A STEP AND TOOK OUT AGAIN NEVER LEFT HIS WALLET (the owner, 18 Dec:
/// "margin to wallet is also allowed on same invariants"; the ruling of 22 Dec by the
/// coordinator). In the tested model a deposit that reaches no step is no action, and so
/// is taking it out again: those atoms are his wallet's throughout.
///
/// THE STATES, each with everybody handed over for after every cover: the three of the pin
/// after two covers in part; taker alone after two. IN EACH, for 1 and 10,000 atoms and
/// for one atom less than reaches the next step, taken out again at once and taken out
/// after a later cover of his group: the whole play is the same in both, step for step,
/// and it ENDS IN THE STATE OF THE PLAY IN WHICH THE ATOMS NEVER LEFT HIS WALLET, to the
/// atom: this model's whole margin book and ledger, and the tested model's whole state.
#[test]
fn what_he_put_in_under_a_step_and_took_out_again_never_left_his_wallet() {
    for (state, members, covers) in [
        ("three after two covers", 3usize, 2u32),
        ("one alone after two covers", 1, 2),
    ] {
        let least = least_after(members, covers);
        assert!(least > 10_001, "{state}: {least} atoms reach the next step");
        for between in [false, true] {
            let never = put_then_out(Faults::NONE, members, covers, 0, between, 0)
                .unwrap_or_else(|e| panic!("{state}, nothing put in: the two differ: {e}"));
            for x in [1, 10_000, least - 1] {
                let b = put_then_out(Faults::NONE, members, covers, x, between, x).unwrap_or_else(
                    |e| {
                        panic!("{state}, {x} atoms, a cover between {between}: the two differ: {e}")
                    },
                );
                let apart = ended_apart(&b, &never);
                assert!(
                    apart.is_empty(),
                    "{state}, {x} atoms put in and taken out, a cover between {between}: the \
                     play does not end where the atoms never left his wallet: {apart:?}"
                );
            }
        }
    }
    // No vanity. The rule before (a move out filed by the ladder): this model refuses what
    // the tested model has no refusal for. An atom of the pool's row paid into his margin
    // row as he moves an atom out: an atom more than its wallet and level say.
    let said = |fault: Fault, x: u64, out: u64| {
        put_then_out(Faults::one(fault), 3, 2, x, false, out)
            .err()
            .unwrap_or_else(|| panic!("{fault:?} is planted and the two agree"))
    };
    assert_eq!(
        said(Fault::OutOff, 10_000, 10_000),
        "the play: step 1 (Out(2, 1, 10000)): we refuse the move: collateral in use"
    );
    assert_eq!(
        said(Fault::DpAtomGained, 0, 1),
        "the play: step 1 (Out(2, 1, 1)): taker's quote: ours moved by 119351707, tested by \
         119351706; held back for the cancel that follows: 0"
    );
    // ... and the end of the play: after a third cover the ladder's own step for what his
    // row holds is not past the line, and the rule before files him there as he takes the
    // atoms out. The two agree step for step (the tested model is moved to the level this
    // model filed him on), and the play does not end where the atoms never left his wallet.
    let never = put_then_out(Faults::NONE, 3, 2, 0, true, 0).expect("the play");
    let before = put_then_out(Faults::one(Fault::OutOff), 3, 2, 10_000, true, 10_000)
        .unwrap_or_else(|e| panic!("the rule before, a cover between: the two differ: {e}"));
    let apart = ended_apart(&before, &never);
    assert!(
        apart.iter().any(|t| t.starts_with("the margin book")),
        "the rule before is planted and the play ends where the atoms never left his wallet: \
         {apart:?}"
    );
}

/// THE MEASUREMENT (printed; `--ignored --nocapture`; it holds nothing): each play of the
/// two moves against the play without them, and what each planted fault says.
#[test]
#[ignore]
fn what_a_move_out_after_covers_in_part_leaves_in_both() {
    for (state, members, covers) in [
        ("three after two covers", 3usize, 2u32),
        ("one alone after two covers", 1, 2),
    ] {
        let least = least_after(members, covers);
        println!("{state}: the least deposit that reaches the next step is {least}");
        for between in [false, true] {
            let never = put_then_out(Faults::NONE, members, covers, 0, between, 0);
            for x in [1, 10_000, least - 1] {
                let b = put_then_out(Faults::NONE, members, covers, x, between, x);
                match (&b, &never) {
                    (Ok(b), Ok(never)) => println!(
                        "{state}, {x} atoms put in and taken out, a cover between {between}: \
                         ended apart in {:?}; taker {:?}; the judge saw {:?}",
                        ended_apart(b, never),
                        taker_stands(b),
                        b.seen
                    ),
                    _ => println!(
                        "{state}, {x} atoms, a cover between {between}: {:?}; nothing put in: {:?}",
                        b.as_ref().err(),
                        never.as_ref().err()
                    ),
                }
            }
        }
    }
    for fault in [
        Fault::OutOff,
        Fault::DpAtomGained,
        Fault::OutSlackDropped,
        Fault::OutCountedAtom,
        Fault::OutLadderFirst,
        Fault::OutUp,
    ] {
        for (x, out) in [(10_000u64, 10_000u64), (0, 1)] {
            for between in [false, true] {
                let never = put_then_out(Faults::NONE, 3, 2, 0, between, 0).expect("the play");
                let said = match put_then_out(Faults::one(fault), 3, 2, x, between, out) {
                    Ok(b) => format!(
                        "the two agree; ended apart from the play without the moves in {:?}",
                        ended_apart(&b, &never)
                    ),
                    Err(said) => said,
                };
                println!(
                    "{fault:?}, three after two covers, {x} put in, {out} taken out, a cover \
                     between {between}: {said}"
                );
            }
        }
    }
}

// ----- the plays of the finding, from the finding on ---------------------------------------

/// THE PLAYS OF `BEHIND` FROM THE STEP OF THE FINDING ON. Step for step against the
/// tested model they cannot be compared from there (its state is an atom apart, and its
/// next cover comes a hair later or smaller). They are not left unjudged: each whole play
/// is walked through this model alone, with the allowance at nothing (as the judge runs)
/// and at its defaults, and after every step it is held to
/// (a) every invariant of the model (`check_invariants`);
/// (b) the bound of the finding for every member: at every cover, this cover's start is
///     the members' sum or under it by at most one atom a member but one and what the
///     members still behind stand under already, and each member is left never more than
///     the tested design's member-by-member cover from the members' sum, fewer by at most
///     his part of that, rounded up; at every hand-over, the row is the member-by-member
///     way's (`per_borrower::Reference`);
/// (c) every covering action against THE SAME ACTION FROM THE MEMBERS' SUM: no cover comes
///     later, none is smaller (`per_borrower::no_later_no_smaller`).
///
/// WHAT (c) IS: this model's own cover rule run a second time from this model's state with
/// each group's start set to its members' sum, which is the tested design's start. It is
/// NOT a second run of the tested model: that model cannot be set to a state of this one
/// (its members are an atom apart by then). The rule itself is tied to the tested model
/// step for step everywhere else in this file.
fn held_past_the_finding(
    name: &str,
    faults: Faults,
    set: &[(&'static str, u64)],
) -> Result<per_borrower::Walked, String> {
    let plays = play_streams();
    let stream = &plays.iter().find(|p| p.0 == name).expect("a play").1;
    per_borrower::walk_held(&PLAY_WORLD, stream, faults, set, MK)
}

#[test]
fn the_plays_of_the_finding_are_held_past_it_by_the_model_alone() {
    for (name, _, _) in BEHIND {
        for set in [&NO_ALLOWANCE[..], &[][..]] {
            let done = held_past_the_finding(name, Faults::NONE, set)
                .unwrap_or_else(|e| panic!("{name}, {set:?}: {e}"));
            // What the walk is there to reach: the finding, and a covering action made a
            // second time from the members' sum.
            let seen = done.reference.seen;
            assert!(
                seen.again > 0 && seen.start_under > 0 && done.ahead.covers > 0,
                "{name}, {set:?}: the walk does not reach the finding: {seen:?}, {:?}",
                done.ahead
            );
        }
    }
    // No vanity, (a), (b) and (c): a fault planted in the model turns the walk red by name.
    for (fault, says) in [
        (Fault::CaOwedNotCounted, "[invariants]"),
        (
            Fault::CaStartTwoUnder,
            "[a cover leaves each member what the tested design's would from the members' sum]",
        ),
        (
            Fault::CaSlackOver,
            "[a cover starts from the members' sum, or under it by the atoms kept for roundings]",
        ),
        (
            Fault::CaAtomBack,
            "[his row keeps what the member-by-member way leaves it, never more]",
        ),
    ] {
        let said = held_past_the_finding("sale-3p6", Faults::one(fault), &NO_ALLOWANCE)
            .err()
            .unwrap_or_else(|| panic!("{fault:?} is planted and the walk is green"));
        assert!(
            said.starts_with(says),
            "{fault:?} is planted and another check is red: {said}"
        );
    }
    // (c): from the state before a covering action, a model that covers later (a cover due
    // inside the gap is made at its end) and one that covers smaller (a part of 2^20 less).
    let done = held_past_the_finding("sale-3p6-hourly", Faults::NONE, &NO_ALLOWANCE)
        .unwrap_or_else(|e| panic!("{e}"));
    for fault in [Fault::CvGapIgnored, Fault::CaPartSmaller] {
        let red = done.sent.iter().any(|(m, time, who, a)| {
            let mut ahead = per_borrower::Ahead::default();
            let there = per_borrower::from_the_members_sum(m, MK, &mut ahead).expect("a group");
            let mut planted = m.clone();
            planted.faults = Faults::one(fault);
            match (planted.step(*time, who, a), there.step(*time, who, a)) {
                (Ok((_, real)), Ok((_, there))) => {
                    per_borrower::no_later_no_smaller(&real, &there, MK, &mut ahead)
                        .is_err_and(|e| e.starts_with("[a cover comes no later and is no smaller"))
                }
                _ => false,
            }
        });
        assert!(red, "{fault:?} is planted and no covering action is red");
    }
}

// ----- margin, part 2: the ladder ---------------------------------------------------------

/// The tested model's ladder against this model's, in all of the tested model's span: the
/// first step where the two differ. The tested model's table has 1,401 ticks (-700 to 700)
/// and files positions on every 2nd (`ratio_stride` 2): tick by tick, an even one must be
/// this model's figure of that step, bit for bit and over 2^48, and an odd one must be no
/// step here (as the tested model refuses it as a level).
fn ladder_differs(faults: Faults) -> Option<String> {
    let wallets = vec![[RICH, RICH]; PEOPLE.len()];
    let t = tm::Market::genesis(Params::r4(), &PEOPLE, &wallets, 0, X0, Y0);
    assert_eq!(
        (t.p.ticks, t.p.ratio_stride),
        (
            ex_model::margin::LADDER_TICKS,
            ex_model::margin::LADDER_STRIDE
        ),
        "one span and one stride in both"
    );
    for step in -t.p.ticks..=t.p.ticks {
        let ours = ex_model::margin::rung_raw(step, faults);
        let tested = (step % t.p.ratio_stride == 0).then(|| (t.rprice(step), 48));
        if ours != tested {
            return Some(format!(
                "the ladder at step {step}: {ours:?} here, {tested:?} in the tested model"
            ));
        }
    }
    None
}

#[test]
fn the_ladder_is_the_tested_models_in_all_of_its_span() {
    assert_eq!(ladder_differs(Faults::NONE), None);
    // PLANTED in this model: one figure of the middle one more.
    let said = ladder_differs(Faults::one(Fault::MgLadderFigureOff))
        .expect("a figure off by one is not seen");
    assert!(
        said.starts_with("the ladder at step 300:"),
        "seen, but as: {said}"
    );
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
            "the take's fee",
        );
        seen(
            &[Op::Sell(TAKER, size)],
            Fault::TakeFeeRoundsDown,
            "the take's fee",
        );
    }
    seen(&order_stream(), Fault::TakeFeeRoundsDown, "the take's fee");
    // The fee as it was before the two were aligned (a part of what reaches the pool, on top).
    seen(&pool_stream(), Fault::FeeOnTop, "the take's fee");
}

#[test]
fn a_level_skipped_in_a_take_is_seen() {
    seen(
        &order_stream(),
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
            "quote through the pool",
        );
        seen(
            &[Op::Sell(TAKER, size)],
            Fault::PoolSellRoundsUp,
            "quote through the pool",
        );
    }
    seen(
        &pool_stream(),
        Fault::PoolBuyRoundsDown,
        "quote through the pool",
    );
    seen(
        &pool_stream(),
        Fault::PoolSellRoundsUp,
        "quote through the pool",
    );
    // A leg priced from the reserves as they stand, as before the two were aligned: the
    // first leg from a fresh pool is the same, a later one is not.
    seen(
        &pool_stream(),
        Fault::LegFromReserves,
        "quote through the pool",
    );
}

#[test]
fn the_hand_over_one_atom_off_is_seen() {
    seen(&order_stream(), Fault::HandOverOff, "base through the pool");
}

#[test]
fn a_maker_not_paid_all_his_order_earned_is_seen() {
    // One maker at a price is paid, by his claim, every atom the takers paid for his fills.
    seen(&order_stream(), Fault::LastClaimLeavesDue, "maker's");
}

#[test]
fn faults_of_orders_entry_and_leaving_are_seen() {
    seen(
        &order_stream(),
        Fault::TakeBuyRoundsDown,
        "quote through the orders",
    );
    seen(
        &order_stream(),
        Fault::TakeSellRoundsUp,
        "quote through the orders",
    );
    seen(
        &order_stream(),
        Fault::CancelPaysTwice,
        "step 10 (Cancel(1, 599, 0))",
    );
    seen(
        &order_stream(),
        Fault::CancelKeepsR,
        "step 9 (Cancel(1, 601, 1))",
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
    seen(
        &[
            Op::Enter(OTHER, 5_000_000),
            Op::Wait(10),
            Op::Buy(TAKER, 300_000),
        ],
        Fault::ProductNotSetAtEntry,
        "the product the pool is priced from",
    );
    let all = leave_stream();
    seen(
        &all[..all.len() - 1],
        Fault::SliceIgnoresGapCap,
        "step 6 (Poke(2)): the pool's base",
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
fn the_plain_comparison_declines_a_take_with_a_surcharge() {
    stops(
        &[Op::Buy(TAKER, 4_000_000)],
        "step 0 (Buy(2, 4000000)): the tested model adds to the fee or stops: surcharge 658501, left unfilled 0; this comparison reads neither, our fee 1262171",
        Fault::TakeFeeRoundsDown,
    );
    stops(
        &[Op::Sell(TAKER, 4_000_000)],
        "step 0 (Sell(2, 4000000)): the tested model adds to the fee or stops: surcharge 4333, left unfilled 0; this comparison reads neither, our fee 8341",
        Fault::TakeFeeNotTaken,
    );
}

/// SEVERAL MAKERS AT ONE PRICE: two asks at 150.25 by two people, a buy that fills a part of
/// the level and a buy that fills the rest. The quote that went through the orders is the
/// same in both at each take, and after the first take so is every balance. There each maker
/// is paid his part of each fill rounded down and the market keeps the atoms; here the maker
/// who is last in the generation is paid all that is left when it is filled whole: he holds
/// two quote atoms more here (the head of this file).
#[test]
fn finding_several_makers_at_one_price_are_paid_the_rounding_differently() {
    stops(
        &[
            Op::Ask(MAKER, 601, 100_003),
            Op::Ask(OTHER, 601, 200_004),
            Op::Buy(TAKER, 1_000_000),
            Op::Buy(TAKER, 200_000),
        ],
        "step 3 (Buy(2, 200000)): other's quote: ours moved by 30050602, tested by 30050600; held back for the cancel that follows: 0",
        Fault::LastClaimLeavesDue,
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
        "step 7 (Collect(4)): other's base: ours moved by -4302206, tested by -4302207; held back for the cancel that follows: 0",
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
    /// Number, who, the price's `m`, side, the atoms it still offers.
    orders: Vec<(u64, usize, u64, u8, u64)>,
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
        json!({ "order": s(o.0), "account": PEOPLE[o.1], "side": o.3, "kind": 1,
            "limit": { "quote": s(o.2), "base": "4" }, "offers": s(o.4) })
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
    /// Number, who, the price's `m`, side, the tick it was placed at.
    orders: Vec<(u64, usize, u64, u8, i32)>,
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
        let orders = self.orders.iter().map(|&(number, who, m, side, at)| {
            (
                number,
                who,
                m,
                side,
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
                .map(|o| o.4 as u128)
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
        if let Some(o) = seen.orders.iter().find(|o| o.4 == 0) {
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
                        .map(|o| self.offers(o.1, o.3, o.4).is_some())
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
            Op::Bid(who, m, base) | Op::Ask(who, m, base) => {
                let side = if matches!(op, Op::Bid(..)) { BUY } else { SELL };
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
                let post = tm::Action::Post {
                    acct: who,
                    hold,
                    tick: at,
                    amount,
                };
                self.t
                    .apply(&post)
                    .map_err(|e| format!("the tested model refuses the order: {}", e.0))?;
                self.placed += 1;
                self.orders.push((self.placed, who, m, side, at));
                if self.t.price(at) != (m as u128) << 46 {
                    return Err(format!("the order rests at another price in the tested model than the {m}/4 it names"));
                }
                let after = self.see();
                let offers = after.orders.last().expect("the order").4;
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
                    "limit": { "quote": s(m), "base": "4" }, "kind": 1 });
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
                let (number, at) = (self.orders[i].0, self.orders[i].4);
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
                if after.balances[who][hold] != before.balances[who][hold] + before.orders[i].4 {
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
    let config = if wide {
        json!({ "max_levels": 32, "open": PROTECTIONS })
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
            without_pokes(order_stream()),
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
        (
            "tested-order-past-the-stop",
            "An order resting further out than the pool can go in the take. An ask of 5,000,000 base atoms at 164, 9.3% over the average: a buy of 40,000,000 takes the pool as far as its limit and THEN the ask whole, with the pool standing at its limit; the rest is not taken. Ten minutes later the same on the other side: a bid for 5,000,000 at 136 and a sell of 60,000,000.",
            vec!["B", "C", "E", "F"],
            vec![
                Op::Ask(MAKER, 656, 5_000_000),
                Op::Buy(TAKER, 40_000_000),
                Op::Wait(600),
                Op::Bid(MAKER, 544, 5_000_000),
                Op::Sell(OTHER, 60_000_000),
            ],
            true,
        ),
        (
            "tested-two-orders-on-the-way",
            "Two asks of 1,000,000 base atoms, at 151.5 and at 153, and a buy of 13,000,000 that goes on past both: pool, the first ask, pool, the second ask, pool. The tested model has no limit on the orders a take may pass.",
            vec!["C", "F"],
            vec![
                Op::Ask(MAKER, 606, 1_000_000),
                Op::Ask(MAKER, 612, 1_000_000),
                Op::Buy(TAKER, 13_000_000),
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
        seen(&stream, Fault::TakeFeeNotTaken, "the take's fee: ours 0");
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
    /// The fee pots, base and quote.
    pots: [u128; 2],
    /// The surcharge pots, base and quote.
    surcharge: [u128; 2],
    /// The slow average, where the protections are read.
    slow: Option<i64>,
}

impl Side {
    /// The same answer and the same holdings; the words of a refusal are each model's own,
    /// those of a take (the part of its fee that is surcharge) must be the same.
    fn same(&self, other: &Side) -> bool {
        let said = |s: &Side| (s.answer != "refused").then(|| s.words.clone());
        (
            &self.answer,
            said(self),
            &self.moved,
            self.pool,
            self.pots,
            self.surcharge,
            self.slow,
        ) == (
            &other.answer,
            said(other),
            &other.moved,
            other.pool,
            other.pots,
            other.surcharge,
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
            "{}{}; moved: {}; pool {} and {}; fee pots {} and {}; surcharge pots {} and {}{}",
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
            self.surcharge[0],
            self.surcharge[1],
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
    /// `speed`: the market's `speed_ppm` set to it; none: the defaults.
    fn new(faults: Faults, wide: bool, speed: Option<u32>) -> Ours {
        let at = if wide { DAY } else { 1 };
        let mut m = our_market(our_ledger(), faults, at);
        if let Some(speed) = speed {
            let mut params = m.s2.markets[&MK].params;
            params.speed_ppm = speed;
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
                let surcharge = took
                    .as_ref()
                    .ok()
                    .and_then(|out| out.more.take)
                    .map_or(0, |t| t.surcharge);
                match took.map(|out| out.result) {
                    Ok(Answer::Take(t)) => (
                        take_answer(t.base, t.quote, t.fee, through),
                        (surcharge > 0).then(|| format!("{surcharge} of the fee is surcharge")),
                    ),
                    Ok(other) => (format!("{other:?}"), None),
                    Err(e) => ("refused".into(), Some(e)),
                }
            }
            Op::Bid(who, m, base) | Op::Ask(who, m, base) => {
                let side = if matches!(op, Op::Bid(..)) { BUY } else { SELL };
                let place = Action::PlaceLimit(OrderInput {
                    market: MK,
                    mode: 0,
                    side,
                    amount: base,
                    limit: Ratio { quote: m, base: 4 },
                    kind: 1,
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
            surcharge: [m.sx as u128, m.sy as u128],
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
    let pot = |name: &str| t["pool"].get(name).map(figure).unwrap_or(0) as u128;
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
        pots: [pot("feeBase"), pot("feeQuote")],
        surcharge: [pot("surchargeBase"), pot("surchargeQuote")],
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

// NO STREAM DIFFERS since part 1 (c), third piece (the hand-over that knows the fee): at every
// step of the twelve streams the answer, the fee, the surcharge in it, every balance, the pool,
// the fee pots, the surcharge pots and the average are the tested model's. The table stays:
// a difference that comes back is pinned here word for word, or closed.

/// Each further stream and the steps at which this model differs from the tested one today.
const PINNED: [(&str, &[&str]); 12] = [
    ("tested-ask-filled-whole", &[]),
    ("tested-bid-filled-whole", &[]),
    ("tested-surcharge-buy", &[]),
    ("tested-surcharge-sell", &[]),
    ("tested-surcharge-ask-reached-early", &[]),
    ("tested-surcharge-ask-whole", &[]),
    ("tested-surcharge-bid-whole", &[]),
    ("tested-limit-buy", &[]),
    ("tested-limit-sell", &[]),
    ("tested-limit-order-beyond", &[]),
    ("tested-order-past-the-stop", &[]),
    ("tested-two-orders-on-the-way", &[]),
];

#[test]
fn the_further_streams_differ_from_the_tested_model_where_pinned() {
    let streams = further_streams();
    if std::env::var_os("EX_JUDGE_PIN").is_some() {
        // The table as this run finds it, printed in the form it is pinned in (read it
        // before pinning it: every line is a difference somebody has to close).
        for (name, _, _, stream, wide) in &streams {
            println!("    (\n        {name:?},\n        &[");
            for line in side_by_side(stream, *wide, Faults::NONE, None) {
                println!("            {line:?},");
            }
            println!("        ],\n    ),");
        }
    }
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

/// THE HAND-OVER KNOWS THE FEE, as the tested model's does: with the hand-over by the price
/// alone planted here, the stream made for it differs again, at its take: here all of it
/// through the pool, there the order reached early.
#[test]
fn the_hand_over_that_knows_the_fee_is_the_tested_models() {
    let streams = further_streams();
    let (_, _, _, stream, wide) = streams
        .iter()
        .find(|s| s.0 == "tested-surcharge-ask-reached-early")
        .expect("the stream");
    assert!(side_by_side(stream, *wide, Faults::NONE, None).is_empty());
    let planted = side_by_side(stream, *wide, Faults::one(Fault::HandOverByPrice), None);
    assert_eq!(planted.len(), 1);
    let (here, there) = planted[0].split_once(" | there: ").expect("both sides");
    assert!(
        here.starts_with(
            "step 1 Buy(2, 2800000) | here: 2800000 base for 421179303 quote, fee 592405, \
             2800000 of the base through the pool"
        ),
        "{here}"
    );
    assert!(
        there.starts_with(
            "2800000 base for 421210554 quote, fee 556703, 2628644 of the base through the pool"
        ),
        "{there}"
    );
}

/// AN ORDER RESTING PAST THE POOL'S STOP is taken with the pool standing at its limit, there
/// and here. With the take ending at the cut planted here, the stream made for it differs
/// again, first at its buy: here the pool's part alone, there the ask of 5,000,000 at 164 on
/// top of it (820,000,000 for the maker and 820,821 of fee).
#[test]
fn an_order_past_the_pools_stop_is_taken_as_the_tested_model_takes_it() {
    let streams = further_streams();
    let (_, _, _, stream, wide) = streams
        .iter()
        .find(|s| s.0 == "tested-order-past-the-stop")
        .expect("the stream");
    assert!(side_by_side(stream, *wide, Faults::NONE, None).is_empty());
    let fault = Faults::one(Fault::LevelLegStopsAfterCut);
    let planted = side_by_side(stream, *wide, fault, None);
    let (here, there) = planted[0].split_once(" | there: ").expect("both sides");
    let pool = take_answer(24_688_797, 3_797_064_531, 91_954_509, 24_688_797);
    let both = take_answer(29_688_797, 4_617_064_531, 92_775_330, 24_688_797);
    assert!(
        here.starts_with(&format!("step 1 Buy(2, 40000000) | here: {pool}")),
        "{here}"
    );
    assert!(there.starts_with(&both), "{there}");
}

/// THE LEVEL LIMIT IS THIS MODEL'S ALONE: the tested model has no limit on the orders a take
/// may pass. At the 32 levels a market is made with, the buy past two asks is the tested
/// model's at every figure; with two levels a take it ends here after the second ask, base
/// left, and is no longer the tested model's. PLANTED (one level more than the limit): the
/// two-level take is whole again.
#[test]
fn the_level_limit_is_this_models_alone() {
    let streams = further_streams();
    let (_, _, _, stream, wide) = streams
        .iter()
        .find(|s| s.0 == "tested-two-orders-on-the-way")
        .expect("the stream");
    assert!(side_by_side(stream, *wide, Faults::NONE, None).is_empty());
    let v = tested_vector("x", "", &[], stream, None, *wide)
        .unwrap_or_else(|e| panic!("the tested model's side: {e}"));
    let tested = there(&v["steps"][3], &v["steps"][2]["tested"]).answer;
    let two_levels = |faults: Faults| {
        let mut ours = Ours::new(faults, *wide, None);
        ours.m.max_levels = 2;
        let mut last = None;
        for op in stream {
            last = Some(ours.step(*op).answer);
        }
        last.expect("the take")
    };
    assert_eq!(
        tested,
        take_answer(13_000_000, 1_972_851_871, 26_422_842, 11_000_000)
    );
    assert_eq!(
        two_levels(Faults::NONE),
        take_answer(7_298_133, 1_103_453_037, 3_025_016, 5_298_133)
    );
    assert_eq!(two_levels(Faults::one(Fault::LevelLimitOffByOne)), tested);
}

/// A COVER'S LEVEL LIMIT IS THIS MODEL'S ALONE (settled 25 Dec). The tested model's cover
/// buys from every order on its way (its `buy_exact` has no limit); here ONE PURCHASE buys
/// from at most `max_levels` levels of resting orders, a take's top, and what is then still
/// to buy comes from the pool alone, at the pool's price. A FINDING, as the level limit of
/// a take is.
///
/// The stream made for it (`scenarios2::cover_limit_stream`): one whole cover of 1,001,036
/// base whose purchase passes two asks. At the 32 levels a market is made with, the two
/// models agree at every step, the cover among them: the 80,732 left of the first ask, the
/// pool up to the second, its 50,000, the pool again (870,304 from the pool in all), for
/// 152,438,254 quote. With ONE level a purchase this model buys the 80,732 and ALL THE
/// REST FROM THE POOL, 920,304, past the second ask, which stays resting: it parts from
/// the tested model there, at the cover and at no step before it, and the covered pay
/// 1,220 quote atoms more for the same base (2 of them fee) and 1 more of charge. PLANTED
/// (a cover's purchase has no level limit): at one level the stream is the tested model's
/// again at every step.
#[test]
fn a_covers_level_limit_is_this_models_alone() {
    let stream = ex_model::scenarios2::cover_limit_stream();
    let last = stream.len() - 1;
    let both_asks = Made {
        token: 0,
        cause: 2,
        time: 24_300,
        bought: 1_001_036,
        sold: 152_438_254,
        fee: 152_286,
        charge: 152_439,
        from_pool: 870_304,
        crossed: 0,
        part_ppm: 0,
        accounts: 1,
    };
    let made = judge_covers(&stream, Faults::NONE)
        .unwrap_or_else(|e| panic!("at 32 levels the two differ at {e}"));
    assert_eq!(made, vec![(last, both_asks)]);
    let one_level = |faults: Faults| {
        let mut b = Both::covers(faults);
        b.ours.max_levels = 1;
        run_stream_from(b, &stream).map(|(made, _)| made)
    };
    let pool_alone = Made {
        sold: 152_439_474,
        fee: 152_288,
        charge: 152_440,
        from_pool: 920_304,
        ..both_asks
    };
    assert_eq!(
        one_level(Faults::NONE),
        Err(format!(
            "step {last} (Line(100000)): the covers made: ours {:?}, tested {:?}",
            [pool_alone],
            [both_asks]
        ))
    );
    assert_eq!(one_level(Faults::one(Fault::CvNoLevelLimit)), Ok(made));
}

/// The answers of both to one step from the first pool: ours with `speed` (see `Ours::new`).
fn both_answers(op: Op, faults: Faults, speed: Option<u32>) -> (String, String) {
    let here = Ours::new(faults, true, speed).step(op).answer;
    let v = tested_vector("x", "", &[], &[op], None, true)
        .unwrap_or_else(|e| panic!("the tested model's side: {e}"));
    (here, there(&v["steps"][1], &v["steps"][0]["tested"]).answer)
}

/// THE LIMIT is the tested model's since part 1 (b): a buy and a sell the limit cuts end at
/// the same atom in both, the same base for the same quote; and since part 1 (c) for the
/// same fee, every band's surcharge in it.
#[test]
fn the_limit_cuts_a_take_at_the_same_atom_in_both() {
    let buy = Op::Buy(TAKER, 30_000_000);
    let sell = Op::Sell(TAKER, 40_000_000);
    assert_eq!(
        both_answers(buy, Faults::NONE, None),
        (
            take_answer(24_688_797, 3_797_064_531, 91_954_509, 24_688_797),
            take_answer(24_688_797, 3_797_064_531, 91_954_509, 24_688_797)
        )
    );
    assert_eq!(
        both_answers(sell, Faults::NONE, None),
        (
            take_answer(25_313_763, 3_703_319_497, 613_040, 25_313_763),
            take_answer(25_313_763, 3_703_319_497, 613_040, 25_313_763)
        )
    );
    // PLANTED: the limit twice as far; a cut buy paying for its base atoms alone (the quote
    // reserve then ends under the tested model's).
    for op in [buy, sell] {
        assert_ne!(
            both_answers(op, Faults::one(Fault::BandTwice), None).0,
            both_answers(op, Faults::NONE, None).0
        );
    }
    assert_eq!(
        both_answers(buy, Faults::one(Fault::LimitLegByBase), None).0,
        take_answer(24_688_797, 3_797_064_505, 91_954_508, 24_688_797)
    );
}

/// THE LIMIT against the tested model's own: this model's `stops`, fed the tested model's kept
/// product and slow average after every step of every stream that reads the protections, must
/// give the two reserves at which the tested model's schedules stop.
/// `speed`: the tested 50,000; any other number is the slip, and the comparison must fail.
fn limits_against_the_tested(speed: u32) -> Result<usize, String> {
    let mut compared = 0;
    for (name, _, _, stream, wide) in further_streams() {
        if !wide {
            continue;
        }
        let mut r = Reader::new(None, true);
        for (i, op) in stream.iter().enumerate() {
            r.step(*op).map_err(|e| format!("{name}, step {i}: {e}"))?;
            let tested = [tm::BASE, tm::QUOTE].map(|k| r.t.schedule(k).stop.unwrap_or(0));
            let here = clock::stops(r.t.k, r.t.avg.slow, speed);
            if here != tested {
                return Err(format!(
                    "{name}, step {i} ({op:?}): the pool stops here at {here:?}, tested {tested:?}"
                ));
            }
            compared += 1;
        }
    }
    Ok(compared)
}

/// THE BANDS against the tested model's own: this model's `schedule`, fed the tested model's
/// kept product, slow average and deviation after every step of every stream that reads the
/// protections, must give the tested model's schedule for both tokens, band for band.
/// `fee`, `cap`: the tested 1,000 and 30,000; any other number is the slip.
fn bands_against_the_tested(fee: u32, cap: u32) -> Result<usize, String> {
    let mut compared = 0;
    for (name, _, _, stream, wide) in further_streams() {
        if !wide {
            continue;
        }
        let mut r = Reader::new(None, true);
        for (i, op) in stream.iter().enumerate() {
            r.step(*op).map_err(|e| format!("{name}, step {i}: {e}"))?;
            for (token, base_in) in [(tm::BASE, true), (tm::QUOTE, false)] {
                let tested = r.t.schedule(token).bands;
                let here = clock::schedule(
                    r.t.k,
                    r.t.avg.slow,
                    r.t.sigma_q32(),
                    (fee, cap, 50_000),
                    base_in,
                )
                .bands;
                if here != tested {
                    let at = (0..here.len().max(tested.len()))
                        .find(|n| here.get(*n) != tested.get(*n))
                        .unwrap();
                    return Err(format!(
                        "{name}, step {i} ({op:?}), token {token} handed in: band {at} here {:?} of {}, tested {:?} of {}",
                        here.get(at),
                        here.len(),
                        tested.get(at),
                        tested.len()
                    ));
                }
            }
            compared += 1;
        }
    }
    Ok(compared)
}

#[test]
fn the_bands_are_the_tested_models_on_its_own_pool_average_and_deviation() {
    assert_eq!(bands_against_the_tested(1_000, 30_000), Ok(41));
    assert_eq!(
        bands_against_the_tested(1_000, 30_001),
        Err("tested-surcharge-buy, step 0 (Buy(2, 4000000)), token 0 handed in: band 20 here Some((1007213008, 30001)) of 21, tested Some((1007213008, 30000)) of 21".to_string())
    );
    assert_eq!(
        bands_against_the_tested(1_001, 30_000),
        Err("tested-surcharge-buy, step 0 (Buy(2, 4000000)), token 0 handed in: band 0 here Some((0, 1001)) of 21, tested Some((0, 1000)) of 21".to_string())
    );
}

#[test]
fn the_limit_is_the_tested_models_on_its_own_pool_and_average() {
    assert_eq!(limits_against_the_tested(50_000), Ok(41));
    assert_eq!(
        limits_against_the_tested(50_001),
        Err("tested-surcharge-buy, step 0 (Buy(2, 4000000)): the pool stops here at [1025314276, 153797141425], tested [1025313763, 153797064531]".to_string())
    );
}

/// THE LEAST TAKE is the same in both since stage 1's point 6: a take that hands over under
/// ten thousand atoms is refused there and here.
#[test]
fn a_take_handing_under_ten_thousand_atoms_is_refused_by_both() {
    let small = Op::Sell(TAKER, 4_000);
    let e = tested_vector("x", "", &[], &[small], None, true).expect_err("it is taken there");
    assert!(
        e.contains("trade: below the least order"),
        "refused, but as: {e}"
    );
    let here = |faults| {
        let side = Ours::new(faults, true, None).step(small);
        (side.answer, side.words)
    };
    assert_eq!(
        here(Faults::NONE),
        ("refused".to_string(), Some("order too small".to_string()))
    );
    assert_eq!(
        here(Faults::one(Fault::LeastTakeNotChecked)).0,
        take_answer(4_000, 599_997, 5, 4_000)
    );
}

/// THE GRID FAR FROM THE AVERAGE is the tested model's since part 1 (d): an ask at 631/4,
/// 5.2% over the average, may have seven significant bits and is refused by both; at 632/4
/// it rests in both. 636/4 has eight: refused by both, and with one bit too many planted
/// here it rests here.
#[test]
fn far_from_the_average_an_order_must_be_on_a_coarser_grid_in_both() {
    let far = |m| tested_vector("x", "", &[], &[Op::Ask(MAKER, m, 300_000)], None, true);
    for m in [631, 636] {
        let e = far(m).expect_err("it rests there");
        assert!(
            e.contains("post: the price is not on the grid at this distance from the average"),
            "refused, but as: {e}"
        );
    }
    far(632).expect("an order on the grid");
    let here = |m, faults| {
        let side = Ours::new(faults, true, None).step(Op::Ask(MAKER, m, 300_000));
        (side.answer, side.words)
    };
    let refused = (
        "refused".to_string(),
        Some("not on the grid at this distance from the average".to_string()),
    );
    assert_eq!(here(631, Faults::NONE), refused);
    assert_eq!(here(636, Faults::NONE), refused);
    assert_eq!(here(632, Faults::NONE).0, "rests");
    assert_eq!(here(636, Faults::one(Fault::GridOneBitMore)).0, "rests");
}

/// THE DEVIATION'S ARITHMETIC IS THE TESTED MODEL'S. This model's `Deviation` is fed the
/// tested model's own prices and times (its pool as it stood before each step, its clock)
/// over every stream that reads the protections and over one with gaps of every kind (inside
/// a sample, over one end, two, many), and must hold the tested model's variance, last sample,
/// running sum and deviation after every step the tested model took.
/// `after_the_step`: the slip of feeding the price the step LEFT; the comparison must fail.
fn deviation_against_the_tested(after_the_step: bool) -> Result<usize, String> {
    let gaps = vec![
        Op::Buy(TAKER, 1_000_000),
        Op::Wait(299),
        Op::Sell(OTHER, 700_000),
        Op::Wait(1),
        Op::Buy(TAKER, 2_000_000),
        Op::Wait(601),
        Op::Sell(OTHER, 1_500_000),
        Op::Wait(7_777),
        Op::Buy(TAKER, 900_000),
        Op::Wait(86_400),
        Op::Sell(OTHER, 400_000),
        Op::Wait(299),
        Op::Buy(TAKER, 300_000),
    ];
    let streams = further_streams()
        .into_iter()
        .filter(|s| s.4)
        .map(|s| (s.0, s.3))
        .chain([("gaps", gaps)]);
    let mut compared = 0;
    for (name, stream) in streams {
        let mut r = Reader::new(None, true);
        let mut ours = Deviation::at(X0, Y0, r.t.now as u32);
        let mut then = r.t.now;
        for (i, op) in stream.iter().enumerate() {
            let stood = (r.t.res[tm::BASE], r.t.res[tm::QUOTE]);
            let before = (r.t.avg, r.t.vol_acc);
            r.step(*op).map_err(|e| format!("{name}, step {i}: {e}"))?;
            if (r.t.avg, r.t.vol_acc) == before {
                // The tested model made no clock step (time alone passed, or it refused).
                continue;
            }
            let (x, y) = if after_the_step {
                (r.t.res[tm::BASE], r.t.res[tm::QUOTE])
            } else {
                stood
            };
            ours = ours.after(x, y, then as u32, r.t.now as u32);
            then = r.t.now;
            let tested = (r.t.avg.var, r.t.avg.last, r.t.vol_acc, r.t.sigma_q32());
            let here = (ours.variance, ours.sample, ours.sum, ours.one(2_500));
            if here != tested {
                return Err(format!(
                    "{name}, step {i} ({op:?}): variance, sample, sum, deviation here {here:?}, tested {tested:?}"
                ));
            }
            compared += 1;
        }
    }
    Ok(compared)
}

#[test]
fn the_deviation_is_the_tested_models_on_its_own_prices() {
    // Thirteen clock steps of the tested model, every one the same in all four figures.
    assert_eq!(deviation_against_the_tested(false), Ok(13));
    assert_eq!(
        deviation_against_the_tested(true),
        Err("tested-limit-buy, step 4 (Buy(4, 30000000)): variance, sample, sum, deviation here (0, 31047539865, 1883138106240, 15490000), tested (0, 31047539865, 1880678400660, 15490000)".to_string())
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
