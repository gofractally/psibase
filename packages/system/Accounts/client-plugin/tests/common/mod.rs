//! The host accounts' plugin's tests play: the persistent tables, what the
//! plugin asked of it, the live queries its view opened, the node's
//! answers to the plugin's reads of its own service, which the test
//! scripts, and the host's answers about names, which are the plugin
//! library's played host's. No node and no broker.
#![allow(dead_code)]

use accounts_client_plugin::__dispatcher as plugin;
use accounts_client_plugin::api;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
pub use psibase_client_plugin::host::{Action, Applied, PickOptions, Picked, MAX_READ};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{account, method};
use std::collections::{BTreeMap, VecDeque};

pub const VIEW: &str = "accounts/view";

/// The id the host says every transaction it applied has, and its text as
/// the plugin answers it to a view.
pub const APPLIED: [u8; 32] = [0xab; 32];
pub fn applied_text() -> String {
    "ab".repeat(32)
}

/// The smallest core module, and one with a section (a type section: one
/// function type, no parameters, no results).
pub const EMPTY_MODULE: &[u8] = b"\0asm\x01\0\0\0";
pub const MODULE: &[u8] = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0";
/// Another program: the same with a custom section "a".
pub const OTHER_MODULE: &[u8] = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\0\x02\x01a";

/// The host: the persistent tables, and what the plugin asked of it.
#[derive(Default)]
pub struct Host {
    pub store: Store,
    /// `tx_add_allowed` as it came: (handle, actions, how).
    pub allowed: Vec<(u64, Vec<Action>, u8)>,
    /// What the broker answers `tx_callers`: the transaction the plugin
    /// that asks has open (none: it opened none).
    pub asker_opened: Option<u64>,
    /// `submit` as it came.
    pub submitted: Vec<Vec<Action>>,
    /// `present` as it came: (route, request).
    pub presented: Vec<(String, String)>,
    pub dismissed: Vec<String>,
    /// Every other request to the host that is not a table's, by method.
    pub other: Vec<String>,
    /// The files of the device by the host's handle: the name and the bytes.
    pub files: std::collections::BTreeMap<u64, (String, Vec<u8>)>,
    /// What the person chooses when next asked (none: nothing).
    pub pick: Option<u64>,
    /// What the plugin asked could be chosen, each time.
    pub choosers: Vec<PickOptions>,
    /// Every read of a file: the handle and the offset.
    pub reads: Vec<(u64, u64)>,
    /// Every page of a table the plugin read, by the table's name.
    pub ranges: Vec<String>,
    /// THE HOST ENDS A PAGE SOONER THAN IT WAS ASKED TO: at this many rows
    /// (a host's page has a most of bytes too, so a page of fewer rows
    /// than asked need not be the last). None: at the rows asked for.
    pub page_most: Option<u32>,
    /// Every notification the plugin sent that is no answer: (to, method).
    pub notified: Vec<(String, String)>,
    /// THE HOST DOES NOT ANSWER A WRITE of the tables while this is set:
    /// the requests wait in `held_writes` until `release_writes`.
    pub hold_writes: bool,
    pub held_writes: Vec<Envelope>,
    /// The items each live query was answered with since last asked.
    pub items: BTreeMap<u64, Vec<Live>>,
    /// The answers that are no item, by request.
    pub replies: BTreeMap<u64, Envelope>,
    /// WHAT THE NODE ANSWERS THE PLUGIN'S READS of its own service (`read`),
    /// one for each read, in order: the answer's bytes and the block they
    /// are of, or the failure's words. A read the test scripted no answer
    /// for is refused, in words that say so.
    pub node: VecDeque<Result<(Vec<u8>, u32), String>>,
    /// Every read of the node the plugin made: its content type and bytes.
    pub node_reads: Vec<(String, Vec<u8>)>,
    /// THE HOST'S ANSWERS ABOUT NAMES (`account_names`), as every host
    /// gives them: the plugin library's own played host, by the one rule,
    /// over the accounts a test registers with it.
    pub names: psibase_client_plugin::names::testing::Played,
    /// Every `account_names` the plugin asked the host: the numbers, in order.
    pub name_calls: Vec<Vec<u64>>,
    /// A HOST THAT DOES NOT ANSWER BY THE RULE: its `account_names` of
    /// this place among the calls (the first is 0) is answered with this,
    /// whatever was asked: names of any number, or the failure's words.
    pub names_instead: BTreeMap<usize, Result<Vec<String>, String>>,
}

