//! On a simulated chain: an app's folder in a user's files (`apps.rs`; the
//! design book's IP-R15 to IP-R19). An app stores nothing without the
//! user's grant; a write is held to the quota, in the chain; the user
//! ends it; the user's own edits are not bound; the network's default
//! grant is small, shown and ended like any other; and what was stored
//! before any of this is untouched. The pql door answers what the file
//! manager lists.

use super::*;
use serde_json::{json, Value};

const HOME: AccountNumber = account!("home");
const SHOP: AccountNumber = account!("shop");

fn pql(chain: &Chain, query: &str) -> Value {
    let handlers = psibase::schema_handlers();
    let door = |post: psio::graphql::Post| -> Result<Vec<u8>, String> {
        let (method, target, content_type, body) = match post {
            psio::graphql::Post::Schema => ("GET", "/pql-schema", "", Vec::new()),
            psio::graphql::Post::Query(body) => {
                ("POST", "/pql", "application/octet-stream", body.to_vec())
            }
        };
        let reply = chain
            .http(&HttpRequest {
                host: "ipfs.psibase.io".into(),
                method: method.into(),
                target: target.into(),
                contentType: content_type.into(),
                headers: vec![],
                body: body.into(),
            })
            .map_err(|error| error.to_string())?;
        if reply.status != 200 {
            return Err(format!(
                "status {}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        Ok(reply.body.to_vec())
    };
    match psio::graphql::Client::plain_json().graphql::<String>(
        query,
        &psio::graphql::Variables::new(),
        Some(&handlers),
        door,
    ) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(error) => json!({ "errors": [{ "message": error.to_string() }] }),
    }
}

const FIELDS: &str = "app granted quota used byDefault ended id";

fn folder_of(chain: &Chain, user: &str, app: &str) -> Value {
    let reply = pql(
        chain,
        &format!("{{ appFolder(user: \"{user}\", app: \"{app}\") {{ {FIELDS} }} }}"),
    );
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"]["appFolder"].clone()
}

fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

#[psibase::test_case(packages("Ipfs"))]
fn an_app_stores_in_its_own_folder_only_with_the_users_grant_and_within_the_quota(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let small = store(&chain, alice, &[1u8; 100]);
    let large = store(&chain, alice, &[2u8; 5000]);

    // No grant: nothing is stored, and no folder is made.
    assert!(
        refused(a.setAppPath(SHOP, "settings.dat".into(), small.to_string()))
            .contains("has no grant")
    );
    assert!(entry_at(&chain, alice, "/apps").is_none());
    let seen = folder_of(&chain, "alice", "shop");
    assert_eq!(
        (
            seen["app"].as_str(),
            seen["granted"].as_bool(),
            number(&seen["quota"]),
            number(&seen["used"]),
            seen["id"].as_str()
        ),
        (Some("shop"), Some(false), 0, 0, Some(""))
    );

    // Granted: the write makes `apps/shop` and puts the file there.
    a.grant(SHOP, 2000).get()?;
    a.setAppPath(SHOP, "settings.dat".into(), small.to_string())
        .get()?;
    let at = entry_at(&chain, alice, "/apps/shop/settings.dat").unwrap();
    assert_eq!((at.cid, at.kind), (small, FILE));
    let used = entry_at(&chain, alice, "/apps/shop").unwrap().tsize;
    assert!(used >= 100 && used < 2000);
    let seen = folder_of(&chain, "alice", "shop");
    assert_eq!(
        (
            seen["granted"].as_bool(),
            number(&seen["quota"]),
            number(&seen["used"]),
            seen["byDefault"].as_bool()
        ),
        (Some(true), 2000, used, Some(false))
    );
    assert_eq!(
        seen["id"],
        entry_at(&chain, alice, "/apps/shop")
            .unwrap()
            .cid
            .to_string()
    );

    // A folder inside it is made on the way; a path cannot leave the app's folder.
    a.setAppPath(SHOP, "drafts/one".into(), small.to_string())
        .get()?;
    assert!(entry_at(&chain, alice, "/apps/shop/drafts/one").is_some());
    assert!(refused(a.setAppPath(SHOP, "../other/x".into(), small.to_string())).len() > 0);
    assert!(entry_at(&chain, alice, "/apps/other").is_none());
    assert!(refused(a.setAppPath(SHOP, "/".into(), small.to_string()))
        .contains("inside the app's folder"));

    // Over the quota: refused whole, and what was there stays.
    assert!(refused(a.setAppPath(SHOP, "big".into(), large.to_string())).contains("over the quota"));
    assert!(entry_at(&chain, alice, "/apps/shop/big").is_none());
    assert_eq!(
        entry_at(&chain, alice, "/apps/shop/settings.dat")
            .unwrap()
            .cid,
        small
    );

    // The grant is the user's own: bob's files take nothing from alice's grant, and nobody grants for another.
    let b = Wrapper::push_from(&chain, bob);
    let bobs = store(&chain, bob, &[1u8; 100]);
    assert!(
        refused(b.setAppPath(SHOP, "settings.dat".into(), bobs.to_string()))
            .contains("has no grant")
    );

    // A lowered quota stops growth and nothing else: the same size or smaller is still written.
    a.grant(SHOP, 10).get()?;
    let other = store(&chain, alice, &[3u8; 100]);
    a.setAppPath(SHOP, "settings.dat".into(), other.to_string())
        .get()?;
    assert_eq!(
        entry_at(&chain, alice, "/apps/shop/settings.dat")
            .unwrap()
            .cid,
        other
    );
    assert!(
        refused(a.setAppPath(SHOP, "more".into(), small.to_string())).contains("over the quota")
    );
    a.setAppPath(SHOP, "drafts/one".into(), String::new())
        .get()?;
    assert!(entry_at(&chain, alice, "/apps/shop/drafts/one").is_none());

    // The user's own edits are not bound by the quota.
    a.setPath("/apps/shop/mine".into(), large.to_string())
        .get()?;
    assert!(entry_at(&chain, alice, "/apps/shop/mine").is_some());

    // Revoked: the app's writes end; the files stay until the user unpins them.
    a.revoke(SHOP).get()?;
    assert!(
        refused(a.setAppPath(SHOP, "settings.dat".into(), small.to_string()))
            .contains("has no grant")
    );
    assert!(
        refused(a.setAppPath(SHOP, "settings.dat".into(), String::new())).contains("has no grant")
    );
    assert_eq!(
        entry_at(&chain, alice, "/apps/shop/settings.dat")
            .unwrap()
            .cid,
        other
    );
    let seen = folder_of(&chain, "alice", "shop");
    assert_eq!(
        (seen["granted"].as_bool(), number(&seen["quota"])),
        (Some(false), 0)
    );
    assert!(number(&seen["used"]) > 5000);
    a.unpin("/apps/shop".into()).get()?;
    assert!(entry_at(&chain, alice, "/apps/shop").is_none());
    every_count_is_exact(&chain, "after an app's folder came and went");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn the_networks_default_grant_is_small_shown_and_ended_by_the_user(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let file = store(&chain, alice, &[1u8; 300]);
    let bobs = store(&chain, bob, &[1u8; 300]);

    // Only the file store's own account says a default, and only a small one.
    assert!(refused(a.setDefault(SHOP, 1000)).contains("only the file store's own account"));
    let own = Wrapper::push_from(&chain, IPFS);
    assert!(refused(own.setDefault(SHOP, (1 << 20) + 1)).contains("at most 1,048,576"));
    own.setDefault(SHOP, 1000).get()?;

    // It holds for everybody who decided nothing: no grant of their own is needed.
    a.setAppPath(SHOP, "s".into(), file.to_string()).get()?;
    let seen = folder_of(&chain, "alice", "shop");
    assert_eq!(
        (
            seen["granted"].as_bool(),
            number(&seen["quota"]),
            seen["byDefault"].as_bool(),
            seen["ended"].as_bool()
        ),
        (Some(true), 1000, Some(true), Some(false))
    );
    // And is held to its quota like any grant.
    let big = store(&chain, alice, &[5u8; 2000]);
    assert!(refused(a.setAppPath(SHOP, "big".into(), big.to_string())).contains("over the quota"));

    // The user ends it: it does not come back by itself; another user's still holds.
    a.revoke(SHOP).get()?;
    assert!(refused(a.setAppPath(SHOP, "s".into(), file.to_string())).contains("has no grant"));
    let seen = folder_of(&chain, "alice", "shop");
    assert_eq!(
        (
            seen["granted"].as_bool(),
            seen["byDefault"].as_bool(),
            seen["ended"].as_bool()
        ),
        (Some(false), Some(false), Some(true))
    );
    b.setAppPath(SHOP, "s".into(), bobs.to_string()).get()?;

    // The user's own grant takes the default's place, and the list says each.
    a.grant(SHOP, 5000).get()?;
    a.setAppPath(SHOP, "big".into(), big.to_string()).get()?;
    a.grant(HOME, 77).get()?;
    let reply = pql(
        &chain,
        &format!("{{ appFolders(user: \"alice\") {{ {FIELDS} }} }}"),
    );
    assert!(reply.get("errors").is_none(), "{reply}");
    let list = reply["data"]["appFolders"].as_array().unwrap().clone();
    let said: Vec<(String, bool, u64, bool)> = list
        .iter()
        .map(|f| {
            (
                f["app"].as_str().unwrap().to_string(),
                f["granted"].as_bool().unwrap(),
                number(&f["quota"]),
                f["byDefault"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            ("home".to_string(), true, 77, false),
            // (Profiles' folder: the network's default, which she decided nothing about.)
            ("profiles".to_string(), true, 262144, true),
            ("shop".to_string(), true, 5000, false)
        ]
    );
    // Somebody with nothing sees the default, as what would hold.
    let reply = pql(
        &chain,
        &format!("{{ appFolders(user: \"ipfs\") {{ {FIELDS} }} }}"),
    );
    // (Three: the one this test set, and the dock's and Profiles', which the package's install sets: Cargo.toml `postinstall`.)
    let defaults: Vec<(&str, u64, bool)> = reply["data"]["appFolders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["app"].as_str().unwrap(),
                number(&f["quota"]),
                f["byDefault"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        defaults,
        vec![
            ("home", 65536, true),
            ("profiles", 262144, true),
            ("shop", 1000, true)
        ]
    );

    // The default taken away: who relied on it has no grant; who granted keeps theirs.
    own.setDefault(SHOP, 0).get()?;
    assert!(refused(b.setAppPath(SHOP, "s2".into(), bobs.to_string())).contains("has no grant"));
    a.setAppPath(SHOP, "s".into(), file.to_string()).get()?;
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn files_stored_before_are_untouched_and_the_older_queries_still_answer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let cid = put(&chain, alice, "/notes.txt", b"words");
    a.mkdir("/apps".into()).get()?;
    put(
        &chain,
        alice,
        "/apps/own.txt",
        b"the user's own file under apps",
    );
    a.grant(SHOP, 4000).get()?;
    let file = store(&chain, alice, &[9u8; 50]);
    a.setAppPath(SHOP, "a".into(), file.to_string()).get()?;
    assert_eq!(entry_at(&chain, alice, "/notes.txt").unwrap().cid, cid);
    assert!(entry_at(&chain, alice, "/apps/own.txt").is_some());
    // A FILE named like an app is not an app's folder, and is not written over.
    put(&chain, alice, "/apps/home", b"a file");
    a.grant(HOME, 4000).get()?;
    assert!(refused(a.setAppPath(HOME, "x".into(), file.to_string()))
        .contains("a file is where the app's folder would be"));
    // The text door still answers what it did (a query that is not in the pql schema).
    let reply = chain.http(&HttpRequest {
        host: "ipfs.psibase.io".into(),
        method: "POST".into(),
        target: "/graphql".into(),
        contentType: "application/graphql".into(),
        headers: vec![],
        body: b"{ folder(account: \"alice\", path: \"/apps\") { count } }"
            .to_vec()
            .into(),
    })?;
    assert_eq!(
        reply.status,
        200,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    let said: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(said["data"]["folder"]["count"], 3, "{said}");
    every_count_is_exact(&chain, "an app's folder beside the user's own files");
    Ok(())
}

/// A grant is no way into a SITE. `setAppPath` writes `apps/<app>/…` of
/// THE SENDER'S files (`lib.rs` `setAppPath`: `get_sender()`;
/// `apps.rs` `set_app_path`: the path is `/apps/<app>` and then names
/// that `split_path` took, which has no `..`), and every other write is
/// the sender's into the sender's own tree (`lib.rs` `setPath`, `unpin`).
/// So an app with a grant, however large, changes nothing under `site`
/// of the account that granted it, and nothing at all of any other
/// account's; and the account that grants does not thereby let anybody
/// else write: the folder id of a site (what a light client proves the
/// pages by) moves only by its own account's writes.
#[psibase::test_case(packages("Ipfs"))]
fn an_apps_grant_reaches_no_site_its_own_users_or_another_accounts(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let page = core::handle_of(b"<p>alice's page</p>");
    let files: Vec<(&str, &[u8])> = vec![("index.html", b"<p>alice's page</p>")];
    a.setPath("/site".into(), put_tree(&chain, alice, &files).to_string())
        .get()?;
    chain.finish_block();
    let site = entry_at(&chain, alice, "/site").unwrap().cid;
    let evil = store(&chain, alice, b"<script>evil()</script>");
    let bobs = store(&chain, bob, b"<script>evil()</script>");

    // Alice grants the app a megabyte.
    a.grant(SHOP, 1 << 20).get()?;
    // The app's write (sent as the user, as a plugin has it sent) cannot name anything outside `apps/shop`.
    for path in [
        "../../site/index.html",
        "../site/index.html",
        "/../../site/index.html",
        "..",
        "./../../site/x",
        "%2e%2e/%2e%2e/site/index.html",
    ] {
        let said = a.setAppPath(SHOP, path.into(), evil.to_string()).get();
        // (Refused, or stored as a file whose NAME is that text, inside the app's folder: either way not the site.)
        assert_eq!(
            entry_at(&chain, alice, "/site").unwrap().cid,
            site,
            "{path}: {:?}",
            said.is_ok()
        );
    }
    // A path that looks like the site's, inside the app's folder, is inside the app's folder.
    a.setAppPath(SHOP, "site/index.html".into(), evil.to_string())
        .get()?;
    assert_eq!(
        entry_at(&chain, alice, "/apps/shop/site/index.html")
            .unwrap()
            .cid,
        evil
    );
    assert_eq!(entry_at(&chain, alice, "/site").unwrap().cid, site);
    assert_eq!(
        entry_at(&chain, alice, "/site/index.html").unwrap().cid,
        page
    );

    // Another account, with or without a grant of its own, writes its own files only: there is no action that names whose.
    b.grant(SHOP, 1 << 20).get()?;
    b.setAppPath(SHOP, "site/index.html".into(), bobs.to_string())
        .get()?;
    let files: Vec<(&str, &[u8])> = vec![("index.html", b"<script>evil()</script>")];
    b.setPath("/site".into(), put_tree(&chain, bob, &files).to_string())
        .get()?;
    chain.finish_block();
    assert_eq!(entry_at(&chain, bob, "/site/index.html").unwrap().cid, bobs);
    assert_eq!(
        entry_at(&chain, alice, "/site").unwrap().cid,
        site,
        "alice's site is as she left it"
    );
    // And what her site serves is her page.
    let reply = chain
        .http(&HttpRequest {
            host: "alice.psibase.io".into(),
            method: "GET".into(),
            target: "/".into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        (reply.status, &reply.body[..]),
        (200, &b"<p>alice's page</p>"[..])
    );
    Ok(())
}

/// NOT RUN where it was written (no chain there: it needs `cargo psibase
/// test`, rs-test-Ipfs). A file of an app's folder whose name begins with
/// `#` (an account's number written out: what Mail names a file by) or
/// has one in it: stored by `setAppPath`, listed and resolved by a query
/// whose argument is a quoted string, read over HTTP at the Files origin
/// with the `#` written `%23`, and taken out again.
#[psibase::test_case(packages("Ipfs"))]
fn an_apps_file_whose_name_begins_with_a_hash_sign_or_has_one_in_it_is_stored_listed_read_and_removed(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.grant(SHOP, 2000).get()?;
    let names = ["#lahl5g6q6hxia", "a#b"];
    for name in names {
        let id = store(&chain, alice, name.as_bytes());
        a.setAppPath(SHOP, format!("to/{name}"), id.to_string())
            .get()?;
        let at = entry_at(&chain, alice, &format!("/apps/shop/to/{name}")).unwrap();
        assert_eq!((at.cid, at.kind), (id, FILE), "{name}");
    }
    chain.finish_block();
    // Listed and resolved by the query service: the name is a quoted string of the query.
    let listed: Value = chain.graphql(
        IPFS,
        r#"query { folder(account: "alice", path: "/apps/shop/to") { entries { name kind } } }"#,
    )?;
    let entries = listed["data"]["folder"]["entries"].as_array().unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        names
    );
    for name in names {
        let found: Value = chain.graphql(
            IPFS,
            &format!(
                r#"query {{ resolve(account: "alice", folder: "", path: "/apps/shop/to/{name}") {{ kind handle }} }}"#
            ),
        )?;
        assert_eq!(found["data"]["resolve"]["kind"], "file", "{name}: {found}");
        // Over HTTP, by its name: the `#` escaped, as a browser must be given it.
        let escaped = name.replace('#', "%23");
        let reply = chain.get(IPFS, &format!("/@alice/apps/shop/to/{escaped}"))?;
        assert_eq!((reply.status, body(&reply).as_str()), (200, name), "{name}");
        // And under the folder's id.
        let to = entry_at(&chain, alice, "/apps/shop/to").unwrap().cid;
        let reply = chain.get(IPFS, &format!("/ipfs/{to}/{escaped}"))?;
        assert_eq!((reply.status, body(&reply).as_str()), (200, name), "{name}");
    }
    // Taken out, each by its name.
    for name in names {
        a.setAppPath(SHOP, format!("to/{name}"), String::new())
            .get()?;
        assert!(entry_at(&chain, alice, &format!("/apps/shop/to/{name}")).is_none());
    }
    Ok(())
}

/// What `ids` answers for a list of places, as (the answer, the refusal).
fn ids_of(chain: &Chain, places: &[(&str, &str)]) -> Value {
    let list: Vec<String> = places
        .iter()
        .map(|(account, path)| format!("{{account: {account:?}, path: {path:?}}}"))
        .collect();
    // (The text the Files client plugin sends: `client-plugin/src/node.rs`, `ids`.)
    pql(
        chain,
        &format!("query {{ ids(places: [{}]) }}", list.join(", ")),
    )
}

/// The content ids of a list of places in one question
/// (gofractally/psibase#2914): in the order asked, a miss null at its
/// place, a place asked twice answered twice; a folder's id is another
/// when a file two levels under it changes and the same when nothing
/// under it does; more than 64 places and a path that cannot be one
/// refuse the question whole.
#[psibase::test_case(packages("Ipfs"))]
fn the_ids_of_places_are_answered_in_order_and_a_folders_id_follows_what_is_under_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    a.grant(SHOP, 20_000).get()?;
    b.grant(SHOP, 20_000).get()?;
    let first = store(&chain, alice, b"first text");
    let second = store(&chain, alice, b"second text");
    let index = store(&chain, alice, b"index");
    let draft = store(&chain, alice, b"draft");
    let bobs = store(&chain, bob, b"bob's");
    a.setAppPath(SHOP, "kept/2026/letter".into(), first.to_string())
        .get()?;
    a.setAppPath(SHOP, "kept/index".into(), index.to_string())
        .get()?;
    a.setAppPath(SHOP, "drafts/one".into(), draft.to_string())
        .get()?;
    b.setAppPath(SHOP, "kept/index".into(), bobs.to_string())
        .get()?;
    chain.finish_block();
    let id_at = |path: &str| entry_at(&chain, alice, path).unwrap().cid.to_string();

    // In the order asked; a miss is null at its place; asked twice, answered twice;
    // a folder is answered by its id; an account with no files (a hashed name's number) has nothing.
    let reply = ids_of(
        &chain,
        &[
            ("alice", "/apps/shop/kept/index"),
            ("bob", "/apps/shop/kept/index"),
            ("alice", "/apps/shop/kept/missing"),
            ("alice", "/apps/shop/kept"),
            ("alice", "/apps/shop/kept/index"),
            ("#lahl5g6q6hxia", "/apps/shop/kept/index"),
            ("alice", "/apps/shop/kept/2026/letter"),
            ("bob", "/apps/shop/drafts"),
            // (A file is not a folder: nothing is under it.)
            ("alice", "/apps/shop/kept/index/x"),
        ],
    );
    assert!(reply.get("errors").is_none(), "{reply}");
    assert_eq!(
        reply["data"]["ids"],
        json!([
            index.to_string(),
            bobs.to_string(),
            null,
            id_at("/apps/shop/kept"),
            index.to_string(),
            null,
            first.to_string(),
            null,
            null
        ])
    );

    // A folder's id and what is under it.
    let watched = [
        ("alice", "/apps/shop"),
        ("alice", "/apps/shop/kept"),
        ("alice", "/apps/shop/kept/2026"),
        ("alice", "/apps/shop/kept/index"),
        ("alice", "/apps/shop/drafts"),
    ];
    let ids = |chain: &Chain| -> Vec<String> {
        let reply = ids_of(chain, &watched);
        assert!(reply.get("errors").is_none(), "{reply}");
        reply["data"]["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().expect("there").to_string())
            .collect()
    };
    let before = ids(&chain);
    // A file OUTSIDE `kept` changes: the app's folder has another id, `kept` and what is under it the same.
    a.setAppPath(SHOP, "drafts/one".into(), index.to_string())
        .get()?;
    chain.finish_block();
    let outside = ids(&chain);
    assert_ne!(outside[0], before[0]);
    assert_ne!(outside[4], before[4]);
    assert_eq!(outside[1..4], before[1..4]);
    // The same content put again two levels down: no id changes.
    a.setAppPath(SHOP, "kept/2026/letter".into(), first.to_string())
        .get()?;
    chain.finish_block();
    assert_eq!(ids(&chain), outside);
    // The file two levels down changes: `kept` and every folder above the file have another id.
    a.setAppPath(SHOP, "kept/2026/letter".into(), second.to_string())
        .get()?;
    chain.finish_block();
    let after = ids(&chain);
    assert_ne!(after[1], outside[1], "kept");
    assert_ne!(after[2], outside[2], "kept/2026");
    assert_ne!(after[0], outside[0]);
    assert_eq!(after[3], outside[3], "kept/index did not change");
    assert_eq!(after[4], outside[4], "drafts did not change");
    // Back to the first content: the first id of `kept` again. (Nothing
    // named the first content once the letter was the second: the store
    // released it, and a path is set only to what is stored. It is put
    // again, as an app's write puts it, and is the same content: the same id.)
    assert!(
        refused(a.setAppPath(SHOP, "kept/2026/letter".into(), first.to_string()))
            .contains("that is not stored")
    );
    assert_eq!(store(&chain, alice, b"first text"), first);
    a.setAppPath(SHOP, "kept/2026/letter".into(), first.to_string())
        .get()?;
    chain.finish_block();
    assert_eq!(ids(&chain)[1], before[1]);

    // 64 places are answered; 65 are refused, and nothing is answered.
    let many: Vec<(&str, &str)> = (0..65).map(|_| ("alice", "/apps/shop/kept")).collect();
    let reply = ids_of(&chain, &many[..64]);
    assert_eq!(reply["data"]["ids"].as_array().map(Vec::len), Some(64));
    let reply = ids_of(&chain, &many);
    assert!(
        reply["errors"].to_string().contains("at most 64"),
        "{reply}"
    );
    assert!(reply["data"]["ids"].is_null(), "{reply}");
    // A path that cannot be one, among places that are there: refused whole.
    let deep = ["n"; 17].join("/");
    let reply = ids_of(
        &chain,
        &[("alice", "/apps/shop/kept"), ("alice", deep.as_str())],
    );
    assert!(reply["errors"].to_string().contains("place 2"), "{reply}");
    assert!(reply["data"]["ids"].is_null(), "{reply}");
    Ok(())
}

// ---- the first grant of an app the account added (gofractally/psibase#2624) ----
//
// NEVER RUN (2026-12-21: a chain test needs every package of the chain built, and these were written on a
// machine that builds none). They must be run, and may need mending, before they count.

const CHAT: AccountNumber = account!("chat");
const ADDED: u64 = crate::apps::ADDED_QUOTA;

/// What the chain says of `app` in `user`'s files: (granted, quota, ended).
fn decided(chain: &Chain, user: &str, app: &str) -> (bool, u64, bool) {
    let seen = folder_of(chain, user, app);
    (
        seen["granted"].as_bool().unwrap(),
        number(&seen["quota"]),
        seen["ended"].as_bool().unwrap(),
    )
}

/// The faults: `grantFirst` giving anything but the service's own figure, giving it twice over what the
/// account decided, or failing the write it leads.
#[psibase::test_case(packages("Ipfs"))]
fn grant_first_gives_the_default_once_where_the_account_decided_nothing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let file = store(&chain, alice, &[1u8; 100]);
    assert_eq!(decided(&chain, "alice", "chat"), (false, 0, false));
    a.grantFirst(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, ADDED, false));
    assert_eq!(ADDED, 262_144);
    // The write it leads is held to it like any grant.
    a.setAppPath(CHAT, "settings".into(), file.to_string())
        .get()?;
    // Again: nothing, and no error. Of the sender's own files only.
    a.grantFirst(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, ADDED, false));
    assert_eq!(decided(&chain, "bob", "chat"), (false, 0, false));
    let _ = bob;
    // The null account is no app.
    assert!(refused(a.grantFirst(AccountNumber::new(0))).contains("name the app"));
    Ok(())
}

/// The fault: a grant the account ENDED coming back with no question, from any device: nothing but the
/// chain's own row is consulted here, which is what a second device, or one whose data was erased, has.
#[psibase::test_case(packages("Ipfs"))]
fn after_a_revoke_grant_first_gives_nothing_and_only_the_accounts_own_grant_gives_again(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let file = store(&chain, alice, &[1u8; 100]);
    a.grantFirst(CHAT).get()?;
    a.setAppPath(CHAT, "settings".into(), file.to_string())
        .get()?;
    // Stop: ended is written for an app with NO network default too.
    a.revoke(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (false, 0, true));
    // grantFirst: no error, and nothing. The write after it is refused, as a write with no grant is.
    a.grantFirst(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (false, 0, true));
    assert!(refused(a.setAppPath(CHAT, "more".into(), file.to_string())).contains("has no grant"));
    // An app never granted and then stopped is ended too.
    a.revoke(SHOP).get()?;
    a.grantFirst(SHOP).get()?;
    assert_eq!(decided(&chain, "alice", "shop"), (false, 0, true));
    // The account's own grant gives it again, and clears ended.
    a.grant(CHAT, 5000).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, 5000, false));
    a.setAppPath(CHAT, "more".into(), file.to_string()).get()?;
    Ok(())
}

/// The fault: `grantFirst`, which leads writes with no question, CUTTING (or raising) a quota the account
/// gave, or taking the place of the network's default for an app.
#[psibase::test_case(packages("Ipfs"))]
fn grant_first_changes_nothing_where_a_grant_or_a_default_is_there(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.grant(CHAT, 3 << 20).get()?;
    a.grantFirst(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, 3 << 20, false));
    // A smaller one, and one of nothing, are the account's decision too.
    a.grant(CHAT, 1000).get()?;
    a.grantFirst(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, 1000, false));
    a.grant(CHAT, 0).get()?;
    a.grantFirst(CHAT).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, 0, false));
    // The network's default for an app holds as it is: no row of the account's own is written over it.
    Wrapper::push_from(&chain, IPFS)
        .setDefault(SHOP, 1000)
        .get()?;
    a.grantFirst(SHOP).get()?;
    let seen = folder_of(&chain, "alice", "shop");
    assert_eq!(
        (number(&seen["quota"]), seen["byDefault"].as_bool()),
        (1000, Some(true))
    );
    Ok(())
}

/// What a grant of NOTHING means, which the README says (gofractally/psibase#2624, point 6): it is not a
/// revoke. The app can add nothing and may still take its files out; after `revoke` it can do neither.
#[psibase::test_case(packages("Ipfs"))]
fn a_quota_of_nothing_lets_the_app_take_files_out_and_add_none(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let file = store(&chain, alice, &[1u8; 100]);
    a.grant(CHAT, 1000).get()?;
    a.setAppPath(CHAT, "one".into(), file.to_string()).get()?;
    a.grant(CHAT, 0).get()?;
    assert_eq!(decided(&chain, "alice", "chat"), (true, 0, false));
    assert!(refused(a.setAppPath(CHAT, "two".into(), file.to_string())).contains("over the quota"));
    a.setAppPath(CHAT, "one".into(), String::new()).get()?;
    assert!(entry_at(&chain, alice, "/apps/chat/one").is_none());
    Ok(())
}
