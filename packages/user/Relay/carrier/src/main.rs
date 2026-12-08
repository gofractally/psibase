//! THE CARRIER (gofractally/psibase#2448; the design book's
//! `services/relay.md`, "The carrier"): fetches the proofs of messages
//! from a node of the sending chain and posts them to the receiving
//! chain.
//!
//!     carry <url of the sending chain> <url of the receiving chain> --as <account on the receiving chain>
//!
//! IT KEEPS NO STATE. Each round it asks the receiving chain what it
//! holds (the channel for the sending chain, the consensus held, which
//! message numbers are not delivered, the checkpoints held), computes
//! the keys of those messages, fetches their proofs from the sending
//! chain's `merkle+1`, and posts `checkpoint` (if the receiving chain
//! lacks it) and `deliver` in one transaction. Each claim travels three
//! ways: its 32-byte digest as a claim of the transaction, the claim
//! itself as an argument of the action that stands on it, and the claim
//! with its proof beside the transaction, where a signature goes.
//!
//! IT DELIVERS AND CALLS NOBODY. A delivered message waits in relay's
//! inbox for the service it is for, which takes it in an action of its
//! own; the carrier never calls that service. Messages are carried in
//! any order: one that cannot be carried holds back no other.
//!
//! A FULL INBOX. A service's inbox on a channel holds a limited number
//! of messages. The carrier asks before it pays, and reads what
//! `deliver` answered: a message for a full inbox is not delivered, the
//! carrier says so, and (without `--once`) tries again later.
//!
//! IT IS NOT TRUSTED and trusts no node: whatever it is given is checked
//! on the receiving chain. A checkpoint is carried only once the sending
//! chain's node says the checkpoint block is irreversible (the
//! `irreversible` number of `merkle+1`'s `identity`: the `commitNum` of
//! the head block's header); and the proof it then carries holds the
//! producers' commits, which is what the receiving chain checks.

use anyhow::{anyhow, bail, Context};
use clap::Parser;
use psibase::{AccountNumber, Action, ServiceWrapper, SignedTransaction, Tapos, TimePointSec, Transaction};
use relay::Carried;
use relay_core::{hex, message_key, unhex, unhex32, ChainId, ChannelId, ClaimProof, RelayClaim, RelayProof};
use reqwest::Url;
use serde_json::Value;

#[derive(Parser, Debug)]
#[command(about = "Carries proven messages from one psibase chain to another")]
struct Args {
    /// A node of the sending chain: its root address, e.g. https://chaina.lvh.me:8823/
    from: Url,
    /// A node of the receiving chain
    to: Url,
    /// The account on the receiving chain that posts and pays
    #[arg(long = "as")]
    account: String,
    /// A private key the account signs with (a file or the key's text). Without it the
    /// transaction is not signed, which an account that accepts any sender allows
    #[arg(long)]
    sign: Option<String>,
    /// The channel (hex) on the receiving chain. Without it: the endorsed channel of the
    /// sending chain, else its only one
    #[arg(long)]
    channel: Option<String>,
    /// Register the sending chain on the receiving chain first, if it has no channel there,
    /// with the proof that its producers descend from its chain id. This is a decision to
    /// trust that chain's producers
    #[arg(long)]
    register: Option<String>,
    /// Carry what can be carried now and stop, instead of waiting for more
    #[arg(long)]
    once: bool,
    /// Seconds between rounds
    #[arg(long, default_value_t = 2)]
    every: u64,
    /// A certificate authority to trust besides the system's (PEM), e.g. a developer CA
    #[arg(long, env = "RELAY_CARRIER_CA")]
    ca: Option<std::path::PathBuf>,
}

struct Node {
    root: Url,
    client: reqwest::Client,
}

