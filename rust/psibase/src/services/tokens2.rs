#![allow(non_snake_case)]
//! The token service of gofractally/psibase#2325, `tokens2`, as other Rust
//! code calls it. The service itself is `packages/user/Tokens2`; this is
//! its declaration only, and `verify_schema` below fails if the two stop
//! agreeing.
//!
//! One concept, the escrow: funds are at an address
//! `trustee.beneficiary[.kind[.tag]]`, and one action, `transfer`, moves
//! them between addresses. An account's own balance is the address with
//! the account as both parties, kind 0 and no tag ([`Address::own`]).
//!
//! Amounts are [`Quantity`](crate::services::token_types::Quantity), a token's
//! decimal places a [`Precision`](crate::services::token_types::Precision) (at
//! most 8) and a memo a [`Memo`](crate::Memo) (at most 80 bytes), as in the
//! service it replaces. There is no token of the network's here: a service
//! that takes payment names the token it takes in its own settings.

use crate::AccountNumber;

/// Where funds are: `trustee.beneficiary[.kind[.tag]]`. The trustee holds
/// them for the beneficiary.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Address {
    pub trustee: AccountNumber,
    pub beneficiary: AccountNumber,
    /// The escrow's type: one of the `KIND_` values, or from
    /// [`KIND_FIRST_FREE`] up whatever the trustee means by it.
    pub kind: u8,
    /// Empty, or the 32 hex digits of a 16-byte tag.
    pub tag: String,
}

impl Address {
    /// An account's own balance.
    pub fn own(account: AccountNumber) -> Address {
        Address { trustee: account, beneficiary: account, kind: KIND_NONE, tag: String::new() }
    }

    /// What `trustee` holds for `beneficiary` under `kind`, with no tag.
    pub fn held(trustee: AccountNumber, beneficiary: AccountNumber, kind: u8) -> Address {
        Address { trustee, beneficiary, kind, tag: String::new() }
    }
}

/// A token, as `getToken` returns it.
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TokenRow {
    pub id: u32,
    pub precision: u8,
    pub flags: u8,
    pub nft: u32,
    pub issued: u64,
    pub burned: u64,
    pub max_issued: u64,
    /// The symbol the symbol service has put on the token; the account
    /// number 0 for none.
    pub symbol: AccountNumber,
}

/// An escrow's type (`Address::kind`).
pub const KIND_NONE: u8 = 0;
/// A transfer that waits for its receiver to accept it.
pub const KIND_PENDING: u8 = 1;
/// Fuel: spendable only on resources.
pub const KIND_FUEL: u8 = 2;
/// The first type a trustee may give a meaning of its own.
pub const KIND_FIRST_FREE: u8 = 16;

/// An escrow's settings (`setOffer`), as bits.
/// The beneficiary may not withdraw; only the trustee moves funds out.
pub const ONE_WAY: u8 = 1;
/// A deposit lands without waiting for anybody.
pub const AUTO_DEPOSIT: u8 = 2;
/// Anyone may deposit for the beneficiary, not only the beneficiary.
pub const THIRD_PARTY: u8 = 4;
/// The escrow stays when it is empty.
pub const KEEP_ZERO: u8 = 8;
/// It may be drawn on in part.
pub const PARTIAL: u8 = 16;

/// What an account does with deposits of a token to its balance
/// (`setState`).
pub const STATE_ASK: u8 = 0;
pub const STATE_ACCEPT: u8 = 1;
pub const STATE_REJECT: u8 = 2;

#[crate::service(name = "tokens2", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables)]
pub mod Service {
    use super::{Address, TokenRow};
    use crate::services::token_types::{Precision, Quantity};
    use crate::{AccountNumber, Checksum256, Memo};

    /// Declares the indexes of the stored history. Run once at install.
    #[action]
    fn init() {
        unimplemented!()
    }

    /// Creates a token owned by the sender and gives its number.
    /// `precision` is the number of decimal places shown, at most 8;
    /// `max_issued` is the most that may ever be minted.
    #[action]
    fn create(precision: Precision, max_issued: Quantity) -> u32 {
        unimplemented!()
    }

