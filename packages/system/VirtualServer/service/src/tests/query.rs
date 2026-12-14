use psibase::{services::token_types::Decimal, AccountNumber};
use serde::{de::DeserializeOwned, Deserialize};

use crate::tables::tables::{NetworkVariables, ServerSpecs};
use crate::Wrapper;

/// Runs a GraphQL query against `service` and deserializes `data[field]` into `T`.
pub(super) fn query<T: DeserializeOwned>(
    chain: &psibase::Chain,
    service: AccountNumber,
    field: &str,
    query: &str,
) -> Result<T, psibase::Error> {
    let mut v: serde_json::Value = chain.graphql(service, query)?;
    Ok(serde_json::from_value(v["data"][field].take())?)
}

/// Same as `query`, but with a bearer auth token.
fn query_auth<T: DeserializeOwned>(
    chain: &psibase::Chain,
    service: AccountNumber,
    field: &str,
    query: &str,
    auth_token: &str,
) -> Result<T, psibase::Error> {
    let mut v: serde_json::Value = chain.graphql_auth(service, query, auth_token)?;
    Ok(serde_json::from_value(v["data"][field].take())?)
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub(super) struct BillingConfig {
    pub feeReceiver: String,
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub(super) struct UserResources {
    pub balance: Decimal,
    pub credit: Decimal,
    pub escrow: Decimal,
    pub bufferCapacity: Decimal,
    pub balanceUnits: String,
    pub creditUnits: String,
    pub escrowUnits: String,
    pub bufferCapacityUnits: String,
    pub billingEvents: u8,
}

/// One record of an account's billing in the history (`billedHistory`).
#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub(super) struct BilledRecord {
    pub account: String,
    pub reserve: bool,
    pub netBytes: u64,
    pub cpuMs: u64,
    pub diskBytes: i64,
    pub netCost: String,
    pub cpuCost: String,
    pub diskCost: String,
    pub cost: String,
    pub costUnits: String,
    pub creditUnits: String,
    pub reserved: u64,
    pub paid: u64,
    pub costBasisUnits: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DiskPricingState {
    pub remaining_capacity: u64,
    pub max_capacity: u64,
    pub max_reserve: Decimal,
    pub curve_d: u64,
    /// The billing tokens the curve holds.
    pub collateral: Decimal,
    /// Bytes reserved and unused, all accounts.
    pub reserved: u64,
    /// Bytes stored that nobody paid for.
    pub unpaid: u64,
    /// Per MB.
    pub spot_price: Decimal,
}

pub(super) fn get_billing_config(chain: &psibase::Chain) -> Result<BillingConfig, psibase::Error> {
    query(
        chain,
        Wrapper::SERVICE,
        "getBillingConfig",
        r#"query { getBillingConfig { feeReceiver } }"#,
    )
}

pub(super) fn get_user_resources(
    chain: &psibase::Chain,
    account: AccountNumber,
    auth_token: &str,
) -> Result<UserResources, psibase::Error> {
    let resources: UserResources = query_auth(
        chain,
        Wrapper::SERVICE,
        "userResources",
        &format!(
            r#"query {{ userResources(account: "{account}") {{ balance credit escrow bufferCapacity balanceUnits creditUnits escrowUnits bufferCapacityUnits billingEvents }} }}"#
        ),
        auth_token,
    )?;
    // The whole-number forms are the same amounts, with no point and no
    // dependence on the precision.
    assert_eq!(
        resources.balanceUnits,
        resources.balance.quantity.value.to_string()
    );
    assert_eq!(
        resources.bufferCapacityUnits,
        resources.bufferCapacity.quantity.value.to_string()
    );
    // What an account has is its credit and what waits in its escrow, and
    // each is told.
    assert_eq!(
        resources.creditUnits,
        resources.credit.quantity.value.to_string()
    );
    assert_eq!(
        resources.escrowUnits,
        resources.escrow.quantity.value.to_string()
    );
    assert_eq!(
        resources.balance.quantity.value,
        resources.credit.quantity.value + resources.escrow.quantity.value
    );
    Ok(resources)
}

pub(super) fn get_server_specs(chain: &psibase::Chain) -> ServerSpecs {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Wire {
        net_bps: u64,
        storage_bytes: u64,
    }
    let w: Wire = query(
        chain,
        Wrapper::SERVICE,
        "getServerSpecs",
        r#"query { getServerSpecs { netBps storageBytes } }"#,
    )
    .unwrap();
    ServerSpecs {
        net_bps: w.net_bps,
        storage_bytes: w.storage_bytes,
    }
}

pub(super) fn get_network_vars(chain: &psibase::Chain) -> NetworkVariables {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Wire {
        block_replay_factor: u8,
        per_block_sys_cpu_ns: u64,
        obj_storage_bytes: u64,
        subj_storage_bytes: u64,
    }
    let w: Wire = query(
        chain,
        Wrapper::SERVICE,
        "getNetworkVariables",
        r#"query { getNetworkVariables { blockReplayFactor perBlockSysCpuNs objStorageBytes subjStorageBytes } }"#,
    )
    .unwrap();
    NetworkVariables {
        block_replay_factor: w.block_replay_factor,
        per_block_sys_cpu_ns: w.per_block_sys_cpu_ns,
        obj_storage_bytes: w.obj_storage_bytes,
        subj_storage_bytes: w.subj_storage_bytes,
    }
}

const DISK_PRICING_QUERY: &str = r#"query {
    diskPricing {
        remainingCapacity
        maxCapacity
        maxReserve
        curveD
        collateral
        reserved
        unpaid
        spotPrice
        utilizationPct
        giveBackFeePpm
    }
}"#;

pub(super) fn get_disk_state(chain: &psibase::Chain) -> DiskPricingState {
    query(chain, Wrapper::SERVICE, "diskPricing", DISK_PRICING_QUERY).unwrap()
}

/// The records of `account`'s billing that the network keeps, oldest
/// first: none for an account that has not asked for them.
pub(super) fn get_billed_history(
    chain: &psibase::Chain,
    account: AccountNumber,
    auth_token: &str,
) -> Vec<BilledRecord> {
    let mut result: serde_json::Value = chain
        .graphql_auth(
            Wrapper::SERVICE,
            &format!(
                r#"query {{
                    billedHistory(account: "{account}", last: 1000) {{
                        edges {{ node {{ account reserve netBytes cpuMs diskBytes netCost cpuCost diskCost cost costUnits creditUnits reserved paid costBasisUnits }} }}
                    }}
                }}"#
            ),
            auth_token,
        )
        .unwrap();
    assert!(result["errors"].is_null(), "{}", result["errors"]);
    result["data"]["billedHistory"]["edges"]
        .as_array_mut()
        .expect("billedHistory")
        .iter_mut()
        .map(|edge| serde_json::from_value(edge["node"].take()).unwrap())
        .collect()
}

pub(super) fn get_invite_cost(
    chain: &psibase::Chain,
    num_accounts: u16,
    auth_token: &str,
) -> Result<String, psibase::Error> {
    query_auth(
        chain,
        psibase::services::invite::SERVICE,
        "getInviteCost",
        &format!(r#"query {{ getInviteCost(numAccounts: {num_accounts}) }}"#),
        auth_token,
    )
}
