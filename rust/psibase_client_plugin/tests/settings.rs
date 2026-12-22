//! A person's settings as one typed packed record (`pcp::settings`): the
//! size rule on the way in and on the way out, the version, the word about
//! what a later build wrote, and the one way from a record that was read
//! to a record that is written.

use pcp::settings::{get, set, testing, Later, Record, Refused};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

/// What a first build keeps. Packed it is 6 bytes, the tag and the note.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText, ToPsszSchema)]
#[pssz(max_dynamic_data = 64)]
struct First {
    v: u8,
    #[psio(max = 8)]
    tag: Option<String>,
    #[psio(max = 100)]
    note: Option<String>,
}
impl Record for First {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}

/// The same record as a LATER build declares it: one more member, at the
/// end.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
#[pssz(max_dynamic_data = 64)]
struct Grown {
    v: u8,
    #[psio(max = 8)]
    tag: Option<String>,
    #[psio(max = 100)]
    note: Option<String>,
    more: Option<u32>,
}
impl Record for Grown {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}

/// `First` with room past its cap: the same packed layout (a cap of the
/// same width), so its bytes are what `First`'s would be past the cap.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 255)]
struct Roomy {
    v: u8,
    #[psio(max = 8)]
    tag: Option<String>,
    #[psio(max = 100)]
    note: Option<String>,
}

/// A record of the width of an app's real one (a cap past 255), whose
/// members' bounds allow far more than its cap.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 1024)]
struct Wide {
    v: u8,
    #[psio(max = 70000)]
    much: Option<String>,
    #[psio(max = 8)]
    tag: Option<String>,
}
impl Record for Wide {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}

