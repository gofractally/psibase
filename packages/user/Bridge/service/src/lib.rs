//! The bridge service (gofractally/psibase#2449; the design book's
//! `services/bridge.md`). The rules are in `bridge-core`; this is their
//! binding to the chain: its tables, the calls to the token service, to
//! `relay` and to the accounts service, and the events.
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

    /// A MESSAGE THE BRIDGE TOOK FROM RELAY'S INBOX AND COULD NOT APPLY
    /// YET: its bytes as delivered, and why (`bridge_core::reason`, from
    /// `HELD_FIRST` up). `apply` tries it again. By channel, then number:
    /// a channel's held rows are listed together.
    #[table(name = "HeldTable", index = 3)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct HeldRow {
        pub channel: Checksum256,
        pub seq: u64,
        pub reason: u8,
        pub payload: Vec<u8>,
    }
    impl HeldRow {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.channel, self.seq)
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
    /// that chain; a wrapped token is taken back (into the bridge's pool,
    /// not burned), and goes only to its home
    /// chain. Answers the number of the message, which anyone can carry
    /// to the other chain. `days`: how long this chain keeps its proof.
    ///
    /// The sender's two steps, a transfer into its deposit and this, go
    /// in one transaction.
    #[action]
    fn send(token: u32, amount: Quantity, toChain: ChainId, receiver: AccountNumber, days: u16) -> u64 {
        done(bridge_core::send(&mut OnChain, get_sender().value, token, amount.value, &toChain, receiver.value, days))
    }

    /// RECEIVES message `seq` that waits for the bridge in relay's inbox
    /// on `channel`. ANYONE may call, any number of times: what it does
    /// depends only on what relay hands over. Answers what became of it
    /// (`bridge_core::Outcome`): 0 nothing was taken (no such message
    /// waits, or no channel of that chain is endorsed yet); 1 applied,
    /// into the receiver's deposit; 2 held (`apply` tries again); 3
    /// dropped; 4 sent back to the account that sent it.
    ///
    /// IT DOES NOT FAIL for a message it takes: one left in relay's inbox
    /// would in time hold back every other.
    #[action]
    fn receive(channel: ChannelId, seq: u64) -> u8 {
        done(bridge_core::receive(&mut OnChain, &channel, seq)) as u8
    }

    /// TRIES A HELD MESSAGE AGAIN, by the same rules. ANYONE may call.
    /// Answers as `receive`: 0 no such message is held; 1, 3, 4 it is no
    /// longer held; 2 it still is.
    #[action]
    fn apply(channel: ChannelId, seq: u64) -> u8 {
        done(bridge_core::apply(&mut OnChain, &channel, seq)) as u8
    }

    /// A message left for `toChain`: `locked` says whether a token of
    /// this chain was locked or a wrapped one taken back. `token` is the
    /// local token.
    #[event(history)]
    pub fn sent(seq: u64, toChain: ChainId, token: u32, amount: u64, sender: AccountNumber, receiver: AccountNumber, locked: bool) {}

    /// A message from `fromChain` arrived: `minted` says whether a
    /// wrapped token was given out or a token of this chain released.
    #[event(history)]
    pub fn arrived(fromChain: ChainId, token: u32, amount: u64, receiver: AccountNumber, minted: bool) {}

    /// The first arrival of a token of another chain made its wrapped token.
    #[event(history)]
    pub fn wrappedCreated(homeChain: ChainId, homeToken: u32, token: u32) {}

    /// Message `seq` of `channel` was taken and is held, or is held for
    /// another reason now (`bridge_core::reason`).
    #[event(history)]
    pub fn held(channel: ChannelId, seq: u64, reason: u8) {}

    /// Message `seq` of `channel` was taken and dropped: it could never be valid.
    #[event(history)]
    pub fn dropped(channel: ChannelId, seq: u64, reason: u8) {}

    /// Message `seq` of `channel` named a receiver that is not an account
    /// here: its amount is on its way back to `receiver` on `toChain`, as
    /// this chain's message `answer` to that chain.
    #[event(history)]
    pub fn sentBack(channel: ChannelId, seq: u64, toChain: ChainId, answer: u64, amount: u64, receiver: AccountNumber) {}
}
