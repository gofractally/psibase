//! The view without a client: keys and the plugin's replies and events
//! are delivered by hand, and the frames it sends are read back as text.
//! Each thing the user can ask is held to the ONE call of the plugin it
//! is, and every dialog to what it says.

use ipfs_cli_view::__dispatcher as view;
use ipfs_client_api::{self as api, api::args, local};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Identity, Key};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};
use std::cell::RefCell;

const PLUGIN: &str = "ipfs";

thread_local! {
    /// The last frame the view sent, as text; and what else it told the client.
    static SCREEN: RefCell<String> = const { RefCell::new(String::new()) };
    static TOLD: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
}

fn text(frame: &Frame) -> String {
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in &frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                *cell = ch;
            }
        }
    }
    rows.into_iter()
        .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the view sent since it was last asked: its requests. The frame
/// and what it told the client are kept aside.
fn drain() -> Vec<Envelope> {
    let mut asked = Vec::new();
    for envelope in client::sent() {
        // A view sends to its own app's plugin and to the screen, nothing else.
        assert!(envelope.to == HOST || envelope.to == PLUGIN, "{envelope:?}");
        if envelope.to == HOST && envelope.method == "frame" {
            SCREEN.with(|s| {
                *s.borrow_mut() = text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
            });
        } else if envelope.request == 0 {
            TOLD.with(|t| t.borrow_mut().push((envelope.method, envelope.body)));
        } else {
            asked.push(envelope);
        }
    }
    asked
}

/// The screen, with every run of blanks as one.
fn screen() -> String {
    SCREEN.with(|s| {
        s.borrow()
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn hint() -> String {
    TOLD.with(|t| {
        t.borrow()
            .iter()
            .rev()
            .find(|(method, _)| method == "hint")
            .map(|(_, body)| psio::from_pssz::<(String,)>(body).unwrap().0)
    })
    .unwrap_or_default()
}

fn told(method: &str) -> Option<Vec<u8>> {
    TOLD.with(|t| {
        t.borrow()
            .iter()
            .rev()
            .find(|(m, _)| m == method)
            .map(|(_, body)| body.clone())
    })
}

fn key(code: &str) -> Vec<Envelope> {
    client::request(
        view,
        HOST,
        0,
        "key",
        psio::to_pssz(&(Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        },)),
    );
    drain()
}

/// Typed into a dialog: nothing is asked of anybody meanwhile.
fn typing(text: &str) {
    for c in text.chars() {
        assert!(key(&c.to_string()).is_empty());
    }
}

fn reply<T: psio::pssz::PsszPack<psio::Pssz>>(request: &Envelope, value: &T) -> Vec<Envelope> {
    client::reply(view, request.request, OK, psio::to_pssz(value));
    drain()
}

/// The answer of a method that answers nothing.
fn done(request: &Envelope) -> Vec<Envelope> {
    client::reply(view, request.request, OK, Vec::new());
    drain()
}

fn refuse(request: &Envelope, why: &str) -> Vec<Envelope> {
    client::reply(
        view,
        request.request,
        ERROR,
        psio::to_pssz(&why.to_string()),
    );
    drain()
}

fn event<T: psio::pssz::PsszPack<psio::Pssz>>(name: &str, arguments: &T) -> Vec<Envelope> {
    client::request(view, PLUGIN, 0, name, psio::to_pssz(arguments));
    drain()
}

/// The one request that is open, which is to the plugin and is `method`.
fn one(asked: Vec<Envelope>, method: &str) -> Envelope {
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        [method]
    );
    assert_eq!(asked[0].to, PLUGIN);
    asked.into_iter().next().unwrap()
}

fn page<T>(rows: Vec<T>, more: bool) -> Connection<T> {
    let edges: Vec<Edge<T>> = rows
        .into_iter()
        .enumerate()
        .map(|(i, node)| Edge {
            cursor: format!("c{}", i + 1),
            node,
        })
        .collect();
    Connection {
        page_info: PageInfo {
            has_next_page: more,
            has_previous_page: false,
            start_cursor: String::new(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 40,
    }
}

fn file(name: &str, size: u64, content_type: &str) -> api::Entry {
    api::Entry {
        name: name.into(),
        kind: "file".into(),
        size,
        content_type: content_type.into(),
        handle: format!("bafy{name}"),
        encoding: String::new(),
    }
}

fn folder(name: &str, size: u64) -> api::Entry {
    api::Entry {
        name: name.into(),
        kind: "folder".into(),
        size,
        content_type: String::new(),
        handle: format!("bafyfolder{name}"),
        encoding: String::new(),
    }
}

fn opened(account: &str, path: &str) -> api::Opened {
    api::Opened {
        account: account.into(),
        path: path.into(),
        found: true,
        mine: account == "alice",
        site: path == "/site" || path.starts_with("/site/"),
        id: "bafyid".into(),
        block: 40,
        site_kept: String::new(),
        site_shown: String::new(),
    }
}

fn upload(id: &str, path: &str, state: &str, stored: u64, size: u64, error: &str) -> api::Upload {
    api::Upload {
        id: id.into(),
        path: path.into(),
        size,
        tier: 1,
        state: state.into(),
        hashed: size,
        stored,
        handle: String::new(),
        error: error.into(),
        encoding: String::new(),
        stored_size: size,
    }
}

/// The view answers a folder being opened by reading it: `folder`, then its entries.
fn shows(
    asked: Vec<Envelope>,
    opened: &api::Opened,
    entries: Vec<api::Entry>,
    more: bool,
) -> Vec<Envelope> {
    let asked = reply(&one(asked, "folder"), opened);
    let entries_asked = one(asked, "entries");
    assert_eq!(
        psio::from_pssz::<args::entries>(&entries_asked.body)
            .unwrap()
            .page,
        Page::first(100)
    );
    reply(&entries_asked, &page(entries, more))
}

/// The view is started for `user`; what it asks first.
fn start(user: &str) -> Vec<Envelope> {
    client::reset();
    SCREEN.with(|s| s.borrow_mut().clear());
    TOLD.with(|t| t.borrow_mut().clear());
    client::login(view, user, PLUGIN, "c0ffee");
    assert!(
        client::sent().is_empty(),
        "a view does nothing until it has a screen"
    );
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(110u16, 24u16)));
    let asked = drain();
    // Who is signed in and what the network is called is the client's to say.
    assert_eq!(
        asked
            .iter()
            .map(|e| (e.to.as_str(), e.method.as_str()))
            .collect::<Vec<_>>(),
        [(HOST, "identity")]
    );
    reply(
        &asked[0],
        &Identity {
            user: user.to_string(),
            network: "psibase.test".to_string(),
            accounts: vec![],
        },
    )
}

/// alice's own top folder with these entries and these uploads.
fn open(entries: Vec<api::Entry>, uploads: Vec<api::Upload>) {
    let asked = one(start("alice"), "open_folder");
    let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("", "/"));
    let asked = reply(&asked, &opened("alice", "/"));
    let asked = shows(asked, &opened("alice", "/"), entries, false);
    assert!(reply(&one(asked, "uploads"), &page(uploads, false)).is_empty());
}

