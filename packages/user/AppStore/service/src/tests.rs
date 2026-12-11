//! On a simulated chain, with the real file store: who gets into the
//! store's index and when a row stops being shown, adding and removing,
//! the pre-added apps, and what the queries and the picture door give
//! out (and to whom).

#![allow(non_snake_case)]

use crate::tables::*;
use crate::Wrapper;
use ipfs_core::{self as core, Cid, CHUNK};
use psibase::*;

const STORE: AccountNumber = Wrapper::SERVICE;

const ABOUT: &str = "# To do\n\nA list of things to do.\n\n- private\n- small\n";
const ICON: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 120 120\"><rect width=\"120\" height=\"120\" fill=\"#06c\"/></svg>";
const BAD_ICON: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n not really";
const MANIFEST: &str = r#"{"name":"To do","site":{"folder":"site"},"dependencies":{"tokens":{"reason":"it moves tokens"},"other":{}}}"#;
const PROFILE: &str = r#"{"name":"To do","line":"A list","category":"productivity","links":{"source":"https://example.org/todo"}}"#;
const TERMS: &str = "# Terms\n\nBe kind. <script>alert(1)</script>\n";

/// Why a pushed action failed, in the service's words; "" if it did not.
macro_rules! error {
    ($result:expr) => {
        $result.trace.error_text().unwrap_or_default()
    };
}

