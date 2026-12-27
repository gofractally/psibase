;; The start function makes a tail call: it runs when the instance is made,
;; before any export is called.
;; Costs: set 20, begin 16, get 20.
(module
  (global $g (mut i32) (i32.const 0))
  (func $set
    i32.const 7
    global.set $g)
  (func $begin
    return_call $set)
  (start $begin)
  (func (export "get") (result i32)
    global.get $g))
