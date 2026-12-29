//! THE NEXT BATCH'S START (`src/start.rs`): a withdrawal's batch is started
//! by the person's press once its time has come, or by the plugin at that
//! time where the person switched "Background transactions" on for this
//! app in their client. Nothing runs on a clock of the plugin's own: it
//! asks its client for one wake.
//!
//! The client is played by the test (`live_host`): its clock, its wakes,
//! its word on the person's switch, its question to the person, and what
//! becomes of a transaction sent in the background.

mod live_host;

use bitcoin_client_plugin::api::api::args;
use bitcoin_client_plugin::start::{MARGIN, REASON, WORDS};
use btcbridge::ui::{status, BridgeUi};
use live_host::*;
use psibase_client_plugin::envelope::OK;
use psibase_client_plugin::host::{BACKGROUND_REASON_MAX, BACKGROUND_WORDS_MAX};
use serde_json::{json, Value};

const MINE: &str = "{ user mine { startable background startSaid withdrawals { id status due } } }";
/// From when alice's withdrawal's batch may be made, as the bridge says it.
const DUE: u64 = 1_766_000_300;
const TO: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";
/// Alice's withdrawal, and bob's.
const HERS: u64 = 9;
const HIS: u64 = 12;

fn bridge_says(paused: bool) -> String {
    format!(
        r#""bridge":{{"ready":true,"network":"regtest","token":7,"paused":{paused},"reason":"","required":2,"relayHeight":14,"relayTime":1700000000,"relayPaused":false,"minDeposit":1000,"minWithdrawal":10000,"serviceFee":100,"depositFeeBps":10,"nextFeeBps":10,"nextFeeAt":0}}"#
    )
}

/// A withdrawal that waits for its batch, which may be made from `due`.
fn waiting(id: u64, due: u64) -> String {
    format!(
        r#"{{"id":{id},"address":"{TO}","amount":500000,"maxFee":10000,"serviceFee":100,"status":0,"batch":0,"signed":0,"txid":"","due":{due}}}"#
    )
}

/// A bridge (stopped or not) at which alice has these withdrawals, and bob
/// one that waits from a minute after [`DUE`].
fn node_of(paused: bool, hers: Vec<String>) -> impl Fn(&str) -> Result<String, String> {
    move |query: &str| {
        let rows = |rows: &[String]| {
            format!(
                r#""mine":{{"held":999000,"addresses":[],"withdrawals":[{}]}}"#,
                rows.join(",")
            )
        };
        Ok(if query.contains("bridge {") {
            bridge_says(paused)
        } else if query.contains(r#"mine(owner: "alice")"#) {
            rows(&hers)
        } else if query.contains(r#"mine(owner: "bob")"#) {
            rows(&[waiting(HIS, DUE + 60)])
        } else {
            return Err(format!("the test's node has no answer to {query}"));
        })
    }
}

/// The bridge's word on alice's withdrawal: where it is now.
fn hers_is(state: u8, batch: u32) -> Vec<u8> {
    hers_from(state, batch, DUE)
}

/// The same, where it waits from `due`.
fn hers_from(state: u8, batch: u32, due: u64) -> Vec<u8> {
    event(BridgeUi::Request {
        owner: account("alice"),
        id: HERS,
        address: text(TO),
        amount: 500_000,
        max_fee: 10_000,
        service_fee: 100,
        status: state,
        batch,
        txid: text(""),
        due: if state == status::QUEUED { due } else { 0 },
    })
}

/// An open page of alice's.
struct Page {
    mine: Prepared,
    /// Its live query of what is hers.
    query: u64,
    /// The plugin's subscription to the bridge's events.
    subscription: u64,
}

impl Page {
    /// What the query was last answered, if it was answered since the
    /// last look: `mine`.
    fn said(&self) -> Option<Value> {
        let item = items(self.query).pop()?;
        let read = self.mine.read(&item.answer);
        assert_eq!(read["errors"], json!(null), "{read}");
        Some(read["data"].clone())
    }

    /// (`startable`, `background`, `startSaid`) as last answered.
    fn start(&self) -> Option<(bool, bool, String)> {
        let said = self.said()?;
        let mine = &said["mine"];
        Some((
            mine["startable"].as_bool().expect("startable"),
            mine["background"].as_bool().expect("background"),
            mine["startSaid"].as_str().expect("startSaid").to_string(),
        ))
    }
}

