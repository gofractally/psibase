;; A host function reached by a call and by a tail call. `call` is the call
;; into another service: it needs 4,096 bytes of the budget that remains and
;; gives the service it enters what is left after them. Here it enters this
;; instance's own `called` (the test double's target 0), which counts.
;; `by_tail_call` takes nothing and `call` takes eight parameters: a tail call
;; to a function of another type, which is a call followed by a return, so
;; the host function sees what `by_call` shows it. `of_its_type` has the
;; parameters and the result of `call`: its tail call takes its place, and
;; the host function sees the whole budget `of_its_type` was entered with.
;; Costs: called 56 (16 + 32 + 8), entered 20, by_call 128 and by_tail_call
;; 128 (16 + 64 of locals + 48 of arguments), of_its_type 112 (16 + 48 of
;; parameters + 48 of arguments).
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (global $entered (mut i32) (i32.const 0))
  (func (export "called") (param i64 i64 i64 i32 i32)
    global.get $entered
    i32.const 1
    i32.add
    global.set $entered)
  (func (export "entered") (result i32)
    global.get $entered)
  (func (export "by_call") (result i64)
    (local i64 i64 i64 i64 i64 i64 i64 i64)
    i64.const 0
    i64.const 0
    i64.const 0
    i32.const 0
    i32.const 0
    i64.const 0
    i32.const 256
    i32.const 8
    call $call)
  (func (export "by_tail_call") (result i64)
    (local i64 i64 i64 i64 i64 i64 i64 i64)
    i64.const 0
    i64.const 0
    i64.const 0
    i32.const 0
    i32.const 0
    i64.const 0
    i32.const 256
    i32.const 8
    return_call $call)
  (func (export "of_its_type")
      (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)
    local.get 0
    local.get 1
    local.get 2
    local.get 3
    local.get 4
    local.get 5
    local.get 6
    local.get 7
    return_call $call))
