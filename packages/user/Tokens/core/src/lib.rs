//! The rules of the token ledger, the events it emits and the view a page
//! keeps of one account, written against a storage trait so that the same
//! code runs on chain, in the plugin and in native tests.
//!
//! The design is gofractally/psibase#2404 (`ONE-TRANSFER-DESIGN.md`):
//! every amount of a token is at one address `{trustee, beneficiary,
//! kind, tag}`, every address is one row (amount, terms, orders), and one
//! rule moves funds between two addresses. Mint, burn, accepting and
//! refusing are that rule with a convention on the addresses.
//!
//! - [`ledger`]: what the rules need from storage and from other services.
//! - [`actions`]: every state change, as `execute(ledger, sender, action)`.
//! - [`events`]: the events, who may read each, and their bytes.
//! - [`view`]: one account's picture of the ledger, built by a query and
//!   kept current by applying events.
//!
//! The invariant the tests hold this crate to: for every account, and for
//! nobody, `query(block n+1) == apply(query(block n), events(n+1))`.

pub mod actions;
pub mod decimal;
pub mod events;
pub mod ledger;
pub mod log;
#[cfg(any(test, feature = "model"))]
pub mod model;
pub mod name;
pub mod stats;
pub mod view;
pub mod wire;

/// An account, as the number the chain uses for it. Zero is no account.
pub type Account = u64;
/// The account a sub-account belongs to (`name+N`: the low byte of the
/// number is N); an account that is not a sub-account is its own. Only
/// an account creates its sub-accounts (the accounts service's rule).
pub const fn parent(account: Account) -> Account {
    account & !0xff
}
/// A token's number. Tokens are numbered from 1 in the order created.
pub type Tid = u32;
/// An amount, in the token's smallest unit.
pub type Amount = u64;
/// THE HANDLE OF A STORED FILE: the 36 bytes of its content id in the
/// content store (the Files app, `ipfs`), as a row, an action and an event
/// hold it: the version (1), the codec (0x55 a file of one chunk, 0x70 a
/// file of several), the hash's code (0x12, sha2-256), its length (0x20),
/// and the 32 bytes of the hash. It is the SDK's `psibase::PackageHandle`
/// (`psibase::files_format::Cid::to_bytes`); as text for a person it is 59
/// characters (`Cid`'s `Display`). A token's icon is one of these.
pub type Handle = [u8; 36];

/// Whether 36 bytes are a content id's ([`Handle`]): the rule of
/// `psibase::files_format::Cid::from_bytes`, which the service's tests hold
/// this to. This is the form alone; whether the store has the file, and
/// how large it is, is asked of the store (`Ledger::file_size`).
pub const fn is_content_id(handle: &Handle) -> bool {
    handle[0] == 1
        && (handle[1] == 0x55 || handle[1] == 0x70)
        && handle[2] == 0x12
        && handle[3] == 0x20
}

/// THE LARGEST FILE A TOKEN'S ICON MAY BE, in stored bytes (32 KiB): a
/// page that lists tokens loads every icon it shows. Held where the icon
/// is set (`SetIcon`), by what the content store says the file's size is.
pub const MAX_ICON_BYTES: u64 = 32 * 1024;

/// WHAT A TOKEN IS, IN ITS ISSUER'S WORDS (`Describe`,
/// gofractally/psibase#2987): the bounds of the three texts. Each is one
/// line of text. They are shown BESIDE the token's unique name, never in
/// its place: none of them is unique, and nothing here makes one so.
///
/// The display name, in bytes of UTF-8.
pub const MAX_DISPLAY_NAME: usize = 32;
/// The description, in characters (60), and in the bytes they may take
/// (four a character: 240). Both are held.
pub const MAX_DESCRIPTION_CHARS: usize = 60;
pub const MAX_DESCRIPTION: usize = 4 * MAX_DESCRIPTION_CHARS;
/// The words on a coin's rim (a bond's date), in bytes of UTF-8.
pub const MAX_RIM: usize = 16;
/// A trustee's name for one of its kinds of account (`NameKind`), in
/// bytes of UTF-8.
pub const MAX_KIND_NAME: usize = 24;

