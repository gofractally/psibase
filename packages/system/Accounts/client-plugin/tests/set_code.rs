//! `set_code` of accounts' client plugin, the front of setcode: the check of
//! the program on the device, the action it builds, and the person's word
//! before another app's plugin has it added. No node and no broker: a host
//! is played here.

use accounts_client_plugin::__dispatcher as plugin;
use accounts_client_plugin::{api, check_code};
use psibase::services::setcode::action_structs::setCode;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, PickOptions, Picked, MAX_READ};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};

const VIEW: &str = "accounts/view";

/// The smallest core module, and one with a section (a type section: one
/// function type, no parameters, no results).
const EMPTY_MODULE: &[u8] = b"\0asm\x01\0\0\0";
const MODULE: &[u8] = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0";
/// Another program: the same with a custom section "a".
const OTHER_MODULE: &[u8] = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\0\x02\x01a";

/// The host: the persistent tables, and what the plugin asked of it.
#[derive(Default)]
struct Host {
    store: Store,
    /// `tx_add_allowed` as it came: (handle, actions, how).
    allowed: Vec<(u64, Vec<Action>, u8)>,
    /// `submit` as it came.
    submitted: Vec<Vec<Action>>,
    /// `present` as it came: (route, request).
    presented: Vec<(String, String)>,
    dismissed: Vec<String>,
    /// Every other request to the host that is not a table's, by method.
    other: Vec<String>,
    /// The files of the device by the host's handle: the name and the bytes.
    files: std::collections::BTreeMap<u64, (String, Vec<u8>)>,
    /// What the person chooses when next asked (none: nothing).
    pick: Option<u64>,
    /// What the plugin asked could be chosen, each time.
    choosers: Vec<PickOptions>,
    /// Every read of a file: the handle and the offset.
    reads: Vec<(u64, u64)>,
}

impl Host {
    fn start() -> Host {
        let mut host = Host::default();
        host.sign_in("alice");
        host
    }

    /// The module as new, for `user`, over the same store.
    fn sign_in(&mut self, user: &str) {
        broker::reset();
        broker::login(plugin, user, "accounts", "c0ffee");
        self.serve(None);
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (method, body) = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap()),
                        )
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                    }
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
                                id: "abcd".into(),
                                block: None,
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
    fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(100);
        let request = NEXT.fetch_add(1, Ordering::Relaxed);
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
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("accounts", VIEW, method, body)
    }

    /// The plugin of `app`, on `app`'s own page, has `code` set for
    /// `account` in its transaction 7.
    fn app_sets(&mut self, app: &str, account: &str, code: &[u8]) -> Result<Vec<u8>, String> {
        self.call_on(app, app, "set_code", set_code(account, code, Some(7)))
    }

    fn answer(&mut self, id: &str, allow: bool, always: bool) -> Result<Vec<u8>, String> {
        self.view(
            "answer_request",
            psio::to_pssz(&(id.to_string(), allow, always)),
        )
    }

    fn requests(&mut self) -> Vec<api::Asking> {
        let body = self
            .view("requests", psio::to_pssz(&(Page::first(50),)))
            .unwrap();
        let rows: Connection<api::Asking> = psio::from_pssz(&body).unwrap();
        rows.edges.into_iter().map(|edge| edge.node).collect()
    }

    fn trusted(&mut self) -> Vec<(String, String)> {
        let body = self
            .view("trusted", psio::to_pssz(&(Page::first(50),)))
            .unwrap();
        let rows: Connection<api::TrustedApp> = psio::from_pssz(&body).unwrap();
        rows.edges
            .into_iter()
            .map(|edge| (edge.node.account, edge.node.app))
            .collect()
    }

    /// Whether the plugin asked the host for anything that signs or shows (or for anything beside its tables).
    fn quiet(&self) -> bool {
        self.allowed.is_empty()
            && self.submitted.is_empty()
            && self.presented.is_empty()
            && self.other.is_empty()
    }

    /// The device has `bytes` as the file `name`, and the person chooses it
    /// when next asked; the handle.
    fn has_file(&mut self, handle: u64, name: &str, bytes: &[u8]) -> u64 {
        self.files
            .insert(handle, (name.to_string(), bytes.to_vec()));
        self.pick = Some(handle);
        handle
    }

    /// Accounts' own view has the person choose.
    fn choose(&mut self) -> Option<api::Chosen> {
        let body = self.view("choose_program", psio::to_pssz(&())).unwrap();
        psio::from_pssz(&body).unwrap()
    }

    fn replace(&mut self, account: &str, handle: u64, code_hash: &str) -> Result<String, String> {
        self.view(
            "replace_program",
            psio::to_pssz(&(account.to_string(), handle, code_hash.to_string())),
        )
        .map(|body| psio::from_pssz(&body).unwrap())
    }
}

