//! On a simulated chain, over HTTP as a browser asks: an account's website
//! served from the folder its code entry names (gofractally/psibase#2431,
//! piece 4; gofractally/psibase#3374; ../../../SITES.md). In these tests a
//! site is published as a tool publishes it: the folder is put at `/site`
//! of the account's files, the account's entry names it and the store
//! follows the entry (`publish`, `live`); that the path alone publishes
//! nothing is `published.rs`. Who answers `<account>.<host>` and in what
//! order; index pages; types; the cache tag and 304; the policy, which is
//! the one `sites` gives; single-page mode and a policy of the site's own;
//! the switch from one tree to another in one write; the identity gate;
//! and an app's own server serving from a folder it names (`serve_site`).

use super::*;
use psibase::services::{http_server, sites};

const HOST: &str = "psibase.io";
const VERSION: &str = "Psibase-Site-Version";

fn ask(
    chain: &Chain,
    account: &str,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: format!("{account}.{HOST}"),
            method: method.into(),
            target: target.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: headers
                .iter()
                .map(|(name, value)| HttpHeader::new(name, value))
                .collect(),
        })
        .unwrap()
}

fn get(chain: &Chain, account: &str, target: &str) -> HttpReply {
    ask(chain, account, "GET", target, &[])
}

/// As a browser loads a page.
fn page(chain: &Chain, account: &str, target: &str) -> HttpReply {
    ask(
        chain,
        account,
        "GET",
        target,
        &[("Accept", "text/html,application/xhtml+xml,*/*;q=0.8")],
    )
}

