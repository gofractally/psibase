//! Dumps databases of a psinode database directory, under the C++ `psitest`.
//!
//! Output: the snapshot file header (`magic`, `version`), then for every row
//! `db u32, key size u32, key, value size u32, value`, little-endian: the
//! format `psinode-difftest`'s `snapshot_file` reads. There is no footer.
//!
//! The imports are those `programs/psitest/main.cpp` registers in module
//! `psibase`; `openChain` takes the WASI open flags and rights, as the C++
//! `TestChain(path, O_RDONLY)` passes them.

#[link(wasm_import_module = "psibase")]
extern "C" {
    fn openChain(
        path: *const u8,
        path_len: u32,
        oflags: u32,
        fs_rights_base: u64,
        config: *const u8,
    ) -> u32;
    fn kvGreaterEqual(chain: u32, db: u32, key: *const u8, key_len: u32, match_key_size: u32) -> u32;
    fn getResult(dest: *mut u8, dest_size: u32, offset: u32) -> u32;
    fn getKey(dest: *mut u8, dest_size: u32) -> u32;
}

const WASI_RIGHTS_FD_READ: u64 = 2;
const MAGIC: u32 = 0x7388_cf00;
// native, prevAuthServices, nativeSubjective
const DEFAULT_DBS: [u32; 3] = [2, 5, 65];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: psitest state-dump.wasm DATABASE OUT [DB-NUMBER ...]");
        std::process::exit(2);
    }
    let dbs: Vec<u32> = if args.len() > 3 {
        args[3..].iter().map(|a| a.parse().expect("db number")).collect()
    } else {
        DEFAULT_DBS.to_vec()
    };
    let path = args[1].as_bytes();
    let chain = unsafe {
        openChain(
            path.as_ptr(),
            path.len() as u32,
            0,
            WASI_RIGHTS_FD_READ,
            std::ptr::null(),
        )
    };
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let mut rows = 0u64;
    for db in dbs {
        let mut key: Vec<u8> = Vec::new();
        loop {
            let size = unsafe { kvGreaterEqual(chain, db, key.as_ptr(), key.len() as u32, 0) };
            if size == u32::MAX {
                break;
            }
            let mut value = vec![0u8; size as usize];
            unsafe { getResult(value.as_mut_ptr(), size, 0) };
            let key_size = unsafe { getKey(std::ptr::null_mut(), 0) };
            key.resize(key_size as usize, 0);
            unsafe { getKey(key.as_mut_ptr(), key_size) };
            out.extend_from_slice(&db.to_le_bytes());
            out.extend_from_slice(&key_size.to_le_bytes());
            out.extend_from_slice(&key);
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&value);
            rows += 1;
            // The next key in order: this one with a zero byte appended.
            key.push(0);
        }
    }
    std::fs::write(&args[2], &out).expect("write");
    eprintln!("state-dump: {} rows, {} bytes", rows, out.len());
}
