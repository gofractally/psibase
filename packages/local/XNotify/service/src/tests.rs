//! x-notify on a simulated node, asked over HTTP as the dock asks it and
//! handed marked events as the node hands them.
//!
//! A simulated node opens no socket, so no wake-up leaves it: the node is
//! a test node, and its wake-ups are written down and answered as a push
//! service that says what the test chose (`POST /test`). What is written
//! down is the request a real node would send, checked here as a push
//! service checks it. The service's clock is the wall's, moved ahead
//! through the same door: `set_up` moves it to the one time of day every
//! case begins at (`BEGINS_MS`), and a case moves it on from there.
//!
//! A simulated node fires no timer either, and x-notify sends a wake-up
//! in a timer's call only: the tests make the calls the node's timer
//! would (`look_once`, `ask_once`, or the timer service's own `runOne`).
//! The test's door looks at the devices too, as a timer's call does, so a
//! test that moves the clock sees what the move brings.
#![allow(non_snake_case)]

use crate::Wrapper;
use psibase::*;
use serde_json::{json, Value};
use xnotify_wire as wire;

const AT: &str = "x-notify.psibase.io";
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
/// Apps as every app of today is: each has a server that answers HTTP
/// for it, and the server has no `noticeFor`.
const WALLET: AccountNumber = account!("tokens");
const CHAT: AccountNumber = account!("accounts");
const FCM: &str = "https://fcm.googleapis.com/fcm/send/";

fn ask(
    chain: &Chain,
    method: &str,
    target: &str,
    body: Option<Value>,
    headers: &[(&str, String)],
) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: AT.into(),
            method: method.into(),
            target: target.to_string().into(),
            contentType: if body.is_some() {
                "application/json"
            } else {
                ""
            }
            .into(),
            headers: headers
                .iter()
                .map(|(name, value)| HttpHeader::new(name, value))
                .collect(),
            body: body
                .map_or(Vec::new(), |body| body.to_string().into_bytes())
                .into(),
        })
        .unwrap()
}

fn json_of(reply: &HttpReply) -> Value {
    serde_json::from_slice(&reply.body)
        .unwrap_or_else(|_| panic!("{} {}", reply.status, String::from_utf8_lossy(&reply.body)))
}

/// The answer of a door that is expected to say yes.
fn ok(reply: HttpReply) -> Value {
    assert_eq!(
        reply.status,
        200,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    json_of(&reply)
}

/// The word of a refusal.
fn refusal(reply: &HttpReply, status: u16) -> String {
    assert_eq!(
        reply.status,
        status,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    json_of(reply)["state"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn header(reply: &HttpReply, name: &str) -> Option<String> {
    reply
        .headers
        .iter()
        .find(|h| h.matches(name))
        .map(|h| h.value.to_str().unwrap().to_string())
}

fn bearer(token: &str) -> (&'static str, String) {
    ("Authorization", format!("Bearer {token}"))
}

fn as_device(id: &str, secret: &[u8; 32]) -> (&'static str, String) {
    (
        "Authorization",
        format!("Device {id}.{}", wire::b64::encode(secret)),
    )
}

fn operator(chain: &Chain, method: &str, target: &str, body: Option<Value>) -> Value {
    ok(ask(chain, method, target, body, &[]))
}

/// What the test node did not send, and what it holds.
fn test(chain: &Chain) -> Value {
    operator(chain, "GET", "/test", None)
}

fn sent(chain: &Chain) -> Vec<Value> {
    test(chain)["sent"].as_array().unwrap().clone()
}

fn figures(chain: &Chain) -> Value {
    operator(chain, "GET", "/figures", None)["days"]
        .as_array()
        .unwrap()
        .last()
        .cloned()
        .unwrap_or_else(|| json!({}))
}

/// The service's clock, milliseconds.
fn now(chain: &Chain) -> u64 {
    test(chain)["now"].as_u64().unwrap()
}

/// THE TIME OF DAY EVERY CASE BEGINS AT by the service's clock,
/// milliseconds after midnight UTC: 0, the first of a day. The service's
/// clock is the wall's, and the service counts by the clock's minute,
/// hour and day (a push service's minute, an app's hour and day for an
/// account, the day's figures). Begun at whatever time a run happened to
/// start, a case that counts, lets time pass and reads was red when a
/// day or an hour ended in between (issue 3078: run at 23:35 UTC, the
/// case that walks an hour found 4 of its 11 tries in the last day's
/// figures). Begun here, a case has a whole minute, hour and day before
/// the first end of each, and where the ends fall after that is its own
/// moves. THE WALL'S CLOCK STILL RUNS UNDERNEATH: the seconds a case
/// takes to run are added to its moves (the cases are as green begun 30
/// and 55 seconds into the day).
const BEGINS_MS: u64 = 0;

thread_local! {
    /// How far ahead of the wall's clock `set_up` put the service's clock
    /// for the case that runs: what `later` and `moved` move it on from.
    /// (The cases of a run are one after the other, and each has its own
    /// `set_up`.)
    static BEGUN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Puts the service's clock at the next `BEGINS_MS` of a day (ahead
/// only: the door moves the clock no other way), with no look.
fn begin(chain: &Chain) {
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let of_day = u64::try_from(wall % u128::from(wire::DAY_MS)).unwrap();
    let by = (wire::DAY_MS + BEGINS_MS - of_day) % wire::DAY_MS;
    BEGUN.with(|begun| begun.set(by));
    operator(
        chain,
        "POST",
        "/test",
        Some(json!({ "skewMs": by, "look": false })),
    );
}

/// What the test's door is told for a clock `skew` ahead of where the
/// case began.
fn ahead(skew: u64) -> u64 {
    BEGUN.with(|begun| begun.get()) + skew
}

/// Moves the service's clock `ms` further ahead than it is.
fn later(chain: &Chain, skew: &mut u64, ms: u64) {
    *skew += ms;
    operator(
        chain,
        "POST",
        "/test",
        Some(json!({ "skewMs": ahead(*skew) })),
    );
}

struct People {
    alice: String,
    bob: String,
}

/// A chain with x-notify installed by an administrator who signed in (the
/// node's vault is made and open), the service's clock at the time of day
/// every case begins at (before the service is asked anything else: no
/// row of it is written at another time), two people signed in, and the
/// node's wake-ups answered `201`.
fn set_up(chain: &mut Chain) -> People {
    chain.unlock_vault();
    chain.install_local(&["XNotify"]);
    begin(chain);
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    chain.start_block_at(BlockTime::from_ticks(u32::try_from(wall).unwrap()));
    for who in [ALICE, BOB] {
        chain.new_account(who).unwrap();
    }
    chain.start_block();
    let people = People {
        alice: chain.login(ALICE, Wrapper::SERVICE).unwrap(),
        bob: chain.login(BOB, Wrapper::SERVICE).unwrap(),
    };
    operator(chain, "POST", "/test", Some(json!({ "status": 201 })));
    people
}

fn register(
    chain: &Chain,
    token: &str,
    endpoint: &str,
    secret: &[u8; 32],
    app: AccountNumber,
) -> String {
    let answer = ok(ask(
        chain,
        "POST",
        "/devices",
        Some(json!({
            "endpoint": endpoint,
            "secret": wire::b64::encode(secret),
            "name": "Chrome on a Mac",
            "app": app.to_string(),
        })),
        &[bearer(token)],
    ));
    answer["device"].as_str().unwrap().to_string()
}

fn turn_on(chain: &Chain, token: &str, device: &str, app: AccountNumber, on: bool) {
    ok(ask(
        chain,
        "POST",
        &format!("/devices/{device}/apps"),
        Some(json!({ "app": app.to_string(), "on": on })),
        &[bearer(token)],
    ));
}

/// An event's type as a socket carries it: the UI kind's bit, the notify
/// mark with its how-soon step, and the event's own number.
fn kind(step: u8, number: u64) -> u64 {
    UI_EVENT_KIND_BIT | ui_event_mark(step) | number
}

fn event(app: AccountNumber, step: u8, readers: &[AccountNumber], data: &[u8]) -> MarkedEvent {
    MarkedEvent {
        service: app,
        r#type: kind(step, 8),
        readers: readers.to_vec(),
        data: data.to_vec(),
    }
}

fn id_of(block: u32, event: &MarkedEvent) -> String {
    wire::id_text(&wire::notice_id(&wire::NoticeKey {
        block,
        service: event.service.value,
        r#type: event.r#type,
        data: event.data.clone(),
    }))
}

/// Hands a block's marked events over as the node does: with no sender.
fn hand_as(
    chain: &Chain,
    sender: AccountNumber,
    number: u32,
    at_ms: u64,
    events: Vec<MarkedEvent>,
) -> TransactionTrace {
    let block = MarkedBlock {
        block: number,
        id: Checksum256::from([number as u8; 32]),
        time: i64::try_from(at_ms).unwrap() * 1000,
        events,
    };
    chain.run_action(
        RunMode::RPC,
        false,
        Action {
            sender,
            service: Wrapper::SERVICE,
            method: method!("marked"),
            rawData: psio::to_pssz(&(block,)).into(),
        },
    )
}

/// One call of the timer that asks apps how what waits reads.
fn ask_once(chain: &Chain) -> TransactionTrace {
    chain.run_action(
        RunMode::RPC,
        false,
        Action {
            sender: account!("x-timer"),
            service: Wrapper::SERVICE,
            method: method!("onAsk"),
            rawData: psio::to_pssz(&(0u64,)).into(),
        },
    )
}

/// ONE TURN OF THE NODE'S TIMER SERVICE, as the node runs it: the first
/// timer that is due, if one is, is called by the timer service itself.
/// (So a callback that sets a timer dies here as it does on a node: the
/// timer service is not entered again while it runs one.)
fn timer_turn(chain: &Chain) -> TransactionTrace {
    chain.run_action(
        RunMode::RPC,
        false,
        Action {
            sender: AccountNumber::new(0),
            service: account!("x-timer"),
            method: method!("runOne"),
            rawData: psio::to_pssz(&()).into(),
        },
    )
}

fn asking(chain: &Chain) -> bool {
    test(chain)["notices"]
        .as_array()
        .unwrap()
        .iter()
        .any(|notice| notice["askBy"].as_u64() != Some(0))
}

/// WHAT THE NODE'S TIMER DOES AT ONCE AFTER A BLOCK'S EVENTS ARE HANDED
/// OVER (a simulated node fires no timer): an app a call is asked how
/// what waits reads, until nothing waits for an app's words. NO CALL
/// DIES: a test whose app's code dies makes the calls itself. Returns
/// how many calls it took.
fn ask_apps(chain: &Chain) -> usize {
    let mut calls = 0;
    while asking(chain) {
        assert!(calls < 20, "something still waits for an app's words");
        let turn = ask_once(chain);
        assert!(turn.error.is_none(), "{:?}", turn.error);
        calls += 1;
    }
    calls
}

/// A block's marked events handed over, AND WHAT THE NODE'S TIMER DOES
/// AT ONCE AFTER: the apps are asked, and the looks that the hand-over
/// arranged for now look at the devices that are due.
fn hand(chain: &Chain, number: u32, events: Vec<MarkedEvent>) {
    let trace = hand_as(chain, AccountNumber::new(0), number, now(chain), events);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    ask_apps(chain);
    looks_now(chain);
}

/// THE LOOKS THAT ARE ARRANGED FOR NOW, each made as the node's timer
/// makes it (a simulated node fires no timer): one, and as many as the
/// rows say (a device no push service has answered for yet is sent to
/// last and one a look, so each such device that is due has a look).
fn looks_now(chain: &Chain) {
    let state = test(chain);
    let at = state["now"].as_u64().unwrap();
    let arranged = state["looks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|look| look.as_u64().unwrap() <= at + 8)
        .count();
    for _ in 0..arranged.max(1) {
        let look = look_once(chain);
        assert!(look.error.is_none(), "{:?}", look.error);
    }
}

fn pending(chain: &Chain, device: &str, secret: &[u8; 32]) -> Value {
    ok(ask(
        chain,
        "POST",
        "/pending",
        Some(json!({})),
        &[as_device(device, secret)],
    ))
}

fn notices(answer: &Value) -> Vec<Value> {
    answer["notices"].as_array().unwrap().clone()
}

/// THE WAKE-UP AS A PUSH SERVICE CHECKS IT: the token's signature under
/// the key the request names, which is the node's; made out to this
/// service; not yet expired and for no longer than a day; with somebody
/// to write to. Returns the token's claims.
fn check_wake_up(chain: &Chain, sent: &Value, origin: &str) -> Value {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::{Signature, VerifyingKey};

    let authorization = sent["authorization"].as_str().unwrap();
    let rest = authorization.strip_prefix("vapid t=").unwrap();
    let (token, key) = rest.split_once(", k=").unwrap();
    let node = ok(ask(chain, "GET", "/key", None, &[]));
    assert_eq!(key, node["key"].as_str().unwrap());
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3);
    let head: Value = serde_json::from_slice(&wire::b64::decode(parts[0]).unwrap()).unwrap();
    assert_eq!(head, json!({ "typ": "JWT", "alg": "ES256" }));
    let key = VerifyingKey::from_sec1_bytes(&wire::b64::decode(key).unwrap()).unwrap();
    let signature = Signature::from_slice(&wire::b64::decode(parts[2]).unwrap()).unwrap();
    key.verify_prehash(
        &wire::sha256(format!("{}.{}", parts[0], parts[1]).as_bytes()),
        &signature,
    )
    .unwrap();
    let claims: Value = serde_json::from_slice(&wire::b64::decode(parts[1]).unwrap()).unwrap();
    assert_eq!(claims["aud"], origin);
    let seconds = now(chain) / 1000;
    let expires = claims["exp"].as_u64().unwrap();
    assert!(
        expires > seconds && expires <= seconds + 86_400,
        "{expires} at {seconds}"
    );
    assert!(
        wire::contact_allowed(claims["sub"].as_str().unwrap()),
        "{}",
        claims["sub"]
    );
    claims
}

// ---- the key ---------------------------------------------------------------

/// The key a browser subscribes with is the node's vault's, the same
/// after a lock and an unlock; a node whose vault is locked, or whose
/// operator has notifications off, gives none, in a word the dock acts on.
#[psibase::test_case(packages("Tokens"))]
fn the_key_is_the_vault_s_and_a_locked_or_off_node_gives_none(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let key = ok(ask(&chain, "GET", "/key", None, &[]))["key"]
        .as_str()
        .unwrap()
        .to_string();
    let point = wire::b64::decode(&key).unwrap();
    assert_eq!(point.len(), 65);
    assert_eq!(point[0], 4);
    p256::PublicKey::from_sec1_bytes(&point).unwrap();
    assert_eq!(
        ok(ask(&chain, "GET", "/key", None, &[]))["key"],
        key.as_str()
    );
    // No answer is kept by anybody.
    let reply = ask(&chain, "GET", "/key", None, &[]);
    assert_eq!(header(&reply, "cache-control").as_deref(), Some("no-store"));

    chain.lock_vault();
    assert_eq!(
        refusal(&ask(&chain, "GET", "/key", None, &[]), 503),
        "locked"
    );
    chain.unlock_vault();
    assert_eq!(
        ok(ask(&chain, "GET", "/key", None, &[]))["key"],
        key.as_str()
    );

    // Off: no key, no registration; on again: the same key.
    assert_eq!(
        operator(&chain, "POST", "/config", Some(json!({ "on": false })))["on"],
        false
    );
    assert_eq!(refusal(&ask(&chain, "GET", "/key", None, &[]), 503), "off");
    let body = json!({ "endpoint": format!("{FCM}a"), "secret": wire::b64::encode(&[1u8; 32]), "name": "x", "app": WALLET.to_string() });
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(body),
                &[bearer(&people.alice)]
            ),
            503
        ),
        "off"
    );
    assert_eq!(
        operator(&chain, "POST", "/config", Some(json!({ "on": true })))["on"],
        true
    );
    assert_eq!(
        ok(ask(&chain, "GET", "/key", None, &[]))["key"],
        key.as_str()
    );
    Ok(())
}

// ---- devices ---------------------------------------------------------------

/// Registering a browser takes the person's session, in the request
/// itself; an address that is not a push service's is refused; one
/// address is one account's; and the node hands marked events over
/// exactly while somebody has a device.
#[psibase::test_case(packages("Tokens"))]
fn a_person_registers_a_browser_and_one_address_is_one_account_s(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let good = |endpoint: &str| json!({ "endpoint": endpoint, "secret": wire::b64::encode(&secret), "name": "Chrome on a Mac", "app": WALLET.to_string() });
    assert_eq!(test(&chain)["outlet"], Value::Null);

    // Nobody: refused. A device's secret is not a person.
    let endpoint = format!("{FCM}alice-1");
    assert_eq!(
        refusal(
            &ask(&chain, "POST", "/devices", Some(good(&endpoint)), &[]),
            401
        ),
        "unknown"
    );
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(good(&endpoint)),
                &[bearer("not-a-token")]
            ),
            401
        ),
        "unknown"
    );
    assert_eq!(
        refusal(&ask(&chain, "GET", "/devices", None, &[]), 401),
        "unknown"
    );

    // Not a push address of a service this node knows.
    for refused in [
        "http://fcm.googleapis.com/fcm/send/a",
        "https://push.evil.example/a",
        "https://fcm.googleapis.com.evil.example/a",
        "https://user@fcm.googleapis.com/a",
        "fcm.googleapis.com/a",
        "https://127.0.0.1:9109/a",
        // A known service's name at another port than https has: nothing
        // of the service answers there.
        "https://fcm.googleapis.com:81/fcm/send/a",
        "https://fcm.googleapis.com:8443/fcm/send/a",
        "https://x.notify.windows.com:80/w/1",
    ] {
        assert_eq!(
            refusal(
                &ask(
                    &chain,
                    "POST",
                    "/devices",
                    Some(good(refused)),
                    &[bearer(&people.alice)]
                ),
                400
            ),
            "bad",
            "{refused}"
        );
    }
    let mut short = good(&endpoint);
    short["secret"] = json!(wire::b64::encode(&[1u8; 16]));
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(short),
                &[bearer(&people.alice)]
            ),
            400
        ),
        "bad"
    );
    let mut long = good(&endpoint);
    long["name"] = json!("n".repeat(41));
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(long),
                &[bearer(&people.alice)]
            ),
            400
        ),
        "bad"
    );
    let mut app = good(&endpoint);
    app["app"] = json!("Not An App");
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(app),
                &[bearer(&people.alice)]
            ),
            400
        ),
        "bad"
    );
    assert_eq!(test(&chain)["devices"].as_array().unwrap().len(), 0);

    // Registered: the app is on for it, and the node is asked to hand over.
    let device = register(&chain, &people.alice, &endpoint, &secret, WALLET);
    assert_eq!(device.len(), 16);
    assert_eq!(test(&chain)["outlet"], true);
    let listed = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    let listed = listed["devices"].as_array().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["device"], device.as_str());
    assert_eq!(listed[0]["name"], "Chrome on a Mac");
    assert_eq!(listed[0]["here"], false);
    assert_eq!(
        listed[0]["apps"],
        json!([{ "app": WALLET.to_string(), "on": true }])
    );
    // "This browser": the device named beside the session.
    let here = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[
            bearer(&people.alice),
            (
                "X-Device",
                format!("{device}.{}", wire::b64::encode(&secret)),
            ),
        ],
    ));
    assert_eq!(here["devices"][0]["here"], true);
    // Bob sees none of it, and cannot touch it.
    assert_eq!(
        ok(ask(&chain, "GET", "/devices", None, &[bearer(&people.bob)]))["devices"],
        json!([])
    );
    let reply = ask(
        &chain,
        "POST",
        &format!("/devices/{device}/name"),
        Some(json!({ "name": "mine now" })),
        &[bearer(&people.bob)],
    );
    assert_eq!(reply.status, 404);
    assert_eq!(
        ask(
            &chain,
            "DELETE",
            &format!("/devices/{device}"),
            None,
            &[bearer(&people.bob)]
        )
        .status,
        401
    );

    // The same browser again by the same person: the same device, a new
    // secret. HOWEVER ITS ADDRESS IS WRITTEN: the host in other case, the
    // port that https has anyway.
    let fresh = [2u8; 32];
    let written_otherwise = "https://FCM.GoogleAPIs.com:443/fcm/send/alice-1";
    for same in [endpoint.as_str(), written_otherwise] {
        assert_eq!(
            register(&chain, &people.alice, same, &fresh, WALLET),
            device,
            "{same}"
        );
    }
    let listed = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    assert_eq!(listed["devices"].as_array().unwrap().len(), 1);
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/pending",
                Some(json!({})),
                &[as_device(&device, &secret)]
            ),
            401
        ),
        "unknown"
    );
    assert_eq!(notices(&pending(&chain, &device, &fresh)).len(), 0);

    // A name, another app, an app muted here.
    ok(ask(
        &chain,
        "POST",
        &format!("/devices/{device}/name"),
        Some(json!({ "name": "Work laptop" })),
        &[bearer(&people.alice)],
    ));
    turn_on(&chain, &people.alice, &device, CHAT, true);
    turn_on(&chain, &people.alice, &device, WALLET, false);
    let listed = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    assert_eq!(listed["devices"][0]["name"], "Work laptop");
    let apps = listed["devices"][0]["apps"].as_array().unwrap();
    assert!(apps.contains(&json!({ "app": WALLET.to_string(), "on": false })));
    assert!(apps.contains(&json!({ "app": CHAT.to_string(), "on": true })));

    // ONE ADDRESS, ONE ACCOUNT: bob signs in on the same browser. Alice's
    // registration goes, with its secret: nothing of hers is answered to
    // his, and hers is told the device is gone.
    hand(&chain, 100, vec![event(CHAT, 4, &[ALICE], b"for alice")]);
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 1);
    let bobs = [3u8; 32];
    let other = register(&chain, &people.bob, written_otherwise, &bobs, WALLET);
    assert_ne!(other, device);
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 0);
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/pending",
                Some(json!({})),
                &[as_device(&device, &fresh)]
            ),
            410
        ),
        "gone"
    );
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/have",
                Some(json!({ "ids": [] })),
                &[as_device(&device, &fresh)]
            ),
            410
        ),
        "gone"
    );
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/opened",
                Some(json!({ "id": "x" })),
                &[as_device(&device, &fresh)]
            ),
            410
        ),
        "gone"
    );
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "DELETE",
                &format!("/devices/{device}"),
                None,
                &[as_device(&device, &fresh)]
            ),
            410
        ),
        "gone"
    );
    assert_eq!(
        ok(ask(
            &chain,
            "GET",
            "/devices",
            None,
            &[bearer(&people.alice)]
        ))["devices"],
        json!([])
    );
    assert_eq!(notices(&pending(&chain, &other, &bobs)).len(), 0);
    // (The secret of one device opens no other.)
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/pending",
                Some(json!({})),
                &[as_device(&other, &fresh)]
            ),
            401
        ),
        "unknown"
    );

    // As many devices as an account may have, and no more.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "devices": 2 } })),
    );
    let second = register(&chain, &people.bob, &format!("{FCM}bob-2"), &bobs, WALLET);
    let full = ask(
        &chain,
        "POST",
        "/devices",
        Some(good(&format!("{FCM}bob-3"))),
        &[bearer(&people.bob)],
    );
    assert_eq!(refusal(&full, 409), "full");

    // Removed by the person; removed by the device itself, with no session.
    ok(ask(
        &chain,
        "DELETE",
        &format!("/devices/{second}"),
        None,
        &[bearer(&people.bob)],
    ));
    assert_eq!(test(&chain)["outlet"], true);
    ok(ask(
        &chain,
        "DELETE",
        &format!("/devices/{other}"),
        None,
        &[as_device(&other, &bobs)],
    ));
    assert_eq!(
        ok(ask(&chain, "GET", "/devices", None, &[bearer(&people.bob)]))["devices"],
        json!([])
    );
    // Nobody has a device: the node hands nothing over any more.
    assert_eq!(test(&chain)["outlet"], Value::Null);
    Ok(())
}

