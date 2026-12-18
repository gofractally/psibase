//! The loader against the P-384 signer module as it is built
//! (packages/system/VerifyP384/signer/dist/signer.wasm, or the file named
//! by PSIBASE_P384_SIGNER) and against modules that must not load or run.

use psibase_signer::{Error, Signer, Vectors};

const VECTORS: &str =
    include_str!("../../../packages/system/VerifyP384/listing/signer-vectors.json");

fn p384_wasm() -> Vec<u8> {
    let path = std::env::var("PSIBASE_P384_SIGNER").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/system/VerifyP384/signer/dist/signer.wasm"
        )
        .to_string()
    });
    // No module is a failure, not a skip.
    std::fs::read(&path).unwrap_or_else(|e| panic!("the P-384 signer module {path}: {e}"))
}

#[test]
fn p384_module_gives_every_vector() {
    let wasm = p384_wasm();
    let signer = Signer::load(&wasm, VECTORS).unwrap();
    let vectors = Vectors::parse(VECTORS).unwrap();
    assert_eq!(vectors.verifier, "verify-384");
    assert_eq!(vectors.entries.len(), 8);
    for entry in &vectors.entries {
        assert!(entry.secret.is_some());
        signer.check(entry).unwrap();
        assert_eq!(entry.public_key.len(), 72);
        assert_eq!(entry.proof.len(), 96);
    }
}

#[test]
fn p384_module_refusals() {
    let signer = Signer::load(&p384_wasm(), VECTORS).unwrap();
    let txid = [5u8; 32];
    assert_eq!(
        signer.public_key_of_secret(&[0u8; 48]),
        Err(Error::Refused(5))
    );
    assert_eq!(
        signer.public_key_of_secret(&[0xffu8; 48]),
        Err(Error::Refused(5))
    );
    assert_eq!(
        signer.public_key_of_secret(&[1u8; 47]),
        Err(Error::Refused(5))
    );
    assert_eq!(signer.public_key_of_secret(&[]), Err(Error::Refused(5)));
    assert_eq!(
        signer.sign_with_secret(&[0u8; 48], &txid),
        Err(Error::Refused(5))
    );
    // more than the module has room for
    assert!(matches!(
        signer.public_key_of_secret(&vec![1u8; 1 << 20]),
        Err(Error::Stopped(_))
    ));
    // each call is a fresh instance: the room is there again
    assert!(signer.public_key_of_secret(&[1u8; 48]).is_ok());
    assert_eq!(
        signer.sign(&[3u8; 64], &txid).unwrap(),
        signer.sign(&[3u8; 64], &txid).unwrap()
    );
}

#[test]
fn p384_module_has_no_import() {
    // The loader would allow signer.random; this module needs none.
    let wasm = p384_wasm();
    assert!(!wasm.windows(6).any(|w| w == b"random"));
}

#[test]
fn a_changed_module_fails_the_load_check() {
    let vectors: serde_json::Value = serde_json::from_str(VECTORS).unwrap();
    let wasm = p384_wasm();
    for field in ["publicKey", "proof", "secret"] {
        let mut changed = vectors.clone();
        let entry = &mut changed["vectors"][0];
        let text = entry[field].as_str().unwrap().to_string();
        let last = if text.ends_with('0') { "1" } else { "0" };
        entry[field] = format!("{}{last}", &text[..text.len() - 1]).into();
        let result = Signer::load(&wasm, &changed.to_string());
        if field == "secret" {
            // another secret: another key, or not a key at all
            assert!(
                matches!(result, Err(Error::Vectors(_)) | Err(Error::Refused(5))),
                "{result:?}"
            );
        } else {
            assert!(
                matches!(result, Err(Error::Vectors(_))),
                "{field}: {result:?}"
            );
        }
    }
    let mut empty = vectors.clone();
    empty["vectors"] = serde_json::json!([]);
    assert!(matches!(
        Signer::load(&wasm, &empty.to_string()),
        Err(Error::Vectors(_))
    ));
    assert!(matches!(Signer::load(&wasm, "{"), Err(Error::Vectors(_))));
}

