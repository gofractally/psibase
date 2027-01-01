//! The relay plugin against a played host: no node and no broker. The
//! host here answers the queries the plugin makes of its own service
//! (`relay+1`), keeps its table, and plays the `outside` call (the
//! user's list of hosts, and another chain's `relay` and `merkle` behind
//! it), records the evidence the plugin attaches to a transaction
//! another plugin opened, and the transactions it submits of its own.
//! Anything else the plugin asked for is recorded: it asks nothing else.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Evidence, OutsideResponse};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{account, method, AccountNumber, MethodNumber};
use relay_client_plugin::__dispatcher as plugin;
use relay_client_plugin::api::{
    state, Back, Carried, Connected, Described, Kept, Link, Linked, Logo, Named, Network, Networks,
    Offered, Profile, Proven, Reached, Registered, Wanted,
};
use relay_core::{
    hex, message_key, CheckpointClaim, CheckpointProof, ClaimProof, EventsClaim, EventsProof,
    NameEvent, Record, RelayClaim, RelayProof,
};
use std::collections::BTreeMap;

/// Relay's own verifier, by its account's number.
const VERIFY_RLY: AccountNumber = account!("verify-rly");

fn id(byte: u8) -> [u8; 32] {
    [byte; 32]
}
fn chain(byte: u8) -> String {
    hex(&id(byte))
}
/// An id as the interface takes it: the bytes of its hex. (These tests
/// name chains and channels by hex text; what is not hex goes as it is,
/// to be refused.)
fn b(text: &str) -> Vec<u8> {
    relay_core::unhex(text).unwrap_or_else(|| text.as_bytes().to_vec())
}
fn here() -> String {
    chain(0xaa)
}
fn there() -> String {
    chain(0xbb)
}
fn third() -> String {
    chain(0xcc)
}
/// The channel the bridge's service listens on for the other chain.
fn channel() -> String {
    chain(0x11)
}
/// The provider the user enters for the other chain, and its two hosts.
const ROOT: &str = "other.example:8443";
const RELAY_HOST: &str = "relay.other.example:8443";
const MERKLE_HOST: &str = "merkle.other.example:8443";
const IPFS_HOST: &str = "ipfs.other.example:8443";
const DAY: i64 = 86_400;
/// This chain's block time in these tests.
const NOW: i64 = 1_000_000;

/// THE OTHER CHAIN, as its provider's two hosts answer.
struct Other {
    /// What it says its id is.
    id: String,
    /// Messages it sent to this chain: number -> (the message, the
    /// checkpoint block it is proven under, whether it is proven yet).
    messages: BTreeMap<u64, (Record, u32, bool)>,
    irreversible: u32,
    /// What it gives as a claim's chain: its own, unless it lies.
    claims_about: [u8; 32],
    /// What its Branding service last emitted, and the checkpoint it is
    /// proven under; nothing: it has emitted no name.
    name: Option<(NameEvent, u32)>,
    /// What it answers of a message BY ITS OWN BLOCK: number -> (the
    /// message's block, whether its node can prove that block final).
    /// No entry: it keeps nothing of the message's block.
    by_block: BTreeMap<u64, (u32, bool)>,
    /// What its relay answers `ownClaim` and `exportName` (none: it can
    /// prove no name yet).
    own_claim: Vec<u8>,
    export_name: Option<Vec<u8>>,
    /// What its content store serves at /ipfs/<id>: the id in text -> the bytes.
    served: BTreeMap<String, Vec<u8>>,
}

struct Host {
    /// (service, chain) -> (channel, changes followed): what services
    /// have declared here.
    listens: BTreeMap<(String, String), (String, u32)>,
    /// Channels of the other chain here that no service has declared:
    /// (channel, changes followed, endorsed).
    channels: Vec<(String, u32, bool)>,
    /// channel -> (name, its time, its serial): what this chain holds of
    /// what a channel's chain calls itself.
    names: BTreeMap<String, (String, i64, u32)>,
    /// What this chain's relay answers `exportProof` for a message it
    /// sent: number -> the proof's bytes, or its refusal.
    exports: BTreeMap<u64, Result<Vec<u8>, String>>,
    /// What it answers `ownClaim`: the bytes.
    own_claim: Vec<u8>,
    /// What it answers `exportName`: the bytes, or its refusal; and the
    /// `changesKnown` it was asked with, each time.
    export_name: Result<Vec<u8>, String>,
    export_name_asked: Vec<Option<u32>>,
    /// (channel, seq) -> voided: what is processed here.
    processed: BTreeMap<(String, u64), bool>,
    checkpoints: Vec<(String, u32)>,
    /// (channel, block): the blocks whose own event root is held here.
    block_roots: Vec<(String, u32)>,
    /// Messages this chain has sent, by chain.
    sent: Vec<(String, u64)>,
    /// This chain's block time.
    now: i64,
    /// The user's list of outside hosts: (page's app, plugin's app, host).
    allowed: Vec<(String, String, String)>,
    other: Other,
    tables: Store,
    /// Every query the plugin made of its own service.
    queries: Vec<String>,
    /// Every outside request made: (host, method, the query posted).
    asked: Vec<(String, String, String)>,
    /// Evidence the plugin attached to a transaction another plugin
    /// opened: (the transaction's handle, the pieces).
    attached: Vec<(u64, Vec<Evidence>)>,
    /// Relay's own actions the plugin added to a transaction another
    /// plugin opened, with its word that no question is needed: (the
    /// transaction's handle, the actions, the word as it is sent).
    added: Vec<(u64, Vec<Action>, u8)>,
    /// Every transaction of its own it submitted.
    submitted: Vec<(Vec<Action>, Vec<Evidence>)>,
    /// channel -> the content id (36 bytes) of its chain's profile
    /// document, as this chain holds it.
    profiles: BTreeMap<String, Vec<u8>>,
    /// THIS chain's own content store: content id (36 bytes) -> bytes.
    store: BTreeMap<Vec<u8>, Vec<u8>>,
    /// The content ids relay's plugin asked this chain's store for.
    store_asked: Vec<Vec<u8>>,
    /// The views the plugin asked for: (route, request).
    presented: Vec<(String, String)>,
    /// Where it had the person returned to: (request, asker, path).
    returned: Vec<(String, String, String)>,
    /// Everything else the plugin asked the host for.
    unplayed: Vec<String>,
    /// The app whose page's call is open.
    page: String,
    next: u64,
}

/// The record of a message whose body is `body`.
fn message(seq: u64, to: &str, body: &[u8]) -> Record {
    Record {
        fromChain: id(0xbb).into(),
        toChain: id(0xaa).into(),
        seq,
        fromService: "rly-echo".parse().unwrap(),
        toService: to.parse().unwrap(),
        expires: NOW + DAY,
        bodyHash: psibase::sha256(body),
    }
}

fn quoted(text: &str, name: &str) -> String {
    text.split_once(name)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_string()
}
fn number(text: &str, name: &str) -> u64 {
    text.split_once(name)
        .unwrap()
        .1
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap()
}

