;; `serve` exported with a result. As a plain module it is admitted (the
;; entry points are a service rule); the engine then refuses to make a module
;; of it, because an entry point is never called with an unchecked signature.
(module
  (func (export "serve") (result i32) (i32.const 7))
)
