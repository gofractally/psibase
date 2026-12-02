;; Linear memory: growth up to and past the limit, and every access at the
;; edge. The memory has no declared maximum: the chain's max_pages decides.
(module
  (memory (export "memory") 1)
  (data $d "0123456789abcdef")
  (func (export "size") (result i32) (memory.size))
  (func (export "grow") (param i32) (result i32) (memory.grow (local.get 0)))
  ;; Grows a page at a time until it fails; returns how many pages it added.
  (func (export "grow_all") (result i32) (local i32)
    (block $done
      (loop $more
        (br_if $done (i32.eq (memory.grow (i32.const 1)) (i32.const -1)))
        (local.set 0 (i32.add (local.get 0) (i32.const 1)))
        (br $more)))
    (local.get 0))
  (func (export "load8") (param i32) (result i32) (i32.load8_u (local.get 0)))
  (func (export "load16") (param i32) (result i32) (i32.load16_u (local.get 0)))
  (func (export "load32") (param i32) (result i32) (i32.load (local.get 0)))
  (func (export "load64") (param i32) (result i64) (i64.load (local.get 0)))
  (func (export "load128") (param i32) (result v128) (v128.load (local.get 0)))
  (func (export "load32_off") (param i32) (result i32) (i32.load offset=65532 (local.get 0)))
  (func (export "load32_big_off") (param i32) (result i32) (i32.load offset=0xfffffff0 (local.get 0)))
  (func (export "store8") (param i32 i32) (i32.store8 (local.get 0) (local.get 1)))
  (func (export "store32") (param i32 i32) (i32.store (local.get 0) (local.get 1)))
  (func (export "store64") (param i32 i64) (i64.store (local.get 0) (local.get 1)))
  (func (export "store128") (param i32 v128) (v128.store (local.get 0) (local.get 1)))
  (func (export "fill") (param i32 i32 i32) (memory.fill (local.get 0) (local.get 1) (local.get 2)))
  (func (export "copy") (param i32 i32 i32) (memory.copy (local.get 0) (local.get 1) (local.get 2)))
  (func (export "init") (param i32 i32 i32) (memory.init $d (local.get 0) (local.get 1) (local.get 2)))
  (func (export "drop") (data.drop $d))
  ;; Writes a pattern over the first `n` bytes of every page.
  (func (export "pattern") (param $n i32) (local $p i32) (local $i i32)
    (block $done
      (loop $page
        (br_if $done (i32.ge_u (local.get $p) (memory.size)))
        (local.set $i (i32.const 0))
        (block $next
          (loop $byte
            (br_if $next (i32.ge_u (local.get $i) (local.get $n)))
            (i32.store8
              (i32.add (i32.shl (local.get $p) (i32.const 16)) (local.get $i))
              (i32.add (i32.mul (local.get $p) (i32.const 31)) (local.get $i)))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br $byte)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $page))))
)
