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
//! WHEN IT IS MADE AGAIN. Whenever the plugin tells its views that
//! something changed ([`announce`]: every event of `api::events`). A read
//! is made again only if something of the chain or of the user's own
//! settings was said to have changed since it was made (`data`): a change
//! of the liveness alone (live, silent, live) makes no read. A page of
//! HISTORY is read again only when the wallet took a movement that names
//! the user ([`announce_moves`]), and a page after a cursor never: what
//! is older than an entry does not change.
//!
//! WHO MAY OPEN ONE. The wallet's own view and nobody else: `live` is of
//! the class `OwnView` (`callers::CALLERS`), held before the query is
//! read. Another app's plugin has no live query here.
//!
//! BEFORE THE FIRST ANSWER of the wallet's own subscription a field of the
//! user's lists is null and `liveness.state` says `starting`: a view is
//! answered at once and can say that it is connecting. If the node refused
//! the wallet's query the field FAILS with the node's word (it is null and
//! its reason is among the answer's errors).

use crate::api::live_schema::MAX_TOKENS;
use crate::api::{self, ApiHandler};
use crate::plugin::Tokens;
use crate::state;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, host, Page, Result, Signal};
use psio::graphql::Connection;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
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
}

/// Says that history may have moved: a movement that names the user was
/// taken, or the wallet's view was read anew. The newest page of each
/// history an open query selects is read again.
pub fn announce_moves() {
    let _ = MOVES.try_with(|m| m.set(m.get() + 1));
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// Says that what a live query selects may have changed: every open query
/// is evaluated again, and answered again if its answer differs. `data`:
/// something of the chain or of the user's own settings changed (false:
/// only how current the wallet is).
pub fn announce(data: bool) {
    if data {
        let _ = DATA.try_with(|d| d.set(d.get() + 1));
    }
    let _ = CHANGED.try_with(Signal::notify_all);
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
        )
    }
}

/// What a read answered: its value, or the failure's words.
type Read = std::result::Result<Rc<dyn Any>, String>;

/// The reads one open query has made, each with the count of changes
/// ([`data`]) it was made at.
#[derive(Default)]
pub struct Held(BTreeMap<Need, (u64, Read)>);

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

fn kept<T: 'static>(value: T) -> Result<Option<Rc<dyn Any>>> {
    Ok(Some(Rc::new(value)))
}

/// Makes one read. `None`: the wallet's subscription has not been
/// answered yet (the read would wait for it).
async fn read(need: &Need) -> Result<Option<Rc<dyn Any>>> {
    if need.of_the_wallet() && !host::user().is_empty() && !state::answered()? {
        return Ok(None);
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
        Need::Token(id) => kept(wallet.token(*id).await?),
        Need::FindToken(name) => kept(wallet.find_token(name.clone()).await?),
        Need::TokenStats(id) => kept(wallet.token_stats(*id).await?),
        Need::IssuedTokens(first) => {
            kept(connection(wallet.issued_tokens(Page::first(*first)).await?))
        }
        Need::Acceptance(token) => kept(wallet.acceptance_state(*token).await?),
        Need::AddressAt { token, address: a } => kept(wallet.address_at(*token, address(a)).await?),
        Need::Custody {
            token,
            custodian,
            kind,
        } => kept(wallet.custody(*token, custodian.clone(), *kind).await?),
        Need::Permissions(first) => {
            kept(connection(wallet.permissions(Page::first(*first)).await?))
        }
        Need::Readers(first) => kept(connection(wallet.readers(Page::first(*first)).await?)),
        Need::History {
            token,
            first,
            after,
        } => kept(numbered(
            wallet.history(*token, page(*first, *after)).await?,
        )?),
        Need::AddressHistory {
            token,
            address: a,
            first,
        } => kept(numbered(
            wallet
                .address_history(*token, address(a), Page::first(*first))
                .await?,
        )?),
    }
}