fn home() -> Vec<api::Entry> {
    vec![
        file("app.js", 217_088, "text/javascript"),
        folder("photos", 325_058_560),
        folder("site", 4_300),
        file("intro.mp4", 40_055_603, "video/mp4"),
        file("notes.txt", 12, "text/plain"),
    ]
}

/// A change is one call; then the folder is read again.
fn applied(asked: Vec<Envelope>, method: &str) -> Envelope {
    let call = one(asked, method);
    let asked = reply(&call, &"ab".repeat(32));
    assert!(shows(asked, &opened("alice", "/"), home(), false).is_empty());
    call
}

#[test]
fn a_folder_is_listed_folders_first_with_sizes_and_types_and_site_is_marked_with_its_address() {
    open(home(), vec![]);
    let screen = screen();
    let lines: Vec<&str> = screen.lines().collect();
    assert_eq!(lines[0], "Your files");
    assert_eq!(lines[2], "Name Size Type");
    assert_eq!(lines[3], "▸ ▸ photos 310.0 MB folder");
    assert_eq!(
        lines[4],
        "▸ site 4.2 KB folder ● files of alice.psibase.test"
    );
    assert_eq!(lines[5], "app.js 212.0 KB script");
    assert_eq!(lines[6], "intro.mp4 38.2 MB video");
    assert_eq!(lines[7], "notes.txt 12 B text");
    // The words are the web page's; what stays inside is not said.
    for word in [
        "content root",
        "handle",
        "chunk",
        "docroot",
        "CID",
        "bafy",
        " pin ",
    ] {
        assert!(!screen.contains(word) && !hint().contains(word), "{word}");
    }
    assert!(
        hint().contains("u upload")
            && hint().contains("x unpin")
            && hint().contains("d download")
            && hint().contains("n new folder")
    );
}

#[test]
fn a_file_stored_compressed_is_listed_with_its_stored_size_and_says_so_and_its_upload_counts_the_stored_bytes(
) {
    let mut script = file("app.js", 61_440, "text/javascript");
    script.encoding = "br".to_string();
    let mut going = upload("u1", "/main.js", "sending", 524_288, 4_194_304, "");
    going.encoding = "br".to_string();
    going.stored_size = 1_048_576;
    open(
        vec![script, file("logo.png", 2048, "image/png")],
        vec![going],
    );
    let screen = screen();
    assert!(
        screen.contains("app.js 60.0 KB script, stored compressed\n"),
        "{screen}"
    );
    assert!(
        screen.contains("logo.png 2.0 KB picture\n") || screen.contains("logo.png 2.0 KB image\n"),
        "{screen}"
    );
    // What is sent and stored is the compressed bytes: the bar and the figures are of those.
    assert!(
        screen.contains("main.js ▮▮▮▮▮▮▮▯▯▯▯▯▯▯▯ 512.0 KB of 1.0 MB")
            || screen.contains("main.js ▮▮▮▮▮▮▮▮▯▯▯▯▯▯▯ 512.0 KB of 1.0 MB"),
        "{screen}"
    );
}

#[test]
fn the_keys_go_through_folders_and_esc_at_the_top_leaves() {
    open(home(), vec![]);
    assert!(key("Down").is_empty());
    assert!(screen().contains("\n▸ ▸ site 4.2 KB"));
    // Enter opens the folder the arrow is on.
    let asked = one(key("Enter"), "open_folder");
    let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("alice", "/site"));
    let asked = reply(&asked, &opened("alice", "/site"));
    assert!(shows(
        asked,
        &opened("alice", "/site"),
        vec![folder("css", 900), file("index.html", 4_198, "text/html")],
        false
    )
    .is_empty());
    let screen_now = screen();
    let lines: Vec<&str> = screen_now.lines().collect();
    assert_eq!(lines[0], "Your files / site");
    // (Nothing is read as published here: the address shows no pages.)
    assert_eq!(
        lines[1],
        "○ Files of your website. Nothing is published: alice.psibase.test shows no pages."
    );
    assert_eq!(lines[4], "index.html 4.1 KB web page");
    // Enter on a file opens nothing.
    assert!(key("Down").is_empty() && key("Enter").is_empty());
    // Esc is back one level; at the top it leaves.
    let asked = one(key("Esc"), "open_folder");
    assert_eq!(
        psio::from_pssz::<args::open_folder>(&asked.body)
            .unwrap()
            .path,
        "/"
    );
    let asked = reply(&asked, &opened("alice", "/"));
    assert!(shows(asked, &opened("alice", "/"), home(), false).is_empty());
    assert!(told("quit").is_none());
    assert!(key("Esc").is_empty());
    assert!(told("quit").is_some());
}

/// A folder of `account`'s website as the plugin answers it: what is kept
/// at `/site`, and what the account's address shows (empty: no pages).
fn site(account: &str, path: &str, kept: &str, shown: &str) -> api::Opened {
    api::Opened {
        site_kept: kept.into(),
        site_shown: shown.into(),
        ..opened(account, path)
    }
}

