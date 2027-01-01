//! On a simulated chain, over HTTP as a browser asks: WHAT IS PUBLISHED
//! (gofractally/psibase#3374; the head of `../lib.rs`).
//!
//! An account's pages are the folder its code entry of the kind
//! `psibase::SITE_KIND` names: the node's row beside the account's code,
//! written with `setcode.setEntry` by the account. The store serves them
//! ONLY WHILE WHAT IT HOLDS AS PUBLISHED IS WHAT THE ENTRY NAMES
//! (`followEntry` makes it hold the folder the entry names). Where the two
//! differ the account's address answers 404, "nothing is published here"
//! and why: never the folder the store followed last, never the folder at
//! a path of the account's files. So neither half publishes alone, in
//! either order, and a path is only where a folder is kept.
//!
//! `followEntry` takes nothing from its sender but the account's name:
//! anyone may send it, and it can make the store hold for an account only
//! the one folder that account's own entry names.

use super::*;
use psibase::services::setcode;

const HOST: &str = "psibase.io";
const VERSION: &str = "Psibase-Site-Version";

fn get(chain: &Chain, account: &str, target: &str) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: format!("{account}.{HOST}"),
            method: "GET".into(),
            target: target.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: Vec::new(),
        })
        .unwrap()
}

/// What the account's own address answers at `target`: the status, the
/// body, and the version (the folder's id) the reply says it is of.
fn at(chain: &Chain, account: &str, target: &str) -> (u16, String, String) {
    let reply = get(chain, account, target);
    (reply.status, body(&reply), header(&reply, VERSION))
}

fn front(chain: &Chain, account: &str) -> (u16, String, String) {
    at(chain, account, "/")
}

/// The page `page`, of the folder `id`.
fn served(id: &Cid, page: &str) -> (u16, String, String) {
    (200, page.to_string(), id.to_string())
}

/// The answer where nothing is published, and why: of no folder.
fn not_published(why: &str) -> (u16, String, String) {
    (
        404,
        format!("{}: {why}", crate::NOT_PUBLISHED),
        String::new(),
    )
}

/// The account has no pages here: what the http service answers for an
/// account nothing answers for, which is none of the store's answers.
fn no_pages(chain: &Chain, account: &str, when: &str) {
    let reply = get(chain, account, "/");
    assert_eq!(reply.status, 404, "{when}");
    assert!(
        body(&reply).contains("was not found") && !body(&reply).contains(crate::NOT_PUBLISHED),
        "{when}: {}",
        body(&reply)
    );
    assert_eq!(header(&reply, VERSION), "", "{when}");
}

fn follow(chain: &Chain, sender: AccountNumber, account: AccountNumber) -> ChainEmptyResult {
    Wrapper::push_from(chain, sender).followEntry(account)
}

/// The account's own `setEntry` for its pages with any 32 bytes.
fn name_hash(chain: &Chain, who: AccountNumber, hash: [u8; 32]) {
    setcode::Wrapper::push_from(chain, who)
        .setEntry(who, psibase::SITE_KIND, hash.into())
        .get()
        .unwrap();
}

/// A folder of one page that says `word`, and one file named after it.
fn pages(chain: &Chain, who: AccountNumber, word: &str) -> Cid {
    put_tree(
        chain,
        who,
        &[
            ("index.html", format!("<p>{word}</p>").as_bytes()),
            (&format!("{word}.txt"), word.as_bytes()),
        ],
    )
}

