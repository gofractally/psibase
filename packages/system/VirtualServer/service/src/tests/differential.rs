//! The service as it is now against the service as it was, on the same
//! chain (gofractally/psibase#2402).
//!
//! The changes of #2402 remove database reads and must change nothing
//! else: the same rows written, the same values returned, the same errors,
//! the same events. So the same transactions are run on two copies of one
//! chain, one running this crate's service and one running a pinned build
//! of the service from before those changes, and everything the two leave
//! behind is compared: every row of the objective databases, every
//! transaction trace, every event.
//!
//! THE OLD SERVICE is not in the repository. It is this crate at commit
//! e3640381f, built by
//! `tools/vserver-baseline.sh <build-dir>`, which prints the file's path;
//! the test is given that path in the environment variable
//! `VSERVER_BASELINE_WASM` and checks the file against `BASELINE_SHA256`
//! below (made with rustc 1.100.0; the script builds at a fixed path,
//! which the bytes depend on). Without the variable the test says so and
//! does nothing.
//!
//! WHAT IS TRUE OF THIS TEST TODAY: IT RUNS NOWHERE, AND IS NOT COUNTED AS
//! A TEST. It passes by doing nothing wherever `VSERVER_BASELINE_WASM` is
//! not set, and no run sets it: the baseline, e3640381f, is the service
//! from before `startBilling` (gofractally/psibase#3467) and from before
//! `useCpuSys` took a third argument, so it cannot run under the
//! `transact` of this tree, which calls both. A test that cannot fail
//! shows nothing. The baseline is not moved by the change that stopped
//! the report of a block's start (gofractally/psibase#3478), which is
//! meant to move figures; the run below is as it was written, for
//! whoever arms the guard again with a service that can run.
//!
//! The baseline is replaced deliberately. When the service is MEANT to
//! behave differently (a new field, a changed price), this test fails;
//! then the script's commit and the sha256 here are moved to the revision
//! just before the next change that is meant to alter nothing, in one
//! commit that says so.
//!
//! REPLACED ONCE MORE for gofractally/psibase#2445 (the baseline was
//! cf991bcc6), for what changed on purpose after it: an account's fuel is
//! in its account row with its disk, read once and written once a
//! transaction; a refill happens at the start of a transaction when the
//! fuel affords less CPU than a block holds, and no longer at the network
//! and CPU charges (the floor setting is gone); `get_resources` answers
//! two figures; no event is emitted for a disk movement, and the billing
//! record carries the disk figures; the curve, the pool and the surge
//! figures are one row; the block's start emits a UI event and keeps the
//! open bars. The baseline is the service as that left it, e3640381f.
//!
//! REPLACED ON PURPOSE for gofractally/psibase#2445 (the baseline was
//! 8c472338a). #2445 changes what billing does to every transaction that
//! stores or frees anything: each root action is settled for its own net
//! (`finishTx` takes one figure per root action); a net increase draws on
//! the payer's reserved disk before the market and may pay a surge fee; a
//! net decrease returns bytes to the payer's reserved disk or to the pool
//! of freed bytes and pays no tokens; the curve's collateral is its own
//! state; the rows and the events are others. The service of 8c472338a
//! cannot run under that `transact`. The baseline is the service as #2445
//! left it, cf991bcc6: the guard is armed for the next change that is
//! meant to alter nothing. (It is a commit after the change and not the
//! same commit: a commit cannot name its own hash.)
//!
//! REPLACED ON PURPOSE for gofractally/psibase#2437 (the baseline was
//! 16dccc3d3). #2437 changes what billing does to every transaction that
//! stores anything: storage is charged once at settlement, on the net of
//! what the transaction stored, by a new cost rule (a row is billed 128
//! and at least 128 more); `finishTx` takes what `transact` counted;
//! `useDiskSys` is gone, with `transact`'s notice of each write. The
//! service of 16dccc3d3 cannot run under that `transact`. The baseline is
//! the service as #2437 left it, 8c472338a: the guard is armed for the next
//! change that is meant to alter nothing. (It is a commit after the change
//! and not the same commit: a commit cannot name its own hash.)
//!
//! REPLACED ON PURPOSE for gofractally/psibase#2404 (the baseline was
//! 950038802, the parent of the first #2402 change). #2404 changes what
//! billing does: its fuel is an escrow of a kind of its own, on terms it
//! offers; it reads a payer's fuel row itself where it asked the token
//! service; it accepts its token at `init_billing`. The service of
//! 950038802 cannot run against the token service of #2404 at all (other
//! actions, other terms), so there is nothing to compare it with. The
//! baseline is now the service as #2404 left it, 06a1c6685: the guard is
//! armed for the next change that is meant to alter nothing. (It is one
//! commit after the change and not the same commit: a commit cannot name
//! its own hash.)
//!
//! WHAT #2404 CHANGED IN THE BILLING OF ONE AND THE SAME TRANSACTION, none
//! of which this test can show any more, since it now compares the branch
//! with itself: (1) billing enters the token service once a transaction
//! where it entered twice (the check before the run is a read of one
//! row), so the measured CPU a transaction is charged is less; (2) fuel is
//! at kind 31 of this service where it was at the token service's kind 2;
//! (3) the token service's rows have other sizes (an address row is 96
//! bytes with its key; a transfer that waits writes 182 bytes where it
//! wrote 263; an escrow opened by a deposit 182 where it was 110), so the
//! disk charged to a transaction that opens rows differs.
//!
//! REPLACED ONCE MORE for the acceptance change of #2404 (the baseline
//! was 06a1c6685): `init_billing` now ACCEPTS the billing token (`accept`,
//! with its event) before it sets its deposits to land and before its
//! offers, since a trustee holds only a token it has accepted; and every
//! transfer of the token service reads the token's record, so the CPU a
//! settlement is measured at differs. The service of 06a1c6685 cannot run
//! against that token service (its offers are refused: it has not
//! accepted). The baseline is the service as that change left it,
//! e29c4f83a.
//!
//! REPLACED ONCE MORE for proxied tokens and cancelling (#2404; the
//! baseline was e29c4f83a): the token service's `transfer` has an eighth
//! argument (`terms`, which this service passes as 0), so the service of
//! e29c4f83a cannot call it; and `init_billing` now takes only a token
//! that may not be proxied and whose issuer gave up taking, freezing AND
//! cancelling. The baseline is the service as that change left it,
//! 6aa0d821c.
//!
//! REPLACED ONCE MORE for prepaid credit (gofractally/psibase#2408; the
//! baseline was 6aa0d821c). #2408 changes what billing does on purpose, in
//! every transaction: a payer's fuel is a credit in this service's own
//! table, lowered by one write of that row at settlement, where it was a
//! token transfer out of the payer's escrow; the escrow is taken whole,
//! in one transfer, only when the credit runs low; the service reads no
//! row of the token service before a run whose credit is at or above the
//! floor; the three `consumed` history events of every transaction are
//! gone, and a UI event (and, for an account that asked, one history
//! event) says what it cost. So against the service of 6aa0d821c every
//! billed transaction differs in its trace, its rows and its events, as
//! it is meant to; what the change does is held by tests/credit.rs. The
//! baseline is the service as that change left it, 16dccc3d3: the guard is
//! armed for the next change that is meant to alter nothing.
//!
//! A LANDING RUN sets `VSERVER_BASELINE_REQUIRED=1` beside
//! `VSERVER_BASELINE_WASM`: without the baseline the test then FAILS
//! where it otherwise says so and does nothing.
//!
//! THE CLOCK: a transaction is billed for the CPU time it took, which is
//! never the same twice. Both copies run the mock `cpu-limit` service of
//! the tree's tests (packages/psibase_tests/src/MockCpuLimit.cpp), which
//! reports 100 microseconds for every transaction and enforces no limit.
//! It is taken as the build made it, `MockCpuLimit.wasm` in the build
//! directory (found from the tester's data directory, or named in
//! `MOCK_CPU_LIMIT_WASM`).

