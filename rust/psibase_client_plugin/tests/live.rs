//! A live query in a module of contract 2, without a host: requests are
//! delivered by hand and what the module sends is read from the outbox.

use pcp::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use pcp::live::{self, Live};
use pcp::rt::testing as host;
use pcp::{interface, Result, Signal};
use psibase_client_plugin as pcp;
use std::cell::{Cell, RefCell};

thread_local! {
    /// What the plugin reads: (block, text).
    static STATE: RefCell<(u32, String)> = RefCell::new((0, String::new()));
    static CHANGED: Signal = Signal::new();
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
    static SIZE: Cell<usize> = const { Cell::new(0) };
    static WATCH: RefCell<Option<live::Watch>> = const { RefCell::new(None) };
    static LOOKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn set(block: u32, text: &str) {
    STATE.with(|s| *s.borrow_mut() = (block, text.to_string()));
    CHANGED.with(|c| c.notify_all());
}

interface! {
    pub trait Api = "test" {
        /// The state, prefixed by the query, again whenever it changes.
        fn live(query: Vec<u8>) -> Live;
        /// The live query of another app's plugin, passed on.
        fn through(app: String, query: Vec<u8>) -> Live;
        /// One item of `SIZE` bytes, then the end.
        fn bulk() -> u32;
        /// Sends an item whoever asked, or nobody did.
        fn stray();
        /// Keeps the live query of `app`'s plugin open and counts on what comes.
        fn look(app: String);
        fn unlook();
        /// What `look` has been handed so far.
        fn looked() -> Vec<String>;
    }
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        let changed = CHANGED.with(|c| c.clone());
        live::serve(&changed, || async {
            EVALUATED.with(|e| e.set(e.get() + 1));
            let (block, text) = STATE.with(|s| s.borrow().clone());
            let mut answer = query.clone();
            answer.extend_from_slice(text.as_bytes());
            Ok(Live {
                block,
                pending: text.ends_with('?'),
                followed: !text.ends_with('~'),
                answer,
            })
        })
        .await
    }
    async fn through(&self, app: String, query: Vec<u8>) -> Result<Live> {
        let mut theirs = live::open(&app, query);
        while let Some(item) = theirs.next().await {
            pcp::rt::next(psio::to_pssz(&item?))?;
        }
        Err("it ended".into())
    }
    async fn bulk(&self) -> Result<u32> {
        pcp::rt::next(vec![7; SIZE.with(|s| s.get())])?;
        Ok(1)
    }
    async fn stray(&self) -> Result<()> {
        pcp::rt::next(b"x".to_vec())
    }
    async fn look(&self, app: String) -> Result<()> {
        let watch = live::watch(&app, b"w".to_vec(), |item| {
            let line = match item {
                Ok(live) => format!("{} {}", live.block, String::from_utf8_lossy(&live.answer)),
                Err(error) => format!("ended: {error}"),
            };
            LOOKED.with(|l| l.borrow_mut().push(line));
        });
        WATCH.with(|w| *w.borrow_mut() = Some(watch));
        Ok(())
    }
    async fn unlook(&self) -> Result<()> {
        WATCH.with(|w| w.borrow_mut().take());
        Ok(())
    }
    async fn looked(&self) -> Result<Vec<String>> {
        Ok(LOOKED.with(|l| l.borrow().clone()))
    }
}

