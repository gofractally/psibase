//! The ledger the rules run against, as this service's tables and its
//! calls to `accounts`, `sites`, `transact` and (one) a token's issuer.

use crate::tables::tables::*;
use psibase::services::accounts::Wrapper as Accounts;
use psibase::services::sites::Wrapper as Sites;
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, ServiceWrapper, Table};
use tokens2_core::events::{self, Audience, Event, Kind};
use core::ops::Bound;
use tokens2_core::ledger::{take_rows, Addr, Config, IconType, Ledger, LedgerRead, Row, RowKey, Rows, Slice, Token};
use tokens2_core::{Account, Amount, Hash, Holder, Tid};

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
    /// What is at an address: its row, or the token's numbers for
    /// unissued and retired (`tokens2_core::ledger::at`). For what ships
    /// with this service: its own actions and its own query service.
    pub fn at(&self, token: Tid, addr: &Addr) -> Option<Row> {
        tokens2_core::ledger::at(self, token, addr)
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
            issuer: r.issuer.value,
            issued: r.issued,
            retired: r.retired,
            max_issued: r.max_issued,
            symbol: r.symbol.value,
        })
    }
    fn set_token(&mut self, t: &Token) {
        let row = TokenRow {
            id: t.id,
            precision: t.precision,
            flags: t.flags,
            issuer: AccountNumber::new(t.issuer),
            issued: t.issued,
            retired: t.retired,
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
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        // One get, by the whole key.
        let (hi, lo) = halves(addr.tag);
        table!(self, AddressTable)
            .get_index_pk()
            .get(&(acct(addr.beneficiary), token, acct(addr.trustee), addr.kind, hi, lo))
            .map(|r| Row { amount: r.amount, terms: r.terms, orders: r.orders })
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>, existed: bool) {
        // One put or one remove, by the whole key: the table has no
        // second index, so nothing is read to write it.
        let (tag_hi, tag_lo) = halves(addr.tag);
        let (beneficiary, trustee) = (acct(addr.beneficiary), acct(addr.trustee));
        let table = table!(self, AddressTable);
        match row {
            Some(r) => table
                .put(&AddressRow {
                    beneficiary,
                    trustee,
                    kind: addr.kind,
                    token,
                    tag_hi,
                    tag_lo,
                    amount: r.amount,
                    terms: r.terms,
                    orders: r.orders,
                })
                .unwrap(),
            None => table.erase(&(beneficiary, token, trustee, addr.kind, tag_hi, tag_lo)),
        }
        // The display index of what a trustee holds for somebody else:
        // written only when such a row is made or removed, which the
        // caller knows from having read the row (`existed`). Never read
        // here.
        if addr.trustee != addr.beneficiary && existed != row.is_some() {
            let listed = ByTrusteeRow { trustee, token, beneficiary, kind: addr.kind, tag_hi, tag_lo };
            // Opened for writing only: an action may not read the
            // write-only database, and this one never does.
            let index = ByTrusteeTable::with_mode(psibase::KvMode::Write);
            if row.is_some() {
                index.put(&listed).unwrap();
            } else {
                index.remove(&listed);
            }
        }
    }
    fn offer(&self, trustee: Account, token: Tid, kind: u8) -> Option<u8> {
        table!(self, OfferTable).get_index_pk().get(&(acct(trustee), token, kind)).map(|r| r.terms)
    }
    fn set_offer(&mut self, trustee: Account, token: Tid, kind: u8, terms: Option<u8>) {
        let table = table!(self, OfferTable);
        match terms {
            Some(terms) => table.put(&OfferRow { trustee: acct(trustee), token, kind, terms }).unwrap(),
            None => table.erase(&(acct(trustee), token, kind)),
        }
    }
    fn holder(&self, token: Tid, account: Account) -> Option<Holder> {
        table!(self, HolderTable).get_index_pk().get(&(token, acct(account))).and_then(|r| Holder::from_u8(r.holder).flatten())
    }
    fn set_holder(&mut self, token: Tid, account: Account, holder: Option<Holder>) {
        let table = table!(self, HolderTable);
        match holder {
            Some(_) => table.put(&HolderRow { token, account: acct(account), holder: Holder::to_u8(holder) }).unwrap(),
            None => table.erase(&(token, acct(account))),
        }
    }
    fn list_issued(&mut self, issuer: Account, token: Tid) {
        // (Write-only: see `set_row`.)
        IssuedTable::with_mode(psibase::KvMode::Write).put(&IssuedRow { issuer: acct(issuer), token }).unwrap();
    }
    fn list_holder(&mut self, token: Tid, account: Account) {
        AcceptedTable::with_mode(psibase::KvMode::Write).put(&AcceptedRow { token, account: acct(account) }).unwrap();
    }
    fn account_exists(&self, account: Account) -> bool {
        Accounts::call().exists(acct(account))
    }
    fn holder_asks(&mut self, issuer: Account, token: Tid, account: Account) -> bool {
        // THE ONE CALL TO A TOKEN'S ISSUER. Returning is approval. A
        // refusal does not return: the issuer's service aborts with its
        // own message, and an issuer account with no service cannot be
        // called at all; either way the acceptance fails. (The issuer's
        // service cannot enter this one again while it is asked.)
        psibase::services::tokens2::issuer::Wrapper::call_to(acct(issuer)).holderAsks(token, acct(account));
        true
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
    fn prove(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, data: &[u8]) {
        // A merkle event: consensus, in the block's event tree, provable
        // to another chain.
        let n = AccountNumber::new;
        crate::Wrapper::emit().merkle().proven(
            token,
            n(from.trustee),
            n(from.beneficiary),
            n(to.trustee),
            n(to.beneficiary),
            from.kind,
            to.kind,
            crate::tag_text(from.tag),
            crate::tag_text(to.tag),
            amount,
            memo.to_string(),
            data.to_vec(),
        );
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
    fn mine(&self, account: Account, slice: &Slice<RowKey>) -> Rows<RowKey, Row> {
        let b = acct(account);
        let table = table!(self, AddressTable);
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
                (key, Row { amount: r.amount, terms: r.terms, orders: r.orders })
            });
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn held_by(&self, account: Account, slice: &Slice<RowKey>) -> Rows<RowKey, Row> {
        // The display index gives the addresses; each row is then read
        // by its key. (A listed address always has a row: both are
        // written by the one `set_row`.)
        let t = acct(account);
        let listed = table!(self, ByTrusteeTable);
        let index = listed.get_index_pk();
        let rows = index
            .range(stretch(
                slice,
                |(token, beneficiary, kind, tag)| {
                    let (hi, lo) = halves(tag);
                    (t, token, acct(beneficiary), kind, hi, lo)
                },
                (t, 0, LOWEST, 0, 0, 0),
                (t, u32::MAX, HIGHEST, u8::MAX, u64::MAX, u64::MAX),
            ))
            .filter_map(|r| {
                let tag = whole(r.tag_hi, r.tag_lo);
                let addr = Addr::tagged(account, r.beneficiary.value, r.kind, tag);
                self.row(r.token, &addr).map(|row| ((r.token, r.beneficiary.value, r.kind, tag), row))
            });
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn issued_by(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, ()> {
        let a = acct(account);
        let table = table!(self, IssuedTable);
        let index = table.get_index_pk();
        let rows = index.range(stretch(slice, |token| (a, token), (a, 0), (a, u32::MAX))).map(|r| (r.token, ()));
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn holders_of(&self, token: Tid, slice: &Slice<Account>) -> Rows<Account, ()> {
        let table = table!(self, AcceptedTable);
        let index = table.get_index_pk();
        let rows = index
            .range(stretch(slice, |account| (token, acct(account)), (token, LOWEST), (token, HIGHEST)))
            .map(|r| (r.account.value, ()));
        take_rows(rows, slice.limit, slice.from_end)
    }
}
