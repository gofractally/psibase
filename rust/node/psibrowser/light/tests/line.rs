//! A BLOCK IS PROVEN UNDER THE CONSENSUS OF ITS OWN TIME (`chain::Line`).
//!
//! A site is published at block N; later the chain's consensus changes:
//! the code of a verify service no producer's key names (what
//! reinstalling a package with one does: the producers stay), or the
//! producers themselves. The site at N must go on proving: to a client
//! that was there before the change and followed it, to one that starts
//! from the chain id after it, and to one started again from what it
//! kept. And an era vouches for the blocks of its own time only: N
//! offered under the later consensus is refused, and so is a block made
//! after the change by the producers of before it.
//!
//! Each case runs on a crash-tolerant chain (a leader's signed word) and
//! on a BFT chain (the producers' commits), against a provider that
//! answers as the `merkle` query service does: it proves a block forward
//! from the consensus the asker says it knows, and refuses one from
//! before it (`packages/user/Merkle/query-service/src/lib.rs`).
//!
//! The chains are made here, with keys of the test's own.

use k256::ecdsa::signature::hazmat::PrehashSigner;
use psibase::{AccountNumber, BftConsensus, BlockHeader, CftConsensus, Checksum256, Claim, Consensus, ConsensusData, JointConsensus, PendingConsensus, Producer};
use psibrowser_light::chain::{self, LeaderProof, Line};
use psibrowser_light::provider::Provider;
use psibrowser_light::serve::{Config, Light};
use relay_core::{BlockConfirm, BlockProof, CheckpointClaim, DescentClaim, DescentProof, EventPath, EventsClaim, EventsProof, ProducerChange, ProducerConfirm, RelayClaim, RelayProof};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const K1_COMPRESSED: &[u8] = &[0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00];

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn key(seed: u8) -> k256::ecdsa::SigningKey {
    k256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap()
}

fn claim_of(seed: u8) -> Claim {
    let mut raw = K1_COMPRESSED.to_vec();
    raw.extend_from_slice(&key(seed).verifying_key().to_sec1_bytes());
    Claim { service: account("verify-k1"), rawData: raw }
}

fn sign(seed: u8, hash: &Checksum256) -> Vec<u8> {
    let signature: k256::ecdsa::Signature = key(seed).sign_prehash(hash).unwrap();
    signature.normalize_s().unwrap_or(signature).to_bytes().to_vec()
}

fn state(joint: &JointConsensus) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(joint))
}

