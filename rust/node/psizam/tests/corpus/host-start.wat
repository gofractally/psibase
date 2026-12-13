;; A service whose start function calls the host: the first host call happens
;; before the store has looked the instance's memory up, and the memory is
;; not exported.
(module
  (import "env" "writeConsole" (func $console (param i32 i32)))
  (memory 1)
  (data (i32.const 8) "from start;")
  (data (i32.const 32) "from the start export;")
  (func $s (call $console (i32.const 8) (i32.const 11)))
  (start $s)
  (func (export "start") (param i64) (call $console (i32.const 32) (i32.const 22)))
  (func (export "called") (param i64 i64 i64 i32 i32) (call $console (i32.const 8) (i32.const 4)))
)
