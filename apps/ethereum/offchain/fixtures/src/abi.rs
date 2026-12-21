//! The Solidity ABI encoding of a call's arguments: enough of it for the
//! contracts the tests run.
use revm::primitives::{keccak256, Address, B256, U256};

pub enum Value {
    /// Any type that fills one word: an integer, an address, `bytes32`.
    Word([u8; 32]),
    /// `bytes`.
    Bytes(Vec<u8>),
    /// `T[]`.
    Array(Vec<Value>),
    /// `T[k]`, or a tuple.
    Fixed(Vec<Value>),
}

pub fn uint(n: impl TryInto<U256>) -> Value {
    Value::Word(
        n.try_into()
            .ok()
            .expect("an unsigned integer")
            .to_be_bytes(),
    )
}
pub fn address(a: Address) -> Value {
    Value::Word(a.into_word().0)
}
pub fn bytes32(b: B256) -> Value {
    Value::Word(b.0)
}

impl Value {
    fn is_dynamic(&self) -> bool {
        match self {
            Value::Word(_) => false,
            Value::Bytes(_) | Value::Array(_) => true,
            Value::Fixed(members) => members.iter().any(Value::is_dynamic),
        }
    }
    fn encode(&self) -> Vec<u8> {
        match self {
            Value::Word(word) => word.to_vec(),
            Value::Bytes(bytes) => {
                let mut out = U256::from(bytes.len()).to_be_bytes::<32>().to_vec();
                out.extend_from_slice(bytes);
                out.resize(32 + bytes.len().next_multiple_of(32), 0);
                out
            }
            Value::Array(members) => {
                let mut out = U256::from(members.len()).to_be_bytes::<32>().to_vec();
                out.extend_from_slice(&tuple(members));
                out
            }
            Value::Fixed(members) => tuple(members),
        }
    }
}

/// The encoding of `values` as a tuple: what follows a call's selector, and
/// what follows a contract's creation code as its constructor's arguments.
pub fn tuple(values: &[Value]) -> Vec<u8> {
    let encoded: Vec<Vec<u8>> = values.iter().map(Value::encode).collect();
    let heads: usize = values
        .iter()
        .zip(&encoded)
        .map(|(value, bytes)| if value.is_dynamic() { 32 } else { bytes.len() })
        .sum();
    let (mut head, mut tail) = (vec![], vec![]);
    for (value, bytes) in values.iter().zip(&encoded) {
        if value.is_dynamic() {
            head.extend_from_slice(&U256::from(heads + tail.len()).to_be_bytes::<32>());
            tail.extend_from_slice(bytes);
        } else {
            head.extend_from_slice(bytes);
        }
    }
    head.extend_from_slice(&tail);
    head
}

/// The first four bytes of a call: `signature` is `name(type,type)`.
pub fn selector(signature: &str) -> [u8; 4] {
    keccak256(signature.as_bytes())[..4].try_into().unwrap()
}

/// The data of a call of `signature` with `arguments`.
pub fn call(signature: &str, arguments: &[Value]) -> Vec<u8> {
    let mut data = selector(signature).to_vec();
    data.extend_from_slice(&tuple(arguments));
    data
}

/// The topic of an event: `signature` is `Name(type,type)`.
pub fn topic(signature: &str) -> B256 {
    keccak256(signature.as_bytes())
}
