//! Test services for index threads, as WebAssembly text: shared by
//! `tests/index_threads.rs` and the tester's tests
//! (`psitest/tests/index.rs`).
#![allow(dead_code)]

use psibase::{AccountNumber, Action, DbId};

pub fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

pub const IMPORTS: &str = r#"
  (import "env" "getResult" (func $getResult (param i32 i32 i32) (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvOpenAt" (func $kvOpenAt (param i32 i32 i32 i32) (result i32)))
  (import "env" "importHandles" (func $importHandles (param i32 i32) (result i64)))
  (import "env" "exportHandles" (func $exportHandles (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "kvGet" (func $kvGet (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvScan" (func $kvScan (param i32 i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvPut" (func $kvPutFlags (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvRemove" (func $kvRemove (param i32 i32 i32)))
  (import "env" "kvRemoveRange" (func $kvRemoveRange (param i32 i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvClose" (func $kvClose (param i32)))
  (import "env" "indexEvent" (func $indexEvent (param i64 i32 i64 i32 i32 i32 i32 i32) (result i32)))
  (import "env" "indexSetRoot" (func $indexSetRoot (param i32 i32)))
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (import "env" "setMaxCpuTime" (func $setMaxCpuTime (param i64)))
  (import "env" "indexGasStated" (func $indexGasStated (result i64)))
  (import "env" "call" (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
"#;

/// Where a test service has the action it was called with, packed as an
/// `Action`: `called` is given the action's three numbers, and its data is
/// placed where `psibase_alloc` says, which is behind the packed action's
/// fixed part. [`entry`] writes both.
pub const ACTION_AT: usize = 1024;

/// A packed action without data, and where its sender, service and method
/// are in it.
fn packed_action() -> (Vec<u8>, [usize; 3]) {
    let marks = [
        0x0123_4567_89ab_cdefu64,
        0x1122_3344_5566_7788,
        0x99aa_bbcc_ddee_ff00,
    ];
    let action = |data: &[u8]| {
        psio::to_pssz(&Action {
            sender: AccountNumber::new(marks[0]),
            service: AccountNumber::new(marks[1]),
            method: psibase::MethodNumber::new(marks[2]),
            rawData: data.to_vec().into(),
        })
    };
    let empty = action(&[]);
    // (the data is the last thing of a packed action, and nothing before
    // it depends on its size)
    let with = action(b"the data");
    assert!(
        with.starts_with(&empty) && with.ends_with(b"the data") && with.len() == empty.len() + 8
    );
    let at = marks.map(|mark| {
        empty
            .windows(8)
            .position(|window| window == mark.to_le_bytes())
            .expect("in the packed action")
    });
    (empty, at)
}

/// Where the method is in the packed action at [`ACTION_AT`].
pub fn method_at() -> usize {
    ACTION_AT + packed_action().1[2]
}

/// The entry of a test service, for a module that defines
/// `$called (param $self i64) (param $sender i64) (param $size i32)`: the
/// service's own account, who called it, and the size of the packed
/// action at [`ACTION_AT`].
/// `kvPut` without flags is `$kvPut`.
pub fn entry() -> String {
    let (empty, [sender_at, service_at, method_at]) = packed_action();
    let (bytes, fixed) = escaped(&empty);
    format!(
        r#"
  (data (i32.const {ACTION_AT}) "{bytes}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const {data_at}))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (i64.store align=1 (i32.const {sender_at}) (local.get 0))
    (i64.store align=1 (i32.const {service_at}) (local.get 1))
    (i64.store align=1 (i32.const {method_at}) (local.get 2))
    (call $called (local.get 1) (local.get 0) (i32.add (i32.const {fixed}) (local.get 4))))
  (func $kvPut (param i32 i32 i32 i32 i32)
    (drop (call $kvPutFlags (local.get 0) (local.get 1) (local.get 2) (local.get 3) (local.get 4) (i32.const 0))))
"#,
        data_at = ACTION_AT + fixed,
        sender_at = ACTION_AT + sender_at,
        service_at = ACTION_AT + service_at,
        method_at = ACTION_AT + method_at,
    )
}

/// The standard database of the service, as an ordinary service's library
/// opens it: a call to `db::open(service, prefix, mode)` with the
/// service's own account as the prefix, then `importHandles`. `$own` is
/// given the service's account and returns the handle. No test index
/// service names a database: on an index thread the node gives the
/// thread's `events` database for it.
pub fn own() -> String {
    use psibase::ServiceWrapper;
    const AT: usize = 60000;
    let prefix = [0xa1u8, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8];
    let action = psibase::services::db::Wrapper::pack().open(DbId::Service, prefix.to_vec(), 3);
    let args: &[u8] = &action.rawData;
    let prefix_at = AT
        + args
            .windows(8)
            .position(|window| window == prefix)
            .expect("in the arguments");
    let (bytes, len) = escaped(args);
    let key: String = (0..8)
        .map(|i| {
            format!(
                "(i64.store8 (i32.const {}) (i64.shr_u (local.get $self) (i64.const {})))\n",
                prefix_at + i,
                56 - 8 * i
            )
        })
        .collect();
    format!(
        r#"
  (data (i32.const {AT}) "{bytes}")
  (func $own (param $self i64) (result i32)
    (local $size i32)
    {key}
    (if (i64.lt_s
          (call $call (local.get $self) (i64.const {service}) (i64.const {method})
                      (i32.const {AT}) (i32.const {len}) (i64.const 0) (i32.const 61000) (i32.const 64))
          (i64.const 0))
      (then unreachable))
    (local.set $size (i32.wrap_i64 (call $importHandles (i32.const 61000) (i32.const 256))))
    ;; (one handle was given: the last of the list)
    (i32.load (i32.add (i32.const 60996) (local.get $size))))
"#,
        service = action.service.value as i64,
        method = action.method.value as i64,
    )
}

/// A module from its text. `$own` is put before its memory, and
/// [`entry`] with it if the module defines `$called`.
pub fn assemble(text: String) -> Vec<u8> {
    let at = text.find("(memory (export \"memory\")").expect("a memory");
    let entry = if text.contains("(func $called ") {
        entry()
    } else {
        String::new()
    };
    wat::parse_str(format!("{}{}{}{}", &text[..at], own(), entry, &text[at..]))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// Bytes as the text of a data segment, and how many.
pub fn escaped(bytes: &[u8]) -> (String, usize) {
    (
        bytes.iter().map(|byte| format!("\\{byte:02x}")).collect(),
        bytes.len(),
    )
}

/// The key of a service's row in an `events` database: the service's
/// account and then the key the service gave.
pub fn key_of(service: &str, key: &[u8]) -> Vec<u8> {
    let mut full = psio::to_key(&account(service));
    full.extend_from_slice(key);
    full
}

/// An index service that stores every action it is given, under `e` and
/// the count of the actions before it, and keeps that count in row `n`:
/// what it holds depends on the order it was called in. `root`: it also
/// reports the count as its thread's root.
pub fn store(_db: DbId, root: bool) -> Vec<u8> {
    let report = if root {
        "(i32.store (i32.const 64) (i32.load (i32.const 24))) (call $indexSetRoot (i32.const 64) (i32.const 32))"
    } else {
        ""
    };
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 2)
  (global $opened (mut i32) (i32.const -1))
  (data (i32.const 16) "n")
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    (local $h i32)
    ;; (opened once: the instance, and the handle with it, is kept for
    ;; the block)
    (if (i32.eq (global.get $opened) (i32.const -1))
      (then (global.set $opened (call $own (local.get $self)))))
    (local.set $h (global.get $opened))
    (i32.store (i32.const 24) (i32.const 0))
    (drop (call $kvGet (local.get $h) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4) (i32.const 0)))
    (i32.store8 (i32.const 23) (i32.const 101))
    (call $kvPut (local.get $h) (i32.const 23) (i32.const 5) (i32.const 1024) (local.get $size))
    (i32.store (i32.const 24) (i32.add (i32.load (i32.const 24)) (i32.const 1)))
    (call $kvPut (local.get $h) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4))
    {report}))
"#,
    ))
}

/// A root service: it counts its events in row `n` and the blocks it
/// ended in row `b`, and reports both as its root (the count in the first
/// four bytes, the blocks in the next four) at every event and at every
/// end of a block. `trap_at`: its `endBlock` fails, after it has written
/// and reported, when the count of events is that (0: never). `turns`:
/// its `endBlock` first makes that many turns of a loop of integer work.
pub fn tree(trap_at: u32, turns: u32) -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 2)
  (global $opened (mut i32) (i32.const -1))
  (data (i32.const 16) "nb")
  (func $load (param $key i32) (param $to i32)
    (i32.store (local.get $to) (i32.const 0))
    (drop (call $kvGet (global.get $opened) (local.get $key) (i32.const 1) (local.get $to) (i32.const 4) (i32.const 0))))
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    (local $i i32) (local $x i32)
    (if (i32.eq (global.get $opened) (i32.const -1))
      (then (global.set $opened (call $own (local.get $self)))))
    (call $load (i32.const 16) (i32.const 64))
    (call $load (i32.const 17) (i32.const 68))
    (if (i64.eq (i64.load (i32.const {method_at})) (i64.const {end_block}))
      (then
        (i32.store (i32.const 68) (i32.add (i32.load (i32.const 68)) (i32.const 1)))
        (call $kvPut (global.get $opened) (i32.const 17) (i32.const 1) (i32.const 68) (i32.const 4))
        (block $done
          (loop $turn
            (br_if $done (i32.ge_u (local.get $i) (i32.const {turns})))
            (local.set $x (i32.add (i32.rotl (i32.xor (local.get $x) (local.get $i)) (i32.const 7)) (i32.const 40503)))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br $turn)))
        (call $indexSetRoot (i32.const 64) (i32.const 32))
        (if (i32.and (i32.ne (i32.const {trap_at}) (i32.const 0)) (i32.eq (i32.load (i32.const 64)) (i32.const {trap_at})))
          (then unreachable)))
      (else
        (i32.store (i32.const 64) (i32.add (i32.load (i32.const 64)) (i32.const 1)))
        (call $kvPut (global.get $opened) (i32.const 16) (i32.const 1) (i32.const 64) (i32.const 4))
        (call $indexSetRoot (i32.const 64) (i32.const 32))))))
"#,
        end_block = psibase::MethodNumber::from("endBlock").value as i64,
        method_at = method_at(),
    ))
}

/// An index service that stores a row and then fails by a trap
/// (`unreachable`), fails by `abortMessage`, or returns.
pub fn failing(_db: DbId, how: &str) -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 16) "x")
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    (call $kvPut (call $own (local.get $self))
      (i32.const 16) (i32.const 1) (i32.const 16) (i32.const 1))
    {how}))
