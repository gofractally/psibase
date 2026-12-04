;; A test module that hands a host function a span outside its memory.
(module
  (import "psibase" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "_start") (call $abort (i32.const 65530) (i32.const 100))))
