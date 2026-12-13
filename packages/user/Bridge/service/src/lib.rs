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
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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

    /// WHAT A WRAPPED TOKEN'S HOME CHAIN SAYS OF IT, as the last `Lock`
    /// of it carried: its name there (empty: none) and its issuer there.
    /// The home bridge reads both itself; no sender says them.
    #[table(name = "HeardTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct HeardRow {
        /// The local (wrapped) token.
        #[primary_key]
        pub token: u32,
        pub homeName: String,
        pub homeIssuer: psibase::AccountNumber,
    }

    /// THE GROUP OF A NETWORK'S TOKENS HERE: the middle part of their
    /// names in the token ledger ("open" in bridge.open.PSI). Given once
    /// to a chain, from the name it has proven here; no two chains have
    /// one group.
    #[table(name = "GroupTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct GroupRow {
        #[primary_key]
        pub chain: Checksum256,
        pub group: String,
    }
    impl GroupRow {
        #[secondary_key(1)]
        fn by_group(&self) -> String {
            self.group.clone()
        }
    }

    /// A TOKEN OF THIS CHAIN OPENED TO DEPOSITS at the bridge (`open`).
    /// Written once for a token, never for a transfer. With the wrapped
    /// tokens it is every token the bridge can hold something of for an
    /// account, which is what the query of an account's deposits asks
    /// the token service about: the deposits themselves are the token
    /// service's rows, not the bridge's.
    #[table(name = "OpenedTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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

    /// A TRANSFER OF THIS CHAIN THAT WAS VOIDED where it was for: written
    /// when the notice of it is received, by the channel the notice was
    /// accepted on and the transfer's number. `refund` pays its sender
    /// once and marks it. Kept: relay can send a notice again at any
    /// time, and a second must find the first.
    #[table(name = "VoidedTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct VoidedRow {
        pub channel: Checksum256,
        pub seq: u64,
        /// The chain that voided it: the one the transfer was for.
        pub chain: Checksum256,
        /// The voided transfer's body hash, as the notice names it.
        pub bodyHash: Checksum256,
        /// Its sender has been given it back.
        pub paid: bool,
    }
    impl VoidedRow {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.channel, self.seq)
        }
    }

    /// WHAT HAS CROSSED BETWEEN THIS CHAIN AND ONE OTHER, OF ONE TOKEN
    /// (`bridge_core::Totals`): how many transfers and how much, each way,
    /// since the first and on the day of the last. ONE ROW for a (chain,
    /// token), written in place by every crossing; no row and no event is
    /// added for a transfer. For display only: no rule reads it. An amount
    /// is 128 bits, as two halves.
    #[table(name = "TotalsTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct TotalsRow {
        pub chain: Checksum256,
        /// The token's number here.
        pub token: u32,
        pub sent: u64,
        pub sentHi: u64,
        pub sentLo: u64,
        pub received: u64,
        pub receivedHi: u64,
        pub receivedLo: u64,
        pub returned: u64,
        pub returnedHi: u64,
        pub returnedLo: u64,
        /// Days since 1970, by block time: the day of the last crossing,
        /// which the four below are of.
        pub day: u32,
        pub sentDay: u64,
        pub sentDayHi: u64,
        pub sentDayLo: u64,
        pub receivedDay: u64,
        pub receivedDayHi: u64,
        pub receivedDayLo: u64,
    }
    impl TotalsRow {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u32) {
            (self.chain, self.token)
        }
    }
}

