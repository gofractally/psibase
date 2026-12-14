//! THE BITCOIN APP'S CLIENT PLUGIN: the bridge half of the app, and the
//! way to the wallet's keys.
//!
//! The page (../site) shows two things under one name. A person's own
//! bitcoin is the page's business: it reads Bitcoin from public servers,
//! builds each payment and computes what is to be signed. The WALLET'S
//! KEYS are in the account's vault, and the page's questions about them
//! (`wallet_*`) pass through here to the host unchanged: the host has the
//! vault answer for this app's own keys, for this app's own page, and
//! what comes back is public keys and signatures. What the BRIDGE holds
//! for the account is on this chain, and everything of it goes through
//! this plugin: one read (`overview`), and three commands, each ONE
//! transaction of the bridge's own service (`btcbridge`), which the host
//! signs as the signed-in account. The plugin never sees a key.
//!
//! It holds nothing between requests and follows nothing: a view asks
//! again when it has reason to (a command was applied, or the page looked
//! at Bitcoin again). Following the bridge's events live is not built.
//!
//! Only this app's own view is answered: another app's plugin is refused.

pub use bitcoin_client_api as api;

use api::{
    events, ApiHandler, Bridge, DepositAddress, Mine, Outpoint, Overview, VaultKey, VaultSignItem,
    Withdrawal,
};
use btcbridge::Wrapper as Service;
use psibase::ServiceWrapper;
use psibase_client_plugin::{envelope, host, kind, Error, Notify, Result};
use serde::Deserialize;

struct Bitcoin;

/// The most outputs one `credited` asks about (the query service's bound).
const MAX_OUTPOINTS: usize = 32;
/// The most a request may give up in network fees: the service's bound.
const MAX_FEE_CAP: u64 = 10_000_000;

// ---------------------------------------------------------------------------
// WHO IS ASKING
// ---------------------------------------------------------------------------

fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        Ok(())
    } else {
        Err(Error::new("this is for the Bitcoin app's own view"))
    }
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

// ---------------------------------------------------------------------------
// WHAT A PERSON TYPED
// ---------------------------------------------------------------------------

/// Whole satoshis written as digits.
pub fn sats(text: &str) -> Result<u64> {
    if text.is_empty() || text.len() > 16 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::new("an amount is a whole number of satoshis"));
    }
    text.parse()
        .map_err(|_| Error::new("an amount is a whole number of satoshis"))
}

/// A Bitcoin address as text: letters and digits only, so that nothing a
/// person types can be anything else on its way. Whether it IS an address
/// of the bridge's network is the service's to say.
pub fn address(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.len() < 14 || text.len() > 90 || !text.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::new("that is not a Bitcoin address"));
    }
    Ok(text)
}

/// "0.005" from 500000: an amount as a person reads it.
pub fn btc(sats: u64) -> String {
    let whole = sats / 100_000_000;
    let frac = format!("{:08}", sats % 100_000_000);
    let frac = frac.trim_end_matches('0');
    if frac.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{frac}")
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .filter_map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
}

// ---------------------------------------------------------------------------
// READING
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawBridge {
    ready: bool,
    network: String,
    token: u32,
    paused: bool,
    reason: String,
    required: u32,
    relay_height: u32,
    relay_time: u32,
    relay_paused: bool,
    min_deposit: u64,
    min_withdrawal: u64,
    service_fee: u64,
    deposit_fee_bps: u32,
}

