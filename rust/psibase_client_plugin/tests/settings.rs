//! A person's settings as one typed packed record (`pcp::settings`): the
//! size rule on the way in and on the way out, and the word about what a
//! later build wrote.

use pcp::settings::{get, set, Got, Record, Refused};
use psibase_client_plugin as pcp;
use psio::{PsszPack, PsszUnpack};

/// What a first build keeps. Packed it is 6 bytes, the tag and the note.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct First {
    v: u8,
    #[psio(max = 8)]
    tag: Option<String>,
    #[psio(max = 100)]
    note: Option<String>,
}
impl Record for First {
    const NAME: &'static str = "kept";
    const MOST: usize = 64;
}

/// The same record as a LATER build declares it: one more member, at the
/// end.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Later {
    v: u8,
    #[psio(max = 8)]
    tag: Option<String>,
    #[psio(max = 100)]
    note: Option<String>,
    more: Option<u32>,
}
impl Record for Later {
    const NAME: &'static str = "kept";
    const MOST: usize = 64;
}

/// `First` with room past its most: the same packed layout (a cap of the
/// same width), so its bytes are what `First`'s would be past the cap. As
/// a record it BREAKS THE RULE (its cap is wider than its most), which is
/// what shows that the most holds all the same.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 255)]
struct Roomy {
    v: u8,
    #[psio(max = 8)]
    tag: Option<String>,
    #[psio(max = 100)]
    note: Option<String>,
}
impl Record for Roomy {
    const NAME: &'static str = "kept";
    const MOST: usize = 64;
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
    const NAME: &'static str = "wide";
    const MOST: usize = 1024;
}

/// A record inside the record, and a list of them.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 16)]
struct Inner {
    a: u8,
    b: Option<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Outer {
    v: u8,
    one: Option<Inner>,
    #[psio(max = 4)]
    many: Option<Vec<Inner>>,
}
impl Record for Outer {
    const NAME: &'static str = "nested";
    const MOST: usize = 64;
}

/// The same two as a later build declares them: the INNER record has one
/// more member.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 16)]
struct InnerLater {
    a: u8,
    b: Option<u8>,
    c: Option<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct OuterLater {
    v: u8,
    one: Option<InnerLater>,
    #[psio(max = 4)]
    many: Option<Vec<InnerLater>>,
}
impl Record for OuterLater {
    const NAME: &'static str = "nested";
    const MOST: usize = 64;
}

/// A record with a note of `length` bytes: 6 bytes and the note.
fn noted(length: usize) -> First {
    First {
        v: 1,
        tag: None,
        note: Some("n".repeat(length)),
    }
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
        assert_eq!(
            get::<First>(&past),
            Err(Refused::TooLarge {
                bytes: First::MOST + 1,
                most: First::MOST
            })
        );
    }
    // Within the most, bytes that are no record are psio's to refuse, and
    // that refusal is not the size's.
    assert!(matches!(
        get::<First>(&[0xff; First::MOST]),
        Err(Refused::Pssz(_))
    ));
}

#[test]
fn a_record_of_exactly_the_most_is_written_and_read_back() {
    assert_eq!(
        set(&noted(58)).map(|plain| (plain.len(), get::<First>(&plain))),
        Ok((
            First::MOST,
            Ok(Got {
                record: noted(58),
                later: false
            })
        ))
    );
}

/// What `set` came to, where a panic inside it is an outcome like another.
fn written<R: Record + std::panic::RefUnwindSafe>(
    record: &R,
) -> std::thread::Result<Result<Vec<u8>, Refused>> {
    std::panic::catch_unwind(|| set(record))
}

#[test]
fn a_record_past_its_cap_is_refused_in_psios_word_and_nothing_is_written() {
    assert!(matches!(written(&noted(59)), Ok(Err(Refused::Pssz(_)))));
}

#[test]
fn a_record_past_65535_bytes_is_refused_the_same_and_nothing_panics() {
    let wide = Wide {
        v: 1,
        much: Some("m".repeat(66_000)),
        tag: Some("last".into()),
    };
    assert!(matches!(written(&wide), Ok(Err(Refused::Pssz(_)))));
}

#[test]
fn what_a_declaration_does_not_allow_is_psios_refusal_too() {
    // A tag past its bound, in a record well within its most.
    let tagged = First {
        v: 1,
        tag: Some("too long.".into()),
        note: None,
    };
    assert!(matches!(written(&tagged), Ok(Err(Refused::Pssz(_)))));
}

#[test]
fn a_record_whose_cap_is_wider_than_its_most_is_held_to_its_most_all_the_same() {
    let roomy = Roomy {
        v: 1,
        tag: None,
        note: Some("n".repeat(59)),
    };
    assert_eq!(
        set(&roomy),
        Err(Refused::TooLarge {
            bytes: Roomy::MOST + 1,
            most: Roomy::MOST
        })
    );
}

#[test]
fn what_a_later_build_wrote_is_read_and_told_and_not_silently_narrowed() {
    let mine = First {
        v: 1,
        tag: None,
        note: Some("mine".into()),
    };
    let theirs = Later {
        v: 1,
        tag: None,
        note: Some("mine".into()),
        more: Some(7),
    };
    let written = set(&theirs).expect("the later build's bytes");
    // This build reads what it knows and says there is more. What it would
    // write back is NOT what was written: that is what the word is for.
    assert_eq!(
        (
            get::<First>(&written),
            set(&mine).map(|plain| plain == written)
        ),
        (
            Ok(Got {
                record: mine.clone(),
                later: true
            }),
            Ok(false)
        )
    );
    // Nothing later, nothing told: this build's own bytes, and a later
    // build's whose new member is not set (they are the same bytes).
    let unset = Later {
        v: 1,
        tag: None,
        note: Some("mine".into()),
        more: None,
    };
    for plain in [set(&mine), set(&unset)] {
        assert_eq!(
            plain.and_then(|plain| get::<First>(&plain)),
            Ok(Got {
                record: mine.clone(),
                later: false
            })
        );
    }
}

#[test]
fn a_later_member_of_a_record_inside_the_record_is_told_too() {
    let inner = |c| InnerLater {
        a: 1,
        b: None,
        c: Some(c),
    };
    let known = Inner { a: 1, b: None };
    let cases = [
        (
            OuterLater {
                v: 1,
                one: Some(inner(2)),
                many: None,
            },
            Outer {
                v: 1,
                one: Some(known.clone()),
                many: None,
            },
        ),
        (
            OuterLater {
                v: 1,
                one: None,
                many: Some(vec![inner(2), inner(3)]),
            },
            Outer {
                v: 1,
                one: None,
                many: Some(vec![known.clone(), known.clone()]),
            },
        ),
    ];
    for (theirs, mine) in cases {
        assert_eq!(
            set(&theirs).and_then(|plain| get::<Outer>(&plain)),
            Ok(Got {
                record: mine,
                later: true
            })
        );
    }
}
