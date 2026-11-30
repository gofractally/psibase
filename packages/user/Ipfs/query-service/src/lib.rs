#[psibase::service(name = "ipfs+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::{connection::Connection, *};
    use ipfs::tables::{Held, HeldTable, Home, HomeTable, Job, JobTable, Provider, ProviderTable, Usage, UsageTable};
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        /// What an account keeps and runs is that account's business: the
        /// chain's content is private, and only the account itself is told.
        fn only(&self, account: AccountNumber) -> async_graphql::Result<()> {
            if self.user != Some(account) {
                return Err(async_graphql::Error::new(format!(
                    "permission denied: only '{account}' may read this. Send the query through `ipfs:plugin/authorized::graphql`."
                )));
            }
            Ok(())
        }
    }

    #[Object]
    impl Query {
        /// The home directory of `account`, if it has one.
        async fn home(&self, account: AccountNumber) -> async_graphql::Result<Option<Home>> {
            self.only(account)?;
            Ok(HomeTable::with_service(ipfs::SERVICE).get_index_pk().get(&account))
        }

        /// What `account` keeps now and has used, brought up to the head
        /// block's time. Nothing if it has never kept anything or run a job.
        async fn usage(&self, account: AccountNumber) -> async_graphql::Result<Option<Usage>> {
            self.only(account)?;
            let now = Transact::call()
                .currentBlock()
                .time
                .floor::<psibase::psio::time::Seconds>()
                .ticks() as u32;
            Ok(UsageTable::with_service(ipfs::SERVICE)
                .get_index_pk()
                .get(&account)
                .map(|usage| usage.at(now)))
        }

        /// The jobs of `account`, by number.
        async fn jobs(
            &self,
            account: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Job>> {
            self.only(account)?;
            TableQuery::subindex::<u64>(
                JobTable::with_service(ipfs::SERVICE).get_index_by_account(),
                &account,
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }

        /// One job, for the account that reserved it or its provider.
        async fn job(&self, id: u64) -> async_graphql::Result<Option<Job>> {
            let job = JobTable::with_service(ipfs::SERVICE).get_index_pk().get(&id);
            match &job {
                Some(j) if self.user == Some(j.account) || self.user == Some(j.provider) => Ok(job),
                Some(_) => Err(async_graphql::Error::new("permission denied: not your job.")),
                None => Ok(None),
            }
        }

        /// Whether content is held and how big it is said to be. Asked by
        /// someone signed in who holds the content id.
        async fn held(&self, cid: String) -> async_graphql::Result<Option<Held>> {
            if self.user.is_none() {
                return Err(async_graphql::Error::new("permission denied: sign in to ask about content."));
            }
            Ok(HeldTable::with_service(ipfs::SERVICE).get_index_pk().get(&cid))
        }

        /// Where jobs addressed to `account` are run. Public: it is how a
        /// provider is found.
        async fn provider(&self, account: AccountNumber) -> Option<Provider> {
            ProviderTable::with_service(ipfs::SERVICE).get_index_pk().get(&account)
        }

        /// The accounts that run jobs.
        async fn providers(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Provider>> {
            TableQuery::new(ProviderTable::with_service(ipfs::SERVICE).get_index_pk())
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .await
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            services::http_server::SERVICE,
            "permission denied: serveSys only callable by 'http-server'",
        );

        None.or_else(|| serve_graphql(&request, Query { user }))
            .or_else(|| serve_graphiql(&request))
    }
}
