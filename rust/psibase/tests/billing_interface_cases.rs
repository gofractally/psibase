//! The records of the billing interface, as bytes
//! (`psibase::services::billing`).
//!
//! `transact` calls the service that bills with a record for each call,
//! and a record grows by the format's rule alone: an optional member at
//! its end, with every width as it was on the first day (the module's
//! head quotes the specification). Three things are held here:
//!
//! * the widths and caps of the first day, of each record and of each
//!   action's argument list, and that the checks which hold them can say
//!   no (`the_records_of_the_seam_keep_their_first_shape`);
//! * that growth is what it is said to be: an older reader drops an
//!   appended member and a newer one reads a member an older writer left
//!   out as absent
//!   (`an_older_reader_drops_an_appended_member_and_a_newer_one_reads_absent`);
//! * the bytes: `doc/consensus/vectors/billing-interface.json` holds what
//!   the format's packer writes for values of each record, as the record
//!   and as the argument list of its action, and both languages read it
//!   (`the_seam_vectors_read_the_same_in_both_languages`; the C++ reader
//!   is the case "The records of the billing interface are the bytes of
//!   the vectors" of packages/system/Transact/test/Transact-test.cpp).
//!   The file is written again with
//!   `PSIBASE_WRITE_BILLING_INTERFACE_VECTORS=1`.
#![allow(non_snake_case)]

use psibase::services::billing::interface::billing_action_structs as args;
use psibase::services::billing::{
    first_shapes, BillingInit, QueueQuestion, SettlementStored, TransactionLimits,
    TransactionStart, TransactionUsage, MAX_CALLED_SERVICES, RECORD_CAP,
};
use psibase::{AccountNumber, BlockTime, StorageUsage};
use psio::pssz::{auto_pssz_width, pssz_evolves_from};
use serde_json::{json, Value};

fn vector_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../doc/consensus/vectors/billing-interface.json")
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

// ---------------------------------------------------------------------
// The values of the file. Every number is decimal text in it, an account
// is its number, a time its seconds.

fn usage_of(numbers: [u64; 4]) -> StorageUsage {
    StorageUsage {
        objectiveAdded: numbers[0],
        objectiveRemoved: numbers[1],
        writeOnlyAdded: numbers[2],
        writeOnlyRemoved: numbers[3],
    }
}

fn numbers_of(usage: &StorageUsage) -> Value {
    json!([
        usage.objectiveAdded.to_string(),
        usage.objectiveRemoved.to_string(),
        usage.writeOnlyAdded.to_string(),
        usage.writeOnlyRemoved.to_string(),
    ])
}

fn inits() -> Vec<(&'static str, BillingInit)> {
    vec![(
        "a billing service started in block 7",
        BillingInit {
            blockNum: 7,
            blockTime: BlockTime::from_ticks(1_700_000_007),
        },
    )]
}

fn starts() -> Vec<(&'static str, TransactionStart)> {
    vec![
        (
            "a transaction of 300 bytes with no claim",
            TransactionStart {
                payer: AccountNumber::new(0x0102_0304_0506_0708),
                actor: AccountNumber::new(0x1112_1314_1516_1718),
                netBytes: 300,
                claimGas: 0,
                blockNum: 1000,
                blockTime: BlockTime::from_ticks(1_700_000_123),
            },
        ),
        (
            "every member at its largest",
            TransactionStart {
                payer: AccountNumber::new(u64::MAX),
                actor: AccountNumber::new(u64::MAX - 1),
                netBytes: u32::MAX,
                claimGas: u64::MAX,
                blockNum: u32::MAX,
                blockTime: BlockTime::from_ticks(u32::MAX),
            },
        ),
    ]
}

fn limits() -> Vec<(&'static str, TransactionLimits)> {
    vec![
        (
            "no limit named: the default",
            TransactionLimits { runNs: None },
        ),
        (
            "200 ms",
            TransactionLimits {
                runNs: Some(200_000_000),
            },
        ),
    ]
}

