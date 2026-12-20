//! The Resources app's live schema: what its own view reads, as queries
//! that are answered again when their answer changes
//! (gofractally/psibase#2583).
//!
//! A view prepares its queries against the schema this module's [`Root`]
//! publishes (`schema.bin` beside the crate's manifest; the same as text,
//! with every field's description, is `schema.graphql`), opens each with
//! `live`, and is handed the first answer at once and the next whenever
//! what the query selects changed. It keeps no event handler, no timer,
//! and never decides when to read again.
//!
//! HOW AN ANSWER IS MADE. A resolver never waits and asks nobody. Each
//! field is one of the plugin's own reads (the methods of `Api`): the
//! resolver NOTES the read it needs ([`Need`]) and answers null for the
//! moment; [`evaluate`] makes the noted reads and runs the query once more
//! over what they answered. What was read is kept FOR EVERY OPEN QUERY
//! (one read however many views show it) until something is said to have
//! changed it.
//!
//! WHEN IT IS MADE AGAIN, AND WHAT IS READ FOR IT. Nothing is read because
//! time passed. What says that something changed:
//! - THE SERVICE'S BILLING EVENT (`Billed`, to the payer alone, one for
//!   each transaction the account paid for): the account's fuel and disk
//!   after it are in the event, and are put into what is kept WITH NO
//!   READ ([`billed`]); the row it adds to the history is kept as "seen".
//! - THE SERVICE'S BLOCK EVENT (`Summary`, to everybody; specified, and
//!   not emitted yet: gofractally/psibase#2451): the network's figures are
//!   in the event, and replace the overview that is kept with no read
//!   ([`network`]). Until the service emits it the network's figures are
//!   as of the last time they were read.
//! - THE PLUGIN'S OWN COMMAND, once applied (`reserve`, `give_back`,
//!   `fill`, `keep_history`, `set_auto_fill`): what it may have changed is
//!   read again by the queries that select it ([`own_changed`],
//!   [`all_changed`]).
//! - THE WALLET'S WORD that the fuel escrow it holds for the account
//!   changed (a live query of the wallet's plugin, `heldBy`: a refill made
//!   by anybody): the fuel is read again ([`own_changed`]).
//! - The subscription was lost and made again (events may have been
//!   missed), or another account signed in: everything is read again.
//!
//! WHO MAY OPEN ONE: this app's own view, and nobody else (the dock
//! speaks as the app's own view). `fuel`, `autoFill`, `holding`,
//! `ownBars`, `history` and `seen` are the signed-in account's own and
//! fail for nobody; the rest is the network's and is anybody's to see.
//!
//! A read that failed FAILS ITS FIELD: it is null and its reason is among
//! the answer's errors, in the plugin's words. The failure is KEPT, and
//! the read is made again when the view opens the query anew (its "Try
//! again"), or when something is said to have changed.

use crate::{disk, ApiHandler, Fuel, Setting, Vserver};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, envelope, host, Result, Signal};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

thread_local! {
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// How many times what is the account's own was said to need reading.
    static OWN: Cell<u64> = const { Cell::new(0) };
    /// The same, of the network's figures.
    static NET: Cell<u64> = const { Cell::new(0) };
    /// What was read, for every open query: each read with the counts it
    /// was made at, and the account it was made for.
    static KEPT: RefCell<Kept> = RefCell::default();
    /// The node sends this plugin its service's events now.
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
    /// The newest block anything kept is known to be as of.
    static BLOCK: Cell<u32> = const { Cell::new(0) };
}

/// The most rows of "seen" that are kept.
pub const MAX_SEEN: usize = 100;

#[derive(Default)]
struct Kept {
    user: String,
    reads: BTreeMap<Need, (u64, Read)>,
    /// What the account's transactions did to its disk since the plugin
    /// began to listen, newest first, each with its number: from the
    /// billing events.
    seen: Vec<(u64, disk::Move)>,
    /// How many rows were ever put into `seen`: the number of the next.
    seen_count: u64,
}

