//! The resource service's client plugin: `vserver`'s `/client-plugin.wasm`.
//!
//! The network bills every transaction to the account that sends it, from
//! that account's FUEL: tokens the resource service holds for it
//! (`vserver.<account>`, type 2 at the token service). This plugin says how
//! much fuel the user has, and keeps it up: before a transaction is signed
//! the client's broker asks it `top_up(tx)`, and if billing is on, the user
//! has auto-fill (their own setting on the chain: a threshold that is not
//! 0) and the fuel is below that part of its capacity, it adds a refill to
//! the transaction: a transfer from the user's balance into their fuel,
//! which is the WALLET's action and is added by the wallet's plugin
//! (`tokens2.refuel`: at most what is missing, no more than the user has),
//! and this service's own `refresh_res`, which raises the CPU limit of the
//! very transaction the refill travels in to what the fuel then affords.
//!
//! The rules are the legacy plugin's (`../plugin`: `auto_fill_gas_tank`,
//! `refill_to_capacity`), which the browser's `transact` plugin calls the
//! same way. Nothing here fails the transaction it travels with: whatever
//! cannot be read or afforded adds nothing.

use psibase_client_plugin::{self as pcp, envelope, host, interface, Error, Remote, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

pub const SERVICE: &str = "vserver";

/// The memo of the transfer an automatic refill (`top_up`) adds. THIS TEXT
/// IS PINNED where the browser host checks a refill before it is signed:
/// `FUEL_MEMO` in packages/user/Supervisor/ui/src/host/consent.ts, which
/// points back here, and whose test (consent.test.ts) reads this line. A
/// refill with any other memo is refused there: the two change together.
pub const REFILL_MEMO: &str = "Refilling resource buffer";

/// The user's fuel. Amounts are in the billing token's smallest unit, as
/// digits, and as the service writes them (`*_text`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Fuel {
    /// Whether the network bills at all. Where it does not, the rest is 0.
    pub enabled: bool,
    /// The token fuel is bought with.
    pub token: u32,
    pub balance: String,
    pub balance_text: String,
    /// How much a full refill brings it to.
    pub capacity: String,
    pub capacity_text: String,
    /// Refilled when below this many percent of the capacity; 0: the user
    /// turned auto-fill off, and nothing is refilled for them.
    pub threshold_percent: u32,
}

interface! {
    pub trait Api = "vserver" {
        fn login(user: String, service: String, chain: String);
        /// The signed-in user's fuel, read from the node now.
        fn fuel() -> Fuel;
        /// The landing page's card: the user's fuel in a line.
        fn card() -> pcp::card::Card;
        /// Fills the user's fuel to its capacity now, from their balance
        /// of the billing token (as much as they have): one transaction of
        /// the wallet's transfer and this service's `refresh_res`. For
        /// this app's own view. Answers the transaction's id; empty:
        /// nothing was missing, or nothing to buy it with.
        fn fill() -> String;
        /// Sets what the client keeps the fuel at: refilled when below
        /// `threshold_percent` of `capacity` (0: never refilled for the
        /// user), `capacity` in the billing token, as a decimal. The
        /// service's `conf_buffer`. For this app's own view.
        fn set_auto_fill(threshold_percent: u32, capacity: String) -> String;
        /// From the client's broker, before a transaction of the user's is
        /// signed: adds a refill to the transaction `tx` if one is due.
        /// Answers what it added in words; empty: nothing.
        fn top_up(tx: u64) -> String;
    }
}

/// An amount in the smallest unit as the service writes it.
fn written(units: u64, decimals: usize) -> String {
    if decimals == 0 {
        return units.to_string();
    }
    let digits = format!("{units:0>width$}", width = decimals + 1);
    let (whole, fraction) = digits.split_at(digits.len() - decimals);
    format!("{whole}.{fraction}")
}

/// The plugin's own write was applied: what it holds changes from what it
/// wrote, as of the block the transaction was applied in. Nothing is read
/// again to learn of it, and an answer of an earlier block no longer
/// replaces it.
fn wrote(applied: &host::Applied, change: impl FnOnce((u64, u64, u64)) -> (u64, u64, u64)) {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        if let Some((held, _)) = h.resources {
            h.resources = Some((change(held), pcp::now_ms()));
        }
        if applied.block.is_some() {
            h.stamp = applied.block.clone();
            h.provisional_until = pcp::now_ms() + pcp::stamp::PROVISIONAL_MS;
        }
    });
}

