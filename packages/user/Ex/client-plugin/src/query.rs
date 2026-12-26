//! The plugin's live schema (`ex_client_api::live`), answered from what the
//! plugin HOLDS ([`World`]) and from nothing else: a resolver never waits
//! and asks nobody. What a resolver needs and the plugin does not hold yet
//! it WANTS ([`Want`]): whoever runs the query has it held (a subscription,
//! or one read) and runs the query again. That is the navigation.

use crate::auto::{self, Expiry, StopRec};
use crate::history::{self, Lines, Reader};
use crate::picture::{Candle as PCandle, MarketP, Open, Picture, Point, Px as PPx, INTERVALS};
use crate::preview;
use ex_client_api::live::{self, *};
use ex_model::math::{ASK, BID};
use ex_model::Price as ModelPrice;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What the wallet says of a token (static but its name, which is as of the read).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenMeta {
    pub name: Option<String>,
    pub precision: u8,
    pub listable: bool,
}

/// Something a query selects that the plugin does not hold yet.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Want {
    /// The configuration and the first page of markets.
    Base,
    /// The page of markets after this id.
    MarketsAfter(u32),
    /// A market open: its pool, book and tape.
    Open(u32),
    /// The person's orders and balances.
    Mine,
    /// The person's exchange balances, from the wallet's live `heldBy`: of
    /// the tokens of the markets known (none), or of this token too.
    Held(Option<u32>),
    /// (market, interval, before): the newest candles, or a page of older ones.
    Candles(u32, u32, Option<u32>),
    Points(u32, u32, Option<u32>),
    /// (market, before): a page of older trades.
    Trades(u32, u64),
    /// The person's history: their own lines at the exchange, and of
    /// their transfers what is newer than the device holds.
    History,
    /// One page of history older than everything held (the `before` it follows).
    HistoryOlder(u64),
    /// A token's name and places, from the wallet.
    Token(u32),
    /// What is in the person's wallet of a token, from the wallet's live `userBalances`.
    Wallet(u32),
    /// The person's tokens as the wallet lists them (its own list), under the read grant.
    WalletList,
}

/// How far back a series (or the tape) was read: no older page exists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reached {
    pub candles: BTreeSet<(u32, u32)>,
    pub points: BTreeSet<(u32, u32)>,
    pub trades: BTreeSet<u32>,
}

/// THE PERSON'S EXCHANGE BALANCES, as the wallet's live `heldBy` says them
/// (`seam_held`): the one source of the figure. Nothing of `ex` says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// A view selected the balances since the person signed in: the query
    /// on the wallet is kept open from then on.
    pub wanted: bool,
    /// Tokens a view asked for by number: asked along with the markets'.
    pub extra: BTreeSet<u32>,
    /// The tokens the query that is open names; and whether one is open.
    pub asked: Vec<u32>,
    pub open: bool,
    /// By token: the row that exists (one kept at zero included), as last said.
    pub spot: BTreeMap<u32, u64>,
    /// By (market, token): the person's margin account of the market, the
    /// row that exists, as last said (in the same answer).
    pub margin: BTreeMap<(u32, u32), u64>,
    /// The tokens that answer was for (one of them that is not in `spot` has no row).
    pub answered: BTreeSet<u32>,
    /// The wallet has said the rows at least once.
    pub heard: bool,
    /// The block the answer that said them is stamped with: the block the
    /// wallet's tables were at when it gave that answer first. (NOT the
    /// block each row was read at: the wallet reads token after token and
    /// stamps when it is done, `World::one_block`.)
    pub block: u32,
    /// The query that is open has said nothing yet.
    pub fresh: bool,
    /// The query is open and the wallet says the node sends it its events.
    pub followed: bool,
    /// Why the rows could not be read, in the wallet's words.
    pub failed: Option<String>,
}

/// WHAT IS IN THE PERSON'S WALLET, as the wallet's live `userBalances` says
/// it (`seam_purse`): the one source of the figure "In wallet". No call
/// reads it: the wallet says it again whenever its own tables say another.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Purse {
    /// The tokens a view asked the figure of since the person signed in:
    /// the query on the wallet names them, and is kept open from then on.
    pub wanted: BTreeSet<u32>,
    /// The tokens the query that is open names; and whether one is open.
    pub asked: Vec<u32>,
    pub open: bool,
    /// By token: the figure as last said (a token that was asked and is no
    /// token's is not among them).
    pub own: BTreeMap<u32, u64>,
    /// The tokens that answer was for.
    pub answered: BTreeSet<u32>,
    /// Whether the person lets this app read their balances, as the wallet
    /// last said; none: it has not said.
    pub granted: Option<bool>,
    /// The query that is open has said nothing yet.
    pub fresh: bool,
    /// The query is open and the wallet says the node sends it its events.
    pub followed: bool,
    /// Why the figures could not be read, in the wallet's words.
    pub failed: Option<String>,
}

impl Purse {
    /// The wallet has said of `token` what it has to say: its figure, or
    /// that this app may not read (it says again, by itself, when it may).
    pub fn said(&self, token: u32) -> bool {
        self.granted == Some(false) || self.answered.contains(&token)
    }

    /// What is in the wallet of `token`. None: this app may not read it
    /// (nothing is held then), it is not said yet, or the number is no
    /// token's.
    pub fn figure(&self, token: u32) -> Option<u64> {
        self.own.get(&token).copied()
    }
}

