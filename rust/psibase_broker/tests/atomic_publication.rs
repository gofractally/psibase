//! A deployment uses the ordinary shared transaction protocol. The broker
//! authenticates each participant and forwards its actual action bytes.
//! Matching approvals to the reviewed release belongs to the participating
//! plugins and signing host. This test deliberately exercises no app policy.
use psibase_broker::{
    broker::{guarded_refusal, Asker, Joined, SUBMIT},
    Broker, HostCall, Kind, ModuleIo, Submit, TxAction,
};
use psibase_client_plugin::{
    envelope::{Envelope, ERROR, HOST, OK},
    host::{fronted_method, Action, Allowed, Applied},
    names::AccountNumber,
};
use psio::{from_pssz, to_pssz};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

const EDITOR: &str = "pside";
const ACCOUNTS: &str = "accounts";
const FILES: &str = "ipfs";
const STORE: &str = "appstore";

#[derive(Default, Clone)]
struct Module(Rc<RefCell<Mailbox>>);
#[derive(Default)]
struct Mailbox {
    received: Vec<Envelope>,
    next: Vec<Envelope>,
}

impl ModuleIo for Module {
    fn deliver(&mut self, event: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        let mut mail = self.0.borrow_mut();
        mail.received.push(event.clone());
        for out in &mut mail.next {
            out.instance = event.instance;
        }
        Ok(std::mem::take(&mut mail.next))
    }
}

struct Session {
    broker: Broker,
    modules: HashMap<&'static str, Module>,
    serving: HashMap<&'static str, u64>,
    origin: &'static str,
    root: u64,
    next: u64,
}

impl Session {
    fn start(origin: &'static str) -> Self {
        let mut broker = Broker::new("alice", "development-chain");
        let mut modules = HashMap::new();
        for name in [EDITOR, ACCOUNTS, FILES, STORE, "mail"] {
            let module = Module::default();
            assert!(broker.add_plugin(name, Box::new(module.clone())));
            modules.insert(name, module);
        }
        let mut session = Self {
            broker,
            modules,
            serving: HashMap::new(),
            origin,
            root: 0,
            next: 100,
        };
        session.root = session.request_from_view(origin);
        if origin != EDITOR {
            assert!(session.send(origin, EDITOR, "publish", vec![]).is_empty());
            session
                .serving
                .insert(EDITOR, session.received(EDITOR).request);
        }
        session
    }

    fn request_from_view(&mut self, app: &'static str) -> u64 {
        let root = self
            .broker
            .request_as(&format!("{app}/view"), app, "publish", vec![]);
        assert!(self.broker.pump().is_empty());
        self.serving.insert(app, self.received(app).request);
        root
    }

    fn received(&self, app: &str) -> Envelope {
        self.modules[app]
            .0
            .borrow()
            .received
            .last()
            .unwrap()
            .clone()
    }

    fn send(&mut self, app: &str, to: &str, method: &str, body: Vec<u8>) -> Vec<HostCall> {
        self.next += 1;
        self.modules[app].0.borrow_mut().next.push(Envelope {
            request: self.next,
            to: to.into(),
            method: method.into(),
            body,
            on_behalf_of: Some(self.serving[app]),
            ..Default::default()
        });
        self.broker.notify(app, "tick", vec![]);
        self.broker.pump()
    }

    fn join(&mut self, peer: &'static str, handle: u64) {
        let method = match peer {
            ACCOUNTS => "publish_into",
            FILES => "app_publish_into",
            STORE => "list_into",
            _ => unreachable!(),
        };
        assert!(self
            .send(EDITOR, peer, method, to_pssz(&(handle,)))
            .is_empty());
        let delivered = self.received(peer);
        assert_eq!(delivered.from, EDITOR);
        assert_eq!(delivered.origin.as_deref(), Some(self.origin));
        self.serving.insert(peer, delivered.request);
    }

