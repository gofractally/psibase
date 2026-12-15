//! The token service (gofractally/psibase#2404). The rules are in
//! `tokens-core`; this is their binding to the chain: tables, calls to
//! other services, and events.
#![allow(non_snake_case)]

pub mod chain;
pub mod tables;

use psibase::AccountNumber;
use tokens_core::ledger::Addr;

/// Where funds are: `trustee.beneficiary[.kind[.tag]]`. The trustee holds
/// them for the beneficiary. An account's own balance is the address with
/// that account as both, kind 0 and no tag.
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
    /// The address's kind: 0 none, 1 a transfer that waits, 2 unissued,
    /// 3 retired; from 16 up, whatever the trustee means by it.
    pub kind: u8,
    /// Empty, or the 32 hex digits of a 16-byte tag.
    pub tag: String,
}

impl Address {
    pub fn own(account: AccountNumber) -> Address {
        Address {
            trustee: account,
            beneficiary: account,
            kind: 0,
            tag: String::new(),
        }
    }
    pub fn of(addr: &Addr) -> Address {
        Address {
            trustee: AccountNumber::new(addr.trustee),
            beneficiary: AccountNumber::new(addr.beneficiary),
            kind: addr.kind,
            tag: tag_text(addr.tag),
        }
    }
    /// `None`: the tag is not empty and not 32 hex digits.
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

/// WHAT IS AT AN ADDRESS, as `getEscrow` answers it: the row. A contract
/// reads here, in its transaction, what it set up.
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
    pub amount: psibase::services::token_types::Quantity,
    /// The row's terms (the bits of `setOffer`) and its orders (1 the
    /// trustee's standing order, 2 the beneficiary's, 4 frozen). For an
    /// account's own balance the terms carry its arrival bits.
    pub terms: u8,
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
    pub issuer: AccountNumber,
    pub group: String,
    pub name: String,
}

