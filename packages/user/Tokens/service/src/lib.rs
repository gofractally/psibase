//! The token service (gofractally/psibase#2404). The rules are in
//! `tokens-core`; this is their binding to the chain: tables, calls to
//! other services, and events.
#![allow(non_snake_case)]

pub mod chain;
pub mod tables;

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
/// with kind 0; a kind from 4 to 15; a tag that is not empty and not 32
/// hex digits, or that is all zeros; kind 2 or 3 with two different
/// accounts or with a tag.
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
    /// The account that keeps the funds. Only this account opens an
    /// address in its namespace (by its own transfer, its `setOrder`, or
    /// its standing offer, `setOffer`), and it must have accepted the
    /// token (`accept`).
    pub trustee: AccountNumber,
    /// The account the funds are kept for. It need not have accepted the
    /// token to be named here; it needs to in order to take the funds
    /// into its own balance.
    pub beneficiary: AccountNumber,
    /// THE ADDRESS TYPE, one byte, which says what the address is:
    /// - 0, none: with trustee == beneficiary and no tag, an account's own
    ///   balance; with two accounts, an escrow with no type.
    /// - 1, waiting: the temporary escrow `{sender, receiver, 1, tag}` of a
    ///   transfer that waits for its receiver. Made only by such a
    ///   transfer; never accepted as `to`.
    /// - 2, unissued: `{issuer, issuer, 2}`, what the issuer may still
    ///   mint (`max_issued` less `issued`). Not a stored row.
    /// - 3, retired: `{issuer, issuer, 3}`, what was destroyed. Funds
    ///   arrive (a burn) and never leave. Not a stored row.
    /// - 4 to 15: reserved, refused.
    /// - 16 to 255: whatever the trustee means by it. This service gives
    ///   these no meaning; the trustee's offer (`setOffer`) or its opening
    ///   transfer fixes the terms.
    pub kind: u8,
    /// Tells apart several addresses of one trustee, beneficiary and
    /// kind: empty for none, or exactly 32 hex digits (16 bytes, not all
    /// zero; either case is read, lower case is written). A tag needs a
    /// kind other than 0. The tag of a waiting transfer is made by the
    /// service (from the transaction's id and the transfer's own
    /// particulars); every other tag is the trustee's choice.
    pub tag: String,
}

impl Address {
    /// An account's own balance: `{account, account, 0}`, no tag.
    pub fn own(account: AccountNumber) -> Address {
        Address {
            trustee: account,
            beneficiary: account,
            kind: 0,
            tag: String::new(),
        }
    }
    /// The address as actions and events write it, from the rules' own
    /// form (accounts as numbers, the tag as a 128-bit number).
    pub fn of(addr: &Addr) -> Address {
        Address {
            trustee: AccountNumber::new(addr.trustee),
            beneficiary: AccountNumber::new(addr.beneficiary),
            kind: addr.kind,
            tag: tag_text(addr.tag),
        }
    }
    /// The address in the rules' own form. `None`: the tag is not empty
    /// and not 32 hex digits, or is 32 zeros (an action then aborts with
    /// "not an address").
    pub fn addr(&self) -> Option<Addr> {
        Some(Addr {
            trustee: self.trustee.value,
            beneficiary: self.beneficiary.value,
            kind: self.kind,
            tag: tag_value(&self.tag)?,
        })
    }
}

/// A tag as text: empty for none, else 32 hex digits.
pub fn tag_text(tag: u128) -> String {
    if tag == 0 {
        String::new()
    } else {
        format!("{tag:032x}")
    }
}

