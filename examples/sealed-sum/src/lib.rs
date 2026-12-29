//! An example SEALED MODULE for the vault's sealed run
//! (packages/user/Vault/README.md, "Sealed runs").
//!
//! It keeps amounts. The vault opens the records this module sealed, hands
//! them to `run` with the caller's public arguments, seals what `run` says
//! to seal, and answers the public result. The module never sees a key, and
//! what it sealed opens for no other module: the vault's key is made from
//! the SHA-256 of this module's bytes.
//!
//! ```text
//! imports: sealed.random(ptr: u32, len: u32)
//! exports: memory                                   (states its most: 256 pages)
//!          alloc(len: u32) -> u32                   (0: no room; there is no free)
//!          version() -> u32                         (1)
//!          run(method, method_len, input, input_len) -> u64
//! result:  (ptr << 32) | len of the output, or a refusal: ptr = 0 and len = the code
//! input:   u32le(count) || count x (u32le(len) || opened record) || arguments
//! output:  u32le(count) || count x (u32le(len) || record to seal) || public result
//! ```
//!
//! The vault makes a fresh instance for every call: nothing is kept in
//! memory from one call to the next.
//!
//! | Method  | Opened records | Arguments        | Records to seal        | Public result       |
//! |---------|----------------|------------------|------------------------|---------------------|
//! | `put`   | none           | an amount, u64le | one, holding the amount | the record's id     |
//! | `sum`   | any number     | none             | none                   | their sum, u64le    |
//! | `merge` | any number     | none             | one, holding their sum | the new record's id |
//!
//! A record is the amount (8 bytes, little-endian) and an id (8 random
//! bytes).

/// The interface version `version()` answers.
pub const VERSION: u32 = 1;
/// An amount and an id.
pub const RECORD_SIZE: usize = 16;

/// Why a call was refused: the code the caller is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Refusal {
    /// The method is not one of this module's.
    Method = 1,
    /// The input is not a list of records and arguments, or the arguments
    /// are not what the method takes.
    Input = 2,
    /// An opened record is not one this module seals.
    Record = 3,
    /// The sum does not fit 64 bits.
    Overflow = 4,
}

/// The opened records and the arguments of a call.
pub struct Input<'a> {
    pub records: Vec<&'a [u8]>,
    pub args: &'a [u8],
}

/// Reads a call's input.
pub fn unpack(input: &[u8]) -> Option<Input<'_>> {
    let take = |from: &mut &'_ [u8]| -> Option<usize> {
        let (length, rest) = from.split_first_chunk::<4>()?;
        *from = rest;
        Some(u32::from_le_bytes(*length) as usize)
    };
    let mut rest = input;
    let count = take(&mut rest)?;
    let mut records = Vec::new();
    for _ in 0..count {
        let length = take(&mut rest)?;
        if length > rest.len() {
            return None;
        }
        let (record, after) = rest.split_at(length);
        records.push(record);
        rest = after;
    }
    Some(Input {
        records,
        args: rest,
    })
}

/// Writes a call's output: the records to seal, then the public result.
pub fn pack(records: &[&[u8]], result: &[u8]) -> Vec<u8> {
    let mut output = (records.len() as u32).to_le_bytes().to_vec();
    for record in records {
        output.extend_from_slice(&(record.len() as u32).to_le_bytes());
        output.extend_from_slice(record);
    }
    output.extend_from_slice(result);
    output
}

fn amount_of(record: &[u8]) -> Result<u64, Refusal> {
    let record: &[u8; RECORD_SIZE] = record.try_into().map_err(|_| Refusal::Record)?;
    Ok(u64::from_le_bytes(*record.first_chunk::<8>().unwrap()))
}

fn sum_of(records: &[&[u8]]) -> Result<u64, Refusal> {
    records.iter().try_fold(0u64, |sum, record| {
        sum.checked_add(amount_of(record)?).ok_or(Refusal::Overflow)
    })
}

/// A new record of `amount`, and its id.
fn record_of(amount: u64, random: &mut dyn FnMut(&mut [u8])) -> ([u8; RECORD_SIZE], [u8; 8]) {
    let mut id = [0u8; 8];
    random(&mut id);
    let mut record = [0u8; RECORD_SIZE];
    record[..8].copy_from_slice(&amount.to_le_bytes());
    record[8..].copy_from_slice(&id);
    (record, id)
}

/// One call: `method` on `input`, with `random` filling what it is handed.
/// The answer is the call's output.
pub fn answer(
    method: &[u8],
    input: &[u8],
    random: &mut dyn FnMut(&mut [u8]),
) -> Result<Vec<u8>, Refusal> {
    let Input { records, args } = unpack(input).ok_or(Refusal::Input)?;
    match method {
        b"put" => {
            let amount: [u8; 8] = args.try_into().map_err(|_| Refusal::Input)?;
            if !records.is_empty() {
                return Err(Refusal::Input);
            }
            let (record, id) = record_of(u64::from_le_bytes(amount), random);
            Ok(pack(&[&record], &id))
        }
        b"sum" if args.is_empty() => Ok(pack(&[], &sum_of(&records)?.to_le_bytes())),
        b"merge" if args.is_empty() => {
            let (record, id) = record_of(sum_of(&records)?, random);
            Ok(pack(&[&record], &id))
        }
        b"sum" | b"merge" => Err(Refusal::Input),
        _ => Err(Refusal::Method),
    }
}

