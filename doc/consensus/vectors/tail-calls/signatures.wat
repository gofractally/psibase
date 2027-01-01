;; Two functions with different parameter lists that tail-call each other:
;; $narrow takes one i64, $wide twelve (more than a machine passes in
;; registers). narrow(n) is 66 for an odd n and 0 for an even one.
;; Neither is of the other's type, so each tail call is a call followed by a
;; return and every level stays charged: narrow(n) needs 120 for $narrow and
;; 128 for $wide in turn, n + 1 functions in all.
;; Costs: $narrow 120 (16 + 8 + 96: the twelve arguments of $wide as
;; operands), $wide 128 (16 + 96 + 16).
(module
  (func $narrow (export "narrow") (param $n i64) (result i64)
    local.get $n
    i64.eqz
    if (result i64)
      i64.const 0
    else
      local.get $n
      i64.const 1
      i64.sub
      i64.const 1
      i64.const 2
      i64.const 3
      i64.const 4
      i64.const 5
      i64.const 6
      i64.const 7
      i64.const 8
      i64.const 9
      i64.const 10
      i64.const 11
      return_call $wide
    end)
  (func $wide (param $n i64)
      (param i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64) (result i64)
    local.get $n
    i64.eqz
    if (result i64)
      local.get 1
      local.get 2
      i64.add
      local.get 3
      i64.add
      local.get 4
      i64.add
      local.get 5
      i64.add
      local.get 6
      i64.add
      local.get 7
      i64.add
      local.get 8
      i64.add
      local.get 9
      i64.add
      local.get 10
      i64.add
      local.get 11
      i64.add
    else
      local.get $n
      i64.const 1
      i64.sub
      return_call $narrow
    end))
