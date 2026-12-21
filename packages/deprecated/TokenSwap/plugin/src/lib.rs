#[allow(warnings)]
mod bindings;

mod find_path;
use std::str::FromStr;

use bindings::exports::token_swap::plugin::authorized::Guest as Authorized;
use bindings::exports::token_swap::plugin::liquidity::Guest as Liquidity;
use bindings::exports::token_swap::plugin::swap::Guest as Swap;

use bindings::host::http::api as server;
use bindings::host::types::types::Error;
use bindings::transact::plugin::api::add_action_to_transaction;

use bindings::tokens::plugin::helpers::decimal_to_u64;
use bindings::tokens::plugin::user::credit;
use psibase::define_trust;


mod graphql;

mod errors;
use errors::ErrorType;
use psibase::services::token_types::{Decimal, Quantity};

use psibase::services::token_swap::{mul_div, quote_deposit, PPM};

use crate::{
    bindings::{
        exports::token_swap::plugin::liquidity::{Pool as WitPool, TokenAmount},
        token_swap::plugin::types::Path,
        tokens::plugin::helpers::u64_to_decimal,
    },
    find_path::{find_path, GraphPool},
    graphql::{fetch_all_pools, GraphQLPool},
    trust::{assert_authorized_with_whitelist, FunctionName},
};

define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "
            - Performing token swaps
            - Creating new liquidity pools
            - Adding and removing liquidity to / from pools
        ",
    }
    functions {
        None => [quote, quote_lp, quote_remove_liquidity, quote_add_liquidity, quote_single_sided_remove],
        High => [swap, new_pool, add_liquidity, remove_liquidity],
    }
}

struct TokenSwapPlugin;

fn reserve_amount_to_quantity(reserve_amount: TokenAmount) -> Result<Quantity, Error> {
    decimal_to_u64(reserve_amount.token_id, &reserve_amount.amount).map(|amount| amount.into())
}

fn assert_authed(function: FunctionName) -> Result<(), Error> {
    assert_authorized_with_whitelist(function, vec!["homepage".into()])
}

fn credit_to_service(amount: TokenAmount, memo: &str) -> Result<Quantity, Error> {
    credit(
        amount.token_id,
        &token_swap::SERVICE.to_string(),
        &amount.amount,
        memo,
    )?;

    reserve_amount_to_quantity(amount)
}

impl From<GraphQLPool> for WitPool {
    fn from(graph_pool: GraphQLPool) -> Self {
        Self {
            id: graph_pool.liquidity_token,
            liquidity_token: graph_pool.liquidity_token,
            liquidity_token_supply: graph_pool.liquidity_token_supply.to_string(),
            token_a_id: graph_pool.reserve_a.token_id,
            token_a_fee_ppm: graph_pool.reserve_a.fee_ppm,
            a_balance: graph_pool.reserve_a.balance.to_string(),
            token_b_id: graph_pool.reserve_b.token_id,
            token_b_fee_ppm: graph_pool.reserve_b.fee_ppm,
            b_balance: graph_pool.reserve_b.balance.to_string(),
        }
    }
}

impl Swap for TokenSwapPlugin {
    fn quote(
        pools: Option<Vec<WitPool>>,
        from_amount: TokenAmount,
        to_token: u32,
        slippage: u32,
        max_hops: u8,
    ) -> Result<Path, Error> {
        assert_authed(FunctionName::quote)?;
        if slippage > PPM {
            return Err(errors::ErrorType::SlippageTooHigh(slippage).into());
        }

        let pools = if let Some(pools) = pools {
            pools
                .into_iter()
                .map(|pool| GraphPool::from(pool))
                .collect()
        } else {
            fetch_all_pools()?
                .into_iter()
                .map(|pool| GraphPool::from(pool))
                .collect()
        };

        let (pools, return_amount, slippage_ppm, path_was_found) = find_path(
            pools,
            from_amount.token_id,
            reserve_amount_to_quantity(from_amount)?,
            to_token,
            max_hops,
        );

        if pools.len() == 0 {
            if path_was_found {
                return Err(ErrorType::InsufficientLiquidity.into());
            } else {
                return Err(ErrorType::InsufficientPools.into());
            }
        }

        let pool_ids = pools.into_iter().map(|pool| pool.id).collect();

        let tolerable_slippage_amount =
            (return_amount.value as u128 * slippage as u128 / PPM as u128) as u64;

        Ok(Path {
            to_return: u64_to_decimal(to_token, return_amount.value)?,
            minimum_return: u64_to_decimal(
                to_token,
                (return_amount.value - tolerable_slippage_amount).max(1),
            )?,
            pools: pool_ids,
            slippage: slippage_ppm,
        })
    }