fn site_id(chain: &Chain, who: AccountNumber, folder: &str) -> String {
    entry_at(chain, who, folder).unwrap().cid.to_string()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n not really";

/// Puts the tree at `folder` of `who`'s files. At `/site` it is then
/// PUBLISHED, as a tool that changed that path does it (`publish_site`:
/// the account's entry names the folder and the store follows it). Any
/// other folder is only kept, for an app's own server to name.
fn publish(chain: &Chain, who: AccountNumber, folder: &str, files: &[(&str, &[u8])]) -> Cid {
    let id = put_tree(chain, who, files);
    Wrapper::push_from(chain, who)
        .setPath(folder.into(), id.to_string())
        .get()
        .unwrap();
    if folder == "/site" {
        publish_site(chain, who);
    }
    chain.finish_block();
    id
}

/// After a change under `/site` of `who`'s files: what that path names
/// now is published, and the block ends. (The change by itself is of the
/// files only; nothing that is served changes with it.)
fn live(chain: &Chain, who: AccountNumber) {
    publish_site(chain, who);
    chain.finish_block();
}

#[psibase::test_case(packages("Ipfs"))]
fn an_account_with_no_server_is_served_from_its_site_folder_after_sites_and_before_not_found(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);

    // Nothing anywhere: what was answered before the file store existed.
    let nothing = get(&chain, "alice", "/");
    assert_eq!(nothing.status, 404);
    assert!(
        body(&nothing).contains("was not found"),
        "{}",
        body(&nothing)
    );
    assert_eq!(header(&nothing, VERSION), "");

    // Files that are not in the `site` folder are not a site.
    Wrapper::push_from(&chain, alice)
        .mkdir("/other".into())
        .get()?;
    put(&chain, alice, "/other/index.html", b"<p>not the site</p>");
    assert_eq!(get(&chain, "alice", "/").status, 404);
    assert_eq!(get(&chain, "alice", "/other/index.html").status, 404);

    let big = core::pattern(CHUNK + 1);
    let files: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<!doctype html><link rel=stylesheet href=/css/site.css><script src=/js/app.js></script><img src=/img/logo.png>"),
        ("css/site.css", b"body{color:green}"),
        ("js/app.js", b"document.title='ran'"),
        ("img/logo.png", PNG),
        ("docs/index.html", b"<p>docs</p>"),
        ("docs/deep/page.html", b"<p>deep</p>"),
        ("empty/readme.txt", b"no index here"),
        ("LICENSE", b"free"),
        ("big.bin", &big),
    ];
    let id = publish(&chain, alice, "/site", &files);
    let version = id.to_string();
    assert_eq!(site_id(&chain, alice, "/site"), version);

    // `/` and a folder: its index page. Each file: the type its name says.
    for (target, kind, bytes) in [
        ("/", "text/html", files[0].1),
        ("/index.html", "text/html", files[0].1),
        ("/?utm=1", "text/html", files[0].1),
        ("/css/site.css", "text/css", files[1].1),
        ("/js/app.js", "text/javascript", files[2].1),
        ("/img/logo.png", "image/png", files[3].1),
        ("/docs/", "text/html", files[4].1),
        ("/docs/deep/page.html", "text/html", files[5].1),
        ("/empty/readme.txt", "text/plain", files[6].1),
        ("/LICENSE", "application/octet-stream", files[7].1),
    ] {
        let reply = get(&chain, "alice", target);
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, kind),
            "{target}"
        );
        assert_eq!(&reply.body[..], bytes, "{target}");
        // The headers of a site's file, on the account's own origin.
        let handle = core::handle_of(bytes).to_string();
        assert_eq!(header(&reply, "ETag"), format!("\"{handle}\""), "{target}");
        assert_eq!(header(&reply, "Cache-Control"), "no-cache", "{target}");
        assert_eq!(
            header(&reply, "X-Content-Type-Options"),
            "nosniff",
            "{target}"
        );
        assert_eq!(header(&reply, VERSION), version, "{target}");
        let policy = header(&reply, "Content-Security-Policy");
        assert!(
            !policy.contains("sandbox"),
            "{target}: a site on its own origin is not sandboxed: {policy}"
        );
        assert!(
            policy.contains("script-src 'self'") && policy.contains("img-src 'self'"),
            "{target}: {policy}"
        );
        // The same file from the Files app's own origin stays sandboxed.
        if !target.ends_with('/') && !target.contains('?') {
            let there = chain.get(IPFS, &format!("/@alice/site{target}"))?;
            assert_eq!(
                (
                    there.status,
                    header(&there, "Content-Security-Policy").as_str()
                ),
                (200, "sandbox; default-src 'none'"),
                "{target}"
            );
            assert_eq!(header(&there, VERSION), "");
        }

        // The tag is the content id: a browser that has the file is told so.
        let tag = format!("\"{handle}\"");
        for sent in [
            tag.clone(),
            format!("W/{tag}"),
            format!("\"other\", {tag}"),
            "*".to_string(),
        ] {
            let again = ask(&chain, "alice", "GET", target, &[("If-None-Match", &sent)]);
            assert_eq!(
                (again.status, again.body.len()),
                (304, 0),
                "{target} {sent}"
            );
            assert_eq!(
                (header(&again, "ETag"), header(&again, VERSION)),
                (tag.clone(), version.clone())
            );
            assert_eq!(header(&again, "Content-Security-Policy"), policy);
        }
        assert_eq!(
            ask(
                &chain,
                "alice",
                "GET",
                target,
                &[("If-None-Match", "\"other\"")]
            )
            .status,
            200
        );
        let head = ask(&chain, "alice", "HEAD", target, &[]);
        assert_eq!(
            (head.status, head.body.len(), header(&head, "ETag")),
            (200, 0, tag)
        );
    }

    // THE POLICY IS THE ONE `sites` GIVES A SITE BY DEFAULT: the same words.
    let said: serde_json::Value = chain.graphql(sites::SERVICE, "query { getDefaultCsp }")?;
    let default = said["data"]["getDefaultCsp"].as_str().unwrap();
    assert_eq!(
        default,
        r_ipfs::site::DEFAULT_CSP,
        "the default policy of a site in ipfs is no longer the one in sites"
    );
    let sent = header(&get(&chain, "alice", "/"), "Content-Security-Policy");
    assert_eq!(sent, default.replace("{{root}}", HOST));
    // A site that sets no policy may be framed by itself and by the dock.
    assert!(
        sent.contains(";frame-ancestors 'self' home.psibase.io;") && !sent.contains("{{"),
        "{sent}"
    );
    // ... with the port the browser used, as sites writes it.
    let ported = ask(
        &chain,
        "alice",
        "GET",
        "/",
        &[("Host", "alice.psibase.io:8443")],
    );
    assert_eq!(
        header(&ported, "Content-Security-Policy"),
        default.replace("{{root}}", "psibase.io:8443")
    );

    // A folder without the slash: to the address with it. One with no index page: not found.
    for (target, to) in [
        ("/docs", "/docs/"),
        ("/docs?a=1", "/docs/?a=1"),
        ("/docs/deep", "/docs/deep/"),
        ("/empty", "/empty/"),
    ] {
        let reply = get(&chain, "alice", target);
        assert_eq!(
            (reply.status, header(&reply, "Location").as_str()),
            (302, to),
            "{target}"
        );
    }
    // Not found in a site: the site's own 404, of this version; not the "nothing here yet" page.
    for target in [
        "/empty/",
        "/docs/deep/",
        "/nothing.html",
        "/docs/none.css",
        "/index.html/x",
        "/route",
        "/a/b/c",
        "/_spa",
        "/_csp",
    ] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (
                reply.status,
                body(&reply).as_str(),
                header(&reply, VERSION).as_str()
            ),
            (404, "Not found", version.as_str()),
            "{target}"
        );
        assert_eq!(header(&reply, "ETag"), "");
    }
    // A path cannot leave the folder.
    for target in [
        "/..%2f..%2fother/index.html",
        "/../other/index.html",
        "/%2e%2e/other/index.html",
    ] {
        let reply = get(&chain, "alice", target);
        assert!(
            reply.status == 404 && !body(&reply).contains("not the site"),
            "{target}: {} {}",
            reply.status,
            body(&reply)
        );
    }
    // Only GET and HEAD are a site's.
    assert_eq!(ask(&chain, "alice", "POST", "/index.html", &[]).status, 404);

    // More than one chunk: the reply names the rows of its chunks, for the node to send as the body,
    // with the type and the headers of any file of the site (not sandboxed; of this version).
    let reply = get(&chain, "alice", "/big.bin");
    let record = rows_of(&chain, &reply, &big, "a site's file of two chunks");
    assert_eq!(record.rows.len(), 2);
    let tag = format!("\"{}\"", core::handle_of(&big));
    assert_eq!(
        (
            reply.contentType.as_str(),
            header(&reply, "ETag"),
            header(&reply, VERSION)
        ),
        ("application/octet-stream", tag.clone(), version.clone())
    );
    assert_eq!(
        (
            header(&reply, "Cache-Control").as_str(),
            header(&reply, "X-Content-Type-Options").as_str(),
            header(&reply, "Access-Control-Allow-Origin").as_str()
        ),
        ("no-cache", "nosniff", "*")
    );
    assert_eq!(
        header(&reply, "Content-Security-Policy"),
        default.replace("{{root}}", HOST)
    );
    // The same rows as the Files app names for it, where the reply is sandboxed.
    let there = chain.get(IPFS, "/@alice/site/big.bin")?;
    assert!(
        there.body == reply.body
            && header(&there, "Content-Security-Policy") == "sandbox; default-src 'none'"
            && header(&there, VERSION).is_empty()
    );
    // A browser that has it is told so here, without the file's tree being read; HEAD gets the record too (the node answers it with the length).
    let again = ask(
        &chain,
        "alice",
        "GET",
        "/big.bin",
        &[("If-None-Match", &tag)],
    );
    assert_eq!(
        (
            again.status,
            again.body.len(),
            header(&again, "ETag"),
            header(&again, SEND_ROWS_HEADER)
        ),
        (304, 0, tag, String::new())
    );
    let head = ask(&chain, "alice", "HEAD", "/big.bin", &[]);
    assert!(
        head.status == 200 && head.body == reply.body && header(&head, SEND_ROWS_HEADER) == "1"
    );

    // SINGLE-PAGE MODE is a file in the folder: a path with no extension that names nothing is the app's.
    put(&chain, alice, "/site/_spa", b"");
    live(&chain, alice);
    let spa_version = site_id(&chain, alice, "/site");
    assert_ne!(
        spa_version, version,
        "a setting is part of the site: another version"
    );
    for target in ["/route", "/a/b/c", "/docs/none", "/empty/"] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (reply.status, reply.contentType.as_str(), &reply.body[..]),
            (200, "text/html", files[0].1),
            "{target}"
        );
        assert_eq!(header(&reply, VERSION), spa_version);
    }
    assert_eq!(
        get(&chain, "alice", "/docs/").body,
        files[4].1,
        "a folder's own index page still answers"
    );
    for target in ["/nothing.js", "/docs/none.css", "/img/none.png"] {
        assert_eq!(
            get(&chain, "alice", target).status,
            404,
            "{target}: a file's name that names nothing is not found"
        );
    }

    // A POLICY OF THE SITE'S OWN is a file in the folder too.
    put(
        &chain,
        alice,
        "/site/_csp",
        b"default-src 'self' apps.{{root}}; img-src *\n",
    );
    live(&chain, alice);
    for target in ["/", "/css/site.css", "/route", "/nothing.js"] {
        assert_eq!(
            header(&get(&chain, "alice", target), "Content-Security-Policy"),
            "default-src 'self' apps.psibase.io; img-src *",
            "{target}"
        );
    }
    // One that could not be a header's value is not used, AND CLOSES THE SITE (never the default in its place).
    put(
        &chain,
        alice,
        "/site/_csp",
        b"default-src *\r\nSet-Cookie: a=b",
    );
    live(&chain, alice);
    let reply = get(&chain, "alice", "/");
    assert_eq!(
        header(&reply, "Content-Security-Policy"),
        crate::core::site_policy::UNREADABLE
    );
    assert_eq!(header(&reply, "Set-Cookie"), "");
    // With no `_csp` at all: the default.
    Wrapper::push_from(&chain, alice)
        .unpin("/site/_csp".into())
        .get()?;
    live(&chain, alice);
    assert_eq!(
        header(&get(&chain, "alice", "/"), "Content-Security-Policy"),
        default.replace("{{root}}", HOST)
    );

    // A POLICY FOR ONE PATH (`_csp-paths`: what `sites` calls setCsp(path)). The path is that of the FILE sent:
    // the index page's is `/index.html` at `/`, at `/index.html`, and where it is the single page of a route.
    put(
        &chain,
        alice,
        "/site/_csp",
        b"default-src 'self'; frame-ancestors 'none'",
    );
    put(&chain, alice, "/site/_csp-paths", br#"{ "/index.html": "default-src 'self' {{root}}; frame-ancestors 'self'", "/docs/": "default-src 'none'", "/docs/index.html": "default-src 'self'; img-src *" }"#);
    live(&chain, alice);
    let policy_of = |target: &str| header(&get(&chain, "alice", target), "Content-Security-Policy");
    for target in ["/", "/index.html", "/route", "/a/b/c"] {
        assert_eq!(
            policy_of(target),
            "default-src 'self' psibase.io; frame-ancestors 'self'",
            "{target}"
        );
    }
    assert_eq!(
        policy_of("/docs/"),
        "default-src 'self'; img-src *",
        "a path's own entry before its folder's"
    );
    assert_eq!(
        policy_of("/docs/none.css"),
        "default-src 'none'",
        "the folder's entry, on its not-found too"
    );
    for target in ["/css/site.css", "/img/logo.png", "/nothing.js"] {
        assert_eq!(
            policy_of(target),
            "default-src 'self'; frame-ancestors 'none'",
            "{target}: the site's"
        );
    }
    // The setting is not a page of the site, and is part of its version.
    assert_eq!(
        get(&chain, "alice", "/_csp-paths").body,
        files[0].1,
        "the single page, as for any path that names no page: never the file"
    );
    // ONE THAT CANNOT BE READ CLOSES THE SITE: no page gets a policy its developer did not choose for it.
    for bad in [
        &b"{ \"/index.html\": 3 }"[..],
        b"default-src 'self'",
        br#"{ "index.html": "default-src 'self'" }"#,
    ] {
        put(&chain, alice, "/site/_csp-paths", bad);
        live(&chain, alice);
        for target in ["/", "/css/site.css", "/nothing.js"] {
            assert_eq!(
                policy_of(target),
                "default-src 'none';frame-ancestors 'none';base-uri 'none';form-action 'none';",
                "{target}"
            );
        }
    }
    Wrapper::push_from(&chain, alice)
        .unpin("/site/_csp-paths".into())
        .get()?;
    Wrapper::push_from(&chain, alice)
        .unpin("/site/_csp".into())
        .get()?;
    live(&chain, alice);
    assert_eq!(policy_of("/"), default.replace("{{root}}", HOST));

    // WHAT `sites` HAS COMES FIRST, path by path: nothing that was served before changes.
    sites::Wrapper::push_from(&chain, alice)
        .storeSys(
            "/index.html".into(),
            "text/html".into(),
            None,
            b"<p>from sites</p>".to_vec().into(),
        )
        .get()?;
    chain.finish_block();
    let reply = get(&chain, "alice", "/");
    assert_eq!(
        (
            reply.status,
            body(&reply).as_str(),
            header(&reply, VERSION).as_str()
        ),
        (200, "<p>from sites</p>", "")
    );
    let reply = get(&chain, "alice", "/css/site.css");
    assert_eq!(
        (reply.status, &reply.body[..]),
        (200, files[1].1),
        "what sites does not have is the site folder's"
    );

    // Another account is untouched by all this.
    assert_eq!(get(&chain, "bob", "/").status, 404);
    assert_eq!(header(&get(&chain, "bob", "/"), VERSION), "");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_site_goes_from_one_tree_to_another_in_one_write_and_every_reply_says_which_it_is_of(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let v1: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>one</p>"),
        ("app.js", b"one()"),
        ("css/a.css", b"p{color:red}"),
        ("img/logo.svg", b"<svg/>"),
        ("old.html", b"<p>old</p>"),
    ];
    let v2: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>two</p>"),
        ("app.js", b"two()"),
        ("css/a.css", b"p{color:blue}"),
        ("img/logo.svg", b"<svg/>"),
        ("new.html", b"<p>new</p>"),
        ("_spa", b""),
    ];
    let targets = [
        "/",
        "/app.js",
        "/css/a.css",
        "/img/logo.svg",
        "/old.html",
        "/new.html",
        "/some/route",
    ];

    // Every reply of the site as a browser gets them in one block: (status, body) for each address, and the one version they all name.
    let look = |when: &str| -> (Vec<(u16, String)>, String) {
        chain.finish_block();
        let replies: Vec<HttpReply> = targets
            .iter()
            .map(|target| get(&chain, "alice", target))
            .collect();
        let version = header(&replies[0], VERSION);
        assert!(!version.is_empty(), "{when}");
        for (reply, target) in replies.iter().zip(targets) {
            assert_eq!(
                header(reply, VERSION),
                version,
                "{when}: {target} is of another version than /"
            );
        }
        (
            replies
                .iter()
                .map(|reply| (reply.status, body(reply)))
                .collect(),
            version,
        )
    };
    let text = |s: &[u8]| String::from_utf8_lossy(s).to_string();
    let not_found = (404u16, "Not found".to_string());
    let one = vec![
        (200, text(v1[0].1)),
        (200, text(v1[1].1)),
        (200, text(v1[2].1)),
        (200, text(v1[3].1)),
        (200, text(v1[4].1)),
        not_found.clone(),
        not_found.clone(),
    ];
    let two = vec![
        (200, text(v2[0].1)),
        (200, text(v2[1].1)),
        (200, text(v2[2].1)),
        (200, text(v2[3].1)),
        not_found.clone(),
        (200, text(v2[4].1)),
        (200, text(v2[0].1)),
    ];

    let id1 = publish(&chain, alice, "/site", &v1);
    assert_eq!(look("version one"), (one.clone(), id1.to_string()));

    // Version two is uploaded over many transactions, to no name and then to another folder: the site is version one, whole, all the while.
    let mut list = Vec::new();
    for (path, bytes) in &v2 {
        let cid = store(&chain, alice, bytes);
        list.push((path.to_string(), cid, bytes.len() as u64));
        assert_eq!(
            look("while version two's files are sent"),
            (one.clone(), id1.to_string())
        );
    }
    let id2 = put_specs(&chain, alice, &core::build_folders(&list, &[]).unwrap());
    assert_eq!(
        look("version two stored, named by nothing"),
        (one.clone(), id1.to_string())
    );
    a.setPath("/next".into(), id2.to_string()).get()?;
    assert_eq!(
        look("version two in the folder `next`"),
        (one.clone(), id1.to_string())
    );

    // The version that is live is kept under a name of its own too (a copy costs one entry), so that it can be gone back to.
    a.cp("/site".into(), "/previous".into()).get()?;
    assert_eq!(
        look("version one kept under another name"),
        (one.clone(), id1.to_string())
    );

    // Version two at `/site` itself: a path is where a folder is kept, and the site is still version one, whole.
    a.setPath("/site".into(), id2.to_string()).get()?;
    assert_eq!(
        look("version two at the path, not published"),
        (one.clone(), id1.to_string())
    );

    // THE SWITCH: one transaction, in which the account's entry names version two and the store follows it. Before it
    // every address is version one's; after it every address is version two's, single-page mode included.
    assert_eq!(publish_site(&chain, alice), id2);
    assert_eq!(look("after the switch"), (two.clone(), id2.to_string()));
    // A browser that kept version one's file is told it is another now; one that has version two's is told it is the same.
    let old_tag = format!("\"{}\"", core::handle_of(v1[1].1));
    let reply = ask(
        &chain,
        "alice",
        "GET",
        "/app.js",
        &[("If-None-Match", &old_tag)],
    );
    assert_eq!((reply.status, body(&reply).as_str()), (200, "two()"));
    let same = ask(
        &chain,
        "alice",
        "GET",
        "/img/logo.svg",
        &[(
            "If-None-Match",
            &format!("\"{}\"", core::handle_of(v1[3].1)),
        )],
    );
    assert_eq!(
        (same.status, header(&same, VERSION)),
        (304, id2.to_string()),
        "a file both versions have is not sent again; the reply still names the new version"
    );

    // Back is the same transaction with version one's id, for as long as something keeps the old tree (here the
    // name `previous`). No path is changed for it: `/site` still names version two.
    publish_folder(&chain, alice, &id1);
    assert_eq!(look("rolled back"), (one, id1.to_string()));
    assert_eq!(site_id(&chain, alice, "/site"), id2.to_string());
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "IpfsSiteTest"))]
fn an_apps_own_server_answers_first_and_where_it_has_no_answer_the_files_of_its_site_folder_are_served(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let app = account!("site-app");
    let files = Wrapper::push_from(&chain, app);
    let v1: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>app one</p>"),
        ("api", b"a file named api"),
        ("js/app.js", b"one()"),
        ("admin.html", b"<p>old admin</p>"),
    ];
    let v2: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>app two</p>"),
        ("js/app.js", b"two()"),
        ("_csp", b"default-src 'none'"),
    ];
    let id1 = publish(&chain, app, "/site", &v1);
    files.mkdir("/releases".into()).get()?;
    let id2 = publish(&chain, app, "/releases/v2", &v2);

    // THE REGISTERED SERVER ANSWERS FIRST: what it answers itself is its own, whatever the site folder holds.
    let reply = get(&chain, "site-app", "/api");
    assert_eq!(
        (
            reply.status,
            body(&reply).as_str(),
            header(&reply, VERSION).as_str()
        ),
        (200, "the app's own answer", "")
    );

    // Its pages come from the folder IT names (here it names `site` until told otherwise).
    let reply = get(&chain, "site-app", "/");
    assert_eq!(
        (
            reply.status,
            reply.contentType.as_str(),
            body(&reply).as_str()
        ),
        (200, "text/html", "<p>app one</p>")
    );
    assert_eq!(header(&reply, VERSION), id1.to_string());
    assert_eq!(
        header(&reply, "ETag"),
        format!("\"{}\"", core::handle_of(v1[0].1))
    );
    assert!(header(&reply, "Content-Security-Policy").starts_with("default-src 'self';"));
    assert_eq!(body(&get(&chain, "site-app", "/js/app.js")), "one()");

    // The document root is a setting the app's server holds: changing it is the release.
    site_app::Wrapper::push_from(&chain, app)
        .setFolder("releases/v2".into())
        .get()?;
    chain.finish_block();
    let reply = get(&chain, "site-app", "/");
    assert_eq!(
        (reply.status, body(&reply).as_str(), header(&reply, VERSION)),
        (200, "<p>app two</p>", id2.to_string())
    );
    assert_eq!(
        header(&reply, "Content-Security-Policy"),
        "default-src 'none'"
    );
    let reply = get(&chain, "site-app", "/js/app.js");
    assert_eq!(
        (body(&reply).as_str(), header(&reply, VERSION)),
        ("two()", id2.to_string())
    );
    assert_eq!(
        body(&get(&chain, "site-app", "/api")),
        "the app's own answer"
    );
    // THE SERVER'S 404 IS ITS ANSWER. It serves `releases/v2`, which has no `admin.html`; the folder `site` still
    // holds the page of the release before. That folder is NOT a second place to look: the page is gone.
    for reply in [
        get(&chain, "site-app", "/admin.html"),
        page(&chain, "site-app", "/admin.html"),
    ] {
        assert_eq!(reply.status, 404);
        assert!(!body(&reply).contains("old admin"), "{}", body(&reply));
        assert_eq!(
            header(&reply, VERSION),
            id2.to_string(),
            "the 404 of the folder the server names"
        );
    }

    // WHERE THE REGISTERED SERVER HAS NO ANSWER, THE FILES OF THE ACCOUNT'S `site` FOLDER ARE ASKED (HttpServer.cpp,
    // siteFallbackApplies): FILES ONLY. Here the server names a folder that is not there, so it answers nothing but `/api`.
    let v3: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>app three</p>"),
        ("js/app.js", b"three()"),
        ("plugin.wasm", b"\0asm three"),
        ("docs/index.html", b"<p>docs</p>"),
        ("common/x.js", b"never()"),
        ("_spa", b""),
        // (A prefix the site lists as its routes whatever their ending: a setting of single-page mode, as `_spa`.)
        ("_routes", b"/js/\n"),
        ("_csp", b"default-src 'self' three.example"),
    ];
    let id3 = publish(&chain, app, "/site", &v3);
    site_app::Wrapper::push_from(&chain, app)
        .setFolder("nowhere".into())
        .get()?;
    chain.finish_block();
    // What the server answers is the server's, with the server's headers: none of the folder's.
    let reply = get(&chain, "site-app", "/api");
    assert_eq!(
        (
            reply.status,
            body(&reply).as_str(),
            header(&reply, VERSION).as_str(),
            header(&reply, "Content-Security-Policy").as_str()
        ),
        (200, "the app's own answer", "", "")
    );
    // A 404 the server answers itself is sent as it is, body and headers, though the folder has an index.html.
    for reply in [
        get(&chain, "site-app", "/api/order/7"),
        page(&chain, "site-app", "/api/order/7"),
    ] {
        assert_eq!(
            (
                reply.status,
                reply.contentType.as_str(),
                body(&reply).as_str()
            ),
            (404, "application/json", r#"{"error":"no such order"}"#)
        );
        assert_eq!(
            (
                header(&reply, VERSION).as_str(),
                header(&reply, "Content-Security-Policy").as_str()
            ),
            ("", "")
        );
    }
    // So is every other answer of the server: a redirect, an empty 200, a 304, and its answer to HEAD.
    for (method, target, status) in [
        ("GET", "/api/moved", 302),
        ("GET", "/api/empty", 200),
        ("GET", "/api/same", 304),
        ("HEAD", "/api", 200),
        ("HEAD", "/api/order/7", 404),
    ] {
        let reply = ask(&chain, "site-app", method, target, &[]);
        assert_eq!(
            (reply.status, header(&reply, VERSION).as_str()),
            (status, ""),
            "{method} {target}"
        );
    }
    assert_eq!(
        header(&get(&chain, "site-app", "/api/moved"), "Location"),
        "/api"
    );
    assert_eq!(body(&get(&chain, "site-app", "/api/empty")), "");
    // A file the folder names is that file, with the FOLDER'S headers (its `_csp`, its version, its tag).
    for (target, text, kind) in [
        ("/js/app.js", "three()", "text/javascript"),
        ("/plugin.wasm", "\0asm three", "application/wasm"),
        ("/", "<p>app three</p>", "text/html"),
        ("/index.html", "<p>app three</p>", "text/html"),
        ("/docs/", "<p>docs</p>", "text/html"),
    ] {
        let reply = page(&chain, "site-app", target);
        assert_eq!(
            (
                reply.status,
                body(&reply).as_str(),
                reply.contentType.as_str()
            ),
            (200, text, kind),
            "{target}"
        );
        assert_eq!(header(&reply, VERSION), id3.to_string(), "{target}");
        assert_eq!(
            header(&reply, "Content-Security-Policy"),
            "default-src 'self' three.example",
            "{target}"
        );
        assert_eq!(header(&reply, "Cache-Control"), "no-cache", "{target}");
    }
    // NO DOCUMENT FOR A PATH THAT NAMES NOTHING, though the folder says `_spa`: a query the server does not know, a
    // route, a missing file are 404, as a page load too, and never the folder's index.html with 200. Not under a
    // prefix the folder's `_routes` lists either (`/js/missing.js`).
    for target in [
        "/graphql",
        "/some/route",
        "/pql-schema",
        "/missing.json",
        "/js/missing.js",
    ] {
        for reply in [
            get(&chain, "site-app", target),
            page(&chain, "site-app", target),
        ] {
            assert_eq!(reply.status, 404, "{target}");
            assert!(
                !body(&reply).contains("app three"),
                "{target}: {}",
                body(&reply)
            );
        }
    }
    // The settings are not pages; and only GET and HEAD reach the folder.
    assert_eq!(get(&chain, "site-app", "/_csp").status, 404);
    assert_eq!(
        ask(&chain, "site-app", "POST", "/js/app.js", &[]).status,
        404
    );
    // `/common/...` is never a file of a site, on this path either.
    let reply = get(&chain, "site-app", "/common/x.js");
    assert_ne!(body(&reply), "never()");
    assert_eq!(reply.status, 404);
    // The same folder for an account with NO server is a site: there `_spa` routes (unchanged).
    let (plain, _) = people(&chain);
    Wrapper::push_from(&chain, plain)
        .setPath("/site".into(), id3.to_string())
        .get()?;
    live(&chain, plain);
    let reply = page(&chain, "alice", "/some/route");
    assert_eq!(
        (reply.status, body(&reply).as_str()),
        (200, "<p>app three</p>")
    );
    // (And there its `_routes` does: the missing path with an ending that was 404 from the app's own server.)
    let reply = page(&chain, "alice", "/js/missing.js");
    assert_eq!(
        (reply.status, body(&reply).as_str()),
        (200, "<p>app three</p>")
    );
    assert_eq!(
        chain.get(IPFS, "/@site-app/site/index.html")?.status,
        200,
        "the files are there"
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_site_is_for_visitors_with_no_session_only_if_its_account_made_itself_public(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    publish(
        &chain,
        alice,
        "/site",
        &[("index.html", b"<p>hi</p>"), ("logo.png", PNG)],
    );
    assert_eq!(
        get(&chain, "alice", "/logo.png").status,
        200,
        "this chain's node does not ask who is asking yet"
    );

    // The node is told to answer only requests somebody answers for (as a public node is run).
    // Only a test node's own connection may say so: its vault is unlocked as a test node's is.
    chain.unlock_vault();
    let reply = chain.http(&HttpRequest {
        host: format!("x-http.{HOST}"),
        method: "PUT".into(),
        target: "/identity_gate".into(),
        contentType: "application/json".into(),
        body: br#"{"required":true}"#.to_vec().into(),
        headers: Vec::new(),
    })?;
    assert_eq!(reply.status, 200, "{}", body(&reply));

    // Nobody: a page load is sent to sign in, a file is refused. No file of the site is read.
    let reply = page(&chain, "alice", "/");
    assert_eq!(reply.status, 302, "{}", body(&reply));
    assert!(
        header(&reply, "Location").contains("sign-in")
            || header(&reply, "Location").contains("/common/enter"),
        "{}",
        header(&reply, "Location")
    );
    let reply = get(&chain, "alice", "/logo.png");
    assert_eq!(
        (
            reply.status,
            body(&reply).as_str(),
            header(&reply, VERSION).as_str()
        ),
        (401, r#"{"error":"sign-in required"}"#, "")
    );

    // The account makes its site public: it answers whoever comes.
    http_server::Wrapper::push_from(&chain, alice)
        .setPublic(true)
        .get()?;
    chain.finish_block();
    let reply = page(&chain, "alice", "/");
    assert_eq!((reply.status, body(&reply).as_str()), (200, "<p>hi</p>"));
    assert_eq!(
        (
            get(&chain, "alice", "/logo.png").status,
            get(&chain, "alice", "/logo.png").contentType.as_str()
        ),
        (200, "image/png")
    );

    // And private again.
    http_server::Wrapper::push_from(&chain, alice)
        .setPublic(false)
        .get()?;
    chain.finish_block();
    assert_eq!(get(&chain, "alice", "/logo.png").status, 401);
    Ok(())
}

/// What the supervisor asks before it uses a plugin file it kept: the
/// content id each named `.wasm` of an app's site has now, in one request
/// (gofractally/psibase#2443). The id is the file's ETag at the app's own
/// address. Nothing but a named `.wasm` of a `site` folder is answered.
#[psibase::test_case(packages("Ipfs", "IpfsSiteTest"))]
fn the_ids_of_named_plugin_files_of_sites_are_answered_in_one_request_and_nothing_else_is(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let app = account!("site-app");
    let wasm: &[u8] = b"\0asm one";
    publish(
        &chain,
        app,
        "/site",
        &[
            ("index.html", b"<p>app</p>"),
            ("plugin.wasm", wasm),
            ("notes.txt", b"private notes"),
        ],
    );
    Wrapper::push_from(&chain, app)
        .mkdir("/other".into())
        .get()?;
    put(&chain, app, "/other/secret.wasm", b"\0asm elsewhere");
    chain.finish_block();
    let post = |body: &str| {
        chain
            .http(&HttpRequest {
                host: format!("ipfs.{HOST}"),
                method: "POST".into(),
                target: "/plugin-ids".into(),
                contentType: "application/json".into(),
                body: body.as_bytes().to_vec().into(),
                headers: Vec::new(),
            })
            .unwrap()
    };
    let reply = post(
        r#"{"files":[{"site":"site-app","path":"/plugin.wasm"},{"site":"site-app","path":"/missing.wasm"},{"site":"site-app","path":"/notes.txt"},{"site":"site-app","path":"/../other/secret.wasm"},{"site":"nobody","path":"/plugin.wasm"},{"site":"Not A Name","path":"/plugin.wasm"}]}"#,
    );
    assert_eq!(reply.status, 200);
    let answer: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    let id = core::handle_of(wasm).to_string();
    assert_eq!(
        answer,
        serde_json::json!({ "ids": [id, null, null, null, null, null] }),
        "only the named .wasm of the site folder"
    );
    // It is what a GET of the file at the app's own address names as its version.
    assert_eq!(
        header(&get(&chain, "site-app", "/plugin.wasm"), "ETag"),
        format!("\"{id}\"")
    );
    assert_eq!(post("not json").status, 400);
    let many: Vec<String> = (0..257)
        .map(|_| r#"{"site":"site-app","path":"/plugin.wasm"}"#.to_string())
        .collect();
    assert_eq!(
        post(&format!(r#"{{"files":[{}]}}"#, many.join(","))).status,
        400,
        "at most 256 in one request"
    );
    Ok(())
}

/// A file whose address names its content is kept by a browser without
/// asking again: `?v=<its id>`, or a bundler's hashed name under `assets`
/// THAT THE SITE'S BUILD LISTED in `_immutable.txt` (the shape of a name alone
/// is not enough: a file somebody named by hand can have it).
/// Everything else of a site is asked about each time, the page first.
#[psibase::test_case(packages("Ipfs"))]
fn a_file_whose_address_names_its_content_is_kept_without_asking_again(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    const KEEP: &str = "max-age=31536000, immutable";
    let script: &[u8] = b"export const x = 1";
    let files: Vec<(&str, &[u8])> = vec![
        (
            "index.html",
            b"<!doctype html><script type=module src=/assets/index-B7hKq2Lx.js></script>",
        ),
        ("_spa", b""),
        ("assets/index-B7hKq2Lx.js", script),
        ("assets/style.DZ46Nki3.css", b"body{}"),
        ("assets/logo.png", PNG),
        ("assets/lowercase-abcdefgh.js", b"1"),
        ("js/index-B7hKq2Lx.js", b"2"),
        ("module.wasm", b"\0asm"),
        // Named by hand, and shaped like a bundler's name: not on the list.
        ("assets/photo-20240101.jpg", PNG),
        ("assets/icon-1024x768.png", PNG),
        // What the build named by content, one path a line. A name on it
        // that is not shaped like a hashed name under `assets` counts for
        // nothing, nor does one that names no file.
        (
            "_immutable.txt",
            b"assets/index-B7hKq2Lx.js\nassets/style.DZ46Nki3.css\r\n\nassets/logo.png\nmodule.wasm\nindex.html\nassets/gone-B7hKq2Lx\n",
        ),
    ];
    publish(&chain, alice, "/site", &files);
    let cache = |target: &str| {
        let reply = get(&chain, "alice", target);
        assert_eq!(reply.status, 200, "{target}");
        header(&reply, "Cache-Control")
    };
    // A hashed name under `assets`, on the build's list: kept.
    assert_eq!(cache("/assets/index-B7hKq2Lx.js"), KEEP);
    assert_eq!(cache("/assets/style.DZ46Nki3.css"), KEEP);
    // Not a hashed name, or not under `assets` (listed or not), or shaped
    // like one and not on the list: asked about each time.
    for target in [
        "/",
        "/index.html",
        "/assets/logo.png",
        "/assets/lowercase-abcdefgh.js",
        "/js/index-B7hKq2Lx.js",
        "/module.wasm",
        "/assets/photo-20240101.jpg",
        "/assets/icon-1024x768.png",
    ] {
        assert_eq!(cache(target), "no-cache", "{target}");
    }
    // The list is a setting, not a page of the site.
    assert_eq!(get(&chain, "alice", "/_immutable.txt").status, 404);
    // The page sent in place of a path that names nothing is never kept, whatever the path looks like.
    assert_eq!(cache("/assets/gone-B7hKq2Lx"), "no-cache");
    // `?v=<id>`: kept when it is the id of what is sent, in either case of letters; not for another id.
    let id = core::handle_of(b"\0asm").to_string();
    assert_eq!(cache(&format!("/module.wasm?v={id}")), KEEP);
    assert_eq!(
        cache(&format!("/module.wasm?x=1&v={}", id.to_uppercase())),
        KEEP
    );
    assert_eq!(cache("/module.wasm?v=bafkreinotthisone"), "no-cache");
    // What is kept is still what its tag says, and a 304 says the same of it.
    let tag = format!("\"{}\"", core::handle_of(script));
    let again = ask(
        &chain,
        "alice",
        "GET",
        "/assets/index-B7hKq2Lx.js",
        &[("If-None-Match", &tag)],
    );
    assert_eq!(
        (
            again.status,
            header(&again, "Cache-Control").as_str(),
            header(&again, "ETag")
        ),
        (304, KEEP, tag)
    );
    // A site whose build listed nothing: no name is taken at its word.
    publish(
        &chain,
        bob,
        "/site",
        &[
            ("index.html", b"<!doctype html>"),
            ("assets/index-B7hKq2Lx.js", script),
        ],
    );
    let reply = get(&chain, "bob", "/assets/index-B7hKq2Lx.js");
    assert_eq!(
        (reply.status, header(&reply, "Cache-Control").as_str()),
        (200, "no-cache")
    );
    let id = core::handle_of(script).to_string();
    assert_eq!(
        header(
            &get(&chain, "bob", &format!("/assets/index-B7hKq2Lx.js?v={id}")),
            "Cache-Control"
        ),
        KEEP
    );
    Ok(())
}

/// The review of the Files rule (findings 2, 3, 4, 6, 7, 8): what a path is
/// matched as, what a site says to a path that is none, a `_csp` that
/// cannot be used, a compressed file never decoded, `?v=` on a document, the redirect.
#[psibase::test_case(packages("Ipfs"))]
fn every_spelling_of_a_path_gets_its_files_policy_and_a_site_answers_for_every_path_of_its_host(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _bob) = people(&chain);
    const KEEP: &str = "max-age=31536000, immutable";
    const CLOSED: &str =
        "default-src 'none';frame-ancestors 'none';base-uri 'none';form-action 'none';";
    // A LAX site policy and STRICT entries: the case in which a second spelling of a path was a way round its entry.
    const SITE: &str = "default-src 'self' 'unsafe-inline'; frame-ancestors *";
    const FRAME: &str = "default-src 'none'; frame-ancestors psibase.io";
    const INDEX: &str = "default-src 'self'; frame-ancestors 'none'";
    const DOCS: &str = "default-src 'none'";
    let frame: &[u8] = b"<p>frame</p>";
    let docs: &[u8] = b"<p>docs</p>";
    let script: &[u8] = b"export const x = 1";
    let files: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>index</p>"),
        ("frame.html", frame),
        ("docs/index.html", docs),
        ("assets/app-B7hKq2Lx.js", script),
        // The site's build says which names are of their content (head's rule: a name's shape alone keeps nothing).
        ("_immutable.txt", b"assets/app-B7hKq2Lx.js\n"),
        ("_csp", SITE.as_bytes()),
        ("_csp-paths", br#"{ "/frame.html": "default-src 'none'; frame-ancestors {{root}}", "/index.html": "default-src 'self'; frame-ancestors 'none'", "/docs/": "default-src 'none'" }"#),
    ];
    publish(&chain, alice, "/site", &files);
    let policy = |reply: &HttpReply| header(reply, "Content-Security-Policy");

    // 2. THE FILE'S PATH IS OF ITS NAMES: every address that sends frame.html sends it under the entry of /frame.html.
    for target in [
        "/frame.html",
        "//frame.html",
        "/frame.html/",
        "/%2Fframe.html",
        "/frame.html%2F",
        "/frame%2Ehtml",
        "///frame.html?x=1",
    ] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (reply.status, &reply.body[..], policy(&reply).as_str()),
            (200, frame, FRAME),
            "{target}"
        );
    }
    for target in ["/", "//", "/index.html", "//index.html"] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (reply.status, policy(&reply).as_str()),
            (200, INDEX),
            "{target}"
        );
    }
    for target in [
        "/docs/",
        "//docs/",
        "/docs//",
        "/docs/index.html",
        "//docs//index.html",
    ] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (reply.status, &reply.body[..], policy(&reply).as_str()),
            (200, docs, DOCS),
            "{target}"
        );
    }
    // Names are as they are stored: another case is another name, which this site does not have.
    let reply = page(&chain, "alice", "/Frame.html");
    assert_eq!((reply.status, policy(&reply).as_str()), (404, SITE));

    // 8. A FOLDER'S ADDRESS WITHOUT ITS '/': sent to the path of the names, never to `//docs/` (a host, to a browser).
    for (target, location) in [
        ("/docs", "/docs/"),
        ("//docs", "/docs/"),
        ("///docs?x=1", "/docs/?x=1"),
        ("//assets", "/assets/"),
        ("/%2F", "/"),
        ("/%2F?x=1", "/?x=1"),
    ] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (reply.status, header(&reply, "Location").as_str()),
            (302, location),
            "{target}"
        );
    }

    // The settings are not pages, under any spelling.
    for target in ["/_csp", "//_csp", "/_csp-paths", "//_csp-paths/", "/_spa"] {
        assert_eq!(page(&chain, "alice", target).status, 404, "{target}");
    }

    // 3. A PATH THAT IS NO PATH OF A SITE (17 names, a name of 256 bytes, a control character): the site's own
    // not-found under the site's policy, to a browser asking for a page too. Never another service's page.
    let seventeen = "/a".repeat(17);
    let long = format!("/{}", "n".repeat(256));
    for target in [seventeen.as_str(), long.as_str(), "/a%01b", "/x%7f"] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (
                reply.status,
                body(&reply).as_str(),
                reply.contentType.as_str(),
                policy(&reply).as_str()
            ),
            (404, "Not found", "text/plain", SITE),
            "{}",
            &target[..target.len().min(20)]
        );
        assert!(!header(&reply, VERSION).is_empty());
        assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff");
    }
    // (An account that has no site says nothing of its own to such a path, as to any other.)
    assert_eq!(header(&page(&chain, "bob", &seventeen), VERSION), "");

    // 7. `?v=<id>` keeps a script, and NOT A DOCUMENT: a page framed with `?v=` would be kept for a year after it was replaced.
    let cache = |target: &str| header(&get(&chain, "alice", target), "Cache-Control");
    assert_eq!(
        cache(&format!("/frame.html?v={}", core::handle_of(frame))),
        "no-cache"
    );
    assert_eq!(
        cache(&format!("/docs/?v={}", core::handle_of(docs))),
        "no-cache"
    );
    assert_eq!(
        cache(&format!("/?v={}", core::handle_of(b"<p>index</p>"))),
        "no-cache"
    );
    assert_eq!(
        cache(&format!(
            "/assets/app-B7hKq2Lx.js?v={}",
            core::handle_of(script)
        )),
        KEEP
    );
    assert_eq!(
        cache("//assets//app-B7hKq2Lx.js"),
        KEEP,
        "a hashed name, by its names"
    );

    // 6. A FILE STORED COMPRESSED IS NEVER DECODED HERE, whatever its size: 40 MiB of one byte is a few hundred
    // bytes stored. As stored to a client that takes Brotli; 406 to one that does not, GET and HEAD alike.
    let large = vec![b'a'; 40 << 20];
    let stored = crate::core::compress::compress(&large, 5);
    assert!(stored.len() < 100_000);
    let cid = store(&chain, alice, &stored);
    Wrapper::push_from(&chain, alice)
        .setPath("/site/large.js.br".into(), cid.to_string())
        .get()?;
    live(&chain, alice);
    let reply = ask(
        &chain,
        "alice",
        "GET",
        "/large.js",
        &[("Accept-Encoding", "gzip, br")],
    );
    assert_eq!(
        (
            reply.status,
            header(&reply, "Content-Encoding").as_str(),
            &reply.body[..]
        ),
        (200, "br", &stored[..]),
        "as stored, to a client that takes Brotli"
    );
    for (method, vary) in [
        ("GET", "Accept-Encoding, Sec-Fetch-Dest"),
        ("HEAD", "Accept-Encoding"),
    ] {
        let reply = ask(&chain, "alice", method, "/large.js", &[]);
        assert_eq!(
            (reply.status, header(&reply, "Vary").as_str()),
            (406, vary),
            "{method}, not decoded: {}",
            body(&reply)
        );
        assert!(!header(&reply, VERSION).is_empty());
    }

    // WHAT IS STORED UNDER A `.br` NAME AND IS NO BROTLI STREAM: 406 to a client that does not take Brotli, as
    // for every compressed file, never a fault of the service; sent as stored to one that takes Brotli, as
    // every compressed file is (a reader of another service relies on that).
    let not_br: &[u8] = b"these bytes were never compressed";
    let cid = store(&chain, alice, not_br);
    Wrapper::push_from(&chain, alice)
        .setPath("/site/broken.js.br".into(), cid.to_string())
        .get()?;
    live(&chain, alice);
    let reply = get(&chain, "alice", "/broken.js");
    assert_eq!(
        (
            reply.status,
            header(&reply, "Vary").as_str(),
            header(&reply, "Cache-Control").as_str()
        ),
        (406, "Accept-Encoding, Sec-Fetch-Dest", "no-store"),
        "{}",
        body(&reply)
    );
    assert!(!header(&reply, VERSION).is_empty());
    let reply = ask(
        &chain,
        "alice",
        "GET",
        "/broken.js",
        &[("Accept-Encoding", "br")],
    );
    assert_eq!(
        (
            reply.status,
            header(&reply, "Content-Encoding").as_str(),
            &reply.body[..]
        ),
        (200, "br", not_br),
        "as stored"
    );
    // (The site still answers after it.)
    assert_eq!(get(&chain, "alice", "/frame.html").status, 200);

    // 4. A `_csp` THAT IS THERE AND CANNOT BE USED CLOSES THE SITE, as `_csp-paths` does: never the default in its place.
    let two_lines: &[u8] = b"default-src 'self'\n# a note";
    let too_long = vec![b'x'; 5000];
    for bad in [two_lines, &too_long[..], b""] {
        put(&chain, alice, "/site/_csp", bad);
        live(&chain, alice);
        for target in [
            "/",
            "/frame.html",
            "/assets/app-B7hKq2Lx.js",
            "/nothing.js",
            seventeen.as_str(),
        ] {
            assert_eq!(
                policy(&page(&chain, "alice", target)),
                CLOSED,
                "{}",
                &target[..target.len().min(20)]
            );
        }
    }
    Ok(())
}

