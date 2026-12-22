//! The test chain itself: what a block commits to is what happened, and
//! every receipt and account of a block is proven to the validator's code.
use ethbridge_fixtures::{
    abi,
    chain::{Chain, Key, Tx, BLOCK_GAS, FEE_RECIPIENT, FIRST_BASE_FEE, TIP},
    evidence, rlp, vault,
};
use ethrelay_core::{Fact, ReceiptProof};
use revm::primitives::{address, keccak256, Address, B256, U256};

const SOMEONE: Address = address!("00000000000000000000000000000000000a11ce");

fn eth() -> U256 {
    U256::from(10).pow(U256::from(18))
}
fn units(n: u64) -> U256 {
    U256::from(n) * U256::from(vault::UNIT)
}
fn deposit(recipient: u64) -> Vec<u8> {
    abi::call("deposit(uint64)", &[abi::uint(recipient)])
}

/// A chain of four funded accounts: block 1 creates a vault, block 2 holds
/// five transactions of which the third fails.
fn chain() -> (Chain, Vec<Key>, Address) {
    let keys: Vec<Key> = (1..=4u8).map(|n| Key::new(&format!("{n:064x}"))).collect();
    let funded: Vec<(Address, U256)> = keys.iter().map(|k| (k.address, eth())).collect();
    let mut chain = Chain::new(31337, 1_000, &funded);
    let mut code = vault::creation_code();
    code.extend_from_slice(&abi::tuple(&[
        abi::bytes32(B256::repeat_byte(1)),
        abi::Value::Fixed(keys[..3].iter().map(|k| abi::address(k.address)).collect()),
    ]));
    let vault = chain.mine(1_012, vec![Tx::create(&keys[0], code)]).receipts[0]
        .created
        .unwrap();
    chain.mine(
        1_024,
        vec![
            Tx::call(&keys[1], vault, deposit(7)).value(units(1)),
            Tx::call(&keys[2], SOMEONE, vec![]).value(U256::from(12345)),
            // The vault refuses a deposit for nobody.
            Tx::call(&keys[3], vault, deposit(0)).value(units(1)),
            Tx::call(&keys[1], vault, deposit(8)).value(units(3)),
            Tx::call(&keys[0], vault, deposit(9)).value(units(2)),
        ],
    );
    (chain, keys, vault)
}

#[test]
fn each_receipt_of_a_block_is_proven_and_a_failed_one_is_not_a_fact() {
    let (chain, _, vault) = chain();
    let block = &chain.blocks[2];
    assert_eq!(block.receipts.len(), 5);
    let deposited = abi::topic(vault::DEPOSITED);
    // The three deposits that went through, in the block's order: the
    // vault numbered them 1, 2, 3.
    for (id, (transaction, recipient, amount)) in [(0, 7u64, 1u64), (3, 8, 3), (4, 9, 2)]
        .into_iter()
        .enumerate()
    {
        // (`evidence::log` checks the proof with the validator's code.)
        let proved = evidence::log(&chain, 2, transaction, vault, deposited);
        let Fact::Receipt(fact) = proved.fact else {
            panic!()
        };
        let word = |n: u64| format!("{n:064x}");
        assert_eq!(
            fact.data,
            // (The coin is ETH: the zero address.)
            word(id as u64 + 1) + &word(recipient) + &word(0) + &word(amount)
        );
        assert_eq!(fact.transaction_index, transaction as u64);
    }
    let proof = |transaction: usize| ReceiptProof {
        receipts_root: hex::encode(block.receipts_root),
        transaction_index: transaction as u64,
        log_index: 0,
        nodes: chain
            .receipt_proof(2, transaction)
            .iter()
            .map(hex::encode)
            .collect(),
    };
    // A plain transfer went through and wrote no log.
    assert!(block.receipts[1].success && block.receipts[1].logs.is_empty());
    assert_eq!(proof(1).check().unwrap_err(), "Missing receipt log");
    // The refused deposit is in the block, with a receipt that says so:
    // the validator takes no fact from it.
    assert!(!block.receipts[2].success);
    assert_eq!(proof(2).check().unwrap_err(), "Failed or malformed receipt");
    // Gas adds up along the block.
    let mut sum = 0;
    for receipt in &block.receipts {
        sum += receipt.gas_used;
        assert_eq!(receipt.cumulative_gas_used, sum);
    }
    assert_eq!(block.gas_used, sum);
}

