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
//! The wallet's side (its plugin's `request_read`, `balances`,
//! `acceptances`, `acceptance`) is being added on
//! claude/token-terms-page-2404; this module is the one place its names
//! and shapes are written, to be reconciled there. A wallet that does not
//! know the questions is "off": nothing is asked of the user, nothing is
//! held back, nothing is marked.

use crate::api::{Access, Market, Token};
use psibase_client_plugin::{host, interface, Remote};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// One of the user's own balances, as the wallet's plugin answers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OwnBalance {
    pub token: u32,
    pub symbol: String,
    pub precision: u8,
    /// In the token's smallest unit.
    pub amount: u64,
}

/// Where the user stands with one token: `none`, `accepted`, `rejected`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenState {
    pub token: u32,
    pub state: String,
}

interface! {
    pub trait Reader = "tokens2" {
        /// Asks the user, in the wallet's own view, to let the calling
        /// app read their balances and acceptances: `granted` or `refused`.
        fn request_read() -> String;
        fn balances() -> Vec<OwnBalance>;
        fn acceptances() -> Vec<TokenState>;
        fn acceptance(token: u32) -> String;
    }
}

/// What the wallet says where there is no grant.
const NOT_GRANTED: &str = "not granted";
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
    reader::Proxy(Remote::new("tokens2"))
}

fn state() -> State {
    let user = host::user();
    KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        if k.user != user {
            *k = Known { user, ..Known::default() };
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
    let next = match wallet().acceptances().await {
        Ok(tokens) => {
            let balances = wallet().balances().await.unwrap_or_default();
            KNOWN.with(|k| {
                let mut k = k.borrow_mut();
                k.tokens = tokens.into_iter().filter(|t| t.state == ACCEPTED || t.state == REJECTED).map(|t| (t.token, t.state)).collect();
                k.balances = balances.into_iter().map(|b| (b.token, b.amount)).collect();
            });
            State::Granted
        }
        Err(refused) if refused.text().contains(NOT_GRANTED) => State::None,
        Err(_) => State::Off,
    };
    set(next);
    next
}

fn described(state: State) -> Access {
    let (name, text, button) = match state {
        State::None => ("none", "Your markets first, and what your wallet holds beside a deposit: on this device only.", "Let the exchange read your balances to show your markets"),
        State::Granted => ("granted", "", ""),
        State::Refused => ("refused", "", ""),
        State::Unknown | State::Off => ("off", "", ""),
    };
    Access { state: name.to_string(), text: text.to_string(), button: button.to_string() }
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

/// The user pressed the button: asked in the wallet's own view.
pub async fn ask() -> Access {
    if host::user().is_empty() {
        return described(State::Off);
    }
    state();
    let next = match wallet().request_read().await {
        Ok(answer) if answer == "granted" => State::Unknown,
        Ok(_) => State::Refused,
        Err(_) => State::Off,
    };
    set(next);
    described(load().await)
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
        Err(refused) if refused.text().contains(NOT_GRANTED) => {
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
    KNOWN.with(|k| k.borrow().tokens.get(&token.id).is_some_and(|s| s == REJECTED))
}

fn mine(token: &Token) -> bool {
    KNOWN.with(|k| {
        let k = k.borrow();
        k.balances.get(&token.id).is_some_and(|b| *b > 0) || k.tokens.get(&token.id).is_some_and(|s| s == ACCEPTED)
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
        if let Some(token) = [&market.base, &market.quote].into_iter().find(|t| rejected(t)) {
            market.mark = format!("You rejected {}'s terms", token.symbol);
        } else if [&market.base, &market.quote].into_iter().any(|t| mine(t) || trading(t.id)) {
            market.yours = true;
            market.mark = "Your market".to_string();
        }
    }
    markets.sort_by_key(|m| !m.yours);
}
