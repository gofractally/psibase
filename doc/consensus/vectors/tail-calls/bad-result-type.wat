;; Refused under version 2: return_call type mismatch. One result each, of
;; different types.
(module
  (func $one (result i64)
    i64.const 1)
  (func (result i32)
    return_call $one))