#[test]
fn each_account_of_a_block_is_proven_with_its_nonce_and_balance() {
    let (chain, keys, vault) = chain();
    let mut accounts: Vec<Address> = keys.iter().map(|k| k.address).collect();
    accounts.extend([vault, SOMEONE, FEE_RECIPIENT]);
    for address in &accounts {
        let (_, fact) = evidence::account(&chain, 2, *address);
        assert_eq!(fact.nonce, chain.nonce(*address));
        assert_eq!(
            fact.balance,
            hex::encode(chain.balance(*address).to_be_bytes::<32>())
        );
    }
    // What the vault holds is what was deposited: 1 + 3 + 2 units.
    assert_eq!(chain.balance(vault), units(6));
    assert_eq!(chain.balance(SOMEONE), U256::from(12345));
    // The sender of the refused deposit paid for its gas (the base fee and
    // the tip) and kept what it tried to deposit.
    assert_eq!(chain.nonce(keys[3].address), 1);
    let block = &chain.blocks[2];
    let price = U256::from(block.base_fee + TIP);
    assert_eq!(
        chain.balance(keys[3].address),
        eth() - U256::from(block.receipts[2].gas_used) * price
    );
    // In block 1 the vault held nothing yet, and had its code.
    let (_, before) = evidence::account(&chain, 1, vault);
    assert_eq!((before.nonce, before.balance), (1, "00".repeat(32)));
    assert_eq!(before.code_hash, vault::RUNTIME_KECCAK.trim());
}

/// Nothing is made or lost but the base fee, which is burnt (EIP-1559).
#[test]
fn all_that_leaves_the_accounts_is_the_burnt_base_fee() {
    let (chain, keys, vault) = chain();
    let mut accounts: Vec<Address> = keys.iter().map(|k| k.address).collect();
    accounts.extend([vault, SOMEONE, FEE_RECIPIENT]);
    let held = accounts
        .iter()
        .fold(U256::ZERO, |sum, a| sum + chain.balance(*a));
    let burnt = chain.blocks.iter().fold(U256::ZERO, |sum, b| {
        sum + U256::from(b.gas_used) * U256::from(b.base_fee)
    });
    assert!(burnt > U256::ZERO);
    assert_eq!(held + burnt, eth() * U256::from(4));
    // The base fee falls by an eighth after an empty block, and by less
    // after one that used some gas.
    assert_eq!(chain.blocks[0].base_fee, FIRST_BASE_FEE);
    assert_eq!(chain.blocks[1].base_fee, FIRST_BASE_FEE / 8 * 7);
    let (base, target) = (
        u128::from(chain.blocks[1].base_fee),
        u128::from(BLOCK_GAS / 2),
    );
    let used = u128::from(chain.blocks[1].gas_used);
    assert_eq!(
        u128::from(chain.blocks[2].base_fee),
        base - base * (target - used) / target / 8
    );
}

#[test]
fn a_header_hashes_to_its_block_and_names_its_parent() {
    let (chain, _, _) = chain();
    for (number, block) in chain.blocks.iter().enumerate() {
        // (`evidence::block` reads the header with the validator's code.)
        let facts = evidence::block(block);
        assert_eq!(facts.number, number as u64);
        let parent = match number {
            0 => "00".repeat(32),
            _ => hex::encode(chain.blocks[number - 1].hash),
        };
        assert_eq!(facts.parent_hash, parent);
    }
}

#[test]
fn the_same_calls_make_the_same_chain() {
    let ((a, _, _), (b, _, _)) = (chain(), chain());
    assert_eq!(a.blocks.len(), 3);
    for (a, b) in a.blocks.iter().zip(&b.blocks) {
        assert_eq!(a.header, b.header);
        assert_eq!(a.transactions, b.transactions);
    }
}

/// The items of an RLP list, each as it is encoded.
fn items(list: &[u8]) -> Vec<&[u8]> {
    let mut rest = list;
    let header = alloy_rlp::Header::decode(&mut rest).unwrap();
    assert!(header.list && header.payload_length == rest.len());
    let mut items = vec![];
    while !rest.is_empty() {
        let (start, mut after) = (rest, rest);
        let header = alloy_rlp::Header::decode(&mut after).unwrap();
        let len = start.len() - after.len() + header.payload_length;
        items.push(&start[..len]);
        rest = &start[len..];
    }
    items
}
/// What an RLP string or integer holds.
fn payload(mut item: &[u8]) -> &[u8] {
    let header = alloy_rlp::Header::decode(&mut item).unwrap();
    &item[..header.payload_length]
}

