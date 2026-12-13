#![allow(non_snake_case)]
//! The token service of gofractally/psibase#2404, `tokens`, as other Rust
//! code calls it. The service itself is `packages/user/Tokens`; this is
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
        Address {
            trustee: account,
            beneficiary: account,
            kind: KIND_NONE,
            tag: String::new(),
        }
    }

    /// What `trustee` holds for `beneficiary` under `kind`, with no tag.
    pub fn held(trustee: AccountNumber, beneficiary: AccountNumber, kind: u8) -> Address {
        Address {
            trustee,
            beneficiary,
            kind,
            tag: String::new(),
        }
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
    /// The groups of actions the token routes to its issuer's service
    /// now (`PROXY_` bits), and those it may still come to route.
    pub proxies: u8,
    pub may_proxy: u8,
    /// The token's issuer: the account that created it, for good.
    pub issuer: AccountNumber,
    /// Issued, retired (destroyed) and authorized. In circulation:
    /// `issued - retired`.
    pub issued: u64,
    pub retired: u64,
    pub max_issued: u64,
    /// The symbol the symbol service has put on the token; the account
    /// number 0 for none.
    pub symbol: AccountNumber,
    /// 0, or the issuance is cancelled and this is the time (seconds)
    /// from which anyone may sweep what is left of it.
    pub cancelled: u32,
}

/// What is at an address, as `getEscrow` answers it: the row.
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
pub struct Escrow {
    pub amount: crate::services::token_types::Quantity,
    /// The row's terms and its orders.
    pub terms: u8,
    pub orders: u8,
    /// Whether a row is stored at the address at all.
    pub exists: bool,
}

/// A token's name as `getName` answers it: its issuer, and the group and
/// the name the issuer gave it.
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
pub struct TokenName {
    pub issuer: AccountNumber,
    pub group: String,
    pub name: String,
}

/// The key of an offer, as `sweep` takes it.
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
pub struct OfferKey {
    pub trustee: AccountNumber,
    pub kind: u8,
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

/// A token's settings (`TokenRow::flags`), as bits; `setTokenConf` takes
/// the bit's number.
/// The issuer gave up taking funds by its right.
pub const TOKEN_UNRECALLABLE: u8 = 1 << 0;
/// The issuer gave up freezing.
pub const TOKEN_UNFREEZABLE: u8 = 1 << 1;
/// The issuer gave up cancelling the issuance.
pub const TOKEN_UNCANCELLABLE: u8 = 1 << 2;
/// The issuer may read every balance and transfer of the token. Given
/// when the token is created (`createWith`) or never; never taken off.
pub const TOKEN_ISSUER_SEES_ALL: u8 = 1 << 4;

/// ISSUER OVERRIDES: the groups of actions a token routes to its issuer's
/// service (`TokenRow::proxies`, `TokenRow::may_proxy`, `setProxies`).
/// `transfer` and `burn`.
pub const PROXY_TRANSFER: u8 = 0x01;
/// `accept` (the issuer approves its holders). A token without this bit
/// in `may_proxy` is open to all.
pub const PROXY_ACCEPT: u8 = 0x02;
/// `setOrder` and `setOffer`.
pub const PROXY_SET_UP: u8 = 0x04;
/// `getBalance` and `getEscrow`.
pub const PROXY_READ: u8 = 0x08;
/// On a transfer EVENT only: the issuer's own account of a movement
/// (`issuerEvent`), not one the token service made.
pub const FLAG_BY_ISSUER: u8 = 0x80;

/// What a token's issuer has recorded for an account (`setHolder`).
pub const HOLDER_NONE: u8 = 0;
pub const HOLDER_APPROVED: u8 = 1;
pub const HOLDER_REJECTED: u8 = 2;

/// What happens to strangers' deposits of a token into an account's
/// balance (`setState`).
/// What `canReceive` answers: the transfer would fail on arriving, land,
/// or wait for the receiver to take it.
pub const RECEIVE_FAILS: u8 = 0;
pub const RECEIVE_LANDS: u8 = 1;
pub const RECEIVE_WAITS: u8 = 2;

pub const STATE_ASK: u8 = 0;
pub const STATE_ACCEPT: u8 = 1;
pub const STATE_REJECT: u8 = 2;

/// The row of an address, as the service stores it: its `AddressTable`,
/// table [`ADDRESS_TABLE`], by (beneficiary, token, trustee, kind, tag).
/// For [`held`] only.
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

#[crate::service(name = "tokens", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables)]
pub mod Service {
    use super::{Address, Escrow, OfferKey, TokenName, TokenRow};
    use crate::services::token_types::{Precision, Quantity};
    use crate::{AccountNumber, Checksum256, Memo};

    /// Declares the indexes of the stored history. Run once at install.
    #[action]
    fn init() {
        unimplemented!()
    }

