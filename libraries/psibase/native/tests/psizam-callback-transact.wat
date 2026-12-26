;; The chain's `transact` of CallbackAbortMarksTests.cpp
;; (gofractally/psibase#3326), as the Rust node's tests have it
;; (rust/node/psinode-native/tests/native_functions.rs, mod callback_mode).
;;
;; It reads the transaction it is handed. For one that holds the marker
;; "CALL" it calls `cb` in the callback mode (the value 2 of `call`'s
;; flags) and keeps what it was answered: two host calls after the call.
;; For one that holds "GOTO" and the 8 bytes of an account it calls that
;; account with no flag, and where it is told of an abort there it aborts
;; in its turn with the bytes it was given.
;;
;; Accounts by number: transact 2293161197941293056, cb 5694238778856570880
;; (the test holds both to AccountNumber).
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "answer")
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  ;; Where these four bytes are in the transaction, or 0
  (func $find (param $p i32) (param $end i32) (param $marker i32) (result i32)
    (loop $scan
      (if (i32.gt_u (i32.add (local.get $p) (i32.const 4)) (local.get $end))
        (then (return (i32.const 0))))
      (if (i32.eq (i32.load align=1 (local.get $p)) (local.get $marker))
        (then (return (local.get $p))))
      (local.set $p (i32.add (local.get $p) (i32.const 1)))
      (br $scan))
    (unreachable))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $end i32) (local $p i32) (local $told i64)
    (local.set $end (i32.add (local.get $at) (local.get $size)))
    ;; CALL: `call`'s result (8 bytes) and the first 8 bytes of its
    ;; destination go under the key `answer` of the `service` database
    (if (call $find (local.get $at) (local.get $end) (i32.const 0x4c4c4143))
      (then
        (i64.store (i32.const 512)
          (call $call (i64.const 2293161197941293056) (i64.const 5694238778856570880)
            (i64.const 0) (i32.const 0) (i32.const 0) (i64.const 2)
            (i32.const 520) (i32.const 8)))
        (drop (call $kvPut
          (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3))
          (i32.const 16) (i32.const 6) (i32.const 512) (i32.const 16) (i32.const 0)))
        (return)))
    ;; GOTO, then the 8 bytes of an account
    (local.set $p (call $find (local.get $at) (local.get $end) (i32.const 0x4f544f47)))
    (if (i32.eqz (local.get $p)) (then (return)))
    (local.set $told
      (call $call (i64.const 2293161197941293056)
        (i64.load align=1 (i32.add (local.get $p) (i32.const 4)))
        (i64.const 0) (i32.const 0) (i32.const 0) (i64.const 0)
        (i32.const 2048) (i32.const 64)))
    ;; -size - 1: the bytes of the abort are at the destination
    (if (i64.lt_s (local.get $told) (i64.const 0))
      (then (call $abort (i32.const 2048)
        (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $told))))))))