/// THE RULE. Each half alone, in either order, publishes nothing; the two
/// together publish exactly the folder the entry names; and where they
/// differ the answer is of no folder at all. The entry is the one of the
/// kind `psibase::SITE_KIND`: an entry of another kind is no entry of
/// pages, whatever it names.
#[psibase::test_case(packages("Ipfs"))]
fn an_accounts_pages_are_served_only_while_the_store_holds_as_published_what_its_entry_names(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    no_pages(&chain, "alice", "an account that published nothing");

    // THE PATH ALONE PUBLISHES NOTHING. The folder is at `/site` of her
    // files, kept there and read there as her files are.
    let one = pages(&chain, alice, "one");
    a.setPath("/site".into(), one.to_string()).get()?;
    chain.finish_block();
    no_pages(&chain, "alice", "a folder at /site, and no entry");
    assert_eq!(chain.get(IPFS, "/@alice/site/one.txt")?.status, 200);
    assert_eq!(
        (site_entry(&chain, alice), published(&chain, alice)),
        (None, None)
    );

    // AN ENTRY OF ANOTHER KIND IS NO ENTRY OF PAGES. Her entry of the next
    // kind names the very folder that is at the path: it publishes
    // nothing, and a follow, hers or a stranger's, takes hold of nothing
    // for it. (That entry stays for the rest of this test, beside the one
    // of her pages and after that one is removed.)
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, psibase::SITE_KIND + 1, one.digest.into())
        .get()?;
    chain.finish_block();
    no_pages(&chain, "alice", "an entry of another kind names the folder");
    follow(&chain, bob, alice).get()?;
    follow(&chain, alice, alice).get()?;
    chain.finish_block();
    assert_eq!(
        (site_entry(&chain, alice), published(&chain, alice)),
        (None, None),
        "an entry of another kind, followed"
    );
    no_pages(&chain, "alice", "an entry of another kind, followed");

    // THE ENTRY ALONE PUBLISHES NOTHING, though it names the very folder
    // that is at the path: the store holds nothing as published.
    set_entry(&chain, alice, Some(&one));
    chain.finish_block();
    assert_eq!(
        site_entry(&chain, alice).map(|id| id.to_string()),
        Some(one.to_string()),
        "the entry's hash is the digest of the folder's id: as a content id it is the id the store gave the folder"
    );
    assert_eq!(published(&chain, alice), None);
    for target in ["/", "/index.html", "/one.txt", "/nothing", "/a/b.css"] {
        assert_eq!(
            at(&chain, "alice", target),
            not_published(crate::ENTRY_FOLDER_NOT_HELD),
            "{target}"
        );
    }
    let reply = get(&chain, "alice", "/");
    assert_eq!(
        (
            reply.contentType.as_str(),
            header(&reply, "Cache-Control").as_str(),
            header(&reply, "X-Content-Type-Options").as_str(),
            header(&reply, "ETag").as_str()
        ),
        ("text/plain", "no-cache", "nosniff", ""),
        "plain words, not to be kept, and of no file"
    );

    // THE STORE FOLLOWS THE ENTRY: published.
    follow(&chain, alice, alice).get()?;
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(front(&chain, "alice"), served(&one, "<p>one</p>"));
    assert_eq!(at(&chain, "alice", "/one.txt"), served(&one, "one"));

    // THE PATH CHANGES, a file in place and a file more: her files are
    // version two, and what is served is version one, whole.
    put(&chain, alice, "/site/index.html", b"<p>two</p>");
    put(&chain, alice, "/site/two.txt", b"two");
    chain.finish_block();
    let two = entry_at(&chain, alice, "/site").unwrap().cid;
    assert_ne!(two, one);
    assert_eq!(
        body(&chain.get(IPFS, "/@alice/site/index.html")?),
        "<p>two</p>"
    );
    assert_eq!(front(&chain, "alice"), served(&one, "<p>one</p>"));
    assert_eq!(at(&chain, "alice", "/one.txt"), served(&one, "one"));
    assert_eq!(
        at(&chain, "alice", "/two.txt"),
        (404, "Not found".into(), one.to_string()),
        "a file of the path's folder only: version one's own not-found"
    );

    // followEntry SENT WITH THE ENTRY AS IT WAS, by her and by a stranger:
    // nothing changes.
    follow(&chain, alice, alice).get()?;
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(front(&chain, "alice"), served(&one, "<p>one</p>"));

    // THE ENTRY NAMES VERSION TWO, alone: nothing is published. Not
    // version one, which the store followed last and still holds; not
    // version two, which is at the path.
    set_entry(&chain, alice, Some(&two));
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    for target in ["/", "/one.txt", "/two.txt"] {
        assert_eq!(
            at(&chain, "alice", target),
            not_published(crate::ENTRY_FOLDER_NOT_HELD),
            "{target}"
        );
    }
    // ... and the store follows, sent by a stranger: version two.
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(two));
    assert_eq!(front(&chain, "alice"), served(&two, "<p>two</p>"));
    assert_eq!(at(&chain, "alice", "/two.txt"), served(&two, "two"));

    // AN ENTRY THAT NAMES NO FOLDER THE STORE HAS: followEntry is refused
    // in words and changes nothing, and nothing is published. (Version
    // one left her files and the store's hold: it is gone. A file's id is
    // stored, and is no folder.)
    for (what, hash) in [
        ("32 bytes that name nothing", [0x77u8; 32]),
        ("a folder that was released", one.digest),
        ("a stored file", core::sha256(b"two")),
    ] {
        name_hash(&chain, alice, hash);
        let fault = refused(follow(&chain, alice, alice));
        assert!(
            fault.contains(crate::ENTRY_FOLDER_NOT_HELD),
            "{what}: {fault}"
        );
        assert!(
            refused(follow(&chain, bob, alice)).contains(crate::ENTRY_FOLDER_NOT_HELD),
            "{what}: whoever sends it"
        );
        chain.finish_block();
        assert_eq!(published(&chain, alice), Some(two), "{what}");
        assert_eq!(
            front(&chain, "alice"),
            not_published(crate::ENTRY_FOLDER_NOT_HELD),
            "{what}"
        );
    }

    // THE ENTRY NAMES VERSION TWO AGAIN: it is served again, with no
    // follow, since the store held it all the while.
    set_entry(&chain, alice, Some(&two));
    chain.finish_block();
    assert_eq!(front(&chain, "alice"), served(&two, "<p>two</p>"));

    // THE ENTRY IS REMOVED, alone: nothing is published, and why is said.
    set_entry(&chain, alice, None);
    chain.finish_block();
    assert_eq!(
        (site_entry(&chain, alice), published(&chain, alice)),
        (None, Some(two))
    );
    for target in ["/", "/two.txt"] {
        assert_eq!(
            at(&chain, "alice", target),
            not_published(crate::ENTRY_NAMES_NO_PAGES),
            "{target}"
        );
    }
    // ... and the store follows: it holds nothing for her, and she has no
    // pages here. Her files are as they were.
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert_eq!(published(&chain, alice), None);
    no_pages(&chain, "alice", "the entry removed, and followed");
    assert_eq!(entry_at(&chain, alice, "/site").unwrap().cid, two);

    // No entry and nothing held: followEntry does nothing, and is not refused.
    follow(&chain, alice, alice).get()?;
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert_eq!(rows::<Published, PublishedTable>(&chain), 0);
    no_pages(&chain, "alice", "followed again with no entry");
    every_count_is_exact(&chain, "at the end");
    Ok(())
}

