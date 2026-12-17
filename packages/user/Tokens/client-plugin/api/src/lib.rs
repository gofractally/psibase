//! The interface of the token wallet's client plugin (`tokens`'s
//! `/client/client-plugin.wasm`): everything a view can ask of it and everything it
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
pub const SERVICE: &str = "tokens";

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
    /// The name its issuer gave it ("PSI") and the group ("open"), each
    /// empty for none.
    pub name: String,
    pub group: String,
    /// THE ISSUER'S NAME OF THE TOKEN, whole: "bridge.open.PSI",
    /// "alice.GOLD", or "alice.#7" while its issuer has not named it.
    /// Shown as the token's name where it has no symbol, and beside the
    /// symbol on request where it has one.
    pub issuer_name: String,
    /// WHAT THE TOKEN IS CALLED, as the plugin worked it out by the one
    /// rule ([`TokenInfo::label`]): a view shows this and decides
    /// nothing. Where it is a symbol, `issuer_name` stands beside it on
    /// request.
    pub label: String,
    /// The issuer gave up its right to transfer from any address.
    pub unrecallable: bool,
    pub issued: String,
    /// What was destroyed: the amount at the token's retired address.
    pub retired: String,
    pub max_issued: String,
    /// Hex; empty for no icon.
    pub icon_hash: String,
    /// The issuer gave up freezing addresses (it may still unfreeze).
    pub unfreezable: bool,
    /// The token's issuer: the account that created it, for good.
    pub issuer: String,
    /// The issuer chooses who may accept the token (never with
    /// `open_to_all`).
    pub approves_holders: bool,
    /// The issuer gave up choosing its holders, for good.
    pub open_to_all: bool,
    /// The issuer may read every balance and transfer of the token:
    /// fixed when the token was created.
    pub issuer_sees_all: bool,
    /// The issuer gave up cancelling the issuance. Clear: the issuer can
    /// cancel this token; balances are then gone.
    pub uncancellable: bool,
    /// ISSUER OVERRIDES, as bits (1 transfers, 2 who may hold it, 4
    /// set-up, 8 balances): the groups of the token's actions routed to
    /// its issuer's service now, and those it may still come to route.
    /// `may_proxy` not 0: this token is run by its issuer's contract;
    /// the network guarantees only its interface.
    pub proxies: u8,
    pub may_proxy: u8,
    /// 0, or the issuance is cancelled and this is the time (seconds
    /// since 1970) from which anyone may remove what is left of it.
    pub cancelled: u32,
}

/// A token's public totals (gofractally/psibase#2470). Counts as
/// digits; amounts as decimals with the token's places.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenStats {
    /// Movements after which the tokens were another account's, and how
    /// much they moved.
    pub transfers: String,
    pub volume: String,
    /// Movements after which the same account's tokens were in another's
    /// keeping (into an app's, or out of it), and how much.
    pub custody_moves: String,
    pub custody_volume: String,
    /// The accounts whose own balance of the token is not zero.
    pub holders: u32,
    /// What has been issued and what has been retired.
    pub issued: String,
    pub retired: String,
    /// The day these are the totals of: days since 1 January 1970.
    pub day: u32,
}

impl TokenInfo {
    /// HOW THE TOKEN IS CALLED, the one rule for every view: the symbol
    /// this chain registered for it ("PSI"), or else its issuer's name
    /// of it ("bridge.open.PSI"). ("#7": a token nothing is known of.)
    pub fn label(&self) -> String {
        if !self.symbol.is_empty() {
            self.symbol.to_ascii_uppercase()
        } else if !self.issuer_name.is_empty() {
            self.issuer_name.clone()
        } else {
            format!("#{}", self.id)
        }
    }

    /// What stands beside the label on request (the (i)): the issuer's
    /// name of the token where the label is a symbol; nothing where the
    /// label already is that name.
    pub fn label_note(&self) -> &str {
        if self.symbol.is_empty() {
            ""
        } else {
            &self.issuer_name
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
    /// The token's issuer has frozen the user's balance: nothing arrives
    /// and nothing leaves until it is unfrozen.
    pub frozen: bool,
    /// The user has accepted the token: this is a balance, and not only
    /// a line for something that waits or is held for them.
    pub accepted: bool,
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
    /// What its sender said it is for. It is in no row of the ledger: it
    /// is read from the history's sending event, and is empty where that
    /// could not be read.
    pub memo: String,
    /// Which of several between the same two accounts.
    pub tag: String,
    /// It waits for the user (true) or was sent by the user (false).
    pub incoming: bool,
    /// The token's issuer has frozen it: it is neither accepted nor sent
    /// back nor taken back until it is unfrozen.
    pub frozen: bool,
    /// (Added later: a trailing optional.) THE PLUGIN'S PENDING STATE of
    /// this row: `Some(true)` while it is in a transaction this plugin
    /// sent (`accept_all`) and the row has not left the picture yet. A
    /// view draws it as being accepted and offers nothing on it. It ends
    /// when the transaction's events take the row away, or when the
    /// transaction was not applied.
    pub settling: Option<bool>,
}

/// THE MOST TRANSFERS `accept_all` ACCEPTS IN ONE TRANSACTION. A
/// transaction has at most 64 actions (the broker's `MAX_ACTIONS`), one
/// sent as a role at most 16 (the supervisor's roles wire), and the
/// account's key publications may ride the same transaction: 16 fits every
/// case, and its approval is still a sentence a person reads.
pub const ACCEPT_ALL_MOST: u32 = 16;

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
    /// The token's issuer has frozen it.
    pub frozen: bool,
}

/// An escrow's terms in plain words (tokens's `terms` bits): who may
/// take funds out of it, who may put funds in, and how it behaves. Fixed
/// when an escrow opens.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct EscrowTerms {
    pub trustee_withdraws: bool,
    pub beneficiary_withdraws: bool,
    /// Somebody other than its two accounts may deposit.
    pub strangers_deposit: bool,
    /// The row stays when it is empty.
    pub kept_at_zero: bool,
    /// Funds leave it only as the whole amount.
    pub all_or_nothing: bool,
}

/// A sub-account: an amount of a token the user sets apart under a name,
/// holding it for themselves. On the chain it is an escrow whose trustee
/// and beneficiary are both the user, of a type of the user's own and a
/// 16-byte tag (tokens keeps no names: "named sub-accounts became
/// escrows"). THE NAME IS THE TAG ([`tag_of_name`]): its UTF-8 bytes,
/// 1 to 16 of them, padded with zero bytes at the end. So the name is
/// read back from the ledger on any device (`named` true). A tag that is
/// not such a name (one made by an older wallet, which hashed the name;
/// or by anything else) is listed by its hex digits (`named` false)
/// unless this device was told its name then (`name_sub_account`).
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
/// and what it offers for each (tokens's `setOffer`; the terms are
/// fixed when an escrow opens). Both let a part be taken out, by the user
/// as trustee and as beneficiary; neither takes a deposit from anybody
/// else.
pub mod sub_account {
    /// Kept when empty (terms: both withdraw + keep at zero).
    pub const KEPT: u8 = 16;
    /// Gone with its last unit (terms: both withdraw).
    pub const PASSING: u8 = 17;
    /// `tokens_core::terms`: TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS |
    /// KEEP_ZERO, and the first two alone.
    pub const KEPT_TERMS: u8 = 0x01 | 0x02 | 0x20;
    pub const PASSING_TERMS: u8 = 0x01 | 0x02;
}

/// The most bytes of a name that is a tag.
pub const MAX_NAME: usize = 16;

/// Why a text is not a name that can be a tag, in words; `None`: it is one.
/// The rule, the same wherever a name is a tag: UTF-8, 1 to 16 BYTES, no
/// zero byte, printable characters only, no space at either end, compared
/// exactly (no case folding).
pub fn name_refusal(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("a name has at least one character".to_string());
    }
    if name.len() > MAX_NAME {
        return Some(format!(
            "that name is {} bytes long: a name is stored on the chain as it is written, in 16 bytes at most (a letter with an accent, or an emoji, is more than one)",
            name.len()
        ));
    }
    if name
        .chars()
        .any(|c| c.is_control() || (c.is_whitespace() && c != ' '))
    {
        return Some("a name has printable characters only".to_string());
    }
    if name.starts_with(' ') || name.ends_with(' ') {
        return Some("a name has no space at its beginning or end".to_string());
    }
    None
}

