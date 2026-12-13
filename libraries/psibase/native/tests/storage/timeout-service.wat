;; The service of StorageTimeoutTests.cpp. timeout-service.hpp is this file
;; assembled (wat2wasm timeout-service.wat) and written as an array.
;;   value   returns 42
;;   spin    a loop that does not end
;;   heavy   returns 42, then reads the rows of its database for ever: the
;;           keys are the numbers 0 to 1023, the rows 128 bytes
(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvGet" (func $kvGet (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory 1)
  (data (i32.const 16) "*\00\00\00")
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "value")
    i32.const 16 i32.const 4 call $setRetval)
  (func (export "spin")
    (loop $forever br $forever))
  (func (export "heavy") (local $handle i32) (local $key i32)
    i32.const 16 i32.const 4 call $setRetval
    ;; DbId::service, no prefix, KvMode::read
    i32.const 0 i32.const 0 i32.const 0 i32.const 1 call $kvOpen
    local.set $handle
    (loop $forever
      i32.const 0 local.get $key i32.store
      ;; the key is at 0, the row is read to 1024
      local.get $handle i32.const 0 i32.const 4 i32.const 1024 i32.const 128 i32.const 0
      call $kvGet drop
      local.get $key i32.const 1 i32.add i32.const 1023 i32.and local.set $key
      br $forever)))
