//! The plugin's one module of query text and answer parsing: what it asks
//! its own service (`bridge+1`, `../query-service`) through the host.
//! Nothing else in the plugin, and nothing in a view, depends on what an
//! answer looks like.

use crate::logic;
use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

/// The `data` of an answer; the service's refusal as a failure.
async fn data(query: String) -> Result<Value> {
    let answer = host::query(query).await?;
    let mut answer: Value = serde_json::from_str(&answer)
        .map_err(|e| Error::new(format!("the bridge service's answer: {e}")))?;
    if let Some(error) = answer["errors"]
        .as_array()
        .and_then(|errors| errors.first())
    {
        return Err(Error::of(
            kind::REFUSED,
            error["message"]
                .as_str()
                .unwrap_or("the bridge service refused the query"),
        ));
    }
    match answer["data"].take() {
        Value::Null => Err(Error::new("the bridge service's answer has no data")),
        data => Ok(data),
    }
}

fn left_out(what: &str) -> Error {
    Error::new(format!("the bridge service's answer leaves out {what}"))
}

/// Where a wrapped token comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    pub chain: [u8; 32],
    pub home_token: u32,
    /// The wrapped token here.
    pub token: u32,
    /// What its home chain calls it, and who issues it there; empty: not said.
    pub home_name: String,
    pub home_issuer: String,
    /// The bridge's other token here that has the name this one would have; 0: none.
    pub same_name: u32,
}

fn home_of(value: &Value) -> Result<Option<Home>> {
    if value.is_null() {
        return Ok(None);
    }
    let chain = value["homeChain"]
        .as_str()
        .and_then(logic::chain_id)
        .ok_or_else(|| left_out("a home chain"))?;
    let number = |field: &str| {
        value[field]
            .as_u64()
            .map(|n| n as u32)
            .ok_or_else(|| left_out("a token's number"))
    };
    let text = |field: &str| value[field].as_str().unwrap_or_default().to_string();
    Ok(Some(Home {
        chain,
        home_token: number("homeToken")?,
        token: number("token")?,
        home_name: text("homeName"),
        home_issuer: text("homeIssuer"),
        same_name: value["sameName"].as_u64().unwrap_or(0) as u32,
    }))
}

/// What a send needs to know of a token and of the chain it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendFacts {
    /// The token is a wrapped token: where it comes from.
    pub home: Option<Home>,
    /// Deposits of the token are open at the bridge.
    pub opened: bool,
    /// This chain's producers endorsed a channel for that chain.
    pub endorsed: bool,
}

