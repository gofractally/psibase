//! The mining service on a simulated chain, with the real token and code
//! services: a round opened and its program installed, wins found here
//! with the reference and checked there by the program, who may install
//! a program, a round's two windows, the refusals, what a pot pays and
//! what is left in the tables.

#![allow(non_snake_case)]

use crate::tables::*;
use crate::{program_account, Wrapper, NOT_FILLED};
use powerplay_core::ui::PowerPlayUi;
use powerplay_core::{
    share, weight, window_of, Hash, Ticket, MAX_BATCH, MAX_WEIGHT, MIN_DIFFICULTY, WEIGHT_SCALE,
    WINDOW_SECONDS,
};
use powerplay_generator::reference::Reference;
use powerplay_generator::{generate, MAX_INPUTS, OUTPUT_BYTES};
use psibase::services::accounts::{self, NewAccountMode};
use psibase::services::setcode;
use psibase::services::token_types::Precision;
use psibase::services::tokens::{self, Address};
use psibase::*;
use serde_json::{json, Value};

const MINE: AccountNumber = Wrapper::SERVICE;
const POT: u64 = 1_000_000;

fn memo() -> Memo {
    Memo::new(String::new()).unwrap()
}

fn err<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    r: ChainResult<T>,
) -> String {
    r.trace.error_text().unwrap_or_default()
}

fn err0(r: ChainEmptyResult) -> String {
    r.trace.error_text().unwrap_or_default()
}

type Said = (Option<Vec<AccountNumber>>, PowerPlayUi);

struct T<'a> {
    chain: &'a Chain,
    token: u32,
}

impl T<'_> {
    /// The window of the block being built: what the next action sees.
    fn window(&self) -> u32 {
        window_of(self.seconds())
    }
    fn seconds(&self) -> u32 {
        self.chain
            .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
            .unwrap()
            .unwrap()
            .current
            .time
            .ticks()
    }
    /// A block is started in the first second of the window after this one.
    fn next_window(&self) -> u32 {
        let next = self.window() + 1;
        self.chain.start_block_after(MicroSeconds::from_ticks(
            i64::from(next * WINDOW_SECONDS - self.seconds()) * 1_000_000,
        ));
        assert_eq!(self.window(), next);
        next
    }
    fn state(&self) -> State {
        self.chain
            .open::<_, StateTable>()
            .get_index_pk()
            .get(&())
            .unwrap()
    }
    fn round(&self, window: u32) -> Option<Round> {
        self.chain
            .open::<_, RoundTable>()
            .get_index_pk()
            .get(&window)
    }
    fn rounds(&self) -> Vec<u32> {
        self.chain
            .open::<_, RoundTable>()
            .get_index_pk()
            .iter()
            .map(|round| round.window)
            .collect()
    }
    fn held(&self, window: u32, account: AccountNumber) -> Option<Held> {
        self.chain
            .open::<_, HeldTable>()
            .get_index_pk()
            .get(&(window, account))
    }
    fn earned(&self, account: AccountNumber) -> u64 {
        self.chain
            .open::<_, EarnedTable>()
            .get_index_pk()
            .get(&account)
            .map_or(0, |row| row.amount)
    }
    /// All the account was ever paid of a token.
    fn paid_of(&self, account: AccountNumber, token: u32) -> u64 {
        self.chain
            .open::<_, PaidTable>()
            .get_index_pk()
            .get(&(account, token))
            .map_or(0, |row| row.amount)
    }
    fn paid(&self, account: AccountNumber) -> u64 {
        self.paid_of(account, self.token)
    }
    fn owed(&self) -> u64 {
        self.chain
            .open::<_, OwedTable>()
            .get_index_pk()
            .get(&self.token)
            .map_or(0, |row| row.amount)
    }
    fn balance(&self, account: AccountNumber) -> u64 {
        tokens::Wrapper::push_from(self.chain, account)
            .getBalance(self.token, account)
            .get()
            .unwrap()
            .value
    }
    /// The hash of the code an account runs, if it runs any.
    fn code(&self, account: AccountNumber) -> Option<Hash> {
        self.chain
            .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(account))
            .unwrap()
            .map(|row| row.codeHash)
            .filter(|hash| *hash != [0; 32])
    }
    /// `sender` opens the round of this window: the window, and its row.
    fn open(&self, sender: AccountNumber) -> Round {
        let window = Wrapper::push_from(self.chain, sender).open().get().unwrap();
        self.round(window).unwrap()
    }
    /// The first `count` wins of `account` in a round from nonce `from`
    /// on, found with the reference: the nonces, and each one's weight.
    fn wins(
        &self,
        round: &Round,
        account: AccountNumber,
        from: u64,
        count: usize,
    ) -> Vec<(u64, u64)> {
        let ticket = Ticket {
            seed: round.seed,
            difficulty: round.difficulty,
            owner: account.value,
        };
        let mut reference = Reference::new(&round.seed, psibase::sha256);
        (from..)
            .filter_map(|nonce| {
                let (low, high) = reference.run(ticket.input(nonce));
                let won = weight(&ticket.digest(nonce, low, high), round.difficulty);
                (won != 0).then_some((nonce, won))
            })
            .take(count)
            .collect()
    }
    /// A nonce of `account` from `from` on that is no win in the round.
    fn miss(&self, round: &Round, account: AccountNumber, from: u64) -> u64 {
        let ticket = Ticket {
            seed: round.seed,
            difficulty: round.difficulty,
            owner: account.value,
        };
        let mut reference = Reference::new(&round.seed, psibase::sha256);
        (from..)
            .find(|nonce| {
                let (low, high) = reference.run(ticket.input(*nonce));
                weight(&ticket.digest(*nonce, low, high), round.difficulty) == 0
            })
            .unwrap()
    }
    /// `sender` sends nonces as its wins: the weight added, or the refusal.
    fn submit(&self, sender: AccountNumber, window: u32, nonces: &[u64]) -> Result<u64, String> {
        let r = Wrapper::push_from(self.chain, sender).submit(window, nonces.to_vec());
        match r.trace.error_text() {
            Some(error) => Err(error),
            None => Ok(r.get().unwrap()),
        }
    }
    /// Carol has a round credited to an account (anyone may): the refusal, or nothing.
    fn credit(&self, window: u32, account: AccountNumber) -> String {
        err0(Wrapper::push_from(self.chain, account!("carol")).credit(window, account))
    }
    fn claim(&self, account: AccountNumber) -> Result<u64, String> {
        let r = Wrapper::push_from(self.chain, account).claim();
        match r.trace.error_text() {
            Some(error) => Err(error),
            None => Ok(r.get().unwrap()),
        }
    }
    /// The account asks for all that is its own by now: the amount paid, or the refusal.
    fn collect(&self, account: AccountNumber) -> Result<u64, String> {
        let r = Wrapper::push_from(self.chain, account).collect();
        match r.trace.error_text() {
            Some(error) => Err(error),
            None => Ok(r.get().unwrap()),
        }
    }
    /// `account` wins once in the round, alone or not: the win's weight.
    fn win(&self, round: &Round, account: AccountNumber) -> u64 {
        let (nonce, weight) = self.wins(round, account, 0, 1)[0];
        assert_eq!(self.submit(account, round.window, &[nonce]), Ok(weight));
        weight
    }
    /// The service's UI events since they were last taken: who is sent each, and what it says.
    fn said(&self) -> Vec<Said> {
        self.chain
            .take_events()
            .iter()
            .filter(|e| e.service == MINE && e.kind == 0)
            .map(|e| {
                let event = unpack_event(&e.event).expect("a UI event");
                (
                    event.readers,
                    PowerPlayUi::decode(event.r#type, &event.data).expect("a declared event"),
                )
            })
            .collect()
    }
    /// What the query service answers anybody.
    fn ask(&self, text: &str) -> Value {
        self.chain.graphql(MINE, text).unwrap()
    }
    /// What it answers `user`, signed in to this app.
    fn ask_as(&self, user: AccountNumber, text: &str) -> Value {
        let token = self.chain.login(user, MINE).unwrap();
        self.chain.graphql_auth(MINE, text, &token).unwrap()
    }
    /// One transaction of these actions, in this order.
    fn push(&self, actions: Vec<Action>) -> TransactionTrace {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        self.chain.fill_tapos(&mut trx, 2);
        self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        })
    }
}

