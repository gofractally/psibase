use crate::Error;
use crate::bindings::tokens2::plugin as TokensPlugin;
use crate::errors::ErrorType;
use psibase::services::token_types::Decimal;
use psibase_plugin::host::server;
use serde::Deserialize;
use std::str::FromStr;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserResourcesResponse {
    data: UserResourcesData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserResourcesData {
    user_resources: UserResources,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserResources {
    balance: Decimal,
    buffer_capacity: Decimal,
    auto_fill_threshold_percent: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FuelResponse {
    data: FuelData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FuelData {
    user_resources: Fuel,
}

/// What an account has to spend on resources: its credit with the billing
/// service and what waits in its fuel escrow.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fuel {
    pub balance: Decimal,
    pub credit: Decimal,
    pub escrow: Decimal,
    pub billing_events: u8,
}

pub fn get_fuel(account: &str) -> Result<Fuel, Error> {
    let query = format!(
        r#"query {{
            userResources(account: "{}") {{
                balance
                credit
                escrow
                billingEvents
            }}
        }}"#,
        account
    );
    let response_str = server::post_graphql_get_json(&query)?;
    let response: FuelResponse = serde_json::from_str(&response_str).map_err(|e| -> Error {
        ErrorType::QueryError(format!("Failed to parse GraphQL response: {}", e)).into()
    })?;
    Ok(response.data.user_resources)
}

pub fn get_user_resources(account: &str) -> Result<(u64, u64, u64), Error> {
    let query = format!(
        r#"query {{
            userResources(account: "{}") {{
                balance
                bufferCapacity
                autoFillThresholdPercent
            }}
        }}"#,
        account
    );

    let response_str = server::post_graphql_get_json(&query)?;
    let response: UserResourcesResponse =
        serde_json::from_str(&response_str).map_err(|e| -> Error {
            ErrorType::QueryError(format!("Failed to parse GraphQL response: {}", e)).into()
        })?;

    let balance = response.data.user_resources.balance.quantity.value;
    let buffer_capacity = response.data.user_resources.buffer_capacity.quantity.value;
    let auto_fill_threshold = response.data.user_resources.auto_fill_threshold_percent;

    Ok((balance, buffer_capacity, auto_fill_threshold))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BillingConfigResponse {
    data: BillingConfigData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BillingConfigData {
    get_billing_config: Option<InternalBillingConfig>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InternalBillingConfig {
    enabled: bool,
    fee_receiver: Option<String>,
    token: Option<u32>,
}

pub struct BillingConfig {
    pub enabled: bool,
    pub fee_receiver: Option<String>,
    /// The token resources are billed in; none before billing is initialized.
    pub token: Option<u32>,
}

pub fn get_billing_config() -> Result<BillingConfig, Error> {
    let query = r#"query {
        getBillingConfig {
            enabled
            feeReceiver
            token
        }
    }"#;

    let response_str = server::post_graphql_get_json(query)?;
    let response: BillingConfigResponse =
        serde_json::from_str(&response_str).map_err(|e| -> Error {
            ErrorType::QueryError(format!("Failed to parse GraphQL response: {}", e)).into()
        })?;

    let config = response
        .data
        .get_billing_config
        .unwrap_or(InternalBillingConfig {
            enabled: false,
            fee_receiver: None,
            token: None,
        });

    Ok(BillingConfig {
        enabled: config.enabled,
        fee_receiver: config.fee_receiver.filter(|s| !s.trim().is_empty()),
        token: config.token,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewAccountFuelResponse {
    data: NewAccountFuelData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewAccountFuelData {
    new_account_fuel: Option<Decimal>,
}

/// What the signed-in user pays to fuel an account they create, in the
/// billing token's units; none while billing is off.
pub fn new_account_fuel() -> Result<Option<Decimal>, Error> {
    let response_str = server::post_graphql_get_json("query { newAccountFuel }")?;
    let response: NewAccountFuelResponse =
        serde_json::from_str(&response_str).map_err(|e| -> Error {
            ErrorType::QueryError(format!("Failed to parse GraphQL response: {}", e)).into()
        })?;
    Ok(response.data.new_account_fuel)
}

pub fn billing_enabled() -> Result<bool, Error> {
    Ok(get_billing_config()?.enabled)
}

/// How much of the billing token the signed-in user has to refill with.
pub fn refill_funds() -> Result<u64, Error> {
    let Some(token_id) = get_billing_config()?.token else {
        return Ok(0);
    };

    // The one token's balance, by its key: a list of the user's balances is a
    // page of them, and the billing token need not be on the first.
    let Some(row) = TokensPlugin::helpers::get_user_balance(token_id)? else {
        return Ok(0);
    };

    Ok(Decimal::from_str(&row.balance)
        .map_err(|e| ErrorType::QueryError(format!("Failed to parse balance: {e}")))?
        .quantity
        .value)
}
