//! What builds a C++ part.
//!
//! So far: where the compiler comes from ([`toolchain`]). Nothing is run
//! here.

use std::ffi::OsStr;
use std::path::PathBuf;

/// The variable that names the toolchain's folder. It is the one the
/// tree's own build reads (`CMakeLists.txt`, `set(WASI_SDK_PREFIX
/// $ENV{WASI_SDK_PREFIX})`; `wasm/toolchain.cmake` takes the compilers
/// from `${WASI_SDK_PREFIX}/bin`).
pub const TOOLCHAIN_VARIABLE: &str = "WASI_SDK_PREFIX";

/// The toolchain's folder, which is NAMED and never looked for: the one
/// the command was given (`given`), else the one [`TOOLCHAIN_VARIABLE`]
/// names (`variable`, as the environment has it). Where neither names
/// one the build stops: no usual place is tried, no other variable is
/// read, and nothing on the machine is searched. A name that is empty
/// names nothing, and is not passed over for the other one.
///
/// Whether the folder holds a toolchain is not looked at here: the first
/// program that is run from it says so.
pub fn toolchain(given: Option<&OsStr>, variable: Option<&OsStr>) -> Result<PathBuf, String> {
    match given.or(variable) {
        Some(folder) if !folder.is_empty() => Ok(PathBuf::from(folder)),
        _ => Err(format!(
            "no toolchain is named: a C++ part is compiled by the clang++ of a WASI SDK, and \
             nothing says where that SDK is. Name its folder (the one that holds bin/clang++) \
             in {TOOLCHAIN_VARIABLE}. No other place is tried"
        )),
    }
}
