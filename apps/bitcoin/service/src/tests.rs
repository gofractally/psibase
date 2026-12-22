//! TESTS, on a simulated chain (`cargo psibase test -p btcbridge`), with
//! the relay's and the signing app's packages installed beside the bridge.
//!
//! The Bitcoin network is regtest and everything on it is MADE HERE, with
//! the library the service checks it with: the blocks are mined, the
//! deposit is a transaction paying the bridge's own deposit address, its
//! Merkle proof is computed, and the three providers' keys and signatures
//! are derived as their daemons derive them. Nothing is mocked on the
//! chain's side: the relay, the signing service and the ledger are the
//! real ones.
//!
//! What is tested is the money: bitcoin proven into the bridge's wallet
//! becomes tokens the bridge holds for the depositor, once; a withdrawal
//! locks them; the bridge fixes the Bitcoin transaction, two providers
//! sign it, and when it is proven in a block the paid tokens are retired
//! and what is left of the fee allowance is given back.

use crate::{
    held_for, BatchTable, Config, ConfigTable, RequestTable, RevisionTable, SignatureTable,
    SigningLink, SigningLinkTable, Wrapper,
};
use btc::bitcoin::absolute::LockTime;
use btc::bitcoin::bip32::Xpub;
use btc::bitcoin::block::{Header, Version};
use btc::bitcoin::hashes::{sha256d, Hash};
use btc::bitcoin::transaction::Version as TxVersion;
use btc::bitcoin::{
    Amount, BlockHash, CompactTarget, OutPoint, ScriptBuf, Sequence, Transaction, TxIn,
    TxMerkleNode, TxOut, Txid, Witness,
};
use btcbridge_core as btc;
use psibase::services::tokens::Wrapper as Tokens;
use psibase::*;
use std::str::FromStr;

/// History as rows, and its clean-up.
mod history;

const APP: AccountNumber = Wrapper::SERVICE;
const NOW: i64 = 1_700_000_000;
const FIRST: u32 = 1_699_990_000;

fn refused<T: std::fmt::Debug>(result: Result<T, psibase::Error>) -> String {
    format!("{:#}", result.expect_err("the call was not refused"))
}
/// One transaction of several actions, each its sender's own.
fn push_together(chain: &Chain, actions: Vec<psibase::Action>) -> Result<(), psibase::Error> {
    let mut trx = psibase::Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&psibase::SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    match trace.error_text() {
        Some(error) => Err(psibase::anyhow!("{error}")),
        None => Ok(()),
    }
}
/// WHAT A SIGNER'S PROGRAM SENDS for one signing request of a key whose
/// owner it tells (its `tell` names the bridge): the signature, published
/// at the signing app, and then the bridge told of it, in one transaction
/// of the provider's.
fn publish_told(
    chain: &Chain,
    world: &World,
    signer: u8,
    request: u64,
) -> Result<(), psibase::Error> {
    let provider = world.providers[signer as usize];
    push_together(
        chain,
        vec![
            signing::Wrapper::pack_from(provider)
                .publishSig(request, signature_of(chain, signer, request)),
            Wrapper::pack_from(provider).sigPublished(request),
        ],
    )
}
/// `signer`'s signature of what `request` asks for, as its program makes
/// it.
fn signature_of(chain: &Chain, signer: u8, request: u64) -> String {
    let asked = chain
        .open::<_, signing::HashRequestTable>()
        .get_index_pk()
        .get(&request)
        .expect("the signing request");
    signing_core::sign(&seed(signer as usize), asked.key, &asked.path, &asked.hash).unwrap()
}
/// A provider's secret, as its daemon holds it: never on the chain.
fn seed(provider: usize) -> String {
    format!("{:02x}", provider + 1).repeat(32)
}

// ---- Bitcoin, made here ----------------------------------------------------

