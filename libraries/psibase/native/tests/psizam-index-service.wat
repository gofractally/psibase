;; A service for the tests of index requests (IndexRefusalTests.cpp): the
;; transaction service of a test chain. Assemble it with
;;   wat2wasm psizam-index-service.wat -o psizam-index-service.wasm
;;
;; What it does is in the bytes of the transaction it is given: each marker
;; "IDX!" is followed by one command, and the commands are run in order.
;;   'e'  gas u64, thread u32, service u64, key pointer u32, key length u32,
;;        value pointer u32, value length u32, flags u32:
;;        indexEvent with exactly these arguments (the pointers are into this
;;        module's memory, one page). Its result is kept.
;;   'g'  indexGasStated. Its result is kept.
;;   'r'  pointer u32, length u32: indexSetRoot.
;;   'a'  abortMessage.
;; The results kept, 8 bytes each in the order of the commands, are the
;; return value.
(module
  (import "env" "getCurrentAction" (func $getCurrentAction (result i32)))
  (import "env" "getResult" (func $getResult (param i32 i32 i32) (result i32)))
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "indexEvent"
    (func $indexEvent (param i64 i32 i64 i32 i32 i32 i32 i32) (result i32)))
  (import "env" "indexSetRoot" (func $indexSetRoot (param i32 i32)))
  (import "env" "indexGasStated" (func $indexGasStated (result i64)))
  (memory 1)
  (data (i32.const 64) "index fixture abort")
  ;; A key of 64 bytes and a value, for the tests to point at.
  (data (i32.const 128) "the key of an index request: sixty-four bytes of it, and no more")
  (data (i32.const 256) "the value of an index request")
  ;; The results are kept from 2048, the transaction is copied to 4096.
  (global $results (mut i32) (i32.const 0))

  (func $keep (param $value i64)
    global.get $results i32.const 8 i32.mul i32.const 2048 i32.add
    local.get $value i64.store align=1
    global.get $results i32.const 1 i32.add global.set $results)

  ;; The command at $p (its arguments follow it)
  (func $command (param $p i32) (local $kind i32)
    local.get $p i32.load8_u local.set $kind
    local.get $p i32.const 1 i32.add local.set $p
    local.get $kind i32.const 0x65 i32.eq
    if
      local.get $p i64.load align=1
      local.get $p i32.const 8 i32.add i32.load align=1
      local.get $p i32.const 12 i32.add i64.load align=1
      local.get $p i32.const 20 i32.add i32.load align=1
      local.get $p i32.const 24 i32.add i32.load align=1
      local.get $p i32.const 28 i32.add i32.load align=1
      local.get $p i32.const 32 i32.add i32.load align=1
      local.get $p i32.const 36 i32.add i32.load align=1
      call $indexEvent
      i64.extend_i32_u call $keep
      return
    end
    local.get $kind i32.const 0x67 i32.eq
    if call $indexGasStated call $keep return end
    local.get $kind i32.const 0x72 i32.eq
    if
      local.get $p i32.load align=1
      local.get $p i32.const 4 i32.add i32.load align=1
      call $indexSetRoot
      return
    end
    local.get $kind i32.const 0x61 i32.eq
    if i32.const 64 i32.const 19 call $abortMessage end)

  (func $run (local $size i32) (local $at i32)
    i32.const 0 global.set $results
    call $getCurrentAction
    local.set $size
    local.get $size i32.const 32768 i32.gt_u
    if return end
    i32.const 4096 local.get $size i32.const 0 call $getResult drop
    block $done
      loop $scan
        local.get $at i32.const 5 i32.add local.get $size i32.gt_u
        br_if $done
        local.get $at i32.const 4096 i32.add i32.load align=1
        ;; "IDX!"
        i32.const 0x21584449 i32.eq
        if
          local.get $at i32.const 4100 i32.add call $command
        end
        local.get $at i32.const 1 i32.add local.set $at
        br $scan
      end
    end
    i32.const 2048 global.get $results i32.const 8 i32.mul call $setRetval)

  (func (export "start") (param i64))
  (func (export "processTransaction")
    call $run)
  (func (export "called") (param $service i64) (param $sender i64)))