/// The tag a name is: its bytes, then zero bytes up to 16, as 32 hex digits.
pub fn tag_of_name(name: &str) -> std::result::Result<String, String> {
    if let Some(why) = name_refusal(name) {
        return Err(why);
    }
    let mut bytes = [0u8; MAX_NAME];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The name a tag is, if it is one (32 hex digits that are a name's bytes
/// padded with zeros at the end). None: shown as its hex digits.
pub fn name_of_tag(tag: &str) -> Option<String> {
    if tag.len() != 2 * MAX_NAME || !tag.is_ascii() {
        return None;
    }
    let bytes = (0..MAX_NAME)
        .map(|i| u8::from_str_radix(&tag[2 * i..2 * i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    let end = bytes
        .iter()
        .rposition(|b| *b != 0)
        .map_or(0, |last| last + 1);
    let name = std::str::from_utf8(&bytes[..end]).ok()?;
    (name_refusal(name).is_none() && !name.contains('\0')).then(|| name.to_string())
}

/// A tokens address, as text: the trustee holds for the beneficiary; an
/// account's own balance is that account as both, type 0, no tag.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Address {
    pub trustee: String,
    pub beneficiary: String,
    pub kind: u8,
    /// Empty, or 32 hex digits.
    pub tag: String,
    /// The tag as the name it is ([`name_of_tag`]); empty when it is not
    /// one. Written by the wallet's plugin; ignored where an app gives an
    /// address.
    pub name: String,
}

impl Address {
    /// An account's own balance.
    pub fn own(account: impl Into<String>) -> Address {
        let account = account.into();
        Address {
            trustee: account.clone(),
            beneficiary: account,
            ..Address::default()
        }
    }
    /// What `trustee` holds for `beneficiary` under its type `kind`, no tag.
    pub fn held(trustee: impl Into<String>, beneficiary: impl Into<String>, kind: u8) -> Address {
        Address {
            trustee: trustee.into(),
            beneficiary: beneficiary.into(),
            kind,
            ..Address::default()
        }
    }
    pub fn is_own(&self) -> bool {
        self.trustee == self.beneficiary && self.kind == 0 && self.tag.is_empty()
    }
    /// In words: "alice", "exchange for alice (type 16)", "alice's sub-account savings".
    pub fn words(&self) -> String {
        let tag = match (self.tag.is_empty(), self.name.is_empty()) {
            (true, _) => String::new(),
            (false, false) => format!(" \"{}\"", self.name),
            (false, true) => format!(" tag {}", self.tag),
        };
        if self.is_own() {
            self.trustee.clone()
        } else if self.trustee == self.beneficiary {
            format!("{}'s own holding of type {}{tag}", self.trustee, self.kind)
        } else {
            format!(
                "what {} holds for {} (type {}{tag})",
                self.trustee, self.beneficiary, self.kind
            )
        }
    }
}

/// The limits of a standing permission, as asked for or as given.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Limits {
    /// The most one payment may be, and the most in any `days` days.
    pub each: String,
    pub total: String,
    pub days: u32,
}

/// Another app's request, as the wallet's OWN view is given it by its id
/// (`request(id)`): everything an approval screen shows comes from here
/// and nothing from an address or from the asking app's words.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Requested {
    pub id: String,
    /// The app whose VIEW started it, and the app whose PLUGIN sent it
    /// (the same when one app did both): the broker's stamps, never an
    /// argument.
    pub asker: String,
    pub sender: String,
    /// The account it was made as.
    pub user: String,
    /// `what::*`. A view shows the kinds it knows and treats any other as
    /// a request it cannot show, never as a payment.
    pub what: String,
    pub token: u32,
    /// For a payment: the amount with the token's places, exactly as the
    /// action will carry it, and the same in the smallest unit, as digits.
    pub amount: String,
    pub units: String,
    /// For a payment: where from (the user's) and where to.
    pub from: Address,
    pub to: Address,
    pub memo: String,
    /// While `pending`: the standing permission the asker asked for, if it
    /// asked for one. Once decided: the one the USER gave with the
    /// decision, with the user's own limits whatever was asked; nothing
    /// if none was given (one payment approved, or declined).
    pub standing: Option<Limits>,
    /// Seconds since 1970.
    pub made: u64,
    pub expires: u64,
    /// `request_state::*`. A decided request still answers until it
    /// expires or its asker has used it.
    pub state: String,
    /// Whether this user has never approved anything here for this
    /// (asker, sender, destination), and when they first did. Written
    /// only by an approval in the wallet's own view.
    pub first_time: bool,
    pub first_approved: Option<u64>,
    /// Where to go back, ONCE DECIDED (never while pending): a path on the
    /// ASKER's own origin (it begins with `/`), or empty where the host
    /// returns by itself.
    pub back: Option<String>,
}

pub mod request_state {
    pub const PENDING: &str = "pending";
    pub const APPROVED: &str = "approved";
    pub const DECLINED: &str = "declined";
}

/// Where the user goes after a decision: see [`Requested::back`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Back {
    pub back: String,
}

/// The failure kind of `request`, `decide` and `decide_standing` for an id
/// nothing can be decided under HERE and NOW: never asked, used, expired,
/// withdrawn, or asked of another account. One kind and one sentence for
/// all of them, so that an id tells nothing; and a kind of its own, so
/// that a view never shows "the host did not answer" as "no such request".
pub const NO_REQUEST: &str = "no-request";

/// Whether a failure is [`NO_REQUEST`]. The failure's message begins
/// `no-request: ` (the form every failure with a kind travels in); the
/// runtime's `Error::kind()` knows the kinds of the runtime only, so a
/// view asks this, and a page tests that beginning.
pub fn is_no_request(error: &psibase_client_plugin::Error) -> bool {
    error
        .message()
        .strip_prefix(NO_REQUEST)
        .is_some_and(|rest| rest.starts_with(": "))
}
/// The failure kind of ANY method for a caller it does not answer: every
/// method answers one class of caller (the wallet's own view; another
/// app's plugin acting for that app's own page; anybody), by who sent the
/// message and which app's view began the chain of messages it belongs
/// to. The failure's message begins `not-the-caller: `. Nothing was read,
/// written or asked.
pub const NOT_THE_CALLER: &str = "not-the-caller";

/// How long a PAYMENT request waits for the user, and an approval for its
/// asker, in seconds.
pub const PAYMENT_WITHIN: u64 = 900;
/// The most requests of one app that wait for one user at a time.
pub const MAX_WAITING: usize = 8;
/// The longest return path a request records.
pub const MAX_BACK: usize = 512;

/// What a token's issuer has recorded for an account, in advance of its
/// accepting the token.
pub mod standing {
    pub const NONE: &str = "none";
    pub const APPROVED: &str = "approved";
    pub const REJECTED: &str = "rejected";
}

/// What another app's plugin is told of the user and a token it names
/// (`acceptance`).
pub mod accepted {
    /// The user has not accepted the token.
    pub const NONE: &str = "none";
    /// The user has accepted it: agreed to its issuer's terms.
    pub const ACCEPTED: &str = "accepted";
    /// The user accepted it and now refuses it: nobody can send it to them.
    pub const REJECTED: &str = "rejected";
}

/// One token the user has accepted, as an app with the read grant is
/// told it (`acceptances`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AcceptanceOf {
    pub token_id: u32,
    /// `accepted::ACCEPTED` or `accepted::REJECTED`.
    pub state: String,
}

/// The read grant's answers.
pub mod read {
    /// `request_read`: the user let the app read.
    pub const GRANTED: &str = "granted";
    /// `request_read`: the user said no.
    pub const REFUSED: &str = "refused";
    /// The kind of the failure of a read made without the grant.
    pub const NOT_GRANTED: &str = "not-granted";
}

/// Where the user stands with one token.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Acceptance {
    pub token: TokenInfo,
    /// The user has accepted the token (agreed to its issuer's terms): it
    /// has a balance of it, which may be empty.
    pub accepted: bool,
    /// `standing::*`: what the issuer recorded for the user.
    pub standing: String,
    /// Not accepted, and rejected by the issuer: accepting would fail.
    pub refused: bool,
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
    /// What whoever made this movement said. A transfer that waited is
    /// two movements, each with its own memo.
    pub memo: String,
    pub time: String,
    /// The kinds of the two addresses (2: unissued, 3: retired).
    pub from_kind: u8,
    pub to_kind: u8,
    /// The tag of the waiting transfer this movement sent or ended; empty
    /// for a movement of neither.
    pub waiting_tag: String,
    /// For a movement that ended a waiting transfer: what its sender said
    /// when it was sent. Empty otherwise, or where not known.
    pub sent_memo: String,
    /// Whose act it was: a party of the address the funds left, or the
    /// token's issuer taking by its right.
    pub by: String,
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
    /// (Added later: trailing optionals.) What a view says of it, the same
    /// in every view: "Sent 5.0000 PSI to @bob: applied in block 12" (or
    /// ": applied" where the host named no block). A receipt is of an
    /// APPLIED transaction, always: what is not known to be applied is a
    /// failure (`unknown-outcome`, see [`NOT_KNOWN`]), never a receipt. An
    /// account in it is written `@name`, and `names` lists exactly those:
    /// a view marks `@<name>` for the names listed and nothing else.
    pub text: Option<String>,
    pub names: Option<Vec<String>>,
}

/// In the sentence of a command whose outcome the host could not learn
/// (a failure of the kind `unknown-outcome` from one of the wallet's
/// commands): "Sent 5.0000 PSI to @bob; it is not known whether it was
/// applied. Look at the token's activity before sending it again." A view
/// shows a failure that has it as it is, with nothing of its own added.
pub const NOT_KNOWN: &str = "it is not known whether it was applied";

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
    /// (Added later: a trailing optional.) Where its payments go, when
    /// that is not the app's own balance: a permission given on a payment
    /// request is for one destination.
    pub to: Option<Address>,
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
    /// For a standing permission: the token, its label, and the limits:
    /// as the app asked for them while it waits, as the USER set them
    /// once it is allowed.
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
    /// THE READ GRANT: to read the user's balances and which tokens the
    /// user has accepted or rejected.
    pub const BALANCES: &str = "balances";
    /// A reserved name: a deposit into an app's custody (none is recorded
    /// under it: a deposit is asked for as a payment).
    pub const DEPOSIT: &str = "deposit";
    /// One movement of the user's tokens to an address, into a transaction
    /// the asking app is building (`request_payment`).
    pub const PAYMENT: &str = "payment";
    /// The user's acceptance of a token they do not hold yet, into a
    /// transaction the asking app is building (`accept_into`).
    pub const ACCEPT: &str = "accept";
}

/// What `accept_into` answers.
pub mod accepting {
    pub const HELD: &str = "held";
    pub const ADDED: &str = "added";
    pub const DECLINED: &str = "declined";
}