/// A regtest header on `parent` at `time` committing to `root`, mined.
fn mine(parent: BlockHash, time: u32, root: [u8; 32]) -> Header {
    let mut header = Header {
        version: Version::from_consensus(0x2000_0000),
        prev_blockhash: parent,
        merkle_root: TxMerkleNode::from_byte_array(root),
        time,
        bits: CompactTarget::from_consensus(0x207f_ffff),
        nonce: 0,
    };
    while header.validate_pow(header.target()).is_err() {
        header.nonce += 1;
    }
    header
}
fn raw(header: &Header) -> String {
    btc::bitcoin::consensus::encode::serialize_hex(header)
}
/// The chain as the test has mined it: its tip and the next block's time.
struct Bitcoin {
    tip: BlockHash,
    time: u32,
}
impl Bitcoin {
    /// A block with nothing of interest in it; answers its header.
    fn block(&mut self) -> Header {
        self.block_with([self.time as u8; 32])
    }
    fn block_with(&mut self, root: [u8; 32]) -> Header {
        let header = mine(self.tip, self.time, root);
        self.tip = header.block_hash();
        self.time += 600;
        header
    }
    /// A block of two transactions, some other one and `tx`: its header,
    /// and `tx`'s Merkle proof (its one sibling; `tx` is at position 1).
    fn block_holding(&mut self, tx: &Transaction) -> (Header, Vec<String>) {
        let other = Txid::from_byte_array([0xab; 32]);
        let mut pair = [0u8; 64];
        pair[..32].copy_from_slice(&other.to_byte_array());
        pair[32..].copy_from_slice(&tx.compute_txid().to_byte_array());
        let header = self.block_with(sha256d::Hash::hash(&pair).to_byte_array());
        (header, vec![other.to_string()])
    }
    /// The time in the newest block's header.
    fn tip_time(&self) -> u32 {
        self.time - 600
    }
}
/// A transaction that pays `value` satoshis to `script`, spending some
/// coin that is nothing of the bridge's.
fn paying(script: &str, value: u64) -> Transaction {
    Transaction {
        version: TxVersion::TWO,
        lock_time: LockTime::ZERO,
        input: vec![TxIn {
            previous_output: OutPoint {
                txid: Txid::from_byte_array([9; 32]),
                vout: 0,
            },
            script_sig: ScriptBuf::new(),
            sequence: Sequence::MAX,
            witness: Witness::new(),
        }],
        output: vec![TxOut {
            value: Amount::from_sat(value),
            script_pubkey: ScriptBuf::from_hex(script).unwrap(),
        }],
    }
}

// ---- the chain, set up -----------------------------------------------------

struct World {
    bitcoin: Bitcoin,
    alice: AccountNumber,
    treasury: AccountNumber,
    publisher: AccountNumber,
    providers: Vec<AccountNumber>,
    policy: btc::Policy,
}
fn config(chain: &Chain) -> Config {
    chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .unwrap()
}
fn held(chain: &Chain, token: u32, who: AccountNumber) -> u64 {
    Tokens::push_from(chain, who)
        .getEscrow(token, held_for(who))
        .get()
        .unwrap()
        .amount
        .value
}
fn headers(chain: &Chain, world: &World, headers: &[Header]) -> Result<(), psibase::Error> {
    btcrelay::Wrapper::push_from(chain, world.publisher)
        .headers(headers.iter().map(raw).collect())
        .get()
}
/// A relay on a regtest chain mined here (two confirmations), the signing
/// service with three providers whose keys the bridge owns, and the bridge
/// set up on a policy made of those keys.
fn world(chain: &Chain) -> Result<World, psibase::Error> {
    chain.start_block_at(psibase::BlockTime::from_ticks(NOW as u32));
    let (alice, treasury, publisher) = (
        account!("alice"),
        account!("treasury"),
        account!("publisher"),
    );
    let providers = vec![account!("sigone"), account!("sigtwo"), account!("sigtri")];
    for account in [
        alice,
        treasury,
        publisher,
        providers[0],
        providers[1],
        providers[2],
    ] {
        chain.new_account(account)?;
    }

    let mut bitcoin = Bitcoin {
        tip: BlockHash::all_zeros(),
        time: FIRST,
    };
    let context: Vec<String> = (0..12).map(|_| raw(&bitcoin.block())).collect();
    btcrelay::Wrapper::push_from(chain, btcrelay::SERVICE)
        .init("regtest".to_string(), 11, context, 2)
        .get()?;

    signing::Wrapper::push_from(chain, signing::SERVICE)
        .init("11".repeat(32), providers.clone())
        .get()?;
    // Before its keys exist the bridge cannot be set up.
    let keys = Wrapper::push_from(chain, APP)
        .createKeys(providers.clone())
        .get()?;
    assert_eq!(keys, vec![1, 2, 3]);
    chain.start_block();
    chain.start_block();
    let mut xpubs = Vec::new();
    for (n, key) in keys.iter().enumerate() {
        let root = signing_core::public_key(&seed(n), *key).unwrap();
        signing::Wrapper::push_from(chain, providers[n])
            .publishKey(*key, root.clone())
            .get()?;
        // The policy names each key as Bitcoin's regtest writes it.
        let mut public = Xpub::from_str(&root).unwrap();
        public.network = btc::bitcoin::Network::Regtest.into();
        xpubs.push(public.to_string());
    }
    let policy = btc::Policy {
        network: "regtest".into(),
        xpubs,
        fee_rate: 2,
        max_fee_rate: 100,
        service_fee: 100,
        min_withdrawal: 10_000,
        min_deposit: 1_000,
        dust: 1_000,
        batch_seconds: 300,
        batch_size: 1,
        max_inputs: 64,
        report_blocks: 1_000,
    };
    Ok(World {
        bitcoin,
        alice,
        treasury,
        publisher,
        providers,
        policy,
    })
}
fn set_up(chain: &Chain, world: &World) -> Result<u32, psibase::Error> {
    Wrapper::push_from(chain, APP)
        .init(
            serde_json::to_string(&world.policy).unwrap(),
            world.treasury,
        )
        .get()
}
/// Alice's deposit of `value` satoshis: a transaction paying her deposit
/// address, in a block with one more on top (two confirmations), both
/// brought to the relay. Answers the proof's arguments.
fn deposit_made(
    chain: &Chain,
    world: &mut World,
    value: u64,
) -> Result<(String, String, Vec<String>), psibase::Error> {
    let address = Wrapper::push_from(chain, world.alice).newAddress().get()?;
    assert_eq!(address.owner, world.alice);
    let tx = paying(&address.script, value);
    let (block, siblings) = world.bitcoin.block_holding(&tx);
    let on_top = world.bitcoin.block();
    headers(chain, world, &[block, on_top])?;
    Ok((
        btc::bitcoin::consensus::encode::serialize_hex(&tx),
        block.block_hash().to_string(),
        siblings,
    ))
}

