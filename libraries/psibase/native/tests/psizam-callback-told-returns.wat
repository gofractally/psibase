;; What a node runs in place of the chain's `cb`
;; (CallbackAbortMarksTests.cpp, gofractally/psibase#3326): code that calls
;; the chain's `aborts` (862568383818760192) as itself, is told of its abort,
;; and returns: it goes on.
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $service i64) (param i64 i32 i32)
    ;; (the bytes `call` was given are at address 64)
    (drop
      (call $call (local.get $service) (i64.const 862568383818760192) (i64.const 0)
        (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 64) (i32.const 16)))))
