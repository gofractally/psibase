#[psibase::service(name = "staged-tx+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::{connection::Connection, *};
    use psibase::*;

    use staged_tx::service::*;

    #[derive(SimpleObject, psio::GraphqlObject, psio::JsonText, psio::Serde, Debug)]
    #[graphql(complex)]
    struct Update {
        #[graphql(skip)]
        txid: Checksum256,
        actor: AccountNumber,
        datetime: TimePointUSec,
        event_type: String,
    }

    /// In GraphQL the bytes are hex text, as in JSON.
    #[psio::graphql_object(complex)]
    #[async_graphql::ComplexObject]
    impl Update {
        async fn txid(&self) -> String {
            psio::to_hex(&self.txid)
        }
    }

    struct Query;

    // The two GraphQL layers describe the same types, fields and arguments.
    #[cfg(test)]
    #[test]
    fn pql_agrees_with_graphql() {
        psibase::pql_agrees_with_graphql::<Query>().unwrap();
    }

    #[psio::graphql_object]
    #[async_graphql::Object]
    impl Query {
        /// Gets a staged tx by its id
        async fn details(&self, id: u32) -> Option<StagedTx> {
            StagedTxTable::with_service(staged_tx::SERVICE)
                .get_index_pk()
                .get(&id)
        }

        /// Get all responses to a staged transaction
        async fn responses(
            &self,
            id: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, staged_tx::service::Response>> {
            TableQuery::subindex::<AccountNumber>(
                ResponseTable::with_service(staged_tx::SERVICE).get_index_pk(),
                &(id),
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }

        /// Gets all staged transactions
        async fn get_staged(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, StagedTx>> {
            TableQuery::new(StagedTxTable::with_service(staged_tx::SERVICE).get_index_pk())
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .await
        }

        // Gets the staged txs from a particular proposer
        async fn get_staged_by_proposer(
            &self,
            proposer: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, StagedTx>> {
            TableQuery::subindex::<AccountNumber>(
                StagedTxTable::with_service(staged_tx::SERVICE).get_index_by_proposer(),
                &proposer,
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }

        /// Gets staged transaction IDs for staged transactions that include a specified party
        /// Where a `party` is a sender of an action within the staged transaction.
        async fn get_ids_for_party(
            &self,
            party: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, StagedTxParty>> {
            TableQuery::subindex::<AccountNumber>(
                StagedTxPartyTable::with_service(staged_tx::SERVICE).get_index_by_party(),
                &party,
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }

        /// This query gets the historical actions taken with respect to staged transactions
        /// by a specified actor.
        async fn actor_history(
            &self,
            actor: String,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<Update>> {
            let actor = AccountNumber::from_exact(&actor).unwrap();
            EventQuery::new("history.staged-tx.updated")
                .condition(format!("actor = '{}'", actor))
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
        }

        /// This query gets the historical updates for the staged tx with the specified txid
        async fn txid_history(
            &self,
            txid: String,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<Update>> {
            EventQuery::new("history.staged-tx.updated")
                .condition(format!("txid = X'{}'", txid))
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
        }
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        None.or_else(|| serve_graphql_and_pql(&request, Query))
            .or_else(|| serve_graphiql(&request))
            .or_else(|| serve_simple_ui::<staged_tx::Wrapper>(&request))
    }
}
