//! What builds a C++ part: where its compiler comes from.
//!
//! No compiler is run by these tests, and none is looked for.

use app_build::cpp::{toolchain, TOOLCHAIN_VARIABLE};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text_of(file: &str) -> String {
    fs::read_to_string(tree().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn name(text: &str) -> Option<&OsStr> {
    Some(OsStr::new(text))
}

// ---- where the compiler comes from ------------------------------------------

/// The compiler comes from one named place: the folder the command was
/// given, else the folder the variable names. The variable is the one
/// the tree's own build reads.
#[test]
fn the_toolchain_is_the_one_that_is_named() {
    assert_eq!(TOOLCHAIN_VARIABLE, "WASI_SDK_PREFIX");
    assert!(text_of("wasm/toolchain.cmake")
        .contains("set(CMAKE_CXX_COMPILER ${WASI_SDK_PREFIX}/bin/clang++)"));
    assert!(text_of("CMakeLists.txt").contains("set(WASI_SDK_PREFIX $ENV{WASI_SDK_PREFIX})"));

    assert_eq!(
        toolchain(None, name("/opt/wasi-sdk")).unwrap(),
        Path::new("/opt/wasi-sdk")
    );
    assert_eq!(
        toolchain(name("/given"), None).unwrap(),
        Path::new("/given")
    );
    // Both: the one the command was given.
    assert_eq!(
        toolchain(name("/given"), name("/opt/wasi-sdk")).unwrap(),
        Path::new("/given")
    );
}

/// Named nowhere: the build stops and says so. Nothing is looked for in
/// its place. A name that is empty names nothing, and is not passed over
/// for the other one.
#[test]
fn a_toolchain_that_is_not_named() {
    const SAID: &str = "no toolchain is named: a C++ part is compiled by the clang++ of a WASI \
                        SDK, and nothing says where that SDK is. Name its folder (the one that \
                        holds bin/clang++) in WASI_SDK_PREFIX. No other place is tried";
    assert_eq!(toolchain(None, None).unwrap_err(), SAID);
    assert_eq!(toolchain(None, name("")).unwrap_err(), SAID);
    assert_eq!(
        toolchain(name(""), name("/opt/wasi-sdk")).unwrap_err(),
        SAID
    );
}
