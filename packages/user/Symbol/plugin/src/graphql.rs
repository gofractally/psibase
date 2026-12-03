use crate::bindings::host::types::types as HostTypes;
use crate::bindings::host::types::types::Error;
use crate::{bindings::host::http::api as CommonServer, errors::ErrorType};
use psibase::services::token_types::TID;
use psibase::AccountNumber;
use serde::{Deserialize, Serialize};

pub fn fetch_symbol_owner_nft(symbol: AccountNumber) -> Result<TID, Error> {
    let query = format!(
        r#"query {{
            symbol(symbol: "{}") {{
                ownerNft {{
                    id
                }}
            }}
        }}"#,
        symbol
    );

    Ok(
        SymbolOwnerRes::try_from(CommonServer::post_graphql_get_json(&query)?)
            .map_err(|error| ErrorType::QueryResponseParseError(error.message))?
            .data
            .symbol
            .ok_or(ErrorType::SymbolDoesNotExist)?
            .owner_nft
            .id,
    )
}

#[derive(Serialize, Deserialize)]
pub struct SymbolOwnerRes {
    pub data: SymbolData,
}

#[derive(Serialize, Deserialize)]
pub struct SymbolData {
    pub symbol: Option<Symbol>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub owner_nft: OwnerNft,
}

#[derive(Serialize, Deserialize)]
pub struct OwnerNft {
    pub id: TID,
}

impl TryFrom<String> for SymbolOwnerRes {
    type Error = HostTypes::Error;

    fn try_from(response: String) -> Result<Self, Self::Error> {
        let response_root: SymbolOwnerRes = serde_json::from_str(&response)
            .map_err(|e: serde_json::Error| ErrorType::QueryResponseParseError(e.to_string()))?;

        Ok(response_root)
    }
}

/// A symbol and the NFT that carries it, as the query service gives it.
#[derive(Serialize, Deserialize)]
pub struct HeldSymbol {
    pub symbol: String,
    pub nft: u32,
    pub offered: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FreeSymbolsData {
    free_symbols: Page,
}

#[derive(Deserialize)]
struct Page {
    edges: Vec<Edge>,
}

#[derive(Deserialize)]
struct Edge {
    node: HeldSymbol,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FreeSymbolData {
    free_symbol: Option<HeldSymbol>,
}

#[derive(Deserialize)]
struct AssignedData {
    assigned: Option<HeldSymbol>,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: T,
}

fn answer<T: for<'a> Deserialize<'a>>(query: &str) -> Result<T, Error> {
    let response = CommonServer::post_graphql_get_json(query)?;
    let parsed: Answer<T> = serde_json::from_str(&response)
        .map_err(|e| ErrorType::QueryResponseParseError(e.to_string()))?;
    Ok(parsed.data)
}

/// The symbols `user` could put on a token: held or offered, on no token.
/// The first hundred of them (one page of the query's connection).
pub fn fetch_free_symbols(user: AccountNumber) -> Result<Vec<HeldSymbol>, Error> {
    let data: FreeSymbolsData = answer(&format!(
        r#"query {{ freeSymbols(user: "{user}", first: 100) {{ edges {{ node {{ symbol nft offered }} }} }} }}"#
    ))?;
    Ok(data.free_symbols.edges.into_iter().map(|edge| edge.node).collect())
}

/// `symbol`, if `user` could put it on a token: looked up by its name.
pub fn fetch_free_symbol(user: AccountNumber, symbol: AccountNumber) -> Result<Option<HeldSymbol>, Error> {
    let data: FreeSymbolData = answer(&format!(
        r#"query {{ freeSymbol(user: "{user}", symbol: "{symbol}") {{ symbol nft offered }} }}"#
    ))?;
    Ok(data.free_symbol)
}

/// The symbol on a `tokens2` token, if it has one.
pub fn fetch_assigned(token_id: u32) -> Result<Option<HeldSymbol>, Error> {
    let data: AssignedData =
        answer(&format!(r#"query {{ assigned(tokenId: {token_id}) {{ symbol nft offered }} }}"#))?;
    Ok(data.assigned)
}

/// What it takes to buy a symbol now, as the query service gives it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub taken: bool,
    pub on_sale: bool,
    pub price: String,
    pub token: u32,
    pub open: bool,
}

#[derive(Deserialize)]
struct QuoteData {
    quote: Quote,
}

/// The price of `symbol` now, and whether it can be bought. `symbol` is
/// sent as it is: anything that is not a symbol is simply not for sale.
pub fn fetch_quote(symbol: &str) -> Result<Quote, Error> {
    // Only letters reach the query: nothing in the text can end it.
    let safe: String = symbol.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let safe = if safe.len() == symbol.len() { safe } else { String::new() };
    let data: QuoteData = answer(&format!(
        r#"query {{ quote(symbol: "{safe}") {{ taken onSale price token open }} }}"#
    ))?;
    Ok(data.quote)
}