fn alone(consensus: &Consensus) -> JointConsensus {
    JointConsensus { current: consensus.clone(), next: None }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Crash-tolerant: a block is final by a leader's signed word.
    Cft,
    /// A block is final by the producers' commits.
    Bft,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Change {
    /// The code of `verify-rly` is set anew: the producers stay.
    VerifyServiceCode,
    /// Other producers take office.
    Producers,
}

/// A consensus: its producers (name, key seed), and the code of the
/// verify services the chain has. No producer's key names `verify-rly`.
fn consensus(kind: Kind, producers: &[(&str, u8)], relay_code: u8) -> Consensus {
    let producers: Vec<Producer> = producers.iter().map(|(name, seed)| Producer { name: account(name), auth: claim_of(*seed), finality: None }).collect();
    let data = match kind {
        Kind::Cft => ConsensusData::CftConsensus(CftConsensus { producers }),
        Kind::Bft => ConsensusData::BftConsensus(BftConsensus { producers }),
    };
    let service = |name: &str, code: u8| psibase::BlockHeaderAuthAccount { codeNum: account(name), codeHash: [code; 32], vmType: 0, vmVersion: 0 };
    Consensus { data, services: vec![service("verify-k1", 3), service("verify-rly", relay_code)], ..Default::default() }
}

/// The block the two changes of a case end at, and where things are.
const FIRST: u32 = 2;
const APP: u32 = 4; // the site of `app` is set
const TWO: u32 = 5; // the site of `two` is set
const STARTED: u32 = 7; // the header that announces the new consensus
const ENDED: u32 = 8; // the last block of the change
const LATE: u32 = 10; // the site of `late` is set, after the change
const HEAD: u32 = 12;
/// What the provider has before the change.
const HEAD_BEFORE: u32 = 6;

/// A chain made by the test: blocks 2 to 12, with one change of consensus.
struct Made {
    kind: Kind,
    eras: [Consensus; 2],
    /// The key seed of each producer.
    seeds: Vec<(AccountNumber, u8)>,
    headers: Vec<BlockHeader>,
    /// The one event of a block: the account whose site it sets, and the event's value.
    events: Vec<(u32, &'static str, Vec<u8>)>,
}

fn site_value(name: &str, folder: u8) -> Vec<u8> {
    let mut value = chain::account_key(name).unwrap();
    value.extend_from_slice(&[folder; 32]);
    value
}

fn leaf(name: &str, value: &[u8]) -> Checksum256 {
    merkle_core::leaf_hash(&merkle_core::Leaf { emitter: account("ipfs"), key: chain::account_key(name).unwrap(), value: value.to_vec() })
}

fn event_root(name: &str, value: &[u8]) -> Checksum256 {
    merkle_core::partition_root(1, merkle_core::root(&[leaf(name, value)]))
}

impl Made {
    fn new(kind: Kind, change: Change) -> Made {
        let before: &[(&str, u8)] = match kind {
            Kind::Cft => &[("a", 1)],
            Kind::Bft => &[("a", 1), ("b", 2), ("c", 3), ("d", 4)],
        };
        let after: &[(&str, u8)] = match (kind, change) {
            (_, Change::VerifyServiceCode) => before,
            (Kind::Cft, Change::Producers) => &[("b", 2)],
            (Kind::Bft, Change::Producers) => &[("b", 2), ("c", 3), ("d", 4), ("e", 5)],
        };
        let relay_code_after = if change == Change::VerifyServiceCode { 8 } else { 7 };
        let eras = [consensus(kind, before, 7), consensus(kind, after, relay_code_after)];
        assert_ne!(relay_core::settled(&eras[0]), relay_core::settled(&eras[1]));
        let seeds = before.iter().chain(after).map(|(name, seed)| (account(name), *seed)).collect();
        let events = vec![(APP, "app", site_value("app", 0xa1)), (TWO, "two", site_value("two", 0xa2)), (LATE, "late", site_value("late", 0xa3))];
        let mut made = Made { kind, eras, seeds, headers: Vec::new(), events };
        for number in FIRST..=HEAD {
            let header = made.make(number, None);
            made.headers.push(header);
        }
        made
    }

    /// The consensus block `number`'s header names (as the door's `Line::at`), and how many changes had ended before it.
    fn at(&self, number: u32) -> (JointConsensus, usize) {
        if number == FIRST {
            return (JointConsensus { current: Consensus::default(), next: Some(PendingConsensus { consensus: self.eras[0].clone(), blockNum: FIRST }) }, 0);
        }
        if (STARTED..=ENDED).contains(&number) {
            return (JointConsensus { current: self.eras[0].clone(), next: Some(PendingConsensus { consensus: self.eras[1].clone(), blockNum: STARTED }) }, 0);
        }
        let ended = usize::from(number > ENDED);
        (alone(&self.eras[ended]), ended)
    }

    /// Block `number` as the chain has it; `forged`: as (the consensus it claims to be under, its producer) would have it.
    fn make(&self, number: u32, forged: Option<(&Consensus, &str)>) -> BlockHeader {
        let (joint, _) = self.at(number);
        let producer = match forged {
            Some((_, producer)) => account(producer),
            None => joint.current.data.producers().first().map_or(account("a"), |producer| producer.name),
        };
        BlockHeader {
            previous: if number == FIRST { [0; 32] } else { self.id(number - 1) },
            blockNum: number,
            producer,
            term: 1,
            commitNum: if number == FIRST { FIRST } else if number == ENDED { STARTED } else { number },
            consensusState: forged.map_or(state(&joint), |(consensus, _)| state(&alone(consensus))),
            eventMerkleRoot: self.events.iter().find(|(block, _, _)| *block == number).map_or([0; 32], |(_, name, value)| event_root(name, value)),
            newConsensus: match number {
                FIRST => Some(self.eras[0].clone()),
                STARTED => Some(self.eras[1].clone()),
                _ => None,
            },
            ..Default::default()
        }
    }

    fn header(&self, number: u32) -> &BlockHeader {
        &self.headers[(number - FIRST) as usize]
    }

    fn id(&self, number: u32) -> Checksum256 {
        psibase::block_id(self.header(number))
    }

    fn chain(&self) -> Checksum256 {
        self.id(FIRST)
    }

    fn seed(&self, producer: AccountNumber) -> u8 {
        self.seeds.iter().find(|(name, _)| *name == producer).unwrap().1
    }

    /// The commits of a set for a block id: every producer's, in order of account.
    fn commits(&self, set: &Consensus, id: &Checksum256) -> Vec<ProducerConfirm> {
        let mut producers: Vec<&Producer> = set.data.producers().iter().collect();
        producers.sort_by_key(|producer| producer.name.value);
        producers.iter().map(|producer| ProducerConfirm { producer: producer.name, signature: sign(self.seed(producer.name), &relay_core::commit_signing_hash(id, producer.name, &producer.auth)) }).collect()
    }

    fn confirm(&self, header: &BlockHeader, joint: &JointConsensus) -> BlockConfirm {
        let id = psibase::block_id(header);
        BlockConfirm { blockNum: header.blockNum, commits: self.commits(&joint.current, &id), nextCommits: joint.next.as_ref().map(|next| self.commits(&next.consensus, &id)), aggregate: None, nextAggregate: None }
    }

    /// The change, proven by the set before it.
    fn change(&self) -> ProducerChange {
        let (started, ended) = (psio::to_pssz(self.header(STARTED)), psio::to_pssz(self.header(ENDED)));
        match self.kind {
            Kind::Cft => ProducerChange { started, committed: Vec::new(), ended, confirm: None, signature: Some(sign(self.seed(self.header(ENDED).producer), &relay_core::block_signing_hash(&self.id(ENDED)))), finality: None },
            Kind::Bft => ProducerChange { committed: started.clone(), started, ended, confirm: Some(self.confirm(self.header(STARTED), &self.at(STARTED).0)), signature: None, finality: None },
        }
    }

    /// The descent a provider gives when the chain's head is `head`.
    fn descent(&self, head: u32) -> (Vec<u8>, Vec<u8>) {
        let changes = if head > ENDED { vec![self.change()] } else { Vec::new() };
        let last = &self.eras[changes.len()];
        let claim = DescentClaim {
            chain: self.chain(),
            consensus: relay_core::settled(last),
            changes: changes.len() as u32,
            anyOneProducer: self.kind == Kind::Cft,
            verifiers: relay_core::key_services(last).unwrap().into_iter().map(|(service, code)| relay_core::Verifier { service, codeHash: code }).collect(),
        };
        (psio::to_pssz(&RelayClaim::Descent(claim)), psio::to_pssz(&RelayProof::Descent(DescentProof { first: psio::to_pssz(self.header(FIRST)), changes })))
    }

    /// THE DOOR'S ANSWER that block `number` is final, to an asker that
    /// has followed `known` changes: forward from there, and refused if
    /// the block is from before a change the asker followed.
    fn proven(&self, number: u32, known: usize) -> Result<(Vec<u8>, Vec<u8>), String> {
        let header = self.header(number);
        let (joint, ended) = self.at(number);
        if known > ended {
            return Err("that block is before a change of producers the asker has already followed".into());
        }
        let changes: Vec<ProducerChange> = if known < ended { vec![self.change()] } else { Vec::new() };
        let claim = CheckpointClaim { chain: self.chain(), fromConsensus: relay_core::settled(&self.eras[known]), toConsensus: relay_core::settled(&joint.current), changes: changes.len() as u32, checkpoint: number, rangeRoot: header.eventMerkleRoot };
        let from = if changes.is_empty() { None } else { Some(psio::to_pssz(&alone(&self.eras[known]))) };
        Ok((psio::to_pssz(&RelayClaim::Block(claim)), self.proof(header, &joint, from, changes)))
    }

    fn proof(&self, header: &BlockHeader, joint: &JointConsensus, from: Option<Vec<u8>>, changes: Vec<ProducerChange>) -> Vec<u8> {
        let (consensus, headers) = (psio::to_pssz(joint), vec![psio::to_pssz(header)]);
        match self.kind {
            Kind::Cft => psio::to_pssz(&LeaderProof { changes, from, consensus, headers, signature: sign(self.seed(header.producer), &relay_core::block_signing_hash(&psibase::block_id(header))) }),
            Kind::Bft => psio::to_pssz(&RelayProof::Block(BlockProof { from, changes, consensus, headers, confirm: self.confirm(header, joint) })),
        }
    }

    /// A LIE: block `number` as the producers of era `era` would have
    /// made it, truly signed by them, claimed under that era alone.
    fn forged(&self, number: u32, era: usize) -> (Vec<u8>, Vec<u8>) {
        let set = &self.eras[era];
        let producer = set.data.producers()[0].name.to_string();
        let header = self.make(number, Some((set, &producer)));
        let claim = CheckpointClaim { chain: self.chain(), fromConsensus: relay_core::settled(set), toConsensus: relay_core::settled(set), changes: 0, checkpoint: number, rangeRoot: header.eventMerkleRoot };
        (psio::to_pssz(&RelayClaim::Block(claim)), self.proof(&header, &alone(set), None, Vec::new()))
    }

    /// That the one event of `block` is under its event root.
    fn event(&self, block: u32) -> (Vec<u8>, Vec<u8>) {
        let (_, name, value) = self.events.iter().find(|(at, _, _)| *at == block).unwrap();
        let hashes = [leaf(name, value)];
        let root = event_root(name, value);
        let claim = EventsClaim { chain: self.chain(), checkpoint: block, rangeRoot: root, leaves: hashes.to_vec() };
        let proof = EventsProof { block, siblings: Vec::new(), partitionRoots: vec![root], paths: vec![EventPath { event: 0, partition: 0, count: 1, siblings: merkle_core::path(&hashes, 0).unwrap() }] };
        (psio::to_pssz(&RelayClaim::BlockEvents(claim)), psio::to_pssz(&RelayProof::Events(proof)))
    }

    /// The check of one answer, as the client makes it.
    fn check(&self, line: &Line, (claim, proof): &(Vec<u8>, Vec<u8>)) -> Result<(chain::Final, Line), psibrowser_light::Refused> {
        match self.kind {
            Kind::Cft => chain::leader_final_block(&self.chain(), line, None, claim, proof).map(|(block, line, _)| (block, line)),
            Kind::Bft => chain::final_block(&self.chain(), line, claim, proof),
        }
    }
}

// ---- the provider ----

/// What a provider does besides answering as the door does.
#[derive(Clone, Copy, PartialEq)]
enum Lie {
    None,
    /// A block from before the change is offered as the producers of
    /// after it would have made it.
    LaterConsensus,
    /// It has no account of the chain's producers to give (`descent`).
    NoDescent,
}

struct Door {
    made: Made,
    /// The chain's head, as this provider has it.
    head: AtomicU32,
    /// Every `changesKnown` a block proof was asked with: (block, known).
    asked: Mutex<Vec<(u32, u32)>>,
}

fn number_after(text: &str, name: &str) -> Option<u32> {
    let rest = &text[text.find(name)? + name.len()..];
    rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()
}

fn hex(bytes: &[u8]) -> String {
    psibrowser_light::hex(bytes)
}

fn pair((claim, proof): &(Vec<u8>, Vec<u8>)) -> serde_json::Value {
    serde_json::json!({ "claim": hex(claim), "proof": hex(proof) })
}

impl Door {
    fn answer(&self, lie: Lie, asked: &str) -> serde_json::Value {
        let made = &self.made;
        let head = self.head.load(Ordering::SeqCst);
        let refuse = |why: &str| serde_json::json!({ "data": null, "errors": [{ "message": why }] });
        let block_final = |number: u32, known: u32| -> Result<(Vec<u8>, Vec<u8>), String> {
            self.asked.lock().unwrap().push((number, known));
            if number > head {
                return Err("this node has no such block".into());
            }
            if lie == Lie::LaterConsensus && number < STARTED {
                return Ok(made.forged(number, 1));
            }
            made.proven(number, known as usize)
        };
        if asked.contains("identity") {
            return serde_json::json!({ "data": { "identity": { "chain": hex(&made.chain()), "head": head, "irreversible": head, "range": 64, "bft": made.kind == Kind::Bft, "changePending": false } } });
        }
        if asked.contains("descent") {
            if lie == Lie::NoDescent {
                return refuse("this node has no record of the chain's first block");
            }
            return serde_json::json!({ "data": { "descent": pair(&made.descent(head)) } });
        }
        if asked.contains("blockSigned") {
            if made.kind == Kind::Bft {
                return refuse("the chain is not crash-tolerant at that block: its producers' commits prove it (blockProofs, checkpoint)");
            }
            return match block_final(number_after(asked, "number:").unwrap(), number_after(asked, "changesKnown:").unwrap()) {
                Ok(proven) => serde_json::json!({ "data": { "blockSigned": pair(&proven) } }),
                Err(why) => refuse(&why),
            };
        }
        if asked.contains("blockProofs") {
            let key = asked.split("keys:[\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_string();
            let held: Vec<u32> = asked.split("blocksHeld:[").nth(1).and_then(|rest| rest.split(']').next()).unwrap().split(',').filter_map(|number| number.parse().ok()).collect();
            // The latest event under the key that this provider's chain has.
            let Some((block, _, value)) = made.events.iter().rev().find(|(block, name, _)| *block <= head && hex(&chain::account_key(name).unwrap()) == key) else {
                return serde_json::json!({ "data": { "blockProofs": { "found": [], "proven": [], "waiting": [{ "key": key, "why": "there is no event under this emitter and key yet" }], "checkpoints": [], "checkpointsWaiting": [] } } });
            };
            let mut answer = serde_json::json!({ "found": [{ "key": key, "block": block, "event": 0, "value": hex(value) }], "proven": [{ "block": block, "keys": [key], "claim": hex(&made.event(*block).0), "proof": hex(&made.event(*block).1) }], "waiting": [], "checkpoints": [], "checkpointsWaiting": [] });
            if !held.contains(block) {
                // (A crash-tolerant chain has no producers' commits: the door has nothing here, and `blockSigned` is asked.)
                let proven = if made.kind == Kind::Cft { Err("this node holds no proof yet that the block is irreversible".to_string()) } else { block_final(*block, number_after(asked, "changesKnown:").unwrap()) };
                match proven {
                    Ok((claim, proof)) => answer["checkpoints"] = serde_json::json!([{ "number": block, "claim": hex(&claim), "proof": hex(&proof) }]),
                    Err(why) => answer["checkpointsWaiting"] = serde_json::json!([{ "number": block, "why": why }]),
                }
            }
            return serde_json::json!({ "data": { "blockProofs": answer } });
        }
        refuse("not this provider's to answer")
    }

    /// Listens; gives the port.
    fn serve(self: &Arc<Self>, lie: Lie) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let door = self.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (mut bytes, mut byte) = (Vec::new(), [0u8; 1]);
                while !bytes.ends_with(b"\r\n\r\n") {
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    bytes.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&bytes).into_owned();
                let length = head.split("\r\n").find_map(|line| line.split_once(':').filter(|(key, _)| key.eq_ignore_ascii_case("content-length")).and_then(|(_, value)| value.trim().parse::<usize>().ok())).unwrap_or(0);
                let mut body = vec![0u8; length];
                let _ = stream.read_exact(&mut body);
                let said = door.answer(lie, &String::from_utf8_lossy(&body)).to_string();
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}", said.len()).as_bytes());
            }
        });
        port
    }
}

