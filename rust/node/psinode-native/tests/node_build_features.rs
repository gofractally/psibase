//! WHAT A BUILD OF THE NODE HAS OF THIS CRATE'S FEATURES: none.
//!
//! The crate's features are each for something a node must not hold (its
//! manifest says what each is for). One of them, `testing`, is for this
//! crate's own tests: the doors by which a test PLANTS a run in what the
//! process remembers of claims' pre-checks, or empties it
//! (`claim_memory::remember` and `forget`, `block_context::remember_claim_run`
//! and `forget_claim_runs`; doc/consensus/claims-build.md, 4.5). A node
//! remembers a run only by making it, and nothing else may put one there:
//! a remembered run is priced in place of a run at a block.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// THE NODE IS BUILT WITHOUT THIS CRATE'S FEATURE `testing`, AND WITH NONE
/// OF ITS FEATURES. Two things are checked. The crate has the feature
/// (behind it are the doors named above: a crate of the node that used
/// one would not compile). And no crate of the node's workspace turns a
/// feature of this crate on in a build of its own: `cargo tree` over the
/// normal and build dependencies of every member, as a build of the
/// node's programs resolves them. This crate's own tests are the only
/// users of `testing` (the crate is a dev-dependency of itself with it),
/// and they are in no such build.
///
/// WOULD FAIL IF a crate of the node's workspace named the feature in its
/// dependency on this crate, or turned it on by a feature of its own that
/// is on by default.
#[test]
fn no_build_of_the_node_has_this_crates_test_doors() {
    let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    let features: Vec<&str> = manifest
        .lines()
        .skip_while(|line| line.trim() != "[features]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
        .collect();
    assert!(
        features.contains(&"testing"),
        "the crate's features: {features:?}"
    );

    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["tree", "--offline", "--locked", "--workspace"])
        .args(["-e", "normal,build", "--prefix", "none"])
        .args(["-f", "{p} [{f}]"])
        .arg("--manifest-path")
        .arg(crate_dir().join("../Cargo.toml"))
        .output()
        .expect("cargo tree could not be started");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "cargo tree failed:\n{}{}",
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    // A line of this crate: `psinode-native v0.29.0 (<path>) [<features>]`,
    // with ` (*)` after it where the crate was listed before.
    let mut lines = 0;
    let mut seen = BTreeSet::new();
    for line in stdout
        .lines()
        .filter(|line| line.starts_with("psinode-native v"))
    {
        lines += 1;
        let (_, rest) = line.rsplit_once('[').unwrap_or_else(|| panic!("{line}"));
        let (list, _) = rest.split_once(']').unwrap_or_else(|| panic!("{line}"));
        for feature in list.split(',').filter(|feature| !feature.is_empty()) {
            seen.insert(feature.to_string());
        }
    }
    assert!(lines > 0, "the crate is in the node's builds:\n{stdout}");
    assert_eq!(
        seen.into_iter().collect::<Vec<_>>(),
        Vec::<String>::new(),
        "the features of psinode-native in the builds of the node's workspace"
    );
}
