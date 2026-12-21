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
use ipfs_client_plugin::api::apps::{AppFolder, GrantRequest, Usage, MAX_READ_ID};
use ipfs_core::{self as core, Cid, Digest};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use std::collections::BTreeMap;

const VIEW: &str = "ipfs/view";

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
    /// Every transaction: (under a permission?, the actions' names).
    submitted: Vec<(bool, Vec<String>)>,
    /// What was added to transactions other plugins opened: (handle, the
    /// word said for it: `Allowed` as a number, the action). Not applied
    /// until the opener submits (`submit_joined`).
    joined: Vec<(u64, u8, Action)>,
    presented: Vec<(String, String)>,
    dismissed: Vec<String>,
    next: u64,
    /// What the store was asked about a file by its id, in order: "size"
    /// (the small row), "chunk" (its bytes).
    asked: Vec<&'static str>,
    /// A STORE THAT LIES: the size it says of a chunk in place of the
    /// true one, and the bytes it sends in place of the chunk's.
    says: BTreeMap<Digest, u64>,
    sends: BTreeMap<Digest, Vec<u8>>,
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

    fn query(&self, query: &str) -> String {
        let data = if query.contains("appFolder(") {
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
            match self.files.get(&path).filter(|_| account == "alice") {
                Some(handle) => format!(
                    r#"{{"resolve":{{"kind":"file","handle":"{handle}","contentType":"application/octet-stream","encoding":""}}}}"#
                ),
                None => r#"{"resolve":null}"#.to_string(),
            }
        } else if query.contains("folder(") {
            let path = arg(query, "path");
            let prefix = format!("{path}/");
            let entries: Vec<String> = self.files.keys().filter_map(|file| file.strip_prefix(&prefix)).filter(|name| !name.contains('/')).map(|name| format!(r#"{{"name":"{name}","kind":"file","size":3,"contentType":"","handle":"","encoding":""}}"#)).collect();
            if entries.is_empty() {
                r#"{"folder":null}"#.to_string()
            } else {
                format!(
                    r#"{{"folder":{{"id":"x","hasNextPage":false,"endCursor":"","entries":[{}]}}}}"#,
                    entries.join(",")
                )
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
            match action.method.as_str() {
                "putChunks" => {
                    let (list, tier): (Vec<ipfs::ChunkIn>, u8) =
                        psio::from_pssz(&action.data).unwrap();
                    assert_eq!(
                        tier,
                        core::OBJECTIVE,
                        "an app's file is kept where every node has it"
                    );
                    for chunk in list {
                        assert_eq!(core::sha256(&chunk.data), chunk.hash);
                        chunks.insert(chunk.hash, chunk.data);
                    }
                }
                "setAppPath" => {
                    let (app, path, id): (AccountNumber, String, String) =
                        psio::from_pssz(&action.data).unwrap();
                    let app = app.to_string();
                    let Some(quota) = grants.get(&app).or(self.defaults.get(&app)).copied() else {
                        return Err("chain: that app has no grant to store in your files".into());
                    };
                    let full = format!("/apps/{app}/{path}");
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
                "grant" => {
                    let (app, quota): (AccountNumber, u64) = psio::from_pssz(&action.data).unwrap();
                    grants.insert(app.to_string(), quota);
                }
                "revoke" => {
                    let (app,): (AccountNumber,) = psio::from_pssz(&action.data).unwrap();
                    grants.remove(&app.to_string());
                }
                "unpin" => {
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
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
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
                        let query = String::from_utf8(request.body).unwrap();
                        if query.contains("stat(") {
                            self.asked.push("size");
                        }
                        let answer = self.query(&query);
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
                        self.asked.push("chunk");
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
                            .push((under, actions.iter().map(|a| a.method.clone()).collect()));
                        match self.apply(&actions) {
                            Ok(()) => psio::to_pssz(&Applied {
                                id: format!("tx{}", self.submitted.len()),
                                block: Some(Stamp {
                                    number: 41,
                                    id: String::new(),
                                }),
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
    fn write_into(
        &mut self,
        app: &str,
        tx: u64,
        path: &str,
        bytes: &[u8],
    ) -> Result<[u8; 36], String> {
        self.app(
            app,
            "app_write_into",
            psio::to_pssz(&(tx, path.to_string(), bytes.to_vec())),
        )
        .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    /// `app_read_id` as `from` calls it. The store's log is begun anew.
    fn read_id(&mut self, from: &str, id: [u8; 36], most: u32) -> Result<Option<Vec<u8>>, String> {
        self.asked.clear();
        self.call_from(from, "shop", "app_read_id", psio::to_pssz(&(id, most)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    /// A chunk the store holds, in nobody's folder: its id.
    fn stored(&mut self, bytes: &[u8]) -> Cid {
        let cid = Cid::of_chunk(bytes);
        self.chunks.insert(cid.digest, bytes.to_vec());
        cid
    }
    fn remove_from(&mut self, app: &str, tx: u64, path: &str) -> Result<Vec<u8>, String> {
        self.app(
            app,
            "app_remove_from",
            psio::to_pssz(&(tx, path.to_string())),
        )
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
    /// What waits in `tx`: (the word, the action's name).
    fn waiting(&self, tx: u64) -> Vec<(u8, String)> {
        self.joined
            .iter()
            .filter(|(handle, _, _)| *handle == tx)
            .map(|(_, how, action)| (*how, action.method.clone()))
            .collect()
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
    assert_eq!(
        host.submitted,
        vec![(
            true,
            vec!["putChunks".to_string(), "setAppPath".to_string()]
        )]
    );
    assert!(host.files.contains_key("/apps/shop/settings.dat"));
    assert!(host.presented.is_empty(), "nobody is asked");
    assert_eq!(
        host.read("shop", "settings.dat").as_deref(),
        Some(&b"sealed bytes"[..])
    );
    // The same bytes again: the chunk is there, only the path is set.
    host.write("shop", "copy", b"sealed bytes").unwrap();
    assert_eq!(host.submitted[1], (true, vec!["setAppPath".to_string()]));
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
    assert_eq!(host.submitted, vec![(false, vec!["grant".to_string()])]);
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
        &(false, vec!["revoke".to_string(), "unpin".to_string()])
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
    // Added to the caller's transaction (its handle), with the word of the
    // standing grant; nothing was submitted here and nobody was asked.
    assert_eq!(
        host.waiting(7),
        vec![
            (STANDING, "putChunks".to_string()),
            (STANDING, "setAppPath".to_string())
        ]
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
    assert_eq!(host.waiting(8), vec![(STANDING, "setAppPath".to_string())]);
    // Another transaction's handle is another transaction.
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
    let body = psio::to_pssz(&(9u64, "x".to_string(), b"x".to_vec()));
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
    assert_eq!(host.waiting(11), vec![(STANDING, "setAppPath".to_string())]);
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
        if action.method == "putChunks" {
            continue;
        }
        assert_eq!(action.method, "setAppPath");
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
        assert!(host.asked.is_empty(), "{from}: the store was asked");
    }
    // NOT A CONTENT ID. Fault caught: 36 bytes of anything are sent to the store.
    let mut not_an_id = file.to_bytes();
    not_an_id[0] = 2;
    for bytes in [[0u8; 36], not_an_id] {
        let refused = host.read_id("shop", bytes, 100).unwrap_err();
        assert_eq!(refused, "that is not a content id");
        assert!(host.asked.is_empty(), "the store was asked");
    }
    // NOT ONE CHUNK. Fault caught: a file of several chunks, or a folder,
    // is asked for as if its id named bytes. Told apart from "too large"
    // by its words.
    let refused = host
        .read_id("shop", Cid::node(file.digest).to_bytes(), 100)
        .unwrap_err();
    assert!(refused.contains("only where it is one chunk"), "{refused}");
    assert!(!refused.contains("larger"), "{refused}");
    assert!(host.asked.is_empty(), "the store was asked");
    // NO BOUND, OR ONE OVER THE INTERFACE'S. Fault caught: a caller that
    // says no most, or more than a chunk, has the store asked.
    for most in [0, MAX_READ_ID as u32 + 1, u32::MAX] {
        let refused = host.read_id("shop", file.to_bytes(), most).unwrap_err();
        assert_eq!(refused, "say the most bytes to read: 1 to 1,048,576");
        assert!(host.asked.is_empty(), "{most}: the store was asked");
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
    assert_eq!(host.asked, ["size"], "no byte of it was fetched");
    // NOT STORED. Fault caught: a chunk is asked for that the store said
    // it does not have; or "not there" is an error and not an answer.
    let absent = Cid::of_chunk(b"stored by nobody");
    assert_eq!(host.read_id("shop", absent.to_bytes(), 100), Ok(None));
    assert_eq!(host.asked, ["size"]);
    // THE FILE: one question for its size, one for its bytes, and it is
    // exactly its bytes. A file of exactly `most` bytes is not too large.
    assert_eq!(
        host.read_id("shop", file.to_bytes(), 100),
        Ok(Some(vec![7u8; 100]))
    );
    assert_eq!(host.asked, ["size", "chunk"]);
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
        assert_eq!(host.asked, ["size", "chunk"], "as {user:?}");
        assert!(
            host.submitted.is_empty() && host.joined.is_empty(),
            "as {user:?}"
        );
        assert!(host.presented.is_empty(), "as {user:?}: somebody was asked");
        assert!(host.grants.is_empty() && host.files.is_empty());
    }
    assert_eq!(answers, vec![Ok(Some(b"everybody's".to_vec())); 3]);
}
