//! THE ACCOUNT'S OWN ETHEREUM WALLET (`wallet`, `servers` and the
//! `wallet_` and `servers_` intents), with the host played by the test in
//! the form of the Relay plugin's tests (`wallet_host`): the user's vault,
//! the client's `outside` call with the person's list of allowed hosts, an
//! Ethereum node behind it, and the plugin's tables on the device.
//!
//! What is held to something the plugin did not make:
//! - the ADDRESSES, to the published addresses of the test phrase every
//!   development chain uses (the keys are derived here, in the test, by
//!   `bip32` and `k256`, which the plugin does not use);
//! - the TYPE-2 TRANSACTION and its signature, to a transaction of
//!   Ethereum's own test suite (cited at the test);
//! - WHAT THE PLUGIN SIGNS, to the development node of `offchain/devnode`
//!   (revm), which takes it and credits the receiver;
//! - the `v` of a signature, to `k256`'s recovery.
//!
//! Every key here is a TEST key: made in the test, worth nothing anywhere.

mod live_host;
mod wallet_host;

use ethbridge::ui::BridgeUi;
use ethereum_client_plugin::api::{send_state, vault};
use ethereum_client_plugin::evm::{self, Word};
use ethereum_client_plugin::wallet::{self, path};
use live_host::*;
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};
use wallet_host::*;

const USER: &str = "alicesmith";
/// Her own node, as she types it and as it is listed and asked.
const OWN: &str = "https://node.example";
const NODE: &str = "node.example";
/// The three nodes the app names for Ethereum itself. PLAYED HERE: nothing
/// in these tests leaves the process but to the development node on this
/// computer.
const PUBLICNODE: &str = "ethereum-rpc.publicnode.com";
const THIRDWEB: &str = "ethereum.rpc.thirdweb.com";
const NOWNODES: &str = "public-eth.nownodes.io";
const ETH: u128 = 1_000_000_000_000_000_000;
const GWEI: u64 = 1_000_000_000;
/// Somebody else on Ethereum.
const TO: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";
/// A coin's contract on the played node, and one that is not on her list.
const COIN: &str = "c0ffee254729296a45a3885639ac7e10f9d54979";
const OTHER_COIN: &str = "dac17f958d2ee523a2206206994597c13d831ec7";

/// The intents that may reach the vault or an outside host, and what each
/// may ask. EVERYTHING the plugin asks of either, in every test here, is
/// held to this table ([`only_the_six`]).
const REACH: [(&str, &[&str]); 6] = [
    (
        "wallet_open",
        &["vault_status", "vault_names", "vault_xpub"],
    ),
    ("wallet_ticket", &["vault_names", "vault_ticket"]),
    ("wallet_read", &["outside"]),
    ("wallet_quote", &["outside"]),
    ("wallet_token", &["outside"]),
    ("wallet_send", &["vault_sign", "outside"]),
];

/// What was asked of the vault and of outside hosts since it was last
/// taken, each held to the intent it was asked in.
fn only_the_six(host: &mut Played) -> Vec<Asked> {
    let asked = host.asked();
    for one in &asked {
        let may = REACH
            .iter()
            .find(|(intent, _)| *intent == one.during)
            .map(|(_, may)| *may);
        assert!(
            may.is_some_and(|may| may.contains(&one.what.as_str())),
            "{} was asked during {:?}",
            one.what,
            one.during
        );
    }
    asked
}

fn whats(asked: &[Asked]) -> Vec<&str> {
    asked.iter().map(|asked| asked.what.as_str()).collect()
}

/// The JSON-RPC methods of one request to an outside host.
fn methods(asked: &Asked) -> Vec<String> {
    let batch: Vec<Value> = serde_json::from_slice(&asked.body).expect("a batch");
    batch
        .iter()
        .map(|request| request["method"].as_str().unwrap().to_string())
        .collect()
}

/// The hosts that were asked, in order.
fn hosts(asked: &[Asked]) -> Vec<&str> {
    asked
        .iter()
        .filter(|asked| asked.what == "outside")
        .map(|asked| asked.host.as_str())
        .collect()
}

fn published(n: usize) -> String {
    PUBLISHED[n].to_lowercase()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|window| window == needle)
}

fn wallet_of(shown: &mut Shown, host: &mut Played) -> Value {
    let said = shown.now(host);
    assert_eq!(said["errors"], json!(null), "{said}");
    said["data"]["wallet"].clone()
}

fn servers_of(shown: &mut Shown, host: &mut Played) -> Value {
    let said = shown.now(host);
    assert_eq!(said["errors"], json!(null), "{said}");
    said["data"]["servers"].clone()
}

fn addresses(wallet: &Value) -> Vec<String> {
    wallet["addresses"]
        .as_array()
        .unwrap_or_else(|| panic!("{wallet}"))
        .iter()
        .map(|address| address["address"].as_str().unwrap().to_string())
        .collect()
}

/// What the wallet's address `index` holds of a coin, as it is shown.
fn held(wallet: &Value, index: usize, contract: &str) -> Option<Word> {
    wallet["addresses"][index]["held"]
        .as_array()
        .unwrap_or_else(|| panic!("{wallet}"))
        .iter()
        .find(|held| held["contract"] == contract)
        .map(|held| amount_of(&held["amount"]))
}

/// The address a signature recovers to with a recovery id, by `k256`: a
/// library the plugin does not use.
fn recovers(digest: &[u8], signature: &[u8], parity: u8) -> Option<String> {
    use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
    let signature = Signature::from_slice(signature).ok()?;
    let id = RecoveryId::from_byte(parity)?;
    let key = VerifyingKey::recover_from_prehash(digest, &signature, id).ok()?;
    let point = key.to_encoded_point(false);
    Some(evm::hex(
        &ethrelay_core::keccak(&point.as_bytes()[1..])[12..],
    ))
}

/// The bytes a node is sent for `tx` signed by the played vault's key at
/// `seed`'s address `index`, whose address is `from`: the signature made
/// again here (it is deterministic) and its `v` found by `k256`.
fn signed_here(host: &Played, seed: &str, index: u32, from: &str, tx: &evm::Tx) -> Vec<u8> {
    let digest = tx.digest();
    let signature = host.vault.sign(seed, &path(index), &digest);
    let parity = (0..2u8)
        .find(|parity| recovers(&digest, &signature, *parity).as_deref() == Some(from))
        .expect("one of the two recovers the address");
    tx.signed(parity, signature.as_slice().try_into().unwrap())
}

/// A wallet on Ethereum network 1337 (for which the app names no node)
/// with her own node given, played here and allowed, its first address
/// taken from the vault and holding 10 ETH on that node; and a view that
/// shows the wallet.
fn ready() -> (Played, Shown, String) {
    let mut host = Played::start(USER, 1337);
    host.node(NODE, Fake::new(1337));
    host.own(OWN).unwrap();
    host.open_wallet("", 0).unwrap();
    let me = published(0);
    host.fake(NODE)
        .eth
        .insert(me.clone(), evm::word_of(10 * ETH));
    let shown = Shown::open(&mut host, 1, WALLET_QUERY);
    only_the_six(&mut host);
    (host, shown, me)
}

/// A wallet on Ethereum itself (network 1), with the three nodes the app
/// names played here and allowed, each saying the first address holds one
/// ETH; and views that show the wallet and the nodes.
fn mainnet() -> (Played, Shown, Shown, String) {
    let mut host = Played::start(USER, 1);
    let me = published(0);
    for node in [PUBLICNODE, THIRDWEB, NOWNODES] {
        let mut fake = Fake::new(1);
        fake.eth.insert(me.clone(), evm::word_of(ETH));
        host.node(node, fake);
    }
    host.open_wallet("", 0).unwrap();
    let wallet = Shown::open(&mut host, 1, WALLET_QUERY);
    let servers = Shown::open(&mut host, 2, SERVERS_QUERY);
    only_the_six(&mut host);
    (host, wallet, servers, me)
}

// ---------------------------------------------------------------------------
// THE ADDRESSES
// ---------------------------------------------------------------------------

/// The faults this catches: an address made of the wrong bytes of the
/// vault's answer, by the wrong hash, or at another path than the one
/// MetaMask and a Ledger use; a key (or the chain code beside it) kept on
/// the device or written to the log; more keys asked of the vault than the
/// addresses that are missing.
#[test]
fn the_addresses_are_the_published_ones_of_the_test_phrase_and_no_key_is_kept() {
    let mut host = Played::start(USER, 1337);
    // The vault played here is a BIP39 and BIP32 vault: what THE TEST
    // derives from the phrase are the published addresses.
    for n in 0..5 {
        assert_eq!(
            host.vault.address("ethereum", &path(n as u32)),
            published(n),
            "the test's own derivation, address {n}"
        );
    }
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    let before = wallet_of(&mut shown, &mut host);
    assert_eq!(n(&before["chainId"]), 1337);
    assert_eq!(before["vault"], json!(vault::NOT_ASKED));
    assert_eq!(before["addresses"], json!([]));
    assert_eq!(
        (&before["shown"], &before["wallets"]),
        (&json!("ethereum"), &json!(["ethereum"]))
    );
    assert!(
        only_the_six(&mut host).is_empty(),
        "showing the wallet asks nobody"
    );

    host.open_wallet("", 0).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        (&wallet["vault"], &wallet["vaultSaid"]),
        (&json!(vault::READY), &json!(""))
    );
    assert_eq!(addresses(&wallet), [published(0)]);
    assert_eq!(wallet["addresses"][0]["index"], json!(0));
    // The vault was asked its state, its wallets, and ONE key: at
    // m/44'/60'/0'/0/0 of the app's own phrase, with no tweak.
    let asked = only_the_six(&mut host);
    assert_eq!(whats(&asked), ["vault_status", "vault_names", "vault_xpub"]);
    let key = psio::from_pssz::<args::vault_xpub>(&asked[2].body)
        .unwrap()
        .key;
    assert_eq!(
        (key.seed.as_str(), key.path, key.tweak),
        (
            "ethereum",
            vec![0x8000_002c, 0x8000_003c, 0x8000_0000, 0, 0],
            vec![]
        )
    );

    // Four more: the published ones, each asked of the vault once.
    host.open_wallet("", 4).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        addresses(&wallet),
        (0..5).map(published).collect::<Vec<_>>()
    );
    assert_eq!(
        whats(&only_the_six(&mut host)),
        [
            "vault_status",
            "vault_names",
            "vault_xpub",
            "vault_xpub",
            "vault_xpub",
            "vault_xpub"
        ]
    );
    // Opened again: no key is asked for an address that is held.
    host.open_wallet("", 0).unwrap();
    assert_eq!(
        whats(&only_the_six(&mut host)),
        ["vault_status", "vault_names"]
    );

    // ON THE DEVICE: the addresses, and nothing of a key. Not the 78 bytes
    // the vault answered, not the chain code in them, not the public key.
    let kept = host.kept();
    let logged = broker::logged().join("\n");
    for index in 0..5 {
        assert!(contains(&kept, published(index).as_bytes()));
        let xpub = host.vault.xpub("ethereum", &path(index as u32));
        for (what, secret) in [
            ("the 78 bytes", &xpub[..]),
            ("the chain code", &xpub[13..45]),
            ("the key", &xpub[45..]),
        ] {
            assert!(
                !contains(&kept, secret),
                "{what} of address {index} is kept"
            );
            assert!(
                !contains(&kept, evm::hex(secret).as_bytes()),
                "{what} of address {index} is kept as hex"
            );
            assert!(!logged.contains(&evm::hex(secret)), "{what} is logged");
        }
    }

    // Twenty at most.
    let said = host.open_wallet("", 16).unwrap_err();
    assert!(
        said.contains("a wallet shows at most 20 addresses"),
        "{said}"
    );
    assert_eq!(addresses(&wallet_of(&mut shown, &mut host)).len(), 5);
    host.open_wallet("", 15).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    let all = addresses(&wallet);
    assert_eq!(all.len(), 20);
    for (index, address) in all.iter().enumerate() {
        assert_eq!(
            *address,
            host.vault.address("ethereum", &path(index as u32)),
            "address {index}"
        );
    }
    assert!(host.open_wallet("", 1).unwrap_err().contains("at most 20"));
    only_the_six(&mut host);
}