#[derive(Deserialize)]
struct RawAddress {
    index: u32,
    address: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawWithdrawal {
    id: u64,
    address: String,
    amount: u64,
    max_fee: u64,
    service_fee: u64,
    status: u32,
    batch: u32,
    signed: u32,
    txid: String,
}

#[derive(Deserialize)]
struct RawMine {
    held: u64,
    addresses: Vec<RawAddress>,
    withdrawals: Vec<RawWithdrawal>,
}

#[derive(Deserialize)]
struct Data {
    bridge: Option<RawBridge>,
    mine: Option<RawMine>,
    credited: Option<Vec<bool>>,
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    errors: Option<serde_json::Value>,
}

/// The data of a GraphQL answer, or the service's refusal in words.
fn data(text: &str) -> Result<Data> {
    let answer: Answer = serde_json::from_str(text)
        .map_err(|_| Error::new("the bridge's answer could not be read"))?;
    match (answer.data, answer.errors) {
        (Some(data), None) => Ok(data),
        (_, errors) => Err(Error::new(format!(
            "the bridge refused: {}",
            errors.unwrap_or_default()
        ))),
    }
}

const BRIDGE_FIELDS: &str = "bridge { ready network token paused reason required relayHeight relayTime relayPaused minDeposit minWithdrawal serviceFee depositFeeBps }";
const MINE_FIELDS: &str = "{ held addresses { index address } withdrawals { id address amount maxFee serviceFee status batch signed txid } }";

/// The query of an overview. `user` is an account name the host gave: it
/// is checked all the same, so that nothing can end the query's string.
pub fn overview_query(user: &str) -> Result<String> {
    if user.is_empty() {
        return Ok(format!("query {{ {BRIDGE_FIELDS} }}"));
    }
    if !user
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(Error::new("not an account name"));
    }
    Ok(format!(
        "query {{ {BRIDGE_FIELDS} mine(owner: \"{user}\") {MINE_FIELDS} }}"
    ))
}

/// An overview from the query service's answer.
pub fn overview_from(text: &str, user: &str) -> Result<Overview> {
    let data = data(text)?;
    let raw = data
        .bridge
        .ok_or_else(|| Error::new("the bridge's answer could not be read"))?;
    let mine = data.mine.map_or_else(Mine::default, |m| Mine {
        held: m.held.to_string(),
        addresses: m
            .addresses
            .into_iter()
            .map(|a| DepositAddress {
                index: a.index,
                address: a.address,
            })
            .collect(),
        withdrawals: m
            .withdrawals
            .into_iter()
            .map(|w| Withdrawal {
                id: w.id.to_string(),
                address: w.address,
                amount: w.amount.to_string(),
                max_fee: w.max_fee.to_string(),
                service_fee: w.service_fee.to_string(),
                status: w.status,
                batch: w.batch,
                signed: w.signed,
                txid: unhex(&w.txid),
                // The service's own rule (`cancel`): in no batch yet.
                can_cancel: matches!(
                    w.status,
                    api::status::QUEUED | api::status::WAITING_A | api::status::WAITING_B
                ),
            })
            .collect(),
    });
    Ok(Overview {
        user: user.to_string(),
        bridge: Bridge {
            ready: raw.ready,
            network: raw.network,
            token: raw.token,
            paused: raw.paused,
            reason: raw.reason,
            required: raw.required,
            relay_height: raw.relay_height,
            relay_time: raw.relay_time,
            relay_paused: raw.relay_paused,
            min_deposit: raw.min_deposit.to_string(),
            min_withdrawal: raw.min_withdrawal.to_string(),
            service_fee: raw.service_fee.to_string(),
            deposit_fee_bps: raw.deposit_fee_bps,
        },
        mine,
    })
}

/// The query of `credited`.
pub fn credited_query(outpoints: &[Outpoint]) -> Result<String> {
    if outpoints.len() > MAX_OUTPOINTS {
        return Err(Error::new("at most 32 outputs at a time"));
    }
    let mut list = Vec::new();
    for outpoint in outpoints {
        if outpoint.txid.len() != 32 {
            return Err(Error::new("a transaction's id is 32 bytes"));
        }
        list.push(format!("\"{}:{}\"", hex(&outpoint.txid), outpoint.vout));
    }
    Ok(format!(
        "query {{ credited(outpoints: [{}]) }}",
        list.join(", ")
    ))
}

async fn read_overview() -> Result<Overview> {
    let user = host::user();
    let text = host::query(overview_query(&user)?).await?;
    overview_from(&text, &user)
}

// ---------------------------------------------------------------------------
// THE COMMANDS
// ---------------------------------------------------------------------------