/// Everything a query is answered from.
#[derive(Debug, Clone, Default)]
pub struct World {
    pub picture: Picture,
    /// How many times an answer made an open market (`lib.rs::opened`).
    pub opened: u64,
    pub tokens: BTreeMap<u32, TokenMeta>,
    pub purse: Purse,
    /// THE WALLET'S OWN LIST of the person's tokens (the lines of its
    /// balance table, as far as it lists them), as last said: WHICH tokens,
    /// not how much of each (that is the purse's). Outer none: no view
    /// asked for it yet. Inner none: this app may not read it. Nothing of
    /// the exchange says which tokens a person has.
    pub listed: Option<Option<Vec<u32>>>,
    pub expiries: BTreeMap<u64, Expiry>,
    /// Orders whose permitted cancel the host did not send when the plugin
    /// asked of its own accord (nobody's call to send it in): it is sent
    /// in a view's call (`tick`), and not asked for again before.
    pub unsent: BTreeSet<u64>,
    pub stops: Vec<StopRec>,
    /// This device's name for itself.
    pub device: String,
    /// The person's deposits and withdrawals, from their transfers.
    pub history: Reader,
    /// The person's trades and payouts, from the exchange's own lines.
    pub lines: Lines,
    pub reached: Reached,
    /// What could not be held, and why: the field that wants it fails with these words.
    pub failed: BTreeMap<Want, String>,
    /// Intents sent whose transaction the chain has not yet said.
    pub pending: u32,
    /// Whose world this is: the account's NUMBER; 0: nobody's.
    pub user: u64,
    pub held: Held,
    /// The cursor of a further page of the person's orders, to be read.
    pub orders_after: Option<String>,
    /// Armed stops of this device whose price the pool has reached, as the
    /// one look found them (`lib.rs::look`, `auto::reached_armed`): the
    /// host is asked for the person's switch, and each fires or stays as it
    /// is (`lib.rs::send_reached`, `auto::fire`).
    pub triggered: Vec<String>,
    /// THE PERSON'S SWITCH "Background transactions" for this app on this
    /// device, AS THE HOST LAST SAID IT (`host::background()`). False until
    /// the host was asked. What is said of an order's time and of a stop
    /// goes by it; what is SENT by itself goes by the host's answer at that
    /// moment, which is kept here.
    pub background: bool,
    /// Expirations written before their order's transaction was sent.
    pub unbound: Vec<crate::auto::Unbound>,
    /// Expirations just bound to an order: (the record's key, the order).
    pub bound: Vec<(String, u64)>,
    /// The history's records were read from the device.
    pub history_ready: bool,
    /// THE HAND-OVERS FOR FORCED COVERS OF THE PERSON'S LOANS heard since
    /// the plugin started, oldest first: (market, what the person's own
    /// event 15 said), the newest [`HANDED_KEPT`]. In memory only: the
    /// exchange keeps no line of a cover in anybody's history, so a plugin
    /// that starts again has none of them.
    pub handed: Vec<(u32, crate::picture::Cover)>,
}

/// How many hand-overs for forced covers are kept for the history.
pub const HANDED_KEPT: usize = 100;

impl World {
    /// WHETHER WHAT THE EXCHANGE SAYS OF THE PERSON'S MARGIN ACCOUNT OF A
    /// MARKET (what is owed there: the picture, by the exchange's events)
    /// AND WHAT THE WALLET SAYS OF IT (its two rows, `heldBy`) ARE OF ONE
    /// BLOCK. An answer worked out of both is said only then
    /// (`Touched::apart`): right after a margin trade the picture has the
    /// loan a moment before the wallet has the rows, and the loan over
    /// the rows of the block before is the answer of no block.
    ///
    /// THE WALLET SAYS NOTHING FOR A BLOCK IN WHICH ITS ANSWER IS THE SAME
    /// (an answer is sent when its bytes are another), so its silence
    /// does not say how far it has read. THE EXCHANGE SAYS IT: its event
    /// 10, to the account alone, comes with every action of the
    /// exchange's that moved a row of the account or changed its loan
    /// (a move in or out, a margin order's fill, posting, cancel and
    /// claim, a forced cover) and carries the two rows after it
    /// (`picture::Mine::rows`). So:
    ///
    /// - THE WALLET'S ROWS ARE THE EXCHANGE'S LAST FIGURE: one block. The
    ///   event said rows the wallet has already (an action that moved
    ///   none; a wallet that read first): nothing is waited for. Else
    ///   that block is waited for, until the wallet says those rows: by
    ///   their VALUE, not by its stamp (below).
    /// - THEY DIFFER, the wallet's answer is stamped with a LATER block
    ///   than the exchange's last action there, and the picture has
    ///   heard that block: one block. A DEPOSIT FROM OUTSIDE: anybody
    ///   may add to a margin account's row with a plain transfer of the
    ///   token (the row's terms), of which the exchange says nothing,
    ///   ever; it is not waited for. (And the reverse order, the wallet
    ///   ahead: its rows wait for the picture to hear its block, whose
    ///   event 10 then says them.)
    /// - NO FIGURE YET (the part was read and no event 10 of the market
    ///   came since): once the picture has heard the wallet's block.
    ///
    /// A SOURCE THAT IS FOLLOWED NO MORE IS NOT WAITED FOR (the
    /// subscription ended, the wallet's query ended or failed or is not
    /// live): nothing more comes of it by itself, what is held is said,
    /// and the answer's `followed` says that it is not live.
    ///
    /// WHERE THIS IS NOT EXACT, and why (nothing here can know more):
    /// - THE WALLET'S STAMP IS NOT THE BLOCK ITS ROWS WERE READ AT
    ///   (`Held::block`). In the second case an answer whose reads began
    ///   before the exchange's action and ended a block or more after it
    ///   (rows of before it, or one row of before and one of after,
    ///   under a later number) is taken as later and SAID, until the
    ///   wallet's next answer puts it right. It takes an action applied
    ///   while the wallet is still reading for an earlier change. (An
    ///   answer stamped with the action's own block is not taken so.)
    /// - A DEPOSIT FROM OUTSIDE THAT THE WALLET READS TOGETHER WITH THE
    ///   EXCHANGE'S ACTION, under that action's block, is held until the
    ///   wallet next says anything: its rows are not the exchange's
    ///   figure and its stamp is not later.
    /// - THE READ OF THE PART says the loan and not the rows, and the
    ///   part is read anew each time the one subscription is opened (a
    ///   market opened here for the first time, a refresh, a sign-in):
    ///   a read that falls between an action's block and the wallet's
    ///   reading of it joins the two once.
    ///
    /// What would close all three is not this plugin's: the wallet
    /// saying the block its rows were read at (or how far it has read),
    /// and the service's read saying the rows as event 10 does.
    pub fn one_block(&self, market: u32, base: u32, quote: u32) -> bool {
        let row = |token: u32| self.held.margin.get(&(market, token)).copied().unwrap_or(0);
        self.rows_of_one_block(market, [row(base), row(quote)])
    }

    /// [`World::one_block`], of the two rows (base, quote) the wallet has
    /// said of the market's margin account.
    pub fn rows_of_one_block(&self, market: u32, wallets: [u64; 2]) -> bool {
        let Some(mine) = &self.picture.mine else {
            return true;
        };
        if !mine.followed || !self.held.followed {
            return true;
        }
        // A forced cover of the token owed there was heard of, and the read that says what
        // is owed now has not come: what is held of the loan is of an earlier block.
        if mine.stale.contains_key(&market) {
            return false;
        }
        let heard = mine.block >= self.held.block;
        match mine.rows.get(&market) {
            Some((_, said)) if *said == wallets => true,
            Some((at, _)) => self.held.block > *at && heard,
            None => heard,
        }
    }
}

