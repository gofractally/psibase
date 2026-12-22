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
//! DOES five things, each ONE transaction of the bridge's own service
//! (`btc`) that the host signs as the signed-in account: a deposit
//! address, a withdrawal, a cancellation; and, so that a person needs
//! nobody's help for their own deposit, the proof of a payment (with the
//! Bitcoin block headers the relay lacks) and headers alone. What they
//! change comes back to every open view through its queries.
//!
//! THE NEXT BATCH'S START (`start`) is the one thing the plugin may send
//! of its own accord: a withdrawal's batch is started by the person's
//! press (`make_batch`) once its time has come, or by the plugin at that
//! time where the person switched "Background transactions" on for this
//! app in their client (`ask_background` has the client ask them, once).
//!
//! Only this app's own view is answered: another app's plugin is refused.

pub use bitcoin_client_api as api;

pub mod live;
mod queries;
pub mod start;

use api::{ApiHandler, Bridge, DepositAddress, Mine, VaultKey, VaultSignItem, Withdrawal};
use btcbridge::Wrapper as Service;
use live::{Need, Value};
use psibase::ServiceWrapper;
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use queries::{BRIDGE_QUERY, MINE_FIELDS};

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

/// The data of a GraphQL answer, or the service's refusal in words. (The
/// answer's shape is read in `queries.rs`, beside the texts that ask it.)
fn data(text: &str) -> Result<queries::Data> {
    queries::data(text).map_err(Error::new)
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
        Need::Payout(batch) => Ok(format!("query {{ payout(batch: {batch}) }}")),
        Need::Credited(outpoints) => {
            let mut list = Vec::new();
            for outpoint in outpoints {
                if !outpoint.bytes().all(|b| b.is_ascii_hexdigit() || b == b':') {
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
                        txid: w.txid,
                        due: w.due,
                        can_cancel: live::can_cancel(w.status),
                    })
                    .collect(),
                // (The plugin's own to say, as a query is answered.)
                startable: false,
                background: false,
                start_said: String::new(),
            }))
        }
        Need::Payout(_) => Ok(Value::Payout(data.payout.ok_or_else(unreadable)?)),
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
    send_all(vec![action]).await
}

/// One transaction of these actions of the bridge's service, in order.
async fn send_all(actions: Vec<psibase::Action>) -> Result<()> {
    let mut transaction = host::transaction();
    for action in actions {
        transaction.add(action.method.to_string(), action.rawData.to_vec());
    }
    transaction.submit().await?;
    live::own_command();
    Ok(())
}

// ---------------------------------------------------------------------------
// BRINGING YOUR OWN PROOF
//
// What the page read from a Bitcoin server is a stranger's word. Nothing of
// it is believed here: it is checked to be hex of the right length, so that
// what is signed is what was meant, and the chain checks what it says.
// ---------------------------------------------------------------------------

/// The most headers one transaction brings: the relay's own bound.
pub const MAX_HEADERS: usize = 32;
/// The most siblings a Merkle branch has: the service's own bound.
pub const MAX_SIBLINGS: usize = 32;
/// The largest transaction the bridge reads, in bytes.
pub const MAX_RAW: usize = 400_000;

/// `text` as lower-case hex of `bytes` bytes (0: any whole number of
/// bytes, at least one and at most [`MAX_RAW`]).
fn hex_of(text: &str, bytes: usize, what: &str) -> Result<String> {
    let text = text.trim();
    let fits = if bytes == 0 {
        !text.is_empty() && text.len() % 2 == 0 && text.len() <= MAX_RAW * 2
    } else {
        text.len() == bytes * 2
    };
    if !fits || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::new(format!("that is not {what}")));
    }
    Ok(text.to_ascii_lowercase())
}

/// Block headers as the relay takes them: each 80 bytes, at most 32.
pub fn headers_checked(headers: &[String]) -> Result<Vec<String>> {
    if headers.len() > MAX_HEADERS {
        return Err(Error::new("At most 32 block headers at a time."));
    }
    headers
        .iter()
        .map(|h| hex_of(h, 80, "a Bitcoin block header"))
        .collect()
}

/// The actions that bring headers alone, and the sentence for them.
pub fn bringing(headers: &[String]) -> Result<(Vec<psibase::Action>, String)> {
    let headers = headers_checked(headers)?;
    if headers.is_empty() {
        return Err(Error::new("There is no block header to bring."));
    }
    let said = brought(headers.len());
    Ok((vec![Service::pack().relayHeaders(headers)], said))
}

fn brought(count: usize) -> String {
    format!(
        "Brought {count} Bitcoin block header{} to the relay",
        if count == 1 { "" } else { "s" }
    )
}

/// What a proof names, checked as far as this side can: the headers the
/// relay lacks, the transaction, its block, and its Merkle branch.
struct Proof {
    headers: Vec<String>,
    raw: String,
    block: String,
    siblings: Vec<String>,
}

