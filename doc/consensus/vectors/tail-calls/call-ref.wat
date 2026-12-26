;; `call_ref` (0x14) is of another proposal: no version has it.
(module
  (type $t (func (result i32)))
  (func (result i32)
    unreachable
    call_ref $t))
