;; A test module that exits with the number of its arguments, and writes
;; the second one.
(module
  (import "wasi_snapshot_preview1" "args_sizes_get" (func $sizes (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "args_get" (func $args (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 1)
  (func $strlen (param $p i32) (result i32) (local $n i32)
    (block $done (loop $next
      (br_if $done (i32.eqz (i32.load8_u (i32.add (local.get $p) (local.get $n)))))
      (local.set $n (i32.add (local.get $n) (i32.const 1)))
      (br $next)))
    (local.get $n))
  (func (export "_start")
    (drop (call $sizes (i32.const 0) (i32.const 4)))
    ;; argv at 16, strings at 1024
    (drop (call $args (i32.const 16) (i32.const 1024)))
    (if (i32.ge_u (i32.load (i32.const 0)) (i32.const 2))
      (then
        ;; iovec at 8: (argv[1], strlen)
        (i32.store (i32.const 8) (i32.load (i32.const 20)))
        (i32.store (i32.const 12) (call $strlen (i32.load (i32.const 20))))
        (drop (call $write (i32.const 1) (i32.const 8) (i32.const 1) (i32.const 512)))))
    (call $exit (i32.load (i32.const 0)))))
