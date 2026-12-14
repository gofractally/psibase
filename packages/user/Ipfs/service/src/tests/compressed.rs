//! On a simulated chain, over HTTP as a browser and a command-line client
//! ask: FILES STORED COMPRESSED (gofractally/psibase#2430; ../../../FORMAT.md,
//! "Compressed files").
//!
//! The uploader compressed the whole file with Brotli before chunking it.
//! What the chain stores, hashes and names by a content id is the
//! compressed bytes; it takes no id on trust and decompresses nothing. The
//! folder's entry says the stored bytes are Brotli. By NAME the stored
//! bytes are sent with `Content-Encoding: br` and the type the name says
//! (one chunk: in the reply; more: the rows of the chunks, which the node
//! sends in order); a request that does not take Brotli is told so (406).
//! By ID the stored bytes are sent as they are.

use super::*;
use crate::core::compress;

const HOST: &str = "psibase.io";
const BROWSER: (&str, &str) = ("Accept-Encoding", "gzip, deflate, br, zstd");

fn ask(
    chain: &Chain,
    host: &str,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: format!("{host}.{HOST}"),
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

/// A script: text that compresses well.
fn script(lines: u32) -> Vec<u8> {
    (0..lines)
        .flat_map(|i| {
            format!(
                "export const value{i} = compute({}, \"{}\");\n",
                i.wrapping_mul(2654435761) % 977,
                i % 13
            )
            .into_bytes()
        })
        .collect()
}

/// Text that compresses to about half: more than one chunk of it stays
/// more than one chunk.
fn hex_text(size: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut out = Vec::with_capacity(size + 2);
    while out.len() < size {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(format!("{:02x}", (state >> 32) as u8).as_bytes());
    }
    out.truncate(size);
    out
}

/// Stores the compressed form of `file` and puts it at `path` as an
/// uploader does: by the name of the IPFS form (`<path>.br`). Its stored
/// bytes and their id.
fn put_compressed(
    chain: &Chain,
    who: AccountNumber,
    path: &str,
    file: &[u8],
    quality: u32,
) -> (Vec<u8>, Cid) {
    let stored = compress::compress(file, quality);
    assert!(compress::worth(file.len() as u64, stored.len() as u64));
    let cid = store(chain, who, &stored);
    Wrapper::push_from(chain, who)
        .setPath(format!("{path}.br"), cid.to_string())
        .get()
        .unwrap();
    (stored, cid)
}

#[psibase::test_case(packages("Ipfs"))]
fn a_file_put_as_name_br_is_the_entry_name_marked_compressed_and_the_folders_id_covers_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let file = script(2000);
    let (stored, cid) = put_compressed(&chain, alice, "/app.js", &file, compress::BEST);
    assert_eq!(
        cid,
        core::handle_of(&stored),
        "its id is the id of the STORED bytes, which the chain hashed chunk by chunk"
    );
    assert!(stored.len() * 3 < file.len());

    // ONE entry, under the name the file is asked for by; `cid` and the size are of the stored bytes.
    let entry = entry_at(&chain, alice, "/app.js").unwrap();
    assert_eq!(
        (
            entry.name.as_str(),
            entry.cid,
            entry.tsize,
            entry.kind,
            entry.encoding
        ),
        ("app.js", cid, stored.len() as u64, FILE, core::BR)
    );
    assert!(entry_at(&chain, alice, "/app.js.br").is_none());
    assert_eq!(
        entries_of(&chain, &root_of(&chain, alice).unwrap().digest).len(),
        1
    );

    // THE FOLDER'S ID is the id the IPFS tools give the directory in which that file is `app.js.br`: the
    // encoding is in what is hashed, so it is not a fact one holder of the folder could set for another.
    let as_ipfs = core::folder_node(&[Entry {
        name: "app.js.br".into(),
        cid,
        tsize: stored.len() as u64,
        kind: FILE,
        encoding: core::PLAIN,
    }]);
    assert_eq!(
        root_of(&chain, alice).unwrap(),
        Cid::node(core::sha256(&as_ipfs))
    );
    // The same stored bytes under the same name, NOT marked compressed, is another folder with another id:
    // bob's does not change what alice's says, nor the other way.
    store(&chain, bob, &stored);
    Wrapper::push_from(&chain, bob)
        .setPath("/app.js".into(), cid.to_string())
        .get()?;
    assert_ne!(root_of(&chain, bob), root_of(&chain, alice));
    assert_eq!(
        entry_at(&chain, bob, "/app.js").unwrap().encoding,
        core::PLAIN
    );
    assert_eq!(
        entry_at(&chain, alice, "/app.js").unwrap().encoding,
        core::BR
    );

    // A folder put whole (`putFolder`) names it the same way, and has the id computed where the tree was built.
    let logo = store(&chain, alice, b"\x89PNG not really");
    let folders = core::build_folders(
        &[
            ("js/app.js.br".to_string(), cid, stored.len() as u64),
            ("logo.png".to_string(), logo, 15),
        ],
        &[],
    )
    .unwrap();
    let top = put_specs(&chain, alice, &folders);
    a.setPath("/v2".into(), top.to_string()).get()?;
    assert_eq!(
        entry_at(&chain, alice, "/v2/js/app.js").unwrap().encoding,
        core::BR
    );
    assert_eq!(
        entry_at(&chain, alice, "/v2/logo.png").unwrap().encoding,
        core::PLAIN
    );

    // Moved and copied, it is what it was; replaced by a file that is not compressed, it is not.
    a.mv("/".into(), "app.js".into(), "/".into(), "main.js".into())
        .get()?;
    a.cp("/main.js".into(), "/copy.js".into()).get()?;
    assert!(entry_at(&chain, alice, "/app.js").is_none());
    assert_eq!(
        (
            entry_at(&chain, alice, "/main.js").unwrap().encoding,
            entry_at(&chain, alice, "/copy.js").unwrap().encoding
        ),
        (core::BR, core::BR)
    );
    let raw = put(&chain, alice, "/main.js", &file);
    let entry = entry_at(&chain, alice, "/main.js").unwrap();
    assert_eq!((entry.cid, entry.encoding), (raw, core::PLAIN));
    // And back: the compressed one in place of the plain one, by its IPFS name.
    a.setPath("/main.js.br".into(), cid.to_string()).get()?;
    let entry = entry_at(&chain, alice, "/main.js").unwrap();
    assert_eq!((entry.cid, entry.encoding), (cid, core::BR));
    assert_eq!(
        entries_of(&chain, &root_of(&chain, alice).unwrap().digest)
            .iter()
            .filter(|e| e.name.starts_with("main.js"))
            .count(),
        1
    );

    // ONE RULE, so that a folder and its IPFS form are one and the same: nothing else may be named `….br`.
    assert!(refused(a.mkdir("/old.br".into())).contains("ends in .br"));
    let empty = Cid::parse(EMPTY_FOLDER).unwrap();
    a.mkdir("/docs".into()).get()?;
    assert!(refused(a.setPath("/docs.br".into(), empty.to_string())).contains("ends in .br"));
    assert!(
        refused(a.mv("/".into(), "v2".into(), "/".into(), "v2.br".into())).contains("ends in .br")
    );
    // A compressed file renamed to `x.br` is the compressed form of a file named `x.br`: its link is `x.br.br`.
    a.cp("/copy.js".into(), "/x.br".into()).get()?;
    assert_eq!(
        entry_at(&chain, alice, "/x.br").unwrap().link_name(),
        "x.br.br"
    );
    // A file that is NOT compressed cannot be given such a name: it would be read as compressed.
    put(&chain, alice, "/plain.txt", b"as it is");
    assert!(refused(a.mv(
        "/".into(),
        "plain.txt".into(),
        "/".into(),
        "plain.br".into()
    ))
    .contains("ends in .br"));

    // Counted and released as any file.
    chain.finish_block();
    every_count_is_exact(&chain, "compressed files named, moved, copied and replaced");
    for path in [
        "/main.js",
        "/copy.js",
        "/x.br",
        "/v2",
        "/docs",
        "/plain.txt",
    ] {
        a.unpin(path.into()).get()?;
    }
    Wrapper::push_from(&chain, bob)
        .unpin("/app.js".into())
        .get()?;
    while a.collect(2000).get()? {}
    every_count_is_exact(&chain, "all of it unpinned");
    assert_eq!(
        rows::<Chunk, ChunkTable>(&chain),
        0,
        "the compressed chunks are released when nothing names them"
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn by_name_a_compressed_file_is_sent_as_brotli_or_refused_and_by_id_it_is_its_stored_bytes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/site".into()).get()?;
    // One chunk of stored bytes; and more than one (3 MiB that compress to about half).
    let small = script(3000);
    let (small_stored, small_id) =
        put_compressed(&chain, alice, "/site/app.js", &small, compress::BEST);
    let big = hex_text(3 * CHUNK + 11);
    let (big_stored, big_id) =
        put_compressed(&chain, alice, "/site/data.txt", &big, compress::INTERACTIVE);
    assert!(
        small_id.is_raw() && !big_id.is_raw() && big_stored.len() > CHUNK,
        "{} stored bytes",
        big_stored.len()
    );
    // A file that is not compressed, beside them.
    let plain = put(&chain, alice, "/site/logo.png", b"\x89PNG not really");
    chain.finish_block();
    let site = entry_at(&chain, alice, "/site").unwrap().cid;

    // ---- BY NAME, one chunk: the stored bytes, said to be Brotli, with the type the NAME says. ----
    for target in [
        "/@alice/site/app.js".to_string(),
        format!("/ipfs/{site}/app.js"),
    ] {
        let reply = ask(&chain, "ipfs", "GET", &target, &[BROWSER]);
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, "text/plain; charset=utf-8"),
            "{target}"
        );
        assert_eq!(
            (
                header(&reply, "Content-Encoding").as_str(),
                header(&reply, "Vary").as_str()
            ),
            ("br", "Accept-Encoding"),
            "{target}"
        );
        assert_eq!(
            header(&reply, "ETag"),
            format!("\"{small_id}\""),
            "{target}: the tag is the id of what is stored and sent"
        );
        assert_eq!(
            header(&reply, SEND_ROWS_HEADER),
            "",
            "{target}: one chunk is an ordinary reply"
        );
        assert!(
            reply.body[..] == small_stored[..],
            "{target}: the body is the stored bytes, untouched"
        );
        assert!(
            compress::decompress(&reply.body[..], usize::MAX).as_deref() == Some(&small[..]),
            "{target}: which decode to the file"
        );
        assert_eq!(
            (
                header(&reply, "Content-Security-Policy").as_str(),
                header(&reply, "X-Content-Type-Options").as_str()
            ),
            ("sandbox; default-src 'none'", "nosniff")
        );
    }

    // ---- BY NAME, more than one chunk: the rows of the stored chunks, for the node to send in order. ----
    for target in [
        "/@alice/site/data.txt".to_string(),
        format!("/ipfs/{site}/data.txt"),
    ] {
        let reply = ask(&chain, "ipfs", "GET", &target, &[BROWSER]);
        let record = rows_as(&chain, &reply, &big_stored, &target, "br");
        assert_eq!(
            (
                reply.contentType.as_str(),
                header(&reply, "Vary").as_str(),
                header(&reply, "ETag")
            ),
            (
                "text/plain; charset=utf-8",
                "Accept-Encoding",
                format!("\"{big_id}\"")
            ),
            "{target}"
        );
        // The rows, end to end as the node sends them, are one Brotli stream: the file.
        let sent: Vec<u8> = record
            .rows
            .iter()
            .flat_map(|row| {
                chain
                    .kv_get_bytes(
                        if row.db == 0 {
                            DbId::Service
                        } else {
                            DbId::WriteOnly
                        },
                        &row.key,
                    )
                    .unwrap()
            })
            .collect();
        assert!(
            compress::decompress(&sent, usize::MAX).as_deref() == Some(&big[..]),
            "{target}"
        );
    }

    // ---- BY NAME, a request that does not take Brotli: refused in a sentence. Nothing is decompressed here. ----
    for headers in [
        &[][..],
        &[("Accept-Encoding", "gzip, deflate")][..],
        &[("Accept-Encoding", "identity")][..],
        &[("Accept-Encoding", "gzip, br;q=0")][..],
    ] {
        for name in ["app.js", "data.txt"] {
            let reply = ask(
                &chain,
                "ipfs",
                "GET",
                &format!("/@alice/site/{name}"),
                headers,
            );
            assert_eq!(
                (reply.status, reply.contentType.as_str()),
                (406, "text/plain; charset=utf-8"),
                "{name} {headers:?}"
            );
            assert!(
                body(&reply).contains("stored compressed (Brotli)")
                    && body(&reply).contains("Accept-Encoding: br")
                    && body(&reply).contains("/ipfs/"),
                "{}",
                body(&reply)
            );
            assert_eq!(
                (
                    header(&reply, "Vary").as_str(),
                    header(&reply, "Content-Encoding").as_str(),
                    header(&reply, SEND_ROWS_HEADER).as_str()
                ),
                ("Accept-Encoding", "", "")
            );
        }
    }
    // `*` takes it; and a file that is NOT compressed is sent to anyone, with no encoding.
    assert_eq!(
        ask(
            &chain,
            "ipfs",
            "GET",
            "/@alice/site/app.js",
            &[("Accept-Encoding", "*")]
        )
        .status,
        200
    );
    let reply = ask(&chain, "ipfs", "GET", "/@alice/site/logo.png", &[]);
    assert_eq!(
        (
            reply.status,
            reply.contentType.as_str(),
            header(&reply, "Content-Encoding").as_str(),
            header(&reply, "Vary").as_str()
        ),
        (200, "image/png", "", "")
    );
    assert_eq!(header(&reply, "ETag"), format!("\"{plain}\""));

    // ---- BY ID: the stored bytes as they are, to anyone: that is what the id names. ----
    for headers in [&[][..], &[BROWSER][..]] {
        let reply = ask(&chain, "ipfs", "GET", &format!("/ipfs/{small_id}"), headers);
        assert_eq!(
            (
                reply.status,
                reply.contentType.as_str(),
                header(&reply, "Content-Encoding").as_str(),
                header(&reply, "Vary").as_str()
            ),
            (200, "application/octet-stream", "", "")
        );
        assert!(reply.body[..] == small_stored[..] && core::handle_of(&reply.body[..]) == small_id);
        let reply = ask(&chain, "ipfs", "GET", &format!("/ipfs/{big_id}"), headers);
        rows_of(&chain, &reply, &big_stored, "by id, more than one chunk");
        assert_eq!(reply.contentType, "application/octet-stream");
    }

    // ---- What a listing and `resolve` say: the stored size, and that it is compressed. ----
    let listing: serde_json::Value =
        serde_json::from_slice(&ask(&chain, "ipfs", "GET", "/@alice/site", &[]).body).unwrap();
    let rows: Vec<(String, u64, String)> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["name"].as_str().unwrap().to_string(),
                e["size"].as_u64().unwrap(),
                e["encoding"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "app.js".to_string(),
                small_stored.len() as u64,
                "br".to_string()
            ),
            (
                "data.txt".to_string(),
                big_stored.len() as u64,
                "br".to_string()
            ),
            ("logo.png".to_string(), 15, String::new())
        ]
    );
    let found = chain.graphql::<serde_json::Value>(IPFS, r#"query { resolve(account: "alice", folder: "", path: "/site/data.txt") { kind handle size encoding contentType singleChunk } folder(account: "alice", path: "/site") { entries { name encoding } } }"#)?;
    assert_eq!(
        found["data"]["resolve"],
        serde_json::json!({ "kind": "file", "handle": big_id.to_string(), "size": big_stored.len(), "encoding": "br", "contentType": "text/plain", "singleChunk": false })
    );
    assert_eq!(
        found["data"]["folder"]["entries"][2],
        serde_json::json!({ "name": "logo.png", "encoding": "" })
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn an_accounts_site_serves_its_compressed_files_as_what_their_names_say_with_content_encoding_br(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let page: Vec<u8> = format!(
        "<!doctype html><title>home</title>{}",
        "<p>a paragraph of the front page, said again</p>".repeat(60)
    )
    .into_bytes();
    let app = script(3000);
    let module = hex_text(3 * CHUNK + 5);
    let policy = b"default-src 'self'; script-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; font-src 'self'; object-src 'none'; base-uri 'none'".to_vec();
    // Stored as an uploader stores a site: each file compressed where that saves 5%, and named for it.
    let mut list = Vec::new();
    let mut kept = BTreeMap::new();
    for (path, file, quality) in [
        ("index.html", &page, compress::BEST),
        ("js/app.js", &app, compress::BEST),
        ("big.wasm", &module, compress::INTERACTIVE),
        ("logo.png", &b"\x89PNG not really".to_vec(), compress::BEST),
        ("_csp", &policy, compress::BEST),
    ] {
        let stored = compress::stored_form(path, file, quality);
        let bytes = stored.clone().unwrap_or_else(|| file.clone());
        let cid = store(&chain, alice, &bytes);
        let chunks: Vec<([u8; 32], u32)> = bytes
            .chunks(CHUNK)
            .map(|c| (core::sha256(c), c.len() as u32))
            .collect();
        list.push((
            if stored.is_some() {
                format!("{path}.br")
            } else {
                path.to_string()
            },
            cid,
            core::file_link(&chunks).1,
        ));
        kept.insert(path, (bytes, cid, stored.is_some()));
    }
    let names: Vec<&str> = list.iter().map(|(path, _, _)| path.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "index.html.br",
            "js/app.js.br",
            "big.wasm.br",
            "logo.png",
            "_csp"
        ],
        "a picture is compressed already; a site's policy is read by the service, as it is"
    );
    let id = put_specs(&chain, alice, &core::build_folders(&list, &[]).unwrap());
    Wrapper::push_from(&chain, alice)
        .setPath("/site".into(), id.to_string())
        .get()?;
    chain.finish_block();
    let version = id.to_string();

    // A page, a script: the type of the NAME, the stored bytes, `Content-Encoding: br`, on the account's own origin.
    for (target, path, kind) in [
        ("/", "index.html", "text/html"),
        ("/index.html", "index.html", "text/html"),
        ("/js/app.js", "js/app.js", "text/javascript"),
    ] {
        let (stored, cid, _) = &kept[path];
        let reply = ask(&chain, "alice", "GET", target, &[BROWSER]);
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, kind),
            "{target}: {}",
            body(&reply)
        );
        assert_eq!(
            (
                header(&reply, "Content-Encoding").as_str(),
                header(&reply, "Vary").as_str(),
                header(&reply, "ETag")
            ),
            ("br", "Accept-Encoding", format!("\"{cid}\"")),
            "{target}"
        );
        assert_eq!(header(&reply, "Psibase-Site-Version"), version, "{target}");
        assert!(reply.body[..] == stored[..], "{target}: the stored bytes");
        // The site's own policy (stored as it is) is on every reply.
        assert_eq!(
            header(&reply, "Content-Security-Policy").as_bytes(),
            &policy[..],
            "{target}"
        );
        // HEAD: the same headers, no body. And a browser that has it is told so without the bytes.
        let head = ask(&chain, "alice", "HEAD", target, &[BROWSER]);
        assert_eq!(
            (
                head.status,
                head.body.len(),
                header(&head, "Content-Encoding").as_str()
            ),
            (200, 0, "br"),
            "{target}"
        );
        let again = ask(
            &chain,
            "alice",
            "GET",
            target,
            &[BROWSER, ("If-None-Match", &format!("\"{cid}\""))],
        );
        assert_eq!((again.status, again.body.len()), (304, 0), "{target}");
    }
    assert!(
        compress::decompress(
            &ask(&chain, "alice", "GET", "/", &[BROWSER]).body[..],
            usize::MAX
        )
        .as_deref()
            == Some(&page[..])
    );

    // More than one chunk: the rows of the stored chunks, with the same headers.
    let (stored, cid, _) = &kept["big.wasm"];
    let reply = ask(&chain, "alice", "GET", "/big.wasm", &[BROWSER]);
    rows_as(
        &chain,
        &reply,
        stored,
        "a compressed module of the site",
        "br",
    );
    assert_eq!(
        (
            reply.contentType.as_str(),
            header(&reply, "Vary").as_str(),
            header(&reply, "ETag"),
            header(&reply, "Psibase-Site-Version")
        ),
        (
            "application/wasm",
            "Accept-Encoding",
            format!("\"{cid}\""),
            version.clone()
        )
    );

    // A REQUEST THAT DOES NOT TAKE BROTLI gets the file itself, decoded by the service (as `sites` does): the
    // same type, policy, tag and version, `Vary` (the address answers both), and no `Content-Encoding`.
    for (target, path, file) in [
        ("/", "index.html", &page),
        ("/js/app.js", "js/app.js", &app),
        ("/big.wasm", "big.wasm", &module),
    ] {
        let (_, cid, _) = &kept[path];
        let reply = ask(
            &chain,
            "alice",
            "GET",
            target,
            &[("Accept-Encoding", "gzip")],
        );
        assert_eq!(
            (
                reply.status,
                header(&reply, "Content-Encoding").as_str(),
                header(&reply, "Vary").as_str()
            ),
            (200, "", "Accept-Encoding"),
            "{target}: {}",
            body(&reply).chars().take(200).collect::<String>()
        );
        assert_eq!(
            (
                header(&reply, "ETag"),
                header(&reply, "Psibase-Site-Version")
            ),
            (format!("\"{cid}\""), version.clone()),
            "{target}"
        );
        assert_eq!(
            header(&reply, "Content-Security-Policy").as_bytes(),
            &policy[..],
            "{target}"
        );
        assert!(reply.body[..] == file[..], "{target}: the file, decoded");
        let with = ask(&chain, "alice", "GET", target, &[BROWSER]);
        assert_eq!(
            (reply.contentType.as_str(), header(&reply, "Cache-Control")),
            (with.contentType.as_str(), header(&with, "Cache-Control")),
            "{target}"
        );
        // No header at all is the same request; and one that has it is told so without the bytes.
        assert!(
            ask(&chain, "alice", "GET", target, &[]).body[..] == file[..],
            "{target}"
        );
        assert_eq!(
            ask(
                &chain,
                "alice",
                "GET",
                target,
                &[("If-None-Match", &format!("\"{cid}\""))]
            )
            .status,
            304,
            "{target}"
        );
        let head = ask(&chain, "alice", "HEAD", target, &[]);
        assert_eq!(
            (
                head.status,
                head.body.len(),
                header(&head, "Content-Encoding").as_str()
            ),
            (200, 0, ""),
            "{target}"
        );
    }
    // What is not compressed is sent to anyone.
    let reply = ask(&chain, "alice", "GET", "/logo.png", &[]);
    assert_eq!(
        (
            reply.status,
            reply.contentType.as_str(),
            header(&reply, "Content-Encoding").as_str()
        ),
        (200, "image/png", "")
    );

    // The id a plugin file is asked about (`/plugin-ids`) is the id of what is stored: the tag its address serves.
    let ids = chain
        .http(&HttpRequest {
            host: format!("ipfs.{HOST}"),
            method: "POST".into(),
            target: "/plugin-ids".into(),
            contentType: "application/json".into(),
            body: br#"{"files":[{"site":"alice","path":"/big.wasm"}]}"#.to_vec().into(),
            headers: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&ids.body).unwrap(),
        serde_json::json!({ "ids": [cid.to_string()] })
    );
    assert_eq!(*cid, core::handle_of(stored));

    // A policy that was stored compressed is not a policy, and a `_csp` that is there and is not one CLOSES THE
    // SITE: never the default in place of what a developer wrote (the uploaders never compress it).
    let squeezed = compress::compress(&policy, compress::BEST);
    let squeezed_id = store(&chain, alice, &squeezed);
    Wrapper::push_from(&chain, alice)
        .setPath("/site/_csp.br".into(), squeezed_id.to_string())
        .get()?;
    chain.finish_block();
    let reply = ask(&chain, "alice", "GET", "/logo.png", &[]);
    assert_eq!(
        header(&reply, "Content-Security-Policy"),
        crate::core::site_policy::UNREADABLE
    );
    Ok(())
}