// ---- a notice --------------------------------------------------------------

/// The whole path while nothing is open: the node hands a block's marked
/// events over, the reader's device is woken with a request that has no
/// content and verifies as the node's, and the device is given the
/// notice once.
#[psibase::test_case(packages("Tokens"))]
fn a_marked_event_wakes_the_reader_s_device_and_the_device_is_given_it_once(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );

    // Only the node hands events over.
    let trace = hand_as(
        &chain,
        ALICE,
        100,
        now(&chain),
        vec![event(WALLET, 0, &[ALICE], b"forged")],
    );
    assert!(
        format!("{:?}", trace.error).contains("Only the node hands marked events to x-notify"),
        "{:?}",
        trace.error
    );
    assert_eq!(sent(&chain).len(), 0);
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 0);

    // A transfer to alice and bob, marked "now". Bob has no device.
    let transfer = event(WALLET, 0, &[ALICE, BOB, ALICE], b"transfer 7");
    hand(&chain, 101, vec![transfer.clone()]);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 1);
    assert_eq!(wakes[0]["device"], device.as_str());
    assert_eq!(wakes[0]["host"], "fcm.googleapis.com");
    assert_eq!(wakes[0]["target"], "/fcm/send/alice-1");
    assert_eq!(wakes[0]["secure"], true);
    assert_eq!(wakes[0]["ttl"], "86400");
    assert_eq!(wakes[0]["urgency"], "high");
    // (The operator named nobody to write to: the network's own address.)
    let claims = check_wake_up(&chain, &wakes[0], "https://fcm.googleapis.com");
    assert_eq!(claims["sub"], "https://psibase.io");

    // The device asks what is waiting, with its secret, and is given it:
    // the app has no words for it here, so the notice names the app.
    let answer = pending(&chain, &device, &secret);
    let given = notices(&answer);
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], id_of(101, &transfer).as_str());
    assert_eq!(given[0]["app"], WALLET.to_string().as_str());
    assert_eq!(given[0]["title"], WALLET.to_string().as_str());
    assert_eq!(given[0]["text"], "New activity");
    assert_eq!(given[0]["path"], "");
    assert_eq!(given[0]["count"], 1);
    assert_eq!(answer["last"], given[0]);
    // Once: asked again, nothing waits, and the last one is there to show.
    let again = pending(&chain, &device, &secret);
    assert_eq!(notices(&again).len(), 0);
    assert_eq!(again["last"], given[0]);
    assert_eq!(sent(&chain).len(), 1);

    // An app the device has not on, a reader with no device, an app
    // muted here: nothing is kept and nobody is woken.
    hand(
        &chain,
        102,
        vec![
            event(CHAT, 0, &[ALICE], b"hello"),
            event(WALLET, 0, &[BOB], b"to bob"),
        ],
    );
    turn_on(&chain, &people.alice, &device, WALLET, false);
    hand(&chain, 103, vec![event(WALLET, 0, &[ALICE], b"muted")]);
    assert_eq!(sent(&chain).len(), 1);
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 0);
    turn_on(&chain, &people.alice, &device, WALLET, true);

    // An app the operator blocked; a block that is too old to tell.
    operator(
        &chain,
        "POST",
        "/apps",
        Some(json!({ "app": WALLET.to_string(), "blocked": true })),
    );
    hand(&chain, 104, vec![event(WALLET, 0, &[ALICE], b"blocked")]);
    operator(
        &chain,
        "POST",
        "/apps",
        Some(json!({ "app": WALLET.to_string(), "blocked": false })),
    );
    let old = now(&chain) - 3_601_000;
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        105,
        old,
        vec![event(WALLET, 0, &[ALICE], b"old")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert_eq!(sent(&chain).len(), 1);
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 0);

    let day = figures(&chain);
    assert_eq!(day["blocks"], 5);
    assert_eq!(day["events"], 6);
    assert_eq!(day["kept"], 1);
    assert_eq!(day["blocked"], 1);
    assert_eq!(day["stale"], 1);
    assert_eq!(day["wakes"], 1);
    assert_eq!(day["delivered"], 1);
    assert_eq!(day["given"], 1);
    // What the app used for the account, in its own place.
    let usage = operator(&chain, "GET", "/usage?account=alice", None);
    assert_eq!(usage["devices"], 1);
    assert_eq!(usage["apps"][0]["app"], WALLET.to_string().as_str());
    assert_eq!(usage["apps"][0]["sent"], 1);
    assert_eq!(usage["apps"][0]["given"], 1);
    assert_eq!(usage["apps"][0]["opened"], 0);
    Ok(())
}

/// What can wait waits, and goes with whatever goes sooner: one wake-up
/// for everything a device has.
#[psibase::test_case(packages("Tokens"))]
fn what_can_wait_goes_together_in_one_wake_up(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    turn_on(&chain, &people.alice, &device, CHAT, true);
    let mut skew = 0;

    // "Within a minute": nobody is woken yet.
    let settled = event(WALLET, 4, &[ALICE], b"trade settled");
    let before = now(&chain);
    hand(&chain, 100, vec![settled.clone()]);
    assert_eq!(sent(&chain).len(), 0);
    let state = test(&chain);
    let due = state["notices"][0]["due"].as_u64().unwrap();
    assert!(
        due >= before + 60_000 && due <= before + 70_000,
        "{due} after {before}"
    );
    assert_eq!(state["devices"][0]["look"], due);
    // Half a minute on, still nobody.
    later(&chain, &mut skew, 30_000);
    assert_eq!(sent(&chain).len(), 0);
    // A message marked "now" for the same device: one wake-up, and both
    // are given.
    let message = event(CHAT, 0, &[ALICE], b"hello");
    hand(&chain, 101, vec![message.clone()]);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 1);
    assert_eq!(wakes[0]["urgency"], "high");
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 2);
    assert_eq!(given[0]["id"], id_of(100, &settled).as_str());
    assert_eq!(given[1]["id"], id_of(101, &message).as_str());
    // The minute passes: there is nothing left to wake it for.
    later(&chain, &mut skew, 60_000);
    assert_eq!(sent(&chain).len(), 1);

    // By itself, what can wait a minute goes when the minute is up, and
    // not as urgent.
    hand(
        &chain,
        102,
        vec![event(WALLET, 4, &[ALICE], b"another trade")],
    );
    assert_eq!(sent(&chain).len(), 1);
    later(&chain, &mut skew, 61_000);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 2);
    assert_eq!(wakes[1]["urgency"], "normal");
    check_wake_up(&chain, &wakes[1], "https://fcm.googleapis.com");

    // What never goes by itself wakes nobody, however long; it goes
    // along with the next thing.
    hand(&chain, 103, vec![event(WALLET, 15, &[ALICE], b"fyi")]);
    later(&chain, &mut skew, 3_600_000);
    assert_eq!(sent(&chain).len(), 2);
    hand(&chain, 104, vec![event(CHAT, 0, &[ALICE], b"hello again")]);
    assert_eq!(sent(&chain).len(), 3);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 3);

    // What waited a day is told no more.
    hand(&chain, 105, vec![event(WALLET, 15, &[ALICE], b"old news")]);
    later(&chain, &mut skew, 86_401_000);
    let fresh = event(CHAT, 0, &[ALICE], b"fresh");
    hand(&chain, 106, vec![fresh.clone()]);
    assert_eq!(sent(&chain).len(), 4);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], id_of(106, &fresh).as_str());
    Ok(())
}

/// Three notices of an app are shown one by one; after that the app has
/// one notice that counts, until the person opens it.
#[psibase::test_case(packages("Tokens"))]
fn after_three_an_app_has_one_notice_that_counts_until_it_is_opened(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let events: Vec<MarkedEvent> = (0..5u8)
        .map(|n| event(WALLET, 2, &[ALICE], &[b'e', n]))
        .collect();
    hand(&chain, 100, events.clone());
    let answer = pending(&chain, &device, &secret);
    let given = notices(&answer);
    assert_eq!(given.len(), 4);
    for (n, one) in given.iter().take(3).enumerate() {
        assert_eq!(one["id"], id_of(100, &events[n]).as_str());
        assert_eq!(one["count"], 1);
    }
    let counting = &given[3];
    assert_eq!(counting["id"], format!("count.{WALLET}").as_str());
    assert_eq!(counting["app"], WALLET.to_string().as_str());
    assert_eq!(counting["count"], 2);
    assert_eq!(counting["text"], "2 new");
    assert_eq!(answer["last"], *counting);

    // More of it: the number grows, and nothing is shown one by one.
    hand(&chain, 101, vec![event(WALLET, 0, &[ALICE], b"sixth")]);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], format!("count.{WALLET}").as_str());
    assert_eq!(given[0]["count"], 3);

    // The person presses the counting notice: one by one again.
    ok(ask(
        &chain,
        "POST",
        "/opened",
        Some(json!({ "id": format!("count.{WALLET}") })),
        &[as_device(&device, &secret)],
    ));
    let seventh = event(WALLET, 0, &[ALICE], b"seventh");
    hand(&chain, 102, vec![seventh.clone()]);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], id_of(102, &seventh).as_str());
    // Pressing that one is counted too.
    ok(ask(
        &chain,
        "POST",
        "/opened",
        Some(json!({ "id": id_of(102, &seventh) })),
        &[as_device(&device, &secret)],
    ));
    let usage = operator(&chain, "GET", "/usage?account=alice", None);
    assert_eq!(usage["apps"][0]["opened"], 2);
    assert_eq!(usage["apps"][0]["unopened"], 0);
    assert_eq!(figures(&chain)["opened"], 2);
    assert_eq!(figures(&chain)["counted"], 3);
    Ok(())
}

// ---- the limits ------------------------------------------------------------

/// A device is woken ten times at once and then once in three minutes;
/// an app has "now" five times an hour for an account, and past that its
/// "now" waits five minutes as the rest.
#[psibase::test_case(packages("Tokens"))]
fn a_device_s_ten_at_once_and_an_app_s_five_now_an_hour(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    turn_on(&chain, &people.alice, &device, CHAT, true);
    let mut skew = 0;

    // Five "now" of one app: five wake-ups.
    for n in 0..5u8 {
        hand(
            &chain,
            100 + u32::from(n),
            vec![event(WALLET, 0, &[ALICE], &[n])],
        );
    }
    assert_eq!(sent(&chain).len(), 5);
    // The sixth is not "now" any more: it is due in five minutes.
    let before = now(&chain);
    hand(&chain, 105, vec![event(WALLET, 0, &[ALICE], b"sixth")]);
    assert_eq!(sent(&chain).len(), 5);
    let state = test(&chain);
    let waiting: Vec<&Value> = state["notices"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|notice| notice["woken"] == false)
        .collect();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["now"], false);
    let due = waiting[0]["due"].as_u64().unwrap();
    assert!(
        due >= before + 300_000 && due <= before + 310_000,
        "{due} after {before}"
    );
    later(&chain, &mut skew, 301_000);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 6);
    assert_eq!(wakes[5]["urgency"], "normal");

    // Another app's "now" is its own: four more, and the device has had
    // its ten. (Five minutes gave it one back: eleven.)
    for n in 0..5u8 {
        hand(
            &chain,
            110 + u32::from(n),
            vec![event(CHAT, 0, &[ALICE], &[n])],
        );
    }
    assert_eq!(sent(&chain).len(), 11);
    assert_eq!(test(&chain)["devices"][0]["tokens"], 0);
    // The next waits for the device's turn: three minutes from the last
    // one it got back.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "nowHour": 100, "nowDay": 100 } })),
    );
    hand(&chain, 120, vec![event(CHAT, 0, &[ALICE], b"waits")]);
    assert_eq!(sent(&chain).len(), 11);
    let look = test(&chain)["devices"][0]["look"].as_u64().unwrap();
    let at = now(&chain);
    assert!(look > at && look <= at + 180_000, "{look} at {at}");
    later(&chain, &mut skew, look - at + 1_000);
    assert_eq!(sent(&chain).len(), 12);
    Ok(())
}

/// An app that used its hour for an account wakes nobody until the
/// person opens it; an app whose notices nobody opens goes quiet: one
/// wake-up a day, but for "now".
#[psibase::test_case(packages("Tokens"))]
fn an_app_s_hour_and_an_app_nobody_opens(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    turn_on(&chain, &people.alice, &device, CHAT, true);
    let mut skew = 0;
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "appHour": 2, "quietAfter": 100 } })),
    );

    // Two wake-ups in the hour; the third is held.
    for n in 0..3u8 {
        hand(
            &chain,
            100 + u32::from(n),
            vec![event(WALLET, 1, &[ALICE], &[n])],
        );
        later(&chain, &mut skew, 6_000);
    }
    assert_eq!(sent(&chain).len(), 2);
    assert_eq!(
        operator(&chain, "GET", "/usage?account=alice", None)["apps"][0]["held"],
        true
    );
    // Held is not lost: another app's wake-up takes it along,
    hand(&chain, 103, vec![event(CHAT, 1, &[ALICE], b"hello")]);
    later(&chain, &mut skew, 6_000);
    assert_eq!(sent(&chain).len(), 3);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 4);
    // and nothing more is sent for it, an hour later either,
    hand(&chain, 104, vec![event(WALLET, 1, &[ALICE], b"held")]);
    later(&chain, &mut skew, 3_700_000);
    assert_eq!(sent(&chain).len(), 3);
    // until the person opens the app: what waited goes.
    ok(ask(
        &chain,
        "POST",
        "/opened",
        Some(json!({ "id": given[0]["id"] })),
        &[as_device(&device, &secret)],
    ));
    // (Nothing is sent in the device's request: the look after it sends.)
    assert_eq!(sent(&chain).len(), 3);
    look_once(&chain);
    assert_eq!(sent(&chain).len(), 4);
    assert_eq!(
        operator(&chain, "GET", "/usage?account=alice", None)["apps"][0]["held"],
        false
    );
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);

    // Quiet after two that nobody opened.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "appHour": 100, "quietAfter": 2 } })),
    );
    // (Chat's one notice so far is opened: by its id. Chat has no
    // counting notice here, and its name alone opens nothing.)
    let chats = given
        .iter()
        .find(|one| one["app"] == CHAT.to_string().as_str())
        .unwrap();
    for (id, opened) in [
        (json!(format!("count.{CHAT}")), 1),
        (chats["id"].clone(), 2),
    ] {
        ok(ask(
            &chain,
            "POST",
            "/opened",
            Some(json!({ "id": id })),
            &[as_device(&device, &secret)],
        ));
        assert_eq!(figures(&chain)["opened"], opened, "{id}");
    }
    for n in 0..2u8 {
        hand(
            &chain,
            110 + u32::from(n),
            vec![event(CHAT, 1, &[ALICE], &[n])],
        );
        later(&chain, &mut skew, 6_000);
        pending(&chain, &device, &secret);
    }
    let base = sent(&chain).len();
    // Its one wake-up of the day,
    hand(&chain, 112, vec![event(CHAT, 1, &[ALICE], b"third")]);
    later(&chain, &mut skew, 6_000);
    assert_eq!(sent(&chain).len(), base + 1);
    // and no second,
    hand(&chain, 113, vec![event(CHAT, 1, &[ALICE], b"fourth")]);
    later(&chain, &mut skew, 6_000);
    assert_eq!(sent(&chain).len(), base + 1);
    // but for what is marked "now".
    hand(&chain, 114, vec![event(CHAT, 0, &[ALICE], b"now")]);
    assert_eq!(sent(&chain).len(), base + 2);
    Ok(())
}

/// A device nobody has seen for two weeks is sent only what is "now".
#[psibase::test_case(packages("Tokens"))]
fn a_device_not_seen_for_two_weeks_is_sent_only_now(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let mut skew = 0;
    later(&chain, &mut skew, 15 * 86_400_000);
    hand(&chain, 100, vec![event(WALLET, 1, &[ALICE], b"a trade")]);
    later(&chain, &mut skew, 6_000);
    assert_eq!(sent(&chain).len(), 0);
    hand(
        &chain,
        101,
        vec![event(WALLET, 0, &[ALICE], b"tokens left your account")],
    );
    assert_eq!(sent(&chain).len(), 1);
    // No days: the operator turned the rule off, and what can wait goes
    // to a device however long it was not seen. (0 is not "every device
    // is unseen".)
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "unseenDays": 0 } })),
    );
    later(&chain, &mut skew, 15 * 86_400_000);
    hand(&chain, 102, vec![event(WALLET, 1, &[ALICE], b"a trade")]);
    later(&chain, &mut skew, 6_000);
    assert_eq!(sent(&chain).len(), 2);
    Ok(())
}

// ---- "I have it" -----------------------------------------------------------

/// A device that showed an event itself is not woken for it, whether it
/// said so before the node handed the event over or after.
#[psibase::test_case(packages("Tokens"))]
fn a_device_that_has_it_is_not_woken_for_it(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let phone = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-phone"),
        &[2u8; 32],
        WALLET,
    );
    let mut skew = 0;

    // Said first (the dock has an event when its block is applied; the
    // node hands it over when the block is final): the laptop is not
    // woken, the phone is.
    let first = event(WALLET, 0, &[ALICE], b"first");
    ok(ask(
        &chain,
        "POST",
        "/have",
        Some(json!({ "ids": [id_of(100, &first)] })),
        &[as_device(&device, &secret)],
    ));
    hand(&chain, 100, vec![first.clone()]);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 1);
    assert_eq!(wakes[0]["device"], phone.as_str());
    assert_eq!(figures(&chain)["had"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 0);
    // (Said once, it is used up: the same bytes in another block are
    // another notice.)
    hand(&chain, 101, vec![first.clone()]);
    assert_eq!(sent(&chain).len(), 3);
    pending(&chain, &device, &secret);
    pending(&chain, &phone, &[2u8; 32]);

    // Said after, while the notice waits: it waits no longer. (The
    // device says it, with its secret; a person's session with the
    // device beside it says nothing here: no person is asked for.)
    let second = event(WALLET, 4, &[ALICE], b"second");
    hand(&chain, 102, vec![second.clone()]);
    let beside = ask(
        &chain,
        "POST",
        "/have",
        Some(json!({ "ids": [id_of(102, &second)] })),
        &[
            bearer(&people.alice),
            (
                "X-Device",
                format!("{device}.{}", wire::b64::encode(&secret)),
            ),
        ],
    );
    assert_eq!(refusal(&beside, 401), "unknown");
    ok(ask(
        &chain,
        "POST",
        "/have",
        Some(json!({ "ids": [id_of(102, &second)] })),
        &[as_device(&device, &secret)],
    ));
    later(&chain, &mut skew, 61_000);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 4);
    assert_eq!(wakes[3]["device"], phone.as_str());

    // What is not an id, too many, nobody, a wrong secret.
    let no =
        |body: Value, headers: &[(&str, String)]| ask(&chain, "POST", "/have", Some(body), headers);
    assert_eq!(
        refusal(
            &no(json!({ "ids": ["short"] }), &[as_device(&device, &secret)]),
            400
        ),
        "bad"
    );
    let many: Vec<String> = (0..65u8).map(|n| wire::id_text(&[n; 16])).collect();
    assert_eq!(
        refusal(
            &no(json!({ "ids": many }), &[as_device(&device, &secret)]),
            400
        ),
        "bad"
    );
    assert_eq!(refusal(&no(json!({ "ids": [] }), &[]), 401), "unknown");
    assert_eq!(
        refusal(&no(json!({ "ids": [] }), &[bearer(&people.alice)]), 401),
        "unknown"
    );
    assert_eq!(
        refusal(
            &no(json!({ "ids": [] }), &[as_device(&device, &[9u8; 32])]),
            401
        ),
        "unknown"
    );
    Ok(())
}

// ---- what a push service answers --------------------------------------------

