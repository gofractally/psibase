//! Another app asks the wallet to move the user's tokens (`request_payment`)
//! and the user decides in the wallet's own view (`request`, `decide`,
//! `decide_standing`): the rules, without a node and without a host. The
//! broker's messages are delivered by hand; the host's storage is a map.

mod played;

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args, Allowed};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{Connection, Page};
use tokens_client_plugin::__dispatcher as plugin;
use tokens_client_plugin::api::{self, Address, Limits};

const VIEW: &str = "tokens/view";

const SNAPSHOT: &str = r#"{"data":{
  "mine":{"edges":[{"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
    "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

fn sent() -> Vec<Envelope> {
    played::sent_where_every_name_is_registered(plugin)
        .into_iter()
        .filter(|e| !(e.to == HOST && e.method == "card_changed"))
        .collect()
}

/// The host's storage for persistent tables, as one device keeps it (NOT
/// kept apart by account: the plugin's own check is what is tested).
type Store = std::collections::BTreeMap<(String, Vec<u8>), Vec<u8>>;

/// Signs `user` in and answers the plugin's first questions.
fn enter(user: &str, store: &mut Store) {
    broker::login(plugin, user, "tokens", "c0ffee");
    let mut subscription = None;
    loop {
        let out = sent();
        if out.is_empty() {
            break;
        }
        for e in out {
            match e.method.as_str() {
                "table_range" => broker::reply(
                    plugin,
                    e.request,
                    OK,
                    psio::to_pssz(&Connection::<Vec<u8>>::default()),
                ),
                "subscribe" => subscription = Some(e.request),
                _ => {}
            }
        }
    }
    let update = host::Update {
        block: 40,
        answer: Some(HOLDINGS.with(|h| h.get()).as_bytes().to_vec()),
        events: vec![],
    };
    // (Entered a second time in one test, the plugin's subscription is the one it has.)
    if let Some(subscription) = subscription {
        broker::reply(
            plugin,
            subscription,
            psibase_client_plugin::envelope::NEXT,
            psio::to_pssz(&update),
        );
    }
    host_serves(store);
}

fn wallet_of_alice() -> Store {
    wallet_of_alice_with(SNAPSHOT)
}

/// The same, on a chain where alice's rows are `holdings` (the answer to
/// the wallet's query). The node answers nothing else until a test says
/// what ([`node_says`]).
fn wallet_of_alice_with(holdings: &'static str) -> Store {
    broker::reset();
    played::reset();
    HOLDINGS.with(|h| h.set(holdings));
    NODE.with(|node| node.borrow_mut().clear());
    let mut store = Store::new();
    enter("alice", &mut store);
    store
}

thread_local! {
    /// What the node answers the wallet's own query with, when it is entered.
    static HOLDINGS: std::cell::Cell<&'static str> = const { std::cell::Cell::new(SNAPSHOT) };
    /// THE PLAYED NODE: (what a query contains, the answer). A query that
    /// contains none of them is left unanswered, and the call that made
    /// it has no reply: a test fails on a read it did not expect.
    static NODE: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Every query the plugin made of the node, as text.
    static QUERIES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// From now on the node answers a query that contains `asked` with `answer`.
fn node_says(asked: &str, answer: &str) {
    NODE.with(|node| {
        let mut node = node.borrow_mut();
        node.retain(|(had, _)| had != asked);
        node.push((asked.to_string(), answer.to_string()));
    });
}

/// The queries made of the node since this was last asked.
fn queries() -> Vec<String> {
    QUERIES.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

/// What a terminal host answers when there is NOBODY to ask (no terminal
/// attached, or the asking terminal left): the kind is `needs-user`, never
/// a decline. Built by the library's own builder from its one constant
/// (`psibase_client_plugin::NO_TERMINAL`), as clpsi builds it; a module
/// reads it with `Error::is_no_terminal()`.
fn nobody_to_ask() -> String {
    let refusal = psibase_client_plugin::no_terminal("nobody is at a terminal to be asked");
    let read = psibase_client_plugin::Error::new(refusal.clone());
    assert!(
        read.is_no_terminal()
            && read.needed().is_none()
            && read.text().starts_with(psibase_client_plugin::NO_TERMINAL),
        "{refusal}"
    );
    refusal
}

thread_local! {
    /// Set: the host of this test has nobody to show a view to (`present`
    /// is answered with [`nobody_to_ask`]).
    static NOBODY_THERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Answers what the plugin asks of the host (storage, presenting, the
/// shared transaction) until it asks no more. Returns the rest.
fn host_serves(store: &mut Store) -> Vec<Envelope> {
    let mut rest = Vec::new();
    loop {
        let out = sent();
        if out.is_empty() {
            return rest;
        }
        for e in out {
            if e.to != HOST || e.in_reply_to.is_some() || e.request == 0 {
                rest.push(e);
                continue;
            }
            match e.method.as_str() {
                "table_get" => {
                    let get = psio::from_pssz::<args::table_get>(&e.body).unwrap();
                    broker::reply(
                        plugin,
                        e.request,
                        OK,
                        psio::to_pssz(&store.get(&(get.table, get.key)).cloned()),
                    );
                }
                "table_range" => {
                    let range = psio::from_pssz::<args::table_range>(&e.body).unwrap();
                    let mut rows = Connection::<Vec<u8>>::default();
                    for (n, ((_, _), value)) in store
                        .iter()
                        .filter(|((table, _), _)| *table == range.table)
                        .enumerate()
                    {
                        rows.edges.push(psibase_client_plugin::page::Edge {
                            node: value.clone(),
                            cursor: n.to_string(),
                        });
                    }
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&rows));
                }
                "table_apply" => {
                    // All, or (a condition fails) none: as a host does.
                    let writes = psio::from_pssz::<args::table_apply>(&e.body)
                        .unwrap()
                        .writes;
                    let holds = writes.iter().all(|w| {
                        !w.check
                            || store.get(&(w.table.clone(), w.key.clone())) == w.expect.as_ref()
                    });
                    if holds {
                        for write in writes {
                            match write.value {
                                Some(value) => store.insert((write.table, write.key), value),
                                None => store.remove(&(write.table, write.key)),
                            };
                        }
                    }
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&holds));
                }
                "query" => {
                    let query = String::from_utf8(
                        psio::from_pssz::<args::query>(&e.body)
                            .unwrap()
                            .request
                            .body,
                    )
                    .unwrap();
                    QUERIES.with(|q| q.borrow_mut().push(query.clone()));
                    let answer = NODE.with(|node| {
                        node.borrow()
                            .iter()
                            .find(|(asked, _)| query.contains(asked.as_str()))
                            .map(|(_, answer)| answer.clone())
                    });
                    match answer {
                        Some(answer) => broker::reply(
                            plugin,
                            e.request,
                            OK,
                            psio::to_pssz(&answer.into_bytes()),
                        ),
                        None => rest.push(e),
                    }
                }
                "present" if NOBODY_THERE.with(|nobody| nobody.get()) => {
                    broker::reply(plugin, e.request, ERROR, psio::to_pssz(&nobody_to_ask()));
                    rest.push(e);
                }
                "present" | "dismiss" | "dismiss_to" | "tx_add" | "tx_add_allowed" => {
                    broker::reply(plugin, e.request, OK, Vec::new());
                    rest.push(e);
                }
                _ => rest.push(e),
            }
        }
    }
}

fn asks(
    store: &mut Store,
    from: &str,
    method: &str,
    body: Vec<u8>,
) -> (Result<Vec<u8>, String>, Vec<Envelope>) {
    broker::request(plugin, from, 700, method, body);
    let out = host_serves(store);
    let reply = out
        .iter()
        .find(|e| e.in_reply_to == Some(700))
        .unwrap_or_else(|| panic!("no reply to {method}: {out:?}"))
        .clone();
    let result = if reply.method == OK {
        Ok(reply.body)
    } else {
        Err(psio::from_pssz::<String>(&reply.body).unwrap())
    };
    (result, out)
}

/// What an app asks for: `amount` of token 1 from the user's balance to
/// `to`'s, into its transaction 7.
struct Buy {
    amount: &'static str,
    to: Address,
    memo: &'static str,
    standing: Option<Limits>,
    back: &'static str,
    from: Address,
}

fn buy(amount: &'static str, to: &str) -> Buy {
    Buy {
        amount,
        to: Address::own(to),
        memo: "tea",
        standing: None,
        back: "",
        from: Address::default(),
    }
}

const TX: u64 = 7;

fn pays(store: &mut Store, from: &str, buy: &Buy) -> (Result<bool, String>, Vec<Envelope>) {
    let body = psio::to_pssz(&(
        TX,
        1u32,
        buy.amount.to_string(),
        buy.from.clone(),
        buy.to.clone(),
        buy.memo.to_string(),
        buy.standing.clone(),
        buy.back.to_string(),
    ));
    let (reply, out) = asks(store, from, "request_payment", body);
    (
        reply.map(|body| psio::from_pssz::<bool>(&body).unwrap()),
        out,
    )
}

/// The id of a `needs-user` refusal, which is in the form the broker holds
/// the caller's request for: "needs-user: tokens <id>: ...".
fn needed(said: &str) -> String {
    let error = psibase_client_plugin::Error::new(said.to_string());
    let (app, id) = error
        .needed()
        .unwrap_or_else(|| panic!("not needs-user: {said}"));
    assert_eq!(app, "tokens");
    id.to_string()
}

/// The app asks, and is told the user has to decide: the request's id.
fn recorded(store: &mut Store, from: &str, buy: &Buy) -> String {
    let (reply, out) = pays(store, from, buy);
    let id = needed(&reply.unwrap_err());
    assert!(
        !out.iter().any(|e| e.method.starts_with("tx_add")),
        "nothing is added to any transaction before the user decided"
    );
    let present = out
        .iter()
        .find(|e| e.method == "present")
        .expect("the wallet's own view is asked for");
    let a = psio::from_pssz::<args::present>(&present.body).unwrap();
    assert_eq!(
        (a.route.as_str(), a.request.as_str()),
        ("request", id.as_str())
    );
    id
}

fn request(store: &mut Store, id: &str) -> Result<api::Requested, String> {
    asks(store, VIEW, "request", psio::to_pssz(&(id.to_string(),)))
        .0
        .map(|body| psio::from_pssz(&body).unwrap())
}

fn decide(store: &mut Store, id: &str, allow: bool) -> Result<api::Back, String> {
    asks(
        store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.to_string(), allow)),
    )
    .0
    .map(|body| psio::from_pssz(&body).unwrap())
}

fn decide_standing(
    store: &mut Store,
    id: &str,
    each: &str,
    total: &str,
    days: u32,
) -> (Result<api::Back, String>, Vec<Envelope>) {
    let (reply, out) = asks(
        store,
        VIEW,
        "decide_standing",
        psio::to_pssz(&(id.to_string(), each.to_string(), total.to_string(), days)),
    );
    (reply.map(|body| psio::from_pssz(&body).unwrap()), out)
}

fn account(name: &str) -> psibase::AccountNumber {
    psibase::AccountNumber::new(tokens_client_plugin::logic::account_value(name).unwrap())
}

/// The service's transfer of token 1, packed as the service's own wrapper packs it.
fn transfer(from: &str, to: &str, units: u64, memo: &str) -> Vec<u8> {
    use psibase::ServiceWrapper;
    let memo = psibase::Memo::try_from(memo.to_string()).unwrap();
    let (from, to) = (
        tokens::Address::own(account(from)),
        tokens::Address::own(account(to)),
    );
    tokens::Wrapper::pack()
        .transfer(
            1,
            from,
            to,
            psibase::services::token_types::Quantity::new(units),
            memo,
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .rawData
        .to_vec()
}

/// The one action the wallet added to the caller's transaction, WITH ITS WORD that the user allowed it and how
/// (gofractally/psibase#2463): never added plainly, which a host would ask about or refuse.
fn added(out: &[Envelope], how: Allowed) -> Vec<u8> {
    assert!(
        !out.iter().any(|e| e.method == "tx_add"),
        "a payment is never added without the wallet's word: {out:?}"
    );
    let adds: Vec<_> = out
        .iter()
        .filter(|e| e.method == "tx_add_allowed")
        .collect();
    assert_eq!(adds.len(), 1, "one action, the wallet's own: {out:?}");
    let add = psio::from_pssz::<args::tx_add_allowed>(&adds[0].body).unwrap();
    assert_eq!(
        Allowed::from_wire(add.how),
        Some(how),
        "how the user allowed it"
    );
    assert_eq!(add.handle, TX, "into the transaction the caller opened");
    assert_eq!(
        (add.actions.len(), add.actions[0].method.as_str()),
        (1, "transfer")
    );
    add.actions[0].data.clone()
}

fn rows(store: &Store, table: &str) -> usize {
    store.keys().filter(|(name, _)| name == table).count()
}

const NO_REQUEST: &str = "no-request: there is no such request to decide here";

#[test]
fn a_payment_to_a_hashed_account_keeps_its_name_in_the_request_and_permission() {
    let mut store = wallet_of_alice();
    let app = "abcdefghijklmnopqrstuvwx";
    assert!(account(app).is_hashed());
    let order = buy("1", app);
    let id = recorded(&mut store, app, &order);
    let asked = request(&mut store, &id).unwrap();
    assert_eq!(asked.asker, app);
    assert_eq!(asked.payments[0].to, Address::own(app));
    decide_standing(&mut store, &id, "2", "5", 30).0.unwrap();
    // The first payment consumes the explicit approval, then a new payment
    // uses the standing permission under the same registered app spelling.
    let (reply, out) = pays(&mut store, app, &order);
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Once),
        transfer("alice", app, 10000, "tea")
    );
    let (reply, out) = pays(&mut store, app, &order);
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Standing),
        transfer("alice", app, 10000, "tea")
    );
}