impl Host {
    pub fn start() -> Host {
        let mut host = Host::default();
        host.sign_in("alice");
        host
    }

    /// The module as new, for `user`, over the same store.
    pub fn sign_in(&mut self, user: &str) {
        broker::reset();
        broker::login(plugin, user, "accounts", "c0ffee");
        self.serve(None);
    }

    pub fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if let Some(answered) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(answered)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else if request == Some(answered) {
                        reply = Some(envelope);
                    } else {
                        self.replies.insert(answered, envelope);
                    }
                    continue;
                }
                if envelope.to != HOST || envelope.request == 0 {
                    self.notified
                        .push((envelope.to.clone(), envelope.method.clone()));
                    continue;
                }
                if self.hold_writes && envelope.method == "table_apply" {
                    self.held_writes.push(envelope);
                    continue;
                }
                let (method, body) = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap()),
                        )
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        self.ranges.push(a.table.clone());
                        let mut page = a.page;
                        if let Some(most) = self.page_most {
                            page.first = page.first.map(|rows| rows.min(most));
                            page.last = page.last.map(|rows| rows.min(most));
                        }
                        (
                            OK,
                            psio::to_pssz(&self.store.scan(&a.table, &page).unwrap()),
                        )
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes).unwrap()))
                    }
                    "tx_callers" => (OK, psio::to_pssz(&self.asker_opened)),
                    "tx_add_allowed" => {
                        let a: args::tx_add_allowed = psio::from_pssz(&envelope.body).unwrap();
                        self.allowed.push((a.handle, a.actions, a.how));
                        (OK, Vec::new())
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        (
                            OK,
                            psio::to_pssz(&Applied {
                                id: Some(APPLIED),
                                block: None,
                                answers: None,
                            }),
                        )
                    }
                    "pick_files" => {
                        let a: args::pick_files = psio::from_pssz(&envelope.body).unwrap();
                        self.choosers.push(a.options);
                        let picked: Vec<Picked> = self
                            .pick
                            .take()
                            .into_iter()
                            .map(|handle| Picked {
                                handle,
                                name: self.files[&handle].0.clone(),
                                path: self.files[&handle].0.clone(),
                                size: self.files[&handle].1.len() as u64,
                            })
                            .collect();
                        (OK, psio::to_pssz(&picked))
                    }
                    "read_file" => {
                        let a: args::read_file = psio::from_pssz(&envelope.body).unwrap();
                        self.reads.push((a.handle, a.offset));
                        assert!(a.length <= MAX_READ);
                        // A handle the person did not choose: refused, as every host refuses it.
                        match self.files.get(&a.handle) {
                            None => (ERROR, psio::to_pssz(&"refused: no such file".to_string())),
                            Some((_, bytes)) => {
                                let from = (a.offset as usize).min(bytes.len());
                                let to = (from + a.length as usize).min(bytes.len());
                                (OK, psio::to_pssz(&bytes[from..to].to_vec()))
                            }
                        }
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&envelope.body).unwrap();
                        self.presented.push((a.route, a.request));
                        (OK, Vec::new())
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&envelope.body).unwrap();
                        self.dismissed.push(a.request);
                        (OK, Vec::new())
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        self.node_reads
                            .push((a.request.content_type, a.request.body));
                        match self.node.pop_front() {
                            Some(Ok((body, number))) => (
                                OK,
                                psio::to_pssz(&Stamped {
                                    body,
                                    block: Some(Stamp {
                                        number,
                                        id: String::new(),
                                    }),
                                }),
                            ),
                            Some(Err(why)) => (ERROR, psio::to_pssz(&why)),
                            None => (
                                ERROR,
                                psio::to_pssz(
                                    &"refused: the test scripted no answer of the node".to_string(),
                                ),
                            ),
                        }
                    }
                    "account_names" => {
                        let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                        let place = self.name_calls.len();
                        self.name_calls.push(a.numbers);
                        let said = match self.names_instead.remove(&place) {
                            Some(instead) => instead.map(|names| psio::to_pssz(&names)),
                            None => self
                                .names
                                .host_call("accounts", &envelope.method, &envelope.body)
                                .expect("the played host answers `account_names`"),
                        };
                        match said {
                            Ok(names) => (OK, names),
                            Err(why) => (ERROR, psio::to_pssz(&why)),
                        }
                    }
                    other => {
                        self.other.push(other.to_string());
                        (OK, Vec::new())
                    }
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of `from` on a chain of requests that `origin`'s view started.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = next_request();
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
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// Accounts' own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("accounts", VIEW, method, body)
    }

    /// The plugin of `app`, on `app`'s own page, with its transaction 7
    /// open, has `module` (as [`upload`] forms it) set for `account`.
    pub fn app_sets(&mut self, app: &str, account: &str, module: &[u8]) -> Result<Vec<u8>, String> {
        self.asker_opened = Some(7);
        self.call_on(app, app, "set_code", set_code(account, module))
    }

    /// The plugin of `app`, on `app`'s own page, with its transaction 7
    /// open, has the pages of `account` published from the folder of `hash`.
    pub fn app_publishes(
        &mut self,
        app: &str,
        account: &str,
        hash: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.asker_opened = Some(7);
        self.call_on(
            app,
            app,
            "set_entry",
            set_entry(account, accounts_client_plugin::SITE_KIND, hash),
        )
    }

    /// The requests about an account's pages that wait, as the view's live
    /// query says them now.
    pub fn page_requests(&mut self) -> Vec<serde_json::Value> {
        self.now(PAGE_ROWS)["data"]["pageRequests"]
            .as_array()
            .expect("pageRequests")
            .clone()
    }

    /// The apps trusted to publish pages, as (account, app), as the view's
    /// live query says them now.
    pub fn trusted_pages(&mut self) -> Vec<(String, String)> {
        self.now(PAGE_TRUSTS)["data"]["trustedPages"]
            .as_array()
            .expect("trustedPages")
            .iter()
            .map(|row| {
                (
                    row["account"].as_str().unwrap().to_string(),
                    row["app"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    pub fn answer(&mut self, id: &str, allow: bool, always: bool) -> Result<Vec<u8>, String> {
        self.view(
            "answer_request",
            psio::to_pssz(&(id.to_string(), allow, always)),
        )
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started, and does not wait for its answer. Its number.
    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        let request = next_request();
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
        self.serve(None);
        request
    }

    /// Accounts' own view opens a live query. Its number.
    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.send("accounts", VIEW, "live", psio::to_pssz(&(query,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve(None);
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// What `request` was answered with, if it was: its result, or the failure's words.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve(None);
        self.replies
            .remove(&request)
            .map(|reply| match reply.method == OK {
                true => Ok(reply.body),
                false => Err(psio::from_pssz::<String>(&reply.body).unwrap_or_default()),
            })
    }

    /// The asker lets go of the live query.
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
        self.serve(None);
    }

    /// The host answers the writes it held (`hold_writes`), in order.
    pub fn release_writes(&mut self) {
        self.hold_writes = false;
        for envelope in std::mem::take(&mut self.held_writes) {
            let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
            broker::reply(
                plugin,
                envelope.request,
                OK,
                psio::to_pssz(&self.store.apply(&a.writes).unwrap()),
            );
        }
        self.serve(None);
    }

    /// What a query that the view opens now is answered with, read as the
    /// GraphQL response it is; the query is let go of again.
    pub fn now(&mut self, text: &str) -> serde_json::Value {
        self.now_with(text, "{}").1
    }

    /// The same for a query with `variables` (JSON): the one item it is
    /// answered with, and what that item's answer says.
    pub fn now_with(&mut self, text: &str, variables: &str) -> (Live, serde_json::Value) {
        let prepared = Prepared::new(text);
        let query = self.open(prepared.request(variables));
        let item = self.item(query);
        self.withdraw(query);
        let said = prepared.read(&item.answer);
        (item, said)
    }

    /// The requests that wait, as the view's live query says them now.
    pub fn requests(&mut self) -> Vec<serde_json::Value> {
        self.now(REQUESTS)["data"]["requests"]
            .as_array()
            .expect("requests")
            .clone()
    }

    /// The trusted apps, as (account, app), as the view's live query says them now.
    pub fn trusted(&mut self) -> Vec<(String, String)> {
        self.now(TRUSTED)["data"]["trusted"]
            .as_array()
            .expect("trusted")
            .iter()
            .map(|row| {
                (
                    row["account"].as_str().unwrap().to_string(),
                    row["app"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    /// Whether the plugin asked the host for anything that signs or shows (or for anything beside its tables).
    pub fn quiet(&self) -> bool {
        self.allowed.is_empty()
            && self.submitted.is_empty()
            && self.presented.is_empty()
            && self.other.is_empty()
            && self.node_reads.is_empty()
    }

    /// The device has `bytes` as the file `name`, and the person chooses it
    /// when next asked; the handle.
    pub fn has_file(&mut self, handle: u64, name: &str, bytes: &[u8]) -> u64 {
        self.files
            .insert(handle, (name.to_string(), bytes.to_vec()));
        self.pick = Some(handle);
        handle
    }

    /// Accounts' own view has the person choose.
    pub fn choose(&mut self) -> Option<api::Chosen> {
        let body = self.view("choose_program", psio::to_pssz(&())).unwrap();
        psio::from_pssz(&body).unwrap()
    }

    pub fn replace(
        &mut self,
        account: &str,
        handle: u64,
        code_hash: &str,
    ) -> Result<String, String> {
        self.view(
            "replace_program",
            psio::to_pssz(&(account.to_string(), handle, code_hash.to_string())),
        )
        .map(|body| psio::from_pssz(&body).unwrap())
    }
}

/// What an upload of `module` carries: the size it states (the module's
/// own length) and the code, a stream that holds the module not compressed.
/// The two differ in length, so a test tells which of them a place holds.
pub fn upload(module: &[u8]) -> (u32, Vec<u8>) {
    (module.len() as u32, psibase::code_not_compressed(module))
}

/// The hex of the SHA-256 of `bytes`.
pub fn hash_hex(bytes: &[u8]) -> String {
    psibase::sha256(bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `set_code`'s arguments for `module`, formed as [`upload`] forms it.
pub fn set_code(account: &str, module: &[u8]) -> Vec<u8> {
    let (size, code) = upload(module);
    set_code_as_given(account, size, &code)
}

/// `set_code`'s arguments: `code` and the size stated for it, whatever they are.
pub fn set_code_as_given(account: &str, inflated_size: u32, code: &[u8]) -> Vec<u8> {
    psio::to_pssz(&(account.to_string(), inflated_size, code.to_vec()))
}

/// The hash of a folder of pages (the 32 bytes inside its id), another,
/// and the hash that takes an account's pages down.
pub const FOLDER: [u8; 32] = [0x11; 32];
pub const OTHER_FOLDER: [u8; 32] = [0x22; 32];
pub const NO_PAGES: [u8; 32] = [0; 32];

/// `set_entry`'s arguments, whatever they are.
pub fn set_entry(account: &str, kind: u8, hash: &[u8]) -> Vec<u8> {
    psio::to_pssz(&(account.to_string(), kind, hash.to_vec()))
}

/// The one action that sets `account`'s pages to the folder of `hash`:
/// `setcode::setEntry(account, SITE_KIND, hash)` as the service's own
/// wrapper packs it.
pub fn the_entry(account: &str, hash: [u8; 32]) -> Vec<Action> {
    vec![Action {
        method: method!("setEntry"),
        data: psibase::services::setcode::Wrapper::pack()
            .setEntry(
                AccountNumber::from_exact(account).unwrap(),
                psibase::SITE_KIND,
                hash.into(),
            )
            .rawData
            .to_vec(),
        service: Some(account!("setcode")),
    }]
}

/// What became of a call that has an action added: `added`, `asked` (the
/// person is asked: a `needs-user` of accounts), or the failure's words.
pub fn outcome(result: &Result<Vec<u8>, String>) -> String {
    match result {
        Ok(_) => "added".to_string(),
        Err(failure) if failure.starts_with("needs-user: accounts ") => "asked".to_string(),
        Err(failure) => failure.clone(),
    }
}

/// The id of a `needs-user` failure of accounts.
pub fn needed(failure: &str) -> String {
    let rest = failure
        .strip_prefix("needs-user: accounts ")
        .unwrap_or_else(|| panic!("not a needs-user of accounts: {failure}"));
    rest.split_once(": ").unwrap().0.to_string()
}

/// `setcode::setCode(account, 0, 0, inflated_size, code)` as the service's own wrapper packs it.
pub fn packed(account: &str, inflated_size: u32, code: &[u8]) -> Vec<u8> {
    psibase::services::setcode::Wrapper::pack()
        .setCode(
            AccountNumber::from_exact(account).unwrap(),
            0,
            0,
            inflated_size,
            code.to_vec().into(),
        )
        .rawData
        .to_vec()
}

/// The one action that replaces `account`'s program with `module`, formed as [`upload`] forms it.
pub fn the_action(account: &str, module: &[u8]) -> Vec<Action> {
    let (size, code) = upload(module);
    the_action_as_given(account, size, &code)
}

pub fn the_action_as_given(account: &str, inflated_size: u32, code: &[u8]) -> Vec<Action> {
    vec![Action {
        method: method!("setCode"),
        data: packed(account, inflated_size, code),
        service: Some(account!("setcode")),
    }]
}

fn next_request() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(100);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The requests that wait, whole.
pub const REQUESTS: &str = "{ requests { id app account codeHash size question always askedAt } }";
/// The apps that are always trusted.
pub const TRUSTED: &str = "{ trusted { account app since } }";
/// The requests about an account's pages that wait, whole; and the apps
/// that are always trusted to publish pages.
pub const PAGE_ROWS: &str =
    "{ pageRequests { id app account question note always folderId askedAt } }";
pub const PAGE_TRUSTS: &str = "{ trustedPages { account app kind since } }";
/// Whom each of the accounts named has its signing done by: the one field
/// that is of the chain, with the names as the query's variable.
pub const AUTH_SERVICES: &str =
    "query($accounts: [String!]!) { authServices(accounts: $accounts) }";
/// What each of the accounts given by its number is called: the field the
/// host is asked for, with the numbers as the query's variable.
pub const ACCOUNT_NAMES: &str =
    "query($accounts: [AccountNumber!]!) { accountNames(accounts: $accounts) }";

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(api::live::SCHEMA).expect("the published schema");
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

    /// The request's bytes, with `variables` (JSON; an account's number
    /// is written as its own text, which the chain's handlers read).
    pub fn request(&self, variables: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(variables).unwrap();
        self.query
            .request(&self.schema, &values, Some(&psibase::schema_handlers()))
            .unwrap()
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