/// Whether a text is ONE LINE: it holds no control character (U+0000 to
/// U+001F, and U+007F to U+009F: a line feed, a tab, an escape, a
/// delete, the next-line mark U+0085) and neither of the two separators
/// that end a line or a paragraph (U+2028, U+2029). This is all the
/// service asks of a text beyond its length: what is shown of it, and
/// how (marks that turn the direction of writing among them), is the
/// showing program's to hold to its own rule.
pub fn one_line(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
}

/// The longest memo, in bytes of UTF-8 (which may be fewer characters).
pub const MAX_MEMO: usize = 80;
/// The most `data` a transfer may carry, in bytes.
pub const MAX_DATA: usize = 256;
/// The most decimal places a token may have. An amount is a u64, which
/// holds a little over 19 digits.
pub const MAX_PRECISION: u8 = 8;
/// The kind of an address: one byte of it.
pub mod kind {
    /// No type: `trustee.beneficiary`. With trustee and beneficiary the
    /// same account and no tag, this is that account's own balance (the
    /// issuer's own balance is its treasury).
    pub const NONE: u8 = 0;
    /// The temporary escrow of a transfer that waits to be accepted.
    /// Reserved: made only by a transfer that waits, never named as a
    /// destination. Its terms are `terms::WAITING` and it has a tag.
    pub const WAITING: u8 = 1;
    /// `{issuer, issuer, UNISSUED}`: what may still be issued, which is
    /// authorized less issued. Not a row: the token row's own numbers.
    /// Only the issuer takes from it (a mint); nothing is put into it.
    pub const UNISSUED: u8 = 2;
    /// `{issuer, issuer, RETIRED}`: what was destroyed. Not a row: the
    /// token row's `retired`. Anyone deposits (a burn); nothing leaves.
    pub const RETIRED: u8 = 3;
    /// From here up a trustee gives the kinds its own meaning. The
    /// kinds below are only what the token rule itself needs; this
    /// service knows no caller's kind (not an exchange's, not billing's).
    pub const FIRST_FREE: u8 = 16;
}

/// What an address is: the terms of its row, fixed when an escrow opens
/// (from its trustee's offer). Only the two arrival bits of an account's
/// own balance change afterwards, by the account (`SetState`).
pub mod terms {
    /// The trustee may take funds out.
    pub const TRUSTEE_WITHDRAWS: u8 = 0x01;
    /// The beneficiary may take funds out.
    pub const BENEFICIARY_WITHDRAWS: u8 = 0x02;
    /// The third-party bit: somebody other than the trustee and the
    /// beneficiary may deposit. A stranger never withdraws. On an
    /// account's own balance this is "accept".
    pub const ANYONE_DEPOSITS: u8 = 0x04;
    /// THE TRUSTEE LINKS THIS ROW'S TRANSFERS BY COUNTERPARTY: every
    /// transfer in or out of the row is put on the chain of the pair
    /// (the row's trustee, each OTHER account of the transfer), so that
    /// the trustee's transfers with one account are read newest first
    /// without going through its others (`crate::log::Link`; the query
    /// service's `transfersIn` with a counterparty). Fixed when the row
    /// opens, as its other terms are. Never on an own balance. The
    /// transfer's payer pays for the link: 8 bytes more in the log
    /// record for each pair, one get and one put of the pair's head row,
    /// and that row itself the first time.
    pub const LINKS: u8 = 0x08;
    /// An account's own balance only: a deposit by anybody else is
    /// refused, even one that would only have waited. "Reject".
    pub const REFUSES: u8 = 0x10;
    /// The row stays when it is empty.
    pub const KEEP_ZERO: u8 = 0x20;
    /// All or nothing: funds leave this address only as the whole
    /// amount. Clear (the default, and what an own balance has), any
    /// part may be withdrawn. It says nothing about deposits.
    pub const ALL_OR_NOTHING: u8 = 0x40;

