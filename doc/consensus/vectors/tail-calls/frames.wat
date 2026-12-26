;; A tail call into a function whose frame is larger than the caller's, and
;; the other way round. 32 i64 locals are 256 bytes.
;; Costs: $big 280 (16 + 4 + 256 + 4), small_to_big 28, small_calls_big 24,
;; $small 24, big_to_small 284 (16 + 4 + 256 + 8).
(module
  (func $big (param $x i32) (result i32)
    (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64
           i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
    local.get $x)
  (func (export "small_to_big") (param $x i32) (result i32)
    local.get $x
    return_call $big)
  (func (export "small_calls_big") (param $x i32) (result i32)
    local.get $x
    call $big)
  (func $small (param $x i32) (result i32)
    local.get $x)
  (func (export "big_to_small") (param $x i32) (result i32)
    (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64
           i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
    local.get $x
    return_call $small))
