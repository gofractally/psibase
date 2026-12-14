//! The token ledger's queries.
//!
//! `wallet` and `publicView` return a `tokens2_core::view::View` as it
//! is: the page's plugin turns it back into a view and keeps it current
//! by applying the service's events. Amounts are the stored integers,
//! written as decimal digits in a string because a JSON number cannot
//! hold a u64; the plugin formats them with the token's precision.

mod types;

#[cfg(test)]
mod parity;

/// The most ids one query takes, and the most rows one list returns.
pub const MAX_IDS: usize = 100;
/// How many tokens, newest first, a search for what an account owns
/// looks at.
pub const OWNER_SCAN: usize = 500;
/// The page of history returned when neither `first` nor `last` is given.
pub const DEFAULT_PAGE: i32 = 50;

/// A page size as asked for, held to what one query may return.
pub fn page_size(asked: Option<i32>) -> Option<i32> {
    asked.map(|n| n.clamp(0, MAX_IDS as i32))
}

#[psibase::service(name = "tokens2+1")]
#[allow(non_snake_case)]
mod service {
    use crate::types::{Activity, OwnedToken, Token, WalletSnapshot};
    use crate::{page_size, DEFAULT_PAGE, MAX_IDS, OWNER_SCAN};
    use async_graphql::*;
    use psibase::services::http_server;
    use psibase::*;
    use std::collections::BTreeSet;
    use tokens2::chain::Chain;
    use tokens2::tables::tables::TokenTable;
    use tokens2_core::view;

    fn ledger() -> Chain {
        Chain::reader(tokens2::SERVICE)
    }

    fn watch_set(watch: Option<Vec<u32>>) -> Result<BTreeSet<u32>, String> {
        let watch = watch.unwrap_or_default();
        if watch.len() > MAX_IDS {
            return Err("at most 100 tokens may be watched".into());
        }
        Ok(watch.into_iter().filter(|id| *id != 0).collect())
    }

