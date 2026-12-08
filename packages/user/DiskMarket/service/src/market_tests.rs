//! The market on a simulated chain, with the real token ledger and a
//! stand-in for `vserver`'s index (`t-diskidx`): the chain against the
//! model over a random sequence, the token ledger's rows against the
//! market's own figures, the queries, and who may do what.

#![allow(non_snake_case)]

use crate::tables::*;
use crate::{book, funds_of, Withdrawn, Wrapper, FUNDS_TERMS, MARKET};
use disk_market_core::exec::{Action, Outcome};
use disk_market_core::model::{random_step, Rng, World};
use disk_market_core::{self as core, Rules, UNIT};
use psibase::services::token_types::Precision;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::services::transact::Wrapper as Transact;
use psibase::*;
use serde_json::Value;

const INDEX: AccountNumber = account!("t-diskidx");
const ISSUER: AccountNumber = account!("mint");
const FEES: AccountNumber = account!("fees");
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");
const DAVE: AccountNumber = account!("dave");
const MB: u64 = UNIT;
/// A period, in the tests: 20 blocks.
const PERIOD: u32 = 20;

struct Fixture<'a> {
    chain: &'a Chain,
    token: u32,
}

fn err<T: std::fmt::Debug>(result: Result<T, anyhow::Error>) -> String {
    format!("{:#}", result.unwrap_err())
}

impl Fixture<'_> {
    /// The index and the spot price `vserver` would report.
    fn set_index(&self, index: u64) {
        t_diskindex::Wrapper::push_from(self.chain, INDEX).set(index, index).get().unwrap();
    }
    /// What the token ledger holds at an address, asked by one of its parties.
    fn at(&self, asker: AccountNumber, address: Address) -> u64 {
        Tokens::push_from(self.chain, asker).getEscrow(self.token, address).get().unwrap().amount.value
    }
    fn funds(&self, user: AccountNumber) -> u64 {
        self.at(user, funds_of(user))
    }
    /// Everything the market holds, as the ledger has it.
    fn book(&self) -> u64 {
        self.at(MARKET, book())
    }
    fn balance(&self, user: AccountNumber) -> u64 {
        Tokens::push_from(self.chain, user).getBalance(self.token, user).get().unwrap().value
    }
    /// The account's own transfer from its balance into its funds here.
    fn deposit(&self, user: AccountNumber, amount: u64) {
        Tokens::push_from(self.chain, user).transfer(self.token, Address::own(user), funds_of(user), amount.into(), "".into(), vec![], 0, FUNDS_TERMS).get().unwrap();
    }
    fn market(&self) -> Market {
        self.chain.open::<_, MarketTable>().get_index_pk().get(&()).unwrap_or_default()
    }
    fn period(&self) -> Period {
        self.chain.open::<_, PeriodTable>().get_index_pk().get(&()).unwrap_or_default()
    }
    fn position(&self, user: AccountNumber) -> Position {
        self.chain.open::<_, PositionTable>().get_index_pk().get(&user).unwrap_or(Position { account: user, ..Position::default() })
    }
    fn positions(&self) -> Vec<Position> {
        self.chain.open::<_, PositionTable>().get_index_pk().iter().collect()
    }
    fn settlements(&self) -> Vec<Settlement> {
        self.chain.open::<_, SettlementTable>().get_index_pk().iter().collect()
    }
    /// The block being made and its time in seconds, as an action sees them.
    fn block(&self) -> (u32, u32) {
        let trace = self.chain.run_action(RunMode::RPC, false, Transact::pack_from(ALICE).currentBlock());
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
        let header: BlockHeader = psio::from_pssz(&trace.action_traces[0].raw_retval).unwrap();
        (header.blockNum, header.time.floor::<psibase::psio::time::Seconds>().ticks() as u32)
    }
    /// Blocks pass until the period's last block is behind.
    fn end_period(&self) {
        let end = self.period().end_block;
        while self.block().0 <= end {
            self.chain.start_block();
        }
    }
    fn act(&self, who: AccountNumber, action: Action) -> Result<Outcome, anyhow::Error> {
        let m = Wrapper::push_from(self.chain, who);
        Ok(match action {
            Action::Make { units } => Outcome::Amount(m.make(units).get()?),
            Action::Unmake { units } => Outcome::Amount(m.unmake(units).get()?),
            Action::BuyLong { units, max_cost } => Outcome::Amount(m.buy_long(units, max_cost).get()?),
            Action::SellLong { units, min_proceeds } => Outcome::Amount(m.sell_long(units, min_proceeds).get()?),
            Action::BuyShort { units, max_cost } => Outcome::Amount(m.buy_short(units, max_cost).get()?),
            Action::SellShort { units, min_proceeds } => Outcome::Amount(m.sell_short(units, min_proceeds).get()?),
            Action::Fund { amount, min_shares } => Outcome::Amount(m.fund(amount, min_shares).get()?),
            Action::Subsidize { amount } => Outcome::Amount(m.subsidize(amount).get()?),
            Action::Withdraw { shares } => {
                let w = m.withdraw(shares).get()?;
                Outcome::Withdrawn(core::Withdrawn { tokens: w.tokens, long: w.long, short: w.short })
            }
            Action::Settle => {
                m.settle().get()?;
                Outcome::Nothing
            }
            Action::Roll { account } => {
                m.roll(AccountNumber::new(account)).get()?;
                Outcome::Nothing
            }
            Action::Start => {
                m.start().get()?;
                Outcome::Nothing
            }
        })
    }
}

