//! THE DUMMY HOOKS: made-up accounts, apps, hosts and transactions, for
//! looking at the screens before anything answers them (`clpsi settings
//! --mock <scenario>`, `clpsi settings screens`). Nothing here reads a
//! file, a socket or the clock: the same scenario is the same screen
//! every time.
//!
//! Scenarios: `empty` (a new account: nothing asked, nothing signed, the
//! vault locked) · `typical` (the web review's own made-up data:
//! `packages/user/Home/ui/src/data/dummy.ts`) · `heavy` (many apps, long
//! names, limits reached, every outcome in the log, tests that failed, a
//! list that could not be written).
//!
//! A change made here changes this value and nothing else: it is gone
//! when the command ends.

use super::hooks::*;
use super::spend::{DAY, HOUR, WEEK};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    Empty,
    Typical,
    Heavy,
    /// The typical account, with only what the WEB's real hooks answer
    /// today (Home `real.ts`): the settings record, and nothing counted,
    /// logged, published or connected (`stubs.ts`). What a terminal shows
    /// once it can open the record and nothing else has been built.
    AsWeb,
}

impl Scenario {
    pub const ALL: [Scenario; 4] = [
        Scenario::Empty,
        Scenario::Typical,
        Scenario::Heavy,
        Scenario::AsWeb,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Scenario::Empty => "empty",
            Scenario::Typical => "typical",
            Scenario::Heavy => "heavy",
            Scenario::AsWeb => "as-web",
        }
    }
    pub fn of(name: &str) -> Option<Scenario> {
        Scenario::ALL.into_iter().find(|one| one.name() == name)
    }
}

/// 2026-12-13 15:20:00 UTC, in milliseconds: the dummy's "now".
pub const NOW: i64 = 1_797_175_200_000;
const MIN: i64 = 60_000;
const H: i64 = 3_600_000;

pub struct Dummy {
    look: Look,
    kept: bool,
    favourites: Option<Vec<String>>,
    grants: Grants,
    keys: Vec<KeyRow>,
    spends: Vec<Spend>,
    all: SpendAll,
    proposed: Limit,
    keeping: Keeping,
    describe_first: bool,
    rows: Vec<ActivityRow>,
    staged: Vec<Staged>,
    connections: Connections,
    outside: Vec<OutsideLine>,
    vault: Vault,
    signed_in: bool,
    /// Only what the web's real hooks answer today.
    as_web: bool,
    /// The minutes east of UTC that times are shown in.
    pub offset: i32,
    /// The made-up vault's made-up password.
    password: String,
}

/// The password of the dummy's vault, where it has one.
pub const PASSWORD: &str = "correct horse";

const DESCRIBED: [Described; 4] = [
    Described::Described,
    Described::None,
    Described::Pending,
    Described::Gone,
];

