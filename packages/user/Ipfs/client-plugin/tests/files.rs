//! The file store's client plugin with a host that is played here: the
//! plugin's tables, and a store that answers what the query service
//! answers and takes the transactions the plugin submits. No node and no
//! broker.
//!
//! An upload of a file of 6 chunks is sent in transactions of at most 2,
//! fails in the middle, and is continued without sending again what was
//! stored; its handle is the content id the IPFS tools compute. A
//! download is checked against its handle. Not found is an ordinary answer.
//! A whole tree is published by sending each of its folders once, from
//! the bottom up, and putting its top at a path in the last action.

use ipfs_client_plugin::__dispatcher as plugin;
use ipfs_client_plugin::api::{state, Cost, Download, Entry, Opened, TreeFile, Upload, Wanted};
use ipfs_core::{self as core, Cid, Digest, CHUNK};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{account, method, AccountNumber, Connection, MethodNumber, Page};
use std::collections::BTreeMap;

/// What an action is called: the service the plugin names for it (none:
/// the file store's own) and its method.
type Called = (Option<AccountNumber>, MethodNumber);

// The file store's own actions.
const PUT_CHUNKS: Called = (None, method!("putChunks"));
const MK_NODE: Called = (None, method!("mkNode"));
const SET_PATH: Called = (None, method!("setPath"));
const FOLLOW_ENTRY: Called = (None, method!("followEntry"));
const PUT_FOLDER: Called = (None, method!("putFolder"));
const CP: Called = (None, method!("cp"));
const MKDIR: Called = (None, method!("mkdir"));
const MV: Called = (None, method!("mv"));
const UNPIN: Called = (None, method!("unpin"));
const UNHOLD: Called = (None, method!("unhold"));
/// setcode's action, which the Accounts app's plugin adds as its front.
const SET_ENTRY: Called = (Some(account!("setcode")), method!("setEntry"));

/// The id this host states of its `n`-th transaction.
fn tx_id(n: usize) -> [u8; 32] {
    [n as u8; 32]
}

const VIEW: &str = "ipfs/view";
const EMPTY_FOLDER: &str = "bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354";
/// vectors/vectors.json: 5 MiB and a byte of the pattern, 6 chunks.
const FILE_SIZE: usize = 5 * CHUNK + 1;
const FILE_ID: &str = "bafybeidxyp5rabiw4wmk6oz7tdprglbfkvpwbw3toyccyns5n2ohbihyf4";

struct Host {
    store: Store,
    /// The file store: chunks by hash, nodes (their children), and the top
    /// folder of ONE account: who is signed in, or alice where nobody is.
    /// The account's number: the store finds an account by its number,
    /// whichever text of it a query names (its name, or `#...`).
    owner: u64,
    chunks: BTreeMap<Digest, Vec<u8>>,
    nodes: BTreeMap<Digest, Vec<Digest>>,
    files: BTreeMap<String, (String, u64)>,
    /// The files (by path) whose stored bytes are compressed: put as `<path>.br`.
    encoded: std::collections::BTreeSet<String>,
    folders: Vec<String>,
    /// The folders that were put: their entries, by the digest of their id.
    put_folders: BTreeMap<Digest, Vec<(String, Cid)>>,
    /// How many entries each `putFolder` carried.
    folder_puts: Vec<usize>,
    /// Every transaction the plugin had the host submit: what its actions are called.
    submitted: Vec<Vec<Called>>,
    /// The chunks whose bytes are replicated, not objective.
    replicated: std::collections::BTreeSet<Digest>,
    /// How many chunks each `putChunks` carried.
    put: Vec<usize>,
    /// This many more transactions are applied; the one after fails.
    fail_after: Option<usize>,
    /// A chunk the store sends with one byte changed.
    corrupt: Option<Digest>,
    block: u32,
    next: u64,
    /// The host's file services (`host.pick_files` and the rest), played.
    device: Device,
    /// The plugin's subscriptions (their requests), oldest first.
    subscriptions: Vec<u64>,
    /// How many times the plugin asked the node for a folder's entries.
    folder_reads: usize,
    /// The folders `setPath` put at a path: the id at each.
    placed: BTreeMap<String, String>,
    /// The account's code entry of pages (the hash it names), and the
    /// folder the store holds as its published pages.
    entry: Option<Digest>,
    published: Option<Digest>,
    /// How many times the plugin asked what the site is kept and shown as.
    site_reads: usize,
    /// The transactions the plugin opened and has not sent: their actions.
    open: BTreeMap<u64, Vec<psibase_client_plugin::host::Action>>,
    /// How many it opened, and how many of them it dropped.
    opened: usize,
    dropped: usize,
    /// What the Accounts app's plugin does when it is asked to add an
    /// account's entry: none, it adds the action; or it fails with these words.
    accounts_fails: Option<String>,
    /// What it was asked, and how many transactions the plugin had open
    /// each time.
    entry_asks: Vec<accounts_client_api::api::args::set_entry>,
    open_when_asked: Vec<usize>,
    /// The person is being asked (the host put the Accounts app's question
    /// over the page): a request to Accounts is held, not answered ...
    accounts_holds: bool,
    /// ... and this is the request that is held.
    held: Option<u64>,
}

/// The files of the device as the host has them: what the user would
/// choose, by the handle the host gives for each; what the plugin read;
/// and the file it was told to keep.
#[derive(Default)]
struct Device {
    /// By handle: the path as it was chosen (`site/css/a.css`), and the bytes.
    files: BTreeMap<u64, (String, Vec<u8>)>,
    /// What the user chooses when next asked (none: nothing).
    pick: Option<Vec<u64>>,
    /// What the plugin asked could be chosen, each time.
    asked: Vec<psibase_client_plugin::host::PickOptions>,
    /// Every read: the handle, the offset, how many bytes were asked for.
    reads: Vec<(u64, u64, u32)>,
    /// Where the user says a file is kept when next asked (none: nowhere).
    keep_as: Option<String>,
    /// The file being kept (its handle is 900), and whether it was finished.
    kept: Vec<u8>,
    writes: Vec<usize>,
    finished: bool,
    /// The events the plugin emitted to its views: their names and bodies.
    events: Vec<(String, Vec<u8>)>,
}

const REFUSED: &str = "that is not a file you chose for this app";

