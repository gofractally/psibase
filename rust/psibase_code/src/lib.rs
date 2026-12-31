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
fn inflate_code_with(code: &[u8], limit: u64, mut take: impl FnMut(&[u8])) -> Result<u64, NotCode> {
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
/// made at the encoder's highest quality, never with the large-window
/// extension, IN A WINDOW FITTED TO THE MODULE: the smallest of 2^16,
/// 2^18, 2^19, 2^20, 2^21, 2^22, 2^23 and 2^24 bytes that reaches back the
/// module's whole length, where a window of 2^n reaches back 2^n - 16
/// bytes ([`code_window_bits`]; the lengths are written out in
/// doc/consensus/claims.md, "The window", and their edges are the cases
/// of doc/consensus/vectors/code-window.json). What is stated with it is
/// the module's own length.
///
/// WHY THE WINDOW IS FITTED. The encoder asks for its memory by the
/// window before it has read a byte: at this quality 8 bytes for each
/// byte of the window, for the tree it finds matches in, and twice the
/// window for what it reads. In a window of 16 MiB that is 160 MiB for a
/// module of any size. A native program never writes most of it, so its
/// resident memory does not show it; a wasm's memory grows by all of it
/// and is not given back (a boot from a browser compresses with this
/// library as wasm). A window that reaches back the whole module reaches
/// every match a wider one reaches: for the stored test modules the code
/// is no longer than in the widest window (a test holds it).
/// Measured as wasm, one module compressed: the memory grows to 46 MiB in
/// place of 186 MiB for a module of 1 MiB, to 21 MiB in place of 178 MiB
/// for one of 200 KiB.
///
/// The Rust tools that compress use this; not every sender does. An id names these
/// compressed bytes, not the module: the same module compressed in
/// another place (another encoder, another version of this one, which
/// this crate before the window was fitted is, or another build of it:
/// at this quality the encoder weighs its choices in floating point,
/// with the platform's arithmetic in a native build and Rust's own in a
/// wasm) or at another setting can have other bytes, and so another hash
/// and another id. That is accepted. To compare deployed code with a
/// build, inflate and compare the modules, never the ids.
pub fn compress_code(module: &[u8]) -> Vec<u8> {
    compress_code_at(module, PUBLISHED_QUALITY)
}

const PUBLISHED_QUALITY: i32 = 11;

/// In step with `Cargo.toml`, which fixes this version of the encoder (a
/// test holds the two together).
const ENCODER: &str = "brotli-7.0.0";

/// What makes [`compress_code`]'s bytes of a module of `module_len` bytes,
/// as a name: the encoder and its version, the quality, the window and
/// this build's architecture. Bytes kept under this name are what
/// [`compress_code`] gives in a build that gives the same name; under
/// another name they can be other bytes.
pub fn code_compressor(module_len: usize) -> String {
    format!(
        "{ENCODER}-q{PUBLISHED_QUALITY}-w{}-{}",
        code_window_bits(module_len),
        std::env::consts::ARCH
    )
}

/// A module as code, made quickly (the encoder's quality 2, in the same
/// fitted window): for a row that is made where it is used and whose
/// bytes nobody else has to make again (a test's service, a service of
/// the node's own). It is code like any other. As a rule it is OTHER
/// bytes than [`compress_code`] gives, so another hash and another id.
/// That is no promise: bytes that neither setting can compress CAN come
/// out the same from both (a test holds that they do at the eight sizes
/// it tries from 1 to 262,144 bytes). Code that is published is made by
/// [`compress_code`].
pub fn compress_code_quick(module: &[u8]) -> Vec<u8> {
    compress_code_at(module, 2)
}

/// The widest window a stream of code may state: 2^24 bytes. (A wider one
/// is the large-window extension, which is not code.)
const WIDEST_WINDOW: u8 = 24;

/// The window the compressors state for a module of `module_len` bytes,
/// as the exponent n of a window of 2^n bytes: THE SMALLEST THAT HOLDS
/// THE WHOLE MODULE, of 2^16 and of 2^18 to 2^24 bytes. A window of 2^n
/// reaches back 2^n - 16 bytes (RFC 7932, section 9.1), so it holds a
/// module of up to that length. A module that none holds has the widest.
/// It is the tools' choice and no rule of the chain: a node takes any
/// window up to 2^24. (The edges are the cases of
/// doc/consensus/vectors/code-window.json, which the tests of
/// `psibase_code_c` hold this and both compressors' streams to.)
///
/// 2^17 is passed over: a stream states that one window in 7 bits, 2^16
/// in 1 and the others in 4, and the 3 bits more can make the code a byte
/// longer than it is in the widest window.
pub fn code_window_bits(module_len: usize) -> u8 {
    [16, 18, 19, 20, 21, 22, 23, WIDEST_WINDOW]
        .into_iter()
        .find(|bits| (1usize << bits) - 16 >= module_len)
        .unwrap_or(WIDEST_WINDOW)
}

fn compress_code_at(module: &[u8], quality: i32) -> Vec<u8> {
    compress_in_window(module, quality, code_window_bits(module.len()))
}

fn compress_in_window(module: &[u8], quality: i32, window_bits: u8) -> Vec<u8> {
    let params = brotli::enc::BrotliEncoderParams {
        quality,
        lgwin: window_bits as i32,
        large_window: false,
        size_hint: module.len(),
        ..Default::default()
    };
    let mut code = Vec::new();
    brotli::BrotliCompress(&mut &module[..], &mut code, &params)
        .expect("compressing from memory into memory does not fail");
    code
}

/// A module as code WITHOUT compressing it: one Brotli stream whose
/// meta-blocks hold the module's bytes as they are (3 bytes before every
/// 64 KiB, and one at the end). For a service that makes a module, or
/// hands one on, inside a transaction: running a compressor there costs
/// more than it saves, and the code's row is counted as 4 times the
/// module's size whichever way it is stored. It is code like any other.
/// Of a module that compresses, the compressors give OTHER bytes, so
/// another hash and another id. A module that they cannot compress they
/// keep as it is too, and where they then state the window this form
/// states (2^16: a module of up to 65,520 bytes) they can give these very
/// bytes, which are then one code with one id (a test holds that both
/// settings do for bytes that do not compress, at the six sizes it tries
/// from 1 to 65,520 bytes).
pub fn code_not_compressed(module: &[u8]) -> Vec<u8> {
    // Bits fill each byte from its least significant end (RFC 7932).
    // The stream begins with the bit 0: a window of 2^16. A meta-block
    // that is not compressed: the bit 0 (not the last), the bits 00 (its
    // length is given in 16 bits), its length less one, the bit 1 (not
    // compressed), zero bits to the end of the byte, then its bytes. The
    // stream ends with an empty last meta-block: the bits 1 1.
    const MOST: usize = 1 << 16;
    if module.is_empty() {
        return vec![0b110];
    }
    let mut code = Vec::with_capacity(module.len() + 3 * module.len().div_ceil(MOST) + 1);
    for (at, piece) in module.chunks(MOST).enumerate() {
        let less_one = (piece.len() - 1) as u32;
        // The first meta-block comes after the stream's own first bit.
        let head = if at == 0 {
            (less_one << 4) | (1 << 20)
        } else {
            (less_one << 3) | (1 << 19)
        };
        code.extend_from_slice(&head.to_le_bytes()[..3]);
        code.extend_from_slice(piece);
    }
    code.push(0b11);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// (The fault: another version of the encoder, another quality or
    /// another window under a name that says the old one.)
    #[test]
    fn the_compressor_is_named_by_what_makes_its_bytes() {
        let version = ENCODER.strip_prefix("brotli-").unwrap();
        let fixed = format!("brotli = \"={version}\"");
        assert!(
            include_str!("../Cargo.toml")
                .lines()
                .any(|line| line == fixed),
            "Cargo.toml does not say `{fixed}`"
        );
        let arch = std::env::consts::ARCH;
        assert_eq!(
            code_compressor(65_520),
            format!("brotli-7.0.0-q11-w16-{arch}")
        );
        assert_eq!(
            code_compressor(65_521),
            format!("brotli-7.0.0-q11-w18-{arch}")
        );
    }

    /// A module kept as it is comes back, whatever its length around the
    /// 64 KiB a meta-block holds; it is held to its own length and to no
    /// other; and a compressor makes fewer bytes of a module it can
    /// compress.
    #[test]
    fn a_module_that_is_not_compressed_is_code_of_its_own_length() {
        for len in [
            0usize, 1, 16, 65_535, 65_536, 65_537, 131_072, 131_073, 200_000,
        ] {
            let module: Vec<u8> = (0..len).map(|i| (i * 7 + i / 251) as u8).collect();
            let code = code_not_compressed(&module);
            assert_eq!(code.len(), len + 3 * len.div_ceil(1 << 16) + 1, "{len}");
            assert_eq!(
                stored_module(&code, len as u32).as_deref(),
                Ok(&module[..]),
                "{len}"
            );
            assert_eq!(
                inflated_size(&code, MAX_INFLATED_CODE as u64),
                Ok(len as u64),
                "{len}"
            );
            assert_eq!(
                stored_module(&code, len as u32 + 1),
                Err(NotCode::OtherSize),
                "{len}"
            );
            if len > 0 {
                assert_eq!(
                    stored_module(&code, len as u32 - 1),
                    Err(NotCode::OtherSize)
                );
            }
            // (Of a module too short to gain by compressing, a compressor
            // can make these very bytes: it keeps the module as it is too,
            // and in the fitted window it states the same window, 2^16.
            // The two are then one code with one id. The test of bytes
            // that do not compress, below, holds how far that was seen.)
            if len >= 65_535 {
                assert!(compress_code_quick(&module).len() < code.len(), "{len}");
            }
        }
        // The two streams of the vector file that are made this way.
        assert_eq!(code_not_compressed(&[]), [0x06]);
        let service = [
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x09, 0x01, 0x60, 0x05, 0x7e,
            0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x03, 0x02, 0x01, 0x00, 0x07, 0x0a, 0x01, 0x06, b'c',
            b'a', b'l', b'l', b'e', b'd', 0x00, 0x00, 0x0a, 0x04, 0x01, 0x02, 0x00, 0x0b,
        ];
        let code = code_not_compressed(&service);
        assert_eq!(code[..3], [0x80, 0x02, 0x10]);
        assert_eq!(code[3..44], service);
        assert_eq!(code[44..], [0x03]);
    }

    /// Bytes that do not compress: a generator of numbers.
    fn noise(len: usize) -> Vec<u8> {
        let mut x = 1u32;
        (0..len)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect()
    }

    /// WHAT THE COMPRESSORS MAKE OF BYTES THAT DO NOT COMPRESS (a
    /// generator of numbers). The comments on the compressors say what
    /// "can" come out the same; this is how far each was seen to.
    ///
    /// AGAINST THE FORM THAT IS NOT COMPRESSED: both settings give that
    /// form, byte for byte, at every size tried up to 65,520 bytes, the
    /// most a window of 2^16 holds. (The sizes around 16,384 are there
    /// because the reference encoder cuts its input into pieces of that
    /// size below quality 4, which would be other bytes; this encoder
    /// writes one piece.) One byte more and the window is 2^18: other
    /// first bits than that form's, so other bytes.
    ///
    /// AGAINST EACH OTHER: the same bytes at every size tried up to
    /// 262,144 bytes. Nothing is held of a larger size. (One byte more
    /// and this version of the encoder was seen to give other bytes at
    /// the published setting than at the quick one. That is not asserted:
    /// no fault of this crate could turn it red, and another version of
    /// the encoder could.) So "the same" can happen and is no rule, and
    /// nothing may lean on it beyond what is held here.
    #[test]
    fn what_the_compressors_make_of_bytes_that_do_not_compress() {
        for len in [
            1usize, 16_383, 16_384, 16_385, 20_000, 65_520, 65_521, 262_144,
        ] {
            let module = noise(len);
            let (quick, published) = (compress_code_quick(&module), compress_code(&module));
            assert_eq!(quick, published, "{len} bytes");
            let kept = code_not_compressed(&module);
            if len <= 65_520 {
                assert_eq!(quick, kept, "{len} bytes");
            } else {
                assert_ne!(quick, kept, "{len} bytes");
                assert_eq!(stored_module(&quick, len as u32).as_ref(), Ok(&module));
            }
        }
    }

    /// The window a stream states, as its exponent, from its first bits
    /// (RFC 7932, section 9.1). `None`: the large-window extension.
    fn stated_window(code: &[u8]) -> Option<u8> {
        let first = code[0];
        if first & 1 == 0 {
            return Some(16);
        }
        match ((first >> 1) & 7, (first >> 4) & 7) {
            (0, 0) => Some(17),
            (0, 1) => None,
            (0, n) => Some(8 + n),
            (n, _) => Some(17 + n),
        }
    }

    /// A module-like run of bytes of a length: it compresses, and not to
    /// nothing.
    fn module_of(len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| ((i * 31) ^ (i / 97) ^ (i >> 11)) as u8)
            .collect()
    }

    /// The modules stored for the node's tests: real services, of 64 KiB
    /// to 300 KiB.
    fn stored_modules() -> Vec<(String, Vec<u8>)> {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../node/psinode-native/tests/data"
        );
        let mut modules: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "wasm"))
            .map(|path| {
                (
                    path.file_name().unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&path).unwrap(),
                )
            })
            .collect();
        modules.sort();
        assert!(modules.len() >= 15, "{} stored modules", modules.len());
        modules
    }

    /// THE WINDOW IS FITTED TO THE MODULE: the smallest of 2^16 and 2^18
    /// to 2^24 that holds all of it. A module of exactly what a window
    /// holds has that window, one byte more has the next, and what no
    /// window holds has the widest. (The same edges as numbers, and the
    /// bits a stream begins with, are in
    /// doc/consensus/vectors/code-window.json, which a test of
    /// `psibase_code_c` reads: this crate has no reader of JSON.)
    #[test]
    fn the_window_is_the_smallest_that_holds_the_module() {
        assert_eq!(code_window_bits(0), 16);
        assert_eq!(code_window_bits(1), 16);
        let mut most_before = 0;
        for bits in [16u8, 18, 19, 20, 21, 22, 23, 24] {
            let holds = (1usize << bits) - 16;
            assert_eq!(code_window_bits(holds), bits, "{holds} bytes");
            assert_eq!(
                code_window_bits(most_before + 1),
                bits,
                "one byte more than the window before"
            );
            most_before = holds;
        }
        // Never 2^17, and never past the widest.
        assert_eq!(code_window_bits((1 << 17) - 16), 18);
        assert_eq!(code_window_bits((1 << 24) - 15), 24);
        assert_eq!(code_window_bits(usize::MAX), 24);

        // The streams state it: at each edge that a test can afford, with
        // both compressors, and the module comes back.
        for (len, bits) in [
            (0usize, 16u8),
            (1, 16),
            ((1 << 16) - 16, 16),
            ((1 << 16) - 15, 18),
            ((1 << 18) - 16, 18),
            ((1 << 18) - 15, 19),
        ] {
            let module = module_of(len);
            for code in [compress_code(&module), compress_code_quick(&module)] {
                assert_eq!(stated_window(&code), Some(bits), "{len} bytes");
                assert_eq!(
                    stored_module(&code, len as u32).as_ref(),
                    Ok(&module),
                    "{len}"
                );
            }
        }
        // (the wider edges with the quick compressor alone)
        for (len, bits) in [((1usize << 20) - 16, 20u8), ((1 << 20) - 15, 21)] {
            let module = module_of(len);
            let code = compress_code_quick(&module);
            assert_eq!(stated_window(&code), Some(bits), "{len} bytes");
            assert_eq!(
                stored_module(&code, len as u32).as_ref(),
                Ok(&module),
                "{len}"
            );
        }
    }

    /// Every stored module: it comes back as it was, its stream states the
    /// fitted window, and fitting cost nothing: the code is no longer than
    /// in the widest window (what the choice of windows leans on, and
    /// what showed that 2^17 costs a byte). With the quick compressor for
    /// every module, and with the published one for the first module
    /// found of each window that is among them (in a test build that one
    /// takes about 10 s for each MiB). WHICH WINDOWS THOSE ARE IS NOT
    /// HELD: the modules are rebuilt, and one that comes out in another
    /// window is no fault. (The made modules of the test above are at the
    /// edges of 2^16 and of 2^18 whatever is stored.)
    /// (The fault: every module compressed in a window of 16 MiB. The
    /// encoder asks for its memory by the window, 160 MiB at the highest
    /// quality whatever the module's size, and a wasm's memory grows by
    /// all of it.)
    #[test]
    fn a_stored_module_is_compressed_in_its_own_window_and_comes_back() {
        let modules = stored_modules();
        let mut published = Vec::new();
        for (name, module) in &modules {
            let bits = code_window_bits(module.len());
            let mut qualities = vec![2];
            if !published.contains(&bits) {
                qualities.push(11);
                published.push(bits);
            }
            for quality in qualities {
                let code = if quality == 2 {
                    compress_code_quick(module)
                } else {
                    compress_code(module)
                };
                assert_eq!(stated_window(&code), Some(bits), "{name} at {quality}");
                assert_eq!(
                    stored_module(&code, module.len() as u32).as_ref(),
                    Ok(module),
                    "{name} at {quality}"
                );
                let widest = compress_in_window(module, quality, WIDEST_WINDOW);
                assert_eq!(stated_window(&widest), Some(WIDEST_WINDOW));
                assert!(code.len() <= widest.len(), "{name} at {quality}");
            }
        }
    }
}
