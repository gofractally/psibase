//! AN ANSWER ABOUT A MARGIN ACCOUNT IS OF ONE BLOCK, OR IT IS NOT SAID.
//!
//! What a person owes is the exchange's to say (its picture, by its own
//! events); what their margin account holds is the wallet's (`heldBy`).
//! The two reach the plugin apart: right after a margin trade the picture
//! has the loan and the wallet still says the holdings of before (met on
//! the demo, 2026-12-21: "Long 0.0000002 BTC" beside the full loan). Here
//! the host hands the two over in every order, and each answer a view is
//! given is held to the CHAIN'S OWN ROWS of the block the answer is
//! stamped with.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput, Receipt};
use ex_model::margin;
use ex_model::stage2::Action2;
use serde_json::Value;

/// Every part the exchange has, open: margin and the protections.
const ALL: u32 = 3;

/// A name whose number does not give it back (it is hashed: `names.rs` holds it to that).
const LONG: &str = "tkbznonku";

const POSITION: &str = "{ positions(market: 1) { held { base quote } owes { token amount collateralToken collateral level } } }";
const EVERY_POSITION: &str =
    "{ positions { held { base quote } owes { token amount collateralToken collateral level } } }";
const ORDERS: &str = "{ orders(market: 1) { id mode remaining cancelRepays claimRepays } }";
const MOVE: &str = "{ marginMove(market: 1, token: 1, amount: 1000, from: \"MARGIN\", to: \"SPOT\") { most heldAfter { base quote } owesAfter refused } }";
const MARGIN_QUOTE: &str = "{ quote(market: 1, mode: \"MARGIN\", side: \"SELL\", amount: 100000, limitQuote: 1, limitBase: 1000, atLeast: 0) { base quote refused margin { uses borrows repays heldAfter { base quote } owesAfter } } }";
const MOST: &str =
    "{ orderMost(market: 1, side: \"SELL\", limitQuote: 1, limitBase: 1000, taking: true) { most refused } }";
const SPOT_QUOTE: &str = "{ quote(market: 1, mode: \"SPOT\", side: \"SELL\", amount: 100000, limitQuote: 1, limitBase: 1000, atLeast: 0) { base quote refused } }";
const BALANCES: &str = "{ balances(tokens: [1, 2]) { token { id } spot inOrders } }";
const MARKET: &str = "{ market(id: 1) { pool { base quote } } }";

/// One market (1: BASE/QUOTE, 0.1%) of 100,000,000 base and 200,000,000
/// quote atoms, made by carol, every part open; `person` is signed in and
/// holds what the three of `ledger()` hold.
fn world(person: &str) -> Host {
    let mut ledger = ledger();
    if !["alice", "bob", "carol"].contains(&person) {
        for id in [BASE, QUOTE, OTHER] {
            ledger
                .issue(&Address::spot(person), id, 1_000_000_000, terms::SPOT)
                .unwrap();
            ledger
                .issue(&Address::wallet(person), id, 500_000_000, terms::OWN)
                .unwrap();
        }
    }
    let mut host = Host::on(ledger);
    host.act("ex", Action::Two(Action2::SetOpen { bits: ALL }))
        .unwrap();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 100_000_000,
            quote_amount: 200_000_000,
            fee_ppm: 1000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    if person != "alice" {
        host.sign_in(person);
    }
    host
}

fn n(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("a number: {v}"))
}

fn applied(receipt: Receipt) {
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
}

fn to_margin(host: &mut Host, token: u32, amount: u64) {
    applied(host.intent("to_margin", psio::to_pssz(&(1u32, token, amount))));
}

/// A market order from the margin account, at any price.
fn margin_take(host: &mut Host, side: &str, amount: u64) {
    let worst = if side == "SELL" {
        (1, 1_000)
    } else {
        (1_000, 1)
    };
    applied(host.intent(
        "take",
        psio::to_pssz(&(
            1u32,
            side.to_string(),
            amount,
            RatioInput {
                quote: worst.0,
                base: worst.1,
            },
            0u64,
            Some("MARGIN".to_string()),
        )),
    ));
}