fn usages() -> Vec<(&'static str, TransactionUsage)> {
    vec![
        (
            "nothing used, nothing stored, nobody called",
            TransactionUsage::default(),
        ),
        (
            "two root actions and three services",
            TransactionUsage {
                cpuNs: 1_234_567,
                systemStored: usage_of([100, 20, 3, 0]),
                storedByAction: vec![usage_of([500, 0, 0, 0]), usage_of([0, 148, 7, 9])],
                calledServices: vec![
                    AccountNumber::new(255),
                    AccountNumber::new(256),
                    AccountNumber::new(0x0102_0304_0506_0708),
                ],
            },
        ),
        (
            "as many services as an end record names",
            TransactionUsage {
                cpuNs: u64::MAX,
                systemStored: usage_of([0, 0, 0, 0]),
                storedByAction: vec![usage_of([1, 2, 3, 4])],
                calledServices: (1..=MAX_CALLED_SERVICES as u64)
                    .map(AccountNumber::new)
                    .collect(),
            },
        ),
    ]
}

fn settlements() -> Vec<(&'static str, SettlementStored)> {
    vec![(
        "a credit row made by settlement",
        SettlementStored {
            stored: usage_of([148, 0, 0, 0]),
        },
    )]
}

fn questions() -> Vec<(&'static str, QueueQuestion)> {
    vec![(
        "the queue asks for block 1001",
        QueueQuestion {
            blockNum: 1001,
            blockTime: BlockTime::from_ticks(1_700_000_124),
        },
    )]
}

/// A later form of the start record: its members and one optional after
/// them. Only this test has the type; `grown` of the file is a packing of
/// it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[pssz(max_dynamic_data = 253)]
struct StartWithOneMore {
    payer: AccountNumber,
    actor: AccountNumber,
    netBytes: u32,
    claimGas: u64,
    blockNum: u32,
    blockTime: BlockTime,
    more: Option<u64>,
}

/// A later form of the limits: one more limit, and after it a member
/// whose own type has no bound (text), which a record can take only under
/// a cap.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[pssz(max_dynamic_data = 253)]
struct LimitsWithTwoMore {
    runNs: Option<u64>,
    storeBytes: Option<u64>,
    note: Option<String>,
}

/// A later form of the end record.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct UsageWithOneMore {
    cpuNs: u64,
    systemStored: StorageUsage,
    storedByAction: Vec<StorageUsage>,
    #[psio(max = 64)]
    calledServices: Vec<AccountNumber>,
    more: Option<u64>,
}

const ADDED: u64 = 0x0a0b_0c0d_0e0f_1011;

fn grown_start() -> StartWithOneMore {
    let (_, start) = starts().remove(0);
    StartWithOneMore {
        payer: start.payer,
        actor: start.actor,
        netBytes: start.netBytes,
        claimGas: start.claimGas,
        blockNum: start.blockNum,
        blockTime: start.blockTime,
        more: Some(ADDED),
    }
}

fn grown_limits() -> LimitsWithTwoMore {
    LimitsWithTwoMore {
        runNs: Some(200_000_000),
        storeBytes: Some(ADDED),
        note: Some("a member this reader does not know".into()),
    }
}

fn grown_usage() -> UsageWithOneMore {
    let (_, usage) = usages().remove(1);
    UsageWithOneMore {
        cpuNs: usage.cpuNs,
        systemStored: usage.systemStored,
        storedByAction: usage.storedByAction,
        calledServices: usage.calledServices,
        more: Some(ADDED),
    }
}

fn case(record: &str, name: &str, members: Value, packed: &[u8], arguments: &[u8]) -> Value {
    let mut case = json!({ "record": record, "name": name });
    for (member, value) in members.as_object().unwrap() {
        case[member] = value.clone();
    }
    case["packed"] = json!(hex(packed));
    case["arguments"] = json!(hex(arguments));
    case
}