fn text(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

/// The value of `name: "..."` in a query's text.
fn arg(query: &str, name: &str) -> String {
    let at = query
        .find(&format!("{name}: \""))
        .map(|i| i + name.len() + 3)
        .unwrap();
    query[at..].split('"').next().unwrap().to_string()
}

/// An account's number.
fn number(name: &str) -> u64 {
    psibase::AccountNumber::from_exact(name).unwrap().value
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            owner: number(if user.is_empty() { "alice" } else { user }),
            store: Store::default(),
            chunks: BTreeMap::new(),
            nodes: BTreeMap::new(),
            files: BTreeMap::new(),
            encoded: Default::default(),
            put_folders: BTreeMap::new(),
            folder_puts: Vec::new(),
            replicated: Default::default(),
            folders: vec!["/".into()],
            submitted: Vec::new(),
            put: Vec::new(),
            fail_after: None,
            corrupt: None,
            block: 40,
            next: 10,
            device: Device::default(),
            subscriptions: Vec::new(),
            folder_reads: 0,
            placed: BTreeMap::new(),
            entry: None,
            published: None,
            site_reads: 0,
            open: BTreeMap::new(),
            opened: 0,
            dropped: 0,
            accounts_fails: None,
            entry_asks: Vec::new(),
            open_when_asked: Vec::new(),
            accounts_holds: false,
            held: None,
        };
        broker::login(plugin, user, "ipfs", "c0ffee");
        host.serve(None);
        host
    }

    fn has(&self, cid: &Cid) -> bool {
        if cid.is_raw() {
            self.chunks.contains_key(&cid.digest)
        } else {
            self.nodes.contains_key(&cid.digest) || self.put_folders.contains_key(&cid.digest)
        }
    }

    /// A stored file's bytes, and what a folder's entry says of it (`Tsize`).
    fn sizes(&self, cid: &Cid) -> (u64, u64) {
        if cid.is_raw() {
            let size = self.chunks[&cid.digest].len() as u64;
            return (size, size);
        }
        let chunks: Vec<(Digest, u32)> = self.nodes[&cid.digest]
            .iter()
            .map(|c| (*c, self.chunks[c].len() as u32))
            .collect();
        (
            chunks.iter().map(|(_, n)| *n as u64).sum(),
            core::file_link(&chunks).1,
        )
    }

    /// What a link to a stored file or folder says.
    fn entry(&self, name: &str, cid: &Cid) -> core::Entry {
        match self.put_folders.get(&cid.digest) {
            Some(entries) => {
                let list: Vec<core::Entry> = entries
                    .iter()
                    .map(|(name, cid)| self.entry(name, cid))
                    .collect();
                core::Entry::of_link(name, *cid, core::folder_id(&list).1, core::FOLDER)
            }
            // (As the service reads a name it is given: `app.js.br` is `app.js`, compressed.)
            None => core::Entry::of_link(name, *cid, self.sizes(cid).1, core::FILE),
        }
    }

    /// Puts a stored file or folder at a path, in place of what is there.
    fn place(&mut self, path: &str, cid: &Cid) {
        // The service's one rule: a FILE put as `<name>.br` is `<name>`, stored compressed.
        let compressed = !self.put_folders.contains_key(&cid.digest) && path.ends_with(".br");
        let path = if compressed {
            &path[..path.len() - 3]
        } else {
            path
        };
        self.encoded.remove(path);
        if compressed {
            self.encoded.insert(path.to_string());
        }
        let under = format!("{}/", path.trim_end_matches('/'));
        self.files
            .retain(|file, _| file != path && !file.starts_with(&under));
        self.folders
            .retain(|folder| folder == "/" || (folder != path && !folder.starts_with(&under)));
        match self.put_folders.get(&cid.digest).cloned() {
            Some(entries) => {
                if path != "/" {
                    self.folders.push(path.to_string());
                }
                for (name, child) in entries {
                    self.place(&format!("{under}{name}"), &child);
                }
            }
            None => {
                self.files
                    .insert(path.to_string(), (cid.to_string(), self.sizes(cid).0));
            }
        }
    }

    fn query(&self, query: &str) -> String {
        let data = if query.contains("siteShown(") {
            // The pql door's two answers in one: what is at `/site` of the
            // account's files, and what its address is served from by the
            // one rule (the entry, and what the store holds as published).
            let account = arg(query, "account");
            assert_eq!(
                query,
                format!(
                    "query {{ ids(places: [{{account: {a}, path: \"/site\"}}]) siteShown(account: {a}) }}",
                    a = text(&account)
                ),
                "the question the door's schema is held to (query-service/src/apps.rs)"
            );
            let own =
                psibase::AccountNumber::from_exact(&account).map_or(0, |a| a.value) == self.owner;
            let kept = match self.placed.get("/site") {
                Some(id) if own => text(id),
                None if own && self.folders.iter().any(|f| f == "/site") => text(EMPTY_FOLDER),
                _ => "null".to_string(),
            };
            let shown = match (self.entry, self.published) {
                (Some(named), Some(held)) if own && named == held => {
                    text(&Cid::node(named).to_string())
                }
                _ => "null".to_string(),
            };
            format!(r#"{{"ids":[{kept}],"siteShown":{shown}}}"#)
        } else if query.contains("tiers(") {
            let list = query.split('[').nth(1).unwrap().split(']').next().unwrap();
            let tiers: Vec<i32> = list
                .split(',')
                .filter(|h| !h.trim().is_empty())
                .map(|h| {
                    let cid = Cid::parse(h.trim().trim_matches('"')).unwrap();
                    if !self.has(&cid) {
                        -1
                    } else if self.replicated.contains(&cid.digest) {
                        1
                    } else {
                        0
                    }
                })
                .collect();
            format!(r#"{{"tiers":{}}}"#, serde_json::to_string(&tiers).unwrap())
        } else if query.contains("folder(") {
            let path = arg(query, "path");
            if psibase::AccountNumber::from_exact(&arg(query, "account")).map_or(0, |a| a.value)
                != self.owner
                || !self.folders.contains(&path)
            {
                r#"{"folder":null}"#.to_string()
            } else {
                let prefix = if path == "/" {
                    "/".to_string()
                } else {
                    format!("{path}/")
                };
                let mut entries: Vec<String> = Vec::new();
                for (file, (handle, size)) in &self.files {
                    if let Some(name) = file
                        .strip_prefix(&prefix)
                        .filter(|name| !name.contains('/'))
                    {
                        let encoding = if self.encoded.contains(file) {
                            "br"
                        } else {
                            ""
                        };
                        entries.push(format!(r#"{{"name":{},"kind":"file","size":{size},"contentType":{},"handle":{},"encoding":"{encoding}"}}"#, text(name), text(core::content_type_of(name)), text(handle)));
                    }
                }
                for folder in &self.folders {
                    if let Some(name) = folder
                        .strip_prefix(&prefix)
                        .filter(|name| !name.is_empty() && !name.contains('/'))
                    {
                        entries.push(format!(r#"{{"name":{},"kind":"folder","size":0,"contentType":"","handle":"{EMPTY_FOLDER}","encoding":""}}"#, text(name)));
                    }
                }
                format!(
                    r#"{{"folder":{{"id":"{EMPTY_FOLDER}","hasNextPage":false,"endCursor":"","entries":[{}]}}}}"#,
                    entries.join(",")
                )
            }
        } else if query.contains("chunks(") {
            let cid = Cid::parse(&arg(query, "handle")).unwrap();
            let list: Option<Vec<Digest>> = if cid.is_raw() {
                self.chunks
                    .contains_key(&cid.digest)
                    .then(|| vec![cid.digest])
            } else {
                self.nodes.get(&cid.digest).cloned()
            };
            match list {
                None => r#"{"chunks":null}"#.to_string(),
                Some(list) => {
                    let size: usize = list.iter().map(|h| self.chunks[h].len()).sum();
                    let rows: Vec<String> = list
                        .iter()
                        .map(|h| {
                            format!(
                                r#"{{"hash":"{}","size":{}}}"#,
                                core::hex(h),
                                self.chunks[h].len()
                            )
                        })
                        .collect();
                    format!(
                        r#"{{"chunks":{{"size":{size},"pages":1,"chunks":[{}]}}}}"#,
                        rows.join(",")
                    )
                }
            }
        } else if query.contains("resolve(") {
            let path = arg(query, "path");
            match self.files.get(&path) {
                Some((handle, _)) => format!(
                    r#"{{"resolve":{{"kind":"file","handle":{},"contentType":{},"encoding":"{}"}}}}"#,
                    text(handle),
                    text(core::content_type_of(&path)),
                    if self.encoded.contains(&path) {
                        "br"
                    } else {
                        ""
                    }
                ),
                None => r#"{"resolve":null}"#.to_string(),
            }
        } else if query.contains("stat(") {
            let list = query.split('[').nth(1).unwrap().split(']').next().unwrap();
            let rows: Vec<String> = list
                .split(',')
                .filter(|h| !h.trim().is_empty())
                .map(|h| {
                    let cid = Cid::parse(h.trim().trim_matches('"')).unwrap();
                    if !self.has(&cid) {
                        r#"{"stored":false,"kind":"","tsize":0}"#.to_string()
                    } else {
                        let entry = self.entry("", &cid);
                        format!(
                            r#"{{"stored":true,"kind":"{}","tsize":{}}}"#,
                            if entry.kind == core::FOLDER {
                                "folder"
                            } else {
                                "file"
                            },
                            entry.tsize
                        )
                    }
                })
                .collect();
            format!(r#"{{"stat":[{}]}}"#, rows.join(","))
        } else if query.contains("uploadPrice(") {
            let number = |name: &str| -> u64 {
                query
                    .split(name)
                    .nth(1)
                    .unwrap()
                    .split([',', ')'])
                    .next()
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap()
            };
            format!(
                r#"{{"uploadPrice":{{"billed":true,"cost":"{}"}}}}"#,
                number("kept: ") * 3 + number("held: ")
            )
        } else if query.contains("unpinEstimate(") {
            match self.files.get(&arg(query, "path")) {
                Some((_, size)) => format!(
                    r#"{{"unpinEstimate":{{"bytes":{size},"complete":true,"billed":true,"refund":"{}"}}}}"#,
                    size * 2
                ),
                None => r#"{"unpinEstimate":null}"#.to_string(),
            }
        } else {
            panic!("the plugin asked {query}")
        };
        format!(r#"{{"data":{data}}}"#)
    }

    /// Applies a transaction as the service would. An error: the chain's refusal.
    fn apply(&mut self, actions: &[psibase_client_plugin::host::Action]) -> Result<(), String> {
        self.submitted
            .push(actions.iter().map(|a| (a.service, a.method)).collect());
        if let Some(left) = self.fail_after.as_mut() {
            if *left == 0 {
                self.fail_after = None;
                return Err("chain: the connection to the node was lost".to_string());
            }
            *left -= 1;
        }
        for action in actions {
            match (action.service, action.method) {
                PUT_CHUNKS => {
                    let (chunks, tier): (Vec<ipfs::ChunkIn>, u8) =
                        psio::from_pssz(&action.data).unwrap();
                    assert!(chunks.len() <= 2, "at most 2 chunks in a transaction");
                    self.put.push(chunks.len());
                    for chunk in chunks {
                        assert_eq!(core::sha256(&chunk.data), chunk.hash);
                        if tier == 1 && !self.chunks.contains_key(&*chunk.hash) {
                            self.replicated.insert(chunk.hash.into());
                        } else if tier == 0 {
                            self.replicated.remove(&*chunk.hash);
                        }
                        self.chunks.insert(chunk.hash.into(), chunk.data);
                    }
                }
                MK_NODE => {
                    let (hash, depth, children): ([u8; 32], u8, Vec<[u8; 32]>) =
                        psio::from_pssz(&action.data).unwrap();
                    assert_eq!(depth, 1);
                    assert!(
                        children.iter().all(|c| self.chunks.contains_key(c)),
                        "a node's children are stored first"
                    );
                    self.nodes.insert(hash, children);
                }
                SET_PATH => {
                    let (path, id): (String, String) = psio::from_pssz(&action.data).unwrap();
                    let cid = Cid::parse(&id).unwrap();
                    if !self.has(&cid) {
                        return Err("chain: that is not stored".to_string());
                    }
                    self.place(&path, &cid);
                    self.placed.remove(&path);
                    if self.put_folders.contains_key(&cid.digest) {
                        self.placed.insert(path, id);
                    }
                }
                // (Added by the Accounts app's plugin, played in `serve`:
                // setcode's action, here with the hash as its data.)
                SET_ENTRY => {
                    let hash: Digest = action.data.clone().try_into().unwrap();
                    self.entry = (hash != [0; 32]).then_some(hash);
                }
                FOLLOW_ENTRY => {
                    let (account,): (psibase::AccountNumber,) =
                        psio::from_pssz(&action.data).unwrap();
                    assert_eq!(account.value, self.owner);
                    if self
                        .entry
                        .is_some_and(|named| !self.put_folders.contains_key(&named))
                    {
                        return Err(
                            "chain: the file store does not hold the folder this account's entry names"
                                .to_string(),
                        );
                    }
                    self.published = self.entry;
                }
                PUT_FOLDER => {
                    let (entries,): (Vec<ipfs::EntryIn>,) = psio::from_pssz(&action.data).unwrap();
                    self.folder_puts.push(entries.len());
                    let mut list = Vec::new();
                    for entry in &entries {
                        let cid = Cid::parse(&entry.id).unwrap();
                        assert!(
                            self.has(&cid),
                            "a folder is put when everything it names is stored"
                        );
                        list.push(self.entry(&entry.name, &cid));
                    }
                    core::sort_entries(&mut list);
                    assert!(core::folder_fault(&list).is_none());
                    self.put_folders.insert(
                        core::folder_id(&list).0.digest,
                        list.iter()
                            .map(|e| (e.link_name().into_owned(), e.cid))
                            .collect(),
                    );
                }
                CP => {
                    let (from, to): (String, String) = psio::from_pssz(&action.data).unwrap();
                    let Some(file) = self.files.get(&from).cloned() else {
                        return Err("chain: nothing is at that path".to_string());
                    };
                    self.files.insert(to, file);
                }
                MKDIR => {
                    let (path,): (String,) = psio::from_pssz(&action.data).unwrap();
                    self.folders.push(path);
                }
                MV => {
                    let (from_folder, from_name, to_folder, to_name): (
                        String,
                        String,
                        String,
                        String,
                    ) = psio::from_pssz(&action.data).unwrap();
                    let join = |folder: &str, name: &str| {
                        format!("{}/{name}", folder.trim_end_matches('/'))
                    };
                    let Some(file) = self.files.remove(&join(&from_folder, &from_name)) else {
                        return Err("chain: nothing is at that path".to_string());
                    };
                    if self.encoded.remove(&join(&from_folder, &from_name)) {
                        self.encoded.insert(join(&to_folder, &to_name));
                    }
                    self.files.insert(join(&to_folder, &to_name), file);
                }
                UNPIN => {
                    let (path,): (String,) = psio::from_pssz(&action.data).unwrap();
                    if self.files.remove(&path).is_none() {
                        return Err("chain: nothing is at that path".to_string());
                    }
                }
                UNHOLD => {}
                (service, method) => panic!("the plugin submitted {method} of {service:?}"),
            }
        }
        self.block += 1;
        Ok(())
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to == psibase_client_plugin::envelope::VIEWS {
                    self.device
                        .events
                        .push((envelope.method.clone(), envelope.body.clone()));
                }
                // The Accounts app's plugin, through the broker: asked to
                // add an account's code entry to the transaction of the
                // plugin that asks.
                if envelope.to == "accounts"
                    && envelope.in_reply_to.is_none()
                    && envelope.request != 0
                {
                    assert_eq!(envelope.method, "set_entry");
                    self.entry_asks
                        .push(psio::from_pssz(&envelope.body).unwrap());
                    self.open_when_asked.push(self.open.len());
                    if self.accounts_holds {
                        assert!(
                            self.held.replace(envelope.request).is_none(),
                            "one question at a time"
                        );
                    } else {
                        self.accounts_replies(envelope.request);
                    }
                    continue;
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "tx_open" => {
                        self.next += 1;
                        self.opened += 1;
                        self.open.insert(self.next, Vec::new());
                        psio::to_pssz(&self.next)
                    }
                    "tx_add" => {
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.open
                            .get_mut(&a.handle)
                            .expect("an open transaction")
                            .extend(a.actions);
                        Vec::new()
                    }
                    "tx_drop" => {
                        let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                        self.open
                            .remove(&a.handle)
                            .expect("an open transaction is dropped");
                        self.dropped += 1;
                        Vec::new()
                    }
                    "tx_submit" => {
                        let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                        let actions = self.open.remove(&a.handle).expect("an open transaction");
                        match self.apply(&actions) {
                            Ok(()) => psio::to_pssz(&Applied {
                                id: Some(tx_id(self.submitted.len())),
                                block: Some(Stamp {
                                    number: self.block,
                                    id: String::new(),
                                }),
                                answers: None,
                            }),
                            Err(refusal) => {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    ERROR,
                                    refusal.into_bytes(),
                                );
                                continue;
                            }
                        }
                    }
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap())
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.scan(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes).unwrap())
                    }
                    "read" | "read_at" => {
                        let request = if envelope.method == "read" {
                            psio::from_pssz::<args::read>(&envelope.body)
                                .unwrap()
                                .request
                        } else {
                            psio::from_pssz::<args::read_at>(&envelope.body)
                                .unwrap()
                                .request
                        };
                        let asked = String::from_utf8(request.body).unwrap();
                        if asked.contains("folder(") {
                            self.folder_reads += 1;
                        }
                        if asked.contains("siteShown(") {
                            self.site_reads += 1;
                        }
                        let answer = self.query(&asked);
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: Some(Stamp {
                                number: self.block,
                                id: "ab".repeat(32),
                            }),
                        })
                    }
                    "query" => {
                        // One chunk's bytes.
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.request.content_type, "application/x-ipfs-chunk");
                        let cid =
                            Cid::parse(std::str::from_utf8(&a.request.body).unwrap()).unwrap();
                        let mut bytes = self.chunks[&cid.digest].clone();
                        if self.corrupt == Some(cid.digest) {
                            bytes[0] ^= 1;
                        }
                        psio::to_pssz(&bytes)
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        match self.apply(&a.actions) {
                            Ok(()) => psio::to_pssz(&Applied {
                                id: Some(tx_id(self.submitted.len())),
                                block: Some(Stamp {
                                    number: self.block,
                                    id: String::new(),
                                }),
                                answers: None,
                            }),
                            Err(refusal) => {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    ERROR,
                                    refusal.into_bytes(),
                                );
                                continue;
                            }
                        }
                    }
                    // Answered by the test, when it says (`update`).
                    "subscribe" => {
                        self.subscriptions.push(envelope.request);
                        continue;
                    }
                    // ---- the user's own files: the host's chooser, and reading and writing by handle ----
                    "pick_files" => {
                        use psibase_client_plugin::host::Picked;
                        let a: args::pick_files = psio::from_pssz(&envelope.body).unwrap();
                        self.device.asked.push(a.options);
                        let picked: Vec<Picked> = self
                            .device
                            .pick
                            .take()
                            .unwrap_or_default()
                            .into_iter()
                            .map(|handle| {
                                let (path, bytes) = &self.device.files[&handle];
                                Picked {
                                    handle,
                                    name: path.rsplit('/').next().unwrap().to_string(),
                                    path: path.clone(),
                                    size: bytes.len() as u64,
                                }
                            })
                            .collect();
                        psio::to_pssz(&picked)
                    }
                    "read_file" => {
                        let a: args::read_file = psio::from_pssz(&envelope.body).unwrap();
                        self.device.reads.push((a.handle, a.offset, a.length));
                        // A handle the user did not choose: refused, as every host refuses it.
                        let Some((_, bytes)) = self.device.files.get(&a.handle) else {
                            broker::reply(
                                plugin,
                                envelope.request,
                                ERROR,
                                psio::to_pssz(&REFUSED.to_string()),
                            );
                            continue;
                        };
                        assert!(a.length <= psibase_client_plugin::host::MAX_READ);
                        let from = (a.offset as usize).min(bytes.len());
                        psio::to_pssz(
                            &bytes[from..(from + a.length as usize).min(bytes.len())].to_vec(),
                        )
                    }
                    "save_file" => {
                        use psibase_client_plugin::host::Picked;
                        let a: args::save_file = psio::from_pssz(&envelope.body).unwrap();
                        let kept = self.device.keep_as.take().map(|name| Picked {
                            handle: 900,
                            path: name.clone(),
                            name: if name.is_empty() {
                                a.suggested_name
                            } else {
                                name
                            },
                            size: 0,
                        });
                        psio::to_pssz(&kept)
                    }
                    "write_file" => {
                        let a: args::write_file = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.handle, 900);
                        assert!(!self.device.finished);
                        let end = a.offset as usize + a.bytes.len();
                        if self.device.kept.len() < end {
                            self.device.kept.resize(end, 0);
                        }
                        self.device.kept[a.offset as usize..end].copy_from_slice(&a.bytes);
                        self.device.writes.push(a.bytes.len());
                        Vec::new()
                    }
                    "finish_file" => {
                        self.device.finished = true;
                        Vec::new()
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The Accounts app's plugin answers `request`, the newest it was asked:
    /// it adds the entry's action to the transaction the plugin has open
    /// (the one the broker would name), or fails in its words
    /// (`accounts_fails`).
    fn accounts_replies(&mut self, request: u64) {
        let asked = self.entry_asks.last().expect("Accounts was asked");
        match &self.accounts_fails {
            None => {
                self.open
                    .values_mut()
                    .next_back()
                    .expect("the plugin that asks has a transaction open")
                    .push(psibase_client_plugin::host::Action {
                        method: SET_ENTRY.1,
                        data: asked.hash.clone(),
                        service: SET_ENTRY.0,
                    });
                broker::reply(plugin, request, OK, psio::to_pssz(&Option::<String>::None));
            }
            Some(words) => broker::reply(plugin, request, ERROR, psio::to_pssz(words)),
        }
    }

    /// A request of the app's own view that the plugin does not answer
    /// before it comes to rest (it waits for another app's answer): the
    /// request, for [`Host::accounts_answers`].
    fn begin(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: VIEW.to_string(),
            origin: Some("ipfs".to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        if let Some(reply) = self.serve(Some(request)) {
            panic!(
                "{method} was answered before the answer it waits for came: {} {}",
                reply.method,
                String::from_utf8_lossy(&reply.body)
            );
        }
        request
    }

    /// The person answered the Accounts app's question: its plugin answers
    /// the request that was held, and the plugin's own call `call` (begun
    /// with [`Host::begin`]) ends: its answer, or the failure's text.
    fn accounts_answers(&mut self, call: u64) -> Result<Vec<u8>, String> {
        let held = self.held.take().expect("Accounts holds a request");
        self.accounts_replies(held);
        let reply = self.serve(Some(call)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }

    /// A request of the app's own view: its answer, or the failure's text.
    fn call(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_from(VIEW, "ipfs", method, body)
    }

    /// A request as the broker stamps it: `from` sent it, on a page of the
    /// app `origin`.
    fn call_from(
        &mut self,
        from: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }

    fn ok<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        method: &str,
        body: Vec<u8>,
    ) -> T {
        let bytes = self
            .call(method, body)
            .unwrap_or_else(|e| panic!("{method}: {e}"));
        psio::from_pssz(&bytes).unwrap()
    }

    /// The node's next message on the plugin's newest subscription: a
    /// block with these events, as a subscriber is sent them.
    fn events(&mut self, block: u32, events: Vec<Vec<u8>>) {
        let request = *self.subscriptions.last().expect("a subscription");
        let update = psibase_client_plugin::host::Update {
            block,
            answer: None,
            events,
            time: None,
        };
        broker::reply(
            plugin,
            request,
            psibase_client_plugin::envelope::NEXT,
            psio::to_pssz(&update),
        );
        self.serve(None);
    }

    fn entries(&mut self) -> Vec<Entry> {
        let page: Connection<Entry> = self.ok("entries", psio::to_pssz(&(Page::first(100),)));
        page.nodes().cloned().collect()
    }

    /// Begins an upload and gives the file to be hashed, in pieces of 1 MiB.
    /// (`kind`: the file's name where it has no path; else unused.)
    fn hashed(&mut self, path: &str, file: &[u8], kind: &str) -> Upload {
        self.hashed_in(path, file, kind, 0)
    }

    fn hashed_in(&mut self, path: &str, file: &[u8], kind: &str, tier: u8) -> Upload {
        let id: String = self.ok(
            "upload_begin",
            psio::to_pssz(&(path.to_string(), file.len() as u64, tier, kind.to_string())),
        );
        let mut upload = Upload::default();
        let pieces: Vec<&[u8]> = if file.is_empty() {
            vec![file]
        } else {
            file.chunks(1 << 20).collect()
        };
        for piece in pieces {
            upload = self.ok("upload_hash", psio::to_pssz(&(id.clone(), piece.to_vec())));
        }
        upload
    }

    /// Sends what the upload asks for until it is done or a step fails.
    fn send(&mut self, id: &str, file: &[u8]) -> Result<(), String> {
        for _ in 0..100 {
            let wanted: Wanted =
                psio::from_pssz(&self.call("upload_next", psio::to_pssz(&(id.to_string(),)))?)
                    .unwrap();
            if wanted.done {
                return Ok(());
            }
            // (A file stored compressed: the plugin holds the bytes it asked for.)
            let part = if wanted.held {
                Vec::new()
            } else {
                file[wanted.offset as usize..wanted.offset as usize + wanted.length as usize]
                    .to_vec()
            };
            self.call(
                "upload_send",
                psio::to_pssz(&(id.to_string(), wanted.offset, part)),
            )?;
        }
        panic!("the upload never finished");
    }
}

/// Bytes that do not compress.
fn noise(size: usize, seed: u64) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1du64 ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    (0..size)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        })
        .collect()
}