impl Node {
    fn service(&self, service: &str, path: &str) -> anyhow::Result<Url> {
        let mut url = self.root.clone();
        let host = self.root.host_str().ok_or_else(|| anyhow!("{} has no host", self.root))?;
        url.set_host(Some(&format!("{service}.{host}")))?;
        Ok(url.join(path)?)
    }

    /// A public query: no session.
    async fn query(&self, service: &str, query: &str) -> anyhow::Result<Value> {
        let url = self.service(service, "/graphql")?;
        let reply: Value = self
            .client
            .post(url.clone())
            .header("Content-Type", "application/graphql")
            .body(format!("query {{ {query} }}"))
            .send()
            .await
            .with_context(|| format!("{url} did not answer"))?
            .json()
            .await
            .with_context(|| format!("{url} did not answer a query"))?;
        if let Some(error) = reply["errors"].get(0) {
            bail!("{url}: {}", error["message"].as_str().unwrap_or("the query failed"));
        }
        Ok(reply["data"].clone())
    }

    /// Pushes a transaction and waits for its trace. `Err` carries the
    /// chain's own words when it refused.
    async fn push(&self, signed: &SignedTransaction) -> anyhow::Result<Value> {
        let url = self.service("transact", "/push_transaction")?;
        let reply = self.client.post(url.clone()).header("Content-Type", "application/octet-stream").header("Accept", "application/json").body(psio::to_pssz(signed)).send().await?;
        let status = reply.status();
        let text = reply.text().await?;
        let trace: Value = serde_json::from_str(&text).map_err(|_| anyhow!("{url} answered {status}: {text}"))?;
        match trace["error"].as_str() {
            Some(error) if !error.is_empty() => bail!("the receiving chain refused: {error}"),
            _ => Ok(trace),
        }
    }

    async fn tapos(&self) -> anyhow::Result<Tapos> {
        let url = self.root.join("common/tapos/head")?;
        let head: Value = self.client.get(url).send().await?.json().await?;
        let now = TimePointSec::now().map_err(|_| anyhow!("the clock is before 1970"))?;
        Ok(Tapos {
            expiration: now + psibase::Seconds::from_ticks(30),
            refBlockSuffix: head["refBlockSuffix"].as_u64().ok_or_else(|| anyhow!("no tapos"))? as u32,
            refBlockIndex: head["refBlockIndex"].as_u64().ok_or_else(|| anyhow!("no tapos"))? as u8,
            ..Default::default()
        })
    }
}

fn text<'a>(value: &'a Value, what: &str) -> anyhow::Result<&'a str> {
    value.as_str().ok_or_else(|| anyhow!("a node's answer has no {what}"))
}

fn bytes(value: &Value, what: &str) -> anyhow::Result<Vec<u8>> {
    unhex(text(value, what)?).ok_or_else(|| anyhow!("a node's answer has a {what} that is not hex"))
}

fn hash(value: &Value, what: &str) -> anyhow::Result<[u8; 32]> {
    unhex32(text(value, what)?).ok_or_else(|| anyhow!("a node's answer has a {what} that is not 32 bytes of hex"))
}

/// A claim and its proof as a node's `merkle+1` gives them (`claim`,
/// `proof`: hex of their pssz), read.
fn claim_and_proof(given: &Value) -> anyhow::Result<(RelayClaim, RelayProof)> {
    let claim = psio::from_pssz::<RelayClaim>(&bytes(&given["claim"], "claim")?).map_err(|_| anyhow!("a node's answer has a claim that cannot be read"))?;
    let proof = psio::from_pssz::<RelayProof>(&bytes(&given["proof"], "proof")?).map_err(|_| anyhow!("a node's answer has a proof that cannot be read"))?;
    Ok((claim, proof))
}

struct Carrier {
    from: Node,
    to: Node,
    account: AccountNumber,
    key: Option<std::sync::Arc<dyn psibase::Signer>>,
}

