//! The interface of the token wallet's client plugin (`tokens`'s
//! `/client/client-plugin.wasm`): everything a view can ask of it and everything it
//! tells a view. A view links this crate and nothing else of the plugin.
//!
//! - Amounts are decimal text with the token's places ("12.5000"): a view
//!   never does arithmetic on precision.
//! - Accounts are text (their names). A tag is its number, a `u64`, 0
//!   for none: it is text only where it is shown to a person or typed by
//!   one ([`tag_text`], [`tag_of_text`]). It is shown as a NAME only at
//!   the user's own sub-accounts, which the wallet makes under names;
//!   every other tag (an app's market, a ticket, a waiting transfer) is
//!   shown as its decimal number.
//! - **Every list is a connection**: a [`Page`] in (`first` + `after`, or
//!   `last` + `before`), a [`Connection`] out. No method returns "all".
//! - A command replies when its transaction was applied, or with the
//!   failure; the [`Request`] row in between says where it is.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// What a live query selects from: the schema the plugin publishes.
pub mod live_schema;

/// ONE ADDRESS THE ASKING APP HOLDS FOR THE SIGNED-IN PERSON (a live
/// query's `heldBy`): a row of the token whose trustee is the app that
/// asks and whose beneficiary is the person.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct HeldByRow {
    /// The token's number.
    pub token_id: u32,
    /// The address's kind: the app's own number for this holding (16 and up).
    pub kind: u8,
    /// The address's tag; 0 for none.
    pub tag: u64,
    /// What is held there, as the token writes amounts. "0" (with the
    /// token's places) for a row that is kept while it holds nothing.
    pub amount: String,
    /// The row's terms, as the service's bits (who may withdraw, who may
    /// deposit, kept at zero, all or nothing).
    pub terms: u8,
    /// The token's issuer has frozen the row.
    pub frozen: bool,
    /// The number (the service's `Seq`) of the last transfer that changed
    /// the row, as far as this plugin was told since it started; null: no
    /// transfer has changed it since then (the row is as it was read).
    pub changed: Option<u64>,
}

/// What the asking app holds for the signed-in person in the tokens it
/// named (a live query's `heldBy`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct HeldBy {
    /// The rows, in the order of the tokens asked, each token's by kind
    /// and tag: every row that EXISTS, one that holds nothing included
    /// (it is kept at zero); a row that was removed is not among them.
    pub rows: Vec<HeldByRow>,
    /// A token asked for has more rows than were read (100 of each).
    pub more: bool,
}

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

/// What `summary()` answers: who the plugin serves, how current its tables
/// are, and how many rows of each kind it holds. The counts are of the
/// rows the plugin holds (the first page of each of the user's lists, at
/// most a hundred rows each), not of everything on the chain: the three
/// `more_*` members say where a list goes on.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Summary {
    /// The signed-in account; empty for nobody (only what is public is shown).
    pub user: String,
    /// The block the tables are current as of; 0 before the first answer.
    pub block: u32,
    /// Whether what the plugin holds is current: one of `sync::*`
    /// ("starting", "live", "answered", "stale", "failed").
    pub status: String,
    /// Why the tables are not live, in the node's or the host's words:
    /// set when `status` is `stale`, `answered` or `failed`; empty while
    /// it is `live`.
    pub reason: String,
    /// How many tokens the user has a line for.
    pub balances: u32,
    /// How many transfers wait for the user to accept (the user is their
    /// receiver).
    pub waiting_for_me: u32,
    /// How many transfers the user sent that wait for their receiver.
    pub waiting_from_me: u32,
    /// How many rows the plugin holds of what is held for the user, other
    /// than waiting transfers: escrows whose beneficiary is the user. The
    /// user's own sub-accounts (the user is trustee and beneficiary) are
    /// counted too.
    pub held_for_me: u32,
    /// Commands that are not finished: asked and neither applied nor failed.
    pub open_requests: u32,
    /// The counts above are of what the plugin holds, which for a long
    /// list is its first page: where one of these is set there are more,
    /// and a view says "100+" (never a total it does not have). This one
    /// is for `balances`.
    pub more_balances: bool,
    /// The same for the transfers that wait (`waiting_for_me`,
    /// `waiting_from_me`).
    pub more_waiting: bool,
    /// The same for `held_for_me`.
    pub more_held: bool,
}

/// A token's public details: what it is called, how amounts of it are
/// written, how much of it exists, and which rights its issuer still has
/// over it. Amounts in it are decimal text with `precision` places.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct TokenInfo {
    /// The token's number: given by the service when the token is created,
    /// never changed and never used again. 0 is no token.
    pub id: u32,
    /// How many decimal places an amount of the token has (0 to 8). The
    /// smallest unit is 10^-precision.
    pub precision: u8,
    /// The name its issuer gave it ("usd-savings"); empty for none.
    pub name: String,
    /// WHAT THE TOKEN IS CALLED, and what a person types for it: its
    /// name alone where that is its issuer's account name ("psi": the
    /// token `psi` of the account `psi`); else `issuer.name`
    /// ("mybank.usd-savings"); and "alice.#7" while its issuer has not
    /// named it. A view shows this and decides nothing.
    ///
    /// THE ISSUER IN IT IS THE ACCOUNT'S SPELLING wherever the plugin
    /// answers or tells a token (an issuer whose name is hashed is asked
    /// of the host). In a ROW of the plugin's tables it is the text of
    /// the issuer's NUMBER (`#...` for a hashed issuer): nothing stored
    /// holds a spelling.
    pub label: String,
    /// The issuer gave up its right to transfer from any address.
    pub unrecallable: bool,
    /// How much was ever issued (minted), as decimal text. What exists
    /// now is `issued` less `retired`.
    pub issued: String,
    /// What was destroyed: the amount at the token's retired address.
    pub retired: String,
    /// The most that may ever be issued, as decimal text: set when the
    /// token is created.
    pub max_issued: String,
    /// THE TOKEN'S ICON: the handle of its image in the content store
    /// (the Files app), the 36 bytes of its content id; empty for no
    /// icon. Bytes, not text: a page asks its own host for the image, at
    /// `/proxy/ipfs/ipfs/<the content id's text>`; outside a page it is
    /// at `https://ipfs.<network>/ipfs/<that text>` (the text: `b`, then
    /// the bytes in base32, lower case; `psibase::package_handle_text`).
    pub icon: Vec<u8>,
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
    /// set-up, 8 balances; `proxy::*`): the groups of the token's actions
    /// routed to its issuer's service now.
    pub proxies: u8,
    /// The groups the issuer may still come to route (the same bits):
    /// fixed when the token is created, and only ever made smaller.
    /// Not 0: this token is run by its issuer's contract; the network
    /// guarantees only its interface ([`RUN_BY_ISSUER`]).
    pub may_proxy: u8,
    /// 0, or the issuance is cancelled and this is the time (seconds
    /// since 1970) from which anyone may remove what is left of it.
    pub cancelled: u32,
    /// THE TOKEN KEEPS A RECORD OF EVERY TRANSFER OF IT FOR ITS ISSUER
    /// (the service's setting 8). Only a token whose issuer sees all can;
    /// its issuer turns it on and off ([`Wallet::set_history`]), and a
    /// token created here to let its issuer see all is created keeping
    /// it. While it is off there is no list for `token_history` to read:
    /// transfers made meanwhile are never in it.
    pub keeps_history: bool,
}

/// What a token's issuer is answered by `token_history`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenHistory {
    /// Whether the token keeps a record of its transfers for its issuer.
    /// False: it keeps none (yet), `rows` is empty, and that is a state
    /// of the token a view says in a sentence, not a failure: the issuer
    /// turns the record on with `set_history`.
    pub kept: bool,
    /// The page of the record, newest first; empty where none is kept.
    pub rows: Connection<Activity>,
}

/// A token's public totals (gofractally/psibase#2470). Counts as
/// digits; amounts as decimals with the token's places.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct TokenStats {
    /// How many movements there were after which the tokens were another
    /// account's: a count, as digits.
    pub transfers: String,
    /// How much those movements moved in all: a decimal amount.
    pub volume: String,
    /// How many movements there were after which the same account's
    /// tokens were in another's keeping (into an app's, or out of it): a
    /// count, as digits.
    pub custody_moves: String,
    /// How much those movements moved in all: a decimal amount.
    pub custody_volume: String,
    /// The accounts whose own balance of the token is not zero.
    pub holders: u32,
    /// What has been issued, as a decimal amount.
    pub issued: String,
    /// What has been retired (destroyed), as a decimal amount.
    pub retired: String,
    /// The day these are the totals of: days since 1 January 1970.
    pub day: u32,
}

/// What the user does with deposits of a token to their balance: the
/// arrival setting of the user's own balance (the service's `setState`).
/// It says what happens to what OTHER accounts send; it needs the user to
/// have accepted the token first.
pub mod state {
    /// A payment from somebody else waits, held under its sender, until
    /// the user accepts or declines it. The default.
    pub const ASK: &str = "ask";
    /// A payment from somebody else goes straight into the balance.
    pub const ACCEPT: &str = "accept";
    /// A payment from somebody else is refused: nobody can send the user
    /// this token.
    pub const REJECT: &str = "reject";
}

/// One token as the user holds it: the line of `balances` and the body of
/// the event `balance_changed`. A line exists for every token something of
/// the user's mentions, also where the user has not accepted the token
/// (`accepted` false: something only waits or is held for them).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct BalanceLine {
    /// The token's details as the plugin holds them now.
    pub token: TokenInfo,
    /// What the user can spend: the amount of their own balance, as
    /// decimal text with the token's places.
    pub amount: String,
    /// The total, as decimal text, of the rows of this token whose
    /// beneficiary is the user and whose terms let the beneficiary
    /// withdraw, the own balance excepted. So it includes transfers that
    /// wait for the user and the user's own sub-accounts, and leaves out
    /// what the user cannot take out (prepaid fuel). Of the rows the
    /// plugin holds.
    pub held_for_me: String,
    /// The total, as decimal text, of the rows of this token whose
    /// trustee is the user, the own balance excepted: transfers the user
    /// sent that wait, escrows the user keeps for others, and the user's
    /// own sub-accounts (which are therefore in both totals). Of the rows
    /// the plugin holds.
    pub held_for_others: String,
    /// What happens to what others send to this balance: one of
    /// `state::*` ("ask", "accept", "reject").
    pub state: String,
    /// The token's issuer has frozen the user's balance: nothing arrives
    /// and nothing leaves until it is unfrozen.
    pub frozen: bool,
    /// The user has accepted the token: this is a balance, and not only
    /// a line for something that waits or is held for them.
    pub accepted: bool,
}

/// A transfer that waits to be accepted. On the chain it is the amount at
/// the temporary escrow `{creditor, debitor, kind 1, tag}`: its sender
/// holds it for its receiver until the receiver accepts it or sends it
/// back, or the sender takes it back. Each of the three takes all of it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct PendingTransfer {
    /// The token's number.
    pub token_id: u32,
    /// The token's label ("psi", "alice.gold", "alice.#7"; "Token #7"
    /// for a token the plugin has no record of).
    pub token: String,
    /// Who sent it.
    pub creditor: String,
    /// Who is to accept it.
    pub debitor: String,
    /// How much waits, as decimal text with the token's places.
    pub amount: String,
    /// What its sender said it is for. It is in no row of the ledger: it
    /// is read from the history's sending event, and is empty where that
    /// could not be read.
    pub memo: String,
    /// Which of several between the same two accounts: the temporary
    /// escrow's tag, a number (never 0). `accept`, `decline` and `cancel`
    /// take it back as it is.
    pub tag: u64,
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

/// What an account holds for the user: an escrow `{custodian, user, kind,
/// tag}` whose beneficiary is the user, other than a transfer that waits.
/// The custodian may be the user (a sub-account is one of these).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Held {
    /// The token's number.
    pub token_id: u32,
    /// The token's label ("psi", "alice.gold", "alice.#7"; "Token #7"
    /// for a token the plugin has no record of).
    pub token: String,
    /// The escrow's trustee: the account that holds the amount.
    pub custodian: String,
    /// How much is held, as decimal text with the token's places.
    pub amount: String,
    /// The escrow's type (the address's `kind`): 16 and up are types the
    /// custodian gives a meaning; 0 is an escrow with no type.
    pub kind: u8,
    /// The escrow's tag; 0 for none.
    pub tag: u64,
    /// The user, as the beneficiary, may take funds out of it (the
    /// escrow's terms have the beneficiary's withdraw bit).
    pub withdrawable: bool,
    /// Funds leave it only as the whole amount (the terms' all-or-nothing
    /// bit).
    pub whole_only: bool,
    /// The token's issuer has frozen it.
    pub frozen: bool,
}

/// An escrow's terms in plain words (tokens's `terms` bits): who may
/// take funds out of it, who may put funds in, and how it behaves. Fixed
/// when an escrow opens.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct EscrowTerms {
    /// The trustee may take funds out (bit 1). At least one of this and
    /// `beneficiary_withdraws` must be set.
    pub trustee_withdraws: bool,
    /// The beneficiary may take funds out (bit 2).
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
/// tag (tokens keeps no names: "named sub-accounts became escrows"). THE
/// NAME IS THE TAG ([`tag_of_name`]): the tag is the 64-bit code of the
/// name, the same code a token's name has. So the name is read back
/// from the ledger on any device (`named` true). A tag that is no
/// name's code (made by something other than the wallet) is listed by
/// its number (`named` false), and is put into and taken out of by its
/// row like any other.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct SubAccount {
    /// The token's number.
    pub token_id: u32,
    /// The token's label ("psi", "alice.gold", "alice.#7"; "Token #7"
    /// for a token the plugin has no record of).
    pub token: String,
    /// What it is called ([`tag_text`] of a sub-account): the name its
    /// tag is the code of; else the tag's number in decimal digits.
    pub name: String,
    /// `name` is a real name (true), or only the tag's digits (false).
    pub named: bool,
    /// The tag: the name's code. Never 0.
    pub tag: u64,
    /// What is in it, as decimal text with the token's places.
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
    /// The terms offered for type [`KEPT`], as `tokens_core::terms` bits:
    /// TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | KEEP_ZERO.
    pub const KEPT_TERMS: u8 = 0x01 | 0x02 | 0x20;
    /// The terms offered for type [`PASSING`]: TRUSTEE_WITHDRAWS |
    /// BENEFICIARY_WITHDRAWS, and nothing else.
    pub const PASSING_TERMS: u8 = 0x01 | 0x02;
}

/// The most characters of a name that is a tag.
pub const MAX_NAME: usize = 18;

/// What a name that is a tag may be, in words (a refusal).
pub const NOT_A_NAME: &str =
    "a name here is 1 to 18 lower-case letters, digits and hyphens, starting with a letter, with no two hyphens together (no capitals, spaces or other characters)";
/// A name of the right shape whose code needs more than 64 bits (a
/// refusal). Most names of 12 characters or fewer fit, and a longer one
/// fits where its letters are common ones.
pub const NAME_TOO_LONG: &str =
    "that name is too long to store: a name is kept in 64 bits, and this one needs more; try a shorter one";

/// Why a text is not a name that can be a tag, in words; `None`: it is one.
/// The rule, the same wherever a name is a tag: 1 to 18 characters `a`-`z`,
/// `0`-`9` and `-`, a letter first, no two hyphens together, and a code
/// that fits 64 bits (`psio::compress_name::name_to_number`: the coder of
/// a token's name). Compared exactly: a capital letter is not a name's
/// (the wallet lower-cases what a person types before it asks).
pub fn name_refusal(name: &str) -> Option<String> {
    if psio::compress_name::name_to_number(name) != 0 {
        return None;
    }
    let shaped = !name.is_empty()
        && name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.contains("--");
    Some(if shaped { NAME_TOO_LONG } else { NOT_A_NAME }.to_string())
}

/// The tag a name is: the name's 64-bit code. `Err`: why the text is no
/// such name ([`name_refusal`]).
pub fn tag_of_name(name: &str) -> std::result::Result<u64, String> {
    match name_refusal(name) {
        Some(why) => Err(why),
        None => Ok(psio::compress_name::name_to_number(name)),
    }
}

/// The text a number is the code of, if it is a name's code: the text the
/// number decodes to, where that text's code is the number again. `None`:
/// 0, and every number that is no name's code. NOT how a tag is shown:
/// many small numbers are some word's code (3 is "ends5", 8 is "arerd",
/// 167 is "ck"), and whether a tag is a name at all is [`tag_name`]'s to
/// say, by whose address it is.
fn name_of_code(tag: u64) -> Option<String> {
    let name = psio::compress_name::number_to_name(tag);
    (tag != 0 && psio::compress_name::name_to_number(&name) == tag).then_some(name)
}

/// WHETHER A TAG IS SHOWN AS A NAME, AND WHICH: the one rule, for every
/// row, form, link and sentence. A tag is a name only at an address the
/// wallet itself makes under a name: one of the USER'S OWN SUB-ACCOUNTS,
/// which is `own_pocket` (the address's trustee and beneficiary are both
/// the user) and `kind` one of the wallet's two types
/// ([`sub_account::KEPT`], [`sub_account::PASSING`]), where the tag is
/// the code of a name. `None` everywhere else: an app's tag (an
/// exchange's market 3, an escrow's ticket 8, a waiting transfer's
/// number) is that app's number and is shown as a number, whatever word
/// it happens to be the code of; and a sub-account whose tag is no name's
/// code has no name either.
pub fn tag_name(tag: u64, kind: u8, own_pocket: bool) -> Option<String> {
    is_sub_account(kind, own_pocket)
        .then(|| name_of_code(tag))
        .flatten()
}

