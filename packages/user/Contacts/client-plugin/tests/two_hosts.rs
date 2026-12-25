//! TWO HOSTS OF ONE USER ON ONE DEVICE, each running the plugin, over the
//! same kept rows (a browser that gives every frame of an app its own host).
//! The plugin answers the list from what it read once; a contact written
//! through the other host reaches it by the host's word that the table
//! changed, and by nothing else.
//!
//! Each host is a thread (the runtime, and what the plugin holds, are a
//! thread's own). The rows are one `Store` both keep the tables in. The
//! word itself is said here by the test, as the device's host says it when
//! another host's write was kept.

mod common;

use common::{three, Contact, Host, Prepared, LIST, VIEW};
use contacts_client_plugin::api::Outcome;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use std::sync::{mpsc, Arc, Mutex};

const WINDOW: &str = r#"{"skip":0,"first":20,"prefix":null}"#;

/// The list an answer shows, each contact as "nickname/account".
fn shown(list: &Prepared, item: &Live) -> Vec<String> {
    let answer = list.read(&item.answer);
    let rows: Vec<Contact> =
        serde_json::from_value(answer["data"]["contacts"]["rows"].clone()).unwrap();
    rows.iter()
        .map(|contact| format!("{}/{}", contact.nickname, contact.account))
        .collect()
}

/// What the other host's open list said: at first, after the host's word
/// about a table the list is not read from, and after its word about the
/// table that was written; and how often tables were read whole for the
/// two words.
struct Seen {
    first: Vec<String>,
    after_another_table: Option<Vec<String>>,
    read_for_another_table: usize,
    after_the_table: Option<Vec<String>>,
    read_for_the_table: usize,
}

#[test]
fn a_contact_added_through_one_host_shows_in_the_open_list_of_the_other_when_the_host_says_the_table_changed(
) {
    let device = Arc::new(Mutex::new(Store::default()));
    let (opened, is_open) = mpsc::channel::<()>();
    let (written, was_written) = mpsc::channel::<()>();

    let other = {
        let device = device.clone();
        std::thread::spawn(move || {
            let mut host = Host::start_on("alice", device);
            let list = Prepared::new(LIST);
            let own = host.open(list.request(WINDOW));
            let first = shown(&list, &host.items(own).pop().expect("an answer"));
            opened.send(()).unwrap();
            // The other host kept its write.
            was_written.recv().unwrap();
            host.ranges.clear();

            // A table the list is not read from: nothing is read again,
            // and the list has nothing new to say.
            host.table_changed("Chosen", vec![]);
            let after_another_table = host.items(own).pop().map(|item| shown(&list, &item));
            let read_for_another_table = host.ranges.len();

            host.table_changed("Contact", vec![]);
            let after_the_table = host.items(own).pop().map(|item| shown(&list, &item));
            let read_for_the_table = host.ranged("Contact");
            Seen {
                first,
                after_another_table,
                read_for_another_table,
                after_the_table,
                read_for_the_table,
            }
        })
    };

    // This host: the user adds a contact in their own view.
    let mut host = Host::start_on("alice", device);
    is_open.recv().unwrap();
    host.add("bob", "Buddy", "from work");
    written.send(()).unwrap();

    let seen = other.join().unwrap();
    assert_eq!(seen.first, Vec::<String>::new());
    // Nothing was read, and nothing said, for a table the list is not read
    // from.
    assert_eq!(
        (seen.after_another_table, seen.read_for_another_table),
        (None, 0)
    );
    // The open list is answered again, with the contact.
    assert_eq!(seen.after_the_table, Some(vec!["Buddy/bob".to_string()]));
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
            let list = Prepared::new(LIST);
            // The list is opened and the plugin asks the host for its
            // rows; the host does not answer yet.
            host.hold_ranges = true;
            let own = host.open(list.request(WINDOW));
            let answered_before = host.items(own).len();
            let asked_before = host.ranged("Contact");
            opened.send(()).unwrap();
            // The other host kept its write.
            was_written.recv().unwrap();

            // The host's word, and then its answer to the read that was
            // under way: the rows as they were when the plugin asked.
            host.table_changed("Contact", vec![]);
            host.release_ranges();
            let last = host.items(own).pop().map(|item| shown(&list, &item));
            (answered_before, asked_before, last)
        })
    };

    let mut host = Host::start_on("alice", device);
    is_open.recv().unwrap();
    host.add("bob", "Buddy", "from work");
    written.send(()).unwrap();

    let (answered_before, asked_before, last) = other.join().unwrap();
    // The read was under way when the write was kept: asked, not answered.
    assert_eq!((answered_before, asked_before), (0, 1));
    assert_eq!(last, Some(vec!["Buddy/bob".to_string()]));
}

/// A WRITE OF THIS HOST'S OWN that is kept while the rows are read again for
/// the host's word is not lost from what the plugin holds: the read may be
/// of the rows as they were before that write. Here the write is asked of
/// the host first, the read for the word is asked next, and the host
/// answers the write and then the read, with the rows of before the write.
#[test]
fn a_contact_added_here_while_the_rows_are_read_again_for_the_hosts_word_stays_in_the_list() {
    let mut host = Host::start();
    let list = Prepared::new(LIST);
    let own = host.open(list.request(WINDOW));
    host.items(own);

    // The user adds a contact; the host does not answer the write yet.
    host.hold_writes = true;
    let adding = host.send("contacts", VIEW, "add", three("bob", "Buddy", "from work"));
    // The host's word; the host does not answer the read it brings yet.
    host.hold_ranges = true;
    host.table_changed("Contact", vec![]);
    // The write is kept and answered, and then the read is answered.
    host.release_writes();
    host.release_ranges();

    let added: Option<Outcome> = host
        .reply(adding)
        .map(|reply| psio::from_pssz(&reply.expect("the contact is added")).unwrap());
    let last = host.items(own).pop().map(|item| shown(&list, &item));
    assert_eq!(
        (added.map(|outcome| outcome.done()), last),
        (Some(true), Some(vec!["Buddy/bob".to_string()]))
    );
}
