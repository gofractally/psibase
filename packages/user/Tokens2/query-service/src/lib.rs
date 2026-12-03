//! The token ledger's queries.
//!
//! An account's wallet is four lists, each a root field and each a
//! connection read a page at a time in the order of its key: `holdings`
//! (the account's record for each token), `heldForMe` (escrows with rows
//! of their own), `waitingForMe` and `waitingFromMe` (transfers that
//! wait). A page's plugin asks for the first page of each in one query,
//! builds a `tokens2_core::view::View` from the answer and keeps it
//! current by applying the service's events. No list has a count: that
//! would be a read of all of it; `pageInfo.hasNextPage` says there is
//! more.
//!
//! Amounts are the stored integers, written as decimal digits in a
//! string because a JSON number cannot hold a u64; the plugin formats
//! them with the token's precision.

pub mod pages;
mod types;

/// The most ids one query takes, and the most rows one list returns.
pub const MAX_IDS: usize = 100;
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

/// The condition for the activity of ONE address (trustee, beneficiary,
/// type, tag) in one token. `any_address` is a column group the token
/// service's package declares with the events service at install: the rows
/// that have these four values on the side funds left OR on the side they
/// are at now, read from an index of each side, merged in row order. The
/// token is written into the text by the caller (a number).
pub const ONE_ADDRESS: &str =
    "any_address_0 = ? AND any_address_1 = ? AND any_address_2 = ? AND any_address_3 = ?";

/// The one address whose activity is asked for, if one is: (trustee,
/// beneficiary, type, tag). `user`, whose session asks, is one of the
/// address's two accounts: the one that is not named. Nothing named is no
/// address (the whole history of the account).
///
/// An address's activity is its trustee's and its beneficiary's to read,
/// as its amount is: both are party to every movement of it.
pub fn one_address(
    user: psibase::AccountNumber,
    trustee: Option<psibase::AccountNumber>,
    beneficiary: Option<psibase::AccountNumber>,
    kind: Option<u8>,
    tag: Option<&str>,
) -> Result<Option<(psibase::AccountNumber, psibase::AccountNumber, u8, String)>, &'static str> {
    if trustee.is_none() && beneficiary.is_none() && kind.is_none() && tag.is_none() {
        return Ok(None);
    }
    let trustee = trustee.unwrap_or(user);
    let beneficiary = beneficiary.unwrap_or(user);
    if trustee != user && beneficiary != user {
        return Err("permission denied: an account's activity is told to its trustee and to its beneficiary; `user` has to be one of the two");
    }
    let tag = tag.unwrap_or("");
    if !(tag.is_empty() || (tag.len() == 32 && tag.bytes().all(|b| b.is_ascii_hexdigit()))) {
        return Err("a tag is empty or 32 hex digits");
    }
    Ok(Some((trustee, beneficiary, kind.unwrap_or(tokens2_core::kind::NONE), tag.to_ascii_lowercase())))
}

/// A page size as asked for, held to what one query may return.
pub fn page_size(asked: Option<i32>) -> Option<i32> {
    asked.map(|n| n.clamp(0, MAX_IDS as i32))
}

#[psibase::service(name = "tokens2+1")]
#[allow(non_snake_case)]
mod service {
    use crate::pages::{self, connection, cursor};
    use crate::types::{Activity, Escrow, Holding, OwnedToken, Token};
    use crate::{page_size, DEFAULT_PAGE, MAX_IDS};
    use async_graphql::connection::Connection;
    use async_graphql::*;
    use core::ops::Bound;
    use psibase::services::http_server;
    use psibase::*;
    use tokens2::chain::Chain;
    use tokens2::tables::tables::TokenTable;
    use tokens2_core::kind;
    use tokens2_core::ledger::{Addr, Ledger, LedgerRead};
    use tokens2_core::view;