fn site_files() -> Vec<api::Entry> {
    vec![folder("css", 900), file("index.html", 4_198, "text/html")]
}

/// The one request that is open is `publish_site`: the id it hands over.
fn publish_asked(asked: Vec<Envelope>) -> (Envelope, String) {
    let call = one(asked, "publish_site");
    let folder = psio::from_pssz::<args::publish_site>(&call.body)
        .unwrap()
        .folder;
    (call, folder)
}

// The banner says where the website's files are KEPT and, apart from it,
// what the address SHOWS; `w` is the one key that publishes, offered only
// where the address does not show what is kept, and it is ONE call of the
// plugin with the id the banner was drawn from.
// FAULT: the key is taken where nothing is to be published; another id
// than the one kept at `/site` is handed over; the banner says "published"
// from what is kept; a failure is said with the request's id in it.
#[test]
fn the_site_banner_says_what_the_address_shows_and_w_publishes_what_is_kept() {
    open(home(), vec![]);
    // Not in a folder of the website: `w` is no key, and the hint has none.
    assert!(key("w").is_empty());
    assert!(!hint().contains("w publish"));
    assert!(key("Down").is_empty());
    let asked = one(key("Enter"), "open_folder");
    let asked = reply(&asked, &site("alice", "/site", "one", ""));
    assert!(shows(
        asked,
        &site("alice", "/site", "one", ""),
        site_files(),
        false
    )
    .is_empty());
    let banner = || screen().lines().nth(1).unwrap_or_default().to_string();

    // 1. NOTHING IS PUBLISHED.
    assert_eq!(
        banner(),
        "○ Files of your website. Nothing is published: alice.psibase.test shows no pages."
    );
    assert!(hint().starts_with("w publish the website"), "{}", hint());
    let (call, folder) = publish_asked(key("w"));
    assert_eq!(folder, "one");
    assert!(screen().contains("Publishing…"));
    // Published: the folder is read again, and with it what the address shows.
    let asked = reply(&call, &"ab".repeat(32));
    assert!(shows(
        asked,
        &site("alice", "/site", "one", "one"),
        site_files(),
        false
    )
    .is_empty());

    // 2. PUBLISHED, AND THE SAME AS KEPT: nothing to press.
    assert_eq!(
        banner(),
        "● Files of your website. Published: alice.psibase.test shows these files."
    );
    assert!(screen().contains("\nPublished: alice.psibase.test shows these files."));
    assert!(!hint().contains("w publish"));
    assert!(key("w").is_empty());

    // 3. KEPT DIFFERS FROM PUBLISHED: the files became others (the plugin says the folder changed).
    let asked = event(
        "folder_changed",
        &("alice".to_string(), "/site".to_string()),
    );
    assert!(shows(
        asked,
        &site("alice", "/site", "two", "one"),
        site_files(),
        false
    )
    .is_empty());
    assert_eq!(
        banner(),
        "○ Files of your website. Not published as it is now: alice.psibase.test shows what was published before."
    );
    assert!(hint().starts_with("w publish the website"));

    // The person said no where the Accounts app asked: its words, and nothing else changes.
    let (call, folder) = publish_asked(key("w"));
    assert_eq!(folder, "two");
    let asked = refuse(
        &call,
        "declined: You did not allow ipfs to publish the pages of alice.",
    );
    assert!(shows(
        asked,
        &site("alice", "/site", "two", "one"),
        site_files(),
        false
    )
    .is_empty());
    assert!(screen().contains("\nYou did not allow ipfs to publish the pages of alice."));
    assert!(banner().starts_with("○ Files of your website. Not published as it is now:"));

    // The question was not answered: its sentence alone, without the app and the request's id.
    let (call, _) = publish_asked(key("w"));
    let asked = refuse(
        &call,
        "needs-user: accounts Zq3_k-81AbCdEfGh: Allow ipfs to publish the pages of alice?",
    );
    assert!(shows(
        asked,
        &site("alice", "/site", "two", "one"),
        site_files(),
        false
    )
    .is_empty());
    assert!(
        screen().contains(
            "\nNot published: the question “Allow ipfs to publish the pages of alice?” was not answered. w asks again."
        ),
        "{}",
        screen()
    );
    assert!(!screen().contains("Zq3_k-81AbCdEfGh"));

    // In a folder inside the site: the same banner, and the id handed over is the site's.
    assert!(key("Up").is_empty());
    let asked = one(key("Enter"), "open_folder");
    let asked = reply(&asked, &site("alice", "/site/css", "two", "one"));
    assert!(shows(
        asked,
        &site("alice", "/site/css", "two", "one"),
        vec![file("main.css", 300, "text/css")],
        false
    )
    .is_empty());
    assert!(banner().starts_with("○ Files of your website. Not published as it is now:"));
    let (_, folder) = publish_asked(key("w"));
    assert_eq!(folder, "two");
}

// Somebody else's website: the same three things are said of it, and there
// is nothing to press.
// FAULT: `w` is taken in another account's files.
#[test]
fn somebody_elses_site_says_what_its_address_shows_and_offers_no_publish() {
    open(home(), vec![]);
    assert!(key("g").is_empty());
    typing("bob");
    let asked = one(key("Enter"), "open_folder");
    let asked = reply(&asked, &opened("bob", "/"));
    assert!(shows(
        asked,
        &opened("bob", "/"),
        vec![folder("site", 2_048)],
        false
    )
    .is_empty());
    let asked = one(key("Enter"), "open_folder");
    let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("bob", "/site"));
    let asked = reply(&asked, &site("bob", "/site", "one", ""));
    assert!(shows(asked, &site("bob", "/site", "one", ""), site_files(), false).is_empty());
    let banner = || screen().lines().nth(1).unwrap_or_default().to_string();
    let changed = |kept: &str, shown: &str| {
        let asked = event("folder_changed", &("bob".to_string(), "/site".to_string()));
        assert!(shows(
            asked,
            &site("bob", "/site", kept, shown),
            site_files(),
            false
        )
        .is_empty());
    };
    assert_eq!(
        banner(),
        "○ Files of bob's website. Nothing is published: bob.psibase.test shows no pages."
    );
    assert!(!hint().contains("w publish") && key("w").is_empty());
    changed("one", "one");
    assert_eq!(
        banner(),
        "● Files of bob's website. Published: bob.psibase.test shows these files."
    );
    assert!(!hint().contains("w publish") && key("w").is_empty());
    changed("two", "one");
    assert_eq!(
        banner(),
        "○ Files of bob's website. Not published as it is now: bob.psibase.test shows what was published before."
    );
    assert!(!hint().contains("w publish") && key("w").is_empty());
}

