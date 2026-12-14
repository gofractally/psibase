//! The host API conformance service.
//!
//! The arguments of an action sent to it are `MAGIC` followed by a script:
//! a sequence of operations, each one call of a host function with the
//! arguments that follow it. The service appends what each call returned to
//! an output buffer and, at the end, makes that buffer its return value. A
//! node's answer for the action holds the return value, or the error the
//! action ended with, so two nodes that run the same script can be compared
//! call by call. The forms are those of `doc/consensus/host-api.md`.
//!
//! Encodings: `u32` and `u64` are little-endian; `bytes` is a `u32` length
//! and the bytes, passed to the host function where they lie in the
//! arguments.
//!
//! A function that answers into a destination is called with `dest_len`
//! bytes of a buffer filled with `0xEE`, and the output is its result
//! (`u64`) and those `dest_len` bytes. After operation 37 the next such
//! call is made in the alloc form instead (`dest` 0, `destSize` minus the
//! cap, or 0 for no cap), and the output is: the result with its pointer
//! half zeroed (`u64`), the count of bytes found where the pointer says
//! (`u32`, the size the result names, at most the cap), those bytes, and
//! how many times `psibase_alloc` has run in this instance (`u32`).
//!
//! | Op | Arguments | Appended to the output |
//! |---|---|---|
//! | 1 getResult | dest_len u32, offset u32 | answer |
//! | 2 kvScan | handle u32, lower bytes, upper bytes, flags u32, dest_len u32, max_rows u32, max_value u32 | answer |
//! | 3 writeConsole | bytes | (nothing is called in the build without `debug-console`) |
//! | 4 abortMessage | bytes | |
//! | 5 clockTimeGet | id u32 | result u32 |
//! | 6 getRandom | len u32 | |
//! | 7 setMaxCpuTime | ns u64 | |
//! | 8 the action | | sender u64, service u64, method u64, the length of the arguments u32: what `called` was given |
//! | 9 call | sender u64, service u64, method u64, args bytes, flags u64, dest_len u32 | answer |
//! | 10 setRetval | bytes | (and the output is not made the return value at the end) |
//! | 11 kvOpen | db u32, prefix bytes, mode u32 | result u32 |
//! | 12 kvOpenAt | handle u32, prefix bytes, mode u32 | result u32 |
//! | 13 kvClose | handle u32 | |
//! | 14 exportHandles | bytes | |
//! | 15 importHandles | dest_len u32 | answer |
//! | 16 kvPut | handle u32, key bytes, value bytes, flags u32 | result u64 |
//! | 17 kvRemove | handle u32, key bytes | |
//! | 18 kvGet | handle u32, key bytes, dest_len u32, offset u32 | answer |
//! | 19 kvRemoveRange | handle u32, lower bytes, upper bytes, flags u32, max_rows u32 | result u64 |
//! | 20 kvGetStorageUsage | dest_len u32 | answer |
//! | 21 alloc mode | mode u32 | how `psibase_alloc` behaves from here on: 0 it makes room; 1 it returns a range outside the memory; 2 it makes a host call (clockTimeGet) first; 3 it never returns (recursion to the end of the stack); 4 it traps; 5 it aborts with `alloc` |
//! | 22 checkoutSubjective | | |
//! | 23 commitSubjective | | result u32 |
//! | 24 abortSubjective | | |
//! | 25 socketOpen | bytes | result u32 |
//! | 26 socketSend | fd u32, bytes, flags u32 | result u32 |
//! | 27 socketSetFlags | fd u32, mask u32, value u32 | result u32 |
//! | 28 readFile | path bytes, dest_len u32 | answer |
//! | 29 emitEvent | kind u32, bytes | |
//! | 30 raw span | which u32, ptr u32, len u32 | result u64: a function called with a span that is not the service's to choose: 0 writeConsole, 1 importHandles(ptr, len), 2 setRetval, 3 getResult(ptr, len, 0), 4 clockTimeGet(0, ptr), 5 kvGet(handle = len, key at ptr of 1 byte, into the buffer) |
//! | 31 kvPut filled | handle u32, key bytes, size u32, byte u32 | |
//! | 32 recurse | depth u32 | depth u32: recursion with a buffer in linear memory in each frame |
//! | 33 trap | which u32 | 0 unreachable, otherwise a load outside memory |
//! | 34 repeat | count u32, the next op is run this many times | |
//! | 35 memory size | | pages u32 |
//! | 36 deep | depth u32 | a number: recursion that uses no linear memory, bounded by the stack budget alone |
//! | 37 alloc form | cap u32 | the next call that answers into a destination is made in the alloc form with this cap (0: none) |
//! | 38 getResult raw | dest u32, dest_size u32 (an i32), offset u32 | result u64: the destination as given, whatever it is |
//! | 39 kvGet raw | handle u32, key bytes, dest u32, dest_size u32 (an i32), offset u32 | result u64 |
//! | 40 allocs | | how many times `psibase_alloc` has run in this instance, u32 |
//!
//! A script that ends early (an op cut short) ends the action normally.

