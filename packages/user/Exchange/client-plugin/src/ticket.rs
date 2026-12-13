//! Tickets: what a person fills in (amounts and prices as text), turned
//! into the service's units and one command, with what it would do said
//! first. Integers end to end; nothing here asks anybody anything.
//!
//! These are the web page's rules (`ui/src/amounts.js`, `order-book.js`,
//! `stop-orders.js` and its ticket), written once here so that the
//! terminal and the page send the same figures. An estimate is of what
//! the plugin holds when it is made: it is never shown as a result.

use crate::api::{Choice, Draft, Estimate, Field, Form, Line, Market, Token};
use crate::logic::{amount, bar_label, decimal, price_text};

/// The most one commitment may be: the service's amounts are 40 bits.
pub const COMMITTED_MAX: u128 = (1 << 40) - 1;
/// How many levels and liquidations one market order may cross.
pub const TRADE_EVENTS: u32 = 128;
/// How many liquidations one `liquidate` processes.
pub const LIQUIDATE_EVENTS: u32 = 64;

/// What a ticket sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Send {
    /// One action of the exchange: its name and packed arguments.
    Action(&'static str, Vec<u8>),
    /// The wallet's transfer into, or out of, the user's trading balance.
    Deposit {
        token: u32,
        units: u64,
    },
    Withdraw {
        token: u32,
        units: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub lines: Vec<Line>,
    pub action: String,
    /// The amount as understood, written plainly.
    pub amount: String,
    pub send: Send,
}

/// What a ticket is read against: the market as held, the balance it
/// would spend from, the tokens it names where it names any.
#[derive(Default)]
pub struct Context<'a> {
    pub market: Option<&'a Market>,
    /// The trading balance of the token the ticket spends, where held.
    pub available: Option<u128>,
    /// `create_market`: base and quote; `deposit`, `withdraw`: the token.
    pub token: Option<&'a Token>,
    pub other: Option<&'a Token>,
    /// The user has an armed stop at this market, side and trigger.
    pub joins_a_stop: bool,
    /// A token of the ticket whose terms the user is not known to have
    /// accepted, and what is known: not accepted or rejected (the ticket
    /// is then not filled in), or that the exchange cannot see it.
    pub gate: Option<(&'a Token, crate::grant::Seen)>,
    /// What the user's wallet holds of the token the ticket takes from it
    /// (a deposit) or spends (an order), where the user lets the exchange
    /// read it. On the device only.
    pub wallet: Option<u128>,
}

type Fallible<T> = Result<T, String>;

fn line(label: &str, text: impl Into<String>) -> Line {
    Line {
        label: label.to_string(),
        text: text.into(),
    }
}

fn with(value: u128, token: &Token) -> String {
    format!("{} {}", amount(value, token), token.symbol)
}

/// An amount written plainly: no grouping, trailing zeros dropped.
pub fn plain(value: u128, precision: u8) -> String {
    decimal(value, precision, precision).replace(',', "")
}

/// A decimal number as a person writes it, in the smallest unit of
/// `precision` places. THE ONE PLACE typed text becomes units, for the page,
/// the terminal and `clpsi call` alike (the cases every one of them is held
/// to: tests/amount-cases.json).
///
/// Read: digits with at most one point, digits on either side of it or on
/// both (".1" is 0.1, "1." is 1), spaces around it, and commas in the whole
/// part where they group it in threes as this plugin writes it ("1,000.5").
/// Refused, each in words and never rounded: nothing, a lone point, a sign,
/// an exponent, anything else that is not a digit; a comma that is not such
/// a separator ("1,5" is NOT read as 15); more decimals than `precision`;
/// more than 2^64 - 1 units; zero unless `allow_zero`.
pub fn atoms(text: &str, precision: u8, name: &str, allow_zero: bool) -> Fallible<u128> {
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let whole = if whole.contains(',') {
        let mut groups = whole.split(',');
        let first = groups.next().unwrap_or("");
        if !digits(&whole.replace(',', "")) || !digits(fraction) {
            return Err(format!("{name} must be a positive decimal number."));
        }
        if first.is_empty() || first.len() > 3 || groups.any(|g| g.len() != 3) {
            return Err(format!(
                "{name} has a comma that is not a thousands separator: write 1,000.5 or 1000.5."
            ));
        }
        whole.replace(',', "")
    } else {
        whole.to_string()
    };
    if (whole.is_empty() && fraction.is_empty()) || !digits(&whole) || !digits(fraction) {
        return Err(format!("{name} must be a positive decimal number."));
    }
    if fraction.len() > precision as usize {
        return Err(format!(
            "{name} supports at most {precision} decimal places."
        ));
    }
    let scale = 10u128.pow(precision as u32);
    let padded = format!("{fraction:0<width$}", width = precision as usize);
    let value = if whole.is_empty() {
        Some(0)
    } else {
        whole.parse::<u128>().ok()
    }
    .and_then(|w| w.checked_mul(scale))
    .and_then(|w| w.checked_add(padded.parse::<u128>().unwrap_or(0)))
    .filter(|v| *v <= u64::MAX as u128)
    .ok_or_else(|| format!("{name} is outside the allowed range."))?;
    if value == 0 && !allow_zero {
        return Err(format!("{name} is outside the allowed range."));
    }
    Ok(value)
}

/// An amount, or a percentage of what is available.
fn amount_of(text: &str, precision: u8, name: &str, available: Option<u128>) -> Fallible<u128> {
    match text.trim().strip_suffix('%') {
        Some(percent) => {
            let hundredths = atoms(percent, 2, "Percentage", false)?;
            if hundredths > 10_000 {
                return Err("Choose a percentage up to 100%.".to_string());
            }
            let available = available.ok_or("What is available is not known: write the amount.")?;
            Ok(available * hundredths / 10_000)
        }
        None => atoms(text, precision, name, false),
    }
}

fn committed(value: u128, name: &str) -> Fallible<u64> {
    if value == 0 || value > COMMITTED_MAX {
        return Err(format!("{name} is too large for this market."));
    }
    Ok(value as u64)
}

/// A price as a person writes it, in the market's ticks.
pub fn price_ticks(text: &str, market: &Market) -> Fallible<u64> {
    let numerator = atoms(text, market.quote.precision, "Price", false)? * market.base_lot as u128;
    let denominator = market.quote_tick as u128 * 10u128.pow(market.base.precision as u32);
    if denominator == 0 || numerator % denominator != 0 {
        return Err(format!(
            "Price must be an exact multiple of this market's price step ({} {}).",
            market.price_step, market.quote.symbol
        ));
    }
    u64::try_from(numerator / denominator)
        .ok()
        .filter(|t| *t > 0)
        .ok_or_else(|| "Price is outside the allowed range.".to_string())
}

fn ticks_of(draft: &Draft, market: &Market) -> Fallible<u64> {
    if draft.ticks > 0 {
        Ok(draft.ticks)
    } else {
        price_ticks(&draft.price, market)
    }
}

fn k_of(market: &Market) -> u128 {
    market.k.parse().unwrap_or(0)
}

/// What the relay alone pays for `input`.
pub fn relay_output(market: &Market, sell_base: bool, input: u128) -> u128 {
    let (reserve_in, reserve_out) = if sell_base {
        (market.x, market.y)
    } else {
        (market.y, market.x)
    };
    let denominator = reserve_in as u128 + input;
    if denominator == 0 {
        return 0;
    }
    let remaining = k_of(market).div_ceil(denominator);
    (reserve_out as u128).saturating_sub(remaining)
}

/// A stop's trigger must not be reached already: the service's own
/// comparison of reserves, with its rounding.
pub fn stop_trigger(trigger: u64, market: &Market, sell_base: bool) -> Fallible<u64> {
    let native = trigger as u128 * market.quote_tick as u128;
    if trigger == 0 {
        return Err("Trigger price must be positive.".to_string());
    }
    if trigger > u32::MAX as u64 || native > COMMITTED_MAX || market.base_lot == 0 {
        return Err("Trigger price is outside this market's range.".to_string());
    }
    let k = k_of(market);
    let target = if sell_base {
        k.checked_mul(market.base_lot as u128).map(|v| v / native)
    } else {
        k.checked_mul(native).map(|v| v / market.base_lot as u128)
    }
    .ok_or("Trigger price is outside this market's range.")?;
    // The whole root of `target`.
    let (mut low, mut high) = (0u128, 1u128 << 64);
    while low + 1 < high {
        let middle = (low + high) / 2;
        if middle <= target / middle {
            low = middle;
        } else {
            high = middle;
        }
    }
    if low < 1 || low > COMMITTED_MAX {
        return Err("Choose a trigger closer to the current market price.".to_string());
    }
    if low <= (if sell_base { market.x } else { market.y }) as u128 {
        return Err(if sell_base {
            "A sell stop must trigger further below the current market price."
        } else {
            "A buy stop must trigger further above the current market price."
        }
        .to_string());
    }
    Ok(trigger)
}

/// Why a market takes no new credit; empty: it does.
fn no_credit(market: &Market) -> &'static str {
    crate::logic::no_credit(market.margin_enabled, market.funding_paused)
}

