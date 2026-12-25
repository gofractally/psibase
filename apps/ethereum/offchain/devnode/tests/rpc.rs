//! The development node's JSON-RPC, asked as a wallet asks it: each method,
//! the two coins, a transaction somebody signed, the refusals, a batch.
//! (No network: the requests are handed to the node's own answering code.
//! `commands.rs` asks the same over HTTP.)
use eth_devnode::{
    node::{self, Node},
    rpc,
};
use ethbridge_fixtures::{
    abi,
    chain::{next_base_fee, sign, Key, Tx, GWEI},
    rlp,
};
use revm::primitives::{keccak256, Address, U256};
use serde_json::{json, Value};

const NOW: u64 = 1_800_000_000;
const TRANSFER: &str = "Transfer(address,address,uint256)";

/// TEST keys: written here, holding nothing anywhere.
fn funded() -> Key {
    Key::new(&format!("{:064x}", 0xfa0ce7))
}
fn someone() -> Key {
    Key::new(&format!("{:064x}", 0xa11ce))
}
fn start() -> Node {
    Node::new(node::CHAIN_ID, &funded(), NOW)
}

fn hex_of(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}
fn number(value: &Value) -> U256 {
    let text = value.as_str().unwrap_or_else(|| panic!("{value} is text"));
    U256::from_str_radix(text.strip_prefix("0x").unwrap(), 16).unwrap()
}
fn bytes(value: &Value) -> Vec<u8> {
    hex::decode(value.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap()
}
fn ask(node: &mut Node, request: Value) -> Value {
    serde_json::from_slice(&rpc::handle(node, request.to_string().as_bytes(), NOW)).unwrap()
}
fn one(node: &mut Node, method: &str, params: Value) -> Value {
    ask(
        node,
        json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }),
    )
}
fn result(node: &mut Node, method: &str, params: Value) -> Value {
    let mut answer = one(node, method, params);
    assert!(answer.get("error").is_none(), "{method}: {answer}");
    assert_eq!(answer["id"], 7);
    answer["result"].take()
}
fn refusal(node: &mut Node, method: &str, params: Value) -> (i64, String, Value) {
    let answer = one(node, method, params);
    assert!(answer.get("result").is_none(), "{method}: {answer}");
    let error = &answer["error"];
    (
        error["code"].as_i64().unwrap(),
        error["message"].as_str().unwrap().to_string(),
        error["data"].clone(),
    )
}
fn read(node: &mut Node, coin: Address, signature: &str, arguments: &[abi::Value]) -> Vec<u8> {
    let data = hex_of(&abi::call(signature, arguments));
    bytes(&result(
        node,
        "eth_call",
        json!([{ "to": hex_of(coin.as_slice()), "data": data }, "latest"]),
    ))
}
fn held(node: &mut Node, coin: Address, by: Address) -> U256 {
    U256::from_be_slice(&read(node, coin, "balanceOf(address)", &[abi::address(by)]))
}
fn eth_of(node: &mut Node, address: Address) -> U256 {
    number(&result(
        node,
        "eth_getBalance",
        json!([hex_of(address.as_slice()), "latest"]),
    ))
}
/// An ABI `string` answer.
fn string(answer: &[u8]) -> String {
    let length = U256::from_be_slice(&answer[32..64]).to::<usize>();
    String::from_utf8(answer[64..64 + length].to_vec()).unwrap()
}
fn send(node: &mut Node, raw: &[u8]) -> Value {
    result(node, "eth_sendRawTransaction", json!([hex_of(raw)]))
}
fn transfer(to: Address, units: U256) -> Vec<u8> {
    abi::call(
        "transfer(address,uint256)",
        &[abi::address(to), abi::uint(units)],
    )
}