/// THE ENTERING PAGE, WITH THE VAULT'S PAGES IN FILES (the http service,
/// `vaultTakesEntries`; the review's finding 1). A signed-out visitor
/// loading an app's page is sent to the entering page on that app's own
/// host if the vault has one (`/enter.html`), and to the supervisor's
/// sign-in page if it has none. The http service used to look for it in
/// `sites` alone: with the vault's site kept in its `site` folder, every
/// such visitor was sent the old way. This test is here, with the site
/// rule's, because the http service has no tests of its own and the fact
/// under test is where a site's page is looked for; it FAILS on an http
/// service from before that fix.
#[psibase::test_case(packages("Ipfs"))]
fn a_signed_out_page_load_is_sent_to_the_entering_page_when_the_vaults_pages_are_in_files(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let vault = account!("vault");
    // (The package Vault is not in this chain: the account is made here, with no row in `sites`.)
    let _ = chain.new_account(vault);
    publish(&chain, alice, "/site", &[("index.html", b"<p>hi</p>")]);
    // Only a test node's own connection may say so: its vault is unlocked as a test node's is.
    chain.unlock_vault();
    let reply = chain.http(&HttpRequest {
        host: format!("x-http.{HOST}"),
        method: "PUT".into(),
        target: "/identity_gate".into(),
        contentType: "application/json".into(),
        body: br#"{"required":true}"#.to_vec().into(),
        headers: Vec::new(),
    })?;
    assert_eq!(reply.status, 200, "{}", body(&reply));
    // A browser's top-level page load, with no session.
    let load = |target: &str, dest: &str| {
        let reply = ask(
            &chain,
            "alice",
            "GET",
            target,
            &[
                ("Accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
                ("Sec-Fetch-Dest", dest),
                ("Sec-Fetch-Mode", "navigate"),
            ],
        );
        assert_eq!(reply.status, 302, "{target}: {}", body(&reply));
        header(&reply, "Location")
    };

    // The vault has no entering page: the sign-in page, as before there was one.
    let location = load("/", "document");
    assert!(
        location.contains("sign-in") && location.contains("app=alice"),
        "{location}"
    );

    // The vault's pages are published where they are kept now: its `site` folder in Files. Nothing in `sites`.
    // The entering page is STORED COMPRESSED, as the package carries it (`enter.html.br`): the http service's
    // own question whether the page is there must take Brotli, or the answer is 406 and no visitor is sent to it.
    publish(&chain, vault, "/site", &[("index.html", b"<p>vault</p>")]);
    let entering = format!(
        "<!doctype html>{}",
        "<p>entering, entering, entering</p>".repeat(40)
    );
    super::compressed::put_compressed(&chain, vault, "/site/enter.html", entering.as_bytes(), 5);
    live(&chain, vault);
    assert_eq!(
        ask(&chain, "vault", "HEAD", "/enter.html", &[]).status,
        406,
        "the page is stored compressed"
    );
    assert_eq!(
        load("/", "document"),
        "/common/enter?path=/",
        "the entering page, on the app's own host"
    );
    assert_eq!(
        load("/some/page?x=1", "document"),
        format!("/common/enter?path={}", "/some/page%3Fx%3D1"),
        "with the way back"
    );
    // A page loaded in a frame goes where it went before: the entering page refuses to be framed.
    let location = load("/", "iframe");
    assert!(location.contains("sign-in"), "{location}");

    // Without the page, no entering again (the answer is the folder's, asked each time).
    Wrapper::push_from(&chain, vault)
        .unpin("/site/enter.html".into())
        .get()?;
    live(&chain, vault);
    assert!(load("/", "document").contains("sign-in"));

    // An entering page kept in `sites` and stored with gzip (any account may store its pages so): it is there
    // for every browser, so the question must take gzip too, or `sites` refuses it (406) and it is judged absent.
    sites::Wrapper::push_from(&chain, vault)
        .storeSys(
            "/enter.html".into(),
            "text/html".into(),
            Some("gzip".into()),
            b"(bytes stored as gzip)".to_vec().into(),
        )
        .get()?;
    chain.finish_block();
    assert_eq!(
        ask(
            &chain,
            "vault",
            "HEAD",
            "/enter.html",
            &[("Accept-Encoding", "br")]
        )
        .status,
        406,
        "`sites` refuses a gzip row to a request that takes Brotli only"
    );
    assert_eq!(load("/", "document"), "/common/enter?path=/");
    Ok(())
}

/// THE SHARED LIBRARY (`/common/...`) IS `common-api`'S SITE IN FILES, served on every host; and the page a page load
/// gets where nothing answers is a file of it. No other account's folder is ever served under `/common/`.
#[psibase::test_case(packages("Ipfs", "IpfsSiteTest"))]
fn the_shared_library_is_served_on_every_host_from_common_apis_folder_and_from_no_other(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    // A test chain is booted without the pages of its packages: the library's folder is stored here, as the
    // package `CommonApi` carries it (`site/common-api/...`, the policy of its one page in `_csp-paths`).
    publish(
        &chain,
        account!("common-api"),
        "/site",
        &[
            ("common/common-lib.js", b"library()"),
            (
                "common/default-pages/index.html",
                b"<p>Nothing here yet</p>",
            ),
            (
                "_csp-paths",
                br#"{"/common/default-pages/index.html":"default-src 'self'; frame-src 'none'"}"#,
            ),
        ],
    );
    let library = site_id(&chain, account!("common-api"), "/site");
    // An account with a site that holds a `common` folder of its own, an account with a server, and one with nothing.
    publish(
        &chain,
        alice,
        "/site",
        &[
            ("index.html", b"<p>alice</p>"),
            ("common/common-lib.js", b"alices()"),
            ("common/x.js", b"never()"),
        ],
    );
    for host in [
        "alice",
        "site-app",
        "bob",
        "common-api",
        "ipfs",
        "vault",
        "supervisor",
        "home",
    ] {
        let reply = get(&chain, host, "/common/common-lib.js");
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, "text/javascript"),
            "{host}"
        );
        assert_eq!(
            header(&reply, VERSION),
            library,
            "{host}: the library's folder, whoever's host"
        );
        assert_eq!(body(&reply), "library()", "{host}");
        assert_eq!(header(&reply, "Access-Control-Allow-Origin"), "*", "{host}");
        assert_eq!(get(&chain, host, "/common/x.js").status, 404, "{host}");
        // Files only: no document for a path of the library that names nothing. And NOT the "Nothing here yet" page
        // either, on any host: that page says "this account has no page", and would run the library's script under
        // its own policy on the host asked (the vault's, the supervisor's).
        let reply = page(&chain, host, "/common/zz/route");
        assert_eq!(reply.status, 404, "{host}");
        assert!(
            !body(&reply).contains("Nothing here yet"),
            "{host}: {}",
            body(&reply)
        );
        assert!(
            body(&reply).contains("was not found"),
            "{host}: {}",
            body(&reply)
        );
        // None of that page's headers either: not its policy, no version of the library's folder.
        assert_eq!(
            (
                header(&reply, "Content-Security-Policy").as_str(),
                header(&reply, VERSION).as_str(),
                header(&reply, "Vary").as_str()
            ),
            ("", "", ""),
            "{host}"
        );
    }
    // AN ACCOUNT THAT HAS `sites` AS ITS REGISTERED SERVER (the installer registers it for a package that dropped
    // its own server) and its site in Files: `sites` is step 2, not "the app's server", so its "nothing" falls
    // through to the folder as a SITE (alice's index, and not the "Nothing here yet" page).
    psibase::services::http_server::Wrapper::push_from(&chain, alice)
        .registerServer(account!("sites"))
        .get()?;
    chain.finish_block();
    let reply = page(&chain, "alice", "/");
    assert_eq!((reply.status, body(&reply).as_str()), (200, "<p>alice</p>"));
    // The settings of the library's folder are not served.
    assert_eq!(get(&chain, "alice", "/_csp-paths").status, 404);
    // A PAGE LOAD THAT NOTHING ANSWERS: the library's "Nothing here yet" page, 404, with that page's own policy. WHEN
    // it is shown is what `sites` decided while the page was its own row (Sites.cpp, getDefaultPage), kept exactly.
    let reply = page(&chain, "bob", "/");
    assert_eq!(
        (
            reply.status,
            reply.contentType.as_str(),
            body(&reply).as_str()
        ),
        (404, "text/html", "<p>Nothing here yet</p>")
    );
    assert!(
        header(&reply, "Content-Security-Policy").contains("frame-src 'none'"),
        "{}",
        header(&reply, "Content-Security-Policy")
    );
    // What is at this address depends on what the client accepts: said, and no tag to keep it by.
    assert_eq!(
        (
            header(&reply, "Vary").as_str(),
            header(&reply, "ETag").as_str()
        ),
        ("Accept, Accept-Encoding, Sec-Fetch-Dest", "")
    );
    // An account that does not exist gets it too.
    assert_eq!(
        body(&page(&chain, "nosuchacct", "/a/route")),
        "<p>Nothing here yet</p>"
    );
    // Only a client that weighs text/html ABOVE text/plain: a subresource, fetch() and a CLI get the plain 404.
    let plain = |reply: HttpReply, why: &str| {
        assert_eq!(reply.status, 404, "{why}");
        assert!(
            body(&reply).contains("was not found"),
            "{why}: {}",
            body(&reply)
        );
    };
    for accept in ["TEXT/HTML", "text/html;q=0.9, text/plain;q=0.5"] {
        assert_eq!(
            body(&ask(&chain, "bob", "GET", "/", &[("Accept", accept)])),
            "<p>Nothing here yet</p>",
            "{accept}"
        );
    }
    for accept in [
        "*/*",
        "text/*",
        "text/html;q=0",
        "text/html, text/plain",
        "text/css,*/*;q=0.1",
    ] {
        plain(
            ask(&chain, "bob", "GET", "/", &[("Accept", accept)]),
            accept,
        );
    }
    plain(get(&chain, "bob", "/"), "no Accept");
    // Never on the host of `sites`, nor for an account that has an index.html or a proxy in `sites`: it has a site
    // there, and a path of it that names nothing is the plain 404. (The proxy case is test_sites.py's.)
    plain(page(&chain, "sites", "/zz"), "the host of sites");
    psibase::services::sites::Wrapper::push_from(&chain, bob)
        .storeSys(
            "/index.html".to_string().into(),
            "text/html".into(),
            None,
            b"<p>bob in sites</p>".to_vec(),
        )
        .get()?;
    chain.finish_block();
    assert_eq!(body(&page(&chain, "bob", "/")), "<p>bob in sites</p>");
    plain(
        page(&chain, "bob", "/missing"),
        "an account with an index in sites",
    );
    Ok(())
}