/// Alice opens the app when the client's clock says `now`, at a bridge
/// (stopped or not) where her one withdrawal waits from [`DUE`]: the page,
/// with its first answer not looked at yet.
fn opened(now: u64, paused: bool) -> Page {
    opened_with(now, paused, vec![waiting(HERS, DUE)])
}

fn opened_with(now: u64, paused: bool, hers: Vec<String>) -> Page {
    start_at(now, "alice");
    let mine = Prepared::new(MINE);
    let query = open(8, mine.request("{}"));
    let subscription = subscription();
    let asked = serve_with(&node_of(paused, hers));
    assert_eq!(asked.len(), 2, "the bridge and what is hers: {asked:?}");
    Page {
        mine,
        query,
        subscription,
    }
}

/// Everything the plugin asked of its client or its node, of the kinds a
/// start could ask: nothing more is to be found after a call ended.
fn nothing_more(what: &str) {
    assert!(queries().is_empty(), "{what}: the node was read");
    assert!(wakes().is_empty(), "{what}: another wake was asked for");
    assert_eq!(switch(true), 0, "{what}: the switch was asked for");
    assert!(sent_under().is_empty(), "{what}: a start was sent");
    assert!(submitted().is_empty(), "{what}: a transaction was sent");
    assert!(background_asks().is_empty(), "{what}: the person was asked");
}

/// The words are the client's to show: each within the client's bound,
/// which refuses more and does not cut.
#[test]
fn the_plugins_words_fit_what_a_client_takes() {
    for (words, most) in [
        (REASON, BACKGROUND_REASON_MAX),
        (WORDS, BACKGROUND_WORDS_MAX),
    ] {
        assert!(
            !words.is_empty() && words.chars().count() <= most,
            "{words:?} is over {most}"
        );
        assert!(
            !words.chars().any(char::is_control),
            "{words:?} is not one plain line"
        );
    }
}

/// The faults this catches: no wake asked for (the line never says that
/// the batch can be started); the wake asked at the bridge's time with no
/// margin (a device whose clock is ahead sends a start the bridge
/// refuses); the press offered by a clock read here, before the client's
/// wake came; a wake asked for again with every answer; the node read
/// when the time comes; a start sent with the switch off.
#[test]
fn one_wake_is_asked_for_the_bridges_time_and_the_press_is_offered_when_it_comes() {
    let page = opened(DUE - 100, false);
    assert_eq!(
        page.start(),
        Some((false, false, String::new())),
        "before the time nothing is offered"
    );
    let (wake, at) = wake();
    assert_eq!(at, DUE + MARGIN, "the bridge's time, a little late");
    assert!(
        at > DUE,
        "not at the bridge's own time: a device whose clock is ahead would start too early"
    );
    assert_eq!(switch(false), 1, "the person's switch is asked for, once");
    assert_eq!(
        page.start(),
        None,
        "an answer that did not change is not sent"
    );

    // A block goes by, and another query is opened when this device's
    // clock is past the time: nothing more is asked, and the press is not
    // offered before the client's wake.
    block(page.subscription, 40, vec![]);
    page.said();
    clock(DUE + MARGIN + 10);
    let early = open(9, page.mine.request("{}"));
    let said = page
        .mine
        .read(&items(early).pop().expect("answered at once").answer);
    assert_eq!(said["data"]["mine"]["startable"], json!(false), "{said}");
    nothing_more("before the wake");

    // The wake comes. The switch is asked for again before anything is
    // sent, and the press is not offered meanwhile: it is off, and then
    // the open queries are answered again, with no read.
    woke(wake, DUE + MARGIN);
    assert_eq!(
        page.start(),
        None,
        "not while the plugin's own start may go"
    );
    assert_eq!(switch(false), 1);
    assert_eq!(
        page.start(),
        Some((true, false, String::new())),
        "the press is offered"
    );
    nothing_more("with the switch off");
}

