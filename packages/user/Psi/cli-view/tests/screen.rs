//! The psi view on a terminal, as text. Its prepared queries are
//! opened on THE PLUGIN ITSELF behind the host the plugin's own tests
//! play (a node the test sets, the wallet's plugin as far as psi asks
//! it): the bytes the view reads are the bytes the plugin writes, and
//! what the view asks to have done is done by the plugin's intents.
//! Only the terminal and the wiring of `src/lib.rs` are not here; `Open`
//! below does what that wiring does, in the same order.

#[path = "../../client-plugin/tests/common/mod.rs"]
mod common;

use common::*;
use psi_cli_view::model::{
    lines, share, test_calendar, Ask, Asked, Kind, Model, Refusal, Target, APPROVE_FIRST,
    DUE_EVERY, NOT_FOLLOWED, NOT_STARTED, SIGN_IN,
};
use psi_cli_view::queries;
use psi_core::ui::PsiUi;
use serde_json::json;

/// The view, open on the plugin.
struct Open {
    host: Host,
    model: Model,
    /// The live queries, by the number the host gave each.
    public: Option<u64>,
    mine: u64,
    supply: u64,
    /// How often what everybody sees was asked about.
    asked: usize,
    /// The live query of what the amount typed would buy, while one is
    /// open: the number the host gave it, and the payment it is of.
    quote: Option<(u64, Asked)>,
    /// Every payment such a query was opened for, in order.
    quoted: Vec<Asked>,
}

/// The request of the view's query of what a payment would buy.
fn quote_request(asked: Asked) -> Vec<u8> {
    match asked.term {
        Some(term) => queries::quote::Variables {
            now: asked.at,
            term,
            amount: asked.amount,
        }
        .request(),
        None => queries::btc_quote::Variables {
            now: asked.at,
            amount: asked.amount,
        }
        .request(),
    }
    .unwrap()
}

impl Open {
    /// The view is opened at the time the host's clock says (`at`).
    fn new(mut host: Host, at: u32) -> Open {
        host.clock(at);
        let mine = host.open_request(queries::mine::Variables {}.request().unwrap());
        let supply = host.open_request(queries::supply::Variables {}.request().unwrap());
        let mut open = Open {
            host,
            model: Model::default(),
            public: None,
            mine,
            supply,
            asked: 0,
            quote: None,
            quoted: Vec::new(),
        };
        open.tick(at);
        open
    }

    /// The clock says `now`: as `tick` of the view's wiring does.
    fn tick(&mut self, now: u32) {
        self.host.clock(now);
        self.model.clock(u64::from(now));
        if let Some(at) = self.model.ask_again() {
            let request = queries::public::Variables { now: at }.request().unwrap();
            let next = self.host.open_request(request);
            if let Some(before) = self.public.replace(next) {
                self.host.withdraw(before);
            }
            self.model.asked(at);
            self.asked += 1;
        }
        if let Some(change) = self.model.ask_quote() {
            if let Some((before, _)) = self.quote.take() {
                self.host.withdraw(before);
            }
            if let Some(asked) = change {
                self.quote = Some((self.host.open_request(quote_request(asked)), asked));
                self.quoted.push(asked);
            }
        }
        self.pushed();
    }

    /// A key, as the view's wiring takes one: the model is told it, then
    /// the clock (which has not moved).
    fn key(&mut self, code: &str) -> Vec<Ask> {
        let asks = self.press(code);
        self.tick(self.model.now as u32);
        asks
    }

    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.key(&c.to_string()), vec![]);
        }
    }

    /// The line under the amount typed, where there is one: its words and its kind.
    fn under_the_amount(&self) -> Option<(String, Kind)> {
        let rows = lines(&self.model).0;
        let at = rows
            .iter()
            .position(|row| row.text().starts_with("  Amount: "))?;
        // (The last line is what the view says of what was done.)
        (at + 2 < rows.len()).then(|| {
            (
                rows[at + 1].text().trim().to_string(),
                rows[at + 1].parts[0].0,
            )
        })
    }

    /// The answers that came since are put into the model, in order.
    fn pushed(&mut self) {
        if let Some(public) = self.public {
            for item in self.host.items(public) {
                self.model.public(Ok(item));
            }
        }
        for item in self.host.items(self.mine) {
            self.model.mine(Ok(item));
        }
        for item in self.host.items(self.supply) {
            self.model.supply(Ok(item));
        }
        if let Some((quote, asked)) = self.quote {
            for item in self.host.items(quote) {
                self.model.quoted(asked, Ok(item));
            }
        }
    }

    fn press(&mut self, code: &str) -> Vec<Ask> {
        self.model.press(code, false)
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.press(&c.to_string()), vec![]);
        }
    }

    /// Points at `target` with the arrow keys.
    fn point_at(&mut self, target: Target) {
        let targets = self.model.targets();
        let to = targets
            .iter()
            .position(|t| *t == target)
            .unwrap_or_else(|| panic!("{target:?} is not among {targets:?}"));
        while self.model.at < to {
            self.press("Down");
        }
        while self.model.at > to {
            self.press("Up");
        }
        assert_eq!(self.model.selected, Some(target));
    }

    /// Has the plugin do what the view asked, as `run` of the wiring
    /// does, and tells the model what became of it.
    fn run(&mut self, asks: Vec<Ask>) {
        for ask in asks {
            let result = match ask.clone() {
                Ask::Leave => continue,
                Ask::Bid { term, amount } => self.host.does("bid", &(term, amount)),
                Ask::BidBtc { amount } => self.host.does("bid_btc", &(amount,)),
                Ask::Claim { closing, term } => self.host.does("claim", &(closing, term)),
                Ask::Redeem { closing, term } => self.host.does("redeem", &(closing, term)),
                Ask::RedeemBonds { maturity, amount } => {
                    self.host.does("redeem_bonds", &(maturity, amount))
                }
                Ask::ClaimDay { day } => self.host.does("claim_day", &(day,)),
                Ask::PayLine { id } => self.host.does("pay_line", &(id,)),
                Ask::TakeOut { token, amount } => self.host.does("take_out", &(token, amount)),
            };
            self.model.heard(
                ask,
                result
                    .map(|_| ())
                    .map_err(|why| match why.starts_with("needs-user:") {
                        true => Refusal::NeedsUser,
                        false => Refusal::Words(why),
                    }),
            );
            self.pushed();
        }
    }

    fn text(&self) -> Vec<String> {
        lines(&self.model).0.iter().map(|row| row.text()).collect()
    }

    fn has(&self, line: &str) -> bool {
        self.text().iter().any(|l| l == line)
    }

    /// The line that begins so, without its indent and the mark of the
    /// line pointed at.
    fn line(&self, begins: &str) -> String {
        self.text()
            .iter()
            .map(|l| l.trim_start().trim_start_matches('▸').trim_start())
            .find(|l| l.starts_with(begins))
            .unwrap_or_else(|| panic!("no line begins {begins:?} in {:#?}", self.text()))
            .to_string()
    }

    /// The line pointed at, without its indent and its mark.
    fn pointed(&self) -> String {
        let text = self.text();
        let line = text
            .iter()
            .find(|l| l.starts_with(" ▸ "))
            .unwrap_or_else(|| panic!("no line is pointed at in {text:#?}"));
        line[" ▸ ".len()..].trim_start().to_string()
    }

    /// The last line: what the view says of what was done.
    fn said(&self) -> (String, Kind) {
        let row = lines(&self.model).0.pop().unwrap();
        (row.text().trim().to_string(), row.parts[0].0)
    }

    /// The steps of the transaction submitted last: (service, method).
    fn sent(&self) -> Vec<(&'static str, String)> {
        self.host
            .submitted
            .last()
            .expect("a transaction")
            .iter()
            .map(|step| (step.service, step.method.clone()))
            .collect()
    }
}

