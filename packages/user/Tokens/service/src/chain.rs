//! The ledger the rules run against, as this service's tables and its
//! calls to `accounts`, `sites`, `transact` and (one) a token's issuer.

use crate::tables::tables::*;
use core::ops::Bound;
use psibase::services::accounts::Wrapper as Accounts;
use psibase::services::sites::Wrapper as Sites;
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, ServiceWrapper, Table};
use tokens_core::events::{self, Audience, Event, Kind};
use tokens_core::ledger::{
    take_rows, Addr, Ask, Config, IconType, Ledger, LedgerRead, Reply, Row, RowKey, Rows, Slice,
    Token, Totals,
};
use tokens_core::name::TokenName;
use tokens_core::stats::Stats;
use tokens_core::{Account, Amount, Hash, Holder, Tid};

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

/// THE TIME OF THE BLOCK BEING BUILT, in seconds: from the chain's status
/// row, read where it lies and one member of it looked at. No call to
/// another service and nothing of the row unpacked (unpacking a block's
/// header brought 22 KB of code into this service for eight bytes); and
/// no path that can fail: a row that is not there reads as 0.
fn block_seconds() -> u32 {
    use psibase::BlockHeaderPsszAccessors;
    use psibase::{status_key, StatusRow, StatusRowPsszAccessors};
    let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
    let Some(row) = psibase::kv_get_bytes(&native, &psio::to_key(&status_key())) else {
        return 0;
    };
    let time = psio::PsszView::<StatusRow>::trusted(&row).current().time();
    let mut micros = [0u8; 8];
    for (to, from) in micros.iter_mut().zip(time.bytes()) {
        *to = *from;
    }
    (i64::from_le_bytes(micros) / 1_000_000) as u32
}

/// The service that owns symbols and says which token each is on.
pub const SYMBOL_SERVICE: AccountNumber = psibase::account!("symbol");

impl Chain {
    /// This service's own tables, inside an action.
    pub fn own() -> Chain {
        Chain {
            service: psibase::get_service(),
            writable: true,
        }
    }
    /// The tables of the token service, from its query service.
    pub fn reader(service: AccountNumber) -> Chain {
        Chain {
            service,
            writable: false,
        }
    }
    /// What is at an address: its row, or the token's numbers for
    /// unissued and retired (`tokens_core::ledger::at`). For what ships
    /// with this service: its own actions and its own query service.
    pub fn at(&self, token: Tid, addr: &Addr) -> Option<Row> {
        tokens_core::ledger::at(self, token, addr)
    }
}

