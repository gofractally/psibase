//! The milestone test (plan M0, T13): chains produced by the C++ `psinodec`
//! are executed here and everything the C++ left is compared.
//!
//! These need a full capture, which is too large to store (the genesis
//! block alone is 11 MB of service code), so each test prints SKIPPED
//! without its variable (and fails without it under `PSINODE_REQUIRE=1`):
//!
//! ```text
//! # the two scenarios of capture_chain.py (blocks, signed checksums, state)
//! PSINODE_DIFFTEST_CORPUS=/tmp/psinoder-fixtures-full
//! # a `single` capture made with this branch's capture_chain.py: also
//! # traces.jsonl (every pushed transaction and the C++ node's answer) and,
//! # optionally, a.db<N>.statedump for every database
//! PSINODE_REPLAY_CAPTURE=/tmp/psinoder-exec-cap2/out/single
//! ```
//!
//! `NOTES.md` of `psinode-native` has the commands that make them.

use psibase::SignedBlock;
use psinode_replay::{replay, traces, Chain, Options, Replayer, Report, TraceReport};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Scratch {
        let path =
            std::env::temp_dir().join(format!("psinoder-exec-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Scratch(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(variable: &str) -> Option<PathBuf> {
    match std::env::var_os(variable).map(PathBuf::from) {
        Some(path) if path.is_dir() => Some(path),
        other => {
            if psinode_difftest::corpus::required() {
                panic!(
                    "PSINODE_REQUIRE=1: {variable} must name a capture directory (it is {other:?})"
                );
            }
            println!("SKIPPED: {variable} does not name a capture");
            None
        }
    }
}

fn files(dir: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.exists())
        .collect()
}

fn options(scratch: &Scratch) -> Options {
    Options {
        database: scratch.0.clone(),
        until: None,
        // Compiled services are kept between runs of the tests: in the
        // build tree, which is removed with the build, not in the
        // temporary folder.
        artifacts: Some(Path::new(env!("CARGO_TARGET_TMPDIR")).join("exec-test-artifacts")),
        keep_traces: false,
        keep_events: false,
        progress: false,
        recorded: Vec::new(),
    }
}

fn run(name: &str, paths: &[PathBuf], recorded: Vec<traces::Recorded>) -> (Chain, Report) {
    let mut chain = Chain::default();
    chain.add_files(paths).unwrap();
    let scratch = Scratch::new(name);
    let mut options = options(&scratch);
    options.recorded = recorded;
    let report = replay(&chain, &options).unwrap();
    (chain, report)
}

fn summary(name: &str, chain: &Chain, report: &Report) {
    println!(
        "{name}: {} of {} blocks replayed, {} transactions, {} proofs, {} block signatures verified ({} blocks unsigned), {} of {} signed state checksums equal, {} states and {} rows compared {:?}",
        report.blocks_replayed,
        chain.blocks.len(),
        report.transactions,
        report.proofs_verified,
        report.block_signatures_verified,
        report.block_signatures_unsigned,
        report.checksums_equal,
        chain.checksums.len(),
        report.states_compared,
        report.rows_compared,
        report.rows_by_database
    );
    for tolerated in &report.tolerated {
        let text = tolerated.to_string();
        println!("  not consensus: {}", &text[..text.len().min(400)]);
    }
}

/// Why a state of the capture cannot be compared, proven from the capture's
/// own `block-ids.txt` (every block id the C++ nodes logged, and which node
/// logged it as what), or the reason the proof fails.
///
/// A state is compared at the block it is of, so that block must be among
/// the replayed blocks, which come from the recordings of the links between
/// nodes and from the snapshot's block log. A node that produced blocks
/// while it had no live peer (a CFT leader goes on producing until its
/// timeout after the last follower stopped) is dumped at a head that no
/// link carried: timing of the capture, nothing of the replay. That is what
/// is accepted here, and only when the logs say so: the head was logged by
/// one node alone. A head that another node also logged went over a
/// recorded link, so its absence from the replayed chain is a defect.
fn not_comparable(dir: &Path, head: &psibase::Checksum256) -> Result<String, String> {
    let id = psinode_replay::hex(&head[..]).to_uppercase();
    let path = dir.join("block-ids.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "{}: {e}: nothing says where block {id} was seen",
            path.display()
        )
    })?;
    let Some(line) = text
        .lines()
        .find(|line| line.split(' ').nth(1) == Some(id.as_str()))
    else {
        return Err(format!("{} does not list block {id}", path.display()));
    };
    // "<number> <id> <node>:<what>,<node>:<what>": `what` has spaces.
    let entries: Vec<&str> = line
        .splitn(3, ' ')
        .nth(2)
        .unwrap_or("")
        .split(',')
        .collect();
    let mut nodes: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry.split(':').next())
        .filter(|node| !node.is_empty())
        .collect();
    nodes.sort();
    nodes.dedup();
    match nodes.as_slice() {
        [node] => Ok(format!(
            "block {} ({id}) was logged by node {node} alone ({}): no recorded link carried it",
            psibase::get_block_num(head),
            entries.join(", ")
        )),
        _ => Err(format!(
            "block {id} was logged by {} nodes ({}), so a recorded link carried it, and it is not among the replayed blocks",
            nodes.len(),
            entries.join(", ")
        )),
    }
}

