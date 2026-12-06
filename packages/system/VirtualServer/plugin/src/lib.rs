#[allow(warnings)]
mod bindings;

mod errors;
mod query;
use errors::ErrorType;

use bindings::exports::virtual_server::plugin as Exports;
use Exports::types::{CpuPricingParams, FuelBalance, FuelQuote, NetPricingParams, NetworkVariables, ServerSpecs};
use Exports::{
    admin::Guest as Admin, authorized::Guest as Authorized, billing::Guest as Billing,
    transact::Guest as TransactInterface,
};

use bindings::host::accounts as HostAccounts;
use bindings::tokens2::plugin as TokensPlugin;
use psibase::services::virtual_server::KIND_FUEL;
use psibase::AccountNumber;
use psibase_plugin::*;

use psibase::services::token_types::{Precision, Quantity};
use virtual_server::tables::tables::{self as ServiceTables};
use virtual_server::Wrapper as VirtualServer;
use virtual_server::DEFAULT_AUTO_FILL_THRESHOLD_PERCENT;

struct VirtualServerPlugin;

fn assert_caller(allowed: &[&str], context: &str) {
    let sender = host::client::get_sender();
    assert!(
        allowed.contains(&sender.as_str()),
        "{} can only be called by {:?}",
        context,
        allowed
    );
}

fn to_ppm(pct: String) -> Result<u32, Error> {
    let ppm = Quantity::from_str(&pct, Precision::new(4).unwrap())
        .map(|amount| amount.value)
        .map_err(|error| ErrorType::ConversionError(error.to_string()))?;

    if ppm > 1_000_000 {
        return Err(ErrorType::Overflow.into());
    }

    Ok(ppm as u32)
}

/// The token resources are billed in.
fn get_token() -> Result<u32, Error> {
    query::get_billing_config()?
        .token
        .ok_or_else(|| -> Error { ErrorType::BillingTokenNotFound.into() })
}

impl Admin for VirtualServerPlugin {
    fn init_billing(fee_receiver: String, token_id: u32) -> Result<(), Error> {
        assert_caller(&["config"], "init_billing");

        VirtualServer::add_to_tx().init_billing(fee_receiver.parse().unwrap(), token_id);
        Ok(())
    }

    fn set_specs(specs: ServerSpecs) -> Result<(), Error> {
        assert_caller(&["config"], "set_specs");

        VirtualServer::add_to_tx().set_specs(ServiceTables::ServerSpecs {
            net_bps: specs.net_bps,
            storage_bytes: specs.storage_bytes,
        });
        Ok(())
    }

    fn set_network_variables(variables: NetworkVariables) -> Result<(), Error> {
        assert_caller(&["config"], "set_network_variables");
        VirtualServer::add_to_tx().set_network_variables(ServiceTables::NetworkVariables {
            block_replay_factor: variables.block_replay_factor,
            per_block_sys_cpu_ns: variables.per_block_sys_cpu_ns,
            obj_storage_bytes: variables.obj_storage_bytes,
            subj_storage_bytes: variables.subj_storage_bytes,
        });
        Ok(())
    }

    fn enable_billing() -> Result<(), Error> {
        assert_caller(&["config"], "enable_billing");

        VirtualServer::add_to_tx().enable_billing();
        Ok(())
    }

    fn set_cpu_pricing_params(params: CpuPricingParams) -> Result<(), Error> {
        assert_caller(&["config"], "set_cpu_pricing_params");

        let add_to_tx = VirtualServer::add_to_tx();
        add_to_tx.cpu_thresholds(to_ppm(params.idle_pct)?, to_ppm(params.congested_pct)?);
        add_to_tx.cpu_rates(params.doubling_time_sec, params.halving_time_sec);
        add_to_tx.cpu_blocks_avg(params.num_blocks_to_average);
        add_to_tx.cpu_min_unit(params.min_billable_unit_ns);

        Ok(())
    }

    fn set_net_pricing_params(params: NetPricingParams) -> Result<(), Error> {
        assert_caller(&["config"], "set_net_pricing_params");

        let add_to_tx = VirtualServer::add_to_tx();
        add_to_tx.net_thresholds(to_ppm(params.idle_pct)?, to_ppm(params.congested_pct)?);
        add_to_tx.net_rates(params.doubling_time_sec, params.halving_time_sec);
        add_to_tx.net_blocks_avg(params.num_blocks_to_average);
        add_to_tx.net_min_unit(params.min_billable_unit_bits);

        Ok(())
    }