/// A DESTINATION IS KEPT AS THE SPELLING THE USER IS SHOWN AND APPROVES:
/// the text of an account's number (`#...`) is no spelling, and a payment
/// written with it is refused before anything is recorded. So no approval
/// and no permission is ever keyed by the `#` text of a destination, and
/// the spelling an app gives the next time cannot miss the row.
#[test]
fn a_destination_written_as_the_text_of_a_number_is_refused_and_nothing_is_kept() {
    let mut store = wallet_of_alice();
    let app = "abcdefghijklmnopqrstuvwx";
    let numbered = account(app).to_string();
    assert!(numbered.starts_with('#'), "{numbered}");
    for to in [
        Address::own(numbered.clone()),
        Address {
            trustee: numbered.clone(),
            beneficiary: app.to_string(),
            kind: 16,
            ..Address::default()
        },
        Address {
            trustee: app.to_string(),
            beneficiary: numbered.clone(),
            kind: 16,
            ..Address::default()
        },
    ] {
        let order = Buy {
            to,
            ..buy("1", app)
        };
        let (reply, out) = pays(&mut store, app, &order);
        assert_eq!(reply, Err("Use the account's full name.".to_string()));
        assert!(out.iter().all(|e| e.method != "present"));
        assert_eq!(
            (
                rows(&store, "Asking"),
                rows(&store, "Approved"),
                rows(&store, "StandingTo")
            ),
            (0, 0, 0)
        );
    }
}

#[test]
fn a_payment_request_is_recorded_as_asked_under_an_id_that_cannot_be_guessed() {
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &buy("1.5", "bob"));
    assert!(
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "128 random bits, as 32 hex digits: {id}"
    );
    assert!(!id.contains("shop"), "the id says nothing of who asked");
    let r = request(&mut store, &id).unwrap();
    assert_eq!(
        (
            r.id.as_str(),
            r.asker.as_str(),
            r.sender.as_str(),
            r.user.as_str()
        ),
        (id.as_str(), "shop", "shop", "alice"),
        "who asked is the broker's stamp"
    );
    // ONE REPRESENTATION: a single request is a list of one line. The
    // record names no token and no amount beside its lines.
    assert_eq!(
        (r.what.as_str(), r.token, r.payments.len()),
        ("payment", 0, 1)
    );
    let line = &r.payments[0];
    assert_eq!(
        (line.token, line.amount.as_str(), line.units.as_str()),
        (1, "1.5000", "15000")
    );
    assert_eq!(
        (line.from.clone(), line.to.clone(), line.memo.as_str()),
        (Address::own("alice"), Address::own("bob"), "tea")
    );
    assert_eq!((line.accepts, line.short), (false, false));
    assert_eq!((r.standing.clone(), r.state.as_str()), (None, "pending"));
    assert_eq!(r.expires, r.made + api::PAYMENT_WITHIN);
    assert_eq!((r.first_time, r.first_approved), (true, None));
    assert_eq!(
        r.back, None,
        "before the decision the view has no address at all"
    );
    // Another request: another id, unrelated to the first.
    let other = recorded(&mut store, "shop", &buy("2", "bob"));
    assert_ne!(other, id);
    // The same request asked again while it waits: the same record.
    assert_eq!(recorded(&mut store, "shop", &buy("1.5", "bob")), id);
    assert_eq!(rows(&store, "Asking"), 2);
    // It is in the list of what waits, for the wallet's Permissions screen.
    let list: Connection<api::Asking> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert!(list.nodes().any(|a| a.id == id
        && a.what == "payment"
        && a.amount.as_deref() == Some("1.5000")
        && a.more == Some(0)
        && a.token == "psi"));
}

#[test]
fn the_wallets_own_view_alone_reads_and_decides_and_everybody_else_hears_the_same_words() {
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &buy("1.5", "bob"));
    // Refused by who asks (`not-the-caller`), before the id is looked at:
    // one sentence for a caller and a method, whatever the id.
    let mut said = std::collections::BTreeMap::new();
    for from in ["shop", "shop/view", "bank", "bank/view", "tokens", "host"] {
        for id in [id.as_str(), "00000000000000000000000000000000", ""] {
            for (method, body) in [
                ("request", psio::to_pssz(&(id.to_string(),))),
                ("decide", psio::to_pssz(&(id.to_string(), true))),
                (
                    "decide_standing",
                    psio::to_pssz(&(id.to_string(), "1".to_string(), "1".to_string(), 30u32)),
                ),
            ] {
                let refusal = asks(&mut store, from, method, body).0.expect_err(from);
                assert!(
                    refusal.starts_with(&format!("{}: ", api::NOT_THE_CALLER)),
                    "{from} {method}: {refusal}"
                );
                said.entry((from, method))
                    .or_insert_with(std::collections::BTreeSet::new)
                    .insert(refusal);
            }
        }
    }
    assert!(
        said.values().all(|texts| texts.len() == 1),
        "one refusal for a caller, whatever the id: {said:?}"
    );
    let said: std::collections::BTreeSet<String> = said.into_values().flatten().collect();
    assert!(
        !said.iter().next().unwrap().starts_with("no-request"),
        "and it is not the answer about an id"
    );
    assert_eq!(
        request(&mut store, &id).unwrap().state,
        "pending",
        "nothing was decided"
    );
    assert_eq!(rows(&store, "Approved"), 0);
    // The payment itself is asked by another app's PLUGIN only.
    for from in [VIEW, "shop/view", "tokens"] {
        assert!(
            pays(&mut store, from, &buy("1.5", "bob")).0.is_err(),
            "{from}"
        );
    }
}

#[test]
fn a_missing_a_used_an_expired_and_another_users_id_are_refused_in_the_same_words() {
    let mut store = wallet_of_alice();
    // Never asked (a guessed id).
    for guessed in ["0123456789abcdef0123456789abcdef", "shop-1700000000000", ""] {
        assert_eq!(request(&mut store, guessed).unwrap_err(), NO_REQUEST);
        assert_eq!(decide(&mut store, guessed, true).unwrap_err(), NO_REQUEST);
        assert_eq!(
            decide_standing(&mut store, guessed, "1", "1", 30)
                .0
                .unwrap_err(),
            NO_REQUEST
        );
    }
    // Used: approved, and taken by the asker's retry.
    let used = recorded(&mut store, "shop", &buy("1.5", "bob"));
    decide(&mut store, &used, true).unwrap();
    assert_eq!(pays(&mut store, "shop", &buy("1.5", "bob")).0, Ok(true));
    assert_eq!(request(&mut store, &used).unwrap_err(), NO_REQUEST);
    assert_eq!(decide(&mut store, &used, true).unwrap_err(), NO_REQUEST);
    // Expired.
    let late = recorded(&mut store, "shop", &buy("2", "bob"));
    broker::advance(api::PAYMENT_WITHIN * 1000 + 2_000);
    assert_eq!(request(&mut store, &late).unwrap_err(), NO_REQUEST);
    assert_eq!(decide(&mut store, &late, true).unwrap_err(), NO_REQUEST);
    assert_eq!(
        decide_standing(&mut store, &late, "1", "1", 30)
            .0
            .unwrap_err(),
        NO_REQUEST
    );
    // Another user's: the wallet is entered as bob, on a host that keeps
    // one storage for both.
    let hers = recorded(&mut store, "shop", &buy("3", "carol"));
    broker::reset();
    played::reset();
    enter("bob", &mut store);
    assert_eq!(request(&mut store, &hers).unwrap_err(), NO_REQUEST);
    assert_eq!(decide(&mut store, &hers, true).unwrap_err(), NO_REQUEST);
    assert_eq!(
        decide_standing(&mut store, &hers, "1", "1", 30)
            .0
            .unwrap_err(),
        NO_REQUEST
    );
    let list: Connection<api::Asking> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert!(list.edges.is_empty(), "nothing of it is listed for bob");
    assert_eq!(
        rows(&store, "Approved"),
        1,
        "only the one approval, by alice, was noted"
    );
}

#[test]
fn an_approval_covers_exactly_the_recorded_request_once() {
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &buy("1.5", "bob"));
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    );
    assert_eq!(
        psio::from_pssz::<api::Back>(&reply.unwrap()).unwrap(),
        api::Back::default(),
        "a terminal's request has no address to go back to"
    );
    assert!(
        out.iter().any(|e| e.method == "dismiss"),
        "the client is told the decision is made"
    );
    assert!(out
        .iter()
        .any(|e| e.to == VIEWS && e.method == "decisions_changed"));
    assert!(
        !out.iter().any(|e| e.method.starts_with("tx_add")),
        "deciding adds nothing"
    );
    // Decided, it still answers (a page reloaded after Approve says so).
    let r = request(&mut store, &id).unwrap();
    assert_eq!(
        (r.state.as_str(), r.back.as_deref()),
        ("approved", Some(""))
    );
    assert!(
        decide(&mut store, &id, false)
            .unwrap_err()
            .starts_with("decided: "),
        "decided at most once"
    );
    // Not what was approved: another amount, another destination, another
    // memo, another app. Each is a request of its own, and the approval stays.
    for (from, other) in [
        ("shop", buy("1.6", "bob")),
        ("shop", buy("1.5", "carol")),
        ("bank", buy("1.5", "bob")),
    ] {
        let (reply, out) = pays(&mut store, from, &other);
        needed(&reply.unwrap_err());
        assert!(!out.iter().any(|e| e.method.starts_with("tx_add")));
    }
    let (reply, _) = pays(
        &mut store,
        "shop",
        &Buy {
            memo: "coffee",
            ..buy("1.5", "bob")
        },
    );
    needed(&reply.unwrap_err());
    assert_eq!(request(&mut store, &id).unwrap().state, "approved");
    // The asker's retry, the same request: the wallet adds ITS action to
    // the asker's transaction and says yes.
    let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Once),
        transfer("alice", "bob", 15000, "tea"),
        "exactly what was recorded and shown"
    );
    // Used up.
    assert_eq!(request(&mut store, &id).unwrap_err(), NO_REQUEST);
    let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
    assert_ne!(
        needed(&reply.unwrap_err()),
        id,
        "asked once more, it is a new request for the user"
    );
    assert!(!out.iter().any(|e| e.method.starts_with("tx_add")));
}

