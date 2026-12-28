//! The limit on call depth and the trace (gofractally/psibase#2409): the twin
//! of libraries/psibase/common/tests/trace_depth.cpp, which has the
//! derivation. A trace whose chain of ActionTraces is K long reaches level
//! 4K + 3 of the encoding, one more as a member of a tuple or a row, and the
//! encoding has 64 levels: K <= 15, of which the first is the action the
//! node started. `ConfigRow::CALL_DEPTH_CEILING` is 14.
#![allow(non_snake_case)]

use psibase::*;

fn chain(k: u32) -> ActionTrace {
    let mut inner_traces = vec![InnerTrace {
        inner: InnerTraceEnum::ConsoleTrace(ConsoleTrace {
            console: "console".to_string().into(),
        }),
    }];
    if k > 1 {
        inner_traces.push(InnerTrace {
            inner: InnerTraceEnum::ActionTrace(chain(k - 1)),
        });
    }
    ActionTrace {
        action: Action {
            sender: account!("alice"),
            service: account!("bob"),
            method: method!("method"),
            rawData: vec![1, 2, 3].into(),
        },
        raw_retval: vec![4],
        inner_traces,
        total_time: psio::time::Duration::from_ticks(5),
        error: Some("error".to_string().into()),
    }
}

fn deep_trace(k: u32) -> TransactionTrace {
    TransactionTrace {
        action_traces: vec![chain(k)],
        error: Some("error".to_string().into()),
        cause: Some(12),
    }
}

#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
struct TraceRow {
    id: Checksum256,
    blockNum: u32,
    trace: TransactionTrace,
}

fn packs<T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszValidate<psio::pssz::Pssz>>(
    value: &T,
) -> bool {
    match psio::try_to_pssz(value) {
        // What was written is read back by the checking reader.
        Ok(bytes) => psio::validate_pssz::<T>(&bytes).is_ok(),
        Err(_) => false,
    }
}

fn packs_everywhere(t: &TransactionTrace) -> bool {
    packs(t)
        && packs(&(Checksum256::default(), t.clone()))
        && packs(&(Checksum256::default(), t.clone(), Some(vec![1u8])))
        && packs(&TraceRow {
            id: Checksum256::default(),
            blockNum: 1,
            trace: t.clone(),
        })
}

fn json_round_trips(t: &TransactionTrace) -> bool {
    let Ok(text) = std::panic::catch_unwind(|| psio::to_ijson(t)) else {
        return false;
    };
    // The reader a client uses (the transaction plugin), and psio's own
    let serde = serde_json::from_str::<TransactionTrace>(&text)
        .map(|back| psio::try_to_pssz(&back).ok() == psio::try_to_pssz(t).ok())
        .unwrap_or(false);
    let own = psio::from_ijson::<TransactionTrace>(&text)
        .map(|back| psio::try_to_pssz(&back).ok() == psio::try_to_pssz(t).ok())
        .unwrap_or(false);
    serde && own
}

const DEEPEST: u32 = ConfigRow::CALL_DEPTH_CEILING + 1;

#[test]
fn deepest_trace_packs() {
    assert_eq!(4 * DEEPEST as usize + 3 + 1, psio::pssz_checked::MAX_DEPTH);
    assert_eq!(
        ConfigRow::default().call_depth_limit(),
        ConfigRow::CALL_DEPTH_CEILING
    );
    assert!(packs_everywhere(&deep_trace(DEEPEST)));
    assert!(json_round_trips(&deep_trace(DEEPEST)));
    // The same bytes as C++ writes are what `pack` gives.
    assert_eq!(
        deep_trace(DEEPEST).pack(),
        psio::to_pssz(&deep_trace(DEEPEST))
    );
}

#[test]
fn one_deeper_has_no_encoding() {
    let over = deep_trace(DEEPEST + 1);
    assert!(!packs(&over));
    assert!(!packs(&(Checksum256::default(), over.clone())));
    assert!(!packs(&TraceRow {
        id: Checksum256::default(),
        blockNum: 1,
        trace: over.clone()
    }));
    assert!(!packs_everywhere(&over));
    // (The deepest has one level to spare when it is not a member of
    // anything, and none as a member: a member of a member has no encoding.)
    assert!(!packs(&Some(TraceRow {
        id: Checksum256::default(),
        blockNum: 1,
        trace: deep_trace(DEEPEST)
    })));
}

