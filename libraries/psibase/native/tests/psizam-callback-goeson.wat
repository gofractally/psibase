;; The chain's `goeson` (CallbackAbortMarksTests.cpp,
;; gofractally/psibase#3326): it calls `cb` (5694238778856570880) in the
;; callback mode itself (the value 2 of `call`'s flags), then calls `denies`
;; (3791964159634046976), is told of its abort, and goes on.
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $service i64) (param i64 i32 i32)
    ;; (the bytes each `call` was given are at address 64)
    (drop
      (call $call (local.get $service) (i64.const 5694238778856570880) (i64.const 0)
        (i32.const 0) (i32.const 0) (i64.const 2) (i32.const 64) (i32.const 16)))
    (drop
      (call $call (local.get $service) (i64.const 3791964159634046976) (i64.const 0)
        (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 64) (i32.const 16)))
    (call $setRetval (i32.const 0) (i32.const 1))))