/// Text that compresses to about half: lines of hex of noise.
fn hex_text(size: usize, seed: u64) -> Vec<u8> {
    let mut out: Vec<u8> = noise(size / 2 + 1, seed)
        .iter()
        .flat_map(|byte| format!("{byte:02x}").into_bytes())
        .collect();
    out.truncate(size);
    for at in (79..out.len()).step_by(80) {
        out[at] = b'\n';
    }
    out
}

#[test]
fn a_file_that_compresses_is_stored_compressed_and_comes_back_as_it_was() {
    use ipfs_client_plugin::QUALITY;
    let mut host = Host::start("alice");
    let _: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    // 3 MiB of text that compresses to more than one chunk.
    let file = hex_text(3 * CHUNK + 17, 1);
    let stored = core::compress::compress(&file, QUALITY);
    assert!(
        stored.len() > CHUNK && stored.len() < file.len() * 6 / 10,
        "{} of {}",
        stored.len(),
        file.len()
    );

    // Hashed and compressed in one pass: its id is the id of the COMPRESSED bytes, which the chain will check.
    let upload = host.hashed_in("/app.js", &file, "", 1);
    assert_eq!(
        (
            upload.state.as_str(),
            upload.encoding.as_str(),
            upload.size,
            upload.stored_size
        ),
        (state::READY, "br", file.len() as u64, stored.len() as u64)
    );
    assert_eq!(upload.handle, core::handle_of(&stored).to_string());
    assert!(host.submitted.is_empty());
    // What it costs is asked of the compressed bytes: two chunks (replicated: their rows), a node, the entry.
    let chunks: Vec<(Digest, u32)> = stored
        .chunks(CHUNK)
        .map(|chunk| (core::sha256(chunk), chunk.len() as u32))
        .collect();
    assert_eq!(chunks.len(), 2);
    let cost: Cost = host.ok(
        "estimate_upload",
        psio::to_pssz(&(vec![upload.id.clone()],)),
    );
    let rows = core::cost::Rows {
        cost: psibase::storage_cost,
    };
    assert_eq!(
        cost.bytes,
        2 * rows.chunk_row() + rows.node_rows(2) + core::cost::entry("app.js".len())
    );

    // Sent: the plugin holds the compressed bytes and sends them itself; the view gives none (and may give none).
    let wanted: Wanted = host.ok("upload_next", psio::to_pssz(&(upload.id.clone(),)));
    assert_eq!(
        (wanted.done, wanted.held, wanted.offset, wanted.length),
        (false, true, 0, stored.len() as u32)
    );
    let refusal = host
        .call(
            "upload_send",
            psio::to_pssz(&(
                upload.id.clone(),
                0u64,
                file[..wanted.length as usize].to_vec(),
            )),
        )
        .unwrap_err();
    assert!(refusal.contains("stored compressed"), "{refusal}");
    host.send(&upload.id, &file).unwrap();
    assert_eq!(host.put, vec![2]);
    assert!(
        chunks
            .iter()
            .all(|(hash, _)| host.chunks.contains_key(hash)),
        "what is stored is the compressed chunks"
    );
    assert!(
        !host.chunks.contains_key(&core::sha256(&file[..CHUNK])),
        "and nothing of the file as it was"
    );
    // It is put by the name of the IPFS form, and is the file `app.js`.
    let set = host.submitted.last().unwrap();
    assert_eq!(set, &vec![MK_NODE, SET_PATH]);
    assert_eq!(
        host.files["/app.js"],
        (upload.handle.clone(), stored.len() as u64)
    );
    assert!(host.encoded.contains("/app.js") && !host.files.contains_key("/app.js.br"));
    let done = host.upload(&upload.id).unwrap();
    assert_eq!(
        (done.state.as_str(), done.stored, done.stored_size),
        (state::DONE, stored.len() as u64, stored.len() as u64)
    );
    // Listed under its name, with its STORED size, and marked.
    let listed = host.entries();
    assert_eq!(
        (
            listed[0].name.as_str(),
            listed[0].size,
            listed[0].encoding.as_str(),
            listed[0].content_type.as_str()
        ),
        ("app.js", stored.len() as u64, "br", "text/javascript")
    );

    // The same file again, under another name: the same compressed bytes, so nothing is sent but the name.
    let again = host.hashed_in("/copy.js", &file, "", 1);
    assert_eq!(
        again.handle, upload.handle,
        "the same bytes compress to the same bytes"
    );
    let before = host.submitted.len();
    host.send(&again.id, &file).unwrap();
    assert_eq!(
        (host.put.clone(), &host.submitted[before..]),
        (vec![2], &[vec![SET_PATH]][..])
    );

    // A DOWNLOAD BY NAME hands out the file itself: the chunks, in order, decompressed.
    let download: Option<Download> = host.ok(
        "download_open",
        psio::to_pssz(&(String::new(), "/app.js".to_string())),
    );
    let download = download.unwrap();
    assert_eq!(
        (
            download.encoding.as_str(),
            download.size,
            download.chunks,
            download.handle.as_str()
        ),
        ("br", stored.len() as u64, 2, upload.handle.as_str())
    );
    let refusal = host
        .call(
            "download_chunk",
            psio::to_pssz(&(download.id.clone(), 1u32)),
        )
        .unwrap_err();
    assert!(refusal.contains("in order"), "{refusal}");
    let mut back = Vec::new();
    for index in 0..download.chunks {
        let part: Vec<u8> = host.ok(
            "download_chunk",
            psio::to_pssz(&(download.id.clone(), index)),
        );
        back.extend_from_slice(&part);
    }
    assert!(
        back == file,
        "{} bytes came back of {}",
        back.len(),
        file.len()
    );
    // By its id: the stored bytes as they are, which is what the id names.
    let by_id: Option<Download> =
        host.ok("download_open_id", psio::to_pssz(&(upload.handle.clone(),)));
    let by_id = by_id.unwrap();
    assert_eq!(by_id.encoding, "");
    let mut raw = Vec::new();
    for index in 0..by_id.chunks {
        let part: Vec<u8> = host.ok("download_chunk", psio::to_pssz(&(by_id.id.clone(), index)));
        raw.extend_from_slice(&part);
    }
    assert!(raw == stored);

    // Kept on the device: the file itself, written end to end.
    host.device.keep_as = Some("app.js".to_string());
    let name: Option<String> = host.ok(
        "keep",
        psio::to_pssz(&(String::new(), "/app.js".to_string())),
    );
    assert_eq!(name.as_deref(), Some("app.js"));
    host.work();
    assert!(host.device.finished && host.device.kept == file);
    assert_eq!(host.device.writes.iter().sum::<usize>(), file.len());

    // WHAT IS NOT COMPRESSED. What is compressed already, by its name; what does not save 5%; what a contract
    // is to read (nothing on chain decompresses); a site's settings, which the service reads.
    for (path, bytes, tier) in [("/film.mp4", &file, 1u8), ("/noise.bin", &noise(200_000, 9), 1), ("/service.js", &file, 0), ("/site/_csp", &b"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'".to_vec(), 1)] {
        let plain = host.hashed_in(path, bytes, "", tier);
        assert_eq!((plain.encoding.as_str(), plain.stored_size, plain.handle), ("", bytes.len() as u64, core::handle_of(bytes).to_string()), "{path}");
        let wanted: Wanted = host.ok("upload_next", psio::to_pssz(&(plain.id.clone(),)));
        assert!(!wanted.held, "{path}");
    }

    // A file with no path (a file of a tree to publish) is judged by the name it is given with.
    let named = host.hashed_in("", &file, "app.js", 1);
    let unnamed = host.hashed_in("", &file, "film.mp4", 1);
    assert_eq!(
        (named.encoding.as_str(), unnamed.encoding.as_str()),
        ("br", "")
    );
    host.send(&unnamed.id, &file).unwrap();
    host.send(&named.id, &file).unwrap();
    // Published: the folder is put with the compressed file under its IPFS name, and the file is `js/app.js`.
    let tree = vec![
        TreeFile {
            path: "js/app.js".into(),
            handle: named.handle.clone(),
            encoding: named.encoding.clone(),
        },
        TreeFile {
            path: "film.mp4".into(),
            handle: unnamed.handle.clone(),
            encoding: String::new(),
        },
    ];
    let _: String = host.ok("publish", psio::to_pssz(&(tree, "/v2".to_string())));
    assert!(host.put_folders.values().any(|entries| entries
        .iter()
        .any(|(name, cid)| name == "app.js.br" && cid.to_string() == named.handle)));
    assert!(
        host.encoded.contains("/v2/js/app.js")
            && host.files.contains_key("/v2/film.mp4")
            && !host.encoded.contains("/v2/film.mp4")
    );
    let top = core::build_folders(
        &[
            (
                "js/app.js.br".to_string(),
                Cid::parse(&named.handle).unwrap(),
                host.sizes(&Cid::parse(&named.handle).unwrap()).1,
            ),
            (
                "film.mp4".to_string(),
                Cid::parse(&unnamed.handle).unwrap(),
                host.sizes(&Cid::parse(&unnamed.handle).unwrap()).1,
            ),
        ],
        &[],
    )
    .unwrap();
    assert!(
        host.put_folders
            .contains_key(&top.last().unwrap().cid.digest),
        "the id the IPFS tools give the tree in which the file is app.js.br"
    );

    // The plugin started again: the compressed bytes it held are gone, and it says what to do.
    let lost = host.hashed_in("/later.js", &hex_text(300_000, 4), "", 1);
    assert_eq!(lost.encoding, "br");
    ipfs_client_plugin::__forget();
    let refusal = host
        .call("upload_next", psio::to_pssz(&(lost.id.clone(),)))
        .unwrap_err();
    assert!(refusal.contains("choose the file again"), "{refusal}");
}

