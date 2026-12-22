//! The ledger the rules run against, as this service's tables and its
//! calls to `accounts`, the chain's sequence and (one) a token's issuer.

use crate::tables::tables::*;
use core::ops::Bound;
use psibase::services::accounts::Wrapper as Accounts;
use psibase::{AccountNumber, ServiceWrapper, Table};
use tokens_core::events::{self, Audience, Event, Kind};
use tokens_core::ledger::{
    take_rows, Addr, Ask, Config, Ledger, LedgerRead, Reply, Row, RowKey, Rows, Slice, Token,
    Totals, Words,
};
use tokens_core::log::{Entry, Seq, LOG_RETENTION_SECONDS};
use tokens_core::name::TokenName;
use tokens_core::stats::DayTotals;
use tokens_core::stats::Stats;
use tokens_core::{Account, Amount, Handle, Holder, Tid};

/// The tables of `service`. A query service reads another account's
/// tables and never writes.
pub struct Chain {
    pub service: AccountNumber,
    pub writable: bool,
}

fn acct(a: Account) -> AccountNumber {
    AccountNumber::new(a)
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

/// A name as the rows and the actions hold it.
fn stored(name: &TokenName) -> psibase::services::token_types::TokenName {
    psibase::services::token_types::TokenName::new(name.number())
}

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
    /// A token's totals at the close of its last `last` closed days,
    /// oldest first: the rows of `DayTable`, read from the end.
    pub fn days(&self, token: Tid, last: usize) -> Vec<(u16, DayTotals)> {
        let table = table!(self, DayTable);
        let mut days: Vec<(u16, DayTotals)> = table
            .get_index_pk()
            .range((token, 0u16)..=(token, u16::MAX))
            .rev()
            .take(last)
            .map(|row| {
                (
                    row.day,
                    DayTotals {
                        transfers: row.transfers,
                        volume: row.volume,
                        moves: row.moves,
                        moved: row.moved,
                        holders: row.holders,
                        issued: row.issued,
                        retired: row.retired,
                    },
                )
            })
            .collect();
        days.reverse();
        days
    }
    /// The names `trustee` gave its kinds of account (`nameKind`), by
    /// kind: at most 240 rows, there being that many kinds to name.
    pub fn kind_names(&self, trustee: Account) -> Vec<(u8, String)> {
        table!(self, KindNameTable)
            .get_index_pk()
            .range((acct(trustee), 0u8)..=(acct(trustee), u8::MAX))
            .map(|row| (row.kind, row.name))
            .collect()
    }
}