fn file() -> Value {
    let mut cases = Vec::new();
    for (name, value) in inits() {
        let members = json!({
            "blockNum": value.blockNum.to_string(),
            "blockTime": value.blockTime.ticks().to_string(),
        });
        let arguments = psio::to_pssz(&args::startBilling {
            facts: value.clone(),
        });
        cases.push(case(
            "BillingInit",
            name,
            members,
            &psio::to_pssz(&value),
            &arguments,
        ));
    }
    for (name, value) in starts() {
        let members = json!({
            "payer": value.payer.value.to_string(),
            "actor": value.actor.value.to_string(),
            "netBytes": value.netBytes.to_string(),
            "claimGas": value.claimGas.to_string(),
            "blockNum": value.blockNum.to_string(),
            "blockTime": value.blockTime.ticks().to_string(),
        });
        let arguments = psio::to_pssz(&args::startTransaction {
            start: value.clone(),
        });
        cases.push(case(
            "TransactionStart",
            name,
            members,
            &psio::to_pssz(&value),
            &arguments,
        ));
    }
    for (name, value) in limits() {
        let members = match value.runNs {
            Some(limit) => json!({ "runNs": limit.to_string() }),
            None => json!({}),
        };
        // (the limits are an answer and the argument of the call back
        // `transact::setTransactionLimits`, which has one argument too)
        let arguments = psio::to_pssz(&(value.clone(),));
        cases.push(case(
            "TransactionLimits",
            name,
            members,
            &psio::to_pssz(&value),
            &arguments,
        ));
    }
    for (name, value) in usages() {
        let by_action: Vec<Value> = value.storedByAction.iter().map(numbers_of).collect();
        let called: Vec<String> = value
            .calledServices
            .iter()
            .map(|service| service.value.to_string())
            .collect();
        let members = json!({
            "cpuNs": value.cpuNs.to_string(),
            "systemStored": numbers_of(&value.systemStored),
            "storedByAction": by_action,
            "calledServices": called,
        });
        let arguments = psio::to_pssz(&args::endTransaction {
            usage: value.clone(),
        });
        cases.push(case(
            "TransactionUsage",
            name,
            members,
            &psio::to_pssz(&value),
            &arguments,
        ));
    }
    for (name, value) in settlements() {
        let members = json!({ "stored": numbers_of(&value.stored) });
        let arguments = psio::to_pssz(&args::settlementStored {
            stored: value.clone(),
        });
        cases.push(case(
            "SettlementStored",
            name,
            members,
            &psio::to_pssz(&value),
            &arguments,
        ));
    }
    for (name, value) in questions() {
        let members = json!({
            "blockNum": value.blockNum.to_string(),
            "blockTime": value.blockTime.ticks().to_string(),
        });
        let arguments = psio::to_pssz(&args::canPushTransaction {
            block: value.clone(),
        });
        cases.push(case(
            "QueueQuestion",
            name,
            members,
            &psio::to_pssz(&value),
            &arguments,
        ));
    }

    let grown = json!([
        {
            "record": "TransactionStart",
            "reads": "a transaction of 300 bytes with no claim",
            "added": "an optional u64 after the six members, present",
            "packed": hex(&psio::to_pssz(&grown_start())),
        },
        {
            "record": "TransactionLimits",
            "reads": "200 ms",
            "added": "an optional u64 and an optional text after the limit, both present",
            "packed": hex(&psio::to_pssz(&grown_limits())),
        },
        {
            "record": "TransactionUsage",
            "reads": "two root actions and three services",
            "added": "an optional u64 after the four members, present",
            "packed": hex(&psio::to_pssz(&grown_usage())),
        },
    ]);

    json!({
        "about": "The records of the billing interface (rust/psibase/src/services/billing.rs; \
                  packages/system/Transact/include/services/system/BillingInterface.hpp): what \
                  transact hands the service that bills in each call, and what it is answered. \
                  Bytes are lower-case hex. Every number is decimal text; an account is its \
                  number and a time its seconds; what was stored is four numbers in the order \
                  objectiveAdded, objectiveRemoved, writeOnlyAdded, writeOnlyRemoved. Written by \
                  rust/psibase/tests/billing_interface_cases.rs \
                  (PSIBASE_WRITE_BILLING_INTERFACE_VECTORS=1) with the format's own packer.",
        "rule": [
            "each action takes one argument, a record. `packed` is the record and `arguments` \
             is the action's argument list, the tuple of that one record, as it stands in an \
             action's data. (The limits are the answer of startTransaction, and the argument of \
             transact's setTransactionLimits.)",
            "a record grows by an optional member at its end and in no other way, and no width \
             ever changes (pssz-spec.md, section 3.1, 'Evolution and width', and sections 7.5 \
             and 7.6). `records` states the widths of the first day: of the record, and of the \
             argument list that holds it",
            "five records declare the cap 253 (`recordCap`), with which the argument list is \
             one byte wide like the record; the caps do not move. The end record holds a list \
             with no bound, is four bytes wide, and declares no cap; its list of called \
             services holds at most `maxCalledServices` names",
            "`grown` are packings of a LATER form of a record, with members after those of \
             today. A reader of today reads each as the case of `cases` it names in `reads`: \
             the members it knows, and nothing of the rest",
        ],
        "recordCap": RECORD_CAP,
        "maxCalledServices": MAX_CALLED_SERVICES,
        "records": [
            { "record": "BillingInit", "action": "startBilling", "width": 1, "argumentsWidth": 1, "capped": true },
            { "record": "TransactionStart", "action": "startTransaction", "width": 1, "argumentsWidth": 1, "capped": true },
            { "record": "TransactionLimits", "action": "setTransactionLimits", "width": 1, "argumentsWidth": 1, "capped": true },
            { "record": "TransactionUsage", "action": "endTransaction", "width": 4, "argumentsWidth": 4, "capped": false },
            { "record": "SettlementStored", "action": "settlementStored", "width": 1, "argumentsWidth": 1, "capped": true },
            { "record": "QueueQuestion", "action": "canPushTransaction", "width": 1, "argumentsWidth": 1, "capped": true },
        ],
        "cases": cases,
        "grown": grown,
    })
}