#[test]
fn every_method_a_wallet_asks_is_answered() {
    let mut node = start();
    for method in rpc::METHODS {
        // (Asked with nothing it can use: answered, or refused for that,
        // and never as a method the node does not have.)
        let answer = one(&mut node, method, json!([{}, {}, {}, {}]));
        assert_ne!(answer["error"]["code"], -32601, "{method}: {answer}");
        assert!(answer.get("result").is_some() || answer["error"]["code"].is_i64());
    }
    let (code, said, _) = refusal(&mut node, "eth_accounts", json!([]));
    assert_eq!(code, -32601);
    assert!(said.contains("eth_accounts"), "{said}");
}

#[test]
fn the_coins_are_the_checked_in_code_and_say_what_they_say() {
    let mut node = start();
    // What is at each coin's address is the build record's runtime code,
    // and the address is the one a creation by the funded account gives
    // (keccak of its address and nonce).
    let made = |nonce: u64| {
        let funded = funded().address;
        Address::from_slice(
            &keccak256(rlp::list(&[
                rlp::bytes(funded.as_slice()),
                rlp::uint(nonce),
            ]))[12..],
        )
    };
    assert_eq!(node.test_coin, made(0));
    assert_eq!(node.tether_like, made(1));
    assert_eq!(
        node.chain.code(node.test_coin),
        node::code(node::TEST_COIN, "runtime")
    );
    assert_eq!(
        node.chain.code(node.tether_like),
        node::code(node::TETHER_LIKE, "runtime")
    );
    assert_ne!(
        node::code(node::TEST_COIN, "runtime"),
        node::code(node::TETHER_LIKE, "runtime")
    );

    let (test, tether, funded) = (node.test_coin, node.tether_like, funded().address);
    for (coin, name, symbol, decimals) in [
        (test, "Test Coin", "TEST", 18u8),
        (tether, "Tether USD", "USDT", 6),
    ] {
        assert_eq!(string(&read(&mut node, coin, "name()", &[])), name);
        assert_eq!(string(&read(&mut node, coin, "symbol()", &[])), symbol);
        let said = read(&mut node, coin, "decimals()", &[]);
        assert_eq!(U256::from_be_slice(&said), U256::from(decimals));
        let supply = node::whole(node::COIN_SUPPLY, decimals);
        let said = read(&mut node, coin, "totalSupply()", &[]);
        assert_eq!(U256::from_be_slice(&said), supply);
        assert_eq!(held(&mut node, coin, funded), supply);
        assert_eq!(held(&mut node, coin, someone().address), U256::ZERO);
    }

    // The standard coin's transfer answers true; the Tether-like one
    // answers NOTHING, as Tether's does.
    let call = |coin: Address| {
        json!([{
            "from": hex_of(funded.as_slice()),
            "to": hex_of(coin.as_slice()),
            "data": hex_of(&transfer(someone().address, U256::from(1))),
        }])
    };
    let said = bytes(&result(&mut node, "eth_call", call(test)));
    assert_eq!(U256::from_be_slice(&said), U256::from(1));
    assert_eq!(said.len(), 32);
    let said = bytes(&result(&mut node, "eth_call", call(tether)));
    assert!(said.is_empty(), "a transfer that answers nothing");
    // And a call keeps nothing.
    assert_eq!(held(&mut node, test, someone().address), U256::ZERO);
}

