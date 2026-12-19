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
//! this plugin, as the signed-in account. The plugin never sees a key.
//!
//! THE PLUGIN IS THE STORE OF WHAT THE PAGE SHOWS OF THE BRIDGE. A view
//! reads by a LIVE QUERY (`live`, [`live`]): it is handed the answer and
//! then each new answer, and never asks again. What keeps the answers
//! current is the bridge's own UI events, which the plugin follows, and
//! the wallet's word on what the bridge holds for the account. A view
//! DOES three things, each ONE transaction of the bridge's own service
//! (`btc`) that the host signs as the signed-in account: a deposit
//! address, a withdrawal, a cancellation. What they change comes back to
//! every open view through its queries.
//!
//! Only this app's own view is answered: another app's plugin is refused.

pub use bitcoin_client_api as api;

pub mod live;
mod queries;

use api::{ApiHandler, Bridge, DepositAddress, Mine, VaultKey, VaultSignItem, Withdrawal};
use btcbridge::Wrapper as Service;
use live::{Need, Value};
use psibase::ServiceWrapper;
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use queries::{BRIDGE_QUERY, MINE_FIELDS};
use serde::Deserialize;

struct Bitcoin;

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

// ---------------------------------------------------------------------------
// READING THE BRIDGE'S QUERY SERVICE
//
// This is the plugin's one place of query text and answer parsing: a live
// query's fields are answered from these three reads ([`live::Need`]), and
// nothing else in the plugin, and nothing in a view, depends on what an
// answer of the query service looks like.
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
    next_fee_bps: u32,
    next_fee_at: u64,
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
    status: u8,
    batch: u32,
    signed: u8,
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


/// The text of the query a read is made by. `user` is an account name the
/// host gave, and an output is one the plugin wrote ([`live::outpoint`]):
/// each is checked all the same, so that nothing can end the query's
/// string.
pub fn query_of(need: &Need, user: &str) -> Result<String> {
    match need {
        Need::Bridge => Ok(BRIDGE_QUERY.to_string()),
        Need::Mine => {
            if user.is_empty()
                || !user
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                return Err(Error::new("not an account name"));
            }
            Ok(format!("query {{ mine(owner: \"{user}\") {MINE_FIELDS} }}"))
        }
        Need::Credited(outpoints) => {
            let mut list = Vec::new();
            for outpoint in outpoints {
                if !outpoint
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() || b == b':')
                {
                    return Err(Error::new("an output is <txid>:<index>"));
                }
                list.push(format!("\"{outpoint}\""));
            }
            Ok(format!(
                "query {{ credited(outpoints: [{}]) }}",
                list.join(", ")
            ))
        }
    }
}

/// What the query service's answer to a read says.
pub fn value_of(need: &Need, text: &str) -> Result<Value> {
    let unreadable = || Error::new("the bridge's answer could not be read");
    let data = data(text)?;
    match need {
        Need::Bridge => {
            let raw = data.bridge.ok_or_else(unreadable)?;
            Ok(Value::Bridge(Bridge {
                ready: raw.ready,
                network: raw.network,
                token: raw.token,
                paused: raw.paused,
                reason: raw.reason,
                required: raw.required,
                relay_height: raw.relay_height,
                relay_time: raw.relay_time,
                relay_paused: raw.relay_paused,
                min_deposit: raw.min_deposit,
                min_withdrawal: raw.min_withdrawal,
                service_fee: raw.service_fee,
                deposit_fee_bps: raw.deposit_fee_bps,
                next_fee_bps: raw.next_fee_bps,
                next_fee_at: raw.next_fee_at,
            }))
        }
        Need::Mine => {
            let raw = data.mine.ok_or_else(unreadable)?;
            Ok(Value::Mine(Mine {
                held: raw.held,
                addresses: raw
                    .addresses
                    .into_iter()
                    .map(|a| DepositAddress {
                        index: a.index,
                        address: a.address,
                    })
                    .collect(),
                withdrawals: raw
                    .withdrawals
                    .into_iter()
                    .map(|w| Withdrawal {
                        id: w.id,
                        address: w.address,
                        amount: w.amount,
                        max_fee: w.max_fee,
                        service_fee: w.service_fee,
                        status: w.status,
                        batch: w.batch,
                        signed: w.signed,
                        can_cancel: live::can_cancel(w.status),
                    })
                    .collect(),
            }))
        }
        Need::Credited(outpoints) => {
            let credited = data.credited.ok_or_else(unreadable)?;
            if credited.len() != outpoints.len() {
                return Err(unreadable());
            }
            Ok(Value::Credited(credited))
        }
    }
}

