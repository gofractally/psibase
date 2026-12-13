//! THE RUST STORE OF FILES against the played host, and against what the
//! TS store writes: `../vectors/files-v1.json` names, for files of fixed
//! bytes under a fixed key, the content id and the id of every block as
//! each store writes it. Both stores are held to it (here, and in
//! `../stores/src/stores.test.ts`): a block has the id the vector names
//! only if it is byte for byte the block the other store wrote, so each
//! reads what the other wrote. Then two devices writing at once.
//!
//! `XFILES_VECTORS_WRITE=1` writes the vector file from this code instead
//! of checking against it (the TS test then says whether it agrees).

mod played;
use played::{serve, Wire, CHAIN_HEX, DOMAIN, NODE, NOW};
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use xfiles_client::api::HostFile;
use xfiles_client::files::{self, Files, CHUNK};
use xfiles_client::store::Store;
use xfiles_wire as wire;

const KEY: [u8; 32] = [0x4b; 32];
/// (name, bytes, seed, the size of a sealed block or 0 for unsealed, written by this store's own writer)
const CASES: [(&str, usize, u32, usize, bool); 5] = [
    ("sealed-as-ts-writes", 2 * CHUNK + 4321, 3, CHUNK, false),
    (
        "sealed-as-rust-writes",
        2 * CHUNK + 4321,
        3,
        files::PART,
        true,
    ),
    ("unsealed-one-block", 70_000, 4, 0, true),
    ("unsealed-as-ts-writes", 2 * CHUNK + 5, 5, 0, false),
    ("sealed-small", 1234, 6, files::PART, true),
];

/// The bytes of a case: byte `i` is the top byte of `(i + seed) * 2654435761` (32 bits).
fn bytes_of(size: usize, seed: u32) -> Vec<u8> {
    (0..size as u32)
        .map(|i| (i.wrapping_add(seed).wrapping_mul(2654435761) >> 24) as u8)
        .collect()
}
fn check(ok: bool, what: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(format!("NOT SO: {what}")))
    }
}
/// A block put at the host by another writer of the account (the page), stored and not yet named.
fn at_host(cid: &[u8], block: Vec<u8>) {
    NODE.with(|n| {
        let mut n = n.borrow_mut();
        let id = wire::cid_text(&wire::cid_bytes(0x55, &wire::cid_parts(cid).unwrap().1));
        let due = n.now_ms + wire::live::WINDOW_MS;
        n.blocks.insert(id.clone(), block);
        n.due.insert(id, due);
    })
}
fn stored() -> usize {
    NODE.with(|n| n.borrow().blocks.len())
}
fn live() -> usize {
    NODE.with(|n| {
        n.borrow()
            .due
            .values()
            .filter(|due| **due == played::LIVE)
            .count()
    })
}
fn vector_path() -> String {
    format!("{}/../vectors/files-v1.json", env!("CARGO_MANIFEST_DIR"))
}