/// The faults this catches: addresses that are gone when the page is
/// loaded again or the vault is locked (they are public, and kept); the
/// vault asked to show them; a locked or absent vault said as a failure,
/// or a key asked of a vault that said it is not ready; a terminal's
/// missing vault said as anything but what it is.
#[test]
fn the_addresses_show_from_the_device_and_the_vaults_state_is_said_not_failed() {
    let mut host = Played::start(USER, 1337);
    host.open_wallet("", 1).unwrap();
    only_the_six(&mut host);

    // The page is loaded again: the plugin starts anew.
    host.again(USER);
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(addresses(&wallet), [published(0), published(1)]);
    assert_eq!(wallet["vault"], json!(vault::NOT_ASKED));
    assert!(
        only_the_six(&mut host).is_empty(),
        "what is kept shows with nobody asked"
    );

    for (state, code, said) in [
        (
            Some(host::vault_state::LOCKED),
            vault::LOCKED,
            "Your vault is locked.",
        ),
        (
            Some(host::vault_state::NONE),
            vault::NONE,
            "This account has no vault on this device.",
        ),
        (
            Some(host::vault_state::UNAVAILABLE),
            vault::UNAVAILABLE,
            "The vault could not be asked.",
        ),
        (
            None,
            vault::NOT_HERE,
            "A terminal has no vault: your own Ethereum addresses and coins are in the browser.",
        ),
    ] {
        host.vault.state = state;
        // (More addresses are asked for: none can be made, and that is
        // the vault's state, not a failure.)
        host.open_wallet("", 3).unwrap();
        let wallet = wallet_of(&mut shown, &mut host);
        assert_eq!(
            (&wallet["vault"], &wallet["vaultSaid"]),
            (&json!(code), &json!(said))
        );
        assert_eq!(addresses(&wallet), [published(0), published(1)]);
        assert_eq!(whats(&only_the_six(&mut host)), ["vault_status"]);
    }

    // Locked between its saying it is ready and the next call.
    host.vault.state = Some(host::vault_state::UNLOCKED);
    host.vault.locks = true;
    host.open_wallet("", 1).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["vault"], json!(vault::LOCKED));
    assert_eq!(addresses(&wallet).len(), 2);
    assert_eq!(
        whats(&only_the_six(&mut host)),
        ["vault_status", "vault_names"]
    );
    // Opened: the third address is made.
    host.vault.locks = false;
    host.open_wallet("", 1).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["vault"], json!(vault::READY));
    assert_eq!(
        addresses(&wallet),
        [published(0), published(1), published(2)]
    );
}

/// The faults this catches: a phrase the person brought in shown under the
/// app's own addresses (or the other way round); a name of the vault's
/// that is no wallet of this app's listed; the choice not kept, or kept
/// when the vault no longer has that wallet; a wallet opened by a name the
/// vault does not have.
#[test]
fn a_phrase_the_person_brought_in_is_another_wallet_and_they_pick_which_is_shown() {
    let mut host = Played::start(USER, 1337);
    let brought = "imported/1";
    host.vault
        .seeds
        .insert(brought.to_string(), bip39_seed(OTHER_PHRASE));
    // (Names that are no phrase brought in, or too long for one.)
    for other in [
        "bitcoin",
        "imported/a-name-that-is-longer-than-a-seeds-name",
    ] {
        host.vault
            .seeds
            .insert(other.to_string(), bip39_seed(OTHER_PHRASE));
    }
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    host.open_wallet("", 0).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["wallets"], json!(["ethereum", brought]));
    assert_eq!(wallet["shown"], json!("ethereum"));
    assert_eq!(addresses(&wallet), [published(0)]);

    // She picks the one she brought in: its own addresses, at the same path.
    host.open_wallet(brought, 1).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["shown"], json!(brought));
    let theirs = [
        host.vault.address(brought, &path(0)),
        host.vault.address(brought, &path(1)),
    ];
    assert_eq!(addresses(&wallet), theirs);
    assert!(theirs[0] != published(0));
    let asked = only_the_six(&mut host);
    let keys: Vec<String> = asked
        .iter()
        .filter(|asked| asked.what == "vault_xpub")
        .map(|asked| {
            psio::from_pssz::<args::vault_xpub>(&asked.body)
                .unwrap()
                .key
                .seed
        })
        .collect();
    assert_eq!(keys, ["ethereum", brought, brought]);

    // The choice is kept on the device.
    host.again(USER);
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["shown"], json!(brought));
    assert_eq!(addresses(&wallet), theirs);
    assert!(only_the_six(&mut host).is_empty());
    // (Opened with no name: the one shown before.)
    host.open_wallet("", 0).unwrap();
    assert_eq!(wallet_of(&mut shown, &mut host)["shown"], json!(brought));

    // Back to the app's own, by its name.
    host.open_wallet("ethereum", 0).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["shown"], json!("ethereum"));
    assert_eq!(addresses(&wallet), [published(0)]);

    // A name the vault does not have, and one that is not this app's.
    for name in ["imported/2", "bitcoin"] {
        let said = host.open_wallet(name, 0).unwrap_err();
        assert!(
            said.contains("your vault has no wallet of that name"),
            "{said}"
        );
    }
    assert_eq!(wallet_of(&mut shown, &mut host)["shown"], json!("ethereum"));

    // The vault no longer has the wallet that was shown: the app's own.
    host.open_wallet(brought, 0).unwrap();
    host.vault.seeds.remove(brought);
    host.open_wallet("", 0).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["shown"], json!("ethereum"));
    assert_eq!(wallet["wallets"], json!(["ethereum"]));
    assert_eq!(addresses(&wallet), [published(0)]);
    only_the_six(&mut host);
}

/// The faults this catches: a ticket asked for another wallet than the one
/// shown; a phrase brought in over a name that is taken; the words of a
/// phrase anywhere near the plugin (the ticket is all it ever has).
#[test]
fn a_recovery_phrase_is_shown_and_brought_in_on_the_vaults_page_by_a_ticket() {
    let mut host = Played::start(USER, 1337);
    host.vault
        .seeds
        .insert("imported/1".to_string(), bip39_seed(OTHER_PHRASE));
    host.vault
        .seeds
        .insert("imported/3".to_string(), bip39_seed(OTHER_PHRASE));
    host.open_wallet("", 0).unwrap();
    only_the_six(&mut host);
    let ticket_of = |asked: &Asked| {
        let asked = psio::from_pssz::<args::vault_ticket>(&asked.body).unwrap();
        (asked.kind, asked.seed)
    };
    // Show: of the wallet that is shown.
    let ticket = host.ticket(host::vault_ticket_kind::SHOW).unwrap();
    assert_eq!(ticket, "ticket-1-ethereum");
    let asked = only_the_six(&mut host);
    assert_eq!(whats(&asked), ["vault_ticket"]);
    assert_eq!(ticket_of(&asked[0]), (1, "ethereum".to_string()));
    host.open_wallet("imported/3", 0).unwrap();
    only_the_six(&mut host);
    assert_eq!(
        host.ticket(host::vault_ticket_kind::SHOW).unwrap(),
        "ticket-1-imported.3"
    );
    // Bring in: under the next name that is free.
    assert_eq!(
        host.ticket(host::vault_ticket_kind::BRING_IN).unwrap(),
        "ticket-2-imported.2"
    );
    let asked = only_the_six(&mut host);
    assert_eq!(
        whats(&asked),
        ["vault_ticket", "vault_names", "vault_ticket"]
    );
    assert_eq!(ticket_of(&asked[2]), (2, "imported/2".to_string()));
    // Neither of the two.
    let said = host.ticket(3).unwrap_err();
    assert!(
        said.contains("a phrase is shown (1) or brought in (2)"),
        "{said}"
    );
    // A locked vault, and a client with none.
    host.vault.locks = true;
    let said = host.ticket(host::vault_ticket_kind::SHOW).unwrap_err();
    assert!(said.starts_with("vault-locked"), "{said}");
    host.vault.state = None;
    let said = host.ticket(host::vault_ticket_kind::BRING_IN).unwrap_err();
    assert!(said.contains("this client has no vault"), "{said}");
    only_the_six(&mut host);
}

// ---------------------------------------------------------------------------
// THE TRANSACTION AND ITS SIGNATURE
// ---------------------------------------------------------------------------

/// A TRANSACTION OF ETHEREUM'S OWN TEST SUITE, not made by this code:
/// `TransactionTests/ttEIP1559/GasLimitPriceProductOverflowtMinusOne.json`
/// of github.com/ethereum/tests at commit
/// c67e485ff8b5be9abc8ad15345ec21aa22e290d9 (its `txbytes`, and for every
/// fork from London on its `hash` and `sender`). A type-2 transaction on
/// network 1 whose most-a-gas is a 31-byte number, which no 64-bit or
/// 128-bit field holds.
///
/// The faults this catches: a field of the nine in the wrong place or
/// written with a leading zero; the type byte left out of what is hashed;
/// the signature's `v`, `r`, `s` in the wrong order; a hash of the wrong
/// bytes. (The digest is held too: the vector's signature recovers the
/// vector's sender from it, and from no other 32 bytes.)
#[test]
fn a_type_2_transaction_is_encoded_and_signed_as_ethereums_own_tests_have_it() {
    const TXBYTES: &str = "02f885018084773594009f02ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff82520894095e7baea6a6c7c4c2dfeb977efac326af552d878080c080a05cbd172231fc0735e0fb994dd5b1a4939170a260b36f0427a8a80866b063b948a07c230f7f578dd61785c93361b9871c0706ebfa6d06e3f4491dc9558c5202ed36";
    const HASH: &str = "dad8bff3ecfcf95169b1d5625b47f3372be795802bc4fe570991cf332f609334";
    const SENDER: &str = "ae2aec498d20869d441eaaf708fb1e375ae1787d";
    const R: &str = "5cbd172231fc0735e0fb994dd5b1a4939170a260b36f0427a8a80866b063b948";
    const S: &str = "7c230f7f578dd61785c93361b9871c0706ebfa6d06e3f4491dc9558c5202ed36";
    let mut max_fee = vec![0x02];
    max_fee.extend_from_slice(&[0xff; 30]);
    let tx = evm::Tx {
        chain_id: 1,
        nonce: 0,
        tip: evm::word_of(0x7735_9400),
        max_fee: evm::word(&max_fee).unwrap(),
        gas: 21_000,
        to: evm::address_bytes("095e7baea6a6c7c4c2dfeb977efac326af552d87").unwrap(),
        value: evm::ZERO,
        data: vec![],
    };
    let signature: [u8; 64] = hex::decode(format!("{R}{S}")).unwrap().try_into().unwrap();
    let sender = evm::address_bytes(SENDER).unwrap();
    // The bytes, with the vector's `v` (0).
    let raw = tx.signed(0, &signature);
    assert_eq!(hex::encode(&raw), TXBYTES);
    assert_eq!(hex::encode(evm::hash_of(&raw)), HASH);
    // The digest: the vector's signature is its sender's over it, with the
    // vector's `v`, by this plugin's reading and by k256's.
    let digest = tx.digest();
    assert_eq!(evm::parity(&digest, &signature, &sender), Ok(0));
    assert_eq!(recovers(&digest, &signature, 0).as_deref(), Some(SENDER));
    // Any other transaction's digest is not what that signature signs.
    let other = evm::Tx {
        nonce: 1,
        ..tx.clone()
    };
    assert!(evm::parity(&other.digest(), &signature, &sender).is_err());
    assert!(other.signed(0, &signature) != raw);
}

/// The faults this catches: a `v` that is always 0 (or always 1): half of
/// all sends would be somebody else's transaction, which a node refuses or,
/// worse, takes from another address; a signature with its `s` in the
/// upper half sent on; a signature by another key sent on.
#[test]
fn the_v_of_a_signature_is_found_both_ways_and_a_signature_that_is_not_the_addresss_is_refused() {
    let host = Played::start(USER, 1337);
    let me = published(0);
    let sender = evm::address_bytes(&me).unwrap();
    let mut seen = [0u32; 2];
    for nonce in 0..40 {
        let tx = evm::Tx {
            chain_id: 1337,
            nonce,
            tip: evm::word_of(1),
            max_fee: evm::word_of(2),
            gas: 21_000,
            to: evm::address_bytes(TO).unwrap(),
            value: evm::word_of(5),
            data: vec![],
        };
        let digest = tx.digest();
        let signature: [u8; 64] = host
            .vault
            .sign("ethereum", &path(0), &digest)
            .try_into()
            .unwrap();
        let parity = evm::parity(&digest, &signature, &sender).unwrap();
        // k256 agrees: that id recovers the address, and the other does not.
        assert_eq!(recovers(&digest, &signature, parity), Some(me.clone()));
        assert!(recovers(&digest, &signature, 1 - parity) != Some(me.clone()));
        seen[parity as usize] += 1;

        // The same signature with its s in the upper half (n - s): as good
        // to the curve, and refused by Ethereum.
        const ORDER: [u8; 32] = [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xfe, 0xba, 0xae, 0xdc, 0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c,
            0xd0, 0x36, 0x41, 0x41,
        ];
        let mut high = signature;
        let mut borrow = 0i16;
        for at in (0..32).rev() {
            let digit = ORDER[at] as i16 - signature[32 + at] as i16 - borrow;
            borrow = (digit < 0) as i16;
            high[32 + at] = (digit + 256 * borrow) as u8;
        }
        let said = evm::parity(&digest, &high, &sender).unwrap_err();
        assert!(said.contains("upper half"), "{said}");

        // Another key's signature over the same digest.
        let theirs: [u8; 64] = host
            .vault
            .sign("ethereum", &path(1), &digest)
            .try_into()
            .unwrap();
        let said = evm::parity(&digest, &theirs, &sender).unwrap_err();
        assert_eq!(said, "the signature is not this address's");
    }
    assert!(
        seen[0] > 0 && seen[1] > 0,
        "both were seen among 40 signatures: {seen:?}"
    );
}