/// Whether an address is one of the user's own sub-accounts: the one
/// place a tag is a name, shown ([`tag_name`]) or typed ([`typed_tag`]).
pub fn is_sub_account(kind: u8, own_pocket: bool) -> bool {
    own_pocket && matches!(kind, sub_account::KEPT | sub_account::PASSING)
}

/// A TAG AS IT IS SHOWN TO A PERSON: nothing for no tag (0); the name of
/// the user's own sub-account where [`tag_name`] says it is one
/// ("savings"); else its number in DECIMAL digits ("3",
/// "18369338455114121223"). Never hex. [`tag_of_text`] reads either
/// form back to the tag.
pub fn tag_text(tag: u64, kind: u8, own_pocket: bool) -> String {
    match (tag, tag_name(tag, kind, own_pocket)) {
        (0, _) => String::new(),
        (_, Some(name)) => name,
        (_, None) => tag.to_string(),
    }
}

/// A TAG AS A PERSON TYPED IT, or as a link has it ([`tag_text`] back):
/// nothing is no tag (0); digits are the tag's number (written the one
/// way: no sign, no leading zero, at most what 64 bits hold); anything
/// else is a name, and the tag is its code (a person types the name of a
/// sub-account of their own; a number is never read as a name, since a
/// name begins with a letter). `Err`: why it is neither, in words.
pub fn tag_of_text(text: &str) -> std::result::Result<u64, String> {
    if text.is_empty() {
        return Ok(0);
    }
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return match text.parse::<u64>() {
            Ok(tag) if tag.to_string() == text => Ok(tag),
            _ => Err(format!(
                "{text} is not a tag's number: a tag is a whole number up to 18446744073709551615, written without leading zeros"
            )),
        };
    }
    tag_of_name(text).map_err(|why| format!("a tag is a number or a name: {why}"))
}

/// A NAME AS A PERSON TYPED IT (a sub-account's), and its tag: what was
/// typed is trimmed and LOWER-CASED (a name has no capitals, so "Savings"
/// is the account "savings"), and is then a name or refused in words
/// ([`name_refusal`]). The one reading for the plugin and for a form that
/// says the problem before anything is sent.
pub fn typed_name(typed: &str) -> std::result::Result<(String, u64), String> {
    let name = typed.trim().to_lowercase();
    let tag = tag_of_name(&name)?;
    Ok((name, tag))
}

/// What a form says of a WORD typed as the tag of an address that is not
/// one of the user's own sub-accounts: it is refused, never turned into
/// the number it is the code of. The one sentence, for the plugin's forms
/// and for the page's (ui/src/lib/addresses.ts has the same words).
pub const TAG_IS_NOT_A_WORD: &str =
    "A tag here is a number. A word is only the name of one of your own sub-accounts.";

/// A TAG AS A PERSON TYPED IT in a form, or as a row put it there
/// ([`tag_text`]), at an address of type `kind` that is the user's own
/// (`own_pocket`) or not: the same two facts [`tag_name`] shows it by.
/// Trimmed and lower-cased as a name is. Nothing is no tag; digits are
/// the tag's number, anywhere. A WORD IS A TAG ONLY AT ONE OF THE USER'S
/// OWN SUB-ACCOUNTS, where it is that sub-account's name (and the tag is
/// its code); anywhere else a word is refused with
/// [`TAG_IS_NOT_A_WORD`]: a tag there is shown as its number, so the
/// word would never be seen again. `Err`: why, in words.
pub fn typed_tag(typed: &str, kind: u8, own_pocket: bool) -> std::result::Result<u64, String> {
    let text = typed.trim().to_lowercase();
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    if !digits && !is_sub_account(kind, own_pocket) {
        return Err(TAG_IS_NOT_A_WORD.to_string());
    }
    tag_of_text(&text)
}

/// WHETHER TWO TEXTS NAME THE SAME ACCOUNT: by NUMBER, never by their
/// letters (gofractally/psibase#2608). A record holds an account as the
/// text of its number, which for a hashed account is `#...` and not the
/// spelling a person is signed in under or types; both are the same
/// number. Two empty texts are the same (no account); a text that is no
/// account's is the same as nothing.
pub fn same_account(a: impl AsRef<str>, b: impl AsRef<str>) -> bool {
    let (a, b) = (a.as_ref(), b.as_ref());
    // (The number of a text: of a spelling, or of the `#` text of a number.)
    match (
        psibase_client_plugin::AccountNumber::from_text(a),
        psibase_client_plugin::AccountNumber::from_text(b),
    ) {
        (Some(x), Some(y)) => x == y,
        _ => a.is_empty() && b.is_empty(),
    }
}

/// A tokens address, as text: the trustee holds for the beneficiary; an
/// account's own balance is that account as both, type 0, no tag. Its
/// accounts are the text of their numbers (a spelling, or `#...` for a
/// hashed account), and two addresses are the same by those NUMBERS.
#[derive(Debug, Clone, Default, PsszPack, PsszUnpack, ToPsszSchema, JsonText, GraphqlObject)]
pub struct Address {
    /// The account that holds the amount: an account name.
    pub trustee: String,
    /// The account the amount is held for: an account name.
    pub beneficiary: String,
    /// The type of the address: 0 none (an own balance, or an escrow with
    /// no type), 1 a transfer that waits, 2 unissued, 3 retired, 4 to 15
    /// reserved, 16 and up whatever its trustee means by it.
    pub kind: u8,
    /// The tag; 0 for none. A tag needs a type: an address of type 0
    /// has none.
    pub tag: u64,
    /// The tag as the name it is, where the address is one of the user's
    /// own sub-accounts ([`Address::tag_name`]); empty everywhere else.
    /// Written by the wallet's plugin; ignored where an app gives an
    /// address.
    pub name: String,
}

impl PartialEq for Address {
    fn eq(&self, other: &Address) -> bool {
        same_account(&self.trustee, &other.trustee)
            && same_account(&self.beneficiary, &other.beneficiary)
            && self.kind == other.kind
            && self.tag == other.tag
            && self.name == other.name
    }
}
impl Eq for Address {}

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
    /// Whether this is an account's own balance: the same account as
    /// trustee and beneficiary, type 0, no tag.
    pub fn is_own(&self) -> bool {
        same_account(&self.trustee, &self.beneficiary) && self.kind == 0 && self.tag == 0
    }
    /// Whether both of its accounts are `user`: a pocket of the user's
    /// own (their balance, or what they hold for themselves).
    pub fn is_pocket_of(&self, user: &str) -> bool {
        same_account(&self.trustee, user) && same_account(&self.beneficiary, user)
    }
    /// The name its tag is shown as, to `user` ([`tag_name`]): `Some`
    /// only for one of that user's own sub-accounts.
    pub fn tag_name(&self, user: &str) -> Option<String> {
        tag_name(self.tag, self.kind, self.is_pocket_of(user))
    }
    /// Its tag as it is shown to `user` ([`tag_text`]).
    pub fn tag_text(&self, user: &str) -> String {
        tag_text(self.tag, self.kind, self.is_pocket_of(user))
    }
    /// The same address with `name` written as `user` is shown it
    /// ([`Address::tag_name`]; empty where the tag is shown as a number).
    pub fn named_for(mut self, user: &str) -> Address {
        self.name = self.tag_name(user).unwrap_or_default();
        self
    }
    /// In words. An own balance: `alice`. The same account as both, with
    /// a type: `alice's own holding of type 16 "savings"` (the tag as
    /// `name` has it, or ` tag <number>` where `name` is empty, or nothing
    /// where there is no tag). Two accounts: `what exchange holds for alice
    /// (type 16 tag 3)`.
    pub fn words(&self) -> String {
        let tag = match (self.tag == 0, self.name.is_empty()) {
            (true, _) => String::new(),
            (false, false) => format!(" \"{}\"", self.name),
            (false, true) => format!(" tag {}", self.tag),
        };
        if self.is_own() {
            self.trustee.clone()
        } else if same_account(&self.trustee, &self.beneficiary) {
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Limits {
    /// The most one payment may be, as decimal text with the token's
    /// places. More than zero.
    pub each: String,
    /// The most all payments may be in any `days` days, as decimal text.
    /// At least `each`.
    pub total: String,
    /// The length of the stretch `total` is counted over, in days: 1 to
    /// 366.
    pub days: u32,
}

/// Another app's request, as the wallet's OWN view is given it by its id
/// (`request(id)`): everything an approval screen shows comes from here
/// and nothing from an address or from the asking app's words.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Requested {
    /// The request's id: 32 hex digits (128 random bits). It names a
    /// record on this device and says nothing of who asked or when.
    pub id: String,
    /// The app whose VIEW started it: the broker's stamp, never an
    /// argument.
    pub asker: String,
    /// The app whose PLUGIN sent it (the same as `asker` when one app did
    /// both): the broker's stamp, never an argument.
    pub sender: String,
    /// The account it was made as.
    pub user: String,
    /// `what::*`. A view shows the kinds it knows and treats any other as
    /// a request it cannot show, never as a payment.
    pub what: String,
    /// The token's number (0 for a request about no token: the read
    /// grant).
    pub token: u32,
    /// For a payment: the amount with the token's places, exactly as the
    /// action will carry it. Empty for another kind.
    pub amount: String,
    /// For a payment: the same amount in the token's smallest unit, as
    /// digits. Empty for another kind.
    pub units: String,
    /// For a payment: where the funds are taken from (an address whose
    /// beneficiary is the user). All empty for another kind.
    pub from: Address,
    /// For a payment: where the funds go. All empty for another kind.
    pub to: Address,
    /// For a payment: the memo the action will carry, as the asker gave
    /// it.
    pub memo: String,
    /// While `pending`: the standing permission the asker asked for, if it
    /// asked for one. Once decided: the one the USER gave with the
    /// decision, with the user's own limits whatever was asked; nothing
    /// if none was given (one payment approved, or declined).
    pub standing: Option<Limits>,
    /// When it was asked: seconds since 1970.
    pub made: u64,
    /// Until when it can be decided (and, for a payment, until when its
    /// approval can be used): seconds since 1970; 0 where none is
    /// recorded.
    pub expires: u64,
    /// `request_state::*`. A decided request still answers until it
    /// expires or its asker has used it.
    pub state: String,
    /// This user has never approved anything on this device for this
    /// (asker, sender, destination). Read from a note that is written
    /// only by an approval in the wallet's own view.
    pub first_time: bool,
    /// When they first did, seconds since 1970; nothing while
    /// `first_time`.
    pub first_approved: Option<u64>,
    /// Where to go back, ONCE DECIDED (never while pending): a path on the
    /// ASKER's own origin (it begins with `/`), or empty where the host
    /// returns by itself.
    pub back: Option<String>,
    /// (THE LAST MEMBER, and a member added after it goes after it: a
    /// compiled query names a member by its place.)
    ///
    /// For `what::PAYMENTS`: the transfers the asker asked for under this
    /// ONE question, in the order they are added to its transaction. The
    /// user approves all of them or none. Empty for every other kind
    /// (one payment is `token`, `amount`, `from`, `to` and `memo` above,
    /// which are empty for a set).
    pub payments: Vec<RequestedPayment>,
}

/// One transfer of a set asked for under one question
/// ([`Requested::payments`]), as the wallet's own view shows it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct RequestedPayment {
    pub token: u32,
    /// What is to move, as decimal text with the token's places.
    pub amount: String,
    /// The same in the token's smallest unit, as digits.
    pub units: String,
    /// The address the tokens leave: the user's.
    pub from: Address,
    /// The address they go to.
    pub to: Address,
    pub memo: String,
}

/// One transfer of a set an app asks for under one question
/// (`request_payments`): the arguments of `request_payment` for it,
/// without a standing permission.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Payment {
    pub token: u32,
    /// Decimal text with at most the token's places.
    pub amount: String,
    /// The user's: an address whose beneficiary is the user; all empty:
    /// the user's own balance.
    pub from: Address,
    pub to: Address,
    pub memo: String,
}

/// Where a request another app made stands, as `request(id)` says it
/// ([`Requested::state`]).
pub mod request_state {
    /// The user has not decided yet.
    pub const PENDING: &str = "pending";
    /// The user approved it; the asker has not used the approval yet.
    pub const APPROVED: &str = "approved";
    /// The user declined it; the asker has not heard it yet.
    pub const DECLINED: &str = "declined";
}

/// Where the user goes after a decision: see [`Requested::back`]. What
/// `decide` and `decide_standing` answer.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Back {
    /// A path on the asking app's own origin (it begins with `/`) for the
    /// view to go to; empty where there is nowhere to go, and where the
    /// host took the path and sends the user back by itself.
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
/// The longest return path a request records, in bytes.
pub const MAX_BACK: usize = 512;
/// The most transfers one question carries (`request_payments`); the
/// fewest is 2 (one transfer is `request_payment`).
pub const MAX_TOGETHER: usize = 4;

/// Several things named in one sentence: "a", "a and b", "a, b and c". The
/// amounts of a set of transfers are said so, by the plugin and by a view.
pub fn listed(items: &[String]) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => items.concat(),
    }
}

/// What a token's issuer has recorded for an account, in advance of its
/// accepting the token.
pub mod standing {
    /// The issuer recorded nothing for the account.
    pub const NONE: &str = "none";
    /// The issuer approved the account: it may accept the token.
    pub const APPROVED: &str = "approved";
    /// The issuer rejected the account: its acceptance of the token is
    /// refused while the issuer still chooses the token's holders.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct AcceptanceOf {
    /// The token's number.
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

/// Where the user stands with one token, as the node says now: what
/// `acceptance_state` answers.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Acceptance {
    /// The token's details, read with the answer.
    pub token: TokenInfo,
    /// The user has accepted the token (agreed to its issuer's terms): it
    /// has a balance of it, which may be empty.
    pub accepted: bool,
    /// `standing::*`: what the issuer recorded for the user.
    pub standing: String,
    /// Not accepted, and rejected by the issuer: accepting would fail.
    pub refused: bool,
}

/// A movement in the user's history: one stored transfer of the token
/// service, from one address to another.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Activity {
    /// What the movement was, worked out from the two addresses it moved
    /// between (`logic::describe` of the legacy plugin): `minted`,
    /// `burned`, `taken` (by the issuer's right), `transferred` (balance
    /// to balance), `credited` (into a transfer that waits), `debited`
    /// (out of one, to its receiver), `returned` (out of one, back to its
    /// sender), `fueled`, `fuel-used`, `fuel-returned`, `held` (a balance
    /// to an escrow), `released` (an escrow to a balance), `moved`
    /// (escrow to escrow), `reported` (the issuer's own account of a
    /// movement in books it keeps).
    pub kind: String,
    /// The token's number.
    pub token_id: u32,
    /// The token's label ("psi", "alice.gold", "alice.#7"; "Token #7"
    /// for a token the plugin has no record of).
    pub token: String,
    /// The trustee of the address the funds left.
    pub from_holder: String,
    /// The beneficiary of the address the funds left.
    pub from_owner: String,
    /// The trustee of the address the funds arrived at. For a transfer
    /// that waits this is its sender: the funds are in the temporary
    /// escrow, not in the receiver's balance.
    pub to_holder: String,
    /// The beneficiary of the address the funds arrived at.
    pub to_owner: String,
    /// "incoming", "outgoing" or "neither": what it did to the user's balance.
    pub effect: String,
    /// How much moved, as decimal text with the token's places.
    pub amount: String,
    /// What whoever made this movement said. A transfer that waited is
    /// two movements, each with its own memo.
    pub memo: String,
    /// The time of the block the movement is in (RFC 3339, UTC, whole
    /// seconds: the high half of `seq`).
    pub time: String,
    /// The type of the address the funds left (2: unissued, 3: retired).
    pub from_kind: u8,
    /// The type of the address the funds arrived at (1: a transfer that
    /// waits, 3: retired).
    pub to_kind: u8,
    /// The tag of the waiting transfer this movement sent or ended; 0
    /// for a movement of neither.
    pub waiting_tag: u64,
    /// For a movement that ended a waiting transfer: what its sender said
    /// when it was sent. Empty otherwise, or where not known.
    pub sent_memo: String,
    /// Whose act it was: a party of the address the funds left, or the
    /// token's issuer taking by its right.
    pub by: String,
    /// THE TRANSFER'S NUMBER (the service's `Seq`): its id and its place
    /// in history; a later movement has a larger one. Its high 32 bits
    /// are the time of its block in seconds. It is also the cursor of
    /// its edge (there as decimal digits), and where the movement sent a
    /// transfer that waits, that transfer's tag.
    pub seq: u64,
}