    // Each participant finishes its RPC before the editor calls the next.
    fn finish_join(&mut self, peer: &str) {
        self.modules[peer].0.borrow_mut().next.push(Envelope {
            in_reply_to: Some(self.serving.remove(peer).unwrap()),
            method: OK.into(),
            ..Default::default()
        });
        self.broker.notify(peer, "tick", vec![]);
        assert!(self.broker.pump().is_empty());
        let response = self.received(EDITOR);
        assert_eq!(response.from, peer);
        assert_eq!(response.method, OK);
    }

    fn host(&mut self, app: &str, method: &str, args: Vec<u8>, expect: &str) -> Vec<u8> {
        assert!(
            self.send(app, HOST, method, args).is_empty(),
            "unexpected driver call"
        );
        let answer = self.received(app);
        assert_eq!(answer.in_reply_to, Some(self.next));
        assert_eq!(
            answer.method,
            expect,
            "{app} {method}: {:?}",
            from_pssz::<String>(&answer.body)
        );
        answer.body
    }

    fn open(&mut self) -> u64 {
        from_pssz(&self.host(EDITOR, "tx_open", vec![], OK)).unwrap()
    }

    fn submit(&mut self, handle: u64) -> HostCall {
        let calls = self.send(EDITOR, HOST, "tx_submit", to_pssz(&(handle,)));
        let [call] = calls.try_into().expect("exactly one driver request");
        assert_eq!(self.broker.open_transactions(), 0);
        call
    }
}

// Service argument tuples, checked against the corresponding next
// Wrapper::pack_from(alice) actions. Keeping psibase out of this crate is
// important for the broker's wasm32-unknown-unknown build.
#[derive(psio::PsszPack)]
struct CodeFile {
    sub: u8,
    name: String,
}

fn release(count: u8, listed: bool) -> Vec<TxAction> {
    let owner = AccountNumber::from_text("alice").unwrap().value;
    let folder = "/apps/pside/release".to_owned();
    // CIDv1 dag-pb, SHA-256 digest [42; 32].
    let cid = "bafybeibkfivcukrkfivcukrkfivcukrkfivcukrkfivcukrkfivcukrkfi".to_owned();
    let mut actions = vec![];
    let mut add = |service: &str, method: &str, data| {
        actions.push(TxAction {
            service: service.into(),
            method: method.into(),
            data,
        });
    };
    let mut code = vec![];
    for sub in 0..count {
        let target = if sub == 0 {
            owner
        } else {
            AccountNumber::from_text("alice+1").unwrap().value
        };
        add(
            "setcode",
            "authCode",
            to_pssz(&(target, [sub + 1; 32], 0u8, 0u8)),
        );
        code.push(CodeFile {
            sub,
            name: ["server/service.wasm", "server/query.wasm"][sub as usize].into(),
        });
    }
    add("setcode", "setEntry", to_pssz(&(owner, 1u8, [42u8; 32])));
    add(
        FILES,
        "setPathIf",
        to_pssz(&(folder.clone(), cid.clone(), Some(cid))),
    );
    add(FILES, "deploy", to_pssz(&(folder, code, true)));
    add(FILES, "followEntry", to_pssz(&(owner,)));
    if listed {
        add(
            STORE,
            "list",
            to_pssz(&(
                "/site".to_string(),
                "Store".to_string(),
                "Shop with friends".to_string(),
                "games".to_string(),
            )),
        );
    }
    actions
}

fn allow(handle: u64, action: Action) -> Vec<u8> {
    to_pssz(&(handle, vec![action], Allowed::Once as u8))
}

