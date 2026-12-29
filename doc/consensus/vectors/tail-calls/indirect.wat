;; return_call_indirect: to a small function, to one with a larger frame, to
;; one of another type, to an empty slot and past the end of the table.
;; `via` has two parameters and names a type of one, so its tail call is a
;; call followed by a return: the function in the slot is entered with what
;; `via` was entered with less the cost of `via`, as by `via_call`.
;; Costs: $inc 28, $big 280, $add 32, via 32, via_call 32.
(module
  (type $unary (func (param i32) (result i32)))
  (type $binary (func (param i32 i32) (result i32)))
  (table 4 funcref)
  (elem (i32.const 0) $inc $big $add)
  (func $inc (type $unary)
    local.get 0
    i32.const 1
    i32.add)
  (func $big (type $unary)
    (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64
           i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
    local.get 0)
  (func $add (type $binary)
    local.get 0
    local.get 1
    i32.add)
  (func (export "via") (param $slot i32) (param $x i32) (result i32)
    local.get $x
    local.get $slot
    return_call_indirect (type $unary))
  (func (export "via_call") (param $slot i32) (param $x i32) (result i32)
    local.get $x
    local.get $slot
    call_indirect (type $unary)))