/// ONE TRANSFER AN APP TOOK PART IN, as that app's own plugin is told it
/// (`transfers_with_app`, a live query's `transfersWith`): the entry of
/// the signed-in person's history as the token service's log holds it,
/// with nothing worked out from it. The asking app is a party of it: the
/// trustee or the beneficiary of `from` or of `to`.
///
/// A transfer that waits is two entries, as in the person's own list: the
/// one that sent it (`to.kind` 1, `to.tag` its own number) and the one
/// that ended it (`from` is that address).
///
/// ITS ACCOUNTS ARE TEXT (the two of each address, and `by`): compare
/// them by NUMBER ([`same_account`]), never as text. In a call's answer
/// an account is the text of its number; in a live answer a hashed
/// account is written by its spelling where the host has one.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct AppTransfer {
    /// THE TRANSFER'S NUMBER (the service's `Seq`): its id, its cursor and
    /// its place in the person's history; a later transfer has a larger
    /// one.
    pub seq: u64,
    /// The time of the block it was made in: whole seconds since 1970
    /// (the high half of `seq`).
    pub time: u32,
    /// The number of the token that moved.
    pub token_id: u32,
    /// The address the funds left (its `name` is empty here).
    pub from: Address,
    /// The address the funds are at after the movement (its `name` is
    /// empty here).
    pub to: Address,
    /// What moved, in the token's smallest unit.
    pub units: u64,
    /// The same as decimal text with the token's places.
    pub amount: String,
    /// The transfer's flags, as the service's bits: 1, a merkle event was
    /// asked for; 2, it was asked to wait for the receiver; 128, it is
    /// the token's issuer's own account of a movement in books it keeps.
    pub flags: u8,
    /// The account whose act it was.
    pub by: String,
    /// What whoever made the transfer said; at most 80 bytes.
    pub memo: String,
    /// The bytes the transfer carried (pjson); at most 256, empty for
    /// none.
    pub data: Vec<u8>,
    /// For an entry that ended a transfer that waited: what its sender
    /// said when it was sent, WHERE THE ASKING APP IS A PARTY OF THE
    /// ADDRESS IT WAITED AT (`from`). Empty otherwise: an app is not told
    /// the words of a transfer it was no party of.
    pub sent_memo: String,
}

/// Where a command is.
pub mod status {
    /// Recorded; the user has not approved it yet, or it is being signed.
    pub const ASKED: &str = "asked";
    /// Its transaction was applied (`Request::transaction` is its id).
    pub const CONFIRMED: &str = "confirmed";
    /// It was not applied, or it is not known whether it was
    /// (`Request::kind` says which, `Request::error` why).
    pub const FAILED: &str = "failed";
}

/// What the user asked for and what became of it. There is no rollback: a
/// command that failed is a request that says so. A row is written when a
/// command is given (`asked`) and once more when its outcome is known;
/// the event `request_changed` carries the row each time. The rows are
/// kept for as long as this instance of the plugin lives, not on the
/// device.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Request {
    /// The command's number in this instance of the plugin: 1 for the
    /// first, counting up. `Receipt::request` names it.
    pub id: u64,
    /// In words: "send 5.0000 psi to bob".
    pub what: String,
    /// Where the command is: one of `status::*` ("asked", "confirmed",
    /// "failed").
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

/// What a command answers when its transaction WAS APPLIED. A command
/// that was not applied answers a failure, never a receipt. (The few
/// commands of a draft that need no transaction, `watch`, `allow`,
/// `revoke` and the like given through `place`, answer a receipt that has
/// only `text` and `names`: `request` is 0 and `transaction` empty.)
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Receipt {
    /// The `Request` this was.
    pub request: u64,
    /// The id of the applied transaction, as the host gave it.
    pub transaction: String,
    /// The block the transaction is in, where the client said (a
    /// trailing optional, added later). What the command changed shows in
    /// the plugin's tables when that block's events have come.
    pub block: Option<u32>,
    /// (Added later: trailing optionals.) What a view says of it, the same
    /// in every view: "Sent 5.0000 psi to @bob: applied in block 12" (or
    /// ": applied" where the host named no block). A receipt is of an
    /// APPLIED transaction, always: what is not known to be applied is a
    /// failure (`unknown-outcome`, see [`NOT_KNOWN`]), never a receipt. An
    /// account in it is written `@name`, and `names` lists exactly those:
    /// a view marks `@<name>` for the names listed and nothing else.
    /// (`pay`, which another app's plugin gives, answers no text.)
    pub text: Option<String>,
    /// The accounts written `@name` in `text`.
    pub names: Option<Vec<String>>,
}

/// In the sentence of a command whose outcome the host could not learn
/// (a failure of the kind `unknown-outcome` from one of the wallet's
/// commands): "Sent 5.0000 psi to @bob; it is not known whether it was
/// applied. Look at the token's activity before sending it again." A view
/// shows a failure that has it as it is, with nothing of its own added.
pub const NOT_KNOWN: &str = "it is not known whether it was applied";

/// A payment an app took under a standing permission.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct StandingPayment {
    /// When it was counted (before its transaction was sent): seconds
    /// since 1970.
    pub at: u64,
    /// How much, as decimal text with the token's places.
    pub amount: String,
    /// The memo the app gave with it.
    pub memo: String,
}

/// What the user lets an app take from their balance without being asked
/// each time: one app, one token, at most `each` a payment and `total` in
/// any `days` days. Kept on this device only (the chain holds nothing of
/// it); taking it back needs no transaction.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct StandingPermission {
    /// The app that may take payments: its account name.
    pub app: String,
    /// The token's number.
    pub token_id: u32,
    /// The token's label ("psi", "alice.gold", "alice.#7"; "Token #7"
    /// for a token the plugin has no record of).
    pub token: String,
    /// The most one payment may be, as decimal text with the token's
    /// places.
    pub each: String,
    /// The most all payments may be in any `days` days, as decimal text.
    pub total: String,
    /// The length of the stretch `total` is counted over, in days (1 to
    /// 366).
    pub days: u32,
    /// What was taken that still counts against `total` now, as decimal
    /// text. Payments are counted by day (UTC), and a day counts for
    /// `days` more days. A payment is counted before it is sent and stays
    /// counted whatever becomes of it.
    pub taken: String,
    /// What the app may still take now: `total` less `taken`, as decimal
    /// text (one payment is still at most `each`).
    pub left: String,
    /// When it was given (or last given again with other limits): seconds
    /// since 1970.
    pub since: u64,
    /// The latest payments, newest first: at most 32.
    pub payments: Vec<StandingPayment>,
    /// (Added later: a trailing optional.) Where its payments go, when
    /// that is not the app's own balance: a permission given on a payment
    /// request is for one destination.
    pub to: Option<Address>,
}

/// What another app asked of the wallet that only the user can decide, in
/// the wallet's own view. Kept on this device until it is decided (and,
/// for a permission, until the app that asked has heard the decision).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Asking {
    /// The request's id: 32 hex digits. `request`, `decide`,
    /// `decide_standing` and `cancel_request` take it.
    pub id: String,
    /// The app whose plugin asked: the broker's stamp.
    pub app: String,
    /// The app whose view started the request: the broker's stamp.
    pub origin: String,
    /// What is asked: one of `what::*` ("permission", "balances",
    /// "payment", "accept").
    pub what: String,
    /// Where it stands: one of `decision::*` ("waiting", "allowed",
    /// "declined", "expired", "overtaken").
    pub status: String,
    /// The token's number; 0 for a request about no token (`balances`).
    pub token_id: u32,
    /// The token's label; empty for `balances`.
    pub token: String,
    /// For a standing permission: the most one payment may be, as the app
    /// asked for it while the request waits, as the USER set it once it
    /// is allowed. Empty for other kinds.
    pub each: String,
    /// For a standing permission: the most in any `days` days, likewise.
    pub total: String,
    /// For a standing permission: the days, likewise; 0 for other kinds.
    pub days: u32,
    /// When it was asked: seconds since 1970.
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

/// The kinds of request another app can make of the wallet that the user
/// decides (`Asking::what`, `Requested::what`).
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
    /// The several movements of ONE action of the asking app, under one
    /// question: all of them or none (`request_payments`).
    pub const PAYMENTS: &str = "payments";
}

/// What `accept_into` answers.
pub mod accepting {
    /// The user has accepted the token already: nothing was added to the
    /// transaction and nobody was asked.
    pub const HELD: &str = "held";
    /// The user approved this request: the wallet added the user's
    /// `tokens.accept(token)` to the caller's transaction.
    pub const ADDED: &str = "added";
    /// The user declined this request; nothing was added.
    pub const DECLINED: &str = "declined";
}

/// Where a request another app made stands, as `decisions` lists it
/// (`Asking::status`).
pub mod decision {
    /// The user has not decided, and still can.
    pub const WAITING: &str = "waiting";
    /// The user allowed it.
    pub const ALLOWED: &str = "allowed";
    /// The user declined it.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct BalanceReader {
    /// The app that asked (`request_read`).
    pub app: String,
    /// The user let it read (true) or refused it (false). Either answer
    /// stands until `forget_reader`.
    pub allowed: bool,
}

/// One line of the user's balance table, as another app is told it: one
/// per token the plugin holds a balance line for, including lines whose
/// amount is zero (a token only held for the user, or only waiting).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct UserBalance {
    /// The token's number.
    pub token_id: u32,
    /// What the token is called ([`TokenInfo::label`]).
    pub label: String,
    /// The token's decimal places.
    pub precision: u8,
    /// What the user can spend of it (their own balance), as decimal text
    /// with `precision` places.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Source {
    /// What kind of place it is, in the words of [`source`]: "balance",
    /// "sub-account" or "holding".
    pub what: String,
    /// All empty for the user's own balance.
    pub from: Address,
    /// A sub-account's name (or its tag's digits where it is no name).
    pub name: String,
    /// What is there, as decimal text with the token's precision.
    pub amount: String,
    /// The same in the token's smallest unit.
    pub units: u64,
    /// It is taken out whole or not at all.
    pub whole_only: bool,
}

/// One balance of the user's, as another app is told it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct OneBalance {
    /// The amount in the token's smallest unit.
    pub units: u64,
    /// The same as decimal text ("0" where the user has no record of the
    /// token).
    pub text: String,
    /// WHAT WAITS FOR THE USER TO ACCEPT: the sum of what was sent to
    /// the user of this token and is theirs to take now, in the token's
    /// smallest unit; 0 where nothing waits. It is not in `units`: the
    /// user cannot spend it before they accept it, which they do in the
    /// wallet. One figure, and nothing of who sent it, in how many
    /// transfers, or with what words. Not in it: a transfer the issuer
    /// froze, one the user has already decided (its transaction is on
    /// its way), what the user sent that waits on somebody else, and
    /// what an app or an account holds for the user otherwise. Null: the
    /// wallet cannot say (it holds the user's first hundred rows of what
    /// is held for them, and the user has more).
    pub waiting: Option<u64>,
    /// `waiting` as decimal text.
    pub waiting_text: Option<String>,
}

// ---- the reads of the wallet's own pages ----

/// What is at an address of a token now.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct AddressState {
    /// What is there, as the token writes amounts.
    pub amount: String,
    /// There is a row there (it may hold nothing).
    pub exists: bool,
    /// The token's issuer has frozen it.
    pub frozen: bool,
}

/// One account that accepted a token, as its issuer reads it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct HolderRow {
    /// The account that accepted the token.
    pub account: String,
    /// Its own balance of the token, as decimal text.
    pub amount: String,
    /// The token's issuer has frozen that balance.
    pub frozen: bool,
}

/// A page of them; `next` is the `after` of the page that follows, empty
/// at the end.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct HolderPage {
    /// The page's rows, in the service's order.
    pub holders: Vec<HolderRow>,
    /// The cursor to pass as `after` for the page that follows; empty at
    /// the end of the list.
    pub next: String,
}

/// What the wallet says before the user deposits with a custodian or takes
/// back from it: of the escrow without a tag that the custodian holds, or
/// would hold, for the user under one of its types. The terms are that
/// escrow's own where there is one, and otherwise those the custodian
/// offers now (the service's rule).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Person {
    /// The account's name.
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
    /// Transfers and burns ask the issuer's service first.
    pub const TRANSFER: u8 = 1;
    /// Accepting the token asks the issuer's service first: the issuer
    /// chooses who may hold the token.
    pub const ACCEPT: u8 = 2;
    /// Setting up escrows and offers (`setOrder`, `setOffer`) asks the
    /// issuer's service first.
    pub const SET_UP: u8 = 4;
    /// Reading a balance or an escrow asks the issuer's service first:
    /// the issuer's contract keeps the token's balances.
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
//   places ("1,204.5000"); with its token: "1,204.5000 alice.gold", and a
//   token the plugin has no record of is "Token #3".
// - An ACCOUNT NAME inside a sentence is written `@name`, and the record
//   lists those names (`names`): a view marks `@<name>` for the names
//   listed, in that text only. A MEMO is a member of its own, shown as it
//   was written and never searched for names.
// - Nothing here knows which view or host asks.

/// What a person fills in for a command: the typed members are text as
/// typed; `form(draft)` says what to ask and what is wrong, `place(draft)`
/// does it. Which members a kind reads: [`kind`] (the order of a kind's
/// fields is also the order of the words of its command line).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Draft {
    /// Which command this is a draft of: one of `draft::*` ("send",
    /// "deposit", "accept", ...). It decides which other members are read.
    pub kind: String,
    /// The token by number, where a row gave it; 0: `token_text` is read
    /// ("alice.gold", "3", "#3").
    pub token: u32,
    /// The token as typed: its number ("3", "#3") or its issuer's name
    /// of it ("alice.gold"). Read only while `token` is 0.
    pub token_text: String,
    /// The other account, as typed: who is sent to, the keeper (custodian),
    /// the app, who is recalled from, a waiting transfer's other party.
    pub account: String,
    /// `deposit-for`: who will own it.
    pub beneficiary: String,
    /// The amount as typed (".1", "1,000.5"); the form's own draft has it
    /// with the token's places.
    pub amount: String,
    /// The memo as typed: at most 80 bytes.
    pub memo: String,
    /// A sub-account's name (`move`: the one moved from; empty or `-` is
    /// the balance). For `create`: the name the issuer gives the token.
    pub name: String,
    /// `move`: the sub-account moved to (empty or `-` is the balance).
    pub other: String,
    /// A keeper's type of account, as typed ("16").
    pub type_text: String,
    /// An escrow's or a waiting transfer's tag, AS TEXT: a form's member
    /// is what a person typed or a row gave ([`tag_text`] of the row's
    /// tag: nothing, or the number's decimal digits; the name where the
    /// row is a sub-account of the user's own), and is read with
    /// [`tag_of_text`].
    pub tag: String,
    /// A standing permission's limit for one payment, as typed.
    pub each: String,
    /// A standing permission's limit for any `days` days, as typed.
    pub total: String,
    /// A standing permission's days, as typed ("30": 1 to 366).
    pub days: String,
    /// One more word, by kind: keep (`y`/`n`), a token's state, on/off, a
    /// name, a number of decimals, a flag's name, an offer's settings.
    pub option: String,
    /// And another: the most that may exist, the most to pay, a file, on/off.
    pub second: String,
    /// `move`, `between`, `order`, `take`, `freeze`: the address funds
    /// leave (or the address acted on), where a row gave it. `move`: all
    /// empty means `name` and `other` are read.
    pub from: Address,
    /// `move`, `between`, `revoke-payment`: the address funds go to, where
    /// a row gave it.
    pub to: Address,
    /// `send`: the transfer waits for its receiver's acceptance even
    /// where it would go straight into their balance.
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
    /// An empty draft of one kind (`draft::*`).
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
    /// Writes a typed member by its field's name ([`Field::name`]); a name
    /// that is no field's changes nothing. Setting `token` also clears the
    /// token's number, so that what was typed is read again.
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
    /// party), `tag`. Nothing is asked. The receiver takes it into their
    /// balance.
    pub const ACCEPT: &str = "accept";
    /// The same members: the receiver sends a waiting transfer back to
    /// its sender.
    pub const DECLINE: &str = "decline";
    /// The same members: the sender takes back a transfer that waits for
    /// its receiver (`account` is the receiver).
    pub const CANCEL: &str = "cancel";
    /// EVERY TRANSFER THAT WAITS FOR THE USER AND CAN BE ACCEPTED AS IT
    /// IS, in one transaction: `token` (0: of every token; else of that
    /// token only). Nothing is asked. See `accept_all`.
    pub const ACCEPT_ALL: &str = "accept-all";
    /// token; `option` is the state (`state::*`).
    pub const TOKEN_STATE: &str = "token-state";
    /// token; `option` is `on` or `off`. No transaction.
    pub const WATCH: &str = "watch";
    /// name (what the issuer calls the token), option (decimals, 0 to 8),
    /// second (the most that may exist). Done by `create_named`.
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
    /// A new sub-account: name, token, amount, option (keep: `y`/`n`).
    pub const NEW_ACCOUNT: &str = "new-account";
    /// From the balance into a sub-account: name, token, amount.
    pub const PUT_IN: &str = "put-in";
    /// From a sub-account back into the balance: name, token, amount.
    pub const TAKE_OUT: &str = "take-out";
    /// Between two of the user's own accounts. As typed: name (from),
    /// other (to), token, amount (an empty name is the balance). From
    /// rows: `from`, `to` and `token` are given and only amount is asked;
    /// either may be the balance, a sub-account, or what a keeper holds
    /// for the user (then it is that keeper's deposit or withdrawal).
    pub const MOVE: &str = "move";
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Choice {
    /// What is written into the field.
    pub value: String,
    /// What the choice says: "psi · 1,204.5000".
    pub label: String,
}

/// One thing a form asks for.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Field {
    /// The typed member of [`Draft`] it goes to ([`Draft::set`]).
    pub name: String,
    /// What the field is called for a person ("Amount", "Decimals").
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
    /// The values the field offers to choose among; empty: it is typed.
    pub choices: Vec<Choice>,
    /// `Some(true)`: what a link asked for ([`Draft::fixed`]). A view
    /// shows the label and the value and does not let it be edited.
    pub fixed: Option<bool>,
}