fn store(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> Cid {
    assert!(bytes.len() <= CHUNK);
    let hash = core::sha256(bytes);
    // (The replicated tier: where pages are kept, and what no transaction reads.)
    ipfs::Wrapper::push_from(chain, who).putChunks(vec![ipfs::ChunkIn { hash, data: bytes.to_vec() }], core::REPLICATED).get().unwrap();
    core::build_tree(&[(hash, bytes.len() as u32)]).0
}

/// Stores the tree of `files` and puts it at `path` of `who`'s files.
fn upload(chain: &Chain, who: AccountNumber, path: &str, files: &[(&str, &[u8])]) -> String {
    let mut list = Vec::new();
    for (name, bytes) in files {
        let cid = store(chain, who, bytes);
        list.push((name.to_string(), cid, core::file_link(&[(core::sha256(bytes), bytes.len() as u32)]).1));
    }
    let folders = core::build_folders(&list, &[]).unwrap();
    for folder in &folders {
        let entries = folder.entries.iter().map(|e| ipfs::EntryIn { name: e.link_name().into_owned(), id: e.cid.to_string() }).collect();
        ipfs::Wrapper::push_from(chain, who).putFolder(entries).get().unwrap();
    }
    let id = folders.last().unwrap().cid.to_string();
    ipfs::Wrapper::push_from(chain, who).setPath(path.into(), id.clone()).get().unwrap();
    id
}

/// A release of an app: its folder at `path`, deployed (its site only).
fn deploy(chain: &Chain, app: AccountNumber, path: &str, page: &str, listing: bool) -> String {
    let mut files: Vec<(&str, &[u8])> = vec![("site/index.html", page.as_bytes())];
    if listing {
        files.extend([
            ("app.json", MANIFEST.as_bytes()),
            ("profile.json", PROFILE.as_bytes()),
            ("appstore/listing.md", ABOUT.as_bytes()),
            ("terms-of-service.md", TERMS.as_bytes()),
            ("appstore/img/icon.svg", ICON),
            ("appstore/img/screenshot-1.png", PNG),
            ("appstore/img/screenshot-2.jpg", PNG),
            ("appstore/img/screenshot-4.png", PNG),
        ]);
    } else {
        files.push(("app.json", br#"{"name":"Bare"}"#));
    }
    let id = upload(chain, app, path, &files);
    ipfs::Wrapper::push_from(chain, app).deploy(path.into(), Vec::new(), Some("site".into())).get().unwrap();
    id
}

fn list(chain: &Chain, app: AccountNumber, folder: &str, name: &str, category: &str) -> String {
    error!(Wrapper::push_from(chain, app).list(folder.into(), "site".into(), name.into(), "A list of things to do".into(), category.into()))
}

fn row(chain: &Chain, app: AccountNumber) -> Option<Listing> {
    chain.open::<_, ListingTable>().get_index_pk().get(&app)
}

fn count(chain: &Chain, app: AccountNumber) -> u64 {
    chain.open::<_, CountTable>().get_index_pk().get(&app).map_or(0, |row| row.added)
}

fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let session = user.map(|user| chain.login(user, STORE).unwrap()).unwrap_or_default();
    chain.graphql_auth(STORE, query, &session).unwrap()
}

fn names(chain: &Chain, arguments: &str) -> Vec<String> {
    let reply = ask(chain, None, &format!("query {{ apps{arguments} {{ edges {{ node {{ account }} }} }} }}"));
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"]["apps"]["edges"].as_array().unwrap().iter().map(|edge| edge["node"]["account"].as_str().unwrap().to_string()).collect()
}

fn apps(chain: &Chain, names: &[&str]) -> Vec<AccountNumber> {
    names
        .iter()
        .map(|name| {
            let account = AccountNumber::from_exact(name).unwrap();
            chain.new_account(account).unwrap();
            account
        })
        .collect()
}

#[psibase::test_case(packages("AppStore"))]
fn an_app_lists_itself_only_with_the_folder_it_deployed(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "nosite"]);
    let (todo, nosite) = (who[0], who[1]);

    // No site deployed: not listed.
    upload(&chain, nosite, "/thing-1", &[("app.json", b"{}"), ("site/index.html", b"<p>hi</p>")]);
    assert!(list(&chain, nosite, "/thing-1", "Thing", "tools").contains("is not your site"));
    assert!(list(&chain, nosite, "/nothing", "Thing", "tools").contains("no such folder"));

    let first = deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    // A folder that is not the one deployed is not its listing.
    upload(&chain, todo, "/todo-x", &[("app.json", b"{}"), ("site/index.html", b"<p>other</p>")]);
    assert!(list(&chain, todo, "/todo-x", "To do", "productivity").contains("is not your site"));
    assert!(list(&chain, todo, "/todo-1", "To do", "cooking").contains("not a category"));
    assert!(list(&chain, todo, "/todo-1", "", "productivity").contains("name"));
    assert!(list(&chain, todo, "/todo-1", &"x".repeat(41), "productivity").contains("name"));
    assert!(list(&chain, todo, "/todo-1", "To\ndo", "productivity").contains("name"));

    assert_eq!(list(&chain, todo, "/todo-1", "To do", "productivity"), "");
    let listed = row(&chain, todo).unwrap();
    assert_eq!((listed.name.as_str(), listed.name_key.as_str(), listed.category, listed.folder_id.as_str()), ("To do", "to do", 1, first.as_str()));
    assert_eq!(listed.published, listed.updated);

    // A new release: the same row, published as before, updated now.
    chain.start_block_after(Seconds::from_ticks(100).into());
    let second = deploy(&chain, todo, "/todo-2", "<p>two</p>", true);
    assert_ne!(first, second);
    assert_eq!(list(&chain, todo, "/todo-2", "To do", "productivity"), "");
    let again = row(&chain, todo).unwrap();
    assert_eq!(again.published, listed.published);
    assert!(again.updated >= listed.updated + 100, "{} {}", again.updated, listed.updated);
    assert_eq!(again.folder_id, second);

    // Listing the same thing again changes nothing.
    chain.start_block_after(Seconds::from_ticks(100).into());
    assert_eq!(list(&chain, todo, "/todo-2", "To do", "productivity"), "");
    assert_eq!(row(&chain, todo).unwrap(), again);

    // A folder that holds the listing only (no site in it), for an app
    // whose site was not deployed from a folder: listed with the site the
    // account has; refused for an account with none.
    upload(&chain, todo, "/listing", &[("profile.json", b"{}")]);
    assert_eq!(error!(Wrapper::push_from(&chain, todo).list("/listing".into(), "".into(), "To do".into(), "".into(), "tools".into())), "");
    assert_eq!((row(&chain, todo).unwrap().site_id, row(&chain, todo).unwrap().category), (again.site_id.clone(), 4));
    upload(&chain, nosite, "/listing", &[("profile.json", b"{}")]);
    assert!(error!(Wrapper::push_from(&chain, nosite).list("/listing".into(), "".into(), "Thing".into(), "".into(), "tools".into())).contains("you have no site"));

    // Only the app takes itself out; anyone's `refresh` leaves a true row.
    assert!(error!(Wrapper::push_from(&chain, nosite).unlist()).contains("not listed"));
    assert!(!Wrapper::push_from(&chain, nosite).refresh(todo).get()?);
    assert!(row(&chain, todo).is_some());
    Wrapper::push_from(&chain, todo).unlist().get()?;
    assert!(row(&chain, todo).is_none());
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn a_listing_whose_site_is_gone_or_replaced_is_not_shown_and_anyone_may_remove_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "notes", "alice"]);
    let (todo, notes, alice) = (who[0], who[1], who[2]);
    deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert_eq!(list(&chain, todo, "/todo-1", "To do", "productivity"), "");
    deploy(&chain, notes, "/notes-1", "<p>notes</p>", false);
    assert_eq!(list(&chain, notes, "/notes-1", "Notes", "tools"), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["notes", "todo"]);

    // The site is replaced by a deploy that did not list: the row is of
    // a site that is no longer the account's, so it is not shown.
    deploy(&chain, todo, "/todo-2", "<p>two</p>", true);
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["notes"]);
    assert_eq!(ask(&chain, None, r#"query { app(account: "todo") { about } }"#)["data"]["app"], serde_json::Value::Null);
    assert_eq!(chain.get_auth(STORE, "/listing/todo/icon", "")?.status, 404);
    // Listed again with what is deployed: shown again.
    assert_eq!(list(&chain, todo, "/todo-2", "To do", "productivity"), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["notes", "todo"]);

    // The site is removed: gone from the store at once, and anyone may remove the row.
    ipfs::Wrapper::push_from(&chain, notes).unpin("/site".into()).get()?;
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["todo"]);
    assert!(row(&chain, notes).is_some());
    assert!(Wrapper::push_from(&chain, alice).refresh(notes).get()?);
    assert!(row(&chain, notes).is_none());
    assert!(!Wrapper::push_from(&chain, alice).refresh(notes).get()?);
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn an_account_adds_and_removes_apps_for_itself_and_each_app_is_counted(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "alice", "bob"]);
    let (todo, alice, bob) = (who[0], who[1], who[2]);
    assert!(error!(Wrapper::push_from(&chain, alice).add(todo)).contains("not in the store"));
    deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert_eq!(list(&chain, todo, "/todo-1", "To do", "productivity"), "");

    Wrapper::push_from(&chain, alice).add(todo).get()?;
    assert_eq!(count(&chain, todo), 1);
    assert!(error!(Wrapper::push_from(&chain, alice).add(todo)).contains("already"));
    Wrapper::push_from(&chain, bob).add(todo).get()?;
    assert_eq!(count(&chain, todo), 2);
    assert!(crate::has_app(STORE, alice, todo) && crate::has_app(STORE, bob, todo));

    Wrapper::push_from(&chain, alice).remove(todo).get()?;
    assert_eq!(count(&chain, todo), 1);
    assert!(!crate::has_app(STORE, alice, todo) && crate::has_app(STORE, bob, todo));
    assert!(error!(Wrapper::push_from(&chain, alice).remove(todo)).contains("do not have"));
    // The row is deleted, and the count's row with the last one.
    Wrapper::push_from(&chain, bob).remove(todo).get()?;
    assert_eq!(chain.open::<_, AddedTable>().get_index_pk().iter().count(), 0);
    assert!(chain.open::<_, CountTable>().get_index_pk().get(&todo).is_none());
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn pre_added_apps_are_everybodys_without_a_row_and_removing_one_hides_it_for_that_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "alice", "bob"]);
    let (todo, alice, bob) = (who[0], who[1], who[2]);
    let tokens = account!("tokens");
    // The package's own list.
    assert!(crate::pre_added(STORE).contains(&tokens));
    assert!(error!(Wrapper::push_from(&chain, alice).setPreAdded(vec![todo])).contains("only the store's own account"));
    assert!(error!(Wrapper::push_from(&chain, STORE).setPreAdded(vec![todo, todo])).contains("once"));
    Wrapper::push_from(&chain, STORE).setPreAdded(vec![tokens, todo]).get()?;

    assert!(crate::has_app(STORE, alice, todo) && crate::has_app(STORE, bob, todo));
    assert!(error!(Wrapper::push_from(&chain, alice).add(todo)).contains("already"));
    Wrapper::push_from(&chain, alice).remove(todo).get()?;
    assert!(!crate::has_app(STORE, alice, todo) && crate::has_app(STORE, bob, todo));
    assert_eq!(count(&chain, todo), 0);
    assert!(error!(Wrapper::push_from(&chain, alice).remove(todo)).contains("do not have"));

    assert_eq!(ask(&chain, Some(alice), "query { myApps }")["data"]["myApps"], serde_json::json!(["tokens"]));
    assert_eq!(ask(&chain, Some(bob), "query { myApps }")["data"]["myApps"], serde_json::json!(["tokens", "todo"]));
    assert!(ask(&chain, None, "query { myApps }")["errors"][0]["message"].as_str().unwrap().contains("sign in"));

    Wrapper::push_from(&chain, alice).add(todo).get()?;
    assert!(crate::has_app(STORE, alice, todo));
    assert_eq!(chain.open::<_, HiddenTable>().get_index_pk().iter().count(), 0);
    Ok(())
}

