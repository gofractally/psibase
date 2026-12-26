;; Refused under version 2: wrong type. The index into the table is not on
;; the stack.
(module
  (type $none (func))
  (table 1 funcref)
  (func
    return_call_indirect (type $none)))