    fn reg_res_provider(app: String, accepted: Vec<String>) -> Result<(), Error> {
        assert_caller(&["config"], "reg_res_provider");
        let app = AccountNumber::from_exact(&app)
            .map_err(|e| ErrorType::ConversionError(e.to_string()))?;
        VirtualServer::add_to_tx().reg_res_provider(app, accepted);
        Ok(())
    }

    fn unreg_res_provider() -> Result<(), Error> {
        assert_caller(&["config"], "unreg_res_provider");
        VirtualServer::add_to_tx().unreg_res_provider();
        Ok(())
    }
}

// Refills to the specified capacity, or if not specified, to the user's current
// buffer capacity.
// If `force` is true, the refill will occur regardless of the user's current balance.
// If `force` is false, the refill will only occur if the user's current resource balance
//   is less than the minimum threshold (a percentage of their total capacity).
//
// `at_most` is what the user has to refill with, when the refill is one they
// did not ask for: it then takes no more than that, and nothing at all if
// there is nothing, so that an automatic refill the user cannot afford in
// full never fails the action it travels with. The action runs on the fuel
// there is.
fn refill_to_capacity(capacity: Option<u64>, force: bool, at_most: Option<u64>) -> Result<(), Error> {
    let token_id = get_token()?;

    // Calculate amount to refill
    let user = HostAccounts::api::get_current_user()
        .ok_or_else(|| -> Error { ErrorType::NotLoggedIn.into() })?;
    let (balance, current_capacity, auto_fill_threshold) = query::get_user_resources(&user)?;
    let capacity = capacity.unwrap_or(current_capacity);

    // If not forcing, only refill if the user's current balance is below minimum
    if !force {
        if auto_fill_threshold == 0 {
            return Ok(());
        }

        let minimum = capacity * auto_fill_threshold / 100;
        if balance >= minimum {
            return Ok(());
        }
    }

    let mut amount = capacity.saturating_sub(balance);
    if let Some(at_most) = at_most {
        amount = amount.min(at_most);
    }
    if amount == 0 {
        return Ok(());
    }

    let amount_str = TokensPlugin::helpers::u64_to_decimal(token_id, amount)?;

    // Refill: a transfer from the user's balance into their fuel, which the
    // resource service holds (`vserver.<user>.fuel`). The service is not part
    // of it; the action after it only raises the CPU limit of the transaction
    // the refill travels in to what the fuel then affords.
    TokensPlugin::transfer::deposit(
        token_id,
        &host::client::get_receiver(),
        KIND_FUEL,
        &amount_str,
        "Refilling resource buffer",
    )?;
    VirtualServer::add_to_tx().refresh_res();

    Ok(())
}

impl Billing for VirtualServerPlugin {
    fn fuel() -> Result<Option<FuelBalance>, Error> {
        // An account's fuel is its own: told to the pages that show an
        // account what it has, not to any app.
        assert_caller(
            &["homepage", "config", "explorer", "tokens2", &host::client::get_receiver()],
            "fuel",
        );
        let Some(user) = HostAccounts::api::get_current_user() else {
            return Ok(None);
        };
        let Some(token) = query::get_billing_config()?.token else {
            return Ok(None);
        };
        let fuel = query::get_fuel(&user)?;
        Ok(Some(FuelBalance {
            token,
            total: fuel.balance.to_string(),
            credit: fuel.credit.to_string(),
            waiting: fuel.escrow.to_string(),
            billing_events: fuel.billing_events,
        }))
    }

    fn set_billing_events(events: u8) -> Result<(), Error> {
        assert_caller(
            &["homepage", "config", "tokens2", &host::client::get_receiver()],
            "set_billing_events",
        );
        VirtualServer::add_to_tx().set_billing_events(events);
        Ok(())
    }

    fn fill_gas_tank() -> Result<(), Error> {
        assert_caller(
            &["homepage", "config", &host::client::get_receiver()],
            "fill_gas_tank",
        );

        refill_to_capacity(None, true, None) // Uses user's current capacity
    }

