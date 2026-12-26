//! The exchange's client plugin: `ex`'s `/client/client-plugin.wasm`.
//!
//! WHAT A VIEW SHOWS IS A LIVE QUERY (`live`, `ex_client_api::live`),
//! answered from THE PICTURE the plugin holds ([`picture`]): the answer of
//! one subscription per part (the market list; each open market; the
//! person's orders) and then ONLY the service's UI events, folded in as
//! they come; and from what the wallet's plugin says in TWO live queries
//! this plugin keeps open on it: THE PERSON'S EXCHANGE BALANCES
//! ([`seam_held`]: `heldBy`) and WHAT IS IN THEIR WALLET ([`seam_purse`]:
//! `userBalances`, under the read grant). No call reads a figure.
//! Nothing is polled and no timer reads data. A
//! gap or a reset ends a subscription: subscribing again is the one
//! re-read. A node that answers and does not follow leaves the picture
//! "not live": it is read again only on the person's own applied action or
//! a navigation.
//!
//! WHAT A VIEW DOES IS AN INTENT: one transaction built here, signed
//! through Home's frame. An intent changes nothing in the picture: the
//! service's event does.
//!
//! The contract is `mocks/trade/build/` (`plugin.schema`, `live.md`);
//! where it was silent or the platform could not do what it assumes:
//! `CONTRACT-NOTES.md` beside this crate's manifest.

pub use ex_client_api as api;

pub mod auto;
pub mod history;
pub mod memo;
pub mod names;
pub mod picture;
pub mod preview;
pub mod query;
pub mod seam_held;
pub mod seam_purse;
pub mod wire;

use api::{ApiHandler, OrderInput, RatioInput, Receipt, StopInput};
use auto::{Expiry, StopRec, Unbound};
use picture::{Ev, Picture};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, table, Error, Page, Remote, Result, Signal,
    Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use query::{Held, Root, TokenMeta, Want, World};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::rc::Rc;
use std::task::Poll;
use tokens_client_api as wallet;

// ------------------------------------------------- what the device keeps
// (plugin.schema: the expirations, the stops, the history's final records
// and the closed pages of trades, candles and pool points. The SHARED
// bucket is not built: these are this device's.)

table!(Expiry, persistent, u64, |row| row.order);
table!(Unbound, persistent, String, |row| row.key.clone());
table!(StopRec, persistent, String, |row| row.id.clone());

/// This device's name for itself: 16 random bytes in hex, made once.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Device {
    pub key: String,
    pub id: String,
}
table!(Device, persistent, String, |row| row.key.clone());

/// A final record of the person's history (a deposit or a withdrawal), by
/// the token service's seq.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct HistoryRow {
    pub seq: u64,
    pub entry: api::live::Entry,
}
table!(HistoryRow, persistent, u64, |row| row.seq);

/// How far the history reader got.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HistoryState {
    pub key: String,
    pub saved: history::Saved,
}
table!(HistoryState, persistent, String, |row| row.key.clone());

/// A page of closed records (older trades; candles and pool points before
/// the open interval) as the node gave it: it never changes, so it is
/// never read again, unless it is no answer any more ([`closed_page`]).
/// `key`: what was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ClosedPage {
    pub key: String,
    pub body: Vec<u8>,
}
table!(ClosedPage, persistent, String, |row| row.key.clone());

const ONE: &str = "1";

// ------------------------------------------------------ what is held

/// One opening of the subscription: `gone` ends it.
#[derive(Clone)]
struct Sub {
    gone: Signal,
    /// Which opening this is.
    own: Rc<()>,
}

impl Sub {
    fn new() -> Sub {
        Sub {
            gone: Signal::new(),
            own: Rc::new(()),
        }
    }
}

/// THE ONE SUBSCRIPTION ON `ex+1` (list (17)(ii)). A host keeps one
/// subscription a service: a second one ends the first ("replaced by a
/// newer subscription"). So the plugin holds ONE, whose text names every
/// part in use ([`wire::union_query`]: the list, each open market, the
/// person's orders), and opens it anew when a part comes into use that the
/// standing one does not name: the new answer has every part, and each is
/// replaced by it. A part that is let go of opens nothing: its events are
/// not folded any more, and the next opening does not name it.
#[derive(Default)]
struct Subs {
    /// The parts in use.
    parts: Vec<Part>,
    /// The opening that stands, and the parts it names that are still in use.
    sub: Option<(Sub, Vec<Part>)>,
}

thread_local! {
    static WORLD: Rc<RefCell<World>> = Rc::new(RefCell::new(World::default()));
    /// What is held changed: each open query is evaluated again.
    static CHANGED: Signal = Signal::new();
    static SUBS: RefCell<Subs> = RefCell::new(Subs::default());
    /// The subscription said something (an answer, events, its end): who waits for a part looks again.
    static SAID: Signal = Signal::new();
    /// How many open queries select each market, and the history.
    static INTEREST: RefCell<BTreeMap<u32, usize>> = const { RefCell::new(BTreeMap::new()) };
    static HISTORY_VIEWS: Cell<usize> = const { Cell::new(0) };
    /// What is being read now: a second asker waits for the first.
    static READING: RefCell<BTreeSet<Want>> = const { RefCell::new(BTreeSet::new()) };
    /// The orders whose one permitted cancel is out now: sent to the host, not answered yet.
    static SENDING: RefCell<BTreeSet<u64>> = const { RefCell::new(BTreeSet::new()) };
    /// The stops whose take is out now: this module sent it, or is about to, and has no answer yet.
    static TAKING: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
    /// The device's records were read into the world (for this person).
    static RESTORED: Cell<Restore> = const { Cell::new(Restore::No) };
    /// The readings of the device's records begun so far (each one's number).
    static RESTORES: Cell<u32> = const { Cell::new(0) };
    /// The one wake-up asked of the host: its number and the time it is for.
    static WAKE: Cell<(u64, u32)> = const { Cell::new((0, 0)) };
    /// The markets the plugin itself has open for its armed stops ([`keep_watch`]).
    static WATCH: RefCell<BTreeSet<u32>> = const { RefCell::new(BTreeSet::new()) };
    /// The live query on the wallet's plugin for the exchange balances ([`held_watch`]); dropped, it is withdrawn.
    static HELD_WATCH: RefCell<Option<pcp::live::Watch>> = const { RefCell::new(None) };
    /// The live query on the wallet's plugin for what is in the wallet ([`purse_watch`]); dropped, it is withdrawn.
    static PURSE_WATCH: RefCell<Option<pcp::live::Watch>> = const { RefCell::new(None) };
    /// How many open queries show the wallet's list of the person's tokens.
    static LIST_VIEWS: Cell<usize> = const { Cell::new(0) };
}

fn world() -> Rc<RefCell<World>> {
    WORLD.with(Rc::clone)
}
/// The module as it is when it starts: nothing held. For this crate's
/// tests, which start it again over the same device (a real module starts
/// with new memory).
#[doc(hidden)]
pub fn start_again_for_tests() {
    *world().borrow_mut() = World::default();
    SUBS.with(|s| *s.borrow_mut() = Subs::default());
    INTEREST.with(|i| i.borrow_mut().clear());
    HISTORY_VIEWS.with(|h| h.set(0));
    READING.with(|r| r.borrow_mut().clear());
    SENDING.with(|s| s.borrow_mut().clear());
    TAKING.with(|t| t.borrow_mut().clear());
    RESTORED.with(|r| r.set(Restore::No));
    WAKE.with(|w| w.set((0, 0)));
    WATCH.with(|w| w.borrow_mut().clear());
    HELD_WATCH.with(|h| h.borrow_mut().take());
    PURSE_WATCH.with(|p| p.borrow_mut().take());
    LIST_VIEWS.with(|l| l.set(0));
}

/// What is held now. For this crate's tests, which compare it with a
/// fresh read; no view and no app can ask for it (it is in no interface).
#[doc(hidden)]
pub fn held() -> Picture {
    world().borrow().picture.clone()
}

/// Every open live query is evaluated again (and answered again if what it
/// selects is not what it said last).
fn announce() {
    CHANGED.with(Signal::notify_all);
}

fn now_s() -> u32 {
    (pcp::now_ms() / 1000) as u32
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new(api::NOT_YOURS));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 16 bytes of the host's randomness (WASI `random_get`, which every host
/// of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// Every row of a table of the device.
async fn all<R: table::Row + Clone>() -> Result<Vec<R>> {
    let mut rows = Vec::new();
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let got = Table::<R>::new().range(page).await?;
        rows.extend(got.nodes().cloned());
        if !got.page_info.has_next_page {
            return Ok(rows);
        }
        page = Page::after(pcp::page::MAX_PAGE, got.page_info.end_cursor.clone());
    }
}

/// The device's records, read once: the expirations, the stops, the
/// device's name. (The history's are read when a view first asks for it.)
async fn restore() -> Result<()> {
    loop {
        let changed = CHANGED.with(Signal::wait);
        match RESTORED.with(Cell::get) {
            Restore::Done => return Ok(()),
            // Another query is reading them: waited for, not read twice, and not gone ahead of.
            Restore::UnderWay(_) => changed.await,
            Restore::No => break,
        }
    }
    let reading = Restoring::begin();
    let read = restore_now().await;
    // (Another person signed in meanwhile: these were not theirs, and theirs are read by the next query.)
    if read.is_ok() && reading.stands() {
        RESTORED.with(|r| r.set(Restore::Done));
    }
    drop(reading);
    read?;
    // The app opened: what the person permitted is watched from now on.
    keep_watch();
    // THIS DEVICE BEGINS TO WATCH THE STOPS IT JUST READ: each is looked at now, where its market's picture
    // is live already (another person signed in on the app as it runs, and a view shows their market: no
    // new answer comes for it). What is past its price is followed up on its own, as after a change of the
    // pool: whoever asked for the records does not wait for a take.
    let reached = {
        let w = world();
        let mut w = w.borrow_mut();
        look(&mut w, None);
        !w.triggered.is_empty()
    };
    if reached {
        pcp::spawn(send_reached());
    }
    Ok(())
}

/// Whether the device's records were read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Restore {
    No,
    /// A query's task is reading them (which one: its number).
    UnderWay(u32),
    Done,
}

/// The device's records are being read. If the task ends before they were
/// (the view let go of its query, see [`Reading`]; or the host failed a
/// read), they are not read: the next query that is evaluated reads them.
struct Restoring(u32);

impl Restoring {
    fn begin() -> Restoring {
        let number = RESTORES.with(|n| n.replace(n.get().wrapping_add(1)));
        RESTORED.with(|r| r.set(Restore::UnderWay(number)));
        Restoring(number)
    }

    /// The reading is still this one's (the person did not change under it).
    fn stands(&self) -> bool {
        RESTORED.with(Cell::get) == Restore::UnderWay(self.0)
    }
}

impl Drop for Restoring {
    fn drop(&mut self) {
        let _ = RESTORED.try_with(|r| {
            if r.get() == Restore::UnderWay(self.0) {
                r.set(Restore::No);
            }
        });
        let _ = CHANGED.try_with(Signal::notify_all);
    }
}

async fn restore_now() -> Result<()> {
    let device = match Table::<Device>::new().get(&ONE.to_string()).await? {
        Some(row) => row.id,
        None => {
            let id = hex(&random_bytes()?);
            Table::<Device>::new()
                .put(&Device {
                    key: ONE.into(),
                    id: id.clone(),
                })
                .await?;
            id
        }
    };
    let expiries = all::<Expiry>().await?;
    let stops = all::<StopRec>().await?;
    // An expiration whose order never came to rest (the app closed before
    // the service said): no record is left of it.
    for row in all::<Unbound>().await? {
        Table::<Unbound>::new().erase(&row.key).await?;
    }
    // (The person's switch, with their records: what is said of each goes by it.)
    let background = background_said().await;
    let w = world();
    let mut w = w.borrow_mut();
    w.device = device;
    w.expiries = expiries.into_iter().map(|e| (e.order, e)).collect();
    w.stops = stops;
    w.background = background;
    Ok(())
}

/// WHAT THE HOST SAYS OF THE PERSON'S SWITCH NOW ("Background
/// transactions" for this app, for who is signed in, on this device:
/// `host::background()`; nobody is asked). A call that fails is not a yes.
async fn background_said() -> bool {
    host::background().await.unwrap_or(false)
}

/// THE PERSON'S SWITCH, ASKED OF THE HOST NOW AND KEPT (`World::background`:
/// what every view is told by). Asked where the device's records are read,
/// in a view's call, WHERE THE PERSON PLACES WHAT IS TOLD BY IT (a stop, an
/// order with a time, a time set), and AT THE MOMENT SOMETHING WOULD BE SENT
/// BY ITSELF (a stop's price reached, an order's time come): the switch is
/// the host's record and the person changes it in the host's settings, of
/// which no plugin is told. Never on a timer.
async fn switch() -> bool {
    let w = world();
    let user = w.borrow().user;
    let on = background_said().await;
    // (Another person signed in meanwhile: this was not said of them.)
    if w.borrow().user != user {
        return false;
    }
    let was = std::mem::replace(&mut w.borrow_mut().background, on);
    if was != on {
        announce();
    }
    on
}

/// THE PLUGIN'S OWN INTEREST, for what the person permitted in advance
/// ("while this app is open on this device", whatever page it shows): an
/// expiration that carries the permission needs the picture of the person's
/// orders (an overdue cancel is sent when the app next opens), and an armed
/// stop of this device needs the live picture of its market. Held from the
/// app's opening (the records are read) or from the placing, until the
/// permission is used, withdrawn or gone. Nothing here is a timer: it is
/// called where a record is read, made, used or ended.
fn keep_watch() {
    let user = names::me();
    let w = world();
    let (orders, markets) = {
        let w = w.borrow();
        let orders =
            user != 0 && (w.expiries.values().any(Expiry::permitted) || !w.unbound.is_empty());
        let markets: BTreeSet<u32> = w
            .stops
            .iter()
            .filter(|s| user != 0 && s.state == auto::stop::ARMED && s.device == w.device)
            .map(|s| s.market)
            .collect();
        (orders, markets)
    };
    if orders && !SUBS.with(|s| s.borrow().parts.contains(&Part::Mine(user))) {
        pcp::spawn(async move { hold(&Want::Mine, user).await });
    }
    let (new, over): (Vec<u32>, Vec<u32>) = WATCH.with(|held| {
        let mut held = held.borrow_mut();
        let change = (
            markets.difference(&held).copied().collect(),
            held.difference(&markets).copied().collect(),
        );
        *held = markets;
        change
    });
    for market in &new {
        INTEREST.with(|i| *i.borrow_mut().entry(*market).or_default() += 1);
    }
    if !new.is_empty() {
        // (All of them in one opening.)
        start(
            &new.iter()
                .map(|market| Part::Open(*market))
                .collect::<Vec<_>>(),
        );
    }
    for market in over {
        let left = INTEREST.with(|i| {
            let mut i = i.borrow_mut();
            let left = i.get_mut(&market).map(|n| {
                *n -= 1;
                *n
            });
            if left == Some(0) {
                i.remove(&market);
            }
            left
        });
        if left == Some(0) {
            let_go(market);
        }
    }
}

// ------------------------------------------------------ subscriptions

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Base,
    Open(u32),
    /// The person's part: the account's NUMBER.
    Mine(u64),
}

impl Part {
    fn want(&self) -> Want {
        match self {
            Part::Base => Want::Base,
            Part::Open(market) => Want::Open(*market),
            Part::Mine(_) => Want::Mine,
        }
    }