/// The folder `to` of alice's files, with a folder and two files whose
/// names begin with `#` or have one in them, is opened from the top.
fn hashed_names() -> Vec<api::Entry> {
    vec![
        folder("#box", 3),
        file("#lahl5g6q6hxia", 12, "application/octet-stream"),
        file("a#b", 7, "application/octet-stream"),
    ]
}

fn open_to() {
    open(vec![folder("to", 100)], vec![]);
    let asked = one(key("Enter"), "open_folder");
    let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("alice", "/to"));
    let asked = reply(&asked, &opened("alice", "/to"));
    assert!(shows(asked, &opened("alice", "/to"), hashed_names(), false).is_empty());
}

/// A name that begins with `#` or has one in it: what the view lists and
/// what it asks of the plugin has the name as it is. (The view takes no
/// address but an account's name, at `g`.)
#[test]
fn a_name_that_begins_with_a_hash_sign_or_has_one_in_it_is_listed_opened_kept_and_made_by_that_name(
) {
    open_to();
    let screen_now = screen();
    let lines: Vec<&str> = screen_now.lines().collect();
    assert_eq!(lines[0], "Your files / to");
    assert!(
        screen_now.contains("\n▸ ▸ #box 3 B folder")
            && screen_now.contains("\n#lahl5g6q6hxia 12 B ")
            && screen_now.contains("\na#b 7 B "),
        "{screen_now}"
    );
    // Kept on this computer: the path the plugin is asked for.
    assert!(key("Down").is_empty());
    let asked = one(key("d"), "keep");
    let a = psio::from_pssz::<local::api::args::keep>(&asked.body).unwrap();
    assert_eq!(
        (a.account.as_str(), a.path.as_str()),
        ("alice", "/to/#lahl5g6q6hxia")
    );
    let asked = reply(&asked, &Some("#lahl5g6q6hxia".to_string()));
    assert!(screen().contains("Keeping \"#lahl5g6q6hxia\" on this computer as #lahl5g6q6hxia."));
    assert!(reply(&one(asked, "work"), &false).is_empty());
    // A folder made by a name typed with a `#` first.
    assert!(key("n").is_empty());
    typing("#new");
    assert!(screen().contains("Name: #new"));
    let call = one(key("Enter"), "make_folder");
    assert_eq!(
        psio::from_pssz::<args::make_folder>(&call.body)
            .unwrap()
            .path,
        "/to/#new"
    );
    let asked = reply(&call, &"ab".repeat(32));
    assert!(shows(asked, &opened("alice", "/to"), hashed_names(), false).is_empty());
    // Renamed from a name with a `#` in it to one that begins with it.
    key("End");
    assert!(key("r").is_empty());
    assert!(screen().contains("Rename \"a#b\"") && screen().contains("New name: a#b"));
    for _ in 0..3 {
        key("Backspace");
    }
    typing("#b");
    let call = one(key("Enter"), "move_to");
    let a = psio::from_pssz::<args::move_to>(&call.body).unwrap();
    assert_eq!((a.from.as_str(), a.to.as_str()), ("/to/a#b", "/to/#b"));
    let asked = reply(&call, &"ab".repeat(32));
    assert!(shows(asked, &opened("alice", "/to"), hashed_names(), false).is_empty());
    // Enter opens the folder of such a name.
    key("Home");
    let asked = one(key("Enter"), "open_folder");
    let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("alice", "/to/#box"));
    let asked = reply(&asked, &opened("alice", "/to/#box"));
    assert!(shows(
        asked,
        &opened("alice", "/to/#box"),
        vec![file("inner.txt", 3, "text/plain")],
        false
    )
    .is_empty());
    assert_eq!(screen().lines().next(), Some("Your files / to / #box"));
    // An account named by the text of its number (`#` and 13 characters), typed at `g`, with or without the `@`.
    for typed in ["#lahl5g6q6hxia", "@#lahl5g6q6hxia"] {
        assert!(key("g").is_empty());
        typing(typed);
        let asked = one(key("Enter"), "open_folder");
        let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
        assert_eq!(
            (a.account.as_str(), a.path.as_str()),
            ("#lahl5g6q6hxia", "/"),
            "{typed}"
        );
        let asked = reply(&asked, &opened("#lahl5g6q6hxia", "/"));
        assert!(shows(asked, &opened("#lahl5g6q6hxia", "/"), vec![], false).is_empty());
    }
}

/// THE FAULT THIS CATCHES (`l`, the link by name): the name is written
/// into the address as it is, so for a name with a `#` the address a
/// browser opens is cut there: `…/@alice/to/#lahl5g6q6hxia` is the folder
/// `to` and a fragment. The web page writes `%23` (`ui/src/lib/words.ts`).
#[test]
fn the_link_by_name_of_a_name_with_a_hash_sign_is_an_address_that_is_not_cut_at_it() {
    open_to();
    for (down, link) in [
        (0, "https://ipfs.psibase.test/@alice/to/%23box/"),
        (1, "https://ipfs.psibase.test/@alice/to/%23lahl5g6q6hxia"),
        (2, "https://ipfs.psibase.test/@alice/to/a%23b"),
    ] {
        key("Home");
        for _ in 0..down {
            key("Down");
        }
        assert!(key("l").is_empty());
        assert!(screen().contains(link), "wanted {link} in:\n{}", screen());
        assert!(key("Esc").is_empty());
    }
    // THE ACCOUNT TOO (gofractally/psibase#2718): the text of an account
    // whose name is hashed is `#` and 13 characters, which is what the
    // plugin answers as the opened account. Written as it is the address
    // is `…/@` and a fragment: nobody's files.
    assert!(key("g").is_empty());
    typing("#lahl5g6q6hxia");
    let asked = one(key("Enter"), "open_folder");
    let asked = reply(&asked, &opened("#lahl5g6q6hxia", "/"));
    assert!(shows(
        asked,
        &opened("#lahl5g6q6hxia", "/"),
        vec![folder("a b", 1), file("100%.txt", 2, "text/plain")],
        false
    )
    .is_empty());
    for (down, link) in [
        (0, "https://ipfs.psibase.test/@%23lahl5g6q6hxia/a%20b/"),
        (1, "https://ipfs.psibase.test/@%23lahl5g6q6hxia/100%25.txt"),
    ] {
        key("Home");
        for _ in 0..down {
            key("Down");
        }
        assert!(key("l").is_empty());
        assert!(screen().contains(link), "wanted {link} in:\n{}", screen());
        assert!(key("Esc").is_empty());
    }
}

