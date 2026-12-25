//! The runtime without a host: requests are delivered by hand and what the
//! module sends is read from the outbox (`rt::testing`).

use pcp::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use pcp::rt::testing as host;
use pcp::store::{Buckets, Store, BUILT_BEFORE_BUCKETS};
use pcp::{
    host as broker, interface, table, Batch, Bucket, Connection, Page, Remote, Result, Row, Table,
};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Note {
    pub id: u32,
    pub text: String,
}
table!(Note, transient, u32, |row| row.id);

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub id: u32,
    pub count: u64,
}
table!(Kept, local, u32, |row| row.id);

/// Kept for this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Counter {
    pub id: u32,
    pub count: u64,
}
table!(Counter, local, u32, |row| row.id);

/// Kept for all devices of the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Choice {
    pub name: String,
    pub on: bool,
}
table!(Choice, shared, String, |row| row.name.clone());

/// Two declarations that name ONE table, each in another bucket: what no
/// host serves.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TwiceHere {
    pub id: u32,
}
table!(TwiceHere as "Twice", local, u32, |row| row.id);
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TwiceThere {
    pub id: u32,
}
table!(TwiceThere as "Twice", shared, u32, |row| row.id);

pub mod other {
    use super::*;
    interface! {
        /// Another app's plugin.
        pub trait Api = "other" {
            fn double(n: u32) -> u32;
        }
    }
}

interface! {
    pub trait Api = "test" {
        /// Asks `other` and adds who asked.
        fn relay(n: u32) -> String;
        fn fail(why: String);
        fn note(id: u32, text: String);
        fn notes(page: Page) -> Connection<Note>;
        fn bump(id: u32) -> u64;
        fn watch(query: String) -> u32;
        /// Has the user's key in this app used: the secrets' or the signatures' sizes.
        fn keys(sign: bool) -> Vec<u32>;
    }
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn relay(&self, n: u32) -> Result<String> {
        let before = broker::sender();
        let doubled = other::api::Proxy(Remote::new("other")).double(n).await?;
        // The sender is the task's: another request ran while this one waited.
        assert_eq!(before, broker::sender());
        Ok(format!("{doubled} for {}", broker::sender()))
    }
    async fn fail(&self, why: String) -> Result<()> {
        Err(why.into())
    }
    async fn note(&self, id: u32, text: String) -> Result<()> {
        Table::<Note>::new().put(&Note { id, text }).await
    }
    async fn notes(&self, page: Page) -> Result<Connection<Note>> {
        Table::<Note>::new().range(page).await
    }
    async fn bump(&self, id: u32) -> Result<u64> {
        let table = Table::<Kept>::new();
        loop {
            let old = table.get(&id).await?;
            let new = Kept {
                id,
                count: old.as_ref().map_or(0, |k| k.count) + 1,
            };
            if table.put_if(&new, old.as_ref()).await? {
                return Ok(new.count);
            }
        }
    }
    async fn keys(&self, sign: bool) -> Result<Vec<u32>> {
        let answers = match sign {
            true => {
                broker::app_sign(
                    vec![],
                    vec![broker::SignItem {
                        digest: vec![9; 32],
                        context: b"signed/1".to_vec(),
                    }],
                )
                .await?
            }
            false => {
                broker::app_decap(
                    broker::AppKey::plain("enc"),
                    vec![3; 33],
                    vec![
                        broker::DecapItem {
                            eph: vec![2; 33],
                            context: b"note/1".to_vec()
                        };
                        2
                    ],
                )
                .await?
            }
        };
        Ok(answers.iter().map(|answer| answer.len() as u32).collect())
    }
    async fn watch(&self, query: String) -> Result<u32> {
        let mut updates = broker::subscribe(query);
        let mut blocks = 0;
        while let Some(update) = updates.next().await {
            match update {
                Ok(_) => blocks += 1,
                Err(_) => break,
            }
        }
        Ok(blocks)
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [Note, Kept, Counter, Choice],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

fn start() {
    host::reset();
    host::login(__dispatcher, "alice", "test", "c0ffee");
    assert!(host::sent().is_empty());
}

fn ask(from: &str, request: u64, method: &str, body: Vec<u8>) {
    host::request(__dispatcher, from, request, method, body);
}

fn one(sent: Vec<Envelope>) -> Envelope {
    // (Without the runtime's own word that the module's state changed,
    // which it says to the host when a table was written.)
    let sent: Vec<Envelope> = sent
        .into_iter()
        .filter(|e| !(e.to == HOST && e.method == "card_changed"))
        .collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.into_iter().next().unwrap()
}

#[test]
fn a_module_exported_without_a_contract_is_of_contract_1() {
    assert_eq!(__CONTRACT, 1);
}

#[test]
fn login_says_who_where_and_which_instance() {
    start();
    assert_eq!(broker::user(), "alice");
    assert_eq!(broker::service(), "test");
    assert_eq!(broker::chain(), "c0ffee");
    assert_eq!(pcp::rt::instance(), 1);
}

#[test]
fn two_requests_interleave_and_each_keeps_its_sender() {
    start();
    ask("test/view", 10, "relay", psio::to_pssz(&(1u32,)));
    ask("shop", 11, "relay", psio::to_pssz(&(2u32,)));
    let sent = host::sent();
    assert_eq!(sent.len(), 2);
    assert!(sent
        .iter()
        .all(|e| e.to == "other" && e.method == "double" && e.in_reply_to.is_none()));
    // Each outgoing request says which incoming one it serves.
    assert_eq!(sent[0].on_behalf_of, Some(10));
    assert_eq!(sent[1].on_behalf_of, Some(11));
    assert_eq!(host::tasks(), 2);

    // The second is answered first.
    host::reply(__dispatcher, sent[1].request, OK, psio::to_pssz(&4u32));
    let reply = one(host::sent());
    assert_eq!(
        (reply.in_reply_to, reply.to.as_str(), reply.method.as_str()),
        (Some(11), "shop", OK)
    );
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "4 for shop"
    );

    host::reply(__dispatcher, sent[0].request, OK, psio::to_pssz(&2u32));
    let reply = one(host::sent());
    assert_eq!(reply.in_reply_to, Some(10));
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "2 for test/view"
    );
    assert_eq!((host::tasks(), host::waits()), (0, 0));
}

