//! An app's folder in a user's files, with a host that is played here (no
//! node, no broker): WHO CALLS is the host's stamp and nothing a caller
//! says; a path cannot leave the app's folder; with no grant the user is
//! asked ONCE in the Files app's own page and the caller is told
//! `needs-user`; with one, a write is one transaction (the chunk and
//! `setAppPath`) sent under the grant with no question; a refusal is kept;
//! a file that is not there is an ordinary answer; and only the Files
//! app's own view lists, grants and ends. A FILE BY ITS CONTENT ID
//! (`app_read_id`, gofractally/psibase#2982) is for an app's plugin too:
//! what can be refused from the call is refused before the store is asked
//! anything, the size is asked before any byte, and the store is believed
//! about neither.

use ipfs_client_plugin::__dispatcher as plugin;
use ipfs_client_plugin::api::apps::{
    self as files_api, AppEntry, AppFolder, File, Folder, GrantRequest, Place, Usage, WriteIf,
    MAX_READ_ID,
};
use ipfs_core::{self as core, Cid, Digest};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{method, MethodNumber};
use std::collections::BTreeMap;

const VIEW: &str = "ipfs/view";

// The file store's actions the plugin sends here, by their numbers.
const PUT_CHUNKS: MethodNumber = method!("putChunks");
const SET_APP_PATH: MethodNumber = method!("setAppPath");
const SET_APP_PATH_IF: MethodNumber = method!("setAppPathIf");
const GRANT: MethodNumber = method!("grant");
const REVOKE: MethodNumber = method!("revoke");
const UNPIN: MethodNumber = method!("unpin");

#[derive(Default)]
struct Host {
    store: Store,
    chunks: BTreeMap<Digest, Vec<u8>>,
    /// alice's files by full path: the content id.
    files: BTreeMap<String, String>,
    /// alice's grants: app -> quota.
    grants: BTreeMap<String, u64>,
    /// The network's default grants.
    defaults: BTreeMap<String, u64>,
    /// Every transaction: (under a permission?, the actions' methods).
    submitted: Vec<(bool, Vec<MethodNumber>)>,
    /// The transaction the calling app's plugin has open: what the broker
    /// answers `tx_callers`.
    asker_opened: Option<u64>,
    /// What was added to transactions other plugins opened: (handle, the
    /// word said for it: `Allowed` as a number, the action). Not applied
    /// until the opener submits (`submit_joined`).
    joined: Vec<(u64, u8, Action)>,
    presented: Vec<(String, String)>,
    dismissed: Vec<String>,
    next: u64,
    /// What the store was asked about a file by its id, in order: "size"
    /// (the small row), "chunk" (its bytes).
    by_id: Vec<&'static str>,
    /// A STORE THAT LIES: the size it says of a chunk in place of the
    /// true one, and the bytes it sends in place of the chunk's.
    says: BTreeMap<Digest, u64>,
    sends: BTreeMap<Digest, Vec<u8>>,
    /// Other accounts' files, by the account's NUMBER: full path -> the content id.
    others: BTreeMap<u64, BTreeMap<String, String>>,
    /// Every query the plugin sent, in order.
    asked: Vec<String>,
    /// Where set: what the node answers (`data`) to the next query that has the first text in it.
    forced: Option<(String, String)>,
    /// What others store BETWEEN two requests: after the next query is
    /// answered, each (account, full path, bytes) is put in that account's files.
    between: Vec<(String, String, Vec<u8>)>,
}