/// A device the push service no longer knows is gone here too; a refusal
/// is obeyed for as long as the service says; a wake-up that keeps being
/// refused for what it is ends the device.
#[psibase::test_case(packages("Tokens"))]
fn a_push_service_s_answers_are_taken_in(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (More "now" in this hour than an app has by the design.)
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "nowHour": 100 } })),
    );

    // 410: gone.
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    operator(&chain, "POST", "/test", Some(json!({ "status": 410 })));
    hand(&chain, 100, vec![event(WALLET, 0, &[ALICE], b"one")]);
    assert_eq!(sent(&chain).len(), 1);
    assert_eq!(figures(&chain)["gone"], 1);
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/pending",
                Some(json!({})),
                &[as_device(&device, &secret)]
            ),
            410
        ),
        "gone"
    );
    assert_eq!(test(&chain)["outlet"], Value::Null);
    // (That address never took a wake-up: the account's next such
    // address is not tried for a minute.)
    later(&chain, &mut skew, 61_000);

    // 429 with a time: nothing more goes to that service until then, and
    // what waited goes after.
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-2"),
        &secret,
        WALLET,
    );
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "status": 429, "retryAfter": 120 })),
    );
    let before = now(&chain);
    hand(&chain, 101, vec![event(WALLET, 0, &[ALICE], b"two")]);
    assert_eq!(sent(&chain).len(), 2);
    assert_eq!(figures(&chain)["refused"], 1);
    let state = test(&chain);
    let look = state["devices"][0]["look"].as_u64().unwrap();
    assert!(
        look >= before + 120_000 && look <= before + 130_000,
        "{look} after {before}"
    );
    assert_eq!(state["notices"][0]["woken"], false);
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    later(&chain, &mut skew, 60_000);
    assert_eq!(sent(&chain).len(), 2);
    later(&chain, &mut skew, 61_000);
    assert_eq!(sent(&chain).len(), 3);
    assert_eq!(figures(&chain)["delivered"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);

    // Refused for what it is (400), twice where two is the operator's
    // number: the device is given up.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "tries": 2 } })),
    );
    operator(&chain, "POST", "/test", Some(json!({ "status": 400 })));
    hand(&chain, 102, vec![event(WALLET, 0, &[ALICE], b"three")]);
    assert_eq!(figures(&chain)["failed"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    hand(&chain, 103, vec![event(WALLET, 0, &[ALICE], b"four")]);
    hand(&chain, 104, vec![event(WALLET, 0, &[ALICE], b"five")]);
    assert_eq!(figures(&chain)["failed"], 3);
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/pending",
                Some(json!({})),
                &[as_device(&device, &secret)]
            ),
            410
        ),
        "gone"
    );

    // NOT TAKEN FROM THIS NODE (401, 403: the key that signed is not the
    // one the browser subscribed under, or the service does not accept
    // the node), FOR A DEVICE THAT TOOK WAKE-UPS BEFORE: not the device's
    // failure. However often, the device is not given up; what waited
    // waits again, its turn is given back, and it is left alone for ten
    // minutes. (For an address that never took one it is the
    // registrant's: `an_address_that_never_took_a_wake_up_and_is_refused_is_given_up`.)
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-4"),
        &secret,
        WALLET,
    );
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    hand(&chain, 109, vec![event(WALLET, 0, &[ALICE], b"taken")]);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    assert!(test(&chain)["devices"][0]["takenUnder"].is_u64());
    let denied = |chain: &Chain| figures(chain)["denied"].as_u64().unwrap();
    let denied_before = denied(&chain);
    let failed_before = figures(&chain)["failed"].as_u64().unwrap();
    // (The total of wake-ups charged to it: no hour's end changes that.)
    let usage = |chain: &Chain| {
        operator(chain, "GET", "/usage?account=alice", None)["apps"][0]["sent"].clone()
    };
    let used_before = usage(&chain);
    operator(&chain, "POST", "/test", Some(json!({ "status": 403 })));
    let at = now(&chain);
    hand(&chain, 110, vec![event(WALLET, 0, &[ALICE], b"denied")]);
    assert_eq!(denied(&chain), denied_before + 1);
    // (Nor the app's: its count for the account is as it was.)
    assert_eq!(usage(&chain), used_before);
    let state = test(&chain);
    let row = &state["devices"][0];
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(row["sending"], 0, "{row}");
    // (Its turn is given back: what the wake-up it took used is all.)
    assert_eq!(row["tokens"], 9, "{row}");
    let hold = row["hold"].as_u64().unwrap();
    assert!(hold >= at + 600_000 && hold <= at + 610_000, "{row}");
    assert_eq!(row["look"], hold, "{row}");
    assert_eq!(state["notices"][0]["woken"], false, "{state}");
    // Not before the ten minutes are over, whatever comes for it.
    let tried = sent(&chain).len();
    hand(&chain, 111, vec![event(WALLET, 0, &[ALICE], b"meanwhile")]);
    later(&chain, &mut skew, 599_000);
    assert_eq!(sent(&chain).len(), tried);
    assert_eq!(denied(&chain), denied_before + 1);
    // Then again; and not taken again, more often than a device is
    // tried before it is given up (twice): the device stays.
    operator(&chain, "POST", "/test", Some(json!({ "status": 401 })));
    later(&chain, &mut skew, 2_000);
    assert_eq!(denied(&chain), denied_before + 2);
    for n in 3..=4 {
        later(&chain, &mut skew, 601_000);
        assert_eq!(denied(&chain), denied_before + n);
    }
    assert_eq!(test(&chain)["devices"][0]["failed"], 0);
    assert_eq!(figures(&chain)["failed"].as_u64().unwrap(), failed_before);
    assert_eq!(usage(&chain), used_before);
    // Taken again: everything that waited goes with one wake-up.
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    let base = sent(&chain).len();
    later(&chain, &mut skew, 601_000);
    assert_eq!(sent(&chain).len(), base + 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 2);
    ok(ask(
        &chain,
        "DELETE",
        &format!("/devices/{device}"),
        None,
        &[as_device(&device, &secret)],
    ));

    // The vault locked when a wake-up is due: nothing is signed, nothing
    // is sent, and it goes when the vault is open again.
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-3"),
        &secret,
        WALLET,
    );
    let base = sent(&chain).len();
    // (The operator's doors answer nobody while it is locked: the time is
    // read first.)
    let at = now(&chain);
    chain.lock_vault();
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        105,
        at,
        vec![event(WALLET, 0, &[ALICE], b"six")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    // (The node's timer looks, while it is locked: more often than a
    // device is tried before it is given up.)
    for _ in 0..4 {
        let look = look_once(&chain);
        assert!(look.error.is_none(), "{:?}", look.error);
    }
    chain.unlock_vault();
    assert_eq!(sent(&chain).len(), base);
    assert!(figures(&chain)["locked"].as_u64().unwrap() >= 1);
    // That is the node's failure and not the device's.
    let state = test(&chain);
    assert_eq!(state["devices"][0]["failed"], 0, "{state}");
    later(&chain, &mut skew, 61_000);
    assert_eq!(sent(&chain).len(), base + 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    Ok(())
}

// ---- the operator, and pages -------------------------------------------------

/// The limits are the design's until the operator says otherwise, each
/// by its name; the operator's doors answer no page and nobody while the
/// node has no administrator; a page of an app or of another site reads
/// no answer of a person's.
#[psibase::test_case(packages("Tokens"))]
fn the_operator_s_settings_and_who_may_read_an_answer(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let config = operator(&chain, "GET", "/config", None);
    assert_eq!(config["on"], true);
    assert_eq!(config["locked"], false);
    assert_eq!(config["devices"], 0);
    assert_eq!(config["services"], json!(wire::SERVICES));
    let design = wire::Limits::default();
    for (name, number) in design.named() {
        assert_eq!(config["limits"][name], number, "{name}");
    }
    let key = ok(ask(&chain, "GET", "/key", None, &[]))["key"].clone();
    assert_eq!(config["key"], key);

    // A limit by its name; what is not a limit, or not a number it can be.
    let set = operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "appHour": 7 }, "contact": "mailto:ops@psinet.example" })),
    );
    assert_eq!(set["limits"]["appHour"], 7);
    assert_eq!(set["limits"]["appDay"], design.app_day);
    assert_eq!(set["contact"], "mailto:ops@psinet.example");
    for bad in [
        json!({ "limits": { "noSuchLimit": 1 } }),
        json!({ "limits": { "appShare": 0 } }),
        json!({ "limits": { "appHour": -1 } }),
        json!({ "limits": { "appHour": "7" } }),
        json!({ "contact": "ops@psinet.example" }),
        json!({ "services": ["https://fcm.googleapis.com"] }),
        json!({ "services": ["fcm.googleapis.com:443"] }),
    ] {
        let reply = ask(&chain, "POST", "/config", Some(bad.clone()), &[]);
        assert_eq!(refusal(&reply, 400), "bad", "{bad}");
    }
    assert_eq!(
        operator(&chain, "GET", "/config", None)["limits"]["appHour"],
        7
    );

    // The push services are the operator's list: with only its own, an
    // address at Google's is refused.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "services": ["push.psinet.example"] })),
    );
    let body = |endpoint: &str| json!({ "endpoint": endpoint, "secret": wire::b64::encode(&[1u8; 32]), "name": "x", "app": WALLET.to_string() });
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(body(&format!("{FCM}a"))),
                &[bearer(&people.alice)]
            ),
            400
        ),
        "bad"
    );
    let device = ok(ask(
        &chain,
        "POST",
        "/devices",
        Some(body("https://eu.push.psinet.example/s/1")),
        &[bearer(&people.alice)],
    ));
    // The contact the operator set is whom the wake-up names.
    hand(&chain, 100, vec![event(WALLET, 0, &[ALICE], b"one")]);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 1);
    assert_eq!(wakes[0]["device"], device["device"]);
    let claims = check_wake_up(&chain, &wakes[0], "https://eu.push.psinet.example");
    assert_eq!(claims["sub"], "mailto:ops@psinet.example");

    // Who answers for an app: the server it registered. (It has no
    // `noticeFor`: it is not asked how the app's events read.)
    let app = operator(&chain, "GET", &format!("/apps?app={WALLET}"), None);
    assert_eq!(app["blocked"], false);
    assert_eq!(app["reader"], "tokens+1");
    assert_eq!(app["words"], false);
    assert_eq!(app["asked"], false);

    // A PAGE OF AN APP, OR OF ANOTHER SITE, READS NO ANSWER: with a
    // person's valid token it is refused, and so is its question whether
    // it may ask. (An app's page is a subdomain of the network like any
    // other: that is not what a door is for. The pages the doors are for:
    // `the_doors_answer_the_page_they_are_for_and_no_app_s`.) No page at
    // all is answered at the operator's doors, nor asked whether it may.
    let app = ("Origin", "https://homepage.psibase.io".to_string());
    let evil = ("Origin", "https://evil.example".to_string());
    let host_page = ("Origin", "https://supervisor.psibase.io".to_string());
    for page in [&app, &evil] {
        let reply = ask(
            &chain,
            "GET",
            "/devices",
            None,
            &[bearer(&people.alice), page.clone()],
        );
        assert_eq!(reply.status, 403, "{}", page.1);
        assert_eq!(header(&reply, "access-control-allow-origin"), None);
        assert!(!String::from_utf8_lossy(&reply.body).contains("devices"));
        let reply = ask(&chain, "OPTIONS", "/devices", None, &[page.clone()]);
        assert_eq!(reply.status, 403, "{}", page.1);
        assert_eq!(header(&reply, "access-control-allow-origin"), None);
        assert_eq!(header(&reply, "access-control-allow-headers"), None);
    }
    for door in ["/config", "/apps", "/figures", "/usage", "/test"] {
        for page in [&app, &host_page] {
            assert_eq!(
                ask(&chain, "GET", door, None, &[page.clone()]).status,
                403,
                "{door}"
            );
            assert_eq!(
                ask(&chain, "OPTIONS", door, None, &[page.clone()]).status,
                403,
                "{door}"
            );
        }
    }
    // What is posted says it is JSON.
    let reply = chain
        .http(&HttpRequest {
            host: AT.into(),
            method: "POST".into(),
            target: "/pending".to_string().into(),
            contentType: "text/plain".into(),
            headers: vec![],
            body: b"{}".to_vec().into(),
        })
        .unwrap();
    assert_eq!(reply.status, 415);

    // With the vault locked the node has no administrator: the operator's
    // doors answer nobody.
    chain.lock_vault();
    for door in [
        "/config",
        "/apps?app=tokens",
        "/figures",
        "/usage?account=alice",
        "/test",
    ] {
        let reply = ask(&chain, "GET", door, None, &[]);
        assert!(
            reply.status == 401 || reply.status == 403,
            "{door}: {}",
            reply.status
        );
    }
    Ok(())
}

/// An app nobody answers HTTP for is not asked how its event reads: the
/// notice names the app, and the device's request is answered.
#[psibase::test_case(packages("Tokens"))]
fn an_app_nobody_answers_for_is_named_and_nothing_more(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let ghost = account!("ghost");
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    turn_on(&chain, &people.alice, &device, WALLET, true);
    assert_eq!(
        operator(&chain, "GET", "/apps?app=ghost", None)["reader"],
        Value::Null
    );
    let lost = event(ghost, 0, &[ALICE], b"boo");
    let kept = event(WALLET, 0, &[ALICE], b"transfer");
    hand(&chain, 100, vec![lost.clone(), kept.clone()]);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 2);
    assert_eq!(given[0]["id"], id_of(100, &lost).as_str());
    assert_eq!(given[0]["title"], "ghost");
    assert_eq!(given[0]["text"], "New activity");
    assert_eq!(given[1]["id"], id_of(100, &kept).as_str());
    Ok(())
}

/// "MARKED" IS NOT "HAS A READER". The node keeps the mark on an event
/// whose list of readers is empty or names only the empty account, and its
/// hand-off drops such an event. x-notify does not count on that: an event
/// that names nobody, or nobody who has a device, keeps nothing and wakes
/// nobody; a reader among nobodies is told as any other.
#[psibase::test_case(packages("Tokens"))]
fn an_event_that_names_nobody_keeps_nothing(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let nobody = AccountNumber::new(0);
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![
            event(WALLET, 0, &[], b"no list"),
            event(WALLET, 0, &[nobody], b"the empty account"),
            event(WALLET, 0, &[nobody, nobody], b"twice"),
            // (An account with no device.)
            event(WALLET, 0, &[BOB], b"no device"),
        ],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(test(&chain)["notices"].as_array().unwrap().is_empty());
    assert!(sent(&chain).is_empty());
    let day = figures(&chain);
    assert_eq!(day["events"], 4, "{day}");
    assert_eq!(day["kept"], 0, "{day}");
    assert_eq!(day["wakes"], 0, "{day}");

    let hers = event(WALLET, 0, &[nobody, ALICE, nobody], b"transfer");
    hand(&chain, 101, vec![hers.clone()]);
    assert_eq!(sent(&chain).len(), 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], id_of(101, &hers).as_str());
    assert_eq!(figures(&chain)["kept"], 1);
    Ok(())
}

// ---- how a notice reads ----------------------------------------------------

/// The test app (`../test/app`): its registered server is itself.
const NTF: AccountNumber = account!("ntf-app");

/// THE APP SAYS HOW ITS NOTICE READS. x-notify asks the server the app
/// registered, itself, so the server sees who asks; it is told whose
/// notice it is, and the event as it was emitted. The device is woken
/// when the words are there. More words than a notice has room for are
/// cut; a press that would leave the app goes nowhere; an app that gives
/// no title, has no answer, or writes a control character into a line
/// has a notice that names it; and an event with more data than is kept
/// is not asked about.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn an_app_says_how_its_notice_reads(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (More one by one, and more "now" in an hour, than the design's.)
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "oneByOne": 20, "nowHour": 100 } })),
    );
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    // (Its server's schema is looked up when the app is first asked: a
    // reading says what was looked up, and looks nothing up.)
    let app = operator(&chain, "GET", "/apps?app=ntf-app", None);
    assert_eq!(app["reader"], "ntf-app");
    assert_eq!(app["words"], Value::Null);
    assert_eq!(app["asked"], true);
    let exactly = vec![b'y'; wire::DATA_MAX];
    let over = vec![b'x'; wire::DATA_MAX + 1];
    let data: [&[u8]; 12] = [
        b"paid 7",
        b"long",
        b"away //evil.example/x",
        b"away https://evil.example/x",
        b"away /\\evil.example",
        b"away /ok?x=1",
        b"wordless",
        b"silent",
        &exactly,
        &over,
        b"escape",
        b"two\nlines",
    ];
    let events: Vec<MarkedEvent> = data
        .iter()
        .map(|data| event(NTF, 0, &[ALICE], data))
        .collect();
    // The device is not woken before its app was asked: it would be given
    // a notice without the app's words.
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        events.clone(),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(sent(&chain).is_empty());
    // The node's timer service runs the call that asks, which was
    // arranged for at once.
    assert!(asking(&chain));
    let turn = timer_turn(&chain);
    assert!(turn.error.is_none(), "{:?}", turn.error);
    assert!(!asking(&chain));
    assert_eq!(sent(&chain).len(), 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), events.len());
    for (one, event) in given.iter().zip(&events) {
        assert_eq!(one["id"], id_of(100, event).as_str());
        assert_eq!(one["app"], "ntf-app");
    }
    // What the app said, for the account and of the event it was told.
    assert_eq!(given[0]["title"], "Paid 7");
    assert_eq!(
        given[0]["text"],
        format!("alice was paid 7 (event {})", kind(0, 8)).as_str()
    );
    assert_eq!(given[0]["path"], "/payment/7");
    // Cut between two characters.
    assert_eq!(given[1]["title"], "t".repeat(80).as_str());
    assert_eq!(given[1]["text"], "é".repeat(80).as_str());
    assert_eq!(given[1]["path"], "/long");
    // A press stays in the app.
    for one in &given[2..5] {
        assert_eq!(one["title"], "Look");
        assert_eq!(one["path"], "", "{one}");
    }
    assert_eq!(given[5]["path"], "/ok?x=1");
    // No title, no answer: the notice names the app.
    for one in &given[6..8] {
        assert_eq!(one["title"], "ntf-app", "{one}");
        assert_eq!(one["text"], "New activity");
        assert_eq!(one["path"], "");
    }
    // As much data as is kept is the app's to read; more is not kept, and
    // the app is not asked (it would have answered with the data).
    assert_eq!(given[8]["title"], "y".repeat(80).as_str());
    assert_eq!(given[9]["title"], "ntf-app");
    assert_eq!(given[9]["text"], "New activity");
    // A line with a control character (an escape in the text, a line
    // break in the title) is no words: the notice names the app.
    for one in &given[10..12] {
        assert_eq!(one["title"], "ntf-app", "{one}");
        assert_eq!(one["text"], "New activity");
        assert_eq!(one["path"], "");
    }

    // THE SERVER ANSWERS X-NOTIFY AND NOBODY ELSE: the same action from
    // another account has no answer.
    let other = chain.run_action(
        RunMode::RPC,
        false,
        Action {
            sender: BOB,
            service: NTF,
            method: method!("noticeFor"),
            rawData: psio::to_pssz(&(ALICE, kind(0, 8), b"paid 7".to_vec())).into(),
        },
    );
    assert!(other.error.is_none(), "{:?}", other.error);
    assert_eq!(
        other.action_traces[0].raw_retval,
        psio::to_pssz(&None::<crate::NoticeText>)
    );

    // AN APP THAT IS NOT ASKED IN TIME HOLDS NOTHING UP: after the time an
    // app has to say (three seconds), the device is woken with what there
    // is. (Here the timer that asks never goes.)
    let slow = event(NTF, 0, &[ALICE], b"paid 8");
    let trace = hand_as(&chain, AccountNumber::new(0), 101, now(&chain), vec![slow]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert_eq!(sent(&chain).len(), 1);
    later(&chain, &mut skew, 2_000);
    assert_eq!(sent(&chain).len(), 1);
    later(&chain, &mut skew, 1_001);
    assert_eq!(sent(&chain).len(), 2);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["title"], "ntf-app");
    assert_eq!(given[0]["text"], "New activity");
    Ok(())
}

/// AN APP WHOSE CODE DIES WHEN IT IS ASKED ENDS THE TIMER'S CALL AND
/// NOTHING ELSE: no request of a device and no block's events. It is
/// asked once: its notices are told without its words for an hour from
/// then, with no wait. (One whose code is still running when its time is
/// up ends the call the same way: a real node's limit, which a simulated
/// node does not have; `live-xnotify.sh` shows it.)
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn an_app_whose_code_dies_is_asked_once_and_ends_no_request(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (More one by one than the design's three.)
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "oneByOne": 20 } })),
    );
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    let dies = event(NTF, 0, &[ALICE], b"dies");
    let paid = event(NTF, 0, &[ALICE], b"paid 9");
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![dies.clone(), paid.clone()],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(sent(&chain).is_empty());
    // The call that asks dies with the app's code.
    let first = timer_turn(&chain);
    assert!(
        format!("{:?}", first.error).contains("the test app's code dies"),
        "{:?}",
        first.error
    );
    let app = operator(&chain, "GET", "/apps?app=ntf-app", None);
    assert_eq!(app["reader"], "ntf-app");
    assert_eq!(app["asked"], false);
    // The time it had (a quarter of a second) was counted as used before
    // the server was asked, for the app and for all apps, and so it
    // stands until a call of the timer finds the question still open.
    assert_eq!(app["usedMs"], 250);
    assert_eq!(app["allUsedMs"], 250);
    assert!(sent(&chain).is_empty());
    // The next (one was arranged after it, to close) asks it nothing,
    // rights the count to the time that passed, and the device is woken
    // with what there is.
    let second = ask_once(&chain);
    assert!(second.error.is_none(), "{:?}", second.error);
    assert!(!asking(&chain));
    assert_eq!(sent(&chain).len(), 1);
    let app = operator(&chain, "GET", "/apps?app=ntf-app", None);
    assert!(app["usedMs"].as_u64().unwrap() < 250, "{app}");
    assert_eq!(app["usedMs"], app["allUsedMs"]);
    assert_eq!(app["asked"], false);
    assert_eq!(figures(&chain)["askDied"], 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 2);
    assert_eq!(given[0]["id"], id_of(100, &dies).as_str());
    assert_eq!(given[1]["id"], id_of(100, &paid).as_str());
    for one in &given {
        assert_eq!(one["title"], "ntf-app");
        assert_eq!(one["text"], "New activity");
    }
    // From then on: not asked, and no wait for it.
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        101,
        now(&chain),
        vec![event(NTF, 0, &[ALICE], b"paid 10")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(!asking(&chain));
    look_once(&chain);
    assert_eq!(sent(&chain).len(), 2);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["title"], "ntf-app");

    // An hour on it is asked again, and answers.
    let mut skew = 0;
    later(&chain, &mut skew, 3_600_001);
    assert_eq!(
        operator(&chain, "GET", "/apps?app=ntf-app", None)["asked"],
        true
    );
    hand(&chain, 102, vec![event(NTF, 0, &[ALICE], b"paid 11")]);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["title"], "Paid 11");
    // What its answers took of the node's time this hour is the
    // operator's to see: an answer takes what it takes, not all it may.
    let app = operator(&chain, "GET", "/apps?app=ntf-app", None);
    assert!(app["usedMs"].as_u64().unwrap() < 250, "{app}");
    assert_eq!(app["usedMs"], app["allUsedMs"]);

    // AN OPERATOR WHO GIVES APPS' SERVERS NONE OF THE NODE'S TIME: no
    // server is asked, and nothing waits for one.
    let sent_before = sent(&chain).len();
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "askHourMs": 0 } })),
    );
    assert_eq!(
        operator(&chain, "GET", "/apps?app=ntf-app", None)["asked"],
        false
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        103,
        now(&chain),
        vec![event(NTF, 0, &[ALICE], b"paid 12")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(!asking(&chain));
    look_once(&chain);
    assert_eq!(sent(&chain).len(), sent_before + 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["title"], "ntf-app");
    assert_eq!(given[0]["text"], "New activity");
    // With a share again: asked. And with none for all apps together:
    // not.
    for (limits, asked) in [
        (json!({ "askHourMs": 10_000 }), true),
        (json!({ "askAllHourMs": 0 }), false),
        (json!({ "askAllHourMs": 60_000 }), true),
    ] {
        operator(&chain, "POST", "/config", Some(json!({ "limits": limits })));
        assert_eq!(
            operator(&chain, "GET", "/apps?app=ntf-app", None)["asked"],
            asked
        );
    }
    Ok(())
}

/// A NOTICE THAT WILL ONLY COUNT IS NOT ASKED ABOUT: past what a device
/// shows of an app one by one (three), an event is a number on the app's
/// one notice, and the app's server is not run for words nobody is told.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn a_notice_that_only_counts_is_not_asked_about(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    let events: Vec<MarkedEvent> = (1..=5)
        .map(|n| event(NTF, 0, &[ALICE], format!("paid {n}").as_bytes()))
        .collect();
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        events.clone(),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let asked: Vec<bool> = test(&chain)["notices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|notice| notice["askBy"].as_u64() != Some(0))
        .collect();
    assert_eq!(asked, [true, true, true, false, false]);
    assert_eq!(ask_apps(&chain), 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 4, "{given:?}");
    for (n, one) in given[..3].iter().enumerate() {
        assert_eq!(one["id"], id_of(100, &events[n]).as_str());
        assert_eq!(one["title"], format!("Paid {}", n + 1).as_str());
    }
    assert_eq!(given[3]["id"], "count.ntf-app");
    assert_eq!(given[3]["count"], 2);
    // Until the person opens the app, what comes counts: not asked about.
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        101,
        now(&chain),
        vec![event(NTF, 0, &[ALICE], b"paid 6")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(!asking(&chain));
    Ok(())
}

// ---- a push service is one -------------------------------------------------

/// A PUSH SERVICE IS ONE, WHATEVER HOST OF IT AN ADDRESS NAMES: what it
/// says to a wake-up for one of its hosts holds for all of them. And a
/// service the operator takes off the node's list is sent nothing more:
/// a device there goes when it would next have been woken. (And on a
/// test node a stand-in the operator named may be plain http and at any
/// port; no other name may.)
#[psibase::test_case(packages("Tokens"))]
fn a_push_service_is_one_whatever_host_of_it_an_address_names(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    let hers = register(
        &chain,
        &people.alice,
        "https://a.push.apple.com/QEAAAA",
        &secret,
        WALLET,
    );
    let his = register(
        &chain,
        &people.bob,
        "https://b.c.push.apple.com/QEBBBB",
        &secret,
        WALLET,
    );
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "status": 429, "retryAfter": 120 })),
    );
    hand(&chain, 100, vec![event(WALLET, 0, &[ALICE], b"one")]);
    assert_eq!(sent(&chain).len(), 1);
    assert_eq!(sent(&chain)[0]["host"], "a.push.apple.com");
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    // Another host of the service that asked to be left alone: not now.
    hand(&chain, 101, vec![event(WALLET, 0, &[BOB], b"two")]);
    assert_eq!(sent(&chain).len(), 1);
    let services = operator(&chain, "GET", "/figures", None)["services"].clone();
    assert_eq!(services.as_array().unwrap().len(), 1, "{services}");
    assert_eq!(services[0]["service"], "push.apple.com");
    later(&chain, &mut skew, 121_000);
    assert_eq!(sent(&chain).len(), 3);
    assert_eq!(notices(&pending(&chain, &hers, &secret)).len(), 1);
    assert_eq!(notices(&pending(&chain, &his, &secret)).len(), 1);

    // Off the list: nothing more is sent there.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "services": ["fcm.googleapis.com"] })),
    );
    hand(&chain, 102, vec![event(WALLET, 0, &[ALICE], b"three")]);
    assert_eq!(sent(&chain).len(), 3);
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/pending",
                Some(json!({})),
                &[as_device(&hers, &secret)]
            ),
            410
        ),
        "gone"
    );
    let devices = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    assert!(devices["devices"].as_array().unwrap().is_empty());
    // (And none is registered there.)
    assert_eq!(
        refusal(
            &ask(
                &chain,
                "POST",
                "/devices",
                Some(json!({
                    "endpoint": "https://a.push.apple.com/QEAAAA",
                    "secret": wire::b64::encode(&secret),
                    "name": "Safari",
                    "app": WALLET.to_string(),
                })),
                &[bearer(&people.alice)]
            ),
            400
        ),
        "bad"
    );

    // ON A TEST NODE, A STAND-IN ITS OPERATOR NAMED may be plain http and
    // at any port: that is how a push service is stood in for on one
    // machine. A name the operator did not name gets neither, there too.
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "services": ["127.0.0.1", "fcm.googleapis.com"] })),
    );
    register(
        &chain,
        &people.alice,
        "http://127.0.0.1:8628/push/one",
        &secret,
        WALLET,
    );
    for refused in [
        "http://127.0.0.2:8628/push/one",
        "https://127.0.0.2:8628/push/one",
    ] {
        assert_eq!(
            refusal(
                &ask(
                    &chain,
                    "POST",
                    "/devices",
                    Some(json!({
                        "endpoint": refused,
                        "secret": wire::b64::encode(&secret),
                        "name": "stand-in",
                        "app": WALLET.to_string(),
                    })),
                    &[bearer(&people.alice)]
                ),
                400
            ),
            "bad",
            "{refused}"
        );
    }
    Ok(())
}