/// A chain with a billing token, the stand-in index at 10,000 a MB (so
/// the first cap is 40,000), periods of 20 blocks, the market started,
/// and five accounts with 5,000,000 tokens each in their funds here.
fn setup(chain: &Chain) -> Result<Fixture<'_>, psibase::Error> {
    setup_with(chain, PERIOD)
}

/// The same, with periods of `period` blocks.
fn setup_with(chain: &Chain, period: u32) -> Result<Fixture<'_>, psibase::Error> {
    for account in [ISSUER, FEES, ALICE, BOB, CAROL, DAVE] {
        chain.new_account(account)?;
    }
    let t = Tokens::push_from(chain, ISSUER);
    let token = t.create(Precision::new(4).unwrap(), 1_000_000_000_000.into()).get()?;
    t.mint(token, 100_000_000.into(), "".into()).get()?;
    for account in [FEES, ALICE, BOB, CAROL, DAVE] {
        let a = Tokens::push_from(chain, account);
        a.accept(token).get()?;
        a.setState(token, 1).get()?;
        t.transfer(token, Address::own(ISSUER), Address::own(account), 6_000_000.into(), "".into(), vec![], 0, 0).get()?;
    }
    t_diskindex::Wrapper::push_from(chain, INDEX).setup(token, FEES).get()?;
    t_diskindex::Wrapper::push_from(chain, INDEX).set(10_000, 10_000).get()?;
    Wrapper::push_from(chain, MARKET).set_params(Params { period_blocks: period, vserver: INDEX, ..Params::default() }).get()?;
    let f = Fixture { chain, token };
    // Before the market starts nobody can deposit: the funds' kind is
    // not offered yet. Anyone starts it.
    assert!(Tokens::push_from(chain, ALICE).transfer(token, Address::own(ALICE), funds_of(ALICE), 1.into(), "".into(), vec![], 0, FUNDS_TERMS).get().is_err());
    Wrapper::push_from(chain, DAVE).start().get()?;
    for account in [FEES, ALICE, BOB, CAROL, DAVE] {
        f.deposit(account, 5_000_000);
    }
    Ok(f)
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn the_account_name_and_the_addresses(chain: Chain) -> Result<(), psibase::Error> {
    assert_eq!(MARKET.to_string(), "diskmarket");
    assert_eq!(Wrapper::SERVICE, MARKET);
    assert_eq!((crate::FUNDS_TERMS, crate::BOOK_TERMS), (0x23, 0x21));
    // The client plugin packs an action's arguments as a tuple, and an
    // account as its number: the same bytes as the service's own packing.
    assert_eq!(Wrapper::pack().buy_long(7, 9).rawData.to_vec(), psio::to_pssz(&(7u64, 9u64)));
    assert_eq!(Wrapper::pack().fund(7, 0).rawData.to_vec(), psio::to_pssz(&(7u64, 0u64)));
    assert_eq!(Wrapper::pack().make(7).rawData.to_vec(), psio::to_pssz(&(7u64,)));
    assert_eq!(Wrapper::pack().roll(ALICE).rawData.to_vec(), psio::to_pssz(&(ALICE.value,)));
    assert_eq!(Wrapper::pack().start().rawData.to_vec(), psio::to_pssz(&()));
    let f = setup(&chain)?;
    assert_eq!(f.period().number, 1);
    assert_eq!(f.period().token, f.token);
    assert_eq!(f.period().k, 40_000);
    assert_eq!(f.period().end_block - f.period().start_block, PERIOD - 1);
    assert_eq!((f.funds(ALICE), f.balance(ALICE), f.book()), (5_000_000, 1_000_000, 0));
    Ok(())
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn a_pair_is_made_and_unmade_for_the_cap_in_the_token_ledger(chain: Chain) -> Result<(), psibase::Error> {
    let f = setup(&chain)?;
    let m = Wrapper::push_from(&chain, ALICE);
    // 2.5 MB of pairs at a cap of 40,000 a MB: 100,000 tokens.
    assert_eq!(m.make(2_500_000).get()?, 100_000);
    assert_eq!((f.funds(ALICE), f.book()), (4_900_000, 100_000));
    assert_eq!(f.position(ALICE), Position { account: ALICE, long: 2_500_000, short: 2_500_000, shares: 0, period: 1 });
    assert_eq!(f.market().pairs, 2_500_000);
    assert!(err(m.unmake(2_500_001).get()).contains(core::NOT_HELD_PAIR));
    assert_eq!(m.unmake(2_500_000).get()?, 100_000);
    assert_eq!((f.funds(ALICE), f.book()), (5_000_000, 0));
    assert!(f.positions().is_empty());
    // She takes her funds out with her own transfer: nothing of the
    // market's is involved.
    Tokens::push_from(&chain, ALICE).transfer(f.token, funds_of(ALICE), Address::own(ALICE), 5_000_000.into(), "".into(), vec![], 0, 0).get()?;
    assert_eq!((f.funds(ALICE), f.balance(ALICE)), (0, 6_000_000));
    // With no funds here, nothing is made.
    assert!(m.make(MB).get().is_err());
    Ok(())
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn trades_with_the_pool_keep_three_percent_and_the_ledger_agrees(chain: Chain) -> Result<(), psibase::Error> {
    let f = setup(&chain)?;
    // Alice funds the pool with 1,000,000: 20 MB of pairs (800,000) and
    // 200,000 tokens against their LONG: the index, 10,000 a MB.
    assert_eq!(Wrapper::push_from(&chain, ALICE).fund(1_000_000, 0).get()?, 1_000_000);
    assert_eq!(f.market(), Market { pairs: 20 * MB, pool_tokens: 200_000, pool_long: 20 * MB, pool_short: 20 * MB, shares: 1_000_000, subsidy_shares: 0, owed: 0, fees: 0 });
    assert_eq!(f.book(), 1_000_000);
    let (bob, carol) = (Wrapper::push_from(&chain, BOB), Wrapper::push_from(&chain, CAROL));
    // The four trades of the arithmetic test, to the token.
    assert!(err(bob.buy_long(MB, 10_842).get()).contains(core::COSTS_MORE));
    assert_eq!(bob.buy_long(MB, 10_843).get()?, 10_843);
    assert_eq!(carol.buy_short(MB, 29_775).get()?, 29_775);
    assert!(err(bob.sell_long(MB, 9_267).get()).contains(core::PAYS_LESS));
    assert_eq!(bob.sell_long(MB, 9_266).get()?, 9_266);
    assert_eq!(carol.sell_short(MB, 30_144).get()?, 30_144);
    assert_eq!(f.market(), Market { pairs: 20 * MB, pool_tokens: 201_208, pool_long: 20 * MB, pool_short: 20 * MB, shares: 1_000_000, subsidy_shares: 0, owed: 0, fees: 1_208 });
    // The traders are out the pool's four fees, 316 + 317 + 287 + 288,
    // and the ledger holds them for the market.
    assert_eq!(f.funds(BOB) + f.funds(CAROL), 10_000_000 - 1_208);
    assert_eq!(f.book(), 1_001_208);
    assert!(f.positions().iter().all(|p| p.account == ALICE));
    Ok(())
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn a_settlement_pays_through_the_ledger_and_a_share_is_withdrawn_in_kind(chain: Chain) -> Result<(), psibase::Error> {
    let f = setup(&chain)?;
    Wrapper::push_from(&chain, ALICE).fund(1_000_000, 0).get()?;
    Wrapper::push_from(&chain, BOB).make(9 * MB).get()?;
    Wrapper::push_from(&chain, CAROL).buy_long(5 * MB, u64::MAX).get()?;
    let book = f.book();
    // The period ends with the index at 12,000. Settling early is refused.
    assert!(err(Wrapper::push_from(&chain, DAVE).settle().get()).contains(core::NOT_OVER));
    f.end_period();
    f.set_index(12_000);
    Wrapper::push_from(&chain, DAVE).settle().get()?;
    let s = f.settlements();
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].period, s[0].index, s[0].k, s[0].k_next), (1, 12_000, 40_000, 48_000));
    assert!(s[0].time > 0);
    assert_eq!((f.period().number, f.period().k), (2, 48_000));
    // Nothing left the market yet: what holders are paid is owed.
    assert_eq!(f.book(), book);
    let m = f.market();
    assert_eq!(m.owed + m.pool_tokens + core::collateral(m.pairs, 48_000).unwrap(), book);
    // Bob's 9 MB of each keep 7/9: 7 MB. His LONG is paid 24,000 (worth
    // 108,000, keeps 84,000); his SHORT keeps all its worth.
    let before = f.funds(BOB);
    Wrapper::push_from(&chain, DAVE).roll(BOB).get()?;
    assert_eq!(f.position(BOB), Position { account: BOB, long: 7 * MB, short: 7 * MB, shares: 0, period: 2 });
    assert_eq!(f.funds(BOB) - before, 24_000);
    // Carol's is paid at her next action.
    let before = f.funds(CAROL);
    let made = Wrapper::push_from(&chain, CAROL).make(1).get()?;
    assert_eq!(f.position(CAROL).long, 5 * MB * 7 / 9 + 1);
    // 5 MB worth 60,000, of which 2/9 are paid: 13,333.3.
    assert_eq!(f.funds(CAROL) + made - before, 13_333);
    let m = f.market();
    assert_eq!(f.book(), m.owed + m.pool_tokens + core::collateral(m.pairs, 48_000).unwrap());
    // The pool is short what Carol holds long; Alice, its only funder,
    // takes all of it out: tokens, and the SHORT nothing offsets in kind.
    assert!(m.pool_short > m.pool_long);
    let w: Withdrawn = Wrapper::push_from(&chain, ALICE).withdraw(1_000_000).get()?;
    assert_eq!((w.long, w.short), (0, m.pool_short - m.pool_long));
    assert_eq!(f.position(ALICE), Position { account: ALICE, long: 0, short: w.short, shares: 0, period: 2 });
    assert_eq!(f.funds(ALICE), 4_000_000 + w.tokens);
    let m = f.market();
    assert_eq!((m.pool_tokens, m.pool_long, m.pool_short, m.shares), (0, 0, 0, 0));
    assert_eq!(f.book(), m.owed + core::collateral(m.pairs, 48_000).unwrap());
    Ok(())
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn only_the_fee_receiver_subsidizes_and_only_the_service_sets_parameters(chain: Chain) -> Result<(), psibase::Error> {
    let f = setup(&chain)?;
    Wrapper::push_from(&chain, ALICE).fund(1_000_000, 0).get()?;
    assert!(err(Wrapper::push_from(&chain, BOB).subsidize(50_000).get()).contains("only the account that receives the network's fees"));
    assert_eq!(Wrapper::push_from(&chain, FEES).subsidize(50_000).get()?, 50_000);
    let m = f.market();
    assert_eq!((m.shares, m.subsidy_shares), (1_050_000, 50_000));
    assert_eq!((f.funds(FEES), f.book()), (4_950_000, 1_050_000));
    // The shares are nobody's position: no action takes them out.
    assert!(f.positions().iter().all(|p| p.account == ALICE));
    assert!(err(Wrapper::push_from(&chain, FEES).withdraw(1).get()).contains(core::NOT_HELD_SHARES));
    assert!(err(Wrapper::push_from(&chain, MARKET).withdraw(1).get()).contains(core::NOT_HELD_SHARES));
    // Parameters: the service itself, and only ones that make sense.
    let params = Wrapper::push_from(&chain, ALICE).get_params().get()?;
    assert_eq!((params.fee_ppm, params.pair_fee_ppm, params.k_factor_ppm, params.subsidy_holder), (30_000, 0, 4_000_000, MARKET));
    assert!(err(Wrapper::push_from(&chain, ALICE).set_params(params.clone()).get()).contains("only the service itself"));
    assert!(Wrapper::push_from(&chain, MARKET).set_params(Params { fee_ppm: 1_000_000, ..params.clone() }).get().is_err());
    Wrapper::push_from(&chain, MARKET).set_params(Params { fee_ppm: 10_000, ..params }).get()?;
    // The new fee applies at once. The pool holds 210,000 tokens against
    // 21 MB: 1.05 MB cost ceil(210,000 x 1.05 / 19.95) = 11,053, and 1%, 111.
    assert_eq!(Wrapper::push_from(&chain, BOB).buy_long(1_050_000, u64::MAX).get()?, 11_053 + 111);
    // A holding is told to its account.
    assert!(Wrapper::push_from(&chain, BOB).get_position(ALICE).get().is_err());
    assert_eq!(Wrapper::push_from(&chain, ALICE).get_position(ALICE).get()?.shares, 1_000_000);
    Ok(())
}

/// The chain's rows against the model's, and the ledger's balances
/// against both.
fn same(f: &Fixture, w: &World, accounts: &[AccountNumber]) {
    let p = f.period();
    assert_eq!(core::Period { number: p.number, start_block: p.start_block, end_block: p.end_block, k: p.k, index_start: p.index_start }, w.period);
    let m = f.market();
    assert_eq!(
        core::Market { pairs: m.pairs, pool_tokens: m.pool_tokens, pool_long: m.pool_long, pool_short: m.pool_short, shares: m.shares, subsidy_shares: m.subsidy_shares, owed: m.owed, fees: m.fees },
        w.market
    );
    let positions: Vec<(u64, core::Holding)> = f.positions().iter().map(|p| (p.account.value, core::Holding { long: p.long, short: p.short, shares: p.shares, period: p.period })).collect();
    let mut model: Vec<(u64, core::Holding)> = w.holdings.iter().map(|(a, h)| (*a, *h)).collect();
    model.sort_by_key(|(a, _)| AccountNumber::new(*a));
    assert_eq!(positions, model);
    let settlements: Vec<core::Settlement> = f.settlements().iter().map(|s| core::Settlement { period: s.period, block: s.block, time: s.time, index: s.index, k: s.k, k_next: s.k_next }).collect();
    assert_eq!(settlements, w.settlements.values().copied().collect::<Vec<_>>());
    // THE INVARIANT, in the token ledger: what the service holds is the
    // collateral of every pair, the pool's tokens and the settlement
    // payments not collected.
    assert_eq!(f.book(), w.book);
    assert_eq!(f.book(), core::collateral(m.pairs, p.k).unwrap() + m.pool_tokens + m.owed);
    for account in accounts {
        assert_eq!(f.funds(*account), w.funds_of(account.value), "{account}");
    }
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn the_chain_follows_the_model_and_nobody_is_unpaid_over_a_random_sequence(chain: Chain) -> Result<(), psibase::Error> {
    // (Each step is some ten blocks here, the reads of the ledger among
    // them: periods of 200 blocks hold a dozen steps and more.)
    let f = setup_with(&chain, 200)?;
    let accounts = [ALICE, BOB, CAROL, DAVE, FEES];
    let numbers: Vec<u64> = accounts.iter().map(|a| a.value).collect();
    let mut w = World::new(Rules { period_blocks: 200, ..Rules::default() }, 10_000, 0);
    w.fee_receiver = Some(FEES.value);
    let p = f.period();
    w.period = core::Period { number: p.number, start_block: p.start_block, end_block: p.end_block, k: p.k, index_start: p.index_start };
    for account in &numbers {
        w.funds.insert(*account, 5_000_000);
    }
    same(&f, &w, &accounts);
    let mut rng = Rng(0x5EED_D15C);
    let (mut done, mut refused) = (0u32, 0u32);
    let mut kinds = std::collections::BTreeMap::new();
    for step_number in 0..500 {
        let step = random_step(&w, &mut rng, &numbers);
        for _ in 0..step.blocks {
            chain.start_block();
        }
        f.set_index(step.index);
        w.index = step.index;
        (w.block, w.time) = f.block();
        let who = AccountNumber::new(step.who);
        let on_chain = f.act(who, step.action);
        let in_model = w.act(step.who, step.action);
        match (&on_chain, &in_model) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a, b, "step {step_number}: {who} {:?}", step.action);
                done += 1;
                *kinds.entry(step.action.name()).or_insert(0u32) += 1;
            }
            (Err(a), Err(b)) => {
                // The token ledger refuses a payment the funds do not cover in its own words.
                assert!(format!("{a:#}").contains(b) || *b == disk_market_core::model::NOT_ENOUGH_FUNDS, "step {step_number}: {who} {:?}: {a:#} / {b}", step.action);
                refused += 1;
            }
            _ => panic!("step {step_number}: {who} {:?}: the chain {on_chain:?}, the model {in_model:?}", step.action),
        }
        same(&f, &w, &accounts);
        w.check();
    }
    println!(
        "the chain and the model agree over 500 steps: {done} actions done, {refused} refused, {} periods settled; kinds done {kinds:?}; at the end the service holds {} tokens = collateral {} + the pool's {} + owed {}",
        w.period.number - 1,
        f.book(),
        core::collateral(w.market.pairs, w.period.k).unwrap(),
        w.market.pool_tokens,
        w.market.owed
    );
    assert!(done > 250, "{done}");
    assert!(w.period.number > 15, "{}", w.period.number);
    // Every kind of action was done (`settle` only where a period happened
    // to be over when it came: any action settles).
    assert!(kinds.len() >= 11, "{kinds:?}");
    Ok(())
}