fn set_code(account: &str, code: &[u8], tx: Option<u64>) -> Vec<u8> {
    psio::to_pssz(&(account.to_string(), code.to_vec(), tx))
}

/// The id of a `needs-user` failure of accounts.
fn needed(failure: &str) -> String {
    let rest = failure
        .strip_prefix("needs-user: accounts ")
        .unwrap_or_else(|| panic!("not a needs-user of accounts: {failure}"));
    rest.split_once(": ").unwrap().0.to_string()
}

/// `setcode::setCode(account, 0, 0, code)` as the service's own wrapper packs it.
fn packed(account: &str, code: &[u8]) -> Vec<u8> {
    psibase::services::setcode::Wrapper::pack()
        .setCode(
            AccountNumber::from_exact(account).unwrap(),
            0,
            0,
            code.to_vec().into(),
        )
        .rawData
        .to_vec()
}

fn the_action(account: &str, code: &[u8]) -> Vec<Action> {
    vec![Action {
        method: "setcode.setCode".to_string(),
        data: packed(account, code),
    }]
}

#[test]
fn a_program_is_a_core_module_within_the_size_and_the_refusals_are_plain_words() {
    assert_eq!(check_code(EMPTY_MODULE), Ok(()));
    assert_eq!(check_code(MODULE), Ok(()));
    assert_eq!(check_code(OTHER_MODULE), Ok(()));

    let empty = check_code(b"").unwrap_err();
    assert!(empty.contains("empty"), "{empty}");
    let text = check_code(b"#!/bin/sh\necho hello\n").unwrap_err();
    assert!(
        text.starts_with("This file is not a WebAssembly program"),
        "{text}"
    );
    // The header alone, cut short; and a section that says it is longer than the file.
    let short = check_code(b"\0asm\x01\0").unwrap_err();
    assert!(
        short.starts_with("This file is not a WebAssembly program"),
        "{short}"
    );
    let cut = check_code(&MODULE[..MODULE.len() - 2]).unwrap_err();
    assert!(
        cut.starts_with("This file is not a WebAssembly program"),
        "{cut}"
    );
    // A section whose contents do not parse: a type section that counts one type and has a byte that is no type.
    let bad = check_code(b"\0asm\x01\0\0\0\x01\x02\x01\x7f").unwrap_err();
    assert!(
        bad.starts_with("This file is not a WebAssembly program"),
        "{bad}"
    );
    // A component (the layer word after the version is 1).
    let component = check_code(b"\0asm\x0d\0\x01\0").unwrap_err();
    assert!(component.contains("component"), "{component}");

    // The size: exactly the most is taken (a module with one custom section that fills it), one more is not.
    let filled = |total: usize| {
        let mut module = EMPTY_MODULE.to_vec();
        // id 0, the section's size as a 5-byte LEB128, a name of no bytes, the rest.
        let size = total - module.len() - 6;
        module.push(0);
        for at in 0..5 {
            let more = if at < 4 { 0x80 } else { 0 };
            module.push(((size >> (7 * at)) & 0x7f) as u8 | more);
        }
        module.push(0);
        module.resize(total, 0);
        module
    };
    assert_eq!(check_code(&filled(api::MAX_CODE)), Ok(()));
    let large = check_code(&filled(api::MAX_CODE + 1)).unwrap_err();
    assert!(
        large.contains("too large") && large.contains("8388608"),
        "{large}"
    );
}