#[test]
fn a_folder_that_is_not_there_says_so_and_a_long_one_is_read_on_at_its_end() {
    open(vec![folder("a", 1), file("b", 2, "")], vec![]);
    let asked = one(key("Enter"), "open_folder");
    let mut gone = opened("alice", "/a");
    gone.found = false;
    let asked = reply(&asked, &gone);
    let asked = reply(&one(asked, "folder"), &gone);
    assert!(reply(
        &one(asked, "entries"),
        &page(Vec::<api::Entry>::new(), false)
    )
    .is_empty());
    assert!(
        screen().contains("You have nothing named \"a\" here."),
        "{}",
        screen()
    );
    // Back; this time the folder has more than a page.
    let asked = one(key("Left"), "open_folder");
    let asked = reply(&asked, &opened("alice", "/"));
    assert!(shows(
        asked,
        &opened("alice", "/"),
        vec![file("a", 1, ""), file("b", 2, "")],
        true
    )
    .is_empty());
    assert!(screen().contains("and more"));
    assert!(key("Down").is_empty());
    let more = one(key("Down"), "entries");
    assert_eq!(
        psio::from_pssz::<args::entries>(&more.body).unwrap().page,
        Page::after(100, "c2")
    );
    assert!(reply(&more, &page(vec![file("c", 3, "")], false)).is_empty());
    assert!(
        screen().contains("\n▸ c 3 B file") && !screen().contains("and more"),
        "{}",
        screen()
    );
}

#[test]
fn another_accounts_files_are_looked_at_and_nothing_that_changes_them_is_asked() {
    open(home(), vec![]);
    assert!(key("g").is_empty());
    assert!(screen().contains("Look at an account's files") && hint().contains("Enter"));
    typing("bob");
    let asked = one(key("Enter"), "open_folder");
    let a = psio::from_pssz::<args::open_folder>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("bob", "/"));
    let asked = reply(&asked, &opened("bob", "/"));
    assert!(shows(
        asked,
        &opened("bob", "/"),
        vec![
            folder("site", 2_048),
            file("cv.pdf", 9_000, "application/pdf")
        ],
        false
    )
    .is_empty());
    let screen_now = screen();
    assert!(
        screen_now.starts_with("bob's files\n")
            && screen_now.contains("▸ site 2.0 KB folder ● files of bob.psibase.test")
            && screen_now.contains("cv.pdf 8.8 KB document"),
        "{screen_now}"
    );
    assert!(
        !hint().contains("upload") && !hint().contains("unpin") && hint().contains("d download")
    );
    for code in ["n", "u", "p", "r", "m", "c", "x"] {
        assert!(key(code).is_empty(), "{code}");
        assert!(screen().contains("These are bob's files: they can be looked at and downloaded."));
    }
    // A file of theirs is kept on this computer: the plugin's `keep`, with their name.
    assert!(key("Down").is_empty());
    let asked = one(key("d"), "keep");
    let a = psio::from_pssz::<local::api::args::keep>(&asked.body).unwrap();
    assert_eq!((a.account.as_str(), a.path.as_str()), ("bob", "/cv.pdf"));
    // (Nowhere was said in the client's chooser.)
    assert!(reply(&asked, &None::<String>).is_empty());
    assert!(screen().contains("Nothing was kept."));
    // Esc at the top of somebody else's files: back to the user's own.
    let asked = one(key("Esc"), "open_folder");
    assert_eq!(
        psio::from_pssz::<args::open_folder>(&asked.body)
            .unwrap()
            .account,
        ""
    );
}

#[test]
fn each_change_is_one_call_of_the_plugin() {
    open(home(), vec![]);
    // New folder.
    assert!(key("n").is_empty());
    assert!(screen().contains("New folder") && screen().contains("Name:"));
    typing("docs");
    assert!(screen().contains("Name: docs"));
    let call = applied(key("Enter"), "make_folder");
    assert_eq!(
        psio::from_pssz::<args::make_folder>(&call.body)
            .unwrap()
            .path,
        "/docs"
    );
    assert!(screen().contains("The folder \"docs\" is there."));
    // Rename: a move within the folder. The name is there to be changed.
    key("End");
    assert!(key("r").is_empty());
    assert!(screen().contains("Rename \"notes.txt\"") && screen().contains("New name: notes.txt"));
    for _ in 0..3 {
        key("Backspace");
    }
    typing("md");
    let call = applied(key("Enter"), "move_to");
    let a = psio::from_pssz::<args::move_to>(&call.body).unwrap();
    assert_eq!(
        (a.from.as_str(), a.to.as_str()),
        ("/notes.txt", "/notes.md")
    );
    // Move to a folder: the same call, to the other folder.
    assert!(key("m").is_empty());
    assert!(screen().contains("Move \"notes.txt\" to…") && screen().contains("Folder: /"));
    typing("photos");
    let call = applied(key("Enter"), "move_to");
    let a = psio::from_pssz::<args::move_to>(&call.body).unwrap();
    assert_eq!(
        (a.from.as_str(), a.to.as_str()),
        ("/notes.txt", "/photos/notes.txt")
    );
    // Make a copy.
    assert!(key("c").is_empty());
    assert!(screen().contains("Name of the copy: notes copy.txt"));
    let call = applied(key("Enter"), "copy_to");
    let a = psio::from_pssz::<args::copy_to>(&call.body).unwrap();
    assert_eq!(
        (a.from.as_str(), a.to.as_str()),
        ("/notes.txt", "/notes copy.txt")
    );
    // Esc in a dialog: nothing is asked.
    assert!(key("n").is_empty());
    typing("x");
    assert!(key("Esc").is_empty() && key("Home").is_empty());
    // The link, to select: by path and by content.
    assert!(key("l").is_empty());
    assert!(
        screen().contains("https://ipfs.psibase.test/@alice/photos/")
            && screen().contains("https://ipfs.psibase.test/ipfs/bafyfolderphotos"),
        "{}",
        screen()
    );
    assert!(key("Esc").is_empty());
}

