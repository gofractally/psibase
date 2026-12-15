#[psibase::service(name = "tpack+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::connection::Connection;
    use psibase::*;
    use tpack;
    use tpack::tables::{Owned, OwnedTable};

    #[derive(Default)]
    struct Query;

    #[async_graphql::Object]
    impl Query {
        /// The rows of one owner; with `item`, the one row of that owner
        /// and item. Confined to the owner (and item) by a sub-index, as
        /// the query services confine what they list
        /// (gofractally/psibase#2403).
        async fn owned(
            &self,
            owner: u32,
            item: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Owned>> {
            let index = OwnedTable::with_service(tpack::SERVICE).get_index_pk();
            if let Some(item) = item {
                TableQuery::subindex::<()>(index, &(owner, item))
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .query()
                    .await
            } else {
                TableQuery::subindex::<u32>(index, &owner)
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .query()
                    .await
            }
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_simple_ui::<tpack::Wrapper>(&request))
    }
}
