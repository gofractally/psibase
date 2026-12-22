//! TEST TOOL. The two commands of a walk: give an address ETH, give an
//! address coins. Each is an ordinary transaction of the funded account,
//! signed here with the key its caller keeps and sent to the node as any
//! wallet would send it (`eth_sendRawTransaction`): the node has no door
//! that makes money from nothing.
use crate::http::call;
use ethbridge_fixtures::{
    abi,
    chain::{sign, Key, Tx},
};
use revm::primitives::{Address, U256};
use serde_json::{json, Value};

/// What was given: the transaction's hash, and the block it is in.
#[derive(Debug)]
pub struct Given {
    pub hash: String,
    pub block: u64,
}

fn hex_of(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}
fn number(value: &Value, what: &str) -> Result<u64, String> {
    value
        .as_str()
        .and_then(|text| u64::from_str_radix(text.strip_prefix("0x")?, 16).ok())
        .ok_or(format!("the node did not say {what}"))
}

/// Sends one transaction of `key` and waits for nothing: the node has run
/// it when it answers. `Err`: it was refused, or it failed.
fn send(port: u16, tx: Tx) -> Result<Given, String> {
    let chain_id = number(&call(port, "eth_chainId", json!([]))?, "its chain id")?;
    let nonce = number(
        &call(
            port,
            "eth_getTransactionCount",
            json!([hex_of(tx.from.address.as_slice()), "pending"]),
        )?,
        "the account's nonce",
    )?;
    let raw = sign(chain_id, nonce, &tx);
    let hash = call(port, "eth_sendRawTransaction", json!([hex_of(&raw)]))?;
    let receipt = call(port, "eth_getTransactionReceipt", json!([hash]))?;
    if receipt["status"] != "0x1" {
        return Err("the transaction was run and failed: nothing was given".to_string());
    }
    Ok(Given {
        hash: hash.as_str().unwrap_or_default().to_string(),
        block: number(&receipt["blockNumber"], "the block")?,
    })
}

/// Gives `to` `wei` of the funded account's ETH.
pub fn eth(port: u16, key: &Key, to: Address, wei: U256) -> Result<Given, String> {
    send(port, Tx::call(key, to, vec![]).value(wei))
}

/// Gives `to` `units` (the coin's smallest unit) of the funded account's
/// coins of the contract `coin`: the coin's own `transfer`.
pub fn coins(
    port: u16,
    key: &Key,
    coin: Address,
    to: Address,
    units: U256,
) -> Result<Given, String> {
    let transfer = abi::call(
        "transfer(address,uint256)",
        &[abi::address(to), abi::uint(units)],
    );
    send(port, Tx::call(key, coin, transfer))
}
