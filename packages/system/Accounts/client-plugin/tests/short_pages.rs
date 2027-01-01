//! A PAGE OF FEWER ROWS THAN WERE ASKED FOR NEED NOT BE THE LAST. A host
//! ends a page where it says (a page has a most of bytes too) and says
//! whether another follows; the plugin reads each of its tables on until a
//! page says none does. The played host here ends every page at ONE row.

mod common;

use common::*;

/// The apps whose requests wait, and the apps that are always trusted.
const WAITING: [&str; 3] = ["appstore", "shop", "tools"];
const TRUSTED: [&str; 3] = ["bank", "chat", "mail"];

/// The app of each row of a list the view is told, in the order of names.
fn apps(rows: Vec<serde_json::Value>) -> Vec<String> {
    let mut apps: Vec<String> = rows
        .iter()
        .map(|row| row["app"].as_str().expect("an app").to_string())
        .collect();
    apps.sort();
    apps
}

/// The same of a list of (account, app).
fn trusted_apps(rows: Vec<(String, String)>) -> Vec<String> {
    let mut apps: Vec<String> = rows.into_iter().map(|(_, app)| app).collect();
    apps.sort();
    apps
}

/// WHAT IS ON RECORD IS READ TO THE LAST PAGE OF EACH TABLE. Three apps
/// wait for the person's word on alice's program and on her pages, and
/// three more are always trusted for each. The plugin, started anew over
/// those tables on a host that hands out one row a page, tells its view
/// all three of each: it read three pages of each of its four tables.
#[test]
fn what_is_on_record_is_read_to_the_last_page_of_each_table() {
    let mut host = Host::start();
    for app in WAITING {
        needed(&host.app_sets(app, "alice", MODULE).unwrap_err());
        needed(&host.app_publishes(app, "alice", &FOLDER).unwrap_err());
    }
    for app in TRUSTED {
        let id = needed(&host.app_sets(app, "alice", MODULE).unwrap_err());
        host.answer(&id, true, true).unwrap();
        let id = needed(&host.app_publishes(app, "alice", &FOLDER).unwrap_err());
        host.answer(&id, true, true).unwrap();
    }
    host.page_most = Some(1);
    host.sign_in("alice");
    host.ranges.clear();
    let said = (
        apps(host.requests()),
        apps(host.page_requests()),
        trusted_apps(host.trusted()),
        trusted_apps(host.trusted_pages()),
    );
    let pages = |table: &str| host.ranges.iter().filter(|read| *read == table).count();
    let all = |apps: [&str; 3]| apps.map(str::to_string).to_vec();
    assert_eq!(
        (
            said,
            pages("Asked"),
            pages("AskedEntry"),
            pages("Trusted"),
            pages("TrustedEntry"),
        ),
        (
            (all(WAITING), all(WAITING), all(TRUSTED), all(TRUSTED)),
            3,
            3,
            3,
            3,
        )
    );
}

/// A REQUEST ON RECORD IS FOUND ON WHICHEVER PAGE ITS ROW IS. Three apps
/// ask about alice's program and about her pages, on a host that hands
/// out one row a page. Each asks again: it is told of the request it has
/// on record, and no row is added for it.
#[test]
fn a_request_on_record_is_found_on_whichever_page_its_row_is() {
    let mut host = Host::start();
    host.page_most = Some(1);
    let ask = |host: &mut Host| {
        WAITING
            .map(|app| {
                (
                    needed(&host.app_sets(app, "alice", MODULE).unwrap_err()),
                    needed(&host.app_publishes(app, "alice", &FOLDER).unwrap_err()),
                )
            })
            .to_vec()
    };
    let asked = ask(&mut host);
    let again = ask(&mut host);
    assert_eq!(
        (again, host.store.len("Asked"), host.store.len("AskedEntry")),
        (asked, 3, 3)
    );
}
