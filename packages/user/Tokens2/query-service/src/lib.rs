//! The token ledger's queries.
//!
//! `wallet` and `publicView` return a `tokens2_core::view::View` as it
//! is: the page's plugin turns it back into a view and keeps it current
//! by applying the service's events. Amounts are the stored integers,
//! written as decimal digits in a string because a JSON number cannot
//! hold a u64; the plugin formats them with the token's precision.

mod types;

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

    /// The service that puts symbols on tokens.
    const SYMBOL_SERVICE: AccountNumber = account!("symbol");
    // The one table of the `symbol` service that is read here: which
    // symbol is on which token.
    use symbol::tables::AssignedTable;

    fn ledger() -> Chain {
        Chain::reader(tokens2::SERVICE)
    }

    fn watch_set(watch: Option<Vec<u32>>) -> async_graphql::Result<BTreeSet<u32>> {
        let watch = watch.unwrap_or_default();
        if watch.len() > MAX_IDS {
            return Err(async_graphql::Error::new("at most 100 tokens may be watched"));
        }
        Ok(watch.into_iter().filter(|id| *id != 0).collect())
    }

    /// The symbol the `symbol` service has on a token; empty for none.
    /// Read from that service's table: a token's symbol is its to say,
    /// and this package does not depend on it being installed.
    fn symbol_of(token: u32) -> String {
        AssignedTable::with_service(SYMBOL_SERVICE)
            .get_index_pk()
            .get(&token)
            .map(|row| row.symbolId.to_string())
            .unwrap_or_default()
    }

    fn read_token(chain: &Chain, id: u32) -> Option<Token> {
        view::read_token(chain, id).map(|info| Token::new(id, &info, symbol_of(id)))
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn check_user_auth(&self, user: AccountNumber) -> async_graphql::Result<()> {
            if self.user != Some(user) {
                return Err(async_graphql::Error::new(format!(
                    "permission denied: '{}' must authorize your app to make this query. Send it through `tokens2:plugin/authorized::graphql`.",
                    user
                )));
            }
            Ok(())
        }
    }

    #[Object]
    impl Query {
        /// Everything `user` may see of the ledger: the start of a live
        /// view. It does not say which block it was read at; whoever
        /// runs the query knows (the node's event socket says, with the
        /// answer, and sends the events of the blocks after it). `watch` lists tokens whose details are
        /// wanted whether or not the user holds them. The user only.
        async fn wallet(
            &self,
            user: AccountNumber,
            watch: Option<Vec<u32>>,
        ) -> async_graphql::Result<WalletSnapshot> {
            self.check_user_auth(user)?;
            let watch = watch_set(watch)?;
            Ok(WalletSnapshot::new(&view::snapshot(&ledger(), user.value, 0, &watch), symbol_of))
        }

        /// The same for a reader who is not signed in: the system token
        /// and the watched tokens. Public.
        async fn publicView(&self, watch: Option<Vec<u32>>) -> async_graphql::Result<WalletSnapshot> {
            let watch = watch_set(watch)?;
            Ok(WalletSnapshot::new(&view::snapshot(&ledger(), 0, 0, &watch), symbol_of))
        }

        /// A token's public details.
        async fn token(&self, tokenId: u32) -> Option<Token> {
            read_token(&ledger(), tokenId)
        }

        /// The token a symbol is on, if it is on one. Public.
        async fn tokenBySymbol(&self, symbol: AccountNumber) -> Option<Token> {
            let row = AssignedTable::with_service(SYMBOL_SERVICE).get_index_by_symbol().get(&symbol)?;
            read_token(&ledger(), row.tokenId)
        }

        /// The public details of up to 100 tokens, in the order asked;
        /// null where there is no such token.
        async fn tokens(&self, ids: Vec<u32>) -> async_graphql::Result<Vec<Option<Token>>> {
            if ids.len() > MAX_IDS {
                return Err(async_graphql::Error::new("at most 100 tokens per query"));
            }
            let chain = ledger();
            Ok(ids.into_iter().map(|id| read_token(&chain, id)).collect())
        }

        /// The tokens `user` owns, and those whose ownership has been
        /// sent to `user` and waits to be accepted (`ownershipPending`):
        /// a token `user` has just created, or one its owner is handing
        /// over. By number, at most 100. Public.
        ///
        /// Whoever holds a token's NFT owns it, and that is the `nft`
        /// service's state, which only that service reads: it is asked
        /// about each token's NFT in turn. So only the newest 500 tokens
        /// are looked at. (An action of `nft` listing an account's NFTs
        /// and pending credits would make this one call.)
        async fn ownedTokens(&self, user: AccountNumber) -> Vec<OwnedToken> {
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

        /// The stored history of `user`'s holdings: the events that name
        /// the account, optionally of one token. Edges are in the order
        /// the events happened; `last` and `before` page back from the
        /// newest, and with neither `first` nor `last` the newest 50 are
        /// returned. At most 100 a page. The user only.
        async fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<Activity>> {
            self.check_user_auth(user)?;
            if first.is_some() && last.is_some() {
                return Err(async_graphql::Error::new("give `first` or `last`, not both"));
            }
            let first = page_size(first);
            let last = match (first, page_size(last)) {
                (None, None) => Some(DEFAULT_PAGE),
                (_, last) => last,
            };

            let mut condition = String::from("(a = ? OR b = ? OR c = ? OR d = ?)");
            if let Some(token) = tokenId {
                condition.push_str(&format!(" AND token_id = {token}"));
            }
            EventQuery::new("history.tokens2.activity")
                .condition_with_params(condition, vec![user.to_string(); 4])
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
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

        None.or_else(|| serve_graphql(&request, Query { user }))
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
