//! What the user lets the exchange read of their wallet, ON THIS DEVICE:
//! their own balances and which tokens' terms they accepted. The wallet's
//! client plugin answers it to this plugin once the user consented there
//! (`request_read`), and to nobody without that.
//!
//! THE RULE THAT MAKES THE SHARING SAFE. NOTHING LEARNED THROUGH THE GRANT
//! EVER LEAVES THE DEVICE:
//! - it is never sent to the exchange's service or its query service: no
//!   query and no action is made from it or carries any of it. What the
//!   grant is used for is worked out here, from what the client already
//!   has: the list of markets is FILTERED AND MARKED ON THE CLIENT (never
//!   "the markets of these tokens" asked of the server); a ticket is held
//!   back or let through here; a figure is shown;
//! - it is never put in an address (a link to a token's terms names the
//!   token of the market on the screen, which is public, not what the
//!   user holds or accepted);
//! - it is kept in this plugin's memory for the session and nowhere else:
//!   no table, no storage of a view, no log.
//! `tests/exchange.rs` holds the first: it records every request the
//! plugin makes during a session with the grant and finds none that
//! carries a balance, a token known only through the grant, or an
//! acceptance.
//!
//! The wallet's side is the tokens client plugin's read grant
//! (`packages/user/Tokens/APP-READ-GRANT.md`): `request_read`,
//! `balances_of_user(page)`, `acceptances(page)`, `acceptance(token)`.
//! This module is the one place its names and shapes are written:
//! - the two lists are connections, read here page by page to their end
//!   (the wallet keeps the user's first hundred lines by token number);
//! - a balance comes as decimal text with the token's precision and is
//!   turned into units here;
//! - a read without the grant FAILS, with a text that begins
//!   `not-granted: `, whether the user was never asked or said no;
//! - `request_read` fails `needs-user` until the user has decided in the
//!   wallet's own view. Where the client shows that view at once (the
//!   terminal) the call is delivered again and its answer is the
//!   decision; where it cannot (a browser, with the user on this app's
//!   page) the failure comes back with the request's id, and `ask` hands
//!   it to the view unchanged: the view leads the user to the wallet and
//!   asks again when they are back.
//! A wallet that does not know the questions is "off": nothing is asked
//! of the user, nothing is held back, nothing is marked.

use crate::api::{Access, Market, Token};
use psibase_client_plugin::{host, interface, kind, Connection, Error, Page, Remote, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// One of the user's own balances, as the wallet's plugin answers it
/// (its `UserBalance`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OwnBalance {
    pub token_id: u32,
    pub symbol: String,
    pub precision: u8,
    /// Decimal text with the token's precision ("55.5444").
    pub balance: String,
}

/// A token the user has accepted, `accepted` or `rejected` (the wallet's
/// `AcceptanceOf`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenState {
    pub token_id: u32,
    pub state: String,
}

interface! {
    pub trait Reader = "tokens" {
        /// Asks the user, in the wallet's own view, to let the calling
        /// app read their balances and acceptances: `granted` or `refused`
        /// once they decided; until then the failure `needs-user`.
        fn request_read() -> String;
        fn balances_of_user(page: Page) -> Connection<OwnBalance>;
        fn acceptances(page: Page) -> Connection<TokenState>;
        /// `none`, `accepted` or `rejected`.
        fn acceptance(token: u32) -> String;
    }
}

/// How the failure of a read made without the grant begins.
const NOT_GRANTED: &str = "not-granted: ";
const GRANTED: &str = "granted";
/// Rows asked for at a time (the most the wallet gives), and the most
/// pages followed: a wallet that never ends its list is not read for ever.
const PAGE: u32 = 100;
const MOST_PAGES: usize = 16;
pub const ACCEPTED: &str = "accepted";
pub const REJECTED: &str = "rejected";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    /// Not looked at yet.
    #[default]
    Unknown,
    /// The wallet answers, and the user has given no grant.
    None,
    Granted,
    /// The user said no: remembered for the visit, not asked again unasked.
    Refused,
    /// The wallet does not answer these questions.
    Off,
}

