use super::*;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Barrier,
};

fn service(imports: &str, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
        {imports}
        (memory 1)
        (func (export "start") (param i64))
        (func (export "called") (param i64 i64) {body})
    )"#
    ))
    .unwrap()
}

fn run(code: &[u8], input: &[u8], fuel: u64) -> Result<Vec<u8>, CallError> {
    let options = VmOptions::default();
    execute(
        code,
        input,
        &options,
        1,
        options.max_stack_bytes,
        fuel,
        |_| {},
    )
}

const OUTPUT: &str = r#"(import "env" "setRetval" (func $put (param i32 i32)))"#;
const HASH: &str = r#"(import "env" "sha256" (func $hash (param i32 i32 i32)))"#;
const INPUT: &str = r#"
    (import "env" "getCurrentAction" (func $size (result i32)))
    (import "env" "getResult" (func $get (param i32 i32 i32) (result i32)))
"#;

#[test]
fn overlapping_hash_and_input_copy_are_fresh_on_every_call() {
    let code = service(
        &format!("{INPUT} {HASH} {OUTPUT}"),
        r#"
        ;; Neither the caller nor this instance has an account.
        local.get 0 local.get 1 i64.or i64.const 0 i64.ne if unreachable end
        ;; The previous proof's memory and result must be gone.
        i32.const 0 i32.load if unreachable end
        i32.const 0 i32.const 6 i32.const 0 call $get if unreachable end
        ;; Input is opaque, copied via getResult, including offsets and short reads.
        call $size i32.const 4 i32.ne if unreachable end
        i32.const 0 i32.const 6 i32.const 1 call $get i32.const 4 i32.ne if unreachable end
        i32.const 0 i32.const 4 i32.const 0 call $hash
        i32.const 0 i32.const 32 call $put
        i32.const 0 i32.const 4 i32.const 0 call $get if unreachable end
        "#,
    );
    for bytes in [b"1234", b"5678", b"1234"] {
        let result = run(&code, bytes, MAX_FUEL).unwrap();
        let digest: [u8; 32] = Sha256::digest([bytes[1], bytes[2], bytes[3], 0]).into();
        assert_eq!(result, digest);
    }
}

#[test]
fn same_chain_admission_with_a_narrower_linker() {
    use crate::admission::{admit_with, Scope};
    for import in [
        r#"(import "env" "call" (func (param i32 i32 i64) (result i32)))"#,
        r#"(import "env" "kvGet" (func (param i32 i32 i32) (result i32)))"#,
        r#"(import "env" "getRandom" (func (param i32 i32)))"#,
        r#"(import "env" "verifyWasm" (func (param i32 i32 i32 i32 i64) (result i32)))"#,
    ] {
        let code = service(import, "");
        admit_with(&code, &VmOptions::default(), 1, Scope::Chain).unwrap();
        let error = run(&code, &[], MAX_FUEL).unwrap_err();
        assert!(error.to_string().contains("forbidden dynamic Wasm import"));
    }
    for code in [
        wat::parse_str("(module)").unwrap(),
        wat::parse_str(r#"(module (func (export "start") (param i64)))"#).unwrap(),
        service(r#"(import "env" "getResult" (func))"#, ""),
        service(
            r#"(import "env" "fileSize" (func (param i32 i32 i32) (result i32)))"#,
            "",
        ),
        vec![0, 97, 115, 109],
    ] {
        assert!(admit_with(&code, &VmOptions::default(), 1, Scope::Chain).is_err());
        assert!(run(&code, &[], MAX_FUEL).is_err());
    }
}

#[test]
fn proof_configuration_is_enforced_even_after_caching() {
    let code = service("", "");
    let mut options = VmOptions::default();
    assert!(run(&code, &[], MAX_FUEL).unwrap().is_empty());
    assert!(execute(&code, &[], &options, 0, 1024, MAX_FUEL, |_| {}).is_ok());
    assert!(execute(&code, &[], &options, 2, 1024, MAX_FUEL, |_| {}).is_err());
    options.max_pages = 0;
    assert!(execute(&code, &[], &options, 1, 1024, MAX_FUEL, |_| {}).is_err());
    options.max_pages = 1;
    options.max_module_bytes = (code.len() - 1) as u32;
    assert!(execute(&code, &[], &options, 1, 1024, MAX_FUEL, |_| {}).is_err());
    let oversized = wat::parse_str(
        r#"(module (memory 17)
        (func (export "start") (param i64))
        (func (export "called") (param i64 i64)))"#,
    )
    .unwrap();
    assert!(run(&oversized, &[], MAX_FUEL).is_err());
    let grow = service(
        "",
        "i32.const 16 memory.grow i32.const -1 i32.ne if unreachable end",
    );
    assert!(run(&grow, &[], MAX_FUEL).is_ok());
}

#[test]
fn finite_budgets_cover_start_called_and_host_costs() {
    let forever = "loop br 0 end";
    let startup = wat::parse_str(format!(
        r#"(module
        (func $boot {forever}) (start $boot)
        (func (export "start") (param i64))
        (func (export "called") (param i64 i64)))"#
    ))
    .unwrap();
    for code in [startup, service("", forever)] {
        let error = run(&code, &[], 100).unwrap_err();
        assert!(error.to_string().contains("fuel"), "{error}");
    }
    let code = service(HASH, "i32.const 0 i32.const 65536 i32.const 0 call $hash");
    assert!(run(&code, &[], MAX_FUEL).is_ok());
    assert!(run(&code, &[], 655360)
        .unwrap_err()
        .to_string()
        .contains("fuel"));
    let gas = service("", "");
    let options = VmOptions::default();
    let err = execute(&gas, &[], &options, 1, 0, MAX_FUEL, |_| {}).unwrap_err();
    assert_eq!(err.trap_kind(), Some(TrapKind::StackOverflow));
    let err = execute(
        &gas,
        &[],
        &options,
        1,
        options.max_stack_bytes,
        MAX_FUEL,
        |child| child.interrupter().fire(),
    )
    .unwrap_err();
    assert_eq!(err.trap_kind(), Some(TrapKind::Interrupt));
}

