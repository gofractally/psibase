//! On a simulated chain: the store's handles are the content ids the IPFS
//! tools compute (`../../vectors/vectors.json`), a chunk is refused unless
//! its bytes have its hash, everything is counted and released when
//! nothing holds it, in bounded steps, and an account changes only its
//! own files. The query service's answers are read over HTTP, as a page
//! or a client plugin reads them.

#![allow(non_snake_case)]

use crate::core::{self, Cid, CHUNK};
use crate::tables::*;
use crate::{ChunkIn, Wrapper};
use psibase::*;

const IPFS: AccountNumber = Wrapper::SERVICE;

/// (size, content id): vectors/vectors.json (kubo 0.43.2, ipfs-unixfs-importer 17.1.1).
const VECTORS: &[(usize, &str)] = &[
    (0, "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku"),
    (1, "bafkreidogqfzz75tpkmjzjke425xqcrmpcib2p5tg44hnbirumdbpl5adu"),
    (1048576, "bafkreigkmbztslxhdw6ruljvnq6kuiz7r6bivyl7r6f2qvyo4nerxyjivm"),
    (1048577, "bafybeicazqphgjf4g4qf4skxzdrp4q4ggibd5eun436hnrf7iftnvy4pde"),
    (5242881, "bafybeidxyp5rabiw4wmk6oz7tdprglbfkvpwbw3toyccyns5n2ohbihyf4"),
    (183500800, "bafybeiclplpapfzw555wz7dk6n2iy2irhdn3ojcc4sh4sewo3ze6ts4kli"),
];

fn people(chain: &Chain) -> (AccountNumber, AccountNumber) {
    let (alice, bob) = (account!("alice"), account!("bob"));
    chain.new_account(alice).unwrap();
    chain.new_account(bob).unwrap();
    (alice, bob)
}