fn percent(balance: u64, capacity: u64) -> u64 {
    if capacity == 0 {
        return 0;
    }
    (balance as u128 * 100 / capacity as u128).min(999) as u64
}

/// A command is this app's own view's to give.
fn own_view() -> Result<()> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the Resources app's own view"));
    }
    if host::user().is_empty() {
        return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(())
}

/// What was read, and when: a transaction does not cost two queries.
#[derive(Clone, Default)]
struct Held {
    /// Billing: (enabled, token), read at (ms).
    billing: Option<((bool, Option<u32>), u64)>,
    /// (balance, capacity, threshold percent), read at (ms).
    resources: Option<((u64, u64, u64), u64)>,
    /// The block what is held of the resources is as of.
    stamp: Option<pcp::stamp::Stamp>,
    /// Not 0: what is held was changed by the user's own transaction,
    /// said to be "in block N" (a block still being made): it stands on
    /// that word until this time (ms), unless a read at that block or
    /// later is seen first. See `stamp::judge`.
    provisional_until: u64,
}

thread_local! {
    static HELD: RefCell<Held> = RefCell::new(Held::default());
}

/// The network's billing is set up once: asked again after five minutes.
const BILLING_FRESH_MS: u64 = 300_000;
/// A transaction uses little fuel next to the threshold's margin: what
/// was read is good for this long, and is forgotten after a refill.
const RESOURCES_FRESH_MS: u64 = 10_000;

fn data(answer: &str) -> Result<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_str(answer).map_err(|e| Error::new(format!("the resource service's answer: {e}")))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(Error::new(format!("the resource service: {}", error["message"].as_str().unwrap_or("refused the query"))));
    }
    Ok(value["data"].clone())
}

/// An amount as the service writes it ("12.3456", or a record holding
/// that) in the token's smallest unit: its digits.
fn units(value: &serde_json::Value) -> Result<(u64, String)> {
    let text = match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        other => return Err(Error::new(format!("not an amount: {other}"))),
    };
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || text.chars().any(|c| !(c.is_ascii_digit() || c == '.')) {
        return Err(Error::new(format!("not an amount: {text}")));
    }
    Ok((digits.parse().map_err(|_| Error::new(format!("not an amount: {text}")))?, text))
}

async fn billing() -> Result<(bool, Option<u32>)> {
    let now = pcp::now_ms();
    if let Some((held, at)) = HELD.with(|h| h.borrow().billing) {
        if now.saturating_sub(at) < BILLING_FRESH_MS {
            return Ok(held);
        }
    }
    let data = data(&host::query("query { getBillingConfig { enabled token } }").await?)?;
    let config = &data["getBillingConfig"];
    let read = (config["enabled"].as_bool().unwrap_or(false), config["token"].as_u64().map(|t| t as u32));
    HELD.with(|h| h.borrow_mut().billing = Some((read, now)));
    Ok(read)
}