    fn ledger() -> Chain {
        Chain::reader(tokens2::SERVICE)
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

    // Both engines read this one block: async-graphql for a query sent as
    // text (`/graphql`), psio for one sent as pql (`/pql`). psio's
    // attribute is outermost, since it reads the block as written.
    #[psio::graphql_object]
    #[Object]
    impl Query {
        /// `user`'s record for each token it has anything in or has said
        /// something about, by the token's number: what it can spend, the
        /// totals it holds for others and that are held for it, its state
        /// for the token, and the escrows kept in the record. The user
        /// only.
        ///
        /// This and the three lists below are the start of a live view:
        /// asked together in one query they are read at one block, which
        /// whoever runs the query knows (the node's event socket says,
        /// with the answer, and sends the events of the blocks after
        /// it). Each is in the order of its key and can be asked for in
        /// no other; a cursor is a row's key.
        async fn holdings(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, Holding>> {
            self.check_user_auth(user)?;
            let (after, before) =
                (cursor(&after, pages::token_from_cursor)?, cursor(&before, pages::token_from_cursor)?);
            let slice = pages::slice(first, last, after, before, (Bound::Unbounded, Bound::Unbounded))?;
            let rows = ledger().records_of(user.value, &slice);
            Ok(connection(rows, slice.from_end, after.is_some(), before.is_some(), pages::token_cursor, |token, record| {
                Holding::new(token, &record)
            }))
        }

        /// `user`'s record for one token, looked up by its key; null if
        /// it has none. The user only.
        async fn holding(&self, user: AccountNumber, tokenId: u32) -> async_graphql::Result<Option<Holding>> {
            self.check_user_auth(user)?;
            Ok(ledger().record(user.value, tokenId).map(|record| Holding::new(tokenId, &record)))
        }

        /// The escrows with rows of their own that are held for `user`
        /// (those it may not withdraw from, and those with a tag), other
        /// than transfers that wait: by token, trustee, type, tag. With
        /// `tokenId`, that token's only; with `trustee` as well, only
        /// those that trustee holds (the user's own pockets are the
        /// ones it holds for itself). `trustee` needs `tokenId`: the
        /// list is in the order of the tokens, so one trustee's escrows
        /// are together only within a token. The user only.
        async fn heldForMe(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            trustee: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, Escrow>> {
            self.check_user_auth(user)?;
            let (after, before) =
                (cursor(&after, pages::held_from_cursor)?, cursor(&before, pages::held_from_cursor)?);
            let within = match (tokenId, trustee.map(|trustee| trustee.value)) {
                // From after the last key a lower account could have (an
                // account's number is never 0) to this trustee's last.
                (Some(token), Some(trustee)) => (
                    Bound::Excluded((token, trustee.saturating_sub(1), u8::MAX, u128::MAX)),
                    Bound::Included((token, trustee, u8::MAX, u128::MAX)),
                ),
                (Some(token), None) => (
                    Bound::Included((token, 0, 0, 0)),
                    Bound::Included((token, u64::MAX, u8::MAX, u128::MAX)),
                ),
                (None, Some(_)) => return Err(async_graphql::Error::new("`trustee` needs `tokenId`")),
                (None, None) => (Bound::Unbounded, Bound::Unbounded),
            };
            let slice = pages::slice(first, last, after, before, within)?;
            let rows = ledger().held_for(user.value, &slice);
            Ok(connection(
                rows,
                slice.from_end,
                after.is_some(),
                before.is_some(),
                pages::held_cursor,
                |(token, trustee, kind, tag), row| Escrow::new(token, &Addr::tagged(trustee, user.value, kind, tag), &row),
            ))
        }

        /// One escrow, by its address: what `trustee` holds for
        /// `beneficiary` of a token under a type and a tag (the tag
        /// empty, or 32 hex digits). Nothing if there is none. For its
        /// trustee, its beneficiary and whoever controls the token, as
        /// the service's own `getEscrow`; anybody else is refused. One
        /// read by key (two for one without a tag, which may be kept in
        /// its beneficiary's record).
        async fn escrow(
            &self,
            tokenId: u32,
            trustee: AccountNumber,
            beneficiary: AccountNumber,
            kind: u8,
            tag: String,
        ) -> async_graphql::Result<Option<Escrow>> {
            let tag = tokens2::tag_value(&tag).ok_or_else(|| async_graphql::Error::new("a tag is empty or 32 hex digits"))?;
            let addr = Addr::tagged(trustee.value, beneficiary.value, kind, tag);
            if addr.is_own() || (tag != 0 && kind == kind::NONE) {
                return Err(async_graphql::Error::new("not an escrow's address"));
            }
            let chain = ledger();
            let asker = self.user.map(|user| user.value);
            // Who controls a token has it in its own list, not as an offer.
            let controls = |account: u64| {
                let exactly = tokens2_core::ledger::Slice {
                    from: Bound::Included(tokenId),
                    to: Bound::Included(tokenId),
                    limit: 1,
                    from_end: false,
                };
                chain.owned_of(account, &exactly).rows.first().is_some_and(|(_, offered)| !offered)
            };
            if !asker.is_some_and(|asker| asker == addr.trustee || asker == addr.beneficiary || controls(asker)) {
                return Err(async_graphql::Error::new(
                    "permission denied: an escrow is read by its trustee, its beneficiary and the token's owner",
                ));
            }
            Ok(chain.escrow(tokenId, &addr).map(|row| Escrow::new(tokenId, &addr, &row)))
        }

        /// What `account` offers, as a trustee, for a type of escrow in
        /// a token: the settings (`tokens2_core::setting` bits) an escrow
        /// of that type opens with when somebody deposits with it, or
        /// nothing if it takes none of that type. Public, as the
        /// service's own `getOffer`: an offer is made to everybody. One
        /// read by key.
        async fn offer(&self, tokenId: u32, account: AccountNumber, kind: u8) -> Option<u8> {
            ledger().record(account.value, tokenId).and_then(|record| record.offer(kind))
        }

        /// The transfers that wait for `user` to accept them: by token,
        /// sender, tag. With `tokenId`, that token's only. The user only.
        async fn waitingForMe(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, Escrow>> {
            self.check_user_auth(user)?;
            let (after, before) =
                (cursor(&after, pages::wait_from_cursor)?, cursor(&before, pages::wait_from_cursor)?);
            let within = match tokenId {
                Some(token) => (Bound::Included((token, 0, 0)), Bound::Included((token, u64::MAX, u128::MAX))),
                None => (Bound::Unbounded, Bound::Unbounded),
            };
            let slice = pages::slice(first, last, after, before, within)?;
            let rows = ledger().waiting_for(user.value, &slice);
            Ok(connection(
                rows,
                slice.from_end,
                after.is_some(),
                before.is_some(),
                pages::wait_cursor,
                |(token, trustee, tag), row| {
                    Escrow::new(token, &Addr::tagged(trustee, user.value, kind::PENDING, tag), &row)
                },
            ))
        }

        /// The transfers `user` sent to others that still wait: by
        /// token, receiver, tag. With `tokenId`, that token's only. The
        /// user only.
        async fn waitingFromMe(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, Escrow>> {
            self.check_user_auth(user)?;
            let (after, before) =
                (cursor(&after, pages::wait_from_cursor)?, cursor(&before, pages::wait_from_cursor)?);
            let within = match tokenId {
                Some(token) => (Bound::Included((token, 0, 0)), Bound::Included((token, u64::MAX, u128::MAX))),
                None => (Bound::Unbounded, Bound::Unbounded),
            };
            let slice = pages::slice(first, last, after, before, within)?;
            let rows = ledger().waiting_from(user.value, &slice);
            Ok(connection(
                rows,
                slice.from_end,
                after.is_some(),
                before.is_some(),
                pages::wait_cursor,
                |(token, beneficiary, tag), row| {
                    Escrow::new(token, &Addr::tagged(user.value, beneficiary, kind::PENDING, tag), &row)
                },
            ))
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

        /// The tokens `user` controls, and those whose control has been
        /// offered to `user` and waits to be taken (`ownershipPending`):
        /// a token `user` has just created, or one its owner is handing
        /// over. A connection, by the token's number; a cursor is that
        /// number. The user only: what an account controls is listed for
        /// that account and nobody else.
        ///
        /// Read from the account's own records, which this service keeps
        /// as the `nft` service tells it of each movement of a token's
        /// NFT: nothing is searched and `nft` is not asked.
        async fn ownedTokens(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, OwnedToken>> {
            self.check_user_auth(user)?;
            let (after, before) =
                (cursor(&after, pages::token_from_cursor)?, cursor(&before, pages::token_from_cursor)?);
            let slice = pages::slice(first, last, after, before, (Bound::Unbounded, Bound::Unbounded))?;
            let chain = ledger();
            let rows = chain.owned_of(user.value, &slice);
            // A token in the list that is no longer a token (none is ever
            // removed today) would be left out of the page, not fail it.
            let (previous, next) =
                if slice.from_end { (rows.more, before.is_some()) } else { (after.is_some(), rows.more) };
            let mut answer = Connection::new(previous, next);
            answer.edges.extend(rows.rows.into_iter().filter_map(|(id, ownership_pending)| {
                let token = read_token(&chain, id)?;
                Some(async_graphql::connection::Edge::new(pages::token_cursor(&id), OwnedToken { token, ownership_pending }))
            }));
            Ok(answer)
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
        ///
        /// ONE ACCOUNT'S ACTIVITY. With any of `trustee`, `beneficiary`,
        /// `kind`, `tag`, the answer is the movements in and out of that
        /// one address of the token `tokenId` (which is then required):
        /// what `trustee` holds for `beneficiary` under the type `kind`
        /// and the tag `tag` (empty, or 32 hex digits). `user` is one of
        /// the two accounts and need not be named again: for what an app
        /// holds for the user, `trustee` and `kind`; for the user's own
        /// balance, `kind: 0`; for an account the user named, `kind` and
        /// `tag`; and a trustee asks with itself as `user` and the
        /// `beneficiary`. It is read from an index of addresses, never by
        /// going through the account's other movements; while that index
        /// is being built the answer is a refusal that says so.
        #[pql(skip)]
        async fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            fuelUse: Option<bool>,
            trustee: Option<AccountNumber>,
            beneficiary: Option<AccountNumber>,
            kind: Option<u8>,
            tag: Option<String>,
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

            if let Some((trustee, beneficiary, kind, tag)) =
                crate::one_address(user, trustee, beneficiary, kind, tag.as_deref()).map_err(async_graphql::Error::new)?
            {
                let Some(token) = tokenId else {
                    return Err(async_graphql::Error::new("an account's activity is of one token: give `tokenId`"));
                };
                return EventQuery::new("history.tokens2.activity")
                    .condition_with_params(
                        format!("{} AND token_id = {token}", crate::ONE_ADDRESS),
                        vec![trustee.to_string(), beneficiary.to_string(), kind.to_string(), tag],
                    )
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .query();
            }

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

        // One root for both doors: who is asking is decided once, above.
        let root = Query { user };
        None.or_else(|| serve_pql(&request, &root))
            .or_else(|| serve_graphql(&request, root))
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
    fn one_address_is_the_users_own_or_one_it_is_party_to() {
        let (alice, bob, exchange) = (psibase::account!("alice"), psibase::account!("bob"), psibase::account!("exchange"));
        let tag = "736176696e6773000000000000000000";
        // Nothing named: the whole history, no address.
        assert_eq!(one_address(alice, None, None, None, None), Ok(None));
        // Her own balance, an account she named, and what an app holds for her.
        assert_eq!(one_address(alice, None, None, Some(0), None), Ok(Some((alice, alice, 0, String::new()))));
        assert_eq!(one_address(alice, None, None, Some(16), Some(tag)), Ok(Some((alice, alice, 16, tag.to_string()))));
        assert_eq!(one_address(alice, Some(exchange), None, Some(16), None), Ok(Some((exchange, alice, 16, String::new()))));
        // A trustee asks about what it holds for one beneficiary.
        assert_eq!(one_address(exchange, None, Some(alice), Some(16), None), Ok(Some((exchange, alice, 16, String::new()))));
        // Not about an address the asker is no party to.
        assert!(one_address(bob, Some(exchange), Some(alice), Some(16), None).unwrap_err().starts_with("permission denied"));
        // A tag is written one way, whatever case it was asked in.
        assert_eq!(one_address(alice, None, None, Some(16), Some(&tag.to_uppercase())).unwrap().unwrap().3, tag);
        assert!(one_address(alice, None, None, Some(16), Some("savings")).is_err());
        assert_eq!(ONE_ADDRESS.matches('?').count(), 4);
    }

    #[test]
    fn page_sizes_are_bounded() {
        assert_eq!(page_size(None), None);
        assert_eq!(page_size(Some(10)), Some(10));
        assert_eq!(page_size(Some(100_000)), Some(100));
        assert_eq!(page_size(Some(-1)), Some(0));
    }
}
