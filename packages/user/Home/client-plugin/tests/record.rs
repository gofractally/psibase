//! The dock's settings as a typed packed record
//! (`home_client_api::settings::HomeSettings`): its cap, its bounds, its
//! one written form, what a later build may add, and the two files beside
//! the api crate that the page's own declaration is held to.
//!
//! `UPDATE_VECTORS=1 cargo test -p home-client-plugin --test record`
//! writes the two files again where a change of the record is meant.
//! Without it they are only compared.

use home_client_api::settings::{Appearance, Folder, HomeSettings, Launcher, Slot, MOST};
use psibase_client_plugin::settings::{get, set, Got, Record, Refused};
use psibase_client_plugin::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack};
use std::collections::BTreeMap;

fn app(name: &str) -> AccountNumber {
    AccountNumber::of_account(name).expect("the text of an account")
}

/// `count` apps, each another account.
fn apps(count: usize) -> Vec<AccountNumber> {
    (0..count).map(|n| app(&format!("app{n}"))).collect()
}

/// The record with nothing set.
fn empty() -> HomeSettings {
    HomeSettings {
        v: 1,
        ..HomeSettings::default()
    }
}

fn flags(count: usize) -> Option<BTreeMap<AccountNumber, bool>> {
    Some(apps(count).into_iter().map(|app| (app, true)).collect())
}

/// `count` apps, each with `domains` refused domains of `length` bytes.
fn hosts(
    count: usize,
    domains: usize,
    length: usize,
) -> Option<BTreeMap<AccountNumber, Vec<String>>> {
    let domain = |n: usize| format!("{n:02}{}", "d".repeat(length - 2));
    Some(
        apps(count)
            .into_iter()
            .map(|app| (app, (0..domains).map(domain).collect()))
            .collect(),
    )
}

fn arranged(pages: Vec<Vec<Slot>>) -> HomeSettings {
    HomeSettings {
        launcher: Some(Launcher { pages }),
        ..empty()
    }
}

fn folder(name: String, apps: Vec<AccountNumber>) -> Slot {
    Slot::Folder(Folder { id: 1, name, apps })
}

#[test]
fn the_most_is_the_cap_and_both_are_the_one_number() {
    assert_eq!(
        (
            psio::pssz::max_encoded_size::<HomeSettings>(),
            <HomeSettings as Record>::MOST,
            MOST
        ),
        (Some(16_256), 16_256, 16_256)
    );
}

/// A record that packs to exactly the most and `past` bytes more: a full
/// page of apps, and a folder whose name is as long as that takes.
fn filling(past: usize) -> HomeSettings {
    arranged(vec![
        apps(1024).into_iter().map(Slot::App).collect(),
        vec![folder("n".repeat(72 + past), apps(610))],
    ])
}

#[test]
fn a_record_at_the_cap_goes_round_and_a_byte_past_it_is_not_written_or_read() {
    let at = filling(0);
    assert_eq!(
        set(&at).map(|plain| (plain.len(), get::<HomeSettings>(&plain))),
        Ok((
            MOST,
            Ok(Got {
                record: at.clone(),
                later: false
            })
        ))
    );
    // One byte more, in the folder's name: nothing is written.
    assert!(matches!(set(&filling(1)), Err(Refused::Pssz(_))));
    // More bytes than the most are refused by their length, unread.
    assert_eq!(
        get::<HomeSettings>(&vec![0; MOST + 1]),
        Err(Refused::TooLarge {
            bytes: MOST + 1,
            most: MOST
        })
    );
}

