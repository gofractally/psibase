//! The ledger the rules run against, as this service's tables and its
//! calls to `accounts`, `nft`, `sites` and `transact`.

use crate::tables::tables::*;
use psibase::services::accounts::Wrapper as Accounts;
use psibase::services::nft::Wrapper as Nfts;
use psibase::services::sites::Wrapper as Sites;
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, ServiceWrapper, Table};
use tokens2_core::events::{self, Audience, Event, Kind};
use tokens2_core::ledger::{
    Addr, Config, IconType, Inline, Ledger, LedgerRead, Offer, Record, Row, Token,
};
use tokens2_core::{kind, Account, Hash, Nid, State, Tid};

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

fn escrow_addr(row: &EscrowRow) -> Addr {
    Addr {
        trustee: row.trustee.value,
        beneficiary: row.beneficiary.value,
        kind: row.kind,
        tag: whole(row.tag_hi, row.tag_lo),
    }
}

fn pending_addr(row: &PendingRow) -> Addr {
    Addr {
        trustee: row.trustee.value,
        beneficiary: row.beneficiary.value,
        kind: kind::PENDING,
        tag: whole(row.tag_hi, row.tag_lo),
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
}

impl Ledger for Chain {
    fn symbol_service(&self) -> Account {
        SYMBOL_SERVICE.value
    }
    fn config(&self) -> Config {
        let row = table!(self, SettingsTable).get_index_pk().get(&()).unwrap_or_default();
        Config { last_token: row.last_token, sys_token: row.sys_token }
    }
    fn set_config(&mut self, config: &Config) {
        let row = SettingsRow { last_token: config.last_token, sys_token: config.sys_token };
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
                .get(&(acct(addr.beneficiary), acct(addr.trustee), token, hi, lo))
                .map(|r| Row { amount: r.amount, settings: 0, memo: r.memo, data: r.data })
        } else {
            table!(self, EscrowTable)
                .get_index_pk()
                .get(&(acct(addr.beneficiary), acct(addr.trustee), addr.kind, token, hi, lo))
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
                None => table.erase(&(beneficiary, trustee, token, tag_hi, tag_lo)),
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
                None => table.erase(&(beneficiary, trustee, addr.kind, token, tag_hi, tag_lo)),
            }
        }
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
        psio::pjson::validate(data).is_ok()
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

impl LedgerRead for Chain {
    fn records_of(&self, account: Account) -> Vec<(Tid, Record)> {
        let a = acct(account);
        table!(self, RecordTable)
            .get_index_pk()
            .range((a, 0)..=(a, u32::MAX))
            .map(|r| (r.token, record_of(r)))
            .collect()
    }
    fn rows_for(&self, beneficiary: Account) -> Vec<(Tid, Addr, Row)> {
        let b = acct(beneficiary);
        let (lo, hi) = (AccountNumber::new(0), AccountNumber::new(u64::MAX));
        let mut rows: Vec<(Tid, Addr, Row)> = table!(self, EscrowTable)
            .get_index_pk()
            .range((b, lo, 0, 0, 0, 0)..=(b, hi, u8::MAX, u32::MAX, u64::MAX, u64::MAX))
            .map(|r| {
                let addr = escrow_addr(&r);
                (r.token, addr, Row { amount: r.amount, settings: r.settings, memo: r.memo, data: r.data })
            })
            .collect();
        rows.extend(
            table!(self, PendingTable)
                .get_index_pk()
                .range((b, lo, 0, 0, 0)..=(b, hi, u32::MAX, u64::MAX, u64::MAX))
                .map(|r| {
                    let addr = pending_addr(&r);
                    (r.token, addr, Row { amount: r.amount, settings: 0, memo: r.memo, data: r.data })
                }),
        );
        rows
    }
    fn pending_from(&self, trustee: Account) -> Vec<(Tid, Addr, Row)> {
        let t = acct(trustee);
        let (lo, hi) = (AccountNumber::new(0), AccountNumber::new(u64::MAX));
        table!(self, PendingTable)
            .get_index_by_trustee()
            .range((t, lo, 0, 0, 0)..=(t, hi, u32::MAX, u64::MAX, u64::MAX))
            .filter(|r| r.beneficiary != t)
            .map(|r| {
                let addr = pending_addr(&r);
                (r.token, addr, Row { amount: r.amount, settings: 0, memo: r.memo, data: r.data })
            })
            .collect()
    }
}
