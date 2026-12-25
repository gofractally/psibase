#[allow(warnings)]
mod bindings;

use bindings::exports::nft::plugin::authorized::Guest as Authorized;
use bindings::exports::nft::plugin::issuer::Guest as Issuer;
use bindings::exports::nft::plugin::user::Guest as User;
use bindings::exports::nft::plugin::user_config::Guest as UserConfig;

use bindings::host::http::api::post_graphql_get_json;
use bindings::host::types::types::Error;
use bindings::transact::plugin::api::add_action_to_transaction;

use psibase::define_trust;

use psibase::services::nft as Nft;

use bindings::host::types::types::PluginId;
use rand::Rng;
use serde::Deserialize;

define_trust! {
    descriptions {
        Low => "",
        Medium => "
            - Minting
        ",
        High => "
            - Credit, transfer, debit, and uncredit.
            - Auto debit toggle
            - Burning
            - Read your NFT transfer history and pending transfers
        ",
    }
    functions {
        Medium => [mint],
        High => [uncredit, debit, enable_user_auto_debit, credit, transfer, burn, graphql],
    }
}

#[derive(Deserialize)]
struct MintChoiceResponse {
    data: MintChoiceData,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct MintChoiceData {
    firstAvailableId: u32,
}

fn plugin_error(message: impl Into<String>) -> Error {
    Error {
        code: 1,
        producer: PluginId {
            service: "nft".into(),
            plugin: "plugin".into(),
        },
        message: message.into(),
    }
}

fn first_available_id(begin: u32) -> Result<u32, Error> {
    let query = format!("query {{ firstAvailableId(begin: {begin}) }}");
    let body = post_graphql_get_json(&query)?;
    serde_json::from_str::<MintChoiceResponse>(&body)
        .map(|response| response.data.firstAvailableId)
        .map_err(|err| plugin_error(err.to_string()))
}

struct NftPlugin;

impl Issuer for NftPlugin {
    fn mint() -> Result<u32, Error> {
        trust::assert_authorized(trust::FunctionName::mint)?;

        let guess: u32 = rand::rng().random();
        let id = first_available_id(guess)?;
        let packed_args = psio::to_pssz(&Nft::action_structs::mint { nftId: Some(id) });
        add_action_to_transaction(
            <Nft::action_structs::mint as psio::interface::Method>::NAME,
            &packed_args,
        )?;
        Ok(id)
    }
}

impl User for NftPlugin {
    fn credit(nft_id: u32, receiver: String, memo: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::credit)?;

        let packed_args = psio::to_pssz(&Nft::action_structs::credit {
            memo: memo.try_into().unwrap(),
            nft_id,
            debitor: receiver.parse().unwrap(),
        });

        add_action_to_transaction(
            <Nft::action_structs::credit as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn transfer(nft_id: u32, receiver: String, memo: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::transfer)?;

        let packed_args = psio::to_pssz(&Nft::action_structs::transfer {
            memo: memo.try_into().unwrap(),
            nft_id,
            debitor: receiver.parse().unwrap(),
        });

        add_action_to_transaction(
            <Nft::action_structs::transfer as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn uncredit(nft_id: u32, memo: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::uncredit)?;

        let packed_args = psio::to_pssz(&Nft::action_structs::uncredit {
            memo: memo.try_into().unwrap(),
            nftId: nft_id,
        });

        add_action_to_transaction(
            <Nft::action_structs::uncredit as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn debit(nft_id: u32, memo: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::debit)?;

        let packed_args = psio::to_pssz(&Nft::action_structs::debit {
            memo: memo.try_into().unwrap(),
            nftId: nft_id,
        });

        add_action_to_transaction(
            <Nft::action_structs::debit as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn burn(nft_id: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::burn)?;

        let packed_args = psio::to_pssz(&Nft::action_structs::burn { nftId: nft_id });

        add_action_to_transaction(
            <Nft::action_structs::burn as psio::interface::Method>::NAME,
            &packed_args,
        )
    }
}

impl UserConfig for NftPlugin {
    fn enable_user_auto_debit(issuer: String, enable: bool) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::enable_user_auto_debit)?;

        let packed_args = psio::to_pssz(&Nft::action_structs::setAutoDebit {
            issuer: issuer.parse().unwrap(),
            autodebit: enable,
        });

        add_action_to_transaction(
            <Nft::action_structs::setAutoDebit as psio::interface::Method>::NAME,
            &packed_args,
        )
    }
}

impl Authorized for NftPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::graphql,
            vec!["accounts".into()],
        )?;

        post_graphql_get_json(&query)
    }
}

bindings::export!(NftPlugin with_types_in bindings);
