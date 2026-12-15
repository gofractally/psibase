//! A CLIENT PLUGIN AND ITS SERVICE, TOGETHER, in the chain tester.
//!
//! The plugin is linked into the test (its dispatcher, as its own native
//! tests take it) and its host is played here against a tester `Chain`:
//!
//! - what the plugin asks of its host about its own service (`query`,
//!   `read`, `read_at`, and the first answer of `subscribe`) is asked of
//!   the chain over http, as the real host does: the plugin's service, the
//!   door its content type names (`host::door`), as the signed-in account
//!   (its token);
//! - the service's events reach the plugin as its subscription's updates:
//!   `Chain::take_events()`, the UI events of the plugin's service that
//!   the account may read (the audience each event names, or public), one
//!   update per block, in order ([`Host::deliver`]).
//!
//! Nothing here knows a service: the plugin is a dispatcher and a
//! service's name.
//!
//! WHAT THE PLUGIN ASKED OF THE NODE is kept, in order ([`Host::asked`]):
//! every `query`, `read`, `read_at` and `subscribe`, with its content type.
//! The plugin's persistent tables are kept too ([`Tables`]), and can be
//! handed to the next host, as a client keeps them across a reload.
//!
//! It needs the runtime's test host on wasm32
//! (`psibase_client_plugin/test-host`): a chain test is a wasm program.

use event_wire::Audience;
use psibase::{AccountNumber, Chain, HttpBody, StatusRow};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::{testing as broker, Dispatcher};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;

/// The plugin's persistent tables, as a client keeps them for it.
pub type Tables = Store;

/// One thing the plugin asked its host about its service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// `query`, `read`, `read_at` or `subscribe`.
    pub how: &'static str,
    pub content_type: String,
}

impl Asked {
    /// A request of the node for an answer (not the subscription).
    pub fn is_read(&self) -> bool {
        self.how != "subscribe"
    }
}

/// One UI event of the service in a delivered block.
#[derive(Debug, Clone)]
pub struct Emitted {
    pub block: u32,
    pub audience: Audience,
    /// The body a subscriber is sent.
    pub body: Vec<u8>,
    /// The packed record the service emitted (readers and body).
    pub packed: usize,
}

pub struct Host<'a> {
    chain: &'a Chain,
    plugin: Dispatcher,
    service: AccountNumber,
    user: AccountNumber,
    token: String,
    /// The plugin's subscription: its request.
    subscription: Option<u64>,
    next: u64,
    /// What the plugin asked of the node, in order.
    pub asked: Vec<Asked>,
    /// How many subscriptions the plugin has made.
    pub subscriptions: usize,
    tables: Tables,
    /// A FAULT, for the audit's own negative tests: events addressed to
    /// this account are not delivered (as if the service had left it out
    /// of their audience).
    pub withhold_from: Option<AccountNumber>,
}

fn head(chain: &Chain) -> u32 {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
        .unwrap()
        .and_then(|status| status.head)
        .map_or(0, |head| head.header.blockNum)
}