pub async fn send_facts(token: u32, to_chain: &str) -> Result<SendFacts> {
    let data = data(format!(r#"query {{ home(localToken: {token}) {{ homeChain homeToken token homeName homeIssuer sameName }} opened(token: {token}) endorsed(chain: "{to_chain}") }}"#)).await?;
    Ok(SendFacts {
        home: home_of(&data["home"])?,
        opened: data["opened"]
            .as_bool()
            .ok_or_else(|| left_out("whether the token is open"))?,
        endorsed: data["endorsed"]
            .as_bool()
            .ok_or_else(|| left_out("whether the chain is endorsed"))?,
    })
}

/// The home of a local token; none for a token of this chain.
pub async fn home(token: u32) -> Result<Option<Home>> {
    home_of(&data(format!("query {{ home(localToken: {token}) {{ homeChain homeToken token homeName homeIssuer sameName }} }}")).await?["home"])
}

/// What this chain's bridge would say of one of this chain's tokens in a
/// transfer: its name here (empty: none) and its issuer's number.
pub async fn named(token: u32) -> Result<(String, u64)> {
    let data = data(format!(
        "query {{ named(token: {token}) {{ name issuer }} }}"
    ))
    .await?;
    let issuer = data["named"]["issuer"]
        .as_str()
        .and_then(|name| psibase::AccountNumber::from_exact(name).ok())
        .map_or(0, |account| account.value);
    Ok((
        data["named"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        issuer,
    ))
}

/// ONE PAGE of a list the service gives in the order of its tokens'
/// numbers: the rows, whether more follow, and the token the next page is
/// asked after (none: the service looked at no token).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paged<T> {
    pub rows: Vec<T>,
    pub more: bool,
    pub end: Option<u32>,
}

/// A page's two arguments, as every paged field here takes them.
fn paged(first: usize, after: Option<u32>) -> String {
    match after {
        Some(after) => format!("first: {first}, after: {after}"),
        None => format!("first: {first}"),
    }
}

/// ONE PAGE of the wrapped tokens here: at most `size` of them after the
/// token `after`. The service gives a list and no word of what follows:
/// it is asked for one row more than the page, and that row says there is
/// a next page.
pub async fn wrapped_tokens(size: usize, after: Option<u32>) -> Result<Paged<Home>> {
    let data = data(format!(
        "query {{ wrappedTokens({}) {{ homeChain homeToken token homeName homeIssuer sameName }} }}",
        paged(size + 1, after)
    ))
    .await?;
    let rows = data["wrappedTokens"]
        .as_array()
        .ok_or_else(|| left_out("the wrapped tokens"))?;
    let mut rows = rows
        .iter()
        .map(|row| home_of(row)?.ok_or_else(|| left_out("a wrapped token")))
        .collect::<Result<Vec<Home>>>()?;
    let more = rows.len() > size;
    rows.truncate(size);
    let end = rows.last().map(|row| row.token);
    Ok(Paged { rows, more, end })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

fn units(value: &Value, what: &str) -> Result<u64> {
    value
        .as_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| left_out(what))
}

/// What is locked of each (token, chain), in the order asked.
pub async fn vaults(asked: &[(u32, String)]) -> Result<Vec<u64>> {
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let fields: String = asked
        .iter()
        .enumerate()
        .map(|(i, (token, chain))| format!(r#" v{i}: vault(token: {token}, chain: "{chain}")"#))
        .collect();
    let data = data(format!("query {{{fields} }}")).await?;
    (0..asked.len())
        .map(|i| units(&data[format!("v{i}")], "what is locked"))
        .collect()
}

/// What the bridge holds for `user` of each token, in the order asked.
pub async fn deposits(user: &str, tokens: &[u32]) -> Result<Vec<u64>> {
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let fields: String = tokens
        .iter()
        .enumerate()
        .map(|(i, token)| format!(r#" d{i}: deposit(user: "{user}", token: {token})"#))
        .collect();
    let data = data(format!("query {{{fields} }}")).await?;
    (0..tokens.len())
        .map(|i| units(&data[format!("d{i}")], "a deposit"))
        .collect()
}

/// ONE PAGE of what the bridge holds for `user`: at most `size` rows
/// after the token `after`, each (token, a wrapped token, units). The
/// service says whether more may follow and where it stopped: it asks
/// about so many tokens a request, so a page may hold fewer rows than
/// asked, or none, and still have a next.
pub async fn deposits_page(
    user: &str,
    size: usize,
    after: Option<u32>,
) -> Result<Paged<(u32, bool, u64)>> {
    let data = data(format!(
        r#"query {{ deposits(user: "{user}", {}) {{ rows {{ token amount wrapped }} hasNextPage endCursor }} }}"#,
        paged(size, after)
    ))
    .await?;
    let page = &data["deposits"];
    let rows = page["rows"]
        .as_array()
        .ok_or_else(|| left_out("the deposits"))?;
    // (Never more than was asked for: a longer answer is not cut to
    // fit, which would leave rows out between this page and the next.)
    if rows.len() > size {
        return Err(Error::new(
            "the bridge service's answer holds more than was asked for",
        ));
    }
    let rows = rows
        .iter()
        .map(|row| {
            Ok((
                row["token"].as_u64().ok_or_else(|| left_out("a token"))? as u32,
                row["wrapped"]
                    .as_bool()
                    .ok_or_else(|| left_out("whether it is a wrapped token"))?,
                units(&row["amount"], "a deposit")?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Paged {
        rows,
        more: page["hasNextPage"]
            .as_bool()
            .ok_or_else(|| left_out("whether more is held"))?,
        end: page["endCursor"].as_u64().map(|token| token as u32),
    })
}

/// A transfer the user sent, as the service's `sent` event has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEvent {
    pub seq: u64,
    pub to_chain: String,
    pub token: u32,
    pub units: u64,
    pub receiver: String,
    pub locked: bool,
    /// The transfer's body.
    pub body: Vec<u8>,
}

/// The newest transfers `user` sent from this chain, the newest first.
pub async fn sent_by(user: &str, first: u32) -> Result<Vec<SentEvent>> {
    let data = data(format!(r#"query {{ sentBy(user: "{user}", first: {first}) {{ seq toChain token amount receiver locked body }} }}"#)).await?;
    let rows = data["sentBy"]
        .as_array()
        .ok_or_else(|| left_out("the transfers sent"))?;
    rows.iter()
        .map(|row| {
            Ok(SentEvent {
                seq: units(&row["seq"], "a transfer's number")?,
                to_chain: row["toChain"]
                    .as_str()
                    .ok_or_else(|| left_out("a chain"))?
                    .to_string(),
                token: row["token"].as_u64().ok_or_else(|| left_out("a token"))? as u32,
                units: units(&row["amount"], "an amount")?,
                receiver: row["receiver"]
                    .as_str()
                    .ok_or_else(|| left_out("a receiver"))?
                    .to_string(),
                locked: row["locked"]
                    .as_bool()
                    .ok_or_else(|| left_out("whether it was locked"))?,
                body: row["body"]
                    .as_str()
                    .and_then(unhex)
                    .ok_or_else(|| left_out("a transfer's body"))?,
            })
        })
        .collect()
}

/// The channel this chain's producers endorsed for a chain: the one the
/// bridge receives on. None: none is endorsed.
pub async fn channel(chain: &str) -> Result<Option<[u8; 32]>> {
    let data = data(format!(r#"query {{ channel(chain: "{chain}") }}"#)).await?;
    match &data["channel"] {
        Value::Null => Ok(None),
        text => text
            .as_str()
            .and_then(logic::chain_id)
            .map(Some)
            .ok_or_else(|| left_out("a channel")),
    }
}

/// How many changes of a chain's producers this chain has followed on the
/// channel the bridge receives on. None: there is no such channel.
pub async fn follows(chain: &str) -> Result<Option<u32>> {
    let data = data(format!(r#"query {{ follows(chain: "{chain}") }}"#)).await?;
    Ok(data["follows"].as_u64().map(|changes| changes as u32))
}

/// The local token that stands for a token of another chain, if one has arrived.
pub async fn wrapped(home_chain: &str, home_token: u32) -> Result<Option<u32>> {
    let data = data(format!(
        r#"query {{ wrapped(homeChain: "{home_chain}", homeToken: {home_token}) }}"#
    ))
    .await?;
    Ok(data["wrapped"].as_u64().map(|token| token as u32))
}

/// What a bridge message says, as the service read it. All none where
/// the bytes are no message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// A wrapped token arrives (false: a token of this chain comes home).
    pub wrapped: bool,
    pub home_chain: String,
    pub home_token: u32,
    /// The token here, where there is one.
    pub token: Option<u32>,
    pub units: Option<u64>,
    pub receiver: String,
}

const SAID: &str = "kind homeChain homeToken token amount receiver";

fn said(value: &Value) -> Said {
    Said {
        wrapped: value["kind"] == "lock",
        home_chain: value["homeChain"].as_str().unwrap_or_default().to_string(),
        home_token: value["homeToken"].as_u64().unwrap_or(0) as u32,
        token: value["token"].as_u64().map(|token| token as u32),
        units: value["amount"].as_str().and_then(|text| text.parse().ok()),
        receiver: value["receiver"].as_str().unwrap_or_default().to_string(),
    }
}

/// What `receive` would do now with a body from a chain's service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judged {
    /// "received", "recorded" (a notice), "refused" or "no-channel".
    pub would: String,
    pub reason: u8,
    pub why: String,
    pub said: Said,
}

pub async fn judged(from_chain: &str, from_service: &str, body: &[u8]) -> Result<Judged> {
    let data = data(format!(r#"query {{ judged(fromChain: "{from_chain}", fromService: "{from_service}", body: "{}") {{ would reason why {SAID} }} }}"#, logic::hex(body))).await?;
    let judged = &data["judged"];
    Ok(Judged {
        would: judged["would"]
            .as_str()
            .ok_or_else(|| left_out("what would be done"))?
            .to_string(),
        reason: judged["reason"].as_u64().unwrap_or(0) as u8,
        why: judged["why"].as_str().unwrap_or_default().to_string(),
        said: said(judged),
    })
}

/// A transfer of this chain that was voided where it was for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoidRow {
    pub seq: u64,
    pub body_hash: String,
    pub refunded: bool,
}

/// The voids recorded on a channel from number `first` on (at most fifty).
pub async fn voided(channel: &[u8; 32], first: u64) -> Result<Vec<VoidRow>> {
    let data = data(format!(
        r#"query {{ voided(channel: "{}", first: "{first}") {{ seq bodyHash refunded }} }}"#,
        logic::hex(channel)
    ))
    .await?;
    let rows = data["voided"]
        .as_array()
        .ok_or_else(|| left_out("what was voided"))?;
    rows.iter()
        .map(|row| {
            Ok(VoidRow {
                seq: units(&row["seq"], "a number")?,
                body_hash: row["bodyHash"]
                    .as_str()
                    .ok_or_else(|| left_out("a body hash"))?
                    .to_string(),
                refunded: row["refunded"]
                    .as_bool()
                    .ok_or_else(|| left_out("whether it was taken back"))?,
            })
        })
        .collect()
}

/// The void recorded for one transfer on a channel, if any.
pub async fn void_of(channel: &[u8; 32], seq: u64) -> Result<Option<VoidRow>> {
    Ok(voided(channel, seq)
        .await?
        .into_iter()
        .find(|row| row.seq == seq))
}

/// One token of a network's card, as the service counts it (amounts in
/// the token's smallest unit, which may be wider than 64 bits).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardToken {
    pub token: u32,
    pub wrapped: bool,
    pub home_name: String,
    pub home_issuer: String,
    pub standing: u128,
    pub sent: (u64, u128),
    pub received: (u64, u128),
    pub returned: (u64, u128),
    pub day: u32,
    pub sent_that_day: (u64, u128),
    pub received_that_day: (u64, u128),
}

/// Another network this one knows, as the service says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkRow {
    pub chain: String,
    pub channel: String,
    pub name: String,
    pub name_time: i64,
    /// (The two below are the relay app's to say: its plugin's `networks`.)
    pub same_name: bool,
    pub checkpoint_time: i64,
    pub endorsed: bool,
    pub any_one_producer: bool,
    pub changes: u32,
    /// The id of its profile document, which names its picture (relay's id, hex); empty: it has none.
    pub logo: String,
    /// The name its profile document gives it, where this network's store holds the document; empty otherwise.
    pub display_name: String,
    pub tokens: Vec<CardToken>,
}

/// Each asked network as this one holds it (none: relay holds no such
/// channel), in the order asked: (chain, a channel to look on where the
/// producers accepted none).
pub async fn networks(asked: &[(String, Option<String>)]) -> Result<Vec<Option<NetworkRow>>> {
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    const FIELDS: &str = "{ chain channel name nameTime endorsed anyOneProducer changes tokens { token wrapped homeName homeIssuer standing totals { sent sentUnits received receivedUnits returned returnedUnits day sentThatDay sentUnitsThatDay receivedThatDay receivedUnitsThatDay } } }";
    let fields: String = asked
        .iter()
        .enumerate()
        .map(|(i, (chain, channel))| match channel {
            Some(channel) => {
                format!(r#" n{i}: network(chain: "{chain}", channel: "{channel}") {FIELDS}"#)
            }
            None => format!(r#" n{i}: network(chain: "{chain}") {FIELDS}"#),
        })
        .collect();
    let data = data(format!("query {{{fields} }}")).await?;
    let number = |value: &Value| {
        value
            .as_str()
            .and_then(|text| text.parse::<u128>().ok())
            .unwrap_or(0)
    };
    let pair = |totals: &Value, count: &str, units: &str| {
        (number(&totals[count]) as u64, number(&totals[units]))
    };
    Ok((0..asked.len())
        .map(|i| {
            let row = &data[format!("n{i}")];
            if row.is_null() {
                return None;
            }
            Some(NetworkRow {
                chain: row["chain"].as_str().unwrap_or_default().to_lowercase(),
                channel: row["channel"].as_str().unwrap_or_default().to_lowercase(),
                name: row["name"].as_str().unwrap_or_default().to_string(),
                name_time: row["nameTime"]
                    .as_str()
                    .and_then(|text| text.parse().ok())
                    .unwrap_or(0),
                same_name: false,
                checkpoint_time: 0,
                endorsed: row["endorsed"].as_bool().unwrap_or(false),
                any_one_producer: row["anyOneProducer"].as_bool().unwrap_or(false),
                changes: row["changes"].as_u64().unwrap_or(0) as u32,
                logo: String::new(),
                display_name: String::new(),
                tokens: row["tokens"]
                    .as_array()
                    .map(|tokens| {
                        tokens
                            .iter()
                            .map(|token| {
                                let totals = &token["totals"];
                                CardToken {
                                    token: token["token"].as_u64().unwrap_or(0) as u32,
                                    wrapped: token["wrapped"].as_bool().unwrap_or(false),
                                    home_name: token["homeName"]
                                        .as_str()
                                        .unwrap_or_default()
                                        .to_string(),
                                    home_issuer: token["homeIssuer"]
                                        .as_str()
                                        .unwrap_or_default()
                                        .to_string(),
                                    standing: number(&token["standing"]),
                                    sent: pair(totals, "sent", "sentUnits"),
                                    received: pair(totals, "received", "receivedUnits"),
                                    returned: pair(totals, "returned", "returnedUnits"),
                                    day: totals["day"].as_u64().unwrap_or(0) as u32,
                                    sent_that_day: pair(totals, "sentThatDay", "sentUnitsThatDay"),
                                    received_that_day: pair(
                                        totals,
                                        "receivedThatDay",
                                        "receivedUnitsThatDay",
                                    ),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect())
}
