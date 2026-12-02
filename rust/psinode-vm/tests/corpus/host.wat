;; A service: it imports host functions with their real signatures and
;; exports the entry points, so it passes the chain's admission rule. The
;; node calls `called(receiver, sender)`; here the two arguments are an
;; operation and its operand, so that one module exercises the whole
;; boundary against the test double (src/testing.rs).
(module
  (import "env" "writeConsole" (func $console (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "setRetval" (func $retval (param i32 i32)))
  (import "env" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "env" "getKey" (func $key (param i32 i32) (result i32)))
  (import "env" "getCurrentAction" (func $action (result i32)))
  (import "env" "clockTimeGet" (func $clock (param i32 i32) (result i32)))
  (import "env" "getRandom" (func $random (param i32 i32)))
  (import "env" "setMaxCpuTime" (func $cpu (param i64)))
  (import "env" "call" (func $call (param i32 i32 i64) (result i32)))
  (import "env" "kvPut" (func $put (param i32 i32 i32 i32 i32)))
  (import "env" "kvGet" (func $get (param i32 i32 i32) (result i32)))
  (import "env" "kvRemove" (func $remove (param i32 i32 i32)))
  (import "env" "kvOpen" (func $open (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0x100) "hello")
  (data (i32.const 0x110) "abort!")
  (data (i32.const 0x120) "key1")
  (data (i32.const 0x130) "value-one")
  (data (i32.const 0x140) "serve")
  (data (i32.const 0x150) "ptx")
  (data (i32.const 0x160) "cb")
  (global $depth (mut i32) (i32.const 0))
  (global $service (mut i64) (i64.const 0))

  (func (export "start") (param i64) (global.set $service (local.get 0)))
  (func (export "serve") (call $console (i32.const 0x140) (i32.const 5)))
  (func (export "processTransaction") (call $console (i32.const 0x150) (i32.const 3)))
  (func (export "callback") (call $console (i32.const 0x160) (i32.const 2)))
  (func (export "notvoid") (param i32))

  ;; The action of a nested call, at 0x200: whom, and called's two arguments.
  (func $act (param $target i32) (param $a i64) (param $b i64)
    (i64.store (i32.const 0x200) (i64.extend_i32_u (local.get $target)))
    (i64.store (i32.const 0x208) (local.get $a))
    (i64.store (i32.const 0x210) (local.get $b)))
  (func $ret64 (param i64)
    (i64.store (i32.const 0x300) (local.get 0))
    (call $retval (i32.const 0x300) (i32.const 8)))
  (func $deep (param i32)
    (if (local.get 0)
      (then (call $deep (i32.sub (local.get 0) (i32.const 1))))
      (else
        (call $act (i32.const 0) (i64.const 2) (i64.const 7))
        (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))))))

  (func (export "called") (param $a i64) (param $b i64) (local $n i32)
    (if (i64.eq (local.get $a) (i64.const 1)) (then
      (call $console (i32.const 0x100) (i32.const 5)) (return)))
    (if (i64.eq (local.get $a) (i64.const 2)) (then
      (call $ret64 (local.get $b)) (return)))
    (if (i64.eq (local.get $a) (i64.const 3)) (then
      (local.set $n (call $action))
      (drop (call $result (i32.const 0x400) (local.get $n) (i32.const 0)))
      (call $console (i32.const 0x400) (local.get $n)) (return)))
    (if (i64.eq (local.get $a) (i64.const 4)) (then
      (call $abort (i32.const 0x110) (i32.const 6)) (return)))
    (if (i64.eq (local.get $a) (i64.const 5)) (then
      (call $console (i32.wrap_i64 (local.get $b)) (i32.const 16)) (return)))
    (if (i64.eq (local.get $a) (i64.const 6)) (then
      (call $console (i32.wrap_i64 (local.get $b)) (i32.const 0)) (return)))
    (if (i64.eq (local.get $a) (i64.const 7)) (then
      (drop (call $clock (i32.const 3) (i32.wrap_i64 (local.get $b))))
      (call $retval (i32.wrap_i64 (local.get $b)) (i32.const 8)) (return)))
    (if (i64.eq (local.get $a) (i64.const 8)) (then
      (call $put (i32.const 0) (i32.const 0x120) (i32.const 4) (i32.const 0x130) (i32.const 9))
      (local.set $n (call $get (i32.const 0) (i32.const 0x120) (i32.const 4)))
      (drop (call $result (i32.const 0x400) (local.get $n) (i32.const 0)))
      (call $console (i32.const 0x400) (local.get $n))
      (call $remove (i32.const 0) (i32.const 0x120) (i32.const 4))
      (call $ret64 (i64.extend_i32_s (call $get (i32.const 0) (i32.const 0x120) (i32.const 4))))
      (return)))
    (if (i64.eq (local.get $a) (i64.const 9)) (then
      (global.set $depth (i32.add (global.get $depth) (i32.const 1)))
      (if (i64.eqz (local.get $b))
        (then (call $ret64 (i64.extend_i32_u (global.get $depth))))
        (else
          (call $act (i32.const 0) (i64.const 9) (i64.sub (local.get $b) (i64.const 1)))
          (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0)))
          (i32.store8 (i32.const 0) (i32.add (i32.const 48) (i32.wrap_i64 (i64.and (local.get $b) (i64.const 7)))))
          (call $console (i32.const 0) (i32.const 1))))
      (return)))
    (if (i64.eq (local.get $a) (i64.const 10)) (then
      (call $act (i32.const 1) (i64.const 9) (local.get $b))
      (local.set $n (call $call (i32.const 0x200) (i32.const 24) (i64.const 0)))
      (drop (call $result (i32.const 0x400) (local.get $n) (i32.const 0)))
      (call $console (i32.const 0x400) (local.get $n)) (return)))
    (if (i64.eq (local.get $a) (i64.const 11)) (then
      (global.set $depth (i32.add (global.get $depth) (i32.const 1)))
      (call $act (i32.const 0) (i64.const 11) (i64.const 0))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 12)) (then
      (call $ret64 (i64.extend_i32_u (global.get $depth))) (return)))
    (if (i64.eq (local.get $a) (i64.const 13)) (then
      (call $ret64 (global.get $service)) (return)))
    (if (i64.eq (local.get $a) (i64.const 14)) (then
      (drop (call $open (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 15)) (then
      (call $act (i32.const 0) (i64.const 2) (i64.const 5))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 1))) (return)))
    (if (i64.eq (local.get $a) (i64.const 16)) (then
      (drop (call $action))
      (call $ret64 (i64.extend_i32_u
        (call $result (i32.const 0x400) (i32.const 4) (i32.wrap_i64 (local.get $b)))))
      (call $console (i32.const 0x400) (i32.const 4)) (return)))
    (if (i64.eq (local.get $a) (i64.const 17)) (then
      (call $act (i32.const 1) (i64.const 4) (i64.const 0))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 18)) (then
      (call $act (i32.const 1) (i64.const 19) (i64.const 0))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 19)) (then (unreachable)))
    (if (i64.eq (local.get $a) (i64.const 20)) (then
      (drop (memory.grow (i32.const 1)))
      (i32.store (i32.const 65536) (i32.const 0x21216968))
      (call $console (i32.const 65536) (i32.const 4)) (return)))
    (if (i64.eq (local.get $a) (i64.const 21)) (then
      (call $random (i32.const 0x500) (i32.const 8))
      (call $console (i32.const 0x500) (i32.const 8)) (return)))
    (if (i64.eq (local.get $a) (i64.const 22)) (then
      (call $deep (i32.wrap_i64 (local.get $b))) (return)))
    (if (i64.eq (local.get $a) (i64.const 23)) (then
      (drop (call $call (i32.const 0x200) (i32.const 8) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 24)) (then
      (drop (call $call (i32.const 65530) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 25)) (then
      (call $act (i32.const 2) (i64.const 0) (i64.const 0))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 26)) (then
      (call $act (i32.const 1) (i64.const 26) (i64.const 0))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 27)) (then
      (loop $forever (call $cpu (i64.const 1)) (br $forever))))
    (if (i64.eq (local.get $a) (i64.const 28)) (then
      (call $act (i32.const 1) (i64.const 11) (i64.const 0))
      (drop (call $call (i32.const 0x200) (i32.const 24) (i64.const 0))) (return)))
    (if (i64.eq (local.get $a) (i64.const 29)) (then
      (call $ret64 (i64.extend_i32_u (call $key (i32.const 0x400) (i32.const 8)))) (return)))
    (if (i64.eq (local.get $a) (i64.const 30)) (then
      (call $act (i32.const 1) (i64.const 12) (i64.const 0))
      (local.set $n (call $call (i32.const 0x200) (i32.const 24) (i64.const 0)))
      (drop (call $result (i32.const 0x300) (local.get $n) (i32.const 0)))
      (call $retval (i32.const 0x300) (local.get $n)) (return)))
    (unreachable))
)