/// EVERY BOUND of the record, one by one: filled to it the record is
/// written and read back, and with one more it is refused.
#[test]
fn each_list_map_and_text_holds_its_bound() {
    type Filled = fn(usize) -> HomeSettings;
    let cases: [(&str, Filled, usize); 10] = [
        (
            "apps of reach",
            |n| HomeSettings {
                reach: flags(n),
                ..empty()
            },
            64,
        ),
        (
            "apps of media",
            |n| HomeSettings {
                media: flags(n),
                ..empty()
            },
            64,
        ),
        (
            "apps of asks",
            |n| HomeSettings {
                asks: flags(n),
                ..empty()
            },
            64,
        ),
        (
            "apps with refused domains",
            |n| HomeSettings {
                hosts_refused: hosts(n, 1, 4),
                ..empty()
            },
            64,
        ),
        (
            "refused domains of an app",
            |n| HomeSettings {
                hosts_refused: hosts(1, n, 4),
                ..empty()
            },
            16,
        ),
        (
            "bytes of a domain",
            |n| HomeSettings {
                hosts_refused: hosts(1, 1, n),
                ..empty()
            },
            253,
        ),
        ("pages", |n| arranged(vec![vec![]; n]), 1024),
        (
            "places of a page",
            |n| arranged(vec![apps(n).into_iter().map(Slot::App).collect()]),
            1024,
        ),
        (
            "apps of a folder",
            |n| arranged(vec![vec![folder("f".into(), apps(n))]]),
            1024,
        ),
        (
            "bytes of a folder's name",
            |n| arranged(vec![vec![folder("n".repeat(n), vec![])]]),
            120,
        ),
    ];
    for (what, filled, bound) in cases {
        assert_eq!(
            set(&filled(bound))
                .and_then(|plain| get::<HomeSettings>(&plain))
                .map(|got| got.record),
            Ok(filled(bound)),
            "{what}: {bound}"
        );
        assert!(
            matches!(set(&filled(bound + 1)), Err(Refused::Pssz(_))),
            "{what}: {}",
            bound + 1
        );
    }
}

/// The record with `reach` declared as what a map IS in bytes, the list of
/// its pairs: what lets a test write pairs in an order, and an app twice,
/// that no map holds.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 16256)]
struct Listed {
    v: u8,
    appearance: Option<Appearance>,
    #[psio(max = 64)]
    reach: Option<Vec<(AccountNumber, bool)>>,
}

#[test]
fn a_map_is_its_pairs_by_the_apps_numbers_and_no_other_bytes_are_a_record() {
    // `bob` is before `tokens` by the alphabet and after it by the number.
    let (bob, tokens) = (app("bob"), app("tokens"));
    let listed = |pairs: &[(AccountNumber, bool)]| {
        psio::to_pssz(&Listed {
            v: 1,
            appearance: None,
            reach: Some(pairs.to_vec()),
        })
    };
    let record = HomeSettings {
        reach: Some(BTreeMap::from([(bob, true), (tokens, false)])),
        ..empty()
    };
    assert_eq!(set(&record), Ok(listed(&[(tokens, false), (bob, true)])));
    // The pairs in the order of the names, and an app twice.
    for no_record in [
        listed(&[(bob, true), (tokens, false)]),
        listed(&[(tokens, false), (tokens, true)]),
    ] {
        assert!(matches!(
            get::<HomeSettings>(&no_record),
            Err(Refused::Pssz(_))
        ));
    }
}

/// The record as a LATER build may declare it: the same members, and one
/// more at the end.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
#[pssz(max_dynamic_data = 16256)]
struct LaterSettings {
    v: u8,
    appearance: Option<Appearance>,
    #[psio(max = 64)]
    reach: Option<BTreeMap<AccountNumber, bool>>,
    #[psio(max = 64)]
    media: Option<BTreeMap<AccountNumber, bool>>,
    #[psio(max = 64)]
    asks: Option<BTreeMap<AccountNumber, bool>>,
    #[psio(max = 64, values(max = 16, element(max = 253)))]
    hosts_refused: Option<BTreeMap<AccountNumber, Vec<String>>>,
    launcher: Option<Launcher>,
    next: Option<u32>,
}

/// Every member set: three apps of which one is hashed (its text is not
/// its name), and a folder whose name is not ASCII.
fn fullest() -> HomeSettings {
    let hashed = app("a-very-long-account-name");
    HomeSettings {
        v: 1,
        appearance: Some(Appearance::Light),
        reach: Some(BTreeMap::from([
            (app("bob"), true),
            (app("tokens"), false),
            (hashed, true),
        ])),
        media: Some(BTreeMap::from([(app("chat"), true)])),
        asks: Some(BTreeMap::from([(app("forum"), false)])),
        hosts_refused: Some(BTreeMap::from([(
            app("chat"),
            vec!["example.com".to_string(), "cdn.example.org".to_string()],
        )])),
        launcher: Some(Launcher {
            pages: vec![
                vec![
                    Slot::App(app("tokens")),
                    Slot::Folder(Folder {
                        id: 2,
                        name: "Caf\u{e9}".into(),
                        apps: vec![app("chat"), hashed],
                    }),
                ],
                vec![Slot::App(app("bob"))],
            ],
        }),
    }
}

