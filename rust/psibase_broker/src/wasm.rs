//! `supervisor.wasm`: the broker and the schema-driven JSON conversion for a
//! host that is not Rust (a browser's supervisor). The policy is the same
//! code psicl links; the host is left with mechanics: instantiate modules,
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
//!   sent(ptr, len)                     during `deliver` only: one packed envelope the module sent
//!                                      (ptr from `alloc(len)`, len; this module keeps it). One over
//!                                      an envelope's most (`send_bounds`) is freed, and the
//!                                      delivery fails
//!   start(user, chain)                 (each a ptr, len of text) once, first
//!   add_plugin(app, member, schema, now) -> out     the app's client plugin was instantiated as
//!                                      `member`; `schema` is what its `schema` export gave.
//!                                      It is delivered its `login`.
//!   set_fuel_app(app)                  the app whose plugin keeps a payer's fuel up (none: "").
//!                                      When a transaction first needs it the host is asked, by
//!                                      the host call `load_fuel` (`{"app"}`), to add that app's
//!                                      plugin and those it calls; the transaction waits for
//!   fuel_loaded(added, now) -> out     the host's answer: added (1), or it cannot be (0)
//!   host_says_who_bills()              this host says WHICH app that is, from the chain's own row.
//!                                      Where `set_fuel_app` was never called, the first
//!                                      transaction that comes to the fuel step then WAITS (at most
//!                                      the fuel step's own time) while the host is asked, once, by
//!                                      the host call `who_bills` (`{}`, a notification). A host
//!                                      that never calls this is never asked: the app is the one it
//!                                      named with `set_fuel_app`, or nobody.
//!   who_bills(json, now) -> out        the host's answer, read from the chain with nothing a
//!                                      plugin said: json is the app's account name, kept until
//!                                      this broker ends; `""`: nobody bills here, kept the same;
//!                                      or `null`: it could not be read, nothing is kept, what
//!                                      waited goes on with nobody asked for fuel and the host is
//!                                      asked again by the next transaction
//!   host_lists_verifiers()             this host says which verify services an app's plugin may
//!                                      name in EVIDENCE (a plugin's `submit_with`). A transaction
//!                                      with evidence whose app has no list then WAITS while the
//!                                      host is asked, once for an app, by the host call
//!                                      `verifiers` (`{"app"}`, a notification). A host that never
//!                                      calls this is never asked, and every evidence is refused.
//!   set_verifiers(app, packed, now) -> out   the host's answer, read from the chain with nothing a
//!                                      plugin said. `app` is text (ptr, len): the app the host
//!                                      was asked for. `packed` (ptr from `alloc(len)`, len; this
//!                                      module keeps it) is ONE PACKED RECORD,
//!                                      `Verifiers { list: Option<Vec<AccountNumber>> }` (broker.rs):
//!                                      a list of account NUMBERS, kept for the app until this
//!                                      broker ends; or no list: it could not be read, what waited
//!                                      is refused and the host is asked again the next time.
//!                                      Bytes that are not exactly that record (JSON, say) are
//!                                      taken as "could not be read"
//!   listen(app)                        a view of `app` is attached: its events come out
//!   call(app, method, json, now) -> out    a view of `app` calls its own app's plugin;
//!                                      `request` in the outcome is the number its reply carries.
//!                                      A plugin of contract 6 may answer more than once: each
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
//!                                      must be of contract 6: `query` is the bytes the page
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
//!   call_reads(app, method, json, marker, now) -> out
//!                                      A CALL THAT ONLY READS: `call` by the view of `app`
//!                                      (`marker` not the empty text: `call_beside`) with the
//!                                      host's word that nobody pressed anything to have it
//!                                      made (a dock asked an app's plugin for itself). Every
//!                                      host call a module makes in the chain under it, the
//!                                      asked plugin and every plugin that one calls, is held
//!                                      to the crate's one table (`show`): what would sign,
//!                                      use the person's keys, reach an outside host or put
//!                                      something before the person is refused in words, and
//!                                      no host is handed it. WHICH CALLS ARE IN THE CHAIN is
//!                                      the broker's own record, kept by value with every
//!                                      request the call caused: what a module sends while it
//!                                      is entered for a request of the chain, or for the one
//!                                      answer to a call it sent there, unless it names
//!                                      another open request of its own; and so for as long
//!                                      as what the call caused lives, also once the call
//!                                      itself is over. NOT HELD, THOUGH A READ MAY STAND
//!                                      BEHIND IT: what a plugin does at an item of a stream
//!                                      (also of a subscription a read opened) and at a
//!                                      notification it sent itself (also from inside a
//!                                      read). And what is no read's doing: its page's next
//!                                      call
//!   live_reads(app, query, now) -> out `live`, with the same word
//!   call_ticket(app, method, json, marker, ticket, now) -> out
//!                                      THE CALL THAT SHOWS ONE STORED ACTION: `call` by the view
//!                                      of `app` (`marker` not the empty text: `call_beside`),
//!                                      under the `ticket` the host was handed for that action
//!                                      in a host call `show`. Entered only with an open ticket
//!                                      of `app`'s own: for any other number the outcome's
//!                                      `request` is answered an error in `outside`, and no
//!                                      plugin is handed anything. The chain under it ONLY
//!                                      READS (the crate's `show`; which calls are in it is
//!                                      the broker's own record, as for `call_reads`), and in
//!                                      it `app`'s plugin is answered the stored action (its
//!                                      host call `shown`)
//!   live_ticket(app, query, ticket, now) -> out      `live`, under a ticket in the same way
//!   show_taken(id, place, now) -> out  the answer to the host call `show` numbered `id`, and
//!                                      the only way one is given: its stored actions are shown
//!                                      at `place`, the host's own number for where (a page).
//!                                      What that place held ends, the show's tickets are open
//!                                      there, and the plugin that asked is answered. Where
//!                                      nothing was taken (the show's call is over, or `id` is
//!                                      no open show) the outcome's `error` says so. A show is
//!                                      refused by `host_reply` with "error"; an "ok" or a
//!                                      "next" for one is refused, its plugin is failed, and
//!                                      the outcome's `error` says so
//!   place_gone(place, now) -> out      the place is gone (its page closed): the tickets of
//!                                      what it held end
//!   member_contract(member, contract)  before `add_plugin`: what the module the host numbered
//!                                      `member` gave from its export `contract`. A host that
//!                                      never says is taken to run modules of contract 5.
//!   host_reply(id, method, json, now) -> out   the answer to a host call: `method` is "ok",
//!                                      "error" (json: a string) or "next"; json is the
//!                                      result by the host interface's schema. NOT A
//!                                      TRANSACTION'S RESULT: "ok" or "next" for a host call
//!                                      `submit` is refused, its plugin is failed, and the
//!                                      outcome's `error` says so. An "error" for one is taken
//!   host_applied(id, applied, now) -> out      the result of the host call `submit` numbered
//!                                      `id`, and the only way one is given: `applied` (ptr from
//!                                      `alloc(len)`, len; this module keeps it) is ONE PACKED
//!                                      `Applied` (the plugin library's `host::Applied`), handed
//!                                      to the plugin that submitted as it came. Bytes that are
//!                                      not exactly that record, or an `id` that is an open host
//!                                      call but no `submit`, fail that call's module in words,
//!                                      and the outcome's `error` says why
//!   table_reply(id, failed, body, now) -> out  the answer to the table call (`table_get`,
//!                                      `table_scan`, `table_apply`) numbered `id`, and the only
//!                                      way one is given: `body` (ptr from `alloc(len)`, len; this
//!                                      module keeps it) is ONE PACKED RECORD. failed 0: the
//!                                      result, a row or none (`Option<Vec<u8>>`), whether a group
//!                                      was applied (`bool`), or a page (the plugin library's
//!                                      `page::ScanConnection`).
//!                                      failed 1: the packed text of why the call failed. Bytes
//!                                      that are not exactly that record, or an `id` that is an
//!                                      open host call but no table call, fail that call's module
//!                                      in words, and the outcome's `error` says why. `host_reply`
//!                                      for a table call is refused the same way
//!   tick(now, paused_ms) -> out        time passed: requests whose time is up fail
//! out: a u64, (ptr << 32) | len, of JSON text valid until the next call:
//!   { "error": string|null,            the call itself could not be made (bad arguments, ...)
//!     "request": number,
//!     "hostCalls": [{ "id", "from", "app", "origin", "root", "own", "method", "json", "notification",
//!                     "packed": { "ptr", "len" }|null }],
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
//! sleep, show, the table calls). For every call but `submit`, `show` and
//! the table calls, `json` is the arguments by name and `packed` is null.
//!
//! A SHOW OF STORED ACTIONS IS HANDED OUT PACKED, AND AS NOTHING ELSE. For
//! the host call `show`, `json` is the empty text and `packed` says where
//! ONE PACKED RECORD is in this module's memory, valid until the next
//! call: `Show` (show.rs), the broker's own. It holds the view's request
//! at the root and, for each stored action in the show's order, its
//! ticket, the NUMBER of the app it belongs to, and whether that app's
//! plugin has the method by which an app says what a stored action is
//! (asked of the schema the host gave with `add_plugin`). Nothing of a
//! stored action's own bytes is in it. Its answer comes back by
//! `show_taken`, and an app's page shows one action by `call_ticket`.
//!
//! A TABLE CALL IS HANDED OUT PACKED, AND AS NOTHING ELSE. For `table_get`,
//! `table_scan` and `table_apply`, `json` is the empty text and `packed`
//! says where ONE PACKED RECORD is in this module's memory, valid until the
//! next call: the call's arguments as the plugin packed them, in the plugin
//! library's form (table_wire.rs). A key and a row are BYTES in it, and
//! none is hex text. `packed` is never null for a table call. Its answer
//! comes back by `table_reply`, packed, and by no other way. (A table call
//! that is over a most, or whose bytes are not the call's record, is no
//! host call at all: the broker refuses it before, table_bounds.rs.)
//!
//! A TRANSACTION IS HANDED OUT PACKED, AND AS NOTHING ELSE. For the host
//! call `submit`, `json` is the empty text and `packed` says where ONE
//! PACKED RECORD is in this module's memory, valid until the next call:
//! `SubmitCall` (broker.rs), the same bytes the terminal's host reads. It
//! holds everything a host decides a transaction by, each account and
//! method as the NUMBER the chain reads it by: who asked, whose plugin
//! submitted and on whose behalf, the view's request at the root, how many
//! actions lead for fuel, whether the app's own view asked, whether the
//! user is asked first, which services joined with their plugins' word,
//! the transaction itself (its actions, its evidence and who attached each
//! piece, and the positions of the submitting plugin's own actions), the
//! words of a `submit_under`, and the service under whose standing
//! permission it goes. The members of the outcome's element beside it
//! (`from`, `app`, `origin`, `root`, `own`) are for the host's routing and
//! its words; nothing is signed by them. No transaction is written as
//! JSON here, and none is read: its result comes back by `host_applied`.
//!
//! `outside` is what goes to a page: a reply
//! (`method` "ok" with the result as JSON, or "error" with the text) or an
//! event (`inReplyTo` null; `method` its name; `json` its arguments).
//! Envelopes between modules are packed (pssz) and pass through untouched.
//! What the host itself reads or writes is JSON, with these exceptions that
//! are packed records, each with vectors every host is held to
//! (`tests/data/packed-submits.json`, `tests/data/packed-tables.json` and
//! `tests/data/packed-show-record.json` here, and the plugin library's
//! `tests/data/packed-actions.json`): a transaction handed out, a
//! transaction's result, the list of an app's verify services, a table
//! call with its answer, and a show handed out.
//!
//! A plugin another plugin addresses must have been added before: loading
//! is the host's and is not synchronous in a browser. One that was not is
//! answered "no client plugin"; the host may add it and the caller retry.

