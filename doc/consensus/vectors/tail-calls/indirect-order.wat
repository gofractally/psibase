;; The traps of return_call_indirect come before the budget of the function
;; in the slot is asked. Slot 0 holds a function of another type that costs
;; 284 (16 + 8 + 256 of locals + 4); `via` costs 32. With a budget of 32 the
;; call through slot 0 is a type mismatch, not a stack overflow.
(module
  (type $unary (func (param i32) (result i32)))
  (type $binary (func (param i32 i32) (result i32)))
  (table 2 funcref)
  (elem (i32.const 0) $wide)
  (func $wide (type $binary)
    (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64
           i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
    local.get 0)
  (func (export "via") (param $slot i32) (param $x i32) (result i32)
    local.get $x
    local.get $slot
    return_call_indirect (type $unary)))