#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_bridge_is_set_up_once_by_its_own_account_on_the_keys_the_providers_published(
    chain: Chain,
) -> Result<(), Error> {
    let world = world(&chain)?;
    let policy = serde_json::to_string(&world.policy).unwrap();

    assert!(refused(
        Wrapper::push_from(&chain, world.alice)
            .init(policy.clone(), world.treasury)
            .get()
    )
    .contains("Bridge initialization authority"));
    // A policy that names another key than a provider published.
    let mut other = world.policy.clone();
    other.xpubs.swap(0, 1);
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init(serde_json::to_string(&other).unwrap(), world.treasury)
            .get()
    )
    .contains("Policy differs from signing-service public key"));
    assert!(chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .is_none());

    let token = set_up(&chain, &world)?;
    let c = config(&chain);
    assert_eq!(
        (
            c.token,
            c.treasury,
            c.reserve,
            c.liability,
            c.escrow,
            c.paused
        ),
        (token, world.treasury, 0, 0, 0, false)
    );
    // The token is the bridge's, with the bridge's own account name as its
    // name, so that it is called `btc` and nothing longer; eight places (a
    // unit is a satoshi); and the bridge gave up taking funds back by its
    // right as issuer, and routes nothing of the token to itself.
    use psibase::services::tokens::{Proxies, TokenSettings};
    let row = Tokens::push_from(&chain, world.alice)
        .getToken(token)
        .get()?
        .expect("the bridge's token");
    assert_eq!(
        (row.issuer, row.precision, row.issued, row.retired),
        (APP, 8, 0, 0)
    );
    assert!(row.flags.has(TokenSettings::UNRECALLABLE));
    assert_eq!((row.proxies, row.may_proxy), (Proxies::NONE, Proxies::NONE));
    let named = Tokens::push_from(&chain, world.alice)
        .getName(token)
        .get()?
        .expect("the token's name");
    assert_eq!(
        (named.issuer, named.name.text().as_deref()),
        (APP, Some("btc"))
    );
    assert_eq!(
        psibase::services::token_types::label(APP, Some(named.name), token),
        "btc"
    );
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init(policy, world.treasury)
            .get()
    )
    .contains("Bridge already initialized"));
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .createKeys(world.providers.clone())
            .get()
    )
    .contains("Custody keys already requested"));
    Ok(())
}

#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_proven_deposit_is_held_for_its_owner_once(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let (raw_tx, block, siblings) = deposit_made(&chain, &mut world, 1_000_000)?;
    let publisher = || Wrapper::push_from(&chain, world.publisher);

    // A proof that does not lead to the block's root is no proof.
    assert!(refused(
        publisher()
            .deposit(raw_tx.clone(), block.clone(), vec!["cd".repeat(32)], 1, 0)
            .get()
    )
    .contains("Merkle proof does not match header"));
    assert!(refused(
        publisher()
            .deposit(raw_tx.clone(), block.clone(), siblings.clone(), 0, 0)
            .get()
    )
    .contains("Merkle proof does not match header"));
    assert_eq!(config(&chain).reserve, 0);

    // Proven by anyone, it is the OWNER OF THE ADDRESS who is credited.
    publisher()
        .deposit(raw_tx.clone(), block.clone(), siblings.clone(), 1, 0)
        .get()?;
    let c = config(&chain);
    assert_eq!(
        (c.reserve, c.liability, c.escrow),
        (1_000_000, 1_000_000, 0)
    );
    let (alice, treasury, publisher_gets) = (
        held(&chain, token, world.alice),
        held(&chain, token, world.treasury),
        held(&chain, token, world.publisher),
    );
    assert_eq!(
        alice + treasury + publisher_gets,
        1_000_000,
        "every satoshi proven is held for somebody"
    );
    assert!(
        alice >= 990_000,
        "alice is credited the deposit less the fee: {alice}"
    );
    // Nothing is in anybody's own balance: it is all held by the bridge.
    assert_eq!(
        Tokens::push_from(&chain, world.alice)
            .getBalance(token, world.alice)
            .get()?
            .value,
        0
    );
    assert_eq!(
        Tokens::push_from(&chain, APP)
            .getBalance(token, APP)
            .get()?
            .value,
        0,
        "what was minted left in the same action"
    );

    // The same output again is not a new deposit.
    assert!(
        refused(publisher().deposit(raw_tx, block, siblings, 1, 0).get())
            .contains("Bitcoin output already processed")
    );
    assert_eq!(config(&chain).reserve, 1_000_000);
    Ok(())
}

