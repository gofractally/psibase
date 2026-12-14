#[psibase::service(name = "token-swap+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::{connection::Connection, *};
    use psibase::{services::tokens::TID, *};
    use token_swap::tables::tables::{Pool, PoolTable, Reserve, ReserveTable};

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
        async fn all_pools(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Pool>> {
            TableQuery::new(PoolTable::with_service(token_swap::SERVICE).get_index_pk())
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .await
        }

        async fn reserves_by_token(
            &self,
            token_id: TID,
        ) -> async_graphql::Result<Connection<RawKey, Reserve>> {
            TableQuery::subindex::<TID>(
                ReserveTable::with_service(token_swap::SERVICE).get_index_by_token(),
                &(token_id),
            )
            .query()
            .await
        }

        async fn pool(&self, pool_id: u32) -> Option<Pool> {
            PoolTable::with_service(token_swap::SERVICE)
                .get_index_pk()
                .get(&pool_id)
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
