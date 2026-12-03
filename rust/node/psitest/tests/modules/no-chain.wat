;; A test module that names a chain that does not exist: the tester stops
;; with the C++ tool's words.
(module
  (import "psibase" "destroyChain" (func $destroy (param i32)))
  (memory (export "memory") 1)
  (func (export "_start") (call $destroy (i32.const 7))))