/// A limit order from the margin account.
fn margin_order(host: &mut Host, side: &str, amount: u64, limit: (u64, u64)) {
    applied(host.intent(
        "place_limit",
        psio::to_pssz(&(Order {
            market: 1,
            mode: "MARGIN".into(),
            side: side.into(),
            amount,
            limit: RatioInput {
                quote: limit.0,
                base: limit.1,
            },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    ));
}

/// THE CHAIN'S OWN FIGURES of `who`'s margin account of market 1 as it is
/// now: the two rows (base, quote), and what is owed (the model's figure)
/// with the row of the other token, which is the collateral; none: nothing.
type Whole = ((u64, u64), Option<(u64, u64)>);

fn chains(host: &Host, who: &str) -> Whole {
    let row = |token: u32| {
        host.chain
            .model
            .ledger
            .balance(&Address::margin(who, 1), token)
    };
    let book = &host.chain.model.s2.margin;
    let owes = book.positions.get(&(who.to_string(), 1)).map(|p| {
        let d = &book.debts[&(1, p.token)];
        let collateral = if p.token == BASE { QUOTE } else { BASE };
        (margin::owed(p.units, d.sd, d.shares), row(collateral))
    });
    ((row(BASE), row(QUOTE)), owes)
}

/// What an answer of [`POSITION`] says of the same.
fn told(said: &Value) -> Whole {
    let p = &said["data"]["positions"][0];
    let owes = &p["owes"];
    (
        (n(&p["held"]["base"]), n(&p["held"]["quote"])),
        (!owes.is_null()).then(|| (n(&owes["amount"]), n(&owes["collateral"]))),
    )
}

/// The newest answer since last asked: its stamp and what it says.
#[track_caller]
fn newest(host: &mut Host, view: &Query) -> (u32, Whole) {
    let (block, _, said) = host
        .answers(view)
        .pop()
        .expect("an answer since last asked");
    (block, told(&said))
}

/// Collateral in, and a purchase on margin that borrows: the chain's rows
/// after it. The purchase is applied in the open block; its block is not
/// ended here.
fn collateral_and_a_purchase(host: &mut Host, who: &str, view: &Query) -> (u32, Whole, Whole) {
    to_margin(host, QUOTE, 2_000_000);
    host.block();
    let before = chains(host, who);
    let (at, said) = newest(host, view);
    assert_eq!(said, before, "the whole answer of the block before");
    margin_take(host, "BUY", 2_000_000);
    let after = chains(host, who);
    // (The scene: the base bought is held, and a loan of the quote token stands over it.)
    after.1.expect("the purchase borrowed");
    (at, before, after)
}

/// THE FAULT, AS IT WAS MET. The node's events reach the exchange's plugin
/// before the wallet's (`Wallet::late`): the plugin has done with the
/// purchase's block, loan and all, while the wallet still says the
/// holdings of the block before. EVERY answer a view is given is the
/// chain's own of the block it is stamped with: the loan is never said
/// over the holdings of the block before, and the view goes from the whole
/// answer of one block to the whole answer of the next.
fn the_loan_is_never_said_over_the_holdings_of_the_block_before(who: &str) {
    let mut host = world(who);
    let view = host.open(POSITION);
    host.wallet.late = true;
    let (at, before, after) = a_purchase_unasked(&mut host, who, &view);
    host.block();
    // (Every answer since the purchase was sent: those before its block ended are of the block before.)
    let answers = host.answers(&view);
    for (block, _, said) in &answers {
        let whole = if *block == at { before } else { after };
        assert_eq!(
            told(said),
            whole,
            "the answer stamped {block} is not the chain's of that block: {said}"
        );
    }
    let last = answers.last().map(|(block, _, said)| (*block, told(said)));
    assert_eq!(last, Some((at + 1, after)), "the purchase's block");
    // A block later: the same, of that block.
    host.block();
    assert_eq!(newest(&mut host, &view), (at + 2, after));
}

#[test]
fn the_loan_is_never_said_over_the_holdings_of_the_block_before_for_a_name_that_is_spelled() {
    the_loan_is_never_said_over_the_holdings_of_the_block_before("alice");
}

/// The exchange's event names its account by NUMBER: a person whose name
/// is hashed is held to the same.
#[test]
fn the_loan_is_never_said_over_the_holdings_of_the_block_before_for_a_name_that_is_hashed() {
    the_loan_is_never_said_over_the_holdings_of_the_block_before(LONG);
}

/// BETWEEN THE TWO NOTHING NEW IS SAID, AND THEN THE WHOLE ANSWER IS. The
/// wallet's answer is on its way for as long as the test likes: the block
/// of the purchase ends, a quiet block goes by, and the view keeps the
/// whole answer of the block before; the wallet's answer comes, and the
/// view is given the whole answer of the block the picture is at.
#[test]
fn nothing_new_is_said_until_the_wallet_has_said_the_block_and_then_the_whole_answer_is() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    let (at, _, after) = collateral_and_a_purchase(&mut host, "alice", &view);
    host.answers(&view);
    host.wallet.on_its_way = true;
    host.block();
    assert!(
        host.quiet(&view),
        "the purchase's block is heard and the wallet has not said it"
    );
    host.block();
    assert!(host.quiet(&view), "a quiet block later, still");
    host.held_arrives(None);
    assert_eq!(newest(&mut host, &view), (at + 2, after));
}

/// THE REVERSE: THE WALLET IS AHEAD. The block's events are on their way
/// (`hold_events`) and the wallet has read the block: it says the base
/// bought while the picture has no loan yet. Collateral with no loan is
/// not said either: the view keeps the whole answer of the block before
/// until the exchange's own event of that block is heard.
#[test]
fn the_wallets_new_holdings_are_not_said_before_the_loan_they_were_bought_with() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    let (at, _, after) = collateral_and_a_purchase(&mut host, "alice", &view);
    host.answers(&view);
    host.hold_events = true;
    host.block();
    assert!(
        host.quiet(&view),
        "the wallet has said the block and the exchange's events have not come"
    );
    host.send_held_block();
    assert_eq!(all_since(&mut host, &view), [(at + 1, after)]);
}

/// NO FREEZE. Where nothing of the person's margin account moves in a
/// block the answer goes on at once, though the wallet says nothing (it
/// answers only when its answer is another). A position stands, both
/// sources have said it, and from here on an answer of the wallet's WOULD
/// NOT ARRIVE: nothing in the three scenes below may wait for one.
fn a_position_both_have_said() -> (Host, Query, u32, Whole) {
    let mut host = world("alice");
    let view = host.open(POSITION);
    let (at, _, after) = collateral_and_a_purchase(&mut host, "alice", &view);
    host.block();
    host.answers(&view);
    host.wallet.on_its_way = true;
    (host, view, at + 1, after)
}

/// A quiet block: the same, said of that block.
#[test]
fn a_quiet_block_is_said_at_once() {
    let (mut host, view, at, held) = a_position_both_have_said();
    host.block();
    assert_eq!(newest(&mut host, &view), (at + 1, held));
}

/// Somebody else's trade in the market, which moves the price the level
/// is worked out of: said with its block.
#[test]
fn somebody_elses_trade_is_said_at_once() {
    let (mut host, view, at, _) = a_position_both_have_said();
    host.act(
        "bob",
        Action::Take {
            market: 1,
            mode: 0,
            side: 1,
            amount: 5_000_000,
            worst_price: Ratio {
                quote: 1,
                base: 1_000,
            },
            at_least: 0,
        },
    )
    .unwrap();
    host.block();
    assert_eq!(newest(&mut host, &view), (at + 1, chains(&host, "alice")));
}

/// Interest, which only the picture counts: a day on, somebody's action
/// steps the market's clock, and what is owed is said with the day's
/// interest.
#[test]
fn interest_is_said_at_once() {
    let (mut host, view, _, held) = a_position_both_have_said();
    host.block_after(86_400);
    host.answers(&view);
    host.act("bob", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    host.block();
    // (The scene, on the chain: more is owed than before the day.)
    let owed = |whole: Whole| whole.1.expect("a loan").0;
    owed(chains(&host, "alice"))
        .checked_sub(owed(held) + 1)
        .expect("the day's interest is owed");
    assert_eq!(newest(&mut host, &view).1, chains(&host, "alice"));
}

/// A SECOND PURCHASE WHILE THE WALLET'S ANSWER OF THE FIRST IS STILL TO
/// COME. The wallet's answer of the first purchase's block arrives after
/// the picture has the second: the holdings after the first are not said
/// beside the loan after the second, UNDER WHATEVER NUMBER THE WALLET SAYS
/// THEM: its own block's, or (as the real wallet does when it hears the
/// next block while it reads) the second purchase's block. The wallet's
/// answer of the second block is the whole one.
fn a_second_purchase_before_the_wallet_said_the_first(stamped_with_the_second_block: bool) {
    let mut host = world("alice");
    let view = host.open(POSITION);
    let (at, _, _) = collateral_and_a_purchase(&mut host, "alice", &view);
    host.answers(&view);
    host.wallet.on_its_way = true;
    host.block();
    margin_take(&mut host, "BUY", 500_000);
    let second = chains(&host, "alice");
    host.block();
    assert!(host.quiet(&view));
    host.held_arrives(stamped_with_the_second_block.then_some(at + 2));
    assert!(
        host.quiet(&view),
        "what was held after the first purchase is not said beside what is owed after the second"
    );
    host.held_arrives(None);
    assert_eq!(all_since(&mut host, &view), [(at + 2, second)]);
}

#[test]
fn a_second_purchase_before_the_wallet_said_the_first_which_it_says_under_its_own_block() {
    a_second_purchase_before_the_wallet_said_the_first(false);
}

#[test]
fn a_second_purchase_before_the_wallet_said_the_first_which_it_says_under_the_second_block() {
    a_second_purchase_before_the_wallet_said_the_first(true);
}

/// A DEPOSIT FROM OUTSIDE HAS NO EVENT OF THE EXCHANGE AND IS NOT WAITED
/// FOR. Anybody may deposit into a margin account's row with a plain
/// transfer of the token (the row's terms): the exchange says nothing of
/// it, ever. The wallet's answer of a later block than the exchange's last
/// action there is said once the picture has heard that block.
#[test]
fn a_deposit_from_outside_is_said_though_no_event_of_the_exchange_says_it() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    let (at, _, after) = collateral_and_a_purchase(&mut host, "alice", &view);
    host.block();
    host.block();
    host.answers(&view);
    host.chain
        .transfer(
            "bob",
            BASE,
            &Address::wallet("bob"),
            &Address::margin("alice", 1),
            300_000,
            "",
        )
        .unwrap();
    host.block();
    // (What was held and the deposit, which is collateral; owed: the chain's figure.)
    let owed = chains(&host, "alice").1.expect("the loan").0;
    let (held, loan) = (after.0, after.1.expect("the loan"));
    assert_eq!(
        newest(&mut host, &view),
        (
            at + 3,
            ((held.0 + 300_000, held.1), Some((owed, loan.1 + 300_000)))
        )
    );
}

/// EVERY ANSWER THAT IS WORKED OUT OF THE MARGIN ACCOUNT AND THE LOAN
/// TOGETHER WAITS, AND NOTHING ELSE DOES. While the wallet's answer of the
/// purchase's block is on its way: a move's quote, a margin order's quote,
/// the most of a margin order and the orders (what a cancel would pay
/// back) are not said, to a view
/// that had them open and to one that opens them now; a spot order's
/// quote, the balances and the market are said at once. With the wallet's
/// answer each is said, as a view that opens it then is told.
#[test]
fn what_is_worked_out_of_the_margin_account_waits_and_what_is_not_goes_on() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    to_margin(&mut host, QUOTE, 20_000_000);
    host.block();
    // A margin order that rests and borrows at its posting: the orders say what its cancel would pay back.
    margin_order(&mut host, "SELL", 1_000_000, (9, 4));
    host.block();
    let orders = host.open(ORDERS);
    let said = host.latest(&orders);
    // (A number: a margin order where the person owes, so the orders are worked out of both sources.)
    n(&said["orders"][0]["cancelRepays"]);
    let market = host.open(MARKET);
    host.answers(&market);
    let (at, _) = newest(&mut host, &view);
    host.wallet.on_its_way = true;
    // A purchase from the margin account: its base pays the loan down, its quote leaves the account.
    margin_take(&mut host, "BUY", 400_000);
    // (What the views were told when it was applied is not what is asked of below.)
    host.answers(&view);
    host.answers(&orders);
    host.block();
    assert!(
        host.quiet(&view),
        "the position, before the wallet said the block"
    );
    assert!(
        host.quiet(&orders),
        "what a cancel would pay back, before the wallet said the block"
    );
    // (The market is the picture's alone: its pool after the purchase is said with the block.)
    let (block, _, _) = host.answers(&market).pop().expect("the market");
    assert_eq!(block, at + 1, "the market waits for nothing");
    let waiting = [MOVE, MARGIN_QUOTE, MOST].map(|text| (host.open(text), text));
    for (query, text) in &waiting {
        assert!(host.quiet(query), "said before the wallet said: {text}");
    }
    for text in [SPOT_QUOTE, BALANCES] {
        let query = host.open(text);
        assert!(!host.quiet(&query), "{text} waits for nothing");
        host.close(query);
    }
    host.held_arrives(None);
    let [(a_move, _), (a_quote, _), (a_most, _)] = &waiting;
    for (query, text) in [
        (&view, POSITION),
        (&orders, ORDERS),
        (a_move, MOVE),
        (a_quote, MARGIN_QUOTE),
        (a_most, MOST),
    ] {
        let was_told = host
            .answers(query)
            .pop()
            .map(|(_, _, said)| said["data"].clone());
        assert_eq!(
            was_told,
            Some(host.now(text)),
            "once the wallet said the block"
        );
    }
}