/// The faults this catches: the earliest of several times not the one
/// woken for (a later withdrawal's time is waited for while the batch
/// could be made); a withdrawal that is in a batch still counted as
/// waiting; no new wake when the earliest one is no longer waiting.
#[test]
fn the_wake_is_for_the_earliest_withdrawal_that_still_waits() {
    let page = opened_with(
        DUE - 100,
        false,
        vec![waiting(HERS + 1, DUE + 50), waiting(HERS, DUE)],
    );
    assert_eq!(wake().1, DUE + MARGIN);
    switch(false);
    // Her older one is put into a batch (somebody started it): the wake
    // is now for the other.
    block(page.subscription, 40, vec![]);
    block(page.subscription, 41, vec![hers_is(status::IN_BATCH, 3)]);
    assert_eq!(wake().1, DUE + 50 + MARGIN);
    assert_eq!(switch(false), 1);
    nothing_more("after the new wake");
}

/// The faults this catches: nothing sent with the switch on (the person
/// allowed it and their withdrawal waits for somebody else); a plain
/// `submit`, which a client refuses with nobody pressing, or a send under
/// other words than the plugin's; another action than `makeBatch`; a start
/// sent twice for one time.
#[test]
fn with_the_switch_on_the_plugin_starts_the_batch_when_the_time_comes_once() {
    let page = opened(DUE - 100, false);
    page.said();
    let (wake_request, at) = wake();
    assert_eq!(switch(true), 1);
    assert_eq!(
        page.start(),
        Some((false, true, String::new())),
        "the line says the switch is on"
    );
    block(page.subscription, 40, vec![]);
    page.said();

    woke(wake_request, at);
    assert!(sent_under().is_empty(), "the switch is asked for first");
    assert_eq!(switch(true), 1);
    let sent = sent_under();
    assert_eq!(sent.len(), 1, "one start: {sent:?}");
    assert_eq!(sent[0].1, WORDS, "under the plugin's own words");
    assert_eq!(sent[0].2, ["makebatch"], "the bridge's one action");
    assert!(submitted().is_empty(), "nothing a client would ask about");
    assert_eq!(
        page.start(),
        None,
        "the press is not offered while the plugin's start is on its way"
    );
    applied(sent[0].0);
    assert_eq!(
        page.start(),
        Some((true, true, String::new())),
        "applied: until the bridge says where her withdrawal is, it waits"
    );
    nothing_more("after the start");

    // The bridge left her withdrawal waiting (its batch took others): the
    // same time is not started for again, whatever has the plugin woken.
    call(
        20,
        "ask_background",
        psio::to_pssz(&args::ask_background {}),
    );
    let asks = background_asks();
    assert_eq!(asks.len(), 1, "{asks:?}");
    reply(asks[0].0, OK, psio::to_pssz(&true));
    assert_eq!(
        answered(20)
            .expect("answered")
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(true)
    );
    let (again, at) = wake();
    assert_eq!(
        at,
        DUE + MARGIN,
        "the time that has come is asked for again"
    );
    switch(true);
    woke(again, at);
    assert_eq!(switch(true), 1);
    assert_eq!(
        page.start(),
        Some((true, true, String::new())),
        "the press is hers again"
    );
    nothing_more("a second wake for the same time");
}

/// A NEW TIME IS A NEW START. Her start at her withdrawal's time made a
/// batch that did not take it (a batch takes the oldest requests), and
/// the bridge names hers a new time. The plugin asks for a wake at that
/// one, offers no press meanwhile, and when it comes starts a batch once
/// more: once for that time too.
///
/// The faults this catches: a start made once for a withdrawal and not
/// once for each time the bridge names (hers would wait for a press as
/// soon as one batch did not take it); the new time not woken for, or the
/// press left on offer from the time before while the plugin's own start
/// is still to come.
#[test]
fn a_new_time_the_bridge_names_is_woken_for_and_started_at_once_more() {
    let page = opened(DUE - 100, false);
    page.said();
    let (first, at) = wake();
    assert_eq!(switch(true), 1);
    block(page.subscription, 40, vec![]);
    page.said();
    woke(first, at);
    assert_eq!(switch(true), 1);
    let sent = sent_under();
    assert_eq!(sent.len(), 1, "her time: one start");
    applied(sent[0].0);
    assert_eq!(page.start(), Some((true, true, String::new())));
    nothing_more("after the first start");

    // The bridge says hers still waits, from a new time.
    let anew = DUE + 40;
    block(
        page.subscription,
        41,
        vec![hers_from(status::QUEUED, 0, anew)],
    );
    let (second, at) = wake();
    assert_eq!(at, anew + MARGIN, "the new time is woken for");
    assert_eq!(switch(true), 1);
    assert_eq!(
        page.start(),
        Some((false, true, String::new())),
        "no press before the new time's wake"
    );
    nothing_more("before the new time");

    woke(second, at);
    assert!(sent_under().is_empty(), "the switch is asked for first");
    assert_eq!(switch(true), 1);
    let sent = sent_under();
    assert_eq!(sent.len(), 1, "the new time: one more start");
    assert_eq!(sent[0].1, WORDS);
    assert_eq!(sent[0].2, ["makebatch"]);
    applied(sent[0].0);
    assert_eq!(page.start(), Some((true, true, String::new())));
    nothing_more("after the second start");
}

