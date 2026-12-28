//! Real dispatcher, with a broker fixture for the app-owned actions.
use ipfs_client_api::apps::{Folder, Usage, MAX_FILE};
use ipfs_core::Cid;
use psibase_client_plugin::command::Progress;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{api::args, Applied, Picked};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use pside_client_plugin::__dispatcher as plugin;
use psio::{from_pssz, to_pssz};

const VIEW: &str = "pside/view";
const NAME: &str = "release-abc";
const META: &[u8] = br#"{"account":"alice"}"#;
const INDEX: &[u8] = b"<title>Hello</title>";
const TOTAL: u64 = (META.len() + INDEX.len()) as u64;
type Reply = Result<Vec<u8>, String>;

#[derive(Default)]
struct Host {
    next: u64,
    store: Store,
    writes: Vec<(String, Vec<u8>)>,
    quota: Vec<u64>,
    folder: Option<Folder>,
    approvals: Vec<(u64, String, String)>,
    installations: Vec<appstore_client_api::Modules>,
    cards: Vec<(u64, String, String, appstore_client_api::Listing)>,
    profile: Option<Vec<u8>>,
    denied: bool,
    store_error: Option<String>,
    conflict: bool,
    opened: usize,
    dropped: usize,
    submitted: usize,
    suggested: Vec<String>,
    cancel: bool,
    saved: Vec<u8>,
    selected: Vec<(String, Vec<u8>)>,
    reads: usize,
    prompts: Vec<serde_json::Value>,
    ai_approval: bool,
    finished: bool,
}

impl Host {
    fn new() -> Self {
        Self::login("alice");
        Self::default()
    }

    fn login(account: &str) {
        broker::reset();
        broker::login(plugin, account, "pside", "testchain");
        broker::sent();
    }