fn open_market<'a>(context: &Context<'a>) -> Fallible<&'a Market> {
    context
        .market
        .ok_or_else(|| "Open a market first.".to_string())
}

/// The token a ticket spends from the trading balance, where it is one.
pub fn spends<'a>(draft: &Draft, market: Option<&'a Market>) -> Option<&'a Token> {
    let m = market?;
    match draft.kind.as_str() {
        "market" | "limit" | "stop" => Some(if draft.side { &m.quote } else { &m.base }),
        "borrow" | "lend" => Some(if draft.side { &m.base } else { &m.quote }),
        "repay" => Some(if draft.side { &m.quote } else { &m.base }),
        "add_liquidity" => Some(&m.base),
        _ => None,
    }
}

/// The tickets that put the user into a market's tokens, or a token into
/// the exchange: asked only of a user who accepted the tokens' terms. What
/// takes a position out (cancel, settle, repay, withdraw, remove) is not.
/// The token a ticket is held back for, and whether its terms were
/// rejected: only where the exchange SEES that they are not accepted.
fn held_back<'a>(context: &Context<'a>, kind: &str) -> Option<(&'a Token, bool)> {
    use crate::grant::Seen;
    match context.gate.filter(|_| asks_acceptance(kind)) {
        Some((token, Seen::NotAccepted)) => Some((token, false)),
        Some((token, Seen::Rejected)) => Some((token, true)),
        _ => None,
    }
}

pub fn asks_acceptance(kind: &str) -> bool {
    matches!(
        kind,
        "market"
            | "limit"
            | "level"
            | "stop"
            | "borrow"
            | "lend"
            | "add_liquidity"
            | "create_market"
            | "deposit"
    )
}

/// What a ticket's button says.
pub fn action(draft: &Draft, market: Option<&Market>) -> String {
    let base = market.map_or("", |m| m.base.symbol.as_str());
    let side = |yes: &str, no: &str| {
        if draft.side {
            yes.to_string()
        } else {
            no.to_string()
        }
    };
    match draft.kind.as_str() {
        "market" | "limit" => format!("{} {base}", side("Buy", "Sell")),
        "stop" => format!("Place {} stop", side("buy", "sell")),
        "borrow" => format!(
            "Borrow {}",
            market.map_or("", |m| if draft.side {
                m.quote.symbol.as_str()
            } else {
                m.base.symbol.as_str()
            })
        ),
        "repay" => "Repay and release collateral".to_string(),
        "lend" => "Supply to lending vault".to_string(),
        "unlend" => "Withdraw from lending vault".to_string(),
        "add_liquidity" => "Add liquidity".to_string(),
        "remove_liquidity" => "Remove liquidity".to_string(),
        "create_market" => "Create market".to_string(),
        "deposit" => "Deposit".to_string(),
        "withdraw" => "Withdraw".to_string(),
        "cancel" => "Cancel order".to_string(),
        "settle" => "Receive order proceeds".to_string(),
        "cancel_stop" => "Cancel stop order".to_string(),
        "claim_stop" => "Return stop funds".to_string(),
        "claim" => "Receive position proceeds".to_string(),
        "liquidate" => "Process liquidations".to_string(),
        "process" => "Process stop orders".to_string(),
        "renew" => "Renew lending term".to_string(),
        _ => String::new(),
    }
}