/// The faults this catches: a start the person allowed only now not made
/// for a time that has already come (they said yes and nothing happens);
/// the person asked in other words than the plugin's purpose; a "no"
/// taken as a "yes".
#[test]
fn a_person_who_allows_it_after_the_time_came_has_the_batch_started() {
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(false);
    block(page.subscription, 40, vec![]);
    woke(wake_request, at);
    switch(false);
    assert_eq!(page.start(), Some((true, false, String::new())));

    // "Not now": nothing changes, and nothing is started.
    call(
        20,
        "ask_background",
        psio::to_pssz(&args::ask_background {}),
    );
    let asks = background_asks();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert_eq!(asks[0].1, REASON, "the plugin's purpose, for the person");
    reply(asks[0].0, OK, psio::to_pssz(&false));
    assert_eq!(
        answered(20)
            .expect("answered")
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(false)
    );
    assert_eq!(page.start(), None);
    nothing_more("after a no");

    // "Allow": the line says so, and the time that has come is woken for
    // at once and started.
    call(
        21,
        "ask_background",
        psio::to_pssz(&args::ask_background {}),
    );
    reply(background_asks()[0].0, OK, psio::to_pssz(&true));
    assert_eq!(
        answered(21)
            .expect("answered")
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(true)
    );
    assert_eq!(page.start(), Some((true, true, String::new())));
    let (again, at) = wake();
    assert_eq!(at, DUE + MARGIN);
    assert_eq!(switch(true), 1);
    woke(again, at);
    assert_eq!(
        page.start(),
        Some((false, true, String::new())),
        "the press is taken back while the plugin's start goes"
    );
    assert_eq!(switch(true), 1);
    let sent = sent_under();
    assert_eq!(sent.len(), 1, "{sent:?}");
    applied(sent[0].0);
    nothing_more("after the start");
}

/// The faults this catches: a refusal kept from the person (their
/// withdrawal waits and nothing says why); a refused start sent again by
/// itself; the refusal still said after the person started the batch
/// themselves; the press sent "under" a permission instead of asked about.
#[test]
fn a_refused_start_is_said_until_the_person_presses() {
    const WHY: &str = "host: no page asked for this transaction: it needs fuel: a refill is not bought in the background";
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    block(page.subscription, 40, vec![]);
    woke(wake_request, at);
    switch(true);
    page.said();
    let sent = sent_under();
    assert_eq!(sent.len(), 1, "{sent:?}");
    refused(sent[0].0, WHY);
    assert_eq!(
        page.start(),
        Some((true, true, WHY.to_string())),
        "the line says why, and the press is offered"
    );
    nothing_more("after the refusal");

    // The press: the person's own transaction, which their client shows.
    call(20, "make_batch", psio::to_pssz(&args::make_batch {}));
    assert_eq!(
        page.start(),
        Some((true, true, String::new())),
        "the plugin's refusal is said no longer"
    );
    let pressed = submitted();
    assert_eq!(pressed.len(), 1, "{pressed:?}");
    assert_eq!(pressed[0].1, ["makebatch"]);
    assert!(sent_under().is_empty(), "a press is not a background send");
    applied(pressed[0].0);
    assert!(answered(20).expect("answered").is_ok());
    nothing_more("after the press");
}