use super::helpers::{buy_fuel, initial_setup, send, Tokens, FEES};
use super::query::{get_disk_state, get_network_vars, get_server_specs};
use crate::tables::tables::BufferConfig;
use crate::Wrapper;
use psibase::services::token_types::{Quantity, TID};
use psibase::services::tokens::Address;
use psibase::services::virtual_server::fuel_address;
use psibase::{
    account, tester::PRODUCER_ACCOUNT, AccountNumber, ActionTrace, Chain, CodeByHashRow, CodeRow,
    DbId, InnerTraceEnum, KvHandle, KvMode, Push, ServiceWrapper, SignedTransaction, Table,
    Transaction, TransactionTrace, CODE_BY_HASH_TABLE, NATIVE_TABLE_PRIMARY_INDEX,
};

/// The commit the baseline is built from and the sha256 of the build
/// (`tools/vserver-baseline.sh`).
const BASELINE_COMMIT: &str = "e3640381f";
const BASELINE_SHA256: &str = "59D17DFBA50A5CF8FDCB7E88194049406C173A514014CE65AFA43523ED85F24C";

/// The old service and the mock clock, or why the test cannot run.
fn fixtures() -> Result<(Vec<u8>, Vec<u8>), String> {
    let baseline = std::env::var("VSERVER_BASELINE_WASM").map_err(|_| {
        format!(
            "VSERVER_BASELINE_WASM is not set (the service at {BASELINE_COMMIT}, built by tools/vserver-baseline.sh)"
        )
    });
    // A LANDING RUN sets VSERVER_BASELINE_REQUIRED=1: then the test may
    // not be skipped for want of the baseline, it fails.
    if let (Err(why), Ok(strict)) = (&baseline, std::env::var("VSERVER_BASELINE_REQUIRED")) {
        assert!(
            strict != "1",
            "{why}; and VSERVER_BASELINE_REQUIRED=1 says this run may not skip it"
        );
    }
    let baseline = baseline?;
    // From here on the test was asked for: what is wrong is an error.
    let old = std::fs::read(&baseline)
        .unwrap_or_else(|e| panic!("VSERVER_BASELINE_WASM={baseline}: {e}"));
    let sha = psio::to_hex(&psibase::sha256(&old)[..]);
    assert!(
        sha.eq_ignore_ascii_case(BASELINE_SHA256),
        "{baseline} is not the baseline this test was reviewed against: its sha256 is {sha}, expected {BASELINE_SHA256} (commit {BASELINE_COMMIT}, tools/vserver-baseline.sh)"
    );
    let mock = std::env::var("MOCK_CPU_LIMIT_WASM").unwrap_or_else(|_| {
        // <build>/share/psibase is the tester's data directory
        let data = std::env::var("PSIBASE_DATADIR").expect("PSIBASE_DATADIR");
        format!("{data}/../../MockCpuLimit.wasm")
    });
    let mock = std::fs::read(&mock).unwrap_or_else(|e| {
        panic!("the mock cpu-limit service, {mock}: {e} (it is built with the tree's tests; or name it in MOCK_CPU_LIMIT_WASM)")
    });
    Ok((old, mock))
}

