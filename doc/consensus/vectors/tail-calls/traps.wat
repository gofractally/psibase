;; A trap and an endless loop inside code reached by a tail call.
;; Costs: $boom 24, $div 32, tail_unreachable 28, tail_div 32, spin 40,
;; seven 20.
(module
  (func $boom (param i32) (result i32)
    unreachable)
  (func $div (param $a i32) (param $b i32) (result i32)
    local.get $a
    local.get $b
    i32.div_s)
  (func (export "tail_unreachable") (param i32) (result i32)
    local.get 0
    return_call $boom)
  (func (export "tail_div") (param i32 i32) (result i32)
    local.get 0
    local.get 1
    return_call $div)
  (func $spin (export "spin") (param $n i64) (result i64)
    local.get $n
    i64.const 1
    i64.add
    return_call $spin)
  (func (export "seven") (result i32)
    i32.const 7))