// ---- how many apps a device has --------------------------------------------

/// A device has as many apps on or muted as the operator's number, and no
/// more: a signed-in account cannot make the node keep a row for every
/// name there is. An app that was never on needs no row to be off.
#[psibase::test_case(packages("Tokens"))]
fn a_device_has_as_many_apps_as_it_may_and_no_more(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "apps": 2 } })),
    );
    let endpoint = format!("{FCM}alice-1");
    let device = register(&chain, &people.alice, &endpoint, &secret, WALLET);
    let set = |app: &str, on: bool| {
        ask(
            &chain,
            "POST",
            &format!("/devices/{device}/apps"),
            Some(json!({ "app": app, "on": on })),
            &[bearer(&people.alice)],
        )
    };
    let apps_of = || {
        let devices = ok(ask(
            &chain,
            "GET",
            "/devices",
            None,
            &[bearer(&people.alice)],
        ));
        devices["devices"][0]["apps"].clone()
    };
    // Off, and never on: no place is taken.
    ok(set("never-on", false));
    assert_eq!(apps_of().as_array().unwrap().len(), 1);
    ok(set("accounts", true));
    assert_eq!(refusal(&set("third", true), 409), "full");
    // The same browser registered again for a third app: no more either.
    let again = ask(
        &chain,
        "POST",
        "/devices",
        Some(json!({
            "endpoint": endpoint,
            "secret": wire::b64::encode(&[2u8; 32]),
            "name": "renamed",
            "app": "third",
        })),
        &[bearer(&people.alice)],
    );
    assert_eq!(refusal(&again, 409), "full");
    // (And nothing of that request was taken: the secret is the first.)
    assert!(notices(&pending(&chain, &device, &secret)).is_empty());
    // Muted keeps its place; an app that has one is turned on again.
    ok(set("accounts", false));
    assert_eq!(refusal(&set("third", true), 409), "full");
    ok(set("accounts", true));
    assert_eq!(
        apps_of(),
        json!([{ "app": "accounts", "on": true }, { "app": "tokens", "on": true }])
    );
    Ok(())
}

// ---- what the timer does, and waiting -----------------------------------------

/// ONE LOOK THAT WAS ARRANGED, as the node's timer calls it: the devices
/// that are due are looked at, and those whose time has come are woken.
/// (No hand-over and no request of a device or a person sends anything.)
fn look_once(chain: &Chain) -> TransactionTrace {
    chain.run_action(
        RunMode::RPC,
        false,
        Action {
            sender: account!("x-timer"),
            service: Wrapper::SERVICE,
            method: method!("onTimer"),
            rawData: psio::to_pssz(&(u64::MAX,)).into(),
        },
    )
}

/// Lets the wall's clock go on by itself (the tester has no sleep).
fn wait_ms(ms: u64) {
    let start = std::time::SystemTime::now();
    while start
        .elapsed()
        .map_or(true, |gone| gone.as_millis() < u128::from(ms))
    {}
}

fn app_of(chain: &Chain, app: AccountNumber) -> Value {
    operator(chain, "GET", &format!("/apps?app={app}"), None)
}

// ---- an app that has no words ---------------------------------------------------

/// AN APP WHOSE SERVER HAS NO `noticeFor` IS NEVER ASKED: every app of
/// today has a server and no such action. Whether a server has the
/// action is what the schema it published says, and that is looked up
/// once an hour at most, by the timer's call that would ask the app, the
/// first time an event of the app is told: until that call (which the
/// hand-over arranges for at once) the notice waits, as for an app that
/// is asked. From then on nothing waits for the app, no call of the
/// timer is spent on it, and no call ever dies of it. THE HAND-OVER OF A
/// BLOCK READS NO SCHEMA.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn a_server_without_the_action_is_never_asked(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    // (Somebody answers HTTP for it; nothing was looked up yet, and the
    // operator's reading looks nothing up.)
    let app = app_of(&chain, WALLET);
    assert!(app["reader"].is_string());
    assert_eq!(app["words"], Value::Null, "{app}");
    let transfer = event(WALLET, 0, &[ALICE], b"transfer 7");
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![transfer.clone()],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert_eq!(app_of(&chain, WALLET)["words"], Value::Null);
    assert_eq!(figures(&chain)["schemaReads"], 0);
    // The timer's call that would ask it looks its server up, asks
    // nothing, lets the notice go, and looks at its device.
    let turn = ask_once(&chain);
    assert!(turn.error.is_none(), "{:?}", turn.error);
    assert!(
        !asking(&chain),
        "a notice waits for the words of a server that has no noticeFor"
    );
    let app = app_of(&chain, WALLET);
    assert_eq!(app["asked"], false, "{app}");
    assert_eq!(app["words"], false, "{app}");
    // (What the look-up took of the node's time is the app's: far less
    // than a call's share.)
    assert!(app["usedMs"].as_u64().unwrap() < 250, "{app}");
    assert_eq!(app["usedMs"], app["allUsedMs"], "{app}");
    assert_eq!(sent(&chain).len(), 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], id_of(100, &transfer).as_str());
    assert_eq!(given[0]["title"], WALLET.to_string().as_str());
    assert_eq!(given[0]["text"], "New activity");
    let day = figures(&chain);
    assert_eq!(day["schemaReads"], 1, "{day}");
    assert_eq!(day["asked"], 1, "{day}");
    assert_eq!(day["askDied"], 0, "{day}");
    // FROM THEN ON NOTHING WAITS FOR IT, and no call is spent on it.
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        101,
        now(&chain),
        vec![event(WALLET, 0, &[ALICE], b"transfer 8")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(
        !asking(&chain),
        "a notice waits for the words of a server that has no noticeFor"
    );
    let turn = ask_once(&chain);
    assert!(turn.error.is_none(), "{:?}", turn.error);
    let day = figures(&chain);
    assert_eq!(day["schemaReads"], 1, "{day}");
    assert_eq!(day["asked"], 1, "{day}");
    assert_eq!(day["askDied"], 0, "{day}");
    // The app whose server has it is asked: looked up when it is.
    let app = app_of(&chain, NTF);
    assert_eq!(app["words"], Value::Null, "{app}");
    assert_eq!(app["asked"], true, "{app}");
    Ok(())
}

/// AN APP WHOSE CODE DIES IS CHARGED WHAT THE CLOCK SAYS PASSED, not all
/// the time it might have had: the time is counted before the server
/// runs, and righted by the next call that finds the question was never
/// answered.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn an_app_whose_code_dies_is_charged_what_passed_and_not_all_it_had(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (As much time in one call as an operator can give.)
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "askMs": 5000 } })),
    );
    register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(NTF, 0, &[ALICE], b"dies")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let first = ask_once(&chain);
    assert!(
        format!("{:?}", first.error).contains("the test app's code dies"),
        "{:?}",
        first.error
    );
    // The next call of the timer finds that the question was never
    // answered, and asks the app nothing.
    let second = ask_once(&chain);
    assert!(second.error.is_none(), "{:?}", second.error);
    assert!(!asking(&chain));
    let app = app_of(&chain, NTF);
    assert_eq!(app["asked"], false, "{app}");
    let used = app["usedMs"].as_u64().unwrap();
    let all = app["allUsedMs"].as_u64().unwrap();
    assert!(
        used < 5000 && all < 5000,
        "an app that died at once is charged all it might have had: {app}"
    );
    assert_eq!(used, all, "{app}");
    let day = figures(&chain);
    assert_eq!(day["asked"], 1, "{day}");
    assert_eq!(day["askDied"], 1, "{day}");
    Ok(())
}

/// APPS WHOSE CODE DIES KEEP NO OTHER APP'S WORDS BACK: one call of the
/// timer asks one app, and a block's events arrange a call for each app
/// they are of. Four apps that die and one that answers, in one block:
/// four calls die, and the fifth app's notice has its words.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn apps_whose_code_dies_keep_no_other_app_s_words_back(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::http_server::Wrapper as HttpServer;
    use psibase::services::packages::Wrapper as Packages;

    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "nowHour": 100 } })),
    );
    // AN APP THAT SAYS IT WORDS ITS NOTICES AND DIES WHEN ASKED: an
    // account that registered itself as its server and published a schema
    // with the action, and has no code. (Names that sort before the test
    // app's as numbers: asked first whatever the order is by.)
    let schema = Packages::push_from(&chain, ALICE)
        .getSchema(NTF)
        .get()?
        .expect("the test app's schema is published");
    assert!(schema.actions.contains_key("noticeFor"));
    let hostile: Vec<AccountNumber> = ('a'..='z')
        .flat_map(|letter| [format!("dies{letter}"), format!("{letter}dies")])
        .filter_map(|name| name.parse::<AccountNumber>().ok())
        .filter(|app| app.value != 0 && app.value < NTF.value)
        .take(4)
        .collect();
    assert_eq!(hostile.len(), 4);
    for app in &hostile {
        chain.new_account(*app).unwrap();
        HttpServer::push_from(&chain, *app)
            .registerServer(*app)
            .get()?;
        let mut theirs = schema.clone();
        theirs.service = *app;
        Packages::push_from(&chain, *app).setSchema(theirs).get()?;
    }
    chain.start_block();
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    for app in &hostile {
        turn_on(&chain, &people.alice, &device, *app, true);
    }
    let mut events: Vec<MarkedEvent> = hostile
        .iter()
        .map(|app| event(*app, 0, &[ALICE], b"paid 1"))
        .collect();
    let paid = event(NTF, 0, &[ALICE], b"paid 7");
    events.push(paid.clone());
    let trace = hand_as(&chain, AccountNumber::new(0), 100, now(&chain), events);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(asking(&chain));
    // THE NODE'S TIMER, for more than a second: every call that the
    // hand-over arranged, and no other.
    let mut died = 0;
    for _ in 0..24 {
        died += usize::from(timer_turn(&chain).error.is_some());
        wait_ms(50);
    }
    assert!(
        !asking(&chain),
        "after {died} calls of the timer died, an app that answers was not asked"
    );
    assert_eq!(died, 4);
    look_once(&chain);
    assert_eq!(sent(&chain).len(), 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 5, "{given:?}");
    for (one, app) in given.iter().zip(&hostile) {
        assert_eq!(one["title"], app.to_string().as_str());
        assert_eq!(one["text"], "New activity");
    }
    assert_eq!(given[4]["id"], id_of(100, &paid).as_str());
    assert_eq!(given[4]["title"], "Paid 7");
    let day = figures(&chain);
    assert_eq!(day["asked"], 5, "{day}");
    assert_eq!(day["askDied"], 4, "{day}");
    Ok(())
}

// ---- the looks that are arranged --------------------------------------------------

/// WHILE NOTIFICATIONS ARE OFF NO LOOK IS ARRANGED, AND NONE EVER FOR A
/// REQUEST OF NOBODY: a look is a timer of the node's, on its one thread.
/// A device left due when the operator turned notifications off stays
/// due, and requests that prove nobody (the key, a page's question, a
/// device's door with no proof) buy no timer.
#[psibase::test_case(packages("Tokens"))]
fn a_request_of_nobody_and_a_node_that_is_off_arrange_no_look(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let mut skew = 0;
    // What can wait a minute; off before the minute is up; the minute
    // passes: the device is due, and stays so.
    hand(&chain, 100, vec![event(WALLET, 4, &[ALICE], b"a trade")]);
    operator(&chain, "POST", "/config", Some(json!({ "on": false })));
    later(&chain, &mut skew, 61_000);
    let looks = |chain: &Chain| test(chain)["looks"].as_array().unwrap().len();
    let state = test(&chain);
    assert!(
        state["devices"][0]["look"].as_u64().unwrap() <= state["now"].as_u64().unwrap(),
        "{state}"
    );
    assert!(sent(&chain).is_empty());
    let before = looks(&chain);
    let between = looks(&chain);
    for (method, door) in [
        ("GET", "/key"),
        ("OPTIONS", "/devices"),
        ("POST", "/pending"),
    ] {
        wait_ms(1_100);
        let body = (method == "POST").then(|| json!({}));
        let reply = ask(&chain, method, door, body, &[]);
        assert!(reply.status != 500, "{method} {door}: {}", reply.status);
    }
    let after = looks(&chain);
    assert_eq!(
        (between - before, after - between),
        (0, 0),
        "looks arranged while off: by the operator's own reading, and by that and three requests of nobody"
    );
    Ok(())
}