const KEY_A: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004287c0e2e1f33b248fe570bd0ab98e4a96a7b3bfaae89b03c8813b8895522c7e14781871bc510acaa38cee61a9ace652c94c5b6871ab677360aee955658b9d4bd";
const KEY_B: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004a074a2fd08a774d196b7b925a96b182bb2407cb500d21d4305264510a5c3500c8d493b59cc862fb6718f518af07556dc2bb1a07ec4e5398fba0e38acf9ec8d11";

fn key(hex: &str) -> services::auth_sig::KeySpec {
    services::auth_sig::KeySpec::of(core::unhex(hex).unwrap().into())
}

#[psibase::test_case(packages("AppStore"))]
fn the_queries_give_cards_a_page_and_pictures_and_say_how_each_account_is_controlled(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use services::{accounts, auth_sig};
    let who = apps(&chain, &["todo", "tally", "bare", "robot", "locked", "owned", "alice"]);
    let (todo, tally, bare, robot, locked, owned, alice) = (who[0], who[1], who[2], who[3], who[4], who[5], who[6]);
    for (app, name, category, listing) in [(todo, "To do", "productivity", true), (tally, "Tally", "money", true), (bare, "Bare", "tools", false), (robot, "Robot", "tools", false), (locked, "Locked", "tools", false), (owned, "Owned", "games", false)] {
        deploy(&chain, app, "/rel-1", &format!("<p>{name}</p>"), listing);
        assert_eq!(list(&chain, app, "/rel-1", name, category), "");
    }
    profiles::Wrapper::push_from(&chain, todo).setProfile("To Do Makers".into(), "".into()).get()?;
    // One key; two keys; no key; owned by another account.
    auth_sig::Wrapper::push_from(&chain, todo).setKeys(key(KEY_A), key(KEY_A)).get()?;
    accounts::Wrapper::push_from(&chain, todo).setAuthServ(auth_sig::SERVICE).get()?;
    auth_sig::Wrapper::push_from(&chain, locked).setKeys(key(KEY_A), key(KEY_B)).get()?;
    accounts::Wrapper::push_from(&chain, locked).setAuthServ(auth_sig::SERVICE).get()?;
    accounts::Wrapper::push_from(&chain, robot).setAuthServ(account!("auth-none")).get()?;
    services::auth_delegate::Wrapper::push_from(&chain, owned).setOwner(alice).get()?;
    accounts::Wrapper::push_from(&chain, owned).setAuthServ(services::auth_delegate::SERVICE).get()?;
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    chain.finish_block();

    // By name; by category; by the start of a name, whatever its case.
    assert_eq!(names(&chain, ""), ["bare", "locked", "owned", "robot", "tally", "todo"]);
    assert_eq!(names(&chain, r#"(category: "tools")"#), ["bare", "locked", "robot"]);
    assert_eq!(names(&chain, r#"(search: "T")"#), ["tally", "todo"]);
    assert_eq!(names(&chain, r#"(search: "to ")"#), ["todo"]);
    assert_eq!(names(&chain, r#"(search: "zz")"#), Vec::<String>::new());
    assert_eq!(names(&chain, r#"(category: "money", search: "ta")"#), ["tally"]);
    assert!(ask(&chain, None, r#"query { apps(category: "cooking") { hasNextPage } }"#)["errors"][0]["message"].as_str().unwrap().contains("not a category"));
    // In pages.
    let page = ask(&chain, None, "query { apps(first: 4) { edges { cursor } hasNextPage endCursor } }");
    assert_eq!((page["data"]["apps"]["hasNextPage"].as_bool(), page["data"]["apps"]["endCursor"].as_str()), (Some(true), Some("robot")));
    assert_eq!(names(&chain, r#"(first: 4, after: "robot")"#), ["tally", "todo"]);

    // How each account is controlled, from the chain.
    let controls = ask(&chain, None, "query { apps { edges { node { account control } } } }");
    let controls: Vec<(String, String)> = controls["data"]["apps"]["edges"].as_array().unwrap().iter().map(|e| (e["node"]["account"].as_str().unwrap().to_string(), e["node"]["control"].as_str().unwrap().to_string())).collect();
    let expected = [("bare", "other"), ("locked", "lock"), ("owned", "other"), ("robot", "robot"), ("tally", "other"), ("todo", "")];
    assert_eq!(controls, expected.map(|(a, c)| (a.to_string(), c.to_string())));

    // The page of a complete listing.
    let query = |account: &str| format!(r#"query {{ app(account: "{account}") {{ card {{ name line category icon added preAdded }} developerName control {{ kind owner service }} about shots worksWith {{ account name reason }} source terms mine }} }}"#);
    let page = ask(&chain, None, &query("todo"));
    assert!(page.get("errors").is_none(), "{page}");
    let app = &page["data"]["app"];
    assert_eq!(app["card"], serde_json::json!({ "name": "To do", "line": "A list of things to do", "category": "productivity", "icon": true, "added": 1, "preAdded": false }));
    assert_eq!(app["developerName"], "To Do Makers");
    assert_eq!(app["control"], serde_json::json!({ "kind": "", "owner": null, "service": "auth-sig" }));
    assert_eq!(app["about"], ABOUT);
    // Screenshots are numbered from 1 without a gap: 4 is not shown.
    assert_eq!(app["shots"], serde_json::json!([1, 2]));
    assert_eq!(app["worksWith"], serde_json::json!([{ "account": "tokens", "name": "", "reason": "it moves tokens" }, { "account": "other", "name": "", "reason": "" }]));
    // The source is an https link; the terms are the folder's own text, as text.
    assert_eq!((app["source"].as_str(), app["terms"].as_str()), (Some("https://example.org/todo"), Some(TERMS)));
    // Whether the asker has it: only for the asker.
    assert_eq!(app["mine"], false);
    assert_eq!(ask(&chain, Some(alice), &query("todo"))["data"]["app"]["mine"], true);
    assert_eq!(ask(&chain, Some(tally), &query("todo"))["data"]["app"]["mine"], false);
    assert_eq!(ask(&chain, None, &query("owned"))["data"]["app"]["control"], serde_json::json!({ "kind": "other", "owner": "alice", "service": "auth-delegate" }));

    // An app with no listing files shows what its row has.
    let app = &ask(&chain, None, &query("bare"))["data"]["app"];
    assert_eq!((app["card"]["icon"].as_bool(), app["about"].as_str(), app["shots"].as_array().map(Vec::len), app["source"].as_str(), app["terms"].as_str()), (Some(false), Some(""), Some(0), Some(""), Some("")));
    assert_eq!(chain.get_auth(STORE, "/listing/bare/icon", "")?.status, 404);

    // The pictures: by the convention's names only, as pictures, sandboxed.
    let icon = chain.get_auth(STORE, "/listing/todo/icon", "")?;
    assert_eq!((icon.status, icon.contentType.as_str(), &icon.body[..]), (200, "image/svg+xml", ICON));
    let header = |reply: &HttpReply, name: &str| reply.headers.iter().find(|h| h.matches(name)).map(|h| h.value.to_string()).unwrap_or_default();
    assert!(header(&icon, "Content-Security-Policy").starts_with("sandbox; default-src 'none'"));
    assert_eq!(header(&icon, "X-Content-Type-Options"), "nosniff");
    let shot = chain.get_auth(STORE, "/listing/todo/shot/2", "")?;
    assert_eq!((shot.status, shot.contentType.as_str(), &shot.body[..]), (200, "image/jpeg", PNG));
    // An icon that is not drawing only is not shown at all: the card has its letter.
    upload(&chain, tally, "/rel-2", &[("site/index.html", b"<p>Tally</p>"), ("appstore/img/icon.svg", BAD_ICON), ("appstore/img/banner.svg", ICON)]);
    ipfs::Wrapper::push_from(&chain, tally).deploy("/rel-2".into(), Vec::new(), Some("site".into())).get()?;
    assert_eq!(list(&chain, tally, "/rel-2", "Tally", "money"), "");
    chain.finish_block();
    let cards = ask(&chain, None, r#"query { apps(search: "tally") { edges { node { icon banner } } } }"#);
    assert_eq!(cards["data"]["apps"]["edges"][0]["node"], serde_json::json!({ "icon": false, "banner": true }));
    assert_eq!(chain.get_auth(STORE, "/listing/tally/icon", "")?.status, 404);
    let banner = chain.get_auth(STORE, "/listing/tally/banner", "")?;
    assert_eq!((banner.status, banner.contentType.as_str(), &banner.body[..]), (200, "image/svg+xml", ICON));

    // The featured apps: the store's own list, and of it those that are listed.
    assert!(error!(Wrapper::push_from(&chain, alice).setFeatured(vec![todo])).contains("only the store's own account"));
    Wrapper::push_from(&chain, STORE).setFeatured(vec![tally, account!("nobody"), todo]).get()?;
    chain.finish_block();
    let featured = ask(&chain, None, "query { featured { account } }");
    assert_eq!(featured["data"]["featured"], serde_json::json!([{ "account": "tally" }, { "account": "todo" }]));

    for target in ["/listing/todo/shot/3", "/listing/todo/shot/4", "/listing/todo/shot/0", "/listing/todo/shot/01", "/listing/todo/shot/7", "/listing/todo/app.json", "/listing/todo/profile.json", "/listing/todo/terms-of-service.md", "/listing/todo/appstore/img/icon.svg", "/listing/todo/site/index.html", "/listing/todo/shot/1/x", "/listing/nobody/icon", "/listing/todo/../x"] {
        assert_eq!(chain.get_auth(STORE, target, "")?.status, 404, "{target}");
    }
    Ok(())
}