    /// What a trustee may offer.
    pub const OFFERABLE: u8 = TRUSTEE_WITHDRAWS
        | BENEFICIARY_WITHDRAWS
        | ANYONE_DEPOSITS
        | LINKS
        | KEEP_ZERO
        | ALL_OR_NOTHING;
    /// An escrow opened by its trustee with no offer: either party
    /// takes from it.
    pub const DEFAULT: u8 = TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS;
    /// The temporary escrow of a transfer that waits: either party takes
    /// it, and only whole (accepting, refusing and cancelling each take
    /// all of it).
    pub const WAITING: u8 = DEFAULT | ALL_OR_NOTHING;
    /// What every own balance has besides its arrival bits.
    pub const OWN: u8 = TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS;
    /// The arrival bits of an own balance: neither is "ask".
    pub const ARRIVAL: u8 = ANYONE_DEPOSITS | REFUSES;
    /// The fixed terms of unissued and of retired.
    ///
    /// Unissued: only its trustee, the issuer, takes from it (a mint).
    pub const UNISSUED: u8 = TRUSTEE_WITHDRAWS;
    /// Retired: anyone who may take funds from their source deposits (a
    /// burn); nobody withdraws.
    pub const RETIRED: u8 = ANYONE_DEPOSITS;
}

/// The bits of a row that change during its life, each by one party.
pub mod orders {
    /// The trustee's standing order: every transfer FROM this address
    /// emits a merkle event.
    pub const TRUSTEE_PROVES: u8 = 0x01;
    /// The beneficiary's standing order, likewise.
    pub const BENEFICIARY_PROVES: u8 = 0x02;
    /// The issuer's: nothing arrives and nothing leaves, for everybody
    /// but the issuer.
    pub const FROZEN: u8 = 0x04;
    /// Either standing order: a transfer out of a row with any of these
    /// bits emits a merkle event.
    pub const PROVES: u8 = TRUSTEE_PROVES | BENEFICIARY_PROVES;
}

/// The flags byte of a transfer.
pub mod flag {
    /// A merkle event for this transfer only.
    pub const PROVE: u8 = 0x01;
    /// Wait for the receiver's acknowledgement even where the transfer
    /// would have landed at once.
    pub const WAIT: u8 = 0x02;
    /// Every bit a caller may pass; any other is refused ("no such
    /// transfer flags").
    pub const ALL: u8 = PROVE | WAIT;
    /// On an EVENT only, never accepted from a caller: the movement is
    /// the issuer's own account of it (`Action::IssuerEvent`), not one
    /// this service made.
    pub const BY_ISSUER: u8 = 0x80;
}

/// What an account does with deposits of one token to its own balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum State {
    /// They wait until the account accepts them. The default, and what a
    /// token the account has never seen gets.
    #[default]
    Ask = 0,
    /// They land, unless the sender asked for acknowledgement. Accepting
    /// a token is agreeing to its terms.
    Accept = 1,
    /// They fail, including one that would only have waited.
    Reject = 2,
}

impl State {
    /// As the arrival bits of an own balance's terms.
    pub const fn bits(self) -> u8 {
        match self {
            State::Ask => 0,
            State::Accept => terms::ANYONE_DEPOSITS,
            State::Reject => terms::REFUSES,
        }
    }
    /// From an own balance's terms. `REFUSES` wins: it is never stored
    /// with accept. (Also what a missing row gives: terms 0 is `Ask`.)
    pub const fn of(terms: u8) -> State {
        if terms & terms::REFUSES != 0 {
            State::Reject
        } else if terms & terms::ANYONE_DEPOSITS != 0 {
            State::Accept
        } else {
            State::Ask
        }
    }
    /// As `setState` takes it: 0 ask, 1 accept, 2 reject. `None`: no
    /// such state.
    pub fn from_u8(v: u8) -> Option<State> {
        match v {
            0 => Some(State::Ask),
            1 => Some(State::Accept),
            2 => Some(State::Reject),
            _ => None,
        }
    }
}

