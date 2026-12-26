;; Refused under version 2: return_call_indirect type index out of range.
(module
  (table 1 funcref)
  (func
    i32.const 0
    return_call_indirect (type 5)))
