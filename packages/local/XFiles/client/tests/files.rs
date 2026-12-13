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
            for (index, piece) in bytes
                .chunks(if part > 0 { part - 16 } else { CHUNK })
                .enumerate()
            {
                let block = match &key {
                    Some(key) => files::seal_part(&key.key, index, piece)?,
                    None => piece.to_vec(),
                };
                let cid = wire::cid_bytes(0x55, &wire::sha256(&block));
                NODE.with(|n| n.borrow_mut().blocks.insert(wire::cid_text(&cid), block));
                parts.push(cid);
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
    // ---- nothing is kept that the list does not name
    let named: usize = c.list().await?.iter().map(|f| f.parts.len()).sum::<usize>() + 1;
    check(
        NODE.with(|n| n.borrow().blocks.len()) == named,
        "no block is left at the host that the list does not name",
    )?;
    // ---- a file kept unsealed, of more than a request carries, is refused from here, and nothing of it stays
    check(
        c.write("w/large-open", &bytes_of(2 * CHUNK, 1), false, NOW)
            .await
            .is_err()
            && NODE.with(|n| n.borrow().blocks.len()) == named,
        "an unsealed file over one block is not written from a plugin",
    )?;
    // ---- THE SWEEP: a device goes away between a root move and its drop; another device of the account
    // finds what no list names and drops it, but nothing stored within 24 hours (by the host's clock).
    let hour = 60 * 60 * 1000u64;
    NODE.with(|n| n.borrow_mut().now_ms = NOW);
    c.write("w/gone", &bytes_of(700, 20), false, NOW).await?;
    played::CUT.with(|cut| *cut.borrow_mut() = Some(("POST", "/drop", 0)));
    let _ = c.remove("w/gone").await;
    drop(c);
    played::CUT.with(|cut| *cut.borrow_mut() = None);
    let mut d = Files::new(Store::open(DOMAIN, Wire).await?);
    let before = d.list().await?;
    let named: usize = before.iter().map(|f| f.parts.len()).sum::<usize>() + 1;
    let left = NODE.with(|n| n.borrow().blocks.len()) - named;
    check(
        left >= 2,
        &format!("the removed file's block and the list before it are left at the host ({left})"),
    )?;
    check(
        d.sweep().await? == 0,
        "nothing stored within 24 hours is swept",
    )?;
    NODE.with(|n| n.borrow_mut().now_ms = NOW + 23 * hour);
    check(
        d.sweep().await? == 0 && NODE.with(|n| n.borrow().blocks.len()) == named + left,
        "nor at 23 hours",
    )?;
    // A PART STORED AND NOT YET NAMED (a writer between its store and its root move) is never taken inside 24 hours.
    NODE.with(|n| n.borrow_mut().now_ms = NOW + 25 * hour);
    let part = d.store.put(&bytes_of(300, 21)).await?;
    check(
        d.sweep().await? as usize == left,
        "after 24 hours the leftovers go, by the account's own signed drop",
    )?;
    check(
        NODE.with(|n| n.borrow().blocks.len()) == named + 1
            && d.store.get(&part).await? == bytes_of(300, 21),
        "the part stored a moment ago stays: its writer has not named it yet",
    )?;
    check(d.sweep().await? == 0, "a second sweep finds nothing")?;
    // Every file the list names is whole. (The files written before the host kept times have none, and are named anyway.)
    for file in &before {
        check(
            d.read(&file.path).await?.len() as u64 == file.size,
            "a named file is untouched by the sweep",
        )?;
    }
    NODE.with(|n| n.borrow_mut().now_ms = NOW + 50 * hour);
    check(
        d.sweep().await? == 1,
        "a part never named within 24 hours was given up: it goes",
    )?;
    check(
        NODE.with(|n| n.borrow().blocks.len()) == named,
        "and only what the list names is kept",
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