/// What a query selected: the markets it has open, and the history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touched {
    pub markets: BTreeSet<u32>,
    pub history: bool,
    /// The wallet's list of the person's tokens.
    pub listed: bool,
    /// The markets of which a field worked something out of the person's
    /// margin account AND what they owe there while the two were not of
    /// one block ([`World::one_block`]): THE ANSWER IS NOT SAID. Nothing
    /// new is said of the query until they are (`lib.rs::evaluate`).
    pub apart: BTreeSet<u32>,
}

pub struct Root {
    /// The signed-in account's NUMBER; 0: nobody.
    pub user: u64,
    /// The device's clock, seconds.
    pub now: u32,
    pub world: Rc<RefCell<World>>,
    pub wants: RefCell<BTreeSet<Want>>,
    pub touched: RefCell<Touched>,
}

fn side_word(side: u8) -> String {
    if side == 0 { BUY } else { SELL }.to_string()
}

fn point(p: &Point) -> PoolPoint {
    PoolPoint {
        start: p.start,
        base: p.base,
        quote: p.quote,
        shares: p.shares,
        fee_base: p.fee_base,
        fee_quote: p.fee_quote,
        size_quote: (2 * p.quote as u128).to_string(),
        share_quote: Ratio {
            quote: p.quote,
            base: p.shares,
        },
        share_base: Ratio {
            quote: p.base,
            base: p.shares,
        },
    }
}

/// An order's kind as it was placed, in the read's word.
pub fn kind_word(kind: u8) -> &'static str {
    match kind {
        0 => "STANDARD",
        _ => "POST_ONLY",
    }
}

impl Root {
    pub fn new(user: u64, now: u32, world: Rc<RefCell<World>>) -> Root {
        Root {
            user,
            now,
            world,
            wants: RefCell::new(BTreeSet::new()),
            touched: RefCell::new(Touched::default()),
        }
    }

    fn want(&self, want: Want) -> Result<(), String> {
        if let Some(why) = self.world.borrow().failed.get(&want) {
            return Err(why.clone());
        }
        self.wants.borrow_mut().insert(want);
        Ok(())
    }

    fn signed_in(&self) -> Result<(), String> {
        match self.user == 0 {
            true => Err(live::NOT_SIGNED_IN.to_string()),
            false => Ok(()),
        }
    }

    fn token(&self, w: &World, id: u32) -> TokenInfo {
        match w.tokens.get(&id) {
            Some(meta) => TokenInfo {
                id,
                name: meta.name.clone(),
                precision: meta.precision as u32,
                listable: meta.listable,
            },
            None => {
                let _ = self.want(Want::Token(id));
                TokenInfo {
                    id,
                    ..TokenInfo::default()
                }
            }
        }
    }

    /// A printed price of market `m`, with its decimal text (the ONE place a
    /// printed price is made text: `preview::px_text`).
    fn px(&self, w: &World, m: &MarketP, p: PPx) -> Px {
        let places = w.tokens.get(&m.quote).map(|meta| meta.precision);
        if places.is_none() {
            let _ = self.want(Want::Token(m.quote));
        }
        Px {
            m: p.0,
            x: p.1 as i32,
            text: places
                .map(|qp| preview::px_text(p, m.bp, qp as u8))
                .unwrap_or_default(),
        }
    }

    fn candle(&self, w: &World, m: &MarketP, c: &PCandle) -> Candle {
        Candle {
            start: c.start,
            open: self.px(w, m, c.open),
            high: self.px(w, m, c.high),
            low: self.px(w, m, c.low),
            close: self.px(w, m, c.close),
            base: c.base,
            quote: c.quote,
        }
    }

    fn market_of(&self, w: &World, m: &MarketP, open: Option<&Open>) -> Market {
        let best = |side: u8, loaded: Option<ModelPrice>| {
            open.map_or(loaded, |o| o.best(side))
                .map(preview::live_price)
        };
        Market {
            id: m.id,
            base: self.token(w, m.base),
            quote: self.token(w, m.quote),
            fee_ppm: m.fee_ppm,
            share_token: m.share_token,
            side_pool_of: (m.side_pool_of != 0).then_some(m.side_pool_of),
            pool: Pool {
                base: m.x,
                quote: m.y,
                fee_base: m.fx,
                fee_quote: m.fy,
                shares: m.t,
            },
            best_bid: best(BID, m.best_bid),
            best_ask: best(ASK, m.best_ask),
            last: m.last.map(|p| self.px(w, m, p)),
            prev_close: m.prev_close.map(|p| self.px(w, m, p)),
            day: m.day.as_ref().map(|c| self.candle(w, m, c)),
            base_name: m.base_name.clone(),
            quote_name: m.quote_name.clone(),
        }
    }

    /// The open market `id`, held; or it is wanted and nothing is answered yet.
    fn open<T>(&self, id: u32, then: impl FnOnce(&World, &Open) -> T) -> Result<Option<T>, String> {
        self.touched.borrow_mut().markets.insert(id);
        let w = self.world.borrow();
        match w.picture.open.get(&id) {
            Some(open) => Ok(Some(then(&w, open))),
            // (There is no such market: nothing is answered, and nothing is asked for again.)
            None if w
                .failed
                .get(&Want::Open(id))
                .is_some_and(|why| why == "no market") =>
            {
                Ok(None)
            }
            None => {
                drop(w);
                self.want(Want::Open(id))?;
                Ok(None)
            }
        }
    }

    fn mine<T>(
        &self,
        then: impl FnOnce(&World, &crate::picture::Mine) -> T,
    ) -> Result<Option<T>, String> {
        self.signed_in()?;
        let w = self.world.borrow();
        match w.picture.mine.as_ref().filter(|m| m.user == self.user) {
            Some(mine) => Ok(Some(then(&w, mine))),
            None => {
                drop(w);
                self.want(Want::Mine)?;
                Ok(None)
            }
        }
    }

    /// The person's exchange balance of `token`, as the wallet said it (a
    /// token that was asked and has no row: 0). None: not said yet; it is
    /// wanted. It fails in the wallet's words if the wallet could not say.
    fn spot(&self, w: &World, token: u32) -> Result<Option<u64>, String> {
        if w.held.answered.contains(&token) {
            return Ok(Some(w.held.spot.get(&token).copied().unwrap_or(0)));
        }
        self.want(Want::Held(Some(token)))?;
        Ok(None)
    }

