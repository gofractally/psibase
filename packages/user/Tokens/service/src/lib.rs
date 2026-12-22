//! The token service (gofractally/psibase#2404). The rules are in
//! `tokens-core`; this is their binding to the chain: tables, calls to
//! other services, and events.
#![allow(non_snake_case)]

pub mod chain;
pub mod history;
pub mod tables;

use psibase::services::token_types::TokenName;
/// THE NAMED BYTES OF THE INTERFACE (declared in the SDK, where every
/// caller has them): an address's type, a transfer's flags, a row's terms
/// and orders, a token's settings and what it routes to its issuer. Each
/// is one byte on the chain and in a key, and has a name in this
/// service's schema; its values and bits are documented on the type.
pub use psibase::services::tokens::{
    Kind, KindName, Orders, Proxies, Seq, Tag, Terms, TokenSettings, TransferFlags,
};
use psibase::AccountNumber;
use tokens_core::ledger::Addr;

/// AN ADDRESS: where funds of one token are. Every amount of a token is at
/// exactly one address, and `transfer` moves funds from one address to
/// another. As text: `trustee.beneficiary[.kind[.tag]]`.
///
/// The TRUSTEE is the account that keeps the funds; the BENEFICIARY is the
/// account they are kept for. An account's OWN BALANCE is the address with
/// that account as both, kind 0 and no tag (`Address::own`). With two
/// different accounts, or a kind, the address is an ESCROW: funds one
/// account keeps for another on fixed terms (`Escrow::terms`).
///
/// An address names no token: the action it is given to names the token.
/// The same address in two tokens is two rows.
///
/// Refused as an address ("not an address"): an account number 0; a tag
/// with kind 0; a kind from 4 to 15 (reserved); kind 2 or 3 with two
/// different accounts or with a tag.
///
/// FIXED AND FINAL (`definition_will_not_change`): 25 bytes in PSSZ, with
/// nothing before or between its members: the trustee's number (8 bytes),
/// the beneficiary's (8), the kind (1), the tag (8), each little-endian.
/// No member is ever added: other services keep it in their own rows and
/// events. (`psibase::services::tokens::Address` is the same type as
/// every caller has it; a test holds the two to the same bytes.)
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct Address {
    /// The account that keeps the funds. Only this account opens an
    /// address in its namespace (by its own transfer, its `setOrder`, or
    /// its standing offer, `setOffer`), and it must have accepted the
    /// token (`accept`).
    pub trustee: AccountNumber,
    /// The account the funds are kept for. It need not have accepted the
    /// token to be named here; it needs to in order to take the funds
    /// into its own balance.
    pub beneficiary: AccountNumber,
    /// THE ADDRESS TYPE (`Kind`), one byte, which says what the address
    /// is:
    /// - 0 (`Kind::NONE`): with trustee == beneficiary and no tag, an
    ///   account's own balance; with two accounts, an escrow with no type.
    /// - 1 (`Kind::WAITING`): the temporary escrow `{sender, receiver, 1,
    ///   tag}` of a transfer that waits for its receiver. Made only by
    ///   such a transfer; never accepted as `to`.
    /// - 2 (`Kind::UNISSUED`): `{issuer, issuer, 2}`, what the issuer may
    ///   still mint (`max_issued` less `issued`). Not a stored row.
    /// - 3 (`Kind::RETIRED`): `{issuer, issuer, 3}`, what was destroyed.
    ///   Funds arrive (a burn) and never leave. Not a stored row.
    /// - 4 to 15: reserved, refused.
    /// - 16 (`Kind::FIRST_FREE`) to 255: whatever the trustee means by
    ///   it. This service gives these no meaning; the trustee's offer
    ///   (`setOffer`) or its opening transfer fixes the terms.
    pub kind: Kind,
    /// THE TAG (`Tag`): one 64-bit number that tells apart several
    /// addresses of one trustee, beneficiary and kind. 0 (`Tag::NONE`) is
    /// "no tag"; there is no other "none". A tag needs a kind other than
    /// 0. The tag of a waiting transfer is made by the service: it is the
    /// transfer's own number (`Seq`), so two transfers alike in
    /// everything wait at two addresses; every other tag is the
    /// trustee's choice, and this service gives it no meaning. In text
    /// (JSON) a tag is its decimal digits.
    pub tag: Tag,
}

impl Address {
    /// An account's own balance: `{account, account, 0}`, no tag.
    pub fn own(account: AccountNumber) -> Address {
        Address {
            trustee: account,
            beneficiary: account,
            kind: Kind::NONE,
            tag: Tag::NONE,
        }
    }
    /// The address as actions and events write it, from the rules' own
    /// form (the same four members as bare numbers).
    pub fn of(addr: &Addr) -> Address {
        Address {
            trustee: AccountNumber::new(addr.trustee),
            beneficiary: AccountNumber::new(addr.beneficiary),
            kind: Kind(addr.kind),
            tag: Tag(addr.tag),
        }
    }
    /// The address in the rules' own form. (Every value of the type is
    /// one; whether it is an address the rules take is theirs to say.)
    pub const fn addr(&self) -> Addr {
        Addr {
            trustee: self.trustee.value,
            beneficiary: self.beneficiary.value,
            kind: self.kind.0,
            tag: self.tag.0,
        }
    }
}

impl From<Address> for psibase::services::tokens::Address {
    fn from(a: Address) -> Self {
        psibase::services::tokens::Address {
            trustee: a.trustee,
            beneficiary: a.beneficiary,
            kind: a.kind,
            tag: a.tag,
        }
    }
}

/// WHAT IS AT AN ADDRESS, as `getEscrow`, `baseGetEscrow` and `readAs`
/// answer it: the address's row (the type is used for every address, an
/// own balance included, not only for escrows). A contract reads here, in
/// its transaction, what it set up.
///
/// An address with no row answers `{0, 0, 0, false}`. For the unissued
/// and the retired address of a token (which are not rows) the answer is
/// built from the token's totals: unissued `{max_issued - issued, 1, 0,
/// true}`, retired `{retired, 4, 0, true}`.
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
    /// What is at the address now, in the token's smallest unit (a token
    /// of precision 4 holding "1.2345" answers 12345). 0 where there is
    /// no row.
    pub amount: psibase::services::token_types::Quantity,
    /// THE TERMS of the row (`Terms`): what the address is, fixed when
    /// it opens. Bits: 1 the trustee may withdraw; 2 the
    /// beneficiary may withdraw; 4 somebody other than the two may
    /// deposit; 8 the trustee links the row's transfers by counterparty
    /// (each is put on the chain of the trustee and each other account
    /// of the transfer, which the query service's `transfersIn` reads
    /// with no scan; the transfer's payer pays for the link); 16 (own
    /// balance only) deposits by others are refused;
    /// 32 the row stays when it is empty; 64 all or nothing (funds leave
    /// only as the whole amount). An own balance always has 1 and 2, and
    /// its bits 4 and 16 are its account's arrival setting (`setState`:
    /// neither is "ask", 4 "accept", 16 "reject"). 0 only where there is
    /// no row (or the answer of an issuer's `onRead` that gave none).
    pub terms: Terms,
    /// THE ORDERS of the row (`Orders`): the bits that change during its
    /// life. 1 the trustee's standing order and 2 the
    /// beneficiary's (`setOrder`: every transfer out of the address emits
    /// a merkle event); 4 frozen by the token's issuer (`freeze`).
    pub orders: Orders,
    /// Whether a row is stored at the address at all: an escrow kept at
    /// zero exists, an address nobody opened does not.
    pub exists: bool,
}

impl From<psibase::services::tokens::Escrow> for Escrow {
    fn from(e: psibase::services::tokens::Escrow) -> Self {
        Escrow {
            amount: e.amount,
            terms: e.terms,
            orders: e.orders,
            exists: e.exists,
        }
    }
}

/// A TOKEN'S WHOLE NAME as `getName` answers it: its issuer, and the name
/// the issuer gave it. Shown as `issuer.name`, and as the name alone
/// where the name is its issuer's account name (`psi.psi` is `psi`).
/// Fixed and final: 16 bytes in PSSZ (the issuer's number, the name's).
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
#[psio(definition_will_not_change)]
pub struct IssuerName {
    /// The token's issuer: the account that created it.
    pub issuer: AccountNumber,
    /// The name: unique for the issuer.
    pub name: TokenName,
}

/// The key of one offer of a token (`setOffer`), as `sweep` takes it to
/// remove the offer of a cancelled token. The token is `sweep`'s
/// `token_id`. Fixed and final: 9 bytes in PSSZ (the trustee's number,
/// the kind).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct OfferKey {
    /// The account that made the offer.
    pub trustee: AccountNumber,
    /// The address type the offer is for (0, or 16 to 255).
    pub kind: Kind,
}

/// This service's own query service, the one caller of `readAs`: the
/// account next after this service's (`tokens+1`, as the query service
/// declares itself).
pub const QUERY_SERVICE: AccountNumber = AccountNumber::new(psibase::account!("tokens").value + 1);