/// A command as a view lays it out: every view asks the same things in
/// the same words. Asked again whenever the draft changes.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Form {
    /// `draft::*`: the kind of the draft the form is of.
    pub kind: String,
    /// The form's heading ("Send", "A new token").
    pub title: String,
    /// What is asked, in the order it is asked.
    pub fields: Vec<Field>,
    /// What it is, in a sentence or two; may be empty.
    pub note: String,
    /// What a person should read before pressing (a keeper's name is
    /// anybody's to choose); may be empty.
    pub caution: String,
    /// Why this cannot be done at all (nobody is signed in, there is no
    /// such token); empty: it can. Shown in place of the fields.
    pub problem: String,
    /// The button's word: "Send".
    pub action: String,
    /// What is said while the command runs: "Sending".
    pub doing: String,
    /// What is said when it is done: "Sent".
    pub done: String,
    /// What is said when it failed: "Could not send".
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
    /// `problem` and `asks`.
    pub names: Vec<String>,
    /// For a draft a link fixed ([`Draft::fixed`]): what is asked, in a
    /// sentence a view says first ("@storeapp asks you to pay. Nothing is
    /// sent until you press Pay."). `action` is then the word of the
    /// button that does it ("Pay 12.5000 psi"). `None`: an ordinary form.
    pub asks: Option<String>,
    /// For a draft a link fixed: the word of the button that does NOT do
    /// it ("Decline", "Cancel"). `None`: an ordinary form.
    pub decline: Option<String>,
}

/// One thing that can be done to a row: what its button says and the
/// draft that does it. `form` false: the draft is complete, `place(draft)`
/// does it. True: something is asked first, `form(draft)` says what.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct RowAction {
    /// The button's word ("Claim", "Send back", "Withdraw").
    pub label: String,
    /// The one a view puts forward.
    pub primary: bool,
    /// Something is asked first (true: `form(draft)`), or the draft is
    /// complete (false: `place(draft)`).
    pub form: bool,
    /// The draft that does it.
    pub draft: Draft,
}

/// A row as a view shows it: every word is here.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Shown {
    /// "psi", "savings", "@bob sent you".
    pub what: String,
    /// A second line; may be empty.
    pub detail: String,
    /// The row's figure with its token: "1,204.5000 psi" (`figure` and the
    /// token's name as one text, for a list of several tokens).
    pub amount: String,
    /// The figure alone: "1,204.5000". On a screen of ONE token a view
    /// shows this and need not repeat the token's name.
    pub figure: String,
    /// A note on how it stands; may be empty.
    pub status: String,
    /// What can be done to the row, each with its button's word and its
    /// draft.
    pub actions: Vec<RowAction>,
    /// The accounts written `@name` in `what`, `detail` and `status`.
    pub names: Vec<String>,
}

/// One of the user's accounts of a token: their balance, a sub-account,
/// or what a keeper (a trustee) holds for them. `accounts` lists them in
/// groups: the user's own first (each balance, then that token's
/// sub-accounts), then keeper by keeper.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct AccountRow {
    /// The token's details.
    pub token: TokenInfo,
    /// The token as it is called: "psi", "Token #3".
    pub token_name: String,
    /// The address the amount is at.
    pub address: Address,
    /// Who keeps it (the address's trustee); empty: the user.
    pub keeper: String,
    /// The group's heading: "Yours", "Kept by @exchange". A view writes a
    /// heading where it changes.
    pub group: String,
    /// `/token/<id>/<trustee>/<type>[/<tag>]`: the account's fixed address
    /// within the wallet (the tag as [`tag_text`] writes it: its decimal
    /// digits, or the name of a sub-account of the user's own; no segment
    /// for none).
    pub route: String,
    /// The amount as the token writes it, ungrouped ("1204.5000").
    pub amount: String,
    /// The user can send from it now (their balance, and not zero).
    pub spendable: bool,
    /// The row's words and what can be done to it.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct FuelSaid {
    /// The token fuel is bought with.
    pub token: u32,
    /// The credit the billing service keeps for the account in its own
    /// table: decimal text, as the token writes amounts.
    pub credit: String,
    /// What waits in the fuel escrow (what the billing service holds for
    /// the account at the token service): decimal text.
    pub waiting: String,
}

/// A row's terms or state as a small mark in plain words: "Kept when
/// empty", "Frozen", "Your standing order".
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Mark {
    /// The mark's words.
    pub text: String,
    /// `plain`, `frozen` (a warning) or `order` (a standing order).
    pub tone: String,
}

/// One address of a token the user is a party of, as a view shows it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct GroupRow {
    /// The address the amount is at.
    pub address: Address,
    /// `trustee/beneficiary/kind/tag`: the row's key among a token's rows
    /// (the tag in decimal digits, `0` for none).
    pub key: String,
    /// What the row is: one of `row::*` ("balance", "sub", "waiting",
    /// "fuel", "holding").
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
    /// The amount as the token writes it ("122.4500").
    pub amount: String,
    /// The same grouped in thousands ("1,204.5000"): what a view shows.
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
    /// The accounts written `@name` in `note`, in `detail` and in the
    /// text of `marks`.
    pub names: Vec<String>,
}

/// One of the three groups of a token's balances.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Group {
    /// Which of the three groups: one of `group::*` ("yours",
    /// "held-for-you", "held-by-you").
    pub id: String,
    /// "YOURS", "HELD FOR YOU", "HELD BY YOU FOR OTHERS".
    pub heading: String,
    /// "(yours, kept by someone else)"; empty for the user's own.
    pub role: String,
    /// The heading of a row's first column: "Kept by" or "Belongs to";
    /// empty for the user's own.
    pub party_heading: String,
    /// The heading of the second column: "Name".
    pub name_heading: String,
    /// The heading of the third column: "Amount".
    pub amount_heading: String,
    /// What the group's rows add up to, grouped: "222.4500". Of the rows
    /// that were read.
    pub total: String,
    /// "and more" where the list goes on past the rows that were read;
    /// empty otherwise.
    pub total_note: String,
    /// What a view says in place of an empty table: "Nothing is held for
    /// you". Empty where there are rows, and for the user's own (whose
    /// total always shows).
    pub empty: String,
    /// The group's rows, one address each.
    pub rows: Vec<GroupRow>,
}

/// One token's balances as every view lays them out.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Groups {
    /// The token's details.
    pub token: TokenInfo,
    /// The token as it is called (`TokenInfo::label`): "psi",
    /// "alice.gold", "alice.#3".
    pub token_name: String,
    /// The screen's title: `token_name`.
    pub title: String,
    /// The user has accepted the token (it has a balance of it, which may
    /// be empty).
    pub accepted: bool,
    /// The user has not accepted the token and its issuer rejected the
    /// account, so that nothing of it can be claimed.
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
    /// What others hold for the user: the user is the beneficiary and
    /// somebody else the trustee (payments that wait for the user, fuel,
    /// an app's holdings).
    pub held_for_you: Group,
    /// What the user holds for others: the user is the trustee and
    /// somebody else the beneficiary (payments the user sent that wait,
    /// escrows the user keeps).
    pub held_by_you: Group,
    /// Of a token not accepted with something waiting: "100.0000 waiting
    /// from @genesis: accept psi's terms to claim it". Empty otherwise.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Figure {
    /// Which group the figure is the total of: one of `group::*`.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct TokenFigures {
    /// The token's details.
    pub token: TokenInfo,
    /// The token as it is called: "psi", "Token #3".
    pub token_name: String,
    /// The wallet's page of the token: the path `/token/<id>`.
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

/// THE PERSON'S OWN LIST OF THEIR TOKENS (gofractally/psibase#2848): what
/// a person made of the list on this device, and what the wallet does
/// with it.
pub mod own_list {
    /// The most characters a person's own name for a token has.
    pub const NAME_MAX: usize = 24;
    /// A list of more tokens than this can be searched.
    pub const SEARCH_FROM: usize = 8;
    /// The most names of their own a person keeps on one device. A name
    /// past it takes the place of the oldest name of a token that is not
    /// in the person's list now.
    pub const MOST_NAMES: usize = 500;
    /// The most tokens, and the most issuers, whose place in the person's
    /// order is kept. Past it the places of what is not listed now are
    /// given up, the last first; what is listed always keeps its place.
    pub const MOST_PLACES: usize = 1000;
    /// What a search that matched nothing says.
    pub const NO_MATCH: &str = "No token of yours matches.";
}

/// A token as the person's own list shows it ([`TokenList`]): what
/// [`TokenFigures`] says of it, with the person's own name for it and a
/// line only for a figure that is not zero.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct ListedToken {
    /// The token's details.
    pub token: TokenInfo,
    /// The token as it is called, its unique name: "psi", "Token #3". A
    /// view shows it beside `own_name`, never replaced by it.
    pub token_name: String,
    /// The person's own name for the token, kept on this device
    /// (`name_token`); empty: they gave it none.
    pub own_name: String,
    /// The wallet's page of the token: the path `/token/<id>`.
    pub route: String,
    /// Of Yours, Held for you and Held by you, in this order, those that
    /// are not zero: no figure of a token nothing of which is the
    /// person's now.
    pub figures: Vec<Figure>,
    /// Something waits for the user to claim.
    pub waiting: bool,
    /// As [`TokenFigures::to_claim`].
    pub to_claim: String,
    /// As [`TokenFigures::status`].
    pub status: String,
    /// The accounts written `@name` in `to_claim`.
    pub names: Vec<String>,
}

/// The tokens of one issuer in the person's list; or every token, where
/// the list is not grouped.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct TokenGroup {
    /// The issuer whose tokens these are; empty: the list is not grouped
    /// by issuer, and this is its one group.
    pub issuer: String,
    /// The person folded this issuer's group away (`fold_issuer`): a view
    /// shows its head and none of its tokens. Never while a search is
    /// answered: what was searched for is shown.
    pub folded: bool,
    /// The group's tokens, in the person's order.
    pub tokens: Vec<ListedToken>,
}

/// The user's tokens as their own list shows them: in the order the
/// person put them in, under the names they gave them, grouped by issuer
/// where they asked for that.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct TokenList {
    /// Grouped by issuer: one group an issuer, in the person's order of
    /// issuers. Not grouped: one group of every token. None where no
    /// token is listed.
    pub groups: Vec<TokenGroup>,
    /// The list is grouped by issuer (`group_by_issuer`).
    pub by_issuer: bool,
    /// The user has more tokens than [`own_list::SEARCH_FROM`]: a view
    /// offers to search the list.
    pub searchable: bool,
    /// The user has more tokens than the wallet holds (its first
    /// hundred): those past them are not in this list.
    pub more: bool,
    /// What was searched for matched no token: [`own_list::NO_MATCH`].
    /// Empty otherwise.
    pub no_match: String,
    /// This is only what a search found: every group is open whatever
    /// the person folded, and a view offers no fold while it is so (a
    /// fold pressed here would be kept and seen only when the search is
    /// cleared).
    pub searched: bool,
}

/// The head of the wallet's first screen.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Home {
    /// The signed-in account; empty for nobody.
    pub user: String,
    /// "3 tokens", "1 token", "100 tokens and more".
    pub title: String,
    /// "Nothing is waiting for you", "2 transfers waiting for you".
    pub waiting: String,
    /// One transfer that waits for the user: "@bob sent you 5.0000
    /// psi". It is the LAST of those the plugin holds in the order of
    /// their keys (token, then address), which is not the order of time.
    /// Empty for none.
    pub banner: String,
    /// That transfer's memo, as its sender wrote it; never searched for
    /// names. Empty for none.
    pub banner_memo: String,
    /// What to do about it: "Open it to accept or decline". Empty for
    /// none.
    pub banner_hint: String,
    /// The token the banner is about (its route is `/token/<id>`); 0.
    pub banner_token: u32,
    /// Why nothing is listed, where nothing is; empty otherwise.
    pub empty: String,
    /// Whether what is shown is being kept current (as `liveness()`).
    pub liveness: Liveness,
    /// The accounts written `@name` in `banner`.
    pub names: Vec<String>,
}

/// A transfer that waits, with its words and what can be done to it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct WaitingRow {
    /// The transfer itself, as `waiting` lists it.
    pub transfer: PendingTransfer,
    /// Its words and what can be done to it (accept, decline, take back).
    pub shown: Shown,
}

/// One movement as a view shows it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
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
    /// "5.0000 psi", grouped, the token's places (the figure and
    /// `token_name` as one text, without the sign).
    pub amount: String,
    /// The figure with its sign and without the token: "−5.0000",
    /// "+5.0000", "5.0000". A list of ONE token's movements shows this
    /// alone; a list of several tokens' shows `token_name` beside it.
    pub figure: String,
    /// What it did to the user's own balance: "+", "−" (a minus sign) or
    /// empty.
    pub sign: String,
    /// The same as a word: `in`, `out`, `none`.
    pub effect: String,
    /// What the movement was ([`Activity::kind`]).
    pub kind: String,
    /// The token's number.
    pub token_id: u32,
    /// The token as it is called: "psi", "Token #3".
    pub token_name: String,
    /// The block's time as the node wrote it (ISO, UTC). A view with a
    /// time zone writes its own from this.
    pub time: String,
    /// The day of `time`, UTC: "2026-12-03".
    pub day: String,
    /// The clock of `time`, UTC: "10:00:01".
    pub clock: String,
    /// The movement itself.
    pub activity: Activity,
}

/// Whether what the wallet shows is being kept current, from what the
/// host gave: the blocks its subscription brought and when.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Liveness {
    /// The state as one word: one of `live::*` ("starting", "live",
    /// "silent", "ended", "snapshot", "failed").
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
    /// The highest block the subscription brought news of.
    pub head: u32,
    /// The block the tables are current as of.
    pub block: u32,
    /// When the node was last heard from: `HH:MM:SS` (UTC) by this
    /// device's clock; empty: never.
    pub heard: String,
    /// How long ago that was when this was answered, in milliseconds; 0
    /// where the node was never heard from.
    pub quiet_ms: u64,
    /// Nothing heard for longer than this is `silent`.
    pub stall_ms: u64,
}

/// The states of the liveness (`Liveness::state`): the plugin's sync
/// status (`sync::*`) and how long nothing was heard, as one word.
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
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Typed {
    /// As the token writes it ("0.1000"); for a token whose places are
    /// not known (token 0), plainly ("0.1"). Empty while there is a problem.
    pub amount: String,
    /// The same, grouped: "1,000.5000".
    pub text: String,
    /// In the smallest unit, as digits; empty where the places are not known.
    pub units: String,
    /// The amount is zero. (It is still an amount: a command that moves
    /// funds refuses zero itself.)
    pub zero: bool,
    /// Why it is not an amount; empty: it is one.
    pub problem: String,
}

/// What an address of the wallet's asks for (`link`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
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
    /// follows (an `https` page of the site of the account the link is
    /// of: who is paid, the custodian, the app); empty: nowhere.
    pub back: String,
    /// The address named a place to go afterwards that is NOT followed.
    /// THE ADDRESS IT NAMED IS NOT IN THIS RECORD: whoever wrote the link
    /// chose that text, and no view shows it.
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

/// What an address of the wallet's is (`Linked::what`), with the address
/// each is read from; and two limits of what a link may name.
pub mod link {
    /// `/send?to=&token=&amount=&memo=`: each part kept if well formed.
    pub const SEND: &str = "send";
    /// `/invoice?to=&token=&amount=&memo=&return=`: all of the first three.
    pub const INVOICE: &str = "invoice";
    /// `/deposit?custodian=&kind=&token=&amount=&return=`: the custodian,
    /// the kind (16 to 255) and the token must be there.
    pub const DEPOSIT: &str = "deposit";
    /// `/withdraw?` with the same parts.
    pub const WITHDRAW: &str = "withdraw";
    /// `/permission-request?app=&token=&each=&total=&days=&user=&return=`.
    pub const PERMISSION: &str = "permission";
    /// The wallet's other pages, which open no form: `/` (the first
    /// screen: what the user holds), `/receive` (the account name to give
    /// to whoever pays), `/request` (making a `/send` link: `link_to`),
    /// `/history` (the activity of every token), `/token/<id>` (one token;
    /// by its label `/token?token=`), `/settings` (permissions given to apps),
    /// `/issuer` (the tokens the user owns).
    pub const HOME: &str = "home";
    /// `/receive`: see [`HOME`].
    pub const RECEIVE: &str = "receive";
    /// `/request`: see [`HOME`].
    pub const REQUEST: &str = "request";
    /// `/history`: see [`HOME`].
    pub const HISTORY: &str = "history";
    /// `/token/<id>`, `/token?token=`: see [`HOME`].
    pub const TOKEN: &str = "token";
    /// `/settings`: see [`HOME`].
    pub const SETTINGS: &str = "settings";
    /// `/issuer`: see [`HOME`].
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
    /// - ANYONE: `token`, `token_stats`, `find_token`, `to_units`,
    ///   `to_decimal` (what is public).
    /// The list is `callers::CALLERS` of the plugin.
    ///
    /// AMOUNTS are decimal text. An amount a command moves must be more
    /// than zero and have at most the token's places; otherwise it is
    /// refused with `Enter more than zero.`, `Enter a number with at most
    /// <n> decimal places.` (`Enter a whole number.` for a token with no
    /// places), or `A comma only groups thousands here: write 1,000.5 or
    /// 1000.5.` A MEMO is at most 80 bytes (`A memo may be at most 80
    /// bytes`). A token that does not exist is `There is no token <id>`.
    ///
    /// A COMMAND (a method that answers a [`Receipt`]) records a
    /// [`Request`] (event `request_changed`), submits ONE transaction,
    /// and answers when the transaction was applied, or fails with the
    /// reason; the request is then written again with its outcome (a
    /// second `request_changed`). What the command changed arrives
    /// afterwards as events of the block it is in.
    pub trait Api = "tokens" {
        /// From the broker, once, first: who is signed in, the name this
        /// plugin is deployed under, the network. The plugin reads none
        /// of the three arguments (`user`: the account; `service`: this
        /// plugin's app name; `chain`: the network's id): the runtime
        /// keeps them. What the plugin does on it: it starts, once, the
        /// task that subscribes to the token service and keeps its tables
        /// current. Only the host may call: anybody else is refused with
        /// `only the broker signs a plugin in`.
        fn login(user: String, service: String, chain: String);