#[test]
fn packing_a_trace_without_an_encoding_gives_the_cut_trace() {
    for failed in [true, false] {
        let mut deep = deep_trace(DEEPEST + 5);
        if !failed {
            deep.error = None;
        }
        assert!(!packs(&deep));

        // No panic, and the thread packs as before afterwards.
        let cut: TransactionTrace = psio::from_pssz(&deep.pack()).unwrap();
        assert!(cut.is_cut());
        assert_eq!(cut.error_text(), deep.error_text());
        let InnerTraceEnum::ConsoleTrace(note) = &cut.action_traces[0].inner_traces[0].inner else {
            panic!("the note is console output");
        };
        let note = note.console.to_string();
        assert!(note.contains("max depth exceeded"), "{note}");
        assert!(note.ends_with("its action traces are omitted."));

        let id = Checksum256::from([7u8; 32]);
        let packed = pack_with_trace(&deep, |t| (id, t));
        let (got_id, got): (Checksum256, TransactionTrace) = psio::from_pssz(&packed).unwrap();
        assert_eq!(got_id, id);
        assert!(got.is_cut());
        assert_eq!(got.error_text(), deep.error_text());

        // A failed pack leaves nothing behind on the thread: the deepest
        // trace that has an encoding still has one.
        assert!(packs_everywhere(&deep_trace(DEEPEST)));
    }
    let fine = deep_trace(DEEPEST);
    assert!(!fine.is_cut());
    assert_eq!(fine.pack(), psio::to_pssz(&fine));
    assert_eq!(
        pack_with_trace(&fine, |t| (Checksum256::default(), t)),
        psio::to_pssz(&(Checksum256::default(), fine.clone()))
    );
}

#[test]
fn a_config_row_stored_before_the_call_limits_reads_their_defaults() {
    let old: Vec<u8> = (0..21)
        .map(|i| {
            u8::from_str_radix(
                &"140100000002000000030000000020000000e00000"[2 * i..2 * i + 2],
                16,
            )
            .unwrap()
        })
        .collect();
    let row: ConfigRow = psio::from_pssz(&old).unwrap();
    assert_eq!(row.maxKeySize, 1);
    assert_eq!(row.maxHistoryEvents, 57344);
    assert_eq!(row.maxCallDepth, None);
    assert_eq!(row.maxServicesPerTransaction, None);
    assert_eq!(row.call_depth_limit(), 14);
    assert_eq!(row.services_limit(), 32);
    // A row that sets neither is written as it always was.
    assert_eq!(psio::to_pssz(&row), old);
    let hex: String = psio::to_pssz(&ConfigRow::default())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, "148000000000008000000040000020000000e00000");

    let mut set = row.clone();
    set.maxCallDepth = Some(9);
    set.maxServicesPerTransaction = Some(17);
    let back: ConfigRow = psio::from_pssz(&psio::to_pssz(&set)).unwrap();
    assert_eq!(back.call_depth_limit(), 9);
    assert_eq!(back.services_limit(), 17);
}

#[test]
fn the_call_limits_have_a_range() {
    let with = |depth: Option<u32>, services: Option<u32>| {
        ConfigRow {
            maxCallDepth: depth,
            maxServicesPerTransaction: services,
            ..ConfigRow::default()
        }
        .call_limits_error()
    };
    let (d0, d1) = (ConfigRow::CALL_DEPTH_FLOOR, ConfigRow::CALL_DEPTH_CEILING);
    let (s0, s1) = (
        ConfigRow::SERVICES_PER_TRANSACTION_FLOOR,
        ConfigRow::SERVICES_PER_TRANSACTION_CEILING,
    );
    assert_eq!(with(None, None), None);
    assert_eq!(with(Some(d0), Some(s0)), None);
    assert_eq!(with(Some(d1), Some(s1)), None);
    for depth in [0, 1, d0 - 1] {
        assert_eq!(
            with(Some(depth), None),
            Some("maxCallDepth too small for the transaction that sets it")
        );
    }
    assert_eq!(
        with(Some(d1 + 1), None),
        Some("maxCallDepth too big for a trace to be encoded")
    );
    for services in [0, 1, s0 - 1] {
        assert_eq!(
            with(None, Some(services)),
            Some("maxServicesPerTransaction too small for the transaction that sets it")
        );
    }
    assert_eq!(
        with(None, Some(s1 + 1)),
        Some("maxServicesPerTransaction too big")
    );
}

/// The note that stands for a trace too large or too deep to send is a
/// line of its own in the console output a client prints: it ends with a
/// line end, so that the note of the next transaction, or whatever is
/// printed after it, does not run on from it. Console output that a service
/// wrote is printed as it was written. (The fault: three such notes of one
/// boot printed as one line.)
#[test]
fn the_note_of_a_cut_trace_is_printed_as_a_line() {
    let note =
        deep_trace(1).cut("is 5 bytes packed, more than the 4 that transact+1 keeps and sends");
    assert!(note.is_cut());
    assert_eq!(
        note.console().to_string(),
        "The trace of this transaction is 5 bytes packed, more than the 4 that transact+1 keeps and sends: its action traces are omitted.\n"
    );
    assert_eq!(
        format!("{}{}", note.console(), note.console())
            .lines()
            .count(),
        2
    );
    assert_eq!(deep_trace(2).console().to_string(), "consoleconsole");
}
