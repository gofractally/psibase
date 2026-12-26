;; `return_call_ref` (0x15) is of another proposal: no version has it.
(module
  (type $t (func (result i32)))
  (func (result i32)
    unreachable
    return_call_ref $t))
