//! `supervisor.wasm`: the broker and the schema-driven JSON conversion for a
//! host that is not Rust (a browser's supervisor). The policy is the same
//! code clpsi links; the host is left with mechanics: instantiate modules,
//! copy bytes, do the I/O it is told to.
//!
//! One instance of this module is one broker: one user on one network. A
//! change of account is another instance.
//!
//! ```text
//! imports (module "host"):
//!   deliver(member, ptr, len) -> i32   deliver the packed envelope to the module the host
//!                                      numbered `member`; for each envelope the module sends
//!                                      meanwhile the host calls `sent`; 0, or 1 if it trapped
//!   log(ptr, len)
//! exports:
//!   memory
//!   alloc(len) -> ptr                  where the host writes what it passes in
//!   sent(ptr, len)                     during `deliver` only: one packed envelope, consumes alloc
//!   start(user, chain)                 (each a ptr, len of text) once, first
//!   add_plugin(app, member, schema, now) -> out     the app's client plugin was instantiated as
//!                                      `member`; `schema` is what its `schema` export gave.
//!                                      It is delivered its `login`.
//!   set_fuel_app(app)                  the app whose plugin keeps a payer's fuel up (none: "").
//!                                      When a transaction first needs it the host is asked, by
//!                                      the host call `load_fuel` (`{"app"}`), to add that app's
//!                                      plugin and those it calls; the transaction waits for
//!   fuel_loaded(added, now) -> out     the host's answer: added (1), or it cannot be (0)
//!   host_lists_verifiers()             this host says which verify services an app's plugin may
//!                                      name in EVIDENCE (a plugin's `submit_with`). A transaction
//!                                      with evidence whose app has no list then WAITS while the
//!                                      host is asked, once for an app, by the host call
//!                                      `verifiers` (`{"app"}`, a notification). A host that never
//!                                      calls this is never asked, and every evidence is refused.
//!   set_verifiers(app, json, now) -> out   the host's answer, read from the chain with nothing a
//!                                      plugin said: json is a list of account names, kept for the
//!                                      app until this broker ends; or `null`: it could not be
//!                                      read, what waited is refused and the host is asked again
//!                                      the next time
//!   listen(app)                        a view of `app` is attached: its events come out
//!   call(app, method, json, now) -> out    a view of `app` calls its own app's plugin;
//!                                      `request` in the outcome is the number its reply carries.
//!                                      A plugin of contract 2 may answer more than once: each
//!                                      answer but the last has `method` "next", and the request
//!                                      stays open until one that has not, or until
//!   beside(ptr, len)                   one BYTE VALUE of the call made next with `call_beside`
//!                                      (ptr from `alloc(len)`; this module keeps it): the values
//!                                      are numbered in the order given
//!   call_beside(app, method, json, marker, shown, now) -> out
//!                                      `call` (shown != 0: `call_shown`) with the byte values
//!                                      given by `beside` since the last call of this: they are
//!                                      BYTES and are never text. In `json` each one's place holds
//!                                      its marker, the text `marker` (32 upper-case hex digits the
//!                                      host chose) and the value's number (8 hex digits); the
//!                                      plugin's schema says where one may stand (the crate's
//!                                      `reflect`, BYTE VALUES BESIDE THE JSON). Its reply has
//!                                      `beside`: `{ "marker", "bytes": [{ "ptr", "len" }] }`, the
//!                                      result's byte values in this module's memory, valid until
//!                                      the next call, and their markers in `json`. At most 8 MiB
//!                                      together, each way
//!   cancel(app, request, now) -> out   the view of `app` lets go of the request `call` or `live`
//!                                      numbered `request`: nothing more comes for it, and the
//!                                      plugin that serves it is told
//!   live(app, query, now) -> out       (app: ptr, len of text; query: ptr, len of BYTES) a view of
//!                                      `app` opens a live query on its own app's plugin, which
//!                                      must be of contract 2: `query` is the bytes the page
//!                                      prepared, passed as they are (the crate's `live`).
//!                                      `request` in the outcome numbers its answers. Each answer
//!                                      comes in `outside` with `method` "next" and `live`:
//!                                      `{ "block", "pending", "followed", "ptr", "len" }`, where
//!                                      ptr and len are the answer's BYTES in this module's
//!                                      memory, valid until the next call (`followed`: the
//!                                      plugin's word, passed as it is; see the crate's `Live`);
//!                                      its end with `method` "ok" (the
//!                                      plugin ended it) or "error" (json: the words). The query
//!                                      has a request's time until its first answer and none
//!                                      after; it ends by `cancel`
//!   member_contract(member, contract)  before `add_plugin`: what the module the host numbered
//!                                      `member` gave from its export `contract`. A host that
//!                                      never says is taken to run modules of contract 1.
//!   host_reply(id, method, json, now) -> out   the answer to a host call: `method` is "ok",
//!                                      "error" (json: a string) or "next"; json is the
//!                                      result by the host interface's schema
//!   tick(now, paused_ms) -> out        time passed: requests whose time is up fail
//!   table_reply(id, failed, ptr, len, now) -> out   PSSZ result or PSSZ error string, consumes alloc
//!   shared_changed(app, ptr, len, now) -> out       PSSZ arguments, consumes both buffers
//! out: a u64, (ptr << 32) | len, of PSSZ Outcome valid until the next call:
//!   { "error": string|null,            the call itself could not be made (bad arguments, ...)
//!     "request": number,
//!     "hostCalls": [{ "id", "from", "app", "origin", "root", "own", "method", "json", "table", "notification",
//!                     "confirm", "under": string|null, "fuel": number }],
//!     "outside":   [{ "to", "from", "inReplyTo": number|null, "method", "json", "live": {..}|null,
//!                     "beside": {..}|null }],
//!     "log": [string], "nextDeadline": number (0: none) }
//! ```
//!
//! `root` is the `request` of the view's call at the root of the chain a
//! host call belongs to (0: none), so that a host serving several pages of
//! one app knows which of them asked. `own` is whether the module asks for
//! its app's own view, directly (`HostCall::asker`, `Asker::OwnView`): it
//! is a view, or the app's plugin serving a request its own view sent it.
//!
//! `hostCalls` is what the host must do (query, subscribe, submit, ask,
//! sleep, the table calls; `json` is the arguments by name; for `submit`,
//! `{"actions":[{"service","method","data"}]}` and `confirm` says whether
//! the user is asked first; `under` is the service whose plugin said its
//! standing permission covers it, when that is why the user is not asked, and
//! `fuel` how many leading actions the broker itself obtained from the fuel
//! app's plugin: a host that reads neither takes them as none and 0; a
//! submit's json has `"evidence"`: null, or `[{"verify_service","claim",
//! "proof"}]`, the bytes as the actions' `data` are written, which the host
//! adds after the signer's own claim and proof, in this order; and a
//! submit's json has `"own"`: an array of numbers, the positions in
//! `actions` (what leads for fuel is counted) of the actions the submitting
//! plugin itself added, in the order it added them, which is all a host
//! goes by when it hands that plugin what its own actions answered
//! (`Submit::own` in broker.rs is the rule; null or absent: a broker that
//! does not say, and no answers are handed on). It is NOT the `own` beside
//! `root` above, which is a boolean about who asked).
//! `outside` is what goes to a page: a reply
//! (`method` "ok" with the result as JSON, or "error" with the text) or an
//! event (`inReplyTo` null; `method` its name; `json` its arguments).
//! `page_call(app,method,body,shown,now)` and `listen_packed(app)` keep
//! typed page replies, errors and events at `packed`, with `json` empty.
//! `event_json(app,method,body)` explicitly projects one legacy event.
//! Envelopes between modules are packed (pssz) and pass through untouched;
//! table calls carry PSSZ arguments at `table` (ptr, len) with empty `json`.
//! query/read/read_at/subscribe/submit use `packed`, with typed `service_reply` only.
//! The host copies the arguments before the next call into this module.
//!
//! A plugin another plugin addresses must have been added before: loading
//! is the host's and is not synchronous in a browser. One that was not is
//! answered "no client plugin"; the host may add it and the caller retry.

