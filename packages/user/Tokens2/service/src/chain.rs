//! The ledger the rules run against, as this service's tables and its
//! calls to `accounts`, `nft`, `sites` and `transact`.

use crate::tables::tables::*;
use psibase::services::accounts::Wrapper as Accounts;
use psibase::services::nft::Wrapper as Nfts;
use psibase::services::sites::Wrapper as Sites;
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, ServiceWrapper, Table};
use tokens2_core::events::{self, Audience, Event, Kind};
use core::ops::Bound;
use tokens2_core::ledger::{
    take_rows, Addr, Config, HeldKey, IconType, Inline, Ledger, LedgerRead, Offer, Record, Row, Rows, Slice, Token,
    WaitKey,
};
use tokens2_core::owned::{self, Entry};
use tokens2_core::{Account, Hash, Nid, State, Tid};

/// The tables of `service`. A query service reads another account's
/// tables and never writes.
pub struct Chain {
    pub service: AccountNumber,
    pub writable: bool,
}

fn acct(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

fn icon_path(token: Tid) -> String {
    let mut path = String::from("/icon/");
    path.push_str(&token.to_string());
    path
}

fn halves(tag: u128) -> (u64, u64) {
    ((tag >> 64) as u64, tag as u64)
}

fn whole(hi: u64, lo: u64) -> u128 {
    (u128::from(hi) << 64) | u128::from(lo)
}

macro_rules! table {
    ($self:ident, $table:ident) => {
        if $self.writable {
            $table::read_write()
        } else {
            $table::with_service($self.service)
        }
    };
}

fn record_of(row: RecordRow) -> Record {
    Record {
        own: row.own,
        held_for_others: row.held_for_others,
        held_for_me: row.held_for_me,
        state: State::from_u8(row.state).unwrap_or_default(),
        claimable: row
            .claimable
            .iter()
            .map(|e| Inline { trustee: e.trustee.value, kind: e.kind, amount: e.amount, settings: e.settings })
            .collect(),
        offers: row.offers.iter().map(|o| Offer { kind: o.kind, settings: o.settings }).collect(),
    }
}

/// The service that owns symbols and says which token each is on.
pub const SYMBOL_SERVICE: AccountNumber = psibase::account!("symbol");

impl Chain {
    /// This service's own tables, inside an action.
    pub fn own() -> Chain {
        Chain { service: psibase::get_service(), writable: true }
    }
    /// The tables of the token service, from its query service.
    pub fn reader(service: AccountNumber) -> Chain {
        Chain { service, writable: false }
    }
    /// The escrow at `addr`, wherever it is stored; `None` for none
    /// (`tokens2_core::ledger::escrow_at`). For what ships with this
    /// service: its own action and its own query service. A service of
    /// ANOTHER package should not read these tables, by this or any other
    /// way: their layout is this package's and nothing checks it across
    /// packages. It asks `getEscrow` as the escrow's trustee.
    pub fn escrow(&self, token: Tid, addr: &Addr) -> Option<Row> {
        tokens2_core::ledger::escrow_at(self, token, addr)
    }
}

impl Ledger for Chain {
    fn symbol_service(&self) -> Account {
        SYMBOL_SERVICE.value
    }
    fn config(&self) -> Config {
        let row = table!(self, SettingsTable).get_index_pk().get(&()).unwrap_or_default();
        Config { last_token: row.last_token }
    }
    fn set_config(&mut self, config: &Config) {
        let row = SettingsRow { last_token: config.last_token };
        table!(self, SettingsTable).put(&row).unwrap();
    }
    fn token(&self, id: Tid) -> Option<Token> {
        table!(self, TokenTable).get_index_pk().get(&id).map(|r| Token {
            id: r.id,
            precision: r.precision,
            flags: r.flags,
            nft: r.nft,
            issued: r.issued,
            burned: r.burned,
            max_issued: r.max_issued,
            symbol: r.symbol.value,
        })
    }
    fn set_token(&mut self, t: &Token) {
        let row = TokenRow {
            id: t.id,
            precision: t.precision,
            flags: t.flags,
            nft: t.nft,
            issued: t.issued,
            burned: t.burned,
            max_issued: t.max_issued,
            symbol: AccountNumber::new(t.symbol),
        };
        table!(self, TokenTable).put(&row).unwrap();
    }
    fn icon(&self, token: Tid) -> Option<Hash> {
        table!(self, IconTable).get_index_pk().get(&token).map(|r| r.hash)
    }
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>) {
        let table = table!(self, IconTable);
        match hash {
            Some(hash) => table.put(&IconRow { token, hash }).unwrap(),
            None => table.erase(&token),
        }
    }
    fn record(&self, account: Account, token: Tid) -> Option<Record> {
        table!(self, RecordTable).get_index_pk().get(&(acct(account), token)).map(record_of)
    }
    fn set_record(&mut self, account: Account, token: Tid, record: Option<&Record>) {
        let table = table!(self, RecordTable);
        match record {
            Some(r) => table
                .put(&RecordRow {
                    account: acct(account),
                    token,
                    own: r.own,
                    held_for_others: r.held_for_others,
                    held_for_me: r.held_for_me,
                    state: r.state as u8,
                    claimable: r
                        .claimable
                        .iter()
                        .map(|e| InlineEscrow {
                            trustee: acct(e.trustee),
                            kind: e.kind,
                            amount: e.amount,
                            settings: e.settings,
                        })
                        .collect(),
                    offers: r.offers.iter().map(|o| OfferRow { kind: o.kind, settings: o.settings }).collect(),
                })
                .unwrap(),
            None => table.erase(&(acct(account), token)),
        }
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        let (hi, lo) = halves(addr.tag);
        if addr.is_pending() {
            table!(self, PendingTable)
                .get_index_pk()
                .get(&(acct(addr.beneficiary), token, acct(addr.trustee), hi, lo))
                .map(|r| Row { amount: r.amount, settings: 0, memo: r.memo, data: r.data })
        } else {
            table!(self, EscrowTable)
                .get_index_pk()
                .get(&(acct(addr.beneficiary), token, acct(addr.trustee), addr.kind, hi, lo))
                .map(|r| Row { amount: r.amount, settings: r.settings, memo: r.memo, data: r.data })
        }
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>) {
        let (tag_hi, tag_lo) = halves(addr.tag);
        let (beneficiary, trustee) = (acct(addr.beneficiary), acct(addr.trustee));
        if addr.is_pending() {
            let table = table!(self, PendingTable);
            match row {
                Some(r) => table
                    .put(&PendingRow {
                        beneficiary,
                        trustee,
                        token,
                        tag_hi,
                        tag_lo,
                        amount: r.amount,
                        memo: r.memo.clone(),
                        data: r.data.clone(),
                    })
                    .unwrap(),
                // Both of this table's keys are made of the address and
                // the token, so the row need not be read to take its second
                // key out with it, as `erase` would read it: the rules
                // remove only a row they have read in this action
                // (gofractally/psibase#2402).
                None => table.remove(&PendingRow {
                    beneficiary,
                    trustee,
                    token,
                    tag_hi,
                    tag_lo,
                    amount: 0,
                    memo: String::new(),
                    data: Vec::new(),
                }),
            }
        } else {
            let table = table!(self, EscrowTable);
            match row {
                Some(r) => table
                    .put(&EscrowRow {
                        beneficiary,
                        trustee,
                        kind: addr.kind,
                        token,
                        tag_hi,
                        tag_lo,
                        amount: r.amount,
                        settings: r.settings,
                        memo: r.memo.clone(),
                        data: r.data.clone(),
                    })
                    .unwrap(),
                None => table.erase(&(beneficiary, token, trustee, addr.kind, tag_hi, tag_lo)),
            }
        }
    }
    fn owned_at(&self, account: Account, token: Tid) -> Option<(Tid, Vec<Entry>)> {
        // One seek: the last row whose key is not above (account, token),
        // if it is this account's. The range has no lower end on purpose:
        // the table library's reverse iteration does not give the row
        // whose key IS a range's lower end, and an account's first
        // record, (account, 0), would be exactly there.
        let a = acct(account);
        table!(self, OwnedTable)
            .get_index_pk()
            .range(..=(a, token))
            .next_back()
            .filter(|row| row.account == a)
            .map(|row| (row.start, row.entries))
    }
    fn set_owned(&mut self, account: Account, start: Tid, entries: Option<Vec<Entry>>) {
        let table = table!(self, OwnedTable);
        match entries {
            Some(entries) => table.put(&OwnedRow { account: acct(account), start, entries }).unwrap(),
            None => table.erase(&(acct(account), start)),
        }
    }
    fn token_of_nft(&self, nft: Nid) -> Option<Tid> {
        table!(self, TokenTable).get_index_by_nft().get(&nft).map(|row| row.id)
    }
    fn nft_service(&self) -> Account {
        psibase::services::nft::SERVICE.value
    }
    fn account_exists(&self, account: Account) -> bool {
        Accounts::call().exists(acct(account))
    }
    fn nft_owner(&self, nft: Nid) -> Option<Account> {
        Nfts::call().getNft(nft).map(|n| n.owner.value)
    }
    fn nft_mint(&mut self) -> Nid {
        Nfts::call().mint(None)
    }
    fn nft_credit(&mut self, nft: Nid, to: Account, _token: Tid) {
        // Straight to `to` if it accepts NFTs automatically, as an
        // account does unless it has said otherwise; else it waits.
        Nfts::call().transfer(nft, acct(to), "token ownership".into());
    }
    fn file_size(&self, hash: &Hash) -> Option<u32> {
        Sites::call().getSize(*hash)
    }
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash) {
        Sites::call().hardlink(icon_path(token).into(), kind.mime().to_string(), None, *hash);
    }
    fn unlink_icon(&mut self, token: Tid) {
        Sites::call().remove(icon_path(token).into());
    }
    fn data_ok(&self, data: &[u8]) -> bool {
        // Well formed, and no more: tags, sizes, counts, offsets, depth.
        // Whether a frame is the ONE encoding of its value (canonical) is
        // not checked here. That check re-encodes the frame, and brought
        // 75 KB of code and tables into this service (a third of it) to
        // judge at most 256 bytes that the service stores and never
        // reads. psio's encoders write the canonical form; a reader that
        // needs it checks it.
        psio::pjson::lazy::validate(data).is_ok()
    }
    fn pending_tag(&mut self, about: &[u8]) -> u128 {
        // The id of the transaction is the hash of its packed form. There
        // is no cheaper way to learn it than asking for the transaction,
        // which is why this is paid only by a transfer that waits and
        // never by one that lands.
        let transaction = psio::to_pssz(&Transact::call().getTransaction());
        let id = psibase::sha256(&transaction);
        let mut material = Vec::with_capacity(32 + about.len());
        material.extend_from_slice(&id);
        material.extend_from_slice(about);
        let hash = psibase::sha256(&material);
        let tag = u128::from_le_bytes(hash[..16].try_into().unwrap());
        // 0 means "no tag".
        tag.max(1)
    }
    fn emit(&mut self, audience: Audience, event: Event) {
        // Kept, so that history can be paged through later: a history
        // event of this service, which the node's indexer thread stores
        // and indexes beside the chain's thread (gofractally/psibase#2311).
        // It is streamed to nobody; it is read through this service's
        // queries.
        if event.kind() == Kind::History {
            crate::stored::record(&event);
        }
        // Streamed to the connections that may read it, as a UI event:
        // the node keeps nothing of it. (A history event's data is its
        // name and its packed arguments, which is what the index reads;
        // this is the view's own compact form, so it must not go out as
        // one.)
        let packed = events::pack(&audience, &event);
        unsafe {
            psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
        }
    }
}

