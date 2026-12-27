;; The chain's `cb`: it returns "ok"
;; (CallbackAbortMarksTests.cpp, gofractally/psibase#3326): code that says
;; "ok" and nothing else, with setRetval.
(module
  (import "env" "setRetval" (func $say (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "ok")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $say (i32.const 0) (i32.const 2))))
