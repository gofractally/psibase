;; An active element segment that does not fit: instantiation traps.
(module
  (table 2 funcref)
  (elem (i32.const 1) $f $f)
  (func $f (export "seven") (result i32) (i32.const 7))
)
