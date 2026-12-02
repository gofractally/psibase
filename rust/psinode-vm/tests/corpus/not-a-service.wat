;; Refused by the chain's rule: an import that is not a host function, and
;; no entry points. Admitted as a plain module, it does not link.
(module
  (import "env" "notAHostFunction" (func (param i32)))
  (func (export "seven") (result i32) (i32.const 7))
)
