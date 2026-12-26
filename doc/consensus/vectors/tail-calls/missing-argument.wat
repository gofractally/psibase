;; Refused under version 2: wrong type. No argument is on the stack.
(module
  (func $takes (param i64))
  (func
    return_call $takes))
