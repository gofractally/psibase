//! The nft service's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here: a
//! client's host compiles it against the published schema, and a tool that
//! posts text to `/graphql` is answered by the node's virtual door.

mod events;

#[psibase::service(name = "nft+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use nft::{
        service::NID,
        tables::{
            AutoDebitTable, CreditRecord, CreditTable, Nft, NftStatus, NftTable, UserPending,
            UserPendingTable,
        },
    };
    use psibase::pql::EventConnection;
    use psibase::services::{accounts::Account, http_server};
    use psibase::*;
    use psio::graphql::Connection;

    use crate::events::OwnerChangeEvent;

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct UserDetail {
        account: AccountNumber,
        authService: AccountNumber,
    }

    impl From<Account> for UserDetail {
        fn from(account: Account) -> Self {
            Self {
                account: account.accountNum,
                authService: account.authService,
            }
        }
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct NftDetail {
        id: NID,
        owner: UserDetail,
        issuer: UserDetail,
    }

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;

    /// The state of an NFT's id, as `nftStatus` words it.
    #[derive(Copy, Clone, Eq, PartialEq)]
    enum NftLife {
        Available,
        Burned,
        Active,
    }

    impl NftLife {
        fn word(self) -> String {
            match self {
                NftLife::Available => "available",
                NftLife::Burned => "burned",
                NftLife::Active => "active",
            }
            .to_string()
        }
    }

    #[derive(psio::GraphqlObject)]
    struct NftStatusView {
        /// `available`, `burned` or `active`.
        state: String,
        nftDetail: Option<NftDetail>,
    }

    /// An NFT an account owns.
    #[derive(psio::GraphqlObject)]
    struct OwnedView {
        nftId: NID,
        /// The account that minted it.
        issuer: AccountNumber,
    }

    /// An offer of an NFT that has not been accepted or taken back.
    #[derive(psio::GraphqlObject)]
    struct OfferView {
        nftId: NID,
        /// The account that minted the NFT.
        issuer: AccountNumber,
        creditor: AccountNumber,
        debitor: AccountNumber,
    }

    /// Everything one account may see of the nft service, for a page that
    /// then keeps it current from the events the account is sent
    /// (`nft_core::ui::NftUi`).
    #[derive(psio::GraphqlObject)]
    struct AccountView {
        /// The NFTs the account owns, including ones it has on offer.
        owned: Vec<OwnedView>,
        /// Offers the account is either side of.
        offers: Vec<OfferView>,
        /// The issuers whose NFTs the account accepts at once when one is
        /// sent to it with `transfer`. An issuer not listed: its NFTs
        /// wait until the account accepts them.
        autoAccept: Vec<AccountNumber>,
        /// Whether the account has more of any of the three than is
        /// here: each list holds at most 1000.
        more: bool,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn nft_detail(&self, nft: &Nft) -> NftDetail {
            use psibase::services::accounts::Wrapper as Accounts;

            NftDetail {
                id: nft.id,
                issuer: Accounts::call().getAccount(nft.issuer).unwrap().into(),
                owner: Accounts::call().getAccount(nft.owner).unwrap().into(),
            }
        }

        fn check_user_auth(&self, user: AccountNumber) -> Answer<()> {
            if self.user != Some(user) {
                return Err(format!(
                    "permission denied: '{}' must authorize your app to make this query. Send it through `nft:plugin/authorized::graphql`.",
                    user
                ));
            }
            Ok(())
        }
    }

    // The query root, on psio's engine alone: each method is a field
    // (named in camelCase), its parameters the field's arguments, an `Err`
    // the field's error.
    #[psio::graphql_object]
    impl Query {
        /// Paginated history of ownership changes for `account`.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        fn ownerChanges(
            &self,
            account: AccountNumber,
            nft_id: Option<NID>,
            counter_party: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<EventConnection<OwnerChangeEvent>> {
            self.check_user_auth(account)?;

            let mut conditions = vec!["account = ?".to_string()];
            let mut params = vec![account.to_string()];
            if let Some(nft_id) = nft_id {
                conditions.push("nftId = ?".to_string());
                params.push(nft_id.to_string());
            }
            if let Some(counter_party) = counter_party {
                conditions.push("counter_party = ?".to_string());
                params.push(counter_party.to_string());
            }

            EventQuery::new("history.nft.ownerChange")
                .condition_with_params(conditions.join(" AND "), params)
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
        }

        /// What `user` owns, the offers to and from `user`, and `user`'s
        /// choices: the start of a live view. At most 1000 of each; an
        /// account with more pages through `nfts`, `userCredits` and
        /// `userDebits`. The account itself only.
        fn accountView(&self, user: AccountNumber) -> Answer<AccountView> {
            self.check_user_auth(user)?;
            const MOST: usize = 1000;
            let service = psibase::services::nft::SERVICE;
            let lo = AccountNumber::new(0);
            let hi = AccountNumber::new(u64::MAX);
            let nfts = NftTable::with_service(service);
            // (One more than is answered is asked for: whether a list was
            // cut is said, not guessed from its length.)
            let mut owned: Vec<OwnedView> = nfts
                .get_index_by_owner()
                .range((user, lo, 0)..=(user, hi, NID::MAX))
                .take(MOST + 1)
                .map(|nft| OwnedView {
                    nftId: nft.id,
                    issuer: nft.issuer,
                })
                .collect();
            let credits = CreditTable::with_service(service);
            let offer = |c: CreditRecord| OfferView {
                nftId: c.nftId,
                // (An offered NFT exists: an offer goes with its NFT.)
                issuer: nfts
                    .get_index_pk()
                    .get(&c.nftId)
                    .map_or(lo, |nft| nft.issuer),
                creditor: c.creditor,
                debitor: c.debitor,
            };
            let mut made: Vec<OfferView> = credits
                .get_index_by_creditor()
                .range((user, 0)..=(user, NID::MAX))
                .take(MOST + 1)
                .map(offer)
                .collect();
            let mut received: Vec<OfferView> = credits
                .get_index_by_debitor()
                .range((user, 0)..=(user, NID::MAX))
                .take(MOST + 1)
                .map(offer)
                .collect();
            let mut autoAccept: Vec<AccountNumber> = AutoDebitTable::with_service(service)
                .get_index_pk()
                .range((user, lo)..=(user, hi))
                .take(MOST + 1)
                .map(|row| row.issuer)
                .collect();
            let more = owned.len() > MOST
                || made.len() > MOST
                || received.len() > MOST
                || autoAccept.len() > MOST;
            owned.truncate(MOST);
            made.truncate(MOST);
            received.truncate(MOST);
            autoAccept.truncate(MOST);
            made.append(&mut received);
            Ok(AccountView {
                owned,
                offers: made,
                autoAccept,
                more,
            })
        }

        /// A list of NFTs: those `user` owns, those `issuer` minted, or
        /// those of `issuer` that `user` owns.
        ///
        /// Listing is not open to everybody. What an account owns is
        /// listed for that account, what an issuer minted (and so who
        /// holds each) for that issuer, and both together for either of
        /// the two; with neither argument, which would be every NFT there
        /// is, for nobody. One NFT is looked up by its id by anybody
        /// (`nftDetails`, `nftStatus`).
        fn nfts(
            &self,
            issuer: Option<AccountNumber>,
            user: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<Nft>> {
            if !crate::may_list(self.user, issuer, user) {
                return Err(
                    "permission denied: an account's NFTs are listed for that account and an issuer's for that issuer; look one NFT up by its id with `nftDetails`. Send a listing through `nft:plugin/authorized::graphql`.".into(),
                );
            }
            let table = NftTable::with_service(psibase::services::nft::SERVICE);
            match (issuer, user) {
                (None, None) => TableQuery::subindex::<NID>(table.get_index_pk(), &())
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .pql(),
                (Some(issuer), None) => TableQuery::subindex::<(AccountNumber, NID)>(
                    table.get_index_by_issuer(),
                    &(issuer),
                )
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql(),
                (None, Some(user)) => TableQuery::subindex::<(AccountNumber, NID)>(
                    table.get_index_by_owner(),
                    &(user),
                )
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql(),
                (Some(issuer), Some(user)) => {
                    TableQuery::subindex::<NID>(table.get_index_by_issuer(), &(issuer, user))
                        .first(first)
                        .last(last)
                        .before(before)
                        .after(after)
                        .pql()
                }
            }
        }

        /// Pending NFT credits/debits for `user`.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        fn user_pending(
            &self,
            user: AccountNumber,
            nft_id: Option<NID>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<UserPending>> {
            self.check_user_auth(user)?;

            if let Some(nft_id) = nft_id {
                // `(user, nft_id)` is the whole primary key: the subindex
                // below holds that one row or none. Asked forwards and
                // without a cursor, the answer is that row, fetched by its
                // key, as the only edge of a connection with no page on
                // either side: what the range query below gives, for one
                // read in place of four range calls. A request with a cursor
                // or with `last` keeps the range query: its answer depends
                // on the cursor's bytes, and on how the library pages
                // backwards.
                if before.is_none() && after.is_none() && last.is_none() {
                    let index = UserPendingTable::with_service(psibase::services::nft::SERVICE)
                        .get_index_pk();
                    if first.is_some_and(|first| first < 0) {
                        return Err("The \"first\" parameter must be a non-negative number".into());
                    }
                    // `first: 0` asks for no rows
                    let row = (first != Some(0))
                        .then(|| index.get(&(user, nft_id)))
                        .flatten()
                        .map(|row| {
                            let mut key = index.prefix.clone();
                            key.extend_from_slice(&psio::to_key(&(user, nft_id)));
                            // A cursor is the key of the row, in hex.
                            (psio::to_hex(&key), row)
                        });
                    return Ok(Connection::new(row, false, false));
                }
                TableQuery::subindex::<NID>(
                    UserPendingTable::with_service(psibase::services::nft::SERVICE).get_index_pk(),
                    &(user, nft_id),
                )
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
            } else {
                TableQuery::subindex::<NID>(
                    UserPendingTable::with_service(psibase::services::nft::SERVICE).get_index_pk(),
                    &(user),
                )
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
            }
        }

        /// First id at or after `begin` that `mint` can create. The search wraps, and never returns 0.
        fn firstAvailableId(&self, begin: u32) -> u32 {
            Nft::first_available_id(begin)
        }

        fn nftDetails(&self, nftId: NID) -> Option<NftDetail> {
            match Nft::status(nftId) {
                NftStatus::Active(nft) => Some(self.nft_detail(&nft)),
                NftStatus::Available | NftStatus::Burned => None,
            }
        }

        /// `available` when `nftId` was never minted, `burned` after burn, `active` while it exists.
        fn nftStatus(&self, nftId: NID) -> NftStatusView {
            match Nft::status(nftId) {
                NftStatus::Available => NftStatusView {
                    state: NftLife::Available.word(),
                    nftDetail: None,
                },
                NftStatus::Burned => NftStatusView {
                    state: NftLife::Burned.word(),
                    nftDetail: None,
                },
                NftStatus::Active(nft) => NftStatusView {
                    state: NftLife::Active.word(),
                    nftDetail: Some(self.nft_detail(&nft)),
                },
            }
        }

        /// NFTs `user` has credited and not yet debited or uncredited.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        fn userCredits(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<CreditRecord>> {
            self.check_user_auth(user)?;

            TableQuery::subindex::<NID>(
                CreditTable::with_service(psibase::services::nft::SERVICE).get_index_by_creditor(),
                &(user),
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .pql()
        }

        /// NFTs credited to `user` that have not yet been debited or uncredited.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        fn userDebits(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<CreditRecord>> {
            self.check_user_auth(user)?;

            TableQuery::subindex::<NID>(
                CreditTable::with_service(psibase::services::nft::SERVICE).get_index_by_debitor(),
                &(user),
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .pql()
        }
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: nft::serveSys only callable by 'http-server'",
        );

        // A registered server may be reused by another account: a session
        // for that account's host must not open the private queries here.
        // Nor may a request that came through another app's host (the
        // node's `/proxy/nft/...`, gofractally/psibase#2328): it arrives
        // as a request to this service's own host with the session of the
        // app's host, so `user` is that app's visitor and it is the app's
        // page that asks. An app reads what is an account's through this
        // service's plugin, which asks the user first.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let own_host = format!("{}.{root}", psibase::services::nft::SERVICE);
        let user = (!crate::came_through_another_app(&request)
            && request.host.eq_ignore_ascii_case(&own_host))
        .then_some(user)
        .flatten();

        // `POST /pql` and `GET /pql-schema`: the whole of what is served.
        serve_pql(&request, &Query { user })
    }
}

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
/// The node strips it from every request that did not come that way.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request
        .headers
        .iter()
        .any(|header| header.matches(VIA_HEADER))
}

