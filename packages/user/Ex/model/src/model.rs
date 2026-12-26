//! The state of `ex` and every stage 1 action of actions.md as a pure
//! function: `Model::step` answers a refusal text, or the new state with
//! the result, the ordered Tokens transfers and the UI events.

use crate::fault::{Fault, Faults};
use crate::ledger::{flags, kind, terms, Address, Ledger, Token, EX};
use crate::margin::{Move, KIND_MARGIN};
use crate::math::*;
use crate::wide::w;
use std::collections::{BTreeMap, BTreeSet};

/// `(market, side, rank)`: side 0 = bid, 1 = ask.
pub type LevelKey = (u32, u8, u32);

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Market {
    pub base: u32,
    pub quote: u32,
    pub bp: u8,
    /// The quote token's precision, read once at creation as `bp` is: a
    /// buy's least take is held to one whole quote token.
    pub qp: u8,
    pub fee_ppm: u32,
    pub share_token: u32,
    pub x: u64,
    pub y: u64,
    pub fx: u64,
    pub fy: u64,
    /// Stage 2 (shape G): THE SURCHARGE POT of each token: what pool legs far from the
    /// average paid above the market's fee. Nothing in stage 1. It is counted in a share's
    /// worth with the fee pots: every rule that reads or moves a fee pot for a share does the
    /// same to it, each pot rounded by itself. Its atoms lie in the pool's token row.
    pub sx: u64,
    pub sy: u64,
    pub t: u64,
    /// THE KEPT PRODUCT (point 6, 2): `x * y` when the pool was made and
    /// after each entry and exit. A trade does not change it; every pool
    /// leg is priced from it (`math::buy_cost`, `sell_proceeds`).
    pub k: u128,
    /// Base, quote: the sum of every generation's `due` in that token.
    pub unclaimed: [u64; 2],
    /// `px` of the last trade (list 13): what the index service `ex+2`
    /// answers as `last`.
    pub last: Option<Px>,
    /// The number the market's next generation gets (list 13: one counter
    /// a market, never reused).
    pub next_g: u32,
    /// Point (e): THE SHORT NAMES its creator gave the base and the quote token in this
    /// market: 0 to 8 characters, each a capital letter or a digit; empty: none given. No
    /// action changes them.
    pub base_name: String,
    pub quote_name: String,
}