#[test]
fn a_plugin_that_sends_for_another_apps_view_asks_for_no_payment() {
    let mut store = wallet_of_alice();
    // The user is in the shop; the shop's plugin called the bank's, which
    // asks the wallet: the stamps say sender bank, origin shop. An app
    // asks the wallet for its own page only: nothing is recorded, nobody
    // is asked, with or without a standing permission asked for.
    let on = |store: &mut Store, standing: Option<Limits>| {
        let body = psio::to_pssz(&(
            TX,
            1u32,
            "1.5".to_string(),
            Address::default(),
            Address::own("bob"),
            "tea".to_string(),
            standing,
            String::new(),
        ));
        let envelope = Envelope {
            instance: psibase_client_plugin::rt::instance(),
            request: 700,
            from: "bank".into(),
            origin: Some("shop".into()),
            method: "request_payment".into(),
            body,
            ..Envelope::default()
        };
        psibase_client_plugin::rt::deliver(envelope, plugin);
        let out = host_serves(store);
        let reply = out
            .iter()
            .find(|e| e.in_reply_to == Some(700))
            .expect("a reply")
            .clone();
        (
            reply.method == OK,
            psio::from_pssz::<String>(&reply.body).unwrap_or_default(),
            out,
        )
    };
    for standing in [
        Some(Limits {
            each: "2".into(),
            total: "5".into(),
            days: 30,
        }),
        None,
    ] {
        let (ok, said, out) = on(&mut store, standing);
        assert!(
            !ok && said.starts_with(&format!("{}: bank may not ", api::NOT_THE_CALLER)),
            "{said}"
        );
        assert!(!out
            .iter()
            .any(|e| e.method == "present" || e.method.starts_with("tx_add")));
    }
    assert_eq!(
        (
            rows(&store, "Asking"),
            rows(&store, "StandingTo"),
            rows(&store, "Standing"),
            rows(&store, "Approved")
        ),
        (0, 0, 0, 0)
    );
    // The bank asking for its OWN page is asked about as any app is.
    let own = recorded(&mut store, "bank", &buy("1.5", "bob"));
    let r = request(&mut store, &own).unwrap();
    assert_eq!((r.asker.as_str(), r.sender.as_str()), ("bank", "bank"));
    assert!(r.first_time);
}

#[test]
fn nobody_at_a_terminal_is_not_a_decline_the_request_stays_askable_and_an_approval_is_not_used() {
    let mut store = wallet_of_alice();
    // The host has nobody to show the wallet's view to: `present` is
    // refused `needs-user: no-terminal: ...`.
    NOBODY_THERE.with(|nobody| nobody.set(true));
    let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
    let said = reply.unwrap_err();
    // The asker is told what it is always told: the user has to decide,
    // under this id. Not "declined", and not the host's refusal passed on.
    let id = needed(&said);
    assert!(
        !psibase_client_plugin::Error::new(said.clone()).is_no_terminal(),
        "{said}"
    );
    assert!(
        out.iter().any(|e| e.method == "present"),
        "the view was asked for"
    );
    assert!(
        !out.iter().any(|e| e.method.starts_with("tx_add")),
        "nothing is added"
    );
    // The record: pending, under the same id, nothing declined, nothing approved.
    let r = request(&mut store, &id).unwrap();
    assert_eq!(
        (r.id.as_str(), r.state.as_str(), r.back.clone()),
        (id.as_str(), "pending", None)
    );
    assert_eq!((r.first_time, r.first_approved), (true, None));
    assert_eq!((rows(&store, "Asking"), rows(&store, "Approved")), (1, 0));
    let list: Connection<api::Asking> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    assert!(
        list.nodes().all(|a| a.status == api::decision::WAITING),
        "nothing is marked declined"
    );
    // Asked again with still nobody there, any number of times: the same
    // request, still to be decided; never "no".
    for _ in 0..3 {
        let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
        assert_eq!(needed(&reply.unwrap_err()), id, "the same record");
        assert!(!out.iter().any(|e| e.method.starts_with("tx_add")));
    }
    assert_eq!(request(&mut store, &id).unwrap().state, "pending");
    assert_eq!(rows(&store, "Asking"), 1);
    // Somebody comes: the user approves that same request in the wallet's view.
    NOBODY_THERE.with(|nobody| nobody.set(false));
    decide(&mut store, &id, true).unwrap();
    // AN APPROVAL IS NOT USED UP by a request that is not the retry, also
    // with nobody there: another amount is a new request (refused
    // no-terminal by the host, recorded all the same), and the approval stands.
    NOBODY_THERE.with(|nobody| nobody.set(true));
    let (reply, out) = pays(&mut store, "shop", &buy("1.6", "bob"));
    let other = needed(&reply.unwrap_err());
    assert_ne!(other, id);
    assert!(!out.iter().any(|e| e.method.starts_with("tx_add")));
    assert_eq!(
        request(&mut store, &id).unwrap().state,
        "approved",
        "the approval is as it was"
    );
    assert_eq!(request(&mut store, &other).unwrap().state, "pending");
    // The retry of the approved request needs nobody at a terminal: the
    // wallet adds its action, once.
    let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Once),
        transfer("alice", "bob", 15000, "tea")
    );
    assert!(
        !out.iter().any(|e| e.method == "present"),
        "an approved request asks for no view"
    );
    NOBODY_THERE.with(|nobody| nobody.set(false));
}

#[test]
fn a_decline_is_for_that_request_only_and_adds_nothing() {
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &buy("1.5", "bob"));
    assert_eq!(
        decide(&mut store, &id, false).unwrap(),
        api::Back::default()
    );
    assert_eq!(request(&mut store, &id).unwrap().state, "declined");
    let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
    assert_eq!(reply, Ok(false), "the asker hears no");
    assert!(
        !out.iter()
            .any(|e| e.method.starts_with("tx_add") || e.method == "present"),
        "nothing is added, and the user is not brought back"
    );
    assert_eq!(rows(&store, "Asking"), 0, "heard once: off the record");
    assert_eq!(rows(&store, "Approved"), 0, "a decline notes no approval");
    // The user repeats the action in the app: a new request.
    assert_ne!(recorded(&mut store, "shop", &buy("1.5", "bob")), id);
}

#[test]
fn the_first_approval_is_noted_by_an_approval_only_and_for_that_asker_and_destination() {
    let mut store = wallet_of_alice();
    let first = recorded(&mut store, "shop", &buy("1", "bob"));
    assert_eq!(
        rows(&store, "Approved"),
        0,
        "a request being stored notes nothing"
    );
    assert!(request(&mut store, &first).unwrap().first_time);
    assert_eq!(
        rows(&store, "Approved"),
        0,
        "nor does the screen being opened"
    );
    decide(&mut store, &first, false).unwrap();
    assert_eq!(rows(&store, "Approved"), 0, "nor a decline");
    assert_eq!(pays(&mut store, "shop", &buy("1", "bob")).0, Ok(false));

    let second = recorded(&mut store, "shop", &buy("1", "bob"));
    assert!(
        request(&mut store, &second).unwrap().first_time,
        "still the first approval, after a decline"
    );
    let asked = store.clone();
    decide(&mut store, &second, true).unwrap();
    assert_eq!(rows(&store, "Approved"), 1, "written with the approval");
    let r = request(&mut store, &second).unwrap();
    assert!(!r.first_time && r.first_approved.is_some());
    let when = r.first_approved;
    assert_eq!(pays(&mut store, "shop", &buy("1", "bob")).0, Ok(true));
    let _ = asked;

    // Later, the same asker and destination: no longer the first, and the
    // date is that of the first.
    broker::advance(86_400_000);
    let third = recorded(&mut store, "shop", &buy("4", "bob"));
    let r = request(&mut store, &third).unwrap();
    assert_eq!((r.first_time, r.first_approved), (false, when));
    decide(&mut store, &third, true).unwrap();
    assert_eq!(
        request(&mut store, &third).unwrap().first_approved,
        when,
        "a later approval does not move the date"
    );
    // The same asker, ANOTHER destination: the first again.
    let elsewhere = recorded(&mut store, "shop", &buy("4", "carol"));
    assert!(request(&mut store, &elsewhere).unwrap().first_time);
    // Another asker, the same destination: the first again.
    let other = recorded(&mut store, "bank", &buy("4", "bob"));
    assert!(request(&mut store, &other).unwrap().first_time);
}

#[test]
fn in_future_gives_a_permission_for_that_app_token_and_destination_with_the_users_limits() {
    let mut store = wallet_of_alice();
    let asked = Buy {
        standing: Some(Limits {
            each: "2".into(),
            total: "5".into(),
            days: 30,
        }),
        ..buy("1.5", "bob")
    };
    let id = recorded(&mut store, "shop", &asked);
    assert_eq!(
        request(&mut store, &id).unwrap().standing,
        asked.standing,
        "what was asked for is shown"
    );
    // Limits that cannot be given decide nothing.
    assert!(decide_standing(&mut store, &id, "5", "2", 30).0.is_err());
    assert!(decide_standing(&mut store, &id, "1", "1", 0).0.is_err());
    assert_eq!(request(&mut store, &id).unwrap().state, "pending");
    assert_eq!(rows(&store, "StandingTo"), 0);
    // The limits are the USER's: here more a payment than was asked, less in all.
    let (reply, out) = decide_standing(&mut store, &id, "3", "4", 10);
    reply.unwrap();
    assert!(out.iter().any(|e| e.method == "dismiss"));
    assert_eq!(
        (rows(&store, "StandingTo"), rows(&store, "Standing")),
        (1, 0)
    );
    let listed = |store: &mut Store| -> Vec<api::StandingPermission> {
        let list: Connection<api::StandingPermission> = psio::from_pssz(
            &asks(
                store,
                VIEW,
                "payment_permissions",
                psio::to_pssz(&(Page::first(10),)),
            )
            .0
            .unwrap(),
        )
        .unwrap();
        list.edges.into_iter().map(|e| e.node).collect()
    };
    let given = listed(&mut store);
    assert_eq!(given.len(), 1);
    assert_eq!(
        (
            given[0].app.as_str(),
            given[0].each.as_str(),
            given[0].total.as_str(),
            given[0].days
        ),
        ("shop", "3.0000", "4.0000", 10)
    );
    assert_eq!(
        (given[0].to.clone(), given[0].taken.as_str()),
        (Some(Address::own("bob")), "0.0000")
    );
    // The request, once decided, says the limits the USER set and not the
    // ones that were asked: the same as the Permissions list.
    let decided = request(&mut store, &id).unwrap();
    assert_eq!(decided.state, "approved");
    assert_eq!(
        decided.standing,
        Some(Limits {
            each: "3.0000".into(),
            total: "4.0000".into(),
            days: 10
        })
    );
    assert_ne!(decided.standing, asked.standing);
    // This payment was approved as asked: the retry adds it.
    let (reply, out) = pays(&mut store, "shop", &asked);
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Once),
        transfer("alice", "bob", 15000, "tea")
    );
    // The next one needs no screen: added at once, counted.
    let (reply, out) = pays(&mut store, "shop", &buy("2.5", "bob"));
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Standing),
        transfer("alice", "bob", 25000, "tea")
    );
    assert!(
        !out.iter().any(|e| e.method == "present"),
        "nobody is asked"
    );
    assert_eq!(
        rows(&store, "Asking"),
        0,
        "and nothing is recorded as a request"
    );
    assert_eq!(listed(&mut store)[0].taken, "2.5000");
    // Outside its scope the user is asked: over one payment's limit, over
    // what is left, another destination, another app, another source.
    for (from, other) in [
        ("shop", buy("3.5", "bob")),
        ("shop", buy("2", "bob")),
        ("shop", buy("1", "carol")),
        ("bank", buy("1", "bob")),
        (
            "shop",
            Buy {
                from: Address::held("alice", "alice", 16),
                ..buy("1", "bob")
            },
        ),
    ] {
        let (reply, out) = pays(&mut store, from, &other);
        needed(&reply.unwrap_err());
        assert!(!out.iter().any(|e| e.method.starts_with("tx_add")));
    }
    assert_eq!(
        listed(&mut store)[0].taken,
        "2.5000",
        "what was not paid is not counted"
    );
    // Only the wallet's own view lists and takes back.
    assert!(asks(
        &mut store,
        "shop",
        "payment_permissions",
        psio::to_pssz(&(Page::first(10),))
    )
    .0
    .is_err());
    assert!(asks(
        &mut store,
        "shop",
        "revoke_payment",
        psio::to_pssz(&("shop".to_string(), 1u32, Address::own("bob")))
    )
    .0
    .is_err());
    let (reply, _) = asks(
        &mut store,
        VIEW,
        "revoke_payment",
        psio::to_pssz(&("shop".to_string(), 1u32, Address::own("bob"))),
    );
    reply.unwrap();
    let (reply, _) = pays(&mut store, "shop", &buy("1", "bob"));
    needed(&reply.unwrap_err());
}