/// A record whose members, all set, take far less than its cap; and the
/// same as a later build declares it, with a member that takes more.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Small {
    v: u8,
    flag: Option<u8>,
}
impl Record for Small {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct SmallGrown {
    v: u8,
    flag: Option<u8>,
    #[psio(max = 40)]
    note: Option<String>,
}

/// A record inside the record: alone, in a list, as what one case of a
/// variant holds, and as what a map holds for a key.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 16)]
struct Inner {
    a: u8,
    b: Option<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
enum Place {
    Bare(u8),
    Boxed(Inner),
}
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Outer {
    v: u8,
    one: Option<Inner>,
    #[psio(max = 4)]
    many: Option<Vec<Inner>>,
    place: Option<Place>,
    #[psio(max = 4)]
    by: Option<BTreeMap<u8, Inner>>,
}
impl Record for Outer {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}

/// The same as a later build declares them: the INNER record has one more
/// member.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 16)]
struct InnerGrown {
    a: u8,
    b: Option<u8>,
    c: Option<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
enum PlaceGrown {
    Bare(u8),
    Boxed(InnerGrown),
}
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct OuterGrown {
    v: u8,
    one: Option<InnerGrown>,
    #[psio(max = 4)]
    many: Option<Vec<InnerGrown>>,
    place: Option<PlaceGrown>,
    #[psio(max = 4)]
    by: Option<BTreeMap<u8, InnerGrown>>,
}

/// A record with an enum and a variant; and the same as a later build
/// declares it, with ONE MORE CASE of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
#[repr(u8)]
enum Style {
    Plain = 0,
    Bold = 1,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Styled {
    v: u8,
    style: Option<Style>,
    place: Option<Place>,
}
impl Record for Styled {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
#[repr(u8)]
enum StyleGrown {
    Plain = 0,
    Bold = 1,
    Faint = 2,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
enum PlaceMore {
    Bare(u8),
    Boxed(Inner),
    Named(u8),
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct StyledGrown {
    v: u8,
    style: Option<StyleGrown>,
    place: Option<PlaceMore>,
}

/// A record with a note of `length` bytes: 6 bytes and the note.
fn noted(length: usize) -> First {
    First {
        v: 1,
        tag: None,
        note: Some("n".repeat(length)),
    }
}

/// What `get` gives of bytes, as a test compares it: what is shown, and
/// whether a later build wrote more.
fn read<R: Record + Clone>(plain: &[u8]) -> Result<(R, bool), Refused> {
    get::<R>(plain).map(|got| (got.shown().clone(), got.later()))
}

#[test]
fn the_most_is_the_cap_a_record_declares_and_not_the_size_of_todays_members() {
    // All of `Small` set is a few bytes, and its most is its cap all the
    // same...
    let small = Small {
        v: 1,
        flag: Some(2),
    };
    let size = set(small.clone()).map(|plain| plain.len()).unwrap_or(0);
    assert!(
        matches!((Small::MOST, size), (64, 1..=8)),
        "{} {size}",
        Small::MOST
    );
    // ...so what a later build wrote, with a member past that size, is read
    // and shown, and told to be a later build's.
    let grown = psio::to_pssz(&SmallGrown {
        v: 1,
        flag: Some(2),
        note: Some("n".repeat(40)),
    });
    assert!(matches!(read::<Small>(&grown), Ok((shown, true)) if shown == small));
}

#[test]
fn more_bytes_than_the_most_are_refused_before_one_of_them_is_read() {
    // A frame of the record's own layout that is one byte past the most,
    // and bytes that are no frame at all: both are refused for their size.
    let framed = psio::to_pssz(&Roomy {
        v: 1,
        tag: None,
        note: Some("n".repeat(59)),
    });
    for past in [framed, vec![0xff; First::MOST + 1]] {
        assert!(matches!(
            get::<First>(&past),
            Err(Refused::TooLarge {
                bytes: 65,
                most: 64
            })
        ));
    }
    // Within the most, bytes that are no record are psio's to refuse: that
    // refusal is not the size's and not the version's. So are no bytes.
    for no_record in [vec![0xff; First::MOST], vec![]] {
        assert!(matches!(get::<First>(&no_record), Err(Refused::Pssz(_))));
    }
}

#[test]
fn a_record_of_exactly_the_most_is_written_and_read_back() {
    let plain = set(noted(58)).unwrap_or_default();
    assert!(
        matches!((plain.len(), read::<First>(&plain)), (64, Ok((shown, false))) if shown == noted(58))
    );
}

/// What `set` came to, where a panic inside it is an outcome like another.
fn written<R: Record + std::panic::UnwindSafe>(
    record: R,
) -> std::thread::Result<Result<Vec<u8>, Refused>> {
    std::panic::catch_unwind(|| set(record))
}

#[test]
fn a_record_past_its_cap_is_refused_in_psios_word_and_nothing_is_written() {
    assert!(matches!(written(noted(59)), Ok(Err(Refused::Pssz(_)))));
}

#[test]
fn a_record_past_65535_bytes_is_refused_the_same_and_nothing_panics() {
    let wide = Wide {
        v: 1,
        much: Some("m".repeat(66_000)),
        tag: Some("last".into()),
    };
    assert!(matches!(written(wide), Ok(Err(Refused::Pssz(_)))));
}

#[test]
fn what_a_declaration_does_not_allow_is_psios_refusal_too() {
    // A tag past its bound, in a record well within its most.
    let tagged = First {
        v: 1,
        tag: Some("too long.".into()),
        note: None,
    };
    assert!(matches!(written(tagged), Ok(Err(Refused::Pssz(_)))));
}

#[test]
fn a_record_of_another_version_is_neither_read_nor_written() {
    // Bytes of the next version, and of version 0 (what a derived default
    // would make), whatever else they hold.
    for found in [2u8, 0] {
        let theirs = psio::to_pssz(&First {
            v: found,
            tag: None,
            note: Some("theirs".into()),
        });
        assert!(
            matches!(get::<First>(&theirs), Err(Refused::Version { found: f, known: 1 }) if f == found)
        );
    }
    // And no record of another version is written: not the next, and not
    // the 0 of a record made by `Default`.
    for (found, record) in [(2u8, First { v: 2, ..noted(4) }), (0, First::default())] {
        assert!(matches!(set(record), Err(Refused::Version { found: f, known: 1 }) if f == found));
    }
}

/// `First` under a cap raised together with a new `v`, as a later build
/// declares it.
#[derive(Debug, Clone, PartialEq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 128)]
struct Raised {
    v: u8,
    tag: Option<String>,
    note: Option<String>,
}

#[test]
fn bytes_that_break_the_frame_are_psios_refusal_whatever_stands_where_the_v_would() {
    // One byte of members, which is the `v`: another version's record.
    assert!(matches!(
        get::<First>(&[1, 2]),
        Err(Refused::Version { found: 2, known: 1 })
    ));
    // Two bytes of members, a `v` of 2 and a slot that is no offset: no
    // record at all, and so not version 2's.
    assert!(matches!(get::<First>(&[2, 2, 7]), Err(Refused::Pssz(_))));
}

#[test]
fn under_a_raised_cap_and_a_new_v_an_older_build_says_another_version_or_too_large() {
    let theirs = |length: usize| {
        psio::to_pssz(&Raised {
            v: 2,
            tag: None,
            note: Some("n".repeat(length)),
        })
    };
    // What still fits the older build's own cap is another version's...
    assert!(matches!(
        (theirs(58).len(), get::<First>(&theirs(58))),
        (64, Err(Refused::Version { found: 2, known: 1 }))
    ));
    // ...and one byte more is too large to it: the size is judged first.
    assert!(matches!(
        get::<First>(&theirs(59)),
        Err(Refused::TooLarge {
            bytes: 65,
            most: 64
        })
    ));
}

/// `First` under a cap of the next class, as a later build might declare
/// it: two bytes for its header and each offset, where `First` has one.
/// (A record of its own too: what reads the class after it.)
#[derive(Debug, Clone, PartialEq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 256)]
struct NextClass {
    v: u8,
    tag: Option<String>,
    note: Option<String>,
}
impl Record for NextClass {
    const V: u8 = 2;
    fn v(&self) -> u8 {
        self.v
    }
}

/// `NextClass` under a cap of the class after its own: four bytes.
#[derive(Debug, Clone, PartialEq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 65536)]
struct ClassAfter {
    v: u8,
    tag: Option<String>,
    note: Option<String>,
}

#[test]
fn under_a_cap_of_the_next_class_the_older_build_does_not_read_the_writers_v() {
    // Every `v` from 1 to 5, with nothing set, the tag, the note, and both.
    let fillings = [
        (None, None),
        (Some("t"), None),
        (None, Some("n")),
        (Some("t"), Some("n")),
    ];
    let text = |of: Option<&str>| of.map(str::to_string);
    // FROM ONE BYTE TO TWO: psio refuses the frame the older build makes
    // of the bytes, but for one. `v` 3 with the slot of the first optional
    // member alone is a frame to it, and the `v` it reads there is the
    // upper half of the header: 0.
    for v in 1..=5u8 {
        for (tag, note) in fillings {
            let theirs = psio::to_pssz(&NextClass {
                v,
                tag: text(tag),
                note: text(note),
            });
            let answer = get::<First>(&theirs);
            if (v, tag, note) == (3, Some("t"), None) {
                assert!(
                    matches!(answer, Err(Refused::Version { found: 0, known: 1 })),
                    "{theirs:?}"
                );
            } else {
                assert!(matches!(answer, Err(Refused::Pssz(_))), "{theirs:?}");
            }
        }
    }
    // FROM TWO BYTES TO FOUR: none is a frame.
    for v in 1..=5u8 {
        for (tag, note) in fillings {
            let theirs = psio::to_pssz(&ClassAfter {
                v,
                tag: text(tag),
                note: text(note),
            });
            assert!(
                matches!(get::<NextClass>(&theirs), Err(Refused::Pssz(_))),
                "{theirs:?}"
            );
        }
    }
}

/// A record whose `v()` gives another member than the first.
#[derive(Debug, Clone, PartialEq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Elsewhere {
    first: u8,
    v: Option<u8>,
}

impl Record for Elsewhere {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v.unwrap_or(0)
    }
}

#[test]
fn a_record_whose_v_is_not_its_first_member_is_read_by_the_first_and_refused_by_its_own() {
    let plain = |first, v| psio::to_pssz(&Elsewhere { first, v: Some(v) });
    // The first member is what is read as the version...
    assert!(matches!(
        get::<Elsewhere>(&plain(3, 1)),
        Err(Refused::Version { found: 3, known: 1 })
    ));
    // ...and where it is this build's, the record's own word is held to
    // it: another, and the record is the version it says.
    assert!(matches!(
        get::<Elsewhere>(&plain(1, 5)),
        Err(Refused::Version { found: 5, known: 1 })
    ));
}

#[test]
fn a_refusal_is_a_few_plain_words_with_its_numbers_in_decimal() {
    let words = |refused: Refused| refused.to_string();
    assert_eq!(
        [
            words(Refused::TooLarge {
                bytes: 16257,
                most: 16256
            }),
            words(Refused::Version { found: 2, known: 1 }),
            words(Refused::Version { found: 0, known: 1 }),
            // (psio's refusal carries psio's own words, whatever they are.)
            words(Refused::Pssz(psio::pssz::PsszError::new("psio's words"))),
        ],
        [
            "too large (16257 bytes; at most 16256)",
            "written by a newer version (2; this one knows 1)",
            "written by another version (0; this one knows 1)",
            "not valid (psio's words)",
        ]
    );
}

#[test]
fn a_new_case_is_no_record_under_the_same_version_and_another_builds_under_the_next() {
    let theirs = |v| StyledGrown {
        v,
        style: Some(StyleGrown::Faint),
        place: None,
    };
    let placed = |v| StyledGrown {
        v,
        style: None,
        place: Some(PlaceMore::Named(7)),
    };
    // THE SAME `v`: this build cannot skip a case it does not know, and the
    // bytes are no record to it. Only psio's refusal can say so.
    for no_record in [theirs(1), placed(1)] {
        assert!(matches!(
            get::<Styled>(&psio::to_pssz(&no_record)),
            Err(Refused::Pssz(_))
        ));
    }
    // THE NEXT `v`: another build's record, by its version, with the case
    // never looked at.
    for another in [theirs(2), placed(2)] {
        assert!(matches!(
            get::<Styled>(&psio::to_pssz(&another)),
            Err(Refused::Version { found: 2, known: 1 })
        ));
    }
    // The cases this build knows read as its own, from the later build's
    // declaration too.
    let known = psio::to_pssz(&StyledGrown {
        v: 1,
        style: Some(StyleGrown::Bold),
        place: Some(PlaceMore::Boxed(Inner { a: 1, b: None })),
    });
    let mine = Styled {
        v: 1,
        style: Some(Style::Bold),
        place: Some(Place::Boxed(Inner { a: 1, b: None })),
    };
    assert!(matches!(read::<Styled>(&known), Ok((shown, false)) if shown == mine));
}

#[test]
fn what_a_later_build_wrote_is_read_and_told_and_cannot_be_written_back() {
    let mine = First {
        v: 1,
        tag: None,
        note: Some("mine".into()),
    };
    let theirs = set(Grown {
        v: 1,
        tag: None,
        note: Some("mine".into()),
        more: Some(7),
    })
    .unwrap_or_default();
    // This build reads what it knows and says there is more...
    assert!(matches!(read::<First>(&theirs), Ok((shown, true)) if shown == mine));
    // ...and there is no record to write back: what this build would write
    // is NOT what was written.
    assert_eq!(
        (
            get::<First>(&theirs).map(|got| got.known()).ok(),
            set(mine.clone()).map(|plain| plain == theirs).ok()
        ),
        (Some(Err(Later)), Some(false))
    );
    // Nothing later, nothing told, and the record is the caller's to change
    // and write: this build's own bytes, and a later build's whose new
    // member is not set (they are the same bytes).
    let unset = set(Grown {
        v: 1,
        tag: None,
        note: Some("mine".into()),
        more: None,
    });
    for plain in [set(mine.clone()), unset] {
        let plain = plain.unwrap_or_default();
        assert!(matches!(read::<First>(&plain), Ok((shown, false)) if shown == mine));
        let changed = get::<First>(&plain)
            .ok()
            .and_then(|got| got.known().ok())
            .map(|mut record| {
                record.tag = Some("new".into());
                set(record).and_then(|plain| read::<First>(&plain))
            });
        assert!(matches!(changed, Some(Ok((First { tag: Some(tag), .. }, false))) if tag == "new"));
    }
}

/// WHAT THE DOC OF `Got` WARNS OF: a copy of what was lent is the caller's
/// own record, `set` takes it, and what is written has lost the later
/// build's member.
#[test]
fn a_copy_of_what_was_lent_is_written_and_has_lost_the_later_builds_member() {
    // (The later build's member: four bytes that stand nowhere else in the record.)
    const MORE: u32 = 0xa1b2_c3d4;
    let holds = |plain: &[u8]| plain.windows(4).any(|four| four == MORE.to_le_bytes());
    let more = |plain: &[u8]| read::<Grown>(plain).ok().map(|(record, _)| record.more);
    let mine = set(First {
        v: 1,
        tag: None,
        note: Some("mine".into()),
    })
    .unwrap_or_default();
    let theirs = set(Grown {
        v: 1,
        tag: None,
        note: Some("mine".into()),
        more: Some(MORE),
    })
    .unwrap_or_default();
    // This build is lent the record, and writes a copy of what it was lent: that builds, and is taken.
    let back = get::<First>(&theirs)
        .and_then(|got| set(got.shown().clone()))
        .unwrap_or_default();
    // The later member's bytes were in what was read and are not in what was written; the later build reads
    // its member out of the one and none out of the other; and what was written is, byte for byte, this
    // build's own record.
    assert_eq!(
        (
            holds(&theirs),
            more(&theirs),
            holds(&back),
            more(&back),
            !back.is_empty() && back == mine
        ),
        (true, Some(Some(MORE)), false, Some(None), true)
    );
}

#[test]
fn a_later_member_of_a_record_inside_the_record_is_told_wherever_it_is() {
    let inner = |c| InnerGrown {
        a: 1,
        b: None,
        c: Some(c),
    };
    let known = Inner { a: 1, b: None };
    let cases = [
        (
            "alone",
            OuterGrown {
                v: 1,
                one: Some(inner(2)),
                ..OuterGrown::default()
            },
            Outer {
                v: 1,
                one: Some(known.clone()),
                ..Outer::default()
            },
        ),
        (
            "in a list",
            OuterGrown {
                v: 1,
                many: Some(vec![inner(2), inner(3)]),
                ..OuterGrown::default()
            },
            Outer {
                v: 1,
                many: Some(vec![known.clone(), known.clone()]),
                ..Outer::default()
            },
        ),
        (
            "in a case of a variant",
            OuterGrown {
                v: 1,
                place: Some(PlaceGrown::Boxed(inner(2))),
                ..OuterGrown::default()
            },
            Outer {
                v: 1,
                place: Some(Place::Boxed(known.clone())),
                ..Outer::default()
            },
        ),
        (
            "in a map, for a key",
            OuterGrown {
                v: 1,
                by: Some(BTreeMap::from([(4, inner(2))])),
                ..OuterGrown::default()
            },
            Outer {
                v: 1,
                by: Some(BTreeMap::from([(4, known.clone())])),
                ..Outer::default()
            },
        ),
    ];
    for (place, theirs, mine) in cases {
        assert!(
            matches!(read::<Outer>(&psio::to_pssz(&theirs)), Ok((shown, true)) if shown == mine),
            "{place}"
        );
    }
    // (The variant's other case, with no record in it, has nothing later.)
    let bare = OuterGrown {
        v: 1,
        place: Some(PlaceGrown::Bare(3)),
        ..OuterGrown::default()
    };
    let mine = Outer {
        v: 1,
        place: Some(Place::Bare(3)),
        ..Outer::default()
    };
    assert!(matches!(read::<Outer>(&psio::to_pssz(&bare)), Ok((shown, false)) if shown == mine));
}

/// FOR AN APP'S OWN TESTS (`settings::testing`): a line of a vectors file
/// is a record's name, its text and its bytes; the schema is psio's, on one
/// line; and a kept file is compared always and written only on the word
/// for it.
#[test]
fn the_helper_for_an_apps_vectors_makes_its_lines_and_holds_a_file_to_them() {
    let record = First {
        v: 1,
        tag: Some("t".into()),
        note: None,
    };
    let later = Grown {
        v: 1,
        tag: None,
        note: None,
        more: Some(7),
    };
    assert_eq!(
        (
            testing::line("one", record).as_str(),
            testing::line_of("later", &later).as_str()
        ),
        (
            "one {\"v\":1,\"tag\":\"t\",\"note\":null} 0201020174\n",
            "later {\"v\":1,\"tag\":null,\"note\":null,\"more\":7} 0401040506000007000000\n"
        )
    );
    // The schema is psio's own of that record, as its JSON and a line end.
    let psios = psio::pssz::schema_ir::schema_for::<First>().ok();
    assert_eq!(
        Some(testing::schema::<First>()),
        psios.map(|(schema, _)| psio::to_json(&schema) + "\n")
    );

    let path = format!(
        "{}/settings-helper-{}.txt",
        env!("CARGO_TARGET_TMPDIR"),
        std::process::id()
    );
    // Whether the file was held to `now`; `again`: the word to write it, or
    // none for the environment's own (`kept`).
    let held = |now: &str, again: Option<bool>| {
        std::panic::catch_unwind(|| match again {
            Some(again) => testing::held(&path, now, again),
            None => testing::kept(&path, now),
        })
        .is_ok()
    };
    let said = std::env::var_os("UPDATE_VECTORS").is_some();
    let outcomes = [
        // No file yet, and no word to write one.
        held("one\n", Some(false)),
        // Written on the word, and then it is what is there.
        held("one\n", Some(true)),
        held("one\n", Some(false)),
        // Another text is not what is there, and comparing wrote nothing.
        held("two\n", Some(false)),
        held("one\n", Some(false)),
        // By the environment's word alone it is written only where that
        // is set.
        held("two\n", None),
    ];
    let _ = std::fs::remove_file(&path);
    assert_eq!(outcomes, [false, true, true, false, true, said]);
}