pcp::export! {
    contract: 2,
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

fn start() {
    host::reset();
    STATE.with(|s| *s.borrow_mut() = (1, "one".to_string()));
    host::login(__dispatcher, "alice", "test", "c0ffee");
    assert!(host::sent().is_empty());
}

fn ask(from: &str, request: u64, method: &str, body: Vec<u8>) {
    host::request(__dispatcher, from, request, method, body);
}

fn open(request: u64) {
    ask(
        "test/view",
        request,
        "live",
        psio::to_pssz(&(b"q:".to_vec(),)),
    );
}

/// The host's word that the request it numbered `request` was withdrawn.
fn withdraw(from: &str, request: u64) {
    host::request(__dispatcher, from, 0, CANCEL, psio::to_pssz(&request));
}

fn item(envelope: &Envelope) -> Live {
    psio::from_pssz::<Live>(&envelope.body).unwrap()
}

#[test]
fn the_module_says_the_contract_it_was_exported_with() {
    assert_eq!(__CONTRACT, 2);
    assert_eq!(pcp::CONTRACT_STREAMS, 2);
    assert_eq!(
        pcp::CONTRACT,
        1,
        "what a module that names none is of: not changed"
    );
}

#[test]
fn a_live_query_is_answered_now_and_again_after_every_change() {
    start();
    open(5);
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let first = &sent[0];
    assert_eq!(
        (first.in_reply_to, first.to.as_str(), first.method.as_str()),
        (Some(5), "test/view", NEXT)
    );
    assert_eq!(
        item(first),
        Live {
            block: 1,
            pending: false,
            followed: true,
            answer: b"q:one".to_vec()
        }
    );
    // Nothing changed: nothing is said, however long.
    host::advance(10 * pcp::rt::DEFAULT_TIMEOUT_MS);
    host::tick();
    assert!(host::sent().is_empty());
    set(2, "two?");
    host::tick();
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (sent[0].in_reply_to, sent[0].method.as_str()),
        (Some(5), NEXT)
    );
    assert_eq!(
        item(&sent[0]),
        Live {
            block: 2,
            pending: true,
            followed: true,
            answer: b"q:two?".to_vec()
        }
    );
    // Two changes before the task runs are one answer: the newest.
    set(3, "three");
    set(4, "four");
    host::tick();
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(item(&sent[0]).answer, b"q:four");
    assert_eq!(host::tasks(), 1, "the query is still served");
}

/// (This module has no `table_changed` of its own: its queries read what
/// they answer each time. `tests/table_changed.rs` has one that does.)
#[test]
fn the_hosts_word_that_a_kept_table_changed_evaluates_every_live_query_again() {
    start();
    EVALUATED.with(|e| e.set(0));
    open(5);
    open(6);
    assert_eq!(host::sent().len(), 2);
    assert_eq!(EVALUATED.with(|e| e.get()), 2);
    // What the queries read changes with no announcement of the module's.
    STATE.with(|s| *s.borrow_mut() = (2, "two".to_string()));
    host::tick();
    assert!(host::sent().is_empty(), "nobody said so: nothing is read");
    // The host says a table changed under the module.
    host::notification(
        __dispatcher,
        HOST,
        pcp::table::CHANGED,
        psio::to_pssz(&pcp::table::Changed {
            table: "Any".to_string(),
            keys: vec![],
        }),
    );
    let sent = host::sent();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(
        sent.iter()
            .map(|e| (e.in_reply_to, e.method.as_str(), item(e).answer))
            .collect::<Vec<_>>(),
        [
            (Some(5), NEXT, b"q:two".to_vec()),
            (Some(6), NEXT, b"q:two".to_vec())
        ]
    );
    assert_eq!(EVALUATED.with(|e| e.get()), 4);
    // The module's own announcement still does, and each is taken once.
    set(3, "three");
    host::tick();
    assert_eq!(host::sent().len(), 2);
    assert_eq!(EVALUATED.with(|e| e.get()), 6);
}

#[test]
fn an_item_is_sent_only_when_it_differs_from_the_one_sent_last() {
    start();
    EVALUATED.with(|e| e.set(0));
    open(5);
    assert_eq!(item(&host::sent()[0]).answer, b"q:one");
    // A change is announced, and what the query reads is as it was: it is
    // evaluated, and nothing is sent.
    set(1, "one");
    host::tick();
    assert!(host::sent().is_empty());
    assert_eq!(EVALUATED.with(|e| e.get()), 2);
    // A change of it: the next item.
    set(2, "two");
    host::tick();
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(item(&sent[0]).answer, b"q:two");
    // Back to what an EARLIER item said: sent, since it differs from the
    // one sent last.
    set(1, "one");
    host::tick();
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        item(&sent[0]),
        Live {
            block: 1,
            pending: false,
            followed: true,
            answer: b"q:one".to_vec()
        }
    );
    // And as it is again: nothing.
    set(1, "one");
    host::tick();
    assert!(host::sent().is_empty());
    assert_eq!(EVALUATED.with(|e| e.get()), 5);
}

