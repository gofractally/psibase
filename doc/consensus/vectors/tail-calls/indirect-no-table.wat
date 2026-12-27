;; Refused under version 2: return_call_indirect requires a table.
(module
  (type $none (func))
  (func
    i32.const 0
    return_call_indirect (type $none)))