#![no_std]
#![allow(clippy::missing_safety_doc)]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

pub const MAGIC: &[u8; 8] = b"PSICONF\x02";

#[link(wasm_import_module = "env")]
extern "C" {
    fn getResult(dest: *mut u8, dest_size: i32, offset: u32) -> i64;
    #[cfg(feature = "debug-console")]
    fn writeConsole(text: *const u8, len: u32);
    fn abortMessage(text: *const u8, len: u32);
    fn clockTimeGet(id: u32, time: *mut u64) -> i32;
    fn getRandom(dest: *mut u8, len: u32);
    fn setMaxCpuTime(ns: u64);
    fn call(
        sender: u64,
        service: u64,
        method: u64,
        args: *const u8,
        args_len: u32,
        flags: u64,
        dest: *mut u8,
        dest_size: i32,
    ) -> i64;
    fn setRetval(data: *const u8, len: u32);
    fn kvOpen(db: u32, prefix: *const u8, len: u32, mode: u32) -> u32;
    fn kvOpenAt(handle: u32, prefix: *const u8, len: u32, mode: u32) -> u32;
    fn kvClose(handle: u32);
    fn exportHandles(data: *const u8, len: u32);
    fn importHandles(dest: *mut u8, dest_size: i32) -> i64;
    fn kvPut(
        handle: u32,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
        flags: u32,
    ) -> i64;
    fn kvRemove(handle: u32, key: *const u8, key_len: u32);
    fn kvRemoveRange(
        handle: u32,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        max_rows: u32,
    ) -> i64;
    fn kvGet(
        handle: u32,
        key: *const u8,
        key_len: u32,
        dest: *mut u8,
        dest_size: i32,
        offset: u32,
    ) -> i64;
    fn kvScan(
        handle: u32,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        dest: *mut u8,
        dest_size: i32,
        max_rows: u32,
        max_value: u32,
    ) -> i64;
    fn kvGetStorageUsage(dest: *mut u8, dest_size: i32) -> i64;
    fn checkoutSubjective();
    fn commitSubjective() -> u32;
    fn abortSubjective();
    fn socketOpen(args: *const u8, len: u32) -> i32;
    fn socketSend(fd: i32, message: *const u8, len: u32, flags: u32) -> i32;
    fn socketSetFlags(fd: i32, mask: u32, value: u32) -> i32;
    fn readFile(path: *const u8, len: u32, dest: *mut u8, dest_size: i32) -> i64;
    fn emitEvent(kind: u32, event: *const u8, len: u32);
}

const DEPTHS: usize = 4;
const OUT_SIZE: usize = 24 * 1024;
const DEST_SIZE: usize = 64 * 1024;
const ARENA_SIZE: usize = 1024 * 1024;
/// What `psibase_alloc` answers when it has no room, and in mode 1: a
/// range that is not in the memory.
const NOWHERE: u32 = 0xffff_0000;

// One output for each level of re-entry: a script may make the service
// call itself. The arguments of each level are where `psibase_alloc` put
// them.
static mut OUT: [[u8; OUT_SIZE]; DEPTHS] = [[0; OUT_SIZE]; DEPTHS];
static mut DEST: [u8; DEST_SIZE] = [0; DEST_SIZE];
static mut FILL: [u8; DEST_SIZE] = [0; DEST_SIZE];
static mut ARENA: [u8; ARENA_SIZE] = [0; ARENA_SIZE];
static mut ARENA_USED: usize = 0;
static mut ALLOCS: u32 = 0;
static mut ALLOC_MODE: u32 = 0;
static mut DEPTH: usize = 0;

struct Script {
    data: *const u8,
    len: usize,
    pos: usize,
    out: *mut u8,
    out_len: usize,
    keep_retval: bool,
    /// The action, as `called` was given it.
    words: [u64; 3],
    args_len: u32,
    /// Operation 37: the next answer is taken in the alloc form.
    alloc_form: Option<u32>,
}