/// Alice, bob and carol; a token the service holds ten pots of; mining
/// started with that pot, the first round at `difficulty`. Alice and bob
/// let the token land; carol does not.
fn setup(chain: &Chain, difficulty: u8) -> Result<T<'_>, psibase::Error> {
    let (alice, bob, carol, issuer) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("mint"),
    );
    for account in [alice, bob, carol, issuer] {
        chain.new_account(account)?;
    }
    let t = tokens::Wrapper::push_from(chain, issuer);
    let token = t
        .create(Precision::new(4).unwrap(), (1_000 * POT).into())
        .get()?;
    t.mint(token, (100 * POT).into(), memo()).get()?;
    for account in [MINE, alice, bob] {
        let a = tokens::Wrapper::push_from(chain, account);
        a.accept(token).get()?;
        a.setState(token, 1).get()?;
    }
    t.transfer(
        token,
        Address::own(issuer),
        Address::own(MINE),
        (10 * POT).into(),
        memo(),
        vec![],
        tokens::TransferFlags::NONE,
        tokens::Terms::NONE,
    )
    .get()?;
    Wrapper::push_from(chain, MINE)
        .start(token, POT, difficulty)
        .get()?;
    let t = T { chain, token };
    // A tester's chain begins in 1970, in the window numbered 0, which
    // the service reads as no round at all: the tests run at a time a
    // chain can have, from the first second of a window. (A time that
    // is past whenever this runs: a tester's sign-in is dated by the
    // machine's clock, and is good for a chain that is behind it.)
    chain.start_block_after(MicroSeconds::from_ticks(1_700_000_000 * 1_000_000));
    t.next_window();
    t.said();
    Ok(t)
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn a_win_is_checked_by_calling_the_rounds_program_and_paid_from_the_pot(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    assert_eq!(
        err(Wrapper::push_from(&chain, alice).submit(1, vec![1])),
        "no such round"
    );

    // Bob opens the round of this window. Its program is installed on a
    // sub-account of the service that is no account of the chain's.
    let round = t.open(bob);
    let window = t.window();
    let program = program_account(MINE, window);
    assert_eq!(round.window, window);
    assert_eq!(round.difficulty, MIN_DIFFICULTY);
    // The program is stored as it is made, not compressed, and is known
    // by the hash of the stored bytes.
    assert_eq!(
        round.program,
        psibase::sha256(&psibase::code_not_compressed(&generate(&round.seed)))
    );
    assert_eq!(t.code(program), Some(round.program));
    assert_eq!(t.code(program_account(MINE, window + 1)), None);
    assert!(!accounts::Wrapper::push_from(&chain, alice)
        .exists(program)
        .get()?);
    assert_eq!((round.token, round.pot, round.wins), (t.token, POT, 0));
    assert_eq!(
        t.said(),
        vec![(
            None,
            PowerPlayUi::Round {
                window,
                seed: round.seed,
                difficulty: MIN_DIFFICULTY,
                program: round.program,
                token: t.token,
                pot: POT,
            }
        )]
    );
    // Asked again, it does nothing.
    assert_eq!(t.open(alice), round);
    assert_eq!(t.said(), vec![]);

    // Alice's first three wins, found here, are wins there.
    let wins = t.wins(&round, alice, 0, 3);
    let nonces: Vec<u64> = wins.iter().map(|(nonce, _)| *nonce).collect();
    let gained: u64 = wins.iter().map(|(_, won)| *won).sum();
    assert_eq!(
        t.submit(alice, window, &nonces[..2]),
        Ok(wins[0].1 + wins[1].1)
    );
    assert_eq!(t.submit(alice, window, &nonces[2..]), Ok(wins[2].1));
    let after = t.round(window).unwrap();
    assert_eq!(
        (after.weight, after.wins, after.early, after.holders),
        (gained, 3, 3, 1)
    );
    assert_eq!(after.finder, alice);
    assert_eq!(
        t.held(window, alice),
        Some(Held {
            window,
            account: alice,
            weight: gained,
            next: nonces[2] + 1,
        })
    );
    let said = t.said();
    assert_eq!(said.len(), 4);
    assert_eq!(
        said[2],
        (
            Some(vec![alice]),
            PowerPlayUi::Held {
                window,
                account: alice,
                weight: gained,
                next: nonces[2] + 1,
                token: t.token,
                pot: POT,
                total: gained,
            }
        )
    );
    assert_eq!(
        said[3],
        (
            None,
            PowerPlayUi::Total {
                window,
                weight: gained,
                wins: 3,
                best: after.best,
                finder: alice,
            }
        )
    );

    // A win is its account's: the same nonces are not bob's wins (the
    // chance that all three are is one in 4,096).
    assert_eq!(t.submit(bob, window, &nonces), Err("not a win".to_string()));
    // And it is paid once.
    assert_eq!(
        t.submit(alice, window, &nonces[2..]),
        Err("a nonce must be above the one before it".to_string())
    );

    // The round takes wins through the next window, and is shared after it.
    assert_eq!(t.credit(window, alice), "the round still takes wins");
    t.next_window();
    assert_eq!(t.credit(window, alice), "the round still takes wins");
    t.next_window();
    let before = (t.balance(alice), t.balance(MINE));
    assert_eq!(t.credit(window, alice), "");
    // Alone in the round, alice is credited the whole pot; no token has moved.
    assert_eq!((t.earned(alice), t.owed()), (POT, POT));
    assert_eq!((t.balance(alice), t.balance(MINE)), before);
    assert_eq!(t.held(window, alice), None);
    assert_eq!(
        t.said(),
        vec![
            (
                Some(vec![alice]),
                PowerPlayUi::Earned {
                    account: alice,
                    token: t.token,
                    amount: POT,
                }
            ),
            (
                Some(vec![alice]),
                PowerPlayUi::Held {
                    window,
                    account: alice,
                    weight: 0,
                    next: 0,
                    token: 0,
                    pot: 0,
                    total: 0,
                }
            ),
        ]
    );
    assert_eq!(
        t.credit(window, alice),
        "the account holds nothing in that round"
    );
    assert_eq!(
        t.claim(bob),
        Err("you have nothing earned to claim".to_string())
    );
    // (Credited is not paid.)
    assert_eq!(t.paid(alice), 0);
    assert_eq!(t.claim(alice), Ok(POT));
    assert_eq!(
        (t.balance(alice), t.balance(MINE)),
        (before.0 + POT, before.1 - POT)
    );
    assert_eq!((t.earned(alice), t.owed()), (0, 0));
    assert_eq!((t.paid(alice), t.paid(bob)), (POT, 0));
    assert_eq!(
        t.said(),
        vec![(
            Some(vec![alice]),
            PowerPlayUi::Paid {
                account: alice,
                token: t.token,
                paid: POT,
            }
        )]
    );
    Ok(())
}

/// What each action of a transaction answered.
fn answers(trace: &TransactionTrace) -> Vec<Vec<u8>> {
    assert_eq!(trace.error_text(), None);
    psio::from_pssz(&trace.action_traces.last().unwrap().raw_retval).unwrap()
}