pub mod decision {
    pub const WAITING: &str = "waiting";
    pub const ALLOWED: &str = "allowed";
    pub const DECLINED: &str = "declined";
    /// Not decided before `Asking::decide_by`: it can no longer be.
    pub const EXPIRED: &str = "expired";
    /// The app that asked withdrew it: it can no longer be allowed.
    pub const OVERTAKEN: &str = "overtaken";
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

/// What a [`Source`] is.
pub mod source {
    /// The user's own balance.
    pub const BALANCE: &str = "balance";
    /// A sub-account of the user's own (`name`: its name).
    pub const SUB_ACCOUNT: &str = "sub-account";
    /// What another account holds for the user, which the user may
    /// withdraw from (`from.trustee`: that account).
    pub const HOLDING: &str = "holding";
}

/// ONE PLACE A TOKEN OF THE USER'S CAN BE PAID FROM, as another app is
/// told it: `from` is what the app names in `request_payment`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Source {
    /// [`source`]'s words.
    pub what: String,
    /// All empty for the user's own balance.
    pub from: Address,
    /// A sub-account's name (or its tag's digits where it is no name).
    pub name: String,
    /// What is there, with the token's precision; and in its smallest unit.
    pub amount: String,
    pub units: u64,
    /// It is taken out whole or not at all.
    pub whole_only: bool,
}

/// One balance of the user's, as another app is told it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OneBalance {
    pub units: u64,
    pub text: String,
}

// ---- the reads of the wallet's own pages ----

/// What is at an address of a token now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AddressState {
    /// What is there, as the token writes amounts.
    pub amount: String,
    /// There is a row there (it may hold nothing).
    pub exists: bool,
    /// The token's issuer has frozen it.
    pub frozen: bool,
}

/// One account that accepted a token, as its issuer reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HolderRow {
    pub account: String,
    pub amount: String,
    pub frozen: bool,
}

/// A page of them; `next` is the `after` of the page that follows, empty
/// at the end.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HolderPage {
    pub holders: Vec<HolderRow>,
    pub next: String,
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
    /// The token's issuer has frozen the escrow: nothing goes in and
    /// nothing comes out.
    pub frozen: bool,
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
    /// Once set the issuer can no longer take the token from holders.
    pub const UNRECALLABLE: &str = "unrecallable";
    /// Once set the issuer can no longer freeze an address of the token.
    pub const UNFREEZABLE: &str = "unfreezable";
    /// The issuer chooses who may accept the token. On and off, until the
    /// token is open to all.
    pub const APPROVES_HOLDERS: &str = "approves-holders";
    /// Once set anyone may accept the token and the issuer can never
    /// choose its holders.
    pub const OPEN_TO_ALL: &str = "open-to-all";
    /// Once set the issuer can no longer cancel the issuance.
    pub const UNCANCELLABLE: &str = "uncancellable";
}

/// The groups of a token's actions its issuer may route to its own
/// service (`TokenInfo::proxies`, `TokenInfo::may_proxy`).
pub mod proxy {
    pub const TRANSFER: u8 = 1;
    pub const ACCEPT: u8 = 2;
    pub const SET_UP: u8 = 4;
    pub const READ: u8 = 8;
    /// The words for a set of groups, for a person.
    pub fn words(bits: u8) -> String {
        let names: Vec<&str> = [
            (TRANSFER, "transfers"),
            (ACCEPT, "who may hold it"),
            (SET_UP, "setting up escrows and offers"),
            (READ, "balances"),
        ]
        .iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| *name)
        .collect();
        if names.is_empty() {
            "nothing".to_string()
        } else {
            names.join(", ")
        }
    }
}

/// What the wallet says of every token whose issuer may route any of its
/// actions to its own service.
pub const RUN_BY_ISSUER: &str =
    "this token is run by its issuer's contract; the network guarantees only its interface";

// ---------------------------------------------------------------------
// DISPLAY-READY ANSWERS. Everything below is said by the plugin so that
// every view (a page, a terminal) shows the same words for the same
// state and computes none of them. Rules:
// - An amount text is grouped in thousands and has exactly the token's
//   places ("1,204.5000"); with its token: "1,204.5000 PSI", and a token
//   without a symbol is "Token #3".
// - An ACCOUNT NAME inside a sentence is written `@name`, and the record
//   lists those names (`names`): a view marks `@<name>` for the names
//   listed, in that text only. A MEMO is a member of its own, shown as it
//   was written and never searched for names.
// - Nothing here knows which view or host asks.

/// What a person fills in for a command: the typed members are text as
/// typed; `form(draft)` says what to ask and what is wrong, `place(draft)`
/// does it. Which members a kind reads: [`kind`] (the order of a kind's
/// fields is also the order of the words of its command line).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Draft {
    /// `draft::*`
    pub kind: String,
    /// The token by number, where a row gave it; 0: `token_text` is read
    /// ("psi", "3", "#3").
    pub token: u32,
    pub token_text: String,
    /// The other account, as typed: who is sent to, the keeper (custodian),
    /// the app, who is recalled from, a waiting transfer's other party.
    pub account: String,
    /// `deposit-for`: who will own it.
    pub beneficiary: String,
    pub amount: String,
    pub memo: String,
    /// A sub-account's name; and the second one (`move`: to).
    pub name: String,
    pub other: String,
    /// A keeper's type of account, as typed ("16").
    pub type_text: String,
    /// An escrow's or a waiting transfer's tag (from a row).
    pub tag: String,
    /// A standing permission's limits, as typed.
    pub each: String,
    pub total: String,
    pub days: String,
    /// One more word, by kind: keep (`y`/`n`), a token's state, on/off, a
    /// symbol, a number of decimals, a flag's name, an offer's settings.
    pub option: String,
    /// And another: the most that may exist, the most to pay, a file, on/off.
    pub second: String,
    /// `move`: from and to as addresses, where rows gave them (all empty:
    /// `name` and `other` are read).
    pub from: Address,
    pub to: Address,
    pub require_ack: bool,
    /// A view sets this where it WANTS the form to offer "from now on" (a
    /// remembered choice: always accept this token). Off by default: no
    /// form offers one unasked, and nothing is remembered.
    pub from_now_on: bool,
    /// The members ANOTHER APP'S LINK asked for and the user does not
    /// edit (field names, as [`Draft::set`] takes them): a link that asks
    /// for a payment (`link` of an invoice, a permission request, a
    /// deposit or a withdrawal) answers its draft with these. `form` marks
    /// each such field [`Field::fixed`] and says the request's own words
    /// ([`Form::asks`], [`Form::decline`]): a view shows what is asked and
    /// offers to do it or not, and lets none of it be typed over. `None`:
    /// an ordinary form.
    pub fixed: Option<Vec<String>>,
}

impl Draft {
    pub fn of(kind: &str) -> Draft {
        Draft {
            kind: kind.to_string(),
            ..Draft::default()
        }
    }
    /// The typed member a field is for ([`Field::name`]).
    pub fn get(&self, name: &str) -> &str {
        match name {
            "token" => &self.token_text,
            "account" => &self.account,
            "beneficiary" => &self.beneficiary,
            "amount" => &self.amount,
            "memo" => &self.memo,
            "name" => &self.name,
            "other" => &self.other,
            "type" => &self.type_text,
            "tag" => &self.tag,
            "each" => &self.each,
            "total" => &self.total,
            "days" => &self.days,
            "option" => &self.option,
            "second" => &self.second,
            _ => "",
        }
    }
    /// Whether a link fixed this member ([`Draft::fixed`]).
    pub fn is_fixed(&self, name: &str) -> bool {
        self.fixed
            .as_ref()
            .is_some_and(|fixed| fixed.iter().any(|f| f == name))
    }
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match name {
            "token" => {
                self.token_text = value;
                // What was typed is read again: a number a row gave no longer stands.
                self.token = 0;
            }
            "account" => self.account = value,
            "beneficiary" => self.beneficiary = value,
            "amount" => self.amount = value,
            "memo" => self.memo = value,
            "name" => self.name = value,
            "other" => self.other = value,
            "type" => self.type_text = value,
            "tag" => self.tag = value,
            "each" => self.each = value,
            "total" => self.total = value,
            "days" => self.days = value,
            "option" => self.option = value,
            "second" => self.second = value,
            _ => {}
        }
    }
}

