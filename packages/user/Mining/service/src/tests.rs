//! The mining service on a simulated chain, with the real token service:
//! proofs made in the test at an easy target, the refusals, the windows'
//! targets, what a proof earns and the one claim that pays it, the hash
//! rate, and what is left in the tables.

#![allow(non_snake_case)]

use crate::chain::Rate;
use crate::tables::*;
use crate::Wrapper;
use mining_core::testing::{coinbase, mine, mine_salted, pool_proof, tag};
use mining_core::ui::MiningUi;
use mining_core::{
    block_num, climb, commitment, hash_rate, meets, mul_div, next_target, sha256d, DirectProof,
    Hash, Known, PoolProof, Proof, Rules, Target,
};
use psibase::services::token_types::Precision;
use psibase::*;
use tokens::Address;

const MINING: AccountNumber = Wrapper::SERVICE;
/// A window of 16 blocks, proofs taken for 12 blocks, 2 proofs a window
/// wanted, 3 windows kept behind the newest.
const WINDOW: u32 = 16;
const FRESH: u32 = 12;
const PROOF_BLOCKS: u32 = 8;
const KEEP: u32 = 3;
const CHAIN_NUMBER: u32 = 7;
const POT: u64 = 1000;

/// One hash in 16 meets it.
fn easiest() -> Target {
    let mut t = [0xff; 32];
    t[0] = 0x0f;
    t
}

fn rules() -> Rules {
    Rules {
        window_blocks: WINDOW,
        freshness: FRESH,
        proof_blocks: PROOF_BLOCKS,
        easiest: easiest(),
    }
}

fn memo() -> Memo {
    Memo::new(String::new()).unwrap()
}

/// A refusal in the service's own words: nothing stands before them.
fn plain(error: String) -> String {
    assert!(
        !error.contains("aborted with message"),
        "a refusal is the service's words alone: {error}"
    );
    error
}

fn err<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    r: ChainResult<T>,
) -> String {
    plain(r.trace.error_text().unwrap_or_default())
}

fn err0(r: ChainEmptyResult) -> String {
    plain(r.trace.error_text().unwrap_or_default())
}

struct Mine<'a> {
    chain: &'a Chain,
    token: u32,
    chain_id: Hash,
    /// Makes each header mined here its own.
    salt: std::cell::Cell<u32>,
}

