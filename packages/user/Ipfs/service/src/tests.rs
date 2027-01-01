//! On a simulated chain: the store's handles and folder ids are the
//! content ids the IPFS tools compute (`../../vectors/`), a chunk is
//! refused unless its bytes have its hash, a folder is stored only when
//! everything it names is, everything is counted exactly and released when
//! nothing holds it, in bounded steps, an account changes only its own
//! files, and a site is switched from one tree to another in one write.
//! The query service's answers are read over HTTP, as a page or a client
//! plugin reads them.

#![allow(non_snake_case)]

use crate::core::{self, Cid, Entry, CHUNK};
use crate::tables::*;
use crate::{ChunkIn, EntryIn, Wrapper, FILE, FOLDER};
use psibase::*;
use std::collections::BTreeMap;

const IPFS: AccountNumber = Wrapper::SERVICE;
const EMPTY_FOLDER: &str = "bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354";

/// (size, content id): vectors/vectors.json (kubo 0.43.2 and ipfs-unixfs-importer
/// 17.1.1, set up for the IPFS profile unixfs-v1-2025: 1,024 links a node).
const VECTORS: &[(usize, &str)] = &[
    (
        0,
        "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku",
    ),
    (
        1,
        "bafkreidogqfzz75tpkmjzjke425xqcrmpcib2p5tg44hnbirumdbpl5adu",
    ),
    (
        1048576,
        "bafkreigkmbztslxhdw6ruljvnq6kuiz7r6bivyl7r6f2qvyo4nerxyjivm",
    ),
    (
        1048577,
        "bafybeicazqphgjf4g4qf4skxzdrp4q4ggibd5eun436hnrf7iftnvy4pde",
    ),
    (
        5242881,
        "bafybeidxyp5rabiw4wmk6oz7tdprglbfkvpwbw3toyccyns5n2ohbihyf4",
    ),
    (
        183500800,
        "bafybeiewzr345nx3a2b35fekul3p2jcrnh3ljbyfcf6j7b7eaw7wnwvlqe",
    ),
];
/// 1,025 chunks: the least file whose tree has two levels.
const TWO_LEVELS: (usize, &str) = (
    1074790400,
    "bafybeiglr6g7k36bgguxa2t4767oyxd5m2wbsm5u7ca5ufymvxsuqo3vmm",
);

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
    let parts: Vec<&[u8]> = if bytes.is_empty() {
        vec![bytes]
    } else {
        bytes.chunks(CHUNK).collect()
    };
    let list: Vec<([u8; 32], u32)> = parts
        .iter()
        .map(|p| (core::sha256(p), p.len() as u32))
        .collect();
    for group in parts.chunks(core::MAX_CHUNKS_PER_ACTION) {
        let chunks = group
            .iter()
            .map(|p| ChunkIn {
                hash: core::sha256(p).into(),
                data: p.to_vec(),
            })
            .collect();
        Wrapper::push_from(chain, who)
            .putChunks(chunks, tier)
            .get()
            .unwrap();
    }
    let (root, nodes) = core::build_tree(&list);
    for node in nodes {
        Wrapper::push_from(chain, who)
            .mkNode(node.digest.into(), node.depth, as_hashes(&node.children))
            .get()
            .unwrap();
    }
    root
}

fn as_hashes(of: &[[u8; 32]]) -> Vec<Checksum256> {
    of.iter().copied().map(Into::into).collect()
}

/// A row of content as it is in a database, read from outside any service.
fn content(chain: &Chain, db: DbId, table: u16, hash: &[u8; 32]) -> Option<Vec<u8>> {
    chain.kv_get_bytes(db, &content_key(table, hash))
}

fn bytes_in(chain: &Chain, db: DbId, hash: &[u8; 32]) -> Option<Vec<u8>> {
    content(chain, db, CHUNK_DATA, hash)
}

/// Stores a file and puts it at a path.
fn put(chain: &Chain, who: AccountNumber, path: &str, bytes: &[u8]) -> Cid {
    let cid = store(chain, who, bytes);
    Wrapper::push_from(chain, who)
        .setPath(path.into(), cid.to_string())
        .get()
        .unwrap();
    cid
}

/// Puts a folder of (name, id): its id.
fn put_folder(chain: &Chain, who: AccountNumber, entries: &[(&str, Cid)]) -> Cid {
    let entries = entries
        .iter()
        .map(|(name, cid)| EntryIn {
            name: name.to_string(),
            id: cid.to_string(),
        })
        .collect();
    Cid::parse(
        &Wrapper::push_from(chain, who)
            .putFolder(entries)
            .get()
            .unwrap(),
    )
    .unwrap()
}

/// Stores a whole tree as a client that publishes does: every file, then
/// each folder once, from the bottom up. The id of its top folder.
fn put_tree(chain: &Chain, who: AccountNumber, files: &[(&str, &[u8])]) -> Cid {
    let mut list = Vec::new();
    for (path, bytes) in files {
        let cid = store(chain, who, bytes);
        let chunks: Vec<([u8; 32], u32)> = if bytes.is_empty() {
            vec![(core::sha256(&[]), 0)]
        } else {
            bytes
                .chunks(CHUNK)
                .map(|c| (core::sha256(c), c.len() as u32))
                .collect()
        };
        list.push((path.to_string(), cid, core::file_link(&chunks).1));
    }
    put_specs(chain, who, &core::build_folders(&list, &[]).unwrap())
}

fn put_specs(chain: &Chain, who: AccountNumber, folders: &[core::FolderSpec]) -> Cid {
    for folder in folders {
        // (By the name of the IPFS form: a compressed file's ends in `.br`.)
        let entries = folder
            .entries
            .iter()
            .map(|e| EntryIn {
                name: e.link_name().into_owned(),
                id: e.cid.to_string(),
            })
            .collect();
        let id = Wrapper::push_from(chain, who)
            .putFolder(entries)
            .get()
            .unwrap();
        assert_eq!(
            id,
            folder.cid.to_string(),
            "the store's id for a folder is the one computed where the tree was built"
        );
    }
    folders.last().unwrap().cid
}

fn chunk(chain: &Chain, bytes: &[u8]) -> Option<Chunk> {
    chain
        .open::<_, ChunkTable>()
        .get_index_pk()
        .get(&core::sha256(bytes).into())
}

fn node(chain: &Chain, cid: &Cid) -> Option<Node> {
    chain
        .open::<_, NodeTable>()
        .get_index_pk()
        .get(&cid.digest.into())
}

fn folder(chain: &Chain, cid: &Cid) -> Option<Folder> {
    chain
        .open::<_, FolderTable>()
        .get_index_pk()
        .get(&cid.digest.into())
}

fn entries_of(chain: &Chain, hash: &[u8; 32]) -> Vec<Entry> {
    core::folder_unpack(
        &content(chain, DbId::Service, FOLDER_DATA, hash).expect("a folder's entries are stored"),
    )
}

fn root_of(chain: &Chain, who: AccountNumber) -> Option<Cid> {
    chain
        .open::<_, RootTable>()
        .get_index_pk()
        .get(&who)
        .map(|root| Cid::node(root.folder.into()))
}

fn entry_at(chain: &Chain, who: AccountNumber, path: &str) -> Option<Entry> {
    let mut at = Entry {
        name: String::new(),
        cid: root_of(chain, who)?,
        tsize: 0,
        kind: FOLDER,
        encoding: core::PLAIN,
    };
    for name in core::split_path(path).unwrap() {
        if at.kind != FOLDER {
            return None;
        }
        at = entries_of(chain, &at.cid.digest)
            .into_iter()
            .find(|e| e.name == name)?;
    }
    Some(at)
}

/// One transaction of these actions. The error it failed with, if it did.
fn in_one_transaction(chain: &Chain, actions: Vec<Action>) -> Option<String> {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    chain
        .push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
        .error_text()
}

/// The folder `account`'s code entry of the kind `psibase::SITE_KIND`
/// names: read from the node's row of the account's code entries (native
/// table 34) from outside any service, through the one check of its form.
fn site_entry(chain: &Chain, account: AccountNumber) -> Option<Cid> {
    let key = psio::to_key(&psibase::code_entries_key(account));
    let row = chain.kv_get_bytes(DbId::Native, &key)?;
    psibase::CodeEntriesRow::canonical(&key, &row)
        .expect("a row of code entries is in its canonical form")
        .entry(psibase::SITE_KIND)
        .map(|hash| Cid::node((*hash).into()))
}

/// The folder the store holds as `account`'s published pages (its row).
fn published(chain: &Chain, account: AccountNumber) -> Option<Cid> {
    chain
        .open::<_, PublishedTable>()
        .get_index_pk()
        .get(&account)
        .map(|row: Published| Cid::node(row.folder.into()))
}

/// The account's own `setcode.setEntry` for its pages, alone in a
/// transaction: the entry names `folder`, or (none) is removed.
fn set_entry(chain: &Chain, who: AccountNumber, folder: Option<&Cid>) {
    psibase::services::setcode::Wrapper::push_from(chain, who)
        .setEntry(
            who,
            psibase::SITE_KIND,
            folder.map_or([0u8; 32].into(), |cid| cid.digest.into()),
        )
        .get()
        .unwrap();
}

/// PUBLISHES THE FOLDER `id` AS `who`'S PAGES, with the very actions a
/// tool sends (`psibase::publish_actions`) in one transaction: the
/// account's own `setcode.setEntry` with the digest of the folder's id,
/// then `followEntry`. No path is changed.
fn publish_folder(chain: &Chain, who: AccountNumber, id: &Cid) {
    let folder = psibase::files_format::Cid::node(id.digest);
    let failed = in_one_transaction(chain, psibase::publish_actions(who, &folder).to_vec());
    assert_eq!(failed, None, "publishing {id} as the pages of {who}");
}

