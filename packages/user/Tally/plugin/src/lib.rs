#![cfg(target_family = "wasm")]

#[allow(warnings)]
mod bindings;

use bindings::exports::tally::plugin::api::{
    CashDirection, ClaimSide, FxBound, FxSide, Guest as Api, InviteData, PreparedInvite,
    RequestKind, TokenSellLeg,
};
use bindings::exports::tally::plugin::authorized::Guest as Authorized;
use bindings::exports::tally::plugin::helpers::Guest as Helpers;
use bindings::transact::plugin::api::add_action_to_transaction;

use psibase::services::token_types::{Decimal, Precision, Quantity};
use psibase::{AccountNumber, Memo, TimePointSec};
use psibase_plugin::{
    trust::{Capabilities, TrustConfig},
    Error,
};

mod errors;
use errors::ErrorType;

mod query {
    pub mod fetch_asset;
}

struct TallyPlugin;

impl TrustConfig for TallyPlugin {
    fn capabilities() -> Capabilities {
        Capabilities {
            low: &[
                "Convert amounts using asset precision",
                "Ask Tally for a private path quote as the signed-in user (hops are sealed, not shown)",
            ],
            medium: &[
                "Post or remove credit lines, book-auths, forward offers, claim offers, and currency policies",
                "Deposit, book an authorized expense, forgive, and convert obligations",
                "Create or cancel invoices and please-book requests",
                "Create, settle, or cancel expense groups and add, edit, or remove expenses",
                "Add group members and create, renew, or revoke group invites",
                "Create or cancel a repeating payment",
                "Buy or sell claims under a posted claim offer",
                "Post cash quotes (an out quote may put tokens in your cash vault), withdraw from the cash vault, cash_in (sell tokens from your wallet)",
                "Post a Tally or token relay, change its swap fee, or remove it",
                "Create or revoke Tally invites (onboard + extend a credit line and/or record a deposit you owe, one claimee)",
                "Register a new asset",
            ],
            high: &[
                "Allow or revoke circular settlement and clear matching debts (any consenting participant can initiate it)",
                "Disown a debt you owe (reduces what you owe one account; they do not sign, and it cannot be undone)",
                "Pay along one path or split a payment across up to four paths",
                "Swap IOUs along one or more sealed paths in one transaction",
                "Take an FX order that can draw both lines",
                "Pay an invoice along a path (max spend)",
                "Run a repeating payment (draws the payer)",
                "cash_out (draw Tally, receive tokens)",
                "Swap through a token relay, or path-pay out to tokens",
                "Split a token sale across multiple relays",
            ],
        }
    }
}

fn queue_action<M: psio::interface::Method>(action: M) -> Result<(), Error> {
    add_action_to_transaction(M::NAME, &psio::to_pssz(&action))
}

/// Validate and build the action before asking the wallet to fund it.
/// The wallet queues the user's transfer, then Tally consumes it in the same transaction.
fn queue_funded<M: psio::interface::Method>(
    token_id: u32,
    amount: &str,
    action: M,
) -> Result<(), Error> {
    bindings::tokens::plugin::transfer::set_aside(
        token_id,
        &tally::SERVICE.to_string(),
        psibase::services::tokens::Kind::FIRST_FREE.value(),
        0,
        amount,
        M::NAME,
        None,
    )?;
    queue_action(action)
}

fn parse_account(name: &str) -> Result<AccountNumber, Error> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|account| account.value != 0)
        .ok_or_else(|| ErrorType::InvalidAccount(name.to_string()).into())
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

// Invite's prepare-new-invite also sends funds to the app's general balance.
// Use its link format without that payment: only the signer's dedicated
// set-aside can fund a Tally invite, and a group pays once for the batch.
fn prepare_invite() -> Result<PreparedInvite, Error> {
    use bindings::{aes::plugin as aes, base64::plugin as base64};
    use psibase_plugin::host::crypto;

    let pair = crypto::generate_unmanaged_keypair()?;
    let mut link = [0u8; 20];
    getrandom::fill(&mut link).map_err(|e| ErrorType::ConversionError(e.to_string()))?;
    let invite_id = u32::from_le_bytes(link[..4].try_into().unwrap());
    let encrypted = aes::with_key::encrypt(
        &aes::types::Key {
            strength: aes::types::Strength::Aes128,
            key_data: link[4..].to_vec(),
        },
        pair.private_key.as_bytes(),
        &[],
    );
    let payload = psibase::services::invite::InvPayload {
        fingerprint: psibase::sha256(&crypto::to_der(&pair.public_key)?).to_vec(),
        secret: base64::standard::encode(&encrypted),
    };
    Ok(PreparedInvite {
        token: base64::url::encode(&link),
        data: InviteData {
            id: invite_id,
            payload: base64::standard::encode(&psio::to_pssz(&payload)),
        },
    })
}