// ---------------------------------------------------------------------

/// Records that are NO later form of a first shape, each by one change,
/// and a cap that would widen an argument list: what the checks of the
/// library's build refuse.
mod not_later_forms {
    use psibase::{AccountNumber, BlockTime, StorageUsage};

    /// A member appended that is not optional
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct LimitsWithARequiredMember {
        pub runNs: Option<u64>,
        pub storeBytes: u64,
    }

    /// The cap lowered
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 200)]
    pub struct LimitsUnderALowerCap {
        pub runNs: Option<u64>,
    }

    /// The cap moved to another width class
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 256)]
    pub struct LimitsUnderAWiderCap {
        pub runNs: Option<u64>,
    }

    /// A member retyped
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct StartWithAWiderSize {
        pub payer: AccountNumber,
        pub actor: AccountNumber,
        pub netBytes: u64,
        pub claimGas: u64,
        pub blockNum: u32,
        pub blockTime: BlockTime,
    }

    /// The bound of the list of called services lowered
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    pub struct UsageWithFewerServices {
        pub cpuNs: u64,
        pub systemStored: StorageUsage,
        pub storedByAction: Vec<StorageUsage>,
        #[psio(max = 32)]
        pub calledServices: Vec<AccountNumber>,
    }

    /// The limits under the cap 254, and under 255: later forms by the
    /// format's rule, and one byte wide themselves; the argument list
    /// that holds one is two bytes wide.
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 254)]
    pub struct LimitsUnder254 {
        pub runNs: Option<u64>,
    }

    #[derive(psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 255)]
    pub struct LimitsUnder255 {
        pub runNs: Option<u64>,
    }
}