use crate::broker::{
    not_a_result, Broker, HostCall, ModuleIo, Outside, SHOW, SHOW_BY_TAKEN, SHOW_NOT_TAKEN, SUBMIT,
    SUBMIT_BY_APPLIED,
};
use crate::live::{LiveCalls, LiveOut};
use crate::reflect::{quoted, Reflect};
use crate::send_bounds;
use crate::show::OnlyReads;
use crate::table_wire::{self, Answer};
use psibase_client_plugin::envelope::{view_address, Envelope, ERROR, NEXT, OK};
use psibase_client_plugin::host;
use psio::JsonText;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[link(wasm_import_module = "host")]
extern "C" {
    fn deliver(member: u32, ptr: *const u8, len: usize) -> i32;
    fn log(ptr: *const u8, len: usize);
}

/// A module: the number the host gave it, and its interface as its own
/// schema says it (`add_plugin`).
struct Member(u32, Rc<Reflect>);

thread_local! {
    /// What the host said each module declared (`member_contract`).
    static CONTRACTS: RefCell<HashMap<u32, u32>> = RefCell::new(HashMap::new());
    static SENT: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
    /// Why an envelope the host handed over in this delivery was not kept
    /// (`sent`): the first one's words.
    static NOT_KEPT: RefCell<Option<String>> = RefCell::new(None);
    static STATE: RefCell<Option<State>> = RefCell::new(None);
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    /// The bytes of the live answers of the outcome given last (`LiveItemOut`),
    /// of the byte values of its replies (`BesideOut`), and of the records
    /// of its transactions and its table calls (`HostCallOut::packed`).
    static ANSWERS: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
    /// The byte values given for the call made next (`beside`).
    static BESIDE: RefCell<Vec<Vec<u8>>> = RefCell::new(Vec::new());
}

