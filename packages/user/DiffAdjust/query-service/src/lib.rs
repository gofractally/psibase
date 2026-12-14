#[psibase::service(name = "diff-adj+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::*;
    use diff_adjust::tables::{RateLimit, RateLimitTable};
    use psibase::*;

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
        async fn rateLimit(&self, nft_id: u32) -> Option<RateLimit> {
            RateLimitTable::read()
                .get_index_pk()
                .get(&nft_id)
                .map(|mut rateLimit| {
                    rateLimit.check_difficulty_decrease();
                    rateLimit
                })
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
