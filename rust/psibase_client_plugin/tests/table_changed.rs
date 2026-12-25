//! A kept table that changes UNDER a module (another instance of the same
//! plugin wrote it): the host's word `table_changed`, and what the runtime
//! does with it. No host: the store the rows are in is the test's, changed
//! by hand as another instance's write changes it, and the host's word is
//! delivered by hand.

use pcp::envelope::{ERROR, HOST, NEXT, OK};
use pcp::live::{self, Live};
use pcp::rt::testing as host;
use pcp::store::{Buckets, Changed, Store, Write, TABLE_CHANGED};
use pcp::{interface, table, Page, Result, Signal, Table};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// Kept for all devices of the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Choice {
    pub name: String,
    pub on: bool,
}
table!(Choice, shared, String, |row| row.name.clone());

/// Kept for this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Counter {
    pub id: u32,
    pub count: u64,
}
table!(Counter, local, u32, |row| row.id);

thread_local! {
    /// The module's own announcement. (It announces nothing in these tests:
    /// what answers a query again here is the host's word.)
    static CHANGED: Signal = Signal::new();
    /// The names the module holds IN MEMORY: read once, then kept by its
    /// `table_changed`.
    static HELD: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    /// Every word of the host's the module's `table_changed` was given.
    static TAKEN: RefCell<Vec<Changed>> = const { RefCell::new(Vec::new()) };
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
}

interface! {
    pub trait Api = "test" {
        /// `read`: the choices that are on, read from the table each time.
        /// `held`: the same, from what the module holds in memory.
        /// `count`: the counters (the table kept for this device).
        fn live(query: Vec<u8>) -> Live;
        /// Writes a choice. (The module does not announce its own writes.)
        fn choose(name: String, on: bool);
    }
}

/// The choices that are on, as the host has them now.
async fn names() -> Result<Vec<String>> {
    let page = Table::<Choice>::new().range(Page::first(100)).await?;
    Ok(page
        .nodes()
        .filter(|row| row.on)
        .map(|row| row.name.clone())
        .collect())
}

/// Reads the choices into the module's memory.
async fn load() -> Result<()> {
    let names = names().await?;
    HELD.with(|held| *held.borrow_mut() = Some(names));
    Ok(())
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        let changed = CHANGED.with(|c| c.clone());
        live::serve(&changed, || async {
            EVALUATED.with(|e| e.set(e.get() + 1));
            let names = match query.as_slice() {
                b"held" => {
                    if HELD.with(|held| held.borrow().is_none()) {
                        load().await?;
                    }
                    HELD.with(|held| held.borrow().clone().unwrap_or_default())
                }
                b"count" => {
                    let page = Table::<Counter>::new().range(Page::first(100)).await?;
                    page.nodes()
                        .map(|row| format!("{}={}", row.id, row.count))
                        .collect()
                }
                _ => names().await?,
            };
            Ok(Live {
                block: 0,
                pending: false,
                followed: false,
                answer: psio::to_pssz(&names),
            })
        })
        .await
    }
    async fn choose(&self, name: String, on: bool) -> Result<()> {
        Table::<Choice>::new().put(&Choice { name, on }).await
    }
}