/// The faults this catches: anything signed but the quote the person was
/// shown; the fee figures wrong (the limit, the most a gas); a signature by
/// another address's key; a send that does not show at once, or is lost
/// when the page is loaded again; a send said to be in a block by anything
/// but a node's receipt; a coin sent as ETH, or to the recipient instead of
/// through the coin's contract.
#[test]
fn what_is_sent_is_the_quote_signed_by_the_vault_and_a_read_says_its_block() {
    let (mut host, mut shown, me) = ready();
    host.fake(NODE).nonces.insert(me.clone(), 7);
    let amount = evm::word_of(3 * ETH / 2);
    let quote = host.quote(&me, "", TO, &amount).unwrap();
    assert_eq!(
        (quote.from.as_str(), quote.coin.as_str(), quote.to.as_str()),
        (me.as_str(), "", TO)
    );
    assert_eq!(quote.amount, amount);
    assert_eq!(
        (quote.nonce, quote.estimate, quote.gas),
        (7, 21_000, 25_200)
    );
    let (tip, most) = (GWEI / 10, 2 * GWEI + GWEI / 10);
    assert_eq!(
        (quote.base_fee, quote.tip, quote.max_fee),
        (GWEI, tip, most)
    );
    assert_eq!(
        quote.fee,
        evm::word_of(21_000 * (GWEI + tip) as u128),
        "the estimate at the base fee and the tip"
    );
    assert_eq!(
        quote.fee_most,
        evm::word_of(25_200 * most as u128),
        "the limit at the most a gas"
    );
    assert_eq!(quote.server, NODE);
    // A quote asks the node, in one request, and the vault nothing.
    let asked = only_the_six(&mut host);
    assert_eq!(whats(&asked), ["outside"]);
    assert_eq!(
        methods(&asked[0]),
        [
            "eth_chainId",
            "eth_getTransactionCount",
            "eth_getBalance",
            "eth_maxPriorityFeePerGas",
            "eth_feeHistory",
            "eth_estimateGas"
        ]
    );
    assert!(host.fake(NODE).taken.is_empty());
    assert_eq!(wallet_of(&mut shown, &mut host)["sends"], json!([]));

    broker::set_now(T0 + 5_000);
    let hash = host.send(&me, "", TO, &amount).unwrap();
    // The vault signed ONE digest, the quoted transaction's, with the key
    // of the sending address; then the node that quoted was sent it.
    let asked = only_the_six(&mut host);
    assert_eq!(whats(&asked), ["vault_sign", "outside"]);
    assert_eq!(methods(&asked[1]), ["eth_sendRawTransaction"]);
    let tx = evm::Tx {
        chain_id: 1337,
        nonce: 7,
        tip: evm::word_of(tip as u128),
        max_fee: evm::word_of(most as u128),
        gas: 25_200,
        to: evm::address_bytes(TO).unwrap(),
        value: amount,
        data: vec![],
    };
    let items = psio::from_pssz::<args::vault_sign>(&asked[0].body)
        .unwrap()
        .items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, host::vault_sign_kind::ECDSA);
    assert_eq!(items[0].digest, tx.digest());
    assert_eq!(
        (items[0].key.seed.as_str(), &items[0].key.path),
        ("ethereum", &path(0))
    );
    let raw = signed_here(&host, "ethereum", 0, &me, &tx);
    assert_eq!(host.fake(NODE).taken, [raw.clone()]);
    assert_eq!(hash, evm::hex(&ethrelay_core::keccak(&raw)));

    // Shown at once, as sent.
    let wallet = wallet_of(&mut shown, &mut host);
    let send = &wallet["sends"][0];
    assert_eq!(wallet["sends"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&send["hash"], &send["from"], &send["coin"], &send["to"]),
        (&json!(hash), &json!(me), &json!(""), &json!(TO))
    );
    assert_eq!(amount_of(&send["amount"]), amount);
    assert_eq!(
        (
            n(&send["nonce"]),
            n(&send["gas"]),
            n(&send["maxFee"]),
            n(&send["tip"])
        ),
        (7, 25_200, most, tip)
    );
    assert_eq!(n(&send["sent"]), T0 + 5_000);
    assert_eq!(
        (&send["state"], n(&send["block"])),
        (&json!(send_state::SENT), 0)
    );
    // A quote is for one send.
    let said = host.send(&me, "", TO, &amount).unwrap_err();
    assert!(said.contains("ask what it costs first"), "{said}");
    assert_eq!(host.fake(NODE).taken.len(), 1);

    // A read asks for its receipt. None yet: it is still sent.
    host.read().unwrap();
    let asked = only_the_six(&mut host);
    assert!(methods(&asked[0]).contains(&"eth_getTransactionReceipt".to_string()));
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["sends"][0]["state"], json!(send_state::SENT));
    // The node has it in block 77: nothing says so until a read.
    host.fake(NODE).receipts.insert(hash.clone(), (true, 77));
    broker::advance(600_000);
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["sends"][0]["state"], json!(send_state::SENT));
    assert!(only_the_six(&mut host).is_empty());
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        (
            &wallet["sends"][0]["state"],
            n(&wallet["sends"][0]["block"])
        ),
        (&json!(send_state::IN_BLOCK), 77)
    );
    only_the_six(&mut host);

    // A COIN: the transaction is to the coin's contract, carries no ETH,
    // and its data is `transfer(to, amount)`.
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(500_000_000));
    host.fake(NODE).coins.insert(COIN.to_string(), usdt);
    host.add(COIN);
    host.fake(NODE).nonces.insert(me.clone(), 8);
    host.fake(NODE).estimate = Ok(52_000);
    only_the_six(&mut host);
    let units = evm::word_of(25_000_000);
    let quote = host.quote(&me, COIN, TO, &units).unwrap();
    assert_eq!(
        (quote.nonce, quote.estimate, quote.gas),
        (8, 52_000, 62_400)
    );
    let asked = only_the_six(&mut host);
    assert_eq!(methods(&asked[0]).last().unwrap(), "eth_call");
    let coin_hash = host.send(&me, COIN, TO, &units).unwrap();
    let tx = evm::Tx {
        chain_id: 1337,
        nonce: 8,
        tip: evm::word_of(tip as u128),
        max_fee: evm::word_of(most as u128),
        gas: 62_400,
        to: evm::address_bytes(COIN).unwrap(),
        value: evm::ZERO,
        data: evm::transfer(&evm::address_bytes(TO).unwrap(), &units),
    };
    let raw = signed_here(&host, "ethereum", 0, &me, &tx);
    assert_eq!(host.fake(NODE).taken[1], raw);
    assert_eq!(coin_hash, evm::hex(&evm::hash_of(&raw)));
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["sends"].as_array().unwrap().len(), 2);
    assert_eq!(
        (&wallet["sends"][0]["hash"], &wallet["sends"][0]["coin"]),
        (&json!(coin_hash), &json!(COIN)),
        "the newest first"
    );
    // It failed in its block: said so, by the node's receipt.
    host.fake(NODE)
        .receipts
        .insert(coin_hash.clone(), (false, 80));
    host.read().unwrap();
    // (One receipt is asked for: the send that is in a block is settled.)
    let asked = only_the_six(&mut host);
    let receipts = methods(asked.last().unwrap())
        .iter()
        .filter(|method| *method == "eth_getTransactionReceipt")
        .count();
    assert_eq!(receipts, 1);
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        (
            &wallet["sends"][0]["state"],
            n(&wallet["sends"][0]["block"])
        ),
        (&json!(send_state::FAILED), 80)
    );

    // The page is loaded again: what was sent is on the device, as the
    // last read left it, and nobody is asked to show it.
    host.again(USER);
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    let wallet = wallet_of(&mut shown, &mut host);
    let states: Vec<(&Value, &Value, u64)> = wallet["sends"]
        .as_array()
        .unwrap()
        .iter()
        .map(|send| (&send["hash"], &send["state"], n(&send["block"])))
        .collect();
    assert_eq!(
        states,
        [
            (&json!(coin_hash), &json!(send_state::FAILED), 80),
            (&json!(hash), &json!(send_state::IN_BLOCK), 77)
        ]
    );
    assert!(only_the_six(&mut host).is_empty());
}

// ---------------------------------------------------------------------------
// THE DEVELOPMENT NODE
// ---------------------------------------------------------------------------

/// The development node of `offchain/devnode`, started for this test on a
/// port of the system's choosing and stopped when the test ends, whatever
/// it did. Its funded key is MADE HERE, written to a file of this test's
/// own folder, and gone with it.
struct Devnode {
    child: std::process::Child,
    folder: std::path::PathBuf,
    key_file: std::path::PathBuf,
    port: u16,
    test_coin: String,
    tether_like: String,
}

impl Drop for Devnode {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Devnode {
    fn program() -> std::path::PathBuf {
        let program = match std::env::var_os("ETH_DEVNODE") {
            Some(path) => std::path::PathBuf::from(path),
            None => std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../offchain/fixtures/target/debug/eth-devnode"),
        };
        assert!(
            program.is_file(),
            "the development node is not built at {}: `./build.sh test` builds it before these tests (or: cd offchain/devnode && cargo build)",
            program.display()
        );
        program
    }

