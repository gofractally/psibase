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
                        assert_eq!(name, NAME);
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
fn unpatched_hosts_cannot_claim_verification_or_open_the_bundle() {
    let mut h = Host::new();
    let opts = to_pssz(&(Some("/trusted".to_string()), Some("json".to_string())));
    let message = h
        .call(VIEW, "pside", "cmd_verify", opts.clone())
        .unwrap_err();
    assert!(message.contains("local PsiDE verification"));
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