    fn call(&mut self, from: &str, origin: &str, method: &str, body: Vec<u8>) -> Reply {
        self.next += 1;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request: self.next,
                from: from.into(),
                origin: Some(origin.into()),
                method: method.into(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        for _ in 0..50 {
            for e in broker::sent() {
                if e.in_reply_to == Some(self.next) {
                    return if e.method == OK {
                        Ok(e.body)
                    } else {
                        Err(from_pssz(&e.body).unwrap())
                    };
                }
                let mut status = OK;
                let body = match (e.to.as_str(), e.method.as_str()) {
                    (HOST, "card_changed") if e.request == 0 => continue,
                    (HOST, "pick_files") => {
                        let a: args::pick_files = from_pssz(&e.body).unwrap();
                        assert!(a.options.folders && !a.options.files && !a.options.multiple);
                        let chosen = self.selected.iter().enumerate()
                            .map(|(id, (path, bytes))| Picked {
                                handle: id as u64 + 1,
                                name: path.rsplit('/').next().unwrap().to_string(),
                                path: format!("chosen/{path}"),
                                size: bytes.len() as u64,
                            }).collect::<Vec<_>>();
                        to_pssz(&chosen)
                    }
                    (HOST, "read_file") => {
                        let a: args::read_file = from_pssz(&e.body).unwrap();
                        self.reads += 1;
                        let data = &self.selected[a.handle as usize - 1].1;
                        let from = (a.offset as usize).min(data.len());
                        let end = (from + a.length as usize).min(data.len());
                        to_pssz(&data[from..end].to_vec())
                    }
                    ("ai", "status") => {
                        let reply = serde_json::json!({"models":[{
                            "model":"chat", "provider":"sample", "connection":"shared", "ready":true
                        }]});
                        to_pssz(&reply.to_string())
                    }
                    ("ai", "infer") => {
                        let (request,): (String,) = from_pssz(&e.body).unwrap();
                        self.prompts.push(serde_json::from_str(&request).unwrap());
                        if self.ai_approval {
                            status = ERROR;
                            to_pssz(&"needs-user: ai request1: Review request".to_string())
                        } else {
                            let reply = serde_json::json!({"choices":[{
                                "message":{"content":"He\u{202e}ll\u{1b}o"}
                            }]});
                            to_pssz(&reply.to_string())
                        }
                    }
                    (HOST, "save_file") => {
                        let a: args::save_file = from_pssz(&e.body).unwrap();
                        self.suggested.push(a.suggested_name);
                        to_pssz(&(!self.cancel).then(|| Picked {
                            handle: 71,
                            name: "chosen.zip".into(),
                            path: "chosen.zip".into(),
                            size: 0,
                        }))
                    }
                    (HOST, "write_file") => {
                        let a: args::write_file = from_pssz(&e.body).unwrap();
                        assert_eq!(a.handle, 71);
                        assert_eq!(a.offset, self.saved.len() as u64);
                        assert!(!self.cancel && !self.finished);
                        self.saved.extend(a.bytes);
                        vec![]
                    }
                    (HOST, "finish_file") => {
                        let a: args::finish_file = from_pssz(&e.body).unwrap();
                        assert_eq!(a.handle, 71);
                        assert!(!self.cancel && !self.finished);
                        self.finished = true;
                        vec![]
                    }
                    (HOST, "table_get") => {
                        let a: args::table_get = from_pssz(&e.body).unwrap();
                        to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    (HOST, "table_apply") => {
                        let a: args::table_apply = from_pssz(&e.body).unwrap();
                        assert!(a.writes.iter().all(|w| w.check));
                        to_pssz(&(!self.conflict && self.store.apply(&a.writes)))
                    }
                    ("ipfs", "app_request") => {
                        let (tier, bytes): (u8, u64) = from_pssz(&e.body).unwrap();
                        assert_eq!(tier, 0);
                        self.quota.push(bytes);
                        to_pssz(&Usage {
                            granted: !self.denied,
                            quota: bytes,
                            used: 0,
                        })
                    }
                    ("ipfs", "app_write") => {
                        self.writes.push(from_pssz(&e.body).unwrap());
                        vec![]
                    }
                    ("ipfs", "app_read") => {
                        let (path,): (String,) = from_pssz(&e.body).unwrap();
                        if path == format!("{NAME}/profile.json") {
                            to_pssz(&self.profile)
                        } else {
                            assert!(!path.ends_with(".wasm"), "No module download on approval");
                            let bytes = self.writes.iter().find(|(p, _)| p == &path);
                            to_pssz(&bytes.map(|(_, bytes)| bytes.clone()))
                        }
                    }
                    ("ipfs", "app_folder") => {
                        let (name,): (String,) = from_pssz(&e.body).unwrap();
                        if self.selected.is_empty() {
                            assert_eq!(name, NAME);
                        } else {
                            assert!(name.starts_with("release-"));
                        }
                        to_pssz(&self.folder)
                    }
                    (HOST, "tx_open") => {
                        self.opened += 1;
                        to_pssz(&44u64)
                    }
                    ("appstore", "request_install") => {
                        let (tx, name, cid, card, modules): (u64, String, String,
                            Option<appstore_client_api::Listing>, appstore_client_api::Modules)
                            = from_pssz(&e.body).unwrap();
                        assert_eq!((tx, name.as_str(), card), (44, NAME, None));
                        self.approvals.push((tx, name, cid));
                        self.installations.push(modules);
                        vec![]
                    }
                    ("appstore", method @ ("request_release" | "request_listing")) => {
                        if method == "request_listing" {
                            self.cards.push(from_pssz(&e.body).unwrap());
                        } else {
                            self.approvals.push(from_pssz(&e.body).unwrap());
                        }
                        if let Some(why) = &self.store_error {
                            status = ERROR;
                            to_pssz(why)
                        } else {
                            vec![]
                        }
                    }
                    (HOST, "tx_submit") => {
                        let a: args::tx_submit = from_pssz(&e.body).unwrap();
                        assert_eq!(a.handle, 44);
                        self.submitted += 1;
                        to_pssz(&Applied {
                            id: "applied".into(),
                            answers: None,
                            block: None,
                        })
                    }
                    (HOST, "tx_drop") => {
                        let a: args::tx_drop = from_pssz(&e.body).unwrap();
                        assert_eq!(a.handle, 44);
                        self.dropped += 1;
                        vec![]
                    }
                    other => panic!("unexpected {other:?}"),
                };
                broker::reply(plugin, e.request, status, body);
            }
        }
        panic!("no reply")
    }

    fn stage(&mut self, path: &str, bytes: &[u8]) -> Reply {
        self.call(
            VIEW,
            "pside",
            "stage",
            stage("alice", NAME, path, bytes, TOTAL),
        )
    }

    fn publish(&mut self) -> Reply {
        self.call(
            VIEW,
            "pside",
            "publish",
            to_pssz(&("alice".to_string(), NAME.to_string())),
        )
    }

    fn assemble(&mut self) -> Cid {
        self.stage("site/index.html", INDEX).unwrap();
        self.stage("psibase.json", META).unwrap();
        let files = [
            (
                "psibase.json".into(),
                Cid::of_chunk(META),
                META.len() as u64,
            ),
            (
                "site/index.html".into(),
                Cid::of_chunk(INDEX),
                INDEX.len() as u64,
            ),
        ];
        let cid = ipfs_core::build_folders(&files, &[])
            .unwrap()
            .pop()
            .unwrap()
            .cid;
        self.folder = Some(Folder {
            id: cid.to_bytes(),
            entries: vec![],
        });
        cid
    }
}

fn stage(user: &str, name: &str, path: &str, bytes: &[u8], total: u64) -> Vec<u8> {
    to_pssz(&(
        user.to_string(),
        name.to_string(),
        path.to_string(),
        bytes.to_vec(),
        total,
    ))
}

#[test]
fn approve_stored_code_and_preserve_plain_folder_ids_after_reload() {
    use psibase::ToServiceSchema;
    let mut host = Host::new();
    let schema = |account| {
        let mut s = psibase::services::common_api::Wrapper::actions_schema();
        s.service = psibase::AccountNumber::from_exact(account).unwrap();
        serde_json::to_vec(&s).unwrap()
    };
    let service = b"\0asm\x01\0\0\0";
    let mut query = service.to_vec();
    query.extend([0, 0xff, 0xff, 3, 1, b'x']);
    query.resize(query.len() + 65_535 - 2, 42);
    let files = [
        ("psibase.json", br#"{"account":"alice","code":{"server/service.wasm":"","server/query.wasm":"+1"}}"#.to_vec()),
        ("site/index.html", INDEX.to_vec()),
        ("server/service.wasm", service.to_vec()),
        ("server/query.wasm", query.clone()),
        ("server/service.schema.json", schema("alice")),
        ("server/query.schema.json", schema("alice+1")),
    ];
    let total = files.iter().map(|(_, data)| data.len() as u64).sum();
    let mut links = Vec::new();
    for (path, bytes) in files {
        host.call(VIEW, "pside", "stage", stage("alice", NAME, path, &bytes, total)).unwrap();
        links.push((path.to_owned(), Cid::of_chunk(&bytes), bytes.len() as u64));
    }
    let cid = ipfs_core::build_folders(&links, &[]).unwrap().pop().unwrap().cid;
    host.folder = Some(Folder { id: cid.to_bytes(), entries: vec![] });
    Host::login("alice");
    assert_eq!(from_pssz::<String>(&host.publish().unwrap()).unwrap(), cid.to_string());
    assert_eq!(host.approvals, [(44, NAME.into(), cid.to_string())]);
    assert_eq!(host.installations[0].hashes, [service.as_slice(), &query].map(|module| {
        ipfs_core::sha256(&psibase::code_not_compressed(module))
    }));
}

#[test]
fn files_grant_and_app_store_release_use_the_exact_snapshot() {
    let mut h = Host::new();
    let cid = h.assemble().to_string();
    assert_eq!(h.quota, [3 * (TOTAL + 64 * 1024); 2]);
    assert_eq!(
        h.writes,
        [
            (format!("{NAME}/site/index.html"), INDEX.to_vec()),
            (format!("{NAME}/psibase.json"), META.to_vec())
        ]
    );
    Host::login("alice");
    assert_eq!(from_pssz::<String>(&h.publish().unwrap()).unwrap(), cid);
    assert_eq!(h.approvals, [(44, NAME.into(), cid)]);
    assert_eq!((h.opened, h.submitted, h.dropped), (1, 1, 0));
}

#[test]
fn reject_wrong_target_foreign_view_or_plugin_before_contacting_files() {
    let mut h = Host::new();
    for (from, origin, user) in [
        (VIEW, "other", "alice"),
        ("other/view", "pside", "alice"),
        ("pside", "pside", "alice"),
        (HOST, "pside", "alice"),
        (VIEW, "pside", "bob"),
    ] {
        assert!(h
            .call(from, origin, "stage", stage(user, NAME, "site/x", b"a", 1))
            .is_err());
        assert!(h
            .call(
                from,
                origin,
                "publish",
                to_pssz(&(user.to_owned(), NAME.to_owned()))
            )
            .unwrap_err()
            .starts_with("refused:"));
    }
    Host::login("");
    assert!(h
        .stage("site/x", b"a")
        .unwrap_err()
        .starts_with("not-signed-in:"));
    assert!(h.quota.is_empty() && h.writes.is_empty());
}

#[test]
fn unsafe_files_and_changed_builds_are_refused_before_upload() {
    let mut h = Host::new();
    for path in [
        "",
        "/index",
        "../index",
        "a//b",
        "a/./b",
        "x\\y",
        "a/..",
        "a.b.br",
        "server/code.wasm",
        "site/.env",
        "site/\0x",
    ] {
        assert!(h.stage(path, b"x").is_err(), "{path}");
    }
    for name in ["", "../escape", "a/b", ".", "a.br", &"x".repeat(256)] {
        assert!(h
            .call(
                VIEW,
                "pside",
                "stage",
                stage("alice", name, "site/x", b"x", 1)
            )
            .is_err());
    }
    assert!(h.stage("psibase.json", br#"{"account":"bob"}"#).is_err());
    assert!(h
        .call(
            VIEW,
            "pside",
            "stage",
            stage(
                "alice",
                NAME,
                "site/x",
                &vec![0; MAX_FILE + 1],
                MAX_FILE as u64 + 1
            )
        )
        .is_err());
    assert!(h.quota.is_empty());
    h.stage("site/x", b"one").unwrap();
    assert!(h.stage("site/x", b"two").is_err());
    assert_eq!(h.writes.len(), 1);
}

#[test]
fn no_permission_or_conflicting_writes_never_become_publishable() {
    let mut h = Host::new();
    h.denied = true;
    assert!(h
        .stage("psibase.json", META)
        .unwrap_err()
        .starts_with("declined:"));
    assert!(h.writes.is_empty());
    h.denied = false;
    h.conflict = true;
    assert!(h.stage("psibase.json", META).is_err());
    assert!(h.publish().is_err());
    assert_eq!(h.opened, 0);
}

#[test]
fn missing_incomplete_or_modified_folders_never_open_a_transaction() {
    let mut h = Host::new();
    h.stage("psibase.json", META).unwrap();
    assert!(h.publish().is_err());
    h.assemble();
    h.folder.as_mut().unwrap().id[35] ^= 1;
    assert!(h.publish().unwrap_err().contains("differs"));
    h.folder = None;
    assert!(h.publish().is_err());
    assert_eq!(h.opened, 0);
}

#[test]
fn refusals_drop_the_transaction_and_preserve_the_owners_message() {
    let mut h = Host::new();
    h.assemble();
    for why in [
        "needs-user: appstore request1: Review release",
        "declined: No",
    ] {
        h.store_error = Some(why.into());
        assert_eq!(h.publish().unwrap_err(), why);
    }
    assert_eq!((h.opened, h.submitted, h.dropped), (2, 0, 2));
}

fn project_request(name: &str, template: Option<&str>) -> Vec<u8> {
    to_pssz(&(name.to_owned(), template.map(str::to_owned)))
}

#[test]
fn the_cli_starter_matches_every_web_template_file_and_is_reproducible() {
    use std::{collections::BTreeMap, fs, io::Read, path::Path};

    fn collect(root: &Path, folder: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for item in fs::read_dir(folder).unwrap() {
            let file = item.unwrap().path();
            if file.is_dir() {
                collect(root, &file, files);
            } else {
                let path = file
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/");
                let bytes = if path.ends_with(".jpg") {
                    fs::read(file).unwrap()
                } else {
                    fs::read_to_string(file)
                        .unwrap()
                        .replace("__ACCOUNT__", "my-7-app")
                        .replace("__MODULE__", "my_7_app")
                        .replace("__APP__", "My7App")
                        .into_bytes()
                };
                let path = path
                    .replace("__MODULE__", "my_7_app")
                    .replace("__APP__", "My7App");
                files.insert(format!("my-7-app/{path}"), bytes);
            }
        }
    }

    let mut h = Host::new();
    Host::login("");
    let templates: Progress = from_pssz(
        &h.call(VIEW, "pside", "cmd_templates", to_pssz(&()))
            .unwrap(),
    )
    .unwrap();
    assert!(templates.done && templates.lines[0].starts_with("react"));
    for template in ["react", "rust", "cpp"] {
        let mut h = Host::new();
        Host::login("");
        let chosen = (template != "react").then_some(template);
        let done: Progress = from_pssz(
            &h.call(
                VIEW,
                "pside",
                "cmd_new",
                project_request("my-7-app", chosen),
            )
            .unwrap(),
        )
        .unwrap();
        assert!(done.done && done.lines[0].contains("chosen.zip"));
        assert_eq!(h.suggested, ["my-7-app.zip"]);
        assert!(h.finished && h.writes.is_empty() && h.quota.is_empty());
        assert_eq!(h.opened, 0);

        let mut other = Host::new();
        other
            .call(
                VIEW,
                "pside",
                "cmd_new",
                project_request("my-7-app", Some(template)),
            )
            .unwrap();
        assert_eq!(other.saved, h.saved);
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../templates")
            .join(template);
        let mut files = BTreeMap::new();
        collect(&root, &root, &mut files);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(h.saved)).unwrap();
        assert_eq!(zip.len(), files.len());
        for (i, (name, contents)) in files.into_iter().enumerate() {
            let mut file = zip.by_index(i).unwrap();
            assert_eq!(file.name().unwrap(), name);
            assert_eq!(file.compression(), zip::CompressionMethod::Stored);
            assert_eq!(file.last_modified(), Some(zip::DateTime::DEFAULT));
            assert_eq!(file.unix_mode().unwrap() & 0o777, 0o644);
            let mut actual = Vec::new();
            file.read_to_end(&mut actual).unwrap();
            assert!(actual == contents, "archive content mismatch for {name}");
        }
    }
}

#[test]
fn foreign_requests_invalid_project_names_and_unknown_templates_never_prompt() {
    let mut h = Host::new();
    for name in [
        "",
        "../escape",
        "a/b",
        "a b",
        "a--b",
        "x-secret",
        "a'",
        "a-",
        "1foo",
        "abcdefghijklmnopqrstuvwxy",
    ] {
        assert!(h
            .call(VIEW, "pside", "cmd_new", project_request(name, None))
            .is_err());
    }
    assert!(h
        .call(
            VIEW,
            "pside",
            "cmd_new",
            project_request("myapp", Some("../../other"))
        )
        .is_err());
    assert!(h
        .call(
            "other/view",
            "other",
            "cmd_new",
            project_request("myapp", None)
        )
        .is_err());
    assert!(h.suggested.is_empty());
    h.cancel = true;
    let result: Progress = from_pssz(
        &h.call(VIEW, "pside", "cmd_new", project_request("myapp", None))
            .unwrap(),
    )
    .unwrap();
    assert!(result.done && result.lines[0].contains("Cancelled"));
    assert!(!h.finished && h.saved.is_empty());
}

#[test]
fn a_plugin_cannot_claim_verification_or_open_the_bundle() {
    let mut h = Host::new();
    let opts = to_pssz(&(Some("/trusted".to_string()), Some("json".to_string())));
    let message = h
        .call(VIEW, "pside", "cmd_verify", opts.clone())
        .unwrap_err();
    assert!(message.contains("psidk verify"));
    assert!(h.call("other/view", "other", "cmd_verify", opts).is_err());
    assert_eq!(h.opened, 0);
    assert!(h.suggested.is_empty() && h.writes.is_empty());
}

#[test]
fn publication_matches_the_profile_in_the_exact_staged_release() {
    let mut h = Host::new();
    let profile = br#"{"name":"Seats","summary":"Dinner planner","category":"tools"}"#;
    let total = TOTAL + profile.len() as u64;
    let mut files = vec![];
    for (path, data) in [
        ("psibase.json", META),
        ("profile.json", profile.as_slice()),
        ("site/index.html", INDEX),
    ] {
        h.call(
            VIEW,
            "pside",
            "stage",
            stage("alice", NAME, path, data, total),
        )
        .unwrap();
        files.push((path.into(), Cid::of_chunk(data), data.len() as u64));
    }
    let cid = ipfs_core::build_folders(&files, &[])
        .unwrap()
        .pop()
        .unwrap()
        .cid;
    h.folder = Some(Folder {
        id: cid.to_bytes(),
        entries: vec![],
    });
    let publish = |h: &mut Host, title: &str| {
        h.call(
            VIEW,
            "pside",
            "publishListing",
            to_pssz(&(
                "alice".to_string(),
                NAME.to_string(),
                title.to_string(),
                "Dinner planner".to_string(),
                "tools".to_string(),
            )),
        )
    };
    h.profile = Some(b"changed".to_vec());
    assert!(publish(&mut h, "Seats")
        .unwrap_err()
        .contains("profile changed"));
    h.profile = Some(profile.to_vec());
    assert!(publish(&mut h, "Other").unwrap_err().contains("differ"));
    assert_eq!(h.opened, 0);
    h.store_error = Some("declined: owner refused".into());
    assert!(publish(&mut h, "Seats")
        .unwrap_err()
        .contains("owner refused"));
    assert_eq!((h.opened, h.submitted, h.dropped), (1, 0, 1));
    h.store_error = None;
    assert_eq!(
        from_pssz::<String>(&publish(&mut h, "Seats").unwrap()).unwrap(),
        cid.to_string()
    );
    assert_eq!((h.opened, h.submitted, h.dropped), (2, 1, 1));
    assert!(h.approvals.is_empty());
    assert_eq!(
        h.cards[1],
        (
            44,
            NAME.to_string(),
            cid.to_string(),
            appstore_client_api::Listing {
                title: "Seats".into(),
                summary: "Dinner planner".into(),
                category: "tools".into()
            }
        )
    );
}

fn command(host: &mut Host, method: &str, args: Vec<u8>) -> Result<Progress, String> {
    let bytes = host.call(VIEW, "pside", method, args)?;
    Ok(from_pssz(&bytes).unwrap())
}

#[test]
fn project_audit_checks_real_tickets_interfaces_and_never_reads_the_ui_module() {
    let mut h = Host::new();
    macro_rules! tickets {
        ($name:literal) => {
            (
                $name.into(),
                include_bytes!(concat!("../../ide/examples/tickets/", $name)).to_vec(),
            )
        };
    }
    h.selected = vec![
        tickets!("pside.json"),
        tickets!("pside.lock"),
        tickets!("psibase.json"),
        tickets!("dependencies.lock"),
        tickets!("deps/accounts/contract.json"),
        tickets!("deps/nft/contract.json"),
        tickets!("deps/tokens/contract.json"),
        tickets!("deps/transact/contract.json"),
        tickets!("deps/verify-r1/contract.json"),
        ("ui/main.tsx".into(), b"not read".to_vec()),
    ];
    let report = command(&mut h, "cmd_audit", to_pssz(&())).unwrap();
    assert!(report.done && report.lines.iter().any(|s| s.contains("transfer")));
    assert_eq!(h.reads, 9);
    h.selected[6].1.push(b' ');
    assert!(command(&mut h, "cmd_deps", to_pssz(&()))
        .unwrap_err()
        .contains("@tokens"));
    assert!(h.writes.is_empty() && h.suggested.is_empty());
}

#[test]
fn only_matching_pins_can_be_exported_to_a_chosen_output() {
    let mut h = Host::new();
    h.selected = vec![
        (
            "pside.json".into(),
            br#"{"entry":"x.tsx","cpp":"x.cpp"}"#.to_vec(),
        ),
        ("x.tsx".into(), vec![1]),
        ("x.cpp".into(), vec![2]),
    ];
    assert!(command(&mut h, "cmd_audit", to_pssz(&()))
        .unwrap_err()
        .contains("Missing pside.lock"));
    assert!(command(&mut h, "cmd_lock", to_pssz(&())).unwrap().done);
    assert_eq!(h.suggested, ["pside.lock"]);
    assert_eq!(h.saved, include_bytes!("../../templates/cpp/pside.lock"));
    h.selected.push(("pside.lock".into(), b"{}".to_vec()));
    assert!(command(&mut h, "cmd_lock", to_pssz(&()))
        .unwrap_err()
        .contains("differs"));
    assert_eq!(h.suggested.len(), 1);
}

fn release(h: &mut Host) -> String {
    h.selected = vec![
        ("site/index.html".into(), INDEX.to_vec()),
        ("psibase.json".into(), META.to_vec()),
    ];
    let tree = h
        .selected
        .iter()
        .map(|(name, data)| (name.clone(), Cid::of_chunk(data), data.len() as u64))
        .collect::<Vec<_>>();
    let cid = ipfs_core::build_folders(&tree, &[])
        .unwrap()
        .pop()
        .unwrap()
        .cid;
    h.folder = Some(Folder {
        id: cid.to_bytes(),
        entries: vec![],
    });
    cid.to_string()
}

fn deploy(h: &mut Host, cid: Option<String>) -> Result<Progress, String> {
    command(h, "cmd_deploy", to_pssz(&("alice".to_string(), cid)))
}

#[test]
fn terminal_deploy_requires_an_exact_preview_and_uses_existing_approval() {
    let mut h = Host::new();
    let cid = release(&mut h);
    let preview = deploy(&mut h, None).unwrap();
    assert!(preview.done && preview.lines.last().unwrap().ends_with(&cid));
    assert!(deploy(&mut h, Some("old".into()))
        .unwrap_err()
        .contains("differs"));
    assert!(h.writes.is_empty() && h.quota.is_empty() && h.opened == 0);
    assert!(!deploy(&mut h, Some(cid.clone())).unwrap().done);
    for _ in 0..2 {
        assert!(!command(&mut h, "cmd_next", to_pssz(&())).unwrap().done);
    }
    assert_eq!(h.writes.len(), 2);
    assert!(command(&mut h, "cmd_next", to_pssz(&())).unwrap().done);
    assert_eq!(h.approvals[0].2, cid);
    assert_eq!((h.opened, h.submitted), (1, 1));
    assert!(command(&mut h, "cmd_next", to_pssz(&())).is_err());
}

#[test]
fn changed_inputs_and_declined_permissions_stop_the_command_without_publishing() {
    let mut h = Host::new();
    let cid = release(&mut h);
    deploy(&mut h, Some(cid.clone())).unwrap();
    h.selected[1].1[0] ^= 1;
    assert!(command(&mut h, "cmd_next", to_pssz(&()))
        .unwrap_err()
        .contains("changed"));
    assert!(command(&mut h, "cmd_next", to_pssz(&())).is_err());
    h.selected[1].1[0] ^= 1;
    h.denied = true;
    deploy(&mut h, Some(cid)).unwrap();
    assert!(command(&mut h, "cmd_next", to_pssz(&()))
        .unwrap_err()
        .contains("declined"));
    assert!(h.writes.is_empty() && h.opened == 0);
}

#[test]
fn terminal_only_asks_ai_for_the_explicit_prompt_and_shared_model() {
    let mut h = Host::new();
    let ask = |model: &str| to_pssz(&(model.to_string(), "Hello!".to_string()));
    assert!(h.call("else/view", "else", "cmd_ask", ask("chat")).is_err());
    assert!(command(&mut h, "cmd_ask", ask("other/chat")).is_err());
    assert!(command(&mut h, "cmd_ask", ask("chat")).is_err());
    assert!(h.prompts.is_empty());
    assert_eq!(
        command(&mut h, "cmd_ask", ask("sample/chat"))
            .unwrap()
            .lines,
        ["Hello"]
    );
    let request = &h.prompts[0];
    assert_eq!(request["connection"], "shared");
    assert_eq!(
        request["input"],
        serde_json::json!({"messages":[{"role":"user","content":"Hello!"}]})
    );
    assert_eq!(h.reads, 0);
}

#[test]
fn command_help_and_fallbacks_distinguish_plugin_and_sdk_work() {
    let mut h = Host::new();
    let help = command(&mut h, "cmd_help", to_pssz(&()))
        .unwrap()
        .lines
        .join("\n");
    assert!(help.contains("deploy RELEASE") && help.contains("psidk verify"));
    assert!(help.contains("locate DIR --module"));
    for name in ["debug", "test_ui", "agent"] {
        let err = command(&mut h, &format!("cmd_{name}"), to_pssz(&())).unwrap_err();
        assert!(err.contains(&format!("psidk {}", name.replace('_', "-"))));
    }
    for method in ["cmd_lock", "cmd_audit", "cmd_deps", "cmd_next"] {
        assert!(h
            .call("else/view", "else", method, to_pssz(&()))
            .unwrap_err()
            .contains("Open PsiDE"));
    }
    assert!(h.reads == 0 && h.opened == 0);
}

#[test]
fn build_preflight_fingerprints_sources_and_never_claims_to_compile() {
    let mut h = Host::new();
    h.selected = vec![
        ("x.tsx".into(), b"Hello".to_vec()),
        (".git/config".into(), b"excluded".to_vec()),
        ("pside.json".into(), br#"{"entry":"x.tsx"}"#.to_vec()),
        ("psibase.json".into(), META.to_vec()),
        (
            "pside.lock".into(),
            include_bytes!("../../templates/react/pside.lock").to_vec(),
        ),
    ];
    let err = command(&mut h, "cmd_build", to_pssz(&())).unwrap_err();
    let expected = serde_json::to_vec(&[3, 2, 4, 0].map(|i| {
        (
            &h.selected[i].0,
            psio::to_hex_lower(ipfs_core::sha256(&h.selected[i].1)),
        )
    }))
    .unwrap();
    let hash = psio::to_hex_lower(ipfs_core::sha256(&expected));
    assert!(
        err.contains(&hash) && err.contains("psidk build") && err.contains("No compilation"),
        "{err}"
    );
    h.selected[0].1.push(1);
    assert!(!command(&mut h, "cmd_build", to_pssz(&()))
        .unwrap_err()
        .contains(&hash));
    h.selected[2].1=br#"{"entry":"x.tsx","components":[{"role":"ui","source":"missing.tsx","language":"tsx"}]}"#.to_vec();
    assert!(command(&mut h, "cmd_build", to_pssz(&()))
        .unwrap_err()
        .contains("component source"));
    let reads = h.reads;
    h.selected.push(("private.key".into(), vec![1]));
    assert!(command(&mut h, "cmd_build", to_pssz(&()))
        .unwrap_err()
        .contains("key material"));
    assert_eq!(h.reads, reads);
    assert!(h.writes.is_empty() && h.suggested.is_empty() && h.opened == 0);
}

#[test]
fn pinned_libraries_use_relative_names_in_the_sdk_fingerprint() {
    let mut h = Host::new();
    let source = b"pub fn test(){}";
    let hash = psio::to_hex_lower(ipfs_core::sha256(source));
    let list = serde_json::to_vec(&[("src/lib.rs", hash)]).unwrap();
    let digest = psio::to_hex_lower(ipfs_core::sha256(&list));
    let lock = serde_json::json!({"format":1,"interfaces":{},"libraries":{"math":{"publisher":"alice","sha256":digest}}});
    h.selected = vec![
        (
            "dependencies.lock".into(),
            serde_json::to_vec(&lock).unwrap(),
        ),
        ("libraries/math/src/lib.rs".into(), source.to_vec()),
    ];
    let report = command(&mut h, "cmd_deps", to_pssz(&())).unwrap();
    assert!(report.lines.iter().any(|s| s.contains(&digest)));
    h.selected[1].0 = "libraries/math/src/renamed.rs".into();
    assert!(command(&mut h, "cmd_deps", to_pssz(&()))
        .unwrap_err()
        .contains("modified library"));
}

#[test]
fn publication_preview_includes_source_snapshot_and_refuses_unrelated_files() {
    let mut h = Host::new();
    let previous = release(&mut h);
    h.selected
        .push(("source/pside.json".into(), b"{}".to_vec()));
    let preview = deploy(&mut h, None).unwrap();
    assert!(preview
        .lines
        .iter()
        .any(|s| s.contains("source/pside.json")));
    assert!(!preview.lines.last().unwrap().ends_with(&previous));
    h.selected
        .push(("unrelated.txt".into(), b"private".to_vec()));
    assert!(deploy(&mut h, None).is_err());
    assert!(h.writes.is_empty() && h.opened == 0);
}

#[test]
fn appended_or_truncated_files_cannot_pass_review_even_with_a_matching_prefix() {
    let mut h = Host::new();
    for size in [META.len() + 1, META.len() - 1] {
        let cid = release(&mut h);
        deploy(&mut h, Some(cid)).unwrap();
        h.selected[1].1.resize(size, b' ');
        assert!(command(&mut h, "cmd_next", to_pssz(&()))
            .unwrap_err()
            .contains("changed size"));
    }
    assert!(h.writes.is_empty() && h.opened == 0);
}

#[test]
fn ai_prompt_keeps_the_permission_request_for_the_interactive_host() {
    let mut h = Host::new();
    h.ai_approval = true;
    let input = to_pssz(&("sample/chat".to_string(), "Hello".to_string()));
    let error = command(&mut h, "cmd_ask", input).unwrap_err();
    assert!(error.starts_with("needs-user: ai request1:"));
    assert!(error.contains("interactive"));
    assert_eq!(h.prompts.len(), 1);
}

#[test]
fn efficiency_runs_the_disposable_chain_without_selecting_files_or_transactions() {
    let mut h = Host::new();
    let input = to_pssz(&("tickets".to_string(), None::<String>));
    let report = command(&mut h, "cmd_efficiency", input).unwrap();
    assert!(report.done && report.lines.iter().any(|s| s.contains("Data efficiency")));
    assert!(h.opened == 0 && h.reads == 0 && h.writes.is_empty());
}

#[test]
fn unsupported_service_sets_do_not_stage_as_a_plain_site() {
    let mut h = Host::new();
    release(&mut h);
    h.selected.push(("server/verify-tkt.wasm".into(), Vec::new()));
    assert!(deploy(&mut h, None).unwrap_err().contains("Multi-account"));
    h.selected.pop();
    h.selected.push(("server/service.wasm".into(), Vec::new()));
    assert!(deploy(&mut h, None).unwrap_err().contains("matching Wasm"));
    assert!(h.writes.is_empty() && h.opened == 0 && h.quota.is_empty());
}
