;; A test module that makes a chain, writes a row of a subjective database
;; through the tester's own database functions, reads it back, clones the
;; chain and destroys both. Exits 0 if every step gave what it should; any
;; other status says which did not.
(module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "cloneChain" (func $clone (param i32) (result i32)))
  (import "psibase" "destroyChain" (func $destroy (param i32)))
  (import "psibase" "kvPut" (func $put (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "kvGet" (func $get (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvRemove" (func $remove (param i32 i32 i32 i32)))
  (import "psibase" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "psibase" "takeEvents" (func $events (param i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "key")
  (data (i32.const 32) "value")
  (func (export "_start") (local $c i32) (local $d i32)
    (local.set $c (call $create (i64.const 134217728) (i64.const 134217728)
                                (i64.const 134217728) (i64.const 134217728)))
    (if (i32.ne (local.get $c) (i32.const 0)) (then (call $exit (i32.const 2))))
    ;; DbId::subjective is 64
    (call $put (local.get $c) (i32.const 64) (i32.const 16) (i32.const 3) (i32.const 32) (i32.const 5))
    (if (i32.ne (call $get (local.get $c) (i32.const 64) (i32.const 16) (i32.const 3)) (i32.const 5))
      (then (call $exit (i32.const 3))))
    (if (i32.ne (call $result (i32.const 64) (i32.const 5) (i32.const 0)) (i32.const 5))
      (then (call $exit (i32.const 4))))
    ;; "valu" and "e"
    (if (i32.ne (i32.load (i32.const 64)) (i32.const 0x756c6176)) (then (call $exit (i32.const 5))))
    (if (i32.ne (i32.load8_u (i32.const 68)) (i32.const 0x65)) (then (call $exit (i32.const 6))))
    ;; a key that is not there
    (if (i32.ne (call $get (local.get $c) (i32.const 64) (i32.const 32) (i32.const 5)) (i32.const -1))
      (then (call $exit (i32.const 7))))
    ;; no block was finished: an empty list of events, which packs to nothing
    (if (i32.ne (call $events (local.get $c)) (i32.const 0)) (then (call $exit (i32.const 8))))
    (local.set $d (call $clone (local.get $c)))
    (if (i32.ne (local.get $d) (i32.const 1)) (then (call $exit (i32.const 9))))
    (call $remove (local.get $c) (i32.const 64) (i32.const 16) (i32.const 3))
    (if (i32.ne (call $get (local.get $c) (i32.const 64) (i32.const 16) (i32.const 3)) (i32.const -1))
      (then (call $exit (i32.const 10))))
    (call $destroy (local.get $d))
    (call $destroy (local.get $c))
    (call $exit (i32.const 0))))