#[derive(Default)]
struct Known {
    user: String,
    state: State,
    /// Token -> the user's own balance of it.
    balances: BTreeMap<u32, u64>,
    /// Token -> `accepted` or `rejected`.
    tokens: BTreeMap<u32, String>,
}

thread_local! {
    /// IN MEMORY ONLY (see the rule above), and of one user.
    static KNOWN: RefCell<Known> = RefCell::new(Known::default());
}

fn wallet() -> reader::Proxy<Remote> {
    reader::Proxy(Remote::new("tokens"))
}

fn not_granted(error: &Error) -> bool {
    error.to_string().starts_with(NOT_GRANTED)
}

/// A list of the wallet's, read to its end.
macro_rules! every {
    ($method:ident) => {{
        let mut rows = Vec::new();
        let mut page = Page::first(PAGE);
        let mut failed = None;
        for _ in 0..MOST_PAGES {
            match wallet().$method(page).await {
                Ok(found) => {
                    let more = found.page_info.has_next_page && !found.edges.is_empty();
                    let end = found.page_info.end_cursor.clone();
                    rows.extend(found.edges.into_iter().map(|edge| edge.node));
                    if !more {
                        break;
                    }
                    page = Page::after(PAGE, end);
                }
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        match failed {
            Some(error) => Err(error),
            None => Ok(rows),
        }
    }};
}

/// A balance's text in the token's smallest unit; `None` for a text that
/// is not an amount of that precision (the line is then not counted).
fn units(balance: &OwnBalance) -> Option<u64> {
    crate::ticket::atoms(&balance.balance, balance.precision, "Balance", true)
        .ok()
        .and_then(|units| u64::try_from(units).ok())
}

fn state() -> State {
    let user = host::user();
    KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        if k.user != user {
            *k = Known {
                user,
                ..Known::default()
            };
        }
        k.state
    })
}

fn set(state: State) {
    KNOWN.with(|k| k.borrow_mut().state = state);
}

/// Reads what the grant gives, where it is not held yet.
async fn load() -> State {
    let found = state();
    if found != State::Unknown || host::user().is_empty() {
        return found;
    }
    let tokens: Result<Vec<TokenState>> = every!(acceptances);
    let next = match tokens {
        Ok(tokens) => {
            let balances: Vec<OwnBalance> = every!(balances_of_user).unwrap_or_default();
            KNOWN.with(|k| {
                let mut k = k.borrow_mut();
                k.tokens = tokens
                    .into_iter()
                    .filter(|t| t.state == ACCEPTED || t.state == REJECTED)
                    .map(|t| (t.token_id, t.state))
                    .collect();
                k.balances = balances
                    .iter()
                    .filter_map(|b| Some((b.token_id, units(b)?)))
                    .collect();
            });
            State::Granted
        }
        Err(refused) if not_granted(&refused) => State::None,
        Err(_) => State::Off,
    };
    set(next);
    next
}

fn described(state: State) -> Access {
    let (name, text, button) = match state {
        State::None => (
            "none",
            "Your markets first, and what your wallet holds beside a deposit: on this device only.",
            "Let the exchange read your balances to show your markets",
        ),
        State::Granted => ("granted", "", ""),
        State::Refused => ("refused", "", ""),
        State::Unknown | State::Off => ("off", "", ""),
    };
    Access {
        state: name.to_string(),
        text: text.to_string(),
        button: button.to_string(),
    }
}

/// The line of each state, by its name (for the cases the views are held to).
pub fn described_as(state: &str) -> Access {
    described(match state {
        "none" => State::None,
        "granted" => State::Granted,
        "refused" => State::Refused,
        _ => State::Off,
    })
}

/// Whether the exchange reads the user's balances, as a view shows it:
/// one line and a button where the user has not been asked.
pub async fn access() -> Access {
    described(load().await)
}

/// The user pressed the button: asked in the wallet's own view. `Err` is
/// the wallet's `needs-user`, unchanged (it names the wallet and the
/// request's id): the user has not decided yet and the client could not
/// show them the wallet's view from here. Nothing is concluded from it:
/// the line and its button stay, and the view asks again after the user
/// decided in the wallet.
pub async fn ask() -> Result<Access> {
    if host::user().is_empty() {
        return Ok(described(State::Off));
    }
    state();
    // (The user's decision may be awaited: no limit of this plugin's.)
    let next = match reader::Proxy(Remote::new("tokens").timeout(0))
        .request_read()
        .await
    {
        Ok(answer) if answer == GRANTED => State::Unknown,
        Ok(_) => State::Refused,
        Err(undecided) if undecided.kind() == kind::NEEDS_USER => return Err(undecided),
        Err(_) => State::Off,
    };
    set(next);
    Ok(described(load().await))
}