impl Mine<'_> {
    fn status(&self) -> StatusRow {
        self.chain
            .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
            .unwrap()
            .unwrap()
    }
    /// The newest block: its number and its id.
    fn head(&self) -> (u32, Hash) {
        let head = self.status().head.unwrap();
        (head.header.blockNum, head.blockId)
    }
    /// Blocks are made until the newest has this number.
    fn head_at(&self, block: u32) -> Hash {
        loop {
            let (num, id) = self.head();
            assert!(num <= block, "block {block} is past: the head is {num}");
            if num == block {
                return id;
            }
            self.chain.start_block();
        }
    }
    /// Blocks are made until the newest is the first of a window; that window.
    fn window_start(&self) -> u32 {
        let next = (self.head().0 / WINDOW + 1) * WINDOW;
        self.head_at(next);
        next / WINDOW
    }
    /// Blocks are made until the window can receive no more proofs.
    fn close(&self, window: u32) {
        self.head_at((window + 1) * WINDOW + FRESH);
    }
    fn commit(&self, block: &Hash, account: AccountNumber) -> Hash {
        commitment(&self.chain_id, block, account.value)
    }
    fn window(&self, window: u32) -> Option<Window> {
        self.chain
            .open::<_, WindowTable>()
            .get_index_pk()
            .get(&window)
    }
    fn target(&self, window: u32) -> Target {
        self.window(window).unwrap().target
    }
    fn windows(&self) -> Vec<u32> {
        self.chain
            .open::<_, WindowTable>()
            .get_index_pk()
            .iter()
            .map(|w| w.window)
            .collect()
    }
    fn proofs(&self) -> Vec<ProofRow> {
        self.chain
            .open::<_, ProofTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    /// Has the service note the newest block (it does unless the newest it noted is one block older),
    /// and answers the newest it has noted: a block proofs can be sent for over the next blocks.
    fn note(&self) -> Hash {
        assert_eq!(
            err0(Wrapper::push_from(self.chain, account!("dave")).note()),
            ""
        );
        *self.noted().last().unwrap()
    }
    /// The block ids the service has noted.
    fn noted(&self) -> Vec<Hash> {
        self.chain
            .open::<_, NotedTable>()
            .get_index_pk()
            .get(&())
            .map(|n| n.ids)
            .unwrap_or_default()
    }
    fn state(&self) -> State {
        self.chain
            .open::<_, StateTable>()
            .get_index_pk()
            .get(&())
            .unwrap()
    }
    fn next_salt(&self) -> u32 {
        self.salt.set(self.salt.get() + 1);
        self.salt.get()
    }
    /// A direct proof for `account` of the newest block, at `target`.
    fn direct(&self, account: AccountNumber, target: &Target) -> (Proof, Hash) {
        let (_, block) = self.head();
        (
            Proof::Direct(DirectProof {
                header: mine_salted(&self.commit(&block, account), target, self.next_salt()),
            }),
            block,
        )
    }
    /// The same, of a given block.
    fn direct_of(&self, block: &Hash, account: AccountNumber, target: &Target) -> Proof {
        Proof::Direct(DirectProof {
            header: mine_salted(&self.commit(block, account), target, self.next_salt()),
        })
    }
    fn pool_of(&self, block: &Hash, account: AccountNumber, target: &Target) -> PoolProof {
        pool_proof(&self.commit(block, account), CHAIN_NUMBER, target)
    }
    /// `sender` submits; the header's hash, or the refusal.
    fn submit(
        &self,
        sender: AccountNumber,
        proof: Proof,
        block: Hash,
        account: AccountNumber,
    ) -> Result<Hash, String> {
        let r = Wrapper::push_from(self.chain, sender).submit(proof, block, account);
        match r.trace.error_text() {
            Some(error) => Err(plain(error)),
            None => Ok(r.get().unwrap()),
        }
    }
    /// A direct proof of the newest block for `account`, sent by it, in
    /// the window's own target. Its header's hash.
    fn prove(&self, account: AccountNumber) -> Hash {
        let (num, block) = self.head();
        let target = self.current_target(num / WINDOW);
        let proof = self.direct_of(&block, account, &target);
        self.submit(account, proof, block, account).unwrap()
    }
    /// The target of a window that can receive proofs now, as the
    /// service will compute it if it has not stored it yet.
    fn current_target(&self, window: u32) -> Target {
        if let Some(row) = self.window(window) {
            return row.target;
        }
        let rate: Option<Rate> = Wrapper::push_from(self.chain, account!("alice"))
            .hashRate(window)
            .get()
            .unwrap();
        rate.unwrap().target
    }
    /// Dave has the proof credited (anyone may); the refusal, or nothing.
    fn credit(&self, header: Hash) -> String {
        err0(Wrapper::push_from(self.chain, account!("dave")).credit(header))
    }
    /// `account` claims: what it was paid, or the refusal.
    fn claim(&self, account: AccountNumber) -> Result<u64, String> {
        let r = Wrapper::push_from(self.chain, account).claim();
        match r.trace.error_text() {
            Some(error) => Err(plain(error)),
            None => Ok(r.get().unwrap()),
        }
    }
    /// The rows of what is earned and not claimed.
    fn earned_rows(&self) -> Vec<Earned> {
        self.chain
            .open::<_, EarnedTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    /// What `account` has earned and not claimed; 0: it has no row.
    fn earned(&self, account: AccountNumber) -> u64 {
        self.earned_rows()
            .iter()
            .find(|row| row.account == account)
            .map_or(0, |row| row.amount)
    }
    /// The service's total of what is earned and not claimed, of the token; 0: no row.
    fn owed(&self) -> u64 {
        self.chain
            .open::<_, OwedTable>()
            .get_index_pk()
            .get(&self.token)
            .map_or(0, |row| row.amount)
    }
    /// The transfers that wait, held by the service: (the receiver, the amount).
    fn waiting(&self) -> Vec<(AccountNumber, u64)> {
        self.chain
            .open::<_, tokens::tables::tables::AddressTable>()
            .get_index_pk()
            .iter()
            .filter(|row| row.kind == 1 && row.trustee == MINING && row.token == self.token)
            .map(|row| (row.beneficiary, row.amount))
            .collect()
    }
    /// The events since this was last asked (a block is made): the
    /// service's UI events with their readers, and how many events the
    /// token service emitted.
    fn events(&self) -> (Vec<(Vec<AccountNumber>, MiningUi)>, usize) {
        self.chain.start_block();
        let all = self.chain.take_events();
        let ui = all
            .iter()
            .filter(|e| e.service == MINING && e.kind == 0)
            .map(|e| {
                let event = unpack_event(&e.event).expect("a UI event");
                (
                    event.readers.expect("readers, never the public"),
                    MiningUi::decode(event.r#type, &event.data).expect("a declared event"),
                )
            })
            .collect();
        let tokens = all
            .iter()
            .filter(|e| e.service == tokens::Wrapper::SERVICE)
            .count();
        (ui, tokens)
    }
    /// THE BOUND, held after every step of every test that asks: what the rows say is earned is the total
    /// the service keeps, and the service holds at least that.
    fn holds_what_it_owes(&self, at: &str) {
        let rows: u64 = self.earned_rows().iter().map(|row| row.amount).sum();
        let (owed, holds) = (self.owed(), self.balance(MINING));
        assert_eq!(rows, owed, "{at}: the rows and the total");
        assert!(
            owed <= holds,
            "{at}: {owed} is earned and the service holds {holds}"
        );
    }
    fn balance(&self, account: AccountNumber) -> u64 {
        tokens::Wrapper::push_from(self.chain, account)
            .getBalance(self.token, account)
            .get()
            .unwrap()
            .value
    }
    fn rate(&self, window: u32) -> Option<Rate> {
        Wrapper::push_from(self.chain, account!("bob"))
            .hashRate(window)
            .get()
            .unwrap()
    }
}

/// Accounts, a token of which the service holds 100,000 and whose pot is
/// 1000 a window, and mining started at the easiest target.
fn setup(chain: &Chain) -> Result<Mine<'_>, psibase::Error> {
    let (alice, bob, carol, dave, issuer) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
        account!("mint"),
    );
    for account in [alice, bob, carol, dave, issuer] {
        chain.new_account(account)?;
    }
    let t = tokens::Wrapper::push_from(chain, issuer);
    let token = t
        .create(Precision::new(2).unwrap(), 10_000_000.into())
        .get()?;
    t.mint(token, 1_000_000.into(), memo()).get()?;
    // The service's account takes the token and lets deposits land; so do alice, bob and dave. Carol does nothing.
    for account in [MINING, alice, bob, dave] {
        let a = tokens::Wrapper::push_from(chain, account);
        a.accept(token).get()?;
        a.setState(token, 1).get()?;
    }
    t.transfer(
        token,
        Address::own(issuer),
        Address::own(MINING),
        100_000.into(),
        memo(),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    )
    .get()?;
    let m = Wrapper::push_from(chain, MINING);
    m.start(
        WINDOW,
        FRESH,
        PROOF_BLOCKS,
        easiest(),
        easiest(),
        CHAIN_NUMBER,
        KEEP,
    )
    .get()?;
    m.setPot(token, POT).get()?;
    let chain_id = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
        .chainId;
    let mine = Mine {
        chain,
        token,
        chain_id,
        salt: Default::default(),
    };
    // The window mining started in has no pot (it opened before `setPot`): tests begin in a later one.
    mine.window_start();
    Ok(mine)
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn a_pools_proof_sent_by_a_stranger_pays_the_account_in_the_commitment(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob, dave) = (account!("alice"), account!("bob"), account!("dave"));
    let block = m.note();
    let window = block_num(&block) / WINDOW;
    let proof = m.pool_of(&block, alice, &easiest());
    let (before_alice, before_dave, before_service) =
        (m.balance(alice), m.balance(dave), m.balance(MINING));
    assert_eq!((m.earned(alice), m.owed()), (0, 0));

    // The proof names alice. Bob cannot claim it; dave sends it and alice is the one recorded.
    assert_eq!(
        m.submit(bob, Proof::Pool(proof.clone()), block, bob)
            .unwrap_err(),
        "the commitment is not under the root in the coinbase"
    );
    let header = m
        .submit(dave, Proof::Pool(proof.clone()), block, alice)
        .unwrap();
    assert_eq!(header, sha256d(&proof.header));
    assert_eq!(
        m.proofs(),
        vec![ProofRow {
            header,
            window,
            account: alice
        }]
    );
    let row = m.window(window).unwrap();
    assert_eq!(
        (row.count, row.paid, row.pot, row.token, row.target),
        (1, 0, POT, m.token, easiest())
    );

    // PS-R3: the header again, by anyone, for anyone.
    assert_eq!(
        m.submit(alice, Proof::Pool(proof.clone()), block, alice)
            .unwrap_err(),
        "that header has been paid for"
    );
    assert_eq!(m.window(window).unwrap().count, 1);

    // Too early; then the whole pot is alice's to claim; then nothing more. No token has moved.
    assert_eq!(m.credit(header), "the window can still receive proofs");
    m.close(window);
    assert_eq!(m.credit(header), "");
    assert_eq!((m.earned(alice), m.earned(dave), m.owed()), (POT, 0, POT));
    assert_eq!(
        (m.balance(alice), m.balance(dave), m.balance(MINING)),
        (before_alice, before_dave, before_service)
    );
    assert_eq!(m.credit(header), "no such proof waits to be credited");
    assert_eq!(m.earned(alice), POT);
    // The proof's row is gone; the window's stays while it is among those kept.
    assert_eq!(m.proofs(), vec![]);
    let row = m.window(window).unwrap();
    assert_eq!((row.count, row.paid), (1, 1));
    // The header cannot come back: its block is past the freshness limit.
    assert_eq!(
        m.submit(alice, Proof::Pool(proof), block, alice)
            .unwrap_err(),
        "the block id is not a block of this chain within the freshness limit"
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn a_direct_proof_shares_the_pot_with_a_pools(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let block = m.note();
    let window = block_num(&block) / WINDOW;
    // The root is bob's commitment: not alice's to claim, not for another block.
    let direct = m.direct_of(&block, bob, &easiest());
    assert_eq!(
        m.submit(alice, direct.clone(), block, alice).unwrap_err(),
        "the header's merkle root is not the commitment"
    );
    let h_bob = m.submit(alice, direct.clone(), block, bob).unwrap();
    assert_eq!(
        m.submit(bob, direct.clone(), block, bob).unwrap_err(),
        "that header has been paid for"
    );
    // The same header as a pool's proof (a coinbase that names the same commitment): its root is not a coinbase's.
    let Proof::Direct(d) = &direct else {
        unreachable!()
    };
    let cb = coinbase(&tag(&m.commit(&block, bob), 1, 0));
    let as_pool = Proof::Pool(PoolProof {
        header: d.header.clone(),
        coinbase: cb,
        txPath: vec![],
        auxPath: vec![],
    });
    assert_eq!(
        m.submit(bob, as_pool, block, bob).unwrap_err(),
        "the coinbase is not under the header's merkle root"
    );
    // A pool's header as a direct proof.
    let pool = m.pool_of(&block, alice, &easiest());
    assert_eq!(
        m.submit(
            alice,
            Proof::Direct(DirectProof {
                header: pool.header.clone()
            }),
            block,
            alice
        )
        .unwrap_err(),
        "the header's merkle root is not the commitment"
    );

    // A pool's proof for alice and a direct one for carol in the same window: one count, one pot.
    let h_alice = m.submit(bob, Proof::Pool(pool), block, alice).unwrap();
    let (proof, block) = m.direct(carol, &easiest());
    let h_carol = m.submit(bob, proof, block, carol).unwrap();
    assert_eq!(block_num(&block) / WINDOW, window);
    assert_eq!(m.window(window).unwrap().count, 3);

    m.close(window);
    let before_service = m.balance(MINING);
    for h in [h_bob, h_alice, h_carol] {
        assert_eq!(m.credit(h), "");
    }
    // 1000 among three: 333 each. THE ONE LEFT OVER IS NOBODY'S: it stays the service's.
    assert_eq!(
        (m.earned(alice), m.earned(bob), m.earned(carol)),
        (333, 333, 333)
    );
    assert_eq!((m.owed(), m.balance(MINING)), (999, before_service));
    // Carol never accepted the token: what she has earned is hers to claim all the same, and her claim's
    // ONE transfer waits for her in the token service, held under the service.
    assert_eq!(m.waiting(), vec![]);
    assert_eq!(m.claim(carol), Ok(333));
    assert_eq!(m.balance(carol), 0);
    assert_eq!(m.waiting(), vec![(carol, 333)]);
    assert_eq!((m.earned(carol), m.owed()), (0, 666));
    assert_eq!(m.proofs(), vec![]);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn a_block_id_must_be_this_chains_and_fresh(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let refusal = "the block id is not a block of this chain within the freshness limit";
    // A proof of the newest block is taken (and the service notes that block).
    let (_, block) = m.head();
    m.submit(alice, m.direct_of(&block, alice, &easiest()), block, alice)
        .unwrap();
    // A proof for this chain's block under another chain's id: the block is known, the commitment is not this chain's.
    let elsewhere = Proof::Direct(DirectProof {
        header: mine(&commitment(&[9; 32], &block, alice.value), &easiest()),
    });
    assert_eq!(
        m.submit(alice, elsewhere, block, alice).unwrap_err(),
        "the header's merkle root is not the commitment"
    );

    // An id that is no block's: of a number not made yet, of the newest block's number with another hash.
    let (num, block) = m.head();
    let mut later = block;
    later[..4].copy_from_slice(&(num + 3).to_be_bytes());
    assert_eq!(
        m.submit(alice, m.direct_of(&later, alice, &easiest()), later, alice)
            .unwrap_err(),
        refusal
    );
    let (_, block) = m.head();
    let mut other = block;
    other[20] ^= 1;
    assert_eq!(
        m.submit(alice, m.direct_of(&other, alice, &easiest()), other, alice)
            .unwrap_err(),
        refusal
    );
    // Another chain's block of the same number.
    let (_, block) = m.head();
    let mut foreign = sha256d(&block);
    foreign[..4].copy_from_slice(&block[..4]);
    assert_eq!(
        m.submit(
            alice,
            m.direct_of(&foreign, alice, &easiest()),
            foreign,
            alice
        )
        .unwrap_err(),
        refusal
    );

    // Proofs of the same block as it ages: taken while it is at most FRESH blocks behind the block being made.
    let block = m.note();
    let num = block_num(&block);
    m.submit(alice, m.direct_of(&block, alice, &easiest()), block, alice)
        .unwrap();
    let mut taken = 1;
    for _ in 0..FRESH + 3 {
        let being_made = m.status().current.blockNum;
        let proof = m.direct_of(&block, alice, &easiest());
        let result = m.submit(alice, proof, block, alice);
        // The transaction runs in the block being made now or, if the tester began another for it, the next.
        let age_then = (being_made - num, m.status().current.blockNum - num);
        match result {
            Ok(_) => {
                taken += 1;
                assert!(age_then.0 <= FRESH, "taken at age {age_then:?}");
            }
            Err(why) => {
                assert_eq!(why, refusal);
                assert!(age_then.1 > FRESH, "refused at age {age_then:?}");
            }
        }
        chain.start_block();
    }
    assert!(taken >= FRESH / 2 && taken <= FRESH, "{taken}");
    assert_eq!(
        m.submit(alice, m.direct_of(&block, alice, &easiest()), block, alice)
            .unwrap_err(),
        refusal
    );

    // ONLY A BLOCK THE SERVICE NOTED (or the newest two) CAN BE COMMITTED TO (`chain::recent_block`).
    // A true block of this chain that nobody noted, three blocks back: refused.
    let unnoted = m.head().1;
    chain.start_block();
    chain.start_block();
    chain.start_block();
    assert!(m.status().current.blockNum - block_num(&unnoted) >= 3);
    assert!(!m.noted().contains(&unnoted));
    assert_eq!(
        m.submit(
            alice,
            m.direct_of(&unnoted, alice, &easiest()),
            unnoted,
            alice
        )
        .unwrap_err(),
        refusal
    );
    // Anyone has the newest block noted; blocks later it is taken, and an id that differs from it
    // in one byte anywhere is not: every id is compared whole.
    let noted = m.head().1;
    assert_eq!(
        err0(Wrapper::push_from(&chain, account!("dave")).note()),
        ""
    );
    assert_eq!(m.noted().last(), Some(&noted));
    for at in [4, 31] {
        let mut wrong = noted;
        wrong[at] ^= 1;
        assert_eq!(
            m.submit(alice, m.direct_of(&wrong, alice, &easiest()), wrong, alice)
                .unwrap_err(),
            refusal,
            "byte {at}"
        );
    }
    // (By now the proofs above have made the target harder: the window's own is used.)
    let target = m.current_target(block_num(&noted) / WINDOW);
    assert_eq!(
        m.submit(alice, m.direct_of(&noted, alice, &target), noted, alice)
            .err(),
        None
    );
    // The list holds no id past the freshness limit, and never many.
    let now = m.status().current.blockNum;
    assert!(
        m.noted().iter().all(|id| now - block_num(id) <= FRESH + 1)
            && m.noted().len() <= mining_core::NOTED_MOST
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn what_a_hostile_coinbase_or_an_oversized_proof_gets(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let block = m.note();
    let (ca, cb) = (m.commit(&block, alice), m.commit(&block, bob));
    let build = |script: Vec<u8>| {
        let coinbase = coinbase(&script);
        PoolProof {
            header: mine(&sha256d(&coinbase), &easiest()),
            coinbase,
            txPath: vec![],
            auxPath: vec![],
        }
    };

    // Two commitments in one coinbase, each under a mark: neither is paid.
    let mut both = tag(&ca, 1, 0);
    both.extend(tag(&cb, 1, 0));
    let two = build(both);
    let mark = "the coinbase must carry the merged mining mark exactly once, with a root, a size and a nonce after it";
    assert_eq!(
        m.submit(alice, Proof::Pool(two.clone()), block, alice)
            .unwrap_err(),
        mark
    );
    assert_eq!(
        m.submit(bob, Proof::Pool(two), block, bob).unwrap_err(),
        mark
    );
    // No mark at all (Namecoin's older form, a bare root early in the script).
    let bare: Vec<u8> = ca
        .iter()
        .rev()
        .copied()
        .chain([1, 0, 0, 0, 0, 0, 0, 0])
        .collect();
    assert_eq!(
        m.submit(alice, Proof::Pool(build(bare)), block, alice)
            .unwrap_err(),
        mark
    );

    // A node of the header's tree shown as the coinbase: 64 bytes.
    let real = coinbase(&tag(&ca, 1, 0));
    let (sibling, upper) = ([0x55u8; 32], [0x66u8; 32]);
    let mut interior = sha256d(&real).to_vec();
    interior.extend_from_slice(&sibling);
    let header = mine(&climb(&sha256d(&real), &[sibling, upper], 0), &easiest());
    let forged = PoolProof {
        header: header.clone(),
        coinbase: interior,
        txPath: vec![upper],
        auxPath: vec![],
    };
    assert_eq!(
        m.submit(alice, Proof::Pool(forged), block, alice)
            .unwrap_err(),
        "the coinbase is too long, empty, or 64 bytes"
    );

    // The chain's place: the same tree read for another chain's number is another leaf.
    let elsewhere = pool_proof(&ca, CHAIN_NUMBER + 1, &easiest());
    assert_eq!(
        m.submit(alice, Proof::Pool(elsewhere), block, alice)
            .unwrap_err(),
        "the commitment is not under the root in the coinbase"
    );
    // The honest forms of both are taken.
    m.submit(
        alice,
        Proof::Pool(m.pool_of(&block, alice, &easiest())),
        block,
        alice,
    )
    .unwrap();
    m.submit(
        alice,
        Proof::Pool(PoolProof {
            header,
            coinbase: real,
            txPath: vec![sibling, upper],
            auxPath: vec![],
        }),
        block,
        alice,
    )
    .unwrap();
    assert_eq!(m.proofs().len(), 2);

    chain.start_block();
    let block = m.note();
    let good = m.pool_of(&block, alice, &easiest());

    // Too long: refused before anything is hashed (by the bound in the action's own encoding, or by the check).
    let long = |r: Result<Hash, String>| assert!(r.is_err());
    let mut p = good.clone();
    p.coinbase.resize(mining_core::MAX_COINBASE + 1, 0);
    long(m.submit(alice, Proof::Pool(p), block, alice));
    let mut p = good.clone();
    p.txPath.resize(mining_core::MAX_TX_PATH + 1, [0; 32]);
    long(m.submit(alice, Proof::Pool(p), block, alice));
    let mut p = good.clone();
    p.auxPath.resize(mining_core::MAX_AUX_PATH + 1, [0; 32]);
    long(m.submit(alice, Proof::Pool(p), block, alice));
    let mut p = good.clone();
    p.header.push(0);
    long(m.submit(alice, Proof::Pool(p), block, alice));
    assert_eq!(
        m.submit(
            alice,
            Proof::Direct(DirectProof {
                header: vec![0; 79]
            }),
            block,
            alice
        )
        .unwrap_err(),
        "a header is 80 bytes"
    );

    // An account that does not exist is not recorded.
    let ghost = account!("ghost");
    assert_eq!(
        m.submit(alice, m.direct_of(&block, ghost, &easiest()), block, ghost)
            .unwrap_err(),
        "the account does not exist"
    );

    // After all that, nothing more is recorded; and the proof those were made from is taken.
    assert_eq!(m.proofs().len(), 2);
    m.submit(alice, Proof::Pool(good), block, alice).unwrap();
    assert_eq!(m.proofs().len(), 3);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn the_target_follows_the_proofs_and_a_proof_must_meet_its_own_windows(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let r = rules();
    let e = easiest();

    // Window A: 8 proofs where 2 are wanted.
    let a = m.window_start();
    let before = m.earned(alice);
    let headers: Vec<Hash> = (0..8).map(|_| m.prove(alice)).collect();
    assert_eq!(m.window(a).unwrap().count, 8);
    assert!(m.head().0 / WINDOW == a, "the eight fitted in the window");

    // Window A+1 opens while A can still receive proofs: its target is not A's doing. A+2's is:
    // a quarter (8 where 2 were wanted), which is also the most a step may be.
    m.head_at((a + 1) * WINDOW);
    m.prove(alice);
    assert_eq!(m.target(a + 1), e);
    m.head_at((a + 2) * WINDOW);
    let quarter = mul_div(&e, 1, 4);
    assert_eq!(
        next_target(
            &r,
            &e,
            Some(&Known {
                target: e,
                count: 8
            })
        ),
        quarter
    );

    // PS-R1 IN WINDOW A+2: a header that meets the easier target of A+1 and not A+2's is refused for a
    // block of A+2, and taken for the last block of A+1, which is still fresh.
    let last_of_before = m.head_at((a + 2) * WINDOW);
    let _ = last_of_before;
    let (num, in_new) = m.head();
    assert_eq!(num / WINDOW, a + 2);
    let weak = |block: &Hash| loop {
        let header = mine_salted(&m.commit(block, alice), &e, m.next_salt());
        if !meets(&sha256d(&header), &quarter) {
            return Proof::Direct(DirectProof { header });
        }
    };
    assert_eq!(
        m.submit(alice, weak(&in_new), in_new, alice).unwrap_err(),
        "the header's hash is above the target"
    );
    assert!(
        m.window(a + 2).is_none(),
        "a refused proof leaves nothing, not even the window's row"
    );
    assert_eq!(
        m.submit(alice, m.direct_of(&in_new, alice, &quarter), in_new, alice)
            .err(),
        None
    );
    assert_eq!(
        m.target(a + 2),
        quarter,
        "stored by the first action taken in the window"
    );
    // The window before's block, at the window before's target.
    let status = m.status();
    let before_head = status.head.unwrap().header.previous;
    if block_num(&before_head) / WINDOW == a + 1 {
        assert!(
            m.submit(alice, weak(&before_head), before_head, alice)
                .is_ok(),
            "a block of A+1 at A+1's target"
        );
    }

    // A+1 had 2 or 3 proofs at the easiest target, A+2 has 1 at a quarter. A+3 follows A+1's count.
    let count_b = m.window(a + 1).unwrap().count;
    m.head_at((a + 3) * WINDOW);
    m.prove(alice);
    let expect_c = next_target(
        &r,
        &quarter,
        Some(&Known {
            target: e,
            count: count_b,
        }),
    );
    assert_eq!(m.target(a + 3), expect_c);
    assert!(
        expect_c > quarter && expect_c <= e,
        "easier again: {count_b} proofs at the easiest target"
    );

    // UP, BY FOUR TIMES AT MOST, over windows nobody mined: from A+3, no action for four windows.
    // A+4 follows A+2 (1 proof at a quarter where 2 are wanted: the eighth... times two: a half), then
    // empty windows four times each, never past the easiest.
    let count_c = m.window(a + 2).unwrap().count;
    let t4 = next_target(
        &r,
        &expect_c,
        Some(&Known {
            target: quarter,
            count: count_c,
        }),
    );
    let t5 = next_target(
        &r,
        &t4,
        Some(&Known {
            target: expect_c,
            count: 1,
        }),
    );
    let t6 = next_target(
        &r,
        &t5,
        Some(&Known {
            target: t4,
            count: 0,
        }),
    );
    let t7 = next_target(
        &r,
        &t6,
        Some(&Known {
            target: t5,
            count: 0,
        }),
    );
    m.head_at((a + 7) * WINDOW);
    m.prove(alice);
    assert_eq!((m.target(a + 6), m.target(a + 7)), (t6, t7));
    assert_eq!(t7, e, "back at the easiest, not past it");
    assert!(
        m.window(a + 4).is_none() && m.window(a + 5).is_none(),
        "windows nobody sent an action in have no row"
    );

    // Paying A: 8 proofs share 1000: 125 each.
    for h in &headers {
        assert_eq!(m.credit(*h), "");
    }
    assert_eq!(m.earned(alice) - before, 1000);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn the_step_down_is_at_most_four_times(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    // 12 proofs where 2 are wanted ask for a sixth; the step is a quarter.
    let a = m.window_start();
    for _ in 0..12 {
        m.prove(alice);
    }
    assert_eq!((m.window(a).unwrap().count, m.head().0 / WINDOW), (12, a));
    m.head_at((a + 2) * WINDOW);
    assert_eq!(m.current_target(a + 2), mul_div(&easiest(), 1, 4));
    assert_eq!(
        mul_div(&easiest(), u64::from(WINDOW), 12 * u64::from(PROOF_BLOCKS)),
        mul_div(&easiest(), 1, 6)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn a_window_with_no_proof_pays_nothing_and_rows_are_deleted(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    // A window with a proof, then windows with none.
    let a = m.window_start();
    let h = m.prove(alice);
    m.close(a);
    assert_eq!(m.credit(h), "");
    assert_eq!(m.owed(), POT);
    // Six windows on: an action is sent (a proof). Nothing was paid for the empty windows, and nothing can be.
    m.head_at((a + 6) * WINDOW + 1);
    let h2 = m.prove(bob);
    assert_eq!(m.owed(), POT, "no proof, nothing earned");
    assert_eq!(m.credit([0; 32]), "no such proof waits to be credited");
    // Rows: the two newest windows. A's (paid, more than KEEP behind) is deleted; so is the one mining started in.
    assert_eq!(m.windows(), vec![a + 5, a + 6]);
    assert_eq!(m.proofs().len(), 1);
    assert_eq!(m.state().pruned, a + 6 - KEEP);

    // A PROOF NOT CREDITED KEEPS ITS WINDOW'S ROW however old, and `credit` deletes both.
    m.head_at((a + 12) * WINDOW + 1);
    m.prove(alice);
    assert_eq!(m.windows(), vec![a + 6, a + 11, a + 12]);
    assert_eq!(m.credit(h2), "");
    assert_eq!(m.windows(), vec![a + 11, a + 12]);
    assert_eq!(m.proofs().len(), 1);
    assert_eq!(m.owed(), 2 * POT);
    Ok(())
}

/// THE FAULT: each proof paid by a transfer of its own (a list of waiting transfers to accept one by one), or
/// kept as a row of its own. N proofs of an account are ONE row with their sum, no token moves, and the
/// account is told its new amount once a credit.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn the_proofs_of_an_account_add_up_in_one_row_and_no_token_moves(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let a = m.window_start();
    // Three proofs of alice's, one of bob's, one of carol's (who never accepted the token): 1000 among five.
    let headers = [
        (alice, m.prove(alice)),
        (bob, m.prove(bob)),
        (alice, m.prove(alice)),
        (carol, m.prove(carol)),
        (alice, m.prove(alice)),
    ];
    m.close(a);
    let before = (m.balance(alice), m.balance(bob), m.balance(MINING));
    // (What was emitted until here is not what is counted.)
    m.events();
    // A proof taken earns nothing yet: its share is known when its window can take no more.
    assert_eq!((m.earned_rows(), m.owed()), (vec![], 0));

    let mut sums = std::collections::BTreeMap::new();
    for (account, header) in headers {
        assert_eq!(m.credit(header), "");
        let sum = sums.entry(account).or_insert(0u64);
        *sum += 200;
        assert_eq!(m.earned(account), *sum);
        // ONE UI event a credit, to that account alone, with its whole amount; and nothing from the token service.
        assert_eq!(
            m.events(),
            (
                vec![(
                    vec![account],
                    MiningUi::Earned {
                        account,
                        token: m.token,
                        amount: *sum
                    }
                )],
                0
            ),
            "the events of one credit"
        );
        m.holds_what_it_owes("after a credit");
    }
    // One row an account, with the sum.
    let rows: std::collections::BTreeMap<AccountNumber, (u32, u64)> = m
        .earned_rows()
        .into_iter()
        .map(|row| (row.account, (row.token, row.amount)))
        .collect();
    assert_eq!(
        rows,
        [(alice, 600), (bob, 200), (carol, 200)]
            .into_iter()
            .map(|(account, amount)| (account, (m.token, amount)))
            .collect()
    );
    assert_eq!(
        rows,
        sums.iter().map(|(a, s)| (*a, (m.token, *s))).collect()
    );
    assert_eq!(m.owed(), 1000);
    // No token moved, to a balance or into a transfer that waits.
    assert_eq!(
        (m.balance(alice), m.balance(bob), m.balance(MINING)),
        before
    );
    assert_eq!((m.balance(carol), m.waiting()), (0, vec![]));
    assert_eq!(m.proofs(), vec![]);

    // THE QUERY SERVICE SAYS THE SAME (what a page's plugin starts from): an account's one amount, nothing
    // for an account with none, and of the service's balance what is not owed.
    chain.finish_block();
    let answer: serde_json::Value = chain.graphql(
        MINING,
        r#"query { a: earned(account: "alice") { account token amount precision tokenLabel } d: earned(account: "dave") { account token amount precision tokenLabel } rules { holds owed } }"#,
    )?;
    assert_eq!(
        answer["data"],
        serde_json::json!({
            "a": { "account": "alice", "token": m.token, "amount": "600", "precision": 2, "tokenLabel": format!("mint.#{}", m.token) },
            "d": { "account": "dave", "token": 0, "amount": "0", "precision": 0, "tokenLabel": "" },
            "rules": { "holds": (before.2 - 1000).to_string(), "owed": "1000" },
        })
    );
    Ok(())
}

/// THE FAULT: a claim that pays part, pays in several transfers, pays twice, or leaves its row behind.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn a_claim_pays_the_whole_amount_in_one_transfer_and_deletes_the_row(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob, issuer) = (account!("alice"), account!("bob"), account!("mint"));
    // What the token service emits for ONE transfer that lands in an account's balance.
    m.events();
    tokens::Wrapper::push_from(&chain, issuer)
        .transfer(
            m.token,
            Address::own(issuer),
            Address::own(bob),
            7.into(),
            memo(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    let one_transfer = m.events().1;
    assert!(one_transfer > 0, "the token service emits for a transfer");

    // Nothing earned: refused, in words.
    assert_eq!(
        m.claim(alice),
        Err("you have nothing earned to claim".to_string())
    );
    // Two windows, three proofs of alice's: 500 + 500 + 1000.
    let a = m.window_start();
    let first = [m.prove(alice), m.prove(alice)];
    let b = m.window_start();
    let second = m.prove(alice);
    m.close(b);
    let _ = a;
    for h in first.into_iter().chain([second]) {
        assert_eq!(m.credit(h), "");
    }
    assert_eq!((m.earned(alice), m.owed()), (2000, 2000));
    let before = (m.balance(alice), m.balance(MINING));
    m.events();

    assert_eq!(m.claim(alice), Ok(2000));
    assert_eq!(
        (m.balance(alice) - before.0, before.1 - m.balance(MINING)),
        (2000, 2000),
        "alice takes the token in by itself: the claim's transfer landed"
    );
    assert_eq!(m.waiting(), vec![]);
    // The row is deleted, and the total's with it.
    assert_eq!((m.earned_rows(), m.owed()), (vec![], 0));
    assert!(chain
        .open::<_, OwedTable>()
        .get_index_pk()
        .iter()
        .next()
        .is_none());
    // One UI event, to alice: nothing is left. And the token service's events of ONE transfer.
    assert_eq!(
        m.events(),
        (
            vec![(
                vec![alice],
                MiningUi::Earned {
                    account: alice,
                    token: m.token,
                    amount: 0
                }
            )],
            one_transfer
        )
    );
    // A second claim: refused, in words, and nothing moves.
    assert_eq!(
        m.claim(alice),
        Err("you have nothing earned to claim".to_string())
    );
    assert_eq!(m.balance(alice) - before.0, 2000);
    m.holds_what_it_owes("after the claims");
    Ok(())
}

/// THE FAULT: a claim that pays the sender what another account earned, or takes it away from that account.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn a_claim_takes_only_the_senders_own_amount(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob, dave) = (account!("alice"), account!("bob"), account!("dave"));
    let a = m.window_start();
    let headers = [m.prove(alice), m.prove(bob), m.prove(bob), m.prove(bob)];
    m.close(a);
    for h in headers {
        assert_eq!(m.credit(h), "");
    }
    assert_eq!((m.earned(alice), m.earned(bob)), (250, 750));
    let before = (m.balance(alice), m.balance(bob), m.balance(dave));

    // Dave earned nothing: his claim is refused and bob's amount is as it was.
    assert_eq!(
        m.claim(dave),
        Err("you have nothing earned to claim".to_string())
    );
    assert_eq!((m.earned(bob), m.balance(dave)), (750, before.2));
    // Alice's claim pays alice's 250 and no more; bob's 750 is still bob's to claim.
    assert_eq!(m.claim(alice), Ok(250));
    assert_eq!(m.balance(alice) - before.0, 250);
    assert_eq!(
        (m.earned(bob), m.owed(), m.balance(bob)),
        (750, 750, before.1)
    );
    assert_eq!(m.claim(bob), Ok(750));
    assert_eq!(m.balance(bob) - before.1, 750);
    m.holds_what_it_owes("after the claims");
    Ok(())
}

/// THE FAULT: more credited than the service holds, so that somebody's claim cannot be paid. Held after
/// every step of a run in which the pot is short, is claimed from, and is filled again.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn what_is_earned_never_exceeds_what_the_service_holds(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob, issuer) = (account!("alice"), account!("bob"), account!("mint"));
    let pay = |from: AccountNumber, to: AccountNumber, amount: u64| {
        tokens::Wrapper::push_from(&chain, from)
            .transfer(
                m.token,
                Address::own(from),
                Address::own(to),
                amount.into(),
                memo(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
            .get()
    };
    // The service is left with 1700: one window's pot and a part of the next.
    pay(MINING, issuer, m.balance(MINING) - 1700)?;
    // Window A: alice and bob, 500 each. Window B: alice alone, 1000. Window C: bob alone, 1000.
    let a = m.window_start();
    let (a_alice, a_bob) = (m.prove(alice), m.prove(bob));
    let _ = a;
    m.window_start();
    let b_alice = m.prove(alice);
    let c = m.window_start();
    let c_bob = m.prove(bob);
    m.close(c);
    let refused = "the pot does not hold this proof's share: it is credited once the pot is filled";

    enum Step {
        Credit(Hash, &'static str),
        Claim(AccountNumber, u64),
        Fill(u64),
    }
    use Step::*;
    // (the step; then: what alice and bob have earned, the proofs that wait, what the service holds)
    let steps = [
        (Credit(a_alice, ""), (500, 0), 3, 1700),
        (Credit(a_bob, ""), (500, 500), 2, 1700),
        // 1000 is earned and 1700 held: 1000 more is not covered. Refused; the proof stays.
        (Credit(b_alice, refused), (500, 500), 2, 1700),
        (Credit(c_bob, refused), (500, 500), 2, 1700),
        // A claim does not make room: it takes out what it was owed.
        (Claim(alice, 500), (0, 500), 2, 1200),
        (Credit(b_alice, refused), (0, 500), 2, 1200),
        // Filled by 299: one unit short. By 1 more: covered, exactly.
        (Fill(299), (0, 500), 2, 1499),
        (Credit(b_alice, refused), (0, 500), 2, 1499),
        (Fill(1), (0, 500), 2, 1500),
        (Credit(b_alice, ""), (1000, 500), 1, 1500),
        // All that is held is earned: nothing more is credited until it is filled.
        (Credit(c_bob, refused), (1000, 500), 1, 1500),
        (Claim(bob, 500), (1000, 0), 1, 1000),
        (Claim(alice, 1000), (0, 0), 1, 0),
        (Credit(c_bob, refused), (0, 0), 1, 0),
        (Fill(1000), (0, 0), 1, 1000),
        (Credit(c_bob, ""), (0, 1000), 0, 1000),
        (Claim(bob, 1000), (0, 0), 0, 0),
    ];
    for (i, (step, earned, waiting, holds)) in steps.into_iter().enumerate() {
        let at = format!("step {i}");
        match step {
            Credit(header, wanted) => assert_eq!(m.credit(header), wanted, "{at}"),
            Claim(account, amount) => assert_eq!(m.claim(account), Ok(amount), "{at}"),
            Fill(amount) => {
                pay(issuer, MINING, amount)?;
            }
        }
        assert_eq!(
            (
                (m.earned(alice), m.earned(bob)),
                m.proofs().len(),
                m.balance(MINING)
            ),
            (earned, waiting, holds),
            "{at}"
        );
        m.holds_what_it_owes(&at);
    }
    Ok(())
}

/// THE FAULT: one account's trouble with the token holding up another's share, or losing its own.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn an_account_that_turns_the_token_away_keeps_what_it_earned_and_holds_up_nobody(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    // Bob turns the token away.
    tokens::Wrapper::push_from(&chain, bob)
        .setState(m.token, 2)
        .get()?;
    let a = m.window_start();
    let (h_alice, h_bob) = (m.prove(alice), m.prove(bob));
    m.close(a);
    // Both are credited: a credit moves no token, so nobody's refusal of the token stops it.
    assert_eq!(
        (m.credit(h_bob), m.credit(h_alice)),
        (String::new(), String::new())
    );
    let row = m.window(a).unwrap();
    assert_eq!((row.count, row.paid), (2, 2));
    // Alice claims. Bob's claim fails whole in the token service, and what he earned is kept.
    assert_eq!(m.claim(alice), Ok(500));
    let before = (m.balance(bob), m.balance(MINING));
    assert!(m.claim(bob).is_err());
    assert_eq!(
        (m.earned(bob), m.owed(), m.balance(bob), m.balance(MINING)),
        (500, 500, before.0, before.1)
    );
    // He takes it after all.
    tokens::Wrapper::push_from(&chain, bob)
        .setState(m.token, 1)
        .get()?;
    assert_eq!(m.claim(bob), Ok(500));
    assert_eq!((m.balance(bob) - before.0, m.earned(bob)), (500, 0));
    m.holds_what_it_owes("at the end");
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn only_the_service_sets_the_rules_and_the_pot(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let a = Wrapper::push_from(&chain, alice);
    assert_eq!(
        err0(a.setPot(m.token, 1_000_000)),
        "only the service's own account sets the pot"
    );
    assert_eq!(
        err0(a.start(WINDOW, FRESH, PROOF_BLOCKS, easiest(), easiest(), 1, KEEP)),
        "only the service's own account starts mining"
    );
    let s = Wrapper::push_from(&chain, MINING);
    assert_eq!(
        err0(s.start(WINDOW, FRESH, PROOF_BLOCKS, easiest(), easiest(), 1, KEEP)),
        "mining has been started"
    );

    // A pot set now is the pot of windows that open from now on.
    let w = m.window_start();
    let h1 = m.prove(alice);
    s.setPot(m.token, 40).get()?;
    let w2 = m.window_start();
    let h2 = m.prove(alice);
    assert_eq!(
        (m.window(w).unwrap().pot, m.window(w2).unwrap().pot),
        (POT, 40)
    );
    // A pot of nothing pays nothing and still clears the proof.
    s.setPot(m.token, 0).get()?;
    let w3 = m.window_start();
    let h3 = m.prove(alice);
    m.close(w3);
    let before = m.earned(alice);
    for h in [h1, h2, h3] {
        assert_eq!(m.credit(h), "");
    }
    assert_eq!((m.earned(alice) - before, m.proofs().len()), (POT + 40, 0));
    let _ = err::<Hash>;
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn rules_that_cannot_be_kept_are_refused(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let s = Wrapper::push_from(&chain, MINING);
    let e = easiest();
    let refused = "rules that cannot be kept";
    // The freshness limit above a window; nothing for a window; a target of 0 or above the easiest; too much kept.
    assert_eq!(err0(s.start(16, 17, 60, e, e, 1, 10)), refused);
    assert_eq!(err0(s.start(0, 4, 60, e, e, 1, 10)), refused);
    assert_eq!(err0(s.start(16, 4, 0, e, e, 1, 10)), refused);
    assert_eq!(err0(s.start(16, 4, 8, [0; 32], e, 1, 10)), refused);
    assert_eq!(err0(s.start(16, 4, 8, [0xff; 32], e, 1, 10)), refused);
    assert_eq!(err0(s.start(16, 4, 8, e, e, 1, 1)), refused);
    assert_eq!(err0(s.start(16, 4, 8, e, e, 1, 4097)), refused);
    // Before it is started: no proof, no pot, no figure.
    chain.new_account(account!("alice"))?;
    let a = Wrapper::push_from(&chain, account!("alice"));
    assert_eq!(
        err(a.submit(
            Proof::Direct(DirectProof {
                header: vec![0; 80]
            }),
            [0; 32],
            account!("alice")
        )),
        "mining has not been started"
    );
    assert_eq!(err0(s.setPot(1, 1)), "mining has not been started");
    s.start(600, 300, 60, e, e, 1, 4096).get()?;
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn the_hash_rate_of_a_window(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let e = easiest();
    let first = m.state().first;

    // Before mining started, and a window that has not begun: NOT KEPT, which is not a rate of 0.
    assert_eq!(m.rate(first - 1), None);
    assert_eq!(m.rate(m.head().0 / WINDOW + 2), None);

    // No proof: 0, known. One proof, then several, in windows of the same target.
    let a = m.window_start();
    assert_eq!(
        m.rate(a).unwrap(),
        Rate {
            hashesPerBlock: [0; 32],
            target: e,
            proofs: 0,
            closed: false
        }
    );
    m.prove(alice);
    let one = m.rate(a).unwrap();
    assert_eq!(
        (one.hashesPerBlock, one.proofs, one.closed),
        (hash_rate(&e, 1, WINDOW), 1, false)
    );
    // 16 hashes a proof, one proof, 16 blocks: one hash a block.
    assert_eq!(one.hashesPerBlock[31], 1);
    let b = m.window_start();
    for _ in 0..7 {
        m.prove(alice);
    }
    m.close(b);
    let several = m.rate(b).unwrap();
    assert_eq!(
        (several.hashesPerBlock, several.proofs, several.closed),
        (hash_rate(&e, 7, WINDOW), 7, true)
    );
    assert_eq!(several.hashesPerBlock[31], 7);
    assert!(m.rate(a).unwrap().closed);

    // ACROSS A RETARGET: window B+2's target is two sevenths of B's (7 proofs where 2 were wanted);
    // one proof there is three and a half times the work of one in A: 56 hashes over 16 blocks,
    // rounded down.
    m.head_at((b + 2) * WINDOW);
    m.prove(alice);
    let harder = m.rate(b + 2).unwrap();
    assert_eq!(harder.target, mul_div(&e, 2, 7));
    assert_eq!(
        (harder.hashesPerBlock, harder.hashesPerBlock[31]),
        (hash_rate(&harder.target, 1, WINDOW), 3)
    );
    // A window nobody sent an action in, between kept ones: no proof, a rate of 0, known.
    m.head_at((b + 4) * WINDOW + 1);
    let skipped = m.rate(b + 3).unwrap();
    assert_eq!((skipped.hashesPerBlock, skipped.proofs), ([0; 32], 0));

    // AT THE BOUND: KEEP windows behind the window of the block being made is kept; one more is not.
    let now = m.status().current.blockNum / WINDOW;
    assert!(m.rate(now - KEEP).is_some());
    assert_eq!(m.rate(now - KEEP - 1), None);
    m.head_at((b + 2 + KEEP + 1) * WINDOW + 1);
    assert_eq!(
        m.rate(b + 2),
        None,
        "the figure is refused as soon as the window is out of the bound, row or no row"
    );
    m.prove(alice);
    assert!(
        m.window(b + 2).is_some(),
        "its row waits for its proof to be credited"
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn the_queries_give_the_work_and_what_waits(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let a = m.window_start();
    let h = m.prove(alice);
    chain.finish_block();
    // The work is the newest block the service NOTED: the one that was newest when the proof above was sent.
    let block = *m.noted().last().unwrap();
    let num = block_num(&block);
    let query = r#"query { rules { windowBlocks freshness proofBlocks chainNumber pot keep } work(account: "alice") { chainId chainNumber blockId blockNum headNum window target bits commitment freshThrough } noteDue waiting { edges { node { header window account payable } } } windows { edges { node { window proofs paid closed } } } hashRate(window: 0) { proofs } }"#;
    let reply: serde_json::Value = chain.graphql(MINING, query)?;
    let data = &reply["data"];
    assert_eq!(
        data["rules"],
        serde_json::json!({ "windowBlocks": WINDOW, "freshness": FRESH, "proofBlocks": PROOF_BLOCKS, "chainNumber": CHAIN_NUMBER, "pot": "1000", "keep": KEEP })
    );
    let work = &data["work"];
    let hex = mining_core::hex;
    assert_eq!(work["blockId"], hex(&block));
    assert_eq!(
        (work["blockNum"].as_u64(), work["window"].as_u64()),
        (Some(u64::from(num)), Some(u64::from(num / WINDOW)))
    );
    assert!(work["headNum"].as_u64().unwrap() >= u64::from(num));
    assert_eq!(work["commitment"], hex(&m.commit(&block, alice)));
    assert_eq!(
        (work["target"].as_str().unwrap(), work["bits"].as_u64()),
        (hex(&easiest()).as_str(), Some(0x200fffff))
    );
    assert_eq!(work["freshThrough"].as_u64(), Some(u64::from(num + FRESH)));
    // A proof made from the query's answer alone is taken.
    let block_id = mining_core::unhex32(work["blockId"].as_str().unwrap()).unwrap();
    let root = mining_core::unhex32(work["commitment"].as_str().unwrap()).unwrap();
    let target = mining_core::unhex32(work["target"].as_str().unwrap()).unwrap();
    m.submit(
        alice,
        Proof::Direct(DirectProof {
            header: mine_salted(&root, &target, 999),
        }),
        block_id,
        alice,
    )
    .unwrap();

    let waiting = &data["waiting"]["edges"];
    assert_eq!(waiting.as_array().unwrap().len(), 1);
    assert_eq!(
        waiting[0]["node"],
        serde_json::json!({ "header": hex(&h), "window": a, "account": "alice", "payable": false })
    );
    assert_eq!(
        data["windows"]["edges"][0]["node"],
        serde_json::json!({ "window": a, "proofs": 1, "paid": 0, "closed": false })
    );
    assert_eq!(data["hashRate"], serde_json::Value::Null);

    // Nothing noted is fresh any more: no work, and a note is due. Anyone sends it, and there is work again.
    for _ in 0..FRESH + 3 {
        chain.start_block();
    }
    chain.finish_block();
    let later: serde_json::Value = chain.graphql(
        MINING,
        r#"query { work(account: "alice") { blockId } noteDue }"#,
    )?;
    assert_eq!(
        later["data"],
        serde_json::json!({ "work": null, "noteDue": true })
    );
    let head = m.head().1;
    assert_eq!(err0(Wrapper::push_from(&chain, account!("bob")).note()), "");
    chain.finish_block();
    let again: serde_json::Value = chain.graphql(
        MINING,
        r#"query { work(account: "alice") { blockId } noteDue }"#,
    )?;
    assert_eq!(
        again["data"],
        serde_json::json!({ "work": { "blockId": hex(&head) }, "noteDue": false })
    );
    Ok(())
}

/// What the service holds, row by row, after a proof and after it is credited: printed, and bounded.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn what_a_proof_and_a_payment_write(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let prefix = psio::to_key(&MINING);
    // (table number, key bytes, value bytes) of each of the service's rows.
    let rows = || -> Vec<(u8, usize, usize)> {
        chain.finish_block();
        chain
            .database_rows(DbId::Service)
            .into_iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .map(|(key, value)| (key[prefix.len() + 1], key.len(), value))
            .collect()
    };
    let a = m.window_start();
    let before = rows();
    let h = m.prove(alice);
    let after = rows();
    println!("rows before a proof (table, key bytes, value bytes): {before:?}");
    println!("rows after the first proof of a window: {after:?}");
    m.prove(alice);
    println!("rows after the second: {:?}", rows());
    // One row a proof (table 2), one a window (1), the rules (0), the noted ids (3): nothing else.
    assert!(after.iter().all(|(table, _, _)| *table <= 3));
    assert_eq!(after.iter().filter(|(table, _, _)| *table == 2).count(), 1);
    let proof = after.iter().find(|(table, _, _)| *table == 2).unwrap();
    assert!(proof.1 <= 48 && proof.2 <= 48, "{proof:?}");
    let noted = after.iter().find(|(table, _, _)| *table == 3).unwrap();
    assert!(noted.2 <= 8 + 32 * mining_core::NOTED_MOST, "{noted:?}");
    m.close(a);
    assert_eq!(m.credit(h), "");
    let paid = rows();
    println!("rows after one of the two is credited: {paid:?}");
    assert_eq!(paid.iter().filter(|(table, _, _)| *table == 2).count(), 1);
    // WHAT A CREDIT WRITES BESIDE THAT: the account's one row (table 4) and the token's total (5), both small.
    for table in [4, 5] {
        let found: Vec<_> = paid.iter().filter(|(t, _, _)| *t == table).collect();
        assert_eq!(found.len(), 1, "table {table}: {paid:?}");
        assert!(found[0].1 <= 32 && found[0].2 <= 32, "{found:?}");
    }
    assert!(paid.iter().all(|(table, _, _)| *table <= 5));
    Ok(())
}

/// A bitcoin header with these bits (nothing else of it is read).
fn bitcoin_header(bits: u32) -> String {
    let mut header = [0u8; 80];
    header[72..76].copy_from_slice(&bits.to_le_bytes());
    mining_core::hex(&header)
}

#[psibase::test_case(packages("Tokens", "Mining"))]
fn with_no_bitcoin_relay_the_share_is_not_answered(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let a = m.window_start();
    m.prove(alice);
    // The rate is known; the share against bitcoin is NOT ANSWERED, which is not a share of 0.
    assert_eq!(m.rate(a).unwrap().proofs, 1);
    assert_eq!(Wrapper::push_from(&chain, alice).hashShare(a).get()?, None);
    // An account named btcrelay with no service behind it changes nothing.
    chain.new_account(account!("btcrelay"))?;
    assert_eq!(Wrapper::push_from(&chain, alice).hashShare(a).get()?, None);
    chain.finish_block();
    let reply: serde_json::Value = chain.graphql(MINING, &format!("query {{ hashShare(window: {a}) {{ partsPerBillion }} hashRate(window: {a}) {{ proofs }} }}"))?;
    assert_eq!(
        reply["data"],
        serde_json::json!({ "hashShare": null, "hashRate": { "proofs": 1 } })
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "MiningTest", "Mining"))]
fn the_share_of_bitcoins_hash_rate(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::chain::Share;
    let m = setup(&chain)?;
    let alice = account!("alice");
    let relay = mining_test_btcrelay::Wrapper::push_from(&chain, alice);
    let share = |window: u32| -> Option<Share> {
        Wrapper::push_from(&chain, account!("bob"))
            .hashShare(window)
            .get()
            .unwrap()
    };
    let a = m.window_start();
    m.prove(alice);
    m.prove(alice);
    let e = easiest();

    // A relay that is not set up, and one that holds no header at its tip: not answered.
    assert_eq!(share(a), None);
    relay.set(824_496, String::new()).get()?;
    assert_eq!(share(a), None);

    // The relay's newest header has bitcoin's bits of block 824,496. Two proofs at one hash in 16, in a
    // window of 16 blocks: two hashes a second, against 2^256 / (target + 1) / 600.
    relay.set(824_496, bitcoin_header(0x170674fa)).get()?;
    let bitcoin = mining_core::expand(0x170674fa);
    let got = share(a).unwrap();
    assert_eq!(
        (got.bitcoinHeight, got.bitcoinTarget, got.proofs, got.closed),
        (824_496, bitcoin, 2, false)
    );
    assert_eq!(
        got.partsPerBillion,
        mining_core::hash_share(&e, 2, WINDOW, &bitcoin)
    );
    assert_eq!(
        got.partsPerBillion, 0,
        "a faucet's two hashes a second beside bitcoin: below one part in a billion"
    );

    // A relay of a chain as easy as ours (a test network's): the figure is exact. Bitcoin's side is one
    // block of 16 hashes in 600 seconds; ours 2 proofs of 16 hashes in 16 seconds: 75 times.
    let easy_bits = mining_core::compact(&e);
    assert_eq!(mining_core::expand(easy_bits), {
        let mut t = [0u8; 32];
        t[..3].copy_from_slice(&[0x0f, 0xff, 0xff]);
        t
    });
    relay.set(7, bitcoin_header(easy_bits)).get()?;
    let got = share(a).unwrap();
    assert_eq!(got.bitcoinHeight, 7);
    assert_eq!(
        got.partsPerBillion,
        mining_core::hash_share(&e, 2, WINDOW, &mining_core::expand(easy_bits))
    );
    assert!(
        (74_999_000_000..=75_000_000_000).contains(&got.partsPerBillion),
        "{}",
        got.partsPerBillion
    );

    // A window with no proof: a share of 0, answered. A window not kept: not answered.
    let b = m.window_start();
    assert_eq!(share(b).unwrap().partsPerBillion, 0);
    assert_eq!(share(b + 5), None);
    assert_eq!(share(m.state().first - 1), None);

    chain.finish_block();
    let reply: serde_json::Value = chain.graphql(
        MINING,
        &format!("query {{ hashShare(window: {a}) {{ partsPerBillion bitcoinHeight proofs }} }}"),
    )?;
    assert_eq!(
        reply["data"]["hashShare"],
        serde_json::json!({ "partsPerBillion": got.partsPerBillion.to_string(), "bitcoinHeight": 7, "proofs": 2 })
    );
    Ok(())
}

// ---- startFaucet: what the package's own install scripts send ----------

fn faucet(chain: &Chain, sender: AccountNumber, pot: u64) -> Result<bool, String> {
    let sent = Wrapper::push_from(chain, sender).startFaucet(
        WINDOW,
        FRESH,
        PROOF_BLOCKS,
        easiest(),
        easiest(),
        CHAIN_NUMBER,
        KEEP,
        pot,
    );
    match sent.trace.error_text() {
        Some(error) => Err(plain(error)),
        None => Ok(sent.get().unwrap()),
    }
}

fn started(chain: &Chain) -> Option<State> {
    chain.open::<_, StateTable>().get_index_pk().get(&())
}

// FAULT: it aborts where the network bills in no token (a boot runs a
// package's postinstall before another package has made the token, and a
// chain may have none at all): the boot, or the install, would stop.
// Also: it starts mining with a token number of its own choosing.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn start_faucet_does_nothing_and_does_not_abort_where_the_network_bills_in_no_token(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    assert_eq!(faucet(&chain, MINING, POT), Ok(false));
    assert!(started(&chain).is_none());
    // Only the service's own account, as `start`.
    chain.new_account(account!("alice")).unwrap();
    assert_eq!(
        faucet(&chain, account!("alice"), POT),
        Err("only the service's own account starts mining".to_string())
    );
    // And `start` is still to be sent.
    Wrapper::push_from(&chain, MINING)
        .start(
            WINDOW,
            FRESH,
            PROOF_BLOCKS,
            easiest(),
            easiest(),
            CHAIN_NUMBER,
            KEEP,
        )
        .get()?;
    Ok(())
}

// FAULTS: mining started in a token that is not the network's; the
// service's account not accepting it, so that the pot's funding waits and
// nothing is paid; SENT AGAIN (an upgrade sends a package's scripts
// again) it aborts, which stops the install, or it sets the pot back to
// the script's figure over the one the operator set since.
#[psibase::test_case(packages("Genesis", "Mining"))]
fn start_faucet_starts_once_in_the_networks_token_and_again_changes_nothing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::virtual_server;
    let token = virtual_server::Wrapper::push_from(&chain, psibase::tester::PRODUCER_ACCOUNT)
        .get_billing_token()
        .get()?
        .expect("Genesis set the token the network bills in");
    // (The package's own postinstall has started it already, with the
    // package's rules, where Genesis was installed before this package;
    // where it was not, it is started here.)
    let by_package = started(&chain);
    if by_package.is_none() {
        assert_eq!(faucet(&chain, MINING, 1_000_000), Ok(true));
    }
    let state = started(&chain).expect("mining is started");
    assert_eq!(state.token, token);
    assert!(state.pot > 0);
    // The same rules sent again, as the package's script is at an upgrade.
    let again = |pot: u64| {
        Wrapper::push_from(&chain, MINING)
            .startFaucet(
                state.windowBlocks,
                state.freshness,
                state.proofBlocks,
                state.easiest,
                state.easiest,
                state.chainNumber,
                state.keep,
                pot,
            )
            .get()
    };
    assert!(!again(777)?);

    // The pot is funded by an ordinary payment to the service (here the
    // token's issuer releases some to it, as a producer asks), which
    // LANDS in its balance: the service's account accepted the token.
    genesis::Wrapper::push_from(&chain, psibase::tester::PRODUCER_ACCOUNT)
        .release(MINING, 5_000_000.into())
        .get()?;
    assert_eq!(
        // (An account's balance is told to the account.)
        tokens::Wrapper::push_from(&chain, MINING)
            .getBalance(token, MINING)
            .get()?
            .value,
        5_000_000
    );

    // The operator sets another pot; the scripts are sent again.
    Wrapper::push_from(&chain, MINING)
        .setPot(token, 250)
        .get()?;
    assert!(!again(1_000_000)?);
    let after = started(&chain).unwrap();
    assert_eq!((after.token, after.pot), (token, 250));
    assert_eq!(after.first, state.first);
    Ok(())
}

/// `startFaucet` as an upgraded package's script sends it: other rules.
fn upgraded(chain: &Chain, window: u32, freshness: u32, pot: u64) -> Result<bool, String> {
    let sent = Wrapper::push_from(chain, MINING).startFaucet(
        window,
        freshness,
        PROOF_BLOCKS,
        easiest(),
        easiest(),
        CHAIN_NUMBER,
        KEEP,
        pot,
    );
    match sent.trace.error_text() {
        Some(error) => Err(plain(error)),
        None => Ok(sent.get().unwrap()),
    }
}

// THE FAUCET'S RULES ARE CHANGED BY UPGRADING ITS PACKAGE: the package's
// script sends `startFaucet` at every install, with the rules of the
// code that is being installed.
// FAULTS: rules written once and never again, so that an upgrade's are
// ignored (what the first version did); a change that loses a proof taken
// before it, or its payment; a change that touches the pot the operator
// set; another length of window taken silently, which would give every
// window another number.
#[psibase::test_case(packages("Tokens", "Mining"))]
fn an_upgrade_changes_the_faucets_rules_and_proofs_taken_before_are_still_paid(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let m = setup(&chain)?;
    let alice = account!("alice");
    let refusal = "the block id is not a block of this chain within the freshness limit";
    let window = m.window_start();
    let before = m.prove(alice);
    let had = m.earned(alice);

    // The same rules again (the package installed again, unchanged): nothing.
    assert_eq!(upgraded(&chain, WINDOW, FRESH, 999), Ok(false));
    // Another length of window is refused, in words.
    assert_eq!(
        upgraded(&chain, WINDOW + 4, FRESH, 999),
        Err(
            "the length of a window is set once: windows are counted in it from block 0"
                .to_string()
        )
    );
    // A freshness above the window: refused as `start` refuses it.
    assert_eq!(
        upgraded(&chain, WINDOW, WINDOW + 1, 999),
        Err("rules that cannot be kept".to_string())
    );
    assert_eq!(m.state().freshness, FRESH);

    // THE UPGRADE: a shorter limit.
    const SHORT: u32 = 4;
    assert_eq!(upgraded(&chain, WINDOW, SHORT, 999), Ok(true));
    let state = m.state();
    assert_eq!(state.freshness, SHORT);
    assert_eq!(state.pot, POT, "the pot is the operator's");
    assert_eq!(m.proofs().len(), 1, "the proof taken before is still there");

    // The new limit applies: a block SHORT + 2 blocks old, which the old
    // limit took, is refused; one within the new limit is taken.
    let block = m.note();
    m.head_at(block_num(&block) + SHORT + 1);
    assert_eq!(
        m.submit(alice, m.direct_of(&block, alice, &easiest()), block, alice)
            .unwrap_err(),
        refusal
    );
    let fresh = m.note();
    m.submit(alice, m.direct_of(&fresh, alice, &easiest()), fresh, alice)
        .unwrap();

    // And back to a longer one (an upgrade again): taken at an age the
    // short limit refused.
    assert_eq!(upgraded(&chain, WINDOW, FRESH, 999), Ok(true));
    let block = m.note();
    m.head_at(block_num(&block) + SHORT + 1);
    m.submit(alice, m.direct_of(&block, alice, &easiest()), block, alice)
        .unwrap();

    // THE PROOF TAKEN BEFORE ANY OF IT IS CREDITED, its window's pot.
    m.close(window);
    assert_eq!(m.credit(before), "");
    assert!(m.earned(alice) > had, "the earlier proof was not credited");
    Ok(())
}