use crate::broker::{Broker, HostCall, ModuleIo, Outside, SUBMIT};
use crate::live::{LiveCalls, LiveViewOut};
use crate::reflect::{peer_callback, quoted, Reflect, MAX_PAGE_BYTES};
use crate::{service_wire, table_wire};
use psibase_client_plugin::envelope::{view_address, Envelope, ERROR, NEXT};
use psibase_client_plugin::host;
use psibase_client_plugin::live::LivePsszAccessors;
use psibase_client_plugin::names::AccountNumber;
use psio::PsszPack;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

#[link(wasm_import_module = "host")]
extern "C" {
    fn deliver(member: u32, ptr: *const u8, len: usize) -> i32;
    fn log(ptr: *const u8, len: usize);
}

struct Member(u32);

thread_local! {
    /// What the host said each module declared (`member_contract`).
    static CONTRACTS: RefCell<HashMap<u32, u32>> = RefCell::new(HashMap::new());
    static SENT: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
    static STATE: RefCell<Option<State>> = RefCell::new(None);
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    /// The bytes of the live answers of the outcome given last (`LiveItemOut`),
    /// the byte values of its replies (`BesideOut`), and pending table arguments.
    static ANSWERS: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
    /// The byte values given for the call made next (`beside`).
    static BESIDE: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
}

impl ModuleIo for Member {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        let packed = psio::to_pssz(envelope);
        SENT.with(|s| s.borrow_mut().clear());
        let trapped = unsafe { deliver(self.0, packed.as_ptr(), packed.len()) };
        let sent = SENT.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if trapped != 0 {
            anyhow::bail!("the module trapped");
        }
        Ok(sent
            .into_iter()
            .filter_map(|bytes| Envelope::from_packed(bytes).ok())
            .collect())
    }
    fn contract(&self) -> u32 {
        CONTRACTS
            .with(|c| c.borrow().get(&self.0).copied())
            .unwrap_or(psibase_client_plugin::CONTRACT)
    }
}

struct State {
    broker: Broker,
    plugins: HashMap<String, Reflect>,
    /// The host's own interface, for its calls' arguments and results.
    host: Reflect,
    /// A page needs its typed result. A host refresh (None) needs only completion.
    calls: HashMap<u64, Option<(String, String)>>,
    /// Host calls that are open: the method by id (for the reply's type).
    host_calls: HashMap<u64, String>,
    /// The open `present` host calls: whose view, and for which request,
    /// by id. A host that answers one with an error did not show the view,
    /// and the presentation is ended for it (`host_reply`).
    presenting: HashMap<u64, (String, String)>,
    /// The live queries pages have open.
    live: LiveCalls,
    /// The open calls whose reply carries its byte values beside its JSON
    /// (`call_beside`).
    beside: HashSet<u64>,
    packed: HashSet<u64>,
    /// Kept apart from peer callbacks, whose authority and bounds differ.
    page_calls: HashSet<u64>,
    packed_events: HashSet<String>,
}

#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct HostCallOut {
    id: u64,
    from: String,
    app: String,
    origin: String,
    /// The view's request at the root of the chain (what `call` gave as
    /// `request`); 0: no view's request is at its root.
    root: u64,
    /// The module asks for its app's own view, directly (`Asker::OwnView` of `HostCall::asker`).
    own: bool,
    method: String,
    json: String,
    table: Option<BytesAt>,
    notification: bool,
    confirm: bool,
    under: Option<String>,
    /// `submit` only: the services whose plugins said the user allowed their actions (`HostCall::joined`).
    joined: Vec<JoinedOut>,
    fuel: u32,
    /// `submit` only: the words a `submit_under` was sent under (`Broker::permission_of`); none for any other.
    permission: Option<String>,
    packed: Option<BytesAt>,
}