/// The file store's own page is a site like any other: the folder `site`
/// of the account `ipfs`'s files, served by its query service after its
/// own addresses (`/ipfs/…`, `/@…`, its queries). `sites` is not asked:
/// the account's registered server answers. (`sites` is on this chain,
/// brought by what Ipfs depends on, and holds nothing for `ipfs`.)
#[psibase::test_case(packages("Ipfs"))]
fn the_file_stores_own_page_is_the_site_folder_of_its_own_account_and_sites_is_not_asked(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    const POLICY: &str = "default-src 'self';frame-ancestors 'none';";
    const APP: &[u8] = b"<p>Files</p>";
    publish(
        &chain,
        IPFS,
        "/site",
        &[
            ("index.html", APP),
            ("_spa", b""),
            ("_csp", POLICY.as_bytes()),
            ("client/client-plugin.wasm", b"\0asm plugin"),
        ],
    );
    let site = site_id(&chain, IPFS, "site");
    Wrapper::push_from(&chain, alice)
        .mkdir("/docs".into())
        .get()?;
    put(&chain, alice, "/docs/a.txt", b"a");
    chain.finish_block();

    // The page, with the policy and the version of the folder it is from.
    let is_the_app = |reply: HttpReply, what: &str| {
        assert_eq!(
            (reply.status, body(&reply).as_str()),
            (200, "<p>Files</p>"),
            "{what}"
        );
        assert_eq!(
            (
                header(&reply, "Content-Security-Policy").as_str(),
                header(&reply, VERSION)
            ),
            (POLICY, site.clone()),
            "{what}"
        );
    };
    is_the_app(page(&chain, "ipfs", "/"), "the front page");
    // An account's folder, opened as a page: the app, which shows it.
    is_the_app(page(&chain, "ipfs", "/@alice/docs"), "a folder as a page");
    // An address that names nothing, as a page: the app, which says so —
    // also where the missing name has an ending, which the site left to
    // itself answers with its not-found.
    is_the_app(
        page(&chain, "ipfs", "/@alice/nothing"),
        "nothing, as a page",
    );
    is_the_app(
        page(&chain, "ipfs", "/@alice/docs/nope.cpp"),
        "a missing file, as a page",
    );
    is_the_app(
        page(&chain, "ipfs", "/@nobody"),
        "no such account, as a page",
    );

    // A file of the site, to whoever asks.
    let reply = get(&chain, "ipfs", "/client/client-plugin.wasm");
    assert_eq!(
        (reply.status, reply.contentType.as_str(), &reply.body[..]),
        (200, "application/wasm", &b"\0asm plugin"[..])
    );
    assert_eq!(header(&reply, VERSION), site);

    // The store's own addresses come first and are what they were: a file
    // is its bytes, a listing is a listing, and what is missing is missing
    // to a request that is not a page load.
    let reply = get(&chain, "ipfs", "/@alice/docs/a.txt");
    assert_eq!((reply.status, body(&reply).as_str()), (200, "a"));
    assert_eq!(header(&reply, VERSION), "", "not a file of the site");
    assert_eq!(
        get(&chain, "ipfs", "/@alice/docs").contentType,
        "application/json"
    );
    assert_eq!(get(&chain, "ipfs", "/@alice/docs/nope.cpp").status, 404);
    // The site's settings are read by the service and are no files of the
    // site: their address is the page's, as any address that names none is.
    is_the_app(page(&chain, "ipfs", "/_csp"), "a setting's name");
    Ok(())
}