fn run(origin: &'static str, count: u8, listed: bool, without_permission: Option<usize>) {
    let expected = release(count, listed);
    let mut s = Session::start(origin);
    let handle = s.open();
    let mut joined = Vec::<Joined>::new();
    for (position, action) in expected.iter().enumerate() {
        let (app, method) = match action.service.as_str() {
            "setcode" => (ACCOUNTS, fronted_method("setcode", &action.method)),
            FILES => (FILES, action.method.clone()),
            STORE => (STORE, action.method.clone()),
            _ => unreachable!(),
        };
        if !s.serving.contains_key(app) {
            if let Some(previous) = joined.last() {
                s.finish_join(&previous.service);
            }
            s.join(app, handle);
            joined.push(Joined {
                service: app.into(),
                how: "once".into(),
            });
        }
        let wire = Action {
            method,
            data: action.data.clone(),
        };
        if without_permission == Some(position) {
            s.host(app, "tx_add", to_pssz(&(handle, vec![wire])), OK);
        } else {
            s.host(app, "tx_add_allowed", allow(handle, wire), OK);
        }
    }
    s.finish_join(&joined.last().unwrap().service);
    let call = s.submit(handle);
    assert_eq!(call.method, SUBMIT);
    assert_eq!(call.root, s.root);
    assert_eq!(call.from, EDITOR);
    assert_eq!(call.app, EDITOR);
    assert_eq!(call.origin, origin);
    assert_eq!(call.kind, Kind::Plugin);
    assert_eq!(
        call.asker,
        if origin == EDITOR {
            Asker::OwnView
        } else {
            Asker::Another
        }
    );
    assert!(call.under.is_none() && !call.notification);
    assert_eq!(call.fuel, 0);
    let submission: Submit = from_pssz(&call.body).unwrap();
    assert_eq!(submission.actions, expected);
    assert_eq!(submission.own, Some(vec![]));
    assert!(submission.evidence.is_none());
    if origin != EDITOR || without_permission.is_some() {
        assert!(call.confirm && call.joined.is_empty());
    } else {
        assert!(!call.confirm);
        assert_eq!(call.joined, joined);
        assert_eq!(
            guarded_refusal(&call.origin, &call.app, None, &call.joined),
            None
        );
    }
    // The driver replies to the broker's id. Only the opener receives the
    // answer on the original tx_submit request, even on denial.
    let local = s.next;
    let (status, body) = if call.confirm {
        (ERROR, to_pssz(&"confirmation required".to_owned()))
    } else {
        (
            OK,
            to_pssz(&Applied {
                id: "ab".repeat(32),
                block: None,
                answers: Some(vec![]),
            }),
        )
    };
    s.broker.host_reply(call.id, status, body.clone());
    assert!(s.broker.pump().is_empty());
    let result = s.received(EDITOR);
    assert_eq!(result.in_reply_to, Some(local));
    assert_eq!(result.method, status);
    assert_eq!(result.body, body);
    // A submission consumes its handle, regardless of what the driver decides.
    s.host(EDITOR, "tx_submit", to_pssz(&(handle,)), ERROR);
}

#[test]
fn pside_publishes_one_exact_transaction_with_the_owning_plugins() {
    for count in 0..=2 {
        for listed in [false, true] {
            run(EDITOR, count, listed, None);
        }
    }
}

#[test]
fn one_missing_word_requires_confirmation_for_the_whole_release() {
    for position in 0..release(2, true).len() {
        run(EDITOR, 2, true, Some(position));
    }
}

#[test]
fn another_apps_request_cannot_become_a_pside_view_approval() {
    run("mail", 2, true, None);
}

#[test]
fn handles_do_not_grant_authority_and_only_accounts_fronts_setcode() {
    let mut s = Session::start(EDITOR);
    let denied = |handle| {
        allow(
            handle,
            Action {
                method: fronted_method("setcode", "setEntry"),
                data: release(0, false)[0].data.clone(),
            },
        )
    };
    s.host(EDITOR, "tx_submit", to_pssz(&(71u64,)), ERROR);
    let handle = s.open();
    s.join(ACCOUNTS, handle);
    s.join(FILES, handle);
    s.host(ACCOUNTS, "tx_add_allowed", denied(handle + 1), ERROR);
    s.host(EDITOR, "tx_add_allowed", denied(handle), ERROR);
    s.host(FILES, "tx_add_allowed", denied(handle), ERROR);
    s.host(ACCOUNTS, "tx_submit", to_pssz(&(handle,)), ERROR);
    s.request_from_view("mail");
    let mail = Action {
        method: "send".into(),
        data: vec![],
    };
    s.host("mail", "tx_add_allowed", allow(handle, mail), ERROR);
    s.host(ACCOUNTS, "tx_add_allowed", denied(handle), OK);
    let submit: Submit = from_pssz(&s.submit(handle).body).unwrap();
    assert_eq!(submit.actions, release(0, false)[..1]);
}