/// THE WIDTHS AND CAPS OF THE FIRST DAY (the design's test 8). The
/// library's build fails where one moves (`const` assertions beside the
/// records); this test states them again where they print, and shows that
/// the two checks can say no.
///
/// FAULTS this fails from: a record that lost its cap, or whose cap was
/// raised to 254 or more (the argument list is then two bytes wide); a
/// bound put on the end record's list of root actions (the record is then
/// narrower than four bytes); a member appended that is not optional.
#[test]
fn the_records_of_the_seam_keep_their_first_shape() {
    use not_later_forms::*;

    // Each record is a later form of its first shape.
    assert!(pssz_evolves_from::<first_shapes::BillingInit, BillingInit>());
    assert!(pssz_evolves_from::<
        first_shapes::TransactionStart,
        TransactionStart,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::TransactionLimits,
        TransactionLimits,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::TransactionUsage,
        TransactionUsage,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::SettlementStored,
        SettlementStored,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::QueueQuestion,
        QueueQuestion,
    >());

    // The widths: 1, 1, 1, 4, 1, 1.
    assert_eq!(auto_pssz_width::<BillingInit>(), 1);
    assert_eq!(auto_pssz_width::<TransactionStart>(), 1);
    assert_eq!(auto_pssz_width::<TransactionLimits>(), 1);
    assert_eq!(auto_pssz_width::<TransactionUsage>(), 4);
    assert_eq!(auto_pssz_width::<SettlementStored>(), 1);
    assert_eq!(auto_pssz_width::<QueueQuestion>(), 1);

    // The argument lists: 1 byte, but the end's.
    assert_eq!(auto_pssz_width::<args::startBilling>(), 1);
    assert_eq!(auto_pssz_width::<args::startTransaction>(), 1);
    assert_eq!(auto_pssz_width::<args::endTransaction>(), 4);
    assert_eq!(auto_pssz_width::<args::settlementStored>(), 1);
    assert_eq!(auto_pssz_width::<args::canPushTransaction>(), 1);
    assert_eq!(auto_pssz_width::<(TransactionLimits,)>(), 1);

    // The bounds the format infers, which the caps stand above: a record
    // could grow without its cap only up to 255, and its argument list
    // not at all past 253.
    assert_eq!(psio::pssz::inferred_bound::<BillingInit>(), Some(9));
    assert_eq!(psio::pssz::inferred_bound::<TransactionStart>(), Some(37));
    assert_eq!(psio::pssz::inferred_bound::<TransactionLimits>(), Some(11));
    assert_eq!(psio::pssz::inferred_bound::<TransactionUsage>(), None);
    assert_eq!(psio::pssz::inferred_bound::<SettlementStored>(), Some(33));
    assert_eq!(psio::pssz::inferred_bound::<QueueQuestion>(), Some(9));
    // (a capped record counts as its cap in what holds it: 253 and 2)
    assert_eq!(
        psio::pssz::inferred_bound::<args::startTransaction>(),
        Some(RECORD_CAP + 2)
    );

    // WHAT THE CHECK REFUSES: each of these is no later form.
    assert!(!pssz_evolves_from::<
        TransactionLimits,
        LimitsWithARequiredMember,
    >());
    assert!(!pssz_evolves_from::<TransactionLimits, LimitsUnderALowerCap>());
    assert!(!pssz_evolves_from::<TransactionLimits, LimitsUnderAWiderCap>());
    assert!(!pssz_evolves_from::<TransactionStart, StartWithAWiderSize>());
    assert!(!pssz_evolves_from::<TransactionUsage, UsageWithFewerServices>());

    // WHY THE CAPS DO NOT MOVE, though the format would let them rise to
    // 255: the record stays one byte wide and is a later form by the
    // format's rule, and the argument list that holds it is two wide.
    assert!(pssz_evolves_from::<TransactionLimits, LimitsUnder254>());
    assert!(pssz_evolves_from::<TransactionLimits, LimitsUnder255>());
    assert_eq!(auto_pssz_width::<LimitsUnder254>(), 1);
    assert_eq!(auto_pssz_width::<(LimitsUnder254,)>(), 2);
    assert_eq!(auto_pssz_width::<(LimitsUnder255,)>(), 2);

    // The list of called services takes its bound and not one name more.
    let mut usage = TransactionUsage {
        calledServices: (1..=MAX_CALLED_SERVICES as u64)
            .map(AccountNumber::new)
            .collect(),
        ..Default::default()
    };
    let most = psio::try_to_pssz(&usage).expect("64 names");
    assert_eq!(
        psio::from_pssz::<TransactionUsage>(&most),
        Ok(usage.clone())
    );
    usage.calledServices.push(AccountNumber::new(65));
    assert!(psio::try_to_pssz(&usage).is_err(), "65 names");
}