fn limit(budget: &str, per: u64, rate: Option<u32>, ask: bool) -> Limit {
    Limit {
        budget: budget.into(),
        per,
        rate,
        ask,
    }
}
fn grant(app: &str, name: &str, on: bool) -> GrantRow {
    GrantRow {
        app: app.into(),
        name: name.into(),
        on,
    }
}
fn spend(app: &str, name: &str, limit: Option<Limit>, spent: &str, ends_h: i64) -> Spend {
    Spend {
        app: app.into(),
        name: name.into(),
        approved: limit.is_some(),
        spent: Some(spent.into()),
        period_ends: limit.as_ref().map(|_| NOW + ends_h * H),
        limit,
    }
}
fn action(sender: &str, service: &str, method: &str) -> ActionName {
    ActionName {
        sender: sender.into(),
        service: service.into(),
        method: method.into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn row(
    id: &str,
    ago_min: i64,
    app: &str,
    via: &str,
    actions: &[(&str, &str)],
    outcome: Outcome,
    let_through: LetThrough,
    used: Option<&str>,
) -> ActivityRow {
    let settled = matches!(outcome, Outcome::Applied | Outcome::ChainRefused);
    ActivityRow {
        id: id.into(),
        at_ms: NOW - ago_min * MIN,
        account: "alice".into(),
        app: app.into(),
        via: via.into(),
        device: "this terminal (clpsi on mac-studio)".into(),
        tx_id: (!matches!(outcome, Outcome::RefusedLocal | Outcome::RefusedPerson)).then(|| {
            format!(
                "{:08x}c41d7be09a6f2f53e18a7d0b94c6e5a1f3027b8d9c64e0a1b2c3d4{:04}",
                (ago_min as u64).wrapping_mul(2_654_435_761) % 0xffff_ffff,
                ago_min % 10000
            )
        }),
        expires_s: (NOW - ago_min * MIN) / 1000 + 30,
        let_through,
        estimate: used.map(|used| used.to_string()),
        used: settled.then(|| used.map(|used| used.to_string())).flatten(),
        block: (outcome == Outcome::Applied).then_some(48_201_337 - ago_min as u64 * 60),
        outcome,
        why: match outcome {
            Outcome::RefusedLocal => Some(format!(
                "@{app} had used its budget for the day, and you were not there to ask."
            )),
            _ => None,
        },
        refusal: (outcome == Outcome::ChainRefused).then(|| {
            "tokens: insufficient balance: alice has 0.4000 PSI, the transfer is 2.0000 PSI"
                .to_string()
        }),
        payer: "alice".into(),
        cpu_us: settled.then_some(412 + (ago_min as u64 % 7) * 31),
        actions: actions
            .iter()
            .map(|(service, method)| action("alice", service, method))
            .collect(),
        appended: Vec::new(),
    }
}

fn staged(
    id: u32,
    proposer: &str,
    actions: &[(&str, &str, &str, &str)],
    needed: &[&str],
    accepted: &[&str],
    rejected: &[&str],
) -> Staged {
    Staged {
        id,
        txid: format!("{id:0>4}9be1f6d2a7c4e8035b1d6fa2907c3e4d5a6b7c8d9e0f1a2b3c4d5e6f708192"),
        propose_block: 48_190_000 + id as u64,
        propose_date_ms: NOW - (id as i64) * 7 * H,
        proposer: proposer.into(),
        auto_exec: id % 2 == 0,
        actions: actions
            .iter()
            .map(|(sender, service, method, args)| {
                (
                    action(sender, service, method),
                    (!args.is_empty()).then(|| args.to_string()),
                )
            })
            .collect(),
        needed: needed.iter().map(|s| s.to_string()).collect(),
        accepted: accepted.iter().map(|s| s.to_string()).collect(),
        rejected: rejected.iter().map(|s| s.to_string()).collect(),
        enough: false,
        state: StagedState::Open,
    }
}

impl Dummy {
    pub fn new(scenario: Scenario) -> Dummy {
        let all = |spent: &str, ends: Option<i64>| SpendAll {
            budget: "5".into(),
            per: DAY,
            spent: Some(spent.into()),
            period_ends: ends,
            ask_above: "0.1".into(),
        };
        let no_host = HostRelay {
            name: None,
            offered: false,
            failure: None,
        };
        let empty = Dummy {
            look: Look::Auto,
            kept: true,
            favourites: None,
            grants: Grants::default(),
            keys: vec![],
            spends: vec![],
            all: all("0.00", None),
            proposed: limit("1", DAY, Some(10), false),
            keeping: Keeping {
                days: 90,
                entries: 5000,
                held: Some(0),
                shared: false,
            },
            describe_first: false,
            rows: vec![],
            staged: vec![],
            connections: Connections {
                relays: Relays {
                    servers: vec![],
                    first: First::Host,
                    relay_only: false,
                },
                host: no_host,
                synced: true,
                tests: vec![],
            },
            outside: vec![],
            vault: Vault {
                key: Some("alice".into()),
                status: VaultStatus {
                    has_password: false,
                    locked: true,
                    idle_seconds: 900,
                    seconds_left: None,
                    wrong_tries: 0,
                },
                gated: true,
                idle_from: None,
            },
            signed_in: true,
            as_web: false,
            offset: 0,
            password: PASSWORD.into(),
        };
        match scenario {
            Scenario::Empty => empty,
            Scenario::AsWeb => Dummy {
                as_web: true,
                ..Dummy::new(Scenario::Typical)
            },
            Scenario::Typical => {
                let mut rows = vec![
                    row(
                        "a7",
                        78,
                        "chat",
                        "chat",
                        &[("chat", "post")],
                        Outcome::Applied,
                        LetThrough::Budget,
                        Some("0.0021"),
                    ),
                    row(
                        "a6",
                        131,
                        "forum",
                        "forum",
                        &[("forum", "reply"), ("forum", "like")],
                        Outcome::Applied,
                        LetThrough::Budget,
                        Some("0.0040"),
                    ),
                    row(
                        "a5",
                        190,
                        "mail",
                        "mail",
                        &[("mail", "send")],
                        Outcome::Pushed,
                        LetThrough::Sheet,
                        Some("0.0033"),
                    ),
                    row(
                        "a4",
                        20 * 60 + 5,
                        "tokens",
                        "tokens",
                        &[("tokens", "credit")],
                        Outcome::ChainRefused,
                        LetThrough::Sheet,
                        Some("0.0012"),
                    ),
                    row(
                        "a3",
                        22 * 60,
                        "psitube",
                        "ipfs",
                        &[("ipfs", "pin")],
                        Outcome::RefusedPerson,
                        LetThrough::Sheet,
                        Some("0.1200"),
                    ),
                    row(
                        "a2",
                        26 * 60,
                        "chat",
                        "chat",
                        &[("chat", "join")],
                        Outcome::Applied,
                        LetThrough::FirstApproval,
                        Some("0.0034"),
                    ),
                    row(
                        "a1",
                        3 * 24 * 60,
                        "forum",
                        "forum",
                        &[("forum", "post")],
                        Outcome::Applied,
                        LetThrough::AllowOnce,
                        Some("0.0052"),
                    ),
                ];
                rows[5].appended = vec![action("alice", "keys", "publish")];
                Dummy {
                    favourites: Some(vec!["chat".into(), "forum".into(), "mail".into()]),
                    grants: Grants {
                        reach: vec![grant("chat", "Chat", true), grant("mail", "Mail", false)],
                        ring: vec![grant("chat", "Chat", false), grant("mail", "Mail", false)],
                        media: vec![grant("chat", "Chat", true)],
                        hosts: vec![
                            HostGrant {
                                app: "psitube".into(),
                                name: "PsiTube".into(),
                                domain: "nordhost.example".into(),
                            },
                            HostGrant {
                                app: "ipfs".into(),
                                name: "Files".into(),
                                domain: "kumo.example".into(),
                            },
                        ],
                    },
                    keys: vec![
                        KeyRow {
                            app: "chat".into(),
                            state: KeyState::Published,
                        },
                        KeyRow {
                            app: "mail".into(),
                            state: KeyState::Removed,
                        },
                        KeyRow {
                            app: "forum".into(),
                            state: KeyState::Other,
                        },
                    ],
                    spends: vec![
                        spend(
                            "chat",
                            "Chat",
                            Some(limit("1", DAY, Some(10), false)),
                            "0.31",
                            5,
                        ),
                        spend(
                            "mail",
                            "Mail",
                            Some(limit("0.20", DAY, None, false)),
                            "0.02",
                            5,
                        ),
                        spend(
                            "forum",
                            "Forum",
                            Some(limit("2.00", WEEK, Some(30), false)),
                            "1.10",
                            76,
                        ),
                        spend(
                            "psitube",
                            "PsiTube",
                            Some(limit("1", DAY, None, true)),
                            "0.00",
                            5,
                        ),
                    ],
                    all: all("1.43", Some(NOW + 5 * H)),
                    keeping: Keeping {
                        days: 90,
                        entries: 5000,
                        held: Some(rows.len() as u64),
                        shared: false,
                    },
                    rows,
                    staged: vec![staged(
                        12,
                        "treasury",
                        &[(
                            "treasury",
                            "tokens",
                            "credit",
                            r#"{"token":1,"to":"carol","amount":"250.0000","memo":"grant, round 3"}"#,
                        )],
                        &["alice", "bob", "treasury"],
                        &["treasury"],
                        &[],
                    )],
                    connections: Connections {
                        relays: Relays {
                            servers: vec![
                                RelayServer {
                                    url: "stun:stun.home.example:3478".into(),
                                    username: String::new(),
                                    on: true,
                                },
                                RelayServer {
                                    url: "turn:relay.home.example:5349?transport=tcp".into(),
                                    username: "alice".into(),
                                    on: false,
                                },
                            ],
                            first: First::Host,
                            relay_only: false,
                        },
                        host: HostRelay {
                            name: Some("Psiber".into()),
                            offered: true,
                            failure: None,
                        },
                        synced: true,
                        tests: vec![],
                    },
                    outside: vec![
                        OutsideLine {
                            app: "ipfs".into(),
                            via: "ipfs".into(),
                            host: "kumo.example".into(),
                            at: NOW - 3 * 24 * H,
                        },
                        OutsideLine {
                            app: "psitube".into(),
                            via: "psitube".into(),
                            host: "nordhost.example".into(),
                            at: NOW - 24 * H,
                        },
                    ],
                    vault: Vault {
                        key: Some("alice".into()),
                        status: VaultStatus {
                            has_password: true,
                            locked: false,
                            idle_seconds: 900,
                            seconds_left: Some(540),
                            wrong_tries: 0,
                        },
                        gated: true,
                        idle_from: None,
                    },
                    ..empty
                }
            }
            Scenario::Heavy => {
                const APPS: [(&str, &str); 12] = [
                    ("chat", "Chat"),
                    ("mail", "Mail"),
                    ("forum", "Forum"),
                    ("psitube", "PsiTube"),
                    ("ipfs", "Files"),
                    ("tokens", "Tokens"),
                    ("exchange", "Exchange"),
                    ("keynotes", "KeyNotes"),
                    ("contacts", "Contacts"),
                    ("profiles", "Profiles"),
                    ("neighbourhood-co", "The Neighbourhood Cooperative's Ledger"),
                    ("bridge", "bridge"),
                ];
                let outcomes = [
                    Outcome::Applied,
                    Outcome::Applied,
                    Outcome::Applied,
                    Outcome::ChainRefused,
                    Outcome::Applied,
                    Outcome::Pushed,
                    Outcome::RefusedLocal,
                    Outcome::Applied,
                    Outcome::Expired,
                    Outcome::RefusedPerson,
                ];
                let ways = [
                    LetThrough::Budget,
                    LetThrough::Budget,
                    LetThrough::Standing,
                    LetThrough::Sheet,
                    LetThrough::Own,
                    LetThrough::Budget,
                    LetThrough::Budget,
                    LetThrough::AllowOnce,
                    LetThrough::Sheet,
                    LetThrough::Sheet,
                ];
                let mut rows: Vec<ActivityRow> = (0..40)
                    .map(|n: usize| {
                        let (app, _) = APPS[n % APPS.len()];
                        let via = if n % 9 == 4 { "ipfs" } else { app };
                        let actions: Vec<(&str, &str)> = match n % 4 {
                            0 => vec![(app, "post")],
                            1 => vec![(app, "update"), ("tokens", "credit")],
                            2 => vec![
                                (app, "set-a-long-method-name-of-its-own"),
                                ("tokens", "credit"),
                                ("tokens", "debit"),
                                (app, "finish"),
                            ],
                            _ => vec![("tokens", "credit")],
                        };
                        row(
                            &format!("h{}", 40 - n),
                            9 + (n as i64) * 137,
                            app,
                            via,
                            &actions,
                            outcomes[n % outcomes.len()],
                            ways[n % ways.len()],
                            Some(["0.0021", "0.0140", "0.2300", "0.0007"][n % 4]),
                        )
                    })
                    .collect();
                rows[0].appended = vec![
                    action("alice", "vserver", "refill"),
                    action("alice", "keys", "publish"),
                ];
                let mut waits = vec![
                    staged(
                        31,
                        "treasury",
                        &[
                            (
                                "treasury",
                                "tokens",
                                "credit",
                                r#"{"token":1,"to":"carol","amount":"250.0000","memo":"grant, round 3"}"#,
                            ),
                            ("treasury", "tokens", "recall", ""),
                        ],
                        &["alice", "bob", "carol", "dave", "treasury"],
                        &["treasury", "bob"],
                        &["dave"],
                    ),
                    staged(
                        30,
                        "neighbourhood-co",
                        &[(
                            "neighbourhood-co",
                            "neighbourhood-co",
                            "admit",
                            r#"{"member":"erin","share":"0.0500","note":"voted at the meeting of the twelfth, carried nine to two with one abstaining"}"#,
                        )],
                        &["alice", "neighbourhood-co"],
                        &["neighbourhood-co", "alice"],
                        &[],
                    ),
                    staged(
                        28,
                        "bob",
                        &[(
                            "bob",
                            "tokens",
                            "credit",
                            r#"{"token":1,"to":"alice","amount":"1.0000","memo":""}"#,
                        )],
                        &["alice", "bob"],
                        &["bob"],
                        &["alice"],
                    ),
                ];
                waits[0].auto_exec = true;
                // (What became of two others: a page reached by its number shows it, and the list does not.)
                let mut done = staged(
                    27,
                    "carol",
                    &[(
                        "carol",
                        "tokens",
                        "credit",
                        r#"{"token":1,"to":"alice","amount":"3.0000","memo":"thanks"}"#,
                    )],
                    &["alice", "carol"],
                    &["carol", "alice"],
                    &[],
                );
                done.state = StagedState::Executed;
                done.enough = true;
                let mut gone = staged(
                    26,
                    "dave",
                    &[("dave", "neighbourhood-co", "expel", "")],
                    &["alice", "dave"],
                    &["dave"],
                    &["alice"],
                );
                gone.state = StagedState::Rejected;
                waits.extend([done, gone]);
                Dummy {
                    look: Look::Dark,
                    kept: false,
                    favourites: Some(APPS.iter().take(9).map(|(app, _)| app.to_string()).collect()),
                    grants: Grants {
                        reach: APPS.iter().take(7).enumerate().map(|(n, (app, name))| grant(app, name, n % 3 != 1)).collect(),
                        ring: vec![grant("chat", "Chat", true), grant("mail", "Mail", false), grant("neighbourhood-co", "The Neighbourhood Cooperative's Ledger", true)],
                        media: vec![grant("chat", "Chat", true), grant("psitube", "PsiTube", false), grant("neighbourhood-co", "The Neighbourhood Cooperative's Ledger", false)],
                        hosts: ["nordhost.example", "kumo.example", "a-very-long-subdomain.of-a-host-with-a-long-name.storage.example:8443", "cdn.video.example", "mirror.example"]
                            .iter()
                            .enumerate()
                            .map(|(n, domain)| HostGrant { app: ["psitube", "ipfs", "neighbourhood-co"][n % 3].into(), name: ["PsiTube", "Files", "The Neighbourhood Cooperative's Ledger"][n % 3].into(), domain: domain.to_string() })
                            .collect(),
                    },
                    keys: APPS.iter().take(9).enumerate().map(|(n, (app, _))| KeyRow { app: app.to_string(), state: [KeyState::Published, KeyState::Published, KeyState::Removed, KeyState::Other][n % 4] }).collect(),
                    spends: APPS
                        .iter()
                        .enumerate()
                        .map(|(n, (app, name))| match n {
                            0 => spend(app, name, Some(limit("1", DAY, Some(10), false)), "1.00", 5),
                            1 => spend(app, name, Some(limit("0.20", DAY, None, false)), "0.1999", 5),
                            2 => spend(app, name, Some(limit("2.00", WEEK, Some(30), false)), "2.31", 76),
                            3 => spend(app, name, Some(limit("1", DAY, None, true)), "0.00", 5),
                            4 => spend(app, name, Some(limit("123456789.1234", HOUR, Some(600), false)), "0.0001", 1),
                            11 => spend(app, name, None, "0.00", 0),
                            _ => spend(app, name, Some(limit("1", DAY, Some(10), false)), ["0.08", "0.50", "0.93", "0.00"][n % 4], 5),
                        })
                        .collect(),
                    all: all("5.00", Some(NOW + 40 * MIN)),
                    proposed: limit("0.5", HOUR, None, false),
                    keeping: Keeping { days: 45, entries: 100_000, held: Some(18_204), shared: true },
                    describe_first: true,
                    rows,
                    staged: waits,
                    connections: Connections {
                        relays: Relays {
                            servers: vec![
                                RelayServer { url: "stun:stun.home.example:3478".into(), username: String::new(), on: true },
                                RelayServer { url: "turn:relay.home.example:5349?transport=tcp".into(), username: "alice".into(), on: true },
                                RelayServer { url: "turns:relay-with-a-long-name.a-provider-far-away.example:443?transport=tcp".into(), username: "alice.at.the.provider".into(), on: true },
                                RelayServer { url: "stun:old.example".into(), username: String::new(), on: false },
                            ],
                            first: First::Own,
                            relay_only: true,
                        },
                        host: HostRelay { name: Some("Psiber".into()), offered: true, failure: Some(HostFailure::NoAllowance) },
                        synced: false,
                        tests: vec![
                            ("stun:stun.home.example:3478".into(), TestVerdict { ok: Some(true), words: "It answered: it sees you at 203.0.113.7.".into() }),
                            ("turn:relay.home.example:5349?transport=tcp".into(), TestVerdict { ok: Some(false), words: "It answered, and refused the username or password.".into() }),
                            ("turns:relay-with-a-long-name.a-provider-far-away.example:443?transport=tcp".into(), TestVerdict { ok: None, words: "No answer in time: check the address and the port.".into() }),
                        ],
                    },
                    outside: (0..9)
                        .map(|n: usize| OutsideLine {
                            app: ["psitube", "ipfs", "bridge"][n % 3].into(),
                            via: if n % 4 == 2 { "ipfs".into() } else { ["psitube", "ipfs", "bridge"][n % 3].into() },
                            host: format!("{}.example{}", ["nordhost", "kumo", "eth-rpc.a-provider", "cdn.video", "mirror", "a-very-long-subdomain.of-a-host-with-a-long-name.storage", "btc.node", "archive", "relay"][n], if n == 5 { ":8443" } else { "" }),
                            at: NOW - (n as i64 * 11 + 1) * 24 * H,
                        })
                        .collect(),
                    vault: Vault {
                key: Some("alice-from-the-browser-2026-12-01".into()),
                status: VaultStatus { has_password: true, locked: true, idle_seconds: 2700, seconds_left: None, wrong_tries: 3 },
                gated: true,
                idle_from: None,
            },
                    ..empty
                }
            }
        }
    }

    /// Refuses, where only what the web answers today is answered (`stubs.ts`, in its words).
    fn built(&self, what: &str) -> Answer<()> {
        if self.as_web {
            Err(Fault::not_yet(what))
        } else {
            Ok(())
        }
    }

    fn record(&self, row: &ActivityRow) -> ActivityEntry {
        // (A transfer and a key are always described, so that the words of one and the refusal of the other are
        // on a screen; the rest take the four states in turn.)
        let described = |a: &ActionName, n: usize| match (a.service.as_str(), a.method.as_str()) {
            ("tokens", "credit") | ("keys", "publish") => Described::Described,
            _ => DESCRIBED[(n + row.actions.len()) % 4],
        };
        let of = |a: &ActionName, n: usize| {
            ActionRecord {
            name: a.clone(),
            args: match (a.service.as_str(), a.method.as_str()) {
                ("tokens", "credit") => {
                    Some(r#"{"token":1,"to":"bob","amount":"2.0000","memo":"lunch"}"#.into())
                }
                ("chat", "post") => Some(r#"{"room":42,"sealed":"8f1c…e07a","len":42}"#.into()),
                ("keys", "publish") => Some(r#"{"app":"chat","key":"02a1…77c0"}"#.into()),
                (_, "set-a-long-method-name-of-its-own") => None,
                _ => Some(r#"{"id":7}"#.into()),
            },
            args_len: 2210,
            described: described(a, n),
            said: (described(a, n) == Described::Described).then(|| {
                match (a.service.as_str(), a.method.as_str()) {
                    ("tokens", "credit") => r#"<p>Send <span class="amount">2.0000 PSI</span> to <span class="account">bob</span></p><table class="table"><tbody><tr><td>Memo</td><td><span class="memo">lunch</span></td></tr><tr><td>From</td><td><span class="account">alice</span></td></tr></tbody></table><div class="warn">A transfer cannot be taken back.</div>"#.to_string(),
                    ("chat", "post") => r#"<p>Post a sealed message to room <b>42</b>.</p><ul><li>Only the room's members can read it.</li><li>42 bytes.</li></ul>"#.to_string(),
                    // (One that is not the allow-list's writing: it is not shown, and that is said.)
                    ("keys", _) => r#"<p>Publish a key. <a href="https://example.com">More</a></p>"#.to_string(),
                    _ => format!("<p>Do <code>{}</code> for <span class=\"account\">{}</span>.</p>", a.method, a.sender),
                }
            }),
            described_by: a.service.clone(),
            plugin_plain: "bafkreih4x2mplugin0content0id0of0the0compiled0module7q2a".into(),
            shown_before: row.let_through == LetThrough::Sheet,
        }
        };
        ActivityEntry {
            head: row.clone(),
            actions: row
                .actions
                .iter()
                .enumerate()
                .map(|(n, a)| of(a, n))
                .collect(),
            appended: row
                .appended
                .iter()
                .enumerate()
                .map(|(n, a)| of(a, n + 1))
                .collect(),
            block_id: row
                .block
                .map(|_| "02df85b9a1c3e7f4d6b8a0c2e4f6a8b0c2d4e6f8a0b1c3d5e7f9a1b3c5d7e9f1".into()),
            proof: row.block.is_some_and(|block| block % 2 == 1),
        }
    }
}

impl Hooks for Dummy {
    fn session(&self) -> Session {
        Session {
            account: self.signed_in.then(|| "alice".to_string()),
            network: "Psinet".into(),
        }
    }
    fn now(&self) -> (i64, i32) {
        (NOW, self.offset)
    }

    fn appearance(&self) -> Answer<Look> {
        Ok(self.look)
    }
    fn set_appearance(&mut self, look: Look) -> Answer<()> {
        self.look = look;
        Ok(())
    }
    fn kept(&self) -> Answer<bool> {
        Ok(self.kept)
    }
    fn favourites(&self) -> Answer<Option<Vec<String>>> {
        Ok(self.favourites.clone())
    }

    fn grants(&self) -> Answer<Grants> {
        Ok(self.grants.clone())
    }
    fn set_grant(&mut self, kind: GrantKind, app: &str, on: bool) -> Answer<()> {
        let rows = match kind {
            GrantKind::Reach => &mut self.grants.reach,
            GrantKind::Ring => &mut self.grants.ring,
            GrantKind::Media => &mut self.grants.media,
        };
        let row = rows
            .iter_mut()
            .find(|row| row.app == app)
            .ok_or_else(|| Fault::Said(format!("@{app} has not asked for that.")))?;
        row.on = on;
        Ok(())
    }
    fn remove_host(&mut self, app: &str, domain: &str) -> Answer<()> {
        self.grants
            .hosts
            .retain(|row| row.app != app || row.domain != domain);
        Ok(())
    }

    fn spends(&self) -> Answer<Vec<Spend>> {
        // (Where nothing counts what an app used, no figure of use and no period under way.)
        Ok(self
            .spends
            .iter()
            .cloned()
            .map(|spend| {
                if self.as_web {
                    Spend {
                        spent: None,
                        period_ends: None,
                        ..spend
                    }
                } else {
                    spend
                }
            })
            .collect())
    }
    fn spend_all(&self) -> Answer<SpendAll> {
        Ok(if self.as_web {
            SpendAll {
                spent: None,
                period_ends: None,
                ..self.all.clone()
            }
        } else {
            self.all.clone()
        })
    }
    fn spend_default(&self) -> Answer<Limit> {
        Ok(self.proposed.clone())
    }
    fn limits_enforced(&self) -> Answer<bool> {
        Ok(!self.as_web)
    }
    fn set_spend(&mut self, app: &str, limit: Option<Limit>) -> Answer<()> {
        let proposed = self.proposed.clone();
        match self.spends.iter_mut().find(|spend| spend.app == app) {
            Some(spend) => {
                spend.limit = Some(limit.unwrap_or(proposed));
                spend.approved = true;
            }
            None => self.spends.push(Spend {
                app: app.into(),
                name: app.into(),
                approved: true,
                limit: Some(limit.unwrap_or(proposed)),
                spent: Some("0.00".into()),
                period_ends: None,
            }),
        }
        Ok(())
    }
    fn set_spend_all(&mut self, budget: &str, per: u64, ask_above: &str) -> Answer<()> {
        self.all = SpendAll {
            budget: budget.into(),
            per,
            ask_above: ask_above.into(),
            ..self.all.clone()
        };
        Ok(())
    }
    fn set_spend_default(&mut self, limit: Limit) -> Answer<()> {
        self.proposed = limit;
        Ok(())
    }

    fn activity_keeping(&self) -> Answer<Keeping> {
        Ok(if self.as_web {
            Keeping {
                held: None,
                shared: false,
                ..self.keeping.clone()
            }
        } else {
            self.keeping.clone()
        })
    }
    fn set_activity_keeping(&mut self, days: u32, entries: u32) -> Answer<()> {
        self.keeping.days = days;
        self.keeping.entries = entries;
        Ok(())
    }
    fn describe_first(&self) -> Answer<bool> {
        Ok(self.describe_first)
    }
    fn set_describe_first(&mut self, on: bool) -> Answer<()> {
        self.describe_first = on;
        Ok(())
    }
    fn activity(&self, first: usize, app: Option<&str>) -> Answer<Vec<ActivityRow>> {
        self.built("the list of what this device signed")?;
        Ok(self
            .rows
            .iter()
            .filter(|row| app.is_none_or(|app| row.app == app))
            .take(first)
            .cloned()
            .collect())
    }
    fn activity_entry(&self, id: &str) -> Answer<Option<ActivityEntry>> {
        self.built("the list of what this device signed")?;
        Ok(self
            .rows
            .iter()
            .find(|row| row.id == id)
            .map(|row| self.record(row)))
    }
    fn clear_activity(&mut self) -> Answer<()> {
        self.built("the list of what this device signed")?;
        self.rows.clear();
        self.keeping.held = Some(0);
        Ok(())
    }
    fn staged(&self) -> Answer<Vec<Staged>> {
        self.built("staged transactions")?;
        Ok(self.staged.clone())
    }
    fn staged_one(&self, id: u32) -> Answer<Option<Staged>> {
        self.built("staged transactions")?;
        Ok(self.staged.iter().find(|one| one.id == id).cloned())
    }
    fn answer_staged(&mut self, id: u32, accept: bool) -> Answer<()> {
        self.built("staged transactions")?;
        let one = self
            .staged
            .iter_mut()
            .find(|one| one.id == id)
            .ok_or_else(|| Fault::Said("This proposal is no longer staged.".into()))?;
        one.accepted.retain(|who| who != "alice");
        one.rejected.retain(|who| who != "alice");
        if accept {
            &mut one.accepted
        } else {
            &mut one.rejected
        }
        .push("alice".into());
        Ok(())
    }

    fn published_keys(&self) -> Answer<Vec<KeyRow>> {
        self.built("published keys")?;
        Ok(self.keys.clone())
    }
    fn remove_key(&mut self, app: &str) -> Answer<()> {
        self.built("published keys")?;
        let row = self
            .keys
            .iter_mut()
            .find(|row| row.app == app)
            .ok_or_else(|| Fault::Said(format!("Your account has published no key in {app}.")))?;
        row.state = KeyState::Removed;
        Ok(())
    }
    fn publish_again(&mut self, app: &str) -> Answer<()> {
        self.built("published keys")?;
        self.keys.retain(|row| row.app != app);
        Ok(())
    }

    fn connections(&self) -> Answer<Connections> {
        self.built("connections")?;
        Ok(self.connections.clone())
    }
    fn set_relays(&mut self, relays: Relays) -> Answer<()> {
        self.built("connections")?;
        self.connections.relays = relays;
        Ok(())
    }
    fn add_relay(&mut self, url: &str, username: &str, credential: &str) -> Answer<()> {
        self.built("connections")?;
        let url = url.trim().to_lowercase();
        let scheme = ["stun:", "turn:", "turns:"]
            .iter()
            .find(|scheme| url.starts_with(**scheme));
        if url.is_empty() {
            return Err(Fault::Said(
                "Type a server's address, such as turn:relay.example.com:3478.".into(),
            ));
        }
        let Some(scheme) = scheme else {
            return Err(Fault::Said(
                "The address must start with stun:, turn: or turns:.".into(),
            ));
        };
        if self
            .connections
            .relays
            .servers
            .iter()
            .any(|server| server.url == url)
        {
            return Err(Fault::Said("That server is in your list already.".into()));
        }
        if *scheme != "stun:" && (username.trim().is_empty() || credential.is_empty()) {
            return Err(Fault::Said(
                "A relay (turn:) needs the username and the password its operator gave you.".into(),
            ));
        }
        self.connections.relays.servers.push(RelayServer {
            url,
            username: username.trim().into(),
            on: true,
        });
        Ok(())
    }
    fn test_relay(&mut self, url: &str) -> Answer<TestVerdict> {
        self.built("connections")?;
        let verdict = TestVerdict {
            ok: Some(false),
            words: "No answer in time: check the address and the port.".into(),
        };
        self.connections.tests.retain(|(tested, _)| tested != url);
        self.connections
            .tests
            .push((url.to_string(), verdict.clone()));
        Ok(verdict)
    }
    fn outside_list(&self) -> Answer<Vec<OutsideLine>> {
        Ok(self.outside.clone())
    }
    fn outside_remove(&mut self, app: &str, via: &str, host: &str) -> Answer<()> {
        self.outside
            .retain(|line| line.app != app || line.via != via || line.host != host);
        Ok(())
    }

    fn vault(&self) -> Answer<Vault> {
        Ok(self.vault.clone())
    }
    fn vault_lock(&mut self) -> Answer<String> {
        let was_locked = self.vault.status.locked;
        self.vault.status.locked = true;
        self.vault.status.seconds_left = None;
        Ok(if was_locked {
            "It was locked already."
        } else {
            "Locked."
        }
        .into())
    }
    fn vault_unlock(&mut self, password: &str) -> Answer<()> {
        let status = &mut self.vault.status;
        if password != self.password {
            status.wrong_tries += 1;
            return Err(Fault::Said("That is not the vault's password.".into()));
        }
        *status = VaultStatus {
            locked: false,
            seconds_left: Some(status.idle_seconds),
            wrong_tries: 0,
            ..status.clone()
        };
        Ok(())
    }
    fn set_vault_password(&mut self, old: &str, new: &str) -> Answer<()> {
        if self.vault.status.has_password && old != self.password {
            return Err(Fault::Said("That is not the vault's password.".into()));
        }
        self.password = new.to_string();
        self.vault.status.has_password = true;
        Ok(())
    }
    fn set_vault_idle(&mut self, seconds: u64) -> Answer<()> {
        if self.vault.status.locked {
            return Err(Fault::Said("Unlock the vault first: how long it stays unlocked is changed only while it is unlocked.".into()));
        }
        self.vault.status.idle_seconds = seconds;
        Ok(())
    }
    fn sign_out(&mut self) -> Answer<()> {
        self.signed_in = false;
        self.vault_lock().map(|_| ())
    }
}