impl ModuleIo for Member {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        let packed = psio::to_pssz(envelope);
        SENT.with(|s| s.borrow_mut().clear());
        NOT_KEPT.with(|why| why.borrow_mut().take());
        let trapped = unsafe { deliver(self.0, packed.as_ptr(), packed.len()) };
        let sent = SENT.with(|s| std::mem::take(&mut *s.borrow_mut()));
        // An envelope over its most fails the delivery, as a trap does: the
        // broker ends the instance, and its log says which most.
        if let Some(why) = NOT_KEPT.with(|why| why.borrow_mut().take()) {
            anyhow::bail!("{why}");
        }
        if trapped != 0 {
            anyhow::bail!("the module trapped");
        }
        Ok(sent
            .iter()
            .filter_map(|bytes| psio::from_pssz::<Envelope>(bytes).ok())
            .collect())
    }
    fn contract(&self) -> u32 {
        CONTRACTS
            .with(|c| c.borrow().get(&self.0).copied())
            .unwrap_or(psibase_client_plugin::CONTRACT)
    }
    /// By the module's own schema: a method of one of its interfaces (an
    /// event by the name is none).
    fn has_method(&self, name: &str) -> bool {
        self.1.func(name, false).is_some()
    }
}

struct State {
    broker: Broker,
    plugins: HashMap<String, Rc<Reflect>>,
    /// The host's own interface, for its calls' arguments and results.
    host: Reflect,
    /// Calls from pages that are open: (app, method) by request number.
    calls: HashMap<u64, (String, String)>,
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
}