/// What one run of a query is answered from.
pub struct Root<'a> {
    held: &'a Held,
    /// What this run selected and is not held.
    needs: RefCell<Vec<Need>>,
}

impl<'a> Root<'a> {
    pub fn new(held: &'a Held) -> Root<'a> {
        Root {
            held,
            needs: RefCell::default(),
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
// it is answered are `//`. EVERY FIELD is for the wallet's own view, which
// alone may open a live query here.
#[psio::graphql_object(name = "Query")]
impl Root<'_> {
    /// The account this answer is of: who is signed in at the wallet where
    /// the plugin runs; empty for nobody. A view that shows one account
    /// selects it with what it shows, and shows nothing of an answer that
    /// names another.
    fn user(&self) -> String {
        host::user()
    }

    /// Whether what the wallet shows is being kept current. Select `state`,
    /// `label` and `title`: the other members say when the node was last
    /// heard from and differ with every answer.
    fn liveness(&self) -> api::Liveness {
        state::liveness()
    }

    /// The user's balances: the first `first` (at most 100) of the tokens
    /// it holds, has accepted or is offered. Null until the wallet's first
    /// answer has come (`liveness.state` is `starting`); it fails with the
    /// node's word if the node refused the wallet's query.
    fn balances(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::BalanceLine>>, String> {
        self.get(Need::Balances(size(first)))
    }

    /// The transfers that wait: those sent to the user that it has not
    /// accepted, and those it sent that were not accepted yet; the first
    /// `first` (at most 100). Null and failing as `balances`.
    fn waiting(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::PendingTransfer>>, String> {
        self.get(Need::Waiting(size(first)))
    }

    /// What others hold for the user (escrows, an app's holding of its
    /// funds); the first `first` (at most 100). Null and failing as
    /// `balances`.
    fn held_for_me(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::Held>>, String> {
        self.get(Need::HeldForMe(size(first)))
    }

    /// The details of every token the first page of `waiting` and of
    /// `heldForMe` names: a row of those lists says its token's number,
    /// and this says what each is. Null and failing as `balances`.
    fn mentioned(&self) -> std::result::Result<Option<Vec<api::TokenInfo>>, String> {
        self.get(Need::Mentioned)
    }

    /// The user's tokens, each with the three figures of its groups
    /// (spendable, held for the user, held for others); the first `first`
    /// (at most 100). Null and failing as `balances`.
    fn figures(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::TokenFigures>>, String> {
        self.get(Need::Figures(size(first)))
    }

    /// One token's balances in three groups, row by row, with what each
    /// row offers to do. `rows`: how many rows of each of the token's two
    /// lists are read (0: the first page). Null as `balances`; it fails
    /// in the plugin's words where there is no such token.
    fn groups(&self, token: u32, rows: u32) -> std::result::Result<Option<api::Groups>, String> {
        self.get(Need::Groups { token, rows })
    }

    /// A token's public details, by its number; null: there is no such
    /// token.
    fn token(&self, id: u32) -> std::result::Result<Option<api::TokenInfo>, String> {
        self.get::<Option<api::TokenInfo>>(Need::Token(id))
            .map(Option::flatten)
    }

    /// The public details of several tokens in one answer: one entry for
    /// each number, in the order given; a number that is no token's is
    /// null at its place. At most 100; more is this field's failure, not a
    /// shorter answer.
    fn tokens(&self, ids: Vec<u32>) -> std::result::Result<Vec<Option<api::TokenInfo>>, String> {
        if ids.len() > MAX_TOKENS {
            return Err(format!("at most {MAX_TOKENS} tokens are read in one query"));
        }
        ids.into_iter().map(|id| self.token(id)).collect()
    }

    /// The token a person named, by its number ("3", "#3") or by what it
    /// is called ("psi", "alice.gold"); null: there is none. It fails in
    /// the plugin's words where the text can name no token.
    fn find_token(&self, name: String) -> std::result::Result<Option<api::TokenInfo>, String> {
        self.get::<Option<api::TokenInfo>>(Need::FindToken(name))
            .map(Option::flatten)
    }

    /// A token's public totals (transfers, volume, holders); null: there
    /// is no such token, or it has none yet.
    fn token_stats(&self, id: u32) -> std::result::Result<Option<api::TokenStats>, String> {
        self.get::<Option<api::TokenStats>>(Need::TokenStats(id))
            .map(Option::flatten)
    }

    /// The tokens the user issues (those it created); the first `first`
    /// (at most 100).
    fn issued_tokens(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::TokenInfo>>, String> {
        self.get(Need::IssuedTokens(size(first)))
    }

    /// Where the user stands with one token: whether it accepted it, what
    /// the issuer recorded for it, and the token itself. It fails in the
    /// plugin's words where there is no such token or nobody is signed in.
    fn acceptance(&self, token: u32) -> std::result::Result<Option<api::Acceptance>, String> {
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
        self.get(Need::Permissions(size(first)))
    }

    /// The apps the user let read its balances, and those it refused; the
    /// first `first` (at most 100).
    fn readers(
        &self,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::BalanceReader>>, String> {
        self.get(Need::Readers(size(first)))
    }

    /// The user's history, newest first: `first` entries (at most 100)
    /// after the entry whose number is `after` (not given: from the
    /// newest). An entry's cursor is its number: the sequence number of
    /// the transfer, which is its place in history (a newer entry has a
    /// larger one). `pageInfo.endCursor` is where the list goes on from.
    /// `token` 0 is every token. The newest page is answered again when a
    /// movement that names the user was taken; a page after an entry
    /// stays as it was read.
    fn history(
        &self,
        token: u32,
        first: u32,
        after: Option<u64>,
    ) -> std::result::Result<Option<Connection<api::Activity, u64>>, String> {
        self.get(Need::History {
            token,
            first: size(first),
            after: after.unwrap_or_default(),
        })
    }

    /// The history of one address of a token the user is a party of: the
    /// movements in and out of it, newest first; the first `first` (at
    /// most 100).
    fn address_history(
        &self,
        token: u32,
        trustee: String,
        beneficiary: String,
        kind: u8,
        tag: u64,
        first: u32,
    ) -> std::result::Result<Option<Connection<api::Activity, u64>>, String> {
        self.get(Need::AddressHistory {
            token,
            address: (trustee, beneficiary, kind, tag),
            first: size(first),
        })
    }
}

/// One answer of a live query: the query run over the reads it selects,
/// each made when it was first selected and again when something was said
/// to have changed since.
pub async fn evaluate(query: &[u8], held: &mut Held) -> Result<Live> {
    // What was read before the last change is read again if this run
    // selects it; a read that failed is tried again with every run.
    held.0
        .retain(|need, (at, read)| *at == need.count() && read.is_ok());
    // (Each round makes the reads the round before noted; a query selects
    // a fixed set of them, so the second round has them all.)
    for _ in 0..3 {
        let (answer, needs) = {
            let root = Root::new(held);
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
        for need in needs {
            if held.0.contains_key(&need) {
                continue;
            }
            // (The count as it was before the read was asked: a change
            // announced while it is on its way makes it be read again.)
            let now = need.count();
            let read = match read(&need).await {
                Ok(Some(value)) => (now, Ok(value)),
                // (Not yet: null for this answer, and not held: it is
                // asked again with the next, which the wallet's first
                // answer brings.)
                Ok(None) => (NOT_HELD, Ok(Rc::new(()) as Rc<dyn Any>)),
                Err(e) => (now, Err(e.text().to_string())),
            };
            held.0.insert(need, read);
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
    let changed = CHANGED.with(Signal::clone);
    let held = RefCell::new(Held::default());
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        // (One evaluation at a time: `serve` awaits each before the next.)
        let mut held = held.borrow_mut();
        let mut item = evaluate(&query, &mut held).await?;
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
