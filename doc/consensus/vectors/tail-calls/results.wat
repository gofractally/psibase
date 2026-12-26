;; Four results through a tail call. The cost of four_tail is 80: the tail
;; call's four results are counted (32), stay counted after it as after any
;; instruction that ends reachable code, and the function's end pushes its
;; results over them (64). $four costs 48.
(module
  (func $four (result i64 i64 i64 i64)
    i64.const 1
    i64.const 2
    i64.const 3
    i64.const 4)
  (func (export "four_tail") (result i64 i64 i64 i64)
    return_call $four))
