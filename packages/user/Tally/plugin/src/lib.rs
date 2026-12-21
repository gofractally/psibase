#[allow(warnings)]
mod bindings;

use bindings::exports::tally::plugin::api::{
    CashDirection, ClaimSide, CreatedInvite, FxBound, FxSide, Guest as Api, RequestKind,
    TokenSellLeg,
};
use bindings::exports::tally::plugin::authorized::Guest as Authorized;
use bindings::exports::tally::plugin::helpers::Guest as Helpers;
use bindings::host::types::types::Error;
use bindings::transact::plugin::api::add_action_to_transaction;

use psibase::define_trust;
use psibase::fracpack::Pack;
use psibase::services::tokens::{Decimal, Precision, Quantity};
use psibase::{AccountNumber, Memo, TimePointSec};

mod errors;
use errors::ErrorType;

mod query {
    pub mod fetch_asset;
}

define_trust! {
    descriptions {
        Low => "
            - Convert amounts using asset precision
            - Ask Tally for a private path quote as the signed-in user (hops are sealed, not shown)
        ",
        Medium => "
            - Post or remove credit lines, book-auths, forward offers, claim offers, and currency policies
            - Deposit, book an authorized expense, forgive, and convert obligations
            - Create or cancel invoices and please-book requests
            - Create, settle, or cancel expense groups and add, edit, or remove expenses
            - Add group members and create, renew, or revoke group invites
            - Create or cancel a repeating payment
            - Buy or sell claims under a posted claim offer
            - Post cash quotes (an out quote may put tokens in your cash vault), withdraw from the cash vault, cash_in (sell tokens from your wallet)
            - Post a Tally or token relay, change its swap fee, or remove it
            - Create or revoke Tally invites (onboard + extend a credit line and/or record a deposit you owe, one claimee)
            - Register a new asset
        ",
        High => "
            - Allow or revoke circular settlement and clear matching debts (any consenting participant can initiate it)
            - Disown a debt you owe (reduces what you owe one account; they do not sign, and it cannot be undone)
            - Pay along one path or split a payment across up to four paths
            - Swap IOUs along one or more sealed paths in one transaction
            - Take an FX order that can draw both lines
            - Pay an invoice along a path (max spend)
            - Run a repeating payment (draws the payer)
            - cash_out (draw Tally, receive tokens)
            - Swap through a token relay, or path-pay out to tokens
            - Split a token sale across multiple relays
        ",
    }
    functions {
        None => [decimal_to_quantity, quantity_to_decimal, quote_curve_out, quote_curve_in],
        Low => [graphql],
        Medium => [
            set_credit_line,
            remove_credit_line,
            set_book_auth,
            remove_book_auth,
            book,
            set_forward_offer,
            remove_forward_offer,
            set_claim_offer,
            remove_claim_offer,
            set_fx_offer,
            set_exchange_quotes,
            remove_fx_offer,
            create_request,
            cancel_request,
            create_group,
            create_invited_group,
            add_group_invite,
            renew_group_invite,
            revoke_group_invite,
            add_group_member,
            add_expense,
            edit_expense,
            remove_expense,
            settle_group,
            cancel_group,
            set_pay_auth,
            cancel_pay_auth,
            deposit,
            forgive,
            rebook_fx,
            sell_claim,
            buy_claim,
            set_cash_quote,
            remove_cash_quote,
            cash_withdraw,
            cash_in,
            set_relay,
            set_relay_fee,
            remove_relay,
            set_token_relay,
            set_token_relay_fee,
            remove_token_relay,
            create_invite,
            delete_invite,
            add_asset,
        ],
        High => [
            set_netting,
            settle,
            disown,
            take_fx,
            path_pay,
            pay_split,
            iou_swap,
            pay_inv,
            run_pay_auth,
            cash_out,
            token_relay_out,
            token_relay_in,
            path_cash,
            token_sell_path,
            token_sell_split,
        ],
    }
}

struct TallyPlugin;

fn parse_account(name: &str) -> Result<AccountNumber, Error> {
    name.parse::<AccountNumber>()
        .map_err(|_| ErrorType::InvalidAccount(name.to_string()).into())
}

fn parse_group_label(label: &str) -> Result<Memo, Error> {
    let label = label.trim();
    if label.is_empty() || label.len() > 40 {
        return Err(ErrorType::ConversionError("group label must be 1–40 bytes".into()).into());
    }
    label
        .parse()
        .map_err(|_| ErrorType::ConversionError("invalid group label".into()).into())
}

fn prepare_group_invite() -> Result<(CreatedInvite, Vec<u8>), Error> {
    let details =
        bindings::invite::plugin::inviter::prepare_new_invite(1, &tally::SERVICE.to_string())?;
    Ok((
        CreatedInvite {
            invite_token: details.invite_token,
            invite_id: details.invite_id,
        },
        details.payload,
    ))
}

fn parse_optional_account(name: Option<String>) -> Result<Option<AccountNumber>, Error> {
    let Some(name) = name else {
        return Ok(None);
    };
    let name = name.trim();
    if name.is_empty() || name == "0" {
        return Err(ErrorType::InvalidAccount(name.to_string()).into());
    }
    let account = parse_account(name)?;
    if account == AccountNumber::new(0) {
        return Err(ErrorType::InvalidAccount(name.to_string()).into());
    }
    Ok(Some(account))
}

