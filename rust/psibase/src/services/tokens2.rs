#![allow(non_snake_case)]
//! The token service of gofractally/psibase#2404, `tokens2`, as other Rust
//! code calls it. The service itself is `packages/user/Tokens2`; this is
//! its declaration only, and `verify_schema` below fails if the two stop
//! agreeing.
//!
//! Every amount of a token is at one address `{trustee, beneficiary,
//! kind, tag}`, and one action, `transfer`, moves funds between
//! addresses. An account's own balance is the address with the account as
//! both parties, kind 0 and no tag ([`Address::own`]). Mint and burn are
//! that transfer from the issuer's unissued address and to its retired
//! address. The service knows no caller: a service that holds funds for
//! others does so in escrows of kinds of its own, from
//! [`KIND_FIRST_FREE`] up, on terms it offers ([`setOffer`](Actions)).
//!
//! Amounts are [`Quantity`](crate::services::token_types::Quantity), a token's
//! decimal places a [`Precision`](crate::services::token_types::Precision) (at
//! most 8) and a memo a [`Memo`](crate::Memo) (at most 80 bytes). There is
//! no token of the network's here: a service that takes payment names the
//! token it takes in its own settings.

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
    /// The token's issuer: the account that holds `nft`; the account
    /// number 0 for nobody.
    pub issuer: AccountNumber,
    /// Issued, retired (destroyed) and authorized. In circulation:
    /// `issued - retired`.
    pub issued: u64,
    pub retired: u64,
    pub max_issued: u64,
    /// The symbol the symbol service has put on the token; the account
    /// number 0 for none.
    pub symbol: AccountNumber,
}

/// An address's kind (`Address::kind`). Below [`KIND_FIRST_FREE`] are only
/// the kinds the token rule itself needs.
pub const KIND_NONE: u8 = 0;
/// The temporary escrow of a transfer that waits for its receiver.
pub const KIND_PENDING: u8 = 1;
/// `{issuer, issuer, KIND_UNISSUED}`: what may still be issued.
pub const KIND_UNISSUED: u8 = 2;
/// `{issuer, issuer, KIND_RETIRED}`: what was destroyed.
pub const KIND_RETIRED: u8 = 3;
/// The first kind a trustee may give a meaning of its own.
pub const KIND_FIRST_FREE: u8 = 16;

/// The terms of an escrow (`setOffer`, `setOrder`), as bits.
/// The trustee may take funds out.
pub const TRUSTEE_WITHDRAWS: u8 = 0x01;
/// The beneficiary may take funds out.
pub const BENEFICIARY_WITHDRAWS: u8 = 0x02;
/// Somebody other than the trustee and the beneficiary may deposit.
pub const ANYONE_DEPOSITS: u8 = 0x04;
/// The escrow stays when it is empty.
pub const KEEP_ZERO: u8 = 0x20;
/// Funds leave it only as the whole amount.
pub const ALL_OR_NOTHING: u8 = 0x40;

/// The orders of a row.
/// The trustee's standing order: every transfer out is proven.
pub const TRUSTEE_PROVES: u8 = 0x01;
/// The beneficiary's, likewise.
pub const BENEFICIARY_PROVES: u8 = 0x02;
/// Frozen by the token's issuer.
pub const FROZEN: u8 = 0x04;

/// A transfer's flags.
/// A merkle event for this transfer.
pub const FLAG_PROVE: u8 = 0x01;
/// Wait for the receiver's acknowledgement.
pub const FLAG_WAIT: u8 = 0x02;

/// What an account does with deposits of a token to its balance
/// (`setState`).
pub const STATE_ASK: u8 = 0;
pub const STATE_ACCEPT: u8 = 1;
pub const STATE_REJECT: u8 = 2;

/// The row of an address, as the service stores it: its `AddressTable`,
/// table [`ADDRESS_TABLE`], by (beneficiary, token, trustee, kind, tag).
/// For [`held`] only.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct AddressRow {
    pub beneficiary: AccountNumber,
    pub trustee: AccountNumber,
    pub kind: u8,
    pub token: u32,
    pub tag_hi: u64,
    pub tag_lo: u64,
    pub amount: u64,
    pub terms: u8,
    pub orders: u8,
}

/// The number of the service's table of address rows.
pub const ADDRESS_TABLE: u16 = 3;