    fn start() -> Devnode {
        use sha2::Digest;
        use std::io::BufRead;
        let folder = std::env::temp_dir().join(format!("eth-wallet-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // A TEST key, made now: worth nothing, and never said.
        let made = sha2::Sha256::digest(format!(
            "eth-wallet-test {} {:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        let key_file = folder.join("funded.key");
        std::fs::write(&key_file, format!("{}\n", hex::encode(made))).unwrap();
        let mut child = std::process::Command::new(Self::program())
            .args(["serve", "--key-file"])
            .arg(&key_file)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let said: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("it said: {line}"));
        assert_eq!(said["chainId"], json!(1337));
        let address = |value: &Value| value.as_str().unwrap().trim_start_matches("0x").to_string();
        Devnode {
            child,
            folder,
            key_file,
            port: said["port"].as_u64().unwrap() as u16,
            test_coin: address(&said["coins"]["TestCoin"]),
            tether_like: address(&said["coins"]["TetherLike"]),
        }
    }

    /// One of the node's two commands that give.
    fn give(&self, args: &[&str]) {
        let output = std::process::Command::new(Self::program())
            .arg(args[0])
            .args(["--port", &self.port.to_string(), "--key-file"])
            .arg(&self.key_file)
            .args(&args[1..])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The node's own word, asked by the test and not through the plugin.
    fn ask(&self, method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let (status, body) = post(self.port, request.to_string().as_bytes()).unwrap();
        assert_eq!(status, 200);
        let mut answer: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(answer["error"], json!(null), "{method}: {answer}");
        answer["result"].take()
    }

    fn eth(&self, address: &str) -> Word {
        evm::quantity(&self.ask("eth_getBalance", json!([format!("0x{address}"), "latest"])))
            .unwrap()
    }

    fn coins(&self, coin: &str, address: &str) -> Word {
        let data = evm::balance_of(&evm::address_bytes(address).unwrap());
        let call = json!([{ "to": format!("0x{coin}"), "data": evm::data_text(&data) }, "latest"]);
        evm::word(&evm::data(&self.ask("eth_call", call)).unwrap()).unwrap()
    }
}

/// WHAT THE PLUGIN SIGNS IS A TRANSACTION AN EVM TAKES. The played vault
/// signs as the real one does (r and s, low s, no recovery id); the
/// plugin's requests go, unchanged, over HTTP to the development node
/// (revm), which recovers the sender from the signature, runs the
/// transaction and keeps the receipt.
///
/// The faults this catches: a transaction the node refuses (a field, the
/// `v`, the chain id, the fee below the base fee, a gas limit too low for a
/// coin's transfer); the receiver not credited; a coin whose `transfer`
/// answers nothing (as Tether's) not sent; balances shown that are not the
/// node's; a send never said to be in its block.
#[test]
fn the_development_node_takes_what_the_plugin_signed_and_credits_the_receiver() {
    let node = Devnode::start();
    let mut host = Played::start(USER, 1337);
    host.outside
        .insert(NODE.to_string(), Outside::Devnode(node.port));
    host.allowed.insert(NODE.to_string());
    host.own(OWN).unwrap();
    host.open_wallet("", 1).unwrap();
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    let (me, second) = (published(0), published(1));
    let stranger = "00000000000000000000000000000000000b0b01";
    let (test_coin, tether) = (node.test_coin.clone(), node.tether_like.clone());

    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["said"], json!(""));
    assert_eq!(wallet["server"], json!(NODE));
    assert_eq!(held(&wallet, 0, ""), Some(evm::ZERO));
    assert_eq!(n(&wallet["addresses"][0]["nonce"]), 0);

    // The faucet gives her ETH and both coins. NOTHING SHOWS UNTIL A READ.
    node.give(&["give-eth", &format!("0x{me}"), &(5 * ETH).to_string()]);
    let thousand = (1_000 * ETH).to_string();
    node.give(&[
        "give-coins",
        &format!("0x{test_coin}"),
        &format!("0x{me}"),
        &thousand,
    ]);
    node.give(&[
        "give-coins",
        &format!("0x{tether}"),
        &format!("0x{me}"),
        "2500000000",
    ]);
    broker::advance(120_000);
    assert_eq!(
        held(&wallet_of(&mut shown, &mut host), 0, ""),
        Some(evm::ZERO)
    );
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(held(&wallet, 0, ""), Some(evm::word_of(5 * ETH)));
    assert_eq!(held(&wallet, 1, ""), Some(evm::ZERO));

    // Each coin, by its contract: what the checked-in contracts say.
    let said = host.token(&test_coin).unwrap();
    assert_eq!(
        (
            said.contract.as_str(),
            said.symbol.as_str(),
            said.name.as_str(),
            said.decimals
        ),
        (test_coin.as_str(), "TEST", "Test Coin", Some(18))
    );
    host.add_token(&test_coin).unwrap();
    let said = host.token(&format!("0x{}", tether.to_uppercase())).unwrap();
    assert_eq!(
        (
            said.contract.as_str(),
            said.symbol.as_str(),
            said.name.as_str(),
            said.decimals
        ),
        (tether.as_str(), "USDT", "Tether USD", Some(6))
    );
    host.add_token(&tether).unwrap();
    // (Added: what she holds of them shows after the next read.)
    assert_eq!(held(&wallet_of(&mut shown, &mut host), 0, &test_coin), None);
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        held(&wallet, 0, &test_coin),
        Some(evm::word_of(1_000 * ETH))
    );
    assert_eq!(held(&wallet, 0, &tether), Some(evm::word_of(2_500_000_000)));
    assert_eq!(held(&wallet, 1, &tether), Some(evm::ZERO));

    // ETH and each coin are sent: the node takes each, in a block.
    let sends: [(&str, &str, Word); 4] = [
        ("", stranger, evm::word_of(ETH)),
        (&test_coin, stranger, evm::word_of(250 * ETH)),
        (&tether, stranger, evm::word_of(40_000_000)),
        ("", &second, evm::word_of(ETH / 4)),
    ];
    let mut blocks = Vec::new();
    for (coin, to, amount) in &sends {
        let quote = host.quote(&me, coin, to, amount).unwrap();
        let hash = host.send(&me, coin, to, amount).unwrap();
        let receipt = node.ask("eth_getTransactionReceipt", json!([format!("0x{hash}")]));
        assert_eq!(receipt["status"], json!("0x1"), "{coin} to {to}: {receipt}");
        assert_eq!(
            receipt["from"],
            json!(format!("0x{me}")),
            "the signature is hers"
        );
        let used = evm::quantity_small(&receipt["gasUsed"]).unwrap();
        assert!(
            used <= quote.estimate && quote.estimate <= quote.gas,
            "{coin}: used {used}, estimated {}, limit {}",
            quote.estimate,
            quote.gas
        );
        blocks.push((hash, evm::quantity_small(&receipt["blockNumber"]).unwrap()));
    }
    // Shown as sent, the newest first, until a read asks for the receipts.
    let wallet = wallet_of(&mut shown, &mut host);
    let shown_sends = wallet["sends"].as_array().unwrap();
    assert_eq!(shown_sends.len(), 4);
    for (send, (hash, _)) in shown_sends.iter().zip(blocks.iter().rev()) {
        assert_eq!(
            (&send["hash"], &send["state"]),
            (&json!(hash), &json!(send_state::SENT))
        );
    }
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    for (send, (hash, block)) in wallet["sends"]
        .as_array()
        .unwrap()
        .iter()
        .zip(blocks.iter().rev())
    {
        assert_eq!(
            (&send["hash"], &send["state"], n(&send["block"])),
            (&json!(hash), &json!(send_state::IN_BLOCK), *block)
        );
    }

    // THE RECEIVER WAS CREDITED, by the node's own word.
    assert_eq!(node.eth(stranger), evm::word_of(ETH));
    assert_eq!(node.coins(&test_coin, stranger), evm::word_of(250 * ETH));
    assert_eq!(node.coins(&tether, stranger), evm::word_of(40_000_000));
    assert_eq!(node.eth(&second), evm::word_of(ETH / 4));
    // What the wallet shows is what the node holds for her.
    assert_eq!(held(&wallet, 0, ""), Some(node.eth(&me)));
    assert!(
        node.eth(&me) < evm::word_of(5 * ETH - ETH - ETH / 4),
        "less the fees"
    );
    assert_eq!(held(&wallet, 1, ""), Some(evm::word_of(ETH / 4)));
    assert_eq!(held(&wallet, 0, &test_coin), Some(evm::word_of(750 * ETH)));
    assert_eq!(held(&wallet, 0, &tether), Some(evm::word_of(2_460_000_000)));
    assert_eq!(n(&wallet["addresses"][0]["nonce"]), 4);

    // More of a coin than she holds: refused here, in words, and the
    // node's own refusal of a transfer that would fail is passed on.
    let said = host
        .quote(&me, &tether, stranger, &evm::word_of(2_460_000_001))
        .unwrap_err();
    assert!(
        said.contains("that is more than this address holds of the coin"),
        "{said}"
    );
    // (The second address holds ETH and none of the coin.)
    let said = host
        .quote(&second, &tether, stranger, &evm::word_of(1))
        .unwrap_err();
    assert!(
        said.contains("more than this address holds of the coin"),
        "{said}"
    );
    only_the_six(&mut host);
}

// ---------------------------------------------------------------------------
// THE REFUSALS
// ---------------------------------------------------------------------------

/// The faults this catches: each refusal left out (the transaction is then
/// built, signed, sent); a refusal that asks the vault for a signature
/// first; a send of something other than what was quoted; a send that the
/// node refused, or that never left, kept as sent; a send whose fate is
/// not known dropped as if it had failed.
#[test]
fn every_refusal_is_said_in_words_with_nothing_signed_and_nothing_sent() {
    let (mut host, mut shown, me) = ready();
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(500));
    host.fake(NODE).coins.insert(COIN.to_string(), usdt);
    host.add(COIN);
    host.vault
        .seeds
        .insert("imported/1".to_string(), bip39_seed(OTHER_PHRASE));
    only_the_six(&mut host);
    let one = evm::word_of(ETH);
    let four = |from: &str, coin: &str, to: &str, amount: &[u8]| {
        psio::to_pssz(&(
            from.to_string(),
            coin.to_string(),
            to.to_string(),
            amount.to_vec(),
        ))
    };

    // REFUSED AS IT STANDS: nobody is asked, by a quote or by a send.
    let not_hers = published(1);
    let nobody = "0".repeat(40);
    let (her, five, long) = (me.as_str(), evm::word_of(5), [0u8; 33]);
    let refused: [(&str, &str, &str, &[u8], &str); 11] = [
        (
            "0x12",
            "",
            TO,
            &one,
            "an Ethereum address is 0x and 40 hex digits",
        ),
        (
            her,
            "",
            "nobody",
            &one,
            "an Ethereum address is 0x and 40 hex digits",
        ),
        (
            her,
            "tether",
            TO,
            &one,
            "an Ethereum address is 0x and 40 hex digits",
        ),
        (her, "", TO, &one[1..], "an amount is 32 bytes"),
        (her, "", TO, &[], "an amount is 32 bytes"),
        (her, "", TO, &long, "an amount is 32 bytes"),
        (her, "", TO, &evm::ZERO, "an amount is more than nothing"),
        (her, "", &nobody, &one, "that is the address of nobody"),
        (
            &not_hers,
            "",
            TO,
            &one,
            "that is not an address of the wallet that is shown",
        ),
        (her, OTHER_COIN, TO, &one, "that coin is not on your list"),
        (her, COIN, COIN, &five, "that is the coin's own contract"),
    ];
    for (from, coin, to, amount, why) in refused {
        for method in ["wallet_quote", "wallet_send"] {
            let said = host
                .intent(method, four(from, coin, to, amount))
                .unwrap_err();
            assert!(said.contains(why), "{method} of {from} {coin} {to}: {said}");
        }
        assert!(
            only_the_six(&mut host).is_empty(),
            "{why}: nobody is asked about it"
        );
    }

    // REFUSED BY WHAT THE NODE SAYS: the node is asked, nothing is signed.
    let said = host
        .quote(&me, "", TO, &evm::word_of(11 * ETH))
        .unwrap_err();
    assert!(
        said.contains("that is more than this address holds"),
        "{said}"
    );
    let said = host
        .quote(&me, "", TO, &evm::word_of(10 * ETH))
        .unwrap_err();
    assert!(
        said.contains("this address holds the amount, and not Ethereum's fee on top of it"),
        "{said}"
    );
    let said = host.quote(&me, COIN, TO, &evm::word_of(501)).unwrap_err();
    assert!(
        said.contains("that is more than this address holds of the coin"),
        "{said}"
    );
    host.fake(NODE).eth.insert(me.clone(), evm::word_of(1_000));
    let said = host.quote(&me, COIN, TO, &evm::word_of(5)).unwrap_err();
    assert!(
        said.contains("this address does not hold the ETH that Ethereum's fee may take"),
        "{said}"
    );
    host.fake(NODE)
        .eth
        .insert(me.clone(), evm::word_of(10 * ETH));
    host.fake(NODE)
        .refuses
        .insert("eth_call".to_string(), "execution reverted".to_string());
    let said = host.quote(&me, COIN, TO, &evm::word_of(5)).unwrap_err();
    assert!(
        said.contains("the coin's contract did not say what this address holds of it"),
        "{said}"
    );
    host.fake(NODE).refuses.clear();
    host.fake(NODE).estimate = Err("execution reverted: balance".to_string());
    let said = host.quote(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains("the node says it would fail: execution reverted: balance"),
        "{said}"
    );
    host.fake(NODE).estimate = Ok(21_000);
    let asked = only_the_six(&mut host);
    assert_eq!(asked.len(), 6);
    assert!(asked.iter().all(|asked| asked.what == "outside"));
    // (What failed to be quoted is not a quote.)
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(said.contains("ask what it costs first"), "{said}");

    // No node at all: said, with where to give one.
    host.own("").unwrap();
    let said = host.quote(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains("No Ethereum node is set for this network. Give your own in Settings."),
        "{said}"
    );
    host.own(OWN).unwrap();
    assert!(only_the_six(&mut host).is_empty());

    // A SEND IS THE QUOTE THAT WAS SHOWN, and nothing else.
    host.quote(&me, "", TO, &one).unwrap();
    for (coin, to, amount) in [
        ("", TO, evm::word_of(2 * ETH)),
        ("", not_hers.as_str(), one),
        (COIN, TO, one),
    ] {
        let said = host.send(&me, coin, to, &amount).unwrap_err();
        assert!(
            said.contains("ask what it costs first"),
            "{coin} {to}: {said}"
        );
    }
    assert_eq!(
        whats(&only_the_six(&mut host)),
        ["outside"],
        "the quote alone"
    );

    // The vault is locked when the signature is asked: its own failure,
    // and the wallet says the vault is locked.
    host.vault.locks = true;
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(said.starts_with("vault-locked"), "{said}");
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        (&wallet["vault"], &wallet["vaultSaid"]),
        (&json!(vault::LOCKED), &json!("Your vault is locked."))
    );
    host.vault.locks = false;
    // The vault signs with another key than the address's (a phrase that
    // changed under its name): the signature is not used.
    host.vault.signs_as = Some("imported/1".to_string());
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains(
            "the vault's signature was not used (the signature is not this address's): nothing was sent"
        ),
        "{said}"
    );
    host.vault.signs_as = None;
    // A client with no vault.
    host.vault.state = None;
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains("this client has no vault: nothing was signed"),
        "{said}"
    );
    host.vault.state = Some(host::vault_state::UNLOCKED);
    assert_eq!(
        whats(&only_the_six(&mut host)),
        ["vault_sign", "vault_sign", "vault_sign"]
    );
    assert!(host.fake(NODE).taken.is_empty(), "nothing was sent");
    assert_eq!(wallet_of(&mut shown, &mut host)["sends"], json!([]));

    // The node refuses the transaction: said in its words, and not kept.
    host.fake(NODE).refuses.insert(
        "eth_sendRawTransaction".to_string(),
        "nonce too low".to_string(),
    );
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains("the node refused it: nonce too low"),
        "{said}"
    );
    host.fake(NODE).refuses.clear();
    assert_eq!(wallet_of(&mut shown, &mut host)["sends"], json!([]));
    // (That quote is spent.)
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(said.contains("ask what it costs first"), "{said}");

    // The node is no longer allowed when it is sent: nothing left.
    host.quote(&me, "", TO, &one).unwrap();
    host.allowed.remove(NODE);
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(
        said.starts_with("not-allowed") && said.contains("nothing was sent"),
        "{said}"
    );
    host.allowed.insert(NODE.to_string());
    assert_eq!(wallet_of(&mut shown, &mut host)["sends"], json!([]));

    // NOT KNOWN: the node gave no answer to the send. It may have it: it
    // is kept as sent, and the person is told.
    host.quote(&me, "", TO, &one).unwrap();
    let node = host
        .outside
        .insert(NODE.to_string(), Outside::Silent)
        .unwrap();
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains("It may or may not have taken it")
            && said
                .contains("It is kept among what you sent: a read will say if it is in a block."),
        "{said}"
    );
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["sends"].as_array().unwrap().len(), 1);
    assert_eq!(wallet["sends"][0]["state"], json!(send_state::SENT));
    // (It had it: a read says so.)
    host.outside.insert(NODE.to_string(), node);
    let hash = wallet["sends"][0]["hash"].as_str().unwrap().to_string();
    host.fake(NODE).receipts.insert(hash, (true, 5));
    host.read().unwrap();
    assert_eq!(
        wallet_of(&mut shown, &mut host)["sends"][0]["state"],
        json!(send_state::IN_BLOCK)
    );
    only_the_six(&mut host);

    // The coins and the nodes.
    let said = host.token("usdt").unwrap_err();
    assert!(
        said.contains("an Ethereum address is 0x and 40 hex digits"),
        "{said}"
    );
    let said = host.token(OTHER_COIN).unwrap_err();
    assert!(
        said.contains("nothing at that address answers as a coin on this network"),
        "{said}"
    );
    let said = host.add_token(OTHER_COIN).unwrap_err();
    assert!(
        said.contains("what the contract says of itself is shown first, then it is added"),
        "{said}"
    );
    let said = host.add_token(COIN).unwrap_err();
    assert!(said.contains("that coin is on your list already"), "{said}");
    let said = host.remove_token(OTHER_COIN).unwrap_err();
    assert!(said.contains("that coin is not on your list"), "{said}");
    let said = host.pick("nowhere.example").unwrap_err();
    assert!(
        said.contains("that is not one of the nodes listed"),
        "{said}"
    );
    for (address, why) in [
        ("http://node.example", "plain http is not taken"),
        ("https://127.0.0.1:8545", "a host by number is not taken"),
        ("https://localhost:8545", "a host's name has a dot in it"),
        ("node.example", "your own node's address begins https://"),
    ] {
        let said = host.own(address).unwrap_err();
        assert!(said.contains(why), "{address}: {said}");
    }
    only_the_six(&mut host);
}