    /// The owner makes `amount` new tokens, into its own balance.
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) {
        unimplemented!()
    }

    /// Destroys `amount` of the sender's own balance.
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) {
        unimplemented!()
    }

    /// The token's owner destroys `amount` at an address: a balance or an
    /// escrow. Refused once the token is unrecallable.
    #[action]
    fn recall(token_id: u32, from: Address, amount: Quantity, memo: Memo) {
        unimplemented!()
    }

    /// Moves `amount` of a token from one address to another.
    ///
    /// The funds may leave `from` if the sender is its trustee, or its
    /// beneficiary where the escrow lets the beneficiary withdraw; an
    /// escrow that moves only in full gives up all of itself or nothing.
    ///
    /// Arriving at an account's balance, they land if that account sent
    /// them or already held them, or if it accepts the token and
    /// `requireAck` is false; they fail if it rejects the token; and
    /// otherwise they wait, in an escrow the sender holds for the
    /// receiver, until the receiver transfers that escrow to its balance
    /// (accepts) or either side transfers it back. Arriving at an escrow,
    /// they land if its trustee sent them, if it takes deposits from the
    /// sender, or if the trustee's offer opens it; anything else fails.
    ///
    /// `memo` is text for people, at most 80 bytes. `data` is at most 256
    /// bytes of pjson, for the page that shows the transfer.
    #[action]
    fn transfer(token_id: u32, from: Address, to: Address, amount: Quantity, memo: Memo, data: Vec<u8>, requireAck: bool) {
        unimplemented!()
    }

    /// What the sender does with deposits of this token to its balance
    /// from now on: 0 ask (they wait), 1 accept (they land; accepting a
    /// token is agreeing to its terms), 2 reject (they fail). What it
    /// holds and what already waits are untouched.
    #[action]
    fn setState(token_id: u32, state: u8) {
        unimplemented!()
    }

    /// The sender, as a trustee, offers escrows of type `kind` in this
    /// token to anyone, for any beneficiary, with these settings (bits:
    /// 1 the beneficiary may not withdraw, 2 deposits land, 4 anyone may
    /// deposit, 8 kept when empty, 16 may leave in part). No settings
    /// withdraws the offer. Escrows already open keep theirs.
    #[action]
    fn setOffer(token_id: u32, kind: u8, settings: Option<u8>) {
        unimplemented!()
    }

    /// Turns one of a token's settings on or off, by number: 0
    /// unrecallable, which cannot be turned off. Owner only.
    #[action]
    fn setTokenConf(token_id: u32, index: u8, enabled: bool) {
        unimplemented!()
    }

    /// Sets the token's icon to a file already stored in `sites`, named by
    /// its sha-256. `kind`: 0 png, 1 jpeg, 2 webp. At most 32 KiB.
    #[action]
    fn setIcon(token_id: u32, hash: Checksum256, kind: u8) {
        unimplemented!()
    }

    #[action]
    fn removeIcon(token_id: u32) {
        unimplemented!()
    }

    /// Says which symbol a token has; none takes it off. The `symbol`
    /// service only: it owns symbols, sells them, and decides which token
    /// each is on. This service keeps what it is told, so that a token's
    /// symbol is read with the token and reported like every other change.
    #[action]
    fn setSymbol(token_id: u32, symbol: Option<AccountNumber>) {
        unimplemented!()
    }

    #[action]
    fn getToken(token_id: u32) -> Option<TokenRow> {
        unimplemented!()
    }

    /// What `account` can spend itself. For the account and the token's
    /// owner; nobody else is told.
    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> Quantity {
        unimplemented!()
    }

    /// What is in an escrow. For its trustee, its beneficiary and the
    /// token's owner; nobody else is told.
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> Quantity {
        unimplemented!()
    }

    /// What `account` offers as a trustee for a type of escrow in a
    /// token: its settings, or nothing. Public.
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: u8) -> Option<u8> {
        unimplemented!()
    }

    /// From the `nft` service only: an NFT this service issued moved.
    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        unimplemented!()
    }

    // The stored history, until the node's own history index is fed from
    // the events it is given.

    /// One movement of funds. `kind` is the number of the event in
    /// `tokens2_core::events`. `a` and `b` are the trustee and the
    /// beneficiary of the address the funds left, `c` and `d` of the
    /// address they are at now, with the types of the two addresses; an
    /// address that does not apply (what was minted came from nowhere) is
    /// empty accounts. `from_tag` and `to_tag` are the two addresses'
    /// tags, empty for none.
    #[event(history)]
    pub fn activity(
        token_id: u32,
        kind: u8,
        a: AccountNumber,
        b: AccountNumber,
        c: AccountNumber,
        d: AccountNumber,
        from_kind: u8,
        to_kind: u8,
        from_tag: String,
        to_tag: String,
        amount: u64,
        memo: String,
    ) {
        unimplemented!()
    }

    /// One change to a token itself: created, settings.
    #[event(history)]
    pub fn tokenLog(token_id: u32, kind: u8, value: u64, account: AccountNumber) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