#[test]
fn the_chain_and_an_account_are_read() {
    let mut node = start();
    assert_eq!(result(&mut node, "eth_chainId", json!([])), "0x539");
    assert_eq!(result(&mut node, "eth_blockNumber", json!([])), "0x2");
    let mut other = Node::new(11155111, &funded(), NOW);
    assert_eq!(result(&mut other, "eth_chainId", json!([])), "0xaa36a7");

    // The funded account: its two creations are its nonce, and what it
    // holds is what it was given less what the two receipts say it paid.
    let funded = hex_of(funded().address.as_slice());
    let count = result(
        &mut node,
        "eth_getTransactionCount",
        json!([funded, "pending"]),
    );
    assert_eq!(count, "0x2");
    let mut paid = U256::ZERO;
    for number in ["0x1", "0x2"] {
        let block = result(&mut node, "eth_getBlockByNumber", json!([number, false]));
        let hash = block["transactions"][0].clone();
        let receipt = result(&mut node, "eth_getTransactionReceipt", json!([hash]));
        assert_eq!(receipt["status"], "0x1");
        assert_eq!(receipt["from"], funded);
        assert_eq!(receipt["to"], Value::Null);
        assert_eq!(receipt["blockHash"], block["hash"]);
        let made = bytes(&receipt["contractAddress"]);
        let coin = [node.test_coin, node.tether_like][number.ends_with('2') as usize];
        assert_eq!(made, coin.as_slice());
        paid += number_of(&receipt, "gasUsed") * number_of(&receipt, "effectiveGasPrice");
    }
    let balance = result(&mut node, "eth_getBalance", json!([funded, "latest"]));
    assert_eq!(number(&balance), node::whole(node::FUNDED_ETH, 18) - paid);
    assert!(paid > U256::ZERO);

    // An address nobody used holds nothing.
    let nobody = hex_of(someone().address.as_slice());
    assert_eq!(result(&mut node, "eth_getBalance", json!([nobody])), "0x0");
    let count = result(
        &mut node,
        "eth_getTransactionCount",
        json!([nobody, "latest"]),
    );
    assert_eq!(count, "0x0");

    // Only the latest state is kept, and a request for an older one is
    // refused rather than answered with the latest.
    let (code, said, _) = refusal(&mut node, "eth_getBalance", json!([funded, "0x1"]));
    assert_eq!(code, -32000);
    assert!(said.contains("latest state only"), "{said}");
    result(&mut node, "eth_getBalance", json!([funded, "0x2"]));
}
fn number_of(object: &Value, field: &str) -> U256 {
    number(&object[field])
}

#[test]
fn a_block_is_answered_from_its_header() {
    let mut node = start();
    let genesis = result(
        &mut node,
        "eth_getBlockByNumber",
        json!(["earliest", false]),
    );
    let first = result(&mut node, "eth_getBlockByNumber", json!(["0x1", true]));
    let head = result(&mut node, "eth_getBlockByNumber", json!(["latest", false]));
    assert_eq!(genesis["number"], "0x0");
    assert_eq!(head["number"], "0x2");
    assert_eq!(first["parentHash"], genesis["hash"]);
    assert_eq!(head["parentHash"], first["hash"]);
    assert_eq!(number_of(&head, "timestamp"), U256::from(NOW - 12));
    assert_eq!(number_of(&genesis, "baseFeePerGas"), U256::from(GWEI));
    assert_eq!(number_of(&head, "gasLimit"), U256::from(30_000_000));
    assert_eq!(genesis["transactions"], json!([]));
    // The hash is the chain's own: the keccak of the header.
    let block = &node.chain.blocks[1];
    assert_eq!(first["hash"], hex_of(block.hash.as_slice()));
    assert_eq!(first["stateRoot"], hex_of(block.state_root.as_slice()));
    assert_eq!(
        first["receiptsRoot"],
        hex_of(block.receipts_root.as_slice())
    );
    assert_eq!(number_of(&first, "gasUsed"), U256::from(block.gas_used));
    // In full, a transaction is an object; otherwise its hash.
    let hash = hex_of(block.receipts[0].transaction_hash.as_slice());
    assert_eq!(first["transactions"][0]["hash"], hash);
    assert_eq!(first["transactions"][0]["nonce"], "0x0");
    assert_eq!(first["transactions"][0]["type"], "0x2");
    let by_hash = result(&mut node, "eth_getTransactionByHash", json!([hash]));
    assert_eq!(by_hash, first["transactions"][0]);
    // A block asked for by its hash is the one asked for by its number;
    // a hash no block has: null.
    for (by_number, full) in [(&genesis, false), (&first, true), (&head, false)] {
        let by_hash = result(
            &mut node,
            "eth_getBlockByHash",
            json!([by_number["hash"], full]),
        );
        assert_eq!(&by_hash, by_number);
    }
    let unknown = hex_of(&[9; 32]);
    let none = result(&mut node, "eth_getBlockByHash", json!([unknown, false]));
    assert_eq!(none, Value::Null);
    // A block that is not made yet, and a transaction nobody sent: null.
    let later = result(&mut node, "eth_getBlockByNumber", json!(["0x3", false]));
    assert_eq!(later, Value::Null);
    let none = result(&mut node, "eth_getTransactionByHash", json!([unknown]));
    assert_eq!(none, Value::Null);
    let none = result(&mut node, "eth_getTransactionReceipt", json!([unknown]));
    assert_eq!(none, Value::Null);
}