/// A WALLET THAT CAN SAY NO MORE IS NOT WAITED FOR. Its query ends while
/// its answer of the purchase's block is awaited: the view is told what is
/// held, and that it is not live, as it is whenever the wallet cannot say.
#[test]
fn a_wallet_whose_query_ended_is_not_waited_for() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    collateral_and_a_purchase(&mut host, "alice", &view);
    host.answers(&view);
    host.wallet.on_its_way = true;
    host.block();
    assert!(host.quiet(&view));
    host.end_wallet_lives("the wallet's plugin was stopped");
    assert!(!host.quiet(&view), "an answer, and it says it is not live");
    assert!(!host.followed(&view));
}

/// NOR IS A PICTURE THAT IS FOLLOWED NO MORE. The wallet is ahead and the
/// subscription ends before the block's events came: none will, and the
/// view is told what is held, not live.
#[test]
fn a_picture_whose_subscription_ended_is_not_waited_for() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    collateral_and_a_purchase(&mut host, "alice", &view);
    host.answers(&view);
    host.hold_events = true;
    host.block();
    assert!(host.quiet(&view));
    host.end_subscriptions("lost");
    assert!(!host.quiet(&view), "an answer, and it says it is not live");
    assert!(!host.followed(&view));
}

/// AN ACTION OF THE EXCHANGE'S THAT MOVES NO AMOUNT OF THE MARGIN ACCOUNT
/// WAITS FOR NOTHING. A margin order that borrows all it offers takes
/// nothing from the account: the exchange's event says the loan beside the
/// very amounts the wallet has said already (a row the wallet has not said
/// holds nothing). The loan is said with that block, whatever the wallet
/// has on its way: no amount in it is another.
#[test]
fn an_action_that_moves_no_row_of_the_margin_account_waits_for_nothing() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    to_margin(&mut host, QUOTE, 20_000_000);
    host.block();
    let (at, before) = newest(&mut host, &view);
    host.wallet.on_its_way = true;
    margin_order(&mut host, "SELL", 1_000_000, (9, 4));
    // (The scene: a loan was made. What is held is what the view was told before.)
    let loan = chains(&host, "alice").1;
    loan.expect("the order borrowed at its posting");
    host.block();
    assert_eq!(newest(&mut host, &view), (at + 1, (before.0, loan)));
}