/// The faults this catches: a depositor who must wait for somebody else to
/// bring Bitcoin's blocks here before their own proof counts; the bounty of
/// a proof going to anybody but who brought it; a header taken through the
/// bridge that the relay itself would refuse.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_depositor_brings_the_headers_and_the_proof_and_needs_nobody(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let alice = || Wrapper::push_from(&chain, world.alice);
    let address = alice().newAddress().get()?;
    let tx = paying(&address.script, 1_000_000);
    let (block, siblings) = world.bitcoin.block_holding(&tx);
    let on_top = world.bitcoin.block();
    let (raw_tx, id) = (
        btc::bitcoin::consensus::encode::serialize_hex(&tx),
        block.block_hash().to_string(),
    );
    // NOBODY BROUGHT THE BLOCKS: the relay has not heard of the payment's.
    let before = btcrelay::Wrapper::push(&chain).getState().get()?.height;
    assert!(alice()
        .deposit(raw_tx.clone(), id.clone(), siblings.clone(), 1, 0)
        .get()
        .is_err());

    // A header with no proof of work is refused through the bridge as it
    // is at the relay.
    let mut forged = on_top;
    forged.prev_blockhash = block.block_hash();
    forged.nonce = forged.nonce.wrapping_add(1);
    while forged.validate_pow(forged.target()).is_ok() {
        forged.nonce = forged.nonce.wrapping_add(1);
    }
    assert!(alice()
        .relayHeaders(vec![raw(&block), raw(&forged)])
        .get()
        .is_err());
    assert_eq!(
        btcrelay::Wrapper::push(&chain).getState().get()?.height,
        before
    );

    // Alice brings them herself, and her proof: the relay has both
    // blocks, and the bridge holds the deposit for her.
    alice()
        .relayHeaders(vec![raw(&block), raw(&on_top)])
        .get()?;
    assert_eq!(
        btcrelay::Wrapper::push(&chain).getState().get()?.height,
        before + 2
    );
    // (Brought again by somebody else meanwhile: passed over, not refused.)
    alice().relayHeaders(vec![raw(&on_top)]).get()?;
    alice().deposit(raw_tx, id, siblings, 1, 0).get()?;
    let (hers, treasury) = (
        held(&chain, token, world.alice),
        held(&chain, token, world.treasury),
    );
    // Who proves is paid the proof's share of the fee: here that is the
    // depositor, and nothing is held for the publisher.
    assert_eq!(hers + treasury, 1_000_000, "{hers} + {treasury}");
    assert_eq!(held(&chain, token, world.publisher), 0);
    Ok(())
}