#[test]
fn bounds_and_output_count() {
    let code = service(OUTPUT, "i32.const 0 i32.const 4096 call $put");
    assert_eq!(
        run(&code, &vec![1; MAX_INPUT], MAX_FUEL).unwrap(),
        vec![0; MAX_OUTPUT]
    );
    assert!(run(&vec![0; MAX_CODE + 1], &[], MAX_FUEL).is_err());
    assert!(run(&code, &vec![0; MAX_INPUT + 1], MAX_FUEL).is_err());
    assert!(run(&code, &[], MAX_FUEL + 1).is_err());
    assert!(run(&code, &[], 0).is_err());
    // Check the entire destination even when no bytes would be copied.
    let bad_read = service(
        INPUT,
        "i32.const 65535 i32.const 2 i32.const 0 call $get drop",
    );
    assert!(run(&bad_read, &[], MAX_FUEL).is_err());
    let bad_hash = service(HASH, "i32.const 0 i32.const 0 i32.const 65505 call $hash");
    assert!(run(&bad_hash, &[], MAX_FUEL).is_err());
    for body in [
        "i32.const 0 i32.const 4097 call $put",
        "i32.const 0 i32.const 0 call $put i32.const 0 i32.const 1 call $put",
        "i32.const 65535 i32.const 2 call $put",
    ] {
        assert!(run(&service(OUTPUT, body), &[], MAX_FUEL).is_err());
    }
}

fn sample_module() -> Module {
    let code = service("", "");
    let admitted =
        crate::admission::admit_restricted(&code, &VmOptions::default(), 1, IMPORTS).unwrap();
    runtime(FloatProfile::Performance)
        .unwrap()
        .engine()
        .compile_metered(&code, &admitted.costs, None)
        .unwrap()
}

fn key(n: u8) -> CodeKey {
    CodeKey::new([n; 32], &VmOptions::default(), 1)
}

#[test]
fn byte_limit_evicts_the_least_recently_used_image() {
    let module = sample_module();
    let size = module.image_bytes();
    assert!(size > 0);
    let mut entries = Entries::default();
    entries.insert(key(0), module.clone(), size - 1);
    assert_eq!(entries.bytes, 0);
    entries.insert(key(1), module.clone(), 2 * size);
    entries.insert(key(2), module.clone(), 2 * size);
    let outstanding = entries.get(&key(1)).unwrap();
    entries.insert(key(3), module.clone(), 2 * size);
    assert!(entries.get(&key(2)).is_none());
    assert!(entries.get(&key(1)).is_some());
    assert!(entries.get(&key(3)).is_some());
    assert_eq!(entries.bytes, 2 * size);
    drop(entries);
    drop(module);
    assert_eq!(outstanding.image_bytes(), size);
}

#[test]
fn concurrent_requests_share_one_compile_and_refusal_does_not_poison_a_key() {
    let cache = Cache::default();
    let calls = AtomicUsize::new(0);
    let ready = Barrier::new(8);
    assert!(cache.obtain(key(1), || Err("refused".into())).is_err());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                ready.wait();
                let module = cache
                    .obtain(key(1), || {
                        calls.fetch_add(1, Ordering::Relaxed);
                        Ok(sample_module())
                    })
                    .unwrap();
                assert!(module.has_entry(EntryPoint::Called));
            });
        }
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let state = cache.entries.lock().unwrap();
    assert!(state.pending.is_empty());
    assert_eq!(state.ready.len(), 1);
}

#[test]
fn fixed_host_costs() {
    let hash = service(HASH, "i32.const 0 i32.const 65536 i32.const 0 call $hash");
    let echo = service(&format!("{INPUT} {OUTPUT}"), "call $size drop i32.const 0 i32.const 8 i32.const 1 call $get drop i32.const 0 i32.const 3 call $put");
    // The SHA vector charges one host call and 65,536 hashed bytes.
    // Echo charges three host calls, three bytes read and three written.
    // Both also pay the engine's fuel for the Wasm operations themselves.
    assert!(run(&hash, &[], 655_865).is_err());
    assert_eq!(run(&hash, &[], 655_866).unwrap(), b"");
    assert!(run(&echo, b"data", 1_515).is_err());
    assert_eq!(run(&echo, b"data", 1_516).unwrap(), b"ata");
}
