//! The token service (gofractally/psibase#2325). The rules are in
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
    /// The escrow's type: 0 none, 1 a transfer that waits, 2 fuel; from
    /// 16 up, whatever the trustee means by it.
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

    /// What is at an address of a token, for whoever may know: an
    /// account's own balance for the account, an escrow for its trustee
    /// and its beneficiary, and either for the token's owner (who can
    /// recall it). Anybody else is refused. The one check behind
    /// `getBalance` and `getEscrow`.
    fn held_at(token_id: u32, a: &Addr) -> Quantity {
        let chain = reading();
        let sender = get_sender().value;
        // `nft` is asked who owns the token only for a caller that is
        // neither party: a trustee reading what it holds (an exchange
        // does, in every one of its actions) pays for no call into `nft`.
        if sender != a.trustee
            && sender != a.beneficiary
            && chain.token(token_id).and_then(|t| chain.nft_owner(t.nft)) != Some(sender)
        {
            abort_message(Error::Unauthorized.message());
        }
        if a.is_own() {
            return chain.record(a.trustee, token_id).map_or(0, |r| r.own).into();
        }
        tokens2_core::ledger::escrow_at(&chain, token_id, a).map_or(0, |r| r.amount).into()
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
            for column in 2..=5 {
                add_index("activity", column);
                // And over the same column with the token (column 0), so
                // that an account's history in ONE token is read from an
                // index too, however much the account did in others.
                events::Wrapper::call().addCompositeIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from("activity"),
                    column,
                    0,
                );
            }
            add_index("tokenLog", 0);
            // To be told by `nft` of every movement of the NFTs this
            // service issues, each of which changes somebody's list of
            // tokens (`nftMoved`).
            psibase::services::nft::Wrapper::call().setNotify(psibase::services::nft::notify::ALL);
        }
    }

    /// Creates a token owned by the sender and gives its number.
    /// `precision` is the number of decimal places shown, at most 8;
    /// `max_issued` is the most that may ever be minted.
    #[action]
    fn create(precision: Precision, max_issued: Quantity) -> u32 {
        run(Action::Create { precision: precision.value(), max_issued: max_issued.value }).unwrap()
    }

    /// The owner makes `amount` new tokens, into its own balance.
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Mint { token: token_id, amount: amount.value, memo: memo.to_string() });
    }

    /// Destroys `amount` of the sender's own balance.
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) {
        run(Action::Burn { token: token_id, amount: amount.value, memo: memo.to_string() });
    }

    /// The token's owner destroys `amount` at an address: a balance or an
    /// escrow. Refused once the token is unrecallable.
    #[action]
    fn recall(token_id: u32, from: Address, amount: Quantity, memo: Memo) {
        run(Action::Recall {
            token: token_id,
            from: addr(&from),
            amount: amount.value,
            memo: memo.to_string(),
        });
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
    fn transfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        requireAck: bool,
    ) {
        run(Action::Transfer {
            token: token_id,
            from: addr(&from),
            to: addr(&to),
            amount: amount.value,
            memo: memo.to_string(),
            data,
            require_ack: requireAck,
        });
    }

    /// What the sender does with deposits of this token to its balance
    /// from now on: 0 ask (they wait), 1 accept (they land; accepting a
    /// token is agreeing to its terms), 2 reject (they fail). What it
    /// holds and what already waits are untouched.
    #[action]
    fn setState(token_id: u32, state: u8) {
        let state = match State::from_u8(state) {
            Some(state) => state,
            None => abort_message(Error::BadState.message()),
        };
        run(Action::SetState { token: token_id, state });
    }

    /// The sender, as a trustee, offers escrows of type `kind` in this
    /// token to anyone, for any beneficiary, with these settings (bits:
    /// 1 the beneficiary may not withdraw, 2 deposits land, 4 anyone may
    /// deposit, 8 kept when empty, 16 may leave in part). No settings
    /// withdraws the offer. Escrows already open keep theirs.
    #[action]
    fn setOffer(token_id: u32, kind: u8, settings: Option<u8>) {
        run(Action::SetOffer { token: token_id, kind, settings });
    }

    /// Turns one of a token's settings on or off, by number: 0
    /// unrecallable, which cannot be turned off. Owner only.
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

    /// What `account` can spend itself. For the account and the token's
    /// owner; nobody else is told. (What a wallet shows of a balance comes
    /// from the query service, which asks who is asking; an action that
    /// answered anybody was that same balance one push away.)
    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> Quantity {
        held_at(token_id, &Addr::own(account.value))
    }

    /// What is in an escrow. For its trustee, its beneficiary and the
    /// token's owner; nobody else is told.
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> Quantity {
        held_at(token_id, &addr(&address))
    }

    /// What `account` offers as a trustee for a type of escrow in a
    /// token: its settings, or nothing. Public.
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: u8) -> Option<u8> {
        reading().record(account.value, token_id).and_then(|r| r.offer(kind))
    }

    /// From the `nft` service and nobody else: an NFT this service
    /// issued, which carries the control of a token, moved by somebody
    /// else's act (`what` is one bit of `nft`'s `notify`: offered, an
    /// offer taken back, taken, burned). Keeps each account's list of the
    /// tokens it controls and is offered, which `ownedTokens` reads. It
    /// refuses no movement.
    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        run(Action::NftMoved { nft: nft_id, what, from: from.value, to: to.value });
    }

    // The stored history, until the node's own history index is fed from
    // the events it is given.

    /// One movement of funds. `kind` is the number of the event in
    /// `tokens2_core::events`. `a` and `b` are the trustee and the
    /// beneficiary of the address the funds left, `c` and `d` of the
    /// address they are at now, with the type and the tag of each of the
    /// two addresses; an address that does not apply (what was minted came
    /// from nowhere) is empty accounts and an empty tag. Each address is
    /// recorded whole: a transfer that waited keeps its tag in the entry
    /// that ends it wherever it goes next, so the two can be told to be
    /// the same transfer.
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
    }

    /// One change to a token itself: created, settings.
    #[event(history)]
    pub fn tokenLog(token_id: u32, kind: u8, value: u64, account: AccountNumber) {}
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
            Event::TokenCreated { token, precision, max_issued, .. } => {
                log.tokenLog(token, kind, max_issued, n(precision as u64));
            }
            Event::TokenFlagsSet { token, flags } => {
                log.tokenLog(token, kind, flags as u64, n(0));
            }
            Event::Minted { token, to, amount, memo } => {
                log.activity(token, kind, n(0), n(0), n(to), n(to), 0, 0, String::new(), String::new(), amount, memo);
            }
            Event::Burned { token, account, amount, memo } => {
                log.activity(token, kind, n(account), n(account), n(0), n(0), 0, 0, String::new(), String::new(), amount, memo);
            }
            Event::Recalled { token, from, amount, memo, .. } => {
                log.activity(
                    token,
                    kind,
                    n(from.trustee),
                    n(from.beneficiary),
                    n(0),
                    n(0),
                    from.kind,
                    0,
                    tag_text(from.tag),
                    String::new(),
                    amount,
                    memo,
                );
            }
            Event::Transferred { token, from, to, amount, memo, .. } => {
                // Both tags, each with its own address. (One column held
                // the destination's if it had one: a waiting transfer
                // passed on into a tagged holding, or on to somebody it
                // waits for again, was then recorded under the new tag
                // and its own was lost.)
                log.activity(
                    token,
                    kind,
                    n(from.trustee),
                    n(from.beneficiary),
                    n(to.trustee),
                    n(to.beneficiary),
                    from.kind,
                    to.kind,
                    tag_text(from.tag),
                    tag_text(to.tag),
                    amount,
                    memo,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