/// The words of a line, whatever the columns they stand in.
fn figures(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

/// A node with a pool of 300 psi of which 100 are alice's, a day's btc
/// pool she paid into, a budget line, and what she holds at psi.
fn a_chain() -> Host {
    let mut host = Host::start();
    host.node.totals.extend([
        ("reserves", 300 * UNIT),
        ("sold", FOR_SALE),
        ("redeemed", 100 * UNIT),
        ("mintedLines", 5 * UNIT),
    ]);
    host.node.pools.insert((0, 12), (300 * UNIT, FOR_SALE));
    // (Its bonds mature at closing 12; as the totals are played, 100 of them count as redeemed.)
    host.node.maturing.insert(12, (FOR_SALE, 100 * UNIT));
    host.node
        .bids
        .entry("alice".into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    // 0.07 btc paid into day 95, 0.02 of it alice's.
    host.node.days.insert(95, (7_000_000, BTC_RATE));
    host.node
        .btc_bids
        .entry("alice".into())
        .or_default()
        .insert(95, 2_000_000);
    host.node.lines = vec![
        json!({ "id": 0, "trustee": "psi", "beneficiary": "producers", "kind": 16, "tag": 0, "rate": 70 * UNIT, "since": 9_000, "carried": 3 * UNIT, "paidSince": UNIT, "paid": 5 * UNIT, "minted": 2 * UNIT }),
    ];
    host.node.bonds.insert(3, 9);
    host.wallet.held = Some([(PSI, 5 * UNIT), (BTC, 1_000), (9, 20 * UNIT)].into());
    host
}

#[test]
fn the_screen_says_what_is_open_what_is_yours_and_the_budget() {
    let open = Open::new(a_chain(), 9_500);
    assert_eq!(
        open.text(),
        vec![
            "psi",
            "",
            // (The played calendar: closing 0 is 10,000 seconds after 1970, and a closing comes every 1,000.)
            "Bond pools   close 1970-01-01 02:46 UTC, in 8m 20s   Test calendar: a closing every 16.67 minutes",
            "   term          bonds for sale         psi paid in       price           a year               yours",
            " ▸   1 moon          1,000.0000              0.0000           -                -                    ",
            "     3 moons         1,000.0000              0.0000           -                -                    ",
            "     6 moons         1,000.0000              0.0000           -                -                    ",
            // 300 psi for 1,000 bonds; 100 of the 300 are hers. (On the played calendar a moon is 1,000
            // seconds, so 0.3 psi for a psi twelve of them later is more a year than the plugin says.)
            "    12 moons         1,000.0000            300.0000      0.3000   ≥1,000,000.00%            100.0000",
            "    24 moons         1,000.0000              0.0000           -                -                    ",
            "    60 moons         1,000.0000              0.0000           -                -                    ",
            "   120 moons         1,000.0000              0.0000           -                -                    ",
            "",
            "Btc today   ends 1970-01-01 02:40 UTC, in 1m 40s",
            "   700.0000 psi for 0.07000000 btc paid in   0.00010000 btc a psi   yours 0.02000000",
            "",
            "Yours   @alice",
            "   5.0000 psi   held at psi",
            "   0.00001000 btc   held at psi",
            "   20.0000 b7001010336   matures 1970-01-01 03:36 UTC",
            // A third of the pool's 1,000 bonds, rounded down.
            "   100.0000 psi in the pool of 12 moons closing 1970-01-01 02:46   333.3333 bonds   open",
            // Two sevenths of the day's 700 psi.
            "   0.02000000 btc in the day ending 1970-01-01 02:40   200.0000 psi   open",
            "",
            "Budget",
            // 70 psi a day (a day is 100 seconds here) for the 500 seconds since 9,000, with the 3 it
            // carried, less the 1 it was paid.
            "   0  @producers   70.0000 psi a day   due 352.0000",
            "",
            "Reserves 300.0000   owed on bonds 900.0000   newly issued 5.0000",
            // The pool's bonds mature at closing 12 (22,000 seconds after 1970); none has matured yet.
            "Falls due: next 1970-01-01 06:06 UTC 900.0000   to come in all 900.0000",
            // Of the 1,000,000 psi the wallet says were issued, 13,000 are retired and 300 are psi's own.
            "Liquid 986,700.0000 98.6%   in bonds 900.0000 <0.1%   retired 13,000.0000 1.2%",
            "",
            "  ",
        ]
    );
    // An account's name is drawn in the one style kept for names, with its mark.
    let rows = lines(&open.model).0;
    let names: Vec<&str> = rows
        .iter()
        .flat_map(|row| &row.parts)
        .filter(|part| part.0 == Kind::Name)
        .map(|part| part.1.as_str())
        .collect();
    assert_eq!(names, vec!["@alice", "@producers"]);
    // What everybody sees was asked about once, for the time the view opened at.
    assert_eq!((open.asked, open.model.asked_at), (1, 9_500));
}

// THE FAULTS THIS CATCHES: a pool's bonds for sale not said, or said as one closing's where earlier
// closings sold none of that term; the day's psi said without what rolled over; the line that says so
// missing, or there where nothing rolled over (the screen above has none).
#[test]
fn what_rolled_over_is_said_with_the_pool_it_rolled_into() {
    let mut host = a_chain();
    // 12 moons sold at closing 0; 3 moons and 6 moons never did; nobody paid btc in on the days 110 to
    // 112. A second past closing 1: closing 2 is open, in day 112.
    host.node.carry = [(0, 110), (3, 0), (6, 1), (12, 1)].into();
    let open = Open::new(host, 11_250);
    let text = open.text();
    // What a term's pool has for sale: the first figure of its row.
    let for_sale = |term: &str| {
        let line = text
            .iter()
            .find(|line| line.trim_start_matches([' ', '▸']).starts_with(term))
            .unwrap_or_else(|| panic!("{term}: {text:#?}"));
        figures(line.trim_start_matches([' ', '▸']))[2].clone()
    };
    assert_eq!(for_sale("1 moon"), "1,000.0000");
    assert_eq!(for_sale("3 moons"), "3,000.0000");
    assert_eq!(for_sale("6 moons"), "2,000.0000");
    assert_eq!(for_sale("12 moons"), "2,000.0000");
    assert_eq!(for_sale("24 moons"), "1,000.0000");
    assert!(
        text.contains(
            &"   3 pools have more than 1,000.0000 for sale: what earlier closings did not sell rolled over"
                .to_string()
        ),
        "{text:#?}"
    );
    assert!(
        text.contains(
            &"   2,100.0000 psi (1,400.0000 rolled over) for 0.00000000 btc paid in".to_string()
        ),
        "{text:#?}"
    );
}

// THE FAULT THIS CATCHES (the owner's pool, 2026-12-19: 10 psi alone in a pool of 260,000 bonds read "price 0.0000"
// and no yield): a price that is something and under the token's smallest unit said as nothing or as a row of zeros,
// with no yield beside it; and the most the plugin says of a yield said as if it were the yield. The view says what
// the plugin says of each (`priceTiny`, `yearlyAtLeast`) and keeps no figure of its own.
#[test]
fn a_price_under_the_smallest_unit_is_said_as_less_than_it_and_the_most_of_a_yield_as_at_least_that(
) {
    let mut host = Host::start();
    // 10 psi alone in the pool of 1 moon, which sells 260,000 bonds (259,000 of them rolled over): 0.38 of the
    // smallest unit a bond. And 3 of btc's smallest unit in today's pool of 70,000 psi.
    host.node.pools.insert((0, 1), (10 * UNIT, 260_000 * UNIT));
    host.node.days.insert(95, (3, 70_000 * UNIT));
    let mut open = Open::new(host, 9_500);
    assert_eq!(
        figures(&open.line("1 moon")),
        [
            "1",
            "moon",
            "260,000.0000",
            "10.0000",
            "<0.0001",
            "≥1,000,000.00%"
        ]
    );
    // A pool nobody paid into has no price and no yield: that is not a small one.
    assert_eq!(
        figures(&open.line("3 moons")),
        ["3", "moons", "1,000.0000", "0.0000", "-", "-"]
    );
    assert_eq!(
        open.line("70,000.0000 psi"),
        "70,000.0000 psi (69,300.0000 rolled over) for 0.00000003 btc paid in   <0.00000001 btc a psi"
    );
    // 5 psi more: 15 for 260,000 bonds is still under the unit, and the payment buys a third of the bonds.
    open.point_at(Target::Pool(1));
    open.keys("5");
    assert_eq!(
        open.under_the_amount(),
        Some((
            "As the pool stands: ≈ 86,666.6666 bonds at <0.0001 psi a bond, at least 1,000,000.00% a year."
                .to_string(),
            Kind::Dim
        ))
    );
    assert_eq!(open.key("Esc"), vec![]);
    // 2 more of btc's smallest unit into the day's pool: 5 for 70,000 psi, two fifths of it.
    open.point_at(Target::Today);
    open.tick(9_500);
    open.keys("0.00000002");
    assert_eq!(
        open.under_the_amount(),
        Some((
            "As the pool stands: ≈ 28,000.0000 psi at <0.00000001 btc a psi.".to_string(),
            Kind::Dim
        ))
    );
}

// THE FAULT THIS CATCHES (the owner, 2026-12-19, of "in 4m 17s" beside the moon as it is in the sky: "what is going
// on.. test mode?"): a chain started with a calendar of its own closing every few minutes with nothing on the line
// that says when to tell it from a network that closes at the full moon; or a real network said to be a test.
#[test]
fn a_calendar_that_is_not_the_moons_is_said_to_be_a_test_calendar() {
    // The played chain closes every 1,000 seconds: the line that says when says so, in the style kept for it.
    let open = Open::new(a_chain(), 9_500);
    let rows = lines(&open.model).0;
    let closes = rows
        .iter()
        .find(|row| row.text().starts_with("Bond pools"))
        .unwrap();
    assert_eq!(
        closes.parts,
        vec![
            (
                Kind::Head,
                "Bond pools   close 1970-01-01 02:46 UTC, in 8m 20s".to_string()
            ),
            (
                Kind::Warn,
                "   Test calendar: a closing every 16.67 minutes".to_string()
            ),
        ]
    );
    // What it says of a calendar: nothing of the moon's own (the service's), the length of any other.
    assert_eq!(test_calendar(u64::from(psi_core::PERIOD)), None);
    assert_eq!(
        test_calendar(600).as_deref(),
        Some("Test calendar: a closing every 10 minutes")
    );
    assert_eq!(
        test_calendar(60).as_deref(),
        Some("Test calendar: a closing every 60 seconds")
    );
    assert_eq!(
        test_calendar(3_600).as_deref(),
        Some("Test calendar: a closing every 60 minutes")
    );
    assert_eq!(
        test_calendar(86_400).as_deref(),
        Some("Test calendar: a closing every 24 hours")
    );
    assert_eq!(
        test_calendar(7 * 86_400).as_deref(),
        Some("Test calendar: a closing every 7 days")
    );
}

#[test]
fn an_amount_typed_is_said_back_and_paid_in_at_the_second_enter() {
    let mut open = Open::new(a_chain(), 9_500);
    open.point_at(Target::Pool(12));
    open.type_in("25.5");
    assert!(open.has("  Amount: 25.5 psi"));
    // The cursor stands after what was typed.
    let (rows, cursor) = lines(&open.model);
    assert_eq!(cursor, Some((14, rows.len() as u16 - 2)));

    // Enter says it back and sends nothing: what is paid in is not taken back.
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(
        open.said(),
        (
            "Pay 25.5000 psi into the pool of 12 moons? It is not taken back. Enter pays, any other key cancels.".to_string(),
            Kind::Good
        )
    );
    assert_eq!(open.host.submitted.len(), 0);
    // Any other key lets go of it.
    assert_eq!(open.press("x"), vec![]);
    assert_eq!(open.said().0, "Not paid in.");
    assert!(open.has("  Amount: 25.5 psi"));

    // Entered twice: the plugin is asked, with the amount in the token's smallest unit.
    assert_eq!(open.press("Enter"), vec![]);
    open.host.hold_transactions = true;
    let asks = open.press("Enter");
    assert_eq!(
        asks,
        vec![Ask::Bid {
            term: 12,
            amount: 255_000
        }]
    );
    let sent = open.host.intent("bid", &(12u8, 255_000u64));
    // One transaction: her own transfer into what she holds at psi, then the payment.
    assert_eq!(
        open.sent(),
        vec![
            ("tokens", "transfer".to_string()),
            ("psi", "bid".to_string())
        ]
    );
    // It shows at once, as not yet confirmed: the pool's total, the price, and hers.
    open.pushed();
    assert!(open.has("psi   (sending…)"));
    assert_eq!(
        figures(&open.pointed()),
        figures("12 moons 1,000.0000 325.5000 0.3255 ≥1,000,000.00% 125.5000")
    );
    assert_eq!(
        open.line("125.5000 psi in the pool"),
        "125.5000 psi in the pool of 12 moons closing 1970-01-01 02:46   385.5606 bonds   open"
    );

    // The chain says it: the same figures, confirmed.
    let block = open.host.node.block + 1;
    open.host.block(
        block,
        vec![
            PsiUi::Pool {
                closing: 0,
                term: 12,
                paid: 3_255_000,
                bonds: FOR_SALE,
            },
            PsiUi::Bid {
                account: account("alice"),
                closing: 0,
                term: 12,
                paid: 1_255_000,
            },
        ],
    );
    open.host.applied_in(block);
    assert!(open.host.reply(sent).unwrap().is_ok());
    open.model.heard(asks[0].clone(), Ok(()));
    open.pushed();
    assert!(open.has("psi") && !open.has("psi   (sending…)"));
    assert_eq!(
        figures(&open.pointed()),
        figures("12 moons 1,000.0000 325.5000 0.3255 ≥1,000,000.00% 125.5000")
    );
    assert_eq!(open.said(), ("Paid in.".to_string(), Kind::Good));
    // What was typed is gone.
    assert!(!open.text().iter().any(|l| l.contains("Amount:")));
}

#[test]
fn what_an_amount_typed_would_buy_is_said_under_it_as_the_plugin_says() {
    let mut open = Open::new(a_chain(), 9_500);
    let reads = open.host.reads.len();
    open.point_at(Target::Pool(12));
    assert_eq!(open.quoted, vec![]);
    // 25 psi for the pool of 12 moons, which holds 300: asked of the plugin as it is typed, about the time
    // the view's other question is of. 325 psi for 1,000 bonds is 0.325 psi a bond, and 25 of 325 parts.
    open.keys("25");
    let pool = |amount: u64| Asked {
        term: Some(12),
        amount,
        at: 9_500,
    };
    assert_eq!(open.quoted, vec![pool(2 * UNIT), pool(25 * UNIT)]);
    assert_eq!(
        open.under_the_amount(),
        Some((
            "As the pool stands: ≈ 76.9230 bonds at 0.3250 psi a bond, at least 1,000,000.00% a year."
                .to_string(),
            Kind::Dim
        ))
    );
    // Somebody pays 75 psi into the pool meanwhile: the line says so by itself.
    open.host.next_block(vec![PsiUi::Pool {
        closing: 0,
        term: 12,
        paid: 375 * UNIT,
        bonds: FOR_SALE,
    }]);
    open.pushed();
    assert_eq!(
        open.under_the_amount().unwrap().0,
        "As the pool stands: ≈ 62.5000 bonds at 0.4000 psi a bond, at least 1,000,000.00% a year."
    );
    // The same amount written another way is the same question.
    open.keys(".0");
    assert_eq!(open.quoted.len(), 2);
    assert!(open.under_the_amount().is_some());
    // The clock moving on within the closing and the day asks nothing of it again... while the view's other
    // question is not asked again either (it is, every DUE_EVERY seconds, for what the lines are due:
    // then this one is asked about that time too, and what was said stands meanwhile).
    open.tick(9_501);
    assert_eq!(open.quoted.len(), 2);
    open.tick(9_500 + DUE_EVERY as u32);
    assert_eq!(
        open.quoted.last(),
        Some(&Asked {
            term: Some(12),
            amount: 25 * UNIT,
            at: 9_500 + DUE_EVERY
        })
    );
    assert_eq!(
        open.under_the_amount().unwrap().0,
        "As the pool stands: ≈ 62.5000 bonds at 0.4000 psi a bond, at least 1,000,000.00% a year."
    );

    // What was typed is let go of: so is the question, and nothing stands of it.
    assert_eq!(open.key("Esc"), vec![]);
    assert!(open.quote.is_none() && open.model.quote.is_none());
    // An amount whose bonds are not the amount over the price as it is said (that would be 81.6392): the
    // plugin's figure stands.
    open.keys("33.3333");
    assert_eq!(
        open.under_the_amount().unwrap().0,
        "As the pool stands: ≈ 81.6325 bonds at 0.4083 psi a bond, at least 1,000,000.00% a year."
    );
    for _ in 0.."33.3333".len() {
        open.key("Backspace");
    }
    // More than the pool has room for (625 psi): said under the amount, and Enter says it and asks for nothing.
    open.keys("700");
    let room = ("The pool has room for 625.0000 psi.".to_string(), Kind::Bad);
    assert_eq!(open.under_the_amount(), Some(room.clone()));
    assert_eq!(open.key("Enter"), vec![]);
    assert_eq!(open.said(), room);
    assert!(open.model.confirming.is_none());
    // An amount it has room for is said back as before.
    open.key("Backspace");
    assert_eq!(open.key("Enter"), vec![]);
    assert!(open.model.confirming.is_some());
    // The pool fills before the second Enter: that is said, and nothing is sent.
    open.host.next_block(vec![PsiUi::Pool {
        closing: 0,
        term: 12,
        paid: 1_000 * UNIT,
        bonds: FOR_SALE,
    }]);
    open.pushed();
    assert_eq!(
        open.under_the_amount(),
        Some(("The pool is full.".to_string(), Kind::Bad))
    );
    assert_eq!(open.key("Enter"), vec![]);
    assert_eq!(open.said(), ("The pool is full.".to_string(), Kind::Bad));
    assert_eq!(open.host.submitted.len(), 0);

    // The day's btc pool, 0.07 btc in it for its 700 psi: as much again is twice the price and half the psi.
    open.point_at(Target::Today);
    open.tick(9_500 + DUE_EVERY as u32);
    assert!(open.quote.is_none());
    open.keys("0.07");
    assert_eq!(
        open.quoted.last(),
        Some(&Asked {
            term: None,
            amount: 7_000_000,
            at: 9_500 + DUE_EVERY
        })
    );
    assert_eq!(
        open.under_the_amount(),
        Some((
            "As the pool stands: ≈ 350.0000 psi at 0.00020000 btc a psi.".to_string(),
            Kind::Dim
        ))
    );
    // None of it was read of the node: the plugin holds the pool and the day the screen shows.
    assert_eq!(
        open.host.reads.len(),
        reads,
        "{:?}",
        &open.host.reads[reads..]
    );
    // A line that takes no amount is pointed at: the question is let go of.
    open.point_at(Target::Line(0));
    open.tick(9_500 + DUE_EVERY as u32);
    assert!(open.quote.is_none());
}

#[test]
fn what_was_said_of_a_closing_that_is_over_does_not_stand_under_the_amount() {
    let mut open = Open::new(a_chain(), 9_500);
    open.point_at(Target::Pool(12));
    open.keys("25");
    let old = open.quote.unwrap().1;
    assert!(open.under_the_amount().is_some());
    // What was said is of 25 psi: it does not stand under another amount, even before the plugin is asked
    // about that one.
    open.press("5");
    assert_eq!(open.under_the_amount(), None);
    open.press("Backspace");
    assert!(open.under_the_amount().is_some());
    // The closing is over: the view asks what is open now, and what the 25 psi would buy then. The pool of
    // the next closing took nothing yet: all its bonds.
    open.tick(10_001);
    let (_, asked) = open.quote.unwrap();
    assert_eq!(
        asked,
        Asked {
            term: Some(12),
            amount: 25 * UNIT,
            at: 10_001
        }
    );
    assert_eq!(
        open.under_the_amount().unwrap().0,
        "As the pool stands: ≈ 1,000.0000 bonds at 0.0250 psi a bond, at least 1,000,000.00% a year."
    );
    // An answer about the closing before, should one still come, is not said in this one's place: neither
    // as the answer of the question before, nor as this one's.
    let before = open.host.open_request(quote_request(old));
    let item = open.host.shown(before);
    open.model.quoted(old, Ok(item.clone()));
    assert_eq!(
        open.under_the_amount().unwrap().0,
        "As the pool stands: ≈ 1,000.0000 bonds at 0.0250 psi a bond, at least 1,000,000.00% a year."
    );
    open.model.quoted(asked, Ok(item));
    assert_eq!(open.under_the_amount(), None);

    // The same of the day's btc pool: day 100 took nothing yet, so 0.07 btc buy all its psi; and what the
    // plugin says of the day after it does not stand in this day's place.
    open.point_at(Target::Today);
    open.tick(10_001);
    open.keys("0.07");
    let (_, today) = open.quote.unwrap();
    assert_eq!(
        open.under_the_amount().unwrap().0,
        "As the pool stands: ≈ 700.0000 psi at 0.00010000 btc a psi."
    );
    let after = Asked {
        at: 10_100,
        ..today
    };
    let next = open.host.open_request(quote_request(after));
    let item = open.host.shown(next);
    open.model.quoted(today, Ok(item));
    assert_eq!(open.under_the_amount(), None);
}

#[test]
fn what_is_no_amount_is_said_and_nothing_is_asked() {
    let mut open = Open::new(a_chain(), 9_500);
    // Nothing typed.
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(
        open.said(),
        ("Type an amount of psi first.".to_string(), Kind::Bad)
    );
    // More decimal places than psi has.
    open.type_in("1.23456");
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(
        open.said(),
        (
            "\"1.23456\" is not an amount of psi.".to_string(),
            Kind::Bad
        )
    );
    // Esc lets go of what was typed first; then it leaves.
    assert_eq!(open.press("Esc"), vec![]);
    assert!(!open.text().iter().any(|l| l.contains("Amount:")));
    // Zero is no amount; letters are not typed into an amount.
    open.type_in("0.0");
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(open.said().1, Kind::Bad);
    open.press("Esc");
    // The btc pool takes btc's eight places.
    open.point_at(Target::Today);
    open.type_in("0.00000001");
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(
        open.said().0,
        "Pay 0.00000001 btc into today's pool? It is not taken back. Enter pays, any other key cancels."
    );
    assert_eq!(open.press("Enter"), vec![Ask::BidBtc { amount: 1 }]);
    open.press("Esc");
    assert_eq!(open.press("Esc"), vec![Ask::Leave]);
    assert_eq!(open.host.submitted.len(), 0);
}

#[test]
fn the_wallets_refusals_are_said_as_they_are() {
    let mut open = Open::new(a_chain(), 9_500);
    open.point_at(Target::Pool(1));
    open.type_in("2");
    open.press("Enter");
    // The wallet has to ask her first: said plainly, without the wallet's request id.
    open.host.wallet.decision = Decision::NeedsUser;
    let asks = open.press("Enter");
    open.run(asks);
    assert_eq!(open.said(), (APPROVE_FIRST.to_string(), Kind::Bad));
    // What she typed is still there, to send again when she has approved.
    assert!(open.has("  Amount: 2 psi"));
    // The wallet's own words otherwise.
    open.press("Enter");
    open.host.wallet.decision = Decision::Refuse("the token is frozen".into());
    let asks = open.press("Enter");
    open.run(asks);
    assert_eq!(open.said(), ("the token is frozen".to_string(), Kind::Bad));
    assert_eq!(open.host.submitted.len(), 0);
    assert!(!open.has("psi   (sending…)"));
}

#[test]
fn what_a_payment_can_be_taken_as_follows_the_clock() {
    let mut host = a_chain();
    // A payment into the pool of one moon as well: its bonds mature at the next closing.
    host.node.pools.insert((0, 1), (40 * UNIT, FOR_SALE));
    host.node
        .bids
        .get_mut("alice")
        .unwrap()
        .insert((0, 1), 10 * UNIT);
    let mut open = Open::new(host, 9_500);
    let bid = Target::Bid(0, 1);
    let day = Target::BtcBid(95);

    // While the pool is open and the day is not over, nothing can be taken: said, not asked.
    open.point_at(bid);
    assert!(open
        .line("10.0000 psi in the pool")
        .ends_with("250.0000 bonds   open"));
    assert_eq!(open.press("c"), vec![]);
    assert_eq!(
        open.said(),
        (
            "This pool closes 1970-01-01 02:46 UTC.".to_string(),
            Kind::Bad
        )
    );
    assert!(open
        .model
        .hint()
        .starts_with("nothing to do until the pool closes"));
    open.point_at(day);
    assert_eq!(open.press("Enter"), vec![]);
    assert_eq!(open.said().0, "This day ends 1970-01-01 02:40 UTC.");

    // The day is over at its end: its psi can be taken.
    open.tick(9_600);
    assert!(open
        .line("0.02000000 btc in the day")
        .ends_with("200.0000 psi   over: c takes it"));
    open.point_at(day);
    assert!(open.model.hint().starts_with("c take the psi"));
    let asks = open.press("c");
    assert_eq!(asks, vec![Ask::ClaimDay { day: 95 }]);
    open.run(asks);
    // (One transaction: the service's action, and after it the person's own transfer of the
    // day's psi home, which the wallet added when they said yes.)
    assert_eq!(
        open.sent(),
        vec![
            ("psi", "claimDay".to_string()),
            ("tokens", "transfer".to_string())
        ]
    );
    assert_eq!(
        open.said(),
        (
            "The day's psi is yours: in your balance, or held at psi if you said no.".to_string(),
            Kind::Good
        )
    );

    // The very second of the closing the pool is still open; the second after, it is closed: the bonds
    // can be taken as tokens, and not yet redeemed.
    open.tick(10_000);
    open.point_at(bid);
    assert_eq!(open.press("Enter"), vec![]);
    open.tick(10_001);
    assert!(open
        .line("10.0000 psi in the pool")
        .ends_with("250.0000 bonds   closed: c takes them"));
    assert_eq!(open.press("r"), vec![]);
    assert_eq!(open.said().0, "These bonds mature 1970-01-01 03:03 UTC.");
    assert_eq!(
        open.press("Enter"),
        vec![Ask::Claim {
            closing: 0,
            term: 1
        }]
    );

    // At their maturity they are redeemed for psi (or still taken as tokens).
    open.tick(11_000);
    assert!(open
        .line("10.0000 psi in the pool")
        .ends_with("250.0000 bonds   matured: r redeems"));
    assert_eq!(
        open.press("c"),
        vec![Ask::Claim {
            closing: 0,
            term: 1
        }]
    );
    let asks = open.press("Enter");
    assert_eq!(
        asks,
        vec![Ask::Redeem {
            closing: 0,
            term: 1
        }]
    );
    open.run(asks);
    // (One transaction: the redemption, and after it the person's own transfer of the psi home.)
    assert_eq!(
        open.sent(),
        vec![
            ("psi", "redeem".to_string()),
            ("tokens", "transfer".to_string())
        ]
    );
    // What is said of it is true whether they said yes in the wallet or no (the plugin's answer
    // does not say which).
    assert_eq!(
        open.said(),
        (
            "Redeemed. The psi is in your balance, or held at psi if you said no.".to_string(),
            Kind::Good
        )
    );
}

#[test]
fn when_the_day_or_the_closing_is_over_the_view_asks_about_the_time_it_is() {
    // (No budget line: nothing is due, so only a time that has passed asks again.)
    let mut host = a_chain();
    host.node.lines.clear();
    let mut open = Open::new(host, 9_500);
    let reads = open.host.reads.len();
    // A second before the day ends: the same answer, counted down from; nothing is asked.
    open.tick(9_599);
    assert_eq!(
        open.line("Btc today"),
        "Btc today   ends 1970-01-01 02:40 UTC, in 1s"
    );
    assert_eq!((open.asked, open.host.reads.len()), (1, reads));

    // The day is over: the view asks about the time it is now, and is told the next day's pool,
    // which nobody has paid into. The plugin read that day of the node, and nothing else.
    open.host.hold_reads = true;
    open.tick(9_600);
    assert_eq!(open.asked, 2);
    // (Until the answer comes the view shows what it had, and does not ask twice.)
    open.tick(9_601);
    open.tick(9_602);
    assert_eq!(open.asked, 2);
    assert_eq!(
        open.line("Btc today"),
        "Btc today   ends 1970-01-01 02:40 UTC, now"
    );
    open.host.hold_reads = false;
    open.host.answer_reads();
    open.pushed();
    assert_eq!(
        open.line("Btc today"),
        "Btc today   ends 1970-01-01 02:41 UTC, in 1m 38s"
    );
    assert_eq!(
        open.line("700.0000 psi for"),
        "700.0000 psi for 0.00000000 btc paid in"
    );
    assert_eq!(open.host.reads.len(), reads + 1);
    assert!(
        open.host.reads[reads].contains("days(from: 96, to: 96)")
            && !open.host.reads[reads].contains("pools("),
        "{}",
        open.host.reads[reads]
    );

    // The closing is over the second after it: the pools shown are the next closing's.
    open.tick(10_000);
    assert!(open
        .line("Bond pools")
        .starts_with("Bond pools   close 1970-01-01 02:46 UTC, now   "));
    let asked = open.asked;
    open.host.hold_reads = true;
    open.tick(10_001);
    // (Asked once, however long the answer takes.)
    open.tick(10_002);
    assert_eq!(open.asked, asked + 1);
    open.host.hold_reads = false;
    open.host.answer_reads();
    open.tick(10_001);
    assert_eq!(open.asked, asked + 1);
    assert_eq!(
        open.line("Bond pools"),
        "Bond pools   close 1970-01-01 03:03 UTC, in 16m 39s   Test calendar: a closing every 16.67 minutes"
    );
    // Her payment is into the closing before: no pool of this one has anything of hers.
    assert_eq!(
        figures(&open.line("12 moons")),
        figures("12 moons 1,000.0000 0.0000 - -")
    );
    assert!(open
        .line("100.0000 psi in the pool")
        .ends_with("closed: c takes them"));
}

#[test]
fn what_the_lines_are_due_is_asked_about_again_only_while_the_chain_says_its_changes() {
    let mut open = Open::new(a_chain(), 9_500);
    let reads = open.host.reads.len();
    assert!(open.line("0  @producers").ends_with("due 352.0000"));
    // Before the figure is old, nothing is asked.
    open.tick(9_500 + DUE_EVERY as u32 - 1);
    assert_eq!(open.asked, 1);
    // Then the view asks about the time it is: the plugin answers from what it holds.
    open.tick(9_500 + DUE_EVERY as u32);
    assert_eq!(open.asked, 2);
    assert!(open.line("0  @producers").ends_with("due 362.5000"));
    assert_eq!(open.host.reads.len(), reads);
    assert!(!open.text().iter().any(|l| l.contains(NOT_FOLLOWED)));

    // The node has no place to send events: the view says so, and no longer asks as time passes
    // (a query opened then is read of the node: that would be reading because time passed).
    open.host.hold_subscriptions = true;
    open.host.end_subscription("no-place");
    open.pushed();
    assert!(open.has(&format!("  {NOT_FOLLOWED}")));
    let asked = open.asked;
    open.tick(9_580);
    assert_eq!((open.asked, open.host.reads.len()), (asked, reads));
    assert!(open.line("0  @producers").ends_with("due 362.5000"));

    // Paying a line asks the plugin for its one action.
    open.point_at(Target::Line(0));
    assert!(open
        .model
        .hint()
        .starts_with("p pay the line what it is due"));
    let asks = open.press("p");
    assert_eq!(asks, vec![Ask::PayLine { id: 0 }]);
    open.run(asks);
    assert_eq!(open.sent(), vec![("psi", "payLine".to_string())]);
    assert_eq!(
        open.said(),
        ("The line was paid what it was due.".to_string(), Kind::Good)
    );
}

#[test]
fn what_is_held_at_psi_is_taken_out_and_a_matured_bond_redeemed() {
    let mut open = Open::new(a_chain(), 9_500);
    // All of the psi, with nothing typed.
    open.point_at(Target::Held(PSI));
    let asks = open.press("t");
    assert_eq!(
        asks,
        vec![Ask::TakeOut {
            token: PSI,
            amount: 5 * UNIT
        }]
    );
    open.run(asks);
    assert_eq!(open.sent(), vec![("tokens", "transfer".to_string())]);
    assert_eq!(
        open.said(),
        ("Moved to your balance.".to_string(), Kind::Good)
    );
    // Less of the btc, typed with btc's places; more than is there is refused here.
    open.point_at(Target::Held(BTC));
    open.type_in("1");
    assert_eq!(open.press("t"), vec![]);
    assert_eq!(
        open.said(),
        (
            "That is more than the 0.00001000 btc there.".to_string(),
            Kind::Bad
        )
    );
    open.press("Esc");
    open.type_in("0.000004");
    assert_eq!(
        open.press("Enter"),
        vec![Ask::TakeOut {
            token: BTC,
            amount: 400
        }]
    );

    // A bond that has not matured is taken out, not redeemed.
    let bond = Target::Bond(3);
    open.point_at(bond);
    assert_eq!(open.press("r"), vec![]);
    assert_eq!(open.said().0, "b7001010336 matures 1970-01-01 03:36 UTC.");
    assert_eq!(
        open.press("Enter"),
        vec![Ask::TakeOut {
            token: 9,
            amount: 20 * UNIT
        }]
    );
    // From its maturity (closing 3) it is redeemed: all of it, or the amount typed.
    open.tick(13_000);
    open.point_at(bond);
    assert!(open
        .line("20.0000 b7001010336")
        .ends_with("matured: r redeems"));
    open.type_in("7.5");
    let asks = open.press("r");
    assert_eq!(
        asks,
        vec![Ask::RedeemBonds {
            maturity: 3,
            amount: 75_000
        }]
    );
    open.run(asks);
    // (One transaction: the redemption, and after it the person's own transfer of the psi home.)
    assert_eq!(
        open.sent(),
        vec![
            ("psi", "redeemBonds".to_string()),
            ("tokens", "transfer".to_string())
        ]
    );
    assert_eq!(
        open.press("t"),
        vec![Ask::TakeOut {
            token: 9,
            amount: 20 * UNIT
        }]
    );
}

// THE FAULTS THIS CATCHES: a part said under another's name; a share of another whole than the plugin's,
// rounded up, or a part that is something said as nothing; the line not following the wallet or psi's own
// events with nothing pressed; a figure left standing, or made up, where the plugin could not say; the
// plugin's word for "nobody is signed in" shown as it is.
#[test]
fn where_every_psi_is_is_said_as_the_plugin_says_and_follows_by_itself() {
    let mut open = Open::new(a_chain(), 9_500);
    assert_eq!(
        open.line("Liquid"),
        "Liquid 986,700.0000 98.6%   in bonds 900.0000 <0.1%   retired 13,000.0000 1.2%"
    );
    // A pool takes its first payment of 50 psi: its 1,000 bonds are owed, and the reserves hold the 50.
    open.host.next_block(vec![PsiUi::Totals {
        reserves: 350 * UNIT,
        sold: 2 * FOR_SALE,
        redeemed: 100 * UNIT,
        paid_lines: 0,
        paid_btc: 0,
        minted_lines: 5 * UNIT,
        minted_redeem: 0,
        minted_btc: 0,
        btc: 0,
    }]);
    open.pushed();
    assert_eq!(
        open.line("Liquid"),
        "Liquid 986,650.0000 98.5%   in bonds 1,900.0000 0.1%   retired 13,000.0000 1.2%"
    );
    // The wallet says that half of what exists was retired: the line follows, and nothing was pressed.
    open.host
        .wallet
        .issued
        .insert(PSI, (ISSUED, 500_000 * UNIT));
    open.host.wallet_says();
    open.pushed();
    assert_eq!(
        open.line("Liquid"),
        "Liquid 499,650.0000 49.8%   in bonds 1,900.0000 0.1%   retired 500,000.0000 49.9%"
    );
    // The view asked how much psi there is once, and the plugin asked the wallet once.
    assert_eq!(open.host.wallet.asked_of, vec![vec![PSI]]);

    // A wallet that cannot say: the plugin's words, and no figure.
    let mut host = a_chain();
    host.wallet.tokens_fail = Some("the node could not be asked".into());
    let open = Open::new(host, 9_500);
    assert!(open.has("Where every psi is: the node could not be asked"));
    assert!(open.text().iter().all(|line| !line.starts_with("Liquid")));

    // Nobody is signed in: the wallet says it to a person. The view says "sign in" once, of what is yours.
    let node = a_chain().node;
    let mut host = Host::start_as("");
    host.node = node;
    let open = Open::new(host, 9_500);
    let text = open.text();
    assert!(
        text.iter()
            .all(|line| !line.starts_with("Liquid") && !line.contains("not-signed-in")),
        "{text:#?}"
    );
    assert_eq!(text.iter().filter(|l| l.contains(SIGN_IN)).count(), 1);

    // A share is rounded down to a tenth of a percent; what is something is not said as nothing.
    assert_eq!(
        [
            share(986_700, 1_000_600),
            share(900, 1_000_600),
            share(999, 1_000_000),
            share(5, 5),
            share(0, 5),
            share(1, 0),
            share(u64::MAX, u64::MAX),
        ],
        ["98.6%", "<0.1%", "<0.1%", "100.0%", "0.0%", "none", "100.0%"]
    );
}

// THE FAULTS THIS CATCHES: bonds that have matured said as still to come, or the next closing's said
// as all that comes; the line not following a sale with nothing pressed; the line left as it was
// when the clock passes a closing; a line of noughts where nothing is owed; the node read for it as
// time passes.
#[test]
fn what_falls_due_is_said_in_a_line_and_follows_by_itself() {
    let mut host = a_chain();
    host.node
        .totals
        .extend([("sold", 4 * FOR_SALE), ("redeemed", 100 * UNIT)]);
    host.node.maturing = [
        (1, (FOR_SALE, 100 * UNIT)),
        (3, (FOR_SALE, 0)),
        (4, (FOR_SALE, 0)),
        (123, (FOR_SALE, 0)),
    ]
    .into();
    // The third closing is open (it closes at 13,000): the bonds of closing 1 have matured.
    let mut open = Open::new(host, 12_350);
    assert_eq!(
        open.line("Falls due"),
        "Falls due: matured 900.0000   next 1970-01-01 03:36 UTC 1,000.0000   to come in all 3,000.0000"
    );
    // A pool of the open closing takes its first payment: 1,000 more mature at closing 4.
    open.host.next_block(vec![
        PsiUi::Maturing {
            maturity: 4,
            sold: 2 * FOR_SALE,
            redeemed: 0,
        },
        PsiUi::Totals {
            reserves: 350 * UNIT,
            sold: 5 * FOR_SALE,
            redeemed: 100 * UNIT,
            paid_lines: 0,
            paid_btc: 0,
            minted_lines: 5 * UNIT,
            minted_redeem: 0,
            minted_btc: 0,
            btc: 0,
        },
    ]);
    open.pushed();
    assert_eq!(
        open.line("Falls due"),
        "Falls due: matured 900.0000   next 1970-01-01 03:36 UTC 1,000.0000   to come in all 4,000.0000"
    );
    // The clock passes the closing: the view asks about the time it is, and its bonds have matured.
    let reads = open.host.reads.len();
    open.tick(13_001);
    assert_eq!(
        open.line("Falls due"),
        "Falls due: matured 1,900.0000   next 1970-01-01 03:53 UTC 2,000.0000   to come in all 3,000.0000"
    );
    // (The node was read for the next closing's pools and its day, not for what falls due.)
    assert!(
        open.host.reads[reads..]
            .iter()
            .all(|read| !read.contains("maturing(")),
        "{:?}",
        &open.host.reads[reads..]
    );

    // Nothing sold: no line.
    let open = Open::new(Host::start(), 12_350);
    let text = open.text();
    assert!(
        text.iter().all(|line| !line.starts_with("Falls due")),
        "{text:#?}"
    );
}

#[test]
fn before_psi_is_started_and_with_nobody_signed_in_the_view_says_so() {
    let mut host = Host::start();
    host.node.started = false;
    let open = Open::new(host, 9_500);
    assert_eq!(
        open.text(),
        vec!["psi", &format!("  {NOT_STARTED}"), "", "  "]
    );
    assert_eq!(open.model.hint(), "Esc leave");

    // Nobody is signed in: what everybody sees is shown, and nothing of anybody's.
    let mut host = a_chain();
    host.user = String::new();
    let host = {
        let mut signed_out = Host::start_as("");
        signed_out.node = host.node;
        signed_out
    };
    let mut open = Open::new(host, 9_500);
    assert_eq!(
        figures(&open.line("12 moons")),
        figures("12 moons 1,000.0000 300.0000 0.3000 ≥1,000,000.00%")
    );
    let text = open.text();
    let yours = text.iter().position(|l| l == "Yours").unwrap();
    assert_eq!(text[yours + 1], format!("   {SIGN_IN}"));
    // Only the pools, the day and the line can be pointed at.
    assert_eq!(open.model.targets().len(), 7 + 1 + 1);
    assert!(open.host.reads.iter().all(|read| !read.contains("bids(")));
    assert_eq!(open.press("q"), vec![Ask::Leave]);
}

#[test]
fn a_line_pointed_at_with_the_mouse_is_the_one_keys_act_on() {
    let mut open = Open::new(a_chain(), 9_500);
    let rows = lines(&open.model).0;
    // Every line that can be pointed at says its place, in the order drawn.
    let hits: Vec<&str> = rows.iter().filter_map(|row| row.hit.as_deref()).collect();
    assert_eq!(hits.len(), open.model.targets().len());
    assert_eq!((hits[0], hits[7]), ("row:0", "row:7"));
    assert_eq!(open.press("row:7"), vec![]);
    assert_eq!(open.model.selected, Some(Target::Today));
    assert!(open.pointed().starts_with("700.0000 psi for"));
    // An amount typed for one line is let go of when another is pointed at.
    open.type_in("3");
    open.press("Up");
    assert_eq!(open.model.selected, Some(Target::Pool(120)));
    assert!(open.model.typed.is_empty());
    // What was pointed at stays pointed at when lines come and go above it.
    open.point_at(Target::Line(0));
    open.host.wallet.held = Some([(PSI, 0), (BTC, 1_000), (9, 20 * UNIT)].into());
    open.host.wallet_says();
    open.pushed();
    assert!(!open.text().iter().any(|l| l.contains("psi   held at psi")));
    assert_eq!(open.model.selected, Some(Target::Line(0)));
    assert!(open
        .pointed()
        .starts_with("0  @producers   70.0000 psi a day"));
}
