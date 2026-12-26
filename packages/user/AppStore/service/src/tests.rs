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
const BAD_ICON: &[u8] =
    b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n not really";
const MANIFEST: &str = r#"{"account":"todo","site":{},"dependencies":{"tokens":{"reason":"it moves tokens"},"other":{}}}"#;
const PROFILE: &str = r#"{"name":"To do","summary":"A list","category":"productivity","links":{"source":"https://example.org/todo"}}"#;
const TERMS: &str = "# Terms\n\nBe kind. <script>alert(1)</script>\n";

/// Why a pushed action failed, in the service's words; "" if it did not.
macro_rules! error {
    ($result:expr) => {
        $result.trace.error_text().unwrap_or_default()
    };
}

/// The chunks of a file: their hashes and sizes. (A file of no bytes is
/// one chunk of none.)
fn chunks_of(bytes: &[u8]) -> Vec<([u8; 32], u32)> {
    if bytes.len() <= CHUNK {
        return vec![(core::sha256(bytes), bytes.len() as u32)];
    }
    bytes
        .chunks(CHUNK)
        .map(|chunk| (core::sha256(chunk), chunk.len() as u32))
        .collect()
}

fn store(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> Cid {
    let chunks = chunks_of(bytes);
    // (The replicated tier: where pages are kept, and what no transaction reads.)
    for ((hash, _), data) in chunks
        .iter()
        .zip(bytes.chunks(CHUNK.max(1)).chain([&[][..]]))
    {
        ipfs::Wrapper::push_from(chain, who)
            .putChunks(
                vec![ipfs::ChunkIn {
                    hash: *hash,
                    data: data.to_vec(),
                }],
                core::REPLICATED,
            )
            .get()
            .unwrap();
    }
    // (A file of more than one chunk has a tree over them.)
    let (cid, nodes) = core::build_tree(&chunks);
    for node in nodes {
        ipfs::Wrapper::push_from(chain, who)
            .mkNode(node.digest, node.depth, node.children)
            .get()
            .unwrap();
    }
    cid
}

/// Stores the tree of `files` and puts it at `path` of `who`'s files.
fn upload(chain: &Chain, who: AccountNumber, path: &str, files: &[(&str, &[u8])]) -> String {
    let mut list = Vec::new();
    for (name, bytes) in files {
        let cid = store(chain, who, bytes);
        list.push((name.to_string(), cid, core::file_link(&chunks_of(bytes)).1));
    }
    let folders = core::build_folders(&list, &[]).unwrap();
    for folder in &folders {
        let entries = folder
            .entries
            .iter()
            .map(|e| ipfs::EntryIn {
                name: e.link_name().into_owned(),
                id: e.cid.to_string(),
            })
            .collect();
        ipfs::Wrapper::push_from(chain, who)
            .putFolder(entries)
            .get()
            .unwrap();
    }
    let id = folders.last().unwrap().cid.to_string();
    ipfs::Wrapper::push_from(chain, who)
        .setPath(path.into(), id.clone())
        .get()
        .unwrap();
    id
}

/// A release of an app: its folder at `path`, deployed (its site only).
fn deploy(chain: &Chain, app: AccountNumber, path: &str, page: &str, listing: bool) -> String {
    let mut files: Vec<(&str, &[u8])> = vec![("site/index.html", page.as_bytes())];
    if listing {
        files.extend([
            ("psibase.json", MANIFEST.as_bytes()),
            ("profile.json", PROFILE.as_bytes()),
            ("appstore/listing.md", ABOUT.as_bytes()),
            ("terms-of-service.md", TERMS.as_bytes()),
            ("appstore/img/icon.svg", ICON),
            ("appstore/img/screenshot-1.png", PNG),
            ("appstore/img/screenshot-2.jpg", PNG),
            ("appstore/img/screenshot-4.png", PNG),
        ]);
    } else {
        files.push(("psibase.json", br#"{"account":"bare"}"#));
    }
    let id = upload(chain, app, path, &files);
    ipfs::Wrapper::push_from(chain, app)
        .deploy(path.into(), Vec::new(), true)
        .get()
        .unwrap();
    id
}

fn list(chain: &Chain, app: AccountNumber, folder: &str, name: &str, category: &str) -> String {
    error!(Wrapper::push_from(chain, app).list(
        folder.into(),
        name.into(),
        "A list of things to do".into(),
        category.into()
    ))
}

fn row(chain: &Chain, app: AccountNumber) -> Option<Listing> {
    chain.open::<_, ListingTable>().get_index_pk().get(&app)
}

fn count(chain: &Chain, app: AccountNumber) -> u64 {
    chain
        .open::<_, CountTable>()
        .get_index_pk()
        .get(&app)
        .map_or(0, |row| row.added)
}

fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let session = user
        .map(|user| chain.login(user, STORE).unwrap())
        .unwrap_or_default();
    chain.graphql_auth(STORE, query, &session).unwrap()
}

fn names(chain: &Chain, arguments: &str) -> Vec<String> {
    let reply = ask(
        chain,
        None,
        &format!("query {{ apps{arguments} {{ edges {{ node {{ account }} }} }} }}"),
    );
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"]["apps"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| edge["node"]["account"].as_str().unwrap().to_string())
        .collect()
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
fn an_app_lists_itself_only_with_the_folder_it_deployed(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "nosite"]);
    let (todo, nosite) = (who[0], who[1]);

    // No site deployed: not listed.
    upload(
        &chain,
        nosite,
        "/thing-1",
        &[("psibase.json", b"{}"), ("site/index.html", b"<p>hi</p>")],
    );
    assert!(list(&chain, nosite, "/thing-1", "Thing", "tools").contains("you have no site"));

    let first = deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert!(list(&chain, todo, "/nothing", "To do", "productivity").contains("no such folder"));
    assert!(list(&chain, todo, "/site", "To do", "cooking").contains("not a category"));
    assert!(list(&chain, todo, "/site", "", "productivity").contains("name"));
    assert!(list(&chain, todo, "/site", &"x".repeat(41), "productivity").contains("name"));
    assert!(list(&chain, todo, "/site", "To\ndo", "productivity").contains("name"));

    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    let listed = row(&chain, todo).unwrap();
    assert_eq!(
        (
            listed.name.as_str(),
            listed.name_key.as_str(),
            listed.category,
            listed.folder_id.as_str()
        ),
        ("To do", "to do", 1, first.as_str())
    );
    assert_eq!(listed.published, listed.updated);

    // A new release: the same row, published as before, updated now.
    chain.start_block_after(Seconds::from_ticks(100).into());
    let second = deploy(&chain, todo, "/todo-2", "<p>two</p>", true);
    assert_ne!(first, second);
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    let again = row(&chain, todo).unwrap();
    assert_eq!(again.published, listed.published);
    assert!(
        again.updated >= listed.updated + 100,
        "{} {}",
        again.updated,
        listed.updated
    );
    assert_eq!(again.folder_id, second);

    // Listing the same thing again changes nothing.
    chain.start_block_after(Seconds::from_ticks(100).into());
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    assert_eq!(row(&chain, todo).unwrap(), again);

    // A folder that holds the listing only, for an app whose site was not
    // deployed from a folder: listed with the site the account has;
    // refused for an account with none.
    upload(&chain, todo, "/listing", &[("profile.json", b"{}")]);
    assert_eq!(
        error!(Wrapper::push_from(&chain, todo).list(
            "/listing".into(),
            "To do".into(),
            "".into(),
            "tools".into()
        )),
        ""
    );
    assert_eq!(
        (
            row(&chain, todo).unwrap().site_id,
            row(&chain, todo).unwrap().category
        ),
        (again.site_id.clone(), 4)
    );
    upload(&chain, nosite, "/listing", &[("profile.json", b"{}")]);
    assert!(error!(Wrapper::push_from(&chain, nosite).list(
        "/listing".into(),
        "Thing".into(),
        "".into(),
        "tools".into()
    ))
    .contains("you have no site"));

    // Only the app takes itself out; anyone's `refresh` leaves a true row.
    assert!(error!(Wrapper::push_from(&chain, nosite).unlist()).contains("not listed"));
    assert!(!Wrapper::push_from(&chain, nosite).refresh(todo).get()?);
    assert!(row(&chain, todo).is_some());
    Wrapper::push_from(&chain, todo).unlist().get()?;
    assert!(row(&chain, todo).is_none());
    Ok(())
}

/// THE FAULT THIS HOLDS OFF: an app that another package's scripts list
/// (Wallet, Files, Resources: listed by the store's package) was
/// listed by its whole site, so it was out of the store as soon as its own
/// package was installed again with other pages: nothing listed the new
/// site. Such an app is listed by a folder of its own INSIDE its site
/// (`/site/listing`), and the row is true while that folder is what it
/// was, whatever else of the site changed.
#[psibase::test_case(packages("AppStore"))]
fn an_app_listed_by_a_folder_inside_its_site_stays_listed_when_the_rest_of_the_site_changes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let wallet = apps(&chain, &["wallet"])[0];
    // (As a package's install leaves it: the files named as the site.)
    let site = |page: &'static [u8], icon: &'static [u8]| -> Vec<(&'static str, &'static [u8])> {
        vec![
            ("index.html", page),
            ("listing/profile.json", PROFILE.as_bytes()),
            ("listing/appstore/img/icon.svg", icon),
        ]
    };
    upload(&chain, wallet, "/site", &site(b"<p>one</p>", ICON));
    assert_eq!(list(&chain, wallet, "/site/listing", "Wallet", "money"), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["wallet"]);
    let listed_as = row(&chain, wallet).unwrap();

    // The package installed again, with another page and the same listing.
    upload(&chain, wallet, "/site", &site(b"<p>two</p>", ICON));
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["wallet"]);
    assert_eq!(
        chain.get_auth(STORE, "/listing/wallet/icon", "")?.status,
        200
    );
    assert_eq!(row(&chain, wallet).unwrap(), listed_as);

    // What stays: a listing that itself changed is not the one that was
    // listed, and is not shown until it is listed again.
    upload(&chain, wallet, "/site", &site(b"<p>two</p>", BAD_ICON));
    chain.finish_block();
    assert_eq!(names(&chain, ""), Vec::<String>::new());
    assert_eq!(list(&chain, wallet, "/site/listing", "Wallet", "money"), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["wallet"]);
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn a_listing_whose_site_is_gone_or_replaced_is_not_shown_and_anyone_may_remove_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "notes", "alice"]);
    let (todo, notes, alice) = (who[0], who[1], who[2]);
    deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    deploy(&chain, notes, "/notes-1", "<p>notes</p>", false);
    assert_eq!(list(&chain, notes, "/notes-1", "Notes", "tools"), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["notes", "todo"]);

    // The site is replaced by a deploy that did not list: the row is of
    // a site that is no longer the account's, so it is not shown.
    deploy(&chain, todo, "/todo-2", "<p>two</p>", true);
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["notes"]);
    assert_eq!(
        ask(&chain, None, r#"query { app(account: "todo") { about } }"#)["data"]["app"],
        serde_json::Value::Null
    );
    assert_eq!(chain.get_auth(STORE, "/listing/todo/icon", "")?.status, 404);
    // Listed again with what is deployed: shown again.
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["notes", "todo"]);

    // The site is removed: gone from the store at once, and anyone may remove the row.
    ipfs::Wrapper::push_from(&chain, notes)
        .unpin("/site".into())
        .get()?;
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["todo"]);
    assert!(row(&chain, notes).is_some());
    assert!(Wrapper::push_from(&chain, alice).refresh(notes).get()?);
    assert!(row(&chain, notes).is_none());
    assert!(!Wrapper::push_from(&chain, alice).refresh(notes).get()?);
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn an_account_adds_and_removes_apps_for_itself_and_each_app_is_counted(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "alice", "bob"]);
    let (todo, alice, bob) = (who[0], who[1], who[2]);
    assert!(error!(Wrapper::push_from(&chain, alice).add(todo)).contains("not in the store"));
    deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");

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
    assert_eq!(
        chain.open::<_, AddedTable>().get_index_pk().iter().count(),
        0
    );
    assert!(chain
        .open::<_, CountTable>()
        .get_index_pk()
        .get(&todo)
        .is_none());
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn pre_added_apps_are_everybodys_without_a_row_and_removing_one_hides_it_for_that_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "alice", "bob"]);
    let (todo, alice, bob) = (who[0], who[1], who[2]);
    let tokens = account!("tokens");
    // The package's own list.
    assert!(crate::pre_added(STORE).contains(&tokens));
    assert!(
        error!(Wrapper::push_from(&chain, alice).setPreAdded(vec![todo]))
            .contains("only the store's own account")
    );
    assert!(
        error!(Wrapper::push_from(&chain, STORE).setPreAdded(vec![todo, todo])).contains("once")
    );
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![tokens, todo])
        .get()?;

    assert!(crate::has_app(STORE, alice, todo) && crate::has_app(STORE, bob, todo));
    assert!(error!(Wrapper::push_from(&chain, alice).add(todo)).contains("already"));
    Wrapper::push_from(&chain, alice).remove(todo).get()?;
    assert!(!crate::has_app(STORE, alice, todo) && crate::has_app(STORE, bob, todo));
    assert_eq!(count(&chain, todo), 0);
    assert!(error!(Wrapper::push_from(&chain, alice).remove(todo)).contains("do not have"));

    assert_eq!(
        ask(&chain, Some(alice), "query { myApps }")["data"]["myApps"],
        serde_json::json!(["tokens"])
    );
    assert_eq!(
        ask(&chain, Some(bob), "query { myApps }")["data"]["myApps"],
        serde_json::json!(["tokens", "todo"])
    );
    assert!(
        ask(&chain, None, "query { myApps }")["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("sign in")
    );

    Wrapper::push_from(&chain, alice).add(todo).get()?;
    assert!(crate::has_app(STORE, alice, todo));
    assert_eq!(
        chain.open::<_, HiddenTable>().get_index_pk().iter().count(),
        0
    );
    Ok(())
}