#[test]
fn a_signed_transfer_of_eth_is_in_a_block_at_once() {
    let mut node = start();
    let (funded, someone) = (funded(), someone());
    let wei = node::whole(3, 18);
    let before = eth_of(&mut node, funded.address);
    let raw = sign(
        node::CHAIN_ID,
        2,
        &Tx {
            from: &funded,
            to: Some(someone.address),
            value: wei,
            data: vec![],
            gas: 21_000,
        },
    );
    let hash = send(&mut node, &raw);
    assert_eq!(hash, hex_of(keccak256(&raw).as_slice()));
    assert_eq!(result(&mut node, "eth_blockNumber", json!([])), "0x3");

    let receipt = result(&mut node, "eth_getTransactionReceipt", json!([hash]));
    assert_eq!(receipt["status"], "0x1");
    assert_eq!(receipt["blockNumber"], "0x3");
    assert_eq!(receipt["gasUsed"], "0x5208");
    assert_eq!(receipt["from"], hex_of(funded.address.as_slice()));
    assert_eq!(receipt["to"], hex_of(someone.address.as_slice()));
    assert_eq!(receipt["contractAddress"], Value::Null);
    assert_eq!(receipt["logs"], json!([]));
    let sent = result(&mut node, "eth_getTransactionByHash", json!([hash]));
    assert_eq!(sent["nonce"], "0x2");
    assert_eq!(number_of(&sent, "value"), wei);
    assert_eq!(sent["input"], "0x");
    assert_eq!(sent["blockHash"], receipt["blockHash"]);
    let block = result(&mut node, "eth_getBlockByNumber", json!(["0x3", false]));
    assert_eq!(block["transactions"], json!([hash]));
    assert_eq!(block["hash"], receipt["blockHash"]);
    assert_eq!(number_of(&block, "timestamp"), U256::from(NOW));

    // The receiver has it; the sender paid it and the fee the receipt says.
    assert_eq!(eth_of(&mut node, someone.address), wei);
    let fee = number_of(&receipt, "gasUsed") * number_of(&receipt, "effectiveGasPrice");
    assert_eq!(eth_of(&mut node, funded.address), before - wei - fee);
    // The price is the block's base fee and the tip offered.
    assert_eq!(
        number_of(&receipt, "effectiveGasPrice"),
        number_of(&block, "baseFeePerGas") + U256::from(GWEI)
    );

    // The receiver can now send: a transaction of a key the node never saw.
    let back = sign(
        node::CHAIN_ID,
        0,
        &Tx {
            from: &someone,
            to: Some(funded.address),
            value: U256::from(1),
            data: vec![],
            gas: 21_000,
        },
    );
    let hash = send(&mut node, &back);
    let receipt = result(&mut node, "eth_getTransactionReceipt", json!([hash]));
    assert_eq!(receipt["status"], "0x1");
    assert_eq!(receipt["blockNumber"], "0x4");
    // Two blocks in the same second: the later one is dated a second on.
    let block = result(&mut node, "eth_getBlockByNumber", json!(["latest", false]));
    assert_eq!(number_of(&block, "timestamp"), U256::from(NOW + 1));
}