/// A NOTICE THAT WAITS HAS ITS LOOKS, AND THERE ARE NEVER MORE THAN SO
/// MANY. A look is arranged for when a notice must have gone by, with
/// the two after it that it may need; it is for a whole second, so that
/// what is asked for again is the same look; one that is over goes when
/// the timer calls; and with as many arranged as there may be (256, by
/// the count that is kept of them), a look that is sooner takes the place
/// of the last, and one that is later than all is not arranged. THE
/// DEVICE OF A LOOK THAT GAVE WAY IS FOUND ALL THE SAME: by the look that
/// the next request of somebody arranges when its time has come.
#[psibase::test_case(packages("Tokens"))]
fn a_notice_that_waits_has_its_looks_and_there_are_never_more_than_so_many(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    let mut skew = 0;
    let looks = |chain: &Chain| -> Vec<u64> {
        test(chain)["looks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|at| at.as_u64().unwrap())
            .collect()
    };
    let second = |at: u64| at.div_ceil(1000) * 1000;
    let hand_one = |chain: &Chain, number: u32, step: u8| -> u64 {
        let trace = hand_as(
            chain,
            AccountNumber::new(0),
            number,
            now(chain),
            vec![event(ghost, step, &[ALICE], &number.to_le_bytes())],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
        let state = test(chain);
        let notices = state["notices"].as_array().unwrap();
        notices.last().unwrap()["due"].as_u64().unwrap()
    };
    assert!(looks(&chain).is_empty());

    // Due in fifteen seconds: a look then, and the two after it. (And
    // one now, for the device the hand-over left due, with its two: the
    // hand-over sends nothing itself.)
    let before = now(&chain);
    let due = hand_one(&chain, 100, 2);
    let arranged = looks(&chain);
    assert!(arranged[0] >= before && arranged[0] <= now(&chain));
    assert_eq!(arranged.len(), 6, "{arranged:?}");
    look_once(&chain);
    let arranged = looks(&chain);
    for at in [due, due + 61_000, due + 181_000] {
        assert!(arranged.contains(&second(at)), "{at} in {arranged:?}");
    }
    assert_eq!(arranged.len(), 5, "{arranged:?}");
    assert!(arranged.iter().all(|at| *at > now(&chain)), "{arranged:?}");
    // Asked for again by requests of somebody: the same looks.
    for _ in 0..5 {
        ok(ask(
            &chain,
            "GET",
            "/devices",
            None,
            &[bearer(&people.alice)],
        ));
        pending(&chain, &device, &secret);
        figures(&chain);
    }
    assert_eq!(looks(&chain), arranged);
    // Its time comes (the test's door looks, as a timer's call does); the
    // timer calls: the looks that are over are gone.
    hand_one(&chain, 101, 2);
    later(&chain, &mut skew, 16_000);
    assert_eq!(sent(&chain).len(), 1);
    assert!(looks(&chain).iter().any(|at| *at <= now(&chain)));
    look_once(&chain);
    let left = looks(&chain);
    assert!(left.iter().all(|at| *at > now(&chain)), "{left:?}");
    assert!(left.contains(&second(due + 181_000)), "{left:?}");

    // NEVER MORE THAN 256. A second apart, notices due in an hour: each
    // has looks of its own, all of them still to come. (The timer calls
    // meanwhile: a look that is over goes.)
    let mut number = 200;
    while looks(&chain).len() < 256 {
        assert!(number < 600, "{}", looks(&chain).len());
        later(&chain, &mut skew, 1_000);
        hand_one(&chain, number, 10);
        pending(&chain, &device, &secret);
        look_once(&chain);
        number += 1;
    }
    let full = looks(&chain);
    assert_eq!(full.len(), 256);
    assert!(full.iter().all(|at| *at > now(&chain)));
    // One later than all of them is not arranged,
    let far = hand_one(&chain, number, 14);
    assert!(far > *full.last().unwrap());
    let after = looks(&chain);
    assert_eq!(after.len(), 256);
    assert!(after.iter().all(|at| *at < far), "{far}");
    pending(&chain, &device, &secret);
    look_once(&chain);
    // and one that is sooner takes the place of the last.
    let last = *looks(&chain).last().unwrap();
    let soon = hand_one(&chain, number + 1, 3);
    look_once(&chain);
    let after = looks(&chain);
    assert!(after.len() <= 256);
    assert!(after.contains(&second(soon)), "{soon}");
    assert!(!after.contains(&last));
    // (The count that is kept is the rows'.)
    assert_eq!(test(&chain)["looksCounted"], after.len());

    // THE LOOK THAT GAVE WAY: its time comes, and no look is arranged for
    // it. The next request of somebody that is no reading (here the
    // operator's, which moves the clock and looks at nothing itself)
    // arranges one for now, in the place of those that are over; the
    // node's timer calls, and the device is woken for what waited.
    let before = sent(&chain).len();
    let at = now(&chain);
    assert!(last > at);
    moved(&chain, &mut skew, last - at + 1_000);
    let state = test(&chain);
    let at = state["now"].as_u64().unwrap();
    let rows = looks(&chain);
    assert!(
        rows.iter().any(|look| *look <= at && *look + 1_000 > at),
        "{rows:?} at {at}"
    );
    assert!(rows.len() <= 256);
    assert_eq!(state["looksCounted"], rows.len());
    assert_eq!(sent(&chain).len(), before);
    wait_ms(5);
    let turn = timer_turn(&chain);
    assert!(turn.error.is_none(), "{:?}", turn.error);
    assert_eq!(sent(&chain).len(), before + 1);
    Ok(())
}

// ---- whose page may ask -----------------------------------------------------------

/// THE DOORS ANSWER THE PAGE THEY ARE FOR AND NO OTHER. An app's page is
/// code nobody vouched for: with a person's valid token, or with a
/// device's valid secret, it is refused and reads nothing. A person's
/// doors are the host page's (`supervisor`), a device's and the key are
/// Home's (its page and its worker); a request that names no page (no
/// browser's page makes one) is answered as before.
#[psibase::test_case(packages("Tokens"))]
fn the_doors_answer_the_page_they_are_for_and_no_app_s(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let origin = |name: &str| ("Origin", format!("https://{name}.psibase.io"));
    let supervisor = origin("supervisor");
    let home = origin("home");
    let allowed = |reply: &HttpReply| header(reply, "access-control-allow-origin");

    // AN APP'S PAGE WITH A PERSON'S VALID TOKEN: refused, told nothing it
    // can read.
    for app in ["tokens", "homepage", "evil", "x-notify"] {
        let reply = ask(
            &chain,
            "GET",
            "/devices",
            None,
            &[bearer(&people.alice), origin(app)],
        );
        assert_eq!(
            reply.status,
            403,
            "a page of {app} reads a person's devices with the person's token: {}",
            String::from_utf8_lossy(&reply.body)
        );
        assert_eq!(allowed(&reply), None, "{app}");
    }
    let app = origin("tokens");
    let body = || json!({ "endpoint": format!("{FCM}alice-2"), "secret": wire::b64::encode(&secret), "name": "x", "app": "tokens" });
    let reply = ask(
        &chain,
        "POST",
        "/devices",
        Some(body()),
        &[bearer(&people.alice), app.clone()],
    );
    assert_eq!(reply.status, 403);

    // A notice waits for the device.
    hand(&chain, 100, vec![event(WALLET, 0, &[ALICE], b"one")]);
    let waiting = |chain: &Chain| test(chain)["notices"].as_array().unwrap().len();
    assert_eq!(waiting(&chain), 1);

    // AN APP'S PAGE WITH A DEVICE'S VALID SECRET: refused the same, at
    // every door a device has, and at the key's.
    for door in ["/pending", "/opened", "/have"] {
        let reply = ask(
            &chain,
            "POST",
            door,
            Some(json!({ "id": "x", "ids": [] })),
            &[as_device(&device, &secret), app.clone()],
        );
        assert_eq!(reply.status, 403, "{door}");
        assert_eq!(allowed(&reply), None, "{door}");
    }
    assert_eq!(ask(&chain, "GET", "/key", None, &[app.clone()]).status, 403);
    // Nor is it told that it may ask.
    let removing = format!("/devices/{device}");
    for door in ["/devices", "/pending", "/have", "/key", removing.as_str()] {
        let reply = ask(&chain, "OPTIONS", door, None, &[app.clone()]);
        assert_eq!(reply.status, 403, "{door}");
        assert_eq!(allowed(&reply), None, "{door}");
    }
    // What looks like one of the two pages and is not: another scheme,
    // another site that ends or begins the same, a page below Home.
    for not_home in [
        "http://home.psibase.io",
        "https://home.psibase.io.evil.example",
        "https://evil-home.psibase.io",
        "https://home.evil.example",
        "https://a.home.psibase.io",
        "https://home.psibase.io@evil.example",
        "null",
    ] {
        let reply = ask(
            &chain,
            "POST",
            "/pending",
            Some(json!({})),
            &[
                as_device(&device, &secret),
                ("Origin", not_home.to_string()),
            ],
        );
        assert_eq!(reply.status, 403, "{not_home}");
    }

    // THE HOST PAGE: a person's doors, and none of a device's. A device's
    // valid secret from any page but Home is refused.
    let reply = ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice), supervisor.clone()],
    );
    assert_eq!(reply.status, 200);
    assert_eq!(
        allowed(&reply).as_deref(),
        Some("https://supervisor.psibase.io")
    );
    let reply = ask(&chain, "OPTIONS", "/devices", None, &[supervisor.clone()]);
    assert_eq!(reply.status, 200);
    assert_eq!(
        allowed(&reply).as_deref(),
        Some("https://supervisor.psibase.io")
    );
    assert!(header(&reply, "access-control-allow-headers")
        .unwrap()
        .contains("Authorization"));
    for door in ["/pending", "/opened"] {
        let reply = ask(
            &chain,
            "POST",
            door,
            Some(json!({ "id": "x" })),
            &[as_device(&device, &secret), supervisor.clone()],
        );
        assert_eq!(reply.status, 403, "{door}");
        assert_eq!(allowed(&reply), None, "{door}");
        let reply = ask(&chain, "OPTIONS", door, None, &[supervisor.clone()]);
        assert_eq!(reply.status, 403, "{door}");
    }
    assert_eq!(
        ask(&chain, "GET", "/key", None, &[supervisor.clone()]).status,
        403
    );

    // HOME: the key and a device's doors, and none of a person's.
    let reply = ask(&chain, "GET", "/key", None, &[home.clone()]);
    assert_eq!(reply.status, 200);
    assert_eq!(allowed(&reply).as_deref(), Some("https://home.psibase.io"));
    let reply = ask(&chain, "OPTIONS", "/pending", None, &[home.clone()]);
    assert_eq!(reply.status, 200);
    assert_eq!(allowed(&reply).as_deref(), Some("https://home.psibase.io"));
    let reply = ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice), home.clone()],
    );
    assert_eq!(reply.status, 403);
    assert_eq!(allowed(&reply), None);
    let reply = ask(
        &chain,
        "POST",
        "/devices",
        Some(body()),
        &[bearer(&people.alice), home.clone()],
    );
    assert_eq!(reply.status, 403);
    for door in ["/devices", &format!("/devices/{device}/apps")] {
        let reply = ask(&chain, "OPTIONS", door, None, &[home.clone()]);
        assert_eq!(reply.status, 403, "{door}");
    }
    let reply = ask(
        &chain,
        "POST",
        &format!("/devices/{device}/name"),
        Some(json!({ "name": "from Home" })),
        &[bearer(&people.alice), home.clone()],
    );
    assert_eq!(reply.status, 403);

    // "I HAVE IT" IS THE DEVICE'S DOOR AND NOBODY ELSE'S: the device
    // itself says it, from Home, with its secret in `Authorization`. From
    // the host page it is refused whatever is sent (no person is asked
    // for, so a person's session is no part of it), and a secret beside
    // a session opens it from nowhere.
    let beside = || {
        vec![
            bearer(&people.alice),
            (
                "X-Device",
                format!("{device}.{}", wire::b64::encode(&secret)),
            ),
        ]
    };
    let have = |mut headers: Vec<(&'static str, String)>, page: &(&'static str, String)| {
        headers.push(page.clone());
        ask(
            &chain,
            "POST",
            "/have",
            Some(json!({ "ids": [] })),
            &headers,
        )
        .status
    };
    assert_eq!(have(vec![as_device(&device, &secret)], &home), 200);
    assert_eq!(have(beside(), &supervisor), 403);
    assert_eq!(have(vec![as_device(&device, &secret)], &supervisor), 403);
    assert_eq!(have(beside(), &home), 401);
    let reply = ask(&chain, "OPTIONS", "/have", None, &[supervisor.clone()]);
    assert_eq!(reply.status, 403);
    // (Nor the device's other doors: the secret beside a session is for
    // the person's list of devices, to say which of them is this one.)
    for door in ["/pending", "/opened"] {
        let reply = ask(&chain, "POST", door, Some(json!({})), &beside());
        assert_eq!(refusal(&reply, 401), "unknown", "{door}");
    }

    // THE SECRET OPENS A DOOR ONLY FROM A HEADER: in the address or in
    // the body it opens nothing.
    let proof = format!("{device}.{}", wire::b64::encode(&secret));
    for (target, body) in [
        (format!("/pending?device={proof}"), json!({})),
        (
            format!("/pending?authorization=Device%20{proof}"),
            json!({}),
        ),
        (
            "/pending".to_string(),
            json!({ "device": proof, "authorization": format!("Device {proof}"), "x-device": proof }),
        ),
    ] {
        for page in [None, Some(home.clone())] {
            let headers: Vec<(&str, String)> = page.into_iter().collect();
            let reply = ask(&chain, "POST", &target, Some(body.clone()), &headers);
            assert_eq!(refusal(&reply, 401), "unknown", "{target}");
        }
    }
    // NO DOOR THAT GIVES AND FORGETS, OR CHANGES ANYTHING, ANSWERS GET:
    // with the secret where it belongs, from Home or from no page.
    for door in ["/pending", "/opened", "/have"] {
        for page in [None, Some(home.clone())] {
            let mut headers = vec![as_device(&device, &secret)];
            headers.extend(page);
            let reply = ask(&chain, "GET", door, None, &headers);
            assert_eq!(refusal(&reply, 405), "bad", "{door}");
        }
    }
    // Nothing of all that took the notice: it still waits, and Home's
    // worker is given it.
    assert_eq!(waiting(&chain), 1);
    let reply = ask(
        &chain,
        "POST",
        "/pending",
        Some(json!({})),
        &[as_device(&device, &secret), home.clone()],
    );
    assert_eq!(allowed(&reply).as_deref(), Some("https://home.psibase.io"));
    assert_eq!(notices(&ok(reply)).len(), 1);
    assert_eq!(waiting(&chain), 0);
    // (A port is the same page.)
    let reply = ask(
        &chain,
        "POST",
        "/pending",
        Some(json!({})),
        &[
            as_device(&device, &secret),
            ("Origin", "https://home.psibase.io:8443".to_string()),
        ],
    );
    assert_eq!(reply.status, 200);

    // A DEVICE IS REMOVED BY ITSELF FROM HOME, BY THE PERSON FROM THE
    // HOST PAGE, and by neither from the other's page or an app's.
    let remove =
        |headers: &[(&'static str, String)]| ask(&chain, "DELETE", &removing, None, headers).status;
    assert_eq!(remove(&[as_device(&device, &secret), app.clone()]), 403);
    assert_eq!(remove(&[bearer(&people.alice), app.clone()]), 403);
    assert_eq!(
        remove(&[as_device(&device, &secret), supervisor.clone()]),
        403
    );
    assert_eq!(remove(&[bearer(&people.alice), home.clone()]), 403);
    let listed = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    assert_eq!(listed["devices"].as_array().unwrap().len(), 1);
    assert_eq!(remove(&[bearer(&people.alice), supervisor.clone()]), 200);
    let again = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let reply = ask(
        &chain,
        "DELETE",
        &format!("/devices/{again}"),
        None,
        &[as_device(&again, &secret), home.clone()],
    );
    assert_eq!(reply.status, 200);
    let listed = ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    assert!(listed["devices"].as_array().unwrap().is_empty());
    Ok(())
}

// ---- a wake-up that cannot leave ----------------------------------------------------

/// A WAKE-UP THAT CANNOT LEAVE ENDS ONE CALL OF THE TIMER AND NOTHING
/// ELSE, AND IS COUNTED. The node's HTTP service ends the call that asks
/// it to send where no socket can be opened (here: a simulated node
/// opens none, and the test node is told to send as any node does). No
/// hand-over dies of it and no other account's device waits for it: the
/// device is found at its next look as one whose wake-up never left,
/// which is counted as that and against nobody (what was charged for it
/// is given back), and what waited for it waits again.
#[psibase::test_case(packages("Tokens"))]
fn a_wake_up_that_cannot_leave_ends_no_hand_over_and_is_counted(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let hers = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    let his = register(&chain, &people.bob, &format!("{FCM}bob-1"), &secret, ghost);
    operator(&chain, "POST", "/test", Some(json!({ "status": 0 })));
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(ghost, 0, &[ALICE, BOB], b"for both")],
    );
    assert!(
        trace.error.is_none(),
        "the hand-over of a block died of one device's wake-up: {:?}",
        trace.error
    );
    assert_eq!(figures(&chain)["wakes"], 0);

    // THE LOOK ENDS WHERE A WAKE-UP IS SENT, one device a call; each was
    // decided and counted first, and said to be on its way.
    for _ in 0..2 {
        let look = look_once(&chain);
        assert!(
            format!("{:?}", look.error).contains("Failed to open socket"),
            "{:?}",
            look.error
        );
    }
    let look = look_once(&chain);
    assert!(look.error.is_none(), "{:?}", look.error);
    assert_eq!(figures(&chain)["wakes"], 2);
    assert_eq!(figures(&chain)["failed"], 0);
    let state = test(&chain);
    let at = state["now"].as_u64().unwrap();
    for row in state["devices"].as_array().unwrap() {
        let sending = row["sending"].as_u64().unwrap();
        assert!(sending != 0 && sending <= at, "{row}");
        assert_eq!(row["look"], sending + 60_000, "{row}");
        assert_eq!(row["tokens"], 9, "{row}");
    }
    assert!(state["notices"]
        .as_array()
        .unwrap()
        .iter()
        .all(|notice| notice["woken"] == true));
    // WHILE ONE IS ON ITS WAY A DEVICE IS SENT NO OTHER: what comes for
    // it meanwhile waits for what the push service says, or the minute.
    hand(&chain, 101, vec![event(ghost, 0, &[ALICE], b"meanwhile")]);
    assert_eq!(figures(&chain)["wakes"], 2);

    // A MINUTE ON, EACH IS FOUND AS ONE WHOSE WAKE-UP NEVER LEFT: counted
    // as that and not as the device's failure, its turn given back, what
    // it was for waits again, and it is not sent to again for a minute
    // more. (Nothing is sent by this look, so it does not end.)
    later(&chain, &mut skew, 60_001);
    let day = figures(&chain);
    assert_eq!(day["notLeft"], 2, "{day}");
    assert_eq!(day["failed"], 0, "{day}");
    assert_eq!(day["wakes"], 2, "{day}");
    let state = test(&chain);
    let at = state["now"].as_u64().unwrap();
    for row in state["devices"].as_array().unwrap() {
        assert_eq!(row["failed"], 0, "{row}");
        assert_eq!(row["unanswered"], 1, "{row}");
        assert_eq!(row["tokens"], 10, "{row}");
        assert_eq!(row["sending"], 0, "{row}");
        let hold = row["hold"].as_u64().unwrap();
        assert!(hold > at && hold <= at + 60_000, "{row}");
        assert_eq!(row["look"], hold, "{row}");
    }
    assert_eq!(state["notices"].as_array().unwrap().len(), 3);
    assert!(state["notices"]
        .as_array()
        .unwrap()
        .iter()
        .all(|notice| notice["woken"] == false));
    // Not before that minute is over, whatever comes,
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    hand(&chain, 102, vec![event(ghost, 0, &[BOB], b"for bob")]);
    later(&chain, &mut skew, 59_000);
    assert!(sent(&chain).is_empty());
    // and then, where a wake-up can leave again, each device has one for
    // all that waited.
    later(&chain, &mut skew, 1_001);
    let wakes = sent(&chain);
    assert_eq!(wakes.len(), 2);
    assert_eq!(figures(&chain)["delivered"], 2);
    assert_eq!(notices(&pending(&chain, &hers, &secret)).len(), 2);
    assert_eq!(notices(&pending(&chain, &his, &secret)).len(), 2);
    for row in test(&chain)["devices"].as_array().unwrap() {
        assert_eq!(row["failed"], 0, "{row}");
        assert_eq!(row["unanswered"], 0, "{row}");
    }
    Ok(())
}

// ---- smaller things, each held ---------------------------------------------------------

/// TWO EVENTS OF ONE BLOCK THAT ARE THE SAME IN APP, TYPE AND DATA ARE ONE
/// NOTICE (a notice's id is made of exactly that), and the second is
/// counted, not lost without a trace. A DEVICE KEEPS AS MANY NOTICES AS
/// IT MAY: the rest are counted as finding no room.
#[psibase::test_case(packages("Tokens"))]
fn the_same_event_twice_is_one_notice_and_a_device_keeps_as_many_as_it_may(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let twice = event(WALLET, 4, &[ALICE], b"a transfer of 5");
    hand(&chain, 100, vec![twice.clone(), twice.clone()]);
    let day = figures(&chain);
    assert_eq!(day["events"], 2, "{day}");
    assert_eq!(day["kept"], 1, "{day}");
    assert_eq!(day["same"], 1, "{day}");
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["id"], id_of(100, &twice).as_str());
    // (In another block the same bytes are another notice.)
    hand(&chain, 101, vec![twice.clone()]);
    assert_eq!(figures(&chain)["same"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);

    // Room for three: of five events three are kept, the oldest, and two
    // find none. (All shown one by one.)
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "pending": 3, "oneByOne": 20 } })),
    );
    let five: Vec<MarkedEvent> = (0..5u8)
        .map(|n| event(WALLET, 4, &[ALICE], &[b'n', n]))
        .collect();
    hand(&chain, 102, five.clone());
    let day = figures(&chain);
    assert_eq!(day["kept"], 5, "{day}");
    assert_eq!(day["full"], 2, "{day}");
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 3);
    // (One more, in a later block, finds none either.)
    hand(&chain, 103, vec![event(WALLET, 4, &[ALICE], b"sixth")]);
    assert_eq!(figures(&chain)["full"], 3);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 3);
    for (one, event) in given.iter().zip(&five) {
        assert_eq!(one["id"], id_of(102, event).as_str());
    }
    // Given, they wait no longer: there is room again.
    hand(&chain, 104, vec![event(WALLET, 4, &[ALICE], b"seventh")]);
    assert_eq!(figures(&chain)["full"], 3);
    assert_eq!(test(&chain)["notices"].as_array().unwrap().len(), 1);
    Ok(())
}

/// A PRESS OPENS ONLY WHAT THE DEVICE WAS GIVEN: a notice by its id, or
/// an app's counting notice where the app has one. An app's name alone,
/// or an id the device was never given, rights no app's standing.
#[psibase::test_case(packages("Tokens"))]
fn a_press_opens_only_what_the_device_was_given(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    let one = event(WALLET, 0, &[ALICE], b"one");
    hand(&chain, 100, vec![one.clone()]);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    let unopened = |chain: &Chain| {
        operator(chain, "GET", "/usage?account=alice", None)["apps"][0]["unopened"].clone()
    };
    assert_eq!(unopened(&chain), 1);
    let press = |id: String| {
        ok(ask(
            &chain,
            "POST",
            "/opened",
            Some(json!({ "id": id })),
            &[as_device(&device, &secret)],
        ));
    };
    // The app has no counting notice here; no such app; an id that is
    // nobody's; another block's.
    for id in [
        format!("count.{WALLET}"),
        "count.ghost".to_string(),
        "count.".to_string(),
        wire::id_text(&[7u8; 16]),
        id_of(101, &one),
    ] {
        press(id.clone());
        assert_eq!(unopened(&chain), 1, "{id}");
        assert_eq!(figures(&chain)["opened"], 0, "{id}");
    }
    press(id_of(100, &one));
    assert_eq!(unopened(&chain), 0);
    assert_eq!(figures(&chain)["opened"], 1);
    // (Once: the same press again is of nothing.)
    press(id_of(100, &one));
    assert_eq!(figures(&chain)["opened"], 1);
    Ok(())
}

/// WHAT A PUSH SERVICE SAYS, BY ITS KIND. 404 is "gone" as 410 is. 5xx
/// is the service asking to be left alone: for as long as it says and a
/// minute at the least, a minute longer after each in a row; the
/// device's turn is given back and what waited waits again. A redirect is no delivery: the wake-up failed
/// for what it is, it is not repeated (what it was for is given when
/// the device next asks), and so many in a row end the device. (Nothing
/// coming back at all:
/// `a_wake_up_that_cannot_leave_ends_no_hand_over_and_is_counted`.)
#[psibase::test_case(packages("Tokens"))]
fn what_a_push_service_says_is_taken_by_its_kind(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "nowHour": 100, "tries": 3 } })),
    );
    let say = |chain: &Chain, status: u16, retry_after: u32| {
        operator(
            chain,
            "POST",
            "/test",
            Some(json!({ "status": status, "retryAfter": retry_after })),
        );
    };
    let gone = |chain: &Chain, device: &str| {
        let reply = ask(
            chain,
            "POST",
            "/pending",
            Some(json!({})),
            &[as_device(device, &secret)],
        );
        reply.status == 410
    };

    // 404: gone.
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        WALLET,
    );
    say(&chain, 404, 0);
    hand(&chain, 100, vec![event(WALLET, 0, &[ALICE], b"one")]);
    assert_eq!(figures(&chain)["gone"], 1);
    assert!(gone(&chain, &device));
    // (That address never took a wake-up: the account's next such
    // address is not tried for a minute.)
    later(&chain, &mut skew, 61_000);

    // 503 that says no time: a minute. The turn is given back; what
    // waited waits again; nothing goes to that service meanwhile.
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-2"),
        &secret,
        WALLET,
    );
    say(&chain, 503, 0);
    let at = now(&chain);
    hand(&chain, 101, vec![event(WALLET, 0, &[ALICE], b"two")]);
    assert_eq!(figures(&chain)["refused"], 1);
    let state = test(&chain);
    let row = &state["devices"][0];
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(row["sending"], 0, "{row}");
    assert_eq!(row["tokens"], 10, "{row}");
    let look = row["look"].as_u64().unwrap();
    assert!(look >= at + 60_000 && look <= at + 70_000, "{row}");
    assert_eq!(state["notices"][0]["woken"], false);
    let tried = sent(&chain).len();
    say(&chain, 500, 30);
    later(&chain, &mut skew, 59_000);
    assert_eq!(sent(&chain).len(), tried);
    // 500 that says half a minute, the second refusal in a row: two
    // minutes, the least after two (the time it says is shorter).
    later(&chain, &mut skew, 2_000);
    assert_eq!(sent(&chain).len(), tried + 1);
    assert_eq!(figures(&chain)["refused"], 2);
    say(&chain, 201, 0);
    later(&chain, &mut skew, 117_000);
    assert_eq!(sent(&chain).len(), tried + 1);
    later(&chain, &mut skew, 4_000);
    assert_eq!(sent(&chain).len(), tried + 2);
    assert_eq!(figures(&chain)["delivered"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);

    // A redirect, three times where three is the operator's number: each
    // is a failure, none is repeated, and the device is given up.
    say(&chain, 301, 0);
    let failed = |chain: &Chain| figures(chain)["failed"].as_u64().unwrap();
    let base = failed(&chain);
    let tried = sent(&chain).len();
    hand(&chain, 110, vec![event(WALLET, 0, &[ALICE], b"three")]);
    assert_eq!(failed(&chain), base + 1);
    assert_eq!(sent(&chain).len(), tried + 1);
    let state = test(&chain);
    assert_eq!(state["devices"][0]["failed"], 1, "{state}");
    assert_eq!(state["devices"][0]["sending"], 0, "{state}");
    // (Not repeated: what it was for stays as sent, for the device to ask.)
    assert_eq!(state["notices"][0]["woken"], true, "{state}");
    later(&chain, &mut skew, 3_600_000);
    assert_eq!(sent(&chain).len(), tried + 1);
    hand(&chain, 111, vec![event(WALLET, 0, &[ALICE], b"four")]);
    assert_eq!(failed(&chain), base + 2);
    assert!(!gone(&chain, &device));
    // (It asked just now: the count of failures in a row begins again.)
    assert_eq!(test(&chain)["devices"][0]["failed"], 0);
    for n in 0..3u32 {
        hand(
            &chain,
            120 + n,
            vec![event(WALLET, 0, &[ALICE], &n.to_le_bytes())],
        );
        later(&chain, &mut skew, 200_000);
    }
    assert_eq!(failed(&chain), base + 5);
    assert!(gone(&chain, &device));
    Ok(())
}