fn proof_checked(headers: &[String], raw: &str, block: &str, siblings: &[String]) -> Result<Proof> {
    let headers = headers_checked(headers)?;
    let raw = hex_of(raw, 0, "a Bitcoin transaction")?;
    let block = hex_of(block, 32, "a Bitcoin block's hash")?;
    if siblings.len() > MAX_SIBLINGS {
        return Err(Error::new(
            "That is not a Merkle branch of a Bitcoin block.",
        ));
    }
    let siblings = siblings
        .iter()
        .map(|s| hex_of(s, 32, "a Merkle branch of a Bitcoin block"))
        .collect::<Result<Vec<String>>>()?;
    Ok(Proof {
        headers,
        raw,
        block,
        siblings,
    })
}

/// The headers the relay lacks first (if any), then `proof`: and the
/// sentence that says what was done (`what`: "the deposit").
fn headers_then(
    headers: Vec<String>,
    proof: psibase::Action,
    what: &str,
) -> (Vec<psibase::Action>, String) {
    let mut actions = Vec::new();
    let mut said = format!("Proved {what}");
    if !headers.is_empty() {
        said = format!("{} and proved {what}", brought(headers.len()));
        actions.push(Service::pack().relayHeaders(headers));
    }
    actions.push(proof);
    (actions, said)
}

/// The actions that prove a payment to a deposit address, checked as far
/// as this side can: the headers the relay lacks first (if any), then the
/// proof. And the sentence that says what was done.
pub fn proving(
    headers: &[String],
    raw: &str,
    block: &str,
    siblings: &[String],
    position: u32,
    vout: u32,
) -> Result<(Vec<psibase::Action>, String)> {
    let p = proof_checked(headers, raw, block, siblings)?;
    Ok(headers_then(
        p.headers,
        Service::pack().deposit(p.raw, p.block, p.siblings, position, vout),
        "the deposit",
    ))
}