#[test]
fn a_transfer_of_each_coin_and_its_log() {
    let mut node = start();
    let (funded, someone) = (funded(), someone());
    let (test, tether) = (node.test_coin, node.tether_like);
    let topic = hex_of(abi::topic(TRANSFER).as_slice());
    let to_topic = hex_of(someone.address.into_word().as_slice());
    for (n, (coin, decimals)) in [(test, 18u8), (tether, 6)].into_iter().enumerate() {
        let units = node::whole(250, decimals) + U256::from(1);
        let supply = node::whole(node::COIN_SUPPLY, decimals);
        let raw = sign(
            node::CHAIN_ID,
            2 + n as u64,
            &Tx::call(&funded, coin, transfer(someone.address, units)),
        );
        let hash = send(&mut node, &raw);
        let receipt = result(&mut node, "eth_getTransactionReceipt", json!([hash]));
        assert_eq!(receipt["status"], "0x1");
        assert_eq!(held(&mut node, coin, someone.address), units);
        assert_eq!(held(&mut node, coin, funded.address), supply - units);

        // The receipt's log is the coin's Transfer, and eth_getLogs finds
        // it by the coin, the event and the receiver.
        let logs = receipt["logs"].as_array().unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0]["address"], hex_of(coin.as_slice()));
        assert_eq!(logs[0]["topics"][0], topic);
        assert_eq!(logs[0]["topics"][2], to_topic);
        assert_eq!(number_of(&logs[0], "data"), units);
        assert_eq!(logs[0]["transactionHash"], hash);
        let found = result(
            &mut node,
            "eth_getLogs",
            json!([{
                "fromBlock": "earliest",
                "toBlock": "latest",
                "address": hex_of(coin.as_slice()),
                "topics": [topic, null, to_topic],
            }]),
        );
        assert_eq!(found, json!([logs[0]]));
    }

    // Every Transfer since the start: the two mints and the two transfers,
    // oldest first; of one coin, two; of another event, none; of one block,
    // by its hash, its own.
    let all = result(
        &mut node,
        "eth_getLogs",
        json!([{ "fromBlock": "0x0", "topics": [topic] }]),
    );
    let blocks: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|l| &l["blockNumber"])
        .collect();
    assert_eq!(blocks, ["0x1", "0x2", "0x3", "0x4"]);
    let either = json!([hex_of(test.as_slice()), hex_of(tether.as_slice())]);
    let both = result(
        &mut node,
        "eth_getLogs",
        json!([{ "fromBlock": "0x0", "address": either, "topics": [[topic]] }]),
    );
    assert_eq!(both, all);
    let of_one = result(
        &mut node,
        "eth_getLogs",
        json!([{ "fromBlock": "0x0", "address": hex_of(tether.as_slice()) }]),
    );
    assert_eq!(of_one.as_array().unwrap().len(), 2);
    let other = hex_of(abi::topic("Approval(address,address,uint256)").as_slice());
    let none = result(
        &mut node,
        "eth_getLogs",
        json!([{ "fromBlock": "0x0", "topics": [other] }]),
    );
    assert_eq!(none, json!([]));
    let latest = result(&mut node, "eth_getLogs", json!([{}]));
    assert_eq!(latest, json!([all[3]]));
    let by_hash = result(
        &mut node,
        "eth_getLogs",
        json!([{ "blockHash": all[2]["blockHash"] }]),
    );
    assert_eq!(by_hash, json!([all[2]]));
}