        // ---- reads ----
        /// Who, as of which block, how many of what. Waits for the first
        /// answer from the node; where the node refused the wallet's
        /// query it answers at once, with `status` `failed` and the
        /// node's word in `reason`. Anyone may call. Nothing is asked of
        /// the node.
        fn summary() -> Summary;
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): the title
        /// "Wallet", the first two balances ("and more" where there are
        /// more), and how many transfers wait for the user. For the
        /// landing page's plugin acting for the landing page, nobody else.
        fn card() -> psibase_client_plugin::card::Card;
        /// The user's balances by token number, each with its token's
        /// details. `page`: which rows (`first` + `after`, or `last` +
        /// `before`; at most 100). The first rows come from the plugin's
        /// tables, kept current by events; where the user has more, the
        /// last page says `has_next_page`, and the pages after it are
        /// read from the node, forward only (otherwise refused: "past the
        /// first rows a list is read forward: `first` and `after`"), one
        /// query a call, and are not kept current. Waits for the first answer. Anyone may
        /// call.
        fn balances(page: Page) -> Connection<BalanceLine>;
        /// Transfers that wait, either way: those sent to the user
        /// (`incoming` true) and those the user sent (`incoming` false).
        /// `page` and paging as `balances`. Waits for the first answer.
        /// Anyone may call.
        fn waiting(page: Page) -> Connection<PendingTransfer>;
        /// What accounts hold for the user (the user is the beneficiary),
        /// other than transfers that wait; the user's own sub-accounts
        /// are among them. `page` and paging as `balances`. Waits for the
        /// first answer. Anyone may call.
        fn held_for_me(page: Page) -> Connection<Held>;
        /// One token's public details by its number `id`: from the
        /// plugin's tables where the wallet mentions the token, otherwise
        /// asked of the node (and not kept). Nothing for a token that
        /// does not exist. Anyone may call.
        fn token(id: u32) -> Option<TokenInfo>;
        /// A token's PUBLIC TOTALS, read now (they change with every
        /// transfer, and no event says each change): how much it is
        /// used. `id`: the token's number. Nothing for a token that is
        /// not there. One query of the node. Anyone may call.
        fn token_stats(id: u32) -> Option<TokenStats>;
        /// A token by what a person types (`name`): what it is called
        /// ([`TokenInfo::label`]: "psi", "mybank.usd-savings",
        /// "alice.#3") or its number ("3", "#3"); letters in either
        /// case. One word is the token of that name issued by the
        /// account of that name. Nothing where no token has that name.
        /// Text that has neither form is refused with `That is not a
        /// token. Write what it is called, like psi or alice.gold, or its
        /// number.`; the number 0 with `There is no token 0`; a number
        /// written with an account that is not its issuer with
        /// `bob.#3 is not a token: token 3 is alice.gold.` Anyone may
        /// call.
        fn find_token(name: String) -> Option<TokenInfo>;
        /// A COMPILED QUERY of the token service (pql: the body a client
        /// would post to the service's `/pql`), answered with the bytes
        /// the service answers it with. From the plugin's own memory, with
        /// nothing asked of the node, when everything the query selects is
        /// held there (the account's rows and the details of tokens the
        /// plugin has read, kept current by the service's events); if
        /// anything it selects is not, the WHOLE query is sent to the
        /// service, and what it showed to be missing is read into the
        /// plugin's memory. `query`: the compiled query's bytes. Own view.
        fn pql(query: Vec<u8>) -> Vec<u8>;

        /// A LIVE QUERY of the wallet's own view: `query` is the bytes of
        /// a query prepared against the schema this plugin publishes
        /// ([`live::SCHEMA`]); it is answered at once and again whenever
        /// what it selects changed, for as long as the view keeps it open
        /// ([`live`]). It asks the user nothing, ever. Only the wallet's
        /// own view may open one.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// The tokens the user issues: those it created (a token's issuer
        /// never changes), by number. `page`: as `balances` (the first
        /// page from the plugin's table, the rest from the node, forward
        /// only). Own view; another app's plugin asks with
        /// `issued_by_user`.
        fn issued_tokens(page: Page) -> Connection<TokenInfo>;
        /// Where the user stands with `token`: accepted or not, and what
        /// its issuer recorded for them. One query of the node. Own view,
        /// signed in. (It was `acceptance`, which is now the one fact
        /// other apps' plugins are told, below.)
        fn acceptance_state(token: u32) -> Acceptance;
        /// The user's history, newest first (`page`: `first` + `after`
        /// only; otherwise refused: "history is read from the newest
        /// back: `first` and `after`"), of one token or (`token` 0) of
        /// all. What the
        /// user's own fuel was used for is left out. Read from the node's
        /// index for the block the tables are at: the connection's
        /// `block` is the block it was read at, never older than what
        /// `summary` says. Empty where nobody is signed in. Anyone may
        /// call.
        fn history(token: u32, page: Page) -> Connection<Activity>;
        /// The standing permissions the user gave, by app and token: those
        /// for payments to the app's own balance (`allow`,
        /// `request_permission`). `page`: any page of the device's table.
        /// Nothing is asked of the chain: a permission is kept on this
        /// device. Own view.
        fn permissions(page: Page) -> Connection<StandingPermission>;
        /// Commands, newest first: every [`Request`] this instance of the
        /// plugin recorded. `page`: any page. Anyone may call.
        fn requests(page: Page) -> Connection<Request>;
        /// The display name and picture of an account, for showing beside
        /// its name. Asked of PROFILES' plugin, which decides whether the
        /// wallet may read profiles and asks the user the first time (the
        /// client draws that question). Refused: this fails with the kind
        /// `declined`, and a view shows the plain account name. One
        /// account a call: a view asks for the accounts it shows, as it
        /// shows them, never for a list. `account`: the account's name.
        /// Own view.
        fn profile_of(account: String) -> Option<Person>;

        // ---- display-ready: the same words in every view ----
        /// The head of the first screen: how many tokens, what waits, one
        /// transfer to decide (the last in key order), and the liveness
        /// line. From what
        /// the plugin holds. Where nobody is signed in it says so
        /// (`empty`). Own view.
        fn home() -> Home;
        /// The user's accounts, in groups: their own first (each listed
        /// balance, then that token's sub-accounts), then what each keeper
        /// holds for them. `token` 0: of every token. Listed are the
        /// tokens the user has some of or chose to accept, and any other
        /// of which something waits or is held for them. Of what the
        /// plugin holds (the first page of each of the user's lists): a
        /// last page with more to follow at the node says so
        /// (`has_next_page` with nothing after it is read with `balances`
        /// and `held_for_me`). `page`: any page of these rows. Own view.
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
        /// and after its own commands. Own view, signed in.
        fn groups(token: u32, fuel: Option<FuelSaid>, rows: u32) -> Groups;
        /// The user's tokens, each with the three figures of its groups:
        /// from what the plugin holds (the first page of each of the
        /// user's lists, kept current by events). Listed are the tokens
        /// `accounts` lists. `fuel`: as `groups`. `page`: any page of
        /// these rows, which are in the order of the tokens' numbers.
        /// Own view.
        fn figures(fuel: Option<FuelSaid>, page: Page) -> Connection<TokenFigures>;
        /// The transfers that wait, either way, each with its words and
        /// what can be done (`waiting` with `shown`). `page`: as
        /// `waiting`. `from_now_on`: the rows may offer "Always accept
        /// <token>". Own view.
        fn waiting_rows(page: Page, from_now_on: bool) -> Connection<WaitingRow>;
        /// The user's movements as sentences, newest first (`page`:
        /// `first` + `after`): of every token (`token` 0) or one; of
        /// everything or of one account (`address`: the rows of a page
        /// of the history that touch it, so a page may be short or empty
        /// with more to follow). Nothing else is left out: a movement of
        /// the user's fuel is a row as any other. Own view.
        fn activity(token: u32, address: Option<Address>, page: Page) -> Connection<ActivityRow>;
        // ---- reads the wallet's own pages make (its own view only) ----
        /// A token's WHOLE history, newest first (`page`: `first` +
        /// `after`), for its issuer where the token lets its issuer see
        /// all AND keeps a record of its transfers; the service refuses
        /// anyone else. A token that keeps no record (its setting is off:
        /// `TokenInfo::keeps_history`) is answered `kept` false and no
        /// rows, without the node being asked. The record has the
        /// transfers made while it was on. Own view.
        fn token_history(token: u32, page: Page) -> TokenHistory;
        /// The movements in and out of ONE `address` of a token, newest
        /// first (`page`: `first` + `after`), for one of its two
        /// accounts. `token` 0 is refused with `an address's history is
        /// of one token`. Own view.
        fn address_history(token: u32, address: Address, page: Page) -> Connection<Activity>;
        /// What is at `address` of `token` now: for its two accounts, and
        /// the issuer of a token that lets its issuer see all (or whose
        /// balances its issuer keeps: the issuer's contract answers). One
        /// query of the node. An address that is no address (the unissued
        /// or retired address, a tag without a type) is refused with
        /// `Query failed: not an address`. Own view.
        fn address_at(token: u32, address: Address) -> AddressState;
        /// A page of the accounts that accepted `token`, with what each
        /// holds, for its issuer where the token lets its issuer see all.
        /// `first`: how many rows. `after`: the `next` of the page
        /// before; empty for the first. Own view, signed in.
        fn holders(token: u32, first: u32, after: String) -> HolderPage;
        /// What the issuer of `token` recorded for `account` in advance:
        /// `standing::*`. The query service answers the record to
        /// `account` itself and to the token's issuer and refuses
        /// anybody else. The method is for the wallet's own view.
        fn holder(token: u32, account: String) -> String;
        /// What a command asks, and what is wrong with the draft as it
        /// is: the fields in order, each with its problem; the note and
        /// caution; whether the draft is `ready`. It sends nothing.
        /// `draft`: the command's kind (`draft::*`) and what was typed so
        /// far. Asked again whenever the draft changes. Own view.
        fn form(draft: Draft) -> Form;
        /// Does what the draft says: asks `form(draft)`, refuses with the
        /// form's problem where it has one (a field's as `<label>:
        /// <problem>`, a missing field as `<label> is missing.`), and
        /// otherwise gives the command of the draft's kind with the draft
        /// as the form completed it. The receipt is that command's; for a
        /// kind that needs no transaction (`watch`, `allow`, `revoke`,
        /// `revoke-payment`) it has
        /// only `text` and `names`. A kind it does not know is refused
        /// with `There is no form called "<kind>".`; `icon` with `An
        /// icon's file is the view's to read: it calls set_icon with the
        /// form's token and type.`. Own view.
        fn place(draft: Draft) -> Receipt;
        /// An amount as typed: ".1" and "0.1" are the same, a comma only
        /// groups thousands. `text`: what was typed. `token` 0: the
        /// places are not known (the amount is then read as a plain
        /// decimal and has no `units`). It never fails for what was
        /// typed: `Typed::problem` says what is wrong. Anyone may call.
        fn amount_typed(text: String, token: u32) -> Typed;
        /// Reads an address of the wallet's: `route` its path ("/send"),
        /// `query` what follows the `?`, `root` the network's host with
        /// its port as the view knows it (empty: no return is followed).
        /// It never fails: an address the wallet does not read answers
        /// `what` empty and the problem `That is not an address the
        /// wallet reads.` Nothing is asked of the node. Anyone may call.
        fn link(route: String, query: String, root: String) -> Linked;
        /// The address for a draft, path and query, for a view to put its
        /// own origin before: a request for payment (`send`:
        /// "/send?to=..."), or a keeper's page (`deposit`, `withdraw`).
        /// A token is written by its number where the draft has it. A
        /// draft of another kind is refused with `A link is made for a
        /// payment request, a deposit or a withdrawal.` Anyone may call.
        fn link_to(draft: Draft) -> String;
        /// `back` with what the user did written into it
        /// (`status=<status>`, replacing a `status` that is there, before
        /// any fragment): what a view navigates to. `back` is one `link`
        /// answered (`Linked::back`); `status` is a word such as `paid`,
        /// `declined`, `allowed`. Anyone may call.
        fn link_back(back: String, status: String) -> String;
        /// Whether the wallet is being kept current, in words: from what
        /// the host gave (the blocks its subscription brought and when)
        /// and this device's clock. Nothing is asked of the node. Anyone
        /// may call.
        fn liveness() -> Liveness;

        // ---- commands: one transaction each ----
        /// Sends `amount` of `token` from the user's balance to the
        /// balance of the account `to`, with `memo`. One action:
        /// `transfer(token, {user, user, 0}, {to, to, 0}, amount, memo,
        /// no data, flags, terms 0)`; `flags` is 2 (wait) where
        /// `require_ack` is set, else 0. Whether it lands or waits is the
        /// service's rule: it lands where the receiver accepts the token
        /// and `require_ack` is clear; it waits, held under the user,
        /// where the receiver asks or has not accepted the token or
        /// `require_ack` is set; it fails where the receiver rejects the
        /// token. `to` that is no account name is refused with `Not an
        /// account name: <to>`. Own view, signed in.
        fn send(token: u32, to: String, amount: String, memo: String, require_ack: bool) -> Receipt;
        /// THE RECEIVER ACCEPTS a transfer that waits for them: all of it
        /// moves into the user's balance. `creditor`: who sent it. `tag`:
        /// the transfer's tag (`PendingTransfer::tag`). `memo`: what the
        /// user says with it (empty for nothing).
        ///
        /// Each of these three (`accept`, `decline`, `cancel`) is a
        /// transfer of its own, out of the waiting transfer's temporary
        /// escrow, with the `memo` of whoever makes it: it is kept in
        /// both accounts' history beside what the sender said. Here:
        /// `transfer(token, {creditor, user, 1, tag}, {user, user, 0},
        /// the whole amount, memo, no data, 0, 0)`.
        /// (Where the user has not accepted the token itself, the
        /// service's `accept(token)` goes first in the same transaction:
        /// the first payment of a token is accepted with the token, or
        /// not at all.)
        ///
        /// The transfer must be one the plugin's tables hold; otherwise
        /// `no such transfer is waiting (it may have been accepted or
        /// taken back)`. A tag of 0: `Query failed: not a waiting
        /// transfer`. Own view, signed in.
        fn accept(token: u32, creditor: String, tag: u64, memo: String) -> Receipt;
        /// THE RECEIVER SENDS BACK a transfer that waits for them: all of
        /// it goes to its sender's balance. Arguments as `accept`. One
        /// action: `transfer(token, {creditor, user, 1, tag}, {creditor,
        /// creditor, 0}, the whole amount, memo, no data, 0, 0)`.
        /// Refusals as `accept`. Own view, signed in.
        fn decline(token: u32, creditor: String, tag: u64, memo: String) -> Receipt;
        /// THE SENDER TAKES BACK a transfer the user sent that still
        /// waits: all of it returns to the user's balance. `debitor`: who
        /// it was sent to. `tag`, `memo`: as `accept`. One action:
        /// `transfer(token, {user, debitor, 1, tag}, {user, user, 0}, the
        /// whole amount, memo, no data, 0, 0)`. Refusals as `accept`. Own
        /// view, signed in.
        fn cancel(token: u32, debitor: String, tag: u64, memo: String) -> Receipt;
        /// ACCEPTS THE TRANSFERS THAT WAIT FOR THE USER, IN ONE TRANSACTION:
        /// one transfer out of each waiting transfer's escrow into the
        /// user's balance, all applied or none. `token`: 0 for every
        /// token, else that token's only. Taken are the rows the plugin
        /// HOLDS (nothing is asked of the node), in the order `waiting`
        /// lists them, that are sent to the user, are not frozen and are of
        /// a token the user has accepted (the first payment of a token is
        /// accepted by itself, with the token's terms), at most
        /// [`ACCEPT_ALL_MOST`]: the rest stay listed. Refused where none
        /// is (`Nothing that waits for you can be accepted here now.`).
        /// Each taken row is `settling` until the events take it away;
        /// `escrow_changed` is emitted for each token when the marks are
        /// put on, and again if the transaction is not applied and they
        /// are taken off. Each action is `transfer(token, {sender, user,
        /// 1, tag}, {user, user, 0}, the whole amount, empty memo, no
        /// data, 0, 0)`. Own view, signed in.
        fn accept_all(token: u32) -> Receipt;
        /// THE APPROVAL of `accept_all(token)`: the form of the draft
        /// `accept-all`, whose title names how many transfers and the
        /// total of each token ("Accept 5 transfers: 12.5000 psi, 3 foo").
        /// A view shows it before it gives `accept_all`. It sends
        /// nothing. `token`: as `accept_all`. Own view.
        fn accept_all_form(token: u32) -> Form;
        /// Takes `amount` out of what `custodian` holds for the user
        /// under its type `kind` and the tag `tag` (0: the escrow
        /// without a tag), into the user's balance. One action:
        /// `transfer(token, {custodian, user, kind, tag}, {user, user,
        /// 0}, amount, empty memo, no data, 0, 0)`. Whether the user may
        /// take it out, and whether only whole, is the escrow's terms,
        /// which the service checks. Own view, signed in.
        fn withdraw(token: u32, custodian: String, kind: u8, tag: u64, amount: String) -> Receipt;
        /// Deposits `amount` from the user's balance into what
        /// `custodian` holds for the user under its type `kind` (the
        /// escrow without a tag), with `memo`. One action:
        /// `transfer(token, {user, user, 0}, {custodian, user, kind},
        /// amount, memo, no data, 0, terms)`. `terms` are the terms the
        /// deposit expects: the escrow's own as read from the node just
        /// before (else the custodian's offer), so that the service
        /// refuses the deposit if they changed in between; 0 (nothing
        /// stated) where the user is the custodian or the terms could not
        /// be read. A `kind` below 16 with another account as custodian
        /// is refused with `Query failed: <kind> is not a kind a
        /// custodian holds deposits under`. Own view, signed in.
        fn deposit(token: u32, custodian: String, kind: u8, amount: String, memo: String) -> Receipt;
        /// A deposit that `beneficiary`, not the user, will own: `amount`
        /// from the user's balance into what `custodian` holds for
        /// `beneficiary` under its type `kind` (no tag), with `memo`. One
        /// action: `transfer(token, {user, user, 0}, {custodian,
        /// beneficiary, kind}, amount, memo, no data, 0, 0)`: no terms
        /// are stated. Own view, signed in.
        fn deposit_for(token: u32, custodian: String, beneficiary: String, kind: u8, amount: String, memo: String) -> Receipt;
        /// Destroys `amount` of `token` from the user's balance, with
        /// `memo`: it goes to the token's retired address, which nothing
        /// leaves. One action: `burn(token, amount, memo)`. Own view,
        /// signed in.
        fn burn(token: u32, amount: String, memo: String) -> Receipt;
        /// Sets what happens to what OTHERS send to the user's balance of
        /// `token`. `state`: `state::*` ("ask", "accept", "reject");
        /// anything else is refused with `a token's state is ask, accept
        /// or reject`. One action: `setState(token, 0 | 1 | 2)` for ask,
        /// accept, reject. The service refuses it for an account that has
        /// not accepted the token. Own view, signed in.
        fn set_token_state(token: u32, state: String) -> Receipt;
        /// Accepting a token: the user agrees to its issuer's terms and
        /// holds a balance of it from then on. Once; not undone. One
        /// action: `accept(token)`. The service refuses it where the
        /// issuer rejected the account. Own view, signed in.
        fn accept_token(token: u32) -> Receipt;