pcp::export! {
    contract: 2,
    interfaces: [api::Tag],
    tables: [Choice, Counter],
    table_changed: |change| async move {
        TAKEN.with(|taken| taken.borrow_mut().push(change.clone()));
        // What the module holds of the table that changed is read again.
        if change.table == "Choice" && HELD.with(|held| held.borrow().is_some()) {
            load().await?;
        }
        Ok(())
    },
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

/// The host's side: the store the rows are in, what was answered to each
/// request of a view, and how often the tables were read.
#[derive(Default)]
struct Keeper {
    store: Store,
    buckets: Buckets,
    /// The answers of each live query, by the view's request.
    answers: BTreeMap<u64, Vec<Vec<String>>>,
    /// How a request that was not a live query ended: (method, body).
    ended: BTreeMap<u64, (String, Vec<u8>)>,
    /// How many whole reads of a table the module asked for.
    ranges: usize,
}

fn choice(name: &str, on: bool) -> Write {
    let row = Choice {
        name: name.to_string(),
        on,
    };
    Write {
        table: "Choice".to_string(),
        key: psio::to_key(&row.name),
        value: Some(psio::to_pssz(&row)),
        ..Write::default()
    }
}

impl Keeper {
    /// A module as new, signed in, whose host keeps `dark` (on) for it.
    fn start() -> Keeper {
        host::reset();
        HELD.with(|held| *held.borrow_mut() = None);
        TAKEN.with(|taken| taken.borrow_mut().clear());
        EVALUATED.with(|e| e.set(0));
        host::login(__dispatcher, "alice", "test", "c0ffee");
        let mut keeper = Keeper::default();
        assert!(keeper.store.apply(&[choice("dark", true)]));
        keeper
    }

    /// Answers what the module asks of the host, and takes what it answers
    /// its views, until it sends nothing more.
    fn serve(&mut self) {
        use pcp::host::api::args;
        for _ in 0..200 {
            let sent = host::sent();
            if sent.is_empty() {
                return;
            }
            for e in sent {
                if let Some(request) = e.in_reply_to {
                    if e.method == NEXT {
                        let item: Live = psio::from_pssz(&e.body).unwrap();
                        self.answers
                            .entry(request)
                            .or_default()
                            .push(psio::from_pssz(&item.answer).unwrap());
                    } else {
                        self.ended
                            .insert(request, (e.method.clone(), e.body.clone()));
                    }
                    continue;
                }
                if e.to != HOST || e.request == 0 {
                    continue;
                }
                let answer: Result<Vec<u8>> = match e.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                        self.buckets
                            .read(&a.table, a.bucket.as_deref())
                            .map(|_| psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                        self.ranges += 1;
                        self.buckets
                            .read(&a.table, a.bucket.as_deref())
                            .and_then(|_| self.store.range(&a.table, &a.page))
                            .map(|page| psio::to_pssz(&page))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                        self.buckets
                            .write(&a.writes, a.buckets.as_deref())
                            .map(|_| psio::to_pssz(&self.store.apply(&a.writes)))
                    }
                    other => panic!("the module asked the host for {other}"),
                };
                match answer {
                    Ok(body) => host::reply(__dispatcher, e.request, OK, body),
                    Err(refusal) => host::reply(
                        __dispatcher,
                        e.request,
                        ERROR,
                        psio::to_pssz(&pcp::failure(pcp::kind::HOST, refusal)),
                    ),
                }
            }
        }
        panic!("the module never stopped asking");
    }

    /// A view opens a live query, as request `request`.
    fn live(&mut self, request: u64, query: &[u8]) {
        host::request(
            __dispatcher,
            "test/view",
            request,
            "live",
            psio::to_pssz(&(query.to_vec(),)),
        );
        self.serve();
    }

    /// ANOTHER instance of the plugin writes a choice: the store both are
    /// served from has it, and this instance is told nothing yet.
    fn other_wrote(&mut self, name: &str, on: bool) -> Vec<u8> {
        let write = choice(name, on);
        assert!(self.store.apply(std::slice::from_ref(&write)));
        write.key
    }

    /// The host's word to this instance that rows of `table` changed.
    fn tell(&mut self, table: &str, keys: Vec<Vec<u8>>) {
        host::notification(
            __dispatcher,
            HOST,
            TABLE_CHANGED,
            psio::to_pssz(&Changed {
                table: table.to_string(),
                keys,
            }),
        );
        self.serve();
    }

    fn answers(&self, request: u64) -> Vec<Vec<String>> {
        self.answers.get(&request).cloned().unwrap_or_default()
    }
}

fn taken() -> Vec<Changed> {
    TAKEN.with(|taken| taken.borrow().clone())
}

fn evaluated() -> u32 {
    EVALUATED.with(|e| e.get())
}