/// The faults this catches: a wallet shown to nobody, or on a network that
/// has no bridge (it would then be on no network the app can name).
#[test]
fn a_visitor_and_a_network_with_no_bridge_have_no_wallet() {
    let calls = |me: &str| -> Vec<(&'static str, Vec<u8>)> {
        let four = psio::to_pssz(&(
            me.to_string(),
            String::new(),
            TO.to_string(),
            evm::word_of(1).to_vec(),
        ));
        vec![
            ("wallet_read", psio::to_pssz(&())),
            ("wallet_quote", four.clone()),
            ("wallet_send", four),
            ("wallet_token", psio::to_pssz(&(COIN.to_string(),))),
            ("wallet_add_token", psio::to_pssz(&(COIN.to_string(),))),
            ("wallet_remove_token", psio::to_pssz(&(COIN.to_string(),))),
            ("servers_pick", psio::to_pssz(&(NODE.to_string(),))),
            ("servers_own", psio::to_pssz(&(OWN.to_string(),))),
            ("servers_next", psio::to_pssz(&(false,))),
        ]
    };
    // Nobody is signed in.
    let mut host = Played::start("", 1337);
    let mut shown = Shown::open(&mut host, 1, "{ wallet { chainId } servers { chainId } }");
    let said = shown.now(&mut host);
    assert_eq!(said["errors"], json!(null), "{said}");
    assert_eq!(
        (&said["data"]["wallet"], &said["data"]["servers"]),
        (&json!(null), &json!(null))
    );
    let mut all = calls(&published(0));
    all.push(("wallet_open", psio::to_pssz(&(String::new(), 0u32))));
    all.push(("wallet_ticket", psio::to_pssz(&(1u8,))));
    for (method, body) in all {
        let said = host.intent(method, body).unwrap_err();
        assert!(said.contains("sign in first"), "{method}: {said}");
    }
    assert!(only_the_six(&mut host).is_empty());
    assert!(host.kept().is_empty());

    // Somebody is, and the bridge is not set up on this network.
    let mut host = Played::start(USER, 0);
    let mut shown = Shown::open(&mut host, 1, "{ wallet { chainId } servers { chainId } }");
    let said = shown.now(&mut host);
    assert_eq!(said["errors"], json!(null), "{said}");
    assert_eq!(
        (&said["data"]["wallet"], &said["data"]["servers"]),
        (&json!(null), &json!(null))
    );
    for (method, body) in calls(&published(0)) {
        let said = host.intent(method, body).unwrap_err();
        assert!(
            said.contains("the bridge is not set up on this network"),
            "{method}: {said}"
        );
    }
    assert!(only_the_six(&mut host).is_empty());
}

// ---------------------------------------------------------------------------
// THE NODES
// ---------------------------------------------------------------------------

fn listed(servers: &Value) -> Vec<&str> {
    servers["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|server| server["address"].as_str().unwrap())
        .collect()
}

fn picked(servers: &Value) -> Vec<bool> {
    servers["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|server| server["picked"].as_bool().unwrap())
        .collect()
}

/// The faults this catches: no fallback (a read that fails because the
/// first node does); a fallback when the person turned it off; a node
/// asked that is not the one picked; a failure that loses what was read
/// before; a node's state not said, or said of the wrong node; a node
/// that answers badly taken as answering.
#[test]
fn when_the_node_picked_does_not_answer_the_next_is_asked_in_the_same_read_unless_that_is_off() {
    let (mut host, mut wallet, mut servers, _me) = mainnet();
    // Before anything is asked: the three the app names, the first picked,
    // and nothing known of any.
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(n(&said["chainId"]), 1);
    assert_eq!(listed(&said), [PUBLICNODE, THIRDWEB, NOWNODES]);
    assert_eq!(picked(&said), [true, false, false]);
    assert_eq!((&said["own"], &said["next"]), (&json!(""), &json!(true)));
    for server in said["servers"].as_array().unwrap() {
        assert_eq!(
            (
                &server["own"],
                &server["allowed"],
                &server["answering"],
                &server["said"]
            ),
            (&json!(false), &json!(null), &json!(null), &json!(""))
        );
        assert_eq!(n(&server["answered"]), 0);
    }

    // All answer: the one picked alone is asked.
    host.read().unwrap();
    assert_eq!(hosts(&only_the_six(&mut host)), [PUBLICNODE]);
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(
        (&shown["server"], &shown["said"], n(&shown["asOf"])),
        (&json!(PUBLICNODE), &json!(""), T0)
    );
    assert_eq!(held(&shown, 0, ""), Some(evm::word_of(ETH)));

    // IT FAILS, in each way a node can: each time the next one is asked in
    // the same read, its answer is what shows, and the wallet says which
    // did not answer and which was used.
    let mut partial = Fake::new(1);
    partial.omits.insert("eth_getBalance".to_string());
    let mut refusing = Fake::new(1);
    refusing.refuses.insert(
        "eth_getTransactionCount".to_string(),
        "rate limited".to_string(),
    );
    let mut tongue_tied = Fake::new(1);
    tongue_tied
        .refuses
        .insert("eth_chainId".to_string(), "x".repeat(900));
    let refusal =
        br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"no batches here"}}"#;
    let long = format!("it refused eth_chainId: {}", "x".repeat(200));
    let broken: Vec<(Outside, &str)> = vec![
        (
            Outside::Status(503, b"busy".to_vec()),
            "it answered HTTP 503",
        ),
        (
            Outside::Status(200, b"<html>".to_vec()),
            "its answer is not JSON",
        ),
        (
            Outside::Status(200, b"{}".to_vec()),
            "its answer is not a batch's",
        ),
        (
            Outside::Status(200, refusal.to_vec()),
            "it refused the request: no batches here",
        ),
        (
            Outside::Status(200, b"[]".to_vec()),
            "it did not answer eth_chainId",
        ),
        (
            Outside::Silent,
            "it did not answer (the host did not answer in time)",
        ),
        (Outside::Node(partial), "it did not answer eth_getBalance"),
        (
            Outside::Node(refusing),
            "it refused eth_getTransactionCount: rate limited",
        ),
        // (A node's own words are a stranger's: cut.)
        (Outside::Node(tongue_tied), &long),
    ];
    for (broken, why) in broken {
        host.outside.insert(PUBLICNODE.to_string(), broken);
        broker::advance(60_000);
        let now = psibase_client_plugin::now_ms();
        host.read().unwrap();
        assert_eq!(
            hosts(&only_the_six(&mut host)),
            [PUBLICNODE, THIRDWEB],
            "{why}"
        );
        let shown = wallet_of(&mut wallet, &mut host);
        assert_eq!(shown["server"], json!(THIRDWEB));
        assert_eq!(
            shown["said"],
            json!(format!(
                "{PUBLICNODE} is not answering: {why}. Using {THIRDWEB}."
            ))
        );
        assert_eq!(n(&shown["asOf"]), now);
        assert_eq!(held(&shown, 0, ""), Some(evm::word_of(ETH)));
        let said = servers_of(&mut servers, &mut host);
        let nodes = &said["servers"];
        assert_eq!(
            (&nodes[0]["answering"], &nodes[0]["said"]),
            (&json!(false), &json!(format!("Not answering: {why}.")))
        );
        assert_eq!(
            (
                &nodes[1]["allowed"],
                &nodes[1]["answering"],
                &nodes[1]["said"]
            ),
            (&json!(true), &json!(true), &json!(""))
        );
        assert_eq!(n(&nodes[1]["answered"]), now);
        assert_eq!(
            (&nodes[2]["allowed"], &nodes[2]["answering"]),
            (&json!(null), &json!(null)),
            "the third was not asked: nothing is said of it"
        );
    }

    // "USE THE NEXT ONE" OFF: the one picked alone is asked. What was read
    // before still shows, as of when it was read.
    host.outside
        .insert(PUBLICNODE.to_string(), Outside::Status(503, vec![]));
    host.next(false).unwrap();
    assert_eq!(servers_of(&mut servers, &mut host)["next"], json!(false));
    let before = n(&wallet_of(&mut wallet, &mut host)["asOf"]);
    broker::advance(60_000);
    host.read().unwrap();
    assert_eq!(hosts(&only_the_six(&mut host)), [PUBLICNODE]);
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(
        shown["said"],
        json!(format!(
            "{PUBLICNODE} is not answering: it answered HTTP 503."
        ))
    );
    assert_eq!(
        (n(&shown["asOf"]), &shown["server"], &shown["reading"]),
        (before, &json!(THIRDWEB), &json!(false))
    );
    assert_eq!(
        held(&shown, 0, ""),
        Some(evm::word_of(ETH)),
        "nothing is lost"
    );

    // She picks another: it alone is asked.
    host.pick(NOWNODES).unwrap();
    assert_eq!(
        picked(&servers_of(&mut servers, &mut host)),
        [false, false, true]
    );
    host.read().unwrap();
    let asked = only_the_six(&mut host);
    assert_eq!(hosts(&asked), [NOWNODES]);
    assert_eq!(asked[0].path, "/");
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(
        (&shown["server"], &shown["said"]),
        (&json!(NOWNODES), &json!(""))
    );

    // On again: the one picked first, then the others as they are listed.
    host.next(true).unwrap();
    host.outside.insert(NOWNODES.to_string(), Outside::Silent);
    host.read().unwrap();
    assert_eq!(
        hosts(&only_the_six(&mut host)),
        [NOWNODES, PUBLICNODE, THIRDWEB]
    );
    let silent = "it did not answer (the host did not answer in time)";
    assert_eq!(
        wallet_of(&mut wallet, &mut host)["said"],
        json!(format!(
            "{NOWNODES} is not answering: {silent}. {PUBLICNODE} is not answering: it answered HTTP 503. Using {THIRDWEB}."
        ))
    );
    // NONE answers: said of each, and what was read before still shows.
    host.outside.insert(THIRDWEB.to_string(), Outside::Silent);
    let before = n(&wallet_of(&mut wallet, &mut host)["asOf"]);
    broker::advance(60_000);
    host.read().unwrap();
    assert_eq!(
        hosts(&only_the_six(&mut host)),
        [NOWNODES, PUBLICNODE, THIRDWEB]
    );
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(
        shown["said"],
        json!(format!(
            "{NOWNODES} is not answering: {silent}. {PUBLICNODE} is not answering: it answered HTTP 503. {THIRDWEB} is not answering: {silent}."
        ))
    );
    assert_eq!(n(&shown["asOf"]), before);
    assert_eq!(held(&shown, 0, ""), Some(evm::word_of(ETH)));

    // HER OWN NODE is listed after the app's, and is hers to pick.
    host.own("https://Node.Example:8545/rpc").unwrap();
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(
        listed(&said),
        [PUBLICNODE, THIRDWEB, NOWNODES, "node.example:8545/rpc"]
    );
    assert_eq!(said["own"], json!("node.example:8545/rpc"));
    assert_eq!(said["servers"][3]["own"], json!(true));
    assert_eq!(picked(&said), [false, false, true, false]);
    host.node("node.example:8545", Fake::new(1));
    host.pick("node.example:8545/rpc").unwrap();
    host.next(false).unwrap();
    host.read().unwrap();
    let asked = only_the_six(&mut host);
    assert_eq!(hosts(&asked), ["node.example:8545"]);
    assert_eq!(asked[0].path, "/rpc");
    // She gives another: the one picked is still her own. She gives none:
    // the first listed again.
    host.own("https://other.example").unwrap();
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(listed(&said)[3], "other.example");
    assert_eq!(picked(&said), [false, false, false, true]);
    host.own("").unwrap();
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(listed(&said), [PUBLICNODE, THIRDWEB, NOWNODES]);
    assert_eq!(picked(&said), [true, false, false]);
    assert!(only_the_six(&mut host).is_empty(), "a choice asks nobody");

    // The choices are kept on the device; a node's state is not.
    host.next(false).unwrap();
    host.pick(THIRDWEB).unwrap();
    host.again(USER);
    let mut servers = Shown::open(&mut host, 2, SERVERS_QUERY);
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(picked(&said), [false, true, false]);
    assert_eq!(said["next"], json!(false));
    assert_eq!(said["servers"][0]["answering"], json!(null));
    assert!(only_the_six(&mut host).is_empty());
}