        // ---- the issuer's ----
        /// A new token with `precision` decimal places (0 to 8; more is
        /// `A token may have at most 8 decimal places`), of which at most
        /// `max_issued` (a decimal amount with those places, more than
        /// zero) will ever exist. The user is its issuer, for good. One
        /// action: `create(precision, max_issued)`. The token's number
        /// comes with the block's events (`issued_changed`). Own view,
        /// signed in.
        fn create(precision: u8, max_issued: String) -> Receipt;
        /// `create`, saying whether the issuer may read every balance and
        /// transfer of the token (`issuer_sees_all`): given here or
        /// never, and never taken off. With it one action:
        /// `createWith(precision, max_issued, settings 16 (issuer sees
        /// all), may_proxy 0)`; without it `create(precision,
        /// max_issued)`. Own view, signed in.
        ///
        /// - `issuer_sees_all`: whether the token is created letting its
        ///   issuer read every balance and every transfer of it. Given here
        ///   or never.
        fn create_with(precision: u8, max_issued: String, issuer_sees_all: bool) -> Receipt;
        /// A NEW TOKEN WITH ITS NAME: `name` is what the user, its issuer,
        /// calls it (1 to 18 small letters, digits and hyphens, a letter
        /// first, no two hyphens together; capitals typed are read as
        /// small letters; unlike the name of every other token the user
        /// issues). The token is then called `<user>.<name>`, and
        /// `<name>` alone where it is the user's own account name. Given
        /// here it is there from the start; it is never changed. `precision`,
        /// `max_issued`, `issuer_sees_all`: as `create_with`. `may_proxy`
        /// as `create_proxied` (0: the token is never run by its issuer's
        /// contract; not 0: the issuer sees all whatever
        /// `issuer_sees_all` says). One action: `createNamed(precision,
        /// max_issued, settings, may_proxy, name)`. A name of another form
        /// is refused with `A token's name is 1 to 18 letters, digits
        /// and hyphens, starting with a letter, with no two hyphens
        /// together.`, and one of that form whose code does not fit 64
        /// bits with `That name is too long to store: a name is kept in
        /// 64 bits, and this one needs more. Try a shorter one.` Own
        /// view, signed in.
        fn create_named(name: String, precision: u8, max_issued: String, issuer_sees_all: bool, may_proxy: u8) -> Receipt;
        /// The user, a token's issuer, names a token it created without
        /// one: once, never changed (`create_named` for what a `name`
        /// is). One action: `setName(token, name)`. Own view,
        /// signed in.
        fn set_issuer_name(token: u32, name: String) -> Receipt;
        /// `create`, for a token its issuer's own service may come to
        /// run: `may_proxy` (`proxy::*` bits, not 0) are the groups of
        /// its actions the issuer may route there, given here or never.
        /// Such a token always lets its issuer see all and keeps the
        /// issuer's rights to take, to freeze and to cancel. One action:
        /// `createWith(precision, max_issued, settings 16, may_proxy)`.
        /// `may_proxy` 0, or with a bit above 8, is refused with `what a
        /// token may route to its issuer is some of: transfers, who may
        /// hold it, set-up, balances`. Own view, signed in.
        fn create_proxied(precision: u8, max_issued: String, may_proxy: u8) -> Receipt;
        /// The issuer approves `account` in advance of its accepting the
        /// token: it may then accept without the issuer's contract being
        /// asked (`holder` then answers `standing::APPROVED`). One action:
        /// `allowHolder(token, account)`. Own view, signed in; the service
        /// lets only the token's issuer, and refuses once the token is
        /// open to all.
        fn allow_holder(token: u32, account: String) -> Receipt;
        /// The issuer rejects `account` in advance: it may not accept the
        /// token (`standing::REJECTED`). What it already holds is not
        /// touched. One action: `denyHolder(token, account)`. Own view,
        /// signed in; issuer only; refused once the token is open to all.
        fn deny_holder(token: u32, account: String) -> Receipt;
        /// The issuer takes away what it recorded for `account`
        /// (`standing::NONE` from then on). One action:
        /// `forgetHolder(token, account)`. Own view, signed in; issuer
        /// only.
        fn forget_holder(token: u32, account: String) -> Receipt;
        /// The issuer issues `amount` of its token into its own balance,
        /// with `memo`: out of what may still be issued. One action:
        /// `mint(token, amount, memo)`. Own view, signed in; the service
        /// lets only the token's issuer.
        fn mint(token: u32, amount: String, memo: String) -> Receipt;
        /// The issuer's right to transfer from any address of its token
        /// (what was "recall"): `amount` out of `from`, to the token's
        /// retired address (`destroy`) or to the issuer's own balance,
        /// with `memo`. One action: `transfer(token, from, {user, user,
        /// 3} or {user, user, 0}, amount, memo, no data, 0, 0)`. Own
        /// view, signed in; the service lets only the issuer of a token
        /// that has not given the right up.
        fn take(token: u32, from: Address, amount: String, memo: String, destroy: bool) -> Receipt;
        /// The issuer freezes (`frozen` true) or unfreezes `address` of
        /// its token: while frozen, nothing arrives there and nothing
        /// leaves, for everybody but the issuer. One action:
        /// `freeze(token, address, frozen)`. Own view, signed in; the
        /// service lets only the issuer, and refuses to freeze once the
        /// token is unfreezable.
        fn freeze(token: u32, address: Address, frozen: bool) -> Receipt;
        /// ISSUER OVERRIDES. Which groups of the token's actions ask the
        /// issuer's service first from now on (`proxies`: `proxy::*`
        /// bits, within what the token may proxy; 0: none). One action:
        /// `setProxies(token, proxies)`. Own view, signed in.
        fn set_proxies(token: u32, proxies: u8) -> Receipt;
        /// The issuer gives up, for good, the right to route these
        /// `groups` (`proxy::*` bits) of the token's actions. One action:
        /// `giveUpProxy(token, groups)`. Own view, signed in.
        fn give_up_proxy(token: u32, groups: u8) -> Receipt;
        /// CANCELS THE ISSUANCE, for good: nothing of the token moves
        /// again and holders lose what they held; what is stored of it
        /// is removed by the issuer at once, by anyone after `days` (0
        /// to 30; more is `the deadline is 0 to 30 days`). One action:
        /// `cancel(token, days)`. Own view, signed in.
        fn cancel_token(token: u32, days: u8) -> Receipt;
        /// REMOVES WHAT IS STORED OF A CANCELLED TOKEN: the rows at
        /// `rows`, what the issuer recorded for `holders`, and with
        /// `record` the token itself (once no funds of it are left); at
        /// most 32 things, at least one (`one removal takes 1 to 32
        /// things`). For its issuer, and for anyone once the deadline has
        /// passed. The storage freed is refunded to whoever pays for the
        /// transaction. One action: `sweep(token, rows, no offers,
        /// holders, record)`. Own view, signed in.
        fn sweep(token: u32, rows: Vec<Address>, holders: Vec<String>, record: bool) -> Receipt;
        /// Sets or clears one of the token's settings. `flag`: `flag::*`;
        /// another word is refused with `a token's flag is: unrecallable,
        /// unfreezable, uncancellable, approves-holders, open-to-all`.
        /// One action, by the flag. `unrecallable`, `unfreezable`,
        /// `uncancellable`: rights the issuer gives up for good:
        /// `setTokenConf(token, the setting's bit: 1, 2 or 4)`.
        /// `approves-holders`: `setProxies(token, the token's proxies
        /// with the accept bit set or cleared)`. `open-to-all`:
        /// `giveUpProxy(token, 2)`. ONLY `approves-holders` IS EVER
        /// TURNED OFF (`enabled` false): for each of the other four it
        /// is refused, and nothing is sent, with `<flag> cannot be turned
        /// off again`. Own view, signed in.
        fn set_flag(token: u32, flag: String, enabled: bool) -> Receipt;
        /// THE ISSUER KEEPS A RECORD OF EVERY TRANSFER OF ITS TOKEN, from
        /// now on (`on` true), or stops keeping it (`on` false; what was
        /// recorded stays until it is 18 months old and is read again
        /// when the record is turned back on). Only for a token created
        /// to let its issuer see all; the service refuses any other, and
        /// anybody but the issuer, in its own words. One action:
        /// `setHistory(token, on)`. A kept record costs one more row for
        /// each transfer of the token, paid by whoever pays for that
        /// transfer. Own view, signed in.
        fn set_history(token: u32, on: bool) -> Receipt;
        /// The token's icon: the `image`'s bytes (in JSON, hex digits; a
        /// terminal view reads a file) and its type `mime`: "image/png",
        /// "image/jpeg" or "image/webp" (another is `An icon must be
        /// image/png, image/jpeg or image/webp, not <mime>`). At most 32
        /// KiB (`An icon may be at most 32 KiB`), and not empty (`The
        /// icon is empty`). The type is THIS PLUGIN'S RULE; the size is
        /// the token service's too, which asks the content store how
        /// large the file is. REFUSED BEFORE ANYTHING IS STORED where
        /// the user is not the token's issuer (`Only a token's issuer
        /// sets its icon: <token> is issued by @<issuer>.`) or the token
        /// is cancelled (`<token> is cancelled: its icon cannot be
        /// changed.`).
        ///
        /// THE IMAGE IS STORED IN THE CONTENT STORE (the Files app), in
        /// the wallet's folder of the user's own files, as
        /// `apps/tokens/icons/<token>` (`ipfs.apps.app_write`), in place
        /// of the image stored there before; then one action gives the
        /// token its handle (`setIcon(token, the 36 bytes of the stored
        /// file's content id)`). Two transactions: the Files app's, then
        /// this one. The first time, the Files app asks the user once to
        /// let the wallet keep files for them (1 MiB), and this call ends
        /// `needs-user` until they answer. WHERE THE TOKEN'S ACTION IS
        /// NOT APPLIED, THE USER'S FILES ARE PUT BACK AS THEY WERE: the
        /// image is taken out again (`app_remove`), or the image that was
        /// there before is written back; an outcome that is not known
        /// leaves the image. The image is the user's file: if they
        /// delete it from their files, the token shows no icon. Own
        /// view, signed in.
        fn set_icon(token: u32, image: Vec<u8>, mime: String) -> Receipt;
        /// Removes the token's icon. One action: `removeIcon(token)`.
        /// Once it is applied, the image is taken out of the user's files
        /// too (`apps/tokens/icons/<token>`), where the file there is
        /// still the image that was the icon; another file there is left
        /// alone. Own view, signed in.
        fn remove_icon(token: u32) -> Receipt;

        // ---- sub-accounts: the user's own, under names ----
        /// The user's sub-accounts. The service has no list of them alone:
        /// this is the list of what is held for the user with the others
        /// left out, so a page may be shorter than asked, or empty, and
        /// still have a next page; it never claims to be complete when it
        /// is not. `page`: as `held_for_me`. Own view, signed in.
        fn sub_accounts(page: Page) -> Connection<SubAccount>;
        /// The user's sub-accounts of ONE token: the service's own list
        /// of exactly those (what the user holds for themself of the
        /// token), read at the node a page at a time, forward (`page`:
        /// `first`, `after`; otherwise refused: "a token's sub-accounts
        /// are read forward: `first` and `after`"). Unlike `sub_accounts`, a page
        /// is as long as asked while there are rows, and nothing else is
        /// read to make it. Own view.
        fn sub_accounts_of(token: u32, page: Page) -> Connection<SubAccount>;
        /// Makes a sub-account of `token` called `name` and puts `amount`
        /// in it, in one transaction of two actions: `setOffer(token, 16
        /// or 17, terms)` (the offer for its type), then `transfer(token,
        /// {user, user, 0}, {user, user, 16 or 17, the name as a tag},
        /// amount, empty memo, no data, 0, 0)`. `keep_when_empty`: type
        /// 16, it stays at 0 when emptied (no action of the service
        /// removes it then); otherwise type 17, it is gone with its last
        /// unit. A `name` that cannot be a tag is refused with `a
        /// sub-account's name: <why>` ([`name_refusal`]). Own view,
        /// signed in.
        fn create_sub_account(token: u32, name: String, amount: String, keep_when_empty: bool) -> Receipt;
        /// From the user's balance into the sub-account `name` of
        /// `token`. One action: `transfer(token, {user, user, 0}, the
        /// sub-account, amount, empty memo, no data, 0, 0)`. A name the
        /// user has no sub-account under is refused with `you have no
        /// sub-account called <name>: make it first`. Own view, signed
        /// in.
        fn sub_deposit(token: u32, name: String, amount: String) -> Receipt;
        /// From the sub-account `name` of `token` back into the user's
        /// balance. One action: `transfer(token, the sub-account, {user,
        /// user, 0}, amount, empty memo, no data, 0, 0)`. Refusals as
        /// `sub_deposit`. Own view, signed in.
        ///
        /// - `token`: the number of the token moved from the sub-account
        ///   back into the user's balance.
        /// - `name`: the sub-account's name.
        /// - `amount`: how much to move.
        fn sub_withdraw(token: u32, name: String, amount: String) -> Receipt;
        /// From one of the user's sub-accounts (`from`, a name) to
        /// another (`to`). One action: `transfer(token, the one, the
        /// other, amount, empty memo, no data, 0, 0)`. The same one twice
        /// is refused with `from a sub-account to itself is no movement`;
        /// otherwise as `sub_deposit`. Own view, signed in.
        fn sub_move(token: u32, from: String, to: String, amount: String) -> Receipt;
        /// What the user, as a trustee, offers for escrows of a type of
        /// their own (tokens's `setOffer`). `kind`: the type, 16 or more
        /// (less is `a type of your own is 16 or more: the types below
        /// are the service's`). `terms`: the service's terms bits (1 the
        /// trustee withdraws, 2 the beneficiary withdraws, 4 strangers
        /// deposit, 32 kept at zero, 64 all or nothing); none: no offer.
        /// One action: `setOffer(token, kind, terms)`. Own view, signed
        /// in.
        fn set_offer(token: u32, kind: u8, terms: Option<u8>) -> Receipt;
        /// THE ONE RULE, for the wallet's own view: moves `amount` of
        /// `token` from one address to another, as the signed-in user,
        /// with `memo`. What the user may take from `from` and what
        /// happens at `to` are the service's to say: a withdrawal from
        /// what somebody holds for the user, a deposit into what the user
        /// holds for somebody, a release of it. One action:
        /// `transfer(token, from, to, amount, memo, no data, 0, 0)`. Own
        /// view, signed in.
        fn transfer(token: u32, from: Address, to: Address, amount: String, memo: String) -> Receipt;
        /// Places (`on`) or withdraws the user's own standing order on an
        /// `address` the user is the trustee or the beneficiary of
        /// (tokens's `setOrder`): while it is placed, every transfer out
        /// of that address emits an event that can be proven to another
        /// chain. It moves nothing. One action: `setOrder(token, address,
        /// on, no terms)`. Own view, signed in.
        fn set_order(token: u32, address: Address, on: bool) -> Receipt;
        /// Sets an escrow up before it is funded: the user, as its
        /// trustee, opens `{user, beneficiary, kind, tag}`, empty, on
        /// these `terms` and with the user's standing order (`order`
        /// false: the order is withdrawn again in the same transaction,
        /// which needs `kept_at_zero`, since an empty row with neither is
        /// not stored). Only a trustee opens an escrow in its own name.
        /// `kind`: 16 or more. `tag`: 0 for none. Actions:
        /// `setOrder(token, address, true, terms)`, and where `order` is
        /// false `setOrder(token, address, false, no terms)` after it.
        /// Refused before anything is sent: a kind below 16 (`Query
        /// failed: <kind> is not a kind of your own: those are 16 and
        /// up`), terms under which nobody withdraws (`Query failed:
        /// somebody has to be able to take the funds out: the trustee,
        /// the beneficiary, or both`), neither an order nor kept at zero
        /// (`Query failed: an empty escrow stays only if it is kept at
        /// zero or has your standing order: choose one`). Own view,
        /// signed in.
        fn set_up_escrow(token: u32, beneficiary: String, kind: u8, tag: u64, terms: EscrowTerms, order: bool) -> Receipt;
        /// Whether `custodian` would take a deposit of `token` from the
        /// signed-in user in its holding of type `kind` (16 and up), on
        /// what terms, and what it holds for them there now: one read at
        /// the node, of three keys (the offer, the escrow, the token),
        /// stamped with its block. For the wallet's own view, which says
        /// it before anything is moved. A type below 16 (the service's
        /// own) and the user as their own custodian are refused in words
        /// before anything is asked (`Query failed: <kind> is not a kind a
        /// custodian holds deposits under`; `Query failed: an account is
        /// not its own custodian`). Own view, signed in.
        fn custody(token: u32, custodian: String, kind: u8) -> CustodyTerms;