"#,
    ))
}

/// For a live node: a service any account calls, whose every action makes
/// these index requests (gas, thread, service).
pub fn emitting(requests: &[(u64, u32, &str)]) -> Vec<u8> {
    let calls: String = requests
        .iter()
        .map(|(gas, thread, service)| {
            format!(
                "(drop (call $indexEvent (i64.const {gas}) (i32.const {thread}) (i64.const {}) (i32.const 32) (i32.const 2) (i32.const 40) (i32.const 5) (i32.const 0)))\n",
                account(service).value as i64
            )
        })
        .collect();
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 32) "k1")
  (data (i32.const 40) "hello")
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    {calls}))
"#
    ))
}

/// A `transact` whose every transaction makes these index requests (gas,
/// thread, service), each with the key `k1`. The value of a request is
/// what the transaction read under `peek` in the `events` database of
/// thread 3, opened by its number from outside the index thread (4 bytes;
/// `ff ff ff ff` when there is no such row), or `hello` without `peek`.
pub fn requesting(requests: &[(u64, u32, &str)], peek: Option<&[u8]>) -> Vec<u8> {
    let (value, value_len) = if peek.is_some() { (200, 4) } else { (40, 5) };
    let calls: String = requests
        .iter()
        .map(|(gas, thread, service)| {
            format!(
                "(drop (call $indexEvent (i64.const {gas}) (i32.const {thread}) (i64.const {}) (i32.const 32) (i32.const 2) (i32.const {value}) (i32.const {value_len}) (i32.const 0)))\n",
                account(service).value as i64
            )
        })
        .collect();
    let (key, key_len) = escaped(peek.unwrap_or(&[]));
    let read = if peek.is_some() {
        format!(
            r#"(i32.store (i32.const 200) (i32.const -1))
    (drop (call $kvGet (call $kvOpen (i32.const {db}) (i32.const 0) (i32.const 0) (i32.const 1))
            (i32.const 224) (i32.const {key_len}) (i32.const 200) (i32.const 4) (i32.const 0)))"#,
            db = DbId::Events3 as u32
        )
    } else {
        String::new()
    };
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 32) "k1")
  (data (i32.const 40) "hello")
  (data (i32.const 224) "{key}")
  (func $called (param $self i64) (param $sender i64) (param $size i32))
  (func (export "processTransaction") (param i32 i32)
    {read}
    {calls}))