#[test]
fn an_upload_that_failed_is_continued_from_what_was_stored_and_its_handle_is_the_ipfs_id() {
    let mut host = Host::start("alice");
    let file = core::pattern(FILE_SIZE);
    let opened: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    assert!(opened.found && opened.mine && host.entries().is_empty());

    let upload = host.hashed("/big.zip", &file, "application/octet-stream");
    assert_eq!(
        (upload.state.as_str(), upload.handle.as_str(), upload.hashed),
        (state::READY, FILE_ID, FILE_SIZE as u64)
    );
    // Hashing sent nothing.
    assert!(host.submitted.is_empty() && host.chunks.is_empty());

    // Its price, before a byte is sent: every chunk, the node and the entry are new.
    let cost: Cost = host.ok(
        "estimate_upload",
        psio::to_pssz(&(vec![upload.id.clone()],)),
    );
    assert!(
        cost.billed && cost.bytes > FILE_SIZE as u64 && cost.bytes < FILE_SIZE as u64 + 4096,
        "{}",
        cost.bytes
    );
    // The price is of what is kept and of the 7 holds (6 chunks and the node, a row of 94 bytes each: 140 billed bytes) from one transaction to a later one.
    assert_eq!(psibase::storage_cost(0, 94), 140);
    assert_eq!(cost.amount, (cost.bytes * 3 + 7 * 140).to_string());

    // The first transaction (2 chunks) is applied; the second is lost.
    host.fail_after = Some(1);
    let failure = host.send(&upload.id, &file).unwrap_err();
    assert!(
        failure.contains("connection to the node was lost"),
        "{failure}"
    );
    assert_eq!(host.put, vec![2]);
    let now: Option<Upload> = host.ok("upload", psio::to_pssz(&(upload.id.clone(),)));
    let now = now.unwrap();
    assert_eq!(
        (now.state.as_str(), now.stored),
        (state::SENDING, 2 * CHUNK as u64)
    );
    assert!(now.error.contains("lost"));
    assert!(host.files.is_empty());

    // Continued: only the 4 chunks that are not stored (two transactions) are sent, then the node and the link in one transaction.
    host.send(&upload.id, &file).unwrap();
    assert_eq!(host.put, vec![2, 2, 2], "what was stored is not sent again");
    assert_eq!(host.submitted.last().unwrap(), &vec![MK_NODE, SET_PATH]);
    assert_eq!(
        host.files["/big.zip"],
        (FILE_ID.to_string(), FILE_SIZE as u64)
    );
    let done: Option<Upload> = host.ok("upload", psio::to_pssz(&(upload.id.clone(),)));
    let done = done.unwrap();
    assert_eq!(
        (done.state.as_str(), done.stored, done.error.as_str()),
        (state::DONE, FILE_SIZE as u64, "")
    );
    // The open folder was read again: the file is listed.
    assert_eq!(
        host.entries()
            .iter()
            .map(|e| (e.name.as_str(), e.size))
            .collect::<Vec<_>>(),
        vec![("big.zip", FILE_SIZE as u64)]
    );

    // The same bytes under another name: nothing is sent, and the estimate says so.
    let again = host.hashed("/copy.bin", &file, "");
    let cost: Cost = host.ok("estimate_upload", psio::to_pssz(&(vec![again.id.clone()],)));
    assert!(cost.bytes < 512, "only the entry is new: {}", cost.bytes);
    let before = host.submitted.len();
    host.send(&again.id, &file).unwrap();
    assert_eq!(host.put, vec![2, 2, 2]);
    assert_eq!(&host.submitted[before..], &[vec![SET_PATH]]);

    // Bytes that are not the file that was hashed are not sent.
    let other = host.hashed("/other.bin", &core::pattern(CHUNK + 9), "");
    let wanted: Wanted = host.ok("upload_next", psio::to_pssz(&(other.id.clone(),)));
    assert_eq!(
        (wanted.offset, wanted.length),
        (CHUNK as u64, 9),
        "the first chunk is stored already"
    );
    let refusal = host
        .call(
            "upload_send",
            psio::to_pssz(&(other.id.clone(), wanted.offset, b"wrong 9 b".to_vec())),
        )
        .unwrap_err();
    assert!(
        refusal.contains("not the file that was hashed"),
        "{refusal}"
    );
}

#[test]
fn a_download_is_the_file_or_nothing_and_not_found_is_an_ordinary_answer() {
    let mut host = Host::start("alice");
    let file = core::pattern(FILE_SIZE);
    let upload = host.hashed("/big.mp4", &file, "video/mp4");
    host.send(&upload.id, &file).unwrap();
    let small = host.hashed("/empty", &[], "");
    host.send(&small.id, &[]).unwrap();
    assert_eq!(
        host.files["/empty"].0,
        "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku"
    );

    // By name: the chunks, fetched one by one, are the file.
    let download: Option<Download> = host.ok(
        "download_open",
        psio::to_pssz(&(String::new(), "/big.mp4".to_string())),
    );
    let download = download.unwrap();
    assert_eq!(
        (
            download.handle.as_str(),
            download.size,
            download.chunks,
            download.content_type.as_str()
        ),
        (FILE_ID, FILE_SIZE as u64, 6, "video/mp4")
    );
    let mut assembled = Vec::new();
    for index in 0..download.chunks {
        let chunk: Vec<u8> = host.ok(
            "download_chunk",
            psio::to_pssz(&(download.id.clone(), index)),
        );
        assembled.extend_from_slice(&chunk);
    }
    assert_eq!(core::handle_of(&assembled).to_string(), FILE_ID);
    assert!(assembled == file);

    // A chunk that is not the file's is not handed on.
    host.corrupt = Some(core::sha256(&file[3 * CHUNK..4 * CHUNK]));
    let refusal = host
        .call(
            "download_chunk",
            psio::to_pssz(&(download.id.clone(), 3u32)),
        )
        .unwrap_err();
    assert!(refusal.contains("not the chunk of this file"), "{refusal}");
    host.corrupt = None;

    // A list of chunks that does not make the handle: nothing is opened.
    let root = Cid::parse(FILE_ID).unwrap();
    host.nodes.get_mut(&root.digest).unwrap().swap(0, 1);
    let refusal = host
        .call("download_open_id", psio::to_pssz(&(FILE_ID.to_string(),)))
        .unwrap_err();
    assert!(
        refusal.contains("does not match the file's handle"),
        "{refusal}"
    );
    host.nodes.get_mut(&root.digest).unwrap().swap(0, 1);
    let by_id: Option<Download> =
        host.ok("download_open_id", psio::to_pssz(&(FILE_ID.to_string(),)));
    assert_eq!(by_id.unwrap().chunks, 6);

    // Not found: none, not a failure.
    let none: Option<Download> = host.ok(
        "download_open",
        psio::to_pssz(&(String::new(), "/nothing".to_string())),
    );
    assert!(none.is_none());
    let none: Option<Download> = host.ok(
        "download_open_id",
        psio::to_pssz(&(Cid::of_chunk(b"never stored").to_string(),)),
    );
    assert!(none.is_none());
    let none: Option<Cost> = host.ok("estimate_unpin", psio::to_pssz(&("/nothing".to_string(),)));
    assert!(none.is_none());
    let nowhere: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&("alice".to_string(), "/nowhere".to_string())),
    );
    assert!(!nowhere.found && host.entries().is_empty());
    let other: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&("bob".to_string(), "/".to_string())),
    );
    assert!(!other.found && !other.mine);
}

#[test]
fn folders_moves_and_unpins_are_one_transaction_each_and_the_folder_is_read_again() {
    let mut host = Host::start("alice");
    let opened: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    assert!(opened.found);
    let words = b"hello".to_vec();
    let upload = host.hashed("/a.txt", &words, "text/plain");
    host.send(&upload.id, &words).unwrap();
    let _: String = host.ok("make_folder", psio::to_pssz(&("/site".to_string(),)));
    assert_eq!(
        host.entries()
            .iter()
            .map(|e| (e.name.clone(), e.kind.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("a.txt".to_string(), "file".to_string()),
            ("site".to_string(), "folder".to_string())
        ]
    );

    // A rename and a move are the same method.
    let _: String = host.ok(
        "move_to",
        psio::to_pssz(&("/a.txt".to_string(), "/b.txt".to_string())),
    );
    assert_eq!(host.entries()[0].name, "b.txt");
    let _: String = host.ok(
        "move_to",
        psio::to_pssz(&("/b.txt".to_string(), "/site/index.txt".to_string())),
    );
    assert_eq!(host.submitted.last().unwrap(), &vec![MV]);
    assert_eq!(
        host.entries()
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        vec!["site"]
    );
    let site: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/site".to_string())),
    );
    assert!(site.site && site.found);
    assert_eq!(host.entries()[0].name, "index.txt");

    // The refund is asked before the unpin; then the file is gone from the list.
    let refund: Option<Cost> = host.ok(
        "estimate_unpin",
        psio::to_pssz(&("/site/index.txt".to_string(),)),
    );
    assert_eq!(refund.unwrap().amount, "10");
    let _: String = host.ok("unpin", psio::to_pssz(&("/site/index.txt".to_string(),)));
    assert!(host.entries().is_empty());
    // What the chain refuses is said in its words.
    let refusal = host
        .call("unpin", psio::to_pssz(&("/site/index.txt".to_string(),)))
        .unwrap_err();
    assert!(refusal.contains("nothing is at that path"), "{refusal}");

    // Nobody signed in: reading works, changing says to sign in.
    let mut host = Host::start("");
    let theirs: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&("alice".to_string(), "/".to_string())),
    );
    assert!(theirs.found && !theirs.mine);
    let refusal = host
        .call("make_folder", psio::to_pssz(&("/x".to_string(),)))
        .unwrap_err();
    assert!(refusal.starts_with("not-signed-in"), "{refusal}");
    // Another app's view is not answered.
    let envelope = Envelope {
        instance: rt::instance(),
        request: 999,
        from: "evil/view".to_string(),
        origin: Some("evil".to_string()),
        method: "entries".to_string(),
        body: psio::to_pssz(&(Page::first(10),)),
        ..Envelope::default()
    };
    rt::deliver(envelope, plugin);
    let reply = host.serve(Some(999)).unwrap();
    assert_eq!(reply.method, ERROR);
}

#[test]
fn a_file_is_kept_where_the_uploader_says_and_sent_again_only_to_be_readable_by_contracts() {
    let mut host = Host::start("alice");
    // (Bytes that do not compress: this is about where bytes are kept. A file that compresses: below.)
    let wasm = noise(CHUNK + 300, 5);
    // Replicated: its price is its rows of names and counts, not its bytes.
    let plugin_file = host.hashed_in("/client/client-plugin.wasm", &wasm, "application/wasm", 1);
    assert_eq!(plugin_file.tier, 1);
    let cost: Cost = host.ok(
        "estimate_upload",
        psio::to_pssz(&(vec![plugin_file.id.clone()],)),
    );
    assert!(cost.bytes < 2048, "{}", cost.bytes);
    host.send(&plugin_file.id, &wasm).unwrap();
    assert_eq!((host.put.clone(), host.replicated.len()), (vec![2], 2));

    // The same bytes wanted objective (a contract is to read them): sent
    // again, and priced as bytes; the handle is the same.
    let service_file = host.hashed_in("/service.wasm", &wasm, "application/wasm", 0);
    assert_eq!(service_file.handle, plugin_file.handle);
    let cost: Cost = host.ok(
        "estimate_upload",
        psio::to_pssz(&(vec![service_file.id.clone()],)),
    );
    assert!(cost.bytes > wasm.len() as u64, "{}", cost.bytes);
    host.send(&service_file.id, &wasm).unwrap();
    assert_eq!((host.put.clone(), host.replicated.len()), (vec![2, 2], 0));

    // Objective already: a replicated upload of it sends nothing.
    let third = host.hashed_in("/again.wasm", &wasm, "application/wasm", 1);
    host.send(&third.id, &wasm).unwrap();
    assert_eq!(host.put, vec![2, 2]);
    let refusal = host
        .call(
            "upload_begin",
            psio::to_pssz(&("/x".to_string(), 1u64, 7u8, String::new())),
        )
        .unwrap_err();
    assert!(
        refusal.contains("objective (0) or replicated (1)"),
        "{refusal}"
    );
}