/// Publishes what `/site` of `who`'s files names now (`publish_folder`).
/// Its id.
fn publish_site(chain: &Chain, who: AccountNumber) -> Cid {
    let id = entry_at(chain, who, "/site")
        .expect("the account's files have a folder site")
        .cid;
    publish_folder(chain, who, &id);
    id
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
    reply
        .headers
        .iter()
        .find(|h| h.matches(name))
        .map(|h| h.value.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// A reply that names rows for the node to send as its body, held to what
/// the node holds it to and to the file's bytes: status 200, the one
/// header, no encoding; a record of the file's size, rows of 1,048,576
/// bytes, as many as that takes; and each row, read from outside any
/// service by the database and whole key the record gives, is that part of
/// the file, raw, under the key FORMAT.md spells out. The record.
fn rows_of(chain: &Chain, reply: &HttpReply, bytes: &[u8], what: &str) -> HttpRows {
    rows_as(chain, reply, bytes, what, "")
}

/// As `rows_of`, for a file whose STORED bytes are `bytes` and are said to
/// be `encoding` (`br`: the reply says so, and the rows are the stored
/// bytes as they are: the node sends them in order, which is the stream).
fn rows_as(chain: &Chain, reply: &HttpReply, bytes: &[u8], what: &str, encoding: &str) -> HttpRows {
    assert_eq!(reply.status, 200, "{what}: {}", body(reply));
    assert_eq!(
        reply
            .headers
            .iter()
            .filter(|h| h.matches("X-Psibase-Send-Rows"))
            .count(),
        1,
        "{what}: the header that says the body is a record of rows, once"
    );
    assert_eq!(
        (
            header(reply, SEND_ROWS_HEADER).as_str(),
            header(reply, "Content-Encoding").as_str(),
            header(reply, "Content-Length").as_str()
        ),
        ("1", encoding, ""),
        "{what}"
    );
    let record: HttpRows = psio::from_pssz(&reply.body)
        .unwrap_or_else(|_| panic!("{what}: the body is not the record"));
    assert_eq!(
        (record.size, record.rowSize),
        (bytes.len() as u64, CHUNK as u64),
        "{what}"
    );
    assert!(
        record.size > 0
            && record.rows.len() <= 65_536
            && record.rows.len() == bytes.len().div_ceil(CHUNK),
        "{what}: {} rows for {} bytes",
        record.rows.len(),
        bytes.len()
    );
    let mut sent = 0;
    for (row, part) in record.rows.iter().zip(bytes.chunks(CHUNK)) {
        let db = match row.db {
            0 => DbId::Service,
            1 => DbId::WriteOnly,
            other => panic!("{what}: database {other}"),
        };
        assert_eq!(
            row.key,
            chunk_key_spelled_out(&core::sha256(part)),
            "{what}: row {}",
            sent / CHUNK
        );
        let value = chain.kv_get_bytes(db, &row.key).unwrap_or_else(|| {
            panic!("{what}: row {} is not in database {}", sent / CHUNK, row.db)
        });
        assert!(
            value == part,
            "{what}: row {} is not that part of the file",
            sent / CHUNK
        );
        sent += value.len();
    }
    assert_eq!(
        sent,
        bytes.len(),
        "{what}: every row but the last is 1,048,576 bytes and the last is the rest"
    );
    record
}

/// THE INVARIANT, looked at row by row: every stored folder that something
/// names has its entries, and everything it names is stored and held; so
/// has every node; every chunk that is held has its bytes; every account's
/// top row names a stored folder. And nothing whose release has begun is
/// named by anything. How many folders were looked at.
fn everything_named_is_whole(chain: &Chain, when: &str) -> usize {
    let held = |cid: &Cid, by: &str| {
        if cid.is_raw() {
            let chunk = chain
                .open::<_, ChunkTable>()
                .get_index_pk()
                .get(&cid.digest.into());
            assert!(
                chunk.is_some_and(|c| c.refs > 0),
                "{when}: chunk {cid}, named by {by}, is missing"
            );
        } else if let Some(node) = node(chain, cid) {
            assert!(
                node.refs > 0 && !node.releasing,
                "{when}: node {cid}, named by {by}, is being released"
            );
        } else {
            let folder = folder(chain, cid)
                .unwrap_or_else(|| panic!("{when}: {cid}, named by {by}, is missing"));
            assert!(
                folder.refs > 0 && !folder.releasing,
                "{when}: folder {cid}, named by {by}, is being released"
            );
        }
    };
    let mut looked = 0;
    for row in chain
        .open::<_, FolderTable>()
        .get_index_pk()
        .iter()
        .filter(|f: &Folder| f.refs > 0)
    {
        assert!(
            !row.releasing,
            "{when}: a folder that is named is being released"
        );
        let entries = entries_of(chain, &row.hash);
        assert_eq!(entries.len(), row.entries as usize);
        assert_eq!(
            core::folder_id(&entries).0.digest,
            row.hash,
            "{when}: a folder's entries hash to its id"
        );
        for entry in &entries {
            held(
                &entry.cid,
                &format!("the folder {}", Cid::node(row.hash.into())),
            );
        }
        looked += 1;
    }
    for row in chain
        .open::<_, NodeTable>()
        .get_index_pk()
        .iter()
        .filter(|n: &Node| n.refs > 0)
    {
        let links: Vec<[u8; 32]> = psio::from_pssz(
            &content(chain, DbId::Service, NODE_LINKS, &row.hash)
                .expect("a node's links are stored"),
        )
        .unwrap();
        assert_eq!(links.len(), row.children as usize);
        for child in links {
            held(
                &if row.depth == 1 {
                    Cid::raw(child)
                } else {
                    Cid::node(child)
                },
                &format!("the node {}", Cid::node(row.hash.into())),
            );
        }
    }
    for row in chain
        .open::<_, ChunkTable>()
        .get_index_pk()
        .iter()
        .filter(|c: &Chunk| c.refs > 0)
    {
        let db = if row.tier == core::REPLICATED {
            DbId::WriteOnly
        } else {
            DbId::Service
        };
        assert!(
            bytes_in(chain, db, &row.hash).is_some_and(|bytes| bytes.len() == row.size as usize),
            "{when}: the bytes of a held chunk are missing"
        );
    }
    for root in chain.open::<_, RootTable>().get_index_pk().iter() {
        let root: Root = root;
        held(
            &Cid::node(root.folder.into()),
            &format!("{}'s top row", root.account),
        );
    }
    for row in chain.open::<_, PublishedTable>().get_index_pk().iter() {
        let row: Published = row;
        held(
            &Cid::node(row.folder.into()),
            &format!("{}'s published row", row.account),
        );
    }
    looked
}

/// When nothing waits to be released: every count is exactly the number
/// of things that name the row (folder entries, node links, top rows,
/// uploaders' holds, published rows), and no row is left that nothing
/// names.
fn every_count_is_exact(chain: &Chain, when: &str) {
    assert_eq!(rows::<Work, WorkTable>(chain), 0, "{when}: nothing waits");
    everything_named_is_whole(chain, when);
    let mut named: BTreeMap<Cid, u32> = BTreeMap::new();
    for row in chain.open::<_, FolderTable>().get_index_pk().iter() {
        let row: Folder = row;
        for entry in entries_of(chain, &row.hash) {
            *named.entry(entry.cid).or_default() += 1;
        }
    }
    for row in chain.open::<_, NodeTable>().get_index_pk().iter() {
        let row: Node = row;
        let links: Vec<[u8; 32]> =
            psio::from_pssz(&content(chain, DbId::Service, NODE_LINKS, &row.hash).unwrap())
                .unwrap();
        for child in links {
            *named
                .entry(if row.depth == 1 {
                    Cid::raw(child)
                } else {
                    Cid::node(child)
                })
                .or_default() += 1;
        }
    }
    for root in chain.open::<_, RootTable>().get_index_pk().iter() {
        let root: Root = root;
        *named.entry(Cid::node(root.folder.into())).or_default() += 1;
    }
    for hold in chain.open::<_, HoldTable>().get_index_pk().iter() {
        let hold: Hold = hold;
        *named
            .entry(Cid {
                codec: hold.codec,
                digest: hold.hash.into(),
            })
            .or_default() += 1;
    }
    for row in chain.open::<_, PublishedTable>().get_index_pk().iter() {
        let row: Published = row;
        *named.entry(Cid::node(row.folder.into())).or_default() += 1;
    }
    let mut counted = 0;
    for row in chain.open::<_, ChunkTable>().get_index_pk().iter() {
        let row: Chunk = row;
        assert_eq!(
            Some(&row.refs),
            named.get(&Cid::raw(row.hash.into())),
            "{when}: the count of chunk {}",
            Cid::raw(row.hash.into())
        );
        counted += 1;
    }
    for row in chain.open::<_, NodeTable>().get_index_pk().iter() {
        let row: Node = row;
        assert_eq!(
            Some(&row.refs),
            named.get(&Cid::node(row.hash.into())),
            "{when}: the count of node {}",
            Cid::node(row.hash.into())
        );
        counted += 1;
    }
    for row in chain.open::<_, FolderTable>().get_index_pk().iter() {
        let row: Folder = row;
        assert_eq!(
            Some(&row.refs),
            named.get(&Cid::node(row.hash.into())),
            "{when}: the count of folder {}",
            Cid::node(row.hash.into())
        );
        counted += 1;
    }
    assert_eq!(counted, named.len(), "{when}: everything named is stored");
}

#[psibase::test_case(packages("Ipfs"))]
fn a_files_handle_is_the_content_id_the_ipfs_tools_compute(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    for (size, cid) in VECTORS {
        let handle = put(&chain, alice, &format!("/f{size}"), &core::pattern(*size));
        assert_eq!(handle.to_string(), *cid, "{size} bytes");
        let entry = entry_at(&chain, alice, &format!("/f{size}")).unwrap();
        assert_eq!((entry.cid.to_string().as_str(), entry.kind), (*cid, FILE));
    }
    // 175 chunks: ONE node (of at most 1,024 links). Its links are a row of their own.
    let root = Cid::parse(VECTORS[5].1).unwrap();
    let row = node(&chain, &root).unwrap();
    assert_eq!(
        (row.depth, row.children, row.size, row.full),
        (1, 175, 183500800, false)
    );
    assert_eq!(
        content(&chain, DbId::Service, NODE_LINKS, &root.digest)
            .unwrap()
            .len(),
        175 * 32
    );
    every_count_is_exact(&chain, "six files");

    // The tree a width of 174 would give the same file (a root over a node
    // of 174 chunks and a node of one) is not a shape the store takes: a
    // node of 174 chunks is a file's whole tree, and no node may follow it.
    let a = Wrapper::push_from(&chain, alice);
    let bytes = core::pattern(VECTORS[5].0);
    let list: Vec<([u8; 32], u32)> = bytes
        .chunks(CHUNK)
        .map(|c| (core::sha256(c), c.len() as u32))
        .collect();
    let (first, _) = core::build_tree(&list[..174]);
    a.mkNode(
        first.digest.into(),
        1,
        list[..174].iter().map(|(hash, _)| (*hash).into()).collect(),
    )
    .get()?;
    assert_eq!(
        node(&chain, &first).map(|row| (row.children, row.full)),
        Some((174, false))
    );
    let link = |cid: Cid, size: u64, tsize: u64| core::Link { cid, size, tsize };
    let one = core::file_node(&[link(Cid::raw(list[174].0), CHUNK as u64, CHUNK as u64)]);
    a.mkNode(core::sha256(&one).into(), 1, vec![list[174].0.into()])
        .get()?;
    let of_174 = node(&chain, &first).unwrap();
    let old_root = core::file_node(&[
        link(first, of_174.size, of_174.tsize),
        link(
            Cid::node(core::sha256(&one)),
            CHUNK as u64,
            CHUNK as u64 + one.len() as u64,
        ),
    ]);
    assert!(refused(a.mkNode(
        core::sha256(&old_root).into(),
        2,
        vec![first.digest.into(), core::sha256(&one).into()]
    ))
    .contains("every child but the last is full"));
    a.unhold(vec![
        first.to_string(),
        Cid::node(core::sha256(&one)).to_string(),
    ])
    .get()?;
    every_count_is_exact(&chain, "the nodes of the other width let go of");
    Ok(())
}

/// The files (path, size) and empty folders of a case of vectors/folders.json.
fn case_tree(case: &serde_json::Value) -> (Vec<(String, usize)>, Vec<String>) {
    if let Some(repeat) = case.get("repeat") {
        let mut files: Vec<(String, usize)> = (0..repeat["count"].as_u64().unwrap())
            .map(|i| (format!("f{i:06}"), 1))
            .collect();
        files.push(("z".repeat(repeat["last"].as_u64().unwrap() as usize), 1));
        return (files, Vec::new());
    }
    let files = case["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f[0].as_str().unwrap().to_string(),
                f[1].as_u64().unwrap() as usize,
            )
        })
        .collect();
    (
        files,
        case["folders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap().to_string())
            .collect(),
    )
}

#[psibase::test_case(packages("Ipfs"))]
fn a_folders_id_is_the_content_id_the_ipfs_tools_compute_and_a_large_one_is_released_in_bounded_steps(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../vectors/folders.json"))?;
    let mut ids = Vec::new();
    for case in vectors["folders"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (files, empty) = case_tree(case);
        // Each distinct file is stored once; its link is what the store's rows say.
        let mut links: BTreeMap<usize, (Cid, u64)> = BTreeMap::new();
        for (_, size) in &files {
            links.entry(*size).or_insert_with(|| {
                let bytes = core::pattern(*size);
                let cid = store(&chain, alice, &bytes);
                (cid, node(&chain, &cid).map_or(*size as u64, |n| n.tsize))
            });
        }
        let list: Vec<(String, Cid, u64)> = files
            .iter()
            .map(|(path, size)| (path.clone(), links[size].0, links[size].1))
            .collect();
        if case.get("refused").is_some() {
            // Over the bound (by one byte, in the first such case): where the tools make a sharded directory.
            let entries = list
                .iter()
                .map(|(name, cid, _)| EntryIn {
                    name: name.clone(),
                    id: cid.to_string(),
                })
                .collect();
            assert!(
                a.putFolder(entries)
                    .trace
                    .error_text()
                    .unwrap()
                    .contains("too large"),
                "{name}"
            );
            continue;
        }
        let top = put_specs(&chain, alice, &core::build_folders(&list, &empty).unwrap());
        assert_eq!(top.to_string(), case["cid"].as_str().unwrap(), "{name}");
        ids.push(top);
    }
    assert_eq!(ids[0].to_string(), EMPTY_FOLDER);
    everything_named_is_whole(&chain, "the vectors' folders, held by their uploader");

    // The folder at the bound (5139 entries; its one IPFS node is 262,144 bytes) is put in alice's files: one write.
    assert_eq!(
        ids.len(),
        6,
        "four small folders, one a byte under the bound, one at it"
    );
    let big = ids[5];
    assert_eq!(
        core::folder_bytes(&entries_of(&chain, &big.digest)),
        core::MAX_FOLDER_BYTES
    );
    let stored = content(&chain, DbId::Service, FOLDER_DATA, &big.digest).unwrap();
    println!(
        "the folder at the bound: {} entries, {} bytes stored",
        folder(&chain, &big).unwrap().entries,
        stored.len()
    );
    assert_eq!(folder(&chain, &big).unwrap().entries, 5139);
    a.setPath("/many".into(), big.to_string()).get()?;
    assert!(
        !chain
            .open::<_, HoldTable>()
            .get_index_pk()
            .iter()
            .any(|hold: Hold| hold.hash == big.digest),
        "the uploader's hold on it passed to the path"
    );
    assert_eq!(entry_at(&chain, alice, "/many/f005137").unwrap().kind, FILE);
    // A name is found in it by the query service by binary search, and it lists a page at a time.
    chain.finish_block();
    let found = r_ipfs::Wrapper::push(&chain)
        .resolve(alice, "many".into(), "z".repeat(58))
        .get()?
        .unwrap();
    assert_eq!(
        (found.kind.as_str(), found.size, found.version),
        ("file", 1, big.to_string())
    );
    let reply = chain.get(IPFS, "/@alice/many?first=3&after=f005136")?;
    assert_eq!(reply.status, 200, "{}", body(&reply));
    let page: serde_json::Value = serde_json::from_slice(&reply.body)?;
    let names: Vec<&str> = page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        (names, page["count"].as_u64(), page["hasNextPage"].as_bool()),
        (
            vec!["f005137", "z".repeat(58).as_str()],
            Some(5139),
            Some(false)
        )
    );

    // One more entry is refused: the folder cannot grow past the bound.
    let one = store(&chain, alice, &core::pattern(1));
    assert!(refused(a.setPath("/many/x".into(), one.to_string())).contains("too large"));
    a.unhold(vec![one.to_string()]).get()?;
    // Nor by what an entry names: the bound is on the node's bytes, and a
    // file of 128 bytes in place of one of 1 is a link one byte longer
    // (its size is written in two bytes).
    let longer = store(&chain, alice, &core::pattern(128));
    assert!(refused(a.setPath("/many/f000000".into(), longer.to_string())).contains("too large"));
    assert_eq!(entry_at(&chain, alice, "/many").unwrap().cid, big);
    a.unhold(vec![longer.to_string()]).get()?;

    // Unpinned: the unpin does a bounded part (400 steps) and leaves the rest waiting, with a cursor.
    let shared = chunk(&chain, &core::pattern(1)).unwrap().refs;
    a.unpin("/many".into()).get()?;
    assert!(entry_at(&chain, alice, "/many").is_none());
    let work: Vec<Work> = chain.open::<_, WorkTable>().get_index_pk().iter().collect();
    assert_eq!(work.len(), 1);
    assert!(work[0].at > 0 && work[0].at <= 400, "{}", work[0].at);
    assert_eq!(
        chunk(&chain, &core::pattern(1)).unwrap().refs,
        shared - work[0].at
    );
    assert!(folder(&chain, &big).unwrap().releasing);
    everything_named_is_whole(&chain, "a large folder half released");
    // What is being released can be named by nothing until it is gone.
    assert!(refused(a.setPath("/again".into(), big.to_string())).contains("being released"));
    // Anyone takes more steps; each call lets go of at most what it was given.
    let b = Wrapper::push_from(&chain, bob);
    assert!(b.collect(10).get()?, "more waits");
    let after: Vec<Work> = chain.open::<_, WorkTable>().get_index_pk().iter().collect();
    assert_eq!(after[0].at, work[0].at + 10);
    let mut calls = 0;
    while b.collect(2000).get()? {
        calls += 1;
        assert!(calls < 10);
    }
    assert!(
        calls >= 2,
        "5139 entries are more than two calls of 2000 steps"
    );
    assert!(
        folder(&chain, &big).is_none()
            && content(&chain, DbId::Service, FOLDER_DATA, &big.digest).is_none()
    );
    assert_eq!(
        chunk(&chain, &core::pattern(1)).unwrap().refs,
        shared - 5139
    );
    // Gone: it can be put again.
    a.unhold(ids.iter().map(|id| id.to_string()).collect())
        .get()?;
    while a.collect(2000).get()? {}
    every_count_is_exact(&chain, "the vectors' folders let go of");
    assert_eq!(
        (
            rows::<Chunk, ChunkTable>(&chain),
            rows::<Node, NodeTable>(&chain)
        ),
        (0, 0)
    );
    assert_eq!(
        rows::<Folder, FolderTable>(&chain),
        1,
        "alice's top folder: the empty one"
    );
    assert_eq!(root_of(&chain, alice).unwrap().to_string(), EMPTY_FOLDER);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn only_what_hashes_to_its_name_is_stored_and_a_folder_names_only_what_is_stored(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let good = b"the bytes".to_vec();
    let wrong = ChunkIn {
        hash: core::sha256(b"other bytes").into(),
        data: good.clone(),
    };
    assert!(refused(a.putChunks(vec![wrong], 0)).contains("do not have the hash"));
    assert!(chunk(&chain, &good).is_none() && chunk(&chain, b"other bytes").is_none());
    let big = vec![7u8; CHUNK + 1];
    assert!(refused(a.putChunks(
        vec![ChunkIn {
            hash: core::sha256(&big).into(),
            data: big
        }],
        0
    ))
    .contains("at most 1048576"));
    let nine: Vec<ChunkIn> = (0..3u8)
        .map(|i| ChunkIn {
            hash: core::sha256(&[i]).into(),
            data: vec![i],
        })
        .collect();
    assert!(refused(a.putChunks(nine, 0)).contains("1 or 2"));

    // A node: its hash is checked, its children must be stored, and a
    // short chunk may only be the last.
    let full = core::pattern(CHUNK);
    let short = b"tail".to_vec();
    a.putChunks(
        vec![
            ChunkIn {
                hash: core::sha256(&full).into(),
                data: full.clone(),
            },
            ChunkIn {
                hash: core::sha256(&short).into(),
                data: short.clone(),
            },
        ],
        0,
    )
    .get()?;
    let (root, nodes) = core::build_tree(&[
        (core::sha256(&full), CHUNK as u32),
        (core::sha256(&short), 4),
    ]);
    assert!(
        refused(a.mkNode([9; 32].into(), 1, as_hashes(&nodes[0].children)))
            .contains("does not have the hash")
    );
    assert!(refused(a.mkNode(
        nodes[0].digest.into(),
        1,
        vec![core::sha256(&full).into(), [1; 32].into()]
    ))
    .contains("not stored"));
    let (_, backwards) = core::build_tree(&[
        (core::sha256(&short), 4),
        (core::sha256(&full), CHUNK as u32),
    ]);
    assert!(refused(a.mkNode(
        backwards[0].digest.into(),
        1,
        as_hashes(&backwards[0].children)
    ))
    .contains("every child but the last is full"));
    // A file whose parts are not stored cannot be put at a path or in a folder.
    assert!(refused(a.setPath("/x".into(), root.to_string())).contains("not stored"));
    let named = |name: &str, cid: &Cid| EntryIn {
        name: name.to_string(),
        id: cid.to_string(),
    };
    assert!(a
        .putFolder(vec![named("x", &root)])
        .trace
        .error_text()
        .unwrap()
        .contains("only what is stored"));
    a.mkNode(nodes[0].digest.into(), 1, as_hashes(&nodes[0].children))
        .get()?;
    a.setPath("/x".into(), root.to_string()).get()?;
    assert_eq!(
        entry_at(&chain, alice, "/x").unwrap().tsize,
        node(&chain, &root).unwrap().tsize
    );
    assert!(refused(a.setPath("/y".into(), "not-an-id".into())).contains("not a content id"));

    // A folder: a name once, names that can be names, and a folder that
    // is not stored cannot be named (a tree is put from the bottom up).
    let x = Cid::raw(core::sha256(&short));
    a.putChunks(
        vec![ChunkIn {
            hash: x.digest.into(),
            data: short.clone(),
        }],
        0,
    )
    .get()?;
    assert!(a
        .putFolder(vec![named("a", &x), named("a", &x)])
        .trace
        .error_text()
        .unwrap()
        .contains("once"));
    assert!(a
        .putFolder(vec![named("a/b", &x)])
        .trace
        .error_text()
        .unwrap()
        .contains("no /"));
    assert!(a
        .putFolder(vec![named("..", &x)])
        .trace
        .error_text()
        .unwrap()
        .contains(". or .."));
    let inner = core::folder_id(&[Entry {
        name: "t".into(),
        cid: x,
        tsize: 4,
        kind: FILE,
        encoding: core::PLAIN,
    }])
    .0;
    assert!(a
        .putFolder(vec![named("inner", &inner)])
        .trace
        .error_text()
        .unwrap()
        .contains("only what is stored"));
    assert!(refused(a.setPath("/".into(), inner.to_string())).contains("not stored"));
    // Stored, the same folder is the id that was computed for it; put
    // again (in any order of its entries) it is the same row.
    assert_eq!(put_folder(&chain, alice, &[("t", x)]), inner);
    let outer = put_folder(&chain, alice, &[("z", x), ("inner", inner)]);
    assert_eq!(
        put_folder(&chain, alice, &[("inner", inner), ("z", x)]),
        outer
    );
    assert_eq!(
        folder(&chain, &outer).unwrap().refs,
        1,
        "put twice by one account: held once"
    );
    assert_eq!(
        folder(&chain, &inner).unwrap().refs,
        1,
        "the hold on it passed to the folder that names it"
    );
    // The size a link to a folder says is the size the IPFS tools say: its own block and everything under it.
    let inner_block = core::folder_node(&[Entry {
        name: "t".into(),
        cid: x,
        tsize: 4,
        kind: FILE,
        encoding: core::PLAIN,
    }])
    .len() as u64;
    assert_eq!(folder(&chain, &inner).unwrap().tsize, inner_block + 4);
    // An account's files are a folder, not a file.
    assert!(refused(a.setPath("/".into(), x.to_string())).contains("are a folder"));
    a.setPath("/".into(), outer.to_string()).get()?;
    assert!(
        entry_at(&chain, alice, "/x").is_none() && entry_at(&chain, alice, "/inner/t").is_some()
    );
    every_count_is_exact(&chain, "alice's files set whole");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn counts_are_exact_when_accounts_share_chunks_files_and_folders(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let words = b"shared words".to_vec();

    // One chunk under two of alice's names and one of bob's: stored once.
    let cid = put(&chain, alice, "/one.txt", &words);
    a.setPath("/two.txt".into(), cid.to_string()).get()?;
    assert_eq!(
        chunk(&chain, &words).unwrap().refs,
        2,
        "two entries of alice's top folder"
    );
    put(&chain, bob, "/mine.txt", &words);
    assert_eq!(chunk(&chain, &words).unwrap().refs, 3);
    assert_eq!(rows::<Chunk, ChunkTable>(&chain), 1);
    assert_eq!(
        rows::<Hold, HoldTable>(&chain),
        0,
        "a hold passes to the folder"
    );
    every_count_is_exact(&chain, "one chunk, three names");
    a.unpin("/one.txt".into()).get()?;
    a.unpin("/two.txt".into()).get()?;
    assert_eq!(chunk(&chain, &words).unwrap().refs, 1, "bob still has it");
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 200);
    b.unpin("/mine.txt".into()).get()?;
    assert!(chunk(&chain, &words).is_none());
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 404);
    every_count_is_exact(&chain, "all three unpinned");

    // A folder's copy is its id once more: no row is written for what is in it.
    a.mkdir("/d".into()).get()?;
    a.mkdir("/d/deep".into()).get()?;
    let x = put(&chain, alice, "/d/deep/x", b"x");
    let d = entry_at(&chain, alice, "/d").unwrap().cid;
    let folders_before = rows::<Folder, FolderTable>(&chain);
    a.cp("/d".into(), "/e".into()).get()?;
    assert_eq!(entry_at(&chain, alice, "/e").unwrap().cid, d, "the same id");
    assert_eq!(
        rows::<Folder, FolderTable>(&chain),
        folders_before,
        "the top folder was made anew in place of the old; nothing else"
    );
    assert_eq!(folder(&chain, &d).unwrap().refs, 2);
    assert_eq!(chunk(&chain, b"x").unwrap().refs, 1);
    every_count_is_exact(&chain, "a folder copied");
    // Changing /e/deep makes /e and /e/deep anew, and nothing of /d.
    put(&chain, alice, "/e/deep/y", b"y");
    assert_ne!(entry_at(&chain, alice, "/e").unwrap().cid, d);
    assert_eq!(entry_at(&chain, alice, "/d").unwrap().cid, d);
    assert!(
        entry_at(&chain, alice, "/d/deep/y").is_none()
            && entry_at(&chain, alice, "/e/deep/y").is_some()
    );
    assert_eq!(
        chunk(&chain, b"x").unwrap().refs,
        2,
        "x is in two folders now"
    );
    assert_eq!(entry_at(&chain, alice, "/e/deep/x").unwrap().cid, x);
    every_count_is_exact(&chain, "a copy changed");

    // Another account names the same folder by its id: one row, two holders.
    b.setPath("/from-alice".into(), d.to_string()).get()?;
    assert_eq!(
        folder(&chain, &d).unwrap().refs,
        2,
        "alice's top folder and bob's"
    );
    assert_eq!(entry_at(&chain, bob, "/from-alice/deep/x").unwrap().cid, x);
    // Alice changes her /d: bob's is as it was, and whole.
    put(&chain, alice, "/d/deep/z", b"z");
    assert_eq!(entry_at(&chain, bob, "/from-alice").unwrap().cid, d);
    assert!(entry_at(&chain, bob, "/from-alice/deep/z").is_none());
    every_count_is_exact(&chain, "a folder shared between accounts, changed by one");
    a.unpin("/d".into()).get()?;
    a.unpin("/e".into()).get()?;
    assert_eq!(
        chunk(&chain, b"x").unwrap().refs,
        1,
        "bob's copy of the folder holds it"
    );
    assert!(chunk(&chain, b"y").is_none() && chunk(&chain, b"z").is_none());
    assert_eq!(chain.get(IPFS, "/@bob/from-alice/deep/x")?.status, 200);
    every_count_is_exact(&chain, "alice unpinned hers");
    b.unpin("/from-alice".into()).get()?;
    assert!(chunk(&chain, b"x").is_none());
    assert_eq!(
        rows::<Folder, FolderTable>(&chain),
        1,
        "both accounts' files are the one empty folder"
    );
    assert_eq!(
        folder(&chain, &Cid::parse(EMPTY_FOLDER).unwrap())
            .unwrap()
            .refs,
        2
    );
    every_count_is_exact(&chain, "everything unpinned");

    // An upload that is given up: what it held is released.
    let orphan = store(&chain, alice, &core::pattern(CHUNK + 5));
    assert_eq!(
        rows::<Hold, HoldTable>(&chain),
        1,
        "the node is held; its chunks are the node's"
    );
    let tree = put_tree(&chain, alice, &[("a/b.txt", b"b"), ("c.txt", b"c")]);
    assert_eq!(
        rows::<Hold, HoldTable>(&chain),
        2,
        "and the tree's top; what is in it is the tree's"
    );
    every_count_is_exact(&chain, "two uploads held");
    a.unhold(vec![orphan.to_string(), tree.to_string()]).get()?;
    assert_eq!(
        (
            rows::<Chunk, ChunkTable>(&chain),
            rows::<Node, NodeTable>(&chain),
            rows::<Hold, HoldTable>(&chain),
            rows::<Folder, FolderTable>(&chain)
        ),
        (0, 0, 0, 1)
    );
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn every_change_makes_the_folders_on_its_path_anew_and_the_same_files_are_the_same_id(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);

    a.mkdir("/site".into()).get()?;
    a.mkdir("/site/css".into()).get()?;
    let empty_site = root_of(&chain, alice).unwrap();
    let page = put(&chain, alice, "/site/index.html", b"<p>hi</p>");
    put(&chain, alice, "/site/css/a.css", b"p{}");
    let built = root_of(&chain, alice).unwrap();
    assert_ne!(
        built, empty_site,
        "a file two folders down changes the top folder's id"
    );
    assert!(
        folder(&chain, &empty_site).is_none(),
        "the folders that were replaced are not kept"
    );
    assert_eq!(
        rows::<Folder, FolderTable>(&chain),
        3,
        "the top, site and css"
    );

    // The same files made in another order, by another account: the same
    // ids, and the same rows.
    b.mkdir("/site".into()).get()?;
    put(&chain, bob, "/site/index.html", b"<p>hi</p>");
    b.mkdir("/site/css".into()).get()?;
    put(&chain, bob, "/site/css/a.css", b"p{}");
    assert_eq!(root_of(&chain, bob).unwrap(), built);
    assert_eq!(
        (
            rows::<Folder, FolderTable>(&chain),
            folder(&chain, &built).unwrap().refs
        ),
        (3, 2)
    );
    // And built where a client is, as a whole tree, it is the same id again.
    assert_eq!(
        put_tree(
            &chain,
            bob,
            &[
                ("site/css/a.css", b"p{}"),
                ("site/index.html", b"<p>hi</p>")
            ]
        ),
        built
    );
    b.unhold(vec![built.to_string()]).get()?;
    every_count_is_exact(&chain, "one tree, two accounts");

    // A rename is a move within one folder; the handle goes with it.
    a.mv(
        "/site".into(),
        "index.html".into(),
        "/site".into(),
        "home.html".into(),
    )
    .get()?;
    assert!(entry_at(&chain, alice, "/site/index.html").is_none());
    assert_eq!(
        entry_at(&chain, alice, "/site/home.html").unwrap().cid,
        page
    );
    assert_ne!(root_of(&chain, alice).unwrap(), built);
    assert_eq!(
        root_of(&chain, bob).unwrap(),
        built,
        "bob's files are as they were"
    );
    a.mv(
        "/site".into(),
        "home.html".into(),
        "/site".into(),
        "index.html".into(),
    )
    .get()?;
    assert_eq!(
        root_of(&chain, alice).unwrap(),
        built,
        "moved back: the id it had"
    );
    every_count_is_exact(&chain, "renamed and renamed back");

    // A folder moves whole: it is the same id under another name.
    let css = entry_at(&chain, alice, "/site/css").unwrap().cid;
    a.mv("/site".into(), "css".into(), "/".into(), "styles".into())
        .get()?;
    assert_eq!(entry_at(&chain, alice, "/styles").unwrap().cid, css);
    assert!(
        entry_at(&chain, alice, "/styles/a.css").is_some()
            && entry_at(&chain, alice, "/site/css").is_none()
    );
    every_count_is_exact(&chain, "a folder moved");

    // What is refused.
    assert!(
        refused(a.mv("/".into(), "site".into(), "/site".into(), "inner".into()))
            .contains("into itself")
    );
    assert!(
        refused(a.mv("/".into(), "styles".into(), "/".into(), "site".into())).contains("taken")
    );
    assert!(
        refused(a.mv("/".into(), "nothing".into(), "/".into(), "x".into()))
            .contains("nothing is at that path")
    );
    assert!(refused(a.cp("/styles".into(), "/nowhere/x".into())).contains("no folder nowhere"));
    assert!(refused(a.cp("/styles".into(), "/site/index.html/x".into()))
        .contains("is a file, not a folder"));
    assert!(refused(a.mkdir("/site".into())).contains("taken"));
    assert!(refused(a.mkdir("/a/../b".into())).contains(". or .."));
    assert!(refused(a.unpin("/".into())).contains("cannot be named here"));

    // A file's copy is another name for the same handle; a folder may be copied into itself.
    a.cp("/site/index.html".into(), "/copy.html".into()).get()?;
    assert_eq!(
        chunk(&chain, b"<p>hi</p>").unwrap().refs,
        3,
        "alice's site, alice's top folder, and the site folder bob's files name"
    );
    let site = entry_at(&chain, alice, "/site").unwrap().cid;
    a.cp("/site".into(), "/site/old".into()).get()?;
    assert_eq!(
        entry_at(&chain, alice, "/site/old").unwrap().cid,
        site,
        "the copy is the folder as it was"
    );
    assert!(
        entry_at(&chain, alice, "/site/old/index.html").is_some()
            && entry_at(&chain, alice, "/site/old/old").is_none()
    );
    every_count_is_exact(&chain, "a folder copied into itself");

    // Setting a path over a file replaces it; over a folder too; an empty folder exists.
    put(&chain, alice, "/copy.html", b"<p>new</p>");
    assert_eq!(
        chunk(&chain, b"<p>hi</p>").unwrap().refs,
        3,
        "alice's site, the copy of it inside it, and bob's"
    );
    a.mkdir("/empty".into()).get()?;
    assert_eq!(
        entry_at(&chain, alice, "/empty").unwrap().cid.to_string(),
        EMPTY_FOLDER
    );
    a.setPath("/site".into(), EMPTY_FOLDER.into()).get()?;
    assert!(entry_at(&chain, alice, "/site/old").is_none());
    every_count_is_exact(&chain, "a folder replaced by another");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_replicated_file_is_named_counted_and_released_like_any_other_and_only_queries_read_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let wasm = core::pattern(CHUNK + 300);
    let (first, tail) = (core::sha256(&wasm[..CHUNK]), core::sha256(&wasm[CHUNK..]));

    // Stored replicated: the same handle, the same rows of hashes, sizes and counts.
    let cid = store_in(&chain, bob, &wasm, core::REPLICATED);
    assert_eq!(
        cid,
        core::handle_of(&wasm),
        "the handle does not depend on where the bytes are"
    );
    b.mkdir("/site".into()).get()?;
    b.setPath("/site/module.wasm".into(), cid.to_string())
        .get()?;
    let row = chain
        .open::<_, ChunkTable>()
        .get_index_pk()
        .get(&first.into())
        .unwrap();
    assert_eq!(
        (row.tier, row.size, row.refs),
        (core::REPLICATED, CHUNK as u32, 1)
    );
    // Its bytes are in the write-only database and nowhere a transaction can read.
    assert!(
        bytes_in(&chain, DbId::Service, &first).is_none()
            && bytes_in(&chain, DbId::Service, &tail).is_none()
    );
    assert_eq!(
        bytes_in(&chain, DbId::WriteOnly, &tail).as_deref(),
        Some(&wasm[CHUNK..])
    );
    // A wrong hash is refused here too, before anything is written.
    assert!(refused(b.putChunks(
        vec![ChunkIn {
            hash: [3; 32].into(),
            data: b"x".to_vec()
        }],
        core::REPLICATED
    ))
    .contains("do not have the hash"));
    assert!(refused(b.putChunks(
        vec![ChunkIn {
            hash: core::sha256(b"x").into(),
            data: b"x".to_vec()
        }],
        2
    ))
    .contains("a tier is"));

    // The query service serves it: listed (with the type its name says), and read chunk by chunk.
    chain.finish_block();
    let listing: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, "/@bob/site")?.body)?;
    assert_eq!(
        (
            listing["entries"][0]["handle"].as_str(),
            listing["entries"][0]["size"].as_u64(),
            listing["entries"][0]["type"].as_str()
        ),
        (
            Some(cid.to_string().as_str()),
            Some(wasm.len() as u64),
            Some("application/wasm")
        )
    );
    let list: serde_json::Value =
        serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{cid}?chunks=0"))?.body)?;
    let mut assembled = Vec::new();
    for c in list["chunks"].as_array().unwrap() {
        let reply = chain.post(
            IPFS,
            "/graphql",
            HttpBody {
                contentType: r_ipfs::CHUNK_REQUEST.into(),
                body: c["handle"].as_str().unwrap().as_bytes().to_vec().into(),
            },
        )?;
        assert_eq!(reply.status, 200, "{}", body(&reply));
        assembled.extend_from_slice(&reply.body);
    }
    assert!(assembled == wasm);
    let tiers: serde_json::Value = chain.graphql(
        IPFS,
        &format!(
            r#"query {{ tiers(handles: ["{}", "{cid}", "{}"]) }}"#,
            Cid::raw(first),
            Cid::of_chunk(b"never")
        ),
    )?;
    assert_eq!(tiers["data"]["tiers"], serde_json::json!([1, 0, -1]));

    // Shared like any other: alice names the same file; bob unpins; it is whole.
    a.setPath("/plugin.wasm".into(), cid.to_string()).get()?;
    b.unpin("/site/module.wasm".into()).get()?;
    every_count_is_exact(&chain, "one of two names unpinned");
    assert!(bytes_in(&chain, DbId::WriteOnly, &first).is_some());

    // Put as objective, a replicated chunk becomes objective (the reverse changes nothing).
    a.putChunks(
        vec![ChunkIn {
            hash: tail.into(),
            data: wasm[CHUNK..].to_vec(),
        }],
        core::OBJECTIVE,
    )
    .get()?;
    assert_eq!(
        chain
            .open::<_, ChunkTable>()
            .get_index_pk()
            .get(&tail.into())
            .unwrap()
            .tier,
        core::OBJECTIVE
    );
    assert_eq!(
        bytes_in(&chain, DbId::Service, &tail).as_deref(),
        Some(&wasm[CHUNK..])
    );
    assert!(bytes_in(&chain, DbId::WriteOnly, &tail).is_none());
    a.putChunks(
        vec![ChunkIn {
            hash: tail.into(),
            data: wasm[CHUNK..].to_vec(),
        }],
        core::REPLICATED,
    )
    .get()?;
    assert_eq!(
        chain
            .open::<_, ChunkTable>()
            .get_index_pk()
            .get(&tail.into())
            .unwrap()
            .tier,
        core::OBJECTIVE
    );
    a.unhold(vec![Cid::raw(tail).to_string()]).get()?;
    assert_eq!(
        chain
            .open::<_, ChunkTable>()
            .get_index_pk()
            .get(&tail.into())
            .unwrap()
            .refs,
        1,
        "the node's"
    );

    // Released like any other: rows of both databases are gone.
    a.unpin("/plugin.wasm".into()).get()?;
    assert_eq!(
        (
            rows::<Chunk, ChunkTable>(&chain),
            rows::<Node, NodeTable>(&chain),
            rows::<Work, WorkTable>(&chain)
        ),
        (0, 0, 0)
    );
    assert!(
        bytes_in(&chain, DbId::WriteOnly, &first).is_none()
            && bytes_in(&chain, DbId::Service, &tail).is_none()
    );
    assert!(content(&chain, DbId::Service, NODE_LINKS, &cid.digest).is_none());
    chain.finish_block();
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 404);
    Ok(())
}