/// A ticket read in full: what it would do and what it sends, or why it
/// cannot be sent.
pub fn plan(draft: &Draft, context: &Context) -> Fallible<Plan> {
    // A token whose terms the user has not accepted is not traded here.
    if let Some((token, rejected)) = held_back(context, &draft.kind) {
        return Err(crate::logic::accept_to_trade(token, rejected).0);
    }
    let done = |lines: Vec<Line>, amount: String, send: Send| {
        Ok(Plan {
            lines,
            action: action(draft, context.market),
            amount,
            send,
        })
    };
    match draft.kind.as_str() {
        "market" => {
            let m = open_market(context)?;
            if m.funding_paused {
                return Err(no_credit(m).to_string());
            }
            let sell = !draft.side;
            let (input, output) = if sell {
                (&m.base, &m.quote)
            } else {
                (&m.quote, &m.base)
            };
            let spend = committed(
                amount_of(&draft.amount, input.precision, "Amount", context.available)?,
                "Amount",
            )?;
            let slip = atoms(
                if draft.second.trim().is_empty() {
                    "1"
                } else {
                    &draft.second
                },
                2,
                "Slippage",
                true,
            )?;
            if slip > 5000 {
                return Err("Slippage must be 50% or less.".to_string());
            }
            let expected = relay_output(m, sell, spend as u128);
            let minimum = expected * (10_000 - slip) / 10_000;
            if minimum < 1 || minimum > u64::MAX as u128 {
                return Err("Order is too small for a nonzero minimum output.".to_string());
            }
            done(
                vec![
                    line(
                        if sell { "You sell" } else { "You spend" },
                        with(spend as u128, input),
                    ),
                    line("Estimated receive", with(expected, output)),
                    line("Minimum receive", with(minimum, output)),
                    line("Trading fee", "0%"),
                ],
                plain(spend as u128, input.precision),
                Send::Action(
                    "trade",
                    psio::to_pssz(&(m.id, sell, spend, minimum as u64, TRADE_EVENTS)),
                ),
            )
        }
        "limit" => {
            let m = open_market(context)?;
            if m.funding_paused {
                return Err(no_credit(m).to_string());
            }
            let p = ticks_of(draft, m)?;
            let (lot, per_lot) = (m.base_lot as u128, p as u128 * m.quote_tick as u128);
            let size = match draft.amount.trim().strip_suffix('%') {
                // A part of what is available, in whole lots.
                Some(_) => {
                    let part = amount_of(&draft.amount, 0, "Size", context.available)?;
                    if draft.side {
                        part / per_lot * lot
                    } else {
                        part / lot * lot
                    }
                }
                None => atoms(&draft.amount, m.base.precision, "Size", false)?,
            };
            if size == 0 || size % lot != 0 {
                return Err(format!(
                    "Order size must be a multiple of this market's smallest size ({} {}).",
                    m.min_size, m.base.symbol
                ));
            }
            let total = size / lot * per_lot;
            let commits = committed(if draft.side { total } else { size }, "Order")?;
            done(
                vec![
                    line(
                        "Limit price",
                        format!("{} {}", price_text(p as u128, m), m.quote.symbol),
                    ),
                    line("Size", with(size, &m.base)),
                    line("Order value", with(total, &m.quote)),
                    line("Trading fee", "0%"),
                ],
                plain(size, m.base.precision),
                Send::Action("limit", psio::to_pssz(&(m.id, draft.side, p, commits))),
            )
        }
        "stop" => {
            let m = open_market(context)?;
            if m.funding_paused {
                return Err(no_credit(m).to_string());
            }
            let sell = !draft.side;
            let input = if sell { &m.base } else { &m.quote };
            let trigger = stop_trigger(ticks_of(draft, m)?, m, sell)?;
            let reserve = committed(
                amount_of(&draft.amount, input.precision, "Amount", context.available)?,
                "Amount",
            )?;
            let minimum = if context.joins_a_stop {
                1
            } else if sell {
                m.base_lot as u128
            } else {
                trigger as u128 * m.quote_tick as u128
            };
            if (reserve as u128) < minimum {
                return Err(format!(
                    "Minimum amount at this stop price: {}.",
                    with(minimum, input)
                ));
            }
            done(
                vec![
                    line(
                        "Trigger",
                        format!(
                            "At or {} {} {}",
                            if sell { "below" } else { "above" },
                            price_text(trigger as u128, m),
                            m.quote.symbol
                        ),
                    ),
                    line("Minimum amount at this stop price", with(minimum, input)),
                    line("Amount reserved", with(reserve as u128, input)),
                    line("Execution", "Market order on trigger"),
                    line(
                        "Unfilled amount",
                        "Returned to your trading balance when claimed",
                    ),
                ],
                plain(reserve as u128, input.precision),
                Send::Action("stop", psio::to_pssz(&(m.id, sell, trigger, reserve))),
            )
        }
        "borrow" => {
            let m = open_market(context)?;
            if !no_credit(m).is_empty() {
                return Err(no_credit(m).to_string());
            }
            let long = draft.side;
            let p = ticks_of(draft, m)?;
            let per_lot = p as u128 * m.quote_tick as u128;
            let (pledge, debt) = if long {
                (&m.base, &m.quote)
            } else {
                (&m.quote, &m.base)
            };
            let (collateral_unit, face_unit) = if long {
                (2 * m.base_lot as u128, per_lot)
            } else {
                (2 * per_lot, m.base_lot as u128)
            };
            let collateral = match draft.amount.trim().strip_suffix('%') {
                Some(_) => {
                    amount_of(&draft.amount, 0, "Collateral", context.available)? / collateral_unit
                        * collateral_unit
                }
                None => atoms(&draft.amount, pledge.precision, "Collateral", false)?,
            };
            if collateral == 0 || collateral % collateral_unit != 0 {
                return Err(format!(
                    "Collateral must be a multiple of {}.",
                    with(collateral_unit, pledge)
                ));
            }
            let units = collateral / collateral_unit;
            committed(collateral, "Loan collateral")?;
            let face = committed(units * face_unit, "Loan face debt")? as u128;
            let fee = face_unit.div_ceil(100);
            if fee >= face_unit {
                return Err("This price is too small to lend at in this market.".to_string());
            }
            let mut lines = vec![
                line(
                    "Liquidated at",
                    format!("{} {}", price_text(p as u128, m), m.quote.symbol),
                ),
                line("Collateral locked", with(collateral, pledge)),
                line("You receive", with(face - fee * units, debt)),
                line("Amount owed", with(face, debt)),
            ];
            if m.maturity > 0 {
                lines.push(line("Credit maturity", bar_label(m.maturity, 86_400)));
            }
            done(
                lines,
                plain(collateral, pledge.precision),
                Send::Action("borrow", psio::to_pssz(&(m.id, long, p, units as u64))),
            )
        }
        "repay" => {
            let m = open_market(context)?;
            let long = draft.side;
            let p = ticks_of(draft, m)?;
            let per_lot = p as u128 * m.quote_tick as u128;
            let (pledge, debt) = if long {
                (&m.base, &m.quote)
            } else {
                (&m.quote, &m.base)
            };
            let (collateral_unit, face_unit) = if long {
                (2 * m.base_lot as u128, per_lot)
            } else {
                (2 * per_lot, m.base_lot as u128)
            };
            let units = if draft.amount.trim().is_empty() {
                draft.owned as u128
            } else {
                let repaid = atoms(&draft.amount, debt.precision, "Repayment", false)?;
                if face_unit == 0 || repaid % face_unit != 0 {
                    return Err(format!(
                        "Repayment must be a multiple of {}.",
                        with(face_unit, debt)
                    ));
                }
                repaid / face_unit
            };
            if units == 0
                || (draft.owned > 0 && units > draft.owned as u128)
                || units > u64::MAX as u128
            {
                return Err("Repayment is more than is owed.".to_string());
            }
            done(
                vec![
                    line("You repay", with(units * face_unit, debt)),
                    line("Collateral released", with(units * collateral_unit, pledge)),
                ],
                plain(units * face_unit, debt.precision),
                Send::Action("repay", psio::to_pssz(&(m.id, long, p, units as u64))),
            )
        }
        "lend" => {
            let m = open_market(context)?;
            if !no_credit(m).is_empty() {
                return Err(no_credit(m).to_string());
            }
            let token = if draft.side { &m.base } else { &m.quote };
            let lent = committed(
                amount_of(&draft.amount, token.precision, "Amount", context.available)?,
                "Amount",
            )?;
            done(
                vec![
                    line("You lend", with(lent as u128, token)),
                    line(
                        "To",
                        format!("the {} lending vault of {}", token.symbol, m.pair),
                    ),
                ],
                plain(lent as u128, token.precision),
                Send::Action("lend", psio::to_pssz(&(m.id, draft.side, lent))),
            )
        }
        "unlend" => {
            let m = open_market(context)?;
            let token = if draft.side { &m.base } else { &m.quote };
            let (supply, vault, debt) = if draft.side {
                (m.lending_base, m.vault_base, m.debt_base)
            } else {
                (m.lending_quote, m.vault_quote, m.debt_quote)
            };
            let (supply, nav, owned) = (
                supply.max(1) as u128,
                vault as u128 + debt as u128,
                draft.owned as u128,
            );
            let maximum = owned * nav / supply;
            let shares = if draft.amount.trim().is_empty() {
                owned
            } else {
                let wanted = atoms(&draft.amount, token.precision, "Amount", false)?;
                if wanted > maximum {
                    return Err("Withdrawal exceeds your lending balance.".to_string());
                }
                if wanted == maximum {
                    owned
                } else {
                    wanted * supply / nav.max(1)
                }
            };
            if shares == 0 || shares > u64::MAX as u128 {
                return Err("Withdrawal amount is too small.".to_string());
            }
            done(
                vec![
                    line("You receive", with(shares * nav / supply, token)),
                    line("From", format!("the {} lending vault's cash", token.symbol)),
                ],
                plain(shares * nav / supply, token.precision),
                Send::Action("unlend", psio::to_pssz(&(m.id, draft.side, shares as u64))),
            )
        }
        "add_liquidity" => {
            let m = open_market(context)?;
            if m.funding_paused {
                return Err(no_credit(m).to_string());
            }
            let base = amount_of(&draft.amount, m.base.precision, "Amount", context.available)?;
            if m.x == 0 || m.lp_supply == 0 {
                return Err("This market's relay is empty.".to_string());
            }
            let supply = m.lp_supply as u128;
            let shares = committed(base * supply / m.x as u128, "Liquidity amount")?;
            let shares_wide = shares as u128;
            done(
                vec![
                    line(
                        "Required base",
                        with((shares_wide * m.x as u128).div_ceil(supply), &m.base),
                    ),
                    line(
                        "Required quote",
                        with((shares_wide * m.y as u128).div_ceil(supply), &m.quote),
                    ),
                ],
                plain(base, m.base.precision),
                Send::Action("addliq", psio::to_pssz(&(m.id, shares))),
            )
        }
        "remove_liquidity" => {
            let m = open_market(context)?;
            let percent = atoms(
                if draft.amount.trim().is_empty() {
                    "100"
                } else {
                    draft.amount.trim().trim_end_matches('%')
                },
                2,
                "Percentage",
                false,
            )?;
            if percent > 10_000 {
                return Err("Choose a percentage up to 100%.".to_string());
            }
            let shares = draft.owned as u128 * percent / 10_000;
            if shares == 0 {
                return Err("This amount is too small to withdraw.".to_string());
            }
            let supply = m.lp_supply.max(1) as u128;
            done(
                vec![
                    line("You receive", with(shares * m.x as u128 / supply, &m.base)),
                    line("Plus", with(shares * m.y as u128 / supply, &m.quote)),
                ],
                plain(percent, 2),
                Send::Action("remliq", psio::to_pssz(&(m.id, shares as u64))),
            )
        }
        "create_market" => {
            let (Some(base), Some(quote)) = (context.token, context.other) else {
                return Err("Give the numbers of two tokens.".to_string());
            };
            if base.id == quote.id {
                return Err("Choose two different tokens.".to_string());
            }
            if let Some(refused) = [base, quote].into_iter().find(|t| !t.refused.is_empty()) {
                return Err(crate::logic::not_held_text(refused));
            }
            let lot = committed(
                atoms(&draft.lot, base.precision, "Smallest order", false)?,
                "Smallest order",
            )?;
            let step = atoms(&draft.price, quote.precision, "Price step", false)?;
            let scale = 10u128.pow(base.precision as u32);
            if step * lot as u128 % scale != 0 {
                return Err("The price step is too small for this smallest order.".to_string());
            }
            let tick = committed(step * lot as u128 / scale, "Price step")?;
            let base_reserve = committed(
                atoms(&draft.amount, base.precision, "Base reserve", false)?,
                "Base reserve",
            )?;
            let quote_reserve = committed(
                atoms(&draft.second, quote.precision, "Quote reserve", false)?,
                "Quote reserve",
            )?;
            let opening = quote_reserve as u128 * scale / base_reserve as u128;
            done(
                vec![
                    line("Market", format!("{}/{}", base.symbol, quote.symbol)),
                    line(
                        "Opening price",
                        format!(
                            "{} {}",
                            decimal(opening, quote.precision, quote.precision.min(6)),
                            quote.symbol
                        ),
                    ),
                    line("Smallest order", with(lot as u128, base)),
                    line("Price step", with(step, quote)),
                    line("Funded from", "your trading balances of the two tokens"),
                    line("Its tokens", format!("{}. {}.", base.say, quote.say)),
                ],
                plain(base_reserve as u128, base.precision),
                Send::Action(
                    "create",
                    psio::to_pssz(&(base.id, quote.id, base_reserve, quote_reserve, lot, tick)),
                ),
            )
        }
        "deposit" | "withdraw" => {
            let deposit = draft.kind == "deposit";
            // (No token chosen yet is not a token that does not exist.)
            let token = context.token.ok_or_else(|| match (draft.token, deposit) {
                (0, true) => "Choose the token to deposit.".to_string(),
                (0, false) => "Choose the token to withdraw.".to_string(),
                (number, _) => format!("There is no token with the number {number}."),
            })?;
            if deposit && !token.refused.is_empty() {
                return Err(crate::logic::not_held_text(token));
            }
            // (A deposit's percentage is of what the wallet holds, where
            // the user lets the exchange read it.)
            let units = amount_of(
                &draft.amount,
                token.precision,
                "Amount",
                if deposit {
                    context.wallet
                } else {
                    context.available
                },
            )? as u64;
            if let Some(has) = context.wallet.filter(|has| deposit && units as u128 > *has) {
                return Err(format!("Your wallet has {}.", with(has, token)));
            }
            let (wallet, trading) = (
                "your wallet balance",
                "your trading balance at the exchange",
            );
            done(
                vec![
                    line(
                        if deposit {
                            "You deposit"
                        } else {
                            "You withdraw"
                        },
                        with(units as u128, token),
                    ),
                    line("From", if deposit { wallet } else { trading }),
                    line("To", if deposit { trading } else { wallet }),
                    line("Approved in", "your wallet, before anything moves"),
                ]
                .into_iter()
                .chain(
                    context
                        .wallet
                        .filter(|_| deposit)
                        .map(|has| line("Your wallet has", with(has, token))),
                )
                .collect(),
                plain(units as u128, token.precision),
                if deposit {
                    Send::Deposit {
                        token: token.id,
                        units,
                    }
                } else {
                    Send::Withdraw {
                        token: token.id,
                        units,
                    }
                },
            )
        }
        // What is done to a row, or to a market, with nothing to fill in.
        "cancel" | "settle" | "claim" => {
            let m = open_market(context)?;
            if draft.ticks == 0 {
                return Err("This needs the row's price.".to_string());
            }
            let method = match draft.kind.as_str() {
                "cancel" => "cancel",
                "settle" => "settle",
                _ => "claim",
            };
            done(
                Vec::new(),
                String::new(),
                Send::Action(method, psio::to_pssz(&(m.id, draft.side, draft.ticks))),
            )
        }
        "cancel_stop" | "claim_stop" => {
            if draft.owned == 0 {
                return Err("This needs the stop's number.".to_string());
            }
            done(
                Vec::new(),
                String::new(),
                Send::Action(
                    if draft.kind == "cancel_stop" {
                        "cancelstop"
                    } else {
                        "claimstop"
                    },
                    psio::to_pssz(&(draft.owned,)),
                ),
            )
        }
        "liquidate" => done(
            Vec::new(),
            String::new(),
            Send::Action(
                "liquidate",
                psio::to_pssz(&(open_market(context)?.id, LIQUIDATE_EVENTS)),
            ),
        ),
        "process" => done(
            Vec::new(),
            String::new(),
            Send::Action("process", psio::to_pssz(&(open_market(context)?.id,))),
        ),
        "renew" => {
            let m = open_market(context)?;
            if m.debt_base > 0 || m.debt_quote > 0 {
                return Err(
                    "A new lending term starts after all of this market's debt is closed."
                        .to_string(),
                );
            }
            done(
                Vec::new(),
                String::new(),
                Send::Action("renew", psio::to_pssz(&(m.id,))),
            )
        }
        _ => Err("no such ticket".to_string()),
    }
}

