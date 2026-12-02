(module
  (import "env" "setRetval" (func $retval (param i32 i32)))
  (import "env" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "env" "call" (func $call (param i32 i32 i64) (result i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory 1)
  (data (i32.const 64) "alt fixture failure")
  (data (i32.const 128) "PSIZAM_NESTED_ACTION\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00")
  (data (i32.const 256) "PSIZAM_LOOP_ACTION\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00")
  (data (i32.const 384) "PSIZAM_THROW_ACTION\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00")
  (global $counter (mut i32) (i32.const 7))
  (func (export "start") (param i64))
  (func (export "called") (param $service i64) (param $sender i64)
    local.get $sender i64.const 1 i64.eq
    if unreachable end
    local.get $sender i64.const 2 i64.eq
    if (loop $forever br $forever) end
    local.get $sender i64.const 3 i64.eq
    if i32.const 65535 i32.const 2 call $retval return end
    local.get $sender i64.const 7 i64.eq
    if i32.const 64 i32.const 19 call $abort return end
    local.get $sender i64.const 5 i64.eq
    if i32.const 260 i32.const 256 i32.load i64.const 1 call $call drop return end
    local.get $sender i64.const 6 i64.eq
    if i32.const 260 i32.const 256 i32.load i64.const 2 call $call drop return end
    local.get $sender i64.const 8 i64.eq
    if i32.const 388 i32.const 384 i32.load i64.const 1 call $call drop return end
    local.get $sender i64.const 9 i64.eq
    if i32.const 388 i32.const 384 i32.load i64.const 2 call $call drop return end
    local.get $sender i64.const 10 i64.eq
    if
      (loop $clear-alt
        i32.const 388 i32.const 384 i32.load i64.const 2 call $call drop
        br $clear-alt)
    end
    ;; Grows the memory by two pages and writes at the end of the new
    ;; memory. Returns what memory.grow returned: the pages before, or -1.
    local.get $sender i64.const 11 i64.eq
    if
      i32.const 0 i32.const 2 memory.grow i32.store
      i32.const 0 i32.load i32.const -1 i32.ne
      if i32.const 196604 i32.const 0x5a5a5a5a i32.store end
      i32.const 0 i32.const 4 call $retval return
    end
    ;; Writes one byte at address 40000 and returns the memory's size in pages.
    local.get $sender i64.const 12 i64.eq
    if
      i32.const 40000 i32.const 1 i32.store8
      i32.const 0 memory.size i32.store
      i32.const 0 i32.const 4 call $retval return
    end
    local.get $sender i64.const 4 i64.eq
    if
      i32.const 132 i32.const 128 i32.load i64.const 0 call $call drop
      i32.const 0 i32.const 4 i32.const 0 call $result drop
      i32.const 0 i32.const 4 call $retval return
    end
    global.get $counter i32.const 1 i32.add global.set $counter
    i32.const 0 global.get $counter i32.store
    i32.const 0 i32.const 4 call $retval))