/// GROWTH IS AN OPTIONAL MEMBER AT THE END, WHICH THE OTHER SIDE MAY
/// IGNORE (the design's test 9).
///
/// FAULTS this fails from: a reader that refuses a record with members it
/// does not know (an older billing service would then fail every
/// transaction of a newer `transact`); a reader that needs a member an
/// older writer did not write.
#[test]
fn an_older_reader_drops_an_appended_member_and_a_newer_one_reads_absent() {
    // The later forms are later forms.
    assert!(pssz_evolves_from::<TransactionStart, StartWithOneMore>());
    assert!(pssz_evolves_from::<TransactionLimits, LimitsWithTwoMore>());
    assert!(pssz_evolves_from::<TransactionUsage, UsageWithOneMore>());
    assert_eq!(auto_pssz_width::<StartWithOneMore>(), 1);
    assert_eq!(auto_pssz_width::<LimitsWithTwoMore>(), 1);
    assert_eq!(auto_pssz_width::<(LimitsWithTwoMore,)>(), 1);
    assert_eq!(auto_pssz_width::<UsageWithOneMore>(), 4);

    // AN OLDER READER DROPS what it does not know.
    let (_, start) = starts().remove(0);
    let later = psio::to_pssz(&grown_start());
    assert_ne!(later, psio::to_pssz(&start));
    assert_eq!(
        psio::from_pssz::<TransactionStart>(&later),
        Ok(start.clone())
    );

    let later = psio::to_pssz(&grown_limits());
    assert_eq!(
        psio::from_pssz::<TransactionLimits>(&later),
        Ok(TransactionLimits {
            runNs: Some(200_000_000)
        })
    );

    let (_, usage) = usages().remove(1);
    let later = psio::to_pssz(&grown_usage());
    assert_eq!(
        psio::from_pssz::<TransactionUsage>(&later),
        Ok(usage.clone())
    );

    // As an action's arguments too: the list of one record.
    let later = psio::to_pssz(&(grown_start(),));
    assert_eq!(
        psio::from_pssz::<args::startTransaction>(&later).map(|read| read.start),
        Ok(start.clone())
    );

    // A NEWER READER READS ABSENT what an older writer left out.
    let read: StartWithOneMore = psio::from_pssz(&psio::to_pssz(&start)).unwrap();
    assert_eq!(read.more, None);
    assert_eq!(read.payer, start.payer);
    let read: LimitsWithTwoMore = psio::from_pssz(&[0u8]).unwrap();
    assert_eq!((read.runNs, read.storeBytes, read.note), (None, None, None));
    let read: UsageWithOneMore = psio::from_pssz(&psio::to_pssz(&usage)).unwrap();
    assert_eq!(read.more, None);
    assert_eq!(read.calledServices, usage.calledServices);

    // An absent member at the end writes nothing: a later writer that has
    // nothing to say writes the record of today, byte for byte.
    let silent = StartWithOneMore {
        more: None,
        ..grown_start()
    };
    assert_eq!(psio::to_pssz(&silent), psio::to_pssz(&start));
}