/// A query, of the chain as its last finished block left it: the block
/// being made is finished first.
fn ask(chain: &Chain, token: Option<&str>, query: &str) -> Value {
    chain.finish_block();
    chain.graphql_auth(MARKET, query, token.unwrap_or("")).expect("a GraphQL reply")
}

fn refused(reply: &Value) -> bool {
    reply["errors"].as_array().is_some_and(|e| !e.is_empty())
}

#[psibase::test_case(packages("DiskMarket", "TestDiskIndex"))]
fn the_queries_answer_the_market_to_all_and_an_accounts_own_to_it(chain: Chain) -> Result<(), psibase::Error> {
    // (Every query finishes a block: a long period, so that none ends by itself.)
    let f = setup_with(&chain, 400)?;
    Wrapper::push_from(&chain, ALICE).fund(1_000_000, 0).get()?;
    Wrapper::push_from(&chain, BOB).buy_long(2 * MB, u64::MAX).get()?;
    Wrapper::push_from(&chain, BOB).buy_long(MB, u64::MAX).get()?;
    Wrapper::push_from(&chain, BOB).sell_long(MB, 0).get()?;
    Wrapper::push_from(&chain, BOB).buy_short(4 * MB, u64::MAX).get()?;
    let m = f.market();

    // The market: public.
    let reply = ask(
        &chain,
        None,
        "{market{started token{id precision} index indexUnits spotUnits cap capUnits period periodEnd settlementDue longPrice longPriceUnits shortPriceUnits pairsUnits openLongUnits openShortUnits poolTokensUnits poolLongUnits poolShortUnits poolValueUnits shares shareValueUnits feesEarned feesEarnedUnits fees30dUnits owedUnits feePpm pairFeePpm subsidyShares subsidyHolder indexWindowBlocks}}",
    );
    assert!(!refused(&reply), "{reply}");
    let market = &reply["data"]["market"];
    let price = core::Market { pool_tokens: m.pool_tokens, pool_long: m.pool_long, ..core::Market::default() }.price().unwrap();
    assert_eq!(market["started"], true);
    assert_eq!(market["token"]["id"].as_u64(), Some(f.token as u64));
    assert_eq!((market["index"].as_str(), market["indexUnits"].as_str()), (Some("1.0000"), Some("10000")));
    assert_eq!((market["cap"].as_str(), market["capUnits"].as_str()), (Some("4.0000"), Some("40000")));
    assert_eq!(market["longPriceUnits"], price.to_string());
    assert_eq!(market["shortPriceUnits"], (40_000 - price).to_string());
    assert_eq!(market["pairsUnits"], m.pairs.to_string());
    assert_eq!(market["openLongUnits"], (2 * MB).to_string());
    assert_eq!(market["openShortUnits"], (4 * MB).to_string());
    assert_eq!(market["poolTokensUnits"], m.pool_tokens.to_string());
    assert_eq!(market["feesEarnedUnits"], m.fees.to_string());
    // The market is younger than 30 days: all its fees are the last 30 days'.
    assert_eq!(market["fees30dUnits"], m.fees.to_string());
    assert_eq!((market["feePpm"].as_u64(), market["pairFeePpm"].as_u64()), (Some(30_000), Some(0)));
    assert_eq!(market["subsidyHolder"], "diskmarket");
    assert_eq!(market["settlementDue"], false);
    assert_eq!(market["period"].as_u64(), Some(1));

    // A quote is what the action then does.
    let quote = |side: &str, buy: bool, units: u64| {
        let reply = ask(&chain, None, &format!("{{quote(side:\"{side}\",buy:{buy},units:\"{units}\"){{possible reason tokensUnits feeUnits collateralUnits averagePriceUnits priceBeforeUnits priceAfterUnits shortPriceAfterUnits}}}}"));
        assert!(!refused(&reply), "{reply}");
        reply["data"]["quote"].clone()
    };
    let q = quote("long", true, 3 * MB);
    assert_eq!(q["possible"], true);
    assert_eq!(q["priceBeforeUnits"], price.to_string());
    let cost = Wrapper::push_from(&chain, CAROL).buy_long(3 * MB, u64::MAX).get()?;
    assert_eq!(q["tokensUnits"], cost.to_string());
    assert_eq!(q["averagePriceUnits"], (cost / 3).to_string());
    let after = f.market();
    assert_eq!(q["priceAfterUnits"], core::Market { pool_tokens: after.pool_tokens, pool_long: after.pool_long, ..core::Market::default() }.price().unwrap().to_string());
    let q = quote("short", false, 2 * MB);
    let paid = Wrapper::push_from(&chain, BOB).sell_short(2 * MB, 0).get()?;
    assert_eq!((q["tokensUnits"].as_str(), q["collateralUnits"].as_str()), (Some(paid.to_string().as_str()), Some("80000")));
    let q = quote("long", true, 1_000 * MB);
    assert_eq!((q["possible"].as_bool(), q["reason"].as_str()), (Some(false), Some(core::POOL_TOO_SMALL)));
    assert!(refused(&ask(&chain, None, "{quote(side:\"up\",buy:true,units:\"1\"){possible}}")));
    let reply = ask(&chain, None, "{pairQuote(units:\"2500000\"){tokens tokensUnits feeUnits}}");
    assert_eq!(reply["data"]["pairQuote"], serde_json::json!({"tokens": "10.0000", "tokensUnits": "100000", "feeUnits": "0"}));

    // An account's own: its session on the market's host, nobody else.
    let bob = chain.login(BOB, MARKET)?;
    let alice = chain.login(ALICE, MARKET)?;
    let position = "{position(account:\"bob\"){fundsUnits long{unitsUnits costUnits averageCostUnits valueUnits valueAtIndexUnits gainUnits gainNegative} short{unitsUnits costUnits valueUnits} shares partPpm unsettled settlementPaymentUnits costKnown period}}";
    assert!(refused(&ask(&chain, None, position)));
    assert!(refused(&ask(&chain, Some(&alice), position)));
    let reply = ask(&chain, Some(&bob), position);
    assert!(!refused(&reply), "{reply}");
    let p = &reply["data"]["position"];
    assert_eq!(p["fundsUnits"], f.funds(BOB).to_string());
    assert_eq!(p["long"]["unitsUnits"], (2 * MB).to_string());
    assert_eq!(p["short"]["unitsUnits"], (2 * MB).to_string());
    assert_eq!((p["costKnown"].as_bool(), p["unsettled"].as_u64(), p["period"].as_u64()), (Some(true), Some(0), Some(1)));

    // Its history, newest first, by page; and the cost folded from it:
    // 3 MB of LONG bought in two purchases, a third sold: two thirds of
    // what they cost are left. 4 MB of SHORT bought, half sold.
    let history = |more: &str, token: Option<&str>| ask(&chain, token, &format!("{{history(account:\"bob\"{more}){{edges{{cursor node{{id kind units tokensUnits feeUnits priceUnits longUnits shortUnits shares period block time}}}} pageInfo{{hasNextPage}}}}}}"));
    assert!(refused(&history("", None)));
    assert!(refused(&history("", Some(&alice))));
    let reply = history("", Some(&bob));
    assert!(!refused(&reply), "{reply}");
    let edges = reply["data"]["history"]["edges"].as_array().unwrap();
    let kinds: Vec<&str> = edges.iter().map(|e| e["node"]["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["sellShort", "buyShort", "sellLong", "buyLong", "buyLong"]);
    let tokens = |i: usize| edges[i]["node"]["tokensUnits"].as_str().unwrap().parse::<u64>().unwrap();
    assert_eq!(tokens(0), paid);
    assert!(edges[0]["node"]["block"].as_u64().unwrap() > 0 && edges[0]["node"]["time"].as_u64().unwrap() > 0);
    assert_eq!(p["long"]["costUnits"], ((tokens(3) + tokens(4)) as u128 * 2 / 3).to_string());
    assert_eq!(p["short"]["costUnits"], (tokens(1) / 2).to_string());
    assert_eq!(p["long"]["averageCostUnits"], ((tokens(3) + tokens(4)) as u128 * 2 / 3 / 2).to_string());
    let reply = history(", first:2", Some(&bob));
    let page = reply["data"]["history"]["edges"].as_array().unwrap();
    assert_eq!((page.len(), reply["data"]["history"]["pageInfo"]["hasNextPage"].as_bool()), (2, Some(true)));
    let reply = history(&format!(", first:10, after:\"{}\"", page[1]["cursor"].as_str().unwrap()), Some(&bob));
    let rest: Vec<&str> = reply["data"]["history"]["edges"].as_array().unwrap().iter().map(|e| e["node"]["kind"].as_str().unwrap()).collect();
    assert_eq!(rest, ["sellLong", "buyLong", "buyLong"]);

    // A funder's share before and after: the account's figures only for
    // the account.
    let fund = "{fundQuote(amount:\"100000\",account:\"alice\"){possible shares sharesBefore sharesAfter allShares allSharesAfter partBeforePpm partAfterPpm valueBeforeUnits valueAfterUnits pairsMadeUnits}}";
    assert!(refused(&ask(&chain, Some(&bob), fund)));
    let reply = ask(&chain, Some(&alice), fund);
    assert!(!refused(&reply), "{reply}");
    let q = &reply["data"]["fundQuote"];
    let shares = Wrapper::push_from(&chain, BOB).fund(100_000, 0).get()?;
    assert_eq!(q["shares"], shares.to_string());
    assert_eq!((q["sharesBefore"].as_str(), q["partBeforePpm"].as_u64()), (Some("1000000"), Some(1_000_000)));
    assert_eq!(q["sharesAfter"], (1_000_000 + shares).to_string());
    let reply = ask(&chain, None, "{fundQuote(amount:\"100000\"){possible shares sharesBefore}}");
    assert_eq!(reply["data"]["fundQuote"]["sharesBefore"], "0");
    let withdraw = format!("{{withdrawQuote(shares:\"{shares}\",account:\"bob\"){{possible reason tokensUnits longInKindUnits shortInKindUnits inKindValueUnits sharesAfter partAfterPpm}}}}");
    assert!(refused(&ask(&chain, Some(&alice), &withdraw)));
    let reply = ask(&chain, Some(&bob), &withdraw);
    let q = &reply["data"]["withdrawQuote"];
    let w = Wrapper::push_from(&chain, BOB).withdraw(shares).get()?;
    assert_eq!((q["tokensUnits"].as_str(), q["longInKindUnits"].as_str(), q["shortInKindUnits"].as_str()), (Some(w.tokens.to_string().as_str()), Some(w.long.to_string().as_str()), Some(w.short.to_string().as_str())));
    assert_eq!((q["sharesAfter"].as_str(), q["partAfterPpm"].as_u64()), (Some("0"), Some(0)));
    let reply = ask(&chain, Some(&bob), "{withdrawQuote(shares:\"5\",account:\"bob\"){possible reason}}");
    assert_eq!(reply["data"]["withdrawQuote"]["reason"], core::NOT_HELD_SHARES);

    // A settlement: the market says it is due, then it is listed with
    // its time; a holding that has not been through it is shown as if
    // it had, with what `roll` would pay.
    f.end_period();
    f.set_index(12_000);
    assert_eq!(ask(&chain, None, "{market{settlementDue blocksLeft}}")["data"]["market"], serde_json::json!({"settlementDue": true, "blocksLeft": 0}));
    Wrapper::push_from(&chain, DAVE).settle().get()?;
    let reply = ask(&chain, None, "{settlements(first:5){period block time indexUnits capUnits capNextUnits longWorthUnits shortWorthUnits keptPpm longPaidUnits shortPaidUnits}}");
    assert!(!refused(&reply), "{reply}");
    let s = &reply["data"]["settlements"][0];
    assert_eq!((s["period"].as_u64(), s["indexUnits"].as_str(), s["capUnits"].as_str(), s["capNextUnits"].as_str()), (Some(1), Some("12000"), Some("40000"), Some("48000")));
    assert_eq!((s["longWorthUnits"].as_str(), s["shortWorthUnits"].as_str(), s["keptPpm"].as_u64()), (Some("12000"), Some("28000"), Some(777_777)));
    assert_eq!((s["longPaidUnits"].as_str(), s["shortPaidUnits"].as_str()), (Some("2666"), Some("0")));
    assert_eq!(s["time"].as_u64(), Some(f.settlements()[0].time as u64));
    let stored = f.position(BOB);
    assert_eq!(stored.period, 1);
    let reply = ask(&chain, Some(&bob), position);
    let p = &reply["data"]["position"];
    let terms = core::Terms::of(&core::Settlement { period: 1, block: 0, time: 0, index: 12_000, k: 40_000, k_next: 48_000 });
    assert_eq!((p["unsettled"].as_u64(), p["period"].as_u64()), (Some(1), Some(2)));
    assert_eq!(p["long"]["unitsUnits"], terms.kept(stored.long).to_string());
    assert_eq!(p["settlementPaymentUnits"], (terms.long_paid(stored.long) + terms.short_paid(stored.short)).to_string());
    let before = f.funds(BOB);
    Wrapper::push_from(&chain, DAVE).roll(BOB).get()?;
    assert_eq!((f.funds(BOB) - before).to_string(), p["settlementPaymentUnits"].as_str().unwrap());

    // The chart: every stored mark, and one a span of time.
    let reply = ask(&chain, None, "{series(seconds:0,first:500){time block period indexUnits capUnits longPriceUnits shortPriceUnits poolValueUnits pairsUnits feesUnits}}");
    assert!(!refused(&reply), "{reply}");
    let points = reply["data"]["series"].as_array().unwrap();
    // fund, 4 trades, Carol's, Bob's sale, his funding and withdrawal, the settlement.
    assert_eq!(points.len(), 10);
    assert_eq!(points[0]["longPriceUnits"], "10000");
    let last = points.last().unwrap();
    assert_eq!((last["period"].as_u64(), last["indexUnits"].as_str(), last["capUnits"].as_str()), (Some(2), Some("12000"), Some("48000")));
    assert!(points.windows(2).all(|w| w[0]["block"].as_u64() <= w[1]["block"].as_u64()));
    let reply = ask(&chain, None, "{series(seconds:86400,first:500){block feesUnits}}");
    let days = reply["data"]["series"].as_array().unwrap();
    // One point a day, the day's last mark: far fewer than the marks.
    assert!(!days.is_empty() && days.len() <= 2, "{days:?}");
    assert_eq!(days.last().unwrap()["feesUnits"], last["feesUnits"]);
    let reply = ask(&chain, None, "{params{periodBlocks kFactorPpm kMin feePpm pairFeePpm vserver subsidyHolder}}");
    assert_eq!(reply["data"]["params"]["vserver"], "t-diskidx");
    Ok(())
}