#[test]
fn an_estimate_is_the_limit_the_transfer_needs() {
    let mut node = start();
    let (funded, someone) = (funded(), someone());
    let from = hex_of(funded.address.as_slice());
    let to = hex_of(someone.address.as_slice());
    let estimate = result(
        &mut node,
        "eth_estimateGas",
        json!([{ "from": from, "to": to, "value": "0xde0b6b3a7640000" }]),
    );
    assert_eq!(estimate, "0x5208", "a transfer of ETH: 21,000");

    // A coin's transfer: with exactly the estimate it succeeds, with one
    // gas less it fails (and is in a block all the same, and paid for).
    for (n, coin) in [node.test_coin, node.tether_like].into_iter().enumerate() {
        let data = transfer(someone.address, U256::from(1_000 + n as u64));
        let call = json!([{ "from": from, "to": hex_of(coin.as_slice()), "data": hex_of(&data) }]);
        let estimate = number(&result(&mut node, "eth_estimateGas", call.clone()));
        let gas = estimate.to::<u64>();
        assert!((40_000..80_000).contains(&gas), "{gas}");
        let nonce = node.chain.nonce(funded.address);
        let with = |gas: u64, nonce: u64| {
            sign(
                node::CHAIN_ID,
                nonce,
                &Tx {
                    from: &funded,
                    to: Some(coin),
                    value: U256::ZERO,
                    data: data.clone(),
                    gas,
                },
            )
        };
        let short = send(&mut node, &with(gas - 1, nonce));
        let receipt = result(&mut node, "eth_getTransactionReceipt", json!([short]));
        assert_eq!(receipt["status"], "0x0", "one gas short");
        assert_eq!(held(&mut node, coin, someone.address), U256::ZERO);
        // (The estimate is the same again: the failed one changed no coin.)
        assert_eq!(
            number(&result(&mut node, "eth_estimateGas", call)),
            estimate
        );
        let enough = send(&mut node, &with(gas, nonce + 1));
        let receipt = result(&mut node, "eth_getTransactionReceipt", json!([enough]));
        assert_eq!(receipt["status"], "0x1", "exactly the estimate");
        assert_eq!(number_of(&receipt, "gasUsed"), estimate);
        assert_eq!(
            held(&mut node, coin, someone.address),
            U256::from(1_000 + n as u64)
        );
    }

    // What would revert has no estimate: the contract's own reason, and
    // code 3 with the revert's data, as nodes say it.
    // (She holds 1,000 of the coin's units by now, and sends 1,001.)
    let data = transfer(funded.address, U256::from(1_001));
    let coin = hex_of(node.test_coin.as_slice());
    let (code, said, data) = refusal(
        &mut node,
        "eth_estimateGas",
        json!([{ "from": to, "to": coin, "data": hex_of(&data) }]),
    );
    assert_eq!((code, said.as_str()), (3, "execution reverted: balance"));
    assert!(data.as_str().unwrap().starts_with("0x08c379a0"), "{data}");
    // And sending more ETH than the sender has cannot be run at all.
    let (code, said, _) = refusal(
        &mut node,
        "eth_estimateGas",
        json!([{ "from": to, "to": from, "value": "0xde0b6b3a7640000" }]),
    );
    assert_eq!(code, -32000);
    assert!(said.to_lowercase().contains("fund"), "{said}");
}