#[test]
fn a_failure_is_an_error_reply_and_an_unknown_method_too() {
    start();
    ask("test/view", 1, "fail", psio::to_pssz(&("no".to_string(),)));
    let reply = one(host::sent());
    assert_eq!(reply.method, ERROR);
    assert_eq!(psio::from_pssz::<String>(&reply.body).unwrap(), "no");
    ask("test/view", 2, "nothing", vec![]);
    assert_eq!(one(host::sent()).method, ERROR);
    // The callee's failure reaches the caller as an error.
    ask("test/view", 3, "relay", psio::to_pssz(&(1u32,)));
    let call = one(host::sent());
    host::reply(
        __dispatcher,
        call.request,
        ERROR,
        psio::to_pssz(&"other is down".to_string()),
    );
    let reply = one(host::sent());
    assert_eq!(reply.method, ERROR);
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "other is down"
    );
}

#[test]
fn a_request_times_out_and_its_late_reply_is_dropped() {
    start();
    ask("test/view", 1, "relay", psio::to_pssz(&(1u32,)));
    let call = one(host::sent());
    host::advance(pcp::rt::DEFAULT_TIMEOUT_MS - 1);
    host::tick();
    assert!(host::sent().is_empty());
    host::advance(1);
    host::tick();
    let reply = one(host::sent());
    assert_eq!(reply.method, ERROR);
    assert_eq!(psio::from_pssz::<String>(&reply.body).unwrap(), "timed out");
    assert_eq!((host::tasks(), host::waits()), (0, 0));

    // The reply that comes after all: nobody waits, nothing runs.
    host::reply(__dispatcher, call.request, OK, psio::to_pssz(&2u32));
    assert!(host::sent().is_empty());
    assert_eq!(pcp::rt::stale_dropped(), 1);
}

#[test]
fn a_transient_table_is_read_a_page_at_a_time() {
    start();
    for id in [3u32, 1, 2, 5, 4] {
        ask(
            "test/view",
            1,
            "note",
            psio::to_pssz(&(id, format!("n{id}"))),
        );
        assert_eq!(one(host::sent()).method, OK);
    }
    ask("test/view", 2, "notes", psio::to_pssz(&(Page::first(2),)));
    let page: Connection<Note> = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert_eq!(page.nodes().map(|n| n.id).collect::<Vec<_>>(), [1, 2]);
    assert!(page.page_info.has_next_page);
    ask(
        "test/view",
        3,
        "notes",
        psio::to_pssz(&(Page::after(10, page.page_info.end_cursor.clone()),)),
    );
    let rest: Connection<Note> = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert_eq!(rest.nodes().map(|n| n.id).collect::<Vec<_>>(), [3, 4, 5]);
    assert!(!rest.page_info.has_next_page && rest.page_info.has_previous_page);
    // No size: refused.
    ask("test/view", 4, "notes", psio::to_pssz(&(Page::default(),)));
    assert_eq!(one(host::sent()).method, ERROR);
}