    /// The person's exchange balance of (base, quote) of an open market, as
    /// the wallet said both. None: nobody is signed in; or the wallet has
    /// not said both (they are wanted: nothing is answered before they are
    /// held). Whatever else of the person is pictured. IT FAILS IN THE
    /// WALLET'S WORDS WHERE THE WALLET COULD NOT SAY: what could not be
    /// read is not taken as nothing held, and not as nobody's.
    fn funds(&self, w: &World, open: &Open) -> Result<Option<(u64, u64)>, String> {
        if self.user == 0 {
            return Ok(None);
        }
        let (base, quote) = (
            self.spot(w, open.market.base)?,
            self.spot(w, open.market.quote)?,
        );
        Ok(base.zip(quote))
    }

    /// The person's own in an open market, for a dry run: their exchange
    /// balance, their margin account (both as the wallet said them, in one
    /// answer) and what they owe. None: their part is not pictured, or the
    /// wallet has not said both tokens (it is asked). It fails in the
    /// wallet's words where the wallet could not say them (`funds`).
    fn me_in(&self, w: &World, open: &Open) -> Result<Option<preview::Me>, String> {
        let Some(mine) = w
            .picture
            .mine
            .as_ref()
            .filter(|m| m.user == self.user && self.user != 0)
        else {
            return Ok(None);
        };
        let Some(spot) = self.funds(w, open)? else {
            return Ok(None);
        };
        let (id, base, quote) = (open.market.id, open.market.base, open.market.quote);
        // WHAT A FORCED COVER TOOK AND THE ACCOUNT HAS YET TO HAND OVER is in the wallet's row
        // still and is the person's no more: it leaves with their next action in the market
        // (or with anybody's that collects it), before anything else of that action.
        let behind = mine.behind.get(&id);
        let row = |token: u32| {
            let due = behind
                .filter(|b| b.cover.token != token)
                .map_or(0, |b| b.cover.sold);
            w.held
                .margin
                .get(&(id, token))
                .copied()
                .unwrap_or(0)
                .saturating_sub(due)
        };
        Ok(Some(preview::Me {
            spot: Some(spot),
            margin: (row(base), row(quote)),
            owes: mine.owes.get(&id).copied(),
            ratio: mine.ratio.get(&id).copied().unwrap_or_default(),
            keeps: behind.map(|b| b.keeps),
        }))
    }

    /// A field works something out of the person's margin account of an
    /// open market AND what they owe there: noted where the two are not
    /// of one block, and the answer is then not said (`Touched::apart`).
    fn joins(&self, w: &World, open: &Open) {
        let m = &open.market;
        if !w.one_block(m.id, m.base, m.quote) {
            self.touched.borrow_mut().apart.insert(m.id);
        }
    }

    /// The person's margin account of an open market (`positions`).
    fn position_of(&self, w: &World, open: &Open) -> Result<Option<Position>, String> {
        let Some(me) = self.me_in(w, open)? else {
            return Ok(None);
        };
        // (The row is one answer: what is held beside what is owed, and the collateral and the level of both.)
        self.joins(w, open);
        let id = open.market.id;
        let (rests, due) = w
            .picture
            .mine
            .as_ref()
            .map_or(((0, 0), (0, 0)), |mine| mine.margin_orders(id));
        let waits = w
            .picture
            .mine
            .as_ref()
            .map_or([(0, 0); 2], |mine| mine.margin_waits(id));
        Ok(Some(Position {
            market: id,
            held: Pair {
                base: me.margin.0,
                quote: me.margin.1,
            },
            in_orders: Pair {
                base: rests.0,
                quote: rests.1,
            },
            claimable: Pair {
                base: due.0,
                quote: due.1,
            },
            owes: preview::owes(open, &me, waits)?,
        }))
    }

    /// THE LINES OF THE FORCED COVERS of the person's loans: those their
    /// margin accounts have handed over for since the plugin started (the
    /// person's own event 15), and those not handed over for yet (the read
    /// of what they owe). Of the markets the picture knows the tokens of.
    fn covers(&self, w: &World) -> Vec<Entry> {
        let behind = w
            .picture
            .mine
            .iter()
            .filter(|mine| mine.user == self.user)
            .flat_map(|mine| mine.behind.iter().map(|(market, b)| (*market, b.cover)));
        let now = self.now;
        w.handed
            .iter()
            .copied()
            .chain(behind)
            .filter_map(|(market, cover)| {
                let m = w.picture.market(market)?;
                Some(history::cover_entry(market, m.base, m.quote, &cover, now))
            })
            .collect()
    }