/// Stores a file's chunks and nodes as an uploader does; its handle.
fn store(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> Cid {
    store_in(chain, who, bytes, core::OBJECTIVE)
}

fn store_in(chain: &Chain, who: AccountNumber, bytes: &[u8], tier: u8) -> Cid {
    let parts: Vec<&[u8]> = if bytes.is_empty() { vec![bytes] } else { bytes.chunks(CHUNK).collect() };
    let list: Vec<([u8; 32], u32)> = parts.iter().map(|p| (core::sha256(p), p.len() as u32)).collect();
    for group in parts.chunks(core::MAX_CHUNKS_PER_ACTION) {
        let chunks = group.iter().map(|p| ChunkIn { hash: core::sha256(p), data: p.to_vec() }).collect();
        Wrapper::push_from(chain, who).putChunks(chunks, tier).get().unwrap();
    }
    let (root, nodes) = core::build_tree(&list);
    for node in nodes {
        Wrapper::push_from(chain, who).mkNode(node.digest, node.depth, node.children).get().unwrap();
    }
    root
}

/// A chunk's bytes as they are in a database, read from outside any service.
fn bytes_in(chain: &Chain, db: DbId, hash: &[u8; 32]) -> Option<Vec<u8>> {
    let mut key = psio::to_key(&(IPFS, CHUNK_DATA));
    key.extend_from_slice(hash);
    chain.kv_get_bytes(db, &key)
}

fn put(chain: &Chain, who: AccountNumber, path: &str, bytes: &[u8], content_type: &str) -> Cid {
    let cid = store(chain, who, bytes);
    Wrapper::push_from(chain, who).link(path.into(), cid.to_string(), content_type.into(), "".into()).get().unwrap();
    cid
}

fn chunk(chain: &Chain, bytes: &[u8]) -> Option<Chunk> {
    chain.open::<_, ChunkTable>().get_index_pk().get(&core::sha256(bytes))
}

fn root_of(chain: &Chain, who: AccountNumber) -> Folder {
    let root = chain.open::<_, RootTable>().get_index_pk().get(&who).unwrap();
    chain.open::<_, FolderTable>().get_index_pk().get(&root.folder).unwrap()
}

fn root_hash(chain: &Chain, who: AccountNumber) -> [u8; 32] {
    let root = root_of(chain, who);
    core::folder_hash(root.count, &root.sum)
}

fn entry_at(chain: &Chain, who: AccountNumber, path: &str) -> Option<Entry> {
    let mut folder = chain.open::<_, RootTable>().get_index_pk().get(&who)?.folder;
    let mut found = None;
    for name in core::split_path(path).unwrap() {
        let entry = chain.open::<_, EntryTable>().get_index_pk().get(&(folder, name.to_string()))?;
        folder = entry.child;
        found = Some(entry);
    }
    found
}

fn rows<R: TableRecord, T: Table<R>>(chain: &Chain) -> usize {
    chain.open::<R, T>().get_index_pk().iter().count()
}

fn refused(result: ChainEmptyResult) -> String {
    result.trace.error_text().expect("the action was refused")
}

fn body(reply: &HttpReply) -> String {
    String::from_utf8_lossy(&reply.body).to_string()
}

fn header(reply: &HttpReply, name: &str) -> String {
    reply.headers.iter().find(|h| h.matches(name)).map(|h| h.value.to_string_lossy().to_string()).unwrap_or_default()
}

#[psibase::test_case(packages("Ipfs"))]
fn a_files_handle_is_the_content_id_the_ipfs_tools_compute(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    for (size, cid) in VECTORS {
        let handle = put(&chain, alice, &format!("/f{size}"), &core::pattern(*size), "application/octet-stream");
        assert_eq!(handle.to_string(), *cid, "{size} bytes");
        let entry = entry_at(&chain, alice, &format!("/f{size}")).unwrap();
        assert_eq!((Cid::from_bytes(&entry.handle).unwrap().to_string().as_str(), entry.size), (*cid, *size as u64));
    }
    // 175 chunks: a root over a node of 174 and a node of 1.
    let root = Cid::parse(VECTORS[5].1).unwrap();
    let node = chain.open::<_, NodeTable>().get_index_pk().get(&root.digest).unwrap();
    assert_eq!((node.depth, node.children.len(), node.size), (2, 2, 183500800));
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn only_what_hashes_to_its_name_is_stored_and_only_the_shape_the_tools_make(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let good = b"the bytes".to_vec();
    let wrong = ChunkIn { hash: core::sha256(b"other bytes"), data: good.clone() };
    assert!(refused(a.putChunks(vec![wrong], 0)).contains("do not have the hash"));
    assert!(chunk(&chain, &good).is_none() && chunk(&chain, b"other bytes").is_none());
    let big = vec![7u8; CHUNK + 1];
    assert!(refused(a.putChunks(vec![ChunkIn { hash: core::sha256(&big), data: big }], 0)).contains("at most 1048576"));
    let nine: Vec<ChunkIn> = (0..3u8).map(|i| ChunkIn { hash: core::sha256(&[i]), data: vec![i] }).collect();
    assert!(refused(a.putChunks(nine, 0)).contains("1 or 2"));

    // A node: its hash is checked, its children must be stored, and a
    // short chunk may only be the last.
    let full = core::pattern(CHUNK);
    let short = b"tail".to_vec();
    a.putChunks(vec![ChunkIn { hash: core::sha256(&full), data: full.clone() }, ChunkIn { hash: core::sha256(&short), data: short.clone() }], 0).get()?;
    let (root, nodes) = core::build_tree(&[(core::sha256(&full), CHUNK as u32), (core::sha256(&short), 4)]);
    assert!(refused(a.mkNode([9; 32], 1, nodes[0].children.clone())).contains("does not have the hash"));
    assert!(refused(a.mkNode(nodes[0].digest, 1, vec![core::sha256(&full), [1; 32]])).contains("not stored"));
    let (_, backwards) = core::build_tree(&[(core::sha256(&short), 4), (core::sha256(&full), CHUNK as u32)]);
    assert!(refused(a.mkNode(backwards[0].digest, 1, backwards[0].children.clone())).contains("every child but the last is full"));
    // A file whose parts are not stored cannot be put in a folder; nor can a part of a file.
    assert!(refused(a.link("/x".into(), root.to_string(), "".into(), "".into())).contains("not stored"));
    a.mkNode(nodes[0].digest, 1, nodes[0].children.clone()).get()?;
    a.link("/x".into(), root.to_string(), "".into(), "".into()).get()?;
    assert_eq!(entry_at(&chain, alice, "/x").unwrap().size, CHUNK as u64 + 4);
    assert!(refused(a.link("/y".into(), "not-an-id".into(), "".into(), "".into())).contains("not a content id"));
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_chunk_and_a_folder_are_shared_and_released_when_nothing_holds_them(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let words = b"shared words".to_vec();

    // One chunk under two of alice's names and one of bob's: stored once, held three times.
    let cid = put(&chain, alice, "/one.txt", &words, "text/plain");
    a.link("/two.txt".into(), cid.to_string(), "text/plain".into(), "".into()).get()?;
    assert_eq!(chunk(&chain, &words).unwrap().refs, 2);
    put(&chain, bob, "/mine.txt", &words, "text/plain");
    assert_eq!(chunk(&chain, &words).unwrap().refs, 3);
    assert_eq!(rows::<Chunk, ChunkTable>(&chain), 1);
    assert_eq!(rows::<Hold, HoldTable>(&chain), 0, "a hold passes to the entry");
    a.unpin("/one.txt".into()).get()?;
    a.unpin("/two.txt".into()).get()?;
    assert_eq!(chunk(&chain, &words).unwrap().refs, 1, "bob still has it");
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 200);
    b.unpin("/mine.txt".into()).get()?;
    assert!(chunk(&chain, &words).is_none());
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 404);

    // A folder's copy is one entry; it is shared until one of the two changes.
    a.mkdir("/d".into()).get()?;
    a.mkdir("/d/deep".into()).get()?;
    let x = put(&chain, alice, "/d/deep/x", b"x", "");
    let entries_before = rows::<Entry, EntryTable>(&chain);
    a.cp("/d".into(), "/e".into()).get()?;
    assert_eq!(rows::<Entry, EntryTable>(&chain), entries_before + 1, "a folder copy is one entry");
    let d = entry_at(&chain, alice, "/d").unwrap().child;
    assert_eq!(entry_at(&chain, alice, "/e").unwrap().child, d);
    assert_eq!(chain.open::<_, FolderTable>().get_index_pk().get(&d).unwrap().refs, 2);
    assert_eq!(chunk(&chain, b"x").unwrap().refs, 1);
    // Changing /e/deep copies /e and /e/deep, and nothing of /d.
    put(&chain, alice, "/e/deep/y", b"y", "");
    assert_ne!(entry_at(&chain, alice, "/e").unwrap().child, d);
    assert_eq!(entry_at(&chain, alice, "/d").unwrap().child, d);
    assert!(entry_at(&chain, alice, "/d/deep/y").is_none() && entry_at(&chain, alice, "/e/deep/y").is_some());
    assert_eq!(chunk(&chain, b"x").unwrap().refs, 2, "x is in both folders now");
    assert_eq!(Cid::from_bytes(&entry_at(&chain, alice, "/e/deep/x").unwrap().handle), Some(x));
    a.unpin("/d".into()).get()?;
    assert_eq!(chunk(&chain, b"x").unwrap().refs, 1);
    a.unpin("/e".into()).get()?;
    assert!(chunk(&chain, b"x").is_none() && chunk(&chain, b"y").is_none());
    assert_eq!(rows::<Entry, EntryTable>(&chain), 0);
    assert_eq!(rows::<Folder, FolderTable>(&chain), 2, "the two accounts' top folders");
    assert_eq!(rows::<Work, WorkTable>(&chain), 0);

    // An upload that is given up: what it held is released.
    let orphan = store(&chain, alice, &core::pattern(CHUNK + 5));
    assert_eq!(rows::<Hold, HoldTable>(&chain), 1, "the node is held; its chunks are the node's");
    a.unhold(vec![orphan.to_string()]).get()?;
    assert_eq!((rows::<Chunk, ChunkTable>(&chain), rows::<Node, NodeTable>(&chain), rows::<Hold, HoldTable>(&chain)), (0, 0, 0));
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn move_and_copy_rewrite_one_entry_and_a_folders_hash_commits_to_what_is_in_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);

    a.mkdir("/site".into()).get()?;
    a.mkdir("/site/css".into()).get()?;
    let empty_site = root_hash(&chain, alice);
    let page = put(&chain, alice, "/site/index.html", b"<p>hi</p>", "text/html");
    put(&chain, alice, "/site/css/a.css", b"p{}", "text/css");
    let built = root_hash(&chain, alice);
    assert_ne!(built, empty_site, "a file two folders down changes the top folder's hash");

    // The same files made in another order, by another account: the same hash.
    b.mkdir("/site".into()).get()?;
    put(&chain, bob, "/site/index.html", b"<p>hi</p>", "text/html");
    b.mkdir("/site/css".into()).get()?;
    put(&chain, bob, "/site/css/a.css", b"p{}", "text/css");
    assert_eq!(root_hash(&chain, bob), built);

    // A rename is a move within one folder; the type and handle go with it.
    a.mv("/site".into(), "index.html".into(), "/site".into(), "home.html".into()).get()?;
    assert!(entry_at(&chain, alice, "/site/index.html").is_none());
    let moved = entry_at(&chain, alice, "/site/home.html").unwrap();
    assert_eq!((Cid::from_bytes(&moved.handle), moved.content_type.as_str()), (Some(page), "text/html"));
    assert_ne!(root_hash(&chain, alice), built);
    a.mv("/site".into(), "home.html".into(), "/site".into(), "index.html".into()).get()?;
    assert_eq!(root_hash(&chain, alice), built, "moved back: the hash it had");

    // A folder moves whole: one entry out, one in.
    let entries = rows::<Entry, EntryTable>(&chain);
    let css = entry_at(&chain, alice, "/site/css").unwrap().child;
    a.mv("/site".into(), "css".into(), "/".into(), "styles".into()).get()?;
    assert_eq!(rows::<Entry, EntryTable>(&chain), entries);
    assert_eq!(entry_at(&chain, alice, "/styles").unwrap().child, css);
    assert!(entry_at(&chain, alice, "/styles/a.css").is_some() && entry_at(&chain, alice, "/site/css").is_none());

    // What is refused.
    assert!(refused(a.mv("/".into(), "site".into(), "/site".into(), "inner".into())).contains("into itself"));
    assert!(refused(a.mv("/".into(), "styles".into(), "/".into(), "site".into())).contains("taken"));
    assert!(refused(a.mv("/".into(), "nothing".into(), "/".into(), "x".into())).contains("nothing is at that path"));
    assert!(refused(a.cp("/styles".into(), "/nowhere/x".into())).contains("no folder nowhere"));
    assert!(refused(a.mkdir("/site".into())).contains("taken"));
    assert!(refused(a.mkdir("/a/../b".into())).contains(". or .."));

    // A file's copy is another name for the same handle; a folder may be copied into itself.
    a.cp("/site/index.html".into(), "/copy.html".into()).get()?;
    assert_eq!(chunk(&chain, b"<p>hi</p>").unwrap().refs, 3, "two of alice's names and bob's");
    a.cp("/site".into(), "/site/old".into()).get()?;
    assert!(entry_at(&chain, alice, "/site/old/index.html").is_some());
    assert!(entry_at(&chain, alice, "/site/old/old").is_none(), "the copy is the folder as it was");

    // Linking over a file replaces it; an empty folder exists.
    put(&chain, alice, "/copy.html", b"<p>new</p>", "text/html");
    assert_eq!(chunk(&chain, b"<p>hi</p>").unwrap().refs, 3, "site, site/old and bob");
    a.mkdir("/empty".into()).get()?;
    let empty = entry_at(&chain, alice, "/empty").unwrap();
    assert_eq!(chain.open::<_, FolderTable>().get_index_pk().get(&empty.child).unwrap().count, 0);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_large_folder_is_released_in_bounded_steps_and_anyone_may_take_them(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/many".into()).get()?;
    let count = 260u32;
    for i in 0..count {
        put(&chain, alice, &format!("/many/f{i}"), &i.to_le_bytes(), "");
    }
    assert_eq!((rows::<Chunk, ChunkTable>(&chain), rows::<Entry, EntryTable>(&chain)), (count as usize, count as usize + 1));

    // The unpin does a bounded part (400 steps: an entry and its chunk are two) and leaves the rest waiting.
    a.unpin("/many".into()).get()?;
    assert!(entry_at(&chain, alice, "/many").is_none());
    let left = rows::<Chunk, ChunkTable>(&chain);
    assert!(left > 0 && left < count as usize, "{left}");
    assert!(rows::<Work, WorkTable>(&chain) >= 1);
    let before = left + rows::<Entry, EntryTable>(&chain);

    // Anyone takes more steps; each call lets go of at most what it was given.
    let b = Wrapper::push_from(&chain, bob);
    assert!(b.collect(10).get()?, "more waits");
    let after = rows::<Chunk, ChunkTable>(&chain) + rows::<Entry, EntryTable>(&chain);
    assert!(before - after <= 10 && after < before, "{before} -> {after}");
    assert!(!b.collect(2000).get()?, "nothing waits");
    assert_eq!((rows::<Chunk, ChunkTable>(&chain), rows::<Entry, EntryTable>(&chain), rows::<Work, WorkTable>(&chain)), (0, 0, 0));
    assert_eq!(rows::<Folder, FolderTable>(&chain), 1, "alice's top folder");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_replicated_file_is_named_counted_and_released_like_any_other_and_only_queries_read_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let wasm = core::pattern(CHUNK + 300);
    let (first, tail) = (core::sha256(&wasm[..CHUNK]), core::sha256(&wasm[CHUNK..]));

    // Stored replicated: the same handle, the same rows of hashes, sizes and counts.
    let cid = store_in(&chain, bob, &wasm, core::REPLICATED);
    assert_eq!(cid, core::handle_of(&wasm), "the handle does not depend on where the bytes are");
    b.mkdir("/site".into()).get()?;
    b.link("/site/client-plugin.wasm".into(), cid.to_string(), "application/wasm".into(), "".into()).get()?;
    let row = chain.open::<_, ChunkTable>().get_index_pk().get(&first).unwrap();
    assert_eq!((row.tier, row.size, row.refs), (core::REPLICATED, CHUNK as u32, 1));
    assert_eq!(entry_at(&chain, bob, "/site/client-plugin.wasm").unwrap().size, wasm.len() as u64);
    // Its bytes are in the write-only database and nowhere a transaction can read.
    assert!(bytes_in(&chain, DbId::Service, &first).is_none() && bytes_in(&chain, DbId::Service, &tail).is_none());
    assert_eq!(bytes_in(&chain, DbId::WriteOnly, &tail).as_deref(), Some(&wasm[CHUNK..]));
    // A wrong hash is refused here too, before anything is written.
    assert!(refused(b.putChunks(vec![ChunkIn { hash: [3; 32], data: b"x".to_vec() }], core::REPLICATED)).contains("do not have the hash"));
    assert!(refused(b.putChunks(vec![ChunkIn { hash: core::sha256(b"x"), data: b"x".to_vec() }], 2)).contains("a tier is"));

    // The query service serves it: listed, and read chunk by chunk.
    chain.finish_block();
    let listing: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, "/@bob/site")?.body)?;
    assert_eq!(listing["entries"][0]["handle"], cid.to_string());
    let list: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{cid}?chunks=0"))?.body)?;
    let mut assembled = Vec::new();
    for c in list["chunks"].as_array().unwrap() {
        let reply = chain.post(IPFS, "/graphql", HttpBody { contentType: r_ipfs::CHUNK_REQUEST.into(), body: c["handle"].as_str().unwrap().as_bytes().to_vec().into() })?;
        assert_eq!(reply.status, 200, "{}", body(&reply));
        assembled.extend_from_slice(&reply.body);
    }
    assert!(assembled == wasm);
    let tiers: serde_json::Value = chain.graphql(IPFS, &format!(r#"query {{ tiers(handles: ["{}", "{cid}", "{}"]) }}"#, Cid::raw(first), Cid::of_chunk(b"never")))?;
    assert_eq!(tiers["data"]["tiers"], serde_json::json!([1, 0, -1]));

    // Shared like any other: alice names the same file; bob unpins; it is whole.
    a.link("/plugin.wasm".into(), cid.to_string(), "application/wasm".into(), "".into()).get()?;
    b.unpin("/site/client-plugin.wasm".into()).get()?;
    assert_eq!(every_named_file_is_whole(&chain, "one of two names unpinned"), 1);
    assert!(bytes_in(&chain, DbId::WriteOnly, &first).is_some());

    // Put as objective, a replicated chunk becomes objective (the reverse changes nothing).
    a.putChunks(vec![ChunkIn { hash: tail, data: wasm[CHUNK..].to_vec() }], core::OBJECTIVE).get()?;
    assert_eq!(chain.open::<_, ChunkTable>().get_index_pk().get(&tail).unwrap().tier, core::OBJECTIVE);
    assert_eq!(bytes_in(&chain, DbId::Service, &tail).as_deref(), Some(&wasm[CHUNK..]));
    assert!(bytes_in(&chain, DbId::WriteOnly, &tail).is_none());
    a.putChunks(vec![ChunkIn { hash: tail, data: wasm[CHUNK..].to_vec() }], core::REPLICATED).get()?;
    assert_eq!(chain.open::<_, ChunkTable>().get_index_pk().get(&tail).unwrap().tier, core::OBJECTIVE);
    a.unhold(vec![Cid::raw(tail).to_string()]).get()?;
    assert_eq!(chain.open::<_, ChunkTable>().get_index_pk().get(&tail).unwrap().refs, 1, "the node's");

    // Released like any other: rows of both databases are gone.
    a.unpin("/plugin.wasm".into()).get()?;
    assert_eq!((rows::<Chunk, ChunkTable>(&chain), rows::<Node, NodeTable>(&chain), rows::<Work, WorkTable>(&chain)), (0, 0, 0));
    assert!(bytes_in(&chain, DbId::WriteOnly, &first).is_none() && bytes_in(&chain, DbId::Service, &tail).is_none());
    chain.finish_block();
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 404);
    Ok(())
}