/// ONLY THE NODE'S SERVICES CALL WHAT IS THEIRS: the timer's calls are
/// the timer service's, a push service's answer and a request are the
/// HTTP service's. Anybody else, an account, this service itself or the
/// other of the two, is refused before anything is read.
#[psibase::test_case(packages("Tokens"))]
fn only_the_node_s_services_call_what_is_theirs(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    set_up(&mut chain);
    let timer = account!("x-timer");
    let http = account!("x-http");
    let reply = HttpReply {
        status: 201,
        contentType: String::new(),
        body: Vec::new().into(),
        headers: Vec::new(),
    };
    let request = HttpRequest {
        host: AT.into(),
        method: "GET".into(),
        target: "/key".to_string().into(),
        contentType: String::new(),
        headers: Vec::new(),
        body: Vec::new().into(),
    };
    let calls: Vec<(MethodNumber, Vec<u8>, AccountNumber)> = vec![
        (method!("onAsk"), psio::to_pssz(&(0u64,)), timer),
        (method!("onTimer"), psio::to_pssz(&(0u64,)), timer),
        (
            method!("onPush"),
            psio::to_pssz(&(7i32, reply.clone())),
            http,
        ),
        (
            method!("onFail"),
            psio::to_pssz(&(7i32, Some(reply.clone()))),
            http,
        ),
        (
            method!("serveSys"),
            psio::to_pssz(&(request.clone(), None::<i32>)),
            http,
        ),
    ];
    for (method, args, whose) in calls {
        for sender in [ALICE, AccountNumber::new(0), Wrapper::SERVICE, timer, http] {
            let trace = chain.run_action(
                RunMode::RPC,
                false,
                Action {
                    sender,
                    service: Wrapper::SERVICE,
                    method,
                    rawData: args.clone().into(),
                },
            );
            if sender == whose {
                assert!(
                    trace.error.is_none(),
                    "{method} {sender}: {:?}",
                    trace.error
                );
            } else {
                assert!(
                    format!("{:?}", trace.error).contains("Wrong sender"),
                    "{method} from {sender}: {:?}",
                    trace.error
                );
            }
        }
    }
    Ok(())
}

// ---- the second review: what never left, who goes last, who arranges, where a schema is read ----

/// Moves the service's clock as `later` does, WITHOUT the look the test's
/// door makes after: for a test whose looks may end in a wake-up that
/// cannot leave, and which makes them itself.
fn moved(chain: &Chain, skew: &mut u64, ms: u64) {
    *skew += ms;
    operator(
        chain,
        "POST",
        "/test",
        Some(json!({ "skewMs": ahead(*skew), "look": false })),
    );
}

/// One look, and whether it ended where a wake-up was sent (a simulated
/// node opens no socket). A look that ends of anything else fails the test.
fn look_ends(chain: &Chain) -> bool {
    let look = look_once(chain);
    if look.error.is_none() {
        return false;
    }
    let error = format!("{:?}", look.error);
    assert!(error.contains("Failed to open socket"), "{error}");
    true
}

/// A WAKE-UP THAT NEVER LEFT THE NODE IS THE NODE'S FAILURE: no device is
/// given up for it and no app is charged for it, however long it lasts.
/// The node has no way out for a quarter of an hour (no socket opens to
/// the push service) with a notice waiting: the wake-up is tried at once
/// and about 2, 5, 9 and 14 minutes on, and found not to have left a
/// minute after each (at about 1, 3, 6, 10 and 15 minutes). The device
/// and what waits for it stay; nothing is counted against the device, the
/// app or the push service's minute; each try is counted as one that did
/// not leave; and when the node has its way out again the wake-up goes.
#[psibase::test_case(packages("Tokens"))]
fn a_wake_up_that_never_left_gives_no_device_up_and_charges_no_app(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "closed": "fcm.googleapis.com" })),
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(ghost, 0, &[ALICE], b"one")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let usage =
        |chain: &Chain| operator(chain, "GET", "/usage?account=alice", None)["apps"][0].clone();

    // A LOOK A MINUTE, FOR SIXTEEN MINUTES. The looks that end are those
    // that send.
    let mut tried: Vec<u32> = Vec::new();
    for minute in 0..=16u32 {
        if minute > 0 {
            moved(&chain, &mut skew, 60_001);
        }
        if look_ends(&chain) {
            tried.push(minute);
        }
    }
    assert_eq!(tried, [0, 2, 5, 9, 14]);
    let state = test(&chain);
    let app = usage(&chain);
    let devices = state["devices"].as_array().unwrap();
    let waiting = state["notices"].as_array().unwrap();
    assert!(
        devices.len() == 1 && waiting.len() == 1 && app["hour"] == 0,
        "after five wake-ups that never left the node (found at about 1, 3, 6, 10 and 15 \
         minutes): {} of 1 device is left and {} of 1 notice, and the app's hour is charged \
         {} wake-ups",
        devices.len(),
        waiting.len(),
        app["hour"]
    );
    let row = &devices[0];
    let at = state["now"].as_u64().unwrap();
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(row["sending"], 0, "{row}");
    assert_eq!(row["tokens"], 10, "{row}");
    assert_eq!(row["unanswered"], 5, "{row}");
    // (Left alone a minute longer after each: five minutes after the fifth.)
    let hold = row["hold"].as_u64().unwrap();
    assert!(hold > at + 3 * 60_000 && hold <= at + 5 * 60_000, "{row}");
    assert_eq!(waiting[0]["woken"], false);
    assert_eq!(app["day"], 0, "{app}");
    assert_eq!(app["sent"], 0, "{app}");
    assert_eq!(app["held"], false, "{app}");
    let day = figures(&chain);
    assert_eq!(day["wakes"], 5, "{day}");
    assert_eq!(day["notLeft"], 5, "{day}");
    assert_eq!(day["failed"], 0, "{day}");
    assert_eq!(day["delivered"], 0, "{day}");
    let services = operator(&chain, "GET", "/figures", None)["services"].clone();
    assert_eq!(services[0]["minute"], 0, "{services}");

    // THE NODE HAS ITS WAY OUT AGAIN: at the device's next time the
    // wake-up goes, and the first answer ends the count of those that
    // did not leave.
    operator(&chain, "POST", "/test", Some(json!({ "closed": "" })));
    assert!(sent(&chain).is_empty());
    later(&chain, &mut skew, 5 * 60_000);
    assert_eq!(sent(&chain).len(), 1);
    let day = figures(&chain);
    assert_eq!(day["delivered"], 1, "{day}");
    assert_eq!(day["notLeft"], 5, "{day}");
    let row = test(&chain)["devices"][0].clone();
    assert_eq!(row["unanswered"], 0, "{row}");
    assert_eq!(row["failed"], 0, "{row}");
    let app = usage(&chain);
    assert_eq!(app["hour"], 1, "{app}");
    assert_eq!(app["sent"], 1, "{app}");
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    Ok(())
}

/// A DEVICE NO PUSH SERVICE EVER ANSWERED FOR IS SENT TO LAST, AND ONE A
/// LOOK: a send must not be able to end the look for the others. Three
/// accounts' devices that a push service answered for, and a new device
/// of a fourth account whose address passes for a push service's and
/// opens no socket (here its wake-up ends the look). Its event comes
/// first, so it is the device that waits longest: the three are sent to
/// in that look all the same. Removed and registered again, twice (a
/// quarter of an hour apart: sooner, her account's address is not tried
/// at all, `a_dead_address_removed_and_registered_again_is_tried_no_sooner`):
/// the three are never kept waiting. And two such devices at once, of two
/// accounts, are sent to one a look, with a look arranged for each; a
/// second one of the same account waits for the first.
#[psibase::test_case(packages("Tokens"))]
fn a_new_device_whose_wake_up_ends_the_look_keeps_no_other_waiting(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const DEAD: &str = "nobody.notify.windows.com";
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let carol = account!("carol");
    let mallory = account!("mallory");
    let trent = account!("trent");
    for who in [carol, mallory, trent] {
        chain.new_account(who).unwrap();
    }
    chain.start_block();
    let carol_s = chain.login(carol, Wrapper::SERVICE).unwrap();
    let mallory_s = chain.login(mallory, Wrapper::SERVICE).unwrap();
    let trent_s = chain.login(trent, Wrapper::SERVICE).unwrap();
    let mut skew = 0;
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "nowHour": 100 } })),
    );
    let three = [ALICE, BOB, carol];
    for (token, name) in [
        (&people.alice, "alice-1"),
        (&people.bob, "bob-1"),
        (&carol_s, "carol-1"),
    ] {
        register(&chain, token, &format!("{FCM}{name}"), &secret, ghost);
    }
    // A push service answers for each of the three.
    hand(&chain, 100, vec![event(ghost, 0, &three, b"first")]);
    assert_eq!(sent(&chain).len(), 3);
    assert_eq!(figures(&chain)["delivered"], 3);

    operator(&chain, "POST", "/test", Some(json!({ "closed": DEAD })));
    let hand_now = |chain: &Chain, block: u32, readers: &[AccountNumber]| {
        let trace = hand_as(
            chain,
            AccountNumber::new(0),
            block,
            now(chain),
            vec![event(ghost, 0, readers, &block.to_le_bytes())],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
    };
    for round in 0..3u32 {
        // (Her account's addresses that never took a wake-up are left
        // alone after each that was not taken, a quarter of an hour at
        // most.)
        moved(&chain, &mut skew, 16 * 60_000);
        let hers = register(
            &chain,
            &mallory_s,
            &format!("https://{DEAD}/w/1"),
            &secret,
            ghost,
        );
        // Hers first: her device is the one that is due longest.
        hand_now(&chain, 110 + 2 * round, &[mallory]);
        wait_ms(2);
        hand_now(&chain, 111 + 2 * round, &three);
        let before = sent(&chain).len();
        assert!(look_ends(&chain), "round {round}");
        assert_eq!(
            sent(&chain).len() - before,
            3,
            "round {round}: of the three devices a push service answered for, so many were \
             sent to in the look that a new device's wake-up ended"
        );
        // She removes it, and registers it again.
        ok(ask(
            &chain,
            "DELETE",
            &format!("/devices/{hers}"),
            None,
            &[bearer(&mallory_s)],
        ));
    }
    assert_eq!(figures(&chain)["delivered"], 12);

    // TWO SUCH DEVICES AT ONCE, OF TWO ACCOUNTS: one a look, and a look
    // is arranged for each. THE NODE'S TIMER makes the looks here, not
    // the test.
    moved(&chain, &mut skew, 16 * 60_000);
    let mut hers: Vec<String> = Vec::new();
    for (n, token) in [(1, &mallory_s), (2, &trent_s)] {
        hers.push(register(
            &chain,
            token,
            &format!("https://{DEAD}/w/{n}"),
            &secret,
            ghost,
        ));
    }
    let before = sent(&chain).len();
    hand_now(&chain, 120, &[mallory, trent, ALICE, BOB, carol]);
    let state = test(&chain);
    let at = state["now"].as_u64().unwrap();
    let soon = state["looks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|look| look.as_u64().unwrap() <= at + 1_000)
        .count();
    assert!(soon >= 2, "{}", state["looks"]);
    let mut ended = 0;
    for _ in 0..8 {
        ended += usize::from(timer_turn(&chain).error.is_some());
        wait_ms(5);
    }
    assert_eq!(ended, 2);
    assert_eq!(sent(&chain).len() - before, 3);
    let state = test(&chain);
    for row in state["devices"].as_array().unwrap() {
        let new = hers.iter().any(|id| row["device"] == id.as_str());
        assert_eq!(row["sending"].as_u64().unwrap() != 0, new, "{row}");
    }

    // A SECOND SUCH DEVICE OF THE SAME ACCOUNT WAITS FOR THE FIRST: while
    // what became of the wake-up for her first address is not in, her
    // second is not sent to (a minute from when the first was decided).
    let second = register(
        &chain,
        &mallory_s,
        &format!("https://{DEAD}/w/3"),
        &secret,
        ghost,
    );
    hand_now(&chain, 121, &[mallory]);
    assert!(!look_ends(&chain));
    let state = test(&chain);
    let row = state["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["device"] == second.as_str())
        .unwrap();
    assert_eq!(row["sending"], 0, "{row}");
    let kept = state["unproven"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["account"] == "mallory")
        .unwrap();
    assert_eq!(
        row["look"].as_u64().unwrap(),
        kept["trying"].as_u64().unwrap() + 60_000,
        "{row} {kept}"
    );
    Ok(())
}

/// ONLY A REQUEST OF SOMEBODY THAT IS NOT A READING ARRANGES A LOOK, WITH
/// NOTIFICATIONS ON. A device is due and no look is arranged for now (the
/// one the hand-over arranged is more than a second old): whoever
/// arranges, arranges one. A request that proves nobody (the key, a
/// page's question, a door with no proof or a wrong one, a page a door is
/// not for) arranges none: nobody buys a timer of the node's by asking.
/// A reading (a GET) arranges none either, whoever reads: the operator's
/// own and this test's reads change nothing. A request that passed a
/// door's check and is not a GET arranges it.
#[psibase::test_case(packages("Tokens"))]
fn only_a_request_of_somebody_that_is_no_reading_arranges_a_look(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(ghost, 0, &[ALICE], b"one")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let looks = |chain: &Chain| test(chain)["looks"].as_array().unwrap().len();
    let arranged = looks(&chain);
    assert!(arranged > 0);
    let state = test(&chain);
    assert!(
        state["devices"][0]["look"].as_u64().unwrap() <= state["now"].as_u64().unwrap(),
        "{state}"
    );

    // READINGS OF SOMEBODY, more than a second after the hand-over: the
    // operator's (this test's own among them) and a person's.
    wait_ms(1_100);
    for door in [
        "/figures",
        "/usage?account=alice",
        "/apps?app=ghost",
        "/config",
    ] {
        operator(&chain, "GET", door, None);
    }
    ok(ask(
        &chain,
        "GET",
        "/devices",
        None,
        &[bearer(&people.alice)],
    ));
    let read = looks(&chain);
    // REQUESTS OF NOBODY, a second on.
    wait_ms(1_100);
    let home = ("Origin", "https://home.psibase.io".to_string());
    let app_page = ("Origin", "https://tokens.psibase.io".to_string());
    let wrong = as_device(&device, &[2u8; 32]);
    let its_door = format!("/devices/{device}");
    let nobody: Vec<(&str, &str, Vec<(&str, String)>, u16)> = vec![
        ("GET", "/key", vec![], 200),
        ("OPTIONS", "/pending", vec![home.clone()], 200),
        ("POST", "/pending", vec![], 401),
        ("POST", "/pending", vec![wrong.clone()], 401),
        ("POST", "/have", vec![wrong.clone()], 401),
        ("POST", "/opened", vec![], 401),
        ("POST", "/devices", vec![bearer("not-a-token")], 401),
        ("GET", "/devices", vec![], 401),
        ("DELETE", &its_door, vec![wrong.clone()], 401),
        (
            "POST",
            "/pending",
            vec![app_page.clone(), as_device(&device, &secret)],
            403,
        ),
        ("POST", "/config", vec![app_page.clone()], 403),
        ("GET", "/pending", vec![as_device(&device, &secret)], 405),
    ];
    for (method, door, headers, status) in &nobody {
        let body = (*method == "POST").then(|| json!({}));
        let reply = ask(&chain, method, door, body, headers);
        assert_eq!(reply.status, *status, "{method} {door}");
    }
    let asked = looks(&chain);
    assert_eq!(
        (read - arranged, asked - read),
        (0, 0),
        "looks arranged with a device due and none for now: by six readings of somebody, \
         and by {} requests of nobody",
        nobody.len()
    );
    // A REQUEST OF SOMEBODY THAT IS NOT A READING: the device says what
    // it has, which is nothing. The device is still due: a look for now.
    ok(ask(
        &chain,
        "POST",
        "/have",
        Some(json!({ "ids": [] })),
        &[as_device(&device, &secret)],
    ));
    let state = test(&chain);
    let at = state["now"].as_u64().unwrap();
    let all = state["looks"].as_array().unwrap();
    assert!(all.len() > asked, "{all:?}");
    assert!(
        all.iter()
            .any(|look| look.as_u64().unwrap() + 1_000 > at && look.as_u64().unwrap() <= at),
        "{all:?} at {at}"
    );
    Ok(())
}

/// NO SCHEMA IS READ IN THE HAND-OVER OF A BLOCK. Whether a server words
/// notices is read from the chain's package service when the app is
/// asked, in the timer's call that asks that one app and under that app's
/// own time. Here the package service dies whenever it is asked (its code
/// is replaced by code that has no such action): no hand-over dies of it,
/// every app's notices of the block are kept, the read ends the one call
/// that asks each app and is counted as that app's dead call, the notices
/// go with their apps' names, and nothing is read again within the hour.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn a_schema_is_read_when_its_app_is_asked_and_a_read_that_dies_ends_that_call(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::setcode::Wrapper as SetCode;

    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "nowHour": 100 } })),
    );
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    turn_on(&chain, &people.alice, &device, WALLET, true);
    // The package service's code is the test app's from here on: it has
    // no `getSchema`, and a call of it dies.
    let packages = account!("packages");
    let row: CodeRow = chain
        .kv_get(DbId::Native, &code_key(NTF))
        .unwrap()
        .expect("the test app has code");
    let code: CodeByHashRow = chain
        .kv_get(
            DbId::Native,
            &code_by_hash_key(&row.codeHash, row.vmType, row.vmVersion),
        )
        .unwrap()
        .expect("the test app's code is kept");
    SetCode::push_from(&chain, packages)
        .setCode(packages, 0, 0, code.inflatedSize, code.code.clone().into())
        .get()?;
    chain.start_block();

    let both = |n: u8| {
        vec![
            event(NTF, 0, &[ALICE], &[b'p', b'a', b'i', b'd', b' ', b'0' + n]),
            event(WALLET, 0, &[ALICE], &[b't', n]),
        ]
    };
    let trace = hand_as(&chain, AccountNumber::new(0), 100, now(&chain), both(1));
    assert!(
        trace.error.is_none(),
        "the hand-over of a block died of the read of an app's schema: {:?}",
        trace.error
    );
    let day = figures(&chain);
    assert_eq!(day["kept"], 2, "{day}");
    assert_eq!(day["schemaReads"], 0, "{day}");
    assert!(asking(&chain));
    // The timer's calls: one app a call. Each app's read dies in the
    // call that asks it; the call after finds that out and tells its
    // notice without words.
    let mut died = 0;
    for _ in 0..5 {
        died += usize::from(ask_once(&chain).error.is_some());
    }
    assert_eq!(died, 2);
    assert!(!asking(&chain));
    look_once(&chain);
    assert_eq!(sent(&chain).len(), 1);
    let given = notices(&pending(&chain, &device, &secret));
    assert_eq!(given.len(), 2, "{given:?}");
    for (one, app) in given.iter().zip([NTF, WALLET]) {
        assert_eq!(one["title"], app.to_string().as_str());
        assert_eq!(one["text"], "New activity");
    }
    let day = figures(&chain);
    assert_eq!(day["schemaReads"], 2, "{day}");
    assert_eq!(day["asked"], 2, "{day}");
    assert_eq!(day["askDied"], 2, "{day}");
    // Within the hour neither is looked up again: nothing waits for
    // either, and no call dies.
    let trace = hand_as(&chain, AccountNumber::new(0), 101, now(&chain), both(2));
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(!asking(&chain));
    let turn = ask_once(&chain);
    assert!(turn.error.is_none(), "{:?}", turn.error);
    let day = figures(&chain);
    assert_eq!(day["schemaReads"], 2, "{day}");
    assert_eq!(day["askDied"], 2, "{day}");
    assert_eq!(day["kept"], 4, "{day}");
    Ok(())
}

/// AN APP THAT REGISTERS ANOTHER SERVER BUYS NO READ OF A SCHEMA: a
/// server's schema is read at most once an hour for an app, whatever
/// server the app names meanwhile. An app that names another server in
/// each of six blocks: one read. While the server it names is not the
/// one that was looked up, the app is not asked and its notice names the
/// app; while it is, the app is asked as before.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn an_app_that_changes_its_server_each_block_buys_no_read_of_a_schema(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::http_server::Wrapper as HttpServer;

    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "oneByOne": 20, "nowHour": 100 } })),
    );
    let flips = account!("flips");
    chain.new_account(flips).unwrap();
    chain.start_block();
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        flips,
    );
    let mut titles: Vec<String> = Vec::new();
    for block in 0..6u32 {
        // The test app's server (it words notices), then the app itself
        // (it published no schema), and so on.
        let server = if block % 2 == 0 { NTF } else { flips };
        HttpServer::push_from(&chain, flips)
            .registerServer(server)
            .get()?;
        chain.start_block();
        let trace = hand_as(
            &chain,
            AccountNumber::new(0),
            100 + block,
            now(&chain),
            vec![event(
                flips,
                0,
                &[ALICE],
                format!("paid {block}").as_bytes(),
            )],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
        ask_apps(&chain);
        look_once(&chain);
        let given = notices(&pending(&chain, &device, &secret));
        assert_eq!(given.len(), 1, "{given:?}");
        titles.push(given[0]["title"].as_str().unwrap().to_string());
    }
    let reads = figures(&chain)["schemaReads"].as_u64().unwrap();
    assert_eq!(
        reads, 1,
        "an app that named another server in each of 6 blocks had a schema read so many times"
    );
    assert_eq!(
        titles,
        ["Paid 0", "flips", "Paid 2", "flips", "Paid 4", "flips"]
    );
    Ok(())
}