/// Whether `asker` may be given a list of NFTs narrowed to those `issuer`
/// minted, those `owner` holds, or both.
///
/// Looking one NFT up by its id is open to everybody; a list is an answer
/// to "what does this account hold" or "who holds what this issuer made",
/// and is given to the account it is about: the owner for what they own,
/// the issuer for what it minted, either for both together. Every NFT
/// there is, is listed for nobody. (This is the one place that decides,
/// so that more can be allowed here later: an issuer's NFTs minted as
/// listable, an explorer the node's operator names.)
pub fn may_list(
    asker: Option<psibase::AccountNumber>,
    issuer: Option<psibase::AccountNumber>,
    owner: Option<psibase::AccountNumber>,
) -> bool {
    let Some(asker) = asker else {
        return false;
    };
    match (issuer, owner) {
        (None, None) => false,
        (Some(issuer), None) => asker == issuer,
        (None, Some(owner)) => asker == owner,
        (Some(issuer), Some(owner)) => asker == issuer || asker == owner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{account, AccountNumber, HttpHeader, HttpRequest};

    #[test]
    fn a_list_is_given_to_the_account_it_is_about_and_to_nobody_else() {
        let (alice, bob, maker) = (account!("alice"), account!("bob"), account!("maker"));
        let (a, b, m) = (Some(alice), Some(bob), Some(maker));
        // What an account owns: that account.
        assert!(may_list(a, None, a));
        assert!(!may_list(b, None, a));
        assert!(!may_list(m, None, a));
        // What an issuer minted, and who holds it: that issuer.
        assert!(may_list(m, m, None));
        assert!(!may_list(a, m, None));
        // An issuer's NFTs that an account owns: either of the two.
        assert!(may_list(a, m, a));
        assert!(may_list(m, m, a));
        assert!(!may_list(b, m, a));
        // Every NFT there is: nobody, whoever asks.
        for asker in [None, a, m] {
            assert!(!may_list(asker, None, None));
        }
        // Nobody signed in: nothing.
        for (issuer, owner) in [(m, None), (None, a), (m, a)] {
            assert!(!may_list(None, issuer, owner));
        }
        let _: AccountNumber = alice;
    }

    #[test]
    fn a_request_through_another_apps_host_is_known_by_its_header() {
        let request = |headers: Vec<HttpHeader>| HttpRequest {
            host: "nft.psibase.io".into(),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: "application/json".into(),
            headers,
            body: Vec::new().into(),
        };
        assert!(!came_through_another_app(&request(vec![])));
        assert!(came_through_another_app(&request(vec![HttpHeader::new(
            "X-Psibase-Via",
            "storeapp"
        )])));
        assert!(came_through_another_app(&request(vec![HttpHeader::new(
            "x-psibase-via",
            "storeapp"
        )])));
    }
}