/// The ends of a slice's stretch as keys of a table whose key starts with
/// the account whose list it is: `key` puts a list's key after it; a side
/// with no bound is the account's first or last possible key.
fn stretch<K: Copy, Full>(
    slice: &Slice<K>,
    key: impl Fn(K) -> Full,
    lowest: Full,
    highest: Full,
) -> (Bound<Full>, Bound<Full>) {
    let from = match slice.from {
        Bound::Included(k) => Bound::Included(key(k)),
        Bound::Excluded(k) => Bound::Excluded(key(k)),
        Bound::Unbounded => Bound::Included(lowest),
    };
    let to = match slice.to {
        Bound::Included(k) => Bound::Included(key(k)),
        Bound::Excluded(k) => Bound::Excluded(key(k)),
        Bound::Unbounded => Bound::Included(highest),
    };
    (from, to)
}

const LOWEST: AccountNumber = AccountNumber::new(0);
const HIGHEST: AccountNumber = AccountNumber::new(u64::MAX);

impl LedgerRead for Chain {
    fn records_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, Record> {
        let a = acct(account);
        let table = table!(self, RecordTable);
        let index = table.get_index_pk();
        let rows = index
            .range(stretch(slice, |token| (a, token), (a, 0), (a, u32::MAX)))
            .map(|r| (r.token, record_of(r)));
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn held_for(&self, beneficiary: Account, slice: &Slice<HeldKey>) -> Rows<HeldKey, Row> {
        let b = acct(beneficiary);
        let table = table!(self, EscrowTable);
        let index = table.get_index_pk();
        let rows = index
            .range(stretch(
                slice,
                |(token, trustee, kind, tag)| {
                    let (hi, lo) = halves(tag);
                    (b, token, acct(trustee), kind, hi, lo)
                },
                (b, 0, LOWEST, 0, 0, 0),
                (b, u32::MAX, HIGHEST, u8::MAX, u64::MAX, u64::MAX),
            ))
            .map(|r| {
                let key = (r.token, r.trustee.value, r.kind, whole(r.tag_hi, r.tag_lo));
                (key, Row { amount: r.amount, settings: r.settings, memo: r.memo, data: r.data })
            });
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn waiting_for(&self, beneficiary: Account, slice: &Slice<WaitKey>) -> Rows<WaitKey, Row> {
        let b = acct(beneficiary);
        let table = table!(self, PendingTable);
        let index = table.get_index_pk();
        let rows = index
            .range(stretch(
                slice,
                |(token, trustee, tag)| {
                    let (hi, lo) = halves(tag);
                    (b, token, acct(trustee), hi, lo)
                },
                (b, 0, LOWEST, 0, 0),
                (b, u32::MAX, HIGHEST, u64::MAX, u64::MAX),
            ))
            .map(|r| {
                let key = (r.token, r.trustee.value, whole(r.tag_hi, r.tag_lo));
                (key, Row { amount: r.amount, settings: 0, memo: r.memo, data: r.data })
            });
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn waiting_from(&self, trustee: Account, slice: &Slice<WaitKey>) -> Rows<WaitKey, Row> {
        let t = acct(trustee);
        let table = table!(self, PendingTable);
        let index = table.get_index_by_trustee();
        let rows = index
            .range(stretch(
                slice,
                |(token, beneficiary, tag)| {
                    let (hi, lo) = halves(tag);
                    (t, token, acct(beneficiary), hi, lo)
                },
                (t, 0, LOWEST, 0, 0),
                (t, u32::MAX, HIGHEST, u64::MAX, u64::MAX),
            ))
            // A transfer to oneself that waits is in the other list.
            .filter(|r| r.beneficiary != t)
            .map(|r| {
                let key = (r.token, r.beneficiary.value, whole(r.tag_hi, r.tag_lo));
                (key, Row { amount: r.amount, settings: 0, memo: r.memo, data: r.data })
            });
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn owned_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, bool> {
        let a = acct(account);
        let table = table!(self, OwnedTable);
        let index = table.get_index_pk();
        // The record that holds the slice's first token starts at or
        // below it: one lookup backwards finds where to begin, and the
        // records from there on are read only as far as the page goes.
        let first = match slice.from {
            Bound::Included(token) | Bound::Excluded(token) => {
                // (No lower end: see `owned_at`.)
                index.range(..=(a, token)).next_back().filter(|row| row.account == a).map_or(0, |row| row.start)
            }
            Bound::Unbounded => 0,
        };
        let last = match slice.to {
            Bound::Included(token) | Bound::Excluded(token) => token,
            Bound::Unbounded => u32::MAX,
        };
        let within = (slice.from, slice.to);
        // The stretch begins with the record (a, first), which is a row.
        // Its lower end is the key just before that one, left out: a page
        // from the end is read in reverse, and the table library's reverse
        // iteration does not give a row whose key is an included lower
        // end (see `owned_at`). An account's number is never 0.
        let before = match first.checked_sub(1) {
            Some(below) => (a, below),
            None => (AccountNumber::new(a.value.wrapping_sub(1)), u32::MAX),
        };
        let rows = index
            .range((Bound::Excluded(before), Bound::Included((a, last))))
            .flat_map(|row| row.entries.into_iter().map(|e| (owned::token_of(e), owned::is_offered(e))))
            .filter(|(token, _)| core::ops::RangeBounds::contains(&within, token));
        take_rows(rows, slice.limit, slice.from_end)
    }
}
