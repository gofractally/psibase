#[crate::service(name = "staged-tx", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use crate::{AccountNumber, Action, BlockTime, Checksum256};
    use async_graphql::SimpleObject;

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
        pub id: u32,
        #[graphql(skip)]
        pub txid: Checksum256,
        pub propose_block: u32,
        pub propose_date: BlockTime,
        pub proposer: AccountNumber,
        pub action_list: ActionList,
        pub auto_exec: bool,
    }

    /// In GraphQL the bytes are hex text, as in JSON.
    #[async_graphql::ComplexObject]
    impl StagedTx {
        async fn txid(&self) -> String {
            psio::to_hex(&self.txid)
        }
    }

    /// A response to a staged transaction: a row of the service's
    /// `ResponseTable`.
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
        /// made, each with its authSequence then
        pub backers: Vec<Backer>,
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

    /// Initialize the service
    #[action]
    fn init() {
        unimplemented!()
    }

    /// Proposes a new staged transaction containing the specified actions.
    /// Returns the ID of the database record containing the staged transaction.
    ///
    /// * `actions`: The actions to be staged
    /// * `auto_exec`: Enables automatic execution as soon as the transaction has enough approvals
    #[action]
    fn propose(actions: Vec<Action>, auto_exec: bool) -> u32 {
        unimplemented!()
    }

    /// Removes (deletes) a staged transaction
    ///
    /// A staged transaction can only be removed by its proposer.
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn remove(id: u32, txid: Checksum256) {
        unimplemented!()
    }

    /// Indicates that the caller accepts the specified staged transaction
    ///
    /// Depending on the staging rules enforced by the auth service of the sender
    /// of the staged transaction, this could result in the execution of the transaction.
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn accept(id: u32, txid: Checksum256) {
        unimplemented!()
    }

    /// Indicates that the caller rejects the staged transaction
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn reject(id: u32, txid: Checksum256) {
        unimplemented!()
    }

    /// Executes a transaction
    ///
    /// This is only needed when automatic execution is disabled
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn execute(id: u32, txid: Checksum256) {
        unimplemented!()
    }

    /// Gets a staged transaction by id.
    #[action]
    fn get_staged_tx(id: u32) -> StagedTx {
        unimplemented!()
    }

    #[event(history)]
    pub fn updated(
        txid: Checksum256,    // The txid of the staged transaction
        actor: AccountNumber, // The sender of the action causing the event
        datetime: BlockTime,  // The time of the event emission
        event_type: String,   // The type of event
    ) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
