;; The service of the node's execution tests (PsizamTests.cpp), stored there
;; twice: as the service under test and as its peer. Assemble it with
;;   wat2wasm psizam-service.wat -o psizam-service.wasm
;;
;; What a call does is chosen by who sends it:
;;   1   a trap
;;   2   a loop that does not end
;;   3   setRetval of bytes that are not in memory
;;   7   an abort
;;   5, 6        a call of the peer as sender 2 (callback, subjective mode)
;;   8, 9, 10    a call of the peer as sender 7 (callback, subjective mode,
;;               subjective mode again and again)
;;   4   a call of the peer as this service; what the peer returned is this
;;       call's return value
;; Anyone else: the instance's counter is raised and returned.
(module
  (import "env" "setRetval" (func $retval (param i32 i32)))
  (import "env" "getResult" (func $result (param i32 i32 i32) (result i64)))
  (import "env" "call" (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory 1)
  (data (i32.const 64) "alt fixture failure")
  ;; The account of the peer, written over these eight bytes by the test.
  (data (i32.const 128) "PSIZPEER")
  (global $counter (mut i32) (i32.const 7))
  ;; A call of the peer as `sender`, without arguments. Two bytes of what it
  ;; returns are taken at 32; the peers called through here return nothing.
  ;; A peer that aborted: a service that is told of an abort must itself
  ;; abort, and this one does with the same words.
  (func $peer (param $sender i64) (param $flags i64)
    local.get $sender i32.const 128 i64.load i64.const 0
    i32.const 0 i32.const 0
    local.get $flags
    i32.const 32 i32.const 2
    call $call
    i64.const 0 i64.lt_s
    if i32.const 64 i32.const 19 call $abort end)
  (func (export "start") (param i64))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $args i32) (param $argsLen i32)
    local.get $sender i64.const 1 i64.eq
    if unreachable end
    local.get $sender i64.const 2 i64.eq
    if (loop $forever br $forever) end
    local.get $sender i64.const 3 i64.eq
    if i32.const 65535 i32.const 2 call $retval return end
    local.get $sender i64.const 7 i64.eq
    if i32.const 64 i32.const 19 call $abort return end
    local.get $sender i64.const 5 i64.eq
    if i64.const 2 i64.const 1 call $peer return end
    local.get $sender i64.const 6 i64.eq
    if i64.const 2 i64.const 2 call $peer return end
    local.get $sender i64.const 8 i64.eq
    if i64.const 7 i64.const 1 call $peer return end
    local.get $sender i64.const 9 i64.eq
    if i64.const 7 i64.const 2 call $peer return end
    local.get $sender i64.const 10 i64.eq
    if
      (loop $clear-alt
        i64.const 7 i64.const 2 call $peer
        br $clear-alt)
    end
    local.get $sender i64.const 4 i64.eq
    if
      ;; The destination has room for half of what the peer returns: the
      ;; node keeps the whole of it for getResult.
      local.get $service i64.const 0 call $peer
      i32.const 0 i32.const 4 i32.const 0 call $result drop
      i32.const 0 i32.const 4 call $retval return
    end
    global.get $counter i32.const 1 i32.add global.set $counter
    i32.const 0 global.get $counter i32.store
    i32.const 0 i32.const 4 call $retval))