#[test]
fn the_fees_are_the_chains_own() {
    let mut node = start();
    let head = node.chain.head().clone();
    let next = next_base_fee(head.gas_used, head.base_fee);
    assert!(
        next < head.base_fee,
        "a nearly empty block: the base fee falls"
    );
    let tip = result(&mut node, "eth_maxPriorityFeePerGas", json!([]));
    assert_eq!(number(&tip), U256::from(GWEI));
    let price = result(&mut node, "eth_gasPrice", json!([]));
    assert_eq!(number(&price), U256::from(next + GWEI));

    // The history: the three blocks there are (four were asked for), the
    // base fee of each as its header has it and of the block to come, how
    // full each was, and the tip its transaction paid.
    let history = result(&mut node, "eth_feeHistory", json!([4, "latest", [25, 75]]));
    assert_eq!(history["oldestBlock"], "0x0");
    let base = history["baseFeePerGas"].as_array().unwrap();
    assert_eq!(base.len(), 4);
    for n in 0..3usize {
        let block = result(
            &mut node,
            "eth_getBlockByNumber",
            json!([format!("0x{n:x}"), false]),
        );
        assert_eq!(base[n], block["baseFeePerGas"]);
        let ratio = history["gasUsedRatio"][n].as_f64().unwrap();
        let used = number_of(&block, "gasUsed").to::<u64>() as f64;
        assert!((ratio - used / 30_000_000.0).abs() < 1e-12, "{ratio}");
    }
    assert_eq!(number(&base[3]), U256::from(next));
    let gwei = format!("0x{GWEI:x}");
    assert_eq!(
        history["reward"],
        json!([["0x0", "0x0"], [gwei, gwei], [gwei, gwei]])
    );
    // Asked as a wallet asks it (hex), for the newest block alone.
    let history = result(&mut node, "eth_feeHistory", json!(["0x1", "latest"]));
    assert_eq!(history["oldestBlock"], "0x2");
    assert_eq!(history["baseFeePerGas"].as_array().unwrap().len(), 2);
    assert!(history.get("reward").is_none());

    // A transaction that offers less than the next block's base fee is
    // refused; nothing is made of it.
    let mut fields = vec![
        rlp::uint(node::CHAIN_ID),
        rlp::uint(2u64),
        rlp::uint(0u64),
        rlp::uint(next - 1),
        rlp::uint(21_000u64),
        rlp::bytes(someone().address.as_slice()),
        rlp::uint(1u64),
        rlp::bytes(&[]),
        rlp::list(&[]),
    ];
    // (Signed here by the general rule, not by the chain's own signer, so
    // that the fee can be one the chain's signer never offers.)
    use k256::ecdsa::SigningKey;
    let key = SigningKey::from_slice(&hex::decode(format!("{:064x}", 0xfa0ce7)).unwrap()).unwrap();
    let mut unsigned = vec![2];
    unsigned.extend_from_slice(&rlp::list(&fields));
    let (signature, parity) = key
        .sign_prehash_recoverable(keccak256(&unsigned).as_slice())
        .unwrap();
    let (r, s) = signature.split_bytes();
    fields.push(rlp::uint(u64::from(parity.to_byte())));
    fields.push(rlp::uint(U256::from_be_slice(&r)));
    fields.push(rlp::uint(U256::from_be_slice(&s)));
    let mut raw = vec![2];
    raw.extend_from_slice(&rlp::list(&fields));
    let (code, said, _) = refusal(&mut node, "eth_sendRawTransaction", json!([hex_of(&raw)]));
    assert_eq!(code, -32000);
    assert!(said.to_lowercase().contains("fee"), "{said}");
    assert_eq!(result(&mut node, "eth_blockNumber", json!([])), "0x2");
}