/// The whole key of the row of a chunk's bytes, written out byte by byte
/// (FORMAT.md): the account `ipfs` and the number 100, both big-endian,
/// then the chunk's sha-256.
fn chunk_key_spelled_out(hash: &[u8; 32]) -> Vec<u8> {
    let mut key = IPFS.value.to_be_bytes().to_vec();
    key.extend_from_slice(&100u16.to_be_bytes());
    key.extend_from_slice(hash);
    key
}

#[psibase::test_case(packages("Ipfs"))]
fn the_store_says_which_database_and_whole_key_hold_a_chunks_bytes_and_the_row_there_is_those_bytes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let objective = b"bytes a transaction can read".to_vec();
    let replicated = core::pattern(CHUNK);
    a.putChunks(
        vec![ChunkIn {
            hash: core::sha256(&objective).into(),
            data: objective.clone(),
        }],
        core::OBJECTIVE,
    )
    .get()?;
    a.putChunks(
        vec![ChunkIn {
            hash: core::sha256(&replicated).into(),
            data: replicated.clone(),
        }],
        core::REPLICATED,
    )
    .get()?;
    chain.finish_block();
    // The helper reads the chunk's row (its tier) as a service does: from this chain.
    chain.select_chain();
    for (bytes, db, other, tier) in [
        (&objective, DbId::Service, DbId::WriteOnly, "objective"),
        (&replicated, DbId::WriteOnly, DbId::Service, "replicated"),
    ] {
        let hash = core::sha256(bytes);
        let (said, key, size) =
            crate::store::chunk_row(IPFS, &hash.into()).expect("a stored chunk has a row of bytes");
        assert_eq!(
            (said as u32, size as usize),
            (db as u32, bytes.len()),
            "{tier}"
        );
        assert_eq!(
            key,
            chunk_key_spelled_out(&hash),
            "{tier}: the key is ipfs (8 bytes), 100 (2 bytes), the hash (32)"
        );
        assert_eq!(key.len(), 42);
        // Read from outside any service, by that database and key alone: the chunk's bytes, raw.
        let row = chain.kv_get_bytes(said, &key).expect("the row is there");
        assert!(
            row == *bytes && core::sha256(&row) == hash,
            "{tier}: the row's value is the chunk's bytes and nothing else"
        );
        assert!(
            chain.kv_get_bytes(other, &key).is_none(),
            "{tier}: and in no other database"
        );
        println!(
            "{tier}: db {} ({said:?}), key {} = {} bytes, value {} bytes",
            said as u32,
            core::hex(&key),
            key.len(),
            row.len()
        );
    }
    // A replicated chunk put as objective: the store says the other database, the same key.
    let hash = core::sha256(&replicated);
    a.putChunks(
        vec![ChunkIn {
            hash: hash.into(),
            data: replicated.clone(),
        }],
        core::OBJECTIVE,
    )
    .get()?;
    chain.finish_block();
    chain.select_chain();
    let (said, key, _) = crate::store::chunk_row(IPFS, &hash.into()).unwrap();
    assert_eq!(
        (said as u32, &key),
        (DbId::Service as u32, &chunk_key_spelled_out(&hash))
    );
    assert!(
        chain
            .kv_get_bytes(DbId::Service, &key)
            .is_some_and(|row| row == replicated)
            && chain.kv_get_bytes(DbId::WriteOnly, &key).is_none()
    );
    // What is not stored has no row; nor has what nothing holds any more.
    assert!(crate::store::chunk_row(IPFS, &core::sha256(b"never stored").into()).is_none());
    a.unhold(vec![Cid::raw(hash).to_string()]).get()?;
    chain.finish_block();
    chain.select_chain();
    assert!(crate::store::chunk_row(IPFS, &hash.into()).is_none());
    Ok(())
}