    /// Creates a token and gives its number. The sender is its issuer,
    /// for good. `precision` is the number of decimal places shown, at
    /// most 8; `max_issued` is the most that may ever be minted. The
    /// token starts with no setting.
    #[action]
    fn create(precision: Precision, max_issued: Quantity) -> u32 {
        unimplemented!()
    }

    /// `create`, with the settings the token starts with (`TOKEN_` bits).
    /// [`TOKEN_ISSUER_SEES_ALL`](super::TOKEN_ISSUER_SEES_ALL) is given
    /// here or never.
    #[action]
    fn createWith(precision: Precision, max_issued: Quantity, settings: u8, may_proxy: u8) -> u32 {
        unimplemented!()
    }

    /// `createWith` and `setName` as one action: a token that has its
    /// issuer's name of it from the start.
    #[action]
    fn createNamed(
        precision: Precision,
        max_issued: Quantity,
        settings: u8,
        may_proxy: u8,
        group: String,
        name: String,
    ) -> u32 {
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
    fn transfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: u8,
        terms: u8,
    ) {
        unimplemented!()
    }

    #[action]
    fn baseTransfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: u8,
        terms: u8,
    ) {
        unimplemented!()
    }

    #[action]
    fn baseSetOrder(token_id: u32, address: Address, on: bool, terms: Option<u8>) {
        unimplemented!()
    }

    #[action]
    fn baseSetOffer(token_id: u32, kind: u8, terms: Option<u8>) {
        unimplemented!()
    }

    #[action]
    fn baseGetEscrow(token_id: u32, address: Address) -> Escrow {
        unimplemented!()
    }

    #[action]
    fn issuerEvent(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
    ) {
        unimplemented!()
    }

    #[action]
    fn setProxies(token_id: u32, proxies: u8) {
        unimplemented!()
    }

    #[action]
    fn giveUpProxy(token_id: u32, bits: u8) {
        unimplemented!()
    }

    #[action]
    fn cancel(token_id: u32, days: u8) {
        unimplemented!()
    }

    #[action]
    fn sweep(
        token_id: u32,
        rows: Vec<Address>,
        offers: Vec<OfferKey>,
        holders: Vec<AccountNumber>,
        record: bool,
    ) {
        unimplemented!()
    }

    #[action]
    fn setOrder(token_id: u32, address: Address, on: bool, terms: Option<u8>) {
        unimplemented!()
    }

    /// The token's issuer freezes or unfreezes an address.
    #[action]
    fn freeze(token_id: u32, address: Address, frozen: bool) {
        unimplemented!()
    }

    /// Accepting a token: the sender agrees to the terms of the token's
    /// issuer and may hold the token from now on (its own balance, which
    /// this opens, and what it holds for others). Fails where the issuer
    /// rejected the sender in advance, or approves its holders and did
    /// not approve this one (in advance, or when its service is asked:
    /// [`issuer`](super::issuer)).
    #[action]
    fn accept(token_id: u32) {
        unimplemented!()
    }

    /// The token's issuer records, in advance of an account's accepting
    /// the token, that it is approved or rejected, or takes the record
    /// away (`HOLDER_` values).
    #[action]
    fn setHolder(token_id: u32, account: AccountNumber, holder: u8) {
        unimplemented!()
    }

    /// What happens to strangers' deposits of this token into the
    /// sender's balance from now on: 0 they wait, held under their
    /// sender; 1 they land; 2 they fail. For an account that has
    /// accepted the token.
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

    /// Turns one of a token's settings on or off, by number: 0
    /// unrecallable and 1 unfreezable (neither can be turned off), 2 the
    /// issuer approves its holders, 3 open to all (cannot be turned
    /// off). Issuer only.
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

    /// The issuer names its token, once: `name` 1 to 6 of `A-Z` and
    /// `0-9`, a letter first; `group` empty or 1 to 12 of `a-z` and
    /// `0-9`, a letter first. Unique for the issuer. The token is called
    /// `issuer.group.name`, or `issuer.name` with no group.
    #[action]
    fn setName(token_id: u32, group: String, name: String) {
        unimplemented!()
    }

    /// The name a token's issuer gave it, or nothing.
    #[action]
    fn getName(token_id: u32) -> Option<TokenName> {
        unimplemented!()
    }

    /// The token an issuer gave this name to, or nothing.
    #[action]
    fn getNamed(issuer: AccountNumber, group: String, name: String) -> Option<u32> {
        unimplemented!()
    }

    #[action]
    fn getToken(token_id: u32) -> Option<TokenRow> {
        unimplemented!()
    }

    /// What `account` can spend itself. For the account, and for the
    /// issuer of a token that was created letting it see all; nobody
    /// else is told.
    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> Quantity {
        unimplemented!()
    }

    /// What is in an escrow. For its trustee and its beneficiary, and
    /// for the issuer of a token that was created letting it see all;
    /// nobody else is told.
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> Escrow {
        unimplemented!()
    }

