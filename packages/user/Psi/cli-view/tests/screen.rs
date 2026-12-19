//! The psi view on a terminal, as text. Its two prepared queries are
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
    lines, Ask, Kind, Model, Refusal, Target, APPROVE_FIRST, DUE_EVERY, NOT_FOLLOWED, NOT_STARTED,
    SIGN_IN,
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
    /// How often what everybody sees was asked about.
    asked: usize,
}

impl Open {
    /// The view is opened at the time the host's clock says (`at`).
    fn new(mut host: Host, at: u32) -> Open {
        host.clock(at);
        let mine = host.open_request(queries::mine::Variables {}.request().unwrap());
        let mut open = Open {
            host,
            model: Model::default(),
            public: None,
            mine,
            asked: 0,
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
        self.pushed();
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
            // (The played calendar: closing 0 is 10,000 seconds after 1970.)
            "Bond pools   close 1970-01-01 02:46 UTC, in 8m 20s",
            "   term               psi paid in       price           a year               yours",
            " ▸   1 moon                0.0000           -                -                    ",
            "     3 moons               0.0000           -                -                    ",
            "     6 moons               0.0000           -                -                    ",
            // 300 psi for 1,000 bonds; 100 of the 300 are hers. (On the played calendar a moon is 1,000
            // seconds, so 0.3 psi for a psi twelve of them later is more a year than the plugin says.)
            "    12 moons             300.0000      0.3000    1,000,000.00%            100.0000",
            "    24 moons               0.0000           -                -                    ",
            "    60 moons               0.0000           -                -                    ",
            "   120 moons               0.0000           -                -                    ",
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
        figures("12 moons 325.5000 0.3255 1,000,000.00% 125.5000")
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
        figures("12 moons 325.5000 0.3255 1,000,000.00% 125.5000")
    );
    assert_eq!(open.said(), ("Paid in.".to_string(), Kind::Good));
    // What was typed is gone.
    assert!(!open.text().iter().any(|l| l.contains("Amount:")));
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
    assert_eq!(open.sent(), vec![("psi", "claimDay".to_string())]);
    assert_eq!(
        open.said(),
        (
            "The day's psi is yours, held at psi.".to_string(),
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
    assert_eq!(open.sent(), vec![("psi", "redeem".to_string())]);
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
    assert!(open.line("Bond pools").ends_with("02:46 UTC, now"));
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
        "Bond pools   close 1970-01-01 03:03 UTC, in 16m 39s"
    );
    // Her payment is into the closing before: no pool of this one has anything of hers.
    assert_eq!(
        figures(&open.line("12 moons")),
        figures("12 moons 0.0000 - -")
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
    assert_eq!(open.sent(), vec![("psi", "redeemBonds".to_string())]);
    assert_eq!(
        open.press("t"),
        vec![Ask::TakeOut {
            token: 9,
            amount: 20 * UNIT
        }]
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
        figures("12 moons 300.0000 0.3000 1,000,000.00%")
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
