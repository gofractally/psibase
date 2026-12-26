;; Refused under version 2: wrong type. The argument is an i32 and the
;; parameter an i64.
(module
  (func $takes (param i64))
  (func
    i32.const 0
    return_call $takes))