#[test]
fn a_tree_is_published_by_sending_each_folder_once_and_switching_in_the_last_action() {
    let mut host = Host::start("alice");
    let _: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    let _: String = host.ok("make_folder", psio::to_pssz(&("/site".to_string(),)));
    let old = host.hashed("/site/index.html", b"<p>one</p>", "");
    host.send(&old.id, b"<p>one</p>").unwrap();

    // The new version's files are stored with no path: in no folder yet.
    let big = core::pattern(CHUNK + 9);
    let files: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>two</p>"),
        ("css/a.css", b"p{}"),
        ("css/deep/b.css", b"b{}"),
        ("js/app.js", b"two()"),
        ("js/big.bin", &big),
        ("copy/a.css", b"p{}"),
    ];
    let mut tree = Vec::new();
    for (path, bytes) in &files {
        let upload = host.hashed("", bytes, "");
        host.send(&upload.id, bytes).unwrap();
        let done: Option<Upload> = host.ok("upload", psio::to_pssz(&(upload.id.clone(),)));
        let done = done.unwrap();
        assert_eq!(
            (done.state.as_str(), done.handle.as_str()),
            (state::DONE, core::handle_of(bytes).to_string().as_str())
        );
        assert_eq!(
            done.encoding, "",
            "kept where contracts read them: stored as they are"
        );
        tree.push(TreeFile {
            path: path.to_string(),
            handle: done.handle,
            encoding: done.encoding,
        });
    }
    assert!(
        !host
            .submitted
            .iter()
            .flatten()
            .any(|called| *called == SET_PATH && host.files.len() > 1),
        "a file with no path is put nowhere"
    );
    assert_eq!(
        host.files.len(),
        1,
        "the site is version one while version two is sent"
    );

    // A file that is not stored: nothing is sent, nothing changes.
    let mut broken = tree.clone();
    broken.push(TreeFile {
        path: "missing.txt".into(),
        handle: Cid::of_chunk(b"never stored").to_string(),
        encoding: String::new(),
    });
    let before = host.submitted.len();
    let refusal = host
        .call("publish", psio::to_pssz(&(broken, "/site".to_string())))
        .unwrap_err();
    assert!(
        refusal.contains("missing.txt is not a stored file"),
        "{refusal}"
    );
    assert_eq!(host.submitted.len(), before);

    // Published: five folders (copy, css/deep, css, js, the top), each put
    // once, every folder after the folders it names, and the switch is the
    // last action of the one transaction.
    let _: String = host.ok(
        "publish",
        psio::to_pssz(&(tree.clone(), "/site".to_string())),
    );
    assert_eq!(host.submitted.len(), before + 1);
    assert_eq!(
        host.submitted.last().unwrap(),
        &vec![PUT_FOLDER, PUT_FOLDER, PUT_FOLDER, PUT_FOLDER, PUT_FOLDER, SET_PATH]
    );
    assert_eq!(
        host.folder_puts,
        vec![1, 1, 2, 2, 4],
        "copy, css/deep, css, js, top"
    );
    // The id the plugin computed for the top is the id the IPFS tools give the tree.
    let list: Vec<(String, Cid, u64)> = files
        .iter()
        .map(|(path, bytes)| {
            (
                path.to_string(),
                core::handle_of(bytes),
                core::file_link(
                    &bytes
                        .chunks(CHUNK)
                        .map(|c| (core::sha256(c), c.len() as u32))
                        .collect::<Vec<_>>(),
                )
                .1,
            )
        })
        .collect();
    let top = core::build_folders(&list, &[]).unwrap().last().unwrap().cid;
    assert!(host.put_folders.contains_key(&top.digest));
    let mut names: Vec<&str> = host.files.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "/site/copy/a.css",
            "/site/css/a.css",
            "/site/css/deep/b.css",
            "/site/index.html",
            "/site/js/app.js",
            "/site/js/big.bin"
        ]
    );
    assert_eq!(
        host.files["/site/index.html"].0,
        core::handle_of(b"<p>two</p>").to_string()
    );
    // The open folder was read again as of the switch.
    assert_eq!(
        host.entries()
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        vec!["site"]
    );

    // Published again with one file changed: only the folders on its path are sent.
    let changed = host.hashed("", b"b{color:red}", "");
    host.send(&changed.id, b"b{color:red}").unwrap();
    tree[2].handle = core::handle_of(b"b{color:red}").to_string();
    host.folder_puts.clear();
    let _: String = host.ok("publish", psio::to_pssz(&(tree, "/site".to_string())));
    assert_eq!(
        host.folder_puts,
        vec![1, 2, 4],
        "deep, css and the top; js and copy are stored"
    );
    assert_eq!(
        host.files["/site/css/deep/b.css"].0,
        core::handle_of(b"b{color:red}").to_string()
    );
}

// ---- the files of the device, pulled through the host (`api::local`) ----

use ipfs_client_plugin::api::local::Chosen;
use psibase_client_plugin::command::Progress;

impl Host {
    /// The device has these files; the user chooses all of them when next asked.
    fn user_chooses(&mut self, files: &[(u64, &str, &[u8])]) {
        for (handle, path, bytes) in files {
            self.device
                .files
                .insert(*handle, (path.to_string(), bytes.to_vec()));
        }
        self.device.pick = Some(files.iter().map(|(handle, _, _)| *handle).collect());
    }

    /// Asks `work` until the plugin says nothing remains; how often it was asked.
    fn work(&mut self) -> usize {
        for asked in 1..2000 {
            if !self.ok::<bool>("work", psio::to_pssz(&())) {
                return asked;
            }
        }
        panic!("the work never ended");
    }

    fn upload(&mut self, id: &str) -> Option<Upload> {
        self.ok("upload", psio::to_pssz(&(id.to_string(),)))
    }

    /// A command, to its end: every line it said.
    fn command(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<String>, String> {
        let mut progress: Progress = psio::from_pssz(&self.call(method, body)?).unwrap();
        let mut lines = std::mem::take(&mut progress.lines);
        for _ in 0..2000 {
            if progress.done {
                return Ok(lines);
            }
            progress = psio::from_pssz(&self.call("cmd_next", psio::to_pssz(&()))?).unwrap();
            lines.append(&mut progress.lines);
        }
        panic!("the command never ended");
    }
}

#[test]
fn a_chosen_file_of_5_mib_is_read_from_the_host_in_pieces_stored_and_kept_again_byte_for_byte() {
    let mut host = Host::start("alice");
    let file = core::pattern(FILE_SIZE);
    let _: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    host.user_chooses(&[(7, "big.zip", &file)]);

    // The user chooses in the HOST's chooser; the plugin is given a handle, and begins an upload.
    let chosen: Vec<Chosen> = host.ok("choose", psio::to_pssz(&("/".to_string(), false, 1u8)));
    assert_eq!(host.device.asked.len(), 1);
    let asked = &host.device.asked[0];
    assert_eq!(
        (
            asked.title.as_str(),
            asked.multiple,
            asked.files,
            asked.folders
        ),
        ("add to @alice", true, true, true)
    );
    assert_eq!(chosen.len(), 1);
    assert_eq!(
        (
            chosen[0].name.as_str(),
            chosen[0].size,
            chosen[0].path.as_str(),
            chosen[0].replaces
        ),
        ("big.zip", FILE_SIZE as u64, "/big.zip", false)
    );
    let id = chosen[0].upload.clone();
    assert!(
        host.device.reads.is_empty(),
        "nothing is read until work is asked for"
    );

    // Hashed a piece for each `work`: never the file in one read, and nothing sent.
    let asked = host.work();
    assert_eq!(asked, 3);
    assert_eq!(
        host.device.reads,
        [
            (7, 0, 2 << 20),
            (7, 2 << 20, 2 << 20),
            (7, 4 << 20, (FILE_SIZE - (4 << 20)) as u32)
        ]
    );
    let upload = host.upload(&id).unwrap();
    assert_eq!(
        (upload.state.as_str(), upload.handle.as_str(), upload.hashed),
        (state::READY, FILE_ID, FILE_SIZE as u64)
    );
    assert!(host.submitted.is_empty());

    // Its cost, then sent: at most 2 chunks a transaction, each read from the host when it is asked for.
    let estimate: ipfs_client_plugin::api::local::Estimate =
        host.ok("estimate_chosen", psio::to_pssz(&(vec![id.clone()],)));
    assert_eq!((estimate.total, estimate.present), (FILE_SIZE as u64, 0));
    let cost = &estimate.cost;
    assert!(cost.billed && cost.bytes > 0 && cost.amount.parse::<u64>().unwrap() > cost.bytes * 3);
    host.device.reads.clear();
    host.call("send_chosen", psio::to_pssz(&(vec![id.clone()],)))
        .unwrap();
    assert!(
        host.submitted.is_empty(),
        "nothing is sent until work is asked for"
    );
    host.work();
    assert_eq!(host.put, [2, 2, 2]);
    assert_eq!(
        host.device.reads,
        [
            (7, 0, 2 << 20),
            (7, 2 << 20, 2 << 20),
            (7, 4 << 20, (FILE_SIZE - (4 << 20)) as u32)
        ]
    );
    assert_eq!(host.upload(&id).unwrap().state, state::DONE);
    assert_eq!(
        host.entries()
            .iter()
            .map(|e| (e.name.as_str(), e.size, e.handle.as_str()))
            .collect::<Vec<_>>(),
        [("big.zip", FILE_SIZE as u64, FILE_ID)]
    );
    // What the store holds is the file.
    let stored: Vec<u8> = host.nodes[&Cid::parse(FILE_ID).unwrap().digest]
        .iter()
        .flat_map(|hash| host.chunks[hash].clone())
        .collect();
    assert!(stored == file);

    // Kept on the device again: the user says where, and it is written chunk by chunk.
    host.device.keep_as = Some("copy.bin".to_string());
    let name: Option<String> = host.ok(
        "keep",
        psio::to_pssz(&(String::new(), "/big.zip".to_string())),
    );
    assert_eq!(name.as_deref(), Some("copy.bin"));
    assert!(host.device.kept.is_empty());
    assert_eq!(host.work(), 3);
    assert!(host.device.finished && host.device.kept == file);
    assert_eq!(host.device.writes, [CHUNK, CHUNK, CHUNK, CHUNK, CHUNK, 1]);
    let last: (String, u64, u64, String) = psio::from_pssz(
        &host
            .device
            .events
            .iter()
            .rev()
            .find(|(name, _)| name == "download_changed")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(
        last,
        (
            "copy.bin".to_string(),
            FILE_SIZE as u64,
            FILE_SIZE as u64,
            String::new()
        )
    );

    // Nowhere was said, and a file that is not there: ordinary answers, and nothing is written.
    host.device.finished = false;
    let name: Option<String> = host.ok(
        "keep",
        psio::to_pssz(&(String::new(), "/big.zip".to_string())),
    );
    assert_eq!(name, None);
    let name: Option<String> = host.ok(
        "keep",
        psio::to_pssz(&(String::new(), "/nothing.bin".to_string())),
    );
    assert_eq!(name, None);
    assert!(!host.ok::<bool>("work", psio::to_pssz(&())) && !host.device.finished);
}

#[test]
fn a_chosen_folder_goes_in_whole_in_one_switch_and_a_folder_can_become_a_folder() {
    let mut host = Host::start("alice");
    let _: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    let old = host.hashed("/notes.txt", b"old", "text/plain");
    host.send(&old.id, b"old").unwrap();

    // A file and a folder, chosen together.
    host.user_chooses(&[
        (1, "notes.txt", b"new notes"),
        (2, "shots/a.png", b"aaaa"),
        (3, "shots/2026/b.png", b"bbbbbb"),
    ]);
    let chosen: Vec<Chosen> = host.ok("choose", psio::to_pssz(&("/".to_string(), false, 1u8)));
    let said: Vec<(&str, &str, bool)> = chosen
        .iter()
        .map(|c| (c.name.as_str(), c.path.as_str(), c.replaces))
        .collect();
    assert_eq!(
        said,
        [
            ("notes.txt", "/notes.txt", true),
            ("shots/a.png", "/shots/a.png", false),
            ("shots/2026/b.png", "/shots/2026/b.png", false)
        ]
    );
    let ids: Vec<String> = chosen.iter().map(|c| c.upload.clone()).collect();
    host.work();
    let before = host.submitted.len();
    host.call("send_chosen", psio::to_pssz(&(ids.clone(),)))
        .unwrap();
    host.work();
    // The folder's files were stored with no path; the folder was put at its place by ONE last action.
    let sent: Vec<Called> = host.submitted[before..].iter().flatten().copied().collect();
    assert_eq!(
        sent.iter().filter(|action| **action == SET_PATH).count(),
        2,
        "{sent:?}"
    );
    assert_eq!(sent.last(), Some(&SET_PATH));
    assert_eq!(
        host.files.keys().map(String::as_str).collect::<Vec<_>>(),
        ["/notes.txt", "/shots/2026/b.png", "/shots/a.png"]
    );
    let said: (String, bool) = psio::from_pssz(
        &host
            .device
            .events
            .iter()
            .rev()
            .find(|(name, _)| name == "said")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(
        said,
        ("@alice/shots is in place: 2 files".to_string(), false)
    );

    // ONE folder that becomes a folder of the user's files itself: a site, published.
    host.user_chooses(&[
        (4, "dist/index.html", b"<p>hello</p>"),
        (5, "dist/css/main.css", b"p{}"),
    ]);
    let chosen: Vec<Chosen> = host.ok("choose", psio::to_pssz(&("/site".to_string(), true, 1u8)));
    let asked = host.device.asked.last().unwrap();
    assert_eq!(
        (
            asked.title.as_str(),
            asked.multiple,
            asked.files,
            asked.folders
        ),
        ("the folder that becomes @alice/site", false, false, true)
    );
    assert_eq!(
        chosen.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(),
        ["/site/index.html", "/site/css/main.css"]
    );
    let ids: Vec<String> = chosen.iter().map(|c| c.upload.clone()).collect();
    host.work();
    // Until its files are stored and its last action is applied, nothing of it is in the user's files.
    assert!(!host.files.keys().any(|path| path.starts_with("/site")));
    host.call("send_chosen", psio::to_pssz(&(ids,))).unwrap();
    host.work();
    assert!(
        host.files.contains_key("/site/index.html")
            && host.files.contains_key("/site/css/main.css")
    );
}

#[test]
fn a_file_the_host_refuses_is_the_uploads_failure_and_the_plugin_names_no_file_itself() {
    let mut host = Host::start("alice");
    let _: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    host.user_chooses(&[(1, "a.txt", b"aaa"), (2, "b.txt", b"bbb")]);
    let chosen: Vec<Chosen> = host.ok("choose", psio::to_pssz(&("/".to_string(), false, 1u8)));
    // The host no longer takes the first handle (as it takes no number it did not give).
    host.device.files.remove(&1);
    host.work();
    let first = host.upload(&chosen[0].upload).unwrap();
    assert!(first.error.contains(REFUSED), "{}", first.error);
    assert_eq!(host.upload(&chosen[1].upload).unwrap().state, state::READY);
    // Every read named a handle the host had given for this app, and nothing else: there is no other way to name a file.
    assert!(host
        .device
        .reads
        .iter()
        .all(|(handle, _, _)| *handle == 1 || *handle == 2));
    // An upload the plugin holds no chosen file for (it was begun by a view that gave the bytes itself) is not sent from the device.
    let other = host.hashed("/c.txt", b"ccc", "text/plain");
    let refused = host
        .call("send_chosen", psio::to_pssz(&(vec![other.id],)))
        .unwrap_err();
    assert!(refused.contains("choose the file again"), "{refused}");
    // Nothing was chosen: an ordinary answer, and nothing is begun.
    let none: Vec<Chosen> = host.ok("choose", psio::to_pssz(&("/".to_string(), false, 1u8)));
    assert!(none.is_empty());
}

#[test]
fn the_commands_upload_list_publish_and_keep_and_say_what_they_did_in_lines() {
    let mut host = Host::start("alice");
    let file = core::pattern(FILE_SIZE);
    host.user_chooses(&[(1, "big.zip", &file), (2, "shots/a.png", b"aaaa")]);
    let lines = host
        .command("cmd_upload", psio::to_pssz(&(Some("@me".to_string()),)))
        .unwrap();
    assert_eq!(
        lines.first().map(String::as_str),
        Some("2 files, 5.0 MB, to @alice: reading")
    );
    assert!(
        lines.iter().any(|line| line
            .starts_with("2 files, 5.0 MB: already on the network 0 B, new storage ")
            && line.contains(", estimated cost about ")),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"stored big.zip  5.0 MB".to_string())
            && lines.contains(&"stored shots/a.png  4 B".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"@alice/shots is in place: 1 file".to_string()),
        "{lines:?}"
    );
    assert_eq!(
        lines.last().map(String::as_str),
        Some("done: 2 files, 5.0 MB")
    );
    assert!(host.files.contains_key("/big.zip") && host.files.contains_key("/shots/a.png"));

    let lines = host
        .command("cmd_ls", psio::to_pssz(&("@alice".to_string(),)))
        .unwrap();
    assert_eq!(lines[0], "@alice   2 entries");
    assert!(
        lines[1].starts_with("shots/") && lines[1].ends_with("folder"),
        "{lines:?}"
    );
    assert!(
        lines[2].starts_with("big.zip") && lines[2].contains("5.0 MB"),
        "{lines:?}"
    );
    assert_eq!(
        host.command("cmd_ls", psio::to_pssz(&("@alice/nowhere".to_string(),)))
            .unwrap_err()
            .contains("alice has nothing named /nowhere"),
        true
    );

    // A folder named on the command line becomes a folder of the user's files.
    host.user_chooses(&[(4, "dist/index.html", b"<p>hello</p>")]);
    let lines = host
        .command(
            "cmd_publish",
            psio::to_pssz(&(Some("@me/site".to_string()),)),
        )
        .unwrap();
    assert!(
        lines.contains(&"@alice/site is in place: 1 file".to_string()),
        "{lines:?}"
    );
    assert!(host.files.contains_key("/site/index.html"));
    assert!(host
        .command("cmd_publish", psio::to_pssz(&(None::<String>,)))
        .unwrap_err()
        .contains("--to"));
    // Somebody else's files are not the user's to change; no file named is said in words.
    assert!(host
        .command("cmd_upload", psio::to_pssz(&(Some("@bob/x".to_string()),)))
        .unwrap_err()
        .contains("only your own files"));
    assert!(host
        .command("cmd_upload", psio::to_pssz(&(None::<String>,)))
        .unwrap_err()
        .contains("no file was named"));

    host.device.keep_as = Some(String::new());
    let lines = host
        .command(
            "cmd_download",
            psio::to_pssz(&("@alice/big.zip".to_string(),)),
        )
        .unwrap();
    assert_eq!(
        lines,
        [
            "@alice/big.zip  5.0 MB: keeping it as big.zip",
            "kept big.zip  5.0 MB"
        ]
    );
    assert!(host.device.finished && host.device.kept == file);
    assert!(host
        .command(
            "cmd_download",
            psio::to_pssz(&("@alice/none.bin".to_string(),))
        )
        .unwrap_err()
        .contains("alice has no file /none.bin"));
}

/// A file whose name begins with `#` or has one in it, in the Files app's
/// own view and its commands. A path goes to the store in a query as a
/// quoted string and in an action as PSSZ; a place a person types
/// (`@alice/to/#lahl5g6q6hxia`) is split at its first `/` and then into
/// names at each `/`: nothing reads `#` as anything but a character.
#[test]
fn a_file_whose_name_begins_with_a_hash_sign_or_has_one_in_it_is_stored_listed_renamed_kept_and_unpinned_by_that_name(
) {
    let mut host = Host::start("alice");
    let _: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    let _: String = host.ok("make_folder", psio::to_pssz(&("/to".to_string(),)));
    for name in ["#lahl5g6q6hxia", "a#b"] {
        let words = name.as_bytes().to_vec();
        let upload = host.hashed(&format!("/to/{name}"), &words, "");
        host.send(&upload.id, &words).unwrap();
        assert!(
            host.files.contains_key(&format!("/to/{name}")),
            "{:?}",
            host.files.keys()
        );
    }
    let opened: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/to".to_string())),
    );
    assert!(opened.found && opened.path == "/to", "{opened:?}");
    let names = |host: &mut Host| -> Vec<String> {
        host.entries().iter().map(|e| e.name.clone()).collect()
    };
    assert_eq!(names(&mut host), ["#lahl5g6q6hxia", "a#b"]);

    // By name: the file's bytes.
    let download: Option<Download> = host.ok(
        "download_open",
        psio::to_pssz(&(String::new(), "/to/#lahl5g6q6hxia".to_string())),
    );
    let download = download.unwrap();
    let chunk: Vec<u8> = host.ok(
        "download_chunk",
        psio::to_pssz(&(download.id.clone(), 0u32)),
    );
    assert_eq!(chunk, b"#lahl5g6q6hxia");
    // The path cut at the `#` is the folder, which is not a file to download.
    let cut: Option<Download> = host.ok(
        "download_open",
        psio::to_pssz(&(String::new(), "/to/".to_string())),
    );
    assert!(cut.is_none());

    // Renamed from one such name to another, then unpinned by it.
    let _: String = host.ok(
        "move_to",
        psio::to_pssz(&("/to/a#b".to_string(), "/to/#b".to_string())),
    );
    assert_eq!(names(&mut host), ["#b", "#lahl5g6q6hxia"]);
    let _: String = host.ok("unpin", psio::to_pssz(&("/to/#b".to_string(),)));
    assert_eq!(names(&mut host), ["#lahl5g6q6hxia"]);

    // The commands, with the place as a person types it.
    for place in ["@alice/to", "@me/to", "to", "/to"] {
        let lines = host
            .command("cmd_ls", psio::to_pssz(&(place.to_string(),)))
            .unwrap();
        assert_eq!(lines[0], "@alice/to   1 entry", "{place}");
        assert!(
            lines[1].starts_with("#lahl5g6q6hxia "),
            "{place}: {lines:?}"
        );
    }
    host.device.keep_as = Some(String::new());
    let lines = host
        .command(
            "cmd_download",
            psio::to_pssz(&("@alice/to/#lahl5g6q6hxia".to_string(),)),
        )
        .unwrap();
    assert_eq!(
        lines,
        [
            "@alice/to/#lahl5g6q6hxia  14 B: keeping it as #lahl5g6q6hxia",
            "kept #lahl5g6q6hxia  14 B"
        ]
    );
    assert!(host.device.finished && host.device.kept == b"#lahl5g6q6hxia");
}

// ------------------------------ an account whose name does not fit its number
//
// gofractally/psibase#2718 item 9. An account is a NUMBER. A name that does
// not fit the number is hashed: the number's own text is `#` and 13
// characters, and is never the name. The host signs the plugin in with the
// NAME; a folder's account, made canonical, is the text of its NUMBER. Whose
// a folder is, is therefore said by comparing numbers.

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

/// The text of an account's number: `#...` for a hashed one.
fn written(name: &str) -> String {
    psibase::AccountNumber::from_exact(name)
        .unwrap()
        .to_string()
}

/// What the tests below take of the three names, asked of the names coder.
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
    }
    assert_eq!(written(READABLE), READABLE);
    assert_ne!(number(HASHED), number(OTHER_HASHED));
}