/// OF THE APPS WHOSE NOTICES WAIT FOR WORDS, THE ONE ASKED LONGEST AGO IS
/// ASKED NEXT: one app a call, and an app that was just asked is not
/// asked again before another that waits is asked once, whichever of
/// their notices is the older.
#[psibase::test_case(packages("Tokens", "XNotifyTest"))]
fn of_the_apps_that_wait_the_one_asked_longest_ago_is_asked_next(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::http_server::Wrapper as HttpServer;

    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "oneByOne": 20, "nowHour": 100 } })),
    );
    // A second app whose server is the test app's too.
    let second = account!("second");
    chain.new_account(second).unwrap();
    HttpServer::push_from(&chain, second)
        .registerServer(NTF)
        .get()?;
    chain.start_block();
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        NTF,
    );
    turn_on(&chain, &people.alice, &device, second, true);
    let hand_only = |chain: &Chain, block: u32, events: Vec<MarkedEvent>| {
        let trace = hand_as(chain, AccountNumber::new(0), block, now(chain), events);
        assert!(trace.error.is_none(), "{:?}", trace.error);
    };
    let turn = |chain: &Chain| {
        let turn = ask_once(chain);
        assert!(turn.error.is_none(), "{:?}", turn.error);
    };
    // The test app is asked, and has nothing more that waits.
    hand_only(&chain, 100, vec![event(NTF, 0, &[ALICE], b"paid 1")]);
    turn(&chain);
    assert!(!asking(&chain));
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    // Both have a notice that waits, the test app's the older in line.
    hand_only(
        &chain,
        101,
        vec![
            event(NTF, 0, &[ALICE], b"paid 2"),
            event(second, 0, &[ALICE], b"paid 3"),
        ],
    );
    let waits = |chain: &Chain| -> Vec<String> {
        test(chain)["notices"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|notice| notice["askBy"].as_u64() != Some(0))
            .map(|notice| notice["app"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(waits(&chain), ["ntf-app", "second"]);
    // One call: the app that was never asked, not the one just asked.
    turn(&chain);
    assert_eq!(waits(&chain), ["ntf-app"]);
    turn(&chain);
    assert!(!asking(&chain));
    let given = notices(&pending(&chain, &device, &secret));
    let titles: Vec<&str> = given
        .iter()
        .map(|one| one["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Paid 2", "Paid 3"]);
    Ok(())
}

/// A NOTICE GOES AT MOST A SECOND AFTER ITS TIME: a look that is not for
/// now is for the next whole second, and there is one for that second
/// whatever is arranged for the second after it. A notice due in fifteen
/// seconds, then one due about a second before it: each has the look of
/// its own second.
#[psibase::test_case(packages("Tokens"))]
fn a_look_is_in_the_second_after_its_time_whatever_is_arranged_after_it(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    let second = |at: u64| at.div_ceil(1000) * 1000;
    let hand_one = |chain: &Chain, number: u32, step: u8| -> u64 {
        let trace = hand_as(
            chain,
            AccountNumber::new(0),
            number,
            now(chain),
            vec![event(ghost, step, &[ALICE], &number.to_le_bytes())],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
        let state = test(chain);
        let notices = state["notices"].as_array().unwrap();
        notices.last().unwrap()["due"].as_u64().unwrap()
    };
    let first = hand_one(&chain, 100, 2);
    later(&chain, &mut skew, 9_000);
    let sooner = hand_one(&chain, 101, 1);
    assert!(sooner < first && first - sooner < 1_500, "{sooner} {first}");
    let state = test(&chain);
    let arranged: Vec<u64> = state["looks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|at| at.as_u64().unwrap())
        .collect();
    for due in [first, sooner] {
        assert!(
            arranged.contains(&second(due)),
            "no look in the second after {due}: {arranged:?}"
        );
    }
    assert_eq!(state["looksCounted"], arranged.len());
    Ok(())
}

/// WHAT ONE REQUEST CAN MAKE THE SERVICE ARRANGE IS BOUNDED, however many
/// devices wait: it arranges for the soonest eight times (each with the
/// two looks after it that it may need), and counts no row to do it.
/// Twenty devices, each to be looked at at a time of its own: one
/// request of somebody goes through arranging a look 24 times at most.
#[psibase::test_case(packages("Tokens"))]
fn a_request_arranges_for_the_soonest_few_times_however_many_wait(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    operator(
        &chain,
        "POST",
        "/config",
        Some(json!({ "limits": { "devices": 24 } })),
    );
    // Twenty devices of one account, each with an app of its own on
    // (apps nobody answers for), and for each a notice that can wait a
    // minute, a second after the one before.
    let apps: Vec<AccountNumber> = (0..20u8)
        .map(|n| {
            format!("app{}", (b'a' + n) as char)
                .parse::<AccountNumber>()
                .unwrap()
        })
        .collect();
    let mut devices: Vec<String> = Vec::new();
    for (n, app) in apps.iter().enumerate() {
        devices.push(register(
            &chain,
            &people.alice,
            &format!("{FCM}alice-{n}"),
            &secret,
            *app,
        ));
    }
    for (n, app) in apps.iter().enumerate() {
        later(&chain, &mut skew, 1_000);
        let trace = hand_as(
            &chain,
            AccountNumber::new(0),
            100 + n as u32,
            now(&chain),
            vec![event(*app, 4, &[ALICE], b"can wait")],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
        looks_now(&chain);
    }
    let state = test(&chain);
    let at = state["now"].as_u64().unwrap();
    let mut times: Vec<u64> = state["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["look"].as_u64().unwrap())
        .collect();
    times.sort();
    times.dedup();
    assert_eq!(times.len(), 20, "{times:?}");
    assert!(times[0] > at, "{times:?} at {at}");
    assert!(sent(&chain).is_empty());
    assert_eq!(
        state["looksCounted"],
        state["looks"].as_array().unwrap().len()
    );
    // One request of somebody that is no reading.
    let before = state["arranging"].as_u64().unwrap();
    ok(ask(
        &chain,
        "POST",
        "/have",
        Some(json!({ "ids": [] })),
        &[as_device(&devices[0], &secret)],
    ));
    let state = test(&chain);
    let went = state["arranging"].as_u64().unwrap() - before;
    assert!(
        (1..=24).contains(&went),
        "one request went through arranging a look {went} times, with 20 devices waiting"
    );
    assert_eq!(
        state["looksCounted"],
        state["looks"].as_array().unwrap().len()
    );
    Ok(())
}

// ---- the third review: the count of looks, a device removed with a wake-up on its way, whose failure a refusal is ----

/// A push service's row in the operator's figures.
fn service_row(chain: &Chain, name: &str) -> Value {
    operator(chain, "GET", "/figures", None)["services"]
        .as_array()
        .unwrap()
        .iter()
        .find(|service| service["service"] == name)
        .cloned()
        .unwrap_or(Value::Null)
}

/// What the node's HTTP service tells x-notify of a wake-up it sent on
/// `socket`: the push service's answer (`onPush`), or that none came
/// (`onFail`).
fn push_answer(chain: &Chain, socket: i32, status: Option<u16>) -> TransactionTrace {
    let reply = |status: u16| HttpReply {
        status,
        contentType: String::new(),
        body: Vec::new().into(),
        headers: Vec::new(),
    };
    let (method, data) = match status {
        Some(status) => (method!("onPush"), psio::to_pssz(&(socket, reply(status)))),
        None => (
            method!("onFail"),
            psio::to_pssz(&(socket, None::<HttpReply>)),
        ),
    };
    chain.run_action(
        RunMode::RPC,
        false,
        Action {
            sender: account!("x-http"),
            service: Wrapper::SERVICE,
            method,
            rawData: data.into(),
        },
    )
}

/// A WAKE-UP THE NODE'S HTTP SERVICE SAYS FAILED (`onFail`: no socket
/// opened, or nothing came back) IS SETTLED AT ONCE AS ONE THAT DID NOT
/// LEAVE: what it was charged is given back, what it was for waits again,
/// nothing is counted against the device, and its socket is forgotten.
/// (A simulated node opens no socket, so no answer comes by itself: the
/// test's door writes the socket's row, and the test makes the call the
/// node's HTTP service makes.)
#[psibase::test_case(packages("Tokens"))]
fn a_wake_up_the_node_says_failed_is_settled_at_once_and_charges_nobody(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "closed": "fcm.googleapis.com" })),
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(ghost, 0, &[ALICE], b"one")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(look_ends(&chain));
    let usage =
        |chain: &Chain| operator(chain, "GET", "/usage?account=alice", None)["apps"][0].clone();
    // On its way: decided and charged.
    let row = test(&chain)["devices"][0].clone();
    assert!(row["sending"].as_u64().unwrap() != 0, "{row}");
    assert_eq!(row["tokens"], 9, "{row}");
    assert_eq!(usage(&chain)["hour"], 1);
    assert_eq!(service_row(&chain, "fcm.googleapis.com")["minute"], 1);

    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "sending": { "socket": 7, "device": device }, "look": false })),
    );
    assert_eq!(test(&chain)["sendings"], 1);
    let at = now(&chain);
    let failed = push_answer(&chain, 7, None);
    assert!(failed.error.is_none(), "{:?}", failed.error);

    let state = test(&chain);
    let row = &state["devices"][0];
    assert_eq!(row["sending"], 0, "{row}");
    assert_eq!(row["unanswered"], 1, "{row}");
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(row["tokens"], 10, "{row}");
    let hold = row["hold"].as_u64().unwrap();
    assert!(hold >= at + 60_000 && hold <= at + 70_000, "{row} at {at}");
    assert_eq!(state["notices"][0]["woken"], false, "{state}");
    assert_eq!(state["sendings"], 0, "{state}");
    let app = usage(&chain);
    assert_eq!(app["hour"], 0, "{app}");
    assert_eq!(app["sent"], 0, "{app}");
    let day = figures(&chain);
    assert_eq!(day["notLeft"], 1, "{day}");
    assert_eq!(day["failed"], 0, "{day}");
    assert_eq!(service_row(&chain, "fcm.googleapis.com")["minute"], 0);
    // An answer that comes on that socket after is nobody's.
    let late = push_answer(&chain, 7, Some(410));
    assert!(late.error.is_none(), "{:?}", late.error);
    assert_eq!(test(&chain)["devices"].as_array().unwrap().len(), 1);
    Ok(())
}
/// THE COUNT THAT IS KEPT OF THE LOOKS RIGHTS ITSELF FROM THE ROWS. Two
/// calls at once that arranged the same look would leave one row and a
/// count of two, and nothing took the one too many off again. (A
/// simulated node runs one call at a time: the test's door sets the count
/// as that leaves it, which is all that is shown of two calls at once.)
/// With the count at the cap and no look arranged, a hand-over arranges
/// the look its notice needs, and the count reads what the rows are; a
/// count at the cap with a few looks arranged makes none of them give
/// way; and a count that is too high below the cap is righted when no
/// look is left.
#[psibase::test_case(packages("Tokens"))]
fn a_count_of_looks_that_is_too_high_is_righted_from_the_rows(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    let looks = |chain: &Chain| -> Vec<u64> {
        test(chain)["looks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|at| at.as_u64().unwrap())
            .collect()
    };
    let counted = |chain: &Chain| test(chain)["looksCounted"].as_u64().unwrap();
    let count_as = |chain: &Chain, n: u64| {
        operator(
            chain,
            "POST",
            "/test",
            Some(json!({ "looksCounted": n, "look": false })),
        );
    };
    let hand_one = |chain: &Chain, number: u32, step: u8| {
        let trace = hand_as(
            chain,
            AccountNumber::new(0),
            number,
            now(chain),
            vec![event(ghost, step, &[ALICE], &number.to_le_bytes())],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
    };

    // THE COUNT AT THE CAP, AND NO LOOK ARRANGED.
    assert!(looks(&chain).is_empty());
    count_as(&chain, 256);
    assert_eq!(counted(&chain), 256);
    assert!(looks(&chain).is_empty());
    hand_one(&chain, 100, 0);
    let rows = looks(&chain).len() as u64;
    assert!(
        rows > 0 && counted(&chain) == rows,
        "with the count of looks at 256 and no look arranged, the hand-over of a notice for now \
         arranged {rows} looks, and the count reads {}",
        counted(&chain)
    );
    // The node's timer makes the look, and the device is woken.
    wait_ms(5);
    let turn = timer_turn(&chain);
    assert!(turn.error.is_none(), "{:?}", turn.error);
    assert_eq!(sent(&chain).len(), 1);

    // THE COUNT AT THE CAP, AND A FEW LOOKS ARRANGED: none gives way to
    // one that is sooner, and none is refused.
    let before = looks(&chain);
    assert!(!before.is_empty() && before.len() < 16, "{before:?}");
    let last = *before.last().unwrap();
    count_as(&chain, 256);
    hand_one(&chain, 101, 2);
    let after = looks(&chain);
    assert!(after.len() > before.len(), "{before:?} {after:?}");
    assert!(
        after.contains(&last),
        "with the count at 256 and {} looks arranged, the last of them gave way",
        before.len()
    );
    assert_eq!(counted(&chain), after.len() as u64);

    // TOO HIGH BELOW THE CAP: righted when no look is left.
    count_as(&chain, after.len() as u64 + 5);
    moved(&chain, &mut skew, 600_000);
    let look = look_once(&chain);
    assert!(look.error.is_none(), "{:?}", look.error);
    let left = looks(&chain);
    assert!(left.iter().all(|at| *at > now(&chain)), "{left:?}");
    moved(&chain, &mut skew, 3_600_000);
    let look = look_once(&chain);
    assert!(look.error.is_none(), "{:?}", look.error);
    // (The operator's own request, which moved the clock, arranged for
    // what was due then; the timer's call took every look that is over.)
    let left = looks(&chain);
    assert_eq!(counted(&chain), left.len() as u64, "{left:?}");
    Ok(())
}
/// The limits of an app that are not what a test of the push services'
/// side is about: out of the way.
fn no_app_limit(chain: &Chain, more: Value) {
    let mut limits = json!({ "nowHour": 1000, "nowDay": 1000, "appHour": 1000, "appDay": 1000 });
    for (name, value) in more.as_object().unwrap() {
        limits[name] = value.clone();
    }
    operator(chain, "POST", "/config", Some(json!({ "limits": limits })));
}

/// REMOVING A DEVICE SETTLES THE WAKE-UP THAT IS ON ITS WAY FOR IT, AND
/// REGISTERING IT AGAIN BUYS NO TRY. An account registers an address that
/// passes for a push service's and opens no socket, has an event told to
/// it, and removes the device once the wake-up is decided; every minute
/// of an hour. What the wake-up was charged is given back at the removal
/// (the push service's minute, the app's hour for the account); and the
/// account's addresses that never took a wake-up share one back-off, kept
/// for the account: a minute after the first that was not taken, a minute
/// longer after each, so the hour has 11 tries (in the minutes 0, 1, 3,
/// 6, 10, 15, 21, 28, 36, 45 and 55) and not 60.
#[psibase::test_case(packages("Tokens"))]
fn a_dead_address_removed_and_registered_again_is_tried_no_sooner(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const DEAD: &str = "nobody.notify.windows.com";
    set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let mallory = account!("mallory");
    chain.new_account(mallory).unwrap();
    chain.start_block();
    let mallory_s = chain.login(mallory, Wrapper::SERVICE).unwrap();
    no_app_limit(&chain, json!({}));
    operator(&chain, "POST", "/test", Some(json!({ "closed": DEAD })));
    let remove = |chain: &Chain, device: &str| {
        ok(ask(
            chain,
            "DELETE",
            &format!("/devices/{device}"),
            None,
            &[bearer(&mallory_s)],
        ));
    };
    let hand_hers = |chain: &Chain, block: u32| {
        let trace = hand_as(
            chain,
            AccountNumber::new(0),
            block,
            now(chain),
            vec![event(ghost, 0, &[mallory], &block.to_le_bytes())],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
    };

    let mut tried: Vec<u32> = Vec::new();
    let mut left_charged = 0u64;
    for minute in 0..60u32 {
        if minute > 0 {
            moved(&chain, &mut skew, 60_001);
        }
        let hers = register(
            &chain,
            &mallory_s,
            &format!("https://{DEAD}/w/1"),
            &secret,
            ghost,
        );
        hand_hers(&chain, 100 + minute);
        if look_ends(&chain) {
            tried.push(minute);
        }
        remove(&chain, &hers);
        left_charged += service_row(&chain, "notify.windows.com")["minute"]
            .as_u64()
            .unwrap_or(0);
    }
    let usage = operator(&chain, "GET", "/usage?account=mallory", None)["apps"][0].clone();
    assert!(
        tried == [0, 1, 3, 6, 10, 15, 21, 28, 36, 45, 55]
            && left_charged == 0
            && usage["hour"] == 0,
        "a dead address removed and registered again in every minute of an hour was sent to {} \
         times (in the minutes {tried:?}); its push service's minute was left charged after \
         {left_charged} of the 60 removals; the app's hour for the account reads {}",
        tried.len(),
        usage["hour"]
    );
    assert_eq!(usage["sent"], 0, "{usage}");
    // Each was counted as a wake-up nobody answered, against no device.
    let day = figures(&chain);
    assert_eq!(day["wakes"], 11, "{day}");
    assert_eq!(day["notLeft"], 11, "{day}");
    assert_eq!(day["failed"], 0, "{day}");
    // What is kept for the account: eleven in a row, and when the next
    // of its addresses that never took a wake-up may be tried.
    let state = test(&chain);
    let kept = &state["unproven"][0];
    assert_eq!(kept["account"], "mallory", "{state}");
    assert_eq!(kept["failed"], 11, "{kept}");
    let at = state["now"].as_u64().unwrap();
    let hold = kept["hold"].as_u64().unwrap();
    assert!(
        hold > at + 5 * 60_000 && hold <= at + 7 * 60_000,
        "{kept} at {at}"
    );

    // THE SOCKET A WAKE-UP'S ANSWER COMES ON IS FORGOTTEN WITH THE DEVICE
    // (a simulated node opens none: the test's door writes the row), and
    // an answer that comes for it after is nobody's.
    moved(&chain, &mut skew, 16 * 60_000);
    let hers = register(
        &chain,
        &mallory_s,
        &format!("https://{DEAD}/w/1"),
        &secret,
        ghost,
    );
    hand_hers(&chain, 200);
    assert!(look_ends(&chain));
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "sending": { "socket": 7, "device": hers }, "look": false })),
    );
    assert_eq!(test(&chain)["sendings"], 1);
    remove(&chain, &hers);
    assert_eq!(test(&chain)["sendings"], 0);
    let before = figures(&chain);
    let late = push_answer(&chain, 7, Some(403));
    assert!(late.error.is_none(), "{:?}", late.error);
    assert_eq!(figures(&chain), before);
    // (An hour after the last of them the count begins again.)
    assert_eq!(test(&chain)["unproven"][0]["failed"], 12);
    moved(&chain, &mut skew, 3_600_000 + 15 * 60_000);
    let hers = register(
        &chain,
        &mallory_s,
        &format!("https://{DEAD}/w/1"),
        &secret,
        ghost,
    );
    hand_hers(&chain, 201);
    assert!(look_ends(&chain));
    remove(&chain, &hers);
    assert_eq!(test(&chain)["unproven"][0]["failed"], 1);
    Ok(())
}
/// AN ADDRESS THAT NEVER TOOK A WAKE-UP AND IS REFUSED AS NOT THIS
/// NODE'S (401, 403) IS THE REGISTRANT'S FAILURE, where the push service
/// takes what this node signs for others: a browser subscribed under
/// another key, registered here, is refused at will. It counts toward
/// giving the device up like any other refusal of the address, whatever
/// the device asks meanwhile (an address that never took a wake-up proves
/// nothing by asking), and once given up it costs nothing more. Where
/// the push service has taken nothing of this node's under its key,
/// nobody can tell whose failure it is: the device is left alone ten
/// minutes and kept, and the account's back-off is what bounds the tries.
#[psibase::test_case(packages("Tokens"))]
fn an_address_that_never_took_a_wake_up_and_is_refused_is_given_up(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    let mallory = account!("mallory");
    chain.new_account(mallory).unwrap();
    chain.start_block();
    let mallory_s = chain.login(mallory, Wrapper::SERVICE).unwrap();
    no_app_limit(&chain, json!({ "tries": 3 }));
    let say = |chain: &Chain, status: u16| {
        operator(chain, "POST", "/test", Some(json!({ "status": status })));
    };
    let registered = |chain: &Chain, device: &str| {
        test(chain)["devices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["device"] == device)
    };
    let asks = |chain: &Chain, device: &str| {
        ask(
            chain,
            "POST",
            "/pending",
            Some(json!({})),
            &[as_device(device, &secret)],
        )
        .status
    };

    // The push service takes what this node signs: for bob's browser.
    register(&chain, &people.bob, &format!("{FCM}bob-1"), &secret, ghost);
    hand(&chain, 100, vec![event(ghost, 0, &[BOB], b"his")]);
    assert_eq!(figures(&chain)["delivered"], 1);

    // Hers is an address the service takes nothing of this node's for.
    let hers = register(
        &chain,
        &mallory_s,
        &format!("{FCM}mallory-1"),
        &secret,
        ghost,
    );
    say(&chain, 403);
    let base = sent(&chain).len();
    for round in 0..8u32 {
        hand(
            &chain,
            110 + round,
            vec![event(ghost, 0, &[mallory], &round.to_le_bytes())],
        );
        // (She asks what waits, as her page would.)
        asks(&chain, &hers);
        later(&chain, &mut skew, 16 * 60_000);
    }
    let tried = sent(&chain).len() - base;
    let still = registered(&chain, &hers);
    assert!(
        tried == 3 && !still,
        "an address that answered 403 from its first wake-up on, at a push service that takes \
         this node's wake-ups for others, was sent {tried} wake-ups in 8 tries a quarter of an \
         hour apart (3 give a device up here), and {}",
        if still {
            "is still registered"
        } else {
            "was given up"
        }
    );
    assert_eq!(asks(&chain, &hers), 410);
    let day = figures(&chain);
    assert_eq!(day["failed"], 3, "{day}");
    assert_eq!(day["denied"], 0, "{day}");

    // A PUSH SERVICE THAT HAS TAKEN NOTHING OF THIS NODE'S: whose failure
    // a refusal is, nobody can tell. Kept, left alone ten minutes, not
    // counted toward giving it up.
    let hers = register(
        &chain,
        &mallory_s,
        "https://web.push.apple.com/QEmallory",
        &secret,
        ghost,
    );
    let base = sent(&chain).len();
    hand(&chain, 130, vec![event(ghost, 0, &[mallory], b"again")]);
    for _ in 0..4 {
        later(&chain, &mut skew, 16 * 60_000);
    }
    assert_eq!(sent(&chain).len() - base, 5);
    assert!(registered(&chain, &hers));
    let state = test(&chain);
    let row = state["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["device"] == hers.as_str())
        .unwrap();
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(row["takenUnder"], Value::Null, "{row}");
    let day = figures(&chain);
    assert_eq!(day["denied"], 5, "{day}");
    assert_eq!(day["failed"], 3, "{day}");
    Ok(())
}

/// The operator replaces the key the node's wake-ups are signed with
/// (x-admin's doors for the vault: the next key is made, then it is the
/// key).
fn replace_key(chain: &Chain) {
    for step in ["prepare", "activate"] {
        let reply = chain
            .http(&HttpRequest {
                host: "x-admin.psibase.io".into(),
                method: "POST".into(),
                target: format!("/vault/{step}").into(),
                contentType: "application/json".into(),
                headers: Vec::new(),
                body: json!({ "label": "x-notify.vapid" })
                    .to_string()
                    .into_bytes()
                    .into(),
            })
            .unwrap();
        assert_eq!(
            reply.status,
            200,
            "{step}: {}",
            String::from_utf8_lossy(&reply.body)
        );
    }
}

/// A DEVICE THAT TOOK A WAKE-UP IS NOT GIVEN UP WHEN ITS PUSH SERVICE NO
/// LONGER TAKES WHAT THIS NODE SIGNS. The operator replaces the node's
/// key: the push service refuses (403) what the new key signs for a
/// browser that subscribed under the old one. That is the node's doing
/// and not the device's: however often, the device is kept and nothing
/// is counted against it or its app, and it is left alone ten minutes
/// each time. (The dock finds the new key and registers again.)
#[psibase::test_case(packages("Tokens"))]
fn a_device_that_took_a_wake_up_is_kept_when_the_node_s_key_is_replaced(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    no_app_limit(&chain, json!({ "tries": 2 }));
    let key = |chain: &Chain| ok(ask(chain, "GET", "/key", None, &[]))["key"].clone();
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    hand(&chain, 100, vec![event(ghost, 0, &[ALICE], b"one")]);
    assert_eq!(figures(&chain)["delivered"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    let usage =
        |chain: &Chain| operator(chain, "GET", "/usage?account=alice", None)["apps"][0].clone();
    let used = usage(&chain);

    let old = key(&chain);
    replace_key(&chain);
    assert_ne!(key(&chain), old);

    operator(&chain, "POST", "/test", Some(json!({ "status": 403 })));
    let base = sent(&chain).len();
    hand(&chain, 101, vec![event(ghost, 0, &[ALICE], b"two")]);
    for _ in 0..3 {
        later(&chain, &mut skew, 601_000);
    }
    // Four refusals, where two give a device up.
    assert_eq!(sent(&chain).len() - base, 4);
    let day = figures(&chain);
    assert_eq!(day["denied"], 4, "{day}");
    assert_eq!(day["failed"], 0, "{day}");
    let state = test(&chain);
    let row = &state["devices"][0];
    assert_eq!(row["device"], device.as_str(), "{state}");
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(state["notices"][0]["woken"], false, "{state}");
    assert_eq!(usage(&chain)["sent"], used["sent"]);
    // The signature the push service refused is the new key's.
    check_wake_up(
        &chain,
        sent(&chain).last().unwrap(),
        "https://fcm.googleapis.com",
    );

    // The browser subscribed again, under the new key: taken.
    operator(&chain, "POST", "/test", Some(json!({ "status": 201 })));
    later(&chain, &mut skew, 601_000);
    assert_eq!(figures(&chain)["delivered"], 2);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    Ok(())
}

/// A PUSH SERVICE THAT REFUSES FOR A TIME (429, 5xx) IS LEFT ALONE A
/// MINUTE AT THE LEAST, WHATEVER TIME IT SAYS, AND A MINUTE LONGER AFTER
/// EACH REFUSAL IN A ROW (a quarter of an hour at most; longer where it
/// says longer). `Retry-After: 0` is not "at once". So a service that
/// keeps refusing is sent 11 wake-ups in the first hour (in the minutes
/// 0, 1, 3, 6, 10, 15, 21, 28, 36, 45 and 55) and 4 an hour from then
/// on; nothing of it is counted against the device or its app; and the
/// first wake-up it takes ends the count.
#[psibase::test_case(packages("Tokens"))]
fn a_push_service_that_refuses_is_left_alone_a_minute_at_the_least_and_longer_each_time(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    no_app_limit(&chain, json!({}));
    let device = register(
        &chain,
        &people.alice,
        &format!("{FCM}alice-1"),
        &secret,
        ghost,
    );
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "status": 429, "retryAfterText": "0", "look": false })),
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(ghost, 0, &[ALICE], b"one")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    // One look, and whether a wake-up went in it.
    let goes = |chain: &Chain| {
        let before = sent(chain).len();
        let look = look_once(chain);
        assert!(look.error.is_none(), "{:?}", look.error);
        sent(chain).len() > before
    };

    // A LOOK A SECOND FOR 50 SECONDS FROM THE FIRST REFUSAL.
    let mut seconds: Vec<u32> = Vec::new();
    for second in 0..=50u32 {
        if second > 0 {
            moved(&chain, &mut skew, 1_000);
        }
        if goes(&chain) {
            seconds.push(second);
        }
    }
    assert!(
        seconds == [0],
        "a push service that answered 429 with `Retry-After: 0` was sent {} wake-ups in the 50 \
         seconds from the first (in the seconds {seconds:?})",
        seconds.len()
    );

    // A LOOK A MINUTE FOR THE REST OF THE HOUR, the service refusing all.
    let mut minutes: Vec<u32> = vec![0];
    moved(&chain, &mut skew, 10_001);
    for minute in 1..60u32 {
        if minute > 1 {
            moved(&chain, &mut skew, 60_000);
        }
        if goes(&chain) {
            minutes.push(minute);
        }
    }
    assert_eq!(minutes, [0, 1, 3, 6, 10, 15, 21, 28, 36, 45, 55]);
    let day = figures(&chain);
    assert_eq!(day["refused"], 11, "{day}");
    assert_eq!(day["failed"], 0, "{day}");
    // Nothing of it is the device's or the app's.
    let state = test(&chain);
    let row = &state["devices"][0];
    assert_eq!(row["failed"], 0, "{row}");
    assert_eq!(row["tokens"], 10, "{row}");
    assert_eq!(state["notices"][0]["woken"], false, "{state}");
    let usage = operator(&chain, "GET", "/usage?account=alice", None)["apps"][0].clone();
    assert_eq!(usage["sent"], 0, "{usage}");
    let service = service_row(&chain, "fcm.googleapis.com");
    assert_eq!(service["refusals"], 11, "{service}");

    // WHERE IT SAYS LONGER, THAT LONG. Eleven minutes after the eleventh
    // it says half an hour.
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "retryAfterText": "1800", "look": false })),
    );
    moved(&chain, &mut skew, 11 * 60_000);
    assert!(goes(&chain));
    moved(&chain, &mut skew, 29 * 60_000);
    assert!(!goes(&chain));

    // THE FIRST WAKE-UP IT TAKES ENDS THE COUNT: a refusal after it is a
    // minute's again.
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "status": 201, "retryAfterText": "", "look": false })),
    );
    moved(&chain, &mut skew, 60_001);
    assert!(goes(&chain));
    assert_eq!(figures(&chain)["delivered"], 1);
    assert_eq!(notices(&pending(&chain, &device, &secret)).len(), 1);
    assert_eq!(service_row(&chain, "fcm.googleapis.com")["refusals"], 0);
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "status": 503, "look": false })),
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        101,
        now(&chain),
        vec![event(ghost, 0, &[ALICE], b"two")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    assert!(goes(&chain));
    let at = now(&chain);
    let until = service_row(&chain, "fcm.googleapis.com")["refusedUntil"]
        .as_u64()
        .unwrap();
    assert!(
        until > at + 50_000 && until <= at + 60_000,
        "{until} at {at}"
    );
    Ok(())
}