impl<'a> Host<'a> {
    /// Signs `user` in to the plugin of `service` and answers it until it
    /// rests (its subscription answered from the chain as of now).
    pub fn start(
        chain: &'a Chain,
        plugin: Dispatcher,
        service: AccountNumber,
        user: AccountNumber,
    ) -> Host<'a> {
        Host::start_with(chain, plugin, service, user, Tables::default())
    }

    /// [`Host::start`], with the persistent tables an earlier instance left.
    pub fn start_with(
        chain: &'a Chain,
        plugin: Dispatcher,
        service: AccountNumber,
        user: AccountNumber,
        tables: Tables,
    ) -> Host<'a> {
        broker::reset();
        let token = chain.login(user, service).expect("a login");
        let mut host = Host {
            chain,
            plugin,
            service,
            user,
            token,
            subscription: None,
            next: 1000,
            asked: Vec::new(),
            subscriptions: 0,
            tables,
            withhold_from: None,
        };
        broker::login(plugin, &user.to_string(), &service.to_string(), "c0ffee");
        host.serve(None);
        host
    }

    /// One request to the plugin's service, as the signed-in account.
    fn ask(&mut self, how: &'static str, request: &host::Query) -> Result<Vec<u8>, String> {
        self.asked.push(Asked {
            how,
            content_type: request.content_type.clone(),
        });
        let reply = match host::door(&request.content_type) {
            Some(door) if door.method == "GET" => {
                self.chain.get_auth(self.service, door.path, &self.token)
            }
            Some(door) => self.chain.post_auth(
                self.service,
                door.path,
                HttpBody {
                    contentType: door
                        .content_type
                        .unwrap_or("application/octet-stream")
                        .into(),
                    body: request.body.clone().into(),
                },
                &self.token,
            ),
            None => self.chain.post_auth(
                self.service,
                "/graphql",
                HttpBody {
                    contentType: request.content_type.clone(),
                    body: request.body.clone().into(),
                },
                &self.token,
            ),
        }
        .map_err(|e| format!("{e:#}"))?;
        if reply.status != 200 {
            return Err(format!(
                "{}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        Ok(reply.body.into())
    }

    fn answer(&mut self, to: u64, result: Result<Vec<u8>, String>) {
        match result {
            Ok(body) => broker::reply(self.plugin, to, OK, body),
            Err(why) => broker::reply(self.plugin, to, ERROR, psio::to_pssz(&why)),
        }
    }

    /// Answers what the plugin sent until it sends nothing more. Returns
    /// the reply to `request`, if it came.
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
                // A reply to something else, an event for the views, a notification.
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let to = envelope.request;
                if envelope.to != HOST {
                    // Another app's plugin: none is here.
                    self.answer(to, Err(format!("{} is not in this test", envelope.to)));
                    continue;
                }
                let stamped = |body: Vec<u8>, chain: &Chain| {
                    psio::to_pssz(&Stamped {
                        body,
                        block: Some(Stamp {
                            number: head(chain),
                            id: "test".into(),
                        }),
                    })
                };
                match envelope.method.as_str() {
                    "query" => {
                        let asked = psio::from_pssz::<args::query>(&envelope.body).unwrap();
                        let result = self
                            .ask("query", &asked.request)
                            .map(|body| psio::to_pssz(&body));
                        self.answer(to, result);
                    }
                    "read" => {
                        let asked = psio::from_pssz::<args::read>(&envelope.body).unwrap();
                        let result = self
                            .ask("read", &asked.request)
                            .map(|b| stamped(b, self.chain));
                        self.answer(to, result);
                    }
                    "read_at" => {
                        let asked = psio::from_pssz::<args::read_at>(&envelope.body).unwrap();
                        let result = self
                            .ask("read_at", &asked.request)
                            .map(|b| stamped(b, self.chain));
                        self.answer(to, result);
                    }
                    "subscribe" => {
                        let asked = psio::from_pssz::<args::subscribe>(&envelope.body).unwrap();
                        // The state as of the last finished block; what
                        // was emitted up to it is in the answer.
                        self.chain.finish_block();
                        self.chain.take_events();
                        let block = head(self.chain);
                        match self.ask("subscribe", &asked.request) {
                            Ok(answer) => {
                                self.subscriptions += 1;
                                self.subscription = Some(to);
                                let update = host::Update {
                                    block,
                                    answer: Some(answer),
                                    events: vec![],
                                };
                                broker::reply(self.plugin, to, NEXT, psio::to_pssz(&update));
                            }
                            Err(why) => self.answer(to, Err(why)),
                        }
                    }
                    // The plugin's persistent tables, kept here.
                    "table_range" => {
                        let asked = psio::from_pssz::<args::table_range>(&envelope.body).unwrap();
                        let result = self
                            .tables
                            .range(&asked.table, &asked.page)
                            .map(|rows| psio::to_pssz(&rows))
                            .map_err(|e| e.to_string());
                        self.answer(to, result);
                    }
                    "table_get" => {
                        let asked = psio::from_pssz::<args::table_get>(&envelope.body).unwrap();
                        let row = self.tables.get(&asked.table, &asked.key);
                        self.answer(to, Ok(psio::to_pssz(&row)));
                    }
                    "table_apply" => {
                        let asked = psio::from_pssz::<args::table_apply>(&envelope.body).unwrap();
                        let applied = self.tables.apply(&asked.writes);
                        self.answer(to, Ok(psio::to_pssz(&applied)));
                    }
                    // A wait is not answered: no time passes here.
                    "sleep" => {}
                    other => self.answer(to, Err(format!("the test's host has no {other}"))),
                }
            }
        }
        panic!("the plugin never came to rest");
    }

    /// THE BLOCKS SINCE THE LAST DELIVERY, to the plugin: for each, the
    /// events of its service that the signed-in account may read, in the
    /// order they were emitted. A block with none of them is told too
    /// (the block moved on). Returns every UI event the service emitted in
    /// them, whoever it was for.
    pub fn deliver(&mut self) -> Vec<Emitted> {
        self.chain.finish_block();
        let reader = Some(self.user.value);
        let withheld = self.withhold_from == Some(self.user);
        let mut emitted_all = Vec::new();
        let mut blocks: Vec<(u32, Vec<Vec<u8>>)> = Vec::new();
        for emitted in self.chain.take_events() {
            if blocks.last().map(|(block, _)| *block) != Some(emitted.blockNum) {
                blocks.push((emitted.blockNum, Vec::new()));
            }
            // (Kind 0: a UI event, which is what a subscriber is sent.)
            if emitted.service != self.service || emitted.kind != 0 {
                continue;
            }
            let (audience, body): (Audience, &[u8]) =
                event_wire::unpack(&emitted.event).expect("a packed event");
            let addressed = audience != Audience::Public;
            if audience.includes(reader) && !(withheld && addressed) {
                blocks.last_mut().unwrap().1.push(body.to_vec());
            }
            emitted_all.push(Emitted {
                block: emitted.blockNum,
                audience,
                body: body.to_vec(),
                packed: emitted.event.len(),
            });
        }
        let last = head(self.chain);
        if blocks.last().map(|(block, _)| *block) != Some(last) {
            blocks.push((last, Vec::new()));
        }
        for (block, events) in blocks {
            let Some(subscription) = self.subscription else {
                break;
            };
            let update = host::Update {
                block,
                answer: None,
                events,
            };
            broker::reply(self.plugin, subscription, NEXT, psio::to_pssz(&update));
            self.serve(None);
        }
        emitted_all
    }

    /// The persistent tables, for the host of the next instance.
    pub fn into_tables(self) -> Tables {
        self.tables
    }

    /// A call of the plugin by its own app's view.
    pub fn call<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        &mut self,
        method: &str,
        args: Vec<u8>,
    ) -> Result<T, String> {
        self.next += 1;
        let request = self.next;
        let view = format!("{}/view", self.service);
        broker::request(self.plugin, &view, request, method, args);
        let Some(reply) = self.serve(Some(request)) else {
            return Err(format!("{method} was not answered"));
        };
        if reply.method != OK {
            return Err(psio::from_pssz::<String>(&reply.body).unwrap_or_default());
        }
        Ok(psio::from_pssz::<T>(&reply.body).unwrap())
    }

    /// The same request asked of the service itself, as the same account:
    /// what the plugin's answer is held to.
    pub fn service_says(&self, content_type: &str, body: &[u8]) -> Vec<u8> {
        let door = host::door(content_type).expect("a door");
        self.chain
            .post_auth(
                self.service,
                door.path,
                HttpBody {
                    contentType: door
                        .content_type
                        .unwrap_or("application/octet-stream")
                        .into(),
                    body: body.to_vec().into(),
                },
                &self.token,
            )
            .expect("the service's answer")
            .body
            .into()
    }
}
