;; A service whose memory is a 16-bit one (psizam's memory16 profile: one
;; fixed page, and the custom section `psizam.execution`), for the test of
;; the span rule in PsizamTests.cpp: the host checks where an empty span
;; starts in such a memory, which it does not in an ordinary one. The custom
;; section is written as an annotation, which wat2wasm keeps (a wabt before
;; annotations were read by default, 1.0.39 for one, wants --enable-annotations):
;;   wat2wasm psizam-memory16-service.wat -o psizam-memory16-service.wasm
;;
;; called hands setRetval the span its sender's number names: the start in
;; the low half, the length in the high half. The test makes the ordinary
;; module it compares with from these same bytes, by changing one letter of
;; the section's name.
(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory 1 1)
  (func (export "start") (param i64))
  (func (export "called") (param $sender i64) (param i64 i64 i32 i32)
    (call $setRetval
      (i32.wrap_i64 (local.get $sender))
      (i32.wrap_i64 (i64.shr_u (local.get $sender) (i64.const 32)))))
  (@custom "psizam.execution" "\01\10\20\00")
)