fn fund_invites(count: usize) -> Result<(), Error> {
    if count == 0 {
        return Ok(());
    }
    #[derive(serde::Deserialize)]
    struct Response {
        data: Quote,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Quote {
        billing_token: Option<u32>,
        get_invite_cost: String,
    }

    let json = bindings::invite::plugin::authorized::graphql(
        "query { billingToken getInviteCost(numAccounts: 1) }",
    )?;
    let quote = serde_json::from_str::<Response>(&json)
        .map_err(|e| ErrorType::QueryError(e.to_string()))?
        .data;
    let cost = quote
        .get_invite_cost
        .parse::<Decimal>()
        .map_err(|e| ErrorType::ConversionError(e.to_string()))?;
    if cost.quantity.value == 0 {
        return Ok(());
    }
    let token_id = quote
        .billing_token
        .ok_or_else(|| ErrorType::QueryError("missing billing token".into()))?;
    let total = cost
        .quantity
        .value
        .checked_mul(count as u64)
        .ok_or_else(|| ErrorType::ConversionError("invite cost overflow".into()))?;
    bindings::tokens::plugin::transfer::set_aside(
        token_id,
        &tally::SERVICE.to_string(),
        psibase::services::tokens::Kind::own(1).value(),
        0,
        &Decimal::new(total.into(), cost.precision).to_string(),
        "Create Tally invites",
        None,
    )
}

fn parse_optional_account(name: Option<String>) -> Result<Option<AccountNumber>, Error> {
    let Some(name) = name else {
        return Ok(None);
    };
    let name = name.trim();
    if name == "0" {
        return Err(ErrorType::InvalidAccount(name.to_string()).into());
    }
    parse_account(name).map(Some)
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
    TimePointSec::from_ticks(i64::from(seconds))
}

fn queue_path_payment(
    route: String,
    amount: u64,
    min_return: u64,
    request_id: Option<u32>,
) -> Result<(), Error> {
    queue_action(tally::action_structs::path_pay {
        route,
        amount: Quantity::new(amount),
        min_return: Quantity::new(min_return),
        invoice: request_id.map(tally::tables::InvoiceId::Id),
    })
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
        return Err(ErrorType::AmountIsZero.into());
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
        return Err(ErrorType::AmountIsZero.into());
    }
    Ok(q)
}

