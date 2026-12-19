//! The host the auth-delg plugin's live tests play: a node that says who
//! owns an account, and counts what it is asked. No node and no broker.
#![allow(dead_code)]

use auth_delg_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use std::collections::BTreeMap;

pub const APP: &str = "auth-delg";
pub const VIEW: &str = "auth-delg/view";

#[derive(Default)]
pub struct Host {
    /// account -> its owner.
    pub owners: BTreeMap<String, String>,
    pub block: u32,
    /// The queries the plugin had the host read.
    pub reads: Vec<String>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    /// `user` is signed in; the node has these (account, owner).
    pub fn start(user: &str, owners: &[(&str, &str)]) -> Host {
        broker::reset();
        let mut host = Host {
            owners: owners
                .iter()
                .map(|(account, owner)| (account.to_string(), owner.to_string()))
                .collect(),
            block: 40,
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, APP, "c0ffee");
        host.serve();
        host
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    pub fn serve(&mut self) {
        for _ in 0..200 {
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
                let body = match envelope.method.as_str() {
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        let at = query.find("owner(account: \"").expect("the owner's query");
                        let rest = &query[at + "owner(account: \"".len()..];
                        let account = &rest[..rest.find('"').unwrap()];
                        let answer = match self.owners.get(account) {
                            Some(owner) => serde_json::json!({"data": {"owner": {"owner": owner}}}),
                            None => serde_json::json!({"data": {"owner": null}}),
                        };
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: answer.to_string().into_bytes(),
                            block: Some(Stamp {
                                number: self.block,
                                id: "ab".repeat(32),
                            }),
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started. Its number.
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

    /// The app's own view opens a live query. Its number.
    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.send(APP, VIEW, "live", psio::to_pssz(&(query,)))
    }

    /// The failure `request` was answered with, if it was.
    pub fn refusal(&mut self, request: u64) -> Option<String> {
        self.replies
            .remove(&request)
            .filter(|reply| reply.method != OK)
            .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default())
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(auth_delg_client_plugin::api::live::SCHEMA)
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

    /// The request's bytes.
    pub fn request(&self) -> Vec<u8> {
        let values = psio::graphql::variables_from_json("{}").unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}