    /// Whether this device has a live picture of `market`.
    fn live_market(w: &World, market: u32) -> bool {
        w.picture.open.get(&market).is_some_and(|o| o.followed)
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The markets by id, at most 100 a page; `after`: the id the page
    /// before ended with. The view may sort what it holds.
    fn markets(&self, first: Option<u32>, after: Option<String>) -> Result<Vec<Market>, String> {
        let after = match after {
            Some(text) => Some(
                text.parse::<u32>()
                    .map_err(|_| "not a cursor of this list".to_string())?,
            ),
            None => None,
        };
        let first = first.unwrap_or(100).min(100) as usize;
        let w = self.world.borrow();
        let Some(base) = &w.picture.base else {
            drop(w);
            self.want(Want::Base)?;
            return Ok(Vec::new());
        };
        let from = after.map_or(0, |id| id.saturating_add(1));
        let rows: Vec<Market> = base
            .markets
            .range(from..)
            .take(first)
            .map(|(id, m)| {
                self.market_of(
                    &w,
                    w.picture.market(*id).unwrap_or(m),
                    w.picture.open.get(id),
                )
            })
            .collect();
        if rows.len() < first && base.more {
            if let Some(last) = base.markets.keys().next_back().copied() {
                drop(w);
                self.want(Want::MarketsAfter(last))?;
            }
        }
        Ok(rows)
    }

    /// One market. Selecting it opens it: its pool, its best prices and
    /// its last trade are then live.
    fn market(&self, id: u32) -> Result<Option<Market>, String> {
        Ok(self.open(id, |w, open| self.market_of(w, &open.market, Some(open)))?)
    }

    /// The markets one of whose tokens is `market`'s share token, among
    /// the markets held.
    fn side_pools_of(
        &self,
        market: u32,
        first: Option<u32>,
        after: Option<String>,
    ) -> Result<Vec<Market>, String> {
        let after = after
            .and_then(|t| t.parse::<u32>().ok())
            .map_or(0, |id| id.saturating_add(1));
        let w = self.world.borrow();
        let Some(base) = &w.picture.base else {
            drop(w);
            self.want(Want::Base)?;
            return Ok(Vec::new());
        };
        Ok(base
            .markets
            .range(after..)
            .filter(|(_, m)| m.side_pool_of == market)
            .take(first.unwrap_or(100).min(100) as usize)
            .map(|(_, m)| self.market_of(&w, m, None))
            .collect())
    }

    /// The open market's price levels, at most 100 a side, best first.
    fn book(&self, market: u32) -> Result<Vec<Level>, String> {
        let levels = self.open(market, |_, open| {
            let mut out = Vec::new();
            for side in [BID, ASK] {
                out.extend(open.sides[side as usize].best_first(side).take(100).map(
                    |(rank, gen)| Level {
                        side: side_word(side),
                        price: preview::live_price(ModelPrice::from_rank(*rank)),
                        remaining: gen.r,
                    },
                ));
            }
            out
        })?;
        Ok(levels.unwrap_or_default())
    }

    /// The open market's tape, newest first, at most 100; `before`: a
    /// row's seq, for the page of older ones. A row is a trade or a FORCED
    /// COVER (`cover` true): the exchange sold or bought to pay a loan
    /// down. A cover's `px` is its own average price and its `time` its
    /// own second; it is in no candle, no volume and no last price.
    fn trades(
        &self,
        market: u32,
        last: Option<u32>,
        before: Option<u64>,
    ) -> Result<Vec<Trade>, String> {
        let last = last.unwrap_or(100).min(100) as usize;
        let found = self.open(market, |w, open| {
            let rows: Vec<Trade> = open
                .tape
                .range(..before.unwrap_or(u64::MAX))
                .rev()
                .take(last)
                .map(|(_, t)| Trade {
                    seq: t.seq,
                    side: side_word(t.side),
                    base: t.base,
                    quote: t.quote,
                    px: self.px(w, &open.market, t.px),
                    time: t.time,
                    cover: t.cover,
                })
                .collect();
            let oldest = open.tape.keys().next().copied();
            (rows, oldest, w.reached.trades.contains(&market))
        })?;
        let Some((rows, oldest, reached)) = found else {
            return Ok(Vec::new());
        };
        if rows.len() < last && !reached {
            if let Some(oldest) = oldest {
                self.want(Want::Trades(market, oldest))?;
            }
        }
        Ok(rows)
    }

    /// The open market's candles of one interval (60, 300, 900, 3600,
    /// 14400 or 86400 seconds), newest first, at most 500. Closed
    /// candles never change; the open one follows the trades.
    fn candles(
        &self,
        market: u32,
        interval: u32,
        last: Option<u32>,
        before: Option<u32>,
    ) -> Result<Vec<Candle>, String> {
        if !INTERVALS.contains(&interval) {
            return Err("not an interval".into());
        }
        let last = last.unwrap_or(500).min(500) as usize;
        let found = self.open(market, |w, open| {
            open.candles.get(&interval).map(|series| {
                let rows: Vec<Candle> = series
                    .range(..before.unwrap_or(u32::MAX))
                    .rev()
                    .take(last)
                    .map(|(_, c)| self.candle(w, &open.market, c))
                    .collect();
                (
                    rows,
                    series.keys().next().copied(),
                    w.reached.candles.contains(&(market, interval)),
                )
            })
        })?;
        match found {
            None => Ok(Vec::new()),
            Some(None) => {
                self.want(Want::Candles(market, interval, None))?;
                Ok(Vec::new())
            }
            Some(Some((rows, oldest, reached))) => {
                if rows.len() < last && !reached {
                    if let Some(oldest) = oldest {
                        self.want(Want::Candles(market, interval, Some(oldest)))?;
                    }
                }
                Ok(rows)
            }
        }
    }

    /// The open market's pool over one interval, newest first, at most
    /// 500: its size, the fees taken, a share's value. A point exists only
    /// for an interval in which the pool changed.
    fn pool_history(
        &self,
        market: u32,
        interval: u32,
        last: Option<u32>,
        before: Option<u32>,
    ) -> Result<Vec<PoolPoint>, String> {
        if !INTERVALS.contains(&interval) {
            return Err("not an interval".into());
        }
        let last = last.unwrap_or(500).min(500) as usize;
        let found = self.open(market, |w, open| {
            open.points.get(&interval).map(|series| {
                let rows: Vec<PoolPoint> = series
                    .range(..before.unwrap_or(u32::MAX))
                    .rev()
                    .take(last)
                    .map(|(_, p)| point(p))
                    .collect();
                (
                    rows,
                    series.keys().next().copied(),
                    w.reached.points.contains(&(market, interval)),
                )
            })
        })?;
        match found {
            None => Ok(Vec::new()),
            Some(None) => {
                self.want(Want::Points(market, interval, None))?;
                Ok(Vec::new())
            }
            Some(Some((rows, oldest, reached))) => {
                if rows.len() < last && !reached {
                    if let Some(oldest) = oldest {
                        self.want(Want::Points(market, interval, Some(oldest)))?;
                    }
                }
                Ok(rows)
            }
        }
    }

    /// The block the picture is as of. (Whether it is live: `followed` of the answer.)
    fn stamp(&self) -> Stamp {
        Stamp {
            block: self.world.borrow().picture.block(),
        }
    }

    /// The person's open orders, of one market or of all, at most 256.
    /// `cancelRepays`, `claimRepays` are said of a margin order whose
    /// market is open on this device (`market`, `positions`) once the
    /// wallet has said the margin account.
    fn orders(&self, market: Option<u32>) -> Result<Vec<Order>, String> {
        let rows = self.mine(|w, mine| {
            // One market's orders are a range of the index; all: the orders by id.
            let all: Box<dyn Iterator<Item = &crate::picture::MyOrder> + '_> = match market {
                Some(market) => Box::new(mine.of_market(market)),
                None => Box::new(mine.orders.values()),
            };
            all.take(256)
                .map(|o| {
                    let record = w.expiries.get(&o.id);
                    // A margin order where the person owes: what its cancel and its claim would
                    // bring into the margin account of the token owed pays the loan.
                    let repays = o
                        .margin()
                        .then(|| w.picture.open.get(&o.market))
                        .flatten()
                        .and_then(|open| {
                            // (The order's row is the exchange's and is said whatever the wallet says. Where
                            // the wallet could not say the margin account, the two figures are not said.)
                            let me = self.me_in(w, open).ok().flatten()?;
                            // (What a cancel or a claim pays back is of the loan and of the account's row.)
                            self.joins(w, open);
                            let owed = me.owes.as_ref()?.token;
                            let (offers, receives) = if o.side == BID {
                                (open.market.quote, open.market.base)
                            } else {
                                (open.market.base, open.market.quote)
                            };
                            let of =
                                |token: u32, amount: u64| if token == owed { amount } else { 0 };
                            let claim = of(receives, o.claimable());
                            let cancel = claim.saturating_add(of(offers, o.remaining));
                            Some((
                                preview::repays(open, &me, cancel)?,
                                preview::repays(open, &me, claim)?,
                            ))
                        });
                    Order {
                        id: o.id,
                        market: o.market,
                        side: side_word(o.side),
                        kind: kind_word(o.kind).to_string(),
                        price: Price {
                            m: o.m as u32,
                            x: o.x as i32,
                        },
                        remaining: o.remaining,
                        claimable: o.claimable(),
                        open: o.open,
                        expires: record.map(|r| r.expires),
                        auto: auto::order_state(record, self.now, w.background).to_string(),
                        mode: if o.margin() { "MARGIN" } else { "SPOT" }.to_string(),
                        cancel_repays: repays.map(|r| r.0),
                        claim_repays: repays.map(|r| r.1),
                    }
                })
                .collect()
        })?;
        Ok(rows.unwrap_or_default())
    }

