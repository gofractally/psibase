//! `--help` and `--version`: the text the reference `psinode` (0.29.0)
//! prints, recorded by `capture/config_check.py` in
//! `fixtures/psinode-help.txt`. The check compared the two programs'
//! output, exit status and stream; this holds the library to the text.

use psinode_options::options;
use std::path::Path;

#[test]
fn help_is_the_text_of_the_cpp_node() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("psinode-help.txt");
    let cpp = std::fs::read_to_string(path).unwrap();
    assert_eq!(options::help_text(), cpp);
    // Every option of the help, with its default where the help shows one
    let options_listed = cpp.lines().filter(|l| l.starts_with("  -")).count();
    assert_eq!(options_listed, 33);
}

#[test]
fn version() {
    // The number itself is held to the C++ sources by tests/version.rs.
    assert_eq!(
        options::version_text(),
        format!("psinode {}\n", options::VERSION)
    );
}
