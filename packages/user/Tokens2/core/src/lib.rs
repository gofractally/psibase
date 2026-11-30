//! The rules of the token ledger, the events it emits and the view a page
//! keeps of one account, written against a storage trait so that the same
//! code runs on chain, in the plugin and in native tests.
//!
//! The design is gofractally/psibase#2325: one concept, the escrow (an
//! amount of one token held by one account for another), and one action
//! that moves funds between two addresses.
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
#[cfg(any(test, feature = "model"))]
pub mod model;
pub mod view;
pub mod wire;

/// An account, as the number the chain uses for it. Zero is no account.
pub type Account = u64;
/// A token's number. Tokens are numbered from 1 in the order created.
pub type Tid = u32;
/// An amount, in the token's smallest unit.
pub type Amount = u64;
/// An NFT's number in the nft service.
pub type Nid = u32;
/// The sha-256 of a stored file.
pub type Hash = [u8; 32];

/// The longest memo, in bytes of UTF-8 (which may be fewer characters).
pub const MAX_MEMO: usize = 80;
/// The most `data` a transfer may carry, in bytes.
pub const MAX_DATA: usize = 256;
/// The most decimal places a token may have. An amount is a u64, which
/// holds a little over 19 digits.
pub const MAX_PRECISION: u8 = 18;
/// The largest icon, in bytes.
pub const MAX_ICON_SIZE: u32 = 32 * 1024;
/// The most escrows that live in one balance record (claimable, untagged:
/// one per trustee and type), and the most offers one account makes for
/// one token. A record is rewritten whole, so both stay short.
pub const MAX_INLINE: usize = 16;

/// The type of an escrow: one byte of its address.
pub mod kind {
    /// No type: `trustee.beneficiary`. With trustee and beneficiary the
    /// same account and no tag, this is that account's own balance.
    pub const NONE: u8 = 0;
    /// A transfer that waits to be accepted. Reserved: made only by a
    /// transfer that waits, never named as a destination. Its settings are
    /// implied (the default ones) and it always has a tag.
    pub const PENDING: u8 = 1;
    /// Fuel held by the resource service.
    pub const FUEL: u8 = 2;
    /// From here up a trustee gives the types its own meaning.
    pub const FIRST_FREE: u8 = 16;
}

/// The settings of an escrow, set when it is opened. Zero is the default,
/// which is what a waiting transfer has: the beneficiary may withdraw,
/// nothing arrives unasked, the escrow goes when it is empty, and funds
/// leave only in full. An escrow with the default settings stores none.
pub mod setting {
    /// The beneficiary may NOT move funds out: only the trustee may.
    pub const ONE_WAY: u8 = 1 << 0;
    /// Deposits land without the trustee approving each.
    pub const AUTO_DEPOSIT: u8 = 1 << 1;
    /// Someone other than the beneficiary may deposit. Only with
    /// `AUTO_DEPOSIT`.
    pub const THIRD_PARTY: u8 = 1 << 2;
    /// The escrow and its settings survive an empty balance.
    pub const KEEP_ZERO: u8 = 1 << 3;
    /// Funds may leave in part. Without it, only in full.
    pub const PARTIAL: u8 = 1 << 4;
    pub const ALL: u8 = ONE_WAY | AUTO_DEPOSIT | THIRD_PARTY | KEEP_ZERO | PARTIAL;
    /// What the resource service offers for fuel.
    pub const FUEL: u8 = ALL;
    /// What an exchange offers for deposits.
    pub const EXCHANGE: u8 = AUTO_DEPOSIT | KEEP_ZERO | PARTIAL;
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
    pub fn from_u8(v: u8) -> Option<State> {
        match v {
            0 => Some(State::Ask),
            1 => Some(State::Accept),
            2 => Some(State::Reject),
            _ => None,
        }
    }
}

/// What a token's owner may set about the token.
pub mod token_flag {
    /// The owner can no longer recall. Cannot be cleared.
    pub const UNRECALLABLE: u8 = 1 << 0;
    pub const ALL: u8 = UNRECALLABLE;
    /// Settings that cannot be turned off again.
    pub const ONE_WAY: u8 = UNRECALLABLE;
}

/// Why an action was refused. The chain aborts the transaction with the
/// message; nothing the action did is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TokenNotFound,
    NotOwner,
    ZeroAmount,
    Insufficient,
    SupplyExceeded,
    Overflow,
    SameAddress,
    NoSuchAccount,
    Unrecallable,
    BadPrecision,
    BadFlag,
    OneWayFlag,
    MemoTooLong,
    BadMemo,
    DataTooLong,
    BadData,
    IconMissing,
    IconTooLarge,
    NoIcon,
    SysTokenSet,
    Unauthorized,
    TooManyTokens,
    BadAddress,
    ReservedType,
    MayNotWithdraw,
    WholeOnly,
    Rejected,
    NotOpen,
    NoDeposits,
    NoAckHere,
    BadSettings,
    BadState,
    TooManyEscrows,
    TooManyOffers,
}

impl Error {
    /// Short and fixed: these are stored in the service's one page.
    pub const fn message(self) -> &'static str {
        match self {
            Error::TokenNotFound => "token not found",
            Error::NotOwner => "only the token's owner may do this",
            Error::ZeroAmount => "amount must be more than zero",
            Error::Insufficient => "insufficient balance",
            Error::SupplyExceeded => "max issued supply exceeded",
            Error::Overflow => "amount too large",
            Error::SameAddress => "from and to are the same",
            Error::NoSuchAccount => "account does not exist",
            Error::Unrecallable => "token is unrecallable",
            Error::BadPrecision => "precision too large",
            Error::BadFlag => "no such setting",
            Error::OneWayFlag => "this setting cannot be turned off",
            Error::MemoTooLong => "memo longer than 80 bytes",
            Error::BadMemo => "memo is not text",
            Error::DataTooLong => "data longer than 256 bytes",
            Error::BadData => "data is not valid pjson",
            Error::IconMissing => "icon file not found",
            Error::IconTooLarge => "icon too large",
            Error::NoIcon => "token has no icon",
            Error::SysTokenSet => "system token already set",
            Error::Unauthorized => "not authorized",
            Error::TooManyTokens => "no token numbers left",
            Error::BadAddress => "not an address",
            Error::ReservedType => "a waiting transfer cannot be named as a destination",
            Error::MayNotWithdraw => "only the trustee may move these funds",
            Error::WholeOnly => "these funds leave only in full",
            Error::Rejected => "the receiver rejects this token",
            Error::NotOpen => "no such escrow, and the trustee does not offer one",
            Error::NoDeposits => "the trustee has not opened this escrow to deposits",
            Error::NoAckHere => "an escrow cannot acknowledge a transfer",
            Error::BadSettings => "no such escrow settings",
            Error::BadState => "no such state",
            Error::TooManyEscrows => "too many escrows of this token for one account",
            Error::TooManyOffers => "too many offers for one token",
        }
    }
}

pub type Result<T> = core::result::Result<T, Error>;

#[cfg(test)]
mod tests;