/// The three kinds of an order, chosen among in one ticket.
const SPOT: [(&str, &str); 3] = [
    ("market", "Market"),
    ("limit", "Limit"),
    ("stop", "Stop market"),
];
const PARTS: [u32; 4] = [25, 50, 75, 100];

/// `percent` of the relay's price, in ticks, as a price a field can hold.
fn near(market: &Market, percent: u128) -> String {
    let ticks = market.price_ticks as u128 * percent / 100;
    if ticks == 0 {
        String::new()
    } else {
        plain(
            crate::logic::price_atoms(ticks, market),
            market.quote.precision,
        )
    }
}

/// How a ticket is laid out: what it asks, in which words, and what each
/// field opens with. THE ONE PLACE: the page and the terminal draw this.
/// `signed_in`: somebody is, as far as the caller may know.
pub fn form(draft: &Draft, context: &Context, signed_in: bool) -> Form {
    let m = context.market;
    // A level of the book pointed at (`side`: it is a bid): a limit order
    // at its price on the side that trades against it (an offer is bought).
    let pointed = Draft {
        kind: "limit".to_string(),
        side: !draft.side,
        ..draft.clone()
    };
    let draft = if draft.kind == "level" {
        &pointed
    } else {
        draft
    };
    let (base, quote) = (
        m.map_or("", |m| m.base.symbol.as_str()),
        m.map_or("", |m| m.quote.symbol.as_str()),
    );
    let side = |yes: &str, no: &str| {
        if draft.side {
            yes.to_string()
        } else {
            no.to_string()
        }
    };
    let field = |name: &str, label: &str, unit: &str, value: String, placeholder: &str| Field {
        name: name.to_string(),
        label: label.to_string(),
        unit: unit.to_string(),
        value,
        placeholder: placeholder.to_string(),
    };
    // The price a row or a level gave, written; else a default by the relay.
    let price_at = |percent: u128| match m {
        Some(m) if draft.ticks > 0 => plain(
            crate::logic::price_atoms(draft.ticks as u128, m),
            m.quote.precision,
        ),
        Some(m) => near(m, percent),
        None => String::new(),
    };
    let mut form = Form {
        kind: draft.kind.clone(),
        draft: draft.clone(),
        ..Form::default()
    };
    let spot = SPOT.iter().any(|(kind, _)| *kind == draft.kind);
    if spot {
        form.title = "Place an order".to_string();
        form.sides = vec!["Buy".to_string(), "Sell".to_string()];
        form.kinds = SPOT
            .iter()
            .map(|(kind, label)| Choice {
                kind: kind.to_string(),
                label: label.to_string(),
            })
            .collect();
        form.parts = PARTS.to_vec();
    }
    let spend = |label_buy: &str| {
        field(
            "amount",
            if draft.side {
                label_buy
            } else {
                "Amount to sell"
            },
            &side(quote, base),
            String::new(),
            "0.00",
        )
    };
    match draft.kind.as_str() {
        "market" => {
            form.fields = vec![
                spend("Amount to spend"),
                field("second", "Slippage limit", "%", "1.00".to_string(), ""),
            ];
            form.note = "Your order executes against available buy and sell liquidity. Your minimum receive amount is protected.".to_string();
        }
        "limit" => {
            // A resting order is below the market to buy, above it to sell.
            form.fields = vec![
                field(
                    "price",
                    "Limit price",
                    quote,
                    price_at(if draft.side { 95 } else { 105 }),
                    "0.00",
                ),
                field("amount", "Size", base, String::new(), "0.00"),
            ];
            form.note = "A limit order executes at your price or better. You can cancel its remaining amount at any time.".to_string();
        }
        "stop" => {
            // A stop not yet reached is above the market to buy, below it to sell.
            form.fields = vec![
                field(
                    "price",
                    "Trigger price",
                    quote,
                    price_at(if draft.side { 105 } else { 95 }),
                    "0.00",
                ),
                spend("Amount to spend"),
            ];
            form.note = "Your order is funded now and executes at market when the trigger is reached. The execution price may differ from the trigger. What it bought and what it did not spend are held for you by the exchange, to claim.".to_string();
        }
        "borrow" => {
            form.title = "Open a margin loan".to_string();
            form.sides = vec![format!("Long {base}"), format!("Short {base}")];
            form.parts = PARTS.to_vec();
            // 80% / 120% of the relay's price, and the collateral of ONE
            // unit of the loan there (two lots, or their value).
            let (mut price, mut collateral) = (String::new(), String::new());
            if let Some(m) = m {
                let ticks = if draft.ticks > 0 {
                    draft.ticks as u128
                } else {
                    m.price_ticks as u128 * if draft.side { 80 } else { 120 } / 100
                };
                price = price_at(if draft.side { 80 } else { 120 });
                collateral = if draft.side {
                    plain(2 * m.base_lot as u128, m.base.precision)
                } else if ticks > 0 {
                    plain(2 * ticks * m.quote_tick as u128, m.quote.precision)
                } else {
                    String::new()
                };
                form.problem = no_credit(m).to_string();
            }
            form.fields = vec![
                field("price", "Liquidation price", quote, price, "0.00"),
                field(
                    "amount",
                    "Collateral amount",
                    &side(base, quote),
                    collateral,
                    "",
                ),
            ];
            form.note = "Collateral remains reserved until repayment or liquidation. The financing charge is included in the amount owed.".to_string();
        }
        "repay" => {
            form.title = "Repay a margin loan".to_string();
            // All of it, written out: an empty field means the same.
            let all = m.map_or(String::new(), |m| {
                let per_lot = draft.ticks as u128 * m.quote_tick as u128;
                let (face_unit, debt) = if draft.side {
                    (per_lot, &m.quote)
                } else {
                    (m.base_lot as u128, &m.base)
                };
                plain(draft.owned as u128 * face_unit, debt.precision)
            });
            form.fields = vec![field(
                "amount",
                "Amount to repay",
                &side(quote, base),
                all,
                "all of it",
            )];
            form.note =
                "Repay the amount owed and release collateral. The financing charge is included."
                    .to_string();
        }
        "lend" => {
            form.title = "Lend to a vault".to_string();
            form.sides = vec![format!("{base} vault"), format!("{quote} vault")];
            form.parts = PARTS.to_vec();
            form.fields = vec![field(
                "amount",
                "Amount to lend",
                &side(base, quote),
                String::new(),
                "0.00",
            )];
            form.note = "Your lending position includes available cash and outstanding loans. Withdrawals use available cash; lent funds become available when loans are repaid.".to_string();
            form.problem = m.map_or("", no_credit).to_string();
        }
        "unlend" => {
            form.title = format!("Withdraw {} from its lending vault", side(base, quote));
            let all = m.map_or(String::new(), |m| {
                let (supply, vault, debt, token) = if draft.side {
                    (m.lending_base, m.vault_base, m.debt_base, &m.base)
                } else {
                    (m.lending_quote, m.vault_quote, m.debt_quote, &m.quote)
                };
                plain(
                    draft.owned as u128 * (vault as u128 + debt as u128) / supply.max(1) as u128,
                    token.precision,
                )
            });
            form.fields = vec![field(
                "amount",
                "Amount to withdraw",
                &side(base, quote),
                all,
                "all of it",
            )];
            form.note = "Withdrawals use available cash. Funds lent to borrowers become available when loans are repaid.".to_string();
        }
        "add_liquidity" => {
            form.title = "Add liquidity to the relay".to_string();
            form.parts = PARTS.to_vec();
            form.fields = vec![field(
                "amount",
                "Amount to add",
                base,
                String::new(),
                "0.01",
            )];
            form.note = "Both tokens are supplied in the relay's proportion: you give the base amount, and the quote amount it requires is shown.".to_string();
            if m.is_some_and(|m| m.funding_paused) {
                form.problem = m.map_or("", no_credit).to_string();
            }
        }
        "remove_liquidity" => {
            form.title = "Remove liquidity from the relay".to_string();
            form.fields = vec![field(
                "amount",
                "Portion to remove",
                "%",
                "100".to_string(),
                "",
            )];
            form.note = "Choose the portion of your supplied liquidity to remove. Outstanding loans must remain fully backed.".to_string();
        }
        "create_market" => {
            form.title = "Create a new market".to_string();
            // The open market's tokens and rules, to start from.
            let number = |token: Option<&Token>, given: u32| match (given, token) {
                (0, Some(token)) => token.id.to_string(),
                (0, None) => String::new(),
                (given, _) => given.to_string(),
            };
            form.fields = vec![
                field(
                    "token",
                    "Base token number",
                    "",
                    number(m.map(|m| &m.base), draft.token),
                    "a token's number",
                ),
                field(
                    "other",
                    "Quote token number",
                    "",
                    number(m.map(|m| &m.quote), draft.other),
                    "a token's number",
                ),
                field(
                    "amount",
                    "Base reserve",
                    context.token.map_or("", |t| t.symbol.as_str()),
                    String::new(),
                    "1.0",
                ),
                field(
                    "second",
                    "Quote reserve",
                    context.other.map_or("", |t| t.symbol.as_str()),
                    String::new(),
                    "100.0",
                ),
                field(
                    "lot",
                    "Smallest order (base)",
                    "",
                    m.map_or("0.0001".to_string(), |m| m.min_size.replace(',', "")),
                    "",
                ),
                field(
                    "price",
                    "Price step (quote)",
                    "",
                    m.map_or("1".to_string(), |m| m.price_step.replace(',', "")),
                    "",
                ),
            ];
            form.note = "Choose two tokens and supply the initial buy and sell liquidity from your trading balances. You set the starting price with the amounts you supply. The same pair may be listed more than once. What each token's issuer has a say over is said of the market, for those who trade it.".to_string();
        }
        "deposit" | "withdraw" => {
            let deposit = draft.kind == "deposit";
            form.title = if deposit {
                "Deposit: from your wallet to your trading balance"
            } else {
                "Withdraw: from your trading balance to your wallet"
            }
            .to_string();
            // (Of the trading balance for a withdrawal; of the wallet's
            // balance for a deposit, where it is known.)
            if !deposit || context.wallet.is_some() {
                form.parts = PARTS.to_vec();
            }
            // The token named; else the open market's quote token.
            let token = if draft.token > 0 {
                draft.token.to_string()
            } else {
                m.map_or(String::new(), |m| m.quote.id.to_string())
            };
            let symbol = context
                .token
                .map(|t| t.symbol.as_str())
                .or(if draft.token == 0 {
                    m.map(|m| m.quote.symbol.as_str())
                } else {
                    None
                })
                .unwrap_or("");
            form.fields = vec![
                field("token", "Token number", "", token, "a token's number"),
                field("amount", "Amount", symbol, String::new(), "0.00"),
            ];
            form.note = if deposit {
                "Move tokens from your wallet into your trading balance: what the exchange holds for you. Taking them back is your own transfer: it does not wait on the exchange."
            } else {
                "Take tokens of your trading balance back to your wallet. Funds committed to open orders or collateral are released by cancelling the order or repaying the loan."
            }
            .to_string();
        }
        _ => form.problem = "no such ticket".to_string(),
    }
    if m.is_none()
        && !matches!(
            draft.kind.as_str(),
            "create_market" | "deposit" | "withdraw"
        )
        && form.problem.is_empty()
    {
        form.problem = "Open a market first.".to_string();
    }
    if !signed_in {
        form.problem = "Sign in to trade: a ticket is sent as your account.".to_string();
    } else if let Some((token, rejected)) = held_back(context, &form.kind) {
        // THE EXCHANGE'S VIEWS TRADE A TOKEN ONLY FOR A USER WHO ACCEPTED
        // ITS TERMS. In place of the fields: why, and the one thing to do,
        // on the issuer's site. (The service enforces nothing of it.)
        let (problem, link_text) = crate::logic::accept_to_trade(token, rejected);
        form.problem = problem;
        form.link = token.terms_url.clone();
        form.link_text = link_text;
    } else if let Some((token, crate::grant::Seen::CannotSee)) =
        context.gate.filter(|_| asks_acceptance(&form.kind))
    {
        // Without the grant nothing is held back: the ticket says what
        // the exchange cannot see, where the terms are, and how to let it.
        form.notice = format!(
            "The exchange cannot see whether you accepted {}'s terms.",
            token.symbol
        );
        form.link = token.terms_url.clone();
        form.link_text = format!("{}'s terms", token.symbol);
        form.ask = "Let the exchange read your balances".to_string();
    }
    if !matches!(
        draft.kind.as_str(),
        "create_market" | "deposit" | "withdraw"
    ) {
        if let Some(m) = m.filter(|_| !form.title.is_empty()) {
            form.title = format!("{} · {}", form.title, m.pair);
        }
    }
    form
}