/// What a read answered: its value, or the failure's words.
type Read = std::result::Result<Rc<dyn Any>, String>;

/// One read of the plugin's that a field is answered from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Fuel,
    AutoFill,
    Overview,
    Bars(u32),
    Params,
    Holding,
    OwnBars(u32),
    History { count: u32, before: String },
    Quote(u64),
}

impl Need {
    /// The count of changes the read is as of.
    fn count(&self) -> u64 {
        let (own, net) = (OWN.with(Cell::get), NET.with(Cell::get));
        match self {
            // What is older than a row does not change.
            Need::History { before, .. } if !before.is_empty() => 0,
            Need::Fuel
            | Need::AutoFill
            | Need::Holding
            | Need::OwnBars(_)
            | Need::History { .. } => own,
            Need::Overview | Need::Bars(_) | Need::Params => net,
            // (A quote is of the market and, signed in, of the account.)
            Need::Quote(_) => own.wrapping_add(net),
        }
    }
}

fn tell() {
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// What is the account's own is to be read again by the queries that
/// select it.
pub fn own_changed() {
    let _ = OWN.try_with(|n| n.set(n.get() + 1));
    tell();
}

/// Everything is to be read again.
pub fn all_changed() {
    let _ = OWN.try_with(|n| n.set(n.get() + 1));
    let _ = NET.try_with(|n| n.set(n.get() + 1));
    tell();
}

/// Whether the node sends the plugin its service's events now.
pub fn followed(now: bool) {
    if FOLLOWED.try_with(|f| f.replace(now)).unwrap_or(now) != now {
        tell();
    }
}

/// A block something kept is as of.
pub fn at_block(block: u32) {
    let _ = BLOCK.try_with(|b| b.set(b.get().max(block)));
}

/// THE SERVICE'S BILLING EVENT for the signed-in account, applied in
/// `block`: its disk after the transaction (`live`; none: the plugin does
/// not yet know what the figures are said in) and its fuel as the plugin
/// now holds it (`fuel`; none: not read yet). What is kept follows WITH NO
/// READ; what cannot follow is read again.
pub fn billed(block: u32, live: Option<&disk::AfterBilled>, fuel: Option<Fuel>) {
    at_block(block);
    let folded = KEPT
        .try_with(|kept| {
            let mut kept = kept.borrow_mut();
            let (own, mut folded) = (OWN.with(Cell::get), true);
            match (kept.reads.get(&Need::Fuel), fuel) {
                (Some((_, Ok(_))), Some(fuel)) => {
                    kept.reads.insert(Need::Fuel, (own, Ok(Rc::new(fuel))));
                }
                (None, _) => {}
                _ => folded = false,
            }
            let holding = match kept.reads.get(&Need::Holding) {
                Some((_, Ok(held))) => held.downcast_ref::<disk::Holding>().cloned(),
                _ => None,
            };
            match (holding, live) {
                (Some(holding), Some(live)) => {
                    let next = disk::Holding {
                        reserved: live.reserved,
                        in_use: live.in_use,
                        reserved_text: live.reserved_text.clone(),
                        in_use_text: live.in_use_text.clone(),
                        avg_cost_text: live.avg_cost_text.clone(),
                        cost_in_use_text: live.cost_in_use_text.clone(),
                        cost_in_use_per_mb_text: live.cost_in_use_per_mb_text.clone(),
                        give_back_text: live.give_back_text.clone(),
                        give_back_per_mb_text: live.give_back_per_mb_text.clone(),
                        ..holding
                    };
                    kept.reads.insert(Need::Holding, (own, Ok(Rc::new(next))));
                }
                (None, _) if !kept.reads.contains_key(&Need::Holding) => {}
                _ => folded = false,
            }
            if let Some(live) = live {
                // (A transaction that touched no disk is no row.)
                if !live.row.kinds.is_empty() {
                    let number = kept.seen_count;
                    kept.seen_count += 1;
                    kept.seen.insert(0, (number, live.row.clone()));
                    kept.seen.truncate(MAX_SEEN);
                }
            }
            folded
        })
        .unwrap_or(true);
    if folded {
        tell();
    } else {
        own_changed();
    }
}

/// THE SERVICE'S BLOCK EVENT: the network's figures as of a new block.
/// The overview that is kept is this one, with no read.
pub fn network(overview: disk::Overview) {
    at_block(overview.block);
    let _ = KEPT.try_with(|kept| {
        let net = NET.with(Cell::get);
        kept.borrow_mut()
            .reads
            .insert(Need::Overview, (net, Ok(Rc::new(overview))));
    });
    tell();
}

/// The rows a query's `seen` answers, and that the newest page of the
/// kept history was read: where the network keeps the account's history,
/// what was seen is in that page now.
fn history_read(history_on: bool) {
    if history_on {
        let had = KEPT.with(|kept| !std::mem::take(&mut kept.borrow_mut().seen).is_empty());
        if had {
            // (The queries that select `seen` are answered again.)
            tell();
        }
    }
}

fn kept<T: 'static>(value: T) -> Result<Rc<dyn Any>> {
    Ok(Rc::new(value))
}