#[test]
fn what_is_not_a_good_transaction_is_refused_and_nothing_is_made() {
    let mut node = start();
    let (funded, someone) = (funded(), someone());
    let pay = |chain: u64, nonce: u64, from: &Key| {
        sign(
            chain,
            nonce,
            &Tx::call(from, someone.address, vec![]).value(U256::from(5)),
        )
    };
    let good = pay(node::CHAIN_ID, 2, &funded);
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (pay(1, 2, &funded), "and this is chain 1337"),
        (pay(node::CHAIN_ID, 1, &funded), "nonce"),
        (pay(node::CHAIN_ID, 3, &funded), "nonce"),
        (pay(node::CHAIN_ID, 0, &someone), "fund"),
        (good[1..].to_vec(), "first byte is not 02"),
        (good[..good.len() - 2].to_vec(), ""),
        (vec![], "first byte is not 02"),
    ];
    for (raw, why) in cases {
        let (code, said, _) = refusal(&mut node, "eth_sendRawTransaction", json!([hex_of(&raw)]));
        assert_eq!(code, -32000, "{said}");
        assert!(said.to_lowercase().contains(why), "{said}");
        assert_eq!(result(&mut node, "eth_blockNumber", json!([])), "0x2");
        assert_eq!(eth_of(&mut node, someone.address), U256::ZERO);
    }
    // The good one is taken once, and not a second time.
    send(&mut node, &good);
    let (_, said, _) = refusal(&mut node, "eth_sendRawTransaction", json!([hex_of(&good)]));
    assert!(said.to_lowercase().contains("nonce"), "{said}");
    assert_eq!(result(&mut node, "eth_blockNumber", json!([])), "0x3");
    assert_eq!(eth_of(&mut node, someone.address), U256::from(5));

    // What a request must be.
    for (method, params) in [
        ("eth_getBalance", json!([])),
        ("eth_getBalance", json!(["0x12"])),
        (
            "eth_getBalance",
            json!(["f39fd6e51aad88f6f4ce6ab8827279cfffb92266"]),
        ),
        ("eth_getBalance", json!([hex_of(&[1; 20]), "0x01"])),
        ("eth_getTransactionReceipt", json!([hex_of(&[1; 20])])),
        ("eth_sendRawTransaction", json!(["0x0"])),
        ("eth_call", json!(["0x"])),
        ("eth_feeHistory", json!([0, "latest"])),
        ("eth_getLogs", json!([{ "topics": "0x" }])),
    ] {
        let (code, said, _) = refusal(&mut node, method, params.clone());
        assert_eq!(code, -32602, "{method} {params}: {said}");
    }
}

#[test]
fn a_batch_is_answered_in_order_and_a_bad_request_spoils_only_itself() {
    let mut node = start();
    let funded = hex_of(funded().address.as_slice());
    let request = |id: Value, method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let answers = ask(
        &mut node,
        json!([
            request(json!(1), "eth_chainId", json!([])),
            request(json!("two"), "eth_noSuchThing", json!([])),
            request(json!(3), "eth_getTransactionCount", json!([funded, "latest"])),
            { "jsonrpc": "2.0", "id": 4 },
            request(json!(5), "eth_blockNumber", json!([])),
        ]),
    );
    let answers = answers.as_array().unwrap();
    assert_eq!(answers.len(), 5);
    assert_eq!(
        answers[0],
        json!({ "jsonrpc": "2.0", "id": 1, "result": "0x539" })
    );
    assert_eq!(answers[1]["id"], "two");
    assert_eq!(answers[1]["error"]["code"], -32601);
    assert_eq!(
        answers[2],
        json!({ "jsonrpc": "2.0", "id": 3, "result": "0x2" })
    );
    assert_eq!(answers[3]["id"], 4);
    assert_eq!(answers[3]["error"]["code"], -32600);
    assert_eq!(
        answers[4],
        json!({ "jsonrpc": "2.0", "id": 5, "result": "0x2" })
    );

    // One request is answered with one object; no request with a refusal.
    let single = ask(&mut node, request(json!(9), "eth_chainId", json!([])));
    assert_eq!(
        single,
        json!({ "jsonrpc": "2.0", "id": 9, "result": "0x539" })
    );
    assert_eq!(ask(&mut node, json!([]))["error"]["code"], -32600);
    let many: Vec<Value> = (0..=rpc::BATCH)
        .map(|n| request(json!(n), "eth_chainId", json!([])))
        .collect();
    assert_eq!(ask(&mut node, json!(many))["error"]["code"], -32600);
    assert_eq!(
        ask(&mut node, json!(many[1..]))[rpc::BATCH - 1]["id"],
        rpc::BATCH
    );
    let said: Value = serde_json::from_slice(&rpc::handle(&mut node, b"{ not json", NOW)).unwrap();
    assert_eq!(said["error"]["code"], -32700);
    assert_eq!(said["id"], Value::Null);
}