    /// What `account` offers as a trustee for a type of escrow in a
    /// token: its settings, or nothing. Public.
    #[action]
    fn readAs(token_id: u32, asker: AccountNumber, address: Address) -> Escrow {
        unimplemented!()
    }

    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: u8) -> Option<u8> {
        unimplemented!()
    }

    /// What a transfer of the token from `from` to `to` would do on
    /// arriving, as sent by the trustee of `from`: [`super::RECEIVE_FAILS`],
    /// [`super::RECEIVE_LANDS`] or [`super::RECEIVE_WAITS`]. It says
    /// nothing of whether the funds may leave `from`. It changes nothing
    /// and never fails; anyone may ask. The built-in rule's answer: a
    /// token that proxies transfers is not asked.
    #[action]
    fn canReceive(token_id: u32, from: Address, to: Address) -> u8 {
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

    /// `account` accepted the token.
    #[event(history)]
    pub fn accepted(token_id: u32, account: AccountNumber) {
        unimplemented!()
    }

    /// A token's totals at the close of a day on which it moved
    /// (cumulative; the volumes as digits).
    #[event(history)]
    #[allow(clippy::too_many_arguments)]
    pub fn dayclosed(
        token_id: u32,
        day: u32,
        transfers: u64,
        volume: String,
        moves: u64,
        moved: String,
        holders: u32,
        issued: u64,
        retired: u64,
    ) {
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

/// WHAT A TOKEN'S ISSUER IMPLEMENTS, if it is a service and its token has
/// the setting that the issuer approves its holders
/// ([`TOKEN_APPROVES_HOLDERS`]). It is the only call the token service
/// makes to an issuer: a transfer calls nobody.
///
/// For an issuer's author:
/// - `holderAsks(token_id, account)`: `account` asks to hold the token
///   and the issuer has recorded nothing for it (`setHolder`). RETURN to
///   approve; ABORT to reject, with a message for the account (the
///   acceptance fails with it). The token's number is given: one account
///   may issue several tokens.
/// - CHECK THE CALLER: anybody can call this action. Only a call whose
///   sender is the token service means that an account is asking.
/// - The token service cannot be entered again while it asks (no
///   `setHolder` from inside the answer); record what you decide in a
///   later action if you want it kept.
/// - An issuer account with no service, or one whose service aborts
///   every call, approves nobody: with the setting on, only accounts it
///   approved in advance can accept. It stops NEW acceptances and nothing
///   else: transfers, the issuer's settings and what accounts hold do
///   not depend on the issuer's service.
/// WHAT A TOKEN'S ISSUER SERVICE IMPLEMENTS for the groups of actions its
/// token proxies (`setProxies`). The token service calls these on the
/// issuer's ACCOUNT, with the token's number (one account may issue
/// several tokens). EVERY HANDLER MUST CHECK THAT ITS CALLER IS THE TOKEN
/// SERVICE: anybody can call an action.
///
/// Each call has three outcomes, the handler's choice: ABORT (the action
/// is refused, with the handler's message); return `false` / `None`
/// ("continue": the built-in then runs for the original sender); return
/// `true` / `Some` ("handled": the built-in does not run, and for a read
/// the caller gets the amount returned). While it is asked the issuer may
/// call the token service's base actions (`baseTransfer`, ...) and
/// `issuerEvent`; calling the proxied action itself asks it again.
pub mod issuer {
    #[crate::service(name = "issuer", dispatch = false, psibase_mod = "crate")]
    #[allow(unused_variables)]
    pub mod Service {
        use super::super::{Address, Escrow};
        use crate::services::token_types::Quantity;
        use crate::AccountNumber;

        /// `sender` calls `transfer` (or `burn`: `to` is then the
        /// retired address) of `token_id`.
        #[action]
        fn onTransfer(
            token_id: u32,
            sender: AccountNumber,
            from: Address,
            to: Address,
            amount: Quantity,
            memo: String,
            data: Vec<u8>,
            flags: u8,
            terms: u8,
        ) -> bool {
            unimplemented!()
        }

        /// `account`, for which the issuer has recorded nothing, asks to
        /// hold `token_id`.
        #[action]
        fn onAccept(token_id: u32, account: AccountNumber) -> bool {
            unimplemented!()
        }

        #[action]
        fn onSetOrder(
            token_id: u32,
            sender: AccountNumber,
            address: Address,
            on: bool,
            terms: Option<u8>,
        ) -> bool {
            unimplemented!()
        }

        #[action]
        fn onSetOffer(token_id: u32, sender: AccountNumber, kind: u8, terms: Option<u8>) -> bool {
            unimplemented!()
        }

        /// `asker` asks what is at `address` (`getBalance`, `getEscrow`).
        /// `Some`: the row as the issuer's books have it, in the shape
        /// `getEscrow` answers (amount, terms, orders, whether there is
        /// one); `None`: "continue", the token service answers.
        #[action]
        fn onRead(token_id: u32, asker: AccountNumber, address: Address) -> Option<Escrow> {
            unimplemented!()
        }
    }
}
