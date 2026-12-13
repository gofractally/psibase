//! Random bytes, from the host.
//!
//! A module built for WASI has them from `random_get`, which every host of
//! client plugins gives (a browser: `crypto.getRandomValues`,
//! `Supervisor/ui/src/host/wasm-module.ts`; the terminal clients: the
//! system's generator). Nothing here stretches anything or makes its own generator.

use psibase_client_plugin::{Error, Result};

#[cfg(target_os = "wasi")]
pub fn fill(bytes: &mut [u8]) -> Result<()> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(())
}

/// (Not as a module: the native tests.)
#[cfg(not(target_os = "wasi"))]
pub fn fill(bytes: &mut [u8]) -> Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(bytes))
        .map_err(|_| Error::new("no randomness"))
}

pub fn bytes<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    fill(&mut out)?;
    Ok(out)
}