/// What is known of the user's acceptance of a token's terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Accepted,
    NotAccepted,
    Rejected,
    /// There is no grant: the exchange cannot see it.
    CannotSee,
    /// The wallet does not answer: nothing is said or held back.
    Off,
}

/// Whether the signed-in user accepted a token's terms. An acceptance is
/// for good and is not asked again; anything else is asked anew each time
/// (the user may have accepted since, on the issuer's site).
pub async fn acceptance(token: u32) -> Seen {
    match load().await {
        State::Granted => {}
        State::None | State::Refused => return Seen::CannotSee,
        State::Unknown | State::Off => return Seen::Off,
    }
    if KNOWN.with(|k| k.borrow().tokens.get(&token).is_some_and(|s| s == ACCEPTED)) {
        return Seen::Accepted;
    }
    match wallet().acceptance(token).await {
        Ok(now) => {
            KNOWN.with(|k| {
                let mut k = k.borrow_mut();
                if now == ACCEPTED || now == REJECTED {
                    k.tokens.insert(token, now.clone());
                } else {
                    k.tokens.remove(&token);
                }
            });
            match now.as_str() {
                ACCEPTED => Seen::Accepted,
                REJECTED => Seen::Rejected,
                _ => Seen::NotAccepted,
            }
        }
        Err(refused) if not_granted(&refused) => {
            set(State::None);
            Seen::CannotSee
        }
        Err(_) => Seen::Off,
    }
}

/// The user's own balance of a token, where the grant gave it.
pub async fn balance(token: u32) -> Option<u64> {
    if load().await != State::Granted {
        return None;
    }
    Some(KNOWN.with(|k| k.borrow().balances.get(&token).copied().unwrap_or(0)))
}

/// The tokens the user's wallet holds something of, where the grant gave
/// them: by number, at most `most`. Empty without the grant.
pub async fn held(most: usize) -> Vec<u32> {
    if load().await != State::Granted {
        return Vec::new();
    }
    KNOWN.with(|k| {
        k.borrow()
            .balances
            .iter()
            .filter(|(_, units)| **units > 0)
            .map(|(token, _)| *token)
            .take(most)
            .collect()
    })
}

/// A deposit or a withdrawal changed the user's balances: they are read
/// again when next needed.
pub fn moved() {
    KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        if k.state == State::Granted {
            k.state = State::Unknown;
        }
    });
}

fn rejected(token: &Token) -> bool {
    KNOWN.with(|k| {
        k.borrow()
            .tokens
            .get(&token.id)
            .is_some_and(|s| s == REJECTED)
    })
}

fn mine(token: &Token) -> bool {
    KNOWN.with(|k| {
        let k = k.borrow();
        k.balances.get(&token.id).is_some_and(|b| *b > 0)
            || k.tokens.get(&token.id).is_some_and(|s| s == ACCEPTED)
    })
}

/// A LIST OF MARKETS THE CLIENT ALREADY HAS, marked and put in the user's
/// order, HERE: the user's markets first (they own or accepted either
/// token, or have a trading balance of one, `trading`), a market of a
/// token whose terms they rejected marked so. The server is asked nothing.
pub async fn mark(markets: &mut Vec<Market>, trading: &dyn Fn(u32) -> bool) {
    if load().await != State::Granted {
        return;
    }
    for market in markets.iter_mut() {
        if let Some(token) = [&market.base, &market.quote]
            .into_iter()
            .find(|t| rejected(t))
        {
            market.mark = format!("You rejected {}'s terms", token.symbol);
        } else if [&market.base, &market.quote]
            .into_iter()
            .any(|t| mine(t) || trading(t.id))
        {
            market.yours = true;
            market.mark = "Your market".to_string();
        }
    }
    markets.sort_by_key(|m| !m.yours);
}