impl Script {
    unsafe fn u32(&mut self) -> Option<u32> {
        if self.pos + 4 > self.len {
            return None;
        }
        let mut bytes = [0u8; 4];
        core::ptr::copy_nonoverlapping(self.data.add(self.pos), bytes.as_mut_ptr(), 4);
        self.pos += 4;
        Some(u32::from_le_bytes(bytes))
    }
    unsafe fn u64(&mut self) -> Option<u64> {
        let low = self.u32()?;
        let high = self.u32()?;
        Some(u64::from(low) | (u64::from(high) << 32))
    }
    unsafe fn bytes(&mut self) -> Option<(*const u8, u32)> {
        let len = self.u32()? as usize;
        if self.pos + len > self.len {
            return None;
        }
        let ptr = self.data.add(self.pos);
        self.pos += len;
        Some((ptr, len as u32))
    }
    unsafe fn put(&mut self, value: u32) {
        self.put_bytes(value.to_le_bytes().as_ptr(), 4);
    }
    unsafe fn put64(&mut self, value: u64) {
        self.put_bytes(value.to_le_bytes().as_ptr(), 8);
    }
    unsafe fn put_bytes(&mut self, ptr: *const u8, len: usize) {
        if self.out_len + len <= OUT_SIZE {
            core::ptr::copy_nonoverlapping(ptr, self.out.add(self.out_len), len);
            self.out_len += len;
        }
    }

    /// One call that answers into a destination: `f(dest, dest_size)`.
    /// `aborts`: a negative size is an abort's (`call`), not "no such".
    unsafe fn answer(&mut self, len: u32, aborts: bool, f: impl FnOnce(*mut u8, i32) -> i64) {
        match self.alloc_form.take() {
            None => {
                let len = len.min(DEST_SIZE as u32);
                let dest = dest();
                let result = f(dest, len as i32);
                self.put64(result as u64);
                self.put_bytes(dest, len as usize);
            }
            Some(cap) => {
                let result = f(core::ptr::null_mut(), -(cap as i32)) as u64;
                let ptr = result as u32;
                let high = (result >> 32) as i32;
                let size = if high >= 0 {
                    high as u32
                } else if aborts {
                    (-(high as i64) - 1) as u32
                } else {
                    0
                };
                let found = if ptr == 0 {
                    0
                } else if cap != 0 {
                    size.min(cap)
                } else {
                    size
                };
                self.put64(result & 0xffff_ffff_0000_0000);
                self.put(found);
                self.put_bytes(ptr as usize as *const u8, found as usize);
                self.put(ALLOCS);
            }
        }
    }
}

/// Recursion that uses no linear memory: only the stack budget bounds it.
/// (Not an accumulation the compiler can turn into a loop.)
#[inline(never)]
fn deep(depth: u32) -> u32 {
    if depth == 0 {
        1
    } else {
        deep(depth - 1).wrapping_mul(3).wrapping_add(depth)
    }
}

/// `writeConsole`, in the build that imports it (`debug-console`: only a
/// chain with its debug status set admits that import). In the other
/// build operation 3 does nothing.
#[cfg(feature = "debug-console")]
unsafe fn console(ptr: *const u8, len: u32) {
    writeConsole(ptr, len);
}
#[cfg(not(feature = "debug-console"))]
unsafe fn console(_ptr: *const u8, _len: u32) {}

/// Where the node puts an action's arguments and, in the alloc form, a
/// host call's answer.
#[no_mangle]
pub unsafe extern "C" fn psibase_alloc(size: u32) -> u32 {
    ALLOCS += 1;
    match ALLOC_MODE {
        1 => return NOWHERE,
        2 => {
            let mut time = 0u64;
            clockTimeGet(0, &mut time);
        }
        3 => return deep(u32::MAX),
        4 => core::arch::wasm32::unreachable(),
        5 => {
            let text = b"alloc";
            abortMessage(text.as_ptr(), text.len() as u32);
        }
        _ => {}
    }
    let size = size as usize;
    if ARENA_USED + size <= ARENA_SIZE {
        let at = (core::ptr::addr_of_mut!(ARENA) as *mut u8).add(ARENA_USED);
        ARENA_USED += size;
        return at as usize as u32;
    }
    // (more than the arena has left: new pages)
    let pages = size.div_ceil(65536);
    match core::arch::wasm32::memory_grow(0, pages) {
        usize::MAX => NOWHERE,
        before => (before * 65536) as u32,
    }
}