/// The kinds of [`Draft`], each with the fields it asks, in order.
pub mod draft {
    /// account (to), amount, token, memo.
    pub const SEND: &str = "send";
    /// amount, token, memo.
    pub const BURN: &str = "burn";
    /// amount, token, account (the keeper), type, memo.
    pub const DEPOSIT: &str = "deposit";
    /// amount, token, account, beneficiary, type, memo.
    pub const DEPOSIT_FOR: &str = "deposit-for";
    /// amount, token, account (the keeper), type, tag.
    pub const WITHDRAW: &str = "withdraw";
    /// A waiting transfer, by its row: `token`, `account` (the other
    /// party), `tag`. Nothing is asked.
    pub const ACCEPT: &str = "accept";
    pub const DECLINE: &str = "decline";
    pub const CANCEL: &str = "cancel";
    /// EVERY TRANSFER THAT WAITS FOR THE USER AND CAN BE ACCEPTED AS IT
    /// IS, in one transaction: `token` (0: of every token; else of that
    /// token only). Nothing is asked. See `accept_all`.
    pub const ACCEPT_ALL: &str = "accept-all";
    /// token; `option` is the state (`state::*`).
    pub const TOKEN_STATE: &str = "token-state";
    /// token; `option` is `on` or `off`. No transaction.
    pub const WATCH: &str = "watch";
    /// option (decimals), second (the most that may exist).
    pub const CREATE: &str = "create";
    /// amount, token, memo.
    pub const MINT: &str = "mint";
    /// amount, token, account (whose balance) or `from` (an address),
    /// memo, option (`destroy`, the default; or `keep`: into the issuer's
    /// own balance). The issuer's transfer out of any address of its
    /// token.
    pub const TAKE: &str = "take";
    /// token, account (whose balance) or `from` (an address), option
    /// (`on`/`off`). The issuer freezes or unfreezes an address.
    pub const FREEZE: &str = "freeze";
    /// token, option (the flag), second (`on`/`off`).
    pub const FLAG: &str = "flag";
    /// token, second (a file's name). The view reads the file and calls
    /// `set_icon` with the form's `draft.token` and `draft.option` (the
    /// image's type): bytes are not typed.
    pub const ICON: &str = "icon";
    /// token.
    pub const REMOVE_ICON: &str = "remove-icon";
    /// token. The user accepts the token: agrees to its issuer's terms.
    pub const ACCEPT_TOKEN: &str = "accept-token";
    pub const UNNAME_TOKEN: &str = "unname-token";
    /// option (the symbol). A read: the receipt's text is the answer.
    pub const PRICE: &str = "price";
    /// option (the symbol), token. `second` is the most to pay: not a
    /// field (empty: the form says the price, and what is confirmed
    /// becomes it in the form's draft).
    pub const BUY_SYMBOL: &str = "buy-symbol";
    /// token, option (the symbol).
    pub const NAME_TOKEN: &str = "name-token";
    /// A new sub-account: name, token, amount, option (keep: `y`/`n`).
    pub const NEW_ACCOUNT: &str = "new-account";
    /// From the balance into a sub-account, and back: name, token, amount.
    pub const PUT_IN: &str = "put-in";
    pub const TAKE_OUT: &str = "take-out";
    /// Between two of the user's own accounts. As typed: name (from),
    /// other (to), token, amount (an empty name is the balance). From
    /// rows: `from`, `to` and `token` are given and only amount is asked;
    /// either may be the balance, a sub-account, or what a keeper holds
    /// for the user (then it is that keeper's deposit or withdrawal).
    pub const MOVE: &str = "move";
    /// name, token.
    pub const NAME_ACCOUNT: &str = "name-account";
    /// token, type, option (settings, or `none`).
    pub const OFFER: &str = "offer";
    /// account (the app), token, each, total, days. No transaction.
    pub const ALLOW: &str = "allow";
    /// account (the app), token. No transaction.
    pub const REVOKE: &str = "revoke";
    /// account (the app), token, `to` (from the row). No transaction.
    pub const REVOKE_PAYMENT: &str = "revoke-payment";
    /// Between an address the user is a party of and the user's own
    /// balance, from a row of a token's groups ([`Groups`]): `from`, `to`
    /// and `token` are the row's; amount and memo are asked. `option` says
    /// which it is (`between::*`); `second` is what the row held when it
    /// was read (the most a withdrawal may be). The service's one
    /// transfer: what the user may take from `from` is its to say.
    pub const BETWEEN: &str = "between";
    /// The user's own standing order on an address of a row (`from`):
    /// `option` is `on` or `off`. Nothing is asked; it moves nothing.
    pub const ORDER: &str = "order";
}

/// What a [`draft::BETWEEN`] is, as its row said (`Draft::option`).
pub mod between {
    /// Out of what somebody holds for the user, into the user's balance.
    pub const WITHDRAW: &str = "withdraw";
    /// Out of what the user holds for somebody, back into the user's balance.
    pub const TAKE_BACK: &str = "take-back";
    /// From the user's balance into the row's address.
    pub const DEPOSIT: &str = "deposit";
    /// From the user's balance into the fuel the billing service holds
    /// for the account: a deposit whose words are fuel's.
    pub const FUEL: &str = "fuel";
}

/// What a row's [`draft::ACCEPT`] / [`draft::DECLINE`] says of itself
/// (`Draft::option`), where it comes from a row of a token's groups.
pub mod claim {
    /// The token is accepted: the payment is claimed.
    pub const CLAIM: &str = "claim";
    /// The token is NOT accepted: accepting its issuer's terms and the
    /// claim are one transaction.
    pub const TERMS: &str = "terms";
    /// Sent back to its sender.
    pub const SEND_BACK: &str = "send-back";
}

/// A value a field offers to choose among (the tokens the user can spend).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Choice {
    /// What is written into the field.
    pub value: String,
    /// What the choice says: "PSI · 1,204.5000".
    pub label: String,
}

/// One thing a form asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Field {
    /// The typed member of [`Draft`] it goes to ([`Draft::set`]).
    pub name: String,
    pub label: String,
    /// What stands after the figure (the token's name); may be empty.
    pub unit: String,
    /// What it opens with: what the draft holds, else a default.
    pub value: String,
    /// What an empty field shows ("1,250.5000"); may be empty.
    pub placeholder: String,
    /// What is wrong with what it holds; empty: nothing (an empty field
    /// that must be filled has no problem: the form is just not `ready`).
    pub problem: String,
    /// May be left empty.
    pub optional: bool,
    pub choices: Vec<Choice>,
    /// `Some(true)`: what a link asked for ([`Draft::fixed`]). A view
    /// shows the label and the value and does not let it be edited.
    pub fixed: Option<bool>,
}

/// A command as a view lays it out: every view asks the same things in
/// the same words. Asked again whenever the draft changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Form {
    pub kind: String,
    pub title: String,
    pub fields: Vec<Field>,
    /// What it is, in a sentence or two; may be empty.
    pub note: String,
    /// What a person should read before pressing (a keeper's name is
    /// anybody's to choose); may be empty.
    pub caution: String,
    /// Why this cannot be done at all (nobody is signed in, there is no
    /// such token); empty: it can. Shown in place of the fields.
    pub problem: String,
    /// What is said first and confirmed, where a price is only known now
    /// (buying a symbol); empty: nothing to confirm.
    pub confirm: Vec<String>,
    /// The button; while it runs; when it is done; when it failed:
    /// "Send", "Sending", "Sent", "Could not send".
    pub action: String,
    pub doing: String,
    pub done: String,
    pub failed: String,
    /// Every field that must be filled is, and nothing has a problem:
    /// `place(draft)` would be sent.
    pub ready: bool,
    /// The draft the fields are typed into: what was asked, completed (the
    /// token's number, an amount with the token's places).
    pub draft: Draft,
    /// What may be offered beside the button. Empty unless the draft said
    /// `from_now_on`.
    pub offers: Vec<RowAction>,
    /// The accounts written `@name` in `title`, `note`, `caution`,
    /// `problem`, `confirm` and `asks`.
    pub names: Vec<String>,
    /// For a draft a link fixed ([`Draft::fixed`]): what is asked, in a
    /// sentence a view says first ("@storeapp asks you to pay. Nothing is
    /// sent until you press Pay."), and the word of the button that does
    /// NOT do it ("Decline", "Cancel"). `action` is then the word of the
    /// one that does ("Pay 12.5000 PSI"). `None`: an ordinary form.
    pub asks: Option<String>,
    pub decline: Option<String>,
}

/// One thing that can be done to a row: what its button says and the
/// draft that does it. `form` false: the draft is complete, `place(draft)`
/// does it. True: something is asked first, `form(draft)` says what.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RowAction {
    pub label: String,
    /// The one a view puts forward.
    pub primary: bool,
    pub form: bool,
    pub draft: Draft,
}

/// A row as a view shows it: every word is here.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Shown {
    /// "PSI", "savings", "@bob sent you".
    pub what: String,
    /// A second line; may be empty.
    pub detail: String,
    /// The row's figure with its token: "1,204.5000 PSI" (`figure` and the
    /// token's name as one text, for a list of several tokens).
    pub amount: String,
    /// The figure alone: "1,204.5000". On a screen of ONE token a view
    /// shows this and need not repeat the token's name.
    pub figure: String,
    /// A note on how it stands; may be empty.
    pub status: String,
    pub actions: Vec<RowAction>,
    /// The accounts written `@name` in `what`, `detail` and `status`.
    pub names: Vec<String>,
}

/// One of the user's accounts of a token: their balance, a sub-account,
/// or what a keeper (a trustee) holds for them. `accounts` lists them in
/// groups: the user's own first (each balance, then that token's
/// sub-accounts), then keeper by keeper.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AccountRow {
    pub token: TokenInfo,
    /// The token as it is called: "PSI", "Token #3".
    pub token_name: String,
    pub address: Address,
    /// Who keeps it; empty: the user. And the group's heading: "Yours",
    /// "Kept by @exchange". A view writes a heading where it changes.
    pub keeper: String,
    pub group: String,
    /// `/token/<id>/<trustee>/<type>[/<tag>]`: the account's fixed address
    /// within the wallet (the tag is its name where it is one, else hex).
    pub route: String,
    /// The amount as the token writes it, ungrouped ("1204.5000").
    pub amount: String,
    /// The user can send from it now (their balance, and not zero).
    pub spendable: bool,
    pub shown: Shown,
}

// ---------------------------------------------------------------------
// ONE TOKEN'S BALANCES IN THREE GROUPS (gofractally/psibase#2404): what
// is the user's own, what others hold for the user, what the user holds
// for others. Every amount of a token is at one address `{trustee,
// beneficiary, kind, tag}`; a row here is one address the user is a party
// of, under the group that says what it is to them. Both views (the page,
// the terminal) draw these records and compute nothing of them.

/// The three groups, by `Group::id`.
pub mod group {
    /// `{you, you, ..}`: the balance to spend and the user's own sub-accounts.
    pub const YOURS: &str = "yours";
    /// The user is the beneficiary and somebody else the trustee.
    pub const HELD_FOR_YOU: &str = "held-for-you";
    /// The user is the trustee and somebody else the beneficiary.
    pub const HELD_BY_YOU: &str = "held-by-you";
}

/// What a row is (`GroupRow::what`).
pub mod row {
    /// The user's own balance, to spend.
    pub const BALANCE: &str = "balance";
    /// A sub-account of the user's own.
    pub const SUB: &str = "sub";
    /// A payment that waits to be claimed.
    pub const WAITING: &str = "waiting";
    /// What the billing service holds for the account to pay with.
    pub const FUEL: &str = "fuel";
    /// Any other escrow: an app's holding, something held in trust.
    pub const HOLDING: &str = "holding";
}

