;; A tail call in code that is never reached. Every instruction of a
;; function is read, so versions 0 and 1 refuse this module too. Under
;; version 2 it costs 16: operands of unreachable code are not counted.
(module
  (func $big (param i64 i64 i64 i64))
  (func (export "never")
    unreachable
    i64.const 1
    i64.const 2
    i64.const 3
    i64.const 4
    return_call $big))
