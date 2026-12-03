;; A test module that calls abortMessage: the tester prints where the module
;; was and the message, and fails.
(module
  (import "psibase" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "the test said no")
  (func $inner (call $abort (i32.const 16) (i32.const 16)))
  (func (export "_start") call $inner))