/// Each transaction in a block's body is an EIP-1559 transaction whose
/// signature is its sender's: the address recovered from it is the account
/// the EVM ran it for.
#[test]
fn each_transaction_of_a_block_is_signed_by_its_sender() {
    use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
    let (chain, keys, _) = chain();
    let senders = [1usize, 2, 3, 1, 0];
    for (signed, sender) in chain.blocks[2].transactions.iter().zip(senders) {
        assert_eq!(signed[0], 2, "the EIP-1559 type");
        let fields = items(&signed[1..]);
        assert_eq!(fields.len(), 12);
        assert_eq!(payload(fields[0]), 31337u16.to_be_bytes(), "the chain's id");
        // What was signed: the type and the first nine fields.
        let mut unsigned = vec![2];
        unsigned.extend_from_slice(&rlp::list(
            &fields[..9].iter().map(|f| f.to_vec()).collect::<Vec<_>>(),
        ));
        let word = |item: &[u8]| {
            let mut word = [0u8; 32];
            word[32 - payload(item).len()..].copy_from_slice(payload(item));
            word
        };
        let signature = Signature::from_scalars(word(fields[10]), word(fields[11])).unwrap();
        let parity = payload(fields[9]).first().copied().unwrap_or(0);
        let key = VerifyingKey::recover_from_prehash(
            keccak256(&unsigned).as_slice(),
            &signature,
            RecoveryId::from_byte(parity).unwrap(),
        )
        .unwrap();
        let point = key.to_encoded_point(false);
        assert_eq!(
            keccak256(&point.as_bytes()[1..])[12..],
            keys[sender].address[..]
        );
    }
}

// ---------------------------------------------------------------------------
// A transaction somebody else signed (what the development node is sent).

/// AN OUTSIDE CASE, not made by this code: Ethereum's own transaction tests
/// (github.com/ethereum/tests at c67e485ff8b5be9abc8ad15345ec21aa22e290d9,
/// TransactionTests/ttEIP1559/GasLimitPriceProductOverflowtMinusOne.json):
/// the bytes, and the hash and the sender every client must find for them.
const OUTSIDE_TX: &str = "02f885018084773594009f02ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff82520894095e7baea6a6c7c4c2dfeb977efac326af552d878080c080a05cbd172231fc0735e0fb994dd5b1a4939170a260b36f0427a8a80866b063b948a07c230f7f578dd61785c93361b9871c0706ebfa6d06e3f4491dc9558c5202ed36";
const OUTSIDE_HASH: &str = "dad8bff3ecfcf95169b1d5625b47f3372be795802bc4fe570991cf332f609334";
const OUTSIDE_SENDER: Address = address!("ae2aec498d20869d441eaaf708fb1e375ae1787d");

#[test]
fn a_signed_transaction_is_read_as_ethereum_reads_it() {
    use ethbridge_fixtures::chain::decode;
    let raw = hex::decode(OUTSIDE_TX).unwrap();
    let tx = decode(&raw).unwrap();
    assert_eq!(tx.from, OUTSIDE_SENDER, "the sender Ethereum's tests name");
    assert_eq!(hex::encode(tx.hash), OUTSIDE_HASH);
    assert_eq!((tx.chain_id, tx.nonce, tx.gas), (1, 0, 21_000));
    assert_eq!(tx.tip, U256::from(2_000_000_000u64));
    let mut fee = vec![0x02];
    fee.extend_from_slice(&[0xff; 30]);
    assert_eq!(tx.max_fee, U256::from_be_slice(&fee));
    assert_eq!(
        tx.to,
        Some(address!("095e7baea6a6c7c4c2dfeb977efac326af552d87"))
    );
    assert_eq!((tx.value, tx.data.len(), tx.parity), (U256::ZERO, 0, 0));

    // The other parity is another signer; one changed byte of what was
    // signed is another signer too (or no signer at all).
    let at = raw.len() - 67;
    assert_eq!(raw[at], 0x80, "the parity: zero");
    let mut other = raw.clone();
    other[at] = 0x01;
    assert_ne!(decode(&other).unwrap().from, OUTSIDE_SENDER);
    let mut changed = raw.clone();
    changed[40] ^= 1; // a byte of the recipient
    assert_ne!(
        decode(&changed).map(|tx| tx.from).ok(),
        Some(OUTSIDE_SENDER)
    );

    // What is not such a transaction is refused in words.
    let refused = |raw: &[u8], why: &str| {
        let said = decode(raw).unwrap_err();
        assert!(said.contains(why), "{said}");
    };
    refused(&[], "first byte is not 02");
    refused(&raw[1..], "first byte is not 02");
    refused(&raw[..raw.len() - 1], "encoding");
    let mut longer = raw.clone();
    longer.push(0);
    refused(&longer, "bytes follow");
    let mut parity = raw.clone();
    parity[at] = 0x02;
    refused(&parity, "parity is 0 or 1");
}