/// The faults this catches: a host the person has not allowed said to be
/// failing (they would look for a fault in the node, and the cure is in
/// their own list); a node that is allowed and silent said to be not
/// allowed; "allowed" claimed of a node the client never let be asked.
#[test]
fn a_node_that_is_not_allowed_is_said_so_and_never_called_failing() {
    let (mut host, mut wallet, mut servers, _me) = mainnet();
    host.allowed.remove(PUBLICNODE);
    host.read().unwrap();
    assert_eq!(hosts(&only_the_six(&mut host)), [PUBLICNODE, THIRDWEB]);
    let not_allowed = "Not allowed: you have not allowed this app to reach it.";
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(
        (
            &said["servers"][0]["allowed"],
            &said["servers"][0]["answering"],
            &said["servers"][0]["said"]
        ),
        (&json!(false), &json!(null), &json!(not_allowed))
    );
    assert_eq!(n(&said["servers"][0]["answered"]), 0);
    assert_eq!(
        (
            &said["servers"][1]["allowed"],
            &said["servers"][1]["answering"]
        ),
        (&json!(true), &json!(true))
    );
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(
        shown["said"],
        json!(format!(
            "{PUBLICNODE} is not allowed: you have not allowed this app to reach it. Using {THIRDWEB}."
        ))
    );
    assert_eq!(shown["server"], json!(THIRDWEB));

    // With the next one off: that is all the read says, and it is not
    // "not answering".
    host.next(false).unwrap();
    host.read().unwrap();
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(
        shown["said"],
        json!(format!(
            "{PUBLICNODE} is not allowed: you have not allowed this app to reach it."
        ))
    );
    assert!(!shown["said"].as_str().unwrap().contains("not answering"));
    // A quote, the same.
    let me = published(0);
    let said = host.quote(&me, "", TO, &evm::word_of(1)).unwrap_err();
    assert!(
        said.contains("is not allowed: you have not allowed this app to reach it")
            && !said.contains("not answering"),
        "{said}"
    );

    // She allows it: the next read says it answers.
    host.allowed.insert(PUBLICNODE.to_string());
    broker::advance(1_000);
    host.read().unwrap();
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(
        (
            &said["servers"][0]["allowed"],
            &said["servers"][0]["answering"],
            &said["servers"][0]["said"]
        ),
        (&json!(true), &json!(true), &json!(""))
    );
    assert_eq!(n(&said["servers"][0]["answered"]), T0 + 1_000);
    assert_eq!(wallet_of(&mut wallet, &mut host)["said"], json!(""));

    // Allowed, and failing: "allowed" stays, "answering" does not.
    host.outside
        .insert(PUBLICNODE.to_string(), Outside::Status(500, vec![]));
    host.read().unwrap();
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(
        (
            &said["servers"][0]["allowed"],
            &said["servers"][0]["answering"],
            &said["servers"][0]["said"]
        ),
        (
            &json!(true),
            &json!(false),
            &json!("Not answering: it answered HTTP 500.")
        )
    );
    assert_eq!(
        n(&said["servers"][0]["answered"]),
        T0 + 1_000,
        "when it last did"
    );

    // A node never asked before that gives no answer: whether the client
    // let the request go is not known, and nothing is claimed of it.
    host.pick(THIRDWEB).unwrap();
    host.outside.insert(THIRDWEB.to_string(), Outside::Silent);
    host.again(USER);
    let mut servers = Shown::open(&mut host, 2, SERVERS_QUERY);
    host.read().unwrap();
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(
        (
            &said["servers"][1]["allowed"],
            &said["servers"][1]["answering"]
        ),
        (&json!(null), &json!(false))
    );
    only_the_six(&mut host);
}

/// The faults this catches: balances of another Ethereum network shown as
/// this one's (a test network's coins as real ones, or the reverse), a
/// quote from it, a coin's name from it; more asked of such a node than
/// its network.
#[test]
fn a_node_of_another_network_is_refused_and_nothing_of_it_is_taken() {
    let (mut host, mut shown, me) = ready();
    let mut servers = Shown::open(&mut host, 2, SERVERS_QUERY);
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(500));
    host.fake(NODE).coins.insert(COIN.to_string(), usdt);
    // The node says it is Ethereum itself; the bridge is on 1337.
    host.fake(NODE).chain_id = 1;
    let why = "it is on Ethereum network 1, and this wallet is on 1337";
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        wallet["said"],
        json!(format!("{NODE} is not answering: {why}."))
    );
    assert_eq!(
        (n(&wallet["asOf"]), &wallet["server"]),
        (0, &json!("")),
        "nothing was read"
    );
    assert_eq!(wallet["addresses"][0]["held"], json!([]));
    assert_eq!(wallet["addresses"][0]["nonce"], json!(null));
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(
        (
            &said["servers"][0]["allowed"],
            &said["servers"][0]["answering"],
            &said["servers"][0]["said"]
        ),
        (
            &json!(true),
            &json!(false),
            &json!(format!("Not answering: {why}."))
        )
    );
    let said = host.quote(&me, "", TO, &evm::word_of(ETH)).unwrap_err();
    assert!(said.contains(why), "{said}");
    let said = host.token(COIN).unwrap_err();
    assert!(said.contains(why), "{said}");
    let said = host.add_token(COIN).unwrap_err();
    assert!(said.contains("shown first"), "{said}");
    assert_eq!(
        wallet_of(&mut shown, &mut host)["coins"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "ETH alone"
    );
    only_the_six(&mut host);

    // A node that does not say its network, or says it in no form.
    host.fake(NODE).omits.insert("eth_chainId".to_string());
    host.read().unwrap();
    assert_eq!(
        wallet_of(&mut shown, &mut host)["said"],
        json!(format!(
            "{NODE} is not answering: it did not answer eth_chainId."
        ))
    );
    host.fake(NODE).omits.clear();
    host.outside.insert(
        NODE.to_string(),
        Outside::Status(
            200,
            br#"[{"jsonrpc":"2.0","id":0,"result":1337},{"jsonrpc":"2.0","id":1,"result":"0x8ac7230489e80000"},{"jsonrpc":"2.0","id":2,"result":"0x0"}]"#.to_vec(),
        ),
    );
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        wallet["said"],
        json!(format!(
            "{NODE} is not answering: it did not say which network it is on."
        ))
    );
    assert_eq!(wallet["addresses"][0]["held"], json!([]));

    // The right network: read.
    let mut fake = Fake::new(1337);
    fake.eth.insert(me.clone(), evm::word_of(10 * ETH));
    host.node(NODE, fake);
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["said"], json!(""));
    assert_eq!(held(&wallet, 0, ""), Some(evm::word_of(10 * ETH)));
    assert_eq!(n(&wallet["addresses"][0]["nonce"]), 0);
    only_the_six(&mut host);
}

// ---------------------------------------------------------------------------
// WHO IS ASKED, AND WHEN
// ---------------------------------------------------------------------------

/// NOTHING IS SENT TO AN OUTSIDE HOST OR TO THE VAULT BUT INSIDE THE SIX
/// INTENTS THAT MAY, each asking only what it may ([`REACH`]). The wallet
/// here has everything that could tempt a read: addresses, coins, a send
/// that is in no block yet, a node. Then: the page is loaded again and the
/// queries are opened, the bridge's events come, hours pass, another
/// account signs in and out, and every intent that asks nobody is called.
/// The log of what the vault and outside hosts were asked stays EMPTY.
///
/// The faults this catches: a read when a query is opened, when an event
/// comes, when time passes, when an account signs in, or after a choice
/// was changed or a coin added; the vault asked to show what is kept.
#[test]
fn nothing_is_asked_of_the_vault_or_an_outside_host_outside_the_intents_that_may() {
    let (mut host, _shown, me) = ready();
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(500));
    host.fake(NODE).coins.insert(COIN.to_string(), usdt);
    host.add(COIN);
    host.open_wallet("", 2).unwrap();
    host.read().unwrap();
    let one = evm::word_of(ETH);
    host.quote(&me, "", TO, &one).unwrap();
    host.send(&me, "", TO, &one).unwrap();
    host.ticket(host::vault_ticket_kind::SHOW).unwrap();
    // (Each of the six was used, and asked what it may.)
    let asked = only_the_six(&mut host);
    for (intent, _) in REACH {
        assert!(
            asked.iter().any(|asked| asked.during == intent),
            "{intent} asked nobody"
        );
    }
    // A quote that is waiting to be sent, too.
    host.quote(&me, "", TO, &one).unwrap();
    only_the_six(&mut host);
    let quiet = |host: &mut Played, when: &str| {
        host.pump();
        let asked = host.asked();
        assert!(
            asked.is_empty(),
            "{when}: {:?}",
            asked
                .iter()
                .map(|asked| (&asked.what, &asked.host))
                .collect::<Vec<_>>()
        );
    };

    // The page is loaded again, and its queries are opened.
    host.again(USER);
    let mut wallet = Shown::open(&mut host, 1, WALLET_QUERY);
    let mut servers = Shown::open(&mut host, 2, SERVERS_QUERY);
    let _bridge = Shown::open(&mut host, 3, "{ user bridge { token chainId reserve } }");
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(addresses(&shown).len(), 3);
    assert_eq!(shown["sends"][0]["state"], json!(send_state::SENT));
    assert_eq!(shown["coins"].as_array().unwrap().len(), 2);
    assert_eq!(listed(&servers_of(&mut servers, &mut host)), [NODE]);
    quiet(&mut host, "the queries were opened");

    // The bridge's events come, block after block.
    let subscription = subscription();
    block(subscription, 40, vec![]);
    for number in 41..60u32 {
        // (ETH's coin as it is now: the event that says the bridge's
        // totals since the bridge has coins.)
        let said = event(BridgeUi::Coin {
            token: TOKEN,
            contract: [0; 20],
            decimals: 18,
            places: 8,
            reserve: 1_000_000 + number as u64,
            locked: 0,
        });
        block(subscription, number, vec![said]);
    }
    quiet(&mut host, "the bridge's events came");

    // Time passes: a minute at a time for three hours, then a day.
    for _ in 0..180 {
        broker::advance(60_000);
        settle();
    }
    broker::advance(86_400_000);
    settle();
    quiet(&mut host, "time passed");
    let shown = wallet_of(&mut wallet, &mut host);
    assert_eq!(shown["sends"][0]["state"], json!(send_state::SENT));
    assert_eq!(n(&shown["asOf"]), 0, "not read since the page was loaded");

    // Another account signs in at this client, and she signs in again.
    login("bobjones");
    let _theirs = Shown::open(&mut host, 4, WALLET_QUERY);
    quiet(&mut host, "another account signed in");
    login(USER);
    let _hers = Shown::open(&mut host, 5, WALLET_QUERY);
    quiet(&mut host, "she signed in again");

    // The intents that ask nobody.
    host.add_token(COIN).unwrap_err();
    host.remove_token(COIN).unwrap();
    host.next(false).unwrap();
    host.own("https://other.example/rpc").unwrap();
    host.pick("other.example/rpc").unwrap();
    host.own("").unwrap();
    host.own(OWN).unwrap();
    host.next(true).unwrap();
    quiet(&mut host, "the intents that change what is kept");

    // And then a read is asked for: it is made.
    host.read().unwrap();
    let asked = only_the_six(&mut host);
    assert_eq!(hosts(&asked), [NODE]);
}