/// A tag from its text: empty is 0 (no tag); else exactly 32 hex digits,
/// most significant first. `None`: any other text, and 32 zeros (0 means
/// "no tag" and is written as the empty text only).
pub fn tag_value(text: &str) -> Option<u128> {
    if text.is_empty() {
        return Some(0);
    }
    if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(text, 16).ok().filter(|tag| *tag != 0)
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
    /// THE TERMS of the row: what the address is, fixed when it opens
    /// (`tokens_core::terms`). Bits: 1 the trustee may withdraw; 2 the
    /// beneficiary may withdraw; 4 somebody other than the two may
    /// deposit; 16 (own balance only) deposits by others are refused;
    /// 32 the row stays when it is empty; 64 all or nothing (funds leave
    /// only as the whole amount). An own balance always has 1 and 2, and
    /// its bits 4 and 16 are its account's arrival setting (`setState`:
    /// neither is "ask", 4 "accept", 16 "reject"). 0 only where there is
    /// no row (or the answer of an issuer's `onRead` that gave none).
    pub terms: u8,
    /// THE ORDERS of the row: the bits that change during its life
    /// (`tokens_core::orders`). 1 the trustee's standing order and 2 the
    /// beneficiary's (`setOrder`: every transfer out of the address emits
    /// a merkle event); 4 frozen by the token's issuer (`freeze`).
    pub orders: u8,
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

/// A TOKEN'S NAME as `getName` answers it: its issuer, and the group and
/// the name the issuer gave it. Shown as `issuer.group.name`, or
/// `issuer.name` where the group is empty.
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
    /// The token's issuer: the account that created it.
    pub issuer: AccountNumber,
    /// The qualifier the issuer chose: empty, or 1 to 12 characters of
    /// `a-z` and `0-9`, a letter first. (A bridge writes the network a
    /// token came from here.)
    pub group: String,
    /// The name: 1 to 6 characters of `A-Z` and `0-9`, a letter first.
    /// Unique for the issuer together with `group`.
    pub name: String,
}

