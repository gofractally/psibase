;; A service for the service-debugging tests (ServiceDebugTests.cpp). Its
;; functions are named, and the tests look for those names in backtraces and in
;; the image handed to a debugger, so assemble it with the names kept:
;;   wat2wasm --debug-names psizam-debug-service.wat -o psizam-debug-service.wasm
;;
;; What a call does is chosen by the bytes it is given (a transaction for
;; processTransaction, an action's arguments for called): the byte after "####"
;; in them is the mode, and the byte after that an argument. Bytes without the
;; marker do nothing, successfully. Every mode is reached through
;; $debug_outer -> $debug_middle -> $debug_inner.
;;
;; The tests name functions by their index: keep the six imports and the order
;; of the functions.
(module
  (type $none (func))
  (type $number (func (param i64)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (import "env" "writeConsole" (func $writeConsole (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory 1)
  ;; Entry 0 stays null; entry 1 has type $none.
  (table 2 funcref)
  (elem (i32.const 1) $debug_spin)
  (data (i32.const 64) "debug fixture abort")
  (data (i32.const 96) "debug fixture ran")
  ;; The key written by mode 1; its last byte is replaced by the argument.
  (data (i32.const 120) "debug-k?")
  ;; Two calls of the peer service, written in by the test over these 24
  ;; bytes each: the sender, the service, and six bytes of arguments.
  (data (i32.const 128) "DEBUG_PEER_ABORT_ACTION\00")
  (data (i32.const 256) "DEBUG_PEER_WRITE_ACTION\00")
  ;; 512: what a call of the peer answered (64 bytes)
  ;; 2048: the value written by mode 1
  ;; 4096: what the node places for an entry
  (global $mode (mut i32) (i32.const 0))
  (global $argument (mut i32) (i32.const 0))

  ;; Where the node places a transaction or an action's arguments. One too
  ;; long for the page is given an address the node refuses.
  (func $psibase_alloc (export "psibase_alloc") (param $size i32) (result i32)
    local.get $size i32.const 60000 i32.gt_u
    if i32.const -1 return end
    i32.const 4096)

  ;; The call of the peer written at $at; what it answered is at 512.
  (func $send (param $at i32) (result i64)
    local.get $at i64.load
    local.get $at i64.load offset=8
    i64.const 0
    local.get $at i32.const 16 i32.add i32.const 6
    i64.const 0
    i32.const 512 i32.const 64
    call $call)

  ;; Finds the marker in the bytes the node placed.
  (func $read_action (param $bytes i32) (param $size i32) (local $at i32)
    ;; The node calls back into a running service (a write is reported to the
    ;; transaction service), so a mode must not outlive its action.
    i32.const 0 global.set $mode
    block $done
      loop $scan
        local.get $at i32.const 6 i32.add local.get $size i32.gt_u
        br_if $done
        local.get $bytes local.get $at i32.add i32.load align=1
        i32.const 0x23232323 i32.eq
        if
          local.get $bytes local.get $at i32.add i32.load8_u offset=4 global.set $mode
          local.get $bytes local.get $at i32.add i32.load8_u offset=5 global.set $argument
          return
        end
        local.get $at i32.const 1 i32.add local.set $at
        br $scan
      end
    end)

  (func $debug_recurse (param $depth i64) (result i64)
    local.get $depth i64.const 1 i64.add call $debug_recurse
    i64.const 1 i64.add)

  (func $debug_spin
    (loop $forever br $forever))

  (func $debug_write (local $handle i32)
    i32.const 127 global.get $argument i32.store8
    ;; DbId::service, no prefix, KvMode::readWrite
    i32.const 0 i32.const 0 i32.const 0 i32.const 3 call $kvOpen
    local.set $handle
    i32.const 2048 global.get $argument i32.store
    local.get $handle i32.const 120 i32.const 8 i32.const 2048 i32.const 4 i32.const 0
    call $kvPut drop
    i32.const 96 i32.const 17 call $writeConsole
    i32.const 2048 i32.const 4 call $setRetval)

  (func $debug_inner (local $answer i64)
    global.get $mode i32.const 1 i32.eq
    if call $debug_write return end
    global.get $mode i32.const 2 i32.eq
    if unreachable end
    global.get $mode i32.const 3 i32.eq
    if i32.const 64 i32.const 19 call $abortMessage return end
    global.get $mode i32.const 4 i32.eq
    if i64.const 0 call $debug_recurse drop return end
    global.get $mode i32.const 5 i32.eq
    if call $debug_spin return end
    global.get $mode i32.const 6 i32.eq
    if i32.const 1 i32.const 0 i32.div_u drop return end
    global.get $mode i32.const 7 i32.eq
    if i32.const 0x80000000 i32.const -1 i32.div_s drop return end
    global.get $mode i32.const 8 i32.eq
    if i32.const 0xfffffff0 i32.load drop return end
    global.get $mode i32.const 9 i32.eq
    if f32.const nan i32.trunc_f32_s drop return end
    global.get $mode i32.const 10 i32.eq
    if i32.const 0 call_indirect (type $none) return end
    global.get $mode i32.const 11 i32.eq
    if i32.const 7 call_indirect (type $none) return end
    global.get $mode i32.const 12 i32.eq
    if i64.const 0 i32.const 1 call_indirect (type $number) return end
    global.get $mode i32.const 13 i32.eq
    if
      ;; The peer aborts: a service that is told of an abort must itself
      ;; abort, and this one passes the peer's bytes on.
      i32.const 128 call $send local.set $answer
      local.get $answer i64.const 0 i64.lt_s
      if
        i32.const 512
        i64.const -1 local.get $answer i64.sub i32.wrap_i64
        call $abortMessage
      end
      return
    end
    global.get $mode i32.const 14 i32.eq
    if
      i32.const 256 call $send local.set $answer
      local.get $answer i64.const 0 i64.lt_s
      if
        i32.const 512
        i64.const -1 local.get $answer i64.sub i32.wrap_i64
        call $abortMessage
      end
      call $debug_write
      return
    end)

  (func $debug_middle
    call $debug_inner)

  (func $debug_outer (param $bytes i32) (param $size i32)
    local.get $bytes local.get $size call $read_action
    call $debug_middle)

  (func (export "start") (param i64))
  (func $processTransaction (export "processTransaction") (param $bytes i32) (param $size i32)
    local.get $bytes local.get $size call $debug_outer)
  (func $called (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $bytes i32) (param $size i32)
    local.get $bytes local.get $size call $debug_outer))
