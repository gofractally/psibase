//! The `psi` service on a simulated chain, with the real token service:
//! every action, who may send it, what it moves in the token service,
//! what it stores and the UI events it emits; and for every query, that a
//! reader who applies the events to what it read before holds what the
//! query answers afterwards.

#![allow(non_snake_case)]

use crate::refusal::*;
use crate::tables::*;
use crate::Wrapper;
use psi_core::ui::PsiUi;
use psi_core::{coins, words, Calendar, DAY_POOL, HELD, PERIOD, TERMS, UNIT};
use psibase::services::token_types::{Precision, TokenName};
use psibase::services::tokens::{self, Address, Proxies, Terms, TokenSettings, TransferFlags};
use psibase::*;
use serde_json::{json, Value};

const PSI: AccountNumber = Wrapper::SERVICE;
/// A pool sells 1,000 bonds; a day sells 700 psi.
const FOR_SALE: u64 = 1_000 * UNIT;
const BTC_RATE: u64 = 700 * UNIT;
const DAY: u32 = 86_400;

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

struct T<'a> {
    chain: &'a Chain,
    token: u32,
    btc: u32,
    cal: Calendar,
}

type Said = (Option<Vec<AccountNumber>>, PsiUi);

impl T<'_> {
    /// The time of the block being built: what the next action sees.
    fn now(&self) -> u64 {
        u64::from(
            self.chain
                .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
                .unwrap()
                .unwrap()
                .current
                .time
                .ticks(),
        )
    }
    /// THE NEXT ACTION RUNS AT `time`. (Every pushed action, a getter of
    /// the token service too, is a block of its own and the next block is
    /// a second later: so this is called right before whatever depends on
    /// the time.)
    fn at(&self, time: u64) {
        let now = self.now();
        assert!(time >= now, "the chain is past {time}: it is {now}");
        if time > now {
            self.chain
                .start_block_at(BlockTime::from_ticks(time as u32));
        }
    }
    fn psi(&self, sender: AccountNumber) -> crate::Actions<ChainPusher<'_>> {
        Wrapper::push_from(self.chain, sender)
    }
    fn tok(&self, sender: AccountNumber) -> tokens::Actions<ChainPusher<'_>> {
        tokens::Wrapper::push_from(self.chain, sender)
    }
    /// What `account` holds at psi of `token`.
    fn held(&self, token: u32, account: AccountNumber) -> u64 {
        self.tok(account)
            .getEscrow(token, Address::held(PSI, account, HELD))
            .get()
            .unwrap()
            .amount
            .value
    }
    fn balance(&self, token: u32, account: AccountNumber) -> u64 {
        self.tok(account)
            .getBalance(token, account)
            .get()
            .unwrap()
            .value
    }
    fn issued(&self, token: u32) -> u64 {
        self.tok(PSI).getToken(token).get().unwrap().unwrap().issued
    }
    /// The account's own transfer from its balance into what it holds at psi.
    fn deposit(&self, token: u32, account: AccountNumber, amount: u64) {
        self.tok(account)
            .transfer(
                token,
                Address::own(account),
                Address::held(PSI, account, HELD),
                amount.into(),
                memo(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .get()
            .unwrap();
    }
    /// The account's own transfer out of what it holds at psi into its
    /// balance: what its wallet adds to the transaction where its person
    /// says yes. The token service's refusal, where it refuses.
    fn take_home(&self, token: u32, account: AccountNumber, amount: u64) -> String {
        err(self.tok(account).transfer(
            token,
            Address::held(PSI, account, HELD),
            Address::own(account),
            amount.into(),
            memo(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ))
    }
    /// The service's UI events since they were last taken: who is sent each, and what it says.
    fn said(&self) -> Vec<Said> {
        self.chain
            .take_events()
            .iter()
            .filter(|e| e.service == PSI && e.kind == 0)
            .map(|e| {
                let event = unpack_event(&e.event).expect("a UI event");
                (
                    event.readers,
                    PsiUi::decode(event.r#type, &event.data).expect("a declared event"),
                )
            })
            .collect()
    }
    fn totals(&self) -> Totals {
        self.chain
            .open::<_, TotalsTable>()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
    }
    fn pool(&self, closing: u32, term: u8) -> Option<Pool> {
        self.chain
            .open::<_, PoolTable>()
            .get_index_pk()
            .get(&(closing, term))
    }
    fn bid(&self, account: AccountNumber, closing: u32, term: u8) -> Option<u64> {
        self.chain
            .open::<_, BidTable>()
            .get_index_pk()
            .get(&(account, closing, term))
            .map(|b| b.paid)
    }
    /// What falls due at the closings `from` to `to`, as the query service says it:
    /// (maturity, sold, redeemed).
    fn maturing(&self, from: u32, to: u32) -> Vec<(u32, u64, u64)> {
        let answer = self.query(&format!(
            "query {{ maturing(from: {from}, to: {to}) {{ maturity sold redeemed }} }}"
        ));
        answer["maturing"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|row| {
                let number = |name: &str| {
                    row[name]
                        .as_u64()
                        .or_else(|| row[name].as_str().and_then(|text| text.parse().ok()))
                        .unwrap_or_else(|| panic!("{name} in {row}"))
                };
                (
                    number("maturity") as u32,
                    number("sold"),
                    number("redeemed"),
                )
            })
            .collect()
    }

    fn query(&self, text: &str) -> Value {
        let answer: Value = self.chain.graphql(PSI, text).unwrap();
        assert!(answer.get("errors").is_none(), "{text}: {answer}");
        answer["data"].clone()
    }
    /// The picture the token service has for a token: its content id as
    /// text, or none.
    fn icon(&self, token: u32) -> Option<String> {
        let answer: Value = self
            .chain
            .graphql(
                tokens::Wrapper::SERVICE,
                &format!("query {{ token(tokenId: {token}) {{ icon }} }}"),
            )
            .unwrap();
        assert!(answer.get("errors").is_none(), "{answer}");
        answer["data"]["token"]["icon"].as_str().map(str::to_string)
    }
    /// What the token service answers of a token, a mark or a trustee's
    /// kinds (`tokensDisplay`, `marks`, `kindNames`).
    fn display(&self, field: &str) -> Value {
        let answer: Value = self
            .chain
            .graphql(tokens::Wrapper::SERVICE, &format!("query {{ {field} }}"))
            .unwrap();
        assert!(answer.get("errors").is_none(), "{answer}");
        answer["data"].clone()
    }
    /// The words the token service has for a token: its display name,
    /// its description and its rim; null where nothing is said of it.
    fn words_of(&self, token: u32) -> Value {
        self.display(&format!(
            "tokensDisplay(ids: [{token}]) {{ displayName description rim }}"
        ))["tokensDisplay"][0]
            .clone()
    }
    /// psi's mark: its content id as text, or none.
    fn mark(&self) -> Option<String> {
        self.display(r#"marks(issuers: ["psi"])"#)["marks"][0]
            .as_str()
            .map(str::to_string)
    }
    /// What psi calls the kinds of account it keeps.
    fn kinds(&self) -> Value {
        self.display(r#"kindNames(trustees: ["psi"]) { kind name }"#)["kindNames"].clone()
    }
    /// The content id of the file at `path` of psi's files, or none.
    fn file(&self, path: &str) -> Option<String> {
        let answer: Value = self
            .chain
            .graphql(
                account!("ipfs"),
                &format!(
                    r#"query {{ resolve(account: "psi", folder: "", path: "{path}") {{ kind handle }} }}"#
                ),
            )
            .unwrap();
        assert!(answer.get("errors").is_none(), "{answer}");
        answer["data"]["resolve"]["handle"]
            .as_str()
            .map(str::to_string)
    }
    fn query_as(&self, user: AccountNumber, text: &str) -> Value {
        let token = self.chain.login(user, PSI).unwrap();
        self.chain.graphql_auth(PSI, text, &token).unwrap()
    }
}

/// The accounts, psi's token (issued by the account `psi`, 1,000,000 of it
/// with alice and bob, none left with psi), a token for btc (10 each
/// with alice and bob), and a calendar whose closing 0 is a day ahead.
/// The chain is at one o'clock of a day.
fn setup(chain: &Chain) -> Result<T<'_>, psibase::Error> {
    let (alice, bob, carol, btc) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("btc"),
    );
    // One o'clock of the next day: nothing below runs into midnight by the seconds its actions take.
    let start = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
        .current
        .time
        .ticks();
    chain.start_block_at(BlockTime::from_ticks((start / DAY + 1) * DAY + 3_600));
    for account in [alice, bob, carol, btc] {
        chain.new_account(account)?;
    }
    let p = tokens::Wrapper::push_from(chain, PSI);
    let token = p
        .createNamed(
            Precision::new(4).unwrap(),
            (1_000_000_000 * UNIT).into(),
            TokenSettings(7),
            Proxies::NONE,
            TokenName::from_exact("psi").unwrap(),
        )
        .get()?;
    p.mint(token, (1_000_000 * UNIT).into(), memo()).get()?;
    let b = tokens::Wrapper::push_from(chain, btc);
    let btc_token = b
        .create(Precision::new(8).unwrap(), 2_100_000_000_000_000.into())
        .get()?;
    b.mint(btc_token, 2_000_000_000.into(), memo()).get()?;
    for account in [alice, bob] {
        for t in [token, btc_token] {
            let a = tokens::Wrapper::push_from(chain, account);
            a.accept(t).get()?;
            a.setState(t, 1).get()?;
        }
        p.transfer(
            token,
            Address::own(PSI),
            Address::own(account),
            (500_000 * UNIT).into(),
            memo(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
        b.transfer(
            btc_token,
            Address::own(btc),
            Address::own(account),
            1_000_000_000.into(),
            memo(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    }
    let now = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
        .current
        .time
        .ticks();
    let cal = Calendar {
        anchor: now + DAY,
        period: PERIOD,
        day: DAY,
    };
    Ok(T {
        chain,
        token,
        btc: btc_token,
        cal,
    })
}

fn started(chain: &Chain) -> Result<T<'_>, psibase::Error> {
    let t = setup(chain)?;
    t.psi(PSI)
        .start(
            t.token,
            t.cal.anchor,
            t.cal.period,
            t.cal.day,
            FOR_SALE,
            BTC_RATE,
        )
        .get()?;
    t.psi(PSI).setBtc(t.btc).get()?;
    t.said();
    Ok(t)
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn psi_is_started_once_and_by_psi_alone(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let t = setup(&chain)?;
    let (alice, c) = (account!("alice"), t.cal);
    // Nothing runs before it is started.
    assert_eq!(err0(t.psi(alice).bid(1, UNIT)), NOT_STARTED);
    assert_eq!(
        err0(
            t.psi(alice)
                .start(t.token, c.anchor, c.period, c.day, FOR_SALE, BTC_RATE)
        ),
        ONLY_PSI
    );
    assert_eq!(
        err0(
            t.psi(PSI)
                .start(t.btc, c.anchor, c.period, c.day, FOR_SALE, BTC_RATE)
        ),
        NOT_ISSUER
    );
    assert_eq!(
        err0(
            t.psi(PSI)
                .start(9_999, c.anchor, c.period, c.day, FOR_SALE, BTC_RATE)
        ),
        NO_TOKEN
    );
    assert_eq!(
        err0(
            t.psi(PSI)
                .start(t.token, c.anchor, 59, c.day, FOR_SALE, BTC_RATE)
        ),
        BAD_CALENDAR
    );
    assert_eq!(
        err0(
            t.psi(PSI)
                .start(t.token, c.anchor, c.period, c.day, 0, BTC_RATE)
        ),
        BAD_AMOUNT
    );
    t.said();
    t.psi(PSI)
        .start(t.token, c.anchor, c.period, c.day, FOR_SALE, BTC_RATE)
        .get()?;
    let config = PsiUi::Config {
        token: t.token,
        btc: 0,
        anchor: c.anchor,
        period: c.period,
        day: c.day,
        for_sale: FOR_SALE,
        btc_rate: BTC_RATE,
        precision: 4,
        btc_precision: 0,
    };
    // Every term's bonds are for sale from the coming closing on.
    let mut said = vec![(None, config)];
    said.extend(TERMS.map(|term| (None, PsiUi::Carry { term, since: 0 })));
    assert_eq!(t.said(), said);
    assert_eq!(
        err0(
            t.psi(PSI)
                .start(t.token, c.anchor, c.period, c.day, FOR_SALE, BTC_RATE)
        ),
        STARTED
    );

    // Which token is btc: psi alone, once, and never psi's own token.
    assert_eq!(err0(t.psi(alice).bidBtc(1)), NO_BTC);
    assert_eq!(err0(t.psi(alice).setBtc(t.btc)), ONLY_PSI);
    assert_eq!(err0(t.psi(PSI).setBtc(t.token)), NO_TOKEN);
    t.said();
    t.psi(PSI).setBtc(t.btc).get()?;
    let config = PsiUi::Config {
        token: t.token,
        btc: t.btc,
        anchor: c.anchor,
        period: c.period,
        day: c.day,
        for_sale: FOR_SALE,
        btc_rate: BTC_RATE,
        precision: 4,
        btc_precision: 8,
    };
    // The day's psi is for sale from today on.
    let today = c.day_at(t.now() as u32 - 1);
    assert_eq!(
        t.said(),
        vec![
            (None, config),
            (
                None,
                PsiUi::Carry {
                    term: DAY_POOL,
                    since: today
                }
            )
        ]
    );
    assert_eq!(err0(t.psi(PSI).setBtc(t.btc)), BTC_SET);
    let mut carry: Vec<Value> = vec![json!({ "term": DAY_POOL, "since": today })];
    carry.extend(TERMS.map(|term| json!({ "term": term, "since": 0 })));
    assert_eq!(
        t.query("query { carry { term since } }")["carry"],
        json!(carry)
    );
    assert_eq!(
        t.query("query { config { token btc anchor period day forSale btcRate precision btcPrecision } }")
            ["config"],
        json!({ "token": t.token, "btc": t.btc, "anchor": c.anchor, "period": c.period, "day": c.day, "forSale": FOR_SALE, "btcRate": BTC_RATE, "precision": 4, "btcPrecision": 8 })
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn a_payment_goes_into_the_pool_of_the_coming_closing_and_stays(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    assert_eq!(err0(t.psi(alice).bid(2, UNIT)), NO_TERM);
    assert_eq!(err0(t.psi(alice).bid(1, 0)), BAD_AMOUNT);
    // Nothing held at psi yet: the token service refuses, in its words.
    assert!(err0(t.psi(alice).bid(1, UNIT)).contains("insufficient balance"));

    // The account's own deposit opens its row at psi (psi offers it).
    t.deposit(t.token, alice, 900 * UNIT);
    t.deposit(t.token, bob, 900 * UNIT);
    assert_eq!(t.held(t.token, alice), 900 * UNIT);
    t.said();
    t.psi(alice).bid(12, 100 * UNIT).get()?;
    assert_eq!(
        t.said(),
        vec![
            (
                None,
                PsiUi::Pool {
                    closing: 0,
                    term: 12,
                    paid: 100 * UNIT,
                    bonds: FOR_SALE
                }
            ),
            (
                Some(vec![alice]),
                PsiUi::Bid {
                    account: alice,
                    closing: 0,
                    term: 12,
                    paid: 100 * UNIT
                }
            ),
            (None, PsiUi::Carry { term: 12, since: 1 }),
            (
                None,
                PsiUi::Maturing {
                    maturity: 12,
                    sold: FOR_SALE,
                    redeemed: 0
                }
            ),
            (
                None,
                PsiUi::Totals {
                    reserves: 100 * UNIT,
                    sold: FOR_SALE,
                    redeemed: 0,
                    paid_lines: 0,
                    paid_btc: 0,
                    minted_lines: 0,
                    minted_redeem: 0,
                    minted_btc: 0,
                    btc: 0
                }
            ),
        ]
    );
    // The psi left what alice holds at psi and is in psi's own balance: she cannot take it back.
    assert_eq!(
        (t.held(t.token, alice), t.balance(t.token, PSI)),
        (800 * UNIT, 100 * UNIT)
    );
    assert_eq!(
        t.pool(0, 12),
        Some(Pool {
            closing: 0,
            term: 12,
            paid: 100 * UNIT,
            bonds: FOR_SALE
        })
    );

    // A second payment adds; the bonds are counted as sold once, and nothing more falls due.
    t.psi(alice).bid(12, 50 * UNIT).get()?;
    t.psi(bob).bid(12, 150 * UNIT).get()?;
    assert!(!t
        .said()
        .iter()
        .any(|(_, event)| matches!(event, PsiUi::Maturing { .. } | PsiUi::Carry { .. })));
    assert_eq!(t.maturing(12, 12), vec![(12, FOR_SALE, 0)]);
    assert_eq!(
        (t.bid(alice, 0, 12), t.bid(bob, 0, 12)),
        (Some(150 * UNIT), Some(150 * UNIT))
    );
    assert_eq!(
        (t.totals().sold, t.totals().reserves),
        (FOR_SALE, 300 * UNIT)
    );

    // A pool takes one psi a bond and no more.
    assert_eq!(err0(t.psi(bob).bid(12, 700 * UNIT + 1)), NO_ROOM);
    t.psi(bob).bid(12, 700 * UNIT).get()?;
    assert_eq!(err0(t.psi(alice).bid(12, 1)), NO_ROOM);
    assert_eq!(t.pool(0, 12).unwrap().paid, FOR_SALE);

    // At the very second of the closing a payment is still for it; a second later it is for the next.
    t.at(t.cal.time_of(0));
    t.psi(alice).bid(1, UNIT).get()?;
    assert_eq!(t.bid(alice, 0, 1), Some(UNIT));
    assert_eq!(t.now(), t.cal.time_of(0) + 1);
    t.psi(alice).bid(1, UNIT).get()?;
    assert_eq!(
        (t.bid(alice, 0, 1), t.bid(alice, 1, 1)),
        (Some(UNIT), Some(UNIT))
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn bonds_are_taken_as_tokens_and_redeemed_one_for_one(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    t.deposit(t.token, alice, 300 * UNIT);
    t.deposit(t.token, bob, 100 * UNIT);
    t.psi(alice).bid(1, 300 * UNIT).get()?;
    t.psi(bob).bid(1, 100 * UNIT).get()?;
    assert_eq!(err0(t.psi(alice).claim(0, 1)), STILL_OPEN);
    assert_eq!(err0(t.psi(carol).claim(0, 1)), NOTHING_THERE);

    // After the closing: 1,000 bonds for 400 psi, three quarters alice's.
    t.at(t.cal.time_of(0) + 1);
    t.said();
    t.psi(alice).claim(0, 1).get()?;
    let bond = t
        .chain
        .open::<_, BondTable>()
        .get_index_pk()
        .get(&1)
        .expect("the bond's token")
        .token;
    assert_eq!(
        t.said(),
        vec![
            (
                None,
                PsiUi::Bond {
                    maturity: 1,
                    token: bond
                }
            ),
            (
                Some(vec![alice]),
                PsiUi::Bid {
                    account: alice,
                    closing: 0,
                    term: 1,
                    paid: 0
                }
            )
        ]
    );
    assert_eq!(t.held(bond, alice), 750 * UNIT);
    assert_eq!(t.bid(alice, 0, 1), None);
    assert_eq!(err0(t.psi(alice).claim(0, 1)), NOTHING_THERE);
    // The token is psi's, named by the date it matures, with psi's decimal places.
    let name = psi_core::bond_name(t.cal.time_of(1), t.cal.period);
    assert_eq!(
        t.tok(PSI)
            .getNamed(PSI, TokenName::from_exact(&name).unwrap())
            .get()?,
        Some(bond)
    );
    let row = t.tok(PSI).getToken(bond).get()?.unwrap();
    assert_eq!(
        (row.issuer, row.precision, row.flags),
        (PSI, 4, TokenSettings(7))
    );
    t.psi(bob).claim(0, 1).get()?;
    assert_eq!((t.held(bond, bob), t.issued(bond)), (250 * UNIT, FOR_SALE));

    // Not before it matures; then one psi a bond, the reserves first and the rest newly issued.
    assert_eq!(err0(t.psi(alice).redeemBonds(1, UNIT)), NOT_MATURE);
    assert_eq!(err0(t.psi(alice).redeemBonds(7, UNIT)), NO_BOND);
    t.at(t.cal.time_of(1));
    assert_eq!(err0(t.psi(alice).redeemBonds(1, 0)), BAD_AMOUNT);
    assert!(err0(t.psi(carol).redeemBonds(1, UNIT)).contains("insufficient balance"));
    let issued = t.issued(t.token);
    let (own_alice, own_bob) = (t.balance(t.token, alice), t.balance(t.token, bob));
    t.said();
    t.psi(alice).redeemBonds(1, 750 * UNIT).get()?;
    let after = Totals {
        reserves: 0,
        sold: FOR_SALE,
        redeemed: 750 * UNIT,
        minted_redeem: 350 * UNIT,
        ..Totals::default()
    };
    assert_eq!(t.totals(), after);
    // What falls due at the closing is said beside the totals: 750 of its 1,000 bonds are paid.
    let said = t.said();
    assert_eq!(
        said[0],
        (
            None,
            PsiUi::Maturing {
                maturity: 1,
                sold: FOR_SALE,
                redeemed: 750 * UNIT
            }
        )
    );
    assert_eq!(said.len(), 2);
    // THE PSI IS IN ALICE'S OWN BALANCE, in the one action (her wallet lets psi sent by another
    // land): nothing of it is held at psi, and nothing is left for her to take out.
    assert_eq!(
        (
            t.held(bond, alice),
            t.held(t.token, alice),
            t.balance(t.token, alice) - own_alice
        ),
        (0, 0, 750 * UNIT)
    );
    assert_eq!(t.issued(t.token), issued + 350 * UNIT);
    assert_eq!(
        t.tok(PSI).getToken(bond).get()?.unwrap().retired,
        750 * UNIT
    );
    // With nothing in the reserves all of it is newly issued.
    t.psi(bob).redeemBonds(1, 250 * UNIT).get()?;
    assert_eq!(
        (t.totals().redeemed, t.totals().minted_redeem),
        (FOR_SALE, 600 * UNIT)
    );
    assert_eq!(
        (t.held(t.token, bob), t.balance(t.token, bob) - own_bob),
        (0, 250 * UNIT)
    );
    assert_eq!(t.maturing(0, 127), vec![(1, FOR_SALE, FOR_SALE)]);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn bonds_never_taken_as_tokens_are_redeemed_from_the_pool(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    t.deposit(t.token, alice, 100 * UNIT);
    t.deposit(t.token, bob, 2_000 * UNIT);
    t.psi(alice).bid(3, 100 * UNIT).get()?;
    // Bob fills another pool: the reserves hold 1,100 psi.
    t.psi(bob).bid(1, 1_000 * UNIT).get()?;
    t.at(t.cal.time_of(0) + 1);
    assert_eq!(err0(t.psi(alice).redeem(0, 3)), NOT_MATURE);
    assert_eq!(err0(t.psi(bob).redeem(0, 3)), NOTHING_THERE);
    t.at(t.cal.time_of(3));
    let issued = t.issued(t.token);
    let own = t.balance(t.token, alice);
    t.said();
    // All 1,000 bonds of the pool are alice's: paid from the reserves, and nothing is issued.
    t.psi(alice).redeem(0, 3).get()?;
    assert_eq!(
        t.said(),
        vec![
            (
                Some(vec![alice]),
                PsiUi::Bid {
                    account: alice,
                    closing: 0,
                    term: 3,
                    paid: 0
                }
            ),
            (
                None,
                PsiUi::Maturing {
                    maturity: 3,
                    sold: FOR_SALE,
                    redeemed: FOR_SALE
                }
            ),
            (
                None,
                PsiUi::Totals {
                    reserves: 100 * UNIT,
                    sold: 2 * FOR_SALE,
                    redeemed: FOR_SALE,
                    paid_lines: 0,
                    paid_btc: 0,
                    minted_lines: 0,
                    minted_redeem: 0,
                    minted_btc: 0,
                    btc: 0
                }
            ),
        ]
    );
    // Into her own balance, in the one action: nothing of it is held at psi.
    assert_eq!(
        (
            t.held(t.token, alice),
            t.balance(t.token, alice) - own,
            t.issued(t.token)
        ),
        (0, 1_000 * UNIT, issued)
    );
    assert_eq!(err0(t.psi(alice).redeem(0, 3)), NOTHING_THERE);
    // What falls due, closing by closing: bob's pool at the first, still unpaid, and alice's at
    // the third, paid. A closing nothing matures at has no row, and a range is at most 128 long.
    assert_eq!(
        t.maturing(0, 127),
        vec![(1, FOR_SALE, 0), (3, FOR_SALE, FOR_SALE)]
    );
    assert_eq!(t.maturing(2, 2), vec![]);
    assert_eq!(t.maturing(3, 2), vec![]);
    assert_eq!(t.maturing(2, 129).len(), 1);
    let refused = t
        .chain
        .graphql::<Value>(PSI, "query { maturing(from: 2, to: 130) { maturity } }")
        .map(|answer| answer.to_string())
        .unwrap_or_else(|error| error.to_string());
    assert!(refused.contains("at most 128 closings"), "{refused}");
    // No token was made for a bond nobody took as one.
    assert!(t
        .chain
        .open::<_, BondTable>()
        .get_index_pk()
        .get(&3)
        .is_none());
    Ok(())
}

/// A REDEEMED BOND'S PSI IS PAID INTO THE REDEEMER'S OWN BALANCE WHERE ITS
/// WALLET LETS PSI'S PAYMENT LAND, AND IS OTHERWISE HELD AT PSI (the owner,
/// 2026-12-20: "It should redeem directly to your balance ... psi ->
/// user:user or psi -> psi:user"). Psi asks the token service which it
/// will be (`canReceive`): accept (1) lands; ask (0, the setting an
/// account starts with) and reject (2) are held at psi, from where the
/// redeemer's own transfer takes the psi home, a rejecting wallet's too
/// (its setting binds what OTHERS send it). So nothing psi pays waits, and
/// no redemption is refused for how a wallet is set.
///
/// THE FAULTS THIS CATCHES: the psi sent to a balance that does not let it
/// land (it waits under psi, or the redemption is refused); the psi of a
/// wallet that takes it still held at psi; a redemption held at psi
/// counted as not redeemed, or its bonds kept.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn a_redeemed_bonds_psi_goes_to_the_redeemers_balance_where_it_lands_and_is_held_at_psi_otherwise(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    t.deposit(t.token, alice, 100 * UNIT);
    t.deposit(t.token, bob, 300 * UNIT);
    t.psi(alice).bid(1, 100 * UNIT).get()?;
    t.psi(bob).bid(1, 300 * UNIT).get()?;
    // 1,000 bonds for 400 psi: a quarter alice's, taken as tokens; bob's stay in the pool.
    t.at(t.cal.time_of(0) + 1);
    t.psi(alice).claim(0, 1).get()?;
    let bond = t
        .chain
        .open::<_, BondTable>()
        .get_index_pk()
        .get(&1)
        .expect("the bond's token")
        .token;
    t.at(t.cal.time_of(1));
    // What the token service says of psi's payment into `to`'s balance (0 fail, 1 land, 2 wait),
    // and what psi's query says of it to whoever is about to be paid (`lands`): the two agree.
    let lands = |to: AccountNumber| {
        let says = t
            .tok(to)
            .canReceive(t.token, Address::own(PSI), Address::own(to))
            .get()
            .unwrap();
        let query = t.query(&format!(r#"query {{ lands(account: "{to}") }}"#));
        assert_eq!(query["lands"], json!(says == 1), "{to}: {says}");
        says
    };
    // A TRANSFER THAT WAITS would be kept at `{psi, receiver, waiting, its number}`, and the
    // token service numbers a transfer by its block's time and its place in the block: those of
    // the block that began at `time`, first to sixteenth, that are there for `to`.
    let waiting = |to: AccountNumber, time: u64| -> Vec<(u64, u64)> {
        (0..16)
            .map(|place| time << 32 | place)
            .map(|tag| {
                (
                    tag,
                    t.tok(to)
                        .getEscrow(
                            t.token,
                            Address::tagged(PSI, to, tokens::Kind::WAITING, tokens::Tag(tag)),
                        )
                        .get()
                        .unwrap(),
                )
            })
            .filter(|(_, row)| row.exists)
            .map(|(tag, row)| (tag, row.amount.value))
            .collect()
    };

    // BOB'S WALLET ASKS FIRST (the setting an account starts with): his 750 psi are HELD AT PSI,
    // the reserves' 400 and the 350 newly issued together. Nothing waits under psi, and nothing
    // is in his balance yet. The bonds are redeemed: counted, and gone from the pool.
    t.tok(bob).setState(t.token, 0).get()?;
    assert_eq!(lands(bob), 2);
    let own_bob = t.balance(t.token, bob);
    let time = t.now();
    t.psi(bob).redeem(0, 1).get()?;
    assert_eq!(waiting(bob, time), Vec::<(u64, u64)>::new());
    assert_eq!(
        (
            t.balance(t.token, bob) - own_bob,
            t.held(t.token, bob),
            t.bid(bob, 0, 1)
        ),
        (0, 750 * UNIT, None)
    );
    let totals = t.totals();
    assert_eq!(
        (totals.redeemed, totals.minted_redeem, totals.reserves),
        (750 * UNIT, 350 * UNIT, 0)
    );
    // HIS OWN TRANSFER TAKES IT HOME (what his wallet adds to the same transaction where he says
    // yes): it lands, whatever his wallet asks of what others send.
    assert_eq!(t.take_home(t.token, bob, 750 * UNIT), "");
    assert_eq!(
        (t.balance(t.token, bob) - own_bob, t.held(t.token, bob)),
        (750 * UNIT, 0)
    );

    // ALICE'S WALLET REJECTS PSI: the redemption is NOT refused. Her bonds are retired and
    // counted, and the psi is held at psi; nothing reached her balance.
    t.tok(alice).setState(t.token, 2).get()?;
    assert_eq!(lands(alice), 0);
    let own_alice = t.balance(t.token, alice);
    let time = t.now();
    t.psi(alice).redeemBonds(1, 100 * UNIT).get()?;
    assert_eq!(waiting(alice, time), Vec::<(u64, u64)>::new());
    assert_eq!(
        (
            t.held(bond, alice),
            t.held(t.token, alice),
            t.balance(t.token, alice) - own_alice,
            t.totals().redeemed
        ),
        (150 * UNIT, 100 * UNIT, 0, 850 * UNIT)
    );
    // A wallet that rejects psi still takes its own home: rejecting binds what others send.
    assert_eq!(t.take_home(t.token, alice, 100 * UNIT), "");
    assert_eq!(
        (
            t.balance(t.token, alice) - own_alice,
            t.held(t.token, alice)
        ),
        (100 * UNIT, 0)
    );

    // SET TO LET PSI IN, it lands at once: in her balance in the one action, and nothing waits
    // or is held at psi.
    t.tok(alice).setState(t.token, 1).get()?;
    assert_eq!(lands(alice), 1);
    let time = t.now();
    t.psi(alice).redeemBonds(1, 150 * UNIT).get()?;
    assert_eq!(waiting(alice, time), Vec::<(u64, u64)>::new());
    assert_eq!(
        (
            t.balance(t.token, alice) - own_alice,
            t.held(t.token, alice),
            t.held(bond, alice),
            t.totals().redeemed
        ),
        (250 * UNIT, 0, 0, FOR_SALE)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn a_days_psi_is_divided_as_the_btc_was_paid(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    assert_eq!(err0(t.psi(alice).bidBtc(0)), BAD_AMOUNT);
    assert!(err0(t.psi(alice).bidBtc(1)).contains("insufficient balance"));
    t.deposit(t.btc, alice, 3_000);
    t.deposit(t.btc, bob, 1_000);
    let today = t.cal.day_at(t.now() as u32);
    t.said();
    t.psi(alice).bidBtc(3_000).get()?;
    assert_eq!(
        t.said(),
        vec![
            (
                None,
                PsiUi::Day {
                    day: today,
                    btc: 3_000,
                    psi: BTC_RATE
                }
            ),
            (
                Some(vec![alice]),
                PsiUi::BtcBid {
                    account: alice,
                    day: today,
                    paid: 3_000
                }
            ),
            (
                None,
                PsiUi::Carry {
                    term: DAY_POOL,
                    since: today + 1
                }
            ),
            (
                None,
                PsiUi::Totals {
                    reserves: 0,
                    sold: 0,
                    redeemed: 0,
                    paid_lines: 0,
                    paid_btc: 0,
                    minted_lines: 0,
                    minted_redeem: 0,
                    minted_btc: 0,
                    btc: 3_000
                }
            ),
        ]
    );
    t.psi(bob).bidBtc(1_000).get()?;
    assert!(!t
        .said()
        .iter()
        .any(|(_, event)| matches!(event, PsiUi::Carry { .. })));
    assert_eq!((t.held(t.btc, alice), t.balance(t.btc, PSI)), (0, 4_000));
    assert_eq!(err0(t.psi(alice).claimDay(today)), STILL_OPEN);
    assert_eq!(err0(t.psi(carol).claimDay(today)), NOTHING_THERE);

    // The next day: three quarters of the day's psi are alice's, newly issued (the reserves are empty).
    t.at((today as u64 + 1) * DAY as u64);
    let (own_alice, own_bob) = (t.balance(t.token, alice), t.balance(t.token, bob));
    t.said();
    t.psi(alice).claimDay(today).get()?;
    assert_eq!(
        t.said(),
        vec![
            (
                Some(vec![alice]),
                PsiUi::BtcBid {
                    account: alice,
                    day: today,
                    paid: 0
                }
            ),
            (
                None,
                PsiUi::Totals {
                    reserves: 0,
                    sold: 0,
                    redeemed: 0,
                    paid_lines: 0,
                    paid_btc: 525 * UNIT,
                    minted_lines: 0,
                    minted_redeem: 0,
                    minted_btc: 525 * UNIT,
                    btc: 4_000
                }
            ),
        ]
    );
    // INTO HER OWN BALANCE, in the one action (her wallet lets psi sent by another land):
    // nothing of it is held at psi.
    assert_eq!(
        (
            t.held(t.token, alice),
            t.balance(t.token, alice) - own_alice
        ),
        (0, 525 * UNIT)
    );
    assert_eq!(err0(t.psi(alice).claimDay(today)), NOTHING_THERE);
    // Bob's wallet asks first: his psi is held at psi, and his own transfer takes it home.
    t.tok(bob).setState(t.token, 0).get()?;
    t.psi(bob).claimDay(today).get()?;
    assert_eq!(
        (
            t.held(t.token, bob),
            t.balance(t.token, bob) - own_bob,
            t.totals().paid_btc
        ),
        (175 * UNIT, 0, BTC_RATE)
    );
    assert_eq!(t.take_home(t.token, bob, 175 * UNIT), "");
    assert_eq!(
        (t.held(t.token, bob), t.balance(t.token, bob) - own_bob),
        (0, 175 * UNIT)
    );
    // A payment now is for the new day.
    t.deposit(t.btc, bob, 5);
    t.psi(bob).bidBtc(5).get()?;
    assert_eq!(
        t.chain
            .open::<_, DayTable>()
            .get_index_pk()
            .get(&(today + 1)),
        Some(Day {
            day: today + 1,
            btc: 5,
            psi: BTC_RATE
        })
    );
    Ok(())
}

/// WHO PAYS BTC NEED NEVER HAVE ACCEPTED PSI: its day's psi is then held at
/// psi (an account that has not accepted a token is paid nothing into its
/// balance, and psi sends it nothing that would wait), and is its own to
/// take home once it accepts psi.
///
/// THE FAULTS THIS CATCHES: the day's psi sent to a balance that is not
/// there (it waits under psi); a claim refused because the account never
/// accepted psi.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn the_days_psi_of_an_account_that_never_accepted_psi_is_held_at_psi(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (bob, carol) = (account!("bob"), account!("carol"));
    // Carol accepts btc alone, and bob sends her some.
    t.tok(carol).accept(t.btc).get()?;
    t.tok(carol).setState(t.btc, 1).get()?;
    t.tok(bob)
        .transfer(
            t.btc,
            Address::own(bob),
            Address::own(carol),
            2_000.into(),
            memo(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    t.deposit(t.btc, carol, 2_000);
    let today = t.cal.day_at(t.now() as u32);
    t.psi(carol).bidBtc(2_000).get()?;
    t.at((today as u64 + 1) * DAY as u64);
    // Sent to her balance it would wait: so it is not sent there, and psi's query says so.
    assert_eq!(
        t.tok(carol)
            .canReceive(t.token, Address::own(PSI), Address::own(carol))
            .get()?,
        2
    );
    assert_eq!(
        t.query(r#"query { lands(account: "carol") }"#)["lands"],
        json!(false)
    );
    t.psi(carol).claimDay(today).get()?;
    assert_eq!(
        (t.held(t.token, carol), t.totals().paid_btc),
        (BTC_RATE, BTC_RATE)
    );
    // Hers to take home once she has accepted psi, and not before.
    let refused = t.take_home(t.token, carol, BTC_RATE);
    assert!(
        refused.contains("the account has not accepted this token"),
        "{refused}"
    );
    t.tok(carol).accept(t.token).get()?;
    assert_eq!(t.take_home(t.token, carol, BTC_RATE), "");
    assert_eq!(
        (t.held(t.token, carol), t.balance(t.token, carol)),
        (0, BTC_RATE)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn a_budget_line_is_paid_for_the_time_passed_by_whoever_asks(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let to = Address::held(PSI, carol, HELD);
    assert_eq!(err0(t.psi(alice).setLine(0, to, 70 * UNIT)), ONLY_PSI);
    assert_eq!(err0(t.psi(PSI).setLine(16, to, 70 * UNIT)), BAD_LINE);
    assert_eq!(
        err0(t.psi(PSI).setLine(0, to, crate::MAX_RATE + 1)),
        BAD_LINE
    );
    assert_eq!(err0(t.psi(bob).payLine(0)), NO_LINE);
    let t0 = t.cal.anchor as u64;
    // What is in the reserves when the line is first paid: 10 psi.
    t.deposit(t.token, alice, 10 * UNIT);
    t.psi(alice).bid(1, 10 * UNIT).get()?;
    let issued = t.issued(t.token);
    t.said();
    t.at(t0);
    t.psi(PSI).setLine(0, to, 70 * UNIT).get()?;
    let line = |paid_since: u64, paid: u64, minted: u64| PsiUi::Line {
        id: 0,
        to,
        rate: 70 * UNIT,
        since: t0 as u32,
        carried: 0,
        paid_since,
        paid,
        minted,
    };
    assert_eq!(t.said(), vec![(None, line(0, 0, 0))]);
    // A line that has not yet come to the smallest unit is due nothing: 70 units a day, some seconds on.
    t.psi(PSI).setLine(1, to, 70).get()?;
    assert_eq!(err0(t.psi(bob).payLine(1)), NOTHING_DUE);
    t.said();

    // Half a day on: 35 psi are due; 10 from the reserves, 25 newly issued.
    t.at(t0 + 43_200);
    t.psi(bob).payLine(0).get()?;
    assert_eq!(
        t.said(),
        vec![
            (
                None,
                PsiUi::Totals {
                    reserves: 0,
                    sold: FOR_SALE,
                    redeemed: 0,
                    paid_lines: 35 * UNIT,
                    paid_btc: 0,
                    minted_lines: 25 * UNIT,
                    minted_redeem: 0,
                    minted_btc: 0,
                    btc: 0
                }
            ),
            (None, line(35 * UNIT, 35 * UNIT, 25 * UNIT)),
        ]
    );
    assert_eq!(
        (t.held(t.token, carol), t.issued(t.token)),
        (35 * UNIT, issued + 25 * UNIT)
    );

    // A new rate and a new address: nothing is paid by that. The 35 psi due at the old rate stay due, and
    // the count starts again.
    t.at(t0 + 86_400);
    let to_bob = Address::held(PSI, bob, HELD);
    t.psi(PSI).setLine(0, to_bob, 7 * UNIT).get()?;
    assert_eq!(
        t.said(),
        vec![(
            None,
            PsiUi::Line {
                id: 0,
                to: to_bob,
                rate: 7 * UNIT,
                since: t0 as u32 + 86_400,
                carried: 35 * UNIT,
                paid_since: 0,
                paid: 35 * UNIT,
                minted: 25 * UNIT
            }
        )]
    );
    assert_eq!(
        (t.held(t.token, carol), t.issued(t.token)),
        (35 * UNIT, issued + 25 * UNIT)
    );
    // A day on, whoever asks: the 35 carried and 7 at the new rate, to the line's address as it is now.
    t.at(t0 + 2 * 86_400);
    t.psi(alice).payLine(0).get()?;
    assert_eq!(
        (t.held(t.token, bob), t.held(t.token, carol)),
        (42 * UNIT, 35 * UNIT)
    );
    let row = t
        .chain
        .open::<_, LineTable>()
        .get_index_pk()
        .get(&0)
        .unwrap();
    assert_eq!(
        (
            row.rate,
            row.since,
            row.carried.unwrap_or(0),
            row.paid_since,
            row.paid,
            row.minted
        ),
        (
            7 * UNIT,
            t0 as u32 + 86_400,
            35 * UNIT,
            42 * UNIT,
            77 * UNIT,
            67 * UNIT
        )
    );
    // An ended line stays due what it was: half a day at 7 a day.
    t.at(t0 + 2 * 86_400 + 43_200);
    t.psi(PSI).setLine(0, to_bob, 0).get()?;
    t.at(t0 + 4 * 86_400);
    t.psi(carol).payLine(0).get()?;
    assert_eq!(t.held(t.token, bob), 45 * UNIT + UNIT / 2);
    assert_eq!(err0(t.psi(carol).payLine(0)), NOTHING_DUE);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn a_line_whose_address_cannot_be_paid_can_still_be_set_to_another(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (bob, dave) = (account!("bob"), account!("dave"));
    // dave is an account that rejects psi's token: nothing can be paid into its balance. (What is paid to
    // an account that has only not accepted it yet does not fail: it waits for that account, under psi.)
    t.chain.new_account(dave)?;
    t.tok(dave).accept(t.token).get()?;
    t.tok(dave).setState(t.token, 2).get()?;
    let t0 = t.cal.anchor as u64;
    t.at(t0);
    t.psi(PSI).setLine(3, Address::own(dave), 70 * UNIT).get()?;
    t.at(t0 + 43_200);
    let refused = err0(t.psi(bob).payLine(3));
    assert!(
        refused.contains("the receiver rejects this token"),
        "{refused}"
    );
    assert_eq!(t.totals().paid_lines, 0);
    // psi points the line somewhere that can be paid: what was due is not lost and is paid there.
    t.psi(PSI)
        .setLine(3, Address::held(PSI, bob, HELD), 70 * UNIT)
        .get()?;
    t.at(t0 + 86_400);
    t.psi(bob).payLine(3).get()?;
    // bob held nothing at psi before.
    let paid = t.held(t.token, bob);
    let row = t
        .chain
        .open::<_, LineTable>()
        .get_index_pk()
        .get(&3)
        .unwrap();
    // Half a day and the second the refused action took was carried (each action is a block of its own);
    // the whole day is paid, less the part of a smallest unit that setting the line rounded away.
    let carried = row.carried.unwrap_or(0);
    assert!(
        carried >= 35 * UNIT && carried < 35 * UNIT + UNIT / 100,
        "{row:?}"
    );
    assert!(paid + 1 >= 70 * UNIT && paid <= 70 * UNIT, "{paid}");
    assert_eq!((row.paid, t.totals().paid_lines), (paid, paid));
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Psi"))]
fn what_is_paid_into_psis_balance_is_counted_into_the_reserves(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let alice = account!("alice");
    t.psi(alice).count().get()?;
    assert!(t.said().is_empty());
    // A gift lands in psi's own balance (it takes payments since it was started).
    t.tok(alice)
        .transfer(
            t.token,
            Address::own(alice),
            Address::own(PSI),
            (40 * UNIT).into(),
            memo(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    assert_eq!(
        (t.balance(t.token, PSI), t.totals().reserves),
        (40 * UNIT, 0)
    );
    t.psi(alice).count().get()?;
    assert_eq!(t.totals().reserves, 40 * UNIT);
    assert_eq!(t.said().len(), 1);
    Ok(())
}

/// WHAT NOBODY BOUGHT ROLLS OVER (the owner, 2026-12-19): a pool that took
/// no payment sold nothing, and what it had for sale is for sale in the
/// next pool of its term, with that pool's own; a day nobody paid btc in
/// likewise. The pool that takes a payment sells all of it, and the one
/// after starts with its own alone.
///
/// THE FAULTS THIS CATCHES: an empty pool's bonds lost; what rolled over
/// counted one closing short or over, or given to another term's pool, or
/// sold twice (still carried after the pool that sold it); the room, what
/// is sold and what falls due not counted from what the pool really sells.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn what_a_pool_did_not_sell_is_for_sale_in_the_next(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    t.deposit(t.token, alice, 9_000 * UNIT);
    t.deposit(t.token, bob, 9_000 * UNIT);
    // Closing 0: the pool of 1 moon sells; the pool of 3 moons takes nothing.
    t.psi(alice).bid(1, 10 * UNIT).get()?;
    assert_eq!(t.pool(0, 1).unwrap().bonds, FOR_SALE);
    // Closing 1 goes by with no payment into either.
    // Closing 2: the pool of 1 moon sells its own and closing 1's; the pool of 3 moons all three.
    t.at(t.cal.time_of(1) + 1);
    t.said();
    t.psi(alice).bid(3, 30 * UNIT).get()?;
    assert_eq!(
        t.said()[..4],
        [
            (
                None,
                PsiUi::Pool {
                    closing: 2,
                    term: 3,
                    paid: 30 * UNIT,
                    bonds: 3 * FOR_SALE
                }
            ),
            (
                Some(vec![alice]),
                PsiUi::Bid {
                    account: alice,
                    closing: 2,
                    term: 3,
                    paid: 30 * UNIT
                }
            ),
            (None, PsiUi::Carry { term: 3, since: 3 }),
            (
                None,
                PsiUi::Maturing {
                    maturity: 5,
                    sold: 3 * FOR_SALE,
                    redeemed: 0
                }
            ),
        ]
    );
    t.psi(bob).bid(1, 20 * UNIT).get()?;
    assert_eq!(
        (t.pool(2, 3).unwrap().bonds, t.pool(2, 1).unwrap().bonds),
        (3 * FOR_SALE, 2 * FOR_SALE)
    );
    // All of it is sold, and all of it falls due at that pool's maturity.
    assert_eq!(t.totals().sold, FOR_SALE + 3 * FOR_SALE + 2 * FOR_SALE);
    assert_eq!(
        t.maturing(0, 9),
        vec![(1, FOR_SALE, 0), (3, 2 * FOR_SALE, 0), (5, 3 * FOR_SALE, 0)]
    );
    // The pool takes one psi for each bond it sells: the room is of all three closings' bonds.
    assert_eq!(
        err0(t.psi(bob).bid(3, 3 * FOR_SALE - 30 * UNIT + 1)),
        NO_ROOM
    );
    t.psi(bob).bid(3, 3 * FOR_SALE - 30 * UNIT).get()?;
    // A later payment into a pool that sold changes nothing of what is carried.
    assert_eq!(
        t.query("query { carry { term since } }")["carry"],
        json!([
            { "term": DAY_POOL, "since": t.cal.day_at(t.cal.anchor - DAY) },
            { "term": 1, "since": 3 },
            { "term": 3, "since": 3 },
            { "term": 6, "since": 0 },
            { "term": 12, "since": 0 },
            { "term": 24, "since": 0 },
            { "term": 60, "since": 0 },
            { "term": 120, "since": 0 },
        ])
    );
    // Whoever paid has their share of all the pool sold: alice 30 of 3,000 paid, of 3,000 bonds.
    t.at(t.cal.time_of(2) + 1);
    t.psi(alice).claim(2, 3).get()?;
    let bond = t
        .chain
        .open::<_, BondTable>()
        .get_index_pk()
        .get(&5)
        .unwrap()
        .token;
    assert_eq!(t.held(bond, alice), 30 * UNIT);
    // Closing 3: each of the two has its own alone again.
    t.psi(alice).bid(1, UNIT).get()?;
    t.psi(alice).bid(3, UNIT).get()?;
    assert_eq!(
        (t.pool(3, 1).unwrap().bonds, t.pool(3, 3).unwrap().bonds),
        (FOR_SALE, FOR_SALE)
    );
    // A term nobody ever paid into carries from the first closing: 6 moons at closing 3 sells four.
    t.psi(alice).bid(6, UNIT).get()?;
    assert_eq!(t.pool(3, 6).unwrap().bonds, 4 * FOR_SALE);

    // THE DAY'S POOL LIKEWISE: two days nobody paid btc in, and the third sells the psi of all three.
    t.deposit(t.btc, alice, 400);
    t.deposit(t.btc, bob, 101);
    let day = t.cal.day_at(t.now() as u32);
    let since = t.cal.day_at(t.cal.anchor - DAY);
    let days = u64::from(day - since) + 1;
    assert!(days > 2);
    t.said();
    t.psi(alice).bidBtc(300).get()?;
    assert_eq!(
        t.said()[..3],
        [
            (
                None,
                PsiUi::Day {
                    day,
                    btc: 300,
                    psi: days * BTC_RATE
                }
            ),
            (
                Some(vec![alice]),
                PsiUi::BtcBid {
                    account: alice,
                    day,
                    paid: 300
                }
            ),
            (
                None,
                PsiUi::Carry {
                    term: DAY_POOL,
                    since: day + 1
                }
            ),
        ]
    );
    t.psi(bob).bidBtc(100).get()?;
    // The next day sells a day's psi alone; alice has three quarters of all that rolled into the day before.
    t.at((u64::from(day) + 1) * u64::from(DAY));
    t.psi(bob).bidBtc(1).get()?;
    assert_eq!(
        t.chain
            .open::<_, DayTable>()
            .get_index_pk()
            .get(&(day + 1))
            .unwrap()
            .psi,
        BTC_RATE
    );
    // (Into her own balance: her wallet lets psi sent by another land.)
    let before = t.balance(t.token, alice);
    t.psi(alice).claimDay(day).get()?;
    assert_eq!(t.balance(t.token, alice) - before, days * BTC_RATE / 4 * 3);
    Ok(())
}

/// A reader of the queries that then hears only the events.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    config: Value,
    totals: Value,
    pools: Vec<Value>,
    days: Vec<Value>,
    lines: Vec<Value>,
    bonds: Vec<Value>,
    maturing: Vec<Value>,
    carry: Vec<Value>,
    bids: Vec<Value>,
    btc_bids: Vec<Value>,
}

const PUBLIC: &str = "config { token btc anchor period day forSale btcRate precision btcPrecision } totals { reserves sold redeemed paidLines paidBtc mintedLines mintedRedeem mintedBtc btc } pools(from: 0, to: 11) { closing term paid bonds } lines { id trustee beneficiary kind tag rate since carried paidSince paid minted } carry { term since }";

impl Seen {
    fn read(t: &T, user: AccountNumber, first_day: u32) -> Seen {
        let public = t.query(&format!("query {{ {PUBLIC} days(from: {first_day}, to: {}) {{ day btc psi }} bonds(maturities: [1, 3]) {{ maturity token }} allBonds {{ rows {{ maturity token }} more }} maturing(from: 0, to: 127) {{ maturity sold redeemed }} }}", first_day + 30));
        let mine = t.query_as(user, &format!("query {{ bids(account: \"{user}\") {{ rows {{ closing term paid poolPaid poolBonds }} more }} btcBids(account: \"{user}\") {{ rows {{ day paid dayBtc dayPsi }} more }} }}"));
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        // The list of every bond that has a token says what the lookups by maturity say.
        assert_eq!(
            (
                list(&public["allBonds"]["rows"]),
                &public["allBonds"]["more"]
            ),
            (
                list(&public["bonds"])
                    .into_iter()
                    .filter(|b| !b.is_null())
                    .collect(),
                &json!(false)
            )
        );
        Seen {
            config: public["config"].clone(),
            totals: public["totals"].clone(),
            pools: list(&public["pools"]),
            days: list(&public["days"]),
            lines: list(&public["lines"]),
            bonds: list(&public["allBonds"]["rows"]),
            maturing: list(&public["maturing"]),
            carry: list(&public["carry"]),
            bids: list(&mine["data"]["bids"]["rows"]),
            btc_bids: list(&mine["data"]["btcBids"]["rows"]),
        }
    }

    /// One event, put into what is held: nothing is read.
    fn apply(&mut self, user: AccountNumber, (readers, event): &Said) {
        // What is said to somebody else is not this reader's.
        if readers.as_ref().is_some_and(|r| !r.contains(&user)) {
            return;
        }
        fn put(list: &mut Vec<Value>, keys: &[&str], row: Value, keep: bool) {
            list.retain(|held| keys.iter().any(|k| held[k] != row[k]));
            if keep {
                list.push(row);
                list.sort_by_key(|r| {
                    keys.iter()
                        .map(|k| r[k].as_u64().unwrap())
                        .collect::<Vec<_>>()
                });
            }
        }
        match event.clone() {
            PsiUi::Config {
                token,
                btc,
                anchor,
                period,
                day,
                for_sale,
                btc_rate,
                precision,
                btc_precision,
            } => {
                self.config = json!({ "token": token, "btc": btc, "anchor": anchor, "period": period, "day": day, "forSale": for_sale, "btcRate": btc_rate, "precision": precision, "btcPrecision": btc_precision })
            }
            PsiUi::Totals {
                reserves,
                sold,
                redeemed,
                paid_lines,
                paid_btc,
                minted_lines,
                minted_redeem,
                minted_btc,
                btc,
            } => {
                self.totals = json!({ "reserves": reserves, "sold": sold, "redeemed": redeemed, "paidLines": paid_lines, "paidBtc": paid_btc, "mintedLines": minted_lines, "mintedRedeem": minted_redeem, "mintedBtc": minted_btc, "btc": btc })
            }
            // A pool's totals are also in the reader's own payment into it; a day's likewise.
            PsiUi::Pool {
                closing,
                term,
                paid,
                bonds,
            } => {
                put(
                    &mut self.pools,
                    &["closing", "term"],
                    json!({ "closing": closing, "term": term, "paid": paid, "bonds": bonds }),
                    true,
                );
                for mine in self
                    .bids
                    .iter_mut()
                    .filter(|b| b["closing"] == json!(closing) && b["term"] == json!(term))
                {
                    mine["poolPaid"] = json!(paid);
                    mine["poolBonds"] = json!(bonds);
                }
            }
            // (The pool's event is said before the payment's: its totals are held by then.)
            PsiUi::Bid {
                closing,
                term,
                paid,
                ..
            } => {
                let pool = self
                    .pools
                    .iter()
                    .find(|p| p["closing"] == json!(closing) && p["term"] == json!(term))
                    .cloned()
                    .unwrap_or_default();
                put(
                    &mut self.bids,
                    &["closing", "term"],
                    json!({ "closing": closing, "term": term, "paid": paid, "poolPaid": pool["paid"], "poolBonds": pool["bonds"] }),
                    paid > 0,
                )
            }
            PsiUi::Day { day, btc, psi } => {
                put(
                    &mut self.days,
                    &["day"],
                    json!({ "day": day, "btc": btc, "psi": psi }),
                    true,
                );
                for mine in self.btc_bids.iter_mut().filter(|b| b["day"] == json!(day)) {
                    mine["dayBtc"] = json!(btc);
                    mine["dayPsi"] = json!(psi);
                }
            }
            PsiUi::BtcBid { day, paid, .. } => {
                let of_day = self
                    .days
                    .iter()
                    .find(|d| d["day"] == json!(day))
                    .cloned()
                    .unwrap_or_default();
                put(
                    &mut self.btc_bids,
                    &["day"],
                    json!({ "day": day, "paid": paid, "dayBtc": of_day["btc"], "dayPsi": of_day["psi"] }),
                    paid > 0,
                )
            }
            PsiUi::Line {
                id,
                to,
                rate,
                since,
                carried,
                paid_since,
                paid,
                minted,
            } => put(
                &mut self.lines,
                &["id"],
                json!({ "id": id, "trustee": to.trustee.to_string(), "beneficiary": to.beneficiary.to_string(), "kind": to.kind.value(), "tag": to.tag.value(), "rate": rate, "since": since, "carried": carried, "paidSince": paid_since, "paid": paid, "minted": minted }),
                true,
            ),
            PsiUi::Bond { maturity, token } => put(
                &mut self.bonds,
                &["maturity"],
                json!({ "maturity": maturity, "token": token }),
                true,
            ),
            PsiUi::Maturing {
                maturity,
                sold,
                redeemed,
            } => put(
                &mut self.maturing,
                &["maturity"],
                json!({ "maturity": maturity, "sold": sold, "redeemed": redeemed }),
                true,
            ),
            PsiUi::Carry { term, since } => put(
                &mut self.carry,
                &["term"],
                json!({ "term": term, "since": since }),
                true,
            ),
        }
    }
}

/// EVERY QUERY STAYS TRUE BY THE EVENTS ALONE: what a reader held, with
/// the events of every action applied in order and nothing read, is what
/// the queries answer afterwards. Every action that changes anything a
/// query shows is in the scenario.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn a_reader_who_applies_the_events_holds_what_the_queries_answer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain)?;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let first_day = t.cal.day_at(t.now() as u32);
    t.said();
    let mut held = Seen::read(&t, alice, first_day);
    assert_eq!(held.config, Value::Null);
    let mut step = |name: &str, act: &dyn Fn()| {
        act();
        for said in t.said() {
            held.apply(alice, &said);
        }
        assert_eq!(held, Seen::read(&t, alice, first_day), "after {name}");
    };
    step("start", &|| {
        t.psi(PSI)
            .start(
                t.token,
                t.cal.anchor,
                t.cal.period,
                t.cal.day,
                FOR_SALE,
                BTC_RATE,
            )
            .get()
            .unwrap()
    });
    step("setBtc", &|| t.psi(PSI).setBtc(t.btc).get().unwrap());
    t.deposit(t.token, alice, 1_000 * UNIT);
    t.deposit(t.token, bob, 1_000 * UNIT);
    t.deposit(t.btc, alice, 500);
    t.deposit(t.btc, bob, 500);
    step("bid", &|| t.psi(alice).bid(1, 30 * UNIT).get().unwrap());
    step("another's bid", &|| {
        t.psi(bob).bid(1, 10 * UNIT).get().unwrap()
    });
    step("bid again", &|| {
        t.psi(alice).bid(3, 20 * UNIT).get().unwrap()
    });
    step("bidBtc", &|| t.psi(alice).bidBtc(300).get().unwrap());
    step("another's bidBtc", &|| {
        t.psi(bob).bidBtc(100).get().unwrap()
    });
    step("setLine", &|| {
        t.psi(PSI)
            .setLine(2, Address::held(PSI, carol, HELD), 70 * UNIT)
            .get()
            .unwrap()
    });
    t.at(t.cal.time_of(0) + 1);
    step("payLine", &|| t.psi(bob).payLine(2).get().unwrap());
    step("claimDay", &|| {
        t.psi(alice).claimDay(first_day).get().unwrap()
    });
    step("another's claim", &|| t.psi(bob).claim(0, 1).get().unwrap());
    step("claim", &|| t.psi(alice).claim(0, 1).get().unwrap());
    // Two days on which nobody paid btc in: the third sells the psi of all three.
    t.at(t.cal.time_of(0) + 1 + 2 * DAY as u64);
    step(
        "bidBtc into a day that what nobody bought rolled into",
        &|| t.psi(bob).bidBtc(50).get().unwrap(),
    );
    t.at(t.cal.time_of(3));
    step("redeemBonds", &|| {
        t.psi(alice).redeemBonds(1, 100 * UNIT).get().unwrap()
    });
    step("redeem", &|| t.psi(alice).redeem(0, 3).get().unwrap());
    // (A second after closing 3: closing 4 is open.) The pools of 6 moons took nothing at the
    // closings 0 to 3: the one at 4 sells all five.
    step(
        "bid into a pool that what nobody bought rolled into",
        &|| t.psi(bob).bid(6, 40 * UNIT).get().unwrap(),
    );
    step("setLine again", &|| {
        t.psi(PSI).setLine(2, Address::own(alice), 0).get().unwrap()
    });
    t.tok(bob)
        .transfer(
            t.token,
            Address::own(bob),
            Address::own(PSI),
            UNIT.into(),
            memo(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    step("count", &|| t.psi(carol).count().get().unwrap());
    // It was a scenario worth the name: something of every kind is held.
    assert!(
        !held.pools.is_empty()
            && !held.days.is_empty()
            && !held.lines.is_empty()
            && !held.bonds.is_empty()
    );
    // What falls due: the closings bonds were sold for, and of each what was redeemed.
    assert_eq!(
        held.maturing,
        vec![
            json!({ "maturity": 1, "sold": FOR_SALE, "redeemed": 100 * UNIT }),
            json!({ "maturity": 3, "sold": FOR_SALE, "redeemed": FOR_SALE }),
            json!({ "maturity": 10, "sold": 5 * FOR_SALE, "redeemed": 0 }),
        ]
    );
    // What rolled over was in the scenario, of a pool and of a day.
    assert!(held
        .pools
        .contains(&json!({ "closing": 4, "term": 6, "paid": 40 * UNIT, "bonds": 5 * FOR_SALE })));
    assert!(held
        .days
        .contains(&json!({ "day": first_day + 3, "btc": 50, "psi": 3 * BTC_RATE })));
    assert!(held.carry.contains(&json!({ "term": 6, "since": 5 })));
    assert!(held
        .carry
        .contains(&json!({ "term": DAY_POOL, "since": first_day + 4 })));
    assert!(held.bids.is_empty() && held.btc_bids.is_empty());
    assert_ne!(held.totals["mintedRedeem"], json!(0));

    // An account's own payments are told to that account alone.
    let asked = format!("query {{ bids(account: \"{bob}\") {{ more }} }}");
    for answer in [
        t.query_as(alice, &asked),
        t.chain.graphql(PSI, &asked).unwrap(),
    ] {
        assert!(
            answer["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("the account itself"),
            "{answer}"
        );
    }
    Ok(())
}

/// The terms page of each token psi issues says psi's own words, which
/// the package carries: of psi, what the service does and the issuer's
/// summary; of a bond, what a bond is and when this one matures. No file
/// of psi's site is read for them.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn the_terms_pages_say_what_psi_says_of_psi_and_of_a_bond(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = started(&chain)?;
    let alice = account!("alice");
    t.deposit(t.token, alice, 300 * UNIT);
    t.psi(alice).bid(1, 300 * UNIT).get()?;
    t.at(t.cal.time_of(0) + 1);
    t.psi(alice).claim(0, 1).get()?;
    let bond = t
        .chain
        .open::<_, BondTable>()
        .get_index_pk()
        .get(&1)
        .expect("the bond's token")
        .token;
    let name = psi_core::bond_name(t.cal.time_of(1), t.cal.period);
    let date = psi_core::bond_date(&name).unwrap();
    let page = |path: &str| {
        let reply = chain.get(PSI, path).unwrap();
        assert_eq!(reply.status, 200, "{path}");
        assert_eq!(reply.contentType, "text/html", "{path}");
        String::from_utf8(reply.body.into()).unwrap()
    };

    // The text is the package's Markdown said plainly: a heading is a
    // paragraph of its own, the points are lines with a bullet, and no mark
    // of the Markdown is left in what a person reads.
    let unmarked = |shown: &str| {
        for mark in ["**", "<p>#", "<br>#", "<p>- ", "<br>- "] {
            assert!(!shown.contains(mark), "{mark}: {shown}");
        }
        assert!(!shown.contains("longer than this page shows"), "{shown}");
    };
    let of_psi = page("/token/psi/terms");
    for words in [
        "<p>PSI Token Terms</p>",
        "<p>• Token: psi<br>• Issuer: the account psi, which runs the psi service<br>",
        "<p>1. About PSI</p>",
        "Every blockchain requires a token for internal accounting",
        "performance bond posted",
        "<p>3.1 Bond pools</p>",
        "<br>• A payment cannot be taken back.<br>",
        "The bonds it had for sale are added to the next pool of the same term.",
        "Its PSI is added to the next day&#39;s pool.",
        "out of the issuer&#39;s reserves first",
        "<p>4. Accepting these terms</p>",
    ] {
        assert!(of_psi.contains(words), "{words}: {of_psi}");
    }
    assert!(!of_psi.contains("PSI Bond Terms"), "{of_psi}");
    unmarked(&of_psi);

    // By its name and by its number: the same page.
    for path in [
        format!("/token/{name}/terms"),
        format!("/token/{bond}/terms"),
    ] {
        let of_bond = page(&path);
        for words in [
            "<p>PSI Bond Terms</p>".to_string(),
            format!("<p>• Token: {name}<br>"),
            format!("<br>• Matures: {date} (UTC)<br>"),
            "<p>2. Redemption</p>".to_string(),
            "is paid one PSI for each bond".to_string(),
        ] {
            assert!(of_bond.contains(&words), "{path} {words}: {of_bond}");
        }
        unmarked(&of_bond);
        assert!(!of_bond.contains("Every blockchain requires"), "{of_bond}");
        assert!(
            !of_bond.contains("{name}") && !of_bond.contains("{date}"),
            "{of_bond}"
        );
    }
    Ok(())
}

/// The store's `listIfReady` as this package's install script sends it,
/// sent by psi; the error it failed with, if any. (The store's own crate is
/// not a dependency of the tests: it would bring the store's, the file
/// store's and the relay's sources into what this package is built from.
/// So the action is named and its arguments packed here: the record of its
/// four texts, as packages/user/AppStore/service declares them.)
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
            sender: PSI,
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

/// The package brings the whole app: its site (the page, the client plugin,
/// the terminal view and the store's listing), kept in Files and served by
/// the query service, and its row in the store, which it asks for itself.
/// (The page's script and sheet are named by their content: the document
/// that names them is what is asked for here.)
#[psibase::test_case(packages("Tokens", "Psi"))]
fn the_package_brings_its_site_and_lists_itself_in_the_store(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for (file, kind) in [
        ("/", "text/html"),
        ("/index.html", "text/html"),
        ("/client/client-plugin.wasm", "application/wasm"),
        ("/cli/cli.wasm", "application/wasm"),
        ("/profile.json", "application/json"),
        ("/appstore/listing.md", "text/markdown"),
        ("/appstore/img/icon.svg", "image/svg+xml"),
    ] {
        // Files keeps them compressed, so they are asked for as a browser asks.
        let reply = chain.http(&HttpRequest {
            host: "psi.psibase.io".into(),
            method: "GET".into(),
            target: file.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new(
                "Accept-Encoding",
                "gzip, deflate, br, zstd",
            )],
        })?;
        assert_eq!(reply.status, 200, "{file}");
        assert_eq!(reply.contentType, kind, "{file}");
    }
    // A path that is no file of the site, and is not the service's own.
    assert_eq!(chain.get(PSI, "/client/other.wasm")?.status, 404);
    // The queries and the terms pages are still the query service's own.
    assert_eq!(chain.get(PSI, "/pql-schema")?.status, 200);

    // THE STORE. The package's scripts send `appstore.listIfReady` as psi,
    // with the words of the listing's own profile.json. A chain made for a
    // test installs the package after its boot and stores the site after
    // the postinstall, so nothing is listed here yet; the same action sent
    // now is what the install script sends where the site is there first.
    let profile: Value = serde_json::from_str(include_str!("../../listing/profile.json")).unwrap();
    let (name, line, category) = (
        profile["name"].as_str().unwrap(),
        profile["summary"].as_str().unwrap(),
        profile["category"].as_str().unwrap(),
    );
    let script = format!(
        r#"{{ sender = "psi", service = "appstore", method = "listIfReady", data = {{ folder = "/site", name = "{name}", line = "{line}", category = "{category}" }} }}"#
    );
    assert_eq!(
        include_str!("../Cargo.toml").matches(&script).count(),
        2,
        "the postinstall and the postboot say the words of listing/profile.json: {script}"
    );
    let ask = r#"{ app(account: "psi") { card { account name line category icon } about } }"#;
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
    assert_eq!(
        app["card"],
        json!({ "account": "psi", "name": name, "line": line, "category": category, "icon": true }),
        "{listed}"
    );
    // The store reads its words from the site's own listing.
    assert!(
        app["about"]
            .as_str()
            .unwrap()
            .contains("its issuer's own app"),
        "{listed}"
    );
    Ok(())
}

/// A bond's name is a token name for any date a closing can fall on.
/// PSI'S TOKENS HAVE THEIR PICTURES (gofractally/psibase#2848): psi from
/// its start, a bond from its making, both as files of psi's own that the
/// token service was told by their content ids. The faults this catches:
/// a start that registers nothing, or a picture the store does not have
/// (the token service refuses it, and with it the start); a bond made
/// without its picture, or with psi's; `register` for psi alone, or
/// changing something when sent again, or naming a bond that is not one,
/// or not registering the pictures this code holds for tokens that name
/// none or another.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn psis_tokens_have_their_pictures_psi_from_its_start_and_a_bond_from_its_making(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain)?;
    let (alice, carol) = (account!("alice"), account!("carol"));
    let (psi_id, bond_id) = (
        psibase::package_handle_text(&coins::PSI),
        psibase::package_handle_text(&coins::BOND),
    );
    // Before psi is started: no picture, no file, and nothing to dress.
    assert_eq!(t.icon(t.token), None);
    assert_eq!(t.file(&coins::path(&coins::PSI)), None);
    assert_eq!(err0(t.psi(carol).register(vec![])), NOT_STARTED);

    t.psi(PSI)
        .start(
            t.token,
            t.cal.anchor,
            t.cal.period,
            t.cal.day,
            FOR_SALE,
            BTC_RATE,
        )
        .get()?;
    // FROM ITS START: the two files are psi's own, and psi's token has
    // psi's coin.
    assert_eq!(t.file(&coins::path(&coins::PSI)), Some(psi_id.clone()));
    assert_eq!(t.file(&coins::path(&coins::BOND)), Some(bond_id.clone()));
    assert_eq!(t.icon(t.token), Some(psi_id.clone()));

    // A BOND, FROM ITS MAKING: the bonds' face, not psi's coin.
    t.deposit(t.token, alice, 300 * UNIT);
    t.psi(alice).bid(1, 300 * UNIT).get()?;
    t.at(t.cal.time_of(0) + 1);
    t.psi(alice).claim(0, 1).get()?;
    let bond = t
        .chain
        .open::<_, BondTable>()
        .get_index_pk()
        .get(&1)
        .expect("the bond's token")
        .token;
    assert_eq!(t.icon(bond), Some(bond_id.clone()));

    // `register`: ANYBODY, and sent again it changes nothing.
    t.psi(carol).register(vec![]).get()?;
    t.psi(carol).register(vec![1]).get()?;
    assert_eq!(t.icon(t.token), Some(psi_id.clone()));
    assert_eq!(t.icon(bond), Some(bond_id.clone()));
    // Refused: a closing no bond matures at; more than 16 at once.
    assert_eq!(err0(t.psi(carol).register(vec![1, 2])), NO_BOND);
    assert_eq!(err0(t.psi(carol).register(vec![1; 17])), TOO_MANY_BONDS);
    t.psi(carol).register(vec![1; 16]).get()?;

    // REGISTERED AGAIN: tokens that do not name the pictures this code
    // holds (here the issuer took them away; after an upgrade that
    // changes a picture they name the earlier one).
    t.tok(PSI).removeIcon(t.token).get()?;
    t.tok(PSI).removeIcon(bond).get()?;
    assert_eq!((t.icon(t.token), t.icon(bond)), (None, None));
    t.psi(carol).register(vec![]).get()?;
    assert_eq!(
        (t.icon(t.token), t.icon(bond)),
        (Some(psi_id.clone()), None)
    );
    t.psi(carol).register(vec![1]).get()?;
    assert_eq!(t.icon(bond), Some(bond_id));
    Ok(())
}

/// PSI'S TOKENS HAVE THEIR WORDS (gofractally/psibase#2848, #2987): psi's
/// description, psi's mark and the name of the account psi keeps for a
/// person from its start; what a bond is worth and from when, and the
/// date for its rim, from its making. All of it is
/// registered with the token service, where a wallet reads it. The
/// faults this catches: a start that says nothing of psi's token, sets
/// no mark or names no kind, or a mark the store does not have (the
/// token service refuses it, and with it the start); a bond made without
/// its words, or with the date of another closing; `register` that
/// leaves words that are not this code's, or says a bond's words of a
/// bond that was not named.
#[psibase::test_case(packages("Tokens", "Psi"))]
fn psis_tokens_have_their_words_psi_from_its_start_and_a_bond_from_its_making(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let t = setup(&chain)?;
    // A closing every ten minutes, as a test chain has them: a bond's
    // words then say the hour and minute too, the longest they get.
    let cal = Calendar {
        period: 600,
        ..t.cal
    };
    let (alice, carol) = (account!("alice"), account!("carol"));
    let mark_id = psibase::package_handle_text(&coins::MARK);
    let of_psi = json!({ "displayName": "", "description": "The network's token", "rim": "" });
    let held = json!([{ "kind": 16, "name": "Auction account" }]);
    // Before psi is started nothing is said.
    assert_eq!(t.words_of(t.token), Value::Null);
    assert_eq!((t.mark(), t.kinds()), (None, json!([])));
    assert_eq!(t.file(&coins::path(&coins::MARK)), None);

    t.psi(PSI)
        .start(t.token, cal.anchor, cal.period, cal.day, FOR_SALE, BTC_RATE)
        .get()?;
    // FROM ITS START: psi's token is described (it has no display name:
    // `psi` is its name), the mark is a file of psi's own and psi's
    // mark, and the kind psi keeps for a person has its name.
    assert_eq!(t.words_of(t.token), of_psi);
    assert_eq!(t.file(&coins::path(&coins::MARK)), Some(mark_id.clone()));
    assert_eq!(t.mark(), Some(mark_id.clone()));
    assert_eq!(t.kinds(), held);
    assert_eq!((HELD, words::HELD), (16, "Auction account"));

    // A BOND, FROM ITS MAKING: two bonds of two closings, each with the
    // date of its own.
    t.deposit(t.token, alice, 600 * UNIT);
    t.psi(alice).bid(1, 300 * UNIT).get()?;
    t.psi(alice).bid(3, 300 * UNIT).get()?;
    t.at(cal.time_of(0) + 1);
    t.psi(alice).claim(0, 1).get()?;
    t.psi(alice).claim(0, 3).get()?;
    let bond = |maturity: u32| {
        t.chain
            .open::<_, BondTable>()
            .get_index_pk()
            .get(&maturity)
            .expect("the bond's token")
            .token
    };
    let of_bond = |maturity: u32| {
        let time = cal.time_of(maturity);
        json!({
            "displayName": "",
            "description": psi_core::bond_description(time, 600),
            "rim": psi_core::bond_rim(time, 600),
        })
    };
    assert_ne!(of_bond(1)["rim"], of_bond(3)["rim"]);
    assert_ne!(
        of_bond(1)["rim"],
        json!(psi_core::bond_rim(cal.time_of(1), PERIOD))
    );
    assert_eq!(t.words_of(bond(1)), of_bond(1));
    assert_eq!(t.words_of(bond(3)), of_bond(3));

    // `register`, sent again, changes nothing.
    t.psi(carol).register(vec![1, 3]).get()?;
    assert_eq!(
        (t.words_of(t.token), t.mark()),
        (of_psi.clone(), Some(mark_id.clone()))
    );
    assert_eq!(
        (t.words_of(bond(1)), t.words_of(bond(3))),
        (of_bond(1), of_bond(3))
    );
    assert_eq!(t.kinds(), held);

    // REGISTERED AGAIN: words that are not this code's (here the issuer
    // said others or took them away; after an upgrade that changes a
    // word the token service has the earlier one). A bond that is not
    // named keeps what it has.
    let other = || ("Other".to_string(), "other".to_string(), "O".to_string());
    let (name, description, rim) = other();
    t.tok(PSI).describe(t.token, name, description, rim).get()?;
    for maturity in [1, 3] {
        let (name, description, rim) = other();
        t.tok(PSI)
            .describe(bond(maturity), name, description, rim)
            .get()?;
    }
    t.tok(PSI).removeMark().get()?;
    t.tok(PSI).nameKind(HELD, String::new()).get()?;
    let others = json!({ "displayName": "Other", "description": "other", "rim": "O" });
    assert_eq!(t.words_of(t.token), others);
    assert_eq!((t.mark(), t.kinds()), (None, json!([])));
    t.psi(carol).register(vec![3]).get()?;
    assert_eq!(t.words_of(t.token), of_psi);
    assert_eq!((t.mark(), t.kinds()), (Some(mark_id), held));
    assert_eq!(
        (t.words_of(bond(1)), t.words_of(bond(3))),
        (others, of_bond(3))
    );
    Ok(())
}

#[test]
fn a_bonds_name_is_a_token_name() {
    for index in [0, 1, 120, 600, 1_200] {
        for period in [60, 600, PERIOD] {
            let cal = Calendar {
                anchor: psi_core::ANCHOR,
                period,
                day: DAY,
            };
            let name = psi_core::bond_name(cal.time_of(index), period);
            assert!(TokenName::from_exact(&name).is_some(), "{name}");
        }
    }
}
