//! `headerValidation.hpp`: maintains the auth-service database, the small
//! database that holds only what verifies block signatures: the `CodeRow`s
//! (flag `isVerify` alone) and `CodeByHashRow`s of the verify services named
//! in the header chain, and the wasm configuration of proofs. It is advanced
//! only by `newConsensus` and `authCode` in headers, so a light client can
//! maintain it.
//!
//! (The plan puts this in `rust/psibase`. It is here because it is written
//! against the node's `Database`; the C++ template has one other user, the
//! light validator of the snapshot tools, which is not ported.)

use crate::db::Database;
use crate::error::{check, Error, Result};
use psibase as nt;
use psibase::{
    AccountNumber, BlockHeaderAuthAccount, BlockHeaderCode, BlockHeaderWasmConfig, CodeByHashRow,
    CodeRow, WasmConfigRow,
};

type CodeKey = (nt::NativeTable, nt::NativeIndex, psibase::Checksum256, u8, u8);

/// `std::ranges::set_difference` over sorted ranges, as the algorithm is
/// written (the inputs are sorted by construction; if one were not, this
/// gives what the C++ gives).
fn set_difference<T: Ord + Clone>(a: &[T], b: &[T]) -> Vec<T> {
    let mut result = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() {
        if j == b.len() {
            result.extend_from_slice(&a[i..]);
            break;
        }
        if a[i] < b[j] {
            result.push(a[i].clone());
            i += 1;
        } else {
            if !(b[j] < a[i]) {
                i += 1;
            }
            j += 1;
        }
    }
    result
}

/// `std::ranges::includes` over sorted ranges.
fn includes<T: Ord>(a: &[T], b: &[T]) -> bool {
    let (mut i, mut j) = (0, 0);
    while j < b.len() {
        if i == a.len() || b[j] < a[i] {
            return false;
        }
        if !(a[i] < b[j]) {
            j += 1;
        }
        i += 1;
    }
    true
}

pub fn write_code(db: &Database, accounts: &[BlockHeaderAuthAccount]) -> Result<()> {
    for account in accounts {
        let row = CodeRow {
            codeNum: account.codeNum,
            flags: CodeRow::IS_VERIFY,
            codeHash: account.codeHash,
            vmType: account.vmType,
            vmVersion: account.vmVersion,
        };
        db.kv_put(CodeRow::DB, &row.key(), &row)?;
    }
    Ok(())
}

pub fn update_code(
    db: &Database,
    old_services: &[BlockHeaderAuthAccount],
    services: &[BlockHeaderAuthAccount],
) -> Result<()> {
    let old: Vec<AccountNumber> = old_services.iter().map(|s| s.codeNum).collect();
    let new: Vec<AccountNumber> = services.iter().map(|s| s.codeNum).collect();
    for account in set_difference(&old, &new) {
        db.kv_remove(CodeRow::DB, &nt::code_key(account))?;
    }
    write_code(db, services)
}

/// C++ `makeCodeIndex`: the code of a header by the key of its row, sorted,
/// the first of equal keys kept.
fn make_code_index(auth_code: &[BlockHeaderCode]) -> Vec<(CodeKey, &BlockHeaderCode)> {
    let mut seq: Vec<(CodeKey, &BlockHeaderCode)> = auth_code
        .iter()
        .map(|code| {
            let code_hash = psibase::sha256(&code.code);
            (
                nt::code_by_hash_key(&code_hash, code.vmType, code.vmVersion),
                code,
            )
        })
        .collect();
    seq.sort_by_key(|entry| entry.0);
    seq.dedup_by(|later, first| later.0 == first.0);
    seq
}

pub fn copy_code_by_hash(
    dest: &Database,
    src: &Database,
    services: &[BlockHeaderAuthAccount],
) -> Result<()> {
    for key in nt::get_code_keys(services) {
        match src.kv_get::<CodeByHashRow, _>(CodeByHashRow::DB, &key)? {
            Some(row) => dest.kv_put(CodeByHashRow::DB, &key, &row)?,
            None => return Err(Error::msg("Missing code for auth service")),
        }
    }
    Ok(())
}

pub fn update_code_by_hash(
    db: &Database,
    old_services: &[BlockHeaderAuthAccount],
    new_services: &[BlockHeaderAuthAccount],
    auth_code: &[BlockHeaderCode],
) -> Result<()> {
    let prev_keys = nt::get_code_keys(old_services);
    let next_keys = nt::get_code_keys(new_services);
    let removed = set_difference(&prev_keys, &next_keys);
    let added = set_difference(&next_keys, &prev_keys);
    let code = make_code_index(auth_code);
    let code_keys: Vec<CodeKey> = code.iter().map(|(key, _)| *key).collect();
    check(includes(&next_keys, &code_keys), "Wrong code")?;
    for r in &removed {
        db.kv_remove(CodeByHashRow::DB, r)?;
    }
    for a in &added {
        let Ok(at) = code.binary_search_by(|(key, _)| key.cmp(a)) else {
            return Err(Error::msg("Missing required code"));
        };
        let row = CodeByHashRow {
            codeHash: a.2,
            vmType: a.3,
            vmVersion: a.4,
            code: code[at].1.code.clone(),
        };
        db.kv_put(CodeByHashRow::DB, a, &row)?;
    }
    Ok(())
}

pub fn write_wasm_config(dest: &Database, wasm_config: &BlockHeaderWasmConfig) -> Result<()> {
    let row = WasmConfigRow {
        numExecutionMemories: wasm_config.numExecutionMemories,
        vmOptions: wasm_config.vmOptions.clone(),
    };
    dest.kv_put(
        WasmConfigRow::DB,
        &WasmConfigRow::key(nt::PROOF_WASM_CONFIG_TABLE),
        &row,
    )?;
    Ok(())
}

pub fn copy_services(
    dest: &Database,
    src: &Database,
    services: &[BlockHeaderAuthAccount],
    wasm_config: &BlockHeaderWasmConfig,
) -> Result<()> {
    copy_code_by_hash(dest, src, services)?;
    write_code(dest, services)?;
    write_wasm_config(dest, wasm_config)
}

pub fn update_services(
    db: &Database,
    old_services: &[BlockHeaderAuthAccount],
    old_wasm_config: &BlockHeaderWasmConfig,
    new_services: &[BlockHeaderAuthAccount],
    new_wasm_config: &BlockHeaderWasmConfig,
    auth_code: &[BlockHeaderCode],
) -> Result<()> {
    update_code_by_hash(db, old_services, new_services, auth_code)?;
    update_code(db, old_services, new_services)?;
    if old_wasm_config != new_wasm_config {
        write_wasm_config(db, new_wasm_config)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_range_algorithms() {
        assert_eq!(set_difference(&[1, 2, 3, 5], &[2, 4, 5]), vec![1, 3]);
        assert_eq!(set_difference::<u8>(&[], &[1]), Vec::<u8>::new());
        assert_eq!(set_difference(&[1, 2], &[]), vec![1, 2]);
        assert!(includes(&[1, 2, 3], &[1, 3]));
        assert!(includes::<u8>(&[1], &[]));
        assert!(!includes(&[1, 3], &[2]));
        assert!(!includes(&[1], &[1, 2]));
    }
}