    fn resize_and_fill_gas_tank(new_capacity: String) -> Result<(), Error> {
        assert_caller(
            &["homepage", &host::client::get_receiver()],
            "resize_and_fill_gas_tank",
        );

        let token_id = get_token()?;
        let capacity = TokensPlugin::helpers::decimal_to_u64(token_id, &new_capacity)?;
        VirtualServer::add_to_tx().conf_buffer(Some(ServiceTables::BufferConfig {
            capacity,
            threshold_percent: DEFAULT_AUTO_FILL_THRESHOLD_PERCENT,
        }));

        refill_to_capacity(Some(capacity), true, None)
    }

    fn new_account_fuel() -> Result<Option<FuelQuote>, Error> {
        // It says whether the user's balance reaches an amount: for the pages
        // that create accounts, not for any app.
        let mut callers = Self::ACCOUNT_CREATORS.to_vec();
        let receiver = host::client::get_receiver();
        callers.push(&receiver);
        assert_caller(&callers, "new_account_fuel");

        let Some(amount) = query::new_account_fuel()? else {
            return Ok(None);
        };
        let symbol = TokensPlugin::queries::token(get_token()?)?
            .map(|token| token.symbol)
            .unwrap_or_default();
        Ok(Some(FuelQuote {
            amount: amount.to_string(),
            symbol,
            affordable: query::refill_funds()? >= amount.quantity.value,
        }))
    }

    fn fuel_new_account(account: String) -> Result<(), Error> {
        let mut callers = Self::ACCOUNT_CREATORS.to_vec();
        let receiver = host::client::get_receiver();
        callers.push(&receiver);
        assert_caller(&callers, "fuel_new_account");

        let Some(amount) = query::new_account_fuel()? else {
            return Ok(());
        };
        if query::refill_funds()? < amount.quantity.value {
            return Err(ErrorType::CannotFuelNewAccount(amount.to_string()).into());
        }
        let token_id = get_token()?;
        TokensPlugin::transfer::deposit_for(
            token_id,
            &receiver,
            &account,
            KIND_FUEL,
            &amount.to_string(),
            &format!("Fuel for the new account {}", account),
        )
    }

    fn donate_gas(user: String, amount: String) -> Result<(), Error> {
        assert_caller(
            &["homepage", &host::client::get_receiver()],
            "fill_gas_tank_for",
        );

        // Fuel for someone else is one transfer, from the donor's balance into
        // `vserver.<user>.fuel`. The resource service takes no part in it.
        let token_id = get_token()?;
        TokensPlugin::transfer::deposit_for(
            token_id,
            &host::client::get_receiver(),
            &user,
            KIND_FUEL,
            &amount,
            &format!("Subsidizing resources for {}", user),
        )
    }
}

impl VirtualServerPlugin {
    // The pages on which an account creates another: the sign-in page calls
    // auth-sig's plugin, which calls this.
    const ACCOUNT_CREATORS: [&'static str; 4] = ["auth-sig", "accounts", "supervisor", "homepage"];
}

impl TransactInterface for VirtualServerPlugin {
    fn auto_fill_gas_tank(account: String) -> Result<(), Error> {
        assert_caller(&["transact"], "auto_fill_gas_tank");

        let user = HostAccounts::api::get_current_user();
        if !query::billing_enabled()? || user.is_none() || user.unwrap() != account {
            return Ok(());
        }

        let funds = query::refill_funds()?;
        if funds == 0 {
            return Ok(());
        }

        refill_to_capacity(None, false, Some(funds))
    }
}

impl Authorized for VirtualServerPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        assert_caller(
            &["homepage", "config", "explorer", &virtual_server::SERVICE.to_string()],
            "authorized::graphql",
        );

        host::server::post_graphql_get_json(&query)
    }

    fn get_billing_config() -> Result<Exports::types::BillingConfig, Error> {
        assert_caller(
            &["homepage", "config", &virtual_server::SERVICE.to_string()],
            "authorized::get_billing_config",
        );

        let config = query::get_billing_config()?;
        Ok(Exports::types::BillingConfig {
            fee_receiver: config.fee_receiver,
            enabled: config.enabled,
        })
    }
}

bindings::export!(VirtualServerPlugin with_types_in bindings);
