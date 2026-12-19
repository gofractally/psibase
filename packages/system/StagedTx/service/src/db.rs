#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::{AccountNumber, Action, BlockTime, Checksum256};

    #[derive(
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ActionList {
        pub actions: Vec<Action>,
    }

    #[table(name = "InitTable", index = 0)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct InitRow {}
    impl InitRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A table that contains all of the transactions currently staged.
    #[table(name = "StagedTxTable", index = 1)]
    #[derive(
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[graphql(complex)]
    pub struct StagedTx {
        /// Unique ID for a staged transaction
        pub id: u32,

        /// A unique ID for a staged transaction that can be computed client-side
        ///   by packing (PSSZ) a tuple containing (id, proposed block number, vec<action>) and
        ///   then computing the sha256 of the result.
        #[graphql(skip)]
        pub txid: Checksum256,

        /// The block number at which the staged transaction was proposed
        pub propose_block: u32,

        /// The time at which the staged transaction was proposed
        pub propose_date: BlockTime,

        /// The account that proposed the staged transaction
        pub proposer: AccountNumber,

        /// The list of actions that are staged for execution
        pub action_list: ActionList,

        /// Whether the transaction should execute automatically as soon
        /// as it has enough approvals
        pub auto_exec: bool,
    }

    /// In GraphQL the bytes are hex text, as in JSON.
    #[async_graphql::ComplexObject]
    impl StagedTx {
        async fn txid(&self) -> String {
            psio::to_hex(&self.txid)
        }
    }
    impl StagedTx {
        #[primary_key]
        fn by_id(&self) -> u32 {
            self.id
        }

        #[secondary_key(1)]
        fn by_proposer(&self) -> (AccountNumber, u32) {
            (self.proposer, self.id)
        }
    }

    #[table(name = "LastUsedTable", index = 2)]
    #[derive(
        Default,
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct LastUsed {
        pub id: u32,
    }
    impl LastUsed {
        #[primary_key]
        fn pk(&self) {}
    }

    /// An account that stood behind a responder when it responded, with its
    /// authSequence then.
    #[derive(
        Debug,
        Clone,
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Backer {
        pub account: AccountNumber,
        pub seq: u64,
    }

    /// A table that contains all of the responses to staged transactions.
    #[table(name = "ResponseTable", index = 3)]
    #[derive(
        Debug,
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Response {
        /// The ID of the staged transaction
        pub id: u32,

        /// The account that responded to the staged transaction
        pub account: AccountNumber,

        /// The account's authSequence when the response was made
        pub seq: u64,

        /// Whether the response is an acceptance or rejection
        pub accepted: bool,

        /// The accounts that stood behind the responder when the response was
        /// made (those its auth service names as its delegates, and theirs),
        /// each with its authSequence then. What an account sends may be
        /// signed with the keys of an account behind it (its owner under
        /// auth-delg, a member of a shared account), so the response holds
        /// only while none of them has changed its keys either.
        pub backers: Vec<Backer>,
    }
    impl Response {
        #[primary_key]
        fn by_id(&self) -> (u32, AccountNumber) {
            (self.id, self.account)
        }

        #[secondary_key(1)]
        fn by_responder(&self) -> (AccountNumber, u32) {
            (self.account, self.id)
        }
    }

    /// A table that tracks the accounts that the senders of the staged actions
    /// in a particular staged transaction. These senders are known as the "parties"
    /// of the staged transaction.
    ///
    /// Table can be used to search for all parties in a staged transaction, or all
    /// staged transactions related to a given party.
    #[table(name = "StagedTxPartyTable", index = 4)]
    #[derive(
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct StagedTxParty {
        /// The ID of the staged transaction
        pub id: u32,

        /// The account that is a party to the staged transaction
        pub party: AccountNumber,
    }
    impl StagedTxParty {
        #[primary_key]
        fn pk(&self) -> (u32, AccountNumber) {
            (self.id, self.party)
        }

        #[secondary_key(1)]
        fn by_party(&self) -> (AccountNumber, u32) {
            (self.party, self.id)
        }
    }
}

pub mod impls {
    use std::collections::HashSet;

    use super::tables::*;

    use psibase::services::transact::ServiceMethod;
    use psibase::services::{accounts::Wrapper as Accounts, transact::Wrapper as Transact};
    use psibase::{get_sender, AccountNumber, Action, Checksum256, ServiceWrapper, Table};

