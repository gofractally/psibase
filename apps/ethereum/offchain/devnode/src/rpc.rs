//! TEST TOOL. Ethereum's JSON-RPC, as much of it as a wallet asks: one
//! request, or a batch of them, in; the answer, or the answers in the same
//! order, out.
//!
//! State (a balance, a nonce, a call, an estimate) is the latest only: a
//! request that names an older block is refused in words rather than
//! answered with the wrong state.
use crate::node::Node;
use ethbridge_fixtures::chain::{decode, next_base_fee, Block, Signed, BLOCK_GAS, TIP};
use revm::{
    context_interface::result::ExecutionResult,
    primitives::{alloy_primitives::logs_bloom, Address, B256, U256},
};
use serde_json::{json, Value};

/// A refusal: JSON-RPC's `error`.
#[derive(Debug)]
pub struct Fault {
    pub code: i64,
    pub message: String,
    /// The data of a revert, in hex.
    pub data: Option<String>,
}
/// The request is not one this method takes.
fn invalid(message: impl Into<String>) -> Fault {
    Fault {
        code: -32602,
        message: message.into(),
        data: None,
    }
}
/// The node will not do it.
fn refused(message: impl Into<String>) -> Fault {
    Fault {
        code: -32000,
        message: message.into(),
        data: None,
    }
}

/// The most requests one batch may hold.
pub const BATCH: usize = 1000;

/// Answers the body of one HTTP request. `now`: seconds, the date of a
/// block this request makes.
pub fn handle(node: &mut Node, body: &[u8], now: u64) -> Vec<u8> {
    let answer = match serde_json::from_slice::<Value>(body) {
        Err(_) => failure(Value::Null, -32700, "the request is not JSON"),
        Ok(Value::Array(requests)) if requests.is_empty() => {
            failure(Value::Null, -32600, "an empty batch")
        }
        Ok(Value::Array(requests)) if requests.len() > BATCH => failure(
            Value::Null,
            -32600,
            &format!("a batch holds at most {BATCH} requests"),
        ),
        Ok(Value::Array(requests)) => {
            Value::Array(requests.iter().map(|r| one(node, r, now)).collect())
        }
        Ok(request) => one(node, &request, now),
    };
    serde_json::to_vec(&answer).expect("an answer is JSON")
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn one(node: &mut Node, request: &Value, now: u64) -> Value {
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        return failure(id, -32600, "a request names its method");
    };
    let none = vec![];
    let params = match request.get("params") {
        None | Some(Value::Null) => &none,
        Some(Value::Array(params)) => params,
        Some(_) => return failure(id, -32602, "params is a list"),
    };
    match call(node, method, params, now) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(fault) => {
            let mut error = json!({ "code": fault.code, "message": fault.message });
            if let Some(data) = fault.data {
                error["data"] = Value::String(data);
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": error })
        }
    }
}

/// The methods. Every one a wallet's read, quote or send asks for.
pub const METHODS: [&str; 15] = [
    "eth_chainId",
    "eth_blockNumber",
    "eth_getBalance",
    "eth_getTransactionCount",
    "eth_call",
    "eth_estimateGas",
    "eth_gasPrice",
    "eth_maxPriorityFeePerGas",
    "eth_feeHistory",
    "eth_sendRawTransaction",
    "eth_getTransactionReceipt",
    "eth_getTransactionByHash",
    "eth_getBlockByNumber",
    "eth_getBlockByHash",
    "eth_getLogs",
];

