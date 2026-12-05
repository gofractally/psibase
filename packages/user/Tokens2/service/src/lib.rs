//! The token service (gofractally/psibase#2404). The rules are in
//! `tokens2-core`; this is their binding to the chain: tables, calls to
//! other services, and events.
#![allow(non_snake_case)]

pub mod chain;
pub mod tables;

use psibase::AccountNumber;
use tokens2_core::ledger::Addr;

/// Where funds are: `trustee.beneficiary[.kind[.tag]]`. The trustee holds
/// them for the beneficiary. An account's own balance is the address with
/// that account as both, kind 0 and no tag.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
        Address { trustee: account, beneficiary: account, kind: 0, tag: String::new() }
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

#[psibase::service(name = "tokens2", tables = "tables::tables")]
pub mod service {
    use crate::chain::Chain;
    use crate::tables::tables::*;
    use crate::Address;
    use psibase::services::events;
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::*;
    use tokens2_core::actions::{execute, Action};
    use tokens2_core::ledger::{Addr, IconType, Ledger};
    use tokens2_core::{Error, State};

    fn run(action: Action) -> Option<u32> {
        let mut chain = Chain::own();
        match execute(&mut chain, get_service().value, get_sender().value, &action) {
            Ok(done) => done,
            Err(error) => abort_message(error.message()),
        }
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

    /// What is at an address of a token, for whoever may know: its
    /// trustee, its beneficiary, and the token's issuer. Anybody else is
    /// refused. The one check behind `getBalance` and `getEscrow`.
    fn held_at(token_id: u32, a: &Addr) -> Quantity {
        let chain = reading();
        let sender = get_sender().value;
        // The token row is read only for a caller that is neither party:
        // a trustee reading what it holds makes one get. The issuer is
        // answered about others' addresses only for a token that was
        // created letting it see all.
        let sees_all = |t: tokens2_core::ledger::Token| {
            t.issuer == sender && t.flags & tokens2_core::token_flag::ISSUER_SEES_ALL != 0
        };
        if !a.has(sender) && !chain.token(token_id).is_some_and(sees_all) {
            abort_message(Error::Unauthorized.message());
        }
        chain.at(token_id, a).map_or(0, |r| r.amount).into()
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
        run(Action::Create { precision: precision.value(), max_issued: max_issued.value, flags: 0 }).unwrap()
    }

    /// `create`, with the settings the token starts with (the bits of
    /// `setTokenConf`: 1 unrecallable, 2 unfreezable, 4 the issuer
    /// approves holders, 8 open to all, 16 THE ISSUER SEES ALL). The last
    /// is given here or never, and is never taken off: whether the
    /// issuer may read every balance and transfer of its token is fixed
    /// when the token is registered.
    #[action]
    fn createWith(precision: Precision, max_issued: Quantity, settings: u8) -> u32 {
        run(Action::Create { precision: precision.value(), max_issued: max_issued.value, flags: settings }).unwrap()
    }

    /// ALIAS of `transfer`: from `{sender, sender, unissued}` to the
    /// sender's own balance. Only the token's issuer is that address's
    /// trustee, and no more leaves it than is authorized and not issued.
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Mint { token: token_id, amount: amount.value, memo: memo.to_string() });
    }

    /// ALIAS of `transfer`: from the sender's own balance to `{issuer,
    /// issuer, retired}`, which nothing leaves.
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Burn { token: token_id, amount: amount.value, memo: memo.to_string() });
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
    /// `setOrder`); 2 wait for the receiver's acknowledgement.
    ///
    /// `memo` is text for people, at most 80 bytes. `data` is at most 256
    /// bytes of pjson, for the page that shows the transfer. Both are in
    /// the transfer's events and in no row.
    #[action]
    fn transfer(token_id: u32, from: Address, to: Address, amount: Quantity, memo: Memo, data: Vec<u8>, flags: u8) {
        run(Action::Transfer {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
            flags,
        });
    }

    /// `transfer`, STATING THE TERMS THE DEPOSITOR EXPECTS of the escrow
    /// it pays into (the bits of `setOffer`). Where `to` is an escrow
    /// whose trustee is not the sender, the transfer is refused unless
    /// the escrow's terms, the row's or those it would open with under
    /// its trustee's offer, are exactly `terms`: what the depositor was
    /// shown is what it gets. Everything else is `transfer`'s; to an own
    /// balance, to retired, or into an escrow the sender is the trustee
    /// of, `terms` is not looked at.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn deposit(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: u8,
        terms: u8,
    ) {
        run(Action::Deposit {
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
        run(Action::SetOrder { token: token_id, addr: addr(&address), on, terms });
    }

    /// The token's issuer freezes or unfreezes an address: frozen, it
    /// takes nothing in and lets nothing out, for everybody but the
    /// issuer. Freezing is refused once the token is unfreezable;
    /// unfreezing never is.
    #[action]
    fn freeze(token_id: u32, address: Address, frozen: bool) {
        run(Action::Freeze { token: token_id, addr: addr(&address), frozen });
    }

    /// ACCEPTING A TOKEN: the sender agrees to the terms of the token's
    /// issuer, which is what lets it hold the token at all: its own
    /// balance, and anything it holds for others. It opens the sender's
    /// balance, empty, which stays from then on. An account that has not
    /// accepted a token is paid nothing into its balance (what is sent
    /// to it is held under the sender) and claims nothing.
    ///
    /// Where the issuer has rejected the sender in advance (`setHolder`)
    /// this fails; where the issuer approves its holders (`setTokenConf`
    /// 2) it succeeds only if the issuer approved the sender in advance
    /// or, with nothing recorded, the issuer's own service approves:
    /// this service calls `holderAsks(token_id, account)` on the issuer's
    /// account, and the acceptance fails if that call does.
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
        let Some(holder) = tokens2_core::Holder::from_u8(holder) else {
            abort_message(Error::BadState.message());
        };
        run(Action::SetHolder { token: token_id, account: account.value, holder });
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
        run(Action::SetState { token: token_id, state });
    }

    /// The sender, as a trustee, offers escrows of `kind` in this token
    /// to anyone, for any beneficiary, on these terms (bits: 1 the
    /// trustee may withdraw, 2 the beneficiary may withdraw, 4 anyone
    /// may deposit, 32 kept when empty, 64 all or nothing). No terms
    /// withdraws the offer. Escrows already open keep theirs.
    #[action]
    fn setOffer(token_id: u32, kind: u8, terms: Option<u8>) {
        run(Action::SetOffer { token: token_id, kind, terms });
    }

    /// Turns one of a token's settings on or off, by number. Issuer only.
    /// 0 unrecallable (the issuer gives up its right to transfer from any
    /// address) and 1 unfreezable (it gives up freezing): neither can be
    /// turned off. 2 the issuer approves its holders (`accept`): on and
    /// off, until 3 open to all, which gives that up for good. 4 (the
    /// issuer sees all) is fixed when the token is created and is
    /// refused here.
    #[action]
    fn setTokenConf(token_id: u32, index: u8, enabled: bool) {
        run(Action::SetTokenConf { token: token_id, index, enabled });
    }

    /// Sets the token's icon to a file already stored in `sites`, named by
    /// its sha-256. `kind`: 0 png, 1 jpeg, 2 webp. At most 32 KiB.
    #[action]
    fn setIcon(token_id: u32, hash: Checksum256, kind: u8) {
        let Some(kind) = IconType::from_u8(kind) else {
            abort_message("no such icon type");
        };
        run(Action::SetIcon { token: token_id, hash, kind });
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
        run(Action::SetSymbol { token: token_id, symbol: symbol.map_or(0, |s| s.value) });
    }

    // What other services read. These open the tables for reading only:
    // they are also called from queries, where nothing may be opened for
    // writing.

    #[action]
    fn getToken(token_id: u32) -> Option<TokenRow> {
        TokenTable::read().get_index_pk().get(&token_id)
    }

    /// ALIAS of `getEscrow` for an account's own balance. For the
    /// account and the token's issuer; nobody else is told.
    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> Quantity {
        held_at(token_id, &Addr::own(account.value))
    }

    /// What is at an address. For its trustee, its beneficiary and the
    /// token's issuer; nobody else is told.
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> Quantity {
        held_at(token_id, &addr(&address))
    }

    /// What `account` offers as a trustee for a kind of escrow in a
    /// token: its terms, or nothing. Public.
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: u8) -> Option<u8> {
        reading().offer(account.value, token_id, kind)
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
    use tokens2_core::events::Event;

    pub fn record(event: &Event) {
        let kind = event.index();
        let n = AccountNumber::new;
        let log = Wrapper::emit().history();
        match event.clone() {
            Event::TokenCreated { token, max_issued, issuer, .. } => {
                log.tokenLog(token, kind, max_issued, n(issuer));
            }
            Event::Accepted { token, account, .. } => {
                log.accepted(token, n(account));
            }
            Event::TokenFlagsSet { token, flags } => {
                log.tokenLog(token, kind, flags as u64, n(0));
            }
            Event::Transferred { token, from, to, amount, flags, memo, data, by, .. } => {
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
mod tests;
