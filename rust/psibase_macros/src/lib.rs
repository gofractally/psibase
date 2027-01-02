pub use psibase_macros_derive::*;

/// A word that changes whenever a source file of the macro libraries
/// changes (`build.rs`).
///
/// A crate that uses these macros names this crate or `psibase` on its
/// compiler line, and never the macro library itself. This value is what
/// makes the bytes of both follow the macros, so that a compile cache
/// keyed by those bytes (sccache) does not hand a crate the result it
/// expanded with other macros. Nothing reads it at run time.
pub const MACRO_SOURCES: &str = env!("PSIBASE_MACRO_SOURCES");