#[inline(never)]
fn recurse(depth: u32) -> u32 {
    // Something on the stack that the compiler cannot remove.
    let mut local = [depth as u8; 48];
    let local = core::hint::black_box(&mut local);
    if depth == 0 {
        return u32::from(local[0]);
    }
    let below = recurse(depth - 1);
    below.wrapping_add(1).wrapping_add(u32::from(local[1]) & 0)
}

unsafe fn dest() -> *mut u8 {
    let dest = core::ptr::addr_of_mut!(DEST) as *mut u8;
    core::ptr::write_bytes(dest, 0xEE, DEST_SIZE);
    dest
}

/// Runs one operation. `None`: the script is cut short.
unsafe fn step(s: &mut Script, op: u32) -> Option<()> {
    match op {
        1 => {
            let len = s.u32()?;
            let offset = s.u32()?;
            s.answer(len, false, |dest, size| getResult(dest, size, offset));
        }
        2 => {
            let handle = s.u32()?;
            let (lower, lower_len) = s.bytes()?;
            let (upper, upper_len) = s.bytes()?;
            let flags = s.u32()?;
            let len = s.u32()?;
            let max_rows = s.u32()?;
            let max_value = s.u32()?;
            s.answer(len, false, |dest, size| {
                kvScan(
                    handle, lower, lower_len, upper, upper_len, flags, dest, size, max_rows,
                    max_value,
                )
            });
        }
        3 => {
            let (ptr, len) = s.bytes()?;
            console(ptr, len);
        }
        4 => {
            let (ptr, len) = s.bytes()?;
            abortMessage(ptr, len);
        }
        5 => {
            let id = s.u32()?;
            let mut time = 0u64;
            let result = clockTimeGet(id, &mut time);
            s.put(result as u32);
        }
        6 => {
            let len = s.u32()?.min(DEST_SIZE as u32);
            getRandom(dest(), len);
        }
        7 => setMaxCpuTime(s.u64()?),
        8 => {
            let words = s.words;
            for word in words {
                s.put64(word);
            }
            s.put(s.args_len);
        }
        9 => {
            let sender = s.u64()?;
            let service = s.u64()?;
            let method = s.u64()?;
            let (ptr, len) = s.bytes()?;
            let flags = s.u64()?;
            let dest_len = s.u32()?;
            s.answer(dest_len, true, |dest, size| {
                call(sender, service, method, ptr, len, flags, dest, size)
            });
        }
        10 => {
            let (ptr, len) = s.bytes()?;
            setRetval(ptr, len);
            s.keep_retval = true;
        }
        11 => {
            let db = s.u32()?;
            let (ptr, len) = s.bytes()?;
            let mode = s.u32()?;
            let result = kvOpen(db, ptr, len, mode);
            s.put(result);
        }
        12 => {
            let handle = s.u32()?;
            let (ptr, len) = s.bytes()?;
            let mode = s.u32()?;
            let result = kvOpenAt(handle, ptr, len, mode);
            s.put(result);
        }
        13 => kvClose(s.u32()?),
        14 => {
            let (ptr, len) = s.bytes()?;
            exportHandles(ptr, len);
        }
        15 => {
            let len = s.u32()?;
            s.answer(len, false, |dest, size| importHandles(dest, size));
        }
        16 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let (value, value_len) = s.bytes()?;
            let flags = s.u32()?;
            let result = kvPut(handle, key, key_len, value, value_len, flags);
            s.put64(result as u64);
        }
        17 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            kvRemove(handle, key, key_len);
        }
        18 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let len = s.u32()?;
            let offset = s.u32()?;
            s.answer(len, false, |dest, size| {
                kvGet(handle, key, key_len, dest, size, offset)
            });
        }
        19 => {
            let handle = s.u32()?;
            let (lower, lower_len) = s.bytes()?;
            let (upper, upper_len) = s.bytes()?;
            let flags = s.u32()?;
            let max_rows = s.u32()?;
            let result = kvRemoveRange(handle, lower, lower_len, upper, upper_len, flags, max_rows);
            s.put64(result as u64);
        }
        20 => {
            let len = s.u32()?;
            s.answer(len, false, |dest, size| kvGetStorageUsage(dest, size));
        }
        21 => ALLOC_MODE = s.u32()?,
        22 => checkoutSubjective(),
        23 => {
            let result = commitSubjective();
            s.put(result);
        }
        24 => abortSubjective(),
        25 => {
            let (ptr, len) = s.bytes()?;
            let result = socketOpen(ptr, len);
            s.put(result as u32);
        }
        26 => {
            let fd = s.u32()?;
            let (ptr, len) = s.bytes()?;
            let flags = s.u32()?;
            let result = socketSend(fd as i32, ptr, len, flags);
            s.put(result as u32);
        }
        27 => {
            let fd = s.u32()?;
            let mask = s.u32()?;
            let value = s.u32()?;
            let result = socketSetFlags(fd as i32, mask, value);
            s.put(result as u32);
        }
        28 => {
            let (ptr, len) = s.bytes()?;
            let dest_len = s.u32()?;
            s.answer(dest_len, false, |dest, size| readFile(ptr, len, dest, size));
        }
        29 => {
            let kind = s.u32()?;
            let (ptr, len) = s.bytes()?;
            emitEvent(kind, ptr, len);
        }
        30 => {
            let which = s.u32()?;
            let ptr = s.u32()? as usize as *mut u8;
            let len = s.u32()?;
            let result: i64 = match which {
                0 => {
                    console(ptr, len);
                    0
                }
                1 => importHandles(ptr, len as i32),
                2 => {
                    setRetval(ptr, len);
                    0
                }
                3 => getResult(ptr, len as i32, 0),
                4 => i64::from(clockTimeGet(0, ptr as *mut u64)),
                _ => kvGet(len, ptr, 1, dest(), 16, 0),
            };
            s.put64(result as u64);
        }
        31 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let size = s.u32()?.min(DEST_SIZE as u32);
            let byte = s.u32()? as u8;
            let fill = core::ptr::addr_of_mut!(FILL) as *mut u8;
            core::ptr::write_bytes(fill, byte, size as usize);
            kvPut(handle, key, key_len, fill, size, 0);
        }
        32 => {
            let depth = s.u32()?;
            let result = recurse(depth);
            s.put(result);
        }
        33 => match s.u32()? {
            0 => core::arch::wasm32::unreachable(),
            _ => {
                let value = core::ptr::read_volatile(0xffff_fff0usize as *const u32);
                s.put(value);
            }
        },
        34 => {
            let count = s.u32()?;
            let op = s.u32()?;
            let at = s.pos;
            for _ in 0..count {
                s.pos = at;
                step(s, op)?;
            }
        }
        35 => s.put(core::arch::wasm32::memory_size(0) as u32),
        36 => {
            let depth = s.u32()?;
            let result = deep(depth);
            s.put(result);
        }
        37 => s.alloc_form = Some(s.u32()?),
        38 => {
            let dest = s.u32()? as usize as *mut u8;
            let size = s.u32()? as i32;
            let offset = s.u32()?;
            let result = getResult(dest, size, offset);
            s.put64(result as u64);
        }
        39 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let dest = s.u32()? as usize as *mut u8;
            let size = s.u32()? as i32;
            let offset = s.u32()?;
            let result = kvGet(handle, key, key_len, dest, size, offset);
            s.put64(result as u64);
        }
        40 => s.put(ALLOCS),
        _ => return None,
    }
    Some(())
}