fn assert_equal(name: &str, dir: &Path, chain: &Chain, report: &Report) {
    summary(name, chain, report);
    if let Some(divergence) = &report.divergence {
        panic!("{name}: FIRST DIFFERENCE: {divergence}");
    }
    assert_eq!(report.blocks_replayed as usize, chain.blocks.len());
    // Every checksum of a block of the chain was compared and was equal.
    let ids: std::collections::BTreeSet<_> = chain
        .blocks
        .values()
        .map(|b| psibase::block_id(&b.block.header))
        .collect();
    let on_chain = ids
        .iter()
        .filter(|id| chain.checksums.contains_key(*id))
        .count();
    assert_eq!(report.checksums_equal as usize, on_chain);
    assert!(report.checksums_equal > 0);
    // Every state at a block of the chain was compared. A state at any
    // other block is reported, and passes only with the capture's proof
    // that the block was never on a recorded link.
    let (reachable, unreachable): (Vec<_>, Vec<_>) =
        chain.expected.iter().partition(|e| ids.contains(&e.head));
    assert_eq!(
        report.states_compared as usize,
        reachable.len(),
        "{name}: a state at a block of the replayed chain was not compared"
    );
    for state in unreachable {
        match not_comparable(dir, &state.head) {
            Ok(why) => println!("  not comparable: {}: {why}", state.name),
            Err(why) => panic!("{name}: state {} was not compared: {why}", state.name),
        }
    }
    assert!(report.states_compared > 0);
    assert!(report.rows_compared > 0);
}

/// The proof of `not_comparable` on a block list like the capture's: a head
/// one node logged alone is accepted, one that a second node logged, one
/// the list does not have, and a capture without the list are not.
#[test]
fn a_state_off_the_chain_needs_the_captures_proof() {
    let scratch = Scratch::new("block-ids");
    std::fs::create_dir_all(&scratch.0).unwrap();
    let id = |n: u8| {
        let mut bytes = [n; 32];
        bytes[..4].copy_from_slice(&u32::from(n).to_be_bytes());
        psibase::Checksum256::from(bytes)
    };
    let line = |n: u8, who: &str| {
        format!(
            "{n} {} {who}\n",
            psinode_replay::hex(&id(n)[..]).to_uppercase()
        )
    };
    assert!(not_comparable(&scratch.0, &id(7))
        .unwrap_err()
        .contains("block-ids.txt"));
    std::fs::write(
        scratch.0.join("block-ids.txt"),
        format!(
            "# block ids\n{}{}",
            line(7, "a:New head block,a:Produced block"),
            line(8, "a:Produced block,c:Accepted block,c:New head block")
        ),
    )
    .unwrap();
    let why = not_comparable(&scratch.0, &id(7)).unwrap();
    assert!(
        why.contains("block 7 ") && why.contains("node a alone"),
        "{why}"
    );
    assert!(not_comparable(&scratch.0, &id(8))
        .unwrap_err()
        .contains("2 nodes"));
    assert!(not_comparable(&scratch.0, &id(9))
        .unwrap_err()
        .contains("does not list"));
}