const CPU_LIMIT: AccountNumber = account!("cpu-limit");
const TRANSACT: AccountNumber = psibase::services::transact::SERVICE;

/// Puts `code` in place of the code `account` runs, in the chain's native
/// tables directly: no transaction, so nothing is billed for it and the two
/// copies of the chain stay the same in everything but this.
fn replace_code(chain: &mut Chain, account: AccountNumber, code: &[u8]) {
    let mut row = CodeRow {
        codeNum: account,
        flags: 0,
        codeHash: Default::default(),
        vmType: 0,
        vmVersion: 0,
    };
    row = chain
        .kv_get::<CodeRow, _>(DbId::Native, &row.key())
        .unwrap()
        .expect("the account runs a service");
    // Code is stored as one Brotli stream with the size it inflates to,
    // under the hash of the stream.
    let stream = psibase::compress_code_quick(code);
    row.codeHash = psibase::sha256(&stream);
    let by_hash = CodeByHashRow {
        codeHash: row.codeHash.clone(),
        vmType: row.vmType,
        vmVersion: row.vmVersion,
        inflatedSize: u32::try_from(code.len()).expect("a module is under 4 GiB"),
        code: stream,
    };
    chain.kv_put(DbId::Native, &by_hash.key(), &by_hash);
    chain.kv_put(DbId::Native, &row.key(), &row);
}

/// Rows written between blocks are dropped when the next block starts,
/// unless the tester is told to keep them as the chain's state.
fn keep_what_was_written(chain: &Chain) {
    chain.select_chain();
    chain.commit_state();
    chain.start_block();
}

