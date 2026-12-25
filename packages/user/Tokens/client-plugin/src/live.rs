//! The wallet's live schema (`tokens_client_api::live`): what the wallet's
//! own view reads, as queries that are answered again when their answer
//! changes (gofractally/psibase#2583).
//!
//! A view prepares its queries against the schema this module's [`Root`]
//! publishes (`api/schema.bin`) when it is built, opens each with `live`,
//! and is handed the first answer at once and the next whenever what the
//! query selects changed. It keeps no event handler and never decides
//! when to ask again.
//!
//! HOW AN ANSWER IS MADE. A resolver never waits and asks nobody. Each
//! field is one of the plugin's own reads (`plugin::Tokens`, the methods a
//! view used to call one by one): the resolver NOTES the read it needs
//! ([`Need`]) and answers null for the moment; [`evaluate`] makes the
//! noted reads and runs the query once more over what they answered. So
//! what a field says, who it is said to and how it fails are the method's
//! own: nothing is decided twice.
//!
//! ITS ACCOUNTS ARE NAMED HERE (gofractally/psibase#2608). An answer goes
//! to its view as bytes: a hashed account is written by its spelling in
//! the plugin or nowhere. So what every read answered is held with its
//! accounts named ([`kept`], by the one table of `named`), the host asked
//! once for the spellings the reads of a round lacked. An account the
//! host has no spelling for stays the `#` text of its number; the user's
//! own account is always what `user` says.
//!
//! WHEN IT IS MADE AGAIN. Whenever the plugin tells its views that
//! something changed ([`announce`]: every event of `api::events`). A read
//! is made again only if something of the chain or of the user's own
//! settings was said to have changed since it was made (`data`): a change
//! of the liveness alone (live, silent, live) makes no read. A page of
//! HISTORY is read again only when the wallet took a movement that names
//! the user ([`announce_moves`]), and a page after a cursor never: what
//! is older than an entry does not change.
//!
//! A READ MADE BECAUSE OF AN EVENT IS OF THE EVENT'S BLOCK, OR IT IS NOT
//! THE ANSWER. The node answers a read from the head it has, which can be
//! a block behind the event it has just sent. So a read of the node made
//! here names the block the tables had come to when it was first made
//! after the change (the event's block: `state::read_floor`) as the least
//! its answer may be of, asked with `host::read_at`, and the answer says
//! the block it was read at. One stamped BELOW that block is not taken
//! ([`Outcome::Behind`]): what was taken before stays what the query is
//! answered from (so nothing is sent: there is nothing new to say), it is
//! not held as read, and the read is made again, FOR THE SAME BLOCK, when
//! the plugin is next told anything ([`announce`]: the subscription's
//! next update at the latest). The block asked for does not rise with the
//! blocks that go by meanwhile: a node that stays one block behind the
//! head is at the event's block with the next update, and its answer is
//! taken then. Nothing here waits on a clock or asks twice in a row.
//!
//! EVERY SUCH READ IS MADE WITH ONE FUNCTION, `plugin::read_as_of`, which
//! is where the block is named and the stamp is looked at. The fields
//! made so: `heldBy`, `userBalances` and `token`/`tokens` (a token the
//! wallet's tables do not hold), `tokenStats`, `addressAt`, `custody`,
//! `acceptance`, `findToken`, `history` and `addressHistory`,
//! and `issuedTokens` (the plugin's own list: its first read, and the
//! details of a token an event says the user created:
//! `state::refresh_issued`, `state::issued_set`). `acceptances` asks the
//! node nothing: it is of the wallet's own tables.
//!
//! THE BLOCK OF A QUERY'S FIRST READ, which no event caused: the block
//! the tables are at when it is made (the wallet's subscription was
//! answered at it, or an event or the user's own command brought them to
//! it): what the query says beside it is of that block, and an answer of
//! before it would be older than its neighbours. Where the tables are at
//! none yet (nobody signed in; no first answer), it names none (0), and
//! whatever the node answers is taken: there is nothing to hold it to.
//!
//! WHO MAY OPEN ONE, AND WHAT EACH IS ANSWERED. The wallet's own view, or
//! another app's plugin (`callers::Caller::Live`, held before the query is
//! read). Every field then has ONE rule, which is the rule of the call the
//! field is made of; a field asked by somebody it is not for FAILS (it is
//! null and its reason is among the answer's errors), and nobody is ever
//! asked anything because of a query:
//! - the wallet's own view: every field but `heldBy`, `userBalances` and
//!   `acceptances` (its own keyed list of balances is `balancesOf`);
//! - another app's plugin: `heldBy` (the rows whose trustee is THAT app,
//!   by the broker's stamp, never an argument: no grant, as `held_by_app`);
//!   `userBalances` and `acceptances` (the person's own balances and
//!   accepted tokens: only for its own page and with the person's read
//!   grant, as `balance_of_user` and `acceptances`; without it the field
//!   fails `not-granted`); `tokens` (what is public, for a signed-in user).
//!   Every other field fails for it: [`NOT_YOURS`].
//!
//! BEFORE THE FIRST ANSWER of the wallet's own subscription a field of the
//! user's lists is null and `liveness.state` says `starting`: a view is
//! answered at once and can say that it is connecting. If the node refused
//! the wallet's query the field FAILS with the node's word (it is null and
//! its reason is among the answer's errors).

use crate::api::live_schema::MAX_TOKENS;
use crate::api::{self, ApiHandler};
use crate::callers;
use crate::coins;
use crate::display;
use crate::named::Named;
use crate::own_list;
use crate::plugin::{self, AsOf, Tokens};
use crate::state;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, host, Page, Result, Signal};
use psio::graphql::Connection;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

thread_local! {
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// How many times something of the chain, or of what the user keeps,
    /// was said to have changed.
    static DATA: Cell<u64> = const { Cell::new(0) };
    /// How many times the wallet took a movement that names the user (or
    /// read its view anew): when the newest page of a history may be
    /// another.
    static MOVES: Cell<u64> = const { Cell::new(0) };
    /// A change was announced and the update it is part of is not known
    /// to be whole yet ([`settled`]).
    static UNSETTLED: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// How many times the person changed their own list of tokens (a name
    /// of their own, the order, the groups: `own_list`).
    static OWN_LIST: Cell<u64> = const { Cell::new(0) };
}

thread_local! {
    /// How many times a token's registered picture was read (`coins`).
    static COINS: Cell<u64> = const { Cell::new(0) };
}