/// Every file that any entry names is stored whole: its nodes and its
/// chunks, each held by something. How many files were looked at.
fn every_named_file_is_whole(chain: &Chain, when: &str) -> usize {
    fn whole(chain: &Chain, cid: &Cid, when: &str) {
        if cid.is_raw() {
            let chunk = chain.open::<_, ChunkTable>().get_index_pk().get(&cid.digest);
            assert!(chunk.is_some_and(|c| c.refs > 0), "{when}: chunk {cid} of a named file is missing");
        } else {
            let node = chain.open::<_, NodeTable>().get_index_pk().get(&cid.digest).unwrap_or_else(|| panic!("{when}: node {cid} of a named file is missing"));
            assert!(node.refs > 0 && !node.releasing, "{when}: node {cid} of a named file is being released");
            for child in &node.children {
                whole(chain, &if node.depth == 1 { Cid::raw(*child) } else { Cid::node(*child) }, when);
            }
        }
    }
    let files: Vec<Entry> = chain.open::<_, EntryTable>().get_index_pk().iter().filter(|e| e.kind == crate::FILE).collect();
    for entry in &files {
        whole(chain, &Cid::from_bytes(&entry.handle).unwrap(), when);
    }
    files.len()
}

#[psibase::test_case(packages("Ipfs"))]
fn what_a_folder_names_is_stored_whole_whatever_is_released_around_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let big_bytes = core::pattern(3 * CHUNK + 7);
    let other_bytes: Vec<u8> = big_bytes.iter().map(|b| b ^ 0x5a).collect();

    // A folder too large to be released by the unpin itself; a file of
    // four chunks is the last name in it, and bob has the same file.
    a.mkdir("/many".into()).get()?;
    for i in 0..205u32 {
        put(&chain, alice, &format!("/many/f{i:03}"), &i.to_le_bytes(), "");
    }
    let big = put(&chain, alice, "/many/zz-big", &big_bytes, "");
    let other = put(&chain, alice, "/many/zz-other", &other_bytes, "");
    b.link("/shared".into(), big.to_string(), "".into(), "".into()).get()?;
    let node = |cid: &Cid| chain.open::<_, NodeTable>().get_index_pk().get(&cid.digest);
    assert_eq!(node(&big).unwrap().refs, 2);

    // Two folders share a file; one is unpinned: the other's is whole.
    a.unpin("/many".into()).get()?;
    assert!(rows::<Work, WorkTable>(&chain) > 0, "the unpin left work waiting");
    every_named_file_is_whole(&chain, "after the unpin");

    // Released one step at a time, with other actions in between; after
    // every step every named file is whole.
    let mut steps: u32 = 0;
    while node(&other).is_some_and(|n| n.refs > 0) {
        a.collect(1).get()?;
        steps += 1;
        every_named_file_is_whole(&chain, &format!("step {steps}"));
        if steps % 7 == 0 {
            put(&chain, bob, &format!("/note{steps}"), &steps.to_le_bytes(), "");
        }
        assert!(steps < 2000);
    }
    // `other` is named by nothing now and waits, whole: its release has
    // not begun. Linked again before its turn, it is kept.
    assert_eq!((node(&other).unwrap().refs, node(&other).unwrap().releasing), (0, false));
    a.link("/again".into(), other.to_string(), "".into(), "".into()).get()?;
    assert_eq!(node(&other).unwrap().refs, 1);
    while a.collect(1).get()? {
        steps += 1;
        every_named_file_is_whole(&chain, &format!("step {steps}"));
        assert!(steps < 4000);
    }
    assert!(every_named_file_is_whole(&chain, "when nothing waits") >= 2);
    assert_eq!(node(&other).unwrap().children.len(), 4);
    assert_eq!(node(&big).unwrap().refs, 1, "bob's");
    // Both read whole, chunk by chunk.
    for (cid, bytes) in [(&big, &big_bytes), (&other, &other_bytes)] {
        let list: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{cid}?chunks=0"))?.body)?;
        let mut assembled = Vec::new();
        for c in list["chunks"].as_array().unwrap() {
            assembled.extend_from_slice(&chain.post(IPFS, "/graphql", HttpBody { contentType: r_ipfs::CHUNK_REQUEST.into(), body: c["handle"].as_str().unwrap().as_bytes().to_vec().into() })?.body);
        }
        assert!(&assembled == bytes, "{cid}");
    }

    // A node whose release HAS begun can be named by nothing: a link is
    // refused, and so is making it again, until it is gone.
    a.mkdir("/pile".into()).get()?;
    for i in 0..205u32 {
        put(&chain, alice, &format!("/pile/f{i:03}"), &(i + 1000).to_le_bytes(), "");
    }
    a.mv("/".into(), "again".into(), "/pile".into(), "zz-other".into()).get()?;
    a.unpin("/pile".into()).get()?;
    while !node(&other).is_some_and(|n| n.releasing) {
        a.collect(1).get()?;
        every_named_file_is_whole(&chain, "towards the release of the node");
    }
    assert!(refused(a.link("/late".into(), other.to_string(), "".into(), "".into())).contains("being released"));
    let (_, nodes) = core::build_tree(&other_bytes.chunks(CHUNK).map(|c| (core::sha256(c), c.len() as u32)).collect::<Vec<_>>());
    assert!(refused(a.mkNode(nodes[0].digest, 1, nodes[0].children.clone())).contains("being released"));
    assert!(entry_at(&chain, alice, "/late").is_none());
    while a.collect(50).get()? {}
    assert!(node(&other).is_none());
    // Gone: it is stored again from its bytes, and named.
    put(&chain, alice, "/late", &other_bytes, "");
    every_named_file_is_whole(&chain, "stored again");
    // An id nothing names: not found. That is the only "not found" here.
    a.unpin("/late".into()).get()?;
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{other}"))?.status, 404);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn an_account_changes_only_its_own_files_and_is_told_when_they_change(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    chain.finish_block();
    chain.take_events();
    put(&chain, alice, "/note.txt", b"alice's", "text/plain");
    chain.finish_block();
    let ui: Vec<_> = chain.take_events().into_iter().filter(|e| e.service == IPFS && e.kind == event_wire::Kind::Ui as u32).collect();
    assert_eq!(ui.len(), 1);
    let (audience, _) = event_wire::unpack(&ui[0].event).unwrap();
    assert_eq!(audience, event_wire::Audience::of(&[alice.value]), "to alice and nobody else");

    // Every path is in the sender's own files: bob's actions do not reach alice's.
    assert!(refused(b.unpin("/note.txt".into())).contains("nothing is at that path"));
    assert!(refused(b.mv("/".into(), "note.txt".into(), "/".into(), "taken.txt".into())).contains("nothing is at that path"));
    b.mkdir("/note.txt".into()).get()?;
    let note = entry_at(&chain, alice, "/note.txt").unwrap();
    assert_eq!((note.kind, note.size), (crate::FILE, 7));
    // Nor can bob let go of what alice holds.
    let held = store(&chain, alice, b"held by alice");
    b.unhold(vec![held.to_string()]).get()?;
    assert_eq!(chunk(&chain, b"held by alice").unwrap().refs, 1);
    a.unhold(vec![held.to_string()]).get()?;
    assert!(chunk(&chain, b"held by alice").is_none());
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn the_query_service_answers_by_id_by_name_and_says_what_is_missing(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/site".into()).get()?;
    let page = put(&chain, alice, "/site/index.html", b"<p>hi</p>", "text/html");
    let big_bytes = core::pattern(CHUNK + 1);
    let big = put(&chain, alice, "/site/big.bin", &big_bytes, "application/octet-stream");
    a.mkdir("/site/img".into()).get()?;
    chain.finish_block();

    // By id: one chunk is answered whole, the id is its cache tag, and it cannot act as this app.
    let reply = chain.get(IPFS, &format!("/ipfs/{page}"))?;
    assert_eq!((reply.status, body(&reply).as_str()), (200, "<p>hi</p>"));
    assert_eq!(header(&reply, "ETag"), format!("\"{page}\""));
    assert!(header(&reply, "Cache-Control").contains("immutable"));
    assert!(header(&reply, "Content-Security-Policy").starts_with("sandbox"));
    assert_eq!(reply.contentType, "application/octet-stream");
    // By name: with its type.
    let reply = chain.get(IPFS, "/@alice/site/index.html")?;
    assert_eq!((reply.status, reply.contentType.as_str(), body(&reply).as_str()), (200, "text/html", "<p>hi</p>"));
    assert_eq!(header(&reply, "ETag"), format!("\"{page}\""));

    // More than one chunk: 501 naming the node feature, and where the chunks are.
    for target in [format!("/ipfs/{big}"), "/@alice/site/big.bin".to_string()] {
        let reply = chain.get(IPFS, &target)?;
        let said: serde_json::Value = serde_json::from_slice(&reply.body)?;
        assert_eq!(reply.status, 501, "{target}");
        assert!(said["missing"].as_str().unwrap().contains("rows in order"));
        assert_eq!(said["chunks"], format!("/ipfs/{big}?chunks=0"));
    }
    let list: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{big}?chunks=0"))?.body)?;
    assert_eq!((list["size"].as_u64(), list["pages"].as_u64(), list["chunks"].as_array().unwrap().len()), (Some(CHUNK as u64 + 1), Some(1), 2));
    // The chunks, fetched one by one as a client does, are the file.
    let mut assembled = Vec::new();
    for c in list["chunks"].as_array().unwrap() {
        let reply = chain.post(IPFS, "/graphql", HttpBody { contentType: r_ipfs::CHUNK_REQUEST.into(), body: c["handle"].as_str().unwrap().as_bytes().to_vec().into() })?;
        assert_eq!(reply.status, 200);
        assert_eq!(core::hex(&core::sha256(&reply.body)), c["hash"].as_str().unwrap());
        assembled.extend_from_slice(&reply.body);
    }
    assert_eq!(assembled, big_bytes);

    // Not found is an ordinary, typed answer.
    for target in ["/@alice/site/nothing.html", "/@alice/nowhere/x", "/@carol/", &format!("/ipfs/{}", Cid::of_chunk(b"never stored"))] {
        let reply = chain.get(IPFS, target)?;
        assert_eq!((reply.status, body(&reply).as_str()), (404, r#"{"error":"not-found"}"#), "{target}");
    }
    assert_eq!(chain.get(IPFS, "/ipfs/nonsense")?.status, 400);

    // A folder's listing, a page at a time.
    let listing: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, "/@alice/site?first=2")?.body)?;
    let names: Vec<&str> = listing["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!((names, listing["hasNextPage"].as_bool(), listing["endCursor"].as_str()), (vec!["big.bin", "img"], Some(true), Some("img")));
    let rest: serde_json::Value = chain.graphql(IPFS, r#"query { folder(account: "alice", path: "/site", first: 2, after: "img") { hash hasNextPage entries { name kind size contentType handle } } }"#)?;
    let entry = &rest["data"]["folder"]["entries"][0];
    assert_eq!((entry["name"].as_str(), entry["kind"].as_str(), entry["size"].as_u64(), entry["contentType"].as_str()), (Some("index.html"), Some("file"), Some(9), Some("text/html")));
    assert_eq!(entry["handle"], page.to_string());
    assert_eq!(rest["data"]["folder"]["hasNextPage"], false);
    let site = entry_at(&chain, alice, "/site").unwrap().child;
    let folder = chain.open::<_, FolderTable>().get_index_pk().get(&site).unwrap();
    assert_eq!(rest["data"]["folder"]["hash"], core::hex(&core::folder_hash(folder.count, &folder.sum)));
    let none: serde_json::Value = chain.graphql(IPFS, r#"query { folder(account: "alice", path: "/nothing") { hash } }"#)?;
    assert!(none["data"]["folder"].is_null());

    // Which of these do you have.
    let never = Cid::of_chunk(b"never stored");
    let have: serde_json::Value = chain.graphql(IPFS, &format!(r#"query {{ have(handles: ["{page}", "{never}", "{big}", "junk"]) }}"#))?;
    assert_eq!(have["data"]["have"], serde_json::json!([true, false, true, false]));

    // The call the site server will make: (account, folder, path).
    let found = r_ipfs::Wrapper::push(&chain).resolve(alice, "site".into(), "/index.html".into()).get()?.unwrap();
    assert_eq!((found.kind.as_str(), found.handle.clone(), found.size, found.content_type.as_str(), found.single_chunk), ("file", page.to_string(), 9, "text/html", true));
    assert!(r_ipfs::Wrapper::push(&chain).resolve(alice, "site".into(), "/missing".into()).get()?.is_none());
    assert_eq!(r_ipfs::Wrapper::push(&chain).resolve(alice, "site".into(), "img".into()).get()?.unwrap().kind, "folder");
    // Every answer says which version of the folder it is of: the site folder's hash.
    let site_hash = core::hex(&core::folder_hash(folder.count, &folder.sum));
    assert_eq!(found.version, site_hash);
    let whole_site = r_ipfs::Wrapper::push(&chain).resolve(alice, "site".into(), "".into()).get()?.unwrap();
    assert_eq!((whole_site.kind.as_str(), whole_site.hash.as_str(), whole_site.version.as_str()), ("folder", site_hash.as_str(), site_hash.as_str()));
    assert_eq!(listing["hash"], site_hash);
    assert_eq!(listing["entries"][1]["hash"].as_str().map(str::len), Some(64), "a child folder's hash is in the listing");
    put(&chain, alice, "/site/img/dot.gif", b"GIF", "image/gif");
    let after = r_ipfs::Wrapper::push(&chain).resolve(alice, "site".into(), "/index.html".into()).get()?.unwrap();
    assert_eq!(after.handle, found.handle);
    assert_ne!(after.version, found.version, "a file changed two folders down: another version of the site");

    // What an unpin would release: the entry, and what only it holds.
    let estimate: serde_json::Value = chain.graphql(IPFS, r#"query { unpinEstimate(account: "alice", path: "/site/big.bin") { bytes complete billed } price(bytes: 1000) { billed cost } }"#)?;
    let bytes = estimate["data"]["unpinEstimate"]["bytes"].as_u64().unwrap();
    assert!(bytes > CHUNK as u64 + 1 && bytes < CHUNK as u64 + 1025, "{bytes}");
    assert_eq!(estimate["data"]["unpinEstimate"]["complete"], true);
    assert_eq!(estimate["data"]["price"]["billed"], false, "this test chain does not bill");
    let none: serde_json::Value = chain.graphql(IPFS, r#"query { unpinEstimate(account: "alice", path: "/site/none") { bytes } }"#)?;
    assert!(none["data"]["unpinEstimate"].is_null());
    Ok(())
}
