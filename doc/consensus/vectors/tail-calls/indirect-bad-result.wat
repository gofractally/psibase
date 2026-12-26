;; Refused under version 2: return_call_indirect type mismatch.
(module
  (type $gives (func (result i32)))
  (table 1 funcref)
  (func
    i32.const 0
    return_call_indirect (type $gives)))