/// Makes one read, for `user`: its value and the block it was read at (0:
/// the node did not say).
pub async fn read(need: &Need, user: &str) -> Result<(Value, u32)> {
    let asked = query_of(need, user)?;
    let stamped = match host::read(asked.clone()).await {
        Ok(read) => read,
        // (A client without that service: the plain query, whose answer
        // says no block.)
        Err(e) if e.is_unknown_method() => psibase_client_plugin::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
        Err(e) => return Err(e),
    };
    let text = String::from_utf8(stamped.body)
        .map_err(|_| Error::new("the bridge's answer could not be read"))?;
    Ok((
        value_of(need, &text)?,
        stamped.block.map_or(0, |block| block.number),
    ))
}

// ---------------------------------------------------------------------------
// THE COMMANDS
// ---------------------------------------------------------------------------

/// One transaction of one action of the bridge's service. What it changed
/// reaches the views through their live queries: the service's event says
/// it, or, where no events are sent, it is read again.
async fn send(action: psibase::Action) -> Result<()> {
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    transaction.submit().await?;
    live::own_command();
    Ok(())
}

/// A withdrawal as asked, checked as far as this side can: the action,
/// and the sentence that says what was done.
pub fn withdrawing(to: &str, amount: u64, max_fee: u64) -> Result<(psibase::Action, String)> {
    let to = address(to)?;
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

/// The account's newest deposit address: as it is kept for the open
/// queries, or (nothing kept) by one read. None: it has none.
async fn newest_address(user: &str) -> Result<Option<String>> {
    if let Some(kept) = live::newest_address() {
        return Ok(kept);
    }
    match read(&Need::Mine, user).await?.0 {
        Value::Mine(mine) => Ok(mine.addresses.first().map(|a| a.address.clone())),
        _ => Err(Error::new("the bridge's answer could not be read")),
    }
}

impl ApiHandler for Bitcoin {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account: every open query is answered for who is signed
        // in, and the service's events are followed for them.
        live::all_changed();
        live::start();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<psibase_client_plugin::live::Live> {
        live::serve(query).await
    }

    async fn deposit_address(&self) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if let Some(have) = newest_address(&user).await? {
            return Ok(have);
        }
        send(Service::pack().newAddress()).await?;
        // The address the transaction made: one read, which no node
        // answers at a block before the one the transaction was applied
        // in. (An open query has it from the service's event.)
        match read(&Need::Mine, &user).await?.0 {
            Value::Mine(mine) => mine.addresses.first().map(|a| a.address.clone()),
            _ => None,
        }
        .ok_or_else(|| Error::new("The address was made. Open this page again to see it."))
    }

    async fn withdraw(&self, address: String, amount: u64, max_fee: u64) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let (action, did) = withdrawing(&address, amount, max_fee)?;
        send(action).await?;
        Ok(did)
    }

    async fn cancel(&self, request: u64) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        send(Service::pack().cancel(request)).await?;
        Ok(format!("Cancelled withdrawal {request}"))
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
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bitcoin, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_said_as_a_person_reads_it() {
        assert_eq!(btc(500_000), "0.005");
        assert_eq!(btc(100_000_000), "1");
        assert_eq!(btc(123_456_789), "1.23456789");
        assert_eq!(btc(0), "0");
    }

    /// The wallet writes an amount with the token's eight places; the
    /// plugin holds satoshis.
    #[test]
    fn an_amount_of_the_wallets_is_read_exactly_as_satoshis() {
        assert_eq!(live::satoshis("0.00990000"), Some(990_000));
        assert_eq!(live::satoshis("21000000.00000000"), Some(2_100_000_000_000_000));
        assert_eq!(live::satoshis("1"), Some(100_000_000));
        assert_eq!(live::satoshis("0.5"), Some(50_000_000));
        assert_eq!(live::satoshis("0"), Some(0));
        for bad in ["", ".5", "1.123456789", "-1", "1e3", "1,5", " 1"] {
            assert_eq!(live::satoshis(bad), None, "{bad:?} was taken as an amount");
        }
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
        let (action, did) = withdrawing(to, 500_000, 10_000).unwrap();
        assert_eq!(action.method.to_string(), "withdraw");
        let expected = Service::pack().withdraw(to.to_string(), 500_000, 10_000);
        assert_eq!(action.rawData.to_vec(), expected.rawData.to_vec());
        assert_eq!(
            did,
            format!("Asked the bridge to pay 0.005 bitcoin to {to}, with at most 0.0001 in network fees")
        );
        assert!(withdrawing(to, 0, 10_000).is_err());
        assert!(withdrawing(to, 500_000, 0).is_err());
        assert!(withdrawing(to, 500_000, 10_000_001).is_err());
    }

    #[test]
    fn what_is_an_accounts_own_is_read_from_the_query_services_answer() {
        let text = r#"{"data":{"mine":{"held":999000,"addresses":[{"index":3,"address":"bcrt1qnew"},{"index":1,"address":"bcrt1qold"}],
            "withdrawals":[{"id":2,"address":"bcrt1qto","amount":500000,"maxFee":10000,"serviceFee":100,"status":1,"batch":1,"signed":2},{"id":1,"address":"bcrt1qto","amount":1,"maxFee":1,"serviceFee":1,"status":0,"batch":0,"signed":0}]}}}"#;
        let Value::Mine(mine) = value_of(&Need::Mine, text).unwrap() else {
            panic!("what is the account's own");
        };
        assert_eq!(mine.held, 999_000);
        assert_eq!(mine.addresses[0].address, "bcrt1qnew");
        let in_batch = &mine.withdrawals[0];
        assert_eq!(
            (in_batch.batch, in_batch.signed, in_batch.can_cancel),
            (1, 2, false)
        );
        assert!(mine.withdrawals[1].can_cancel);
    }

    #[test]
    fn a_refusal_of_the_query_service_is_a_failure_not_an_empty_answer() {
        let text = r#"{"data":null,"errors":[{"message":"this is the account's own: only that account may read it"}]}"#;
        assert!(value_of(&Need::Mine, text).is_err());
        // An answer that lacks what was asked is no answer either.
        assert!(value_of(&Need::Bridge, r#"{"data":{}}"#).is_err());
        assert!(value_of(
            &Need::Credited(vec!["ab:0".into(), "cd:1".into()]),
            r#"{"data":{"credited":[true]}}"#
        )
        .is_err());
    }

    #[test]
    fn the_queries_name_only_what_was_checked() {
        assert!(query_of(&Need::Mine, "alice")
            .unwrap()
            .contains("mine(owner: \"alice\")"));
        assert!(query_of(&Need::Mine, "").is_err());
        assert!(query_of(&Need::Mine, "a\") { held } evil(x: \"").is_err());
        let txid = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
        let asked = live::outpoint_asked(&format!("{}:1", txid.to_uppercase())).unwrap();
        assert_eq!(asked, format!("{txid}:1"));
        assert!(query_of(&Need::Credited(vec![asked]), "")
            .unwrap()
            .contains(&format!("\"{txid}:1\"")));
        for bad in ["", "ab:0", &format!("{txid}"), &format!("{txid}:"), &format!("{txid}:x"), &format!("{txid}:1\") {{")] {
            assert!(live::outpoint_asked(bad).is_err(), "{bad:?} was taken as an output");
        }
        assert!(query_of(&Need::Credited(vec!["ab:0\") { x }".into()]), "").is_err());
    }
}