#[test]
fn a_refused_program_is_refused_before_anything_is_asked_recorded_or_sent() {
    let mut host = Host::start();
    for (origin, from, tx) in [("accounts", VIEW, None), ("appstore", "appstore", Some(7))] {
        let refused = host
            .call_on(
                origin,
                from,
                "set_code",
                set_code("alice", b"not a program", tx),
            )
            .unwrap_err();
        assert_eq!(refused.split_once(' ').unwrap().0, "refused:", "{refused}");
        assert!(refused.contains("not a WebAssembly program"), "{refused}");
    }
    assert!(host.quiet());
    assert_eq!(host.store.len("Asked"), 0);
}

#[test]
fn accounts_own_view_sends_one_transaction_with_setcodes_action_packed_as_the_service_packs_it() {
    let mut host = Host::start();
    let answer = host
        .view("set_code", set_code("alice", MODULE, None))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<Option<String>>(&answer).unwrap(),
        Some("abcd".to_string()),
        "the transaction's id"
    );
    assert_eq!(host.submitted, vec![the_action("alice", MODULE)]);
    // The same bytes read back as the service's action: the account, the default VM, the program whole.
    let read: setCode = psio::from_pssz(&host.submitted[0][0].data).unwrap();
    assert_eq!(read.service.to_string(), "alice");
    assert_eq!((read.vmType, read.vmVersion), (0, 0));
    assert_eq!(read.code.to_vec(), MODULE);
    // Nobody is asked by the plugin, and no word is said: it is accounts' own transaction.
    assert!(host.allowed.is_empty() && host.presented.is_empty());
    assert_eq!(host.store.len("Asked"), 0);
}

#[test]
fn only_the_signed_in_account_has_its_own_program_replaced() {
    let mut host = Host::start();
    for (origin, from, tx) in [("accounts", VIEW, None), ("appstore", "appstore", Some(7))] {
        let refused = host
            .call_on(origin, from, "set_code", set_code("bob", MODULE, tx))
            .unwrap_err();
        assert_eq!(
            refused,
            "refused: You are signed in as alice. Only bob can replace its own program: sign in as bob first."
        );
        let refused = host
            .call_on(origin, from, "set_code", set_code("Not A Name", MODULE, tx))
            .unwrap_err();
        assert!(refused.contains("is not an account's name"), "{refused}");
    }
    // Not even where the app is always trusted for alice.
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    host.presented.clear();
    assert!(host.app_sets("appstore", "bob", MODULE).is_err());
    assert!(host.quiet());
}

#[test]
fn an_app_that_is_not_trusted_is_asked_about_and_nothing_is_added() {
    let mut host = Host::start();
    let asked = host.app_sets("appstore", "alice", MODULE).unwrap_err();
    let id = needed(&asked);
    assert!(
        asked
            .ends_with(": Accounts needs your OK: Allow appstore to replace the program of alice?"),
        "{asked}"
    );
    assert!(host.allowed.is_empty() && host.submitted.is_empty());
    assert_eq!(host.presented, vec![("request".to_string(), id.clone())]);
    // What accounts' view shows of it.
    let rows = host.requests();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(
        (rows[0].app.as_str(), rows[0].account.as_str()),
        ("appstore", "alice")
    );
    assert_eq!(
        rows[0].question,
        "Allow appstore to replace the program of alice?"
    );
    assert_eq!(rows[0].always, "Always trust appstore for this");
    assert_eq!(rows[0].size as usize, MODULE.len());
    assert_eq!(
        rows[0].code_hash,
        psibase::sha256(MODULE)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    // Asking again is the same request, and still nothing is added.
    assert_eq!(
        needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err()),
        id
    );
    assert_eq!(host.requests().len(), 1);
    assert!(host.allowed.is_empty());
}

