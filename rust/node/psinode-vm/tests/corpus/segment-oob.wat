;; An active data segment that does not fit: instantiation traps.
(module
  (memory 1)
  (data (i32.const 65530) "0123456789")
  (func (export "seven") (result i32) (i32.const 7))
)