#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct JoinedOut {
    service: String,
    how: String,
}

#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct OutsideOut {
    to: String,
    from: String,
    in_reply_to: Option<u64>,
    method: String,
    json: String,
    /// An answer of a live query (`live`): then `method` is "next".
    live: Option<LiveItemOut>,
    /// The byte values of a reply to `call_beside`.
    beside: Option<BesideOut>,
    packed: Option<BytesAt>,
}

/// A reply's byte values: what their markers in its JSON begin with, and
/// where each one's bytes are in this module's memory, until the next call.
#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct BesideOut {
    marker: String,
    bytes: Vec<BytesAt>,
}

#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct BytesAt {
    ptr: u32,
    len: u32,
}

/// One answer of a live query: `ptr`, `len` are its bytes in this module's
/// memory, until the next call.
#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct LiveItemOut {
    block: u32,
    pending: bool,
    followed: bool,
    ptr: u32,
    len: u32,
}

#[derive(Default, PsszPack)]
#[psio(rename_all = "camelCase")]
struct Outcome {
    error: Option<String>,
    request: u64,
    host_calls: Vec<HostCallOut>,
    outside: Vec<OutsideOut>,
    log: Vec<String>,
    next_deadline: u64,
}

fn host_schema() -> Reflect {
    let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
    builder
        .insert_interface::<host::api::Tag>()
        .expect("the host's interface");
    builder
        .insert_argument_lists::<host::api::Tag>()
        .expect("the host's interface");
    Reflect::of("host", builder.finish()).expect("the host's interface")
}

unsafe fn text(ptr: *const u8, len: usize) -> String {
    String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned()
}

fn give(outcome: &Outcome) -> u64 {
    let packed = psio::to_pssz(outcome);
    OUT.with(|out| {
        *out.borrow_mut() = packed;
        let out = out.borrow();
        ((out.as_ptr() as u64) << 32) | out.len() as u64
    })
}

impl State {
    fn host_call(&mut self, call: HostCall) -> HostCallOut {
        let mut table = None;
        let mut packed = None;
        let json = if table_wire::is_table(&call.method) {
            table = table_wire::request(&call.method, call.body).map(keep_body);
            Ok(String::new())
        } else if service_wire::is_service(&call.method) {
            packed = service_wire::request(&call.method, call.body).map(keep_body);
            Ok(String::new())
        } else if call.method == crate::broker::LOAD_FUEL
            || call.method == crate::broker::VERIFIERS
            || (call.method == crate::broker::LOAD_PLUGIN
                && call.from == psibase_client_plugin::envelope::HOST)
        {
            psio::from_pssz::<String>(&call.body)
                .map(|app| format!("{{\"app\":{}}}", quoted(&app)))
                .map_err(|e| e.to_string())
        } else if call.method == crate::broker::PRESENT || call.method == crate::broker::DISMISS {
            psio::from_pssz::<crate::broker::Presentation>(&call.body)
                .map(|p| {
                    if call.method == crate::broker::PRESENT && !call.notification {
                        self.presenting
                            .insert(call.id, (p.app.clone(), p.request.clone()));
                    }
                    psio::to_json(&p)
                })
                .map_err(|e| e.to_string())
        } else {
            self.host
                .request_json(&call.method, &call.body)
                .map_err(|e| format!("{e:#}"))
        };
        if call.method == crate::broker::CANCELLED {
            self.host_calls.remove(&call.id);
        } else if !call.notification {
            self.host_calls.insert(call.id, call.method.clone());
        }
        let permission = (call.method == SUBMIT)
            .then(|| self.broker.permission_of(call.id).map(str::to_string))
            .flatten();
        HostCallOut {
            id: call.id,
            from: call.from,
            app: call.app,
            origin: call.origin,
            root: call.root,
            own: call.asker == crate::broker::Asker::OwnView,
            method: call.method,
            // What cannot be read is the host's to refuse.
            json: json.unwrap_or_else(|e| format!("{{\"unreadable\":{}}}", quoted(&e))),
            table,
            notification: call.notification,
            confirm: call.confirm,
            under: call.under,
            joined: call
                .joined
                .into_iter()
                .map(|j| JoinedOut {
                    service: j.service,
                    how: j.how,
                })
                .collect(),
            fuel: call.fuel,
            permission,
            packed,
        }
    }