#[test]
fn an_unpin_shows_what_comes_back_before_anything_is_unpinned() {
    open(home(), vec![]);
    let asked = one(key("x"), "estimate_unpin");
    assert_eq!(
        psio::from_pssz::<args::estimate_unpin>(&asked.body)
            .unwrap()
            .path,
        "/photos"
    );
    assert!(reply(
        &asked,
        &Some(api::Cost {
            bytes: 325_058_560,
            billed: true,
            amount: "1802000".into(),
            complete: false
        })
    )
    .is_empty());
    let screen_now = screen();
    for line in [
        "Unpin \"photos\"?",
        "The folder and everything in it leave your files.",
        "Files that nobody else keeps are removed from the network.",
        "Storage released: at least 310.0 MB",
        "It returns to your reserved disk. No tokens are paid for it.",
        "Reserved disk is used before any is bought.",
        "u: unpin Esc: keep",
    ] {
        assert!(screen_now.contains(line), "{line}\n{screen_now}");
    }
    assert_eq!(hint(), "u unpin   Esc keep");
    // Keep: nothing is asked.
    assert!(key("Esc").is_empty());
    // Again, and unpinned: one call.
    let asked = one(key("x"), "estimate_unpin");
    assert!(reply(
        &asked,
        &Some(api::Cost {
            bytes: 100,
            billed: false,
            amount: "0".into(),
            complete: true
        })
    )
    .is_empty());
    assert!(
        screen().contains("Storage released: 100 B")
            && screen().contains("This network does not charge for storage.")
    );
    let call = applied(key("u"), "unpin");
    assert_eq!(
        psio::from_pssz::<args::unpin>(&call.body).unwrap().path,
        "/photos"
    );
    assert!(screen().contains("\"photos\" left your files."));
    // It is gone already: the folder is read again, and no dialog is shown.
    let asked = one(key("x"), "estimate_unpin");
    let asked = reply(&asked, &None::<api::Cost>);
    assert!(shows(asked, &opened("alice", "/"), home(), false).is_empty());
    assert!(!screen().contains("Unpin \""));
}

fn chosen(upload: &str, name: &str, size: u64, path: &str, replaces: bool) -> local::Chosen {
    local::Chosen {
        upload: upload.into(),
        name: name.into(),
        size,
        path: path.into(),
        replaces,
    }
}

#[test]
fn an_upload_is_chosen_in_the_clients_chooser_priced_in_a_dialog_and_sent_by_the_plugin() {
    open(home(), vec![]);
    // `u`: the plugin has the HOST ask the user (this view draws no chooser and sees no path).
    let asked = one(key("u"), "choose");
    let a = psio::from_pssz::<local::api::args::choose>(&asked.body).unwrap();
    assert_eq!(
        (a.to.as_str(), a.as_folder, a.tier),
        ("/", false, api::tier::REPLICATED)
    );
    let files = vec![
        chosen("u1", "intro-v2.mp4", 40_055_603, "/intro-v2.mp4", false),
        chosen("u2", "notes.txt", 18, "/notes.txt", true),
    ];
    // While the files are read: no cost yet, and Enter does nothing.
    let asked = reply(&asked, &files);
    let asked = reply(
        &one(asked, "uploads"),
        &page(
            vec![
                upload("u1", "/intro-v2.mp4", "hashing", 0, 40_055_603, ""),
                upload("u2", "/notes.txt", "ready", 0, 18, ""),
            ],
            false,
        ),
    );
    let screen_now = screen();
    for line in [
        "Add 2 files to your files",
        "intro-v2.mp4 38.2 MB reading 38.2 MB",
        "notes.txt 18 B replaces the one there",
        "Keep them: (•) for pages and apps ( ) for contracts (t changes it)",
        "Reading the files, to know what the network already has…",
    ] {
        assert!(screen_now.contains(line), "{line}\n{screen_now}");
    }
    // The plugin is asked to do its work, a piece at a time, for as long as it says more remains.
    let work = one(asked, "work");
    assert!(key("Enter").is_empty());
    // It read a piece: an upload changed; the view reads the uploads again. All are read now: the cost is asked.
    let asked = event("upload_changed", &("u1".to_string(),));
    let asked = reply(
        &one(asked, "uploads"),
        &page(
            vec![
                upload("u1", "/intro-v2.mp4", "ready", 0, 40_055_603, ""),
                upload("u2", "/notes.txt", "ready", 0, 18, ""),
            ],
            false,
        ),
    );
    let estimate = one(asked, "estimate_chosen");
    assert_eq!(
        psio::from_pssz::<local::api::args::estimate_chosen>(&estimate.body)
            .unwrap()
            .uploads,
        ["u1", "u2"]
    );
    let cost = api::Cost {
        bytes: 21_810_381,
        billed: true,
        amount: "124830".into(),
        complete: true,
    };
    assert!(reply(
        &estimate,
        &local::Estimate {
            total: 40_055_621,
            present: 18_245_222,
            cost: cost.clone()
        }
    )
    .is_empty());
    assert!(reply(&work, &false).is_empty());
    let screen_now = screen();
    for line in [
        "Already stored on the network: 17.4 MB (not sent)",
        "New storage: 20.8 MB",
        "Estimated cost: about 124830 (the billing token's smallest unit)",
        "Unpinning later returns the storage to your reserved disk. No tokens are paid for it.",
        "Enter: upload Esc: cancel",
    ] {
        assert!(screen_now.contains(line), "{line}\n{screen_now}");
    }
    // `t`: kept for contracts instead; the cost is asked again.
    let asked = one(key("t"), "set_tier");
    let a = psio::from_pssz::<local::api::args::set_tier>(&asked.body).unwrap();
    assert_eq!(
        (a.uploads, a.tier),
        (
            vec!["u1".to_string(), "u2".to_string()],
            api::tier::OBJECTIVE
        )
    );
    let asked = done(&asked);
    let ready = page(
        vec![
            upload("u1", "/intro-v2.mp4", "ready", 0, 40_055_603, ""),
            upload("u2", "/notes.txt", "ready", 0, 18, ""),
        ],
        false,
    );
    let asked = reply(&one(asked, "uploads"), &ready);
    assert!(screen().contains("( ) for pages and apps (•) for contracts"));
    // A network that bills, and a price the plugin cannot give: the bytes, and "price not available yet".
    assert!(reply(
        &one(asked, "estimate_chosen"),
        &local::Estimate {
            total: 40_055_621,
            present: 0,
            cost: api::Cost {
                amount: String::new(),
                ..cost
            }
        }
    )
    .is_empty());
    assert!(
        screen().contains("New storage: 20.8 MB")
            && screen().contains("Estimated cost: not available yet"),
        "{}",
        screen()
    );
    // Enter: the plugin sends what was chosen; the view asks it to work until nothing remains.
    let asked = one(key("Enter"), "send_chosen");
    assert_eq!(
        psio::from_pssz::<local::api::args::send_chosen>(&asked.body)
            .unwrap()
            .uploads,
        ["u1", "u2"]
    );
    let asked = done(&asked);
    let sending = page(
        vec![
            upload("u1", "/intro-v2.mp4", "sending", 22_020_096, 40_055_603, ""),
            upload("u2", "/notes.txt", "done", 18, 18, ""),
        ],
        false,
    );
    let asked = reply(&one(asked, "uploads"), &sending);
    let screen_now = screen();
    assert!(
        !screen_now.contains("Add 2 files")
            && screen_now
                .contains("Uploading 1 file\nintro-v2.mp4 ▮▮▮▮▮▮▮▮▯▯▯▯▯▯▯ 21.0 MB of 38.2 MB"),
        "{screen_now}"
    );
    let asked = reply(&one(asked, "work"), &true);
    assert!(reply(&one(asked, "work"), &false).is_empty());
}