#[test]
fn two_live_queries_are_each_answered_under_their_own_number() {
    start();
    open(5);
    ask("shop", 6, "live", psio::to_pssz(&(b"s:".to_vec(),)));
    host::sent();
    set(2, "two");
    host::tick();
    let mut said: Vec<(Option<u64>, String, Vec<u8>)> = host::sent()
        .iter()
        .map(|e| (e.in_reply_to, e.to.clone(), item(e).answer))
        .collect();
    said.sort();
    assert_eq!(
        said,
        [
            (Some(5), "test/view".to_string(), b"q:two".to_vec()),
            (Some(6), "shop".to_string(), b"s:two".to_vec())
        ]
    );
}

#[test]
fn a_withdrawn_query_is_answered_no_more_and_the_other_goes_on() {
    start();
    open(5);
    open(6);
    assert_eq!(host::sent().len(), 2);
    withdraw(HOST, 5);
    assert!(
        host::sent().is_empty(),
        "a withdrawn request is not answered, and the withdrawal has no reply"
    );
    assert_eq!(host::tasks(), 1);
    set(2, "two");
    host::tick();
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].in_reply_to, Some(6));
    // Withdrawn twice, or what was never asked: nothing.
    withdraw(HOST, 5);
    withdraw(HOST, 99);
    assert!(host::sent().is_empty());
    assert_eq!(host::tasks(), 1);
    assert!(host::logged().is_empty());
}

#[test]
fn only_the_host_withdraws_a_request() {
    start();
    open(5);
    host::sent();
    // Another module that sends the word is a caller of a method this
    // plugin does not have.
    host::request(__dispatcher, "shop", 9, CANCEL, psio::to_pssz(&5u64));
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (
            sent[0].in_reply_to,
            sent[0].to.as_str(),
            sent[0].method.as_str()
        ),
        (Some(9), "shop", ERROR)
    );
    assert!(pcp::Error::new(psio::from_pssz::<String>(&sent[0].body).unwrap()).is_unknown_method());
    set(2, "two");
    host::tick();
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "the query is still served: {sent:?}");
    assert_eq!(sent[0].in_reply_to, Some(5));
}

#[test]
fn what_a_withdrawn_task_held_open_is_let_go_of_too() {
    start();
    ask(
        "test/view",
        5,
        "through",
        psio::to_pssz(&("other".to_string(), b"q".to_vec())),
    );
    let asked = host::sent();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let theirs = &asked[0];
    // `live::open`: the method, the query as its one argument, and on
    // whose behalf.
    assert_eq!(
        (
            theirs.to.as_str(),
            theirs.method.as_str(),
            theirs.on_behalf_of
        ),
        ("other", "live", Some(5))
    );
    assert_eq!(
        psio::from_pssz::<(Vec<u8>,)>(&theirs.body).unwrap(),
        (b"q".to_vec(),)
    );
    let answer = Live {
        block: 9,
        pending: false,
        followed: false,
        answer: b"theirs".to_vec(),
    };
    host::reply(__dispatcher, theirs.request, NEXT, psio::to_pssz(&answer));
    let passed = host::sent();
    assert_eq!(passed.len(), 1, "{passed:?}");
    assert_eq!((passed[0].in_reply_to, item(&passed[0])), (Some(5), answer));
    withdraw(HOST, 5);
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (
            sent[0].to.as_str(),
            sent[0].method.as_str(),
            sent[0].request
        ),
        (HOST, CANCEL, 0)
    );
    assert_eq!(
        psio::from_pssz::<u64>(&sent[0].body).unwrap(),
        theirs.request
    );
    assert_eq!((host::tasks(), host::waits()), (0, 0));
}