#[test]
fn an_approval_is_used_once_for_exactly_the_program_that_was_asked_about() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    assert_eq!(host.dismissed, vec![id.clone()]);
    assert!(host.allowed.is_empty(), "the answer adds nothing by itself");
    // Decided is decided: it is not listed as waiting, and no second answer makes a once into an always.
    assert!(host.requests().is_empty());
    assert!(host.answer(&id, true, true).is_err());
    assert_eq!(host.trusted(), vec![]);

    // The call, delivered once more: added to the app's transaction, with the word `once`.
    let answer = host.app_sets("appstore", "alice", MODULE).unwrap();
    assert_eq!(psio::from_pssz::<Option<String>>(&answer).unwrap(), None);
    assert_eq!(host.allowed, vec![(7, the_action("alice", MODULE), 1)]);
    assert!(
        host.submitted.is_empty(),
        "the opener submits, not accounts"
    );

    // Used up: the same again is asked about again, under a new id.
    host.allowed.clear();
    let again = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    assert_ne!(again, id);
    assert!(host.allowed.is_empty());
}

#[test]
fn an_approval_covers_no_other_program_no_other_app_and_runs_out() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    // Another app: asked about on its own.
    let other = needed(&host.app_sets("shop", "alice", MODULE).unwrap_err());
    assert_ne!(other, id);
    assert!(host.allowed.is_empty());
    // Other bytes from the approved app: not added; the approval is gone with the request it was for.
    let newer = needed(
        &host
            .app_sets("appstore", "alice", OTHER_MODULE)
            .unwrap_err(),
    );
    assert_ne!(newer, id);
    assert!(host.allowed.is_empty());
    assert!(host.app_sets("appstore", "alice", MODULE).is_err());
    assert!(host.allowed.is_empty());

    // An approval nobody used within the time is not used after it.
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    broker::advance(api::REQUEST_KEPT_S * 1000 + 1000);
    let late = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    assert_ne!(late, id);
    assert!(host.allowed.is_empty());
    // And a request nobody decided within the time cannot be decided after it.
    broker::advance(api::REQUEST_KEPT_S * 1000 + 1000);
    assert!(host.requests().is_empty());
    assert!(host.answer(&late, true, true).is_err());
    assert_eq!(host.trusted(), vec![]);
}

#[test]
fn a_refusal_is_heard_once_and_adds_nothing() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, false, true).unwrap();
    assert_eq!(host.trusted(), vec![]);
    let refused = host.app_sets("appstore", "alice", MODULE).unwrap_err();
    assert_eq!(
        refused,
        "declined: You did not allow appstore to replace the program of alice."
    );
    assert!(host.allowed.is_empty());
    // Heard: the next call is a new request.
    assert_ne!(
        needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err()),
        id
    );
    assert!(host.allowed.is_empty());
}

#[test]
fn an_app_that_is_always_trusted_for_the_account_is_not_asked_about() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    assert_eq!(
        host.other,
        Vec::<String>::new(),
        "the trust is accounts' own row: no host is told of it"
    );
    assert_eq!(
        host.trusted(),
        vec![("alice".to_string(), "appstore".to_string())]
    );
    assert!(host.requests().is_empty());
    host.presented.clear();

    // Any program, any number of times: added with the word `standing`, nobody asked, nothing recorded.
    host.app_sets("appstore", "alice", MODULE).unwrap();
    host.app_sets("appstore", "alice", OTHER_MODULE).unwrap();
    assert_eq!(
        host.allowed,
        vec![
            (7, the_action("alice", MODULE), 2),
            (7, the_action("alice", OTHER_MODULE), 2)
        ]
    );
    assert!(host.presented.is_empty());
    assert_eq!(host.store.len("Asked"), 0);

    // The trust is of that app for that account: another app is asked about ...
    host.allowed.clear();
    needed(&host.app_sets("shop", "alice", MODULE).unwrap_err());
    assert!(host.allowed.is_empty());
    // ... and so is the same app for another account (the same device's tables, another account signed in).
    host.sign_in("bob");
    needed(&host.app_sets("appstore", "bob", MODULE).unwrap_err());
    assert!(host.allowed.is_empty());
}

#[test]
fn a_trust_taken_back_is_gone_and_the_app_is_asked_about_again() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    host.view(
        "distrust",
        psio::to_pssz(&("alice".to_string(), "appstore".to_string())),
    )
    .unwrap();
    assert_eq!(host.other, Vec::<String>::new(), "no host is told");
    assert_eq!(host.trusted(), vec![]);
    needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    assert!(host.allowed.is_empty());
}