#[test]
fn cancel_in_the_dialog_gives_every_chosen_upload_up_and_nothing_chosen_is_said() {
    open(home(), vec![]);
    let asked = one(key("u"), "choose");
    let asked = reply(
        &asked,
        &vec![
            chosen("u1", "a.bin", 5, "/a.bin", false),
            chosen("u2", "b.bin", 6, "/b.bin", false),
        ],
    );
    let asked = reply(
        &one(asked, "uploads"),
        &page(
            vec![
                upload("u1", "/a.bin", "hashing", 0, 5, ""),
                upload("u2", "/b.bin", "hashing", 0, 6, ""),
            ],
            false,
        ),
    );
    assert!(reply(&one(asked, "work"), &false).is_empty());
    let asked = one(key("Esc"), "upload_cancel");
    assert_eq!(
        psio::from_pssz::<args::upload_cancel>(&asked.body)
            .unwrap()
            .id,
        "u1"
    );
    let asked = one(done(&asked), "upload_cancel");
    assert_eq!(
        psio::from_pssz::<args::upload_cancel>(&asked.body)
            .unwrap()
            .id,
        "u2"
    );
    assert!(reply(
        &one(done(&asked), "uploads"),
        &page(Vec::<api::Upload>::new(), false)
    )
    .is_empty());
    assert!(screen().contains("Nothing was uploaded.") && !screen().contains("Uploading"));
    // The user left the chooser without choosing.
    let asked = one(key("u"), "choose");
    assert!(reply(&asked, &Vec::<local::Chosen>::new()).is_empty());
    assert!(screen().contains("Nothing was chosen."));
    // A client that cannot choose files for an app: the plugin's words.
    let asked = one(key("u"), "choose");
    assert!(refuse(
        &asked,
        "this client cannot choose files of the device for an app yet"
    )
    .is_empty());
    assert!(screen().contains("this client cannot choose files of the device for an app yet"));
}

#[test]
fn a_local_folder_is_published_as_a_folder_here_in_one_switch() {
    open(home(), vec![]);
    assert!(key("p").is_empty());
    let screen_now = screen();
    assert!(
        screen_now.contains("Publish a folder of this computer")
            && screen_now.contains("As the folder: site")
            && screen_now.contains("It takes this folder's place in one step."),
        "{screen_now}"
    );
    let asked = one(key("Enter"), "choose");
    let a = psio::from_pssz::<local::api::args::choose>(&asked.body).unwrap();
    assert_eq!((a.to.as_str(), a.as_folder), ("/site", true));
    let asked = reply(
        &asked,
        &vec![chosen(
            "u1",
            "dist/index.html",
            4_198,
            "/site/index.html",
            false,
        )],
    );
    let asked = reply(
        &one(asked, "uploads"),
        &page(vec![upload("u1", "", "hashing", 0, 4_198, "")], false),
    );
    assert!(
        screen().contains("Publish 1 file as \"site\"")
            && screen().contains("dist/index.html 4.1 KB")
    );
    assert!(reply(&one(asked, "work"), &false).is_empty());
    // The folder was put in its place: the plugin says so, in its words.
    assert!(key("Esc").len() == 1);
    assert!(event(
        "said",
        &("@alice/site is in place: 1 file".to_string(), false)
    )
    .is_empty());
    assert!(screen().contains("@alice/site is in place: 1 file"));
}