/// The fault this catches: "No pending withdrawals" said to the person as
/// a failure, when it means that somebody else started the batch first.
#[test]
fn a_start_that_found_nothing_waiting_says_nothing() {
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    woke(wake_request, at);
    switch(true);
    page.said();
    let sent = sent_under();
    refused(sent[0].0, "btc: No pending withdrawals");
    // (The bridge's events are not followed here: what is hers is read
    // again, as after any command of the plugin's.)
    let asked = serve_with(&node_of(false, vec![]));
    assert_eq!(asked.len(), 1, "{asked:?}");
    let said = page.said().expect("her rows, read again");
    assert_eq!(said["mine"]["startSaid"], json!(""), "{said}");
    assert_eq!(said["mine"]["startable"], json!(false), "{said}");
    nothing_more("after it");
}

/// The faults this catches: a start sent at a bridge that is stopped (the
/// bridge refuses it, and the person is told of a refused transaction);
/// the press offered there; a start sent for a withdrawal that somebody
/// else's batch took meanwhile, before the wake came or while the switch
/// was asked for after it.
#[test]
fn nothing_is_started_at_a_stopped_bridge_or_for_what_no_longer_waits() {
    // Stopped: the time comes, and nothing is offered or asked.
    let page = opened(DUE - 100, true);
    let (wake_request, at) = wake();
    switch(true);
    page.said();
    woke(wake_request, at);
    assert_eq!(page.start(), None, "nothing to say at a stopped bridge");
    nothing_more("at a stopped bridge");

    // In a batch by the time the wake comes: nothing is asked.
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    block(page.subscription, 40, vec![]);
    block(page.subscription, 41, vec![hers_is(status::IN_BATCH, 3)]);
    page.said();
    woke(wake_request, at);
    assert_eq!(page.start(), None);
    nothing_more("for a withdrawal in a batch");

    // Put into a batch while the switch is asked for, the wake having
    // come: nothing is sent.
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    block(page.subscription, 40, vec![]);
    page.said();
    woke(wake_request, at);
    let asked = take("background");
    assert_eq!(asked.len(), 1, "the switch is asked for before a start");
    block(page.subscription, 41, vec![hers_is(status::IN_BATCH, 3)]);
    reply(asked[0].request, OK, psio::to_pssz(&true));
    page.said();
    nothing_more("for a withdrawal put into a batch while the switch was asked for");
}

/// The faults this catches: in a client that cannot wake a plugin the
/// press never offered (the line says a time and nothing follows), or the
/// wake asked for again with every answer, or with every new time the
/// bridge names.
#[test]
fn a_client_that_cannot_wake_a_plugin_has_the_press_offered_while_one_waits() {
    let page = opened(DUE - 100, false);
    let (wake_request, _) = wake();
    switch(false);
    page.said();
    refused(wake_request, "no such method: wake_at");
    assert_eq!(page.start(), Some((true, false, String::new())));
    block(page.subscription, 40, vec![]);
    open(9, page.mine.request("{}"));
    nothing_more("in such a client");
    // The bridge names a new time: such a client is not asked again, and
    // the press stays on offer.
    page.said();
    block(
        page.subscription,
        41,
        vec![hers_from(status::QUEUED, 0, DUE + 40)],
    );
    assert_eq!(page.start(), Some((true, false, String::new())));
    nothing_more("at a new time, in such a client");
}

