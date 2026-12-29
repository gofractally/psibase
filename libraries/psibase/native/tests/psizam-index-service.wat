;; A service for the tests of index requests (IndexRefusalTests.cpp): the
;; transaction service of a test chain. Assemble it with
;;   wat2wasm psizam-index-service.wat -o psizam-index-service.wasm
;;
;; What it does is in the bytes of the transaction it is given: each marker
;; "IDX!" is followed by one command, and the commands are run in order.
;; The same of the bytes of an action it is called with: that is how it is
;; entered as the code of a claim, named by its hash, with the commands in
;; the proof.
;;   'e'  gas u64, thread u32, service u64, key pointer u32, key length u32,
;;        value pointer u32, value length u32, flags u32:
;;        indexEvent with exactly these arguments (the pointers are into this
;;        module's memory, one page). Its result is kept.
;;   'g'  indexGasStated. Its result is kept.
;;   's'  getSequence. Its result is kept.
;;   'n'  count u32: getSequence that many times, one call after the other.
;;        The result of the last is kept (nothing, for a count of 0).
;;   'r'  pointer u32, length u32: indexSetRoot.
;;   'a'  abortMessage.
;;   'k'  length u32, then that many bytes: the key the commands after it
;;        use.
;;   'o'  database u32, mode u32: kvOpen with the key as the prefix. The
;;        commands after it read through the handle it returns.
;;   'K'  kvGet of the key.
;;   'S'  flags u32, length u32, then that many bytes (the upper bound):
;;        kvScan of one row from the key (the lower bound) to the upper
;;        bound, keys only.
;;        The result of each of the two is kept: the size of the value
;;        found, or 0xffffffff.
;; The results kept, 8 bytes each in the order of the commands, are the
;; return value.
(module
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "indexEvent"
    (func $indexEvent (param i64 i32 i64 i32 i32 i32 i32 i32) (result i32)))
  (import "env" "indexSetRoot" (func $indexSetRoot (param i32 i32)))
  (import "env" "indexGasStated" (func $indexGasStated (result i64)))
  (import "env" "getSequence" (func $getSequence (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvGet" (func $kvGet (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvScan"
    (func $kvScan (param i32 i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i64)))
  (memory 1)
  (data (i32.const 64) "index fixture abort")
  ;; A key of 64 bytes and a value, for the tests to point at.
  (data (i32.const 128) "the key of an index request: sixty-four bytes of it, and no more")
  (data (i32.const 256) "the value of an index request")
  ;; What a read answers is written at 1024 (512 bytes), the results are
  ;; kept from 2048, the node places the transaction at 4096.
  (global $results (mut i32) (i32.const 0))
  ;; The key of command 'k' (where it is in the transaction, and its length) and
  ;; the handle of command 'o'.
  (global $key (mut i32) (i32.const 0))
  (global $keyLen (mut i32) (i32.const 0))
  (global $handle (mut i32) (i32.const 0))

  (func $keep (param $value i64)
    global.get $results i32.const 8 i32.mul i32.const 2048 i32.add
    local.get $value i64.store align=1
    global.get $results i32.const 1 i32.add global.set $results)

  ;; The command at $p (its arguments follow it)
  (func $command (param $p i32) (local $kind i32) (local $n i32) (local $last i64)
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
    local.get $kind i32.const 0x73 i32.eq
    if call $getSequence call $keep return end
    local.get $kind i32.const 0x6e i32.eq
    if
      local.get $p i32.load align=1 local.tee $n
      i32.eqz
      if return end
      loop $take
        call $getSequence local.set $last
        local.get $n i32.const 1 i32.sub local.tee $n
        br_if $take
      end
      local.get $last call $keep
      return
    end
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
    ;; 'S'
    local.get $kind i32.const 0x53 i32.eq
    if
      global.get $handle global.get $key global.get $keyLen
      local.get $p i32.const 8 i32.add
      local.get $p i32.const 4 i32.add i32.load align=1
      local.get $p i32.load align=1
      i32.const 1024 i32.const 512
      i32.const 1 i32.const 0
      call $kvScan
      ;; A ScanResult without a row is its 17 fixed bytes. With one, the
      ;; list of the values' true sizes comes first after them.
      i64.const 17 i64.eq
      if
        i64.const 0xffffffff call $keep
      else
        i32.const 1041 i64.load32_u align=1 call $keep
      end
      return
    end
    ;; 'K': the size of the row's value, or -1, of which the low half is kept
    local.get $kind i32.const 0x4b i32.eq
    if
      global.get $handle global.get $key global.get $keyLen
      i32.const 1024 i32.const 512 i32.const 0
      call $kvGet
      i64.const 0xffffffff i64.and call $keep
    end)

  ;; Where the node places the transaction. One too long for the page is
  ;; given an address the node refuses.
  (func (export "psibase_alloc") (param $size i32) (result i32)
    local.get $size i32.const 32768 i32.gt_u
    if i32.const -1 return end
    i32.const 4096)

  ;; The transaction is at 4096 (psibase_alloc)
  (func $run (param $size i32) (local $at i32)
    i32.const 0 global.set $results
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
  (func (export "processTransaction") (param $bytes i32) (param $size i32)
    local.get $size call $run)
  ;; The action's bytes are at 4096 too (psibase_alloc). A call that holds
  ;; no marker runs nothing.
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $bytes i32) (param $size i32)
    local.get $size call $run))
