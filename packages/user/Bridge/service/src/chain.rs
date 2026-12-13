//! `bridge_core::Chain` on the chain: the bridge's tables, `relay`, the
//! accounts service, and the token service asked as the bridge.
//!
//! The bridge's account is named (`crate::SERVICE`) and its rows are read
//! by that name, so that the bridge's query service (`bridge+1`) can run
//! the rules' READS (`bridge_core::judge`) over this same binding.

use crate::tables::*;
use bridge_core::{
    Account, Addr, Amount, Chain, ChainId, ChannelId, Event, Heard, Look, Received, Result, Tally,
    Tid, TokenInfo, Totals, Wrapped,
};
use psibase::services::token_types::Precision;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AccountNumber, ServiceWrapper, Table};
use relay::core::{CheckpointClaim, EventsClaim};
use relay::Record;

/// The chain, and THE RECORD THE RUNNING ACTION WAS CALLED WITH, with
/// its claims: what `relay.accept` is asked about, once. No other action
/// has one.
#[derive(Default)]
pub struct OnChain {
    offered: Option<(Option<CheckpointClaim>, EventsClaim, Record)>,
}

impl OnChain {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with(checkpoint: Option<CheckpointClaim>, events: EventsClaim, record: Record) -> Self {
        Self {
            offered: Some((checkpoint, events, record)),
        }
    }
}