#[test]
fn what_this_chain_signs_is_read_back_and_a_high_s_is_refused() {
    use ethbridge_fixtures::chain::{decode, sign};
    let key = Key::new(&format!("{:064x}", 5));
    let tx = Tx::call(&key, SOMEONE, vec![1, 2, 3]).value(U256::from(7));
    let raw = sign(31337, 4, &tx);
    let read = decode(&raw).unwrap();
    assert_eq!(read.from, key.address);
    assert_eq!((read.chain_id, read.nonce, read.gas), (31337, 4, 1_000_000));
    assert_eq!((read.to, read.value), (Some(SOMEONE), U256::from(7)));
    assert_eq!(read.data, vec![1, 2, 3]);
    assert_eq!(read.hash, keccak256(&raw));

    // The same signature with s in the upper half (n - s, and the other
    // parity) is of the same key, and Ethereum refuses it (EIP-2).
    let n = U256::from_be_slice(
        &hex::decode("fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141").unwrap(),
    );
    let fields = items(&raw[1..]);
    let mut high: Vec<Vec<u8>> = fields[..9].iter().map(|f| f.to_vec()).collect();
    high.push(rlp::uint(u64::from(read.parity ^ 1)));
    high.push(rlp::uint(read.r));
    high.push(rlp::uint(n - read.s));
    let mut high_s = vec![2];
    high_s.extend_from_slice(&rlp::list(&high));
    assert!(decode(&high_s).unwrap_err().contains("upper half"));
}

#[test]
fn a_transaction_somebody_else_signed_is_run_or_refused_whole() {
    use ethbridge_fixtures::chain::sign;
    let keys: Vec<Key> = (1..=2u8).map(|n| Key::new(&format!("{n:064x}"))).collect();
    let mut chain = Chain::new(31337, 1_000, &[(keys[0].address, eth())]);
    let send = |chain: &Chain, key: &Key, wei: U256| {
        sign(
            31337,
            chain.nonce(key.address),
            &Tx::call(key, SOMEONE, vec![]).value(wei),
        )
    };

    // It is run with the fees it offers, in a block of its own.
    let raw = send(&chain, &keys[0], U256::from(1_000));
    let block = chain.mine_raw(1_012, &raw).unwrap().clone();
    assert_eq!((block.number, block.transactions.len()), (1, 1));
    assert_eq!(block.receipts[0].transaction_hash, keccak256(&raw));
    assert!(block.receipts[0].success);
    assert_eq!(block.receipts[0].gas_used, 21_000);
    assert_eq!(chain.balance(SOMEONE), U256::from(1_000));
    assert_eq!(chain.nonce(keys[0].address), 1);
    // The block is one of the chain's: its receipt is proven as any other.
    assert!(!chain.receipt_proof(1, 0).is_empty());

    // Refused, in words, and the chain is as it was: the same bytes again
    // (the nonce is used), another chain's, a sender with nothing, a block
    // that is not later, and bytes that are no transaction.
    let before = (chain.head().hash, chain.balance(SOMEONE));
    let mut refused = |raw: &[u8], at: u64, why: &str| {
        let said = chain.mine_raw(at, raw).map(|b| b.number).unwrap_err();
        assert!(said.to_lowercase().contains(why), "{said}");
        assert_eq!((chain.head().hash, chain.balance(SOMEONE)), before);
    };
    refused(&raw, 1_024, "nonce");
    let elsewhere = sign(1, 1, &Tx::call(&keys[0], SOMEONE, vec![]));
    refused(&elsewhere, 1_024, "and this is chain 31337");
    let poor = sign(31337, 0, &Tx::call(&keys[1], SOMEONE, vec![]));
    refused(&poor, 1_024, "fund");
    let next = sign(31337, 1, &Tx::call(&keys[0], SOMEONE, vec![]));
    refused(&next, 1_012, "later than its parent");
    refused(&[2, 0xc0], 1_024, "the chain id: input too short");

    // What a call would do is run on a copy: nothing is kept.
    use revm::context_interface::result::ExecutionResult;
    let result = chain
        .simulate(keys[0].address, Some(SOMEONE), U256::from(5), vec![])
        .unwrap();
    let ExecutionResult::Success { gas, .. } = result else {
        panic!("a transfer succeeds");
    };
    assert_eq!(gas.total_gas_spent(), 21_000);
    assert_eq!((chain.head().hash, chain.balance(SOMEONE)), before);
    assert!(chain
        .simulate(keys[1].address, Some(SOMEONE), U256::from(5), vec![])
        .is_err());
}