/// One transaction of one action of the bridge's service, then the views
/// are told.
async fn send(action: psibase::Action) -> Result<()> {
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    transaction.submit().await?;
    events::api::Proxy(Notify::views()).changed();
    Ok(())
}

/// A withdrawal as asked, checked as far as this side can: the action,
/// and the sentence that says what was done.
pub fn withdrawing(to: &str, amount: &str, max_fee: &str) -> Result<(psibase::Action, String)> {
    let to = address(to)?;
    let amount = sats(amount)?;
    let max_fee = sats(max_fee)?;
    if amount == 0 {
        return Err(Error::new("Enter an amount."));
    }
    if max_fee == 0 || max_fee > MAX_FEE_CAP {
        return Err(Error::new(
            "The most you will pay in network fees is between 1 and 10,000,000 satoshis.",
        ));
    }
    Ok((
        Service::pack().withdraw(to.to_string(), amount, max_fee),
        format!(
            "Asked the bridge to pay {} bitcoin to {to}, with at most {} in network fees",
            btc(amount),
            btc(max_fee)
        ),
    ))
}

impl ApiHandler for Bitcoin {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn overview(&self) -> Result<Overview> {
        own_view_only()?;
        read_overview().await
    }

    async fn credited(&self, outpoints: Vec<Outpoint>) -> Result<Vec<bool>> {
        own_view_only()?;
        if outpoints.is_empty() {
            return Ok(Vec::new());
        }
        let text = host::query(credited_query(&outpoints)?).await?;
        let credited = data(&text)?
            .credited
            .ok_or_else(|| Error::new("the bridge's answer could not be read"))?;
        if credited.len() != outpoints.len() {
            return Err(Error::new("the bridge's answer could not be read"));
        }
        Ok(credited)
    }