/// What the network's billing service said of the user's fuel, AS A VIEW
/// WAS TOLD IT by that service's own plugin: the credit it keeps in its
/// own table (which the token service knows nothing of) and what waits in
/// the fuel escrow. A view that was told passes it on; the wallet's
/// plugin words it and asks nobody. (gofractally/psibase#2408.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct FuelSaid {
    /// The token fuel is bought with.
    pub token: u32,
    /// Decimal text, as the token writes amounts.
    pub credit: String,
    pub waiting: String,
}

/// A row's terms or state as a small mark in plain words: "Kept when
/// empty", "Frozen", "Your standing order".
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Mark {
    pub text: String,
    /// `plain`, `frozen` (a warning) or `order` (a standing order).
    pub tone: String,
}

/// One address of a token the user is a party of, as a view shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct GroupRow {
    pub address: Address,
    /// `trustee/beneficiary/kind/tag`: the row's key among a token's rows.
    pub key: String,
    /// `row::*`
    pub what: String,
    /// The OTHER account of the address: its trustee under "held for
    /// you", its beneficiary under "held by you"; empty under "yours".
    pub party: String,
    /// What the address is for: "Fuel", "Welcome · waiting", "Payment ·
    /// waiting", "Holding · type 16", a sub-account's name, "Balance".
    /// For a payment that waits it begins with what its sender wrote (cut
    /// to a few words): text a person wrote, never searched for names.
    pub name: String,
    /// A waiting payment's memo, whole and as written; empty otherwise.
    pub memo: String,
    /// The amount as the token writes it ("122.4500"), and grouped.
    pub amount: String,
    pub figure: String,
    /// What stands where an action would, when the user may not move it,
    /// or beside the actions when something must be said: "only @vserver
    /// moves it", "Frozen by the token's issuer". May be empty.
    pub note: String,
    /// More that is said of the row, a sentence each (fuel: what is
    /// credit and what waits in the escrow). A view shows them under the
    /// row.
    pub detail: Vec<String>,
    /// Its terms and state as marks.
    pub marks: Vec<Mark>,
    /// What its terms let THIS user do, the one a view puts forward first.
    pub actions: Vec<RowAction>,
    /// What else can be done to it, which a view keeps a step away: the
    /// user's own standing order, the issuer's freeze and take.
    pub more: Vec<RowAction>,
    /// The accounts written `@name` in `note` and `detail`.
    pub names: Vec<String>,
}

/// One of the three groups of a token's balances.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Group {
    /// `group::*`
    pub id: String,
    /// "YOURS", "HELD FOR YOU", "HELD BY YOU FOR OTHERS".
    pub heading: String,
    /// "(yours, kept by someone else)"; empty for the user's own.
    pub role: String,
    /// The headings of a row's three columns: "Kept by" or "Belongs to"
    /// (empty for the user's own), "Name", "Amount".
    pub party_heading: String,
    pub name_heading: String,
    pub amount_heading: String,
    /// What the group's rows add up to, grouped: "222.4500". Of the rows
    /// that were read: `total_note` says "and more" where the list goes on.
    pub total: String,
    pub total_note: String,
    /// What a view says in place of an empty table: "Nothing is held for
    /// you". Empty where there are rows, and for the user's own (whose
    /// total always shows).
    pub empty: String,
    pub rows: Vec<GroupRow>,
}

/// One token's balances as every view lays them out.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Groups {
    pub token: TokenInfo,
    /// "PSI", "Token #3"; and the screen's title: "PSI · Token #1".
    pub token_name: String,
    pub title: String,
    /// The user has accepted the token (it has a balance of it, which may
    /// be empty); and, where it has not, that its issuer rejected the
    /// account, so that nothing of it can be claimed.
    pub accepted: bool,
    pub refused: bool,
    /// The user's own balance, to spend: always there, with its marks.
    /// Its figure is the token screen's "to spend"; for a token whose
    /// balances its issuer keeps it is what the issuer's contract
    /// answered ("not answered" where it did not), and `note` says so.
    pub balance: GroupRow,
    /// The user's own: `total` is the balance and the sub-accounts
    /// together; `rows` are the balance and each sub-account, and are
    /// empty where there is no sub-account (the total is the balance).
    pub yours: Group,
    pub held_for_you: Group,
    pub held_by_you: Group,
    /// Of a token not accepted with something waiting: "100.0000 waiting
    /// from @genesis: accept PSI's terms to claim it". Empty otherwise.
    pub to_claim: String,
    /// What is said of the token as a whole before its balances: that it
    /// is cancelled, that it is run by its issuer's contract. A sentence
    /// each; may be empty.
    pub notes: Vec<String>,
    /// Where a list was not read to its end: "There are more than were
    /// read: the totals are of these rows." Empty: all of it is here.
    pub more: String,
    /// The block it was read at (0: the node did not say).
    pub block: u32,
    /// The accounts written `@name` in `to_claim` and `notes`.
    pub names: Vec<String>,
}

/// One of a token's three figures in the list of tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Figure {
    /// `group::*`
    pub id: String,
    /// "Yours", "Held for you", "Held by you".
    pub label: String,
    /// Grouped, the token's places: "222.4500".
    pub figure: String,
    /// It is zero.
    pub zero: bool,
}

/// A token in the list of the user's tokens: the same three figures as
/// its screen's three groups.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenFigures {
    pub token: TokenInfo,
    pub token_name: String,
    /// `/token/<id>`.
    pub route: String,
    /// Yours, held for you, held by you: always the three, in this order.
    pub figures: Vec<Figure>,
    /// Something waits for the user to claim.
    pub waiting: bool,
    /// Of a token not accepted with something waiting: what waits, from
    /// whom, and what claims it ([`Groups::to_claim`]). Empty otherwise.
    pub to_claim: String,
    /// "cancelled, to be removed" for a cancelled token; empty otherwise.
    pub status: String,
    /// The accounts written `@name` in `to_claim`.
    pub names: Vec<String>,
}

/// The head of the wallet's first screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Home {
    /// The signed-in account; empty for nobody.
    pub user: String,
    /// "3 tokens", "1 token", "100 tokens and more".
    pub title: String,
    /// "Nothing is waiting for you", "2 transfers waiting for you".
    pub waiting: String,
    /// The newest transfer that waits for the user: "@bob sent you 5.0000
    /// PSI", its memo (as written), and what to do. All empty for none.
    pub banner: String,
    pub banner_memo: String,
    pub banner_hint: String,
    /// The token the banner is about (its route is `/token/<id>`); 0.
    pub banner_token: u32,
    /// Why nothing is listed, where nothing is; empty otherwise.
    pub empty: String,
    pub liveness: Liveness,
    pub names: Vec<String>,
}

/// A transfer that waits, with its words and what can be done to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WaitingRow {
    pub transfer: PendingTransfer,
    pub shown: Shown,
}

/// One movement as a view shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ActivityRow {
    /// The sentence: "Sent to @bob", "@bob sent this, for you to accept".
    pub title: String,
    /// The accounts written `@name` in `title`.
    pub names: Vec<String>,
    /// As it was written; never searched for names. What whoever made
    /// this movement said.
    pub memo: String,
    /// For a movement that ended a transfer that waited (accepted, sent
    /// back, taken back): what its SENDER said when it was sent, as
    /// written; a view shows it beside `memo`. Empty otherwise.
    pub sent_memo: String,
    /// "5.0000 PSI", grouped, the token's places (the figure and
    /// `token_name` as one text, without the sign).
    pub amount: String,
    /// The figure with its sign and without the token: "−5.0000",
    /// "+5.0000", "5.0000". A list of ONE token's movements shows this
    /// alone; a list of several tokens' shows `token_name` beside it.
    pub figure: String,
    /// What it did to the user's own balance: "+", "−" (a minus sign) or
    /// empty; and the same as a word: `in`, `out`, `none`.
    pub sign: String,
    pub effect: String,
    pub kind: String,
    pub token_id: u32,
    pub token_name: String,
    /// The block's time as the node wrote it (ISO, UTC); and its day
    /// ("2026-12-03") and clock ("10:00:01"), UTC. A view with a time
    /// zone writes its own from `time`.
    pub time: String,
    pub day: String,
    pub clock: String,
    /// The movement itself.
    pub activity: Activity,
}

/// Whether what the wallet shows is being kept current, from what the
/// host gave: the blocks its subscription brought and when.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Liveness {
    /// `live::*`
    pub state: String,
    /// One or two words: "Live", "Connecting", "Reconnecting", "Not live",
    /// "Stalled".
    pub label: String,
    /// What that means, in a sentence.
    pub title: String,
    /// The whole line: "Live · head block 120 · heard 10:00:01 UTC". It
    /// says WHEN and does not count: a view with a clock may add how long
    /// ago that is.
    pub text: String,
    /// The highest block heard of, and the block the tables are as of.
    pub head: u32,
    pub block: u32,
    /// When the node was last heard from: `HH:MM:SS` (UTC) by this
    /// device's clock; empty: never. And how long ago, when this was
    /// answered.
    pub heard: String,
    pub quiet_ms: u64,
    /// Nothing heard for longer than this is `silent`.
    pub stall_ms: u64,
}

pub mod live {
    /// The first answer has not come.
    pub const STARTING: &str = "starting";
    /// Followed by events, and heard from lately.
    pub const LIVE: &str = "live";
    /// The stream is open and nothing came for longer than `stall_ms`:
    /// the chain stopped, or the connection hangs.
    pub const SILENT: &str = "silent";
    /// The stream ended; it is being asked for again.
    pub const ENDED: &str = "ended";
    /// Read once; the node sends no events now.
    pub const SNAPSHOT: &str = "snapshot";
    /// The node refused the wallet's query.
    pub const FAILED: &str = "failed";
    /// How long without news is a stall.
    pub const STALL_MS: u64 = 5_000;
}