fn human_to_fx_rate_precs(
    from_prec: Precision,
    to_prec: Precision,
    to_rate: &str,
) -> Result<u64, Error> {
    let to_for_one = Quantity::from_str(to_rate, to_prec)
        .map_err(|e| ErrorType::ConversionError(e.to_string()))?;
    if to_for_one.value == 0 {
        return Err(ErrorType::AmountIsZero.into());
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
    #[psibase_plugin::authorized(None)]
    fn decimal_to_quantity(asset_id: u16, amount: String) -> Result<u64, Error> {
        Ok(parse_amount(asset_id, &amount)?.value)
    }

    #[psibase_plugin::authorized(None)]
    fn quantity_to_decimal(asset_id: u16, amount: u64) -> Result<String, Error> {
        let asset = query::fetch_asset::fetch_asset(asset_id)?;
        let precision = asset.precision()?;
        Ok(Decimal::new(Quantity::new(amount), precision).to_string())
    }

    #[psibase_plugin::authorized(None)]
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

    #[psibase_plugin::authorized(None)]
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
    queue_action(tally::action_structs::take_fx {
        poster: parse_account(poster)?,
        from_asset,
        to_asset,
        execution,
        amount_from: parse_amount_nonzero(from_asset, amount_from)?,
        bound,
    })
}

impl Api for TallyPlugin {
    #[psibase_plugin::authorized(None)]
    fn prepare_invites(count: u8) -> Result<Vec<PreparedInvite>, Error> {
        if count > 16 {
            return Err(ErrorType::ConversionError("at most 16 invites".into()).into());
        }
        (0..count).map(|_| prepare_invite()).collect()
    }
    #[psibase_plugin::authorized(Medium)]
    fn set_credit_line(
        debtor: String,
        asset_id: u16,
        limit: String,
        deplete_on_debit: bool,
    ) -> Result<(), Error> {
        let amount = parse_amount(asset_id, &limit)?;
        queue_action(tally::action_structs::st_crd_lne {
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            deplete_on_debit,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_credit_line(debtor: String, asset_id: u16) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_crd_lne {
            debtor: parse_account(&debtor)?,
            asset_id,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_book_auth(
        creditor: String,
        asset_id: u16,
        remaining: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        let remaining = parse_amount_nonzero(asset_id, &remaining)?;
        queue_action(tally::action_structs::st_bk_ath {
            creditor: parse_account(&creditor)?,
            asset_id,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_book_auth(creditor: String, asset_id: u16) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_bk_ath {
            creditor: parse_account(&creditor)?,
            asset_id,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn book(debtor: String, asset_id: u16, amount: String, memo: String) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        queue_action(tally::action_structs::book {
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_forward_offer(
        next_hop: Option<String>,
        asset_id: u16,
        fee_fixed: String,
        fee_ppm: u32,
        expires_at_seconds: Option<u32>,
        allow_unknown: bool,
    ) -> Result<(), Error> {
        let fee_fixed = parse_amount(asset_id, &fee_fixed)?;
        queue_action(tally::action_structs::set_forward {
            next_hop: parse_optional_account(next_hop)?,
            asset_id,
            fee_fixed,
            fee_ppm,
            expires_at: expires_at_seconds.map(time_point),
            allow_unknown,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_forward_offer(next_hop: Option<String>, asset_id: u16) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_forward {
            next_hop: parse_optional_account(next_hop)?,
            asset_id,
        })
    }

    #[psibase_plugin::authorized(High)]
    fn set_netting(
        counterparty: Option<String>,
        asset_id: u16,
        allowed: Option<bool>,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::st_netting {
            counterparty: parse_optional_account(counterparty)?,
            asset_id,
            allowed,
        })
    }

    #[psibase_plugin::authorized(High)]
    fn settle(asset_id: u16, amount: String, settlement: String) -> Result<(), Error> {
        queue_action(tally::action_structs::settle {
            asset_id,
            amount: parse_amount_nonzero(asset_id, &amount)?,
            settlement,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_claim_offer(
        debtor: Option<String>,
        asset_id: u16,
        side: ClaimSide,
        fee_fixed: String,
        fee_ppm: i32,
        remaining: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        let fee_fixed = parse_amount(asset_id, &fee_fixed)?;
        let remaining = parse_amount(asset_id, &remaining)?;
        queue_action(tally::action_structs::set_claim {
            debtor: parse_optional_account(debtor)?,
            asset_id,
            side: side.into(),
            fee_fixed,
            fee_ppm,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_claim_offer(
        debtor: Option<String>,
        asset_id: u16,
        side: ClaimSide,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_claim {
            debtor: parse_optional_account(debtor)?,
            asset_id,
            side: side.into(),
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn sell_claim(
        buyer: String,
        debtor: String,
        asset_id: u16,
        amount: String,
        min_proceeds: String,
    ) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let min_proceeds = parse_amount(asset_id, &min_proceeds)?;
        queue_action(tally::action_structs::sell_claim {
            buyer: parse_account(&buyer)?,
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            min_proceeds,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn buy_claim(
        seller: String,
        debtor: String,
        asset_id: u16,
        amount: String,
        max_cost: String,
    ) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let max_cost = parse_amount(asset_id, &max_cost)?;
        queue_action(tally::action_structs::buy_claim {
            seller: parse_account(&seller)?,
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
            max_cost,
        })
    }

    #[psibase_plugin::authorized(Medium)]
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
        let fee_fixed = parse_amount(from_asset, &fee_fixed)?;
        let fx_rate = human_to_fx_rate(from_asset, to_asset, &to_rate)?;
        let remaining = parse_amount_nonzero(from_asset, &remaining)?;
        queue_action(tally::action_structs::st_fx_ofr {
            from_asset,
            to_asset,
            side: side.into(),
            fee_fixed,
            fx_rate,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
            rebook_only,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_exchange_quotes(
        asset_a: u16,
        asset_b: u16,
        market_rate: String,
        spread_ppm: u32,
        remaining_a: String,
        remaining_b: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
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
            queue_action(tally::action_structs::st_fx_ofr {
                from_asset,
                to_asset,
                side,
                fee_fixed: zero,
                fx_rate,
                remaining,
                expires_at,
                rebook_only: false,
            })?;
        }
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_fx_offer(from_asset: u16, to_asset: u16, side: FxSide) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_fx_ofr {
            from_asset,
            to_asset,
            side: side.into(),
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn create_request(
        kind: RequestKind,
        counterparty: Option<String>,
        asset_id: u16,
        amount: String,
        memo: String,
        expires_at_seconds: Option<u32>,
    ) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        queue_action(tally::action_structs::st_req {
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
            notify: None,
            settle_via: None,
            ref_id: None,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn cancel_request(id: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_req { id })
    }

    #[psibase_plugin::authorized(Medium)]
    fn create_group(name: String, members: Vec<String>) -> Result<(), Error> {
        queue_action(tally::action_structs::cr_group {
            name: name
                .parse()
                .map_err(|_| ErrorType::ConversionError("name too long (max 80 bytes)".into()))?,
            members: members
                .iter()
                .map(|member| parse_account(member))
                .collect::<Result<Vec<_>, Error>>()?,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn create_invited_group(
        name: String,
        members: Vec<String>,
        labels: Vec<String>,
        invites: Vec<InviteData>,
    ) -> Result<(), Error> {
        if invites.len() != labels.len() {
            return Err(ErrorType::ConversionError("expected one invite per label".into()).into());
        }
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
        let payloads = invites
            .iter()
            .map(|invite| bindings::base64::plugin::standard::decode(&invite.payload))
            .collect::<Result<Vec<_>, _>>()?;
        fund_invites(invites.len())?;
        queue_action(tally::action_structs::cr_grp_inv {
            name,
            members,
            labels,
            invite_ids: invites.iter().map(|invite| invite.id).collect(),
            payloads,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn add_group_invite(
        id: u32,
        revision: u32,
        label: String,
        invite: InviteData,
    ) -> Result<(), Error> {
        let label = parse_group_label(&label)?;
        let invite_payload = bindings::base64::plugin::standard::decode(&invite.payload)?;
        fund_invites(1)?;
        queue_action(tally::action_structs::add_grp_inv {
            id,
            revision,
            label,
            invite_id: invite.id,
            invite_payload,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn renew_group_invite(
        id: u32,
        revision: u32,
        index: u32,
        invite: InviteData,
    ) -> Result<(), Error> {
        let invite_payload = bindings::base64::plugin::standard::decode(&invite.payload)?;
        fund_invites(1)?;
        queue_action(tally::action_structs::new_grp_inv {
            id,
            revision,
            index,
            invite_id: invite.id,
            invite_payload,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn revoke_group_invite(id: u32, revision: u32, index: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_grp_inv {
            id,
            revision,
            index,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn add_group_member(id: u32, revision: u32, member: String) -> Result<(), Error> {
        queue_action(tally::action_structs::add_member {
            id,
            revision,
            member: parse_account(&member)?,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn add_expense(
        id: u32,
        revision: u32,
        payer: String,
        memo: String,
        asset_id: u16,
        shares: Vec<String>,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::add_expense {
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
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn edit_expense(
        id: u32,
        revision: u32,
        index: u32,
        payer: String,
        memo: String,
        asset_id: u16,
        shares: Vec<String>,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::edit_expense {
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
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_expense(id: u32, revision: u32, index: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_expense {
            id,
            revision,
            index,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn settle_group(id: u32, revision: u32, index: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::stl_group {
            id,
            revision,
            index,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn cancel_group(id: u32, revision: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::cncl_group { id, revision })
    }

    #[psibase_plugin::authorized(Medium)]
    fn deposit(
        depositor: String,
        asset_id: u16,
        amount: String,
        request_id: Option<u32>,
    ) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        queue_action(tally::action_structs::deposit {
            depositor: parse_account(&depositor)?,
            asset_id,
            amount,
            request_id,
        })
    }

    #[psibase_plugin::authorized(High)]
    fn disown(creditor: String, asset_id: u16, amount: String, memo: String) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        queue_action(tally::action_structs::disown {
            creditor: parse_account(&creditor)?,
            asset_id,
            amount,
            memo: memo
                .parse()
                .map_err(|_| ErrorType::ConversionError("memo too long (max 80 bytes)".into()))?,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn forgive(debtor: String, asset_id: u16, amount: String) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        queue_action(tally::action_structs::forgive {
            debtor: parse_account(&debtor)?,
            asset_id,
            amount,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn rebook_fx(
        poster: String,
        from_asset: u16,
        to_asset: u16,
        amount_from: String,
        bound: FxBound,
    ) -> Result<(), Error> {
        submit_fx(
            &poster,
            from_asset,
            to_asset,
            tally::tables::FxExecution::RebookOnly(()),
            &amount_from,
            bound,
        )
    }

    #[psibase_plugin::authorized(High)]
    fn take_fx(
        poster: String,
        from_asset: u16,
        to_asset: u16,
        side: FxSide,
        amount_from: String,
        bound: FxBound,
    ) -> Result<(), Error> {
        submit_fx(
            &poster,
            from_asset,
            to_asset,
            tally::tables::FxExecution::TakeOrder(side.into()),
            &amount_from,
            bound,
        )
    }

    #[psibase_plugin::authorized(High)]
    fn path_pay(
        route: String,
        amount: String,
        min_return: String,
        request_id: Option<u32>,
    ) -> Result<(), Error> {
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

    #[psibase_plugin::authorized(High)]
    fn pay_split(
        routes: Vec<String>,
        amount_in: String,
        amount_out: String,
        request_id: Option<u32>,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::pay_split {
            routes,
            amount_in: Quantity::new(parse_raw(&amount_in)?),
            amount_out: Quantity::new(parse_raw(&amount_out)?),
            invoice: request_id.map(tally::tables::InvoiceId::Id),
        })
    }

    #[psibase_plugin::authorized(High)]
    fn iou_swap(
        from_asset: u16,
        to_asset: u16,
        amount_in: String,
        min_return: String,
        routes: Vec<String>,
    ) -> Result<(), Error> {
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

    #[psibase_plugin::authorized(High)]
    fn pay_inv(route: String, max_spend: String, request_id: u32) -> Result<(), Error> {
        if request_id == 0 {
            return Err(ErrorType::ConversionError("pay_inv requires an invoice".into()).into());
        }
        let max_spend = Quantity::new(parse_raw(&max_spend)?);
        queue_action(tally::action_structs::pay_inv {
            route,
            max_spend,
            invoice: tally::tables::InvoiceId::Id(request_id),
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_pay_auth(
        payee: String,
        asset_id: u16,
        amount: String,
        max_spend: String,
        period_seconds: u32,
        next_due_seconds: u32,
        ends_at_seconds: u32,
    ) -> Result<(), Error> {
        let amount = parse_amount_nonzero(asset_id, &amount)?;
        let max_spend = parse_amount_nonzero(asset_id, &max_spend)?;
        queue_action(tally::action_structs::st_pay_ath {
            payee: parse_account(&payee)?,
            asset_id,
            amount,
            max_spend,
            period_seconds,
            next_due: time_point(next_due_seconds),
            ends_at: time_point(ends_at_seconds),
        })
    }

    #[psibase_plugin::authorized(High)]
    fn run_pay_auth(id: u32, route: String) -> Result<(), Error> {
        queue_action(tally::action_structs::run_pay_ath { id, route })
    }

    #[psibase_plugin::authorized(Medium)]
    fn cancel_pay_auth(id: u32, force_cancel: bool) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_pay_ath { id, force_cancel })
    }

    #[psibase_plugin::authorized(Medium)]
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
        let action = tally::action_structs::st_csh_qte {
            asset_id,
            token_id,
            direction: direction.into(),
            fee_fixed,
            fx_rate,
            remaining,
            expires_at: expires_at_seconds.map(time_point),
            fund_tokens: parse_token_amount(token_id, &fund_tokens)?,
        };
        if action.fund_tokens.value == 0 {
            return queue_action(action);
        }
        if !matches!(direction, CashDirection::Out) {
            return Err(
                ErrorType::ConversionError("only out quotes can fund a vault".into()).into(),
            );
        }
        queue_funded(token_id, &fund_tokens, action)
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_cash_quote(
        asset_id: u16,
        token_id: u32,
        direction: CashDirection,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_csh_qte {
            asset_id,
            token_id,
            direction: direction.into(),
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn cash_withdraw(token_id: u32, amount: String) -> Result<(), Error> {
        let amount = parse_token_amount_nonzero(token_id, &amount)?;
        queue_action(tally::action_structs::csh_wd { token_id, amount })
    }

    #[psibase_plugin::authorized(High)]
    fn cash_out(
        cashier: String,
        asset_id: u16,
        token_id: u32,
        amount_tally: String,
        min_tokens: String,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::cash_out {
            cashier: parse_account(&cashier)?,
            asset_id,
            token_id,
            amount_tally: parse_amount_nonzero(asset_id, &amount_tally)?,
            min_tokens: parse_token_amount(token_id, &min_tokens)?,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn cash_in(
        cashier: String,
        asset_id: u16,
        token_id: u32,
        amount_tokens: String,
        min_tally: String,
    ) -> Result<(), Error> {
        queue_funded(
            token_id,
            &amount_tokens,
            tally::action_structs::cash_in {
                cashier: parse_account(&cashier)?,
                asset_id,
                token_id,
                amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
                min_tally: parse_amount(asset_id, &min_tally)?,
            },
        )
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_relay(
        asset_a: u16,
        asset_b: u16,
        reserve_a: String,
        reserve_b: String,
        fee_ppm: u32,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::st_relay {
            asset_a,
            reserve_a: parse_amount_nonzero(asset_a, &reserve_a)?,
            asset_b,
            reserve_b: parse_amount_nonzero(asset_b, &reserve_b)?,
            fee_ppm,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_relay_fee(asset_a: u16, asset_b: u16, fee_ppm: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::st_relay_fee {
            asset_a,
            asset_b,
            fee_ppm,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_relay(asset_a: u16, asset_b: u16) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_relay { asset_a, asset_b })
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_token_relay(
        asset_id: u16,
        token_id: u32,
        reserve_tally: String,
        reserve_tokens: String,
        fee_ppm: u32,
    ) -> Result<(), Error> {
        queue_funded(
            token_id,
            &reserve_tokens,
            tally::action_structs::st_tok_relay {
                asset_id,
                token_id,
                reserve_tally: parse_amount_nonzero(asset_id, &reserve_tally)?,
                reserve_tokens: parse_token_amount_nonzero(token_id, &reserve_tokens)?,
                fee_ppm,
            },
        )
    }

    #[psibase_plugin::authorized(Medium)]
    fn set_token_relay_fee(asset_id: u16, token_id: u32, fee_ppm: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::st_tok_fee {
            asset_id,
            token_id,
            fee_ppm,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn remove_token_relay(asset_id: u16, token_id: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_tok_relay { asset_id, token_id })
    }

    #[psibase_plugin::authorized(High)]
    fn token_relay_out(
        owner: String,
        asset_id: u16,
        token_id: u32,
        amount_tally: String,
        min_tokens: String,
        max_owed: String,
    ) -> Result<(), Error> {
        queue_action(tally::action_structs::tok_relay_out {
            owner: parse_account(&owner)?,
            asset_id,
            token_id,
            amount_tally: parse_amount_nonzero(asset_id, &amount_tally)?,
            min_tokens: parse_token_amount(token_id, &min_tokens)?,
            max_owed: parse_amount(asset_id, &max_owed)?,
        })
    }

    #[psibase_plugin::authorized(High, whitelist = ["social"])]
    fn token_relay_in(
        owner: String,
        asset_id: u16,
        token_id: u32,
        amount_tokens: String,
        min_tally: String,
    ) -> Result<(), Error> {
        // social cashes its app credit out into Tally in the user's currency.
        queue_funded(
            token_id,
            &amount_tokens,
            tally::action_structs::tok_relay_in {
                owner: parse_account(&owner)?,
                asset_id,
                token_id,
                amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
                min_tally: parse_amount(asset_id, &min_tally)?,
            },
        )
    }

    #[psibase_plugin::authorized(High, whitelist = ["social"])]
    fn path_cash(
        route: String,
        amount: String,
        token_id: u32,
        recipient: String,
        min_tokens: String,
        max_owed: String,
    ) -> Result<(), Error> {
        // social sells Tally for its token to pay fees and bids in the user's currency.
        queue_action(tally::action_structs::path_cash {
            route,
            amount: Quantity::new(parse_raw(&amount)?),
            token_id,
            recipient: parse_account(&recipient)?,
            min_tokens: parse_token_amount(token_id, &min_tokens)?,
            max_owed: Quantity::new(parse_raw(&max_owed)?),
        })
    }

    #[psibase_plugin::authorized(High, whitelist = ["social"])]
    fn token_sell_path(
        route: String,
        token_id: u32,
        amount_tokens: String,
        min_return: String,
    ) -> Result<(), Error> {
        // social cashes its tokens out into the user's currency through a route.
        if route.trim().is_empty() {
            return Err(ErrorType::ConversionError("route required".into()).into());
        }
        queue_funded(
            token_id,
            &amount_tokens,
            tally::action_structs::tok_sell_path {
                route,
                token_id,
                amount_tokens: parse_token_amount_nonzero(token_id, &amount_tokens)?,
                min_return: Quantity::new(parse_raw(&min_return)?),
            },
        )
    }

    #[psibase_plugin::authorized(High)]
    fn token_sell_split(
        asset_id: u16,
        token_id: u32,
        amount_tokens: String,
        legs: Vec<TokenSellLeg>,
        min_return: String,
    ) -> Result<(), Error> {
        queue_funded(
            token_id,
            &amount_tokens,
            tally::action_structs::tok_split_in {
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
            },
        )
    }

    #[psibase_plugin::authorized(Medium)]
    fn create_invite(
        asset_id: u16,
        limit: String,
        deplete_on_debit: bool,
        deposit: String,
        invite: InviteData,
    ) -> Result<(), Error> {
        const NUM_ACCOUNTS: u16 = 1;
        let amount = parse_amount(asset_id, &limit)?;
        let deposit = parse_amount(asset_id, &deposit)?;
        if amount.value == 0 && deposit.value == 0 {
            return Err(ErrorType::ConversionError(
                "an invite needs a credit line or a deposit".into(),
            )
            .into());
        }
        let invite_payload = bindings::base64::plugin::standard::decode(&invite.payload)?;
        fund_invites(1)?;
        queue_action(tally::action_structs::cr_invite {
            invite_id: invite.id,
            invite_payload,
            num_accounts: NUM_ACCOUNTS,
            asset_id,
            amount,
            deplete_on_debit,
            deposit,
        })
    }

    #[psibase_plugin::authorized(Medium)]
    fn delete_invite(invite_id: u32) -> Result<(), Error> {
        queue_action(tally::action_structs::rm_invite { invite_id })
    }

    #[psibase_plugin::authorized(Medium)]
    fn add_asset(symbol: String, precision: u8, description: String) -> Result<(), Error> {
        let symbol = AccountNumber::from_exact(&symbol)
            .map_err(|_| ErrorType::InvalidAccount(symbol.clone()))?;
        if symbol == AccountNumber::new(0) {
            return Err(ErrorType::InvalidAccount("empty symbol".into()).into());
        }
        let precision =
            Precision::new(precision).map_err(|e| ErrorType::ConversionError(e.to_string()))?;
        let description =
            Memo::new(description).map_err(|e| ErrorType::ConversionError(e.to_string()))?;
        queue_action(tally::action_structs::add_asset {
            symbol,
            precision,
            description,
        })
    }
}

impl Authorized for TallyPlugin {
    #[psibase_plugin::authorized(Low, whitelist = ["social"])]
    fn graphql(query: String) -> Result<String, Error> {
        psibase_plugin::host::server::post_graphql_get_json(&query)
    }
}

bindings::export!(TallyPlugin with_types_in bindings);