/// The actions that prove a batch's payment is in a Bitcoin block: the
/// headers the relay lacks first (if any), then the proof. And the
/// sentence that says what was done.
pub fn proving_payout(
    headers: &[String],
    raw: &str,
    block: &str,
    siblings: &[String],
    position: u32,
) -> Result<(Vec<psibase::Action>, String)> {
    let p = proof_checked(headers, raw, block, siblings)?;
    Ok(headers_then(
        p.headers,
        Service::pack().complete(p.raw, p.block, p.siblings, position),
        "the payment",
    ))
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

    async fn make_batch(&self) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        // (The person's own start takes the place of what the plugin's
        // was refused with.)
        start::pressed(&user);
        send(Service::pack().makeBatch()).await?;
        Ok("Had the bridge make the next batch of withdrawals".to_string())
    }

    async fn ask_background(&self) -> Result<bool> {
        own_view_only()?;
        let user = signed_in()?;
        start::ask(&user).await
    }

    async fn prove_deposit(
        &self,
        headers: Vec<String>,
        raw: String,
        block: String,
        siblings: Vec<String>,
        position: u32,
        vout: u32,
    ) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let (actions, did) = proving(&headers, &raw, &block, &siblings, position, vout)?;
        send_all(actions).await?;
        live::own_proof();
        Ok(did)
    }

    async fn bring_headers(&self, headers: Vec<String>) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let (actions, did) = bringing(&headers)?;
        send_all(actions).await?;
        Ok(did)
    }

    async fn prove_payout(
        &self,
        headers: Vec<String>,
        raw: String,
        block: String,
        siblings: Vec<String>,
        position: u32,
    ) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let (actions, did) = proving_payout(&headers, &raw, &block, &siblings, position)?;
        // (The withdrawals it settles leave the account's list by the
        // service's own word, or, where no events are sent, by the read
        // `send_all` asks for.)
        send_all(actions).await?;
        Ok(did)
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
        assert_eq!(
            live::satoshis("21000000.00000000"),
            Some(2_100_000_000_000_000)
        );
        assert_eq!(live::satoshis("1"), Some(100_000_000));
        assert_eq!(live::satoshis("0.5"), Some(50_000_000));
        assert_eq!(live::satoshis("0"), Some(0));
        for bad in ["", ".5", "1.123456789", "-1", "1e3", "1,5", " 1"] {
            assert_eq!(live::satoshis(bad), None, "{bad:?} was taken as an amount");
        }
    }

    /// A 64-bit number of an answer is a JSON number or its digits in a
    /// string, by who compiled the query; and an answer with nothing
    /// refused may say so with an empty list.
    #[test]
    fn a_64_bit_number_of_an_answer_is_read_in_either_form() {
        for held in ["1500", "\"1500\""] {
            for errors in ["", r#","errors":[]"#, r#","errors":null"#] {
                let text = format!(
                    r#"{{"data":{{"mine":{{"held":{held},"addresses":[],"withdrawals":[]}}}}{errors}}}"#
                );
                let Ok(Value::Mine(mine)) = value_of(&Need::Mine, &text) else {
                    panic!("{text} was not read");
                };
                assert_eq!(mine.held, 1500, "{text}");
            }
        }
        let refused = r#"{"data":null,"errors":[{"message":"only that account may read it"}]}"#;
        assert!(value_of(&Need::Mine, refused).is_err());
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

    /// A proof is the headers the relay lacks and then the deposit, in
    /// that order, in the service's own actions; and nothing that is not
    /// hex of the right length is signed.
    #[test]
    fn a_proof_is_the_headers_first_and_then_the_deposit() {
        let header = "0a".repeat(80);
        let (raw, block, sibling) = (
            "02000000".to_string() + &"ab".repeat(60),
            "CD".repeat(32),
            "ef".repeat(32),
        );
        let (actions, did) = proving(
            &[header.clone(), header.clone()],
            &raw,
            &block,
            &[sibling.clone()],
            1,
            0,
        )
        .unwrap();
        let methods: Vec<String> = actions.iter().map(|a| a.method.to_string()).collect();
        // (A method's name as the chain compresses it: without capitals.)
        assert_eq!(methods, ["relayheaders", "deposit"]);
        assert_eq!(
            actions[0].rawData.to_vec(),
            Service::pack()
                .relayHeaders(vec![header.clone(), header.clone()])
                .rawData
                .to_vec()
        );
        // (A hash is written in small letters, as the chain's own text is.)
        assert_eq!(
            actions[1].rawData.to_vec(),
            Service::pack()
                .deposit(raw.clone(), "cd".repeat(32), vec![sibling.clone()], 1, 0)
                .rawData
                .to_vec()
        );
        assert_eq!(
            did,
            "Brought 2 Bitcoin block headers to the relay and proved the deposit"
        );
        // The relay has the blocks: the proof alone.
        let (actions, did) = proving(&[], &raw, &block, &[sibling.clone()], 1, 0).unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(did, "Proved the deposit");
        // Headers alone.
        let (actions, did) = bringing(&[header.clone()]).unwrap();
        assert_eq!(actions[0].method.to_string(), "relayheaders");
        assert_eq!(did, "Brought 1 Bitcoin block header to the relay");
        assert!(bringing(&[]).is_err());

        let many = vec![header.clone(); MAX_HEADERS + 1];
        assert!(proving(&many, &raw, &block, &[], 0, 0).is_err());
        assert!(bringing(&many).is_err());
        for bad in [
            "",
            "0a",
            &"0a".repeat(81),
            &"zz".repeat(80),
            &format!("{}\"}}", "0a".repeat(79)),
        ] {
            assert!(
                bringing(&[bad.to_string()]).is_err(),
                "{bad:?} was taken as a header"
            );
        }
        assert!(proving(&[], "", &block, &[], 0, 0).is_err());
        assert!(proving(&[], "abc", &block, &[], 0, 0).is_err());
        assert!(proving(&[], &raw, "cd", &[], 0, 0).is_err());
        assert!(proving(&[], &raw, &block, &["ef".to_string()], 0, 0).is_err());
        assert!(proving(
            &[],
            &raw,
            &block,
            &vec![sibling.clone(); MAX_SIBLINGS + 1],
            0,
            0
        )
        .is_err());

        // A batch's payment is proven the same way: headers first.
        let (actions, did) =
            proving_payout(&[header.clone()], &raw, &block, &[sibling.clone()], 1).unwrap();
        let methods: Vec<String> = actions.iter().map(|a| a.method.to_string()).collect();
        assert_eq!(methods, ["relayheaders", "complete"]);
        assert_eq!(
            actions[1].rawData.to_vec(),
            Service::pack()
                .complete(raw.clone(), "cd".repeat(32), vec![sibling.clone()], 1)
                .rawData
                .to_vec()
        );
        assert_eq!(
            did,
            "Brought 1 Bitcoin block header to the relay and proved the payment"
        );
        let (actions, did) = proving_payout(&[], &raw, &block, &[sibling], 1).unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(did, "Proved the payment");
        assert!(proving_payout(&many, &raw, &block, &[], 0).is_err());
        assert!(proving_payout(&[], "abc", &block, &[], 0).is_err());
    }

    #[test]
    fn what_is_an_accounts_own_is_read_from_the_query_services_answer() {
        let text = r#"{"data":{"mine":{"held":999000,"addresses":[{"index":3,"address":"bcrt1qnew"},{"index":1,"address":"bcrt1qold"}],
            "withdrawals":[{"id":2,"address":"bcrt1qto","amount":500000,"maxFee":10000,"serviceFee":100,"status":1,"batch":1,"signed":2,"txid":"00ab"},{"id":1,"address":"bcrt1qto","amount":1,"maxFee":1,"serviceFee":1,"status":0,"batch":0,"signed":0,"txid":""}]}}}"#;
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
        for bad in [
            "",
            "ab:0",
            &format!("{txid}"),
            &format!("{txid}:"),
            &format!("{txid}:x"),
            &format!("{txid}:1\") {{"),
        ] {
            assert!(
                live::outpoint_asked(bad).is_err(),
                "{bad:?} was taken as an output"
            );
        }
        assert!(query_of(&Need::Credited(vec!["ab:0\") { x }".into()]), "").is_err());
    }
}
