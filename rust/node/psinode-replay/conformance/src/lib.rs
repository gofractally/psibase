//! The native-function conformance service.
//!
//! The data of an action sent to it is `MAGIC` followed by a script: a
//! sequence of operations, each one call of a native function with the
//! arguments that follow it. The service appends what each call returned to
//! an output buffer and, at the end, makes that buffer its return value. A
//! node's trace of the action holds the return value, or the error the
//! action ended with, so two nodes that run the same script can be compared
//! call by call.
//!
//! Encodings: `u32` and `u64` are little-endian; `bytes` is a `u32` length
//! and the bytes, passed to the native function where they lie in the action.
//!
//! | Op | Arguments | Appended to the output |
//! |---|---|---|
//! | 1 getResult | dest_len u32, offset u32 | result u32, dest_len bytes of the destination (0xAA where nothing was written) |
//! | 2 getKey | dest_len u32 | result u32, dest_len bytes |
//! | 3 writeConsole | bytes | |
//! | 4 abortMessage | bytes | |
//! | 5 clockTimeGet | id u32 | result u32 |
//! | 6 getRandom | len u32 | |
//! | 7 setMaxCpuTime | ns u64 | |
//! | 8 getCurrentAction | | result u32 |
//! | 9 call | action bytes, flags u64 | result u32 |
//! | 10 setRetval | bytes | (and the output is not made the return value at the end) |
//! | 11 kvOpen | db u32, prefix bytes, mode u32 | result u32 |
//! | 12 kvOpenAt | handle u32, prefix bytes, mode u32 | result u32 |
//! | 13 kvClose | handle u32 | |
//! | 14 exportHandles | bytes | |
//! | 15 importHandles | | result u32 |
//! | 16 kvPut | handle u32, key bytes, value bytes | |
//! | 17 kvRemove | handle u32, key bytes | |
//! | 18 kvGet | handle u32, key bytes | result u32 |
//! | 19 kvGreaterEqual | handle u32, key bytes, match u32 | result u32 |
//! | 20 kvLessThan | handle u32, key bytes, match u32 | result u32 |
//! | 21 kvMax | handle u32, key bytes | result u32 |
//! | 22 checkoutSubjective | | |
//! | 23 commitSubjective | | result u32 |
//! | 24 abortSubjective | | |
//! | 25 socketOpen | bytes | result u32 |
//! | 26 socketSend | fd u32, bytes, flags u32 | result u32 |
//! | 27 socketSetFlags | fd u32, mask u32, value u32 | result u32 |
//! | 28 readFile | bytes | result u32 |
//! | 29 emitEvent | kind u32, bytes | |
//! | 30 raw span | which u32, ptr u32, len u32 | result u32: a function called with a span that is not the service's to choose: 0 writeConsole, 1 getKey, 2 setRetval, 3 getResult (offset 0), 4 clockTimeGet(0, ptr), 5 kvGet(handle = len, ptr, 1) |
//! | 31 kvPut filled | handle u32, key bytes, size u32, byte u32 | |
//! | 32 recurse | depth u32 | depth u32: recursion with a buffer in linear memory in each frame |
//! | 33 trap | which u32 | 0 unreachable, otherwise a load outside memory |
//! | 34 repeat | count u32, the next op is run this many times | |
//! | 35 memory size | | pages u32 |
//! | 36 deep | depth u32 | a number: recursion that uses no linear memory, bounded by the stack budget alone |
//!
//! A script that ends early (an op cut short) ends the action normally.

#![no_std]
#![allow(clippy::missing_safety_doc)]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

pub const MAGIC: &[u8; 8] = b"PSICONF\x01";

#[link(wasm_import_module = "env")]
extern "C" {
    fn getResult(dest: *mut u8, dest_len: u32, offset: u32) -> u32;
    fn getKey(dest: *mut u8, dest_len: u32) -> u32;
    fn writeConsole(text: *const u8, len: u32);
    fn abortMessage(text: *const u8, len: u32);
    fn clockTimeGet(id: u32, time: *mut u64) -> i32;
    fn getRandom(dest: *mut u8, len: u32);
    fn setMaxCpuTime(ns: u64);
    fn getCurrentAction() -> u32;
    fn call(action: *const u8, len: u32, flags: u64) -> u32;
    fn setRetval(data: *const u8, len: u32);
    fn kvOpen(db: u32, prefix: *const u8, len: u32, mode: u32) -> u32;
    fn kvOpenAt(handle: u32, prefix: *const u8, len: u32, mode: u32) -> u32;
    fn kvClose(handle: u32);
    fn exportHandles(data: *const u8, len: u32);
    fn importHandles() -> u32;
    fn kvPut(handle: u32, key: *const u8, key_len: u32, value: *const u8, value_len: u32);
    fn kvRemove(handle: u32, key: *const u8, key_len: u32);
    fn kvGet(handle: u32, key: *const u8, key_len: u32) -> u32;
    fn kvGreaterEqual(handle: u32, key: *const u8, key_len: u32, match_key_size: u32) -> u32;
    fn kvLessThan(handle: u32, key: *const u8, key_len: u32, match_key_size: u32) -> u32;
    fn kvMax(handle: u32, key: *const u8, key_len: u32) -> u32;
    fn checkoutSubjective();
    fn commitSubjective() -> u32;
    fn abortSubjective();
    fn socketOpen(args: *const u8, len: u32) -> i32;
    fn socketSend(fd: i32, message: *const u8, len: u32, flags: u32) -> i32;
    fn socketSetFlags(fd: i32, mask: u32, value: u32) -> i32;
    fn readFile(path: *const u8, len: u32) -> u32;
    fn emitEvent(kind: u32, event: *const u8, len: u32);
}