/// THE FAULT THIS CATCHES (`open_folder`): whose a folder is decided by
/// comparing the TEXT of the folder's account with the name signed in
/// with. For an account whose name is hashed the two are different texts
/// of one account, so its own folder, opened by its name (as an address
/// of the page names it: `@tkbznonku/docs`), was shown as somebody
/// else's: no "new folder", no upload, no rename, and nothing followed.
#[test]
fn an_accounts_own_folder_named_by_its_name_is_its_own_whether_or_not_the_name_is_hashed() {
    the_names_are_what_the_tests_take_them_for();
    for user in [READABLE, HASHED] {
        let mut host = Host::start(user);
        // Unnamed: the signed-in account's.
        let unnamed: Opened = host.ok(
            "open_folder",
            psio::to_pssz(&(String::new(), "/".to_string())),
        );
        assert!(unnamed.found && unnamed.mine, "{user}: {unnamed:?}");
        // Named by the name it signed in with, and by the text of its number.
        for named in [user.to_string(), written(user)] {
            let opened: Opened = host.ok(
                "open_folder",
                psio::to_pssz(&(named.clone(), "/".to_string())),
            );
            assert!(opened.found, "{user} opened as {named}: {opened:?}");
            assert!(
                opened.mine,
                "{user} opened its own folder as {named}, and it is not its own: {opened:?}"
            );
        }
        // Another account's is not, hashed or not.
        for other in [OTHER_HASHED, "bob"] {
            let opened: Opened = host.ok(
                "open_folder",
                psio::to_pssz(&(other.to_string(), "/".to_string())),
            );
            assert!(!opened.mine, "{user} opened {other}: {opened:?}");
        }
    }
    // Nobody signed in: nothing is anybody's own.
    let mut host = Host::start("");
    let opened: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&("alice".to_string(), "/".to_string())),
    );
    assert!(opened.found && !opened.mine);
}

/// THE FAULT THIS CATCHES (`begin_upload`, the same comparison): an upload
/// into the account's own files, named by its name (`--to @tkbznonku`),
/// refused with "you are signed in as tkbznonku: only your own files can
/// be changed (@me)" where the name is hashed.
#[test]
fn an_upload_to_the_accounts_own_files_named_by_its_name_is_taken_whether_or_not_the_name_is_hashed(
) {
    the_names_are_what_the_tests_take_them_for();
    for user in [READABLE, HASHED] {
        for (handle, named) in [(1, user.to_string()), (2, written(user))] {
            let mut host = Host::start(user);
            host.user_chooses(&[(handle, "a.txt", b"aaaa")]);
            let lines = host
                .command("cmd_upload", psio::to_pssz(&(Some(format!("@{named}")),)))
                .unwrap_or_else(|refusal| {
                    panic!("{user} uploads to @{named}, its own files: {refusal}")
                });
            // (Worded by the name signed in with, whichever text named it.)
            assert_eq!(
                lines.first().map(String::as_str),
                Some(format!("1 file, 4 B, to @{user}: reading").as_str()),
                "{lines:?}"
            );
            assert!(
                lines.contains(&"stored a.txt  4 B".to_string()),
                "{lines:?}"
            );
            assert!(host.files.contains_key("/a.txt"));
        }
        // Somebody else's files are not the user's to change, hashed or not.
        let mut host = Host::start(user);
        host.user_chooses(&[(1, "a.txt", b"aaaa")]);
        for other in [OTHER_HASHED, "bob"] {
            let refusal = host
                .command("cmd_upload", psio::to_pssz(&(Some(format!("@{other}/x")),)))
                .unwrap_err();
            assert!(refusal.contains("only your own files"), "{refusal}");
        }
        assert!(host.submitted.is_empty() && host.files.is_empty());
    }
}

/// THE FAULT THIS CATCHES: an interface added to the plugin that brings a
/// type with a name another interface already uses (the hosts interface's
/// `Upload` beside the store's). The host asks a plugin for its schema
/// when it starts it; a plugin that cannot state it never starts, and
/// every call of the page is answered "unreachable". Seen so in a browser
/// before this was here: nothing native asked for the schema.
/// An event of `service` as the node sends it to a subscriber: the body
/// (`[u16 18][u64 service][u64 kind and type][u16 18][data]`), with the
/// data the file store packs: the account, 8 bytes little-endian, and for
/// "the site changed" (index 1) the 32 bytes of the site folder after it.
fn store_event(service: &str, index: u8, account: &str, folder: Option<[u8; 32]>) -> Vec<u8> {
    let number = |name: &str| psibase::AccountNumber::from_exact(name).unwrap().value;
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&number(service).to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << index)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&number(account).to_le_bytes());
    if let Some(folder) = folder {
        body.extend_from_slice(&folder);
    }
    body
}

