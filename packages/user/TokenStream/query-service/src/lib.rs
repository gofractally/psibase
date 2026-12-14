#[psibase::service(name = "tok-stream+1")]
#[allow(non_snake_case)]
mod service {
    use ::token_stream::tables::{Stream, StreamTable};
    use async_graphql::{connection::Connection, *};
    use psibase::{services::token_stream, *};
    use serde::Deserialize;
    use serde_aux::field_attributes::deserialize_number_from_string;

    #[derive(Deserialize, SimpleObject, psio::GraphqlObject)]
    struct CreatedEvent {
        #[serde(deserialize_with = "deserialize_number_from_string")]
        nft_id: u32,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        decay_rate_per_million: u32,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        token_id: u32,
        creator: AccountNumber,
    }

    #[derive(Deserialize, SimpleObject, psio::GraphqlObject)]
    struct UpdatedEvent {
        #[serde(deserialize_with = "deserialize_number_from_string")]
        nft_id: u32,
        actor: AccountNumber,
        tx_type: String,
        amount: String,
    }

    struct Query;

    // The two GraphQL layers describe the same types, fields and arguments.
    #[cfg(test)]
    #[test]
    fn pql_agrees_with_graphql() {
        psibase::pql_agrees_with_graphql::<Query>().unwrap();
    }

    #[psio::graphql_object]
    #[Object]
    impl Query {
        async fn stream(&self, nft_id: u32) -> Option<Stream> {
            StreamTable::with_service(token_stream::SERVICE)
                .get_index_pk()
                .get(&nft_id)
        }

        async fn streams(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Stream>> {
            TableQuery::subindex::<AccountNumber>(
                StreamTable::with_service(token_stream::SERVICE).get_index_pk(),
                &(),
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }

        async fn created(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<CreatedEvent>> {
            EventQuery::new("history.tok-stream.created")
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
        }

        async fn updates(
            &self,
            nft_id: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<UpdatedEvent>> {
            EventQuery::new("history.tok-stream.updated")
                .condition(format!("nft_id = {}", nft_id))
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
        // Services graphql queries
        None.or_else(|| serve_graphql_and_pql(&request, Query))
            // Serves a GraphiQL UI interface at the /graphiql endpoint
            .or_else(|| serve_graphiql(&request))
    }
}
