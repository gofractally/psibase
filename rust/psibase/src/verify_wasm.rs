//! Stateless computation proofs. A consuming action must pin the program
//! and bind its inputs and result to the intended use. This is no signature.
use crate::{sha256, AccountNumber, Checksum256};
pub const SERVICE: AccountNumber = AccountNumber::new(crate::account_raw!("verify-wsm"));
pub const MAX_CODE: usize = 65_536;
pub const MAX_INPUT: usize = 65_536;
pub const MAX_OUTPUT: usize = 4_096;
pub const MAX_FUEL: u64 = 400_000_000;
const DOMAIN: &[u8] = b"psibase/verify-wasm/v1\0";

pub fn request_hash(code_hash: &Checksum256, input_hash: &Checksum256, fuel: u64) -> Checksum256 {
    let mut bytes = DOMAIN.to_vec();
    bytes.extend_from_slice(code_hash);
    bytes.extend_from_slice(input_hash);
    bytes.extend_from_slice(&fuel.to_le_bytes());
    sha256(&bytes)
}

pub fn claim(
    code_hash: &Checksum256,
    input_hash: &Checksum256,
    fuel: u64,
    expected_output: &[u8],
) -> [u8; 64] {
    let mut result = [0u8; 64];
    result[..32].copy_from_slice(&request_hash(code_hash, input_hash, fuel));
    result[32..].copy_from_slice(&sha256(expected_output));
    result
}

pub struct Request<'a> {
    pub code: &'a [u8],
    pub input: &'a [u8],
    pub fuel: u64,
}

impl<'a> Request<'a> {
    fn check(&self) -> Result<(), &'static str> {
        if !(1..=MAX_CODE).contains(&self.code.len())
            || self.input.len() > MAX_INPUT
            || !(1..=MAX_FUEL).contains(&self.fuel)
        {
            return Err("invalid verify-wasm resource bounds");
        }
        Ok(())
    }

    pub fn proof(&self) -> Result<Vec<u8>, &'static str> {
        self.check()?;
        let mut bytes = Vec::with_capacity(12 + self.code.len() + self.input.len());
        bytes.extend_from_slice(&self.fuel.to_le_bytes());
        bytes.extend_from_slice(&(self.code.len() as u32).to_le_bytes());
        bytes.extend_from_slice(self.code);
        bytes.extend_from_slice(self.input);
        Ok(bytes)
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, &'static str> {
        let (header, data) = bytes
            .split_at_checked(12)
            .ok_or("missing verify-wasm header")?;
        let fuel = u64::from_le_bytes(header[..8].try_into().unwrap());
        let size = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
        let (code, input) = data
            .split_at_checked(size)
            .ok_or("truncated verify-wasm module")?;
        let request = Self { code, input, fuel };
        request.check()?;
        Ok(request)
    }
}