/// The folder an account published is kept whole by the store's own hold,
/// whatever becomes of the account's files, and is released when the
/// store lets go of it.
#[psibase::test_case(packages("Ipfs"))]
fn the_published_folder_stays_whole_whatever_the_accounts_files_become_and_is_released_when_let_go(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let files: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>kept</p>"),
        ("docs/a.txt", b"a file"),
        ("docs/deep/b.txt", b"b file"),
    ];
    let id = put_tree(&chain, alice, &files);
    a.setPath("/site".into(), id.to_string()).get()?;
    assert_eq!(publish_site(&chain, alice), id);
    chain.finish_block();
    assert_eq!(
        folder(&chain, &id).unwrap().refs,
        2,
        "her files name it, and the store's published row does"
    );
    let whole = |when: &str| {
        assert_eq!(front(&chain, "alice"), served(&id, "<p>kept</p>"), "{when}");
        assert_eq!(
            at(&chain, "alice", "/docs/a.txt"),
            served(&id, "a file"),
            "{when}"
        );
        assert_eq!(
            at(&chain, "alice", "/docs/deep/b.txt"),
            served(&id, "b file"),
            "{when}"
        );
        everything_named_is_whole(&chain, when);
    };
    whole("published");

    // HER FILES CHANGE IN PLACE: the folder she published left her files
    // (the path names a newer one), and the published row alone holds it.
    put(&chain, alice, "/site/index.html", b"<p>newer</p>");
    a.unpin("/site/docs".into()).get()?;
    chain.finish_block();
    assert_eq!(folder(&chain, &id).unwrap().refs, 1);
    whole("after her files changed in place");

    // The folder is taken out of her files altogether, and another put there.
    a.unpin("/site".into()).get()?;
    chain.finish_block();
    whole("after /site was taken out of her files");
    let other = pages(&chain, alice, "other");
    a.setPath("/site".into(), other.to_string()).get()?;
    chain.finish_block();
    whole("after another folder was put at /site");
    every_count_is_exact(&chain, "while only the published row holds the folder");

    // THE STORE LETS GO (the entry is removed, and followed, in one
    // transaction): the folder is released with everything only it named.
    assert_eq!(
        in_one_transaction(
            &chain,
            vec![
                setcode::Wrapper::pack_from(alice).setEntry(
                    alice,
                    psibase::SITE_KIND,
                    [0u8; 32].into()
                ),
                Wrapper::pack_from(alice).followEntry(alice),
            ]
        ),
        None
    );
    chain.finish_block();
    assert!(folder(&chain, &id).is_none(), "the folder is released");
    for (_, bytes) in &files {
        assert!(chunk(&chain, bytes).is_none(), "and so are its files");
    }
    assert_eq!(rows::<Published, PublishedTable>(&chain), 0);
    no_pages(&chain, "alice", "after the store let go");
    every_count_is_exact(&chain, "after the published folder was let go");
    Ok(())
}

