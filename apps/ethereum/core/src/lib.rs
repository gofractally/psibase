//! The bridge's rules that need no chain: a batch's payments, their hash,
//! the EIP-712 digest the providers sign and the call that executes it on
//! the vault (version "2": a payment names its coin), the exact reading of
//! the vault's events, and the split of a deposit's fee.
//!
//! An address is 20 bytes and a hash 32, as bytes. Text appears only where
//! another service's interface is text: the relay's facts (hex), and the
//! signing app's keys and signatures (hex).
use ethrelay_core::{self as eth, bytes, ensure, keccak, Result};

pub use ethrelay_core::Hash;
/// An Ethereum address: an account, or a coin's contract.
pub type Address = [u8; 20];
/// ETH among the coins: the contract address of all zeros, as the vault
/// has it.
pub const ETH: Address = [0; 20];
/// The most payments one batch has (the vault's own limit).
pub const MAX_PAYMENTS: usize = 32;
/// The most decimal places a coin's units have here (the vault's own limit).
pub const MAX_PLACES: u8 = 8;
/// The most decimals a coin can say (10^77 is the largest power of ten in
/// 256 bits; the vault's own limit).
pub const MAX_DECIMALS: u8 = 77;

pub const CONFIGURED: &str = "Configured(bytes32,uint256,address,address,address)";
pub const REGISTERED: &str = "Registered(address,uint8,uint8,uint256)";
pub const DEPOSITED: &str = "Deposit(uint64,uint64,address,uint64)";
pub const EXECUTED: &str = "BatchExecuted(uint256,bytes32)";
pub const EXECUTE: &str = "execute(uint256,address[],address[],uint64[],bytes[])";

pub fn word(n: u64) -> Hash {
    let mut r = [0; 32];
    r[24..].copy_from_slice(&n.to_be_bytes());
    r
}
fn address_word(a: &Address) -> Hash {
    let mut r = [0; 32];
    r[12..].copy_from_slice(a);
    r
}
/// The Ethereum address of a secp256k1 public key (compressed, in hex: the
/// signing app's form).
pub fn public_address(public: &str) -> Result<Address> {
    let p = secp256k1::PublicKey::from_slice(&hex::decode(public).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(keccak(&p.serialize_uncompressed()[1..])[12..]
        .try_into()
        .unwrap())
}

/// An address as an Ethereum wallet shows it: whole, with `0x`, in the
/// checksum form (EIP-55: a letter is a capital where the Keccak-256 of
/// the 40 lower-case digits says so). A person compares it with what a
/// wallet or an explorer shows, and a digit copied wrong does not pass
/// there.
pub fn address_text(address: &Address) -> String {
    let lower = eth::hex(address);
    let hash = keccak(lower.as_bytes());
    let mut text = String::with_capacity(42);
    text.push_str("0x");
    for (at, digit) in lower.chars().enumerate() {
        let nibble = if at % 2 == 0 {
            hash[at / 2] >> 4
        } else {
            hash[at / 2] & 15
        };
        text.push(if nibble >= 8 {
            digit.to_ascii_uppercase()
        } else {
            digit
        });
    }
    text
}

/// One payment of a batch: the request it pays, the coin's contract
/// ([`ETH`]: ETH), who receives it, and how many units of the coin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Payment {
    pub request: u64,
    pub coin: Address,
    pub receiver: Address,
    pub units: u64,
}

/// The hash of a batch's payments, as the vault makes it: keccak-256 of
/// each payment's coin (20 bytes), receiver (20) and units (8, big-endian),
/// one after another. The request's number is no part of it.
pub fn payments_hash(payments: &[Payment]) -> Result<Hash> {
    ensure(
        !payments.is_empty() && payments.len() <= MAX_PAYMENTS,
        "ETH batch payment limit",
    )?;
    let mut data = Vec::with_capacity(payments.len() * 48);
    for p in payments {
        ensure(p.units > 0, "Empty ETH payment")?;
        ensure(p.receiver != [0; 20], "Zero Ethereum recipient")?;
        data.extend_from_slice(&p.coin);
        data.extend_from_slice(&p.receiver);
        data.extend_from_slice(&p.units.to_be_bytes());
    }
    Ok(keccak(&data))
}

