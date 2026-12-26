;; Two checks fail: nothing is on the stack for the index, and table 5 does
;; not exist. The operands are popped before the table index is read.
(module
  (type $t (func (result i32)))
  (table 1 funcref)
  (func (result i32)
    return_call_indirect 5 (type $t)))
