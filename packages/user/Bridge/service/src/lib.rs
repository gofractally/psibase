//! The bridge service (gofractally/psibase#2449; the design book's
//! `services/bridge.md`). The rules are in `bridge-core`; this is their
//! binding to the chain: one table, the calls to the token service and to
//! `relay`, and the events.
#![allow(non_snake_case)]

pub mod chain;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;

pub use bridge_core as core;
pub use relay::{ChainId, ChannelId};

#[psibase::service_tables]
pub mod tables {
    use psibase::Checksum256;

    /// A WRAPPED TOKEN: the local token that stands for a token of
    /// another chain, in both directions. All the bridge stores: what is
    /// locked is the token service's row at the vault's address, and the
    /// wrapped supply is the wrapped token's own totals.
    #[table(name = "WrappedTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct WrappedRow {
        /// The local token.
        #[primary_key]
        pub token: u32,
        pub homeChain: Checksum256,
        pub homeToken: u32,
    }
    impl WrappedRow {
        #[secondary_key(1)]
        fn by_home(&self) -> (Checksum256, u32) {
            (self.homeChain, self.homeToken)
        }
    }

    /// A TOKEN OF THIS CHAIN OPENED TO DEPOSITS at the bridge (`open`).
    /// Written once for a token, never for a transfer. With the wrapped
    /// tokens it is every token the bridge can hold something of for an
    /// account, which is what the query of an account's deposits asks
    /// the token service about: the deposits themselves are the token
    /// service's rows, not the bridge's.
    #[table(name = "OpenedTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct OpenedRow {
        #[primary_key]
        pub token: u32,
    }

    /// THE CHAIN A VAULT IS FOR. A vault's tag in the token service is
    /// the first 16 bytes of a chain id (a tag is 16 bytes, a chain id
    /// 32, and a chain id can be ground). Written the first time a token
    /// is locked for a chain; a second chain with the same 16 bytes is
    /// refused. One row for each foreign chain.
    #[table(name = "VaultTable", index = 1)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct VaultRow {
        pub tagHi: u64,
        pub tagLo: u64,
        pub chain: Checksum256,
    }
    impl VaultRow {
        #[primary_key]
        fn pk(&self) -> (u64, u64) {
            (self.tagHi, self.tagLo)
        }
    }
}

#[psibase::service(name = "bridge", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use crate::{ChainId, ChannelId};
    use psibase::services::token_types::Quantity;
    use psibase::*;

    fn done<V>(result: bridge_core::Result<V>) -> V {
        match result {
            Ok(value) => value,
            Err(error) => abort_message(&error.message()),
        }
    }

    /// OPENS A TOKEN OF THIS CHAIN TO DEPOSITS. Anyone may call, once for
    /// a token, before the first deposit of it: `bridge` accepts the
    /// token and offers the deposit `bridge.<account>` (kind 16) to every
    /// account. Refused for a token that could not be sent: one its
    /// issuer can still take back or cancel. Nothing for a wrapped token,
    /// whose deposits opened when it was created; nothing the second time.
    #[action]
    fn open(token: u32) {
        done(bridge_core::open(&mut OnChain, token));
        use crate::tables::{OpenedRow, OpenedTable, WrappedTable};
        if WrappedTable::read().get_index_pk().get(&token).is_none() && OpenedTable::read().get_index_pk().get(&token).is_none() {
            OpenedTable::read_write().put(&OpenedRow { token }).unwrap();
        }
    }

    /// SENDS `amount` of `token` out of the sender's deposit to `receiver`
    /// on `toChain`. A token of this chain is locked in the vault for
    /// that chain; a wrapped token is burned, and goes only to its home
    /// chain. Answers the number of the message, which anyone can carry
    /// to the other chain. `days`: how long this chain keeps its proof.
    ///
    /// The sender's two steps, a transfer into its deposit and this, go
    /// in one transaction.
    #[action]
    fn send(token: u32, amount: Quantity, toChain: ChainId, receiver: AccountNumber, days: u16) -> u64 {
        done(bridge_core::send(&mut OnChain, get_sender().value, token, amount.value, &toChain, receiver.value, days))
    }

    /// A PROVEN MESSAGE from the `bridge` of another chain. Only `relay`
    /// may call, only on the channel this chain's producers endorsed for
    /// `fromChain`, and only where `fromService` is `bridge`. Mints the
    /// wrapped token, or releases the locked one, into the receiver's
    /// deposit. If it fails the delivery is undone and can be made again.
    #[action]
    fn onMessage(channel: ChannelId, fromChain: ChainId, fromService: AccountNumber, payload: Vec<u8>) {
        done(bridge_core::on_message(&mut OnChain, get_sender().value, &channel, &fromChain, fromService.value, &payload));
    }

    /// A message left for `toChain`: `locked` says whether a token of
    /// this chain was locked or a wrapped one burned. `token` is the
    /// local token.
    #[event(history)]
    pub fn sent(seq: u64, toChain: ChainId, token: u32, amount: u64, sender: AccountNumber, receiver: AccountNumber, locked: bool) {}

    /// A message from `fromChain` arrived: `minted` says whether a
    /// wrapped token was minted or a token of this chain released.
    #[event(history)]
    pub fn arrived(fromChain: ChainId, token: u32, amount: u64, receiver: AccountNumber, minted: bool) {}

    /// The first arrival of a token of another chain made its wrapped token.
    #[event(history)]
    pub fn wrappedCreated(homeChain: ChainId, homeToken: u32, token: u32) {}
}