/// The key of an offer, for `sweep`.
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

    /// Declares the indexes of the stored history. Run once at install.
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
    /// FOR GOOD: no action changes a token's issuer. `precision` is the
    /// number of decimal places shown, at most 8; `max_issued` is the
    /// most that may ever be minted. The token starts with no setting:
    /// its issuer may take from and freeze any address of it (until it
    /// gives those rights up), anyone may accept it, and its issuer
    /// reads nothing of it but what it is a party of.
    #[action]
    fn create(precision: Precision, max_issued: Quantity) -> u32 {
        run_create(Action::Create {
            precision: precision.value(),
            max_issued: max_issued.value,
            flags: 0,
            may_proxy: 0,
        })
    }

    /// `create`, with what the token starts with. `settings` (the bits
    /// of `setTokenConf`): 1 unrecallable, 2 unfreezable, 4
    /// uncancellable, 16 THE ISSUER SEES ALL, which is given here or
    /// never and is never taken off. `may_proxy`: the groups of actions
    /// the issuer may come to route to its own service (`setProxies`: 1
    /// transfer, 2 accept, 4 set-up, 8 read), given here or never. A
    /// token that may be proxied at all promises only its interface: it
    /// must keep the issuer's rights to take, to freeze and to cancel,
    /// and let its issuer see all.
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
    /// issuer's name of it from the start (`setName` for what a name
    /// is). Refused whole where the sender has a token of that name.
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

    /// ALIAS of `transfer`: from `{sender, sender, unissued}` to the
    /// sender's own balance. Only the token's issuer is that address's
    /// trustee, and no more leaves it than is authorized and not issued.
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Mint {
            token: token_id,
            amount: amount.value,
            memo: memo.to_string(),
        });
    }

    /// ALIAS of `transfer`: from the sender's own balance to `{issuer,
    /// issuer, retired}`, which nothing leaves.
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
    /// (the bits of `setOffer`); 0 states nothing. Stated, and `to` an
    /// escrow whose trustee is not the sender, the transfer is refused
    /// unless the escrow's terms, the row's or those it would open with
    /// under its trustee's offer, are exactly these: what the depositor
    /// was shown is what it gets.
    ///
    /// `memo` is text for people, at most 80 bytes. `data` is at most 256
    /// bytes of pjson, for the page that shows the transfer. Both are in
    /// the transfer's events and in no row.
    ///
    /// PROXIED where the token routes transfers to its issuer's service
    /// (`getToken(..).proxies & 1`): the issuer's `onTransfer` is asked
    /// first, and refuses, lets the built-in run, or does it itself.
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

    /// `setOrder` and `setOffer` as the built-in alone, for the token's
    /// issuer, while the token proxies set-up.
    #[action]
    fn baseSetOrder(token_id: u32, address: Address, on: bool, terms: Option<u8>) {
        run(Action::BaseSetOrder {
            token: token_id,
            addr: addr(&address),
            on,
            terms,
        });
    }

    #[action]
    fn baseSetOffer(token_id: u32, kind: u8, terms: Option<u8>) {
        run(Action::BaseSetOffer {
            token: token_id,
            kind,
            terms,
        });
    }

    /// What this service's own ledger holds at any address of the token,
    /// for the token's issuer, while the token proxies reads.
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
    /// any time for a token whose record is already gone. The storage
    /// freed is refunded to whoever pays for the transaction.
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
    /// balance. On a row that exists, `terms` is left out.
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
    /// While the issuer keeps its say over who holds the token
    /// (`may_proxy & 2`): where it rejected the sender in advance
    /// (`setHolder`) this fails; where it approved the sender it
    /// succeeds; with nothing recorded and accept proxied (`proxies &
    /// 2`), the issuer's `onAccept(token_id, account)` is asked.
    #[action]
    fn accept(token_id: u32) {
        run(Action::Accept { token: token_id });
    }

    /// The token's issuer records, in advance of an account's accepting
    /// the token, that it is approved (1) or rejected (2), or takes the
    /// record away (0). It does nothing to what an account already
    /// holds. Refused once the token is open to all, except to take a
    /// record away.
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

    #[action]
    fn removeIcon(token_id: u32) {
        run(Action::RemoveIcon { token: token_id });
    }

    /// Says which symbol a token has; none takes it off. The `symbol`
    /// service only: it owns symbols, sells them, and decides which token
    /// each is on. This service keeps what it is told, so that a token's
    /// symbol is read with the token and reported like every other change.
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
    /// The token is then called `issuer.group.name` (`issuer.name` with
    /// no group) wherever no symbol of this chain is on it; until its
    /// issuer names it, `issuer.#number`.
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

    /// The name a token's issuer gave it, or nothing. Public.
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

    /// The token an issuer gave this name to, or nothing. Public.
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
    /// touching it.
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

    /// ALIAS of `getEscrow` for an account's own balance.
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
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> crate::Escrow {
        held_at(get_sender(), token_id, &addr(&address), false)
    }

    /// `getEscrow` asked for `asker`, by this service's own query
    /// service (which has checked who is asking) and by nobody else: so
    /// that a query about a token whose reads are proxied is answered by
    /// its issuer like any other read.
    #[action]
    fn readAs(token_id: u32, asker: AccountNumber, address: Address) -> crate::Escrow {
        if get_sender() != crate::QUERY_SERVICE {
            abort_message(Error::Unauthorized.message());
        }
        held_at(asker, token_id, &addr(&address), false)
    }

    /// What `account` offers as a trustee for a kind of escrow in a
    /// token: its terms, or nothing. Public.
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: u8) -> Option<u8> {
        reading().offer(account.value, token_id, kind)
    }

    /// WHAT A TRANSFER OF THE TOKEN FROM `from` TO `to` WOULD DO ON
    /// ARRIVING, as sent by the trustee of `from`: 0 fail, 1 land, 2
    /// wait. It says nothing of whether the funds may leave `from`. It
    /// changes nothing and never fails; anyone may ask. The built-in
    /// rule's answer: a token that proxies transfers is not asked.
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

    /// One change to a token itself: created, settings.
    #[event(history)]
    pub fn tokenLog(token_id: u32, kind: u8, value: u64, account: AccountNumber) {}

    /// THE HISTORY EVENT OF AN ACCEPTANCE: `account` accepted the token,
    /// agreeing to its issuer's terms.
    #[event(history)]
    pub fn accepted(token_id: u32, account: AccountNumber) {}

    /// THE HISTORY EVENT OF A DAY ON WHICH THE TOKEN MOVED: its totals as
    /// they stood at the close of `day` (days since 1970), emitted once,
    /// at the first movement of a later day. Cumulative: a day's own
    /// figures are the difference from the event before. The volumes
    /// (`volume`, `moved`) are whole numbers of the token's smallest
    /// unit, written as digits: they outgrow 64 bits.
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
    /// The columns are those of the history event, less the flags.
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