fn call(node: &mut Node, method: &str, params: &[Value], now: u64) -> Result<Value, Fault> {
    let param = |n: usize| {
        params
            .get(n)
            .ok_or_else(|| invalid(format!("{method} takes more than {n} parameters")))
    };
    let head = node.chain.head();
    // What the next block's base fee will be: the fee a transaction sent
    // now has to cover.
    let next_base = next_base_fee(head.gas_used, head.base_fee);
    Ok(match method {
        "eth_chainId" => quantity(node.chain.chain_id),
        "eth_blockNumber" => quantity(head.number),
        "eth_getBalance" => {
            let address = address(param(0)?)?;
            latest(node, params.get(1))?;
            quantity(node.chain.balance(address))
        }
        "eth_getTransactionCount" => {
            let address = address(param(0)?)?;
            latest(node, params.get(1))?;
            quantity(node.chain.nonce(address))
        }
        "eth_call" => {
            let result = simulate(node, param(0)?, params.get(1))?;
            match result {
                ExecutionResult::Success { output, .. } => data(output.data()),
                failed => return Err(reverted(&failed)),
            }
        }
        // What the call spends before any refund, run with a whole block's
        // gas: the limit that covers it when it calls nothing that itself
        // needs gas left over. (A real node searches for the least limit
        // that succeeds; for a transfer of ETH or of a coin the two agree.)
        "eth_estimateGas" => {
            let result = simulate(node, param(0)?, params.get(1))?;
            match result {
                ExecutionResult::Success { gas, .. } => quantity(gas.total_gas_spent()),
                failed => return Err(reverted(&failed)),
            }
        }
        "eth_gasPrice" => quantity(next_base + TIP),
        "eth_maxPriorityFeePerGas" => quantity(TIP),
        "eth_feeHistory" => fee_history(node, param(0)?, param(1)?, params.get(2))?,
        "eth_sendRawTransaction" => {
            let raw = bytes(param(0)?)?;
            data(node.send(&raw, now).map_err(refused)?.as_slice())
        }
        "eth_getTransactionReceipt" => match node.find(hash(param(0)?)?) {
            Some((block, place)) => receipt(block, place),
            None => Value::Null,
        },
        "eth_getTransactionByHash" => match node.find(hash(param(0)?)?) {
            Some((block, place)) => transaction(block, place),
            None => Value::Null,
        },
        "eth_getBlockByNumber" | "eth_getBlockByHash" => {
            let full = match params.get(1) {
                None => false,
                Some(Value::Bool(full)) => *full,
                Some(_) => return Err(invalid("the second parameter is true or false")),
            };
            let found = match method {
                "eth_getBlockByNumber" => {
                    number(node, param(0)?)?.map(|number| &node.chain.blocks[number as usize])
                }
                _ => {
                    let hash = hash(param(0)?)?;
                    node.chain.blocks.iter().find(|block| block.hash == hash)
                }
            };
            match found {
                Some(found) => block(found, full),
                None => Value::Null,
            }
        }
        "eth_getLogs" => logs(node, param(0)?)?,
        _ => {
            return Err(Fault {
                code: -32601,
                message: format!("this node has no method {method}"),
                data: None,
            })
        }
    })
}

// ---------------------------------------------------------------------------
// What a request says.

fn text(value: &Value) -> Result<&str, Fault> {
    value
        .as_str()
        .and_then(|text| text.strip_prefix("0x"))
        .ok_or_else(|| invalid("a value is text that starts 0x"))
}
/// A QUANTITY: hex with no leading zero ("0x0" is zero).
fn amount(value: &Value) -> Result<U256, Fault> {
    let digits = text(value)?;
    if digits.is_empty() || digits.len() > 64 || (digits.len() > 1 && digits.starts_with('0')) {
        return Err(invalid("a quantity is hex without leading zeros"));
    }
    U256::from_str_radix(digits, 16).map_err(|_| invalid("a quantity is hex"))
}
fn bytes(value: &Value) -> Result<Vec<u8>, Fault> {
    hex::decode(text(value)?).map_err(|_| invalid("data is hex, two digits a byte"))
}
fn address(value: &Value) -> Result<Address, Fault> {
    match bytes(value)? {
        bytes if bytes.len() == 20 => Ok(Address::from_slice(&bytes)),
        _ => Err(invalid("an address is 20 bytes")),
    }
}
fn hash(value: &Value) -> Result<B256, Fault> {
    match bytes(value)? {
        bytes if bytes.len() == 32 => Ok(B256::from_slice(&bytes)),
        _ => Err(invalid("a hash is 32 bytes")),
    }
}
/// The block a parameter names: a tag, or a number. None: it is not made
/// yet. Every tag but `earliest` is the head: nothing here is pending, and
/// nothing is more final than anything else.
fn number(node: &Node, value: &Value) -> Result<Option<u64>, Fault> {
    let head = node.chain.head().number;
    Ok(match value.as_str() {
        Some("latest" | "pending" | "safe" | "finalized") => Some(head),
        Some("earliest") => Some(0),
        _ => Some(amount(value)?)
            .filter(|n| *n <= U256::from(head))
            .map(|n| n.to::<u64>()),
    })
}
/// State is asked of the head only.
fn latest(node: &Node, value: Option<&Value>) -> Result<(), Fault> {
    let head = node.chain.head().number;
    match value {
        None | Some(Value::Null) => Ok(()),
        Some(value) if number(node, value)? == Some(head) => Ok(()),
        Some(_) => Err(refused(
            "this node keeps the latest state only: ask of the latest block",
        )),
    }
}

