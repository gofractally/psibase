;; An index service that makes the call its event's value holds
;; (IndexEventVectorsTests.cpp): the value is the sender, the service and
;; the method of a call, 8 bytes each, and then its arguments, given to
;; `call` with no flags. Then it takes the handles there are for it and
;; puts "hello" at "k1" through handle 0. The first byte of the event's
;; key says which of the two it does: "o" the call only, "i" the handles
;; and the put only, any other byte both.
;;
;; The node gives an index service the action `index` (the Rust node's
;; index-bytes-vectors.txt, index-action) and places its arguments, here
;; at 4128: 4 bytes, the emitter, where the key is, where the value is
;; (both counted from the emitter), 20 bytes more (the event's number, its
;; gas, the block's number and the block's time: the time is 4 of them
;; since gofractally/psibase#2581, it was 8), the key, one byte that says
;; there is a value, and the value.
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "importHandles" (func $importHandles (param i32 i32) (result i64)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "k1")
  (data (i32.const 32) "hello")
  ;; 1024: what the call answered (1024 bytes); 2048: the handles (256)
  (func (export "start") (param i64))
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 4128))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $event i32) (param $size i32)
    (local $value i32) (local $how i32) (local $answer i64)
    ;; (the emitter is 4 bytes into the event, the key 36 bytes after
    ;; that; the place of the value is the word at 16)
    (local.set $how (i32.load8_u (i32.const 4168)))
    (if (i32.ne (local.get $how) (i32.const 105))
      (then
        (local.set $value (i32.add (i32.const 4133) (i32.load (i32.const 4144))))
        (local.set $answer
          (call $call
            (i64.load align=1 (local.get $value))
            (i64.load offset=8 align=1 (local.get $value))
            (i64.load offset=16 align=1 (local.get $value))
            (i32.add (local.get $value) (i32.const 24))
            (i32.sub
              (i32.add (i32.const 4128) (local.get $size))
              (i32.add (local.get $value) (i32.const 24)))
            (i64.const 0)
            (i32.const 1024) (i32.const 1024)))
        ;; A service that is told of an abort must itself abort: the
        ;; callee's bytes are passed on.
        (if (i64.lt_s (local.get $answer) (i64.const 0))
          (then
            (call $abortMessage
              (i32.const 1024)
              (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $answer))))))))
    (if (i32.ne (local.get $how) (i32.const 111))
      (then
        (drop (call $importHandles (i32.const 2048) (i32.const 256)))
        (drop (call $kvPut (i32.const 0) (i32.const 16) (i32.const 2)
                           (i32.const 32) (i32.const 5) (i32.const 0)))))))
