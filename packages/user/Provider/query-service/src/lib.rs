#[psibase::service(name = "provider+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::connection::Connection;
    use async_graphql::*;
    use provider::tables::{Domain, DomainTable, Provider, ProviderTable};
    use psibase::*;

    struct Query;

    #[Object]
    impl Query {
        async fn provider(&self, account: AccountNumber) -> Option<Provider> {
            ProviderTable::with_service(provider::SERVICE)
                .get_index_pk()
                .get(&account)
        }

        async fn providers(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Provider>> {
            TableQuery::new(ProviderTable::with_service(provider::SERVICE).get_index_pk())
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .await
        }

        /// The domains a provider claims.
        async fn domains(&self, provider: AccountNumber) -> Vec<String> {
            DomainTable::with_service(provider::SERVICE)
                .get_index_pk()
                .range((provider, String::new())..)
                .take_while(|d| d.provider == provider)
                .map(|d| d.domain)
                .collect()
        }

        /// Whether this account has registered this domain. A page believes it
        /// only when the node it was loaded from names the same account.
        async fn claims(&self, provider: AccountNumber, domain: String) -> bool {
            DomainTable::with_service(provider::SERVICE)
                .get_index_pk()
                .get(&(provider, domain))
                .is_some()
        }

        /// Every account that claims a domain, at most 20.
        async fn claimants(&self, domain: String) -> Vec<AccountNumber> {
            DomainTable::with_service(provider::SERVICE)
                .get_index_by_domain()
                .range((domain.clone(), AccountNumber::new(0))..)
                .take_while(|d: &Domain| d.domain == domain)
                .take(20)
                .map(|d| d.provider)
                .collect()
        }
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_graphiql(&request))
    }
}