/// The inputs of a call, and what the reference answers for them.
fn question(seed: &Hash, inputs: &[u64]) -> (Vec<u8>, Vec<u8>) {
    (
        inputs
            .iter()
            .flat_map(|input| input.to_le_bytes())
            .collect(),
        Reference::new(seed, psibase::sha256).call(inputs),
    )
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn the_program_on_the_node_answers_as_the_reference(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let alice = account!("alice");
    // Three rounds: three programs. Each is asked as anybody may ask it,
    // by an action of a transaction, and answers the action's sender.
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..3 {
        t.next_window();
        let round = t.open(alice);
        let program = program_account(MINE, round.window);
        let ask = |bytes: Vec<u8>| {
            t.push(vec![Action {
                sender: alice,
                service: program,
                method: MethodNumber::new(7),
                rawData: bytes,
            }])
        };
        // The ends of the range, then numbers of every size; one input,
        // then as many as a call may carry.
        let mut inputs = vec![0, u64::MAX, 1, 1 << 63];
        inputs.extend((0..MAX_INPUTS - 4).map(|i| random() >> (i % 64)));
        for count in [1, 2, MAX_INPUTS] {
            let (bytes, expected) = question(&round.seed, &inputs[..count]);
            assert_eq!(answers(&ask(bytes)), [expected.clone()]);
            assert_eq!(expected.len(), count * OUTPUT_BYTES);
        }
        // NOTHING IS KEPT: twice in one transaction, and after another
        // input, an answer is the same.
        let (first, expected_first) = question(&round.seed, &inputs[4..6]);
        let (second, expected_second) = question(&round.seed, &inputs[6..9]);
        let action = |bytes: &Vec<u8>| Action {
            sender: alice,
            service: program,
            method: MethodNumber::new(0),
            rawData: bytes.clone(),
        };
        let trace = t.push(vec![
            action(&first),
            action(&second),
            action(&first),
            action(&first),
        ]);
        assert_eq!(
            answers(&trace),
            [
                expected_first.clone(),
                expected_second,
                expected_first.clone(),
                expected_first
            ]
        );
        // What is no whole number of inputs is refused, and more than a
        // call may carry.
        for bad in [
            vec![],
            vec![0; 7],
            vec![0; 12],
            vec![0; (MAX_INPUTS + 1) * 8],
        ] {
            assert!(ask(bad).error.is_some());
        }
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn only_the_service_installs_a_rounds_program(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let round = t.open(alice);
    let window = round.window;
    let program = program_account(MINE, window);
    let wins = t.wins(&round, alice, 0, 2);

    // A program that says every number wins is not hard to write: this
    // one is the program of another seed, which is as good a stand-in.
    let other_module = generate(&[9; 32]);
    let other_size = other_module.len() as u32;
    let other = psibase::code_not_compressed(&other_module);
    let other_hash = psibase::sha256(&other);
    let consent = |sender, hash| setcode::Wrapper::pack_from(sender).authCode(program, hash, 0, 0);
    let install = |sender, code: &Vec<u8>| {
        setcode::Wrapper::pack_from(sender).setCode(program, 0, 0, other_size, code.clone())
    };

    // Bob cannot install it, cannot consent to it, and cannot use the
    // service's consent to another program for it.
    let no_consent = "sender must match service account, or the account must have authorised this code, with this vmType and vmVersion, (authCode) in this transaction";
    let not_bobs =
        "only the account itself, or the primary account of a sub-account, may authorise its code";
    let refused = |actions| t.push(actions).error_text().unwrap_or_default();
    assert_eq!(refused(vec![install(bob, &other)]), no_consent);
    assert_eq!(refused(vec![consent(bob, other_hash)]), not_bobs);
    assert_eq!(
        refused(vec![consent(bob, other_hash), install(bob, &other)]),
        not_bobs
    );
    assert_eq!(
        refused(vec![consent(MINE, round.program), install(bob, &other)]),
        no_consent
    );
    // Nor can he make the sub-account an account, to send as it.
    assert_eq!(
        refused(vec![accounts::Wrapper::pack_from(bob).newAccount(
            program,
            account!("auth-any"),
            NewAccountMode::RequireNew
        )]),
        "Subaccounts can only be created by the primary account"
    );
    assert_eq!(t.code(program), Some(round.program));
    assert_eq!(t.submit(alice, window, &[wins[0].0]), Ok(wins[0].1));

    // THE HASH IS COMPARED. Whoever controls the service's own account
    // can install anything there, as it can replace the service; a
    // program that is not the round's is not asked.
    assert_eq!(
        t.push(vec![consent(MINE, other_hash), install(MINE, &other)])
            .error_text(),
        None
    );
    assert_eq!(t.code(program), Some(other_hash));
    assert_eq!(
        t.submit(alice, window, &[wins[1].0]),
        Err("the round's program is not installed".to_string())
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn a_round_takes_wins_through_the_next_window_by_its_own_program(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let first = t.open(alice);
    let w = first.window;
    let early = t.wins(&first, alice, 0, 4);
    assert_eq!(t.submit(alice, w, &[early[0].0]), Ok(early[0].1));

    // The next window, before anybody opens its round: the round before
    // still takes wins, and there is no round of this window to win in.
    assert_eq!(t.next_window(), w + 1);
    assert_eq!(t.submit(alice, w, &[early[1].0]), Ok(early[1].1));
    assert_eq!(
        t.submit(alice, w + 1, &[1]),
        Err("no such round".to_string())
    );

    // Bob opens it. The two rounds' programs are on the two sub-accounts,
    // and a win of each round is checked by its own.
    let second = t.open(bob);
    assert_eq!(second.window, w + 1);
    assert_ne!(second.seed, first.seed);
    assert_ne!(program_account(MINE, w), program_account(MINE, w + 1));
    assert_eq!(t.code(program_account(MINE, w)), Some(first.program));
    assert_eq!(t.code(program_account(MINE, w + 1)), Some(second.program));
    let late = t.wins(&second, bob, 0, 2);
    // In one transaction: alice's late win of the first round, bob's of the second.
    assert_eq!(
        t.push(vec![
            Wrapper::pack_from(alice).submit(w, vec![early[2].0]),
            Wrapper::pack_from(bob).submit(w + 1, vec![late[0].0]),
        ])
        .error_text(),
        None
    );
    // A win of one round is none of the other (one chance in 16 that it
    // is, so three of them are tried).
    let strays: Vec<u64> = t
        .wins(&second, alice, early[2].0 + 1, 3)
        .iter()
        .map(|win| win.0)
        .collect();
    assert_eq!(t.submit(alice, w, &strays), Err("not a win".to_string()));
    let row = t.round(w).unwrap();
    // Three wins, of which one came in the round's own window.
    assert_eq!((row.wins, row.early), (3, 1));
    assert_eq!(t.round(w + 1).unwrap().wins, 1);

    // The window after: the first round is closed, whether or not the
    // round of this window is open, and its program is replaced when it is.
    assert_eq!(t.next_window(), w + 2);
    assert_eq!(
        t.submit(alice, w, &[early[3].0]),
        Err("the round takes no more wins".to_string())
    );
    assert_eq!(t.submit(bob, w + 1, &[late[1].0]), Ok(late[1].1));
    let third = t.open(alice);
    assert_eq!(t.code(program_account(MINE, w + 2)), Some(third.program));
    assert_eq!(program_account(MINE, w + 2), program_account(MINE, w));
    assert_eq!(
        t.submit(alice, w, &[early[3].0]),
        Err("the round takes no more wins".to_string())
    );
    let more = t.wins(&second, bob, late[1].0 + 1, 1);
    assert_eq!(t.submit(bob, w + 1, &[more[0].0]), Ok(more[0].1));
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn what_is_no_win_is_refused_whole(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let alice = account!("alice");
    let round = t.open(alice);
    t.said();
    let window = round.window;
    let found = t.wins(&round, alice, 0, MAX_BATCH + 1);
    let wins: Vec<u64> = found.iter().map(|win| win.0).collect();
    let miss = t.miss(&round, alice, wins[1] + 1);
    for (nonces, refusal) in [
        (vec![], "1 to 16 wins an action"),
        (wins.clone(), "1 to 16 wins an action"),
        // Out of order, twice the same, and the one number that is no nonce.
        (
            vec![wins[1], wins[0]],
            "a nonce must be above the one before it",
        ),
        (
            vec![wins[0], wins[0]],
            "a nonce must be above the one before it",
        ),
        (vec![u64::MAX], "a nonce must be above the one before it"),
        // One miss among wins: nothing of the action counts.
        (vec![wins[0], wins[1], miss], "not a win"),
        (vec![miss], "not a win"),
    ] {
        assert_eq!(t.submit(alice, window, &nonces), Err(refusal.to_string()));
    }
    assert_eq!(t.held(window, alice), None);
    assert_eq!(t.round(window).unwrap().wins, 0);
    assert_eq!(t.said(), vec![]);
    // Sixteen at once are taken.
    let weights: u64 = found[..MAX_BATCH].iter().map(|win| win.1).sum();
    assert_eq!(t.submit(alice, window, &wins[..MAX_BATCH]), Ok(weights));
    assert!(weights >= MAX_BATCH as u64 * WEIGHT_SCALE);
    assert!(weights <= MAX_BATCH as u64 * MAX_WEIGHT);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn a_pot_is_shared_by_weight_and_nothing_is_kept_of_a_paid_round(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let round = t.open(alice);
    let w = round.window;
    t.said();
    let mut weights = Vec::new();
    for (account, count) in [(alice, 3), (bob, 2), (carol, 1)] {
        let wins = t.wins(&round, account, 0, count);
        let nonces: Vec<u64> = wins.iter().map(|win| win.0).collect();
        let sum: u64 = wins.iter().map(|win| win.1).sum();
        assert_eq!(t.submit(account, w, &nonces), Ok(sum));
        weights.push(sum);
        // The account is told what it holds, with the round's pot and
        // the weight of everybody's wins so far: its share as it stands.
        assert_eq!(
            t.said()[0],
            (
                Some(vec![account]),
                PowerPlayUi::Held {
                    window: w,
                    account,
                    weight: sum,
                    next: nonces[count - 1] + 1,
                    token: t.token,
                    pot: POT,
                    total: weights.iter().sum(),
                }
            )
        );
    }
    let total: u64 = weights.iter().sum();
    let row = t.round(w).unwrap();
    assert_eq!((row.weight, row.wins, row.holders), (total, 6, 3));
    // The smallest digest of the six is the round's best, and its finder's.
    assert_ne!(row.best, [0xff; 32]);
    assert!([alice, bob, carol].contains(&row.finder));

    // The pot is changed: the round keeps the one it opened with.
    Wrapper::push_from(&chain, MINE)
        .setPot(t.token, 3 * POT)
        .get()?;
    assert_eq!(
        t.said(),
        vec![(
            None,
            PowerPlayUi::Pot {
                token: t.token,
                pot: 3 * POT
            }
        )]
    );
    t.next_window();
    let second = t.open(bob);
    assert_eq!((second.pot, t.round(w).unwrap().pot), (3 * POT, POT));
    t.next_window();
    t.said();

    let shares: Vec<u64> = weights.iter().map(|w| share(POT, *w, total)).collect();
    assert!(shares.iter().sum::<u64>() <= POT && shares.iter().sum::<u64>() + 3 > POT);
    assert_eq!(t.credit(w, alice), "");
    assert_eq!(t.credit(w, bob), "");
    assert_eq!((t.earned(alice), t.earned(bob)), (shares[0], shares[1]));
    assert_eq!(t.owed(), shares[0] + shares[1]);
    assert_eq!(t.round(w).unwrap().holders, 1);
    // The last share credited, the round's row is gone; the newest round's stays.
    assert_eq!(t.rounds(), vec![w, w + 1]);
    // (Nobody but the two was told anything so far.)
    assert!(t.said().iter().all(|(readers, _)| readers.is_some()));
    assert_eq!(t.credit(w, carol), "");
    assert_eq!(t.rounds(), vec![w + 1]);
    // And everybody is told that the round is gone, after carol is told hers.
    let said = t.said();
    assert_eq!(said.len(), 3);
    assert_eq!(said[2], (None, PowerPlayUi::Gone { window: w }));
    assert_eq!(t.credit(w, carol), "no such round");

    // Carol never let the token land: her claim is paid all the same,
    // and its one transfer waits for her in the token service.
    assert_eq!(t.claim(carol), Ok(shares[2]));
    assert_eq!((t.balance(carol), t.earned(carol)), (0, 0));
    assert_eq!(t.owed(), shares[0] + shares[1]);
    // Bob turns the token away: his claim fails whole in the token
    // service, what he earned is kept, and alice is not held up.
    tokens::Wrapper::push_from(&chain, bob)
        .setState(t.token, 2)
        .get()?;
    let before = (t.balance(bob), t.balance(MINE));
    assert!(t.claim(bob).is_err());
    assert_eq!(t.claim(alice), Ok(shares[0]));
    assert_eq!(
        (t.earned(bob), t.owed(), t.balance(bob), t.balance(MINE)),
        (shares[1], shares[1], before.0, before.1 - shares[0])
    );
    tokens::Wrapper::push_from(&chain, bob)
        .setState(t.token, 1)
        .get()?;
    assert_eq!(t.claim(bob), Ok(shares[1]));
    assert_eq!((t.balance(bob) - before.0, t.owed()), (shares[1], 0));
    Ok(())
}

const NOT_CLOSED: &str = "none of your rounds has closed yet";

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn collect_pays_what_the_blocks_time_says_is_closed_and_nothing_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let first = t.open(alice);
    let w = first.window;
    let (mine, his) = (t.win(&first, alice), t.win(&first, bob));
    let share_first = share(POT, mine, mine + his);

    // The round takes wins: nothing is collected, and the refusal leaves
    // everything as it was (it costs the sender nothing of the pot or of
    // what it holds).
    let before = (t.balance(alice), t.balance(MINE), t.held(w, alice));
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    assert_eq!(
        (t.balance(alice), t.balance(MINE), t.held(w, alice)),
        before
    );
    // In the window after its own it still takes wins. Alice wins in
    // that window's round too.
    t.next_window();
    let second = t.open(alice);
    let alone = t.win(&second, alice);
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    assert_eq!(
        (t.balance(alice), t.balance(MINE), t.earned(alice)),
        (before.0, before.1, 0)
    );

    // The first block of the window two after its own: the first round
    // is closed and paid, the second is left as it is.
    t.next_window();
    t.said();
    assert_eq!(t.collect(alice), Ok(share_first));
    assert_eq!(
        (t.balance(alice), t.balance(MINE), t.earned(alice), t.owed()),
        (before.0 + share_first, before.1 - share_first, 0, 0)
    );
    assert_eq!(t.held(w, alice), None);
    assert_eq!(t.held(w + 1, alice).map(|held| held.weight), Some(alone));
    // Alice is told what `credit` and `claim` tell; nobody else anything
    // (bob still holds his share of the round, so it is not gone).
    let gone = PowerPlayUi::Held {
        window: w,
        account: alice,
        weight: 0,
        next: 0,
        token: 0,
        pot: 0,
        total: 0,
    };
    let earned = PowerPlayUi::Earned {
        account: alice,
        token: t.token,
        amount: share_first,
    };
    let paid = PowerPlayUi::Paid {
        account: alice,
        token: t.token,
        paid: share_first,
    };
    assert_eq!(
        t.said(),
        vec![
            (Some(vec![alice]), earned),
            (Some(vec![alice]), gone),
            (Some(vec![alice]), paid),
        ]
    );
    assert_eq!(t.paid(alice), share_first);
    // Asked again at once: the second round still takes wins.
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    t.next_window();
    assert_eq!(t.collect(alice), Ok(POT));
    assert_eq!(t.held(w + 1, alice), None);
    // All she was ever paid: both payments. Bob's: nothing yet.
    assert_eq!((t.paid(alice), t.paid(bob)), (share_first + POT, 0));
    // Bob, who never asked, is paid his share of the first round whenever he does.
    assert_eq!(t.collect(bob), Ok(share(POT, his, mine + his)));
    assert_eq!(t.paid(bob), share(POT, his, mine + his));
    assert_eq!(t.collect(bob), Err(NOT_CLOSED.to_string()));
    Ok(())
}

/// BILLING ON, as the resource service's own tests turn it on: a billing
/// token of its own (not the pot's), the producer's buffer filled, and
/// fuel bought for each of `who`.
fn billing_on(chain: &Chain, who: &[AccountNumber]) {
    use psibase::services::tokens::{TokenSettings, STATE_ACCEPT};
    use psibase::services::virtual_server::{self, fuel_address};
    use psibase::tester::PRODUCER_ACCOUNT;
    type Billing = virtual_server::Wrapper;
    let (issuer, fees) = (account!("issuer"), account!("fees"));
    for name in [issuer, fees] {
        chain.new_account(name).unwrap();
    }
    let supply: u64 = 21_000_000_000_0000;
    let minted = tokens::Wrapper::push_from(chain, issuer);
    let token = minted
        .create(Precision::new(4).unwrap(), supply.into())
        .get()
        .unwrap();
    minted.mint(token, supply.into(), memo()).get().unwrap();
    // Billing takes only a token whose issuer gave up taking, freezing
    // and cancelling.
    for setting in [
        TokenSettings::UNRECALLABLE,
        TokenSettings::UNFREEZABLE,
        TokenSettings::UNCANCELLABLE,
    ] {
        minted.setTokenConf(token, setting).get().unwrap();
    }
    for account in [fees, PRODUCER_ACCOUNT] {
        let a = tokens::Wrapper::push_from(chain, account);
        a.accept(token).get().unwrap();
        a.setState(token, STATE_ACCEPT).get().unwrap();
    }
    let pay = |from: AccountNumber, to: Address, amount: u64| {
        tokens::Wrapper::push_from(chain, from)
            .transfer(
                token,
                Address::own(from),
                to,
                amount.into(),
                memo(),
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            )
            .get()
            .unwrap();
    };
    chain.finish_block();

    Billing::push(chain).init().get().unwrap();
    let session = chain.login(PRODUCER_ACCOUNT, Billing::SERVICE).unwrap();
    chain.finish_block();
    chain
        .propose::<Billing>(PRODUCER_ACCOUNT, Billing::SERVICE)
        .init_billing(fees, token)
        .get()
        .unwrap();
    let reply: Value = chain
        .graphql_auth(
            Billing::SERVICE,
            &format!(
                r#"query {{ userResources(account: "{PRODUCER_ACCOUNT}") {{ bufferCapacityUnits }} }}"#
            ),
            &session,
        )
        .unwrap();
    let buffer: u64 = reply["data"]["userResources"]["bufferCapacityUnits"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    pay(
        issuer,
        Address::own(PRODUCER_ACCOUNT),
        buffer + 100_000_0000,
    );
    pay(
        PRODUCER_ACCOUNT,
        fuel_address(PRODUCER_ACCOUNT, None),
        buffer,
    );
    chain
        .propose::<Billing>(PRODUCER_ACCOUNT, Billing::SERVICE)
        .enable_billing()
        .get()
        .unwrap();
    for account in who {
        pay(PRODUCER_ACCOUNT, fuel_address(*account, None), 10_000_0000);
    }
}

/// What `account` has to pay for its transactions with (its fuel, and
/// what it bought that has not become fuel yet), in the billing token's
/// smallest unit, asked by the account itself. A query: not billed.
fn fuel_of(chain: &Chain, account: AccountNumber) -> u64 {
    let billing = psibase::services::virtual_server::Wrapper::SERVICE;
    let session = chain.login(account, billing).unwrap();
    let reply: Value = chain
        .graphql_auth(
            billing,
            &format!(r#"query {{ userResources(account: "{account}") {{ balanceUnits }} }}"#),
            &session,
        )
        .unwrap();
    reply["data"]["userResources"]["balanceUnits"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap()
}

// FAULT: a press the service refuses is billed to the sender all the
// same, so asking before a round has closed costs fuel each time. Shown
// where the network bills (the resource service on); the same press,
// once it is taken, is billed like any transaction.
#[psibase::test_case(packages("Tokens", "PowerPlay", "VirtualServer", "StagedTx"))]
fn where_the_network_bills_a_refused_collect_costs_the_sender_no_fuel(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let alice = account!("alice");
    billing_on(&chain, &[alice]);
    let fuel = || fuel_of(&chain, alice);
    // What a transaction was billed to store, in billed bytes (added,
    // removed): the node's own count, the same from run to run.
    let stored = |trace: &TransactionTrace| {
        let settled = trace.storage_settled().expect("settled").user;
        (settled.objectiveAdded, settled.objectiveRemoved)
    };
    let bought = fuel();

    // Her own transactions are billed to her: a round opened, a win sent.
    let opening = Wrapper::push_from(&chain, alice).open();
    let round = t.round(opening.get()?).unwrap();
    let opened = fuel();
    let nonce = t.wins(&round, alice, 0, 1)[0].0;
    let sent = Wrapper::push_from(&chain, alice).submit(round.window, vec![nonce]);
    assert_eq!(sent.trace.error_text(), None);
    let before = fuel();
    assert!(
        opened < bought && before < opened,
        "{bought} {opened} {before}"
    );

    // The round still takes wins: refused, twice, and nothing was billed.
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    assert_eq!(fuel(), before);

    // Closed: the same press is taken, paid, and billed.
    t.next_window();
    t.next_window();
    let first = Wrapper::push_from(&chain, alice).collect();
    assert_eq!(first.get()?, POT);
    let after = fuel();
    assert!(after < before, "{before} {after}");

    // A later payment (another round of her own, closed): the row of all
    // she was ever paid is there already and is written again.
    let round = t.open(alice);
    t.win(&round, alice);
    t.next_window();
    t.next_window();
    let later = Wrapper::push_from(&chain, alice).collect();
    assert_eq!(later.get()?, POT);
    assert_eq!(t.paid(alice), 2 * POT);
    println!(
        "billed, in the billing token's smallest unit: a round opened {}; one win sent {}; a collect paid {}",
        bought - opened,
        opened - before,
        before - after
    );
    // The row of all she was ever paid, as the node counts it: written new
    // by her first payment, and again at the same size by every later one.
    let row = Paid {
        account: alice,
        token: t.token,
        amount: 2 * POT,
    };
    let key = psio::to_key(&(MINE, 5u16)).len()
        + psio::to_key(&0u8).len()
        + psio::to_key(&(alice, t.token)).len();
    let value = psio::to_pssz(&row).len();
    println!(
        "the row of all an account was paid: a key of {key} bytes, a value of {value}: {} billed bytes, once",
        psibase::storage_cost(key as u64, value as u64)
    );
    println!(
        "billed bytes (added, removed): a round opened {:?}; one win sent {:?}; a first collect {:?}; a later collect {:?}",
        stored(&opening.trace),
        stored(&sent.trace),
        stored(&first.trace),
        stored(&later.trace)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn collect_takes_eight_rounds_at_a_time_and_one_token(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, issuer) = (account!("alice"), account!("mint"));
    // Alice wins alone in nine rounds, one a window.
    let mut windows = Vec::new();
    for _ in 0..9 {
        let round = t.open(alice);
        t.win(&round, alice);
        windows.push(round.window);
        t.next_window();
    }
    // A tenth round is paid in another token.
    let m = tokens::Wrapper::push_from(&chain, issuer);
    let other = m
        .create(Precision::new(4).unwrap(), (1_000 * POT).into())
        .get()?;
    m.mint(other, (10 * POT).into(), memo()).get()?;
    for account in [MINE, alice] {
        let a = tokens::Wrapper::push_from(&chain, account);
        a.accept(other).get()?;
        a.setState(other, 1).get()?;
    }
    m.transfer(
        other,
        Address::own(issuer),
        Address::own(MINE),
        (2 * POT).into(),
        memo(),
        vec![],
        tokens::TransferFlags::NONE,
        tokens::Terms::NONE,
    )
    .get()?;
    Wrapper::push_from(&chain, MINE).setPot(other, POT).get()?;
    let tenth = t.open(alice);
    assert_eq!(tenth.token, other);
    t.win(&tenth, alice);
    t.next_window();
    t.next_window();

    // All ten are closed. The oldest eight are paid, in the first token.
    let before = t.balance(alice);
    assert_eq!(t.collect(alice), Ok(8 * POT));
    assert_eq!(t.balance(alice) - before, 8 * POT);
    assert!(windows[..8].iter().all(|w| t.held(*w, alice).is_none()));
    assert!(t.held(windows[8], alice).is_some() && t.held(tenth.window, alice).is_some());
    // Then the ninth: the tenth is in another token, and waits once more.
    assert_eq!(t.collect(alice), Ok(POT));
    assert!(t.held(tenth.window, alice).is_some());
    let had = tokens::Wrapper::push_from(&chain, alice)
        .getBalance(other, alice)
        .get()?
        .value;
    assert_eq!(t.collect(alice), Ok(POT));
    assert_eq!(
        tokens::Wrapper::push_from(&chain, alice)
            .getBalance(other, alice)
            .get()?
            .value
            - had,
        POT
    );
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    // All she was ever paid is kept a token.
    assert_eq!(
        (t.paid_of(alice, t.token), t.paid_of(alice, other)),
        (9 * POT, POT)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn a_share_the_balance_does_not_cover_waits(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, issuer) = (account!("alice"), account!("mint"));
    // A pot of more than the service holds.
    let holds = t.balance(MINE);
    Wrapper::push_from(&chain, MINE)
        .setPot(t.token, holds + 5)
        .get()?;
    let round = t.open(alice);
    let w = round.window;
    let wins = t.wins(&round, alice, 0, 1);
    assert_eq!(t.submit(alice, w, &[wins[0].0]), Ok(wins[0].1));
    t.next_window();
    t.next_window();
    assert_eq!(t.credit(w, alice), NOT_FILLED);
    assert_eq!((t.earned(alice), t.owed()), (0, 0));
    assert!(t.held(w, alice).is_some());
    tokens::Wrapper::push_from(&chain, issuer)
        .transfer(
            t.token,
            Address::own(issuer),
            Address::own(MINE),
            5u64.into(),
            memo(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()?;
    assert_eq!(t.credit(w, alice), "");
    assert_eq!(t.claim(alice), Ok(holds + 5));
    assert_eq!(t.balance(MINE), 0);
    Ok(())
}

/// Sends `amount` of the mining token from its issuer to the service.
fn fill(chain: &psibase::Chain, token: u32, amount: u64) -> Result<(), psibase::Error> {
    let issuer = account!("mint");
    tokens::Wrapper::push_from(chain, issuer)
        .transfer(
            token,
            Address::own(issuer),
            Address::own(MINE),
            amount.into(),
            memo(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()?;
    Ok(())
}

/// WHAT IS EARNED AND NOT YET CLAIMED IS SOMEBODY'S ALREADY: a share is
/// credited only where the balance covers it ON TOP of all of that.
#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn a_share_is_not_credited_from_what_another_has_earned_and_not_claimed(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    // Two rounds whose pots the service holds one of, and not both.
    let holds = t.balance(MINE);
    let pot = holds / 2 + 1;
    Wrapper::push_from(&chain, MINE)
        .setPot(t.token, pot)
        .get()?;
    let first = t.open(alice);
    t.win(&first, alice);
    t.next_window();
    let second = t.open(bob);
    t.win(&second, bob);
    t.next_window();
    t.next_window();
    // Alice is credited the first round's pot and does not claim it.
    assert_eq!(t.credit(first.window, alice), "");
    assert_eq!((t.earned(alice), t.owed()), (pot, pot));
    // The balance holds Bob's share by itself. It does not hold it and
    // what Alice has earned: he is not credited out of hers.
    assert!(t.balance(MINE) >= pot && t.balance(MINE) < 2 * pot);
    assert_eq!(t.credit(second.window, bob), NOT_FILLED);
    assert_eq!(t.collect(bob), Err(NOT_FILLED.to_string()));
    assert_eq!((t.earned(bob), t.owed()), (0, pot));
    assert!(t.held(second.window, bob).is_some());
    // One unit short of both is still short.
    fill(&chain, t.token, 1)?;
    assert_eq!(t.credit(second.window, bob), NOT_FILLED);
    // Filled to both: he is credited, and each is paid their own.
    fill(&chain, t.token, 1)?;
    assert_eq!(t.balance(MINE), 2 * pot);
    assert_eq!(t.credit(second.window, bob), "");
    assert_eq!((t.earned(bob), t.owed()), (pot, 2 * pot));
    assert_eq!(t.claim(alice), Ok(pot));
    assert_eq!(t.claim(bob), Ok(pot));
    assert_eq!((t.balance(MINE), t.owed()), (0, 0));
    Ok(())
}

/// ONE ROUND THE BALANCE DOES NOT COVER DOES NOT KEEP BACK THE OTHERS:
/// `collect` pays the rounds before it, and that round waits.
#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn collect_pays_the_rounds_the_balance_covers_and_the_rest_wait(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let alice = account!("alice");
    // Alice wins alone in three rounds. The service holds two of their
    // pots, and not the third.
    let holds = t.balance(MINE);
    let pot = holds / 3 + 1;
    Wrapper::push_from(&chain, MINE)
        .setPot(t.token, pot)
        .get()?;
    let mut windows = Vec::new();
    for _ in 0..3 {
        let round = t.open(alice);
        t.win(&round, alice);
        windows.push(round.window);
        t.next_window();
    }
    t.next_window();
    assert!(holds >= 2 * pot && holds < 3 * pot);
    // The first two are paid in one transfer; the third still waits.
    let before = t.balance(alice);
    assert_eq!(t.collect(alice), Ok(2 * pot));
    assert_eq!(t.balance(alice) - before, 2 * pot);
    assert_eq!((t.earned(alice), t.owed()), (0, 0));
    assert!(t.held(windows[0], alice).is_none() && t.held(windows[1], alice).is_none());
    assert!(t.held(windows[2], alice).is_some());
    assert_eq!(t.paid_of(alice, t.token), 2 * pot);
    // Nothing more can be paid until the pot is filled, and the refusal
    // says so: it is not "none of your rounds has closed yet".
    assert_eq!(t.collect(alice), Err(NOT_FILLED.to_string()));
    assert!(t.held(windows[2], alice).is_some());
    fill(&chain, t.token, pot - t.balance(MINE))?;
    assert_eq!(t.collect(alice), Ok(pot));
    assert_eq!((t.balance(MINE), t.paid_of(alice, t.token)), (0, 3 * pot));
    assert_eq!(t.collect(alice), Err(NOT_CLOSED.to_string()));
    Ok(())
}

/// THE TWO TOGETHER: what a `collect` pays stops where the balance no
/// longer covers the next round ON TOP of what another has earned and not
/// claimed. The balance holds two pots; one of them is Bob's already, so
/// Alice is paid one of her two rounds, and Bob's is still there for him.
#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn collect_stops_where_the_rest_of_the_balance_is_what_another_has_earned(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let holds = t.balance(MINE);
    let pot = holds / 3 + 1;
    Wrapper::push_from(&chain, MINE)
        .setPot(t.token, pot)
        .get()?;
    // Bob wins the first round alone, Alice the next two.
    let first = t.open(bob);
    t.win(&first, bob);
    t.next_window();
    let mut hers = Vec::new();
    for _ in 0..2 {
        let round = t.open(alice);
        t.win(&round, alice);
        hers.push(round.window);
        t.next_window();
    }
    t.next_window();
    assert!(holds >= 2 * pot && holds < 3 * pot);
    // Bob is credited his pot and does not claim it.
    assert_eq!(t.credit(first.window, bob), "");
    assert_eq!((t.earned(bob), t.owed()), (pot, pot));
    // The balance would cover both of Alice's rounds if Bob's pot were
    // counted as free. It is not: she is paid one, and the other waits.
    let before = t.balance(alice);
    assert_eq!(t.collect(alice), Ok(pot));
    assert_eq!(t.balance(alice) - before, pot);
    assert!(t.held(hers[0], alice).is_none() && t.held(hers[1], alice).is_some());
    assert_eq!((t.earned(alice), t.earned(bob), t.owed()), (0, pot, pot));
    assert_eq!(t.balance(MINE), holds - pot);
    // Nothing more of hers is paid out of his, however often she asks.
    assert_eq!(t.collect(alice), Err(NOT_FILLED.to_string()));
    assert_eq!((t.earned(bob), t.owed()), (pot, pot));
    // Bob's is there when he claims it.
    assert_eq!(t.claim(bob), Ok(pot));
    assert_eq!((t.balance(MINE), t.owed()), (holds - 2 * pot, 0));
    // What is left is less than a pot: hers waits until it is filled.
    assert_eq!(t.collect(alice), Err(NOT_FILLED.to_string()));
    fill(&chain, t.token, pot - t.balance(MINE))?;
    assert_eq!(t.collect(alice), Ok(pot));
    assert_eq!((t.balance(MINE), t.owed()), (0, 0));
    assert_eq!(
        (t.paid_of(alice, t.token), t.paid_of(bob, t.token)),
        (2 * pot, pot)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn a_rounds_difficulty_and_seed_come_from_the_round_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, 13)?;
    let alice = account!("alice");
    let first = t.open(alice);
    let w = first.window;
    assert_eq!(
        (first.difficulty, t.state().newest, t.state().before),
        (13, w, 0)
    );
    // (Mining was started at 13 and no round would be easier: the least
    // is put down, so that the rule is seen.)
    Wrapper::push_from(&chain, MINE).setLeast(4).get()?;
    // Nobody wins in it: the next round is three bits easier.
    t.next_window();
    let second = t.open(alice);
    assert_eq!(second.difficulty, 10);
    assert_eq!((t.state().newest, t.state().before), (w + 1, w));
    assert_eq!(t.rounds(), vec![w, w + 1]);
    // Two windows in which no round is opened, then one: three bits
    // easier for the round nobody won in, and a bit for each of the two.
    t.next_window();
    t.next_window();
    t.next_window();
    t.said();
    let third = t.open(alice);
    assert_eq!((third.window, third.difficulty), (w + 4, 5));
    // The round nobody held anything in went when the round after the
    // next was opened, and everybody is told so before the new round.
    assert_eq!(t.rounds(), vec![w + 1, w + 4]);
    let said = t.said();
    assert_eq!(said.len(), 2);
    assert_eq!(said[0], (None, PowerPlayUi::Gone { window: w }));
    assert!(matches!(said[1], (None, PowerPlayUi::Round { window, .. }) if window == w + 4));

    // More than half as many again as are wanted, in the round's own
    // window: a bit harder. The round after is seeded by its best.
    let wins: Vec<u64> = t
        .wins(&third, alice, 0, 48)
        .iter()
        .map(|win| win.0)
        .collect();
    for batch in wins.chunks(MAX_BATCH) {
        t.submit(alice, w + 4, batch).unwrap();
    }
    let third = t.round(w + 4).unwrap();
    t.next_window();
    // The newest block there is when the round is opened: the one before
    // the block the opening is in.
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap();
    let fourth = t.open(alice);
    assert_eq!(fourth.difficulty, 6);
    assert_eq!(t.rounds(), vec![w + 4, w + 5]);
    assert_eq!(
        fourth.seed,
        powerplay_core::round_seed(
            &status.chainId,
            w + 5,
            &status.head.unwrap().blockId,
            &third.best
        )
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn no_round_is_easier_than_the_least_the_service_sets(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, 13)?;
    let alice = account!("alice");
    assert_eq!(t.open(alice).difficulty, 13);
    // Nobody wins in it. By the wins alone the next round would be three
    // bits easier; it is no easier than mining was started at.
    t.next_window();
    assert_eq!(t.open(alice).difficulty, 13);

    assert_eq!(
        err0(Wrapper::push_from(&chain, alice).setLeast(4)),
        "only the service's own account sets the least difficulty"
    );
    for difficulty in [0, 3, 65] {
        assert_eq!(
            err0(Wrapper::push_from(&chain, MINE).setLeast(difficulty)),
            "a difficulty is 4 to 64"
        );
    }
    // Put down: the next round is as easy as the wins say, and no easier
    // than the least. The round already open keeps its own.
    Wrapper::push_from(&chain, MINE).setLeast(11).get()?;
    assert_eq!(t.round(t.state().newest).unwrap().difficulty, 13);
    t.next_window();
    assert_eq!(t.open(alice).difficulty, 11);
    // Put up, past where the rounds are: the next round is at it.
    Wrapper::push_from(&chain, MINE).setLeast(20).get()?;
    t.next_window();
    assert_eq!(t.open(alice).difficulty, 20);
    // Nothing is said of it to anybody: a round says its own difficulty.
    t.said();
    Wrapper::push_from(&chain, MINE).setLeast(4).get()?;
    assert_eq!(t.said(), vec![]);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn only_the_service_starts_mining_and_sets_the_pot(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    assert_eq!(
        err(Wrapper::push_from(&chain, alice).open()),
        "mining has not been started"
    );
    assert_eq!(
        err0(Wrapper::push_from(&chain, alice).start(1, POT, 12)),
        "only the service's own account starts mining"
    );
    assert_eq!(
        err(Wrapper::push_from(&chain, alice).startFaucet(POT, 12)),
        "only the service's own account starts mining"
    );
    assert_eq!(
        err0(Wrapper::push_from(&chain, MINE).setPot(1, POT)),
        "mining has not been started"
    );
    for difficulty in [0, 3, 65] {
        assert_eq!(
            err0(Wrapper::push_from(&chain, MINE).start(1, POT, difficulty)),
            "a difficulty is 4 to 64"
        );
    }
    assert_eq!(
        err0(Wrapper::push_from(&chain, MINE).setLeast(14)),
        "mining has not been started"
    );
    // This chain bills in no token: the package's own start did nothing, and says so.
    assert!(!Wrapper::push_from(&chain, MINE)
        .startFaucet(POT, 12)
        .get()?);
    let t = T {
        chain: &chain,
        token: 1,
    };
    assert_eq!(t.said(), vec![]);
    Wrapper::push_from(&chain, MINE).start(1, POT, 12).get()?;
    // Everybody is told what a round shares, from the start and at each change.
    assert_eq!(
        t.said(),
        vec![(None, PowerPlayUi::Pot { token: 1, pot: POT })]
    );
    assert_eq!(
        err0(Wrapper::push_from(&chain, MINE).start(1, POT, 12)),
        "mining has been started"
    );
    assert!(!Wrapper::push_from(&chain, MINE)
        .startFaucet(POT, 12)
        .get()?);
    assert_eq!(
        err0(Wrapper::push_from(&chain, alice).setPot(1, 2 * POT)),
        "only the service's own account sets the pot"
    );
    Wrapper::push_from(&chain, MINE).setPot(2, 2 * POT).get()?;
    assert_eq!(
        t.said(),
        vec![(
            None,
            PowerPlayUi::Pot {
                token: 2,
                pot: 2 * POT
            }
        )]
    );
    let state = chain
        .open::<_, StateTable>()
        .get_index_pk()
        .get(&())
        .unwrap();
    assert_eq!(
        state,
        State {
            token: 2,
            pot: 2 * POT,
            least: 12,
            newest: 0,
            before: 0,
        }
    );
    Ok(())
}

/// A number of an answer: as a number, or as the digits a large one is written in.
fn n(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("no number: {value}"))
}

/// The bytes of an answer: written as text, a list of their numbers.
fn bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("no bytes: {value}"))
        .iter()
        .map(|byte| n(byte) as u8)
        .collect()
}

const NOT_YOURS: &str = "this is answered to the account itself, signed in to PoWer Play";

/// THE QUERY SERVICE: what mining runs by and the rounds are answered to
/// anybody, as the tables hold them; what an account holds and has
/// earned is answered to that account, signed in to this app, and to
/// nobody else: not to another account, not to nobody, and not to the
/// account's session at another app, whose page asks through the node.
#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn the_queries_say_what_is_stored_and_an_accounts_own_to_it_alone(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let state = "query { state { token label precision pot newest before } }";
    let answer = t.ask(state);
    assert_eq!(
        answer["data"]["state"],
        json!({
            "token": t.token,
            "label": psibase::services::token_types::label(account!("mint"), None, t.token),
            "precision": 4,
            "pot": answer["data"]["state"]["pot"],
            "newest": 0,
            "before": 0,
        }),
        "{answer}"
    );
    assert_eq!(n(&answer["data"]["state"]["pot"]), POT);

    let round = t.open(bob);
    let w = round.window;
    let mine = t.wins(&round, alice, 0, 2);
    let theirs = t.wins(&round, bob, 0, 1);
    let (mine_weight, their_weight) = (mine[0].1 + mine[1].1, theirs[0].1);
    t.submit(alice, w, &[mine[0].0, mine[1].0]).unwrap();
    t.submit(bob, w, &[theirs[0].0]).unwrap();
    let row = t.round(w).unwrap();

    let answer = t.ask(&format!(
        "query {{ state {{ newest before }} rounds(windows: [{}, {w}]) {{ window seed difficulty program token pot weight wins best finder }} }}",
        w + 1
    ));
    let data = &answer["data"];
    assert_eq!(
        data["state"],
        json!({ "newest": w, "before": 0 }),
        "{answer}"
    );
    // In the order asked; nothing where no round was opened.
    assert_eq!(data["rounds"][0], Value::Null, "{answer}");
    let said = &data["rounds"][1];
    assert_eq!(
        (
            n(&said["window"]),
            bytes(&said["seed"]),
            n(&said["difficulty"]),
            bytes(&said["program"]),
            n(&said["token"]),
            n(&said["pot"]),
            n(&said["weight"]),
            n(&said["wins"]),
            bytes(&said["best"]),
            said["finder"].as_str().unwrap(),
        ),
        (
            u64::from(w),
            row.seed.to_vec(),
            u64::from(row.difficulty),
            row.program.to_vec(),
            u64::from(t.token),
            POT,
            mine_weight + their_weight,
            3,
            row.best.to_vec(),
            row.finder.to_string().as_str(),
        ),
        "{answer}"
    );
    let many: Vec<String> = (0..17).map(|window| window.to_string()).collect();
    let answer = t.ask(&format!(
        "query {{ rounds(windows: [{}]) {{ window }} }}",
        many.join(", ")
    ));
    assert_eq!(
        answer["errors"][0]["message"], "at most 16 rounds are read in one query",
        "{answer}"
    );

    // An account's own.
    let own = |of: &str, after: &str| {
        format!(
            r#"query {{ held(account: "{of}"{after}) {{ window weight next token pot total }} stakes(account: "{of}", windows: [{}, {w}]) {{ window weight next token pot total }} earned(account: "{of}") {{ token amount }} paid(account: "{of}") {{ token amount }} }}"#,
            w + 1
        )
    };
    let answer = t.ask_as(alice, &own("alice", ""));
    let held = answer["data"]["held"].as_array().expect("a list");
    assert_eq!(held.len(), 1, "{answer}");
    // By round, in the order asked: nothing where nothing is held.
    assert_eq!(
        answer["data"]["stakes"],
        json!([Value::Null, held[0]]),
        "{answer}"
    );
    assert_eq!(
        (
            n(&held[0]["window"]),
            n(&held[0]["weight"]),
            n(&held[0]["next"]),
            n(&held[0]["token"]),
            n(&held[0]["pot"]),
            n(&held[0]["total"]),
        ),
        (
            u64::from(w),
            mine_weight,
            mine[1].0 + 1,
            u64::from(t.token),
            POT,
            mine_weight + their_weight
        ),
        "{answer}"
    );
    assert_eq!(n(&answer["data"]["earned"]["amount"]), 0, "{answer}");
    assert_eq!(answer["data"]["paid"], json!([]), "{answer}");
    // From the window after one: nothing more.
    let answer = t.ask_as(alice, &own("alice", &format!(", after: {w}")));
    assert_eq!(answer["data"]["held"], json!([]), "{answer}");
    let answer = t.ask_as(
        alice,
        &format!(
            r#"query {{ stakes(account: "alice", windows: [{}]) {{ window }} }}"#,
            many.join(", ")
        ),
    );
    assert_eq!(
        answer["errors"][0]["message"], "at most 16 rounds are read in one query",
        "{answer}"
    );

    // Nobody else is told: another account, nobody, and another app.
    let refused = |who: &str, answer: &Value| {
        let errors = answer["errors"]
            .as_array()
            .unwrap_or_else(|| panic!("{who} is answered: {answer}"));
        assert_eq!(errors.len(), 4, "{who}: {answer}");
        for error in errors {
            assert_eq!(error["message"], NOT_YOURS, "{who}: {answer}");
        }
        assert!(
            ["held", "stakes", "earned", "paid"]
                .iter()
                .all(|field| answer["data"][*field].is_null()),
            "{who}: {answer}"
        );
    };
    refused("another account", &t.ask_as(bob, &own("alice", "")));
    refused("nobody", &t.ask(&own("alice", "")));
    // Alice signed in at another app, whose page asks through the node
    // (`/proxy/pwp/...` at that app's host).
    let elsewhere = account!("tokens");
    let session = chain.login(alice, elsewhere).unwrap();
    let body = HttpBody::graphql(&own("alice", ""));
    let passed_on: Value = chain
        .http(&HttpRequest {
            host: format!("{elsewhere}.psibase.io"),
            method: "POST".into(),
            target: format!("/proxy/{MINE}/graphql").into(),
            contentType: body.contentType,
            body: body.body,
            headers: vec![HttpHeader::new(
                "Authorization",
                &format!("Bearer {session}"),
            )],
        })
        .unwrap()
        .json()
        .unwrap();
    refused("another app's page", &passed_on);

    // Credited: nothing is held, and the share is earned.
    t.next_window();
    t.next_window();
    assert_eq!(t.credit(w, alice), "");
    let answer = t.ask_as(alice, &own("alice", ""));
    assert_eq!(answer["data"]["held"], json!([]), "{answer}");
    assert_eq!(
        answer["data"]["stakes"],
        json!([Value::Null, Value::Null]),
        "{answer}"
    );
    assert_eq!(
        (
            n(&answer["data"]["earned"]["token"]),
            n(&answer["data"]["earned"]["amount"])
        ),
        (
            u64::from(t.token),
            share(POT, mine_weight, mine_weight + their_weight)
        ),
        "{answer}"
    );
    // (Credited is not paid.)
    assert_eq!(answer["data"]["paid"], json!([]), "{answer}");
    // Paid: nothing is earned, and it is all she was ever paid.
    assert_eq!(
        t.claim(alice),
        Ok(share(POT, mine_weight, mine_weight + their_weight))
    );
    let answer = t.ask_as(alice, &own("alice", ""));
    assert_eq!(n(&answer["data"]["earned"]["amount"]), 0, "{answer}");
    let paid = answer["data"]["paid"].as_array().expect("a list");
    assert_eq!(
        paid.iter()
            .map(|row| (n(&row["token"]), n(&row["amount"])))
            .collect::<Vec<_>>(),
        vec![(
            u64::from(t.token),
            share(POT, mine_weight, mine_weight + their_weight)
        )],
        "{answer}"
    );
    Ok(())
}

/// The store's `listIfReady` as this package's install script sends it,
/// sent by the mining service; the error it failed with, if any. (The
/// store's own crate is not a dependency of the tests: the action is
/// named and its arguments packed here, the record of its four texts, as
/// packages/user/AppStore/service declares them.)
fn list_if_ready(
    chain: &Chain,
    folder: &str,
    name: &str,
    line: &str,
    category: &str,
) -> Option<String> {
    #[derive(psio::PsszPack)]
    struct ListIfReady {
        folder: String,
        name: String,
        line: String,
        category: String,
    }
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender: MINE,
            service: account!("appstore"),
            method: method!("listIfReady"),
            rawData: psio::to_pssz(&ListIfReady {
                folder: folder.into(),
                name: name.into(),
                line: line.into(),
                category: category.into(),
            })
            .into(),
        }],
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    chain.start_block();
    trace.error_text()
}

/// THE PACKAGE BRINGS THE WHOLE APP: its site (the page, the client
/// plugin, the page's miner and the store's listing), kept in Files and
/// served by the query service, and its row in the store, which it asks
/// for itself: ONE app, with its icon, its banner, its screenshots and
/// its terms. (The page's script and sheet are named by their content:
/// the document that names them is what is asked for here.)
#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn the_package_brings_its_site_and_lists_itself_in_the_store(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ask_for = |file: &str| {
        // Files keeps them compressed, so they are asked for as a browser asks.
        chain.http(&HttpRequest {
            host: "pwp.psibase.io".into(),
            method: "GET".into(),
            target: file.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new(
                "Accept-Encoding",
                "gzip, deflate, br, zstd",
            )],
        })
    };
    for (file, kind) in [
        ("/", "text/html"),
        ("/index.html", "text/html"),
        ("/client/client-plugin.wasm", "application/wasm"),
        ("/miner.wasm", "application/wasm"),
        ("/profile.json", "application/json"),
        ("/terms-of-service.md", "text/markdown"),
        ("/appstore/listing.md", "text/markdown"),
        ("/appstore/img/icon.svg", "image/svg+xml"),
        ("/appstore/img/banner.svg", "image/svg+xml"),
        ("/appstore/img/screenshot-1.jpg", "image/jpeg"),
    ] {
        let reply = ask_for(file)?;
        assert_eq!(reply.status, 200, "{file}");
        assert_eq!(reply.contentType, kind, "{file}");
    }
    // THE PAGE'S CONTENT POLICY is the site's own (../site-settings/_csp):
    // the page's background thread compiles the round's program, which the
    // default policy does not allow.
    let page = ask_for("/")?;
    let policy = page
        .headers
        .iter()
        .find(|header| header.matches("Content-Security-Policy"))
        .map(|header| String::from_utf8_lossy(header.value.as_bytes()).into_owned())
        .unwrap_or_default();
    assert!(
        policy.contains("script-src 'self' 'wasm-unsafe-eval';")
            && policy.contains("worker-src 'self';"),
        "{policy}"
    );
    // A path that is no file of the site, and is not the service's own.
    assert_eq!(chain.get(MINE, "/client/other.wasm")?.status, 404);
    // The queries are still the query service's own.
    assert_eq!(chain.get(MINE, "/pql-schema")?.status, 200);

    // THE STORE. The package's scripts send `appstore.listIfReady` as the
    // mining service, with the words of the listing's own profile.json. A
    // chain made for a test installs the package after its boot and stores
    // the site after the postinstall, so nothing is listed here yet; the
    // same action sent now is what the install script sends where the site
    // is there first.
    let profile: Value = serde_json::from_str(include_str!("../../listing/profile.json")).unwrap();
    let (name, line, category) = (
        profile["name"].as_str().unwrap(),
        profile["summary"].as_str().unwrap(),
        profile["category"].as_str().unwrap(),
    );
    let script = format!(
        r#"{{ sender = "pwp", service = "appstore", method = "listIfReady", data = {{ folder = "/site", name = "{name}", line = "{line}", category = "{category}" }} }}"#
    );
    assert_eq!(
        include_str!("../Cargo.toml").matches(&script).count(),
        2,
        "the postinstall and the postboot say the words of listing/profile.json: {script}"
    );
    let ask = r#"{ app(account: "pwp") { card { account name line category icon banner } about shots terms source } }"#;
    let before: Value = chain.graphql(account!("appstore"), ask).unwrap();
    assert_eq!(before["data"]["app"], Value::Null, "{before}");
    assert_eq!(list_if_ready(&chain, "/site", name, line, category), None);
    // (Words the store could never list are refused, so the action above
    // was read as the store reads it.)
    assert!(
        list_if_ready(&chain, "/site", name, line, "no such category")
            .is_some_and(|why| why.contains("not a category of the store"))
    );
    let listed: Value = chain.graphql(account!("appstore"), ask).unwrap();
    let app = &listed["data"]["app"];
    // The icon and the banner are drawings the store shows (AppStore/ICONS.md).
    assert_eq!(
        app["card"],
        json!({ "account": "pwp", "name": name, "line": line, "category": category, "icon": true, "banner": true }),
        "{listed}"
    );
    // The store reads its words from the site's own listing.
    assert!(
        app["about"]
            .as_str()
            .unwrap()
            .contains("Proof-of-work mining in WebAssembly, on a slot machine"),
        "{listed}"
    );
    assert!(
        app["terms"].as_str().unwrap().contains("Using PoWer Play"),
        "{listed}"
    );
    assert_eq!(app["shots"], json!([1, 2, 3]), "{listed}");
    assert_eq!(app["source"], profile["links"]["source"], "{listed}");
    // ONE APP: the package asks for one listing, the mining service's (its
    // two scripts, counted above), and the store lists nothing else of it.
    assert_eq!(
        include_str!("../Cargo.toml").matches("listIfReady").count()
            + include_str!("../../query-service/Cargo.toml")
                .matches("listIfReady")
                .count(),
        2
    );
    let all: Value = chain
        .graphql(
            account!("appstore"),
            r#"{ apps(first: 48) { edges { node { account } } } }"#,
        )
        .unwrap();
    assert_eq!(
        all["data"]["apps"]["edges"],
        json!([{ "node": { "account": "pwp" } }]),
        "{all}"
    );
    Ok(())
}

/// A REPORT, NOT A TEST OF A RULE: figures a reviewer asks for, printed.
/// The times are what this tester measured on the machine it ran on, a
/// whole transaction each; nothing here says what a network bills for
/// them. All it can fail on is an action that is refused.
#[psibase::test_case(packages("Tokens", "PowerPlay"))]
fn report_what_the_actions_take_in_this_tester(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain, MIN_DIFFICULTY)?;
    let alice = account!("alice");
    let micros = |trace: &TransactionTrace| -> i64 {
        assert_eq!(trace.error_text(), None);
        trace
            .action_traces
            .iter()
            .map(|action| action.total_time.ticks() / 1_000)
            .sum()
    };
    for _ in 0..4 {
        let opened = Wrapper::push_from(&chain, alice).open();
        let round = t.round(opened.get()?).unwrap();
        let wins: Vec<u64> = t
            .wins(&round, alice, 0, 1 + MAX_BATCH)
            .iter()
            .map(|win| win.0)
            .collect();
        let one = Wrapper::push_from(&chain, alice).submit(round.window, wins[..1].to_vec());
        let sixteen = Wrapper::push_from(&chain, alice).submit(round.window, wins[1..].to_vec());
        println!(
            "a round opened (its program made and installed, {} bytes): {} us; 1 win checked: {} us; 16 wins checked: {} us",
            generate(&round.seed).len(),
            micros(&opened.trace),
            micros(&one.trace),
            micros(&sixteen.trace),
        );
        t.next_window();
    }
    t.next_window();
    let credited = Wrapper::push_from(&chain, alice).credit(t.state().newest, alice);
    let claimed = Wrapper::push_from(&chain, alice).claim();
    println!(
        "a round credited: {} us; a claim paid: {} us",
        micros(&credited.trace),
        micros(&claimed.trace)
    );
    Ok(())
}