/// ANYONE MAY SEND `followEntry`, AND IT CAN DO ONE THING: make the store
/// hold, for the account it names, the one folder that account's entry
/// names now. Whatever the entry is set to in between, however often and
/// in whatever order a stranger sends it, the account holds one folder,
/// its address serves that folder and no other, and nobody else's pages
/// change.
#[psibase::test_case(packages("Ipfs"))]
fn a_strangers_follow_entry_makes_the_store_hold_the_one_folder_the_accounts_entry_names_and_nothing_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    // Three folders of hers, each kept under a name of its own; none is at `/site`.
    let words = ["one", "two", "three"];
    let mut ids = Vec::new();
    for word in words {
        let id = pages(&chain, alice, word);
        a.setPath(format!("/{word}"), id.to_string()).get()?;
        ids.push(id);
    }
    // Bob's own pages.
    let bobs = pages(&chain, bob, "bob");
    b.setPath("/site".into(), bobs.to_string()).get()?;
    publish_site(&chain, bob);
    chain.finish_block();

    // She has no entry: a stranger's followEntry does nothing.
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert_eq!(published(&chain, alice), None);
    no_pages(&chain, "alice", "no entry, followed by a stranger");

    for (step, n) in [0, 1, 1, 2, 0, 2, 1].into_iter().enumerate() {
        set_entry(&chain, alice, Some(&ids[n]));
        // (Once, twice or three times; the second and third change nothing.)
        for _ in 0..=step % 3 {
            follow(&chain, bob, alice).get()?;
        }
        chain.finish_block();
        let when = format!("step {step}");
        assert_eq!(published(&chain, alice), Some(ids[n]), "{when}");
        assert_eq!(
            rows::<Published, PublishedTable>(&chain),
            2,
            "{when}: one row for her and one for bob"
        );
        assert_eq!(
            front(&chain, "alice"),
            served(&ids[n], &format!("<p>{}</p>", words[n])),
            "{when}"
        );
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(
                folder(&chain, id).unwrap().refs,
                if i == n { 2 } else { 1 },
                "{when}: {} is held by its name in her files, and once more only while her entry names it",
                words[i]
            );
        }
        assert_eq!(
            front(&chain, "bob"),
            served(&bobs, "<p>bob</p>"),
            "{when}: bob's pages are his"
        );
    }

    // A FOLDER THAT LEFT HER FILES IS HELD ONLY WHILE HER ENTRY NAMES IT.
    // (Her entry names `two` now.)
    a.unpin("/two".into()).get()?;
    chain.finish_block();
    assert_eq!(folder(&chain, &ids[1]).unwrap().refs, 1);
    assert_eq!(front(&chain, "alice"), served(&ids[1], "<p>two</p>"));
    set_entry(&chain, alice, Some(&ids[0]));
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert!(
        folder(&chain, &ids[1]).is_none(),
        "the folder before is let go of: she holds one"
    );
    assert_eq!(front(&chain, "alice"), served(&ids[0], "<p>one</p>"));

    // ... and a stranger cannot bring it back, nor make her pages anything
    // her entry does not name: where the entry names what the store has
    // not, his followEntry is refused and what the store held stays held.
    set_entry(&chain, alice, Some(&ids[1]));
    assert!(refused(follow(&chain, bob, alice)).contains(crate::ENTRY_FOLDER_NOT_HELD));
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(ids[0]));
    assert_eq!(
        front(&chain, "alice"),
        not_published(crate::ENTRY_FOLDER_NOT_HELD)
    );
    assert_eq!(front(&chain, "bob"), served(&bobs, "<p>bob</p>"));
    every_count_is_exact(&chain, "at the end");
    Ok(())
}

