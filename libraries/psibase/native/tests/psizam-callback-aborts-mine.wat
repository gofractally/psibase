;; What a node runs in place of the chain's `cb`: it aborts with "mine"
;; (CallbackAbortMarksTests.cpp, gofractally/psibase#3326): code that says
;; "mine" and nothing else, with abortMessage.
(module
  (import "env" "abortMessage" (func $say (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "mine")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $say (i32.const 0) (i32.const 4))))
