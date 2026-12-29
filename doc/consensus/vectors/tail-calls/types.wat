;; A tail call takes the place of the function that makes it only where the
;; function called has that function's own type: the same parameters and
;; the same results, under whatever index the type is written. To a function
;; of another type it is a call followed by a return: the function called is
;; entered with what the calling function was entered with LESS the calling
;; function's cost.
;;
;; Costs: $big 280 (16 + 4 + 256 of locals + 4); same 28 (16 + 4 + the
;; argument, replaced by the result and still counted, 4 + the result at the
;; end, 4); another 32 (16 + 8 + 4 + 4); same_through_the_table 28 (16 + 4 +
;; the argument and the index, 8); another_through_the_table 32 (16 + 8 +
;; 8); under_another_index 28.
;;
;; With `r` given: `same`, `same_through_the_table` and `under_another_index`
;; enter `$big` with r, and end from 280. `another` and
;; `another_through_the_table` enter it with r - 32, and end from 312.
(module
  (type $unary (func (param i32) (result i32)))
  (type $binary (func (param i32 i32) (result i32)))
  (type $unary_again (func (param i32) (result i32)))
  (table 1 funcref)
  (elem (i32.const 0) $big)
  (func $big (type $unary)
    (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64
           i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
    local.get 0)
  (func (export "same") (type $unary)
    local.get 0
    return_call $big)
  (func (export "another") (type $binary)
    local.get 1
    return_call $big)
  (func (export "same_through_the_table") (type $unary)
    local.get 0
    i32.const 0
    return_call_indirect (type $unary))
  (func (export "another_through_the_table") (type $binary)
    local.get 1
    local.get 0
    return_call_indirect (type $unary))
  (func (export "under_another_index") (type $unary_again)
    local.get 0
    return_call $big))