fn n(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

pub fn address(a: &Addr) -> Address {
    Address {
        trustee: n(a.trustee),
        beneficiary: n(a.beneficiary),
        kind: a.kind,
        tag: if a.tag == 0 {
            String::new()
        } else {
            format!("{:032x}", a.tag)
        },
    }
}

fn memo(text: &str) -> psibase::Memo {
    psibase::Memo::new(text.to_string()).unwrap()
}

impl Chain for OnChain {
    fn bridge(&self) -> Account {
        crate::SERVICE.value
    }
    fn relay(&self) -> Account {
        relay::SERVICE.value
    }
    fn hash(&self, bytes: &[u8]) -> [u8; 32] {
        psibase::sha256(bytes)
    }
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid> {
        WrappedTable::with_service(crate::SERVICE)
            .get_index_by_home()
            .get(&(*home_chain, home_token))
            .map(|row| row.token)
    }
    fn home(&self, local: Tid) -> Option<Wrapped> {
        WrappedTable::with_service(crate::SERVICE)
            .get_index_pk()
            .get(&local)
            .map(|row| Wrapped {
                home_chain: row.homeChain,
                home_token: row.homeToken,
                local,
            })
    }
    fn put_wrapped(&mut self, w: &Wrapped) {
        WrappedTable::read_write()
            .put(&WrappedRow {
                token: w.local,
                homeChain: w.home_chain,
                homeToken: w.home_token,
            })
            .unwrap();
    }
    fn heard(&self, local: Tid) -> Option<Heard> {
        HeardTable::with_service(crate::SERVICE)
            .get_index_pk()
            .get(&local)
            .map(|row| Heard {
                name: bridge_core::payload::name_bytes(&row.homeName),
                issuer: row.homeIssuer.value,
            })
    }
    fn put_heard(&mut self, local: Tid, heard: &Heard) {
        HeardTable::read_write()
            .put(&HeardRow {
                token: local,
                homeName: bridge_core::payload::name_text(&heard.name).unwrap_or_default(),
                homeIssuer: n(heard.issuer),
            })
            .unwrap();
    }
    fn group_of(&self, chain: &ChainId) -> Option<String> {
        GroupTable::with_service(crate::SERVICE)
            .get_index_pk()
            .get(chain)
            .map(|row| row.group)
    }
    fn chain_of_group(&self, group: &str) -> Option<ChainId> {
        GroupTable::with_service(crate::SERVICE)
            .get_index_by_group()
            .get(&group.to_string())
            .map(|row| row.chain)
    }
    fn put_group(&mut self, chain: &ChainId, group: &str) {
        GroupTable::read_write()
            .put(&GroupRow {
                chain: *chain,
                group: group.to_string(),
            })
            .unwrap();
    }
    fn vault_chain(&self, tag: u128) -> Option<ChainId> {
        VaultTable::with_service(crate::SERVICE)
            .get_index_pk()
            .get(&((tag >> 64) as u64, tag as u64))
            .map(|row| row.chain)
    }
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId) {
        VaultTable::read_write()
            .put(&VaultRow {
                tagHi: (tag >> 64) as u64,
                tagLo: tag as u64,
                chain: *chain,
            })
            .unwrap();
    }
    fn totals(&self, chain: &ChainId, token: Tid) -> Totals {
        TotalsTable::with_service(crate::SERVICE)
            .get_index_pk()
            .get(&(*chain, token))
            .map(|row| totals_of(&row))
            .unwrap_or_default()
    }
    fn put_totals(&mut self, chain: &ChainId, token: Tid, totals: &Totals) {
        let (sent, received, returned, sent_day, received_day) = (
            hi_lo(totals.sent.units),
            hi_lo(totals.received.units),
            hi_lo(totals.returned.units),
            hi_lo(totals.sent_that_day.units),
            hi_lo(totals.received_that_day.units),
        );
        TotalsTable::read_write()
            .put(&TotalsRow {
                chain: *chain,
                token,
                sent: totals.sent.transfers,
                sentHi: sent.0,
                sentLo: sent.1,
                received: totals.received.transfers,
                receivedHi: received.0,
                receivedLo: received.1,
                returned: totals.returned.transfers,
                returnedHi: returned.0,
                returnedLo: returned.1,
                day: totals.day,
                sentDay: totals.sent_that_day.transfers,
                sentDayHi: sent_day.0,
                sentDayLo: sent_day.1,
                receivedDay: totals.received_that_day.transfers,
                receivedDayHi: received_day.0,
                receivedDayLo: received_day.1,
            })
            .unwrap();
    }
    fn day(&mut self) -> u32 {
        // This chain's block time, as relay reads it: the one clock.
        let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
        let seconds = psibase::kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key())
            .unwrap()
            .unwrap()
            .current
            .time
            .floor::<psio::time::Seconds>()
            .ticks();
        (seconds / 86_400).max(0) as u32
    }
    fn voided(&self, channel: &ChannelId, seq: u64) -> Option<bridge_core::VoidedRow> {
        VoidedTable::with_service(crate::SERVICE)
            .get_index_pk()
            .get(&(*channel, seq))
            .map(|row| bridge_core::VoidedRow {
                chain: row.chain,
                hash: row.bodyHash,
                paid: row.paid,
            })
    }
    fn put_voided(&mut self, channel: &ChannelId, seq: u64, row: &bridge_core::VoidedRow) {
        VoidedTable::read_write()
            .put(&VoidedRow {
                channel: *channel,
                seq,
                chain: row.chain,
                bodyHash: row.hash,
                paid: row.paid,
            })
            .unwrap();
    }
    fn emit(&mut self, event: Event) {
        let history = crate::Wrapper::emit().history();
        match event {
            Event::Sent {
                seq,
                to_chain,
                token,
                amount,
                sender,
                receiver,
                locked,
                body,
            } => {
                history.sent(
                    seq,
                    to_chain,
                    token,
                    amount,
                    n(sender),
                    n(receiver),
                    locked,
                    body,
                );
            }
            Event::Arrived {
                from_chain,
                token,
                amount,
                receiver,
                minted,
            } => {
                history.arrived(from_chain, token, amount, n(receiver), minted);
            }
            Event::WrappedCreated { wrapped } => {
                history.wrappedCreated(wrapped.home_chain, wrapped.home_token, wrapped.local);
            }
            Event::Voided {
                channel,
                seq,
                to_chain,
            } => {
                history.voided(channel, seq, to_chain);
            }
            Event::Refunded {
                channel,
                seq,
                to_chain,
                token,
                amount,
                sender,
            } => {
                history.refunded(channel, seq, to_chain, token, amount, n(sender));
            }
        }
    }

    // `relay`.
    fn chain_id(&mut self) -> ChainId {
        relay::Wrapper::call().chainId()
    }
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId> {
        relay::Wrapper::call().endorsed(*chain)
    }
    fn listen(&mut self, chain: &ChainId, channel: &ChannelId) -> Result<()> {
        relay::Wrapper::call().listen(*chain, *channel);
        Ok(())
    }
    fn relay_accept(&mut self, channel: &ChannelId) -> Option<Received> {
        // (Relay requires that its caller, the bridge, is the service the
        // record is for; and refuses, failing the transaction, what is
        // not proven on `channel` or has expired.)
        let (checkpoint, events, record) = self
            .offered
            .take()
            .expect("only `receive` accepts, and once");
        relay::Wrapper::call()
            .accept(*channel, checkpoint, events, record)
            .map(|r| Received {
                from_chain: r.fromChain,
                from_service: r.fromService.value,
                body_hash: r.bodyHash,
            })
    }
    fn relay_send(&mut self, to_chain: &ChainId, body_hash: &[u8; 32], days: u16) -> Result<u64> {
        Ok(relay::Wrapper::call().send(*to_chain, crate::SERVICE, *body_hash, days))
    }
    fn network_name(&mut self, channel: &ChannelId) -> String {
        relay::Wrapper::call()
            .channel(*channel)
            .map(|row| row.name)
            .unwrap_or_default()
    }

    fn account_exists(&mut self, account: Account) -> bool {
        psibase::services::accounts::Wrapper::call().exists(n(account))
    }

    // The token service, as the bridge. A refusal there aborts the
    // transaction with the token service's own message.
    fn token(&mut self, token: Tid) -> Option<TokenInfo> {
        Tokens::call().getToken(token).map(|t| TokenInfo {
            issuer: t.issuer.value,
            precision: t.precision,
            flags: t.flags,
            max_issued: t.max_issued,
            issued: t.issued,
            cancelled: t.cancelled != 0,
        })
    }
    fn home_name(&mut self, token: Tid) -> Option<String> {
        home_name(token)
    }
    // THE TOKEN LEDGER'S ISSUER NAMES: a wrapped token is called
    // `bridge.<group>.<name>` there, given once and for good.
    fn is_named(&mut self, token: Tid) -> bool {
        Tokens::call().getName(token).is_some()
    }
    fn name_taken(&mut self, group: &str, name: &str) -> bool {
        Tokens::call()
            .getNamed(psibase::get_service(), group.to_string(), name.to_string())
            .is_some()
    }
    fn set_name(&mut self, token: Tid, group: &str, name: &str) -> Result<()> {
        Tokens::call().setName(token, group.to_string(), name.to_string());
        Ok(())
    }
    fn accept(&mut self, token: Tid) -> Result<()> {
        Tokens::call().accept(token);
        Ok(())
    }
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()> {
        Tokens::call().setOffer(token, kind, Some(terms));
        Ok(())
    }
    fn create(&mut self, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid> {
        // (The rules have checked the precision.)
        Ok(Tokens::call().createWith(
            Precision::new(precision).unwrap(),
            max_issued.into(),
            flags,
            0,
        ))
    }
    fn mint(&mut self, token: Tid, amount: Amount, text: &str) -> Result<()> {
        Tokens::call().mint(token, amount.into(), memo(text));
        Ok(())
    }
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look> {
        let row = Tokens::call().getEscrow(token, address(addr));
        Ok(Look {
            amount: row.amount.value,
            frozen: row.orders & psibase::services::tokens::FROZEN != 0,
        })
    }
    fn transfer(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        text: &str,
        terms: u8,
    ) -> Result<()> {
        Tokens::call().transfer(
            token,
            address(from),
            address(to),
            amount.into(),
            memo(text),
            vec![],
            0,
            terms,
        );
        Ok(())
    }
}