/// A ticket's estimate: its plan's lines, or its problem.
pub fn estimate(draft: &Draft, context: &Context) -> Estimate {
    let available = match (
        context.available,
        spends(draft, context.market).or(if draft.kind == "withdraw" {
            context.token
        } else {
            None
        }),
    ) {
        (Some(held), Some(token)) => with(held, token),
        _ => String::new(),
    };
    match plan(draft, context) {
        Ok(plan) => Estimate {
            lines: plan.lines,
            problem: String::new(),
            available,
            amount: plan.amount,
            action: plan.action,
        },
        Err(mut problem) => {
            // What the wallet holds besides, where an order asks for more
            // than the trading balance has and the user lets it be read.
            if let (Some(has), Some(token), Some(held)) = (
                context.wallet.filter(|has| *has > 0),
                spends(draft, context.market),
                context.available,
            ) {
                if amount_of(&draft.amount, token.precision, "Amount", None)
                    .is_ok_and(|asked| asked > held)
                {
                    problem.push_str(&format!(
                        " Your wallet has {} more: deposit it to trade it.",
                        with(has, token)
                    ));
                }
            }
            Estimate {
                lines: Vec::new(),
                problem,
                available,
                amount: String::new(),
                action: action(draft, context.market),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::finish;

    fn btc_usd() -> Market {
        finish(Market {
            id: 7,
            base: Token {
                id: 2,
                symbol: "BTC".to_string(),
                precision: 8,
                ..Default::default()
            },
            quote: Token {
                id: 3,
                symbol: "USD".to_string(),
                precision: 4,
                ..Default::default()
            },
            base_lot: 10_000, // 0.0001 BTC
            quote_tick: 1,    // 1 USD a BTC
            x: 200_000_000,   // 2 BTC
            y: 1_300_000_000, // 130,000 USD
            k: (200_000_000u128 * 1_300_000_000).to_string(),
            lp_supply: 1_000_000,
            margin_enabled: true,
            lending_quote: 1000,
            vault_quote: 1500,
            debt_quote: 500,
            maturity: 1_795_000_000,
            ..Market::default()
        })
    }

    fn draft(kind: &str, side: bool, price: &str, amount: &str) -> Draft {
        Draft {
            kind: kind.to_string(),
            market: 7,
            side,
            price: price.to_string(),
            amount: amount.to_string(),
            ..Draft::default()
        }
    }

    fn sent(plan: &Plan) -> (&'static str, Vec<u8>) {
        match &plan.send {
            Send::Action(name, args) => (name, args.clone()),
            other => panic!("{other:?}"),
        }
    }

    fn text(lines: &[Line], label: &str) -> String {
        lines
            .iter()
            .find(|l| l.label == label)
            .map(|l| l.text.clone())
            .unwrap_or_else(|| panic!("no {label} in {lines:?}"))
    }

    #[test]
    fn an_amount_is_read_as_people_write_it() {
        assert_eq!(atoms("1.5", 4, "Amount", false), Ok(15_000));
        assert_eq!(atoms("12,345.6789", 4, "Amount", false), Ok(123_456_789));
        assert_eq!(atoms("0", 4, "Amount", true), Ok(0));
        assert!(atoms("0", 4, "Amount", false).is_err());
        assert_eq!(
            atoms("1.00001", 4, "Amount", false),
            Err("Amount supports at most 4 decimal places.".to_string())
        );
        for bad in ["", "-1", "1e3", "abc", "99999999999999999999999"] {
            assert!(atoms(bad, 4, "Amount", false).is_err(), "{bad}");
        }
        assert_eq!(plain(123_450_000, 4), "12345");
        let m = btc_usd();
        assert_eq!(price_ticks("64,990", &m), Ok(64_990));
        assert!(price_ticks("64990.5", &m)
            .unwrap_err()
            .contains("price step (1 USD)"));
        // A percentage is read by the same rule.
        assert_eq!(amount_of(".5%", 4, "Amount", Some(10_000)), Ok(50));
        assert_eq!(amount_of(" 50. % ", 4, "Amount", Some(10_000)), Ok(5_000));
    }

    /// tests/amount-cases.json: the cases the page's unit tests hold the
    /// page to as well (ui/test/amounts.test.mjs).
    #[test]
    fn typed_amounts_are_read_or_refused_as_the_shared_table_says() {
        let table: serde_json::Value =
            serde_json::from_str(include_str!("../tests/amount-cases.json")).unwrap();
        let cases = table["cases"].as_array().unwrap();
        assert!(cases.len() >= 30);
        for case in cases {
            let text = case["text"].as_str().unwrap();
            let precision = case["precision"].as_u64().unwrap() as u8;
            let got = atoms(
                text,
                precision,
                "Amount",
                case["zero"].as_bool().unwrap_or(false),
            );
            let wanted = match (case["units"].as_str(), case["refused"].as_str()) {
                (Some(units), None) => Ok(units.parse::<u128>().unwrap()),
                (None, Some(words)) => Err(words.to_string()),
                _ => panic!("a case is read or refused: {case}"),
            };
            assert_eq!(got, wanted, "{text:?} at {precision} places");
            if let (Ok(units), Some(plain_text)) = (&got, case["plain"].as_str()) {
                assert_eq!(plain(*units, precision), plain_text, "{text:?}");
            }
        }
        // In an order: a size and a price written without their zeros send
        // what the same figures with them send (a market whose price step
        // is 0.5 USD).
        let mut m = btc_usd();
        m.quote_tick = 5_000;
        m.base_lot = 100_000_000;
        let m = finish(m);
        let context = Context {
            market: Some(&m),
            available: Some(500_000_000),
            ..Context::default()
        };
        let short = plan(&draft("limit", false, ".5", "1."), &context).unwrap();
        let long = plan(&draft("limit", false, "0.5", "1"), &context).unwrap();
        assert_eq!(
            sent(&short),
            ("limit", psio::to_pssz(&(7u64, false, 1u64, 100_000_000u64)))
        );
        assert_eq!(sent(&short), sent(&long));
        assert_eq!((short.amount.as_str(), long.amount.as_str()), ("1", "1"));
    }

    #[test]
    fn a_market_order_says_what_the_relay_pays_and_sends_its_minimum() {
        let m = btc_usd();
        let context = Context {
            market: Some(&m),
            available: Some(500_000_000),
            ..Context::default()
        };
        // Selling 0.001 BTC: the relay pays 64.9996 USD (rounded down).
        let mut d = draft("market", false, "", "0.001");
        d.second = "1.00".to_string();
        let plan = plan(&d, &context).unwrap();
        let expected = relay_output(&m, true, 100_000);
        assert_eq!(expected, 649_675);
        assert_eq!(text(&plan.lines, "Estimated receive"), "64.9675 USD");
        assert_eq!(text(&plan.lines, "Minimum receive"), "64.3178 USD");
        assert_eq!(
            sent(&plan),
            (
                "trade",
                psio::to_pssz(&(7u64, true, 100_000u64, 643_178u64, TRADE_EVENTS))
            )
        );
        // Buying: the amount is the quote to spend. Half of what is available.
        let plan = super::plan(&draft("market", true, "", "50%"), &context).unwrap();
        assert_eq!(plan.amount, "25000");
        assert_eq!(sent(&plan).0, "trade");
        assert_eq!(text(&plan.lines, "You spend"), "25,000 USD");
        // Refusals, in words.
        d.second = "51".to_string();
        assert_eq!(
            super::plan(&d, &context).unwrap_err(),
            "Slippage must be 50% or less."
        );
        assert_eq!(
            super::plan(&draft("market", true, "", "0.0001"), &context).unwrap_err(),
            "Order is too small for a nonzero minimum output."
        );
        assert_eq!(
            super::plan(
                &draft("market", false, "", "50%"),
                &Context {
                    market: Some(&m),
                    ..Context::default()
                }
            )
            .unwrap_err(),
            "What is available is not known: write the amount."
        );
        assert_eq!(
            super::plan(&draft("market", false, "", "1"), &Context::default()).unwrap_err(),
            "Open a market first."
        );
        let e = estimate(&draft("market", false, "", "x"), &context);
        assert_eq!(
            (e.problem.as_str(), e.available.as_str(), e.action.as_str()),
            (
                "Amount must be a positive decimal number.",
                "5 BTC",
                "Sell BTC"
            )
        );
    }

    #[test]
    fn a_limit_order_is_whole_lots_at_a_whole_step() {
        let m = btc_usd();
        let context = Context {
            market: Some(&m),
            available: Some(1_000_000),
            ..Context::default()
        };
        // A bid commits quote: 0.0005 BTC at 64,000 is 32 USD.
        let plan = plan(&draft("limit", true, "64000", "0.0005"), &context).unwrap();
        assert_eq!(
            sent(&plan),
            ("limit", psio::to_pssz(&(7u64, true, 64_000u64, 320_000u64)))
        );
        assert_eq!(text(&plan.lines, "Order value"), "32 USD");
        // An ask commits base; a price from a book's row comes in ticks.
        let mut d = draft("limit", false, "", "0.0007");
        d.ticks = 66_000;
        assert_eq!(
            sent(&super::plan(&d, &context).unwrap()),
            ("limit", psio::to_pssz(&(7u64, false, 66_000u64, 70_000u64)))
        );
        // All of 100 USD available at 64,000: 15 lots (96 USD).
        let plan = super::plan(&draft("limit", true, "64000", "100%"), &context).unwrap();
        assert_eq!(
            (plan.amount.as_str(), text(&plan.lines, "Order value")),
            ("0.0015", "96 USD".to_string())
        );
        assert!(
            super::plan(&draft("limit", true, "64000", "0.00015"), &context)
                .unwrap_err()
                .contains("smallest size (0.0001 BTC)")
        );
    }

    #[test]
    fn a_stop_is_refused_where_its_trigger_is_already_reached() {
        let m = btc_usd();
        let context = Context {
            market: Some(&m),
            ..Context::default()
        };
        // The relay is at 65,000: a sell stop triggers below, a buy stop above.
        let plan = plan(&draft("stop", false, "60000", "0.0003"), &context).unwrap();
        assert_eq!(
            sent(&plan),
            ("stop", psio::to_pssz(&(7u64, true, 60_000u64, 30_000u64)))
        );
        assert_eq!(text(&plan.lines, "Trigger"), "At or below 60,000 USD");
        assert_eq!(
            super::plan(&draft("stop", false, "66000", "0.0003"), &context).unwrap_err(),
            "A sell stop must trigger further below the current market price."
        );
        assert_eq!(
            super::plan(&draft("stop", true, "64000", "10"), &context).unwrap_err(),
            "A buy stop must trigger further above the current market price."
        );
        // A buy stop reserves quote: at least one lot's worth at the trigger.
        assert_eq!(
            super::plan(&draft("stop", true, "70000", "6"), &context).unwrap_err(),
            "Minimum amount at this stop price: 7 USD."
        );
        assert!(super::plan(&draft("stop", true, "70000", "7"), &context).is_ok());
        // Joining an armed stop of one's own takes any amount.
        assert!(super::plan(
            &draft("stop", true, "70000", "6"),
            &Context {
                joins_a_stop: true,
                ..Context {
                    market: Some(&m),
                    ..Context::default()
                }
            }
        )
        .is_ok());
    }

    #[test]
    fn margin_lending_and_liquidity_in_the_services_units() {
        let m = btc_usd();
        let context = Context {
            market: Some(&m),
            ..Context::default()
        };
        // Long at 50,000: a unit pledges two lots and owes one lot's price.
        let plan = plan(&draft("borrow", true, "50000", "0.0006"), &context).unwrap();
        assert_eq!(
            sent(&plan),
            ("borrow", psio::to_pssz(&(7u64, true, 50_000u64, 3u64)))
        );
        assert_eq!(
            (
                text(&plan.lines, "Amount owed"),
                text(&plan.lines, "You receive")
            ),
            ("15 USD".to_string(), "14.85 USD".to_string())
        );
        assert_eq!(text(&plan.lines, "Credit maturity"), "2026-11-18");
        assert_eq!(
            super::plan(&draft("borrow", true, "50000", "0.0005"), &context).unwrap_err(),
            "Collateral must be a multiple of 0.0002 BTC."
        );
        // Repaying all of it: the row's units.
        let mut d = draft("repay", true, "", "");
        (d.ticks, d.owned) = (50_000, 3);
        let plan = super::plan(&d, &context).unwrap();
        assert_eq!(
            sent(&plan),
            ("repay", psio::to_pssz(&(7u64, true, 50_000u64, 3u64)))
        );
        assert_eq!(
            (
                text(&plan.lines, "You repay"),
                text(&plan.lines, "Collateral released")
            ),
            ("15 USD".to_string(), "0.0006 BTC".to_string())
        );
        d.amount = "10".to_string();
        assert_eq!(
            sent(&super::plan(&d, &context).unwrap()).1,
            psio::to_pssz(&(7u64, true, 50_000u64, 2u64))
        );
        d.amount = "20".to_string();
        assert_eq!(
            super::plan(&d, &context).unwrap_err(),
            "Repayment is more than is owed."
        );
        // Lending and taking back: 10 of 1000 shares of a vault worth 2000.
        assert_eq!(
            sent(&super::plan(&draft("lend", false, "", "100"), &context).unwrap()),
            ("lend", psio::to_pssz(&(7u64, false, 1_000_000u64)))
        );
        let mut d = draft("unlend", false, "", "");
        d.owned = 10;
        let plan = super::plan(&d, &context).unwrap();
        assert_eq!(
            (sent(&plan), text(&plan.lines, "You receive")),
            (
                ("unlend", psio::to_pssz(&(7u64, false, 10u64))),
                "0.002 USD".to_string()
            )
        );
        d.amount = "0.001".to_string();
        assert_eq!(
            sent(&super::plan(&d, &context).unwrap()).1,
            psio::to_pssz(&(7u64, false, 5u64))
        );
        // Liquidity: 0.002 BTC of 2 is a thousandth of the relay.
        let plan = super::plan(&draft("add_liquidity", false, "", "0.002"), &context).unwrap();
        assert_eq!(sent(&plan), ("addliq", psio::to_pssz(&(7u64, 1000u64))));
        assert_eq!(
            (
                text(&plan.lines, "Required base"),
                text(&plan.lines, "Required quote")
            ),
            ("0.002 BTC".to_string(), "130 USD".to_string())
        );
        let mut d = draft("remove_liquidity", false, "", "50");
        d.owned = 1000;
        assert_eq!(
            sent(&super::plan(&d, &context).unwrap()),
            ("remliq", psio::to_pssz(&(7u64, 500u64)))
        );
        // A spot-only market takes no credit, in words.
        let spot = Market {
            margin_enabled: false,
            ..btc_usd()
        };
        assert!(super::plan(
            &draft("lend", false, "", "100"),
            &Context {
                market: Some(&spot),
                ..Context::default()
            }
        )
        .unwrap_err()
        .starts_with("This market takes no credit"));
    }

    #[test]
    fn a_new_market_and_funds() {
        let (btc, usd) = (btc_usd().base, btc_usd().quote);
        let context = Context {
            token: Some(&btc),
            other: Some(&usd),
            ..Context::default()
        };
        let mut d = draft("create_market", false, "1", "0.01");
        (d.second, d.lot) = ("650".to_string(), "0.0001".to_string());
        let plan = plan(&d, &context).unwrap();
        // A lot of 0.0001 BTC and a step of 1 USD a BTC: one tick is 0.0001 USD a lot.
        assert_eq!(
            sent(&plan),
            (
                "create",
                psio::to_pssz(&(2u32, 3u32, 1_000_000u64, 6_500_000u64, 10_000u64, 1u64))
            )
        );
        assert_eq!(text(&plan.lines, "Opening price"), "65,000 USD");
        d.price = "0.5".to_string();
        assert_eq!(
            super::plan(&d, &context).unwrap_err(),
            "The price step is too small for this smallest order."
        );
        assert_eq!(
            super::plan(
                &d,
                &Context {
                    token: Some(&btc),
                    other: Some(&btc),
                    ..Context::default()
                }
            )
            .unwrap_err(),
            "Choose two different tokens."
        );
        // Funds: the wallet's transfer, in the token's units.
        let context = Context {
            token: Some(&btc),
            available: Some(10_000),
            ..Context::default()
        };
        let plan = super::plan(&draft("deposit", false, "", "0.00012345"), &context).unwrap();
        assert_eq!(
            plan.send,
            Send::Deposit {
                token: 2,
                units: 12_345
            }
        );
        assert_eq!(
            super::plan(&draft("withdraw", false, "", "25%"), &context)
                .unwrap()
                .send,
            Send::Withdraw {
                token: 2,
                units: 2_500
            }
        );
        assert!(
            super::plan(&draft("deposit", false, "", "25%"), &context).is_err(),
            "the wallet's balance is not the exchange's to know"
        );
        // No token chosen yet is said as that, never as "token 0"; a number that is no token says so.
        let none = Context::default();
        assert_eq!(
            super::plan(&draft("deposit", false, "", "1"), &none).unwrap_err(),
            "Choose the token to deposit."
        );
        assert_eq!(
            super::plan(&draft("withdraw", false, "", "1"), &none).unwrap_err(),
            "Choose the token to withdraw."
        );
        let mut gone = draft("deposit", false, "", "1");
        gone.token = 9999;
        assert_eq!(
            super::plan(&gone, &none).unwrap_err(),
            "There is no token with the number 9999."
        );
        assert_eq!(
            estimate(&draft("withdraw", false, "", "1"), &context).available,
            "0.0001 BTC"
        );
    }
}