impl Ledger for Chain {
    fn symbol_service(&self) -> Account {
        SYMBOL_SERVICE.value
    }
    fn config(&self) -> Config {
        let row = table!(self, SettingsTable)
            .get_index_pk()
            .get(&())
            .unwrap_or_default();
        Config {
            last_token: row.last_token,
        }
    }
    fn set_config(&mut self, config: &Config) {
        let row = SettingsRow {
            last_token: config.last_token,
        };
        table!(self, SettingsTable).put(&row).unwrap();
    }
    fn token(&self, id: Tid) -> Option<Token> {
        table!(self, TokenTable)
            .get_index_pk()
            .get(&id)
            .map(|r| Token {
                id: r.id,
                precision: r.precision,
                flags: r.flags,
                proxies: r.proxies,
                may_proxy: r.may_proxy,
                issuer: r.issuer.value,
                max_issued: r.max_issued,
                symbol: r.symbol.value,
                cancelled: r.cancelled,
                stats: Stats {
                    transfers: r.transfers,
                    volume: whole(r.volume_hi, r.volume_lo),
                    moves: r.moves,
                    moved: whole(r.moved_hi, r.moved_lo),
                    holders: r.holders,
                    day: r.day,
                },
            })
    }
    fn set_token(&mut self, t: &Token) {
        let row = TokenRecord {
            id: t.id,
            precision: t.precision,
            flags: t.flags,
            proxies: t.proxies,
            may_proxy: t.may_proxy,
            issuer: AccountNumber::new(t.issuer),
            max_issued: t.max_issued,
            symbol: AccountNumber::new(t.symbol),
            cancelled: t.cancelled,
            transfers: t.stats.transfers,
            volume_hi: halves(t.stats.volume).0,
            volume_lo: halves(t.stats.volume).1,
            moves: t.stats.moves,
            moved_hi: halves(t.stats.moved).0,
            moved_lo: halves(t.stats.moved).1,
            holders: t.stats.holders,
            day: t.stats.day,
        };
        table!(self, TokenTable).put(&row).unwrap();
    }
    fn remove_token(&mut self, token: Tid) {
        table!(self, TokenTable).erase(&token);
    }
    fn totals(&self, token: Tid) -> Totals {
        table!(self, TotalsTable)
            .get_index_pk()
            .get(&token)
            .map_or(Totals::default(), |r| Totals {
                issued: r.issued,
                retired: r.retired,
            })
    }
    fn set_totals(&mut self, token: Tid, totals: Option<&Totals>) {
        let table = table!(self, TotalsTable);
        match totals {
            Some(t) => table
                .put(&TotalsRow {
                    token,
                    issued: t.issued,
                    retired: t.retired,
                })
                .unwrap(),
            None => table.erase(&token),
        }
    }
    fn icon(&self, token: Tid) -> Option<Hash> {
        table!(self, IconTable)
            .get_index_pk()
            .get(&token)
            .map(|r| r.hash)
    }
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>) {
        let table = table!(self, IconTable);
        match hash {
            Some(hash) => table.put(&IconRow { token, hash }).unwrap(),
            None => table.erase(&token),
        }
    }
    fn name(&self, token: Tid) -> Option<TokenName> {
        let row = table!(self, NameTable).get_index_pk().get(&token)?;
        TokenName::parse(&row.group, &row.name)
    }
    fn named(&self, issuer: Account, name: &TokenName) -> Option<Tid> {
        table!(self, NameTable)
            .get_index_by_name()
            .get(&(
                acct(issuer),
                name.group().to_string(),
                name.name().to_string(),
            ))
            .map(|r| r.token)
    }
    fn set_name(&mut self, token: Tid, issuer: Account, name: Option<&TokenName>) {
        let table = table!(self, NameTable);
        match name {
            Some(n) => table
                .put(&NameRow {
                    token,
                    issuer: acct(issuer),
                    group: n.group().to_string(),
                    name: n.name().to_string(),
                })
                .unwrap(),
            None => table.erase(&token),
        }
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        // One get, by the whole key.
        let (hi, lo) = halves(addr.tag);
        table!(self, AddressTable)
            .get_index_pk()
            .get(&(
                acct(addr.beneficiary),
                token,
                acct(addr.trustee),
                addr.kind,
                hi,
                lo,
            ))
            .map(|r| Row {
                amount: r.amount,
                terms: r.terms,
                orders: r.orders,
            })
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
            let listed = ByTrusteeRow {
                trustee,
                token,
                beneficiary,
                kind: addr.kind,
                tag_hi,
                tag_lo,
            };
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
        table!(self, OfferTable)
            .get_index_pk()
            .get(&(acct(trustee), token, kind))
            .map(|r| r.terms)
    }
    fn set_offer(&mut self, trustee: Account, token: Tid, kind: u8, terms: Option<u8>) {
        let table = table!(self, OfferTable);
        match terms {
            Some(terms) => table
                .put(&OfferRow {
                    trustee: acct(trustee),
                    token,
                    kind,
                    terms,
                })
                .unwrap(),
            None => table.erase(&(acct(trustee), token, kind)),
        }
    }
    fn holder(&self, token: Tid, account: Account) -> Option<Holder> {
        table!(self, HolderTable)
            .get_index_pk()
            .get(&(token, acct(account)))
            .and_then(|r| Holder::from_u8(r.holder).flatten())
    }
    fn set_holder(&mut self, token: Tid, account: Account, holder: Option<Holder>) {
        let table = table!(self, HolderTable);
        match holder {
            Some(_) => table
                .put(&HolderRow {
                    token,
                    account: acct(account),
                    holder: Holder::to_u8(holder),
                })
                .unwrap(),
            None => table.erase(&(token, acct(account))),
        }
    }
    fn list_issued(&mut self, issuer: Account, token: Tid) {
        // (Write-only: see `set_row`.)
        IssuedTable::with_mode(psibase::KvMode::Write)
            .put(&IssuedRow {
                issuer: acct(issuer),
                token,
            })
            .unwrap();
    }
    fn list_holder(&mut self, token: Tid, account: Account) {
        AcceptedTable::with_mode(psibase::KvMode::Write)
            .put(&AcceptedRow {
                token,
                account: acct(account),
            })
            .unwrap();
    }
    fn account_exists(&self, account: Account) -> bool {
        Accounts::call().exists(acct(account))
    }
    fn unlist_issued(&mut self, issuer: Account, token: Tid) {
        IssuedTable::with_mode(psibase::KvMode::Write).remove(&IssuedRow {
            issuer: acct(issuer),
            token,
        });
    }
    fn unlist_holder(&mut self, token: Tid, account: Account) {
        AcceptedTable::with_mode(psibase::KvMode::Write).remove(&AcceptedRow {
            token,
            account: acct(account),
        });
    }
    fn now(&self) -> u32 {
        // (Asked only by `cancel` and `sweep`.)
        block_seconds()
    }
    fn day(&self) -> u16 {
        // (Asked once by each movement that counts toward a token's
        // totals, or issues or retires.)
        tokens_core::stats::day_of(block_seconds())
    }
    fn ask(&mut self, issuer: Account, token: Tid, question: &Ask) -> tokens_core::Result<Reply> {
        // THE CALL TO A TOKEN'S ISSUER. A refusal does not return: the
        // issuer's service aborts with its own message, and an issuer
        // account with no service cannot be called at all; either way
        // the action fails. WHILE IT IS ASKED THE ISSUER'S SERVICE MAY
        // ENTER THIS ONE AGAIN (the service is `recursive`): this action
        // has written nothing, and keeps nothing it read.
        use crate::Address;
        use psibase::services::tokens::issuer::Wrapper as Issuer;
        let to = Issuer::call_to(acct(issuer));
        let handled = match question.clone() {
            Ask::Transfer {
                sender,
                from,
                to: dest,
                amount,
                memo,
                data,
                flags,
                terms,
            } => to.onTransfer(
                token,
                acct(sender),
                Address::of(&from).into(),
                Address::of(&dest).into(),
                amount.into(),
                memo,
                data,
                flags,
                terms,
            ),
            Ask::Accept { account } => to.onAccept(token, acct(account)),
            Ask::SetOrder {
                sender,
                addr,
                on,
                terms,
            } => to.onSetOrder(token, acct(sender), Address::of(&addr).into(), on, terms),
            Ask::SetOffer {
                sender,
                kind,
                terms,
            } => to.onSetOffer(token, acct(sender), kind, terms),
            Ask::Read { asker, addr } => {
                return Ok(
                    match to.onRead(token, acct(asker), Address::of(&addr).into()) {
                        // (The row as the issuer's books have it.)
                        Some(e) => Reply::Answered(e.exists.then_some(Row {
                            amount: e.amount.value,
                            terms: e.terms,
                            orders: e.orders,
                        })),
                        None => Reply::Continue,
                    },
                );
            }
        };
        Ok(if handled {
            Reply::Handled(0)
        } else {
            Reply::Continue
        })
    }
    fn file_size(&self, hash: &Hash) -> Option<u32> {
        Sites::call().getSize(*hash)
    }
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash) {
        Sites::call().hardlink(
            icon_path(token).into(),
            kind.mime().to_string(),
            None,
            *hash,
        );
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
    fn prove(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
    ) {
        // A merkle event: consensus, in the block's event tree, provable
        // to another chain. It goes to the merkle service
        // (gofractally/psibase#2447). A MERKLE EVENT IS PUBLIC: whoever
        // names this service and the key is given the value and its proof
        // without signing in (its readers are other chains and relayers).
        // THE KEY is what both sides and a relayer can compute again
        // (`crate::proof_key`); THE VALUE is the packed `proven` record,
        // memo and data included.
        let n = AccountNumber::new;
        let event = crate::service::psio_merkle_events::args::proven {
            token_id: token,
            a: n(from.trustee),
            b: n(from.beneficiary),
            c: n(to.trustee),
            d: n(to.beneficiary),
            from_kind: from.kind,
            to_kind: to.kind,
            from_tag: crate::tag_text(from.tag),
            to_tag: crate::tag_text(to.tag),
            amount,
            memo: memo.to_string(),
            data: data.to_vec(),
        };
        psibase::services::merkle::Wrapper::call().emit(
            0,
            crate::proof_key(token, from.beneficiary, to.beneficiary),
            psio::to_pssz(&event),
            crate::PROOF_DAYS,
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
                (
                    key,
                    Row {
                        amount: r.amount,
                        terms: r.terms,
                        orders: r.orders,
                    },
                )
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
                self.row(r.token, &addr)
                    .map(|row| ((r.token, r.beneficiary.value, r.kind, tag), row))
            });
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn issued_by(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, ()> {
        let a = acct(account);
        let table = table!(self, IssuedTable);
        let index = table.get_index_pk();
        let rows = index
            .range(stretch(slice, |token| (a, token), (a, 0), (a, u32::MAX)))
            .map(|r| (r.token, ()));
        take_rows(rows, slice.limit, slice.from_end)
    }
    fn holders_of(&self, token: Tid, slice: &Slice<Account>) -> Rows<Account, ()> {
        let table = table!(self, AcceptedTable);
        let index = table.get_index_pk();
        let rows = index
            .range(stretch(
                slice,
                |account| (token, acct(account)),
                (token, LOWEST),
                (token, HIGHEST),
            ))
            .map(|r| (r.account.value, ()));
        take_rows(rows, slice.limit, slice.from_end)
    }
}