impl Ledger for Chain {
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
                cancelled: r.cancelled,
                stats: Stats {
                    transfers: r.transfers,
                    volume: r.volume,
                    moves: r.moves,
                    moved: r.moved,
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
            cancelled: t.cancelled,
            transfers: t.stats.transfers,
            volume: t.stats.volume,
            moves: t.stats.moves,
            moved: t.stats.moved,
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
    fn icon(&self, token: Tid) -> Option<Handle> {
        table!(self, IconTable)
            .get_index_pk()
            .get(&token)
            .map(|r| r.handle)
    }
    fn set_icon(&mut self, token: Tid, handle: Option<Handle>) {
        let table = table!(self, IconTable);
        match handle {
            Some(handle) => table.put(&IconRow { token, handle }).unwrap(),
            None => table.erase(&token),
        }
    }
    fn words(&self, token: Tid) -> Option<Words> {
        table!(self, WordsTable)
            .get_index_pk()
            .get(&token)
            .map(|r| Words {
                display_name: r.display_name,
                description: r.description,
                rim: r.rim,
            })
    }
    fn set_words(&mut self, token: Tid, words: Option<&Words>) {
        let table = table!(self, WordsTable);
        match words {
            Some(words) => table
                .put(&WordsRow {
                    token,
                    display_name: words.display_name.clone(),
                    description: words.description.clone(),
                    rim: words.rim.clone(),
                })
                .unwrap(),
            None => table.erase(&token),
        }
    }
    fn mark(&self, issuer: Account) -> Option<Handle> {
        table!(self, MarkTable)
            .get_index_pk()
            .get(&acct(issuer))
            .map(|r| r.handle)
    }
    fn set_mark(&mut self, issuer: Account, handle: Option<Handle>) {
        let table = table!(self, MarkTable);
        match handle {
            Some(handle) => table
                .put(&MarkRow {
                    issuer: acct(issuer),
                    handle,
                })
                .unwrap(),
            None => table.erase(&acct(issuer)),
        }
    }
    fn kind_name(&self, trustee: Account, kind: u8) -> Option<String> {
        table!(self, KindNameTable)
            .get_index_pk()
            .get(&(acct(trustee), kind))
            .map(|r| r.name)
    }
    fn set_kind_name(&mut self, trustee: Account, kind: u8, name: Option<&str>) {
        let table = table!(self, KindNameTable);
        match name {
            Some(name) => table
                .put(&KindNameRow {
                    trustee: acct(trustee),
                    kind,
                    name: name.into(),
                })
                .unwrap(),
            None => table.erase(&(acct(trustee), kind)),
        }
    }
    fn halves(&self, token: Tid) -> Option<(Tid, Tid)> {
        table!(self, HalvesTable)
            .get_index_pk()
            .get(&token)
            .map(|r| (r.a, r.b))
    }
    fn set_halves(&mut self, token: Tid, halves: Option<(Tid, Tid)>) {
        let table = table!(self, HalvesTable);
        match halves {
            Some((a, b)) => table.put(&HalvesRow { token, a, b }).unwrap(),
            None => table.erase(&token),
        }
    }
    fn name(&self, token: Tid) -> Option<TokenName> {
        let row = table!(self, NameTable).get_index_pk().get(&token)?;
        TokenName::from_number(row.name.value)
    }
    fn named(&self, issuer: Account, name: &TokenName) -> Option<Tid> {
        table!(self, NameTable)
            .get_index_by_name()
            .get(&(acct(issuer), stored(name)))
            .map(|r| r.token)
    }
    fn set_name(&mut self, token: Tid, issuer: Account, name: &TokenName) {
        table!(self, NameTable)
            .put(&NameRow {
                token,
                issuer: acct(issuer),
                name: stored(name),
            })
            .unwrap()
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        // One get, by the whole key.
        table!(self, AddressTable)
            .get_index_pk()
            .get(&(
                acct(addr.beneficiary),
                token,
                acct(addr.trustee),
                addr.kind,
                addr.tag,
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
        let tag = addr.tag;
        let (beneficiary, trustee) = (acct(addr.beneficiary), acct(addr.trustee));
        let table = table!(self, AddressTable);
        match row {
            Some(r) => table
                .put(&AddressRow {
                    beneficiary,
                    trustee,
                    kind: addr.kind,
                    token,
                    tag,
                    amount: r.amount,
                    terms: r.terms,
                    orders: r.orders,
                })
                .unwrap(),
            None => table.erase(&(beneficiary, token, trustee, addr.kind, tag)),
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
                tag,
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
    fn file_size(&self, handle: &Handle) -> Option<u64> {
        // THE CALL TO THE CONTENT STORE (the Files app's query service,
        // `ipfs+1`): the size is in a row every node has, so it is
        // answered inside a transaction.
        psibase::services::r_ipfs::Wrapper::call().fileSize(*handle)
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
    fn sequence(&mut self) -> Seq {
        // ONE NUMBER OF THE CHAIN'S SEQUENCE: (the block's seconds << 32)
        // | its place in the block. No row is read for it, and none for
        // the time: the number's high half is the block's time.
        psibase::get_sequence()
    }
    fn log(&mut self, seq: Seq, entry: &Entry, for_issuer: bool) {
        crate::history::record(seq, entry, for_issuer)
    }
    fn clean_log(&mut self, now: u32, n: u32) -> u32 {
        crate::history::clean(now, n)
    }
    fn pair_head(&self, a: Account, b: Account) -> Option<Seq> {
        crate::history::pair_head(a, b)
    }
    fn set_pair_head(&mut self, a: Account, b: Account, head: Option<Seq>) {
        crate::history::set_pair_head(a, b, head)
    }
    fn close_day(&mut self, token: Tid, day: u16, totals: &DayTotals, now: u32) {
        let table = table!(self, DayTable);
        table
            .put(&DayRow {
                token,
                day,
                transfers: totals.transfers,
                volume: totals.volume,
                moves: totals.moves,
                moved: totals.moved,
                holders: totals.holders,
                issued: totals.issued,
                retired: totals.retired,
            })
            .unwrap();
        // Up to two of the token's days that are older than the log's
        // window go with each day that closes: one bounded range.
        let kept_from = tokens_core::stats::day_of(now.saturating_sub(LOG_RETENTION_SECONDS));
        let old: Vec<u16> = table
            .get_index_pk()
            .range((token, 0u16)..(token, kept_from))
            .take(tokens_core::stats::PRUNE_DAYS_PER_CLOSE as usize)
            .map(|row| row.day)
            .collect();
        for day in old {
            table.erase(&(token, day));
        }
    }
    fn remove_days(&mut self, token: Tid) {
        // (A token has at most about 548 day rows: one call removes up
        // to 1,024.)
        let table = table!(self, DayTable);
        let old: Vec<u16> = table
            .get_index_pk()
            .range((token, 0u16)..=(token, u16::MAX))
            .map(|row| row.day)
            .collect();
        for day in old {
            table.erase(&(token, day));
        }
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
                psibase::services::tokens::TransferFlags(flags),
                psibase::services::tokens::Terms(terms),
            ),
            Ask::Accept { account } => to.onAccept(token, acct(account)),
            Ask::SetOrder {
                sender,
                addr,
                on,
                terms,
            } => to.onSetOrder(
                token,
                acct(sender),
                Address::of(&addr).into(),
                on,
                terms.map(psibase::services::tokens::Terms),
            ),
            Ask::SetOffer {
                sender,
                kind,
                terms,
            } => to.onSetOffer(
                token,
                acct(sender),
                psibase::services::tokens::Kind(kind),
                terms.map(psibase::services::tokens::Terms),
            ),
            Ask::Read { asker, addr } => {
                return Ok(
                    match to.onRead(token, acct(asker), Address::of(&addr).into()) {
                        // (The row as the issuer's books have it.)
                        Some(e) => Reply::Answered(e.exists.then_some(Row {
                            amount: e.amount.value,
                            terms: e.terms.0,
                            orders: e.orders.0,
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
    fn emit(&mut self, audience: Audience, event: Event) {
        // Streamed to the connections that may read it, as a UI event:
        // the node keeps nothing of it. (What is kept of a movement is
        // its entry in the history log: `crate::history`.)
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
            from_tag: crate::Tag(from.tag),
            to_tag: crate::Tag(to.tag),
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
                |(token, trustee, kind, tag)| (b, token, acct(trustee), kind, tag),
                (b, 0, LOWEST, 0, 0),
                (b, u32::MAX, HIGHEST, u8::MAX, u64::MAX),
            ))
            .map(|r| {
                let key = (r.token, r.trustee.value, r.kind, r.tag);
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
                |(token, beneficiary, kind, tag)| (t, token, acct(beneficiary), kind, tag),
                (t, 0, LOWEST, 0, 0),
                (t, u32::MAX, HIGHEST, u8::MAX, u64::MAX),
            ))
            .filter_map(|r| {
                let addr = Addr::tagged(account, r.beneficiary.value, r.kind, r.tag);
                self.row(r.token, &addr)
                    .map(|row| ((r.token, r.beneficiary.value, r.kind, r.tag), row))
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
