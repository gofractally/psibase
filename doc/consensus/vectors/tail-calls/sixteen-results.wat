;; Sixteen results, the most a function may have, through a tail call.
;; Costs: sixteen 144 (16 + 128); tail16 272 (16 + the callee's results, 128,
;; + the function's own results pushed at its end, 128).
(module
  (type $r16 (func (result i64 i64 i64 i64 i64 i64 i64 i64
                           i64 i64 i64 i64 i64 i64 i64 i64)))
  (func $sixteen (type $r16)
    i64.const 1 i64.const 2 i64.const 3 i64.const 4
    i64.const 5 i64.const 6 i64.const 7 i64.const 8
    i64.const 9 i64.const 10 i64.const 11 i64.const 12
    i64.const 13 i64.const 14 i64.const 15 i64.const 16)
  (func (export "tail16") (type $r16)
    return_call $sixteen))
