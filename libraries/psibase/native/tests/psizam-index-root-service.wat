;; An index service that reports a root (IndexEventVectorsTests.cpp). It
;; counts the calls its instance has had. From the second on it reports 32
;; bytes of the count as the root. The third fails, after it has reported.
(module
  (import "env" "indexSetRoot" (func $indexSetRoot (param i32 i32)))
  (memory (export "memory") 1)
  (global $count (mut i32) (i32.const 0))
  (func (export "start") (param i64))
  ;; What the node places for an entry (it is not read)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 4096))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (global.set $count (i32.add (global.get $count) (i32.const 1)))
    (if (i32.ge_u (global.get $count) (i32.const 2))
      (then
        (memory.fill (i32.const 64) (global.get $count) (i32.const 32))
        (call $indexSetRoot (i32.const 64) (i32.const 32))))
    (if (i32.eq (global.get $count) (i32.const 3))
      (then unreachable))))
