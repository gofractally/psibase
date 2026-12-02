;; A table larger than a slot of the engine's instance pool (65,536
;; elements): the pooled engine refuses to compile it; the engine without a
;; pool runs it (gofractally/psibase#2272).
(module
  (table 70000 funcref)
  (func (export "size") (result i32) (table.size 0))
)