impl Carrier {
    /// One transaction on the receiving chain: the digests of the relay
    /// claims, each with its claim and proof beside it, then the
    /// account's own key and signature if it has one.
    async fn post(&self, proofs: Vec<(RelayClaim, RelayProof)>, actions: Vec<Action>) -> anyhow::Result<Value> {
        let mut claims: Vec<psibase::Claim> = proofs.iter().map(|(claim, _)| claim.to_claim()).collect();
        let mut carried: Vec<Vec<u8>> = proofs.iter().map(|(claim, proof)| ClaimProof::pack(claim, proof)).collect();
        if let Some(key) = &self.key {
            claims.push(key.get_claim());
        }
        let trx = Transaction { tapos: self.to.tapos().await?, actions, claims };
        let packed = psio::to_pssz(&trx);
        if let Some(key) = &self.key {
            carried.push(key.sign(&packed));
        }
        let signed = SignedTransaction { transaction: psio::pssz::Nested::unchecked(packed), proofs: carried.into_iter().map(Into::into).collect(), subjectiveData: None };
        self.to.push(&signed).await
    }

    /// The channel the receiving chain holds for the sending chain.
    async fn channel(&self, from_chain: &ChainId, named: &Option<String>) -> anyhow::Result<Option<Value>> {
        let chains = self.to.query("relay", "chains { channel chain consensus changes endorsed anyOneProducer nextSeq }").await?;
        let rows: Vec<&Value> = chains["chains"].as_array().map(|rows| rows.iter().filter(|row| row["chain"] == hex(from_chain)).collect()).unwrap_or_default();
        if let Some(named) = named {
            return Ok(rows.into_iter().find(|row| row["channel"] == *named).cloned());
        }
        if let Some(endorsed) = rows.iter().find(|row| row["endorsed"] == true) {
            return Ok(Some((*endorsed).clone()));
        }
        match rows.len() {
            0 => Ok(None),
            1 => Ok(Some(rows[0].clone())),
            _ => bail!("the receiving chain has several channels for the sending chain and none is endorsed: name one with --channel"),
        }
    }

    /// Registers the sending chain on the receiving chain, with the proof
    /// of descent its node gives.
    async fn register(&self, name: &str) -> anyhow::Result<()> {
        let descent = self.from.query("merkle", "descent { claim proof }").await.context("the sending chain's node does not give the proof that its producers descend from its chain id")?;
        let (claim, proof) = claim_and_proof(&descent["descent"])?;
        let RelayClaim::Descent(descent) = claim.clone() else {
            bail!("the sending chain's node gave something that is not a descent claim");
        };
        let action = relay::Wrapper::pack_from(self.account).register(descent.chain, name.into(), descent.clone());
        self.post(vec![(claim, proof)], vec![action]).await?;
        println!("registered chain {} as channel {}", hex(&descent.chain), hex(&relay_core::channel_id(&descent.chain, &descent.consensus)));
        Ok(())
    }

    /// How many messages wait in a service's inbox on the channel, and
    /// the most that may.
    async fn inbox(&self, channel: &ChannelId, service: AccountNumber) -> anyhow::Result<(u64, u64)> {
        let reply = self.to.query("relay", &format!("inbox(channel: \"{}\", service: \"{service}\") {{ waiting limit }}", hex(channel))).await?;
        Ok((reply["inbox"]["waiting"].as_u64().unwrap_or(0), reply["inbox"]["limit"].as_u64().unwrap_or(0)))
    }

