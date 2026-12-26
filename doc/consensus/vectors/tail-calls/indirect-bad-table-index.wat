;; Refused under version 2: return_call_indirect table index out of range.
(module
  (type $none (func))
  (table 1 funcref)
  (func
    i32.const 0
    return_call_indirect 3 (type $none)))