    async fn deposit_address(&self) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let have = read_overview().await?;
        if !have.bridge.ready {
            return Err(Error::new("The bridge is not set up on this network."));
        }
        if let Some(newest) = have.mine.addresses.first() {
            return Ok(newest.address.clone());
        }
        send(Service::pack().newAddress()).await?;
        // (No read of this session is answered at a block before the one
        // its transaction was applied in.)
        read_overview()
            .await?
            .mine
            .addresses
            .first()
            .map(|a| a.address.clone())
            .ok_or_else(|| Error::new("The address was made; read the page again to see it."))
    }

    async fn withdraw(&self, address: String, amount: String, max_fee: String) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let (action, did) = withdrawing(&address, &amount, &max_fee)?;
        send(action).await?;
        Ok(did)
    }

    async fn cancel(&self, request: String) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let id = sats(&request).map_err(|_| Error::new("not a withdrawal's number"))?;
        send(Service::pack().cancel(id)).await?;
        Ok(format!("Cancelled withdrawal {id}"))
    }

    // The wallet's keys: this app's own view asks, the host answers. (The
    // host itself refuses these outside a call this app's own page began.)

    async fn wallet_status(&self) -> Result<u8> {
        own_view_only()?;
        host::vault_status().await
    }

    async fn wallet_xpub(&self, key: VaultKey) -> Result<Vec<u8>> {
        own_view_only()?;
        host::vault_xpub(key).await
    }

    async fn wallet_sign(&self, items: Vec<VaultSignItem>) -> Result<Vec<Vec<u8>>> {
        own_view_only()?;
        host::vault_sign(items).await
    }

    async fn wallet_names(&self) -> Result<Vec<String>> {
        own_view_only()?;
        host::vault_names().await
    }

    async fn wallet_ticket(&self, kind: u8, seed: String) -> Result<String> {
        own_view_only()?;
        host::vault_ticket(kind, &seed).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bitcoin, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_whole_satoshis_and_is_read_exactly() {
        assert_eq!(sats("500000").unwrap(), 500_000);
        assert_eq!(sats("2100000000000000").unwrap(), 2_100_000_000_000_000);
        for bad in ["", "0.5", "-1", "1e3", " 5", "12345678901234567"] {
            assert!(sats(bad).is_err(), "{bad:?} was taken as an amount");
        }
        assert_eq!(btc(500_000), "0.005");
        assert_eq!(btc(100_000_000), "1");
        assert_eq!(btc(123_456_789), "1.23456789");
        assert_eq!(btc(0), "0");
    }

    #[test]
    fn nothing_a_person_types_as_an_address_can_end_a_string() {
        assert!(address("bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080").is_ok());
        for bad in [
            "",
            "short",
            "bc1q\"} evil {",
            "bc1q w508d6qejxtdg4y5r3zarvary0c5xw7k",
        ] {
            assert!(address(bad).is_err(), "{bad:?} was taken as an address");
        }
    }

    #[test]
    fn a_withdrawal_is_the_services_action_with_the_figures_asked() {
        let to = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";
        let (action, did) = withdrawing(to, "500000", "10000").unwrap();
        assert_eq!(action.method.to_string(), "withdraw");
        let expected = Service::pack().withdraw(to.to_string(), 500_000, 10_000);
        assert_eq!(action.rawData.to_vec(), expected.rawData.to_vec());
        assert_eq!(
            did,
            format!("Asked the bridge to pay 0.005 bitcoin to {to}, with at most 0.0001 in network fees")
        );
        assert!(withdrawing(to, "0", "10000").is_err());
        assert!(withdrawing(to, "500000", "0").is_err());
        assert!(withdrawing(to, "500000", "10000001").is_err());
    }

    #[test]
    fn the_overview_is_read_from_the_query_services_answer() {
        let text = r#"{"data":{"bridge":{"ready":true,"network":"regtest","token":7,"paused":false,"reason":"","required":2,"relayHeight":14,"relayTime":1700000000,"relayPaused":false,"minDeposit":1000,"minWithdrawal":10000,"serviceFee":100,"depositFeeBps":10},
            "mine":{"held":999000,"addresses":[{"index":3,"address":"bcrt1qnew"},{"index":1,"address":"bcrt1qold"}],
            "withdrawals":[{"id":2,"address":"bcrt1qto","amount":500000,"maxFee":10000,"serviceFee":100,"status":1,"batch":1,"signed":2,"txid":"00ff"},{"id":1,"address":"bcrt1qto","amount":1,"maxFee":1,"serviceFee":1,"status":0,"batch":0,"signed":0,"txid":""}]}}}"#;
        let overview = overview_from(text, "alice").unwrap();
        assert_eq!(overview.user, "alice");
        assert_eq!(
            (
                overview.bridge.network.as_str(),
                overview.bridge.required,
                overview.bridge.relay_height
            ),
            ("regtest", 2, 14)
        );
        assert_eq!(overview.mine.held, "999000");
        assert_eq!(overview.mine.addresses[0].address, "bcrt1qnew");
        let in_batch = &overview.mine.withdrawals[0];
        assert_eq!(
            (in_batch.batch, in_batch.signed, in_batch.can_cancel),
            (1, 2, false)
        );
        assert_eq!(in_batch.txid, vec![0x00, 0xff]);
        assert!(overview.mine.withdrawals[1].can_cancel);
    }

    #[test]
    fn a_refusal_of_the_query_service_is_a_failure_not_an_empty_overview() {
        let text = r#"{"data":null,"errors":[{"message":"this is the account's own: only that account may read it"}]}"#;
        assert!(overview_from(text, "alice").is_err());
    }

    #[test]
    fn the_queries_name_only_what_was_checked() {
        assert!(overview_query("alice")
            .unwrap()
            .contains("mine(owner: \"alice\")"));
        assert!(!overview_query("").unwrap().contains("mine("));
        assert!(overview_query("a\") { held } evil(x: \"").is_err());
        let txid: Vec<u8> = (0..32).collect();
        let query = credited_query(&[Outpoint { txid, vout: 1 }]).unwrap();
        assert!(query
            .contains("\"000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f:1\""));
        assert!(credited_query(&[Outpoint {
            txid: vec![1, 2],
            vout: 0
        }])
        .is_err());
    }
}
