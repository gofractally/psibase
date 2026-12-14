mod events;

#[psibase::service(name = "nft+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::{connection::Connection, *};
    use nft::{
        service::NID,
        tables::{
            CreditRecord, CreditTable, Nft, NftHolder, NftStatus, NftTable,
            UserPending, UserPendingTable,
        },
    };
    use psibase::services::{accounts::Account, http_server};
    use psibase::*;

    use crate::events::OwnerChangeEvent;

    #[derive(Debug, Clone, SimpleObject, psio::GraphqlObject, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText)]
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

    #[derive(Debug, Clone, SimpleObject, psio::GraphqlObject, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText)]
    struct NftDetail {
        id: NID,
        owner: UserDetail,
        issuer: UserDetail,
    }

    // Described to both GraphQL layers: async-graphql's `Enum`, and a PSIO
    // enum (one byte on the wire, the same names as text) for pql.
    #[derive(
        Enum, Copy, Clone, Eq, PartialEq, Debug,
        psio::JsonText, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema,
    )]
    #[repr(u8)]
    enum NftLife {
        #[graphql(name = "available")]
        #[psio(name = "available")]
        Available = 0,
        #[graphql(name = "burned")]
        #[psio(name = "burned")]
        Burned = 1,
        #[graphql(name = "active")]
        #[psio(name = "active")]
        Active = 2,
    }
    psio::graphql_scalar!(NftLife);

    #[derive(SimpleObject, psio::GraphqlObject)]
    struct NftStatusView {
        state: NftLife,
        nftDetail: Option<NftDetail>,
    }

    /// An offer of an NFT that has not been accepted or taken back.
    #[derive(SimpleObject, psio::GraphqlObject)]
    struct OfferView {
        nftId: NID,
        creditor: AccountNumber,
        debitor: AccountNumber,
    }

    /// Everything one account may see of the nft service, for a page that
    /// then keeps it current from the events the account is sent
    /// (`nft::events::View`).
    #[derive(SimpleObject, psio::GraphqlObject)]
    struct AccountView {
        /// The NFTs the account owns, including ones it has on offer.
        owned: Vec<NID>,
        /// Offers the account is either side of.
        offers: Vec<OfferView>,
        /// The account's stored choice about accepting offers at once;
        /// null means the default applies.
        autoAccept: Option<bool>,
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

        fn check_user_auth(&self, user: AccountNumber) -> async_graphql::Result<()> {
            if self.user != Some(user) {
                return Err(async_graphql::Error::new(format!(
                    "permission denied: '{}' must authorize your app to make this query. Send it through `nft:plugin/authorized::graphql`.",
                    user
                )));
            }
            Ok(())
        }
    }

    // The two GraphQL layers describe the same types, fields and arguments.
    #[cfg(test)]
    #[test]
    fn pql_agrees_with_graphql() {
        psibase::pql_agrees_with_graphql::<Query>().unwrap();
    }

    #[psio::graphql_object]
    #[Object]
    impl Query {
        /// Paginated history of ownership changes for `account`.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        async fn ownerChanges(
            &self,
            account: AccountNumber,
            nft_id: Option<NID>,
            counter_party: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<OwnerChangeEvent>> {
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
                .query()
        }

        /// What `user` owns, the offers to and from `user`, and `user`'s
        /// setting: the start of a live view. At most 1000 of each; an
        /// account with more pages through `nfts`, `userCredits` and
        /// `userDebits`. The account itself only.
        async fn accountView(&self, user: AccountNumber) -> async_graphql::Result<AccountView> {
            self.check_user_auth(user)?;
            const MOST: usize = 1000;
            let service = psibase::services::nft::SERVICE;
            let lo = AccountNumber::new(0);
            let hi = AccountNumber::new(u64::MAX);
            let owned = NftTable::with_service(service)
                .get_index_by_owner()
                .range((user, lo, 0)..=(user, hi, NID::MAX))
                .take(MOST)
                .map(|nft| nft.id)
                .collect();
            let credits = CreditTable::with_service(service);
            let by_creditor = credits.get_index_by_creditor();
            let by_debitor = credits.get_index_by_debitor();
            let offers = by_creditor
                .range((user, 0)..=(user, NID::MAX))
                .take(MOST)
                .chain(by_debitor.range((user, 0)..=(user, NID::MAX)).take(MOST))
                .map(|c| OfferView { nftId: c.nftId, creditor: c.creditor, debitor: c.debitor })
                .collect();
            let autoAccept = nft::tables::NftHolderTable::with_service(service)
                .get_index_pk()
                .get(&user)
                .map(|holder| holder.autodebit);
            Ok(AccountView { owned, offers, autoAccept })
        }

        /// NFTs filtered by issuer, holder, or both.
        ///
        /// With neither argument, lists every NFT.
        async fn nfts(
            &self,
            issuer: Option<AccountNumber>,
            user: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Nft>> {
            let table = NftTable::with_service(psibase::services::nft::SERVICE);
            match (issuer, user) {
                (None, None) => {
                    TableQuery::subindex::<NID>(table.get_index_pk(), &())
                        .first(first)
                        .last(last)
                        .before(before)
                        .after(after)
                        .query()
                        .await
                }
                (Some(issuer), None) => {
                    TableQuery::subindex::<(AccountNumber, NID)>(
                        table.get_index_by_issuer(),
                        &(issuer),
                    )
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .query()
                    .await
                }
                (None, Some(user)) => {
                    TableQuery::subindex::<(AccountNumber, NID)>(
                        table.get_index_by_owner(),
                        &(user),
                    )
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .query()
                    .await
                }
                (Some(issuer), Some(user)) => {
                    TableQuery::subindex::<NID>(table.get_index_by_issuer(), &(issuer, user))
                        .first(first)
                        .last(last)
                        .before(before)
                        .after(after)
                        .query()
                        .await
                }
            }
        }

        /// Current NFT holder settings for `user` (no history).
        async fn userConf(&self, user: AccountNumber) -> NftHolder {
            NftHolder::get_or_new(user)
        }

        /// Pending NFT credits/debits for `user`.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        async fn user_pending(
            &self,
            user: AccountNumber,
            nft_id: Option<NID>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, UserPending>> {
            self.check_user_auth(user)?;

            if let Some(nft_id) = nft_id {
                TableQuery::subindex::<NID>(
                    UserPendingTable::with_service(psibase::services::nft::SERVICE).get_index_pk(),
                    &(user, nft_id),
                )
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .await
            } else {
                TableQuery::subindex::<NID>(
                    UserPendingTable::with_service(psibase::services::nft::SERVICE).get_index_pk(),
                    &(user),
                )
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
                .await
            }
        }

        /// First id at or after `begin` that `mint` can create. The search wraps, and never returns 0.
        async fn firstAvailableId(&self, begin: u32) -> u32 {
            Nft::first_available_id(begin)
        }

        async fn nftDetails(&self, nftId: NID) -> Option<NftDetail> {
            match Nft::status(nftId) {
                NftStatus::Active(nft) => Some(self.nft_detail(&nft)),
                NftStatus::Available | NftStatus::Burned => None,
            }
        }

        /// `available` when `nftId` was never minted, `burned` after burn, `active` while it exists.
        async fn nftStatus(&self, nftId: NID) -> NftStatusView {
            match Nft::status(nftId) {
                NftStatus::Available => NftStatusView {
                    state: NftLife::Available,
                    nftDetail: None,
                },
                NftStatus::Burned => NftStatusView {
                    state: NftLife::Burned,
                    nftDetail: None,
                },
                NftStatus::Active(nft) => NftStatusView {
                    state: NftLife::Active,
                    nftDetail: Some(self.nft_detail(&nft)),
                },
            }
        }

        /// NFTs `user` has credited and not yet debited or uncredited.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        async fn userCredits(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, CreditRecord>> {
            self.check_user_auth(user)?;

            TableQuery::subindex::<NID>(
                CreditTable::with_service(psibase::services::nft::SERVICE).get_index_by_creditor(),
                &(user),
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }

        /// NFTs credited to `user` that have not yet been debited or uncredited.
        ///
        /// Requires the queried account to authorize the request through
        /// `nft:plugin/authorized::graphql`.
        async fn userDebits(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, CreditRecord>> {
            self.check_user_auth(user)?;

            TableQuery::subindex::<NID>(
                CreditTable::with_service(psibase::services::nft::SERVICE).get_index_by_debitor(),
                &(user),
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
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

        None.or_else(|| serve_graphql_and_pql(&request, Query { user }))
            .or_else(|| serve_graphiql(&request))
    }
}
