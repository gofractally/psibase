;; A service that declares psizam's memory16 profile (one fixed page, the
;; `psizam.execution` custom section). Admission lets it through; the engine
;; runs it with its own address lowering; and the host checks an empty span's
;; start, which it does not for an ordinary memory.
(module
  (import "env" "writeConsole" (func $console (param i32 i32)))
  (import "env" "setRetval" (func $retval (param i32 i32)))
  (memory 1 1)
  (data (i32.const 0x100) "sixteen")
  (func (export "start") (param i64))
  (func (export "called") (param $a i64) (param $b i64) (param i64 i32 i32)
    (if (i64.eq (local.get $a) (i64.const 1)) (then
      (call $console (i32.const 0x100) (i32.const 7)) (return)))
    (if (i64.eq (local.get $a) (i64.const 5)) (then
      (call $console (i32.wrap_i64 (local.get $b)) (i32.const 16)) (return)))
    (if (i64.eq (local.get $a) (i64.const 6)) (then
      (call $console (i32.wrap_i64 (local.get $b)) (i32.const 0)) (return)))
    (if (i64.eq (local.get $a) (i64.const 7)) (then
      (i64.store (i32.const 0x300) (i64.load (i32.wrap_i64 (local.get $b))))
      (call $retval (i32.const 0x300) (i32.const 8)) (return)))
    (if (i64.eq (local.get $a) (i64.const 8)) (then
      (i64.store (i32.wrap_i64 (local.get $b)) (i64.const -1)) (return)))
    (if (i64.eq (local.get $a) (i64.const 9)) (then
      (i64.store (i32.const 0x300) (i64.extend_i32_s (memory.grow (i32.const 1))))
      (call $retval (i32.const 0x300) (i32.const 8)) (return)))
    (unreachable))
  (@custom "psizam.execution" "\01\10\20\00")
)