/// Every row of a database of `chain`.
fn rows(chain: &Chain, db: DbId) -> Vec<(Vec<u8>, Vec<u8>)> {
    chain.select_chain();
    let handle = KvHandle::new(db, &[], KvMode::Read);
    let mut out = Vec::new();
    let mut from = Vec::new();
    while let Some((key, value)) = psibase::kv_first(&handle, &from, &[]) {
        from = key.clone();
        from.push(0);
        out.push((key, value));
    }
    out
}

/// What a trace says happened, without how long it took.
fn told(trace: &TransactionTrace) -> Vec<String> {
    fn walk(atrace: &ActionTrace, depth: usize, out: &mut Vec<String>) {
        let a = &atrace.action;
        out.push(format!(
            "{depth} {} => {}::{} data={} retval={} error={:?}",
            a.sender,
            a.service,
            a.method,
            psio::to_hex(&a.rawData),
            psio::to_hex(&atrace.raw_retval),
            atrace.error_text(),
        ));
        for inner in &atrace.inner_traces {
            match &inner.inner {
                InnerTraceEnum::ActionTrace(child) => walk(child, depth + 1, out),
                InnerTraceEnum::ConsoleTrace(console) => {
                    out.push(format!("{depth} console {}", console.console))
                }
            }
        }
    }
    let mut out = vec![format!("error={:?}", trace.error_text())];
    for atrace in &trace.action_traces {
        walk(atrace, 0, &mut out);
    }
    out
}

/// The innermost call of this service that failed: where a charge was refused.
fn refused_in(trace: &TransactionTrace) -> Option<String> {
    fn walk(atrace: &ActionTrace, found: &mut Option<String>) {
        if atrace.error.is_some() && atrace.action.service == Wrapper::SERVICE {
            *found = Some(atrace.action.method.to_string());
        }
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, found);
            }
        }
    }
    let mut found = None;
    for atrace in &trace.action_traces {
        walk(atrace, &mut found);
    }
    found
}

fn push_all(chain: &Chain, actions: Vec<psibase::Action>) -> TransactionTrace {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    })
}

fn transfer(token: TID, from: AccountNumber, to: Address, amount: u64) -> psibase::Action {
    Tokens::pack_from(from).transfer(
        token,
        Address::own(from),
        to,
        amount.into(),
        "".into(),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    )
}

const REFUSED: &str = "has insufficient resource balance";

