//! The runtime without a host: requests are delivered by hand and what the
//! module sends is read from the outbox (`rt::testing`).

use pcp::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use pcp::rt::testing as host;
use pcp::{host as broker, interface, table, Batch, Connection, Page, Remote, Result, Table};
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
table!(Kept, persistent, u32, |row| row.id);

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
    tables: [Note, Kept],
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
fn a_persistent_table_is_messages_and_a_conditional_write_retries() {
    start();
    ask("test/view", 1, "bump", psio::to_pssz(&(7u32,)));
    let get = one(host::sent());
    assert_eq!((get.to.as_str(), get.method.as_str()), (HOST, "table_get"));
    let args: broker::api::args::table_get = psio::from_pssz(&get.body).unwrap();
    assert_eq!(args.table, "Kept");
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
        // Transient and persistent rows are kept in different places.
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
    assert_eq!(names, ["relay", "fail", "note", "notes", "bump", "watch"]);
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