/// LETTING GO OF A PUBLISHED FOLDER ENDS THAT ONE HOLD. A folder another
/// account, or another path, or another account's published row still
/// names stays stored, whole, and is released only when the last of them
/// lets go.
#[psibase::test_case(packages("Ipfs"))]
fn letting_go_of_a_published_folder_ends_that_hold_and_no_other(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let shared = put_tree(
        &chain,
        alice,
        &[("index.html", b"<p>shared</p>"), ("docs/a.txt", b"a file")],
    );
    a.setPath("/site".into(), shared.to_string()).get()?;
    publish_site(&chain, alice);
    // She keeps it under another name too; bob names the same folder in
    // his files, and publishes it as his pages.
    a.cp("/site".into(), "/kept".into()).get()?;
    b.setPath("/copy".into(), shared.to_string()).get()?;
    publish_folder(&chain, bob, &shared);
    chain.finish_block();
    assert_eq!(
        folder(&chain, &shared).unwrap().refs,
        5,
        "her /site, her /kept, her published row, bob's /copy, bob's published row"
    );

    // SHE PUBLISHES ANOTHER FOLDER: her path and her published row let go.
    let other = pages(&chain, alice, "other");
    a.setPath("/site".into(), other.to_string()).get()?;
    publish_site(&chain, alice);
    chain.finish_block();
    assert_eq!(folder(&chain, &shared).unwrap().refs, 3);
    assert_eq!(front(&chain, "alice"), served(&other, "<p>other</p>"));
    let still_there = |when: &str| {
        assert_eq!(
            front(&chain, "bob"),
            served(&shared, "<p>shared</p>"),
            "{when}"
        );
        assert_eq!(
            at(&chain, "bob", "/docs/a.txt"),
            served(&shared, "a file"),
            "{when}"
        );
        everything_named_is_whole(&chain, when);
    };
    still_there("after she published another folder");
    assert_eq!(body(&chain.get(IPFS, "/@alice/kept/docs/a.txt")?), "a file");
    assert_eq!(body(&chain.get(IPFS, "/@bob/copy/docs/a.txt")?), "a file");

    // The names go, one after the other: bob's published row alone holds it.
    a.unpin("/kept".into()).get()?;
    b.unpin("/copy".into()).get()?;
    chain.finish_block();
    assert_eq!(folder(&chain, &shared).unwrap().refs, 1);
    still_there("after every path that named it was taken out");

    // She removes her pages: her folder goes, bob's is not touched.
    set_entry(&chain, alice, None);
    follow(&chain, alice, alice).get()?;
    a.unpin("/site".into()).get()?;
    chain.finish_block();
    assert!(folder(&chain, &other).is_none());
    still_there("after she removed her own pages");
    every_count_is_exact(&chain, "while bob's published row holds the folder");

    // The last hold ends: now it is released.
    set_entry(&chain, bob, None);
    follow(&chain, alice, bob).get()?;
    chain.finish_block();
    assert!(folder(&chain, &shared).is_none());
    assert!(chunk(&chain, b"a file").is_none());
    no_pages(&chain, "bob", "after the last hold ended");
    every_count_is_exact(&chain, "at the end");
    Ok(())
}