        // ---- on this device, no transaction ----
        /// Shows `token` though none is held (`on`), or stops showing it.
        /// Kept on this device. Where the plugin holds the wallet, its
        /// tables are written out again: `token_changed` for a token that
        /// came into them, then `synced`. A token that does not exist is
        /// refused when `on` (`There is no token <id>`). Own view.
        fn watch(token: u32, on: bool);
        /// Lets `app` take up to `each` per payment and `total` in any
        /// `days` days of `token`, into the app's own balance (`pay`).
        /// Given again, the limits replace the old and what was taken
        /// stays counted. Limits that make no sense (`each` zero, `total`
        /// less than `each`, `days` not 1 to 366) are refused with `Not
        /// limits a permission can have: one payment more than nothing,
        /// the total at least one payment, over 1 to 366 days`; the
        /// wallet itself as `app` with `An app has no permission from
        /// itself`; a 65th permission with `Too many apps have a
        /// permission on this browser. Take one back first.` Emits
        /// `permission_changed`. The permission is the plugin's own row:
        /// nobody else keeps a note of it. Own view, signed in.
        fn allow(app: String, token: u32, each: String, total: String, days: u32);
        /// Takes back the permission `allow` gave `app` for `token`.
        /// Where there is none it still succeeds. Emits
        /// `permission_changed`. Own view.
        fn revoke(app: String, token: u32);
        /// The standing permissions given on payment requests: each for
        /// one app, one token and ONE DESTINATION (`to`). `page`: any
        /// page of the device's table. Own view.
        fn payment_permissions(page: Page) -> Connection<StandingPermission>;
        /// Takes back the permission of `app` for `token` to the
        /// destination `to`. Emits `permission_changed`; failure as
        /// `revoke`. Own view.
        fn revoke_payment(app: String, token: u32, to: Address);
        /// What other apps asked that waits for the user (and decisions
        /// the asking app has not heard yet), of the signed-in account
        /// only. A request found past its time is written `expired` here
        /// (`decisions_changed`). `page`: any page of the device's table.
        /// Own view.
        fn decisions(page: Page) -> Connection<Asking>;
        /// One request by its `id`, for the wallet's OWN view (the stamped
        /// sender a view and the stamped origin this app) and nobody
        /// else: everybody else is refused in the same words whatever the
        /// id (`a decision is given in the wallet's own view`). An id
        /// nothing can be decided or shown under here (never asked, used,
        /// expired, withdrawn, another account's): the ONE failure
        /// [`NO_REQUEST`], `no-request: there is no such request to
        /// decide here`.
        fn request(id: String) -> Requested;
        /// The user's decision of the request `id`, given in the wallet's
        /// own view and nowhere else: `allow` true approves it as asked,
        /// false declines it. A payment is approved or declined AS
        /// ASKED: the approval covers exactly the recorded request, once,
        /// and is used up when the asker asks again. A request for a
        /// standing permission that is allowed gives the permission with
        /// the limits asked. A request to read (`balances`) writes the
        /// answer down either way and is done with. A request to accept
        /// a token (`accept`) is approved or declined as asked, like a
        /// payment. Answers where to go
        /// back. Callers and ids as `request`; a request decided already
        /// is the failure `decided: that request was decided already`.
        /// Emits `decisions_changed` (and `permission_changed` where a
        /// permission is given). No transaction.
        fn decide(id: String, allow: bool) -> Back;
        /// Approves the request `id`, and lets the asker do the like in
        /// future without asking, within limits that are the USER's
        /// (`each`, `total`, `days`), whatever the app asked (what it
        /// named is a proposal the view shows; the user may give less or
        /// more, within the wallet's own limits for any permission). For
        /// a request for a standing permission (`request_permission`):
        /// the permission is given to the asking app for that token. For
        /// a PAYMENT: this payment is approved as asked, and a permission
        /// is given to the asking app for that token TO THAT DESTINATION;
        /// refused where a plugin sent the request for another app's
        /// view, and where the payment is not from the user's balance
        /// (each: "this one is approved once or declined"). Any other
        /// kind: `that request is not for a standing permission`. Limits
        /// that are refused decide nothing. Callers and ids as `decide`.
        fn decide_standing(id: String, each: String, total: String, days: u32) -> Back;
        /// For the app that asked: withdraws its own request `id` that
        /// still waits. Its state is `overtaken`; it can no longer be
        /// allowed. Anybody else, and an id that is not there, is refused
        /// (`not-the-asker: only the app that asked withdraws a request,
        /// and this is not one of yours`); one past its time with
        /// `expired: that request was not decided in time`; one decided
        /// or withdrawn with `decided: that request is not waiting any
        /// more`. Emits `decisions_changed`. Another app's plugin, signed
        /// in.
        fn cancel_request(id: String);
        /// The apps the signed-in user decided about reading their
        /// balances (the read grant), allowed or refused. `page`: any
        /// page of the device's table. Own view.
        fn readers(page: Page) -> Connection<BalanceReader>;
        /// Forgets the user's answer about `app` reading their balances:
        /// the app reads nothing more, and is asked about again when it
        /// next asks. Emits `decisions_changed`. Own view.
        fn forget_reader(app: String);

        // ---- for other apps' plugins (the sender is not this app) ----
        //
        // THE READ GRANT (`../../APP-READ-GRANT.md`): the user lets an app
        // read, on this device, their balances, what waits for them to
        // accept, and which tokens they have accepted or rejected. One
        // grant for a user and an app, asked for with `request_read`,
        // decided once in the wallet's own view, kept on this device,
        // taken back in the wallet. The six reads
        // below (`acceptance`, `acceptances`, `balances_of_user`,
        // `issued_by_user`, `balance_of_user`, `sources_of_user`) answer
        // only under it; without it each fails with the kind
        // `read::NOT_GRANTED` ("not-granted"), whether the user was never
        // asked or said no, and nobody is asked.

        /// Asks the user to let the calling app read their balances, what
        /// waits for them to accept, and which tokens they have accepted
        /// or rejected. `read::GRANTED` or `read::REFUSED` once the user
        /// has decided (and from then on, without asking again, until the
        /// wallet forgets the answer). Until then: the failure
        /// `needs-user`; the wallet's own view is brought forward with the
        /// question, and the call is delivered again when it is answered.
        /// Only the app the user is in asks: a plugin that app called on
        /// the way is refused. Another app's plugin, signed in.
        fn request_read() -> String;
        /// Whether the user has accepted `token`: `accepted::NONE`,
        /// `ACCEPTED` or `REJECTED` ("none", "accepted", "rejected"). Read
        /// as the account reads its own state (its own balance's row).
        /// What the token's issuer recorded for the user is not said.
        /// Under the grant, since token numbers can be tried one by one.
        /// Another app's plugin, signed in.
        fn acceptance(token: u32) -> String;
        /// The tokens the user has accepted, by number, each `ACCEPTED`
        /// or `REJECTED`: from the wallet's tables, so as far as the
        /// user's first hundred lines go (`summary().more_balances`).
        /// `page`: any page of those lines; a page may be shorter than
        /// asked, since lines of tokens not accepted are left out. Under
        /// the read grant. Another app's plugin, signed in.
        fn acceptances(page: Page) -> Connection<AcceptanceOf>;
        /// The user's OWN balances (what each can spend), by token
        /// number: one line per row of the plugin's balance table, a line
        /// with amount zero included. What others hold for the user is
        /// not in the amounts (each trustee knows its own), and neither
        /// is what waits for the user to accept (`balance_of_user` says
        /// that, for one token). `page`: any page of the wallet's
        /// tables (the user's first hundred lines). Under the read grant.
        /// Another app's plugin, signed in.
        fn balances_of_user(page: Page) -> Connection<UserBalance>;
        /// The tokens the user CREATED (its issuer is the user, for
        /// good), with what each is called: for a page that offers a
        /// choice among them instead of a number to type. `page`: as
        /// `issued_tokens`. Under the read grant. (That an account
        /// created a token is public on the chain; which account a page
        /// is looking at is what the grant is for.) Another app's plugin,
        /// signed in.
        fn issued_by_user(page: Page) -> Connection<TokenInfo>;
        /// One of the user's balances, by its `token`, under the read
        /// grant. `units` is the amount in the smallest unit,
        /// `text` the same with the token's precision. From the wallet's
        /// tables where the token is there, otherwise one read of the
        /// node by the record's key. `waiting`: what waits for the user
        /// to accept of the token (`OneBalance.waiting`), from the
        /// wallet's tables alone. Another app's plugin, signed in.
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
        /// `request_payment` is still the user's to decide. Another app's
        /// plugin, signed in.
        fn sources_of_user(token: u32) -> Vec<Source>;
        /// A payment of `amount` of `token` to the calling app's own
        /// account under the standing permission the user gave it, with
        /// `memo`. Nobody is asked: the permission is the check.
        /// `expected_user` is who the app believes is signed in; where
        /// that is not the signed-in account, or the caller is not the
        /// app the user is in, it is refused with `A payment is taken by
        /// the app the user is in, from the account its page showed`. No
        /// permission: `<app> has no permission to take payments in this
        /// token. It asks for one at the wallet.` Over a limit: `One
        /// payment may be at most <each>`, `More than is left of what the
        /// app may take for now: <left>`. The payment is counted BEFORE
        /// it is sent and stays counted whatever becomes of it
        /// (`permission_changed`). One action: `transfer(token, {user,
        /// user, 0}, {app, app, 0}, amount, memo, no data, 0, 0)`. The
        /// receipt has no `text`. Another app's plugin, signed in.
        fn pay(token: u32, amount: String, memo: String, expected_user: String) -> Receipt;
        /// The calling app's own permission for `token` (the one `pay`
        /// takes under), if it has one. Another app's plugin.
        fn my_permission(token: u32) -> Option<StandingPermission>;
        /// The calling app gives up its permissions for `token`: the one
        /// `pay` takes under, and those it has for a destination. Emits
        /// `permission_changed`; failure as `revoke`. Another app's
        /// plugin.
        fn give_up(token: u32);
        /// The calling app asks the user for a standing permission for
        /// `token`. The wallet's own view explains the limits and takes
        /// the decision: until then the answer is the failure
        /// `needs-user` (as `request_read`'s). True if it was given,
        /// false if declined (and false, without asking, for the rest of
        /// this instance's life once the user declined).
        /// The limits named here (`each`, `total`, `days`) are a
        /// PROPOSAL: the user sets the limits of what is given, less or
        /// more (read them with `my_permission`). Limits that could not
        /// be given are refused before the user is asked. Only the app
        /// the user is in asks. Another app's plugin, signed in.
        ///
        /// - `each`, `total`, `days`: the proposed limits, as in `allow`.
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
        /// ITS OWN action to `tx` (`transfer(token, from, to, amount,
        /// memo, no data, 0, 0)`) and answers true when a standing
        /// permission covers it or the user approved exactly this request;
        /// false when the user declined it (for this request only: do not
        /// ask again unasked). Otherwise the request is recorded, the
        /// wallet's own view is asked for, and the answer is the failure
        /// `needs-user` with the request's id: ask again, the same, when
        /// the user is back. Nothing is submitted here. A request waits
        /// at most [`PAYMENT_WITHIN`] seconds; at most [`MAX_WAITING`] of
        /// one app wait for one user.
        ///
        /// Out of what an app holds for the user (a type of 16 or more,
        /// held by another account) only that app may ask, only into the
        /// user's own balance, and never with `standing`.
        ///
        /// `back`: where the user returns after deciding, for a host that
        /// does not return by itself: a PATH on the asking app's own origin
        /// (it begins with `/`, at most [`MAX_BACK`] characters); empty
        /// where there is no address. The view that started the request
        /// knows which; a plugin passes it on. Another app's plugin,
        /// signed in.
        fn request_payment(tx: u64, token: u32, amount: String, from: Address, to: Address, memo: String, standing: Option<Limits>, back: String) -> bool;
        /// THE SEVERAL TRANSFERS OF ONE ACTION, UNDER ONE QUESTION
        /// (gofractally/psibase#3230): the calling app asks the wallet to
        /// make every transfer of `payments` (2 to [`MAX_TOGETHER`]) as
        /// part of the transaction `tx` the caller opened. The user is
        /// asked ONCE, in the wallet's own view, which lists each
        /// transfer; the answer is for all of them or for none.
        ///
        /// Each transfer is held to the rules of `request_payment` (the
        /// user's own tokens; out of what an app holds for the user only
        /// that app, into the user's own balance), and who asks is the
        /// broker's word. True: the user approved EXACTLY THIS SET (the
        /// same transfers in the same order), once; the wallet has added
        /// its own `transfer` actions to `tx` in that order, and the
        /// approval is used up. False: the user declined, for this request
        /// only. Otherwise ONE request is recorded, the wallet's own view
        /// is asked for, and the answer is the failure `needs-user` with
        /// the request's id: ask again, the same, when the user is back.
        /// The bounds of `request_payment` hold ([`PAYMENT_WITHIN`],
        /// [`MAX_WAITING`]: a set waits as one request).
        ///
        /// A set is approved as asked, once: no standing permission is
        /// asked for with it, and none answers for it (a standing
        /// permission is for one token and one destination:
        /// `request_payment`). `back`: as there. Another app's plugin,
        /// signed in.
        fn request_payments(tx: u64, payments: Vec<Payment>, back: String) -> bool;
        /// `amount` (decimal text; zero is an amount here) of `token` in
        /// the token's smallest unit. Anyone may call.
        fn to_units(token: u32, amount: String) -> u64;
        /// `units` of the token's smallest unit as decimal text with the
        /// token's places. Anyone may call.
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
        /// with its id, as `request_payment`'s. `back`: as there. Another
        /// app's plugin, signed in.
        fn accept_into(tx: u64, token: u32, back: String) -> String;
        /// For the network's resource app (`vserver`) only: adds, to the
        /// transaction `tx`, a deposit of the user's into their FUEL (what
        /// the resource service holds for them, under its own kind): at most
        /// `at_most_units` (the smallest unit, as digits), and no more
        /// than the user has, so that a
        /// refill the user cannot afford in full never fails the
        /// transaction it travels with. Answers how much was added, in
        /// the smallest unit, as digits; "0": nothing was added. Nobody is
        /// asked: the user's auto-fill setting on the device is their word,
        /// and the resource app's plugin acts on it. The action:
        /// `transfer(token, {user, user, 0}, {vserver, user, the fuel
        /// kind}, units, memo, no data, 0, 0)`. Any other caller is
        /// refused with `fuel is refilled by the network's resource app
        /// only`.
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
        /// THE SIGNED-IN ACCOUNT'S TRANSFERS THE ASKING APP TOOK PART IN:
        /// the entries of the account's own history that are transfers in
        /// which the app whose plugin asks is the trustee or the
        /// beneficiary of the address the funds left or of the one they
        /// went to (a deposit with an exchange, a take-out, a payout, a
        /// move between two of the app's rows), newest first, each as the
        /// log holds it ([`AppTransfer`]). Nothing of the account's other
        /// transfers, and no entry that is not a transfer.
        ///
        /// For another app's plugin, WITH NO GRANT AND NO QUESTION, and
        /// whichever page began the chain of calls, as `held_by_app`:
        /// WHICH app is not an argument, it is the sender the broker
        /// stamps on the call. The token service answers every transfer
        /// to each of its parties' own accounts (`transfersOf`), so the
        /// app's plugin is told nothing its own account cannot read. So
        /// there is no way to ask this about another app, or about the
        /// person's other transfers: those are the wallet's own view's
        /// (`history`).
        ///
        /// Read from the account's history at the node, a page at a time,
        /// forward only: of the `page.first` entries (at most 100) after
        /// `page.after` (none: from the newest). THE SERVICE'S LIST TAKES
        /// NO FILTER: the app's transfers are kept from the page read, so
        /// an answer can hold fewer than `page.first` entries, or none,
        /// with `page_info.has_next_page` true where older entries were
        /// not read. An entry's cursor is its number in the account's
        /// history, as decimal digits (the cursors of `history`);
        /// `page_info.end_cursor` is the last entry READ, which can be
        /// past the last one answered: give it as the next `page.after`.
        /// `token` 0 is every token. The log keeps an entry 18 months.
        /// Fails `not-signed-in` with nobody signed in.
        fn transfers_with_app(token: u32, page: Page) -> Connection<AppTransfer>;