/// "NO POSITION" IS AN ANSWER OF A BLOCK TOO. The list of every market
/// has no row of a market where the wallet says nothing is held and
/// nothing is owed. The first collateral goes in: the exchange's event of
/// that block says the account holds it, and the wallet has not said so
/// yet. The empty list is not said under that block; with the wallet's
/// answer the row is.
#[test]
fn the_empty_list_is_not_said_of_the_block_the_first_collateral_went_in() {
    let mut host = world("alice");
    let list = host.open(EVERY_POSITION);
    let (at, _, _) = host.answers(&list).pop().expect("the list");
    host.wallet.on_its_way = true;
    to_margin(&mut host, BASE, 2_000_000);
    host.answers(&list);
    host.block();
    assert!(
        host.quiet(&list),
        "nothing held, said of the block in which the chain has the collateral"
    );
    host.held_arrives(None);
    assert_eq!(newest(&mut host, &list), (at + 1, ((2_000_000, 0), None)));
}

/// AFTER A LOAD NO EVENT OF THE EXCHANGE HAS SAID THE ROWS YET: the part
/// is read with the loan, and the wallet is taken at its word once the
/// picture has heard the wallet's block. The person signs in again (the
/// part is read anew). Then the wallet is ahead by a purchase: its new
/// holdings are not said before the picture has heard that block, and
/// then the whole answer is, and nothing else.
#[test]
fn after_a_load_the_wallets_new_holdings_wait_for_the_pictures_block() {
    let mut host = world("alice");
    let view = host.open(POSITION);
    let (at, _, _) = collateral_and_a_purchase(&mut host, "alice", &view);
    host.block();
    host.becomes("bob");
    host.becomes("alice");
    host.answers(&view);
    margin_take(&mut host, "BUY", 500_000);
    let second = chains(&host, "alice");
    host.answers(&view);
    host.hold_events = true;
    host.block();
    assert!(
        host.quiet(&view),
        "the wallet has said the block and the picture has not heard it"
    );
    host.send_held_block();
    assert_eq!(all_since(&mut host, &view), [(at + 2, second)]);
}

