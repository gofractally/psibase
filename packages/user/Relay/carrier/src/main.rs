//! THE CARRIER (gofractally/psibase#2448; the design book's
//! `services/relay.md`, "The carrier"): fetches the proofs of messages
//! from a node of the sending chain and has each received on the
//! receiving chain by the service it is for.
//!
//!     carry <url of the sending chain> <url of the receiving chain> --as <account>
//!
//! IT KEEPS NO STATE between runs. Each round it asks the sending chain
//! how many messages it has sent, and for each one not yet finished:
//! the message's record and its proof (`merkle+1`); on the receiving
//! chain, the channel the service it is for listens on and whether the
//! message is processed there (`relay+1`); and THE BODY, from the
//! service that sent it (`relayBody(toChain, seq)` of that service's own
//! query, which every sending service answers: relay has only the
//! body's hash). It then posts ONE ACTION OF THE RECEIVING SERVICE:
//! `receive(channel, checkpoint, events, record, body)`, the one shape
//! every receiving service has. Each claim travels three ways: its
//! 32-byte digest as a claim of the transaction, the claim itself as an
//! argument of that action, and the claim with its proof beside the
//! transaction, where a signature goes.
//!
//! NO ORDER: a message that cannot be carried (no body, no channel, not
//! final yet) holds back no other.
//!
//! EXPIRED MESSAGES. One that expired unaccepted, by the receiving
//! chain's clock, is voided with `--void` (relay's own action there,
//! which needs no body), and the notice it sends is carried home in the
//! same run: the sending service's `receive`, on the sending chain, as
//! the same account.
//!
//! IT IS NOT TRUSTED and trusts no node: whatever it is given is checked
//! on the receiving chain, and the body by the receiving service. A
//! proof is carried only once the sending chain's node says its
//! checkpoint block is irreversible.

use anyhow::{anyhow, bail, Context};
use clap::Parser;
use psibase::{AccountNumber, Action, ServiceWrapper, SignedTransaction, Tapos, TimePointSec, Transaction};
use relay_core::{hex, message_key, unhex, unhex32, ChainId, ClaimProof, Record, RelayClaim, RelayProof, Voided};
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
    /// The channel (hex) on the receiving chain to prove messages for. Without it: the one
    /// each message's service has declared there, else the one that chain endorsed for the
    /// sending chain
    #[arg(long)]
    channel: Option<String>,
    /// Void the messages that expired unaccepted on the receiving chain, and carry each
    /// notice home: there the same account (and key) posts on the sending chain
    #[arg(long)]
    void: bool,
    /// The first message number to look at
    #[arg(long, default_value_t = 0)]
    from_seq: u64,
    /// TO SHOW A REFUSAL, not to carry: `wrong-body` posts each receive with a byte added
    /// to the body, which the receiving service refuses; `void-early` posts a void of a
    /// message that has not expired, which relay refuses
    #[arg(long)]
    demonstrate: Option<String>,
    /// Register the sending chain on the receiving chain first, if it has no channel there,
    /// with the proof that its producers descend from its chain id, and prove what it calls
    /// itself in the same transaction. This is a decision to trust that chain's producers
    #[arg(long)]
    register: bool,
    /// Prove each message by its checkpoint only, and wait for it: one proof of signatures
    /// serves every message of the range. Without it a message whose checkpoint is not
    /// final yet is proven by its own block, as soon as the producers have committed it
    #[arg(long)]
    wait_checkpoint: bool,

    /// FOR MEASURING, not for carrying: a directory in which each relay claim of every
    /// transaction posted is left as the bytes its verify service is run with (the pssz of
    /// `verifySys`'s arguments: the transaction's hash, the claim, the claim proof), one
    /// file a claim, named by its kind and the action it is for
    #[arg(long)]
    save_claims: Option<std::path::PathBuf>,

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

/// One direction: messages from `from` to `to`.
struct Carrier<'a> {
    from: &'a Node,
    to: &'a Node,
    account: AccountNumber,
    key: Option<std::sync::Arc<dyn psibase::Signer>>,
    /// Where each relay claim posted is left as its verify service's arguments.
    save_claims: Option<std::path::PathBuf>,
    /// The (service, channel) it has already said its choice of.
    said: std::cell::RefCell<Vec<(AccountNumber, [u8; 32])>>,
}

