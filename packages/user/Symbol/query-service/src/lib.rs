//! The symbol service's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here: a
//! client's host compiles it against the published schema, and a tool that
//! posts text to `/graphql` is answered by the node's virtual door.

#[psibase::service(name = "symbol+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use psibase::pql::EventConnection;
    use psibase::*;
    use psio::graphql::Connection;
    use serde::Deserialize;
    use serde_aux::prelude::*;
    use symbol::tables::{Assigned, Held, HeldTable, Symbol, SymbolLength};

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;

    /// The most symbols one page of a list holds.
    const MAX_LIST: i32 = 100;

    /// Refuses when the symbol service's record of who holds which symbol
    /// is not whole (the service was started by a version that did not
    /// keep it): an answer from it would leave symbols out without saying.
    fn whole_record() -> Answer<()> {
        if Held::is_whole() {
            return Ok(());
        }
        Err("the symbol service on this chain was started before it kept who holds which symbol, so its record is incomplete: this needs a chain started with this version".into())
    }

    /// The size of a page as it is read: what was asked for, at most
    /// `MAX_LIST`; the first `MAX_LIST` when no size was asked for.
    fn page_size(first: Option<i32>, last: Option<i32>) -> (Option<i32>, Option<i32>) {
        match (first, last) {
            (None, None) => (Some(MAX_LIST), None),
            (first, last) => (
                first.map(|n| n.min(MAX_LIST)),
                last.map(|n| n.min(MAX_LIST)),
            ),
        }
    }

    /// What it takes to buy a symbol now.
    #[derive(psio::GraphqlObject)]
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
        /// The token of the `tokens` service that symbols are sold for,
        /// which the price is in; 0 if the symbol service has named none.
        token: u32,
        /// The symbol service takes payment in that token.
        open: bool,
    }

    /// What is public of a token of the `tokens` service, as that
    /// service's declared `getToken` answers it: what a symbol's buyer is
    /// shown of the token it goes on, and of the token it is paid in.
    #[derive(psio::GraphqlObject)]
    struct TokenFacts {
        id: u32,
        precision: u8,
        /// The account that created the token: the one that may give it
        /// a symbol.
        issuer: AccountNumber,
        /// The symbol on it, lower case; empty for none.
        symbol: String,
    }

    /// A symbol and the NFT that carries it.
    #[derive(psio::GraphqlObject)]
    struct HeldSymbol {
        symbol: AccountNumber,
        nft: u32,
        /// The NFT has been offered to the account and is not accepted
        /// yet: it is theirs to accept.
        offered: bool,
    }

    #[derive(Deserialize, psio::GraphqlObject)]
    #[graphql(complex)]
    struct SymbolEvent {
        symbol: AccountNumber,
        actor: AccountNumber,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        #[graphql(skip)]
        action: u8,
    }

    #[psio::graphql_object(complex)]
    impl SymbolEvent {
        pub fn action(&self) -> String {
            match self.action {
                symbol::service::CREATED => "created".to_string(),
                _ => "unknown".to_string(),
            }
        }
    }

    struct Query {
        /// The account whose session the request carries, on this
        /// service's own host; nobody otherwise.
        user: Option<AccountNumber>,
    }

    // The query root, on psio's engine alone: each method is a field
    // (named in camelCase), its parameters the field's arguments, an `Err`
    // the field's error.
    #[psio::graphql_object]
    impl Query {
        /// Fetch price information according to symbol length
        fn symbol_length(&self, length: u8) -> Option<SymbolLength> {
            SymbolLength::get(length)
        }

        /// Fetch symbol information, returns null if it does not exist
        fn symbol(&self, symbol: String) -> Option<Symbol> {
            Symbol::get(symbol.parse().unwrap())
        }

        /// The symbols `user` could put on a token of the `tokens`
        /// service, that are on no token: a connection, of at most 100 a
        /// page, those it owns first and those it has been offered after.
        ///
        /// Those whose NFT `user` owns are told to anybody: who owns an
        /// NFT is public. Those whose NFT has been OFFERED to `user` and
        /// is not accepted yet are told to `user` alone, in a request that
        /// carries their own session: anybody else gets the list without
        /// them. (Who has been offered what is the two accounts' and the
        /// issuer's to know, as the `nft` service has it.)
        ///
        /// Read from the symbol service's own record of who holds which
        /// symbol, one range of it: no symbol but the account's is read.
        fn free_symbols(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<Held>> {
            whole_record()?;
            let (first, last) = page_size(first, last);
            let table = HeldTable::with_service(symbol::SERVICE);
            if self.user == Some(user) {
                TableQuery::subindex::<(bool, AccountNumber)>(table.get_index_pk(), &user)
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .pql()
            } else {
                TableQuery::subindex::<AccountNumber>(table.get_index_pk(), &(user, false))
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .pql()
            }
        }

        /// The one row of `freeSymbols` for `symbol`, if `user` could put
        /// it on a token; null otherwise. Told as `freeSymbols` is: a
        /// symbol `user` owns to anybody, one offered to `user` to
        /// `user`'s own session.
        fn free_symbol(&self, user: AccountNumber, symbol: AccountNumber) -> Answer<Option<Held>> {
            whole_record()?;
            let table = HeldTable::with_service(symbol::SERVICE);
            let rows = table.get_index_pk();
            Ok(rows.get(&(user, false, symbol)).or_else(|| {
                (self.user == Some(user))
                    .then(|| rows.get(&(user, true, symbol)))
                    .flatten()
            }))
        }

        /// What `symbol` would cost to buy now with `buyFor`, and whether
        /// it can be bought at all. Public.
        fn quote(&self, symbol: String) -> Quote {
            let token = symbol::tables::SaleRow::token();
            let open = token != 0
                && tokens::Wrapper::call()
                    .getOffer(token, symbol::SERVICE, symbol::PAYMENT)
                    .is_some();
            let well_formed = !symbol.is_empty() && symbol.chars().all(|c| c.is_ascii_lowercase());
            let length = well_formed
                .then(|| SymbolLength::get(symbol.len() as u8))
                .flatten();
            let taken = well_formed
                && symbol
                    .parse::<AccountNumber>()
                    .ok()
                    .is_some_and(|name| Symbol::get(name).is_some());
            Quote {
                taken,
                on_sale: length.is_some(),
                price: length.map_or(0, |l| l.price().value).to_string(),
                token,
                open,
            }
        }

        /// A token of the `tokens` service by its number; null if there
        /// is none. Public. One call of that service for the one token
        /// named. Its `symbol` follows this service's `assigned` and
        /// `unassigned` events (this service's own record is read, not
        /// the token service's copy).
        fn token(&self, id: u32) -> Option<TokenFacts> {
            let row = tokens::Wrapper::call().getToken(id)?;
            Some(TokenFacts {
                id: row.id,
                precision: row.precision,
                issuer: row.issuer,
                symbol: Assigned::of_token(id)
                    .map_or(String::new(), |held| held.symbolId.to_string()),
            })
        }

        /// The symbol on a token of the `tokens` service, with the NFT
        /// the symbol service holds for it; null if the token has none.
        fn assigned(&self, token_id: u32) -> Option<HeldSymbol> {
            let row = Assigned::of_token(token_id)?;
            let symbol = Symbol::get(row.symbolId)?;
            Some(HeldSymbol {
                symbol: symbol.symbolId,
                nft: symbol.ownerNft,
                offered: false,
            })
        }

        /// Returns a paginated subset of all historical events (that haven't yet been pruned
        /// from this node) related to symbol creation and mapping. Can be filtered by symbol
        /// and/or actor.
        fn symbol_events(
            &self,
            symbol: Option<AccountNumber>,
            actor: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<EventConnection<SymbolEvent>> {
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
                .pql()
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

        // `POST /pql` and `GET /pql-schema` are the queries; anything else is a
        // file of the site, which is kept in Files (the folder `site`).
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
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
