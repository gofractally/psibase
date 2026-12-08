//! The merkle service (gofractally/psibase#2447, `../DESIGN.md`).
//!
//! A service that wants an event to be provable calls `emit`. This
//! service forms the leaf (the emitter is whoever called), hands the
//! leaf's hash to the block's tree, which the `events` service holds and
//! `transact` reads into the block header, and keeps the leaf and who may
//! fetch its receipt. Everything it keeps is in write-only tables: no
//! action reads it back; the query service (`r-merkle`) builds receipts
//! from it.

pub use merkle_core as core;

/// The most accounts one event names as parties.
pub const MAX_PARTIES: usize = 16;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, MethodNumber};

    /// The number of the next merkle event. The one row an action reads.
    #[table(name = "StateTable", index = 0)]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct State {
        pub next_id: u64,
    }
    impl State {
        #[primary_key]
        fn pk(&self) {}
    }

    /// ONE MERKLE EVENT, KEPT FOR ITS RECEIPT: the leaf (`id`, `service`,
    /// `type`, `data`), where it is (`block`, and `index` among the
    /// block's merkle events), and the accounts that may fetch its
    /// receipt. Read by queries only.
    #[table(name = "LeafTable", index = 1, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct LeafRow {
        #[primary_key]
        pub id: u64,
        pub block: u32,
        pub index: u32,
        pub service: AccountNumber,
        pub r#type: MethodNumber,
        pub data: Vec<u8>,
        pub parties: Vec<AccountNumber>,
    }

    /// A block that has merkle events: its first one's number and how
    /// many. Rewritten at each event of the block.
    #[table(name = "BlockTable", index = 2, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct BlockRow {
        #[primary_key]
        pub block: u32,
        pub first: u64,
        pub count: u32,
    }

    /// The events an account is a party to, by number: what "my receipts"
    /// is read from.
    #[table(name = "ByPartyTable", index = 3, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct PartyRow {
        pub account: AccountNumber,
        pub id: u64,
    }
    impl PartyRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }
    }
}

#[psibase::service(name = "merkle", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::MAX_PARTIES;
    use merkle_core::{leaf_hash, Leaf};
    use psibase::services::events;
    use psibase::*;

    /// Makes the row that numbers merkle events. An event can come from a
    /// context that may not make a row (a settlement after its user's
    /// billing is over), so the row is made here, at install.
    #[action]
    fn init() {
        let table = StateTable::new();
        if table.get_index_pk().get(&()).is_none() {
            table.put(&State { next_id: 1 }).unwrap();
        }
    }

    /// EMITS A MERKLE EVENT of the calling service: `type` is the event's
    /// name in the caller's schema, `data` its packed arguments. It is
    /// under the event root of this block's header, and provable from the
    /// moment the block is published.
    ///
    /// `parties`: the accounts that may fetch the event's receipt (at most
    /// 16). They are not part of what is proven.
    ///
    /// Returns the event's number: the chain's merkle events are counted
    /// from 1, and the number is in the leaf.
    #[action]
    fn emit(r#type: MethodNumber, data: Vec<u8>, parties: Vec<AccountNumber>) -> u64 {
        if parties.len() > MAX_PARTIES {
            abort_message("a merkle event names at most 16 parties");
        }
        let states = StateTable::new();
        let Some(mut state) = states.get_index_pk().get(&()) else {
            abort_message("the merkle service is not initialized");
        };
        let id = state.next_id;
        state.next_id += 1;
        states.put(&state).unwrap();

        let leaf = Leaf { id, service: get_sender(), r#type, data };
        // The block's tree: its place in it comes back.
        let index = events::Wrapper::call().merkleLeaf(leaf_hash(&leaf));

        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let block = kv_get::<StatusRow, _>(&native, &status_key()).unwrap().unwrap().current.blockNum;

        let mut seen: Vec<AccountNumber> = Vec::with_capacity(parties.len());
        let by_party = ByPartyTable::new();
        for account in &parties {
            if account.value != 0 && !seen.contains(account) {
                seen.push(*account);
                by_party.put(&PartyRow { account: *account, id }).unwrap();
            }
        }
        BlockTable::new().put(&BlockRow { block, first: id - index as u64, count: index + 1 }).unwrap();
        LeafTable::new()
            .put(&LeafRow { id, block, index, service: leaf.service, r#type: leaf.r#type, data: leaf.data, parties: seen })
            .unwrap();
        id
    }
}

#[cfg(test)]
mod tests;
