#[psibase::service(name = "namemarket+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::*;
    use name_market::tables::{Market, MarketTable, Voucher, VoucherTable};
    use psibase::services::{diff_adjust, tokens};
    use psibase::*;

    #[derive(SimpleObject)]
    struct Quote {
        available: bool,
        price: String,
        token_id: Option<u32>,
        precision: u8,
    }

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        async fn quote(&self, name: String) -> Quote {
            let Some((_, market)) = name_market::available_market(&name) else {
                return Quote {
                    available: false,
                    price: "0".into(),
                    token_id: None,
                    precision: 0,
                };
            };
            let price = diff_adjust::Wrapper::call().get_diff(market.pricing_nft_id);
            let token_id = name_market::payment_token(price);
            let token = token_id.and_then(|id| tokens::Wrapper::call().getToken(id));
            Quote {
                available: price == 0 || token.is_some(),
                price: price.to_string(),
                token_id,
                precision: token.map_or(0, |row| row.precision),
            }
        }

        async fn market(&self, length: u8) -> Option<Market> {
            MarketTable::read().get_index_pk().get(&length)
        }

        async fn voucher(&self, nft_id: u32) -> Option<Voucher> {
            VoucherTable::read().get_index_by_nft().get(&nft_id)
        }

        async fn voucher_by_name(&self, name: String) -> Option<Voucher> {
            let account = AccountNumber::from_exact(&name).ok()?;
            VoucherTable::read()
                .get_index_pk()
                .get(&account)
                .filter(|v| v.name == name)
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_graphql(&request, Query).or_else(|| serve_graphiql(&request))
    }
}
