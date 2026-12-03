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
    /// Read at `block`, but the node sends no events now (it is at its
    /// limit of subscribers): a snapshot, still to be shown. Asked again
    /// later by the host.
    pub const ANSWERED: &str = "answered";
    /// As of `block`, and no longer kept current: being read again.
    pub const STALE: &str = "stale";
    /// The node refused the wallet's query (`reason` is its word): nothing
    /// new can be read until it answers. Reads that waited for the first
    /// answer fail (`refused`); the client asks again on its schedule.
    pub const FAILED: &str = "failed";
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
    /// The counts above are of what the plugin holds, which for a long
    /// list is its first page: where one of these is set there are more,
    /// and a view says "100+" (never a total it does not have).
    pub more_balances: bool,
    pub more_waiting: bool,
    pub more_held: bool,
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

/// A sub-account: an amount of a token the user sets apart under a name,
/// holding it for themselves. On the chain it is an escrow whose trustee
/// and beneficiary are both the user, of a type of the user's own and a
/// 16-byte tag (tokens2 keeps no names: "named sub-accounts became
/// escrows"). The tag is DERIVED from the name, so the same name is the
/// same sub-account on every device; the name itself is kept on this
/// device (a persistent table), so a sub-account made on another device
/// is listed here without a name (`named` false, `name` its tag's first
/// digits) until the user says its name once (`name_sub_account`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SubAccount {
    pub token_id: u32,
    /// The token's label ("PSI", "#7").
    pub token: String,
    pub name: String,
    pub named: bool,
    /// 32 hex digits.
    pub tag: String,
    pub amount: String,
    /// It stays (at 0) when emptied; otherwise it is gone with its last unit.
    pub keep_when_empty: bool,
}

/// The types of escrow the wallet uses for the user's own sub-accounts,
/// and what it offers for each (tokens2's `setOffer`; the settings are
/// fixed when an escrow opens). Both let a part be taken out; neither
/// lets anybody else open one in the user's name.
pub mod sub_account {
    /// Kept when empty (settings: partial + keep at zero).
    pub const KEPT: u8 = 16;
    /// Gone with its last unit (settings: partial).
    pub const PASSING: u8 = 17;
    pub const KEPT_SETTINGS: u8 = 16 | 8;
    pub const PASSING_SETTINGS: u8 = 16;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OwnedToken {
    pub token: TokenInfo,
    /// Offered to the user and not yet accepted (`accept_ownership`).
    pub ownership_pending: bool,
    /// The NFT that carries the ownership: whoever holds it owns the token.
    pub nft: u32,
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
    /// What kind of failure, if it failed (`psibase_client_plugin::kind`):
    /// "declined" (the user said no), "chain" (the chain refused it:
    /// `error` is the service's sentence), "unknown-outcome" (no word came
    /// back: it may still have happened; the balances will say), ...
    pub kind: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    /// The `Request` this was.
    pub request: u64,
    pub transaction: String,
    /// The block the transaction is in, where the client said (a
    /// trailing optional, added later). What the command changed shows in
    /// the plugin's tables when that block's events have come.
    pub block: Option<u32>,
}

/// A payment an app took under a standing permission.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StandingPayment {
    /// Seconds since 1970.
    pub at: u64,
    pub amount: String,
    pub memo: String,
}

/// What the user lets an app take from their balance without being asked
/// each time: one app, one token, at most `each` a payment and `total` in
/// any `days` days. Kept on this device only (the chain holds nothing of
/// it); taking it back needs no transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StandingPermission {
    pub app: String,
    pub token_id: u32,
    /// The token's label ("PSI", "#7").
    pub token: String,
    pub each: String,
    pub total: String,
    pub days: u32,
    /// Taken in the last `days` days, and what is left for now.
    pub taken: String,
    pub left: String,
    /// When it was given: seconds since 1970.
    pub since: u64,
    /// The latest payments, newest first.
    pub payments: Vec<StandingPayment>,
}