/// WHAT A TOKEN OF THIS CHAIN IS CALLED HERE, for a `Lock` of it: its
/// registered symbol in capitals where that is a name the token ledger
/// takes (1 to 6 of `A`-`Z`, `0`-`9`, first a letter); else its issuer's
/// own name for it in the ledger (`getName`). None: it has neither.
pub fn home_name(token: Tid) -> Option<String> {
    let record = Tokens::call().getToken(token)?;
    let symbol = (record.symbol.value != 0)
        .then(|| record.symbol.to_string().to_uppercase())
        .filter(|symbol| bridge_core::payload::is_name(symbol));
    symbol.or_else(|| {
        Tokens::call()
            .getName(token)
            .map(|named| named.name)
            .filter(|name| bridge_core::payload::is_name(name))
    })
}

fn hi_lo(units: u128) -> (u64, u64) {
    ((units >> 64) as u64, units as u64)
}

/// A totals row, as the rules count it.
pub fn totals_of(row: &TotalsRow) -> Totals {
    let tally = |transfers: u64, hi: u64, lo: u64| Tally {
        transfers,
        units: ((hi as u128) << 64) | lo as u128,
    };
    Totals {
        sent: tally(row.sent, row.sentHi, row.sentLo),
        received: tally(row.received, row.receivedHi, row.receivedLo),
        returned: tally(row.returned, row.returnedHi, row.returnedLo),
        day: row.day,
        sent_that_day: tally(row.sentDay, row.sentDayHi, row.sentDayLo),
        received_that_day: tally(row.receivedDay, row.receivedDayHi, row.receivedDayLo),
    }
}
