;; A test module that asks for a file (its first argument) and an empty
;; directory (its second) to be removed, as wasi's remove() does: the
;; tester answers "not supported" (52) to both and both are still there.
;; It exits with 0 where that is so, else with the number of what was not:
;; 1 the file's removal was not refused, 2 the directory's was not,
;; 3 the file is gone, 4 the directory is gone.
;;
;; (Why the tester has the two functions at all: Catch2 links std::remove
;; into every test module since v3.11.0. No test of ours calls it.)
(module
  (import "wasi_snapshot_preview1" "args_sizes_get" (func $sizes (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "args_get" (func $args (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_unlink_file" (func $unlink (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_remove_directory" (func $rmdir (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_filestat_get" (func $stat (param i32 i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 1)
  (func $strlen (param $p i32) (result i32) (local $n i32)
    (block $done (loop $next
      (br_if $done (i32.eqz (i32.load8_u (i32.add (local.get $p) (local.get $n)))))
      (local.set $n (i32.add (local.get $n) (i32.const 1)))
      (br $next)))
    (local.get $n))
  ;; Exits with $code unless $got is $want.
  (func $want (param $want i32) (param $got i32) (param $code i32)
    (if (i32.ne (local.get $want) (local.get $got))
      (then (call $exit (local.get $code)))))
  (func (export "_start") (local $file i32) (local $file_len i32) (local $dir i32) (local $dir_len i32)
    (drop (call $sizes (i32.const 0) (i32.const 4)))
    ;; argv at 16, strings at 1024
    (drop (call $args (i32.const 16) (i32.const 1024)))
    (call $want (i32.const 3) (i32.load (i32.const 0)) (i32.const 9))
    ;; A path is under the root directory (3): without its first "/".
    (local.set $file (i32.add (i32.load (i32.const 20)) (i32.const 1)))
    (local.set $file_len (call $strlen (local.get $file)))
    (local.set $dir (i32.add (i32.load (i32.const 24)) (i32.const 1)))
    (local.set $dir_len (call $strlen (local.get $dir)))
    (call $want (i32.const 52)
      (call $unlink (i32.const 3) (local.get $file) (local.get $file_len)) (i32.const 1))
    (call $want (i32.const 52)
      (call $rmdir (i32.const 3) (local.get $dir) (local.get $dir_len)) (i32.const 2))
    ;; The record of a file is written at 8192.
    (call $want (i32.const 0)
      (call $stat (i32.const 3) (i32.const 0) (local.get $file) (local.get $file_len) (i32.const 8192)) (i32.const 3))
    (call $want (i32.const 0)
      (call $stat (i32.const 3) (i32.const 0) (local.get $dir) (local.get $dir_len) (i32.const 8192)) (i32.const 4))
    (call $exit (i32.const 0))))
