//! `psitube-core` for the proof's JavaScript (`../lib/manifest.mjs`).
//!
//! In PsiTube the manifest is packed and opened by the client plugin,
//! which is this same code. The proof has no plugin, so it loads this
//! module instead: the manifest's bytes are pssz, written and read by
//! `psitube-core` and by nothing else.
//!
//! The caller writes into `space(len)` and reads `len` bytes at `out()`.
//! A function that answers bytes returns their count; a negative count is
//! the length of the words at `out()` saying why not.

use psitube_core as core;
use std::cell::RefCell;

#[derive(Default)]
struct State {
    input: Vec<u8>,
    out: Vec<u8>,
    /// A manifest being made: the init block's id, and the segments.
    init: Option<[u8; 36]>,
    segments: Vec<core::Segment>,
    /// The manifest that was opened (checked).
    open: Option<core::VideoManifest>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn answer(s: &mut State, result: Result<Vec<u8>, String>) -> i32 {
    match result {
        Ok(bytes) => {
            s.out = bytes;
            s.out.len() as i32
        }
        Err(why) => {
            s.out = why.into_bytes();
            -(s.out.len() as i32)
        }
    }
}

fn id(input: &[u8]) -> Result<[u8; 36], String> {
    core::raw_id(input).map(|cid| cid.to_bytes()).ok_or_else(|| "not a raw block's id".to_string())
}

#[no_mangle]
pub extern "C" fn space(len: u32) -> *mut u8 {
    with(|s| {
        s.input = vec![0; len as usize];
        s.input.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn out() -> *const u8 {
    with(|s| s.out.as_ptr())
}

/// Begins a manifest; the input: the init block's id.
#[no_mangle]
pub extern "C" fn begin() -> i32 {
    with(|s| {
        s.segments.clear();
        s.init = None;
        let made = id(&s.input).map(|cid| s.init = Some(cid)).map(|_| Vec::new());
        answer(s, made)
    })
}

/// The next segment; the input: its block's id.
#[no_mangle]
pub extern "C" fn segment(bytes: u32, duration_ms: u32) -> i32 {
    with(|s| {
        let made = id(&s.input).map(|cid| s.segments.push(core::Segment { cid, bytes, duration_ms })).map(|_| Vec::new());
        answer(s, made)
    })
}

/// The manifest's block (pssz); the input: the codecs. The peak rate is
/// counted as `psitube_core::rendition` counts it.
#[no_mangle]
pub extern "C" fn pack(width: u32, height: u32) -> i32 {
    with(|s| {
        let made = (|| {
            let init = s.init.ok_or("no manifest was begun")?;
            let codecs = String::from_utf8(s.input.clone()).map_err(|_| "codecs")?;
            let peak = s.segments.iter().filter(|g| g.duration_ms > 0).map(|g| (g.bytes as u64 * 8000).div_ceil(g.duration_ms as u64)).max().unwrap_or(0);
            core::pack(&core::VideoManifest {
                version: core::VERSION,
                renditions: vec![core::Rendition {
                    codecs,
                    width: u16::try_from(width).map_err(|_| "size")?,
                    height: u16::try_from(height).map_err(|_| "size")?,
                    bandwidth: peak.min(u32::MAX as u64) as u32,
                    init,
                    segments: s.segments.clone(),
                }],
            })
        })();
        answer(s, made)
    })
}

/// Opens a manifest; the input: its 36-byte id, then its block.
#[no_mangle]
pub extern "C" fn open() -> i32 {
    with(|s| {
        s.open = None;
        let made = (|| {
            if s.input.len() < 36 {
                return Err("no id".to_string());
            }
            let manifest = core::open(&s.input[..36], &s.input[36..])?;
            if manifest.renditions.len() != 1 {
                return Err("the proof plays one rendition".to_string());
            }
            s.open = Some(manifest);
            Ok(Vec::new())
        })();
        answer(s, made)
    })
}

/// The opened manifest's playlist; the input: the page's origin.
#[no_mangle]
pub extern "C" fn playlist() -> i32 {
    with(|s| {
        let made = (|| {
            let manifest = s.open.as_ref().ok_or("no manifest is open")?;
            let origin = std::str::from_utf8(&s.input).map_err(|_| "not an origin")?;
            core::playlist(manifest, 0, origin).map(String::into_bytes)
        })();
        answer(s, made)
    })
}

/// The ids the opened manifest names, the init first: 36 bytes each.
#[no_mangle]
pub extern "C" fn named() -> i32 {
    with(|s| {
        let made = s.open.as_ref().map(|m| core::named(&m.renditions[0]).concat()).ok_or("no manifest is open".to_string());
        answer(s, made)
    })
}

fn of_segment(i: u32, f: impl Fn(&core::Segment) -> u32) -> u32 {
    with(|s| s.open.as_ref().and_then(|m| m.renditions[0].segments.get(i as usize)).map(f).unwrap_or(0))
}

#[no_mangle]
pub extern "C" fn segment_bytes(i: u32) -> u32 {
    of_segment(i, |g| g.bytes)
}

#[no_mangle]
pub extern "C" fn segment_ms(i: u32) -> u32 {
    of_segment(i, |g| g.duration_ms)
}

#[no_mangle]
pub extern "C" fn bandwidth() -> u32 {
    with(|s| s.open.as_ref().map_or(0, |m| m.renditions[0].bandwidth))
}
