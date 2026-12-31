//! The module's interface for a host that is not Rust. Built for
//! wasm32-wasip1, it imports what Rust's standard library does there (a
//! clock, random bytes, the environment, standard output); the host gives
//! inert stand-ins, as it does to a client plugin.
//!
//! ```text
//! exports:
//!   memory
//!   alloc(len) -> ptr                 where the host writes what it passes in
//!   to_sign(asked, asked_len) -> out  one packed ToSign in, one packed MadeOrNot out
//!   signed(asked, asked_len) -> out   one packed ToPush in, one packed SignedOrNot out
//!   call(name, name_len, json, json_len) -> out
//!                                     `answered`: text in, JSON text out
//! asked, name, json: each a ptr from `alloc`, and its length
//! out: a u64, (ptr << 32) | len, of bytes valid until the next call
//! ```

use std::cell::RefCell;

thread_local! {
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::new());
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// Takes back what the host wrote at `ptr` (from `alloc(len)`).
unsafe fn bytes(ptr: *mut u8, len: usize) -> Vec<u8> {
    Vec::from_raw_parts(ptr, len, len.max(1))
}

unsafe fn text(ptr: *mut u8, len: usize) -> String {
    String::from_utf8_lossy(&bytes(ptr, len)).into_owned()
}

/// Keeps `answer` until the next call and says where it is.
fn out(answer: Vec<u8>) -> u64 {
    OUT.with(|out| {
        *out.borrow_mut() = answer;
        let out = out.borrow();
        ((out.as_ptr() as u64) << 32) | out.len() as u64
    })
}

#[no_mangle]
pub unsafe extern "C" fn to_sign(asked: *mut u8, asked_len: usize) -> u64 {
    out(crate::to_sign_packed(&bytes(asked, asked_len)))
}

#[no_mangle]
pub unsafe extern "C" fn signed(asked: *mut u8, asked_len: usize) -> u64 {
    out(crate::signed_packed(&bytes(asked, asked_len)))
}

#[no_mangle]
pub unsafe extern "C" fn call(
    name: *mut u8,
    name_len: usize,
    json: *mut u8,
    json_len: usize,
) -> u64 {
    out(crate::call(&text(name, name_len), &text(json, json_len)).into_bytes())
}