/// The scene of [`collateral_and_a_purchase`] with NOTHING ASKED of the
/// plugin on the way (the block's number is the chain's own): for the test
/// whose own lines hold the plugin to the purchase's block.
fn a_purchase_unasked(host: &mut Host, who: &str, view: &Query) -> (u32, Whole, Whole) {
    to_margin(host, QUOTE, 2_000_000);
    host.block();
    let (at, before) = (host.chain.head(), chains(host, who));
    host.answers(view);
    margin_take(host, "BUY", 2_000_000);
    let after = chains(host, who);
    after.1.expect("the purchase borrowed");
    (at, before, after)
}

/// EVERY answer since last asked, in the order they came: the stamp of
/// each and what it says. (Where a view is to go from one whole answer
/// to the next with nothing between.)
fn all_since(host: &mut Host, view: &Query) -> Vec<(u32, Whole)> {
    host.answers(view)
        .iter()
        .map(|(block, _, said)| (*block, told(said)))
        .collect()
}

// ------------------------------------------------ the receipt's block

/// A sale from the margin account at any price: the receipt, as given.
fn sells_from_margin(host: &mut Host, amount: u64) -> Receipt {
    let worst = RatioInput {
        quote: 1,
        base: 1_000,
    };
    host.intent(
        "take",
        psio::to_pssz(&(
            1u32,
            "SELL".to_string(),
            amount,
            worst,
            0u64,
            Some("MARGIN".to_string()),
        )),
    )
}

