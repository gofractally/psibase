;; A host function reached through a table by a tail call (of another type
;; than `by_table`'s: a call followed by a return). `clockTimeGet` of the
;; test double writes 0x0123456789abcdef + id where it is told and returns 0.
;; Costs: called 48 (16 + 32), by_table 28 (16 + three i32, 12), time 24.
(module
  (import "env" "clockTimeGet" (func $clock (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (table 1 funcref)
  (elem (i32.const 0) $clock)
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "by_table") (result i32)
    i32.const 2
    i32.const 64
    i32.const 0
    return_call_indirect (param i32 i32) (result i32))
  (func (export "time") (result i64)
    i32.const 64
    i64.load))