/// What another app asked of the wallet that only the user can decide, in
/// the wallet's own view. Kept on this device until it is decided (and,
/// for a permission, until the app that asked has heard the decision).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asking {
    pub id: String,
    /// The app whose plugin asked, and the app whose view started it.
    pub app: String,
    pub origin: String,
    /// `what::*`
    pub what: String,
    /// `decision::*`
    pub status: String,
    /// For a standing permission: the token, its label, and the limits
    /// as the app asked for them.
    pub token_id: u32,
    pub token: String,
    pub each: String,
    pub total: String,
    pub days: u32,
    /// Seconds since 1970.
    pub asked_at: u64,
    // (The members below were added later: trailing optionals.)
    /// The account the request was asked of.
    pub asked_of: Option<String>,
    /// Until when it can be decided, seconds since 1970. After that its
    /// state is `expired`.
    pub decide_by: Option<u64>,
    /// For the kinds with one amount (`deposit`, `payment`): decimal text.
    pub amount: Option<String>,
}

pub mod what {
    /// A standing permission to take payments.
    pub const PERMISSION: &str = "permission";
    /// To read which tokens the user holds and how much of each.
    pub const BALANCES: &str = "balances";
    /// Reserved names: a deposit into an app's custody, and one payment.
    /// No request of these kinds is recorded today (a deposit is consented
    /// to with the transaction it is in, a payment by its standing
    /// permission); a view that knows them shows `amount`.
    pub const DEPOSIT: &str = "deposit";
    pub const PAYMENT: &str = "payment";
}

pub mod decision {
    pub const WAITING: &str = "waiting";
    pub const ALLOWED: &str = "allowed";
    pub const DECLINED: &str = "declined";
    /// Not decided before `Asking::decide_by`: it can no longer be.
    pub const EXPIRED: &str = "expired";
    /// The app that asked withdrew it: it can no longer be allowed.
    pub const OVERTAKEN: &str = "overtaken";
    /// What `decision(id)` says of a request that was asked of another
    /// account than the one the wallet is entered as: `asked_of` names
    /// that account, and nothing else of the request is given.
    pub const ASKED_OF_ANOTHER: &str = "asked-of-another";
}

/// The kinds of failure of `decide`, `decide_standing` and
/// `cancel_request` that are theirs alone (the text after the kind is
/// the sentence).
pub mod decide_failure {
    /// Decided already (or withdrawn by its asker, or never asked): a
    /// request is decided at most once.
    pub const DECIDED: &str = "decided";
    /// Its time to be decided has passed.
    pub const EXPIRED: &str = "expired";
    /// Limits wider than the app asked for: the user may narrow what was
    /// asked, not widen it.
    pub const WIDER: &str = "wider-than-asked";
    /// Asked of another account than the one the wallet is entered as.
    pub const ANOTHER_ACCOUNT: &str = "another-account";
    /// Only the app that asked withdraws a request.
    pub const NOT_THE_ASKER: &str = "not-the-asker";
}

/// How long a request waits for the user's decision, in seconds.
pub const DECIDE_WITHIN: u64 = 86_400;

/// An app the user decided about reading their balances.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BalanceReader {
    pub app: String,
    pub allowed: bool,
}

/// A symbol the user holds that is on no token yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HeldSymbol {
    pub symbol: String,
    /// Offered to the user and not yet accepted: putting it on a token
    /// accepts it.
    pub offered: bool,
}

/// What a symbol costs now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Price {
    pub symbol: String,
    /// It exists already: it cannot be bought.
    pub taken: bool,
    /// It can be bought now.
    pub for_sale: bool,
    /// The token it is sold for, and the price of the moment in it, as a
    /// decimal amount ("5.0000"). It moves with demand.
    pub token_id: u32,
    pub token: String,
    pub price: String,
}

/// One of the user's balances, as another app is told it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct UserBalance {
    pub token_id: u32,
    pub symbol: String,
    pub precision: u8,
    pub balance: String,
}

/// One balance of the user's, as another app is told it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OneBalance {
    pub units: u64,
    pub text: String,
}

/// What the wallet says before the user deposits with a custodian or takes
/// back from it: of the escrow without a tag that the custodian holds, or
/// would hold, for the user under one of its types. The terms are that
/// escrow's own where there is one, and otherwise those the custodian
/// offers now (the service's rule).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CustodyTerms {
    /// A deposit by the user would be taken there.
    pub takes_deposits: bool,
    /// The user may take back what is held there themselves.
    pub withdrawable: bool,
    /// What is held there leaves only all at once.
    pub whole_only: bool,
    /// There is an escrow there already (it may hold nothing).
    pub opened: bool,
    /// What is held for the user there now, as the token writes amounts.
    pub held: String,
    /// The block this was read at (0: the client gave no stamp).
    pub block: u32,
}

