//! What stored code is on a psibase chain (`doc/consensus/claims.md`,
//! section 5; gofractally/psibase#3275, #2480): one complete Brotli stream
//! (RFC 7932), read by ONE decoder, held to the size its uploader stated
//! and to the limit for a module.
//!
//! This crate is that rule and nothing else. The Rust node and every Rust
//! tool reach it through `psibase`; the C++ node and the C++ tools link
//! the same code through `psibase_code_c`. So the two nodes cannot differ
//! on a stream: there is one reading of it.
//!
//! THE DECODER IS PART OF THE CHAIN'S RULES. Its version is pinned exactly
//! in `Cargo.toml`; another version is a change both nodes make together,
//! after `doc/consensus/vectors/stored-code.json` was run against it.

/// Why bytes are not code as a chain stores it: one complete Brotli stream
/// (RFC 7932) and nothing else, of a stated size within the limit
/// (`doc/consensus/claims.md`, section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCode {
    /// Not one complete stream: it is damaged, it ends early, or it asks
    /// for the "large window" extension.
    NotAStream,
    /// Bytes follow the end of the stream.
    BytesAfterTheEnd,
    /// It inflates to more than the limit it was read with.
    TooLarge,
    /// It inflates to another size than was stated for it.
    OtherSize,
    /// The size stated for it is above [`MAX_INFLATED_CODE`].
    AboveTheLimit,
}

impl NotCode {
    /// The text a node refuses the code with: the same in both nodes.
    pub const fn text(self) -> &'static str {
        match self {
            NotCode::NotAStream => "the code is not one complete Brotli stream",
            NotCode::BytesAfterTheEnd => "bytes follow the end of the code's Brotli stream",
            NotCode::TooLarge => "the code inflates to more than the limit",
            NotCode::OtherSize => "the code does not inflate to the size stated for it",
            NotCode::AboveTheLimit => "the code states a size above the limit for a module",
        }
    }
}

impl core::fmt::Display for NotCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.text())
    }
}

impl std::error::Error for NotCode {}

/// Inflates `code`, handing what comes out to `take` piece by piece, and
/// gives the number of bytes that came out. No more than `limit` bytes are
/// ever handed on: a stream that holds more is refused with the piece (of
/// at most 32 KiB) that passes the limit. THE ONE INFLATER OF CODE: both
/// nodes and every tool read code with it, so that they agree on what is
/// code.
fn inflate_code_with(
    code: &[u8],
    limit: u64,
    mut take: impl FnMut(&[u8]),
) -> Result<u64, NotCode> {
    use brotli::{BrotliDecompressStream, BrotliResult, BrotliState};
    let alloc = brotli::enc::StandardAlloc::default;
    let mut state = BrotliState::new(alloc(), alloc(), alloc());
    // This decoder takes the "large window" extension unless told not to;
    // the extension is not RFC 7932 and such a stream is not code.
    state.large_window = false;
    let mut piece = vec![0u8; 32 * 1024];
    let (mut left_in, mut at_in, mut total, mut made) = (code.len(), 0usize, 0usize, 0u64);
    loop {
        let (mut left_out, mut at_out) = (piece.len(), 0usize);
        let result = BrotliDecompressStream(
            &mut left_in,
            &mut at_in,
            code,
            &mut left_out,
            &mut at_out,
            &mut piece,
            &mut total,
            &mut state,
        );
        made += at_out as u64;
        if made > limit {
            return Err(NotCode::TooLarge);
        }
        take(&piece[..at_out]);
        match result {
            BrotliResult::NeedsMoreOutput => {}
            BrotliResult::ResultSuccess if left_in == 0 => return Ok(made),
            BrotliResult::ResultSuccess => return Err(NotCode::BytesAfterTheEnd),
            // All of the input was given: a stream that wants more ends early
            BrotliResult::NeedsMoreInput | BrotliResult::ResultFailure => {
                return Err(NotCode::NotAStream)
            }
        }
    }
}

/// The module `code` holds: its Brotli stream inflated, at most `limit`
/// bytes.
pub fn inflate_code(code: &[u8], limit: u64) -> Result<Vec<u8>, NotCode> {
    let mut module = Vec::new();
    inflate_code_with(code, limit, |piece| module.extend_from_slice(piece))?;
    Ok(module)
}

/// The size of the module `code` holds, without keeping it: at most
/// `limit`.
pub fn inflated_size(code: &[u8], limit: u64) -> Result<u64, NotCode> {
    inflate_code_with(code, limit, |_| {})
}

/// A module as code: one Brotli stream that [`stored_module`] takes back,
/// made at the encoder's highest quality with a window of at most 16 MiB
/// and never the large-window extension. What is stated with it is the
/// module's own length.
///
/// Every Rust tool and plugin compresses with this, so the same module
/// gives the same code from each of them. Another encoder, or another
/// version of this one, may give other bytes for the same module, and so
/// another hash and another id: to compare deployed code with a build,
/// inflate and compare the modules, never the ids.
pub fn compress_code(module: &[u8]) -> Vec<u8> {
    compress_code_at(module, 11)
}

/// A module as code, made quickly (the encoder's quality 2): for a row
/// that is made where it is used and whose bytes nobody else has to make
/// again (a test's service, a service of the node's own). It is code like
/// any other, with OTHER bytes than [`compress_code`] gives, so another
/// hash and another id. Code that is published is made by
/// [`compress_code`].
pub fn compress_code_quick(module: &[u8]) -> Vec<u8> {
    compress_code_at(module, 2)
}

fn compress_code_at(module: &[u8], quality: i32) -> Vec<u8> {
    let params = brotli::enc::BrotliEncoderParams {
        quality,
        lgwin: 24,
        large_window: false,
        size_hint: module.len(),
        ..Default::default()
    };
    let mut code = Vec::new();
    brotli::BrotliCompress(&mut &module[..], &mut code, &params)
        .expect("compressing from memory into memory does not fail");
    code
}

/// The most a module may inflate to, on any chain: the ceiling of the
/// engine's `maxModuleBytes` (15 MiB), the most a chain can allow a module
/// it runs to be. A chain's own, lower setting is the admission rule's to
/// apply to code the chain runs. A node holds the stated size of stored
/// code to this before it inflates anything, so no stream makes it
/// inflate more.
pub const MAX_INFLATED_CODE: u32 = 15 * 1024 * 1024;

/// THE RULE A NODE HOLDS STORED CODE TO (section 5): the module that
/// `code` holds, where the stated size is within the limit (checked before
/// anything is inflated) and `code` is one Brotli stream that inflates to
/// exactly `inflated_size` bytes, the size its uploader stated and was
/// charged for. Never more than that is kept, whatever the stream holds.
/// Whether the module is then admitted is the engine's rule.
pub fn stored_module(code: &[u8], inflated_size: u32) -> Result<Vec<u8>, NotCode> {
    if inflated_size > MAX_INFLATED_CODE {
        return Err(NotCode::AboveTheLimit);
    }
    match inflate_code(code, inflated_size as u64) {
        Ok(module) if module.len() == inflated_size as usize => Ok(module),
        Ok(_) | Err(NotCode::TooLarge) => Err(NotCode::OtherSize),
        Err(why) => Err(why),
    }
}