/// THE OPEN FOLDER IS READ AGAIN ONLY FOR AN EVENT THAT CONCERNS IT
/// (gofractally/psibase#2705): "this account's files changed" (index 0)
/// of the signed-in user, while a folder of theirs is open. "A site
/// changed" (index 1) is told to everybody, of every account's site: one
/// of another account must cause no read, or any account makes every open
/// Files app read its folder again with each change of its own site. The
/// user's own is a reason only while a folder of their website is open
/// (gofractally/psibase#3447, the test
/// `an_open_folder_of_the_site_is_read_again_for_the_users_own_site_event`);
/// here the top folder is, which shows nothing of what is published.
///
/// The faults this is for: a read for any event at all; a read for an
/// event of another account; a read of a folder that shows nothing of the
/// site for the user's own site event; and no read (or more than one) for
/// a change of the user's own files.
#[test]
fn the_open_folder_is_read_again_only_for_an_event_of_the_users_own_files() {
    let mut host = Host::start("alice");
    let opened: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), "/".to_string())),
    );
    assert!(opened.found && opened.mine);
    assert_eq!(host.subscriptions.len(), 1, "her files are followed");
    let read = host.folder_reads;
    assert_eq!(read, 1, "the folder was read once to open it");

    // A block with no event of the service.
    host.events(41, vec![]);
    assert_eq!(host.folder_reads, read);
    // ANOTHER ACCOUNT'S SITE CHANGED: everybody is told; nothing she sees changed.
    host.events(42, vec![store_event("ipfs", 1, "bob", Some([7; 32]))]);
    assert_eq!(
        host.folder_reads, read,
        "another account's site changed: the open folder is not read again"
    );
    // Many of them, as an account that writes its site over and over makes.
    host.events(
        43,
        (0..50)
            .map(|i| store_event("ipfs", 1, "bob", Some([i; 32])))
            .collect(),
    );
    assert_eq!(host.folder_reads, read);
    // HER OWN SITE CHANGED, and the open folder is not one of her
    // website: no read. Nothing shown of this folder comes from what is
    // published (its entries and its id are the files').
    host.events(44, vec![store_event("ipfs", 1, "alice", Some([9; 32]))]);
    assert_eq!(
        host.folder_reads, read,
        "her site changed, the top folder open: the folder is not read again"
    );
    // The files of another account (the node sends her no such event; a
    // plugin does not rely on that), an event of another service with the
    // same index and account, and bytes that are no event.
    host.events(
        45,
        vec![
            store_event("ipfs", 0, "bob", None),
            store_event("tokens", 0, "alice", None),
            vec![1, 2, 3],
            Vec::new(),
        ],
    );
    assert_eq!(host.folder_reads, read);

    // HER FILES CHANGED (here or on another device): read again, once.
    host.folders.push("/elsewhere".to_string());
    host.events(46, vec![store_event("ipfs", 0, "alice", None)]);
    assert_eq!(host.folder_reads, read + 1, "her files changed: one read");
    assert!(host.entries().iter().any(|e| e.name == "elsewhere"));
    // A deploy as she is sent it: her files and her site, and somebody
    // else's site in the same block. One read.
    host.events(
        47,
        vec![
            store_event("ipfs", 1, "bob", Some([7; 32])),
            store_event("ipfs", 0, "alice", None),
            store_event("ipfs", 1, "alice", Some([9; 32])),
            store_event("ipfs", 0, "alice", None),
        ],
    );
    assert_eq!(host.folder_reads, read + 2, "one read for a block");

    // SOMEBODY ELSE'S FOLDER IS OPEN: her own files changing is not a
    // change of what is shown.
    let theirs: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&("bob".to_string(), "/".to_string())),
    );
    assert!(!theirs.mine);
    let read = host.folder_reads;
    host.events(48, vec![store_event("ipfs", 0, "alice", None)]);
    assert_eq!(host.folder_reads, read);
}

/// Keeps a folder of one page at `/site` of the signed-in account's files
/// as the page does (the file stored with no path, then the tree put at
/// the path): the folder's id.
fn keep_site(host: &mut Host, word: &str) -> String {
    let page = format!("<p>{word}</p>").into_bytes();
    let upload = host.hashed("", &page, "");
    host.send(&upload.id, &page).unwrap();
    let done: Option<Upload> = host.ok("upload", psio::to_pssz(&(upload.id.clone(),)));
    let done = done.unwrap();
    let tree = vec![TreeFile {
        path: "index.html".to_string(),
        handle: done.handle,
        encoding: done.encoding,
    }];
    let _: String = host.ok("publish", psio::to_pssz(&(tree, "/site".to_string())));
    host.placed["/site"].clone()
}

fn open(host: &mut Host, path: &str) -> Opened {
    host.ok(
        "open_folder",
        psio::to_pssz(&(String::new(), path.to_string())),
    )
}

fn publish_site(host: &mut Host, folder: &str) -> Result<String, String> {
    host.call("publish_site", psio::to_pssz(&(folder.to_string(),)))
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
}

/// What the host saw of a publish: (the site was asked about, transactions
/// opened, dropped, questions to Accounts, transactions submitted).
fn seen(host: &Host) -> (usize, usize, usize, usize, usize) {
    (
        host.site_reads,
        host.opened,
        host.dropped,
        host.entry_asks.len(),
        host.submitted.len(),
    )
}

/// WHAT IS KEPT AND WHAT IS SHOWN ARE READ APART, WITH THE FOLDER. A
/// folder of the account's website says the id of the folder kept at
/// `/site` and the id of the folder the address shows; the second comes
/// from the store's rule of what is served and from no path. It is read
/// again whenever the folder is, and nothing of it is asked for a folder
/// that is not the website's.
// FAULT: what is shown is taken from what is kept (the path), so the page
// says "published" of files that were never published; or the two are
// read for every folder.
#[test]
fn an_open_folder_of_the_site_says_what_is_kept_and_what_the_address_shows() {
    let mut host = Host::start("alice");
    // Not the website's folder: nothing is asked, nothing is said.
    let top = open(&mut host, "/");
    assert_eq!(
        (top.site, top.site_kept.as_str(), top.site_shown.as_str()),
        (false, "", "")
    );
    assert_eq!(host.site_reads, 0);

    // Kept, and never published.
    let one = keep_site(&mut host, "one");
    let site = open(&mut host, "/site");
    assert!(site.site && site.found);
    assert_eq!(
        (site.site_kept.as_str(), site.site_shown.as_str()),
        (one.as_str(), "")
    );
    let read = host.site_reads;

    // Published elsewhere (a tool sent the entry and the follow, with the
    // path's own change): the files' event has the folder read again, and
    // what is shown is that folder.
    let digest = Cid::parse(&one).unwrap().digest;
    (host.entry, host.published) = (Some(digest), Some(digest));
    host.events(60, vec![store_event("ipfs", 0, "alice", None)]);
    assert_eq!(
        host.site_reads,
        read + 1,
        "read again with the folder, once"
    );
    let site: Opened = host.ok("folder", psio::to_pssz(&()));
    assert_eq!(
        (site.site_kept.as_str(), site.site_shown.as_str()),
        (one.as_str(), one.as_str())
    );

    // The files change: kept is another folder, shown is as it was.
    let two = keep_site(&mut host, "two");
    assert_ne!(one, two);
    let site: Opened = host.ok("folder", psio::to_pssz(&()));
    assert_eq!(
        (site.site_kept.as_str(), site.site_shown.as_str()),
        (two.as_str(), one.as_str())
    );

    // A folder inside it says the same two: they are the website's, not its own.
    let _: String = host.ok("make_folder", psio::to_pssz(&("/site/img".to_string(),)));
    let inside = open(&mut host, "/site/img");
    assert!(inside.site);
    assert_ne!(inside.id, two);
    assert_eq!(inside.site_shown, one);
    assert_eq!(inside.site_kept, two);

    // The entry names another folder than the store holds: the address
    // serves none, and none is said to be shown.
    host.entry = Some([7; 32]);
    host.events(61, vec![store_event("ipfs", 0, "alice", None)]);
    let inside: Opened = host.ok("folder", psio::to_pssz(&()));
    assert_eq!(inside.site_shown, "");
}

/// A CHANGE OF WHAT IS PUBLISHED THAT CHANGES NO FILE REACHES THE OPEN
/// FOLDER OF THE WEBSITE (gofractally/psibase#3447). A publish by entry, a
/// roll-back and a take-down that keeps the files, sent from elsewhere
/// (another device, the command line), change which folder the account's
/// address shows and no file: the store's "an account's site changed"
/// (index 1) is the only event they make. For the signed-in user's own
/// account, while a folder of their own website is open, that event has
/// the folder read again, once for a block: its entries, and with them
/// what is kept and what the address shows.
///
/// The event is told to everybody, of every account's site
/// (gofractally/psibase#2705): one of another account is no reason to
/// read, whichever folder is open, and the user's own is none while
/// another account's folder is open.
// FAULT: the page goes on saying "not published" (or names the folder of
// before a roll-back) until the folder is opened again; or a read is made
// for another account's site event, which any account could then make
// every open Files app do; or another account's folder is read at the
// user's own event.
#[test]
fn an_open_folder_of_the_site_is_read_again_for_the_users_own_site_event() {
    let mut host = Host::start("alice");
    let one = keep_site(&mut host, "one");
    let two = keep_site(&mut host, "two");
    assert_ne!(one, two);
    let hash = |id: &str| Cid::parse(id).unwrap().digest;
    // The questions the node was asked: (for a folder, for the site).
    let asked = |host: &Host| (host.folder_reads, host.site_reads);
    // How many times the page was told to list the folder again.
    let told = |host: &Host| {
        host.device
            .events
            .iter()
            .filter(|(event, _)| event == "folder_changed")
            .count()
    };
    let says = |host: &mut Host| {
        let site: Opened = host.ok("folder", psio::to_pssz(&()));
        (site.site_kept, site.site_shown)
    };

    let site = open(&mut host, "/site");
    assert!(site.site && site.found && site.mine);
    assert_eq!(host.subscriptions.len(), 1, "her files are followed");
    assert_eq!(says(&mut host), (two.clone(), String::new()));
    let (folder, shown) = asked(&host);
    assert_eq!((folder, shown), (1, 1), "read once to open it");
    let page = told(&host);

    // ANOTHER ACCOUNT'S SITE CHANGED, once and over and over: no read.
    host.events(70, vec![store_event("ipfs", 1, "bob", Some(hash(&two)))]);
    assert_eq!(
        asked(&host),
        (folder, shown),
        "another account's site changed: nothing is read"
    );
    host.events(
        71,
        (0..50)
            .map(|i| store_event("ipfs", 1, "bob", Some([i; 32])))
            .collect(),
    );
    assert_eq!(asked(&host), (folder, shown));
    assert_eq!(told(&host), page, "and the page is told nothing");

    // PUBLISHED BY ENTRY, ELSEWHERE: her entry names the folder kept and
    // the store follows it. No file changed: the site's event is all she
    // is sent. One read of the folder, and one of the site with it.
    (host.entry, host.published) = (Some(hash(&two)), Some(hash(&two)));
    host.events(72, vec![store_event("ipfs", 1, "alice", Some(hash(&two)))]);
    assert_eq!(
        asked(&host),
        (folder + 1, shown + 1),
        "her site changed: the folder and what is shown are read once"
    );
    assert_eq!(told(&host), page + 1, "the page is told once");
    assert_eq!(says(&mut host), (two.clone(), two.clone()));

    // ROLLED BACK, ELSEWHERE: her entry names the earlier folder again.
    (host.entry, host.published) = (Some(hash(&one)), Some(hash(&one)));
    host.events(73, vec![store_event("ipfs", 1, "alice", Some(hash(&one)))]);
    assert_eq!(asked(&host), (folder + 2, shown + 2));
    assert_eq!(says(&mut host), (two.clone(), one.clone()));

    // TAKEN DOWN, ELSEWHERE, the files kept: the folder of zeros.
    (host.entry, host.published) = (None, None);
    host.events(74, vec![store_event("ipfs", 1, "alice", Some([0; 32]))]);
    assert_eq!(asked(&host), (folder + 3, shown + 3));
    assert_eq!(says(&mut host), (two.clone(), String::new()));

    // Her site twice and another account's in one block: one read.
    (host.entry, host.published) = (Some(hash(&two)), Some(hash(&two)));
    host.events(
        75,
        vec![
            store_event("ipfs", 1, "bob", Some([7; 32])),
            store_event("ipfs", 1, "alice", Some(hash(&one))),
            store_event("ipfs", 1, "alice", Some(hash(&two))),
        ],
    );
    assert_eq!(
        asked(&host),
        (folder + 4, shown + 4),
        "one read for a block"
    );
    assert_eq!(told(&host), page + 4);
    assert_eq!(says(&mut host), (two.clone(), two.clone()));

    // ANOTHER ACCOUNT'S WEBSITE IS OPEN: neither their site's event nor
    // her own has their folder read.
    let theirs: Opened = host.ok(
        "open_folder",
        psio::to_pssz(&("bob".to_string(), "/site".to_string())),
    );
    assert!(theirs.site && !theirs.mine);
    let before = asked(&host);
    host.events(76, vec![store_event("ipfs", 1, "bob", Some([7; 32]))]);
    assert_eq!(
        asked(&host),
        before,
        "another account's site changed, their folder open: nothing is read"
    );
    host.events(77, vec![store_event("ipfs", 1, "alice", Some(hash(&one)))]);
    assert_eq!(
        asked(&host),
        before,
        "her site changed, another account's folder open: nothing is read"
    );
}

