//! Real dispatcher, with a broker fixture for the app-owned actions.
use ipfs_client_api::apps::{Folder, Usage, MAX_FILE};
use ipfs_core::Cid;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{api::args, Applied};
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
    denied: bool,
    store_error: Option<String>,
    conflict: bool,
    opened: usize,
    dropped: usize,
    submitted: usize,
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
                    ("ipfs", "app_folder") => {
                        let (name,): (String,) = from_pssz(&e.body).unwrap();
                        assert_eq!(name, NAME);
                        to_pssz(&self.folder)
                    }
                    (HOST, "tx_open") => {
                        self.opened += 1;
                        to_pssz(&44u64)
                    }
                    ("appstore", "request_release") => {
                        self.approvals.push(from_pssz(&e.body).unwrap());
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
fn files_grant_and_app_store_release_use_the_exact_snapshot() {
    let mut h = Host::new();
    let cid = h.assemble().to_string();
    assert_eq!(h.quota, [TOTAL + 64 * 1024, TOTAL + 64 * 1024]);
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
