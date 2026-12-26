//! The dedicated native stack wasm runs on.
//!
//! A port of the shim's `on_native_stack` (`shim/src/lib.rs:622-693`). The
//! outermost call into wasm on a thread moves to a mapped stack with an
//! inaccessible page below it; calls nested inside it (a service calling a
//! service) are already there and stay there. One stack per thread, kept
//! between calls. Its size is the caller's: the node's engines ask for
//! `mapped_native_stack` of what they are given, 288 MiB, whichever engine
//! is entered first (the C++ maps the engine's `native_stack`, 256 MiB;
//! the difference is the room of code version 2's tail calls, which a
//! nested call may need whatever the outermost is).
//!
//! The stack budget (`max_stack_bytes`) is what ends recursion; this stack
//! only has to be large enough never to be what runs out first.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

struct NativeStack {
    map: *mut u8,
    map_len: usize,
    base: *mut u8,
    size: usize,
}

impl NativeStack {
    fn new(size: usize) -> Option<NativeStack> {
        // SAFETY: sysconf has no preconditions.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
        let size = size.div_ceil(page) * page;
        let map_len = size + page;
        // SAFETY: a fresh anonymous private mapping; no existing memory is
        // affected.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                map_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return None;
        }
        let map = map as *mut u8;
        // SAFETY: the first page of the mapping just made.
        unsafe { libc::mprotect(map as *mut c_void, page, libc::PROT_NONE) };
        Some(NativeStack {
            map,
            map_len,
            // SAFETY: inside the mapping.
            base: unsafe { map.add(page) },
            size,
        })
    }
}

impl Drop for NativeStack {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `new`, not in use: a stack is dropped
        // only while idle.
        unsafe { libc::munmap(self.map as *mut c_void, self.map_len) };
    }
}

thread_local! {
    // `Some` only while no call on this thread is using it.
    static IDLE_STACK: RefCell<Option<NativeStack>> = const { RefCell::new(None) };
    // How many wasm calls are active on this thread.
    static CALL_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Runs `f`. The outermost call on a thread moves to the dedicated stack;
/// calls nested inside it are already there. With `size` zero, or if the
/// stack cannot be mapped, `f` runs where it is.
pub(crate) fn on_native_stack<R>(size: usize, f: impl FnOnce() -> R) -> R {
    struct Depth(u32);
    impl Drop for Depth {
        fn drop(&mut self) {
            CALL_DEPTH.set(self.0);
        }
    }
    let depth = CALL_DEPTH.get();
    CALL_DEPTH.set(depth + 1);
    let _restore = Depth(depth);
    if depth > 0 || size == 0 {
        return f();
    }
    let stack = IDLE_STACK
        .with(|s| s.borrow_mut().take())
        .filter(|s| s.size >= size)
        .or_else(|| NativeStack::new(size));
    match stack {
        Some(stack) => {
            // A panic must not unwind across the switch of stacks: it is
            // caught on the dedicated stack and resumed on this one.
            // SAFETY: `base..base+size` is mapped, writable, and used by
            // nothing else: the stack was taken out of IDLE_STACK.
            let result = unsafe {
                psm::on_stack(stack.base, stack.size, || catch_unwind(AssertUnwindSafe(f)))
            };
            IDLE_STACK.with(|s| *s.borrow_mut() = Some(stack));
            match result {
                Ok(result) => result,
                Err(panic) => resume_unwind(panic),
            }
        }
        None => f(),
    }
}

/// `on_native_stack` for a caller outside this crate that enters wasm
/// through an engine of its own: `psitest` runs its test module this way, so
/// that the services the module's host functions call are nested calls and
/// stay on the stack the module was entered on, as in the C++ `psitest`
/// (`test_module::nativeStackBytes`). Nothing in a node calls this.
pub fn run_on_native_stack<R>(size: usize, f: impl FnOnce() -> R) -> R {
    on_native_stack(size, f)
}

/// Whether the calling thread is inside a call into wasm made through this
/// crate, and so already on the dedicated stack.
pub fn in_wasm_call() -> bool {
    CALL_DEPTH.get() > 0
}

/// The size of the stack this thread has mapped and is not using.
#[cfg(test)]
pub(crate) fn idle_stack_bytes() -> Option<usize> {
    IDLE_STACK.with(|s| s.borrow().as_ref().map(|stack| stack.size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> usize {
        let x = 0u8;
        &x as *const u8 as usize
    }

    #[test]
    fn the_outermost_call_moves_and_nested_calls_stay() {
        let outside = here();
        let (inner, nested, depth) = on_native_stack(1 << 20, || {
            let inner = here();
            let nested = on_native_stack(1 << 20, here);
            (inner, nested, in_wasm_call())
        });
        assert!(depth);
        assert!(!in_wasm_call());
        // Far from the thread's stack, and the nested call close by.
        assert!(outside.abs_diff(inner) > 1 << 16);
        assert!(inner.abs_diff(nested) < 1 << 16);
        // The stack is kept: the next call lands at the same place.
        assert!(on_native_stack(1 << 20, here).abs_diff(inner) < 1 << 12);
    }

    #[test]
    fn a_panic_comes_back_and_the_depth_is_restored() {
        let caught = catch_unwind(|| on_native_stack(1 << 20, || panic!("from the other stack")));
        assert!(caught.is_err());
        assert!(!in_wasm_call());
        assert_eq!(on_native_stack(1 << 20, || 7), 7);
    }

    #[test]
    fn zero_runs_in_place() {
        let outside = here();
        let inner = on_native_stack(0, here);
        assert!(outside.abs_diff(inner) < 1 << 16);
    }
}