fn members_usage(case: &Value, member: &str) -> StorageUsage {
    let numbers = case[member]
        .as_array()
        .unwrap_or_else(|| panic!("`{member}` of {case}"));
    assert_eq!(numbers.len(), 4);
    let number = |at: usize| -> u64 { numbers[at].as_str().unwrap().parse().unwrap() };
    usage_of([number(0), number(1), number(2), number(3)])
}

fn decimal(case: &Value, member: &str) -> u64 {
    case[member]
        .as_str()
        .unwrap_or_else(|| panic!("`{member}` of {case}"))
        .parse()
        .unwrap()
}

/// THE FILE HOLDS WHAT THE PACKER MAKES, AND WHAT IT HOLDS READS BACK AS
/// THE MEMBERS IT STATES (the design's test 10; this is the Rust reader).
///
/// The two lines the design worked out by hand are pinned by their bytes:
/// limits that name none are the one byte `00`, and a limit of 200 ms is
/// `01 01 00 c2 eb 0b 00 00 00 00`.
///
/// FAULTS this fails from: a member moved, retyped or left out in this
/// language alone; a cap or a bound that changes a width; a file edited
/// by hand.
#[test]
fn the_seam_vectors_read_the_same_in_both_languages() {
    let made = file();
    let mut text = serde_json::to_string_pretty(&made).unwrap();
    text.push('\n');
    let path = vector_path();
    if std::env::var_os("PSIBASE_WRITE_BILLING_INTERFACE_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    assert!(
        stored == text,
        "doc/consensus/vectors/billing-interface.json is not what this test makes \
         (PSIBASE_WRITE_BILLING_INTERFACE_VECTORS=1 writes it). It makes:\n{text}"
    );

    // The two lines worked out by hand, before any encoder ran.
    assert_eq!(psio::to_pssz(&TransactionLimits { runNs: None }), [0x00u8]);
    assert_eq!(
        psio::to_pssz(&TransactionLimits {
            runNs: Some(200_000_000)
        }),
        [0x01u8, 0x01, 0x00, 0xc2, 0xeb, 0x0b, 0x00, 0x00, 0x00, 0x00]
    );
    // The sizes the design counted: 9, 37 and 33 bytes, and 2 more as an
    // argument; the end record 52 bytes and 32 for each root action, 8
    // for each service.
    let (_, init) = inits().remove(0);
    assert_eq!(psio::to_pssz(&init).len(), 9);
    let (_, start) = starts().remove(0);
    assert_eq!(psio::to_pssz(&start).len(), 37);
    assert_eq!(psio::to_pssz(&args::startTransaction { start }).len(), 39);
    let (_, stored_after) = settlements().remove(0);
    assert_eq!(psio::to_pssz(&stored_after).len(), 33);
    let (_, usage) = usages().remove(1);
    assert_eq!(psio::to_pssz(&usage).len(), 52 + 32 * 2 + 8 * 3);

    // READ FROM THE FILE: each case's bytes give the members it states,
    // as the record and as the argument list.
    let file: Value = serde_json::from_str(&stored).unwrap();
    let cases = file["cases"].as_array().unwrap();
    let mut read = std::collections::BTreeMap::<String, usize>::new();
    for case in cases {
        let record = case["record"].as_str().unwrap();
        *read.entry(record.to_string()).or_default() += 1;
        let packed = unhex(&case["packed"]);
        let arguments = unhex(&case["arguments"]);
        let time = |member: &str| BlockTime::from_ticks(decimal(case, member) as u32);
        match record {
            "BillingInit" => {
                let stated = BillingInit {
                    blockNum: decimal(case, "blockNum") as u32,
                    blockTime: time("blockTime"),
                };
                assert_eq!(psio::from_pssz::<BillingInit>(&packed), Ok(stated.clone()));
                let call: args::startBilling = psio::from_pssz(&arguments).unwrap();
                assert_eq!(call.facts, stated);
            }
            "TransactionStart" => {
                let stated = TransactionStart {
                    payer: AccountNumber::new(decimal(case, "payer")),
                    actor: AccountNumber::new(decimal(case, "actor")),
                    netBytes: decimal(case, "netBytes") as u32,
                    claimGas: decimal(case, "claimGas"),
                    blockNum: decimal(case, "blockNum") as u32,
                    blockTime: time("blockTime"),
                };
                assert_eq!(
                    psio::from_pssz::<TransactionStart>(&packed),
                    Ok(stated.clone())
                );
                let call: args::startTransaction = psio::from_pssz(&arguments).unwrap();
                assert_eq!(call.start, stated);
            }
            "TransactionLimits" => {
                let stated = TransactionLimits {
                    runNs: case.get("runNs").map(|_| decimal(case, "runNs")),
                };
                assert_eq!(
                    psio::from_pssz::<TransactionLimits>(&packed),
                    Ok(stated.clone())
                );
                let (call,): (TransactionLimits,) = psio::from_pssz(&arguments).unwrap();
                assert_eq!(call, stated);
            }
            "TransactionUsage" => {
                let stated = TransactionUsage {
                    cpuNs: decimal(case, "cpuNs"),
                    systemStored: members_usage(case, "systemStored"),
                    storedByAction: case["storedByAction"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|action| members_usage(&json!({ "of": action }), "of"))
                        .collect(),
                    calledServices: case["calledServices"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|service| {
                            AccountNumber::new(service.as_str().unwrap().parse().unwrap())
                        })
                        .collect(),
                };
                assert_eq!(
                    psio::from_pssz::<TransactionUsage>(&packed),
                    Ok(stated.clone())
                );
                let call: args::endTransaction = psio::from_pssz(&arguments).unwrap();
                assert_eq!(call.usage, stated);
            }
            "SettlementStored" => {
                let stated = SettlementStored {
                    stored: members_usage(case, "stored"),
                };
                assert_eq!(
                    psio::from_pssz::<SettlementStored>(&packed),
                    Ok(stated.clone())
                );
                let call: args::settlementStored = psio::from_pssz(&arguments).unwrap();
                assert_eq!(call.stored, stated);
            }
            "QueueQuestion" => {
                let stated = QueueQuestion {
                    blockNum: decimal(case, "blockNum") as u32,
                    blockTime: time("blockTime"),
                };
                assert_eq!(
                    psio::from_pssz::<QueueQuestion>(&packed),
                    Ok(stated.clone())
                );
                let call: args::canPushTransaction = psio::from_pssz(&arguments).unwrap();
                assert_eq!(call.block, stated);
            }
            other => panic!("no such record: {other}"),
        }
    }
    // (every record has a case, or the loop above held nothing for it)
    for record in file["records"].as_array().unwrap() {
        let name = record["record"].as_str().unwrap();
        assert!(
            read.get(name).copied().unwrap_or(0) > 0,
            "no case of {name}"
        );
    }

    // A PACKING OF A LATER FORM reads as the case it names.
    for grown in file["grown"].as_array().unwrap() {
        let packed = unhex(&grown["packed"]);
        let named = cases
            .iter()
            .find(|case| case["record"] == grown["record"] && case["name"] == grown["reads"])
            .unwrap_or_else(|| panic!("the case {} names", grown["reads"]));
        let today = unhex(&named["packed"]);
        assert_ne!(packed, today);
        match grown["record"].as_str().unwrap() {
            "TransactionStart" => assert_eq!(
                psio::from_pssz::<TransactionStart>(&packed),
                psio::from_pssz::<TransactionStart>(&today)
            ),
            "TransactionLimits" => assert_eq!(
                psio::from_pssz::<TransactionLimits>(&packed),
                psio::from_pssz::<TransactionLimits>(&today)
            ),
            "TransactionUsage" => assert_eq!(
                psio::from_pssz::<TransactionUsage>(&packed),
                psio::from_pssz::<TransactionUsage>(&today)
            ),
            other => panic!("no grown form of {other}"),
        }
    }
}