    fn outside(&mut self, message: Outside) -> OutsideOut {
        if let Some(out) = self.live.out_view(&mut self.broker, &message) {
            let (method, json, live) = match out {
                LiveViewOut::Item(live) => {
                    let bytes = live.answer().bytes();
                    let item = LiveItemOut {
                        block: live.block().get(),
                        pending: live.pending().get(),
                        followed: live.followed().get(),
                        ptr: bytes.as_ptr() as u32,
                        len: bytes.len() as u32,
                    };
                    // Moving the Vec keeps the answer's address valid until the next call.
                    ANSWERS.with(|kept| kept.borrow_mut().push(message.body));
                    (NEXT.to_string(), "null".to_string(), Some(item))
                }
                LiveViewOut::End(None) => ("ok".to_string(), "null".to_string(), None),
                LiveViewOut::End(Some(why)) => (ERROR.to_string(), quoted(&why), None),
            };
            return OutsideOut {
                to: message.to,
                from: message.from,
                in_reply_to: message.in_reply_to,
                method,
                json,
                live,
                beside: None,
                packed: None,
            };
        }
        let app = psibase_client_plugin::envelope::app_of(&message.to).to_string();
        let mut beside = None;
        let (method, json) = match message.in_reply_to {
            Some(id) => {
                // An item of a stream: the call stays open for what follows.
                let asked = if message.method == NEXT {
                    self.calls.get(&id).cloned()
                } else {
                    self.broker.forget_shown(id);
                    self.calls.remove(&id)
                };
                let with_bytes = if message.method == NEXT {
                    self.beside.contains(&id)
                } else {
                    self.beside.remove(&id)
                };
                if matches!(asked, Some(None)) {
                    return OutsideOut {
                        to: message.to,
                        from: message.from,
                        in_reply_to: Some(id),
                        method: message.method,
                        ..OutsideOut::default()
                    };
                }
                let asked = asked.flatten();
                if self.page_calls.contains(&id) {
                    let mut method = message.method;
                    let mut body = message.body;
                    let valid = match method.as_str() {
                        ERROR => {
                            body.len() <= MAX_PAGE_BYTES && psio::from_pssz::<String>(&body).is_ok()
                        }
                        "ok" | NEXT => asked.as_ref().is_some_and(|(app, method)| {
                            self.plugins
                                .get(app)
                                .is_some_and(|p| p.check_page_result(method, &body).is_ok())
                        }),
                        _ => false,
                    };
                    if !valid {
                        if method == NEXT {
                            self.broker.cancel_as(&message.to, id);
                            self.calls.remove(&id);
                            self.broker.forget_shown(id);
                        }
                        method = ERROR.to_string();
                        body = psio::to_pssz(&"invalid packed page reply".to_string());
                    }
                    if method != NEXT {
                        self.page_calls.remove(&id);
                    }
                    return OutsideOut {
                        to: message.to,
                        from: message.from,
                        in_reply_to: Some(id),
                        method,
                        packed: Some(keep_body(body)),
                        ..OutsideOut::default()
                    };
                }
                if self.packed.remove(&id) && message.method != ERROR {
                    let mut result = OutsideOut {
                        to: message.to,
                        from: message.from,
                        in_reply_to: Some(id),
                        method: message.method,
                        ..OutsideOut::default()
                    };
                    if result.method != "ok"
                        || message.body.len() > 2_097_152
                        || !asked.is_some_and(|(app, method)| {
                            self.plugins.get(&app).is_some_and(|p| {
                                p.check_peer_result(&method, &message.body).is_ok()
                            })
                        })
                    {
                        result.method = ERROR.to_string();
                        result.json = quoted("invalid peer callback result");
                        self.calls.remove(&id);
                    } else {
                        result.packed = Some(BytesAt {
                            ptr: message.body.as_ptr() as u32,
                            len: message.body.len() as u32,
                        });
                        ANSWERS.with(|kept| kept.borrow_mut().push(message.body));
                    }
                    return result;
                }
                if message.method == ERROR {
                    let why = psio::from_pssz::<String>(&message.body)
                        .unwrap_or_else(|_| "failed".to_string());
                    (ERROR.to_string(), quoted(&why))
                } else if with_bytes {
                    // THE RESULT'S BYTE VALUES STAY BYTES: beside its JSON.
                    let found = asked
                        .and_then(|(app, method)| {
                            self.plugins
                                .get(&app)
                                .map(|p| p.result_json_beside(&method, &message.body))
                        })
                        .unwrap_or_else(|| Err(anyhow::anyhow!("its plugin is gone")));
                    match found {
                        Ok(found) => {
                            let bytes = ANSWERS.with(|kept| {
                                let mut kept = kept.borrow_mut();
                                found
                                    .bytes
                                    .into_iter()
                                    .map(|value| {
                                        kept.push(value);
                                        let value = kept.last().unwrap();
                                        BytesAt {
                                            ptr: value.as_ptr() as u32,
                                            len: value.len() as u32,
                                        }
                                    })
                                    .collect()
                            });
                            beside = Some(BesideOut {
                                marker: found.marker,
                                bytes,
                            });
                            (message.method, found.json)
                        }
                        Err(e) => (ERROR.to_string(), quoted(&format!("{e:#}"))),
                    }
                } else {
                    let json = asked
                        .and_then(|(app, method)| {
                            self.plugins
                                .get(&app)
                                .map(|p| p.result_json(&method, &message.body))
                        })
                        .unwrap_or_else(|| Ok("null".to_string()));
                    match json {
                        Ok(json) => (message.method, json),
                        Err(e) => (ERROR.to_string(), quoted(&format!("{e:#}"))),
                    }
                }
            }
            None => {
                let json = self.plugins.get(&app).map_or("null".to_string(), |p| {
                    p.event_args_json(&message.method, &message.body)
                });
                (message.method, json)
            }
        };
        OutsideOut {
            to: message.to,
            from: message.from,
            in_reply_to: message.in_reply_to,
            method,
            json,
            live: None,
            beside,
            packed: None,
        }
    }

    /// Carries messages until every module waits, and says what came of it.
    fn settle(&mut self, now: u64, mut outcome: Outcome) -> u64 {
        self.broker.set_now(now);
        ANSWERS.with(|kept| kept.borrow_mut().clear());
        let mut calls = self.broker.pump();
        loop {
            let said = self.broker.take_outside();
            if said.is_empty() {
                break;
            }
            for message in said {
                if message.in_reply_to.is_none() {
                    let app = psibase_client_plugin::envelope::app_of(&message.to);
                    if self.packed_events.contains(app) {
                        if self.plugins.get(app).is_some_and(|p| {
                            p.check_page_event(&message.method, &message.body).is_ok()
                        }) {
                            outcome.outside.push(OutsideOut {
                                to: message.to,
                                from: message.from,
                                method: message.method,
                                packed: Some(keep_body(message.body)),
                                ..OutsideOut::default()
                            });
                        } else {
                            self.broker
                                .log
                                .push(format!("{app}: dropped invalid page event"));
                        }
                        continue;
                    }
                }
                let out = self.outside(message);
                outcome.outside.push(out);
            }
            // (What was ended here on the way is told to whoever served it.)
            calls.extend(self.broker.pump());
        }
        outcome.host_calls = calls.into_iter().map(|c| self.host_call(c)).collect();
        outcome.log = std::mem::take(&mut self.broker.log);
        outcome.next_deadline = self.broker.next_deadline().unwrap_or(0);
        give(&outcome)
    }
}