/// What a program outside the chain knows of a chunk, it knows through the
/// store's format (`core::stored_chunk`): the whole keys of a chunk's two
/// rows, how its small row is read, and the check of bytes against the
/// hash that names them. Here each is held to the rows THE SERVICE wrote,
/// read raw from outside any service, and to `vectors/chunk-rows.json`
/// (which the format's own test reads too): a node that writes an image
/// of a chain, and one that loads it, read these rows by these functions.
#[psibase::test_case(packages("Ipfs"))]
fn a_chunks_two_rows_are_at_the_keys_the_format_gives_its_small_row_reads_as_size_count_and_tier_and_the_formats_check_is_the_stores(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use core::stored_chunk;
    let (alice, bob) = people(&chain);
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../vectors/chunk-rows.json")).unwrap();
    assert_eq!(
        json["serviceNumberHex"].as_str(),
        Some(core::hex(&IPFS.value.to_be_bytes()).as_str()),
        "the file's keys are those of the account ipfs"
    );
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_string();
    let bytes_of = |case: &serde_json::Value| match case["pattern"].as_u64() {
        Some(size) => core::pattern(size as usize),
        None => text(&case["text"]).into_bytes(),
    };
    let stored = json["stored"].as_array().unwrap();
    assert_eq!(stored.len(), 3);
    for case in stored {
        let name = text(&case["name"]);
        let bytes = bytes_of(case);
        let hash = core::sha256(&bytes);
        let tier = case["tier"].as_u64().unwrap() as u8;
        let refs = case["refs"].as_u64().unwrap() as u32;
        // Put through the service, by as many accounts as the case says hold it.
        for who in [alice, bob].into_iter().take(refs as usize) {
            Wrapper::push_from(&chain, who)
                .putChunks(
                    vec![ChunkIn {
                        hash: hash.into(),
                        data: bytes.clone(),
                    }],
                    tier,
                )
                .get()?;
        }
        chain.finish_block();
        // The keys the format gives are the file's ...
        let data_key = stored_chunk::data_key(IPFS.value, &hash);
        let row_key = stored_chunk::row_key(IPFS.value, &hash);
        assert_eq!(
            (core::hex(&data_key), core::hex(&row_key)),
            (text(&case["dataKey"]), text(&case["rowKey"])),
            "{name}"
        );
        assert_eq!(data_key, chunk_key_spelled_out(&hash), "{name}");
        assert_eq!(
            stored_chunk::hash_of_data_key(IPFS.value, &data_key),
            Some(hash),
            "{name}: the key of a chunk's bytes names the chunk"
        );
        // ... and the service's rows are there: the bytes in the database of the tier, and in no other,
        let (db, other) = if tier == core::REPLICATED {
            (DbId::WriteOnly, DbId::Service)
        } else {
            (DbId::Service, DbId::WriteOnly)
        };
        assert_eq!(
            chain.kv_get_bytes(db, &data_key).as_deref(),
            Some(&bytes[..]),
            "{name}"
        );
        assert!(chain.kv_get_bytes(other, &data_key).is_none(), "{name}");
        // the small row in the service database, byte for byte the file's.
        let row = chain
            .kv_get_bytes(DbId::Service, &row_key)
            .unwrap_or_else(|| panic!("{name}: the small row is at the key the format gives"));
        assert_eq!(core::hex(&row), text(&case["row"]), "{name}");
        // The format's reader says of it what the service's own table does.
        let read = stored_chunk::read_row(&row)
            .unwrap_or_else(|| panic!("{name}: the format reads the service's row"));
        let own = chunk(&chain, &bytes).unwrap();
        assert_eq!(
            (read.hash, read.size, read.refs, read.tier),
            (hash, bytes.len() as u32, refs, tier),
            "{name}"
        );
        assert_eq!(
            (read.hash, read.size, read.refs, read.tier),
            (own.hash.into(), own.size, own.refs, own.tier),
            "{name}"
        );
        // A row cut short, or with a byte more, is not read as one.
        assert!(stored_chunk::read_row(&row[..row.len() - 1]).is_none());
        assert!(stored_chunk::read_row(&[&row[..], &[0]].concat()).is_none());
        // The stored bytes pass the check.
        assert_eq!(stored_chunk::fault(&hash, &bytes), None, "{name}");
    }
    // The numbers the keys are made of are the service's own.
    assert_eq!(
        (stored_chunk::DATA, stored_chunk::TABLE),
        (CHUNK_DATA, <ChunkTable as Table<Chunk>>::TABLE_INDEX)
    );
    // A key that is not one of a chunk's bytes names no chunk: another
    // service's, another number, a byte short, a byte more.
    let hash = core::sha256(b"x");
    let key = stored_chunk::data_key(IPFS.value, &hash);
    for not_one in [
        stored_chunk::data_key(account!("alice").value, &hash),
        stored_chunk::row_key(IPFS.value, &hash),
        key[..41].to_vec(),
        [&key[..], &[0]].concat(),
        content_key(NODE_LINKS, &hash),
    ] {
        assert_eq!(
            stored_chunk::hash_of_data_key(IPFS.value, &not_one),
            None,
            "{}",
            core::hex(&not_one)
        );
    }
    // What the check passes and what it refuses, and the service refuses
    // the same bytes in the same words.
    let accepted = json["accepted"].as_array().unwrap();
    assert_eq!(
        accepted
            .iter()
            .map(|case| bytes_of(case).len())
            .collect::<Vec<_>>(),
        [0, CHUNK],
        "no bytes, and the most a chunk may be"
    );
    for case in accepted {
        let bytes = bytes_of(case);
        let hash = core::digest_of_hex(&text(&case["hash"])).unwrap();
        assert_eq!(stored_chunk::fault(&hash, &bytes), None, "{}", case["name"]);
    }
    let refusals = json["refused"].as_array().unwrap();
    assert_eq!(refusals.len(), 3);
    for case in refusals {
        let bytes = bytes_of(case);
        let hash = core::digest_of_hex(&text(&case["hash"])).unwrap();
        let says = text(&case["says"]);
        assert_eq!(
            stored_chunk::fault(&hash, &bytes),
            Some(says.as_str()),
            "{}",
            case["name"]
        );
        for tier in [core::OBJECTIVE, core::REPLICATED] {
            let said = refused(Wrapper::push_from(&chain, alice).putChunks(
                vec![ChunkIn {
                    hash: hash.into(),
                    data: bytes.clone(),
                }],
                tier,
            ));
            // The whole of what the action is refused with is the
            // store's words, and nothing before or after them.
            assert_eq!(said, says, "{}", case["name"]);
        }
    }
    Ok(())
}

