//! The corpus of `capture/config_check.py` replayed without a node.
//!
//! `fixtures/config-corpus.json` records, for every command line and config
//! file of the corpus, what the reference `psinode` (0.29.0) did with it:
//! whether it took the options, the message when it did not, and the host
//! configuration it published when it did. And for every change of the
//! host configuration and every key added: the config file it started
//! from and the file the C++ node wrote.
//!
//! The check itself compared the `psinode-rs` binary with a running C++
//! node. These tests hold the library to the same record.

use psinode_options::config::{add_keys, CombinedConfig};
use psinode_options::options::{self, Environment, Outcome};
use std::path::{Path, PathBuf};

fn fixture() -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("config-corpus.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "psinode-rs-prover-corpus-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The directory as the system names it (/private/var/... on macOS)
        Scratch(std::fs::canonicalize(dir).unwrap())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// What `psinode-rs` would do with an entry: `Ok` (the host configuration)
/// or `Err` (the message)
fn run(
    argv: &[String],
    env: &Environment,
    vm_engine: Option<&str>,
    debug: Option<&str>,
) -> Result<serde_json::Value, String> {
    match options::parse(argv, env) {
        Outcome::Run(options) => {
            let startup =
                psinode_options::startup::prepare(&options, &env.current_dir, vm_engine, debug)?;
            let text = psio::json::encode::<psio::json::IJson, _>(&startup.config.host.to_json());
            Ok(serde_json::from_str(&text).unwrap())
        }
        Outcome::Help => Err("<help>".into()),
        Outcome::Version => Err("<version>".into()),
        Outcome::Error(message) => Err(message),
    }
}

#[test]
fn the_corpus_as_the_cpp_node_took_it() {
    let fixture = fixture();
    let scratch = Scratch::new("entries");
    // The installation: only its config template matters.
    let prefix = scratch.0.join("prefix");
    std::fs::create_dir_all(prefix.join("share/psibase")).unwrap();
    std::fs::write(
        prefix.join("share/psibase/config.in"),
        fixture["template"].as_str().unwrap(),
    )
    .unwrap();
    // The check wrote the two installations' paths as these.
    std::env::set_var("PSIBASE_DATADIR", "<DATADIR>");
    std::env::set_var("PREFIX", "<PREFIX>");

    let (mut accepted, mut refused, mut same_message, mut other_message, mut hosts) =
        (0, 0, 0, 0, 0);
    for (n, entry) in fixture["entries"].as_array().unwrap().iter().enumerate() {
        let name = entry["name"].as_str().unwrap();
        let cwd = scratch.0.join(format!("e{n}"));
        std::fs::create_dir_all(cwd.join("db")).unwrap();
        let cwd_text = cwd.to_str().unwrap();
        for (path, content) in entry["files"].as_object().unwrap() {
            let full = cwd.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            let bytes = match content.get("hex") {
                Some(hex) => unhex(hex.as_str().unwrap()),
                None => content["text"]
                    .as_str()
                    .unwrap()
                    .replace("@CWD@", cwd_text)
                    .into_bytes(),
            };
            std::fs::write(full, bytes).unwrap();
        }
        let argv: Vec<String> = entry["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().replace("<CWD>", cwd_text))
            .collect();
        let vars = entry["env"].as_object().unwrap();
        let var = |name: &str| vars.get(name).and_then(|v| v.as_str());
        for (key, value) in vars {
            if !key.starts_with("PSIBASE_") {
                std::env::set_var(key, value.as_str().unwrap());
            }
        }
        let env = Environment {
            current_dir: cwd.clone(),
            prefix: prefix.clone(),
            passphrase: var("PSIBASE_PASSPHRASE").map(String::from),
        };
        let ours = run(
            &argv,
            &env,
            var("PSIBASE_VM_ENGINE"),
            var("PSIBASE_DEBUG_SERVICES"),
        );
        for key in vars.keys() {
            if !key.starts_with("PSIBASE_") {
                std::env::remove_var(key);
            }
        }

        let cpp = &entry["cpp"];
        match cpp["outcome"].as_str().unwrap() {
            "accept" => {
                let host = ours.unwrap_or_else(|e| panic!("{name}: the C++ took it; here: {e}"));
                accepted += 1;
                if !cpp["host"].is_null() {
                    let text = serde_json::to_string(&host)
                        .unwrap()
                        .replace(cwd_text, "<CWD>");
                    let host: serde_json::Value = serde_json::from_str(&text).unwrap();
                    assert_eq!(host, cpp["host"], "{name}: the host configuration");
                    hosts += 1;
                }
            }
            "reject" => {
                let message = match ours {
                    Err(message) => message.replace(cwd_text, "<CWD>"),
                    Ok(_) => panic!(
                        "{name}: the C++ refused it ({}); here it is taken",
                        cpp["message"]
                    ),
                };
                refused += 1;
                if message == "<help>" {
                    continue;
                }
                if cpp["message_differs"].is_null() {
                    // (the check recorded the message without white space at its ends)
                    assert_eq!(
                        message.trim(),
                        cpp["message"].as_str().unwrap(),
                        "{name}: the message"
                    );
                    same_message += 1;
                } else {
                    other_message += 1;
                }
            }
            other => panic!("{name}: {other}"),
        }
    }
    println!(
        "{accepted} taken by both ({hosts} host configurations equal), {refused} refused by both \
         ({same_message} with the same message, {other_message} with a text of a library the port does not use)"
    );
    assert!(accepted >= 150 && refused >= 100);
}

#[test]
fn config_files_as_the_cpp_node_rewrote_them() {
    let fixture = fixture();
    let scratch = Scratch::new("rewrites");
    std::env::set_var("PSIBASE_DATADIR", "<DATADIR>");
    std::env::set_var("PREFIX", "<PREFIX>");
    let (mut identical, mut refused, mut keys) = (0, 0, 0);
    for (n, entry) in fixture["rewrites"].as_array().unwrap().iter().enumerate() {
        let name = entry["name"].as_str().unwrap();
        let cwd = scratch.0.join(format!("r{n}"));
        let root = cwd.join("db");
        std::fs::create_dir_all(&root).unwrap();
        let cwd_text = cwd.to_str().unwrap();
        let original = entry["original"]
            .as_str()
            .unwrap()
            .replace("<CWD>", cwd_text);
        if entry["cpp"].get("refused").is_some() {
            let document = serde_json::to_string(&entry["document"])
                .unwrap()
                .replace("<CWD>", cwd_text);
            assert!(
                CombinedConfig::parse(&document, &root).is_err(),
                "{name}: the C++ node refused this document"
            );
            refused += 1;
            continue;
        }
        let expected = entry["cpp"]["rewritten"]
            .as_str()
            .unwrap()
            .replace("<CWD>", cwd_text);
        let ours = if let Some(key_lines) = entry.get("keys") {
            // The keys the node held: those of its config file
            std::fs::write(root.join("config"), &original).unwrap();
            let env = Environment {
                current_dir: cwd.clone(),
                prefix: cwd.join("no-installation"),
                passphrase: None,
            };
            let Outcome::Run(options) = options::parse(&["db".to_string()], &env) else {
                panic!("{name}: the original config file is not read");
            };
            let lines: Vec<String> = key_lines
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k.as_str().unwrap().to_string())
                .collect();
            let (rewritten, added) = add_keys(original.as_bytes(), &options.keys, &lines).unwrap();
            assert_eq!(added.len(), lines.len());
            keys += 1;
            rewritten
        } else {
            let document = serde_json::to_string(&entry["document"])
                .unwrap()
                .replace("<CWD>", cwd_text);
            let config =
                CombinedConfig::parse(&document, &root).unwrap_or_else(|e| panic!("{name}: {e}"));
            config.rewrite_config_file(original.as_bytes()).unwrap()
        };
        assert!(
            ours == expected.as_bytes(),
            "{name}\n--- the C++ node wrote\n{expected}\n--- here\n{}",
            String::from_utf8_lossy(&ours)
        );
        identical += 1;
    }
    println!("{identical} rewritten files identical ({keys} of them for added keys); {refused} documents refused by both");
    assert!(identical >= 40);
}