#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_withdrawal_is_locked_signed_by_two_providers_proven_and_retired(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let (raw_tx, block, siblings) = deposit_made(&chain, &mut world, 1_000_000)?;
    Wrapper::push_from(&chain, world.publisher)
        .deposit(raw_tx, block, siblings, 1, 0)
        .get()?;
    let alice_held = held(&chain, token, world.alice);
    let alice = || Wrapper::push_from(&chain, world.alice);
    // Where the bitcoin goes: an address that is nothing of the bridge's.
    let to = {
        let key = btc::bitcoin::CompressedPublicKey(
            Xpub::from_str(&world.policy.xpubs[2])
                .unwrap()
                .derive_pub(
                    &btc::bitcoin::secp256k1::Secp256k1::new(),
                    &[btc::bitcoin::bip32::ChildNumber::from_normal_idx(77).unwrap()],
                )
                .unwrap()
                .public_key,
        );
        btc::bitcoin::Address::p2wpkh(&key, btc::bitcoin::Network::Regtest).to_string()
    };

    // More than is held for her: refused, and nothing is locked.
    assert!(alice()
        .withdraw(to.clone(), 2_000_000, 10_000)
        .get()
        .is_err());
    assert_eq!(config(&chain).escrow, 0);
    // Somebody the bridge holds nothing for cannot withdraw alice's.
    assert!(Wrapper::push_from(&chain, world.treasury)
        .withdraw(to.clone(), 500_000, 10_000)
        .get()
        .is_err());

    let request = alice().withdraw(to.clone(), 500_000, 10_000).get()?;
    let locked = 500_000 + 10_000 + world.policy.service_fee;
    assert_eq!(config(&chain).escrow, locked);
    assert_eq!(held(&chain, token, world.alice), alice_held - locked);
    assert_eq!(
        Tokens::push_from(&chain, APP)
            .getBalance(token, APP)
            .get()?
            .value,
        locked,
        "the bridge's own balance is exactly what is locked"
    );

    // The batch: the bridge itself fixes the Bitcoin transaction.
    let batch = Wrapper::push_from(&chain, world.publisher)
        .makeBatch()
        .get()?;
    let row = chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .get(&batch)
        .unwrap();
    assert_eq!(row.requests, vec![request]);
    let rev = row.current_revision;
    // Once it is in a batch a withdrawal cannot be cancelled.
    assert!(refused(alice().cancel(request).get())
        .contains("Committed withdrawals cannot be cancelled"));

    // THE BRIDGE HAS ASKED ITS THREE SIGNERS ITSELF, in the transaction that
    // made the batch: nobody sends `requestSigs`, and sending it asks for
    // nothing twice.
    let links_of = |signer: u8| -> Vec<SigningLink> {
        chain
            .open::<_, SigningLinkTable>()
            .get_index_pk()
            .range((batch, rev, signer, 0)..=(batch, rev, signer, u32::MAX))
            .collect()
    };
    let inputs = links_of(0).len();
    assert!(inputs > 0);
    for signer in 0..3u8 {
        assert_eq!(links_of(signer).len(), inputs, "signer {signer} was asked");
        Wrapper::push_from(&chain, world.publisher)
            .requestSigs(batch, rev, signer, 16)
            .get()?;
        assert_eq!(links_of(signer).len(), inputs);
    }
    chain.start_block();
    chain.start_block();
    let gathered = |signer: u8| {
        chain
            .open::<_, SignatureTable>()
            .get_index_pk()
            .get(&(batch, rev, signer))
            .is_some()
    };
    // ANYONE MAY TELL THE BRIDGE THAT A SIGNATURE IS PUBLISHED, and it takes
    // nothing on their word: told of one that is not, it has no signer's.
    Wrapper::push_from(&chain, world.publisher)
        .sigPublished(links_of(0)[0].request)
        .get()?;
    assert!(!gathered(0));
    // Two of the three providers sign each input's digest, as their daemons
    // do, and tell the bridge of each. WHEN A PROVIDER HAS PUBLISHED ITS
    // LAST SIGNATURE THE BRIDGE HAS THEM, in that provider's own
    // transaction: nobody sends `gather`.
    for signer in 0..2u8 {
        // Before the provider has signed there is nothing to gather.
        assert!(Wrapper::push_from(&chain, world.publisher)
            .gather(batch, rev, signer)
            .get()
            .is_err());
        for link in links_of(signer) {
            assert!(!gathered(signer));
            publish_told(&chain, &world, signer, link.request)?;
        }
        assert!(gathered(signer), "signer {signer}'s signatures were taken");
        assert!(refused(
            Wrapper::push_from(&chain, world.publisher)
                .gather(batch, rev, signer)
                .get()
        )
        .contains("Signer already submitted"));
    }
    // With two signers gathered the transaction is complete, for anyone to broadcast.
    let revision = chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .get(&(batch, rev))
        .unwrap();
    assert!(
        !revision.raw.is_empty(),
        "two signatures finalize the transaction"
    );
    let signed: Transaction = btc::decode(&revision.raw, 400_000).unwrap();
    let paid = signed
        .output
        .iter()
        .find(|o| o.script_pubkey == btc::destination(&world.policy, &to).unwrap())
        .expect("the transaction pays the address asked for");
    assert_eq!(paid.value.to_sat(), 500_000);

    // Bitcoin confirms it; the proof settles the batch.
    let (block, siblings) = world.bitcoin.block_holding(&signed);
    let on_top = world.bitcoin.block();
    headers(&chain, &world, &[block, on_top])?;
    let complete = || {
        Wrapper::push_from(&chain, world.publisher).complete(
            revision.raw.clone(),
            block.block_hash().to_string(),
            siblings.clone(),
            1,
        )
    };
    complete().get()?;

    let c = config(&chain);
    let fee: u64 = 1_000_000 - signed.output.iter().map(|o| o.value.to_sat()).sum::<u64>();
    assert!(
        fee > 0 && fee <= 10_000,
        "the miner's fee is within alice's allowance: {fee}"
    );
    assert_eq!(
        (c.reserve, c.liability, c.escrow),
        (1_000_000 - 500_000 - fee, 1_000_000 - 500_000 - fee, 0)
    );
    // The paid bitcoin and the miner's fee are retired; the unused allowance is alice's again; the service fee is the treasury's.
    assert_eq!(
        held(&chain, token, world.alice),
        alice_held - 500_000 - fee - world.policy.service_fee
    );
    assert_eq!(
        Tokens::push_from(&chain, APP)
            .getBalance(token, APP)
            .get()?
            .value,
        0
    );
    let row = Tokens::push_from(&chain, APP)
        .getToken(token)
        .get()?
        .unwrap();
    assert_eq!(
        row.issued - row.retired,
        c.liability,
        "what is in circulation is what the wallet holds"
    );

    // Proven again, it settles nothing more.
    assert!(complete().get().is_err());
    assert_eq!(config(&chain).reserve, c.reserve);
    Ok(())
}