/// The faults this catches: a wake that ended because the app's last page
/// closed never asked for again (the app is opened again and the line
/// stays at "from 14:05" for good); a wake that a later one replaced
/// taken as ended, and asked for once more with every answer.
#[test]
fn a_wake_that_ended_with_the_last_page_is_asked_for_again_by_the_next() {
    let page = opened(DUE - 100, false);
    let (first, _) = wake();
    switch(false);
    // (The bridge's events are followed: a query opened from here on is
    // answered from what is kept, with no read of the node.)
    block(page.subscription, 40, vec![]);
    refused(first, "wake_at: the last page of btc closed");
    assert_eq!(page.start().map(|s| s.0), Some(false), "nothing is offered");
    assert!(
        wakes().is_empty(),
        "nothing is asked with no query answered"
    );
    open(9, page.mine.request("{}"));
    let (second, at) = wake();
    assert_eq!(at, DUE + MARGIN);
    assert_eq!(switch(false), 1);

    // The person allows background sends, which has the time asked for
    // anew: the client ends the wake before it as replaced, and the new
    // one stands.
    call(
        20,
        "ask_background",
        psio::to_pssz(&args::ask_background {}),
    );
    reply(background_asks()[0].0, OK, psio::to_pssz(&true));
    answered(20).expect("answered").expect("asked");
    let (third, at) = wake();
    assert_eq!(switch(true), 1);
    refused(second, "wake_at: replaced by a later wake");
    open(10, page.mine.request("{}"));
    assert!(wakes().is_empty(), "the newer wake stands");
    page.said();
    woke(third, at);
    // (Switched off again in the client's settings meanwhile.)
    assert_eq!(switch(false), 1);
    assert_eq!(page.start(), Some((true, false, String::new())));
}

/// The faults this catches: another app's plugin, or a visitor, having the
/// person asked in this app's name.
#[test]
fn only_the_apps_own_view_has_the_person_asked() {
    let _page = opened(DUE - 100, false);
    wakes();
    switch(false);
    for (request, from, origin) in [
        (20, "other", "other"),
        (21, "other/view", "other"),
        (22, "other", APP),
    ] {
        call_as(
            request,
            from,
            origin,
            "ask_background",
            psio::to_pssz(&args::ask_background {}),
        );
        assert!(
            answered(request).expect("answered").is_err(),
            "{from} of {origin} was served"
        );
    }
    assert!(background_asks().is_empty(), "nobody was asked");
    login("");
    call(
        23,
        "ask_background",
        psio::to_pssz(&args::ask_background {}),
    );
    assert!(answered(23).expect("answered").is_err());
    assert!(background_asks().is_empty(), "nobody was asked");
}

