#[psibase::service(name = "symbol+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::*;
    use psibase::services::nft::Wrapper as Nft;
    use psibase::{services::tokens::TID, *};
    use serde::Deserialize;
    use serde_aux::prelude::*;
    use symbol::tables::{Assigned, Mapping, Symbol, SymbolLength, SymbolTable};

    /// How many symbols a search for what an account holds looks at.
    const HOLDER_SCAN: usize = 2000;
    /// The most symbols one list returns.
    const MAX_LIST: usize = 100;

    /// What it takes to buy a symbol now.
    #[derive(SimpleObject, psio::GraphqlObject)]
    struct Quote {
        /// It exists already: it cannot be bought.
        taken: bool,
        /// Symbols of this many letters are for sale, and this is one
        /// (lower-case letters only).
        on_sale: bool,
        /// The price of the moment, in the smallest unit of `token`, as
        /// digits. It moves with demand: a purchase names the most it
        /// will pay.
        price: String,
        /// The token of the `tokens2` service that symbols are sold for,
        /// which the price is in; 0 if the symbol service has named none.
        token: u32,
        /// The symbol service takes payment in that token.
        open: bool,
    }

    /// A symbol and the NFT that carries it.
    #[derive(SimpleObject, psio::GraphqlObject)]
    struct HeldSymbol {
        symbol: AccountNumber,
        nft: u32,
        /// The NFT has been offered to the account and is not accepted
        /// yet: it is theirs to accept.
        offered: bool,
    }

    #[derive(Deserialize, SimpleObject, psio::GraphqlObject)]
    #[graphql(complex)]
    struct SymbolEvent {
        symbol: AccountNumber,
        actor: AccountNumber,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        #[graphql(skip)]
        action: u8,
    }

    #[psio::graphql_object(complex)]
    #[ComplexObject]
    impl SymbolEvent {
        pub async fn action(&self) -> String {
            match self.action {
                symbol::service::CREATED => "created".to_string(),
                symbol::service::MAPPED => "mapped".to_string(),
                _ => "unknown".to_string(),
            }
        }
    }

    struct Query;

    // The two GraphQL layers describe the same types, fields and arguments.
    #[cfg(test)]
    #[test]
    fn pql_agrees_with_graphql() {
        psibase::pql_agrees_with_graphql::<Query>().unwrap();
    }

    #[psio::graphql_object]
    #[Object]
    impl Query {
        /// Fetch price information according to symbol length
        async fn symbol_length(&self, length: u8) -> Option<SymbolLength> {
            SymbolLength::get(length)
        }

        /// Fetch symbol information, returns null if it does not exist
        async fn symbol(&self, symbol: String) -> Option<Symbol> {
            Symbol::get(symbol.parse().unwrap())
        }

        /// Fetch a mapping of a symbol by token ID
        async fn mapping(&self, token_id: TID) -> Option<Mapping> {
            Mapping::get(token_id)
        }

        /// The symbols `user` could put on a token of the `tokens2`
        /// service: those whose NFT it owns, or has been offered, that
        /// are on no token. At most 100. Public: who owns an NFT is.
        ///
        /// Whoever holds a symbol's NFT owns the symbol, and that is the
        /// `nft` service's to say, so it is asked about each symbol in
        /// turn; only the first 2000 symbols are looked at. (An action
        /// of `nft` listing an account's NFTs of one issuer would make
        /// this one call.)
        async fn free_symbols(&self, user: AccountNumber) -> Vec<HeldSymbol> {
            let nfts = Nft::call();
            SymbolTable::read()
                .get_index_pk()
                .iter()
                .take(HOLDER_SCAN)
                .filter(|s| {
                    Assigned::of_symbol(s.symbolId).is_none()
                        && Mapping::get_by_symbol(s.symbolId).is_none()
                })
                .filter_map(|s| {
                    // A symbol mapped the old way has no NFT any more.
                    let owner = nfts.getNft(s.ownerNft)?.owner;
                    let offered = if owner == user {
                        false
                    } else if nfts.getCredRecord(s.ownerNft).map(|c| c.debitor) == Some(user) {
                        true
                    } else {
                        return None;
                    };
                    Some(HeldSymbol { symbol: s.symbolId, nft: s.ownerNft, offered })
                })
                .take(MAX_LIST)
                .collect()
        }

        /// What `symbol` would cost to buy now with `buyFor`, and whether
        /// it can be bought at all. Public.
        async fn quote(&self, symbol: String) -> Quote {
            let token = symbol::tables::SaleRow::token();
            let open = token != 0
                && tokens2::Wrapper::call()
                    .getOffer(token, symbol::SERVICE, symbol::PAYMENT)
                    .is_some();
            let well_formed = !symbol.is_empty() && symbol.chars().all(|c| c.is_ascii_lowercase());
            let length = well_formed.then(|| SymbolLength::get(symbol.len() as u8)).flatten();
            let taken = well_formed
                && symbol.parse::<AccountNumber>().ok().is_some_and(|name| Symbol::get(name).is_some());
            Quote {
                taken,
                on_sale: length.is_some(),
                price: length.map_or(0, |l| l.price().value).to_string(),
                token,
                open,
            }
        }

        /// The symbol on a token of the `tokens2` service, with the NFT
        /// the symbol service holds for it; null if the token has none.
        async fn assigned(&self, token_id: u32) -> Option<HeldSymbol> {
            let row = Assigned::of_token(token_id)?;
            let symbol = Symbol::get(row.symbolId)?;
            Some(HeldSymbol { symbol: symbol.symbolId, nft: symbol.ownerNft, offered: false })
        }

        /// Returns a paginated subset of all historical events (that haven't yet been pruned
        /// from this node) related to symbol creation and mapping. Can be filtered by symbol
        /// and/or actor.
        async fn symbol_events(
            &self,
            symbol: Option<AccountNumber>,
            actor: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<SymbolEvent>> {
            let mut query = EventQuery::new("history.symbol.symEvent");

            // Build conditions if filters are provided
            if symbol.is_some() || actor.is_some() {
                let mut conditions = Vec::new();
                let mut params = Vec::new();

                if let Some(sym) = symbol {
                    conditions.push("symbol = ?".to_string());
                    params.push(sym.to_string());
                }

                if let Some(act) = actor {
                    conditions.push("actor = ?".to_string());
                    params.push(act.to_string());
                }

                query = query.condition_with_params(conditions.join(" AND "), params);
            }

            query
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
        }
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        // Services graphql queries
        None.or_else(|| serve_graphql_and_pql(&request, Query))
            // Serves a GraphiQL UI interface at the /graphiql endpoint
            .or_else(|| serve_graphiql(&request))
    }
}