/// A PUSH SERVICE THAT REFUSED IS TRIED WITH ONE WAKE-UP WHEN ITS TIME IS
/// OVER: while what became of that one is not in, no other goes to it.
/// (On a node the answers come after the look: without this, every
/// device that is due would be sent to before the first refusal is
/// back.) Here the one that tries cannot leave, so it stays on its way:
/// another device of the service is not sent to meanwhile, and is the
/// one that tries once the first is found not to have left.
#[psibase::test_case(packages("Tokens"))]
fn a_push_service_that_refused_is_tried_with_one_wake_up(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    no_app_limit(&chain, json!({}));
    let hand_now = |chain: &Chain, block: u32, reader: AccountNumber| {
        let trace = hand_as(
            chain,
            AccountNumber::new(0),
            block,
            now(chain),
            vec![event(ghost, 0, &[reader], &block.to_le_bytes())],
        );
        assert!(trace.error.is_none(), "{:?}", trace.error);
    };
    // Hers is a device the push service answered for; his is new.
    register(
        &chain,
        &people.alice,
        "https://a.notify.windows.com/w/1",
        &secret,
        ghost,
    );
    hand(&chain, 100, vec![event(ghost, 0, &[ALICE], b"first")]);
    assert_eq!(figures(&chain)["delivered"], 1);
    let his = register(
        &chain,
        &people.bob,
        "https://b.notify.windows.com/w/1",
        &secret,
        ghost,
    );
    // The service refuses hers for a minute.
    operator(&chain, "POST", "/test", Some(json!({ "status": 503 })));
    hand(&chain, 101, vec![event(ghost, 0, &[ALICE], b"second")]);
    assert_eq!(figures(&chain)["refused"], 1);
    // From here no socket opens to her host; the service takes his.
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "status": 201, "closed": "a.notify.windows.com", "look": false })),
    );
    hand_now(&chain, 102, BOB);
    moved(&chain, &mut skew, 60_001);
    // Hers is the one that tries, and it does not leave.
    let before = sent(&chain).len();
    assert!(look_ends(&chain));
    for second in 0..50 {
        if second > 0 {
            moved(&chain, &mut skew, 1_000);
        }
        let look = look_once(&chain);
        assert!(look.error.is_none(), "{:?}", look.error);
    }
    assert_eq!(
        sent(&chain).len() - before,
        0,
        "wake-ups sent to a push service that had refused, in the 50 seconds in which the one \
         that tries it was still on its way"
    );
    // A minute on hers is found not to have left, and his tries.
    moved(&chain, &mut skew, 12_000);
    for _ in 0..2 {
        let look = look_once(&chain);
        assert!(look.error.is_none(), "{:?}", look.error);
    }
    assert_eq!(sent(&chain).len() - before, 1);
    assert_eq!(figures(&chain)["delivered"], 2);
    assert_eq!(notices(&pending(&chain, &his, &secret)).len(), 1);
    assert_eq!(service_row(&chain, "notify.windows.com")["refusals"], 0);
    Ok(())
}

/// AN ACCOUNT'S ADDRESSES THAT NEVER TOOK A WAKE-UP GO ONE AT A TIME, AND
/// THE NEXT GOES AS SOON AS ONE IS TAKEN. On a node the answers come
/// after the look: a person's second new browser is put off while the
/// wake-up for the first is on its way (a minute at most). When a push
/// service takes the first, the second is looked at at once, and not a
/// minute after the first was decided: a person who turns notifications
/// on in two browsers is not kept waiting by the rule that bounds dead
/// addresses. (A simulated node opens no socket: the host is closed so
/// that the first wake-up stays on its way, the test's door writes its
/// socket's row, and the test makes the call the node's HTTP service
/// makes when the answer comes.)
#[psibase::test_case(packages("Tokens"))]
fn a_second_new_browser_of_an_account_goes_as_soon_as_the_first_is_taken(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    no_app_limit(&chain, json!({}));
    for n in 1..=2 {
        register(
            &chain,
            &people.alice,
            &format!("https://a.notify.windows.com/w/{n}"),
            &secret,
            ghost,
        );
    }
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "closed": "a.notify.windows.com", "look": false })),
    );
    let trace = hand_as(
        &chain,
        AccountNumber::new(0),
        100,
        now(&chain),
        vec![event(ghost, 0, &[ALICE], b"one")],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    // One of the two is sent to, and stays on its way; the other is put
    // off for as long as that may last.
    assert!(look_ends(&chain));
    let look = look_once(&chain);
    assert!(look.error.is_none(), "{:?}", look.error);
    let state = test(&chain);
    let rows = state["devices"].as_array().unwrap();
    let on_way = |row: &&Value| row["sending"].as_u64().unwrap() != 0;
    let first = rows.iter().find(on_way).expect("one is on its way");
    let second = rows.iter().find(|row| !on_way(row)).expect("one waits");
    let trying = state["unproven"][0]["trying"].as_u64().unwrap();
    assert_eq!(second["look"].as_u64().unwrap(), trying + 60_000, "{state}");
    assert!(sent(&chain).is_empty());

    // The push service takes the first (from here the host opens: the
    // stand-in answers 201).
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({
            "closed": "",
            "sending": { "socket": 7, "device": first["device"] },
            "look": false,
        })),
    );
    let taken = push_answer(&chain, 7, Some(201));
    assert!(taken.error.is_none(), "{:?}", taken.error);
    looks_now(&chain);
    let state = test(&chain);
    let wait = state["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["device"] == second["device"])
        .map(|row| {
            row["look"]
                .as_u64()
                .unwrap()
                .saturating_sub(state["now"].as_u64().unwrap())
        })
        .unwrap();
    assert!(
        sent(&chain).len() == 1,
        "when a push service took the wake-up for an account's first new browser, its second \
         was sent {} wake-ups in the looks arranged then, and is looked at again in {wait} ms",
        sent(&chain).len()
    );
    assert_eq!(sent(&chain)[0]["device"], second["device"]);
    assert_eq!(figures(&chain)["delivered"], 2);
    for row in test(&chain)["devices"].as_array().unwrap() {
        assert!(row["takenUnder"].is_u64(), "{row}");
    }
    Ok(())
}

// ---- the last read: an account's device that fails, and its new device ----

/// A device's row as the test's door shows it.
fn device_row(chain: &Chain, device: &str) -> Value {
    test(chain)["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["device"] == device)
        .cloned()
        .unwrap_or(Value::Null)
}

/// What is kept for an account of its addresses that never took a wake-up.
fn unproven_row(chain: &Chain, account: &str) -> Value {
    test(chain)["unproven"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["account"] == account)
        .cloned()
        .unwrap_or(Value::Null)
}

/// The wake-ups the test node wrote down for a device.
fn woken(chain: &Chain, device: &str) -> usize {
    sent(chain)
        .iter()
        .filter(|sent| sent["device"] == device)
        .count()
}

/// Registers an address until the device's number is below `other`'s
/// (`below`) or above it. A device's number is random, and it is the last
/// part of the order the devices are looked at in: a test of who goes
/// first has both orders, by this and not by luck. (A device that is
/// removed with no wake-up on its way counts nothing for its account.)
fn register_placed(
    chain: &Chain,
    token: &str,
    endpoint: &str,
    secret: &[u8; 32],
    app: AccountNumber,
    other: &str,
    below: bool,
) -> String {
    let number = |device: &str| wire::device_of_text(device).unwrap();
    loop {
        let device = register(chain, token, endpoint, secret, app);
        if (number(&device) < number(other)) == below {
            return device;
        }
        ok(ask(
            chain,
            "DELETE",
            &format!("/devices/{device}"),
            None,
            &[bearer(token)],
        ));
    }
}

/// An event of `app` told to `who` now, in a block of its own.
fn told(chain: &Chain, app: AccountNumber, who: AccountNumber, block: &mut u32) {
    let trace = hand_as(
        chain,
        AccountNumber::new(0),
        *block,
        now(chain),
        vec![event(app, 0, &[who], &block.to_le_bytes())],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error);
    *block += 1;
}

/// AN ACCOUNT'S DEAD DEVICE DOES NOT KEEP ITS NEW DEVICE FROM ITS FIRST
/// WAKE-UP. A person has a browser at an address no socket opens to (an
/// old one, or a push service that is gone), and events keep coming, one
/// a minute: its wake-ups do not leave, and the account's addresses that
/// never took a wake-up are left alone a minute longer after each. The
/// person turns notifications on in a second browser. It waits for the
/// account's back-off as the first does, so the two come due at the same
/// millisecond, each time: and THE ONE THAT WAS NEVER TRIED GOES FIRST,
/// whichever of the two numbers is lower. The new browser is woken when
/// the back-off that ran when it was registered is over (here two
/// minutes; a quarter of an hour at the most), and not kept behind the
/// dead one for as long as events come.
#[psibase::test_case(packages("Tokens"))]
fn an_account_s_dead_device_does_not_keep_its_new_device_waiting(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const DEAD: &str = "nobody.notify.windows.com";
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    let mut block = 100u32;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    no_app_limit(&chain, json!({}));
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "closed": DEAD, "look": false })),
    );
    // Both orders of the two devices' numbers, an account for each.
    for (who, token, below) in [(ALICE, &people.alice, false), (BOB, &people.bob, true)] {
        let name = who.to_string();
        let dead = register(
            &chain,
            token,
            &format!("https://{DEAD}/w/{name}"),
            &secret,
            ghost,
        );
        // FOUR MINUTES OF IT ALONE: sent to at once and two minutes on
        // (the looks that end are those that send), and found not to
        // have left a minute after each.
        let mut alone = 0;
        for minute in 0..=3 {
            if minute > 0 {
                moved(&chain, &mut skew, 60_001);
            }
            told(&chain, ghost, who, &mut block);
            alone += usize::from(look_ends(&chain));
        }
        assert_eq!(alone, 2, "{name}");
        // The device is left alone for as long as the account's
        // addresses that never took a wake-up are: two minutes from here.
        let kept = unproven_row(&chain, &name);
        assert_eq!(kept["failed"], 2, "{kept}");
        let hold = kept["hold"].as_u64().unwrap();
        assert_eq!(device_row(&chain, &dead)["hold"], hold, "{kept}");

        // THE NEW BROWSER, at an address a push service takes wake-ups
        // for. It waits for the account's back-off.
        let new = register_placed(
            &chain,
            token,
            &format!("{FCM}{name}-new"),
            &secret,
            ghost,
            &dead,
            below,
        );
        told(&chain, ghost, who, &mut block);
        assert!(!look_ends(&chain), "{name}");
        assert_eq!(device_row(&chain, &new)["look"], hold, "{name}");
        assert_eq!(woken(&chain, &new), 0, "{name}");

        // EVENTS KEEP COMING, one a minute for half an hour, and the
        // looks are made as they are arranged (one for each of the two).
        let mut first: Option<(u32, u64)> = None;
        let mut dead_tried = 0;
        for minute in 1..=30u32 {
            moved(&chain, &mut skew, 60_001);
            told(&chain, ghost, who, &mut block);
            for _ in 0..2 {
                dead_tried += usize::from(look_ends(&chain));
            }
            if first.is_none() && woken(&chain, &new) > 0 {
                first = Some((minute, now(&chain)));
            }
        }
        let order = match below {
            true => "below",
            false => "above",
        };
        assert!(
            first.is_some_and(|(_, at)| at <= hold + 61_000),
            "an account's new device (its number {order} the dead one's), registered while the \
             account's addresses that never took a wake-up were left alone for two minutes, got \
             its first wake-up {} in the half hour after, with an event a minute; the dead \
             device was sent to {dead_tried} times in that time",
            match first {
                Some((minute, _)) => format!("in minute {minute}"),
                None => "never".to_string(),
            }
        );
        assert!(device_row(&chain, &new)["takenUnder"].is_u64(), "{name}");
        // The dead one is still the account's, and still tried as the
        // back-off lets it.
        assert!(dead_tried >= 2, "{name}: {dead_tried}");
        assert_eq!(device_row(&chain, &dead)["takenUnder"], Value::Null);
        for device in [&dead, &new] {
            ok(ask(
                &chain,
                "DELETE",
                &format!("/devices/{device}"),
                None,
                &[bearer(token)],
            ));
        }
    }
    Ok(())
}

/// NOR DOES A DEVICE THAT IS ONLY EVER REFUSED. A person's browser is at
/// a push service that has taken nothing this node's key signed, and its
/// wake-ups are answered 403: nobody can tell whose failure that is, so
/// the device is kept, left alone ten minutes after each, and the
/// account's back-off bounds the tries (eleven of them here: from the
/// eleventh on the account is left alone longer than the device is). A
/// push service HAS answered for that device, and taken nothing: it does
/// not go before a device that is new, for that. The person's second
/// browser, registered then, is woken when the account's back-off is
/// over, whichever of the two numbers is lower; and the refused one is
/// tried after it, as before.
#[psibase::test_case(packages("Tokens"))]
fn an_account_s_refused_device_does_not_keep_its_new_device_waiting(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const DEAD: &str = "nobody.notify.windows.com";
    let people = set_up(&mut chain);
    let secret = [1u8; 32];
    let mut skew = 0;
    let mut block = 100u32;
    let mut socket = 100;
    // (An app nobody answers for: nothing waits for its words.)
    let ghost = account!("ghost");
    no_app_limit(&chain, json!({}));
    // (A simulated node opens no socket: the host is closed so that a
    // wake-up for it stays on its way, the test's door writes its
    // socket's row, and the test makes the call the node's HTTP service
    // makes when the push service's answer comes: 403.)
    operator(
        &chain,
        "POST",
        "/test",
        Some(json!({ "closed": DEAD, "look": false })),
    );
    let refuse = |chain: &Chain, device: &str, socket: &mut i32| {
        *socket += 1;
        operator(
            chain,
            "POST",
            "/test",
            Some(json!({ "sending": { "socket": *socket, "device": device }, "look": false })),
        );
        let answer = push_answer(chain, *socket, Some(403));
        assert!(answer.error.is_none(), "{:?}", answer.error);
    };
    // Both orders of the two devices' numbers, an account for each.
    for (who, token, below) in [(ALICE, &people.alice, false), (BOB, &people.bob, true)] {
        let name = who.to_string();
        let refused = register(
            &chain,
            token,
            &format!("https://{DEAD}/w/{name}"),
            &secret,
            ghost,
        );
        // ELEVEN WAKE-UPS, a quarter of an hour and more apart, each
        // answered 403.
        for round in 0..11 {
            if round > 0 {
                moved(&chain, &mut skew, 16 * 60_000);
            }
            told(&chain, ghost, who, &mut block);
            assert!(look_ends(&chain), "{name}: round {round}");
            refuse(&chain, &refused, &mut socket);
        }
        let kept = unproven_row(&chain, &name);
        assert_eq!(kept["failed"], 11, "{kept}");
        let hold = kept["hold"].as_u64().unwrap();
        let row = device_row(&chain, &refused);
        assert_eq!(row["failed"], 0, "{row}");
        assert_eq!(row["takenUnder"], Value::Null, "{row}");
        // (The device for ten minutes, the account for eleven.)
        assert!(row["hold"].as_u64().unwrap() < hold, "{row} {kept}");

        // THE NEW BROWSER, at an address a push service takes wake-ups
        // for. It waits for the account's back-off.
        let new = register_placed(
            &chain,
            token,
            &format!("{FCM}{name}-new"),
            &secret,
            ghost,
            &refused,
            below,
        );
        told(&chain, ghost, who, &mut block);
        assert!(!look_ends(&chain), "{name}");
        assert_eq!(device_row(&chain, &new)["look"], hold, "{name}");
        assert_eq!(woken(&chain, &new), 0, "{name}");

        // EVENTS KEEP COMING, one a minute for forty minutes.
        let mut first: Option<(u32, u64)> = None;
        let mut refused_tried = 0;
        for minute in 1..=40u32 {
            moved(&chain, &mut skew, 60_001);
            told(&chain, ghost, who, &mut block);
            for _ in 0..2 {
                if look_ends(&chain) {
                    refused_tried += 1;
                    refuse(&chain, &refused, &mut socket);
                }
            }
            if first.is_none() && woken(&chain, &new) > 0 {
                first = Some((minute, now(&chain)));
            }
        }
        let order = match below {
            true => "below",
            false => "above",
        };
        assert!(
            first.is_some_and(|(_, at)| at <= hold + 61_000),
            "an account's new device (its number {order} the refused one's), registered while \
             the account's addresses that never took a wake-up were left alone for eleven \
             minutes, got its first wake-up {} in the forty minutes after, with an event a \
             minute; the device that is answered 403 was sent to {refused_tried} times in that \
             time",
            match first {
                Some((minute, _)) => format!("in minute {minute}"),
                None => "never".to_string(),
            }
        );
        assert!(device_row(&chain, &new)["takenUnder"].is_u64(), "{name}");
        // The refused one is still the account's, and still tried as the
        // back-off lets it.
        assert!(refused_tried >= 2, "{name}: {refused_tried}");
        let row = device_row(&chain, &refused);
        assert_eq!(row["takenUnder"], Value::Null, "{row}");
        assert_eq!(row["failed"], 0, "{row}");
        for device in [&refused, &new] {
            ok(ask(
                &chain,
                "DELETE",
                &format!("/devices/{device}"),
                None,
                &[bearer(token)],
            ));
        }
    }
    Ok(())
}
