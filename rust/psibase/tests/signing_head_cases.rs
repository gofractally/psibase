//! The head a signer reads, as a record that gains a member
//! (gofractally/psibase#3481).
//!
//! `SigningHead` (`GET /common/tapos/head`) is an extensible pSSZ record
//! and "may gain members". How a record gains one is the format's rule,
//! not a reader's (external/psio `docs/pssz-spec.md`, sections 7.2 and 7.3;
//! `docs/pssz-optional-evolution.md`): the member is an optional, it has
//! one slot in the fixed part that holds where its value begins, and the
//! value lies after the fixed part. A reader that knows only the members
//! of today reads them, takes each further slot as an offset, and passes
//! over the values.
//!
//! A reader by place that took "the first byte says how long the head is"
//! for the rule refuses the first head that has such a member, and takes
//! bytes that no packer writes. No shared case held any reader to the
//! format: the head of today is 67 bytes, on which both rules agree.
//!
//! `doc/consensus/vectors/signing-head.json` has the three cases that
//! tell the rules apart. Its bytes are made here, by the format's packer,
//! from a record that is the head's members and one more; the first test
//! holds the file to what the packer makes, and the second holds the
//! reader every Rust signer reads a head with (`SigningHead::of_packed`)
//! to the file.
#![allow(non_snake_case)]

use psibase::{Checksum256, NoSigningHead, SigningHead, TimePointSec};
use serde_json::{json, Value};