/// A path too long to be a row of `sites` is not there: `sites` is asked
/// first for every account, with the path in a row's key, and the node
/// refuses a key longer than a key may be with an error. Such a path is
/// the not-found of whoever answers next, on every host: one served by
/// `sites` alone, one with a site in Files, one with nothing. And what CAN
/// be a row still is one, to the last byte.
#[psibase::test_case(packages("Ipfs"))]
fn a_path_too_long_to_be_a_row_of_sites_is_not_found_on_every_host_and_never_the_nodes_error(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let carol = account!("carol");
    chain.new_account(carol)?;
    // bob: `sites` alone. alice: a site in Files. carol: nothing.
    let in_sites = |path: &str| {
        sites::Wrapper::push_from(&chain, bob).storeSys(
            path.to_string().into(),
            "text/plain".into(),
            None,
            b"in sites".to_vec().into(),
        )
    };
    in_sites("/index.html").get()?;
    publish(&chain, alice, "/site", &[("index.html", b"<p>hi</p>")]);
    chain.finish_block();
    let named = |bytes: usize| format!("/{}", "n".repeat(bytes - 1));

    // The longest path `sites` can hold: found by storing, so that this
    // test does not repeat the service's arithmetic.
    let longest = (60..=140)
        .rev()
        .find(|&bytes| in_sites(&named(bytes)).get().is_ok())
        .expect("sites stores no path of 60 bytes");
    chain.finish_block();
    assert!(
        in_sites(&named(longest + 1)).get().is_err(),
        "a longer path was stored"
    );
    let reply = get(&chain, "bob", &named(longest));
    assert_eq!(
        (reply.status, body(&reply).as_str()),
        (200, "in sites"),
        "the longest path that is a row ({longest} bytes) is served"
    );

    // Every longer path, on every host, to a request and to a page load.
    for bytes in (longest + 1..=longest + 24).chain([256, 1000]) {
        for account in ["bob", "alice", "carol"] {
            let target = named(bytes);
            assert_eq!(
                get(&chain, account, &target).status,
                404,
                "{account}, {bytes} bytes"
            );
            assert_eq!(
                page(&chain, account, &target).status,
                404,
                "{account}, {bytes} bytes, as a page"
            );
        }
    }
    // NEAR THE BOUND, a path that can be a row and is none: `sites` then
    // looks for its index page, `<path>/index.html`, which cannot be a row.
    // That second question is not asked either.
    for bytes in longest - 12..=longest {
        let target = format!("/{}", "m".repeat(bytes - 1));
        for account in ["bob", "alice", "carol"] {
            assert_eq!(
                get(&chain, account, &target).status,
                404,
                "{account}, {bytes} bytes, no row: the index page under it"
            );
        }
    }
    // (alice's is her site's own not-found: it says which site it is of.)
    assert!(!header(&get(&chain, "alice", &named(256)), VERSION).is_empty());
    Ok(())
}

