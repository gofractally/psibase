#![allow(dead_code)]

use explorer_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args, Query, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const APP: &str = "explorer";
pub const VIEW: &str = "explorer/view";
pub const MAIN: u8 = 0xA0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub number: u32,
    pub id: Vec<u8>,
    pub previous: Vec<u8>,
    pub time: u32,
    pub producer: String,
}

pub fn id_of(number: u32, branch: u8) -> Vec<u8> {
    let mut id = vec![branch; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id
}

pub fn time_of(number: u32) -> u32 {
    1_700_000_000 + number
}

pub fn time_text(seconds: u32) -> String {
    psio::time::time_text_of_ticks(seconds as i128, 0).unwrap()
}

pub fn node_of(block: &Made) -> Value {
    json!({
        "id": psio::to_hex(&block.id),
        "header": {
            "previous": psio::to_hex(&block.previous),
            "blockNum": block.number,
            "time": time_text(block.time),
            "producer": block.producer,
            "term": 1,
            "commitNum": block.number - 1,
            "eventMerkleRoot": psio::to_hex(&[0u8; 32]),
        },
        "size": 300 + block.number,
        "headerSize": 190,
    })
}

fn arguments(text: &str, field: &str) -> BTreeMap<String, u32> {
    let rest = &text[text.find(field).expect("the field") + field.len()..];
    if !rest.starts_with('(') {
        return BTreeMap::new();
    }
    rest[1..rest.find(')').expect("the arguments' end")]
        .split(',')
        .map(|said| {
            let (name, value) = said.split_once(':').expect("a name and a value");
            (
                name.trim().to_string(),
                value.trim().parse().expect("a number"),
            )
        })
        .collect()
}

#[derive(Default)]
pub struct Host {
    pub chain: Vec<Made>,
    pub reads: Vec<String>,
    pub floors: Vec<u32>,
    pub failing: Option<String>,
    pub cut: usize,
    pub silent: bool,
    pub heads: Vec<u64>,
    pub walks: BTreeMap<&'static str, Value>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    pub fn start(user: &str, blocks: u32) -> Host {
        broker::reset();
        let mut host = Host {
            next: 10,
            ..Host::default()
        };
        host.grow(blocks, MAIN);
        broker::login(plugin, user, APP, "c0ffee");
        host.serve();
        host
    }

    pub fn head(&self) -> u32 {
        self.chain.last().map_or(0, |block| block.number)
    }

    pub fn grow(&mut self, blocks: u32, branch: u8) {
        for _ in 0..blocks {
            let number = self.head().max(1) + 1;
            let producer = match (branch, number % 2) {
                (MAIN, 0) => "alice",
                (MAIN, _) => "bob",
                _ => "carol",
            };
            self.chain.push(Made {
                number,
                id: id_of(number, branch),
                previous: self
                    .chain
                    .last()
                    .map_or(vec![0; 32], |block| block.id.clone()),
                time: time_of(number),
                producer: producer.to_string(),
            });
        }
    }

    pub fn replace_from(&mut self, number: u32, branch: u8) {
        let head = self.head();
        self.chain.retain(|block| block.number < number);
        self.grow(head + 1 - number, branch);
    }

    fn page(&self, asked: &BTreeMap<String, u32>) -> Value {
        let bound = |name: &str| asked.get(name).copied();
        let within: Vec<&Made> = self
            .chain
            .iter()
            .filter(|block| {
                bound("gt").map_or(true, |gt| block.number > gt)
                    && bound("lt").map_or(true, |lt| block.number < lt)
                    && bound("le").map_or(true, |le| block.number <= le)
            })
            .collect();
        let mut from = 0;
        let mut to = within.len();
        if let Some(first) = bound("first") {
            to = to.min(first as usize);
        }
        if let Some(last) = bound("last") {
            from = to.saturating_sub(last as usize);
        }
        if self.cut > 0 && to - from > self.cut {
            if bound("last").is_some() {
                from = to - self.cut;
            } else {
                to = from + self.cut;
            }
        }
        json!({
            "pageInfo": {
                "hasPreviousPage": from > 0,
                "hasNextPage": to < within.len(),
                "startCursor": "",
                "endCursor": "",
            },
            "edges": within[from..to]
                .iter()
                .map(|block| json!({ "node": node_of(block) }))
                .collect::<Vec<_>>(),
        })
    }

    fn answer(&mut self, request: u64, asked: Query, at_least: u32) {
        assert_eq!(asked.content_type, host::GRAPHQL, "text for the service");
        let text = String::from_utf8(asked.body).unwrap();
        self.reads.push(text.clone());
        self.floors.push(at_least);
        if let Some(failure) = &self.failing {
            broker::reply(plugin, request, ERROR, psio::to_pssz(failure));
            return;
        }
        let (field, value) = if text.contains("blocks") && !text.contains("merkleEventBlocks") {
            ("blocks", self.page(&arguments(&text, "blocks")))
        } else if text.contains("block(") {
            let number = arguments(&text, "block")["blockNum"];
            let whole = self.walks.get("block").cloned().unwrap_or(Value::Null);
            let found = self.chain.iter().any(|block| block.number == number);
            ("block", if found { whole } else { Value::Null })
        } else {
            let field = ["consensusChanges", "timeGaps", "merkleEventBlocks"]
                .into_iter()
                .find(|field| text.contains(field))
                .unwrap_or_else(|| panic!("the plugin read {text}"));
            (
                field,
                self.walks.get(field).cloned().expect("a walk's answer"),
            )
        };
        let answer = json!({ "data": { field: value } });
        broker::reply(
            plugin,
            request,
            OK,
            psio::to_pssz(&Stamped {
                body: answer.to_string().into_bytes(),
                block: Some(Stamp {
                    number: self.head(),
                    id: psio::to_hex(&self.chain.last().map_or(vec![0; 32], |b| b.id.clone())),
                }),
            }),
        );
    }

    pub fn serve(&mut self) {
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for envelope in out {
                if let Some(request) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(request)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else {
                        self.replies.insert(request, envelope);
                    }
                    continue;
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                match envelope.method.as_str() {
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        self.answer(envelope.request, a.request, 0);
                    }
                    "read_at" => {
                        let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                        self.answer(envelope.request, a.request, a.at_least);
                    }
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.request.content_type, host::HEAD, "the chain's head");
                        assert!(a.request.body.is_empty());
                        self.heads.push(envelope.request);
                        if !self.silent {
                            self.say_head();
                        }
                    }
                    other => panic!("the plugin asked the host for {other}"),
                }
            }
        }
        panic!("the plugin never came to rest");
    }

    pub fn say_head(&mut self) {
        let request = *self.heads.last().expect("a subscription to the head");
        let update = Update {
            block: self.head(),
            answer: None,
            events: vec![],
            time: self.chain.last().map(|block| block.time),
        };
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    pub fn next_block(&mut self) -> u32 {
        self.grow(1, MAIN);
        self.say_head();
        self.head()
    }

    pub fn end_head(&mut self, failure: &str) {
        let request = *self.heads.last().expect("a subscription to the head");
        broker::reply(plugin, request, ERROR, psio::to_pssz(&failure.to_string()));
        self.serve();
    }

    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        self.serve();
        request
    }

    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.send(APP, VIEW, "live", psio::to_pssz(&(query,)))
    }

    pub fn read(&mut self, query: Vec<u8>) -> std::result::Result<Vec<u8>, String> {
        let request = self.send(APP, VIEW, "read", psio::to_pssz(&(query,)));
        let reply = self.replies.remove(&request).expect("an answer to read");
        if reply.method == OK {
            Ok(psio::from_pssz::<Vec<u8>>(&reply.body).unwrap())
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap_or_default())
        }
    }

    pub fn withdraw(&mut self, request: u64) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&request),
                ..Envelope::default()
            },
            plugin,
        );
        self.serve();
    }

    pub fn refusal(&mut self, request: u64) -> Option<String> {
        self.replies
            .remove(&request)
            .filter(|reply| reply.method != OK)
            .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default())
    }

    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert!(!items.is_empty(), "an answer");
        items.pop().unwrap()
    }
}