const KEY_A: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004287c0e2e1f33b248fe570bd0ab98e4a96a7b3bfaae89b03c8813b8895522c7e14781871bc510acaa38cee61a9ace652c94c5b6871ab677360aee955658b9d4bd";
const KEY_B: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004a074a2fd08a774d196b7b925a96b182bb2407cb500d21d4305264510a5c3500c8d493b59cc862fb6718f518af07556dc2bb1a07ec4e5398fba0e38acf9ec8d11";

fn key(hex: &str) -> services::auth_sig::KeySpec {
    services::auth_sig::KeySpec::of(core::unhex(hex).unwrap().into())
}

#[psibase::test_case(packages("AppStore"))]
fn the_queries_give_cards_a_page_and_pictures_and_say_how_each_account_is_controlled(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use services::{accounts, auth_sig};
    let who = apps(
        &chain,
        &["todo", "tally", "bare", "robot", "locked", "owned", "alice"],
    );
    let (todo, tally, bare, robot, locked, owned, alice) =
        (who[0], who[1], who[2], who[3], who[4], who[5], who[6]);
    for (app, name, category, listing) in [
        (todo, "To do", "productivity", true),
        (tally, "Tally", "money", true),
        (bare, "Bare", "tools", false),
        (robot, "Robot", "tools", false),
        (locked, "Locked", "tools", false),
        (owned, "Owned", "games", false),
    ] {
        deploy(&chain, app, "/rel-1", &format!("<p>{name}</p>"), listing);
        assert_eq!(list(&chain, app, "/site", name, category), "");
    }
    profiles::Wrapper::push_from(&chain, todo)
        .setProfile("To Do Makers".into(), "".into())
        .get()?;
    // One key; two keys; no key; owned by another account.
    auth_sig::Wrapper::push_from(&chain, todo)
        .setKeys(key(KEY_A), key(KEY_A))
        .get()?;
    accounts::Wrapper::push_from(&chain, todo)
        .setAuthServ(auth_sig::SERVICE)
        .get()?;
    auth_sig::Wrapper::push_from(&chain, locked)
        .setKeys(key(KEY_A), key(KEY_B))
        .get()?;
    accounts::Wrapper::push_from(&chain, locked)
        .setAuthServ(auth_sig::SERVICE)
        .get()?;
    accounts::Wrapper::push_from(&chain, robot)
        .setAuthServ(account!("auth-none"))
        .get()?;
    services::auth_delegate::Wrapper::push_from(&chain, owned)
        .setOwner(alice)
        .get()?;
    accounts::Wrapper::push_from(&chain, owned)
        .setAuthServ(services::auth_delegate::SERVICE)
        .get()?;
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    chain.finish_block();

    // By name; by category; by the start of a name, whatever its case.
    assert_eq!(
        names(&chain, ""),
        ["bare", "locked", "owned", "robot", "tally", "todo"]
    );
    assert_eq!(
        names(&chain, r#"(category: "tools")"#),
        ["bare", "locked", "robot"]
    );
    assert_eq!(names(&chain, r#"(search: "T")"#), ["tally", "todo"]);
    assert_eq!(names(&chain, r#"(search: "to ")"#), ["todo"]);
    assert_eq!(names(&chain, r#"(search: "zz")"#), Vec::<String>::new());
    assert_eq!(
        names(&chain, r#"(category: "money", search: "ta")"#),
        ["tally"]
    );
    assert!(ask(
        &chain,
        None,
        r#"query { apps(category: "cooking") { hasNextPage } }"#
    )["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("not a category"));
    // In pages.
    let page = ask(
        &chain,
        None,
        "query { apps(first: 4) { edges { cursor } hasNextPage endCursor } }",
    );
    assert_eq!(
        (
            page["data"]["apps"]["hasNextPage"].as_bool(),
            page["data"]["apps"]["endCursor"].as_str()
        ),
        (Some(true), Some("robot"))
    );
    assert_eq!(
        names(&chain, r#"(first: 4, after: "robot")"#),
        ["tally", "todo"]
    );

    // How each account is controlled, from the chain.
    let controls = ask(
        &chain,
        None,
        "query { apps { edges { node { account control } } } }",
    );
    let controls: Vec<(String, String)> = controls["data"]["apps"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["node"]["account"].as_str().unwrap().to_string(),
                e["node"]["control"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let expected = [
        ("bare", "other"),
        ("locked", "lock"),
        ("owned", "other"),
        ("robot", "robot"),
        ("tally", "other"),
        ("todo", ""),
    ];
    assert_eq!(
        controls,
        expected.map(|(a, c)| (a.to_string(), c.to_string()))
    );

    // The page of a complete listing.
    let query = |account: &str| {
        format!(
            r#"query {{ app(account: "{account}") {{ card {{ name line category icon added preAdded }} developerName control {{ kind owner service }} about shots worksWith {{ account name reason }} source terms mine }} }}"#
        )
    };
    let page = ask(&chain, None, &query("todo"));
    assert!(page.get("errors").is_none(), "{page}");
    let app = &page["data"]["app"];
    assert_eq!(
        app["card"],
        serde_json::json!({ "name": "To do", "line": "A list of things to do", "category": "productivity", "icon": true, "added": 1, "preAdded": false })
    );
    assert_eq!(app["developerName"], "To Do Makers");
    assert_eq!(
        app["control"],
        serde_json::json!({ "kind": "", "owner": null, "service": "auth-sig" })
    );
    assert_eq!(app["about"], ABOUT);
    // Screenshots are numbered from 1 without a gap: 4 is not shown.
    assert_eq!(app["shots"], serde_json::json!([1, 2]));
    assert_eq!(
        app["worksWith"],
        serde_json::json!([{ "account": "tokens", "name": "", "reason": "it moves tokens" }, { "account": "other", "name": "", "reason": "" }])
    );
    // The source is an https link; the terms are the folder's own text, as text.
    assert_eq!(
        (app["source"].as_str(), app["terms"].as_str()),
        (Some("https://example.org/todo"), Some(TERMS))
    );
    // Whether the asker has it: only for the asker.
    assert_eq!(app["mine"], false);
    assert_eq!(
        ask(&chain, Some(alice), &query("todo"))["data"]["app"]["mine"],
        true
    );
    assert_eq!(
        ask(&chain, Some(tally), &query("todo"))["data"]["app"]["mine"],
        false
    );
    assert_eq!(
        ask(&chain, None, &query("owned"))["data"]["app"]["control"],
        serde_json::json!({ "kind": "other", "owner": "alice", "service": "auth-delg" })
    );

    // An app with no listing files shows what its row has.
    let app = &ask(&chain, None, &query("bare"))["data"]["app"];
    assert_eq!(
        (
            app["card"]["icon"].as_bool(),
            app["about"].as_str(),
            app["shots"].as_array().map(Vec::len),
            app["source"].as_str(),
            app["terms"].as_str()
        ),
        (Some(false), Some(""), Some(0), Some(""), Some(""))
    );
    assert_eq!(chain.get_auth(STORE, "/listing/bare/icon", "")?.status, 404);

    // The pictures: by the convention's names only, as pictures, sandboxed.
    let icon = chain.get_auth(STORE, "/listing/todo/icon", "")?;
    assert_eq!(
        (icon.status, icon.contentType.as_str(), &icon.body[..]),
        (200, "image/svg+xml", ICON)
    );
    let header = |reply: &HttpReply, name: &str| {
        reply
            .headers
            .iter()
            .find(|h| h.matches(name))
            .map(|h| h.value.to_string())
            .unwrap_or_default()
    };
    assert!(header(&icon, "Content-Security-Policy").starts_with("sandbox; default-src 'none'"));
    assert_eq!(header(&icon, "X-Content-Type-Options"), "nosniff");
    let shot = chain.get_auth(STORE, "/listing/todo/shot/2", "")?;
    assert_eq!(
        (shot.status, shot.contentType.as_str(), &shot.body[..]),
        (200, "image/jpeg", PNG)
    );
    // An icon that is not drawing only is not shown at all: the card has its letter.
    upload(
        &chain,
        tally,
        "/rel-2",
        &[
            ("site/index.html", b"<p>Tally</p>"),
            ("appstore/img/icon.svg", BAD_ICON),
            ("appstore/img/banner.svg", ICON),
        ],
    );
    ipfs::Wrapper::push_from(&chain, tally)
        .deploy("/rel-2".into(), Vec::new(), true)
        .get()?;
    assert_eq!(list(&chain, tally, "/site", "Tally", "money"), "");
    chain.finish_block();
    let cards = ask(
        &chain,
        None,
        r#"query { apps(search: "tally") { edges { node { icon banner } } } }"#,
    );
    assert_eq!(
        cards["data"]["apps"]["edges"][0]["node"],
        serde_json::json!({ "icon": false, "banner": true })
    );
    assert_eq!(
        chain.get_auth(STORE, "/listing/tally/icon", "")?.status,
        404
    );
    let banner = chain.get_auth(STORE, "/listing/tally/banner", "")?;
    assert_eq!(
        (banner.status, banner.contentType.as_str(), &banner.body[..]),
        (200, "image/svg+xml", ICON)
    );

    // The featured apps: the store's own list, and of it those that are listed.
    assert!(
        error!(Wrapper::push_from(&chain, alice).setFeatured(vec![todo]))
            .contains("only the store's own account")
    );
    Wrapper::push_from(&chain, STORE)
        .setFeatured(vec![tally, account!("nobody"), todo])
        .get()?;
    chain.finish_block();
    let featured = ask(&chain, None, "query { featured { account } }");
    assert_eq!(
        featured["data"]["featured"],
        serde_json::json!([{ "account": "tally" }, { "account": "todo" }])
    );

    for target in [
        "/listing/todo/shot/3",
        "/listing/todo/shot/4",
        "/listing/todo/shot/0",
        "/listing/todo/shot/01",
        "/listing/todo/shot/7",
        "/listing/todo/psibase.json",
        "/listing/todo/profile.json",
        "/listing/todo/terms-of-service.md",
        "/listing/todo/appstore/img/icon.svg",
        "/listing/todo/site/index.html",
        "/listing/todo/shot/1/x",
        "/listing/nobody/icon",
        "/listing/todo/../x",
    ] {
        assert_eq!(chain.get_auth(STORE, target, "")?.status, 404, "{target}");
    }
    Ok(())
}

// ---- A key type's signer module (gofractally/psibase#2554) ---------------

const SIGNER_A: &[u8] = b"\0asm\x01\0\0\0 the signer module of key type a";
const SIGNER_B: &[u8] = b"\0asm\x01\0\0\0 the signer module of key type b, which is another";
const VECTORS_A: &[u8] = br#"{"verifier":"keya","version":1,"vectors":[]}"#;
const VECTORS_B: &[u8] = br#"{"verifier":"keyb","version":1,"vectors":[{"name":"b"}]}"#;

/// `/listing/<app>/signer` is the file `signer.wasm` at the TOP of the
/// folder `<app>` listed, and of no other folder and no other account:
/// served as the pictures are (to anybody, tagged with the file's id,
/// `nosniff`), 404 where the folder has no such file and where the listing
/// is not true. The module ONLY: `/listing/<app>/signer-vectors` is no
/// address of the door, whether or not the folder has a
/// `signer-vectors.json`.
#[psibase::test_case(packages("AppStore"))]
fn a_key_types_signer_is_served_from_the_folder_it_listed_and_from_no_other_and_its_vectors_are_not(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["keya", "keyb", "plain", "big"]);
    let (keya, keyb, plain, big) = (who[0], who[1], who[2], who[3]);
    let release = |app: AccountNumber, path: &str, files: &[(&str, &[u8])]| {
        let mut all: Vec<(&str, &[u8])> = vec![
            ("site/index.html", b"<p>a key type</p>"),
            ("profile.json", PROFILE.as_bytes()),
        ];
        all.extend_from_slice(files);
        upload(&chain, app, path, &all);
        ipfs::Wrapper::push_from(&chain, app)
            .deploy(path.into(), Vec::new(), true)
            .get()
            .unwrap();
    };
    // keya: the module as it is, a vectors file beside it (which the store
    // does not serve), and files of the same names deeper in the folder,
    // which are not the listing's.
    release(
        keya,
        "/rel-1",
        &[
            ("signer.wasm", SIGNER_A),
            ("signer-vectors.json", VECTORS_A),
            ("site/signer.wasm", SIGNER_B),
            ("appstore/signer.wasm", SIGNER_B),
            ("appstore/signer-vectors.json", VECTORS_B),
        ],
    );
    // keyb: stored compressed, as a package's install stores a site.
    let packed_b = core::compress::compress(SIGNER_B, 9);
    let packed_vectors_b = core::compress::compress(VECTORS_B, 9);
    release(
        keyb,
        "/rel-1",
        &[
            ("signer.wasm.br", &packed_b),
            ("signer-vectors.json.br", &packed_vectors_b),
        ],
    );
    // plain: a listing with neither. big: a vectors file, and no module.
    release(plain, "/rel-1", &[("appstore/img/icon.svg", ICON)]);
    release(big, "/rel-1", &[("signer-vectors.json", VECTORS_A)]);
    for (app, name) in [
        (keya, "Key A"),
        (keyb, "Key B"),
        (plain, "Plain"),
        (big, "Big"),
    ] {
        assert_eq!(list(&chain, app, "/site", name, "network"), "");
    }
    chain.finish_block();

    let get = |target: &str, headers: &[(&str, &str)]| {
        chain
            .http(&HttpRequest {
                host: format!("{STORE}.psibase.io"),
                method: "GET".into(),
                target: target.into(),
                contentType: "".into(),
                body: Vec::new().into(),
                headers: headers
                    .iter()
                    .map(|(name, value)| HttpHeader::new(name, value))
                    .collect(),
            })
            .unwrap()
    };
    let header = |reply: &HttpReply, name: &str| {
        reply
            .headers
            .iter()
            .find(|h| h.matches(name))
            .map(|h| h.value.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    // The bytes of the folder's own file, as the kind the name says, to
    // somebody with no session: as the icon is.
    for (target, kind, bytes) in [
        ("/listing/keya/signer", "application/wasm", SIGNER_A),
        ("/listing/keyb/signer", "application/wasm", SIGNER_B),
    ] {
        let reply = get(target, &[]);
        assert_eq!(
            (reply.status, reply.contentType.as_str(), &reply.body[..]),
            (200, kind, bytes),
            "{target}"
        );
        assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff");
        assert_eq!(header(&reply, "Cache-Control"), "no-cache");
        assert!(
            header(&reply, "Content-Security-Policy").starts_with("sandbox; default-src 'none'")
        );
        // Tagged, and answered 304 to who has it: as the icon is.
        let tag = header(&reply, "ETag");
        assert!(
            tag.len() > 2 && tag.starts_with('"') && tag.ends_with('"'),
            "{tag}"
        );
        let same = get(target, &[("If-None-Match", &tag)]);
        assert_eq!((same.status, same.body.len()), (304, 0), "{target}");
        assert_eq!(header(&same, "ETag"), tag);
        let other = get(target, &[("If-None-Match", "\"0123\"")]);
        assert_eq!((other.status, &other.body[..]), (200, bytes), "{target}");
    }
    let icon = get("/listing/plain/icon", &[]);
    assert_eq!(icon.status, 200);
    assert_ne!(
        header(&get("/listing/keya/signer", &[]), "ETag"),
        header(&get("/listing/keyb/signer", &[]), "ETag")
    );

    // The vectors are not served: not where the folder has the file at its
    // top (as it is, or stored compressed), and not where it has none. The
    // answer is the one any name that is no address of the door gets.
    let nothing = get("/listing/keya/nothing", &[]);
    assert_eq!(nothing.status, 404);
    for target in [
        "/listing/keya/signer-vectors",
        "/listing/keyb/signer-vectors",
        "/listing/big/signer-vectors",
        "/listing/plain/signer-vectors",
    ] {
        let reply = get(target, &[]);
        assert_eq!(
            (reply.status, reply.contentType.as_str(), &reply.body[..]),
            (404, nothing.contentType.as_str(), &nothing.body[..]),
            "{target}"
        );
        assert_eq!(header(&reply, "ETag"), "", "{target}");
    }

    // No file, a name that is not the one exactly, a path through another
    // folder or another account: 404.
    for target in [
        "/listing/plain/signer",
        "/listing/big/signer",
        "/listing/nobody/signer",
        "/listing/keya/signer.wasm",
        "/listing/keya/signer-vectors.json",
        "/listing/keya/Signer",
        "/listing/keya/signers",
        "/listing/keya/signer/",
        "/listing/keya/signer/1",
        "/listing/keya/signer-vectors/x",
        "/listing/keya/site/signer.wasm",
        "/listing/keya/appstore/signer.wasm",
        "/listing/keya/../keyb/signer",
        "/listing/keya/%2e%2e/keyb/signer",
        "/listing/keya%2f..%2fkeyb/signer",
        "/listing/keya/..%2fkeyb%2fsigner",
        "/listing/keya/signer%2f..%2f..%2fkeyb%2fsigner",
        "/listing/keya/signer%00",
        "/listing//signer",
        "/listing/keya//signer",
        "/listing/signer",
    ] {
        assert_eq!(get(target, &[]).status, 404, "{target}");
    }
    // What follows `?` chooses nothing.
    let asked = get(
        "/listing/keya/signer?app=keyb&file=../keyb/signer.wasm",
        &[],
    );
    assert_eq!((asked.status, &asked.body[..]), (200, SIGNER_A));

    // A changed module is not served until its account lists again: the
    // listing is not true (STORE.md, "A row is shown only while it is true").
    release(
        keya,
        "/rel-2",
        &[
            ("signer.wasm", SIGNER_B),
            ("signer-vectors.json", VECTORS_B),
        ],
    );
    chain.finish_block();
    assert_eq!(get("/listing/keya/signer", &[]).status, 404);
    assert_eq!(get("/listing/keya/signer-vectors", &[]).status, 404);
    assert_eq!(list(&chain, keya, "/site", "Key A", "network"), "");
    chain.finish_block();
    let again = get("/listing/keya/signer", &[]);
    assert_eq!((again.status, &again.body[..]), (200, SIGNER_B));
    Ok(())
}

/// THE BOUND OF A SIGNER MODULE is one chunk of the file store, 1 MiB:
/// as the file is stored, and as the module it is once decompressed. A
/// module of exactly that is served; one byte more is answered 404, as an
/// icon over its bound is: whether the file itself is that large (it is
/// then two chunks) or it is stored small and decompresses to that.
#[psibase::test_case(packages("AppStore"))]
fn a_signer_module_is_served_up_to_one_mebibyte_and_not_a_byte_over(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const MOST: usize = 1024 * 1024;
    assert_eq!(MOST, CHUNK);
    let at = vec![0x5a_u8; MOST];
    let over = vec![0x5a_u8; MOST + 1];
    let packed_at = core::compress::compress(&at, 9);
    let packed_over = core::compress::compress(&over, 9);
    assert!(packed_at.len() < MOST && packed_over.len() < MOST);

    let who = apps(&chain, &["exact", "more", "pexact", "pmore"]);
    let cases: [(AccountNumber, &str, &[u8], Option<&[u8]>); 4] = [
        (who[0], "signer.wasm", &at, Some(&at)),
        (who[1], "signer.wasm", &over, None),
        (who[2], "signer.wasm.br", &packed_at, Some(&at)),
        (who[3], "signer.wasm.br", &packed_over, None),
    ];
    for (app, name, stored, _) in cases {
        upload(
            &chain,
            app,
            "/rel-1",
            &[
                ("site/index.html", b"<p>a key type</p>"),
                ("profile.json", PROFILE.as_bytes()),
                ("appstore/img/icon.svg", ICON),
                (name, stored),
            ],
        );
        ipfs::Wrapper::push_from(&chain, app)
            .deploy("/rel-1".into(), Vec::new(), true)
            .get()
            .unwrap();
        assert_eq!(list(&chain, app, "/site", "A key type", "network"), "");
    }
    chain.finish_block();

    for (app, _, _, served) in cases {
        let signer = chain.get_auth(STORE, &format!("/listing/{app}/signer"), "")?;
        match served {
            Some(bytes) => {
                assert_eq!(
                    (signer.status, signer.contentType.as_str()),
                    (200, "application/wasm"),
                    "{app}"
                );
                assert!(&signer.body[..] == bytes, "{app}: not the module stored");
            }
            None => {
                assert_eq!(
                    (signer.status, &signer.body[..]),
                    (404, &b"Not found"[..]),
                    "{app}"
                );
                assert!(!signer.headers.iter().any(|h| h.matches("ETag")), "{app}");
            }
        }
        // (The listing is true and the rest of it is served: only the
        // module is refused.)
        assert_eq!(
            chain
                .get_auth(STORE, &format!("/listing/{app}/icon"), "")?
                .status,
            200,
            "{app}"
        );
    }
    Ok(())
}

// ---- Ratings and reviews -------------------------------------------------

/// What the store said when it refused: its own words, with nothing of the
/// chain's around them (no service name stands before a refusal); "" if it
/// did not refuse.
fn said(error: String) -> String {
    assert!(
        !error.contains("aborted with message"),
        "a refusal is the service's words alone: {error}"
    );
    error
}

fn review(chain: &Chain, who: AccountNumber, app: AccountNumber, stars: u8, text: &str) -> String {
    said(error!(Wrapper::push_from(chain, who).review(
        app,
        stars,
        text.into()
    )))
}

fn remove_review(chain: &Chain, who: AccountNumber, app: AccountNumber) -> String {
    said(error!(Wrapper::push_from(chain, who).removeReview(app)))
}

fn rating(chain: &Chain, app: AccountNumber) -> Option<Rating> {
    chain.open::<_, RatingTable>().get_index_pk().get(&app)
}

/// (how many reviews, all their stars together), as the store keeps them.
fn rated(chain: &Chain, app: AccountNumber) -> (u64, u64) {
    rating(chain, app).map_or((0, 0), |row| (row.reviews(), row.sum()))
}

fn review_row(chain: &Chain, app: AccountNumber, who: AccountNumber) -> Option<Review> {
    chain
        .open::<_, ReviewTable>()
        .get_index_pk()
        .get(&(app, who))
}

/// A listed app, with a site.
fn listed(chain: &Chain, app: AccountNumber, name: &str) {
    deploy(chain, app, "/rel-1", &format!("<p>{name}</p>"), false);
    assert_eq!(list(chain, app, "/site", name, "tools"), "");
}

#[psibase::test_case(packages("AppStore"))]
fn only_an_account_that_has_the_app_reviews_it_once_and_replaces_or_removes_its_own(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "alice", "bob", "carol"]);
    let (todo, alice, bob, carol) = (who[0], who[1], who[2], who[3]);
    listed(&chain, todo, "To do");

    // Must have added.
    assert_eq!(review(&chain, alice, todo, 5, "Good"), crate::ADD_TO_REVIEW);
    assert!(review_row(&chain, todo, alice).is_none() && rating(&chain, todo).is_none());
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    Wrapper::push_from(&chain, bob).add(todo).get()?;

    // 1 to 5 stars; plain text within its bound.
    assert_eq!(
        review(&chain, alice, todo, 0, ""),
        "A rating is 1 to 5 stars"
    );
    assert_eq!(
        review(&chain, alice, todo, 6, ""),
        "A rating is 1 to 5 stars"
    );
    assert_eq!(
        review(&chain, alice, todo, 5, &"x".repeat(1001)),
        "A review is at most 1,000 characters"
    );
    for bad in [
        "bell\u{7}",
        "tab\there",
        "nul\u{0}",
        "esc\u{1b}[31m",
        "over\u{202E}ride",
        "embed\u{202A}",
        "isolate\u{2066}x\u{2069}",
        "carriage\rreturn",
        " space first",
        "space last ",
    ] {
        assert!(
            review(&chain, alice, todo, 5, bad).starts_with("A review "),
            "{bad:?}"
        );
    }
    assert!(rating(&chain, todo).is_none());
    // The bound is in characters, not bytes; lines may be broken; no words at all is a rating.
    assert_eq!(review(&chain, alice, todo, 4, &"é".repeat(1000)), "");
    assert_eq!(
        review(&chain, alice, todo, 4, "Two\nlines <b>and</b> @bob"),
        ""
    );
    assert_eq!(review(&chain, bob, todo, 2, ""), "");
    assert_eq!(rated(&chain, todo), (2, 6));
    assert_eq!(
        review_row(&chain, todo, alice).unwrap().text,
        "Two\nlines <b>and</b> @bob"
    );

    // One for each account: again REPLACES it, and the count and the sum follow.
    chain.start_block_after(Seconds::from_ticks(50).into());
    let first = review_row(&chain, todo, alice).unwrap();
    assert_eq!(review(&chain, alice, todo, 1, "Changed my mind"), "");
    let second = review_row(&chain, todo, alice).unwrap();
    assert_eq!((second.stars, second.text.as_str()), (1, "Changed my mind"));
    assert!(second.time >= first.time + 50);
    assert_eq!(rated(&chain, todo), (2, 3));
    assert_eq!(rating(&chain, todo).unwrap().bars(), [1, 1, 0, 0, 0]);
    assert_eq!(
        chain.open::<_, ReviewTable>().get_index_pk().iter().count(),
        2
    );

    // Nobody but the author removes a review: not the developer, not the store, not another account.
    for other in [todo, STORE, carol, bob] {
        let _ = Wrapper::push_from(&chain, other).removeReview(todo);
        assert!(
            review_row(&chain, todo, alice).is_some(),
            "{other} removed alice's review"
        );
    }
    assert_eq!(remove_review(&chain, todo, todo), crate::NO_REVIEW);
    // (bob's own went with his own call, above.)
    assert!(review_row(&chain, todo, bob).is_none());
    assert_eq!(rated(&chain, todo), (1, 1));

    // Removed from the dock: the review stays and shows; it cannot be edited until the app is added again.
    Wrapper::push_from(&chain, alice).remove(todo).get()?;
    assert_eq!(review_row(&chain, todo, alice).unwrap(), second);
    assert_eq!(
        review(&chain, alice, todo, 5, "Better now"),
        crate::ADD_TO_REVIEW
    );
    assert_eq!(review_row(&chain, todo, alice).unwrap(), second);
    assert_eq!(rated(&chain, todo), (1, 1));
    chain.finish_block();
    let shown = ask(
        &chain,
        None,
        r#"query { reviews(app: "todo") { reviews { account stars text } } rating(app: "todo") { reviews average } }"#,
    );
    assert_eq!(
        shown["data"]["reviews"]["reviews"],
        serde_json::json!([{ "account": "alice", "stars": 1, "text": "Changed my mind" }])
    );
    assert_eq!(
        shown["data"]["rating"],
        serde_json::json!({ "reviews": 1, "average": "1.0" })
    );
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    assert_eq!(review(&chain, alice, todo, 5, "Better now"), "");
    assert_eq!(rated(&chain, todo), (1, 5));

    // The author removes its own, having the app or not; the last one takes the rating's row with it.
    Wrapper::push_from(&chain, alice).remove(todo).get()?;
    assert_eq!(remove_review(&chain, alice, todo), "");
    assert!(review_row(&chain, todo, alice).is_none() && rating(&chain, todo).is_none());
    assert_eq!(remove_review(&chain, alice, todo), crate::NO_REVIEW);

    // A pre-added app is everybody's: anybody reviews it, unless they removed it.
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![todo])
        .get()?;
    assert_eq!(review(&chain, carol, todo, 3, "It came with the dock"), "");
    Wrapper::push_from(&chain, carol).remove(todo).get()?;
    assert_eq!(review(&chain, carol, todo, 4, "x"), crate::ADD_TO_REVIEW);
    assert_eq!(rated(&chain, todo), (1, 3));
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn the_counters_are_what_the_reviews_are_after_any_sequence(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use std::collections::BTreeMap;
    let who = apps(&chain, &["appa", "appb", "appc", "ua", "ub", "uc", "ud"]);
    let (the_apps, users) = (&who[..3], &who[3..]);
    for app in the_apps {
        listed(&chain, *app, &format!("App {app}"));
    }
    // One of the three is pre-added.
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![the_apps[2]])
        .get()?;

    // What the store should hold, kept here: who has what, and each review's stars.
    let mut has: BTreeMap<(AccountNumber, AccountNumber), bool> = BTreeMap::new();
    let mut model: BTreeMap<(AccountNumber, AccountNumber), u8> = BTreeMap::new();
    for app in the_apps {
        for user in users {
            has.insert((*app, *user), *app == the_apps[2]);
        }
    }
    let mut seed: u64 = 0x2485_2485;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    let (mut posted, mut replaced, mut removed, mut refused) = (0, 0, 0, 0);
    for step in 0..300 {
        let app = the_apps[next(3) as usize];
        let user = users[next(4) as usize];
        let key = (app, user);
        match next(12) {
            0..=2 => {
                let failed = !error!(Wrapper::push_from(&chain, user).add(app)).is_empty();
                assert_eq!(failed, has[&key], "step {step}: add");
                has.insert(key, true);
            }
            3 => {
                let failed = !error!(Wrapper::push_from(&chain, user).remove(app)).is_empty();
                assert_eq!(failed, !has[&key], "step {step}: remove");
                has.insert(key, false);
            }
            4..=6 => {
                let failed = !error!(Wrapper::push_from(&chain, user).removeReview(app)).is_empty();
                assert_eq!(
                    failed,
                    !model.contains_key(&key),
                    "step {step}: removeReview"
                );
                if model.remove(&key).is_some() {
                    removed += 1;
                }
            }
            _ => {
                let stars = 1 + next(5) as u8;
                let said = review(
                    &chain,
                    user,
                    app,
                    stars,
                    if stars > 3 { "fine" } else { "" },
                );
                if has[&key] {
                    assert_eq!(said, "", "step {step}: review");
                    if model.insert(key, stars).is_some() {
                        replaced += 1;
                    } else {
                        posted += 1;
                    }
                } else {
                    assert_eq!(said, crate::ADD_TO_REVIEW, "step {step}");
                    refused += 1;
                }
            }
        }
        // After every step: the rows are the model, and each app's counters are a recomputation from the rows.
        let rows: Vec<Review> = chain
            .open::<_, ReviewTable>()
            .get_index_pk()
            .iter()
            .collect();
        assert_eq!(
            rows.iter()
                .map(|row| ((row.app, row.account), row.stars))
                .collect::<BTreeMap<_, _>>(),
            model,
            "step {step}"
        );
        for app in the_apps {
            let mut bars = [0u32; 5];
            for row in rows.iter().filter(|row| row.app == *app) {
                bars[row.stars as usize - 1] += 1;
            }
            match rating(&chain, *app) {
                Some(row) => {
                    assert_eq!(row.bars(), bars, "step {step}: {app}");
                    assert!(
                        row.reviews() > 0,
                        "step {step}: an empty rating row was kept"
                    );
                    assert_eq!(
                        row.sum(),
                        rows.iter()
                            .filter(|r| r.app == *app)
                            .map(|r| r.stars as u64)
                            .sum::<u64>()
                    );
                }
                None => assert_eq!(bars, [0; 5], "step {step}: {app} has reviews and no rating"),
            }
        }
    }
    // The sequence did all four things, many times.
    assert!(
        posted > 15 && replaced > 15 && removed > 15 && refused > 15,
        "{posted} {replaced} {removed} {refused}"
    );
    Ok(())
}

#[test]
fn an_average_is_exact_to_the_nearest_tenth_and_a_counter_never_goes_below_zero() {
    let app = account!("todo");
    let mut row = Rating::of(app);
    assert_eq!((row.reviews(), row.sum(), row.tenths()), (0, 0, 0));
    assert!(row.discount(3).is_err());
    assert_eq!(row, Rating::of(app));
    for stars in [5, 5, 4] {
        row.count(stars);
    }
    // 14 / 3 = 4.67: 4.7.
    assert_eq!((row.reviews(), row.sum(), row.tenths()), (3, 14, 47));
    row.count(1);
    // 15 / 4 = 3.75: 3.8.
    assert_eq!(row.tenths(), 38);
    row.discount(1).unwrap();
    assert!(row.discount(1).is_err() && row.discount(2).is_err());
    assert_eq!(row.bars(), [0, 0, 0, 1, 2]);
    // Large counts: no rounding drift, no overflow.
    let big = Rating {
        app,
        one: u32::MAX,
        two: 0,
        three: 0,
        four: 0,
        five: u32::MAX,
    };
    assert_eq!(
        (big.reviews(), big.sum(), big.tenths()),
        (2 * u32::MAX as u64, 6 * u32::MAX as u64, 30)
    );
}

#[test]
fn a_review_is_plain_text() {
    use crate::{review_text_ok, review_text_typed};
    assert!(
        review_text_ok("").is_ok()
            && review_text_ok("Fine.\n\nReally: <b>fine</b> & @bob 👍").is_ok()
    );
    assert!(
        review_text_ok(&"👍".repeat(1000)).is_ok() && review_text_ok(&"👍".repeat(1001)).is_err()
    );
    for c in [
        '\u{0}', '\u{8}', '\t', '\r', '\u{1b}', '\u{7f}', '\u{85}', '\u{202A}', '\u{202B}',
        '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ] {
        assert!(review_text_ok(&format!("a{c}b")).is_err(), "{c:?}");
    }
    assert_eq!(
        review_text_typed("  one\r\ntwo\rthree \n"),
        "one\ntwo\nthree"
    );
    assert!(review_text_ok(&review_text_typed("  one\r\ntwo\rthree \n")).is_ok());
}

#[psibase::test_case(packages("AppStore"))]
fn the_queries_give_a_rating_the_reviews_newest_first_and_the_askers_own(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "quiet", "alice", "bob", "carol", "dave"]);
    let (todo, quiet, alice, bob, carol, dave) = (who[0], who[1], who[2], who[3], who[4], who[5]);
    listed(&chain, todo, "To do");
    listed(&chain, quiet, "Quiet");
    profiles::Wrapper::push_from(&chain, bob)
        .setProfile("Bob B.".into(), "".into())
        .get()?;
    let hostile =
        "<script>alert(1)</script> <img src=x onerror=alert(2)> [x](javascript:alert(3)) @alice";
    for (i, (user, stars, text)) in [
        (alice, 5, "Lovely"),
        (bob, 4, hostile),
        (carol, 4, ""),
        (dave, 2, "Not for me"),
    ]
    .into_iter()
    .enumerate()
    {
        Wrapper::push_from(&chain, user).add(todo).get()?;
        chain.start_block_after(Seconds::from_ticks(10 * (i as i64 + 1)).into());
        assert_eq!(review(&chain, user, todo, stars, text), "");
    }
    // carol leaves: her review still shows.
    Wrapper::push_from(&chain, carol).remove(todo).get()?;
    chain.finish_block();

    // The summary: the count, the average to one decimal (15 / 4 = 3.75: 3.8), five bars from 5 stars down.
    let summary = ask(
        &chain,
        None,
        r#"query { rating(app: "todo") { reviews tenths average bars } }"#,
    );
    assert_eq!(
        summary["data"]["rating"],
        serde_json::json!({ "reviews": 4, "tenths": 38, "average": "3.8", "bars": [1, 2, 0, 1, 0] })
    );
    let none = ask(
        &chain,
        None,
        r#"query { rating(app: "quiet") { reviews tenths average bars } }"#,
    );
    assert_eq!(
        none["data"]["rating"],
        serde_json::json!({ "reviews": 0, "tenths": 0, "average": "", "bars": [0, 0, 0, 0, 0] })
    );

    // On the cards, with no further request.
    let cards = ask(
        &chain,
        None,
        "query { apps { edges { node { account reviews rating } } } }",
    );
    assert_eq!(
        cards["data"]["apps"]["edges"],
        serde_json::json!([{ "node": { "account": "quiet", "reviews": 0, "rating": 0 } }, { "node": { "account": "todo", "reviews": 4, "rating": 38 } }])
    );

    // Newest first, in pages; a visitor reads them; the text is the text it is; the Profile name where there is one.
    let page = |arguments: &str| {
        ask(&chain, None, &format!(r#"query {{ reviews(app: "todo"{arguments}) {{ reviews {{ account name stars time text }} hasNextPage endCursor }} }}"#))["data"]["reviews"].clone()
    };
    let all = page("");
    let order: Vec<&str> = all["reviews"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["account"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["dave", "carol", "bob", "alice"]);
    assert_eq!(all["hasNextPage"], false);
    assert_eq!(
        (
            all["reviews"][2]["name"].as_str(),
            all["reviews"][2]["text"].as_str(),
            all["reviews"][2]["stars"].as_u64()
        ),
        (Some("Bob B."), Some(hostile), Some(4))
    );
    assert_eq!(all["reviews"][0]["name"], "");
    let first = page(", first: 3");
    assert_eq!(
        (
            first["reviews"].as_array().unwrap().len(),
            first["hasNextPage"].as_bool(),
            first["endCursor"].as_str()
        ),
        (3, Some(true), Some("bob"))
    );
    let rest = page(r#", first: 3, after: "bob""#);
    assert_eq!(
        (
            rest["reviews"].as_array().unwrap().len(),
            rest["reviews"][0]["account"].as_str(),
            rest["hasNextPage"].as_bool()
        ),
        (1, Some("alice"), Some(false))
    );
    // Never more than 20, whatever is asked.
    assert_eq!(r_appstore::MAX_REVIEWS, 20);
    assert_eq!(
        page(", first: 1000")["reviews"].as_array().unwrap().len(),
        4
    );
    assert!(ask(
        &chain,
        None,
        r#"query { reviews(app: "todo", after: "nobody") { hasNextPage } }"#
    )["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("start again"));

    // The asker's own: on the app's page and by itself; nobody's for a visitor.
    let mine = |user: Option<AccountNumber>| {
        ask(&chain, user, r#"query { myReview(app: "todo") { account stars text } app(account: "todo") { mine myReview { stars text } rating { reviews average } card { reviews rating } } }"#)["data"].clone()
    };
    let dave_sees = mine(Some(dave));
    assert_eq!(
        dave_sees["myReview"],
        serde_json::json!({ "account": "dave", "stars": 2, "text": "Not for me" })
    );
    assert_eq!(
        dave_sees["app"],
        serde_json::json!({ "mine": true, "myReview": { "stars": 2, "text": "Not for me" }, "rating": { "reviews": 4, "average": "3.8" }, "card": { "reviews": 4, "rating": 38 } })
    );
    // carol no longer has the app, and still has her review.
    let carol_sees = mine(Some(carol));
    assert_eq!(
        (
            carol_sees["app"]["mine"].as_bool(),
            carol_sees["app"]["myReview"]["stars"].as_u64()
        ),
        (Some(false), Some(4))
    );
    let visitor = mine(None);
    assert_eq!(
        (
            visitor["myReview"].clone(),
            visitor["app"]["myReview"].clone()
        ),
        (serde_json::Value::Null, serde_json::Value::Null)
    );
    assert_eq!(mine(Some(quiet))["myReview"], serde_json::Value::Null);
    Ok(())
}

// ---- Installing the package again ----------------------------------------

#[psibase::test_case(packages("AppStore"))]
fn installing_the_store_again_keeps_the_networks_list_the_listings_what_was_added_and_the_reviews(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "pkgapp", "alice"]);
    let (todo, pkgapp, alice) = (who[0], who[1], who[2]);
    let tokens = account!("tokens");
    // An app deployed as a folder, and an app installed as a package: its listing is a folder of its own.
    deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    deploy(&chain, pkgapp, "/pkg-1", "<p>package, version 1</p>", false);
    upload(
        &chain,
        pkgapp,
        "/listing",
        &[
            ("profile.json", PROFILE.as_bytes()),
            ("appstore/img/icon.svg", ICON),
        ],
    );
    assert_eq!(list(&chain, pkgapp, "/listing", "Packaged", "tools"), "");
    // The network sets its own lists; a person adds and reviews.
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![tokens, pkgapp])
        .get()?;
    Wrapper::push_from(&chain, STORE)
        .setFeatured(vec![todo])
        .get()?;
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    assert_eq!(review(&chain, alice, todo, 5, "Lovely"), "");
    assert_eq!(review(&chain, alice, pkgapp, 3, ""), "");
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["pkgapp", "todo"]);

    // WHAT INSTALLING THE PACKAGE AGAIN SENDS: its postinstall, as the store's account.
    let package_list: Vec<AccountNumber> = [
        "tokens", "ipfs", "appstore", "profiles", "vserver", "contacts", "favor", "invite",
    ]
    .iter()
    .map(|name| AccountNumber::from_exact(name).unwrap())
    .collect();
    Wrapper::push_from(&chain, STORE)
        .initPreAdded(package_list.clone())
        .get()?;
    assert_eq!(
        crate::pre_added(STORE),
        [tokens, pkgapp],
        "installing again replaced the network's pre-added list"
    );
    assert!(
        error!(Wrapper::push_from(&chain, alice).initPreAdded(package_list.clone()))
            .contains("only the store's own account")
    );

    // AND A LISTED APP'S PACKAGE IS INSTALLED AGAIN: its site is a new folder, its listing is the folder it was.
    deploy(&chain, pkgapp, "/pkg-2", "<p>package, version 2</p>", false);
    chain.finish_block();
    assert_eq!(
        names(&chain, ""),
        ["pkgapp", "todo"],
        "a listing kept in its own folder went with the app's new site"
    );
    assert_eq!(
        chain.get_auth(STORE, "/listing/pkgapp/icon", "")?.status,
        200
    );
    assert!(!Wrapper::push_from(&chain, alice).refresh(pkgapp).get()?);

    // Everything is still there.
    assert!(row(&chain, todo).is_some() && row(&chain, pkgapp).is_some());
    assert!(crate::has_app(STORE, alice, todo) && crate::has_app(STORE, alice, pkgapp));
    assert_eq!(
        (
            count(&chain, todo),
            rated(&chain, todo),
            rated(&chain, pkgapp)
        ),
        (1, (1, 5), (1, 3))
    );
    assert_eq!(review_row(&chain, todo, alice).unwrap().text, "Lovely");
    let featured = ask(
        &chain,
        None,
        "query { featured { account reviews rating } }",
    );
    assert_eq!(
        featured["data"]["featured"],
        serde_json::json!([{ "account": "todo", "reviews": 1, "rating": 50 }])
    );

    // A listing folder that is gone, or an account with no site, is still not shown.
    ipfs::Wrapper::push_from(&chain, pkgapp)
        .unpin("/listing".into())
        .get()?;
    chain.finish_block();
    assert_eq!(names(&chain, ""), ["todo"]);
    assert!(Wrapper::push_from(&chain, alice).refresh(pkgapp).get()?);

    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn the_first_install_sets_the_packages_own_pre_added_list(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let names: Vec<String> = crate::pre_added(STORE)
        .iter()
        .map(|app| app.to_string())
        .collect();
    assert_eq!(
        names,
        ["tokens", "ipfs", "appstore", "profiles", "vserver", "contacts", "favor", "invite"]
    );
    Ok(())
}

/// The block the chain is building: the one an action pushed now is in.
fn building(chain: &Chain) -> u64 {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
        .current
        .blockNum as u64
}

/// `myAppsStamp(account)`: the number of the block in which the list the
/// account sees last changed: by its own act (it added an app, removed one,
/// hid a pre-added one or took it back) or because the apps everybody has
/// were set anew (`setPreAdded`). Anybody WHO IS SIGNED IN may ask, of any
/// account (nobody is refused: the store is a public app, and when an
/// account changed its apps is not for somebody who is no account): a
/// block number says nothing of WHICH apps (a hash
/// of the list would let anybody test a guess of it). A page that kept the
/// list asks this one number to know whether what it kept is still so
/// (gofractally/psibase#2315). Answered from the events the changes emit
/// already: no row is kept for it.
#[psibase::test_case(packages("AppStore"))]
fn anybody_reads_the_block_of_an_accounts_last_change_to_its_apps_and_nothing_else_of_them(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "alice", "bob"]);
    let (todo, alice, bob) = (who[0], who[1], who[2]);
    let tokens = account!("tokens");
    deploy(&chain, todo, "/todo-1", "<p>one</p>", true);
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    chain.finish_block();

    // With the account's own session and with somebody else's: the same. With NO session: refused, in words.
    let stamp = |of: &str| {
        let query = format!("query {{ myAppsStamp(account: \"{of}\") }}");
        let reply = ask(&chain, Some(alice), &query);
        assert!(reply.get("errors").is_none(), "{reply}");
        let got = reply["data"]["myAppsStamp"].as_u64().unwrap();
        assert_eq!(
            ask(&chain, Some(bob), &query)["data"]["myAppsStamp"].as_u64(),
            Some(got)
        );
        let nobody = ask(&chain, None, &query);
        assert!(
            nobody["errors"][0]["message"]
                .as_str()
                .is_some_and(|said| said.contains("sign in"))
                && nobody["data"]["myAppsStamp"].is_null(),
            "{of}, asked by nobody: {nobody}"
        );
        got
    };
    // An account that never changed its apps, and one that is not there:
    // the block the pre-added apps, which are everybody's with no row, were
    // last set in (here, by the package).
    let base = stamp("nobody");
    assert_eq!((stamp("alice"), stamp("bob")), (base, base));

    // Adding: the block the add is in.
    chain.start_block();
    let added = building(&chain);
    assert!(added > base);
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    chain.finish_block();
    assert!(added > 0);
    assert_eq!(stamp("alice"), added);
    // Blocks that go by change nothing, nor does another account's change.
    chain.start_block();
    chain.start_block();
    let bobs = building(&chain);
    Wrapper::push_from(&chain, bob).add(todo).get()?;
    chain.finish_block();
    assert!(bobs > added);
    assert_eq!((stamp("alice"), stamp("bob")), (added, bobs));
    // A refused change is none.
    chain.start_block();
    assert!(error!(Wrapper::push_from(&chain, alice).add(todo)).contains("already"));
    chain.finish_block();
    assert_eq!(stamp("alice"), added);

    // Removing what it added.
    chain.start_block();
    let removed = building(&chain);
    Wrapper::push_from(&chain, alice).remove(todo).get()?;
    chain.finish_block();
    assert!(removed > bobs);
    assert_eq!((stamp("alice"), stamp("bob")), (removed, bobs));

    // Hiding a pre-added app, and taking it back.
    chain.start_block();
    let hidden = building(&chain);
    Wrapper::push_from(&chain, alice).remove(tokens).get()?;
    chain.finish_block();
    assert!(hidden > removed);
    assert_eq!(stamp("alice"), hidden);
    chain.start_block();
    let shown = building(&chain);
    Wrapper::push_from(&chain, alice).add(tokens).get()?;
    chain.finish_block();
    assert!(shown > hidden);
    assert_eq!((stamp("alice"), stamp("bob")), (shown, bobs));

    // A name that is no account name is refused in words.
    assert!(ask(
        &chain,
        Some(alice),
        "query { myAppsStamp(account: \"Not A Name\") }"
    )["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("account"));
    // The list itself is still the account's own.
    assert!(
        ask(&chain, None, "query { myApps }")["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("sign in")
    );
    assert_eq!(
        ask(&chain, Some(alice), "query { myApps }")["data"]["myApps"],
        serde_json::json!([
            "tokens", "ipfs", "appstore", "profiles", "vserver", "contacts", "favor", "invite"
        ])
    );

    // THE APPS EVERYBODY HAS CHANGE: every account's list did, with no act
    // of its own, and every account's stamp says so.
    chain.start_block();
    let set = building(&chain);
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![tokens, todo])
        .get()?;
    chain.finish_block();
    assert!(set > shown);
    assert_eq!(
        (stamp("alice"), stamp("bob"), stamp("nobody")),
        (set, set, set)
    );
    // The same apps set again are no change.
    chain.start_block();
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![tokens, todo])
        .get()?;
    chain.finish_block();
    assert_eq!((stamp("alice"), stamp("bob")), (set, set));
    // And an account's own change after that is still its own alone.
    chain.start_block();
    let hid = building(&chain);
    Wrapper::push_from(&chain, bob).remove(tokens).get()?;
    chain.finish_block();
    assert!(hid > set);
    assert_eq!((stamp("alice"), stamp("bob")), (set, hid));
    Ok(())
}

/// The store's pql schema is tagged with the code that wrote it, and a
/// browser that kept it is told "still that one" with no body (psibase
/// `serve_pql`, gofractally/psibase#2315; Contacts' tests have the whole
/// of it, and are not among the tests a landing runs).
#[psibase::test_case(packages("AppStore"))]
fn the_stores_schema_is_tagged_with_its_code_and_answered_304_to_who_kept_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ask = |headers: &[(&str, &str)]| {
        chain
            .http(&HttpRequest {
                host: format!("{STORE}.psibase.io"),
                method: "GET".into(),
                target: "/pql-schema".into(),
                contentType: "".into(),
                body: Vec::new().into(),
                headers: headers
                    .iter()
                    .map(|(name, value)| HttpHeader::new(name, value))
                    .collect(),
            })
            .unwrap()
    };
    let header = |reply: &HttpReply, name: &str| {
        reply
            .headers
            .iter()
            .find(|h| h.matches(name))
            .map(|h| h.value.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    // The code of the service that answers the store's queries.
    let server = AccountNumber::from_exact("appstore+1").unwrap();
    let code = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(server))
        .unwrap()
        .unwrap()
        .codeHash;
    let tag = format!(
        "\"{}\"",
        code.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let schema = ask(&[]);
    assert_eq!(schema.status, 200);
    assert!(!schema.body.is_empty());
    assert_eq!(header(&schema, "ETag"), tag);
    assert_eq!(header(&schema, "Cache-Control"), "no-cache");
    let same = ask(&[("If-None-Match", &tag)]);
    assert_eq!((same.status, same.body.len()), (304, 0));
    assert_eq!(header(&same, "ETag"), tag);
    let other = ask(&[("If-None-Match", "\"0123\"")]);
    assert_eq!((other.status, &other.body), (200, &schema.body));
    Ok(())
}

/// THE STORE IS A PUBLIC APP, AND SAYS NOTHING OF A PERSON TO NOBODY. On a
/// node that answers only requests somebody answers for (the identity
/// gate), a visitor with no session and no billing identity is still
/// given the store's page, its schema, the categories, the list, one
/// app's page and a listing's icon: the package's install makes the
/// store's host public (`http.setPublic`). The http service's "public" is
/// the whole host or none of it, so what is a person's is refused HERE, by
/// the store's own queries: the asker's apps (`myApps`, `myCards`) are an
/// error in words, and an app's page says `mine: false` and no review of
/// the asker's for nobody, whoever has the app. The same questions with a
/// session are answered.
#[psibase::test_case(packages("AppStore"))]
fn a_visitor_browses_the_store_on_a_node_that_gates_and_is_told_nothing_of_a_person(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::http_server;
    let who = apps(&chain, &["todo", "alice"]);
    let (todo, alice) = (who[0], who[1]);
    deploy(&chain, todo, "/rel-1", "<p>todo</p>", true);
    assert_eq!(list(&chain, todo, "/site", "To do", "productivity"), "");
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    assert_eq!(review(&chain, alice, todo, 5, "Lovely"), "");
    chain.finish_block();

    // The install made the store's host public, and nothing else did.
    assert!(http_server::Wrapper::push(&chain).isPublic(STORE).get()?);
    assert!(!http_server::Wrapper::push(&chain).isPublic(todo).get()?);

    // The node is told to answer only requests somebody answers for (as a public node is run).
    // Only a test node's own connection may say so: its vault is unlocked as a test node's is.
    chain.unlock_vault();
    let reply = chain.http(&HttpRequest {
        host: "x-http.psibase.io".into(),
        method: "PUT".into(),
        target: "/identity_gate".into(),
        contentType: "application/json".into(),
        body: br#"{"required":true}"#.to_vec().into(),
        headers: Vec::new(),
    })?;
    assert_eq!(reply.status, 200);
    let visitor = |host: AccountNumber, method: &str, target: &str, page: bool| {
        chain
            .http(&HttpRequest {
                host: format!("{host}.psibase.io"),
                method: method.into(),
                target: target.into(),
                contentType: "".into(),
                body: Vec::new().into(),
                // (As a browser asks: a page by what it accepts; the store's files are kept compressed.)
                headers: if page {
                    vec![
                        HttpHeader::new("Accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
                        HttpHeader::new("Accept-Encoding", "gzip, br"),
                    ]
                } else {
                    Vec::new()
                },
            })
            .unwrap()
    };
    // (The gate is on: another app's host sends the same visitor to sign in, and refuses its files.)
    assert_eq!(visitor(todo, "GET", "/", true).status, 302);
    assert_eq!(visitor(todo, "GET", "/index.html", false).status, 401);

    // The store's page (and an app's page, which is the same document), its schema and a listing's icon.
    for target in ["/", "/app/todo"] {
        let page = visitor(STORE, "GET", target, true);
        assert_eq!(page.status, 200, "{target}");
        assert!(page.contentType.starts_with("text/html"), "{target}");
    }
    assert_eq!(visitor(STORE, "GET", "/pql-schema", false).status, 200);
    let icon = visitor(STORE, "GET", "/listing/todo/icon", false);
    assert_eq!(
        (icon.status, icon.contentType.as_str()),
        (200, "image/svg+xml")
    );
    assert_eq!(&icon.body[..], ICON);

    // What a visitor browses.
    let browse = ask(
        &chain,
        None,
        r#"query { categories featured { account } apps { edges { node { account name icon } } } app(account: "todo") { card { name category } about mine myReview { stars } rating { reviews } } }"#,
    );
    assert!(browse.get("errors").is_none(), "{browse}");
    let data = &browse["data"];
    assert!(data["categories"]
        .as_array()
        .unwrap()
        .contains(&"productivity".into()));
    assert_eq!(
        data["apps"]["edges"],
        serde_json::json!([{ "node": { "account": "todo", "name": "To do", "icon": true } }])
    );
    assert_eq!(
        data["app"]["card"],
        serde_json::json!({ "name": "To do", "category": "productivity" })
    );
    assert_eq!(data["app"]["rating"]["reviews"], 1);

    // WHAT IS A PERSON'S: alice has the app and reviewed it. Nobody is told so, and nobody has a list.
    assert_eq!(data["app"]["mine"], false);
    assert_eq!(data["app"]["myReview"], serde_json::Value::Null);
    assert_eq!(
        ask(&chain, None, r#"query { myReview(app: "todo") { stars } }"#)["data"]["myReview"],
        serde_json::Value::Null
    );
    for personal in ["myApps", "myCards { account }"] {
        let reply = ask(&chain, None, &format!("query {{ {personal} }}"));
        assert!(
            reply["errors"][0]["message"]
                .as_str()
                .is_some_and(|said| said.contains("sign in")),
            "{personal}: {reply}"
        );
        assert!(
            reply["data"]
                .get(personal.split(' ').next().unwrap())
                .map_or(true, |v| v.is_null()),
            "{personal}: {reply}"
        );
    }

    // The same questions, alice's session asking: they are hers.
    let hers = ask(
        &chain,
        Some(alice),
        r#"query { myApps app(account: "todo") { mine myReview { stars } } }"#,
    );
    assert!(hers["data"]["myApps"]
        .as_array()
        .unwrap()
        .contains(&"todo".into()));
    assert_eq!(
        hers["data"]["app"],
        serde_json::json!({ "mine": true, "myReview": { "stars": 5 } })
    );
    Ok(())
}

// ---- listIfReady: what a package's postinstall and postboot send ----------

/// `app` sends `listIfReady`: what it answered, or why it was refused.
fn list_if_ready(
    chain: &Chain,
    app: AccountNumber,
    folder: &str,
    name: &str,
    line: &str,
) -> Result<bool, String> {
    let sent = Wrapper::push_from(chain, app).listIfReady(
        folder.into(),
        name.into(),
        line.into(),
        "tools".into(),
    );
    match sent.trace.error_text() {
        Some(error) => Err(error),
        None => Ok(sent.get().unwrap()),
    }
}

/// A site as a package's install names it: a folder put at `/site`, with
/// no app folder deployed.
fn package_site(chain: &Chain, app: AccountNumber, page: &str) -> String {
    upload(
        chain,
        app,
        "/site",
        &[
            ("index.html", page.as_bytes()),
            ("profile.json", PROFILE.as_bytes()),
        ],
    )
}

fn listings(chain: &Chain) -> Vec<AccountNumber> {
    chain
        .open::<_, ListingTable>()
        .get_index_pk()
        .iter()
        .map(|row| row.app)
        .collect()
}

// FAULT: it aborts where the sender has no site, or where the folder is
// not there (as `list` does): a boot, which runs every postinstall before
// any site is stored, would stop there.
#[psibase::test_case(packages("AppStore"))]
fn list_if_ready_answers_false_and_does_not_abort_when_there_is_no_site(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["pkgapp"]);
    let app = who[0];
    // The postinstall of a boot: no site is stored yet.
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(false)
    );
    // A site, but the folder the listing is said to be in is not there.
    package_site(&chain, app, "<p>one</p>");
    assert_eq!(
        list_if_ready(&chain, app, "/listing", "Package app", "A line"),
        Ok(false)
    );
    // `list` itself stays strict in both.
    assert!(list(&chain, app, "/listing", "Package app", "tools").contains("no such folder"));
    let bare = apps(&chain, &["bareapp"])[0];
    assert!(list(&chain, bare, "/site", "Bare app", "tools").contains("you have no site"));
    // Words that waiting does not mend are refused, site or no site.
    for sender in [app, bare] {
        let refused = Wrapper::push_from(&chain, sender).listIfReady(
            "/site".into(),
            "Package app".into(),
            "A line".into(),
            "cooking".into(),
        );
        assert!(error!(refused).contains("not a category"));
        assert!(list_if_ready(&chain, sender, "/site", "", "A line")
            .unwrap_err()
            .contains("name"));
    }
    Ok(())
}

// FAULT: it lists an account that has no site (the store would show an
// app that nothing is served for), or one whose named folder is not there.
#[psibase::test_case(packages("AppStore"))]
fn list_if_ready_lists_nothing_until_the_site_is_there(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["pkgapp"]);
    let app = who[0];
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(false)
    );
    assert_eq!(row(&chain, app), None);
    assert_eq!(listings(&chain), []);
    assert_eq!(names(&chain, ""), [] as [&str; 0]);

    // A folder of its files that is not its site: still nothing.
    upload(
        &chain,
        app,
        "/listing",
        &[("profile.json", PROFILE.as_bytes())],
    );
    assert_eq!(
        list_if_ready(&chain, app, "/listing", "Package app", "A line"),
        Ok(false)
    );
    assert_eq!(row(&chain, app), None);

    // A site, and no such folder: still nothing.
    let site = package_site(&chain, app, "<p>one</p>");
    assert_eq!(
        list_if_ready(&chain, app, "/elsewhere", "Package app", "A line"),
        Ok(false)
    );
    assert_eq!(row(&chain, app), None);
    assert_eq!(names(&chain, ""), [] as [&str; 0]);

    // The postboot: the site is stored, the same action lists it, with
    // the site it has.
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(true)
    );
    let listed = row(&chain, app).expect("listed");
    assert_eq!(
        (
            listed.name.as_str(),
            listed.line.as_str(),
            listed.category,
            listed.folder.as_str(),
            listed.folder_id.as_str(),
            listed.site_id.as_str()
        ),
        (
            "Package app",
            "A line",
            4,
            "/site",
            site.as_str(),
            site.as_str()
        )
    );
    assert_eq!(names(&chain, ""), ["pkgapp"]);
    Ok(())
}

// FAULT: an account lists, or changes the listing of, an app that is not
// itself (whoever is listed is not the sender).
#[psibase::test_case(packages("AppStore"))]
fn list_if_ready_lists_only_its_sender(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["pkgapp", "rival", "nobody"]);
    let (app, rival, nobody) = (who[0], who[1], who[2]);
    package_site(&chain, app, "<p>one</p>");

    // Somebody with no site, sending the app's own words: nothing is
    // listed, the app least of all.
    assert_eq!(
        list_if_ready(&chain, nobody, "/site", "Package app", "A line"),
        Ok(false)
    );
    assert_eq!(listings(&chain), []);

    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(true)
    );
    let listed = row(&chain, app).unwrap();

    // Another account, with a site of its own, sends the app's name with
    // other words: it lists ITSELF, and the app's row is as it was.
    let rival_site = package_site(&chain, rival, "<p>mine</p>");
    assert_eq!(
        list_if_ready(&chain, rival, "/site", "Package app", "Taken over"),
        Ok(true)
    );
    assert_eq!(row(&chain, app).unwrap(), listed);
    let theirs = row(&chain, rival).unwrap();
    assert_eq!(
        (theirs.app, theirs.line.as_str(), theirs.site_id.as_str()),
        (rival, "Taken over", rival_site.as_str())
    );
    assert_eq!(listings(&chain).len(), 2);
    // And one with no site still changes nothing of it.
    assert_eq!(
        list_if_ready(&chain, nobody, "/site", "Package app", "Taken over"),
        Ok(false)
    );
    assert_eq!(row(&chain, app).unwrap(), listed);
    assert_eq!(row(&chain, nobody), None);
    Ok(())
}

// FAULT: sent again for an app that is listed (a postboot after a
// postinstall, an upgrade's postinstall), it is refused, or answers
// false, or the app is in the store twice; or an upgrade's new site
// leaves the old listing.
#[psibase::test_case(packages("AppStore"))]
fn list_if_ready_again_is_an_update_and_not_an_error(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["pkgapp"]);
    let app = who[0];
    let first = package_site(&chain, app, "<p>one</p>");
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(true)
    );
    let listed = row(&chain, app).unwrap();

    // The same again, later: true, and nothing changed.
    chain.start_block_after(Seconds::from_ticks(100).into());
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(true)
    );
    assert_eq!(row(&chain, app).unwrap(), listed);
    assert_eq!(listings(&chain), [app]);
    assert_eq!(names(&chain, ""), ["pkgapp"]);

    // An upgrade: a new site, and new words. The one row is brought up
    // to date: published when it was, updated now.
    chain.start_block_after(Seconds::from_ticks(100).into());
    let second = package_site(&chain, app, "<p>two</p>");
    assert_ne!(first, second);
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app 2", "Another line"),
        Ok(true)
    );
    let again = row(&chain, app).unwrap();
    assert_eq!(
        (
            again.name.as_str(),
            again.line.as_str(),
            again.site_id.as_str(),
            again.folder_id.as_str(),
            again.published
        ),
        (
            "Package app 2",
            "Another line",
            second.as_str(),
            second.as_str(),
            listed.published
        )
    );
    assert!(again.updated >= listed.updated + 200);
    assert_eq!(listings(&chain), [app]);
    assert_eq!(names(&chain, ""), ["pkgapp"]);

    // It updates what `list` listed, and `list` what it listed.
    assert_eq!(list(&chain, app, "/site", "Package app 3", "tools"), "");
    assert_eq!(row(&chain, app).unwrap().name, "Package app 3");
    assert_eq!(
        list_if_ready(&chain, app, "/site", "Package app", "A line"),
        Ok(true)
    );
    assert_eq!(row(&chain, app).unwrap().name, "Package app");
    assert_eq!(listings(&chain), [app]);
    Ok(())
}

use crate::ui::AppStoreUi;

/// The store's UI events of the blocks finished since last asked (the
/// block being built is finished first): each with who it was sent to
/// (`None`: everybody).
fn ui_events(chain: &Chain) -> Vec<(Option<Vec<AccountNumber>>, AppStoreUi)> {
    chain.finish_block();
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == STORE && e.kind == 0)
        .map(|e| {
            let event = psibase::unpack_event(&e.event).expect("a UI event");
            (
                event.readers,
                AppStoreUi::decode(event.r#type, &event.data).expect("a declared event"),
            )
        })
        .collect()
}

/// EVERY CHANGE A PAGE OF THE STORE SHOWS IS SAID ONCE, TO THE ACCOUNTS IT
/// CONCERNS AND NO OTHERS (gofractally/psibase#2583): an account's own
/// apps and its review to that account (a review also to the app), the
/// catalogue to everybody. An action that is refused, and one that changes
/// nothing, say nothing.
///
/// The faults this catches: an emit left out of an action (the open page
/// never hears of it); an account's add said to everybody (who added what
/// would be network-wide traffic, and nobody else's to be told); a `list`
/// that changes nothing saying so (every reinstall of a package would tell
/// every open store to read again).
#[psibase::test_case(packages("AppStore"))]
fn every_change_is_one_ui_event_to_whom_it_concerns(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let who = apps(&chain, &["todo", "pre", "alice", "bob"]);
    let (todo, pre, alice, bob) = (who[0], who[1], who[2], who[3]);
    ui_events(&chain);

    // Listed: to everybody, naming the app. The same words again: nothing.
    listed(&chain, todo, "To do");
    assert_eq!(
        ui_events(&chain),
        [(
            None,
            AppStoreUi::Listing {
                app: todo,
                listed: true
            }
        )]
    );
    assert_eq!(list(&chain, todo, "/site", "To do", "tools"), "");
    assert_eq!(ui_events(&chain), [], "a list that changes nothing");
    assert_eq!(list(&chain, todo, "/site", "To do 2", "tools"), "");
    assert_eq!(ui_events(&chain).len(), 1, "a listing brought up to date");

    // Added, and removed: to the account alone, with the new count.
    Wrapper::push_from(&chain, alice).add(todo).get()?;
    Wrapper::push_from(&chain, bob).add(todo).get()?;
    assert_eq!(
        ui_events(&chain),
        [
            (
                Some(vec![alice]),
                AppStoreUi::Mine {
                    account: alice,
                    app: todo,
                    on: true,
                    added: 1
                }
            ),
            (
                Some(vec![bob]),
                AppStoreUi::Mine {
                    account: bob,
                    app: todo,
                    on: true,
                    added: 2
                }
            ),
        ]
    );
    assert!(Wrapper::push_from(&chain, alice).add(todo).get().is_err());
    assert_eq!(ui_events(&chain), [], "a refused add");
    Wrapper::push_from(&chain, bob).remove(todo).get()?;
    assert_eq!(
        ui_events(&chain),
        [(
            Some(vec![bob]),
            AppStoreUi::Mine {
                account: bob,
                app: todo,
                on: false,
                added: 1
            }
        )]
    );

    // The pre-added apps: to everybody; the same list again: nothing. One
    // of them hidden and shown again: to the account alone, not counted.
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![pre])
        .get()?;
    assert_eq!(
        ui_events(&chain),
        [(
            None,
            AppStoreUi::PreAddedSet {
                apps: psio::pssz::BoundedList(vec![pre])
            }
        )]
    );
    Wrapper::push_from(&chain, STORE)
        .setPreAdded(vec![pre])
        .get()?;
    assert_eq!(ui_events(&chain), [], "the same pre-added apps");
    Wrapper::push_from(&chain, alice).remove(pre).get()?;
    Wrapper::push_from(&chain, alice).add(pre).get()?;
    assert_eq!(
        ui_events(&chain),
        [false, true].map(|on| (
            Some(vec![alice]),
            AppStoreUi::Mine {
                account: alice,
                app: pre,
                on,
                added: 0
            }
        ))
    );

    // Featured: to everybody.
    Wrapper::push_from(&chain, STORE)
        .setFeatured(vec![todo])
        .get()?;
    assert_eq!(
        ui_events(&chain),
        [(
            None,
            AppStoreUi::FeaturedSet {
                apps: psio::pssz::BoundedList(vec![todo])
            }
        )]
    );

    // A review, replaced, removed: to the reviewer and to the app; an
    // app's review of itself to the one account once. Refused: nothing.
    assert_eq!(review(&chain, alice, todo, 4, "Fine"), "");
    assert_eq!(review(&chain, alice, todo, 2, "Less so"), "");
    assert_eq!(remove_review(&chain, alice, todo), "");
    let said = ui_events(&chain);
    assert_eq!(said.len(), 3, "{said:?}");
    for ((readers, event), (stars, bars)) in said.iter().zip([
        (4, [0, 0, 0, 1, 0]),
        (2, [0, 1, 0, 0, 0]),
        (0, [0, 0, 0, 0, 0]),
    ]) {
        assert_eq!(readers.as_deref(), Some(&[alice, todo][..]));
        let AppStoreUi::Reviewed {
            account,
            app,
            stars: s,
            time,
            bars: b,
        } = event
        else {
            panic!("{event:?}")
        };
        assert_eq!((*account, *app, *s, *b), (alice, todo, stars, bars));
        assert_eq!(
            *time == 0,
            stars == 0,
            "a review says when; a removal does not"
        );
    }
    assert_eq!(review(&chain, bob, todo, 5, ""), crate::ADD_TO_REVIEW);
    assert_eq!(ui_events(&chain), [], "a refused review");
    Wrapper::push_from(&chain, todo).add(todo).get()?;
    assert_eq!(review(&chain, todo, todo, 5, ""), "");
    let said = ui_events(&chain);
    assert_eq!(said[1].0.as_deref(), Some(&[todo][..]), "{said:?}");

    // Taken out of the store: to everybody.
    Wrapper::push_from(&chain, todo).unlist().get()?;
    assert_eq!(
        ui_events(&chain),
        [(
            None,
            AppStoreUi::Listing {
                app: todo,
                listed: false
            }
        )]
    );
    Ok(())
}

/// The fault this catches: an event whose data has no declared bound (a
/// list of any length), which the node would refuse to send when it runs.
#[test]
fn the_lists_in_the_events_are_within_what_they_declare() {
    use psibase::UiEvents;
    let full =
        |n: usize| -> Vec<AccountNumber> { (1..=n as u64).map(AccountNumber::new).collect() };
    let featured = AppStoreUi::FeaturedSet {
        apps: psio::pssz::BoundedList(full(crate::MAX_FEATURED)),
    }
    .into_data();
    let pre = AppStoreUi::PreAddedSet {
        apps: psio::pssz::BoundedList(full(crate::MAX_PRE_ADDED)),
    }
    .into_data();
    assert!(featured.len() <= 4 + 8 * crate::MAX_FEATURED + 4);
    assert!(pre.len() <= 4 + 8 * crate::MAX_PRE_ADDED + 4);
    assert!(pre.len() <= psibase::MAX_UI_EVENT_DATA);
    assert_eq!(AppStoreUi::MASK, 0b11111);
}

#[psibase::test_case(packages("AppStore"))]
fn release_requires_the_owner_and_exact_staged_folder(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let accounts = apps(&chain, &["todo", "other"]);
    let (app, other) = (accounts[0], accounts[1]);
    let folder = "/todo-1.2";
    let owner = Wrapper::push_from(&chain, app);
    let id = upload(&chain, app, folder, &[("site/index.html", b"one")]);
    let missing = Wrapper::push_from(&chain, other);
    // Knowing a staging path and its CID does not grant control of the site.
    assert!(error!(missing.release(folder.into(), id.clone())).contains("no such release folder"));
    assert!(error!(ipfs::Wrapper::push_from(&chain, other).releaseSite(
        app,
        folder.into(),
        id.clone()
    ))
    .contains("only App Store"));
    // Even App Store cannot publish a folder on its own initiative.
    assert!(error!(ipfs::Wrapper::push_from(&chain, STORE).releaseSite(
        app,
        folder.into(),
        id.clone()
    ))
    .contains("missing owner's"));
    for path in [
        "/site",
        "/apps",
        "/",
        "//todo-1.2",
        "todo-1.2",
        "/todo-1.2/",
        "/nested/release",
        "/..",
        "/.hidden",
        "/bad\\name",
    ] {
        assert!(error!(owner.release(path.into(), id.clone())).contains("invalid release folder"));
    }
    assert!(error!(owner.release(folder.into(), String::new())).contains("expected a folder"));
    let empty = ipfs::Wrapper::push_from(&chain, app)
        .putFolder(vec![])
        .get()?;
    ipfs::Wrapper::push_from(&chain, app)
        .setPath("/empty".into(), empty.clone())
        .get()?;
    assert!(error!(owner.release("/empty".into(), empty)).contains("empty release"));
    let actual = upload(&chain, app, folder, &[("site/index.html", b"two")]);
    assert!(error!(owner.release(folder.into(), id)).contains("release folder changed"));
    let read = |who, path: &str| {
        r_ipfs::Wrapper::push(&chain)
            .resolve(who, path.into(), String::new())
            .get()
            .unwrap()
            .map(|r| r.handle)
    };
    assert_eq!(read(app, "site"), None);
    assert_eq!(read(other, "site"), None);
    assert_eq!(read(app, folder), Some(actual.clone()));
    owner.release(folder.into(), actual.clone()).get()?;
    assert_eq!(read(app, "site"), Some(actual.clone()));
    assert_eq!(read(app, folder), Some(actual));
    assert_eq!(read(other, "site"), None);
    assert!(row(&chain, app).is_none());
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn release_refreshes_only_an_active_site_listing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let app = apps(&chain, &["todo"])[0];
    let owner = Wrapper::push_from(&chain, app);
    let first = deploy(&chain, app, "/first", "one", true);
    assert_eq!(list(&chain, app, "/site", "To do", "productivity"), "");
    let before = row(&chain, app).unwrap();
    // Even a release containing a server file only changes the site. This
    // file is deliberately not valid code and cannot be installed.
    let id = upload(
        &chain,
        app,
        "/second",
        &[
            ("site/index.html", b"two"),
            ("server/service.wasm", b"invalid"),
            ("profile.json", PROFILE.as_bytes()),
        ],
    );
    assert!(
        error!(owner.release("/second".into(), first.clone())).contains("release folder changed")
    );
    assert_eq!(row(&chain, app), Some(before.clone()));
    let site = || {
        r_ipfs::Wrapper::push(&chain)
            .resolve(app, "site".into(), "".into())
            .get()
            .unwrap()
            .unwrap()
            .handle
    };
    assert_eq!(site(), first);
    chain.start_block_after(Seconds::from_ticks(100).into());
    owner.release("/second".into(), id.clone()).get()?;
    let after = row(&chain, app).unwrap();
    assert_eq!(site(), id);
    assert!(after.updated > before.updated);
    assert_eq!(
        after,
        Listing {
            site_id: id.clone(),
            folder_id: id.clone(),
            updated: after.updated,
            ..before
        }
    );
    owner.release("/second".into(), id.clone()).get()?;
    assert_eq!(row(&chain, app), Some(after.clone()));
    // Direct Files deployment remains possible. A later App Store release
    // does not republish an already stale listing.
    ipfs::Wrapper::push_from(&chain, app)
        .deploy("/first".into(), vec![], true)
        .get()?;
    let third = upload(&chain, app, "/third", &[("site/index.html", b"three")]);
    owner.release("/third".into(), third.clone()).get()?;
    assert_eq!(site(), third);
    assert_eq!(row(&chain, app), Some(after));
    assert!(owner.refresh(app).get()?);
    assert!(row(&chain, app).is_none());
    Ok(())
}

#[psibase::test_case(packages("AppStore"))]
fn release_from_app_storage_still_needs_the_owners_exact_approval(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let accounts = apps(&chain, &["todo", "pside"]);
    let (owner, editor) = (accounts[0], accounts[1]);
    let files = ipfs::Wrapper::push_from(&chain, owner);
    let app = Wrapper::push_from(&chain, owner);
    let old = deploy(&chain, owner, "/first", "original", true);
    let site = || {
        r_ipfs::Wrapper::push(&chain)
            .resolve(owner, "site".into(), String::new())
            .get()
            .unwrap()
            .unwrap()
            .handle
    };
    let version = "preview-42";
    let staged = "/apps/pside/preview-42";
    let next = upload(&chain, owner, "/upload", &[("site/index.html", b"second")]);
    // Exactly what the Files plugin does when storing on the editor's behalf.
    assert!(error!(files.setAppPath(editor, version.into(), next.clone())).contains("no grant"));
    files.grant(editor, 100_000).get()?;
    files
        .setAppPath(editor, version.into(), next.clone())
        .get()?;
    assert_eq!(site(), old);
    for path in [
        "/apps/pside",
        "/apps/pside/",
        "/apps/pside/../x",
        "/apps/../x",
        "/apps//preview",
        "/apps/pside//preview",
        "/apps/pside/preview/more",
        "/apps/_name/x",
        "/apps/pside+1/x",
        "/apps/#0000000000000000/x",
        "/apps/my--app/x",
        "/apps/PSIDE/x",
        "/apps/pside/.preview",
        "/apps/abcdefghijklmnopqrstuvwxy/x",
    ] {
        assert!(error!(app.release(path.into(), next.clone())).contains("invalid release folder"));
    }
    // A storage grant is neither authority over this site's address nor
    // permission for the editor to call Files' reserved publishing action.
    assert!(
        error!(Wrapper::push_from(&chain, editor).release(staged.into(), next.clone()))
            .contains("no such release folder")
    );
    assert!(error!(ipfs::Wrapper::push_from(&chain, editor).releaseSite(
        owner,
        staged.into(),
        next.clone()
    ))
    .contains("only App Store"));
    assert!(error!(ipfs::Wrapper::push_from(&chain, STORE).releaseSite(
        owner,
        staged.into(),
        next.clone()
    ))
    .contains("missing owner's"));
    let changed = upload(
        &chain,
        owner,
        "/replacement",
        &[("site/index.html", b"third")],
    );
    files
        .setAppPath(editor, version.into(), changed.clone())
        .get()?;
    assert!(error!(app.release(staged.into(), next)).contains("release folder changed"));
    assert_eq!(site(), old);
    app.release(staged.into(), changed.clone()).get()?;
    assert_eq!(site(), changed);
    // The published site is a snapshot. Later app writes cannot change it.
    files.setAppPath(editor, version.into(), old).get()?;
    assert_eq!(site(), changed);
    assert!(row(&chain, owner).is_none());
    Ok(())
}

#[psibase::test_case(packages("AppStore", "AuthDelegate"))]
fn atomic_install_and_update_with_an_owned_query(chain: Chain) -> Result<(), psibase::Error> {
    use psibase::services::{auth_delegate, http_server, packages};
    let app = apps(&chain, &["myapp"])[0];
    let query = app.with_subaccount(Subaccount(1));
    let text = |target| {
        let mut schema = psibase::services::common_api::Wrapper::actions_schema();
        schema.service = target;
        serde_json::to_string(&schema).unwrap()
    };
    let schemas = vec![text(app), text(query)];
    let submit = |actions: Vec<Action>| {
        let mut tx = Transaction { actions, ..Default::default() };
        chain.fill_tapos(&mut tx, 2);
        chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        }).error_text()
    };
    let mut prev = None;
    for (i, delegated) in [true, false, true].into_iter().enumerate() {
        let folder = format!("/build-{i}");
        // The psizam admission fixture with a one-byte custom section name.
        let wasm = |n: u8| [
            0, 97, 115, 109, 1, 0, 0, 0, 1, 9, 1, 96, 5, 126, 126, 126, 127, 127, 0,
            3, 2, 1, 0, 7, 10, 1, 6, 99, 97, 108, 108, 101, 100, 0, 0,
            10, 4, 1, 2, 0, 11, 0, 2, 1, n,
        ];
        let mut service = wasm(b'a' + i as u8).to_vec();
        let mut query_code = wasm(b'd' + i as u8).to_vec();
        // Exercise both the single-chunk and multi-chunk install paths.
        // Append a custom section with a 1 MiB payload (ULEB128 size).
        if i > 0 {
            let large = if i == 1 { &mut service } else { &mut query_code };
            large.extend([0, 0x80, 0x80, 0x40, 1, b'x']);
            large.resize(large.len() + CHUNK - 2, 42);
        }
        let hash = psibase::app_deploy::deployed_code_hash;
        let hashes = [hash(&service), hash(&query_code)];
        let cid = upload(&chain, app, &folder, &[
            ("site/index.html", folder.as_bytes()),
            ("server/service.wasm", &service),
            ("server/query.wasm", &query_code),
            ("server/service.schema.json", schemas[0].as_bytes()),
            ("server/query.schema.json", schemas[1].as_bytes()),
        ]);
        for bytes in [&service, &query_code] {
            for chunk in bytes.chunks(CHUNK) {
                ipfs::Wrapper::push_from(&chain, app).putChunks(
                    vec![ipfs::ChunkIn { hash: core::sha256(chunk), data: chunk.to_vec() }],
                    core::OBJECTIVE,
                ).get()?;
            }
        }
        let check_code = |target| chain.kv_get::<CodeRow, _>(CodeRow::DB, &code_key(target)).unwrap().map(|r| r.codeHash);
        let actions = crate::install::actions(app, &folder, &cid, &hashes, &schemas, delegated).unwrap();
        for (index, module) in [&service, &query_code].into_iter().enumerate() {
            let mut raw = hashes;
            raw[index] = core::sha256(module);
            let wrong = crate::install::actions(app, &folder, &cid, &raw, &schemas, delegated).unwrap();
            assert!(submit(wrong).is_some());
            assert_eq!(check_code(app), prev);
        }
        let mut bad = actions.clone();
        let mut changed = schemas.clone();
        changed[1].push(' ');
        bad[8] = Wrapper::pack_from(app).install(folder.clone(), cid.clone(), changed);
        assert!(submit(bad).is_some());
        assert_eq!(check_code(app), prev);
        assert_eq!(chain.kv_get::<CodeRow, _>(CodeRow::DB, &code_key(query)).unwrap().is_some(), i > 0);
        assert_eq!(submit(actions), None);
        chain.finish_block();
        prev = Some(hashes[0]);
        assert_eq!(check_code(app), prev);
        assert_eq!(check_code(query), Some(hashes[1]));
        assert_eq!(http_server::Wrapper::push(&chain).getServer(app).get()?, Some(query));
        assert_eq!(auth_delegate::Wrapper::push(&chain).getOwner(query).get()?, Some(app));
        assert_eq!(packages::Wrapper::push(&chain).getSchema(query).get()?.unwrap().service, query);
        assert_eq!(r_ipfs::Wrapper::push(&chain).resolve(app,"site".into(),"".into()).get()?.unwrap().handle, cid);
    }
    Ok(())
}