/// Runs the call of a request without keeping it.
fn simulate(node: &Node, call: &Value, at: Option<&Value>) -> Result<ExecutionResult, Fault> {
    latest(node, at)?;
    let call = call
        .as_object()
        .ok_or_else(|| invalid("a call is an object"))?;
    let given = |name: &str| call.get(name).filter(|value| !value.is_null());
    let from = given("from").map(address).transpose()?;
    let to = given("to").map(address).transpose()?;
    let value = given("value").map(amount).transpose()?;
    let input = given("input").or(given("data")).map(bytes).transpose()?;
    node.chain
        .simulate(
            from.unwrap_or(Address::ZERO),
            to,
            value.unwrap_or(U256::ZERO),
            input.unwrap_or_default(),
        )
        .map_err(refused)
}

/// A call that did not succeed, as nodes say it: code 3 and the revert's
/// data, with the reason in the message when the contract gave one.
fn reverted(result: &ExecutionResult) -> Fault {
    match result {
        ExecutionResult::Revert { output, .. } => {
            // Error(string): 08c379a0, an offset, a length, the text.
            let reason = (output.len() >= 68 && output[..4] == [0x08, 0xc3, 0x79, 0xa0])
                .then(|| U256::from_be_slice(&output[36..68]))
                .and_then(|length| usize::try_from(length).ok())
                .and_then(|length| output.get(68..68usize.checked_add(length)?))
                .and_then(|text| std::str::from_utf8(text).ok());
            Fault {
                code: 3,
                message: match reason {
                    Some(reason) => format!("execution reverted: {reason}"),
                    None => "execution reverted".to_string(),
                },
                data: Some(format!("0x{}", hex::encode(output))),
            }
        }
        ExecutionResult::Halt { reason, .. } => refused(format!("execution halted: {reason:?}")),
        ExecutionResult::Success { .. } => unreachable!("a call that succeeded"),
    }
}

// ---------------------------------------------------------------------------
// What an answer says.

fn quantity(n: impl TryInto<U256>) -> Value {
    let n: U256 = n.try_into().ok().expect("an unsigned integer");
    Value::String(format!("0x{n:x}"))
}
fn data(bytes: &[u8]) -> Value {
    Value::String(format!("0x{}", hex::encode(bytes)))
}

/// What a transaction pays a gas in `block`: the base fee, and of its tip
/// as much as its limit leaves.
fn price(tx: &Signed, block: &Block) -> U256 {
    let base = U256::from(block.base_fee);
    base + tx.tip.min(tx.max_fee.saturating_sub(base))
}

fn signed(block: &Block, place: usize) -> Signed {
    decode(&block.transactions[place]).expect("a transaction of a block was read before")
}

/// The logs of a block's transaction `place`, and the count of the logs
/// before them in the block.
fn log_objects(block: &Block, place: usize) -> Vec<Value> {
    let before: usize = block.receipts[..place].iter().map(|r| r.logs.len()).sum();
    let receipt = &block.receipts[place];
    receipt
        .logs
        .iter()
        .enumerate()
        .map(|(n, log)| {
            json!({
                "address": data(log.address.as_slice()),
                "topics": log.topics().iter().map(|t| data(t.as_slice())).collect::<Vec<_>>(),
                "data": data(&log.data.data),
                "blockNumber": quantity(block.number),
                "blockHash": data(block.hash.as_slice()),
                "transactionHash": data(receipt.transaction_hash.as_slice()),
                "transactionIndex": quantity(place),
                "logIndex": quantity(before + n),
                "removed": false,
            })
        })
        .collect()
}