/// Acceptance 1: the `single` chain (boot, accounts, a signed transaction, a
/// package install, transfers, a producer key rotation).
#[test]
fn single_chain() {
    let Some(corpus) = dir("PSINODE_DIFFTEST_CORPUS") else {
        return;
    };
    let dir = corpus.join("single");
    let paths = files(&dir, &["a.snapshot", "tap-a.p2pcap", "a.statedump"]);
    let (chain, report) = run("single", &paths, Vec::new());
    assert_equal("single", &dir, &chain, &report);
    assert!(report.proofs_verified > 0);
    assert!(report.block_signatures_verified > 0);
}

/// Acceptance 3: the `cluster` chain (four producers, CFT, BFT, back to CFT,
/// an election): every block's signature verified here, state equal at
/// every signed checkpoint.
#[test]
fn cluster_chain() {
    let Some(corpus) = dir("PSINODE_DIFFTEST_CORPUS") else {
        return;
    };
    let dir = corpus.join("cluster");
    let paths = files(
        &dir,
        &[
            "a.snapshot",
            "relay-b-a.p2pcap",
            "relay-c-b.p2pcap",
            "relay-d-c.p2pcap",
            "relay-c-a.p2pcap",
            "node-a.statedump",
        ],
    );
    let (chain, report) = run("cluster", &paths, Vec::new());
    assert_equal("cluster", &dir, &chain, &report);
    assert!(report.block_signatures_verified > 30);
}

/// Acceptance 1, 2 and 4 on a capture with traces: state as above, every
/// database of the stopped node row for row, and the trace of every
/// transaction the harness pushed, applied or failed, the native-function
/// conformance cases among them.
#[test]
fn single_chain_with_traces() {
    let Some(dir) = dir("PSINODE_REPLAY_CAPTURE") else {
        return;
    };
    let paths = files(
        &dir,
        &[
            "a.snapshot",
            "tap-a.p2pcap",
            "a.db0.statedump",
            "a.db1.statedump",
            "a.db2.statedump",
            "a.db3.statedump",
            "a.db4.statedump",
            "a.db5.statedump",
        ],
    );
    let recorded = traces::read_recorded(&dir.join("traces.jsonl")).unwrap();
    let (chain, report) = run("traces", &paths, recorded);
    assert_equal("single with traces", &dir, &chain, &report);
    let t = &report.trace_report;
    println!(
        "traces: {} recorded; applied {} of {} equal; failed {} of {} equal; refused {} of {} equal; {} action traces in full, {} run-mode calls by return value; {} not compared",
        t.recorded, t.applied_equal, t.applied, t.failed_equal, t.failed, t.refused_equal, t.refused,
        t.actions_compared, t.subjective_calls, t.skipped.len()
    );
    if t.later_head != 0 {
        println!(
            "  {} of the equal ones ran on a head later than the one the transaction was pushed at",
            t.later_head
        );
    }
    for skipped in &t.skipped {
        println!("  not compared: {skipped}");
    }
    for difference in &t.differences {
        if difference.contains(" (refused): ") {
            // Allowed, below: not a failure of this test.
            println!("  refusal differs (transact+1's HTTP handler is not replayed): {difference}");
        } else {
            println!("  TRACE DIFFERS: {difference}");
        }
    }
    assert!(
        t.applied > 50 && t.failed > 50,
        "the capture has few traces"
    );
    assert_eq!(t.applied, t.applied_equal);
    assert_eq!(t.failed, t.failed_equal);
    assert!(t.skipped.is_empty());
    // (the differences allowed are printed above)
    refusals_allowed_to_differ(t);
    assert!(t.refused_equal >= 1);
}

/// The one kind of difference a replay of a capture is allowed, for every
/// test that compares a capture's traces: a transaction the C++ node
/// refused without running it is answered by `transact+1` (`RTransact`, its
/// HTTP handler), which a replay does not run. NOTES.md of psinode-native
/// has the one known case. Fails if anything else differs; returns how many
/// refusals were allowed to differ.
fn refusals_allowed_to_differ(t: &TraceReport) -> u64 {
    let allowed = t.refused - t.refused_equal;
    assert_eq!(
        t.differences.len() as u64,
        allowed,
        "more differs than refusals a replay cannot answer ({allowed} of {} refusals \
         are allowed to differ):\n{}",
        t.refused,
        t.differences.join("\n")
    );
    allowed
}