fn with(run: impl FnOnce(&mut State) -> u64) -> u64 {
    STATE.with(|state| match state.borrow_mut().as_mut() {
        Some(state) => run(state),
        None => give(&Outcome {
            error: Some("not started".to_string()),
            ..Outcome::default()
        }),
    })
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// During the import `deliver`: one envelope the module sent.
#[no_mangle]
pub unsafe extern "C" fn sent(ptr: *mut u8, len: usize) {
    // Each outgoing envelope is a fresh alloc in broker.ts, transferred once.
    let bytes = Vec::from_raw_parts(ptr, len, len.max(1));
    SENT.with(|s| s.borrow_mut().push(bytes));
}

#[no_mangle]
pub unsafe extern "C" fn start(
    user: *const u8,
    user_len: usize,
    chain: *const u8,
    chain_len: usize,
) {
    std::panic::set_hook(Box::new(|info| {
        let text = info.to_string();
        unsafe { log(text.as_ptr(), text.len()) };
    }));
    let mut broker = Broker::new(&text(user, user_len), &text(chain, chain_len));
    // The host this module runs in adds plugins itself, in its own time.
    broker.set_host_loads(true);
    // And it shows an app's view only to the user who is in that app (a
    // page cannot bring another app's page to the front): a request made
    // for another app's page is never a presentation here, by any answer.
    broker.set_presents_own_only(true);
    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            broker,
            plugins: HashMap::new(),
            host: host_schema(),
            calls: HashMap::new(),
            host_calls: HashMap::new(),
            presenting: HashMap::new(),
            live: LiveCalls::default(),
            beside: HashSet::new(),
            packed: HashSet::new(),
            page_calls: HashSet::new(),
            packed_events: HashSet::new(),
        })
    });
}

#[no_mangle]
pub unsafe extern "C" fn add_plugin(
    app: *const u8,
    app_len: usize,
    member: u32,
    schema: *const u8,
    schema_len: usize,
    now: u64,
) -> u64 {
    let app = text(app, app_len);
    let schema = std::slice::from_raw_parts(schema, schema_len);
    if !crate::broker::valid_app(&app) {
        return give(&Outcome {
            error: Some(format!("{app:?} is not an account's name")),
            ..Outcome::default()
        });
    }
    with(|state| match Reflect::new(&app, schema) {
        Err(e) => give(&Outcome {
            error: Some(format!("{e:#}")),
            ..Outcome::default()
        }),
        Ok(reflect) => {
            state.plugins.insert(app.clone(), reflect);
            state.broker.set_now(now);
            state.broker.add_plugin(&app, Box::new(Member(member)));
            state.settle(now, Outcome::default())
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn set_fuel_app(app: *const u8, app_len: usize) {
    let app = text(app, app_len);
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.broker.set_fuel_app(&app);
        }
    });
}

#[no_mangle]
pub extern "C" fn fuel_loaded(added: u32, now: u64) -> u64 {
    with(|state| {
        state.broker.set_now(now);
        state.broker.fuel_loaded(added != 0);
        state.settle(now, Outcome::default())
    })
}

/// This host adds the client plugin of an app a module addresses, when the
/// broker asks (the host call `load_plugin`, a notification from `host`
/// whose `app` is the app), and answers with `plugin_loaded`. A host that
/// does not call this is never asked, and a call to a plugin that is not
/// started is refused at once. (`Broker::set_host_loads_plugins`.)
#[no_mangle]
pub extern "C" fn host_loads_plugins() {
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.broker.set_host_loads_plugins(true);
        }
    });
}

/// The answer to `load_plugin` for `app`: its plugin was added
/// (`add_plugin`, before this) or it has none here. What waited goes on.
#[no_mangle]
pub unsafe extern "C" fn plugin_loaded(
    app: *const u8,
    app_len: usize,
    added: u32,
    now: u64,
) -> u64 {
    let app = text(app, app_len);
    with(|state| {
        state.broker.set_now(now);
        state.broker.plugin_loaded(&app, added != 0);
        state.settle(now, Outcome::default())
    })
}

/// This host answers the host call `verifiers` (see the module's text).
#[no_mangle]
pub extern "C" fn host_lists_verifiers() {
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.broker.set_host_lists_verifiers(true);
        }
    });
}

/// The host's list of the verify services `app`'s plugin may name in
/// evidence (JSON: a list of names), or `null`: it could not be read. Then
/// what waited for it is refused (an empty list) and nothing is kept, so
/// that the host is asked again by the next transaction with evidence.
/// Anything that is not a list of names, or an `app` that is not an
/// account's name, is taken as "could not be read".
#[no_mangle]
pub unsafe extern "C" fn set_verifiers(
    app: *const u8,
    app_len: usize,
    json: *const u8,
    json_len: usize,
    now: u64,
) -> u64 {
    let (app, json) = (text(app, app_len), text(json, json_len));
    with(|state| {
        state.broker.set_now(now);
        // (Held by number: a name, or the text of a number as the chain gives it.)
        let list = if crate::broker::valid_app(&app) {
            psio::from_json::<Vec<String>>(&json).ok().and_then(|list| {
                list.iter()
                    .map(|account| AccountNumber::from_text(account))
                    .collect::<Option<Vec<_>>>()
            })
        } else {
            None
        };
        match list {
            Some(list) => state.broker.set_allowed_verifiers(&app, list),
            None => {
                state.broker.set_allowed_verifiers(&app, Vec::new());
                state.broker.forget_allowed_verifiers(&app);
            }
        }
        state.settle(now, Outcome::default())
    })
}

