#[psibase::service(name = "symbol+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::*;
    use psibase::services::nft::Wrapper as Nft;
    use psibase::{services::token_types::TID, *};
    use serde::Deserialize;
    use serde_aux::prelude::*;
    use symbol::tables::{Assigned, Mapping, Symbol, SymbolLength, SymbolTable};

    /// How many symbols a search for what an account holds looks at.
    const HOLDER_SCAN: usize = 2000;
    /// The most symbols one list returns.
    const MAX_LIST: usize = 100;

    /// What it takes to buy a symbol now.
    #[derive(SimpleObject)]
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
    #[derive(SimpleObject)]
    struct HeldSymbol {
        symbol: AccountNumber,
        nft: u32,
        /// The NFT has been offered to the account and is not accepted
        /// yet: it is theirs to accept.
        offered: bool,
    }

    #[derive(Deserialize, SimpleObject)]
    #[graphql(complex)]
    struct SymbolEvent {
        symbol: AccountNumber,
        actor: AccountNumber,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        #[graphql(skip)]
        action: u8,
    }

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

    struct Query {
        /// The account whose session the request carries, on this
        /// service's own host; nobody otherwise.
        user: Option<AccountNumber>,
    }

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
        /// service, that are on no token. At most 100.
        ///
        /// Those whose NFT `user` owns are told to anybody: who owns an
        /// NFT is public. Those whose NFT has been OFFERED to `user` and
        /// is not accepted yet are told to `user` alone, in a request that
        /// carries their own session: anybody else gets the list without
        /// them. (Who has been offered what is the two accounts' and the
        /// issuer's to know, as the `nft` service has it.)
        ///
        /// Whoever holds a symbol's NFT owns the symbol, and that is the
        /// `nft` service's to say, so it is asked about each symbol in
        /// turn; only the first 2000 symbols are looked at. (An action
        /// of `nft` listing an account's NFTs of one issuer would make
        /// this one call.)
        async fn free_symbols(&self, user: AccountNumber) -> Vec<HeldSymbol> {
            let nfts = Nft::call();
            let offers = (self.user == Some(user)).then(symbol::Wrapper::call);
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
                    } else if offers.as_ref().is_some_and(|ask| ask.offeredTo(s.symbolId) == Some(user)) {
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

        // Who is asking, for the one answer that depends on it (the symbols
        // offered to a user). A registered server may be reused by another
        // account: a session for that account's host is nobody here. Nor is
        // the session of a request that came through another app's host
        // (the node's `/proxy/symbol/...`, gofractally/psibase#2328): it
        // arrives as a request to this service's own host with the session
        // of the app's host, so `user` is that app's visitor and it is the
        // app's page that asks. Such a request is told what anybody is.
        let root = psibase::services::http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let own_host = format!("{}.{root}", symbol::SERVICE);
        let user = (!crate::came_through_another_app(&request)
            && request.host.eq_ignore_ascii_case(&own_host))
        .then_some(user)
        .flatten();

        // Services graphql queries
        None.or_else(|| serve_graphql(&request, Query { user }))
            // Serves a GraphiQL UI interface at the /graphiql endpoint
            .or_else(|| serve_graphiql(&request))
    }
}

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
/// The node strips it from every request that did not come that way.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request.headers.iter().any(|header| header.matches(VIA_HEADER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{HttpHeader, HttpRequest};

    fn request(headers: Vec<HttpHeader>) -> HttpRequest {
        HttpRequest {
            host: "symbol.psibase.localhost".into(),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: "application/graphql".into(),
            headers,
            body: Vec::new().into(),
        }
    }

    #[test]
    fn a_request_through_another_apps_host_is_known_by_its_header() {
        assert!(!came_through_another_app(&request(vec![])));
        assert!(came_through_another_app(&request(vec![HttpHeader::new("X-Psibase-Via", "storeapp")])));
        assert!(came_through_another_app(&request(vec![HttpHeader::new("x-psibase-via", "storeapp")])));
    }
}
