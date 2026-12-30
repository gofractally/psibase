;; Tail calls inside blocks, and what is counted around them. `in_block` and
;; `in_loop` take a parameter and `$one` takes none: their tail calls are a
;; call followed by a return, and a run needs their cost and `$one`'s. `after`
;; and `two` call a function of their own type, and need their cost alone.
;; Costs: one 20; inc 28;
;; in_block 32: 16 + 4 + (the tail call's result, 4, left where a return
;;   leaves it and still counted, + the block's own result pushed at its end,
;;   8); the drop and the constant after it stay below that;
;; in_loop 32, the same;
;; after 28: 16 + 4 + (4 + 4); the three i64 after the tail call are code
;;   that is not reached and are not counted (counted, it would be 44);
;; two 40: 16 + (the first tail call's result, 4, + the block's result, 4, +
;;   two i64, 16); the second tail call is not reached: its checks are made,
;;   nothing is counted.
(module
  (func $one (result i32)
    i32.const 1)
  (func $inc (param i32) (result i32)
    local.get 0
    i32.const 1
    i32.add)
  (func (export "in_block") (param i32) (result i32)
    (block (result i64)
      return_call $one)
    drop
    i32.const 0)
  (func (export "in_loop") (param i32) (result i32)
    (loop (result i64)
      return_call $one)
    drop
    i32.const 0)
  (func (export "after") (param i32) (result i32)
    local.get 0
    return_call $inc
    i64.const 1
    i64.const 2
    i64.const 3
    i64.add
    i64.add
    drop
    i32.const 5)
  (func (export "two") (result i32)
    (block (result i32)
      return_call $one
      return_call $one)
    i64.const 2
    i64.const 3
    i64.add
    drop))