/// An amount as it was typed, read.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Typed {
    /// As the token writes it ("0.1000"); for a token whose places are
    /// not known (token 0), plainly ("0.1"). Empty while there is a problem.
    pub amount: String,
    /// The same, grouped: "1,000.5000".
    pub text: String,
    /// In the smallest unit, as digits; empty where the places are not known.
    pub units: String,
    pub zero: bool,
    /// Why it is not an amount; empty: it is one.
    pub problem: String,
}

/// What an address of the wallet's asks for (`link`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Linked {
    /// `link::*`; empty: not a link the wallet reads.
    pub what: String,
    /// The form it opens, filled in with what the address gave and was of
    /// the right form (the rest is dropped and the user fills it in).
    /// For `invoice` a `send` draft; for `permission` an `allow` draft.
    /// A link that ASKS FOR A PAYMENT (`invoice`, `permission`, `deposit`,
    /// `withdraw`) says which members are not the user's to edit
    /// ([`Draft::fixed`]). A page that is not a form (`home`, `receive`,
    /// `request`, `history`, `settings`, `issuer`) has no draft (its kind
    /// is empty); `token` has the token's number in `draft.token`.
    pub draft: Draft,
    /// Why it is not what it claims to be ("It does not say which
    /// token."); empty: it is. With a problem nothing of it is shown.
    pub problem: String,
    /// For `permission`: the account the app says it asked about; empty.
    pub user: String,
    /// Where to go afterwards, if the address named a place the wallet
    /// follows (a page of the paid account's own site); empty: nowhere.
    /// `back_refused`: it named one that is NOT followed. THE ADDRESS IT
    /// NAMED IS NOT IN THIS RECORD: whoever wrote the link chose that
    /// text, and no view shows it.
    pub back: String,
    pub back_refused: bool,
    /// What a view says of where the user is afterwards, for a link that
    /// asks for a payment: "Afterwards you go back to @storeapp." /
    /// "Afterwards you stay in your wallet." / that a return was asked
    /// for and is not followed. It names only the account the link is of.
    pub back_note: String,
    /// For `permission` asked about ANOTHER account than the one signed
    /// in (`user`): the sentence that says so; empty otherwise. Nothing is
    /// allowed from here then: the view offers to switch accounts.
    pub user_note: String,
    /// The accounts written `@name` in `back_note` and `user_note`.
    pub names: Vec<String>,
}

pub mod link {
    /// `/send?to=&token=&amount=&memo=`: each part kept if well formed.
    pub const SEND: &str = "send";
    /// `/invoice?to=&token=&amount=&memo=&return=`: all of the first three.
    pub const INVOICE: &str = "invoice";
    /// `/deposit?custodian=&kind=&token=&amount=&return=`, `/withdraw?`.
    pub const DEPOSIT: &str = "deposit";
    pub const WITHDRAW: &str = "withdraw";
    /// `/permission-request?app=&token=&each=&total=&days=&user=&return=`.
    pub const PERMISSION: &str = "permission";
    /// The wallet's other pages, which open no form: `/` (the first
    /// screen: what the user holds), `/receive` (the account name to give
    /// to whoever pays), `/request` (making a `/send` link: `link_to`),
    /// `/history` (the activity of every token), `/token/<id>` (one token:
    /// `draft.token`), `/settings` (the permissions given to apps),
    /// `/issuer` (the tokens the user owns).
    pub const HOME: &str = "home";
    pub const RECEIVE: &str = "receive";
    pub const REQUEST: &str = "request";
    pub const HISTORY: &str = "history";
    pub const TOKEN: &str = "token";
    pub const SETTINGS: &str = "settings";
    pub const ISSUER: &str = "issuer";
    /// The most days a permission request may name.
    pub const MAX_DAYS: u32 = 366;
    /// From here up a keeper gives the types of its accounts their meaning.
    pub const FIRST_KEEPER_KIND: u8 = 16;
}

interface! {
    /// What the wallet's views (and, where marked, other apps' plugins) ask.
    ///
    /// WHO MAY CALL: every method answers ONE class of caller, by the
    /// broker's stamps on the message (who sent it; which app's view began
    /// the chain of messages), and everybody else is refused
    /// [`NOT_THE_CALLER`] before anything is read:
    /// - the wallet's OWN VIEW (sent by a view of this app, on a chain
    ///   this app's view began): every command, every setting, every read
    ///   of what the account holds, did or decided;
    /// - ANOTHER APP's plugin acting for that app's own page (sent by that
    ///   plugin, on a chain that same app's view began; not a plugin a
    ///   third app's page had called on the way): the methods under "for
    ///   other apps' plugins", `cancel_request` and `card`, each then by
    ///   its own rule (the person's grant, a question put to the person,
    ///   a named app);
    /// - ANYONE: `token`, `token_stats`, `find_token`, `symbol_price`,
    ///   `to_units`, `to_decimal` (what is public).
    /// The list is `callers::CALLERS` of the plugin.
    pub trait Api = "tokens" {
        /// From the broker, once, first: who is signed in, the name this
        /// plugin is deployed under, the network.
        fn login(user: String, service: String, chain: String);

        // ---- reads ----
        /// Who, as of which block, how many of what. Waits for the first
        /// answer from the node.
        fn summary() -> Summary;
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): for the landing
        /// page's plugin acting for the landing page, nobody else.
        fn card() -> psibase_client_plugin::card::Card;
        /// The user's balances by token number, each with its token's details.
        fn balances(page: Page) -> Connection<BalanceLine>;
        /// Transfers that wait, either way.
        fn waiting(page: Page) -> Connection<PendingTransfer>;
        fn held_for_me(page: Page) -> Connection<Held>;
        fn token(id: u32) -> Option<TokenInfo>;
        /// A token's PUBLIC TOTALS, read now (they change with every
        /// transfer, and no event says each change): how much it is
        /// used. Nothing for a token that is not there.
        fn token_stats(id: u32) -> Option<TokenStats>;
        /// By what a person types: "3", "#3" or "psi".
        fn find_token(name: String) -> Option<TokenInfo>;
        /// A COMPILED QUERY of the token service (pql: the body a client
        /// would post to the service's `/pql`), answered with the bytes
        /// the service answers it with. From the plugin's own memory, with
        /// nothing asked of the node, when everything the query selects is
        /// held there (the account's rows and the details of tokens the
        /// plugin has read, kept current by the service's events); if
        /// anything it selects is not, the WHOLE query is sent to the
        /// service, and what it showed to be missing is read into the
        /// plugin's memory. For the wallet's own views.
        fn pql(query: Vec<u8>) -> Vec<u8>;
        /// The tokens the user issues: those it created (a token's issuer
        /// never changes), by number.
        fn issued_tokens(page: Page) -> Connection<TokenInfo>;
        /// Where the user stands with a token: accepted or not, and what
        /// its issuer recorded for them. For the wallet's own views. (It
        /// was `acceptance`, which is now the one fact other apps' plugins
        /// are told, below.)
        fn acceptance_state(token: u32) -> Acceptance;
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

        // ---- display-ready: the same words in every view ----
        /// The head of the first screen: how many tokens, what waits, the
        /// newest transfer to decide, and the liveness line.
        fn home() -> Home;
        /// The user's accounts, in groups: their own first (each listed
        /// balance, then that token's sub-accounts), then what each keeper
        /// holds for them. `token` 0: of every token. Listed are the
        /// tokens the user has some of or chose to accept, and any other
        /// of which something waits or is held for them. Of what the
        /// plugin holds (the first page of each of the user's lists): a
        /// last page with more to follow at the node says so
        /// (`has_next_page` with nothing after it is read with `balances`
        /// and `held_for_me`).
        fn accounts(token: u32, page: Page) -> Connection<AccountRow>;
        /// ONE TOKEN'S BALANCES IN THREE GROUPS: the user's own, what
        /// others hold for the user, what the user holds for others; each
        /// row with its name, its figure and what its terms let this user
        /// do. Read from the node at a block (both of the service's lists
        /// within the token, the user's standing with it, what the
        /// senders of its waiting payments wrote), up to `rows` rows of
        /// each list (0: a hundred; at most a thousand); where a list
        /// goes on, `Groups::more` says so and a view asks again with
        /// more. `fuel`: what the billing service's plugin told the view,
        /// if it did. It is not kept current by events: a view asks again
        /// when `balance_changed` or `escrow_changed` names the token,
        /// and after its own commands.
        fn groups(token: u32, fuel: Option<FuelSaid>, rows: u32) -> Groups;
        /// The user's tokens, each with the three figures of its groups:
        /// from what the plugin holds (the first page of each of the
        /// user's lists, kept current by events). Listed are the tokens
        /// `accounts` lists.
        fn figures(fuel: Option<FuelSaid>, page: Page) -> Connection<TokenFigures>;
        /// The transfers that wait, either way, each with its words and
        /// what can be done (`waiting` with `shown`). `from_now_on`: the
        /// rows may offer "Always accept <token>".
        fn waiting_rows(page: Page, from_now_on: bool) -> Connection<WaitingRow>;
        /// The user's movements as sentences, newest first (`first` +
        /// `after`): of every token (`token` 0) or one; of everything or
        /// of one account (`address`; of one token it is read from the
        /// service's index of addresses, a full page of that account's
        /// own movements; of every token at once, or from a service
        /// without that index, these are the rows of a page of the whole
        /// history that touch it, so a page may be short or empty with
        /// more to follow);
        /// `fuel_use`: with what the user's own fuel was used for, which
        /// is left out otherwise.
        fn activity(token: u32, address: Option<Address>, fuel_use: bool, page: Page) -> Connection<ActivityRow>;
        // ---- reads the wallet's own pages make (its own view only) ----
        /// A token's WHOLE history, newest first, for its issuer where the
        /// token lets its issuer see all; the service refuses anyone else.
        fn token_history(token: u32, page: Page) -> Connection<Activity>;
        /// The movements in and out of ONE address of a token, for one of
        /// its two accounts.
        fn address_history(token: u32, address: Address, page: Page) -> Connection<Activity>;
        /// What is at an address now: for its two accounts, and the issuer
        /// of a token that lets its issuer see all (or whose balances its
        /// issuer keeps: the issuer's contract answers).
        fn address_at(token: u32, address: Address) -> AddressState;
        /// A page of the accounts that accepted a token, with what each
        /// holds, for its issuer where the token lets its issuer see all.
        /// `after`: the `next` of the page before; empty for the first.
        fn holders(token: u32, first: u32, after: String) -> HolderPage;
        /// What a token's issuer recorded for an account in advance:
        /// `standing::*`. Public.
        fn holder(token: u32, account: String) -> String;
        /// What a command asks, and what is wrong with the draft as it is.
        fn form(draft: Draft) -> Form;
        /// Does it. Refused with the form's problem where it has one.
        fn place(draft: Draft) -> Receipt;
        /// An amount as typed: ".1" and "0.1" are the same, a comma only
        /// groups thousands. `token` 0: the places are not known.
        fn amount_typed(text: String, token: u32) -> Typed;
        /// Reads an address of the wallet's: `route` its path ("/send"),
        /// `query` what follows the `?`, `root` the network's host with
        /// its port as the view knows it (empty: no return is followed).
        fn link(route: String, query: String, root: String) -> Linked;
        /// The address for a draft, path and query, for a view to put its
        /// own origin before: a request for payment (`send`:
        /// "/send?to=..."), or a keeper's page (`deposit`, `withdraw`).
        fn link_to(draft: Draft) -> String;
        /// `back` with what the user did written into it (`status=paid`):
        /// what a view navigates to. `back` is one `link` answered.
        fn link_back(back: String, status: String) -> String;
        /// Whether the wallet is being kept current, in words.
        fn liveness() -> Liveness;

