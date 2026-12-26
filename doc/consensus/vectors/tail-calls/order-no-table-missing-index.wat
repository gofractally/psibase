;; Two checks fail: the module has no table, and nothing is on the stack for
;; the index. The table is asked for first.
(module
  (type $t (func (result i32)))
  (func (result i32)
    return_call_indirect (type $t)))