    /// Margin in one market: whether it is open, the collateral a loan
    /// must have, and of each token what is borrowed, the rate now and the
    /// least loan. Selecting it opens the market. Null: no such market, or
    /// not held yet.
    fn margin_market(&self, market: u32) -> Result<Option<MarginMarket>, String> {
        self.open(market, |_, open| preview::margin_market(open))
    }

    /// THE PERSON'S MARGIN ACCOUNTS: of `market`, one row (an account that
    /// holds nothing and owes nothing too); of all (null), at most 100:
    /// the markets in which they owe and those whose margin account the
    /// wallet says holds something (of the tokens of the markets this
    /// device knows). What an account HOLDS is the wallet's figure, live,
    /// less what a forced cover sold and the account has yet to hand
    /// over; what is OWED is the exchange's, forced covers in it, by its
    /// own arithmetic, as of `Owes.asOf`. A row is said once its market
    /// is open here (selecting this opens each: its pool, book, tape and
    /// every event of it) and the wallet has said both its tokens.
    fn positions(&self, market: Option<u32>) -> Result<Vec<Position>, String> {
        let found = self.mine(|w, mine| {
            let markets: Vec<u32> = match market {
                Some(market) => vec![market],
                None => {
                    let mut all: BTreeSet<u32> = mine.owes.keys().copied().collect();
                    all.extend(mine.behind.keys().copied());
                    all.extend(
                        w.held
                            .margin
                            .iter()
                            .filter(|(_, amount)| **amount > 0)
                            .map(|((market, _), _)| *market),
                    );
                    // A MARKET THAT HAS NO ROW HERE IS SAID TOO: that nothing is held and nothing owed
                    // there. Where the exchange's own event says the account holds something that the
                    // wallet has not said yet (the first collateral, a moment before the wallet reads
                    // it), "nothing" under the picture's block is the answer of no block either.
                    for market in mine.rows.keys().filter(|market| !all.contains(market)) {
                        if !w.rows_of_one_block(*market, [0, 0]) {
                            self.touched.borrow_mut().apart.insert(*market);
                        }
                    }
                    all.into_iter().take(100).collect()
                }
            };
            // Which margin accounts hold something is the wallet's to say: until it has, it is asked.
            let unsaid = if market.is_none() && !w.held.heard {
                self.want(Want::Held(None)).err()
            } else {
                None
            };
            (markets, unsaid)
        })?;
        let Some((markets, unsaid)) = found else {
            return Ok(Vec::new());
        };
        if let Some(why) = unsaid {
            return Err(why);
        }
        let mut rows = Vec::new();
        for id in markets {
            if let Some(row) = self.open(id, |w, open| self.position_of(w, open))? {
                rows.extend(row?);
            }
        }
        Ok(rows)
    }

    /// What moving `amount` of `token` between two of the person's places
    /// would do now, one of them the margin account of `market`, and the
    /// most that can be moved. `from` and `to`, each WALLET (the person's
    /// own balance), SPOT (the exchange balance) or MARGIN: WALLET to
    /// MARGIN (`deposit` with the target MARGIN), SPOT to MARGIN
    /// (`to_margin`), MARGIN to SPOT (`to_spot`), MARGIN to WALLET
    /// (`withdraw_margin`). From the WALLET the amount is taken to arrive:
    /// what the wallet holds is the wallet's to say, and `most` is null.
    /// Any other pair: refused, `bad target`. Null: not held yet.
    fn margin_move(
        &self,
        market: u32,
        token: u32,
        amount: u64,
        from: String,
        to: String,
    ) -> Result<Option<MoveQuote>, String> {
        self.signed_in()?;
        let found = self.open(market, |w, open| {
            Ok::<_, String>(self.me_in(w, open)?.map(|me| {
                self.joins(w, open);
                preview::margin_move(open, token, amount, &from, &to, &me)
            }))
        })?;
        // (Where the wallet could not say the person's rows the move is not "not held yet": it fails, in the
        // wallet's words.)
        let found = found.transpose()?.flatten();
        if found.is_none() {
            // (The person's part is wanted with the market.)
            self.mine(|_, _| ())?;
        }
        Ok(found)
    }

    /// The person's stops on this device, newest first, at most 100.
    fn stops(&self, market: Option<u32>) -> Result<Vec<Stop>, String> {
        self.signed_in()?;
        let w = self.world.borrow();
        let mut rows: Vec<&StopRec> = w
            .stops
            .iter()
            .filter(|s| market.is_none_or(|m| s.market == m) && !auto::past(s, self.now))
            .collect();
        rows.sort_by(|a, b| (b.made, &b.id).cmp(&(a.made, &a.id)));
        Ok(rows
            .into_iter()
            .take(100)
            .map(|s| (s, auto::said_state(s, &w.device, w.background)))
            .map(|(s, state)| Stop {
                id: s.id.clone(),
                market: s.market,
                side: side_word(s.side),
                trigger: Ratio {
                    quote: s.trigger_quote,
                    base: s.trigger_base,
                },
                amount: s.amount,
                worst_price: Ratio {
                    quote: s.worst_quote,
                    base: s.worst_base,
                },
                at_least: s.at_least,
                state: state.to_string(),
                made: s.made,
                device: s.device.clone(),
                here: s.device == w.device,
                watching: auto::watching(s, &w.device, Self::live_market(&w, s.market)),
                tx: s.tx.clone(),
                refused: s.refused.clone(),
                // (Said of a stop that the view is told asks, and of no other: while its take is out again,
                // and of a stop that goes by itself again, nothing is asked.)
                collected: s.collected.filter(|_| state == auto::stop::ASK),
                unread: s.state == auto::stop::SENT && s.unread == Some(true),
                unknown: auto::unknown(s, &w.device, crate::take_out(&s.id)),
            })
            .collect())
    }