/// ANOTHER ACCOUNT SIGNS IN WHILE THE PLUGIN WAITS. Bob signs in at the
/// same client at each place a start waits for its client; what was asked
/// for alice is then answered. The faults this catches: bob's page saying
/// alice's switch or alice's refusal; a start asked about, or sent, in
/// bob's session for alice's withdrawal; the person asked in bob's session
/// answered as alice's question; what is kept for bob dropped when
/// something of alice's ends late (his wake would be asked for a second
/// time).
#[test]
fn another_account_signs_in_at_each_wait_and_nothing_of_the_start_goes_on() {
    /// Bob signs in: his rows are read, his own wake and switch are asked
    /// for (and the switch is off for him). Returns his wake.
    fn bob(page: &Page) -> (u64, u64) {
        login("bob");
        let asked = serve_with(&node_of(false, vec![waiting(HERS, DUE)]));
        assert!(
            asked.iter().any(|q| q.contains(r#"mine(owner: "bob")"#)),
            "{asked:?}"
        );
        let his = wake();
        assert_eq!(his.1, DUE + 60 + MARGIN, "bob's own time");
        assert_eq!(switch(false), 1, "bob's own switch");
        let said = page.said().expect("bob's answer");
        assert_eq!(said["user"], json!("bob"), "{said}");
        his
    }
    /// What bob's page says of the start: nothing of alice's. And what
    /// is kept for him stands: another query of his, opened now, is
    /// answered the same with nothing asked for again (the caller looks).
    fn his(page: &Page, what: &str) {
        let mut answers: Vec<Value> = page.said().into_iter().collect();
        let again = open(9, page.mine.request("{}"));
        // (His rows are read as a query opens, where the bridge's events
        // are not followed.)
        serve_with(&node_of(false, vec![waiting(HERS, DUE)]));
        let item = items(again).pop().expect("his own, answered");
        answers.push(page.mine.read(&item.answer)["data"].clone());
        for said in answers {
            assert_eq!(said["user"], json!("bob"), "{what}: {said}");
            assert_eq!(said["mine"]["background"], json!(false), "{what}: {said}");
            assert_eq!(said["mine"]["startSaid"], json!(""), "{what}: {said}");
            assert_eq!(said["mine"]["startable"], json!(false), "{what}: {said}");
        }
    }

    // 1. While her switch is asked for (as the wake is asked for).
    let page = opened(DUE - 100, false);
    let hers = take("background");
    assert_eq!(hers.len(), 1);
    wakes();
    bob(&page);
    reply(hers[0].request, OK, psio::to_pssz(&true));
    his(&page, "her switch, answered late");
    nothing_more("her switch, answered late");

    // 2. While her wake is waited for.
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    bob(&page);
    woke(wake_request, at);
    his(&page, "her wake");
    nothing_more("her wake");

    // 3. While the switch is asked for again, when her wake came.
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    woke(wake_request, at);
    let asked = take("background");
    assert_eq!(asked.len(), 1);
    bob(&page);
    reply(asked[0].request, OK, psio::to_pssz(&true));
    his(&page, "her switch at the wake");
    nothing_more("her switch at the wake");

    // 4. While her start is on its way.
    let page = opened(DUE - 100, false);
    let (wake_request, at) = wake();
    switch(true);
    woke(wake_request, at);
    switch(true);
    let sent = sent_under();
    assert_eq!(sent.len(), 1);
    bob(&page);
    refused(
        sent[0].0,
        "host: no page asked for this transaction: it needs fuel",
    );
    his(&page, "her start, refused late");
    nothing_more("her start, refused late");

    // 5. While the person is asked.
    let page = opened(DUE - 100, false);
    wakes();
    switch(false);
    call(
        20,
        "ask_background",
        psio::to_pssz(&args::ask_background {}),
    );
    let asks = background_asks();
    assert_eq!(asks.len(), 1);
    bob(&page);
    reply(asks[0].0, OK, psio::to_pssz(&true));
    assert_eq!(
        answered(20).expect("answered"),
        Err("another account signed in meanwhile".to_string())
    );
    his(&page, "her question, answered late");
    nothing_more("her question, answered late");
}

/// SHE IS AWAY WHEN THE CLIENT ANSWERS, AND BACK BEFORE ANYBODY ELSE USED
/// THE APP. Nobody is signed in when her wake comes, or when her start is
/// answered: nothing of hers is acted on then. When she signs in again her
/// time is asked for anew, and when it comes the batch is started and the
/// press is hers: what was kept of the wait that was cut short (a wake
/// asked for, a start on its way) is not kept against her.
///
/// The faults this catches: no wake asked for when she is back, or a start
/// taken to be on its way for ever: the press is never offered and nothing
/// is started until the app is loaded anew.
#[test]
fn she_is_away_when_the_client_answers_and_her_time_is_asked_for_anew_when_she_is_back() {
    /// She signs in again: her rows are read, her time (which has come) is
    /// asked for anew, and when it comes the batch is started.
    fn back(page: &Page, what: &str) {
        login("alice");
        serve_with(&node_of(false, vec![waiting(HERS, DUE)]));
        let (again, at) = wake();
        assert_eq!(at, DUE + MARGIN, "{what}: her time is asked for anew");
        switch(true);
        woke(again, at);
        assert_eq!(switch(true), 1, "{what}: the switch is asked for");
        let sent = sent_under();
        assert_eq!(sent.len(), 1, "{what}: one start: {sent:?}");
        applied(sent[0].0);
        assert_eq!(
            page.start(),
            Some((true, true, String::new())),
            "{what}: the press is hers"
        );
        nothing_more(what);
    }

    // 1. While her wake is waited for. (The bridge's events are followed,
    // here and below: nothing is read after a start.)
    let page = opened(DUE - 100, false);
    block(page.subscription, 40, vec![]);
    let (wake_request, at) = wake();
    switch(true);
    login("");
    woke(wake_request, at);
    nothing_more("her wake, with nobody signed in");
    back(&page, "after her wake came with nobody signed in");

    // 2. While her start is on its way.
    let page = opened(DUE - 100, false);
    block(page.subscription, 40, vec![]);
    let (wake_request, at) = wake();
    switch(true);
    woke(wake_request, at);
    switch(true);
    let sent = sent_under();
    assert_eq!(sent.len(), 1);
    login("");
    refused(
        sent[0].0,
        "host: no page asked for this transaction: it needs fuel",
    );
    nothing_more("her start, answered with nobody signed in");
    back(&page, "after her start was answered with nobody signed in");
}