#[no_mangle]
pub unsafe extern "C" fn listen(app: *const u8, app_len: usize) {
    let app = text(app, app_len);
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.broker.listen(&app);
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn call(
    app: *const u8,
    app_len: usize,
    method: *const u8,
    method_len: usize,
    json: *const u8,
    json_len: usize,
    now: u64,
) -> u64 {
    request(
        text(app, app_len),
        text(method, method_len),
        text(json, json_len),
        now,
        false,
        None,
    )
}

/// One byte value of the call made next with `call_beside`: `ptr` is from
/// `alloc(len)` and is this module's from here on.
#[no_mangle]
pub unsafe extern "C" fn beside(ptr: *mut u8, len: usize) {
    // (As `alloc` made it: of capacity `len`, and of 1 for none.)
    let mut value = Vec::from_raw_parts(ptr, len, len.max(1));
    value.shrink_to_fit();
    BESIDE.with(|b| b.borrow_mut().push(value));
}

/// `call` (or, with `shown`, `call_shown`) with the byte values given by
/// `beside`: see the module's text.
#[no_mangle]
pub unsafe extern "C" fn call_beside(
    app: *const u8,
    app_len: usize,
    method: *const u8,
    method_len: usize,
    json: *const u8,
    json_len: usize,
    marker: *const u8,
    marker_len: usize,
    shown: u32,
    now: u64,
) -> u64 {
    let bytes = BESIDE.with(|b| std::mem::take(&mut *b.borrow_mut()));
    request(
        text(app, app_len),
        text(method, method_len),
        text(json, json_len),
        now,
        shown != 0,
        Some((text(marker, marker_len), bytes)),
    )
}

/// The view of `app` lets go of a request it made with `call`.
#[no_mangle]
pub unsafe extern "C" fn cancel(app: *const u8, app_len: usize, request: u64, now: u64) -> u64 {
    let app = text(app, app_len);
    with(|state| {
        state.broker.set_now(now);
        if !state.live.stop(&mut state.broker, &app, request) && !state.live.has(request) {
            state.broker.cancel_as(&view_address(&app), request);
            state.calls.remove(&request);
            state.beside.remove(&request);
            state.page_calls.remove(&request);
            state.broker.forget_shown(request);
        }
        state.settle(now, Outcome::default())
    })
}

/// A view of `app` opens a live query on its own app's plugin: `query` is
/// bytes, passed as they are (see the module's text, and `crate::live`).
#[no_mangle]
pub unsafe extern "C" fn live(
    app: *const u8,
    app_len: usize,
    query: *const u8,
    query_len: usize,
    now: u64,
) -> u64 {
    let app = text(app, app_len);
    let query = std::slice::from_raw_parts(query, query_len);
    with(|state| {
        state.broker.set_now(now);
        match state.live.open(&mut state.broker, &app, query) {
            Err(error) => give(&Outcome {
                error: Some(error),
                ..Outcome::default()
            }),
            Ok(request) => state.settle(
                now,
                Outcome {
                    request,
                    ..Outcome::default()
                },
            ),
        }
    })
}

/// What the module the host numbered `member` declared (its export
/// `contract`): said before it is added.
#[no_mangle]
pub extern "C" fn member_contract(member: u32, contract: u32) {
    CONTRACTS.with(|c| c.borrow_mut().insert(member, contract));
}

/// `call`, for a request made through a page that can show ANOTHER app's
/// view over the one that asked (the home dock): a `present` on its chain
/// is a presentation, and the caller is held for the decision
/// (`Broker::show_others_for`).
#[no_mangle]
pub unsafe extern "C" fn call_shown(
    app: *const u8,
    app_len: usize,
    method: *const u8,
    method_len: usize,
    json: *const u8,
    json_len: usize,
    now: u64,
) -> u64 {
    request(
        text(app, app_len),
        text(method, method_len),
        text(json, json_len),
        now,
        true,
        None,
    )
}

/// A presentation that was shown ended with nothing decided (the person
/// closed the owning app's view): what waited for it is answered with the
/// refusal it was held with, and nothing is delivered again.
#[no_mangle]
pub unsafe extern "C" fn presentation_undecided(
    app: *const u8,
    app_len: usize,
    request: *const u8,
    request_len: usize,
    now: u64,
) -> u64 {
    let (app, request) = (text(app, app_len), text(request, request_len));
    with(|state| {
        state.broker.set_now(now);
        state.broker.presentation_undecided(&app, &request);
        state.settle(now, Outcome::default())
    })
}

/// `beside`: the call's byte values came beside its JSON (what marks them,
/// and they), and its reply's go back so.
fn request(
    app: String,
    method: String,
    json: String,
    now: u64,
    shown: bool,
    beside: Option<(String, Vec<Vec<u8>>)>,
) -> u64 {
    if !crate::broker::valid_app(&app) {
        return give(&Outcome {
            error: Some(format!("{app:?} is not an account's name")),
            ..Outcome::default()
        });
    }
    with(|state| {
        if peer_callback(&method) {
            return give(&Outcome {
                error: Some("background callback belongs to Supervisor".into()),
                ..Outcome::default()
            });
        }
        let with_bytes = beside.is_some();
        let body = match state.plugins.get(&app) {
            None => Err(format!("{app} has no client plugin here")),
            Some(plugin) => match beside {
                None => plugin.request_body(&method, &json),
                Some((marker, bytes)) => plugin.request_body_beside(&method, &json, &marker, bytes),
            }
            .map_err(|e| format!("{e:#}")),
        };
        match body {
            Err(error) => give(&Outcome {
                error: Some(error),
                ..Outcome::default()
            }),
            Ok(body) => {
                state.broker.set_now(now);
                // As the app's own view: it reaches its own app's plugin only.
                let request = state
                    .broker
                    .request_as(&view_address(&app), &app, &method, body);
                if shown {
                    state.broker.show_others_for(request);
                }
                state.calls.insert(request, Some((app, method)));
                if with_bytes {
                    state.beside.insert(request);
                }
                state.settle(
                    now,
                    Outcome {
                        request,
                        ..Outcome::default()
                    },
                )
            }
        }
    })
}

/// A packed request is still a call by the app's own view. The page cannot
/// set an origin, a target address, an authority, or a host envelope.
#[no_mangle]
pub unsafe extern "C" fn page_call(
    app: *mut u8,
    app_len: usize,
    method: *mut u8,
    method_len: usize,
    ptr: *mut u8,
    len: usize,
    shown: u32,
    now: u64,
) -> u64 {
    let app = String::from_utf8(Vec::from_raw_parts(app, app_len, app_len.max(1)));
    let method = String::from_utf8(Vec::from_raw_parts(method, method_len, method_len.max(1)));
    let body = Vec::from_raw_parts(ptr, len, len.max(1));
    with(|state| {
        let fail = |msg: String| {
            give(&Outcome {
                error: Some(msg),
                ..Outcome::default()
            })
        };
        let (Ok(app), Ok(method)) = (app, method) else {
            return fail("invalid page address".into());
        };
        if !crate::broker::valid_app(&app) {
            return fail("invalid page app".into());
        }
        let Some(plugin) = state.plugins.get(&app) else {
            return fail(format!("{app} has no client plugin here"));
        };
        if let Err(e) = plugin.check_page_request(&method, &body) {
            return fail(format!("{e:#}"));
        }
        state.broker.set_now(now);
        let request = state
            .broker
            .request_as(&view_address(&app), &app, &method, body);
        if shown != 0 {
            state.broker.show_others_for(request);
        }
        state.calls.insert(request, Some((app, method)));
        state.page_calls.insert(request);
        state.settle(
            now,
            Outcome {
                request,
                ..Outcome::default()
            },
        )
    })
}

fn keep_body(body: Vec<u8>) -> BytesAt {
    let span = BytesAt {
        ptr: body.as_ptr() as u32,
        len: body.len() as u32,
    };
    ANSWERS.with(|kept| kept.borrow_mut().push(body));
    span
}

/// Opt-in so older hosts using listen() keep their existing representation.
#[no_mangle]
pub unsafe extern "C" fn listen_packed(app: *mut u8, app_len: usize) {
    let Ok(app) = String::from_utf8(Vec::from_raw_parts(app, app_len, app_len.max(1))) else {
        return;
    };
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.broker.listen(&app);
            state.packed_events.insert(app);
        }
    })
}

