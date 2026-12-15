//! The name market's queries: whether a name is free, taken or for sale,
//! and at what price. A page that takes a name for a new account asks
//! here; it does not keep the rule itself.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here: a
//! client's host compiles it against the published schema, and a tool that
//! posts text to `/graphql` is answered by the node's virtual door.
//!
//! PUBLIC FACTS ONLY: nothing here depends on who asks.
//!
//! WHAT KEEPS AN ANSWER CURRENT on a page that is open (the service's UI
//! events, `name_market::ui::NameMarketUi`):
//!
//! | field | changed by | told by |
//! |---|---|---|
//! | `saleToken`, `salePrecision`, a quote's `tokenId` | `setSaleToken` | `SaleToken` |
//! | `lengths` (a length there or not) | `sellLength`, `delLength` | `Listed`, `Delisted` |
//! | a length's `price`, `priceUnits` | `buy`, `buyAccount` | `Price` |
//! | a quote's `taken` and what follows from it (`free`, `forSale`, `problem`, `price`, `priceUnits`) | an account registered: THE ACCOUNTS SERVICE'S FACT | `Registered`, for a name `buyAccount` registered, to its buyer; nothing for any other registration: the accounts service emits no UI event |
//!
//! Two things no event of this service reports, both another service's:
//! an account registered otherwise than by `buyAccount` (above), and a
//! price that FALLS BECAUSE TIME PASSED (`diff-adjust` lowers a price by 5%
//! for each whole day with fewer sales than the target, when it is next
//! read: no transaction, so no event).

#[psibase::service(name = "namemarket+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use name_market::tables::{NameLength, NameLengthTable, SaleRow};
    use psibase::services::token_types::{Decimal, Precision};
    use psibase::*;

    /// The sale token's decimal places; 0 if the market has named none.
    fn sale_precision() -> u8 {
        tokens::Wrapper::call()
            .getToken(SaleRow::token())
            .map_or(0, |token| token.precision)
    }

    /// An amount of the sale token as a decimal number, as text.
    fn in_sale_token(units: u64, precision: u8) -> String {
        Decimal::new(
            units.into(),
            Precision::new(precision).expect("a token's decimal places"),
        )
        .to_string()
    }

    /// A length of name on sale.
    #[derive(psio::GraphqlObject)]
    struct Length {
        length: u8,
        /// The price of the moment, a decimal number of the sale token:
        /// for a person to read.
        price: String,
        /// The same in the sale token's smallest unit.
        price_units: u64,
        /// The price's record in `diff-adjust`.
        price_nft_id: u32,
    }

    /// What the market says of one name.
    struct NameQuote {
        name: String,
        quote: name_market::Quote,
    }

    // The fields, each a method: the client plugin's root has the same, in
    // the same places, and answers each from what it holds.
    #[psio::graphql_object]
    impl NameQuote {
        fn name(&self) -> String {
            self.name.clone()
        }
        /// The text can be an account's name at all.
        fn valid(&self) -> bool {
            psibase::is_account_name(&self.name)
        }
        /// Anybody may register it without buying it: it has at least
        /// four characters and a digit, and no account has it.
        fn free(&self) -> bool {
            self.quote.free && !self.quote.taken
        }
        /// An account has this name already. (The accounts service's fact.)
        fn taken(&self) -> bool {
            self.quote.taken
        }
        /// It can be bought now.
        fn for_sale(&self) -> bool {
            self.quote.forSale
        }
        /// Why it can neither be registered free nor bought, in words;
        /// empty when it can.
        fn problem(&self) -> String {
            let said = if self.quote.taken {
                "That name is taken."
            } else if self.quote.free || self.quote.forSale {
                ""
            } else if !psibase::is_account_name(&self.name) {
                "That is not a valid account name."
            } else if self.name.starts_with(services::accounts::RESERVED_PREFIX) {
                "Names beginning with x- are reserved."
            } else {
                "Free names have at least 4 characters and a digit. Names like this one are sold, and none of this length are on sale now."
            };
            said.to_string()
        }
        /// The price of the moment, a decimal number of the sale token,
        /// for a person to read; empty unless `forSale`.
        fn price(&self) -> String {
            if self.quote.forSale {
                in_sale_token(self.quote.price, sale_precision())
            } else {
                String::new()
            }
        }
        /// The same in the sale token's smallest unit; 0 unless `forSale`.
        fn price_units(&self) -> u64 {
            self.quote.price
        }
        /// The token names are sold for; 0 if the market has named none.
        fn token_id(&self) -> u32 {
            self.quote.token
        }
    }

    struct Query;

    // The query root, on psio's engine alone: each method is a field
    // (named in camelCase), its parameters the field's arguments.
    #[psio::graphql_object]
    impl Query {
        /// Whether `name` is free, taken or for sale, and its price.
        fn quote(&self, name: String) -> NameQuote {
            NameQuote {
                quote: name_market::quote_of(&name),
                name,
            }
        }

        /// The lengths on sale, shortest first: at most one for each
        /// length a name can have (`MAX_ACCOUNT_NAME_LENGTH`, 24).
        fn lengths(&self) -> Vec<Length> {
            let precision = sale_precision();
            NameLengthTable::read()
                .get_index_pk()
                .into_iter()
                .take(MAX_ACCOUNT_NAME_LENGTH as usize)
                .map(|row: NameLength| {
                    let units = row.price().value;
                    Length {
                        length: row.length,
                        price: in_sale_token(units, precision),
                        price_units: units,
                        price_nft_id: row.nftId,
                    }
                })
                .collect()
        }

        /// The token names are sold for; 0 if the market has named none.
        fn sale_token(&self) -> u32 {
            SaleRow::token()
        }

        /// That token's decimal places; 0 if there is none.
        fn sale_precision(&self) -> u8 {
            sale_precision()
        }
    }

    #[action]
    #[allow(non_snake_case, unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys",
        );
        // `POST /pql` and `GET /pql-schema` are the queries; anything else is a
        // file of the site, which is kept in Files (the folder `site`).
        serve_pql(&request, &Query).or_else(|| psibase::serve_site(&request, "site"))
    }
}