/// The user's fuel, capacity and threshold, with the amounts' texts.
async fn resources(user: &str, fresh: bool) -> Result<((u64, u64, u64), (String, String))> {
    let now = pcp::now_ms();
    if !fresh {
        if let Some((held, at)) = HELD.with(|h| h.borrow().resources) {
            if now.saturating_sub(at) < RESOURCES_FRESH_MS && !HELD.with(|h| pcp::stamp::overdue(h.borrow().provisional_until, now)) {
                return Ok((held, (String::new(), String::new())));
            }
        }
    }
    // (The account's name is the host's word: letters, digits and dashes.)
    let query = format!(r#"query {{ userResources(account: "{user}") {{ balance bufferCapacity autoFillThresholdPercent }} }}"#);
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let answer = match host::read(query.clone()).await {
        Ok(answer) => answer,
        Err(_) => pcp::stamp::Stamped { body: host::query(query).await?.into_bytes(), block: None },
    };
    let text = String::from_utf8(answer.body).map_err(|_| Error::new("the resource service's answer is not text"))?;
    let data = data(&text)?;
    let row = &data["userResources"];
    let ((balance, balance_text), (capacity, capacity_text)) = (units(&row["balance"])?, units(&row["bufferCapacity"])?);
    let read = (balance, capacity, row["autoFillThresholdPercent"].as_u64().unwrap_or(0));
    // An answer of an earlier block than what is held (the user's own
    // fill or setting, applied since) is dropped: what is held stands.
    let kept = HELD.with(|h| {
        let mut h = h.borrow_mut();
        // (Fuel is used by every transaction, so an answer is never
        // compared with what was written: one of the write's block or
        // later replaces what is held, one below it is dropped, and past
        // the provisional time the answer stands.)
        let verdict = pcp::stamp::judge(h.stamp.as_ref(), h.provisional_until, answer.block.as_ref(), false, now);
        match (verdict, h.resources) {
            (pcp::stamp::Verdict::Keep, Some((held, _))) => {
                h.resources = Some((held, now));
                Some(held)
            }
            _ => {
                h.resources = Some((read, now));
                h.stamp = answer.block.clone();
                h.provisional_until = 0;
                None
            }
        }
    });
    if let Some(held) = kept {
        let decimals = capacity_text.split_once('.').map_or(0, |(_, fraction)| fraction.len());
        return Ok((held, (written(held.0, decimals), written(held.1, decimals))));
    }
    Ok((read, (balance_text, capacity_text)))
}

/// How much to refill: nothing unless auto-fill is on and the fuel is
/// below the threshold; then up to the capacity. (The legacy plugin's
/// `refill_to_capacity`, not forced.)
pub fn refill(balance: u64, capacity: u64, threshold_percent: u64) -> u64 {
    if threshold_percent == 0 || (balance as u128) >= (capacity as u128) * (threshold_percent as u128) / 100 {
        return 0;
    }
    capacity.saturating_sub(balance)
}

struct Vserver;

impl ApiHandler for Vserver {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn fuel(&self) -> Result<Fuel> {
        // The user's own: for this app's view (and the landing page).
        if !pcp::card::for_this_caller() {
            return Err(Error::new("an account's fuel is its own to see"));
        }
        let user = host::user();
        if user.is_empty() {
            return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
        }
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else { return Ok(Fuel::default()) };
        let ((balance, capacity, threshold), (balance_text, capacity_text)) = resources(&user, true).await?;
        Ok(Fuel {
            enabled,
            token,
            balance: balance.to_string(),
            balance_text,
            capacity: capacity.to_string(),
            capacity_text,
            threshold_percent: threshold as u32,
        })
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        let mut card = pcp::card::Card { title: "Resources".to_string(), ..Default::default() };
        if host::user().is_empty() {
            card.lines.push("Sign in to see your fuel".to_string());
            return Ok(card);
        }
        let fuel = self.fuel().await?;
        if !fuel.enabled {
            card.lines.push("This network does not bill".to_string());
            return Ok(card);
        }
        let (balance, capacity): (u64, u64) = (fuel.balance.parse().unwrap_or(0), fuel.capacity.parse().unwrap_or(0));
        card.lines.push(format!("Fuel {} of {} ({}%)", fuel.balance_text, fuel.capacity_text, percent(balance, capacity)));
        match fuel.threshold_percent {
            0 => {
                card.lines.push("not refilled for you".to_string());
                if percent(balance, capacity) < 10 {
                    card.notice = "fuel is low".to_string();
                }
            }
            threshold => card.lines.push(format!("refilled when below {threshold}%")),
        }
        Ok(card)
    }

    async fn fill(&self) -> Result<String> {
        own_view()?;
        let user = host::user();
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else { return Err(Error::new("this network does not bill: there is no fuel to buy")) };
        let ((balance, capacity, _), _) = resources(&user, true).await?;
        let missing = capacity.saturating_sub(balance);
        if missing == 0 {
            return Ok(String::new());
        }
        // One transaction, opened here: the wallet's plugin adds the
        // transfer (at most what is missing, no more than the user has),
        // this one its own service's action. It crosses apps, so the
        // client shows it to the user before it is signed.
        let tx = host::open_transaction().await?;
        let wallet = tokens2_client_api::api::Proxy(Remote::new(tokens2_client_api::SERVICE));
        let added = wallet.refuel(tx.handle(), token, missing.to_string(), "Filling the resource buffer".to_string()).await?;
        if added == "0" {
            return Ok(String::new());
        }
        tx.add("refresh_res", psio::to_pssz(&())).await?;
        let applied = tx.submit().await?;
        let added: u64 = added.parse().unwrap_or(0);
        wrote(&applied, |(balance, capacity, threshold)| (balance.saturating_add(added), capacity, threshold));
        Ok(applied.id)
    }

    async fn set_auto_fill(&self, threshold_percent: u32, capacity: String) -> Result<String> {
        own_view()?;
        if threshold_percent > 100 {
            return Err(Error::new("a threshold is 0 (never) to 100 percent"));
        }
        // The amount with the billing token's decimals, which are those
        // the service writes the present capacity with.
        let ((_, _, _), (_, written)) = resources(&host::user(), true).await?;
        let decimals = written.split_once('.').map_or(0, |(_, fraction)| fraction.len());
        let text = capacity.trim();
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        if whole.is_empty() || fraction.len() > decimals || !whole.chars().chain(fraction.chars()).all(|c| c.is_ascii_digit()) {
            return Err(Error::new(format!("a capacity is an amount of the billing token with at most {decimals} decimals")));
        }
        let capacity: u64 = format!("{whole}{fraction:0<decimals$}").parse().map_err(|_| Error::new("that capacity is too large"))?;
        if capacity == 0 {
            return Err(Error::new("a capacity is more than nothing"));
        }
        // The service's `conf_buffer(config: Option<BufferConfig { threshold_percent: u8, capacity: u64 }>)`.
        let mut transaction = host::transaction();
        transaction.add("conf_buffer", psio::to_pssz(&(Some((threshold_percent as u8, capacity)),)));
        let applied = transaction.submit().await?;
        wrote(&applied, |(balance, _, _)| (balance, capacity, threshold_percent as u64));
        Ok(applied.id)
    }

    async fn top_up(&self, tx: u64) -> Result<String> {
        // Only the client itself asks this, for a transaction it is about
        // to have signed: no app's plugin, no view.
        if host::sender() != envelope::HOST {
            return Err(Error::new("the client asks this before it signs a transaction"));
        }
        let user = host::user();
        if user.is_empty() {
            return Ok(String::new());
        }
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else { return Ok(String::new()) };
        let ((balance, capacity, threshold), _) = resources(&user, false).await?;
        let missing = refill(balance, capacity, threshold);
        if missing == 0 {
            return Ok(String::new());
        }
        // The transfer is the wallet's action: its plugin adds it, at most
        // what is missing and no more than the user has.
        let wallet = tokens2_client_api::api::Proxy(Remote::new(tokens2_client_api::SERVICE));
        let added = wallet.refuel(tx, token, missing.to_string(), REFILL_MEMO.to_string()).await?;
        if added == "0" {
            return Ok(String::new());
        }
        // This service's own: the CPU limit of the transaction the refill
        // travels in becomes what the fuel then affords. It has no arguments.
        host::join_transaction(tx).add("refresh_res", psio::to_pssz(&())).await?;
        // What was read is no longer what is there.
        HELD.with(|h| h.borrow_mut().resources = None);
        Ok(format!("refilled {added} units of token {token} of fuel"))
    }
}

psibase_client_plugin::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api_dispatch(&Vserver, &m.method, &m.body).await },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refill_is_due_below_the_threshold_and_never_without_auto_fill() {
        // Capacity 1000, refilled below 20 %.
        assert_eq!(refill(200, 1000, 20), 0);
        assert_eq!(refill(199, 1000, 20), 801);
        assert_eq!(refill(0, 1000, 20), 1000);
        // Auto-fill off.
        assert_eq!(refill(0, 1000, 0), 0);
        // Over capacity (it was lowered): nothing, and no underflow.
        assert_eq!(refill(5000, 1000, 100), 0);
        assert_eq!(refill(u64::MAX - 1, u64::MAX, 100), 1);
    }

    #[test]
    fn an_amount_is_written_as_the_service_writes_it() {
        assert_eq!(written(1223500, 4), "122.3500");
        assert_eq!(written(5, 4), "0.0005");
        assert_eq!(written(0, 4), "0.0000");
        assert_eq!(written(42, 0), "42");
    }

    #[test]
    fn an_amount_is_read_as_its_digits() {
        assert_eq!(units(&serde_json::json!("12.3456")).unwrap(), (123456, "12.3456".to_string()));
        assert_eq!(units(&serde_json::json!("0.0000")).unwrap().0, 0);
        assert!(units(&serde_json::json!("1e9")).is_err());
        assert!(units(&serde_json::json!(null)).is_err());
    }
}