#[no_mangle]
pub unsafe extern "C" fn called(
    sender: u64,
    service: u64,
    method: u64,
    args: *const u8,
    args_len: u32,
) {
    let depth = DEPTH;
    if depth >= DEPTHS {
        let text = b"conformance: re-entered too deep";
        abortMessage(text.as_ptr(), text.len() as u32);
        return;
    }
    DEPTH = depth + 1;
    let out = (core::ptr::addr_of_mut!(OUT) as *mut u8).add(depth * OUT_SIZE);
    let size = args_len as usize;

    // The script is everything after the magic.
    let mut start = None;
    let mut i = 0;
    while i + MAGIC.len() <= size {
        let mut equal = true;
        let mut j = 0;
        while j < MAGIC.len() {
            if *args.add(i + j) != MAGIC[j] {
                equal = false;
                break;
            }
            j += 1;
        }
        if equal {
            start = Some(i + MAGIC.len());
            break;
        }
        i += 1;
    }
    let mut s = Script {
        data: args,
        len: size,
        pos: start.unwrap_or(size),
        out,
        out_len: 0,
        keep_retval: false,
        words: [sender, service, method],
        args_len,
        alloc_form: None,
    };
    while let Some(op) = s.u32() {
        if step(&mut s, op).is_none() {
            break;
        }
    }
    if !s.keep_retval {
        setRetval(s.out, s.out_len as u32);
    }
    DEPTH = depth;
    if depth == 0 {
        // The next action of this instance starts with the whole arena
        // (its arguments are placed after this returns).
        ARENA_USED = 0;
        ALLOC_MODE = 0;
    }
}