impl Host {
    /// A user signed in on this chain, where the bridge's service
    /// listens to the other chain on a channel that has followed three
    /// changes of producers; the other chain has sent nothing. Nothing is
    /// allowed and no provider is entered.
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            listens: BTreeMap::from([(("bridge".to_string(), there()), (channel(), 3))]),
            channels: Vec::new(),
            names: BTreeMap::new(),
            exports: BTreeMap::new(),
            own_claim: Vec::new(),
            export_name: Err("not-ready: no name of this chain can be proven yet".into()),
            export_name_asked: Vec::new(),
            processed: BTreeMap::new(),
            checkpoints: Vec::new(),
            block_roots: Vec::new(),
            sent: Vec::new(),
            now: NOW,
            allowed: Vec::new(),
            other: Other {
                id: there(),
                messages: BTreeMap::new(),
                irreversible: 100,
                claims_about: id(0xbb),
                name: None,
                by_block: BTreeMap::new(),
                own_claim: Vec::new(),
                export_name: None,
                served: BTreeMap::new(),
            },
            tables: Store::default(),
            queries: Vec::new(),
            asked: Vec::new(),
            attached: Vec::new(),
            added: Vec::new(),
            submitted: Vec::new(),
            profiles: BTreeMap::new(),
            store: BTreeMap::new(),
            store_asked: Vec::new(),
            presented: Vec::new(),
            returned: Vec::new(),
            unplayed: Vec::new(),
            page: String::new(),
            next: 10,
        };
        broker::login(plugin, user, "relay", &here());
        host.serve(None);
        host
    }

    /// The user enters the provider from bridge's page and allows its two
    /// hosts for bridge through relay.
    fn with_provider(mut self) -> Host {
        self.set_provider("bridge", &there(), ROOT).unwrap();
        for host in [RELAY_HOST, MERKLE_HOST] {
            self.allowed
                .push(("bridge".into(), "relay".into(), host.into()));
        }
        self
    }

    /// The members of a channel's row that come from its profile, as
    /// relay+1 gives them: the id always, the display members when this
    /// chain's own store holds the document.
    fn profile_members(&self, channel: &String) -> String {
        let Some(profile) = self.profiles.get(channel) else {
            return r#""profile":null,"profileHeld":false,"displayName":null,"description":null,"icon":null"#.to_string();
        };
        let text = |id: &[u8]| ipfs_core::Cid::from_bytes(id).unwrap().to_string();
        match self
            .store
            .get(profile)
            .and_then(|document| psio::pjson_json::to_json(document).ok())
            .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
        {
            None => format!(
                r#""profile":"{}","profileHeld":false,"displayName":null,"description":null,"icon":null"#,
                text(profile)
            ),
            Some(read) => {
                let member = |name: &str| {
                    read[name]
                        .as_str()
                        .map_or("null".to_string(), |text| format!("\"{text}\""))
                };
                format!(
                    r#""profile":"{}","profileHeld":true,"displayName":{},"description":{},"icon":{}"#,
                    text(profile),
                    member("name"),
                    member("description"),
                    member("icon")
                )
            }
        }
    }

    /// `relay+1` of this chain, played: the fields the plugin asks.
    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let mut fields = Vec::new();
        if query.contains("chainId") {
            fields.push(format!(r#""chainId":"{}""#, here()));
        }
        if query.contains("listening(service: \"") {
            let key = (
                quoted(query, "listening(service: \""),
                quoted(query, "chain: \""),
            );
            fields.push(match self.listens.get(&key) {
                Some((channel, _)) => format!(r#""listening":"{channel}""#),
                None => r#""listening":null"#.to_string(),
            });
        }
        if query.contains("networks(") {
            // Two channels a page; the rows as relay+1 gives them.
            let all = [
                (chain(0x11), "betanet", true, 208u32),
                (chain(0x12), "", false, 0),
                (chain(0x13), "betanet", false, 0),
            ];
            let from = match query.contains("after: \"") {
                true => all
                    .iter()
                    .position(|row| row.0 == quoted(query, "after: \""))
                    .map_or(all.len(), |at| at + 1),
                false => 0,
            };
            let first = number(query, "first: ") as usize;
            let rows: Vec<String> = all[from..]
                .iter()
                .take(first.min(2))
                .map(|(channel, name, endorsed, checkpoint)| {
                    let name_part = match name.is_empty() {
                        true => format!(r#""name":null,{},"nameTime":null,"sameName":[]"#, self.profile_members(channel)),
                        false => format!(r#""name":"{name}",{},"nameTime":"{}","sameName":["{}"]"#, self.profile_members(channel), NOW - 50, if *channel == chain(0x11) { chain(0x13) } else { chain(0x11) }),
                    };
                    let latest = match checkpoint {
                        0 => "null".to_string(),
                        number => format!(r#"{{"number":{number},"time":"{}"}}"#, NOW - 7),
                    };
                    format!(r#"{{"channel":"{}","chain":"{}",{name_part},"endorsed":{endorsed},"anyOneProducer":false,"changes":3,"latestCheckpoint":{latest}}}"#, channel.to_uppercase(), there())
                })
                .collect();
            fields.push(format!(
                r#""networks":{{"rows":[{}],"more":{}}}"#,
                rows.join(","),
                from + rows.len() < all.len()
            ));
        }
        if query.contains("networksOf(chain: \"") || query.contains("network(channel: \"") {
            // The channels here, as rows: what services declared, then the others.
            let row = |channel: &String, chain: &String| {
                let (name, time, _) = self.names.get(channel).cloned().unwrap_or_default();
                let named = match name.is_empty() {
                    true => r#""name":null,"nameTime":null"#.to_string(),
                    false => format!(r#""name":"{name}","nameTime":"{time}""#),
                };
                format!(
                    r#"{{"channel":"{channel}","chain":"{chain}",{named},{},"sameName":[],"endorsed":false,"anyOneProducer":false,"changes":3,"latestCheckpoint":null}}"#,
                    self.profile_members(channel)
                )
            };
            let mut all: Vec<(String, String)> = self
                .listens
                .iter()
                .map(|((_, chain), (channel, _))| (channel.clone(), chain.clone()))
                .collect();
            all.extend(
                self.channels
                    .iter()
                    .map(|(channel, _, _)| (channel.clone(), there())),
            );
            if query.contains("networksOf(chain: \"") {
                let of = quoted(query, "networksOf(chain: \"");
                let rows: Vec<String> = all
                    .iter()
                    .filter(|(_, chain)| *chain == of)
                    .map(|(channel, chain)| row(channel, chain))
                    .collect();
                fields.push(format!(r#""networksOf":[{}]"#, rows.join(",")));
            } else {
                let asked = quoted(query, "network(channel: \"");
                fields.push(format!(
                    r#""network":{}"#,
                    all.iter()
                        .find(|(channel, _)| *channel == asked)
                        .map_or("null".to_string(), |(channel, chain)| row(channel, chain))
                ));
            }
        }
        if query.contains("connected(channel: \"") {
            // The bridge's channel was registered by carol and endorsed; another by dave, not endorsed; a third the node keeps nothing of.
            let asked = quoted(query, "connected(channel: \"");
            fields.push(match asked {
                c if c == channel() => format!(r#""connected":{{"registeredBy":"carol","registeredTime":"{}","endorsedTime":"{}"}}"#, NOW - 900, NOW - 600),
                c if c == chain(0x12) => format!(r#""connected":{{"registeredBy":"dave","registeredTime":"{}","endorsedTime":null}}"#, NOW - 300),
                _ => r#""connected":{"registeredBy":null,"registeredTime":null,"endorsedTime":null}"#.to_string(),
            });
        }
        if query.contains("chains {") {
            let named = |channel: &String| {
                let (name, time, serial) = self.names.get(channel).cloned().unwrap_or_default();
                let same: Vec<String> = self
                    .names
                    .iter()
                    .filter(|(other, held)| *other != channel && !name.is_empty() && held.0 == name)
                    .map(|(other, _)| format!("\"{other}\""))
                    .collect();
                match name.is_empty() {
                    true => format!(
                        r#""name":null,{},"nameTime":null,"nameSerial":0,"sameName":[]"#,
                        self.profile_members(channel)
                    ),
                    false => format!(
                        r#""name":"{name}",{},"nameTime":"{time}","nameSerial":{serial},"sameName":[{}]"#,
                        self.profile_members(channel),
                        same.join(",")
                    ),
                }
            };
            let mut rows: Vec<String> = self.listens.iter().map(|((_, chain), (channel, changes))| format!(r#"{{"channel":"{channel}","chain":"{chain}","consensus":"{}","changes":{changes},{}}}"#, hex(&id(0x55)), named(channel))).collect();
            rows.extend(self.channels.iter().map(|(channel, changes, _)| format!(r#"{{"channel":"{channel}","chain":"{}","consensus":"{}","changes":{changes},{}}}"#, there(), hex(&id(0x56)), named(channel))));
            fields.push(format!(r#""chains":[{}]"#, rows.join(",")));
        }
        if query.contains("endorsed(chain: \"") {
            fields.push(
                match self.channels.iter().find(|(_, _, endorsed)| *endorsed) {
                    Some((channel, _, _)) if quoted(query, "endorsed(chain: \"") == there() => {
                        format!(r#""endorsed":"{channel}""#)
                    }
                    _ => r#""endorsed":null"#.to_string(),
                },
            );
        }
        if query.contains("processed(channel: \"") {
            let key = (
                quoted(query, "processed(channel: \""),
                quoted(query, "seq: \"").parse::<u64>().unwrap(),
            );
            let held = self.processed.get(&key);
            fields.push(format!(
                r#""processed":{{"processed":{},"voided":{}}}"#,
                held.is_some(),
                held == Some(&true)
            ));
        }
        if query.contains("hasCheckpoint(") {
            let key = (
                quoted(query, "channel: \""),
                number(query, "number: ") as u32,
            );
            fields.push(format!(
                r#""hasCheckpoint":{}"#,
                self.checkpoints.contains(&key)
            ));
        }
        if query.contains("knownSet(") {
            fields.push(format!(
                r#""knownSet":{{"consensus":"{}","changes":3}}"#,
                hex(&id(0x55))
            ));
        }
        if query.contains("hasBlockRoot(") {
            let key = (
                quoted(query, "channel: \""),
                number(query, "number: ") as u32,
            );
            fields.push(format!(
                r#""hasBlockRoot":{}"#,
                self.block_roots.contains(&key)
            ));
        }
        if query.contains("times {") {
            fields.push(format!(
                r#""times":{{"now":"{}","voidWindow":{}}}"#,
                self.now,
                7 * DAY
            ));
        }
        if query.contains("sent(toChain: \"") {
            let to = quoted(query, "sent(toChain: \"");
            fields.push(format!(
                r#""sent":"{}""#,
                self.sent
                    .iter()
                    .find(|(chain, _)| *chain == to)
                    .map_or(0, |(_, count)| *count)
            ));
        }
        if query.contains("exportProof(") {
            assert!(
                query.contains(&format!("toChain: \"{}\"", there()))
                    && query.contains("changesKnown: 3")
            );
            let seq: u64 = quoted(query, "seq: \"").parse().unwrap();
            match self.exports.get(&seq) {
                Some(Ok(bytes)) => fields.push(format!(r#""exportProof":{{"proof":"{}"}}"#, hex(bytes))),
                Some(Err(why)) => return format!(r#"{{"errors":[{{"message":"{why}"}}],"data":null}}"#),
                None => return r#"{"errors":[{"message":"not-ready: that message has not been sent"}],"data":null}"#.to_string(),
            }
        }
        if query.contains("exportName") {
            self.export_name_asked.push(
                query
                    .contains("changesKnown: ")
                    .then(|| number(query, "changesKnown: ") as u32),
            );
            match &self.export_name {
                Ok(bytes) => fields.push(format!(r#""exportName":{{"proof":"{}"}}"#, hex(bytes))),
                Err(why) => return format!(r#"{{"errors":[{{"message":"{why}"}}],"data":null}}"#),
            }
        }
        if query.contains("ownClaim") {
            fields.push(format!(r#""ownClaim":"{}""#, hex(&self.own_claim)));
        }
        assert!(
            !fields.is_empty(),
            "a query the played service does not know: {query}"
        );
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// The other chain's `relay+1` and `merkle+1`, played.
    fn answer_outside(&mut self, at: &str, query: &str) -> String {
        let other = &self.other;
        let mut fields = Vec::new();
        if at == RELAY_HOST {
            if query.contains("chainId") {
                fields.push(format!(r#""chainId":"{}""#, other.id));
            }
            if query.contains("ownClaim") {
                fields.push(format!(r#""ownClaim":"{}""#, hex(&other.own_claim)));
            }
            if query.contains("exportName") {
                match &other.export_name {
                    Some(bytes) => fields.push(format!(r#""exportName":{{"proof":"{}"}}"#, hex(bytes))),
                    None => return r#"{"errors":[{"message":"not-ready: no name of this chain can be proven yet"}],"data":null}"#.to_string(),
                }
            }
            if query.contains("sent(toChain: \"") {
                assert_eq!(quoted(query, "sent(toChain: \""), here());
                fields.push(format!(
                    r#""sent":"{}""#,
                    other.messages.keys().next_back().map_or(0, |last| last + 1)
                ));
            }
        } else if at == MERKLE_HOST {
            if query.contains("identity {") {
                fields.push(format!(
                    r#""identity":{{"chain":"{}","irreversible":{}}}"#,
                    other.id, other.irreversible
                ));
            }
            if query.contains(r#"proofs(relay: "branding""#) {
                // The name event of its Branding service, under the key `name`.
                assert_eq!(quoted(query, "keys: [\""), hex(relay_core::NAME_KEY));
                fields.push(match &other.name {
                    None => r#""proofs":{"found":[],"proven":[]}"#.to_string(),
                    Some((event, checkpoint)) => {
                        let key = hex(relay_core::NAME_KEY);
                        let claim = RelayClaim::Events(EventsClaim { chain: other.claims_about.into(), checkpoint: *checkpoint, rangeRoot: id(0x33).into(), leaves: vec![relay_core::name_leaf(event)] });
                        format!(
                            r#""proofs":{{"found":[{{"key":"{key}","value":"{}"}}],"proven":[{{"checkpoint":{checkpoint},"keys":["{key}"],"claim":"{}","proof":"{}"}}]}}"#,
                            hex(&psio::to_pssz(event)),
                            hex(&psio::to_pssz(&claim)),
                            hex(&psio::to_pssz(&RelayProof::Events(EventsProof::default())))
                        )
                    }
                });
            } else if query.contains("blockProofs(") {
                assert!(query.contains(r#"relay: "relay""#) && query.contains("blocksHeld: []"));
                let key = quoted(query, "keys: [\"");
                let found = other
                    .messages
                    .iter()
                    .find(|(seq, _)| hex(&message_key(&id(0xaa).into(), **seq)) == key)
                    .and_then(|(seq, (message, _, _))| {
                        other.by_block.get(seq).map(|by| (message, by))
                    });
                fields.push(match found {
                    None => r#""blockProofs":{"found":[],"proven":[],"checkpoints":[],"checkpointsWaiting":[]}"#.to_string(),
                    Some((message, (block, is_final))) => {
                        let events = RelayClaim::BlockEvents(EventsClaim { chain: other.claims_about.into(), checkpoint: *block, rangeRoot: id(0x66).into(), leaves: vec![id(0x44).into()] });
                        let of_block = RelayClaim::Block(CheckpointClaim { chain: other.claims_about.into(), fromConsensus: id(0x55).into(), toConsensus: id(0x55).into(), changes: 0, checkpoint: *block, rangeRoot: id(0x66).into() });
                        let checkpoints = match is_final {
                            true => format!(r#""checkpoints":[{{"number":{block},"claim":"{}","proof":"{}"}}],"checkpointsWaiting":[]"#, hex(&psio::to_pssz(&of_block)), hex(&psio::to_pssz(&RelayProof::Block(Default::default())))),
                            false => r#""checkpoints":[],"checkpointsWaiting":[{"why":"this node holds no proof yet that the block is irreversible"}]"#.to_string(),
                        };
                        format!(
                            r#""blockProofs":{{"found":[{{"key":"{key}","value":"{}"}}],"proven":[{{"block":{block},"claim":"{}","proof":"{}"}}],{checkpoints}}}"#,
                            hex(&psio::to_pssz(message)),
                            hex(&psio::to_pssz(&events)),
                            hex(&psio::to_pssz(&RelayProof::Events(EventsProof::default())))
                        )
                    }
                });
            } else if query.contains("proofs(") {
                assert!(
                    query.contains(r#"relay: "relay""#) && query.contains("checkpointsHeld: []")
                );
                let key = quoted(query, "keys: [\"");
                let found = other
                    .messages
                    .iter()
                    .find(|(seq, _)| hex(&message_key(&id(0xaa).into(), **seq)) == key);
                fields.push(match found {
                    None => r#""proofs":{"found":[],"proven":[],"waiting":[]}"#.to_string(),
                    Some((_, (message, checkpoint, false))) => {
                        format!(r#""proofs":{{"found":[{{"key":"{key}","value":"{}"}}],"proven":[],"waiting":[{{"key":"{key}","checkpoint":{checkpoint}}}]}}"#, hex(&psio::to_pssz(message)))
                    }
                    Some((_, (message, checkpoint, true))) => {
                        let claim = RelayClaim::Events(EventsClaim { chain: other.claims_about.into(), checkpoint: *checkpoint, rangeRoot: id(0x33).into(), leaves: vec![id(0x44).into()] });
                        format!(
                            r#""proofs":{{"found":[{{"key":"{key}","value":"{}"}}],"proven":[{{"checkpoint":{checkpoint},"keys":["{key}"],"claim":"{}","proof":"{}"}}],"waiting":[]}}"#,
                            hex(&psio::to_pssz(message)),
                            hex(&psio::to_pssz(&claim)),
                            hex(&psio::to_pssz(&RelayProof::Events(EventsProof::default())))
                        )
                    }
                });
            }
            if query.contains("checkpoint(number: ") {
                let asked = number(query, "checkpoint(number: ") as u32;
                let claim = RelayClaim::Checkpoint(CheckpointClaim {
                    chain: other.claims_about.into(),
                    fromConsensus: id(0x55).into(),
                    toConsensus: id(0x55).into(),
                    changes: 0,
                    checkpoint: asked,
                    rangeRoot: id(0x33).into(),
                });
                fields.push(format!(
                    r#""checkpoint":{{"claim":"{}","proof":"{}"}}"#,
                    hex(&psio::to_pssz(&claim)),
                    hex(&psio::to_pssz(&RelayProof::Checkpoint(
                        CheckpointProof::default()
                    )))
                ));
            }
        }
        assert!(
            !fields.is_empty(),
            "{at} was asked what it does not answer: {query}"
        );
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let failed = |why: String| (ERROR, psio::to_pssz(&why));
                let (method, body) = match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "query") => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        if a.request.content_type == "application/x-relay-content" {
                            // This chain's own content store, through
                            // relay+1's bytes door: `01` and the content,
                            // or `00`.
                            self.store_asked.push(a.request.body.clone());
                            let answer = match self.store.get(&a.request.body) {
                                Some(bytes) => [&[1u8][..], &bytes[..]].concat(),
                                None => vec![0u8],
                            };
                            broker::reply(plugin, envelope.request, OK, psio::to_pssz(&answer));
                            continue;
                        }
                        let query = String::from_utf8(a.request.body).unwrap();
                        (OK, psio::to_pssz(&self.answer_query(&query).into_bytes()))
                    }
                    (HOST, "table_get") => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.tables.get(&a.table, &a.key).unwrap()),
                        )
                    }
                    (HOST, "table_scan") => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.tables.scan(&a.table, &a.page).unwrap()),
                        )
                    }
                    (HOST, "present") => {
                        let a: args::present = psio::from_pssz(&envelope.body).unwrap();
                        self.presented.push((a.route, a.request));
                        (OK, Vec::new())
                    }
                    (HOST, "dismiss") => (OK, Vec::new()),
                    (HOST, "dismiss_to") => {
                        let a: args::dismiss_to = psio::from_pssz(&envelope.body).unwrap();
                        self.returned.push((a.request, a.asker, a.back));
                        (OK, Vec::new())
                    }
                    (HOST, "table_apply") => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.tables.apply(&a.writes).unwrap()))
                    }
                    (HOST, "outside") => {
                        let a: args::outside = psio::from_pssz(&envelope.body).unwrap();
                        // CONTENT BY ITS ID: a GET of /ipfs/<id> on the
                        // other network's content store, under the same list.
                        if let Some(asked) = a.request.path.strip_prefix("/ipfs/") {
                            assert_eq!(
                                (
                                    a.request.method.as_str(),
                                    a.request.content_type.as_str(),
                                    a.request.body.len()
                                ),
                                ("GET", "", 0)
                            );
                            self.asked.push((
                                a.host.clone(),
                                a.request.method.clone(),
                                a.request.path.clone(),
                            ));
                            let page = self.page.clone();
                            let answer = if !self.allowed.contains(&(
                                page.clone(),
                                "relay".to_string(),
                                a.host.clone(),
                            )) {
                                failed(format!(
                                    "not-allowed: {page}, through relay, may not contact {}",
                                    a.host
                                ))
                            } else {
                                assert_eq!(a.host, IPFS_HOST);
                                match self.other.served.get(asked) {
                                    Some(bytes) => (
                                        OK,
                                        psio::to_pssz(&OutsideResponse {
                                            status: 200,
                                            content_type: "text/html".into(),
                                            body: bytes.clone(),
                                        }),
                                    ),
                                    None => (
                                        OK,
                                        psio::to_pssz(&OutsideResponse {
                                            status: 404,
                                            content_type: "text/html".into(),
                                            body: b"no".to_vec(),
                                        }),
                                    ),
                                }
                            };
                            broker::reply(plugin, envelope.request, answer.0, answer.1);
                            continue;
                        }
                        // A POST of GraphQL text to /graphql.
                        assert_eq!(
                            (a.request.path.as_str(), a.request.content_type.as_str()),
                            ("/graphql", "application/graphql")
                        );
                        let path = String::from_utf8(a.request.body.clone()).unwrap();
                        self.asked
                            .push((a.host.clone(), a.request.method.clone(), path.clone()));
                        // The list is for (the app whose page asked, the
                        // plugin's app, the host), matched exactly. (The
                        // host knows which page's call is open; the
                        // plugin does not say.)
                        let page = self.page.clone();
                        if !self.allowed.contains(&(
                            page.clone(),
                            "relay".to_string(),
                            a.host.clone(),
                        )) {
                            failed(format!(
                                "not-allowed: {page}, through relay, may not contact {}",
                                a.host
                            ))
                        } else {
                            let query = path
                                .strip_prefix("query { ")
                                .and_then(|rest| rest.strip_suffix(" }"))
                                .expect("a query")
                                .to_string();
                            let body = self.answer_outside(&a.host, &query).into_bytes();
                            (
                                OK,
                                psio::to_pssz(&OutsideResponse {
                                    status: 200,
                                    content_type: "application/json".into(),
                                    body,
                                }),
                            )
                        }
                    }
                    (HOST, "tx_callers") => (OK, psio::to_pssz(&Some(Self::TX))),
                    (HOST, "tx_prove") => {
                        let a: args::tx_prove = psio::from_pssz(&envelope.body).unwrap();
                        self.attached.push((a.handle, a.evidence));
                        (OK, Vec::new())
                    }
                    (HOST, "tx_add_allowed") => {
                        let a: args::tx_add_allowed = psio::from_pssz(&envelope.body).unwrap();
                        self.added.push((a.handle, a.actions, a.how));
                        (OK, Vec::new())
                    }
                    (HOST, "submit_with") => {
                        let a: args::submit_with = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push((a.actions, a.evidence));
                        (
                            OK,
                            psio::to_pssz(&Applied {
                                id: Some([0; 32]),
                                block: None,
                                answers: None,
                            }),
                        )
                    }
                    (HOST, "submit") => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push((a.actions, Vec::new()));
                        (
                            OK,
                            psio::to_pssz(&Applied {
                                id: Some([0; 32]),
                                block: None,
                                answers: None,
                            }),
                        )
                    }
                    (to, method) => {
                        // Nothing else is this plugin's to ask: no other
                        // plugin, no question.
                        self.unplayed.push(format!("{to}.{method}"));
                        failed("not played".to_string())
                    }
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of `app`'s plugin, started at `app`'s view.
    fn call(&mut self, app: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        self.page = app.to_string();
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: app.to_string(),
            origin: Some(app.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of RELAY'S OWN PAGE: its view, on a chain of requests
    /// relay's page started.
    fn own(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        self.page = "relay".to_string();
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: "relay/view".to_string(),
            origin: Some("relay".to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        match reply.method == OK {
            true => Ok(reply.body),
            false => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
        }
    }
    fn carried(&mut self, from: &str, to: &str, seq: u64) -> Result<Carried, String> {
        self.call("bridge", "carried", psio::to_pssz(&(b(from), b(to), seq)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    /// The transaction the calling plugin has open: what the broker
    /// answers `tx_callers`.
    const TX: u64 = 77;
    fn prove_into(&mut self, app: &str, from: &str, seq: u64) -> Result<Proven, String> {
        self.prove_on(app, from, seq, None)
    }
    fn prove_on(
        &mut self,
        app: &str,
        from: &str,
        seq: u64,
        channel: Option<&str>,
    ) -> Result<Proven, String> {
        self.call(
            app,
            "prove_into",
            psio::to_pssz(&(b(from), seq, channel.map(b))),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn prove_from(&mut self, app: &str, proof: &[u8]) -> Result<Proven, String> {
        self.call(
            app,
            "prove_from",
            psio::to_pssz(&(proof.to_vec(), None::<Vec<u8>>)),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn channel_with(
        &mut self,
        app: &str,
        chain: &str,
        consensus: &str,
    ) -> Result<Option<String>, String> {
        self.call(
            app,
            "channel_with",
            psio::to_pssz(&(b(chain), b(consensus))),
        )
        .map(|bytes| {
            psio::from_pssz::<Option<Vec<u8>>>(&bytes)
                .unwrap()
                .map(|id| hex(&id))
        })
    }
    fn export_proof(&mut self, app: &str, to: &str, seq: u64) -> Result<Vec<u8>, String> {
        self.call(app, "export_proof", psio::to_pssz(&(b(to), seq, 3u32)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn own_claim(&mut self, app: &str) -> Result<Vec<u8>, String> {
        self.call(app, "own_claim", psio::to_pssz(&()))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn networks(&mut self, app: &str, first: u32, after: Option<&str>) -> Result<Networks, String> {
        self.call(app, "networks", psio::to_pssz(&(first, after.map(b))))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn connected(&mut self, app: &str, channel: &str) -> Result<Connected, String> {
        self.call(app, "connected", psio::to_pssz(&(b(channel),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn register_from(&mut self, app: &str, claim: &[u8]) -> Result<Registered, String> {
        self.call(app, "register_from", psio::to_pssz(&(claim.to_vec(),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn export_name(&mut self, app: &str, changes: Option<u32>) -> Result<Vec<u8>, String> {
        self.call(app, "export_name", psio::to_pssz(&(changes,)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn set_name_from(&mut self, app: &str, name: &[u8], channel: &str) -> Result<Named, String> {
        self.call(
            app,
            "set_name_from",
            psio::to_pssz(&(name.to_vec(), b(channel))),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn void(&mut self, app: &str, from: &str, seq: u64) -> Result<(), String> {
        self.call(app, "void", psio::to_pssz(&(b(from), seq)))
            .map(|_| ())
    }
    fn notify(&mut self, app: &str, from: &str, seq: u64) -> Result<(), String> {
        self.call(app, "notify", psio::to_pssz(&(b(from), seq)))
            .map(|_| ())
    }
    fn set_provider(&mut self, app: &str, chain: &str, root: &str) -> Result<(), String> {
        self.call(
            app,
            "set_provider",
            psio::to_pssz(&(b(chain), root.to_string())),
        )
        .map(|_| ())
    }
    fn described(&mut self, app: &str, from: &str) -> Result<Described, String> {
        self.call(app, "described", psio::to_pssz(&(b(from), None::<Vec<u8>>)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn set_name(&mut self, app: &str, from: &str) -> Result<(), String> {
        self.call(app, "set_name", psio::to_pssz(&(b(from), None::<Vec<u8>>)))
            .map(|_| ())
    }
    fn provider(&mut self, app: &str, chain: &str) -> Result<String, String> {
        self.call(app, "provider", psio::to_pssz(&(b(chain),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
}

fn said(state: &str) -> Carried {
    Carried {
        state: state.to_string(),
        ..Carried::default()
    }
}

/// ON THE RECEIVING CHAIN, WITH NO PROVIDER, the plugin says what this
/// chain holds, under the channel THE CALLING APP's service listens on:
/// received, voided, or not received. It asks no other host.
#[test]
fn on_the_receiving_chain_without_a_provider() {
    let mut host = Host::start("alice");
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(said(state::NOT_RECEIVED))
    );
    host.processed.insert((channel(), 0), false);
    host.processed.insert((channel(), 1), true);
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(said(state::RECEIVED))
    );
    assert_eq!(
        host.carried(&there().to_uppercase(), &here(), 1),
        Ok(said(state::VOIDED)),
        "upper case is the same chain"
    );
    assert_eq!(
        host.carried(&there(), &here(), 2),
        Ok(said(state::NOT_RECEIVED))
    );

    // A record under ANOTHER channel of that chain is not the bridge's.
    host.processed.insert((chain(0x12), 2), false);
    assert_eq!(
        host.carried(&there(), &here(), 2),
        Ok(said(state::NOT_RECEIVED))
    );
    // A chain the bridge's service listens to on no channel.
    assert_eq!(
        host.carried(&third(), &here(), 0),
        Ok(said(state::NOT_RECEIVED))
    );
    // The service asked about is the caller's, by the broker's word.
    assert!(host
        .queries
        .iter()
        .filter(|query| query.contains("listening("))
        .all(|query| quoted(query, "listening(service: \"") == "bridge"));

    assert!(host
        .carried(&there(), &third(), 0)
        .unwrap_err()
        .contains("neither of those chains is this one"));
    assert!(host
        .carried(&here(), &here(), 0)
        .unwrap_err()
        .contains("from one chain to another"));
    assert!(host
        .carried("abc", &here(), 0)
        .unwrap_err()
        .contains("32 bytes"));
    assert_eq!(
        (host.asked.len(), host.unplayed.clone()),
        (0, vec![]),
        "only its own service was asked"
    );
}

/// ON THE RECEIVING CHAIN, WITH A PROVIDER of the sending chain: not
/// sent; waiting, with the block from which it can be proven; ready;
/// and, BY THIS CHAIN'S CLOCK, expired (it can be voided) and lost (the
/// time to void has passed). The sender, the payload and the expiry are
/// the provider's word. Only the provider's two hosts are asked.
#[test]
fn on_the_receiving_chain_with_a_provider() {
    let mut host = Host::start("alice").with_provider();
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(said(state::NOT_SENT))
    );

    // Sent; its checkpoint block 128 is not made yet.
    host.other
        .messages
        .insert(0, (message(0, "bridge", b"five tokens"), 128, false));
    let told = |state: &str, block: u32| Carried {
        state: state.into(),
        ready_at_block: block,
        from_service: "rly-echo".into(),
        body_hash: psibase::sha256(b"five tokens").to_vec(),
        expires: NOW + DAY,
    };
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(told(state::WAITING, 128))
    );
    assert_eq!(
        host.carried(&there(), &here(), 1),
        Ok(said(state::NOT_SENT))
    );
    // Proven to its checkpoint, which is not final yet.
    host.other.messages.get_mut(&0).unwrap().2 = true;
    host.other.irreversible = 127;
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(told(state::WAITING, 128))
    );
    // Final.
    host.other.irreversible = 128;
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(told(state::READY, 0))
    );

    // THE CLOCK IS THIS CHAIN'S: one second before the expiry, the
    // expiry, the last second of the void window, its end.
    for (now, state) in [
        (NOW + DAY - 1, state::READY),
        (NOW + DAY, state::EXPIRED),
        (NOW + 8 * DAY - 1, state::EXPIRED),
        (NOW + 8 * DAY, state::LOST),
    ] {
        host.now = now;
        assert_eq!(
            host.carried(&there(), &here(), 0),
            Ok(told(state, 0)),
            "at {now}"
        );
    }
    host.now = NOW;

    // Received here: this chain's word, read by the record's expiry.
    host.processed.insert((channel(), 0), false);
    assert_eq!(
        host.carried(&there(), &here(), 0),
        Ok(said(state::RECEIVED))
    );
    assert!(
        host.queries
            .last()
            .unwrap()
            .contains(&format!("expires: \"{}\"", NOW + DAY)),
        "{:?}",
        host.queries.last()
    );

    for (at, method, path) in &host.asked {
        assert!(at == RELAY_HOST || at == MERKLE_HOST, "{at}");
        assert_eq!(method, "POST");
        assert!(path.starts_with("query { "), "{path}");
    }
    assert!(
        host.asked.iter().any(|(at, _, _)| at == RELAY_HOST)
            && host.asked.iter().any(|(at, _, _)| at == MERKLE_HOST)
    );
    assert_eq!(host.unplayed, Vec::<String>::new());
}

/// ON THE SENDING CHAIN: not sent, or sent. Nobody else is asked.
#[test]
fn on_the_sending_chain() {
    let mut host = Host::start("alice").with_provider();
    assert_eq!(
        host.carried(&here(), &there(), 0),
        Ok(said(state::NOT_SENT))
    );
    host.sent.push((there(), 3));
    assert_eq!(host.carried(&here(), &there(), 0), Ok(said(state::SENT)));
    assert_eq!(
        host.carried(&here(), &there(), 3),
        Ok(said(state::NOT_SENT))
    );
    assert_eq!(
        host.carried(&here(), &third(), 0),
        Ok(said(state::NOT_SENT))
    );
    assert_eq!((host.asked.len(), host.unplayed.clone()), (0, vec![]));
}

/// A PROVIDER IS ENTERED BY THE USER, for the app whose page asks, and
/// is a host name: not a link, not an address. Another app's page
/// neither sees nor changes it.
#[test]
fn a_provider_is_entered_for_the_app_that_asks() {
    let mut host = Host::start("alice");
    assert_eq!(host.provider("bridge", &there()), Ok(String::new()));
    assert_eq!(
        host.set_provider("bridge", &there(), "  Other.Example:8443 "),
        Ok(())
    );
    assert_eq!(host.provider("bridge", &there()), Ok(ROOT.to_string()));
    assert_eq!(
        host.provider("bridge", &third()),
        Ok(String::new()),
        "for that chain only"
    );
    // Another app's page.
    assert_eq!(host.provider("wallet", &there()), Ok(String::new()));
    assert_eq!(
        host.set_provider("wallet", &there(), "evil.example"),
        Ok(())
    );
    assert_eq!(host.provider("bridge", &there()), Ok(ROOT.to_string()));
    // Removed.
    assert_eq!(host.set_provider("wallet", &there(), ""), Ok(()));
    assert_eq!(host.provider("wallet", &there()), Ok(String::new()));

    for wrong in [
        "https://other.example",
        "other.example/path",
        "10.0.0.1",
        "[::1]",
        "localhost",
        "other.example:0",
        "other.example:99999",
        "other..example",
        "-a.example",
        "a b.example",
        "other.example:",
    ] {
        let why = host.set_provider("bridge", &there(), wrong).unwrap_err();
        assert!(
            why.contains("a provider is named by its host"),
            "{wrong}: {why}"
        );
    }
    assert!(host
        .set_provider("bridge", "abc", ROOT)
        .unwrap_err()
        .contains("32 bytes"));
    assert_eq!(
        host.provider("bridge", &there()),
        Ok(ROOT.to_string()),
        "a refused entry changes nothing"
    );
    assert_eq!(host.asked.len(), 0, "entering a provider contacts nobody");
}

/// A HOST THAT IS NOT ON THE USER'S LIST is not contacted, and the page
/// is told which host to allow and that there are two. The list is for
/// the app whose page asks: what the user allowed for another app's page
/// does not count.
#[test]
fn a_host_not_on_the_list_is_named_to_the_page() {
    let mut host = Host::start("alice");
    host.set_provider("bridge", &there(), ROOT).unwrap();
    host.other
        .messages
        .insert(0, (message(0, "bridge", b"x"), 128, true));
    host.other.irreversible = 128;
    // Allowed for another app's page only.
    host.allowed
        .push(("wallet".into(), "relay".into(), RELAY_HOST.into()));
    for why in [
        host.carried(&there(), &here(), 0).unwrap_err(),
        host.prove_into("bridge", &there(), 0).unwrap_err(),
    ] {
        assert!(why.starts_with("not-allowed: "), "{why}");
        assert!(
            why.contains(RELAY_HOST) && why.contains("for bridge through relay"),
            "{why}"
        );
        assert!(
            why.contains("relay.<provider> and merkle.<provider>")
                && why.contains("each is its own entry"),
            "{why}"
        );
    }
    // The first of the two allowed: the second is named.
    host.allowed
        .push(("bridge".into(), "relay".into(), RELAY_HOST.into()));
    let why = host.prove_into("bridge", &there(), 0).unwrap_err();
    assert!(
        why.starts_with("not-allowed: ") && why.contains(MERKLE_HOST),
        "{why}"
    );
    // Both: fetched.
    host.allowed
        .push(("bridge".into(), "relay".into(), MERKLE_HOST.into()));
    assert!(host.prove_into("bridge", &there(), 0).is_ok());
}

/// `prove_into` PROVES A MESSAGE INTO THE CALLER'S TRANSACTION: it
/// attaches the evidence to that transaction (each claim's 32-byte
/// digest for `verify-rly`, with the claim and its proof beside it) and
/// answers the claims and the message, which the caller puts in its own
/// `receive`. The plugin submits nothing.
#[test]
fn prove_into_attaches_the_evidence_and_answers_the_arguments() {
    let mut host = Host::start("alice").with_provider();
    let sent = message(0, "bridge", b"five tokens");
    host.other.messages.insert(0, (sent.clone(), 128, true));
    host.other.irreversible = 130;
    let proven = host.prove_into("bridge", &there(), 0).unwrap();
    assert_eq!(
        (proven.state.as_str(), hex(&proven.channel)),
        (state::READY, channel())
    );

    // WHAT IS ANSWERED: the first four arguments of receive(channel,
    // checkpoint?, events, record, body), each as its bytes. No body:
    // the record has its hash, and the caller has the body.
    let checkpoint: CheckpointClaim = psio::from_pssz(
        &proven
            .checkpoint
            .clone()
            .expect("this chain does not hold the checkpoint: its claim is given"),
    )
    .unwrap();
    let events: EventsClaim = psio::from_pssz(&proven.events).unwrap();
    assert_eq!(
        (
            checkpoint.checkpoint,
            events.checkpoint,
            psio::from_pssz::<Record>(&proven.record).unwrap()
        ),
        (128, 128, sent.clone())
    );
    assert_eq!(proven.record.len(), 129);
    // The checkpoint's proof was asked for from the changes this chain
    // has followed on that channel (3).
    assert!(host.asked.iter().any(|(at, _, path)| at == MERKLE_HOST
        && path.contains("checkpoint(number: 128, changesKnown: 3)")));

    // WHAT IS ATTACHED, to the caller's transaction and no other: for
    // each claim answered, in their order (a piece a call).
    assert!(host
        .attached
        .iter()
        .all(|(tx, pieces)| *tx == Host::TX && pieces.len() == 1));
    let evidence: Vec<Evidence> = host
        .attached
        .iter()
        .flat_map(|(_, pieces)| pieces.clone())
        .collect();
    assert_eq!(evidence.len(), 2);
    let claims = [
        RelayClaim::Checkpoint(checkpoint),
        RelayClaim::Events(events),
    ];
    for (piece, claim) in evidence.iter().zip(&claims) {
        assert_eq!(piece.verify_service, VERIFY_RLY, "relay's own verifier");
        assert_eq!(
            piece.claim,
            claim.digest().to_vec(),
            "32 bytes: the digest of the claim answered"
        );
        let beside: ClaimProof = psio::from_pssz(&piece.proof).unwrap();
        assert_eq!(&beside.claim, claim);
    }

    // THE CHECKPOINT HELD HERE: no checkpoint claim, one piece.
    host.checkpoints.push((channel(), 128));
    let before = host.attached.len();
    let proven = host.prove_into("bridge", &there(), 0).unwrap();
    assert!(proven.checkpoint.is_none());
    assert_eq!(host.attached.len(), before + 1);

    // EXPIRED, by this chain's clock: said, for the caller to act on.
    host.now = NOW + DAY;
    assert_eq!(
        host.prove_into("bridge", &there(), 0).unwrap().state,
        state::EXPIRED
    );

    assert_eq!(
        (host.submitted.len(), host.unplayed.clone()),
        (0, vec![]),
        "no transaction of its own, no question, no other plugin"
    );
}

/// A VOID AND A NOTICE ARE RELAY'S OWN: the plugin submits `relay.void`
/// with its proof for a message that has expired by this chain's clock,
/// for any service's message, on the channel THAT service listens on;
/// and `relay.notify` with the voided message for one that was voided.
#[test]
fn void_and_notify_are_relays_own_transactions() {
    let mut host = Host::start("alice").with_provider();
    let sent = message(0, "bridge", b"five tokens");
    host.other.messages.insert(0, (sent.clone(), 128, true));
    host.other.irreversible = 130;
    // Not expired: nothing is submitted.
    assert_eq!(
        host.void("bridge", &there(), 0).unwrap_err(),
        "that message has not expired: the service it is for can still receive it"
    );
    assert_eq!(
        host.notify("bridge", &there(), 0).unwrap_err(),
        "that message was not voided here"
    );
    assert_eq!(host.submitted.len(), 0);

    host.now = NOW + DAY;
    assert_eq!(host.void("bridge", &there(), 0), Ok(()));
    let (actions, evidence) = host.submitted[0].clone();
    assert_eq!(
        (actions.len(), actions[0].method, evidence.len()),
        (1, method!("void"), 2)
    );
    let (of, checkpoint, events, voided): ([u8; 32], Option<CheckpointClaim>, EventsClaim, Record) =
        psio::from_pssz(&actions[0].data).unwrap();
    assert_eq!((of, voided), (id(0x11), sent.clone()));
    assert_eq!(
        evidence[0].claim,
        RelayClaim::Checkpoint(checkpoint.unwrap())
            .digest()
            .to_vec()
    );
    assert_eq!(
        evidence[1].claim,
        RelayClaim::Events(events).digest().to_vec()
    );
    assert!(evidence
        .iter()
        .all(|piece| piece.verify_service == VERIFY_RLY));
    assert_eq!(
        host.attached.len(),
        0,
        "its own transaction: nothing joined"
    );

    // After the window: said, and nothing submitted.
    host.now = NOW + 8 * DAY;
    assert_eq!(
        host.void("bridge", &there(), 0).unwrap_err(),
        "the time in which that message could be voided has passed"
    );
    assert_eq!(host.submitted.len(), 1);

    // THE NOTICE AGAIN, once this chain holds the void: the voided
    // message is brought from the provider.
    host.processed.insert((channel(), 0), true);
    assert_eq!(host.notify("bridge", &there(), 0), Ok(()));
    let (actions, evidence) = host.submitted[1].clone();
    assert_eq!((actions[0].method, evidence.len()), (method!("notify"), 0));
    assert_eq!(
        psio::from_pssz::<([u8; 32], u64)>(&actions[0].data).unwrap(),
        (id(0x11), 0)
    );

    // ANOTHER APP'S PAGE voids the bridge's message: on the bridge's
    // channel, which is the message's own.
    host.set_provider("wallet", &there(), ROOT).unwrap();
    for at in [RELAY_HOST, MERKLE_HOST] {
        host.allowed
            .push(("wallet".into(), "relay".into(), at.into()));
    }
    host.other
        .messages
        .insert(1, (message(1, "bridge", b"six"), 128, true));
    host.now = NOW + DAY;
    assert_eq!(host.void("wallet", &there(), 1), Ok(()));
    let (of, _, _, _): ([u8; 32], Option<CheckpointClaim>, EventsClaim, Record) =
        psio::from_pssz(&host.submitted[2].0[0].data).unwrap();
    assert_eq!(of, id(0x11));
    // A message for a service that listens on no channel is not voided.
    host.other
        .messages
        .insert(2, (message(2, "shop", b"x"), 128, true));
    assert!(host
        .void("wallet", &there(), 2)
        .unwrap_err()
        .starts_with("no-channel: shop has declared no channel"));
    assert_eq!(host.unplayed, Vec::<String>::new());
}

/// WHAT `prove_into` REFUSES, each in words with a kind a caller can
/// read: the caller's service listens to that chain on no channel; no
/// provider; not sent; not ready; and a message that is for another
/// service than the caller's.
#[test]
fn prove_into_says_why_it_cannot() {
    let mut host = Host::start("alice");
    let why = host.prove_into("bridge", &there(), 0).unwrap_err();
    assert!(
        why.starts_with("no-provider: ") && why.contains(&there()),
        "{why}"
    );
    let why = host.prove_into("wallet", &there(), 0).unwrap_err();
    assert!(
        why.starts_with("no-channel: wallet has declared no channel for chain")
            && why.contains("this chain has endorsed none, and none was named"),
        "{why}"
    );
    assert_eq!((host.asked.len(), host.attached.len()), (0, 0));

    let mut host = host.with_provider();
    assert_eq!(
        host.prove_into("bridge", &there(), 0).unwrap_err(),
        "not-ready: that message has not been sent"
    );
    host.other
        .messages
        .insert(0, (message(0, "bridge", b"x"), 128, false));
    assert_eq!(
        host.prove_into("bridge", &there(), 0).unwrap_err(),
        "not-ready: that message can be proven once block 128 of its chain is final (now: 100)"
    );
    host.other.messages.get_mut(&0).unwrap().2 = true;
    assert!(
        host.prove_into("bridge", &there(), 0)
            .unwrap_err()
            .starts_with("not-ready: "),
        "proven, and its checkpoint not final"
    );
    host.other.irreversible = 128;
    assert!(host.prove_into("bridge", &there(), 0).is_ok());

    // ANOTHER SERVICE'S MESSAGE is not the caller's to receive.
    host.other
        .messages
        .insert(1, (message(1, "wallet", b"the wallet's"), 128, true));
    assert_eq!(
        host.prove_into("bridge", &there(), 1).unwrap_err(),
        "that message is not for bridge"
    );
    assert!(host
        .prove_into("bridge", &here(), 0)
        .unwrap_err()
        .contains("from one chain to another"));
    assert_eq!(
        host.attached.len(),
        2,
        "evidence was attached for the one message that was proven: its two claims"
    );
    assert_eq!((host.submitted.len(), host.unplayed.clone()), (0, vec![]));
}

/// A MESSAGE WHOSE CHECKPOINT IS NOT FINAL IS PROVEN BY ITS OWN BLOCK
/// (RECENT-PROOF.md): the block claim and the claim of the block's
/// events are attached, and the arguments answered are the same four.
/// Once the checkpoint is final it is used instead.
#[test]
fn prove_into_uses_the_messages_own_block_until_its_checkpoint_is_final() {
    let mut host = Host::start("alice").with_provider();
    let sent = message(0, "bridge", b"at once");
    host.other.messages.insert(0, (sent.clone(), 128, false));
    // The provider's node keeps the block and cannot prove it final yet.
    host.other.by_block.insert(0, (101, false));
    let why = host.prove_into("bridge", &there(), 0).unwrap_err();
    assert_eq!(why, "not-ready: that message's block 101 is not proven final yet: this node holds no proof yet that the block is irreversible");
    assert_eq!(host.attached.len(), 0);

    host.other.by_block.insert(0, (101, true));
    let proven = host.prove_into("bridge", &there(), 0).unwrap();
    let of_block: CheckpointClaim = psio::from_pssz(
        &proven
            .checkpoint
            .clone()
            .expect("the block's root is not held here: its claim is given"),
    )
    .unwrap();
    let events: EventsClaim = psio::from_pssz(&proven.events).unwrap();
    assert_eq!(
        (
            of_block.checkpoint,
            events.checkpoint,
            of_block.rangeRoot,
            psio::from_pssz::<Record>(&proven.record).unwrap()
        ),
        (101, 101, events.rangeRoot, sent.clone())
    );
    let evidence: Vec<Evidence> = host
        .attached
        .iter()
        .flat_map(|(_, pieces)| pieces.clone())
        .collect();
    let claims = [
        RelayClaim::Block(of_block),
        RelayClaim::BlockEvents(events.clone()),
    ];
    assert_eq!(evidence.len(), 2);
    for (piece, claim) in evidence.iter().zip(&claims) {
        assert_eq!(piece.claim, claim.digest().to_vec());
        assert_eq!(
            &psio::from_pssz::<ClaimProof>(&piece.proof).unwrap().claim,
            claim
        );
    }

    // THE BLOCK'S ROOT HELD HERE: no block claim, one piece.
    host.attached.clear();
    host.block_roots.push((channel(), 101));
    let proven = host.prove_into("bridge", &there(), 0).unwrap();
    assert!(proven.checkpoint.is_none());
    assert_eq!(host.attached.len(), 1);

    // THE CHECKPOINT FINAL: it is what is used, and the block is not asked for.
    host.attached.clear();
    host.asked.clear();
    host.other.messages.get_mut(&0).unwrap().2 = true;
    host.other.irreversible = 128;
    let proven = host.prove_into("bridge", &there(), 0).unwrap();
    let checkpoint: CheckpointClaim = psio::from_pssz(&proven.checkpoint.unwrap()).unwrap();
    assert_eq!(checkpoint.checkpoint, 128);
    assert!(!host
        .asked
        .iter()
        .any(|(_, _, path)| path.contains("blockProofs(")));
}

/// THE CHANNEL HERE FOR A CHAIN WHOSE PRODUCERS NOW HELD ARE THESE: this
/// chain's own word, by the consensus a descent claim names. Nobody
/// outside is asked.
#[test]
fn the_channel_of_a_chain_is_found_by_the_producers_it_now_holds() {
    let mut host = Host::start("alice");
    assert_eq!(
        host.channel_with("bridge", &there(), &hex(&id(0x55))),
        Ok(Some(channel()))
    );
    // Upper case is the same hash.
    assert_eq!(
        host.channel_with(
            "bridge",
            &there().to_uppercase(),
            &hex(&id(0x55)).to_uppercase()
        ),
        Ok(Some(channel()))
    );
    // Other producers; another chain.
    assert_eq!(
        host.channel_with("bridge", &there(), &hex(&id(0x57))),
        Ok(None)
    );
    assert_eq!(
        host.channel_with("bridge", &third(), &hex(&id(0x55))),
        Ok(None)
    );
    // A channel no service has declared is found as well.
    host.channels.push((chain(0x12), 0, false));
    assert_eq!(
        host.channel_with("bridge", &there(), &hex(&id(0x56))),
        Ok(Some(chain(0x12)))
    );
    assert!(host
        .channel_with("bridge", &there(), "55")
        .unwrap_err()
        .contains("32 bytes"));
    assert_eq!(
        (host.asked.len(), host.attached.len(), host.submitted.len()),
        (0, 0, 0)
    );
}

/// ON THE SENDING CHAIN, A MESSAGE'S PROOF AND THE CHAIN'S OWN CLAIM ARE
/// THIS CHAIN'S OWN WORD: `export_proof` and `own_claim` ask relay's own
/// queries and nothing else. NO PROVIDER IS ENTERED AND NO OUTSIDE HOST
/// IS ON THE LIST, and none is needed: a page in a browser can call them
/// on the first press.
#[test]
fn export_proof_and_own_claim_ask_only_this_chains_relay() {
    // (`Host::start` enters no provider and allows no host.)
    let mut host = Host::start("alice");
    let proof = psio::to_pssz(&handed(&message(0, "bridge", b"x"), id(0x55)));
    host.exports.insert(0, Ok(proof.clone()));
    host.exports.insert(1, Err("not-ready: that message's block 101 is not proven final yet: this node holds no proof yet that the block is irreversible".into()));
    assert_eq!(host.export_proof("bridge", &there(), 0), Ok(proof));
    // Not ready, as that kind, with the service's words.
    assert_eq!(host.export_proof("bridge", &there(), 1).unwrap_err(), "not-ready: that message's block 101 is not proven final yet: this node holds no proof yet that the block is irreversible");
    assert_eq!(
        host.export_proof("bridge", &there(), 2).unwrap_err(),
        "not-ready: that message has not been sent"
    );
    assert!(host
        .export_proof("bridge", &here(), 0)
        .unwrap_err()
        .contains("from one chain to another"));

    host.own_claim = b"the claim of descent with its proof".to_vec();
    assert_eq!(
        host.own_claim("bridge"),
        Ok(b"the claim of descent with its proof".to_vec())
    );

    // Nobody outside was asked, nothing attached, nothing submitted; and
    // a provider entered for this chain itself changes nothing.
    assert_eq!(
        (host.asked.len(), host.attached.len(), host.submitted.len()),
        (0, 0, 0)
    );
    host.set_provider("bridge", &here(), ROOT).unwrap();
    assert!(host.export_proof("bridge", &there(), 0).is_ok() && host.own_claim("bridge").is_ok());
    assert_eq!(host.asked.len(), 0);
}

/// A message with its whole proof as the sending chain's page hands it
/// over: by its own block, from the consensus `from`.
fn handed(record: &Record, from: [u8; 32]) -> relay_core::MessageProof {
    let leaf = relay_core::message_leaf(&record.toChain, record.seq, &psio::to_pssz(record));
    let events = EventsClaim {
        chain: record.fromChain,
        checkpoint: 101,
        rangeRoot: id(0x66).into(),
        leaves: vec![leaf],
    };
    let of_block = CheckpointClaim {
        chain: record.fromChain,
        fromConsensus: from.into(),
        toConsensus: from.into(),
        changes: 0,
        checkpoint: 101,
        rangeRoot: id(0x66).into(),
    };
    relay_core::MessageProof {
        record: record.clone(),
        root: ClaimProof {
            claim: RelayClaim::Block(of_block),
            proof: RelayProof::Block(Default::default()),
        },
        events: ClaimProof {
            claim: RelayClaim::BlockEvents(events),
            proof: RelayProof::Events(EventsProof::default()),
        },
    }
}

/// THE PROOF HANDED OVER AS BYTES (the bridge's flow: fetched on the
/// sending chain, passed to this chain's page): `prove_from` attaches it
/// and answers the same four arguments, and ASKS NOBODY OUTSIDE. What the
/// bytes say is read first: another chain's claims, another message, a
/// message for another service or another chain, too many bytes, a proof
/// from another consensus: each refused in words, nothing attached.
#[test]
fn prove_from_takes_the_proof_as_bytes_and_asks_nobody_outside() {
    // No provider entered and no host allowed: none is needed.
    let mut host = Host::start("alice");
    let sent = message(0, "bridge", b"at once");
    let good = handed(&sent, id(0x55));
    let proven = host.prove_from("bridge", &psio::to_pssz(&good)).unwrap();
    assert_eq!(
        (proven.state.as_str(), hex(&proven.channel)),
        (state::READY, channel())
    );
    let of_block: CheckpointClaim = psio::from_pssz(&proven.checkpoint.clone().unwrap()).unwrap();
    let events: EventsClaim = psio::from_pssz(&proven.events).unwrap();
    assert_eq!(
        (
            of_block.checkpoint,
            events.checkpoint,
            psio::from_pssz::<Record>(&proven.record).unwrap()
        ),
        (101, 101, sent.clone())
    );
    let evidence: Vec<Evidence> = host
        .attached
        .iter()
        .flat_map(|(_, pieces)| pieces.clone())
        .collect();
    assert_eq!(evidence.len(), 2);
    assert_eq!(
        (evidence[0].claim.clone(), evidence[1].claim.clone()),
        (
            good.root.claim.digest().to_vec(),
            good.events.claim.digest().to_vec()
        )
    );
    assert!(host.attached.iter().all(|(tx, _)| *tx == Host::TX));
    assert_eq!(host.asked.len(), 0, "nobody outside was asked");

    // The block's root held here: one piece, no root claim.
    host.attached.clear();
    host.block_roots.push((channel(), 101));
    assert!(host
        .prove_from("bridge", &psio::to_pssz(&good))
        .unwrap()
        .checkpoint
        .is_none());
    assert_eq!(host.attached.len(), 1);
    host.block_roots.clear();
    host.attached.clear();

    // REFUSED, each in words:
    let refused = |host: &mut Host, app: &str, bytes: Vec<u8>, why: &str| {
        let said = host.prove_from(app, &bytes).unwrap_err();
        assert!(said.contains(why), "{said}\nexpected: {why}");
    };
    refused(
        &mut host,
        "bridge",
        vec![0u8; 32 * 1024 + 1],
        "at most 32 KiB",
    );
    refused(
        &mut host,
        "bridge",
        b"not a proof".to_vec(),
        "not a message with its proof",
    );
    refused(
        &mut host,
        "wallet",
        psio::to_pssz(&good),
        "that message is not for wallet",
    );
    // For another chain than this one.
    let mut elsewhere = sent.clone();
    elsewhere.toChain = id(0xcc).into();
    refused(
        &mut host,
        "bridge",
        psio::to_pssz(&handed(&elsewhere, id(0x55))),
        "that message is not for this chain",
    );
    // Claims about another chain than the message's.
    let mut lying = good.clone();
    if let RelayClaim::Block(claim) = &mut lying.root.claim {
        claim.chain = id(0xcc).into();
    }
    refused(
        &mut host,
        "bridge",
        psio::to_pssz(&lying),
        "about another chain than the message's",
    );
    // Another message's leaf.
    let mut other = handed(&message(1, "bridge", b"another"), id(0x55));
    other.record = sent.clone();
    refused(
        &mut host,
        "bridge",
        psio::to_pssz(&other),
        "the proof is not of that message",
    );
    // A root that is not the one its events are under.
    let mut mixed = good.clone();
    if let RelayClaim::Block(claim) = &mut mixed.root.claim {
        claim.rangeRoot = id(0x67).into();
    }
    refused(
        &mut host,
        "bridge",
        psio::to_pssz(&mixed),
        "the proof is not of that message",
    );
    // A checkpoint claim beside a claim of one block's events.
    let mut kinds = good.clone();
    if let RelayClaim::Block(claim) = kinds.root.claim.clone() {
        kinds.root.claim = RelayClaim::Checkpoint(claim);
    }
    refused(
        &mut host,
        "bridge",
        psio::to_pssz(&kinds),
        "not of the root its events are under",
    );
    // From another consensus than this chain holds for the channel.
    let said = host
        .prove_from("bridge", &psio::to_pssz(&handed(&sent, id(0x56))))
        .unwrap_err();
    assert_eq!(said, "not-ready: the proof starts from another consensus than this chain holds for the channel: ask for it again with 3 changes known");
    assert_eq!(
        (host.attached.len(), host.asked.len(), host.submitted.len()),
        (0, 0, 0)
    );
}

/// A PROVIDER'S ANSWERS ARE NOT TRUSTED: one that is another chain, that
/// gives another message than the one asked for, or a claim about
/// another chain, is refused in words and nothing is handed on.
#[test]
fn a_provider_that_lies_gets_nothing_handed_on() {
    let mut host = Host::start("alice").with_provider();
    host.other
        .messages
        .insert(0, (message(0, "bridge", b"x"), 128, true));
    host.other.irreversible = 128;

    // It says it is another chain.
    host.other.id = third();
    for why in [
        host.prove_into("bridge", &there(), 0).unwrap_err(),
        host.carried(&there(), &here(), 0).unwrap_err(),
    ] {
        assert!(
            why.contains("other.example:8443 is not a provider of chain")
                && why.contains("another chain"),
            "{why}"
        );
    }
    host.other.id = there();

    // Another message under the key asked for: another number, another
    // chain it is for, another chain it is from.
    let honest = message(0, "bridge", b"x");
    for lie in [
        Record {
            seq: 5,
            ..honest.clone()
        },
        Record {
            toChain: id(0xcc).into(),
            ..honest.clone()
        },
        Record {
            fromChain: id(0xcc).into(),
            ..honest.clone()
        },
    ] {
        host.other.messages.insert(0, (lie, 128, true));
        assert!(host
            .prove_into("bridge", &there(), 0)
            .unwrap_err()
            .contains("gave another message than the one asked for"));
        assert!(host
            .carried(&there(), &here(), 0)
            .unwrap_err()
            .contains("gave another message than the one asked for"));
    }
    host.other.messages.insert(0, (honest, 128, true));

    // Claims about another chain.
    host.other.claims_about = id(0xcc);
    assert!(host
        .prove_into("bridge", &there(), 0)
        .unwrap_err()
        .contains("gave a claim about another chain"));
    assert_eq!(host.attached.len(), 0, "nothing was attached for any of it");
    host.other.claims_about = id(0xbb);
    assert!(host.prove_into("bridge", &there(), 0).is_ok());
}

/// A PROOF NEEDS NO DECLARATION. A first receive from a chain, for a
/// service that has declared no channel for it yet: the proof is made
/// for the channel the caller names, or else the one this chain
/// endorsed, and attached; the service declares its channel in the very
/// action that accepts. So a first receive is the caller's one
/// transaction after the user's provider is entered, not one more to
/// declare first. A channel that is not one of that chain is refused.
#[test]
fn a_first_receive_needs_no_declaration() {
    let mut host = Host::start("alice").with_provider();
    host.listens.clear();
    host.channels.push((chain(0x21), 2, false));
    host.other
        .messages
        .insert(0, (message(0, "bridge", b"first"), 128, true));
    host.other.irreversible = 128;

    // Nothing declared, nothing endorsed, nothing named.
    let why = host.prove_into("bridge", &there(), 0).unwrap_err();
    assert!(
        why.starts_with("no-channel: bridge has declared no channel"),
        "{why}"
    );
    assert_eq!(host.attached.len(), 0);

    // NAMED by the caller.
    let proven = host
        .prove_on("bridge", &there(), 0, Some(&chain(0x21)))
        .unwrap();
    assert_eq!(
        (hex(&proven.channel), proven.state.as_str()),
        (chain(0x21), state::READY)
    );
    assert_eq!(
        host.attached.len(),
        2,
        "the checkpoint's and the events' evidence, for that channel"
    );
    // The checkpoint's proof starts from what this chain has followed on
    // THAT channel (2 changes).
    assert!(host
        .asked
        .iter()
        .any(|(_, _, query)| query.contains("checkpoint(number: 128, changesKnown: 2)")));
    // One that is not a channel of that chain here.
    let why = host
        .prove_on("bridge", &there(), 0, Some(&chain(0x99)))
        .unwrap_err();
    assert!(
        why.starts_with("no-channel: ") && why.contains("is not a channel of chain"),
        "{why}"
    );

    // ENDORSED by this chain: used when none is named.
    host.channels[0].2 = true;
    assert_eq!(
        hex(&host.prove_into("bridge", &there(), 0).unwrap().channel),
        chain(0x21)
    );
    // DECLARED by the service: that one, before the endorsed one.
    host.listens
        .insert(("bridge".into(), there()), (channel(), 3));
    assert_eq!(
        hex(&host.prove_into("bridge", &there(), 0).unwrap().channel),
        channel()
    );
    assert_eq!((host.submitted.len(), host.unplayed.clone()), (0, vec![]));
}

/// A CHANNEL AS A PAGE SHOWS IT: the two things known of it. What its
/// chain calls itself, as this chain holds it proven (with the time it
/// was said and the other channels that hold the same name), and the DNS
/// name the user entered for that chain. Nobody outside is asked.
#[test]
fn a_channel_is_described_by_its_proven_name_and_the_users_provider() {
    let mut host = Host::start("alice");
    let unnamed = Described {
        channel: b(&channel()),
        chain: b(&there()),
        name: String::new(),
        profile: Vec::new(),
        name_time: 0,
        same_name: vec![],
        provider: String::new(),
    };
    assert_eq!(host.described("bridge", &there()), Ok(unnamed.clone()));

    host.names
        .insert(channel(), ("alpha".into(), 1_700_000_000, 2));
    host.set_provider("bridge", &there(), ROOT).unwrap();
    let named = Described {
        name: "alpha".into(),
        name_time: 1_700_000_000,
        provider: ROOT.into(),
        ..unnamed
    };
    assert_eq!(host.described("bridge", &there()), Ok(named.clone()));

    // ANOTHER CHANNEL HERE HOLDS THE SAME NAME: the page is told, so that
    // it does not show the name alone.
    host.channels.push((chain(0x21), 0, false));
    host.names
        .insert(chain(0x21), ("alpha".into(), 1_600_000_000, 1));
    assert_eq!(
        host.described("bridge", &there()),
        Ok(Described {
            same_name: vec![b(&chain(0x21))],
            ..named
        })
    );
    // The provider is the asking app's own entry: another app has none.
    assert!(host
        .described("wallet", &there())
        .unwrap_err()
        .starts_with("no-channel: "));
    assert_eq!(
        (
            host.asked.len(),
            host.submitted.len(),
            host.unplayed.clone()
        ),
        (0, 0, vec![])
    );
}

/// `set_name` PROVES WHAT THE OTHER CHAIN CALLS ITSELF: it fetches the
/// name event of that chain's Branding service and its proof from the
/// provider, and submits relay's own `setName` with the event's serial,
/// time and name. Nothing is sent when the channel holds that event or a
/// later one, or when no name can be proven yet.
#[test]
fn set_name_submits_relays_own_proof_of_the_name() {
    let mut host = Host::start("alice").with_provider();
    assert!(host
        .set_name("bridge", &there())
        .unwrap_err()
        .starts_with("not-ready: no name of that chain can be proven"));
    let said = NameEvent {
        serial: 3,
        time: 1_700_000_000,
        name: "alpha".into(),
        profile: relay_core::content_id(b"alpha's profile"),
    };
    host.other.name = Some((said.clone(), 128));
    // Proven, and its checkpoint not final yet.
    host.other.irreversible = 127;
    assert!(host
        .set_name("bridge", &there())
        .unwrap_err()
        .starts_with("not-ready: "));
    assert_eq!(host.submitted.len(), 0);

    host.other.irreversible = 128;
    assert_eq!(host.set_name("bridge", &there()), Ok(()));
    let (actions, evidence) = host.submitted[0].clone();
    assert_eq!(
        (actions.len(), actions[0].method, evidence.len()),
        (1, method!("setName"), 2)
    );
    let (of, checkpoint, events, serial, time, name): (
        [u8; 32],
        Option<CheckpointClaim>,
        EventsClaim,
        u32,
        i64,
        String,
    ) = psio::from_pssz(&actions[0].data).unwrap();
    assert_eq!(
        (of, serial, time, name.as_str()),
        (id(0x11), 3, 1_700_000_000, "alpha")
    );
    assert!(
        events.leaves.contains(&relay_core::name_leaf(&said)),
        "the leaf relay will compute is one the claim proves"
    );
    assert_eq!(
        evidence[0].claim,
        RelayClaim::Checkpoint(checkpoint.unwrap())
            .digest()
            .to_vec()
    );
    assert_eq!(
        evidence[1].claim,
        RelayClaim::Events(events).digest().to_vec()
    );
    assert!(evidence
        .iter()
        .all(|piece| piece.verify_service == VERIFY_RLY));

    // The channel holds that event, or a later one: nothing is sent.
    for held in [3, 4] {
        host.names
            .insert(channel(), ("alpha".into(), 1_700_000_000, held));
        assert_eq!(host.set_name("bridge", &there()), Ok(()));
        assert_eq!(host.submitted.len(), 1);
    }
    // A PROVIDER THAT GIVES A NAME ITS PROOF DOES NOT COVER, or a claim
    // about another chain, gets nothing submitted.
    host.names.clear();
    host.other.claims_about = id(0xcc);
    assert!(host
        .set_name("bridge", &there())
        .unwrap_err()
        .contains("gave a claim about another chain"));
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.unplayed, Vec::<String>::new());
}

/// Another chain's claim of descent with its proof, as its page hands it
/// over: the chain `of`, its producers now `consensus`.
fn descent_of(of: [u8; 32], consensus: [u8; 32]) -> ClaimProof {
    let claim = relay_core::DescentClaim {
        chain: of.into(),
        consensus: consensus.into(),
        changes: 4,
        anyOneProducer: false,
        verifiers: Vec::new(),
    };
    ClaimProof {
        claim: RelayClaim::Descent(claim),
        proof: RelayProof::Descent(Default::default()),
    }
}

/// What a chain calls itself with its whole proof, as its page hands it
/// over: by a checkpoint, from the consensus `from`.
fn name_handed(of: [u8; 32], from: [u8; 32], serial: u32, name: &str) -> relay_core::NameProof {
    let event = NameEvent {
        serial,
        time: NOW - 50,
        name: name.to_string(),
        profile: relay_core::content_id(name.as_bytes()),
    };
    let events = EventsClaim {
        chain: of.into(),
        checkpoint: 208,
        rangeRoot: id(0x67).into(),
        leaves: vec![relay_core::name_leaf(&event)],
    };
    let of_root = CheckpointClaim {
        chain: of.into(),
        fromConsensus: from.into(),
        toConsensus: from.into(),
        changes: 0,
        checkpoint: 208,
        rangeRoot: id(0x67).into(),
    };
    relay_core::NameProof {
        event,
        root: ClaimProof {
            claim: RelayClaim::Checkpoint(of_root),
            proof: RelayProof::Checkpoint(Default::default()),
        },
        events: ClaimProof {
            claim: RelayClaim::Events(events),
            proof: RelayProof::Events(EventsProof::default()),
        },
    }
}

/// A PAGE REGISTERS AND NAMES ANOTHER NETWORK IN ONE TRANSACTION, FROM
/// BYTES THE OTHER NETWORK'S PAGE EXPORTED. The calling app opens the
/// transaction; relay's plugin attaches the evidence AND ADDS RELAY'S OWN
/// ACTIONS (`register`, then `setName` on the channel the registration
/// makes), each with its word that no question is needed; the caller adds
/// nothing of relay's. Nobody outside is asked and nothing is submitted
/// here. What is held already adds nothing; what the bytes do not say is
/// refused before anything is added.
#[test]
fn a_chain_is_registered_and_named_from_bytes_in_the_callers_transaction() {
    // No provider entered and no host allowed: none is needed.
    let mut host = Host::start("alice");
    // A chain this chain has no channel of, with producers it has not seen.
    let (of, consensus) = (id(0xcc), id(0x71));
    let claim = descent_of(of, consensus);
    let new = hex(&relay_core::channel_id(&of.into(), &consensus.into())[..]);
    let registered = host
        .register_from("bridge", &psio::to_pssz(&claim))
        .unwrap();
    assert_eq!(
        registered,
        Registered {
            channel: b(&new),
            chain: of.to_vec(),
            held: false
        }
    );
    let name = name_handed(of, consensus, 2, "gammanet");
    let named = host
        .set_name_from("bridge", &psio::to_pssz(&name), &hex(&registered.channel))
        .unwrap();
    assert_eq!(
        named,
        Named {
            held: false,
            serial: 2,
            time: NOW - 50,
            name: "gammanet".into(),
            profile: relay_core::content_id(b"gammanet")
        }
    );

    // THE EVIDENCE: the descent, then the name's root and its leaf, all on
    // the caller's transaction, each for relay's own verifier.
    let evidence: Vec<Evidence> = host
        .attached
        .iter()
        .flat_map(|(_, pieces)| pieces.clone())
        .collect();
    assert_eq!(
        evidence
            .iter()
            .map(|piece| piece.claim.clone())
            .collect::<Vec<_>>(),
        vec![
            claim.claim.digest().to_vec(),
            name.root.claim.digest().to_vec(),
            name.events.claim.digest().to_vec()
        ]
    );
    assert!(
        evidence
            .iter()
            .all(|piece| piece.verify_service == VERIFY_RLY)
            && host.attached.iter().all(|(tx, _)| *tx == Host::TX)
    );
    // RELAY'S OWN ACTIONS, in order, with the word: `register(chainId,
    // claim)`, then `setName(channel, checkpoint, events, serial, time, name)`.
    let RelayClaim::Descent(descent) = &claim.claim else {
        unreachable!()
    };
    let (RelayClaim::Checkpoint(root), RelayClaim::Events(events)) =
        (&name.root.claim, &name.events.claim)
    else {
        unreachable!()
    };
    let added: Vec<(u64, MethodNumber, Vec<u8>, u8)> = host
        .added
        .iter()
        .flat_map(|(tx, actions, how)| {
            actions
                .iter()
                .map(|action| (*tx, action.method, action.data.clone(), *how))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        added,
        vec![
            (
                Host::TX,
                method!("register"),
                psio::to_pssz(&(of, descent.clone())),
                1
            ),
            (
                Host::TX,
                method!("setName"),
                psio::to_pssz(&(
                    relay_core::unhex32(&new).unwrap(),
                    Some(root.clone()),
                    events.clone(),
                    2u32,
                    NOW - 50,
                    "gammanet".to_string(),
                    relay_core::content_id(b"gammanet")
                )),
                1
            ),
        ]
    );
    assert_eq!(
        (host.asked.len(), host.submitted.len(), host.unplayed.len()),
        (0, 0, 0),
        "nobody outside, nothing submitted, no question: {:?}",
        host.unplayed
    );

    // A CHANNEL HELD ALREADY: nothing is added, and it is said. (The
    // other chain's channel here holds the producers 0x55.)
    let (attached, added) = (host.attached.len(), host.added.len());
    let on = hex(&relay_core::channel_id(&id(0xbb).into(), &id(0x55).into())[..]);
    host.listens
        .insert(("bridge".to_string(), there()), (on.clone(), 3));
    let held = host
        .register_from("bridge", &psio::to_pssz(&descent_of(id(0xbb), id(0x55))))
        .unwrap();
    assert_eq!(
        held,
        Registered {
            channel: b(&on),
            chain: b(&there()),
            held: true
        }
    );
    assert_eq!((host.attached.len(), host.added.len()), (attached, added));
    // Its name: the root's claim goes with it (not held), from the
    // producers the channel holds.
    let theirs = name_handed(id(0xbb), id(0x55), 3, "betanet");
    assert!(
        !host
            .set_name_from("bridge", &psio::to_pssz(&theirs), &on)
            .unwrap()
            .held
    );
    assert_eq!(
        (host.attached.len(), host.added.len()),
        (attached + 2, added + 1)
    );
    // The checkpoint held here: the leaf's claim alone, and no root claim in the action.
    host.checkpoints.push((on.clone(), 208));
    assert!(
        !host
            .set_name_from("bridge", &psio::to_pssz(&theirs), &on)
            .unwrap()
            .held
    );
    assert_eq!(
        (host.attached.len(), host.added.len()),
        (attached + 3, added + 2)
    );
    let (RelayClaim::Events(their_events), last) =
        (&theirs.events.claim, host.added.last().unwrap())
    else {
        unreachable!()
    };
    assert_eq!(
        last.1[0].data,
        psio::to_pssz(&(
            relay_core::unhex32(&on).unwrap(),
            None::<CheckpointClaim>,
            their_events.clone(),
            3u32,
            NOW - 50,
            "betanet".to_string(),
            relay_core::content_id(b"betanet")
        ))
    );
    host.checkpoints.clear();
    // That name event held, or a later one: nothing is added.
    host.names
        .insert(on.clone(), ("betanet".into(), NOW - 50, 3));
    let (attached, added) = (host.attached.len(), host.added.len());
    assert!(
        host.set_name_from("bridge", &psio::to_pssz(&theirs), &on)
            .unwrap()
            .held
    );
    assert_eq!((host.attached.len(), host.added.len()), (attached, added));
    host.names.clear();

    // REFUSED, WITH NOTHING ADDED.
    let refused = |host: &mut Host, said: Result<String, String>, why: &str| {
        let said = said.unwrap_err();
        assert!(said.contains(why), "{said}");
        assert_eq!(
            (host.attached.len(), host.added.len()),
            (attached, added),
            "{why}"
        );
    };
    let big = vec![0u8; relay_core::MAX_MESSAGE_PROOF + 1];
    let said = host.register_from("bridge", &big).map(|_| String::new());
    refused(&mut host, said, "at most 32 KiB");
    let said = host
        .set_name_from("bridge", &big, &on)
        .map(|_| String::new());
    refused(&mut host, said, "at most 32 KiB");
    let said = host
        .register_from("bridge", b"not a claim")
        .map(|_| String::new());
    refused(&mut host, said, "not a chain's claim of descent");
    // A claim that is not of descent; this chain's own.
    let said = host
        .register_from("bridge", &psio::to_pssz(&theirs.root))
        .map(|_| String::new());
    refused(&mut host, said, "not a chain's claim of descent");
    let said = host
        .register_from("bridge", &psio::to_pssz(&descent_of(id(0xaa), id(0x71))))
        .map(|_| String::new());
    refused(&mut host, said, "does not register itself");
    // A name: other bytes, a name that is not the one proven, a channel
    // of another chain, a proof from other producers than the channel holds.
    let said = host
        .set_name_from("bridge", b"not a name", &on)
        .map(|_| String::new());
    refused(&mut host, said, "not a chain's name with its proof");
    let mut other_name = theirs.clone();
    other_name.event.name = "omega".into();
    let said = host
        .set_name_from("bridge", &psio::to_pssz(&other_name), &on)
        .map(|_| String::new());
    refused(&mut host, said, "the proof is not of that name");
    let said = host
        .set_name_from(
            "bridge",
            &psio::to_pssz(&name_handed(of, consensus, 2, "gammanet")),
            &on,
        )
        .map(|_| String::new());
    refused(&mut host, said, "of another chain than the name's");
    let said = host
        .set_name_from(
            "bridge",
            &psio::to_pssz(&name_handed(id(0xbb), id(0x58), 3, "betanet")),
            &on,
        )
        .map(|_| String::new());
    refused(
        &mut host,
        said,
        "not-ready: the proof starts from another consensus",
    );
    let said = host
        .set_name_from("bridge", &psio::to_pssz(&theirs), "55")
        .map(|_| String::new());
    refused(&mut host, said, "32 bytes");
    assert_eq!((host.asked.len(), host.submitted.len()), (0, 0));
}

/// ON THE CHAIN THAT IS NAMED, `export_name` asks relay's own query and
/// nothing else: no provider, no outside host.
#[test]
fn export_name_asks_only_this_chains_relay() {
    let mut host = Host::start("alice");
    assert_eq!(
        host.export_name("bridge", None).unwrap_err(),
        "not-ready: no name of this chain can be proven yet"
    );
    host.export_name = Ok(b"the name with its proof".to_vec());
    assert_eq!(
        host.export_name("bridge", None),
        Ok(b"the name with its proof".to_vec())
    );
    assert_eq!(
        host.export_name("bridge", Some(3)),
        Ok(b"the name with its proof".to_vec())
    );
    // The count is passed when given, and left to the chain when not.
    assert_eq!(host.export_name_asked, vec![None, None, Some(3)]);
    assert_eq!(
        (
            host.asked.len(),
            host.attached.len(),
            host.added.len(),
            host.submitted.len()
        ),
        (0, 0, 0, 0)
    );
}

/// THE NETWORKS THIS CHAIN KNOWS ARE THE CHAIN'S TO LIST, for any app's
/// page and any user: read through relay's own query, a page at a time,
/// with nothing kept on the device and nobody outside asked.
#[test]
fn the_networks_known_are_read_from_this_chain_a_page_at_a_time() {
    let mut host = Host::start("alice");
    let first = host.networks("bridge", 50, None).unwrap();
    assert_eq!(first.rows.len(), 2);
    assert!(first.more);
    assert_eq!(
        first.rows[0],
        Network {
            channel: b(&chain(0x11)),
            chain: b(&there()),
            name: "betanet".into(),
            name_time: NOW - 50,
            same_name: vec![b(&chain(0x13))],
            endorsed: true,
            any_one_producer: false,
            changes: 3,
            checkpoint: 208,
            checkpoint_time: NOW - 7,
            ..Network::default()
        }
    );
    // A channel with no name proven and no checkpoint held.
    assert_eq!(
        first.rows[1],
        Network {
            channel: b(&chain(0x12)),
            chain: b(&there()),
            changes: 3,
            ..Network::default()
        }
    );
    // The next page, after the last channel of the first; then no more.
    let second = host
        .networks(
            "bridge",
            50,
            Some(&hex(&first.rows[1].channel).to_uppercase()),
        )
        .unwrap();
    assert_eq!(
        (
            second.rows.len(),
            second.rows[0].channel.clone(),
            second.more
        ),
        (1, b(&chain(0x13)), false)
    );
    assert_eq!(
        host.networks("bridge", 1, None).unwrap(),
        Networks {
            rows: first.rows[..1].to_vec(),
            more: true
        }
    );
    // A page is at most 100, and at least one.
    host.networks("bridge", 5000, None).unwrap();
    host.networks("bridge", 0, None).unwrap();
    assert!(
        host.queries
            .iter()
            .rev()
            .take(2)
            .all(|query| query.contains("first: 100")
                || query.contains("first: 1)")
                || query.contains("first: 1,")),
        "{:?}",
        host.queries.last()
    );
    assert!(host
        .networks("bridge", 10, Some("55"))
        .unwrap_err()
        .contains("32 bytes"));
    // Another app's page reads the same.
    assert_eq!(host.networks("shop", 50, None).unwrap(), first);
    assert_eq!(
        (
            host.asked.len(),
            host.attached.len(),
            host.added.len(),
            host.submitted.len()
        ),
        (0, 0, 0, 0)
    );
}

/// WHEN ONE NETWORK WAS CONNECTED AND BY WHOM is read from this chain's
/// history through relay's own query: one read, for one channel. What the
/// node no longer keeps is empty, not an error.
#[test]
fn when_a_network_was_connected_and_by_whom_is_one_read_of_this_chain() {
    let mut host = Host::start("alice");
    assert_eq!(
        host.connected("bridge", &channel()),
        Ok(Connected {
            registered_by: "carol".into(),
            registered_time: NOW - 900,
            endorsed_time: Some(NOW - 600)
        })
    );
    assert_eq!(
        host.connected("bridge", &chain(0x12)),
        Ok(Connected {
            registered_by: "dave".into(),
            registered_time: NOW - 300,
            endorsed_time: None
        })
    );
    assert_eq!(
        host.connected("shop", &chain(0x77)),
        Ok(Connected::default())
    );
    assert!(host
        .connected("bridge", "55")
        .unwrap_err()
        .contains("32 bytes"));
    assert_eq!(
        host.queries
            .iter()
            .filter(|query| query.contains("connected("))
            .count(),
        3,
        "one read each"
    );
    assert_eq!(
        (
            host.asked.len(),
            host.attached.len(),
            host.added.len(),
            host.submitted.len()
        ),
        (0, 0, 0, 0)
    );
}

/// ANOTHER APP NEEDS A CONNECTION TO THE NETWORK AT AN ADDRESS. Where this
/// chain has one it is answered. Where it has none, relay's plugin writes
/// the request down, asks for relay's own page, and refuses with
/// `needs-user`; ON RELAY'S OWN PAGE the person connects it (relay's own
/// transaction: the registration and the name, with their evidence, from
/// what that network's relay exports) and is returned to the app that
/// asked. No other app's page connects, and nothing of a request is shown
/// to anybody but relay's own page.
#[test]
fn another_app_asks_for_a_connection_and_relays_own_page_makes_it() {
    let reached = |bytes: Vec<u8>| psio::from_pssz::<Reached>(&bytes).unwrap();
    let network = |bytes: Vec<u8>| psio::from_pssz::<Network>(&bytes).unwrap();
    let at = |address: &str| psio::to_pssz(&(address.to_string(),));
    let need = |address: &str, back: &str| psio::to_pssz(&(address.to_string(), back.to_string()));

    // A NETWORK THIS CHAIN IS CONNECTED TO, at an address this device has
    // for it: nobody outside is asked, and the connection is answered.
    let mut host = Host::start("alice").with_provider();
    let known = reached(host.call("bridge", "network_at", at(ROOT)).unwrap());
    assert_eq!(
        (
            known.address.as_str(),
            known.chain.clone(),
            known.networks.len(),
            known.networks[0].channel.clone()
        ),
        (ROOT, b(&there()), 1, b(&channel()))
    );
    assert_eq!(
        network(host.call("bridge", "need", need(ROOT, "/send")).unwrap()).channel,
        b(&channel())
    );
    assert_eq!((host.asked.len(), host.presented.len()), (0, 0));
    assert_eq!(
        psio::from_pssz::<Option<Network>>(
            &host
                .call("bridge", "network", psio::to_pssz(&(b(&channel()),)))
                .unwrap()
        )
        .unwrap()
        .map(|row| row.chain),
        Some(b(&there()))
    );
    assert_eq!(
        psio::from_pssz::<Option<Network>>(
            &host
                .call("bridge", "network", psio::to_pssz(&(b(&chain(0x77)),)))
                .unwrap()
        )
        .unwrap(),
        None
    );

    // A NETWORK IT IS NOT CONNECTED TO, at an address nobody entered: the
    // network there is asked which chain it is (one host, which must be on
    // the user's list for the asking app).
    let mut host = Host::start("alice");
    let (of, consensus) = (id(0xcc), id(0x71));
    host.other.id = hex(&of);
    let said = host.call("bridge", "network_at", at(ROOT)).unwrap_err();
    assert!(
        said.starts_with("not-allowed: ") && said.contains(RELAY_HOST),
        "{said}"
    );
    host.allowed
        .push(("bridge".into(), "relay".into(), RELAY_HOST.into()));
    assert_eq!(
        reached(host.call("bridge", "network_at", at(ROOT)).unwrap()),
        Reached {
            address: ROOT.into(),
            chain: of.to_vec(),
            networks: vec![]
        }
    );

    // NEEDED: written down, relay's page asked for, and the caller refused
    // with the id. Asked again: the same request, not another.
    let refused = host
        .call("bridge", "need", need(ROOT, "/send?to=bob"))
        .unwrap_err();
    assert!(refused.starts_with("needs-user: relay "), "{refused}");
    let request = refused
        .strip_prefix("needs-user: relay ")
        .unwrap()
        .split(':')
        .next()
        .unwrap()
        .to_string();
    assert_eq!(request.len(), 32);
    assert_eq!(host.presented, vec![("add".to_string(), request.clone())]);
    assert!(host
        .call("bridge", "need", need(ROOT, "/send?to=bob"))
        .unwrap_err()
        .contains(&request));
    // Where to return to is a path of the asker's; the asker is another app.
    for bad in ["https://evil.example/", "//evil.example", "send"] {
        assert!(
            host.call("bridge", "need", need(ROOT, bad))
                .unwrap_err()
                .contains("a path on the asking app's own site"),
            "{bad}"
        );
    }
    assert!(host
        .own("need", need(ROOT, "/x"))
        .unwrap_err()
        .contains("asked for by another app's page"));

    // THE REQUEST IS RELAY'S OWN PAGE'S TO SHOW: who asked, for which address.
    let asked: Wanted = psio::from_pssz(
        &host
            .own("wanted", psio::to_pssz(&(request.clone(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            asked.id.as_str(),
            asked.asker.as_str(),
            asked.address.as_str()
        ),
        (request.as_str(), "bridge", ROOT)
    );
    assert!(host
        .call("bridge", "wanted", psio::to_pssz(&(request.clone(),)))
        .unwrap_err()
        .contains("relay's own page"));
    assert!(host
        .own("wanted", psio::to_pssz(&("00".repeat(16),)))
        .unwrap_err()
        .contains("no such request"));

    // CONNECT, ON RELAY'S OWN PAGE, FROM WHAT THAT NETWORK'S PAGE EXPORTED
    // (the bytes are handed over: nobody outside is asked): ONE
    // transaction of relay's own registers and names, and the address is
    // kept for the chain.
    let claim = descent_of(of, consensus);
    let name = name_handed(of, consensus, 2, "gammanet");
    let with = |name: Option<&relay_core::NameProof>, provider: &str| {
        psio::to_pssz(&(
            psio::to_pssz(&claim),
            name.map(|name| psio::to_pssz(name)),
            provider.to_string(),
        ))
    };
    // WHAT THE BYTES SAY, shown before anything is signed: read only.
    let look = |claim: &relay_core::ClaimProof, name: Option<&relay_core::NameProof>| {
        psio::to_pssz(&(psio::to_pssz(claim), name.map(|name| psio::to_pssz(name))))
    };
    let said: Offered =
        psio::from_pssz(&host.own("offered", look(&claim, Some(&name))).unwrap()).unwrap();
    assert_eq!(
        said,
        Offered {
            chain: of.to_vec(),
            this_network: false,
            channel: None,
            name: "gammanet".into(),
            profile: relay_core::content_id(b"gammanet"),
            changes: 4,
            any_one_producer: false
        }
    );
    let said: Offered = psio::from_pssz(
        &host
            .own("offered", look(&descent_of(id(0xbb), id(0x55)), None))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (said.channel, said.name.as_str()),
        (None, ""),
        "no name given; the played chain has no channel of that id yet"
    );
    let said: Offered = psio::from_pssz(
        &host
            .own("offered", look(&descent_of(id(0xaa), id(0x71)), None))
            .unwrap(),
    )
    .unwrap();
    assert!(said.this_network);
    assert!(host
        .own(
            "offered",
            look(
                &claim,
                Some(&name_handed(id(0xbb), consensus, 2, "betanet"))
            )
        )
        .unwrap_err()
        .contains("not of the chain the claim is of"));
    assert!(host
        .call("bridge", "offered", look(&claim, None))
        .unwrap_err()
        .contains("relay's own page"));
    assert_eq!(
        (host.attached.len(), host.added.len(), host.submitted.len()),
        (0, 0, 0)
    );
    assert!(host
        .call("bridge", "connect", with(Some(&name), ROOT))
        .unwrap_err()
        .contains("relay's own page"));
    let outside = host.asked.len();
    let linked: Linked =
        psio::from_pssz(&host.own("connect", with(Some(&name), ROOT)).unwrap()).unwrap();
    let new = relay_core::channel_id(&of.into(), &consensus.into());
    assert_eq!(
        linked,
        Linked {
            channel: new.to_vec(),
            chain: of.to_vec(),
            held: false,
            named: true,
            name: "gammanet".into(),
            profile: relay_core::content_id(b"gammanet")
        }
    );
    assert_eq!(host.submitted.len(), 1);
    let (actions, evidence) = &host.submitted[0];
    let RelayClaim::Descent(descent) = &claim.claim else {
        unreachable!()
    };
    assert_eq!(
        actions
            .iter()
            .map(|action| action.method)
            .collect::<Vec<_>>(),
        [method!("register"), method!("setName")]
    );
    assert_eq!(actions[0].data, psio::to_pssz(&(of, descent.clone())));
    assert_eq!(
        evidence
            .iter()
            .map(|piece| piece.claim.clone())
            .collect::<Vec<_>>(),
        vec![
            claim.claim.digest().to_vec(),
            name.root.claim.digest().to_vec(),
            name.events.claim.digest().to_vec()
        ]
    );
    assert_eq!(
        (host.attached.len(), host.added.len(), host.asked.len()),
        (0, 0, outside),
        "relay's own transaction: nothing joined, nobody outside asked"
    );
    // The address is kept for that chain, for relay's own page and for an
    // app's page that has entered none: which chain is there is not asked
    // outside again.
    host.other.id = "not asked".into();
    assert_eq!(
        reached(host.own("network_at", at(ROOT)).unwrap()).chain,
        of.to_vec()
    );
    assert_eq!(
        reached(host.call("shop", "network_at", at(ROOT)).unwrap()).chain,
        of.to_vec()
    );
    assert_eq!(host.asked.len(), outside);
    // NO NAME GIVEN (that network could prove none yet): connected
    // unnamed, which is not a failure. No address given: none is kept.
    let linked: Linked = psio::from_pssz(&host.own("connect", with(None, "")).unwrap()).unwrap();
    assert_eq!(
        (linked.held, linked.named, linked.name.as_str()),
        (false, false, "")
    );
    assert_eq!(
        host.submitted[1]
            .0
            .iter()
            .map(|action| action.method)
            .collect::<Vec<_>>(),
        [method!("register")]
    );
    // A CHANNEL HERE ALREADY, holding that name: nothing to submit, so
    // nothing is signed. (The played chain's own channel of the other chain.)
    let theirs = descent_of(id(0xbb), id(0x55));
    let on = hex(&relay_core::channel_id(&id(0xbb).into(), &id(0x55).into())[..]);
    host.listens
        .insert(("bridge".to_string(), there()), (on.clone(), 3));
    host.names
        .insert(on.clone(), ("betanet".into(), NOW - 50, 3));
    let held = psio::to_pssz(&(
        psio::to_pssz(&theirs),
        Some(psio::to_pssz(&name_handed(
            id(0xbb),
            id(0x55),
            3,
            "betanet",
        ))),
        String::new(),
    ));
    let linked: Linked = psio::from_pssz(&host.own("connect", held).unwrap()).unwrap();
    assert_eq!(
        (
            linked.held,
            linked.named,
            linked.name.as_str(),
            host.submitted.len()
        ),
        (true, false, "betanet", 2)
    );
    let said: Offered =
        psio::from_pssz(&host.own("offered", look(&theirs, None)).unwrap()).unwrap();
    assert_eq!(said.channel, Some(b(&on)), "a channel here already is said");
    // Refused: bytes that are no claim; this chain's own; more than 32 KiB; an address that is none.
    let bad = |claim: Vec<u8>, provider: &str| {
        psio::to_pssz(&(claim, None::<Vec<u8>>, provider.to_string()))
    };
    assert!(host
        .own("connect", bad(b"x".to_vec(), ""))
        .unwrap_err()
        .contains("not a chain's claim of descent"));
    assert!(host
        .own(
            "connect",
            bad(psio::to_pssz(&descent_of(id(0xaa), id(0x71))), "")
        )
        .unwrap_err()
        .contains("does not register itself"));
    assert!(host
        .own(
            "connect",
            bad(vec![0u8; relay_core::MAX_MESSAGE_PROOF + 1], "")
        )
        .unwrap_err()
        .contains("at most 32 KiB"));
    assert!(host
        .own("connect", bad(psio::to_pssz(&claim), "not a host"))
        .is_err());
    assert_eq!(host.submitted.len(), 2);

    // FINISHED: the request is closed and the person returned to the
    // asking app at the path it gave. Then there is no such request.
    assert!(host
        .call("bridge", "finish", psio::to_pssz(&(request.clone(),)))
        .unwrap_err()
        .contains("relay's own page"));
    assert_eq!(
        psio::from_pssz::<Back>(
            &host
                .own("finish", psio::to_pssz(&(request.clone(),)))
                .unwrap()
        )
        .unwrap(),
        Back::default()
    );
    assert_eq!(
        host.returned,
        vec![(
            request.clone(),
            "bridge".to_string(),
            "/send?to=bob".to_string()
        )]
    );
    assert!(host
        .own("wanted", psio::to_pssz(&(request.clone(),)))
        .unwrap_err()
        .contains("no such request"));
    assert!(host
        .own("finish", psio::to_pssz(&(request,)))
        .unwrap_err()
        .contains("no such request"));
    assert!(host.unplayed.is_empty(), "{:?}", host.unplayed);
}

/// A NETWORK'S PROFILE AND ITS ICON ARE FETCHED BY THEIR CONTENT IDS AND
/// ANSWERED ONLY IF THEY ARE THE CONTENT PROVEN. The profile's id is this
/// chain's (the channel's row); the icon's id is in the verified document.
/// Each is looked for in THIS chain's own content store first (no call
/// outside), then at the network itself, through the host's `outside` call
/// and the person's own list. Nothing is kept by the plugin.
#[test]
fn a_profile_and_its_icon_are_fetched_by_id_and_checked() {
    let text = |id: &[u8]| ipfs_core::Cid::from_bytes(id).unwrap().to_string();
    let profile = |host: &mut Host, app: &str| {
        host.call(app, "profile", psio::to_pssz(&(b(&channel()),)))
            .map(|bytes| psio::from_pssz::<Profile>(&bytes).unwrap())
    };
    let logo = |host: &mut Host, app: &str| {
        host.call(app, "logo", psio::to_pssz(&(b(&channel()),)))
            .map(|bytes| psio::from_pssz::<Logo>(&bytes).unwrap())
    };
    let image = [&[0x89u8, b'P', b'N', b'G'][..], b" a picture"].concat();
    let icon = relay_core::content_id(&image);
    let json = format!(
        r#"{{"name":"Beta Net","description":"The second network","icon":"{}","about":"More about it","links":[{{"label":"Home","url":"https://beta.example"}}],"other":7}}"#,
        text(&icon)
    );
    let document = psio::pjson_json::from_json(&json).unwrap();
    let id = relay_core::content_id(&document);
    let whole = Profile {
        id: id.clone(),
        document: document.clone(),
        json: psio::pjson_json::to_json(&document).unwrap(),
        name: "Beta Net".into(),
        description: "The second network".into(),
        icon: icon.clone(),
        about: "More about it".into(),
        links: vec![Link {
            label: "Home".into(),
            url: "https://beta.example".into(),
        }],
    };

    // NO PROFILE PROVEN for the channel: nothing, and nobody is asked.
    let mut host = Host::start("alice").with_provider();
    host.allowed
        .push(("bridge".into(), "relay".into(), IPFS_HOST.into()));
    assert_eq!(profile(&mut host, "bridge"), Ok(Profile::default()));
    assert_eq!(logo(&mut host, "bridge"), Ok(Logo::default()));
    assert_eq!((host.asked.len(), host.store_asked.len()), (0, 0));

    // PROVEN, NOT IN THIS CHAIN'S STORE, NO ADDRESS KNOWN: the id alone;
    // this chain's store was asked, nobody outside.
    let mut host = Host::start("alice");
    host.profiles.insert(channel(), id.clone());
    assert_eq!(
        profile(&mut host, "bridge"),
        Ok(Profile {
            id: id.clone(),
            ..Profile::default()
        })
    );
    assert_eq!(
        (host.asked.len(), host.store_asked.clone()),
        (0, vec![id.clone()])
    );

    // AT THE NETWORK ITSELF: its content store's host must be on the
    // person's list for the asking page's app, and is named when it is not.
    let mut host = Host::start("alice").with_provider();
    host.profiles.insert(channel(), id.clone());
    host.other.served.insert(text(&id), document.clone());
    host.other.served.insert(text(&icon), image.clone());
    let said = profile(&mut host, "bridge").unwrap_err();
    assert!(
        said.starts_with("not-allowed: ") && said.contains(IPFS_HOST) && !said.contains(RELAY_HOST),
        "{said}"
    );
    host.allowed
        .push(("bridge".into(), "relay".into(), IPFS_HOST.into()));
    // THE DOCUMENT PROVEN: its bytes, the same as JSON text, and the
    // members pages read. A member that is not known is in the document
    // and the text, and is nothing else.
    assert_eq!(profile(&mut host, "bridge"), Ok(whole.clone()));
    assert!(whole.json.contains("\"other\":7"), "{}", whole.json);
    assert_eq!(
        host.asked.last().unwrap(),
        &(
            IPFS_HOST.to_string(),
            "GET".to_string(),
            format!("/ipfs/{}", text(&id))
        )
    );
    // THE ICON IT NAMES, with its kind read from its own bytes (the site
    // said text/html).
    assert_eq!(
        logo(&mut host, "bridge"),
        Ok(Logo {
            image: image.clone(),
            content_type: "image/png".into()
        })
    );
    assert_eq!(
        host.asked.last().unwrap(),
        &(
            IPFS_HOST.to_string(),
            "GET".to_string(),
            format!("/ipfs/{}", text(&icon))
        )
    );

    // OTHER BYTES THAN THE ONES PROVEN, no such content, more than the
    // bound: nothing but the id. An icon that is not the one named: none.
    host.other.served.insert(
        text(&id),
        psio::pjson_json::from_json(r#"{"name":"Forged"}"#).unwrap(),
    );
    assert_eq!(
        profile(&mut host, "bridge"),
        Ok(Profile {
            id: id.clone(),
            ..Profile::default()
        })
    );
    assert_eq!(logo(&mut host, "bridge"), Ok(Logo::default()));
    host.other.served.remove(&text(&id));
    assert_eq!(
        profile(&mut host, "bridge"),
        Ok(Profile {
            id: id.clone(),
            ..Profile::default()
        })
    );
    host.other.served.insert(text(&id), document.clone());
    host.other
        .served
        .insert(text(&icon), b"another picture".to_vec());
    assert_eq!(logo(&mut host, "bridge"), Ok(Logo::default()));
    let large = vec![7u8; relay_core::MAX_PROFILE + 1];
    host.profiles
        .insert(channel(), relay_core::content_id(&large));
    host.other
        .served
        .insert(text(&relay_core::content_id(&large)), large);
    assert_eq!(
        profile(&mut host, "bridge").unwrap().document,
        Vec::<u8>::new()
    );
    host.profiles.insert(channel(), id.clone());
    host.other.served.insert(text(&icon), image.clone());

    // IN THIS CHAIN'S OWN STORE: read there, and nobody outside is asked
    // (for another app's page too, which has no address and no list).
    host.store.insert(id.clone(), document.clone());
    host.store.insert(icon.clone(), image.clone());
    let outside = host.asked.len();
    assert_eq!(profile(&mut host, "bridge"), Ok(whole.clone()));
    assert_eq!(
        logo(&mut host, "shop"),
        Ok(Logo {
            image: image.clone(),
            content_type: "image/png".into()
        })
    );
    assert_eq!(host.asked.len(), outside);
    // The list's row then carries the display members, with no fetch.
    let row = psio::from_pssz::<Option<Network>>(
        &host
            .call("shop", "network", psio::to_pssz(&(b(&channel()),)))
            .unwrap(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (
            row.profile,
            row.profile_held,
            row.display_name.as_str(),
            row.description.as_str(),
            row.icon
        ),
        (
            id.clone(),
            true,
            "Beta Net",
            "The second network",
            icon.clone()
        )
    );
    // What this chain's store holds under the id is checked like anything
    // else: wrong bytes there are passed over for the network's own.
    host.store.insert(id.clone(), b"not it".to_vec());
    assert_eq!(profile(&mut host, "bridge"), Ok(whole.clone()));
    host.store.insert(id.clone(), document.clone());

    // The icon's kind, by its first bytes; a document that names no icon.
    for (bytes, kind) in [
        (vec![0xff, 0xd8, 0xff, 0xe0, 1], "image/jpeg"),
        (b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec(), "image/webp"),
        (b"<svg/>".to_vec(), ""),
    ] {
        let other = psio::pjson_json::from_json(&format!(
            r#"{{"icon":"{}"}}"#,
            text(&relay_core::content_id(&bytes))
        ))
        .unwrap();
        host.profiles
            .insert(channel(), relay_core::content_id(&other));
        host.store.insert(relay_core::content_id(&other), other);
        host.store
            .insert(relay_core::content_id(&bytes), bytes.clone());
        assert_eq!(
            logo(&mut host, "bridge"),
            Ok(Logo {
                image: bytes,
                content_type: kind.into()
            })
        );
    }
    let plain = psio::pjson_json::from_json(r#"{"name":"No Icon"}"#).unwrap();
    host.profiles
        .insert(channel(), relay_core::content_id(&plain));
    host.store.insert(relay_core::content_id(&plain), plain);
    assert_eq!(logo(&mut host, "bridge"), Ok(Logo::default()));
    // A channel that is not here; nothing was attached or submitted.
    assert!(host
        .call("bridge", "profile", psio::to_pssz(&(b(&chain(0x77)),)))
        .unwrap_err()
        .contains("no such channel"));
    assert_eq!(
        (host.attached.len(), host.added.len(), host.submitted.len()),
        (0, 0, 0)
    );
}

/// KEEP THIS NETWORK'S PROFILE HERE, one press on relay's own page: the
/// verified document, and the icon it names, go to this chain's content
/// store by relay's own action in relay's own transaction. What the store
/// has already is not sent again.
#[test]
fn a_networks_profile_is_kept_here_by_relays_own_action() {
    let text = |id: &[u8]| ipfs_core::Cid::from_bytes(id).unwrap().to_string();
    let keep = |host: &mut Host| {
        host.own("keep_profile", psio::to_pssz(&(b(&channel()),)))
            .map(|bytes| psio::from_pssz::<Kept>(&bytes).unwrap())
    };
    let image = [&[0x89u8, b'P', b'N', b'G'][..], b" a picture"].concat();
    let icon = relay_core::content_id(&image);
    let document = psio::pjson_json::from_json(&format!(
        r#"{{"name":"Beta Net","icon":"{}"}}"#,
        text(&icon)
    ))
    .unwrap();
    let id = relay_core::content_id(&document);
    let mut host = Host::start("alice");
    host.profiles.insert(channel(), id.clone());
    // Another app's page cannot; with nothing to be had, it is said.
    assert!(host
        .call("bridge", "keep_profile", psio::to_pssz(&(b(&channel()),)))
        .unwrap_err()
        .contains("relay's own page"));
    assert!(keep(&mut host).unwrap_err().starts_with("not-ready: "));
    // The network's address is entered on relay's own page and its
    // store's host allowed.
    host.own(
        "set_provider",
        psio::to_pssz(&(b(&there()), ROOT.to_string())),
    )
    .unwrap();
    host.allowed
        .push(("relay".into(), "relay".into(), IPFS_HOST.into()));
    host.other.served.insert(text(&id), document.clone());
    host.other.served.insert(text(&icon), image.clone());
    assert_eq!(
        keep(&mut host),
        Ok(Kept {
            profile: true,
            icon: true
        })
    );
    assert_eq!(host.submitted.len(), 1);
    let (actions, evidence) = &host.submitted[0];
    assert_eq!(
        (actions.len(), actions[0].method, evidence.len()),
        (1, method!("keep"), 0)
    );
    assert_eq!(
        actions[0].data,
        psio::to_pssz(&(
            relay_core::unhex32(&channel()).unwrap(),
            document.clone(),
            Some(image.clone())
        ))
    );
    // The document here already and the icon not: sent again with the
    // icon. Both here: nothing is sent.
    host.store.insert(id.clone(), document.clone());
    assert_eq!(
        keep(&mut host),
        Ok(Kept {
            profile: true,
            icon: true
        })
    );
    assert_eq!(host.submitted.len(), 2);
    host.store.insert(icon.clone(), image.clone());
    assert_eq!(
        keep(&mut host),
        Ok(Kept {
            profile: true,
            icon: true
        })
    );
    assert_eq!(host.submitted.len(), 2);
    // The icon cannot be had: the document alone is kept, and it is said.
    host.store.clear();
    host.other.served.remove(&text(&icon));
    assert_eq!(
        keep(&mut host),
        Ok(Kept {
            profile: true,
            icon: false
        })
    );
    assert_eq!(
        host.submitted[2].0[0].data,
        psio::to_pssz(&(
            relay_core::unhex32(&channel()).unwrap(),
            document,
            None::<Vec<u8>>
        ))
    );
}