/// THERE IS ONE RULE FOR HOW LONG A CHUNK MAY BE, the format's
/// (`core::stored_chunk`): `putChunks` asks it of what it is given, a node
/// asks it of the bytes it writes to an image or takes from one, and `put`
/// asks it of its one chunk, in the same words. The most a chunk may be is
/// taken; a byte more is refused, in either tier, and nothing is stored.
#[psibase::test_case(packages("Ipfs"))]
fn put_refuses_more_than_a_chunk_in_the_words_of_the_formats_one_length_rule(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/big".into()).get()?;
    let over = core::pattern(CHUNK + 1);
    for tier in [core::OBJECTIVE, core::REPLICATED] {
        let said = a
            .put("/big/over.bin".into(), over.clone(), tier)
            .trace
            .error_text()
            .expect("more than a chunk was taken");
        assert_eq!(said, core::stored_chunk::TOO_LONG, "tier {tier}");
    }
    chain.finish_block();
    assert!(chunk(&chain, &over).is_none() && entry_at(&chain, alice, "/big/over.bin").is_none());
    let most = core::pattern(CHUNK);
    a.put("/big/most.bin".into(), most.clone(), core::REPLICATED)
        .get()?;
    chain.finish_block();
    assert_eq!(chunk(&chain, &most).map(|row| row.size), Some(CHUNK as u32));
    Ok(())
}

/// The whole key of a row of content under `(ipfs, table)`.
fn content_key(table: u16, hash: &[u8; 32]) -> Vec<u8> {
    let mut key = psio::to_key(&(IPFS, table));
    key.extend_from_slice(hash);
    key
}

#[psibase::test_case(packages("Ipfs"))]
fn a_file_of_more_than_one_chunk_is_answered_with_the_rows_of_its_chunks_in_order(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/docs".into()).get()?;
    // One chunk and a byte; two chunks exactly; five chunks and a byte. Each by its id, by its name (three kinds of name), and by a folder's id.
    for (size, name, shown) in [
        (CHUNK + 1, "notes.txt", "text/plain; charset=utf-8"),
        (2 * CHUNK, "film.mp4", "video/mp4"),
        (5 * CHUNK + 1, "blob.bin", "application/octet-stream"),
    ] {
        let bytes = core::pattern(size);
        let cid = put(&chain, alice, &format!("/docs/{name}"), &bytes);
        chain.finish_block();
        let docs = entry_at(&chain, alice, "/docs").unwrap().cid;
        let mut records = Vec::new();
        for (target, kind, cache) in [
            (
                format!("/ipfs/{cid}"),
                "application/octet-stream",
                "public, max-age=31536000, immutable",
            ),
            (format!("/@alice/docs/{name}"), shown, "no-cache"),
            (
                format!("/ipfs/{docs}/{name}"),
                shown,
                "public, max-age=31536000, immutable",
            ),
        ] {
            let reply = chain.get(IPFS, &target)?;
            let record = rows_of(&chain, &reply, &bytes, &target);
            // The type and the headers are the whole file's, as a file of one chunk has them.
            assert_eq!(reply.contentType, kind, "{target}");
            assert_eq!(
                (
                    header(&reply, "ETag"),
                    header(&reply, "Cache-Control").as_str()
                ),
                (format!("\"{cid}\""), cache),
                "{target}"
            );
            assert_eq!(
                (
                    header(&reply, "Content-Security-Policy").as_str(),
                    header(&reply, "X-Content-Type-Options").as_str()
                ),
                ("sandbox; default-src 'none'", "nosniff"),
                "{target}"
            );
            assert!(
                record.rows.iter().all(|row| row.db == DbId::Service as u32),
                "{target}: stored objective"
            );
            records.push(reply.body.clone());
        }
        assert!(
            records[0] == records[1] && records[1] == records[2],
            "{name}: one file, one record, however it is asked for"
        );
        println!(
            "{size} bytes: {} rows, last row {} bytes, the record is {} bytes",
            size.div_ceil(CHUNK),
            size - (size - 1) / CHUNK * CHUNK,
            records[0].len()
        );
    }

    // Chunks in both tiers: the first and the third objective, the others replicated. Each row is in its chunk's database.
    let mixed = core::pattern(3 * CHUNK + 9)
        .iter()
        .map(|b| b ^ 0xa5)
        .collect::<Vec<u8>>();
    for i in [0, 2] {
        let part = &mixed[i * CHUNK..(i + 1) * CHUNK];
        a.putChunks(
            vec![ChunkIn {
                hash: core::sha256(part).into(),
                data: part.to_vec(),
            }],
            core::OBJECTIVE,
        )
        .get()?;
    }
    let cid = store_in(&chain, alice, &mixed, core::REPLICATED);
    a.setPath("/docs/mixed.wasm".into(), cid.to_string())
        .get()?;
    chain.finish_block();
    let reply = chain.get(IPFS, "/@alice/docs/mixed.wasm")?;
    let record = rows_of(&chain, &reply, &mixed, "chunks in both tiers");
    assert_eq!(
        record.rows.iter().map(|row| row.db).collect::<Vec<_>>(),
        [0, 1, 0, 1]
    );
    assert_eq!(reply.contentType, "application/wasm");
    // The third chunk put as objective too: its row moved, and the next answer says so.
    let part = &mixed[CHUNK..2 * CHUNK];
    a.putChunks(
        vec![ChunkIn {
            hash: core::sha256(part).into(),
            data: part.to_vec(),
        }],
        core::OBJECTIVE,
    )
    .get()?;
    chain.finish_block();
    let record = rows_of(
        &chain,
        &chain.get(IPFS, &format!("/ipfs/{cid}"))?,
        &mixed,
        "after a chunk became objective",
    );
    assert_eq!(
        record.rows.iter().map(|row| row.db).collect::<Vec<_>>(),
        [0, 0, 0, 1]
    );

    // A file of one chunk (a full one too) and the empty file are ordinary replies: their bytes, and no such header.
    for size in [0, 1, CHUNK] {
        let bytes = core::pattern(size);
        let cid = put(&chain, alice, &format!("/docs/one-{size}.bin"), &bytes);
        chain.finish_block();
        for target in [
            format!("/ipfs/{cid}"),
            format!("/@alice/docs/one-{size}.bin"),
        ] {
            let reply = chain.get(IPFS, &target)?;
            assert_eq!(
                (
                    reply.status,
                    header(&reply, SEND_ROWS_HEADER).as_str(),
                    header(&reply, "ETag")
                ),
                (200, "", format!("\"{cid}\"")),
                "{target}"
            );
            assert!(reply.body == bytes, "{target}");
        }
    }
    // Unpinned, it is not found: no record is given for what nothing names.
    a.unpin("/docs/mixed.wasm".into()).get()?;
    chain.finish_block();
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{cid}"))?.status, 404);
    Ok(())
}