#[cfg(target_family = "wasm")]
mod exports {
    use super::{answer, VERSION};
    use std::alloc::{alloc as allocate, Layout};

    #[link(wasm_import_module = "sealed")]
    extern "C" {
        fn random(ptr: *mut u8, len: u32);
    }

    #[no_mangle]
    pub extern "C" fn alloc(len: u32) -> u32 {
        match Layout::from_size_align(len.max(1) as usize, 1) {
            Ok(layout) => unsafe { allocate(layout) as u32 },
            Err(_) => 0,
        }
    }

    #[no_mangle]
    pub extern "C" fn version() -> u32 {
        VERSION
    }

    /// # Safety
    /// `method` and `input` are what the loader wrote into memory it got
    /// from `alloc`, of the lengths it states.
    #[no_mangle]
    pub unsafe extern "C" fn run(
        method: *const u8,
        method_len: u32,
        input: *const u8,
        input_len: u32,
    ) -> u64 {
        let method = core::slice::from_raw_parts(method, method_len as usize);
        let input = core::slice::from_raw_parts(input, input_len as usize);
        let mut fill = |into: &mut [u8]| unsafe { random(into.as_mut_ptr(), into.len() as u32) };
        match answer(method, input, &mut fill) {
            Ok(output) => {
                let output = output.leak();
                ((output.as_ptr() as u64) << 32) | output.len() as u64
            }
            Err(refusal) => refusal as u64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counting(into: &mut [u8]) {
        for (i, byte) in into.iter_mut().enumerate() {
            *byte = i as u8 + 1;
        }
    }

    fn record(amount: u64) -> Vec<u8> {
        let mut record = amount.to_le_bytes().to_vec();
        record.extend_from_slice(&[9; 8]);
        record
    }

    fn call(method: &str, records: &[Vec<u8>], args: &[u8]) -> Result<Vec<u8>, Refusal> {
        let records: Vec<&[u8]> = records.iter().map(|record| &record[..]).collect();
        answer(method.as_bytes(), &pack(&records, args), &mut counting)
    }

    #[test]
    fn the_packing_reads_back_as_it_was_written() {
        let packed = pack(&[&[1, 2, 3], &[], &[9]], &[7, 7]);
        assert_eq!(
            packed,
            [3, 0, 0, 0, 3, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 1, 0, 0, 0, 9, 7, 7]
        );
        let read = unpack(&packed).unwrap();
        assert_eq!(read.records, [&[1u8, 2, 3][..], &[], &[9]]);
        assert_eq!(read.args, [7, 7]);
        assert!(unpack(&[1, 0, 0]).is_none());
        assert!(unpack(&[1, 0, 0, 0, 2, 0, 0, 0, 5]).is_none());
    }

    #[test]
    fn put_seals_one_record_of_the_amount_and_answers_its_id() {
        let output = call("put", &[], &250u64.to_le_bytes()).unwrap();
        let said = unpack(&output).unwrap();
        assert_eq!(said.records.len(), 1);
        assert_eq!(amount_of(said.records[0]), Ok(250));
        assert_eq!(said.args, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(&said.records[0][8..], said.args);
    }

    #[test]
    fn sum_answers_the_sum_of_the_opened_records_and_seals_nothing() {
        let output = call("sum", &[record(250), record(1), record(49)], &[]).unwrap();
        assert_eq!(output, pack(&[], &300u64.to_le_bytes()));
        assert_eq!(
            call("sum", &[], &[]).unwrap(),
            pack(&[], &0u64.to_le_bytes())
        );
    }

    #[test]
    fn merge_seals_one_record_of_the_sum() {
        let output = call("merge", &[record(250), record(50)], &[]).unwrap();
        let said = unpack(&output).unwrap();
        assert_eq!(said.records.len(), 1);
        assert_eq!(amount_of(said.records[0]), Ok(300));
    }

    #[test]
    fn what_is_not_a_call_of_this_module_is_refused_with_its_code() {
        assert_eq!(call("take", &[], &[]), Err(Refusal::Method));
        assert_eq!(call("put", &[], &[1, 2, 3]), Err(Refusal::Input));
        assert_eq!(
            call("put", &[record(1)], &5u64.to_le_bytes()),
            Err(Refusal::Input)
        );
        assert_eq!(call("sum", &[], &[1]), Err(Refusal::Input));
        assert_eq!(call("sum", &[vec![1, 2, 3]], &[]), Err(Refusal::Record));
        assert_eq!(
            call("sum", &[record(u64::MAX), record(1)], &[]),
            Err(Refusal::Overflow)
        );
        assert_eq!(
            answer(b"sum", &[5, 0, 0, 0], &mut counting),
            Err(Refusal::Input)
        );
    }
}