/// A transaction that fails is run by the node on the head it has when a
/// thread of its run queue takes the run, which can be a block after the
/// head the capture read before it pushed. The capture records both ends
/// (`head`, `headAfter`); the trace is compared on each head between them
/// and must be equal on one. Shown on the capture's own traces, in three
/// runs of the replay:
///
/// 1. the heads as recorded: every failed trace is equal, and every refusal
///    but those a replay cannot answer (`refusals_allowed_to_differ`, the
///    one predicate for them, which `single_chain_with_traces` calls too);
/// 2. every `head` moved a block back: the same ones are equal, and those
///    that differ on the earlier head are each found on the later one;
/// 3. `headAfter` moved back as well, so that the head the node ran on is
///    not offered: those differ.
///
/// The transactions of 2 and of 3 are compared ONE BY ONE, by their place
/// in the recorded list, not as two counts that agree: what differs when
/// only the earlier head is offered is exactly what the run with the right
/// heads finds on a later one (and what is equal on none).
///
/// HOW MANY TRACES DEPEND ON THE HEAD IS NOT A SHARE OF A CAPTURE. A failed
/// trace differs on the head before for one reason. The transaction names
/// a block by an index, the low 7 bits of the number of the head it was
/// made for (`psibase::named_block`); on the head before, that index names
/// the block 128 earlier, and a chain of fewer than 130 blocks has none:
/// `transact` refuses with "the transaction names a block this chain does
/// not hold". From head 130 on the index names an older block there
/// instead, and which block it is, by its id, is only in what the keys
/// signed: an unsigned transaction is bound to no block's id, by design.
/// So the failed trace of an unsigned push made at head 130 or later is the
/// same on both heads, and so is that of a push that fails before the named
/// block is looked at. (No call puts the block into a trace any more:
/// billing once asked `transact` for it.) The capture's failing pushes are
/// unsigned, and how many of them come after block 129 depends on how fast
/// the run goes and on how many steps come before them. One capture of this
/// script had 110 of 113 failed traces that depend on the head; the other
/// three were a claim that names code the chain does not hold, and two
/// conformance cases pushed at head 131. Another capture of the same steps
/// had 99 of 113, which fits more pushes after block 129; that one was not
/// looked at push by push.
///
/// So the test asks for many such traces, more than 50, and for no share.
#[test]
fn a_failed_push_is_compared_on_the_heads_the_node_had() {
    let Some(dir) = dir("PSINODE_REPLAY_CAPTURE") else {
        return;
    };
    let paths = files(&dir, &["a.snapshot", "tap-a.p2pcap"]);
    let not_applied = |r: &traces::Recorded| r.trace.as_ref().is_none_or(|t| !t["error"].is_null());
    let read = |change: &dyn Fn(&mut traces::Recorded)| {
        let mut recorded = traces::read_recorded(&dir.join("traces.jsonl")).unwrap();
        for r in recorded.iter_mut().filter(|r| not_applied(r)) {
            change(r);
        }
        recorded
    };
    // (places in the recorded list, which is the same list in every run)
    let places = |list: &[usize]| list.iter().copied().collect::<BTreeSet<usize>>();

    // 1. The heads as recorded: equal.
    let (_, as_recorded) = run("heads-recorded", &paths, read(&|_| {}));
    let base = &as_recorded.trace_report;
    assert!(
        base.failed > 50,
        "the capture has few traces of failed transactions"
    );
    assert_eq!(
        base.failed,
        base.failed_equal,
        "{}",
        base.differences.join("\n")
    );
    // (the refusals a replay cannot answer, by the one predicate for them:
    // they are equal on no head, and nothing else is)
    let allowed = refusals_allowed_to_differ(base);
    let allowance = format!(
        "{allowed} of {} refusals were allowed to differ on the heads as recorded",
        base.refused
    );
    let on_none = places(&base.equal_on_none);
    assert_eq!(on_none.len() as u64, allowed, "{allowance}");
    assert!(base.skipped.is_empty());

    // 2. The head read a block early: the same ones are equal.
    let early = read(&|r| r.head = r.head.map(|h| h - 1));
    let (_, report) = run("heads-early", &paths, early);
    let t = &report.trace_report;
    assert_eq!((t.failed, t.refused), (base.failed, base.refused));
    assert_eq!(
        t.failed_equal,
        base.failed_equal,
        "{}",
        t.differences.join("\n")
    );
    assert_eq!(t.refused_equal, base.refused_equal, "{allowance}");
    assert_eq!(places(&t.equal_on_none), on_none, "{allowance}");
    assert!(t.skipped.is_empty());
    let later = places(&t.equal_later);
    assert_eq!(later.len() as u64, t.later_head);

    // 3. The head the node ran on is not among those offered: what was
    // found on the later head differs, and nothing is found later.
    let wrong = read(&|r| {
        r.head = r.head.map(|h| h - 1);
        r.head_after = r.head;
    });
    let (_, report) = run("heads-wrong", &paths, wrong);
    let t = &report.trace_report;
    assert_eq!((t.failed, t.refused), (base.failed, base.refused));
    assert_eq!(t.later_head, 0);
    assert!(t.equal_later.is_empty());
    assert_eq!(
        t.differences.len() as u64,
        (t.failed - t.failed_equal) + (t.refused - t.refused_equal)
    );
    let differ = places(&t.equal_on_none);
    assert_eq!(differ.len(), t.differences.len());

    // The same transactions, one by one.
    let found: BTreeSet<usize> = later.union(&on_none).copied().collect();
    assert_eq!(
        differ,
        found,
        "differ on the earlier head alone and are not found on a later one: {:?}; \
         found on a later head and do not differ on the earlier one alone: {:?} ({allowance})",
        differ.difference(&found).collect::<Vec<_>>(),
        found.difference(&differ).collect::<Vec<_>>()
    );

    // And there are many of them.
    assert!(
        later.len() > 50,
        "only {} of the {} pushes that were not applied depend on the head they ran on: \
         the capture makes its failing pushes after block 129, where an unsigned transaction \
         names an older block from either head and its failed trace no longer depends on the \
         head; make them earlier in capture_chain.py, or sign them",
        later.len(),
        base.failed + base.refused
    );
    println!(
        "heads: {} failed traces and {} refusals; a block early, {} are found on the later head and {} \
         are the same on both; {allowance}",
        base.failed,
        base.refused,
        later.len(),
        (base.failed + base.refused) as usize - later.len() - on_none.len()
    );
}

