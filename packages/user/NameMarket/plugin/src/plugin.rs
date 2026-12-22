use crate::bindings;
use crate::logic::{self, ErrorType};
use bindings::exports::namemarket::plugin::user::Guest;
use bindings::nft::plugin as nft;
use bindings::tokens::plugin::transfer;
use name_market::Wrapper as NameMarket;
use psibase::services::{token_types::Quantity, tokens::Kind};
use psibase_plugin::host::server;
use psibase_plugin::{trust::*, *};

struct NameMarketPlugin;

impl TrustConfig for NameMarketPlugin {
    fn capabilities() -> Capabilities {
        Capabilities {
            low: &[],
            medium: &[],
            high: &[
                "Buying name NFTs with your tokens",
                "Giving your name NFTs to the market to activate names",
            ],
        }
    }
}

fn buy(name: String, max_cost: String) -> Result<u32, Error> {
    let json = server::post_graphql_get_json(&logic::quote_query(&name))?;
    let quote = logic::checked_quote(&json, &max_cost)?;
    let json = nft::authorized::graphql(&logic::id_query(&name))?;
    let nft_id = logic::available_id(&json)?;

    if let Some(token_id) = quote.token_id {
        transfer::set_aside(
            token_id,
            &NameMarket::SERVICE.to_string(),
            Kind::FIRST_FREE.value(),
            u64::from(nft_id),
            &tokens_core::decimal::format(quote.price, quote.precision),
            "",
            None,
        )?;
    }
    NameMarket::add_to_tx().buy(name, nft_id, quote.token_id, Quantity::new(quote.price));
    nft::user::debit(nft_id, "")?;
    Ok(nft_id)
}

fn claim(nft_id: u32) -> Result<(), Error> {
    if nft_id == 0 {
        return Err(ErrorType::InvalidId.into());
    }
    nft::user::credit(nft_id, &NameMarket::SERVICE.to_string(), "")?;
    NameMarket::add_to_tx().claim(nft_id);
    Ok(())
}

impl Guest for NameMarketPlugin {
    #[psibase_plugin::authorized(High)]
    fn buy(name: String, max_cost: String) -> Result<u32, Error> {
        buy(name, max_cost)
    }

    #[psibase_plugin::authorized(High)]
    fn claim(nft_id: u32) -> Result<(), Error> {
        claim(nft_id)
    }

    #[psibase_plugin::authorized(High)]
    fn buy_and_activate(name: String, max_cost: String) -> Result<u32, Error> {
        let nft_id = buy(name, max_cost)?;
        claim(nft_id)?;
        Ok(nft_id)
    }
}

bindings::export!(NameMarketPlugin with_types_in bindings);
