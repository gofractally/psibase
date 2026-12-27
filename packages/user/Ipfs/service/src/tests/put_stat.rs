//! On a simulated chain: what a service needs of the store inside its own
//! action (gofractally/psibase#2592). `put` is `putChunks` of one chunk and
//! `setPath` in one step and gives the same id; `stat` says what is stored
//! under ids, in order, from the small rows; `contentType` is the site's
//! table; a file asked by its id with `?filename=` is answered as a file of
//! that name in a folder is; and an app's server answers, on its own host,
//! one file of its own folder in a person's files (`serveAppFile`).

use super::*;
use crate::Stat;

fn ask(chain: &Chain, account: &str, target: &str) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: format!("{account}.psibase.io"),
            method: "GET".into(),
            target: target.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: Vec::new(),
        })
        .unwrap()
}

fn work_waiting(chain: &Chain) -> usize {
    rows::<Work, WorkTable>(chain)
}

#[psibase::test_case(packages("Ipfs"))]
fn put_gives_the_id_the_same_bytes_have_when_put_as_a_chunk_and_set_at_a_path(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    // No bytes, one byte, a whole chunk: each is the id the IPFS tools
    // compute (`VECTORS`), and the id of the other way of storing it.
    for (i, (size, vector)) in VECTORS[..3].iter().enumerate() {
        let bytes = core::pattern(*size);
        let path = format!("/file{i}");
        let id = a.put(path.clone(), bytes.clone(), core::OBJECTIVE).get()?;
        assert_eq!(&id, vector, "{size} bytes: the id the IPFS tools give");
        let other = put(&chain, bob, &path, &bytes);
        assert_eq!(id, other.to_string(), "{size} bytes: the id of putChunks");
        // The same entry, and the same row of the one chunk: counted once,
        // by the one folder that is both accounts' files (the same files
        // are the same folder, which the two top rows name).
        assert_eq!(
            entry_at(&chain, alice, &path),
            entry_at(&chain, bob, &path),
            "{size} bytes"
        );
        let row = chunk(&chain, &bytes).unwrap();
        assert_eq!(
            (row.size as usize, row.refs, row.tier),
            (*size, 1, core::OBJECTIVE)
        );
        assert_eq!(
            bytes_in(&chain, DbId::Service, &core::sha256(&bytes)).as_deref(),
            Some(&bytes[..])
        );
    }
    // The same files are the same folder: the two accounts' files are one id.
    assert_eq!(root_of(&chain, alice), root_of(&chain, bob));
    assert!(root_of(&chain, alice).is_some());
    // Nothing is left held: the path names it.
    assert_eq!(rows::<Hold, HoldTable>(&chain), 0);
    every_count_is_exact(&chain, "after the puts");

    // Replicated: the same id, and the bytes where no transaction reads them.
    let apart = b"kept apart".to_vec();
    let id = a
        .put("/apart".into(), apart.clone(), core::REPLICATED)
        .get()?;
    assert_eq!(id, Cid::of_chunk(&apart).to_string());
    assert_eq!(chunk(&chain, &apart).unwrap().tier, core::REPLICATED);
    assert!(bytes_in(&chain, DbId::Service, &core::sha256(&apart)).is_none());
    assert_eq!(
        bytes_in(&chain, DbId::WriteOnly, &core::sha256(&apart)).as_deref(),
        Some(&apart[..])
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn put_refuses_more_than_one_chunk_and_what_set_path_refuses_and_stores_nothing_then(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let over = core::pattern(CHUNK + 1);
    let said = a
        .put("/big".into(), over.clone(), core::OBJECTIVE)
        .trace
        .error_text()
        .expect("the action was refused");
    assert!(said.contains("at most 1048576 bytes"), "{said}");
    assert!(root_of(&chain, alice).is_none());
    assert_eq!(rows::<Chunk, ChunkTable>(&chain), 0);

    let said = a
        .put("/x".into(), b"x".to_vec(), 2)
        .trace
        .error_text()
        .expect("the action was refused");
    assert!(said.contains("a tier is 0"), "{said}");
    // The folder above must be there, as for setPath: and the chunk is not kept.
    let said = a
        .put("/no/such/x".into(), b"x".to_vec(), core::OBJECTIVE)
        .trace
        .error_text()
        .expect("the action was refused");
    assert!(said.contains("there is no folder no"), "{said}");
    // An account's whole files are a folder, never a file.
    let said = a
        .put("/".into(), b"x".to_vec(), core::OBJECTIVE)
        .trace
        .error_text()
        .expect("the action was refused");
    assert!(said.contains("an account's files are a folder"), "{said}");
    assert_eq!(rows::<Chunk, ChunkTable>(&chain), 0);
    assert_eq!(rows::<Hold, HoldTable>(&chain), 0);

    // A whole chunk is not over.
    a.put("/whole".into(), over[..CHUNK].to_vec(), core::OBJECTIVE)
        .get()?;
    assert_eq!(
        entry_at(&chain, alice, "/whole").unwrap().tsize,
        CHUNK as u64
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn put_replaces_what_was_at_the_path_and_releases_it_in_the_same_action_and_unpin_removes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let (old, new, shared) = (b"the old picture", b"the new picture", b"bob has it too");
    a.mkdir("/pics".into()).get()?;
    a.put("/pics/me".into(), old.to_vec(), core::OBJECTIVE)
        .get()?;
    assert_eq!(chunk(&chain, old).unwrap().refs, 1);

    // One action: the path names the new file, and the old one, which
    // nothing else names, is gone (its row and its bytes), with nothing
    // left waiting for a `collect`.
    let id = a
        .put("/pics/me".into(), new.to_vec(), core::OBJECTIVE)
        .get()?;
    let entry = entry_at(&chain, alice, "/pics/me").unwrap();
    assert_eq!(
        (entry.cid.to_string(), entry.kind, entry.tsize),
        (id, FILE, new.len() as u64)
    );
    assert_eq!(
        entries_of(
            &chain,
            &entry_at(&chain, alice, "/pics").unwrap().cid.digest
        )
        .len(),
        1
    );
    assert!(chunk(&chain, old).is_none(), "the old file's row is gone");
    assert!(bytes_in(&chain, DbId::Service, &core::sha256(old)).is_none());
    assert_eq!(work_waiting(&chain), 0);
    every_count_is_exact(&chain, "after the replacement");

    // What something else names stays: only alice's name for it goes.
    put(&chain, bob, "/kept", shared);
    a.put("/pics/me".into(), shared.to_vec(), core::OBJECTIVE)
        .get()?;
    assert!(chunk(&chain, new).is_none());
    assert_eq!(chunk(&chain, shared).unwrap().refs, 2);
    a.put("/pics/me".into(), new.to_vec(), core::OBJECTIVE)
        .get()?;
    assert_eq!(chunk(&chain, shared).unwrap().refs, 1);

    // The same bytes again: nothing changes, and nothing is lost.
    let root = root_of(&chain, alice);
    a.put("/pics/me".into(), new.to_vec(), core::OBJECTIVE)
        .get()?;
    assert_eq!(root_of(&chain, alice), root);
    assert_eq!(chunk(&chain, new).unwrap().refs, 1);

    // Removal is `unpin`: the name is gone, and the file with it, in that action.
    a.unpin("/pics/me".into()).get()?;
    assert!(entry_at(&chain, alice, "/pics/me").is_none());
    assert!(chunk(&chain, new).is_none());
    assert!(bytes_in(&chain, DbId::Service, &core::sha256(new)).is_none());
    assert_eq!(work_waiting(&chain), 0);
    every_count_is_exact(&chain, "at the end");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn stat_answers_in_the_order_asked_with_nothing_for_what_is_not_stored_whole(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let small = Cid::parse(
        &a.put("/small".into(), b"12345".to_vec(), core::OBJECTIVE)
            .get()?,
    )
    .unwrap();
    // Two chunks and a node: the size is the whole file's, not a chunk's
    // and not the node's.
    let large = core::pattern(CHUNK + 300);
    let big = put(&chain, alice, "/big", &large);
    assert!(!big.is_raw());
    let apart = Cid::parse(
        &a.put("/apart".into(), b"replicated".to_vec(), core::REPLICATED)
            .get()?,
    )
    .unwrap();
    a.mkdir("/folder".into()).get()?;
    a.put("/folder/in".into(), b"inside".to_vec(), core::OBJECTIVE)
        .get()?;
    let folder = entry_at(&chain, alice, "/folder").unwrap().cid;
    let never = Cid::of_chunk(b"never stored");
    let never_node = Cid::node(core::sha256(b"no node"));

    let file = |size: usize, tier: u8| {
        Some(Stat {
            kind: FILE,
            size: size as u64,
            tier,
        })
    };
    let ids = |list: &[Cid]| list.iter().map(|cid| cid.to_string()).collect::<Vec<_>>();
    // Asked by another account: what is stored is anyone's to ask about.
    let said = b
        .stat(ids(&[never, big, folder, small, never_node, apart, small]))
        .get()?;
    assert_eq!(
        said,
        vec![
            None,
            file(CHUNK + 300, core::OBJECTIVE),
            Some(Stat {
                kind: FOLDER,
                size: 0,
                tier: core::OBJECTIVE
            }),
            file(5, core::OBJECTIVE),
            None,
            // A replicated file's size and tier are on its row: known here.
            file(10, core::REPLICATED),
            file(5, core::OBJECTIVE),
        ]
    );
    // The other order is the other answer; text that is no id is nothing.
    assert_eq!(
        b.stat(vec![small.to_string(), "junk".into(), big.to_string()])
            .get()?,
        vec![file(5, 0), None, file(CHUNK + 300, 0)]
    );
    assert_eq!(b.stat(Vec::new()).get()?, Vec::new());
    // A chunk of the large file is a chunk: its own size.
    assert_eq!(
        b.stat(ids(&[Cid::of_chunk(&large[CHUNK..])])).get()?,
        vec![file(300, 0)]
    );

    // 64 at most.
    let many = |n: usize| vec![small.to_string(); n];
    assert_eq!(b.stat(many(64)).get()?, vec![file(5, 0); 64]);
    let said = b
        .stat(many(65))
        .trace
        .error_text()
        .expect("the action was refused");
    assert!(said.contains("at most 64 content ids"), "{said}");

    // Taken out of the files: not stored any more.
    a.unpin("/big".into()).get()?;
    a.unpin("/small".into()).get()?;
    assert_eq!(
        b.stat(ids(&[big, small, apart])).get()?,
        vec![None, None, file(10, 1)]
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "IpfsSiteTest"))]
fn a_service_that_puts_bytes_in_its_own_action_sees_its_file_in_that_action(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let app = account!("site-app");
    let bytes = b"a picture, say".to_vec();
    let never = Cid::of_chunk(b"never stored").to_string();
    // Alice sends the action; the service is the store's sender.
    let said = site_app::Wrapper::push_from(&chain, alice)
        .keep("/kept.bin".into(), bytes.clone(), never)
        .get()?;
    let id = Cid::of_chunk(&bytes);
    assert_eq!(
        said,
        vec![
            id.to_string(),
            format!("{FILE} {} {}", bytes.len(), core::OBJECTIVE),
            "none".to_string()
        ]
    );
    // In the SERVICE's files, and not in the files of who sent the action.
    assert_eq!(entry_at(&chain, app, "/kept.bin").unwrap().cid, id);
    assert!(root_of(&chain, alice).is_none());
    assert_eq!(chunk(&chain, &bytes).unwrap().refs, 1);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn content_type_is_the_type_an_accounts_site_serves_a_file_of_that_name_with(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/site".into()).get()?;
    for name in ["logo.png", "index.html", "data.unknown"] {
        a.put(format!("/site/{name}"), name.as_bytes().to_vec(), 0)
            .get()?;
    }
    publish_site(&chain, alice);
    chain.finish_block();
    for (name, expected) in [
        ("logo.png", "image/png"),
        ("index.html", "text/html"),
        ("data.unknown", "application/octet-stream"),
    ] {
        let served = ask(&chain, "alice", &format!("/{name}"));
        assert_eq!(served.status, 200, "{name}");
        let said = a.contentType(name.into()).get()?;
        assert_eq!(said, served.contentType.to_string(), "{name}");
        assert_eq!(said, expected, "{name}");
    }
    Ok(())
}

// ---- by id, with a name ----

/// Everything of a reply, to compare two.
fn whole(reply: &HttpReply) -> (u16, String, Vec<(String, String)>, Vec<u8>) {
    let mut headers: Vec<(String, String)> = reply
        .headers
        .iter()
        .map(|h| (h.name.to_string(), h.value.to_string_lossy().to_string()))
        .collect();
    headers.sort();
    (
        reply.status,
        reply.contentType.to_string(),
        headers,
        reply.body.to_vec(),
    )
}

#[psibase::test_case(packages("Ipfs"))]
fn a_file_asked_by_its_id_with_a_filename_is_answered_as_a_file_of_that_name_in_a_folder_is(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let bytes = b"<script>alert(1)</script>";
    a.mkdir("/pics".into()).get()?;
    let id = a
        .put("/pics/a.png".into(), bytes.to_vec(), core::OBJECTIVE)
        .get()?;
    a.cp("/pics/a.png".into(), "/pics/a.html".into()).get()?;
    a.cp("/pics/a.png".into(), "/pics/a.svg".into()).get()?;
    a.cp("/pics/a.png".into(), "/pics/a.wasm".into()).get()?;
    a.cp("/pics/a.png".into(), "/pics/plain".into()).get()?;
    chain.finish_block();
    let folder = entry_at(&chain, alice, "/pics").unwrap().cid;

    // Whatever the name: exactly the reply of the file of that name under
    // a folder's id (status, type, every header, body).
    for name in ["a.png", "a.html", "a.svg", "a.wasm", "plain"] {
        let by_name = ask(&chain, "ipfs", &format!("/ipfs/{folder}/{name}"));
        let with_filename = ask(&chain, "ipfs", &format!("/ipfs/{id}?filename={name}"));
        assert_eq!(by_name.status, 200, "{name}");
        assert_eq!(whole(&with_filename), whole(&by_name), "{name}");
        assert_eq!(
            (
                header(&with_filename, "Content-Security-Policy").as_str(),
                header(&with_filename, "X-Content-Type-Options").as_str(),
                header(&with_filename, "Access-Control-Allow-Origin").as_str(),
            ),
            ("sandbox; default-src 'none'", "nosniff", "*"),
            "{name}"
        );
    }
    let png = ask(&chain, "ipfs", &format!("/ipfs/{id}?filename=a.png"));
    assert_eq!(png.contentType.as_str(), "image/png");
    assert_eq!(&png.body[..], bytes);
    // A stored page is never a page of this host: its text.
    let html = ask(&chain, "ipfs", &format!("/ipfs/{id}?filename=a.html"));
    assert_eq!(html.contentType.as_str(), "text/plain; charset=utf-8");
    // An escaped name is that name.
    let escaped = ask(&chain, "ipfs", &format!("/ipfs/{id}?filename=my%20a.png"));
    assert_eq!(
        (escaped.status, escaped.contentType.as_str()),
        (200, "image/png")
    );

    // Without one: as before.
    let bare = ask(&chain, "ipfs", &format!("/ipfs/{id}"));
    assert_eq!(
        (
            bare.status,
            bare.contentType.as_str(),
            header(&bare, "X-Content-Type-Options").as_str()
        ),
        (200, "application/octet-stream", "nosniff")
    );
    // A path is not a name.
    let path = ask(&chain, "ipfs", &format!("/ipfs/{id}?filename=x%2Fa.png"));
    assert_eq!(path.status, 400, "{}", body(&path));
    // An id nothing is stored under is not found, whatever it is called.
    let never = Cid::of_chunk(b"never stored");
    assert_eq!(
        ask(&chain, "ipfs", &format!("/ipfs/{never}?filename=a.png")).status,
        404
    );
    Ok(())
}

// ---- an app's folder, on the app's own host ----

/// `account`'s `apps/<app>/<path>` holds `bytes`: by the account's own grant and write.
fn keep_for_app(
    chain: &Chain,
    account: AccountNumber,
    app: AccountNumber,
    path: &str,
    bytes: &[u8],
) -> Cid {
    let id = store(chain, account, bytes);
    Wrapper::push_from(chain, account)
        .setAppPath(app, path.into(), id.to_string())
        .get()
        .unwrap();
    id
}

#[psibase::test_case(packages("Ipfs", "IpfsSiteTest"))]
fn an_apps_server_answers_one_file_of_its_own_folder_in_a_persons_files_and_no_other_apps(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let app = account!("site-app");
    let other = account!("other");
    let a = Wrapper::push_from(&chain, alice);
    a.grant(app, 100_000).get()?;
    a.grant(other, 100_000).get()?;
    let picture = b"\x89PNG\r\n\x1a\n a picture";
    let id = keep_for_app(&chain, alice, app, "picture.png", picture);
    // Things a person may put in their own folder that are settings of a
    // SITE: here they are files, and change nothing of the answer.
    keep_for_app(
        &chain,
        alice,
        app,
        "_csp",
        b"default-src *; script-src 'unsafe-inline'",
    );
    keep_for_app(
        &chain,
        alice,
        app,
        "page.html",
        b"<script>alert(1)</script>",
    );
    keep_for_app(&chain, alice, other, "picture.png", b"the other app's");
    chain.finish_block();

    // On the app's own host: the picture, as a picture, confined.
    let reply = ask(&chain, "site-app", "/avatar/alice");
    assert_eq!(reply.status, 200, "{}", body(&reply));
    assert_eq!(&reply.body[..], picture);
    assert_eq!(
        (
            reply.contentType.as_str(),
            header(&reply, "ETag"),
            header(&reply, "Cache-Control").as_str(),
            header(&reply, "X-Content-Type-Options").as_str(),
            header(&reply, "Content-Security-Policy").as_str(),
        ),
        (
            "image/png",
            format!("\"{id}\""),
            "no-cache",
            "nosniff",
            "sandbox; default-src 'none'"
        )
    );
    // (`/avatar/` goes through the SDK's `serve_app_file`, `/file/` calls
    // the store's action itself: the same reply.)
    assert_eq!(
        whole(&reply),
        whole(&ask(&chain, "site-app", "/file/site-app/alice/picture.png"))
    );
    // A page a person stored is never a page of the app's host: its text, sandboxed.
    let page = ask(&chain, "site-app", "/file/site-app/alice/page.html");
    assert_eq!(
        (
            page.status,
            page.contentType.as_str(),
            header(&page, "Content-Security-Policy").as_str()
        ),
        (
            200,
            "text/plain; charset=utf-8",
            "sandbox; default-src 'none'"
        )
    );

    // The same file again, named by its tag: not sent.
    let again = chain
        .http(&HttpRequest {
            host: "site-app.psibase.io".into(),
            method: "GET".into(),
            target: "/avatar/alice".into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new("If-None-Match", &format!("\"{id}\""))],
        })
        .unwrap();
    assert_eq!(
        (again.status, again.body.len(), header(&again, "ETag")),
        (304, 0, format!("\"{id}\""))
    );
    // Another tag: sent.
    let stale = chain
        .http(&HttpRequest {
            host: "site-app.psibase.io".into(),
            method: "GET".into(),
            target: "/avatar/alice".into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new(
                "If-None-Match",
                &format!("\"{}\"", Cid::of_chunk(b"an older picture")),
            )],
        })
        .unwrap();
    assert_eq!((stale.status, &stale.body[..]), (200, &picture[..]));

    // Nothing there (bob has no such file; alice has no such name; a
    // folder is not a file): the app's own not-found.
    for target in [
        "/avatar/bob",
        "/file/site-app/alice/nothing.png",
        "/file/site-app/bob/picture.png",
    ] {
        let missing = ask(&chain, "site-app", target);
        assert_eq!(missing.status, 404, "{target}: {}", body(&missing));
        assert_ne!(&missing.body[..], &picture[..], "{target}");
    }

    // ANOTHER APP'S FOLDER in the same person's files is not this app's to
    // serve: asked in that app's name, it is refused; and no path leaves
    // the app's own folder.
    for target in [
        "/file/other/alice/picture.png",
        "/file/site-app/alice/..%2Fother%2Fpicture.png",
    ] {
        let refused = ask(&chain, "site-app", target);
        assert!(
            refused.status != 200 && !body(&refused).contains("the other app's"),
            "{target}: {} {}",
            refused.status,
            body(&refused)
        );
    }
    let refused = ask(&chain, "site-app", "/file/other/alice/picture.png");
    assert!(
        body(&refused).contains("is not the app other nor its server"),
        "{} {}",
        refused.status,
        body(&refused)
    );
    Ok(())
}