/// Says that a picture an open query may show was read (`coins`): the
/// queries that select coins are answered from what is had now, and
/// nothing else is read again: it is no change of the chain's.
pub fn announce_coins() {
    let _ = COINS.try_with(|n| n.set(n.get() + 1));
    let _ = CHANGED.try_with(Signal::notify_all);
}

thread_local! {
    /// How many times a trustee's name of a kind of account was read, or
    /// changed (`display`).
    static KINDS: Cell<u64> = const { Cell::new(0) };
}

/// Says that something registered to be shown of a token was read, or
/// changed (`display`): every open query is evaluated again and answers
/// from what is held now. `kinds`: a trustee's name of a kind of account
/// is among it; the rows of a token are worded with those, and are read
/// again. Nothing else is read again: it is no change of the wallet's
/// rows.
pub fn announce_display(kinds: bool) {
    if kinds {
        let _ = KINDS.try_with(|n| n.set(n.get() + 1));
    }
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// Says that the person changed their own list of tokens on this device
/// (`own_list`): the row kept of it is read again by the open queries
/// that select it, and nothing else is: it is no change of the chain's.
pub fn announce_own_list() {
    let _ = OWN_LIST.try_with(|n| n.set(n.get() + 1));
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// Says that history may have moved: a movement that names the user was
/// taken, or the wallet's view was read anew. The newest page of each
/// history an open query selects is read again.
pub fn announce_moves() {
    let _ = MOVES.try_with(|m| m.set(m.get() + 1));
    let _ = UNSETTLED.try_with(|u| u.set(true));
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// Says that what a live query selects may have changed: every open query
/// is evaluated again, and answered again if its answer differs. `data`:
/// something of the chain or of the user's own settings changed (false:
/// only how current the wallet is).
pub fn announce(data: bool) {
    if data {
        let _ = DATA.try_with(|d| d.set(d.get() + 1));
        let _ = UNSETTLED.try_with(|u| u.set(true));
    }
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// THE WALLET'S TABLES ARE WHOLE AGAIN after an update of several steps
/// (`state`: its rows written, what changed said one by one, then the view
/// put in place). A query that was evaluated in between read part of the
/// old and part of the new, at a count nothing raises again: so if a
/// change was announced since the last call here, everything counts as
/// changed once more. (Where no query ran in between, nothing was read at
/// the count before, and nothing is read twice.)
pub fn settled() {
    if UNSETTLED.try_with(|u| u.replace(false)).unwrap_or(false) {
        let _ = DATA.try_with(|d| d.set(d.get() + 1));
        let _ = MOVES.try_with(|m| m.set(m.get() + 1));
        let _ = CHANGED.try_with(Signal::notify_all);
    }
}

fn data() -> u64 {
    DATA.with(Cell::get)
}

fn moves() -> u64 {
    MOVES.with(Cell::get)
}

/// The count of changes no read was made at: what is kept under it is
/// for one answer only.
const NOT_HELD: u64 = u64::MAX;

/// The count of a read whose last answer was of before the block it was
/// asked for: what is kept under it is what was taken BEFORE (the query is
/// answered from it meanwhile), for one answer only: the read is made
/// again with the next.
const BEHIND: u64 = u64::MAX - 1;

/// What a read answered, as it is held: its accounts written by their
/// names (`named`), as they are known when this is called.
type Worded = Box<dyn Fn() -> Rc<dyn Any>>;

/// What became of one read.
enum Outcome {
    /// Its answer, to be named ([`kept`]).
    Taken(Worded),
    /// The wallet's subscription has not been answered yet (the read
    /// would wait for it).
    NotYet,
    /// The node answered from before the block the read was made for:
    /// that is no answer.
    Behind,
}

/// A field of the wallet's own view, asked by another app's plugin.
pub const NOT_YOURS: &str = "this is for the wallet's own view";
/// A field for another app's plugin, asked by the wallet's own view.
pub const FOR_AN_APP: &str =
    "this is for another app's plugin: the wallet's own view reads its own lists";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

thread_local! {
    /// The number of the last transfer that changed each address, as the
    /// service's events said it since this plugin started.
    static LAST: RefCell<BTreeMap<(u32, tokens_core::ledger::Addr), u64>> = RefCell::default();
}

/// Notes, from a block's events, the number of each transfer at the two
/// addresses it moved funds between.
pub fn note_transfers(events: &[tokens_core::events::Event]) {
    let _ = LAST.try_with(|last| {
        let mut last = last.borrow_mut();
        for event in events {
            if let tokens_core::events::Event::Transferred {
                token,
                seq,
                from,
                to,
                ..
            } = event
            {
                last.insert((*token, *from), *seq);
                last.insert((*token, *to), *seq);
            }
        }
    });
}

/// The number of the last transfer that changed the row at `addr`, if an
/// event said one since the plugin started.
pub fn last_change(token: u32, addr: &tokens_core::ledger::Addr) -> Option<u64> {
    LAST.with(|last| last.borrow().get(&(token, *addr)).copied())
}

/// Who opened the query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    /// The wallet's own view.
    Own,
    /// Another app's plugin.
    App,
}

/// An address as a query names one.
type Address = (String, String, u8, u64);

/// One read of the plugin's that a field is answered from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Balances(u32),
    Waiting(u32),
    HeldForMe(u32),
    Mentioned,
    Figures(u32),
    Groups {
        token: u32,
        rows: u32,
    },
    Token(u32),
    FindToken(String),
    TokenStats(u32),
    IssuedTokens(u32),
    Acceptance(u32),
    AddressAt {
        token: u32,
        address: Address,
    },
    Custody {
        token: u32,
        custodian: String,
        kind: u8,
    },
    Permissions(u32),
    Readers(u32),
    /// `after`: the number of the entry the page comes after; 0 for the
    /// newest page.
    History {
        token: u32,
        first: u32,
        after: u64,
    },
    AddressHistory {
        token: u32,
        address: Address,
        first: u32,
    },
    /// The user's own balance of one token, for the wallet's own view.
    OwnBalance(u32),
    /// What the ASKING app holds for the user in one token.
    HeldBy(u32),
    /// The user's own balance of one token, under the read grant.
    UserBalance(u32),
    /// The tokens the user accepted or rejected, under the read grant.
    Acceptances(u32),
    /// One request another app made of the wallet, by its id.
    Request(String),
    /// What the person made of their list of tokens on this device: the
    /// row the host keeps (`own_list::OwnList`), by the NUMBER of the
    /// account it is asked for (the one signed in when a query is
    /// answered). The number is part of what was read: a row read for one
    /// account is never what another's query is answered from, though no
    /// host signs a second account into a live instance.
    OwnList(u64),
    /// The coins of these tokens, as far as their pictures are had
    /// (`coins::shown`): each with the content id of its picture where
    /// that may be read for this person, as the field decided it.
    Coins(Vec<coins::Wanted>),
}

impl Need {
    /// The count of changes the read is as of: what it was made at, while
    /// nothing it says can have changed.
    fn count(&self) -> u64 {
        match self {
            // A page of history after an entry: what is older than an
            // entry stays as it is.
            Need::History { after, .. } if *after != 0 => 0,
            Need::History { .. } | Need::AddressHistory { .. } => moves(),
            // (The device's, and changed only by this plugin's own
            // intents: no event of the chain makes it be read again.)
            Need::OwnList(_) => OWN_LIST.with(Cell::get),
            // (Had from what this plugin holds, at no cost: taken again
            // with every change, so that what an earlier list of tokens
            // was answered from is let go.)
            Need::Coins(_) => data().wrapping_add(COINS.with(Cell::get)),
            // (Its holdings are called what their trustees named their
            // kinds of account: `display`.)
            Need::Groups { .. } => data().wrapping_add(KINDS.with(Cell::get)),
            _ => data(),
        }
    }

    /// Whether the read is of the user's own lists, which the wallet's one
    /// subscription fills: before its first answer there is nothing to say.
    fn of_the_wallet(&self) -> bool {
        matches!(
            self,
            Need::Balances(_)
                | Need::Waiting(_)
                | Need::HeldForMe(_)
                | Need::Mentioned
                | Need::Figures(_)
                | Need::Groups { .. }
                | Need::OwnBalance(_)
        )
    }
}

/// What a read answered: its value, or the failure's words.
type Read = std::result::Result<Rc<dyn Any>, String>;

/// The reads one open query has made, each with the count of changes
/// ([`data`]) it was made at.
///
/// And, of each read the node last answered from before the block it was
/// made for ([`Outcome::Behind`]): the count of changes and the block it
/// was made for, which it is made for again while that count stands.
#[derive(Default)]
pub struct Held(BTreeMap<Need, (u64, Read)>, BTreeMap<Need, (u64, u32)>);

fn connection<T>(page: pcp::Connection<T>) -> Connection<T> {
    let (previous, next) = (
        page.page_info.has_previous_page,
        page.page_info.has_next_page,
    );
    Connection::new(
        page.edges.into_iter().map(|edge| (edge.cursor, edge.node)),
        previous,
        next,
    )
}

fn address(a: &Address) -> api::Address {
    api::Address {
        trustee: a.0.clone(),
        beneficiary: a.1.clone(),
        kind: a.2,
        tag: a.3,
        name: String::new(),
    }
}

/// A page of a history as a query has it: each entry's cursor is its
/// NUMBER (the service's sequence number of the transfer), typed, where
/// the plugin's own list writes it in decimal digits.
fn numbered(page: pcp::Connection<api::Activity>) -> Result<Connection<api::Activity, u64>> {
    let (previous, next) = (
        page.page_info.has_previous_page,
        page.page_info.has_next_page,
    );
    // (Where the list goes on from: the number of the last entry the
    // service READ, which is past the last entry of a page that left some out.)
    let end = page.page_info.end_cursor.parse::<u64>().ok();
    let mut rows = Vec::with_capacity(page.edges.len());
    for edge in page.edges {
        let number = edge
            .cursor
            .parse::<u64>()
            .map_err(|_| pcp::Error::new("a history entry has no number"))?;
        rows.push((number, edge.node));
    }
    let mut numbered = Connection::new(rows, previous, next);
    if end.is_some() {
        numbered.page_info.end_cursor = end;
    }
    Ok(numbered)
}

fn page(first: u32, after: u64) -> Page {
    if after == 0 {
        Page::first(first)
    } else {
        Page::after(first, after.to_string())
    }
}

/// WHAT A LIVE QUERY IS ANSWERED FROM IS HELD WITH ITS ACCOUNTS NAMED: the
/// one way a read's answer becomes an [`Outcome`]. The answer goes to its
/// view as bytes, so a hashed account is given its spelling here or
/// nowhere (`named`: one table of which members are accounts; a value
/// with no entry there is not a [`Named`] and cannot be kept).
///
/// What was read is kept as it was read, and named from it each time it
/// is asked for: [`evaluate`] names all the reads of a round, has the
/// host asked ONCE for the spellings they lacked, and names the same
/// values again. Nothing is read twice to be named.
fn kept<T: Named + Clone + 'static>(value: T) -> Result<Outcome> {
    Ok(Outcome::Taken(Box::new(move || {
        let mut named = value.clone();
        named.name();
        Rc::new(named) as Rc<dyn Any>
    })))
}

/// What a read of the node made for a block came to, as this read's outcome.
fn asked<T: Named + Clone + 'static>(read: AsOf<T>) -> Result<Outcome> {
    match read {
        AsOf::Taken(value) => kept(value),
        AsOf::Behind => Ok(Outcome::Behind),
    }
}

