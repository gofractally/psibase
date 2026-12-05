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
#[cfg(any(test, feature = "model"))]
pub mod model;
pub mod owned;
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
pub const MAX_PRECISION: u8 = 8;
/// The largest icon, in bytes.
pub const MAX_ICON_SIZE: u32 = 32 * 1024;
/// The kind of an address: one byte of it.
pub mod kind {
    /// No type: `trustee.beneficiary`. With trustee and beneficiary the
    /// same account and no tag, this is that account's own balance (the
    /// issuer's own balance is its treasury).
    pub const NONE: u8 = 0;
    /// The temporary escrow of a transfer that waits to be accepted.
    /// Reserved: made only by a transfer that waits, never named as a
    /// destination. Its terms are `terms::WAITING` and it has a tag.
    pub const PENDING: u8 = 1;
    /// Fuel held by the resource service.
    pub const FUEL: u8 = 2;
    /// `{issuer, issuer, UNISSUED}`: what may still be issued, which is
    /// authorized less issued. Not a row: the token row's own numbers.
    /// Only the issuer takes from it (a mint); nothing is put into it.
    pub const UNISSUED: u8 = 3;
    /// `{issuer, issuer, RETIRED}`: what was destroyed. Not a row: the
    /// token row's `retired`. Anyone deposits (a burn); nothing leaves.
    pub const RETIRED: u8 = 4;
    /// From here up a trustee gives the kinds its own meaning.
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
    pub const OFFERABLE: u8 =
        TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | ANYONE_DEPOSITS | KEEP_ZERO | ALL_OR_NOTHING;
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
    /// What the resource service offers for fuel.
    pub const FUEL: u8 = TRUSTEE_WITHDRAWS | ANYONE_DEPOSITS | KEEP_ZERO;
    /// What an exchange offers for deposits.
    pub const EXCHANGE: u8 = TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | KEEP_ZERO;
    /// The fixed terms of unissued and of retired.
    pub const UNISSUED: u8 = TRUSTEE_WITHDRAWS;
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
    pub const PROVES: u8 = TRUSTEE_PROVES | BENEFICIARY_PROVES;
}

/// The flags byte of a transfer.
pub mod flag {
    /// A merkle event for this transfer only.
    pub const PROVE: u8 = 0x01;
    /// Set the sender's standing order on the row the funds arrive at,
    /// if the sender is a party of it. Implies `PROVE` for this transfer.
    pub const SET_ORDER: u8 = 0x02;
    /// Clear it there.
    pub const CLEAR_ORDER: u8 = 0x04;
    /// Wait for the receiver's acknowledgement even where the transfer
    /// would have landed at once.
    pub const WAIT: u8 = 0x08;
    pub const ALL: u8 = PROVE | SET_ORDER | CLEAR_ORDER | WAIT;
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
    /// with accept.
    pub const fn of(terms: u8) -> State {
        if terms & terms::REFUSES != 0 {
            State::Reject
        } else if terms & terms::ANYONE_DEPOSITS != 0 {
            State::Accept
        } else {
            State::Ask
        }
    }
    pub fn from_u8(v: u8) -> Option<State> {
        match v {
            0 => Some(State::Ask),
            1 => Some(State::Accept),
            2 => Some(State::Reject),
            _ => None,
        }
    }
}

/// The issuer's rights are implied on every address of its token. These
/// deny them; neither can be cleared once set.
pub mod token_flag {
    /// The issuer moves funds only as any other party does: no transfer
    /// by the issuer's right, and a freeze binds it like anyone.
    pub const UNRECALLABLE: u8 = 1 << 0;
    /// The issuer no longer freezes an address. It may still unfreeze.
    pub const UNFREEZABLE: u8 = 1 << 1;
    pub const ALL: u8 = UNRECALLABLE | UNFREEZABLE;
    /// Settings that cannot be turned off again.
    pub const ONE_WAY: u8 = ALL;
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
    Unfreezable,
    Frozen,
    BadFlags,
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
            Error::Unfreezable => "token is unfreezable",
            Error::Frozen => "this address is frozen",
            Error::BadFlags => "no such transfer flags",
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
            Error::Unauthorized => "not authorized",
            Error::TooManyTokens => "no token numbers left",
            Error::BadAddress => "not an address",
            Error::ReservedType => "this kind of address cannot be named here",
            Error::MayNotWithdraw => "the sender may not take from this address",
            Error::WholeOnly => "these funds leave only in full",
            Error::Rejected => "the receiver rejects this token",
            Error::NotOpen => "no such escrow, and the trustee does not offer one",
            Error::NoDeposits => "the trustee has not opened this escrow to deposits",
            Error::NoAckHere => "an escrow cannot acknowledge a transfer",
            Error::BadSettings => "no such escrow terms",
            Error::BadState => "no such state",
        }
    }
}

pub type Result<T> = core::result::Result<T, Error>;

#[cfg(test)]
mod rules;
#[cfg(test)]
mod tests;