fn arg(query: &str, name: &str) -> String {
    let at = query
        .find(&format!("{name}: \""))
        .map(|i| i + name.len() + 3)
        .unwrap();
    query[at..].split('"').next().unwrap().to_string()
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host {
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, "alice", "ipfs", "c0ffee");
        host.serve(None);
        host
    }

    fn used(&self, app: &str) -> u64 {
        let prefix = format!("/apps/{app}/");
        self.files
            .iter()
            .filter(|(path, _)| path.starts_with(&prefix))
            .map(|(_, id)| self.chunks[&Cid::parse(id).unwrap().digest].len() as u64)
            .sum()
    }

    fn folder(&self, app: &str) -> String {
        let own = self.grants.get(app);
        let default = self.defaults.get(app);
        let (granted, quota, by_default) = match (own, default) {
            (Some(quota), _) => (true, *quota, false),
            (None, Some(quota)) => (true, *quota, true),
            _ => (false, 0, false),
        };
        // (A 64-bit number comes as its digits where the host writes pssz out as JSON: both are read.)
        format!(
            r#"{{"app":"{app}","granted":{granted},"quota":"{quota}","used":{},"byDefault":{by_default},"ended":false}}"#,
            self.used(app)
        )
    }

    /// The files of the account a query names: found by its NUMBER.
    fn files_of(&self, account: &str) -> Option<&BTreeMap<String, String>> {
        let number = AccountNumber::from_exact(account).unwrap();
        if number == AccountNumber::from_exact("alice").unwrap() {
            Some(&self.files)
        } else {
            self.others.get(&number.value)
        }
    }

    /// The entries of the folder at `path` of these files, as the store
    /// has them: a folder's id is `core::folder_id` of its entries, so it
    /// covers everything under it.
    fn children(&self, files: &BTreeMap<String, String>, path: &str) -> Vec<core::Entry> {
        let prefix = format!("{path}/");
        let names: std::collections::BTreeSet<&str> = files
            .keys()
            .filter_map(|file| file.strip_prefix(&prefix))
            .map(|rest| rest.split('/').next().unwrap())
            .collect();
        let mut entries: Vec<core::Entry> = names
            .into_iter()
            .map(|name| {
                let mut entry = self.entry(files, &format!("{prefix}{name}")).unwrap();
                entry.name = name.to_string();
                entry
            })
            .collect();
        core::sort_entries(&mut entries);
        entries
    }

    /// What is at `path` of these files: a file, a folder, or nothing.
    fn entry(&self, files: &BTreeMap<String, String>, path: &str) -> Option<core::Entry> {
        if let Some(id) = files.get(path) {
            let cid = Cid::parse(id).unwrap();
            return Some(core::Entry {
                name: String::new(),
                cid,
                tsize: self.chunks[&cid.digest].len() as u64,
                kind: core::FILE,
                encoding: core::PLAIN,
            });
        }
        let entries = self.children(files, path);
        if entries.is_empty() {
            return None;
        }
        let (cid, tsize) = core::folder_id(&entries);
        Some(core::Entry {
            name: String::new(),
            cid,
            tsize,
            kind: core::FOLDER,
            encoding: core::PLAIN,
        })
    }

    /// A file put in an account's files by no transaction of the plugin's
    /// (another account's own storing, or alice's from another device).
    fn put_of(&mut self, account: &str, path: &str, bytes: &[u8]) {
        let cid = Cid::of_chunk(bytes);
        self.chunks.insert(cid.digest, bytes.to_vec());
        let number = AccountNumber::from_exact(account).unwrap();
        let files = if number == AccountNumber::from_exact("alice").unwrap() {
            &mut self.files
        } else {
            self.others.entry(number.value).or_default()
        };
        files.insert(path.to_string(), cid.to_string());
    }

    fn query(&self, query: &str) -> String {
        let data = if let Some((_, data)) = self
            .forced
            .as_ref()
            .filter(|(marker, _)| query.contains(marker))
        {
            data.clone()
        } else if query.contains(" ids(") {
            // Each place is looked up where it is asked: the answers are in the order of the question.
            let answers: Vec<String> = query
                .split("{account: \"")
                .skip(1)
                .map(|place| {
                    let account = place.split('"').next().unwrap();
                    let path = arg(place, "path");
                    self.files_of(account)
                        .and_then(|files| self.entry(files, &path))
                        .map_or("null".to_string(), |entry| format!(r#""{}""#, entry.cid))
                })
                .collect();
            format!(r#"{{"ids":[{}]}}"#, answers.join(","))
        } else if query.contains("appFolder(") {
            assert_eq!(arg(query, "user"), "alice");
            format!(r#"{{"appFolder":{}}}"#, self.folder(&arg(query, "app")))
        } else if query.contains("appFolders(") {
            let mut apps: Vec<String> = self
                .grants
                .keys()
                .chain(self.defaults.keys())
                .cloned()
                .collect();
            apps.sort();
            apps.dedup();
            format!(
                r#"{{"appFolders":[{}]}}"#,
                apps.iter()
                    .map(|app| self.folder(app))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        } else if query.contains("tiers(") {
            let list = query.split('[').nth(1).unwrap().split(']').next().unwrap();
            let tiers: Vec<i32> = list
                .split(',')
                .filter(|h| !h.trim().is_empty())
                .map(|h| {
                    if self
                        .chunks
                        .contains_key(&Cid::parse(h.trim().trim_matches('"')).unwrap().digest)
                    {
                        0
                    } else {
                        -1
                    }
                })
                .collect();
            format!(r#"{{"tiers":{}}}"#, serde_json::to_string(&tiers).unwrap())
        } else if query.contains("resolve(") {
            let account = arg(query, "account");
            let path = arg(query, "path");
            match self.files_of(&account).and_then(|files| files.get(&path)) {
                Some(handle) => format!(
                    r#"{{"resolve":{{"kind":"file","handle":"{handle}","contentType":"application/octet-stream","encoding":""}}}}"#
                ),
                None => r#"{"resolve":null}"#.to_string(),
            }
        } else if query.contains("folder(") {
            let path = arg(query, "path");
            let files = self.files_of(&arg(query, "account"));
            match files
                .and_then(|files| self.entry(files, &path))
                .filter(|entry| entry.kind == core::FOLDER)
            {
                None => r#"{"folder":null}"#.to_string(),
                Some(folder) => {
                    // A page: the 200 entries after the name `after`, as the query service gives them.
                    assert!(query.contains("first: 200"), "{query}");
                    let after = arg(query, "after");
                    let all = self.children(files.unwrap(), &path);
                    let rest: Vec<&core::Entry> = all
                        .iter()
                        .filter(|entry| {
                            after.is_empty() || entry.name.as_bytes() > after.as_bytes()
                        })
                        .collect();
                    let more = rest.len() > 200;
                    let page = &rest[..rest.len().min(200)];
                    let end = page.last().map_or("", |entry| entry.name.as_str());
                    let entries: Vec<String> = page
                        .iter()
                        .map(|entry| {
                            format!(
                                r#"{{"name":"{}","kind":"{}","size":{},"contentType":"","handle":"{}","encoding":""}}"#,
                                entry.name,
                                if entry.kind == core::FILE { "file" } else { "folder" },
                                entry.tsize,
                                entry.cid
                            )
                        })
                        .collect();
                    format!(
                        r#"{{"folder":{{"id":"{}","hasNextPage":{more},"endCursor":"{end}","entries":[{}]}}}}"#,
                        folder.cid,
                        entries.join(",")
                    )
                }
            }
        } else if query.contains("have(") {
            r#"{"have":[]}"#.to_string()
        } else if query.contains("stat(") {
            let digest = Cid::parse(query.split('"').nth(1).unwrap()).unwrap().digest;
            match self.chunks.get(&digest) {
                Some(bytes) => format!(
                    r#"{{"stat":[{{"stored":true,"kind":"file","size":{}}}]}}"#,
                    self.says
                        .get(&digest)
                        .copied()
                        .unwrap_or(bytes.len() as u64)
                ),
                None => r#"{"stat":[{"stored":false,"kind":"","size":0}]}"#.to_string(),
            }
        } else {
            panic!("the plugin asked {query}")
        };
        format!(r#"{{"data":{data}}}"#)
    }

    /// As the service: all of a transaction or none of it.
    fn apply(&mut self, actions: &[Action]) -> Result<(), String> {
        let mut chunks = self.chunks.clone();
        let mut files = self.files.clone();
        let mut grants = self.grants.clone();
        for action in actions {
            match action.method {
                PUT_CHUNKS => {
                    let (list, tier): (Vec<ipfs::ChunkIn>, u8) =
                        psio::from_pssz(&action.data).unwrap();
                    assert_eq!(
                        tier,
                        core::OBJECTIVE,
                        "an app's file is kept where every node has it"
                    );
                    for chunk in list {
                        assert_eq!(core::sha256(&chunk.data), chunk.hash);
                        chunks.insert(chunk.hash.into(), chunk.data);
                    }
                }
                SET_APP_PATH | SET_APP_PATH_IF => {
                    // `Some(was)`: the conditional form, and what its writer said it read.
                    let (app, path, id, was): (
                        AccountNumber,
                        String,
                        String,
                        Option<Option<String>>,
                    ) = if action.method == SET_APP_PATH {
                        let (app, path, id) = psio::from_pssz(&action.data).unwrap();
                        (app, path, id, None)
                    } else {
                        let (app, path, id, was) = psio::from_pssz(&action.data).unwrap();
                        (app, path, id, Some(was))
                    };
                    let app = app.to_string();
                    let Some(quota) = grants.get(&app).or(self.defaults.get(&app)).copied() else {
                        return Err("chain: that app has no grant to store in your files".into());
                    };
                    let full = format!("/apps/{app}/{path}");
                    if let Some(was) = &was {
                        // As the service: the path is set only if what is there is what was read.
                        if files.get(&full) != was.as_ref() {
                            return Err(format!("chain: {}", core::CHANGED_SINCE_READ));
                        }
                    }
                    if id.is_empty() {
                        if files.remove(&full).is_none() {
                            return Err("chain: nothing is at that path".into());
                        }
                    } else {
                        let cid = Cid::parse(&id).unwrap();
                        if !chunks.contains_key(&cid.digest) {
                            return Err("chain: that is not stored".into());
                        }
                        files.insert(full, id);
                        let prefix = format!("/apps/{app}/");
                        let used: usize = files
                            .iter()
                            .filter(|(p, _)| p.starts_with(&prefix))
                            .map(|(_, id)| chunks[&Cid::parse(id).unwrap().digest].len())
                            .sum();
                        if used as u64 > quota {
                            return Err("chain: that would take the app's folder over the quota you gave it".into());
                        }
                    }
                }
                GRANT => {
                    let (app, quota): (AccountNumber, u64) = psio::from_pssz(&action.data).unwrap();
                    grants.insert(app.to_string(), quota);
                }
                REVOKE => {
                    let (app,): (AccountNumber,) = psio::from_pssz(&action.data).unwrap();
                    grants.remove(&app.to_string());
                }
                UNPIN => {
                    let (path,): (String,) = psio::from_pssz(&action.data).unwrap();
                    let under = format!("{path}/");
                    files.retain(|file, _| !file.starts_with(&under));
                }
                other => panic!("the plugin submitted {other}"),
            }
        }
        (self.chunks, self.files, self.grants) = (chunks, files, grants);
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
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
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
                        let text = String::from_utf8(request.body).unwrap();
                        if text.contains("stat(") {
                            self.by_id.push("size");
                        }
                        let answer = self.query(&text);
                        self.asked.push(text);
                        // What is stored between this request and the next.
                        for (account, path, bytes) in std::mem::take(&mut self.between) {
                            self.put_of(&account, &path, &bytes);
                        }
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: Some(Stamp {
                                number: 40,
                                id: "ab".repeat(32),
                            }),
                        })
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.request.content_type, "application/x-ipfs-chunk");
                        self.by_id.push("chunk");
                        let digest = Cid::parse(std::str::from_utf8(&a.request.body).unwrap())
                            .unwrap()
                            .digest;
                        psio::to_pssz(self.sends.get(&digest).unwrap_or(&self.chunks[&digest]))
                    }
                    "submit" | "submit_under" => {
                        let under = envelope.method == "submit_under";
                        let actions = if under {
                            psio::from_pssz::<args::submit_under>(&envelope.body)
                                .unwrap()
                                .actions
                        } else {
                            psio::from_pssz::<args::submit>(&envelope.body)
                                .unwrap()
                                .actions
                        };
                        self.submitted
                            .push((under, actions.iter().map(|a| a.method).collect()));
                        match self.apply(&actions) {
                            Ok(()) => psio::to_pssz(&Applied {
                                id: Some([self.submitted.len() as u8; 32]),
                                block: Some(Stamp {
                                    number: 41,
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
                    "tx_callers" => psio::to_pssz(&self.asker_opened),
                    "tx_add_allowed" => {
                        let a: args::tx_add_allowed = psio::from_pssz(&envelope.body).unwrap();
                        for action in a.actions {
                            self.joined.push((a.handle, a.how, action));
                        }
                        Vec::new()
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&envelope.body).unwrap();
                        self.presented.push((a.route, a.request));
                        Vec::new()
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&envelope.body).unwrap();
                        self.dismissed.push(a.request);
                        Vec::new()
                    }
                    "subscribe" => continue,
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request from `from` (a view `<app>/view`, or an app's plugin `<app>`), on a chain `origin`'s view started.
    fn call_from(
        &mut self,
        from: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }

    fn app(&mut self, app: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_from(app, app, method, body)
    }
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_from(VIEW, "ipfs", method, body)
    }
    fn write(&mut self, app: &str, path: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
        self.app(
            app,
            "app_write",
            psio::to_pssz(&(path.to_string(), bytes.to_vec())),
        )
    }
    /// `app_write_into` as `app`'s plugin calls it with its transaction
    /// `tx` open.
    fn write_into(
        &mut self,
        app: &str,
        tx: u64,
        path: &str,
        bytes: &[u8],
    ) -> Result<[u8; 36], String> {
        self.asker_opened = Some(tx);
        self.app(
            app,
            "app_write_into",
            psio::to_pssz(&(path.to_string(), bytes.to_vec())),
        )
        .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    /// `app_read_id` as `from` calls it. The store's log is begun anew.
    fn read_id(&mut self, from: &str, id: [u8; 36], most: u32) -> Result<Option<Vec<u8>>, String> {
        self.by_id.clear();
        self.call_from(from, "shop", "app_read_id", psio::to_pssz(&(id, most)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    /// A chunk the store holds, in nobody's folder: its id.
    fn stored(&mut self, bytes: &[u8]) -> Cid {
        let cid = Cid::of_chunk(bytes);
        self.chunks.insert(cid.digest, bytes.to_vec());
        cid
    }
    /// `app_remove_from` as `app`'s plugin calls it with its transaction
    /// `tx` open.
    fn remove_from(&mut self, app: &str, tx: u64, path: &str) -> Result<Vec<u8>, String> {
        self.asker_opened = Some(tx);
        self.app(app, "app_remove_from", psio::to_pssz(&(path.to_string(),)))
    }
    /// The opener submits its transaction `tx`: everything added to it, as one.
    fn submit_joined(&mut self, tx: u64) -> Result<(), String> {
        let actions: Vec<Action> = self
            .joined
            .iter()
            .filter(|(handle, _, _)| *handle == tx)
            .map(|(_, _, action)| action.clone())
            .collect();
        self.joined.retain(|(handle, _, _)| *handle != tx);
        self.apply(&actions)
    }
    /// What waits in `tx`: (the word, the action's method).
    fn waiting(&self, tx: u64) -> Vec<(u8, MethodNumber)> {
        self.joined
            .iter()
            .filter(|(handle, _, _)| *handle == tx)
            .map(|(_, how, action)| (*how, action.method))
            .collect()
    }
    fn list(&mut self, app: &str, path: &str) -> Option<Vec<AppEntry>> {
        psio::from_pssz(
            &self
                .app(app, "app_list", psio::to_pssz(&(path.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    }
    fn own_folder(&mut self, app: &str, path: &str) -> Result<Option<Folder>, String> {
        self.app(app, "app_folder", psio::to_pssz(&(path.to_string(),)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    fn folder_of(
        &mut self,
        app: &str,
        account: &str,
        path: &str,
    ) -> Result<Option<Folder>, String> {
        self.app(
            app,
            "app_folder_of",
            psio::to_pssz(&(account.to_string(), path.to_string())),
        )
        .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    /// `app_ids_of`, the places as (account, path).
    fn ids_of(
        &mut self,
        app: &str,
        places: &[(&str, &str)],
    ) -> Result<Vec<Option<[u8; 36]>>, String> {
        let places: Vec<Place> = places
            .iter()
            .map(|(account, path)| Place {
                account: account.to_string(),
                path: path.to_string(),
            })
            .collect();
        self.app(app, "app_ids_of", psio::to_pssz(&(places,)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    fn id_of(&mut self, app: &str, account: &str, path: &str) -> Result<Option<[u8; 36]>, String> {
        self.app(
            app,
            "app_id_of",
            psio::to_pssz(&(account.to_string(), path.to_string())),
        )
        .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    /// The queries sent since `from` that ask for the ids of places.
    fn id_queries(&self, from: usize) -> Vec<&String> {
        self.asked[from..]
            .iter()
            .filter(|query| query.contains(" ids("))
            .collect()
    }
    /// `app_file`: the bytes with the id they were read at.
    fn file(&mut self, app: &str, path: &str) -> Option<File> {
        psio::from_pssz(
            &self
                .app(app, "app_file", psio::to_pssz(&(path.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    }
    /// `app_write_if`: its answer, or the failure as it travels.
    fn write_if(
        &mut self,
        app: &str,
        path: &str,
        bytes: &[u8],
        was: Option<[u8; 36]>,
    ) -> Result<WriteIf, psibase_client_plugin::Error> {
        self.app(
            app,
            "app_write_if",
            psio::to_pssz(&(path.to_string(), bytes.to_vec(), was)),
        )
        .map(|answer| psio::from_pssz(&answer).unwrap())
        .map_err(psibase_client_plugin::Error::new)
    }
    fn read(&mut self, app: &str, path: &str) -> Option<Vec<u8>> {
        psio::from_pssz(
            &self
                .app(app, "app_read", psio::to_pssz(&(path.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    }
}

#[test]
fn an_app_writes_and_reads_only_its_own_folder_under_the_users_grant_with_no_question() {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 1000);
    // One transaction: the chunk and setAppPath, under the grant.
    host.write("shop", "settings.dat", b"sealed bytes").unwrap();
    assert_eq!(host.submitted, vec![(true, vec![PUT_CHUNKS, SET_APP_PATH])]);
    assert!(host.files.contains_key("/apps/shop/settings.dat"));
    assert!(host.presented.is_empty(), "nobody is asked");
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"sealed bytes"[..])
    );
    // The same bytes again: the chunk is there, only the path is set.
    host.write("shop", "copy", b"sealed bytes").unwrap();
    assert_eq!(host.submitted[1], (true, vec![SET_APP_PATH]));
    // Not there: an ordinary answer.
    assert_eq!(host.read("shop", "nothing"), None);
    // ANOTHER APP reads its own folder: shop's file is not there for it, whatever path it gives.
    host.grants.insert("thief".into(), 1000);
    assert_eq!(host.read("thief", "settings.dat"), None);
    assert!(host
        .app(
            "thief",
            "app_read",
            psio::to_pssz(&("../shop/settings.dat".to_string(),))
        )
        .unwrap_err()
        .contains(". or .."));
    assert!(host
        .write("thief", "../shop/settings.dat", b"x")
        .unwrap_err()
        .contains(". or .."));
    host.write("thief", "settings.dat", b"its own").unwrap();
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"sealed bytes"[..])
    );
    assert!(host.files.contains_key("/apps/thief/settings.dat"));
    // Usage, and over the quota: the chain's refusal, and nothing of the transaction stays.
    let usage: Usage = psio::from_pssz(
        &host
            .app("shop", "app_usage", psio::to_pssz(&(0u8,)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        usage,
        Usage {
            granted: true,
            quota: 1000,
            used: 24
        }
    );
    let chunks = host.chunks.len();
    assert!(host
        .write("shop", "big", &[7u8; 2000])
        .unwrap_err()
        .contains("over the quota"));
    assert_eq!(host.chunks.len(), chunks);
    // Too large for one piece; a name kept for compressed files.
    assert!(host
        .write("shop", "huge", &vec![0u8; 1_048_577])
        .unwrap_err()
        .contains("at most 1,048,576"));
    assert!(host
        .write("shop", "a.br", b"x")
        .unwrap_err()
        .contains(".br"));
    // Removed.
    host.app("shop", "app_remove", psio::to_pssz(&("copy".to_string(),)))
        .unwrap();
    assert!(!host.files.contains_key("/apps/shop/copy"));
    // Listed.
    let listed: Option<Vec<ipfs_client_plugin::api::apps::AppEntry>> = psio::from_pssz(
        &host
            .app("shop", "app_list", psio::to_pssz(&(String::new(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        listed
            .unwrap()
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        vec!["settings.dat"]
    );
    // The same app's folder in another account's files: not there is an ordinary answer.
    let other: Option<Vec<u8>> = psio::from_pssz(
        &host
            .app(
                "shop",
                "app_read_of",
                psio::to_pssz(&("bob".to_string(), "settings.dat".to_string())),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(other, None);
}

/// A file of an app's folder whose name begins with `#` (the text of an
/// account's number where its name is hashed: what Mail names a file by)
/// or has one in it. The plugin puts a path in a query as a quoted string
/// and in an action as PSSZ, never in an address: the name goes as it is.
#[test]
fn an_apps_file_whose_name_begins_with_a_hash_sign_or_has_one_in_it_is_written_listed_read_and_removed_by_that_name(
) {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 1000);
    let names = ["#lahl5g6q6hxia", "a#b"];
    for name in names {
        let path = format!("to/{name}");
        host.write("mail", &path, name.as_bytes()).unwrap();
        assert!(
            host.files.contains_key(&format!("/apps/mail/to/{name}")),
            "{:?}",
            host.files.keys()
        );
        assert_eq!(host.read("mail", &path).as_deref(), Some(name.as_bytes()));
        // The same file by the account it is in (`app_read_of`), named by its name.
        let of: Option<Vec<u8>> = psio::from_pssz(
            &host
                .app(
                    "mail",
                    "app_read_of",
                    psio::to_pssz(&("alice".to_string(), path.clone())),
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(of.as_deref(), Some(name.as_bytes()), "{name}");
        // The name with nothing before the `#`, and the name cut at it, are other names: nothing is there.
        assert_eq!(host.read("mail", "to/"), None);
        assert_eq!(host.read("mail", &format!("to/{}", &name[1..])), None);
    }
    // Listed: the folder `to` names both.
    let listed: Option<Vec<ipfs_client_plugin::api::apps::AppEntry>> = psio::from_pssz(
        &host
            .app("mail", "app_list", psio::to_pssz(&("to".to_string(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        listed
            .unwrap()
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        names
    );
    // Removed, each by its name: the other stays.
    host.app(
        "mail",
        "app_remove",
        psio::to_pssz(&("to/#lahl5g6q6hxia".to_string(),)),
    )
    .unwrap();
    assert_eq!(host.files.keys().collect::<Vec<_>>(), ["/apps/mail/to/a#b"]);
    assert_eq!(host.read("mail", "to/#lahl5g6q6hxia"), None);
    host.app(
        "mail",
        "app_remove",
        psio::to_pssz(&("to/a#b".to_string(),)),
    )
    .unwrap();
    assert!(host.files.is_empty());
}

#[test]
fn who_calls_is_the_hosts_word_and_a_view_is_not_an_app() {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 1000);
    // A page (any app's view, this app's own included) is not an app's plugin.
    for from in ["shop/view", VIEW, HOST] {
        let refused = host
            .call_from(
                from,
                "shop",
                "app_write",
                psio::to_pssz(&("x".to_string(), b"y".to_vec())),
            )
            .unwrap_err();
        assert!(
            refused.contains("that app's own plugin"),
            "{from}: {refused}"
        );
    }
    // The Files plugin itself has no app folder of this kind.
    assert!(host
        .call_from(
            "ipfs",
            "ipfs",
            "app_read",
            psio::to_pssz(&("x".to_string(),))
        )
        .unwrap_err()
        .contains("that app's own plugin"));
    // The list, a grant and an end are the Files app's own view's, on a request it started: not an app's plugin's, and not another app's view's.
    for (from, origin) in [
        ("shop", "shop"),
        ("shop/view", "shop"),
        ("ipfs/view", "shop"),
    ] {
        assert!(host
            .call_from(from, origin, "app_folders", psio::to_pssz(&()))
            .unwrap_err()
            .contains("own view"));
        assert!(host
            .call_from(
                from,
                origin,
                "app_set_quota",
                psio::to_pssz(&("shop".to_string(), 1u64 << 30))
            )
            .unwrap_err()
            .contains("own view"));
        assert!(host
            .call_from(
                from,
                origin,
                "grant_answer",
                psio::to_pssz(&("grant-shop".to_string(), 1u64 << 30, true))
            )
            .unwrap_err()
            .contains("own view"));
    }
    assert!(host.submitted.is_empty());
}

#[test]
fn with_no_grant_the_user_is_asked_once_in_the_files_page_and_both_answers_are_kept() {
    let mut host = Host::start();
    // No grant: the request is written down, this app's page is asked for, and the caller is told the user decides.
    let refused = host.write("shop", "settings.dat", b"abc").unwrap_err();
    assert!(
        refused.contains("needs-user") && refused.contains("grant-shop"),
        "{refused}"
    );
    assert_eq!(
        host.presented,
        vec![("request".to_string(), "grant-shop".to_string())]
    );
    assert!(host.submitted.is_empty() && host.files.is_empty());
    let asked: Option<GrantRequest> = psio::from_pssz(
        &host
            .view("grant_request", psio::to_pssz(&("grant-shop".to_string(),)))
            .unwrap(),
    )
    .unwrap();
    let asked = asked.unwrap();
    assert_eq!(
        (asked.app.as_str(), asked.origin.as_str(), asked.bytes),
        ("shop", "shop", 3)
    );
    // The user gives another number than was asked for: the grant is the user's own action, not under any permission.
    host.view(
        "grant_answer",
        psio::to_pssz(&("grant-shop".to_string(), 500u64, true)),
    )
    .unwrap();
    assert_eq!(host.submitted, vec![(false, vec![GRANT])]);
    assert_eq!(host.grants["shop"], 500);
    assert_eq!(host.dismissed, vec!["grant-shop".to_string()]);
    // Delivered again, as the host does: written, with no question.
    host.write("shop", "settings.dat", b"abc").unwrap();
    assert_eq!(host.presented.len(), 1);
    let usage: Usage = psio::from_pssz(
        &host
            .app("shop", "app_request", psio::to_pssz(&(0u8, 9999u64)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        usage,
        Usage {
            granted: true,
            quota: 500,
            used: 3
        }
    );

    // Another app asks and is refused: kept, and not asked about again.
    assert!(host
        .app("nosy", "app_request", psio::to_pssz(&(0u8, 1u64 << 20)))
        .unwrap_err()
        .contains("needs-user"));
    host.view(
        "grant_answer",
        psio::to_pssz(&("grant-nosy".to_string(), 0u64, false)),
    )
    .unwrap();
    assert!(!host.grants.contains_key("nosy"));
    let again = host.write("nosy", "x", b"y").unwrap_err();
    assert!(
        again.contains("declined") && !again.contains("needs-user"),
        "{again}"
    );
    assert_eq!(host.presented.len(), 2);
    // Until the user grants from the Apps list.
    host.view(
        "app_set_quota",
        psio::to_pssz(&("nosy".to_string(), 100u64)),
    )
    .unwrap();
    host.write("nosy", "x", b"y").unwrap();
    // The other tier is not built: said, not pretended.
    assert!(host
        .app("shop", "app_request", psio::to_pssz(&(1u8, 10u64)))
        .unwrap_err()
        .contains("files tier only"));
}

#[test]
fn the_networks_default_grant_needs_no_question_and_the_apps_list_shows_and_ends_everything() {
    let mut host = Host::start();
    host.defaults.insert("home".into(), 65536);
    host.write("home", "preferences", b"ciphertext").unwrap();
    assert!(host.presented.is_empty());
    host.grants.insert("shop".into(), 1000);
    host.write("shop", "a", b"abc").unwrap();
    let list: Vec<AppFolder> =
        psio::from_pssz(&host.view("app_folders", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(
        list.iter()
            .map(|f| (f.app.as_str(), f.granted, f.quota, f.used, f.by_default))
            .collect::<Vec<_>>(),
        vec![
            ("home", true, 65536, 10, true),
            ("shop", true, 1000, 3, false)
        ]
    );
    // Ended with its files, in one transaction.
    host.view("app_end", psio::to_pssz(&("shop".to_string(), true)))
        .unwrap();
    assert_eq!(
        host.submitted.last().unwrap(),
        &(false, vec![REVOKE, UNPIN])
    );
    assert!(
        !host.grants.contains_key("shop")
            && !host
                .files
                .keys()
                .any(|path| path.starts_with("/apps/shop/"))
    );
    // Ended, the files kept: the app's next write is the question again, and its read still answers.
    host.defaults.remove("home");
    assert_eq!(
        host.read("home", "preferences").as_deref(),
        Some(&b"ciphertext"[..])
    );
    assert!(host
        .write("home", "preferences", b"new")
        .unwrap_err()
        .contains("needs-user"));
}

/// `Allowed::Standing`, as hosts read it.
const STANDING: u8 = 2;

#[test]
fn a_write_joins_the_callers_transaction_answers_the_files_id_and_stores_nothing_until_that_is_applied(
) {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 1000);
    let bytes = b"a picture";
    let id = host.write_into("shop", 7, "picture", bytes).unwrap();
    // The id, in binary: the one the store gives these bytes.
    assert_eq!(id, Cid::of_chunk(bytes).to_bytes());
    assert_eq!(Cid::from_bytes(&id), Some(Cid::of_chunk(bytes)));
    // Added to the caller's transaction (the one the broker names), with the word of the
    // standing grant; nothing was submitted here and nobody was asked.
    assert_eq!(
        host.waiting(7),
        vec![(STANDING, PUT_CHUNKS), (STANDING, SET_APP_PATH)]
    );
    assert!(host.submitted.is_empty(), "the opener submits, not Files");
    assert!(host.presented.is_empty());
    assert!(
        host.files.is_empty() && host.chunks.is_empty(),
        "nothing is stored before the caller's transaction is applied"
    );
    // The actions are the caller's own folder's, whatever it is.
    let (_, _, set) = host.joined.last().unwrap().clone();
    let (app, path, said): (AccountNumber, String, String) = psio::from_pssz(&set.data).unwrap();
    assert_eq!(
        (app.to_string().as_str(), path.as_str(), said),
        ("shop", "picture", Cid::of_chunk(bytes).to_string())
    );
    host.submit_joined(7).unwrap();
    assert_eq!(host.read("shop", "picture").as_deref(), Some(&bytes[..]));

    // Bytes the store has: only the path is added.
    host.write_into("shop", 8, "again", bytes).unwrap();
    assert_eq!(host.waiting(8), vec![(STANDING, SET_APP_PATH)]);
    // Another transaction open is another transaction.
    assert!(host.waiting(7).is_empty());

    // What `app_write` refuses is refused here, and nothing is added.
    for (path, bytes, said) in [
        ("../thief/x", &b"x"[..], ". or .."),
        ("", &b"x"[..], "name a file"),
        ("x.br", &b"x"[..], "ending .br"),
        ("big", &vec![0u8; 1_048_577][..], "at most 1,048,576"),
    ] {
        let refusal = host.write_into("shop", 9, path, bytes).unwrap_err();
        assert!(refusal.contains(said), "{path}: {refusal}");
    }
    assert!(host.waiting(9).is_empty());
    // A view, and the Files app itself, are not an app's plugin.
    let body = psio::to_pssz(&("x".to_string(), b"x".to_vec()));
    for from in ["shop/view", VIEW, "ipfs", HOST] {
        let refusal = host
            .call_from(from, "shop", "app_write_into", body.clone())
            .unwrap_err();
        assert!(
            refusal.contains("that app's own plugin"),
            "{from}: {refusal}"
        );
    }
    assert!(host.waiting(9).is_empty());
}

#[test]
fn with_no_grant_a_joined_write_adds_nothing_and_the_user_is_asked_and_a_joined_remove_is_refused()
{
    let mut host = Host::start();
    // No grant: the question, in Files' own page; the caller's transaction gets nothing.
    let refusal = host.write_into("shop", 7, "picture", b"abc").unwrap_err();
    assert!(refusal.contains("yours to decide"), "{refusal}");
    assert_eq!(host.presented.len(), 1);
    assert!(host.joined.is_empty());
    let refusal = host.remove_from("shop", 7, "picture").unwrap_err();
    assert!(refusal.contains("no grant"), "{refusal}");
    assert!(host.joined.is_empty());

    // Granted: the remove joins the transaction, with the word, and takes
    // the file out when the caller's transaction is applied.
    host.grants.insert("shop".into(), 1000);
    host.write("shop", "picture", b"abc").unwrap();
    let submitted = host.submitted.len();
    host.remove_from("shop", 11, "picture").unwrap();
    assert_eq!(host.waiting(11), vec![(STANDING, SET_APP_PATH)]);
    assert_eq!(host.submitted.len(), submitted, "nothing is submitted here");
    assert!(
        host.files.contains_key("/apps/shop/picture"),
        "still there until the caller's transaction is applied"
    );
    let (_, _, set) = host.joined.last().unwrap().clone();
    let (app, path, id): (AccountNumber, String, String) = psio::from_pssz(&set.data).unwrap();
    assert_eq!(
        (app.to_string().as_str(), path.as_str(), id.as_str()),
        ("shop", "picture", "")
    );
    host.submit_joined(11).unwrap();
    assert!(!host.files.contains_key("/apps/shop/picture"));

    // A path that leaves the folder, and no path, are refused.
    assert!(host
        .remove_from("shop", 12, "../other/x")
        .unwrap_err()
        .contains(". or .."));
    assert!(host
        .remove_from("shop", 12, "")
        .unwrap_err()
        .contains("name a file or folder"));
    assert!(host.waiting(12).is_empty());
}

#[test]
fn a_joined_write_or_remove_names_only_the_calling_apps_own_folder_whatever_path_it_is_given() {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 1000);
    host.grants.insert("thief".into(), 1000);
    host.write("shop", "settings.dat", b"the shop's").unwrap();

    // The only path that would name another app's folder leaves the
    // caller's own: refused, and nothing is added to the transaction.
    for path in ["../shop/settings.dat", "x/../../shop/settings.dat", "./x"] {
        let refusal = host.write_into("thief", 7, path, b"mine now").unwrap_err();
        assert!(refusal.contains(". or .."), "{path}: {refusal}");
        let refusal = host.remove_from("thief", 7, path).unwrap_err();
        assert!(refusal.contains(". or .."), "{path}: {refusal}");
    }
    assert!(host.joined.is_empty(), "nothing was added");

    // Any other path is a path INSIDE the caller's folder, whatever it
    // looks like: the action names the calling app (the host's stamp) and
    // no other, and the word is said for that action only.
    for path in ["apps/shop/settings.dat", "/apps/shop/settings.dat"] {
        host.write_into("thief", 8, path, b"mine now").unwrap();
        host.remove_from("thief", 9, path).unwrap();
    }
    // (The chunk rides with each write until a transaction has stored it.)
    assert_eq!(host.joined.len(), 6, "two putChunks and four setAppPath");
    for (_, how, action) in &host.joined {
        assert_eq!(*how, STANDING);
        if action.method == PUT_CHUNKS {
            continue;
        }
        assert_eq!(action.method, SET_APP_PATH);
        let (app, path, _): (AccountNumber, String, String) =
            psio::from_pssz(&action.data).unwrap();
        assert_eq!(
            (app.to_string().as_str(), path.as_str()),
            ("thief", "apps/shop/settings.dat")
        );
    }
    host.submit_joined(8).unwrap();
    assert!(host
        .files
        .contains_key("/apps/thief/apps/shop/settings.dat"));
    // The shop's file is as it was.
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"the shop's"[..])
    );
}

// ---- a file by its content id (gofractally/psibase#2982) ----

#[test]
fn a_file_by_its_id_is_an_apps_plugins_and_a_bad_call_is_refused_before_the_store_is_asked() {
    let mut host = Host::start();
    let file = host.stored(b"a picture");
    // WHO CALLS. Fault caught: a page (any app's, Files' own), the host or
    // Files' own plugin reads a file by its id through this door.
    for from in ["shop/view", VIEW, HOST, "ipfs"] {
        let refused = host.read_id(from, file.to_bytes(), 100).unwrap_err();
        assert!(
            refused.contains("that app's own plugin"),
            "{from}: {refused}"
        );
        assert!(host.by_id.is_empty(), "{from}: the store was asked");
    }
    // NOT A CONTENT ID. Fault caught: 36 bytes of anything are sent to the store.
    let mut not_an_id = file.to_bytes();
    not_an_id[0] = 2;
    for bytes in [[0u8; 36], not_an_id] {
        let refused = host.read_id("shop", bytes, 100).unwrap_err();
        assert_eq!(refused, "that is not a content id");
        assert!(host.by_id.is_empty(), "the store was asked");
    }
    // NOT ONE CHUNK. Fault caught: a file of several chunks, or a folder,
    // is asked for as if its id named bytes. Told apart from "too large"
    // by its words.
    let refused = host
        .read_id("shop", Cid::node(file.digest).to_bytes(), 100)
        .unwrap_err();
    assert!(refused.contains("only where it is one chunk"), "{refused}");
    assert!(!refused.contains("larger"), "{refused}");
    assert!(host.by_id.is_empty(), "the store was asked");
    // NO BOUND, OR ONE OVER THE INTERFACE'S. Fault caught: a caller that
    // says no most, or more than a chunk, has the store asked.
    for most in [0, MAX_READ_ID as u32 + 1, u32::MAX] {
        let refused = host.read_id("shop", file.to_bytes(), most).unwrap_err();
        assert_eq!(refused, "say the most bytes to read: 1 to 1,048,576");
        assert!(host.by_id.is_empty(), "{most}: the store was asked");
    }
    // (The interface's bound itself is a most: nothing is refused for it.)
    assert_eq!(
        host.read_id("shop", file.to_bytes(), MAX_READ_ID as u32),
        Ok(Some(b"a picture".to_vec()))
    );
}

#[test]
fn a_file_by_its_id_is_sized_before_any_byte_of_it_is_fetched() {
    let mut host = Host::start();
    let file = host.stored(&[7u8; 100]);
    // TOO LARGE. Fault caught: the bytes of a file larger than the caller
    // takes are fetched (and then thrown away, or handed over).
    let refused = host.read_id("shop", file.to_bytes(), 99).unwrap_err();
    assert_eq!(refused, "that file is larger than the most asked for");
    assert_eq!(host.by_id, ["size"], "no byte of it was fetched");
    // NOT STORED. Fault caught: a chunk is asked for that the store said
    // it does not have; or "not there" is an error and not an answer.
    let absent = Cid::of_chunk(b"stored by nobody");
    assert_eq!(host.read_id("shop", absent.to_bytes(), 100), Ok(None));
    assert_eq!(host.by_id, ["size"]);
    // THE FILE: one question for its size, one for its bytes, and it is
    // exactly its bytes. A file of exactly `most` bytes is not too large.
    assert_eq!(
        host.read_id("shop", file.to_bytes(), 100),
        Ok(Some(vec![7u8; 100]))
    );
    assert_eq!(host.by_id, ["size", "chunk"]);
}

#[test]
fn a_file_by_its_id_is_taken_from_a_store_that_is_believed_about_nothing() {
    let mut host = Host::start();
    // A STORE THAT SAYS A SMALL SIZE AND SENDS MORE. Fault caught: the
    // size the store said is the only bound, so a caller that takes 10
    // bytes is handed 100.
    let long = [9u8; 100];
    let small = host.stored(b"small");
    host.says.insert(small.digest, 5);
    host.sends.insert(small.digest, long.to_vec());
    let refused = host.read_id("shop", small.to_bytes(), 10).unwrap_err();
    assert_eq!(refused, "that file is larger than the most asked for");
    // A STORE THAT SENDS OTHER BYTES, of a length that is allowed. Fault
    // caught: what the store sends is handed over as the file the id names.
    host.sends.insert(small.digest, b"other".to_vec());
    let refused = host.read_id("shop", small.to_bytes(), 10).unwrap_err();
    assert_eq!(
        refused,
        "the file store sent bytes that are not that file's"
    );
    // (The same file from a store that does not lie.)
    host.says.clear();
    host.sends.clear();
    assert_eq!(
        host.read_id("shop", small.to_bytes(), 10),
        Ok(Some(b"small".to_vec()))
    );
}

#[test]
fn a_file_by_its_id_is_the_same_whoever_is_signed_in_and_asks_and_changes_nothing() {
    // Fault caught: the answer depends on the signed-in account (its
    // files, its grants), or the read needs a grant, a question or a
    // transaction; or the plugin has a rule of its own about who is
    // signed in. (WITH NOBODY SIGNED IN THIS PLAYS A HOST THAT ANSWERS.
    // A node that bills does not: it answers only a request somebody is
    // billed for, and there the read fails as every query does. That is
    // the node's gate, not this plugin's.)
    let mut answers = Vec::new();
    for user in ["alice", "bob", ""] {
        let mut host = Host::start();
        broker::login(plugin, user, "ipfs", "c0ffee");
        host.serve(None);
        let file = host.stored(b"everybody's");
        answers.push(host.read_id("shop", file.to_bytes(), 64));
        assert_eq!(host.by_id, ["size", "chunk"], "as {user:?}");
        assert!(
            host.submitted.is_empty() && host.joined.is_empty(),
            "as {user:?}"
        );
        assert!(host.presented.is_empty(), "as {user:?}: somebody was asked");
        assert!(host.grants.is_empty() && host.files.is_empty());
    }
    assert_eq!(answers, vec![Ok(Some(b"everybody's".to_vec())); 3]);
}

// ---- content ids (gofractally/psibase#2914) ----

/// The id the store has for a file of these bytes, in binary: BY THE
/// STORE'S OWN FUNCTION (`ipfs_core`), never by the interface's `id_of`,
/// which is what is tested against it.
fn id_of_bytes(bytes: &[u8]) -> [u8; 36] {
    Cid::of_chunk(bytes).to_bytes()
}

/// An account whose name is hashed, as it is written: the text of its number.
const HASHED: &str = "#lahl5g6q6hxia";

#[test]
fn a_list_carries_the_content_id_of_each_file_and_each_folder() {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 10_000);
    host.write("shop", "a.dat", b"the first").unwrap();
    host.write("shop", "parts/one", b"part one").unwrap();
    let top = host.list("shop", "").unwrap();
    assert_eq!(
        top.iter()
            .map(|e| (e.name.as_str(), e.kind.as_str(), e.size))
            .collect::<Vec<_>>(),
        // (A folder's size is the bytes of everything under it, its own block included.)
        vec![
            ("a.dat", "file", 9),
            (
                "parts",
                "folder",
                host.entry(&host.files, "/apps/shop/parts").unwrap().tsize
            )
        ]
    );
    // A file's id: the id of its bytes, whose last 32 bytes are their SHA-256.
    assert_eq!(top[0].id, id_of_bytes(b"the first"));
    assert_eq!(top[0].id[..4], [1, 0x55, 0x12, 0x20]);
    assert_eq!(top[0].id[4..], core::sha256(b"the first"));
    // A folder's id: the id of the folder as stored (a node, not a chunk), and not a file's.
    let parts = host.entry(&host.files, "/apps/shop/parts").unwrap().cid;
    assert_eq!(top[1].id, parts.to_bytes());
    assert_eq!(top[1].id[..4], [1, 0x70, 0x12, 0x20]);
    assert_ne!(top[1].id, id_of_bytes(b"part one"));
    // The folder's own list: its file, with that file's id.
    let inside = host.list("shop", "parts").unwrap();
    assert_eq!(inside.len(), 1);
    assert_eq!(inside[0].id, id_of_bytes(b"part one"));
    // An entry the node names by something that is not a content id is a fault, not an entry.
    host.forced = Some((
        "folder(".into(),
        r#"{"folder":{"id":"x","hasNextPage":false,"endCursor":"","entries":[{"name":"a.dat","kind":"file","size":9,"contentType":"","handle":"not-an-id","encoding":""}]}}"#.into(),
    ));
    assert!(host
        .app("shop", "app_list", psio::to_pssz(&(String::new(),)))
        .unwrap_err()
        .contains("not a content id"));
}

#[test]
fn a_folders_id_is_another_when_a_file_two_levels_down_changes_and_the_same_when_nothing_under_it_does(
) {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "kept/2026/letter", b"first text")
        .unwrap();
    host.write("mail", "kept/index", b"index").unwrap();
    host.write("mail", "drafts/one", b"draft").unwrap();
    let ids = |host: &mut Host| -> Vec<[u8; 36]> {
        host.ids_of(
            "mail",
            &[
                ("alice", ""),
                ("alice", "kept"),
                ("alice", "kept/2026"),
                ("alice", "kept/2026/letter"),
                ("alice", "kept/index"),
                ("alice", "drafts"),
            ],
        )
        .unwrap()
        .into_iter()
        .map(|id| id.expect("there"))
        .collect()
    };
    let before = ids(&mut host);
    // The list of the top says the same id for `kept` as the question by place.
    let listed = host.list("mail", "").unwrap();
    let kept = listed.iter().find(|e| e.name == "kept").unwrap();
    assert_eq!((kept.kind.as_str(), kept.id), ("folder", before[1]));

    // A file OUTSIDE `kept` changes: the top's id is another; `kept`'s and everything under it are the same.
    host.write("mail", "drafts/one", b"draft, again").unwrap();
    let outside = ids(&mut host);
    assert_ne!(outside[0], before[0], "the app's folder changed");
    assert_ne!(outside[5], before[5], "drafts changed");
    assert_eq!(outside[1..5], before[1..5], "nothing under kept changed");

    // The same bytes written again two levels down: nothing changed, and no id did.
    host.write("mail", "kept/2026/letter", b"first text")
        .unwrap();
    assert_eq!(ids(&mut host), outside);

    // The file two levels down changes: `kept`'s id is another, and so is every folder above the file.
    host.write("mail", "kept/2026/letter", b"second text")
        .unwrap();
    let after = ids(&mut host);
    assert_ne!(after[1], outside[1], "kept: a file two levels down changed");
    assert_ne!(after[2], outside[2], "kept/2026");
    assert_eq!(after[3], id_of_bytes(b"second text"));
    assert_ne!(after[0], outside[0]);
    // What did not change under it keeps its id; so does the folder beside it.
    assert_eq!(after[4], outside[4], "kept/index");
    assert_eq!(after[5], outside[5], "drafts");
    let listed = host.list("mail", "").unwrap();
    let kept = listed.iter().find(|e| e.name == "kept").unwrap();
    assert_eq!(kept.id, after[1]);

    // Back to the first bytes: the first id again (an id is of the content, not of the write).
    host.write("mail", "kept/2026/letter", b"first text")
        .unwrap();
    assert_eq!(ids(&mut host)[1], before[1]);
}

#[test]
fn ids_are_answered_in_the_order_asked_with_misses_and_repeats_in_one_request() {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "out/a", b"letter a").unwrap();
    host.write("mail", "out/b", b"letter b").unwrap();
    host.put_of("bob", "/apps/mail/out/a", b"bob's a");
    host.put_of("bob", "/apps/shop/secret", b"shop's");
    let folder = host.entry(&host.files, "/apps/mail/out").unwrap().cid;
    let from = host.asked.len();
    let answer = host
        .ids_of(
            "mail",
            &[
                ("alice", "out/b"),
                ("bob", "out/a"),
                ("alice", "out/missing"),
                ("alice", "out/a"),
                ("carol", "out/a"),
                ("alice", "out/b"),
                ("alice", "out"),
                ("bob", "out/b"),
                ("alice", "out/a"),
            ],
        )
        .unwrap();
    assert_eq!(
        answer,
        vec![
            Some(id_of_bytes(b"letter b")),
            Some(id_of_bytes(b"bob's a")),
            None,
            Some(id_of_bytes(b"letter a")),
            // (An account with no files: nothing is there.)
            None,
            // Asked twice, answered twice.
            Some(id_of_bytes(b"letter b")),
            // A folder is answered by its id.
            Some(folder.to_bytes()),
            None,
            Some(id_of_bytes(b"letter a")),
        ]
    );
    // ONE request to the node, for the ids alone: no file was read, no folder listed.
    assert_eq!(host.id_queries(from).len(), 1, "{:?}", &host.asked[from..]);
    assert_eq!(host.asked.len(), from + 1, "{:?}", &host.asked[from..]);

    // One place: the same answers.
    assert_eq!(
        host.id_of("mail", "bob", "out/a").unwrap(),
        Some(id_of_bytes(b"bob's a"))
    );
    assert_eq!(host.id_of("mail", "bob", "out/none").unwrap(), None);
    assert_eq!(host.asked.len(), from + 3);
    // No places: no answers, and nothing to ask the node.
    assert_eq!(host.ids_of("mail", &[]).unwrap(), vec![]);
    assert_eq!(host.asked.len(), from + 3);
}

#[test]
fn a_place_that_cannot_be_one_refuses_the_whole_call_and_nothing_is_asked_or_answered() {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "out/a", b"letter a").unwrap();
    host.put_of("bob", "/apps/shop/secret", b"shop's");
    let from = host.asked.len();
    let seventeen = ["n"; 17].join("/");
    for (bad, why) in [
        (("alice", "../shop/secret"), ". or .."),
        (("alice", "out/./a"), ". or .."),
        (("bob", "out/../../shop/secret"), ". or .."),
        (("alice", seventeen.as_str()), "at most 16 names"),
        (("Not An Account", "out/a"), "is not an account"),
        (("", "out/a"), "is not an account"),
    ] {
        // The place that cannot be one is among places that are there: none of them is answered.
        let refusal = host
            .ids_of("mail", &[("alice", "out/a"), bad, ("alice", "out/a")])
            .unwrap_err();
        assert!(refusal.contains(why), "{bad:?}: {refusal}");
        assert!(refusal.contains("place 2"), "{bad:?}: {refusal}");
        // The same for one place, and for a list of another account's folder.
        assert!(
            host.id_of("mail", bad.0, bad.1).unwrap_err().contains(why),
            "{bad:?}"
        );
        assert!(
            host.folder_of("mail", bad.0, bad.1)
                .unwrap_err()
                .contains(why),
            "{bad:?}"
        );
    }
    assert_eq!(
        host.asked.len(),
        from,
        "nothing was asked of the node: {:?}",
        &host.asked[from..]
    );
    // (The places that are there, alone: answered.)
    assert_eq!(
        host.ids_of("mail", &[("alice", "out/a")]).unwrap(),
        vec![Some(id_of_bytes(b"letter a"))]
    );
}

#[test]
fn at_most_64_places_a_call_and_more_is_refused_not_cut() {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "out/a", b"letter a").unwrap();
    let paths: Vec<String> = (0..65).map(|i| format!("out/{i}")).collect();
    let mut places: Vec<(&str, &str)> = paths.iter().map(|path| ("alice", path.as_str())).collect();
    places[63] = ("alice", "out/a");
    let from = host.asked.len();
    // 64: answered, each at its place, in one request.
    let answer = host.ids_of("mail", &places[..64]).unwrap();
    assert_eq!(answer.len(), 64);
    assert_eq!(answer[63], Some(id_of_bytes(b"letter a")));
    assert!(answer[..63].iter().all(Option::is_none));
    assert_eq!(host.asked.len(), from + 1);
    // 65: refused, the first 64 not answered and nothing asked.
    let refusal = host.ids_of("mail", &places).unwrap_err();
    assert!(refusal.contains("at most 64"), "{refusal}");
    assert_eq!(host.asked.len(), from + 1);
}

#[test]
fn an_account_whose_name_is_hashed_is_the_account_of_a_place_and_of_a_list() {
    let mut host = Host::start();
    let hashed = AccountNumber::from_exact(HASHED).unwrap();
    assert!(hashed.is_hashed() && hashed.to_string() == HASHED);
    host.put_of(HASHED, "/apps/mail/out/a", b"from the hashed");
    host.put_of(
        HASHED,
        "/apps/mail/out/#lahl5g6q6hxib",
        b"to another hashed",
    );
    host.put_of("bob", "/apps/mail/out/a", b"bob's a");
    let from = host.asked.len();
    assert_eq!(
        host.ids_of(
            "mail",
            &[
                (HASHED, "out/a"),
                ("bob", "out/a"),
                (HASHED, "out/#lahl5g6q6hxib"),
                (HASHED, "out/missing"),
            ]
        )
        .unwrap(),
        vec![
            Some(id_of_bytes(b"from the hashed")),
            Some(id_of_bytes(b"bob's a")),
            Some(id_of_bytes(b"to another hashed")),
            None
        ]
    );
    // The account goes to the node as the text of its number, whole (the node reads the number from it).
    let query = host.id_queries(from)[0].clone();
    assert_eq!(
        query
            .matches(&format!(r#"{{account: "{HASHED}", path: "#))
            .count(),
        3,
        "{query}"
    );
    assert_eq!(
        host.id_of("mail", HASHED, "out/a").unwrap(),
        Some(id_of_bytes(b"from the hashed"))
    );
    let folder = host.folder_of("mail", HASHED, "out").unwrap().unwrap();
    let files = host.others[&hashed.value].clone();
    assert_eq!(
        folder.id,
        host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes()
    );
    let listed = folder.entries;
    assert_eq!(
        listed
            .iter()
            .map(|e| (e.name.as_str(), e.id))
            .collect::<Vec<_>>(),
        vec![
            ("#lahl5g6q6hxib", id_of_bytes(b"to another hashed")),
            ("a", id_of_bytes(b"from the hashed")),
        ]
    );
    // A `#` with something that is no number's text after it is not an account.
    assert!(host
        .id_of("mail", "#not a number", "out/a")
        .unwrap_err()
        .contains("is not an account"));
}

#[test]
fn another_accounts_folder_of_the_same_app_is_answered_with_its_id_and_a_file_or_nothing_is_none() {
    let mut host = Host::start();
    host.put_of("bob", "/apps/mail/out/a", b"bob's a");
    host.put_of("bob", "/apps/mail/out/deep/b", b"bob's b");
    host.put_of("bob", "/apps/shop/secret", b"shop's");
    let files = host.others[&AccountNumber::from_exact("bob").unwrap().value].clone();
    let from = host.asked.len();
    let top = host.folder_of("mail", "bob", "").unwrap().unwrap();
    // ONE request answered the folder's id and its entries.
    assert_eq!(host.asked.len(), from + 1, "{:?}", &host.asked[from..]);
    assert_eq!(
        top.id,
        host.entry(&files, "/apps/mail").unwrap().cid.to_bytes()
    );
    let top = top.entries;
    assert_eq!(
        top.iter()
            .map(|e| (e.name.as_str(), e.kind.as_str(), e.id))
            .collect::<Vec<_>>(),
        vec![(
            "out",
            "folder",
            host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes()
        )]
    );
    let out = host.folder_of("mail", "bob", "out").unwrap().unwrap();
    assert_eq!(
        out.id,
        host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes()
    );
    let out = out.entries;
    assert_eq!(
        out.iter()
            .map(|e| (e.name.as_str(), e.kind.as_str(), e.size, e.id))
            .collect::<Vec<_>>(),
        vec![
            ("a", "file", 7, id_of_bytes(b"bob's a")),
            (
                "deep",
                "folder",
                host.entry(&files, "/apps/mail/out/deep").unwrap().tsize,
                host.entry(&files, "/apps/mail/out/deep")
                    .unwrap()
                    .cid
                    .to_bytes()
            ),
        ]
    );
    // No such folder; a path that names a file; an account with no files: none.
    assert_eq!(host.folder_of("mail", "bob", "nothing").unwrap(), None);
    assert_eq!(host.folder_of("mail", "bob", "out/a").unwrap(), None);
    assert_eq!(host.folder_of("mail", "carol", "").unwrap(), None);
}

#[test]
fn the_folder_is_the_calling_apps_by_the_hosts_word_whatever_place_is_named() {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 10_000);
    host.write("shop", "settings.dat", b"sealed bytes").unwrap();
    host.put_of("bob", "/apps/shop/settings.dat", b"bob's shop");
    host.put_of("bob", "/apps/thief/settings.dat", b"bob's thief");
    // The app itself: there.
    assert_eq!(
        host.ids_of(
            "shop",
            &[("alice", "settings.dat"), ("bob", "settings.dat")]
        )
        .unwrap(),
        vec![
            Some(id_of_bytes(b"sealed bytes")),
            Some(id_of_bytes(b"bob's shop"))
        ]
    );
    // ANOTHER APP names the same places: they are places of ITS folder, where shop's files are not.
    let from = host.asked.len();
    assert_eq!(
        host.ids_of(
            "thief",
            &[
                ("alice", "settings.dat"),
                ("bob", "settings.dat"),
                ("alice", "")
            ]
        )
        .unwrap(),
        vec![None, Some(id_of_bytes(b"bob's thief")), None]
    );
    assert_eq!(host.id_of("thief", "alice", "settings.dat").unwrap(), None);
    assert_eq!(host.folder_of("thief", "alice", "").unwrap(), None);
    assert_eq!(host.own_folder("thief", "").unwrap(), None);
    assert_eq!(
        host.folder_of("thief", "bob", "")
            .unwrap()
            .unwrap()
            .entries
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>(),
        vec![id_of_bytes(b"bob's thief")]
    );
    // Every path the node was asked about is under apps/thief.
    assert!(host.asked.len() > from);
    for query in &host.asked[from..] {
        assert!(!query.contains("shop"), "{query}");
        assert_eq!(
            query.matches(r#"path: "/apps/thief"#).count(),
            query.matches("path: ").count(),
            "{query}"
        );
    }
    // No way out of it by a path, for any of the three.
    assert!(host
        .ids_of("thief", &[("alice", "../shop/settings.dat")])
        .unwrap_err()
        .contains(". or .."));
    assert!(host
        .id_of("thief", "alice", "../shop/settings.dat")
        .unwrap_err()
        .contains(". or .."));
    assert!(host
        .folder_of("thief", "alice", "../shop")
        .unwrap_err()
        .contains(". or .."));
    // A view is not an app: the Files page itself has no app's folder to ask about.
    let place = vec![Place {
        account: "alice".into(),
        path: "settings.dat".into(),
    }];
    for (method, body) in [
        ("app_ids_of", psio::to_pssz(&(place,))),
        (
            "app_id_of",
            psio::to_pssz(&("alice".to_string(), "settings.dat".to_string())),
        ),
        (
            "app_folder_of",
            psio::to_pssz(&("alice".to_string(), String::new())),
        ),
        ("app_folder", psio::to_pssz(&(String::new(),))),
    ] {
        assert!(
            host.view(method, body)
                .unwrap_err()
                .contains("that app's own plugin"),
            "{method}"
        );
    }
}

#[test]
fn what_the_node_answers_about_ids_is_checked_and_a_bad_answer_is_a_fault_not_a_miss() {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "out/a", b"letter a").unwrap();
    let places = [("alice", "out/a"), ("alice", "out/b")];
    for (answer, why) in [
        // Fewer answers than places, and more.
        (
            r#"{"ids":["bafkreigh2akiscaildcqabsyg3dfr6chu3fgpregiymsck7e7aqa4s52zy"]}"#,
            "does not match the question",
        ),
        (r#"{"ids":[null,null,null]}"#, "does not match the question"),
        // Something that is not a content id.
        (r#"{"ids":["out/a",null]}"#, "not a content id"),
        (r#"{"ids":["",null]}"#, "not a content id"),
        (r#"{"ids":[7,null]}"#, "not a content id"),
        // No list at all.
        (r#"{"ids":null}"#, "does not match the question"),
        (r#"{"other":[null,null]}"#, "does not match the question"),
    ] {
        host.forced = Some((" ids(".into(), answer.into()));
        let refusal = host.ids_of("mail", &places).unwrap_err();
        assert!(refusal.contains(why), "{answer}: {refusal}");
    }
    host.forced = None;
    assert_eq!(
        host.ids_of("mail", &places).unwrap(),
        vec![Some(id_of_bytes(b"letter a")), None]
    );
}

/// The null account (an empty text reads as number 0) is nobody's: a read
/// of "its" files, and a grant or its end for "it", are refused before
/// the node is asked or sent anything.
#[test]
fn an_empty_account_or_app_is_refused_with_nothing_asked_of_the_node_and_nothing_submitted() {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "out/a", b"letter a").unwrap();
    let (asked, submitted) = (host.asked.len(), host.submitted.len());
    // A file of the same app's folder in "no account's" files.
    let refusal = host
        .app(
            "mail",
            "app_read_of",
            psio::to_pssz(&(String::new(), "out/a".to_string())),
        )
        .unwrap_err();
    assert!(refusal.contains(r#""" is not an account"#), "{refusal}");
    // The Files page's own two that name an app: no grant to nobody, none ended.
    let refusal = host
        .view("app_set_quota", psio::to_pssz(&(String::new(), 500u64)))
        .unwrap_err();
    assert!(refusal.contains(r#""" is not an app"#), "{refusal}");
    for delete in [false, true] {
        let refusal = host
            .view("app_end", psio::to_pssz(&(String::new(), delete)))
            .unwrap_err();
        assert!(refusal.contains(r#""" is not an app"#), "{refusal}");
    }
    assert_eq!(
        host.asked.len(),
        asked,
        "the node was asked: {:?}",
        &host.asked[asked..]
    );
    assert_eq!(host.submitted.len(), submitted, "{:?}", host.submitted);
    // (An account that is one: answered as before.)
    let read: Option<Vec<u8>> = psio::from_pssz(
        &host
            .app(
                "mail",
                "app_read_of",
                psio::to_pssz(&("alice".to_string(), "out/a".to_string())),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(read.as_deref(), Some(&b"letter a"[..]));
}

/// The interface's `id_of` is the store's own id of a file of one chunk:
/// what `ipfs_core` makes for the bytes, what `app_write_into` answers
/// for them, and what `app_ids_of` and a list then answer for the file.
/// So "what I kept is still what is stored" is asked in the store's id.
#[test]
fn the_interfaces_id_of_some_bytes_is_the_id_the_store_gives_the_file_written_from_them() {
    use ipfs_client_plugin::api::apps::{id_of, ID_BYTES, MAX_FILE};
    let mut host = Host::start();
    host.grants.insert("mail".into(), 4_000_000);
    let largest = core::pattern(MAX_FILE);
    let cases: [(&str, &[u8]); 4] = [
        ("out/empty", b""),
        ("out/a", b"letter a"),
        ("out/b", &[0u8; 1000]),
        // The largest file an app's folder takes: still one chunk.
        ("out/largest", &largest),
    ];
    for (at, (path, bytes)) in cases.into_iter().enumerate() {
        let id: [u8; ID_BYTES] = id_of(bytes);
        // The store's own function.
        assert_eq!(id, Cid::of_chunk(bytes).to_bytes(), "{path}");
        assert_eq!(id[..4], [1, 0x55, 0x12, 0x20], "{path}");
        // What the write answers for the same bytes.
        let tx = 100 + at as u64;
        assert_eq!(
            host.write_into("mail", tx, path, bytes).unwrap(),
            id,
            "{path}"
        );
        host.submit_joined(tx).unwrap();
        // What the node then says is stored there, by place and in the list.
        assert_eq!(
            host.ids_of("mail", &[("alice", path)]).unwrap(),
            vec![Some(id)],
            "{path}"
        );
        let name = path.strip_prefix("out/").unwrap();
        let listed = host.list("mail", "out").unwrap();
        assert_eq!(
            listed.iter().find(|e| e.name == name).map(|e| e.id),
            Some(id),
            "{path}"
        );
    }
    // Other bytes at the same place: the kept copy's id is no longer the stored one.
    host.write("mail", "out/a", b"letter a, again").unwrap();
    let now = host.ids_of("mail", &[("alice", "out/a")]).unwrap()[0].unwrap();
    assert_ne!(now, id_of(b"letter a"));
    assert_eq!(now, id_of(b"letter a, again"));
}

// ---- a folder's id WITH its entries (gofractally/psibase#2914, the follow-up) ----

/// What a folder holds, as (name, id), from the store itself.
fn stored(host: &Host, files: &BTreeMap<String, String>, path: &str) -> Vec<(String, [u8; 36])> {
    host.children(files, path)
        .into_iter()
        .map(|entry| (entry.name, entry.cid.to_bytes()))
        .collect()
}

fn answered(folder: &Folder) -> Vec<(String, [u8; 36])> {
    folder
        .entries
        .iter()
        .map(|entry| (entry.name.clone(), entry.id))
        .collect()
}

/// THE RULE: the entries answered are those of exactly the folder whose
/// id is answered. Somebody stores in the folder right after the node
/// answered the plugin's first request: a caller that got the id from
/// one request and the listing from another would hold the entries of
/// AFTER under the id of BEFORE. There is one request, so it cannot.
#[test]
fn a_folder_is_answered_with_its_own_id_from_one_request_whatever_is_stored_right_after() {
    for account in ["alice", "bob", HASHED] {
        let mut host = Host::start();
        host.put_of(account, "/apps/mail/out/a", b"letter a");
        host.put_of(account, "/apps/mail/out/b", b"letter b");
        let files = host.files_of(account).unwrap().clone();
        let before = host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes();
        let entries_before = stored(&host, &files, "/apps/mail/out");
        // Stored between the plugin's first request and any other it might make.
        host.between = vec![(
            account.to_string(),
            "/apps/mail/out/c".to_string(),
            b"letter c".to_vec(),
        )];
        let from = host.asked.len();
        let folder = if account == "alice" {
            host.own_folder("mail", "out")
        } else {
            host.folder_of("mail", account, "out")
        }
        .unwrap()
        .unwrap();
        // The store did change.
        assert!(host.between.is_empty());
        let files = host.files_of(account).unwrap().clone();
        let after = host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes();
        assert_ne!(after, before, "{account}");
        // ONE request, and what it answered is one folder: the one of before, whole.
        assert_eq!(
            host.asked.len(),
            from + 1,
            "{account}: {:?}",
            &host.asked[from..]
        );
        assert_eq!(folder.id, before, "{account}");
        assert_eq!(answered(&folder), entries_before, "{account}");
        assert_eq!(folder.id[..4], [1, 0x70, 0x12, 0x20]);
        // Asked again: the folder of after, whole.
        let folder = host.folder_of("mail", account, "out").unwrap().unwrap();
        assert_eq!(folder.id, after, "{account}");
        assert_eq!(
            answered(&folder),
            stored(&host, &files, "/apps/mail/out"),
            "{account}"
        );
        assert_eq!(folder.entries.len(), 3);
        assert_eq!(
            folder.entries[2],
            AppEntry {
                name: "c".into(),
                kind: "file".into(),
                size: 8,
                id: id_of_bytes(b"letter c"),
            }
        );
    }
}

/// A folder of more entries than one page (200) is read in pages, each
/// of which says the folder's id. Unchanged between them: the whole
/// folder under its id. Changed between two of them: REFUSED, and never
/// the entries of two folders under the id of one.
#[test]
fn a_folder_of_more_than_a_page_is_whole_under_its_id_or_refused_if_it_changed_between_pages() {
    let mut host = Host::start();
    for i in 0..250 {
        host.put_of(
            "bob",
            &format!("/apps/mail/out/{i:03}"),
            format!("letter {i}").as_bytes(),
        );
    }
    let files = host.files_of("bob").unwrap().clone();
    let from = host.asked.len();
    let folder = host.folder_of("mail", "bob", "out").unwrap().unwrap();
    assert_eq!(host.asked.len(), from + 2, "two pages");
    assert_eq!(
        folder.id,
        host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes()
    );
    assert_eq!(folder.entries.len(), 250);
    assert_eq!(answered(&folder), stored(&host, &files, "/apps/mail/out"));

    // Stored after the first page was answered: at the END of the folder
    // (the second page would hold it) and, another time, at its beginning.
    for name in ["zzz", "000-first"] {
        host.between = vec![(
            "bob".to_string(),
            format!("/apps/mail/out/{name}"),
            b"new".to_vec(),
        )];
        let refusal = host.folder_of("mail", "bob", "out").unwrap_err();
        assert!(
            refusal.contains("changed while it was read"),
            "{name}: {refusal}"
        );
        // Asked again, with nothing stored meanwhile: the folder as it is now, whole.
        let files = host.files_of("bob").unwrap().clone();
        let folder = host.folder_of("mail", "bob", "out").unwrap().unwrap();
        assert_eq!(
            folder.id,
            host.entry(&files, "/apps/mail/out").unwrap().cid.to_bytes()
        );
        assert_eq!(answered(&folder), stored(&host, &files, "/apps/mail/out"));
    }
    // The plain listing (`app_list`) is as it was: it answers no folder id and is not refused.
    host.put_of("alice", "/apps/mail/a", b"x");
    assert_eq!(host.list("mail", "").unwrap().len(), 1);
}

#[test]
fn a_folder_of_the_users_own_files_a_file_or_nothing_and_what_the_node_says_is_checked() {
    let mut host = Host::start();
    host.grants.insert("mail".into(), 10_000);
    host.write("mail", "out/a", b"letter a").unwrap();
    host.write("mail", "out/deep/b", b"letter b").unwrap();
    // The app's folder itself, and a folder in it: each with its own id (what `app_ids_of` says of the place).
    for path in ["", "out", "out/deep"] {
        let folder = host.own_folder("mail", path).unwrap().unwrap();
        assert_eq!(
            Some(folder.id),
            host.ids_of("mail", &[("alice", path)]).unwrap()[0],
            "{path:?}"
        );
        let full = format!("/apps/mail/{path}");
        assert_eq!(
            answered(&folder),
            stored(&host, &host.files, full.trim_end_matches('/')),
            "{path:?}"
        );
        // The same folder by the account it is in.
        assert_eq!(host.folder_of("mail", "alice", path).unwrap(), Some(folder));
    }
    // A path that names a file, and one that names nothing: none.
    assert_eq!(host.own_folder("mail", "out/a").unwrap(), None);
    assert_eq!(host.own_folder("mail", "nothing").unwrap(), None);
    // No way out of the app's folder; nobody is nobody's account.
    let from = host.asked.len();
    assert!(host
        .own_folder("mail", "../shop")
        .unwrap_err()
        .contains(". or .."));
    assert!(host
        .folder_of("mail", "", "out")
        .unwrap_err()
        .contains(r#""" is not an account"#));
    assert_eq!(host.asked.len(), from, "nothing was asked of the node");
    // A folder the node names by something that is not a folder's id is a fault, not a folder.
    let raw = Cid::of_chunk(b"letter a");
    for id in ["x".to_string(), String::new(), raw.to_string()] {
        host.forced = Some((
            "folder(".into(),
            format!(
                r#"{{"folder":{{"id":"{id}","hasNextPage":false,"endCursor":"","entries":[]}}}}"#
            ),
        ));
        let refusal = host.own_folder("mail", "out").unwrap_err();
        assert!(
            refusal.contains("not a folder's content id"),
            "{id}: {refusal}"
        );
    }
    // And an entry named by something that is not a content id.
    host.forced = Some((
        "folder(".into(),
        format!(
            r#"{{"folder":{{"id":"{}","hasNextPage":false,"endCursor":"","entries":[{{"name":"a","kind":"file","size":8,"contentType":"","handle":"not-an-id","encoding":""}}]}}}}"#,
            host.entry(&host.files, "/apps/mail/out").unwrap().cid
        ),
    ));
    assert!(host
        .own_folder("mail", "out")
        .unwrap_err()
        .contains("not a content id"));
}

/// gofractally/psibase#3098. Two writers of one file (the same app on two
/// of a person's devices) read it at the same id. The first one's write is
/// taken. The second one's is NOT, and it is answered `Changed` with the id
/// stored now, by either way of arriving there: the plugin's own read
/// before it sends anything, or THE CHAIN'S REFUSAL of the transaction
/// where the other write came between that read and the transaction. It
/// reads again, and its write is taken. Nothing is tried again by the plugin.
#[test]
fn of_two_writers_that_read_the_same_id_the_second_is_answered_changed_reads_again_and_succeeds() {
    let mut host = Host::start();
    host.grants.insert("shop".into(), 1000);
    let path = "/apps/shop/settings.dat";
    let id = files_api::id_of;

    // Nothing is there, and each writer reads that. The first creates.
    assert_eq!(host.file("shop", "settings.dat"), None);
    assert_eq!(
        host.write_if("shop", "settings.dat", b"as first written", None),
        Ok(WriteIf::Written(id(b"as first written")))
    );
    assert_eq!(
        host.submitted,
        vec![(true, vec![PUT_CHUNKS, SET_APP_PATH_IF])],
        "one transaction under the grant: the bytes and the conditional write"
    );
    // The second, which says "none" too: not written, and told what is there.
    assert_eq!(
        host.write_if("shop", "settings.dat", b"a second first", None),
        Ok(WriteIf::Changed(Some(id(b"as first written"))))
    );
    assert_eq!(
        host.files[path],
        Cid::of_chunk(b"as first written").to_string()
    );

    // BOTH READ THE SAME ID, with the bytes it names.
    let one = host.file("shop", "settings.dat").unwrap();
    let two = host.file("shop", "settings.dat").unwrap();
    assert_eq!(one, two);
    assert_eq!(
        (one.id, one.bytes.as_slice()),
        (id(b"as first written"), &b"as first written"[..])
    );

    // The first writes: taken, and the answer is the new file's id.
    assert_eq!(
        host.write_if(
            "shop",
            "settings.dat",
            b"the first one's change",
            Some(one.id)
        ),
        Ok(WriteIf::Written(id(b"the first one's change")))
    );
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"the first one's change"[..])
    );

    // THE SECOND, with the id both read. FOUND BY THE PLUGIN'S OWN READ: `Changed` with the first one's id,
    // and NOTHING IS SENT (no transaction, no bytes stored).
    let (chunks, sent) = (host.chunks.len(), host.submitted.len());
    assert_eq!(
        host.write_if(
            "shop",
            "settings.dat",
            b"the second one's change",
            Some(two.id)
        ),
        Ok(WriteIf::Changed(Some(id(b"the first one's change"))))
    );
    assert_eq!(host.submitted.len(), sent, "nothing was sent");
    assert_eq!(host.chunks.len(), chunks);

    // IT READS AGAIN (the first one's change, at its id), AND ITS WRITE IS TAKEN.
    let again = host.file("shop", "settings.dat").unwrap();
    assert_eq!(
        (again.id, again.bytes.as_slice()),
        (
            id(b"the first one's change"),
            &b"the first one's change"[..]
        )
    );
    assert_eq!(
        host.write_if(
            "shop",
            "settings.dat",
            b"the second one's change",
            Some(again.id)
        ),
        Ok(WriteIf::Written(id(b"the second one's change")))
    );
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"the second one's change"[..])
    );

    // FOUND BY THE CHAIN: the other write comes BETWEEN the plugin's read and its transaction (here: stored
    // right after the plugin's first request is answered). The read passes, the transaction is sent, the chain
    // refuses it in its one fixed refusal, and the answer is `Changed` with the id stored NOW, read after the
    // refusal. One transaction was sent, none after it; nothing of it stays; the file is the other writer's.
    let mine = host.file("shop", "settings.dat").unwrap();
    let (chunks, sent) = (host.chunks.len(), host.submitted.len());
    host.between = vec![("alice".into(), path.into(), b"stored meanwhile".to_vec())];
    assert_eq!(
        host.write_if("shop", "settings.dat", b"mine, too late", Some(mine.id)),
        Ok(WriteIf::Changed(Some(id(b"stored meanwhile"))))
    );
    assert_eq!(
        host.submitted[sent..],
        [(true, vec![PUT_CHUNKS, SET_APP_PATH_IF])],
        "sent once, refused by the chain, and not tried again"
    );
    assert_eq!(
        host.chunks.len(),
        chunks + 1,
        "only the other writer's bytes"
    );
    assert_eq!(
        host.files[path],
        Cid::of_chunk(b"stored meanwhile").to_string()
    );
    // The same race over a file that is taken away meanwhile is not a race the chain refuses differently:
    // a writer that read "none" while another creates between its read and its transaction.
    host.files.remove(path);
    let sent = host.submitted.len();
    host.between = vec![("alice".into(), path.into(), b"created meanwhile".to_vec())];
    assert_eq!(
        host.write_if("shop", "settings.dat", b"mine, too late", None),
        Ok(WriteIf::Changed(Some(id(b"created meanwhile"))))
    );
    assert_eq!(host.submitted.len(), sent + 1);
    // A file that is gone where the writer read one: `Changed`, with none.
    let seen = host.file("shop", "settings.dat").unwrap();
    host.files.remove(path);
    assert_eq!(
        host.write_if("shop", "settings.dat", b"x", Some(seen.id)),
        Ok(WriteIf::Changed(None))
    );
    host.put_of("alice", path, b"created meanwhile");

    // EVERY FAILURE IS A FAILURE, NOT `Changed`. Over the quota, said with the right id:
    let refusal = host
        .write_if("shop", "settings.dat", &[7u8; 2000], Some(seen.id))
        .unwrap_err();
    assert_eq!(refusal.kind(), psibase_client_plugin::kind::CHAIN);
    assert!(refusal.text().contains("over the quota"), "{refusal}");
    // An id that is none: refused here, and nothing is sent.
    let sent = host.submitted.len();
    let refusal = host
        .write_if("shop", "settings.dat", b"x", Some([0u8; 36]))
        .unwrap_err();
    assert!(refusal.text().contains("not a content id"), "{refusal}");
    // A path out of the app's folder; a page instead of the app's plugin.
    let refusal = host
        .write_if("shop", "../home/settings.dat", b"x", None)
        .unwrap_err();
    assert!(refusal.text().contains(". or .."), "{refusal}");
    assert!(host
        .call_from(
            "shop/view",
            "shop",
            "app_write_if",
            psio::to_pssz(&("x".to_string(), b"y".to_vec(), None::<[u8; 36]>)),
        )
        .unwrap_err()
        .contains("that app's own plugin"));
    assert!(host
        .call_from(
            "shop/view",
            "shop",
            "app_file",
            psio::to_pssz(&("x".to_string(),))
        )
        .unwrap_err()
        .contains("that app's own plugin"));
    // No grant: the user is asked, as for `app_write`, and nothing is sent.
    let refusal = host
        .write_if("other", "settings.dat", b"x", None)
        .unwrap_err();
    assert_eq!(refusal.kind(), psibase_client_plugin::kind::NEEDS_USER);
    assert_eq!(host.submitted.len(), sent);
    assert_eq!(
        host.files[path],
        Cid::of_chunk(b"created meanwhile").to_string()
    );

    // Another app's file of the same name is another file: each writer's `was` is of its own folder.
    host.grants.insert("thief".into(), 1000);
    assert_eq!(host.file("thief", "settings.dat"), None);
    assert_eq!(
        host.write_if("thief", "settings.dat", b"its own", Some(seen.id)),
        Ok(WriteIf::Changed(None))
    );
    assert_eq!(
        host.write_if("thief", "settings.dat", b"its own", None),
        Ok(WriteIf::Written(id(b"its own")))
    );
    assert_eq!(
        host.files[path],
        Cid::of_chunk(b"created meanwhile").to_string()
    );

    // THE UNCONDITIONAL WRITE is as it was: it says nothing of what was read and replaces what is there.
    host.write("shop", "settings.dat", b"whoever writes last")
        .unwrap();
    assert_eq!(
        host.submitted.last().unwrap(),
        &(true, vec![PUT_CHUNKS, SET_APP_PATH])
    );
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"whoever writes last"[..])
    );
}

/// THE BYTES THE HOST IS HANDED for `setAppPathIf`, as this plugin packs
/// them (`apps::set_app_path_if_args`, the function the write itself
/// uses), for one fixed example with `was` an id and with none: kept in a
/// file beside the host's reader of those bytes, which is written in
/// another language and has its own test over the same file (Supervisor
/// `ui/src/host/set-app-path-if.vectors.json`, `consent.test.ts`). This
/// test COMPARES the file with what is packed now, so neither side can
/// change what it packs or reads without the other; with `UPDATE_VECTORS`
/// set it writes the file instead.
#[test]
fn the_bytes_of_a_conditional_write_are_the_ones_the_hosts_reader_is_held_to() {
    let app = "shop";
    let path = "settings.dat";
    let id = Cid::of_chunk(b"the file as it is written");
    let was = Cid::of_chunk(b"the file as it was read");
    let number = AccountNumber::from_exact(app).unwrap();
    let hex = |bytes: Vec<u8>| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let some = hex(ipfs_client_plugin::apps::set_app_path_if_args(
        number,
        path,
        &id,
        Some(&was),
    ));
    let none = hex(ipfs_client_plugin::apps::set_app_path_if_args(
        number, path, &id, None,
    ));
    assert_ne!(some, none);
    let text = format!(
        r#"{{
 "_": "Packed by Rust: the arguments of ipfs.setAppPathIf(app, path, id, was) exactly as the Files client plugin sends them (packages/user/Ipfs/client-plugin/src/apps.rs, set_app_path_if_args). Written and compared by that crate's test tests/apps.rs (UPDATE_VECTORS=1 writes); read by consent.test.ts. Not edited by hand.",
 "app": "{app}",
 "path": "{path}",
 "id": "{id}",
 "some": {{ "was": "{was}", "hex": "{some}" }},
 "none": {{ "was": null, "hex": "{none}" }}
}}
"#
    );
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../Supervisor/ui/src/host/set-app-path-if.vectors.json"
    );
    if std::env::var("UPDATE_VECTORS").is_ok() {
        std::fs::write(file, &text).unwrap();
        return;
    }
    let kept = std::fs::read_to_string(file).expect("the vectors file is there");
    assert_eq!(
        kept, text,
        "what the plugin packs for setAppPathIf is not what the host's reader is held to"
    );
}