#[test]
fn an_item_is_at_most_the_size_a_stream_carries() {
    start();
    SIZE.with(|s| s.set(live::MAX_ITEM_BYTES));
    ask("test/view", 5, "bulk", psio::to_pssz(&()));
    let sent = host::sent();
    assert_eq!(sent.len(), 2, "the item and the end");
    assert_eq!(
        (
            sent[0].method.as_str(),
            sent[0].body.len(),
            sent[1].method.as_str()
        ),
        (NEXT, live::MAX_ITEM_BYTES, OK)
    );
    SIZE.with(|s| s.set(live::MAX_ITEM_BYTES + 1));
    ask("test/view", 6, "bulk", psio::to_pssz(&()));
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "nothing of the item is sent");
    assert_eq!(
        (sent[0].in_reply_to, sent[0].method.as_str()),
        (Some(6), ERROR)
    );
    let why = psio::from_pssz::<String>(&sent[0].body).unwrap();
    assert!(why.contains("more than a stream carries"), "{why}");
    assert_eq!(live::MAX_ITEM_BYTES, 8 * 1024 * 1024);
}

#[test]
fn an_item_is_sent_only_for_a_request_that_is_being_served() {
    start();
    // A notification: nobody asked, nobody is answered.
    host::request(__dispatcher, "test/view", 0, "stray", psio::to_pssz(&()));
    assert!(host::sent().is_empty());
    let logged = host::logged();
    assert!(
        logged
            .iter()
            .any(|line| line.contains("no request is being served")),
        "{logged:?}"
    );
}

fn tell(method: &str, body: Vec<u8>) {
    host::request(__dispatcher, "test/view", 0, method, body);
}

fn looked() -> Vec<String> {
    LOOKED.with(|l| l.borrow().clone())
}

fn answer(block: u32, text: &str) -> Vec<u8> {
    psio::to_pssz(&Live {
        block,
        pending: false,
        followed: true,
        answer: text.as_bytes().to_vec(),
    })
}

#[test]
fn a_watch_hands_on_every_answer_until_it_is_dropped_and_then_withdraws_the_query() {
    start();
    tell("look", psio::to_pssz(&("other".to_string(),)));
    let asked = host::sent();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let query = &asked[0];
    assert_eq!(
        (query.to.as_str(), query.method.as_str()),
        ("other", "live")
    );
    assert_ne!(query.request, 0);
    host::reply(__dispatcher, query.request, NEXT, answer(4, "four"));
    host::reply(__dispatcher, query.request, NEXT, answer(5, "five"));
    assert_eq!(looked(), ["4 four", "5 five"]);
    assert!(host::sent().is_empty());
    tell("unlook", psio::to_pssz(&()));
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (sent[0].to.as_str(), sent[0].method.as_str()),
        (HOST, CANCEL)
    );
    assert_eq!(
        psio::from_pssz::<u64>(&sent[0].body).unwrap(),
        query.request
    );
    assert_eq!((host::tasks(), host::waits()), (0, 0));
    // What still comes is nobody's.
    host::reply(__dispatcher, query.request, NEXT, answer(6, "six"));
    assert_eq!(looked(), ["4 four", "5 five"]);
}

#[test]
fn a_watch_is_told_once_when_the_query_ends_by_itself() {
    start();
    tell("look", psio::to_pssz(&("other".to_string(),)));
    let query = host::sent().remove(0);
    host::reply(__dispatcher, query.request, NEXT, answer(4, "four"));
    host::reply(
        __dispatcher,
        query.request,
        ERROR,
        psio::to_pssz(&"host: other stopped".to_string()),
    );
    assert_eq!(looked(), ["4 four", "ended: host: other stopped"]);
    assert_eq!((host::tasks(), host::waits()), (0, 0));
    // Letting go of what has ended says nothing to anybody.
    tell("unlook", psio::to_pssz(&()));
    assert!(host::sent().is_empty());
    // The plugin's own end, without a reason.
    tell("look", psio::to_pssz(&("other".to_string(),)));
    let query = host::sent().remove(0);
    host::reply(__dispatcher, query.request, OK, Vec::new());
    assert_eq!(looked().last().unwrap(), "ended: the query ended");
}