fn vector_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../doc/consensus/vectors")
        .join(name)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(v: &Value) -> Vec<u8> {
    let text = v.as_str().unwrap_or_else(|| panic!("not text: {v}"));
    assert!(text.len() % 2 == 0, "odd hex length: {text}");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// A head as it could be after it gained a member: the members of
/// [`SigningHead`], in its order, and one optional after them. Only this
/// test has the type; what it shows is the bytes the packer writes for
/// such a record.
///
/// The added member is a `u32`, so that the bound the format infers for
/// the record stays at most 255 (it is 73: the head's 67, the slot, one
/// byte more and the four of the value) and its offsets stay one byte
/// wide: a member that widened them would be another format, not a later
/// form of this one (the specification, section 3, "Evolution and width").
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct HeadWithOneMore {
    headNum: u32,
    headTime: TimePointSec,
    refBlockIndex: u8,
    refBlockNum: u32,
    refBlockId: Checksum256,
    isFinal: bool,
    claimGasLimit: u64,
    claimGasSetup: u64,
    added: Option<u32>,
}

/// What the added member holds where it is present: four bytes of 9, so
/// that its bytes are told at a glance from an offset, which here is 66
/// or more.
const ADDED: u32 = 0x0909_0909;

/// The head of every case: the one `signed-transaction.json` has under
/// `the newest final block is named`.
fn the_head() -> SigningHead {
    let mut id = [0u8; 32];
    id.copy_from_slice(&unhex(&json!(
        "000001839a51ae855aa243d1908c6f49e6363a9c3b9b4234effd31631ae377e9"
    )));
    SigningHead {
        headNum: 390,
        headTime: TimePointSec::from_ticks(1_800_000_000),
        refBlockIndex: 3,
        refBlockNum: 387,
        refBlockId: id.into(),
        isFinal: true,
        claimGasLimit: 4_294_967_296,
        claimGasSetup: 100_000,
    }
}

fn with_one_more(head: &SigningHead, added: Option<u32>) -> HeadWithOneMore {
    HeadWithOneMore {
        headNum: head.headNum,
        headTime: head.headTime,
        refBlockIndex: head.refBlockIndex,
        refBlockNum: head.refBlockNum,
        refBlockId: head.refBlockId,
        isFinal: head.isFinal,
        claimGasLimit: head.claimGasLimit,
        claimGasSetup: head.claimGasSetup,
        added,
    }
}

/// The bytes of the three cases, in the file's order.
struct Made {
    present: Vec<u8>,
    absent: Vec<u8>,
    not_offsets: Vec<u8>,
}

fn made() -> Made {
    let head = the_head();
    let present = psio::to_pssz(&with_one_more(&head, Some(ADDED)));
    let absent = psio::to_pssz(&with_one_more(&head, None));
    // The edit the file states: the slot is taken out, and the first byte
    // counts the four bytes of the value into the fixed part.
    let mut not_offsets = present.clone();
    not_offsets.remove(67);
    not_offsets[0] = 70;
    Made {
        present,
        absent,
        not_offsets,
    }
}

const PRESENT: &str = "an added member is present";
const ABSENT: &str = "an added member is absent";
const NOT_OFFSETS: &str = "four bytes more in the fixed part that are not offsets";

/// The known members as `signed-transaction.json` writes a head's: 64-bit
/// integers as decimal text.
fn members(head: &SigningHead) -> Vec<(&'static str, Value)> {
    vec![
        ("headNum", json!(head.headNum)),
        ("headTime", json!(head.headTime.ticks().to_string())),
        ("refBlockIndex", json!(head.refBlockIndex)),
        ("refBlockNum", json!(head.refBlockNum)),
        ("refBlockId", json!(hex(&head.refBlockId[..]))),
        ("isFinal", json!(head.isFinal)),
        ("claimGasLimit", json!(head.claimGasLimit.to_string())),
        ("claimGasSetup", json!(head.claimGasSetup.to_string())),
    ]
}

fn case(name: &str, made: &str, more: &[(&str, Value)], packed: &[u8]) -> Value {
    let mut case = serde_json::Map::new();
    case.insert("name".into(), json!(name));
    case.insert("made".into(), json!(made));
    case.insert("packed".into(), json!(hex(packed)));
    for (member, value) in more {
        case.insert((*member).into(), value.clone());
    }
    Value::Object(case)
}

/// The file, as this test writes it.
fn file() -> Value {
    let head = the_head();
    let made = made();
    let accepted = |and: &[(&'static str, Value)]| {
        let mut more = vec![("outcome", json!("accepted"))];
        more.extend(members(&head));
        more.extend(and.iter().cloned());
        more
    };
    json!({
        "about": "The head a signer reads (GET /common/tapos/head; doc/consensus/claims.md, \
                  section 8) as a record that gains a member: gofractally/psibase#3481. The head \
                  of today is 67 bytes, which a reader by place and a reader of the format read \
                  alike; these cases are the ones they read differently. Bytes are lower-case \
                  hex; 64-bit integers are decimal text. Written by \
                  rust/psibase/tests/signing_head_cases.rs \
                  (PSIBASE_WRITE_SIGNING_HEAD_VECTORS=1), which packs with the format's own \
                  packer: `packed` of an accepted case is a packing as the packer wrote it, and \
                  `packed` of the refused case is a packing with the one edit its `made` states.",
        "rule": [
            "the head is an extensible pSSZ record. The bound the format infers for it is 67, \
             at most 255, so the size of its fixed part and every offset is ONE byte \
             (pssz-spec.md, sections 2.2 and 3). Byte 0 is the size of the fixed part; the fixed \
             part begins at byte 1; the eight members known today are 66 bytes of it",
            "a member the head gains is an optional after the eight. It has one slot, of one \
             byte, in the fixed part: the distance from the start of the fixed part (byte 1) to \
             the member's value. The value lies AFTER the fixed part, never in it (sections \
             5.1.1 and 7.2). No member may widen the offsets: with every member it gains, the \
             bound the format infers for the head stays at most 255 (an optional counts its \
             slot, one byte more and the bound of its value: 6 for a u32); a member without a \
             bound (text, a list) is no later form of this head (section 3, 'Evolution and \
             width')",
            "an added member that is absent, with no later member present, has no slot: the \
             packer writes the record as if the member did not exist (section 7.2, pruning)",
            "a reader that knows the eight members reads them from the first 66 bytes of the \
             fixed part, takes every further byte of the fixed part as a slot, and passes over \
             the values behind the slots: it answers the eight members (sections 7.2 and 7.3 \
             and pssz-optional-evolution.md)",
            "a slot is an offset or the bytes are no head: the first slot is the size of the \
             fixed part (the first value begins where the fixed part ends), no slot is less \
             than the one before it, and none leads past the end of the bytes: 1 + slot is at \
             most their length. A head without a slot ends where its fixed part ends. This is \
             the check of pssz-optional-evolution.md and of the format's CHECKED readers (Rust \
             from_pssz, C++ validate_pssz and from_pssz, Python from_pssz, TypeScript decode). \
             pssz-spec.md, section 7.3 step 5 and section 10, as written do not make it: they \
             say such bytes are discarded. So a head is read with a checked reader; a trusted \
             decode or an unvalidated view may answer members from bytes this check refuses",
        ],
        "added": {
            "type": "optional u32",
            "value": ADDED,
            "valueBytes": hex(&ADDED.to_le_bytes()),
        },
        "outcomes": {
            "accepted": "a reader answers the eight members the case gives, and nothing of the \
                         added member",
            "refused": "the bytes are no head: a reader answers no member and signs for nothing. \
                        The refusal is the check of pssz-optional-evolution.md and of the \
                        format's CHECKED readers (Rust from_pssz, C++ validate_pssz and \
                        from_pssz, Python from_pssz, TypeScript decode); pssz-spec.md, section \
                        7.3 step 5 and section 10, as written do not make it. A head is read \
                        with a checked reader: a trusted decode or an unvalidated view may \
                        answer members from these bytes",
        },
        "cases": [
            case(
                PRESENT,
                "the head's eight members and, after them, the added member holding `added.value`, \
                 packed as one record",
                &accepted(&[]),
                &made.present,
            ),
            case(
                ABSENT,
                "the same record with the added member absent, packed: the packer writes no slot",
                &accepted(&[(
                    "equalTo",
                    json!("`packed` of `the newest final block is named` under `signingHead` of \
                           signed-transaction.json: the head as it is packed today"),
                )]),
                &made.absent,
            ),
            case(
                NOT_OFFSETS,
                "from `packed` of `an added member is present`: the slot (the byte at index 67, \
                 which holds 67) is taken out and byte 0 is changed from 67 to 70. The four \
                 bytes of the value, 09 09 09 09, then stand in the fixed part, where four \
                 slots would stand",
                &[
                    ("outcome", json!("refused")),
                    (
                        "why",
                        json!("the fixed part is 70 bytes, so the four bytes after the eight \
                               members are four slots. The first slot of a record is the size \
                               of its fixed part, 70, and no slot is less; each of these holds \
                               9, a place inside the eight members. This is the check of \
                               pssz-optional-evolution.md and of the format's CHECKED readers \
                               (Rust from_pssz, C++ validate_pssz and from_pssz, Python \
                               from_pssz, TypeScript decode). pssz-spec.md, section 7.3 step 5 \
                               and section 10, as written do not make it: by them the four \
                               bytes are discarded and the eight members answered. So a head \
                               is read with a checked reader; a trusted decode or an \
                               unvalidated view may answer members from these bytes"),
                    ),
                ],
                &made.not_offsets,
            ),
        ],
    })
}

/// THE FILE HOLDS WHAT THE PACKER MAKES, and the packer makes what the
/// format says. Written again with `PSIBASE_WRITE_SIGNING_HEAD_VECTORS=1`.
///
/// Why each line is here: a case is worth nothing to the other readers
/// unless its bytes are a packer's. So the bytes are taken apart against
/// the specification, not only compared with the file: the slot is where
/// 7.2 puts it and holds what 5.1.1 says, the absent member leaves the
/// head of today byte for byte, and the refused case is one stated edit
/// away from a packing.
#[test]
fn the_file_holds_the_cases_as_the_packer_makes_them() {
    let head = the_head();
    let plain = psio::to_pssz(&head);
    let Made {
        present,
        absent,
        not_offsets,
    } = made();

    // The record with one more member is a later form of the head, by the
    // format's own check: the same members first, an optional after them,
    // and offsets of the same width.
    assert!(psio::pssz::pssz_evolves_from::<SigningHead, HeadWithOneMore>());
    assert_eq!(plain.len(), 67);
    assert_eq!(plain[0], 66);

    // PRESENT: the fixed part is one slot longer; the eight members are
    // the same bytes; the slot holds the size of the fixed part, where the
    // value begins; the value is the last four bytes.
    assert_eq!(present.len(), 72);
    assert_eq!(present[0], 67);
    assert_eq!(present[1..67], plain[1..]);
    assert_eq!(present[67], 67);
    assert_eq!(present[68..], ADDED.to_le_bytes());
    assert_eq!(
        psio::from_pssz::<HeadWithOneMore>(&present),
        Ok(with_one_more(&head, Some(ADDED)))
    );

    // ABSENT: the head of today, and the one the other vector file has.
    assert_eq!(absent, plain);
    assert_eq!(
        psio::from_pssz::<HeadWithOneMore>(&absent),
        Ok(with_one_more(&head, None))
    );
    let signed: Value = serde_json::from_str(
        &std::fs::read_to_string(vector_path("signed-transaction.json")).unwrap(),
    )
    .unwrap();
    let today = signed["signingHead"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "the newest final block is named")
        .expect("the case of signed-transaction.json");
    assert_eq!(absent, unhex(&today["packed"]));

    // NOT OFFSETS: the first byte, the eight members, and four bytes of 9.
    assert_eq!(not_offsets.len(), 71);
    assert_eq!(not_offsets[0], 70);
    assert_eq!(not_offsets[1..67], plain[1..]);
    assert_eq!(not_offsets[67..], [9, 9, 9, 9]);
    // No packer writes it: the record that has the member does not read
    // it back either.
    assert!(psio::from_pssz::<HeadWithOneMore>(&not_offsets).is_err());

    let mut text = serde_json::to_string_pretty(&file()).unwrap();
    text.push('\n');
    let path = vector_path("signing-head.json");
    if std::env::var_os("PSIBASE_WRITE_SIGNING_HEAD_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    assert!(
        stored == text,
        "doc/consensus/vectors/signing-head.json is not what this test makes \
         (PSIBASE_WRITE_SIGNING_HEAD_VECTORS=1 writes it). It makes:\n{text}"
    );
}

/// The head a case gives member by member.
fn head_of(case: &Value) -> SigningHead {
    let number = |member: &str| -> u64 {
        case[member]
            .as_u64()
            .unwrap_or_else(|| panic!("`{member}` of {case}"))
    };
    let decimal = |member: &str| -> &str {
        case[member]
            .as_str()
            .unwrap_or_else(|| panic!("`{member}` of {case}"))
    };
    SigningHead {
        headNum: u32::try_from(number("headNum")).unwrap(),
        headTime: TimePointSec::from_ticks(decimal("headTime").parse().unwrap()),
        refBlockIndex: u8::try_from(number("refBlockIndex")).unwrap(),
        refBlockNum: u32::try_from(number("refBlockNum")).unwrap(),
        refBlockId: unhex(&case["refBlockId"]).try_into().unwrap(),
        isFinal: case["isFinal"].as_bool().unwrap(),
        claimGasLimit: decimal("claimGasLimit").parse().unwrap(),
        claimGasSetup: decimal("claimGasSetup").parse().unwrap(),
    }
}

/// THE READER OF A HEAD FOLLOWS THE FORMAT. `SigningHead::of_packed` is
/// what a tool, a plugin and a page's wasm read the node's answer with.
/// Every case of the file is read with it, and the answer is the file's:
///
/// * a head that gained a member, present: the eight members, and the
///   reader knows there was more;
/// * the same with the member absent: the eight members;
/// * four bytes in the fixed part that are not offsets: no head.
///
/// Why it matters: the day the head gains a member, a reader that refuses
/// the first signs nothing until it is replaced, wherever it is installed.
/// And a reader that takes the last reads a head out of bytes no node
/// packs. All the differences are gathered before the test fails, so that
/// a reader with another rule shows every case it reads differently.
#[test]
fn a_head_that_gained_a_member_is_read_and_slots_that_are_not_offsets_are_refused() {
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(vector_path("signing-head.json")).unwrap())
            .unwrap();
    let cases = file["cases"].as_array().expect("`cases`");
    let names: Vec<&str> = cases
        .iter()
        .map(|case| case["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, [PRESENT, ABSENT, NOT_OFFSETS]);

    let mut differences = Vec::new();
    let mut with_more = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let packed = unhex(&case["packed"]);
        let expected = match case["outcome"].as_str() {
            Some("accepted") => Ok(head_of(case)),
            Some("refused") => Err(NoSigningHead::NotTheRecord { len: packed.len() }),
            other => panic!("{name}: outcome {other:?}"),
        };
        let read = SigningHead::of_packed(&packed);
        if read != expected {
            differences.push(format!("{name}: read {read:?}, the file says {expected:?}"));
        }
        // What the format's reader itself says of the bytes: whether it
        // passed over members it does not know, and why it refuses.
        match psio::pssz::decode_checked::<psio::Pssz, SigningHead>(&packed) {
            Ok(decoded) => {
                let more = packed.len() > 67;
                assert_eq!(decoded.has_unknown, more, "{name}");
                with_more += usize::from(more);
            }
            Err(why) => {
                assert_eq!(case["outcome"], "refused", "{name}: {why}");
                assert_eq!(
                    why.to_string(),
                    "pssz: invalid record payload offset",
                    "{name}"
                );
            }
        }
    }
    assert!(
        differences.is_empty(),
        "the reader of a head does not follow the format:\n{}",
        differences.join("\n")
    );
    assert_eq!(
        with_more, 1,
        "one case has a member the reader does not know"
    );
}