#[derive(Default, JsonText)]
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
    /// The call's arguments by name; the empty text for `submit`, for
    /// `show` and for a table call, which are handed out packed and as
    /// nothing else.
    json: String,
    notification: bool,
    /// Where the call's one packed record is, in this module's memory until
    /// the next call. `submit`: `SubmitCall` (broker.rs); all a host decides
    /// a transaction by is in it. `show`: `Show` (show.rs). A table call:
    /// its arguments as the plugin packed them (table_wire.rs). Null for
    /// every other call.
    packed: Option<BytesAt>,
}

/// Why `host_reply` is refused for a table call: said to the plugin that
/// asked, and in the outcome's `error` to the host.
const TABLE_BY_TABLE_REPLY: &str =
    "a table call is answered by one packed record (table_reply), not as another host call is";

/// Keeps `record` where the host reads it until the next call, and says
/// where that is.
fn kept(record: Vec<u8>) -> BytesAt {
    ANSWERS.with(|kept| {
        let mut kept = kept.borrow_mut();
        kept.push(record);
        let record = kept.last().unwrap();
        BytesAt {
            ptr: record.as_ptr() as u32,
            len: record.len() as u32,
        }
    })
}

#[derive(Default, JsonText)]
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
}

/// A reply's byte values: what their markers in its JSON begin with, and
/// where each one's bytes are in this module's memory, until the next call.
#[derive(Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct BesideOut {
    marker: String,
    bytes: Vec<BytesAt>,
}

#[derive(Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct BytesAt {
    ptr: u32,
    len: u32,
}

/// One answer of a live query: `ptr`, `len` are its bytes in this module's
/// memory, until the next call.
#[derive(Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct LiveItemOut {
    block: u32,
    pending: bool,
    followed: bool,
    ptr: u32,
    len: u32,
}

#[derive(Default, JsonText)]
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
    let json = psio::to_json(outcome).into_bytes();
    OUT.with(|out| {
        *out.borrow_mut() = json;
        let out = out.borrow();
        ((out.as_ptr() as u64) << 32) | out.len() as u64
    })
}

impl State {
    fn host_call(&mut self, call: HostCall) -> HostCallOut {
        if !call.notification {
            self.host_calls.insert(call.id, call.method.clone());
        }
        if call.method == SUBMIT || call.method == SHOW || table_wire::is_table(&call.method) {
            // A TRANSACTION IS HANDED OUT PACKED: the broker's own record
            // (`SubmitCall`), byte for byte, kept where the host reads it
            // until the next call. It is not read here, and nothing of it
            // is written as JSON.
            //
            // SO IS A TABLE CALL: the record the plugin packed, byte for
            // byte (table_wire.rs says whose form it is), in which a key
            // and a row are bytes.
            //
            // AND SO IS A SHOW: the broker's own record (`show::Show`),
            // which holds tickets and no stored action.
            return HostCallOut {
                id: call.id,
                from: call.from,
                app: call.app,
                origin: call.origin,
                root: call.root,
                own: call.asker == crate::broker::Asker::OwnView,
                method: call.method,
                json: String::new(),
                notification: call.notification,
                packed: Some(kept(call.body)),
            };
        }
        let json = if call.method == crate::broker::LOAD_FUEL
            || call.method == crate::broker::VERIFIERS
            || (call.method == crate::broker::LOAD_PLUGIN
                && call.from == psibase_client_plugin::envelope::HOST)
        {
            psio::from_pssz::<String>(&call.body)
                .map(|app| format!("{{\"app\":{}}}", quoted(&app)))
                .map_err(|e| e.to_string())
        } else if call.method == crate::broker::WHO_BILLS
            && call.from == psibase_client_plugin::envelope::HOST
        {
            // (It says nothing with the question: a broker is for one network.)
            Ok("{}".to_string())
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
            notification: call.notification,
            packed: None,
        }
    }