const DEPTHS: usize = 4;
const INPUT_SIZE: usize = 96 * 1024;
const OUT_SIZE: usize = 24 * 1024;
const DEST_SIZE: usize = 64 * 1024;

// One action and one output for each level of re-entry: a script may make
// the service call itself.
static mut INPUT: [[u8; INPUT_SIZE]; DEPTHS] = [[0; INPUT_SIZE]; DEPTHS];
static mut OUT: [[u8; OUT_SIZE]; DEPTHS] = [[0; OUT_SIZE]; DEPTHS];
static mut DEST: [u8; DEST_SIZE] = [0; DEST_SIZE];
static mut FILL: [u8; DEST_SIZE] = [0; DEST_SIZE];
static mut DEPTH: usize = 0;

struct Script {
    data: *const u8,
    len: usize,
    pos: usize,
    out: *mut u8,
    out_len: usize,
    keep_retval: bool,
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
    unsafe fn put_bytes(&mut self, ptr: *const u8, len: usize) {
        if self.out_len + len <= OUT_SIZE {
            core::ptr::copy_nonoverlapping(ptr, self.out.add(self.out_len), len);
            self.out_len += len;
        }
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

unsafe fn dest() -> *mut u8 {
    let dest = core::ptr::addr_of_mut!(DEST) as *mut u8;
    core::ptr::write_bytes(dest, 0xAA, DEST_SIZE);
    dest
}

/// Runs one operation. `None`: the script is cut short.
unsafe fn step(s: &mut Script, op: u32) -> Option<()> {
    match op {
        1 => {
            let len = s.u32()?.min(DEST_SIZE as u32);
            let offset = s.u32()?;
            let dest = dest();
            let result = getResult(dest, len, offset);
            s.put(result);
            s.put_bytes(dest, len as usize);
        }
        2 => {
            let len = s.u32()?.min(DEST_SIZE as u32);
            let dest = dest();
            let result = getKey(dest, len);
            s.put(result);
            s.put_bytes(dest, len as usize);
        }
        3 => {
            let (ptr, len) = s.bytes()?;
            writeConsole(ptr, len);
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
            let result = getCurrentAction();
            s.put(result);
        }
        9 => {
            let (ptr, len) = s.bytes()?;
            let flags = s.u64()?;
            let result = call(ptr, len, flags);
            s.put(result);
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
            let result = importHandles();
            s.put(result);
        }
        16 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let (value, value_len) = s.bytes()?;
            kvPut(handle, key, key_len, value, value_len);
        }
        17 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            kvRemove(handle, key, key_len);
        }
        18 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let result = kvGet(handle, key, key_len);
            s.put(result);
        }
        19 | 20 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let match_key_size = s.u32()?;
            let result = if op == 19 {
                kvGreaterEqual(handle, key, key_len, match_key_size)
            } else {
                kvLessThan(handle, key, key_len, match_key_size)
            };
            s.put(result);
        }
        21 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let result = kvMax(handle, key, key_len);
            s.put(result);
        }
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
            let result = readFile(ptr, len);
            s.put(result);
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
            let result = match which {
                0 => {
                    writeConsole(ptr, len);
                    0
                }
                1 => getKey(ptr, len),
                2 => {
                    setRetval(ptr, len);
                    0
                }
                3 => getResult(ptr, len, 0),
                4 => clockTimeGet(0, ptr as *mut u64) as u32,
                _ => kvGet(len, ptr, 1),
            };
            s.put(result);
        }
        31 => {
            let handle = s.u32()?;
            let (key, key_len) = s.bytes()?;
            let size = s.u32()?.min(DEST_SIZE as u32);
            let byte = s.u32()? as u8;
            let fill = core::ptr::addr_of_mut!(FILL) as *mut u8;
            core::ptr::write_bytes(fill, byte, size as usize);
            kvPut(handle, key, key_len, fill, size);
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
        _ => return None,
    }
    Some(())
}

#[no_mangle]
pub unsafe extern "C" fn start(_this_service: u64) {}

#[no_mangle]
pub unsafe extern "C" fn called(_this_service: u64, _sender: u64) {
    let depth = DEPTH;
    if depth >= DEPTHS {
        let text = b"conformance: re-entered too deep";
        abortMessage(text.as_ptr(), text.len() as u32);
        return;
    }
    DEPTH = depth + 1;
    let input = (core::ptr::addr_of_mut!(INPUT) as *mut u8).add(depth * INPUT_SIZE);
    let out = (core::ptr::addr_of_mut!(OUT) as *mut u8).add(depth * OUT_SIZE);
    let size = getCurrentAction() as usize;
    let size = size.min(INPUT_SIZE);
    getResult(input, size as u32, 0);

    // The script is the action's data, which is the last member of the
    // packed action: everything after the magic.
    let mut start = None;
    let mut i = 0;
    while i + MAGIC.len() <= size {
        let mut equal = true;
        let mut j = 0;
        while j < MAGIC.len() {
            if *input.add(i + j) != MAGIC[j] {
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
        data: input,
        len: size,
        pos: start.unwrap_or(size),
        out,
        out_len: 0,
        keep_retval: false,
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
}
