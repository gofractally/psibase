;; Loops for the interrupter: what never ends by itself, and what is long
;; but ends.
(module
  (memory 1)
  (global $n (mut i64) (i64.const 0))
  (func (export "spin") (loop $l (br $l)))
  (func (export "spin_counting") (loop $l
    (global.set $n (i64.add (global.get $n) (i64.const 1))) (br $l)))
  ;; No loop here: only function entries are checked.
  (func $a (call $b))
  (func $b (i64.store (i32.const 0) (i64.add (i64.load (i32.const 0)) (i64.const 1))))
  (func (export "spin_calling") (loop $l (call $a) (br $l)))
  (func (export "count") (param i64) (result i64) (local i64)
    (block $done
      (loop $l
        (br_if $done (i64.ge_u (local.get 1) (local.get 0)))
        (local.set 1 (i64.add (local.get 1) (i64.const 1)))
        (br $l)))
    (local.get 1))
  (func (export "seven") (result i32) (i32.const 7))
)