    impl StagedTx {
        pub fn add(actions: Vec<Action>, auto_exec: bool) -> Self {
            assert!(
                actions.len() > 0,
                "Staged transaction must contain at least one action",
            );

            if auto_exec {
                let sender = actions[0].sender;
                Accounts::call()
                    .getAccount(sender)
                    .expect("Sender account in staged tx is invalid");
            }

            let monotonic_id = LastUsed::get_next_id();
            let current_block = Transact::call().currentBlock();
            let packed = psio::to_pssz(&(monotonic_id, current_block.blockNum, &actions));
            let txid = crate::sha256(&packed);

            for action in &actions {
                StagedTxParty::add(monotonic_id, action.sender);
            }

            let new_tx = StagedTx {
                id: monotonic_id,
                txid: txid.into(),
                propose_block: current_block.blockNum,
                propose_date: current_block.time,
                proposer: get_sender(),
                action_list: ActionList { actions },
                auto_exec,
            };

            StagedTxTable::new().put(&new_tx).unwrap();

            new_tx
        }

        pub fn get(id: u32, txid: Checksum256) -> Self {
            let staged_tx = StagedTxTable::new()
                .get_index_pk()
                .get(&id)
                .expect("Unknown staged tx");
            assert_eq!(
                staged_tx.txid, txid,
                "specified txid must match staged tx txid",
            );

            staged_tx
        }

        pub fn invocations(&self) -> Vec<(AccountNumber, ServiceMethod)> {
            let mut seen = HashSet::new();

            self.action_list
                .actions
                .iter()
                .filter_map(|act| {
                    let key = (act.sender.value, act.service.value, act.method.value);
                    if seen.insert(key) {
                        Some((act.sender, ServiceMethod::new(act.service, act.method)))
                    } else {
                        None
                    }
                })
                .collect()
        }

        pub fn accept(&self) {
            Response::upsert(self.id, true);
        }

        pub fn reject(&self) {
            Response::upsert(self.id, false);
        }

        pub fn delete(&self) {
            // Delete all responses for this staged tx
            let id = self.id;
            let responses = ResponseTable::new();
            responses
                .get_index_pk()
                .range((id, AccountNumber::MIN)..=(id, AccountNumber::MAX))
                .for_each(|r| responses.erase(&(r.id, r.account)));

            // Delete all stored parties for this staged tx
            let parties = StagedTxPartyTable::new();
            parties
                .get_index_pk()
                .range((id, AccountNumber::MIN)..=(id, AccountNumber::MAX))
                .for_each(|p| parties.erase(&(p.id, p.party)));

            // Delete the staged tx itself
            StagedTxTable::new().erase(&id);
        }

        pub fn accepters(&self) -> Vec<AccountNumber> {
            ResponseTable::new()
                .get_index_pk()
                .range((self.id, AccountNumber::MIN)..=(self.id, AccountNumber::MAX))
                .filter(|response| response.accepted && response.is_valid())
                .map(|response| response.account)
                .collect()
        }

        pub fn rejecters(&self) -> Vec<AccountNumber> {
            ResponseTable::new()
                .get_index_pk()
                .range((self.id, AccountNumber::MIN)..=(self.id, AccountNumber::MAX))
                .filter(|response| !response.accepted && response.is_valid())
                .map(|response| response.account)
                .collect()
        }
    }

    impl LastUsed {
        pub fn get_next_id() -> u32 {
            let table = LastUsedTable::new();
            let mut last_used = table.get_index_pk().get(&()).unwrap_or_default();
            last_used.id += 1;
            table.put(&last_used).unwrap();

            last_used.id
        }
    }

    impl Response {
        fn upsert(id: u32, accepted: bool) {
            let table = ResponseTable::new();
            let account = get_sender();
            let seq = Accounts::call().getAccount(account).unwrap().authSequence;
            let backers = crate::policy::standing_behind(account)
                .into_iter()
                .filter_map(|backer| {
                    Accounts::call().getAccount(backer).map(|row| Backer {
                        account: backer,
                        seq: row.authSequence,
                    })
                })
                .collect();

            table
                .put(&Response {
                    id,
                    account,
                    seq,
                    accepted,
                    backers,
                })
                .unwrap();
        }
        fn is_valid(&self) -> bool {
            let seq_of = |account: AccountNumber| {
                Accounts::call()
                    .getAccount(account)
                    .map(|row| row.authSequence)
            };
            seq_of(self.account) == Some(self.seq)
                && self
                    .backers
                    .iter()
                    .all(|backer| seq_of(backer.account) == Some(backer.seq))
        }
    }

    impl StagedTxParty {
        fn add(id: u32, party: AccountNumber) {
            let table = StagedTxPartyTable::new();
            if table.get_index_pk().get(&(id, party)).is_none() {
                table.put(&StagedTxParty { id, party }).unwrap();
            }
        }
    }
}