#[test]
fn a_permission_to_the_apps_own_balance_is_todays_and_pay_takes_under_the_same_one() {
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &buy("1", "shop"));
    decide_standing(&mut store, &id, "2", "5", 30).0.unwrap();
    assert_eq!(
        (rows(&store, "StandingTo"), rows(&store, "Standing")),
        (0, 1)
    );
    assert_eq!(pays(&mut store, "shop", &buy("1", "shop")).0, Ok(true));
    let (reply, out) = pays(&mut store, "shop", &buy("2", "shop"));
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added(&out, Allowed::Standing),
        transfer("alice", "shop", 20000, "tea")
    );
    let mine: Option<api::StandingPermission> = psio::from_pssz(
        &asks(&mut store, "shop", "my_permission", psio::to_pssz(&(1u32,)))
            .0
            .unwrap(),
    )
    .unwrap();
    assert_eq!(mine.unwrap().taken, "2.0000");
}

#[test]
fn a_request_and_an_approval_nobody_came_back_for_run_out() {
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &buy("1.5", "bob"));
    broker::advance(api::PAYMENT_WITHIN * 1000 - 5_000);
    assert_eq!(
        request(&mut store, &id).unwrap().state,
        "pending",
        "until its time"
    );
    decide(&mut store, &id, true).unwrap();
    broker::advance(10_000);
    // The approval ran out with the request: the retry is asked anew.
    let (reply, out) = pays(&mut store, "shop", &buy("1.5", "bob"));
    assert_ne!(needed(&reply.unwrap_err()), id);
    assert!(!out.iter().any(|e| e.method.starts_with("tx_add")));
    assert_eq!(request(&mut store, &id).unwrap_err(), NO_REQUEST);
    assert_eq!(
        rows(&store, "Asking"),
        1,
        "the one that ran out left the table"
    );
}

#[test]
fn an_app_cannot_fill_the_table() {
    let mut store = wallet_of_alice();
    let amounts = ["1", "2", "3", "4", "5", "6", "7", "8"];
    assert_eq!(amounts.len(), api::MAX_WAITING);
    let ids: std::collections::BTreeSet<String> = amounts
        .iter()
        .map(|amount| recorded(&mut store, "shop", &buy(amount, "bob")))
        .collect();
    assert_eq!(ids.len(), api::MAX_WAITING);
    let (reply, out) = pays(&mut store, "shop", &buy("9", "bob"));
    let said = reply.unwrap_err();
    assert!(
        !said.starts_with("needs-user") && said.contains("8 requests waiting"),
        "{said}"
    );
    assert!(!out.iter().any(|e| e.method == "present"));
    assert_eq!(rows(&store, "Asking"), api::MAX_WAITING);
    // One that waits already is still answered with its own id.
    assert!(ids.contains(&recorded(&mut store, "shop", &buy("3", "bob"))));
    // Another app has its own count.
    recorded(&mut store, "bank", &buy("9", "bob"));
    // They run out, and leave the table when the app next asks.
    broker::advance(api::PAYMENT_WITHIN * 1000 + 2_000);
    let again = recorded(&mut store, "shop", &buy("9", "bob"));
    assert!(!ids.contains(&again));
    assert_eq!(
        rows(&store, "Asking"),
        2,
        "the shop's new one, and the bank's (which leaves when the bank next asks)"
    );
}

#[test]
fn where_to_return_is_a_path_on_the_askers_own_origin_and_is_given_only_after_the_decision() {
    let mut store = wallet_of_alice();
    for elsewhere in [
        "https://evil.example/funds",
        "//evil.example/funds",
        "funds",
        "/a\\b",
        "javascript:alert(1)",
        "/a\nb",
    ] {
        let (reply, out) = pays(
            &mut store,
            "shop",
            &Buy {
                back: elsewhere,
                ..buy("1.5", "bob")
            },
        );
        let said = reply.unwrap_err();
        assert!(
            !said.starts_with("needs-user") && said.contains("a path on shop's own pages"),
            "{elsewhere}: {said}"
        );
        assert!(!out.iter().any(|e| e.method == "present"));
    }
    assert_eq!(rows(&store, "Asking"), 0);
    let asked = Buy {
        back: "/funds?draft=7",
        ..buy("1.5", "bob")
    };
    let id = recorded(&mut store, "shop", &asked);
    assert_eq!(request(&mut store, &id).unwrap().back, None);
    // THE HOST IS TOLD where the person goes back to, from the record:
    // the app that asked, as it was stamped, and the path it gave. The
    // view is given no address and does nothing after the decision.
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    );
    assert_eq!(
        psio::from_pssz::<api::Back>(&reply.unwrap()).unwrap(),
        api::Back::default()
    );
    let told: Vec<(String, String, String)> = out
        .iter()
        .filter(|e| e.method == "dismiss_to")
        .map(|e| psio::from_pssz(&e.body).unwrap())
        .collect();
    assert_eq!(
        told,
        vec![(id.clone(), "shop".to_string(), "/funds?draft=7".to_string())]
    );
    let order: Vec<&str> = out
        .iter()
        .map(|e| e.method.as_str())
        .filter(|m| m.starts_with("dismiss"))
        .collect();
    assert_eq!(
        order,
        ["dismiss", "dismiss_to"],
        "the decision is said first, then where to go"
    );
    assert_eq!(
        request(&mut store, &id).unwrap().back.as_deref(),
        Some("/funds?draft=7")
    );
    // The retry may come from another page of the asker's: where to
    // return is not part of what is paid.
    assert_eq!(
        pays(
            &mut store,
            "shop",
            &Buy {
                back: "/elsewhere",
                ..buy("1.5", "bob")
            }
        )
        .0,
        Ok(true)
    );
}

#[test]
fn only_the_users_own_tokens_are_asked_for_and_what_cannot_be_paid_is_refused_before_the_user_is_asked(
) {
    let mut store = wallet_of_alice();
    let refused = |store: &mut Store, buy: Buy| -> String {
        let (reply, out) = pays(store, "shop", &buy);
        assert!(!out
            .iter()
            .any(|e| e.method == "present" || e.method.starts_with("tx_add")));
        let said = reply.unwrap_err();
        assert!(!said.starts_with("needs-user"), "{said}");
        said
    };
    // Somebody else's tokens.
    refused(
        &mut store,
        Buy {
            from: Address::own("bob"),
            ..buy("1", "shop")
        },
    );
    refused(
        &mut store,
        Buy {
            from: Address::held("alice", "bob", 16),
            ..buy("1", "shop")
        },
    );
    // Nothing, not an amount, more places than the token has; no such account.
    // (A tag was text and could be malformed; it is a number now: that refusal went with the text.)
    for amount in ["0", "", "x", "1.00001"] {
        refused(&mut store, buy(amount, "bob"));
    }
    refused(&mut store, buy("1", "Not An Account"));
    // An address of no type with a tag (a tag needs a type), as where it
    // goes and as where it comes from: the logic's own refusal.
    let tagged = |account: &str| Address {
        tag: 7,
        ..Address::own(account)
    };
    for buy in [
        Buy {
            to: tagged("bob"),
            ..buy("1", "bob")
        },
        Buy {
            from: tagged("alice"),
            ..buy("1", "bob")
        },
    ] {
        assert_eq!(refused(&mut store, buy), "Query failed: not an address");
    }
    // To where it comes from.
    refused(&mut store, buy("1", "alice"));
    // Limits that could not be given.
    refused(
        &mut store,
        Buy {
            standing: Some(Limits {
                each: "5".into(),
                total: "2".into(),
                days: 30,
            }),
            ..buy("1", "bob")
        },
    );
    assert_eq!(rows(&store, "Asking"), 0);
    // What somebody holds FOR the user is the user's: asked for.
    recorded(
        &mut store,
        "shop",
        &Buy {
            from: Address::held("shop", "alice", 16),
            ..buy("1", "alice")
        },
    );
}

/// WHAT THE USER IS ASKED ABOUT SAYS AN APP'S TAG AS ITS NUMBER: an
/// exchange's market 3 is "tag 3" on the approval screen, though 3 is
/// the code of a word, and whatever name the app wrote beside it.
#[test]
fn a_request_says_an_apps_tag_as_its_number_whatever_name_the_app_gave() {
    let mut store = wallet_of_alice();
    let id = recorded(
        &mut store,
        "shop",
        &Buy {
            to: Address {
                tag: 3,
                name: "savings".into(),
                ..Address::held("shop", "alice", 16)
            },
            ..buy("1", "shop")
        },
    );
    let asked = request(&mut store, &id).unwrap();
    let to = &asked.payments[0].to;
    assert_eq!((to.tag, to.name.as_str()), (3, ""));
    assert_eq!(to.words(), "what shop holds for alice (type 16 tag 3)");
}

/// OUT OF WHAT AN APP HOLDS FOR THE USER: the app that holds it may ask to
/// bring it home, to the user's own balance, and the user is asked each
/// time. Out of another app's holding, to anywhere else, or with a
/// standing permission: refused before the user is asked.
#[test]
fn an_app_asks_to_bring_home_only_what_it_holds_for_the_user_and_only_to_the_users_balance() {
    let mut store = wallet_of_alice();
    let refused = |store: &mut Store, asker: &str, buy: Buy| -> String {
        let (reply, out) = pays(store, asker, &buy);
        assert!(!out
            .iter()
            .any(|e| e.method == "present" || e.method.starts_with("tx_add")));
        let said = reply.unwrap_err();
        assert!(!said.starts_with("needs-user"), "{said}");
        said
    };
    let home = |holder: &str| Buy {
        from: Address::held(holder, "alice", 16),
        memo: "home",
        ..buy("1", "alice")
    };
    // ANOTHER APP'S HOLDING: not this app's to ask about.
    assert_eq!(refused(&mut store, "shop", home("bazaar")), "shop may ask to take your tokens out of what it holds for you, not out of what bazaar holds for you");
    // ANOTHER USER'S: not the user's tokens at all (the rule above this one).
    refused(
        &mut store,
        "shop",
        Buy {
            from: Address::held("shop", "bob", 16),
            ..buy("1", "alice")
        },
    );
    // A DESTINATION THAT IS NOT THE USER'S BALANCE: somebody else, another holding of the app's, a sub-account.
    for to in [
        Address::own("bob"),
        Address::held("shop", "alice", 17),
        Address::held("alice", "alice", 16),
    ] {
        assert_eq!(refused(&mut store, "shop", Buy { to, ..home("shop") }), "out of what shop holds for you, it may ask only to bring your tokens into your own balance");
    }
    // NO STANDING PERMISSION for this direction yet.
    refused(
        &mut store,
        "shop",
        Buy {
            standing: Some(Limits {
                each: "1".into(),
                total: "5".into(),
                days: 30,
            }),
            ..home("shop")
        },
    );
    assert_eq!(rows(&store, "Asking"), 0);
    // ITS OWN HOLDING, HOME: the user is asked; approved, the wallet adds the transfer out of the holding, once.
    // (What the shop holds for her there, 2.0000, is read at the node: the wallet's tables do not have the row.)
    node_says(
        r#"address(tokenId: 1, trustee: "shop", beneficiary: "alice", kind: 16, tag: "0")"#,
        r#"{"data":{"address":{"amount":"20000","terms":3,"orders":0},"token":{"precision":4}}}"#,
    );
    let id = recorded(&mut store, "shop", &home("shop"));
    let asked = request(&mut store, &id).unwrap();
    let place = |a: &api::Address| (a.trustee.clone(), a.beneficiary.clone(), a.kind);
    assert_eq!(
        (
            asked.asker.as_str(),
            place(&asked.payments[0].from),
            place(&asked.payments[0].to)
        ),
        (
            "shop",
            ("shop".to_string(), "alice".to_string(), 16),
            ("alice".to_string(), "alice".to_string(), 0)
        )
    );
    decide(&mut store, &id, true).unwrap();
    let (reply, out) = pays(&mut store, "shop", &home("shop"));
    assert_eq!(reply, Ok(true));
    assert!(!added(&out, Allowed::Once).is_empty());
    // A sub-account of the user's own (held by the user) is not an app's holding: asked for as before.
    recorded(
        &mut store,
        "shop",
        &Buy {
            from: Address::held("alice", "alice", 16),
            ..buy("1", "shop")
        },
    );
}

