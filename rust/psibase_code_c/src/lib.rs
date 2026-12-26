//! The C interface of [`psibase_code`] (`include/psibase_code.h`): the one
//! reading of stored code, for the C++ node and the C++ tools
//! (`doc/consensus/claims.md`, section 5).
//!
//! Every function is a thin cover of the Rust function of the same rule:
//! nothing is decided here. A panic never crosses into the caller: it is
//! answered as [`FAULT`].

use psibase_code::NotCode;
use std::os::raw::c_char;
use std::panic::catch_unwind;

/// The bytes are code.
pub const OK: i32 = 0;
/// A fault of this library (a panic was caught): never expected.
pub const FAULT: i32 = -1;

/// The number an answer has in the header.
pub const fn number(why: NotCode) -> i32 {
    match why {
        NotCode::NotAStream => 1,
        NotCode::BytesAfterTheEnd => 2,
        NotCode::TooLarge => 3,
        NotCode::OtherSize => 4,
        NotCode::AboveTheLimit => 5,
    }
}

/// The answer a number of the header names.
pub const fn answer(number: i32) -> Option<NotCode> {
    match number {
        1 => Some(NotCode::NotAStream),
        2 => Some(NotCode::BytesAfterTheEnd),
        3 => Some(NotCode::TooLarge),
        4 => Some(NotCode::OtherSize),
        5 => Some(NotCode::AboveTheLimit),
        _ => None,
    }
}

/// The caller's bytes. A length of 0 reads nothing, whatever the pointer.
unsafe fn bytes<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if len == 0 || data.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(data, len)
    }
}

/// Hands bytes to the caller, who gives them back with
/// [`psibase_code_free`] and the same length.
fn hand_out(bytes: Vec<u8>) -> *mut u8 {
    Box::into_raw(bytes.into_boxed_slice()) as *mut u8
}

#[no_mangle]
pub extern "C" fn psibase_code_max_inflated() -> u32 {
    psibase_code::MAX_INFLATED_CODE
}

/// # Safety
/// `code` points to `code_len` readable bytes and `module` to a pointer
/// that may be written.
#[no_mangle]
pub unsafe extern "C" fn psibase_code_stored_module(
    code: *const u8,
    code_len: usize,
    inflated_size: u32,
    module: *mut *mut u8,
) -> i32 {
    *module = std::ptr::null_mut();
    let code = bytes(code, code_len);
    match catch_unwind(|| psibase_code::stored_module(code, inflated_size)) {
        Ok(Ok(inflated)) => {
            debug_assert_eq!(inflated.len(), inflated_size as usize);
            *module = hand_out(inflated);
            OK
        }
        Ok(Err(why)) => number(why),
        Err(_) => FAULT,
    }
}

/// # Safety
/// `code` points to `code_len` readable bytes and `size` to a number that
/// may be written.
#[no_mangle]
pub unsafe extern "C" fn psibase_code_inflated_size(
    code: *const u8,
    code_len: usize,
    limit: u64,
    size: *mut u64,
) -> i32 {
    *size = 0;
    let code = bytes(code, code_len);
    match catch_unwind(|| psibase_code::inflated_size(code, limit)) {
        Ok(Ok(inflated)) => {
            *size = inflated;
            OK
        }
        Ok(Err(why)) => number(why),
        Err(_) => FAULT,
    }
}

/// `why`'s text with the zero byte a C string ends in. The texts are the
/// library's own ([`NotCode::text`]); a test holds each of these to it, so
/// that none can be changed in one place only.
const fn c_text(why: NotCode) -> &'static str {
    match why {
        NotCode::NotAStream => "the code is not one complete Brotli stream\0",
        NotCode::BytesAfterTheEnd => "bytes follow the end of the code's Brotli stream\0",
        NotCode::TooLarge => "the code inflates to more than the limit\0",
        NotCode::OtherSize => "the code does not inflate to the size stated for it\0",
        NotCode::AboveTheLimit => "the code states a size above the limit for a module\0",
    }
}

#[no_mangle]
pub extern "C" fn psibase_code_text(why: i32) -> *const c_char {
    match answer(why) {
        Some(why) => c_text(why).as_ptr() as *const c_char,
        None => std::ptr::null(),
    }
}

/// # Safety
/// `module` points to `module_len` readable bytes, `code` to a pointer and
/// `code_len` to a length that may be written.
#[no_mangle]
pub unsafe extern "C" fn psibase_code_compress(
    module: *const u8,
    module_len: usize,
    quick: i32,
    code: *mut *mut u8,
    code_len: *mut usize,
) -> i32 {
    *code = std::ptr::null_mut();
    *code_len = 0;
    let module = bytes(module, module_len);
    let made = catch_unwind(|| {
        if quick == 0 {
            psibase_code::compress_code(module)
        } else {
            psibase_code::compress_code_quick(module)
        }
    });
    match made {
        Ok(stream) => {
            *code_len = stream.len();
            *code = hand_out(stream);
            OK
        }
        Err(_) => FAULT,
    }
}

/// # Safety
/// `bytes` and `len` are what a function of this library handed out, not
/// yet given back; or `bytes` is null.
#[no_mangle]
pub unsafe extern "C" fn psibase_code_free(bytes: *mut u8, len: usize) {
    if !bytes.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            bytes, len,
        )));
    }
}