/// The trace comparison itself: a changed error, return value, argument or
/// call is reported.
#[test]
fn the_trace_comparison_sees_differences() {
    use psibase::{Action, ActionTrace, InnerTrace, InnerTraceEnum, TransactionTrace};
    let action =
        |service: &str, retval: &[u8], error: Option<&str>, inner: Vec<ActionTrace>| ActionTrace {
            action: Action {
                sender: "alice".parse().unwrap(),
                service: service.parse().unwrap(),
                method: "run".parse().unwrap(),
                rawData: vec![1, 2, 3],
            },
            raw_retval: retval.to_vec(),
            inner_traces: inner
                .into_iter()
                .map(|t| InnerTrace {
                    inner: InnerTraceEnum::ActionTrace(t),
                })
                .collect(),
            total_time: psio::time::Duration::from_ticks(5),
            error: error.map(Into::into),
        };
    let trace = |root: ActionTrace, error: Option<&str>| TransactionTrace {
        action_traces: vec![root],
        error: error.map(Into::into),
        cause: error.map(|_| 12),
    };
    let base = trace(
        action(
            "transact",
            b"",
            None,
            vec![action("tokens", b"\x07", None, vec![])],
        ),
        None,
    );
    let cpp = traces::to_json(&base);
    let equal = traces::compare(&cpp, &base).unwrap();
    assert_eq!(equal.actions, 2);
    // The time is not compared.
    let mut timed = base.clone();
    timed.action_traces[0].total_time = psio::time::Duration::from_ticks(99);
    assert!(traces::compare(&cpp, &timed).is_ok());
    let changed = [
        trace(
            action(
                "transact",
                b"",
                None,
                vec![action("tokens", b"\x08", None, vec![])],
            ),
            None,
        ),
        trace(
            action(
                "transact",
                b"",
                None,
                vec![action("symbol", b"\x07", None, vec![])],
            ),
            None,
        ),
        trace(
            action(
                "transact",
                b"",
                None,
                vec![action("tokens", b"\x07", Some("x"), vec![])],
            ),
            None,
        ),
        trace(action("transact", b"", None, vec![]), None),
        trace(
            action(
                "transact",
                b"",
                None,
                vec![action("tokens", b"\x07", None, vec![])],
            ),
            Some("failed"),
        ),
        trace(
            action(
                "transact",
                b"",
                None,
                vec![
                    action("tokens", b"\x07", None, vec![]),
                    action("tokens", b"\x07", None, vec![]),
                ],
            ),
            None,
        ),
    ];
    for (index, other) in changed.iter().enumerate() {
        assert!(traces::compare(&cpp, other).is_err(), "change {index}");
    }
    // A refusal the two give in the same words, with one action in the
    // recorded trace and none in the one made here: the line says the
    // counts, the words, and the action one has more.
    let refused = trace(
        action("transact", b"", None, vec![]),
        Some("refused at the door"),
    );
    let mut none = refused.clone();
    none.action_traces.clear();
    let said = traces::compare(&traces::to_json(&refused), &none).unwrap_err();
    assert!(said.starts_with("actionTraces: 1 in C++, 0 here"), "{said}");
    assert!(said.contains("refused at the door"), "{said}");
    assert!(said.contains("\"transact\""), "{said}");
    // A run-mode call as a node that applies the block has it: no action,
    // the same return value.
    let mut applied = base.clone();
    if let InnerTraceEnum::ActionTrace(inner) = &mut applied.action_traces[0].inner_traces[0].inner
    {
        inner.action = Action::default();
    }
    let compared = traces::compare(&cpp, &applied).unwrap();
    assert_eq!((compared.actions, compared.subjective_calls), (1, 1));
    if let InnerTraceEnum::ActionTrace(inner) = &mut applied.action_traces[0].inner_traces[0].inner
    {
        inner.raw_retval = vec![9];
    }
    assert!(traces::compare(&cpp, &applied).is_err());
}