#[test]
fn nobody_but_accounts_own_view_decides_and_nobody_but_an_apps_own_plugin_on_its_own_page_asks() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.presented.clear();
    // The decision: not the asking app's plugin, not its view, not accounts' view on a request another app started.
    let body = || psio::to_pssz(&(id.clone(), true, true));
    for (origin, from) in [
        ("appstore", "appstore"),
        ("appstore", "appstore/view"),
        ("appstore", VIEW),
        ("accounts", "appstore"),
    ] {
        let refused = host
            .call_on(origin, from, "answer_request", body())
            .unwrap_err();
        assert!(refused.contains("own view"), "{origin} {from}: {refused}");
        for (method, body) in [
            ("requests", psio::to_pssz(&(Page::first(5),))),
            ("trusted", psio::to_pssz(&(Page::first(5),))),
            ("pending_request", psio::to_pssz(&(id.clone(),))),
            (
                "distrust",
                psio::to_pssz(&("alice".to_string(), "appstore".to_string())),
            ),
        ] {
            assert!(
                host.call_on(origin, from, method, body).is_err(),
                "{method}"
            );
        }
    }
    assert_eq!(host.requests().len(), 1, "still waiting");
    assert_eq!(host.trusted(), vec![]);

    // Who has a program set. Trust appstore first, so that only WHO ASKS stands between a call and the action.
    host.answer(&id, true, true).unwrap();
    let who = "refused: An account's program is replaced from the Accounts app, or by an app's own plugin while you are on that app's page.";
    for (origin, from, tx) in [
        // another app's view, with or without a transaction's number
        ("appstore", "appstore/view", Some(7)),
        ("appstore", "appstore/view", None),
        // the trusted app's plugin, on a page of another app; another app's plugin on the trusted app's page
        ("shop", "appstore", Some(7)),
        ("accounts", "appstore", Some(7)),
        // accounts' own plugin or view on a request another app's view started
        ("appstore", "accounts", Some(7)),
        ("accounts", "accounts", Some(7)),
        ("appstore", VIEW, None),
        // the host
        ("appstore", HOST, Some(7)),
    ] {
        assert_eq!(
            host.call_on(origin, from, "set_code", set_code("alice", MODULE, tx))
                .unwrap_err(),
            who,
            "{origin} {from}"
        );
    }
    // The trusted app's own plugin without a transaction of its own; accounts' own view with one.
    let refused = host
        .call_on(
            "appstore",
            "appstore",
            "set_code",
            set_code("alice", MODULE, None),
        )
        .unwrap_err();
    assert!(refused.starts_with("refused: Another app has"), "{refused}");
    let refused = host
        .view("set_code", set_code("alice", MODULE, Some(7)))
        .unwrap_err();
    assert!(
        refused.starts_with("refused: The Accounts app sends its own"),
        "{refused}"
    );
    assert!(host.quiet());
}

#[test]
fn a_chosen_file_is_read_and_checked_on_the_device_and_nothing_is_sent() {
    let mut host = Host::start();
    // Nothing chosen: nothing to show.
    assert_eq!(host.choose(), None);
    assert_eq!(
        host.choosers,
        vec![PickOptions {
            title: api::CHOOSE_TITLE.to_string(),
            multiple: false,
            files: true,
            folders: false,
        }]
    );

    host.has_file(5, "service.wasm", MODULE);
    let chosen = host.choose().unwrap();
    assert_eq!(
        chosen,
        api::Chosen {
            handle: 5,
            name: "service.wasm".to_string(),
            size: MODULE.len() as u64,
            code_hash: psibase::sha256(MODULE)
                .as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            problem: String::new(),
        }
    );

    // A file that is no program: the same words `set_code` refuses with.
    host.has_file(6, "notes.txt", b"#!/bin/sh\necho hello\n");
    let text = host.choose().unwrap();
    assert_eq!(
        text.problem,
        check_code(b"#!/bin/sh\necho hello\n").unwrap_err()
    );
    assert_eq!((text.handle, text.name.as_str()), (6, "notes.txt"));
    host.has_file(7, "empty.wasm", b"");
    assert_eq!(host.choose().unwrap().problem, check_code(b"").unwrap_err());

    // A file larger than any program is not read at all.
    let reads = host.reads.len();
    host.has_file(8, "huge.wasm", &vec![0u8; api::MAX_CODE + 1]);
    let huge = host.choose().unwrap();
    assert!(
        huge.problem.contains("too large") && huge.problem.contains("8388609"),
        "{}",
        huge.problem
    );
    assert_eq!(huge.code_hash, "");
    assert_eq!(host.reads.len(), reads);

    // Choosing sends nothing, asks nobody and writes nothing down.
    assert!(host.submitted.is_empty() && host.allowed.is_empty() && host.presented.is_empty());
    assert!(host.requests().is_empty());

    // Only accounts' own view has the person choose.
    host.pick = Some(5);
    let refused = host
        .call_on("shop", "shop", "choose_program", psio::to_pssz(&()))
        .unwrap_err();
    assert!(refused.contains("own view"), "{refused}");
    assert_eq!(host.choosers.len(), 5);
}