/// Makes one read. `floor`: the block a read of the node made here is for
/// (its answer is of that block or later, or [`Outcome::Behind`]).
async fn read(need: &Need, floor: u32) -> Result<Outcome> {
    if need.of_the_wallet() && !host::user().is_empty() && !state::answered()? {
        return Ok(Outcome::NotYet);
    }
    let wallet = Tokens;
    match need {
        Need::Balances(first) => kept(connection(wallet.balances(Page::first(*first)).await?)),
        Need::Waiting(first) => kept(connection(wallet.waiting(Page::first(*first)).await?)),
        Need::HeldForMe(first) => kept(connection(wallet.held_for_me(Page::first(*first)).await?)),
        Need::Mentioned => {
            let waiting = wallet.waiting(Page::first(pcp::page::MAX_PAGE)).await?;
            let held = wallet.held_for_me(Page::first(pcp::page::MAX_PAGE)).await?;
            let ids: std::collections::BTreeSet<u32> = waiting
                .edges
                .iter()
                .map(|e| e.node.token_id)
                .chain(held.edges.iter().map(|e| e.node.token_id))
                .collect();
            let mut tokens = Vec::new();
            for id in ids {
                if let Some(token) = wallet.token(id).await? {
                    tokens.push(token);
                }
            }
            kept(tokens)
        }
        Need::Figures(first) => kept(connection(wallet.figures(None, Page::first(*first)).await?)),
        Need::Groups { token, rows } => kept(wallet.groups(*token, None, *rows).await?),
        Need::Token(id) => asked(plugin::token_as_of(*id, floor).await?),
        // (What these ask of the node is asked for the block of the
        // change: see the module.)
        Need::FindToken(name) => asked(plugin::find_token_as_of(name, floor).await?),
        Need::TokenStats(id) => asked(plugin::token_stats_as_of(*id, floor).await?),
        // (The list is the plugin's own table, which the events keep; its
        // first read of the node is for the block the tables were at
        // then: `state::refresh_issued`.)
        Need::IssuedTokens(first) => asked(
            plugin::issued_tokens_as_of(Page::first(*first))
                .await?
                .map(connection),
        ),
        Need::Acceptance(token) => asked(plugin::acceptance_state_as_of(*token, floor).await?),
        Need::AddressAt { token, address: a } => {
            asked(plugin::address_at_as_of(*token, address(a), floor).await?)
        }
        Need::Custody {
            token,
            custodian,
            kind,
        } => asked(plugin::custody_as_of(*token, custodian.clone(), *kind, floor).await?),
        Need::Permissions(first) => {
            kept(connection(wallet.permissions(Page::first(*first)).await?))
        }
        Need::Readers(first) => kept(connection(wallet.readers(Page::first(*first)).await?)),
        Need::History {
            token,
            first,
            after,
        } => match plugin::history_as_of(*token, page(*first, *after), None, floor).await? {
            AsOf::Taken(rows) => kept(numbered(rows)?),
            AsOf::Behind => Ok(Outcome::Behind),
        },
        Need::OwnBalance(token) => kept(plugin::own_balance(*token).await?),
        Need::HeldBy(token) => asked(plugin::held_by(*token, floor).await?),
        Need::UserBalance(token) => asked(plugin::balance_of_user_as_of(*token, floor).await?),
        // (Of the wallet's own tables, which are of the block they are
        // at: nothing is asked of the node.)
        Need::Acceptances(first) => {
            kept(connection(wallet.acceptances(Page::first(*first)).await?))
        }
        Need::Request(id) => kept(wallet.request(id.clone()).await?),
        Need::OwnList(user) => kept(own_list::kept_of(*user).await?),
        Need::Coins(wanted) => kept(coins::shown(wanted).await?),
        Need::AddressHistory {
            token,
            address: a,
            first,
        } => match plugin::history_as_of(*token, Page::first(*first), Some(&address(a)), floor)
            .await?
        {
            AsOf::Taken(rows) => kept(numbered(rows)?),
            AsOf::Behind => Ok(Outcome::Behind),
        },
    }
}