// RECURSIVE: a proxied action calls the token's issuer, whose service
// calls back in (base actions, `issuerEvent`) while this one is in the
// middle of that action. What makes it safe is in `tokens_core::actions`
// (`gate`): at the call out nothing has been written, and nothing read
// before the call is used after it.
/// How long the proof of a proven transfer is kept, in days: the longest
/// the merkle service keeps one. (Nothing is charged for it yet.)
pub const PROOF_DAYS: u16 = 30;

/// THE KEY OF A PROVEN TRANSFER'S MERKLE EVENT: the token, the beneficiary
/// of the address the funds left and the beneficiary of the address they
/// are at, 20 bytes, little-endian. The two people of a transfer, and a
/// relayer told of it, can compute it and ask the merkle service for the
/// proof (`merkle+1`: `proof`, `events`). It does not tell an account's
/// addresses apart (kinds, tags, trustees): those are in the value, and
/// the transfers between two accounts in one token are separate events
/// under one key, each found by its block and place.
pub fn proof_key(token: u32, from_beneficiary: u64, to_beneficiary: u64) -> Vec<u8> {
    let mut key = Vec::with_capacity(20);
    key.extend_from_slice(&token.to_le_bytes());
    key.extend_from_slice(&from_beneficiary.to_le_bytes());
    key.extend_from_slice(&to_beneficiary.to_le_bytes());
    key
}

#[psibase::service(name = "tokens", tables = "tables::tables", recursive = true)]
pub mod service {
    use crate::chain::Chain;
    use crate::tables::tables::*;
    use crate::{Address, Kind, Orders, Proxies, Seq, Tag, Terms, TokenSettings, TransferFlags};
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::*;
    use tokens_core::actions::{execute, Action, Done, SweepItem};
    use tokens_core::ledger::{Addr, Ledger};
    use tokens_core::{Error, State};

    fn run(action: Action) -> Done {
        let mut chain = Chain::own();
        match execute(&mut chain, get_service().value, get_sender().value, &action) {
            Ok(done) => done,
            Err(error) => abort_message(error.message()),
        }
    }

    /// `run`, of an action that creates a token: the token's number.
    fn run_create(action: Action) -> u32 {
        run(action).token().unwrap()
    }

    /// `run`, of an action that moves funds: THE TRANSFER'S NUMBER, or
    /// `Seq::NONE` where the token's issuer's service did the transfer in
    /// the built-in's place (nothing moved here).
    fn run_transfer(action: Action) -> Seq {
        Seq(run(action).transfer().unwrap_or(0))
    }

    /// This service's tables, to read: for the actions that only answer.
    fn reading() -> Chain {
        Chain::reader(get_service())
    }

    fn addr(address: &Address) -> Addr {
        address.addr()
    }

    /// What is at an address of a token, for `asker` (the one rule behind
    /// `getBalance`, `getEscrow`, `readAs` and `baseGetEscrow`:
    /// `tokens_core::actions::read`).
    fn held_at(asker: AccountNumber, token_id: u32, a: &Addr, base: bool) -> crate::Escrow {
        let mut chain = reading();
        match tokens_core::actions::read(&mut chain, asker.value, token_id, a, base) {
            Ok(row) => crate::Escrow {
                amount: row.map_or(0, |r| r.amount).into(),
                terms: Terms(row.map_or(0, |r| r.terms)),
                orders: Orders(row.map_or(0, |r| r.orders)),
                exists: row.is_some(),
            },
            Err(error) => abort_message(error.message()),
        }
    }

    /// Sets the service up: writes the settings row. Run once at
    /// install. Anyone may call it; a second call does nothing. No event.
    #[action]
    fn init() {
        let table = SettingsTable::read_write();
        if table.get_index_pk().get(&()).is_none() {
            table.put(&SettingsRow::default()).unwrap();
        }
    }

    /// Creates a token and gives its number. THE SENDER IS ITS ISSUER,
    /// FOR GOOD: no action changes a token's issuer. The token starts
    /// with no setting: its issuer may take from and freeze any address
    /// of it and may cancel it (until it gives those rights up with
    /// `setTokenConf`), anyone may accept it, no action of it is ever
    /// routed to the issuer's service (`may_proxy` 0), and its issuer
    /// reads nothing of it but what it is a party of.
    ///
    /// - `precision`: how many decimal places an amount of the token is
    ///   shown with, 0 to 8. Amounts are stored and passed as whole
    ///   numbers of the smallest unit: with precision 4, 12345 is shown
    ///   as "1.2345". Never changed afterwards.
    /// - `max_issued`: the most that may ever be minted, in the smallest
    ///   unit; more than 0. Never changed afterwards.
    ///
    /// Returns the new token's number (tokens are numbered from 1, in the
    /// order created; a number is never used twice).
    ///
    /// Who: anyone. After: the token's record and totals exist with
    /// nothing issued, and the sender's own balance of it is open and
    /// empty (creating a token is accepting it).
    ///
    /// Emits: `TokenCreated` (public; stored as `tokenLog` kind 0), then
    /// `Accepted` for the sender.
    ///
    /// Refused: "precision too large"; "amount must be more than zero"
    /// (`max_issued` 0); "no token numbers left".
    #[action]
    fn create(precision: Precision, max_issued: Quantity) -> u32 {
        run_create(Action::Create {
            precision: precision.value(),
            max_issued: max_issued.value,
            flags: 0,
            may_proxy: 0,
        })
    }

    /// `create`, with what the token starts with.
    ///
    /// - `precision`, `max_issued`: as in `create`.
    /// - `settings`: the token's settings (`TokenSettings`: the byte of
    ///   `TokenRow::flags`), as bits: 1 unrecallable (the issuer may not take from others'
    ///   addresses), 2 unfreezable (it may not freeze), 4 uncancellable
    ///   (it may not cancel the issuance), 16 THE ISSUER SEES ALL (it may
    ///   read every address and transfer of the token), which is given
    ///   here or never and is never taken off. Bits 1, 2 and 4 can also
    ///   be turned on later (`setTokenConf`, which takes these same
    ///   values), never off. 0: none.
    /// - `may_proxy`: the groups of actions the issuer may come to route
    ///   to its own service (`Proxies`; `setProxies`), as bits: 1 transfer and burn,
    ///   2 accept, 4 `setOrder` and `setOffer`, 8 `getBalance` and
    ///   `getEscrow`. Given here or never; afterwards it only loses bits
    ///   (`giveUpProxy`). 0: the token is never proxied and is open to
    ///   all (anyone may accept it).
    ///
    /// A token that may be proxied at all promises only its interface: it
    /// must keep the issuer's rights to take, to freeze and to cancel
    /// (`settings` without 1, 2 and 4) and let its issuer see all (16).
    ///
    /// Emits: as `create`, and `ProxiesSet` (public; stored as `tokenLog`
    /// kind 11) between the two where `may_proxy` is not 0.
    ///
    /// Refused: as `create`; "no such setting" (a bit of `settings` other
    /// than 1, 2, 4, 16); "the token may not proxy this" (a bit of
    /// `may_proxy` above 8); "a proxied token keeps take, freeze, cancel
    /// and issuer-sees-all".
    #[action]
    fn createWith(
        precision: Precision,
        max_issued: Quantity,
        settings: TokenSettings,
        may_proxy: Proxies,
    ) -> u32 {
        run_create(Action::Create {
            precision: precision.value(),
            max_issued: max_issued.value,
            flags: settings.0,
            may_proxy: may_proxy.0,
        })
    }

    /// `createWith` and `setName` as one action: a token that has its
    /// issuer's name of it from the start. Refused whole where the sender
    /// has given that name before.
    ///
    /// - `precision`, `max_issued`, `settings`, `may_proxy`: as in
    ///   `createWith`.
    /// - `name`: the token's name, as in `setName`.
    ///
    /// Emits: the events of `createWith`, then `NameSet` (public).
    ///
    /// Refused: as `createWith`; "not a token name" (the number 0, or a
    /// number that is no name's code); "the issuer has used
    /// this name before" (a name is given once: also the name of a token
    /// that was cancelled and swept is not given again).
    #[action]
    fn createNamed(
        precision: Precision,
        max_issued: Quantity,
        settings: TokenSettings,
        may_proxy: Proxies,
        name: crate::TokenName,
    ) -> u32 {
        let Some(name) = tokens_core::name::TokenName::from_number(name.value) else {
            abort_message(Error::BadName.message());
        };
        run_create(Action::CreateNamed {
            precision: precision.value(),
            max_issued: max_issued.value,
            flags: settings.0,
            may_proxy: may_proxy.0,
            name,
        })
    }