/// Makes one read.
async fn read(need: &Need) -> Result<Rc<dyn Any>> {
    let plugin = Vserver;
    match need {
        Need::Fuel => kept(plugin.fuel().await?),
        Need::AutoFill => kept(plugin.auto_fill().await?),
        Need::Overview => {
            let overview = plugin.overview().await?;
            at_block(overview.block);
            kept(overview)
        }
        Need::Bars(days) => kept(plugin.bars(*days).await?),
        Need::Params => kept(plugin.params().await?),
        Need::Holding => kept(plugin.holding().await?),
        Need::OwnBars(days) => kept(plugin.own_bars(*days).await?),
        Need::History { count, before } => {
            let history = plugin.history(*count, before.clone()).await?;
            if before.is_empty() {
                let on = match plugin.holding().await {
                    Ok(holding) => holding.history_on,
                    Err(_) => false,
                };
                history_read(on);
            }
            kept(history)
        }
        Need::Quote(bytes) => kept(plugin.quote(*bytes).await?),
    }
}

/// What one run of a query is answered from.
pub struct Root {
    /// What this run selected and is not kept.
    needs: RefCell<Vec<Need>>,
    /// The number of the first row of `seen` that came after the query
    /// was opened: a view is told what was seen SINCE IT OPENED.
    since: u64,
}

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

impl Root {
    /// For a query opened when `since` rows had been seen ([`seen_so_far`]).
    pub fn new(since: u64) -> Root {
        Root {
            needs: RefCell::default(),
            since,
        }
    }