    fn outside(&mut self, message: Outside) -> OutsideOut {
        if let Some(out) = self.live.out(&mut self.broker, &message) {
            let (method, json, live) = match out {
                LiveOut::Item(live) => {
                    let (ptr, len) = ANSWERS.with(|kept| {
                        let mut kept = kept.borrow_mut();
                        kept.push(live.answer);
                        let bytes = kept.last().unwrap();
                        (bytes.as_ptr() as u32, bytes.len() as u32)
                    });
                    let item = LiveItemOut {
                        block: live.block,
                        pending: live.pending,
                        followed: live.followed,
                        ptr,
                        len,
                    };
                    (NEXT.to_string(), "null".to_string(), Some(item))
                }
                LiveOut::End(None) => ("ok".to_string(), "null".to_string(), None),
                LiveOut::End(Some(why)) => (ERROR.to_string(), quoted(&why), None),
            };
            return OutsideOut {
                to: message.to,
                from: message.from,
                in_reply_to: message.in_reply_to,
                method,
                json,
                live,
                beside: None,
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

/// During the import `deliver`: one envelope the module sent. `ptr` is from
/// `alloc(len)` and is this module's from here on: every row a plugin
/// writes comes this way, and what is copied here and left is never freed.
///
/// AN ENVELOPE'S MOST IS ASKED HERE ONCE MORE (`send_bounds`; the host's
/// own `send` asks it before it copies). One over it is not kept: its
/// buffer is freed here, and the delivery it came in fails
/// (`Member::deliver`).
#[no_mangle]
pub unsafe extern "C" fn sent(ptr: *mut u8, len: usize) {
    let envelope = taken(ptr, len);
    match send_bounds::refusal(len, 0) {
        Some(why) => NOT_KEPT.with(|kept| {
            kept.borrow_mut().get_or_insert(why);
        }),
        None => SENT.with(|s| s.borrow_mut().push(envelope)),
    }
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
            let reflect = Rc::new(reflect);
            state.plugins.insert(app.clone(), reflect.clone());
            state.broker.set_now(now);
            state
                .broker
                .add_plugin(&app, Box::new(Member(member, reflect)));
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

/// This host answers the host call `who_bills` (see the module's text).
#[no_mangle]
pub extern "C" fn host_says_who_bills() {
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.broker.set_host_says_who_bills(true);
        }
    });
}

/// The host's answer to `who_bills` (JSON): the account name of the app
/// that keeps a payer's fuel up on this network, `""` where the chain says
/// nobody bills, or `null`: it could not be read. Anything that is not a
/// text, and a text that is neither empty nor an account's name, is taken
/// as "could not be read": nothing is kept, what waited goes on with
/// nobody asked for fuel, and the host is asked again by the next
/// transaction.
#[no_mangle]
pub unsafe extern "C" fn who_bills(json: *const u8, json_len: usize, now: u64) -> u64 {
    let json = text(json, json_len);
    with(|state| {
        state.broker.set_now(now);
        match psio::from_json::<String>(&json) {
            Ok(app) => state.broker.who_bills_said(&app),
            Err(_) => state.broker.who_bills_not_said(),
        }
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

/// What the host hands over as bytes of its own: `ptr` is from
/// `alloc(len)` and is this module's from here on.
unsafe fn taken(ptr: *mut u8, len: usize) -> Vec<u8> {
    // (As `alloc` made it: of capacity `len`, and of 1 for none.)
    Vec::from_raw_parts(ptr, len, len.max(1))
}

/// The host's list of the verify services `app`'s plugin may name in
/// evidence: `app` is text, the app the host was asked for, and `packed`
/// (from `alloc`, this module's from here on) is one packed
/// `crate::broker::Verifiers`, a list of account numbers or none where the
/// host could not read it. What "could not be read" is and does is the
/// broker's (`Broker::verifiers_said`): what waited for the list is refused
/// and nothing is kept, so that the host is asked again by the next
/// transaction with evidence; and bytes that are not exactly that record,
/// or an `app` that is not an account's name, are taken the same way. No
/// name is turned to a number here.
#[no_mangle]
pub unsafe extern "C" fn set_verifiers(
    app: *const u8,
    app_len: usize,
    packed: *mut u8,
    packed_len: usize,
    now: u64,
) -> u64 {
    let (app, packed) = (text(app, app_len), taken(packed, packed_len));
    with(|state| {
        state.broker.set_now(now);
        state.broker.verifiers_said(&app, &packed);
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
        Under::Nothing,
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
        Under::Nothing,
    )
}

/// A CALL THAT ONLY READS: `call` by the view of `app` (with a `marker`
/// that is not the empty text: `call_beside`, with the byte values given
/// by `beside`), and the host's word that nobody pressed anything to have
/// it made. That word is said with the request itself
/// (`Broker::request_as_reads`), so the whole chain is held to the one
/// table (`crate::show::refused`), whichever plugin calls. Which calls
/// are in the chain is the broker's own record, kept by value with every
/// request the call caused: what a module sends while it is entered for a
/// request of the chain, or for the one answer to a call it sent there,
/// unless it names another open request of its own; and so for as long
/// as what the call caused lives, also once the call itself is over. Not
/// held, though a read may stand behind it: what a plugin does at an item
/// of a stream (also of a subscription a read opened) and at a
/// notification it sent itself (also from inside a read). And what is no
/// read's doing: its page's next call.
///
/// (There is no `shown` here: a `present` in such a chain is refused, so
/// whether another app's view could be shown for it is never asked.)
#[no_mangle]
pub unsafe extern "C" fn call_reads(
    app: *const u8,
    app_len: usize,
    method: *const u8,
    method_len: usize,
    json: *const u8,
    json_len: usize,
    marker: *const u8,
    marker_len: usize,
    now: u64,
) -> u64 {
    // (Taken whatever the marker: a value given for this call is no
    // other call's.)
    let bytes = BESIDE.with(|b| std::mem::take(&mut *b.borrow_mut()));
    let marker = text(marker, marker_len);
    request(
        text(app, app_len),
        text(method, method_len),
        text(json, json_len),
        now,
        false,
        (!marker.is_empty()).then_some((marker, bytes)),
        Under::Reads,
    )
}

/// THE CALL THAT SHOWS ONE STORED ACTION: `call` by the view of `app`
/// (with a `marker` that is not the empty text: `call_beside`, with the
/// byte values given by `beside`), under the `ticket` the host was handed
/// for that action in a `show`. What is entered and what is refused is the
/// broker's (`Broker::request_as_for_ticket`): a number that is no open
/// ticket of `app`'s own is answered an error in `outside`, under the
/// outcome's `request`, and no plugin is handed anything.
#[no_mangle]
pub unsafe extern "C" fn call_ticket(
    app: *const u8,
    app_len: usize,
    method: *const u8,
    method_len: usize,
    json: *const u8,
    json_len: usize,
    marker: *const u8,
    marker_len: usize,
    ticket: u64,
    now: u64,
) -> u64 {
    // (Taken whatever the marker: a value given for this call is no
    // other call's.)
    let bytes = BESIDE.with(|b| std::mem::take(&mut *b.borrow_mut()));
    let marker = text(marker, marker_len);
    request(
        text(app, app_len),
        text(method, method_len),
        text(json, json_len),
        now,
        false,
        (!marker.is_empty()).then_some((marker, bytes)),
        Under::Ticket(ticket),
    )
}

/// The view of `app` lets go of a request it made with `call`. The
/// number of a request that another app's view made changes nothing.
#[no_mangle]
pub unsafe extern "C" fn cancel(app: *const u8, app_len: usize, request: u64, now: u64) -> u64 {
    let app = text(app, app_len);
    with(|state| {
        state.broker.set_now(now);
        // (That a request only reads is kept by the broker, with the
        // request and with what it caused: nothing is forgotten for it
        // here. The broker ends a request only for the view that made it:
        // another app's request is not over because this view names its
        // number.)
        let stopped = state.live.stop(&mut state.broker, &app, request);
        if !stopped && !state.live.has(request) {
            state.broker.cancel_as(&view_address(&app), request);
            // WHAT IS KEPT HERE FOR A REQUEST is let go of as the broker
            // lets go of the request: only for the app whose view made
            // it. Another app's view that names the number ends nothing
            // of it, so its answer is still read by the method it was
            // asked with, with its byte values beside it where it had
            // them, and what is presented for it is presented still.
            let own = state
                .calls
                .get(&request)
                .is_some_and(|(asker, _)| *asker == app);
            if own {
                state.calls.remove(&request);
                state.beside.remove(&request);
                state.broker.forget_shown(request);
            }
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
    live_query(app, query, Under::Nothing, now)
}

/// `live`, FOR A QUERY THAT ONLY READS: with the host's word, as
/// `call_reads` is. The mark holds for as long as the query is open.
#[no_mangle]
pub unsafe extern "C" fn live_reads(
    app: *const u8,
    app_len: usize,
    query: *const u8,
    query_len: usize,
    now: u64,
) -> u64 {
    let app = text(app, app_len);
    let query = std::slice::from_raw_parts(query, query_len);
    live_query(app, query, Under::Reads, now)
}

/// `live`, in THE CALL THAT SHOWS ONE STORED ACTION: under a `ticket`, as
/// `call_ticket` is.
#[no_mangle]
pub unsafe extern "C" fn live_ticket(
    app: *const u8,
    app_len: usize,
    query: *const u8,
    query_len: usize,
    ticket: u64,
    now: u64,
) -> u64 {
    let app = text(app, app_len);
    let query = std::slice::from_raw_parts(query, query_len);
    live_query(app, query, Under::Ticket(ticket), now)
}

/// What a view's request is entered under.
#[derive(Clone, Copy)]
enum Under {
    /// Nothing: the view's own call, as ever.
    Nothing,
    /// The host's word that it only reads (`call_reads`, `live_reads`).
    Reads,
    /// The ticket of the stored action it shows (`call_ticket`,
    /// `live_ticket`).
    Ticket(u64),
}

/// A live query of the view of `app`, entered under `under`.
fn live_query(app: String, query: &[u8], under: Under, now: u64) -> u64 {
    with(|state| {
        state.broker.set_now(now);
        let opened = match under {
            Under::Nothing => state.live.open(&mut state.broker, &app, query),
            Under::Reads => state
                .live
                .open_reads(&mut state.broker, &app, query, OnlyReads::Dock),
            Under::Ticket(ticket) => {
                state
                    .live
                    .open_for_ticket(&mut state.broker, &app, query, ticket)
            }
        };
        match opened {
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
        Under::Nothing,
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
/// and they), and its reply's go back so. `under`: what the request is
/// entered under (`call_reads`, `call_ticket`).
fn request(
    app: String,
    method: String,
    json: String,
    now: u64,
    shown: bool,
    beside: Option<(String, Vec<Vec<u8>>)>,
    under: Under,
) -> u64 {
    if !crate::broker::valid_app(&app) {
        return give(&Outcome {
            error: Some(format!("{app:?} is not an account's name")),
            ..Outcome::default()
        });
    }
    with(|state| {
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
                let view = view_address(&app);
                let request = match under {
                    Under::Nothing => state.broker.request_as(&view, &app, &method, body),
                    Under::Reads => {
                        state
                            .broker
                            .request_as_reads(&view, &app, &method, body, OnlyReads::Dock)
                    }
                    Under::Ticket(ticket) => state
                        .broker
                        .request_as_for_ticket(&view, &app, &method, body, ticket),
                };
                if shown {
                    state.broker.show_others_for(request);
                }
                state.calls.insert(request, (app, method));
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
        if table_wire::is_table(&asked) {
            // A TABLE CALL'S ANSWER IS NOT GIVEN HERE (`table_reply`): no
            // JSON is read as a row or a page, and none as the words of a
            // failure. The plugin that asked is failed in words, nothing
            // the host passed is handed on, and the host is told.
            state.host_calls.remove(&id);
            state
                .broker
                .host_fail(id, &not_a_result(TABLE_BY_TABLE_REPLY));
            return state.settle(
                now,
                Outcome {
                    error: Some(TABLE_BY_TABLE_REPLY.to_string()),
                    ..Outcome::default()
                },
            );
        }
        if method != psibase_client_plugin::envelope::NEXT || asked == SUBMIT || asked == SHOW {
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
        // terminal's host does natively, rust/psicl/src/driver.rs, `PRESENT`).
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
        if asked == SUBMIT {
            // A TRANSACTION'S RESULT IS NOT GIVEN HERE (`host_applied`): no
            // JSON is read as one. The broker's own rule refuses the answer
            // and fails the plugin that submitted (`Broker::host_reply`);
            // nothing the host passed is handed on, and the host is told.
            state.broker.host_reply(id, &method, Vec::new());
            return state.settle(
                now,
                Outcome {
                    error: Some(SUBMIT_BY_APPLIED.to_string()),
                    ..Outcome::default()
                },
            );
        }
        if asked == SHOW {
            // NOR IS A SHOW ANSWERED HERE (`show_taken`): where it was
            // taken is a number of the host's, and no JSON is read as
            // one. The broker's own rule refuses the answer and fails the
            // plugin that asked (`Broker::host_reply`); no ticket of the
            // show opens, and the host is told.
            state.broker.host_reply(id, &method, Vec::new());
            return state.settle(
                now,
                Outcome {
                    error: Some(SHOW_BY_TAKEN.to_string()),
                    ..Outcome::default()
                },
            );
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

/// THE RESULT OF A TRANSACTION: the answer to the host call `submit`
/// numbered `id`. `applied` (from `alloc`, this module's from here on) is
/// one packed `psibase_client_plugin::host::Applied`, and the plugin that
/// submitted is handed it as it came. What is taken and what is refused is
/// the broker's (`Broker::host_applied`): bytes that are not exactly that
/// record, or an `id` that is an open host call but no transaction, fail
/// that call's module in words, and the outcome's `error` says why. An `id`
/// that is no open host call is nothing, as for `host_reply`.
#[no_mangle]
pub unsafe extern "C" fn host_applied(
    id: u64,
    applied: *mut u8,
    applied_len: usize,
    now: u64,
) -> u64 {
    let applied = taken(applied, applied_len);
    with(|state| {
        state.host_calls.remove(&id);
        state.presenting.remove(&id);
        state.broker.set_now(now);
        let error = state.broker.host_applied(id, applied).err();
        state.settle(
            now,
            Outcome {
                error,
                ..Outcome::default()
            },
        )
    })
}

/// THE ANSWER TO A SHOW: the host call `show` numbered `id` was taken at
/// `place`, the host's own number for where its stored actions are shown
/// (a page). What is done with it is the broker's (`Broker::show_taken`):
/// what that place held ends, the show's tickets are open there, and only
/// then is the plugin that asked answered.
///
/// WHETHER THE TAKING STOOD IS SAID IN THE OUTCOME: its `error` is none
/// where the show's tickets are open at `place` now, and is one sentence
/// (`SHOW_NOT_TAKEN`) where nothing was taken: the show's call is over
/// (nobody waits for it any more), it was taken before, or `id` is no
/// open show. A call of another kind stays open for its own answer. A
/// host that tells somebody of a show has this to go by.
#[no_mangle]
pub extern "C" fn show_taken(id: u64, place: u64, now: u64) -> u64 {
    with(|state| {
        state.broker.set_now(now);
        let mut stood = false;
        if state.host_calls.get(&id).is_some_and(|asked| asked == SHOW) {
            state.host_calls.remove(&id);
            stood = state.broker.show_taken(id, place);
        }
        state.settle(
            now,
            Outcome {
                error: (!stood).then(|| SHOW_NOT_TAKEN.to_string()),
                ..Outcome::default()
            },
        )
    })
}

/// The place shows were taken at is gone (its page closed): the tickets
/// of what it held end (`Broker::place_gone`).
#[no_mangle]
pub extern "C" fn place_gone(place: u64, now: u64) -> u64 {
    with(|state| {
        state.broker.set_now(now);
        state.broker.place_gone(place);
        state.settle(now, Outcome::default())
    })
}

/// THE ANSWER TO A TABLE CALL: to the host call `table_get`, `table_scan`
/// or `table_apply` numbered `id`. `body` (from `alloc`, this module's from
/// here on) is one packed record: the result, or with `failed` the packed
/// text of why the call failed. What is taken is `table_wire::answer`'s,
/// and the plugin is handed the very bytes: bytes that are not exactly the
/// record of that call, or an `id` that is an open host call but no table
/// call, fail that call's module in words, and the outcome's `error` says
/// why. An `id` that is no open host call is nothing, as for `host_reply`.
#[no_mangle]
pub unsafe extern "C" fn table_reply(
    id: u64,
    failed: u32,
    body: *mut u8,
    body_len: usize,
    now: u64,
) -> u64 {
    let body = taken(body, body_len);
    with(|state| {
        let Some(asked) = state.host_calls.remove(&id) else {
            return state.settle(now, Outcome::default());
        };
        state.broker.set_now(now);
        // (A `present` answered here is failed below, as every call that is
        // no table call is: its view was not shown, and the presentation
        // is over before its plugin hears so, as for an error by
        // `host_reply`.)
        if let Some((app, request)) = state.presenting.remove(&id) {
            state.broker.presentation_undecided(&app, &request);
        }
        let error = match table_wire::answer(&asked, failed != 0, body) {
            Answer::Result(body) => {
                state.broker.host_reply(id, OK, body);
                None
            }
            Answer::Failed(words) => {
                state.broker.host_fail(id, &words);
                None
            }
            Answer::NotAnAnswer(why) => {
                state.broker.host_fail(id, &not_a_result(&why));
                Some(why)
            }
        };
        state.settle(
            now,
            Outcome {
                error,
                ..Outcome::default()
            },
        )
    })
}

#[no_mangle]
pub extern "C" fn tick(now: u64, paused_ms: u64) -> u64 {
    with(|state| {
        state.broker.expire(now, paused_ms);
        state.settle(now, Outcome::default())
    })
}
