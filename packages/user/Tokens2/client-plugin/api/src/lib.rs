//! The interface of the token wallet's client plugin (`tokens2`'s
//! `/client-plugin.wasm`): everything a view can ask of it and everything it
//! tells a view. A view links this crate and nothing else of the plugin.
//!
//! - Amounts are decimal text with the token's places ("12.5000"): a view
//!   never does arithmetic on precision.
//! - Accounts and tags are text.
//! - **Every list is a connection**: a [`Page`] in (`first` + `after`, or
//!   `last` + `before`), a [`Connection`] out. No method returns "all".
//! - A command replies when its transaction was applied, or with the
//!   failure; the [`Request`] row in between says where it is.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The service's name where it is the network's own.
pub const SERVICE: &str = "tokens2";

/// Whether what the plugin holds is current.
pub mod sync {
    /// The first answer has not come yet: reads wait for it.
    pub const STARTING: &str = "starting";
    /// Current as of `block`, and kept so by events.
    pub const LIVE: &str = "live";
    /// As of `block`, and no longer kept current: being read again.
    pub const STALE: &str = "stale";
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Summary {
    /// The signed-in account; empty for nobody (only what is public is shown).
    pub user: String,
    /// The block the tables are current as of.
    pub block: u32,
    /// `sync::*`
    pub status: String,
    /// Why it is stale, when it is.
    pub reason: String,
    /// How many tokens the user has a line for.
    pub balances: u32,
    /// Transfers that wait for the user to accept, and that the user sent
    /// and that wait for their receiver.
    pub waiting_for_me: u32,
    pub waiting_from_me: u32,
    /// Escrows others hold for the user, other than waiting transfers.
    pub held_for_me: u32,
    /// Commands that are not finished.
    pub open_requests: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenInfo {
    pub id: u32,
    pub precision: u8,
    /// Its symbol, lower case; empty for none.
    pub symbol: String,
    pub unrecallable: bool,
    pub issued: String,
    pub burned: String,
    pub max_issued: String,
    /// Hex; empty for no icon.
    pub icon_hash: String,
}

impl TokenInfo {
    /// How the token is called: "PSI", or "#7" for one without a symbol.
    pub fn label(&self) -> String {
        if self.symbol.is_empty() {
            format!("#{}", self.id)
        } else {
            self.symbol.to_ascii_uppercase()
        }
    }
}

/// What the user does with deposits of a token to their balance.
pub mod state {
    pub const ASK: &str = "ask";
    pub const ACCEPT: &str = "accept";
    pub const REJECT: &str = "reject";
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BalanceLine {
    pub token: TokenInfo,
    /// What the user can spend.
    pub amount: String,
    pub held_for_me: String,
    pub held_for_others: String,
    /// `state::*`
    pub state: String,
}

/// A transfer that waits to be accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PendingTransfer {
    pub token_id: u32,
    /// The token's label ("PSI", "#7").
    pub token: String,
    /// Who sent it.
    pub creditor: String,
    /// Who is to accept it.
    pub debitor: String,
    pub amount: String,
    pub memo: String,
    /// Which of several between the same two accounts.
    pub tag: String,
    /// It waits for the user (true) or was sent by the user (false).
    pub incoming: bool,
}

/// What another account holds for the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Held {
    pub token_id: u32,
    pub token: String,
    pub custodian: String,
    pub amount: String,
    pub kind: u8,
    pub tag: String,
    pub withdrawable: bool,
    pub whole_only: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OwnedToken {
    pub token: TokenInfo,
    pub ownership_pending: bool,
}

/// A movement in the user's history. See the legacy plugin's
/// `logic::describe` for the kinds.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Activity {
    pub kind: String,
    pub token_id: u32,
    pub token: String,
    pub from_holder: String,
    pub from_owner: String,
    pub to_holder: String,
    pub to_owner: String,
    /// "incoming", "outgoing" or "neither": what it did to the user's balance.
    pub effect: String,
    pub amount: String,
    pub memo: String,
    pub time: String,
}

/// Where a command is.
pub mod status {
    /// Recorded; the user has not approved it yet, or it is being signed.
    pub const ASKED: &str = "asked";
    pub const CONFIRMED: &str = "confirmed";
    pub const FAILED: &str = "failed";
}

/// What the user asked for and what became of it. There is no rollback: a
/// command that failed is a request that says so.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Request {
    pub id: u64,
    /// In words: "send 5.0000 PSI to bob".
    pub what: String,
    /// `status::*`
    pub status: String,
    /// Why it failed, if it did.
    pub error: String,
    /// The transaction's id, once it was applied.
    pub transaction: String,
    /// When it was asked for: milliseconds since the epoch.
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    /// The `Request` this was.
    pub request: u64,
    pub transaction: String,
}