#[test]
fn a_file_longer_than_one_read_is_read_whole_in_the_hosts_pieces() {
    let mut host = Host::start();
    // A module with one custom section that fills it, longer than one read.
    let total = MAX_READ as usize + 1000;
    let mut module = EMPTY_MODULE.to_vec();
    let size = total - module.len() - 6;
    module.push(0);
    for at in 0..5 {
        let more = if at < 4 { 0x80 } else { 0 };
        module.push(((size >> (7 * at)) & 0x7f) as u8 | more);
    }
    module.push(0);
    module.resize(total, 0);
    // (A byte past the first read that tells the pieces apart.)
    module[total - 1] = 9;

    host.has_file(5, "large.wasm", &module);
    let chosen = host.choose().unwrap();
    assert_eq!(chosen.problem, "");
    assert_eq!(chosen.size, total as u64);
    let hash: String = psibase::sha256(&module)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(chosen.code_hash, hash);
    assert_eq!(host.reads[..2], [(5, 0), (5, MAX_READ as u64)]);

    assert_eq!(host.replace("alice", 5, &hash), Ok("abcd".to_string()));
    assert_eq!(host.submitted, vec![the_action("alice", &module)]);
}

#[test]
fn the_confirmed_file_is_sent_as_it_was_shown_or_not_at_all() {
    let mut host = Host::start();
    host.has_file(5, "service.wasm", MODULE);
    let chosen = host.choose().unwrap();

    // Confirmed: one transaction of accounts' own, with setcode's action of exactly the file's bytes.
    assert_eq!(
        host.replace("alice", chosen.handle, &chosen.code_hash),
        Ok("abcd".to_string())
    );
    assert_eq!(host.submitted, vec![the_action("alice", MODULE)]);
    assert!(host.allowed.is_empty() && host.presented.is_empty());
    host.submitted.clear();

    // The file changed after it was shown: nothing is sent.
    host.files
        .insert(5, ("service.wasm".to_string(), OTHER_MODULE.to_vec()));
    let changed = host
        .replace("alice", chosen.handle, &chosen.code_hash)
        .unwrap_err();
    assert!(changed.contains("changed after you chose it"), "{changed}");

    // A file that is no program is not sent, though the view confirms it.
    host.has_file(6, "notes.txt", b"hello");
    let text = host.choose().unwrap();
    let refused = host.replace("alice", 6, &text.code_hash).unwrap_err();
    assert!(
        refused.contains("This file is not a WebAssembly program"),
        "{refused}"
    );

    // Another account than the signed-in one; a file nobody chose; another app's plugin.
    let other = host.replace("bob", 5, &chosen.code_hash).unwrap_err();
    assert!(other.contains("You are signed in as alice"), "{other}");
    assert!(host.replace("alice", 99, &chosen.code_hash).is_err());
    let foreign = host
        .call_on(
            "shop",
            "shop",
            "replace_program",
            psio::to_pssz(&("alice".to_string(), 5u64, chosen.code_hash.clone())),
        )
        .unwrap_err();
    assert!(foreign.contains("own view"), "{foreign}");
    assert!(host.submitted.is_empty());
}
