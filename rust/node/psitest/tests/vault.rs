//! `testerVault` (`psitest-chain/src/host.rs`): a chain has no vault until a
//! test asks for one; mode 1 makes it and unlocks it with the tester's
//! fixed secret, mode 2 locks it, and anything else ends the program.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

fn data(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("\\{b:02x}")).collect()
}

/// A program that makes a chain at `path` and asks for each of `modes`.
fn module(path: &Path, modes: &[u32]) -> String {
    module_with(path, modes, false)
}

/// The same, and then a secret `x-test.relay` = "abc" is set.
fn module_with(path: &Path, modes: &[u32], secret: bool) -> String {
    let bytes = path.to_str().unwrap().as_bytes();
    let mut wat = format!(
        r#"(module
  (import "psibase" "openChain" (func $open (param i32 i32 i32 i64 i32) (result i32)))
  (import "psibase" "testerVault" (func $vault (param i32 i32)))
  (import "psibase" "testerVaultSecret" (func $secret (param i32 i32 i32 i32 i32)))
  (data (i32.const 512) "x-test.relayabc")
  (memory (export "memory") 2)
  (data (i32.const 64) "\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00")
  (data (i32.const 1024) "{}")
  (func (export "_start") (local $chain i32)
    (local.set $chain (call $open (i32.const 1024) (i32.const {}) (i32.const 1) (i64.const 66) (i32.const 64)))
"#,
        data(bytes),
        bytes.len()
    );
    for mode in modes {
        wat.push_str(&format!(
            "    (call $vault (local.get $chain) (i32.const {mode}))\n"
        ));
    }
    if secret {
        wat.push_str(
            "    (call $secret (local.get $chain) (i32.const 512) (i32.const 12) (i32.const 524) (i32.const 3))\n",
        );
    }
    wat.push_str("  )\n)\n");
    wat
}

fn psitest(module: &Path) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_psitestr"))
        .arg(module)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env_remove("PSITEST_TIMEOUT")
        .env_remove("PSITEST_DEBUG_MODULE")
        .spawn()
        .expect("psitestr starts");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (child.wait().unwrap().code().unwrap_or(-1), stderr)
}

/// The vault file of the chain at `db`, wherever under it the chain keeps
/// its database.
fn vault_file(db: &Path) -> Option<std::path::PathBuf> {
    [db.join("vault"), db.join("state").join("vault")]
        .into_iter()
        .find(|path| path.exists())
}

#[test]
fn a_chain_has_a_vault_when_a_test_asks_for_one() {
    let scratch = std::env::temp_dir().join(format!("psitest-vault-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let run = |name: &str, modes: &[u32]| {
        let db = scratch.join(name);
        let wat = scratch.join(format!("{name}.wat"));
        std::fs::write(&wat, module(&db, modes)).unwrap();
        let (status, stderr) = psitest(&wat);
        (status, stderr, db)
    };
    // Not asked for: none, as on a node nobody signed in to
    let (status, stderr, db) = run("none", &[]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(vault_file(&db), None);
    // Asked for: made, with the one development admin; asked again and
    // locked and unlocked again, it is the same vault
    let (status, stderr, db) = run("made", &[1, 1, 2, 1]);
    assert_eq!(status, 0, "{stderr}");
    let file =
        vault_file(&db).unwrap_or_else(|| panic!("no vault under {}\n{stderr}", db.display()));
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(text.matches("\"credential\"").count(), 1, "{text}");
    // A typed secret is set in a vault the test unlocked, and in no other
    let secret = |name: &str, modes: &[u32]| {
        let db = scratch.join(name);
        let wat = scratch.join(format!("{name}.wat"));
        std::fs::write(&wat, module_with(&db, modes, true)).unwrap();
        let (status, stderr) = psitest(&wat);
        (status, stderr, db)
    };
    let (status, stderr, db) = secret("secret", &[1]);
    assert_eq!(status, 0, "{stderr}");
    let text = std::fs::read_to_string(vault_file(&db).unwrap()).unwrap();
    assert!(text.contains("\"x-test.relay\""), "{text}");
    assert!(!text.contains("abc\""), "{text}");
    for modes in [&[][..], &[1, 2][..]] {
        let (status, stderr, _) = secret("no-secret", modes);
        assert_ne!(status, 0);
        assert!(
            stderr.contains("testerVaultSecret: a secret is set without a passkey only in a vault unlocked for development"),
            "{stderr}"
        );
        let _ = std::fs::remove_dir_all(scratch.join("no-secret"));
    }
    // Anything else is not a mode
    let (status, stderr, _) = run("wrong", &[3]);
    assert_ne!(status, 0);
    assert!(
        stderr.contains("testerVault: 3 is not a mode (1 unlocks, 2 locks)"),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// A program that makes a temporary chain, unlocks its vault and destroys
/// it, `rounds` times, and then sets a secret on one more new chain
/// without asking for its vault.
fn chain_after_chains(rounds: u32, fork: bool) -> String {
    let mut wat = String::from(
        r#"(module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "destroyChain" (func $destroy (param i32)))
  (import "psibase" "cloneChain" (func $clone (param i32) (result i32)))
  (import "psibase" "testerVault" (func $vault (param i32 i32)))
  (import "psibase" "testerVaultSecret" (func $secret (param i32 i32 i32 i32 i32)))
  (data (i32.const 512) "x-test.relayabc")
  (memory (export "memory") 2)
  (func $new (result i32)
    (call $create (i64.const 134217728) (i64.const 134217728) (i64.const 134217728) (i64.const 134217728)))
  (func (export "_start") (local $chain i32)
"#,
    );
    for _ in 0..rounds {
        wat.push_str(
            "    (local.set $chain (call $new))\n    (call $vault (local.get $chain) (i32.const 1))\n    (call $destroy (local.get $chain))\n",
        );
    }
    wat.push_str(
        if fork {
            // (the way of `psibase::Chain::new`: every chain a fork of one)
            "    (local.set $chain (call $new))\n    (call $vault (call $clone (local.get $chain)) (i32.const 1))\n    (call $vault (call $clone (local.get $chain)) (i32.const 1))\n    (local.set $chain (call $clone (local.get $chain)))\n    (call $secret (local.get $chain) (i32.const 512) (i32.const 12) (i32.const 524) (i32.const 3))\n  )\n)\n"
        } else {
            "    (local.set $chain (call $new))\n    (call $secret (local.get $chain) (i32.const 512) (i32.const 12) (i32.const 524) (i32.const 3))\n  )\n)\n"
        },
    );
    wat
}

/// A chain made after another one was unlocked and destroyed is a new
/// chain: it has no vault, whatever directory it was given (a temporary
/// chain may get the path of one that is gone).
#[test]
fn a_new_chain_does_not_have_the_vault_of_a_chain_that_is_gone() {
    let scratch = std::env::temp_dir().join(format!("psitest-vault-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    // (and a fork of a chain is a chain of its own: the forks before it
    // that were unlocked are other nodes)
    for (name, rounds, fork) in [("gone.wat", 3, false), ("forks.wat", 0, true)] {
        let wat = scratch.join(name);
        std::fs::write(&wat, chain_after_chains(rounds, fork)).unwrap();
        let (status, stderr) = psitest(&wat);
        assert_ne!(status, 0, "{name}: {stderr}");
        assert!(
            stderr.contains("testerVaultSecret: a secret is set without a passkey only in a vault unlocked for development"),
            "{name}: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&scratch);
}
