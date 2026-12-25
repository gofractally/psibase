//! TWO HOSTS OF ONE USER ON ONE DEVICE, each running the plugin, over the
//! same kept rows (a browser that gives every frame of an app its own host).
//! The plugin answers the user's decisions from what it read once; a
//! decision written through the other host reaches it by the host's word
//! that the table changed, and by nothing else.
//!
//! Each host is a thread (the runtime, and what the plugin holds, are a
//! thread's own). The rows are one `Store` both keep the tables in. The
//! word itself is said here by the test, as the device's host says it when
//! another host's write was kept.

mod common;

use common::{Host, Prepared, VIEW};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::sync::{mpsc, Arc, Mutex};

const DECISIONS: &str = "{ permissions { app what since } declined { app what since } requests { id app origin what account why askedAt } }";

/// What the other host's open query said: at first, after the host's word
/// about a table the decisions are not read from, and after its word about
/// the table that was written; and how often each table was read whole
/// for the two words.
struct Seen {
    first: Value,
    after_another_table: Option<Value>,
    read_for_another_table: usize,
    after_the_table: Option<Value>,
    read_for_the_table: usize,
}

#[test]
fn a_permission_given_through_one_host_shows_in_the_open_query_of_the_other_when_the_host_says_the_table_changed(
) {
    let device = Arc::new(Mutex::new(Store::default()));
    let (opened, is_open) = mpsc::channel::<()>();
    let (written, was_written) = mpsc::channel::<()>();

    let other = {
        let device = device.clone();
        std::thread::spawn(move || {
            let mut host = Host::start_on("alice", device);
            let decisions = Prepared::new(DECISIONS);
            let own = host.open("profiles", VIEW, decisions.request("{}"));
            let first = decisions.read(&host.item(own).answer);
            opened.send(()).unwrap();
            // The other host kept its write.
            was_written.recv().unwrap();
            host.ranges.clear();

            // A table the decisions are not read from: nothing is read
            // again, and the query has nothing new to say.
            host.table_changed("Raised", vec![]);
            let after_another_table = host
                .items(own)
                .pop()
                .map(|item| decisions.read(&item.answer));
            let read_for_another_table = host.ranges.len();

            host.table_changed("Permission", vec![]);
            let after_the_table = host
                .items(own)
                .pop()
                .map(|item| decisions.read(&item.answer));
            let read_for_the_table = host.ranged("Permission");
            Seen {
                first,
                after_another_table,
                read_for_another_table,
                after_the_table,
                read_for_the_table,
            }
        })
    };

    // This host: the user gives an app a permission in their own view.
    let mut host = Host::start_on("alice", device.clone());
    is_open.recv().unwrap();
    broker::set_now(1_700_000_000_000);
    host.view("grant", psio::to_pssz(&("wallet".to_string(),)))
        .unwrap();
    assert!(
        device.lock().unwrap().tables.contains_key("Permission"),
        "the permission is a row of the device"
    );
    written.send(()).unwrap();

    let seen = other.join().unwrap();
    assert_eq!(
        seen.first,
        json!({"data": {"permissions": [], "declined": [], "requests": []}})
    );
    // Nothing was read, and nothing said, for a table the decisions are not
    // read from.
    assert_eq!(
        (seen.after_another_table, seen.read_for_another_table),
        (None, 0)
    );
    // The open query is answered again, with the permission.
    assert_eq!(
        seen.after_the_table
            .map(|after| after["data"]["permissions"].clone()),
        Some(json!([{"app": "wallet", "what": "profiles", "since": 1700000000}]))
    );
    // The table was read whole once for the word, and no more.
    assert_eq!(seen.read_for_the_table, 1);
}

/// A READ OF THE ROWS THAT IS UNDER WAY WHEN THE HOST'S WORD COMES may be of
/// the rows as they were before the other host's write: it is not kept as
/// what the plugin holds. Here the plugin's first read is asked of the host
/// before the write and answered after the word, with the rows of before.
#[test]
fn a_read_that_was_under_way_when_the_host_said_the_table_changed_is_not_kept_as_what_the_rows_are()
{
    let device = Arc::new(Mutex::new(Store::default()));
    let (opened, is_open) = mpsc::channel::<()>();
    let (written, was_written) = mpsc::channel::<()>();

    let other = {
        let device = device.clone();
        std::thread::spawn(move || {
            let mut host = Host::start_on("alice", device);
            let decisions = Prepared::new(DECISIONS);
            // The query is opened and the plugin asks the host for its
            // rows; the host does not answer yet.
            host.hold_ranges = true;
            let own = host.open("profiles", VIEW, decisions.request("{}"));
            let answered_before = host.items(own).len();
            let asked_before = host.ranged("Permission");
            opened.send(()).unwrap();
            // The other host kept its write.
            was_written.recv().unwrap();

            // The host's word, and then its answer to the read that was
            // under way: the rows as they were when the plugin asked.
            host.table_changed("Permission", vec![]);
            host.release_ranges();
            let last = host
                .items(own)
                .pop()
                .map(|item| decisions.read(&item.answer));
            (answered_before, asked_before, last)
        })
    };

    let mut host = Host::start_on("alice", device.clone());
    is_open.recv().unwrap();
    broker::set_now(1_700_000_000_000);
    host.view("grant", psio::to_pssz(&("wallet".to_string(),)))
        .unwrap();
    written.send(()).unwrap();

    let (answered_before, asked_before, last) = other.join().unwrap();
    // The read was under way when the write was kept: asked, not answered.
    assert_eq!((answered_before, asked_before), (0, 1));
    assert_eq!(
        last.expect("the open query is answered")["data"]["permissions"],
        json!([{"app": "wallet", "what": "profiles", "since": 1700000000}])
    );
}
