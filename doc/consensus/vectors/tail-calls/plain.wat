;; No tail call: admitted alike, with the same costs, under every version.
;; Costs: $add 32, twice 28.
(module
  (func $add (param i32 i32) (result i32)
    local.get 0
    local.get 1
    i32.add)
  (func (export "twice") (param $x i32) (result i32)
    local.get $x
    local.get $x
    call $add))