fn receipt(block: &Block, place: usize) -> Value {
    let (receipt, tx) = (&block.receipts[place], signed(block, place));
    json!({
        "transactionHash": data(receipt.transaction_hash.as_slice()),
        "transactionIndex": quantity(place),
        "blockHash": data(block.hash.as_slice()),
        "blockNumber": quantity(block.number),
        "from": data(tx.from.as_slice()),
        "to": tx.to.map(|to| data(to.as_slice())),
        "cumulativeGasUsed": quantity(receipt.cumulative_gas_used),
        "gasUsed": quantity(receipt.gas_used),
        "effectiveGasPrice": quantity(price(&tx, block)),
        "contractAddress": receipt.created.map(|made| data(made.as_slice())),
        "logs": log_objects(block, place),
        "logsBloom": data(logs_bloom(&receipt.logs).as_slice()),
        "status": quantity(receipt.success as u64),
        "type": "0x2",
    })
}

fn transaction(block: &Block, place: usize) -> Value {
    let tx = signed(block, place);
    json!({
        "hash": data(tx.hash.as_slice()),
        "blockHash": data(block.hash.as_slice()),
        "blockNumber": quantity(block.number),
        "transactionIndex": quantity(place),
        "from": data(tx.from.as_slice()),
        "to": tx.to.map(|to| data(to.as_slice())),
        "nonce": quantity(tx.nonce),
        "value": quantity(tx.value),
        "input": data(&tx.data),
        "gas": quantity(tx.gas),
        "gasPrice": quantity(price(&tx, block)),
        "maxFeePerGas": quantity(tx.max_fee),
        "maxPriorityFeePerGas": quantity(tx.tip),
        "chainId": quantity(tx.chain_id),
        "accessList": [],
        "type": "0x2",
        "yParity": quantity(tx.parity),
        "v": quantity(tx.parity),
        "r": quantity(tx.r),
        "s": quantity(tx.s),
    })
}

/// The 17 fields of a block's header, read back from its own bytes (the
/// bytes its hash is of), in the header's order: parentHash, sha3Uncles,
/// miner, stateRoot, transactionsRoot, receiptsRoot, logsBloom,
/// difficulty, number, gasLimit, gasUsed, timestamp, extraData, mixHash,
/// nonce, baseFeePerGas, withdrawalsRoot.
pub fn header_fields(block: &Block) -> Vec<&[u8]> {
    use alloy_rlp::Header;
    let mut header = &block.header[..];
    let mut rest = Header::decode_bytes(&mut header, true).expect("a header is a list");
    let mut fields = vec![];
    while !rest.is_empty() {
        fields.push(Header::decode_bytes(&mut rest, false).expect("a header's field"));
    }
    assert_eq!(fields.len(), 17, "a Shanghai header");
    fields
}

/// A block, each field read back from its header's own bytes: what the
/// block's hash commits to is what is answered.
fn block(block: &Block, full: bool) -> Value {
    let fields = header_fields(block);
    let n = |field: usize| quantity(U256::from_be_slice(fields[field]));
    let transactions: Vec<Value> = (0..block.transactions.len())
        .map(|place| match full {
            true => transaction(block, place),
            false => data(block.receipts[place].transaction_hash.as_slice()),
        })
        .collect();
    json!({
        "hash": data(block.hash.as_slice()),
        "parentHash": data(fields[0]),
        "sha3Uncles": data(fields[1]),
        "miner": data(fields[2]),
        "stateRoot": data(fields[3]),
        "transactionsRoot": data(fields[4]),
        "receiptsRoot": data(fields[5]),
        "logsBloom": data(fields[6]),
        "difficulty": n(7),
        "number": n(8),
        "gasLimit": n(9),
        "gasUsed": n(10),
        "timestamp": n(11),
        "extraData": data(fields[12]),
        "mixHash": data(fields[13]),
        "nonce": data(fields[14]),
        "baseFeePerGas": n(15),
        "withdrawalsRoot": data(fields[16]),
        "totalDifficulty": "0x0",
        "size": quantity(block.header.len() + block.transactions.iter().map(Vec::len).sum::<usize>()),
        "transactions": transactions,
        "uncles": [],
        "withdrawals": [],
    })
}