"#
    ))
}

/// The import of the host function `sha256`. Not in [`IMPORTS`]: a module
/// that imports it is admitted only by a node that has it, and the other
/// test services must stay what they were.
pub const SHA256_IMPORT: &str = r#"(import "env" "sha256" (func $sha256 (param i32 i32 i32)))"#;

/// Text that hashes the `len` bytes at `ptr` with the host function, has
/// the digest written at `out`, and fails by a trap if it is not
/// `expected`.
pub fn sha256_check(ptr: u32, len: u32, out: u32, expected: &[u8; 32]) -> String {
    let mut text =
        format!("(call $sha256 (i32.const {ptr}) (i32.const {len}) (i32.const {out}))\n");
    for i in 0..4u32 {
        let word = i64::from_le_bytes(
            expected[8 * i as usize..8 * i as usize + 8]
                .try_into()
                .unwrap(),
        );
        text += &format!(
            "(if (i64.ne (i64.load align=1 (i32.const {})) (i64.const {word})) (then unreachable))\n",
            out + 8 * i
        );
    }
    text
}

/// The 1,100 bytes the test services hash: byte `i` is `7 * i + 1`.
pub fn sha256_pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (7 * i + 1) as u8).collect()
}

/// A module that hashes, wherever it is run, `abc`, no bytes and 1,100
/// bytes with the host function `sha256`, and fails by a trap if a digest
/// is not SHA-256's. It does so when it is called (`called`: as a service
/// in a transaction, a query, a callback or proof verification, and as an
/// index service) and in `processTransaction` (as a chain's `transact`),
/// where it then makes these index requests (gas, thread, service).
/// `wrong`: it expects a digest that is not the hash, so it always fails.
pub fn hashing(wrong: bool, requests: &[(u64, u32, &str)]) -> Vec<u8> {
    hashing_module(wrong, requests, false)
}