impl Market {
    /// THE POOL'S PROPORTION is that of its ROWS: reserve plus fee pot of
    /// each token, `(RX, RY)` (rule 4, TS A1). The one measure of rule 4's
    /// conversion and of rule 4b.
    pub fn totals(&self) -> (u128, u128) {
        (
            self.x as u128 + self.fx as u128 + self.sx as u128,
            self.y as u128 + self.fy as u128 + self.sy as u128,
        )
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Gen {
    /// What the level's row holds for this generation.
    pub r: u64,
    pub s: u128,
    pub acc: u128,
    /// Proceeds paid for its fills and not yet claimed.
    pub due: u64,
    pub open: bool,
    /// Its orders.
    pub n: u32,
    /// TS A5: `R` and `S` as they were when it closed; what its orders are paid by.
    pub final_r: u64,
    pub final_s: u128,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Level {
    /// PLANTED (GenerationPerLevel) only: the level's own counter.
    pub next_g: u32,
    pub gens: BTreeMap<u32, Gen>,
}

impl Level {
    pub fn open(&self) -> Option<u32> {
        self.gens.iter().find(|(_, g)| g.open).map(|(n, _)| *n)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Order {
    pub owner: String,
    pub market: u32,
    pub side: u8,
    pub price: Price,
    pub g: u32,
    pub s: u128,
    /// The level's `acc` when the order joined or was last paid.
    pub acc0: u128,
    pub kind: u8,
    /// WHAT A CLAIM COULD NOT PAY of what the order had earned by its shares up to
    /// `acc0`, atoms of the token it is paid in: the row the orders are paid from did
    /// not hold it, covered borrowers being behind (covers by the group's record, 22
    /// Dec). Its next claim, or its cancel, pays it first. 0 for every order but one
    /// whose claim was paid in part.
    pub unpaid: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Model {
    pub ledger: Ledger,
    pub next_market: u32,
    pub next_order: u64,
    pub max_levels: u32,
    /// The least a take may hand over, in atoms (`math::least_take`).
    pub min_take: u64,
    pub markets: BTreeMap<u32, Market>,
    pub levels: BTreeMap<LevelKey, Level>,
    pub orders: BTreeMap<u64, Order>,
    /// The block the next action is in, and the rows of the tape it has had
    /// so far: its trades (`traded.seq`) and its forced covers
    /// (`coverMade.seq`), counted together. `at_block` moves it.
    pub block: u32,
    pub trades_in_block: u32,
    /// THE TAPE (src/tape.rs): each market's ring, which the index service
    /// keeps on a chain and the read `trades` answers.
    pub tape: BTreeMap<u32, crate::tape::Tape>,
    pub faults: Faults,
    /// Stage 2 (actions-2.md section 2): everything it adds to the state.
    pub s2: crate::stage2::State,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OrderInput {
    pub market: u32,
    pub mode: u8,
    pub side: u8,
    pub amount: u64,
    pub limit: Ratio,
    pub kind: u8,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Open {
        token: u32,
    },
    CreateMarket {
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        fee_ppm: u32,
        /// Point (e): the action's last two fields, each optional: the short names of the
        /// base and of the quote token. Absent and empty are the same: none given.
        base_name: String,
        quote_name: String,
    },
    EnterPool {
        market: u32,
        base: u64,
        quote: u64,
        at_least: u64,
    },
    /// Rule 4b, a read: what of the market's other token goes with `amount` of `token`.
    InProportion {
        market: u32,
        token: u32,
        amount: u64,
    },
    /// Rule 4c: rule 4's entry of `amount` of `token` and of rule 4b's
    /// figure for it of the market's other token, if that is at most `at_most`.
    EnterInProportion {
        market: u32,
        token: u32,
        amount: u64,
        at_most: u64,
    },
    ExitPool {
        market: u32,
        shares: u64,
        at_least: Pair,
    },
    PlaceLimit(OrderInput),
    Cancel {
        order: u64,
    },
    CancelAll {
        market: u32,
    },
    Claim {
        order: u64,
    },
    Take {
        market: u32,
        mode: u8,
        side: u8,
        amount: u64,
        worst_price: Ratio,
        at_least: u64,
    },
    SetMaxLevels {
        n: u32,
    },
    SetMinTake {
        n: u64,
    },
    ToMargin {
        market: u32,
        token: u32,
        amount: u64,
    },
    ToSpot {
        market: u32,
        token: u32,
        amount: u64,
    },
    /// NOT an action of `ex`: the sender's own `tokens.transfer` (a deposit, a withdrawal).
    TokensTransfer {
        token: u32,
        from: Address,
        to: Address,
        amount: u64,
    },
    /// NOT an action of `ex`: the sender's "reject" setting for a token in Tokens.
    TokensSetReject {
        token: u32,
        on: bool,
    },
    /// Stage 2: the actions actions-2.md adds (src/stage2.rs).
    Two(crate::stage2::Action2),
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EnterResult {
    pub shares: u64,
    pub sold: Pair,
    pub bought: Pair,
    pub fee: u64,
    pub paid_in: Pair,
    pub returned: Pair,
    pub levels: u32,
}

/// Rule 7b's result (run 5, 19 Dec). `cancelled`: the orders it cancelled, at most
/// `CANCEL_ALL_MAX`. `more`: an order of the sender's in the market lies beyond the last one
/// the action judged; the orders it judged and left (a lend order that may not leave now)
/// are not "more": calling again would only meet them again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CancelAllResult {
    pub cancelled: u32,
    pub more: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PlaceResult {
    pub order: u64,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub rests_at: Option<Price>,
    pub rested: u64,
    pub returned: u64,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TakeResult {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub levels: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Answer {
    None,
    Number(u32),
    /// Rule 7b: how many it cancelled, and whether more of the sender's orders remain
    /// beyond those it looked at.
    CancelAll(CancelAllResult),
    /// An amount of a token (rule 4b).
    Amount(u64),
    Enter(EnterResult),
    Place(PlaceResult),
    Take(TakeResult),
    /// COLLECTED, NOT DONE (settled 25 Dec; `Run::at_the_limit`): the action came to
    /// the most one action may collect with its own payment still short. It is accepted
    /// AS A COLLECTION ONLY: it handed over for this many positions, at least one, and
    /// did nothing else of what was asked. The same action sent again gets further.
    /// Whatever the action answers when it is done, it answers this in its place: no
    /// caller can take it for done.
    Collected(u32),
}

/// The `data` object of a transfer (tokens-contract.md M).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Data {
    pub w: &'static str,
    pub mk: u32,
    pub s: Option<u8>,
    pub price: Option<Price>,
    pub o: Option<u64>,
    pub b: Option<u64>,
    pub q: Option<u64>,
    pub f: Option<u64>,
    /// THE TRADE the transfer is a part of (actions.md list (17)): the
    /// `seq` the action's `traded` carries. None: the transfer is no part
    /// of a trade.
    pub t: Option<u64>,
}

impl Data {
    pub(crate) fn new(w: &'static str, mk: u32) -> Data {
        Data {
            w,
            mk,
            s: None,
            price: None,
            o: None,
            b: None,
            q: None,
            f: None,
            t: None,
        }
    }
    /// Names the trade, where the action traded.
    pub(crate) fn trade(mut self, t: Option<u64>) -> Data {
        self.t = t;
        self
    }
    pub(crate) fn order(mut self, s: u8, o: u64) -> Data {
        self.s = Some(s);
        self.o = Some(o);
        self
    }
    pub(crate) fn at(mut self, p: Price) -> Data {
        self.price = Some(p);
        self
    }
    pub(crate) fn deal(mut self, b: u64, q: u64) -> Data {
        self.b = Some(b);
        self.q = Some(q);
        self
    }
    pub(crate) fn fee(mut self, f: u64) -> Data {
        self.f = Some(f);
        self
    }
    /// The label for people: one fixed text per `w` (CONTRACT-NOTES.md).
    pub fn memo(&self) -> String {
        match self.w {
            "place" => "Order placed",
            "fill" => "Order filled",
            "pay" => "Payment for a trade",
            "claim" => "Proceeds of an order",
            "cancel" => "Order cancelled",
            "enter" => "Pool entry",
            "exit" => "Pool exit",
            "move" => "Margin transfer",
            "borrow" => "Margin borrow",
            "repay" => "Margin repayment",
            "cover" => "Forced cover",
            _ => "Rounding to the pool",
        }
        .to_string()
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Transfer {
    pub token: u32,
    pub from: Address,
    pub to: Address,
    pub amount: u64,
    pub memo: String,
    pub data: Data,
}

/// The UI events of actions.md section 5.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Event {
    MarketCreated {
        market: u32,
        base: u32,
        quote: u32,
        fee_ppm: u32,
        share_token: u32,
        base_precision: u8,
        side_pool_of: u32,
        quote_precision: u8,
        /// Point (e), appended: the two short names, always carried, empty when none.
        base_name: String,
        quote_name: String,
    },
    /// `time`: the block's time, as `traded.time` of the same block (list (11)).
    PoolChanged {
        market: u32,
        x: u64,
        y: u64,
        t: u64,
        fx: u64,
        fy: u64,
        time: u32,
    },
    LevelChanged {
        market: u32,
        side: u8,
        m: u16,
        x: i8,
        generation: u32,
        r: u64,
        s: u128,
        acc: u128,
        open: bool,
        /// SHOWN = PAID: what the generation is due (proceeds paid for
        /// its fills and not yet claimed) and how many orders it has,
        /// as the action left them. An order ALONE in its generation
        /// (`n == 1`) is paid all of `due` by a claim or a cancel
        /// ([`Model::order_pays`]), which the figure by its shares may
        /// be an atom under: a view says `due` then.
        due: u64,
        n: u32,
    },
    OrderChanged {
        account: String,
        order: u64,
        market: u32,
        side: u8,
        m: u16,
        x: i8,
        generation: u32,
        s: u128,
        acc0: u128,
        kind: u8,
        open: bool,
    },
    /// `seq` = block number << 32 | the number of this row of the tape in
    /// the block: trades and forced covers (`coverMade.seq`) are counted
    /// together, in the order made.
    /// `px`: the price reached by the final fill (list 13).
    Traded {
        market: u32,
        side: u8,
        base: u64,
        quote: u64,
        fee: u64,
        pool_base: u64,
        levels: u32,
        px: Px,
        time: u32,
        seq: u64,
    },
    /// The whole configuration, whichever figure was set.
    ConfigChanged { max_levels: u32, min_take: u64 },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outcome {
    pub result: Answer,
    pub transfers: Vec<Transfer>,
    /// Events 0 to 6.
    pub events: Vec<Event>,
    /// Stage 2: its events, the new field of a take's result, the pool legs and slices made.
    pub more: crate::stage2::More,
}

pub(crate) type R<T> = Result<T, String>;

pub(crate) fn no<T>(text: &str) -> R<T> {
    Err(text.to_string())
}

pub(crate) fn add(a: u64, b: u64) -> R<u64> {
    a.checked_add(b).ok_or_else(|| "overflow".to_string())
}

pub(crate) fn narrow(v: u128) -> R<u64> {
    u64::try_from(v).map_err(|_| "overflow".to_string())
}

/// RULE 8's LAST LINE (2026-12-19): an order that was PAID stands at its level's `acc` from then on.
/// So what `claim` and `cancel` work out is only what the order earned since it was last paid, which
/// is a part of the generation's `due` and fits a u64; a figure "since it joined" is never formed (it
/// passes a u64 honestly: an ask of 3 atoms at the grid's top earns up to 3 times a u64's worth, and
/// `claim` and `cancel` of that order were `overflow` for good). There is no "taken so far" to take
/// off: the row holds none. (A claim that would pay nothing is `nothing done` and changes nothing, so
/// the part of an atom an order has earned goes on adding up. An order that leaves says the level's
/// `acc` in its last event, paid or not.)
fn paid_up(o: &mut Order, acc: u128, f: Faults) {
    // PLANTED (ClaimKeepsAcc0): the order stays where it stood, so its next figure holds the same fills again.
    if !f.has(Fault::ClaimKeepsAcc0) {
        o.acc0 = acc;
    }
}

/// What the legs of a take did.
#[derive(Default, Debug)]
pub(crate) struct Legs {
    pub(crate) base: u64,
    /// Without the fee.
    pub(crate) quote: u64,
    pub(crate) fee: u64,
    /// Stage 2: the part of `fee` above the market's fee (the surcharge of the pool legs).
    pub(crate) surcharge: u64,
    pub(crate) pool_base: u64,
    pub(crate) pool_quote: u64,
    pub(crate) level_base: u64,
    pub(crate) level_quote: u64,
    /// Level legs that traded.
    pub(crate) levels: u32,
    /// Levels crossed or passed over (N7).
    pub(crate) used: u32,
    pub(crate) left: u64,
    /// Per level leg: the price and what the level's row delivers.
    pub(crate) fills: Vec<(Price, u64)>,
    /// The final fill so far: a level's price, or nothing for the pool.
    pub(crate) last_level: Option<Price>,
    /// `max_levels` ended it with base left.
    pub(crate) capped: bool,
    /// Stage 2 (9b): the pool leg last worked out was cut short by the band.
    pub(crate) band_cut: bool,
}

#[derive(Clone)]
pub(crate) struct Run {
    pub(crate) m: Model,
    pub(crate) sender: String,
    pub(crate) time: u32,
    pub(crate) transfers: Vec<Transfer>,
    /// Markets whose PAID row a transfer touched (E4).
    paid: BTreeSet<u32>,
    /// Generations closed in this action, with their last figures.
    closed: Vec<(LevelKey, u32, Gen)>,
    /// Orders that went, as they stood when they went (paid: at the level's `acc`).
    gone: Vec<(u64, Order)>,
    pub(crate) traded: Option<Event>,
    created: Option<Event>,
    /// Generations in the order the action first touched them.
    touched: Vec<(LevelKey, u32)>,
    /// Closed generations an order of which went, and which remain.
    left_closed: Vec<(LevelKey, u32)>,
    /// Generations swept (E5; lists 12 and 13), with their `acc`.
    emptied: Vec<(LevelKey, u32, u128)>,
    /// Event 6: after everything else.
    extra: Vec<Event>,
    /// Stage 2: what the action noted for its events and its result.
    pub(crate) x2: crate::stage2::Scratch,
}

impl Model {
    pub fn new(ledger: Ledger) -> Model {
        Model {
            ledger,
            next_market: 1,
            next_order: 1,
            max_levels: MAX_LEVELS_DEFAULT,
            min_take: MIN_TAKE_DEFAULT,
            markets: BTreeMap::new(),
            levels: BTreeMap::new(),
            orders: BTreeMap::new(),
            block: 0,
            trades_in_block: 0,
            tape: BTreeMap::new(),
            faults: Faults::NONE,
            s2: crate::stage2::State::new(),
        }
    }

    /// The next actions are in block `block` (never an earlier one).
    pub fn at_block(&mut self, block: u32) {
        if block != self.block {
            self.block = block;
            self.trades_in_block = 0;
        }
    }

    /// One action: the refusal's text (nothing changed), or the state after
    /// it and what it did.
    /// An action of `sender` at `time` about to run on a copy of the state.
    pub(crate) fn run(&self, time: u32, sender: &str) -> Run {
        Run {
            m: self.clone(),
            sender: sender.to_string(),
            time,
            transfers: vec![],
            paid: BTreeSet::new(),
            closed: vec![],
            gone: vec![],
            traded: None,
            created: None,
            touched: vec![],
            left_closed: vec![],
            emptied: vec![],
            extra: vec![],
            x2: Default::default(),
        }
    }

    pub fn step(
        &self,
        time: u32,
        sender: &str,
        action: &Action,
    ) -> Result<(Model, Outcome), String> {
        self.step_by(time, sender, |run| run.act(action))
    }

    /// One action's run and its outcome. `step` is this with `Run::act`; the
    /// step check of rule 4c replays an entry's two halves with it.
    pub(crate) fn step_by(
        &self,
        time: u32,
        sender: &str,
        act: impl FnOnce(&mut Run) -> R<Answer>,
    ) -> Result<(Model, Outcome), String> {
        let mut run = self.run(time, sender);
        let result = act(&mut run)?;
        // E4: the PAID check.
        for mk in &run.paid {
            let m = &run.m.markets[mk];
            // (Less what the pool's row still owes the PAID row for a cover's purchases.)
            let book = &run.m.s2.margin;
            let row = |token: u32| {
                run.m.ledger.balance(&Address::paid(*mk), token) as u128
                    + book.paid_due(*mk, token) as u128
            };
            if row(m.base) != m.unclaimed[0] as u128 || row(m.quote) != m.unclaimed[1] as u128 {
                return no("fault: paid");
            }
        }
        let mut events = run.events(self);
        events.extend(run.extra.clone());
        if events.iter().any(|e| matches!(e, Event::Traded { .. })) {
            run.m.trades_in_block += 1;
        }
        let more = run.more2(self);
        let out = Outcome {
            result,
            transfers: run.transfers,
            events,
            more,
        };
        // The tape: a row for each event 13 and for event 3, by their numbers.
        crate::tape::keep(&mut run.m, time, &out);
        Ok((run.m, out))
    }

    /// `step`, kept: the state changes only when the action is accepted. A REFUSED ACTION
    /// LEAVES NOTHING: the same action sent again finds the state it found before. An
    /// action ACCEPTED AS A COLLECTION ONLY (`Answer::Collected`, `Run::at_the_limit`) is
    /// accepted: what it handed over is kept, and sent again it gets further.
    pub fn apply(&mut self, time: u32, sender: &str, action: &Action) -> Result<Outcome, String> {
        let (next, out) = self.step(time, sender, action)?;
        // PLANTED (CaCollectedNotKept): it says how many it handed over for and keeps none.
        let dropped = matches!(out.result, Answer::Collected(_))
            && self.faults.has(Fault::CaCollectedNotKept);
        if !dropped {
            *self = next;
        }
        Ok(out)
    }

    /// The best level of a side that is offered to takers: an open
    /// generation with `R > 0`. Lowest ask, highest bid.
    pub fn best(&self, market: u32, side: u8) -> Option<(LevelKey, u32)> {
        let mut it = self
            .levels
            .range((market, side, 0)..=(market, side, u32::MAX))
            .filter_map(|(k, l)| l.open().filter(|g| l.gens[g].r > 0).map(|g| (*k, g)));
        if side == ASK {
            it.next()
        } else {
            it.next_back()
        }
    }

    /// `(remaining, claimable)` of an order (TS 2, A5); `claimable` is
    /// nothing when it does not fit. (`claimable`: by its shares since it was last
    /// paid, and what a claim paid in part left unpaid.)
    pub fn order_figures(&self, id: u64) -> Option<(u64, Option<u64>)> {
        let o = self.orders.get(&id)?;
        let g = &self.levels[&(o.market, o.side, o.price.rank())].gens[&o.g];
        let (r, s) = if g.open {
            (g.r, g.s)
        } else {
            (g.final_r, g.final_s)
        };
        let by_shares = earned(o.s, g.acc, o.acc0).and_then(|e| e.checked_add(o.unpaid));
        Some((remaining(o.s, r, s), by_shares))
    }

    /// What a claim or a cancel of the order PAYS now (point 6, 3): ALL
    /// its generation is due when it is alone in it, the figure by its
    /// shares ([`Self::order_figures`]) while it shares it. Nothing where
    /// the action would be refused (`overflow`, `fault: due`).
    /// (Covers by the group's record: a CLAIM pays it as far as the row the orders are
    /// paid from reaches once the claim's action has collected; the rest stays this
    /// figure. A cancel pays all of it or is refused.)
    pub fn order_pays(&self, id: u64) -> Option<u64> {
        let o = self.orders.get(&id)?;
        let g = &self.levels[&(o.market, o.side, o.price.rank())].gens[&o.g];
        let by_shares = self.order_figures(id)?.1.filter(|e| *e <= g.due)?;
        Some(if g.n == 1 { g.due } else { by_shares })
    }

    /// TS 6, A2, H1: whether an order resting at `p` would trade there.
    pub fn crosses(&self, market: u32, side: u8, p: Price) -> bool {
        let m = &self.markets[&market];
        if side == BID {
            bid_crosses_pool(m.x, m.k, p, self.faults)
                || self.best(market, ASK).is_some_and(|(k, _)| p.rank() >= k.2)
        } else {
            ask_crosses_pool(m.x, m.y, m.k, p, self.faults)
                || self.best(market, BID).is_some_and(|(k, _)| p.rank() <= k.2)
        }
    }

    /// Rule 4b, a read: the LEAST amount of the market's other token with
    /// which `amount` of `token` is not in excess by rule 4's own first
    /// test, `amount * R_other <= answer * R_token` on the pool's rows:
    /// `ceil(amount * R_other / R_token)`. Entered together, the two make
    /// no conversion leg: they are in proportion, or the answer is over by
    /// less than one atom, which pays for no leg.
    pub fn in_proportion(&self, market: u32, token: u32, amount: u64) -> Result<u64, String> {
        self.proportion(self.faults, market, token, amount)
    }

    /// Rule 4b's checks and its figure, for the read and for rule 4c's
    /// entry: ONE function. `f`: the planted faults it is asked with (rule
    /// 4c plants its own two of the figure in its own call only).
    fn proportion(&self, f: Faults, market: u32, token: u32, amount: u64) -> Result<u64, String> {
        let Some(asked) = self.markets.get(&market) else {
            return no("no market");
        };
        // PLANTED (ProportionOfFirstMarket): market 1's pool, whatever the market.
        let pool = if f.has(Fault::ProportionOfFirstMarket) {
            self.markets.get(&1).unwrap_or(asked)
        } else {
            asked
        };
        let (rx, ry) = if f.has(Fault::ProportionWithoutPot) {
            (pool.x as u128, pool.y as u128)
        } else {
            // Margin, part 2: with the interest charged so far.
            // PLANTED (MgEarnedNotCounted): without it.
            let (rx, ry) = pool.totals();
            let earned = |token| match f.has(Fault::MgEarnedNotCounted) {
                true => 0,
                false => self.s2.margin.earned(market, token) as u128,
            };
            (rx + earned(pool.base), ry + earned(pool.quote))
        };
        let (of_token, of_other) = if token == asked.base {
            (rx, ry)
        } else if token == asked.quote || f.has(Fault::ProportionAnyToken) {
            (ry, rx)
        } else {
            return no("not this market's token");
        };
        let (of_token, of_other) = if f.has(Fault::ProportionSidesSwapped) {
            (of_other, of_token)
        } else {
            (of_token, of_other)
        };
        if amount == 0 && !f.has(Fault::ProportionZeroAnswered) {
            return no("zero amount");
        }
        let product = w(amount).mul(w(of_other));
        let answer = if f.has(Fault::ProportionRoundsDown) {
            product.div_floor(w(of_token))
        } else {
            product.div_ceil(w(of_token))
        };
        if f.has(Fault::ProportionNarrowed) {
            // PLANTED: what does not fit a u64 is cut to it.
            return Ok(answer.0[0]);
        }
        answer.to_u64().ok_or_else(|| "overflow".to_string())
    }

    pub fn listable(&self, token: u32) -> bool {
        let t = &self.ledger.tokens[&token];
        t.flags & flags::LISTABLE == flags::LISTABLE
            && t.may_proxy & (flags::PROXY_TRANSFER | flags::PROXY_ACCEPT) == 0
    }

    /// The market whose share token `token` is.
    pub fn share_of(&self, token: u32) -> Option<u32> {
        self.markets
            .iter()
            .find(|(_, m)| m.share_token == token)
            .map(|(id, _)| *id)
    }
}

impl Run {
    pub(crate) fn f(&self) -> Faults {
        self.m.faults
    }
    pub(crate) fn mk(&mut self, id: u32) -> &mut Market {
        self.m.markets.get_mut(&id).expect("market")
    }
    pub(crate) fn gen(&mut self, key: LevelKey, g: u32) -> &mut Gen {
        if !self.touched.contains(&(key, g)) {
            self.touched.push((key, g));
        }
        self.m
            .levels
            .get_mut(&key)
            .expect("level")
            .gens
            .get_mut(&g)
            .expect("generation")
    }
    /// The block's next number on the tape. An action's trade carries it
    /// (its event 3 and its transfers); the count goes on when the action is
    /// accepted.
    pub(crate) fn seq(&self) -> u64 {
        (self.m.block as u64) << 32 | self.m.trades_in_block as u64
    }
    /// A FORCED COVER'S NUMBER: the block's next, TAKEN where the cover is
    /// made, so that the cover made after it and the action's own trade carry
    /// the numbers after. (A trade already made in the action holds the next
    /// number until the action ends: a cover made after it, which only the
    /// planted `CvAfterAction` does, takes the one after that.)
    pub(crate) fn cover_seq(&mut self) -> u64 {
        let seq = self.seq() + self.traded.is_some() as u64;
        // PLANTED (TpCoverSeqNotTaken): the number is read and not taken.
        if !self.f().has(Fault::TpCoverSeqNotTaken) {
            self.m.trades_in_block += 1;
        }
        seq
    }
    pub(crate) fn spot(&self, token: u32) -> u64 {
        self.m.ledger.balance(&Address::spot(&self.sender), token)
    }

    /// EVERY transfer `ex` sends goes through here, and so does the one
    /// debit of a spot row (S1).
    pub(crate) fn send(
        &mut self,
        token: u32,
        from: Address,
        to: Address,
        amount: u64,
        data: Data,
    ) -> R<()> {
        if amount == 0 {
            return Ok(());
        }
        if from.is_spot() && from.beneficiary != self.sender && !self.f().has(Fault::GuardS1Removed)
        {
            return no("fault: spot");
        }
        let mut to = to;
        if self.f().has(Fault::PayOwnBalance) && to.is_spot() && data.w == "claim" {
            to = Address::wallet(&to.beneficiary);
        }
        let stated = match to.kind {
            kind::SPOT => terms::SPOT,
            kind::POOL => terms::POOL,
            kind::LEVEL => terms::LEVEL,
            kind::PAID => terms::PAID,
            kind::QUEUE => terms::QUEUE,
            kind::MARGIN => terms::MARGIN,
            _ => terms::OWN,
        };
        // Margin, part 2: a margin row is debited in its beneficiary's own action only, and
        // the pool's row cannot pay what it has lent.
        // (Part 3: but by a forced cover, which takes from the covered row what the cover
        // cost.)
        if from.is_margin()
            && from.beneficiary != self.sender
            && data.w != crate::cover::transfer::COVER.0
        {
            return no("fault: margin");
        }
        // Covers by the group's record: nor, at once, what the covered have not handed
        // over yet, nor can the row the orders are paid from pay what the pool's row still
        // owes it: the action collects for it first (`Run::short`, `Run::collected`).
        if matches!(from.kind, kind::POOL | kind::PAID)
            && from.trustee == EX
            && data.w != crate::cover::transfer::COVER.0
            && self.m.ledger.balance(&from, token) < amount
        {
            self.short(&from, token, amount)?;
        }
        self.m
            .ledger
            .transfer(EX, token, &from, &to, amount, stated)?;
        for a in [&from, &to] {
            if a.kind == kind::PAID {
                self.paid.insert(a.tag as u32);
            }
        }
        self.transfers.push(Transfer {
            token,
            from,
            to,
            amount,
            memo: data.memo(),
            data,
        });
        Ok(())
    }

    pub(crate) fn act(&mut self, action: &Action) -> R<Answer> {
        // Margin, part 3: an action that names a market (but an order's cancel) makes the
        // market's clock step first, with the covers time has made due; then the covers
        // its own effect would make due are made BEFORE that effect, from the state as it
        // stood (T `apply_r4`, `r4_covers`).
        let covered = self.margin_named(action).filter(|mk| {
            self.m.s2.is_open(crate::margin::BIT)
                && self.m.markets.contains_key(mk)
                && self.m.s2.markets.contains_key(mk)
        });
        let Some(mk) = covered else {
            return self.act_plain(action);
        };
        if matches!(action, Action::Cancel { .. }) {
            // T: a cancel makes no cover. Nothing but the sender's own position can be
            // past its line after one.
            // (It collects as every action that names a market does, and for what it
            // pays itself.)
            let stood = self.clone();
            let answer = match self.collected(mk, &|run: &mut Run| run.act_plain(action)) {
                Ok(answer) => answer,
                Err(said) => return self.at_the_limit(stood, mk, said),
            };
            if !self.failing(mk).is_empty() {
                return no(crate::margin::text::PAST_LINE);
            }
            return Ok(answer);
        }
        // PLANTED (MgRateParamsFirst): the new settings of `setParams` are in force in the
        // action's own clock step. (`ParamsBeforeClock` does not reach this: its early
        // write comes in `set_params`, after the step made here.)
        if let Action::Two(crate::stage2::Action2::SetParams { market, params }) = action {
            if *market == mk && self.f().has(Fault::MgRateParamsFirst) {
                self.m.s2.markets.get_mut(&mk).expect("market").params = *params;
            }
        }
        // PLANTED (CaCollectedNoClock): what a collection only keeps is the state before
        // the clock step.
        let early = self
            .f()
            .has(Fault::CaCollectedNoClock)
            .then(|| self.clone());
        self.clock_step(mk)?;
        // AS THE BOOKS STOOD after the clock step: what an action at the most it may
        // collect goes back to (`Run::at_the_limit`).
        let stood = early.unwrap_or_else(|| self.clone());
        let done = self.covers(mk, crate::cover::ACTION, &|run: &mut Run| {
            run.act_plain(action)
        });
        match done {
            // (A claim is never at the limit: it is paid as far as its row reaches and
            // keeps what it collected, `Run::claim_pays`; with nothing collected and
            // nothing to pay it is refused there.)
            // NOR IS A MOVE into or out of a margin account, BY CONSTRUCTION (settled
            // 25 Dec): it pays between its sender's own rows, never from the pool's; and
            // it may stand in one transaction beside its sender's own transfer (a deposit
            // moved on, a withdrawal from margin), which must not go alone. Its refusal
            // stays a refusal, and the transaction is all or nothing.
            Err(said)
                if !matches!(
                    action,
                    Action::Claim { .. } | Action::ToMargin { .. } | Action::ToSpot { .. }
                ) =>
            {
                self.at_the_limit(stood, mk, said)
            }
            done => done,
        }
    }

    /// The action's own effect.
    fn act_plain(&mut self, action: &Action) -> R<Answer> {
        // Stage 2: the clock step first (C1) and the actions actions-2.md
        // adds or replaces; then what it does after stage 1's effects.
        let answer = match self.before2(action) {
            Some(answer) => answer?,
            None => self.act1(action)?,
        };
        self.after2(action, &answer)?;
        Ok(answer)
    }

    fn act1(&mut self, action: &Action) -> R<Answer> {
        let sender = self.sender.clone();
        match action {
            Action::Two(_) => unreachable!("stage 2 answers its own actions"),
            Action::Open { token } => self.open(*token).map(|_| Answer::None),
            Action::CreateMarket {
                base,
                quote,
                base_amount,
                quote_amount,
                fee_ppm,
                base_name,
                quote_name,
            } => self
                .create(
                    *base,
                    *quote,
                    *base_amount,
                    *quote_amount,
                    *fee_ppm,
                    [base_name, quote_name],
                )
                .map(Answer::Number),
            Action::EnterPool {
                market,
                base,
                quote,
                at_least,
            } => self
                .enter(*market, *base, *quote, *at_least)
                .map(Answer::Enter),
            Action::InProportion {
                market,
                token,
                amount,
            } => {
                // Stage 2: a read does no clock step.
                // PLANTED (ProportionStepsClock): C1 first, as a taking action.
                if self.m.markets.contains_key(market) && self.f().has(Fault::ProportionStepsClock)
                {
                    self.clock_step(*market)?;
                }
                // A READ: `Model::in_proportion` cannot write (`&self`).
                let said = self.m.in_proportion(*market, *token, *amount)?;
                if self.f().has(Fault::ProportionSaysPool) {
                    // PLANTED: the read says something.
                    let m = &self.m.markets[market];
                    self.extra.push(Event::PoolChanged {
                        market: *market,
                        x: m.x,
                        y: m.y,
                        t: m.t,
                        fx: m.fx,
                        fy: m.fy,
                        time: self.time,
                    });
                }
                Ok(Answer::Amount(said))
            }
            Action::EnterInProportion {
                market,
                token,
                amount,
                at_most,
            } => self
                .enter_in_proportion(*market, *token, *amount, *at_most)
                .map(Answer::Enter),
            Action::ExitPool {
                market,
                shares,
                at_least,
            } => self.exit(*market, *shares, *at_least).map(|_| Answer::None),
            Action::PlaceLimit(o) => self.place(o).map(Answer::Place),
            Action::Cancel { order } => self.cancel(*order).map(|_| Answer::None),
            Action::CancelAll { market } => self.cancel_all(*market).map(Answer::CancelAll),
            Action::Claim { order } => self.claim(*order).map(|_| Answer::None),
            Action::Take {
                market,
                mode,
                side,
                amount,
                worst_price,
                at_least,
            } => self
                .take(*market, *mode, *side, *amount, *worst_price, *at_least)
                .map(Answer::Take),
            Action::SetMaxLevels { n } => {
                if sender != EX && !self.f().has(Fault::SetMaxLevelsAnySender) {
                    return no("not owner");
                }
                if *n == 0 || *n > MAX_LEVELS_MOST {
                    return no("bad number");
                }
                self.m.max_levels = *n;
                self.extra.push(Event::ConfigChanged {
                    max_levels: *n,
                    min_take: self.m.min_take,
                });
                Ok(Answer::None)
            }
            Action::SetMinTake { n } => {
                if sender != EX && !self.f().has(Fault::SetMinTakeAnySender) {
                    return no("not owner");
                }
                // Any number: the least is `max(1, n)` atoms, held to one
                // whole token (`math::least_take`).
                self.m.min_take = *n;
                self.extra.push(Event::ConfigChanged {
                    max_levels: self.m.max_levels,
                    min_take: *n,
                });
                Ok(Answer::None)
            }
            Action::ToMargin {
                market,
                token,
                amount,
            } => self
                .margin_move(Move::ToMargin, *market, *token, *amount)
                .map(|_| Answer::None),
            Action::ToSpot {
                market,
                token,
                amount,
            } => self
                .margin_move(Move::ToSpot, *market, *token, *amount)
                .map(|_| Answer::None),
            Action::TokensTransfer {
                token,
                from,
                to,
                amount,
            } => {
                let stated = self
                    .m
                    .ledger
                    .row(to, *token)
                    .map_or(terms::OWN, |r| r.terms);
                self.m
                    .ledger
                    .transfer(&sender, *token, from, to, *amount, stated)?;
                Ok(Answer::None)
            }
            Action::TokensSetReject { token, on } => {
                if *on {
                    self.m.ledger.reject.insert((sender, *token));
                } else {
                    self.m.ledger.reject.remove(&(sender, *token));
                }
                Ok(Answer::None)
            }
        }
    }

    // Rule 0.
    fn open(&mut self, token: u32) -> R<()> {
        if !self.m.ledger.tokens.contains_key(&token) {
            return no("no token");
        }
        self.m.ledger.accept(token)?;
        let stated = if self.f().has(Fault::OpenOtherTerms) {
            terms::POOL
        } else {
            terms::SPOT
        };
        self.m
            .ledger
            .open(&Address::spot(&self.sender), token, stated)?;
        Ok(())
    }

    // Rule 3.
    fn create(
        &mut self,
        base: u32,
        quote: u32,
        x0: u64,
        y0: u64,
        fee_ppm: u32,
        names: [&str; 2],
    ) -> R<u32> {
        let f = self.f();
        // Point (e): a short name is 0 to 8 characters, each a capital letter A to Z or a
        // digit; empty is none given.
        let name_ok = |name: &str| {
            // PLANTED (NameNineAccepted): nine characters pass.
            let most = 8 + f.has(Fault::NameNineAccepted) as usize;
            name.chars().count() <= most
                && name.chars().all(|c| {
                    c.is_ascii_uppercase()
                        || c.is_ascii_digit()
                        // PLANTED (NameLowercaseAccepted): a lowercase letter passes.
                        || (f.has(Fault::NameLowercaseAccepted) && c.is_ascii_lowercase())
                        // PLANTED (NameSymbolAccepted): whatever is no lowercase letter passes.
                        || (f.has(Fault::NameSymbolAccepted) && !c.is_ascii_lowercase())
                })
        };
        let bad_name = !names.iter().all(|n| name_ok(n));
        if base == quote {
            return no("same token");
        }
        for t in [base, quote] {
            if !self.m.ledger.tokens.contains_key(&t) {
                return no("no token");
            }
        }
        for t in [base, quote] {
            let special = f.has(Fault::ShareTokenSpecial) && self.m.share_of(t).is_some();
            if (!self.m.listable(t) && !f.has(Fault::ListingIgnored)) || special {
                return no("token not listable");
            }
        }
        for t in [base, quote] {
            if self
                .m
                .ledger
                .row(&Address::spot(&self.sender), t)
                .is_some_and(|r| r.frozen)
                && !f.has(Fault::FrozenIgnored)
            {
                return no("token frozen");
            }
        }
        if fee_ppm > MAX_FEE_PPM {
            return no("bad fee");
        }
        // The names are asked with the arguments' form: after the fee, before anything is
        // read of what exists or of funds.
        // PLANTED (NameCheckedAfterExists): asked only after `market exists`.
        if bad_name && !f.has(Fault::NameCheckedAfterExists) {
            return no("bad name");
        }
        let same = |m: &Market| {
            m.fee_ppm == fee_ppm
                && ((m.base == base && m.quote == quote)
                    || (m.base == quote && m.quote == base && !f.has(Fault::MarketExistsOneWay)))
        };
        if self.m.markets.values().any(same) {
            return no("market exists");
        }
        if bad_name {
            return no("bad name");
        }
        let bp = self.m.ledger.tokens[&base].precision;
        let qp = self.m.ledger.tokens[&quote].precision;
        if x0 < MIN_RESERVE || y0 < MIN_RESERVE {
            return no("pool too small");
        }
        if self.spot(base) < x0 || self.spot(quote) < y0 {
            return no("insufficient funds");
        }
        // Tokens may refuse `ex`'s accept: the action fails with its text.
        self.m.ledger.accept(base)?;
        self.m.ledger.accept(quote)?;
        let id = self.m.next_market;
        self.m.next_market += 1;
        let share_token = self.m.ledger.next_token();
        self.m.ledger.tokens.insert(
            share_token,
            Token {
                precision: bp,
                flags: flags::LISTABLE,
                may_proxy: 0,
                issuer: EX.into(),
                supply: 0,
                denies_ex: false,
            },
        );
        self.m.ledger.accepted.insert(share_token);
        let t = if f.has(Fault::SharesFromQuote) {
            y0
        } else {
            x0
        };
        self.m.markets.insert(
            id,
            Market {
                base,
                quote,
                bp,
                qp,
                fee_ppm,
                share_token,
                x: x0,
                y: y0,
                fx: 0,
                fy: 0,
                sx: 0,
                sy: 0,
                t,
                k: x0 as u128 * y0 as u128,
                unclaimed: [0, 0],
                last: None,
                next_g: 0,
                // PLANTED (NamesSwapped): kept the wrong way round.
                base_name: names[f.has(Fault::NamesSwapped) as usize].to_string(),
                quote_name: names[!f.has(Fault::NamesSwapped) as usize].to_string(),
            },
        );
        let data = Data::new("enter", id).deal(x0, y0);
        let me = Address::spot(&self.sender);
        self.send(base, me.clone(), Address::pool(id), x0, data.clone())?;
        self.send(quote, me.clone(), Address::pool(id), y0, data.clone())?;
        self.m
            .ledger
            .mint(share_token, t + f.has(Fault::MintExtra) as u64);
        self.send(share_token, Address::issuer(), me, t, data)?;
        let side_pool_of = self
            .m
            .share_of(base)
            .or(self.m.share_of(quote))
            .unwrap_or(0);
        self.created = Some(Event::MarketCreated {
            market: id,
            base,
            quote,
            fee_ppm,
            share_token,
            base_precision: bp,
            side_pool_of,
            quote_precision: qp,
            // PLANTED (NamesNotInEvent): the event says no names.
            base_name: names[0]
                .chars()
                .filter(|_| !f.has(Fault::NamesNotInEvent))
                .collect(),
            quote_name: names[1]
                .chars()
                .filter(|_| !f.has(Fault::NamesNotInEvent))
                .collect(),
        });
        Ok(id)
    }

    /// List 13: `px`, the price reached by a trade's final fill: that
    /// level's grid price, or the pool's price after the trade. Every trade
    /// sets the market's last price to it.
    pub(crate) fn print(
        &mut self,
        mk: u32,
        last_level: Option<Price>,
        base: u64,
        quote: u64,
    ) -> Px {
        let m = &self.m.markets[&mk];
        let px = if self.f().has(Fault::LastFromAmounts) {
            Px::floor(quote, base).unwrap_or(Px { m: 0, x: 0 })
        } else {
            last_level.map_or(Px::of_pool(m.x, m.y), Px::of_grid)
        };
        self.mk(mk).last = Some(px);
        px
    }

    /// A generation stops being offered: frozen as it is (TS A5).
    pub(crate) fn close(&mut self, key: LevelKey, g: u32) -> R<()> {
        let gen = self.gen(key, g);
        gen.open = false;
        gen.final_r = gen.r;
        gen.final_s = gen.s;
        let last = gen.clone();
        self.closed.push((key, g, last));
        self.sweep(key, g)
    }

    /// E5: when the last order of a generation is gone, open or closed
    /// (list 12), what is left of its `R` goes to the pool's fee pot and the
    /// generation's row is removed. NOTHING IS LEFT OF ITS `due` (point 6,
    /// 3): the order that went last was alone in the generation and was
    /// paid all of it (`settle`). A generation emptied with proceeds unpaid
    /// is a fault, and the action that would leave it so is refused.
    fn sweep(&mut self, key: LevelKey, g: u32) -> R<()> {
        let gen = self.gen(key, g).clone();
        if gen.n > 0 || (gen.open && self.f().has(Fault::OpenDustKept)) {
            return Ok(());
        }
        let (mk, side, rank) = key;
        if self.f().has(Fault::DustKept) {
            return Ok(());
        }
        if gen.due != 0 {
            return no("fault: due");
        }
        self.m.levels.get_mut(&key).unwrap().gens.remove(&g);
        if self.m.levels[&key].gens.is_empty() && !self.f().has(Fault::GenerationPerLevel) {
            // No row is kept for an emptied level (list 13).
            self.m.levels.remove(&key);
        }
        if gen.open || !self.f().has(Fault::SweptClosedSilent) {
            // One event says it is gone (lists 12 and 13).
            self.emptied.push((key, g, gen.acc));
        }
        let m = self.mk(mk).clone();
        // A bid offers quote and is paid base; an ask the other way.
        let offered = if side == BID { m.quote } else { m.base };
        let data = Data::new("dust", mk);
        self.send(
            offered,
            Address::level(mk, side, rank),
            Address::pool(mk),
            gen.r,
            data,
        )?;
        // PLANTED (SweepToFirstMarket): the figures of market 1 take it.
        let pot = if self.f().has(Fault::SweepToFirstMarket) {
            1
        } else {
            mk
        };
        let m = self.mk(pot);
        if side == BID {
            m.fy = add(m.fy, gen.r)?;
        } else {
            m.fx = add(m.fx, gen.r)?;
        }
        Ok(())
    }

    /// TS 6 with A4: `offered` joins the level's open generation as a new
    /// order. Refuses before it changes anything.
    fn join(&mut self, mk: u32, side: u8, p: Price, offered: u64, kind: u8) -> R<u64> {
        let key = (mk, side, p.rank());
        let mut open = self.m.levels.get(&key).and_then(|l| l.open());
        if let Some(g) = open {
            let gen = &self.m.levels[&key].gens[&g];
            if gen.s > gen.r as u128 * SHARE_RATIO && !self.f().has(Fault::NearlyEmptyJoined) {
                // Nearly empty: closed as it is, a new one is opened (A4).
                open = None;
                // Nothing below can refuse once it is closed: the new generation is empty.
                self.close(key, g)?;
            }
        }
        let (r, s_all) = open.map_or((0, 0), |g| {
            let gen = &self.m.levels[&key].gens[&g];
            (gen.r, gen.s)
        });
        let s = if s_all == 0 {
            offered as u128
        } else {
            shares_for(offered, r, s_all, self.f()).ok_or("overflow")?
        };
        if s == 0 {
            return no("order too small");
        }
        if s >= SHARE_LIMIT || s_all + s >= SHARE_LIMIT {
            return no("overflow");
        }
        let r = add(r, offered)?;
        // List 13: the market's counter; a number is never used twice.
        let per_level = self.f().has(Fault::GenerationPerLevel);
        let next = self.m.markets[&mk].next_g;
        if open.is_none() && !per_level {
            self.mk(mk).next_g = next + 1;
        }
        let level = self.m.levels.entry(key).or_default();
        let g = match open {
            Some(g) => g,
            None => {
                let g = if per_level {
                    level.next_g += 1;
                    level.next_g - 1
                } else {
                    next
                };
                level.gens.insert(
                    g,
                    Gen {
                        r: 0,
                        s: 0,
                        acc: 0,
                        due: 0,
                        open: true,
                        n: 0,
                        final_r: 0,
                        final_s: 0,
                    },
                );
                g
            }
        };
        if !self.touched.contains(&(key, g)) {
            self.touched.push((key, g));
        }
        let gen = level.gens.get_mut(&g).unwrap();
        gen.r = r;
        gen.s += s;
        gen.n += 1;
        let acc0 = gen.acc;
        let id = self.m.next_order;
        self.m.next_order += 1;
        self.m.orders.insert(
            id,
            Order {
                owner: self.sender.clone(),
                market: mk,
                side,
                price: p,
                g,
                s,
                acc0,
                kind,
                unpaid: 0,
            },
        );
        Ok(id)
    }

    /// Rule 9's legs (TS 9 with A1, A8, G1, H2, N1, Q1, X2).
    /// THE POOL'S BOOK, which every price is worked from: its two reserves and the kept
    /// product. NEVER what its row holds. While covered borrowers have yet to hand over,
    /// the row stands under its book (it has advanced what a cover's orders earned, or is
    /// owed what a cover cost); the price the pool quotes, its leg of a trade, the bands
    /// and the stop are the same to the atom for it (the owner, 22 Dec: the advance
    /// "shouldn't impact the pools pricing algorithm").
    pub(crate) fn book(&self, mk: u32) -> (u64, u64, u128) {
        let m = &self.m.markets[&mk];
        // PLANTED (CaPriceFromRow): the reserves less what the rows have yet to be handed.
        if self.f().has(Fault::CaPriceFromRow) {
            let book = &self.m.s2.margin;
            let less = |reserve: u64, token: u32| {
                let short = book.owed(mk, token) - book.paid_due(mk, token) as i128;
                reserve - (short.max(0) as u64).min(reserve - 1)
            };
            let (x, y) = (less(m.x, m.base), less(m.y, m.quote));
            return (x, y, x as u128 * y as u128);
        }
        (m.x, m.y, m.k)
    }

    pub(crate) fn legs(&mut self, mk: u32, buy: bool, amount: u64, limit: Ratio) -> R<Legs> {
        let f = self.f();
        let (ppm, pays) = {
            let m = &self.m.markets[&mk];
            (
                if f.has(Fault::TakeFeeNotTaken) {
                    0
                } else {
                    m.fee_ppm
                },
                if buy { m.quote } else { m.base },
            )
        };
        let funds = self.funds(pays);
        let mut spent = 0u128;
        let max = self.m.max_levels + f.has(Fault::LevelLimitOffByOne) as u32;
        let (side, book) = if buy { (BUY, ASK) } else { (SELL, BID) };
        let mut l = Legs {
            left: amount,
            ..Legs::default()
        };
        let hidden = (f.has(Fault::TimeMatters) && self.time >= 2_000_000_000)
            || f.has(Fault::TakeSkipsLevels);
        // PLANTED (TakeFeeRoundsDown): the fee of every leg rounded down.
        let leg_fee = move |a: u64| {
            if f.has(Fault::TakeFeeRoundsDown) {
                (a as u128 * ppm as u128 / (PPM - ppm as u128)) as u64
            } else {
                fee(a, ppm, f)
            }
        };
        // A pool leg's fee at its band's `rate`, and the part of it above the market's fee
        // (the tested split: the market's part is `floor(fee * f / rate)`).
        let pool_fee = move |a: u64, rate: u64| {
            let fee = if f.has(Fault::TakeFeeRoundsDown) {
                (a as u128 * rate as u128 / (PPM - rate as u128)) as u64
            } else {
                fee(a, rate as u32, f)
            };
            let own = if rate <= ppm as u64 {
                fee
            } else {
                (fee as u128 * ppm as u128 / rate as u128) as u64
            };
            (fee, fee - own)
        };
        // Margin, part 3: the no chase bands of this take, laid out once.
        let chase = self.chase2(mk, !buy, ppm);
        while l.left > 0 && l.used < max {
            let found = if hidden { None } else { self.m.best(mk, book) };
            if let (false, Some((key, g))) = (buy, found) {
                if !can_buy(self.m.levels[&key].gens[&g].r, Price::from_rank(key.2)) {
                    // It cannot buy: closed as it is, and passed over (G1, X2).
                    self.close(key, g)?;
                    l.used += 1;
                    continue;
                }
            }
            let level = found.filter(|(k, _)| within(side, Price::from_rank(k.2), limit, f));
            let (x, y, k) = self.book(mk);
            // 9b (stage 2): one more bound on the pool leg.
            let band = self.band2(mk, x, y);
            l.band_cut = false;
            let (yb, xq) = (w(y).mul(w(limit.base)), w(x).mul(w(limit.quote)));
            let pool_beats_limit = if buy { yb < xq } else { yb > xq };
            if level.is_none() && !pool_beats_limit {
                break;
            }
            // Stage 2, the surcharge's bands over the reserve of the token handed in: the
            // rate of the band the pool stands in, and where that band ends.
            // PLANTED (ChaseBandsEachRound): laid out again from the reserve as it stands.
            let chase = if f.has(Fault::ChaseBandsEachRound) {
                self.chase2(mk, !buy, ppm)
            } else {
                chase.clone()
            };
            let (rate, end) = self
                .schedule2(mk, !buy, ppm, &chase)
                .at(if buy { y } else { x });
            // The hand-over (point 6, 4): with a level ahead the pool is
            // taken only while its reserve stands above the level's limit
            // on the kept product; otherwise the level comes first. Stage 2: the limit
            // knows the fee (the tested `v_lim_fee`): where the band's rate is over the
            // market's fee, which is all a level's fill pays, the level comes earlier.
            // PLANTED (HandOverByPrice): as if the pool leg paid the market's fee.
            let over = if f.has(Fault::HandOverByPrice) {
                ppm as u64
            } else {
                rate
            };
            let pool_beats_level = level.is_none_or(|(key, _)| {
                let p = Price::from_rank(key.2);
                if buy {
                    buy_room_at(x, k, p, ppm, over, f) > 0
                } else {
                    sell_room_at(x, y, k, p, ppm, over, f) > 0
                }
            });
            if pool_beats_level {
                let mut bounds = vec![Bound::Ratio(limit)];
                if let Some((key, _)) = level {
                    bounds.push(Bound::PriceAt(Price::from_rank(key.2), ppm, over));
                }
                if buy {
                    // The leg as rule 9 and the limit bound it; `cut`: the limit did.
                    let all = buy_pool_leg(x, y, k, l.left, &bounds, f, |_, dy| band.buy(y, dy));
                    let cut = band.bounds()
                        && all < buy_pool_leg(x, y, k, l.left, &bounds, f, |_, _| true);
                    l.band_cut = cut;
                    if all > 0 {
                        // 9b: a leg the limit cut ends with the quote reserve exactly at the
                        // limit (the tested model's leg is whole in the token handed in).
                        // PLANTED (LimitLegByBase): it pays for its base atoms alone.
                        let cost = narrow(buy_cost(x, y, k, all, f))?;
                        let whole = match band.stop {
                            Some([_, stop]) if cut && !f.has(Fault::LimitLegByBase) => stop - y,
                            _ => cost,
                        };
                        // A leg that would pass its band's end stops there, the quote reserve
                        // exactly at it (it may buy no whole base atom); the round after it
                        // goes on in the next band, at that band's rate.
                        let (mut dx, dy) = match end.filter(|e| whole > e - y) {
                            Some(e) => {
                                l.band_cut = false;
                                let dx = buy_pool_leg(x, y, k, all, &bounds, f, |_, dy| {
                                    y as u128 + dy <= e as u128
                                });
                                (dx, e - y)
                            }
                            None => (all, whole),
                        };
                        if f.has(Fault::MinPoolIgnored) && dx == x - 1 && l.left > dx {
                            // PLANTED: the pool's last atom goes with the leg, for nothing more.
                            dx = x;
                        }
                        let (fee, sur) = pool_fee(dy, rate);
                        spent += dy as u128 + fee as u128;
                        if spent > funds {
                            return no("insufficient funds");
                        }
                        let m = self.mk(mk);
                        m.x -= dx;
                        m.y = add(m.y, dy)?;
                        if f.has(Fault::FeeToReserve) {
                            m.y = add(m.y, fee)?;
                        } else if !f.has(Fault::FeeNotInPot) {
                            // PLANTED (SurchargeToFeePot): all of it to the fee pot.
                            let pot = if f.has(Fault::SurchargeToFeePot) {
                                0
                            } else {
                                sur
                            };
                            m.fy = add(m.fy, fee - pot)?;
                            m.sy = add(m.sy, pot)?;
                        }
                        l.base += dx;
                        l.quote = add(l.quote, dy)?;
                        l.fee = add(l.fee, fee)?;
                        l.surcharge = add(l.surcharge, sur)?;
                        l.pool_base += dx;
                        if dx > 0 {
                            l.last_level = None;
                        }
                        l.pool_quote += dy;
                        l.left -= dx;
                        l.used += f.has(Fault::CountPoolLegs) as u32;
                        self.leg2(mk, buy, x, y);
                        continue;
                    }
                } else {
                    let all = sell_pool_leg(x, y, k, l.left, &bounds, f, |dx, dy| {
                        band.sell(x, y, dx, dy)
                    });
                    let cut = band.bounds()
                        && all < sell_pool_leg(x, y, k, l.left, &bounds, f, |_, _| true);
                    l.band_cut = cut;
                    // A pool leg that would pay nothing is not made (H2, N1).
                    if all > 0 && sell_proceeds(x, y, k, all, f) > 0 {
                        // A leg that would pass its band's end stops there, the base reserve
                        // exactly at it; the round after it goes on in the next band.
                        let dx = match end.filter(|e| x as u128 + all as u128 > *e as u128) {
                            Some(e) => {
                                l.band_cut = false;
                                e - x
                            }
                            None => all,
                        };
                        let dy = sell_proceeds(x, y, k, dx, f);
                        let (fee, sur) = pool_fee(dx, rate);
                        spent += dx as u128 + fee as u128;
                        if spent > funds {
                            return no("insufficient funds");
                        }
                        let m = self.mk(mk);
                        m.x = add(m.x, dx)?;
                        m.y -= dy;
                        if f.has(Fault::FeeToReserve) {
                            m.x = add(m.x, fee)?;
                        } else if !f.has(Fault::FeeNotInPot) {
                            let pot = if f.has(Fault::SurchargeToFeePot) {
                                0
                            } else {
                                sur
                            };
                            m.fx = add(m.fx, fee - pot)?;
                            m.sx = add(m.sx, pot)?;
                        }
                        l.base += dx;
                        l.quote = add(l.quote, dy)?;
                        l.fee = add(l.fee, fee)?;
                        l.surcharge = add(l.surcharge, sur)?;
                        l.pool_base += dx;
                        l.last_level = None;
                        l.pool_quote += dy;
                        l.left -= dx;
                        l.used += f.has(Fault::CountPoolLegs) as u32;
                        self.leg2(mk, buy, x, y);
                        continue;
                    }
                }
            }
            // PLANTED (LevelLegStopsAfterCut): once the limit has cut the pool leg the take
            // ends, though an order rests further out.
            if f.has(Fault::LevelLegStopsAfterCut) && l.band_cut {
                break;
            }
            // The level leg; a round that makes no leg ends the loop.
            let Some((key, g)) = level else { break };
            let p = Price::from_rank(key.2);
            if f.has(Fault::BandOnLevelLegs) && band.beyond(buy, p.scaled(), k) {
                // PLANTED: 9b bounds the pool leg only; a level beyond the band still fills.
                break;
            }
            let gen = self.m.levels[&key].gens[&g].clone();
            // What the taker gives the level (to PAID), what the level's row
            // delivers, the fee and its base.
            let (d, gives, delivers) = if buy {
                let d = l.left.min(gen.r);
                let q = if f.has(Fault::TakeBuyRoundsDown) {
                    quote_floor(d, p)
                } else {
                    quote_ceil(d, p)
                }
                .ok_or("overflow")?;
                (d, q, d)
            } else {
                // A bid taken whole is paid the base its whole quote buys
                // (point 6, (a): [`bid_leg`]).
                let (d, q) = if f.has(Fault::BidWholeByFloor) {
                    // PLANTED: the rule before it, `floor(R / p)` base at most.
                    let d = l.left.min(max_base(gen.r, p));
                    (d, quote_floor(d, p).expect("at most R"))
                } else {
                    bid_leg(gen.r, p, l.left)
                };
                let d = if f.has(Fault::BidWholeOneMore) && q == gen.r && l.left > d {
                    // PLANTED: an atom more than the rounding of the whole quote.
                    d + 1
                } else {
                    d
                };
                let q = if f.has(Fault::TakeSellRoundsUp) {
                    quote_ceil(d, p).map_or(gen.r, |q| q.min(gen.r))
                } else {
                    q
                };
                if q == 0 {
                    // A level leg that would pay nothing is not made; the take ends (H2).
                    break;
                }
                (d, d, q)
            };
            let fee = leg_fee(gives);
            spent += gives as u128 + fee as u128;
            if spent > funds {
                return no("insufficient funds");
            }
            if f.has(Fault::MakerSpotDebit) {
                // PLANTED: a charge of one atom from a maker's spot row.
                let maker = self
                    .m
                    .orders
                    .values()
                    .find(|o| (o.market, o.side, o.price.rank()) == key && o.g == g)
                    .map(|o| o.owner.clone());
                if let Some(maker) = maker {
                    let pot = if buy {
                        self.m.markets[&mk].quote
                    } else {
                        self.m.markets[&mk].base
                    };
                    if self.m.ledger.balance(&Address::spot(&maker), pot) > 0 {
                        self.send(
                            pot,
                            Address::spot(&maker),
                            Address::pool(mk),
                            1,
                            Data::new("dust", mk),
                        )?;
                        let m = self.mk(mk);
                        if buy {
                            m.fy += 1
                        } else {
                            m.fx += 1
                        }
                    }
                }
            }
            let grown = gen
                .acc
                .checked_add(acc_step(gives, gen.s))
                .ok_or("overflow")?;
            let due = if f.has(Fault::DueNotGrown) {
                gen.due
            } else {
                add(gen.due, gives)?
            };
            {
                let gen = self.gen(key, g);
                gen.r -= delivers;
                gen.acc = grown;
                gen.due = due;
            }
            let m = self.mk(mk);
            let (pot, un) = if buy {
                (&mut m.fy, &mut m.unclaimed[1])
            } else {
                (&mut m.fx, &mut m.unclaimed[0])
            };
            *un = add(*un, gives)?;
            if f.has(Fault::FeeToReserve) {
                if buy {
                    m.y = add(m.y, fee)?
                } else {
                    m.x = add(m.x, fee)?
                }
            } else if !f.has(Fault::FeeNotInPot) {
                *pot = add(*pot, fee)?;
            }
            let (b, q) = if buy {
                (delivers, gives)
            } else {
                (gives, delivers)
            };
            l.base += b;
            l.quote = add(l.quote, q)?;
            l.level_base += b;
            l.level_quote = add(l.level_quote, q)?;
            l.fee = add(l.fee, fee)?;
            l.left -= d;
            l.levels += 1;
            l.used += 1;
            l.fills.push((p, delivers));
            l.last_level = Some(p);
            let r = self.m.levels[&key].gens[&g].r;
            if (buy && r == 0) || (!buy && !can_buy(r, p)) {
                // Filled (TS 9), or left unable to buy (Q1).
                self.close(key, g)?;
            }
        }
        l.capped = l.left > 0 && l.used >= max;
        self.stopped2(&l);
        Ok(l)
    }

    /// The transfers of rule 9: one per level, one into PAID, one each way
    /// for the pool.
    pub(crate) fn pay_legs(&mut self, mk: u32, buy: bool, l: &Legs, order: u64) -> R<()> {
        let (base, quote) = (self.m.markets[&mk].base, self.m.markets[&mk].quote);
        let (side, book) = if buy { (BUY, ASK) } else { (SELL, BID) };
        // What the taker receives and what it pays with.
        let (gets, pays) = if buy { (base, quote) } else { (quote, base) };
        let me = self.me();
        // Every transfer of a trade names it (list (17)): the seq its `traded` carries.
        let t = (l.base > 0 && !self.f().has(Fault::TradeNotNamed)).then(|| self.seq());
        let fill = Data::new("fill", mk)
            .order(side, order)
            .deal(l.base, l.quote)
            .trade(t);
        let pay = Data::new("pay", mk)
            .order(side, order)
            .deal(l.base, l.quote)
            .trade(t);
        for (p, amount) in &l.fills {
            self.send(
                gets,
                Address::level(mk, book, p.rank()),
                me.clone(),
                *amount,
                fill.clone().at(*p),
            )?;
        }
        let (to_levels, to_pool, from_pool) = if buy {
            (l.level_quote, l.pool_quote, l.pool_base)
        } else {
            (l.level_base, l.pool_base, l.pool_quote)
        };
        self.send(pays, me.clone(), Address::paid(mk), to_levels, pay.clone())?;
        self.send(
            pays,
            me.clone(),
            Address::pool(mk),
            add(to_pool, l.fee)?,
            pay.fee(l.fee),
        )?;
        self.send(gets, Address::pool(mk), me, from_pool, fill)?;
        if l.base > 0 {
            let said = if self.f().has(Fault::TradedQuoteWithFee) {
                l.quote + l.fee
            } else {
                l.quote
            };
            let px = self.print(mk, l.last_level, l.base, l.quote);
            self.traded = Some(Event::Traded {
                market: mk,
                side,
                base: l.base,
                quote: said,
                fee: l.fee,
                pool_base: l.pool_base,
                levels: l.levels,
                px,
                time: self.time,
                seq: self.seq(),
            });
        }
        Ok(())
    }

    // Rule 9.
    fn take(
        &mut self,
        mk: u32,
        mode: u8,
        side: u8,
        amount: u64,
        limit: Ratio,
        at_least: u64,
    ) -> R<TakeResult> {
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if mode != 0 {
            self.margin_begin(mk, mode, Fault::CaTakeUnhanded)?;
        }
        if side > 1 {
            return no("bad side");
        }
        if amount == 0 {
            return no("zero amount");
        }
        if !limit.valid() {
            return no("bad price");
        }
        let l = self.legs(mk, side == BUY, amount, limit)?;
        if l.base < at_least && !self.f().has(Fault::AtLeastIgnored) {
            return no("filled too little");
        }
        if l.base == 0 {
            return no("nothing done");
        }
        self.least_take(mk, side == BUY, &l)?;
        // Margin, part 2: what the margin row lacks of what it hands over is lent first.
        let (pays, need, got) = {
            let m = &self.m.markets[&mk];
            if side == BUY {
                (m.quote, l.quote as u128 + l.fee as u128, l.base)
            } else {
                (m.base, l.base as u128 + l.fee as u128, l.quote)
            }
        };
        let lent = if mode != 0 {
            self.margin_fund(mk, pays, need)?
        } else {
            0
        };
        self.pay_legs(mk, side == BUY, &l, 0)?;
        if mode != 0 {
            self.margin_traded(mk, pays, lent, need, got)?;
        }
        Ok(TakeResult {
            base: l.base,
            quote: l.quote,
            fee: l.fee,
            levels: l.levels,
        })
    }

    /// THE LEAST TAKE (point 6, (b)): a take that would hand over less
    /// than the least is refused whole. Measured on what it HANDS OVER,
    /// the amount traded of the token it pays with and the fee, which is
    /// the tested model's `amount` of a trade (there a trade is filled
    /// whole or refused; here a take that fills only in part is measured
    /// by its fill). `take` only: an order that rests has N5.
    fn least_take(&self, mk: u32, buy: bool, l: &Legs) -> R<()> {
        let f = self.f();
        if f.has(Fault::LeastTakeNotChecked) {
            return Ok(());
        }
        let m = &self.m.markets[&mk];
        let (hands, precision) = match (buy, f.has(Fault::LeastTakeWrongSide)) {
            (true, false) => (l.quote as u128 + l.fee as u128, m.qp),
            (false, false) => (l.base as u128 + l.fee as u128, m.bp),
            // PLANTED: what the taker receives.
            (true, true) => (l.base as u128, m.bp),
            (false, true) => (l.quote as u128, m.qp),
        };
        let figure = if f.has(Fault::LeastTakeDefaultUsed) {
            MIN_TAKE_DEFAULT
        } else {
            self.m.min_take
        };
        let least = least_take(figure, precision, f) as u128;
        if hands < least || (f.has(Fault::LeastTakeOffByOne) && hands == least) {
            return no("order too small");
        }
        Ok(())
    }

    // Rule 6.
    fn place(&mut self, o: &OrderInput) -> R<PlaceResult> {
        let f = self.f();
        let mk = o.market;
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if o.mode != 0 {
            self.margin_begin(mk, o.mode, Fault::CaPlaceUnhanded)?;
        }
        if o.side > 1 {
            return no("bad side");
        }
        if o.kind > 1 {
            return no("bad kind");
        }
        if o.amount == 0 {
            return no("zero amount");
        }
        if !o.limit.valid() {
            return no("bad price");
        }
        let Some(g) = back(o.side, o.limit, f) else {
            return no("bad price");
        };
        // Stage 2, part 1 (d): far from the slow average an order's price must be on a
        // coarser grid (the tested model's first refusal of an order).
        if !self.on_grid2(mk, g) {
            return no("not on the grid at this distance from the average");
        }
        let (bp, base, quote) = {
            let m = &self.m.markets[&mk];
            (m.bp, m.base, m.quote)
        };
        if too_small(o.amount, g, bp, f) {
            return no("order too small");
        }
        let buy = o.side == BUY;
        let (book, pays) = if buy { (BID, quote) } else { (ASK, base) };
        let me = self.me();
        // A margin order's row says so in its kind.
        let kind = o.kind + if o.mode != 0 { KIND_MARGIN } else { 0 };
        if o.kind == 1 {
            let offered = if buy {
                quote_ceil(o.amount, g).ok_or("overflow")?
            } else {
                o.amount
            };
            if self.funds(pays) < offered as u128 {
                return no("insufficient funds");
            }
            if self.m.crosses(mk, book, g) && !f.has(Fault::PostOnlyCrosses) {
                return no("would cross");
            }
            let id = self.join(mk, book, g, offered, kind)?;
            let lent = self.margin_rest(o, pays, (0, 0), offered, g)?;
            self.send(
                pays,
                me,
                Address::level(mk, book, g.rank()),
                offered,
                Data::new("place", mk).order(o.side, id).at(g),
            )?;
            self.margin_posted(o, pays, lent)?;
            return Ok(PlaceResult {
                order: id,
                rests_at: Some(g),
                rested: o.amount,
                ..PlaceResult::default()
            });
        }
        let l = self.legs(mk, buy, o.amount, o.limit)?;
        let mut out = PlaceResult {
            base: l.base,
            quote: l.quote,
            fee: l.fee,
            returned: l.left,
            ..PlaceResult::default()
        };
        let mut at = g;
        if f.has(Fault::RestAtNearest) {
            at = nearest(o.limit, f).unwrap_or(g);
        }
        if f.has(Fault::RestBuyRoundsUp) && buy {
            at = back(SELL, o.limit, f).unwrap_or(g);
        }
        let mut placed = None;
        if l.left > 0
            && (!l.capped || f.has(Fault::RestAfterLimit))
            && (!too_small(l.left, at, bp, f) || f.has(Fault::RestUnderMinimum))
            && !self.m.crosses(mk, book, at)
        {
            // Buy: it offers quote_ceil(left, g); a figure that does not fit is not placed.
            let offered = if buy {
                quote_ceil(l.left, at)
            } else {
                Some(l.left)
            };
            if let Some(offered) = offered {
                // What the legs took from the same token comes first (E2).
                let spent = if buy {
                    l.level_quote as u128 + l.pool_quote as u128
                } else {
                    l.level_base as u128 + l.pool_base as u128
                } + l.fee as u128;
                if self.funds(pays) < spent + offered as u128 {
                    return no("insufficient funds");
                }
                // A join that would refuse (no share, overflow) leaves the
                // remainder unplaced: not an error (TS W6).
                if let Ok(id) = self.join(mk, book, at, offered, kind) {
                    placed = Some((id, offered));
                    out.order = id;
                    out.rests_at = Some(at);
                    out.rested = l.left;
                    out.returned = 0;
                }
            }
        }
        if l.base == 0 && placed.is_none() {
            return no("nothing done");
        }
        // Margin, part 2: the loan for the part that trades and for the part that rests is
        // taken now, when the order is posted.
        let (need, got) = if buy {
            (l.quote as u128 + l.fee as u128, l.base)
        } else {
            (l.base as u128 + l.fee as u128, l.quote)
        };
        let lent = self.margin_rest(o, pays, (need, got), placed.map_or(0, |p| p.1), at)?;
        self.pay_legs(mk, buy, &l, out.order)?;
        if let Some((id, offered)) = placed {
            // (The rest of a placing that traded is a transfer of that trade's action: it names it too.)
            let t = (l.base > 0 && !f.has(Fault::TradeNotNamed)).then(|| self.seq());
            self.send(
                pays,
                me,
                Address::level(mk, book, at.rank()),
                offered,
                Data::new("place", mk).order(o.side, id).at(at).trade(t),
            )?;
        }
        self.margin_posted(o, pays, lent)?;
        Ok(out)
    }

    /// Rules 7 and 8: what an order is owed is paid to its owner's spot row.
    /// `cancel`: the order goes whatever its generation. Otherwise (claim)
    /// it goes only if its generation is closed. Answers whether anything
    /// was paid or removed.
    fn settle(&mut self, id: u64, cancel: bool) -> R<bool> {
        let f = self.f();
        let o = self.m.orders[&id].clone();
        let key = (o.market, o.side, o.price.rank());
        let gen = self.m.levels[&key].gens[&o.g].clone();
        // A claim and a cancel do not move the level's `acc`: what the order stands at once it is paid.
        let stands_at = gen.acc;
        let (remaining, claimable) = self.m.order_figures(id).unwrap();
        let by_shares = claimable.ok_or("overflow")?;
        if by_shares > gen.due && !f.has(Fault::DueCheckRemoved) && !f.has(Fault::ClaimFromOtherDue)
        {
            // D 1.4: a level never draws on another's proceeds.
            return no("fault: due");
        }
        // POINT 6, 3: an order ALONE in its generation is paid ALL the
        // generation is due, by every claim and by its cancel: the takers
        // paid it for this order's fills and for nobody else's (each part
        // fill is paid for rounded up to an atom, and the figure by shares
        // rounds that atom away again). With several orders in the
        // generation each is paid by its shares, as before, and the one
        // that is left alone in the end is paid what the others' rounding
        // left: nothing of `due` is left to sweep (E5 sweeps `R` alone).
        // PLANTED (LastClaimLeavesDue): by its shares, whatever it is.
        let alone = gen.n == 1 && !f.has(Fault::LastClaimLeavesDue);
        let claimable = if alone { gen.due } else { by_shares };
        let m = self.m.markets[&o.market].clone();
        let (offered, proceeds, un) = if o.side == BID {
            (m.quote, m.base, 0)
        } else {
            (m.base, m.quote, 1)
        };
        // COVERS BY THE GROUP'S RECORD (the owner, 22 Dec): A CLAIM IS PAID AS FAR AS THE
        // ROW THE ORDERS ARE PAID FROM REACHES once its action has collected what it may,
        // and is never refused whole for that; what it is not paid of its own part by
        // its shares stays on the order's row (`unpaid`), and of a generation it is
        // alone in, in the generation's `due`. A cancel is paid in full or refused.
        let claimable_all = claimable;
        let claimable = match cancel {
            true => claimable,
            false => self.claim_pays(o.market, proceeds, claimable)?,
        };
        let in_part = claimable < claimable_all;
        // (An order paid in part stays, whatever its generation: its next claim pays
        // the rest and gives back what it did not sell.)
        let goes = cancel || (!gen.open && !in_part && !f.has(Fault::ClaimKeepsClosed));
        if !goes && claimable_all == 0 {
            return Ok(false);
        }
        if in_part && claimable == 0 {
            // Nothing is there to pay yet: the order's row stands as it was. (The
            // action is accepted: what it collected stays.)
            return Ok(true);
        }
        // What of its own part by its shares the claim does not pay.
        // PLANTED (CaRemainderLost): it is written nowhere.
        let unpaid = match f.has(Fault::CaRemainderLost) {
            true => 0,
            false => by_shares - claimable.min(by_shares),
        };
        // A margin order is paid into its owner's margin row of the market.
        // PLANTED (MgClaimToSpot): into the spot row.
        let owner = if o.kind >= KIND_MARGIN && !f.has(Fault::MgClaimToSpot) {
            Address::margin(&o.owner, o.market)
        } else {
            Address::spot(&o.owner)
        };
        let w = if cancel { "cancel" } else { "claim" };
        let mut data = Data::new(w, o.market).order(o.side, id).at(o.price);
        let back = if goes { remaining } else { 0 };
        if !cancel {
            data = if o.side == BID {
                data.deal(claimable, back)
            } else {
                data.deal(back, claimable)
            };
        }
        let level = Address::level(o.market, o.side, o.price.rank());
        let paid = Address::paid(o.market);
        if cancel {
            self.send(offered, level, owner.clone(), back, data.clone())?;
            self.send(
                proceeds,
                paid.clone(),
                owner.clone(),
                claimable,
                data.clone(),
            )?;
            if f.has(Fault::CancelPaysTwice) {
                self.send(proceeds, paid, owner, claimable, data)?;
            }
        } else {
            self.send(proceeds, paid, owner.clone(), claimable, data.clone())?;
            self.send(offered, level, owner, back, data)?;
        }
        // The generation's due falls by what was paid.
        let mut from = (key, o.g);
        if f.has(Fault::ClaimFromOtherDue) {
            // PLANTED: another generation of the market, paid in the same token, covers it.
            let other = self
                .m
                .levels
                .iter()
                .filter(|(k, _)| k.0 == key.0 && k.1 == key.1)
                .flat_map(|(k, l)| l.gens.iter().map(move |(g, gen)| ((*k, *g), gen.due)))
                .find(|(at, due)| *at != from && *due >= claimable);
            if let Some((at, _)) = other {
                from = at;
            }
        }
        if !f.has(Fault::DueNotReduced) {
            let gen = self.gen(from.0, from.1);
            gen.due = if f.has(Fault::DueCheckRemoved) {
                gen.due.saturating_sub(claimable)
            } else {
                gen.due.checked_sub(claimable).ok_or("fault: due")?
            };
        }
        self.mk(o.market).unclaimed[un] -= claimable;
        if goes {
            let gen = self.gen(key, o.g);
            if !f.has(Fault::CancelKeepsR) {
                gen.r -= back;
            }
            if gen.open {
                gen.s -= o.s;
            }
            gen.n -= 1;
            // List 12: the last order of an OPEN generation went: it is swept and removed.
            let emptied = gen.open && gen.n == 0 && !f.has(Fault::OpenDustKept);
            let leftover = gen.open && gen.s == 0 && gen.r > 0;
            let stays_closed = !gen.open && gen.n > 0;
            let mut last = o.clone();
            paid_up(&mut last, stands_at, f);
            self.m.orders.remove(&id);
            self.gone.push((id, last));
            if stays_closed {
                self.left_closed.push((key, o.g));
            }
            if emptied {
                self.sweep(key, o.g)?;
            } else if leftover {
                // TS 7 (before list 12): an open generation left with no share and something in R is closed.
                self.close(key, o.g)?;
            } else {
                self.sweep(key, o.g)?;
            }
        } else {
            let row = self.m.orders.get_mut(&id).unwrap();
            paid_up(row, stands_at, f);
            // PLANTED (CaRemainderTwice): what a claim pays of an earlier remainder stays
            // written on the row.
            let unpaid = match f.has(Fault::CaRemainderTwice) {
                true => unpaid.max(o.unpaid),
                false => unpaid,
            };
            if row.unpaid != unpaid {
                row.unpaid = unpaid;
                // PLANTED (CaUnpaidUnsaid): event 18 is not sent.
                if !f.has(Fault::CaUnpaidUnsaid) {
                    self.x2.covers.push(crate::cover::CoverEvent::OrderUnpaid {
                        account: o.owner.clone(),
                        order: id,
                        market: o.market,
                        unpaid,
                    });
                }
            }
        }
        Ok(true)
    }

    fn owned(&self, id: u64, any: bool) -> R<()> {
        match self.m.orders.get(&id) {
            None => no("no order"),
            Some(o) if o.owner != self.sender && !any => no("not owner"),
            _ => Ok(()),
        }
    }

    // Rule 7.
    fn cancel(&mut self, id: u64) -> R<()> {
        self.owned(id, self.f().has(Fault::CancelAnyOwner))?;
        let margin = self.margin_order(id, Fault::CaCancelUnhanded)?;
        self.settle(id, true)?;
        self.margin_settled(margin)
    }

    // Rule 7b.
    //
    // THE BOUND ON WHAT IT READS (run 5, the coordinator's decision of 19 Dec): it examines
    // the first `CANCEL_ALL_EXAMINED` (64) of the sender's orders of the market, in the
    // order of their ids, and reads one row more to say whether an order lies beyond them.
    // (In a service: the index (owner, market, order id); at most 64 rows and one.) Of those
    // it cancels what may leave, in that order, until `CANCEL_ALL_MAX` (32) are cancelled.
    // `more`: an order of the sender's in the market lies beyond the last one it judged
    // (past the 64, or past the one at which the 32 were reached).
    // STAGE 1: every order may leave, so it judges the first 32 and no further: `cancelled`
    // is what it was before the answer had two parts, and `more` says a 33rd was there.
    fn cancel_all(&mut self, mk: u32) -> R<CancelAllResult> {
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        let most = CANCEL_ALL_MAX + self.f().has(Fault::CancelAllBoundOff) as usize;
        let mut ids: Vec<u64> = self
            .m
            .orders
            .iter()
            .filter(|(_, o)| o.market == mk && o.owner == self.sender)
            .map(|(id, _)| *id)
            .take(CANCEL_ALL_EXAMINED + 1)
            .collect();
        // The one row more.
        let beyond = ids.len() > CANCEL_ALL_EXAMINED;
        ids.truncate(CANCEL_ALL_EXAMINED);
        let mut done = 0usize;
        // An examined order the limit left unjudged.
        let mut left = false;
        let mut margin = None;
        for id in ids {
            if done >= most {
                left = true;
                break;
            }
            margin = margin.or(self.margin_order(id, Fault::CaCancelAllUnhanded)?);
            self.settle(id, true)?;
            done += 1;
        }
        self.margin_settled(margin)?;
        let more = beyond || left;
        if done == 0 && !more {
            return no("nothing done");
        }
        Ok(CancelAllResult {
            cancelled: done as u32,
            more,
        })
    }

    // Rule 8.
    fn claim(&mut self, id: u64) -> R<()> {
        self.owned(id, false)?;
        let margin = self.margin_order(id, Fault::CaClaimUnhanded)?;
        if !self.settle(id, false)? {
            // TS A6: it would pay nothing and remove nothing.
            return no("nothing done");
        }
        self.margin_settled(margin)
    }

    // Rule 4.
    fn enter(&mut self, mk: u32, base: u64, quote: u64, at_least: u64) -> R<EnterResult> {
        let f = self.f();
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if base == 0 && quote == 0 {
            return no("zero amount");
        }
        let before = self.m.markets[&mk].clone();
        let ppm = before.fee_ppm;
        if self.spot(before.base) < base || self.spot(before.quote) < quote {
            return no("insufficient funds");
        }
        let (mut a, mut b) = (base, quote);
        let mut out = EnterResult::default();
        // What the levels' rows deliver into the pool, and what PAID gets.
        let mut fills: Vec<(u8, Price, u64)> = vec![];
        let mut last_level: Option<Price> = None;
        let mut to_paid = 0u64;
        let mut delivered = Pair::default();
        let mut pool_base = 0u64;
        // Margin, part 2: the interest charged so far is the pool's, outside
        // the curve; a share's worth counts it as it counts the fee pot, and
        // the entrant pays for its part of it into the pot.
        // PLANTED (MgEarnedNotCounted): left out.
        let earned = if f.has(Fault::MgEarnedNotCounted) {
            (0, 0)
        } else {
            let book = &self.m.s2.margin;
            (book.earned(mk, before.base), book.earned(mk, before.quote))
        };
        let rows = |m: &Market| {
            let (rx, ry) = m.totals();
            (rx + earned.0 as u128, ry + earned.1 as u128)
        };
        let (rx0, ry0) = rows(&before);
        let excess = w(a).mul(w(ry0)).cmp(&w(b).mul(w(rx0)));
        let max = self.m.max_levels;
        let mut used = 0;
        // Margin, part 3: the no chase bands of the conversion, laid out once for the token
        // it hands the pool (at its first pool leg of that token).
        let mut chases: [Option<Option<crate::clock::Schedule>>; 2] = [None, None];
        while used < max && excess.is_ne() {
            let sell = excess.is_gt();
            let m = self.m.markets[&mk].clone();
            let (rx, ry) = rows(&m);
            // 9b (stage 2): the band bounds the conversion's pool legs.
            let band = self.band2(mk, m.x, m.y);
            let was = (m.x, m.y);
            let (have, want) = (w(a).mul(w(ry)), w(b).mul(w(rx)));
            if (sell && have <= want) || (!sell && have >= want) {
                break;
            }
            let book = if sell { BID } else { ASK };
            let level = if f.has(Fault::EnterIgnoresLevels) {
                None
            } else {
                self.m.best(mk, book)
            };
            if let (true, Some((key, g))) = (sell, level) {
                if !can_buy(self.m.levels[&key].gens[&g].r, Price::from_rank(key.2)) {
                    self.close(key, g)?;
                    used += 1;
                    continue;
                }
            }
            let mut made = false;
            // Stage 2, the surcharge's bands: the conversion's pool leg pays the rate of the
            // band the pool stands in and ends at that band's end (`edge`); the round after
            // it goes on in the next band.
            let chase = match &chases[sell as usize] {
                Some(chase) => chase.clone(),
                None => {
                    let chase = self.chase2(mk, sell, ppm);
                    chases[sell as usize] = Some(chase.clone());
                    chase
                }
            };
            let (rate, end) =
                self.schedule2(mk, sell, ppm, &chase)
                    .at(if sell { m.x } else { m.y });
            // The hand-over knows the fee, as a take's does.
            // PLANTED (EnterHandOverByPrice): as if the pool leg paid the market's fee.
            let over = if f.has(Fault::EnterHandOverByPrice) {
                ppm as u64
            } else {
                rate
            };
            let bounds: Vec<Bound> = level
                .iter()
                .map(|(k, _)| Bound::PriceAt(Price::from_rank(k.2), ppm, over))
                .collect();
            let fee_at = |d: u64| fee(d, rate as u32, f);
            let own = |fe: u64| {
                if rate <= ppm as u64 {
                    fe
                } else {
                    (fe as u128 * ppm as u128 / rate as u128) as u64
                }
            };
            let mut edge = false;
            // The pool leg, and whether the proportion is what bound it.
            let stop;
            if sell {
                let more = |dx: u64, dy: u64| {
                    let s = dx as u128 + fee_at(dx) as u128;
                    s <= a as u128
                        && w(a as u128 - s).mul(w(ry - dy as u128))
                            >= w(b as u128 + dy as u128).mul(w(rx + s))
                };
                let all = sell_pool_leg(m.x, m.y, m.k, a, &bounds, f, |dx, dy| {
                    more(dx, dy) && band.sell(m.x, m.y, dx, dy)
                });
                let dx = match end.filter(|e| m.x as u128 + all as u128 > *e as u128) {
                    Some(e) => {
                        edge = true;
                        e - m.x
                    }
                    None => all,
                };
                let dy = sell_proceeds(m.x, m.y, m.k, dx, f);
                stop = !edge
                    && (dx >= u64::MAX - m.x
                        || !more(dx + 1, sell_proceeds(m.x, m.y, m.k, dx + 1, f)));
                edge &= dy > 0;
                if dx > 0 && dy > 0 {
                    let fe = fee_at(dx);
                    a -= dx + fe;
                    b = add(b, dy)?;
                    let m = self.mk(mk);
                    m.x = add(m.x, dx)?;
                    m.y -= dy;
                    m.fx = add(m.fx, own(fe))?;
                    m.sx = add(m.sx, fe - own(fe))?;
                    out.sold.base += dx;
                    out.bought.quote += dy;
                    out.fee += fe;
                    pool_base += dx;
                    last_level = None;
                    made = true;
                    self.leg2(mk, !sell, was.0, was.1);
                }
            } else {
                let more = |dx: u64, dy: u128| {
                    let s = dy + fee_at(dy.min(u64::MAX as u128) as u64) as u128;
                    s <= b as u128
                        && w(b as u128 - s).mul(w(rx - dx as u128))
                            >= w(a as u128 + dx as u128).mul(w(ry + s))
                };
                let all = buy_pool_leg(m.x, m.y, m.k, u64::MAX, &bounds, f, |dx, dy| {
                    more(dx, dy) && band.buy(m.y, dy)
                });
                let cost = buy_cost(m.x, m.y, m.k, all, f);
                // A leg that would pass the band's end stops there, the quote reserve exactly
                // at it, as a take's does.
                let (dx, dy) = match end.filter(|e| all > 0 && cost > (*e - m.y) as u128) {
                    Some(e) => {
                        edge = true;
                        let dx = buy_pool_leg(m.x, m.y, m.k, all, &bounds, f, |_, dy| {
                            m.y as u128 + dy <= e as u128
                        });
                        (dx, (e - m.y) as u128)
                    }
                    None => (all, cost),
                };
                stop =
                    !edge && (dx + 1 >= m.x || !more(dx + 1, buy_cost(m.x, m.y, m.k, dx + 1, f)));
                if dx > 0 || edge {
                    let dy = narrow(dy)?;
                    let fe = fee_at(dy);
                    b -= dy + fe;
                    a = add(a, dx)?;
                    let m = self.mk(mk);
                    m.x -= dx;
                    m.y = add(m.y, dy)?;
                    m.fy = add(m.fy, own(fe))?;
                    m.sy = add(m.sy, fe - own(fe))?;
                    out.sold.quote += dy;
                    out.bought.base += dx;
                    out.fee += fe;
                    pool_base += dx;
                    last_level = None;
                    made = true;
                    self.leg2(mk, !sell, was.0, was.1);
                }
            }
            if edge {
                continue;
            }
            if stop {
                break;
            }
            let Some((key, g)) = level else {
                if made {
                    continue;
                }
                break;
            };
            // The level leg, as far as the proportion lets it go.
            let p = Price::from_rank(key.2);
            let gen = self.m.levels[&key].gens[&g].clone();
            let m = self.m.markets[&mk].clone();
            let (rx, ry) = rows(&m);
            let (d, gives, delivers, cap) = if sell {
                // The bid taken whole is paid the base its whole quote buys
                // (point 6, (a): [`bid_leg`]), here as in a take.
                let cap = all_base(gen.r, p).unwrap_or(u64::MAX);
                let d = largest(cap.min(a), |d| {
                    let fe = fee(d, ppm, f) as u128;
                    let s = d as u128 + fe;
                    let q = bid_leg(gen.r, p, d).1 as u128;
                    s <= a as u128
                        && w(a as u128 - s).mul(w(ry)) >= w(b as u128 + q).mul(w(rx + fe))
                });
                (d, d, bid_leg(gen.r, p, d).1, cap)
            } else {
                let d = largest(gen.r, |d| {
                    let Some(q) = quote_ceil(d, p) else {
                        return false;
                    };
                    let fe = fee(q, ppm, f) as u128;
                    let s = q as u128 + fe;
                    s <= b as u128
                        && w(b as u128 - s).mul(w(rx)) >= w(a as u128 + d as u128).mul(w(ry + fe))
                });
                (d, quote_ceil(d, p).ok_or("overflow")?, d, gen.r)
            };
            if d == 0 || delivers == 0 {
                // Nothing fits, or it would pay nothing (H2).
                break;
            }
            let fe = fee(gives, ppm, f);
            let grown = gen
                .acc
                .checked_add(acc_step(gives, gen.s))
                .ok_or("overflow")?;
            {
                let due = add(gen.due, gives)?;
                let gen = self.gen(key, g);
                gen.r -= delivers;
                gen.acc = grown;
                gen.due = due;
            }
            let m = self.mk(mk);
            if sell {
                a -= gives + fe;
                b = add(b, delivers)?;
                m.fx = add(m.fx, fe)?;
                m.unclaimed[0] = add(m.unclaimed[0], gives)?;
                out.sold.base += gives;
                out.bought.quote += delivers;
                delivered.quote = add(delivered.quote, delivers)?;
            } else {
                b -= gives + fe;
                a = add(a, delivers)?;
                m.fy = add(m.fy, fe)?;
                m.unclaimed[1] = add(m.unclaimed[1], gives)?;
                out.sold.quote += gives;
                out.bought.base += delivers;
                delivered.base = add(delivered.base, delivers)?;
            }
            out.fee += fe;
            out.levels += 1;
            used += 1;
            to_paid = add(to_paid, gives)?;
            fills.push((book, p, delivers));
            last_level = Some(p);
            let r = self.m.levels[&key].gens[&g].r;
            if (!sell && r == 0) || (sell && !can_buy(r, p)) {
                self.close(key, g)?;
            }
            if d < cap {
                break;
            }
        }
        // Rule 4 (list 8): a conversion that traded is on the tape.
        let (cb, cq) = (
            out.sold.base + out.bought.base,
            out.sold.quote + out.bought.quote,
        );
        let mut t = None;
        if cb > 0 && !f.has(Fault::EnterNoTraded) {
            let side = if out.bought.base > 0 { BUY } else { SELL };
            let px = self.print(mk, last_level, cb, cq);
            // An entry that converted is a trade: its transfers name it (list (17)).
            t = (!f.has(Fault::TradeNotNamed)).then(|| self.seq());
            self.traded = Some(Event::Traded {
                market: mk,
                side,
                base: cb,
                quote: cq,
                fee: out.fee,
                pool_base,
                levels: out.levels,
                px,
                time: self.time,
                seq: self.seq(),
            });
        }
        // Minting: the most shares the holding pays for, pot included.
        let m = self.m.markets[&mk].clone();
        let (fx, fy) = if f.has(Fault::MintBeforeFee) {
            (before.fx, before.fy)
        } else {
            (m.fx, m.fy)
        };
        let part = |v: u64, sh: u64| {
            if f.has(Fault::EnterRoundsDown) {
                mul_div_floor(v, sh, m.t)
            } else {
                mul_div_ceil(v, sh, m.t)
            }
        };
        let fits = |sh: u64| {
            // The fee pot, the surcharge pot and the interest charged so far: each once.
            part(m.x, sh) + part(fx, sh) + part(m.sx, sh) + part(earned.0, sh) <= a as u128
                && part(m.y, sh) + part(fy, sh) + part(m.sy, sh) + part(earned.1, sh) <= b as u128
        };
        let sh = largest(u64::MAX - m.t, fits);
        if sh == 0 || (sh < at_least && !f.has(Fault::EnterAtLeastIgnored)) {
            return no("too few shares");
        }
        let (px, pfx, py, pfy) = (
            part(m.x, sh) as u64,
            (part(fx, sh) + part(earned.0, sh)) as u64,
            part(m.y, sh) as u64,
            (part(fy, sh) + part(earned.1, sh)) as u64,
        );
        // The surcharge pot is paid for as the fee pot is (stage 2, shape G).
        let (psx, psy) = (part(m.sx, sh) as u64, part(m.sy, sh) as u64);
        out.shares = sh;
        out.paid_in = Pair {
            base: px + pfx + psx,
            quote: py + pfy + psy,
        };
        out.returned = Pair {
            base: a - out.paid_in.base,
            quote: b - out.paid_in.quote,
        };
        {
            let m = self.mk(mk);
            m.x = add(m.x, px)?;
            m.fx = add(m.fx, pfx)?;
            m.y = add(m.y, py)?;
            m.fy = add(m.fy, pfy)?;
            m.sx = add(m.sx, psx)?;
            m.sy = add(m.sy, psy)?;
            m.t += sh;
            if !f.has(Fault::ProductNotSetAtEntry) {
                // The kept product is set again from the reserves as they
                // stand now (point 6, 2).
                m.k = m.x as u128 * m.y as u128;
            }
        }
        // Transfers: the levels' deliveries; the payment for them; the net
        // of each token between the entrant and the pool; the shares.
        let after = self.m.markets[&mk].clone();
        let data = Data::new("enter", mk)
            .deal(out.paid_in.base, out.paid_in.quote)
            .fee(out.fee)
            .trade(t);
        let me = Address::spot(&self.sender);
        let sell = excess.is_gt();
        for (book, p, amount) in &fills {
            let token = if *book == BID { m.quote } else { m.base };
            self.send(
                token,
                Address::level(mk, *book, p.rank()),
                Address::pool(mk),
                *amount,
                data.clone(),
            )?;
        }
        self.send(
            if sell { m.base } else { m.quote },
            me.clone(),
            Address::paid(mk),
            to_paid,
            data.clone(),
        )?;
        let nets = [
            (
                m.base,
                after.x as i128 + after.fx as i128 + after.sx as i128
                    - before.x as i128
                    - before.fx as i128
                    - before.sx as i128
                    - delivered.base as i128,
            ),
            (
                m.quote,
                after.y as i128 + after.fy as i128 + after.sy as i128
                    - before.y as i128
                    - before.fy as i128
                    - before.sy as i128
                    - delivered.quote as i128,
            ),
        ];
        for (token, net) in nets {
            if net > 0 {
                self.send(
                    token,
                    me.clone(),
                    Address::pool(mk),
                    net as u64,
                    data.clone(),
                )?;
            } else {
                self.send(
                    token,
                    Address::pool(mk),
                    me.clone(),
                    (-net) as u64,
                    data.clone(),
                )?;
            }
        }
        self.m.ledger.mint(m.share_token, sh);
        self.send(m.share_token, Address::issuer(), me, sh, data)?;
        Ok(out)
    }

    // Rule 4c (this tree's number, as 4b is): rule 4's entry of `amount` of
    // one token and of rule 4b's figure for it of the other. It takes the
    // proportion itself, sells nothing and makes no leg.
    fn enter_in_proportion(
        &mut self,
        mk: u32,
        token: u32,
        amount: u64,
        at_most: u64,
    ) -> R<EnterResult> {
        let f = self.f();
        // PLANTED: the figure's two faults, in this action's call only.
        let mut read = f;
        if f.has(Fault::EnterProportionRoundsDown) {
            read = read.with(Fault::ProportionRoundsDown);
        }
        if f.has(Fault::EnterProportionSidesSwapped) {
            read = read.with(Fault::ProportionSidesSwapped);
        }
        // 1 to 3. Rule 4b's refusals that read no figure, in their order (`no
        // market`, `not this market's token`, `zero amount`): before anything
        // of stage 2.
        // PLANTED (EnterClockBeforeChecks): after the clock step.
        if !f.has(Fault::EnterClockBeforeChecks) {
            match self.m.proportion(read, mk, token, amount) {
                Err(text) if text != "overflow" => return Err(text),
                _ => {}
            }
        }
        // STAGE 2: the action's clock step FIRST (its slice of the exit queue
        // moves the pool), then the figure, `overflow` and `too much`, read
        // from the pool the clock step left: the state the entry is made in.
        // PLANTED (EnterFigureStale): the figure is read before it.
        let stale = f
            .has(Fault::EnterFigureStale)
            .then(|| self.m.proportion(read, mk, token, amount));
        self.enter_first2(mk)?;
        // 4, 5. Rule 4b's figure, by its own function.
        let other = match stale {
            Some(figure) => figure?,
            None => self.m.proportion(read, mk, token, amount)?,
        };
        // 5. Not more of the other token than the sender allows.
        if other > at_most && !f.has(Fault::EnterProportionAtMostIgnored) {
            return no("too much");
        }
        // PLANTED: the bound itself is entered with.
        let sells = f.has(Fault::EnterProportionSells);
        let other = if sells || f.has(Fault::EnterProportionTakesAtMost) {
            at_most
        } else {
            other
        };
        // 6, 7. Rule 4's entry of exactly the two, each on its own side.
        let from_base =
            (token == self.m.markets[&mk].base) != f.has(Fault::EnterProportionOrderSwapped);
        let (base, quote) = if from_base {
            (amount, other)
        } else {
            (other, amount)
        };
        let out = self.enter_alone(mk, base, quote)?;
        // THE RULE'S OWN PROMISE: no leg. Rule 4b's figure leaves rule 4 no
        // leg that fits; if rule 4 made one all the same, the action fails.
        // It never sells silently.
        let (mut out, leg) = out;
        if leg && !sells && !f.has(Fault::EnterProportionLegNotRefused) {
            return no("fault: leg");
        }
        // Nothing was taken beyond `paid_in`, so nothing is returned.
        if !f.has(Fault::EnterProportionReturnedKept) {
            out.returned = Pair::default();
        }
        Ok(out)
    }

    /// Rule 4's entry of exactly `base` and `quote` as rule 4c makes it.
    /// Answers the result and whether the entry made a leg.
    pub(crate) fn enter_alone(&mut self, mk: u32, base: u64, quote: u64) -> R<(EnterResult, bool)> {
        let tape = self.traded.clone();
        let out = self.enter(mk, base, quote, 0)?;
        let leg = out.sold != Pair::default()
            || out.bought != Pair::default()
            || out.fee != 0
            || out.levels != 0
            || self.traded != tape;
        Ok((out, leg))
    }

    /// THE STEP CHECK'S REPLAY of rule 4c (`check::entered_in_proportion`),
    /// by the rules with no fault planted: the action's clock step (stage 2),
    /// and then, where `amounts` are given, rule 4's entry of exactly the two
    /// with 4n after it. The check decides the amounts itself, from the state
    /// the first half leaves.
    pub(crate) fn replay_entry(
        &mut self,
        action: &Action,
        mk: u32,
        amounts: Option<(u64, u64)>,
    ) -> R<Answer> {
        self.enter_first2(mk)?;
        let Some((base, quote)) = amounts else {
            return Ok(Answer::None);
        };
        // (Margin, part 3: the covers the action itself makes before its effect.)
        if self.m.s2.is_open(crate::margin::BIT) && self.m.s2.markets.contains_key(&mk) {
            self.covers_first(mk, crate::cover::ACTION, &|run: &mut Run| {
                run.act_plain(action)
            })?;
        }
        let answer = Answer::Enter(self.enter_alone(mk, base, quote)?.0);
        self.after2(action, &answer)?;
        Ok(answer)
    }

    // Rule 5.
    fn exit(&mut self, mk: u32, shares: u64, at_least: Pair) -> R<()> {
        let f = self.f();
        let Some(m) = self.m.markets.get(&mk).cloned() else {
            return no("no market");
        };
        if shares == 0 || self.spot(m.share_token) < shares {
            return no("insufficient shares");
        }
        let part = |v: u64| {
            if f.has(Fault::ExitRoundsUp) {
                mul_div_ceil(v, shares, m.t).min(v as u128) as u64
            } else {
                mul_div_floor(v, shares, m.t) as u64
            }
        };
        let (ox, oy) = (part(m.x), part(m.y));
        let (ofx, ofy) = if f.has(Fault::PotLeftOut) {
            (0, 0)
        } else {
            (part(m.fx), part(m.fy))
        };
        if (m.x - ox < MIN_RESERVE || m.y - oy < MIN_RESERVE) && !f.has(Fault::ExitMinIgnored) {
            return no("pool too small");
        }
        // The surcharge pot's part, as the fee pot's (stage 2, shape G).
        // PLANTED (SurchargePotLeftOut): a leaver gets nothing of it.
        let (osx, osy) = if f.has(Fault::PotLeftOut) || f.has(Fault::SurchargePotLeftOut) {
            (0, 0)
        } else {
            (part(m.sx), part(m.sy))
        };
        let (gx, gy) = (add(add(ox, ofx)?, osx)?, add(add(oy, ofy)?, osy)?);
        if gx < at_least.base || gy < at_least.quote {
            return no("too little");
        }
        {
            let m = self.mk(mk);
            m.x -= ox;
            m.y -= oy;
            m.fx -= ofx;
            m.fy -= ofy;
            m.sx -= osx;
            m.sy -= osy;
            m.t -= shares;
            if !f.has(Fault::ProductNotSetAtExit) {
                m.k = m.x as u128 * m.y as u128;
            }
        }
        let data = Data::new("exit", mk).deal(gx, gy);
        let me = Address::spot(&self.sender);
        self.send(
            m.share_token,
            me.clone(),
            Address::issuer(),
            shares,
            data.clone(),
        )?;
        if !f.has(Fault::BurnSkipped) {
            self.m.ledger.burn(m.share_token, shares)?;
        }
        self.send(m.base, Address::pool(mk), me.clone(), gx, data.clone())?;
        self.send(m.quote, Address::pool(mk), me, gy, data)
    }

    /// The UI events of the action, from what changed (actions.md section 5;
    /// TS A10). In a fixed order: the standard compares them as a set.
    fn events(&self, before: &Model) -> Vec<Event> {
        let mut out = vec![];
        out.extend(self.created.clone());
        for (id, m) in &self.m.markets {
            if before
                .markets
                .get(id)
                .is_none_or(|b| (b.x, b.y, b.t, b.fx, b.fy) != (m.x, m.y, m.t, m.fx, m.fy))
            {
                let time = if self.f().has(Fault::PoolEventNoTime) {
                    0
                } else {
                    self.time
                };
                out.push(Event::PoolChanged {
                    market: *id,
                    x: m.x,
                    y: m.y,
                    t: m.t,
                    fx: m.fx,
                    fy: m.fy,
                    time,
                });
            }
        }
        let level = |key: &LevelKey, g: u32, gen: &Gen, open: bool| {
            let p = Price::from_rank(key.2);
            let (r, s) = if open || self.m.faults.has(Fault::ClosedEventNotFrozen) {
                (gen.r, gen.s)
            } else {
                (gen.final_r, gen.final_s)
            };
            // (`due` and `n` are never frozen: the generation's own, as the
            // action left them. Nothing moves either after a generation
            // is closed within the same action.)
            Event::LevelChanged {
                market: key.0,
                side: key.1,
                m: p.m,
                x: p.x,
                generation: g,
                r,
                s,
                acc: gen.acc,
                open,
                due: gen.due,
                n: gen.n,
            }
        };
        // One per generation, in the order first touched (R-B). A generation
        // closed in the action says its last figures; a closed one an order
        // left says them again (they are frozen: live.md section 3 holds).
        let quiet = self.m.faults.has(Fault::ClosedLevelEventMissing);
        for (key, g) in &self.touched {
            if let Some((_, _, acc)) = self.emptied.iter().find(|(k, e, _)| k == key && e == g) {
                // E5 (lists 12, 13): a swept generation is gone; one event says so.
                let p = Price::from_rank(key.2);
                out.push(Event::LevelChanged {
                    market: key.0,
                    side: key.1,
                    m: p.m,
                    x: p.x,
                    generation: *g,
                    r: 0,
                    s: 0,
                    acc: *acc,
                    open: false,
                    due: 0,
                    n: 0,
                });
                continue;
            }
            if let Some((_, _, last)) = self.closed.iter().find(|(k, c, _)| k == key && c == g) {
                if !quiet {
                    out.push(level(key, *g, last, false));
                }
                continue;
            }
            let Some(gen) = self.m.levels.get(key).and_then(|l| l.gens.get(g)) else {
                continue;
            };
            if gen.open {
                // R-B, with `due` and `n` (SHOWN = PAID): the event is sent
                // when any figure it says changed. A claim in an open
                // generation moves `due` alone, and says so.
                // PLANTED (LevelDueQuiet): only when R, S or acc changed.
                let was = before.levels.get(key).and_then(|b| b.gens.get(g));
                let quiet_due = self.m.faults.has(Fault::LevelDueQuiet);
                if was.is_none_or(|b| {
                    (b.r, b.s, b.acc) != (gen.r, gen.s, gen.acc)
                        || (!quiet_due && (b.due, b.n) != (gen.due, gen.n))
                }) {
                    out.push(level(key, *g, gen, true));
                }
            } else if self.left_closed.contains(&(*key, *g)) && !quiet {
                out.push(level(key, *g, gen, false));
            }
        }
        let order = |id: u64, o: &Order, open: bool| Event::OrderChanged {
            account: o.owner.clone(),
            order: id,
            market: o.market,
            side: o.side,
            m: o.price.m,
            x: o.price.x,
            generation: o.g,
            s: o.s,
            acc0: o.acc0,
            kind: o.kind,
            open,
        };
        for (id, o) in &self.m.orders {
            if before.orders.get(id) != Some(o) {
                out.push(order(*id, o, true));
            }
        }
        for (id, o) in &self.gone {
            out.push(order(*id, o, false));
        }
        if self.m.faults.has(Fault::EventsOutOfOrder) {
            // PLANTED: the trade first.
            let at = out
                .iter()
                .position(|e| matches!(e, Event::LevelChanged { .. } | Event::OrderChanged { .. }))
                .unwrap_or(out.len());
            out.splice(at..at, self.traded.clone());
        } else {
            out.extend(self.traded.clone());
        }
        out
    }
}