/// The faults this catches: the wallet, its addresses or what was sent
/// answered to another app's page or plugin (which then learns the
/// account's Ethereum addresses); an intent taken from one (another app
/// spending, or pointing the wallet at its own node).
#[test]
fn another_apps_view_is_refused_the_wallet_and_every_intent_of_it() {
    let (mut host, _shown, me) = ready();
    let prepared = Prepared::new(WALLET_QUERY);
    let servers = Prepared::new(SERVERS_QUERY);
    let four = psio::to_pssz(&(
        me.clone(),
        String::new(),
        TO.to_string(),
        evm::word_of(1).to_vec(),
    ));
    let mut request = 20;
    for (from, origin) in [
        ("other", "other"),
        ("other/view", "other"),
        ("eth/view", "other"),
    ] {
        for (query, field) in [(&prepared, "wallet"), (&servers, "servers")] {
            request += 1;
            open_as(request, from, origin, query.request("{}"));
            host.pump();
            let said = query.read(&items(request).pop().expect("answered").answer);
            assert_eq!(
                said["data"][field],
                json!(null),
                "{from} of {origin}: {said}"
            );
            let errors = said["errors"].to_string();
            assert!(
                errors.contains("for the Ethereum bridge's own view") && !errors.contains(&me),
                "{said}"
            );
        }
        for (method, body) in [
            ("wallet_open", psio::to_pssz(&(String::new(), 1u32))),
            ("wallet_read", psio::to_pssz(&())),
            ("wallet_quote", four.clone()),
            ("wallet_send", four.clone()),
            ("wallet_token", psio::to_pssz(&(COIN.to_string(),))),
            ("wallet_add_token", psio::to_pssz(&(COIN.to_string(),))),
            ("wallet_remove_token", psio::to_pssz(&(COIN.to_string(),))),
            ("wallet_ticket", psio::to_pssz(&(1u8,))),
            ("servers_pick", psio::to_pssz(&(NODE.to_string(),))),
            (
                "servers_own",
                psio::to_pssz(&("https://evil.example".to_string(),)),
            ),
            ("servers_next", psio::to_pssz(&(false,))),
        ] {
            request += 1;
            call_as(request, from, origin, method, body);
            host.pump();
            let said = answered(request).expect("answered").unwrap_err();
            assert!(
                said.contains("for the Ethereum bridge's own view"),
                "{method} from {from} of {origin}: {said}"
            );
        }
    }
    assert!(host.asked().is_empty(), "nobody was asked for them");
    // Nothing of hers changed.
    let mut servers = Shown::open(&mut host, 2, SERVERS_QUERY);
    let said = servers_of(&mut servers, &mut host);
    assert_eq!(listed(&said), [NODE]);
    assert_eq!(said["next"], json!(true));
}

/// The faults this catches: one account's addresses, coins, sends or node
/// shown to the next account that signs in at the same browser; what a
/// read brought back for one account put into another's wallet.
#[test]
fn another_account_at_the_same_device_has_a_wallet_of_its_own() {
    let (mut host, _shown, me) = ready();
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(500));
    host.fake(NODE).coins.insert(COIN.to_string(), usdt);
    host.add(COIN);
    host.read().unwrap();
    let one = evm::word_of(ETH);
    host.quote(&me, "", TO, &one).unwrap();
    host.send(&me, "", TO, &one).unwrap();
    only_the_six(&mut host);

    login("bobjones");
    let mut theirs = Shown::open(&mut host, 4, WALLET_QUERY);
    let mut their_nodes = Shown::open(&mut host, 5, SERVERS_QUERY);
    let wallet = wallet_of(&mut theirs, &mut host);
    assert_eq!(wallet["addresses"], json!([]));
    assert_eq!(wallet["sends"], json!([]));
    assert_eq!(wallet["coins"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&wallet["vault"], n(&wallet["asOf"])),
        (&json!(vault::NOT_ASKED), 0)
    );
    assert_eq!(
        servers_of(&mut their_nodes, &mut host)["servers"],
        json!([])
    );
    // What she quoted is not theirs to send, nor her address theirs.
    let said = host.send(&me, "", TO, &one).unwrap_err();
    assert!(
        said.contains("that is not an address of the wallet that is shown"),
        "{said}"
    );
    assert!(only_the_six(&mut host).is_empty());

    // A read of hers is on its way when the other account signs in: its
    // answer is nobody's.
    login(USER);
    let mut hers = Shown::open(&mut host, 6, WALLET_QUERY);
    let wallet = wallet_of(&mut hers, &mut host);
    assert_eq!(addresses(&wallet), [me.clone()]);
    assert_eq!(wallet["sends"].as_array().unwrap().len(), 1);
    assert_eq!(
        n(&wallet["asOf"]),
        0,
        "what was read is not kept on the device"
    );
    host.hold = true;
    let reading = host.begin("wallet_read", psio::to_pssz(&()));
    assert_eq!(host.waiting(), 1);
    login("bobjones");
    host.release();
    let said = host.end(reading).expect("answered").unwrap_err();
    assert!(
        said.contains("another account signed in meanwhile"),
        "{said}"
    );
    let mut theirs = Shown::open(&mut host, 7, WALLET_QUERY);
    let wallet = wallet_of(&mut theirs, &mut host);
    assert_eq!(wallet["addresses"], json!([]));
    assert_eq!((n(&wallet["asOf"]), &wallet["reading"]), (0, &json!(false)));
}

// ---------------------------------------------------------------------------
// A READ
// ---------------------------------------------------------------------------

/// The faults this catches: a read that changes what shows without saying
/// it is reading, or that never says it ended; "as of" that is not when
/// the node was asked, or that moves because time passed; a second read
/// begun while one is under way (two requests for one press).
#[test]
fn a_read_says_it_is_reading_and_then_when_it_was_read() {
    let (mut host, mut shown, me) = ready();
    host.fake(NODE).nonces.insert(me.clone(), 3);
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        (&wallet["reading"], n(&wallet["asOf"]), &wallet["server"]),
        (&json!(false), 0, &json!(""))
    );
    assert_eq!(wallet["addresses"][0]["held"], json!([]));
    assert_eq!(wallet["addresses"][0]["nonce"], json!(null));
    assert_eq!(
        wallet["coins"],
        json!([{ "contract": "", "symbol": "ETH", "name": "Ether", "decimals": 18 }])
    );

    broker::set_now(T0 + 1_000);
    host.hold = true;
    let reading = host.begin("wallet_read", psio::to_pssz(&()));
    assert_eq!(host.waiting(), 1);
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!((&wallet["reading"], n(&wallet["asOf"])), (&json!(true), 0));
    assert!(
        host.end(reading).is_none(),
        "it answers when the read is over"
    );
    // Pressed again meanwhile: answered at once, and the node is not
    // asked a second time.
    let again = host.begin("wallet_read", psio::to_pssz(&()));
    assert_eq!(answered(again), Some(Ok(vec![])));
    assert_eq!(host.waiting(), 1);
    // The answer comes two seconds later: that is when it is as of.
    broker::set_now(T0 + 3_000);
    host.during = "wallet_read".to_string();
    host.release();
    assert_eq!(host.end(reading), Some(Ok(vec![])));
    let said = shown.since(&mut host);
    assert_eq!(said.len(), 1, "one answer for the read's end: {said:?}");
    let wallet = &said[0]["data"]["wallet"];
    assert_eq!(
        (&wallet["reading"], n(&wallet["asOf"]), &wallet["server"]),
        (&json!(false), T0 + 3_000, &json!(NODE))
    );
    assert_eq!(held(wallet, 0, ""), Some(evm::word_of(10 * ETH)));
    assert_eq!(n(&wallet["addresses"][0]["nonce"]), 3);
    let asked = only_the_six(&mut host);
    assert_eq!(asked.len(), 1);
    assert_eq!(
        methods(&asked[0]),
        ["eth_chainId", "eth_getBalance", "eth_getTransactionCount"]
    );
    assert_eq!(
        (asked[0].host.as_str(), asked[0].path.as_str()),
        (NODE, "/")
    );

    // The node's figures move, and a day passes: nothing shows, and the
    // view is not answered again.
    host.fake(NODE).eth.insert(me.clone(), evm::word_of(ETH));
    for _ in 0..24 {
        broker::advance(3_600_000);
        settle();
    }
    assert!(shown.since(&mut host).is_empty());
    assert!(only_the_six(&mut host).is_empty());
    // Read again: as of now.
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(n(&wallet["asOf"]), T0 + 3_000 + 86_400_000);
    assert_eq!(held(&wallet, 0, ""), Some(evm::word_of(ETH)));
}

/// ANOTHER ACCOUNT SIGNS IN BETWEEN TWO REQUESTS OF ONE READ: the read
/// ends there, and its second request is not sent.
///
/// The fault this catches: the rest of one account's read (its addresses
/// and coins) asked of a node in the session of whoever signed in
/// meanwhile.
#[test]
fn a_read_in_two_requests_ends_where_another_account_signs_in() {
    let (mut host, mut shown, _me) = ready();
    host.open_wallet("", 19).unwrap();
    assert_eq!(addresses(&wallet_of(&mut shown, &mut host)).len(), 20);
    let contract = |i: usize| format!("{:040x}", 0xc0_0000 + i);
    for i in 0..3 {
        host.fake(NODE).coins.insert(
            contract(i),
            coin(18, &format!("C{i}"), &format!("Coin {i}")),
        );
        host.add(&contract(i));
    }
    only_the_six(&mut host);
    // 1 (the network) + 20 x 2 (ETH and the count) + 3 x 20 (each coin of
    // each address) = 101 calls: two requests, for her.
    host.read().unwrap();
    assert_eq!(whats(&only_the_six(&mut host)), ["outside", "outside"]);

    host.hold = true;
    let reading = host.begin("wallet_read", psio::to_pssz(&()));
    assert_eq!(host.waiting(), 1);
    login("bobjones");
    host.step();
    assert_eq!(
        host.waiting(),
        0,
        "the second request was sent after another account signed in"
    );
    let said = host.end(reading).expect("answered").unwrap_err();
    assert!(
        said.contains("another account signed in meanwhile"),
        "{said}"
    );
}

