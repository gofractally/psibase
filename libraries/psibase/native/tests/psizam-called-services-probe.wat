;; THE PROBE OF getCalledServices: a service that makes the calls a script
;; names and then asks the node which services its execution has called.
;; The same module, line for line, as CALLED_SERVICES_PROBE of the Rust
;; node's tests (rust/node/psinode-native/tests/native_functions.rs).
;;
;; Called by method 0 it does nothing. By any other it runs the script its
;; arguments hold, call by call, each as itself and with a destination of
;; 32,768 bytes at 65536; by method 1 no more. One call of the script: the
;; service, the method, the flags (8 bytes each), the size of the arguments
;; (4 bytes), the arguments. By method 3 it then returns what the last of
;; those calls returned. By method 2 it then asks three times, once by each
;; form of the destination rule, and returns its memory from 1024 to the
;; end of what its psibase_alloc has given room for (which starts at 4096
;; and gives each byte once):
;;
;; - at 1024, 1032 and 1040, the three results;
;; - asked with room for 1,024 bytes, at 1072;
;; - asked with room for 8 bytes, at 1048, where 24 bytes held EE;
;; - asked with no destination: where its psibase_alloc said.
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "getCalledServices" (func $told (param i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 1048)
    "\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee")
  (global $top (mut i32) (i32.const 4096))
  (func (export "psibase_alloc") (param $size i32) (result i32)
    (local $at i32)
    (local.set $at (global.get $top))
    (global.set $top (i32.add (local.get $at) (local.get $size)))
    (local.get $at))
  (func (export "called")
    (param $sender i64) (param $self i64) (param $method i64)
    (param $at i32) (param $len i32)
    (local $end i32) (local $size i32) (local $last i64)
    (if (i64.eqz (local.get $method)) (then (return)))
    (local.set $end (i32.add (local.get $at) (local.get $len)))
    (block $ran
      (loop $next
        (br_if $ran (i32.ge_u (local.get $at) (local.get $end)))
        (local.set $size (i32.load (i32.add (local.get $at) (i32.const 24))))
        (local.set $last (call $call
          (local.get $self)
          (i64.load (local.get $at))
          (i64.load (i32.add (local.get $at) (i32.const 8)))
          (i32.add (local.get $at) (i32.const 28))
          (local.get $size)
          (i64.load (i32.add (local.get $at) (i32.const 16)))
          (i32.const 65536) (i32.const 32768)))
        (local.set $at
          (i32.add (local.get $at) (i32.add (local.get $size) (i32.const 28))))
        (br $next)))
    (if (i64.eq (local.get $method) (i64.const 1)) (then (return)))
    (if (i64.eq (local.get $method) (i64.const 3))
      (then
        (call $setRetval (i32.const 65536) (i32.wrap_i64 (local.get $last)))
        (return)))
    (i64.store (i32.const 1024) (call $told (i32.const 1072) (i32.const 1024)))
    (i64.store (i32.const 1032) (call $told (i32.const 1048) (i32.const 8)))
    (i64.store (i32.const 1040) (call $told (i32.const 0) (i32.const 0)))
    (call $setRetval
      (i32.const 1024) (i32.sub (global.get $top) (i32.const 1024)))))