/// A sub-account's name is its tag: the name's 64-bit code, the coder of
/// a token's name (`psio::compress_name`). No capitals, no spaces, no
/// other script, 18 characters at most; what is no such name is refused
/// with the API's two sentences; a tag that is no name's code is shown as
/// its decimal number.
#[test]
fn a_name_is_a_tag_as_its_64_bit_code() {
    let code = psio::compress_name::name_to_number;
    for name in ["savings", "rent-2027", "a", "rainy-day"] {
        assert_ne!(code(name), 0, "{name}: the coder knows it");
        assert_eq!(api::tag_of_name(name), Ok(code(name)), "{name}");
        // Shown as the name at the user's own sub-account, of either of
        // the wallet's types; as its number anywhere else.
        for kind in [api::sub_account::KEPT, api::sub_account::PASSING] {
            assert_eq!(api::tag_name(code(name), kind, true).as_deref(), Some(name));
            assert_eq!(api::tag_text(code(name), kind, true), name);
        }
        assert_eq!(api::tag_text(code(name), 16, false), code(name).to_string());
    }
    // Not a name: a capital, a space, another script, 19 characters,
    // nothing, a space at an end, a digit first, two hyphens together.
    for name in [
        "Savings",
        "my savings",
        "été",
        "abcdefghijklmnopqrs",
        "",
        " savings",
        "1st",
        "a--b",
    ] {
        assert_eq!(
            api::tag_of_name(name),
            Err(api::NOT_A_NAME.to_string()),
            "{name:?}"
        );
    }
    // The right shape, and a code that does not fit 64 bits.
    assert_eq!(
        api::tag_of_name("q9q9q9q9q9q9q9q9q9"),
        Err(api::NAME_TOO_LONG.to_string())
    );
    // A tag that is no name's code is shown as its decimal number, the
    // whole of it (this one is above 2^53); no tag is shown as nothing.
    for (tag, text) in [
        (0x9f86_d081_884c_7d65u64, "11495104353665842533"),
        (1, "1"),
        (0xa1, "161"),
        (0, ""),
    ] {
        assert_eq!(
            api::tag_name(tag, api::sub_account::KEPT, true),
            None,
            "{tag}"
        );
        assert_eq!(api::tag_text(tag, api::sub_account::KEPT, true), text);
        assert_eq!(api::tag_of_text(text), Ok(tag));
    }
    // A small number may be a name's code too (167 is "ck"'s): it is that
    // name only as the tag of a sub-account of the user's own. An app's
    // tag 167, and a waiting transfer's, is the number 167.
    assert_eq!(api::tag_text(0xa7, api::sub_account::KEPT, true), "ck");
    assert_eq!(api::tag_text(0xa7, 16, false), "167");
    assert_eq!(
        api::tag_text(0xa7, tokens_core::kind::WAITING, false),
        "167"
    );
    assert_eq!(api::tag_of_text("ck"), Ok(0xa7));
    assert_eq!(api::tag_of_text("167"), Ok(0xa7));
    // 18 characters is the most a name has, and most that long do not fit.
    assert_eq!(
        api::tag_of_name("abcdefghijklmnopqr"),
        Err(api::NAME_TOO_LONG.to_string())
    );
}

#[test]
fn a_sub_account_is_made_under_its_names_code_as_the_tag_and_what_is_no_name_is_refused_in_words() {
    let mut store = wallet_of_alice();
    let make = |store: &mut Store, name: &str| {
        broker::request(
            plugin,
            VIEW,
            700,
            "create_sub_account",
            psio::to_pssz(&(1u32, name.to_string(), "5".to_string(), false)),
        );
        host_serves(store)
    };
    // A space inside, another script, 19 characters: refused at once with
    // the API's sentence, and nothing is sent. The same for a name of the
    // right shape whose code needs more than 64 bits.
    for (name, why) in [
        ("my savings", api::NOT_A_NAME),
        ("épargne", api::NOT_A_NAME),
        ("abcdefghijklmnopqrs", api::NOT_A_NAME),
        ("q9q9q9q9q9q9q9q9q9", api::NAME_TOO_LONG),
    ] {
        let out = make(&mut store, name);
        let reply = out
            .iter()
            .find(|e| e.in_reply_to == Some(700))
            .expect("refused at once");
        assert_eq!(reply.method, ERROR, "{name}");
        assert_eq!(
            psio::from_pssz::<String>(&reply.body).unwrap(),
            format!("a sub-account's name: {why}"),
            "{name}"
        );
        assert!(!out.iter().any(|e| e.method == "submit"), "nothing is sent");
    }

    // Typed with capitals and spaces around it: the name is the same name
    // in lower case, and its code is the tag.
    let out = make(&mut store, " Savings ");
    let submit = out
        .iter()
        .find(|e| e.method == "submit")
        .expect("one transaction");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!(
        actions
            .iter()
            .map(|a| a.method.as_str())
            .collect::<Vec<_>>(),
        ["setoffer", "transfer"]
    );
    use psibase::ServiceWrapper;
    let alice = account("alice");
    let to = tokens::Address {
        trustee: alice,
        beneficiary: alice,
        kind: tokens::Kind(api::sub_account::PASSING),
        tag: tokens::Tag(psio::compress_name::name_to_number("savings")),
    };
    let expected = tokens::Wrapper::pack().transfer(
        1,
        tokens::Address::own(alice),
        to,
        psibase::services::token_types::Quantity::new(50000),
        psibase::Memo::try_from(String::new()).unwrap(),
        vec![],
        tokens::TransferFlags::NONE,
        tokens::Terms::NONE,
    );
    assert_eq!(
        actions[1].data,
        expected.rawData.to_vec(),
        "the escrow's tag is the code of the name in lower case"
    );
    assert_eq!(
        actions[0].data,
        tokens::Wrapper::pack()
            .setOffer(
                1,
                tokens::Kind(api::sub_account::PASSING),
                Some(tokens::Terms(api::sub_account::PASSING_TERMS))
            )
            .rawData
            .to_vec()
    );
}

/// (The reviewer's check.) After a decision every record says what the
/// USER gave: the limits the user set where they differ from the asked
/// ones, and no limits at all where no permission was given.
#[test]
fn once_decided_a_request_says_the_limits_the_user_set_and_never_the_asked_ones() {
    let asked = Buy {
        standing: Some(Limits {
            each: "2".into(),
            total: "5".into(),
            days: 30,
        }),
        ..buy("1.5", "bob")
    };
    // Approved with other limits: more a payment, less in all, fewer days.
    let mut store = wallet_of_alice();
    let id = recorded(&mut store, "shop", &asked);
    assert_eq!(
        request(&mut store, &id).unwrap().standing,
        asked.standing,
        "while it waits: the proposal"
    );
    decide_standing(&mut store, &id, "3", "4", 10).0.unwrap();
    let set = Some(Limits {
        each: "3.0000".into(),
        total: "4.0000".into(),
        days: 10,
    });
    assert_eq!(request(&mut store, &id).unwrap().standing, set);
    let list: Connection<api::StandingPermission> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "payment_permissions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    let listed: Vec<_> = list
        .edges
        .iter()
        .map(|e| {
            Some(Limits {
                each: e.node.each.clone(),
                total: e.node.total.clone(),
                days: e.node.days,
            })
        })
        .collect();
    assert_eq!(
        listed,
        vec![set],
        "the Permissions list and the request say the same"
    );
    // The asker's retry is still matched against what it ASKED.
    assert_eq!(pays(&mut store, "shop", &asked).0, Ok(true));
    // Approved once: no permission was given, and none is shown as given.
    let other = Buy {
        standing: asked.standing.clone(),
        ..buy("1.5", "carol")
    };
    let id = recorded(&mut store, "shop", &other);
    decide(&mut store, &id, true).unwrap();
    let once = request(&mut store, &id).unwrap();
    assert_eq!((once.state.as_str(), once.standing), ("approved", None));
    assert_eq!(rows(&store, "StandingTo"), 1, "bob's, and no other");
    assert_eq!(pays(&mut store, "shop", &other).0, Ok(true));
    // Declined: the same.
    let id = recorded(&mut store, "shop", &other);
    decide(&mut store, &id, false).unwrap();
    let declined = request(&mut store, &id).unwrap();
    assert_eq!(
        (declined.state.as_str(), declined.standing),
        ("declined", None)
    );
}

// =====================================================================
// SEVERAL PAYMENTS, ONE QUESTION (`request_payments`,
// gofractally/psibase#2744), and the acceptance one yes adds.