/// What the app's client plugin asks the query service, in the plugin's
/// own words, and its own reader of the answers. The plugin's tests play
/// the node; HERE a real query service is asked those texts and its
/// answers are read by that reader, so a field it no longer answers, or a
/// number it writes another way, fails here.
#[path = "../../client-plugin/src/queries.rs"]
mod plugin;
/// What the plugin makes of an answer: its own reader's data.
fn read_as_the_plugin(answer: &serde_json::Value) -> plugin::Data {
    plugin::data(&answer.to_string()).unwrap_or_else(|why| panic!("{why}: {answer}"))
}

/// A GraphQL query sent to the app's host as `user` (as nobody, for
/// `None`): the whole reply. This is the door the app's client plugin
/// asks at for the page (query/src/graphql.rs).
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let session = user
        .map(|user| chain.login(user, APP).unwrap())
        .unwrap_or_default();
    chain.graphql_auth(APP, query, &session).unwrap()
}

#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_page_is_told_an_accounts_own_rows_only_and_the_bridges_state(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let (raw_tx, block, siblings) = deposit_made(&chain, &mut world, 1_000_000)?;
    let txid = btc::bitcoin::consensus::encode::deserialize_hex::<Transaction>(&raw_tx)
        .unwrap()
        .compute_txid()
        .to_string();
    let credited = |chain: &Chain| {
        ask(
            chain,
            None,
            &format!(
                r#"query {{ credited(outpoints: ["{txid}:0", "{}:0"]) }}"#,
                "ab".repeat(32)
            ),
        )["data"]["credited"]
            .clone()
    };
    // Paid and two blocks deep on Bitcoin, and not proven here yet.
    assert_eq!(credited(&chain), serde_json::json!([false, false]));
    Wrapper::push_from(&chain, world.publisher)
        .deposit(raw_tx, block, siblings, 1, 0)
        .get()?;
    assert_eq!(credited(&chain), serde_json::json!([true, false]));

    // The bridge's state is anybody's to read: the relay's network, depth and newest block.
    // (Asked in the client plugin's own words: every field it reads is answered.)
    let state = ask(&chain, None, plugin::BRIDGE_QUERY);
    assert!(state["errors"].is_null(), "{state}");
    let bridge = &state["data"]["bridge"];
    for field in [
        "paused",
        "reason",
        "relayPaused",
        "minDeposit",
        "minWithdrawal",
        "serviceFee",
        "depositFeeBps",
        "nextFeeBps",
        "nextFeeAt",
    ] {
        assert!(!bridge[field].is_null(), "{field}: {state}");
    }
    // (The 64-bit figures, as the plugin's own reader reads them.)
    let said = read_as_the_plugin(&state).bridge.unwrap();
    assert_eq!(
        (said.min_deposit, said.min_withdrawal, said.service_fee),
        (
            world.policy.min_deposit,
            world.policy.min_withdrawal,
            world.policy.service_fee
        )
    );
    let relay = btcrelay::Wrapper::push_from(&chain, world.publisher)
        .getState()
        .get()?;
    assert_eq!(bridge["ready"], true);
    assert_eq!(bridge["network"], "regtest");
    assert_eq!(bridge["token"], token);
    assert_eq!(bridge["required"], relay.required);
    assert_eq!(bridge["relayHeight"], relay.height);
    // The newest block's own time, as its header says it.
    assert_eq!(bridge["relayTime"], world.bitcoin.tip_time());

    // What is an account's own is answered to that account...
    let mine = format!(
        r#"query {{ mine(owner: "{}") {} }}"#,
        world.alice,
        plugin::MINE_FIELDS
    );
    let own = ask(&chain, Some(world.alice), &mine);
    let said = read_as_the_plugin(&own).mine.unwrap();
    assert_eq!(said.held, held(&chain, token, world.alice), "{own}");
    assert_eq!(said.addresses.len(), 1, "{own}");
    // ...and to nobody else: not to another account, and not to a visitor.
    for other in [Some(world.publisher), None] {
        let reply = ask(&chain, other, &mine);
        assert!(
            reply["data"].is_null() || reply["data"]["mine"].is_null(),
            "{reply}"
        );
        assert!(
            reply["errors"]
                .to_string()
                .contains("only that account may read it"),
            "{reply}"
        );
    }
    Ok(())
}

use crate::ui::{status, BridgeUi};

/// The bridge's UI events of the blocks finished since last asked (the
/// block being built is finished first): each with who it was sent to
/// (`None`: everybody).
fn ui_events(chain: &Chain) -> Vec<(Option<Vec<AccountNumber>>, BridgeUi)> {
    chain.finish_block();
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == APP && e.kind == 0)
        .map(|e| {
            let event = psibase::unpack_event(&e.event).expect("a UI event");
            (
                event.readers,
                BridgeUi::decode(event.r#type, &event.data).expect("a declared event"),
            )
        })
        .collect()
}

fn text<const N: usize>(text: &str) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString::try_from_string(text.to_string()).unwrap()
}