    /// The read's answer; `None`: it is not kept (noted, and made before
    /// the next run).
    fn get<T: Clone + 'static>(&self, need: Need) -> std::result::Result<Option<T>, String> {
        let held = KEPT.with(|kept| kept.borrow().reads.get(&need).map(|(_, read)| read.clone()));
        match held {
            Some(Ok(value)) => Ok(value.downcast_ref::<T>().cloned()),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.borrow_mut().push(need);
                Ok(None)
            }
        }
    }

    /// A field that is the signed-in account's own.
    fn own<T: Clone + 'static>(&self, need: Need) -> std::result::Result<Option<T>, String> {
        if host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        self.get(need)
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`. EVERY FIELD IS FOR THE APP'S OWN VIEW.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The account this answer is of: who is signed in where the plugin
    /// runs; empty for nobody. A view that shows one account selects it
    /// with what it shows, and shows nothing of an answer that names
    /// another.
    fn user(&self) -> String {
        host::user()
    }

    /// The signed-in account's fuel: whether the network bills
    /// (`enabled`; where it does not, the rest is 0), the token fuel is
    /// bought with, what the account has (`balance`: its credit with the
    /// resource service and what waits in its fuel escrow, each also said
    /// apart) and the level it is topped up to on this device
    /// (`capacity`). Amounts are in the billing token's smallest unit, as
    /// digits, and as the service writes them (`...Text`). Answered again
    /// when any of it changes: a transaction the account paid for (the
    /// service's billing event says the credit that remains: no read), a
    /// refill by anybody (the wallet says the escrow changed), the
    /// auto-fill setting, the plugin's own commands. It fails with
    /// `not-signed-in` for nobody. A query may select it alone.
    fn fuel(&self) -> std::result::Result<Option<Fuel>, String> {
        self.own(Need::Fuel)
    }

    /// The account's auto-fill setting ON THIS DEVICE: whether the client
    /// fills the fuel, below what percent of the top-up level, and the
    /// account's own level (empty: its first fuel). `at` 0: nothing is
    /// kept here, and these are the defaults. Answered again when it is
    /// set here. It fails with `not-signed-in` for nobody.
    fn auto_fill(&self) -> std::result::Result<Option<Setting>, String> {
        self.own(Need::AutoFill)
    }

    /// What every account sees of the network's resources: the price now
    /// of CPU time, network use and disk, the disk surge fee, what the
    /// network's disk is allocated to, and the block it is as of.
    /// `billing` false: the network does not bill, and the rest is empty.
    /// Nobody's own. Answered again with the service's block event (its
    /// figures replace these with no read; the service does not emit it
    /// yet: gofractally/psibase#2451) and after the plugin's own
    /// commands; otherwise it is as of `block`.
    fn overview(&self) -> std::result::Result<Option<disk::Overview>, String> {
        self.get(Need::Overview)
    }

    /// The bars every chart draws over a range of `days` (7, 30, 90 or
    /// 365), oldest first, the last one the bar still open (`complete`
    /// false; it began at `time`, a second since 1970, and a view brings
    /// it up to `overview`). Nobody's own. Read when the query is opened
    /// and after the plugin's own commands.
    fn bars(&self, days: u32) -> std::result::Result<Option<Vec<disk::Bar>>, String> {
        self.get(Need::Bars(days))
    }

    /// The network's settings, to read: each with its value in plain
    /// words. Nobody's own. Read when the query is opened (the service
    /// emits no event when a setting is changed).
    fn params(&self) -> std::result::Result<Option<Vec<disk::Param>>, String> {
        self.get(Need::Params)
    }

    /// The signed-in account's disk: what it holds reserved and in use,
    /// what the reservation cost, and what giving it back pays now.
    /// Answered again with each transaction the account paid for (the
    /// service's billing event says its disk after it: no read) and after
    /// the plugin's own commands. It fails with `not-signed-in` for
    /// nobody, and in the plugin's words where the network does not bill.
    fn holding(&self) -> std::result::Result<Option<disk::Holding>, String> {
        self.own(Need::Holding)
    }

    /// The signed-in account's disk at the end of each bar of a range of
    /// `days`, oldest first, from its kept records: empty for an account
    /// whose history the network does not keep. Read when the query is
    /// opened and after the plugin's own commands.
    fn own_bars(&self, days: u32) -> std::result::Result<Option<Vec<disk::OwnBar>>, String> {
        self.own(Need::OwnBars(days))
    }

    /// What each of the signed-in account's transactions did to its disk,
    /// newest first, as the network kept it: `count` rows (at most 100)
    /// older than `before` (a cursor an earlier answer gave; empty: the
    /// newest). None for an account whose history is not kept. The newest
    /// page is read when the query is opened and after the plugin's own
    /// commands (what came since is in `seen`); a page before a cursor
    /// stays as it was read.
    fn history(
        &self,
        count: u32,
        before: String,
    ) -> std::result::Result<Option<disk::History>, String> {
        self.own(Need::History {
            count: count.clamp(1, pcp::page::MAX_PAGE),
            before,
        })
    }

    /// What the signed-in account's transactions did to its disk SINCE
    /// THIS QUERY WAS OPENED (and, for an account whose history is kept,
    /// since the newest page of `history` was last read), newest first,
    /// at most 100: a row for each billing event the service sent, with
    /// no read. A view lists these above `history`.
    fn seen(&self) -> std::result::Result<Vec<disk::Move>, String> {
        if host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        Ok(KEPT.with(|kept| {
            kept.borrow()
                .seen
                .iter()
                .filter(|(number, _)| *number >= self.since)
                .map(|(_, row)| row.clone())
                .collect()
        }))
    }

    /// What reserving `bytes` costs now, in its parts, and what giving
    /// `bytes` back pays now: for the signed-in account, or for nobody
    /// (the market's price alone). An estimate, and it says so. Answered
    /// again when the account's disk or the network's figures are read
    /// again.
    fn quote(&self, bytes: u64) -> std::result::Result<Option<disk::Quote>, String> {
        self.get(Need::Quote(bytes))
    }
}

/// One answer of a live query: the query run over the reads it selects,
/// each made when it was first selected and again when something was said
/// to have changed it.
pub async fn evaluate(query: &[u8], since: u64) -> Result<Live> {
    // Another account's reads are nobody's now; what was read before the
    // last change is read again if a query selects it.
    let user = host::user();
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.user != user {
            *kept = Kept {
                user,
                // (The rows' numbers go on: a query opened before is told none of another account's.)
                seen_count: kept.seen_count,
                ..Kept::default()
            };
        }
        kept.reads.retain(|need, (at, _)| *at == need.count());
    });
    // (Each round makes the reads the round before noted; a query selects
    // a fixed set of them, so the second round has them all.)
    for _ in 0..3 {
        let (answer, needs) = {
            let root = Root::new(since);
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.needs.take())
        };
        if needs.is_empty() {
            return Ok(Live {
                block: BLOCK.with(Cell::get),
                // (Nothing is shown before the chain has said it.)
                pending: false,
                followed: FOLLOWED.with(Cell::get),
                answer,
            });
        }
        for need in needs {
            if KEPT.with(|kept| kept.borrow().reads.contains_key(&need)) {
                continue;
            }
            // (The count as it was before the read was asked: a change
            // said while it is on its way makes it be read again.)
            let now = need.count();
            let read = match read(&need).await {
                Ok(value) => Ok(value),
                Err(e) => Err(e.text().to_string()),
            };
            let asked_for = host::user();
            KEPT.with(|kept| {
                let mut kept = kept.borrow_mut();
                // (An answer for an account that has since signed out is nobody's.)
                if kept.user == asked_for {
                    kept.reads.insert(need, (now, read));
                }
            });
        }
    }
    Err(pcp::Error::new("what the query selects could not be read"))
}

/// How many rows of `seen` there have ever been.
pub fn seen_so_far() -> u64 {
    KEPT.with(|kept| kept.borrow().seen_count)
}

/// Who may open a live query: this app's own view.
pub fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// Serves the live query the running task was asked: see the module.
///
/// An item's `block` is the newest block the plugin knew of when this
/// answer was FIRST given: an answer that is the same as the one before
/// is the same item, and is not sent again because blocks went by.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    if !own_view() {
        return Err(pcp::Error::new(
            "a live query is opened by the Resources app's own view",
        ));
    }
    // OPENED (ANEW): a read that failed is made again. This is what a
    // view's "Try again" does; nothing else retries.
    KEPT.with(|kept| kept.borrow_mut().reads.retain(|_, (_, read)| read.is_ok()));
    tell();
    let changed = CHANGED.with(Signal::clone);
    let since = seen_so_far();
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        let mut item = evaluate(&query, since).await?;
        let mut last = last.borrow_mut();
        if let Some(was) = last.as_ref() {
            if (was.pending, was.followed, &was.answer)
                == (item.pending, item.followed, &item.answer)
            {
                item.block = was.block;
            }
        }
        *last = Some(item.clone());
        Ok(item)
    })
    .await
}