        // ---- the person's own list: on this device, no transaction ----
        // (gofractally/psibase#2848. What these keep is one row of the
        // plugin's kept tables, by the NUMBER of the signed-in account:
        // nothing of it is on chain and nothing of it is sent to anybody.
        // Each answers when the row is written; the open live queries
        // that select `tokenList` or `ownNames` are answered again.)
        /// Gives `token` a name of the person's own (`name`: at most 24
        /// characters, spaces around it dropped), or takes the name away
        /// (`name` empty). The name is shown first where the wallet lists
        /// the person's tokens, always with the token's unique name
        /// beside it. Refused in words: a name that is longer (`A name of
        /// your own is at most 24 characters.`) or holds a character
        /// that is not written (`A name of your own is one line of
        /// text.`), a token that does not exist (`There is no token
        /// <id>`), a 501st name (`You have named 500 tokens on this
        /// device: take a name away first.`). Own view, signed in.
        fn name_token(token: u32, name: String);
        /// Moves `token` in the person's order of their tokens: to just
        /// before `beside`, or (`after`) to just after it. Both are
        /// tokens the wallet lists for the person, and not the same one:
        /// anything else is refused (`That token is not in your list.`).
        /// A token the person never moved is listed after those they
        /// did, by its number. Own view, signed in.
        fn move_token(token: u32, beside: u32, after: bool);
        /// Moves the group of `issuer`'s tokens one place up, or (`down`)
        /// one place down, in the list grouped by issuer; at the end it
        /// would leave, nothing moves. `issuer`: the account as a row of
        /// the list gave it; it is held by its number. An account that
        /// issues none of the listed tokens is refused (`None of your
        /// tokens is issued by that account.`). Own view, signed in.
        fn move_issuer(issuer: String, down: bool);
        /// Groups the person's list by issuer (`on`), or lists every
        /// token in the one order again. Own view, signed in.
        fn group_by_issuer(on: bool);
        /// Folds the group of `issuer`'s tokens away (`folded`), or opens
        /// it again. `issuer` as for `move_issuer`. Own view, signed in.
        fn fold_issuer(issuer: String, folded: bool);
    }
}

/// The events of the wallet's plugin: the interface `tokens.events`.
pub mod events {
    use super::*;
    interface! {
        /// What the plugin tells its views. A view applies an event to the
        /// page it shows, or asks for that page again.
        ///
        /// The plugin's tables are brought up to a block in one step, and
        /// the events of that step come in this order: `history_changed`
        /// (if a movement that names the user was taken), `token_changed`
        /// for each token, `balance_changed` for each balance,
        /// `escrow_changed` for each token, then `synced(block)` last.
        /// A `notice` for a block comes before that step. The other
        /// events have no fixed place among these.
        pub trait Api = "tokens.events" {
            /// The tables are current as of `block`: every change of that
            /// block was told before this. Sent after every block the
            /// subscription brings, also one that changed nothing.
            fn synced(block: u32);
            /// The tables are no longer kept current, and why (`reason`:
            /// the node's or the host's words); they are being read again.
            /// What they hold is still answered. Also sent, with the
            /// node's word, where the node refused the wallet's query.
            fn stale(reason: String);
            /// A balance appeared or changed (`balance`: the line as it is
            /// now); all its amounts 0: it is gone.
            fn balance_changed(balance: BalanceLine);
            /// A waiting transfer or an escrow of the token `token_id`
            /// appeared, changed or went; or the plugin put its pending
            /// mark (`settling`) on a waiting transfer or took it off.
            /// The event names the token only: a view reads the list
            /// again (`waiting`, `held_for_me`, `groups`).
            fn escrow_changed(token_id: u32);
            /// The details of a token the wallet mentions appeared or
            /// changed (`token`: as they are now): its totals, its
            /// name, its icon, a setting.
            fn token_changed(token: TokenInfo);
            /// A command was recorded, or its outcome is known
            /// (`request`: the row as it is now). Twice for every
            /// command: `asked`, then `confirmed` or `failed`.
            fn request_changed(request: Request);
            /// The tokens the user issues changed (the user created one,
            /// or one was removed), or one's details did. A view reads
            /// `issued_tokens` again.
            fn issued_changed();
            /// The wallet took a movement that names the user (or was read
            /// anew): a page of history a view shows is to be read again.
            /// A change of a figure alone does not say this. `since`: the
            /// block the wallet was read at. `moves`: how many movements
            /// that name the user it has taken since then.
            fn history_changed(since: u32, moves: u32);
            /// A standing permission of `app` for the token `token_id`
            /// was given, changed, used or taken back.
            fn permission_changed(app: String, token_id: u32);
            /// What waits for the user's decision changed: a request of
            /// another app appeared, was decided, withdrawn, used up or
            /// found expired, or an answer about reading was forgotten.
            fn decisions_changed();
            /// Read at `block`, and the node sends no events now: what is
            /// shown is a snapshot until it does. `reason`: the node's
            /// word.
            fn answered(block: u32, reason: String);
            /// Something happened that the user would want to know of even
            /// when the wallet is not what they are looking at, in words
            /// (`text`): what somebody else did, followed by the memo
            /// where there is one, as in "You received 2.5000 psi from
            /// bob: hi". A client shows it on its frame when this app is
            /// in the background. It changes nothing a view shows.
            fn notice(text: String);
            /// The liveness changed its state (news stopped, came back, the
            /// stream ended): the new line. Not sent for every block.
            fn liveness_changed(liveness: Liveness);
        }
    }
}

#[cfg(test)]
mod tag_tests {
    use super::*;

    #[test]
    fn several_things_are_named_with_commas_and_one_and() {
        let of = |items: &[&str]| listed(&items.iter().map(|i| i.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&[]), "");
        assert_eq!(of(&["a"]), "a");
        assert_eq!(of(&["a", "b"]), "a and b");
        assert_eq!(of(&["a", "b", "c", "d"]), "a, b, c and d");
    }

    #[test]
    fn a_name_that_is_a_tag_is_the_names_64_bit_code_and_reads_back() {
        let savings = tag_of_name("savings").unwrap();
        // The code of a token's name: one coder for both.
        assert_eq!(savings, psio::compress_name::name_to_number("savings"));
        assert_ne!(savings, 0);
        assert_eq!(name_of_code(savings).as_deref(), Some("savings"));
        for name in ["a", "rent-2027", "holiday-fund", "x9"] {
            let tag = tag_of_name(name).unwrap();
            assert_eq!(name_of_code(tag).as_deref(), Some(name), "{name}");
        }
        // Two names are two tags.
        assert_ne!(
            tag_of_name("savings").unwrap(),
            tag_of_name("saving").unwrap()
        );
    }

    #[test]
    fn what_is_no_such_name_is_refused_in_words() {
        // Capitals, a space, another script, a digit or a hyphen first,
        // two hyphens together, nothing, 19 characters.
        for bad in [
            "Savings",
            "my savings",
            "épargne",
            "貯金",
            "1st",
            "-a",
            "a--b",
            "",
            "abcdefghijklmnopqrs",
            " a",
        ] {
            assert_eq!(tag_of_name(bad), Err(NOT_A_NAME.to_string()), "{bad:?}");
        }
        // The right shape, and a code that needs more than 64 bits.
        assert_eq!(
            tag_of_name("q9q9q9q9q9q9q9q9q9"),
            Err(NAME_TOO_LONG.to_string())
        );
        assert_eq!(name_refusal("savings"), None);
    }

    /// THE RULE OF HOW A TAG IS SHOWN. Many small numbers are some
    /// word's code; an app's numeric tag is never shown as that word.
    #[test]
    fn a_tag_is_a_name_only_at_the_users_own_sub_account_and_a_number_everywhere_else() {
        use sub_account::{KEPT, PASSING};
        // (The fault this guards: 3, 8 and 167 ARE names' codes.)
        assert_eq!(name_of_code(3).as_deref(), Some("ends5"));
        assert_eq!(name_of_code(8).as_deref(), Some("arerd"));
        assert_eq!(name_of_code(167).as_deref(), Some("ck"));
        // An exchange's market 3 (its own type 16, held for the user), an
        // escrow's ticket 8 (another's type), a waiting transfer's 167:
        // their numbers.
        assert_eq!(tag_text(3, 16, false), "3");
        assert_eq!(tag_text(8, 20, false), "8");
        assert_eq!(tag_text(167, 1, false), "167");
        assert_eq!(tag_name(3, 16, false), None);
        // The user's own pocket of a type that is not the wallet's: a number.
        assert_eq!(tag_text(8, 20, true), "8");
        assert_eq!(tag_text(8, 0, true), "8");
        // The user's own sub-account `rent`, of either of the wallet's types.
        let rent = tag_of_name("rent").unwrap();
        assert_eq!(tag_text(rent, KEPT, true), "rent");
        assert_eq!(tag_text(rent, PASSING, true), "rent");
        assert_eq!(tag_name(rent, KEPT, true).as_deref(), Some("rent"));
        // The same number at somebody else's address: a number.
        assert_eq!(tag_text(rent, KEPT, false), rent.to_string());
        // A sub-account whose tag is no name's code: its number.
        assert_eq!(name_of_code(1), None);
        assert_eq!(tag_text(1, KEPT, true), "1");
        assert_eq!(tag_name(1, KEPT, true), None);
        assert_eq!(
            tag_text(0xfeed_0000_0000_0007, KEPT, true),
            "18369338455114121223"
        );
        // No tag is shown as nothing, wherever.
        assert_eq!(tag_text(0, KEPT, true), "");
        assert_eq!(tag_text(0, 16, false), "");

        // By the address and who looks at it.
        let pocket = Address {
            trustee: "alice".into(),
            beneficiary: "alice".into(),
            kind: KEPT,
            tag: rent,
            name: String::new(),
        };
        assert_eq!(pocket.tag_text("alice"), "rent");
        assert_eq!(pocket.tag_text("bob"), rent.to_string());
        assert_eq!(pocket.clone().named_for("alice").name, "rent");
        assert_eq!(pocket.clone().named_for("bob").name, "");
        let market = Address {
            trustee: "exchange".into(),
            beneficiary: "alice".into(),
            kind: 16,
            tag: 3,
            name: String::new(),
        };
        assert_eq!(market.tag_text("alice"), "3");
        assert_eq!(market.tag_text("exchange"), "3");
        assert_eq!(
            market.clone().named_for("alice").words(),
            "what exchange holds for alice (type 16 tag 3)"
        );
    }

    #[test]
    fn a_tag_shown_is_typed_back_to_itself_as_a_name_or_as_a_number() {
        // No tag is 0 and is shown as nothing.
        assert_eq!(tag_of_text(""), Ok(0));
        let savings = tag_of_name("savings").unwrap();
        assert_eq!(tag_of_text("savings"), Ok(savings));
        assert_eq!(tag_of_text("1"), Ok(1));
        // Every tag, shown either way, is read back to itself.
        for tag in [
            1,
            3,
            7,
            8,
            167,
            255,
            savings,
            0xfeed_0000_0000_0007,
            u64::MAX - 1,
            u64::MAX,
        ] {
            for (kind, own) in [(sub_account::KEPT, true), (16, false), (1, false)] {
                assert_eq!(tag_of_text(&tag_text(tag, kind, own)), Ok(tag), "{tag}");
            }
        }
        // Not a tag: more than 64 bits hold, a leading zero, a sign, hex,
        // capitals.
        for bad in [
            "18446744073709551616",
            "007",
            "+1",
            "-1",
            "0x10",
            "Savings",
            "ff ff",
        ] {
            assert!(tag_of_text(bad).is_err(), "{bad}");
        }
        // (Digits are always the number: "0" is no tag.)
        assert_eq!(tag_of_text("0"), Ok(0));
    }

    /// What a person types is trimmed and lower-cased before it is
    /// read: a sub-account has one name whatever the capitals typed.
    #[test]
    fn a_typed_name_is_lower_cased_and_what_is_then_no_name_is_refused() {
        let savings = tag_of_name("savings").unwrap();
        for typed in ["savings", "Savings", "SAVINGS", "  savings ", "sAvInGs"] {
            assert_eq!(
                typed_name(typed),
                Ok(("savings".to_string(), savings)),
                "{typed:?}"
            );
        }
        // Not made a name by lower-casing: a space inside, another
        // script, a digit first, two hyphens, nothing, 19 characters.
        for typed in [
            "my savings",
            "Épargne",
            "貯金",
            "1st",
            "a--b",
            "",
            "   ",
            "abcdefghijklmnopqrs",
        ] {
            assert_eq!(typed_name(typed), Err(NOT_A_NAME.to_string()), "{typed:?}");
        }
        assert_eq!(
            typed_name("Q9q9q9q9q9q9q9q9q9"),
            Err(NAME_TOO_LONG.to_string())
        );
    }

    /// A tag typed in a form is a NUMBER. A word is a tag only at one of
    /// the user's own sub-accounts, where it is that sub-account's name;
    /// anywhere else it is refused, never turned into its number.
    #[test]
    fn a_word_typed_as_a_tag_is_refused_but_at_a_sub_account_of_the_users_own() {
        let savings = tag_of_name("savings").unwrap();
        let refused = Err(TAG_IS_NOT_A_WORD.to_string());
        // Every place a tag is typed: the user's two types of
        // sub-account, the same types held by somebody else, an app's
        // type at the user's own address and at another's, a waiting
        // transfer.
        let own = [(sub_account::KEPT, true), (sub_account::PASSING, true)];
        let other = [
            (sub_account::KEPT, false),
            (sub_account::PASSING, false),
            (20, true),
            (20, false),
            (0, true),
            (1, false),
        ];
        for (kind, own_pocket) in own.into_iter().chain(other) {
            // Nothing and a number are read the same everywhere.
            assert_eq!(typed_tag("", kind, own_pocket), Ok(0));
            assert_eq!(typed_tag("  ", kind, own_pocket), Ok(0));
            assert_eq!(
                typed_tag(" 17293822569102704647 ", kind, own_pocket),
                Ok(0xf000_0000_0000_0007)
            );
            // What a row puts in a form is read back to the row's tag.
            for tag in [0, 7, savings, u64::MAX] {
                assert_eq!(
                    typed_tag(&tag_text(tag, kind, own_pocket), kind, own_pocket),
                    Ok(tag),
                    "{tag} at type {kind}, own: {own_pocket}"
                );
            }
            // Digits that are no tag's number have their own sentence.
            assert!(typed_tag("007", kind, own_pocket)
                .unwrap_err()
                .starts_with("007 is not a tag's number"));
        }
        // A sub-account of the user's own is typed by its name, in
        // capitals too; what is no name is refused as one.
        for (kind, own_pocket) in own {
            for typed in ["savings", "Savings", " SAVINGS "] {
                assert_eq!(typed_tag(typed, kind, own_pocket), Ok(savings), "{typed}");
            }
            for typed in ["0xff", "ff ff"] {
                assert_eq!(
                    typed_tag(typed, kind, own_pocket),
                    Err(format!("a tag is a number or a name: {NOT_A_NAME}")),
                    "{typed}"
                );
            }
        }
        // Anywhere else a word is refused, whatever its shape: it is
        // never the number it would be the code of.
        for (kind, own_pocket) in other {
            for typed in ["savings", "Savings", "demo", "ck", "0xff", "ff ff", "-1"] {
                assert_eq!(
                    typed_tag(typed, kind, own_pocket),
                    refused,
                    "{typed} at type {kind}, own: {own_pocket}"
                );
            }
        }
    }

    #[test]
    fn an_address_says_its_tag_as_the_name_it_is_or_as_its_number() {
        let savings = tag_of_name("savings").unwrap();
        let own = Address::own("alice");
        assert!(own.is_own() && own.tag == 0);
        assert_eq!(own.words(), "alice");
        let named = Address {
            trustee: "alice".into(),
            beneficiary: "alice".into(),
            kind: 16,
            tag: savings,
            name: "savings".into(),
        };
        assert!(!named.is_own());
        assert_eq!(named.words(), "alice's own holding of type 16 \"savings\"");
        let numbered = Address {
            tag: 7,
            name: String::new(),
            ..named.clone()
        };
        assert_eq!(numbered.words(), "alice's own holding of type 16 tag 7");
        // No tag: nothing is said of one.
        assert_eq!(
            Address::held("exchange", "alice", 16).words(),
            "what exchange holds for alice (type 16)"
        );
    }
}
