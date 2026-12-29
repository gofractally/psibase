;; A service that does nothing when it is called. The same module as
;; IDLE_WAT of the Rust node's tests
;; (rust/node/psinode-native/tests/native_functions.rs).
(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))