    /// The part's name in the one subscription's text, and the root it is asked of.
    fn name(&self) -> String {
        match self {
            Part::Base => "base".into(),
            Part::Open(market) => format!("m{market}"),
            Part::Mine(_) => "mine".into(),
        }
    }

    fn root(&self) -> &'static str {
        match self {
            Part::Base | Part::Open(_) => "public",
            Part::Mine(_) => "me",
        }
    }

    /// The part's own query, from what is held now: what it is read with alone, and its text in the one subscription's.
    fn query(&self) -> String {
        let w = world();
        let w = w.borrow();
        match self {
            Part::Base => wire::base_query(),
            Part::Open(market) => {
                wire::open_query(*market, picture::book_kept(w.picture.max_levels()))
            }
            Part::Mine(user) => wire::mine_query(*user),
        }
    }
}

/// The tokens of the markets the plugin knows, the open ones first, at
/// most 100: nobody lists "the tokens an app holds for a person", so the
/// wallet is asked about these.
fn mine_tokens(p: &Picture) -> Vec<u32> {
    let mut tokens: Vec<u32> = Vec::new();
    let open = p.open.values().map(|o| &o.market);
    let listed = p.base.iter().flat_map(|b| b.markets.values());
    for m in open.chain(listed) {
        for token in [m.base, m.quote, m.share_token] {
            if !tokens.contains(&token) && tokens.len() < 100 {
                tokens.push(token);
            }
        }
    }
    tokens
}