pub fn whole(number: u32) -> Value {
    let mut node = node_of(&Made {
        number,
        id: id_of(number, MAIN),
        previous: id_of(number - 1, MAIN),
        time: time_of(number),
        producer: "alice".to_string(),
    });
    let header = node["header"].as_object_mut().unwrap();
    header.insert("consensusState".into(), json!(psio::to_hex(&[7u8; 32])));
    header.insert("trxHash".into(), json!(psio::to_hex(&[8u8; 32])));
    header.insert(
        "previousDelta".into(),
        json!({"id": psio::to_hex(&[9u8; 32]), "size": "5000000000"}),
    );
    header.insert("newConsensus".into(), announced());
    node
}

pub fn announced() -> Value {
    json!({
        "data": {"bft": [{"name": "alice"}, {"name": "bob"}, {"name": "carol"}]},
        "services": [{"codeNum": "verify-sig", "codeHash": psio::to_hex(&[5u8; 32]), "vmType": 0, "vmVersion": 0}],
        "wasmConfig": {
            "numExecutionMemories": 32,
            "vmOptions": {
                "max_mutable_global_bytes": 1024,
                "max_pages": 512,
                "max_table_elements": 8192,
                "max_stack_bytes": 1048576,
            },
        },
    })
}

impl Host {
    pub fn say_walks(&mut self) {
        let scanned = json!({"first": 2, "last": 11, "hasOlder": false});
        self.walks.insert(
        "consensusChanges",
        json!({
            "changes": [
                {"blockNum": 9, "id": psio::to_hex(id_of(9, MAIN)), "time": time_text(time_of(9)), "producer": "bob", "term": 2, "commitNum": 8, "kind": "term", "previousTerm": 1, "consensusState": psio::to_hex(&[7u8; 32]), "newConsensus": null},
                {"blockNum": 5, "id": psio::to_hex(id_of(5, MAIN)), "time": time_text(time_of(5)), "producer": "bob", "term": 1, "commitNum": 4, "kind": "announced", "previousTerm": null, "consensusState": psio::to_hex(&[6u8; 32]), "newConsensus": announced()},
            ],
            "scanned": scanned,
        }),
    );
        self.walks.insert(
        "timeGaps",
        json!({
            "gaps": [{"blockNum": 8, "time": time_text(time_of(8) + 3), "producer": "alice", "previousTime": time_text(time_of(7)), "previousProducer": "bob", "gapMs": 4000, "missedBlocks": 3}],
            "total": 1,
            "usualIntervalMs": 1000,
            "longestMs": 4000,
            "scanned": scanned,
        }),
    );
        self.walks.insert(
        "merkleEventBlocks",
        json!({
            "blocks": [{"blockNum": 7, "id": psio::to_hex(id_of(7, MAIN)), "time": time_text(time_of(7)), "producer": "bob", "eventMerkleRoot": psio::to_hex(&[3u8; 32])}],
            "scanned": scanned,
        }),
    );
    }
}

pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(explorer_client_plugin::api::live::SCHEMA)
                .expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    pub fn request(&self, variables: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(variables).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    pub fn read(&self, answer: &[u8]) -> Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}

pub fn bytes_of(said: &Value) -> Vec<u8> {
    match said {
        Value::String(text) => psio::from_hex(text).expect("hex text"),
        Value::Array(numbers) => numbers
            .iter()
            .map(|number| number.as_u64().expect("a byte") as u8)
            .collect(),
        other => panic!("not bytes: {other}"),
    }
}
