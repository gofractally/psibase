(module
    ;; Does nothing, whatever it is sent.
    ;;
    ;; The node places the arguments of an action through psibase_alloc
    ;; before it enters `called` (doc/consensus/host-api.md, section 3); a
    ;; service without it could be sent no arguments at all. Nothing here
    ;; reads or keeps them, so they always go at address 0, the memory grown
    ;; when they need more than it has.
    (memory (export "memory") 1)
    (func (export "start") (param i64))
    (func (export "called") (param i64 i64 i64 i32 i32))
    (func (export "psibase_alloc") (param $size i32) (result i32)
        (local $pages i32)
        ;; the pages `size` bytes take, rounded up
        (local.set $pages
            (i32.add
                (i32.shr_u (local.get $size) (i32.const 16))
                (i32.ne (i32.and (local.get $size) (i32.const 65535)) (i32.const 0))))
        (if (i32.gt_u (local.get $pages) (memory.size))
            (then
                (if (i32.eq
                        (memory.grow (i32.sub (local.get $pages) (memory.size)))
                        (i32.const -1))
                    (then (unreachable)))))
        (i32.const 0))
)