    /// One round. Returns how many messages were delivered and whether
    /// more are known to be waiting.
    async fn round(&self, args: &Args) -> anyhow::Result<(usize, bool)> {
        let identity = self.from.query("merkle", "identity { chain irreversible head range }").await?;
        let from_chain: ChainId = hash(&identity["identity"]["chain"], "chain id")?;
        let irreversible = identity["identity"]["irreversible"].as_u64().unwrap_or(0) as u32;
        let to_chain: ChainId = hash(&self.to.query("relay", "chainId").await?["chainId"], "chain id")?;

        let mut row = self.channel(&from_chain, &args.channel).await?;
        if row.is_none() {
            let Some(name) = &args.register else {
                bail!("the receiving chain has no channel for chain {}: register it (--register <name> does, with the proof of its producers' descent)", hex(&from_chain));
            };
            self.register(name).await?;
            row = self.channel(&from_chain, &args.channel).await?;
        }
        let row = row.ok_or_else(|| anyhow!("the receiving chain has no such channel"))?;
        let channel: ChannelId = hash(&row["channel"], "channel")?;
        let changes = row["changes"].as_u64().unwrap_or(0);
        let sent: u64 = text(&self.from.query("relay", &format!("sent(toChain: \"{}\")", hex(&to_chain))).await?["sent"], "sent")?.parse()?;
        // WHICH NUMBERS THE RECEIVING CHAIN LACKS: any of them, in any
        // order. (At most 100 are named; the rest in later rounds.)
        let lacking = self.to.query("relay", &format!("notDelivered(channel: \"{}\", below: \"{sent}\")", hex(&channel))).await?;
        let lacking: Vec<u64> = lacking["notDelivered"].as_array().map(|seqs| seqs.iter().filter_map(|seq| seq.as_str()?.parse().ok()).collect()).unwrap_or_default();
        if lacking.is_empty() {
            return Ok((0, false));
        }

        // Their keys: computed, not looked for.
        let keys: Vec<String> = lacking.iter().take(20).map(|seq| format!("\"{}\"", hex(&message_key(&to_chain, *seq)))).collect();
        let proofs = self
            .from
            .query(
                "merkle",
                &format!(
                    "proofs(relay: \"relay\", keys: [{}], changesKnown: {changes}, checkpointsHeld: []) {{ found {{ key value }} proven {{ block checkpoint keys claim proof }} waiting {{ key why checkpoint }} }}",
                    keys.join(", ")
                ),
            )
            .await?;
        let proofs = &proofs["proofs"];
        let mut delivered = 0;
        let mut full = 0;
        for proven in proofs["proven"].as_array().cloned().unwrap_or_default() {
            let checkpoint = proven["checkpoint"].as_u64().unwrap_or(0) as u32;
            // NOT CARRIED BEFORE THE SENDING CHAIN SAYS IT IS IRREVERSIBLE.
            if irreversible < checkpoint {
                println!("block {}: its checkpoint {checkpoint} is not irreversible yet (the sending chain's irreversible block is {irreversible})", proven["block"]);
                continue;
            }
            // THE MESSAGES OF THIS BLOCK THE RECEIVING CHAIN LACKS, less
            // those whose service's inbox is full: asked before paying.
            let mut messages = Vec::new();
            let mut services = Vec::new();
            for key in proven["keys"].as_array().cloned().unwrap_or_default() {
                let found = proofs["found"].as_array().and_then(|found| found.iter().find(|event| event["key"] == key)).ok_or_else(|| anyhow!("the sending chain's node proved an event it did not give"))?;
                let message = bytes(&found["value"], "value")?;
                let Ok(read) = psio::from_pssz::<relay_core::Message>(&message) else {
                    println!("the sending chain's node gave bytes that are not a message: left out");
                    continue;
                };
                if !lacking.contains(&read.seq) {
                    continue;
                }
                let (waiting, limit) = self.inbox(&channel, read.toService).await?;
                // (Counting what this very delivery adds for the service.)
                let adding = services.iter().filter(|service| **service == read.toService).count() as u64;
                if waiting + adding >= limit {
                    println!("message {} for {}: the receiver's inbox is full: {waiting} waiting of limit {limit}", read.seq, read.toService);
                    full += 1;
                    continue;
                }
                services.push(read.toService);
                messages.push((read.seq, read.toService, Carried { key: bytes(&key, "key")?, message }));
            }
            if messages.is_empty() {
                continue;
            }
            let mut carried = Vec::new();
            let mut actions = Vec::new();
            let held = self.to.query("relay", &format!("hasCheckpoint(chain: \"{}\", number: {checkpoint}, channel: \"{}\")", hex(&from_chain), hex(&channel))).await?;
            if held["hasCheckpoint"] != true {
                let fetched = match self.from.query("merkle", &format!("checkpoint(number: {checkpoint}, changesKnown: {changes}) {{ claim proof }}")).await {
                    Ok(fetched) => fetched,
                    Err(why) => {
                        println!("checkpoint {checkpoint}: {why}");
                        continue;
                    }
                };
                let (claim, proof) = claim_and_proof(&fetched["checkpoint"])?;
                let RelayClaim::Checkpoint(of) = claim.clone() else {
                    bail!("the sending chain's node gave something that is not a checkpoint claim");
                };
                carried.push((claim, proof));
                actions.push(relay::Wrapper::pack_from(self.account).checkpoint(channel, of));
            }
            let (claim, proof) = claim_and_proof(&proven)?;
            let RelayClaim::Events(of) = claim.clone() else {
                bail!("the sending chain's node gave something that is not an events claim");
            };
            carried.push((claim, proof));
            actions.push(relay::Wrapper::pack_from(self.account).deliver(channel, of, messages.iter().map(|(_, _, message)| message.clone()).collect()));
            let trace = self.post(carried, actions).await?;
            // WHAT BECAME OF EACH: the chain's own answer, message by
            // message. A message that was left out is not done.
            let trace: psibase::TransactionTrace = serde_json::from_value(trace).context("the receiving chain's answer is not a trace")?;
            let outcomes = relay::outcome::of(&trace);
            if outcomes.len() != messages.len() {
                bail!("the receiving chain did not say what became of each message");
            }
            let mut count = 0;
            for ((seq, service, _), outcome) in messages.iter().zip(outcomes) {
                match outcome {
                    relay::outcome::DELIVERED => count += 1,
                    relay::outcome::ALREADY => {}
                    _ => {
                        let (waiting, limit) = self.inbox(&channel, *service).await?;
                        println!("message {seq} for {service}: the receiver's inbox is full: {waiting} waiting of limit {limit}");
                        full += 1;
                    }
                }
            }
            println!("delivered {count} message(s) of block {} under checkpoint {checkpoint}", proven["block"]);
            delivered += count;
        }
        if full > 0 && !args.once {
            println!("{full} message(s) wait for room in an inbox: trying again later");
        }
        for waiting in proofs["waiting"].as_array().cloned().unwrap_or_default() {
            println!("waiting: {} (checkpoint {})", waiting["why"].as_str().unwrap_or(""), waiting["checkpoint"]);
        }
        Ok((delivered, true))
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let mut builder = reqwest::Client::builder();
    if let Some(ca) = &args.ca {
        let pem = std::fs::read(ca).with_context(|| format!("cannot read {}", ca.display()))?;
        builder = builder.add_root_certificate(reqwest::Certificate::from_pem(&pem)?);
    }
    let client = builder.build()?;
    let carrier = Carrier {
        from: Node { root: args.from.clone(), client: client.clone() },
        to: Node { root: args.to.clone(), client },
        account: AccountNumber::from_exact(&args.account).map_err(|_| anyhow!("{} is not an account name", args.account))?,
        key: args.sign.as_deref().map(|key| psibase::load_private_key(key)).transpose().map_err(|why| anyhow!("the key cannot be read: {why}"))?,
    };
    loop {
        match carrier.round(&args).await {
            Ok((delivered, more)) => {
                if args.once && (delivered == 0 || !more) {
                    return Ok(());
                }
            }
            Err(why) if args.once => return Err(why),
            Err(why) => eprintln!("{why:#}"),
        }
        tokio::time::sleep(std::time::Duration::from_secs(args.every)).await;
    }
}