/// A module in text with the six functions; `extra` is put first and
/// `sign` is the body of sign.
fn module(extra: &str, memory: &str, version: u32, sign: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
            {extra}
            (memory (export "memory") {memory})
            (global $next (mut i32) (i32.const 1024))
            (func (export "alloc") (param $len i32) (result i32)
                (local $at i32)
                (local.set $at (global.get $next))
                (global.set $next (i32.add (global.get $next) (local.get $len)))
                (local.get $at))
            (func (export "version") (result i32) (i32.const {version}))
            (func (export "public_key") (param i32 i32) (result i64)
                (i64.or (i64.shl (i64.extend_i32_u (local.get 0)) (i64.const 32))
                        (i64.extend_i32_u (local.get 1))))
            (func (export "public_key_of_secret") (param i32 i32) (result i64) (i64.const 5))
            (func (export "sign") (param i32 i32 i32 i32) (result i64) {sign})
            (func (export "sign_with_secret") (param i32 i32 i32 i32) (result i64) (i64.const 5))
        )"#
    ))
    .unwrap()
}

fn refused(wasm: &[u8], word: &str) {
    match Signer::unchecked(wasm) {
        Err(Error::Module(why)) => assert!(why.contains(word), "{why}"),
        other => panic!("expected a refusal with \"{word}\": {other:?}"),
    }
}

#[test]
fn a_plain_module_loads() {
    // public_key echoes its input: the result is copied out of the memory
    let signer = Signer::unchecked(&module("", "1", 1, "(i64.const 4)")).unwrap();
    assert_eq!(signer.public_key(&[9u8; 64]).unwrap(), vec![9u8; 64]);
    assert_eq!(signer.sign(&[9u8; 64], &[1u8; 32]), Err(Error::Refused(4)));
}