/// What the supervisor asks before it uses a plugin file it kept
/// (`POST /plugin-ids`) is answered from what is PUBLISHED, by the same
/// rule as the pages: the id of the file in the folder the entry names,
/// where the store holds that folder as published; null otherwise, and
/// never the file at a path of the account's files.
#[psibase::test_case(packages("Ipfs"))]
fn the_id_of_a_plugin_file_is_answered_from_what_is_published_and_from_no_path(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let (wasm1, wasm2): (&[u8], &[u8]) = (b"\0asm one", b"\0asm two");
    let asked = || -> serde_json::Value {
        let reply = chain
            .http(&HttpRequest {
                host: format!("ipfs.{HOST}"),
                method: "POST".into(),
                target: "/plugin-ids".into(),
                contentType: "application/json".into(),
                body: br#"{"files":[{"site":"alice","path":"/plugin.wasm"}]}"#
                    .to_vec()
                    .into(),
                headers: Vec::new(),
            })
            .unwrap();
        assert_eq!(reply.status, 200);
        serde_json::from_slice(&reply.body).unwrap()
    };
    let id = |wasm: &[u8]| serde_json::json!({ "ids": [core::handle_of(wasm).to_string()] });
    let none = serde_json::json!({ "ids": [null] });

    // At the path, with no entry: not answered.
    let one = put_tree(
        &chain,
        alice,
        &[("index.html", b"<p>one</p>"), ("plugin.wasm", wasm1)],
    );
    a.setPath("/site".into(), one.to_string()).get()?;
    chain.finish_block();
    assert_eq!(asked(), none);
    // The entry alone: not answered.
    set_entry(&chain, alice, Some(&one));
    chain.finish_block();
    assert_eq!(asked(), none);
    // Published: the id of the file, which is the tag its address serves.
    follow(&chain, alice, alice).get()?;
    chain.finish_block();
    assert_eq!(asked(), id(wasm1));
    assert_eq!(
        header(&get(&chain, "alice", "/plugin.wasm"), "ETag"),
        format!("\"{}\"", core::handle_of(wasm1))
    );

    // The file changes at the path: the answer is of what is published.
    put(&chain, alice, "/site/plugin.wasm", wasm2);
    chain.finish_block();
    assert_eq!(asked(), id(wasm1));
    // The entry names the newer folder, alone: nothing is published, and
    // neither file's id is answered.
    let two = entry_at(&chain, alice, "/site").unwrap().cid;
    set_entry(&chain, alice, Some(&two));
    chain.finish_block();
    assert_eq!(asked(), none);
    follow(&chain, alice, alice).get()?;
    chain.finish_block();
    assert_eq!(asked(), id(wasm2));
    Ok(())
}