/// A token's settings. The issuer's rights are implied on every address
/// of its token; three of these give a right up for good. One is fixed
/// when the token is created.
pub mod token_flag {
    /// The issuer moves funds only as any other party does: no transfer
    /// by the issuer's right, and a freeze binds it like anyone.
    pub const UNRECALLABLE: u8 = 1 << 0;
    /// The issuer no longer freezes an address. It may still unfreeze.
    pub const UNFREEZABLE: u8 = 1 << 1;
    /// The issuer gives up cancelling the issuance (`Action::Cancel`).
    pub const UNCANCELLABLE: u8 = 1 << 2;
    /// THE ISSUER MAY READ every balance and every transfer of the token.
    /// FIXED AT CREATION: given when the token is created or never, and
    /// never taken off (holders accepted the token under what they were
    /// shown). Clear, the issuer is answered only as a party.
    pub const ISSUER_SEES_ALL: u8 = 1 << 4;
    /// THE ISSUER KEEPS A LIST OF EVERY TRANSFER OF THE TOKEN (the query
    /// `tokenHistory`). Only on a token created to let its issuer see
    /// all. The issuer turns it on and off (`SetHistory`); entries are
    /// listed from the moment it is on, never the ones before.
    pub const KEEPS_HISTORY: u8 = 1 << 3;
    /// Every setting there is; any other bit is refused ("no such
    /// setting").
    pub const ALL: u8 =
        UNRECALLABLE | UNFREEZABLE | UNCANCELLABLE | KEEPS_HISTORY | ISSUER_SEES_ALL;
    /// What makes a token's entries listed for its issuer: both bits.
    pub const LISTED_FOR_ISSUER: u8 = ISSUER_SEES_ALL | KEEPS_HISTORY;
    /// The settings `SetTokenConf` turns on: each a right the issuer
    /// gives up. No action turns one off.
    pub const ONE_WAY: u8 = UNRECALLABLE | UNFREEZABLE | UNCANCELLABLE;
    /// Settings no action changes after the token is created.
    pub const AT_CREATION: u8 = ISSUER_SEES_ALL;
    /// THE RIGHTS A TOKEN THAT MAY BE PROXIED KEEPS. The base cannot
    /// enforce rules about taking and freezing on a token whose issuer's
    /// service runs its actions, so such a token promises none: while
    /// any bit of `may_proxy` is set, none of these may be.
    pub const DENIED_TO_PROXIED: u8 = UNRECALLABLE | UNFREEZABLE | UNCANCELLABLE;
}

/// ISSUER OVERRIDES. The groups of actions a token's issuer may have
/// routed to its own service: the bits of a token's `proxies` (asked
/// now) and `may_proxy` (may still be asked; given at creation, only
/// ever loses bits). An issuer that approves its holders is one with
/// `ACCEPT` in `proxies`; a token open to all is one without `ACCEPT`
/// in `may_proxy`.
pub mod proxy {
    /// `Transfer` and `Burn` (not `Mint`, which is the issuer's own act).
    /// The issuer's handler is `onTransfer`; its base action
    /// `BaseTransfer`; `IssuerEvent` needs this bit too.
    pub const TRANSFER: u8 = 0x01;
    /// `Accept`, by an account the issuer has recorded nothing for.
    /// Handler: `onAccept`. In `may_proxy` it is also the issuer's right
    /// to record approvals and rejections in advance (`SetHolder`: the
    /// service's `allowHolder`, `denyHolder`).
    pub const ACCEPT: u8 = 0x02;
    /// `SetOrder`, `SetOffer`. Handlers: `onSetOrder`, `onSetOffer`; base
    /// actions `BaseSetOrder`, `BaseSetOffer`.
    pub const SET_UP: u8 = 0x04;
    /// Reading what is at one address (`getBalance`, `getEscrow`, and
    /// the query service's `readAs`). Handler: `onRead`; base action
    /// `baseGetEscrow`.
    pub const READ: u8 = 0x08;
    /// Every group there is; any other bit is refused ("the token may
    /// not proxy this").
    pub const ALL: u8 = TRANSFER | ACCEPT | SET_UP | READ;
}