/// An app's standing permission to take payments. (Not built in the client
/// plugin yet: `permissions` answers an empty page.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StandingPermission {
    pub app: String,
    pub token_id: u32,
    pub each: String,
    pub total: String,
    pub days: u32,
}

interface! {
    /// What the wallet's views (and, where marked, other apps' plugins) ask.
    pub trait Api = "tokens2" {
        /// From the broker, once, first: who is signed in, the name this
        /// plugin is deployed under, the network.
        fn login(user: String, service: String, chain: String);

        // ---- reads ----
        /// Who, as of which block, how many of what. Waits for the first
        /// answer from the node.
        fn summary() -> Summary;
        /// The user's balances by token number, each with its token's details.
        fn balances(page: Page) -> Connection<BalanceLine>;
        /// Transfers that wait, either way.
        fn waiting(page: Page) -> Connection<PendingTransfer>;
        fn held_for_me(page: Page) -> Connection<Held>;
        fn token(id: u32) -> Option<TokenInfo>;
        /// By what a person types: "3", "#3" or "psi".
        fn find_token(name: String) -> Option<TokenInfo>;
        fn owned_tokens(page: Page) -> Connection<OwnedToken>;
        /// The user's history, newest first (`first` + `after` only), of one
        /// token or (0) of all. `block` is the block it was read at: never
        /// older than what `summary` says.
        fn history(token: u32, page: Page) -> Connection<Activity>;
        fn permissions(page: Page) -> Connection<StandingPermission>;
        /// Commands, newest first.
        fn requests(page: Page) -> Connection<Request>;

        // ---- commands: one transaction each ----
        fn send(token: u32, to: String, amount: String, memo: String, require_ack: bool) -> Receipt;
        fn accept(token: u32, creditor: String, tag: String) -> Receipt;
        fn decline(token: u32, creditor: String, tag: String) -> Receipt;
        fn cancel(token: u32, debitor: String, tag: String) -> Receipt;
        fn withdraw(token: u32, custodian: String, kind: u8, tag: String, amount: String) -> Receipt;
        fn deposit(token: u32, custodian: String, kind: u8, amount: String, memo: String) -> Receipt;
        fn burn(token: u32, amount: String, memo: String) -> Receipt;
        /// `state::*`
        fn set_token_state(token: u32, state: String) -> Receipt;

        // ---- on this device, no transaction ----
        /// Shows a token though none is held (or stops showing it).
        fn watch(token: u32, on: bool);
    }
}

pub mod events {
    use super::*;
    interface! {
        /// What the plugin tells its views. A view applies an event to the
        /// page it shows, or asks for that page again.
        pub trait Api = "tokens2.events" {
            /// The tables are current as of this block.
            fn synced(block: u32);
            /// They are not, and why; they are being read again.
            fn stale(reason: String);
            /// A balance appeared or changed; all its amounts 0: it is gone.
            fn balance_changed(balance: BalanceLine);
            /// A waiting transfer or an escrow of this token appeared,
            /// changed or went.
            fn escrow_changed(token_id: u32);
            fn token_changed(token: TokenInfo);
            fn request_changed(request: Request);
        }
    }
}