#[psibase::service(name = "bridge", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use crate::{ChainId, ChannelId};
    use psibase::services::token_types::Quantity;
    use psibase::*;
    use relay::core::{CheckpointClaim, EventsClaim};
    use relay::Record;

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
        done(bridge_core::open(&mut OnChain::new(), token));
        use crate::tables::{OpenedRow, OpenedTable, WrappedTable};
        if WrappedTable::read().get_index_pk().get(&token).is_none()
            && OpenedTable::read().get_index_pk().get(&token).is_none()
        {
            OpenedTable::read_write().put(&OpenedRow { token }).unwrap();
        }
    }

    /// SENDS `amount` of `token` out of the sender's deposit to `receiver`
    /// on `toChain`. A token of this chain is locked in the vault for
    /// that chain; a wrapped token is taken back (into the bridge's pool,
    /// not burned), and goes only to its home
    /// chain. Answers the number of the message, which anyone can carry
    /// to the other chain with its body (the `sent` event has it).
    /// `days`, 1 to 22: how long it can be received there. Not received
    /// in that time, it can be voided there and then given back here
    /// (`refund`).
    ///
    /// The sender's two steps, a transfer into its deposit and this, go
    /// in one transaction.
    #[action]
    fn send(
        token: u32,
        amount: Quantity,
        toChain: ChainId,
        receiver: AccountNumber,
        days: u16,
    ) -> u64 {
        done(bridge_core::send(
            &mut OnChain::new(),
            get_sender().value,
            token,
            amount.value,
            &toChain,
            receiver.value,
            days,
        ))
    }

    /// RECEIVES A TRANSFER, OR THE NOTICE OF A VOID, from another chain:
    /// the one shape every service that receives over relay has. ANYONE
    /// may call, in a transaction that carries the claims' proofs. `body`
    /// is what the caller says the record names: the bridge has relay
    /// accept the record, then requires that the SHA-256 of `body` is
    /// the record's `bodyHash` before it reads a byte of it.
    ///
    /// Accepted only on the channel this chain's producers endorsed for
    /// the sending chain. A transfer goes into its receiver's deposit; a
    /// notice records that a transfer of this chain was voided there
    /// (`refund` then pays its sender).
    ///
    /// False: relay had processed the record already; nothing is done.
    /// A refusal (another body, a receiver that is no account, a frozen
    /// address, a message no honest bridge sends) fails the transaction:
    /// nothing is kept, relay's mark included, and the same record can be
    /// received later with the same proof until it expires.
    #[action]
    fn receive(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
        body: Vec<u8>,
    ) -> bool {
        let from_chain = record.fromChain;
        let mut chain = OnChain::with(checkpoint, events, record);
        done(bridge_core::receive(
            &mut chain,
            &channel,
            &from_chain,
            &body,
        )) != bridge_core::Outcome::Nothing
    }

    /// GIVES A VOIDED TRANSFER BACK TO ITS SENDER. ANYONE may call.
    /// `channel` and `seq`: the channel the notice was received on and
    /// the transfer's number. `body`: the transfer's body, which the
    /// bridge keeps nowhere but in its `sent` event; it must hash to what
    /// the notice named. A token of this chain comes out of the vault for
    /// that chain; a wrapped token out of the pool, the rest minted. Into
    /// the sender's deposit.
    ///
    /// False: it was given back before; nothing is done.
    #[action]
    fn refund(channel: ChannelId, seq: u64, body: Vec<u8>) -> bool {
        done(bridge_core::refund(
            &mut OnChain::new(),
            &channel,
            seq,
            &body,
        )) != bridge_core::Outcome::Nothing
    }

    /// DECLARES TO RELAY THE CHANNEL THE BRIDGE LISTENS ON FOR `chain`:
    /// the one this chain's producers endorsed. ANYONE may call. Until it
    /// is declared, a transfer sent here from that chain cannot be voided
    /// when it expires. (`send` and the first `receive` declare it too.)
    #[action]
    fn listen(chain: ChainId) -> ChannelId {
        done(bridge_core::listen(&mut OnChain::new(), &chain))
    }

    /// NAMES A WRAPPED TOKEN in the token ledger where that could not be
    /// done when it first arrived (the source network's name was not
    /// proven here yet). ANYONE may call: it only copies what is proven
    /// (the network's name) and what the home chain's bridge said (the
    /// token's name there). False: it still has no name.
    #[action]
    fn name(token: u32) -> bool {
        done(bridge_core::name(&mut OnChain::new(), token))
    }

    /// A transfer left for `toChain`: `locked` says whether a token of
    /// this chain was locked or a wrapped one taken back. `token` is the
    /// local token. `body`: THE MESSAGE'S BODY. Relay has only its hash:
    /// whoever carries the message, or asks for its refund, brings these
    /// bytes.
    #[event(history)]
    pub fn sent(
        seq: u64,
        toChain: ChainId,
        token: u32,
        amount: u64,
        sender: AccountNumber,
        receiver: AccountNumber,
        locked: bool,
        body: Vec<u8>,
    ) {
    }

    /// A message from `fromChain` arrived: `minted` says whether a
    /// wrapped token was given out or a token of this chain released.
    #[event(history)]
    pub fn arrived(
        fromChain: ChainId,
        token: u32,
        amount: u64,
        receiver: AccountNumber,
        minted: bool,
    ) {
    }

    /// The first arrival of a token of another chain made its wrapped token.
    #[event(history)]
    pub fn wrappedCreated(homeChain: ChainId, homeToken: u32, token: u32) {}

    /// A notice was received on `channel`: this chain's transfer `seq` to
    /// `toChain` was voided there.
    #[event(history)]
    pub fn voided(channel: ChannelId, seq: u64, toChain: ChainId) {}

    /// A voided transfer went back into its sender's deposit.
    #[event(history)]
    pub fn refunded(
        channel: ChannelId,
        seq: u64,
        toChain: ChainId,
        token: u32,
        amount: u64,
        sender: AccountNumber,
    ) {
    }
}
