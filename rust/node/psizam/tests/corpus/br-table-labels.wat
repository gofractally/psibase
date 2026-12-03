;; psizam's parser admits this (it checks the operands of a br_table against
;; its default label only; psinode-admission NOTES.md 4.1 and 5.2); the
;; engine's validator refuses it. A code row with such a module passes
;; admission and then fails to compile.
(module
  (func (export "f") (param i32) (result i32)
    (block (result i32 f64)
      (block (result i32 i64)
        (i32.const 1) (i64.const 2)
        (br_table 0 1 0 (local.get 0)))
      (drop) (f64.const 3))
    (drop))
)