/// A FOLDER WHOSE RELEASE HAS BEGUN IS NOT A FOLDER THE STORE HAS WHOLE,
/// and the store does not take it as published. A folder of more names
/// than one call lets go of is let go by its only holder: its release
/// begins and is not done, so its row is still there and part of what it
/// names is let go of already. An entry that names it publishes nothing:
/// the follow is refused, whoever sends it, and takes no hold. The same
/// folder stored whole again is published by the same follow.
// FAULT: the follow takes any folder that has a row, so the store holds
// as published, and serves, a folder part of which is being removed.
#[psibase::test_case(packages("Ipfs"))]
fn an_entry_that_names_a_folder_whose_release_has_begun_is_not_followed(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    // More names than one call's steps of releasing, all of one small
    // file, and a front page.
    const PAGE: &[u8] = b"<p>many</p>";
    let many = crate::INLINE_STEPS as usize + 50;
    let link = |bytes: &[u8]| core::file_link(&[(core::sha256(bytes), bytes.len() as u32)]).1;
    let (page, file) = (store(&chain, alice, PAGE), store(&chain, alice, b"x"));
    let mut list: Vec<(String, Cid, u64)> = (0..many)
        .map(|i| (format!("f{i:04}"), file, link(b"x")))
        .collect();
    list.push(("index.html".to_string(), page, link(PAGE)));
    let specs = core::build_folders(&list, &[]).unwrap();
    let big = put_specs(&chain, alice, &specs);
    chain.finish_block();
    let row =
        |chain: &Chain| folder(chain, &big).map(|f| (f.entries as usize, f.refs, f.releasing));
    assert_eq!(
        row(&chain),
        Some((many + 1, 1, false)),
        "stored whole, held by its uploader alone"
    );

    // ITS ONLY HOLDER LETS GO. The release begins in that action, and its
    // steps do not reach the end of the folder: the row stays, marked.
    a.unhold(vec![big.to_string()]).get()?;
    chain.finish_block();
    let begun = Some((many + 1, 0, true));
    assert_eq!(row(&chain), begun, "its release has begun and is not done");

    // HER ENTRY NAMES IT: nothing is published, and the follow is refused.
    set_entry(&chain, alice, Some(&big));
    chain.finish_block();
    for sender in [alice, bob] {
        let fault = refused(follow(&chain, sender, alice));
        assert!(
            fault.contains(crate::ENTRY_FOLDER_NOT_HELD),
            "{sender}: {fault}"
        );
    }
    chain.finish_block();
    assert_eq!(published(&chain, alice), None);
    assert_eq!(row(&chain), begun, "the refused follow took no hold of it");
    assert_eq!(
        front(&chain, "alice"),
        not_published(crate::ENTRY_FOLDER_NOT_HELD)
    );

    // THE RELEASE ENDS: the folder is gone, and the follow is refused as
    // for any hash the store has no folder of.
    let mut calls = 0;
    while a.collect(crate::INLINE_STEPS).get()? {
        calls += 1;
        assert!(calls < 16, "the release ends");
    }
    chain.finish_block();
    assert_eq!(row(&chain), None);
    assert!(refused(follow(&chain, bob, alice)).contains(crate::ENTRY_FOLDER_NOT_HELD));

    // STORED WHOLE AGAIN (its files first: they went with the folder that
    // alone held them), it is the folder the entry names: the same follow,
    // from a stranger, publishes it.
    assert_eq!(
        (store(&chain, alice, PAGE), store(&chain, alice, b"x")),
        (page, file)
    );
    assert_eq!(put_specs(&chain, alice, &specs), big);
    follow(&chain, bob, alice).get()?;
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(big));
    assert_eq!(
        front(&chain, "alice"),
        served(&big, std::str::from_utf8(PAGE).unwrap())
    );
    every_count_is_exact(&chain, "at the end");
    Ok(())
}