/// Only for a legacy page subscribed to this event. Returns a borrowed
/// UTF-8 range in OUT, never a host request and never re-enters a plugin.
#[no_mangle]
pub unsafe extern "C" fn event_json(
    app: *mut u8,
    app_len: usize,
    method: *mut u8,
    method_len: usize,
    ptr: *mut u8,
    len: usize,
) -> u64 {
    let app = String::from_utf8(Vec::from_raw_parts(app, app_len, app_len.max(1)));
    let method = String::from_utf8(Vec::from_raw_parts(method, method_len, method_len.max(1)));
    let body = Vec::from_raw_parts(ptr, len, len.max(1));
    let json = STATE
        .with(|state| {
            let state = state.borrow();
            let plugin = state.as_ref()?.plugins.get(app.as_ref().ok()?)?;
            (len <= MAX_PAGE_BYTES)
                .then(|| plugin.event_args_json(method.as_deref().unwrap_or(""), &body))
        })
        .unwrap_or_else(|| "null".to_owned());
    OUT.with(|out| {
        *out.borrow_mut() = json.into_bytes();
        let out = out.borrow();
        ((out.as_ptr() as u64) << 32) | out.len() as u64
    })
}

/// Only the trusted host can dispatch an authenticated peer callback.
/// All three byte ranges are transferred from alloc.
#[no_mangle]
pub unsafe extern "C" fn peer_call(
    app: *mut u8,
    app_len: usize,
    method: *mut u8,
    method_len: usize,
    ptr: *mut u8,
    len: usize,
    now: u64,
) -> u64 {
    let app = text(app, app_len);
    let method = text(method, method_len);
    let body = Vec::from_raw_parts(ptr, len, len.max(1));
    with(|state| {
        let fail = |msg: &str| {
            give(&Outcome {
                error: Some(msg.into()),
                ..Outcome::default()
            })
        };
        if !crate::broker::valid_app(&app) || !peer_callback(&method) || len > 2_097_152 {
            return fail("invalid peer call");
        }
        let Some(plugin) = state.plugins.get(&app) else {
            return fail("missing peer plugin");
        };
        if let Err(e) = plugin.check_request(&method, &body) {
            return fail(&e.to_string());
        }
        state.broker.set_now(now);
        let request = state
            .broker
            .request_as(&format!("{app}/peer/view"), &app, &method, body);
        state.calls.insert(request, Some((app, method)));
        state.packed.insert(request);
        state.settle(
            now,
            Outcome {
                request,
                ..Outcome::default()
            },
        )
    })
}