    fn read_token(chain: &Chain, id: u32) -> Option<Token> {
        view::read_token(chain, id).map(|info| Token::new(id, &info))
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    /// The queries. Each is written once, here, and returns a plain
    /// `Result`; the two GraphQL layers below only say how it is asked for.
    impl Query {
        fn check_user_auth(&self, user: AccountNumber) -> Result<(), String> {
            if self.user != Some(user) {
                return Err(format!(
                    "permission denied: '{}' must authorize your app to make this query. Send it through `tokens2:plugin/authorized::graphql`.",
                    user
                ));
            }
            Ok(())
        }

        fn wallet_of(&self, user: AccountNumber, watch: Option<Vec<u32>>) -> Result<WalletSnapshot, String> {
            self.check_user_auth(user)?;
            let watch = watch_set(watch)?;
            Ok(WalletSnapshot::new(&view::snapshot(&ledger(), user.value, 0, &watch)))
        }

        fn public_view_of(&self, watch: Option<Vec<u32>>) -> Result<WalletSnapshot, String> {
            let watch = watch_set(watch)?;
            Ok(WalletSnapshot::new(&view::snapshot(&ledger(), 0, 0, &watch)))
        }

        fn token_by_symbol_of(&self, symbol: AccountNumber) -> Option<Token> {
            if symbol.value == 0 {
                return None;
            }
            let row = TokenTable::with_service(tokens2::SERVICE)
                .get_index_by_symbol()
                .range((symbol, 0)..=(symbol, u32::MAX))
                .next()?;
            read_token(&ledger(), row.id)
        }

        fn tokens_of(&self, ids: Vec<u32>) -> Result<Vec<Option<Token>>, String> {
            if ids.len() > MAX_IDS {
                return Err("at most 100 tokens per query".into());
            }
            let chain = ledger();
            Ok(ids.into_iter().map(|id| read_token(&chain, id)).collect())
        }

        fn owned_tokens_of(&self, user: AccountNumber) -> Vec<OwnedToken> {
            let chain = ledger();
            let nfts = nft::Wrapper::call();
            let mut found: Vec<OwnedToken> = TokenTable::with_service(tokens2::SERVICE)
                .get_index_pk()
                .iter()
                .rev()
                .take(OWNER_SCAN)
                .filter_map(|row| {
                    let owner = nfts.getNft(row.nft)?.owner;
                    let ownership_pending = if owner == user {
                        false
                    } else if nfts.getCredRecord(row.nft)?.debitor == user {
                        true
                    } else {
                        return None;
                    };
                    let token = read_token(&chain, row.id)?;
                    Some(OwnedToken { token, ownership_pending })
                })
                .take(MAX_IDS)
                .collect();
            found.reverse();
            found
        }

        fn history_of(
            &self,
            user: AccountNumber,
            token_id: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Result<EventConnection<Activity>, String> {
            self.check_user_auth(user)?;
            if first.is_some() && last.is_some() {
                return Err("give `first` or `last`, not both".into());
            }
            let first = page_size(first);
            let last = match (first, page_size(last)) {
                (None, None) => Some(DEFAULT_PAGE),
                (_, last) => last,
            };

            let mut condition = String::from("(a = ? OR b = ? OR c = ? OR d = ?)");
            if let Some(token) = token_id {
                condition.push_str(&format!(" AND token_id = {token}"));
            }
            EventQuery::new("history.tokens2.activity")
                .condition_with_params(condition, vec![user.to_string(); 4])
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .map_err(|error| error.message)
        }
    }

    // A query sent as text: async-graphql parses it, runs it and writes JSON.
    #[Object]
    impl Query {
        async fn wallet(
            &self,
            user: AccountNumber,
            watch: Option<Vec<u32>>,
        ) -> async_graphql::Result<WalletSnapshot> {
            Ok(self.wallet_of(user, watch)?)
        }

        async fn publicView(&self, watch: Option<Vec<u32>>) -> async_graphql::Result<WalletSnapshot> {
            Ok(self.public_view_of(watch)?)
        }

        async fn token(&self, tokenId: u32) -> Option<Token> {
            read_token(&ledger(), tokenId)
        }

        async fn tokenBySymbol(&self, symbol: AccountNumber) -> Option<Token> {
            self.token_by_symbol_of(symbol)
        }

        async fn tokens(&self, ids: Vec<u32>) -> async_graphql::Result<Vec<Option<Token>>> {
            Ok(self.tokens_of(ids)?)
        }

        async fn ownedTokens(&self, user: AccountNumber) -> Vec<OwnedToken> {
            self.owned_tokens_of(user)
        }

        async fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<Activity>> {
            Ok(self.history_of(user, tokenId, first, last, before, after)?)
        }
    }

    /// The same queries for a query sent as pql (`psio::graphql`): the
    /// plugin compiled the text, so nothing is parsed here, and the answer
    /// is PSSZ, which the plugin turns into JSON. The fields and arguments
    /// have the names the text queries use (camelCase of these).
    struct PqlQuery<'a>(&'a Query);

    #[psio::graphql_object(name = "Query")]
    impl<'a> PqlQuery<'a> {
        fn wallet(&self, user: AccountNumber, watch: Option<Vec<u32>>) -> Result<WalletSnapshot, String> {
            self.0.wallet_of(user, watch)
        }

        fn public_view(&self, watch: Option<Vec<u32>>) -> Result<WalletSnapshot, String> {
            self.0.public_view_of(watch)
        }

        fn token(&self, token_id: u32) -> Option<Token> {
            read_token(&ledger(), token_id)
        }

        fn token_by_symbol(&self, symbol: AccountNumber) -> Option<Token> {
            self.0.token_by_symbol_of(symbol)
        }

        fn tokens(&self, ids: Vec<u32>) -> Result<Vec<Option<Token>>, String> {
            self.0.tokens_of(ids)
        }

        fn owned_tokens(&self, user: AccountNumber) -> Vec<OwnedToken> {
            self.0.owned_tokens_of(user)
        }

        fn history(
            &self,
            user: AccountNumber,
            token_id: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Result<psio::graphql::Connection<WithBlockContext<Activity>>, String> {
            self.0.history_of(user, token_id, first, last, before, after).map(pql_connection)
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
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys",
        );

        // A registered server may be reused by another account. A session
        // for that account's host must not open the private queries here.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let user =
            request.host.eq_ignore_ascii_case(&format!("tokens2.{root}")).then_some(user).flatten();

        // `/pql`: a compiled query, answered in PSSZ. `/graphql`: the same
        // queries as text, answered in JSON (the live view on the socket,
        // GraphiQL, and anything that is not a plugin).
        None.or_else(|| serve_pql(&request, &PqlQuery(&Query { user })))
            .or_else(|| serve_graphql(&request, Query { user }))
            .or_else(|| serve_graphiql(&request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_sizes_are_bounded() {
        assert_eq!(page_size(None), None);
        assert_eq!(page_size(Some(10)), Some(10));
        assert_eq!(page_size(Some(100_000)), Some(100));
        assert_eq!(page_size(Some(-1)), Some(0));
    }
}