/// The most items one `Sweep` removes.
pub const MAX_SWEEP: usize = 32;
/// The longest an issuer may keep the clean-up of a cancelled token to
/// itself, in days.
pub const MAX_CANCEL_DAYS: u8 = 30;

/// What the issuer has recorded for one account, in advance of its
/// accepting the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holder {
    /// The account may not accept the token ("the issuer has rejected
    /// this account"), while the issuer keeps its say over holders.
    Rejected = 0,
    /// The account may accept the token without the issuer's service
    /// being asked.
    Approved = 1,
}

impl Holder {
    /// From the number `HolderSet` and the stored row carry: 0 nothing
    /// recorded, 1 approved, 2 rejected. `None`: no such number. (No
    /// action takes the number: the service has a verb for each,
    /// `allowHolder`, `denyHolder`, `forgetHolder`.)
    pub fn from_u8(v: u8) -> Option<Option<Holder>> {
        match v {
            0 => Some(None),
            1 => Some(Some(Holder::Approved)),
            2 => Some(Some(Holder::Rejected)),
            _ => None,
        }
    }
    /// As `HolderSet` and the stored row carry it: 0 nothing recorded, 1
    /// approved, 2 rejected. (Not the enum's own numbers.)
    pub const fn to_u8(holder: Option<Holder>) -> u8 {
        match holder {
            None => 0,
            Some(Holder::Approved) => 1,
            Some(Holder::Rejected) => 2,
        }
    }
}

/// Declares `Error` and the message of each. The messages are stored end
/// to end as one text with one byte of length each, and not as a table
/// of strings (which is an address and a length for each message more):
/// they are in the service's data, which is copied into memory at every
/// start.
macro_rules! errors {
    ($($variant:ident => $message:literal,)*) => {
        /// Why an action was refused. The chain aborts the transaction with the
        /// message; nothing the action did is kept.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Error {
            $($variant,)*
        }

        /// Every message, in the order of the variants.
        const MESSAGES: &str = concat!($($message),*);
        /// The length of each.
        const LENGTHS: &[u8] = &[$($message.len() as u8),*];
        const _: () = {
            $(assert!($message.len() <= u8::MAX as usize);)*
        };
        /// Each variant with its message as written here, for the test.
        #[cfg(test)]
        const WRITTEN: &[(Error, &str)] = &[$((Error::$variant, $message)),*];
    };
}

