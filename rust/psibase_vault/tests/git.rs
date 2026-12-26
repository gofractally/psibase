//! Native Git and OpenSSH independently check the exact Vault output.
use psibase_vault::{git::Input, method, Reply, Request, Vault};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn vault_for(secret: &[u8; 32], chain: [u8; 32]) -> Vault {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let mut vault = Vault::new();
    let id = psibase_vault::sealing::number_of("alice");
    let text = format!(
        r#"{{"chain":"{}","account":"{id}","secret":"{}"}}"#,
        hex(&chain),
        hex(secret)
    );
    let held = vault.handle(&Request {
        method: method::ROOTS_HOLD.into(),
        name: "alice".into(),
        text,
        ..Request::default()
    });
    assert!(held.error.is_none());
    vault
}
fn call(vault: &mut Vault, method: &str, input: &Input) -> Reply {
    vault.handle(&Request {
        method: method.into(),
        name: "alice".into(),
        bytes: psio::to_pssz(input),
        ..Request::default()
    })
}
fn success(vault: &mut Vault, method: &str, input: &Input) -> String {
    let reply = call(vault, method, input);
    assert_eq!(reply.error, None);
    assert!(reply.file.is_empty() && reply.bytes.is_empty());
    reply.text
}
fn refused(vault: &mut Vault, method: &str, input: &Input) {
    let reply = call(vault, method, input);
    assert!(
        reply.error.is_some()
            && reply.text.is_empty()
            && reply.file.is_empty()
            && reply.bytes.is_empty()
    );
}

#[test]
fn git_context_and_wire_vectors() {
    let mut input = Input {
        chain: [0xc4; 32],
        ..Default::default()
    };
    let mut vault = vault_for(&[42; 32], input.chain);
    input.expected = success(&mut vault, method::GIT_PUBLIC_KEY, &input);
    input.repository = "example/test".to_string();
    input.payload=format!("tree {}\nauthor Test <test@example.org> 100 +0000\ncommitter Test <test@example.org> 100 +0000\n\nA commit.\n","a".repeat(40)).into_bytes();
    let signed = success(&mut vault, method::GIT_SIGN_COMMIT, &input);
    assert_eq!(success(&mut vault, method::GIT_SIGN_COMMIT, &input), signed);
    refused(&mut vault, method::GIT_SIGN_TAG, &input);
    refused(&mut vault, method::GIT_PUBLIC_KEY, &input);
    let valid = input.payload.clone();
    for bad in [
        vec![1; 32],
        b"tree bogus\n\nnot a commit\n".to_vec(),
        [valid.as_slice(), b"-----BEGIN SSH SIGNATURE-----\n"].concat(),
        [valid.as_slice(), b"\x1b\n"].concat(),
    ] {
        input.payload = bad;
        refused(&mut vault, method::GIT_SIGN_COMMIT, &input);
    }
    input.payload = valid;
    input.chain[0] ^= 1;
    refused(&mut vault, method::GIT_SIGN_COMMIT, &input);
    input.chain[0] ^= 1;
    refused(
        &mut vault_for(&[43; 32], input.chain),
        method::GIT_SIGN_COMMIT,
        &input,
    );
    input.expected.push('x');
    refused(&mut vault, method::GIT_SIGN_COMMIT, &input);
    input.expected.pop();
    vault.handle(&Request {
        method: method::LOCK.into(),
        ..Default::default()
    });
    refused(&mut vault, method::GIT_SIGN_COMMIT, &input);
    // Compared with the independent implementation in Vault's browser.
    assert_eq!(input.expected,"ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEE0PkcGEQicNEtgkZFel81alFHeQUjPnI4DF61q/53gL4DbZBEd+fdEwrY35MlGYgc2+Jp4F3H9KskHUWxwuU0=");
    assert_eq!(signed,"-----BEGIN SSH SIGNATURE-----\nU1NIU0lHAAAAAQAAAGgAAAATZWNkc2Etc2hhMi1uaXN0cDI1NgAAAAhuaXN0cDI1NgAAAE\nEEQTQ+RwYRCJw0S2CRkV6XzVqUUd5BSM+cjgMXrWr/neAvgNtkER3590TCtjfkyUZiBzb4\nmngXcf0qyQdRbHC5TQAAAANnaXQAAAAAAAAABnNoYTUxMgAAAGQAAAATZWNkc2Etc2hhMi\n1uaXN0cDI1NgAAAEkAAAAhAJJCD7ODQARaWzGBY7WcnVb+NbdKWd4Ln+e66b4zCSc1AAAA\nIGFJgfjrOeRv6GgYIaA9bvRIk7mQzLYy5mpomWGHpPo+\n-----END SSH SIGNATURE-----\n");
}

