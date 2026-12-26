;; Refused under version 2: return_call type mismatch. The function called
;; returns an i32 and the calling function returns nothing.
(module
  (func $one (result i32)
    i32.const 1)
  (func
    return_call $one))