/// What a round did.
#[derive(Default)]
struct Round {
    received: usize,
    voided: usize,
    /// Numbers that need no more looking at: processed, or past voiding.
    finished: Vec<u64>,
    /// Something may be carried later.
    more: bool,
}

impl Carrier<'_> {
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
        if let Some(dir) = &self.save_claims {
            let hash = psibase::sha256(&packed);
            let action = trx.actions.last().map(|action| action.method.to_string()).unwrap_or_default();
            for (at, (claim, _)) in proofs.iter().enumerate() {
                let kind = match claim {
                    RelayClaim::Checkpoint(_) => "checkpoint",
                    RelayClaim::Events(_) => "events",
                    RelayClaim::Descent(_) => "descent",
                    RelayClaim::Block(_) => "block",
                    RelayClaim::BlockEvents(_) => "block-events",
                };
                let bytes = psio::to_pssz(&psibase::VerifyArgs { transactionHash: hash, claim: trx.claims[at].clone(), proof: carried[at].clone() });
                let number = std::fs::read_dir(dir).map(|entries| entries.count()).unwrap_or(0);
                std::fs::write(dir.join(format!("{number:03}-{kind}-for-{action}.verify-args")), bytes)?;
            }
        }
        let signed = SignedTransaction { transaction: psio::pssz::Nested::unchecked(packed), proofs: carried.into_iter().map(Into::into).collect(), subjectiveData: None };
        self.to.push(&signed).await
    }

    /// REGISTERS THE SENDING CHAIN on the receiving chain, with the proof
    /// of descent its node gives, AND PROVES WHAT IT CALLS ITSELF in the
    /// same transaction: the name event of its Branding service, if one
    /// can be proven on the new channel. A channel is never named by
    /// whoever registers it.
    async fn register(&self) -> anyhow::Result<()> {
        let descent = self.from.query("merkle", "descent { claim proof }").await.context("the sending chain's node does not give the proof that its producers descend from its chain id")?;
        let (claim, proof) = claim_and_proof(&descent["descent"])?;
        let RelayClaim::Descent(descent) = claim.clone() else {
            bail!("the sending chain's node gave something that is not a descent claim");
        };
        let channel = relay_core::channel_id(&descent.chain, &descent.consensus);
        let mut carried = vec![(claim, proof)];
        let mut actions = vec![relay::Wrapper::pack_from(self.account).register(descent.chain, descent.clone())];
        let named = match self.name(channel, descent.changes).await {
            Ok(Some((name, pieces, action))) => {
                carried.extend(pieces);
                actions.push(action);
                Some(name)
            }
            Ok(None) => None,
            Err(why) => {
                println!("the name of chain {}: {why:#}", hex(&descent.chain));
                None
            }
        };
        self.post(carried, actions).await?;
        match named {
            Some(name) => println!("registered chain {} as channel {}; it calls itself {name}", hex(&descent.chain), hex(&channel)),
            None => println!(
                "registered chain {} as channel {}, UNNAMED: no name of that chain can be proven on the channel yet (its branding service emits one when its name is set, and on `publishName`)",
                hex(&descent.chain),
                hex(&channel)
            ),
        }
        Ok(())
    }

    /// What the sending chain calls itself, as `relay.setName` takes it on
    /// `channel`: the name, the claims with their proofs, the action.
    /// Nothing: its Branding service has emitted no name that is proven
    /// and final yet. `changes`: the changes of producers the channel has
    /// followed.
    async fn name(&self, channel: [u8; 32], changes: u32) -> anyhow::Result<Option<(String, Vec<(RelayClaim, RelayProof)>, Action)>> {
        let key = hex(relay_core::NAME_KEY);
        let reply = self
            .from
            .query("merkle", &format!("identity {{ irreversible }} proofs(relay: \"branding\", keys: [\"{key}\"], changesKnown: {changes}, checkpointsHeld: []) {{ found {{ key value }} proven {{ checkpoint keys claim proof }} }}"))
            .await?;
        let irreversible = reply["identity"]["irreversible"].as_u64().unwrap_or(0) as u32;
        let (Some(found), Some(proven)) = (reply["proofs"]["found"].get(0), reply["proofs"]["proven"].get(0)) else {
            return Ok(None);
        };
        let event = psio::from_pssz::<relay_core::NameEvent>(&bytes(&found["value"], "value")?).map_err(|_| anyhow!("the sending chain's node gave bytes that are not a name event"))?;
        let (claim, proof) = claim_and_proof(proven)?;
        let RelayClaim::Events(events) = claim.clone() else {
            bail!("the sending chain's node gave something that is not an events claim");
        };
        if irreversible < events.checkpoint || !events.leaves.contains(&relay_core::name_leaf(&event)) {
            return Ok(None);
        }
        let fetched = self.from.query("merkle", &format!("checkpoint(number: {}, changesKnown: {changes}) {{ claim proof }}", events.checkpoint)).await?;
        let (checkpoint_claim, checkpoint_proof) = claim_and_proof(&fetched["checkpoint"])?;
        let RelayClaim::Checkpoint(of) = checkpoint_claim.clone() else {
            bail!("the sending chain's node gave something that is not a checkpoint claim");
        };
        let action = relay::Wrapper::pack_from(self.account).setName(channel, Some(of), events, event.serial, event.time, event.name.clone());
        Ok(Some((event.name, vec![(checkpoint_claim, checkpoint_proof), (claim, proof)], action)))
    }

    /// THE BODY OF A MESSAGE. From the service that sent it, by the
    /// query every sending service answers. A notice's body is nobody's
    /// to keep: it is rebuilt from what the voiding chain's relay says
    /// it voided, and is the one that has the record's hash.
    async fn body(&self, record: &Record) -> anyhow::Result<Option<Vec<u8>>> {
        if record.fromService == relay::SERVICE {
            let voided = self.from.query("relay", &format!("voided(chain: \"{}\") {{ seq bodyHash }}", hex(&record.toChain))).await?;
            for row in voided["voided"].as_array().cloned().unwrap_or_default() {
                let (Some(seq), Some(body_hash)) = (row["seq"].as_str().and_then(|n| n.parse().ok()), row["bodyHash"].as_str().and_then(unhex32)) else { continue };
                let body = Voided { seq, bodyHash: body_hash }.body();
                if psibase::sha256(&body) == record.bodyHash {
                    return Ok(Some(body));
                }
            }
            return Ok(None);
        }
        let reply = self.from.query(&record.fromService.to_string(), &format!("relayBody(toChain: \"{}\", seq: \"{}\")", hex(&record.toChain), record.seq)).await;
        let body = match reply {
            Ok(reply) => reply["relayBody"].as_str().and_then(unhex),
            Err(why) => {
                println!("message {}: the sending service {} does not answer relayBody: {why:#}", record.seq, record.fromService);
                None
            }
        };
        // What does not have the record's hash is not the body, whoever
        // gave it: the receiving service would refuse it.
        Ok(body.filter(|body| psibase::sha256(body) == record.bodyHash))
    }

    /// One round over the numbers from `first` that are not in `skip`.
    async fn round(&self, args: &Args, first: u64, skip: &[u64], notices_only: bool) -> anyhow::Result<Round> {
        let mut round = Round::default();
        let identity = self.from.query("merkle", "identity { chain irreversible }").await?;
        let from_chain: ChainId = hash(&identity["identity"]["chain"], "chain id")?;
        let irreversible = identity["identity"]["irreversible"].as_u64().unwrap_or(0) as u32;
        let to_chain: ChainId = hash(&self.to.query("relay", "chainId").await?["chainId"], "chain id")?;
        let sent: u64 = text(&self.from.query("relay", &format!("sent(toChain: \"{}\")", hex(&to_chain))).await?["sent"], "sent")?.parse()?;
        let times = self.to.query("relay", "times { now voidWindow }").await?;
        let now: i64 = text(&times["times"]["now"], "now")?.parse()?;
        let window = times["times"]["voidWindow"].as_i64().unwrap_or(0);

        // The receiving chain's channels for the sending chain.
        let mut channels = self.to.query("relay", "chains { channel chain changes }").await?;
        let of_chain = |channels: &Value| channels["chains"].as_array().map(|rows| rows.iter().filter(|row| row["chain"] == hex(&from_chain)).cloned().collect::<Vec<_>>()).unwrap_or_default();
        if of_chain(&channels).is_empty() {
            if !args.register {
                bail!("the receiving chain has no channel for chain {}: register it (--register does, with the proof of its producers' descent)", hex(&from_chain));
            }
            self.register().await?;
            channels = self.to.query("relay", "chains { channel chain changes }").await?;
        }

        let pending: Vec<u64> = (first..sent).filter(|seq| !skip.contains(seq)).take(20).collect();
        if pending.is_empty() {
            return Ok(round);
        }
        // Their keys: computed, not looked for.
        let keys: Vec<String> = pending.iter().map(|seq| format!("\"{}\"", hex(&message_key(&to_chain, *seq)))).collect();
        let proofs = self.from.query("merkle", &format!("proofs(relay: \"relay\", keys: [{}], changesKnown: 0, checkpointsHeld: []) {{ found {{ key value }} proven {{ block checkpoint keys claim proof }} waiting {{ key why checkpoint }} }} recent: blockProofs(relay: \"relay\", keys: [{0}], changesKnown: 0, blocksHeld: []) {{ found {{ key value }} }}", keys.join(", "))).await?;
        // (A message is among `proofs`' only once its checkpoint block is
        // made; before that it is found by its own block.)
        let recent = &proofs["recent"];
        let proofs = &proofs["proofs"];
        for seq in pending {
            let key = hex(&message_key(&to_chain, seq));
            let Some(found) = [proofs, recent].into_iter().find_map(|answer| answer["found"].as_array().and_then(|found| found.iter().find(|event| event["key"] == key))) else { continue };
            let Ok(record) = psio::from_pssz::<Record>(&bytes(&found["value"], "value")?) else {
                println!("message {seq}: the sending chain's node gave bytes that are not a record");
                continue;
            };
            if record.fromChain != from_chain || record.toChain != to_chain || record.seq != seq {
                println!("message {seq}: the sending chain's node gave another message's record");
                continue;
            }
            let notice = record.fromService == relay::SERVICE;
            if notices_only && !notice {
                continue;
            }
            // THE CHANNEL THE PROOF IS MADE FOR: the one named; else the one
            // its service has declared; else the one the receiving chain
            // endorsed. A proof needs no declaration: a receiving service
            // may declare its channel in the very action that accepts, so
            // a first message to it is carried like any other. (The
            // chain refuses an accept on any channel but the declared
            // one, and a void where none is declared.)
            let service = record.toService;
            let asked = self.to.query("relay", &format!("listening(service: \"{service}\", chain: \"{0}\") endorsed(chain: \"{0}\")", hex(&from_chain))).await?;
            let named = match &args.channel {
                Some(named) => Some(unhex32(named).ok_or_else(|| anyhow!("--channel is 64 hex digits"))?),
                None => None,
            };
            let (declared, endorsed) = (asked["listening"].as_str().and_then(unhex32), asked["endorsed"].as_str().and_then(unhex32));
            let Some(channel) = relay_core::channel_to_prove_for(named, declared, endorsed) else {
                println!("message {seq} for {service}: {service} has declared no channel for that chain on the receiving chain, that chain has endorsed none, and none was named (--channel)");
                round.more = true;
                continue;
            };
            if !of_chain(&channels).iter().any(|row| row["channel"] == hex(&channel)) {
                bail!("{} is not a channel of the sending chain on the receiving chain", hex(&channel));
            }
            // WHICH CHANNEL, AND WHY: said once for each service.
            if !self.said.borrow().contains(&(service, channel)) {
                let why = if named.is_some() {
                    "named with --channel"
                } else if declared == Some(channel) {
                    "the one that service declared"
                } else {
                    "the one the receiving chain endorsed (that service has declared none)"
                };
                println!("messages for {service} are proven for channel {}: {why}", hex(&channel));
                self.said.borrow_mut().push((service, channel));
            }
            let held = self.to.query("relay", &format!("processed(channel: \"{}\", seq: \"{seq}\", expires: \"{}\") {{ processed voided }}", hex(&channel), record.expires)).await?;
            if held["processed"]["processed"] == true || held["processed"]["voided"] == true {
                round.finished.push(seq);
                continue;
            }
            if now >= record.expires + window {
                println!("message {seq} for {service}: it expired and the time to void it has passed: it is neither received nor voided");
                round.finished.push(seq);
                continue;
            }
            let early = args.demonstrate.as_deref() == Some("void-early") && !notice;
            let expired = now >= record.expires || early;
            if expired && notice {
                println!("notice {seq} for {service}: it expired before it was carried; relay.notify on the sending chain sends it again");
                round.finished.push(seq);
                continue;
            }
            if expired && !args.void && !early {
                println!("message {seq} for {service}: it expired unaccepted; --void voids it and carries the notice to its sender");
                continue;
            }
            // BY ITS CHECKPOINT, once that is final on the sending chain:
            // one proof of signatures for the whole range. UNTIL THEN BY
            // ITS OWN BLOCK, as soon as the producers have committed it
            // (RECENT-PROOF.md), unless told to wait.
            let changes = of_chain(&channels).iter().find(|row| row["channel"] == hex(&channel)).and_then(|row| row["changes"].as_u64()).unwrap_or(0);
            let ready = proofs["proven"]
                .as_array()
                .and_then(|proven| proven.iter().find(|proven| proven["keys"].as_array().is_some_and(|keys| keys.iter().any(|of| *of == key))))
                .filter(|proven| irreversible >= proven["checkpoint"].as_u64().unwrap_or(u64::MAX) as u32);
            let mut carried = Vec::new();
            let mut checkpoint_claim = None;
            let events;
            if let Some(proven) = ready {
                let checkpoint = proven["checkpoint"].as_u64().unwrap_or(0) as u32;
                let (claim, proof) = claim_and_proof(proven)?;
                let RelayClaim::Events(of) = claim.clone() else {
                    bail!("the sending chain's node gave something that is not an events claim");
                };
                events = of;
                let has = self.to.query("relay", &format!("hasCheckpoint(chain: \"{}\", number: {checkpoint}, channel: \"{}\")", hex(&from_chain), hex(&channel))).await?;
                if has["hasCheckpoint"] != true {
                    let fetched = match self.from.query("merkle", &format!("checkpoint(number: {checkpoint}, changesKnown: {changes}) {{ claim proof }}")).await {
                        Ok(fetched) => fetched,
                        Err(why) => {
                            println!("message {seq} for {service}: checkpoint {checkpoint}: {why:#}");
                            round.more = true;
                            continue;
                        }
                    };
                    let (claim, proof) = claim_and_proof(&fetched["checkpoint"])?;
                    let RelayClaim::Checkpoint(of) = claim.clone() else {
                        bail!("the sending chain's node gave something that is not a checkpoint claim");
                    };
                    checkpoint_claim = Some(of);
                    carried.push((claim, proof));
                }
                carried.push((claim, proof));
            } else if args.wait_checkpoint {
                println!("message {seq} for {service}: its checkpoint is not final yet (waiting for it: --wait-checkpoint)");
                round.more = true;
                continue;
            } else {
                // The message's own block.
                let fetched = self
                    .from
                    .query("merkle", &format!("blockProofs(relay: \"relay\", keys: [\"{key_hex}\"], changesKnown: {changes}, blocksHeld: []) {{ proven {{ block claim proof }} waiting {{ why }} checkpoints {{ claim proof }} checkpointsWaiting {{ why }} }}", key_hex = key))
                    .await?;
                let by = &fetched["blockProofs"];
                let Some(proven) = by["proven"].get(0) else {
                    println!("message {seq} for {service}: not provable by its block: {}", by["waiting"][0]["why"].as_str().unwrap_or("the sending chain's node does not say why"));
                    round.more = true;
                    continue;
                };
                let block = proven["block"].as_u64().unwrap_or(0) as u32;
                let (claim, proof) = claim_and_proof(proven)?;
                let RelayClaim::BlockEvents(of) = claim.clone() else {
                    bail!("the sending chain's node gave something that is not a claim of one block's events");
                };
                events = of;
                let has = self.to.query("relay", &format!("hasBlockRoot(chain: \"{}\", number: {block}, channel: \"{}\")", hex(&from_chain), hex(&channel))).await?;
                if has["hasBlockRoot"] != true {
                    let Some(of_block) = by["checkpoints"].get(0) else {
                        println!("message {seq} for {service}: its block {block}: {}", by["checkpointsWaiting"][0]["why"].as_str().unwrap_or("the sending chain's node does not say why"));
                        round.more = true;
                        continue;
                    };
                    let (claim, proof) = claim_and_proof(of_block)?;
                    let RelayClaim::Block(of) = claim.clone() else {
                        bail!("the sending chain's node gave something that is not a block claim");
                    };
                    checkpoint_claim = Some(of);
                    carried.push((claim, proof));
                }
                carried.push((claim, proof));
                println!("message {seq} for {service}: proven by its own block {block} (its checkpoint is not final yet)");
            }

            if expired {
                // A VOID: relay's own action; no body.
                let action = relay::Wrapper::pack_from(self.account).void(channel, checkpoint_claim, events, record.clone());
                match self.post(carried, vec![action]).await {
                    Ok(_) => {
                        println!("voided message {seq} for {service}: its sender {} is sent a notice", record.fromService);
                        round.voided += 1;
                        round.finished.push(seq);
                    }
                    Err(why) => println!("message {seq} for {service}: not voided: {why:#}"),
                }
                continue;
            }
            // A RECEIVE: the service's own action, with the body.
            let Some(mut body) = self.body(&record).await? else {
                println!("message {seq} for {service}: no body with the record's hash is to be had from its sender {}: it cannot be received until there is", record.fromService);
                round.more = true;
                continue;
            };
            if args.demonstrate.as_deref() == Some("wrong-body") {
                body.push(0);
            }
            let action = Action {
                sender: self.account,
                service,
                method: psibase::MethodNumber::from("receive"),
                rawData: psio::to_pssz(&(channel, checkpoint_claim, events, record.clone(), body)).into(),
            };
            match self.post(carried, vec![action]).await {
                Ok(_) => {
                    println!("{} {seq} received by {service}", if notice { "notice" } else { "message" });
                    round.received += 1;
                    round.finished.push(seq);
                }
                Err(why) => {
                    println!("message {seq} for {service}: not received: {why:#}");
                    round.more = true;
                }
            }
        }
        Ok(round)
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
    let (from, to) = (Node { root: args.from.clone(), client: client.clone() }, Node { root: args.to.clone(), client });
    let account = AccountNumber::from_exact(&args.account).map_err(|_| anyhow!("{} is not an account name", args.account))?;
    let key: Option<std::sync::Arc<dyn psibase::Signer>> = args.sign.as_deref().map(|key| psibase::load_private_key(key)).transpose().map_err(|why| anyhow!("the key cannot be read: {why}"))?;
    if let Some(dir) = &args.save_claims {
        std::fs::create_dir_all(dir)?;
    }
    let forward = Carrier { from: &from, to: &to, account, key: key.clone(), save_claims: args.save_claims.clone(), said: Default::default() };
    // The way home, for the notices of what this run voids.
    let home = Carrier { from: &to, to: &from, account, key, save_claims: args.save_claims.clone(), said: Default::default() };
    let (mut finished, mut finished_home): (Vec<u64>, Vec<u64>) = (Vec::new(), Vec::new());
    if args.void {
        println!("(voiding and receiving are posted by the account {account} on the receiving chain, and the notices by {account} on the sending chain: an account that has none there cannot do this itself; anyone who has may, since a void is not the receiver's to refuse.)");
    }
    loop {
        let mut again = false;
        match forward.round(&args, args.from_seq, &finished, false).await {
            Ok(round) => {
                again = round.received + round.voided > 0 || !round.finished.is_empty();
                finished.extend(round.finished);
                // A NOTICE HOME for each void, once the voiding chain has
                // made its checkpoint: tried each round until carried.
                if args.void {
                    match home.round(&args, 0, &finished_home, true).await {
                        Ok(round) => {
                            again |= round.received > 0 || round.more;
                            finished_home.extend(round.finished);
                        }
                        Err(why) => eprintln!("the way home: {why:#}"),
                    }
                }
                if args.once && !again {
                    return Ok(());
                }
            }
            Err(why) if args.once => return Err(why),
            Err(why) => eprintln!("{why:#}"),
        }
        if !again {
            tokio::time::sleep(std::time::Duration::from_secs(args.every)).await;
        }
    }
}
