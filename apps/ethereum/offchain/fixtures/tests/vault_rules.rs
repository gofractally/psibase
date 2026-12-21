//! The vault's own rules, asked of the checked-in code in the EVM after the
//! fixture's three blocks: what the script that made the old fixture
//! checked on its way (deposit units, plain transfers, who may sign and in
//! what order, replay, and that a claim pays the signed recipient).
use ethbridge_fixtures::{
    abi,
    chain::Tx,
    vault::{self, Signer},
};
use revm::primitives::{keccak256, Address, B256, U256};

fn units(n: u64) -> U256 {
    U256::from(n) * U256::from(vault::UNIT)
}
/// The text of a `require` that failed.
fn reason(revert: &[u8]) -> String {
    assert_eq!(revert[..4], abi::selector("Error(string)"), "{revert:?}");
    let len = U256::from_be_slice(&revert[36..68]).to::<usize>();
    String::from_utf8(revert[68..68 + len].to_vec()).unwrap()
}

#[test]
fn the_vault_keeps_its_rules() {
    let mut run = vault::run();
    let (vault, anyone) = (run.vault, run.deployer.address);
    let recipient = Address::from_slice(&hex::decode(vault::RECIPIENT).unwrap());
    let claim = abi::call("claimFor(address)", &[abi::address(recipient)]);
    {
        let chain = &run.chain;
        let ask = |value: U256, data: Vec<u8>| chain.call(anyone, vault, value, data);
        let refused = |value: U256, data: Vec<u8>| reason(&ask(value, data).unwrap_err());
        let number = |signature: &str, arguments: &[abi::Value]| {
            U256::from_be_slice(&ask(U256::ZERO, abi::call(signature, arguments)).unwrap())
        };
        let deposit = |to: u64| abi::call("deposit(uint64)", &[abi::uint(to)]);

        // A deposit is whole units, for somebody. Plain ETH is not taken.
        assert!(ask(units(1), deposit(123)).is_ok());
        assert_eq!(refused(U256::from(1), deposit(123)), "deposit units");
        assert_eq!(
            refused(units(1) + U256::from(1), deposit(123)),
            "deposit units"
        );
        assert_eq!(refused(units(1), deposit(0)), "deposit units");
        assert!(ask(units(1), vec![]).is_err());

        // Batch 0 was executed: its payment is set aside for its recipient,
        // and the same call does nothing a second time.
        assert_eq!(number("nextBatch()", &[]), U256::from(1));
        assert_eq!(number("nextDeposit()", &[]), U256::from(2));
        assert_eq!(number("allocated()", &[]), units(vault::PAYMENT));
        assert_eq!(
            number("claimable(address)", &[abi::address(recipient)]),
            units(vault::PAYMENT)
        );
        assert_eq!(refused(U256::ZERO, run.calldata.clone()), "batch shape");

        // Batch 1: any two of the three signers, in the order of their
        // addresses, and nobody else.
        let execute = |amount: u64, signatures: [&Vec<u8>; 2]| {
            abi::call(
                "execute(uint256,address[],uint64[],bytes[])",
                &[
                    abi::uint(1u64),
                    abi::Value::Array(vec![abi::address(recipient)]),
                    abi::Value::Array(vec![abi::uint(amount)]),
                    abi::Value::Array(
                        signatures
                            .iter()
                            .map(|s| abi::Value::Bytes(s.to_vec()))
                            .collect(),
                    ),
                ],
            )
        };
        let signed = |amount: u64, signer: &Signer| {
            let mut packed = recipient.to_vec();
            packed.extend_from_slice(&amount.to_be_bytes());
            let digest = ask(
                U256::ZERO,
                abi::call(
                    "digest(uint256,bytes32)",
                    &[abi::uint(1u64), abi::bytes32(keccak256(&packed))],
                ),
            )
            .unwrap();
            hex::decode(signer.sign(B256::from_slice(&digest)).standard).unwrap()
        };
        let mut signers: Vec<&Signer> = run.signers.iter().collect();
        signers.sort_by_key(|s| s.address);
        let amount = 100_000;
        let [a, b, c] = [0, 1, 2].map(|i| signed(amount, signers[i]));
        for pair in [[&a, &b], [&a, &c], [&b, &c]] {
            assert!(ask(U256::ZERO, execute(amount, pair)).is_ok());
        }
        let authority = "signature authority";
        // One signer twice; the two in the other order.
        assert_eq!(refused(U256::ZERO, execute(amount, [&a, &a])), authority);
        assert_eq!(refused(U256::ZERO, execute(amount, [&b, &a])), authority);
        // Another amount than was signed.
        assert_eq!(
            refused(U256::ZERO, execute(amount + 1, [&a, &b])),
            authority
        );
        // A signer and a stranger, in the order of their addresses.
        let stranger = Signer::new(4);
        let other = signed(amount, &stranger);
        let pair = if stranger.address > signers[0].address {
            [&a, &other]
        } else {
            [&other, &a]
        };
        assert_eq!(refused(U256::ZERO, execute(amount, pair)), authority);
        // A signature that is not 65 bytes.
        let short = a[..64].to_vec();
        assert_eq!(
            refused(U256::ZERO, execute(amount, [&short, &b])),
            "signature size"
        );
        // More than the vault holds beyond what is already set aside:
        // 1,000,000 units came in and 800,000 are allocated.
        let all = vault::DEPOSIT - vault::PAYMENT;
        let [a, b] = [0, 1].map(|i| signed(all, signers[i]));
        assert!(ask(U256::ZERO, execute(all, [&a, &b])).is_ok());
        let [a, b] = [0, 1].map(|i| signed(all + 1, signers[i]));
        assert_eq!(
            refused(U256::ZERO, execute(all + 1, [&a, &b])),
            "unallocated reserve"
        );
    }

    // Anyone claims for the recipient: the ETH goes to the recipient, once.
    let time = run.chain.head().timestamp + 12;
    let claimed = &run
        .chain
        .mine(time, vec![Tx::call(&run.deployer, vault, claim.clone())])
        .receipts[0];
    assert!(claimed.success);
    assert_eq!(run.chain.balance(recipient), units(vault::PAYMENT));
    assert_eq!(
        run.chain.balance(vault),
        units(vault::DEPOSIT - vault::PAYMENT)
    );
    let again = run.chain.call(anyone, vault, U256::ZERO, claim);
    assert_eq!(reason(&again.unwrap_err()), "nothing allocated");
    let allocated = run
        .chain
        .call(anyone, vault, U256::ZERO, abi::call("allocated()", &[]));
    assert_eq!(U256::from_be_slice(&allocated.unwrap()), U256::ZERO);
}