/// Applies the blocks of `chain` up to and not including `stop`.
fn replayer_at(chain: &Chain, scratch: &Scratch, stop: u32) -> Replayer {
    let mut replayer = Replayer::new(&options(scratch)).unwrap();
    for num in 2..stop {
        let executed = replayer
            .execute(&chain.blocks[&num])
            .unwrap_or_else(|f| panic!("block {num}: {}", f.error));
        replayer.accept(executed.state).unwrap();
    }
    replayer
}

/// Whether a block or a proof was refused by the check of a signature:
/// the verify service's own words, or an error that names the service.
fn by_the_signature_check(error: &str) -> bool {
    error.contains("verify") || error.contains("signature invalid")
}

fn rejected(replayer: &Replayer, block: &SignedBlock, what: &str) -> String {
    match replayer.execute(block) {
        Ok(_) => panic!("{what}: the block was accepted"),
        Err(failure) => failure.error.to_string(),
    }
}

/// Acceptance 3, the other half (plan T12): a block whose signature, signed
/// bytes or producer is not what was signed is rejected, by the check that
/// is meant to reject it; and so is a transaction whose proof is not a
/// signature of it.
#[test]
fn mutated_blocks_are_rejected() {
    let Some(corpus) = dir("PSINODE_DIFFTEST_CORPUS") else {
        return;
    };
    // ── the cluster chain: a signed block made by one of several producers ──
    let mut chain = Chain::default();
    let cluster = corpus.join("cluster");
    chain
        .add_files(&files(
            &cluster,
            &[
                "a.snapshot",
                "relay-b-a.p2pcap",
                "relay-c-b.p2pcap",
                "relay-d-c.p2pcap",
            ],
        ))
        .unwrap();
    // The last signed block whose producer set has more than one member:
    // another producer of the set is a wrong producer with a valid claim.
    let target = *chain
        .blocks
        .iter()
        .filter(|(num, b)| !b.signature.is_empty() && chain.blocks.contains_key(&(**num + 1)))
        .map(|(num, _)| num)
        .next_back()
        .expect("a signed block");
    let scratch = Scratch::new("mutate-cluster");
    let replayer = replayer_at(&chain, &scratch, target);
    let good = &chain.blocks[&target];
    let mut checks = 0;

    // Every bit of the signature's first and last bytes, and one in the middle.
    for (byte, bit) in [(0usize, 0u8), (0, 7), (31, 3), (32, 0), (63, 0), (63, 7)] {
        let mut block = good.clone();
        block.signature[byte] ^= 1 << bit;
        let error = rejected(&replayer, &block, "flipped signature bit");
        assert!(
            by_the_signature_check(&error),
            "signature bit {byte}.{bit}: {error}"
        );
        checks += 1;
    }
    {
        let mut block = good.clone();
        block.signature.clear();
        let error = rejected(&replayer, &block, "no signature");
        assert!(by_the_signature_check(&error), "{error}");
        checks += 1;
    }
    // The signature of the block before, on this block.
    if let Some(other) = chain
        .blocks
        .get(&(target - 1))
        .filter(|b| !b.signature.is_empty())
    {
        let mut block = good.clone();
        block.signature = other.signature.clone();
        let error = rejected(&replayer, &block, "another block's signature");
        assert!(by_the_signature_check(&error), "{error}");
        checks += 1;
    }
    // The signed bytes: any header field changes the id that was signed.
    for change in 0..4 {
        let mut block = good.clone();
        match change {
            0 => block.block.header.term += 1,
            1 => block.block.header.commitNum = block.block.header.commitNum.wrapping_sub(1),
            2 => block.block.header.trxHash[5] ^= 1,
            _ => {
                block.block.header.time =
                    psibase::BlockTime::from_ticks(block.block.header.time.ticks() + 1)
            }
        }
        let error = rejected(&replayer, &block, "changed header");
        assert!(
            by_the_signature_check(&error),
            "header change {change}: {error}"
        );
        checks += 1;
    }
    // A producer that is not in the schedule.
    {
        let mut block = good.clone();
        block.block.header.producer = "notaproducer".parse().unwrap();
        let error = rejected(&replayer, &block, "unknown producer");
        assert_eq!(error, "Invalid producer for block");
        checks += 1;
    }
    // Another producer of the schedule: its claim is found, and the
    // signature is not one of its key.
    let others: Vec<_> = replayer
        .prev
        .producers
        .active_producers
        .keys()
        .chain(
            replayer
                .prev
                .next_producers
                .iter()
                .flat_map(|next| next.active_producers.keys()),
        )
        .filter(|name| **name != good.block.header.producer)
        .copied()
        .collect();
    for other in &others {
        let mut block = good.clone();
        block.block.header.producer = *other;
        let error = rejected(&replayer, &block, "another producer");
        assert!(by_the_signature_check(&error), "{error}");
        checks += 1;
    }
    // A transaction that was not in the block that was signed: the header
    // still verifies, and the id this node computes is not the block's.
    if good.block.transactions.len() > 1 {
        let mut block = good.clone();
        block.block.transactions.pop();
        let error = rejected(&replayer, &block, "a transaction removed");
        assert_eq!(error, "blockId does not match");
        checks += 1;
    }
    // The block itself is still accepted.
    replayer
        .execute(good)
        .unwrap_or_else(|f| panic!("the block as it was: {}", f.error));
    println!(
        "cluster block {target} (producers {}, {} others): {checks} mutations rejected",
        replayer.prev.producers,
        others.len()
    );
    assert!(checks >= 12);
    drop(replayer);

    // ── the single chain: a transaction with a proof ──
    let mut chain = Chain::default();
    chain
        .add_files(&files(&corpus.join("single"), &["tap-a.p2pcap"]))
        .unwrap();
    let Some((&target, good)) = chain
        .blocks
        .iter()
        .find(|(_, b)| b.block.proofs.iter().flatten().any(|p| !p.is_empty()))
    else {
        panic!("no signed transaction in the single chain");
    };
    let scratch = Scratch::new("mutate-single");
    let replayer = replayer_at(&chain, &scratch, target);
    let index = good
        .block
        .proofs
        .iter()
        .flatten()
        .position(|p| !p.is_empty())
        .unwrap();
    let mut proof_checks = 0;
    for (byte, bit) in [(0usize, 0u8), (20, 5), (63, 7)] {
        let mut block = good.clone();
        block.block.proofs.as_mut().unwrap()[index][0][byte] ^= 1 << bit;
        let error = rejected(&replayer, &block, "flipped proof bit");
        assert!(
            by_the_signature_check(&error),
            "proof bit {byte}.{bit}: {error}"
        );
        proof_checks += 1;
    }
    {
        let mut block = good.clone();
        block.block.proofs.as_mut().unwrap()[index].clear();
        let error = rejected(&replayer, &block, "proof removed");
        assert_eq!(error, "proofs and claims must have same size");
        proof_checks += 1;
    }
    replayer
        .execute(good)
        .unwrap_or_else(|f| panic!("the block as it was: {}", f.error));
    println!("single block {target}, transaction {index}: {proof_checks} mutated proofs rejected");
}