/// [`hashing`] as the code a claim names: a transaction's
/// (doc/consensus/claims-build.md, 3.2), or a producer's, which is a
/// listed verify service (5.3). `called` makes the same checks and then
/// accepts, by returning the one byte 01.
pub fn hashing_checker(wrong: bool) -> Vec<u8> {
    hashing_module(wrong, &[], true)
}

fn hashing_module(wrong: bool, requests: &[(u64, u32, &str)], accepts: bool) -> Vec<u8> {
    let (accept_data, accept) = match accepts {
        true => (
            "\n  (data (i32.const 48) \"\\01\")",
            " (call $setRetval (i32.const 48) (i32.const 1))",
        ),
        false => ("", ""),
    };
    let pattern = sha256_pattern(1100);
    let mut abc: [u8; 32] = psibase::sha256(b"abc").into();
    if wrong {
        abc[31] ^= 1;
    }
    let checks = sha256_check(32, 3, 400, &abc)
        + &sha256_check(0, 0, 400, &psibase::sha256(b"").into())
        + &sha256_check(2000, 1100, 400, &psibase::sha256(&pattern).into());
    let calls: String = requests
        .iter()
        .map(|(gas, thread, service)| {
            format!(
                "(drop (call $indexEvent (i64.const {gas}) (i32.const {thread}) (i64.const {}) (i32.const 36) (i32.const 2) (i32.const 40) (i32.const 5) (i32.const 0)))\n",
                account(service).value as i64
            )
        })
        .collect();
    wat::parse_str(format!(
        r#"
(module
  {IMPORTS}
  {SHA256_IMPORT}
  (memory (export "memory") 1)
  (data (i32.const 32) "abc")
  (data (i32.const 36) "k1")
  (data (i32.const 40) "hello"){accept_data}
  (data (i32.const 2000) "{pattern}")
  (func $check
    {checks})
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 4096))
  (func (export "called") (param i64 i64 i64 i32 i32) (call $check){accept})
  (func (export "processTransaction") (param i32 i32)
    (call $check)
    {calls}))
"#,
        pattern = escaped(&pattern).0,
    ))
    .unwrap()
}