/// The fullest record as the later build writes it, with its new member
/// set.
fn later() -> LaterSettings {
    let known = fullest();
    LaterSettings {
        v: known.v,
        appearance: known.appearance,
        reach: known.reach,
        media: known.media,
        asks: known.asks,
        hosts_refused: known.hosts_refused,
        launcher: known.launcher,
        next: Some(7),
    }
}

#[test]
fn a_later_builds_record_is_this_one_with_a_member_at_its_end() {
    assert!(psio::pssz::pssz_evolves_from::<HomeSettings, LaterSettings>());
}

#[test]
fn what_a_later_build_added_is_told_and_what_this_build_knows_is_read() {
    assert_eq!(
        get::<HomeSettings>(&psio::to_pssz(&later())),
        Ok(Got {
            record: fullest(),
            later: true
        })
    );
}

/// The records of the vectors file, by name: none of everything, each
/// member alone, and the fullest.
fn records() -> Vec<(&'static str, HomeSettings)> {
    let looks = |appearance| HomeSettings {
        appearance: Some(appearance),
        ..empty()
    };
    vec![
        ("none", empty()),
        ("appearance-dark", looks(Appearance::Dark)),
        ("appearance-auto", looks(Appearance::Auto)),
        ("appearance-light", looks(Appearance::Light)),
        (
            "reach",
            HomeSettings {
                reach: Some(BTreeMap::from([(app("bob"), true), (app("tokens"), false)])),
                ..empty()
            },
        ),
        (
            "media",
            HomeSettings {
                media: Some(BTreeMap::from([(app("chat"), true)])),
                ..empty()
            },
        ),
        (
            "asks",
            HomeSettings {
                asks: Some(BTreeMap::from([(app("forum"), false)])),
                ..empty()
            },
        ),
        (
            "hosts-refused",
            HomeSettings {
                hosts_refused: Some(BTreeMap::from([
                    (
                        app("chat"),
                        vec!["example.com".to_string(), "cdn.example.org".to_string()],
                    ),
                    (app("tokens"), vec!["a.b".to_string()]),
                ])),
                ..empty()
            },
        ),
        (
            "launcher",
            arranged(vec![
                vec![
                    Slot::App(app("tokens")),
                    Slot::Folder(Folder {
                        id: 1,
                        name: "Talk".into(),
                        apps: vec![app("chat"), app("forum")],
                    }),
                ],
                vec![Slot::App(app("bob"))],
            ]),
        ),
        ("launcher-blank", arranged(vec![vec![]])),
        ("fullest", fullest()),
    ]
}

/// One line for each record: its name, the record as psio's I-JSON, its
/// packed bytes in hex, with one space between. Last, what a later build
/// wrote (`later`): the text and the bytes hold a member this build does
/// not know.
#[test]
fn the_vectors_beside_the_api_crate_are_these_records() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/api/settings-vectors.txt");
    let mut now: String = records()
        .iter()
        .map(|(name, record)| {
            let plain = set(record).expect("a record of the vectors");
            format!(
                "{name} {} {}\n",
                psio::to_ijson(record),
                psio::hex::to_hex(&plain)
            )
        })
        .collect();
    let later = later();
    now += &format!(
        "later {} {}\n",
        psio::to_ijson(&later),
        psio::hex::to_hex(&psio::to_pssz(&later))
    );
    if std::env::var("UPDATE_VECTORS").is_ok() {
        std::fs::write(path, &now).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(path).unwrap_or_default(),
        now,
        "run once with UPDATE_VECTORS=1 if the change is meant"
    );
}

/// psio's schema of the record, as its JSON on one line. The record is the
/// type named `HomeSettings` in it.
#[test]
fn the_schema_beside_the_api_crate_is_psios_schema_of_the_record() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/api/settings.schema.json");
    let (schema, _) = psio::pssz::schema_ir::schema_for::<HomeSettings>().expect("a schema");
    let now = format!("{}\n", psio::to_json(&schema));
    if std::env::var("UPDATE_VECTORS").is_ok() {
        std::fs::write(path, &now).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(path).unwrap_or_default(),
        now,
        "run once with UPDATE_VECTORS=1 if the change is meant"
    );
}
