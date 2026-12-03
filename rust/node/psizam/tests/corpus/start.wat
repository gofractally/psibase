;; A module with a start function: held back until the host has set a stack
;; budget, then run before anything else. It recurses 100 levels.
(module
  (memory (export "memory") 1)
  (global $ran (mut i32) (i32.const 0))
  (func $down (param i32)
    (if (local.get 0) (then (call $down (i32.sub (local.get 0) (i32.const 1))))))
  (func $start (call $down (i32.const 100)) (global.set $ran (i32.const 1))
    (i32.store (i32.const 0) (i32.const 0x12345678)))
  (start $start)
  (func (export "ran") (result i32) (global.get $ran))
)