    fn swap(pools: Vec<String>, amount_in: TokenAmount, min_return: TokenAmount) -> Result<(), Error> {
        assert_authed(FunctionName::swap)?;
        if pools.len() == 0 {
            return Err(ErrorType::InsufficientPools.into());
        }

        // Parse using the output token's precision before queuing the input credit.
        let token_out = min_return.token_id;
        let min_return = reserve_amount_to_quantity(min_return)?;
        let pools = pools.into_iter()
            .map(|id| id.parse::<u32>().map_err(|_| ErrorType::InvalidFormat(id)))
            .collect::<Result<Vec<_>, _>>()?;
        let packed_args = psio::to_pssz(&token_swap::action_structs::swap {
            token_in: amount_in.token_id,
            amount_in: credit_to_service(amount_in, "Swap start")?,
            token_out,
            min_return,
            pools,
        });

        add_action_to_transaction(<token_swap::action_structs::swap as psio::interface::Method>::NAME, &packed_args)
    }
}

impl Liquidity for TokenSwapPlugin {
    fn new_pool(
        a_deposit: TokenAmount,
        b_deposit: TokenAmount,
        nft_id: Option<u32>,
    ) -> Result<(), Error> {
        assert_authed(FunctionName::new_pool)?;

        let packed_args = psio::to_pssz(&token_swap::action_structs::new_pool {
            token_a: a_deposit.token_id,
            token_b: b_deposit.token_id,
            token_a_amount: credit_to_service(a_deposit, "Initial liquidity deposit")?,
            token_b_amount: credit_to_service(b_deposit, "Initial liquidity deposit")?,
            nft_id,
        });

        add_action_to_transaction(
            <token_swap::action_structs::new_pool as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn add_liquidity(
        pool_id: u32,
        first_deposit: TokenAmount,
        second_deposit: TokenAmount,
        min_lp: String,
    ) -> Result<(), Error> {
        assert_authed(FunctionName::add_liquidity)?;

        let packed_args = psio::to_pssz(&token_swap::action_structs::add_liquidity {
            pool_id,
            min_lp: decimal_to_u64(pool_id, &min_lp)?.into(),
            token_a: first_deposit.token_id,
            token_b: second_deposit.token_id,
            amount_a: credit_to_service(first_deposit, "Liquidity deposit")?,
            amount_b: credit_to_service(second_deposit, "Liquidity deposit")?,
        });

        add_action_to_transaction(
            <token_swap::action_structs::add_liquidity as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn quote_lp(pool: WitPool, a: TokenAmount, b: TokenAmount) -> Result<String, Error> {
        assert_authed(FunctionName::quote_lp)?;
        let (ra, rb) = match (a.token_id, b.token_id) {
            ids if ids == (pool.token_a_id, pool.token_b_id) => (&pool.a_balance, &pool.b_balance),
            ids if ids == (pool.token_b_id, pool.token_a_id) => (&pool.b_balance, &pool.a_balance),
            _ => return Err(ErrorType::TokenDoesNotExist.into()),
        };
        let (_, _, minted) = quote_deposit(
            decimal_to_u64(a.token_id, &a.amount)?.into(),
            decimal_to_u64(b.token_id, &b.amount)?.into(),
            decimal_to_u64(a.token_id, ra)?.into(),
            decimal_to_u64(b.token_id, rb)?.into(),
            decimal_to_u64(pool.id, &pool.liquidity_token_supply)?.into(),
        );
        u64_to_decimal(pool.id, minted.value)
    }

    fn quote_single_sided_remove(
        pool: WitPool,
        user_pool_token_balance: Option<String>,
        desired_amount: TokenAmount,
    ) -> Result<(TokenAmount, TokenAmount, TokenAmount), Error> {
        assert_authed(FunctionName::quote_remove_liquidity)?;

        let a_balance = Decimal::from_str(&pool.a_balance).unwrap();
        let b_balance = Decimal::from_str(&pool.b_balance).unwrap();
        let pool_id = pool.id;
        let pool_token_supply = Decimal::from_str(&pool.liquidity_token_supply).unwrap();
        let pool_token_precision = pool_token_supply.precision;
        let pool_token_quantity = pool_token_supply.quantity;

        let wanted_reserve = if desired_amount.token_id == pool.token_a_id {
            a_balance
        } else if desired_amount.token_id == pool.token_b_id {
            b_balance
        } else {
            return Err(ErrorType::TokenDoesNotExist.into());
        };

        let desired_qty = reserve_amount_to_quantity(desired_amount)?;

        if desired_qty > wanted_reserve.quantity {
            return Err(ErrorType::DesiredHigherThanReserve.into());
        }

        let mut required_pool_tokens =
            mul_div(desired_qty, pool_token_quantity, wanted_reserve.quantity);

        if let Some(user_pool_token_balance) = user_pool_token_balance {
            required_pool_tokens = required_pool_tokens
                .min(decimal_to_u64(pool.liquidity_token, &user_pool_token_balance)?.into())
        }

        let pool_tokens_dec = Decimal::new(required_pool_tokens, pool_token_precision).to_string();

        let (a_amount, b_amount) =
            Self::quote_remove_liquidity(pool.into(), pool_tokens_dec.clone())?;

        let pool_token_amount = TokenAmount {
            amount: pool_tokens_dec,
            token_id: pool_id,
        };

        Ok((pool_token_amount, a_amount, b_amount))
    }

    fn remove_liquidity(amount: TokenAmount, min_a: TokenAmount, min_b: TokenAmount) -> Result<(), Error> {
        assert_authed(FunctionName::remove_liquidity)?;

        let packed_args = psio::to_pssz(&token_swap::action_structs::remove_liquidity {
            pool_id: amount.token_id,
            min_a: (min_a.token_id, reserve_amount_to_quantity(min_a)?),
            min_b: (min_b.token_id, reserve_amount_to_quantity(min_b)?),
            lp_amount: credit_to_service(amount, "Liquidity removal")?,
        });

        add_action_to_transaction(
            <token_swap::action_structs::remove_liquidity as psio::interface::Method>::NAME,
            &packed_args,
        )
    }

    fn quote_remove_liquidity(
        pool: WitPool,
        amount: String,
    ) -> Result<(TokenAmount, TokenAmount), Error> {
        assert_authed(FunctionName::quote_remove_liquidity)?;

        let lp_supply = Decimal::from_str(&pool.liquidity_token_supply).unwrap();

        let liquidity_amount = Quantity::from_str(&amount, lp_supply.precision)
            .map_err(|error| ErrorType::InvalidFormat(error.to_string()))?;

        let a_reserve = Decimal::from_str(&pool.a_balance).unwrap();
        let b_reserve = Decimal::from_str(&pool.b_balance).unwrap();

        let a_amount = mul_div(liquidity_amount, a_reserve.quantity, lp_supply.quantity);
        let b_amount = mul_div(liquidity_amount, b_reserve.quantity, lp_supply.quantity);

        Ok((
            TokenAmount {
                amount: Decimal::new(a_amount, a_reserve.precision).to_string(),
                token_id: pool.token_a_id,
            },
            TokenAmount {
                amount: Decimal::new(b_amount, b_reserve.precision).to_string(),
                token_id: pool.token_b_id,
            },
        ))
    }

    fn quote_add_liquidity(pool: WitPool, amount: TokenAmount) -> Result<String, Error> {
        assert_authed(FunctionName::quote_add_liquidity)?;

        let (quoting_token, opposing_token) = if pool.token_a_id == amount.token_id {
            (pool.token_a_id, pool.token_b_id)
        } else if pool.token_b_id == amount.token_id {
            (pool.token_b_id, pool.token_a_id)
        } else {
            return Err(ErrorType::TokenDoesNotExist.into());
        };

        let quoting_amount = reserve_amount_to_quantity(amount)?;

        let pool = GraphPool::from(pool);

        let (quoting_reserve, opposing_reserve) = if quoting_token == pool.token_a {
            (pool.reserve_a, pool.reserve_b)
        } else {
            (pool.reserve_b, pool.reserve_a)
        };

        let expected_balance = mul_div(quoting_amount, opposing_reserve, quoting_reserve);

        u64_to_decimal(opposing_token, expected_balance.value)
    }
}

impl Authorized for TokenSwapPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        server::post_graphql_get_json(&query)
    }
}

bindings::export!(TokenSwapPlugin with_types_in bindings);