#[cfg(unix)]
#[test]
fn stock_git_accepts_commit_and_tag() {
    let base = std::env::temp_dir().join(format!("git-vault-test-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let repo = base.join("repo");
    std::fs::create_dir(&repo).unwrap();
    let run = |args: &[&str], stdin: &str| {
        let mut child = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    run(&["init", "-q", "-b", "vault-interop"], "");
    let mut secret = [0; 32];
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut secret)
        .unwrap();
    let mut input = Input {
        chain: [0xc4; 32],
        ..Default::default()
    };
    let mut vault = vault_for(&secret, input.chain);
    secret.fill(0);
    input.expected = success(&mut vault, method::GIT_PUBLIC_KEY, &input);
    input.repository = "vault-interop".into();
    std::fs::write(base.join("signing.pub"), format!("{}\n", input.expected)).unwrap();
    let allowed = base.join("allowed_signers");
    std::fs::write(
        &allowed,
        format!("vault namespaces=\"git\" {}\n", input.expected),
    )
    .unwrap();
    run(
        &[
            "config",
            "gpg.ssh.allowedSignersFile",
            allowed.to_str().unwrap(),
        ],
        "",
    );
    run(&["config", "gpg.format", "ssh"], "");
    std::fs::write(repo.join("README.md"),"# Git signing interoperability\n\nThis temporary project checks that a Vault signed Git commit and annotated tag can be verified with standard Git and OpenSSH tooling. It contains no application data.\n").unwrap();
    run(&["add", "README.md"], "");
    let tree = run(&["write-tree"], "");
    let author = "Fixture <test@example.org>";
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let who = format!("{author} {now} +0000");
    let header = format!("tree {tree}\nauthor {who}\ncommitter {who}\n");
    let message = "Verify Vault signatures with stock Git\n";
    input.payload = format!("{header}\n{message}").into_bytes();
    let armor = success(&mut vault, method::GIT_SIGN_COMMIT, &input);
    let raw = format!(
        "{header}gpgsig {}\n\n{message}",
        armor.trim_end().replace('\n', "\n ")
    );
    let commit = run(&["hash-object", "-t", "commit", "-w", "--stdin"], &raw);
    run(&["update-ref", "refs/heads/vault-interop", &commit], "");
    run(&["verify-commit", &commit], "");
    let tag = format!(
        "object {commit}\ntype commit\ntag vault-test\ntagger {who}\n\nVault tag verification\n"
    );
    input.payload = tag.as_bytes().to_vec();
    let signature = success(&mut vault, method::GIT_SIGN_TAG, &input);
    vault.handle(&Request {
        method: method::LOCK.into(),
        ..Default::default()
    });
    refused(&mut vault, method::GIT_SIGN_TAG, &input);
    let oid = run(
        &["hash-object", "-t", "tag", "-w", "--stdin"],
        &(tag + &signature),
    );
    run(&["update-ref", "refs/tags/vault-test", &oid], "");
    run(&["verify-tag", "vault-test"], "");
    std::fs::remove_dir_all(base).unwrap();
}