/// A SINGLE-PAGE SITE SAYS WHICH OF ITS PATHS ARE ROUTES WHATEVER THEIR ENDING: `_routes`, one prefix a line
/// (gofractally/psibase#2740: the dock's address of an app's page, `/@auth-multi/new.html`, loaded by itself, was
/// "Not found"). A real file still wins, no path that no line covers changes, the settings are no routes, and a
/// `_routes` that is not good as a whole gives the site no routes at all (SITES.md, "Settings").
#[psibase::test_case(packages("Ipfs"))]
fn a_single_page_site_lists_the_paths_that_are_routes_whatever_their_ending_and_every_other_answer_is_as_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    const INDEX: &str = "<p>the one page</p>";
    let files: Vec<(&str, &[u8])> = vec![
        ("index.html", INDEX.as_bytes()),
        ("assets/app.js", b"run()"),
        // A REAL FILE under what is about to be a listed prefix.
        ("@app/logo.png", PNG),
        ("_spa", b""),
        ("_immutable.txt", b"assets/app.js\n"),
    ];
    publish(&chain, alice, "/site", &files);
    let answer = |account: &str, target: &str| {
        let reply = page(&chain, account, target);
        (reply.status, body(&reply))
    };
    let the_page = (200, INDEX.to_string());
    let not_found = (404, "Not found".to_string());
    let routes = |text: &[u8]| {
        put(&chain, alice, "/site/_routes", text);
        live(&chain, alice);
    };

    // NO `_routes`: as it always was. A missing path with no ending is the app's; one with an ending is not found.
    assert_eq!(answer("alice", "/@app/route"), the_page);
    for target in ["/@app/new.html", "/@app/a/b.js", "/@x.js", "/assets/x.js"] {
        assert_eq!(answer("alice", target), not_found, "{target}, no _routes");
    }
    // (In single-page mode a setting's own name with no ending is a missing path like any other, as before this
    // setting; one with an ending is not found. None is ever sent as a file.)
    assert_eq!(answer("alice", "/_spa"), the_page);
    assert_eq!(answer("alice", "/_immutable.txt"), not_found);
    // (And `/_routes`, in a site that has no such file: a missing path with no ending, as it was.)
    assert_eq!(answer("alice", "/_routes"), the_page);

    // `/@` AND `/docs/v1.2` ARE LISTED.
    routes(b"/@\n/docs/v1.2\n");
    let version = site_id(&chain, alice, "/site");
    // #2740: the address loaded by itself. A LINE COVERS WHAT BEGINS WITH IT, AS WRITTEN: the paths under a name
    // that begins so, one name that begins so, the line itself, and what goes on after it within the same name.
    for target in [
        "/@app/new.html",
        "/@app/new.html?x=1",
        "/@app/a/b.js",
        "/@x.js",
        "/@",
        "/docs/v1.2",
        "/docs/v1.2/a.css",
        "/docs/v1.25.html",
        // (THE PATH IS OF ITS NAMES, decoded: every spelling of a route is that route.)
        "//@app//new.html/",
        "/%40app/new%2Ehtml",
    ] {
        let reply = page(&chain, "alice", target);
        assert_eq!(
            (
                reply.status,
                reply.contentType.as_str(),
                body(&reply).as_str()
            ),
            (200, "text/html", INDEX),
            "{target}"
        );
        // (The single page as for any route: of this version, with the page's own tag, asked about each time.)
        assert_eq!(
            (
                header(&reply, VERSION),
                header(&reply, "Cache-Control"),
                header(&reply, "ETag")
            ),
            (
                version.clone(),
                "no-cache".to_string(),
                format!("\"{}\"", core::handle_of(INDEX.as_bytes()))
            ),
            "{target}"
        );
    }
    // (A fetch gets what a page load gets.)
    assert_eq!(body(&get(&chain, "alice", "/@app/new.html")), INDEX);
    // WHAT NO LINE COVERS is as before: a file's name that names nothing is not found.
    for target in [
        "/assets/x.js",
        "/docs/v1.1",
        "/docs/v1.js",
        "/x/@app/new.html",
        "/a@.js",
    ] {
        assert_eq!(answer("alice", target), not_found, "{target}");
    }
    // A REAL FILE ALWAYS WINS, under a listed prefix too.
    let logo = page(&chain, "alice", "/@app/logo.png");
    assert_eq!(
        (logo.status, logo.contentType.as_str(), &logo.body[..]),
        (200, "image/png", PNG)
    );
    assert_eq!(body(&get(&chain, "alice", "/assets/app.js")), "run()");
    // `_routes` ITSELF, where the site has the file: never sent, and in no case a route (it has no ending).
    for target in ["/_routes", "//_routes/", "/_routes?x=1"] {
        assert_eq!(answer("alice", target), not_found, "{target}");
    }

    // A LINE THAT WOULD COVER THE SETTINGS covers none of them: they are not pages, and not routes.
    routes(b"/\n");
    for target in ["/_routes", "/_immutable.txt"] {
        assert_eq!(
            answer("alice", target),
            not_found,
            "{target}, with `/` listed"
        );
    }
    // (With `/` listed every other missing path is a route, by the site's own word; a file is still the file.)
    assert_eq!(answer("alice", "/assets/x.js"), the_page);
    assert_eq!(body(&get(&chain, "alice", "/assets/app.js")), "run()");
    // A RESERVED PATH IS NOT A ROUTE THE SITE LISTS, though `/` begins it: what every host keeps for the shared
    // library (`/common/…`) is not this site's to answer. Over HTTP the site is not even asked (the http service
    // asks the library's account, which has no site on this chain): not her page, and not her site's not-found.
    for target in ["/common/nothing.js", "/common/app/new.html"] {
        let reply = page(&chain, "alice", target);
        assert_eq!(reply.status, 404, "{target}, with `/` listed");
        assert!(!body(&reply).contains("the one page"), "{target}");
        assert_eq!(header(&reply, VERSION), "", "{target}");
    }
    // And THE STORE ITSELF, asked for her site at such a path (`serveSite`, what an app's own server asks through
    // the SDK's `serve_site`), has no answer: reserved before her folder is read. (The same question for a path
    // that is hers is her page.)
    let asked = |target: &str| {
        psibase::services::r_ipfs::Wrapper::push(&chain)
            .serveSite(
                alice,
                "site".to_string(),
                HttpRequest {
                    host: format!("alice.{HOST}"),
                    method: "GET".into(),
                    target: target.into(),
                    contentType: "".into(),
                    body: Vec::new().into(),
                    headers: Vec::new(),
                },
            )
            .get()
            .unwrap()
            .map(|reply| (reply.status, body(&reply)))
    };
    assert_eq!(asked("/assets/x.js"), Some(the_page.clone()));
    for target in [
        "/common/nothing.js",
        "/common/app/new.html",
        "/common/route",
    ] {
        assert_eq!(asked(target), None, "{target}, with `/` listed");
    }
    chain.finish_block();

    // ALL OR NOTHING: a `_routes` that is not good as a whole gives the site NO routes, and the site answers
    // exactly as without the file (it is not closed). Both sides of each cap, and one bad line among good ones.
    let line = |bytes: usize| format!("/{}\n", "f".repeat(bytes - 2));
    let full = format!("{}{}/@\n", line(132).repeat(30), line(133));
    assert_eq!((full.len(), full.lines().count()), (4096, 32));
    for (text, good, what) in [
        (full, true, "32 prefixes in 4096 bytes"),
        (
            format!("/@\n{}{}", line(132).repeat(30), line(134)),
            false,
            "4097 bytes",
        ),
        // (`/@` is its FIRST line: the first 32 are not used either.)
        (format!("/@\n{}", "/f\n".repeat(32)), false, "33 prefixes"),
        (
            "/@\nassets\n/docs/v1.2\n".to_string(),
            false,
            "a line that is no prefix among good ones",
        ),
        // (More than one chunk, which a file that is not one plain chunk always is: its size is in the folder's
        // row, and it is not read at all.)
        (format!("/@\n{}", line(CHUNK)), false, "more than one chunk"),
        ("/@\n".to_string(), true, "a good file again"),
    ] {
        routes(text.as_bytes());
        assert_eq!(
            answer("alice", "/@app/new.html"),
            if good {
                the_page.clone()
            } else {
                not_found.clone()
            },
            "{what}"
        );
        assert_eq!(answer("alice", "/@app/route"), the_page, "{what}");
        assert_eq!(
            body(&get(&chain, "alice", "/assets/app.js")),
            "run()",
            "{what}"
        );
        // (Good or not, the file is there: its own path is neither sent nor routed.)
        assert_eq!(answer("alice", "/_routes"), not_found, "{what}");
    }
    // MARKED AS STORED COMPRESSED (no uploader does that to a setting): the service decodes nothing, so the file
    // is not read, WHATEVER ITS STORED BYTES SAY (here they say `/@`).
    let stored = store(&chain, alice, b"/@\n");
    Wrapper::push_from(&chain, alice)
        .setPath("/site/_routes.br".into(), stored.to_string())
        .get()?;
    live(&chain, alice);
    assert_eq!(
        entry_at(&chain, alice, "/site/_routes").unwrap().encoding,
        core::BR
    );
    assert_eq!(answer("alice", "/@app/new.html"), not_found);
    assert_eq!(answer("alice", "/@app/route"), the_page);

    // `_routes` IS A SETTING OF SINGLE-PAGE MODE: in a site without `_spa` it does nothing.
    publish(
        &chain,
        bob,
        "/site",
        &[("index.html", b"<p>bob</p>"), ("_routes", b"/@\n")],
    );
    for target in ["/@app/new.html", "/@app/route", "/_routes"] {
        assert_eq!(answer("bob", target), not_found, "{target}, no _spa");
    }
    // AND IT IS A FILE. A folder of that name is a folder of the site like any other, as it was: it lists nothing,
    // and its own pages are served.
    publish(
        &chain,
        bob,
        "/site",
        &[
            ("index.html", b"<p>bob</p>"),
            ("_spa", b""),
            ("_routes/index.html", b"<p>a folder</p>"),
            ("_routes/a.css", b"a{}"),
        ],
    );
    assert_eq!(answer("bob", "/@app/new.html"), not_found);
    assert_eq!(answer("bob", "/@app/route"), (200, "<p>bob</p>".into()));
    assert_eq!(answer("bob", "/_routes/"), (200, "<p>a folder</p>".into()));
    assert_eq!(answer("bob", "/_routes/a.css"), (200, "a{}".into()));
    let reply = page(&chain, "bob", "/_routes");
    assert_eq!(
        (reply.status, header(&reply, "Location").as_str()),
        (302, "/_routes/")
    );
    Ok(())
}
