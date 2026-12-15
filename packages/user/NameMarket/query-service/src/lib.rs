//! The name market's queries: whether a name is free, taken or for sale,
//! and at what price. A page that takes a name for a new account asks
//! here; it does not keep the rule itself.

#[psibase::service(name = "namemarket+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::*;
    use name_market::tables::{NameLength, NameLengthTable, SaleRow};
    use psibase::services::token_types::{Decimal, Precision};
    use psibase::*;

    /// An amount of the sale token as a decimal number, as text.
    fn in_sale_token(units: u64) -> String {
        let places = tokens::Wrapper::call()
            .getToken(SaleRow::token())
            .map_or(0, |token| token.precision);
        Decimal::new(
            units.into(),
            Precision::new(places).expect("a token's decimal places"),
        )
        .to_string()
    }

    /// A length of name on sale.
    #[derive(SimpleObject)]
    struct Length {
        length: u8,
        /// The price of the moment, a decimal number of the sale token.
        price: String,
        /// The same in the sale token's smallest unit, as text.
        priceUnits: String,
        /// The price's record in `diff-adjust`.
        priceNftId: u32,
    }

    impl Length {
        fn of(row: NameLength) -> Self {
            let units = row.price().value;
            Length {
                length: row.length,
                price: in_sale_token(units),
                priceUnits: units.to_string(),
                priceNftId: row.nftId,
            }
        }
    }

    /// What the market says of one name.
    #[derive(SimpleObject)]
    struct NameQuote {
        name: String,
        /// The text can be an account's name at all.
        valid: bool,
        /// Anybody may register it without buying it: it has at least
        /// four characters and a digit.
        free: bool,
        /// An account has this name already.
        taken: bool,
        /// It can be bought now.
        forSale: bool,
        /// Why it can neither be registered free nor bought, in words;
        /// empty when it can.
        problem: String,
        /// The price of the moment, a decimal number of the sale token;
        /// empty unless `forSale`.
        price: String,
        /// The same in the sale token's smallest unit, as text.
        priceUnits: String,
        /// The token names are sold for; 0 if the market has named none.
        tokenId: u32,
    }

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        /// Whether `name` is free, taken or for sale, and its price.
        async fn quote(&self, name: String) -> NameQuote {
            let quote = name_market::quote_of(&name);
            let valid = psibase::is_account_name(&name);
            let problem = if quote.taken {
                "That name is taken."
            } else if quote.free || quote.forSale {
                ""
            } else if !valid {
                "That is not a valid account name."
            } else if name.starts_with(services::accounts::RESERVED_PREFIX) {
                "Names beginning with x- are reserved."
            } else {
                "Free names have at least 4 characters and a digit. Names like this one are sold, and none of this length are on sale now."
            };
            NameQuote {
                valid,
                free: quote.free && !quote.taken,
                taken: quote.taken,
                forSale: quote.forSale,
                problem: problem.to_string(),
                price: if quote.forSale {
                    in_sale_token(quote.price)
                } else {
                    String::new()
                },
                priceUnits: quote.price.to_string(),
                tokenId: quote.token,
                name,
            }
        }

        /// The lengths on sale, shortest first.
        async fn lengths(&self) -> Vec<Length> {
            NameLengthTable::read()
                .get_index_pk()
                .into_iter()
                .map(Length::of)
                .collect()
        }

        /// The token names are sold for; 0 if the market has named none.
        async fn saleToken(&self) -> u32 {
            SaleRow::token()
        }
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_graphiql(&request))
    }
}