fn door(kind: Kind, change: Change, head: u32) -> Arc<Door> {
    Arc::new(Door { made: Made::new(kind, change), head: AtomicU32::new(head), asked: Mutex::default() })
}

fn directory(name: &str, kind: Kind, change: Change) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("psibrowser-line-{name}-{kind:?}-{change:?}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn start(dir: &std::path::Path, port: u16, chain: &Checksum256) -> Result<Arc<Light>, String> {
    let provider = Provider::of_peer(&format!("http://127.0.0.1:{port}"), "net.localhost").unwrap();
    Light::start(Config { directory: dir.to_path_buf(), names: vec!["net.localhost".to_string()], show_unverified: false }, vec![provider], Some(*chain), Vec::new())
}

fn folder_of(light: &Light, account: &str) -> Result<String, String> {
    light.site(account).map(|site| site.expect("the account has a site").folder).map_err(|refused| refused.0)
}

fn kept_line(dir: &std::path::Path) -> Vec<(String, bool, u32)> {
    serde_json::from_value(serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join("chain.json")).unwrap()).unwrap()["line"].clone()).unwrap()
}

fn every_case() -> impl Iterator<Item = (Kind, Change)> {
    [Kind::Cft, Kind::Bft].into_iter().flat_map(|kind| [Change::VerifyServiceCode, Change::Producers].into_iter().map(move |change| (kind, change)))
}