/// `eth_feeHistory(count, newest, percentiles)`: the base fee of each of
/// the `count` blocks up to `newest` and of the one after, how full each
/// was, and, when percentiles are asked, the tip its transaction paid (a
/// block here holds one transaction at most, so every percentile is that
/// tip; none for an empty block).
fn fee_history(
    node: &Node,
    count: &Value,
    newest: &Value,
    percentiles: Option<&Value>,
) -> Result<Value, Fault> {
    let count = match count.as_u64() {
        Some(count) => count,
        None => u64::try_from(amount(count)?).map_err(|_| invalid("too many blocks"))?,
    };
    if !(1..=1024).contains(&count) {
        return Err(invalid("between 1 and 1024 blocks are asked for"));
    }
    let newest = number(node, newest)?.ok_or_else(|| refused("that block is not made yet"))?;
    let oldest = (newest + 1).saturating_sub(count);
    let blocks = &node.chain.blocks[oldest as usize..=newest as usize];
    let mut base: Vec<Value> = blocks.iter().map(|b| quantity(b.base_fee)).collect();
    let last = &blocks[blocks.len() - 1];
    base.push(quantity(next_base_fee(last.gas_used, last.base_fee)));
    let mut history = json!({
        "oldestBlock": quantity(oldest),
        "baseFeePerGas": base,
        "gasUsedRatio": blocks
            .iter()
            .map(|b| b.gas_used as f64 / BLOCK_GAS as f64)
            .collect::<Vec<_>>(),
    });
    match percentiles {
        None | Some(Value::Null) => {}
        Some(Value::Array(percentiles)) => {
            if percentiles.iter().any(|p| !p.is_number()) {
                return Err(invalid("a percentile is a number"));
            }
            let reward: Vec<Vec<Value>> = blocks
                .iter()
                .map(|b| {
                    let tip = match b.transactions.is_empty() {
                        true => U256::ZERO,
                        false => price(&signed(b, 0), b) - U256::from(b.base_fee),
                    };
                    percentiles.iter().map(|_| quantity(tip)).collect()
                })
                .collect();
            history["reward"] = json!(reward);
        }
        Some(_) => return Err(invalid("the percentiles are a list")),
    }
    Ok(history)
}

/// `eth_getLogs`: the logs of the blocks `fromBlock` to `toBlock` (or of
/// the one block `blockHash`), of the given address or addresses, whose
/// topics match: each position is any (null), one topic, or one of a list.
fn logs(node: &Node, filter: &Value) -> Result<Value, Fault> {
    let filter = filter
        .as_object()
        .ok_or_else(|| invalid("a filter is an object"))?;
    let given = |name: &str| filter.get(name).filter(|value| !value.is_null());
    let head = node.chain.head().number;
    let (from, to) = match given("blockHash") {
        Some(wanted) => {
            let wanted = hash(wanted)?;
            let found = node.chain.blocks.iter().find(|b| b.hash == wanted);
            let number = found.ok_or_else(|| refused("no such block"))?.number;
            (number, number)
        }
        None => {
            let bound = |name: &str| match given(name) {
                None => Ok(head),
                Some(value) => Ok(number(node, value)?.unwrap_or(head + 1)),
            };
            (bound("fromBlock")?, bound("toBlock")?.min(head))
        }
    };
    let one_or_more = |value: &Value| -> Result<Vec<Vec<u8>>, Fault> {
        match value {
            Value::Array(values) => values.iter().map(bytes).collect(),
            value => Ok(vec![bytes(value)?]),
        }
    };
    let addresses = given("address").map(one_or_more).transpose()?;
    let topics: Vec<Option<Vec<Vec<u8>>>> = match given("topics") {
        None => vec![],
        Some(Value::Array(topics)) => topics
            .iter()
            .map(|topic| match topic {
                Value::Null => Ok(None),
                topic => one_or_more(topic).map(Some),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(invalid("topics is a list")),
    };
    let mut found = vec![];
    for number in from..=to {
        let block = &node.chain.blocks[number as usize];
        for place in 0..block.receipts.len() {
            let objects = log_objects(block, place);
            for (log, object) in block.receipts[place].logs.iter().zip(objects) {
                let emitter = addresses
                    .as_ref()
                    .is_none_or(|any| any.iter().any(|a| a == log.address.as_slice()));
                let matches = topics.iter().enumerate().all(|(n, wanted)| match wanted {
                    None => true,
                    Some(any) => log
                        .topics()
                        .get(n)
                        .is_some_and(|topic| any.iter().any(|t| t == topic.as_slice())),
                });
                if emitter && matches {
                    found.push(object);
                }
            }
        }
    }
    Ok(Value::Array(found))
}
