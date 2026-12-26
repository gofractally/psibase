;; Two checks fail: the callee's result is not the function's, and the
;; argument is of the wrong type. The results are compared first.
(module
  (func $g (param i64) (result i64)
    local.get 0)
  (func (param i32) (result i32)
    local.get 0
    return_call $g))
