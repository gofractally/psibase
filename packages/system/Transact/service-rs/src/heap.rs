// MIRRORS libraries/psibase/service/src/simple_malloc.cpp: a block the
// service's memory cannot hold ends the action with these words.

use std::alloc::{GlobalAlloc, Layout, System};

struct Heap;

fn held(block: *mut u8) -> *mut u8 {
    if block.is_null() {
        psibase::abort_message("service exceeded its memory limit")
    }
    block
}

// SAFETY: every block is the system allocator's own answer to the same
// request; a null answer is never handed on.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        held(System.alloc(layout))
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        held(System.alloc_zeroed(layout))
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        held(System.realloc(block, layout, size))
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        System.dealloc(block, layout)
    }
}

#[global_allocator]
static HEAP: Heap = Heap;
