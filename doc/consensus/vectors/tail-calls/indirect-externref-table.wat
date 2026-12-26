;; Refused under every version, 2 included, before a function is read:
;; native WASM requires a funcref table. The first pass over a module's
;; declarations refuses a table of any other type, so the parser's own check
;; of the table a return_call_indirect names is never the one that refuses.
(module
  (type $none (func))
  (table 1 externref)
  (func
    i32.const 0
    return_call_indirect (type $none)))
