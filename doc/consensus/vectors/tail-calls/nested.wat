;; The budget through calls and a tail call together. `outer` calls `$f`,
;; `$f` tail-calls `$g`, `$g` calls `$leaf`; then `outer` calls `$big`. Each
;; function notes in `$stage` that its body began, so `stage` says how far a
;; run came: 1 outer, 2 f, 3 g, 4 leaf, 5 outer again, 6 big.
;;
;; Costs: leaf 28 (16 + 4 + 8), g 40 (16 + 4 + 16 of locals + 4), f 28 (16 +
;; 4 + the argument, replaced by the result and still counted, 4 + the result
;; at the end, 4), big 264 (16 + 4 + 240 of locals + 4), outer 24 (16 + 4 +
;; 4), stage 20.
;;
;; With `r` given to `outer` (24): `$f` is entered with r - 24 and needs 28;
;; `$g` is entered with r - 24, what `$f` was entered with, and needs 40;
;; `$leaf` is entered with r - 24 - 40 and needs 28; `$big` is entered with
;; r - 24 and needs 264. So a run comes to stage 1 from 24, 2 from 52, 3 from
;; 64, 5 from 92 (leaf and outer's return), and ends from 288.
(module
  (global $stage (mut i32) (i32.const 0))
  (func $leaf (param i32) (result i32)
    i32.const 4
    global.set $stage
    local.get 0
    i32.const 1
    i32.add)
  (func $g (param i32) (result i32)
    (local i64 i64)
    i32.const 3
    global.set $stage
    local.get 0
    call $leaf)
  (func $f (param i32) (result i32)
    i32.const 2
    global.set $stage
    local.get 0
    return_call $g)
  (func $big (param i32) (result i32)
    (local i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64
           i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64 i64)
    i32.const 6
    global.set $stage
    local.get 0)
  (func (export "outer") (param i32) (result i32)
    i32.const 1
    global.set $stage
    local.get 0
    call $f
    drop
    i32.const 5
    global.set $stage
    local.get 0
    call $big)
  (func (export "stage") (result i32)
    global.get $stage))