/// The transactions, the same for both copies. Returns each one's trace
/// under a name.
fn run(chain: &Chain, token: TID) -> Vec<(&'static str, TransactionTrace)> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let own = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE);
    let as_transact = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, TRANSACT);
    let mut traces = Vec::new();
    let mut did = |name: &'static str, trace: TransactionTrace, error: Option<&str>| {
        match (error, trace.error_text()) {
            (None, None) => {}
            (Some(wanted), Some(got)) if got.contains(wanted) => {}
            (wanted, got) => panic!("{name}: expected {wanted:?}, got {got:?}"),
        }
        traces.push((name, trace));
    };

    // Billing: its configuration, the producer's fuel, on.
    did("init_billing", own().init_billing(FEES, token).trace, None);
    did(
        "init_billing again",
        own().init_billing(FEES, token).trace,
        Some("Billing already initialized"),
    );
    did(
        "fund producer",
        send(chain, token, alice, PRODUCER_ACCOUNT, 60_000_0000).trace,
        None,
    );
    did(
        "producer's fuel",
        buy_fuel(
            chain,
            token,
            PRODUCER_ACCOUNT,
            PRODUCER_ACCOUNT,
            10_000_0000,
        )
        .trace,
        None,
    );
    did(
        "refresh_res, billing off",
        Wrapper::push_from(chain, alice).refresh_res().trace,
        None,
    );
    did("enable_billing", own().enable_billing().trace, None);
    did("enable_billing again", own().enable_billing().trace, None);
    did(
        "alice's fuel",
        buy_fuel(chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).trace,
        None,
    );
    did(
        "bob's fuel",
        buy_fuel(chain, token, PRODUCER_ACCOUNT, bob, 1_000_0000).trace,
        None,
    );

    // A transfer; a second, past the rows the first one made.
    did("transfer", send(chain, token, alice, bob, 1).trace, None);
    did(
        "transfer again",
        send(chain, token, alice, bob, 1).trace,
        None,
    );

    // A row written and then freed, billing on: charged, then refunded.
    let buffer = BufferConfig {
        threshold_percent: 0,
        capacity: 0,
    };
    did(
        "disk write",
        Wrapper::push_from(chain, alice)
            .conf_buffer(Some(buffer))
            .trace,
        None,
    );
    did(
        "disk free",
        Wrapper::push_from(chain, alice).conf_buffer(None).trace,
        None,
    );
    // Written and freed in one transaction, with a transfer between.
    let buffer = BufferConfig {
        threshold_percent: 0,
        capacity: 0,
    };
    did(
        "disk write and free in one",
        push_all(
            chain,
            vec![
                Wrapper::pack_from(alice).conf_buffer(Some(buffer)),
                transfer(token, alice, Address::own(bob), 2),
                Wrapper::pack_from(alice).conf_buffer(None),
            ],
        ),
        None,
    );

    // A named reserve pays for a transaction.
    let games = fuel_address(alice, Some("games"));
    did(
        "fund a reserve",
        Tokens::push_from(chain, PRODUCER_ACCOUNT)
            .transfer(
                token,
                Address::own(PRODUCER_ACCOUNT),
                games,
                500_0000u64.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
            .trace,
        None,
    );
    did(
        "billed to the reserve",
        push_all(
            chain,
            vec![
                Wrapper::pack_from(alice).bill_to_sub("games".into()),
                transfer(token, alice, Address::own(bob), 3),
            ],
        ),
        None,
    );
    // ... a reserve that holds nothing is refused
    did(
        "billed to an empty reserve",
        push_all(
            chain,
            vec![
                Wrapper::pack_from(alice).bill_to_sub("none".into()),
                transfer(token, alice, Address::own(bob), 3),
            ],
        ),
        Some(REFUSED),
    );
    // The reserve emptied into the main fuel, by the account being billed;
    // and again, empty.
    did(
        "del_res_sub",
        Wrapper::push_from(chain, alice)
            .del_res_sub("games".into())
            .trace,
        None,
    );
    did(
        "del_res_sub, empty",
        Wrapper::push_from(chain, alice)
            .del_res_sub("games".into())
            .trace,
        None,
    );
    // Emptied while it is the one being billed.
    did(
        "refund a reserve",
        Tokens::push_from(chain, PRODUCER_ACCOUNT)
            .transfer(
                token,
                Address::own(PRODUCER_ACCOUNT),
                fuel_address(alice, Some("games")),
                500_0000u64.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
            .trace,
        None,
    );
    did(
        "del_res_sub of the reserve being billed",
        push_all(
            chain,
            vec![
                Wrapper::pack_from(alice).bill_to_sub("games".into()),
                Wrapper::pack_from(alice).del_res_sub("games".into()),
            ],
        ),
        Some("cannot delete a sub-account that has pending billing"),
    );

    // Fuel bought inside the transaction it pays for.
    did(
        "refresh_res",
        push_all(
            chain,
            vec![
                transfer(token, alice, fuel_address(alice, None), 10_0000),
                Wrapper::pack_from(alice).refresh_res(),
                transfer(token, alice, Address::own(bob), 4),
            ],
        ),
        None,
    );

    // The server grows; the reserve budget shrinks.
    let mut vars = get_network_vars(chain);
    vars.obj_storage_bytes *= 2;
    did(
        "set_network_variables, more than the server has",
        own().set_network_variables(vars.clone()).trace,
        Some("Total storage allocation must not exceed available server storage"),
    );
    let mut specs = get_server_specs(chain);
    specs.storage_bytes *= 2;
    did("set_specs", own().set_specs(specs).trace, None);
    did(
        "set_network_variables",
        own().set_network_variables(vars).trace,
        None,
    );
    let decrease = get_disk_state(chain).max_reserve.quantity.value / 2;
    did(
        "reduce_disk_budget",
        own().reduce_disk_budget(Quantity::from(decrease)).trace,
        None,
    );
    did("net_min_unit", own().net_min_unit(16).trace, None);
    did("cpu_blocks_avg", own().cpu_blocks_avg(3).trace, None);
    did("net_rates", own().net_rates(300, 900).trace, None);
    did(
        "transfer at the new prices",
        send(chain, token, alice, bob, 5).trace,
        None,
    );
    let buffer = BufferConfig {
        threshold_percent: 0,
        capacity: 0,
    };
    did(
        "disk write at the new prices",
        Wrapper::push_from(chain, bob)
            .conf_buffer(Some(buffer))
            .trace,
        None,
    );
    did(
        "disk free at the new prices",
        Wrapper::push_from(chain, bob).conf_buffer(None).trace,
        None,
    );

    // Blocks, past two multiples of ten. (No block's start is reported to
    // the service: the next billed transaction brings its figures up over
    // all of them, and keeps those of the newest tenth in the history.)
    for _ in 0..21 {
        chain.start_block();
    }

    // An account without fuel, charged for bandwidth and for CPU: refused.
    did(
        "no fuel: bandwidth",
        as_transact().useNetSys(carol, 100).trace,
        Some(REFUSED),
    );
    did(
        "no fuel: CPU",
        as_transact().useCpuSys(carol, 1, 0).trace,
        Some(REFUSED),
    );
    // (Storage is charged at settlement from what the transaction really
    // stored, gofractally/psibase#2437: there is no notice of a write to
    // send by hand. `tests/storage.rs` has the refusal at settlement.)
    did(
        "no fuel: her own transaction",
        Wrapper::push_from(chain, carol).conf_buffer(None).trace,
        Some(REFUSED),
    );
    // ... and a little fuel, which the first charge leaves too little of
    did(
        "carol's fuel",
        buy_fuel(chain, token, PRODUCER_ACCOUNT, carol, 1).trace,
        None,
    );
    did(
        "too little fuel: CPU",
        as_transact().useCpuSys(carol, 1, 0).trace,
        None,
    );
    did(
        "too little fuel: CPU again",
        as_transact().useCpuSys(carol, 1, 0).trace,
        Some(REFUSED),
    );

    // The fees, paid out; and a last transfer after everything.
    did(
        "pay_fees",
        Wrapper::push_from(chain, bob).pay_fees().trace,
        None,
    );
    did(
        "pay_fees, nothing owed",
        Wrapper::push_from(chain, bob).pay_fees().trace,
        None,
    );
    did(
        "last transfer",
        send(chain, token, bob, alice, 1).trace,
        None,
    );
    chain.finish_block();
    traces
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_service_does_what_it_did_before_its_reads_were_removed(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let (old_service, mock_cpu_limit) = match fixtures() {
        Ok(found) => found,
        Err(why) => {
            println!("SKIPPED the_service_does_what_it_did_before_its_reads_were_removed: {why}");
            return Ok(());
        }
    };

    let token = initial_setup(&chain)?;
    // An account that will have no fuel (made now: with billing on, making
    // an account costs fuel)
    chain.new_account(account!("carol"))?;

    // Two copies of the chain as it is now. Both get the fixed clock; one
    // gets the old service.
    let mut new = chain.fork();
    let mut old = chain.fork();
    // (Native tables are written between blocks.)
    new.finish_block();
    old.finish_block();
    replace_code(&mut new, CPU_LIMIT, &mock_cpu_limit);
    replace_code(&mut old, CPU_LIMIT, &mock_cpu_limit);
    replace_code(&mut old, Wrapper::SERVICE, &old_service);
    keep_what_was_written(&new);
    keep_what_was_written(&old);
    let code_of_account = |chain: &Chain, account: AccountNumber| {
        let key = CodeRow {
            codeNum: account,
            flags: 0,
            codeHash: Default::default(),
            vmType: 0,
            vmVersion: 0,
        }
        .key();
        chain
            .kv_get::<CodeRow, _>(DbId::Native, &key)
            .unwrap()
            .unwrap()
            .codeHash
    };
    let code_of = |chain: &Chain| code_of_account(chain, Wrapper::SERVICE);
    assert_eq!(code_of(&old), psibase::sha256(&old_service));
    assert_ne!(
        code_of(&new),
        code_of(&old),
        "the pinned service is the service under test"
    );

    let new_traces = run(&new, token);
    let old_traces = run(&old, token);
    // Each copy ran the code it was given, to the end.
    assert_eq!(code_of(&old), psibase::sha256(&old_service));
    assert_ne!(code_of(&new), code_of(&old));
    assert_eq!(
        code_of_account(&new, CPU_LIMIT),
        psibase::sha256(&mock_cpu_limit)
    );
    assert_eq!(
        code_of_account(&old, CPU_LIMIT),
        psibase::sha256(&mock_cpu_limit)
    );

    // Every transaction: the same calls with the same arguments, the same
    // values returned, the same errors.
    assert_eq!(new_traces.len(), old_traces.len());
    for ((name, new_trace), (_, old_trace)) in new_traces.iter().zip(&old_traces) {
        let (now, before) = (told(new_trace), told(old_trace));
        for (line, (a, b)) in now.iter().zip(&before).enumerate() {
            assert_eq!(a, b, "{name}: the traces differ at line {line}");
        }
        assert_eq!(now.len(), before.len(), "{name}: one trace is longer");
    }
    // The refusals were where they were meant to be.
    let refused = |name: &str| {
        let trace = &new_traces.iter().find(|(n, _)| *n == name).unwrap().1;
        refused_in(trace).unwrap_or_default()
    };
    // (The charge for bandwidth is asked for where it is made; the one
    // for CPU when the transaction is settled, gofractally/psibase#2445.)
    assert_eq!(refused("no fuel: bandwidth"), "usenetsys");
    assert_eq!(refused("no fuel: CPU"), "finishtx");
    assert_eq!(refused("too little fuel: CPU again"), "finishtx");

    // Every event, block by block.
    let (new_events, old_events) = (new.take_events(), old.take_events());
    assert!(
        new_events.iter().any(|e| e.service == Wrapper::SERVICE),
        "the service emitted nothing"
    );
    assert_eq!(
        new_events.len(),
        old_events.len(),
        "a different number of events"
    );
    for (i, (a, b)) in new_events.iter().zip(&old_events).enumerate() {
        assert!(
            (a.blockNum, a.service, a.kind, &a.event) == (b.blockNum, b.service, b.kind, &b.event),
            "event {i} differs: block {} of {} against block {} of {}",
            a.blockNum,
            a.service,
            b.blockNum,
            b.service
        );
    }

    // Every row of the chain's state, of every service, and the blocks
    // themselves. Left out: the rows that say which code the service is.
    let code_row = psio::to_key(
        &CodeRow {
            codeNum: Wrapper::SERVICE,
            flags: 0,
            codeHash: Default::default(),
            vmType: 0,
            vmVersion: 0,
        }
        .key(),
    );
    let code_by_hash = psio::to_key(&(CODE_BY_HASH_TABLE, NATIVE_TABLE_PRIMARY_INDEX));
    for db in [DbId::Service, DbId::Native, DbId::WriteOnly, DbId::BlockLog] {
        let keep = |(key, _): &(Vec<u8>, Vec<u8>)| {
            !(matches!(db, DbId::Native) && (*key == code_row || key.starts_with(&code_by_hash)))
        };
        let now: Vec<_> = rows(&new, db).into_iter().filter(keep).collect();
        let before: Vec<_> = rows(&old, db).into_iter().filter(keep).collect();
        assert!(
            now.len() > 10 || matches!(db, DbId::WriteOnly),
            "{db:?} was not read"
        );
        for (a, b) in now.iter().zip(&before) {
            assert!(
                a == b,
                "{db:?}: the row at {} is {} now and was {} at {}",
                psio::to_hex(&a.0),
                psio::to_hex(&a.1),
                psio::to_hex(&b.1),
                psio::to_hex(&b.0),
            );
        }
        assert_eq!(
            now.len(),
            before.len(),
            "{db:?}: a different number of rows"
        );
    }
    Ok(())
}

// Settlement settles the resources `ResourceType::CAPACITY_LIMITED` lists,
// each by its key: every row the capacity pricing table holds must be one
// of them, or it would never be settled.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn every_capacity_priced_resource_is_settled(chain: Chain) -> Result<(), psibase::Error> {
    use crate::resource_type::ResourceType;
    use crate::tables::tables::CapacityPricingTable;
    let rows: Vec<_> = (&chain.open::<_, CapacityPricingTable>().get_index_pk())
        .into_iter()
        .collect();
    assert!(!rows.is_empty());
    for row in rows {
        assert!(
            ResourceType::CAPACITY_LIMITED.contains(&row.resource()),
            "capacity pricing row {} is not settled",
            row.resource_id
        );
    }
    Ok(())
}