errors! {
    TokenNotFound => "token not found",
    NotOwner => "only the token's owner may do this",
    ZeroAmount => "amount must be more than zero",
    Insufficient => "insufficient balance",
    SupplyExceeded => "max issued supply exceeded",
    Overflow => "amount too large",
    SameAddress => "from and to are the same",
    NoSuchAccount => "account does not exist",
    Unfreezable => "token is unfreezable",
    Frozen => "this address is frozen",
    BadFlags => "no such transfer flags",
    TermsDiffer => "the address's terms are not the terms the depositor expects",
    NotAccepted => "the account has not accepted this token",
    HolderRejected => "the issuer has rejected this account",
    NotApproved => "the issuer has not approved this account",
    OpenToAll => "the token is open to all",
    Cancelled => "this token is cancelled",
    NotCancelled => "this token is not cancelled",
    Uncancellable => "token is uncancellable",
    BadDays => "at most 30 days",
    NotYet => "only the issuer sweeps before the deadline",
    TooManyRows => "too many rows in one sweep",
    FundsLeft => "funds of this token are left",
    NotProxied => "this action of the token is not proxied",
    BadProxy => "the token may not proxy this",
    ProxyNeedsRights => "a proxied token keeps take, freeze, cancel and issuer-sees-all",
    GiveUpProxyFirst => "give up every proxy right first",
    Refused => "the issuer's service refused",
    FixedAtCreation => "this setting is fixed when the token is created",
    BadPrecision => "precision too large",
    BadFlag => "no such setting",
    MemoTooLong => "memo longer than 80 bytes",
    BadMemo => "memo is not text",
    DataTooLong => "data longer than 256 bytes",
    BadData => "data is not valid pjson",
    NotContentId => "not a content id",
    NoIcon => "token has no icon",
    IconNotStored => "the icon's file is not in the file store: store it first",
    IconTooLarge => "an icon's file is at most 32,768 bytes",
    Unauthorized => "not authorized",
    TooManyTokens => "no token numbers left",
    BadAddress => "not an address",
    ReservedType => "this kind of address cannot be named here",
    MayNotWithdraw => "the sender may not take from this address",
    WholeOnly => "these funds leave only in full",
    Rejected => "the receiver rejects this token",
    NotOpen => "no such escrow, and the trustee does not offer one",
    NoDeposits => "the trustee has not opened this escrow to deposits",
    NoAckHere => "an escrow cannot acknowledge a transfer",
    BadSettings => "no such escrow terms",
    BadState => "no such state",
    BadName => "not a token name",
    NameTaken => "the issuer has used this name before",
    Named => "the token is named already",
    EmptyNeedsKeepZero => "an escrow opened empty needs the term that keeps it at zero (32)",
    HistoryBySetHistory => "this setting is turned on and off with setHistory",
    HistoryNeedsSeesAll => "only a token created to let its issuer see all keeps a history for its issuer",
    DisplayNameTooLong => "display name longer than 32 bytes",
    DescriptionTooLong => "description longer than 60 characters",
    RimTooLong => "rim longer than 16 bytes",
    NotOneLine => "not one line of text",
    NoMark => "the account has no mark",
    MarkNotStored => "the mark's file is not in the file store: store it first",
    MarkTooLarge => "a mark's file is at most 32,768 bytes",
    KindNotFree => "a trustee names its kinds of account from 16 up",
    KindNameTooLong => "kind name longer than 24 bytes",
    BadHalves => "the halves are two other tokens that exist",
}

impl Error {
    /// Short and fixed: these are stored in the service's one page.
    pub const fn message(self) -> &'static str {
        let (mut rest, mut i) = (MESSAGES, 0);
        while i < LENGTHS.len() {
            let Some((message, after)) = rest.split_at_checked(LENGTHS[i] as usize) else {
                break;
            };
            if i == self as usize {
                return message;
            }
            rest = after;
            i += 1;
        }
        // (Not reached: there is a length for every variant.)
        ""
    }
}

#[cfg(test)]
#[test]
fn every_refusal_reads_as_the_message_written_for_it() {
    assert_eq!(WRITTEN.len(), LENGTHS.len());
    for (error, message) in WRITTEN {
        assert!(!message.is_empty());
        assert_eq!(error.message(), *message, "{error:?}");
    }
    assert_eq!(Error::TokenNotFound.message(), "token not found");
    assert_eq!(Error::Named.message(), "the token is named already");
}

pub type Result<T> = core::result::Result<T, Error>;

#[cfg(test)]
mod cancel;
#[cfg(test)]
mod log_tests;
#[cfg(test)]
mod proxies;
#[cfg(test)]
mod rules;
#[cfg(test)]
mod tests;