/// 1,025 chunks (1,025 MiB on the simulated chain): the least tree of two
/// levels at 1,024 links a node.
#[psibase::test_case(packages("Ipfs"))]
fn a_file_of_1025_chunks_a_tree_two_nodes_deep_is_answered_with_all_its_rows_in_order(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let (size, id) = TWO_LEVELS;
    let bytes = core::pattern(size);
    let list: Vec<([u8; 32], u32)> = bytes
        .chunks(CHUNK)
        .map(|c| (core::sha256(c), c.len() as u32))
        .collect();
    assert_eq!(list.len(), 1025);
    for group in bytes
        .chunks(CHUNK)
        .collect::<Vec<_>>()
        .chunks(core::MAX_CHUNKS_PER_ACTION)
    {
        a.putChunks(
            group
                .iter()
                .map(|p| ChunkIn {
                    hash: core::sha256(p).into(),
                    data: p.to_vec(),
                })
                .collect(),
            core::OBJECTIVE,
        )
        .get()?;
    }
    // A node has at most 1,024 children: one over all 1,025 chunks is refused.
    let hashes: Vec<Checksum256> = list.iter().map(|(hash, _)| (*hash).into()).collect();
    assert!(refused(a.mkNode([7; 32].into(), 1, hashes.clone()))
        .contains("a node has 1 to 1024 children"));
    assert!(
        refused(a.mkNode([7; 32].into(), 1, Vec::new())).contains("a node has 1 to 1024 children")
    );
    let (cid, nodes) = core::build_tree(&list);
    assert_eq!(
        nodes
            .iter()
            .map(|n| (n.depth, n.children.len()))
            .collect::<Vec<_>>(),
        vec![(1, 1024), (1, 1), (2, 2)]
    );
    // The root before its nodes: its children are not stored.
    assert!(
        refused(a.mkNode(nodes[2].digest.into(), 2, as_hashes(&nodes[2].children)))
            .contains("not stored")
    );
    // The node of one chunk before the full one under the same root: refused (only the last may be short).
    a.mkNode(nodes[0].digest.into(), 1, as_hashes(&nodes[0].children))
        .get()?;
    a.mkNode(nodes[1].digest.into(), 1, as_hashes(&nodes[1].children))
        .get()?;
    assert_eq!(
        node(&chain, &Cid::node(nodes[0].digest)).map(|row| (row.children, row.full)),
        Some((1024, true)),
        "1,024 full chunks: a full node"
    );
    assert_eq!(
        content(&chain, DbId::Service, NODE_LINKS, &nodes[0].digest)
            .unwrap()
            .len(),
        1024 * 32
    );
    let backwards = core::file_node(&[
        core::Link {
            cid: Cid::node(nodes[1].digest),
            size: nodes[1].size,
            tsize: nodes[1].tsize,
        },
        core::Link {
            cid: Cid::node(nodes[0].digest),
            size: nodes[0].size,
            tsize: nodes[0].tsize,
        },
    ]);
    assert!(refused(a.mkNode(
        core::sha256(&backwards).into(),
        2,
        vec![nodes[1].digest.into(), nodes[0].digest.into()]
    ))
    .contains("every child but the last is full"));
    a.mkNode(nodes[2].digest.into(), 2, as_hashes(&nodes[2].children))
        .get()?;
    a.setPath("/large.bin".into(), cid.to_string()).get()?;
    assert_eq!(cid.to_string(), id);
    assert_eq!(
        node(&chain, &cid).map(|row| (row.depth, row.children, row.size)),
        Some((2, 2, size as u64)),
        "a root over a node of 1,024 chunks and a node of one"
    );
    chain.finish_block();
    let reply = chain.get(IPFS, "/@alice/large.bin")?;
    let record = rows_of(&chain, &reply, &bytes, "1025 chunks");
    assert_eq!((record.rows.len(), record.size), (1025, 1074790400));
    println!(
        "1025 chunks: the record is {} bytes ({} a row)",
        reply.body.len(),
        (reply.body.len() - 16) / 1025
    );
    // The first page of its chunks is the full node (1,024); the second (the node of one) is the last row.
    let list: serde_json::Value =
        serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{cid}?chunks=0"))?.body)?;
    assert_eq!(
        (
            list["pages"].as_u64(),
            list["chunks"].as_array().unwrap().len()
        ),
        (Some(2), 1024)
    );
    assert_eq!(
        list["chunks"][1023]["hash"].as_str().unwrap(),
        core::hex(&record.rows[1023].key[10..])
    );
    let list: serde_json::Value =
        serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{cid}?chunks=1"))?.body)?;
    assert_eq!(
        (
            list["pages"].as_u64(),
            list["chunks"].as_array().unwrap().len()
        ),
        (Some(2), 1)
    );
    assert_eq!(
        list["chunks"][0]["hash"].as_str().unwrap(),
        core::hex(&record.rows[1024].key[10..])
    );
    every_count_is_exact(&chain, "a file of 1,025 chunks");
    Ok(())
}

/// Empty folders (the profile: empty directories are included): one is
/// made, stored, named, listed, and its id is the id every IPFS tool
/// gives the empty directory.
#[psibase::test_case(packages("Ipfs"))]
fn an_empty_folder_is_a_folder_with_the_id_the_ipfs_tools_give_the_empty_directory(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    // Put as a folder of no entries: the id is the tools'.
    assert_eq!(a.putFolder(Vec::new()).get()?, EMPTY_FOLDER);
    let empty = Cid::parse(EMPTY_FOLDER).unwrap();
    assert_eq!(
        folder(&chain, &empty).map(|row| (row.entries, row.tsize)),
        Some((0, 4)),
        "its block is 4 bytes"
    );
    assert!(entries_of(&chain, &empty.digest).is_empty());
    // Made at a path, and named by a folder that is put: both are entries like any other.
    a.mkdir("/docs".into()).get()?;
    a.mkdir("/docs/none".into()).get()?;
    let x = store(&chain, alice, b"x");
    let outer = put_folder(&chain, alice, &[("nothing-here", empty), ("x.txt", x)]);
    let expected =
        core::build_folders(&[("x.txt".into(), x, 1)], &["nothing-here".into()]).unwrap();
    assert_eq!(
        outer,
        expected.last().unwrap().cid,
        "the id of the tree with its empty directory in it"
    );
    assert_ne!(
        outer,
        core::build_folders(&[("x.txt".into(), x, 1)], &[])
            .unwrap()
            .last()
            .unwrap()
            .cid,
        "and not the id of the tree without it"
    );
    a.setPath("/tree".into(), outer.to_string()).get()?;
    for path in ["/docs/none", "/tree/nothing-here"] {
        let entry = entry_at(&chain, alice, path).unwrap();
        assert_eq!(
            (entry.cid.to_string().as_str(), entry.kind, entry.tsize),
            (EMPTY_FOLDER, FOLDER, 4),
            "{path}"
        );
    }
    // Listed: a folder of no entries, by its path and by its id.
    chain.finish_block();
    for target in [
        "/@alice/docs/none".to_string(),
        "/@alice/tree/nothing-here".to_string(),
        format!("/ipfs/{EMPTY_FOLDER}"),
    ] {
        let reply = chain.get(IPFS, &target)?;
        assert_eq!(reply.status, 200, "{target}: {}", body(&reply));
        let page: serde_json::Value = serde_json::from_slice(&reply.body)?;
        assert_eq!(
            (
                page["entries"].as_array().map(Vec::len),
                page["count"].as_u64(),
                page["hasNextPage"].as_bool()
            ),
            (Some(0), Some(0), Some(false)),
            "{target}"
        );
    }
    let listed: serde_json::Value = serde_json::from_slice(&chain.get(IPFS, "/@alice/docs")?.body)?;
    assert_eq!(listed["entries"][0]["name"].as_str(), Some("none"));
    every_count_is_exact(&chain, "empty folders made, put and named");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn what_a_folder_names_is_stored_whole_whatever_is_released_around_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let big_bytes = core::pattern(3 * CHUNK + 7);
    let other_bytes: Vec<u8> = big_bytes.iter().map(|b| b ^ 0x5a).collect();

    // A tree too large to be released by the unpin itself: folders in
    // folders, 1350 small files, and two files of four chunks; bob has one
    // of those files, and one of the inner folders.
    let small: Vec<(String, Vec<u8>)> = (0..1350u32)
        .map(|i| {
            (
                format!("many/d{:02}/f{i:03}", i % 30),
                i.to_le_bytes().to_vec(),
            )
        })
        .collect();
    let mut files: Vec<(&str, &[u8])> = small
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    files.push(("many/zz-big", &big_bytes));
    // The first name of its folder: the first let go of, and so (the
    // newest is released first) the last to be released.
    files.push(("many/aa-other", &other_bytes));
    let tree = put_tree(&chain, alice, &files);
    a.setPath("/".into(), tree.to_string()).get()?;
    let (big, other) = (
        entry_at(&chain, alice, "/many/zz-big").unwrap().cid,
        entry_at(&chain, alice, "/many/aa-other").unwrap().cid,
    );
    let kept = entry_at(&chain, alice, "/many/d07").unwrap().cid;
    b.setPath("/shared".into(), big.to_string()).get()?;
    b.setPath("/d07".into(), kept.to_string()).get()?;
    assert_eq!(
        (
            node(&chain, &big).unwrap().refs,
            folder(&chain, &kept).unwrap().refs
        ),
        (2, 2)
    );
    every_count_is_exact(
        &chain,
        "a tree published, part of it named by another account",
    );

    // Unpinned: bob's file and folder are whole, at once and after every step.
    a.unpin("/many".into()).get()?;
    assert!(
        rows::<Work, WorkTable>(&chain) > 5,
        "the unpin left work waiting"
    );
    everything_named_is_whole(&chain, "after the unpin");
    // `other` is named by nothing now and waits, whole: its release has
    // not begun. Named again before its turn, it is kept.
    assert_eq!(
        (
            node(&chain, &other).unwrap().refs,
            node(&chain, &other).unwrap().releasing
        ),
        (0, false)
    );
    a.setPath("/again".into(), other.to_string()).get()?;
    assert_eq!(node(&chain, &other).unwrap().refs, 1);
    everything_named_is_whole(&chain, "taken back");

    // Released one step at a time, with other actions in between: uploads,
    // folders made and put that name what waits to be released, a copy
    // and a move in bob's files (each of which takes release steps of its own).
    let mut steps: u32 = 0;
    while a.collect(1).get()? {
        steps += 1;
        if steps < 80 || steps % 9 == 0 {
            everything_named_is_whole(&chain, &format!("step {steps}"));
        }
        match steps {
            7 | 47 | 87 => {
                store(&chain, bob, &steps.to_le_bytes());
                b.mkdir(format!("/n{steps}")).get()?;
            }
            // Files that wait to be released (or are gone) are put again, in a folder: kept, or stored anew.
            19 | 59 | 99 => {
                let again: Vec<(String, Vec<u8>)> = (0..20u32)
                    .map(|i| (format!("g{i}"), (steps + i).to_le_bytes().to_vec()))
                    .collect();
                let files: Vec<(&str, &[u8])> = again
                    .iter()
                    .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
                    .collect();
                put_tree(&chain, bob, &files);
            }
            23 => b.cp("/d07".into(), "/copy".into()).get()?,
            31 => b
                .mv("/".into(), "shared".into(), "/d07".into(), "big".into())
                .get()?,
            _ => {}
        }
        assert!(steps < 8000);
    }
    assert!(steps > 100, "{steps}");
    everything_named_is_whole(&chain, "when nothing waits");
    assert_eq!(rows::<Work, WorkTable>(&chain), 0);
    assert_eq!(node(&chain, &other).unwrap().children, 4);
    assert_eq!(node(&chain, &big).unwrap().refs, 1, "bob's");
    assert!(
        entry_at(&chain, bob, "/d07/f007").is_some()
            && entry_at(&chain, bob, "/copy/f007").is_some(),
        "bob's folders are whole"
    );
    assert_eq!(entry_at(&chain, bob, "/d07/big").unwrap().cid, big);
    every_count_is_exact(&chain, "when nothing waits");
    // Both read whole, chunk by chunk.
    for (cid, bytes) in [(&big, &big_bytes), (&other, &other_bytes)] {
        let list: serde_json::Value =
            serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{cid}?chunks=0"))?.body)?;
        let mut assembled = Vec::new();
        for c in list["chunks"].as_array().unwrap() {
            assembled.extend_from_slice(
                &chain
                    .post(
                        IPFS,
                        "/graphql",
                        HttpBody {
                            contentType: r_ipfs::CHUNK_REQUEST.into(),
                            body: c["handle"].as_str().unwrap().as_bytes().to_vec().into(),
                        },
                    )?
                    .body,
            );
        }
        assert!(&assembled == bytes, "{cid}");
    }

    // A node whose release HAS begun can be named by nothing: a path, a
    // folder and making it again are refused, until it is gone.
    let pile: Vec<(String, Vec<u8>)> = (0..405u32)
        .map(|i| (format!("f{i:03}"), (i + 1000).to_le_bytes().to_vec()))
        .collect();
    let mut files: Vec<(&str, &[u8])> = pile
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    files.push(("zz-other", &other_bytes));
    let held: Vec<String> = chain
        .open::<_, HoldTable>()
        .get_index_pk()
        .iter()
        .map(|hold: Hold| {
            Cid {
                codec: hold.codec,
                digest: hold.hash.into(),
            }
            .to_string()
        })
        .collect();
    b.unhold(held).get()?;
    while b.collect(2000).get()? {}
    every_count_is_exact(&chain, "bob let go of what he uploaded and did not use");
    let pile_id = put_tree(&chain, alice, &files);
    a.setPath("/pile".into(), pile_id.to_string()).get()?;
    a.unpin("/again".into()).get()?;
    a.unpin("/pile".into()).get()?;
    let mut steps = 0;
    while !node(&chain, &other).is_some_and(|n| n.releasing) {
        a.collect(1).get()?;
        steps += 1;
        if steps % 9 == 0 {
            everything_named_is_whole(&chain, "towards the release of the node");
        }
        assert!(steps < 4000);
    }
    everything_named_is_whole(&chain, "a node half released");
    assert!(refused(a.setPath("/late".into(), other.to_string())).contains("being released"));
    assert!(a
        .putFolder(vec![EntryIn {
            name: "late".into(),
            id: other.to_string()
        }])
        .trace
        .error_text()
        .unwrap()
        .contains("being released"));
    let (_, nodes) = core::build_tree(
        &other_bytes
            .chunks(CHUNK)
            .map(|c| (core::sha256(c), c.len() as u32))
            .collect::<Vec<_>>(),
    );
    assert!(
        refused(a.mkNode(nodes[0].digest.into(), 1, as_hashes(&nodes[0].children)))
            .contains("being released")
    );
    assert!(entry_at(&chain, alice, "/late").is_none());
    while a.collect(50).get()? {}
    assert!(node(&chain, &other).is_none());
    // Gone: it is stored again from its bytes, and named.
    put(&chain, alice, "/late", &other_bytes);
    every_count_is_exact(&chain, "stored again");
    // An id nothing names: not found. That is the only "not found" here.
    a.unpin("/late".into()).get()?;
    assert_eq!(chain.get(IPFS, &format!("/ipfs/{other}"))?.status, 404);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn an_account_changes_only_its_own_files_and_is_told_when_they_change(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    chain.finish_block();
    chain.take_events();
    put(&chain, alice, "/note.txt", b"alice's");
    chain.finish_block();
    let ui: Vec<_> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == IPFS && e.kind == event_wire::Kind::Ui as u32)
        .collect();
    assert_eq!(ui.len(), 1);
    let (audience, _) = event_wire::unpack(&ui[0].event).unwrap();
    assert_eq!(
        audience,
        event_wire::Audience::of(&[alice.value]),
        "to alice and nobody else"
    );

    // Every path is in the sender's own files: bob's actions do not reach alice's.
    let alices = root_of(&chain, alice).unwrap();
    assert!(refused(b.unpin("/note.txt".into())).contains("nothing is at that path"));
    assert!(refused(b.mv(
        "/".into(),
        "note.txt".into(),
        "/".into(),
        "taken.txt".into()
    ))
    .contains("nothing is at that path"));
    b.mkdir("/note.txt".into()).get()?;
    // Bob may name alice's whole files as his own (an id is anyone's to name), and change HIS: hers are as they were.
    b.setPath("/".into(), alices.to_string()).get()?;
    b.unpin("/note.txt".into()).get()?;
    assert_eq!(root_of(&chain, alice).unwrap(), alices);
    assert_eq!(
        (
            entry_at(&chain, alice, "/note.txt").unwrap().kind,
            chunk(&chain, b"alice's").unwrap().refs
        ),
        (FILE, 1)
    );
    assert_eq!(root_of(&chain, bob).unwrap().to_string(), EMPTY_FOLDER);
    // Nor can bob let go of what alice holds.
    let held = store(&chain, alice, b"held by alice");
    b.unhold(vec![held.to_string()]).get()?;
    assert_eq!(chunk(&chain, b"held by alice").unwrap().refs, 1);
    a.unhold(vec![held.to_string()]).get()?;
    assert!(chunk(&chain, b"held by alice").is_none());
    every_count_is_exact(&chain, "at the end");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_site_is_switched_in_one_write_and_a_reader_sees_the_old_tree_or_the_new_never_a_mix(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let v1: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>one</p>"),
        ("app.js", b"one()"),
        ("css/a.css", b"p{color:red}"),
        ("img/logo.svg", b"<svg/>"),
    ];
    let v2: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>two</p>"),
        ("app.js", b"two()"),
        ("css/a.css", b"p{color:blue}"),
        ("img/logo.svg", b"<svg/>"),
        ("new.html", b"<p>new</p>"),
    ];
    let handles = |files: &[(&str, &[u8])]| -> BTreeMap<String, String> {
        files
            .iter()
            .map(|(path, bytes)| (path.to_string(), core::handle_of(bytes).to_string()))
            .collect()
    };
    let (one, two) = (handles(&v1), handles(&v2));

    // What a reader sees of the site in one block: the version, and under
    // it every file of exactly one of the two trees.
    let seen = std::cell::RefCell::new(Vec::new());
    let look = |when: &str| {
        chain.finish_block();
        let site = r_ipfs::Wrapper::push(&chain)
            .resolve(alice, "site".into(), "".into())
            .get()
            .unwrap()
            .unwrap();
        let mut files = BTreeMap::new();
        for path in two.keys() {
            if let Some(found) = r_ipfs::Wrapper::push(&chain)
                .resolve(alice, "site".into(), path.clone())
                .get()
                .unwrap()
            {
                assert_eq!(
                    found.version, site.version,
                    "{when}: one answer, one version"
                );
                files.insert(path.clone(), found.handle);
            }
        }
        assert!(
            files == one || files == two,
            "{when}: the site is a mix of two versions: {files:?}"
        );
        seen.borrow_mut().push((site.version.clone(), files == two));
        site.version
    };

    let id1 = put_tree(&chain, alice, &v1);
    a.mkdir("/site".into()).get()?;
    a.setPath("/site".into(), id1.to_string()).get()?;
    assert_eq!(look("version one published"), id1.to_string());

    // Version two is uploaded over many transactions: every file, every
    // folder from the bottom up. The site is version one all the while.
    let mut list = Vec::new();
    for (path, bytes) in &v2 {
        let cid = store(&chain, alice, bytes);
        list.push((path.to_string(), cid, bytes.len() as u64));
        assert_eq!(look("while version two's files are sent"), id1.to_string());
    }
    let folders = core::build_folders(&list, &[]).unwrap();
    let id2 = folders.last().unwrap().cid;
    for spec in &folders {
        put_specs(&chain, alice, std::slice::from_ref(spec));
        assert_eq!(look("while version two's folders are put"), id1.to_string());
    }
    every_count_is_exact(&chain, "version two stored beside version one");
    // What the two have in common is stored once: the logo and its folder.
    assert_eq!(chunk(&chain, b"<svg/>").unwrap().refs, 1);
    let img = entry_at(&chain, alice, "/site/img").unwrap().cid;
    assert_eq!(
        folder(&chain, &img).unwrap().refs,
        2,
        "both versions name the one img folder"
    );

    // Version one is kept under another name (a copy is free), and the
    // site is switched: one action, one small row and the top folder.
    a.cp("/site".into(), "/site-v1".into()).get()?;
    assert_eq!(look("version one kept under another name"), id1.to_string());
    a.setPath("/site".into(), id2.to_string()).get()?;
    assert_eq!(look("switched"), id2.to_string());
    assert_eq!(
        seen.borrow().iter().filter(|(_, new)| *new).count(),
        1,
        "only after the switch"
    );
    // A page loaded before the switch still finds its files: by the old version's id.
    let old = chain.get(IPFS, &format!("/ipfs/{id1}/app.js"))?;
    // (Its bytes, as text: on the Files app's origin nothing is sent as a script, gofractally/psibase#2442.)
    assert_eq!(
        (old.status, body(&old).as_str(), old.contentType.as_str()),
        (200, "one()", "text/plain; charset=utf-8")
    );
    assert!(header(&old, "Cache-Control").contains("immutable"));
    let new = chain.get(IPFS, "/@alice/site/app.js")?;
    assert_eq!(
        (body(&new).as_str(), header(&new, "Cache-Control").as_str()),
        ("two()", "no-cache")
    );
    every_count_is_exact(&chain, "switched");

    // Rolled back by the same write; and forward again.
    a.setPath("/site".into(), id1.to_string()).get()?;
    assert_eq!(look("rolled back"), id1.to_string());
    assert!(
        refused(a.setPath("/site".into(), id2.to_string())).contains("not stored"),
        "version two was not kept: it was released when the site let go of it"
    );
    every_count_is_exact(&chain, "rolled back");
    // The whole of an account's files can be switched the same way.
    let whole = put_tree(&chain, alice, &[("site/index.html", b"<p>three</p>")]);
    a.setPath("/".into(), whole.to_string()).get()?;
    assert_eq!(root_of(&chain, alice), Some(whole));
    assert!(entry_at(&chain, alice, "/site-v1").is_none());
    while a.collect(2000).get()? {}
    every_count_is_exact(&chain, "the whole files switched");
    assert_eq!(
        (
            rows::<Chunk, ChunkTable>(&chain),
            rows::<Folder, FolderTable>(&chain)
        ),
        (1, 2)
    );
    Ok(())
}