/// PUBLISHING THE WEBSITE IS ONE TRANSACTION: the account's code entry,
/// added by the Accounts app's plugin to the transaction this plugin
/// opened and handed over, then the file store's follow, LAST. What is
/// named is the folder kept at `/site`, by the 32 bytes of its hash, for
/// the signed-in account, as pages. No path is written: the folder is at
/// `/site` already. Afterwards the open folder says that the address
/// shows it.
// FAULT: the follow goes before the entry (the store then follows the
// older entry, and the address answers "nothing is published"); or the
// two go in two transactions; or the id's 36 bytes are handed over.
#[test]
fn publishing_the_site_is_one_transaction_the_accounts_entry_then_the_stores_follow_last() {
    let mut host = Host::start("alice");
    let kept = keep_site(&mut host, "one");
    let before = open(&mut host, "/site");
    assert_eq!(
        (before.site_kept.as_str(), before.site_shown.as_str()),
        (kept.as_str(), "")
    );
    let sent = host.submitted.len();
    host.device.events.clear();

    let id = publish_site(&mut host, &kept).unwrap();
    assert_eq!(
        host.submitted[sent..],
        [vec![SET_ENTRY, FOLLOW_ENTRY]],
        "one transaction: the entry, then the follow"
    );
    assert_eq!(id, psio::to_hex_lower(tx_id(host.submitted.len())));
    assert_eq!((host.opened, host.dropped, host.open.len()), (1, 0, 0));
    // What Accounts was asked: this account, its pages, the folder's
    // hash, in the transaction that was then sent.
    assert_eq!(host.entry_asks.len(), 1);
    let asked = &host.entry_asks[0];
    assert_eq!(
        (asked.account.as_str(), asked.kind, asked.hash.as_slice()),
        (
            "alice",
            psibase::SITE_KIND,
            &Cid::parse(&kept).unwrap().digest[..]
        )
    );
    assert_eq!(
        host.open_when_asked,
        [1],
        "asked with its one transaction open"
    );

    // The page is told, and the folder says what the address shows now.
    assert!(host
        .device
        .events
        .iter()
        .any(|(event, _)| event == "folder_changed"));
    let after: Opened = host.ok("folder", psio::to_pssz(&()));
    assert_eq!(
        (after.site_kept.as_str(), after.site_shown.as_str()),
        (kept.as_str(), kept.as_str())
    );
}

/// WHAT IS PUBLISHED IS THE FOLDER THE PLUGIN READS AT `/site` WHEN IT IS
/// ASKED, never an id it is handed. The id from the view is what the
/// person was shown and is only compared: where `/site` is another folder
/// by now, or none, the call is refused in words, before any transaction
/// is opened and before Accounts is asked.
// FAULT: the id is not compared, so a person who was shown one folder
// publishes another; or the id handed in is what gets published.
#[test]
fn a_folder_that_is_not_the_one_kept_at_site_now_is_not_published() {
    // Nothing is kept at /site.
    let mut host = Host::start("alice");
    open(&mut host, "/");
    let start = seen(&host);
    let refusal = publish_site(&mut host, EMPTY_FOLDER).unwrap_err();
    // (The plugin's own refusal, in its own words: a sentence with no
    // kind in front, which a view shows as it is.)
    assert_eq!(
        refusal,
        "There is no folder at /site of your files to publish."
    );
    assert_eq!(
        seen(&host),
        (start.0 + 1, 0, 0, 0, start.4),
        "read, and nothing else"
    );

    // The person was shown `one`; meanwhile `/site` became `two`.
    let one = keep_site(&mut host, "one");
    let two = keep_site(&mut host, "two");
    let start = seen(&host);
    let refusal = publish_site(&mut host, &one).unwrap_err();
    assert_eq!(
        refusal,
        "The folder at /site of your files changed since it was shown here. Look at it again, then publish it."
    );
    assert_eq!(
        seen(&host),
        (start.0 + 1, 0, 0, 0, start.4),
        "read, and nothing else"
    );
    assert_eq!((host.entry, host.published), (None, None));

    // What she is shown now is published, and it is what is kept.
    publish_site(&mut host, &two).unwrap();
    let digest = Some(Cid::parse(&two).unwrap().digest);
    assert_eq!((host.entry, host.published), (digest, digest));
}

/// NOTHING IS PUBLISHED BY HALVES. Where the Accounts app does not add the
/// entry (the person has to be asked, said no, or the request is refused),
/// its failure is this call's failure, word for word, the transaction is
/// dropped, and nothing is sent: no follow without the entry.
// FAULT: the follow is sent though the entry was not added; or the
// failure is said in other words, so that the client no longer knows the
// person is being asked.
#[test]
fn where_accounts_does_not_add_the_entry_nothing_is_sent_and_its_words_are_passed_on() {
    let mut host = Host::start("alice");
    let kept = keep_site(&mut host, "one");
    open(&mut host, "/site");
    for words in [
        "needs-user: accounts Zq3_k-81AbCdEfGh: Allow ipfs to publish the pages of alice?",
        "declined: You did not allow ipfs to publish the pages of alice.",
        "refused: An account's pages are published by an app's own plugin while you are on that app's page.",
    ] {
        let start = seen(&host);
        host.accounts_fails = Some(words.to_string());
        assert_eq!(publish_site(&mut host, &kept), Err(words.to_string()));
        assert_eq!(
            seen(&host),
            (start.0 + 1, start.1 + 1, start.2 + 1, start.3 + 1, start.4),
            "{words}: opened, asked, dropped; nothing submitted"
        );
        assert!(host.open.is_empty());
        assert_eq!((host.entry, host.published), (None, None));
        let folder: Opened = host.ok("folder", psio::to_pssz(&()));
        assert_eq!(folder.site_shown, "");
    }
    // The person allowed it: the same call publishes.
    host.accounts_fails = None;
    publish_site(&mut host, &kept).unwrap();
    assert!(host.published.is_some());
}

/// `publish_site` ANSWERS THE FILES APP'S OWN VIEW AND NOBODY ELSE. Another
/// app's view, another app's plugin (on its own page, or while the person
/// is on the Files page), and the Files app's own plugin are refused
/// before anything is read, opened or asked. (Who sent a request, and
/// from which app's page, is the broker's word: a view is always on its
/// own app's page.)
// FAULT: the call does not look at who asks, so any app a person opens
// publishes the person's website.
#[test]
fn publish_site_answers_only_the_files_apps_own_view() {
    let mut host = Host::start("alice");
    let kept = keep_site(&mut host, "one");
    open(&mut host, "/site");
    let start = seen(&host);
    for (from, origin) in [
        ("shop/view", "shop"),
        ("shop", "shop"),
        ("shop", "ipfs"),
        ("ipfs", "ipfs"),
    ] {
        let refusal = host
            .call_from(
                from,
                origin,
                "publish_site",
                psio::to_pssz(&(kept.clone(),)),
            )
            .unwrap_err();
        assert!(
            refusal.contains("this is for the Files app's own view"),
            "{from} on a page of {origin}: {refusal}"
        );
        assert_eq!(seen(&host), start, "{from} on a page of {origin}");
    }
    assert_eq!((host.entry, host.published), (None, None));
    // Its own view, on its own page: published.
    publish_site(&mut host, &kept).unwrap();
    assert!(host.published.is_some());
}

/// IN THE DOCK ONE PRESS PUBLISHES. Where the host puts the Accounts app's
/// question over the page, the plugin's request to Accounts is held while
/// the person decides, and is answered afterwards. This call waits for
/// that answer however long the person takes, with its transaction open
/// and empty: its view has no answer yet, nothing is sent and nothing is
/// dropped. When Accounts answers that it added the entry, THE SAME CALL
/// adds the store's follow and submits the one transaction. Accounts was
/// asked once. An answer that comes late and is no (the question was
/// closed) ends the call as an early one does: nothing is sent.
// FAULT: the plugin puts a time limit of its own on the question, or
// answers its view before Accounts answered, so that the person allows it
// and nothing is published until Publish is pressed a second time; or the
// follow is in the transaction before the entry is.
#[test]
fn a_question_the_person_takes_time_over_is_waited_for_and_the_same_call_publishes() {
    let mut host = Host::start("alice");
    let kept = keep_site(&mut host, "one");
    open(&mut host, "/site");
    // (The node answered the plugin's subscription to the store's events,
    // as it does at once, here with a block that has none: that wait is
    // not timed from here on, and the clock below wakes no other.)
    host.events(41, Vec::new());
    let start = seen(&host);
    let waiting = (start.0 + 1, start.1 + 1, start.2, start.3 + 1, start.4);

    // The person is being asked: Accounts has the request and no answer yet.
    host.accounts_holds = true;
    let call = host.begin("publish_site", psio::to_pssz(&(kept.clone(),)));
    assert_eq!(
        seen(&host),
        waiting,
        "read, opened, asked once; nothing dropped, nothing submitted"
    );
    assert_eq!(
        host.open.values().map(Vec::len).collect::<Vec<_>>(),
        [0],
        "the one transaction is open, and nothing is in it before the entry"
    );
    // The person takes half an hour over it: the call still waits, as it was.
    broker::advance(30 * 60 * 1000);
    broker::tick();
    if let Some(reply) = host.serve(Some(call)) {
        panic!(
            "the call gave up on the question: {} {}",
            reply.method,
            String::from_utf8_lossy(&reply.body)
        );
    }
    assert_eq!(seen(&host), waiting);
    assert_eq!((host.entry, host.published), (None, None));

    // Allowed: Accounts adds its action and answers the request it held.
    // The call that waited publishes, and its answer is the transaction's.
    let sent = host.submitted.len();
    let id: String = psio::from_pssz(&host.accounts_answers(call).unwrap()).unwrap();
    assert_eq!(
        host.submitted[sent..],
        [vec![SET_ENTRY, FOLLOW_ENTRY]],
        "one transaction: the entry, then the follow"
    );
    assert_eq!(id, psio::to_hex_lower(tx_id(host.submitted.len())));
    let now = seen(&host);
    assert_eq!(
        (now.1, now.2, now.3, now.4),
        (waiting.1, waiting.2, waiting.3, waiting.4 + 1),
        "the transaction that was open, not dropped; Accounts not asked again; one sent"
    );
    assert!(host.open.is_empty());
    let digest = Some(Cid::parse(&kept).unwrap().digest);
    assert_eq!((host.entry, host.published), (digest, digest));
    let after: Opened = host.ok("folder", psio::to_pssz(&()));
    assert_eq!(after.site_shown, kept);

    // Another folder is kept, and this time the question is closed without
    // an answer: what Accounts says then is this call's answer, late as it
    // is, and nothing is sent.
    let two = keep_site(&mut host, "two");
    let start = seen(&host);
    let call = host.begin("publish_site", psio::to_pssz(&(two.clone(),)));
    let words = "needs-user: accounts Zq3_k-81AbCdEfGh: Allow ipfs to publish the pages of alice?";
    host.accounts_fails = Some(words.to_string());
    assert_eq!(host.accounts_answers(call), Err(words.to_string()));
    assert_eq!(
        seen(&host),
        (start.0 + 1, start.1 + 1, start.2 + 1, start.3 + 1, start.4),
        "opened, asked once, dropped; nothing submitted"
    );
    assert!(host.open.is_empty());
    assert_eq!((host.entry, host.published), (digest, digest));
}

/// AN ACCOUNT WHOSE NAME IS HASHED PUBLISHES ITS WEBSITE AS ANY OTHER
/// (gofractally/psibase#2718). The host signs the plugin in with the NAME;
/// the account is its NUMBER, and the number's own text (`#` and 13
/// characters) is never that name. The plugin holds the number: what it
/// hands the Accounts app's plugin is the TEXT OF THE NUMBER, which
/// Accounts reads back to the number of the account signed in (it compares
/// numbers, and words its question by the name signed in with); and the
/// store is told to follow the entry of that number.
// FAULT: the account is handed over as another text than its number's (the
// name signed in with, which is no number's text where it is hashed), or
// as text that does not read back to the account signed in, so that the
// entry is asked for nobody's account or refused as somebody else's.
#[test]
fn an_account_whose_name_is_hashed_is_handed_to_accounts_as_the_text_of_its_number() {
    the_names_are_what_the_tests_take_them_for();
    for user in [READABLE, HASHED] {
        let mut host = Host::start(user);
        let kept = keep_site(&mut host, "one");
        let before = open(&mut host, "/site");
        assert!(before.mine && before.site, "{user}: {before:?}");
        assert_eq!(
            (before.site_kept.as_str(), before.site_shown.as_str()),
            (kept.as_str(), ""),
            "{user}"
        );
        let sent = host.submitted.len();

        publish_site(&mut host, &kept)
            .unwrap_or_else(|refusal| panic!("{user} publishes its own website: {refusal}"));

        // Accounts was asked once, about this account by the text of its
        // number: the name itself only where the number reads back as it.
        assert_eq!(host.entry_asks.len(), 1, "{user}");
        let asked = &host.entry_asks[0];
        assert_eq!(asked.account, written(user), "{user}");
        assert_eq!(
            psibase::AccountNumber::from_exact(&asked.account)
                .ok()
                .map(|account| account.value),
            Some(number(user)),
            "{user}: what Accounts reads the text back to is the account signed in"
        );
        let digest = Cid::parse(&kept).unwrap().digest;
        assert_eq!(
            (asked.kind, asked.hash.as_slice()),
            (psibase::SITE_KIND, &digest[..]),
            "{user}"
        );
        // One transaction: the entry, then the store's follow of this
        // account's entry (a follow of another account's is no transaction
        // of this host's: `apply` holds its account to the one signed in).
        assert_eq!(
            host.submitted[sent..],
            [vec![SET_ENTRY, FOLLOW_ENTRY]],
            "{user}"
        );
        assert_eq!(
            (host.entry, host.published),
            (Some(digest), Some(digest)),
            "{user}"
        );
        // The folder says that the address shows what is kept.
        let after: Opened = host.ok("folder", psio::to_pssz(&()));
        assert_eq!(
            (after.site_kept.as_str(), after.site_shown.as_str()),
            (kept.as_str(), kept.as_str()),
            "{user}"
        );
    }
}

#[test]
fn the_plugin_states_its_schema() {
    assert!(!ipfs_client_plugin::__schema().is_empty());
}
