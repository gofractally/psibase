//! The version: `options::VERSION` against the two places the C++ build
//! takes it from, read from this checkout. A version bump on the C++ side
//! that leaves the Rust constant behind fails here.
//!
//! * `libraries/psibase/common/include/psibase/version.hpp`: the
//!   `PSIBASE_VERSION_MAJOR`, `_MINOR` and `_PATCH` the C++ `psinodec`
//!   prints for `--version` and sends as its host version;
//! * the top-level `CMakeLists.txt`: `set(PSIBASE_VERSION <major>.<minor>)`,
//!   the version of the packages (`${PSIBASE_VERSION}.0`).

use psinode_options::options;
use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(relative: &str) -> String {
    let path = repository().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The value of `#define <name> <value>` in the header.
fn define(header: &str, name: &str) -> String {
    header
        .lines()
        .find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("#define") && words.next() == Some(name)).then(|| words.next())?
        })
        .unwrap_or_else(|| panic!("version.hpp does not define {name}"))
        .to_string()
}

#[test]
fn the_constant_is_the_version_of_the_cpp_node() {
    let header = read("libraries/psibase/common/include/psibase/version.hpp");
    let cpp = format!(
        "{}.{}.{}",
        define(&header, "PSIBASE_VERSION_MAJOR"),
        define(&header, "PSIBASE_VERSION_MINOR"),
        define(&header, "PSIBASE_VERSION_PATCH")
    );
    assert_eq!(
        options::VERSION,
        cpp,
        "psinode-options VERSION against psibase/version.hpp"
    );
}

#[test]
fn the_constant_is_the_version_of_the_cmake_project() {
    let cmake = read("CMakeLists.txt");
    let versions: Vec<&str> = cmake
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("set(PSIBASE_VERSION ")?
                .strip_suffix(')')
        })
        .collect();
    assert_eq!(
        versions.len(),
        1,
        "set(PSIBASE_VERSION ...) in the top-level CMakeLists.txt: {versions:?}"
    );
    // The packages are versioned `${PSIBASE_VERSION}.0`.
    assert_eq!(
        options::VERSION,
        format!("{}.0", versions[0]),
        "psinode-options VERSION against PSIBASE_VERSION of the top-level CMakeLists.txt"
    );
}