impl From<ClaimSide> for tally::tables::ClaimSide {
    fn from(side: ClaimSide) -> Self {
        match side {
            ClaimSide::Buy => Self::Buy(()),
            ClaimSide::Sell => Self::Sell(()),
        }
    }
}

impl From<FxSide> for tally::tables::FxSide {
    fn from(side: FxSide) -> Self {
        match side {
            FxSide::Buy => Self::Buy(()),
            FxSide::Sell => Self::Sell(()),
        }
    }
}

impl From<CashDirection> for tally::tables::CashDirection {
    fn from(direction: CashDirection) -> Self {
        match direction {
            CashDirection::In => Self::In(()),
            CashDirection::Out => Self::Out(()),
        }
    }
}

fn time_point(seconds: u32) -> TimePointSec {
    TimePointSec {
        seconds: seconds as i64,
    }
}

fn queue_path_payment(
    route: String,
    amount: u64,
    min_return: u64,
    request_id: Option<u32>,
) -> Result<(), Error> {
    let packed = tally::action_structs::path_pay {
        route,
        amount: Quantity::new(amount),
        min_return: Quantity::new(min_return),
        request_id,
    }
    .packed();
    add_action_to_transaction(tally::action_structs::path_pay::ACTION_NAME, &packed)
}

fn parse_raw(amount: &str) -> Result<u64, Error> {
    amount
        .trim()
        .parse()
        .map_err(|_| ErrorType::ConversionError("amount must be a raw integer".into()).into())
}

/// Parse a human decimal (`"1.45"`) into raw units using GraphQL asset precision.
fn parse_amount(asset_id: u16, amount: &str) -> Result<Quantity, Error> {
    let asset = query::fetch_asset::fetch_asset(asset_id)?;
    let precision = asset.precision()?;
    Quantity::from_str(amount, precision)
        .map_err(|e| ErrorType::ConversionError(e.to_string()).into())
}

fn parse_amount_nonzero(asset_id: u16, amount: &str) -> Result<Quantity, Error> {
    let q = parse_amount(asset_id, amount)?;
    if q.value == 0 {
        return Err(ErrorType::AmountIsZero().into());
    }
    Ok(q)
}

fn parse_token_amount(token_id: u32, amount: &str) -> Result<Quantity, Error> {
    let precision = query::fetch_asset::fetch_token_precision(token_id)?;
    Quantity::from_str(amount, precision)
        .map_err(|e| ErrorType::ConversionError(e.to_string()).into())
}

fn parse_token_amount_nonzero(token_id: u32, amount: &str) -> Result<Quantity, Error> {
    let q = parse_token_amount(token_id, amount)?;
    if q.value == 0 {
        return Err(ErrorType::AmountIsZero().into());
    }
    Ok(q)
}

fn human_to_fx_rate_precs(
    from_prec: psibase::services::tokens::Precision,
    to_prec: psibase::services::tokens::Precision,
    to_rate: &str,
) -> Result<u64, Error> {
    let to_for_one = Quantity::from_str(to_rate, to_prec)
        .map_err(|e| ErrorType::ConversionError(e.to_string()))?;
    if to_for_one.value == 0 {
        return Err(ErrorType::AmountIsZero().into());
    }
    let one_from = Quantity::from_str("1", from_prec)
        .map_err(|e| ErrorType::ConversionError(e.to_string()))?;
    let fx = (to_for_one.value as u128)
        .checked_mul(tally::tables::RATE_SCALE as u128)
        .ok_or_else(|| ErrorType::ConversionError("fx_rate overflow".into()))?
        / (one_from.value as u128);
    let fx =
        u64::try_from(fx).map_err(|_| ErrorType::ConversionError("fx_rate exceeds u64".into()))?;
    if fx == 0 {
        return Err(ErrorType::ConversionError(
            "to-rate too small for precisions (fx_rate rounds to 0)".into(),
        )
        .into());
    }
    Ok(fx)
}

/// Convert a human "to-asset per 1 from-asset" rate into chain `fx_rate`.
///
/// Example: `"0.45"` with USD→CAD means 1 USD → 0.45 CAD.
/// Chain formula: `to_raw = from_raw * fx_rate / RATE_SCALE`, so
/// `fx_rate = to_raw(to_rate) * RATE_SCALE / from_raw(1)`.
fn human_to_fx_rate(from_asset: u16, to_asset: u16, to_rate: &str) -> Result<u64, Error> {
    let to_for_one_from = parse_amount_nonzero(to_asset, to_rate)?;
    let one_from = parse_amount_nonzero(from_asset, "1")?;
    let fx = (to_for_one_from.value as u128)
        .checked_mul(tally::tables::RATE_SCALE as u128)
        .ok_or_else(|| ErrorType::ConversionError("fx_rate overflow".into()))?
        / (one_from.value as u128);
    let fx =
        u64::try_from(fx).map_err(|_| ErrorType::ConversionError("fx_rate exceeds u64".into()))?;
    if fx == 0 {
        return Err(ErrorType::ConversionError(
            "to-rate too small for asset precisions (fx_rate rounds to 0)".into(),
        )
        .into());
    }
    Ok(fx)
}

