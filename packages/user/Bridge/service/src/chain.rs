//! `bridge_core::Chain` on the chain: the bridge's table, `relay`, and
//! the token service asked as the bridge.

use crate::tables::*;
use bridge_core::{Account, Addr, Amount, Chain, ChainId, ChannelId, Event, Result, Tid, TokenInfo, Wrapped};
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
        psibase::get_service().value
    }
    fn relay(&self) -> Account {
        relay::SERVICE.value
    }
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid> {
        WrappedTable::read().get_index_by_home().get(&(*home_chain, home_token)).map(|row| row.token)
    }
    fn home(&self, local: Tid) -> Option<Wrapped> {
        WrappedTable::read().get_index_pk().get(&local).map(|row| Wrapped { home_chain: row.homeChain, home_token: row.homeToken, local })
    }
    fn put_wrapped(&mut self, w: &Wrapped) {
        WrappedTable::read_write().put(&WrappedRow { token: w.local, homeChain: w.home_chain, homeToken: w.home_token }).unwrap();
    }
    fn vault_chain(&self, tag: u128) -> Option<ChainId> {
        VaultTable::read().get_index_pk().get(&((tag >> 64) as u64, tag as u64)).map(|row| row.chain)
    }
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId) {
        VaultTable::read_write().put(&VaultRow { tagHi: (tag >> 64) as u64, tagLo: tag as u64, chain: *chain }).unwrap();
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
        }
    }

    // `relay`. It allows these calls while it delivers.
    fn chain_id(&mut self) -> ChainId {
        relay::Wrapper::call().chainId()
    }
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId> {
        relay::Wrapper::call().endorsed(*chain)
    }
    fn relay_send(&mut self, to_chain: &ChainId, payload: &[u8], days: u16) -> Result<u64> {
        // (relay is given the hash of a body now, never the body: this line only
        // keeps the package compiling until the bridge's own rebuild replaces it.)
        Ok(relay::Wrapper::call().send(*to_chain, psibase::get_service(), psibase::sha256(payload), days))
    }

    // The token service, as the bridge. A refusal there aborts the
    // transaction with the token service's own message.
    fn token(&mut self, token: Tid) -> Option<TokenInfo> {
        Tokens::call().getToken(token).map(|t| TokenInfo { precision: t.precision, flags: t.flags, max_issued: t.max_issued, cancelled: t.cancelled != 0 })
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
    fn burn(&mut self, token: Tid, amount: Amount, text: &str) -> Result<()> {
        Tokens::call().burn(token, amount.into(), memo(text));
        Ok(())
    }
    fn held(&mut self, token: Tid, addr: &Addr) -> Result<Amount> {
        Ok(Tokens::call().getEscrow(token, address(addr)).amount.value)
    }
    fn transfer(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, text: &str, terms: u8) -> Result<()> {
        Tokens::call().transfer(token, address(from), address(to), amount.into(), memo(text), vec![], 0, terms);
        Ok(())
    }
}