    /// MINT: the issuer issues `amount` of its token to its own balance
    /// (its treasury). It is the transfer rule run from `{sender, sender,
    /// 2}` (unissued) to the sender's own balance, with no data, flags 0
    /// and terms 0; it is never proxied. To issue straight to somebody
    /// else, the issuer calls `transfer` with the unissued address as
    /// `from`.
    ///
    /// - `token_id`: the number of the token to issue; the sender must be
    ///   its issuer.
    /// - `amount`: in the token's smallest unit; more than 0, and no more
    ///   than `max_issued` less what is issued already.
    /// - `memo`: text for people, at most 80 bytes; kept in the event only.
    ///
    /// Who: the token's issuer. After: `issued` and the issuer's balance
    /// are `amount` higher.
    ///
    /// Emits: `DayClosed` (public) first, where this is the first
    /// movement of a new day; `Transferred` (from the unissued address to
    /// the issuer's balance, `by` the issuer; to the issuer); then
    /// `Supply` (public).
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "max issued supply exceeded"; "amount
    /// must be more than zero"; "memo longer than 80 bytes"; "this
    /// address is frozen" (the issuer's own balance is frozen and the
    /// token is unrecallable, so the freeze binds the issuer); "amount
    /// too large" (the balance would pass 2^64 - 1).
    ///
    /// Returns THE TRANSFER'S NUMBER (`Seq`): the key of its entry in the
    /// history log (read back with the query service's `transfer`,
    /// `transfers`, `transfersOf`), larger than every number before it.
    ///
    /// THE LOG ENTRY IS PAID FOR BY THIS TRANSACTION: its row and its
    /// index rows are in this service's main state (5 rows of 211 bytes,
    /// billed as 316, for a transfer between two own balances with no
    /// memo and no data), and each new entry removes up to two entries
    /// older than 18 months, whose bytes are credited to this transaction
    /// (not to whoever wrote them).
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) -> Seq {
        run_transfer(Action::Mint {
            token: token_id,
            amount: amount.value,
            memo: memo.to_string(),
        })
    }

    /// BURN: the sender destroys `amount` of its own balance. It is the
    /// transfer rule run from the sender's own balance to `{issuer,
    /// issuer, 3}` (retired), which nothing ever leaves, with no data,
    /// flags 0 and terms 0. PROXIED like `transfer` where the token
    /// routes transfers to its issuer's service.
    ///
    /// - `token_id`: the number of the token whose amount is destroyed.
    /// - `amount`: in the token's smallest unit; more than 0.
    /// - `memo`: text for people, at most 80 bytes; kept in the event only.
    ///
    /// Who: any account, from its own balance. After: the balance is
    /// `amount` lower and the token's `retired` `amount` higher.
    ///
    /// Emits: `DayClosed` (public) first, where this is the first
    /// movement of a new day; `Transferred` (to the retired address; to
    /// the sender and the issuer); then `Supply` (public); the merkle
    /// event `proven` where the sender's balance has a standing order.
    ///
    /// Refused: as `transfer` from an own balance ("insufficient balance",
    /// "this address is frozen", ...).
    ///
    /// Returns the transfer's number (`Seq`), as `transfer` does;
    /// `Seq::NONE` (0) where the issuer's service did it.
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) -> Seq {
        run_transfer(Action::Burn {
            token: token_id,
            amount: amount.value,
            memo: memo.to_string(),
        })
    }

    /// THE ONE RULE THAT MOVES FUNDS: `amount` of a token from one
    /// address to another (`ONE-TRANSFER-DESIGN.md`, section (b)).
    ///
    /// The funds may leave `from` if the sender is its trustee and the
    /// address lets the trustee withdraw, or its beneficiary and it lets
    /// the beneficiary withdraw; an all-or-nothing address gives up all
    /// of itself or nothing; a frozen address gives up nothing. The
    /// token's issuer may take from any address of its token, frozen or
    /// not, unless the token has denied it the right.
    ///
    /// Arriving at an account's balance, they land if that account sent
    /// them or held them as trustee, or if it accepts the token and
    /// `flags` does not ask to wait; they fail if it rejects the token;
    /// and otherwise they wait, in a temporary escrow the sender holds
    /// for the receiver, until the receiver transfers that escrow to its
    /// balance (accepts) or either side transfers it back. Arriving at
    /// an escrow, they land if its trustee or its beneficiary sent them,
    /// if it takes deposits from anyone, or if the trustee's offer opens
    /// it; anything else fails. A frozen address takes nothing.
    ///
    /// `flags`: the bits of `TransferFlags`: 1 a merkle event for this
    /// transfer (one is also emitted where the address the funds leave
    /// has a standing order, see
    /// `setOrder`); 2 wait for the receiver's acknowledgement. A MERKLE
    /// EVENT MAKES THE TRANSFER PUBLIC: its token, addresses, amount,
    /// memo and data can be read and proven by anyone who names the two
    /// accounts, without signing in (`proof_key`).
    ///
    /// `terms`: THE TERMS THE SENDER EXPECTS of the escrow it pays into
    /// (`Terms`, the bits of `Escrow::terms`); 0 states nothing. Stated,
    /// and `to`
    /// an escrow, for every sender, its trustee included: a row that
    /// exists must have exactly these terms; a row this transfer opens
    /// under its trustee's offer must open with exactly these; and a row
    /// its trustee opens where it offers nothing for the kind OPENS WITH
    /// THESE TERMS (with 0, with both withdraw bits, 3). Otherwise: "the
    /// address's terms are not the terms the depositor expects". Not
    /// looked at where `to` is an own balance or the retired address.
    ///
    /// `memo` is text for people, at most 80 bytes. `data` is for
    /// programs (the page or service that reads the transfer): empty, or
    /// at most 256 bytes of well-formed pjson. Both are in the transfer's
    /// events and in no row.
    ///
    /// PROXIED where the token routes transfers to its issuer's service
    /// (`getToken(..).proxies & 1`): the issuer's `onTransfer` is asked
    /// first, and refuses, lets the built-in run, or does it itself.
    ///
    /// Arguments:
    /// - `token_id`: the token moved.
    /// - `from`: the address the funds leave. The sender must be its
    ///   trustee or its beneficiary with the matching withdraw bit, or
    ///   the token's issuer acting by its right. `{issuer, issuer, 2}`
    ///   (unissued) is a mint, the issuer's alone.
    /// - `to`: the address the funds are sent to. Never kind 1 and never
    ///   kind 2. An own balance: they land, wait or are refused as that
    ///   account set (`setState`). `{issuer, issuer, 3}` (retired): a
    ///   burn. An escrow: they land or are refused; it never waits.
    /// - `amount`: in the token's smallest unit; more than 0.
    /// - `memo`, `data`, `flags`, `terms`: above.
    ///
    /// After: `from` holds `amount` less; `to` (or, where the transfer
    /// waits, `{sender, receiver, 1, tag}`) holds `amount` more. A row
    /// left empty is removed unless it is an own balance, is kept at
    /// zero by its terms, is frozen or has a standing order.
    ///
    /// Emits, in this order: `DayClosed` (public, history) where this is
    /// the first counted movement of a new day; `Transferred` (history
    /// `transferred`; to the accounts of both addresses, and to the
    /// issuer of a token whose issuer sees all), whose `to` is where the
    /// funds are now; `Supply` (public) where the funds left unissued or
    /// arrived at retired; the merkle event `proven` where `flags & 1`
    /// or the row left has a standing order.
    ///
    /// Refused, with these words: "amount must be more than zero"; "memo
    /// longer than 80 bytes"; "data longer than 256 bytes"; "data is not
    /// valid pjson"; "no such transfer flags"; "not an address"; "from
    /// and to are the same"; "this kind of address cannot be named here"
    /// (`to` of kind 1 or 2); "token not found"; "this token is
    /// cancelled"; leaving: "not authorized" (the sender is no party of
    /// `from` and has no issuer's right), "insufficient balance", "this
    /// address is frozen", "the sender may not take from this address",
    /// "these funds leave only in full", "only the token's owner may do
    /// this" and "max issued supply exceeded" (from unissued); arriving:
    /// "the account has not accepted this token", "account does not
    /// exist", "the receiver rejects this token", "an escrow cannot
    /// acknowledge a transfer" (`flags & 2` to an escrow or to retired),
    /// "no such escrow, and the trustee does not offer one", "the
    /// trustee has not opened this escrow to deposits", "no such escrow
    /// terms", "the address's terms are not the terms the depositor
    /// expects", "amount too large".
    ///
    /// Returns THE TRANSFER'S NUMBER (`Seq`): the key of its entry in the
    /// history log (read back with the query service's `transfer`,
    /// `transfers`, `transfersOf`), larger than every number before it.
    /// `Seq::NONE` (0) where the token routes transfers to its issuer's
    /// service and that service did the transfer itself. A TRANSFER THAT
    /// WAITS is kept at `{sender, receiver, 1, tag}` with this number as
    /// the tag.
    ///
    /// THE LOG ENTRY IS PAID FOR BY THIS TRANSACTION: its row and its
    /// index rows are in this service's main state (5 rows of 211 bytes,
    /// billed as 316, for a transfer between two own balances with no
    /// memo and no data), and each new entry removes up to two entries
    /// older than 18 months, whose bytes are credited to this transaction
    /// (not to whoever wrote them).
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn transfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: TransferFlags,
        terms: Terms,
    ) -> Seq {
        run_transfer(Action::Transfer {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
            flags: flags.0,
            terms: terms.0,
        })
    }

    /// THE BASE TRANSFER: `transfer` as the built-in rule alone, never
    /// proxied. ONLY THE TOKEN'S ISSUER (that is its whole
    /// authentication), and only while the token proxies transfers. It
    /// is how an issuer's service moves funds in this service's ledger
    /// from inside `onTransfer` or at any other time: a fee, a seizure,
    /// a movement it decided on.
    ///
    /// - `token_id`, `from`, `to`, `amount`, `memo`, `data`, `flags`,
    ///   `terms`: as in `transfer`.
    ///
    /// Arguments, effects and events: those of `transfer`, run with the
    /// issuer as the sender (so by the issuer's right it takes from any
    /// address of the token; what arrives at an account's own balance
    /// still lands, waits or is refused as that account set).
    ///
    /// Refused: as `transfer`; and "only the token's owner may do this"
    /// (the sender is not the issuer); "this action of the token is not
    /// proxied" (`proxies & 1` is clear).
    ///
    /// Returns the transfer's number (`Seq`), as `transfer` does.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn baseTransfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: TransferFlags,
        terms: Terms,
    ) -> Seq {
        run_transfer(Action::BaseTransfer {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
            flags: flags.0,
            terms: terms.0,
        })
    }

    /// `setOrder` as the built-in rule alone, never proxied: the issuer's
    /// own standing order or escrow set-up in this service's ledger.
    /// Arguments, effects and events: those of `setOrder`, with the
    /// issuer as the sender (it must still be a party of `address`).
    ///
    /// - `token_id`, `address`, `on`, `terms`: as in `setOrder`.
    ///
    /// Who: only the token's issuer, and only while the token proxies
    /// set-up (`proxies & 4`). Refused otherwise: "only the token's owner
    /// may do this"; "this action of the token is not proxied".
    #[action]
    fn baseSetOrder(token_id: u32, address: Address, on: bool, terms: Option<Terms>) {
        run(Action::BaseSetOrder {
            token: token_id,
            addr: addr(&address),
            on,
            terms: terms.map(|terms| terms.0),
        });
    }

    /// `setOffer` as the built-in rule alone, never proxied: the issuer's
    /// own offer, as a trustee, in this service's ledger. Arguments,
    /// effects and events: those of `setOffer`, with the issuer as the
    /// sender.
    ///
    /// - `token_id`, `kind`, `terms`: as in `setOffer`.
    ///
    /// Who: only the token's issuer, and only while the token proxies
    /// set-up (`proxies & 4`). Refused otherwise: "only the token's owner
    /// may do this"; "this action of the token is not proxied".
    #[action]
    fn baseSetOffer(token_id: u32, kind: Kind, terms: Option<Terms>) {
        run(Action::BaseSetOffer {
            token: token_id,
            kind: kind.0,
            terms: terms.map(|terms| terms.0),
        });
    }

    /// What this service's own ledger holds at any address of the token,
    /// for the token's issuer, while the token proxies reads: `getEscrow`
    /// without asking the issuer's `onRead`, and for any `address`, not
    /// only those the issuer is a party of. Changes nothing.
    ///
    /// - `token_id`: the number of the token the address is read in; the
    ///   sender must be its issuer.
    /// - `address`: the address read: any address of the token, whoever its
    ///   parties are.
    ///
    /// Refused: "token not found"; "only the token's owner may do this";
    /// "this action of the token is not proxied" (`proxies & 8` is
    /// clear); "not an address".
    #[action]
    fn baseGetEscrow(token_id: u32, address: Address) -> crate::Escrow {
        held_at(get_sender(), token_id, &addr(&address), true)
    }

    /// THE ISSUER'S OWN ACCOUNT OF A MOVEMENT of a token whose transfers
    /// its service runs: emitted as this service's transfer event for
    /// that token, with flag 128 ("by the issuer's override"), which no
    /// movement this service made has. Only the token's issuer, while
    /// the token proxies transfers. It changes nothing stored and is
    /// never a merkle event.
    ///
    /// - `token_id`: the number of the token the movement is of; the sender
    ///   must be its issuer.
    /// - `data`: bytes for programs, as a transfer carries them: empty, or
    ///   at most 256 bytes of well-formed pjson. Kept in the event only.
    /// - `from`, `to`: the two addresses of the movement as the issuer
    ///   tells it. They are checked for form only; no row is read.
    /// - `amount`: in the token's smallest unit; more than 0.
    /// - `memo`: at most 80 bytes. `data`: empty or at most 256 bytes of
    ///   well-formed pjson.
    ///
    /// Emits: `Transferred` with `flags` 128, both terms 0 and `by` the
    /// issuer (history `transferred`), to the accounts of the two
    /// addresses and the issuer. A view shows it as history and applies
    /// it to no balance.
    ///
    /// Refused: "amount must be more than zero"; the memo and data
    /// refusals of `transfer`; "not an address"; "token not found"; "this
    /// token is cancelled"; "only the token's owner may do this"; "this
    /// action of the token is not proxied".
    ///
    /// Returns the number (`Seq`) of the log entry made for it (marked
    /// with flags 128, the issuer's own account of a movement).
    #[action]
    fn issuerEvent(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
    ) -> Seq {
        run_transfer(Action::IssuerEvent {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
        })
    }

    /// WHAT THE TOKEN PROXIES: the groups of its actions that ask the
    /// issuer's service first (1 transfer and burn, 2 accept, 4 setOrder
    /// and setOffer, 8 getBalance and getEscrow), within what the token
    /// may proxy. Issuer only. Never proxied itself.
    ///
    /// - `token_id`: the number of the token whose routing is set.
    /// - `proxies`: the whole new value of the token's `proxies` byte
    ///   (`Proxies`; not bits to add): every bit set must be in
    ///   `may_proxy`; 0 stops all proxying for now.
    ///
    /// A proxied action calls, on the issuer's account, `onTransfer`,
    /// `onAccept`, `onSetOrder`, `onSetOffer` or `onRead`
    /// (`psibase::services::tokens::issuer`); the handler aborts
    /// (refused), answers "continue" (the built-in runs) or "handled"
    /// (it does not).
    ///
    /// Emits: `ProxiesSet` (public; stored as `tokenLog` kind 11) where
    /// the value changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "the token may not proxy this".
    #[action]
    fn setProxies(token_id: u32, proxies: Proxies) {
        run(Action::SetProxies {
            token: token_id,
            proxies: proxies.0,
        });
    }

    /// The issuer gives up, FOR GOOD, the right to proxy these groups.
    /// A token that may proxy nothing is never routed to its issuer's
    /// service, whatever that service becomes.
    ///
    /// - `token_id`: the number of the token that gives the right up.
    /// - `bits`: the groups given up (the bits of `setProxies`). They are
    ///   taken out of `may_proxy` and out of `proxies`. Giving up 2
    ///   (accept) makes the token open to all: what `allowHolder` and
    ///   `denyHolder` recorded stops binding. WITH 0 NOTHING IS GIVEN UP,
    ///   AND THE CALL ACTS AS
    ///   `setProxies(token_id, 0)`: `proxies` becomes 0 (all proxying
    ///   stops for now) and `may_proxy` is unchanged.
    ///
    /// Emits: `ProxiesSet` (public; stored as `tokenLog` kind 11) where
    /// anything changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "the token may not proxy this" (a bit
    /// above 8).
    #[action]
    fn giveUpProxy(token_id: u32, bits: Proxies) {
        run(Action::GiveUpProxy {
            token: token_id,
            bits: bits.0,
        });
    }

    /// CANCELS THE ISSUANCE, for good. Issuer only, unless it gave the
    /// right up (`setTokenConf` with 4, uncancellable). From now on every action of the
    /// token is refused for everybody, the issuer included, and what is
    /// stored of it is removed by `sweep`: by the issuer at once, by
    /// anyone after `days` (0 to 30). Holders lose what they held.
    ///
    /// - `token_id`: the number of the token whose issuance is cancelled.
    /// - `days`: how long only the issuer may sweep, 0 to 30. The token's
    ///   `cancelled` becomes the block's time plus `days` × 86,400
    ///   seconds (the deadline; never 0).
    ///
    /// After: `getToken`, `getBalance` and `getEscrow` still answer;
    /// every other action of the token says "this token is cancelled".
    ///
    /// Emits: `Cancelled` with the deadline (public; stored as `tokenLog`
    /// kind 12).
    ///
    /// Refused: "token not found"; "this token is cancelled" (already);
    /// "only the token's owner may do this"; "token is uncancellable";
    /// "at most 30 days".
    #[action]
    fn cancel(token_id: u32, days: u8) {
        run(Action::Cancel {
            token: token_id,
            days,
        });
    }

    /// REMOVES WHAT IS STORED OF A CANCELLED TOKEN: the rows at
    /// `rows`, the offers `offers`, what the issuer recorded for
    /// `holders`, and with `record` the token's record itself (when no
    /// funds of it are left); at most 32 things in all. The caller names
    /// them: the query service lists what is left. By the issuer from
    /// the cancellation, by anyone from its deadline; and by anyone at
    /// any time for a token whose record is already gone. (What becomes
    /// of the storage freed is the network's billing service's rule, not
    /// this service's.)
    ///
    /// - `token_id`: the number of the cancelled token to clean up.
    /// - `rows`: addresses whose rows are removed, with whatever they
    ///   hold; each lowers the token's `issued` by its amount.
    /// - `offers`: offers (`setOffer`) to remove, by trustee and kind.
    /// - `holders`: accounts whose record by the issuer (`allowHolder`,
    ///   `denyHolder`) is
    ///   removed.
    /// - `record`: true removes the token's record, its totals and its
    ///   icon; taken only when `issued == retired`. It is done after the
    ///   other items of the same call. THE NAME'S ROW STAYS: the issuer
    ///   can give that name to no other token, and no reader finds a
    ///   token by it.
    ///
    /// An item that is not stored is skipped without error.
    ///
    /// Emits: per row `Swept` (to the row's accounts); per offer
    /// `OfferSet` with no terms (public); per holder `HolderSet` with 0
    /// (to the account and the issuer); for the record `TokenRemoved`
    /// (public); and `Supply` (public) where rows that held funds went
    /// and the record stays.
    ///
    /// Refused: "too many rows in one sweep" (more than 32 items); "this
    /// token is not cancelled"; "only the issuer sweeps before the
    /// deadline"; "token not found" (no such number, or `record` for a
    /// record already gone); "not an address"; "funds of this token are
    /// left".
    #[action]
    fn sweep(
        token_id: u32,
        rows: Vec<Address>,
        offers: Vec<crate::OfferKey>,
        holders: Vec<AccountNumber>,
        record: bool,
    ) {
        let mut items: Vec<SweepItem> = rows.iter().map(|a| SweepItem::Row(addr(a))).collect();
        items.extend(offers.iter().map(|o| SweepItem::Offer {
            trustee: o.trustee.value,
            kind: o.kind.0,
        }));
        items.extend(holders.iter().map(|h| SweepItem::Holder(h.value)));
        if record {
            items.push(SweepItem::Record);
        }
        run(Action::Sweep {
            token: token_id,
            items,
        });
    }

    /// Sets or clears the sender's own standing order for merkle events
    /// on an address it is the trustee or the beneficiary of: while it
    /// is set, every transfer out of that address emits a merkle event,
    /// whoever makes it. Not a transfer; it changes no amount.
    ///
    /// It is also how an escrow is SET UP BEFORE IT IS FUNDED: where the
    /// address has no row, its trustee's `setOrder(.., true, terms)`
    /// opens it, empty, with `terms` (or, with none given, the terms the
    /// trustee offers for the kind, or the default). Only the trustee
    /// creates an escrow in its namespace; an account opens its own
    /// balance by `accept`, never here. On a row that exists, `terms` is
    /// left out.
    ///
    /// AN ESCROW OPENED EMPTY WITH NO ORDER TO CLEAR: the trustee's
    /// `setOrder(.., false, terms)` on an address with no row opens it,
    /// empty, with `terms` and no standing order. The terms must have
    /// the bit that keeps the row at zero (32): a row with nothing in it
    /// and no order is otherwise not stored. (With `on` false and no
    /// terms, or by the beneficiary, nothing happens, as before.)
    ///
    /// - `token_id`: the number of the token the address is read in.
    /// - `address`: the address the order is on. The sender must be its
    ///   trustee or its beneficiary. Not the unissued or retired address.
    /// - `on`: true sets the sender's own order bit on the row (`orders`
    ///   bit 1 for the trustee, 2 for the beneficiary, both for an
    ///   account that is both); false clears it. Setting what is set, and
    ///   clearing where there is no row, do nothing.
    /// - `terms`: only for opening a row: the terms the new escrow gets
    ///   (the bits of `Escrow::terms`: at least one of 1 and 2, and none
    ///   but 1, 2, 4, 8, 32, 64). None: the terms the trustee offers for the
    ///   kind, or else 3 (both may withdraw). Where the trustee offers
    ///   the kind, given terms must equal the offer's. On a row that
    ///   exists: none, or exactly the row's terms.
    ///
    /// After: the row has the new orders. A row with a standing order is
    /// kept when it is empty; clearing the last order of an empty escrow
    /// removes it (unless its terms keep it at zero or it is frozen).
    ///
    /// PROXIED where the token routes set-up to its issuer's service
    /// (`proxies & 4`): the issuer's `onSetOrder` is asked first.
    ///
    /// Emits: `OrdersSet` (to the accounts of the address) where the
    /// orders changed or the row was opened, with the row's terms and
    /// its orders.
    ///
    /// Refused: "not an address"; "token not found"; "this token is
    /// cancelled"; "not authorized" (the sender is no party of the
    /// address); "no such escrow terms" (bad `terms`, or terms that are
    /// not the row's or the offer's); and to open a row: "this kind of
    /// address cannot be named here" (kind 1), "the account has not
    /// accepted this token" (an own balance, or the trustee has not
    /// accepted), "no such escrow, and the trustee does not offer one"
    /// (the sender is the beneficiary), "account does not exist" (the
    /// beneficiary), "an escrow opened empty needs the term that keeps it
    /// at zero (32)" (`on` false with terms that lack it).
    #[action]
    fn setOrder(token_id: u32, address: Address, on: bool, terms: Option<Terms>) {
        run(Action::SetOrder {
            token: token_id,
            addr: addr(&address),
            on,
            terms: terms.map(|terms| terms.0),
        });
    }

    /// The token's issuer freezes or unfreezes an address: frozen, it
    /// takes nothing in and lets nothing out, for everybody but the
    /// issuer. Freezing is refused once the token is unfreezable;
    /// unfreezing never is.
    ///
    /// - `token_id`: the number of the token the address is frozen in; a
    ///   freeze covers one token.
    /// - `address`: any address of the token that has a row (an own
    ///   balance, an escrow, a waiting transfer). Not unissued or retired.
    /// - `frozen`: true sets `orders` bit 4 on the row, false clears it.
    ///   Setting what is set does nothing; unfreezing where there is no
    ///   row does nothing.
    ///
    /// While frozen: a transfer from or to the address by anybody but the
    /// issuer acting by its right says "this address is frozen" (it
    /// never waits), and the row is kept even when empty. An issuer of
    /// an unrecallable token is bound by the freeze like anyone.
    ///
    /// Who: the token's issuer. Never proxied.
    ///
    /// Emits: `OrdersSet` (to the accounts of the address) where the bit
    /// changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "not an address"; "token is
    /// unfreezable"; and where there is no row to freeze: "the account
    /// has not accepted this token" (an own balance), "no such escrow,
    /// and the trustee does not offer one" (an escrow).
    #[action]
    fn freeze(token_id: u32, address: Address, frozen: bool) {
        run(Action::Freeze {
            token: token_id,
            addr: addr(&address),
            frozen,
        });
    }

    /// ACCEPTING A TOKEN: the sender agrees to the terms of the token's
    /// issuer, which is what lets it hold the token at all: its own
    /// balance, and anything it holds for others. It opens the sender's
    /// balance, empty, which stays from then on. An account that has not
    /// accepted a token is paid nothing into its balance (what is sent
    /// to it is held under the sender) and claims nothing.
    ///
    /// - `token_id`: the number of the token the sender accepts.
    ///
    /// While the issuer keeps its say over who holds the token
    /// (`may_proxy & 2`): where it rejected the sender in advance
    /// (`denyHolder`) this fails; where it approved the sender
    /// (`allowHolder`) it
    /// succeeds; with nothing recorded and accept proxied (`proxies &
    /// 2`), the issuer's `onAccept(token_id, account)` is asked: it
    /// aborts (refused, with its words), answers "continue" (the balance
    /// is opened), or answers "handled" (no balance row is opened here:
    /// the issuer keeps its own record).
    ///
    /// Who: any account, for itself. After: the sender's own balance row
    /// exists (amount 0, deposits by others wait: "ask") and is never
    /// removed again. Accepting twice does nothing and emits nothing.
    ///
    /// Emits: `Accepted`, to the sender, and to
    /// the issuer where the token lets its issuer see all.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "the issuer
    /// has rejected this account"; or the words of the issuer's service.
    #[action]
    fn accept(token_id: u32) {
        run(Action::Accept { token: token_id });
    }

    /// THE ISSUER APPROVES AN ACCOUNT, in advance of its accepting the
    /// token: the account's `accept` then succeeds without the issuer's
    /// service being asked. One of three verbs over the issuer's record
    /// for an account (`HolderTable`): `allowHolder` records "approved",
    /// `denyHolder` records "rejected", `forgetHolder` takes the record
    /// away. None of them does anything to what an account already
    /// holds.
    ///
    /// - `token_id`: the number of the token the record is for.
    /// - `account`: the account the record is about; it must exist where
    ///   a record is first made.
    ///
    /// Who: the token's issuer. Never proxied. The record is read only
    /// by `accept`, and binds only while accept is in the token's
    /// `may_proxy` (bit 2): once the token is open to all, no record is
    /// made.
    ///
    /// Emits: `HolderSet` with 1 (to the account and the issuer) where
    /// the record changed; recording what is recorded already is
    /// nothing.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "the token is open to all"; "account
    /// does not exist".
    #[action]
    fn allowHolder(token_id: u32, account: AccountNumber) {
        run(Action::SetHolder {
            token: token_id,
            account: account.value,
            holder: Some(tokens_core::Holder::Approved),
        });
    }

    /// THE ISSUER REJECTS AN ACCOUNT, in advance of its accepting the
    /// token: the account's `accept` then fails ("the issuer has rejected
    /// this account"). An account that accepted before keeps what it
    /// holds and goes on using it (the issuer's tool there is `freeze`).
    ///
    /// - `token_id`, `account`: as in `allowHolder`.
    ///
    /// Who, and when it binds: as `allowHolder`.
    ///
    /// Emits: `HolderSet` with 2 (to the account and the issuer) where
    /// the record changed.
    ///
    /// Refused: as `allowHolder`.
    #[action]
    fn denyHolder(token_id: u32, account: AccountNumber) {
        run(Action::SetHolder {
            token: token_id,
            account: account.value,
            holder: Some(tokens_core::Holder::Rejected),
        });
    }

    /// THE ISSUER TAKES ITS RECORD FOR AN ACCOUNT AWAY: nothing is
    /// recorded for the account from now on (its `accept` asks the
    /// issuer's service where accept is proxied, and otherwise
    /// succeeds). Never refused for a token that is open to all: it is
    /// how the records of such a token are cleared.
    ///
    /// - `token_id`: the number of the token the record is for.
    /// - `account`: the account whose record goes. With no record there
    ///   is nothing to do, and nothing is emitted.
    ///
    /// Who: the token's issuer. Never proxied.
    ///
    /// Emits: `HolderSet` with 0 (to the account and the issuer) where a
    /// record was removed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this".
    #[action]
    fn forgetHolder(token_id: u32, account: AccountNumber) {
        run(Action::SetHolder {
            token: token_id,
            account: account.value,
            holder: None,
        });
    }

    /// What happens to strangers' deposits of this token into the
    /// sender's balance from now on: 0 they wait, held under their
    /// sender; 1 they land; 2 they fail. For an account that has accepted
    /// the token (`accept`). What it holds and what already waits are
    /// untouched.
    ///
    /// - `token_id`: the number of the token the setting is for; each token
    ///   has its own.
    /// - `state`: 0 ASK (the default): a deposit by another account waits
    ///   in `{sender, receiver, 1, tag}` until the receiver takes it. 1
    ///   ACCEPT: it lands, unless the transfer asks to wait (`flags & 2`).
    ///   2 REJECT: it is refused ("the receiver rejects this token").
    ///
    /// It is stored as the arrival bits of the sender's own balance row
    /// (`terms` bit 4 for accept, 16 for reject). It does not bind what
    /// the account sends itself, nor funds coming back from an address it
    /// was the trustee of: those always land. Never proxied.
    ///
    /// Emits: `StateSet` (to the sender alone) where the state changed.
    ///
    /// Refused: "no such state" (above 2); "token not found"; "this token
    /// is cancelled"; "the account has not accepted this token".
    #[action]
    fn setState(token_id: u32, state: u8) {
        let state = match State::from_u8(state) {
            Some(state) => state,
            None => abort_message(Error::BadState.message()),
        };
        run(Action::SetState {
            token: token_id,
            state,
        });
    }

    /// The sender, as a trustee, offers escrows of `kind` in this token
    /// to anyone, for any beneficiary, on these terms (bits: 1 the
    /// trustee may withdraw, 2 the beneficiary may withdraw, 4 anyone
    /// may deposit, 32 kept when empty, 64 all or nothing). No terms
    /// withdraws the offer. Escrows already open keep theirs.
    ///
    /// - `token_id`: the number of the token the offer is in.
    /// - `kind`: the address type offered: 0, or 16 to 255.
    /// - `terms`: the terms every escrow `{sender, anyone, kind[, tag]}`
    ///   opens with from now on: at least one of bits 1 and 2, and no bit
    ///   but 1, 2, 4, 8, 32, 64 (8: the trustee links the rows'
    ///   transfers by counterparty). None withdraws the offer.
    ///
    /// AN OFFER is the trustee's standing consent to rows being opened in
    /// its namespace by others: with an offer, the beneficiary's deposit
    /// opens the row, and so does a stranger's where the terms have bit
    /// 4. With none, only the trustee's own transfer or `setOrder` opens
    /// a row of that kind. Who: any account that has accepted the token.
    ///
    /// PROXIED where the token routes set-up to its issuer's service
    /// (`proxies & 4`): the issuer's `onSetOffer` is asked first.
    ///
    /// Emits: `OfferSet` (public) where the offer changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "this kind
    /// of address cannot be named here" (kind 1 to 15); "no such escrow
    /// terms"; "the account has not accepted this token".
    #[action]
    fn setOffer(token_id: u32, kind: Kind, terms: Option<Terms>) {
        run(Action::SetOffer {
            token: token_id,
            kind: kind.0,
            terms: terms.map(|terms| terms.0),
        });
    }

    /// THE ISSUER GIVES RIGHTS UP, FOR GOOD: turns settings of its token
    /// on. A setting is named here as everywhere, by its bit's VALUE
    /// (`TokenSettings`, what `createWith` takes and `TokenRow::flags`
    /// shows): 1 unrecallable (the issuer gives up its right to transfer
    /// from any address), 2 unfreezable (it gives up freezing), 4
    /// uncancellable (it gives up cancelling the issuance).
    ///
    /// - `token_id`: the number of the token whose settings are turned on.
    /// - `setting`: the bits to turn ON: one of 1, 2, 4, or several
    ///   together (3, 5, 6, 7). A bit that is on already is nothing new.
    ///   NOTHING TURNS A SETTING OFF: there is no argument for it.
    ///
    /// None can be set while the token may still proxy anything
    /// (`giveUpProxy` first). 16 (the issuer sees all) is fixed when the
    /// token is created and is refused here, alone or with others.
    ///
    /// Who: the token's issuer. Never proxied.
    ///
    /// Emits: `TokenFlagsSet` with the whole settings byte (public;
    /// stored as `tokenLog` kind 1) where the byte changed, once for the
    /// call; nothing where every bit named was on already.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "no such setting" (0, or any bit other
    /// than 1, 2, 4, 16); "this setting is fixed when the token is
    /// created" (16); "give up every proxy right first".
    #[action]
    fn setTokenConf(token_id: u32, setting: TokenSettings) {
        run(Action::SetTokenConf {
            token: token_id,
            setting: setting.0,
        });
    }

    /// THE ISSUER'S LIST OF EVERY TRANSFER OF ITS TOKEN, turned on or off
    /// (the setting `TokenSettings::KEEPS_HISTORY`, 8; read with the
    /// query `tokenHistory`). While it is on, every transfer, sweep and
    /// change of the token is also listed for its issuer, at one more row
    /// of 23 bytes each, paid by the transaction that makes the entry.
    /// Entries are listed from the moment it is on, never the ones
    /// before; turning it off removes none, and the list is read only
    /// while it is on.
    ///
    /// - `token_id`: the token; the sender must be its issuer.
    /// - `on`: true turns the list on, false off. What it is already
    ///   changes nothing and emits nothing.
    ///
    /// Who: the token's issuer, of a token created to let its issuer see
    /// all (settings bit 16); while the token is proxied or not (it gives
    /// no right up).
    ///
    /// Emits: `TokenFlagsSet` (public), where it changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "only a token created to let its
    /// issuer see all keeps a history for its issuer".
    #[action]
    fn setHistory(token_id: u32, on: bool) {
        run(Action::SetHistory {
            token: token_id,
            on,
        });
    }

    /// REMOVES EXPIRED ENTRIES OF THE HISTORY LOG: up to `n`, at most 64,
    /// of the entries older than 18 months (548 days, counted from the
    /// entry's own block to this one), oldest first, each with its index
    /// rows. Answers how many it removed. (Every new entry removes up to
    /// two by itself; this is for whoever wants the rest gone.)
    ///
    /// - `n`: the most entries to remove; above 64 it is taken as 64; 0,
    ///   or nothing expired, answers 0 and refuses nothing.
    ///
    /// Who: anyone. THE BYTES FREED ARE CREDITED TO THE CALLER'S
    /// TRANSACTION (its payer), not to whoever wrote the entries. A
    /// transfer that still waits keeps its address row and its funds when
    /// its entry goes; its memo and data go with the entry.
    ///
    /// Emits nothing. Never refused.
    #[action]
    fn cleanLog(n: u32) -> u32 {
        match run(Action::CleanLog { n }) {
            Done::Cleaned(gone) => gone,
            _ => 0,
        }
    }

    /// THE TOKEN'S ICON: sets it, or puts another in its place. The icon
    /// is the HANDLE of an image file in the content store (the Files
    /// app, `ipfs`), in binary; the image itself is never given to this
    /// service.
    ///
    /// - `token_id`: the number of the token the icon is for.
    /// - `handle`: the 36 bytes of the file's content id
    ///   (`psibase::PackageHandle`, `psibase::files_format::Cid::to_bytes`:
    ///   version 1, codec 0x55 or 0x70, 0x12, 0x20, then the sha-256).
    ///   Whoever sends this stored the file first and has its handle from
    ///   the store.
    ///
    /// THE FILE MUST BE IN THE STORE, AND AT MOST 32 KiB (32,768 stored
    /// bytes): this service asks the store for the file's size (the
    /// Files app's query service, `ipfs+1`: `fileSize(handle)`, which
    /// answers for a file every node has a record of) and refuses a
    /// handle the store has no file under, or a larger file. What kind
    /// of image the bytes are is not known here (the wallet's plugin
    /// checks what a person uploads: png, jpeg or webp). The file is
    /// asked for when the icon is set: one that is taken out of the
    /// store later is shown as no icon.
    ///
    /// Who: the token's issuer, at any time; the icon may change. After:
    /// the handle is the token's icon (`IconTable`; the query service's
    /// `Token.icon`). A page asks for the image through its own host,
    /// at `/proxy/ipfs/ipfs/<the handle as text>`. The handle
    /// the token has already changes nothing.
    ///
    /// Emits: `IconSet` with the handle (public) where it changed.
    ///
    /// Refused: "not a content id"; "token not found"; "this token is
    /// cancelled"; "only the token's owner may do this"; "the icon's file
    /// is not in the file store: store it first"; "an icon's file is at
    /// most 32,768 bytes".
    #[action]
    fn setIcon(token_id: u32, handle: PackageHandle) {
        run(Action::SetIcon {
            token: token_id,
            handle,
        });
    }

    /// Takes the token's icon away: the token then has none. (The file
    /// is the content store's and is not touched.)
    ///
    /// - `token_id`: the number of the token whose icon is taken away.
    ///
    /// Who: the token's issuer. Emits: `IconRemoved` (public).
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "token has no icon".
    #[action]
    fn removeIcon(token_id: u32) {
        run(Action::RemoveIcon { token: token_id });
    }

    /// WHAT THE TOKEN IS, IN ITS ISSUER'S WORDS: three short texts a
    /// wallet shows beside the token's unique name, so that no code of
    /// the issuer's is asked for them (gofractally/psibase#2987). The
    /// three are given together and replace what was said before; an
    /// empty text takes that one away, and three empty texts take the
    /// row away.
    ///
    /// - `token_id`: the number of the token described.
    /// - `display_name`: what the issuer calls the token ("Bond due 13
    ///   December 2027"). At most 32 bytes.
    /// - `description`: what the token is. At most 60 characters (at
    ///   most 240 bytes).
    /// - `rim`: the words on its coin's rim ("2027 · 12 · 13"). At most
    ///   16 bytes.
    ///
    /// Each is ONE LINE of UTF-8: no control character (U+0000 to
    /// U+001F, U+007F to U+009F) and no line or paragraph separator
    /// (U+2028, U+2029). Nothing else about the text is judged here
    /// (marks that turn the direction of writing are the showing
    /// program's to deal with). NONE IS
    /// UNIQUE AND NONE IS THE TOKEN'S IDENTITY: two tokens may say the
    /// same words, and a wallet shows them as text beside the unique
    /// name (`issuer.name`), never in its place and never as an
    /// account.
    ///
    /// Who: the token's issuer, at any time; the words may change.
    /// After: `WordsTable` holds the three (the query service's
    /// `tokensDisplay`), and the issuer's log has a `Described` line. The words the token has already change
    /// nothing.
    ///
    /// Emits: `Described` with the token's number only (public) where
    /// the words changed: a reader that shows the token asks for them.
    ///
    /// Refused: "display name longer than 32 bytes"; "description longer
    /// than 60 characters"; "rim longer than 16 bytes"; "not one line of
    /// text"; "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this".
    #[action]
    fn describe(token_id: u32, display_name: String, description: String, rim: String) {
        run(Action::Describe {
            token: token_id,
            display_name,
            description,
            rim,
        });
    }

    /// THE SENDER'S MARK: sets it, or puts another in its place. A mark
    /// is the HANDLE of an image file in the content store, in binary,
    /// under an icon's rule (`setIcon`): the file is in the store when
    /// the mark is set and is at most 32 KiB (32,768 stored bytes). A
    /// wallet shows it as the back of the coins of the tokens the
    /// account issues.
    ///
    /// - `handle`: the 36 bytes of the file's content id, as `setIcon`'s.
    ///
    /// Who: any account, for itself: the row is keyed by the sender, so
    /// nobody sets another's. After: `MarkTable` holds the handle for
    /// the sender (the query service's `marks`). The handle the account
    /// has already changes nothing.
    ///
    /// Emits: `MarkSet` with the account and the handle (public) where
    /// it changed.
    ///
    /// Refused: "not a content id"; "the mark's file is not in the file
    /// store: store it first"; "a mark's file is at most 32,768 bytes".
    #[action]
    fn setMark(handle: PackageHandle) {
        run(Action::SetMark { handle });
    }

    /// Takes the sender's mark away: the account then has none. (The
    /// file is the content store's and is not touched.)
    ///
    /// Who: any account, for itself. Emits: `MarkRemoved` with the
    /// account (public).
    ///
    /// Refused: "the account has no mark".
    #[action]
    fn removeMark() {
        run(Action::RemoveMark);
    }

    /// THE SENDER'S NAME FOR A KIND OF ACCOUNT IT KEEPS: an exchange
    /// that keeps people's tokens in accounts of kind 16 says "Trading
    /// balance" once, here, and a wallet shows that under the
    /// exchange's account name in place of the number, with no code of
    /// the exchange's asked.
    ///
    /// - `kind`: the kind named: 16 to 255 (the kinds below are the
    ///   token rule's own and are named by whoever shows them).
    /// - `name`: the name: at most 24 bytes, one line of UTF-8 (no
    ///   control character and no line or paragraph separator, as
    ///   `describe`'s texts). Empty takes the name away.
    ///
    /// The name is across every token: a kind is the trustee's. IT IS
    /// THE TRUSTEE'S WORD ABOUT ITS OWN ACCOUNTS and is shown as text
    /// beside the trustee's account name, never as an account.
    ///
    /// Who: any account, for the kinds of account IT keeps: the row is
    /// keyed by (sender, kind). After: `KindNameTable` holds the name
    /// (the query service's `kindNames`). The name the kind has already
    /// changes nothing.
    ///
    /// Emits: `KindNamed` with the trustee, the kind and the name
    /// (public; an empty name: it was taken away) where it changed.
    ///
    /// Refused: "a trustee names its kinds of account from 16 up";
    /// "kind name longer than 24 bytes"; "not one line of text".
    #[action]
    fn nameKind(kind: u8, name: String) {
        run(Action::NameKind { kind, name });
    }

    /// THE TWO TOKENS A TOKEN STANDS FOR: a pool's share stands for the
    /// pool's two tokens, and a wallet draws its coin from the two.
    ///
    /// - `token_id`: the number of the token that stands for the two.
    /// - `a`, `b`: the two tokens' numbers. Each is a token that exists
    ///   when this is said (a cancelled one too), is not `token_id`, and
    ///   is not the other. `setHalves(token_id, 0, 0)` TAKES THE HALVES
    ///   AWAY: the row is removed and the token stands for none (as an
    ///   empty name does in `nameKind`; there is no action of its own).
    ///
    /// IT IS THE ISSUER'S WORD AND NOTHING HERE HOLDS IT TRUE: this
    /// service does not know what a share can be redeemed for. A half
    /// whose record is swept later is still named in the row: a reader
    /// that finds no such token shows that half plain.
    ///
    /// Who: the token's issuer, at any time. After: `HalvesTable` holds
    /// the two (the query service's `tokensDisplay`), and the issuer's
    /// log has a `HalvesSet` line. The halves the token has already
    /// change nothing.
    ///
    /// Emits: `HalvesSet` with the token and the two numbers (public;
    /// both 0: taken away) where they changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "the halves are two other tokens that
    /// exist".
    #[action]
    fn setHalves(token_id: u32, a: u32, b: u32) {
        run(Action::SetHalves {
            token: token_id,
            a,
            b,
        });
    }

    /// THE ISSUER NAMES ITS TOKEN, ONCE: a name is never changed. Issuer
    /// only, at any time after the token is created. Never proxied.
    ///
    /// - `token_id`: the number of the token that is named.
    /// - `name`: the name, one 64-bit number: the code of a text of at
    ///   most 18 characters `a`-`z`, `0`-`9` and `-`, a letter first
    ///   (`TokenName`; in JSON, the text). Unique for the issuer. An
    ///   issuer groups its tokens with a hyphen inside the name
    ///   (`btc-main`, `usd-savings`).
    ///
    /// The token is then called `issuer.name`, and by the name alone
    /// where it is the issuer's account name (`psi.psi` is `psi`); until
    /// its issuer names it, `issuer.#number`.
    ///
    /// THE NUMBER MUST BE THE EXACT CODE OF A NAME'S TEXT: 0, and a
    /// number whose text does not encode back to it, are refused, so no
    /// stored name is without its text and no two stored numbers read
    /// as one text. Whoever sends this action makes the number from text
    /// with the coder, which gives only exact codes: `from_exact` of the
    /// SDK's `psibase::services::token_types::TokenName`, the type of
    /// this argument (inside this package the rules' own type of the
    /// same name, `tokens_core::name::TokenName`, makes the same number
    /// with its `parse`).
    ///
    /// Emits: `NameSet` (public).
    ///
    /// Refused: "not a token name" (the number 0, or a number that is no
    /// name's code); "token not found";
    /// "this token is cancelled"; "only the token's owner may do this";
    /// "the token is named already"; "the issuer has used this name
    /// before" (a name is given once: also the name of a token that was
    /// cancelled and swept is not given again).
    #[action]
    fn setName(token_id: u32, name: crate::TokenName) {
        let Some(name) = tokens_core::name::TokenName::from_number(name.value) else {
            abort_message(Error::BadName.message());
        };
        run(Action::SetName {
            token: token_id,
            name,
        });
    }

    /// The name a token's issuer gave it, or nothing (no such token, or
    /// not named). Public: anyone may ask. Changes nothing; never
    /// proxied.
    ///
    /// - `token_id`: the number of the token asked about.
    #[action]
    fn getName(token_id: u32) -> Option<crate::IssuerName> {
        let chain = reading();
        let name = chain.name(token_id)?;
        let issuer = chain.token(token_id)?.issuer;
        Some(crate::IssuerName {
            issuer: AccountNumber::new(issuer),
            name: crate::TokenName::new(name.number()),
        })
    }

    /// The number of the token `issuer` gave this `name` to, or nothing
    /// (also for the number 0, which is no name, and for a name whose
    /// token was cancelled and its record swept: there is no such token
    /// any more, though the issuer cannot give the name again). Public:
    /// anyone may ask. Changes nothing; never proxied.
    ///
    /// - `issuer`: the account that issues the token and gave it the name.
    /// - `name`: the name the issuer gave the token, as its 64-bit number
    ///   (`TokenName`; in JSON, the text: "usd-savings").
    #[action]
    fn getNamed(issuer: AccountNumber, name: crate::TokenName) -> Option<u32> {
        let name = tokens_core::name::TokenName::from_number(name.value)?;
        let chain = reading();
        let token = chain.named(issuer.value, &name)?;
        // (The name's row outlives the token's record.)
        chain.token(token).map(|_| token)
    }

    // What other services read. These open the tables for reading only:
    // they are also called from queries, where nothing may be opened for
    // writing.

    /// A token: its record (issuer, settings, what it proxies and may
    /// proxy, whether it is cancelled) and its totals. NEVER PROXIED: a
    /// caller reads here what a token routes to its issuer before
    /// touching it. Nothing: there is no token of that number (never
    /// created, or cancelled and its record swept). A cancelled token is
    /// still answered, with `cancelled` not 0. Public: anyone may ask.
    ///
    /// - `token_id`: the number of the token asked about.
    #[action]
    fn getToken(token_id: u32) -> Option<TokenRow> {
        let chain = reading();
        let t = chain.token(token_id)?;
        let totals = chain.totals(token_id);
        Some(TokenRow {
            id: t.id,
            precision: t.precision,
            flags: TokenSettings(t.flags),
            proxies: Proxies(t.proxies),
            may_proxy: Proxies(t.may_proxy),
            issuer: AccountNumber::new(t.issuer),
            issued: totals.issued,
            retired: totals.retired,
            max_issued: t.max_issued,
            cancelled: t.cancelled,
        })
    }

    /// The amount in `account`'s own balance of the token, in the token's
    /// smallest unit; 0 where the account has no balance row. `getEscrow`
    /// for the address `{account, account, 0}`, the amount alone.
    ///
    /// - `token_id`: the number of the token the balance is of.
    /// - `account`: the account whose own balance is read.
    ///
    /// Who is answered: `account` itself, a sub-account of it (its query
    /// service, `account+1`), and the issuer of a token whose issuer sees
    /// all. Anybody else: "not authorized". PROXIED like `getEscrow`.
    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> Quantity {
        held_at(get_sender(), token_id, &Addr::own(account.value), false).amount
    }

    /// What is at an address: THE ROW (its amount, its terms, its orders,
    /// and whether a row is stored there at all), so that a contract can
    /// check in its transaction what it set up. For its trustee (and the
    /// trustee's own sub-accounts), its beneficiary and the issuer of a
    /// token that lets its issuer see all; nobody else is told. PROXIED
    /// where the token routes reads to its issuer's service (`proxies &
    /// 8`): the issuer's `onRead` answers with the same shape (the row
    /// as ITS books have it), or lets this service answer.
    ///
    /// - `token_id`: the number of the token the address is read in.
    /// - `address`: any well-formed address. The unissued and the retired
    ///   address of the token answer the token's own numbers.
    ///
    /// Changes nothing. A cancelled token is still answered; for a token
    /// that does not exist a party of the address is told that nothing
    /// is there.
    ///
    /// Refused: "not an address"; "not authorized" (the sender is not the
    /// address's trustee, a sub-account of the trustee, its beneficiary,
    /// or the issuer of a token whose issuer sees all).
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> crate::Escrow {
        held_at(get_sender(), token_id, &addr(&address), false)
    }

    /// `getEscrow` asked for `asker`, by this service's own query
    /// service (which has checked who is asking) and by nobody else: so
    /// that a query about a token whose reads are proxied is answered by
    /// its issuer like any other read.
    ///
    /// - `token_id`: the number of the token the address is read in.
    /// - `address`: the address read, as in `getEscrow`.
    /// - `asker`: the account the answer is for; the read rule of
    ///   `getEscrow` is applied to it, not to the sender.
    ///
    /// Refused: "not authorized" (the sender is not `tokens+1`, or
    /// `asker` may not read the address); "not an address".
    #[action]
    fn readAs(token_id: u32, asker: AccountNumber, address: Address) -> crate::Escrow {
        if get_sender() != crate::QUERY_SERVICE {
            abort_message(Error::Unauthorized.message());
        }
        held_at(asker, token_id, &addr(&address), false)
    }

    /// What `account` offers as a trustee for a kind of escrow in a
    /// token: the terms a new escrow `{account, anyone, kind}` opens
    /// with (`Terms`, the bits of `Escrow::terms`), or nothing where it
    /// offers none. Public: anyone may ask. Changes nothing; never
    /// proxied.
    ///
    /// - `token_id`: the number of the token the offer is in.
    /// - `account`: the trustee that offers.
    /// - `kind`: the address type asked about (`Kind`): 0, or one of the
    ///   trustee's own (16 to 255). No offer is ever stored for 1 to 15.
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: Kind) -> Option<Terms> {
        reading().offer(account.value, token_id, kind.0).map(Terms)
    }

    /// WHAT A TRANSFER OF THE TOKEN FROM `from` TO `to` WOULD DO ON
    /// ARRIVING, as sent by the trustee of `from`: 0 fail, 1 land, 2
    /// wait. It says nothing of whether the funds may leave `from`. It
    /// changes nothing and never fails; anyone may ask. The built-in
    /// rule's answer: a token that proxies transfers is not asked.
    ///
    /// - `token_id`: the number of the token that would move.
    /// - `from`: the address the funds would leave; its trustee is taken as
    ///   the sender.
    /// - `to`: the address the funds would be sent to.
    ///
    /// 0 is also the answer for an address that is not well formed, for
    /// `from` equal to `to`, for a `to` of kind 1 or 2, and for a token
    /// that does not exist or is cancelled. The answer is for a transfer
    /// with flags 0 and terms 0.
    #[action]
    fn canReceive(token_id: u32, from: Address, to: Address) -> u8 {
        tokens_core::actions::can_receive(&mut reading(), token_id, &from.addr(), &to.addr())
    }

    /// THE MERKLE EVENT OF A MOVEMENT (`proven`: a service's events
    /// share one namespace), emitted when the transfer asked
    /// for it or a standing order on the address it left does.
    /// The columns are those of the history event, less the flags and
    /// `by`; the two tags are `Tag`s here (8 bytes each, unsigned: this
    /// record is read as bytes, by other chains, and never through SQL).
    ///
    /// It is given to the `merkle` service under the key `proof_key(token,
    /// b, d)` and kept `PROOF_DAYS` days. A MERKLE EVENT IS PUBLIC: who
    /// names the key is given the record and its proof without signing
    /// in.
    #[event(merkle)]
    pub fn proven(
        token_id: u32,
        a: AccountNumber,
        b: AccountNumber,
        c: AccountNumber,
        d: AccountNumber,
        from_kind: u8,
        to_kind: u8,
        from_tag: Tag,
        to_tag: Tag,
        amount: u64,
        memo: String,
        data: Vec<u8>,
    ) {
    }
}

/// Writes a history event to the stored history.
#[cfg(test)]
mod display_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod issuer_tests;
/// Measurements (query times, stored bytes); they run only when asked for.
#[cfg(test)]
mod measure;
/// The wallet's client plugin against this service on a chain.
#[cfg(test)]
mod picture_tests;
#[cfg(test)]
mod tests;