#[test]
fn a_kept_table_is_messages_and_a_conditional_write_retries() {
    start();
    ask("test/view", 1, "bump", psio::to_pssz(&(7u32,)));
    let get = one(host::sent());
    assert_eq!((get.to.as_str(), get.method.as_str()), (HOST, "table_get"));
    let args: broker::api::args::table_get = psio::from_pssz(&get.body).unwrap();
    assert_eq!(
        (args.table.as_str(), args.bucket.as_deref()),
        ("Kept", Some("local"))
    );
    let old = Kept { id: 7, count: 4 };
    host::reply(
        __dispatcher,
        get.request,
        OK,
        psio::to_pssz(&Some(psio::to_pssz(&old))),
    );

    let apply = one(host::sent());
    assert_eq!(apply.method, "table_apply");
    let args: broker::api::args::table_apply = psio::from_pssz(&apply.body).unwrap();
    assert_eq!(args.writes.len(), 1);
    assert!(args.writes[0].check);
    assert_eq!(args.writes[0].expect, Some(psio::to_pssz(&old)));
    assert_eq!(
        args.writes[0].value,
        Some(psio::to_pssz(&Kept { id: 7, count: 5 }))
    );
    // Somebody else wrote in between: the plugin reads again.
    host::reply(__dispatcher, apply.request, OK, psio::to_pssz(&false));
    let get = one(host::sent());
    assert_eq!(get.method, "table_get");
    let newer = Kept { id: 7, count: 9 };
    host::reply(
        __dispatcher,
        get.request,
        OK,
        psio::to_pssz(&Some(psio::to_pssz(&newer))),
    );
    let apply = one(host::sent());
    host::reply(__dispatcher, apply.request, OK, psio::to_pssz(&true));
    let reply = one(host::sent());
    assert_eq!(psio::from_pssz::<u64>(&reply.body).unwrap(), 10);
}

#[test]
fn a_batch_is_applied_whole_or_not_at_all() {
    start();
    // Tables are async for both kinds; a transient one answers at once, so
    // a task that touches only those finishes in the delivery that started it.
    pcp::spawn(async {
        let notes = Table::<Note>::new();
        let a = Note {
            id: 1,
            text: "a".into(),
        };
        notes.put(&a).await?;
        // The condition holds: both rows are written.
        let b = Note {
            id: 2,
            text: "b".into(),
        };
        let a2 = Note {
            id: 1,
            text: "a2".into(),
        };
        assert!(Batch::new().put_if(&a2, Some(&a)).put(&b).commit().await?);
        assert_eq!(notes.get(&1).await?, Some(a2.clone()));
        // The condition fails (row 1 is no longer `a`): neither write happens.
        let c = Note {
            id: 3,
            text: "c".into(),
        };
        assert!(
            !Batch::new()
                .put_if(&a, Some(&a))
                .put(&c)
                .erase::<Note>(&2)
                .commit()
                .await?
        );
        assert_eq!(notes.get(&3).await?, None);
        assert_eq!(notes.get(&2).await?, Some(b));
        // Absent is a condition too.
        assert!(notes.put_if(&c, None).await?);
        assert!(!notes.put_if(&c, None).await?);
        notes.erase(&3).await?;
        assert_eq!(notes.len(), 2);
        // Transient rows and kept ones are in different places.
        assert!(Batch::new()
            .put(&c)
            .put(&Kept { id: 1, count: 1 })
            .commit()
            .await
            .is_err());
        pcp::log("done");
        Ok(())
    });
    host::tick();
    assert_eq!(host::logged(), ["done"]);
}

/// The host's side of the three table calls, as a host keeps it: one store
/// of rows, and what it remembers of where each table is
/// ([`Buckets`], which the terminal host holds its calls to as well).
/// Every call is written down.
#[derive(Default)]
struct Keeper {
    store: Store,
    buckets: Buckets,
    /// (method, table, the bucket's word) of every table call, in order; a
    /// group of writes says each table it names a bucket for.
    calls: Vec<(String, String, Option<String>)>,
    /// How many writes each `table_apply` message carried.
    groups: Vec<usize>,
}