        // ---- commands: one transaction each ----
        fn send(token: u32, to: String, amount: String, memo: String, require_ack: bool) -> Receipt;
        /// Each of these three is a transfer of its own, out of the
        /// waiting transfer's temporary escrow, with the `memo` of whoever
        /// makes it (empty for nothing): it is kept in both accounts'
        /// history beside what the sender said.
        /// (Where the user has not accepted the token itself, `accept_token`
        /// goes first in the same transaction: the first payment of a
        /// token is accepted with the token, or not at all.)
        fn accept(token: u32, creditor: String, tag: String, memo: String) -> Receipt;
        fn decline(token: u32, creditor: String, tag: String, memo: String) -> Receipt;
        fn cancel(token: u32, debitor: String, tag: String, memo: String) -> Receipt;
        /// ACCEPTS THE TRANSFERS THAT WAIT FOR THE USER, IN ONE TRANSACTION:
        /// one transfer out of each waiting transfer's escrow into the
        /// user's balance, all applied or none. `token`: 0 for every
        /// token, else that token's only. Taken are the rows the plugin
        /// HOLDS (nothing is asked of the node), in the order `waiting`
        /// lists them, that are sent to the user, are not frozen and are of
        /// a token the user has accepted (the first payment of a token is
        /// accepted by itself, with the token's terms), at most
        /// [`ACCEPT_ALL_MOST`]: the rest stay listed. Refused where none
        /// is. Each taken row is `settling` until the events take it away.
        fn accept_all(token: u32) -> Receipt;
        /// THE APPROVAL of `accept_all(token)`: the form of the draft
        /// `accept-all`, whose title names how many transfers and the
        /// total of each token ("Accept 5 transfers: 12.5000 PSI, 3 FOO").
        /// A view shows it before it gives `accept_all`.
        fn accept_all_form(token: u32) -> Form;
        fn withdraw(token: u32, custodian: String, kind: u8, tag: String, amount: String) -> Receipt;
        fn deposit(token: u32, custodian: String, kind: u8, amount: String, memo: String) -> Receipt;
        /// A deposit that `beneficiary`, not the user, will own.
        fn deposit_for(token: u32, custodian: String, beneficiary: String, kind: u8, amount: String, memo: String) -> Receipt;
        fn burn(token: u32, amount: String, memo: String) -> Receipt;
        /// `state::*`
        fn set_token_state(token: u32, state: String) -> Receipt;
        /// Accepting a token: the user agrees to its issuer's terms and
        /// holds a balance of it from then on. Once; not undone.
        fn accept_token(token: u32) -> Receipt;

        // ---- the issuer's ----
        /// A new token with `precision` decimal places, of which at most
        /// `max_issued` will ever exist. The user is its issuer, for good.
        fn create(precision: u8, max_issued: String) -> Receipt;
        /// `create`, saying whether the issuer may read every balance and
        /// transfer of the token: given here or never, and never taken off.
        fn create_with(precision: u8, max_issued: String, issuer_sees_all: bool) -> Receipt;
        /// A NEW TOKEN WITH ITS NAME: `name` is what the user, its issuer,
        /// calls it (1 to 6 letters and digits, a letter first; written
        /// in capitals, and unlike the name of every other token the
        /// user issues). The token is then called `<user>.<name>`
        /// wherever no symbol of this chain is on it. Given here it is
        /// there from the start; it is never changed. `may_proxy` as
        /// `create_proxied` (0: the token is never run by its issuer's
        /// contract).
        fn create_named(name: String, precision: u8, max_issued: String, issuer_sees_all: bool, may_proxy: u8) -> Receipt;
        /// The user, a token's issuer, names a token it created without
        /// one: once, never changed (`create_named` for what a name is).
        fn set_issuer_name(token: u32, name: String) -> Receipt;
        /// `create`, for a token its issuer's own service may come to
        /// run: `may_proxy` (`proxy::*` bits, not 0) are the groups of
        /// its actions the issuer may route there, given here or never.
        /// Such a token always lets its issuer see all and keeps the
        /// issuer's rights to take, to freeze and to cancel.
        fn create_proxied(precision: u8, max_issued: String, may_proxy: u8) -> Receipt;
        /// The issuer records for `account`, in advance of its accepting
        /// the token: `standing::*` (none takes the record away).
        fn set_holder(token: u32, account: String, standing: String) -> Receipt;
        fn mint(token: u32, amount: String, memo: String) -> Receipt;
        /// The issuer's right to transfer from any address of its token
        /// (what was "recall"): `amount` out of `from`, to the token's
        /// retired address (`destroy`) or to the issuer's own balance.
        fn take(token: u32, from: Address, amount: String, memo: String, destroy: bool) -> Receipt;
        /// The issuer freezes or unfreezes an address of its token.
        fn freeze(token: u32, address: Address, frozen: bool) -> Receipt;
        /// ISSUER OVERRIDES. Which groups of the token's actions ask the
        /// issuer's service first from now on (`proxy::*` bits, within
        /// what the token may proxy).
        fn set_proxies(token: u32, proxies: u8) -> Receipt;
        /// The issuer gives up, for good, the right to route these groups.
        fn give_up_proxy(token: u32, groups: u8) -> Receipt;
        /// CANCELS THE ISSUANCE, for good: nothing of the token moves
        /// again and holders lose what they held; what is stored of it
        /// is removed by the issuer at once, by anyone after `days` (0
        /// to 30).
        fn cancel_token(token: u32, days: u8) -> Receipt;
        /// REMOVES WHAT IS STORED OF A CANCELLED TOKEN: the rows at
        /// `rows`, what the issuer recorded for `holders`, and with
        /// `record` the token itself (once no funds of it are left); at
        /// most 32 things. For its issuer, and for anyone once the
        /// deadline has passed. The storage freed is refunded to whoever
        /// pays for the transaction.
        fn sweep(token: u32, rows: Vec<Address>, holders: Vec<String>, record: bool) -> Receipt;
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
        /// their own (tokens's `setOffer`; `terms` none: no offer).
        fn set_offer(token: u32, kind: u8, terms: Option<u8>) -> Receipt;
        /// THE ONE RULE, for the wallet's own view: moves `amount` of
        /// `token` from one address to another, as the signed-in user,
        /// with `memo`. What the user may take from `from` and what
        /// happens at `to` are the service's to say: a withdrawal from
        /// what somebody holds for the user, a deposit into what the user
        /// holds for somebody, a release of it.
        fn transfer(token: u32, from: Address, to: Address, amount: String, memo: String) -> Receipt;
        /// Places (`on`) or withdraws the user's own standing order on an
        /// address the user is the trustee or the beneficiary of
        /// (tokens's `setOrder`): while it is placed, every transfer out
        /// of that address emits an event that can be proven to another
        /// chain. It moves nothing.
        fn set_order(token: u32, address: Address, on: bool) -> Receipt;
        /// Sets an escrow up before it is funded: the user, as its
        /// trustee, opens `{user, beneficiary, kind, tag}`, empty, on
        /// these terms and with the user's standing order (`order` false:
        /// the order is withdrawn again in the same transaction, which
        /// needs `kept_at_zero`, since an empty row with neither is not
        /// stored). Only a trustee opens an escrow in its own name.
        fn set_up_escrow(token: u32, beneficiary: String, kind: u8, tag: String, terms: EscrowTerms, order: bool) -> Receipt;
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
        /// The standing permissions given on payment requests: each for
        /// one app, one token and ONE DESTINATION (`to`). And taking one
        /// back. For the wallet's own view.
        fn payment_permissions(page: Page) -> Connection<StandingPermission>;
        fn revoke_payment(app: String, token: u32, to: Address);
        /// What other apps asked that waits for the user (and decisions
        /// the asking app has not heard yet). For the wallet's own view.
        fn decisions(page: Page) -> Connection<Asking>;
        /// One request by its id, for the wallet's OWN view (the stamped
        /// sender a view and the stamped origin this app) and nobody
        /// else: everybody else is refused in the same words whatever the
        /// id. An id nothing can be decided or shown under here (never
        /// asked, used, expired, withdrawn, another account's): the ONE
        /// failure [`NO_REQUEST`].
        fn request(id: String) -> Requested;
        /// The user's decision of a request, given in the wallet's own
        /// view and nowhere else. A payment is approved or declined AS
        /// ASKED: the approval covers exactly the recorded request, once,
        /// and is used up when the asker asks again. Answers where to go
        /// back. Callers and ids as `request`; a request decided already
        /// is the failure `decided`.
        fn decide(id: String, allow: bool) -> Back;
        /// Approves, and lets the asker do the like in future without
        /// asking, within limits that are the USER's, whatever the app
        /// asked (what it named is a proposal the view shows; the user may
        /// give less or more, within the wallet's own limits for any
        /// permission). For a request for a standing permission
        /// (`request_permission`): the permission is given to the asking
        /// app for that token. For a PAYMENT: this payment is approved as
        /// asked, and a permission is given to the asking app for that
        /// token TO THAT DESTINATION.
        fn decide_standing(id: String, each: String, total: String, days: u32) -> Back;
        /// For the app that asked: withdraws its own request that still
        /// waits. Its state is `overtaken`; it can no longer be allowed.
        /// Anybody else is refused (`not-the-asker`).
        fn cancel_request(id: String);
        /// The apps the user decided about reading their balances, and
        /// forgetting one (it is asked about again).
        fn readers(page: Page) -> Connection<BalanceReader>;
        fn forget_reader(app: String);

