//! `bridge_core::Chain` on the chain: the bridge's tables, `relay`, the
//! accounts service, and the token service asked as the bridge.
//!
//! The bridge's account is named (`crate::SERVICE`) and its rows are read
//! by that name, so that the bridge's query service (`bridge+1`) can run
//! the rules' READS (`bridge_core::judge`) over this same binding.

use crate::tables::*;
use bridge_core::{Account, Addr, Amount, Chain, ChainId, ChannelId, Event, Held, Look, Received, Result, Tid, TokenInfo, Wrapped};
use psibase::services::token_types::Precision;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AccountNumber, ServiceWrapper, Table};

pub struct OnChain;

fn n(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

pub fn address(a: &Addr) -> Address {
    Address { trustee: n(a.trustee), beneficiary: n(a.beneficiary), kind: a.kind, tag: if a.tag == 0 { String::new() } else { format!("{:032x}", a.tag) } }
}

fn memo(text: &str) -> psibase::Memo {
    psibase::Memo::new(text.to_string()).unwrap()
}

impl Chain for OnChain {
    fn bridge(&self) -> Account {
        crate::SERVICE.value
    }
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid> {
        WrappedTable::with_service(crate::SERVICE).get_index_by_home().get(&(*home_chain, home_token)).map(|row| row.token)
    }
    fn home(&self, local: Tid) -> Option<Wrapped> {
        WrappedTable::with_service(crate::SERVICE).get_index_pk().get(&local).map(|row| Wrapped { home_chain: row.homeChain, home_token: row.homeToken, local })
    }
    fn put_wrapped(&mut self, w: &Wrapped) {
        WrappedTable::read_write().put(&WrappedRow { token: w.local, homeChain: w.home_chain, homeToken: w.home_token }).unwrap();
    }
    fn vault_chain(&self, tag: u128) -> Option<ChainId> {
        VaultTable::with_service(crate::SERVICE).get_index_pk().get(&((tag >> 64) as u64, tag as u64)).map(|row| row.chain)
    }
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId) {
        VaultTable::read_write().put(&VaultRow { tagHi: (tag >> 64) as u64, tagLo: tag as u64, chain: *chain }).unwrap();
    }
    fn held(&self, channel: &ChannelId, seq: u64) -> Option<Held> {
        HeldTable::with_service(crate::SERVICE).get_index_pk().get(&(*channel, seq)).map(|row| Held { payload: row.payload, reason: row.reason })
    }
    fn put_held(&mut self, channel: &ChannelId, seq: u64, held: &Held) {
        HeldTable::read_write().put(&HeldRow { channel: *channel, seq, reason: held.reason, payload: held.payload.clone() }).unwrap();
    }
    fn remove_held(&mut self, channel: &ChannelId, seq: u64) {
        HeldTable::read_write().erase(&(*channel, seq));
    }
    fn emit(&mut self, event: Event) {
        let history = crate::Wrapper::emit().history();
        match event {
            Event::Sent { seq, to_chain, token, amount, sender, receiver, locked } => {
                history.sent(seq, to_chain, token, amount, n(sender), n(receiver), locked);
            }
            Event::Arrived { from_chain, token, amount, receiver, minted } => {
                history.arrived(from_chain, token, amount, n(receiver), minted);
            }
            Event::WrappedCreated { wrapped } => {
                history.wrappedCreated(wrapped.home_chain, wrapped.home_token, wrapped.local);
            }
            Event::Held { channel, seq, reason } => {
                history.held(channel, seq, reason);
            }
            Event::Dropped { channel, seq, reason } => {
                history.dropped(channel, seq, reason);
            }
            Event::SentBack { channel, seq, to_chain, answer, amount, receiver } => {
                history.sentBack(channel, seq, to_chain, answer, amount, n(receiver));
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
    fn channel_chain(&mut self, channel: &ChannelId) -> Option<ChainId> {
        relay::Wrapper::call().channel(*channel).map(|row| row.chain)
    }
    fn take(&mut self, channel: &ChannelId, seq: u64) -> Option<Received> {
        // (Relay looks the message up under the caller: the bridge.)
        relay::Wrapper::call().take(*channel, seq).map(|m| Received { from_chain: m.fromChain, from_service: m.fromService.value, payload: m.payload })
    }
    fn relay_send(&mut self, to_chain: &ChainId, payload: &[u8], days: u16) -> Result<u64> {
        Ok(relay::Wrapper::call().send(*to_chain, crate::SERVICE, payload.to_vec(), days))
    }

    fn account_exists(&mut self, account: Account) -> bool {
        psibase::services::accounts::Wrapper::call().exists(n(account))
    }

    // The token service, as the bridge. A refusal there aborts the
    // transaction with the token service's own message.
    fn token(&mut self, token: Tid) -> Option<TokenInfo> {
        Tokens::call().getToken(token).map(|t| TokenInfo { precision: t.precision, flags: t.flags, max_issued: t.max_issued, issued: t.issued, cancelled: t.cancelled != 0 })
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
        Ok(Tokens::call().createWith(Precision::new(precision).unwrap(), max_issued.into(), flags, 0))
    }
    fn mint(&mut self, token: Tid, amount: Amount, text: &str) -> Result<()> {
        Tokens::call().mint(token, amount.into(), memo(text));
        Ok(())
    }
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look> {
        let row = Tokens::call().getEscrow(token, address(addr));
        Ok(Look { amount: row.amount.value, frozen: row.orders & psibase::services::tokens::FROZEN != 0 })
    }
    fn transfer(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, text: &str, terms: u8) -> Result<()> {
        Tokens::call().transfer(token, address(from), address(to), amount.into(), memo(text), vec![], 0, terms);
        Ok(())
    }
}
