#[psibase::service(name = "git+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use git::tables::KeyRecord;
    use psibase::*;

    struct Query;

    #[psio::graphql_object]
    impl Query {
        /// A single signing-key record for an expected account.
        fn key(&self, account: AccountNumber, key: String) -> Option<KeyRecord> {
            git::Wrapper::call().getKey(account, key)
        }

        /// The account's public Git keys. A null revocation block means the key is current.
        fn keys(&self, account: AccountNumber) -> Vec<KeyRecord> {
            git::Wrapper::call().getKeys(account)
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_pql(&request, &Query)
    }
}