/// What a subscription said: its answer replaces the part; its events are
/// folded into it, in the order they came.
fn take(part: &Part, update: &host::Update, service: u64) -> std::result::Result<(), String> {
    let w = world();
    let mut w = w.borrow_mut();
    let w = &mut *w;
    // A block was heard of: lines of the history that were answered as of too early a block are due again.
    w.lines.heard(update.block);
    if let Some(answer) = &update.answer {
        match part {
            Part::Base => w.picture.base = Some(wire::base(answer, update.block)?),
            Part::Open(market) => match wire::open(answer, update.block)? {
                Some(mut open) => {
                    // WHETHER THE NODE HAS OLDER ROWS is said by the answer that makes the tape, each time:
                    // fewer trades than a page, none older; a whole page, it may have. (What was said of the
                    // tape this one takes the place of was said of that one.)
                    if open.tape.len() < 100 {
                        w.reached.trades.insert(*market);
                    } else {
                        w.reached.trades.remove(market);
                    }
                    // (The subscription's answer made it: it has become live when a block follows, below.)
                    open.awaits_block = true;
                    opened(w, *market, open);
                }
                None => {
                    w.picture.open.remove(market);
                    w.failed.insert(Want::Open(*market), "no market".into());
                }
            },
            Part::Mine(user) => {
                let (mine, more) = wire::mine(answer, update.block, *user)?;
                w.picture.mine = Some(mine);
                w.orders_after = more;
            }
        }
        if !matches!(part, Part::Open(market) if !w.picture.open.contains_key(market)) {
            w.failed.remove(&part.want());
        }
    }
    let events: Vec<Ev> = update
        .events
        .iter()
        .filter_map(|body| wire::event(body, service))
        .collect();
    match part {
        Part::Base => {
            if let Some(base) = &mut w.picture.base {
                base.block = base.block.max(update.block);
                events.iter().for_each(|e| base.apply(update.block, e));
            }
        }
        Part::Open(market) => {
            // A BLOCK FOLLOWED THE ANSWER THAT MADE THE PICTURE (the app's opening, a market opened later, a
            // connection that came back): it is live from here on (`Open::live`). NOT AT THE ANSWER ITSELF: a
            // node that answers and does not follow ends the stream right after it, and what is held then is
            // a snapshot, "not live", which no stop goes by.
            let became_live = w.picture.open.get_mut(market).is_some_and(|open| {
                open.block = open.block.max(update.block);
                update.answer.is_none() && std::mem::take(&mut open.awaits_block)
            });
            for e in &events {
                let Some(open) = w.picture.open.get_mut(market) else {
                    break;
                };
                open.apply(update.block, e);
                // THE POOL CHANGED: the armed stops of the market are looked at, by the pool as it is now.
                if matches!(e, Ev::PoolChanged { market: of, .. } if of == market) {
                    look(w, Some(*market));
                }
            }
            // THE PICTURE HAS BECOME LIVE: this device begins to watch the armed stops of the market, and
            // they are looked at by the pool as the picture holds it at this block.
            if became_live {
                look(w, Some(*market));
            }
        }
        Part::Mine(user) => {
            if let Some(mine) = &mut w.picture.mine {
                mine.block = mine.block.max(update.block);
                for e in &events {
                    mine.apply(update.block, e);
                    match e {
                        // The person's own action moved something (on any device): newer history may exist.
                        // (What moves a balance and no order is heard from the wallet: `held_said`.)
                        Ev::OrderChanged {
                            account,
                            order,
                            market,
                            side,
                            m,
                            x,
                            open,
                            ..
                        } if account == user => {
                            w.history.due = true;
                            // (Its line, if it has one, is in an answer as of this block.)
                            w.lines.note(update.block, Some(*market));
                            // An order that came to rest: the expiration written before its transaction is bound to it.
                            let rank = ex_model::Price { m: *m, x: *x }.rank();
                            if *open && !w.expiries.contains_key(order) {
                                if let Some(at) = w.unbound.iter().position(|u| {
                                    u.market == *market && u.side == *side && u.rank == rank
                                }) {
                                    let u = w.unbound.remove(at);
                                    w.expiries.insert(
                                        *order,
                                        Expiry {
                                            order: *order,
                                            market: *market,
                                            expires: u.expires,
                                            auto: u.auto,
                                            sent: 0,
                                            sends: None,
                                        },
                                    );
                                    w.bound.push((u.key, *order));
                                }
                            }
                        }
                        // THE HAND-OVER FOR FORCED COVERS OF THE PERSON'S LOAN, in their own action or in
                        // anybody's: what the event says is all that will ever say it (the exchange keeps no
                        // line of a cover in anybody's history), so it is kept, in memory, for the history's
                        // line of it.
                        Ev::Covered {
                            account,
                            market,
                            cover,
                        } if account == user => {
                            w.handed.push((*market, *cover));
                            if w.handed.len() > query::HANDED_KEPT {
                                w.handed.remove(0);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(())
}

/// THE ARMED STOPS OF THIS DEVICE ARE LOOKED AT (`only`: those of one
/// market), each by the pool of its market AS THE LIVE PICTURE HOLDS IT NOW
/// ([`picture::Open::live`], [`auto::reached_armed`]). THE ONE PLACE a stop
/// is found to be past its price, called AT EVERY MOMENT THIS DEVICE BEGINS
/// TO WATCH A STOP WITH A LIVE PICTURE, OR THE POOL IT WATCHES IT BY CHANGES:
///
/// - a `poolChanged` of the market arrived ([`take`]);
/// - the market's picture became live: the first block followed the answer
///   that made it ([`take`]);
/// - the person placed the stop (`place_stop`);
/// - the device's records were read ([`restore`]: another person signed in
///   on the app as it runs, and a view shows their market; at the app's
///   opening no market is held yet);
/// - the person allowed sending by itself (`allow_auto`).
///
/// So a stop that is past its price is never left for the pool's next
/// change, which a quiet pool may be long in making, under a row that says
/// it sells when the price is reached. A market that is not held, or held
/// and not live, is not acted on.
///
/// Each such stop is NOTED (`World::triggered`), once, and nothing more:
/// whether it is sent is the person's switch's to say at this moment, and
/// the host is asked where this is followed up ([`send_reached`]).
fn look(w: &mut World, only: Option<u32>) {
    for stop in &w.stops {
        if only.is_some_and(|market| market != stop.market) {
            continue;
        }
        let Some(open) = w.picture.open.get(&stop.market) else {
            continue;
        };
        if auto::reached_armed(stop, &w.device, open.live(), open.market.x, open.market.y)
            && !w.triggered.contains(&stop.id)
        {
            w.triggered.push(stop.id.clone());
        }
    }
}

/// WHAT [`look`] NOTED IS FOLLOWED UP: AN ARMED STOP'S PRICE IS REACHED. The
/// person's switch decides at this moment, so the host is asked now, once
/// for all of them. On: each fires, and the take the person permitted when
/// they placed it is sent. Off: nothing is changed and nothing is sent; the
/// views are told that these stops ask, and the person's press sends. (Each
/// that fired is out from here on, the ones that wait their turn too.)
async fn send_reached() -> Result<()> {
    let reached = std::mem::take(&mut world().borrow_mut().triggered);
    if reached.is_empty() {
        return Ok(());
    }
    let on = switch().await;
    send_reached_by(reached, on).await
}

/// The stops `reached`, by the person's switch as the host said it at this
/// moment (`on`): asked by [`send_reached`], or by the placing that found
/// its own stop past its price (`place_stop`, which asks once for both).
async fn send_reached_by(reached: Vec<String>, on: bool) -> Result<()> {
    let w = world();
    let fired: Vec<Taking> = {
        let mut w = w.borrow_mut();
        let device = w.device.clone();
        w.stops
            .iter_mut()
            .filter(|stop| reached.contains(&stop.id))
            .filter_map(|stop| auto::fire(stop, &device, on).then(|| Taking::of(&stop.id)))
            .collect()
    };
    for out in fired {
        send_fired(out).await?;
    }
    Ok(())
}

/// A market as an answer just made it takes the place of the one held. It
/// has none of that one's series and heard nothing for the series reads
/// that are out: it is another market to them ([`SeriesRead`]).
fn opened(w: &mut World, market: u32, mut open: picture::Open) {
    w.opened += 1;
    open.made = w.opened;
    w.picture.open.insert(market, open);
}

/// A subscription ended. `no-place`: the node answered and does not
/// follow: what is held stands as a snapshot, "not live". Anything else
/// (a reset, a gap, a lost or slow socket): what is held is stale until
/// the new answer replaces it.
fn ended(part: &Part, why: &str) {
    let w = world();
    let mut w = w.borrow_mut();
    match part {
        Part::Base => {
            if let Some(base) = &mut w.picture.base {
                base.followed = false;
            }
        }
        Part::Open(market) => {
            if let Some(open) = w.picture.open.get_mut(market) {
                open.followed = false;
            }
        }
        Part::Mine(_) => {
            if let Some(mine) = &mut w.picture.mine {
                mine.followed = false;
            }
            if why == kind::RESET {
                // A fork: of the history only what is final stands.
                w.history.reset();
                w.lines.reset();
                // (A hand-over heard on the fork that is gone was not made.)
                w.handed.clear();
            }
        }
    }
}

/// A query of the service, read at `at_least` or later: the body and the
/// block it was read at.
async fn read(text: String, at_least: u32) -> Result<(Vec<u8>, u32)> {
    let stamped = match at_least {
        0 => host::read(text).await?,
        block => host::read_at(text, block).await?,
    };
    let block = stamped.block.map_or(at_least, |b| b.number);
    Ok((stamped.body, block))
}

/// What a part needs after it heard something, each caused by what it
/// heard and by nothing else: a deeper page of the book, the further pages
/// of the person's orders.
async fn after(part: &Part) -> Result<()> {
    let w = world();
    match part {
        Part::Base => {
            // A market that is new has tokens the wallet was not asked about.
            held_watch(false);
        }
        Part::Open(market) => {
            for side in [0u8, 1] {
                let due = w.borrow().picture.open.get(market).and_then(|o| {
                    o.sides[side as usize].runs_dry(o.max_levels).then(|| {
                        (
                            o.sides[side as usize].worst(side),
                            o.block,
                            picture::book_kept(o.max_levels),
                        )
                    })
                });
                let Some((worst, block, kept)) = due else {
                    continue;
                };
                let Some(worst) = worst else {
                    // Nothing is held: the side is read from its start.
                    let (body, at) = read(wire::open_query(*market, kept), block).await?;
                    if let (Some(fresh), Some(open)) = (
                        wire::open(&body, at).map_err(Error::new)?,
                        w.borrow_mut().picture.open.get_mut(market),
                    ) {
                        open.sides[side as usize] = fresh.sides[side as usize].clone();
                    }
                    continue;
                };
                let (body, _) = read(wire::book_query(*market, side, worst, kept), block).await?;
                let (levels, more) = wire::book_page(&body).map_err(Error::new)?;
                if let Some(open) = w.borrow_mut().picture.open.get_mut(market) {
                    open.sides[side as usize].page(levels, more);
                }
            }
            // (The armed stops the pool has reached, as `take` looked at them: followed up now.)
            send_reached().await?;
        }
        Part::Mine(user) => {
            // The further pages of the orders (the subscription's answer has the first hundred).
            loop {
                let next = w.borrow_mut().orders_after.take();
                let Some(after) = next else { break };
                let block = w.borrow().picture.mine.as_ref().map_or(0, |m| m.block);
                let (body, _) = read(wire::orders_query(*user, &after), block).await?;
                let (rows, more) = wire::orders_page(&body).map_err(Error::new)?;
                let mut w = w.borrow_mut();
                if let Some(mine) = &mut w.picture.mine {
                    for row in rows {
                        if !mine.orders.contains_key(&row.id) {
                            mine.put(row);
                        }
                    }
                }
                w.orders_after = more;
            }
            // A FORCED COVER OF A TOKEN THE PERSON OWES WAS HEARD OF (event 13, which names no account): what
            // they owe is read again, as of the block that said it. One read for each such event that their
            // own event 10 did not follow; nothing is read for any other block, and no clock reads.
            loop {
                let due = w
                    .borrow()
                    .picture
                    .mine
                    .as_ref()
                    .filter(|m| m.user == *user && !m.stale.is_empty())
                    .map(|m| m.block);
                let Some(block) = due else { break };
                let (body, _) = read(wire::owed_query(*user), block).await?;
                let rows = wire::owed(&body).map_err(Error::new)?;
                let mut w = w.borrow_mut();
                if let Some(mine) = w.picture.mine.as_mut().filter(|m| m.user == *user) {
                    mine.read_again(rows);
                }
            }
            let bound = std::mem::take(&mut w.borrow_mut().bound);
            for (key, order) in bound {
                let record = w.borrow().expiries.get(&order).cloned();
                if let Some(record) = record {
                    Table::<Expiry>::new().put(&record).await?;
                }
                Table::<Unbound>::new().erase(&key).await?;
            }
            // The picture changed: what is due is looked at (nothing is read).
            due(false).await?;
        }
    }
    Ok(())
}

/// Follows ONE opening of the subscription, for as long as it lasts and
/// stands: its answer replaces every part it names, its events are folded
/// into each.
///
/// WHEN THE SUBSCRIPTION ENDS, NOTHING IS ASKED AGAIN FROM HERE: no pause,
/// no retry, no second subscription. What is held stands, not followed
/// ("not live"), or a part has failed in the words it ended with; and it is
/// subscribed to again by the person's press (`refresh`), their next
/// applied action, or a view opening a query ([`again`]) and by nothing
/// else (live.md R-F; the owner's rule: no timer re-reads or re-asks).
async fn follow(named: Vec<Part>, sub: Sub) -> Result<()> {
    let service = AccountNumber::from_exact(api::SERVICE)
        .map_err(|_| Error::new("no such service"))?
        .value;
    let mut gone = sub.gone.wait();
    let texts: Vec<(String, String)> = named
        .iter()
        .map(|part| (part.name(), part.query()))
        .collect();
    let mut updates = host::subscribe(wire::union_query(&texts));
    let mut heard = false;
    loop {
        let item = poll_fn(|cx| {
            if Pin::new(&mut gone).poll(cx).is_ready() {
                return Poll::Ready(None);
            }
            let mut next = updates.next();
            Pin::new(&mut next).poll(cx).map(Some)
        })
        .await;
        // Replaced by a newer opening: the stream is dropped here, which says so.
        let Some(item) = item else { return Ok(()) };
        // The parts this opening names and that are still in use. None: a newer opening stands.
        let Some(parts) = standing(&sub) else {
            return Ok(());
        };
        match item {
            Some(Ok(update)) => {
                heard = true;
                let mut answer = update.answer.as_deref().map(wire::parts);
                for part in &parts {
                    let own = match &mut answer {
                        None => Ok(None),
                        Some(Ok(all)) => all.body(&part.name(), part.root()).map(Some),
                        Some(Err(why)) => Err(why.clone()),
                    };
                    let said = own.and_then(|answer| {
                        take(
                            part,
                            &host::Update {
                                block: update.block,
                                answer,
                                events: update.events.clone(),
                                time: update.time,
                            },
                            service,
                        )
                    });
                    if let Err(why) = said {
                        world().borrow_mut().failed.insert(part.want(), why);
                    }
                }
                SAID.with(Signal::notify_all);
                announce();
                for part in &parts {
                    // (A market there is not has nothing to follow.)
                    if matches!(part, Part::Open(market) if world().borrow().failed.contains_key(&Want::Open(*market)))
                    {
                        continue;
                    }
                    if let Err(error) = after(part).await {
                        pcp::log(&format!("ex: {part:?}: {}", error.message()));
                    }
                }
                // Newer history (the person's own event; a later block than lines that came too early were
                // answered at), if a view shows it; else when one next does. (On its own: the walk reads page after
                // page, and the one subscription's next events, of every part, are not kept waiting for it.)
                walk_if_shown(names::me());
                announce();
            }
            Some(Err(error)) => {
                for part in &parts {
                    ended(part, error.kind());
                    if !heard && error.kind() != kind::NO_PLACE {
                        world()
                            .borrow_mut()
                            .failed
                            .insert(part.want(), error.text().to_string());
                    }
                }
                break;
            }
            None => {
                parts.iter().for_each(|part| ended(part, kind::LOST));
                break;
            }
        }
    }
    freed(&sub);
    SAID.with(Signal::notify_all);
    announce();
    Ok(())
}

/// The parts the opening names that are still in use. None: it does not stand any more.
fn standing(sub: &Sub) -> Option<Vec<Part>> {
    SUBS.with(|s| {
        s.borrow()
            .sub
            .as_ref()
            .filter(|(held, _)| Rc::ptr_eq(&held.own, &sub.own))
            .map(|(_, named)| named.clone())
    })
}

/// The subscription's place, if `sub` still has it: free for the next opening.
fn freed(sub: &Sub) {
    SUBS.with(|s| {
        let mut s = s.borrow_mut();
        if s.sub
            .as_ref()
            .is_some_and(|(held, _)| Rc::ptr_eq(&held.own, &sub.own))
        {
            s.sub = None;
        }
    });
}

/// The parts are in use. If the subscription that stands names them all,
/// nothing is opened; else THE ONE SUBSCRIPTION IS OPENED ANEW, naming
/// every part in use, and the one before it is let go of (the host ends it
/// in any case). True: opened.
fn start(parts: &[Part]) -> bool {
    open(parts, false)
}

/// [`start`]; `anew`: opened though the subscription that stands names the
/// parts (a part of it could not be read: [`again`]).
fn open(parts: &[Part], anew: bool) -> bool {
    let opened = SUBS.with(|s| {
        let mut s = s.borrow_mut();
        let s = &mut *s;
        for part in parts {
            if let Part::Mine(user) = part {
                // Another person's part is no part any more.
                let others = |p: &Part| !matches!(p, Part::Mine(of) if of != user);
                s.parts.retain(others);
                if let Some((_, named)) = &mut s.sub {
                    named.retain(others);
                }
            }
            if !s.parts.contains(part) {
                s.parts.push(part.clone());
            }
        }
        if !anew
            && s.sub
                .as_ref()
                .is_some_and(|(_, named)| parts.iter().all(|part| named.contains(part)))
        {
            return None;
        }
        if let Some((old, _)) = s.sub.take() {
            old.gone.notify_all();
        }
        let sub = Sub::new();
        s.sub = Some((sub.clone(), s.parts.clone()));
        Some((s.parts.clone(), sub))
    });
    match opened {
        Some((named, sub)) => {
            pcp::spawn(follow(named, sub));
            true
        }
        None => false,
    }
}

/// The parts are subscribed to (if they were not) and each has said something.
async fn subscribed(parts: &[Part]) -> Result<()> {
    start(parts);
    loop {
        let said = SAID.with(Signal::wait);
        let w = world();
        let held = {
            let w = w.borrow();
            parts.iter().all(|part| {
                w.failed.contains_key(&part.want())
                    || match part {
                        Part::Base => w.picture.base.is_some(),
                        Part::Open(market) => w.picture.open.contains_key(market),
                        Part::Mine(user) => {
                            w.picture.mine.as_ref().is_some_and(|m| m.user == *user)
                        }
                    }
            })
        };
        if held {
            return Ok(());
        }
        said.await;
    }
}

/// A part is in use no more: the subscription that stands is left as it
/// is, the part's events are not folded, and the next opening does not
/// name it.
fn dropped(gone: impl Fn(&Part) -> bool) {
    SUBS.with(|s| {
        let mut s = s.borrow_mut();
        s.parts.retain(|part| !gone(part));
        if let Some((_, named)) = &mut s.sub {
            named.retain(|part| !gone(part));
        }
    });
}

/// An open market nobody selects any more is let go of.
fn let_go(market: u32) {
    dropped(|part| *part == Part::Open(market));
    let w = world();
    let mut w = w.borrow_mut();
    w.picture.open.remove(&market);
    w.failed.remove(&Want::Open(market));
}

/// A SUBSCRIPTION THAT ENDED IS ASKED FOR AGAIN, here and nowhere else:
/// when the person presses Refresh, when an action of their own was
/// applied, and when a view opens a query (a navigation). If a part is
/// held and not followed and no subscription stands, ONE is opened, naming
/// every part in use: its answer replaces what is held, and where the node
/// follows it the parts are live again. What ended before it said anything
/// is asked for again by the queries that want it. A subscription that
/// stands is not touched, BUT WHERE A PART IT NAMES COULD NOT BE READ (the
/// node refused that part's answer: a session it no longer knew): nothing
/// of a subscription that stands would ever say that part again, so the
/// one subscription is opened anew, naming every part in use.
fn again() {
    let w = world();
    let parts: Vec<Part> = {
        let mut w = w.borrow_mut();
        let unread: Vec<Part> = SUBS.with(|s| {
            let s = s.borrow();
            let named = s.sub.as_ref().map(|(_, named)| named.as_slice());
            named
                .unwrap_or_default()
                .iter()
                .filter(|part| {
                    w.failed
                        .get(&part.want())
                        .is_some_and(|why| why != "no market")
                })
                .cloned()
                .collect()
        });
        w.failed.retain(|_, why| why == "no market");
        if !unread.is_empty() {
            drop(w);
            open(&unread, true);
            return again_wallet();
        }
        let p = &w.picture;
        let mut parts = Vec::new();
        if p.base.as_ref().is_some_and(|b| !b.followed) {
            parts.push(Part::Base);
        }
        parts.extend(
            p.open
                .iter()
                .filter(|(_, o)| !o.followed)
                .map(|(market, _)| Part::Open(*market)),
        );
        parts.extend(
            p.mine
                .as_ref()
                .filter(|m| !m.followed)
                .map(|m| Part::Mine(m.user)),
        );
        parts
    };
    if !parts.is_empty() {
        start(&parts);
    }
    again_wallet();
}

/// [`again`], of what the wallet says.
fn again_wallet() {
    let w = world();
    // The wallet's query, if it ended or could not say: asked again, once.
    let held = {
        let w = w.borrow();
        w.held.wanted && !w.held.fresh && (!w.held.open || w.held.failed.is_some())
    };
    if held {
        held_watch(true);
    }
    // And its query for what is in the wallet, the same.
    let purse = {
        let w = w.borrow();
        !w.purse.wanted.is_empty() && !w.purse.fresh && (!w.purse.open || w.purse.failed.is_some())
    };
    if purse {
        purse_watch(true);
    }
    announce();
}

/// THE PERSON'S PRESS, OR THEIR OWN APPLIED ACTION: every part that is held
/// and not followed is read again, once (live.md R-F): the host may hold
/// the subscription asked for again ([`again`]) until the node has a place,
/// and what the person just did or asked for is to be seen now. A part
/// that is followed is not touched: its events say what changed.
async fn read_again() -> Result<()> {
    let w = world();
    let (base, open, mine) = {
        let w = w.borrow();
        (
            w.picture.base.as_ref().is_some_and(|b| !b.followed),
            w.picture
                .open
                .iter()
                .filter(|(_, o)| !o.followed)
                .map(|(m, _)| *m)
                .collect::<Vec<_>>(),
            w.picture
                .mine
                .as_ref()
                .filter(|m| !m.followed)
                .map(|m| m.user),
        )
    };
    // (A part its new subscription answered meanwhile is followed: the read does not replace it.)
    if base {
        let (body, block) = read(wire::base_query(), 0).await?;
        let fresh = wire::base(&body, block).map_err(Error::new)?;
        let mut w = w.borrow_mut();
        if w.picture.base.as_ref().is_none_or(|b| !b.followed) {
            w.picture.base = Some(picture::Base {
                followed: false,
                ..fresh
            });
        }
    }
    for market in open {
        let kept = picture::book_kept(w.borrow().picture.max_levels());
        let (body, block) = read(wire::open_query(market, kept), 0).await?;
        if let Some(fresh) = wire::open(&body, block).map_err(Error::new)? {
            let mut w = w.borrow_mut();
            if w.picture.open.get(&market).is_some_and(|o| !o.followed) {
                opened(
                    &mut w,
                    market,
                    picture::Open {
                        followed: false,
                        ..fresh
                    },
                );
            }
        }
    }
    if let Some(user) = mine {
        let (body, block) = read(wire::mine_query(user), 0).await?;
        let (fresh, _) = wire::mine(&body, block, user).map_err(Error::new)?;
        let mut w = w.borrow_mut();
        if w.picture
            .mine
            .as_ref()
            .is_some_and(|m| !m.followed && m.user == user)
        {
            w.picture.mine = Some(picture::Mine {
                followed: false,
                ..fresh
            });
        }
    }
    // The balances, where the wallet does not follow them: its query is opened anew, which reads them.
    let held = {
        let w = w.borrow();
        w.held.wanted && !w.held.fresh && !w.held.followed
    };
    if held {
        held_watch(true);
    }
    // What is in the wallet, the same.
    let purse = {
        let w = w.borrow();
        !w.purse.asked.is_empty() && !w.purse.fresh && !w.purse.followed
    };
    if purse {
        purse_watch(true);
    }
    announce();
    Ok(())
}

// ------------------------------------------------------ the person's balances

/// The tokens the wallet is asked about: those a view named, then those of
/// the markets known; at most the wallet's hundred.
fn held_tokens(w: &World) -> Vec<u32> {
    let mut tokens: Vec<u32> = w
        .held
        .extra
        .iter()
        .copied()
        .take(seam_held::MAX_TOKENS)
        .collect();
    for token in mine_tokens(&w.picture) {
        if !tokens.contains(&token) && tokens.len() < seam_held::MAX_TOKENS {
            tokens.push(token);
        }
    }
    tokens
}

/// THE ONE LIVE QUERY ON THE WALLET'S PLUGIN: `heldBy` of [`held_tokens`],
/// kept open from when a view first selects the person's balances. It is
/// opened anew (the one before is withdrawn) when the tokens to ask about
/// change, and with `again` (the query ended or could not say, or the
/// wallet does not follow the rows and the person acted or pressed: a
/// query newly opened is read by the wallet). Nothing here waits or asks
/// on a clock: every answer is the wallet's own doing.
fn held_watch(again: bool) {
    let user = names::me();
    let w = world();
    let (tokens, request) = {
        let mut w = w.borrow_mut();
        if !w.held.wanted || user == 0 {
            return;
        }
        let tokens = held_tokens(&w);
        // Opened: the first time; when the tokens to ask a query that STANDS about changed; and `again`.
        // (A query that ended is not asked for again from here: only by `again`.)
        let first = !w.held.open && w.held.asked.is_empty();
        let changed = w.held.open && w.held.asked != tokens;
        if !(again || first || changed) {
            return;
        }
        if tokens.is_empty() {
            // No market is known and no token was named: there is nothing to ask, and nothing is held.
            HELD_WATCH.with(|h| h.borrow_mut().take());
            w.held = Held {
                wanted: true,
                heard: true,
                followed: true,
                ..Held::default()
            };
            return;
        }
        let request = match seam_held::request(&tokens) {
            Ok(request) => request,
            Err(why) => {
                w.held.failed = Some(why);
                return;
            }
        };
        if !w.held.heard {
            w.held.followed = true;
        }
        w.held.asked = tokens.clone();
        w.held.open = true;
        w.held.fresh = true;
        w.held.failed = None;
        (tokens, request)
    };
    let watch = pcp::live::watch(api::WALLET, request, move |item| {
        held_said(&tokens, user, item)
    });
    HELD_WATCH.with(|h| *h.borrow_mut() = Some(watch));
}

/// What the wallet's query said: the rows of `asked` replace what was held
/// of the person's exchange balances. A query that ended, or a field that
/// failed, leaves what was held standing, not followed, and says why.
fn held_said(asked: &[u32], user: u64, item: Result<Live>) {
    let w = world();
    // The block the wallet's answer is as of.
    let block = item.as_ref().map_or(0, |live| live.block);
    let moved = {
        let mut w = w.borrow_mut();
        let held = &mut w.held;
        held.fresh = false;
        let moved = match item {
            Err(error) => {
                held.open = false;
                held.followed = false;
                held.failed = Some(error.text().to_string());
                false
            }
            Ok(live) => match seam_held::read(&live.answer) {
                // Not read yet: the wallet answers again when it has.
                Ok(None) => false,
                Ok(Some(rows)) => {
                    // (A token that was not asked before is not a balance that moved.)
                    // (A margin account's row is of a token that was asked, or it is not said.)
                    let moved = held
                        .answered
                        .iter()
                        .any(|token| held.spot.get(token) != rows.spot.get(token))
                        || held
                            .margin
                            .iter()
                            .any(|(at, amount)| rows.margin.get(at) != Some(amount))
                        || rows.margin.iter().any(|(at, _)| {
                            held.answered.contains(&at.1) && !held.margin.contains_key(at)
                        });
                    held.answered = asked.iter().copied().collect();
                    held.spot = rows.spot;
                    held.margin = rows.margin;
                    held.heard = true;
                    held.block = live.block;
                    held.followed = live.followed;
                    held.failed = None;
                    moved
                }
                Err(why) => {
                    held.followed = false;
                    held.failed = Some(why);
                    false
                }
            },
        };
        if moved {
            // Something moved the person's balance (on any device): newer history may exist. (A trade's line
            // is in an answer as of the block the wallet speaks of.)
            w.history.due = true;
            w.lines.note(block, None);
        }
        moved
    };
    if moved {
        walk_if_shown(user);
    }
    announce();
}

// ------------------------------------------------------ the wallet

fn tokens_plugin() -> wallet::api::Proxy<Remote> {
    wallet::api::Proxy(Remote::new(api::WALLET))
}

fn decimal(units: u64, precision: u8) -> String {
    let p = precision as usize;
    if p == 0 {
        return units.to_string();
    }
    let digits = format!("{units:0width$}", width = p + 1);
    format!(
        "{}.{}",
        &digits[..digits.len() - p],
        &digits[digits.len() - p..]
    )
}

async fn token_meta(token: u32) -> Result<TokenMeta> {
    if let Some(meta) = world().borrow().tokens.get(&token).cloned() {
        return Ok(meta);
    }
    let meta = match tokens_plugin().token(token).await? {
        Some(info) => TokenMeta {
            name: (!info.label.is_empty()).then_some(info.label),
            precision: info.precision,
            listable: info.unrecallable
                && info.unfreezable
                && info.uncancellable
                && info.may_proxy & 3 == 0,
        },
        None => return Err(Error::new("no token")),
    };
    world().borrow_mut().tokens.insert(token, meta.clone());
    Ok(meta)
}

// ------------------------------------------------------ what is in the wallet

/// THE LIVE QUERY ON THE WALLET'S PLUGIN FOR WHAT IS IN THE WALLET:
/// `userBalances` of the tokens a view asked the figure of, kept open from
/// when a view first shows one. THE WALLET'S OWN ANSWER IS THE FIGURE: it
/// says it again whenever its tables say another (a payment through this
/// plugin, one on another device, anything), and by itself when the person
/// lets this app read. No call reads a figure, so none can be read before
/// the wallet heard the block that moved it and then stand for good (met on
/// a node, 2026-12-18: after a market paid in from the wallet the figure of
/// before stayed until the person's next action).
///
/// It is opened anew (the one before is withdrawn) when the tokens to ask
/// about change, and with `again` (the query ended or could not say, or
/// the wallet is not followed and the person acted or pressed). Nothing
/// here waits or asks on a clock.
fn purse_watch(again: bool) {
    let user = names::me();
    let w = world();
    let (tokens, request) = {
        let mut w = w.borrow_mut();
        if user == 0 || w.purse.wanted.is_empty() {
            return;
        }
        let tokens: Vec<u32> = w
            .purse
            .wanted
            .iter()
            .copied()
            .take(seam_purse::MAX_TOKENS)
            .collect();
        // Opened: the first time; when the tokens to ask a query that STANDS about changed; and `again`.
        // (A query that ended is not asked for again from here: only by `again`.)
        let first = !w.purse.open && w.purse.asked.is_empty();
        let changed = w.purse.open && w.purse.asked != tokens;
        if !(again || first || changed) {
            return;
        }
        let request = match seam_purse::request(&tokens) {
            Ok(request) => request,
            Err(why) => {
                w.purse.failed = Some(why);
                return;
            }
        };
        if first {
            w.purse.followed = true;
        }
        w.purse.asked = tokens.clone();
        w.purse.open = true;
        w.purse.fresh = true;
        w.purse.failed = None;
        (tokens, request)
    };
    let watch = pcp::live::watch(api::WALLET, request, move |item| purse_said(&tokens, item));
    PURSE_WATCH.with(|p| *p.borrow_mut() = Some(watch));
}

/// What the wallet's query said: the figures of `asked` replace what was
/// held of what is in the wallet. The person has not let this app read:
/// nothing is held, and that is known. A query that ended, or a field that
/// failed otherwise, leaves what was held standing, not followed, and says
/// why.
fn purse_said(asked: &[u32], item: Result<Live>) {
    let w = world();
    let moved = {
        let mut w = w.borrow_mut();
        let purse = &mut w.purse;
        purse.fresh = false;
        match item {
            Err(error) => {
                purse.open = false;
                purse.followed = false;
                purse.failed = Some(error.text().to_string());
                false
            }
            Ok(live) => match seam_purse::read(asked, &live.answer) {
                // Not read yet: the wallet answers again when it has.
                Ok(seam_purse::Said::NotYet) => false,
                Ok(seam_purse::Said::NotGranted) => {
                    purse.granted = Some(false);
                    purse.own.clear();
                    purse.answered.clear();
                    purse.followed = live.followed;
                    purse.failed = None;
                    false
                }
                Ok(seam_purse::Said::Figures(own)) => {
                    // (A token that was not asked before is not a balance that moved.)
                    let moved = purse.granted == Some(true)
                        && purse
                            .answered
                            .iter()
                            .any(|token| purse.own.get(token) != own.get(token));
                    purse.answered = asked.iter().copied().collect();
                    purse.own = own;
                    purse.granted = Some(true);
                    purse.followed = live.followed;
                    purse.failed = None;
                    moved
                }
                Err(why) => {
                    purse.followed = false;
                    purse.failed = Some(why);
                    false
                }
            },
        }
    };
    // WHICH TOKENS THE WALLET LISTS has no live answer for another app: where a view shows the list, it is
    // read again here, when the wallet's own tables said that something of the person's moved (a token
    // that came into the wallet has a line from now on). Read at the applied action it could be read
    // before the wallet heard the block.
    if moved && LIST_VIEWS.with(Cell::get) > 0 {
        pcp::spawn(async {
            wallet_lists().await;
            announce();
            Ok(())
        });
    }
    announce();
}

/// THE WALLET'S OWN LIST of the person's tokens (`balances_of_user`: the
/// lines of its balance table, its first hundred), under the read grant:
/// WHICH tokens the person has is the wallet's to say, and nothing of the
/// exchange keeps a list of them. How much of each is not taken from it:
/// that is the wallet's live answer ([`purse_watch`]). Not readable (no
/// grant): held as that.
async fn wallet_lists() {
    let listed = match tokens_plugin()
        .balances_of_user(Page::first(pcp::page::MAX_PAGE))
        .await
    {
        Ok(lines) => {
            let mut tokens = Vec::new();
            for line in lines.nodes() {
                // (The token's own facts are the wallet's too: its name, its places, whether a market can be made of it.)
                if token_meta(line.token_id).await.is_ok() {
                    tokens.push(line.token_id);
                }
            }
            Some(tokens)
        }
        Err(_) => None,
    };
    world().borrow_mut().listed = Some(listed);
}

// ------------------------------------------------------ history

/// The history's final records and the reader's state, from the device, once.
async fn history_ready() -> Result<()> {
    if world().borrow().history_ready {
        return Ok(());
    }
    let rows = all::<HistoryRow>().await?;
    let saved = Table::<HistoryState>::new()
        .get(&ONE.to_string())
        .await?
        .map(|s| s.saved)
        .unwrap_or_default();
    let w = world();
    let mut w = w.borrow_mut();
    if !w.history_ready {
        w.history = history::Reader::restored(rows.into_iter().map(|r| r.entry).collect(), saved);
        w.history_ready = true;
    }
    Ok(())
}

/// The history's page is out. If the task ends before it came (the view
/// let go of its query: see [`Reading`]), the walk is interrupted where it
/// stood, as when the host fails the page: the next asking goes on from
/// there, and is not told for ever that a page is under way.
struct PageOut(bool);

impl Drop for PageOut {
    fn drop(&mut self) {
        if self.0 {
            let _ = WORLD.try_with(|w| w.try_borrow_mut().map(|mut w| w.history.failed()));
            let _ = CHANGED.try_with(Signal::notify_all);
        }
    }
}

async fn history_page(user: u64, ask: history::Ask) -> Result<()> {
    let w = world();
    let mut out = PageOut(true);
    let answer = read(wire::transfers_query(user, ask.before()), 0).await;
    // (It came, or the host failed it: the lines below say which.)
    out.0 = false;
    let page = match answer.and_then(|(body, _)| wire::transfers(&body).map_err(Error::new)) {
        Ok(page) => page,
        Err(error) => {
            // Interrupted: the reader keeps where it stood.
            w.borrow_mut().history.failed();
            return Err(error);
        }
    };
    let rows = page
        .rows
        .iter()
        .map(|t| memo::decode(t, user, names::ex()))
        .collect();
    let changed = w
        .borrow_mut()
        .history
        .page(rows, page.up_to, page.more, now_s());
    for entry in changed.keep {
        Table::<HistoryRow>::new()
            .put(&HistoryRow {
                seq: entry.seq,
                entry,
            })
            .await?;
    }
    if changed.saved {
        let saved = w.borrow().history.saved.clone();
        Table::<HistoryState>::new()
            .put(&HistoryState {
                key: ONE.into(),
                saved,
            })
            .await?;
    }
    announce();
    Ok(())
}

/// A read of the person's own lines is out. If the task ends before it
/// came, it is due as it was (see [`PageOut`]).
struct LinesOut(bool);

impl Drop for LinesOut {
    fn drop(&mut self) {
        if self.0 {
            let _ = WORLD.try_with(|w| w.try_borrow_mut().map(|mut w| w.lines.failed()));
            let _ = CHANGED.try_with(Signal::notify_all);
        }
    }
}

/// ONE READ OF THE PERSON'S OWN LINES (`me.history`): asked as of the
/// block the reader names (the block of the person's action, where one
/// began it: an answer as of that block has its line), and with the newest
/// lines how the index stands in that action's market.
async fn lines_page(user: u64, ask: history::LineAsk) -> Result<()> {
    let w = world();
    let mut out = LinesOut(true);
    let text = wire::lines_query(user, history::LINES_PAGE, ask.before, ask.market);
    let answer = read(text, ask.at).await;
    // (It came, or the host failed it: the lines below say which.)
    out.0 = false;
    let read = answer.and_then(|(body, block)| {
        wire::lines(&body)
            .map(|(lines, stand)| (lines, stand, block))
            .map_err(Error::new)
    });
    let (lines, stand, block) = match read {
        Ok(read) => read,
        Err(error) => {
            w.borrow_mut().lines.failed();
            return Err(error);
        }
    };
    w.borrow_mut().lines.page(lines, block, stand, now_s());
    announce();
    Ok(())
}

/// WHAT OF THE HISTORY IS DUE IS READ: the person's own lines from the
/// newest down to what is held, and of their transfers the walk back from
/// the newest record to what is held (and first, an interrupted walk's
/// gap). Each read is asked for when the one before it came: nothing waits
/// on a clock. One that fails does not keep the other from being read.
async fn walk(user: u64) -> Result<()> {
    let transfers = walk_transfers(user).await;
    let lines = walk_lines(user).await;
    transfers.and(lines)
}

async fn walk_transfers(user: u64) -> Result<()> {
    loop {
        let ask = world().borrow_mut().history.next();
        let Some(ask) = ask else { return Ok(()) };
        history_page(user, ask).await?;
    }
}

async fn walk_lines(user: u64) -> Result<()> {
    loop {
        let ask = world().borrow_mut().lines.next();
        let Some(ask) = ask else { return Ok(()) };
        lines_page(user, ask).await?;
    }
}

/// THE HISTORY IS READ FROM HERE, beside the views, when something says it
/// has more (the person's own event; the wallet's word that a balance
/// moved; the person's own applied action; a later block than lines that
/// came too early were answered at), and only if a view shows the history: else
/// what is due is read when a view next opens it (`Want::History`). These,
/// the person's Refresh and a view's own asking are every place a read of
/// the history begins: no clock begins one.
fn walk_if_shown(user: u64) {
    if HISTORY_VIEWS.with(Cell::get) == 0 {
        return;
    }
    // (A read that is out is not walked beside: the walk it belongs to, or the view that waits for it, goes
    // on with what is due.)
    let due = {
        let w = world();
        let w = w.borrow();
        w.history_ready
            && (w.history.due || w.lines.due.is_some())
            && w.history.asked.is_none()
            && w.lines.asked.is_none()
    };
    if due {
        walk_beside(user);
    }
}

/// The walk for newer records, begun BESIDE the views ([`walk_if_shown`])
/// and not waited for by what began it. What it could not read is the history's failure, exactly
/// as for a query that waited for the walk itself: a history that is shown
/// does not go on saying what it held (nothing, on a new device) when the
/// node could not be asked. A walk that came through leaves no failure.
fn walk_beside(user: u64) {
    pcp::spawn(async move {
        let walked = walk(user).await;
        {
            let w = world();
            let mut w = w.borrow_mut();
            match &walked {
                Ok(()) => w.failed.remove(&Want::History),
                Err(error) => w.failed.insert(Want::History, error.text().to_string()),
            };
        }
        announce();
        Ok(())
    });
}

// ------------------------------------------------------ navigation

fn closed_key(want: &Want) -> Option<String> {
    Some(match want {
        Want::Trades(market, before) => format!("t/{market}/{before}"),
        Want::Candles(market, interval, Some(before)) => format!("c/{market}/{interval}/{before}"),
        Want::Points(market, interval, Some(before)) => format!("p/{market}/{interval}/{before}"),
        _ => return None,
    })
}

/// A page of closed records, read by `rows`: from the device if it was
/// ever read, else from the node, once, and then kept.
///
/// A PAGE KEPT ON THE DEVICE THAT IS NO ANSWER ANY MORE (it was kept under
/// an earlier form of the read) is dropped and asked of the node again,
/// ONCE. What the node then says is the answer: a page that can be read
/// is kept in the other's place; one that cannot is the query's failure,
/// and nothing is kept of it. Nothing is asked a second time here: the
/// failure stands until the person or a navigation asks again.
async fn closed_page<T>(
    want: &Want,
    text: String,
    rows: fn(&[u8]) -> std::result::Result<T, String>,
) -> Result<T> {
    let key = closed_key(want).expect("a page of closed records");
    let kept = Table::<ClosedPage>::new();
    if let Some(page) = kept.get(&key).await? {
        if let Ok(page) = rows(&page.body) {
            return Ok(page);
        }
        kept.erase(&key).await?;
    }
    let (body, _) = read(text, 0).await?;
    let page = rows(&body).map_err(Error::new)?;
    kept.put(&ClosedPage { key, body }).await?;
    Ok(page)
}

/// The parts of the subscription that hold what is wanted. (The person's
/// part goes with the list: the tokens the wallet is asked about are the
/// markets'.)
fn parts_of(want: &Want, user: u64) -> Vec<Part> {
    match want {
        Want::Base | Want::Held(_) => vec![Part::Base],
        Want::Open(market) => vec![Part::Open(*market)],
        Want::Mine => vec![Part::Base, Part::Mine(user)],
        _ => Vec::new(),
    }
}

/// Has the plugin hold what a query selects (the navigation).
async fn hold(want: &Want, user: u64) -> Result<()> {
    let w = world();
    match want {
        Want::Base | Want::Open(_) | Want::Mine => subscribed(&parts_of(want, user)).await?,
        Want::MarketsAfter(after) => {
            let (body, _) = read(wire::markets_query(*after), 0).await?;
            let (rows, more) = wire::markets(&body).map_err(Error::new)?;
            if let Some(base) = &mut w.borrow_mut().picture.base {
                for row in rows {
                    base.markets.entry(row.id).or_insert(row);
                }
                base.more = more;
            }
        }
        Want::Held(token) => {
            // The markets' tokens are asked along: the list first.
            subscribed(&[Part::Base]).await?;
            {
                let mut w = w.borrow_mut();
                w.held.wanted = true;
                if let Some(token) = token {
                    w.held.extra.insert(*token);
                }
            }
            held_watch(false);
            loop {
                let changed = CHANGED.with(Signal::wait);
                {
                    let w = w.borrow();
                    let said = match token {
                        Some(token) => w.held.answered.contains(token),
                        None => w.held.heard,
                    };
                    if said {
                        break;
                    }
                    if let Some(why) = &w.held.failed {
                        return Err(Error::new(why.clone()));
                    }
                    if token.is_some_and(|token| !w.held.asked.contains(&token)) {
                        return Err(Error::new(
                            "the balances of at most 100 tokens are read at a time",
                        ));
                    }
                }
                changed.await;
            }
        }
        Want::Candles(market, interval, None) => {
            let out = SeriesRead::of(*market);
            let (body, block) = read(wire::candles_query(*market, *interval, None), 0).await?;
            let rows = wire::candles(&body).map_err(Error::new)?;
            let mut w = w.borrow_mut();
            let w = &mut *w;
            if let Some(open) = out.market(&mut w.picture) {
                if rows.len() < 500 {
                    w.reached.candles.insert((*market, *interval));
                }
                open.candles_read(*interval, rows, block);
            }
        }
        Want::Candles(market, interval, Some(before)) => {
            let rows = closed_page(
                want,
                wire::candles_query(*market, *interval, Some(*before)),
                wire::candles,
            )
            .await?;
            let mut w = w.borrow_mut();
            if rows.len() < 500 {
                w.reached.candles.insert((*market, *interval));
            }
            if let Some(series) = w
                .picture
                .open
                .get_mut(market)
                .and_then(|o| o.candles.get_mut(interval))
            {
                for row in rows {
                    series.entry(row.start).or_insert(row);
                }
            }
        }
        Want::Points(market, interval, None) => {
            let out = SeriesRead::of(*market);
            let (body, block) = read(wire::points_query(*market, *interval, None), 0).await?;
            let rows = wire::points(&body).map_err(Error::new)?;
            let mut w = w.borrow_mut();
            let w = &mut *w;
            if let Some(open) = out.market(&mut w.picture) {
                if rows.len() < 500 {
                    w.reached.points.insert((*market, *interval));
                }
                open.points_read(*interval, rows, block);
            }
        }
        Want::Points(market, interval, Some(before)) => {
            let rows = closed_page(
                want,
                wire::points_query(*market, *interval, Some(*before)),
                wire::points,
            )
            .await?;
            let mut w = w.borrow_mut();
            if rows.len() < 500 {
                w.reached.points.insert((*market, *interval));
            }
            if let Some(series) = w
                .picture
                .open
                .get_mut(market)
                .and_then(|o| o.points.get_mut(interval))
            {
                for row in rows {
                    series.entry(row.start).or_insert(row);
                }
            }
        }
        Want::Trades(market, before) => {
            let rows =
                closed_page(want, wire::trades_query(*market, *before), wire::trades).await?;
            let mut w = w.borrow_mut();
            if rows.len() < 100 {
                w.reached.trades.insert(*market);
            }
            if let Some(open) = w.picture.open.get_mut(market) {
                for row in rows {
                    open.tape.entry(row.seq).or_insert(row);
                }
            }
        }
        Want::History => {
            history_ready().await?;
            // A page that somebody else asked for is out (the walk begun beside the views; the person's own
            // action): its answer is waited for, and then what is still due is walked.
            let mut waited = false;
            loop {
                let changed = CHANGED.with(Signal::wait);
                let out = {
                    let w = w.borrow();
                    w.history.asked.is_some() || w.lines.asked.is_some()
                };
                if !out {
                    break;
                }
                waited = true;
                changed.await;
            }
            // (What that walk could not read is the failure: it is not asked for again to say so.)
            let failed = w.borrow().failed.get(&Want::History).cloned();
            if let (true, Some(why)) = (waited, failed) {
                return Err(Error::new(why));
            }
            walk(user).await?;
        }
        Want::HistoryOlder(_) => {
            let ask = w.borrow_mut().history.older();
            if let Some(ask) = ask {
                history_page(user, ask).await?;
            }
        }
        Want::Token(token) => {
            token_meta(*token).await?;
        }
        Want::Wallet(token) => {
            w.borrow_mut().purse.wanted.insert(*token);
            purse_watch(false);
            // The wallet's own answer is waited for: its figure of this token, or that this app may not read.
            loop {
                let changed = CHANGED.with(Signal::wait);
                {
                    let w = w.borrow();
                    if w.purse.said(*token) {
                        break;
                    }
                    if let Some(why) = &w.purse.failed {
                        return Err(Error::new(why.clone()));
                    }
                    if !w.purse.asked.contains(token) {
                        return Err(Error::new(
                            "the balances of at most 100 tokens are read at a time",
                        ));
                    }
                }
                changed.await;
            }
        }
        Want::WalletList => wallet_lists().await,
    }
    Ok(())
}

/// What one open live query selects: counted, so that a market nobody
/// selects is let go of and the history is walked only while it is shown.
#[derive(Default)]
struct Selects {
    markets: BTreeSet<u32>,
    history: bool,
    /// Pages of older history this query already had read.
    older: BTreeSet<u64>,
    /// The wallet's list was read for this query: it shows the list ([`LIST_VIEWS`]).
    listed: bool,
}

impl Selects {
    fn set(&mut self, markets: BTreeSet<u32>, history: bool) {
        INTEREST.with(|i| {
            let mut i = i.borrow_mut();
            for market in &markets {
                *i.entry(*market).or_default() += 1;
            }
            for market in &self.markets {
                let left = i.get_mut(market).map(|n| {
                    *n -= 1;
                    *n
                });
                if left == Some(0) {
                    i.remove(market);
                    let_go(*market);
                }
            }
        });
        HISTORY_VIEWS.with(|h| h.set(h.get() + history as usize - self.history as usize));
        self.markets = markets;
        self.history = history;
    }
}

impl Drop for Selects {
    fn drop(&mut self) {
        // (When the module itself ends, what it held is gone already.)
        let alive = INTEREST.try_with(|_| ()).is_ok()
            && SUBS.try_with(|_| ()).is_ok()
            && WORLD.try_with(|_| ()).is_ok()
            && HISTORY_VIEWS.try_with(|_| ()).is_ok();
        if !alive {
            return;
        }
        self.set(BTreeSet::new(), false);
        if self.listed {
            let _ = LIST_VIEWS.try_with(|l| l.set(l.get().saturating_sub(1)));
        }
    }
}

/// The rounds of one answer in which what the query wants is held (each
/// round may want what the one before made known: a market, then its
/// tokens, then their balances). What is wanted after them is held in the
/// next answer.
const ROUNDS: u32 = 12;
/// The words of what was held in every round and is wanted still.
const NOT_HELD: &str = "could not be read";

/// One answer of a live query: the query run over what is held, after
/// what it selects was held if it was not.
async fn evaluate(query: &[u8], selects: &mut Selects) -> Result<Live> {
    restore().await?;
    let w = world();
    let mut round = 0;
    // (In how many rounds of this answer each want was held, and held without a failure.)
    let mut held_in: BTreeMap<Want, u32> = BTreeMap::new();
    loop {
        // (Taken before the query is run: a change that is announced from here on is not missed below.)
        let changed = CHANGED.with(Signal::wait);
        let user = names::me();
        let now = now_s();
        {
            // The turn of the day goes by the chain's time, as far as it was heard.
            let mut w = w.borrow_mut();
            let chain = w.picture.chain_time();
            if chain > 0 {
                w.picture.roll(chain);
            }
        }
        let root = Root::new(user, now, w.clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let touched = root.touched.take();
        let mut wants: Vec<Want> = root.wants.take().into_iter().collect();
        // One page of older history for one asking: a short page does not walk the whole history.
        wants.retain(|want| match want {
            Want::HistoryOlder(bottom) => selects.older.insert(*bottom),
            _ => true,
        });
        // THE WALLET'S LIST IS READ ONCE FOR EACH QUERY THAT SELECTS IT, when the query is opened (a navigation):
        // the wallet sends no event of it, and a list read for an earlier view does not have a token the
        // person got since. After that it is answered from what is held (and read again when the wallet says
        // that what is in the wallet moved, and by the read grant given).
        if touched.listed && !std::mem::replace(&mut selects.listed, true) {
            LIST_VIEWS.with(|l| l.set(l.get() + 1));
            if !wants.contains(&Want::WalletList) {
                wants.push(Want::WalletList);
            }
        }
        selects.set(touched.markets, touched.history);
        round += 1;
        // WHAT WAS HELD IN EVERY ROUND AND IS WANTED STILL CANNOT BE HELD. It is recorded as the failure it is,
        // and the query is answered once more, now without it (a field that has nothing to show says so).
        // THE QUERY MUST COME TO REST: every round below announces a change, which has this very query
        // evaluated again (`pcp::live::serve`); a want that no holding satisfies would otherwise be held,
        // announced and wanted without end, with nothing else of the module getting a turn (the answer it
        // waits for among it). What failed so is asked for again as any failure is: by the person's own
        // action, Refresh, or a view that opens a query (`again`). (Not so a long row of DIFFERENT wants, a
        // page after a page: that goes on in the next answer, as it did.)
        let stuck: Vec<Want> = if round == ROUNDS + 1 {
            wants
                .iter()
                .filter(|want| held_in.get(*want) == Some(&ROUNDS))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        if wants.is_empty() || (round > ROUNDS && stuck.is_empty()) {
            // AN ANSWER WORKED OUT OF THE PERSON'S MARGIN ACCOUNT (the wallet's rows) AND WHAT THEY OWE (the
            // picture) WHILE THE TWO ARE NOT OF ONE BLOCK IS NOT SAID (`World::one_block`): the view keeps the
            // whole answer it has, and a view that opens the query now is answered when they are. Nothing is
            // asked and no clock is: the query is run again when either source says something (the wallet's
            // answer, the subscription's next update or its end), which is the only thing that can make them one.
            if !touched.apart.is_empty() {
                changed.await;
                round = 0;
                held_in.clear();
                continue;
            }
            let w = w.borrow();
            // Followed: every part held is, and the balances are where a view selected them (those at the
            // exchange, and what is in the wallet).
            let followed = w.picture.followed()
                && (!w.held.wanted || w.held.followed)
                && (w.purse.asked.is_empty() || w.purse.followed);
            return Ok(Live {
                block: w.picture.block(),
                pending: w.pending > 0,
                followed,
                answer,
            });
        }
        if !stuck.is_empty() {
            let mut w = w.borrow_mut();
            for want in stuck {
                w.failed.entry(want).or_insert_with(|| NOT_HELD.to_string());
            }
            continue;
        }
        // The tokens whose balance is wanted are asked of the wallet together: one query of each kind, opened once.
        {
            let mut w = w.borrow_mut();
            for want in &wants {
                match want {
                    Want::Held(Some(token)) => {
                        w.held.extra.insert(*token);
                    }
                    Want::Wallet(token) => {
                        w.purse.wanted.insert(*token);
                    }
                    _ => {}
                }
            }
        }
        // And the parts the query wants come into use together: ONE opening of the subscription for all of them.
        let mut parts: Vec<Part> = Vec::new();
        for part in wants.iter().flat_map(|want| parts_of(want, user)) {
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        if !parts.is_empty()
            && parts
                .iter()
                .any(|part| !world().borrow().failed.contains_key(&part.want()))
        {
            start(&parts);
        }
        for want in wants {
            // What another query is having read now is waited for, not read twice.
            loop {
                let changed = CHANGED.with(Signal::wait);
                if !READING.with(|r| r.borrow().contains(&want)) {
                    break;
                }
                changed.await;
            }
            let reading = Reading::of(&want);
            let held = hold(&want, user).await;
            drop(reading);
            match held {
                Ok(()) => *held_in.entry(want).or_default() += 1,
                Err(error) => {
                    w.borrow_mut().failed.insert(want, error.text().to_string());
                }
            }
            announce();
        }
    }
}

/// What a query is having read, for as long as this lives: the queries
/// that want the same wait for it and do not read it twice.
///
/// A VIEW LETS GO OF ITS QUERY WHEN IT LIKES (a page opens its queries anew
/// when the session is said; a tab is left), and the query's task is then
/// dropped where it waits (`pcp::live::serve`): in the middle of a read
/// too. Nobody is reading it then. So the name comes off here, however the
/// task ends, and the queries that waited are woken: the first of them
/// reads it. (Met on a node, 2026-12-18: the balances stayed empty, and the
/// wallet's figures were never asked for, for as long as the page was open.)
struct Reading(Want);

impl Reading {
    fn of(want: &Want) -> Reading {
        READING.with(|r| r.borrow_mut().insert(want.clone()));
        Reading(want.clone())
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        // (`try_with`: the module's own memory may be going.)
        let _ = READING.try_with(|r| r.borrow_mut().remove(&self.0));
        let _ = CHANGED.try_with(Signal::notify_all);
    }
}

/// A SERIES READ IS OUT (the candles or the pool points of an open market,
/// `picture::Open::candles_read`), for as long as this lives: the market
/// keeps what it hears for the answer, and stops keeping it when this goes,
/// HOWEVER the read ends: answered, failed, or dropped where it waits by a
/// view that let go of its query ([`Reading`]). So nothing is kept longer
/// than a read is out.
///
/// The read is asked of ONE market as an answer made it (`made`). A market
/// answered again since (a subscription asked for again, a part read again)
/// is another: it heard nothing for this read, so the read's answer is not
/// taken, and the view, whose series is still not held, asks again.
struct SeriesRead {
    market: u32,
    made: Option<u64>,
}

impl SeriesRead {
    fn of(market: u32) -> SeriesRead {
        let made = world()
            .borrow_mut()
            .picture
            .open
            .get_mut(&market)
            .map(|open| {
                open.series_asked();
                open.made
            });
        SeriesRead { market, made }
    }

    /// The market the read was asked of, if it is the one held still.
    fn market<'a>(&self, picture: &'a mut Picture) -> Option<&'a mut picture::Open> {
        picture
            .open
            .get_mut(&self.market)
            .filter(|open| Some(open.made) == self.made)
    }
}

impl Drop for SeriesRead {
    fn drop(&mut self) {
        // (`try_with`: the module's own memory may be going. `try_borrow_mut`: nothing holds the world where a
        // read ends or is dropped; were it held, the count would stay and be wrong, so a test build says so.)
        let _ = WORLD.try_with(|w| match w.try_borrow_mut() {
            Ok(mut w) => {
                if let Some(open) = self.market(&mut w.picture) {
                    open.series_over();
                }
            }
            Err(_) => debug_assert!(
                std::thread::panicking(),
                "a series read ended while the world was borrowed"
            ),
        });
    }
}

/// An order's one permitted cancel is out, for as long as this lives
/// (however the sending ends): a view's call waits for it ([`due`]).
struct Sending(u64);

impl Sending {
    fn of(order: u64) -> Sending {
        SENDING.with(|s| s.borrow_mut().insert(order));
        Sending(order)
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        let _ = SENDING.try_with(|s| s.borrow_mut().remove(&self.0));
        let _ = CHANGED.try_with(Signal::notify_all);
    }
}

/// A stop's take is out, for as long as this lives (however the sending
/// ends): from the moment the stop is SENT in memory until what became of
/// its take is on its record. ONE at a time for a stop: nothing sends a
/// stop that is SENT.
struct Taking(String);

impl Taking {
    fn of(stop: &str) -> Taking {
        TAKING.with(|t| t.borrow_mut().insert(stop.to_string()));
        Taking(stop.to_string())
    }
}

impl Drop for Taking {
    fn drop(&mut self) {
        let _ = TAKING.try_with(|t| t.borrow_mut().remove(&self.0));
        let _ = CHANGED.try_with(Signal::notify_all);
    }
}

/// The stop's take is out now ([`Taking`], which begins where the stop
/// becomes SENT in memory): an answer of it is still to come to this
/// module. A SENT stop of which this is not true is one whose result is not
/// known ([`auto::unknown`]).
pub(crate) fn take_out(stop: &str) -> bool {
    TAKING.with(|t| t.borrow().contains(stop))
}

// ------------------------------------------------------ expirations, stops

/// Looks at what is due (the wake-up, the app's opening, a change of the
/// picture). Reads nothing from the node.
///
/// `asked`: a view's call is being served (`tick`, `allow_auto`): a host
/// that sends nothing a plugin starts of its own accord sends in it.
///
/// NOTHING IS SENT WHILE THE PERSON'S SWITCH IS OFF, in a view's call
/// either (a host signs `submit_under` in a view's call on the plugin's
/// word: the plugin is the one that keeps to the switch there). The order
/// past its time stays, and its row asks.
async fn due(asked: bool) -> Result<bool> {
    // A VIEW'S CALL THAT ARRIVES WHILE A CANCEL IS OUT WAITS FOR ITS ANSWER. At an order's time the plugin's
    // own wake-up and the page's call come together. A host that sends nothing a plugin starts refuses the
    // first; the page's call, in which that host does send, must not look while the record still says
    // "sent": it would do nothing, and nothing calls again (met on a node, 2026-12-18: the order stayed).
    if asked {
        loop {
            let changed = CHANGED.with(Signal::wait);
            if SENDING.with(|s| s.borrow().is_empty()) {
                break;
            }
            changed.await;
        }
    }
    let now = now_s();
    let w = world();
    let records: Vec<Expiry> = w.borrow().expiries.values().cloned().collect();
    let resting = |order: u64| {
        w.borrow()
            .picture
            .mine
            .as_ref()
            .map(|m| m.orders.contains_key(&order))
    };
    // THE PERSON'S SWITCH DECIDES AT THIS MOMENT. The host is asked in a view's call, and wherever a
    // cancel would leave by itself now; else nothing is asked, and what was last said stands.
    let would = records.iter().any(|record| {
        (asked || !w.borrow().unsent.contains(&record.order))
            && auto::expiry_due(record, now, resting(record.order), true) == auto::Due::Cancel
    });
    let on = if asked || would {
        switch().await
    } else {
        w.borrow().background
    };
    let mut any = false;
    for record in records {
        match auto::expiry_due(&record, now, resting(record.order), on) {
            auto::Due::Wait => any |= now >= record.expires,
            auto::Due::Drop => {
                w.borrow_mut().expiries.remove(&record.order);
                w.borrow_mut().unsent.remove(&record.order);
                Table::<Expiry>::new().erase(&record.order).await?;
                any = true;
            }
            auto::Due::Cancel => {
                any = true;
                // (The host would not send it without a view's call: it waits for one.)
                if !asked && w.borrow().unsent.contains(&record.order) {
                    continue;
                }
                // THE CANCEL the person permitted when they gave the order its time. The permission
                // is used, AND THE SEND COUNTED, BEFORE the transaction leaves (written to the device
                // first): whatever happens to it once it left, this record sends no more than it says.
                // A cancel the service accepted AS A COLLECTION ONLY cancelled nothing: the same
                // cancel is sent again here, at once and with no timer, `AUTO_SENDS_MOST` sends in
                // all at the most; then the order stays open and its row asks, as an overdue one does.
                let sending = Sending::of(record.order);
                let words = format!("cancel order {} at the time you set", record.order);
                let mut record = record;
                loop {
                    let sent = auto::cancel_sending(&record, now);
                    w.borrow_mut().expiries.insert(record.order, sent.clone());
                    Table::<Expiry>::new().put(&sent).await?;
                    let said = heard::<()>(
                        send_permitted(
                            vec![("cancel", psio::to_pssz(&(record.order,)))],
                            words.clone(),
                            Some(record.market),
                        )
                        .await,
                    );
                    // Nothing left this device: the permission is not used.
                    if said == auto::Heard::NotSent {
                        w.borrow_mut().unsent.insert(record.order);
                    }
                    // (Only if it is still this record: the person may have changed it meanwhile.)
                    if w.borrow().expiries.get(&record.order) != Some(&sent) {
                        break;
                    }
                    match auto::cancel_heard(&sent, &said) {
                        auto::CancelNext::Rest => break,
                        auto::CancelNext::Again => record = sent,
                        auto::CancelNext::Back(back) => {
                            Table::<Expiry>::new().put(&back).await?;
                            w.borrow_mut().expiries.insert(back.order, back);
                            break;
                        }
                    }
                }
                // (Answered, and the record says what became of it: a view's call that waited looks now.)
                drop(sending);
            }
        }
    }
    wake();
    Ok(any)
}

/// THE ONE WAKE-UP: asked of the host for the earliest expiration, and
/// asked again when the list changes. What it wakes reads nothing: it
/// compares the time with the records and the picture already in memory.
///
/// BOTH HOSTS ANSWER A SLEEP AFTER A MINUTE AT THE MOST, whatever was asked
/// (their own cap: `Supervisor/ui/src/host/host.ts`, `rust/clpsi/src/
/// driver.rs`). So a later time is waited for in such pieces, ONE pending
/// at a time. A piece that ends before the time looks at the clock and at
/// nothing else: nothing is read, nothing is said to a view.
fn wake() {
    let now = now_s();
    let records: Vec<Expiry> = world().borrow().expiries.values().cloned().collect();
    let next = auto::next_wake(&records, now);
    let (number, set_for) = WAKE.with(Cell::get);
    if next == Some(set_for) && set_for > now {
        return;
    }
    WAKE.with(|w| w.set((number + 1, next.unwrap_or(0))));
    let Some(at) = next else { return };
    let mine = number + 1;
    pcp::spawn(async move {
        loop {
            // (A newer wake-up took over: the answer to this one's sleep does nothing.)
            if WAKE.with(Cell::get).0 != mine {
                return Ok(());
            }
            let now = now_s();
            if now >= at {
                break;
            }
            let ms = ((at - now) as u64 * 1000 + 200).min(u32::MAX as u64) as u32;
            // (No time of the plugin's own on it: the host answers when it does.)
            if host::api::Proxy(Remote::new(envelope::HOST).timeout(0))
                .sleep(ms)
                .await
                .is_err()
            {
                // The host ended it: nothing is pending, and the next look at what is due asks again.
                if WAKE.with(Cell::get).0 == mine {
                    WAKE.with(|w| w.set((mine, 0)));
                }
                return Ok(());
            }
        }
        WAKE.with(|w| w.set((mine, 0)));
        due(false).await?;
        announce();
        Ok(())
    });
}

/// The take a stop sends: exactly what its record says.
fn stop_take(stop: &StopRec) -> Act {
    take_action(
        stop.market,
        0,
        stop.side,
        stop.amount,
        (stop.worst_quote, stop.worst_base),
        stop.at_least,
    )
}

/// A stop that fired sends its take by itself, under the permission the
/// person gave when they placed it, and becomes what the take's OWN ANSWER
/// says ([`auto::heard`]): DONE only where that says done.
///
/// It is SENT on the device, AND THE SEND IS COUNTED THERE, BEFORE the
/// take leaves: whatever happens to the take or to the app after, the
/// record says it was sent (a take is not harmless twice). A take the
/// service accepted AS A COLLECTION ONLY did nothing of what the person
/// permitted: the same take is sent again here, at once and with no timer,
/// [`auto::AUTO_SENDS_MOST`] sends in all at the most; then the stop asks.
/// `out`: the stop's take is out until this ends (its record says by then
/// what became of it).
async fn send_fired(out: Taking) -> Result<()> {
    let id = out.0.clone();
    let w = world();
    loop {
        let stop = {
            let mut w = w.borrow_mut();
            let Some(stop) = w.stops.iter_mut().find(|s| s.id == id) else {
                return Ok(());
            };
            if stop.state != auto::stop::SENT {
                return Ok(());
            }
            auto::sending(stop);
            stop.clone()
        };
        Table::<StopRec>::new().put(&stop).await?;
        keep_watch();
        let words = format!(
            "your stop: {} when the price is reached",
            if stop.side == 1 { "sell" } else { "buy" }
        );
        let result = send_permitted(vec![stop_take(&stop)], words, Some(stop.market)).await;
        let (again, record) = {
            let mut w = w.borrow_mut();
            let Some(stop) = w.stops.iter_mut().find(|s| s.id == id) else {
                return Ok(());
            };
            let said = heard::<wire::Taken>(result);
            let again = auto::heard(stop, said, auto::By::Itself, now_s());
            (again, stop.clone())
        };
        if again {
            continue;
        }
        Table::<StopRec>::new().put(&record).await?;
        announce();
        return Ok(());
    }
}

// ------------------------------------------------------ intents

type Act = (&'static str, Vec<u8>);

/// What became of a transaction sent under the person's permission in advance.
enum Permitted {
    /// In a block: its transaction, with what the host hands of it.
    Applied(host::Applied),
    /// It left this device and the chain refused it. The permission is
    /// used.
    Refused(String),
    /// It left this device and NO REPLY CAME (the host's unknown-outcome
    /// kind): it may be in a block all the same. The permission is used.
    NoReply,
    /// The person was asked after all, and said no.
    Declined(#[allow(dead_code)] String),
    /// The host did not send it (nobody's call to send it in, a locked key,
    /// no connection): nothing left this device.
    NotSent(#[allow(dead_code)] String),
}

/// ONE transaction the person permitted BEFOREHAND, sent with no press at
/// this moment: under this plugin's own record of the permission
/// (`submit_under`: the host signs on the plugin's word and tells the
/// person under what; no host keeps a record of it).
async fn send_permitted(actions: Vec<Act>, words: String, market: Option<u32>) -> Permitted {
    let w = world();
    w.borrow_mut().pending += 1;
    announce();
    let mut transaction = host::transaction();
    for (method, data) in actions {
        transaction.add(method, data);
    }
    let result = transaction.submit_under(words).await;
    w.borrow_mut().pending -= 1;
    announce();
    match result {
        Ok(done) => {
            applied(done.block.as_ref().map(|b| b.number), market).await;
            Permitted::Applied(done)
        }
        Err(error) => match error.kind() {
            kind::CHAIN | kind::OUT_OF_FUEL | kind::KEY_REPLACED => {
                Permitted::Refused(error.text().to_string())
            }
            kind::UNKNOWN_OUTCOME => Permitted::NoReply,
            kind::DECLINED => Permitted::Declined(error.text().to_string()),
            _ => Permitted::NotSent(error.text().to_string()),
        },
    }
}

/// WHAT ONE SEND OF THE PLUGIN'S OWN BECAME, AS ITS ACTION'S OWN ANSWER
/// SAYS IT. `T`: what the ONE action of that transaction answers where it
/// is done. In a block is not done: the answer is read where every
/// receipt's is ([`wire::receipt`]), and a send whose answer was not
/// handed, or cannot be read, is of an outcome that is NOT KNOWN.
fn heard<T: wire::Packed>(result: Permitted) -> auto::Heard {
    match result {
        Permitted::Applied(done) => {
            let receipt = Receipt::applied(done.id.clone());
            auto::Heard::of(&wire::receipt(receipt, handed::<T>(&done, 0)))
        }
        Permitted::Refused(text) => auto::Heard::Refused(text),
        Permitted::NoReply => auto::Heard::NoReply,
        Permitted::Declined(_) => auto::Heard::Declined,
        Permitted::NotSent(_) => auto::Heard::NotSent,
    }
}

/// `mode`: 0 from the exchange balance, 1 from the margin account of the market.
fn take_action(
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    worst: (u64, u64),
    at_least: u64,
) -> Act {
    (
        "take",
        psio::to_pssz(&(
            market,
            mode,
            side,
            amount,
            wire::Ratio {
                quote: worst.0,
                base: worst.1,
            },
            at_least,
        )),
    )
}

/// A FAILURE, AS THE PERSON'S RECEIPT. TWO KINDS ARE SENTENCES WRITTEN FOR
/// A PERSON and are the sentence alone: what the chain refused, in the
/// service's words (with its kind where it is one of `api::refusal`'s), and
/// what a plugin said in its own (a failure that names no kind). EVERY
/// OTHER KIND IS HANDED ON AS IT CAME, its kind before its text (`kind:
/// text`; no reply in time is the host library's two bare words): its text
/// is written for a log, and a view has its own words for the kind (the
/// page a few fixed words, with the text behind "Details" alone; the
/// terminal the sentence).
fn refusal(error: &Error) -> Receipt {
    match error.kind() {
        kind::CHAIN | kind::PLUGIN => Receipt {
            kind: preview::kind_of(error.text()).map(str::to_string),
            ..Receipt::refused(error.text())
        },
        _ => Receipt::refused(error.message()),
    }
}

/// A move into or out of the person's margin account of a market: one
/// action of the person's own press. It has ONE SHAPE: the service never
/// accepts a move as a collection only (it pays between the person's own
/// rows), so in a block it is done.
async fn margin_move(
    method: &'static str,
    market: u32,
    token: u32,
    amount: u64,
) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    Ok(submit_plain(
        vec![(method, psio::to_pssz(&(market, token, amount)))],
        Some(market),
    )
    .await)
}

/// What the wallet's plugin failed a call with: its refusal, as a
/// receipt's words; or, where THE WALLET NEEDS THE PERSON first (its
/// `needs-user`, naming its request), the failure itself, which ends the
/// intent's call AS THE WALLET SAID IT: only so can a host take the person
/// to the wallet's own view of that request (`Receipt`).
fn wallet_said(error: Error) -> Result<Receipt> {
    match error.needed() {
        Some(_) => Err(error),
        None => Ok(refusal(&error)),
    }
}

/// The newest block anything held was heard at.
fn heard_block(p: &Picture) -> u32 {
    let open = p.open.values().map(|o| o.block).max().unwrap_or(0);
    let base = p.base.as_ref().map_or(0, |b| b.block);
    let mine = p.mine.as_ref().map_or(0, |m| m.block);
    open.max(base).max(mine)
}

/// The market of an order of the person's, as it is held.
fn order_market(order: u64) -> Option<u32> {
    let w = world();
    let w = w.borrow();
    let mine = w.picture.mine.as_ref()?;
    mine.orders.get(&order).map(|o| o.market)
}

/// After the person's own applied action, of `block` (as the host said it)
/// and in `market` (where it has one): what has no event is asked for
/// again (a part that is not followed). What is in the wallet is not asked
/// for here: the wallet says it when its own tables have the block.
async fn applied(block: Option<u32>, market: Option<u32>) {
    again();
    let _ = read_again().await;
    // The person's own transaction moved something: newer history exists, and the line of a trade or a payout
    // is in an answer as of the action's own block. It is read as of that block (beside: the person's
    // receipt does not wait for it) if a view shows it, else when one next does.
    {
        let w = world();
        let mut w = w.borrow_mut();
        // (A host that names no block: the action is of a block after the last one heard of.)
        let block = block.unwrap_or_else(|| heard_block(&w.picture).saturating_add(1));
        w.history.due = true;
        w.lines.note(block, market);
        w.failed.remove(&Want::History);
    }
    walk_if_shown(names::me());
    announce();
}

/// WHAT THE HOST HANDED OF THE PLUGIN'S OWN ACTION NUMBER `k` of the
/// transaction `done` (the actions this plugin added, in the order it
/// added them): the bytes that action answered, read as what a served
/// action answers ([`wire::Outcome`]).
///
///
/// `Ok(None)`: the host handed no answers (a node whose reply does not
/// carry them, a host that does not hand them on). An error: an answer was
/// handed that is not what the action answers, or none under that number.
/// Neither is ever taken for done ([`wire::receipt`]).
fn handed<T: wire::Packed>(done: &host::Applied, k: usize) -> Result<Option<wire::Outcome<T>>> {
    done.answer::<wire::Outcome<T>>(k)
}

/// One transaction of the plugin's own actions, in `market` (where they
/// have one), sent: its receipt as applied with what the host said of it,
/// or the host's failure as it came (the person's receipt of that:
/// [`refusal`]; its kind says whether the transaction left this device).
/// Nothing in the picture changes here: the service's events do that.
async fn sent(actions: Vec<Act>, market: Option<u32>) -> Result<(Receipt, host::Applied)> {
    let w = world();
    w.borrow_mut().pending += 1;
    announce();
    let mut transaction = host::transaction();
    for (method, data) in actions {
        transaction.add(method, data);
    }
    let result = transaction.submit().await;
    w.borrow_mut().pending -= 1;
    announce();
    let done = result?;
    // (The block as the host said it, or none: what `applied` reckons where the host named none is not said
    // to the view.)
    let block = done.block.as_ref().map(|b| b.number);
    applied(block, market).await;
    let receipt = Receipt {
        block,
        ..Receipt::applied(done.id.clone())
    };
    Ok((receipt, done))
}

/// One transaction whose FIRST action is one the rule of the most an
/// action may collect serves (every action that names a market but
/// `claim` and the two moves). `T`: what that action answers where it is
/// done. Its receipt
/// says what the action's own answer says became of it ([`wire::receipt`]):
/// applied is not done.
async fn submit<T: wire::Packed>(actions: Vec<Act>, market: Option<u32>) -> Receipt {
    match sent(actions, market).await {
        Ok((receipt, done)) => wire::receipt(receipt, handed::<T>(&done, 0)),
        Err(error) => refusal(&error),
    }
}

/// One transaction of actions that have ONE SHAPE (`claim`, which is paid
/// as far as its row reaches and is never a collection only; the moves
/// `toMargin` and `toSpot`, which the service never accepts as one;
/// `createMarket`): in a block, each did what it does, and its receipt
/// says so with no answer read ([`Receipt::done`]).
async fn submit_plain(actions: Vec<Act>, market: Option<u32>) -> Receipt {
    match sent(actions, market).await {
        Ok((receipt, _)) => receipt.done(),
        Err(error) => refusal(&error),
    }
}

/// After an applied `cancelAll`, which cancels 32 orders at the most:
/// whether an order of the person's is still open in `market`. ONE read of
/// one row, made because of the person's own transaction (the client asks
/// every read for the block of the user's last transaction or later).
/// ONLY WHERE THE HOST HANDED NO ANSWER of the action: it is the plugin's
/// own reading of what is left, not the service's `more` (where every
/// order may leave, stage 1, the two say the same). Where the answer was
/// handed, the answer says it and nothing is read. `None`: the read could
/// not be had.
async fn orders_left(market: u32) -> Option<bool> {
    let (body, _) = read(wire::order_left_query(names::me(), market), 0)
        .await
        .ok()?;
    wire::order_left(&body).ok()
}

fn side_of(side: &str) -> std::result::Result<u8, Receipt> {
    match side {
        api::live::BUY => Ok(0),
        api::live::SELL => Ok(1),
        _ => Err(Receipt::refused("bad side")),
    }
}

/// The person, AS THE HOST SIGNED THEM IN: their spelling. For the
/// wallet's addresses and nothing else: the wallet's plugin takes the
/// accounts of an address an app gives as spellings, and refuses the `#`
/// text of a number ("Use the account's full name."). What this plugin
/// holds and compares of the person is their number ([`names::me`]).
fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn spot_address(user: &str) -> wallet::Address {
    wallet::Address {
        trustee: api::SERVICE.into(),
        beneficiary: user.into(),
        kind: api::SPOT_KIND,
        tag: 0,
        ..wallet::Address::default()
    }
}

/// A step of a transaction made with the wallet: an action of the
/// plugin's own, or the person's own transfer, which the wallet's plugin
/// adds (the person approves it in the wallet's view, where no permission
/// of theirs covers it).
enum Step {
    Act(Act),
    Pay {
        token: u32,
        amount: u64,
        from: wallet::Address,
        to: wallet::Address,
        memo: &'static str,
        standing: bool,
    },
}

/// A deposit into the person's exchange balance: `ex.open(token)`, then
/// their own transfer from their balance (a suggestion; the wallet's page
/// has the person choose).
fn pays_in(token: u32, amount: u64, user: &str, standing: bool) -> [Step; 2] {
    [
        Step::Act(("open", psio::to_pssz(&(token,)))),
        Step::Pay {
            token,
            amount,
            from: wallet::Address::default(),
            to: spot_address(user),
            memo: "deposit",
            standing,
        },
    ]
}

/// ONE transaction this plugin opened, its steps in their order: the
/// plugin's own actions, and the person's own transfers, each asked of the
/// wallet's plugin into it (a deposit, a withdrawal, the first liquidity of
/// a market). A transfer the person declines, or the wallet refuses, ends
/// it: nothing was sent, and nothing of it is.
async fn through_wallet(steps: Vec<Step>) -> Result<Receipt> {
    // (How each token writes an amount is asked before anything is opened.)
    let mut places = BTreeMap::new();
    for step in &steps {
        if let Step::Pay { token, .. } = step {
            places.insert(*token, token_meta(*token).await?.precision);
        }
    }
    let w = world();
    let tx = host::open_transaction().await?;
    for step in steps {
        match step {
            Step::Act((method, data)) => tx.add(method, data).await?,
            Step::Pay {
                token,
                amount,
                from,
                to,
                memo,
                standing,
            } => {
                let amount = decimal(amount, places[&token]);
                let limits = standing.then(|| wallet::Limits {
                    each: amount.clone(),
                    total: amount.clone(),
                    days: 1,
                });
                match tokens_plugin()
                    .request_payment(
                        tx.handle(),
                        token,
                        amount,
                        from,
                        to,
                        memo.to_string(),
                        limits,
                        "/".to_string(),
                    )
                    .await
                {
                    Ok(true) => {}
                    Ok(false) => {
                        tx.drop().await?;
                        return Ok(Receipt::refused("declined"));
                    }
                    Err(error) => {
                        tx.drop().await?;
                        return wallet_said(error);
                    }
                }
            }
        }
    }
    w.borrow_mut().pending += 1;
    announce();
    let result = tx.submit().await;
    w.borrow_mut().pending -= 1;
    announce();
    Ok(match result {
        Ok(done) => {
            let block = done.block.as_ref().map(|b| b.number);
            applied(block, None).await;
            // ALL OR NOTHING, AND NO ANSWER IS NEEDED TO KNOW IT. Every action of the exchange such a
            // transaction carries has ONE SHAPE (`open`, `createMarket`, and the moves into and out of a
            // margin account, which the service never accepts as a collection only: a move beside the
            // person's own transfer that did not move would leave the transfer to go alone). In a block,
            // each did what it does, and so did the transfer.
            Receipt {
                block,
                ..Receipt::applied(done.id)
            }
            .done()
        }
        Err(error) => refusal(&error),
    })
}

struct Ex;

impl ApiHandler for Ex {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        // Another person's orders, balances and records are other rows:
        // nothing held of a person is the next one's.
        // (The same person is the same NUMBER, under whatever text of it the host says them.)
        let user = names::number(&user);
        let w = world();
        let other = w
            .borrow()
            .picture
            .mine
            .as_ref()
            .is_some_and(|m| m.user != user)
            || w.borrow().user != user;
        if other {
            dropped(|part| matches!(part, Part::Mine(_)));
            // (The wallet's queries were for the person before: withdrawn, and no later answer of them is taken.)
            HELD_WATCH.with(|h| h.borrow_mut().take());
            PURSE_WATCH.with(|p| p.borrow_mut().take());
            let mut w = w.borrow_mut();
            let kept = std::mem::take(&mut *w);
            *w = World {
                picture: Picture {
                    mine: None,
                    ..kept.picture
                },
                tokens: kept.tokens,
                reached: kept.reached,
                user,
                ..World::default()
            };
            RESTORED.with(|r| r.set(Restore::No));
            drop(w);
            // (Nothing is held for a person's records until theirs are read.)
            keep_watch();
            // WHAT A PERSON WAS PROMISED IS WATCHED FROM THIS WORD ON, VIEW OR NO VIEW. Their device's records
            // are read HERE and not left to the next evaluation of a live query: with no query open nothing
            // would read them, and an order's time or an armed stop's price would pass with nothing sent. For
            // WHO IS SIGNED IN, as the runtime has it (the host's own word alone sets that): a `login` that
            // names somebody else, or nobody, while the person is signed in still has THEIR records read
            // back. Not where nobody is signed in: there is nothing to watch. A read that fails does not
            // fail the word: the records stay unread, and the next query or intent reads them.
            if names::me() != 0 {
                let _ = restore().await;
            }
        }
        announce();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // A view opens a query (a navigation): what could not be read before is asked for again, and a
        // subscription that ended is asked for again.
        again();
        let changed = CHANGED.with(Signal::clone);
        let selects = Rc::new(RefCell::new(Selects::default()));
        pcp::live::serve(&changed, || {
            let (query, selects) = (query.clone(), selects.clone());
            async move {
                // (One evaluation at a time for one query: `serve` awaits each.)
                let mut taken = std::mem::take(&mut *selects.borrow_mut());
                let answer = evaluate(&query, &mut taken).await;
                *selects.borrow_mut() = taken;
                answer
            }
        })
        .await
    }

    async fn request_read(&self) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        match tokens_plugin().request_read().await {
            Ok(answer) if answer == wallet::read::GRANTED => {
                // WHAT IS IN THE WALLET the wallet now says by itself, on the query that is open on it. Which
                // tokens it lists is read here, where a view asked for the list (no query may be open yet: a
                // person with nothing at the exchange, and no token known).
                if world().borrow().listed.is_some() {
                    wallet_lists().await;
                }
                announce();
                Ok(Receipt::applied("").done())
            }
            Ok(_) => Ok(Receipt::refused("declined")),
            Err(error) => wallet_said(error),
        }
    }

    async fn deposit(
        &self,
        token: u32,
        amount: u64,
        target: String,
        market: Option<u32>,
        standing: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        let mut steps: Vec<Step> = pays_in(token, amount, &user, standing).into();
        match (target.as_str(), market) {
            ("SPOT", _) => {}
            // Into the margin account of a market: the same transaction moves it on.
            ("MARGIN", Some(market)) => steps.push(Step::Act((
                "toMargin",
                psio::to_pssz(&(market, token, amount)),
            ))),
            ("MARGIN", None) => return Ok(Receipt::refused("no market")),
            _ => return Ok(Receipt::refused("bad target")),
        }
        through_wallet(steps).await
    }

    async fn withdraw(&self, token: u32, amount: u64) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        let own = wallet::Address {
            trustee: user.clone(),
            beneficiary: user.clone(),
            ..wallet::Address::default()
        };
        through_wallet(vec![Step::Pay {
            token,
            amount,
            from: spot_address(&user),
            to: own,
            memo: "withdraw",
            standing: false,
        }])
        .await
    }

    async fn create_market(
        &self,
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        fee_ppm: u32,
        base_name: Option<api::NameText>,
        quote_name: Option<api::NameText>,
    ) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        // THE TWO SHORT NAMES are the action's last two fields, each optional, PACKED BOUNDED TO 8 BYTES (the
        // service's declared type). A text that does not fit cannot be packed at all: it is refused here, in
        // the service's words for a text that is no name and with their kind, before anybody is asked to pay.
        let packed = |name: Option<api::NameText>| {
            name.map(|text| api::ShortName::try_from_string(text.into_inner()))
                .transpose()
        };
        let (Ok(base_name), Ok(quote_name)) = (packed(base_name), packed(quote_name)) else {
            return Ok(Receipt {
                kind: preview::kind_of(preview::BAD_NAME).map(str::to_string),
                ..Receipt::refused(preview::BAD_NAME)
            });
        };
        let make: Act = (
            "createMarket",
            psio::to_pssz(&(
                base,
                quote,
                base_amount,
                quote_amount,
                fee_ppm,
                base_name,
                quote_name,
            )),
        );
        // THE FIRST LIQUIDITY IS PAID FROM THE EXCHANGE BALANCE, AND WHAT THAT LACKS FROM THE WALLET, in the ONE
        // transaction that makes the market: so a market can be made of tokens no market lists yet (the first
        // market of a network), and either the market stands with its liquidity in it or nothing has moved.
        // What the exchange balance holds is the wallet's word (`heldBy`): asked for here where no view has
        // it held yet. A BALANCE THE WALLET COULD NOT SAY IS NOT "NOTHING THERE": the press is refused in the
        // words of what failed the read, before a transaction is opened and before the wallet is asked for a
        // token's places or a payment. A balance that was read and is nought is nought: the whole amount is
        // paid in. (Two tokens the same: the service's refusal, and nobody is asked to pay for it first.)
        let mut steps = Vec::new();
        if base != quote {
            for token in [base, quote] {
                if !world().borrow().held.answered.contains(&token) {
                    if let Err(unread) = hold(&Want::Held(Some(token)), names::me()).await {
                        return Ok(refusal(&unread));
                    }
                }
            }
            // (Each of the two was answered: no row of a token that was asked is nought of it.)
            let held = {
                let w = world();
                let w = w.borrow();
                [base, quote].map(|token| w.held.spot.get(&token).copied().unwrap_or(0))
            };
            for (token, amount, held) in
                [(base, base_amount, held[0]), (quote, quote_amount, held[1])]
            {
                let lacks = amount.saturating_sub(held);
                if lacks > 0 {
                    steps.extend(pays_in(token, lacks, &user, false));
                }
            }
        }
        if steps.is_empty() {
            return Ok(submit_plain(vec![make], None).await);
        }
        steps.push(Step::Act(make));
        through_wallet(steps).await
    }

    async fn place_limit(&self, order: OrderInput) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        let side = match side_of(&order.side) {
            Ok(side) => side,
            Err(refused) => return Ok(refused),
        };
        let limit = ex_model::Ratio {
            quote: order.limit.quote,
            base: order.limit.base,
        };
        // The expiration is the CLIENT's: its record is written BEFORE the transaction is sent.
        let mut unbound = None;
        if let Some(expires) = order.expires {
            if expires <= now_s() {
                return Ok(Receipt::refused(api::EXPIRED));
            }
            if let Some(at) = limit
                .valid()
                .then(|| ex_model::math::back(side, limit, ex_model::Faults::NONE))
                .flatten()
            {
                let record = Unbound {
                    key: hex(&random_bytes()?),
                    market: order.market,
                    side,
                    rank: at.rank(),
                    expires,
                    auto: order.auto,
                    block: 0,
                };
                Table::<Unbound>::new().put(&record).await?;
                world().borrow_mut().unbound.push(record.clone());
                unbound = Some(record.key);
                // The record is bound by the order's own event: the person's orders are pictured before the order is sent.
                hold(&Want::Mine, names::me()).await?;
                // THE PLACING ASKS THE HOST FOR THE PERSON'S SWITCH, ONCE (as `place_stop` does): the order's
                // time is told from its first moment by the switch as it is now.
                switch().await;
            }
        }
        let input = wire::OrderIn {
            market: order.market,
            mode: preview::mode_number(&order.mode),
            side,
            amount: order.amount,
            limit: wire::Ratio {
                quote: limit.quote,
                base: limit.base,
            },
            kind: preview::kind_number(&order.kind),
        };
        let market = Some(input.market);
        let placing = vec![("placeLimit", psio::to_pssz(&(input,)))];
        let receipt = submit::<wire::Placed>(placing, market).await;
        if let Some(key) = unbound {
            if receipt.state != api::state::APPLIED {
                // Nothing was placed (refused, or collected and not done): no record is left.
                world().borrow_mut().unbound.retain(|u| u.key != key);
                Table::<Unbound>::new().erase(&key).await?;
            }
        }
        Ok(receipt)
    }

    async fn take(
        &self,
        market: u32,
        side: String,
        amount: u64,
        worst_price: RatioInput,
        at_least: u64,
        mode: Option<String>,
    ) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let side = match side_of(&side) {
            Ok(side) => side,
            Err(refused) => return Ok(refused),
        };
        Ok(submit::<wire::Taken>(
            vec![take_action(
                market,
                preview::mode_number(mode.as_deref().unwrap_or("SPOT")),
                side,
                amount,
                (worst_price.quote, worst_price.base),
                at_least,
            )],
            Some(market),
        )
        .await)
    }

    async fn cancel(&self, order: u64) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let market = order_market(order);
        Ok(submit::<()>(vec![("cancel", psio::to_pssz(&(order,)))], market).await)
    }

    async fn cancel_all(&self, market: u32) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let cancelling = vec![("cancelAll", psio::to_pssz(&(market,)))];
        let (receipt, done) = match sent(cancelling, Some(market)).await {
            Ok(applied) => applied,
            Err(error) => return Ok(refusal(&error)),
        };
        let answer = handed::<wire::CancelledAll>(&done, 0);
        // WHETHER ORDERS ARE LEFT OPEN IS THE ACTION'S OWN WORD wherever its answer was handed.
        let more = match &answer {
            Ok(Some(wire::Outcome::Done(said))) => Some(said.more),
            // (Collected and not done: nothing was cancelled, and the receipt says so itself. An answer that
            // cannot be read: nothing is said of what is left, and nothing is read in its place.)
            Ok(Some(wire::Outcome::Collected(_))) | Err(_) => None,
            // No answer was handed: the plugin's own read of what is left.
            Ok(None) => orders_left(market).await,
        };
        Ok(Receipt {
            more,
            ..wire::receipt(receipt, answer)
        })
    }

    async fn claim(&self, order: u64) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let market = order_market(order);
        Ok(submit_plain(vec![("claim", psio::to_pssz(&(order,)))], market).await)
    }

    async fn set_expiry(&self, order: u64, expires: Option<u32>, auto: bool) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        let w = world();
        // (A record the person changes is a new one: nothing is remembered of the old one's sending.)
        w.borrow_mut().unsent.remove(&order);
        match expires {
            None => {
                w.borrow_mut().expiries.remove(&order);
                Table::<Expiry>::new().erase(&order).await?;
            }
            Some(expires) => {
                if expires <= now_s() {
                    return Ok(Receipt::refused(api::EXPIRED));
                }
                let market = w
                    .borrow()
                    .picture
                    .mine
                    .as_ref()
                    .and_then(|m| m.orders.get(&order))
                    .map(|o| o.market);
                let Some(market) = market else {
                    return Ok(Receipt::refused("no order"));
                };
                let record = Expiry {
                    order,
                    market,
                    expires,
                    auto,
                    sent: 0,
                    sends: None,
                };
                Table::<Expiry>::new().put(&record).await?;
                w.borrow_mut().expiries.insert(order, record);
                // THE TIME SET ASKS THE HOST FOR THE PERSON'S SWITCH, ONCE (as `place_stop` does): it is told
                // from its first moment by the switch as it is now.
                switch().await;
            }
        }
        keep_watch();
        wake();
        announce();
        Ok(Receipt::applied("").done())
    }

    async fn place_stop(&self, stop: StopInput) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        let side = match side_of(&stop.side) {
            Ok(side) => side,
            Err(refused) => return Ok(refused),
        };
        if stop.amount == 0 {
            return Ok(Receipt::refused("zero amount"));
        }
        if [
            stop.trigger.quote,
            stop.trigger.base,
            stop.worst_price.quote,
            stop.worst_price.base,
        ]
        .contains(&0)
        {
            return Ok(Receipt::refused("bad price"));
        }
        let w = world();
        let now = now_s();
        let record = StopRec {
            id: hex(&random_bytes()?),
            market: stop.market,
            side,
            trigger_quote: stop.trigger.quote,
            trigger_base: stop.trigger.base,
            amount: stop.amount,
            worst_quote: stop.worst_price.quote,
            worst_base: stop.worst_price.base,
            at_least: stop.at_least,
            state: auto::armed_state(stop.auto).into(),
            made: now,
            device: w.borrow().device.clone(),
            tx: None,
            refused: None,
            ended: 0,
            sends: None,
            collected: None,
            unread: None,
        };
        Table::<StopRec>::new().put(&record).await?;
        // Stops that ended long ago leave the device.
        let old: Vec<String> = w
            .borrow()
            .stops
            .iter()
            .filter(|s| auto::past(s, now))
            .map(|s| s.id.clone())
            .collect();
        for id in &old {
            Table::<StopRec>::new().erase(id).await?;
        }
        // THE PLACING ASKS THE HOST FOR THE PERSON'S SWITCH, ONCE. The person may have changed it in the
        // host's settings since it was last asked, of which no plugin is told: the stop is told from its
        // first moment by the switch as it is now, and one that is past its price already goes, or asks, by
        // this same answer.
        let on = switch().await;
        let mut w = w.borrow_mut();
        w.stops.retain(|s| !old.contains(&s.id));
        let (id, market) = (record.id.clone(), record.market);
        w.stops.push(record);
        drop(w);
        keep_watch();
        announce();
        // THIS DEVICE BEGINS TO WATCH THE STOP: it is looked at now, where its market's picture is live
        // already (the usual case: the form is on the market's page). Past its price and the person's switch
        // on, its take leaves IN THIS CALL, within its worst price; off, the row asks at once. (The stop is
        // placed whatever becomes of that: a failure there is not the placing's.)
        look(&mut world().borrow_mut(), Some(market));
        let reached = std::mem::take(&mut world().borrow_mut().triggered);
        if let Err(error) = send_reached_by(reached, on).await {
            pcp::log(&format!("ex: stop {id}: {}", error.message()));
        }
        announce();
        Ok(Receipt::applied(id).done())
    }

    async fn cancel_stop(&self, id: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        let w = world();
        // A WAITING STOP, AND ONLY ON ITS OWN DEVICE (`auto::cancel`), as the press and the put-away: another
        // device's stop is refused as one there is not, and its record is not written.
        let record = {
            let mut w = w.borrow_mut();
            let device = w.device.clone();
            let Some(stop) = w.stops.iter_mut().find(|s| s.id == id) else {
                return Ok(Receipt::refused("no stop"));
            };
            if !auto::cancel(stop, &device, now_s()) {
                return Ok(Receipt::refused("no stop"));
            }
            stop.clone()
        };
        Table::<StopRec>::new().put(&record).await?;
        keep_watch();
        announce();
        Ok(Receipt::applied(id).done())
    }

    async fn send_stop(&self, id: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        let w = world();
        // THE PERSON'S PRESS ON A STOP THAT ASKS: ONE send of exactly the take its record says. The stop is
        // SENT on the device BEFORE the take leaves (a take is not harmless twice), and becomes what the
        // take's own answer says, by the one rule of what the plugin sends by itself (`auto::heard`). Only
        // on the stop's own device (`auto::press`): another device's stop is refused as one there is not.
        // (A stop the view was TOLD asks: by the person's switch as it was last said, as the view was. The
        // press is one send of the stop's, counted on its record before it leaves, as every send is.)
        let (stop, by) = {
            let mut w = w.borrow_mut();
            let (device, on) = (w.device.clone(), w.background);
            let Some(stop) = w.stops.iter_mut().find(|s| s.id == id) else {
                return Ok(Receipt::refused("no stop"));
            };
            let Some(by) = auto::press(stop, &device, on) else {
                return Ok(Receipt::refused("no stop"));
            };
            auto::sending(stop);
            (stop.clone(), by)
        };
        // (Its take is out from here until its record says what became of it. Marked only now that the
        // press is taken: a press that is refused takes nothing of another sending's mark.)
        let _out = Taking::of(&id);
        Table::<StopRec>::new().put(&stop).await?;
        announce();
        let (receipt, said) = match sent(vec![stop_take(&stop)], Some(stop.market)).await {
            Ok((receipt, done)) => {
                let receipt = wire::receipt(receipt, handed::<wire::Taken>(&done, 0));
                let said = auto::Heard::of(&receipt);
                (receipt, said)
            }
            // The host failed it. The person has its words as the receipt; what became of the SEND is read
            // from the failure's kind, as of a send of the plugin's own (`send_permitted`).
            Err(error) => {
                let said = match error.kind() {
                    // NO REPLY CAME: the take left and may be in a block all the same. The stop is NOT put
                    // back to waiting.
                    kind::UNKNOWN_OUTCOME => auto::Heard::NoReply,
                    kind::CHAIN | kind::OUT_OF_FUEL | kind::KEY_REPLACED => {
                        auto::Heard::Refused(error.text().to_string())
                    }
                    // Nothing left this device: it is not counted as a send.
                    kind::DECLINED => auto::Heard::Declined,
                    _ => auto::Heard::NotSent,
                };
                (refusal(&error), said)
            }
        };
        let record = {
            let mut w = w.borrow_mut();
            let Some(stop) = w.stops.iter_mut().find(|s| s.id == id) else {
                return Ok(receipt);
            };
            auto::heard(stop, said, by, now_s());
            stop.clone()
        };
        Table::<StopRec>::new().put(&record).await?;
        keep_watch();
        announce();
        Ok(receipt)
    }

    async fn dismiss_stop(&self, id: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        let w = world();
        // THE PERSON PUTS AWAY A STOP WHOSE RESULT IS NOT KNOWN: no transaction. Only a SENT stop of this
        // device whose take is not out now; it ends as what it is (`auto::dismiss`).
        let record = {
            let mut w = w.borrow_mut();
            let (out, device) = (take_out(&id), w.device.clone());
            let Some(stop) = w.stops.iter_mut().find(|s| s.id == id) else {
                return Ok(Receipt::refused("no stop"));
            };
            if !auto::dismiss(stop, &device, out, now_s()) {
                return Ok(Receipt::refused("no stop"));
            }
            stop.clone()
        };
        Table::<StopRec>::new().put(&record).await?;
        keep_watch();
        announce();
        Ok(Receipt::applied(id).done())
    }

    async fn tick(&self) -> Result<bool> {
        own_view_only()?;
        restore().await?;
        let any = due(true).await?;
        announce();
        Ok(any)
    }

    async fn allow_auto(&self) -> Result<bool> {
        own_view_only()?;
        signed_in()?;
        restore().await?;
        // THE ONE QUESTION. The host puts it, in its own sentences, with the exchange's purposes set apart
        // as the exchange's (`auto::REASON`); it is asked for HERE AND NOWHERE ELSE, in a call the person's
        // own view makes at their press. The answer is the host's record, not the plugin's: the plugin
        // keeps what it was last told. A call that fails (the question closed with the view's call, a host
        // that has nowhere to put it) is not a yes.
        let user = world().borrow().user;
        let on = host::background_ask(auto::REASON).await.unwrap_or(false);
        // (Another person signed in meanwhile: this was not said of them, as in `switch`.)
        if world().borrow().user != user {
            return Ok(false);
        }
        world().borrow_mut().background = on;
        if on {
            // ALLOWED: WHAT IS ALREADY DUE GOES NOW, IN THIS PRESS. An order past its time is cancelled;
            // and the armed stops of this device are looked at as at a change of the pool (`look`): one
            // whose price the pool has reached, AS THE LIVE PICTURE HOLDS THE POOL (its last change
            // heard), is sent. It is not left for the pool's next change.
            due(true).await?;
            look(&mut world().borrow_mut(), None);
            send_reached().await?;
        }
        announce();
        Ok(on)
    }

    async fn enter_pool(
        &self,
        market: u32,
        base: u64,
        quote: u64,
        at_least: u64,
    ) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        Ok(submit::<wire::Entered>(
            vec![("enterPool", psio::to_pssz(&(market, base, quote, at_least)))],
            Some(market),
        )
        .await)
    }

    async fn exit_pool(
        &self,
        market: u32,
        shares: u64,
        at_least_base: u64,
        at_least_quote: u64,
    ) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        Ok(submit::<()>(
            vec![(
                "exitPool",
                psio::to_pssz(&(
                    market,
                    shares,
                    wire::Pair {
                        base: at_least_base,
                        quote: at_least_quote,
                    },
                )),
            )],
            Some(market),
        )
        .await)
    }

    async fn forget_history(&self) -> Result<bool> {
        own_view_only()?;
        for row in all::<HistoryRow>().await? {
            Table::<HistoryRow>::new().erase(&row.seq).await?;
        }
        Table::<HistoryState>::new().erase(&ONE.to_string()).await?;
        for row in all::<ClosedPage>().await? {
            Table::<ClosedPage>::new().erase(&row.key).await?;
        }
        let w = world();
        let mut w = w.borrow_mut();
        w.history.forget();
        w.lines = history::Lines::default();
        w.reached = query::Reached::default();
        drop(w);
        announce();
        Ok(true)
    }

    async fn refresh(&self) -> Result<bool> {
        own_view_only()?;
        {
            // The person asks: the history is read again by the view that shows it.
            let w = world();
            let mut w = w.borrow_mut();
            w.history.due = true;
            w.lines.again();
        }
        again();
        read_again().await?;
        announce();
        Ok(true)
    }

    async fn to_margin(&self, market: u32, token: u32, amount: u64) -> Result<Receipt> {
        margin_move("toMargin", market, token, amount).await
    }

    async fn to_spot(&self, market: u32, token: u32, amount: u64) -> Result<Receipt> {
        margin_move("toSpot", market, token, amount).await
    }

    /// ONE transaction: the exchange's own move out of the margin account into
    /// the exchange balance (`toSpot`: what a loan needs cannot leave), then
    /// the person's own transfer out of that balance into their own, which
    /// the wallet's plugin adds (a withdrawal: the person approves it in the
    /// wallet's view). It is in the person's balance when it is applied:
    /// nothing waits to be accepted. Declined, or refused: nothing has moved.
    async fn withdraw_margin(&self, market: u32, token: u32, amount: u64) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        let own = wallet::Address {
            trustee: user.clone(),
            beneficiary: user.clone(),
            ..wallet::Address::default()
        };
        through_wallet(vec![
            Step::Act(("toSpot", psio::to_pssz(&(market, token, amount)))),
            Step::Pay {
                token,
                amount,
                from: spot_address(&user),
                to: own,
                memo: "withdraw",
                standing: false,
            },
        ])
        .await
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [Expiry, Unbound, StopRec, Device, HistoryRow, HistoryState, ClosedPage],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Ex, &m.method, &m.body).await
    },
}

/// Polls a future once more under another name (kept private: nothing else needs it).
#[allow(dead_code)]
fn _is_future<F: Future>(_: &F) {}