/// Alice on a chain with an exchange: 100.0000 psi and 50.00 bob.gold of
/// her own; and what `ex` holds for her of its pool shares, tokens 3 and
/// 4, NEITHER OF WHICH SHE HAS ACCEPTED (she has no own row of them):
/// 0.0010 of token 3 under type 16, 0.0020 of token 3 under type 16 tag
/// 5, 0.0030 of token 4 under type 16.
const WITH_AN_EXCHANGE: &str = r#"{"data":{
  "mine":{"edges":[
   {"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
    "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}},
   {"node":{"tokenId":2,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"5000","terms":3,"orders":0,
    "token":{"id":2,"precision":2,"flags":0,"issuer":"bob","issued":"100000","retired":"0","maxIssued":"1000000000","icon":null,"name":"gold"}}},
   {"node":{"tokenId":3,"trustee":"ex","beneficiary":"alice","kind":16,"tag":"0","amount":"10","terms":3,"orders":0,
    "token":{"id":3,"precision":4,"flags":0,"issuer":"ex","issued":"100000","retired":"0","maxIssued":"1000000000","icon":null,"name":null}}},
   {"node":{"tokenId":3,"trustee":"ex","beneficiary":"alice","kind":16,"tag":"5","amount":"20","terms":3,"orders":0,
    "token":{"id":3,"precision":4,"flags":0,"issuer":"ex","issued":"100000","retired":"0","maxIssued":"1000000000","icon":null,"name":null}}},
   {"node":{"tokenId":4,"trustee":"ex","beneficiary":"alice","kind":16,"tag":"0","amount":"30","terms":3,"orders":0,
    "token":{"id":4,"precision":4,"flags":0,"issuer":"ex","issued":"100000","retired":"0","maxIssued":"1000000000","icon":null,"name":null}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

/// What the node says of alice and a pool share token she has NOT accepted
/// (her own row of it is not there), and of one she has.
fn not_accepted(token: u32) -> (String, String) {
    (
        format!(
            r#"address(tokenId: {token}, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") {{ amount terms }}"#
        ),
        format!(
            r#"{{"data":{{"address":null,"holder":"none","token":{{"id":{token},"precision":4,"flags":0,"issuer":"ex","issued":"100000","retired":"0","maxIssued":"1000000000","icon":null,"name":null}}}}}}"#
        ),
    )
}

/// The exchange's chain, with the node saying alice accepted neither share.
fn wallet_with_an_exchange() -> Store {
    let store = wallet_of_alice_with(WITH_AN_EXCHANGE);
    for token in [3, 4] {
        let (asked, answer) = not_accepted(token);
        node_says(&asked, &answer);
    }
    store
}

fn line(token: u32, amount: &str, from: Address, to: Address, memo: &str) -> api::Payment {
    api::Payment {
        token,
        amount: amount.to_string(),
        from,
        to,
        memo: memo.to_string(),
    }
}

/// `amount` of psi (token 1) from alice's balance to `to`'s, memo `memo`.
fn psi(amount: &str, to: &str, memo: &str) -> api::Payment {
    line(1, amount, Address::default(), Address::own(to), memo)
}

/// An app asks for a list, into its transaction 7.
fn pays_all(
    store: &mut Store,
    from: &str,
    list: &[api::Payment],
    back: &str,
) -> (Result<bool, String>, Vec<Envelope>) {
    let body = psio::to_pssz(&(TX, list.to_vec(), back.to_string()));
    let (reply, out) = asks(store, from, "request_payments", body);
    (
        reply.map(|body| psio::from_pssz::<bool>(&body).unwrap()),
        out,
    )
}

/// The app asks for a list and is told the user has to decide: the id of
/// the ONE request, for which the wallet's view was asked once.
fn recorded_all(store: &mut Store, from: &str, list: &[api::Payment]) -> String {
    let (reply, out) = pays_all(store, from, list, "");
    let id = needed(&reply.unwrap_err());
    assert!(
        !out.iter().any(|e| e.method.starts_with("tx_add")),
        "nothing is added to any transaction before the user decided"
    );
    let presents: Vec<_> = out.iter().filter(|e| e.method == "present").collect();
    assert_eq!(presents.len(), 1, "one question for the whole list");
    let a = psio::from_pssz::<args::present>(&presents[0].body).unwrap();
    assert_eq!(
        (a.route.as_str(), a.request.as_str()),
        ("request", id.as_str())
    );
    id
}

/// EVERYTHING the wallet added to the caller's transaction: (method,
/// data) of each action in the order added, which came in ONE call to the
/// host with the wallet's word `how`, and never plainly.
fn added_all(out: &[Envelope], how: Allowed) -> Vec<(String, Vec<u8>)> {
    assert!(
        !out.iter().any(|e| e.method == "tx_add"),
        "never added without the wallet's word: {out:?}"
    );
    let adds: Vec<_> = out
        .iter()
        .filter(|e| e.method == "tx_add_allowed")
        .collect();
    assert_eq!(
        adds.len(),
        1,
        "the whole list in one call, which a host takes or refuses whole: {out:?}"
    );
    let add = psio::from_pssz::<args::tx_add_allowed>(&adds[0].body).unwrap();
    assert_eq!(Allowed::from_wire(add.how), Some(how));
    assert_eq!(add.handle, TX, "into the transaction the caller opened");
    add.actions
        .into_iter()
        .map(|action| (action.method, action.data))
        .collect()
}

fn nothing_added(out: &[Envelope]) {
    assert!(
        !out.iter().any(|e| e.method.starts_with("tx_add")),
        "nothing is added: {out:?}"
    );
}

fn held_by(trustee: &str, beneficiary: &str, kind: u8, tag: u64) -> tokens::Address {
    tokens::Address {
        trustee: account(trustee),
        beneficiary: account(beneficiary),
        kind: tokens::Kind(kind),
        tag: tokens::Tag(tag),
    }
}

/// The service's transfer, packed as the service's own wrapper packs it.
fn moved(
    token: u32,
    from: tokens::Address,
    to: tokens::Address,
    units: u64,
    memo: &str,
) -> (String, Vec<u8>) {
    use psibase::ServiceWrapper;
    (
        "transfer".to_string(),
        tokens::Wrapper::pack()
            .transfer(
                token,
                from,
                to,
                psibase::services::token_types::Quantity::new(units),
                psibase::Memo::try_from(memo.to_string()).unwrap(),
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            )
            .rawData
            .to_vec(),
    )
}

fn own(name: &str) -> tokens::Address {
    tokens::Address::own(account(name))
}

/// The service's accept, packed as the service's own wrapper packs it.
fn accepted(token: u32) -> (String, Vec<u8>) {
    use psibase::ServiceWrapper;
    (
        "accept".to_string(),
        tokens::Wrapper::pack().accept(token).rawData.to_vec(),
    )
}

fn permissions(store: &mut Store) -> Vec<(String, String)> {
    let list: Connection<api::StandingPermission> = psio::from_pssz(
        &asks(
            store,
            VIEW,
            "payment_permissions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    list.edges
        .into_iter()
        .map(|e| (e.node.to.unwrap().trustee, e.node.taken))
        .collect()
}

/// The user gives `app` a standing permission to pay psi to `to`: asked
/// with one payment of 1, approved with the limits, and that one payment
/// taken (under its approval: it is not counted).
fn allowed_in_future(store: &mut Store, app: &str, to: &str, each: &str, total: &str) {
    let order = buy("1", to);
    let id = recorded(store, app, &order);
    decide_standing(store, &id, each, total, 30).0.unwrap();
    assert_eq!(pays(store, app, &order).0, Ok(true));
}

/// THE LIST IS ONE REQUEST: one record under one id, one question, one
/// decision; approved, the wallet adds its transfer for every line in the
/// order given, in one call. The faults this fails on: a record or a
/// question per line; the actions added in another order, or in several
/// calls; a list that is used more than once.
#[test]
fn a_list_is_one_request_and_one_yes_adds_every_line_in_the_order_given() {
    let mut store = wallet_with_an_exchange();
    let list = [
        psi("1.5", "bob", "first"),
        line(2, "2", Address::default(), Address::own("carol"), "second"),
        psi("0.5", "carol", "third"),
    ];
    let (reply, _) = pays_all(&mut store, "shop", &list, "");
    let said = reply.unwrap_err();
    assert!(
        said.ends_with(
            "Wallet needs your OK: @shop wants to move 1.5000 psi, 2.00 bob.gold and 0.5000 psi."
        ),
        "{said}"
    );
    let id = recorded_all(&mut store, "shop", &list);
    assert_eq!(
        needed(&said),
        id,
        "asked again while it waits: the same request"
    );
    assert_eq!(rows(&store, "Asking"), 1, "one record for the list");
    let r = request(&mut store, &id).unwrap();
    assert_eq!(
        (r.asker.as_str(), r.sender.as_str(), r.user.as_str()),
        ("shop", "shop", "alice")
    );
    assert_eq!(
        (r.what.as_str(), r.token, r.state.as_str()),
        ("payment", 0, "pending")
    );
    assert_eq!(r.standing, None);
    assert_eq!(r.expires, r.made + api::PAYMENT_WITHIN);
    let shown: Vec<_> = r
        .payments
        .iter()
        .map(|p| {
            (
                p.token,
                p.amount.as_str(),
                p.units.as_str(),
                p.from.clone(),
                p.to.clone(),
                p.memo.as_str(),
                p.accepts,
                p.short,
            )
        })
        .collect();
    let alice = Address::own("alice");
    assert_eq!(
        shown,
        vec![
            (
                1,
                "1.5000",
                "15000",
                alice.clone(),
                Address::own("bob"),
                "first",
                false,
                false
            ),
            (
                2,
                "2.00",
                "200",
                alice.clone(),
                Address::own("carol"),
                "second",
                false,
                false
            ),
            (
                1,
                "0.5000",
                "5000",
                alice.clone(),
                Address::own("carol"),
                "third",
                false,
                false
            ),
        ]
    );
    // In the list of what waits it is ONE row: its first line, and how many follow.
    let list_of: Connection<api::Asking> = psio::from_pssz(
        &asks(
            &mut store,
            VIEW,
            "decisions",
            psio::to_pssz(&(Page::first(10),)),
        )
        .0
        .unwrap(),
    )
    .unwrap();
    let waiting: Vec<_> = list_of
        .nodes()
        .map(|a| (a.id.clone(), a.token_id, a.amount.clone(), a.more))
        .collect();
    assert_eq!(
        waiting,
        vec![(id.clone(), 1, Some("1.5000".to_string()), Some(2))]
    );
    // One yes.
    decide(&mut store, &id, true).unwrap();
    assert_eq!(
        rows(&store, "Approved"),
        2,
        "noted for each destination: bob, carol"
    );
    let (reply, out) = pays_all(&mut store, "shop", &list, "");
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![
            moved(1, own("alice"), own("bob"), 15000, "first"),
            moved(2, own("alice"), own("carol"), 200, "second"),
            moved(1, own("alice"), own("carol"), 5000, "third"),
        ]
    );
    // Used up: the same list once more is a new question.
    assert_eq!(request(&mut store, &id).unwrap_err(), NO_REQUEST);
    let (reply, out) = pays_all(&mut store, "shop", &list, "");
    assert_ne!(needed(&reply.unwrap_err()), id);
    nothing_added(&out);
}

/// ONE NO DECLINES THEM ALL, and is heard once. The fault: a decline that
/// leaves some line approved or addable.
#[test]
fn a_declined_list_adds_nothing_and_is_heard_once() {
    let mut store = wallet_of_alice();
    let list = [psi("1.5", "bob", "a"), psi("2", "carol", "b")];
    let id = recorded_all(&mut store, "shop", &list);
    decide(&mut store, &id, false).unwrap();
    assert_eq!(request(&mut store, &id).unwrap().state, "declined");
    let (reply, out) = pays_all(&mut store, "shop", &list, "");
    assert_eq!(reply, Ok(false));
    nothing_added(&out);
    assert_eq!((rows(&store, "Asking"), rows(&store, "Approved")), (0, 0));
    // Each line asked for by itself afterwards is a request of its own: nothing of the list was approved.
    for one in &list {
        let (reply, out) = pays_all(&mut store, "shop", std::slice::from_ref(one), "");
        needed(&reply.unwrap_err());
        nothing_added(&out);
    }
}

/// "THE SAME LIST" IS EQUAL LINES IN EQUAL ORDER, amounts as units and
/// accounts as numbers; anything else is another request, and an approval
/// is for exactly its list. The faults: lines compared as a set, or only
/// the first line (or the first token) compared; an approval of a list
/// used by a part of it or by a longer list.
#[test]
fn an_approval_is_for_exactly_its_list_and_any_other_list_is_another_request() {
    let mut store = wallet_of_alice();
    let (a, b) = (psi("1.5", "bob", "a"), psi("2", "carol", "b"));
    let list = [a.clone(), b.clone()];
    let id = recorded_all(&mut store, "shop", &list);
    decide(&mut store, &id, true).unwrap();
    let others: Vec<Vec<api::Payment>> = vec![
        // The other order.
        vec![b.clone(), a.clone()],
        // A part of it, and more than it.
        vec![a.clone()],
        vec![b.clone()],
        vec![a.clone(), b.clone(), psi("1", "dave", "c")],
        // Another amount, destination or memo in the SECOND line.
        vec![a.clone(), psi("2.1", "carol", "b")],
        vec![a.clone(), psi("2", "dave", "b")],
        vec![a.clone(), psi("2", "carol", "other")],
    ];
    let mut ids = std::collections::BTreeSet::from([id.clone()]);
    for other in &others {
        let (reply, out) = pays_all(&mut store, "shop", other, "");
        assert!(
            ids.insert(needed(&reply.unwrap_err())),
            "another request, with an id of its own: {other:?}"
        );
        nothing_added(&out);
    }
    // Another app's same list is that app's request.
    let (reply, out) = pays_all(&mut store, "bank", &list, "");
    assert!(ids.insert(needed(&reply.unwrap_err())));
    nothing_added(&out);
    assert_eq!(request(&mut store, &id).unwrap().state, "approved");
    // The same list written otherwise: the amounts with other digits of
    // the same units, the source written out, another return path.
    let again = [
        line(1, "1.50", Address::own("alice"), Address::own("bob"), "a"),
        line(1, "2.0000", Address::default(), Address::own("carol"), "b"),
    ];
    let (reply, out) = pays_all(&mut store, "shop", &again, "/back");
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![
            moved(1, own("alice"), own("bob"), 15000, "a"),
            moved(1, own("alice"), own("carol"), 20000, "b"),
        ]
    );
    // A LIST OF ONE LINE IS THAT SINGLE REQUEST (one representation):
    // asked with `request_payment`, approved, taken with `request_payments`.
    let one = recorded(&mut store, "shop", &buy("3", "erin"));
    let (reply, _) = pays_all(&mut store, "shop", &[psi("3", "erin", "tea")], "");
    assert_eq!(needed(&reply.unwrap_err()), one);
    decide(&mut store, &one, true).unwrap();
    let (reply, out) = pays_all(&mut store, "shop", &[psi("3", "erin", "tea")], "");
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![moved(1, own("alice"), own("erin"), 30000, "tea")]
    );
}

/// A LIST WAITS AS ONE of the app's [`api::MAX_WAITING`] requests, however
/// many lines it has. The fault: its lines counted toward the limit.
#[test]
fn a_list_of_eight_lines_takes_one_of_the_eight_waiting_places() {
    let mut store = wallet_of_alice();
    let names = [
        "bob", "carol", "dave", "erin", "frank", "grace", "heidi", "ivan",
    ];
    let list: Vec<api::Payment> = names.iter().map(|to| psi("1", to, "")).collect();
    assert_eq!(list.len(), api::MAX_PAYMENTS);
    let id = recorded_all(&mut store, "shop", &list);
    assert_eq!(rows(&store, "Asking"), 1);
    assert_eq!(request(&mut store, &id).unwrap().payments.len(), 8);
    // Seven more requests of the app's wait beside it; the ninth is refused.
    for n in 2..=api::MAX_WAITING {
        recorded(
            &mut store,
            "shop",
            &buy(["2", "3", "4", "5", "6", "7", "8"][n - 2], "bob"),
        );
    }
    assert_eq!(rows(&store, "Asking"), api::MAX_WAITING);
    let (reply, out) = pays_all(
        &mut store,
        "shop",
        &[psi("9", "bob", ""), psi("9", "carol", "")],
        "",
    );
    let said = reply.unwrap_err();
    assert!(
        said.starts_with("shop has 8 requests waiting for alice in the wallet already"),
        "{said}"
    );
    assert!(!out.iter().any(|e| e.method == "present"));
    assert_eq!(rows(&store, "Asking"), api::MAX_WAITING);
}

/// REFUSED WHOLE, IN WORDS, BEFORE ANYTHING IS RECORDED OR ASKED: no
/// line, more than eight, one movement twice, and any line that
/// `request_payment` refuses (the line is named, from 1). The faults: a
/// list recorded up to its bad line; the caller's rule held to the first
/// line only; a second line for one movement let through (two lines the
/// person reads as one).
#[test]
fn a_list_is_refused_whole_in_words_before_anything_is_recorded() {
    let mut store = wallet_of_alice();
    node_says("token(tokenId: 9)", r#"{"data":{"token":null}}"#);
    let good = || psi("1", "bob", "good");
    let from_shop = |to: Address| line(1, "1", Address::held("shop", "alice", 16), to, "home");
    let numbered = account("abcdefghijklmnopqrstuvwx").to_string();
    let cases: Vec<(Vec<api::Payment>, &str)> = vec![
        (vec![], "a list of payments names at least one"),
        (
            (0..9).map(|n| psi("1", ["b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9"][n], "")).collect(),
            "a list of payments names at most 8: this one has 9",
        ),
        // One movement twice: also with another amount and memo, and with
        // the source written the other way.
        (
            vec![good(), psi("2", "carol", ""), line(1, "3", Address::own("alice"), Address::own("bob"), "again")],
            "payment 3 moves the same token between the same two addresses as payment 1: one line for one movement",
        ),
        // What `request_payment` refuses for a line's shape, at any place.
        (vec![good(), psi("0", "carol", "")], "payment 2: Enter more than zero."),
        (vec![good(), psi("1", "carol", ""), psi("1.00001", "dave", "")], "payment 3: Enter a number with at most 4 decimal places."),
        (vec![good(), line(9, "1", Address::default(), Address::own("carol"), "")], "payment 2: There is no token 9"),
        (vec![psi("1", "alice", "")], "payment 1: from an address to itself is no payment"),
        (vec![good(), psi("1", &numbered, "")], "payment 2: Use the account's full name."),
        (
            vec![good(), line(1, "1", Address::own("bob"), Address::own("carol"), "")],
            "payment 2: a payment is of the user's own tokens: its source is the user's balance, or what somebody holds for the user",
        ),
        // ... and for who asks: out of what an app holds for the user only
        // that app asks, and only into the user's own balance. In the
        // LAST line, after lines that are the app's to ask.
        (
            vec![good(), from_shop(Address::own("alice")), line(1, "1", Address::held("bazaar", "alice", 16), Address::own("alice"), "")],
            "payment 3: shop may ask to take your tokens out of what it holds for you, not out of what bazaar holds for you",
        ),
        (
            vec![good(), from_shop(Address::own("bob"))],
            "payment 2: out of what shop holds for you, it may ask only to bring your tokens into your own balance",
        ),
    ];
    for (list, words) in cases {
        let (reply, out) = pays_all(&mut store, "shop", &list, "");
        assert_eq!(reply, Err(words.to_string()));
        assert!(
            !out.iter()
                .any(|e| e.method == "present" || e.method.starts_with("tx_add")),
            "{words}"
        );
        assert_eq!(
            (
                rows(&store, "Asking"),
                rows(&store, "Approved"),
                rows(&store, "StandingTo")
            ),
            (0, 0, 0),
            "{words}"
        );
    }
    // Where to return is held to the asker's own origin, as for one payment.
    let (reply, _) = pays_all(&mut store, "shop", &[good()], "https://elsewhere.example/");
    assert!(reply
        .unwrap_err()
        .starts_with("where to return is a path on shop's own pages"));
    // A memo longer than a memo is (80 bytes): the list is not taken in
    // at all. It is refused where the call's arguments are read, by the
    // bound `Payment::memo` is declared with, whatever line it is in.
    let long = "m".repeat(81);
    let (reply, out) = pays_all(&mut store, "shop", &[good(), psi("1", "carol", &long)], "");
    let said = reply.unwrap_err();
    assert!(
        said.starts_with("request_payments: bad arguments: "),
        "{said}"
    );
    let (reply, _) = pays_all(
        &mut store,
        "shop",
        &[good(), psi("1", "carol", &"m".repeat(80))],
        "",
    );
    let fits = needed(&reply.unwrap_err());
    decide(&mut store, &fits, false).unwrap();
    assert_eq!(
        pays_all(
            &mut store,
            "shop",
            &[good(), psi("1", "carol", &"m".repeat(80))],
            ""
        )
        .0,
        Ok(false)
    );
    assert!(!out.iter().any(|e| e.method == "present"));
    assert_eq!(rows(&store, "Asking"), 0);
    // WHO ASKS is the broker's stamp: a view, the wallet itself, and a
    // plugin that sends for another app's page ask for nothing.
    for from in [VIEW, "shop/view", "tokens"] {
        assert!(
            pays_all(&mut store, from, &[good()], "").0.is_err(),
            "{from}"
        );
    }
    let envelope = Envelope {
        instance: psibase_client_plugin::rt::instance(),
        request: 700,
        from: "bank".into(),
        origin: Some("shop".into()),
        method: "request_payments".into(),
        body: psio::to_pssz(&(TX, vec![good()], String::new())),
        ..Envelope::default()
    };
    psibase_client_plugin::rt::deliver(envelope, plugin);
    let out = host_serves(&mut store);
    let reply = out.iter().find(|e| e.in_reply_to == Some(700)).unwrap();
    let said = psio::from_pssz::<String>(&reply.body).unwrap();
    assert!(
        reply.method == ERROR
            && said.starts_with(&format!("{}: bank may not ", api::NOT_THE_CALLER)),
        "{said}"
    );
    assert_eq!(rows(&store, "Asking"), 0);
    // And the list that is good is taken.
    recorded_all(
        &mut store,
        "shop",
        &[good(), from_shop(Address::own("alice"))],
    );
}

/// STANDING PERMISSIONS ANSWER FOR A LIST ONLY IF THEY COVER EVERY LINE,
/// and then each line is counted against its own permission as a single
/// request would be; otherwise the WHOLE list is asked about and nothing
/// is added or counted. The faults: the covered lines added (a part of a
/// list); a permission counted for a list that was then asked about (a
/// limit passed mid-list after earlier lines were counted); a list not
/// counted at all.
#[test]
fn standing_permissions_answer_for_a_list_only_when_they_cover_every_line() {
    let mut store = wallet_of_alice();
    allowed_in_future(&mut store, "shop", "bob", "2", "3");
    allowed_in_future(&mut store, "shop", "carol", "2", "5");
    let taken = |store: &mut Store| -> Vec<(String, String)> { permissions(store) };
    assert_eq!(
        taken(&mut store),
        vec![
            ("bob".to_string(), "0.0000".to_string()),
            ("carol".to_string(), "0.0000".to_string())
        ]
    );
    let now = |bob: &str, carol: &str| {
        vec![
            ("bob".to_string(), bob.to_string()),
            ("carol".to_string(), carol.to_string()),
        ]
    };
    // EVERY LINE COVERED: nobody is asked, the transfers are added in the
    // order given with the wallet's word `standing`, and each is counted.
    let (reply, out) = pays_all(
        &mut store,
        "shop",
        &[psi("1", "carol", "c"), psi("1", "bob", "b")],
        "",
    );
    assert_eq!(reply, Ok(true));
    assert!(
        !out.iter().any(|e| e.method == "present"),
        "nobody is asked"
    );
    assert_eq!(
        added_all(&out, Allowed::Standing),
        vec![
            moved(1, own("alice"), own("carol"), 10000, "c"),
            moved(1, own("alice"), own("bob"), 10000, "b"),
        ]
    );
    assert_eq!(
        rows(&store, "Asking"),
        0,
        "and nothing is recorded as a request"
    );
    assert_eq!(taken(&mut store), now("1.0000", "1.0000"));
    // ONLY SOME LINES COVERED (nothing covers dave; a sub-account is no
    // source a permission covers; over one payment's limit; over what is
    // left of bob's 3 after the line before it in the same list would
    // have been fine): the whole list is asked about, nothing is added,
    // nothing is counted, also for the lines BEFORE the one not covered.
    let not_covered: Vec<Vec<api::Payment>> = vec![
        vec![psi("1", "carol", ""), psi("1", "dave", "")],
        vec![
            psi("1", "carol", ""),
            line(
                1,
                "1",
                Address::held("alice", "alice", 16),
                Address::own("bob"),
                "",
            ),
        ],
        vec![psi("1", "carol", ""), psi("2.5", "bob", "")],
        vec![psi("2", "carol", ""), psi("2.0001", "bob", "")],
    ];
    let mut asked = Vec::new();
    for list in &not_covered {
        let (reply, out) = pays_all(&mut store, "shop", list, "");
        asked.push(needed(&reply.unwrap_err()));
        nothing_added(&out);
        assert_eq!(taken(&mut store), now("1.0000", "1.0000"), "{list:?}");
    }
    // Another app has no permission of the shop's.
    let (reply, out) = pays_all(
        &mut store,
        "bank",
        &[psi("1", "carol", ""), psi("1", "bob", "")],
        "",
    );
    needed(&reply.unwrap_err());
    nothing_added(&out);
    // The list that was asked about shows ALL its lines, and approved it
    // is added whole under that approval: not counted against a permission.
    let r = request(&mut store, &asked[0]).unwrap();
    assert_eq!(r.payments.len(), 2);
    decide(&mut store, &asked[0], true).unwrap();
    let (reply, out) = pays_all(&mut store, "shop", &not_covered[0], "");
    assert_eq!(reply, Ok(true));
    assert_eq!(added_all(&out, Allowed::Once).len(), 2);
    assert_eq!(taken(&mut store), now("1.0000", "1.0000"));
    // UP TO THE LIMIT is covered (bob: 1 taken, 2 more is the 3), and the
    // next list is one over it.
    let (reply, out) = pays_all(
        &mut store,
        "shop",
        &[psi("2", "bob", ""), psi("2", "carol", "")],
        "",
    );
    assert_eq!(reply, Ok(true));
    assert_eq!(added_all(&out, Allowed::Standing).len(), 2);
    assert_eq!(taken(&mut store), now("3.0000", "3.0000"));
    let (reply, out) = pays_all(
        &mut store,
        "shop",
        &[psi("1", "carol", ""), psi("0.0001", "bob", "")],
        "",
    );
    needed(&reply.unwrap_err());
    nothing_added(&out);
    assert_eq!(
        taken(&mut store),
        now("3.0000", "3.0000"),
        "carol's line was not counted"
    );
    // A list is approved once or declined: no standing permission is given on it.
    let (reply, _) = decide_standing(&mut store, &asked[2], "2", "5", 30);
    assert_eq!(
        reply.unwrap_err(),
        "a standing permission is given on one payment: a list of payments is approved once or declined"
    );
    assert_eq!(request(&mut store, &asked[2]).unwrap().state, "pending");
    assert_eq!(
        rows(&store, "StandingTo"),
        2,
        "bob's and carol's, as before"
    );
}

/// THE DEMO'S FAULT (2026-12-20): Balances, a pool share token never
/// accepted, Withdraw, Approve, and the transfer failed with "the account
/// has not accepted this token". A request to bring home a token the user
/// has not accepted says so, and the one yes adds the user's `accept`
/// BEFORE the transfer. The faults: the transfer added alone; the accept
/// added after it; an accept the request did not show.
#[test]
fn bringing_home_a_token_never_accepted_says_so_and_one_yes_adds_the_accept_before_the_transfer() {
    let mut store = wallet_with_an_exchange();
    let withdraw = Buy {
        from: Address::held("ex", "alice", 16),
        memo: "out",
        ..buy("0.0005", "alice")
    };
    let asks_for = |store: &mut Store, token: u32, buy: &Buy| {
        let body = psio::to_pssz(&(
            TX,
            token,
            buy.amount.to_string(),
            buy.from.clone(),
            buy.to.clone(),
            buy.memo.to_string(),
            buy.standing.clone(),
            buy.back.to_string(),
        ));
        let (reply, out) = asks(store, "ex", "request_payment", body);
        (
            reply.map(|body| psio::from_pssz::<bool>(&body).unwrap()),
            out,
        )
    };
    queries();
    let (reply, out) = asks_for(&mut store, 3, &withdraw);
    let id = needed(&reply.unwrap_err());
    nothing_added(&out);
    assert!(
        queries().iter().any(|q| q.contains(&not_accepted(3).0)),
        "the wallet read her own row of the token, itself"
    );
    let r = request(&mut store, &id).unwrap();
    assert_eq!(r.payments.len(), 1);
    assert!(
        r.payments[0].accepts,
        "the request says that approving also accepts the token"
    );
    assert_eq!(r.payments[0].to, Address::own("alice"));
    decide(&mut store, &id, true).unwrap();
    let (reply, out) = asks_for(&mut store, 3, &withdraw);
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![
            accepted(3),
            moved(3, held_by("ex", "alice", 16, 0), own("alice"), 5, "out"),
        ]
    );
    // DECLINED, nothing is accepted.
    let (reply, _) = asks_for(&mut store, 4, &withdraw);
    let no = needed(&reply.unwrap_err());
    assert!(request(&mut store, &no).unwrap().payments[0].accepts);
    decide(&mut store, &no, false).unwrap();
    let (reply, out) = asks_for(&mut store, 4, &withdraw);
    assert_eq!(reply, Ok(false));
    nothing_added(&out);
    // A PAYMENT TO SOMEBODY ELSE is no acceptance of the user's, of a
    // token they hold or not; and INTO THE USER'S OWN BALANCE OF A TOKEN
    // THEY HOLD nothing is accepted and the node is not asked (the
    // wallet's tables say it).
    queries();
    let elsewhere = recorded(&mut store, "shop", &buy("1", "bob"));
    assert!(!request(&mut store, &elsewhere).unwrap().payments[0].accepts);
    let home = Buy {
        from: Address::held("alice", "alice", 16),
        ..buy("1", "alice")
    };
    node_says(
        r#"trustee: "alice", beneficiary: "alice", kind: 16, tag: "0""#,
        r#"{"data":{"address":{"amount":"20000","terms":3,"orders":0},"token":{"precision":4}}}"#,
    );
    let held = recorded(&mut store, "shop", &home);
    assert!(!request(&mut store, &held).unwrap().payments[0].accepts);
    assert!(
        !queries().iter().any(|q| q.contains("holder(")),
        "no acceptance is read for a token the wallet's tables hold a balance of"
    );
    decide(&mut store, &held, true).unwrap();
    let (reply, out) = pays(&mut store, "shop", &home);
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![moved(
            1,
            held_by("alice", "alice", 16, 0),
            own("alice"),
            10000,
            "tea"
        )]
    );
}

/// IN A LIST: the accept is added ONCE for a token, before that token's
/// FIRST transfer into the user's balance (not before the whole list, and
/// not once a line), and each line that needs it says so. The faults: an
/// accept a line; the accepts gathered at the front or the end; a line
/// that does not say it.
#[test]
fn a_list_accepts_a_token_once_before_its_first_transfer_and_says_so_on_each_line() {
    let mut store = wallet_with_an_exchange();
    let home = |token: u32, amount: &str, tag: u64| {
        line(
            token,
            amount,
            Address {
                tag,
                ..Address::held("ex", "alice", 16)
            },
            Address::own("alice"),
            "out",
        )
    };
    let list = [
        // Into what the exchange holds for her: no acceptance of hers.
        line(
            1,
            "1",
            Address::default(),
            Address::held("ex", "alice", 16),
            "in",
        ),
        home(3, "0.0005", 0),
        home(4, "0.0030", 0),
        home(3, "0.0020", 5),
    ];
    let id = recorded_all(&mut store, "ex", &list);
    let r = request(&mut store, &id).unwrap();
    assert_eq!(
        r.payments
            .iter()
            .map(|p| (p.token, p.accepts))
            .collect::<Vec<_>>(),
        vec![(1, false), (3, true), (4, true), (3, true)]
    );
    decide(&mut store, &id, true).unwrap();
    let (reply, out) = pays_all(&mut store, "ex", &list, "");
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![
            moved(1, own("alice"), held_by("ex", "alice", 16, 0), 10000, "in"),
            accepted(3),
            moved(3, held_by("ex", "alice", 16, 0), own("alice"), 5, "out"),
            accepted(4),
            moved(4, held_by("ex", "alice", 16, 0), own("alice"), 30, "out"),
            moved(3, held_by("ex", "alice", 16, 5), own("alice"), 20, "out"),
        ]
    );
}

/// WHAT THE PERSON CANNOT COVER: the record says which line, reckoned
/// line after line (what an earlier line takes is gone, what it brings is
/// there), and an approval of such a request is refused in words: nothing
/// is decided and nothing can be added. Declining stays. The faults: each
/// line held to the balance by itself (two lines of 60 out of 100); what
/// an earlier line brings not counted; an approval recorded all the same.
#[test]
fn a_line_the_person_cannot_cover_is_said_and_its_approval_is_refused_in_words() {
    let mut store = wallet_with_an_exchange();
    let short = |store: &mut Store, id: &str| -> Vec<bool> {
        request(store, id)
            .unwrap()
            .payments
            .iter()
            .map(|p| p.short)
            .collect()
    };
    // 100 psi: 60 and 60 is 20 short at the SECOND line; the third, of
    // another token, is covered.
    let list = [
        psi("60", "bob", ""),
        psi("60", "carol", ""),
        line(2, "50", Address::default(), Address::own("bob"), ""),
    ];
    let id = recorded_all(&mut store, "shop", &list);
    assert_eq!(short(&mut store, &id), [false, true, false]);
    let (reply, out) = asks(
        &mut store,
        VIEW,
        "decide",
        psio::to_pssz(&(id.clone(), true)),
    );
    assert_eq!(
        reply.unwrap_err(),
        "You do not have enough for payment 2 of 3 (60.0000 psi): this cannot be approved. You can decline it."
    );
    assert!(!out
        .iter()
        .any(|e| e.method == "dismiss" || e.method == "dismiss_to"));
    assert_eq!(request(&mut store, &id).unwrap().state, "pending");
    assert_eq!(rows(&store, "Approved"), 0);
    let (reply, out) = pays_all(&mut store, "shop", &list, "");
    assert_eq!(needed(&reply.unwrap_err()), id, "it still waits");
    nothing_added(&out);
    decide(&mut store, &id, false).unwrap();
    assert_eq!(pays_all(&mut store, "shop", &list, "").0, Ok(false));
    // WHAT A LINE BRINGS IS THERE FOR THE NEXT: 0.0010 of the share comes
    // home (she has none in her balance) and 0.0010 of it is then paid on.
    let through = [
        line(
            3,
            "0.0010",
            Address::held("ex", "alice", 16),
            Address::own("alice"),
            "",
        ),
        line(
            3,
            "0.0010",
            Address::default(),
            Address::held("ex", "alice", 17),
            "",
        ),
    ];
    let id = recorded_all(&mut store, "ex", &through);
    assert_eq!(short(&mut store, &id), [false, false]);
    decide(&mut store, &id, true).unwrap();
    // ... and one unit more than the exchange holds for her there is not.
    let over = [line(
        3,
        "0.0011",
        Address::held("ex", "alice", 16),
        Address::own("alice"),
        "",
    )];
    let id = recorded_all(&mut store, "ex", &over);
    assert_eq!(short(&mut store, &id), [true]);
    assert_eq!(
        decide(&mut store, &id, true).unwrap_err(),
        "You do not have 0.0011 ex.#3 there: this cannot be approved. You can decline it."
    );
    // A SINGLE REQUEST likewise, and with "and in future" too.
    let much = recorded(&mut store, "shop", &buy("100.0001", "bob"));
    assert_eq!(short(&mut store, &much), [true]);
    let words = "You do not have 100.0001 psi there: this cannot be approved. You can decline it.";
    assert_eq!(decide(&mut store, &much, true).unwrap_err(), words);
    assert_eq!(
        decide_standing(&mut store, &much, "200", "500", 30)
            .0
            .unwrap_err(),
        words
    );
    assert_eq!(
        (rows(&store, "StandingTo"), rows(&store, "Standing")),
        (0, 0)
    );
    // All of it is covered: exactly the balance.
    let all = recorded(&mut store, "shop", &buy("100", "bob"));
    assert_eq!(short(&mut store, &all), [false]);
    decide(&mut store, &all, true).unwrap();
}

/// A HASHED ACCOUNT IS A PARTY AS ANY OTHER: as the app that asks and as
/// a destination of a line, kept and shown by its spelling, and the
/// actions carry its number. The fault: a list keyed or compared by a
/// text that a hashed account's number is not.
#[test]
fn a_hashed_account_asks_for_a_list_and_is_paid_by_one() {
    let mut store = wallet_of_alice();
    let app = "abcdefghijklmnopqrstuvwx";
    assert!(account(app).is_hashed());
    let list = [psi("1", app, "fee"), psi("2", "bob", "price")];
    let id = recorded_all(&mut store, app, &list);
    let r = request(&mut store, &id).unwrap();
    assert_eq!((r.asker.as_str(), r.sender.as_str()), (app, app));
    // (Two addresses are equal by the numbers of their accounts: what is
    // SHOWN is looked at as text. The spelling, not the `#` text of its number.)
    assert_eq!(
        (
            r.payments[0].to.trustee.as_str(),
            r.payments[0].to.beneficiary.as_str()
        ),
        (app, app)
    );
    // The same list with the hashed account written as the text of its
    // number is no request at all: a place is kept by a spelling.
    let numbered = account(app).to_string();
    let (reply, _) = pays_all(
        &mut store,
        app,
        &[psi("1", &numbered, "fee"), psi("2", "bob", "price")],
        "",
    );
    assert_eq!(
        reply,
        Err("payment 1: Use the account's full name.".to_string())
    );
    decide(&mut store, &id, true).unwrap();
    let (reply, out) = pays_all(&mut store, app, &list, "");
    assert_eq!(reply, Ok(true));
    assert_eq!(
        added_all(&out, Allowed::Once),
        vec![
            moved(1, own("alice"), own(app), 10000, "fee"),
            moved(1, own("alice"), own("bob"), 20000, "price"),
        ]
    );
}