/// The faults this catches: a read that is one request of any size (a
/// public node refuses it, or the client does: it takes at most 1 MiB);
/// more than 100 calls in a batch; a call left out or asked twice; a
/// balance put to the wrong address or coin; a 33rd coin taken; more
/// asked of a node of another network than its first batch.
#[test]
fn a_read_is_batches_of_at_most_100_calls_each_under_the_clients_bound() {
    let (mut host, mut shown, _me) = ready();
    host.open_wallet("", 19).unwrap();
    let all = addresses(&wallet_of(&mut shown, &mut host));
    assert_eq!(all.len(), 20);
    let contract = |i: usize| format!("{:040x}", 0xc0_0000 + i);
    for i in 0..wallet::MAX_COINS {
        let mut one = coin(18, &format!("C{i}"), &format!("Coin {i}"));
        one.held
            .insert(all[19].clone(), evm::word_of(i as u128 + 1));
        one.held.insert(all[i % 19].clone(), [0xff; 32]);
        host.fake(NODE).coins.insert(contract(i), one);
        host.add(&contract(i));
    }
    // A 33rd is not taken.
    host.fake(NODE)
        .coins
        .insert(contract(99), coin(18, "C99", "Coin 99"));
    host.token(&contract(99)).unwrap();
    let said = host.add_token(&contract(99)).unwrap_err();
    assert!(
        said.contains("a list holds at most 32 coins: take one off first"),
        "{said}"
    );
    only_the_six(&mut host);

    host.read().unwrap();
    let asked = only_the_six(&mut host);
    // 1 (the network) + 20 x 2 (ETH and the count) + 32 x 20 (each coin of
    // each address) = 681 calls: seven batches.
    assert_eq!(asked.len(), 7);
    let mut ids = Vec::new();
    for (at, one) in asked.iter().enumerate() {
        assert_eq!((one.what.as_str(), one.host.as_str()), ("outside", NODE));
        assert!(one.body.len() < host::OUTSIDE_CAP);
        let batch: Vec<Value> = serde_json::from_slice(&one.body).unwrap();
        assert!(
            !batch.is_empty() && batch.len() <= wallet::MAX_BATCH_CALLS,
            "batch {at} has {} calls",
            batch.len()
        );
        assert_eq!(
            batch[0]["method"] == "eth_chainId",
            at == 0,
            "the network is asked first, once"
        );
        ids.extend(batch.iter().map(|request| request["id"].as_u64().unwrap()));
    }
    assert_eq!(ids, (0..681).collect::<Vec<u64>>());
    // Every figure is where it belongs.
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["said"], json!(""));
    assert_eq!(wallet["coins"].as_array().unwrap().len(), 33);
    for i in 0..wallet::MAX_COINS {
        assert_eq!(
            held(&wallet, 19, &contract(i)),
            Some(evm::word_of(i as u128 + 1))
        );
        assert_eq!(
            held(&wallet, i % 19, &contract(i)),
            Some([0xff; 32]),
            "256 bits"
        );
        assert_eq!(held(&wallet, (i + 1) % 19, &contract(i)), Some(evm::ZERO));
    }
    assert_eq!(held(&wallet, 0, ""), Some(evm::word_of(10 * ETH)));
    assert_eq!(held(&wallet, 7, ""), Some(evm::ZERO));

    // The node turns out to be of another network: ONE batch is asked of
    // it, and what was read before stays.
    host.fake(NODE).chain_id = 5;
    host.read().unwrap();
    assert_eq!(only_the_six(&mut host).len(), 1);
    let after = wallet_of(&mut shown, &mut host);
    assert!(after["said"]
        .as_str()
        .unwrap()
        .contains("it is on Ethereum network 5, and this wallet is on 1337"));
    assert_eq!(after["addresses"], wallet["addresses"]);

    // THE BOUND IN BYTES, with the wallet's own figures: requests of
    // 60 KiB each, 2.4 MiB in all, go as batches each under the client's
    // 1 MiB, in order, with none cut.
    let requests: Vec<Value> = (0..40)
        .map(|id| {
            evm::request(
                id,
                "eth_call",
                json!([{ "to": "0x00", "data": format!("0x{}", "ab".repeat(30 << 10)) }, "latest"]),
            )
        })
        .collect();
    let bodies = evm::batches(&requests, wallet::MAX_BATCH_BYTES, wallet::MAX_BATCH_CALLS);
    assert!(bodies.len() >= 3);
    let mut ids = Vec::new();
    for body in &bodies {
        assert!(body.len() < host::OUTSIDE_CAP, "{} bytes", body.len());
        let batch: Vec<Value> = serde_json::from_slice(body).unwrap();
        ids.extend(batch.iter().map(|request| request["id"].as_u64().unwrap()));
    }
    assert_eq!(ids, (0..40).collect::<Vec<u64>>());
    assert!(
        bodies[0].len() + requests[0].to_string().len() + 2 > wallet::MAX_BATCH_BYTES,
        "a batch is as full as the bound lets it be"
    );
}

// ---------------------------------------------------------------------------
// THE COINS AND WHAT WAS SENT
// ---------------------------------------------------------------------------

/// The faults this catches: a coin added that the person was not shown; a
/// contract's words taken as they come (a name of any length, with control
/// characters in it); a contract asked again for what it said (it may say
/// something else tomorrow: what was shown is what is kept); a read made by
/// adding; one network's coins shown on another; a coin with no decimals
/// given some.
#[test]
fn a_coin_is_added_by_its_contract_with_what_it_says_of_itself_as_data() {
    let (mut host, mut shown, me) = ready();
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(2_500_000_000));
    host.fake(NODE).coins.insert(COIN.to_string(), usdt);

    // Asked: one request, and nothing is added by asking.
    let said = host.token(&format!("0x{}", COIN.to_uppercase())).unwrap();
    assert_eq!(
        (
            said.contract.as_str(),
            said.symbol.as_str(),
            said.name.as_str(),
            said.decimals
        ),
        (COIN, "USDT", "Tether USD", Some(6))
    );
    let asked = only_the_six(&mut host);
    assert_eq!(asked.len(), 1);
    assert_eq!(
        methods(&asked[0]),
        ["eth_chainId", "eth_call", "eth_call", "eth_call"]
    );
    assert_eq!(
        wallet_of(&mut shown, &mut host)["coins"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // The contract changes its word: what she was shown is what is added.
    host.fake(NODE).coins.get_mut(COIN).unwrap().symbol = Some(abi_string("ETH"));
    host.add_token(COIN).unwrap();
    assert!(only_the_six(&mut host).is_empty(), "adding asks nobody");
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(
        wallet["coins"],
        json!([
            { "contract": "", "symbol": "ETH", "name": "Ether", "decimals": 18 },
            { "contract": COIN, "symbol": "USDT", "name": "Tether USD", "decimals": 6 },
        ])
    );
    assert_eq!(held(&wallet, 0, COIN), None, "not read yet");
    host.read().unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(held(&wallet, 0, COIN), Some(evm::word_of(2_500_000_000)));
    only_the_six(&mut host);

    // A STRANGER'S WORDS. A symbol of 32 bytes (an old coin's), a name that
    // is long and has an escape and a new line in it, no decimals at all.
    let odd = "0dd0000000000000000000000000000000000001";
    let mut fixed = [0u8; 32];
    fixed[..3].copy_from_slice(b"MKR");
    host.fake(NODE).coins.insert(
        odd.to_string(),
        Coin {
            decimals: None,
            symbol: Some(fixed.to_vec()),
            name: Some(abi_string(&format!(
                "Free\n\u{1b}[2J money {}",
                "!".repeat(300)
            ))),
            held: Default::default(),
        },
    );
    broker::advance(1_000);
    let said = host.token(odd).unwrap();
    assert_eq!((said.symbol.as_str(), said.decimals), ("MKR", None));
    assert_eq!(said.name.chars().count(), evm::MAX_SAID);
    assert!(said.name.starts_with("Free[2J money !!!"), "{}", said.name);
    assert!(!said.name.chars().any(char::is_control));
    host.add_token(odd).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["coins"][2]["decimals"], json!(null));
    // Decimals no amount can have (above 77): none.
    let wide = "0dd0000000000000000000000000000000000002";
    let mut wide_coin = coin(18, "WIDE", "Wide");
    wide_coin.decimals = Some(evm::word_of(78).to_vec());
    host.fake(NODE).coins.insert(wide.to_string(), wide_coin);
    assert_eq!(host.token(wide).unwrap().decimals, None);
    // Asked about one, then adding another: not what was shown.
    let said = host.add_token(OTHER_COIN).unwrap_err();
    assert!(said.contains("shown first"), "{said}");
    only_the_six(&mut host);

    // Kept on the device, in the order added; and by network: the same
    // device on Ethereum itself shows none of them.
    host.again(USER);
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);
    let wallet = wallet_of(&mut shown, &mut host);
    let contracts: Vec<&str> = wallet["coins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|coin| coin["contract"].as_str().unwrap())
        .collect();
    assert_eq!(contracts, ["", COIN, odd]);
    assert_eq!(wallet["coins"][1]["symbol"], json!("USDT"));
    host.chain_id = 1;
    host.again(USER);
    let mut elsewhere = Shown::open(&mut host, 1, WALLET_QUERY);
    let wallet = wallet_of(&mut elsewhere, &mut host);
    assert_eq!(n(&wallet["chainId"]), 1);
    assert_eq!(wallet["coins"].as_array().unwrap().len(), 1);
    assert_eq!(
        addresses(&wallet),
        [me.clone()],
        "the addresses are the same on every network"
    );
    host.chain_id = 1337;
    host.again(USER);
    let mut shown = Shown::open(&mut host, 1, WALLET_QUERY);

    // Taken off: gone from the list and from the device. Nothing is asked.
    host.remove_token(&format!("0x{COIN}")).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["coins"].as_array().unwrap().len(), 2);
    assert!(!contains(&host.kept(), COIN.as_bytes()));
    assert!(only_the_six(&mut host).is_empty());
}

/// The faults this catches: sends kept without bound; a send that is in no
/// block yet dropped to make room (it may still be mined); a 51st unsettled
/// send taken with nothing said.
#[test]
fn at_most_50_sends_are_kept_and_one_that_is_in_no_block_never_makes_way() {
    let (mut host, mut shown, me) = ready();
    host.fake(NODE)
        .eth
        .insert(me.clone(), evm::word_of(1_000 * ETH));
    let one = evm::word_of(ETH);
    let mut hashes = Vec::new();
    let send = |host: &mut Played, nonce: u64| {
        host.fake(NODE).nonces.insert(me.clone(), nonce);
        broker::advance(1_000);
        host.quote(&me, "", TO, &one)
            .and_then(|_| host.send(&me, "", TO, &one))
    };
    for nonce in 0..wallet::MAX_SENDS as u64 {
        hashes.push(send(&mut host, nonce).unwrap());
    }
    let wallet = wallet_of(&mut shown, &mut host);
    assert_eq!(wallet["sends"].as_array().unwrap().len(), 50);
    assert_eq!(wallet["sends"][0]["hash"], json!(hashes[49]));
    assert_eq!(wallet["sends"][49]["hash"], json!(hashes[0]));
    // A 51st, with all fifty in no block yet: refused, and nothing signed.
    only_the_six(&mut host);
    let said = send(&mut host, 50).unwrap_err();
    assert!(
        said.contains("50 sends are not in a block yet: read again before sending more"),
        "{said}"
    );
    assert_eq!(
        whats(&only_the_six(&mut host)),
        ["outside"],
        "the quote alone"
    );
    assert_eq!(host.fake(NODE).taken.len(), 50);
    // The second and the third are in a block, a read says: the older of
    // the two makes way for the next send, and no other.
    host.fake(NODE)
        .receipts
        .insert(hashes[1].clone(), (true, 9));
    host.fake(NODE)
        .receipts
        .insert(hashes[2].clone(), (true, 9));
    host.read().unwrap();
    let last = send(&mut host, 50).unwrap();
    let wallet = wallet_of(&mut shown, &mut host);
    let shown_hashes: Vec<&str> = wallet["sends"]
        .as_array()
        .unwrap()
        .iter()
        .map(|send| send["hash"].as_str().unwrap())
        .collect();
    assert_eq!(shown_hashes.len(), 50);
    assert_eq!(shown_hashes[0], last);
    assert!(
        !shown_hashes.contains(&hashes[1].as_str()),
        "the oldest settled is gone"
    );
    assert!(shown_hashes.contains(&hashes[2].as_str()));
    assert!(
        shown_hashes.contains(&hashes[0].as_str()),
        "one in no block yet stays"
    );
    // On the device, the same fifty.
    let kept = host.kept();
    assert!(!contains(&kept, hashes[1].as_bytes()));
    assert!(contains(&kept, hashes[0].as_bytes()) && contains(&kept, last.as_bytes()));
    assert_eq!(host.tables().len("WalletSend"), 50);
}