    /// THE PERSON'S SWITCH: true while "Background transactions" is on for
    /// the exchange, for who is signed in, on this device, as the host
    /// last said it. Then an order's cancel at its time and a stop's take
    /// at its price are sent by themselves, for a record that carries the
    /// person's permission. False: nothing is sent by itself; every such
    /// order and stop of this device asks (`Order.auto` and `Stop.state`
    /// say ASK) and the person's press sends. `allow_auto` has the host
    /// put its one question.
    fn auto_permission(&self) -> bool {
        self.world.borrow().background
    }

    /// The person's funds per token, at most 100; `tokens` null: the
    /// tokens of the open markets and any held.
    fn balances(&self, tokens: Option<Vec<u32>>) -> Result<Vec<Balance>, String> {
        let found = self.mine(|w, mine| {
            let pair = |market: u32| w.picture.market(market).map(|m| (m.base, m.quote));
            let orders = mine.in_orders(&pair);
            let wanted: Vec<u32> = match &tokens {
                Some(list) => list.iter().copied().take(100).collect(),
                None => {
                    let mut all: BTreeSet<u32> = w.held.spot.keys().copied().collect();
                    all.extend(orders.keys());
                    for open in w.picture.open.values() {
                        all.extend([open.market.base, open.market.quote]);
                    }
                    all.into_iter().take(100).collect()
                }
            };
            let mut missing = Vec::new();
            // Which tokens are held at all is the wallet's to say: until it has, it is asked.
            let mut unsaid = if tokens.is_none() && !w.held.heard {
                self.want(Want::Held(None)).err()
            } else {
                None
            };
            let rows: Vec<Balance> = wanted
                .iter()
                .map(|token| {
                    let (in_orders, claimable) = orders.get(token).copied().unwrap_or((0, 0));
                    if !w.purse.said(*token) {
                        missing.push(Want::Wallet(*token));
                    }
                    let spot = self.spot(w, *token).unwrap_or_else(|why| {
                        unsaid = Some(why);
                        None
                    });
                    Balance {
                        token: self.token(w, *token),
                        wallet: w.purse.figure(*token),
                        spot: spot.unwrap_or(0),
                        in_orders,
                        claimable,
                    }
                })
                .collect();
            (rows, missing, unsaid)
        })?;
        let Some((rows, missing, unsaid)) = found else {
            return Ok(Vec::new());
        };
        for want in missing {
            let _ = self.want(want);
        }
        // An exchange balance the wallet could not say is not shown as 0: the field fails, in its words.
        match unsaid {
            Some(why) => Err(why),
            None => Ok(rows),
        }
    }

    /// The person's tokens AS THE WALLET LISTS THEM (the wallet's own
    /// list: its first hundred lines, a line that holds nothing included),
    /// each as `balances` has it. What a new market can be made of: its
    /// first liquidity is paid from the exchange balance and, for what
    /// that lacks, from the wallet (`create_market`). Null: the wallet has
    /// not let this app read (`request_read`).
    fn wallet_tokens(&self) -> Result<Option<Vec<Balance>>, String> {
        self.signed_in()?;
        // (Whoever runs the query has the list read when the query is opened: a view that opens it sees what the
        // wallet lists now, also a token the person got since the list was last read.)
        self.touched.borrow_mut().listed = true;
        let listed = self.world.borrow().listed.clone();
        match listed {
            None => {
                self.want(Want::WalletList)?;
                Ok(None)
            }
            Some(None) => Ok(None),
            Some(Some(tokens)) => self.balances(Some(tokens)).map(Some),
        }
    }

    /// The person's history with the exchange, newest first, at most 100 a
    /// page; `before`: an entry's seq, for older ones. `what`: any of FILL
    /// (a trade the person made as the taker), PAYOUT (proceeds of their
    /// orders paid to them), ENTER, EXIT (a pool entered, left), BORROW (a
    /// margin order that borrowed at its posting), MOVE (funds moved into
    /// or out of a margin account), FORCED_COVER (the exchange sold some
    /// of a margin account's collateral and paid its loan down with it),
    /// DEPOSIT, WITHDRAW. The trades, payouts, pool, loan and move
    /// lines are
    /// the exchange's own lines of the person, as many as it keeps; what
    /// filled a resting order, one fill at a time, is kept by nobody (the
    /// order's row says what rests and what is ready: `orders`). The
    /// deposits and withdrawals are the person's transfers with the
    /// exchange. A forced cover's line is what the exchange says of the
    /// loan itself: it keeps no line of one, and once the account has
    /// handed over what was sold the line is held in memory only
    /// (`Entry`). Whether a line may be missing: `historyState`.
    fn history(
        &self,
        market: Option<u32>,
        what: Option<Vec<String>>,
        order: Option<u64>,
        last: Option<u32>,
        before: Option<u64>,
    ) -> Result<Vec<Entry>, String> {
        self.signed_in()?;
        let last = last.unwrap_or(100).min(100) as usize;
        self.touched.borrow_mut().history = true;
        // The person's part says the forced covers their margin accounts have not handed over for: it is
        // wanted with the history. (Where it cannot be held the other lines are said all the same.)
        let _ = self.mine(|_, _| ());
        let w = self.world.borrow();
        let select = |w: &World| {
            history::select(
                &w.history,
                &w.lines,
                &self.covers(w),
                market,
                what.as_deref(),
                order,
                last,
                before,
            )
        };
        // What is newer than is held is asked for when a view opens the history, and then on the person's own events.
        // A READ THAT IS UNDER WAY IS WAITED FOR like one that is due: the rows held are not said meanwhile as if
        // they were the answer. Of a history that was never read they are none, and "none" would be said of what
        // is not known (met on a node, 2026-12-18: "No history" for a moment after every movement of a balance).
        if !w.history_ready
            || w.history.due
            || w.history.saved.resume != 0
            || w.history.asked.is_some()
            || w.lines.reading()
        {
            let ready = w.history_ready && !(w.history.rows.is_empty() && w.lines.rows.is_empty());
            drop(w);
            // (What is held is shown though the node could not be asked for newer.)
            match self.want(Want::History) {
                Err(why) if !ready => return Err(why),
                _ => {}
            }
            return Ok(select(&self.world.borrow()));
        }
        let rows = select(&w);
        if w.history.wants_older(rows.len(), last) {
            let bottom = w.history.saved.bottom;
            drop(w);
            self.want(Want::HistoryOlder(bottom))?;
        }
        Ok(rows)
    }