/// The key of an address's row within the service's table of address
/// rows (the primary index, then beneficiary, token, trustee, kind, tag).
/// `None`: the tag is not empty and not 32 hex digits.
///
/// For a PRIVILEGED service that is a party of the address and reads the
/// row itself, without entering the token service (billing reads a
/// payer's prepaid escrow this way before each transaction). The platform
/// does not let an ordinary service open another service's tables, and
/// this is no way around that: an ordinary service asks `getEscrow`.
/// The row's layout is the token service's own, and nothing checks this
/// copy of it against the service's when either is built: the billing
/// service's chain tests are what hold it (they buy fuel through the
/// service and read it back through this; a wrong key reads nothing).
pub fn address_key(token_id: u32, address: &Address) -> Option<Vec<u8>> {
    let tag = if address.tag.is_empty() {
        0
    } else if address.tag.len() == 32 {
        u128::from_str_radix(&address.tag, 16).ok()?
    } else {
        return None;
    };
    let mut key = psio::to_key(&0u8);
    key.extend_from_slice(&psio::to_key(&(
        address.beneficiary,
        token_id,
        address.trustee,
        address.kind,
        (tag >> 64) as u64,
        tag as u64,
    )));
    Some(key)
}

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

    /// The same as `transfer` from `{sender, sender, unissued}` to the
    /// sender's own balance: only the token's issuer can.
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) {
        unimplemented!()
    }

    /// The same as `transfer` from the sender's own balance to `{issuer,
    /// issuer, retired}`, which nothing leaves.
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) {
        unimplemented!()
    }

    /// Moves `amount` of a token from one address to another: the one
    /// rule by which funds move.
    ///
    /// The funds may leave `from` if the sender is its trustee and the
    /// address lets the trustee withdraw, or its beneficiary and it lets
    /// the beneficiary withdraw; an all-or-nothing address gives up all
    /// of itself or nothing; a frozen address gives up nothing. The
    /// token's issuer may take from any address of its token unless the
    /// token has denied it the right.
    ///
    /// Arriving at an account's balance, they land if that account sent
    /// them or held them as trustee, or if it accepts the token and
    /// `flags` does not ask to wait; they fail if it rejects the token;
    /// and otherwise they wait, in a temporary escrow the sender holds
    /// for the receiver, until the receiver transfers that escrow to its
    /// balance or either side transfers it back. An account that has no
    /// balance of the token has not accepted it: a first payment waits.
    /// Arriving at an escrow, they land if its trustee or its beneficiary
    /// sent them, if it takes deposits from anyone, or if the trustee's
    /// offer opens it; anything else fails.
    ///
    /// `flags`: [`FLAG_PROVE`](super::FLAG_PROVE),
    /// [`FLAG_WAIT`](super::FLAG_WAIT). `memo` is text for people, at
    /// most 80 bytes; `data` at most 256 bytes of pjson. Both are in the
    /// transfer's events and in no row.
    #[action]
    fn transfer(token_id: u32, from: Address, to: Address, amount: Quantity, memo: Memo, data: Vec<u8>, flags: u8) {
        unimplemented!()
    }

    /// `transfer`, stating the terms the depositor expects of the escrow
    /// it pays into: refused where `to` is an escrow in somebody else's
    /// namespace whose terms (the row's, or those it would open with)
    /// are not exactly `terms`.
    #[action]
    fn deposit(token_id: u32, from: Address, to: Address, amount: Quantity, memo: Memo, data: Vec<u8>, flags: u8, terms: u8) {
        unimplemented!()
    }

    /// Sets or clears the sender's own standing order for merkle events
    /// on an address it is a party of. Where the address has no row, its
    /// trustee's call opens it, empty, with `terms` (or the trustee's
    /// offer for the kind, or the default): an escrow set up before it
    /// is funded.
    #[action]
    fn setOrder(token_id: u32, address: Address, on: bool, terms: Option<u8>) {
        unimplemented!()
    }

    /// The token's issuer freezes or unfreezes an address.
    #[action]
    fn freeze(token_id: u32, address: Address, frozen: bool) {
        unimplemented!()
    }

    /// What the sender does with deposits of this token to its balance
    /// from now on: 0 ask (they wait), 1 accept (they land; accepting a
    /// token is agreeing to its terms, and opens the balance), 2 reject
    /// (they fail). What it holds and what already waits are untouched.
    #[action]
    fn setState(token_id: u32, state: u8) {
        unimplemented!()
    }

    /// The sender, as a trustee, offers escrows of `kind` in this token
    /// to anyone, for any beneficiary, on these terms. No terms
    /// withdraws the offer. Escrows already open keep theirs.
    #[action]
    fn setOffer(token_id: u32, kind: u8, terms: Option<u8>) {
        unimplemented!()
    }

    /// Turns one of a token's settings on, by number: 0 unrecallable, 1
    /// unfreezable. Neither can be turned off. Issuer only.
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

    /// One movement of funds, with its memo and data. `a` and `b` are the
    /// trustee and the beneficiary of the address the funds left, `c` and
    /// `d` of the address they are at now, with the kind and the tag of
    /// each (a tag empty for none).
    #[event(history)]
    pub fn transferred(
        token_id: u32,
        a: AccountNumber,
        b: AccountNumber,
        c: AccountNumber,
        d: AccountNumber,
        from_kind: u8,
        to_kind: u8,
        from_tag: String,
        to_tag: String,
        amount: u64,
        flags: u8,
        memo: String,
        data: Vec<u8>,
        by: AccountNumber,
    ) {
        unimplemented!()
    }

    /// One change to a token itself: created, settings.
    #[event(history)]
    pub fn tokenLog(token_id: u32, kind: u8, value: u64, account: AccountNumber) {
        unimplemented!()
    }

    /// The merkle event of a movement, emitted when the transfer asked
    /// for it or a standing order on the address it left does.
    #[event(merkle)]
    pub fn proven(
        token_id: u32,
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
        data: Vec<u8>,
    ) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
