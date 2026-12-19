;; An index service that takes sequence numbers (IndexRefusalTests.cpp,
;; "[sequence]"): the chain's root service there. Assemble it with
;;   wat2wasm psizam-index-sequence-service.wat -o psizam-index-sequence-service.wasm
;;
;; It counts the calls its instance has had. Each call takes 1,024 numbers
;; from getSequence, which is all one execution is given; the fourth call
;; asks for 1,025. After the last number it reports 32 bytes of the count
;; as the root: a root of N says that the Nth call of the instance was
;; given every number it asked for.
(module
  (import "env" "indexSetRoot" (func $indexSetRoot (param i32 i32)))
  (import "env" "getSequence" (func $getSequence (result i64)))
  (memory (export "memory") 1)
  (global $count (mut i32) (i32.const 0))
  (func (export "start") (param i64))
  ;; What the node places for an entry (it is not read)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 4096))
  (func (export "called") (param i64 i64 i64 i32 i32) (local $n i32)
    (global.set $count (i32.add (global.get $count) (i32.const 1)))
    (local.set $n (i32.const 1024))
    (if (i32.eq (global.get $count) (i32.const 4))
      (then (local.set $n (i32.const 1025))))
    (loop $take
      (drop (call $getSequence))
      (local.set $n (i32.sub (local.get $n) (i32.const 1)))
      (br_if $take (local.get $n)))
    (memory.fill (i32.const 64) (global.get $count) (i32.const 32))
    (call $indexSetRoot (i32.const 64) (i32.const 32))))
