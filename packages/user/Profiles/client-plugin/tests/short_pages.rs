//! A PAGE OF FEWER ROWS THAN WERE ASKED FOR NEED NOT BE THE LAST. A host
//! ends a page where it says (a page has a most of bytes too) and says
//! whether another follows; the plugin reads each of its tables on until a
//! page says none does. The played host here ends every page at ONE row.
//!
//! What the plugin holds in memory it does not read again, and what it
//! holds is its thread's. So the tables are made by a plugin in a thread of
//! its own, and the plugin that reads them is started in the test's thread:
//! it knows only what it reads.

mod common;

use common::{Host, Prepared, VIEW};

const DECISIONS: &str = "{ permissions { app what since } declined { app what since } requests { id app origin what account why askedAt } }";

/// The apps that are allowed, the apps that were refused, the apps that wait.
const GRANTED: [&str; 3] = ["bank", "forum", "shop"];
const REFUSED: [&str; 3] = ["chat", "mail", "tools"];
const WAITING: [&str; 3] = ["games", "maps", "news"];

fn app(name: &str) -> Vec<u8> {
    psio::to_pssz(&(name.to_string(),))
}

/// The id of the request a refusal names.
fn id_of(refusal: &str) -> String {
    refusal
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string()
}

/// Each of `apps` asks for bob's profile on its own page: the ids of the
/// requests it is told wait for the person's word.
fn ask(host: &mut Host, apps: [&str; 3]) -> Vec<String> {
    apps.map(|name| id_of(&host.call_on(name, name, "profile", app("bob")).unwrap_err()))
        .to_vec()
}

/// Tables of three rows each: three apps are allowed, three were refused
/// and three wait. With them, the ids of the requests that wait.
fn three_of_each() -> (Host, Vec<String>) {
    let mut host = Host::start();
    for name in GRANTED {
        host.view("grant", app(name)).unwrap();
    }
    for id in ask(&mut host, REFUSED) {
        host.view("answer_request", psio::to_pssz(&(id, false)))
            .unwrap();
    }
    let waiting = ask(&mut host, WAITING);
    (host, waiting)
}

/// A plugin in a thread of its own makes its tables (`fill`, which says
/// what it kept of them). A NEW PLUGIN is started over those tables in
/// this thread, on a host that hands out one row a page.
fn a_new_plugin_over<T: Send + 'static>(fill: fn() -> (Host, T)) -> (Host, T) {
    let (tables, kept) = std::thread::spawn(move || {
        let (host, kept) = fill();
        (host.store, kept)
    })
    .join()
    .expect("the first plugin made its tables");
    let mut host = Host::start();
    host.store = tables;
    host.page_most = Some(1);
    (host, kept)
}

/// The app of each row of a list the view is told, in the order of names.
fn apps(rows: &serde_json::Value) -> Vec<String> {
    let mut apps: Vec<String> = rows
        .as_array()
        .expect("a list")
        .iter()
        .map(|row| row["app"].as_str().expect("an app").to_string())
        .collect();
    apps.sort();
    apps
}

fn all(apps: [&str; 3]) -> Vec<String> {
    apps.map(str::to_string).to_vec()
}

/// THE DECISIONS ON RECORD ARE READ TO THE LAST PAGE OF EACH TABLE. A new
/// plugin over tables of three rows each, on a host that hands out one row
/// a page, tells its view all three of each: it read three pages of each
/// of the three tables.
#[test]
fn the_decisions_on_record_are_read_to_the_last_page_of_each_table() {
    let (mut host, _) = a_new_plugin_over(three_of_each);
    let decisions = Prepared::new(DECISIONS);
    let own = host.open("profiles", VIEW, decisions.request("{}"));
    let answer = decisions.read(&host.item(own).answer);
    let pages = |table: &str| host.ranges.iter().filter(|read| *read == table).count();
    assert_eq!(
        (
            apps(&answer["data"]["permissions"]),
            apps(&answer["data"]["declined"]),
            apps(&answer["data"]["requests"]),
            pages("Permission"),
            pages("Declined"),
            pages("Asked"),
        ),
        (all(GRANTED), all(REFUSED), all(WAITING), 3, 3, 3)
    );
}

/// A REQUEST ON RECORD IS FOUND ON WHICHEVER PAGE ITS ROW IS. Three apps
/// wait for the person's word. Each asks a new plugin again, on a host
/// that hands out one row a page: it is told of the request it has on
/// record, and no row is added for it.
#[test]
fn a_request_on_record_is_found_on_whichever_page_its_row_is() {
    let (mut host, asked) = a_new_plugin_over(three_of_each);
    let again = ask(&mut host, WAITING);
    assert_eq!((again, host.store.len("Asked")), (asked, 3));
}

/// THE CARD COUNTS THE REQUESTS OF EVERY PAGE: three wait, on a host that
/// hands out one row a page, and a new plugin's card says three.
#[test]
fn the_card_counts_the_requests_that_wait_on_every_page() {
    let (mut host, _) = a_new_plugin_over(three_of_each);
    let card: psibase_client_plugin::card::Card =
        psio::from_pssz(&host.view("card", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(card.notice, "3 asking to read profiles: yours to decide");
}
