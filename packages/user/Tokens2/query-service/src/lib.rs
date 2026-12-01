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

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
/// The node strips it from every request that did not come that way.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request.headers.iter().any(|header| header.matches(VIA_HEADER))
}

/// Added to the history's condition to leave out the use of an account's
/// own fuel. That is a movement out of what is held for the account as
/// fuel (`b` is the beneficiary of where the funds were, type 2), unless
/// it went to the account's own balance, which is the account taking its
/// fuel out; and a movement into the account's fuel out of the balance of
/// the service that holds it (`a`, `b` and `c` are then that service),
/// which is the service giving part of a price back. Four parameters,
/// each the account.
pub const NOT_OWN_FUEL_USE: &str = concat!(
    " AND NOT (from_kind = 2 AND b = ? AND NOT (c = ? AND d = ? AND to_kind = 0))",
    " AND NOT (to_kind = 2 AND d = ? AND from_kind = 0 AND a = c AND b = c)",
);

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

    fn watch_set(watch: Option<Vec<u32>>) -> async_graphql::Result<BTreeSet<u32>> {
        let watch = watch.unwrap_or_default();
        if watch.len() > MAX_IDS {
            return Err(async_graphql::Error::new("at most 100 tokens may be watched"));
        }
        Ok(watch.into_iter().filter(|id| *id != 0).collect())
    }

    /// The head block's number, as of this request: what every read made
    /// while answering it sees.
    fn head_block() -> u32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()
            .and_then(|status| status.head)
            .map_or(0, |head| head.header.blockNum)
    }

    fn read_token(chain: &Chain, id: u32) -> Option<Token> {
        view::read_token(chain, id).map(|info| Token::new(id, &info))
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
            Ok(WalletSnapshot::new(&view::snapshot(&ledger(), user.value, 0, &watch)))
        }

        /// The same for a reader who is not signed in: the system token
        /// and the watched tokens. Public.
        async fn publicView(&self, watch: Option<Vec<u32>>) -> async_graphql::Result<WalletSnapshot> {
            let watch = watch_set(watch)?;
            Ok(WalletSnapshot::new(&view::snapshot(&ledger(), 0, 0, &watch)))
        }

        /// A token's public details.
        async fn token(&self, tokenId: u32) -> Option<Token> {
            read_token(&ledger(), tokenId)
        }

        /// The token a symbol is on, if it is on one. Public.
        async fn tokenBySymbol(&self, symbol: AccountNumber) -> Option<Token> {
            // No symbol is the account number 0, which every token
            // without one has: it finds nothing.
            if symbol.value == 0 {
                return None;
            }
            let row = TokenTable::with_service(tokens2::SERVICE)
                .get_index_by_symbol()
                .range((symbol, 0)..=(symbol, u32::MAX))
                .next()?;
            read_token(&ledger(), row.id)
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

        /// The block this answer was read at: the head block. `history`
        /// is complete up to it and no further. A block's history can be
        /// read once the block is the head, and the event that tells a
        /// page of a movement is sent before that, while its block is
        /// still being built. So a page that was told of a movement in
        /// block N asks for this beside `history`, and asks again while
        /// it is below N.
        async fn headBlock(&self) -> u32 {
            head_block()
        }

        /// The stored history of `user`'s holdings: the events that name
        /// the account, optionally of one token. Edges are in the order
        /// the events happened; `last` and `before` page back from the
        /// newest, and with neither `first` nor `last` the newest 50 are
        /// returned. At most 100 a page. The user only.
        ///
        /// What `user`'s own fuel was used for is left out unless `fuelUse`
        /// is true: on a network that bills, every transaction an account
        /// sends takes its price out of the fuel held for the account,
        /// which is one more movement for each thing the account does,
        /// and one more when the service gives part of a price back.
        /// (Fuel bought or given, and fuel the account takes out, are
        /// always there.)
        async fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            fuelUse: Option<bool>,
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

            // `any_account`: every row that names the user in one of its
            // account columns (a, b, c, d), which the events reader takes
            // from those columns' indexes, merged in row order. An OR of
            // the four is not planned over the indexes at all and reads
            // the whole table. What follows it only filters those rows.
            let mut condition = String::from("any_account = ?");
            let mut params = vec![user.to_string()];
            if let Some(token) = tokenId {
                condition.push_str(&format!(" AND token_id = {token}"));
            }
            if !fuelUse.unwrap_or(false) {
                condition.push_str(crate::NOT_OWN_FUEL_USE);
                params.extend(vec![user.to_string(); 4]);
            }
            EventQuery::new("history.tokens2.activity")
                .condition_with_params(condition, params)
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
        // Nor may a request that came through another app's host (the
        // node's `/proxy/tokens2/...`, gofractally/psibase#2328). It is
        // given to this service as a request to its own host with the
        // session of the app's host, so `user` is the visitor of that app,
        // and it is the app's page that asks. An app reads a user's wallet
        // through this service's plugin, which asks the user first; here
        // it is told what anybody is told.
        let user = (!crate::came_through_another_app(&request)
            && request.host.eq_ignore_ascii_case(&format!("tokens2.{root}")))
        .then_some(user)
        .flatten();

        None.or_else(|| serve_graphql(&request, Query { user }))
            .or_else(|| serve_graphiql(&request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_through_another_apps_host_is_known_by_its_header() {
        let request = |headers: Vec<psibase::HttpHeader>| psibase::HttpRequest {
            host: "tokens2.psibase.io".into(),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: "application/json".into(),
            headers,
            body: Vec::new().into(),
        };
        assert!(!came_through_another_app(&request(vec![])));
        assert!(!came_through_another_app(&request(vec![psibase::HttpHeader::new("Accept", "*/*")])));
        assert!(came_through_another_app(&request(vec![psibase::HttpHeader::new("X-Psibase-Via", "storeapp")])));
        // A header's name is matched whatever its case.
        assert!(came_through_another_app(&request(vec![psibase::HttpHeader::new("x-psibase-via", "storeapp")])));
    }

    #[test]
    fn the_condition_that_leaves_fuel_use_out_takes_four_parameters_and_is_about_fuel() {
        assert_eq!(NOT_OWN_FUEL_USE.matches('?').count(), 4);
        // Type 2 is fuel, and 0 a balance (tokens2_core::kind).
        assert_eq!(tokens2_core::kind::FUEL, 2);
        assert_eq!(tokens2_core::kind::NONE, 0);
        assert!(NOT_OWN_FUEL_USE.contains("from_kind = 2") && NOT_OWN_FUEL_USE.contains("to_kind = 0"));
    }

    #[test]
    fn page_sizes_are_bounded() {
        assert_eq!(page_size(None), None);
        assert_eq!(page_size(Some(10)), Some(10));
        assert_eq!(page_size(Some(100_000)), Some(100));
        assert_eq!(page_size(Some(-1)), Some(0));
    }
}