async fn walk() -> Result<String> {
    let writing = std::env::var("XFILES_VECTORS_WRITE").is_ok();
    let vectors: serde_json::Value = if writing {
        serde_json::Value::Null
    } else {
        serde_json::from_str(
            &std::fs::read_to_string(vector_path())
                .map_err(|e| Error::new(format!("{}: {e}", vector_path())))?,
        )
        .unwrap()
    };
    let mut a = Files::new(Store::open(DOMAIN, Wire).await?);
    check(a.list().await?.is_empty(), "nothing is here at first")?;
    let mut written = Vec::new();
    for (name, size, seed, part, own) in CASES {
        let bytes = bytes_of(size, seed);
        let key = if part > 0 {
            Some(
                xfiles_client::seal_key(KEY)
                    .await?
                    .ok_or_else(|| Error::new("no key roots"))?,
            )
        } else {
            None
        };
        let path = format!("v/{name}");
        let file = if own {
            a.part = part;
            a.write_with(&path, &bytes, key.as_ref(), NOW).await?
        } else {
            // As the TS store writes it (blocks of 1 MiB, more than a plugin's request carries): the blocks are
            // put at the host as they are, and the file named.
            let mut parts = Vec::new();
            let mut links = Vec::new();
            for (index, piece) in bytes
                .chunks(if part > 0 { part - 16 } else { CHUNK })
                .enumerate()
            {
                let block = match &key {
                    Some(key) => files::seal_part(&key.key, index, piece)?,
                    None => piece.to_vec(),
                };
                let cid = wire::cid_bytes(0x55, &wire::sha256(&block));
                links.push(ipfs_core::Link {
                    cid: ipfs_core::Cid::raw(wire::sha256(&block)),
                    size: block.len() as u64,
                    tsize: block.len() as u64,
                });
                at_host(&cid, block);
                parts.push(cid);
            }
            // A FILE KEPT UNSEALED IN SEVERAL BLOCKS HAS A BLOCK OF ITS OWN ID (the node that links them: what the
            // host's read door is asked for). Its writer stores it, and the list names it with the parts.
            if key.is_none() && links.len() > 1 {
                let node = ipfs_core::file_node(&links);
                at_host(&wire::cid_bytes(0x70, &wire::sha256(&node)), node);
            }
            let file = HostFile {
                path: path.clone(),
                size: size as u64,
                cid: files::file_id(&bytes),
                sealed_key: key.map(|k| k.sealed).unwrap_or_default(),
                parts,
                time_ms: NOW,
            };
            a.name(file.clone()).await?;
            file
        };
        let parts: Vec<String> = file.parts.iter().map(|p| wire::cid_text(p)).collect();
        if !writing {
            let case = vectors["cases"]
                .as_array()
                .and_then(|cases| cases.iter().find(|c| c["name"] == name))
                .ok_or_else(|| Error::new(format!("no vector {name}")))?;
            check(
                case["cid"] == file.cid.as_str(),
                &format!("{name}: the content id is the vector's"),
            )?;
            check(
                case["parts"].as_array().map(|p| {
                    p.iter()
                        .map(|c| c.as_str().unwrap_or_default().to_string())
                        .collect::<Vec<_>>()
                }) == Some(parts.clone()),
                &format!("{name}: every block is the vector's"),
            )?;
        }
        written.push(format!("    {{ \"name\": \"{name}\", \"size\": {size}, \"seed\": {seed}, \"part\": {part}, \"cid\": \"{}\", \"parts\": [{}] }}", file.cid, parts.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(", ")));
    }
    if writing {
        let text = format!("{{\n  \"about\": \"Files of fixed bytes (byte i is the top byte of (i + seed) * 2654435761 in 32 bits) under one key, as the TS store (stores/src) and the Rust store (client/src/files.rs) write them: part is the size of a sealed block (0: stored unsealed, in chunks of 1 MiB). Both stores' tests are held to this file.\",\n  \"key\": \"{}\",\n  \"cases\": [\n{}\n  ]\n}}\n", wire::hex(&KEY), written.join(",\n"));
        std::fs::write(vector_path(), text).map_err(|e| Error::new(e.to_string()))?;
    }

    // ---- READ BY ANOTHER DEVICE (its own session, the list opened by the vault): whole, and a part across a
    // ---- part's edge, whatever size the writer's parts are
    let mut b = Files::new(Store::open(DOMAIN, Wire).await?);
    check(
        b.list().await?.len() == CASES.len(),
        "the other device sees every file",
    )?;
    for (name, size, seed, part, _) in CASES {
        let bytes = bytes_of(size, seed);
        let path = format!("v/{name}");
        check(
            b.read(&path).await? == bytes,
            &format!("{name}: read whole, checked against its content id"),
        )?;
        let edge = if part > 0 { part - 16 } else { CHUNK };
        let (first, last) = (
            edge.saturating_sub(100).min(size - 1),
            (edge + 4000).min(size - 1),
        );
        let before = NODE.with(|n| n.borrow().requests.len());
        check(
            b.read_range(&path, first as u64, last as u64).await? == bytes[first..=last],
            &format!("{name}: bytes {first}..={last}"),
        )?;
        let asked = NODE.with(|n| n.borrow().requests.len()) - before;
        check(
            asked <= 5,
            &format!(
                "{name}: a part of the file is read by the blocks that hold it ({asked} requests)"
            ),
        )?;
    }

    // ---- TWO DEVICES WRITE AT ONCE: each holds the list it read; different paths, and the same path
    a.write("w/from-a", &bytes_of(500, 7), true, NOW).await?;
    // (b is ANOTHER DEVICE here: its own tables, so nothing on it knows that a wrote.)
    played::device(1);
    let before = NODE.with(|n| n.borrow().requests.len());
    b.write("w/from-b", &bytes_of(700, 8), true, NOW).await?;
    played::device(0);
    let moves = NODE.with(|n| {
        n.borrow().requests[before..]
            .iter()
            .filter(|r| *r == "POST /root")
            .count()
    });
    check(
        moves == 2,
        "b's move is refused once (a moved the root), read again, and taken",
    )?;
    a.write("w/same", &bytes_of(40, 9), false, NOW).await?;
    b.write("w/same", &bytes_of(50, 10), false, NOW + 1).await?;
    a.remove("w/from-a").await?;
    let mut c = Files::new(Store::open(DOMAIN, Wire).await?);
    let listed: Vec<(String, u64)> = c
        .list()
        .await?
        .into_iter()
        .filter(|f| f.path.starts_with("w/"))
        .map(|f| (f.path, f.size))
        .collect();
    check(
        listed == [("w/from-b".to_string(), 700), ("w/same".to_string(), 50)],
        "per path the last writer holds, and nothing else is lost",
    )?;
    check(
        c.read("w/same").await? == bytes_of(50, 10)
            && c.read("w/from-b").await? == bytes_of(700, 8),
        "and both read",
    )?;
    // ON ONE DEVICE a store with an older picture is caught before anything is signed (the device has seen a later
    // root): it reads again and writes, with one root signed.
    let (before, signed) = (
        NODE.with(|n| n.borrow().requests.len()),
        played::SIGNED.with(|s| *s.borrow()),
    );
    b.write("w/again", &bytes_of(10, 11), false, NOW).await?;
    a.write("w/again2", &bytes_of(10, 12), false, NOW).await?;
    check(
        NODE.with(|n| {
            n.borrow().requests[before..]
                .iter()
                .filter(|r| *r == "POST /root")
                .count()
        }) == 2,
        "no refused move reached the host",
    )?;
    b.remove("w/again").await?;
    a.remove("w/again2").await?;
    let _ = signed;
    // IN-PLUGIN CODE ASKS THE PERSON NOTHING (an app's plugin manages its own space; the person pressed in that app).
    check(
        played::ASKED.with(|asked| asked.borrow().is_empty()),
        "no question was drawn for a delete made by the plugin's own code",
    )?;
    // ---- WHAT IS LIVE IS WHAT THE LIST NAMES, exactly: every file's parts, the block of an unsealed file's own id,
    // and the list's own block. A file removed or replaced released its parts in the update that did it.
    c.refresh().await?;
    let top = c.store.root().await?.root;
    let named = xfiles_client::named(&c.list().await?, &top).len();
    check(
        live() == named,
        &format!("what is live is what the list names ({} / {named})", live()),
    )?;
    // What refused moves left stored (their list blocks) the host frees at its time, with nobody asking.
    check(stored() > named, "refused moves left stored blocks")?;
    NODE.with(|n| n.borrow_mut().now_ms += wire::live::WINDOW_MS + 1);
    c.refresh().await?;
    check(
        stored() == named,
        "no block is left at the host that the list does not name",
    )?;
    // ---- a file kept unsealed, of more than a request carries, is refused from here, and nothing of it stays
    check(
        c.write("w/large-open", &bytes_of(2 * CHUNK, 1), false, NOW)
            .await
            .is_err()
            && stored() == named,
        "an unsealed file over one block is not written from a plugin",
    )?;
    // ---- (c) A FILE REMOVED IS GONE AT ONCE, in the one update: its part and the list before it. No second
    // request that a device could fail to make.
    c.write("w/gone", &bytes_of(700, 20), false, NOW).await?;
    let part = c
        .list()
        .await?
        .iter()
        .find(|f| f.path == "w/gone")
        .unwrap()
        .parts[0]
        .clone();
    check(
        stored() == named + 1 && live() == named + 1,
        "one file more: one block more",
    )?;
    let before = NODE.with(|n| n.borrow().requests.len());
    c.remove("w/gone").await?;
    check(
        NODE.with(|n| n.borrow().requests[before..].to_vec()) == ["POST /block", "POST /root"],
        "a removal is the new list and one signed update",
    )?;
    check(
        stored() == named && live() == named && c.store.get(&part).await.is_err(),
        "the removed file's block is gone with the update",
    )?;
    // ---- (b) A WRITE THAT NEVER FINISHED: the device stores a part and goes away. Nobody comes back for it; the
    // host frees it at its time. Stored again before then, its time is counted anew.
    let hour = 60 * 60 * 1000u64;
    let lost = c.store.put(&bytes_of(300, 21)).await?;
    NODE.with(|n| n.borrow_mut().now_ms += 23 * hour);
    check(c.store.get(&lost).await.is_ok(), "there at 23 hours")?;
    c.store.put(&bytes_of(300, 21)).await?;
    NODE.with(|n| n.borrow_mut().now_ms += 23 * hour);
    check(
        c.store.get(&lost).await.is_ok(),
        "stored again: there 23 hours after that",
    )?;
    NODE.with(|n| n.borrow_mut().now_ms += 2 * hour);
    check(
        c.store.get(&lost).await.is_err() && stored() == named,
        "after its time it is gone, and only what the list names is kept",
    )?;
    // Every file the list names is whole.
    for file in c.list().await? {
        check(
            c.read(&file.path).await?.len() as u64 == file.size,
            "a named file is untouched",
        )?;
    }
    // ---- A WRITE SLOWER THAN THE HOST'S WINDOW: the part is gone before the list names it. The update is refused
    // (`not-stored`), the part is stored again and the update signed again; the file is written.
    // (Played by a host whose clock jumps a day at the list's block.)
    played::JUMP
        .with(|jump| *jump.borrow_mut() = Some(("POST", "/block", 1, wire::live::WINDOW_MS + 1)));
    let before = NODE.with(|n| n.borrow().requests.len());
    c.write("w/slow", &bytes_of(900, 22), false, NOW).await?;
    let asked = NODE.with(|n| n.borrow().requests[before..].to_vec());
    check(
        asked
            == [
                "POST /block",
                "POST /block",
                "POST /root",
                "POST /block",
                "POST /block",
                "POST /root",
            ],
        &format!("stored, refused, stored again, taken: {asked:?}"),
    )?;
    check(c.read("w/slow").await? == bytes_of(900, 22), "and it reads")?;
    c.remove("w/slow").await?;

    // ---- A COPY IS A PIN. A block ANOTHER ACCOUNT keeps at this host that this one may read is named in the list
    // with no bytes sent: the update pins it for this account. One it may not read, and one the host does not
    // keep, fail alike (`not-stored`): the caller then fetches and stores, as for any block the host lacks.
    let theirs = bytes_of(4_000, 30);
    let private = bytes_of(4_000, 31);
    let id = |bytes: &[u8]| wire::cid_bytes(0x55, &wire::sha256(bytes));
    NODE.with(|n| {
        let mut n = n.borrow_mut();
        n.readable
            .insert(wire::cid_text(&id(&theirs)), theirs.clone());
        n.private
            .insert(wire::cid_text(&id(&private)), private.clone());
    });
    let copy = |path: &str, bytes: &[u8]| HostFile {
        path: path.to_string(),
        size: bytes.len() as u64,
        cid: files::file_id(bytes),
        sealed_key: Vec::new(),
        parts: vec![id(bytes)],
        time_ms: NOW,
    };
    let (before, sent) = (
        NODE.with(|n| n.borrow().requests.len()),
        NODE.with(|n| n.borrow().sent),
    );
    c.name(copy("w/copied", &theirs)).await?;
    check(
        NODE.with(|n| n.borrow().requests[before..].to_vec()) == ["POST /block", "POST /root"]
            && NODE.with(|n| n.borrow().sent) - sent < 4_000,
        "a copy is the new list and one update: the file's bytes are not sent",
    )?;
    check(
        c.read("w/copied").await? == theirs && live() == named + 1,
        "it is this account's now, and reads",
    )?;
    let no = c.name(copy("w/not-mine", &private)).await;
    let none = c.name(copy("w/nowhere", &bytes_of(4_000, 32))).await;
    check(
        no.as_ref().err().map(xfiles_client::store::word) == Some("not-stored")
            && none.as_ref().err().map(xfiles_client::store::word) == Some("not-stored"),
        "what the account may not read is answered as what the host does not keep",
    )?;
    c.remove("w/copied").await?;
    check(
        live() == named,
        "the copy released is this account's no more",
    )?;
    Ok(format!(
        "{} files as the vectors name them, read whole and in part; two devices wrote at once",
        CASES.len()
    ))
}

mod t {
    psibase_client_plugin::interface! {
        pub trait Api = "ipfs.walk" {
            fn walk() -> String;
        }
    }
}
struct Plugin;
impl t::ApiHandler for Plugin {
    async fn walk(&self) -> Result<String> {
        walk().await
    }
}
psibase_client_plugin::export! {
    interfaces: [t::api::Tag],
    tables: [xfiles_client::RootSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move { t::api_dispatch(&Plugin, &m.method, &m.body).await },
}
use __dispatcher as plugin;

#[test]
fn the_files_are_the_ones_the_ts_store_writes_and_two_devices_write_at_once() {
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "ipfs");
    broker::login(plugin, "alice", "ipfs", CHAIN_HEX);
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request: 7,
            from: "ipfs".to_string(),
            origin: Some("ipfs".to_string()),
            method: "walk".to_string(),
            body: psio::to_pssz(&()),
            ..Envelope::default()
        },
        plugin,
    );
    let reply = serve(7, |request, body| broker::reply(plugin, request, OK, body));
    assert_ne!(
        reply.method,
        ERROR,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    println!("{}", psio::from_pssz::<String>(&reply.body).unwrap());
}