/// The EIP-712 digest of batch `nonce` for the vault at `vault`: what two
/// providers sign, and what the vault's `digest` answers. The domain is
/// version "2" (a batch signed for the vault before coins is not signed
/// for this one).
pub fn digest(
    chain: u64,
    vault: &Address,
    deployment: &Hash,
    nonce: u64,
    payments: &[Payment],
) -> Result<Hash> {
    // (The vault refuses a batch that pays the vault itself.)
    ensure(
        payments.iter().all(|p| p.receiver != *vault),
        "The vault is no recipient",
    )?;
    let mut data = vec![];
    data.extend_from_slice(&keccak(b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract,bytes32 salt)"));
    data.extend_from_slice(&keccak(b"PsibaseETHBridge"));
    data.extend_from_slice(&keccak(b"2"));
    data.extend_from_slice(&word(chain));
    data.extend_from_slice(&address_word(vault));
    data.extend_from_slice(deployment);
    let domain = keccak(&data);
    let mut body = keccak(b"Batch(uint256 nonce,bytes32 paymentsHash)").to_vec();
    body.extend_from_slice(&word(nonce));
    body.extend_from_slice(&payments_hash(payments)?);
    let mut signed = vec![0x19, 0x01];
    signed.extend_from_slice(&domain);
    signed.extend_from_slice(&keccak(&body));
    Ok(keccak(&signed))
}

/// A provider's signature (`signature`: r and s, in hex) of `hash` by the
/// key `public` (compressed, in hex), as the vault reads it: r, s and v
/// (27 or 28). Refused unless it is that key's signature, with a low s.
pub fn recoverable(public: &str, hash: &Hash, signature: &str) -> Result<[u8; 65]> {
    use secp256k1::{
        ecdsa::{RecoverableSignature, RecoveryId, Signature},
        Message, PublicKey, Secp256k1,
    };
    let public = PublicKey::from_slice(&hex::decode(public).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let raw = bytes::<64>(signature)?;
    let sig = Signature::from_compact(&raw).map_err(|e| e.to_string())?;
    let mut normalized = sig;
    normalized.normalize_s();
    ensure(normalized == sig, "High-S signature")?;
    let hash = Message::from_digest(*hash);
    let secp = Secp256k1::verification_only();
    secp.verify_ecdsa(&hash, &sig, &public)
        .map_err(|e| e.to_string())?;
    for v in 0..2 {
        let id = RecoveryId::from_i32(v).unwrap();
        let recoverable =
            RecoverableSignature::from_compact(&raw, id).map_err(|e| e.to_string())?;
        if secp.recover_ecdsa(&hash, &recoverable).ok() == Some(public) {
            let mut encoded = [0; 65];
            encoded[..64].copy_from_slice(&raw);
            encoded[64] = 27 + v as u8;
            return Ok(encoded);
        }
    }
    Err("Unrepresentable Ethereum recovery ID".into())
}

/// The words of the data of `event`, written by the vault at `vault`:
/// refused unless the log's address is the vault's, its one topic is the
/// event's, and its data is exactly `count` words.
fn words(fact: &eth::ReceiptFact, vault: &Address, event: &str, count: usize) -> Result<Vec<Hash>> {
    ensure(
        fact.address == eth::hex(vault) && fact.topics == vec![eth::hex(keccak(event.as_bytes()))],
        "Wrong vault event",
    )?;
    let data = hex::decode(&fact.data).map_err(|e| e.to_string())?;
    ensure(data.len() == count * 32, "Vault event data length")?;
    Ok(data
        .chunks_exact(32)
        .map(|d| d.try_into().unwrap())
        .collect())
}
/// A word that holds a number of 64 bits.
fn small(w: Hash) -> Result<u64> {
    ensure(w[..24] == [0; 24], "Vault integer overflow")?;
    Ok(u64::from_be_bytes(w[24..].try_into().unwrap()))
}
/// A word that holds a number of 8 bits.
fn tiny(w: Hash) -> Result<u8> {
    ensure(w[..31] == [0; 31], "Vault integer overflow")?;
    Ok(w[31])
}
/// A word that holds an address.
fn padded(w: Hash) -> Result<Address> {
    ensure(w[..12] == [0; 12], "Vault address padding")?;
    Ok(w[12..].try_into().unwrap())
}
/// 10^n as a number of 256 bits (n at most [`MAX_DECIMALS`]).
fn power_of_ten(n: u8) -> Hash {
    let mut r = word(1);
    for _ in 0..n {
        let mut carry = 0u16;
        for b in r.iter_mut().rev() {
            let v = u16::from(*b) * 10 + carry;
            *b = v as u8;
            carry = v >> 8;
        }
    }
    r
}

/// The vault's `Deposit(uint64 id, uint64 recipient, address coin, uint64
/// amountUnits)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deposited {
    /// The vault's number of the deposit: 1, 2, 3...
    pub id: u64,
    /// The number of the account it is for.
    pub owner: u64,
    /// The coin's contract ([`ETH`]: ETH).
    pub coin: Address,
    pub units: u64,
}
pub fn deposit(fact: &eth::ReceiptFact, vault: &Address) -> Result<Deposited> {
    let w = words(fact, vault, DEPOSITED, 4)?;
    let r = Deposited {
        id: small(w[0])?,
        owner: small(w[1])?,
        coin: padded(w[2])?,
        units: small(w[3])?,
    };
    ensure(
        r.id > 0 && r.owner > 0 && r.units > 0,
        "Invalid ETH deposit",
    )?;
    Ok(r)
}

/// The vault's `BatchExecuted(uint256 nonce, bytes32 paymentsHash)`: the
/// batch's number, and the hash of the payments the vault paid or kept.
pub fn completed(fact: &eth::ReceiptFact, vault: &Address) -> Result<(u64, Hash)> {
    let w = words(fact, vault, EXECUTED, 2)?;
    Ok((small(w[0])?, w[1]))
}

/// The vault's `Registered(address coin, uint8 decimals, uint8 places,
/// uint256 unit)`: a coin's contract, the decimals it said, and the places
/// its units have here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registered {
    pub coin: Address,
    pub decimals: u8,
    pub places: u8,
}
/// Refused too unless the numbers are ones the vault can have written: at
/// most [`MAX_PLACES`] places and no more than the decimals, at most
/// [`MAX_DECIMALS`] decimals, a unit of exactly 10^(decimals - places), and
/// a coin that is not ETH.
pub fn registered(fact: &eth::ReceiptFact, vault: &Address) -> Result<Registered> {
    let w = words(fact, vault, REGISTERED, 4)?;
    let r = Registered {
        coin: padded(w[0])?,
        decimals: tiny(w[1])?,
        places: tiny(w[2])?,
    };
    ensure(
        r.coin != ETH
            && r.coin != *vault
            && r.decimals <= MAX_DECIMALS
            && r.places <= MAX_PLACES
            && r.places <= r.decimals
            && w[3] == power_of_ten(r.decimals - r.places),
        "Invalid coin registration",
    )?;
    Ok(r)
}