fn list(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn the_hosts_word_that_a_table_changed_answers_a_live_query_again_with_the_new_rows() {
    let mut keeper = Keeper::start();
    keeper.live(5, b"read");
    assert_eq!(keeper.answers(5), [list(&["dark"])]);
    // Another instance writes "sound"; this one's host says which table
    // and which key, and no row.
    let key = keeper.other_wrote("sound", true);
    assert_eq!(
        keeper.answers(5),
        [list(&["dark"])],
        "nothing is answered before the host says so: the module does not look by itself"
    );
    keeper.tell("Choice", vec![key.clone()]);
    assert_eq!(
        keeper.answers(5),
        [list(&["dark"]), list(&["dark", "sound"])]
    );
    // The module's own `table_changed` was given the host's word as it is.
    assert_eq!(
        taken(),
        [Changed {
            table: "Choice".to_string(),
            keys: vec![key]
        }]
    );
    // A removal is a change too; and "any row" (no key) is said as it is.
    let dark = psio::to_key(&"dark".to_string());
    assert!(keeper.store.apply(&[Write {
        table: "Choice".to_string(),
        key: dark,
        ..Write::default()
    }]));
    keeper.tell("Choice", vec![]);
    assert_eq!(keeper.answers(5).last(), Some(&list(&["sound"])));
    assert_eq!(taken().last().map(|change| change.keys.len()), Some(0));
    // A word that changed nothing this query selects is not answered again.
    let before = keeper.answers(5).len();
    keeper.tell("Counter", vec![]);
    assert_eq!(keeper.answers(5).len(), before);
}

#[test]
fn a_table_of_either_bucket_is_answered_again_and_each_query_of_the_module_is() {
    let mut keeper = Keeper::start();
    keeper.live(5, b"read");
    keeper.live(6, b"count");
    assert_eq!(keeper.answers(6), [Vec::<String>::new()]);
    // The table kept for this device changes under the module (another tab
    // is the same device).
    let seven = Counter { id: 7, count: 3 };
    let key = psio::to_key(&7u32);
    assert!(keeper.store.apply(&[Write {
        table: "Counter".to_string(),
        key: key.clone(),
        value: Some(psio::to_pssz(&seven)),
        ..Write::default()
    }]));
    keeper.tell("Counter", vec![key]);
    assert_eq!(keeper.answers(6), [vec![], list(&["7=3"])]);
    // The table kept for all devices.
    let key = keeper.other_wrote("sound", true);
    keeper.tell("Choice", vec![key]);
    assert_eq!(
        keeper.answers(5),
        [list(&["dark"]), list(&["dark", "sound"])]
    );
    assert_eq!(
        keeper.answers(6).len(),
        2,
        "what did not change is not said again"
    );
}

#[test]
fn a_module_that_answers_from_memory_takes_the_change_in_before_it_answers_again() {
    let mut keeper = Keeper::start();
    keeper.live(5, b"held");
    assert_eq!(keeper.answers(5), [list(&["dark"])]);
    assert_eq!(keeper.ranges, 1, "read once");
    let key = keeper.other_wrote("sound", true);
    keeper.tell("Choice", vec![key]);
    // Its `table_changed` read the table again (one read), and only then
    // was the query answered again, from memory.
    assert_eq!(
        keeper.answers(5),
        [list(&["dark"]), list(&["dark", "sound"])]
    );
    assert_eq!(keeper.ranges, 2);
}

#[test]
fn a_modules_own_write_is_not_told_to_it_as_a_change_under_it() {
    let mut keeper = Keeper::start();
    keeper.live(5, b"read");
    let before = evaluated();
    host::request(
        __dispatcher,
        "test/view",
        6,
        "choose",
        psio::to_pssz(&("sound".to_string(), true)),
    );
    keeper.serve();
    assert_eq!(
        keeper.ended.get(&6).map(|(method, _)| method.as_str()),
        Some(OK)
    );
    assert_eq!(keeper.store.len("Choice"), 2, "the write is kept");
    // The runtime made no `table_changed` of it and evaluated nothing
    // again: what a module does about its own writes is its own
    // announcement (this module makes none).
    assert!(taken().is_empty());
    assert_eq!(evaluated(), before);
    assert_eq!(keeper.answers(5), [list(&["dark"])]);
}

#[test]
fn a_table_changed_that_is_not_the_hosts_word_is_an_ordinary_call_and_changes_nothing() {
    let mut keeper = Keeper::start();
    keeper.live(5, b"read");
    keeper.live(6, b"held");
    let before = evaluated();
    keeper.other_wrote("sound", true);
    let word = psio::to_pssz(&Changed {
        table: "Choice".to_string(),
        keys: vec![],
    });
    // Another app's plugin, a view of this app, a view of another app: as
    // a notification and as a request.
    for (n, from) in ["other", "test/view", "other/view"].into_iter().enumerate() {
        host::notification(__dispatcher, from, TABLE_CHANGED, word.clone());
        host::request(
            __dispatcher,
            from,
            40 + n as u64,
            TABLE_CHANGED,
            word.clone(),
        );
        keeper.serve();
        let (method, body) = keeper.ended.get(&(40 + n as u64)).expect("it is answered");
        assert_eq!(
            (method.as_str(), psio::from_pssz::<String>(body).unwrap()),
            (ERROR, "no such method: table_changed".to_string()),
            "{from}"
        );
    }
    assert!(taken().is_empty());
    assert_eq!(evaluated(), before);
    assert_eq!(keeper.answers(5), [list(&["dark"])]);
    assert_eq!(keeper.answers(6), [list(&["dark"])]);
    // The host's name on a body that is no such word: nothing is taken and
    // nothing breaks.
    host::notification(__dispatcher, HOST, TABLE_CHANGED, vec![0xff, 0xff, 0xff]);
    keeper.serve();
    assert!(taken().is_empty());
    assert_eq!(evaluated(), before);
    // The host's word proper is taken after all of that.
    keeper.tell("Choice", vec![]);
    assert_eq!(
        keeper.answers(5),
        [list(&["dark"]), list(&["dark", "sound"])]
    );
    assert_eq!(
        keeper.answers(6),
        [list(&["dark"]), list(&["dark", "sound"])]
    );
}