/// What one run of a query is answered from.
pub struct Root<'a> {
    asker: Asker,
    held: &'a Held,
    /// What this run selected and is not held.
    needs: RefCell<Vec<Need>>,
}

impl<'a> Root<'a> {
    pub fn new(asker: Asker, held: &'a Held) -> Root<'a> {
        Root {
            asker,
            held,
            needs: RefCell::default(),
        }
    }

    /// A token's public details, as held or as read.
    fn token_of(&self, id: u32) -> std::result::Result<Option<api::TokenInfo>, String> {
        self.get::<Option<api::TokenInfo>>(Need::Token(id))
            .map(Option::flatten)
    }

    /// WHOSE REGISTERED PICTURES AND WORDS ARE SHOWN (`coins`,
    /// `tokenWords`): those of a token the person has ACCEPTED, or
    /// ISSUES. Each of `tokens` with its details and that word; none at
    /// a number that is no token's, or whose token cannot be read.
    /// `None`: something of it is not read yet. A token that is in none
    /// of the person's balances is known by its public details, as held
    /// or as read.
    #[allow(clippy::type_complexity)]
    fn shown_of(
        &self,
        tokens: &[u32],
        user: &str,
    ) -> std::result::Result<Option<Vec<Option<(api::TokenInfo, bool)>>>, String> {
        let Some(balances) =
            self.get::<Connection<api::BalanceLine>>(Need::Balances(pcp::page::MAX_PAGE))?
        else {
            return Ok(None);
        };
        let mut known = Vec::with_capacity(tokens.len());
        let mut all = true;
        for token in tokens {
            let line = balances
                .edges
                .iter()
                .map(|edge| &edge.node)
                .find(|line| line.token.id == *token);
            let found = match line {
                Some(line) => Some((line.token.clone(), line.accepted)),
                None => match self.get::<Option<api::TokenInfo>>(Need::Token(*token)) {
                    Ok(Some(info)) => info.map(|info| (info, false)),
                    // (Not read yet: every read is noted before the
                    // field says it waits.)
                    Ok(None) => {
                        all = false;
                        None
                    }
                    // (Of a token that cannot be read nothing is shown.)
                    Err(_) => None,
                },
            };
            known.push(found.map(|(info, accepted)| {
                let may = accepted || api::same_account(&info.issuer, user);
                (info, may)
            }));
        }
        Ok(all.then_some(known))
    }

    /// ONE OF THE TWO TOKENS A TOKEN STANDS FOR, as a coin shows it: its
    /// unique name and its own registered picture's content id.
    /// `Some(None)`: there is no such token (its record was removed
    /// since the halves were said), or it cannot be read: the coin has
    /// no halves then, and nothing fails. `None`: not read yet.
    fn half(&self, id: u32) -> Option<Option<coins::Half>> {
        match self.get::<Option<api::TokenInfo>>(Need::Token(id)) {
            Ok(Some(Some(info))) => Some(Some(coins::Half {
                token: id,
                name: info.label,
                icon: info.icon,
            })),
            Ok(Some(None)) | Err(_) => Some(None),
            Ok(None) => None,
        }
    }

    /// A field of the wallet's own view: nobody else's.
    fn own(&self) -> std::result::Result<(), String> {
        match self.asker {
            Asker::Own => Ok(()),
            Asker::App => Err(NOT_YOURS.to_string()),
        }
    }

    /// A field for another app's plugin. (What it is then told is the
    /// read's own rule, by the broker's stamps.)
    fn app(&self) -> std::result::Result<(), String> {
        match self.asker {
            Asker::App => Ok(()),
            Asker::Own => Err(FOR_AN_APP.to_string()),
        }
    }

    /// The read's answer; `None`: it is not held (noted, and made before
    /// the next run), or it is of the wallet's lists and they have not
    /// been answered yet.
    fn get<T: Clone + 'static>(&self, need: Need) -> std::result::Result<Option<T>, String> {
        match self.held.0.get(&need) {
            // (What is not of the read's type is "not yet": see `evaluate`.)
            Some((_, Ok(value))) => Ok(value.downcast_ref::<T>().cloned()),
            Some((_, Err(why))) => Err(why.clone()),
            None => {
                self.needs.borrow_mut().push(need);
                Ok(None)
            }
        }
    }
}

