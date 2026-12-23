//! The dock's settings as a typed packed record
//! (`home_client_api::settings::HomeSettings`): its cap, its bounds, its
//! one written form, its version, what a later build may add and what it
//! may not, and the two files beside the api crate that the page's own
//! declaration is held to.
//!
//! `UPDATE_VECTORS=1 cargo test -p home-client-plugin --test record`
//! writes the two files again where a change of the record is meant.
//! Without it they are only compared.

use home_client_api::settings::{Appearance, Folder, HomeSettings, Launcher, Slot};
use psibase_client_plugin::settings::{get, set, testing, Later, Record, Refused};
use psibase_client_plugin::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack};
use std::collections::BTreeMap;

/// The record's most: the cap it declares.
const MOST: usize = <HomeSettings as Record>::MOST;

fn app(name: &str) -> AccountNumber {
    AccountNumber::from_text(name).expect("the text of an account")
}

/// `count` apps, each another account.
fn apps(count: usize) -> Vec<AccountNumber> {
    (0..count).map(|n| app(&format!("app{n}"))).collect()
}

/// The record with nothing set.
fn empty() -> HomeSettings {
    HomeSettings::default()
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

/// What `get` gives of bytes, as a test compares it: what is shown, and
/// whether a later build wrote more.
fn read(plain: &[u8]) -> Result<(HomeSettings, bool), Refused> {
    get::<HomeSettings>(plain).map(|got| (got.shown().clone(), got.later()))
}

#[test]
fn the_most_is_the_cap_the_record_declares_and_the_last_of_its_class() {
    // The header and every offset are two bytes wide, in the record and in
    // the two records inside it...
    let width = psio::pssz::auto_pssz_width::<HomeSettings>();
    assert_eq!(
        [
            width,
            psio::pssz::auto_pssz_width::<Launcher>(),
            psio::pssz::auto_pssz_width::<Folder>()
        ],
        [2, 2, 2]
    );
    // ...and 65,535 is the last cap psio gives that width: one more is
    // the next class, four bytes.
    assert_eq!(
        (
            MOST,
            psio::pssz::width_class(Some(MOST)),
            psio::pssz::width_class(Some(MOST + 1))
        ),
        (65_535, 2, 4)
    );
}

#[test]
fn the_record_with_nothing_set_is_of_this_builds_version_and_is_written() {
    let none = HomeSettings::default();
    assert!(matches!(
        (HomeSettings::V, none.v, set(none)),
        (1, 1, Ok(_))
    ));
}

/// A record that packs to exactly the most and `past` bytes more: 4
/// full pages of apps, and a page of folders, 2 of them full and one
/// whose apps and name are as many as that takes.
fn filling(past: usize) -> HomeSettings {
    let mut pages: Vec<Vec<Slot>> = (0..4)
        .map(|_| apps(1024).into_iter().map(Slot::App).collect())
        .collect();
    let mut folders: Vec<Slot> = (0..2).map(|_| folder(String::new(), apps(1024))).collect();
    folders.push(folder("n".repeat(7 + past), apps(502)));
    pages.push(folders);
    arranged(pages)
}

#[test]
fn a_record_at_the_cap_goes_round_and_a_byte_past_it_is_not_written_or_read() {
    let at = filling(0);
    let plain = set(at.clone()).unwrap_or_default();
    assert!(matches!((plain.len(), read(&plain)), (65_535, Ok((shown, false))) if shown == at));
    // One byte more, in the folder's name: nothing is written.
    assert!(matches!(set(filling(1)), Err(Refused::Pssz(_))));
    // More bytes than the most are refused by their length, unread.
    assert!(matches!(
        get::<HomeSettings>(&vec![0; MOST + 1]),
        Err(Refused::TooLarge {
            bytes: 65_536,
            most: 65_535
        })
    ));
}

/// WHAT THE CAP HOLDS: 1024 apps, each with one place on the home screen
/// and its three flags set. The record is written, in the bytes measured
/// here, and read back.
#[test]
fn the_cap_holds_1024_apps_each_with_a_place_and_its_three_flags() {
    let all = HomeSettings {
        reach: flags(1024),
        media: flags(1024),
        asks: flags(1024),
        launcher: Some(Launcher {
            pages: vec![apps(1024).into_iter().map(Slot::App).collect()],
        }),
        ..empty()
    };
    let plain = set(all.clone()).unwrap_or_default();
    assert!(
        matches!((plain.len(), read(&plain)), (48_153, Ok((shown, false))) if shown == all),
        "{} bytes",
        plain.len()
    );
}

/// EVERY BOUND of the record, one by one: filled to it the record is
/// written and read back, and with one more it is refused. (None of these
/// reaches the cap: it is the bound that refuses.)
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
            1024,
        ),
        (
            "apps of media",
            |n| HomeSettings {
                media: flags(n),
                ..empty()
            },
            1024,
        ),
        (
            "apps of asks",
            |n| HomeSettings {
                asks: flags(n),
                ..empty()
            },
            1024,
        ),
        (
            "apps with refused domains",
            |n| HomeSettings {
                hosts_refused: hosts(n, 1, 4),
                ..empty()
            },
            1024,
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
        let round = set(filled(bound)).and_then(|plain| read(&plain));
        assert!(
            matches!(round, Ok((shown, false)) if shown == filled(bound)),
            "{what}: {bound}"
        );
        assert!(
            matches!(set(filled(bound + 1)), Err(Refused::Pssz(_))),
            "{what}: {}",
            bound + 1
        );
    }
}