impl Helpers for TallyPlugin {
    fn decimal_to_quantity(asset_id: u16, amount: String) -> Result<u64, Error> {
        Ok(parse_amount(asset_id, &amount)?.value)
    }

    fn quantity_to_decimal(asset_id: u16, amount: u64) -> Result<String, Error> {
        let asset = query::fetch_asset::fetch_asset(asset_id)?;
        let precision = asset.precision()?;
        Ok(Decimal::new(Quantity::new(amount), precision).to_string())
    }

    fn quote_curve_out(
        reserve_in: String,
        reserve_out: String,
        amount_in: String,
        fee_ppm: u32,
    ) -> Result<Option<String>, Error> {
        let out = tally::math::try_swap_out(
            parse_raw(&reserve_in)?,
            parse_raw(&reserve_out)?,
            parse_raw(&amount_in)?,
            fee_ppm,
        );
        Ok(out.map(|n| n.to_string()))
    }

    fn quote_curve_in(
        reserve_in: String,
        reserve_out: String,
        amount_out: String,
        fee_ppm: u32,
    ) -> Result<Option<String>, Error> {
        let need = tally::math::try_swap_in(
            parse_raw(&reserve_in)?,
            parse_raw(&reserve_out)?,
            parse_raw(&amount_out)?,
            fee_ppm,
        );
        Ok(need.map(|n| n.to_string()))
    }
}

fn submit_fx(
    poster: &str,
    from_asset: u16,
    to_asset: u16,
    execution: tally::tables::FxExecution,
    amount_from: &str,
    bound: FxBound,
) -> Result<(), Error> {
    let bound = match bound {
        FxBound::MinReceive(amount) => {
            tally::tables::FxBound::MinReceive(parse_amount(to_asset, &amount)?)
        }
        FxBound::MaxDebt(amount) => {
            tally::tables::FxBound::MaxDebt(parse_amount(to_asset, &amount)?)
        }
    };
    let packed = tally::action_structs::take_fx {
        poster: parse_account(poster)?,
        from_asset,
        to_asset,
        execution,
        amount_from: parse_amount_nonzero(from_asset, amount_from)?,
        bound,
    }
    .packed();
    add_action_to_transaction(tally::action_structs::take_fx::ACTION_NAME, &packed)
}