    /// How the history stands: `behind`, a line of the person's last
    /// action may be missing from it; `failed`, its last read did not come
    /// (see `HistoryState`). Answered from what the last read of the
    /// history said: it asks for nothing.
    fn history_state(&self) -> Result<HistoryState, String> {
        self.signed_in()?;
        let w = self.world.borrow();
        Ok(HistoryState {
            behind: w.lines.behind.is_some(),
            failed: w.failed.get(&Want::History).cloned(),
        })
    }

    /// `read`: the wallet lets this app read the person's balances, as
    /// the wallet last said on the live query this plugin keeps open on
    /// it (it says again, by itself, when the person lets it). `deposit`:
    /// false. (The wallet tells an app nothing of a standing permission
    /// for a destination: whether a deposit is asked each time is seen
    /// when it is made.)
    fn has_permission(&self, token: Option<u32>) -> Result<Permission, String> {
        self.signed_in()?;
        let w = self.world.borrow();
        let unsaid = token.filter(|t| !w.purse.said(*t));
        let answer = Permission {
            read: w.purse.granted == Some(true),
            deposit: false,
        };
        drop(w);
        if let Some(token) = unsaid {
            let _ = self.want(Want::Wallet(token));
        }
        Ok(answer)
    }

    /// What an order would do now, worked out from the picture with the
    /// service's arithmetic. `atLeast` null: a limit order; a number: a
    /// market order (0: fill what fits; the amount: all or nothing).
    /// `side`: BUY or SELL. `kind`: STANDARD or POST_ONLY. `mode`: SPOT,
    /// or MARGIN (from the person's margin account of the market: what it
    /// borrows, and why it would be refused, are in the answer).
    /// `amount`: base atoms. The limit is `limitQuote / limitBase`.
    #[allow(clippy::too_many_arguments)]
    fn quote(
        &self,
        market: u32,
        mode: Option<String>,
        side: String,
        amount: u64,
        limit_quote: u64,
        limit_base: u64,
        kind: Option<String>,
        at_least: Option<u64>,
    ) -> Result<Quote, String> {
        let (mode, kind) = (
            mode.unwrap_or_else(|| "SPOT".into()),
            kind.unwrap_or_else(|| "STANDARD".into()),
        );
        let margin = preview::mode_number(&mode) == 1;
        let found = self.open(market, |w, open| {
            // (Where the wallet could not say the person's rows the quote is not answered with the person
            // left out: it fails, in the wallet's words.)
            let me = self.me_in(w, open)?;
            // (An order from the margin account is run on the account and the loan; one from the exchange
            // balance on neither.)
            if me.is_some() && margin {
                self.joins(w, open);
            }
            Ok::<_, String>(preview::quote(
                open,
                &side,
                amount,
                (limit_quote, limit_base),
                &kind,
                &mode,
                at_least,
                me.as_ref(),
            ))
        })?;
        let found = found.transpose()?;
        // AN ORDER IS THE PERSON'S: a margin order is run on their margin account and their loan; an order from
        // the exchange balance on their funds, and with their loan in the book (the cover its own effect would
        // make due is made first). So their part is wanted with the market, as `margin_move` wants it, whatever
        // else a view asks beside the quote. Until it is held the quote is not answered (and never as nobody's,
        // the figures of the trade with no loan and no refusal of the person's: so it was answered to a view
        // that asked the quote alone). Nobody signed in has no part: the trade itself is said, and no loan
        // (`Quote::margin`).
        if self.user != 0 {
            self.mine(|_, _| ())?;
        }
        Ok(found.unwrap_or_else(|| Quote {
            refused: Some("no market".into()),
            ..Quote::default()
        }))
    }

    /// What entering the pool with these amounts (one token or both)
    /// would do now.
    fn pool_entry(&self, market: u32, base: u64, quote: u64) -> Result<PoolEntry, String> {
        let found = self.open(market, |w, open| {
            Ok::<_, String>(preview::pool_entry(open, base, quote, self.funds(w, open)?))
        })?;
        let found = found.transpose()?;
        Ok(found.unwrap_or_else(|| PoolEntry {
            refused: Some("no market".into()),
            ..PoolEntry::default()
        }))
    }

    /// A typed decimal price as the exact fraction and where it would
    /// rest. Null: not a price.
    fn parse_price(
        &self,
        market: u32,
        side: String,
        text: String,
    ) -> Result<Option<ParsedPrice>, String> {
        let found = self.open(market, |w, open| {
            let places = w.tokens.get(&open.market.quote).map(|t| t.precision);
            (
                places.and_then(|p| preview::parse_price(&open.market, p, &side, &text)),
                places.is_none().then_some(open.market.quote),
            )
        })?;
        let Some((parsed, unknown)) = found else {
            return Ok(None);
        };
        if let Some(token) = unknown {
            self.want(Want::Token(token))?;
        }
        Ok(parsed)
    }

    /// The open market's depth: the levels best first with the running
    /// total, in base atoms.
    fn depth(&self, market: u32) -> Result<Vec<Depth>, String> {
        Ok(self
            .open(market, |_, open| preview::depth(open))?
            .unwrap_or_default())
    }

    /// Points of the open market's pool curve around where it stands.
    fn pool_curve(&self, market: u32, points: Option<u32>) -> Result<Vec<CurvePoint>, String> {
        Ok(self
            .open(market, |_, open| {
                preview::curve(&open.market, points.unwrap_or(48))
            })?
            .unwrap_or_default())
    }

    /// THE MOST an order from the person's margin account of `market` can
    /// be now, in base atoms, before anything is typed: the largest amount
    /// whose order the service takes as the account stands. `side`: BUY or
    /// SELL. `taking` false: a limit order at `limitQuote / limitBase`;
    /// true: a market order with that as its worst price, whose most is
    /// what the order would trade. `most` 0: none is taken, and `refused`
    /// says why in the service's own text. Null: not held yet. (Worked
    /// out of what the module holds: nothing is asked of the node. A form
    /// asks it when "Max" or a part of it is pressed and lets go at the
    /// first answer; kept open, it is said anew when the market or the
    /// account changes.)
    fn order_most(
        &self,
        market: u32,
        side: String,
        limit_quote: u64,
        limit_base: u64,
        taking: bool,
    ) -> Result<Option<OrderMost>, String> {
        self.signed_in()?;
        let found = self.open(market, |w, open| {
            Ok::<_, String>(self.me_in(w, open)?.map(|me| {
                self.joins(w, open);
                preview::order_most(open, &side, (limit_quote, limit_base), taking, &me)
            }))
        })?;
        // (Where the wallet could not say the person's rows the most is not "not held yet": it fails, in the
        // wallet's words.)
        let found = found.transpose()?.flatten();
        if found.is_none() {
            // (The person's part is wanted with the market.)
            self.mine(|_, _| ())?;
        }
        Ok(found)
    }
}