/// The page size a query gave, held to the most a page has.
fn size(first: u32) -> u32 {
    first.clamp(1, pcp::page::MAX_PAGE)
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`. A FIELD IS FOR THE WALLET'S OWN VIEW unless its
// description says "for another app's plugin".
#[psio::graphql_object(name = "Query")]
impl Root<'_> {
    /// The account this answer is of: who is signed in at the wallet where
    /// the plugin runs; empty for nobody. A view that shows one account
    /// selects it with what it shows, and shows nothing of an answer that
    /// names another.
    fn user(&self) -> std::result::Result<String, String> {
        self.own()?;
        Ok(host::user())
    }

    /// Whether what the wallet shows is being kept current. Select `state`,
    /// `label` and `title`: the other members say when the node was last
    /// heard from and differ with every answer.
    fn liveness(&self) -> std::result::Result<api::Liveness, String> {
        self.own()?;
        Ok(state::liveness())
    }

    /// The user's balances: the first `first` (at most 100) of the tokens
    /// it holds, has accepted or is offered. Null until the wallet's first
    /// answer has come (`liveness.state` is `starting`); it fails with the
    /// node's word if the node refused the wallet's query.
    fn balances(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::BalanceLine>>, String> {
        self.own()?;
        self.get(Need::Balances(size(first)))
    }

    /// The user's own balance (what it can spend) of each of these tokens
    /// (at most 100), in the order given: `units` in the token's smallest
    /// unit, `text` the same with the token's precision ("0" where the
    /// user has no record of the token), and `waiting` what waits for
    /// the user to accept. A number that is no token's is
    /// null at its place. The list form of `balances`, for a view that
    /// shows given tokens (select `tokens(ids)` beside it for each one's
    /// name and precision). Answered again when one of them changes. Null
    /// until the wallet's first answer has come, and failing, as
    /// `balances`; it fails with `not-signed-in` if nobody is signed in.
    fn balances_of(
        &self,
        tokens: Vec<u32>,
    ) -> std::result::Result<Option<Vec<Option<api::OneBalance>>>, String> {
        self.own()?;
        if host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        if tokens.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        let mut all = Vec::with_capacity(tokens.len());
        let mut missing = false;
        for token in tokens {
            match self.get::<Option<api::OneBalance>>(Need::OwnBalance(token))? {
                Some(balance) => all.push(balance),
                None => missing = true,
            }
        }
        Ok((!missing).then_some(all))
    }

    /// The transfers that wait: those sent to the user that it has not
    /// accepted, and those it sent that were not accepted yet; the first
    /// `first` (at most 100). Null and failing as `balances`.
    fn waiting(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::PendingTransfer>>, String> {
        self.own()?;
        self.get(Need::Waiting(size(first)))
    }

    /// What others hold for the user (escrows, an app's holding of its
    /// funds); the first `first` (at most 100). Null and failing as
    /// `balances`.
    fn held_for_me(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::Held>>, String> {
        self.own()?;
        self.get(Need::HeldForMe(size(first)))
    }

    /// The details of every token the first page of `waiting` and of
    /// `heldForMe` names: a row of those lists says its token's number,
    /// and this says what each is. Null and failing as `balances`.
    fn mentioned(&self) -> std::result::Result<Option<Vec<api::TokenInfo>>, String> {
        self.own()?;
        self.get(Need::Mentioned)
    }

    /// The user's tokens, each with the three figures of its groups
    /// (spendable, held for the user, held for others); the first `first`
    /// (at most 100). Null and failing as `balances`.
    fn figures(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::TokenFigures>>, String> {
        self.own()?;
        self.get(Need::Figures(size(first)))
    }

    /// One token's balances in three groups, row by row, with what each
    /// row offers to do. `rows`: how many rows of each of the token's two
    /// lists are read (0: the first page). Null as `balances`; it fails
    /// in the plugin's words where there is no such token.
    fn groups(&self, token: u32, rows: u32) -> std::result::Result<Option<api::Groups>, String> {
        self.own()?;
        self.get(Need::Groups { token, rows })
    }

    /// A token's public details, by its number; null: there is no such
    /// token.
    fn token(&self, id: u32) -> std::result::Result<Option<api::TokenInfo>, String> {
        self.own()?;
        self.token_of(id)
    }

    /// FOR THE WALLET'S OWN VIEW AND FOR ANOTHER APP'S PLUGIN (for a
    /// signed-in user). The public details of several tokens in one answer: one entry for
    /// each number, in the order given; a number that is no token's is
    /// null at its place. At most 100; more is this field's failure, not a
    /// shorter answer.
    fn tokens(&self, ids: Vec<u32>) -> std::result::Result<Vec<Option<api::TokenInfo>>, String> {
        if ids.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        if self.asker == Asker::App && host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        ids.into_iter().map(|id| self.token_of(id)).collect()
    }

    /// The token a person named, by its number ("3", "#3") or by what it
    /// is called ("psi", "alice.gold"); null: there is none. It fails in
    /// the plugin's words where the text can name no token.
    fn find_token(&self, name: String) -> std::result::Result<Option<api::TokenInfo>, String> {
        self.own()?;
        self.get::<Option<api::TokenInfo>>(Need::FindToken(name))
            .map(Option::flatten)
    }

    /// A token's public totals (transfers, volume, holders); null: there
    /// is no such token, or it has none yet.
    fn token_stats(&self, id: u32) -> std::result::Result<Option<api::TokenStats>, String> {
        self.own()?;
        self.get::<Option<api::TokenStats>>(Need::TokenStats(id))
            .map(Option::flatten)
    }

    /// The tokens the user issues (those it created); the first `first`
    /// (at most 100).
    fn issued_tokens(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::TokenInfo>>, String> {
        self.own()?;
        self.get(Need::IssuedTokens(size(first)))
    }

    /// Where the user stands with one token: whether it accepted it, what
    /// the issuer recorded for it, and the token itself. It fails in the
    /// plugin's words where there is no such token or nobody is signed in.
    fn acceptance(&self, token: u32) -> std::result::Result<Option<api::Acceptance>, String> {
        self.own()?;
        self.get(Need::Acceptance(token))
    }

    /// What is at one address of a token, and whether its issuer froze it.
    /// The node tells the address's two accounts and the token's issuer:
    /// for anybody else it fails with the node's refusal.
    fn address_at(
        &self,
        token: u32,
        trustee: String,
        beneficiary: String,
        kind: u8,
        tag: u64,
    ) -> std::result::Result<Option<api::AddressState>, String> {
        self.own()?;
        self.get(Need::AddressAt {
            token,
            address: (trustee, beneficiary, kind, tag),
        })
    }

    /// Whether `custodian` would take the user's deposit of a token in its
    /// holding of type `kind`, on what terms, and what it holds for the
    /// user there now.
    fn custody(
        &self,
        token: u32,
        custodian: String,
        kind: u8,
    ) -> std::result::Result<Option<api::CustodyTerms>, String> {
        self.own()?;
        self.get(Need::Custody {
            token,
            custodian,
            kind,
        })
    }

    /// What the user lets apps take from its balance without being asked
    /// each time; the first `first` (at most 100).
    fn permissions(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::StandingPermission>>, String> {
        self.own()?;
        self.get(Need::Permissions(size(first)))
    }

    /// The apps the user let read its balances, and those it refused; the
    /// first `first` (at most 100).
    fn readers(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::BalanceReader>>, String> {
        self.own()?;
        self.get(Need::Readers(size(first)))
    }

    /// The user's history, newest first: `first` entries (at most 100)
    /// after the entry whose number is `after` (not given: from the
    /// newest). An entry's cursor is its number: the sequence number of
    /// the transfer, which is its place in history (a newer entry has a
    /// larger one). `pageInfo.endCursor` is where the list goes on from.
    /// `token` 0 is every token. Nothing is left out: a movement of the
    /// user's fuel is an entry as any other. The newest page is answered
    /// again when a movement that names the user was taken; a page after
    /// an entry stays as it was read.
    fn history(
        &self,
        token: u32,
        first: u32,
        after: Option<u64>,
    ) -> std::result::Result<Option<Connection<api::Activity, u64>>, String> {
        self.own()?;
        self.get(Need::History {
            token,
            first: size(first),
            after: after.unwrap_or_default(),
        })
    }

    /// The history of one address of a token the user is a party of: the
    /// movements in and out of it, newest first, AMONG the newest `first`
    /// entries (at most 100) of the user's history of the token. The
    /// service's history takes no filter: the page read is the token's,
    /// and the entries of this address are kept from it, so the answer
    /// can hold fewer than `first` rows, or none, with
    /// `pageInfo.hasNextPage` true where older entries were not read.
    fn address_history(
        &self,
        token: u32,
        trustee: String,
        beneficiary: String,
        kind: u8,
        tag: u64,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::Activity, u64>>, String> {
        self.own()?;
        self.get(Need::AddressHistory {
            token,
            address: (trustee, beneficiary, kind, tag),
            first: size(first),
        })
    }

    /// One request another app made of the wallet, by its id, for the
    /// account the wallet is open as: what an approval screen shows, and
    /// where the request stands (`state`). The call `request` as a field:
    /// an id nothing can be shown or decided under here (never asked,
    /// used, expired, withdrawn, another account's) is this field's
    /// failure `no-request`. Answered again when a request is made,
    /// decided, used or withdrawn. `expires` is an instant: what is left
    /// of the time is counted from it by whoever shows it, and nothing is
    /// answered again because time went by.
    fn request(&self, id: String) -> std::result::Result<Option<api::Requested>, String> {
        self.own()?;
        // (The read is `plugin::Tokens::request`: its own rule for who it
        // answers, and every `decisions_changed` is a change of the data.)
        self.get(Need::Request(id))
    }

    /// FOR ANOTHER APP'S PLUGIN: what the ASKING app holds for the
    /// signed-in person in these tokens (at most 100): the rows whose
    /// trustee is the app that asks, each with its kind, tag, amount,
    /// terms, whether it is frozen, and the number of the last transfer
    /// that changed it (as far as the plugin was told). Whose rows is the
    /// broker's word for who asks, never an argument; no grant is needed,
    /// since they are the app's own account's rows. Answered again when a
    /// row is opened (also one that holds nothing and is kept), changed
    /// or removed. It fails with `not-signed-in` if nobody is signed in,
    /// and for the wallet's own view.
    fn held_by(&self, tokens: Vec<u32>) -> std::result::Result<Option<api::HeldBy>, String> {
        self.app()?;
        if host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        if tokens.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        let mut all = api::HeldBy::default();
        let mut missing = false;
        for token in tokens {
            match self.get::<(Vec<api::HeldByRow>, bool)>(Need::HeldBy(token))? {
                Some((rows, more)) => {
                    all.rows.extend(rows);
                    all.more |= more;
                }
                None => missing = true,
            }
        }
        Ok((!missing).then_some(all))
    }

    /// FOR ANOTHER APP'S PLUGIN, WITH THE PERSON'S READ GRANT: the
    /// person's own balance of each of these tokens (at most 100), in the
    /// order given, and beside it what waits for the person to accept
    /// (`waiting`: one sum, nothing of who sent it); a number that is no
    /// token's is null at its place. Answered again when a balance or
    /// what waits changes. Only for the asking app's own page, and only
    /// once the person let that app read their balances: without the
    /// grant the field fails with `not-granted` (the app asks with
    /// `request_read`; a query asks the person nothing). It fails for
    /// the wallet's own view.
    fn user_balances(
        &self,
        tokens: Vec<u32>,
    ) -> std::result::Result<Option<Vec<Option<api::OneBalance>>>, String> {
        self.app()?;
        if tokens.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        let mut all = Vec::with_capacity(tokens.len());
        let mut missing = false;
        for token in tokens {
            match self.get::<api::OneBalance>(Need::UserBalance(token)) {
                Ok(Some(balance)) => all.push(Some(balance)),
                Ok(None) => missing = true,
                // (No such token: null at its place. Anything else, the
                // missing grant above all, is the field's failure.)
                Err(why) if why.starts_with("There is no token") => all.push(None),
                Err(why) => return Err(why),
            }
        }
        Ok((!missing).then_some(all))
    }

    /// FOR ANOTHER APP'S PLUGIN, WITH THE PERSON'S READ GRANT: the tokens
    /// the person accepted or rejected, the first `first` (at most 100).
    /// Who may select it, and how it fails, is as for `userBalances`.
    fn acceptances(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::AcceptanceOf>>, String> {
        self.app()?;
        self.get(Need::Acceptances(size(first)))
    }

    /// The user's tokens as the person's own list shows them: in the
    /// order they put them in, each under the name they gave it (beside
    /// its unique name, never in its place), with a figure only for what
    /// is not zero, and grouped by issuer where they asked for that. The
    /// first hundred of the user's tokens (`more` says there are others).
    /// `search`: what a person typed to find a token; a list of more
    /// than 8 tokens is narrowed to those whose own name or unique name
    /// has it, or what its issuer says of it (below), or whose issuer is
    /// exactly the account typed (held by its number); empty: the whole
    /// list. The names, the order and the groups are kept on this
    /// device, by the account's number, and are nowhere on chain. Each
    /// token also has what its issuer says of it (`displayName`,
    /// `description`: as `tokenWords`, and of the same tokens only), as
    /// far as it is held now. Answered again when the person changes
    /// one of the former, when a token's row changes, and when the node
    /// has answered what an issuer says. Null and failing as
    /// `balances`.
    fn token_list(&self, search: String) -> std::result::Result<Option<api::TokenList>, String> {
        self.own()?;
        // (Both reads are noted before either is looked at.)
        let rows = self.get::<Connection<api::TokenFigures>>(Need::Figures(pcp::page::MAX_PAGE));
        let own = self.get::<own_list::OwnList>(Need::OwnList(pcp::names::kept::me()));
        let balances =
            self.get::<Connection<api::BalanceLine>>(Need::Balances(pcp::page::MAX_PAGE));
        let (Some(rows), Some(own), Some(balances)) = (rows?, own?, balances?) else {
            return Ok(None);
        };
        let more = rows.page_info.has_next_page;
        let rows = rows.edges.into_iter().map(|edge| edge.node).collect();
        let mut list = own_list::arrange(rows, more, &own)?;
        // WHAT ITS ISSUER SAYS OF EACH (`tokenWords`: only of a token the
        // person accepted, or issues), as far as it is held now: beside
        // the unique name, and what a search also looks in.
        let user = host::user();
        for token in list.groups.iter_mut().flat_map(|group| &mut group.tokens) {
            let accepted = balances
                .edges
                .iter()
                .any(|edge| edge.node.token.id == token.token.id && edge.node.accepted);
            if accepted || api::same_account(&token.token.issuer, &user) {
                if let Some(said) = display::said(token.token.id) {
                    token.display_name = said.display_name;
                    token.description = said.description;
                }
            }
        }
        Ok(Some(own_list::searched(list, &search)))
    }

    /// The person's own name for each of these tokens (at most 100), in
    /// the order given: the name they gave it on this device
    /// (`name_token`), empty where they gave none. Kept on this device
    /// and nowhere on chain. Answered again when the person names a
    /// token. It fails with `not-signed-in` if nobody is signed in.
    fn own_names(&self, tokens: Vec<u32>) -> std::result::Result<Option<Vec<String>>, String> {
        self.own()?;
        if host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        if tokens.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        Ok(self
            .get::<own_list::OwnList>(Need::OwnList(pcp::names::kept::me()))?
            .map(|own| tokens.into_iter().map(|token| own.name_of(token)).collect()))
    }

    /// The coin of each of these tokens (at most 100), in the order
    /// given, made of WHAT IS REGISTERED WITH THE TOKEN SERVICE: the
    /// picture the token's issuer registered for it (its front), the
    /// words it registered for the rim, the issuer's own registered mark
    /// (its back), and, of a token its issuer says stands for two others
    /// (a pool's share), those two tokens' own pictures. Each picture is
    /// a file of the content store, by its content id. Where the file is
    /// an SVG drawing that the wallet's allow list passes, the drawing;
    /// where it is or may be an image of another kind, the word that a
    /// view may show it from the store; else neither, and a view draws
    /// the wallet's own plain disc. A VIEW SHOWS A DRAWING ONLY AS AN
    /// IMAGE (the `src` of an `img`), never as markup of its own page,
    /// in a box whose size is the view's own; and it says what the token
    /// is in its own text beside it: a picture and a word are the
    /// issuer's, and may look like another token's. NO ISSUER'S CODE IS
    /// RUN OR ASKED. WHOSE IS READ: only what is registered of a token
    /// the person accepted, or issues (its picture, its issuer's mark,
    /// its two halves' pictures); of another token nothing is fetched. A
    /// picture is read once and kept on this device by its content id
    /// (at most 200), so it is never out of date and never asked for
    /// again; the words and the mark's id are asked of the node once and
    /// kept current by the service's events. The field is answered at
    /// once and again when something of it was read. It fails with
    /// `not-signed-in` if nobody is signed in.
    fn coins(&self, tokens: Vec<u32>) -> std::result::Result<Option<Vec<api::ShownCoin>>, String> {
        self.own()?;
        let user = host::user();
        if user.is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        if tokens.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        let Some(known) = self.shown_of(&tokens, &user)? else {
            return Ok(None);
        };
        let mut wanted = Vec::with_capacity(tokens.len());
        let mut all = true;
        for (token, known) in tokens.iter().zip(known) {
            let mut want = coins::Wanted {
                token: *token,
                ..coins::Wanted::default()
            };
            // (Of a token the person neither accepted nor issues, and of
            // a number that is no token's: nothing.)
            if let Some((info, true)) = known {
                want.icon = info.icon;
                if let Some(mark) =
                    pcp::names::kept::number_of(&info.issuer).and_then(display::mark)
                {
                    want.mark = mark;
                }
                if let Some(said) = display::said(*token) {
                    want.rim = said.rim;
                    if let Some((a, b)) = said.halves {
                        // (Both are noted before either is looked at.)
                        match (self.half(a), self.half(b)) {
                            (Some(Some(a)), Some(Some(b))) => want.halves = vec![a, b],
                            (None, _) | (_, None) => all = false,
                            // (A half that is no token: the coin is
                            // drawn as any other.)
                            _ => {}
                        }
                    }
                }
            }
            wanted.push(want);
        }
        if !all {
            return Ok(None);
        }
        self.get::<Vec<api::ShownCoin>>(Need::Coins(wanted))
    }

    /// What the issuer of each of these tokens (at most 100) says of it,
    /// in the order given: a display name and a description, REGISTERED
    /// WITH THE TOKEN SERVICE (`describe`). NEITHER IS THE TOKEN'S NAME:
    /// a view shows them as text BESIDE the token's unique name, never in
    /// its place and never as an account. What is answered is held to
    /// the wallet's own rule of what is shown (nothing that turns the
    /// direction of writing, nothing that draws nothing, one line,
    /// within the service's lengths). WHOSE IS READ: only what is said of
    /// a token the person accepted, or issues; both are empty for any
    /// other. Asked of the node once and kept current by the service's
    /// events. The field is answered at once, with what is held, and
    /// again when the node has answered. It fails with `not-signed-in`
    /// if nobody is signed in.
    fn token_words(
        &self,
        tokens: Vec<u32>,
    ) -> std::result::Result<Option<Vec<api::TokenWords>>, String> {
        self.own()?;
        let user = host::user();
        if user.is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        if tokens.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        let Some(known) = self.shown_of(&tokens, &user)? else {
            return Ok(None);
        };
        Ok(Some(
            tokens
                .iter()
                .zip(known)
                .map(|(token, known)| {
                    let said = match known {
                        Some((_, true)) => display::said(*token).unwrap_or_default(),
                        _ => display::Said::default(),
                    };
                    api::TokenWords {
                        token: *token,
                        display_name: said.display_name,
                        description: said.description,
                    }
                })
                .collect(),
        ))
    }
}

/// One answer of a live query: the query run over the reads it selects,
/// each made when it was first selected and again when something was said
/// to have changed since.
pub async fn evaluate(query: &[u8], asker: Asker, held: &mut Held) -> Result<Live> {
    // What was read before the last change is read again if this run
    // selects it; a read that failed is tried again with every run. What
    // was TAKEN of each read that is made again is kept aside: it is what
    // the query is answered from if the node answers the new read from
    // before the block it is made for.
    let mut before: BTreeMap<Need, Read> = BTreeMap::new();
    held.0.retain(|need, (at, read)| {
        let current = *at == need.count() && read.is_ok();
        if !current && *at != NOT_HELD && read.is_ok() {
            before.insert(need.clone(), read.clone());
        }
        current
    });
    // (Each round makes the reads the round before noted. Most queries
    // select a fixed set of them, so the second round has them all; a
    // field may select a read by what another answered, and the longest
    // such chain is of four (`coins`: the balances, then a token that
    // is in none of them, then the two tokens a token stands for, then
    // the pictures), which the fifth round has.)
    for _ in 0..5 {
        let (answer, needs) = {
            let root = Root::new(asker, held);
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.needs.take())
        };
        if needs.is_empty() {
            let liveness = state::liveness();
            return Ok(Live {
                block: state::block(),
                // (The wallet shows nothing before the chain has said it.)
                pending: false,
                followed: matches!(liveness.state.as_str(), api::live::LIVE | api::live::SILENT),
                answer,
            });
        }
        // (What this round's reads answered, each with the count it was
        // read at: held once their accounts are named, below.)
        let mut taken: Vec<(Need, u64, Worded)> = Vec::new();
        let mut made: BTreeSet<Need> = BTreeSet::new();
        for need in needs {
            if held.0.contains_key(&need) || !made.insert(need.clone()) {
                continue;
            }
            // (The count as it was before the read was asked: a change
            // announced while it is on its way makes it be read again.)
            let now = need.count();
            // (The block the read is for: the one it was last made for
            // and answered from before, while nothing changed since;
            // otherwise the block the tables are at now.)
            let floor = match held.1.remove(&need) {
                Some((at, floor)) if at == now => floor,
                _ => state::read_floor(),
            };
            let read = match read(&need, floor).await {
                Ok(Outcome::Taken(worded)) => {
                    taken.push((need, now, worded));
                    continue;
                }
                // (Not yet: null for this answer, and not held: it is
                // asked again with the next, which the wallet's first
                // answer brings.)
                Ok(Outcome::NotYet) => (NOT_HELD, Ok(Rc::new(()) as Rc<dyn Any>)),
                // (An answer of before the block the read was made for:
                // what was taken before stands for this answer, or null
                // where nothing was; either way it is not held, and the
                // read is made again with the next run.)
                Ok(Outcome::Behind) => {
                    held.1.insert(need.clone(), (now, floor));
                    match before.remove(&need) {
                        Some(was) => (BEHIND, was),
                        None => (NOT_HELD, Ok(Rc::new(()) as Rc<dyn Any>)),
                    }
                }
                Err(e) => (now, Err(e.text().to_string())),
            };
            held.0.insert(need, read);
        }
        // THE ACCOUNTS OF WHAT WAS READ, BY THEIR NAMES: all the reads of
        // the round are named together, so the host is asked once (for
        // every 64) for the spellings they lack, whatever the number of
        // rows and of reads; then the same values are named again. Where
        // the host fails that call, the reads fail with its words: an
        // answer is not given with accounts it could have named.
        let named = pcp::names::kept::worded_now(|| {
            taken
                .iter()
                .map(|(_, _, worded)| worded())
                .collect::<Vec<_>>()
        })
        .await;
        match named {
            Ok(named) => {
                for ((need, now, _), value) in taken.into_iter().zip(named) {
                    held.0.insert(need, (now, Ok(value)));
                }
            }
            Err(e) => {
                for (need, now, _) in taken {
                    held.0.insert(need, (now, Err(e.text().to_string())));
                }
            }
        }
    }
    Err(pcp::Error::new("what the query selects could not be read"))
}

/// Serves the live query the running task was asked: see the module.
///
/// An item's `block` is the block the wallet's tables were as of when this
/// answer was FIRST given: an answer that is the same as the one before
/// is the same item, and is not sent again because blocks went by.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    // Who asks, by the broker's stamps on the request this task serves.
    let asker = if callers::own_view() {
        Asker::Own
    } else {
        Asker::App
    };
    let changed = CHANGED.with(Signal::clone);
    let held = RefCell::new(Held::default());
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        // (One evaluation at a time: `serve` awaits each before the next.)
        let mut held = held.borrow_mut();
        let mut item = evaluate(&query, asker, &mut held).await?;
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