/// The record with `reach` declared as what a map IS in bytes, the list of
/// its pairs: what lets a test write pairs in an order, and an app twice,
/// that no map holds.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 65535)]
struct Listed {
    v: u8,
    appearance: Option<Appearance>,
    #[psio(max = 1024)]
    reach: Option<Vec<(AccountNumber, bool)>>,
}

/// The bytes of a record whose `reach` is these pairs, in this order.
fn listed(pairs: &[(AccountNumber, bool)]) -> Vec<u8> {
    psio::to_pssz(&Listed {
        v: 1,
        appearance: None,
        reach: Some(pairs.to_vec()),
    })
}

#[test]
fn a_map_is_its_pairs_by_the_apps_numbers_and_no_other_bytes_are_a_record() {
    // `bob` is before `tokens` by the alphabet and after it by the number.
    let (bob, tokens) = (app("bob"), app("tokens"));
    let record = HomeSettings {
        reach: Some(BTreeMap::from([(bob, true), (tokens, false)])),
        ..empty()
    };
    assert!(matches!(set(record), Ok(plain) if plain == listed(&[(tokens, false), (bob, true)])));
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

/// A HASHED APP AND A READABLE ONE are keys of one map. The hashed one's
/// text (`#` and 13 characters) is before every name, and its number is
/// after every readable one's: the bytes go by the numbers. In text each
/// key is its app's own text, and the text is read back as the record.
#[test]
fn a_hashed_app_and_a_readable_one_are_keys_of_one_map_in_bytes_and_in_text() {
    let (hashed, bob) = (app("a-very-long-account-name"), app("bob"));
    let record = HomeSettings {
        reach: Some(BTreeMap::from([(hashed, true), (bob, false)])),
        ..empty()
    };
    let plain = set(record.clone()).unwrap_or_default();
    assert!(
        matches!(read(&plain), Ok((shown, false)) if shown == record && plain == listed(&[(bob, false), (hashed, true)]))
    );
    let text = psio::to_ijson(&record);
    let keys = format!("\"reach\":{{\"bob\":false,\"{}\":true}}", hashed.text());
    assert_eq!(
        (
            text.contains(&keys),
            psio::from_ijson::<HomeSettings>(&text).ok()
        ),
        (true, Some(record)),
        "{text}"
    );
}

/// A folder as a LATER build may declare it: one more member, at its end.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
#[pssz(max_dynamic_data = 65535)]
struct LaterFolder {
    id: u32,
    #[psio(max = 120)]
    name: String,
    #[psio(max = 1024)]
    apps: Vec<AccountNumber>,
    colour: Option<u32>,
}

/// What stands in a place, as a later build may declare it: the folder
/// with its new member, and ONE MORE CASE.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
enum LaterSlot {
    App(AccountNumber),
    Folder(LaterFolder),
    Link(u32),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
#[pssz(max_dynamic_data = 65535)]
struct LaterLauncher {
    #[psio(max = 1024, element(max = 1024))]
    pages: Vec<Vec<LaterSlot>>,
}

/// The record as a LATER build may declare it: the same members, and one
/// more at the end.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
#[pssz(max_dynamic_data = 65535)]
struct LaterSettings {
    v: u8,
    appearance: Option<Appearance>,
    #[psio(max = 1024)]
    reach: Option<BTreeMap<AccountNumber, bool>>,
    #[psio(max = 1024)]
    media: Option<BTreeMap<AccountNumber, bool>>,
    #[psio(max = 1024)]
    asks: Option<BTreeMap<AccountNumber, bool>>,
    #[psio(max = 1024, values(max = 16, element(max = 253)))]
    hosts_refused: Option<BTreeMap<AccountNumber, Vec<String>>>,
    launcher: Option<LaterLauncher>,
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

/// `known` as the later build writes it, with what that build has besides:
/// the `colour` of every folder, and its new member `next`.
fn later_of(known: HomeSettings, colour: Option<u32>, next: Option<u32>) -> LaterSettings {
    let slot = |slot| match slot {
        Slot::App(app) => LaterSlot::App(app),
        Slot::Folder(Folder { id, name, apps }) => LaterSlot::Folder(LaterFolder {
            id,
            name,
            apps,
            colour,
        }),
    };
    let page = |page: Vec<Slot>| page.into_iter().map(slot).collect();
    LaterSettings {
        v: known.v,
        appearance: known.appearance,
        reach: known.reach,
        media: known.media,
        asks: known.asks,
        hosts_refused: known.hosts_refused,
        launcher: known.launcher.map(|launcher| LaterLauncher {
            pages: launcher.pages.into_iter().map(page).collect(),
        }),
        next,
    }
}

/// (psio calls the later declaration an evolution of this one, its new
/// case too. That a new case needs a new `v` besides is the rule of
/// settings records, held further down.)
#[test]
fn a_later_builds_record_is_this_one_with_members_at_the_ends() {
    assert!(psio::pssz::pssz_evolves_from::<HomeSettings, LaterSettings>());
}

#[test]
fn what_a_later_build_added_is_told_and_the_record_is_shown_and_not_given_to_write() {
    let theirs = psio::to_pssz(&later_of(fullest(), None, Some(7)));
    assert!(matches!(read(&theirs), Ok((shown, true)) if shown == fullest()));
    assert!(matches!(
        get::<HomeSettings>(&theirs).map(|got| got.known()),
        Ok(Err(Later))
    ));
}

/// A FOLDER stands in a case of `Slot`, in a list, in a list, in the
/// launcher: what a later build added to it is told from down there.
#[test]
fn what_a_later_build_added_to_a_folder_is_told_from_inside_the_launcher() {
    let theirs = psio::to_pssz(&later_of(fullest(), Some(3), None));
    assert!(matches!(read(&theirs), Ok((shown, true)) if shown == fullest()));
    // With nothing of its own set, the later build's record is this
    // build's, byte for byte, and nothing is told.
    let same = psio::to_pssz(&later_of(fullest(), None, None));
    assert!(
        matches!((set(fullest()), read(&same)), (Ok(plain), Ok((shown, false))) if plain == same && shown == fullest())
    );
}

/// The record with its look as the number it is in bytes: what lets a test
/// write a look that this build does not know.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 65535)]
struct Looks {
    v: u8,
    appearance: Option<u8>,
}

/// A NEW CASE NEEDS A NEW `v`: a fourth look, a third thing in a place.
#[test]
fn a_new_case_is_no_record_under_this_version_and_another_builds_under_the_next() {
    let looking = |v, appearance| {
        psio::to_pssz(&Looks {
            v,
            appearance: Some(appearance),
        })
    };
    let linked = |v| {
        psio::to_pssz(&LaterSettings {
            v,
            launcher: Some(LaterLauncher {
                pages: vec![vec![LaterSlot::Link(9)]],
            }),
            ..LaterSettings::default()
        })
    };
    // (A look this build knows, written as its number, is that look.)
    assert!(
        matches!(read(&looking(1, 2)), Ok((shown, false)) if shown.appearance == Some(Appearance::Light))
    );
    // THE SAME `v`: the bytes are no record to this build, in psio's word.
    for no_record in [looking(1, 3), linked(1)] {
        assert!(matches!(
            get::<HomeSettings>(&no_record),
            Err(Refused::Pssz(_))
        ));
    }
    // THE NEXT `v`: another build's record, which the page can word.
    for another in [looking(2, 3), linked(2)] {
        assert!(matches!(
            get::<HomeSettings>(&another),
            Err(Refused::Version { found: 2, known: 1 })
        ));
    }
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

/// One line for each record (`settings::testing::line`). Last, what a later
/// build wrote, whose text and bytes hold what this build does not know:
/// `later`, a member at the record's end; `later-folder`, a member at the
/// end of each folder.
#[test]
fn the_vectors_beside_the_api_crate_are_these_records() {
    let mut now: String = records()
        .into_iter()
        .map(|(name, record)| testing::line(name, record))
        .collect();
    now += &testing::line_of("later", &later_of(fullest(), None, Some(7)));
    now += &testing::line_of("later-folder", &later_of(fullest(), Some(3), None));
    testing::kept(
        concat!(env!("CARGO_MANIFEST_DIR"), "/api/settings-vectors.txt"),
        &now,
    );
}

/// psio's schema of the record, as its JSON on one line. The record is the
/// type named `HomeSettings` in it.
#[test]
fn the_schema_beside_the_api_crate_is_psios_schema_of_the_record() {
    testing::kept(
        concat!(env!("CARGO_MANIFEST_DIR"), "/api/settings.schema.json"),
        &testing::schema::<HomeSettings>(),
    );
}
