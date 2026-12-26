;; Deep recursion by a tail call and, for comparison, by a call.
;; Both functions cost 28: 16, the parameter (4), and at most 8 bytes of
;; operands (`local.get $n`, `i32.const 1`; and again at the end of the
;; `if`, where the result is pushed over the one the tail call left
;; counted).
(module
  (func $down (export "down") (param $n i32) (result i32)
    local.get $n
    i32.eqz
    if (result i32)
      i32.const 7
    else
      local.get $n
      i32.const 1
      i32.sub
      return_call $down
    end)
  (func $down_call (export "down_call") (param $n i32) (result i32)
    local.get $n
    i32.eqz
    if (result i32)
      i32.const 7
    else
      local.get $n
      i32.const 1
      i32.sub
      call $down_call
    end))
