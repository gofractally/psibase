;; A host function that hands its answer over through `psibase_alloc`,
;; reached by a call and by a tail call. `kvGet` with no destination runs the
;; instance's `psibase_alloc`: that takes 4,096 bytes of the budget that
;; remains, and `psibase_alloc` (60) runs in what is left after them. It
;; returns (size << 32) | address: (5 << 32) | 1024.
;; Reached by a tail call from a function of its own type (`get_of_its_type`)
;; the host function sees the whole budget of the function that made it; by
;; a call, that budget less the function's cost, and so by the tail call of
;; `get_by_tail_call`, which takes nothing where `kvGet` takes six
;; parameters: a call followed by a return.
;; Costs: called 48, psibase_alloc 60 (16 + 4 + 32 of locals + 8), allocs 20,
;; put 40 (16 + six i32), get_by_tail_call and get_by_call 104 (16 + 64 of
;; locals + 24 of arguments), get_of_its_type 64 (16 + 24 of parameters + 24
;; of arguments).
(module
  (import "env" "kvPut"
    (func $put (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvGet"
    (func $get (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 16) "k")
  (data (i32.const 32) "value")
  (global $allocs (mut i32) (i32.const 0))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "psibase_alloc") (param i32) (result i32)
    (local i64 i64 i64 i64)
    global.get $allocs
    i32.const 1
    i32.add
    global.set $allocs
    i32.const 1024)
  (func (export "allocs") (result i32)
    global.get $allocs)
  (func (export "put") (result i64)
    i32.const 0
    i32.const 16
    i32.const 1
    i32.const 32
    i32.const 5
    i32.const 0
    call $put)
  (func (export "get_by_tail_call") (result i64)
    (local i64 i64 i64 i64 i64 i64 i64 i64)
    i32.const 0
    i32.const 16
    i32.const 1
    i32.const 0
    i32.const 0
    i32.const 0
    return_call $get)
  (func (export "get_by_call") (result i64)
    (local i64 i64 i64 i64 i64 i64 i64 i64)
    i32.const 0
    i32.const 16
    i32.const 1
    i32.const 0
    i32.const 0
    i32.const 0
    call $get)
  (func (export "get_of_its_type")
      (param i32 i32 i32 i32 i32 i32) (result i64)
    local.get 0
    local.get 1
    local.get 2
    local.get 3
    local.get 4
    local.get 5
    return_call $get))
