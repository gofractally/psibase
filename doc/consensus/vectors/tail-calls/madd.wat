;; No tail call: the float profile of a version. `relaxed_madd` is a * b + c
;; with one rounding under the performance profile (versions 1 and 2) and
;; with two under the strict profile (version 0). With a = b = 1 + 2^-30
;; and c = -(1 + 2^-29) the product is 1 + 2^-29 + 2^-60: rounded first, the
;; sum is 0; not rounded first, it is 2^-60.
;; Cost: 88 (16 + 24 + three vectors, 48).
(module
  (func (export "madd") (param f64 f64 f64) (result f64)
    local.get 0
    f64x2.splat
    local.get 1
    f64x2.splat
    local.get 2
    f64x2.splat
    f64x2.relaxed_madd
    f64x2.extract_lane 0))