/// A synthetic refresh uses ordinary view authority and the receiving plugin's schema.
/// Both buffers are transferred from alloc by Broker.sharedChanged.
#[no_mangle]
pub unsafe extern "C" fn shared_changed(
    app: *mut u8,
    app_len: usize,
    ptr: *mut u8,
    len: usize,
    now: u64,
) -> u64 {
    let app = Vec::from_raw_parts(app, app_len, app_len.max(1));
    let body = Vec::from_raw_parts(ptr, len, len.max(1));
    let Ok(app) = String::from_utf8(app) else {
        return give(&Outcome {
            error: Some("invalid app".into()),
            ..Outcome::default()
        });
    };
    with(|state| {
        let method = "shared_changed";
        let Some(plugin) = state.plugins.get(&app) else {
            return give(&Outcome {
                error: Some(format!("{app} has no client plugin here")),
                ..Outcome::default()
            });
        };
        if let Err(e) = plugin.check_request(method, &body) {
            return give(&Outcome {
                error: Some(e.to_string()),
                ..Outcome::default()
            });
        }
        state.broker.set_now(now);
        let request = state
            .broker
            .request_as(&view_address(&app), &app, method, body);
        state.calls.insert(request, None);
        state.settle(
            now,
            Outcome {
                request,
                ..Outcome::default()
            },
        )
    })
}

/// A service reply can answer only its matching outstanding method. A
/// malformed answer consumes the request once and fails it closed.
#[no_mangle]
pub unsafe extern "C" fn service_reply(
    id: u64,
    failed: u32,
    ptr: *mut u8,
    len: usize,
    now: u64,
) -> u64 {
    binary_reply(
        id,
        failed,
        Vec::from_raw_parts(ptr, len, len.max(1)),
        now,
        false,
    )
}

#[no_mangle]
pub unsafe extern "C" fn table_reply(
    id: u64,
    failed: u32,
    ptr: *mut u8,
    len: usize,
    now: u64,
) -> u64 {
    binary_reply(
        id,
        failed,
        Vec::from_raw_parts(ptr, len, len.max(1)),
        now,
        true,
    )
}

fn binary_reply(id: u64, failed: u32, body: Vec<u8>, now: u64, table: bool) -> u64 {
    with(|state| {
        let (kind, belongs, validate): (
            &str,
            fn(&str) -> bool,
            fn(&str, Vec<u8>) -> Option<Vec<u8>>,
        ) = if table {
            ("table", table_wire::is_table, table_wire::reply)
        } else {
            ("service", service_wire::is_service, service_wire::reply)
        };
        if let Some(method) = state.host_calls.get(&id).filter(|m| belongs(m)).cloned() {
            // Each successful update keeps its subscription open. Errors,
            // malformed results and cancellation all consume it exactly once.
            let streaming = method == "subscribe" && failed == 0;
            if !streaming {
                state.host_calls.remove(&id);
            }
            if failed != 0 {
                if psio::validate_pssz::<String>(&body).is_ok() {
                    state.broker.host_reply(id, ERROR, body);
                } else {
                    state.broker.host_fail(id, &format!("invalid {kind} error"));
                }
            } else if let Some(reply) = validate(&method, body) {
                let answer = if streaming {
                    psibase_client_plugin::envelope::NEXT
                } else {
                    psibase_client_plugin::envelope::OK
                };
                state.broker.host_reply(id, answer, reply);
            } else {
                state.host_calls.remove(&id);
                state
                    .broker
                    .host_fail(id, &format!("invalid {kind} result"));
            }
        }
        state.settle(now, Outcome::default())
    })
}

#[no_mangle]
pub unsafe extern "C" fn host_reply(
    id: u64,
    method: *const u8,
    method_len: usize,
    json: *const u8,
    json_len: usize,
    now: u64,
) -> u64 {
    let (method, json) = (text(method, method_len), text(json, json_len));
    with(|state| {
        let Some(asked) = state.host_calls.get(&id).cloned() else {
            return state.settle(now, Outcome::default());
        };
        if table_wire::is_table(&asked) || service_wire::is_service(&asked) {
            return state.settle(now, Outcome::default());
        }
        if method != psibase_client_plugin::envelope::NEXT {
            state.host_calls.remove(&id);
        }
        // The host's answer to `present` (of a chain the app's own view
        // started: no other is ever handed out here, see `start`). An ERROR
        // says the view was NOT shown: the presentation the broker
        // recorded when the plugin asked is over BEFORE the plugin hears
        // so, so that the `needs-user` the plugin answers its caller with
        // is the caller's answer and is not held for a decision nobody was
        // shown; one that was parked already is released as it was sent,
        // and nothing is delivered to the plugin again (what the
        // terminal's host does natively, rust/clpsi/src/driver.rs, `PRESENT`).
        let presenting = if method != psibase_client_plugin::envelope::NEXT {
            state.presenting.remove(&id)
        } else {
            None
        };
        if method == ERROR {
            if let Some((app, request)) = presenting {
                state.broker.presentation_undecided(&app, &request);
            }
            let why = psio::from_json::<String>(&json).unwrap_or(json);
            state.broker.host_fail(id, &why);
            return state.settle(now, Outcome::default());
        }
        match state.host.result_body(&asked, &json) {
            Ok(body) => {
                state.broker.host_reply(id, &method, body);
                state.settle(now, Outcome::default())
            }
            Err(e) => {
                state.broker.host_fail(
                    id,
                    &format!("the host answered what is not a result: {e:#}"),
                );
                state.settle(
                    now,
                    Outcome {
                        error: Some(format!("{e:#}")),
                        ..Outcome::default()
                    },
                )
            }
        }
    })
}

#[no_mangle]
pub extern "C" fn tick(now: u64, paused_ms: u64) -> u64 {
    with(|state| {
        state.broker.expire(now, paused_ms);
        state.settle(now, Outcome::default())
    })
}