/// WHO MAY READ WHAT FROM ANOTHER ORIGIN at the GET door. A file asked
/// BY ITS ID (`/ipfs/<id>`, `/ipfs/<a folder's id>/<path>`) is the same
/// bytes for ever and is whoever-asks's: its answer says any origin may
/// read it (`Access-Control-Allow-Origin: *`), so the page of another
/// network can fetch a profile or an icon it was given the id of. It says
/// so with `*` alone: never the asker's origin, never "with credentials",
/// so a browser gives a page nothing it fetched with the visitor's cookies.
/// And it stays what it was: sandboxed, its type as stated, never a page.
/// NOTHING ELSE of this door says it: a file by its name (which changes),
/// a listing, the chunk pages, a refusal. Another method is not answered
/// with the file at all.
#[psibase::test_case(packages("Ipfs"))]
fn a_file_asked_by_its_id_may_be_read_from_another_origin_and_nothing_else_of_the_get_door_may(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/site".into()).get()?;
    let page = put(&chain, alice, "/site/index.html", b"<p>hi</p>");
    chain.finish_block();
    let site = entry_at(&chain, alice, "/site").unwrap().cid;
    const ALLOW: &str = "Access-Control-Allow-Origin";
    let other = ("Origin", "https://relay.another-network.example");
    let cookie = ("Cookie", "__Host-SESSION=somebody");
    let ask = |method: &str, target: &str, headers: &[(&str, &str)]| {
        chain
            .http(&HttpRequest {
                host: "ipfs.psibase.io".into(),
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
    };

    // By its id: any origin, and only by `*`, with or without a cookie
    // sent along; still sandboxed and of the stated type.
    let by_id = format!("/ipfs/{page}");
    let under_folder = format!("/ipfs/{site}/index.html");
    for (method, target, headers, content_type) in [
        ("GET", &by_id, &[other][..], "application/octet-stream"),
        ("GET", &by_id, &[][..], "application/octet-stream"),
        (
            "GET",
            &by_id,
            &[other, cookie][..],
            "application/octet-stream",
        ),
        ("HEAD", &by_id, &[other][..], "application/octet-stream"),
        (
            "GET",
            &under_folder,
            &[other][..],
            "text/plain; charset=utf-8",
        ),
    ] {
        let reply = ask(method, target, headers);
        let said = format!("{method} {target} {headers:?}");
        assert_eq!(reply.status, 200, "{said}");
        assert_eq!(header(&reply, ALLOW), "*", "{said}");
        assert_eq!(
            header(&reply, "Access-Control-Allow-Credentials"),
            "",
            "{said}"
        );
        assert_eq!(
            (
                reply.contentType.as_str(),
                header(&reply, "Content-Security-Policy").as_str(),
                header(&reply, "X-Content-Type-Options").as_str()
            ),
            (content_type, "sandbox; default-src 'none'", "nosniff"),
            "{said}"
        );
    }
    // An id nothing is stored under: that, too, may be read (it says only
    // that the bytes of that hash are not here).
    let missing = ask(
        "GET",
        &format!("/ipfs/{}", Cid::of_chunk(b"never stored")),
        &[other],
    );
    assert_eq!(
        (missing.status, header(&missing, ALLOW).as_str()),
        (404, "*")
    );

    // Nothing else of the door: by name, a folder's listing (by id and by
    // name), the chunk pages, what is not an id.
    for (target, status) in [
        ("/@alice/site/index.html".to_string(), 200),
        ("/@alice/site".to_string(), 200),
        ("/@alice/site/nothing".to_string(), 404),
        (format!("/ipfs/{site}"), 200),
        (format!("/ipfs/{page}?chunks=0"), 200),
        ("/ipfs/nonsense".to_string(), 400),
    ] {
        for headers in [&[other][..], &[other, cookie][..]] {
            let reply = ask("GET", &target, headers);
            assert_eq!(reply.status, status, "{target}");
            assert_eq!(header(&reply, ALLOW), "", "{target} {headers:?}");
        }
    }
    // Another method at a file's address is not this door: the file is not
    // what is answered. (What is answered is the http service's own "not
    // found", which that service lets any origin read, as all of its own.)
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        let reply = ask(method, &by_id, &[other, cookie]);
        assert!(
            reply.status == 404 && !body(&reply).contains("<p>hi</p>"),
            "{method}: {} {}",
            reply.status,
            body(&reply)
        );
    }
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn the_query_service_answers_by_id_by_name_and_says_what_is_missing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.mkdir("/site".into()).get()?;
    let page = put(&chain, alice, "/site/index.html", b"<p>hi</p>");
    let big_bytes = core::pattern(CHUNK + 1);
    let big = put(&chain, alice, "/site/big.bin", &big_bytes);
    a.mkdir("/site/img".into()).get()?;
    chain.finish_block();
    let site = entry_at(&chain, alice, "/site").unwrap().cid;

    // By id: one chunk is answered whole, the id is its cache tag, and it cannot act as this app.
    let reply = chain.get(IPFS, &format!("/ipfs/{page}"))?;
    assert_eq!((reply.status, body(&reply).as_str()), (200, "<p>hi</p>"));
    assert_eq!(header(&reply, "ETag"), format!("\"{page}\""));
    assert!(header(&reply, "Cache-Control").contains("immutable"));
    assert!(header(&reply, "Content-Security-Policy").starts_with("sandbox"));
    // An id says nothing of what the bytes are: a download.
    assert_eq!(reply.contentType, "application/octet-stream");
    // By name: sent as the end of its name says, for THIS app's origin
    // (gofractally/psibase#2442): a stored page is its text here, shown
    // and not run. (The same file on the account's own site is a page:
    // tests/site.rs.)
    let reply = chain.get(IPFS, "/@alice/site/index.html")?;
    assert_eq!(
        (
            reply.status,
            reply.contentType.as_str(),
            body(&reply).as_str()
        ),
        (200, "text/plain; charset=utf-8", "<p>hi</p>")
    );
    assert_eq!(header(&reply, "ETag"), format!("\"{page}\""));
    assert_eq!(
        (
            header(&reply, "Content-Security-Policy").as_str(),
            header(&reply, "X-Content-Type-Options").as_str()
        ),
        ("sandbox; default-src 'none'", "nosniff")
    );
    // By a folder's id and a path under it.
    let reply = chain.get(IPFS, &format!("/ipfs/{site}/index.html"))?;
    assert_eq!(
        (
            reply.status,
            reply.contentType.as_str(),
            body(&reply).as_str()
        ),
        (200, "text/plain; charset=utf-8", "<p>hi</p>")
    );
    // Source is text, a picture is a picture, and a name that says nothing is a download: in any folder.
    a.mkdir("/sites".into()).get()?;
    put(&chain, alice, "/sites/hello.cpp", b"int main() {}");
    put(&chain, alice, "/sites/dot.png", b"not really a picture");
    put(&chain, alice, "/sites/blob.xyz", b"\x00\x01");
    chain.finish_block();
    for (name, kind) in [
        ("hello.cpp", "text/plain; charset=utf-8"),
        ("dot.png", "image/png"),
        ("blob.xyz", "application/octet-stream"),
    ] {
        let reply = chain.get(IPFS, &format!("/@alice/sites/{name}"))?;
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, kind),
            "{name}"
        );
        assert_eq!(
            (
                header(&reply, "Content-Security-Policy").as_str(),
                header(&reply, "X-Content-Type-Options").as_str()
            ),
            ("sandbox; default-src 'none'", "nosniff"),
            "{name}"
        );
    }
    // A path that names nothing: 404 for a request; for a page load, the Files page (this app's own site: tests/site.rs), which says so.
    assert_eq!(chain.get(IPFS, "/@alice/sites/nope.cpp")?.status, 404);
    assert_eq!(
        chain.get(IPFS, &format!("/ipfs/{site}/nothing"))?.status,
        404
    );
    assert_eq!(
        chain.get(IPFS, &format!("/ipfs/{page}/index.html"))?.status,
        404
    );

    // More than one chunk: the reply names the rows of its chunks, which the node sends as the body
    // (a_file_of_more_than_one_chunk_is_answered_with_the_rows_of_its_chunks_in_order has the whole of it).
    for target in [
        format!("/ipfs/{big}"),
        "/@alice/site/big.bin".to_string(),
        format!("/ipfs/{site}/big.bin"),
    ] {
        let reply = chain.get(IPFS, &target)?;
        assert_eq!(
            rows_of(&chain, &reply, &big_bytes, &target).rows.len(),
            2,
            "{target}"
        );
        assert_eq!(header(&reply, "ETag"), format!("\"{big}\""), "{target}");
    }
    // Its chunks are listed too, for a client that checks each as it comes.
    let list: serde_json::Value =
        serde_json::from_slice(&chain.get(IPFS, &format!("/ipfs/{big}?chunks=0"))?.body)?;
    assert_eq!(
        (
            list["size"].as_u64(),
            list["pages"].as_u64(),
            list["chunks"].as_array().unwrap().len()
        ),
        (Some(CHUNK as u64 + 1), Some(1), 2)
    );
    // The chunks, fetched one by one as a client does, are the file.
    let mut assembled = Vec::new();
    for c in list["chunks"].as_array().unwrap() {
        let reply = chain.post(
            IPFS,
            "/graphql",
            HttpBody {
                contentType: r_ipfs::CHUNK_REQUEST.into(),
                body: c["handle"].as_str().unwrap().as_bytes().to_vec().into(),
            },
        )?;
        assert_eq!(reply.status, 200);
        assert_eq!(
            core::hex(&core::sha256(&reply.body)),
            c["hash"].as_str().unwrap()
        );
        assembled.extend_from_slice(&reply.body);
    }
    assert_eq!(assembled, big_bytes);

    // Not found is an ordinary, typed answer.
    for target in [
        "/@alice/site/nothing.html",
        "/@alice/nowhere/x",
        "/@alice/site/index.html/x",
        "/@carol/",
        &format!("/ipfs/{}", Cid::of_chunk(b"never stored")),
    ] {
        let reply = chain.get(IPFS, target)?;
        assert_eq!(
            (reply.status, body(&reply).as_str()),
            (404, r#"{"error":"not-found"}"#),
            "{target}"
        );
    }
    assert_eq!(chain.get(IPFS, "/ipfs/nonsense")?.status, 400);

    // A folder's listing, a page at a time, in the order of the names; with the folder's id.
    let listing: serde_json::Value =
        serde_json::from_slice(&chain.get(IPFS, "/@alice/site?first=2")?.body)?;
    let names: Vec<&str> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        (
            names,
            listing["hasNextPage"].as_bool(),
            listing["endCursor"].as_str(),
            listing["count"].as_u64()
        ),
        (vec!["big.bin", "img"], Some(true), Some("img"), Some(3))
    );
    assert_eq!(
        (
            listing["id"].as_str(),
            listing["entries"][0]["size"].as_u64()
        ),
        (Some(site.to_string().as_str()), Some(CHUNK as u64 + 1))
    );
    assert_eq!(
        (
            listing["entries"][1]["kind"].as_str(),
            listing["entries"][1]["handle"].as_str()
        ),
        (Some("folder"), Some(EMPTY_FOLDER))
    );
    let rest: serde_json::Value = chain.graphql(IPFS, r#"query { folder(account: "alice", path: "/site", first: 2, after: "img") { id count hasNextPage entries { name kind size contentType handle } } }"#)?;
    let entry = &rest["data"]["folder"]["entries"][0];
    assert_eq!(
        (
            entry["name"].as_str(),
            entry["kind"].as_str(),
            entry["size"].as_u64(),
            entry["contentType"].as_str()
        ),
        (Some("index.html"), Some("file"), Some(9), Some("text/html"))
    );
    assert_eq!(entry["handle"], page.to_string());
    assert_eq!(
        (
            rest["data"]["folder"]["hasNextPage"].as_bool(),
            rest["data"]["folder"]["id"].as_str()
        ),
        (Some(false), Some(site.to_string().as_str()))
    );
    // `after` a name that is not there starts at the next one.
    let from: serde_json::Value = chain.graphql(
        IPFS,
        r#"query { folder(account: "alice", path: "/site", after: "c") { entries { name } } }"#,
    )?;
    assert_eq!(from["data"]["folder"]["entries"][0]["name"], "img");
    let none: serde_json::Value = chain.graphql(
        IPFS,
        r#"query { folder(account: "alice", path: "/nothing") { id } }"#,
    )?;
    assert!(none["data"]["folder"].is_null());

    // Which of these do you have, and what an entry for each would say.
    let never = Cid::of_chunk(b"never stored");
    let have: serde_json::Value = chain.graphql(IPFS, &format!(r#"query {{ have(handles: ["{page}", "{never}", "{big}", "junk", "{site}"]) stat(handles: ["{big}", "{site}", "{never}"]) {{ stored kind size tsize }} }}"#))?;
    assert_eq!(
        have["data"]["have"],
        serde_json::json!([true, false, true, false, true])
    );
    let stat = &have["data"]["stat"];
    assert_eq!(
        (
            stat[0]["kind"].as_str(),
            stat[0]["size"].as_u64(),
            stat[0]["tsize"].as_u64()
        ),
        (
            Some("file"),
            Some(CHUNK as u64 + 1),
            Some(node(&chain, &big).unwrap().tsize)
        )
    );
    assert_eq!(
        (
            stat[1]["kind"].as_str(),
            stat[1]["tsize"].as_u64(),
            stat[2]["stored"].as_bool()
        ),
        (
            Some("folder"),
            Some(folder(&chain, &site).unwrap().tsize),
            Some(false)
        )
    );

    // The call the site server will make: (account, folder, path). Its
    // answer says which version of the folder it is of: the folder's id.
    let found = r_ipfs::Wrapper::push(&chain)
        .resolve(alice, "site".into(), "/index.html".into())
        .get()?
        .unwrap();
    assert_eq!(
        (
            found.kind.as_str(),
            found.handle.clone(),
            found.size,
            found.content_type.as_str(),
            found.single_chunk
        ),
        ("file", page.to_string(), 9, "text/html", true)
    );
    assert_eq!(
        (found.version.clone(), found.root.clone()),
        (
            site.to_string(),
            root_of(&chain, alice).unwrap().to_string()
        )
    );
    assert!(r_ipfs::Wrapper::push(&chain)
        .resolve(alice, "site".into(), "/missing".into())
        .get()?
        .is_none());
    assert!(
        r_ipfs::Wrapper::push(&chain)
            .resolve(alice, "site/index.html".into(), "".into())
            .get()?
            .is_none(),
        "a file is not a folder to resolve under"
    );
    assert_eq!(
        r_ipfs::Wrapper::push(&chain)
            .resolve(alice, "site".into(), "img".into())
            .get()?
            .unwrap()
            .kind,
        "folder"
    );
    let whole_site = r_ipfs::Wrapper::push(&chain)
        .resolve(alice, "site".into(), "".into())
        .get()?
        .unwrap();
    assert_eq!(
        (
            whole_site.kind.as_str(),
            whole_site.handle.as_str(),
            whole_site.version.as_str()
        ),
        (
            "folder",
            site.to_string().as_str(),
            site.to_string().as_str()
        )
    );
    let top = r_ipfs::Wrapper::push(&chain)
        .resolve(alice, "".into(), "".into())
        .get()?
        .unwrap();
    assert_eq!(
        (top.kind.as_str(), top.handle.clone(), top.version.clone()),
        ("folder", top.root.clone(), top.root.clone())
    );
    put(&chain, alice, "/site/img/dot.gif", b"GIF");
    let after = r_ipfs::Wrapper::push(&chain)
        .resolve(alice, "site".into(), "/index.html".into())
        .get()?
        .unwrap();
    assert_eq!(after.handle, found.handle);
    assert_ne!(
        after.version, found.version,
        "a file changed two folders down: another version of the site"
    );
    assert_eq!(
        after.version,
        entry_at(&chain, alice, "/site").unwrap().cid.to_string()
    );

    // What an unpin would release: the file's rows as the node counts
    // them (gofractally/psibase#2509) and the entry. A chunk of 1 MiB:
    // 42 + CHUNK bytes are 136 more, and its row of 85 is 125. A chunk of
    // one byte: 43 are 62, and 125. The node of two links: 106 are 161,
    // and its row of 101 is 152. The entry "big.bin": 7 + 54. Nothing,
    // where the folder that names it is named elsewhere too.
    let estimate: serde_json::Value = chain.graphql(IPFS, r#"query { unpinEstimate(account: "alice", path: "/site/big.bin") { bytes complete billed } price(bytes: 1000) { billed cost } }"#)?;
    let bytes = estimate["data"]["unpinEstimate"]["bytes"].as_u64().unwrap();
    assert_eq!(
        bytes,
        (CHUNK as u64 + 42 + 136 + 125) + (62 + 125) + (161 + 152) + 61,
        "{bytes}"
    );
    assert_eq!(estimate["data"]["unpinEstimate"]["complete"], true);
    assert_eq!(
        estimate["data"]["price"]["billed"], false,
        "this test chain does not bill"
    );
    let whole: serde_json::Value = chain.graphql(
        IPFS,
        r#"query { unpinEstimate(account: "alice", path: "/site") { bytes } }"#,
    )?;
    assert!(whole["data"]["unpinEstimate"]["bytes"].as_u64().unwrap() > bytes);
    a.cp("/site".into(), "/kept".into()).get()?;
    let shared: serde_json::Value = chain.graphql(
        IPFS,
        r#"query { unpinEstimate(account: "alice", path: "/site/big.bin") { bytes } }"#,
    )?;
    assert_eq!(
        shared["data"]["unpinEstimate"]["bytes"], 0,
        "the site folder has another name: it stays as it is"
    );
    let none: serde_json::Value = chain.graphql(
        IPFS,
        r#"query { unpinEstimate(account: "alice", path: "/site/none") { bytes } }"#,
    )?;
    assert!(none["data"]["unpinEstimate"].is_null());
    Ok(())
}

/// An account's website served from a folder of its files (SITES.md).
/// A SERVICE THAT KEEPS A FILE'S HANDLE ASKS ITS SIZE BY THE HANDLE, IN A
/// TRANSACTION (`ipfs+1`'s action `fileSize`): the stored bytes of a file
/// the store has, on either tier; none for an id nothing is stored
/// under, for a folder's id, for bytes that are no content id, and for a
/// file once nobody holds it.
#[psibase::test_case(packages("Ipfs"))]
fn a_files_size_is_answered_by_its_handle_inside_a_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    // (`push`: the call is an action of a transaction, not a query.)
    let size = |handle: [u8; 36]| {
        r_ipfs::Wrapper::push(&chain)
            .fileSize(handle)
            .get()
            .unwrap()
    };
    let small = core::handle_of(b"nine byte");
    assert_eq!(size(small.to_bytes()), None, "nothing is stored yet");
    assert_eq!(store(&chain, alice, b"nine byte"), small);
    assert_eq!(size(small.to_bytes()), Some(9));

    // A replicated file of two chunks: its rows of sizes are on every
    // node, so a transaction is answered though it cannot read the bytes.
    let wasm = core::pattern(CHUNK + 300);
    let large = store_in(&chain, bob, &wasm, core::REPLICATED);
    assert!(!large.is_raw());
    assert_eq!(size(large.to_bytes()), Some(CHUNK as u64 + 300));
    let tail = Cid::raw(core::sha256(&wasm[CHUNK..]));
    assert_eq!(size(tail.to_bytes()), Some(300), "a chunk of it is a file");

    // A folder is not a file; its id is answered none.
    let folder_id = put_folder(&chain, alice, &[("a.txt", small)]);
    assert!(folder(&chain, &folder_id).is_some());
    assert_eq!(size(folder_id.to_bytes()), None);

    // The same hash under the other codec names nothing; bytes that are
    // no content id name nothing.
    assert_eq!(size(Cid::node(small.digest).to_bytes()), None);
    let mut wrong = small.to_bytes();
    wrong[0] = 0;
    assert_eq!(size(wrong), None);
    assert_eq!(size([0; 36]), None);

    // Released by its only holder: not stored any more.
    Wrapper::push_from(&chain, bob)
        .unhold(vec![large.to_string()])
        .get()?;
    assert_eq!(size(large.to_bytes()), None);
    assert_eq!(size(small.to_bytes()), Some(9), "the folder names it still");
    Ok(())
}

mod apps;
mod compressed;
mod deploy;
mod format_row;
mod install;
mod published;
mod put_stat;
mod site;
mod site_changed;
mod store_listings;
mod write_if;
