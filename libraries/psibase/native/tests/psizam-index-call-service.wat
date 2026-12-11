;; An index service that makes the call its event's value holds
;; (IndexEventVectorsTests.cpp): the value is a packed Action, given to
;; `call` with no flags. Then it takes the handles there are for it and
;; puts "hello" at "k1" through handle 0. The first byte of the event's
;; key says which of the two it does: "o" the call only, "i" the handles
;; and the put only, any other byte both.
;;
;; The node gives an index service the action `index` (the Rust node's
;; index-bytes-vectors.txt, index-action). Its bytes: 4 and the 28 of the
;; action's fixed part, then its rawData: 4 bytes, the emitter, where the
;; key is, where the value is (both counted from the emitter), 24 bytes
;; more, the key, one byte that says there is a value, and the value.
(module
  (import "env" "getCurrentAction" (func $getCurrentAction (result i32)))
  (import "env" "getResult" (func $getResult (param i32 i32 i32) (result i32)))
  (import "env" "call" (func $call (param i32 i32 i64) (result i32)))
  (import "env" "importHandles" (func $importHandles (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "k1")
  (data (i32.const 32) "hello")
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64)
    (local $size i32) (local $value i32) (local $how i32)
    (local.set $size (call $getCurrentAction))
    (drop (call $getResult (i32.const 4096) (local.get $size) (i32.const 0)))
    ;; (rawData is at 4096 + 32, the emitter 4 bytes on, the key 40 bytes
    ;; after that; the place of the value is the word at rawData + 16)
    (local.set $how (i32.load8_u (i32.const 4172)))
    (if (i32.ne (local.get $how) (i32.const 105))
      (then
        (local.set $value (i32.add (i32.const 4133) (i32.load (i32.const 4144))))
        (drop (call $call
                (local.get $value)
                (i32.sub (i32.add (i32.const 4096) (local.get $size)) (local.get $value))
                (i64.const 0)))))
    (if (i32.ne (local.get $how) (i32.const 111))
      (then
        (drop (call $importHandles))
        (call $kvPut (i32.const 0) (i32.const 16) (i32.const 2) (i32.const 32) (i32.const 5))))))
