//! The binary `psinode-rs` against what the C++ `psinode` (0.29.0) did
//! with the same command lines and config files, from the record of
//! `psinode-options/capture/config_check.py` (`psinode-options/fixtures`).
//! `psinode-options`' own tests hold the library to that record; these
//! hold the node's binary to it, and show what the binary does with the
//! options when it starts.
//!
//! Nothing here needs a C++ node, a peer or a capture.

#[path = "common/spawn.rs"]
mod spawn;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../psinode-options/fixtures")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "psinode-rs-integ-cli-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The directory as the system names it (/private/var/... on macOS)
        Scratch(std::fs::canonicalize(dir).unwrap())
    }

    /// An installation: the binary in `bin`, so that `share/psibase` beside
    /// it is where it looks for the config template, as `psinode` does.
    fn install(&self, template: Option<&str>) -> PathBuf {
        let prefix = self.0.join("prefix");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        std::fs::create_dir_all(prefix.join("share/psibase")).unwrap();
        if let Some(template) = template {
            std::fs::write(prefix.join("share/psibase/config.in"), template).unwrap();
        }
        let binary = prefix.join("bin/psinode-rs");
        std::fs::copy(env!("CARGO_BIN_EXE_psinode-rs"), &binary).unwrap();
        binary
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs a command to its end, killing it after `limit`.
fn finish(mut command: Command, limit: Duration) -> (Option<i32>, String, String) {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn::spawn(&mut command);
    let started = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn help_and_version_are_the_cpp_nodes() {
    let cpp = std::fs::read_to_string(fixtures().join("psinode-help.txt")).unwrap();
    for flag in ["--help", "-h"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_psinode-rs"));
        command.arg(flag).env_remove("PSINODE_RS_HELP");
        let (code, stdout, stderr) = finish(command, Duration::from_secs(20));
        // The same bytes, on standard error, with exit status 1
        assert_eq!(stderr, cpp, "{flag}");
        assert_eq!(stdout, "");
        assert_eq!(code, Some(1));
    }
    // The options of psinode-rs only are shown on request, after the C++ text
    let mut command = Command::new(env!("CARGO_BIN_EXE_psinode-rs"));
    command.arg("--help").env("PSINODE_RS_HELP", "1");
    let (code, _, stderr) = finish(command, Duration::from_secs(20));
    assert_eq!(code, Some(1));
    let rest = stderr
        .strip_prefix(cpp.as_str())
        .expect("the C++ help first");
    for option in [
        "--status-interval",
        "--dump-state",
        "--dump-dbs",
        "--artifacts",
        "--reconnect-seconds",
        "--stop-at-block",
        "--delta-sync-from",
        "--trusted-head",
        "--trusted-genesis",
        "--delta-sync-threshold",
        "--delta-sync-host",
        "--block-proofs",
        "--block-log-compression",
        "--block-compression",
    ] {
        assert!(rest.contains(option), "{option}");
    }
    // ... and the thread options of plan T32 (deliberately not in the C++
    // text above: `doc/rust-node-review-notes.md` lists each)
    for option in psinode_options::options::THREAD_OPTIONS {
        assert!(rest.contains(&format!("--{option} ")), "{option}");
    }
    assert_eq!(
        rest.lines().filter(|l| l.starts_with("  --")).count(),
        14 + 8
    );

    let mut command = Command::new(env!("CARGO_BIN_EXE_psinode-rs"));
    command.arg("-V");
    let (code, stdout, stderr) = finish(command, Duration::from_secs(20));
    // The number is held to the C++ sources by psinode-options/tests/version.rs.
    let version = format!("psinode {}\n", psinode_options::options::VERSION);
    assert_eq!(
        (code, stdout.as_str(), stderr.as_str()),
        (Some(1), "", version.as_str())
    );
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Every command line and config file of the corpus through the binary:
/// taken or refused as the C++ node did, with its message, and with the
/// host configuration it published.
#[test]
fn the_corpus_through_the_binary() {
    let fixture: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixtures().join("config-corpus.json")).unwrap())
            .unwrap();
    let scratch = Scratch::new("corpus");
    let binary = scratch.install(Some(fixture["template"].as_str().unwrap()));
    let prefix = scratch.0.join("prefix");
    let prefix_text = prefix.to_str().unwrap();
    let datadir = prefix.join("share/psibase");
    let datadir_text = datadir.to_str().unwrap();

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
        let mut command = Command::new(&binary);
        command
            .current_dir(&cwd)
            .env("PSINODE_RS_PRINT_CONFIG", "1");
        for name in [
            "PSIBASE_PASSPHRASE",
            "PSIBASE_VM_ENGINE",
            "PSIBASE_DEBUG_SERVICES",
            "PSINODE_RS_HELP",
        ] {
            command.env_remove(name);
        }
        for arg in entry["argv"].as_array().unwrap() {
            command.arg(arg.as_str().unwrap().replace("<CWD>", cwd_text));
        }
        for (key, value) in entry["env"].as_object().unwrap() {
            command.env(key, value.as_str().unwrap());
        }
        let (code, stdout, stderr) = finish(command, Duration::from_secs(20));
        // The check wrote the two installations' paths as these.
        let normal = |text: &str| {
            text.replace(cwd_text, "<CWD>")
                .replace(datadir_text, "<DATADIR>")
                .replace(prefix_text, "<PREFIX>")
        };
        let cpp = &entry["cpp"];
        match cpp["outcome"].as_str().unwrap() {
            "accept" => {
                assert_eq!(code, Some(0), "{name}: the C++ took it; here: {stderr}");
                accepted += 1;
                if !cpp["host"].is_null() {
                    let ours: serde_json::Value = serde_json::from_str(&normal(&stdout)).unwrap();
                    assert_eq!(
                        ours["config"]["host"], cpp["host"],
                        "{name}: the host configuration"
                    );
                    hosts += 1;
                }
            }
            "reject" => {
                assert_eq!(
                    code,
                    Some(1),
                    "{name}: the C++ refused it ({}); here: {stdout}",
                    cpp["message"]
                );
                assert_eq!(stdout, "", "{name}");
                refused += 1;
                if stderr.starts_with("USAGE: psinode database [OPTIONS]") {
                    continue;
                }
                if cpp["message_differs"].is_null() {
                    assert_eq!(
                        normal(&stderr).trim(),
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
        "psinode-rs: {accepted} taken as by the C++ node ({hosts} host configurations equal), {refused} refused as by it \
         ({same_message} with the same message, {other_message} with a text of a library the port does not use)"
    );
    assert_eq!(accepted + refused, 301);
    assert!(accepted >= 150 && refused >= 100);
}

/// A node started the C++ way on an empty directory: the config file is
/// made from the installation's template, the loggers of the file write
/// the C++ line format, every option without a subsystem is named in the
/// log, the store is created; SIGTERM stops it with status 0. Started
/// again, it reads the config file it has.
#[test]
fn a_node_started_on_the_stock_config() {
    let template = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../programs/psinode/config.in"),
    )
    .unwrap();
    // The stock file, with a second logger that writes to a file what the
    // console logger writes to standard error.
    let format = template.lines().find(|l| l.starts_with("format")).unwrap();
    let template = format!("{template}\n[logger.file]\ntype = file\nfilename = node.log\nfilter = Severity >= info\n{format}\n");
    let scratch = Scratch::new("start");
    let binary = scratch.install(Some(&template));
    let db = scratch.0.join("db");

    let start = |extra: &[&str]| {
        let mut command = Command::new(&binary);
        command
            .current_dir(&scratch.0)
            .arg("db")
            .args(extra)
            .env_remove("PSINODE_RS_PRINT_CONFIG")
            // (the installation is the one this test made, whatever the
            // environment of the run names)
            .env_remove("PSINODE_RS_PREFIX")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        spawn::spawn(&mut command)
    };
    // (A failed wait leaves the child to end by itself: it is given a
    // block to stop at.)
    let wait_for = |what: &str, done: &dyn Fn() -> bool| {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(60), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let log = || std::fs::read_to_string(db.join("node.log")).unwrap_or_default();

    let mut child = start(&[
        "--insecure-test-mode",
        "--peer",
        "db/no-such-socket",
        "--reconnect-seconds",
        "1",
    ]);
    wait_for("the node to start", &|| {
        log().contains("Could not open p2p connection")
    });
    // Stop: SIGTERM, within 5 s, status 0
    let stopping = Instant::now();
    assert!(Command::new("kill")
        .arg("-TERM")
        .arg(child.id().to_string())
        .status()
        .unwrap()
        .success());
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("the node did not stop on SIGTERM");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(stopping.elapsed() < Duration::from_secs(5));
    assert_eq!(status.code(), Some(0));
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);

    // The config file is the template (C++: "If the server's config file
    // doesn't exist yet, create it")
    assert_eq!(
        std::fs::read_to_string(db.join("config")).unwrap(),
        template
    );
    // The store is where the C++ node has it
    assert!(db.join("state").is_dir());

    // The file logger and the console logger wrote the same lines, in the
    // C++ form: [time] [severity]: message
    let text = log();
    assert_eq!(text, stderr);
    let lines: Vec<&str> = text.lines().collect();
    for line in &lines {
        let rest = line.strip_prefix('[').unwrap_or_else(|| panic!("{line}"));
        let (time, rest) = rest.split_once("] [").unwrap_or_else(|| panic!("{line}"));
        assert!(
            time.len() >= 20 && time.as_bytes()[4] == b'-' && time.as_bytes()[10] == b'T',
            "{line}"
        );
        let (severity, _) = rest.split_once("]: ").unwrap_or_else(|| panic!("{line}"));
        assert!(
            ["info", "notice", "warning", "error", "critical"].contains(&severity),
            "{line}"
        );
    }
    let has = |needle: &str| lines.iter().any(|l| l.ends_with(needle));
    // Every option of the stock file that has no subsystem yet, by name
    for option in [
        "listen = https://127.0.0.1:8443 (no HTTP server: the installation has no share/psibase/packages; a unix socket serves GET /native/admin/status)",
        "mount",
        "http-timeout",
        "service-threads",
        "host = psibase.localhost (no HTTP server: no virtual hosts)",
    ] {
        assert!(has(&format!("[warning]: not implemented in psinode-rs yet: {option}")), "{option}\n{text}");
    }
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("not implemented in psinode-rs yet"))
            .count(),
        5,
        "{text}"
    );
    // What the C++ node says about its store
    assert!(has("[info]: Storage engine=psitri.big sync=none read-cache=false pinned-cache-MiB=0 cache-policy=disabled (performance qualification pending)"), "{text}");
    assert!(lines.iter().any(|l| l.contains("[info]: Storage size ")));
    // The block id is the C++ BlockId attribute: after the text
    let head = lines
        .iter()
        .find(|l| l.contains("Read head block"))
        .unwrap();
    let id = head.rsplit(' ').next().unwrap();
    assert!(
        id.len() == 64
            && id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c)),
        "{head}"
    );
    assert!(has("[info]: Shutdown"), "{text}");
    assert!(!text.contains("recover"), "{text}");

    // Again, on the directory it made, now with a unix socket: the
    // command line's --listen hides the file's, as in the C++, so the TCP
    // listener is not named this time; the status endpoint answers; the
    // socket is removed when the node stops.
    std::fs::write(db.join("node.log"), "").unwrap();
    let mut child = start(&[
        "-l",
        "db/sock",
        "--status-interval",
        "1",
        "--stop-at-block",
        "1",
    ]);
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0));
    let text = log();
    assert!(!text.contains("yet: listen"), "{text}");
    assert!(text.contains("yet: mount"), "{text}");
    assert!(
        !db.join("sock").exists(),
        "the socket is removed when the node stops"
    );

    // A service option x-admin does not know stops the node as it stops
    // the C++ node.
    std::fs::write(db.join("node.log"), "").unwrap();
    let child = start(&["--no-such-option"]);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        log()
            .lines()
            .any(|l| l.ends_with(": Unknown option: --no-such-option")),
        "{}",
        log()
    );
}
