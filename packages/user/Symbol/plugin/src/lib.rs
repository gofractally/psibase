#[allow(warnings)]
mod bindings;

use bindings::exports::symbol::plugin::admin::Guest as Admin;
use bindings::exports::symbol::plugin::api::Guest as Api;

use bindings::host::types::types::Error;
use bindings::transact::plugin::api::add_action_to_transaction;

use psibase::define_trust;

use crate::errors::ErrorType;
use crate::graphql::{fetch_assigned, fetch_free_symbol, fetch_free_symbols, fetch_quote, fetch_symbol_owner_nft};

mod errors;
mod graphql;

define_trust! {
    descriptions {
        Low => "",
        Medium => "
        Medium trust grants the abilities
            - Purchase new symbols",
        High => "
        High trust grants the abilities of the Medium trust level, plus these abilities:
            - Map symbols to tokens.
            - Put a symbol you hold on a token you own, and take it off.
            - Buy a symbol for a token you own, with what you have paid in to the symbol service.",
    }
    functions {
        Medium => [create],
        High => [map_symbol, assign, unassign, buy_for_token],
        Max => [sell_length, del_length],
    }
}

/// The token wallet: the one app whose page is handed the symbols a user
/// has been offered (its page lists what the user can put on a token).
const WALLET_APP: &str = "tokens2";

struct SymbolPlugin;

impl Api for SymbolPlugin {
    fn create(symbol: String, deposit: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::create)?;

        // The price is taken from what the user has paid in to the symbol
        // service, in the token it sells for. `deposit` is paid in first,
        // in the same transaction (nothing, if it is zero: the user may
        // have paid in before); what the purchase does not use stays the
        // user's, held by the symbol service, to withdraw in the wallet.
        let sale_token = fetch_quote(&symbol.to_ascii_lowercase())?.token;
        if sale_token == 0 {
            return Err(ErrorType::BillingTokenNotSet.into());
        }
        if deposit.chars().any(|c| ('1'..='9').contains(&c)) {
            bindings::tokens2::plugin::transfer::deposit(
                sale_token,
                &symbol::Wrapper::SERVICE.to_string(),
                symbol::PAYMENT,
                &deposit,
                "for a symbol",
            )?;
        }

