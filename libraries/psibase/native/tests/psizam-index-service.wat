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
;;   'k'  length u32, then that many bytes: the key the commands after it
;;        use.
;;   'o'  database u32, mode u32: kvOpen with the key as the prefix. The
;;        commands after it read through the handle it returns.
;;   'G'  match size u32: kvGreaterEqual of the key.
;;   'L'  match size u32: kvLessThan of the key.
;;   'M'  kvMax of the key.
;;   'K'  kvGet of the key.
;;        The result of each of the four is kept: the size of the value
;;        found, or 0xffffffff.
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
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvGet" (func $kvGet (param i32 i32 i32) (result i32)))
  (import "env" "kvGreaterEqual" (func $kvGreaterEqual (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvLessThan" (func $kvLessThan (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvMax" (func $kvMax (param i32 i32 i32) (result i32)))
  (memory 1)
  (data (i32.const 64) "index fixture abort")
  ;; A key of 64 bytes and a value, for the tests to point at.
  (data (i32.const 128) "the key of an index request: sixty-four bytes of it, and no more")
  (data (i32.const 256) "the value of an index request")
  ;; The results are kept from 2048, the transaction is copied to 4096.
  (global $results (mut i32) (i32.const 0))
  ;; The key of command 'k' (where it is in the copy, and its length) and
  ;; the handle of command 'o'.
  (global $key (mut i32) (i32.const 0))
  (global $keyLen (mut i32) (i32.const 0))
  (global $handle (mut i32) (i32.const 0))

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
    if i32.const 64 i32.const 19 call $abortMessage end
    ;; 'k'
    local.get $kind i32.const 0x6b i32.eq
    if
      local.get $p i32.const 4 i32.add global.set $key
      local.get $p i32.load align=1 global.set $keyLen
      return
    end
    ;; 'o'
    local.get $kind i32.const 0x6f i32.eq
    if
      local.get $p i32.load align=1
      global.get $key global.get $keyLen
      local.get $p i32.const 4 i32.add i32.load align=1
      call $kvOpen
      global.set $handle
      return
    end
    ;; 'G'
    local.get $kind i32.const 0x47 i32.eq
    if
      global.get $handle global.get $key global.get $keyLen
      local.get $p i32.load align=1
      call $kvGreaterEqual
      i64.extend_i32_u call $keep
      return
    end
    ;; 'L'
    local.get $kind i32.const 0x4c i32.eq
    if
      global.get $handle global.get $key global.get $keyLen
      local.get $p i32.load align=1
      call $kvLessThan
      i64.extend_i32_u call $keep
      return
    end
    ;; 'M'
    local.get $kind i32.const 0x4d i32.eq
    if
      global.get $handle global.get $key global.get $keyLen
      call $kvMax
      i64.extend_i32_u call $keep
      return
    end
    ;; 'K'
    local.get $kind i32.const 0x4b i32.eq
    if
      global.get $handle global.get $key global.get $keyLen
      call $kvGet
      i64.extend_i32_u call $keep
    end)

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