#[test]
fn the_uploads_strip_shows_progress_and_a_failed_one_is_continued_or_cancelled() {
    let uploads = vec![
        upload("u1", "/intro-v2.mp4", "sending", 22_020_096, 40_055_603, ""),
        upload(
            "u2",
            "/logo.png",
            "sending",
            0,
            18_432,
            "the connection was lost",
        ),
        upload("u3", "/old.txt", "done", 5, 5, ""),
    ];
    open(home(), uploads.clone());
    let screen_now = screen();
    assert!(screen_now.contains("Uploading 2 files\nintro-v2.mp4 ▮▮▮▮▮▮▮▮▯▯▯▯▯▯▯ 21.0 MB of 38.2 MB\nlogo.png Could not finish: the connection was lost [Enter continue] [x cancel]"), "{screen_now}");
    assert!(!screen_now.contains("old.txt"));
    // Tab: the strip has the keys.
    assert!(key("Tab").is_empty() && key("Down").is_empty());
    assert_eq!(
        hint(),
        "↑↓ an upload   Enter continue   x cancel   Tab or Esc back to the files"
    );
    assert!(screen().contains("▸ logo.png Could not finish"));
    // Continue: the plugin sends on from what was stored.
    let asked = one(key("Enter"), "send_chosen");
    assert_eq!(
        psio::from_pssz::<local::api::args::send_chosen>(&asked.body)
            .unwrap()
            .uploads,
        ["u2"]
    );
    let asked = done(&asked);
    let asked = reply(&one(asked, "uploads"), &page(uploads.clone(), false));
    assert!(reply(&one(asked, "work"), &false).is_empty());
    // Cancel.
    let asked = one(key("x"), "upload_cancel");
    assert_eq!(
        psio::from_pssz::<args::upload_cancel>(&asked.body)
            .unwrap()
            .id,
        "u2"
    );
    let asked = done(&asked);
    assert!(reply(
        &one(asked, "uploads"),
        &page(vec![uploads[0].clone()], false)
    )
    .is_empty());
    assert!(
        screen().contains("Uploading 1 file\n▸ intro-v2.mp4")
            && screen().contains("The upload was cancelled."),
        "{}",
        screen()
    );
    // Esc: back to the files, not out of the app.
    assert!(key("Esc").is_empty() && told("quit").is_none());
    assert!(hint().contains("u upload"));
}

#[test]
fn a_file_is_kept_on_this_computer_by_the_plugin_and_its_progress_is_shown() {
    open(home(), vec![]);
    key("End");
    let asked = one(key("d"), "keep");
    let a = psio::from_pssz::<local::api::args::keep>(&asked.body).unwrap();
    assert_eq!(
        (a.account.as_str(), a.path.as_str()),
        ("alice", "/notes.txt")
    );
    let asked = reply(&asked, &Some("notes (1).txt".to_string()));
    assert!(screen().contains("Keeping \"notes.txt\" on this computer as notes (1).txt."));
    let work = one(asked, "work");
    assert!(event(
        "download_changed",
        &("notes (1).txt".to_string(), 6u64, 12u64, String::new())
    )
    .is_empty());
    assert!(
        screen().contains("notes (1).txt ▮▮▮▮▮▮▮▯▯▯▯▯▯▯▯ 6 B of 12 B (download)"),
        "{}",
        screen()
    );
    assert!(event(
        "download_changed",
        &("notes (1).txt".to_string(), 12u64, 12u64, String::new())
    )
    .is_empty());
    assert!(reply(&work, &false).is_empty());
    assert!(
        screen().contains("notes (1).txt kept on this computer 12 B"),
        "{}",
        screen()
    );
    // A folder is not kept from here.
    key("Home");
    assert!(key("d").is_empty());
    assert!(screen().contains("A whole folder is not kept on this computer from here yet"));
}

#[test]
fn nobody_signed_in_is_offered_the_clients_sign_in_and_an_accounts_files() {
    assert!(start("").is_empty());
    let screen_now = screen();
    assert!(
        screen_now.contains("Keep files and a website on the network.")
            && screen_now.contains("s Sign in, to see your files")
            && screen_now.contains("g Look at an account's files"),
        "{screen_now}"
    );
    assert_eq!(
        hint(),
        "s sign in   g look at an account's files   Esc leave"
    );
    // Signing in is the client's own screen: the view only asks for it.
    assert!(key("s").is_empty());
    assert_eq!(
        psio::from_pssz::<(String,)>(&told("sign_in").unwrap())
            .unwrap()
            .0,
        "ipfs"
    );
    assert!(key("g").is_empty());
    typing("@bob");
    let asked = one(key("Enter"), "open_folder");
    assert_eq!(
        psio::from_pssz::<args::open_folder>(&asked.body)
            .unwrap()
            .account,
        "bob"
    );
    let asked = reply(&asked, &opened("bob", "/"));
    assert!(shows(asked, &opened("bob", "/"), vec![], false).is_empty());
    assert!(screen().starts_with("bob's files\n"));
    // Esc at the top, with nobody signed in: out.
    assert!(key("Esc").is_empty() && told("quit").is_some());
}

#[test]
fn files_that_cannot_be_read_are_said_so_and_read_again_on_r() {
    let asked = one(start("alice"), "open_folder");
    let asked = refuse(&asked, "the network did not answer");
    // (The uploads are still asked for: they are the plugin's own.)
    assert!(reply(
        &one(asked, "uploads"),
        &page(Vec::<api::Upload>::new(), false)
    )
    .is_empty());
    let screen_now = screen();
    assert!(
        screen_now.contains("Your files could not be read. r: read again")
            && screen_now.contains("the network did not answer"),
        "{screen_now}"
    );
    assert_eq!(
        hint(),
        "r read again   g look at an account's files   Esc leave"
    );
    // Nothing that changes files is asked of the plugin meanwhile.
    for code in ["u", "n", "x", "d", "Enter"] {
        assert!(key(code).is_empty(), "{code}");
    }
    let asked = one(key("r"), "open_folder");
    let asked = reply(&asked, &opened("alice", "/"));
    assert!(shows(asked, &opened("alice", "/"), home(), false).is_empty());
    assert!(screen().starts_with("Your files\n"));
}