impl Keeper {
    /// Answers every table call the module sent, until it sends none.
    fn serve(&mut self) {
        use broker::api::args;
        for _ in 0..200 {
            let sent = host::sent();
            if sent.is_empty() {
                return;
            }
            for e in sent {
                if e.to != HOST || e.request == 0 {
                    continue;
                }
                let answer: Result<Vec<u8>> = match e.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                        self.calls
                            .push((e.method.clone(), a.table.clone(), a.bucket.clone()));
                        self.buckets
                            .read(&a.table, a.bucket.as_deref())
                            .map(|_| psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                        self.calls
                            .push((e.method.clone(), a.table.clone(), a.bucket.clone()));
                        self.buckets
                            .read(&a.table, a.bucket.as_deref())
                            .and_then(|_| self.store.range(&a.table, &a.page))
                            .map(|page| psio::to_pssz(&page))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                        self.groups.push(a.writes.len());
                        for named in a.buckets.iter().flatten() {
                            self.calls.push((
                                e.method.clone(),
                                named.table.clone(),
                                Some(named.bucket.clone()),
                            ));
                        }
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

    fn said(&self) -> Vec<(&str, &str, Option<&str>)> {
        self.calls
            .iter()
            .map(|(method, table, bucket)| (method.as_str(), table.as_str(), bucket.as_deref()))
            .collect()
    }
}

#[test]
fn a_declaration_says_where_its_table_is_kept() {
    assert_eq!(
        <Note as Row>::BUCKET,
        None,
        "transient: the module's memory"
    );
    assert_eq!(<Counter as Row>::BUCKET, Some(Bucket::Local));
    assert_eq!(<Choice as Row>::BUCKET, Some(Bucket::Shared));
    assert_eq!(
        (<TwiceHere as Row>::NAME, <TwiceHere as Row>::BUCKET),
        ("Twice", Some(Bucket::Local))
    );
    assert_eq!(
        (<TwiceThere as Row>::NAME, <TwiceThere as Row>::BUCKET),
        ("Twice", Some(Bucket::Shared))
    );
    assert_eq!(
        (Bucket::Local.word(), Bucket::Shared.word()),
        ("local", "shared")
    );
}

#[test]
fn a_table_of_each_word_is_kept_by_the_host_and_every_call_names_its_bucket() {
    start();
    let mut keeper = Keeper::default();
    pcp::spawn(async {
        // This device's.
        let counters = Table::<Counter>::new();
        let seven = Counter { id: 7, count: 1 };
        counters.put(&seven).await?;
        assert_eq!(counters.get(&7).await?, Some(seven.clone()));
        let more = Counter { id: 7, count: 2 };
        assert!(counters.put_if(&more, Some(&seven)).await?);
        assert!(
            !counters.erase_if(&7, &seven).await?,
            "it is no longer that"
        );
        let page = counters.range(Page::first(5)).await?;
        assert_eq!(page.nodes().cloned().collect::<Vec<_>>(), [more.clone()]);
        counters.erase(&7).await?;
        assert_eq!(counters.get(&7).await?, None);
        // All of the user's devices'.
        let choices = Table::<Choice>::new();
        let dark = Choice {
            name: "dark".into(),
            on: true,
        };
        choices.put(&dark).await?;
        assert_eq!(choices.get(&"dark".to_string()).await?, Some(dark.clone()));
        let page = choices.range(Page::first(5)).await?;
        assert_eq!(page.nodes().cloned().collect::<Vec<_>>(), [dark.clone()]);
        assert!(choices.erase_if(&"dark".to_string(), &dark).await?);
        assert_eq!(choices.get(&"dark".to_string()).await?, None);
        pcp::log("done");
        Ok(())
    });
    host::tick();
    keeper.serve();
    assert_eq!(host::logged(), ["done"]);
    assert_eq!(
        keeper.said(),
        [
            ("table_apply", "Counter", Some("local")),
            ("table_get", "Counter", Some("local")),
            ("table_apply", "Counter", Some("local")),
            ("table_apply", "Counter", Some("local")),
            ("table_range", "Counter", Some("local")),
            ("table_apply", "Counter", Some("local")),
            ("table_get", "Counter", Some("local")),
            ("table_apply", "Choice", Some("shared")),
            ("table_get", "Choice", Some("shared")),
            ("table_range", "Choice", Some("shared")),
            ("table_apply", "Choice", Some("shared")),
            ("table_get", "Choice", Some("shared")),
        ]
    );
    assert_eq!(
        (keeper.buckets.of("Counter"), keeper.buckets.of("Choice")),
        (Some(Bucket::Local), Some(Bucket::Shared))
    );
}

#[test]
fn a_batch_of_both_buckets_is_one_write_on_the_device_all_of_it_or_none() {
    start();
    let mut keeper = Keeper::default();
    pcp::spawn(async {
        let seven = Counter { id: 7, count: 1 };
        let dark = Choice {
            name: "dark".into(),
            on: true,
        };
        assert!(Batch::new().put(&seven).put(&dark).commit().await?);
        // A condition on the shared row fails ("dark" is there): the local
        // row of the same batch is not written either.
        let eight = Counter { id: 8, count: 1 };
        let light = Choice {
            name: "dark".into(),
            on: false,
        };
        assert!(
            !Batch::new()
                .put(&eight)
                .put_if(&light, None)
                .commit()
                .await?
        );
        assert_eq!(Table::<Counter>::new().get(&8).await?, None);
        assert_eq!(
            Table::<Choice>::new().get(&"dark".to_string()).await?,
            Some(dark)
        );
        assert_eq!(Table::<Counter>::new().get(&7).await?, Some(seven));
        pcp::log("done");
        Ok(())
    });
    host::tick();
    keeper.serve();
    assert_eq!(host::logged(), ["done"]);
    assert_eq!(
        keeper.groups,
        [2, 2],
        "each batch is ONE message to the host, with both its writes"
    );
    assert_eq!(
        keeper.said()[..4],
        [
            ("table_apply", "Counter", Some("local")),
            ("table_apply", "Choice", Some("shared")),
            ("table_apply", "Counter", Some("local")),
            ("table_apply", "Choice", Some("shared")),
        ]
    );
}

#[test]
fn a_table_named_in_two_buckets_is_refused_and_is_served_from_one_place() {
    start();
    let mut keeper = Keeper::default();
    pcp::spawn(async {
        let here = Table::<TwiceHere>::new();
        here.put(&TwiceHere { id: 1 }).await?;
        // The same table, declared once more in the other bucket.
        let there = Table::<TwiceThere>::new();
        let refused = there.get(&1).await.unwrap_err();
        assert_eq!(
            refused.to_string(),
            "host: the table Twice is kept in the local bucket and was named as shared: a table has one bucket"
        );
        assert_eq!(refused.kind(), pcp::kind::HOST);
        assert!(there.put(&TwiceThere { id: 2 }).await.is_err());
        assert!(there.range(Page::first(5)).await.is_err());
        assert!(Batch::new()
            .put(&TwiceHere { id: 3 })
            .put(&TwiceThere { id: 4 })
            .commit()
            .await
            .is_err());
        // Nothing of it was written, and the table is where it was.
        let page = here.range(Page::first(5)).await?;
        assert_eq!(page.nodes().map(|row| row.id).collect::<Vec<_>>(), [1]);
        pcp::log("done");
        Ok(())
    });
    host::tick();
    keeper.serve();
    assert_eq!(host::logged(), ["done"]);
    assert_eq!(keeper.buckets.of("Twice"), Some(Bucket::Local));
    assert_eq!(keeper.store.len("Twice"), 1);
}

/// What the code BEFORE tables said local or shared sent and kept, written
/// down by running that code: the bodies of its table calls (two tables,
/// `Counter` by a number and `Choice` by a name, both then `persistent`),
/// and the packed store a host of it holds after them (the terminal host's
/// file is that).
const BEFORE: &str = include_str!("data/tables-before-buckets.txt");

fn before(what: &str) -> Vec<Vec<u8>> {
    BEFORE
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(name, _)| *name == what)
        .map(|(_, hex)| {
            (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        })
        .collect()
}

#[test]
fn rows_kept_before_tables_said_their_bucket_are_read_for_a_table_of_each_word() {
    start();
    let mut keeper = Keeper {
        store: psio::from_pssz::<Store>(&before("store")[0]).expect("the store as it was kept"),
        ..Keeper::default()
    };
    pcp::spawn(async {
        // Now declared `local`.
        let counters = Table::<Counter>::new();
        assert_eq!(counters.get(&7).await?, Some(Counter { id: 7, count: 4 }));
        let page = counters.range(Page::first(5)).await?;
        assert_eq!(
            page.nodes()
                .map(|row| (row.id, row.count))
                .collect::<Vec<_>>(),
            [(7, 4), (300, 9)]
        );
        // Now declared `shared`.
        let choices = Table::<Choice>::new();
        let page = choices.range(Page::first(5)).await?;
        assert_eq!(
            page.nodes()
                .map(|row| (row.name.as_str(), row.on))
                .collect::<Vec<_>>(),
            [("dark", true), ("sound", false)]
        );
        // And written on, where they are.
        counters.put(&Counter { id: 7, count: 5 }).await?;
        choices
            .put(&Choice {
                name: "sound".into(),
                on: true,
            })
            .await?;
        pcp::log("done");
        Ok(())
    });
    host::tick();
    keeper.serve();
    assert_eq!(host::logged(), ["done"]);
    // The same two tables under the same names, and nothing beside them.
    assert_eq!(
        keeper.store.tables.keys().collect::<Vec<_>>(),
        ["Choice", "Counter"]
    );
    assert_eq!(
        (keeper.store.len("Counter"), keeper.store.len("Choice")),
        (2, 2)
    );
    assert_eq!(
        keeper.store.get("Counter", &psio::to_key(&7u32)),
        Some(psio::to_pssz(&Counter { id: 7, count: 5 }))
    );
}

#[test]
fn a_module_built_before_tables_said_their_bucket_is_refused_in_words_that_say_what_to_do() {
    use broker::api::args;
    // Its calls as it sends them: a host of now reads them, and they name
    // no bucket.
    let mut buckets = Buckets::default();
    let get: args::table_get =
        psio::from_pssz(&before("table_get")[0]).expect("an older call is read");
    assert_eq!((get.table.as_str(), get.bucket.clone()), ("Counter", None));
    assert_eq!(
        buckets
            .read(&get.table, get.bucket.as_deref())
            .unwrap_err()
            .to_string(),
        "the table Counter was named with no bucket: this plugin was built before tables said local or shared: build it again"
    );
    let range: args::table_range =
        psio::from_pssz(&before("table_range")[0]).expect("an older call is read");
    assert_eq!(
        (range.table.as_str(), range.bucket.clone()),
        ("Choice", None)
    );
    assert!(buckets
        .read(&range.table, range.bucket.as_deref())
        .unwrap_err()
        .to_string()
        .ends_with(BUILT_BEFORE_BUCKETS));
    let applies = before("table_apply");
    assert_eq!(applies.len(), 4);
    for body in applies {
        let apply: args::table_apply = psio::from_pssz(&body).expect("an older call is read");
        assert_eq!((apply.writes.len(), apply.buckets.clone()), (1, None));
        assert!(buckets
            .write(&apply.writes, apply.buckets.as_deref())
            .unwrap_err()
            .to_string()
            .ends_with(BUILT_BEFORE_BUCKETS));
    }
    assert_eq!(
        buckets,
        Buckets::default(),
        "a refused call is not remembered"
    );
}

#[test]
fn a_request_the_broker_holds_for_the_users_decision_is_not_timed_here() {
    start();
    ask("test/view", 1, "relay", psio::to_pssz(&(1u32,)));
    let call = one(host::sent());
    // The broker: the user is deciding, in another app's view.
    host::reply(__dispatcher, call.request, pcp::envelope::HELD, vec![]);
    assert!(
        host::sent().is_empty(),
        "it is not an answer: nobody is woken"
    );
    host::advance(20 * pcp::rt::DEFAULT_TIMEOUT_MS);
    host::tick();
    assert!(
        host::sent().is_empty(),
        "and the wait does not end by this module's clock"
    );
    host::reply(__dispatcher, call.request, OK, psio::to_pssz(&2u32));
    let reply = one(host::sent());
    assert_eq!(reply.method, OK);
}

#[test]
fn a_subscription_is_a_stream_that_ends_with_a_reason() {
    start();
    ask("test/view", 1, "watch", psio::to_pssz(&("q".to_string(),)));
    let sub = one(host::sent());
    assert_eq!(sub.method, "subscribe");
    let update = |block: u32| {
        psio::to_pssz(&broker::Update {
            block,
            answer: None,
            events: vec![],
        })
    };
    host::reply(__dispatcher, sub.request, NEXT, update(5));
    // Long after the time a single reply may take: a stream has no limit
    // after its first item.
    host::advance(10 * pcp::rt::DEFAULT_TIMEOUT_MS);
    host::reply(__dispatcher, sub.request, NEXT, update(6));
    host::reply(__dispatcher, sub.request, NEXT, update(7));
    assert!(host::sent().is_empty());
    host::reply(
        __dispatcher,
        sub.request,
        ERROR,
        psio::to_pssz(&"the connection dropped".to_string()),
    );
    let reply = one(host::sent());
    assert_eq!(psio::from_pssz::<u32>(&reply.body).unwrap(), 3);
    // After its end, what still comes for it is dropped.
    host::reply(__dispatcher, sub.request, NEXT, update(8));
    assert_eq!(pcp::rt::stale_dropped(), 1);
}

#[test]
fn the_schema_lists_methods_and_tables_and_drives_json() {
    use psio::json::Json;
    use psio::pssz::schema_ir::Schema;
    let schema: Schema = psio::from_pssz(&__schema()).unwrap();
    let interface = &schema.interfaces[0];
    assert_eq!(interface.name, "test");
    let names: Vec<&str> = interface.funcs.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["relay", "fail", "note", "notes", "bump", "watch", "keys"]
    );
    assert!(schema.get("table.Note").is_some());
    // A generic tool packs arguments from JSON by the schema alone.
    let args = schema.get("test.note").unwrap();
    let packed =
        psio::pssz_dynamic::json::json_to_pssz::<Json>(&schema, args, br#"{"id":3,"text":"hi"}"#)
            .unwrap();
    assert_eq!(packed, psio::to_pssz(&(3u32, "hi".to_string())));
    let page = schema.get("test.notes").unwrap();
    let packed =
        psio::pssz_dynamic::json::json_to_pssz::<Json>(&schema, page, br#"{"page":{"first":2}}"#)
            .unwrap();
    assert_eq!(packed, psio::to_pssz(&(Page::first(2),)));
}

/// The frame as it was before hit regions were added.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct FrameBefore {
    cols: u16,
    rows: u16,
    runs: Vec<pcp::term::Run>,
    cursor: Option<(u16, u16)>,
}

#[test]
fn a_member_added_to_a_frame_is_a_trailing_optional_old_and_new_read_each_other() {
    use pcp::term::{Frame, Hit, Run};
    let run = Run {
        x: 1,
        y: 2,
        text: "Balances".into(),
        fg: 0,
        bg: 0,
        style: 0,
    };
    // A frame of a view built before: a client of now reads it, with no regions.
    let before = FrameBefore {
        cols: 80,
        rows: 24,
        runs: vec![run.clone()],
        cursor: Some((3, 4)),
    };
    let read: Frame = psio::from_pssz(&psio::to_pssz(&before)).expect("an older frame is read");
    assert_eq!(
        (
            read.cols,
            read.rows,
            read.runs.len(),
            read.cursor,
            read.hits
        ),
        (80, 24, 1, Some((3, 4)), None)
    );
    // A frame of a view built now, with regions: a client built before reads all it knows of it.
    let now = Frame {
        cols: 80,
        rows: 24,
        runs: vec![run.clone()],
        cursor: None,
        hits: Some(vec![Hit {
            x: 0,
            y: 0,
            cols: 12,
            rows: 1,
            key: "1".into(),
        }]),
    };
    let read: FrameBefore =
        psio::from_pssz(&psio::to_pssz(&now)).expect("a newer frame is read by an older client");
    assert_eq!(
        read,
        FrameBefore {
            cols: 80,
            rows: 24,
            runs: vec![run],
            cursor: None
        }
    );
    // And one with no regions is the same bytes as before the member existed.
    let plain = Frame { hits: None, ..now };
    assert_eq!(
        psio::to_pssz(&plain),
        psio::to_pssz(&FrameBefore {
            cols: 80,
            rows: 24,
            runs: plain.runs.clone(),
            cursor: None
        })
    );
}

/// The user's key in the plugin's app (`host::app_decap`, `host::app_sign`):
/// what the module sends, to whom, and what it makes of the answers. (Who
/// the app is, the bounds, and that it is handed out once are the
/// broker's: `psibase_broker`, "the user's key in an app".)
#[test]
fn a_keys_use_is_asked_of_the_host_and_of_nobody_else_and_names_no_app_and_no_account() {
    use pcp::host::api::args;
    start();
    ask("test/view", 1, "keys", psio::to_pssz(&(false,)));
    let call = one(host::sent());
    assert_eq!(
        (call.to.as_str(), call.method.as_str()),
        (HOST, "app_decap")
    );
    // The whole of what is sent: which of the app's keys, the expected key and the items. No member is an app or an account.
    let sent: args::app_decap = psio::from_pssz(&call.body).unwrap();
    assert_eq!((sent.expected.len(), sent.items.len()), (33, 2));
    assert_eq!(sent.key, pcp::host::AppKey::plain("enc"));
    assert_eq!(
        psio::to_pssz(&(sent.key.clone(), sent.expected.clone(), sent.items.clone())),
        call.body,
        "and nothing beside them"
    );
    assert_eq!(
        (sent.items[0].eph.len(), sent.items[0].context.as_slice()),
        (33, &b"note/1"[..])
    );
    // The host's answer is one secret an item.
    host::reply(
        __dispatcher,
        call.request,
        OK,
        psio::to_pssz(&vec![vec![7u8; 32], vec![8u8; 32]]),
    );
    let reply = one(host::sent());
    assert_eq!(
        (
            reply.method.as_str(),
            psio::from_pssz::<Vec<u32>>(&reply.body).unwrap()
        ),
        (OK, vec![32, 32])
    );

    ask("test/view", 2, "keys", psio::to_pssz(&(true,)));
    let call = one(host::sent());
    assert_eq!((call.to.as_str(), call.method.as_str()), (HOST, "app_sign"));
    let sent: args::app_sign = psio::from_pssz(&call.body).unwrap();
    assert_eq!(
        (
            sent.expected.len(),
            sent.items[0].digest.len(),
            sent.items[0].context.as_slice()
        ),
        (0, 32, &b"signed/1"[..])
    );
    host::reply(
        __dispatcher,
        call.request,
        OK,
        psio::to_pssz(&vec![vec![1u8; 64]]),
    );
    assert_eq!(
        psio::from_pssz::<Vec<u32>>(&one(host::sent()).body).unwrap(),
        vec![64]
    );
}

#[test]
fn a_keys_use_that_a_host_refuses_is_a_failure_of_a_kind_and_a_host_without_a_vault_is_recognised()
{
    start();
    for (request, said, kind, unknown) in [
        (1u64, "vault-locked: your vault is locked on this device: open it with your passkey", pcp::kind::VAULT_LOCKED, false),
        (2, "vault-apart: this browser keeps your vault apart from this page", pcp::kind::VAULT_APART, false),
        (3, "other-passkey: this device's passkey is not the one your account's key roots were made with", pcp::kind::OTHER_PASSKEY, false),
        (4, "host: app_decap: at most 256 items at a time", pcp::kind::HOST, false),
        (5, "no such method: app_decap", pcp::kind::PLUGIN, true),
    ] {
        ask("test/view", request, "keys", psio::to_pssz(&(false,)));
        let call = one(host::sent());
        host::reply(__dispatcher, call.request, ERROR, psio::to_pssz(&said.to_string()));
        let reply = one(host::sent());
        assert_eq!(reply.method, ERROR);
        let error = pcp::Error::new(psio::from_pssz::<String>(&reply.body).unwrap());
        assert_eq!((error.kind(), error.is_unknown_method()), (kind, unknown), "{said}");
    }
    for kind in [
        pcp::kind::VAULT_LOCKED,
        pcp::kind::VAULT_APART,
        pcp::kind::OTHER_PASSKEY,
    ] {
        assert!(pcp::kind::ALL.contains(&kind));
    }
}

#[test]
fn the_bounds_of_a_keys_use_are_one_function_every_host_holds_a_request_to() {
    use pcp::host::{app_request_fault, MAX_APP_CONTEXT, MAX_APP_ITEMS};
    let (eph, digest, context) = (vec![2u8; 33], vec![9u8; 32], b"note/1".to_vec());
    let fault = |sign: bool, expected: &[u8], items: &[(Vec<u8>, Vec<u8>)]| {
        app_request_fault(sign, expected, items.iter().map(|(v, c)| (&v[..], &c[..])))
    };
    let item = (eph.clone(), context.clone());
    assert_eq!(fault(false, &[], &[item.clone()]), None);
    assert_eq!(
        fault(
            false,
            &[3; 33],
            &vec![(eph.clone(), vec![7; MAX_APP_CONTEXT]); MAX_APP_ITEMS]
        ),
        None,
        "the bounds themselves are taken"
    );
    assert_eq!(fault(true, &[], &[(digest.clone(), context.clone())]), None);
    assert!(fault(false, &[], &[]).unwrap().contains("no items"));
    assert!(fault(false, &[], &vec![item.clone(); MAX_APP_ITEMS + 1])
        .unwrap()
        .contains("at most 256"));
    assert!(
        fault(false, &[], &[(eph.clone(), vec![])])
            .unwrap()
            .contains("1 to 256 bytes"),
        "an empty context"
    );
    assert!(
        fault(false, &[], &[(eph.clone(), vec![7; MAX_APP_CONTEXT + 1])])
            .unwrap()
            .contains("1 to 256 bytes"),
        "an oversized one"
    );
    // One bad item among good ones is the whole request's fault.
    assert!(fault(
        false,
        &[],
        &[item.clone(), (vec![2; 32], context.clone()), item.clone()]
    )
    .unwrap()
    .contains("33 bytes"));
    // A digest is not taken for a one-time key, nor the other way.
    assert!(fault(false, &[], &[(digest.clone(), context.clone())]).is_some());
    assert!(fault(true, &[], &[item.clone()])
        .unwrap()
        .contains("32 bytes"));
    assert!(fault(false, &[3; 32], &[item])
        .unwrap()
        .contains("expected key"));
}