/// What an account says of itself, as the wallet shows it beside the
/// account's name. Profiles' data, read through profiles' plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    /// Empty: it has given none.
    pub display_name: String,
    /// Where its picture is served (a path of the profiles service's
    /// site); empty for none known.
    pub avatar: String,
}

/// A token's settings an issuer may change.
pub mod flag {
    /// Once set the issuer can no longer recall the token from holders.
    pub const UNRECALLABLE: &str = "unrecallable";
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
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): for this app's
        /// own view and for the landing page's plugin, nobody else.
        fn card() -> psibase_client_plugin::card::Card;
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
        /// The standing permissions the user gave, by app and token.
        fn permissions(page: Page) -> Connection<StandingPermission>;
        /// Commands, newest first.
        fn requests(page: Page) -> Connection<Request>;
        /// The user's symbols that are on no token (from symbol's plugin):
        /// the symbol service's own connection, a page of at most 100, in
        /// ITS order: what the user owns first, then what they were
        /// offered, each by the symbol's number (its order
        /// need not be the alphabet's). Fails with the symbol service's
        /// sentence where that cannot list them.
        fn symbols(page: Page) -> Connection<HeldSymbol>;
        /// What a symbol costs now (from symbol's plugin), as an amount.
        fn symbol_price(name: String) -> Price;
        /// The display name and picture of an account, for showing beside
        /// its name. Asked of PROFILES' plugin, which decides whether the
        /// wallet may read profiles and asks the user the first time (the
        /// client draws that question). Refused: this fails with the kind
        /// `declined`, and a view shows the plain account name. One
        /// account a call: a view asks for the accounts it shows, as it
        /// shows them, never for a list.
        fn profile_of(account: String) -> Option<Person>;

        // ---- commands: one transaction each ----
        fn send(token: u32, to: String, amount: String, memo: String, require_ack: bool) -> Receipt;
        fn accept(token: u32, creditor: String, tag: String) -> Receipt;
        fn decline(token: u32, creditor: String, tag: String) -> Receipt;
        fn cancel(token: u32, debitor: String, tag: String) -> Receipt;
        fn withdraw(token: u32, custodian: String, kind: u8, tag: String, amount: String) -> Receipt;
        fn deposit(token: u32, custodian: String, kind: u8, amount: String, memo: String) -> Receipt;
        /// A deposit that `beneficiary`, not the user, will own.
        fn deposit_for(token: u32, custodian: String, beneficiary: String, kind: u8, amount: String, memo: String) -> Receipt;
        fn burn(token: u32, amount: String, memo: String) -> Receipt;
        /// `state::*`
        fn set_token_state(token: u32, state: String) -> Receipt;

        // ---- the issuer's ----
        /// A new token with `precision` decimal places, of which at most
        /// `max_issued` will ever exist. The user owns it.
        fn create(precision: u8, max_issued: String) -> Receipt;
        /// Takes the ownership of a token that was offered (its NFT; the
        /// step is the nft service's, added by its plugin).
        fn accept_ownership(token: u32) -> Receipt;
        fn mint(token: u32, amount: String, memo: String) -> Receipt;
        fn recall(token: u32, from: String, amount: String, memo: String) -> Receipt;
        /// `flag::*`
        fn set_flag(token: u32, flag: String, enabled: bool) -> Receipt;
        /// The token's icon: the image's bytes (in JSON, hex digits; a
        /// terminal view reads a file) and its type ("image/png",
        /// "image/svg+xml", ...). At most 32 KiB. One transaction: stored
        /// on the user's site (by the sites plugin), taken by the token
        /// service by its hash, and the user's copy removed.
        fn set_icon(token: u32, image: Vec<u8>, mime: String) -> Receipt;
        fn remove_icon(token: u32) -> Receipt;
        /// Buys the symbol `name` for a token the user owns, for at most
        /// `max_price` (an amount of the token symbols are sold for). ONE
        /// transaction: the payment into the symbol service's escrow, and
        /// the purchase, which symbol's plugin adds.
        fn buy_symbol(token: u32, name: String, max_price: String) -> Receipt;
        /// Puts a symbol the user holds on a token the user owns.
        fn name_token(token: u32, symbol: String) -> Receipt;
        /// Takes the symbol off a token.
        fn unname_token(token: u32) -> Receipt;

        // ---- on this device, no transaction ----
        // ---- sub-accounts: the user's own, under names ----
        /// The user's sub-accounts. The service has no list of them alone:
        /// this is the list of what is held for the user with the others
        /// left out, so a page may be shorter than asked, or empty, and
        /// still have a next page; it never claims to be complete when it
        /// is not.
        fn sub_accounts(page: Page) -> Connection<SubAccount>;
        /// The user's sub-accounts of ONE token: the service's own list
        /// of exactly those (what the user holds for themself of the
        /// token), read at the node a page at a time, forward (`first`,
        /// `after`). Unlike `sub_accounts`, a page is as long as asked
        /// while there are rows, and nothing else is read to make it.
        fn sub_accounts_of(token: u32, page: Page) -> Connection<SubAccount>;
        /// Makes a sub-account of `token` called `name` and puts `amount`
        /// in it, in one transaction (the offer for its type, then the
        /// transfer). `keep_when_empty`: it stays at 0 when emptied (no
        /// action of the service removes it then); otherwise it is gone
        /// with its last unit.
        fn create_sub_account(token: u32, name: String, amount: String, keep_when_empty: bool) -> Receipt;
        /// From the user's balance into a sub-account, and back.
        fn sub_deposit(token: u32, name: String, amount: String) -> Receipt;
        fn sub_withdraw(token: u32, name: String, amount: String) -> Receipt;
        /// From one of the user's sub-accounts to another.
        fn sub_move(token: u32, from: String, to: String, amount: String) -> Receipt;
        /// Says the name of a sub-account of `token` made elsewhere: true
        /// if the user has one whose tag is that name's (looked up by its
        /// address); the name is then kept on this device.
        fn name_sub_account(token: u32, name: String) -> bool;
        /// What the user, as a trustee, offers for escrows of a type of
        /// their own (tokens2's `setOffer`; `settings` none: no offer).
        fn set_offer(token: u32, kind: u8, settings: Option<u8>) -> Receipt;
        /// Whether `custodian` would take a deposit of `token` from the
        /// signed-in user in its holding of type `kind` (16 and up), on
        /// what terms, and what it holds for them there now: one read at
        /// the node, of three keys (the offer, the escrow, the token),
        /// stamped with its block. For the wallet's own view, which says
        /// it before anything is moved. A type below 16 (the service's
        /// own) and the user as their own custodian are refused in words
        /// before anything is asked.
        fn custody(token: u32, custodian: String, kind: u8) -> CustodyTerms;

        /// Shows a token though none is held (or stops showing it).
        fn watch(token: u32, on: bool);
        /// Lets `app` take up to `each` per payment and `total` in any
        /// `days` days of `token`. For the wallet's own view.
        fn allow(app: String, token: u32, each: String, total: String, days: u32);
        fn revoke(app: String, token: u32);
        /// What other apps asked that waits for the user (and decisions
        /// the asking app has not heard yet). For the wallet's own view.
        fn decisions(page: Page) -> Connection<Asking>;
        fn decision(id: String) -> Option<Asking>;
        /// The user's decision of a request, given in the wallet's own
        /// view and nowhere else.
        fn decide(id: String, allow: bool);
        /// Allows a request for a standing permission with limits of the
        /// user's own: no wider than the app asked (`each` and `total` no
        /// more; `days`, the span the total is counted over, no fewer),
        /// and within the wallet's own limits for any permission. Wider
        /// is the failure `wider-than-asked`. Decided at most once, as
        /// `decide`. From the wallet's own view only.
        fn decide_standing(id: String, each: String, total: String, days: u32);
        /// For the app that asked: withdraws its own request that still
        /// waits. Its state is `overtaken`; it can no longer be allowed.
        /// Anybody else is refused (`not-the-asker`).
        fn cancel_request(id: String);
        /// The apps the user decided about reading their balances, and
        /// forgetting one (it is asked about again).
        fn readers(page: Page) -> Connection<BalanceReader>;
        fn forget_reader(app: String);

        // ---- for other apps' plugins (the sender is not this app) ----
        /// The user's balances. Whether an app may read them is the
        /// user's to decide, once per app, in the wallet's own view: until
        /// then the answer is the failure `needs-user` (the client brings
        /// the wallet's view forward and delivers the call again when the
        /// decision is made). The answer is kept on this device.
        fn balances_of_user(page: Page) -> Connection<UserBalance>;
        /// One of the user's balances, by its token: the same permission
        /// and the same decision as `balances_of_user` (the app that asks
        /// is the caller). `units` is the amount in the smallest unit,
        /// `text` the same with the token's precision.
        fn balance_of_user(token: u32) -> OneBalance;
        /// A payment to the calling app's own account under the standing
        /// permission the user gave it. Nobody is asked: the permission is
        /// the check. `expected_user` is who the app believes is signed in.
        fn pay(token: u32, amount: String, memo: String, expected_user: String) -> Receipt;
        /// The calling app's own permission for `token`, if it has one.
        fn my_permission(token: u32) -> Option<StandingPermission>;
        /// The calling app gives its permission up.
        fn give_up(token: u32);
        /// The calling app asks the user for a standing permission. The
        /// wallet's own view explains the limits and takes the decision:
        /// until then the answer is the failure `needs-user` (see
        /// `balances_of_user`). True if it was given, false if declined.
        fn request_permission(token: u32, each: String, total: String, days: u32) -> bool;
        fn to_units(token: u32, amount: String) -> u64;
        fn to_decimal(token: u32, units: u64) -> String;
        /// Adds, to a transaction the calling app's plugin opened, a
        /// deposit of the user's into what THAT app holds for them
        /// (`<caller>.<user>`, type `kind`): the payment half of a
        /// purchase. `amount_units` is digits, the smallest unit. It
        /// submits nothing; the user sees the transaction before it is
        /// signed, because it crosses apps.
        fn deposit_into(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        /// The mirror of `deposit_into`: adds, to a transaction the
        /// calling app's plugin opened, a withdrawal of the user's from
        /// what THAT app holds for them (`<caller>.<user>`, type `kind`,
        /// no tag) to the user's own balance. The custodian is the caller
        /// and nothing else: it is not an argument. It asks the user
        /// nothing of its own (it only moves the user's funds toward the
        /// user); the transaction is shown and signed as any that crosses
        /// apps. The service's rules stand: an escrow that is whole-only
        /// is not withdrawn from in part. `amount_units` is digits, the
        /// smallest unit. It submits nothing.
        fn withdraw_from(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        /// For the network's resource app (`vserver`) only: adds, to the
        /// transaction `tx`, a deposit of the user's into their FUEL (what
        /// the resource service holds for them, type 2): at most
        /// `at_most_units`, and no more than the user has, so that a
        /// refill the user cannot afford in full never fails the
        /// transaction it travels with. Answers how much was added, in
        /// the smallest unit, as digits; "0": nothing was added. Nobody is
        /// asked: the user's auto-fill setting on the chain is their word,
        /// and the resource app's plugin acts on it.
        fn refuel(tx: u64, token: u32, at_most_units: String, memo: String) -> String;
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
            /// The tokens the user owns, or the offers of ownership, changed.
            fn owned_changed();
            /// The wallet took a movement that names the user (or was read
            /// anew): a page of history a view shows is to be read again.
            /// A change of a figure alone does not say this.
            fn history_changed(since: u32, moves: u32);
            /// A standing permission was given, changed, used or taken back.
            fn permission_changed(app: String, token_id: u32);
            /// What waits for the user's decision changed.
            fn decisions_changed();
            /// Read at `block`, and the node sends no events now: what is
            /// shown is a snapshot until it does.
            fn answered(block: u32, reason: String);
            /// Something happened that the user would want to know of even
            /// when the wallet is not what they are looking at, in words:
            /// "bob sent you 5.0000 PSI: it waits for you to accept". A
            /// client shows it on its frame when this app is in the
            /// background. It changes nothing a view shows.
            fn notice(text: String);
        }
    }
}