/// What the store's pql door says of an account's website in the one
/// question the Files client plugin asks (`client-plugin/src/node.rs`,
/// `site`): the id of the folder KEPT at `/site` of its files, and the id
/// of the folder its address SHOWS.
fn kept_and_shown(chain: &Chain, account: &str) -> (Option<String>, Option<String>) {
    let reply = super::apps::pql(
        chain,
        &format!(
            "query {{ ids(places: [{{account: {account:?}, path: \"/site\"}}]) \
             siteShown(account: {account:?}) }}"
        ),
    );
    let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
    assert!(reply["errors"].is_null(), "{reply}");
    (
        text(&reply["data"]["ids"][0]),
        text(&reply["data"]["siteShown"]),
    )
}

/// WHAT IS SHOWN IS ASKED APART FROM WHAT IS KEPT. The door's `siteShown`
/// answers the folder an account's address is served from by the one rule
/// (its entry, and what the store holds as published): the same id, in
/// the same form, that `ids` gives for the folder while it is at `/site`,
/// and none wherever the address serves no folder. It follows no path:
/// the folder kept at `/site` changes and the answer stays; and it is no
/// half of the rule alone: an entry that the store has not followed, and
/// a folder the store still holds for an entry that names another, both
/// answer none.
// FAULT: the answer is the folder at `/site`; or the store's `Published`
// row alone, so that a folder is said to be shown while the entry names
// another and the address answers 404.
#[psibase::test_case(packages("Ipfs"))]
fn the_door_says_what_an_address_shows_apart_from_what_is_kept_at_site(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let id = |cid: &Cid| Some(cid.to_string());
    assert_eq!(kept_and_shown(&chain, "alice"), (None, None));

    // Kept, and not published.
    let one = pages(&chain, alice, "one");
    a.setPath("/site".into(), one.to_string()).get()?;
    chain.finish_block();
    assert_eq!(kept_and_shown(&chain, "alice"), (id(&one), None));

    // The entry alone: still nothing is shown.
    set_entry(&chain, alice, Some(&one));
    chain.finish_block();
    assert_eq!(kept_and_shown(&chain, "alice"), (id(&one), None));

    // Followed: shown, and the same as kept, id for id.
    follow(&chain, alice, alice).get()?;
    chain.finish_block();
    assert_eq!(kept_and_shown(&chain, "alice"), (id(&one), id(&one)));
    assert_eq!(front(&chain, "alice"), served(&one, "<p>one</p>"));

    // The files change: kept is another folder, shown is as it was.
    let two = pages(&chain, alice, "two");
    a.setPath("/site".into(), two.to_string()).get()?;
    chain.finish_block();
    assert_eq!(kept_and_shown(&chain, "alice"), (id(&two), id(&one)));
    assert_eq!(front(&chain, "alice"), served(&one, "<p>one</p>"));

    // The entry names the new folder and the store still holds the old
    // one: the address serves no folder, and none is said to be shown.
    set_entry(&chain, alice, Some(&two));
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(
        front(&chain, "alice"),
        not_published(crate::ENTRY_FOLDER_NOT_HELD)
    );
    assert_eq!(kept_and_shown(&chain, "alice"), (id(&two), None));

    // Followed: the new folder is shown.
    follow(&chain, alice, alice).get()?;
    chain.finish_block();
    assert_eq!(kept_and_shown(&chain, "alice"), (id(&two), id(&two)));

    // The folder leaves her files and stays published: nothing is kept,
    // and what is shown is as it was.
    a.unpin("/site".into()).get()?;
    chain.finish_block();
    assert_eq!(kept_and_shown(&chain, "alice"), (None, id(&two)));
    assert_eq!(front(&chain, "alice"), served(&two, "<p>two</p>"));
    Ok(())
}