        // ---- for other apps' plugins (the sender is not this app) ----
        //
        // THE READ GRANT (`../../APP-READ-GRANT.md`): the user lets an app
        // read, on this device, their balances and which tokens they have
        // accepted or rejected. One grant for a user and an app, asked
        // for with `request_read`, decided once in the wallet's own view,
        // kept on this device, taken back in the wallet. The four reads
        // below answer only under it; without it each fails with the kind
        // `read::NOT_GRANTED` ("not-granted"), whether the user was never
        // asked or said no, and nobody is asked.

        /// Asks the user to let the calling app read their balances and
        /// which tokens they have accepted or rejected. `read::GRANTED`
        /// or `read::REFUSED` once the user has decided (and from then
        /// on, without asking again, until the wallet forgets the
        /// answer). Until then: the failure `needs-user`; the wallet's
        /// own view is brought forward with the question, and the call is
        /// delivered again when it is answered. Only the app the user is
        /// in asks.
        fn request_read() -> String;
        /// Whether the user has accepted `token`: `accepted::NONE`,
        /// `ACCEPTED` or `REJECTED` ("none", "accepted", "rejected"). Read
        /// as the account reads its own state (its own balance's row).
        /// What the token's issuer recorded for the user is not said.
        /// Under the grant, since token numbers can be tried one by one.
        fn acceptance(token: u32) -> String;
        /// The tokens the user has accepted, by number, each `ACCEPTED`
        /// or `REJECTED`: from the wallet's tables, so as far as the
        /// user's first hundred lines go (`summary().more_balances`).
        fn acceptances(page: Page) -> Connection<AcceptanceOf>;
        /// The user's OWN balances (what each can spend), by token
        /// number; what others hold for the user is not in them (each
        /// trustee knows its own). Under the read grant.
        fn balances_of_user(page: Page) -> Connection<UserBalance>;
        /// The tokens the user CREATED (its issuer is the user, for
        /// good), with what each is called: for a page that offers a
        /// choice among them instead of a number to type. Under the read
        /// grant. (That an account created a token is public on the
        /// chain; which account a page is looking at is what the grant
        /// is for.)
        fn issued_by_user(page: Page) -> Connection<TokenInfo>;
        /// One of the user's balances, by its token, under the read
        /// grant. `units` is the amount in the smallest unit,
        /// `text` the same with the token's precision.
        fn balance_of_user(token: u32) -> OneBalance;
        /// WHERE `token` CAN BE PAID FROM, under the read grant: the
        /// user's own balance first (also when it is 0), then their
        /// sub-accounts of it, then what others hold for them of it that
        /// THEY may take out (not frozen, not empty) and the calling app
        /// may ask about: what the calling app itself holds for them, and
        /// what an account holds for them outside an app's escrow. What
        /// ANOTHER app holds for them is not listed (`request_payment`
        /// refuses it to this app). From the wallet's
        /// tables, so as far as the user's first hundred lines go
        /// (`summary().more_balances`). What an app then asks for with
        /// `request_payment` is still the user's to decide.
        fn sources_of_user(token: u32) -> Vec<Source>;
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
        /// The limits named here are a PROPOSAL: the user sets the limits
        /// of what is given, less or more (read them with `my_permission`).
        fn request_permission(token: u32, each: String, total: String, days: u32) -> bool;
        /// The calling app asks the wallet to move `amount` of `token` from
        /// `from` (the user's: an address whose beneficiary is the user;
        /// all empty: the user's own balance) to `to`, with `memo`, AS PART
        /// OF THE TRANSACTION `tx` the caller opened; and, with `standing`,
        /// whether it may do the like in future without asking (the scope
        /// is the caller, this token and this destination; the limits it
        /// names are a proposal, the user sets them).
        ///
        /// Who asks is the broker's word (the plugin that sent this and the
        /// app whose view started it), never an argument. The wallet adds
        /// ITS OWN action to `tx` and answers true when a standing
        /// permission covers it or the user approved exactly this request;
        /// false when the user declined it (for this request only: do not
        /// ask again unasked). Otherwise the request is recorded, the
        /// wallet's own view is asked for, and the answer is the failure
        /// `needs-user` with the request's id: ask again, the same, when
        /// the user is back. Nothing is submitted here.
        ///
        /// `back`: where the user returns after deciding, for a host that
        /// does not return by itself: a PATH on the asking app's own origin
        /// (it begins with `/`); empty where there is no address. The view
        /// that started the request knows which; a plugin passes it on.
        fn request_payment(tx: u64, token: u32, amount: String, from: Address, to: Address, memo: String, standing: Option<Limits>, back: String) -> bool;
        fn to_units(token: u32, amount: String) -> u64;
        fn to_decimal(token: u32, units: u64) -> String;
        /// THE WALLET IS ASKED to add the user's `tokens.accept(token)` to
        /// the transaction `tx` the caller opened: what lets an arrived
        /// token into the balance of an account that never held it. It
        /// makes the user a holder of that token, so THE USER DECIDES,
        /// once per token (the acceptance itself is what is kept, on
        /// chain).
        ///
        /// `accepting::HELD`: the user holds the token already; nothing is
        /// added. `ADDED`: the user approved exactly this request, and the
        /// wallet added its own action to `tx` (the caller submits it).
        /// `DECLINED`: the user declined, for this request only. A token the
        /// user REJECTED is refused in words: it is the user's to undo in
        /// the wallet, not an app's to ask about again. Otherwise the
        /// request is recorded and the answer is the failure `needs-user`
        /// with its id, as `request_payment`'s. `back`: as there.
        fn accept_into(tx: u64, token: u32, back: String) -> String;
        /// For the network's resource app (`vserver`) only: adds, to the
        /// transaction `tx`, a deposit of the user's into their FUEL (what
        /// the resource service holds for them, under its own kind): at most
        /// `at_most_units`, and no more than the user has, so that a
        /// refill the user cannot afford in full never fails the
        /// transaction it travels with. Answers how much was added, in
        /// the smallest unit, as digits; "0": nothing was added. Nobody is
        /// asked: the user's auto-fill setting on the device is their word,
        /// and the resource app's plugin acts on it.
        fn refuel(tx: u64, token: u32, at_most_units: String, memo: String) -> String;
        /// For the network's resource app (`vserver`) only: THE FIRST FUEL
        /// the signed-in account was given, in `token`'s smallest unit,
        /// as digits: the oldest movement into what the resource service
        /// holds for it, which is what the account was created with (an
        /// invite's fuel, a sign-up's standard buffer). Read from the
        /// stored history of that one address. Empty: none is kept.
        ///
        /// The address is the resource app's own (it is its trustee), so
        /// its plugin is answered whichever page began the chain of calls
        /// (the landing page's card, its own page), with no grant: the
        /// read is made with the calling app as the trustee.
        fn first_fuel(token: u32) -> String;
        /// WHAT THE ASKING APP ITSELF HOLDS for the signed-in account in
        /// one token: the addresses whose trustee is the app whose plugin
        /// asks and whose beneficiary is the signed-in account (a deposit
        /// with an exchange, a bridge's holding, an escrow the app keeps),
        /// each with its kind, its tag and its amount, in the order kind,
        /// tag. A transfer that still waits is not among them.
        ///
        /// For another app's plugin, WITH NO GRANT AND NO QUESTION, and
        /// whichever page began the chain of calls: the rows are the
        /// asking app's own, which its own service holds already. WHOSE
        /// rows is not an argument: it is the sender the broker stamps on
        /// the call, and the node is asked for that trustee's rows alone.
        /// So there is no way to ask this about another app's holdings,
        /// or about the person's own balance: those are read under the
        /// person's grant (`request_read`, `balances_of_user`,
        /// `sources_of_user`).
        ///
        /// Read at the node a page at a time, forward only: `page.first`
        /// rows after `page.after` (the `end_cursor` of the page before;
        /// none: from the start). One token a call: there is no token 0,
        /// and nothing is answered for it. Fails `not-signed-in` with
        /// nobody signed in.
        fn held_by_app(token: u32, page: Page) -> Connection<Held>;
    }
}

pub mod events {
    use super::*;
    interface! {
        /// What the plugin tells its views. A view applies an event to the
        /// page it shows, or asks for that page again.
        pub trait Api = "tokens.events" {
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
            /// The tokens the user issues changed (the user created one),
            /// or one's details did.
            fn issued_changed();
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
            /// The liveness changed its state (news stopped, came back, the
            /// stream ended): the new line. Not sent for every block.
            fn liveness_changed(liveness: Liveness);
        }
    }
}