        let packed_args = psio::to_pssz(&symbol::action_structs::create {
            symbol: symbol.parse().unwrap(),
        });
        add_action_to_transaction(<symbol::action_structs::create as psio::interface::Method>::NAME, &packed_args)
    }

    fn map_symbol(token_id: u32, symbol: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::map_symbol)?;

        let nft_id = fetch_symbol_owner_nft(symbol.parse().unwrap())?;
        bindings::nft::plugin::user::credit(
            nft_id,
            &symbol::SERVICE.to_string(),
            "symbol mapping".into(),
        )?;

        let map_args = psio::to_pssz(&symbol::action_structs::mapSymbol {
            token_id,
            symbol: symbol.parse().unwrap(),
        });
        add_action_to_transaction(<symbol::action_structs::mapSymbol as psio::interface::Method>::NAME, &map_args)
    }

    // The symbols an account OWNS are public (who owns an NFT is), so this
    // asks nobody's permission for them. Those it has been OFFERED are told
    // to the account alone: the query service gives them to the account's
    // own session, which a query from here carries whenever `user` is the
    // one signed in, whichever app's page called. So they are handed on to
    // the wallet's own page and to no other caller, who gets what anybody
    // gets. (`assign` below reads them for itself, for a caller the user
    // trusts with it, and hands nobody the list.)
    fn free_symbols(user: String) -> Result<Vec<String>, Error> {
        use bindings::host::client::api::{get_active_app, get_sender};
        let user: psibase::AccountNumber =
            user.parse().map_err(|_| ErrorType::InvalidAccount(user.clone()))?;
        let the_wallets_page = get_sender() == WALLET_APP && get_active_app() == WALLET_APP;
        Ok(fetch_free_symbols(user)?
            .into_iter()
            .filter(|held| the_wallets_page || !held.offered)
            .map(|held| held.symbol)
            .collect())
    }

    fn assign(token_id: u32, symbol: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::assign)?;

        let name: psibase::AccountNumber =
            symbol.parse().map_err(|_| ErrorType::SymbolDoesNotExist)?;
        let me = bindings::host::accounts::api::get_current_user().ok_or(ErrorType::NotSignedIn)?;
        let held = fetch_free_symbol(me.parse().map_err(|_| ErrorType::InvalidAccount(me.clone()))?, name)?
            .ok_or(ErrorType::SymbolNotHeld(symbol.clone()))?;
        // Offered and not yet accepted: accepting it is the user's own
        // act, and this is them doing it.
        if held.offered {
            bindings::nft::plugin::user::debit(held.nft, "".into())?;
        }
        bindings::nft::plugin::user::credit(
            held.nft,
            &symbol::SERVICE.to_string(),
            "symbol for a token".into(),
        )?;
        let args = psio::to_pssz(&symbol::action_structs::assign { token_id, symbol: name });
        add_action_to_transaction(<symbol::action_structs::assign as psio::interface::Method>::NAME, &args)
    }

    // A price is public.
    fn quote(symbol: String) -> Result<bindings::exports::symbol::plugin::api::PriceQuote, Error> {
        let quote = fetch_quote(&symbol.to_ascii_lowercase())?;
        Ok(bindings::exports::symbol::plugin::api::PriceQuote {
            taken: quote.taken,
            on_sale: quote.on_sale,
            price: quote.price,
            token_id: quote.token,
            open: quote.open,
        })
    }

    fn buy_for_token(token_id: u32, symbol: String, max_price: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::buy_for_token)?;

        let name: psibase::AccountNumber =
            symbol.to_ascii_lowercase().parse().map_err(|_| ErrorType::SymbolDoesNotExist)?;
        let max_price: u64 = max_price.parse().map_err(|_| ErrorType::InvalidPrice(max_price.clone()))?;
        let args = psio::to_pssz(&symbol::action_structs::buyFor { token_id, symbol: name, max_price: max_price.into() });
        add_action_to_transaction(<symbol::action_structs::buyFor as psio::interface::Method>::NAME, &args)
    }

    fn unassign(token_id: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::unassign)?;

        let held = fetch_assigned(token_id)?.ok_or(ErrorType::NoSymbolOnToken(token_id))?;
        let args = psio::to_pssz(&symbol::action_structs::unassign { token_id });
        add_action_to_transaction(<symbol::action_structs::unassign as psio::interface::Method>::NAME, &args)?;
        // The symbol service offers the NFT back; the user takes it.
        bindings::nft::plugin::user::debit(held.nft, "".into())
    }
}

impl Admin for SymbolPlugin {
    fn create(symbol: String, recipient: String) -> Result<(), Error> {
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::create,
            vec!["config".to_string()],
        )?;

        let packed_args = psio::to_pssz(&symbol::action_structs::admin_create {
            symbol: symbol.parse().unwrap(),
            recipient: recipient.parse().unwrap(),
        });
        add_action_to_transaction(
            <symbol::action_structs::admin_create as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn sell_length(
        length: u8,
        initial_price: u64,
        target: u32,
        floor_price: u64,
    ) -> Result<(), Error> {
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::map_symbol,
            vec!["config".to_string()],
        )?;

        let packed_args = psio::to_pssz(&symbol::action_structs::sellLength {
            length,
            initial_price: initial_price.into(),
            target,
            floor_price: floor_price.into(),
        });

        add_action_to_transaction(
            <symbol::action_structs::sellLength as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn del_length(length: u8) -> Result<(), Error> {
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::del_length,
            vec!["config".to_string()],
        )?;

        let packed_args = psio::to_pssz(&symbol::action_structs::delLength { length });

        add_action_to_transaction(<symbol::action_structs::delLength as psio::interface::Method>::NAME, &packed_args)
    }
}

bindings::export!(SymbolPlugin with_types_in bindings);