/// The vault's `Configured(bytes32 deployment, uint256 chainId, address
/// signer0, address signer1, address signer2)`.
pub fn configured(fact: &eth::ReceiptFact, vault: &Address) -> Result<(Hash, u64, [Address; 3])> {
    let w = words(fact, vault, CONFIGURED, 5)?;
    let mut keys = [[0; 20]; 3];
    for (key, word) in keys.iter_mut().zip(&w[2..]) {
        *key = padded(*word)?;
        ensure(*key != [0; 20], "Zero Ethereum signer")?;
    }
    Ok((w[0], small(w[1])?, keys))
}

/// A deposit's units, split: what its owner is credited, what the treasury
/// keeps, and what whoever proved it is paid.
pub fn split(value: u64, fee_bps: u16, publisher_bps: u16) -> Result<(u64, u64, u64)> {
    ensure(
        fee_bps <= 100 && publisher_bps <= 10000,
        "ETH deposit fee policy",
    )?;
    let fee = (u128::from(value) * u128::from(fee_bps) / 10000) as u64;
    let bounty = (u128::from(fee) * u128::from(publisher_bps) / 10000) as u64;
    Ok((value - fee, fee - bounty, bounty))
}

/// The data of the call that executes batch `nonce` on the vault: the ABI
/// encoding of `execute(uint256,address[],address[],uint64[],bytes[])`,
/// with the two signatures in the order the vault asks for.
pub fn calldata(nonce: u64, payments: &[Payment], signatures: &[[u8; 65]]) -> Result<Vec<u8>> {
    ensure(signatures.len() == 2, "Two signatures required")?;
    let _ = payments_hash(payments)?;
    let count = word(payments.len() as u64);
    let (mut coins, mut receivers, mut amounts) = (count.to_vec(), count.to_vec(), count.to_vec());
    for p in payments {
        coins.extend_from_slice(&address_word(&p.coin));
        receivers.extend_from_slice(&address_word(&p.receiver));
        amounts.extend_from_slice(&word(p.units));
    }
    let mut sigs = word(2).to_vec();
    sigs.extend_from_slice(&word(64));
    sigs.extend_from_slice(&word(64 + 128));
    for sig in signatures {
        sigs.extend_from_slice(&word(65));
        sigs.extend_from_slice(sig);
        sigs.resize(sigs.len() + 31, 0);
    }
    // Five words lead: the number, and where each of the four lists starts.
    let lists = [&coins, &receivers, &amounts, &sigs];
    let mut data = keccak(EXECUTE.as_bytes())[..4].to_vec();
    data.extend_from_slice(&word(nonce));
    let mut at = 5 * 32;
    for list in lists {
        data.extend_from_slice(&word(at as u64));
        at += list.len();
    }
    for list in lists {
        data.extend_from_slice(list);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The test evidence: what the checked-in vault did in an EVM
    /// (`offchain/fixtures`). Its digests are the vault's own answers, its
    /// payments' hashes are in the vault's events, and its call data is by
    /// that generator's general ABI encoder, which the vault then took:
    /// none of it was made by this crate.
    fn fixture() -> Value {
        serde_json::from_str(include_str!("../fixtures/vault-fixture.json")).unwrap()
    }
    fn text(value: &Value) -> &str {
        value.as_str().unwrap()
    }
    /// EIP-55's own examples (mixed, all capitals, all lower case), and the
    /// two coins of the bridge's test evidence as a second program wrote
    /// them: each is its own checksum form, from its bytes.
    #[test]
    fn an_address_is_written_in_the_checksum_form() {
        for written in [
            "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
            "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
            "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
            "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
            "0x52908400098527886E0F7030069857D2E4169EE7",
            "0x8617E340B3D01FA5F11F306F4090FD50E238070D",
            "0xde709f2102306220921060314715629080e2fb77",
            "0x27b1fdb04752bbc536007a920d24acb045561c26",
            "0x5b1869D9A4C187F2EAa108f3062412ecf0526b24",
            "0xCfEB869F69431e42cdB54A4F4f105C19C080A601",
        ] {
            let address = bytes::<20>(&written[2..].to_lowercase()).unwrap();
            assert_eq!(address_text(&address), written);
        }
    }
    fn vault(f: &Value) -> Address {
        bytes::<20>(text(&f["vault"])).unwrap()
    }
    fn fact(f: &Value, name: &str) -> eth::ReceiptFact {
        serde_json::from_value(f[name]["fact"]["fact"].clone()).unwrap()
    }
    fn payments(batch: &Value) -> Vec<Payment> {
        batch["payments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Payment {
                request: p["request"].as_u64().unwrap(),
                coin: bytes::<20>(text(&p["coin"])).unwrap(),
                receiver: bytes::<20>(text(&p["address"])).unwrap(),
                units: p["amount"].as_u64().unwrap(),
            })
            .collect()
    }
    /// The fixture's three batches: batch 0 (the file's own top), the
    /// mixed one and the one with a kept payment.
    fn batches(f: &Value) -> [(u64, &Value); 3] {
        [(0, f), (1, &f["mixed"]), (2, &f["kept"])]
    }

    #[test]
    fn digest_hash_and_call_data_are_what_the_vault_answered_and_took() {
        let f = fixture();
        let vault = vault(&f);
        let deployment = bytes::<32>(text(&f["deployment"])).unwrap();
        let mut coins = 0;
        for (nonce, batch) in batches(&f) {
            let payments = payments(batch);
            coins += payments.iter().filter(|p| p.coin != ETH).count();
            let hash = digest(1337, &vault, &deployment, nonce, &payments).unwrap();
            assert_eq!(eth::hex(hash), batch["digest"], "batch {nonce}");
            assert_eq!(
                eth::hex(payments_hash(&payments).unwrap()),
                batch["payments_hash"]
            );
            let mut signatures = vec![];
            for s in batch["signatures"].as_array().unwrap() {
                let result = recoverable(text(&s["public"]), &hash, text(&s["compact"])).unwrap();
                assert_eq!(eth::hex(result), s["standard"]);
                signatures.push(result)
            }
            assert_eq!(
                eth::hex(calldata(nonce, &payments, &signatures).unwrap()),
                batch["calldata"],
                "batch {nonce}"
            );
            // Another chain, vault, deployment, number or payment: another digest.
            let other = |chain, vault: &Address, deployment: &Hash, nonce, payments: &[Payment]| {
                assert_ne!(
                    digest(chain, vault, deployment, nonce, payments).unwrap(),
                    hash
                );
            };
            other(1338, &vault, &deployment, nonce, &payments);
            other(1337, &[7; 20], &deployment, nonce, &payments);
            other(1337, &vault, &[7; 32], nonce, &payments);
            other(1337, &vault, &deployment, nonce + 1, &payments);
            for change in 0..3 {
                let mut altered = payments.clone();
                match change {
                    0 => altered[0].units += 1,
                    1 => altered[0].receiver[19] ^= 1,
                    _ => altered[0].coin[19] ^= 1,
                }
                other(1337, &vault, &deployment, nonce, &altered);
            }
            // The request a payment is for is no part of what is signed.
            let mut renumbered = payments.clone();
            renumbered[0].request += 100;
            assert_eq!(
                digest(1337, &vault, &deployment, nonce, &renumbered).unwrap(),
                hash
            );
        }
        // (The batches do pay coins other than ETH.)
        assert_eq!(coins, 3);
    }

    #[test]
    fn a_batch_is_one_to_32_payments_of_something_to_somebody_else() {
        let pay = |receiver: Address, units| Payment {
            request: 1,
            coin: ETH,
            receiver,
            units,
        };
        let good = pay([1; 20], 5);
        assert!(payments_hash(&[good]).is_ok());
        assert!(payments_hash(&[good; 32]).is_ok());
        assert_eq!(payments_hash(&[]).unwrap_err(), "ETH batch payment limit");
        assert_eq!(
            payments_hash(&[good; 33]).unwrap_err(),
            "ETH batch payment limit"
        );
        assert_eq!(
            payments_hash(&[good, pay([1; 20], 0)]).unwrap_err(),
            "Empty ETH payment"
        );
        assert_eq!(
            payments_hash(&[pay([0; 20], 5)]).unwrap_err(),
            "Zero Ethereum recipient"
        );
        let vault = [9; 20];
        assert!(digest(1, &vault, &[1; 32], 0, &[good]).is_ok());
        assert_eq!(
            digest(1, &vault, &[1; 32], 0, &[good, pay(vault, 5)]).unwrap_err(),
            "The vault is no recipient"
        );
        let signature = [1; 65];
        assert!(calldata(0, &[good], &[signature; 2]).is_ok());
        for count in [0, 1, 3] {
            assert_eq!(
                calldata(0, &[good], &vec![signature; count]).unwrap_err(),
                "Two signatures required"
            );
        }
        assert!(calldata(0, &[], &[signature; 2]).is_err());
    }

    #[test]
    fn each_event_of_the_vault_is_read_as_the_vault_wrote_it() {
        let f = fixture();
        let vault = vault(&f);
        // (The account number of `alicesmith`.)
        let alice = 655172430110654464;
        let coin = |index: usize| bytes::<20>(text(&f["coins"][index]["contract"])).unwrap();
        for (name, id, coin, units) in [
            ("deposit", 1, ETH, 1_000_000),
            ("deposit_coin", 2, coin(0), 500_000_000),
            ("deposit_tether", 3, coin(1), 250_000_000),
        ] {
            assert_eq!(
                deposit(&fact(&f, name), &vault).unwrap(),
                Deposited {
                    id,
                    owner: alice,
                    coin,
                    units
                }
            );
        }
        for (name, (nonce, batch)) in ["completed", "completed_mixed", "completed_kept"]
            .into_iter()
            .zip(batches(&f))
        {
            let (said, hash) = completed(&fact(&f, name), &vault).unwrap();
            assert_eq!(
                (said, eth::hex(hash)),
                (nonce, text(&batch["payments_hash"]).into())
            );
        }
        for (name, index, decimals, places) in [
            ("registered_coin", 0, 18, 8),
            ("registered_tether", 1, 6, 6),
        ] {
            assert_eq!(
                registered(&fact(&f, name), &vault).unwrap(),
                Registered {
                    coin: coin(index),
                    decimals,
                    places
                }
            );
        }
        let (deployment, chain, signers) = configured(&fact(&f, "config"), &vault).unwrap();
        assert_eq!(eth::hex(deployment), f["deployment"]);
        assert_eq!(chain, 1337);
        for (index, signer) in signers.iter().enumerate() {
            assert_eq!(eth::hex(signer), f["signer_addresses"][index]);
            assert_eq!(
                public_address(text(&f["signer_public_keys"][index])).unwrap(),
                *signer
            );
        }
    }

    /// `fact` with word `index` of its data replaced.
    fn with_word(fact: &eth::ReceiptFact, index: usize, word: Hash) -> eth::ReceiptFact {
        let mut changed = fact.clone();
        changed
            .data
            .replace_range(index * 64..index * 64 + 64, &eth::hex(word));
        changed
    }
    fn high(byte: usize) -> Hash {
        let mut word = [0; 32];
        word[byte] = 1;
        word
    }

    /// What every decoder refuses, whatever the event: a log of another
    /// address, with another topic, with more or fewer topics, or with data
    /// that is not exactly the event's words.
    fn refuses_what_is_not_the_event<T: std::fmt::Debug>(
        fact: &eth::ReceiptFact,
        vault: &Address,
        other_event: &str,
        read: impl Fn(&eth::ReceiptFact, &Address) -> Result<T>,
    ) {
        assert!(read(fact, vault).is_ok());
        let wrong = |change: &dyn Fn(&mut eth::ReceiptFact)| {
            let mut changed = fact.clone();
            change(&mut changed);
            read(&changed, vault).unwrap_err()
        };
        // Another contract wrote it (a coin can write any event it likes).
        assert_eq!(wrong(&|f| f.address = "00".repeat(20)), "Wrong vault event");
        let mut other = *vault;
        other[0] ^= 1;
        assert_eq!(read(fact, &other).unwrap_err(), "Wrong vault event");
        // Another event of the vault, no topic, or a second topic.
        let topic = eth::hex(keccak(other_event.as_bytes()));
        assert_eq!(
            wrong(&|f| f.topics = vec![topic.clone()]),
            "Wrong vault event"
        );
        assert_eq!(wrong(&|f| f.topics.clear()), "Wrong vault event");
        assert_eq!(
            wrong(&|f| f.topics.push(f.topics[0].clone())),
            "Wrong vault event"
        );
        // A word more, a word less, a byte less, no data.
        assert_eq!(
            wrong(&|f| f.data.push_str(&"00".repeat(32))),
            "Vault event data length"
        );
        assert_eq!(
            wrong(&|f| f.data.truncate(f.data.len() - 64)),
            "Vault event data length"
        );
        assert_eq!(
            wrong(&|f| f.data.truncate(f.data.len() - 2)),
            "Vault event data length"
        );
        assert_eq!(wrong(&|f| f.data.clear()), "Vault event data length");
    }

    #[test]
    fn every_decoder_refuses_what_is_not_exactly_the_vaults_event() {
        let f = fixture();
        let vault = vault(&f);
        let overflow = "Vault integer overflow";
        let padding = "Vault address padding";

        // Deposit(uint64,uint64,address,uint64).
        for name in ["deposit", "deposit_coin"] {
            let good = fact(&f, name);
            refuses_what_is_not_the_event(&good, &vault, EXECUTED, deposit);
            let wrong = |index, word| deposit(&with_word(&good, index, word), &vault).unwrap_err();
            // A number of more than 64 bits, in each place a number is.
            for index in [0, 1, 3] {
                assert_eq!(wrong(index, high(23)), overflow);
                assert_eq!(wrong(index, high(0)), overflow);
                assert_eq!(wrong(index, [0; 32]), "Invalid ETH deposit");
            }
            // A coin's word with anything above its 20 bytes.
            assert_eq!(wrong(2, high(11)), padding);
            assert_eq!(wrong(2, high(0)), padding);
        }
        // The old vault's event, of three words, is not this vault's.
        let mut old = fact(&f, "deposit");
        old.topics = vec![eth::hex(keccak(b"Deposit(uint64,uint64,uint64)"))];
        old.data.truncate(3 * 64);
        assert_eq!(deposit(&old, &vault).unwrap_err(), "Wrong vault event");

        // BatchExecuted(uint256,bytes32).
        let good = fact(&f, "completed_mixed");
        refuses_what_is_not_the_event(&good, &vault, DEPOSITED, completed);
        let wrong = |index, word| completed(&with_word(&good, index, word), &vault).unwrap_err();
        assert_eq!(wrong(0, high(23)), overflow);
        assert_eq!(wrong(0, high(0)), overflow);
        // (Any 32 bytes are a hash: the service compares it to its batch's.)
        assert!(completed(&with_word(&good, 1, [0xff; 32]), &vault).is_ok());
        let mut old = good.clone();
        old.topics = vec![eth::hex(keccak(b"BatchExecuted(uint256,bytes32,uint64)"))];
        old.data.push_str(&"00".repeat(32));
        assert_eq!(completed(&old, &vault).unwrap_err(), "Wrong vault event");

        // Registered(address,uint8,uint8,uint256).
        let invalid = "Invalid coin registration";
        for name in ["registered_coin", "registered_tether"] {
            let good = fact(&f, name);
            refuses_what_is_not_the_event(&good, &vault, CONFIGURED, registered);
            let wrong =
                |index, word| registered(&with_word(&good, index, word), &vault).unwrap_err();
            assert_eq!(wrong(0, high(11)), padding);
            assert_eq!(wrong(0, high(0)), padding);
            // ETH and the vault itself are never registered.
            assert_eq!(wrong(0, [0; 32]), invalid);
            assert_eq!(wrong(0, address_word(&vault)), invalid);
            // Decimals and places are numbers of 8 bits.
            for index in [1, 2] {
                assert_eq!(wrong(index, high(30)), overflow);
                assert_eq!(wrong(index, high(0)), overflow);
            }
            // More decimals than there can be; more places than 8, or than
            // the decimals; a unit that is not ten to their difference.
            assert_eq!(wrong(1, word(78)), invalid);
            assert_eq!(wrong(2, word(9)), invalid);
            assert_eq!(wrong(2, word(7)), invalid);
            assert_eq!(wrong(3, word(3)), invalid);
            assert_eq!(wrong(3, [0; 32]), invalid);
            assert_eq!(wrong(3, high(0)), invalid);
        }
        // A registration the vault can write, word by word: 77 decimals, 8
        // places, a unit of 10^69; and one with more places than decimals.
        let good = fact(&f, "registered_tether");
        let set = |decimals, places, unit| {
            let fact = with_word(&good, 1, word(decimals));
            let fact = with_word(&fact, 2, word(places));
            registered(&with_word(&fact, 3, unit), &vault)
        };
        assert_eq!(
            set(77, 8, power_of_ten(69)).unwrap(),
            Registered {
                coin: bytes::<20>(text(&f["coins"][1]["contract"])).unwrap(),
                decimals: 77,
                places: 8
            }
        );
        assert!(set(0, 0, word(1)).is_ok());
        assert_eq!(set(3, 4, word(1)).unwrap_err(), invalid);
        assert_eq!(set(77, 8, power_of_ten(68)).unwrap_err(), invalid);
        // (Ten to the 20th does not fit 64 bits: the power is of 256.)
        assert_eq!(
            power_of_ten(20)[23..],
            [0x05, 0x6b, 0xc7, 0x5e, 0x2d, 0x63, 0x10, 0, 0]
        );
        assert_eq!(power_of_ten(0), word(1));
        assert_eq!(power_of_ten(18), word(1_000_000_000_000_000_000));

        // Configured(bytes32,uint256,address,address,address).
        let good = fact(&f, "config");
        refuses_what_is_not_the_event(&good, &vault, REGISTERED, configured);
        let wrong = |index, word| configured(&with_word(&good, index, word), &vault).unwrap_err();
        assert_eq!(wrong(1, high(23)), overflow);
        for index in [2, 3, 4] {
            assert_eq!(wrong(index, high(11)), padding);
            assert_eq!(wrong(index, [0; 32]), "Zero Ethereum signer");
        }
    }

    #[test]
    fn the_fee_of_a_deposit_is_split_and_nothing_is_lost() {
        for amount in [1, 999, 1000, 1000000, u64::MAX] {
            let (net, treasury, bounty) = split(amount, 10, 5000).unwrap();
            assert_eq!(
                u128::from(net) + u128::from(treasury) + u128::from(bounty),
                u128::from(amount)
            );
        }
        assert_eq!(split(1_000_000, 10, 5000).unwrap(), (999_000, 500, 500));
        assert_eq!(split(999, 10, 5000).unwrap(), (999, 0, 0));
        assert!(split(1, 101, 5000).is_err());
        assert!(split(1, 10, 10001).is_err());
    }
}