/// (1) A CLIENT THAT WAS THERE BEFORE THE CHANGE AND FOLLOWED IT still
/// proves a site set before it: one it had not opened yet, in the same
/// run; and, started again from what it kept, every one.
#[test]
fn a_site_set_before_a_change_still_proves_to_a_client_that_followed_the_change() {
    for (kind, change) in every_case() {
        let door = door(kind, change, HEAD_BEFORE);
        let port = door.serve(Lie::None);
        let chain = door.made.chain();
        let dir = directory("followed", kind, change);
        let light = start(&dir, port, &chain).unwrap();
        assert_eq!(folder_of(&light, "app").unwrap(), hex(&[0xa1; 32]), "{kind:?} {change:?}");
        assert_eq!(kept_line(&dir).len(), 1);

        // The chain goes on: the consensus changes, and a site is set after it.
        door.head.store(HEAD, Ordering::SeqCst);
        // The client follows: its follower's turn (a crash-tolerant chain's
        // newest block), and a site set after the change (whose proof
        // carries the change, on either kind of chain).
        light.turn();
        assert_eq!(folder_of(&light, "late").unwrap(), hex(&[0xa3; 32]), "{kind:?} {change:?}");
        assert_eq!(light.status().changes, 1, "{kind:?} {change:?}: the change was followed");
        let line = kept_line(&dir);
        assert_eq!((line.len(), line[0].2, line[1].2), (2, FIRST, ENDED + 1), "{kind:?} {change:?}: the line is kept, each consensus with the block of its time");

        // A SITE SET BEFORE THE CHANGE, not opened until now: proven at its own block, under the consensus of then.
        door.asked.lock().unwrap().clear();
        assert_eq!(folder_of(&light, "two").unwrap(), hex(&[0xa2; 32]), "{kind:?} {change:?}");
        assert!(door.asked.lock().unwrap().contains(&(TWO, 0)), "{kind:?} {change:?}: block {TWO} is asked for from the consensus of its time: {:?}", door.asked.lock().unwrap());
        drop(light);

        // STARTED AGAIN, with what it kept of the sites removed: every site proves again, the old ones too.
        std::fs::remove_dir_all(dir.join("sites")).unwrap();
        let light = start(&dir, port, &chain).unwrap();
        assert_eq!(light.status().changes, 1);
        for (account, folder) in [("app", 0xa1), ("two", 0xa2), ("late", 0xa3)] {
            assert_eq!(folder_of(&light, account).unwrap(), hex(&[folder; 32]), "{kind:?} {change:?}: {account} after a restart");
        }
        drop(light);

        // STARTED AGAIN FROM WHAT IT KEPT ALONE: a provider with no account of the producers to give.
        // The line kept is the line used, and the old block still proves under it.
        std::fs::remove_dir_all(dir.join("sites")).unwrap();
        let before = kept_line(&dir);
        let light = start(&dir, door.serve(Lie::NoDescent), &chain).unwrap();
        assert_eq!((light.status().changes, kept_line(&dir)), (1, before), "{kind:?} {change:?}: the line survives a start that could not ask for it");
        assert_eq!(folder_of(&light, "app").unwrap(), hex(&[0xa1; 32]), "{kind:?} {change:?}: from the kept line");
        assert_eq!(folder_of(&light, "late").unwrap(), hex(&[0xa3; 32]), "{kind:?} {change:?}: from the kept line");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// (2) A FRESH CLIENT, started from the chain id after the change, proves
/// the site set before it.
#[test]
fn a_site_set_before_a_change_proves_to_a_client_that_starts_after_it() {
    for (kind, change) in every_case() {
        let door = door(kind, change, HEAD);
        let dir = directory("fresh", kind, change);
        let light = start(&dir, door.serve(Lie::None), &door.made.chain()).unwrap();
        assert_eq!(light.status().changes, 1);
        for (account, folder) in [("app", 0xa1), ("two", 0xa2), ("late", 0xa3)] {
            assert_eq!(folder_of(&light, account).unwrap(), hex(&[folder; 32]), "{kind:?} {change:?}: {account}");
        }
        // The old blocks were asked for from the first consensus, the new one from the newest.
        let asked = door.asked.lock().unwrap().clone();
        assert!(asked.contains(&(APP, 0)) && asked.contains(&(TWO, 0)) && asked.contains(&(LATE, 1)), "{kind:?} {change:?}: {asked:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// (3) AN ERA VOUCHES FOR THE BLOCKS OF ITS OWN TIME ONLY.
#[test]
fn a_block_offered_under_the_consensus_of_another_time_is_refused() {
    for (kind, change) in every_case() {
        let door = door(kind, change, HEAD);
        let made = &door.made;
        let (claim, proof) = made.descent(HEAD);
        let (line, _) = chain::descent(&made.chain(), &claim, &proof).unwrap();
        assert_eq!((line.changes(), line.at(APP), line.at(ENDED), line.at(ENDED + 1), line.at(HEAD)), (1, 0, 0, 1, 1));

        // What is true proves, from the consensus of the block's time, and from an earlier one with the change.
        made.check(&line, &made.proven(APP, 0).unwrap()).unwrap();
        made.check(&line, &made.proven(LATE, 1).unwrap()).unwrap();
        let (_, after) = made.check(&line, &made.proven(LATE, 0).unwrap()).unwrap();
        assert_eq!(after, line, "{kind:?} {change:?}: a change already followed adds nothing");

        // The site's block as the LATER producers would have made it, truly signed by them.
        let refused = made.check(&line, &made.forged(APP, 1)).unwrap_err();
        assert!(refused.0.contains("not yet in office at block 4"), "{kind:?} {change:?}: {refused}");
        // A block after the change as the EARLIER producers would have made it, truly signed by them.
        let refused = made.check(&line, &made.forged(LATE, 0)).unwrap_err();
        assert!(refused.0.contains("had left office by block 10"), "{kind:?} {change:?}: {refused}");
        // The true block's headers under the later consensus's name: the header names its own.
        let (claim, proof) = made.proven(APP, 0).unwrap();
        let RelayClaim::Block(mut wrong) = psio::from_pssz::<RelayClaim>(&claim).unwrap() else { panic!() };
        (wrong.fromConsensus, wrong.toConsensus) = (relay_core::settled(&made.eras[1]), relay_core::settled(&made.eras[1]));
        assert!(made.check(&line, &(psio::to_pssz(&RelayClaim::Block(wrong)), proof)).is_err(), "{kind:?} {change:?}");
        // A change that is not the one followed: to other producers, from the same start.
        let other = Made::new(kind, if change == Change::Producers { Change::VerifyServiceCode } else { Change::Producers });
        assert_eq!(other.chain(), made.chain(), "the two chains part ways only at the change");
        let refused = made.check(&line, &other.proven(LATE, 0).unwrap()).unwrap_err();
        assert!(refused.0.contains("otherwise than the chain this program has followed"), "{kind:?} {change:?}: {refused}");

        // The same through the program: a provider that offers the old block under the later consensus.
        let dir = directory("lied-to", kind, change);
        let light = start(&dir, door.serve(Lie::LaterConsensus), &made.chain()).unwrap();
        let refused = folder_of(&light, "app").unwrap_err();
        assert!(refused.contains("not yet in office"), "{kind:?} {change:?}: {refused}");
        assert_eq!(folder_of(&light, "late").unwrap(), hex(&[0xa3; 32]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A line kept that could not have been followed is not used, and a
/// provider whose account of the producers parts ways with the line kept
/// is refused at start.
#[test]
fn a_line_kept_is_held_to_the_providers_and_the_other_way() {
    let (kind, change) = (Kind::Cft, Change::Producers);
    let door = door(kind, change, HEAD);
    let dir = directory("kept", kind, change);
    let light = start(&dir, door.serve(Lie::None), &door.made.chain()).unwrap();
    drop(light);
    // The same chain id, another change: the provider's line is not the one kept.
    let other = Arc::new(Door { made: Made::new(kind, Change::VerifyServiceCode), head: AtomicU32::new(HEAD), asked: Mutex::default() });
    let refused = start(&dir, other.serve(Lie::None), &door.made.chain()).err().unwrap();
    assert!(refused.contains("part ways"), "{refused}");
    // A provider that is behind (it has not the change yet): the line kept stands.
    let behind = Arc::new(Door { made: Made::new(kind, change), head: AtomicU32::new(HEAD_BEFORE), asked: Mutex::default() });
    let light = start(&dir, behind.serve(Lie::None), &door.made.chain()).unwrap();
    assert_eq!(light.status().changes, 1);
    drop(light);
    // A file that says eras out of order is no line: with no provider to ask, there is nothing to start from.
    let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("chain.json")).unwrap()).unwrap();
    file["line"][1][2] = serde_json::json!(1);
    std::fs::write(dir.join("chain.json"), file.to_string()).unwrap();
    assert!(start(&dir, door.serve(Lie::NoDescent), &door.made.chain()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
