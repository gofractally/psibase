//! `roles+1`: which accounts the asker may act as, read from the table
//! of `roles` (PROTOTYPE, gofractally/psibase#2536).
//!
//! A ROW IS ANSWERED ONLY WHILE IT IS TRUE: its auth service is the
//! account's auth service NOW, read from `accounts` for each answer.
//! Rows of a former auth service are never answered, cleared or not.
//!
//! Default deny: `roles` answers the signed-in account about itself (it
//! takes no account to ask about); `members(account)` answers those who
//! may act as the account, and refuses everybody else in the same words
//! whether or not there are any. A request another app's page passes on
//! is answered as nobody.
#![allow(non_snake_case)]

#[psibase::service(name = "roles+1")]
mod service {
    use async_graphql::*;
    use psibase::services::{accounts, http_server};
    use psibase::*;
    use roles::tables::RoleTable;

    const SIGN_IN: &str = "not authorized: sign in to be answered about yourself";
    const NOT_YOURS: &str = "not authorized: only those who may act as the account";
    const MIN: AccountNumber = AccountNumber::MIN;
    const MAX: AccountNumber = AccountNumber::MAX;

    /// An account the asker may act as, and the auth service that says so.
    #[derive(SimpleObject, Debug, Clone)]
    struct Role {
        account: AccountNumber,
        authService: AccountNumber,
    }

    fn auth_of(account: AccountNumber) -> Option<AccountNumber> {
        accounts::Wrapper::call()
            .exists(account)
            .then(|| accounts::Wrapper::call().getAuthOf(account))
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    #[Object]
    impl Query {
        /// The accounts the signed-in account may act as.
        async fn roles(&self) -> async_graphql::Result<Vec<Role>> {
            let Some(user) = self.user else {
                return Err(SIGN_IN.into());
            };
            Ok(RoleTable::with_service(roles::SERVICE)
                .get_index_pk()
                .range((user, MIN, MIN)..=(user, MAX, MAX))
                .filter(|row| auth_of(row.account) == Some(row.authService))
                .map(|row| Role {
                    account: row.account,
                    authService: row.authService,
                })
                .collect())
        }

        /// Those who may act as `account`, for one of them.
        async fn members(
            &self,
            account: AccountNumber,
        ) -> async_graphql::Result<Vec<AccountNumber>> {
            let Some(user) = self.user else {
                return Err(SIGN_IN.into());
            };
            let members: Vec<AccountNumber> = match auth_of(account) {
                Some(auth) => RoleTable::with_service(roles::SERVICE)
                    .get_index_by_account()
                    .range((account, auth, MIN)..=(account, auth, MAX))
                    .map(|row| row.user)
                    .collect(),
                None => Vec::new(),
            };
            if !members.contains(&user) {
                return Err(NOT_YOURS.into());
            }
            Ok(members)
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };
        serve_graphql(&request, Query { user })
    }
}