/// The key of one offer of a token (`setOffer`), as `sweep` takes it to
/// remove the offer of a cancelled token. The token is `sweep`'s
/// `token_id`.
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
    /// The account that made the offer.
    pub trustee: AccountNumber,
    /// The address type the offer is for (0, or 16 to 255).
    pub kind: u8,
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
    use crate::Address;
    use psibase::services::events;
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::*;
    use tokens_core::actions::{execute, Action, SweepItem};
    use tokens_core::ledger::{Addr, IconType, Ledger};
    use tokens_core::{Error, State};

    fn run(action: Action) -> Option<u32> {
        let mut chain = Chain::own();
        match execute(&mut chain, get_service().value, get_sender().value, &action) {
            Ok(done) => done,
            Err(error) => abort_message(error.message()),
        }
    }

    /// `run`, of an action that creates a token: the token's number.
    fn run_create(action: Action) -> u32 {
        run(action).unwrap()
    }

    /// This service's tables, to read: for the actions that only answer.
    fn reading() -> Chain {
        Chain::reader(get_service())
    }

    fn addr(address: &Address) -> Addr {
        match address.addr() {
            Some(addr) => addr,
            None => abort_message(Error::BadAddress.message()),
        }
    }

    /// What is at an address of a token, for `asker` (the one rule behind
    /// `getBalance`, `getEscrow`, `readAs` and `baseGetEscrow`:
    /// `tokens_core::actions::read`).
    fn held_at(asker: AccountNumber, token_id: u32, a: &Addr, base: bool) -> crate::Escrow {
        let mut chain = reading();
        match tokens_core::actions::read(&mut chain, asker.value, token_id, a, base) {
            Ok(row) => crate::Escrow {
                amount: row.map_or(0, |r| r.amount).into(),
                terms: row.map_or(0, |r| r.terms),
                orders: row.map_or(0, |r| r.orders),
                exists: row.is_some(),
            },
            Err(error) => abort_message(error.message()),
        }
    }

    /// Sets the service up: writes the settings row and declares, with the
    /// `events` service, the indexes of the stored history events
    /// (`transferred` by each of its four accounts, alone and with the
    /// token; `transferred`, `tokenLog`, `dayclosed` by token; `accepted`
    /// by token and by account). Run once at install. Anyone may call it;
    /// a second call does nothing. No event.
    #[action]
    fn init() {
        let table = SettingsTable::read_write();
        if table.get_index_pk().get(&()).is_none() {
            table.put(&SettingsRow::default()).unwrap();
            let add_index = |method: &str, column: u8| {
                events::Wrapper::call().addIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from(method),
                    column,
                );
            };
            for column in 1..=4 {
                add_index("transferred", column);
                // And over the same column with the token (column 0), so
                // that an account's history in ONE token is read from an
                // index too, however much the account did in others.
                events::Wrapper::call().addCompositeIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from("transferred"),
                    column,
                    0,
                );
            }
            add_index("tokenLog", 0);
            // A token's whole history, for an issuer that sees all.
            add_index("transferred", 0);
            add_index("accepted", 0);
            add_index("accepted", 1);
            // A token's days, for its series.
            add_index("dayclosed", 0);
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
    /// `Accepted` for the sender (stored as `accepted`).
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
    /// - `settings`: the token's settings byte (`TokenRow::flags`), as
    ///   bits: 1 unrecallable (the issuer may not take from others'
    ///   addresses), 2 unfreezable (it may not freeze), 4 uncancellable
    ///   (it may not cancel the issuance), 16 THE ISSUER SEES ALL (it may
    ///   read every address and transfer of the token), which is given
    ///   here or never and is never taken off. Bits 1, 2 and 4 can also
    ///   be turned on later (`setTokenConf`), never off. 0: none.
    /// - `may_proxy`: the groups of actions the issuer may come to route
    ///   to its own service (`setProxies`), as bits: 1 transfer and burn,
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
    /// kind 12) between the two where `may_proxy` is not 0.
    ///
    /// Refused: as `create`; "no such setting" (a bit of `settings` other
    /// than 1, 2, 4, 16); "the token may not proxy this" (a bit of
    /// `may_proxy` above 8); "a proxied token keeps take, freeze, cancel
    /// and issuer-sees-all".
    #[action]
    fn createWith(precision: Precision, max_issued: Quantity, settings: u8, may_proxy: u8) -> u32 {
        run_create(Action::Create {
            precision: precision.value(),
            max_issued: max_issued.value,
            flags: settings,
            may_proxy,
        })
    }

    /// `createWith` and `setName` as one action: a token that has its
    /// issuer's name of it from the start. Refused whole where the sender
    /// has a token of that name.
    ///
    /// - `precision`, `max_issued`, `settings`, `may_proxy`: as in
    ///   `createWith`.
    /// - `group`, `name`: the token's name, as in `setName`.
    ///
    /// Emits: the events of `createWith`, then `NameSet` (public).
    ///
    /// Refused: as `createWith`; "not a token name"; "the issuer has a
    /// token of this name".
    #[action]
    fn createNamed(
        precision: Precision,
        max_issued: Quantity,
        settings: u8,
        may_proxy: u8,
        group: String,
        name: String,
    ) -> u32 {
        let Some(name) = tokens_core::name::TokenName::parse(&group, &name) else {
            abort_message(Error::BadName.message());
        };
        run_create(Action::CreateNamed {
            precision: precision.value(),
            max_issued: max_issued.value,
            flags: settings,
            may_proxy,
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
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Mint {
            token: token_id,
            amount: amount.value,
            memo: memo.to_string(),
        });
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
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Burn {
            token: token_id,
            amount: amount.value,
            memo: memo.to_string(),
        });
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
    /// `flags`: 1 a merkle event for this transfer (one is also emitted
    /// where the address the funds leave has a standing order, see
    /// `setOrder`); 2 wait for the receiver's acknowledgement. A MERKLE
    /// EVENT MAKES THE TRANSFER PUBLIC: its token, addresses, amount,
    /// memo and data can be read and proven by anyone who names the two
    /// accounts, without signing in (`proof_key`).
    ///
    /// `terms`: THE TERMS THE SENDER EXPECTS of the escrow it pays into
    /// (the bits of `Escrow::terms`); 0 states nothing. Stated, and `to`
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
    #[action]
    #[allow(clippy::too_many_arguments)]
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
        run(Action::Transfer {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
            flags,
            terms,
        });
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
    #[action]
    #[allow(clippy::too_many_arguments)]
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
        run(Action::BaseTransfer {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
            flags,
            terms,
        });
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
    fn baseSetOrder(token_id: u32, address: Address, on: bool, terms: Option<u8>) {
        run(Action::BaseSetOrder {
            token: token_id,
            addr: addr(&address),
            on,
            terms,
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
    fn baseSetOffer(token_id: u32, kind: u8, terms: Option<u8>) {
        run(Action::BaseSetOffer {
            token: token_id,
            kind,
            terms,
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
    #[action]
    fn issuerEvent(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
    ) {
        run(Action::IssuerEvent {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
        });
    }

    /// WHAT THE TOKEN PROXIES: the groups of its actions that ask the
    /// issuer's service first (1 transfer and burn, 2 accept, 4 setOrder
    /// and setOffer, 8 getBalance and getEscrow), within what the token
    /// may proxy. Issuer only. Never proxied itself.
    ///
    /// - `token_id`: the number of the token whose routing is set.
    /// - `proxies`: the whole new value of the token's `proxies` byte
    ///   (not bits to add): every bit set must be in `may_proxy`; 0 stops
    ///   all proxying for now.
    ///
    /// A proxied action calls, on the issuer's account, `onTransfer`,
    /// `onAccept`, `onSetOrder`, `onSetOffer` or `onRead`
    /// (`psibase::services::tokens::issuer`); the handler aborts
    /// (refused), answers "continue" (the built-in runs) or "handled"
    /// (it does not).
    ///
    /// Emits: `ProxiesSet` (public; stored as `tokenLog` kind 12) where
    /// the value changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "the token may not proxy this".
    #[action]
    fn setProxies(token_id: u32, proxies: u8) {
        run(Action::SetProxies {
            token: token_id,
            proxies,
        });
    }

    /// The issuer gives up, FOR GOOD, the right to proxy these groups.
    /// A token that may proxy nothing is never routed to its issuer's
    /// service, whatever that service becomes.
    ///
    /// - `token_id`: the number of the token that gives the right up.
    /// - `bits`: the groups given up (the bits of `setProxies`). They are
    ///   taken out of `may_proxy` and out of `proxies`. Giving up 2
    ///   (accept) makes the token open to all: what `setHolder` recorded
    ///   stops binding. WITH 0 NOTHING IS GIVEN UP, AND THE CALL ACTS AS
    ///   `setProxies(token_id, 0)`: `proxies` becomes 0 (all proxying
    ///   stops for now) and `may_proxy` is unchanged.
    ///
    /// Emits: `ProxiesSet` (public; stored as `tokenLog` kind 12) where
    /// anything changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "the token may not proxy this" (a bit
    /// above 8).
    #[action]
    fn giveUpProxy(token_id: u32, bits: u8) {
        run(Action::GiveUpProxy {
            token: token_id,
            bits,
        });
    }

    /// CANCELS THE ISSUANCE, for good. Issuer only, unless it gave the
    /// right up (`setTokenConf` 2). From now on every action of the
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
    /// `setSymbol(token, none)` is still taken; every other action of the
    /// token says "this token is cancelled".
    ///
    /// Emits: `Cancelled` with the deadline (public; stored as `tokenLog`
    /// kind 13).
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
    /// - `holders`: accounts whose record by the issuer (`setHolder`) is
    ///   removed.
    /// - `record`: true removes the token's record, its totals, its icon
    ///   and its name; taken only when `issued == retired`. It is done
    ///   after the other items of the same call.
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
            kind: o.kind,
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
    /// - `token_id`: the number of the token the address is read in.
    /// - `address`: the address the order is on. The sender must be its
    ///   trustee or its beneficiary. Not the unissued or retired address.
    /// - `on`: true sets the sender's own order bit on the row (`orders`
    ///   bit 1 for the trustee, 2 for the beneficiary, both for an
    ///   account that is both); false clears it. Setting what is set, and
    ///   clearing where there is no row, do nothing.
    /// - `terms`: only for opening a row: the terms the new escrow gets
    ///   (the bits of `Escrow::terms`: at least one of 1 and 2, and none
    ///   but 1, 2, 4, 32, 64). None: the terms the trustee offers for the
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
    /// orders changed, with the row's terms and its new orders.
    ///
    /// Refused: "not an address"; "token not found"; "this token is
    /// cancelled"; "not authorized" (the sender is no party of the
    /// address); "no such escrow terms" (bad `terms`, or terms that are
    /// not the row's or the offer's); and to open a row: "this kind of
    /// address cannot be named here" (kind 1), "the account has not
    /// accepted this token" (an own balance, or the trustee has not
    /// accepted), "no such escrow, and the trustee does not offer one"
    /// (the sender is the beneficiary), "account does not exist" (the
    /// beneficiary).
    #[action]
    fn setOrder(token_id: u32, address: Address, on: bool, terms: Option<u8>) {
        run(Action::SetOrder {
            token: token_id,
            addr: addr(&address),
            on,
            terms,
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
    /// (`setHolder`) this fails; where it approved the sender it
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
    /// Emits: `Accepted` (stored as `accepted`), to the sender, and to
    /// the issuer where the token lets its issuer see all.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "the issuer
    /// has rejected this account"; or the words of the issuer's service.
    #[action]
    fn accept(token_id: u32) {
        run(Action::Accept { token: token_id });
    }

    /// The token's issuer records, in advance of an account's accepting
    /// the token, that it is approved (1) or rejected (2), or takes the
    /// record away (0). It does nothing to what an account already
    /// holds. Refused once the token is open to all, except to take a
    /// record away.
    ///
    /// - `token_id`: the number of the token the record is for.
    /// - `account`: the account the record is about; it must exist where
    ///   a record is first made.
    /// - `holder`: 0 nothing recorded (removes the record), 1 approved, 2
    ///   rejected.
    ///
    /// Who: the token's issuer. Never proxied. The record is read only
    /// by `accept`, and binds only while accept is in the token's
    /// `may_proxy` (bit 2).
    ///
    /// Emits: `HolderSet` (to the account and the issuer) where the
    /// record changed.
    ///
    /// Refused: "no such state" (`holder` above 2); "token not found";
    /// "this token is cancelled"; "only the token's owner may do this";
    /// "the token is open to all" (recording 1 or 2 for a token without
    /// bit 2 in `may_proxy`); "account does not exist".
    #[action]
    fn setHolder(token_id: u32, account: AccountNumber, holder: u8) {
        let Some(holder) = tokens_core::Holder::from_u8(holder) else {
            abort_message(Error::BadState.message());
        };
        run(Action::SetHolder {
            token: token_id,
            account: account.value,
            holder,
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
    ///   but 1, 2, 4, 32, 64. None withdraws the offer.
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
    fn setOffer(token_id: u32, kind: u8, terms: Option<u8>) {
        run(Action::SetOffer {
            token: token_id,
            kind,
            terms,
        });
    }

    /// Turns one of a token's settings on, by number. Issuer only.
    /// 0 unrecallable (the issuer gives up its right to transfer from any
    /// address), 1 unfreezable (it gives up freezing), 2 uncancellable
    /// (it gives up cancelling the issuance): none can be turned off, and
    /// none can be set while the token may still proxy anything
    /// (`giveUpProxy` first). 4 (the issuer sees all) is fixed when the
    /// token is created and is refused here.
    ///
    /// - `token_id`: the number of the token whose setting is turned on.
    /// - `index`: the NUMBER of the setting's bit in `TokenRow::flags`,
    ///   not the bit: 0 for bit 1, 1 for bit 2, 2 for bit 4.
    /// - `enabled`: true turns the setting on. False is taken only for a
    ///   setting that is off already (nothing changes).
    ///
    /// Emits: `TokenFlagsSet` with the whole settings byte (public;
    /// stored as `tokenLog` kind 1) where it changed.
    ///
    /// Refused: "token not found"; "this token is cancelled"; "only the
    /// token's owner may do this"; "no such setting" (index 3, or 5 and
    /// up); "this setting is fixed when the token is created" (index 4);
    /// "this setting cannot be turned off"; "give up every proxy right
    /// first".
    #[action]
    fn setTokenConf(token_id: u32, index: u8, enabled: bool) {
        run(Action::SetTokenConf {
            token: token_id,
            index,
            enabled,
        });
    }

    /// Sets the token's icon to a file already stored in `sites`, named by
    /// its sha-256. `kind`: 0 png, 1 jpeg, 2 webp. At most 32 KiB.
    ///
    /// - `token_id`: the number of the token the icon is for.
    /// - `hash`: the sha-256 of the image file, which the caller stored
    ///   in the `sites` service beforehand (the image itself is never
    ///   given to this service).
    /// - `kind`: the image's type, served as its content type.
    ///
    /// Who: the token's issuer. After: the file is linked as
    /// `/icon/<token_id>` on this service's site (which keeps it stored)
    /// and its hash is the token's icon.
    ///
    /// Emits: `IconSet` (public).
    ///
    /// Refused: "no such icon type"; "token not found"; "this token is
    /// cancelled"; "only the token's owner may do this"; "icon file not
    /// found"; "icon too large".
    #[action]
    fn setIcon(token_id: u32, hash: Checksum256, kind: u8) {
        let Some(kind) = IconType::from_u8(kind) else {
            abort_message("no such icon type");
        };
        run(Action::SetIcon {
            token: token_id,
            hash,
            kind,
        });
    }

    /// Takes the token's icon away: removes the link `/icon/<token_id>`
    /// from this service's site and the hash from the token.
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

    /// Says which symbol a token has; none takes it off. The `symbol`
    /// service only: it owns symbols, sells them, and decides which token
    /// each is on. This service keeps what it is told, so that a token's
    /// symbol is read with the token and reported like every other change.
    ///
    /// - `token_id`: the number of the token the symbol is put on or taken
    ///   off.
    /// - `symbol`: the symbol, which is written as an account name (the
    ///   symbol service's rule: lower-case letters); none takes it off.
    ///
    /// Who: the account `symbol` and nobody else. This service does not
    /// check that the symbol is free or on one token only: that is the
    /// symbol service's own business.
    ///
    /// Emits: `SymbolSet` (public) where it changed; its `symbol` is 0
    /// for none.
    ///
    /// Refused: "not authorized"; "token not found"; "this token is
    /// cancelled" (setting one; taking it off a cancelled token is
    /// allowed).
    #[action]
    fn setSymbol(token_id: u32, symbol: Option<AccountNumber>) {
        run(Action::SetSymbol {
            token: token_id,
            symbol: symbol.map_or(0, |s| s.value),
        });
    }

    /// THE ISSUER NAMES ITS TOKEN. `name`: 1 to 6 characters, `A-Z` and
    /// `0-9`, a letter first ("PSI"). `group`: empty, or 1 to 12
    /// characters, `a-z` and `0-9`, a letter first: a qualifier of the
    /// issuer's own choosing (a bridge puts the network a token came
    /// from there). The pair is unique for the issuer. Issuer only, at
    /// any time after the token is created, ONCE: a name is never
    /// changed. Never proxied.
    ///
    /// - `token_id`: the number of the token that is named.
    ///
    /// The token is then called `issuer.group.name` (`issuer.name` with
    /// no group) wherever no symbol of this chain is on it; until its
    /// issuer names it, `issuer.#number`.
    ///
    /// Emits: `NameSet` (public).
    ///
    /// Refused: "not a token name"; "token not found"; "this token is
    /// cancelled"; "only the token's owner may do this"; "the token is
    /// named already"; "the issuer has a token of this name".
    #[action]
    fn setName(token_id: u32, group: String, name: String) {
        let Some(name) = tokens_core::name::TokenName::parse(&group, &name) else {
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
    fn getName(token_id: u32) -> Option<crate::TokenName> {
        let chain = reading();
        let name = chain.name(token_id)?;
        let issuer = chain.token(token_id)?.issuer;
        Some(crate::TokenName {
            issuer: AccountNumber::new(issuer),
            group: name.group().to_string(),
            name: name.name().to_string(),
        })
    }

    /// The number of the token `issuer` gave this `group` and `name` to,
    /// or nothing (also where the two are not a name an issuer could
    /// give). Public: anyone may ask. Changes nothing; never proxied.
    ///
    /// - `issuer`: the account that issues the token and gave it the name.
    /// - `group`: the group of the name; empty for a name with no group.
    /// - `name`: the name the issuer gave the token ("PSI").
    #[action]
    fn getNamed(issuer: AccountNumber, group: String, name: String) -> Option<u32> {
        let name = tokens_core::name::TokenName::parse(&group, &name)?;
        reading().named(issuer.value, &name)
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
            flags: t.flags,
            proxies: t.proxies,
            may_proxy: t.may_proxy,
            issuer: AccountNumber::new(t.issuer),
            issued: totals.issued,
            retired: totals.retired,
            max_issued: t.max_issued,
            symbol: AccountNumber::new(t.symbol),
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
    /// with (the bits of `Escrow::terms`), or nothing where it offers
    /// none. Public: anyone may ask. Changes nothing; never proxied.
    ///
    /// - `token_id`: the number of the token the offer is in.
    /// - `account`: the trustee that offers.
    /// - `kind`: the address type the offer is for (0, or 16 to 255).
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: u8) -> Option<u8> {
        reading().offer(account.value, token_id, kind)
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
        match (from.addr(), to.addr()) {
            (Some(from), Some(to)) => {
                tokens_core::actions::can_receive(&mut reading(), token_id, &from, &to)
            }
            _ => 0,
        }
    }

    // The stored history, until the node's own history index is fed from
    // the events it is given.

    /// THE HISTORY EVENT OF A MOVEMENT: one per transfer, with the
    /// transfer's memo and data, which are in no row. `a` and `b` are the
    /// trustee and the beneficiary of the address the funds left, `c` and
    /// `d` of the address they are at now, with the kind and the tag of
    /// each. A mint has `from_kind` 2 (unissued), a burn `to_kind` 3
    /// (retired). A transfer that waits is two of these: the one that
    /// sent it has the temporary escrow as its `to` (kind 1, `to_tag`),
    /// the one that ends it has the same address as its `from`: the tag
    /// links them. `by` is the account whose act it was (the issuer's
    /// own right shows here).
    ///
    /// Columns: `token_id` the token; `a`, `b` trustee and beneficiary of
    /// the address the funds left; `c`, `d` trustee and beneficiary of
    /// the address they are at now; `from_kind`, `to_kind` the address
    /// types; `from_tag`, `to_tag` the tags as text (empty, or 32 hex
    /// digits); `amount` in the token's smallest unit; `flags` the
    /// transfer's flags as sent (1 prove, 2 wait), or 128 for an
    /// `issuerEvent`; `memo` and `data` as sent.
    ///
    /// Stored by the node's history index and read through the query
    /// service (`history`, `tokenHistory`, `eventsOf`); it is streamed to
    /// nobody. Indexed by each of `a`, `b`, `c`, `d` (alone and with the
    /// token) and by the token.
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
    }

    /// THE HISTORY EVENT OF A CHANGE TO A TOKEN ITSELF. `kind` says which
    /// change (it is the number of the UI event of the same change) and
    /// what `value` and `account` mean:
    /// - 0 created: `value` is `max_issued`, `account` the issuer;
    /// - 1 settings changed: `value` is the whole settings byte;
    /// - 12 proxies changed: `value` is `proxies | may_proxy << 8`;
    /// - 13 cancelled: `value` is the deadline, in seconds since 1970.
    /// `account` is the account number 0 for all but 0. Indexed by token.
    #[event(history)]
    pub fn tokenLog(token_id: u32, kind: u8, value: u64, account: AccountNumber) {}

    /// THE HISTORY EVENT OF AN ACCEPTANCE: `account` accepted the token,
    /// agreeing to its issuer's terms (`accept`, or creating the token).
    /// Once per account and token. Indexed by token and by account; read
    /// through the query `accepted`.
    #[event(history)]
    pub fn accepted(token_id: u32, account: AccountNumber) {}

    /// THE HISTORY EVENT OF A DAY ON WHICH THE TOKEN MOVED: its totals as
    /// they stood at the close of `day` (days since 1970), emitted once,
    /// at the first movement of a later day. Cumulative: a day's own
    /// figures are the difference from the event before. The volumes
    /// (`volume`, `moved`) are whole numbers of the token's smallest
    /// unit, written as digits: they outgrow 64 bits.
    ///
    /// Columns: `transfers` and `volume`: the movements after which the
    /// funds were another account's (the beneficiary changed), and their
    /// sum; `moves` and `moved`: the custody moves (the same
    /// beneficiary, another trustee), and their sum; `holders`: the
    /// accounts whose own balance was not zero; `issued`, `retired`: the
    /// token's two supply totals at that close. Read through the query
    /// `tokenDays`.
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
    }

    /// THE MERKLE EVENT OF A MOVEMENT (`proven`: a service's events
    /// share one namespace), emitted when the transfer asked
    /// for it or a standing order on the address it left does.
    /// The columns are those of the history event, less the flags and
    /// `by`.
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
        from_tag: String,
        to_tag: String,
        amount: u64,
        memo: String,
        data: Vec<u8>,
    ) {
    }
}

/// Writes a history event to the stored history.
pub(crate) mod stored {
    use crate::{tag_text, Wrapper};
    use psibase::AccountNumber;
    use tokens_core::events::Event;

    /// A 128-bit number as its digits. (Written out here: the standard
    /// library's formatting of one brought its own data into the
    /// service's one page.)
    fn digits(mut v: u128) -> String {
        // (Filled from the end, with no place indexed: an index is a
        // check, and a check's place is more data.)
        let mut out = [0u8; 39];
        let mut used = 0;
        for digit in out.iter_mut().rev() {
            *digit = b'0' + (v % 10) as u8;
            used += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        out.iter()
            .rev()
            .take(used)
            .rev()
            .map(|b| *b as char)
            .collect()
    }

    pub fn record(event: &Event) {
        let kind = event.index();
        let n = AccountNumber::new;
        let log = Wrapper::emit().history();
        match event.clone() {
            Event::TokenCreated {
                token,
                max_issued,
                issuer,
                ..
            } => {
                log.tokenLog(token, kind, max_issued, n(issuer));
            }
            Event::Accepted { token, account, .. } => {
                log.accepted(token, n(account));
            }
            Event::TokenFlagsSet { token, flags } => {
                log.tokenLog(token, kind, flags as u64, n(0));
            }
            Event::ProxiesSet {
                token,
                proxies,
                may_proxy,
            } => {
                log.tokenLog(
                    token,
                    kind,
                    u64::from(proxies) | u64::from(may_proxy) << 8,
                    n(0),
                );
            }
            Event::Cancelled { token, deadline } => {
                log.tokenLog(token, kind, deadline as u64, n(0));
            }
            Event::DayClosed {
                token,
                day,
                transfers,
                volume,
                moves,
                moved,
                holders,
                issued,
                retired,
            } => {
                log.dayclosed(
                    token,
                    day as u32,
                    transfers,
                    digits(volume),
                    moves,
                    digits(moved),
                    holders,
                    issued,
                    retired,
                );
            }
            Event::Transferred {
                token,
                from,
                to,
                amount,
                flags,
                memo,
                data,
                by,
                ..
            } => {
                log.transferred(
                    token,
                    n(from.trustee),
                    n(from.beneficiary),
                    n(to.trustee),
                    n(to.beneficiary),
                    from.kind,
                    to.kind,
                    tag_text(from.tag),
                    tag_text(to.tag),
                    amount,
                    flags,
                    memo,
                    data,
                    n(by),
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod issuer_tests;
/// The wallet's client plugin against this service on a chain.
#[cfg(test)]
mod picture_tests;
#[cfg(test)]
mod tests;