impl Api for TallyPlugin {
    fn set_credit_line(
        debtor: String,
        asset_id: u16,
        limit: String,
        deplete_on_debit: bool,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_credit_line)?;
        let amount = parse_amount(asset_id, &limit)?;
        let packed = tally::action_structs::st_crd_lne {
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            deplete_on_debit,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_crd_lne::ACTION_NAME, &packed)
    }

    fn remove_credit_line(debtor: String, asset_id: u16) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_credit_line)?;
        let packed = tally::action_structs::rm_crd_lne {
            debtor: parse_account(&debtor)?,
            asset_id,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_crd_lne::ACTION_NAME, &packed)
    }

    fn set_book_auth(
        creditor: String,
        asset_id: u16,
        remaining: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_book_auth)?;
        let remaining = parse_amount_nonzero(asset_id, &remaining)?;
        let packed = tally::action_structs::st_bk_ath {
            creditor: parse_account(&creditor)?,
            asset_id,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_bk_ath::ACTION_NAME, &packed)
    }

    fn remove_book_auth(creditor: String, asset_id: u16) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_book_auth)?;
        let packed = tally::action_structs::rm_bk_ath {
            creditor: parse_account(&creditor)?,
            asset_id,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_bk_ath::ACTION_NAME, &packed)
    }

    fn book(debtor: String, asset_id: u16, amount: String, memo: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::book)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let packed = tally::action_structs::book {
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::book::ACTION_NAME, &packed)
    }

    fn set_forward_offer(
        next_hop: Option<String>,
        asset_id: u16,
        fee_fixed: String,
        fee_ppm: u32,
        expires_at_seconds: Option<u32>,
        allow_unknown: bool,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_forward_offer)?;
        let fee_fixed = parse_amount(asset_id, &fee_fixed)?;
        let packed = tally::action_structs::set_forward {
            next_hop: parse_optional_account(next_hop)?,
            asset_id,
            fee_fixed,
            fee_ppm,
            expires_at: expires_at_seconds.map(time_point),
            allow_unknown,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::set_forward::ACTION_NAME, &packed)
    }

    fn remove_forward_offer(next_hop: Option<String>, asset_id: u16) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_forward_offer)?;
        let packed = tally::action_structs::rm_forward {
            next_hop: parse_optional_account(next_hop)?,
            asset_id,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_forward::ACTION_NAME, &packed)
    }

    fn set_netting(
        counterparty: Option<String>,
        asset_id: u16,
        allowed: Option<bool>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_netting)?;
        let packed = tally::action_structs::st_netting {
            counterparty: parse_optional_account(counterparty)?,
            asset_id,
            allowed,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_netting::ACTION_NAME, &packed)
    }

    fn settle(asset_id: u16, amount: String, settlement: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::settle)?;
        let packed = tally::action_structs::settle {
            asset_id,
            amount: parse_amount_nonzero(asset_id, &amount)?,
            settlement,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::settle::ACTION_NAME, &packed)
    }

    fn set_claim_offer(
        debtor: Option<String>,
        asset_id: u16,
        side: ClaimSide,
        fee_fixed: String,
        fee_ppm: i32,
        remaining: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_claim_offer)?;
        let fee_fixed = parse_amount(asset_id, &fee_fixed)?;
        let remaining = parse_amount(asset_id, &remaining)?;
        let packed = tally::action_structs::set_claim {
            debtor: parse_optional_account(debtor)?,
            asset_id,
            side: side.into(),
            fee_fixed,
            fee_ppm,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::set_claim::ACTION_NAME, &packed)
    }

    fn remove_claim_offer(
        debtor: Option<String>,
        asset_id: u16,
        side: ClaimSide,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_claim_offer)?;
        let packed = tally::action_structs::rm_claim {
            debtor: parse_optional_account(debtor)?,
            asset_id,
            side: side.into(),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_claim::ACTION_NAME, &packed)
    }

    fn sell_claim(
        buyer: String,
        debtor: String,
        asset_id: u16,
        amount: String,
        min_proceeds: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::sell_claim)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let min_proceeds = parse_amount(asset_id, &min_proceeds)?;
        let packed = tally::action_structs::sell_claim {
            buyer: parse_account(&buyer)?,
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            min_proceeds,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::sell_claim::ACTION_NAME, &packed)
    }

    fn buy_claim(
        seller: String,
        debtor: String,
        asset_id: u16,
        amount: String,
        max_cost: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::buy_claim)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let max_cost = parse_amount(asset_id, &max_cost)?;
        let packed = tally::action_structs::buy_claim {
            seller: parse_account(&seller)?,
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            max_cost,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::buy_claim::ACTION_NAME, &packed)
    }

    fn set_fx_offer(
        from_asset: u16,
        to_asset: u16,
        side: FxSide,
        fee_fixed: String,
        to_rate: String,
        remaining: String,
        expires_at_seconds: Option<u32>,
        rebook_only: bool,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_fx_offer)?;
        let fee_fixed = parse_amount(from_asset, &fee_fixed)?;
        let fx_rate = human_to_fx_rate(from_asset, to_asset, &to_rate)?;
        let remaining = parse_amount_nonzero(from_asset, &remaining)?;
        let packed = tally::action_structs::st_fx_ofr {
            from_asset,
            to_asset,
            side: side.into(),
            fee_fixed,
            fx_rate,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
            rebook_only,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_fx_ofr::ACTION_NAME, &packed)
    }

    fn set_exchange_quotes(
        asset_a: u16,
        asset_b: u16,
        market_rate: String,
        spread_ppm: u32,
        remaining_a: String,
        remaining_b: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_exchange_quotes)?;
        if asset_a == asset_b {
            return Err(ErrorType::ConversionError(
                "currency convert requires different assets".into(),
            )
            .into());
        }
        let market_fx = human_to_fx_rate(asset_a, asset_b, &market_rate)?;
        let Some((forward, back)) = tally::math::try_exchange_rates(market_fx, spread_ppm) else {
            return Err(
                ErrorType::ConversionError("spread consumes the market rate".into()).into(),
            );
        };
        let remaining_a = parse_amount_nonzero(asset_a, &remaining_a)?;
        let remaining_b = parse_amount_nonzero(asset_b, &remaining_b)?;
        let expires_at = expires_at_seconds.map(time_point);
        let zero = Quantity::new(0);
        use tally::tables::FxSide::{Buy, Sell};
        for (from_asset, to_asset, fx_rate, remaining, side) in [
            (asset_a, asset_b, forward, remaining_a, Buy(())),
            (asset_a, asset_b, forward, remaining_a, Sell(())),
            (asset_b, asset_a, back, remaining_b, Buy(())),
            (asset_b, asset_a, back, remaining_b, Sell(())),
        ] {
            let packed = tally::action_structs::st_fx_ofr {
                from_asset,
                to_asset,
                side,
                fee_fixed: zero,
                fx_rate,
                remaining,
                expires_at,
                rebook_only: false,
            }
            .packed();
            add_action_to_transaction(tally::action_structs::st_fx_ofr::ACTION_NAME, &packed)?;
        }
        Ok(())
    }

    fn remove_fx_offer(from_asset: u16, to_asset: u16, side: FxSide) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_fx_offer)?;
        let packed = tally::action_structs::rm_fx_ofr {
            from_asset,
            to_asset,
            side: side.into(),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_fx_ofr::ACTION_NAME, &packed)
    }

    fn create_request(
        kind: RequestKind,
        counterparty: Option<String>,
        asset_id: u16,
        amount: String,
        memo: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::create_request)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let packed = tally::action_structs::st_req {
            kind: match kind {
                RequestKind::Invoice => tally::tables::RequestKind::Invoice(()),
                RequestKind::PleaseBook => tally::tables::RequestKind::PleaseBook(()),
            },
            counterparty: parse_optional_account(counterparty)?,
            asset_id,
            amount,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
            expires_at: expires_at_seconds.map(time_point),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_req::ACTION_NAME, &packed)
    }

    fn cancel_request(id: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::cancel_request)?;
        let packed = tally::action_structs::rm_req { id }.packed();
        add_action_to_transaction(tally::action_structs::rm_req::ACTION_NAME, &packed)
    }

    fn create_group(name: String, members: Vec<String>) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::create_group)?;
        let packed = tally::action_structs::cr_group {
            name: name
                .parse()
                .map_err(|_| ErrorType::ConversionError("name too long (max 80 bytes)".into()))?,
            members: members
                .iter()
                .map(|member| parse_account(member))
                .collect::<Result<Vec<_>, Error>>()?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::cr_group::ACTION_NAME, &packed)
    }

    fn create_invited_group(
        name: String,
        members: Vec<String>,
        labels: Vec<String>,
    ) -> Result<Vec<CreatedInvite>, Error> {
        trust::assert_authorized(trust::FunctionName::create_invited_group)?;
        if members.len() + labels.len() > 16 {
            return Err(ErrorType::ConversionError(
                "at most 16 group members and invites combined".into(),
            )
            .into());
        }
        let name = name
            .parse()
            .map_err(|_| ErrorType::ConversionError("name too long (max 80 bytes)".into()))?;
        let members = members
            .iter()
            .map(|member| parse_account(member))
            .collect::<Result<Vec<_>, Error>>()?;
        let labels = labels
            .iter()
            .map(|label| parse_group_label(label))
            .collect::<Result<Vec<_>, Error>>()?;
        let mut invites = Vec::with_capacity(labels.len());
        let mut payloads = Vec::with_capacity(labels.len());
        for _ in &labels {
            let (invite, payload) = prepare_group_invite()?;
            invites.push(invite);
            payloads.push(payload);
        }
        let packed = tally::action_structs::cr_grp_inv {
            name,
            members,
            labels,
            invite_ids: invites.iter().map(|invite| invite.invite_id).collect(),
            payloads,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::cr_grp_inv::ACTION_NAME, &packed)?;
        Ok(invites)
    }

    fn add_group_invite(id: u32, revision: u32, label: String) -> Result<CreatedInvite, Error> {
        trust::assert_authorized(trust::FunctionName::add_group_invite)?;
        let label = parse_group_label(&label)?;
        let (invite, invite_payload) = prepare_group_invite()?;
        let packed = tally::action_structs::add_grp_inv {
            id,
            revision,
            label,
            invite_id: invite.invite_id,
            invite_payload,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::add_grp_inv::ACTION_NAME, &packed)?;
        Ok(invite)
    }

    fn renew_group_invite(id: u32, revision: u32, index: u32) -> Result<CreatedInvite, Error> {
        trust::assert_authorized(trust::FunctionName::renew_group_invite)?;
        let (invite, invite_payload) = prepare_group_invite()?;
        let packed = tally::action_structs::new_grp_inv {
            id,
            revision,
            index,
            invite_id: invite.invite_id,
            invite_payload,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::new_grp_inv::ACTION_NAME, &packed)?;
        Ok(invite)
    }

    fn revoke_group_invite(id: u32, revision: u32, index: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::revoke_group_invite)?;
        let packed = tally::action_structs::rm_grp_inv {
            id,
            revision,
            index,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_grp_inv::ACTION_NAME, &packed)
    }

    fn add_group_member(id: u32, revision: u32, member: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::add_group_member)?;
        let packed = tally::action_structs::add_member {
            id,
            revision,
            member: parse_account(&member)?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::add_member::ACTION_NAME, &packed)
    }

    fn add_expense(
        id: u32,
        revision: u32,
        payer: String,
        memo: String,
        asset_id: u16,
        shares: Vec<String>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::add_expense)?;
        let packed = tally::action_structs::add_expense {
            id,
            revision,
            payer: parse_account(&payer)?,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
            asset_id,
            shares: shares
                .iter()
                .map(|share| parse_raw(share).map(Quantity::new))
                .collect::<Result<Vec<_>, Error>>()?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::add_expense::ACTION_NAME, &packed)
    }

    fn edit_expense(
        id: u32,
        revision: u32,
        index: u32,
        payer: String,
        memo: String,
        asset_id: u16,
        shares: Vec<String>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::edit_expense)?;
        let packed = tally::action_structs::edit_expense {
            id,
            revision,
            index,
            payer: parse_account(&payer)?,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
            asset_id,
            shares: shares
                .iter()
                .map(|share| parse_raw(share).map(Quantity::new))
                .collect::<Result<Vec<_>, Error>>()?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::edit_expense::ACTION_NAME, &packed)
    }

    fn remove_expense(id: u32, revision: u32, index: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_expense)?;
        let packed = tally::action_structs::rm_expense {
            id,
            revision,
            index,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_expense::ACTION_NAME, &packed)
    }

    fn settle_group(id: u32, revision: u32, index: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::settle_group)?;
        let packed = tally::action_structs::stl_group {
            id,
            revision,
            index,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::stl_group::ACTION_NAME, &packed)
    }

    fn cancel_group(id: u32, revision: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::cancel_group)?;
        let packed = tally::action_structs::cncl_group { id, revision }.packed();
        add_action_to_transaction(tally::action_structs::cncl_group::ACTION_NAME, &packed)
    }

    fn deposit(
        depositor: String,
        asset_id: u16,
        amount: String,
        request_id: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::deposit)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let packed = tally::action_structs::deposit {
            depositor: parse_account(&depositor)?,
            asset_id,
            amount,
            request_id,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::deposit::ACTION_NAME, &packed)
    }

    fn disown(creditor: String, asset_id: u16, amount: String, memo: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::disown)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let packed = tally::action_structs::disown {
            creditor: parse_account(&creditor)?,
            asset_id,
            amount,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::disown::ACTION_NAME, &packed)
    }

    fn forgive(debtor: String, asset_id: u16, amount: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::forgive)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let packed = tally::action_structs::forgive {
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::forgive::ACTION_NAME, &packed)
    }

    fn rebook_fx(
        poster: String,
        from_asset: u16,
        to_asset: u16,
        amount_from: String,
        bound: FxBound,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::rebook_fx)?;
        submit_fx(
            &poster,
            from_asset,
            to_asset,
            tally::tables::FxExecution::RebookOnly(()),
            &amount_from,
            bound,
        )
    }

    fn take_fx(
        poster: String,
        from_asset: u16,
        to_asset: u16,
        side: FxSide,
        amount_from: String,
        bound: FxBound,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::take_fx)?;
        submit_fx(
            &poster,
            from_asset,
            to_asset,
            tally::tables::FxExecution::TakeOrder(side.into()),
            &amount_from,
            bound,
        )
    }

    fn path_pay(
        route: String,
        amount: String,
        min_return: String,
        request_id: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::path_pay)?;
        if route.trim().is_empty() {
            return Err(ErrorType::ConversionError("route required".into()).into());
        }
        // Amounts are raw integer strings from the sealed quote, not human decimals.
        queue_path_payment(
            route,
            parse_raw(&amount)?,
            parse_raw(&min_return)?,
            request_id,
        )
    }

    fn pay_split(
        routes: Vec<String>,
        amount_in: String,
        amount_out: String,
        request_id: Option<u32>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::pay_split)?;
        let packed = tally::action_structs::pay_split {
            routes,
            amount_in: Quantity::new(parse_raw(&amount_in)?),
            amount_out: Quantity::new(parse_raw(&amount_out)?),
            request_id,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::pay_split::ACTION_NAME, &packed)
    }

    fn iou_swap(
        from_asset: u16,
        to_asset: u16,
        amount_in: String,
        min_return: String,
        routes: Vec<String>,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::iou_swap)?;
        let amounts = tally::route::swap_amounts(
            &routes,
            from_asset,
            to_asset,
            parse_raw(&amount_in)?,
            parse_raw(&min_return)?,
        )
        .map_err(|e| ErrorType::ConversionError(e.into()))?;
        for (route, (amount, minimum)) in routes.into_iter().zip(amounts) {
            queue_path_payment(route, amount, minimum, None)?;
        }
        Ok(())
    }

    fn pay_inv(route: String, max_spend: String, request_id: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::pay_inv)?;
        if request_id == 0 {
            return Err(ErrorType::ConversionError("pay_inv requires an invoice".into()).into());
        }
        let max_spend = Quantity::new(parse_raw(&max_spend)?);
        let packed = tally::action_structs::pay_inv {
            route,
            max_spend,
            request_id,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::pay_inv::ACTION_NAME, &packed)
    }

    fn set_pay_auth(
        payee: String,
        asset_id: u16,
        amount: String,
        max_spend: String,
        period_seconds: u32,
        next_due_seconds: u32,
        ends_at_seconds: u32,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_pay_auth)?;
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let max_spend = parse_amount_nonzero(asset_id, &max_spend)?;
        let packed = tally::action_structs::st_pay_ath {
            payee: parse_account(&payee)?,
            asset_id,
            amount,
            max_spend,
            period_seconds,
            next_due: time_point(next_due_seconds),
            ends_at: time_point(ends_at_seconds),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_pay_ath::ACTION_NAME, &packed)
    }

    fn run_pay_auth(id: u32, route: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::run_pay_auth)?;
        let packed = tally::action_structs::run_pay_ath { id, route }.packed();
        add_action_to_transaction(tally::action_structs::run_pay_ath::ACTION_NAME, &packed)
    }

    fn cancel_pay_auth(id: u32, force_cancel: bool) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::cancel_pay_auth)?;
        let packed = tally::action_structs::rm_pay_ath { id, force_cancel }.packed();
        add_action_to_transaction(tally::action_structs::rm_pay_ath::ACTION_NAME, &packed)
    }

    fn set_cash_quote(
        asset_id: u16,
        token_id: u32,
        direction: CashDirection,
        fee_fixed: String,
        to_rate: String,
        remaining: String,
        expires_at_seconds: Option<u32>,
        fund_tokens: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_cash_quote)?;
        let token_prec = query::fetch_asset::fetch_token_precision(token_id)?;
        let asset = query::fetch_asset::fetch_asset(asset_id)?;
        let asset_prec = asset.precision()?;
        let (fee_fixed, fx_rate, remaining) = if matches!(direction, CashDirection::Out) {
            (
                parse_amount(asset_id, &fee_fixed)?,
                human_to_fx_rate_precs(asset_prec, token_prec, &to_rate)?,
                parse_amount(asset_id, &remaining)?,
            )
        } else {
            (
                parse_token_amount(token_id, &fee_fixed)?,
                human_to_fx_rate_precs(token_prec, asset_prec, &to_rate)?,
                parse_token_amount(token_id, &remaining)?,
            )
        };
        let packed = tally::action_structs::st_csh_qte {
            asset_id,
            token_id,
            direction: direction.into(),
            fee_fixed,
            fx_rate,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
            fund_tokens: parse_token_amount(token_id, &fund_tokens)?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_csh_qte::ACTION_NAME, &packed)
    }

    fn remove_cash_quote(
        asset_id: u16,
        token_id: u32,
        direction: CashDirection,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_cash_quote)?;
        let packed = tally::action_structs::rm_csh_qte {
            asset_id,
            token_id,
            direction: direction.into(),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::rm_csh_qte::ACTION_NAME, &packed)
    }

    fn cash_withdraw(token_id: u32, amount: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::cash_withdraw)?;
        let amount = parse_token_amount_nonzero(token_id, &amount)?;
        let packed = tally::action_structs::csh_wd { token_id, amount }.packed();
        add_action_to_transaction(tally::action_structs::csh_wd::ACTION_NAME, &packed)
    }

    fn cash_out(
        cashier: String,
        asset_id: u16,
        token_id: u32,
        amount_tally: String,
        min_tokens: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::cash_out)?;
        let packed = tally::action_structs::cash_out {
            cashier: parse_account(&cashier)?,
            asset_id,
            token_id,
            amount_tally: parse_amount_nonzero(asset_id, &amount_tally)?,
            min_tokens: parse_token_amount(token_id, &min_tokens)?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::cash_out::ACTION_NAME, &packed)
    }

    fn cash_in(
        cashier: String,
        asset_id: u16,
        token_id: u32,
        amount_tokens: String,
        min_tally: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::cash_in)?;
        let packed = tally::action_structs::cash_in {
            cashier: parse_account(&cashier)?,
            asset_id,
            token_id,
            amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
            min_tally: parse_amount(asset_id, &min_tally)?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::cash_in::ACTION_NAME, &packed)
    }

    fn set_relay(
        asset_a: u16,
        asset_b: u16,
        reserve_a: String,
        reserve_b: String,
        fee_ppm: u32,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_relay)?;
        let packed = tally::action_structs::st_relay {
            asset_a,
            reserve_a: parse_amount_nonzero(asset_a, &reserve_a)?,
            asset_b,
            reserve_b: parse_amount_nonzero(asset_b, &reserve_b)?,
            fee_ppm,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_relay::ACTION_NAME, &packed)
    }

    fn set_relay_fee(asset_a: u16, asset_b: u16, fee_ppm: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_relay_fee)?;
        let packed = tally::action_structs::st_relay_fee {
            asset_a,
            asset_b,
            fee_ppm,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_relay_fee::ACTION_NAME, &packed)
    }

    fn remove_relay(asset_a: u16, asset_b: u16) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_relay)?;
        let packed = tally::action_structs::rm_relay { asset_a, asset_b }.packed();
        add_action_to_transaction(tally::action_structs::rm_relay::ACTION_NAME, &packed)
    }

    fn set_token_relay(
        asset_id: u16,
        token_id: u32,
        reserve_tally: String,
        reserve_tokens: String,
        fee_ppm: u32,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_token_relay)?;
        let packed = tally::action_structs::st_tok_relay {
            asset_id,
            token_id,
            reserve_tally: parse_amount_nonzero(asset_id, &reserve_tally)?,
            reserve_tokens: parse_token_amount_nonzero(token_id, &reserve_tokens)?,
            fee_ppm,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_tok_relay::ACTION_NAME, &packed)
    }

    fn set_token_relay_fee(asset_id: u16, token_id: u32, fee_ppm: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::set_token_relay_fee)?;
        let packed = tally::action_structs::st_tok_fee {
            asset_id,
            token_id,
            fee_ppm,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::st_tok_fee::ACTION_NAME, &packed)
    }

    fn remove_token_relay(asset_id: u16, token_id: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::remove_token_relay)?;
        let packed = tally::action_structs::rm_tok_relay { asset_id, token_id }.packed();
        add_action_to_transaction(tally::action_structs::rm_tok_relay::ACTION_NAME, &packed)
    }

    fn token_relay_out(
        owner: String,
        asset_id: u16,
        token_id: u32,
        amount_tally: String,
        min_tokens: String,
        max_owed: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::token_relay_out)?;
        let packed = tally::action_structs::tok_relay_out {
            owner: parse_account(&owner)?,
            asset_id,
            token_id,
            amount_tally: parse_amount_nonzero(asset_id, &amount_tally)?,
            min_tokens: parse_token_amount(token_id, &min_tokens)?,
            max_owed: parse_amount(asset_id, &max_owed)?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::tok_relay_out::ACTION_NAME, &packed)
    }

    fn token_relay_in(
        owner: String,
        asset_id: u16,
        token_id: u32,
        amount_tokens: String,
        min_tally: String,
    ) -> Result<(), Error> {
        // social cashes its app credit out into Tally in the user's currency.
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::token_relay_in,
            vec!["social".into()],
        )?;
        let packed = tally::action_structs::tok_relay_in {
            owner: parse_account(&owner)?,
            asset_id,
            token_id,
            amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
            min_tally: parse_amount(asset_id, &min_tally)?,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::tok_relay_in::ACTION_NAME, &packed)
    }

    fn path_cash(
        route: String,
        amount: String,
        token_id: u32,
        recipient: String,
        min_tokens: String,
        max_owed: String,
    ) -> Result<(), Error> {
        // social sells Tally for its token to pay fees and bids in the user's currency.
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::path_cash,
            vec!["social".into()],
        )?;
        let packed = tally::action_structs::path_cash {
            route,
            amount: Quantity::new(parse_raw(&amount)?),
            token_id,
            recipient: parse_account(&recipient)?,
            min_tokens: parse_token_amount(token_id, &min_tokens)?,
            max_owed: Quantity::new(parse_raw(&max_owed)?),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::path_cash::ACTION_NAME, &packed)
    }

    fn token_sell_path(
        route: String,
        token_id: u32,
        amount_tokens: String,
        min_return: String,
    ) -> Result<(), Error> {
        // social cashes its tokens out into the user's currency through a route.
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::token_sell_path,
            vec!["social".into()],
        )?;
        if route.trim().is_empty() {
            return Err(ErrorType::ConversionError("route required".into()).into());
        }
        let packed = tally::action_structs::tok_sell_path {
            route,
            token_id,
            amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
            min_return: Quantity::new(parse_raw(&min_return)?),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::tok_sell_path::ACTION_NAME, &packed)
    }

    fn token_sell_split(
        asset_id: u16,
        token_id: u32,
        amount_tokens: String,
        legs: Vec<TokenSellLeg>,
        min_return: String,
    ) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::token_sell_split)?;
        let packed = tally::action_structs::tok_split_in {
            asset_id,
            token_id,
            amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
            legs: legs
                .into_iter()
                .map(|leg| {
                    Ok(tally::tables::TokenSellLeg {
                        owner: parse_account(&leg.owner)?,
                        tokens: Quantity::new(parse_raw(&leg.tokens)?),
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?,
            min_tally: Quantity::new(parse_raw(&min_return)?),
        }
        .packed();
        add_action_to_transaction(tally::action_structs::tok_split_in::ACTION_NAME, &packed)
    }

    fn create_invite(
        asset_id: u16,
        limit: String,
        deplete_on_debit: bool,
        deposit: String,
    ) -> Result<CreatedInvite, Error> {
        trust::assert_authorized(trust::FunctionName::create_invite)?;
        const NUM_ACCOUNTS: u16 = 1;
        let amount = parse_amount(asset_id, &limit)?;
        let deposit = parse_amount(asset_id, &deposit)?;
        if amount.value == 0 && deposit.value == 0 {
            return Err(ErrorType::ConversionError(
                "an invite needs a credit line or a deposit".into(),
            )
            .into());
        }
        let details = bindings::invite::plugin::inviter::prepare_new_invite(
            NUM_ACCOUNTS,
            &tally::SERVICE.to_string(),
        )?;
        let packed = tally::action_structs::cr_invite {
            invite_id: details.invite_id,
            invite_payload: details.payload,
            num_accounts: NUM_ACCOUNTS,
            asset_id,
            amount,
            deplete_on_debit,
            deposit,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::cr_invite::ACTION_NAME, &packed)?;
        Ok(CreatedInvite {
            invite_token: details.invite_token,
            invite_id: details.invite_id,
        })
    }

    fn delete_invite(invite_id: u32) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::delete_invite)?;
        let packed = tally::action_structs::rm_invite { invite_id }.packed();
        add_action_to_transaction(tally::action_structs::rm_invite::ACTION_NAME, &packed)
    }

    fn add_asset(symbol: String, precision: u8, description: String) -> Result<(), Error> {
        trust::assert_authorized(trust::FunctionName::add_asset)?;
        let symbol = AccountNumber::from_exact(&symbol)
            .map_err(|_| ErrorType::InvalidAccount(symbol.clone()))?;
        if symbol == AccountNumber::new(0) {
            return Err(ErrorType::InvalidAccount("empty symbol".into()).into());
        }
        let precision =
            Precision::new(precision).map_err(|e| ErrorType::ConversionError(e.to_string()))?;
        let description =
            Memo::new(description).map_err(|e| ErrorType::ConversionError(e.to_string()))?;
        let packed = tally::action_structs::add_asset {
            symbol,
            precision,
            description,
        }
        .packed();
        add_action_to_transaction(tally::action_structs::add_asset::ACTION_NAME, &packed)
    }
}

impl Authorized for TallyPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        // social quotes prices in the user's Tally currency.
        trust::assert_authorized_with_whitelist(
            trust::FunctionName::graphql,
            vec!["social".into()],
        )?;
        bindings::host::http::api::post_graphql_get_json(&query)
    }
}

bindings::export!(TallyPlugin with_types_in bindings);