/// THE RECEIPT OF AN INTENT SAYS THE BLOCK ITS ACTION WAS APPLIED IN, in
/// the number the answers are stamped with: a view finds the answer of
/// its press by it. Half of a position is closed (the loan is paid down).
/// The plugin says the open answer again when the press goes out and
/// when it comes back, as it stood, and at the blocks after: of every
/// answer since the press, none stamped before the receipt's block shows
/// the account after the close, and the FIRST stamped with it or with a
/// later one does (it is whole: `World::one_block`).
fn the_close_is_the_first_answer_of_the_receipts_block_or_later(wallet_late: bool) {
    let (mut host, view, _, held) = a_position_both_have_said();
    host.wallet.on_its_way = false;
    host.wallet.late = wallet_late;
    let receipt = sells_from_margin(&mut host, held.0 .0 / 2);
    let closed = chains(&host, "alice");
    host.block();
    host.block();
    let answers = all_since(&mut host, &view);
    let block = receipt.block.expect("the block of an applied action");
    let earlier = answers.iter().filter(|(stamp, _)| *stamp < block);
    assert_eq!(
        earlier.filter(|(_, whole)| *whole != held).count(),
        0,
        "an answer stamped before block {block} is not the account as it was: {answers:?}"
    );
    let first = answers.iter().find(|(stamp, _)| *stamp >= block);
    assert_eq!(
        first.map(|(_, whole)| *whole),
        Some(closed),
        "the first answer stamped {block} or later is the close's: {answers:?}"
    );
}