/// EVERY CHANGE THE APP'S PAGE SHOWS IS SAID ONCE, TO THE ACCOUNT IT
/// CONCERNS AND TO NOBODY ELSE (gofractally/psibase#2583): an account's
/// deposit address, its deposit's credit and its withdrawal as it moves
/// (asked, cancelled, in a batch, signed, paid) to that account; the
/// bridge's terms to everybody. An action that is refused says nothing.
///
/// The faults this catches: an emit left out of an action (the open page
/// never hears of it, and shows a withdrawal as waiting that was paid);
/// an account's withdrawal said to everybody, or to whoever proved it (the
/// publisher is no reader of alice's money); a signature counted that the
/// bridge does not have; a refused action saying something.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn every_change_a_page_shows_is_one_ui_event_to_whom_it_concerns(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    ui_events(&chain);
    let token = set_up(&chain, &world)?;
    // Set up: the bridge's terms, to everybody.
    let terms = |deposit_fee_bps, next_fee_bps, next_fee_at| BridgeUi::Terms {
        token,
        network: text("regtest"),
        paused: false,
        reason: text(""),
        min_deposit: 1_000,
        min_withdrawal: 10_000,
        service_fee: 100,
        deposit_fee_bps,
        next_fee_bps,
        next_fee_at,
    };
    assert_eq!(ui_events(&chain), [(None, terms(0, 0, 0))]);

    // A deposit address: to its owner.
    let owner = world.alice;
    let alice = || Wrapper::push_from(&chain, owner);
    let (raw_tx, block, siblings) = deposit_made(&chain, &mut world, 1_000_000)?;
    let address = alice().newAddress().get()?;
    let said = ui_events(&chain);
    assert_eq!(said.len(), 2, "one for each address: {said:?}");
    assert_eq!(
        said[1],
        (
            Some(vec![world.alice]),
            BridgeUi::Address {
                owner: world.alice,
                index: address.index,
                address: text(&address.address),
            }
        )
    );

    // A deposit proven by the publisher: said to the address's owner alone.
    let txid = btc::bitcoin::consensus::encode::deserialize_hex::<Transaction>(&raw_tx)
        .unwrap()
        .compute_txid()
        .to_string();
    assert!(Wrapper::push_from(&chain, world.publisher)
        .deposit(raw_tx.clone(), block.clone(), siblings.clone(), 0, 0)
        .get()
        .is_err());
    assert_eq!(ui_events(&chain), [], "a refused proof says nothing");
    Wrapper::push_from(&chain, world.publisher)
        .deposit(raw_tx, block, siblings, 1, 0)
        .get()?;
    let credited = held(&chain, token, world.alice);
    assert_eq!(
        ui_events(&chain),
        [(
            Some(vec![world.alice]),
            BridgeUi::Credited {
                owner: world.alice,
                txid: text(&txid),
                vout: 0,
                value: 1_000_000,
                credited,
            }
        )]
    );

    // A withdrawal asked for, and taken back: its row each time, whole.
    let to = {
        let key = btc::bitcoin::CompressedPublicKey(
            Xpub::from_str(&world.policy.xpubs[2])
                .unwrap()
                .derive_pub(
                    &btc::bitcoin::secp256k1::Secp256k1::new(),
                    &[btc::bitcoin::bip32::ChildNumber::from_normal_idx(77).unwrap()],
                )
                .unwrap()
                .public_key,
        );
        btc::bitcoin::Address::p2wpkh(&key, btc::bitcoin::Network::Regtest).to_string()
    };
    let request = |id, status, batch, txid: &str, due: u64| {
        (
            Some(vec![owner]),
            BridgeUi::Request {
                owner,
                id,
                address: text(&to),
                amount: 500_000,
                max_fee: 10_000,
                service_fee: 100,
                status,
                batch,
                txid: text(txid),
                due,
            },
        )
    };
    // (A batch takes one request under this policy: a queued one's batch
    // is due from the moment it was asked for.)
    let created = |id: u64| {
        chain
            .open::<_, RequestTable>()
            .get_index_pk()
            .get(&id)
            .unwrap()
            .created
    };
    assert!(alice()
        .withdraw(to.clone(), 2_000_000, 10_000)
        .get()
        .is_err());
    assert_eq!(ui_events(&chain), [], "a refused withdrawal says nothing");
    let first = alice().withdraw(to.clone(), 500_000, 10_000).get()?;
    assert_eq!(
        ui_events(&chain),
        [request(first, status::QUEUED, 0, "", created(first))]
    );
    alice().cancel(first).get()?;
    assert_eq!(
        ui_events(&chain),
        [request(first, status::CANCELLED, 0, "", 0)]
    );

    // Asked again, and put into a batch.
    let second = alice().withdraw(to.clone(), 500_000, 10_000).get()?;
    assert_ne!(second, first);
    ui_events(&chain);
    let batch = Wrapper::push_from(&chain, world.publisher)
        .makeBatch()
        .get()?;
    // The batch's Bitcoin transaction is fixed from here on: its id is
    // said with it, to the accounts it pays, before anybody signed.
    let plan: btc::Plan = serde_json::from_str(
        &chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .get(&(batch, 0))
            .unwrap()
            .plan,
    )
    .unwrap();
    let signed_said = |signed| {
        (
            Some(vec![world.alice]),
            BridgeUi::Signed {
                batch,
                signed,
                txid: text(&plan.txid),
            },
        )
    };
    assert_eq!(
        ui_events(&chain),
        [
            request(second, status::IN_BATCH, batch, "", 0),
            signed_said(0)
        ]
    );
    // (And nobody can send it to Bitcoin yet: it is not whole.)
    let payout_asked = format!("query {{ payout(batch: {batch}) }}");
    assert_eq!(
        read_as_the_plugin(&ask(&chain, None, &payout_asked)).payout,
        Some(None)
    );
    // What the client plugin READS of it (its own words) is the row the
    // event said: a plugin that starts now shows what one that was
    // following shows.
    let read = ask(
        &chain,
        Some(world.alice),
        &format!(
            r#"query {{ mine(owner: "{}") {} }}"#,
            world.alice,
            plugin::MINE_FIELDS
        ),
    );
    let mine = read_as_the_plugin(&read).mine.unwrap();
    let [w] = mine.withdrawals.as_slice() else {
        panic!("one withdrawal in progress: {read}");
    };
    assert_eq!(
        (w.id, w.address.clone(), w.amount, w.max_fee, w.service_fee),
        (
            second,
            to.to_string(),
            500_000,
            10_000,
            world.policy.service_fee
        ),
        "{read}"
    );
    assert_eq!(
        (w.status, w.batch, w.signed, w.txid.as_str()),
        (status::IN_BATCH, batch, 0, plan.txid.as_str()),
        "{read}"
    );
    assert_eq!(mine.held, held(&chain, token, world.alice), "{read}");

    // Each signer's signatures, as the bridge takes them when the signer's
    // program tells it the last is published: how many it has now, to the
    // accounts the batch pays. (The bridge asked its signers when it made
    // the batch, which said nothing more.)
    chain.start_block();
    chain.start_block();
    assert_eq!(ui_events(&chain), []);
    for signer in 0..2u8 {
        let links: Vec<_> = chain
            .open::<_, SigningLinkTable>()
            .get_index_pk()
            .range((batch, 0, signer, 0)..=(batch, 0, signer, u32::MAX))
            .collect();
        for link in links {
            publish_told(&chain, &world, signer, link.request)?;
        }
        assert_eq!(ui_events(&chain), [signed_said(signer + 1)]);
    }

    // Bitcoin confirms the payment, and its proof settles the request.
    let revision = chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .get(&(batch, 0))
        .unwrap();
    let signed: Transaction = btc::decode(&revision.raw, 400_000).unwrap();
    // Two have signed: the transaction is whole, it is the one whose id
    // was said, and ANYBODY reads it here to send it to Bitcoin.
    assert_eq!(signed.compute_txid().to_string(), plan.txid);
    assert_eq!(
        read_as_the_plugin(&ask(&chain, None, &payout_asked)).payout,
        Some(Some(revision.raw.clone()))
    );
    let (block, siblings) = world.bitcoin.block_holding(&signed);
    let on_top = world.bitcoin.block();
    headers(&chain, &world, &[block, on_top])?;
    Wrapper::push_from(&chain, world.publisher)
        .complete(
            revision.raw.clone(),
            block.block_hash().to_string(),
            siblings,
            1,
        )
        .get()?;
    assert_eq!(
        ui_events(&chain),
        [request(
            second,
            status::PAID,
            batch,
            &signed.compute_txid().to_string(),
            0
        )]
    );

    // The deposit fee, set and then announced: the terms, to everybody.
    assert!(alice().setDepFees(30, 10).get().is_err());
    assert_eq!(ui_events(&chain), [], "a refused change says nothing");
    Wrapper::push_from(&chain, APP).setDepFees(30, 10).get()?;
    assert_eq!(ui_events(&chain), [(None, terms(30, 30, 0))]);
    Wrapper::push_from(&chain, APP).setDepFees(50, 10).get()?;
    let said = ui_events(&chain);
    let [(
        None,
        BridgeUi::Terms {
            deposit_fee_bps: 30,
            next_fee_bps: 50,
            next_fee_at,
            ..
        },
    )] = said.as_slice()
    else {
        panic!("the fee that applies, and the one announced: {said:?}");
    };
    assert!(*next_fee_at > NOW as u64, "a day ahead: {next_fee_at}");
    // And what the client plugin READS of the fee is what was said.
    let read = ask(&chain, None, plugin::BRIDGE_QUERY);
    let read_said = read_as_the_plugin(&read).bridge.unwrap();
    assert_eq!(
        (
            read_said.deposit_fee_bps,
            read_said.next_fee_bps,
            read_said.next_fee_at
        ),
        (30, 50, *next_fee_at),
        "{read}"
    );
    Ok(())
}