#[test]
fn modules_that_do_not_load() {
    refused(
        &module(
            r#"(import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#,
            "1",
            1,
            "(i64.const 4)",
        ),
        "imports wasi_snapshot_preview1.fd_write",
    );
    refused(
        &module(
            r#"(import "signer" "clock" (func (result i64)))"#,
            "1",
            1,
            "(i64.const 4)",
        ),
        "imports signer.clock",
    );
    refused(
        &module(
            r#"(import "env" "random" (func (param i32 i32)))"#,
            "1",
            1,
            "(i64.const 4)",
        ),
        "imports env.random",
    );
    // the one name with another signature
    assert!(matches!(
        Signer::unchecked(&module(
            r#"(import "signer" "random" (func (param i32) (result i32)))"#,
            "1",
            1,
            "(i64.const 4)"
        )),
        Err(Error::Module(_))
    ));
    // a memory or a global under the allowed name is not the function
    refused(
        &wat::parse_str(r#"(module (import "signer" "random" (global i32)))"#).unwrap(),
        "imports signer.random",
    );
    refused(
        &module("(func $s) (start $s)", "1", 1, "(i64.const 4)"),
        "start function",
    );
    refused(&module("", "1", 2, "(i64.const 4)"), "version 2");
    // more than 16 MiB to begin with
    assert!(matches!(
        Signer::unchecked(&module("", "257", 1, "(i64.const 4)")),
        Err(Error::Module(_))
    ));
    refused(
        &wat::parse_str(r#"(module (memory (export "memory") 1))"#).unwrap(),
        "does not export alloc",
    );
    refused(
        &wat::parse_str(
            r#"(module (func (export "alloc") (param i32) (result i32) (i32.const 0)))"#,
        )
        .unwrap(),
        "no memory",
    );
    // an entry with another signature
    let text = r#"(module
        (memory (export "memory") 1)
        (func (export "alloc") (param i32) (result i32) (i32.const 8))
        (func (export "version") (result i32) (i32.const 1))
        (func (export "public_key") (param i32 i32) (result i32) (i32.const 0))
        (func (export "public_key_of_secret") (param i32 i32) (result i64) (i64.const 5))
        (func (export "sign") (param i32 i32 i32 i32) (result i64) (i64.const 5))
        (func (export "sign_with_secret") (param i32 i32 i32 i32) (result i64) (i64.const 5)))"#;
    assert!(matches!(
        Signer::unchecked(&wat::parse_str(text).unwrap()),
        Err(Error::Module(_))
    ));
    refused(b"(module)", "not a wasm binary");
    refused(b"", "not a wasm binary");
}

#[test]
fn modules_that_are_stopped() {
    let stopped = |sign: &str| {
        let signer = Signer::unchecked(&module("", "1", 1, sign)).unwrap();
        match signer.sign(&[0u8; 64], &[0u8; 32]) {
            Err(Error::Stopped(why)) => why,
            other => panic!("expected to be stopped: {other:?}"),
        }
    };
    // never returns: the work limit
    assert!(stopped("(loop (br 0)) (i64.const 4)").contains("fuel"));
    // a trap
    stopped("(unreachable)");
    // grows past 16 MiB
    stopped("(drop (memory.grow (i32.const 256))) (i64.const 4)");
    // a result outside the memory
    stopped("(i64.const 0x00ffff0000000020)");
    // a result longer than any key or proof
    stopped("(i64.const 0x0000040000020000)");
    // growing inside the limit is allowed
    let signer = Signer::unchecked(&module(
        "",
        "1",
        1,
        "(drop (memory.grow (i32.const 200))) (i64.const 4)",
    ))
    .unwrap();
    assert_eq!(signer.sign(&[0u8; 64], &[0u8; 32]), Err(Error::Refused(4)));
}

#[test]
fn random_is_filled_on_demand() {
    // sign asks for 48 random bytes at 4096 and answers them
    let wasm = module(
        r#"(import "signer" "random" (func $random (param i32 i32)))"#,
        "1",
        1,
        "(call $random (i32.const 4096) (i32.const 48)) (i64.const 0x0000100000000030)",
    );
    let signer = Signer::unchecked(&wasm).unwrap();
    let a = signer.sign(&[0u8; 64], &[0u8; 32]).unwrap();
    let b = signer.sign(&[0u8; 64], &[0u8; 32]).unwrap();
    assert_eq!(a.len(), 48);
    assert_ne!(a, [0u8; 48]);
    assert_ne!(a, b);
    // asked for outside the memory: stopped
    let wasm = module(
        r#"(import "signer" "random" (func $random (param i32 i32)))"#,
        "1",
        1,
        "(call $random (i32.const 65530) (i32.const 48)) (i64.const 4)",
    );
    let signer = Signer::unchecked(&wasm).unwrap();
    assert!(matches!(
        signer.sign(&[0u8; 64], &[0u8; 32]),
        Err(Error::Stopped(_))
    ));
}

/// The module that ships with the tools: `signers/<verify service>/` under
/// the share directory, and only if its vectors are of that service.
#[test]
fn the_shipped_module_is_found_by_its_verify_service() {
    let share = std::env::temp_dir().join(format!("psibase-signer-shipped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&share);
    let directory = share.join("signers").join("verify-384");
    std::fs::create_dir_all(&directory).unwrap();
    assert!(matches!(
        psibase_signer::shipped(&share, "verify-384"),
        Err(Error::Missing(_))
    ));
    std::fs::write(directory.join("signer.wasm"), p384_wasm()).unwrap();
    assert!(matches!(
        psibase_signer::shipped(&share, "verify-384"),
        Err(Error::Missing(_))
    ));
    std::fs::write(directory.join("signer-vectors.json"), VECTORS).unwrap();
    let signer = psibase_signer::shipped(&share, "verify-384").unwrap();
    assert_eq!(signer.public_key_of_secret(&[1u8; 48]).unwrap().len(), 72);
    // the same files under another service's name are not that service's
    let other = share.join("signers").join("verify-r1");
    std::fs::create_dir_all(&other).unwrap();
    for name in ["signer.wasm", "signer-vectors.json"] {
        std::fs::copy(directory.join(name), other.join(name)).unwrap();
    }
    assert!(matches!(
        psibase_signer::shipped(&share, "verify-r1"),
        Err(Error::Vectors(_))
    ));
    std::fs::remove_dir_all(&share).unwrap();
}
