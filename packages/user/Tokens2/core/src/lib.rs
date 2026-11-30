//! The rules of the token ledger, the events it emits and the view a page
//! keeps of one account, written against a storage trait so that the same
//! code runs on chain, in the plugin and in native tests.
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

/// The longest memo, in bytes.
pub const MAX_MEMO: usize = 80;
/// The most decimal places a token may have. An amount is a u64, which
/// holds a little over 19 digits.
pub const MAX_PRECISION: u8 = 18;
/// The largest icon, in bytes.
pub const MAX_ICON_SIZE: u32 = 32 * 1024;

/// What an account may set about itself, for all tokens or for one.
pub mod user_flag {
    /// A credit of this token to this account goes straight into its
    /// balance instead of waiting to be accepted. For one token only,
    /// never for all, and only for a token whose terms the account has
    /// agreed to (`Ledger::agreed`): an account that accepted everything
    /// could be bound to any token's terms by whoever chose to send it
    /// some. Agreeing and accepting automatically are two things: an
    /// account agrees once, and after that either accepts each transfer
    /// itself, which says nothing more about the terms, or turns this on.
    pub const AUTO_DEBIT: u8 = 1 << 0;
    /// An emptied balance keeps its row. Storage only: no query or event
    /// shows whether a row exists.
    pub const KEEP_ZERO: u8 = 1 << 1;
    pub const ALL: u8 = AUTO_DEBIT | KEEP_ZERO;
}

/// What a token's owner may set about the token.
pub mod token_flag {
    /// Only the owner may credit this token to anyone.
    pub const UNTRANSFERABLE: u8 = 1 << 0;
    /// The owner can no longer recall. Cannot be cleared.
    pub const UNRECALLABLE: u8 = 1 << 1;
    /// The owner can no longer change the policy. Cannot be cleared.
    pub const POLICY_LOCKED: u8 = 1 << 2;
    pub const ALL: u8 = UNTRANSFERABLE | UNRECALLABLE | POLICY_LOCKED;
    pub const ONE_WAY: u8 = UNRECALLABLE | POLICY_LOCKED;
}

/// Which actions on a token call its policy first. One bit per action;
/// the top bit is a capability rather than an action.
pub mod hook {
    pub const MINT: u32 = 1 << 0;
    pub const BURN: u32 = 1 << 1;
    pub const RECALL: u32 = 1 << 2;
    pub const CREDIT: u32 = 1 << 3;
    pub const DEBIT: u32 = 1 << 4;
    pub const UNCREDIT: u32 = 1 << 5;
    pub const REJECT: u32 = 1 << 6;
    pub const HOLD: u32 = 1 << 7;
    pub const RELEASE: u32 = 1 << 8;
    pub const ACTIONS: u32 = (1 << 9) - 1;
    /// The policy may answer "skip" and may use the policy-only actions
    /// that move, mint and burn balances of its token. A policy with this
    /// bit is trusted with every balance of the token.
    pub const OVERRIDE: u32 = 1 << 31;
    pub const ALL: u32 = ACTIONS | OVERRIDE;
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
    SelfTransfer,
    NoSuchAccount,
    Untransferable,
    Unrecallable,
    NothingPending,
    BadPrecision,
    BadFlag,
    OneWayFlag,
    MemoTooLong,
    NoBalConf,
    NotAgreed,
    IconMissing,
    IconTooLarge,
    NoIcon,
    SysTokenSet,
    Unauthorized,
    PolicyLocked,
    NotPolicy,
    PolicyRefused,
    PolicyMayNotSkip,
    OverrideNeedsRecallable,
    BadHooks,
    TooManyTokens,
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
            Error::SelfTransfer => "sender and receiver are the same",
            Error::NoSuchAccount => "account does not exist",
            Error::Untransferable => "token is untransferable",
            Error::Unrecallable => "token is unrecallable",
            Error::NothingPending => "nothing pending",
            Error::BadPrecision => "precision too large",
            Error::BadFlag => "no such setting",
            Error::OneWayFlag => "this setting cannot be turned off",
            Error::MemoTooLong => "memo too long",
            Error::NoBalConf => "no setting for this token",
            Error::NotAgreed => "accept this token once before accepting it automatically",
            Error::IconMissing => "icon file not found",
            Error::IconTooLarge => "icon too large",
            Error::NoIcon => "token has no icon",
            Error::SysTokenSet => "system token already set",
            Error::Unauthorized => "not authorized",
            Error::PolicyLocked => "the token's policy is locked",
            Error::NotPolicy => "only the token's policy may do this",
            Error::PolicyRefused => "refused by the token's policy",
            Error::PolicyMayNotSkip => "policy answered skip without the override capability",
            Error::OverrideNeedsRecallable => "an unrecallable token cannot have an overriding policy",
            Error::BadHooks => "policy asked for hooks that do not exist",
            Error::TooManyTokens => "no token numbers left",
        }
    }
}

pub type Result<T> = core::result::Result<T, Error>;

#[cfg(test)]
mod tests;