#[test]
fn the_close_is_the_first_answer_of_the_receipts_block_or_later_the_wallet_in_step() {
    the_close_is_the_first_answer_of_the_receipts_block_or_later(false);
}

#[test]
fn the_close_is_the_first_answer_of_the_receipts_block_or_later_the_wallet_late() {
    the_close_is_the_first_answer_of_the_receipts_block_or_later(true);
}

/// A REFUSED INTENT NAMES NO BLOCK: nothing was applied. (More is moved
/// into the margin account than the person has.)
#[test]
fn a_refused_intents_receipt_names_no_block() {
    let (mut host, _view, _, _) = a_position_both_have_said();
    let receipt = host.intent(
        "to_margin",
        psio::to_pssz(&(1u32, QUOTE, 4_000_000_000_000u64)),
    );
    assert_eq!(
        (receipt.state.as_str(), receipt.block),
        (state::REFUSED, None),
        "{receipt:?}"
    );
}

/// WHERE THE HOST NAMES NO BLOCK THE RECEIPT NAMES NONE: what the plugin
/// reckons for itself then (a block after the last it heard of) is not
/// said to the view.
#[test]
fn where_the_host_names_no_block_the_receipt_names_none() {
    let (mut host, _view, _, held) = a_position_both_have_said();
    host.names_no_block = true;
    let receipt = sells_from_margin(&mut host, held.0 .0 / 2);
    assert_eq!(
        (receipt.state.as_str(), receipt.block),
        (state::APPLIED, None),
        "{receipt:?}"
    );
}
