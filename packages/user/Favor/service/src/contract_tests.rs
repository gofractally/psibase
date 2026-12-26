//! Fresh-chain contract tests. No running node, UI, plugins, or demo identities.
//!
//! A unit is its code and an amount a whole number of the unit's smallest
//! steps in every action these tests send and every answer they read: no
//! test writes either as text, because no door takes one.
use super::*;

use psibase::*;
use serde_json::{json, Value};

const A: AccountNumber = account!("alice");
const B: AccountNumber = account!("bob");
const C: AccountNumber = account!("carol");
const D: AccountNumber = account!("dan");
const Q: AccountNumber = account!("favor+1");
const RETURN_TOO_MUCH: &str =
    "A favor returned cannot be more than the favors you have shown this person";
const SIGN_IN: &str = "Sign in to Favor to see the favors you have given and been shown";

use favor_core::{BTC, HOUR, PSI, USD};
/// An amount is a whole number of a unit's smallest steps, here as in
/// every action and every answer. `S` is a hundred million of them: the
/// figures of these tests are its multiples and its parts. (How many
/// places a unit has is how an amount of it is written for a person; it
/// changes nothing the ledger does.)
const S: u64 = 100_000_000;
/// A code that is no unit's.
const NO_UNIT: Unit = Unit(999);
/// What a side accepts that takes whatever the other extends it, now and
/// later: the most an amount may be.
const ALL: u64 = routing::MAX_AMOUNT;
/// The kinds of a history entry, BY NUMBER: what a receipt stores and what
/// every answer gives. (The numbers themselves, so that a test here fails
/// if one ever changes.)
const SHOWN_TO_YOU: u8 = 1;
const SHOWN_BY_YOU: u8 = 2;
const PASSED_ON: u8 = 3;
const RETURN_RECORDED: u8 = 4;
const RETURNED: u8 = 5;
const INVITE_SHOWN_TO_YOU: u8 = 6;
const INVITE_SHOWN_BY_YOU: u8 = 7;
/// What an action is refused with when a string (`BoundedString`) or a
/// list (`BoundedList`) of its arguments is longer than its bound: it is
/// refused where the arguments are read, before the action runs.
fn too_long(action: &str, kind: &str) -> String {
    format!("invalid argument encoding for {action}: pssz: {kind} overflow")
}

/// A reference for a test, from a word: 16 bytes that only that word
/// gives (the first 16 of its SHA-256). A client plugin makes a reference
/// from its host's randomness; a test names its own so that it can use
/// one twice.
pub(crate) fn refer(word: &str) -> Reference {
    use sha2::Digest;
    sha2::Sha256::digest(word.as_bytes())[..16]
        .try_into()
        .unwrap()
}

/// Where `line` is listed for `who`, one of its two accounts (`class`).
fn class_of(line: &Line, who: AccountNumber) -> u8 {
    if who == line.low {
        line.low_class
    } else {
        line.high_class
    }
}
/// What `who` accepts on `line` of what the other extends it.
fn accept_of(line: &Line, who: AccountNumber) -> u64 {
    if who == line.low {
        line.low_accept
    } else {
        line.high_accept
    }
}

/// A string argument of an action (a note).
fn text<const N: usize>(text: &str) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString(text.to_string())
}
/// A list of bytes as an action's argument (a sealed way, a key).
fn bytes<const N: usize>(bytes: &[u8]) -> psio::pssz::BoundedBytes<N> {
    psio::pssz::BoundedList(bytes.to_vec())
}

/// One request of the query service's pql doors, with `login` (empty: as
/// nobody) and these headers: the reply's bytes. `through`: the app whose
/// host is asked to hand the request on (`<app>/proxy/favor/...`), as a
/// page of that app would; none: favor's own host.
pub(crate) fn door(
    chain: &Chain,
    login: &str,
    headers: &[HttpHeader],
    through: Option<AccountNumber>,
    post: psio::graphql::Post,
) -> Result<Vec<u8>, String> {
    let (method, target, content_type, body) = match post {
        psio::graphql::Post::Schema => ("GET", "/pql-schema", "", Vec::new()),
        psio::graphql::Post::Query(body) => {
            ("POST", "/pql", "application/octet-stream", body.to_vec())
        }
    };
    let mut headers = headers.to_vec();
    if !login.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {login}")));
    }
    let reply = chain
        .http(&HttpRequest {
            host: format!("{}.psibase.io", through.unwrap_or(Wrapper::SERVICE)),
            method: method.into(),
            target: (if through.is_some() {
                format!("/proxy/{}{target}", Wrapper::SERVICE)
            } else {
                target.to_string()
            })
            .into(),
            contentType: content_type.into(),
            headers,
            body: body.into(),
        })
        .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!(
            "status {}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    Ok(reply.body.to_vec())
}

/// A query with `login`; the whole reply. It is sent as pql, the only form
/// the service takes: psio's client fetches the schema the service
/// publishes, compiles the text against it, posts the compiled query to
/// `/pql` and writes the pssz answer out as a GraphQL response (`data`,
/// and `errors` for the fields that were refused): what a client plugin's
/// host does with the plugin's text. A text the schema does not have is
/// the client's own refusal, given here as the reply's error.
pub(crate) fn ask_as(chain: &Chain, login: &str, headers: &[HttpHeader], query: &str) -> Value {
    ask_through(chain, None, login, headers, query)
}

/// As [`ask_as`], through another app's host where `through` names one.
pub(crate) fn ask_through(
    chain: &Chain,
    through: Option<AccountNumber>,
    login: &str,
    headers: &[HttpHeader],
    query: &str,
) -> Value {
    let handlers = psibase::schema_handlers();
    match psio::graphql::Client::plain_json().graphql::<String>(
        query,
        &psio::graphql::Variables::new(),
        Some(&handlers),
        |post| door(chain, login, headers, through, post),
    ) {
        Ok(answer) => serde_json::from_str(&answer)
            .unwrap_or_else(|error| panic!("{query}: {error}: {answer}")),
        Err(error) => json!({ "errors": [{ "message": error.to_string() }] }),
    }
}

/// A page of a connection as `user`: the nodes' `field`, and the page info.
pub(crate) fn page_of(
    chain: &Chain,
    login: &str,
    list: &str,
    args: &str,
    field: &str,
) -> (Vec<Value>, Value) {
    let args = if args.is_empty() {
        String::new()
    } else {
        format!("({args})")
    };
    let reply = ask_as(chain, login, &[], &format!("{{ {list}{args} {{ edges {{ cursor node {{ {field} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}"));
    assert!(reply.get("errors").is_none(), "{list}{args}: {reply}");
    let page = &reply["data"][list];
    let edges = page["edges"].as_array().unwrap();
    // The page's two ends are its first and last rows' cursors.
    assert_eq!(
        page["pageInfo"]["startCursor"],
        edges
            .first()
            .map_or(Value::Null, |edge| edge["cursor"].clone())
    );
    assert_eq!(
        page["pageInfo"]["endCursor"],
        edges
            .last()
            .map_or(Value::Null, |edge| edge["cursor"].clone())
    );
    (
        edges
            .iter()
            .map(|edge| edge["node"][field].clone())
            .collect(),
        page["pageInfo"].clone(),
    )
}

struct Fixture {
    chain: Chain,
}
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preview {
    payee: AccountNumber,
    /// The unit's code.
    unit: u16,
    amount: u64,
    total: u64,
    fee: u64,
    /// The reference: 16 bytes.
    reference: Reference,
    /// The sealed way: an envelope's bytes.
    encoded_route: Vec<u8>,
}
impl Preview {
    fn action(&self, payer: AccountNumber) -> Action {
        self.with_note(payer, "private coffee note")
    }
    fn with_note(&self, payer: AccountNumber, memo: &str) -> Action {
        Wrapper::pack_from(payer).pay(
            self.payee,
            Unit(self.unit),
            self.amount,
            self.total,
            bytes(&self.encoded_route),
            self.reference,
            text(memo),
        )
    }
}
impl Fixture {
    fn new() -> Self {
        Self::with_key(true)
    }
    fn with_key(provision: bool) -> Self {
        Self::with_code(
            include_bytes!(env!("FAVOR_TEST_SERVICE")),
            include_bytes!(env!("FAVOR_TEST_QUERY_SERVICE")),
            provision,
        )
    }
    /// A chain with this code as `favor` and `favor+1`.
    fn with_code(service: &[u8], queries: &[u8], provision: bool) -> Self {
        let chain = Chain::test_chain();
        chain.deploy_service(Wrapper::SERVICE, service).unwrap();
        // A subaccount is created by its primary account, matching production
        // account-name policy rather than bypassing it through the tester.
        services::accounts::Wrapper::push_from(&chain, Wrapper::SERVICE)
            .newAccount(
                Q,
                services::auth_any::SERVICE,
                services::accounts::NewAccountMode::RequireNew,
            )
            .get()
            .unwrap();
        services::setcode::Wrapper::push_from(&chain, Q)
            .setCode(Q, 0, 0, queries.to_vec().into())
            .get()
            .unwrap();
        services::http_server::Wrapper::push_from(&chain, Wrapper::SERVICE)
            .registerServer(Q)
            .get()
            .unwrap();
        for user in [A, B, C, D] {
            chain.new_account(user).unwrap();
        }
        if provision {
            Wrapper::push(&chain)
                .rotate_key(bytes(&[42; 32]))
                .get()
                .unwrap();
        }
        Self { chain }
    }
    /// A TIE IN EFFECT, in USD: `who` sets its whole side of its tie with
    /// `peer` (it extends `amount` and takes whatever `peer` extends), and
    /// where `peer` has not set its own side yet, `peer` takes what it is
    /// extended and says nothing else ([`Fixture::accept`]). Each
    /// direction of a tie is an offer and an acceptance, and it takes both
    /// for anything to move: a network of these tests is made of ties both
    /// have acted on. A test that is about a side that has NOT acted sends
    /// `set_line` itself.
    fn line(
        &self,
        who: AccountNumber,
        peer: AccountNumber,
        amount: u64,
        fee: u32,
        forwarding: bool,
    ) {
        self.line_in(who, peer, USD, amount, fee, forwarding);
    }
    /// [`Fixture::line`] in any unit.
    fn line_in(
        &self,
        who: AccountNumber,
        peer: AccountNumber,
        unit: Unit,
        amount: u64,
        fee: u32,
        forwarding: bool,
    ) {
        Wrapper::push_from(&self.chain, who)
            .set_line(peer, unit, amount, ALL, fee, forwarding)
            .get()
            .unwrap();
        self.accept(peer, who, unit);
    }
    /// `who` takes whatever `peer` extends it in `unit`, where it has not
    /// set its own side of that tie: it extends nothing, keeps nothing and
    /// passes nothing on (what a side that was never set is, but for the
    /// acceptance). Where it has set its side, nothing is sent: what it
    /// set stands.
    fn accept(&self, who: AccountNumber, peer: AccountNumber, unit: Unit) {
        let acted = self
            .chain
            .open::<Line, Lines>()
            .get_index_by_pair()
            .get(&pair_key(unit, who, peer))
            .is_some_and(|line| class_of(&line, who) == class::OWN);
        if !acted {
            Wrapper::push_from(&self.chain, who)
                .set_line(peer, unit, 0, ALL, 0, false)
                .get()
                .unwrap();
        }
    }
    fn query(&self, user: Option<AccountNumber>, query: &str) -> Value {
        let token = user
            .map(|u| self.chain.login(u, Wrapper::SERVICE).unwrap())
            .unwrap_or_default();
        ask_as(&self.chain, &token, &[], query)
    }
    fn preview_result(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        unit: Unit,
        amount: u64,
        reference: &str,
        secret: Option<&[u8; 32]>,
    ) -> Value {
        self.quote_under(payer, payee, unit, amount, &refer(reference), secret)
    }
    /// A quote asked for under these bytes as its reference.
    fn quote_under(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        unit: Unit,
        amount: u64,
        reference: &[u8],
        secret: Option<&[u8; 32]>,
    ) -> Value {
        let secret = secret
            .map(|s| format!(",requestSecret:{}", answers::bytes(s)))
            .unwrap_or_default();
        // The unit and the amount are numbers in the query's text, as in its answer.
        self.query(Some(payer), &format!("{{quote(payee:{},unit:{},amount:{},reference:{}{}){{payee unit amount total fee reference encodedRoute}}}}", json!(payee), unit.0, amount, answers::bytes(reference), secret))
    }
    fn preview(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        amount: u64,
        reference: &str,
        secret: Option<&[u8; 32]>,
    ) -> Preview {
        let result = self.preview_result(payer, payee, USD, amount, reference, secret);
        assert!(result.get("errors").is_none(), "{result}");
        serde_json::from_value(result["data"]["quote"].clone()).unwrap()
    }
    fn signed_transaction(&self, actions: Vec<Action>) -> SignedTransaction {
        // Different TAPOS prevents the platform's duplicate-transaction check from
        // masking the contract's own idempotency/reference rejection.
        self.chain.start_block();
        self.pack_transaction(actions)
    }
    fn pack_transaction(&self, actions: Vec<Action>) -> SignedTransaction {
        let mut tx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        self.chain.fill_tapos(&mut tx, 10);
        SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        }
    }
    fn push(&self, actions: Vec<Action>) -> TransactionTrace {
        let trace = self.chain.push(&self.pack_transaction(actions));
        // HTTP queries read the committed head, so finish the transaction's
        // block just as ChainPusher does before comparing query results.
        self.chain.start_block();
        trace
    }
    fn ok(&self, actions: Vec<Action>) {
        self.push(actions).ok().unwrap();
    }
    fn snapshot(&self) -> Vec<Vec<Vec<u8>>> {
        macro_rules! rows {
            ($record:ty, $table:ty) => {
                self.chain
                    .open::<$record, $table>()
                    .get_index_pk()
                    .iter()
                    .map(|r| psio::to_pssz(&r))
                    .collect()
            };
        }
        vec![
            rows!(Line, Lines),
            rows!(Receipt, Receipts),
            rows!(Counter, Counters),
            rows!(Payment, Payments),
            rows!(RouteKey, RouteKeys),
            rows!(Preference, Preferences),
            rows!(Request, Requests),
            rows!(Sequence, Sequences),
            rows!(Aside, Asides),
        ]
    }
    #[track_caller]
    fn reject(&self, actions: Vec<Action>, expected: &str) {
        let before = self.snapshot();
        let target = actions.last().unwrap().clone();
        let trace = self.push(actions);
        assert!(
            trace
                .error_text()
                .as_deref()
                .is_some_and(|e| e.contains(expected)),
            "expected {expected:?}; got {:?}",
            trace.error
        );
        fn failed_at(t: &ActionTrace, target: &Action, expected: &str) -> bool {
            (t.action.service == target.service
                && t.action.method == target.method
                && t.error_text()
                    .as_deref()
                    .is_some_and(|e| e.contains(expected)))
                || t.inner_traces.iter().any(|t| match &t.inner {
                    InnerTraceEnum::ActionTrace(t) => failed_at(t, target, expected),
                    _ => false,
                })
        }
        assert!(
            trace
                .action_traces
                .iter()
                .any(|t| failed_at(t, &target, expected)),
            "expected the specified action to reject, not an unrelated infrastructure failure"
        );
        assert!(
            before == self.snapshot(),
            "rejected transaction changed Favor tables"
        );
    }
    fn row(&self, a: AccountNumber, b: AccountNumber, unit: Unit) -> Line {
        self.chain
            .open::<Line, Lines>()
            .get_index_by_pair()
            .get(&pair_key(unit, a, b))
            .unwrap()
    }
    fn in_favor(&self, who: AccountNumber, peer: AccountNumber) -> i64 {
        let l = self.row(who, peer, USD);
        if who == l.low {
            l.balance
        } else {
            -l.balance
        }
    }
    fn time(&self) -> i64 {
        self.query(Some(A), "{settings{serverTime}}")["data"]["settings"]["serverTime"]
            .as_i64()
            .unwrap()
    }
    fn request(
        &self,
        owner: AccountNumber,
        n: u8,
        amount: u64,
        payer: Option<AccountNumber>,
        duration: i64,
    ) -> [u8; 32] {
        // A request's secret is 32 bytes and its name the SHA-256 of them.
        let secret = [n; 32];
        self.ok(vec![Wrapper::pack_from(owner).create_request(
            crypto::secret_hash(&secret),
            USD,
            amount,
            self.time() + duration,
            payer,
        )]);
        secret
    }
    fn network(&self) {
        self.line(B, A, 100 * S, 0, true);
        self.line(C, B, 100 * S, 0, true);
        self.line(B, C, 0, 10_000, true);
    }
    #[track_caller]
    fn unavailable(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        unit: Unit,
        amount: u64,
        reference: &str,
        secret: Option<&[u8; 32]>,
    ) {
        let before = self.snapshot();
        let result = self.preview_result(payer, payee, unit, amount, reference, secret);
        assert_eq!(result["errors"][0]["message"], INVALID, "{result}");
        assert!(before == self.snapshot(), "query changed objective state");
    }
}

#[test]
fn smoke_deployed_contract_and_authenticated_query() {
    let f = Fixture::new();
    f.line(B, A, 100 * S, 0, true);
    let result = f.query(
        Some(A),
        "{people{nodes{peer unit theyExtend}} settings{routingReady}}",
    );
    assert_eq!(
        result["data"]["people"]["nodes"],
        json!([{"peer": "bob", "unit": 840, "theyExtend": 100 * S}])
    );
    assert_eq!(result["data"]["settings"]["routingReady"], true);
}

#[test]
fn missing_routing_key_fails_closed_until_owner_provisions_it() {
    let f = Fixture::with_key(false);
    let g = Fixture::new();
    f.line(B, A, 100 * S, 0, true);
    g.line(B, A, 100 * S, 0, true);
    assert_eq!(
        f.query(Some(A), "{settings{routingReady}}")["data"]["settings"]["routingReady"],
        false
    );
    f.unavailable(A, B, USD, S, "unkeyed-001", None);
    let q = g.preview(A, B, S, "unkeyed-001", None);
    f.reject(vec![q.action(A)], INVALID);
    f.ok(vec![Wrapper::pack().rotate_key(bytes(&[42; 32]))]);
    let q = f.preview(A, B, S, "key-ready-01", None);
    f.ok(vec![q.action(A)]);
}

#[test]
fn authenticated_invalid_routes_cannot_bypass_objective_validation() {
    let f = Fixture::new();
    f.network();
    f.line(D, C, 100 * S, 0, true);
    let q = f.preview(A, C, S, "bad-hop-0001", None);
    let e = Envelope::parse(&q.encoded_route).unwrap();
    let first = e.open(&[42; 32], A.value, 0).unwrap();
    let second = e.open(&[42; 32], B.value, 1).unwrap();
    let hops = vec![(A.value, first.clone()), (B.value, second.clone())];
    let mut variants = Vec::new();
    for slot in 0..2 {
        for field in [
            "missing",
            "revision",
            "zero",
            "oversized",
            "wrong-amount",
            "end",
        ] {
            let mut bad = hops.clone();
            match field {
                "missing" => bad[slot].1.line = 999,
                "revision" => bad[slot].1.revision += 1,
                "zero" => bad[slot].1.amount = 0,
                "oversized" => bad[slot].1.amount = routing::MAX_AMOUNT + 1,
                "wrong-amount" => bad[slot].1.amount += 1,
                "end" => bad[slot].1.end = !bad[slot].1.end,
                _ => unreachable!(),
            }
            variants.push((e.context.clone(), bad));
        }
    }
    let mut bad = hops.clone();
    bad[0].1.line = f.row(C, D, USD).id;
    variants.push((e.context.clone(), bad));
    let mut bad = hops.clone();
    bad[1].1.line = first.line;
    variants.push((e.context.clone(), bad)); // cycle to payer
    for field in ["zero", "total", "future"] {
        let mut c = e.context.clone();
        match field {
            "zero" => c.amount = 0,
            "total" => c.total = c.amount - 1,
            "future" => c.expires_at = f.time() + 600,
            _ => unreachable!(),
        };
        variants.push((c, hops.clone()));
    }
    for (context, hops) in variants {
        let mut bad = q.clone();
        bad.amount = context.amount;
        bad.total = context.total;
        bad.encoded_route =
            Envelope::seal(&[42; 32], context, &hops, &[31; crypto::RANDOM]).unwrap();
        f.reject(vec![bad.action(A)], INVALID);
    }
    f.ok(vec![q.action(A)]);
}

#[test]
fn line_settings_are_bilateral_isolated_and_validate_inputs() {
    let f = Fixture::new();
    let set =
        |p, unit: Unit, a: u64, fee| Wrapper::pack_from(A).set_line(p, unit, a, ALL, fee, true);
    f.reject(
        vec![set(A, USD, S, 0)],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![set(account!("nobody"), USD, S, 0)],
        "Account does not exist",
    );
    // A unit is one of the built-in ones, by its code: no other number is one.
    for code in [0, 1, 839, 841, 999, 1004, u16::MAX] {
        assert!(!favor_core::known(Unit(code)), "{code}");
        f.reject(vec![set(B, Unit(code), S, 0)], favor_core::UNKNOWN);
    }
    // An amount is a whole number by its type: there is no text to refuse.
    // What is refused is more than the most an amount may be.
    for a in [routing::MAX_AMOUNT + 1, 1 << 53, u64::MAX] {
        f.reject(vec![set(B, USD, a, 0)], "Amount too large");
    }
    f.reject(
        vec![set(B, USD, S, 1_000_001)],
        "Routing fee cannot exceed 100%",
    );
    // What is accepted is an amount as well, and is refused as one.
    for a in [routing::MAX_AMOUNT + 1, 1 << 53, u64::MAX] {
        f.reject(
            vec![Wrapper::pack_from(A).set_line(B, USD, S, a, 0, true)],
            "Amount too large",
        );
    }
    // Each of the two sets its own side with its own `set_line` (not the
    // fixture's `line`, which has the other accept as well: this test
    // counts what each call wrote).
    f.ok(vec![Wrapper::pack_from(A).set_line(
        B,
        USD,
        10 * S,
        3 * S,
        12_345,
        false,
    )]);
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        USD,
        20 * S,
        ALL,
        54_321,
        true,
    )]);
    let l = f.row(A, B, USD);
    assert_eq!(l.revision, 2);
    assert_eq!((accept_of(&l, A), accept_of(&l, B)), (3 * S, ALL));
    assert_eq!((class_of(&l, A), class_of(&l, B)), (class::OWN, class::OWN));
    let (a_limit, b_limit, a_fee, b_fee, a_forward) = if l.low == A {
        (
            l.low_limit,
            l.high_limit,
            l.low_fee,
            l.high_fee,
            l.low_forward,
        )
    } else {
        (
            l.high_limit,
            l.low_limit,
            l.high_fee,
            l.low_fee,
            l.high_forward,
        )
    };
    assert_eq!(
        (a_limit, b_limit, a_fee, b_fee, a_forward),
        (10 * S, 20 * S, 12_345, 54_321, false)
    );
    f.ok(vec![set(B, BTC, routing::MAX_AMOUNT, 1_000_000)]);
    assert_eq!(f.row(A, B, BTC).balance, 0);
    assert_eq!(f.row(A, B, USD).revision, 2);
    // The first and the last of the table, and the least there is of one.
    f.ok(vec![
        set(B, Unit(favor_core::CODES[0]), 0, 0),
        set(B, Unit(*favor_core::CODES.last().unwrap()), 1, 0),
    ]);
}

#[test]
fn direct_mutual_payments_cross_zero_and_reduced_limits_preserve_the_balance() {
    let f = Fixture::new();
    f.line(B, A, 10 * S, 0, false);
    let q = f.preview(A, B, 10 * S, "direct-0001", None);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), 10 * S as i64);
    f.unavailable(A, B, USD, 1, "no-capacity", None);
    f.line(B, A, 0, 0, false);
    assert_eq!(f.in_favor(B, A), 10 * S as i64);
    let q = f.preview(B, A, 4 * S, "reverse-001", None);
    f.ok(vec![q.action(B)]);
    assert_eq!(f.in_favor(B, A), 6 * S as i64);
    f.line(A, B, 20 * S, 0, false);
    let q = f.preview(B, A, 8 * S, "cross-zero-1", None);
    f.ok(vec![q.action(B)]);
    assert_eq!(f.in_favor(A, B), 2 * S as i64);
    // A may return what stands on record although B extends no further good will.
    let q = f.preview(A, B, 2 * S, "zero-again-1", None);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(A, B), 0);
    f.unavailable(A, B, BTC, S, "other-unit-1", None);
}

#[test]
fn multihop_fees_receipts_and_shared_reference_replay_checks() {
    let f = Fixture::new();
    f.network();
    let before = f.snapshot();
    let q = f.preview(A, C, 20 * S, "multi-hop-01", None);
    assert!(before == f.snapshot(), "preview writes objective state");
    assert_eq!((q.total, q.fee), (202 * S / 10, 2 * S / 10));
    // The sealed way is bytes of one length whatever the way is, with all
    // seven layers, and does not name the one it goes by way of.
    assert_eq!(q.encoded_route.len(), crypto::ENVELOPE);
    let envelope = Envelope::parse(&q.encoded_route).unwrap();
    assert_eq!(envelope.layers.len(), 7);
    assert_eq!(
        (
            envelope.context.payer,
            envelope.context.payee,
            envelope.context.unit,
            envelope.context.amount,
            envelope.context.total
        ),
        (A.value, C.value, USD.0, 20 * S, 202 * S / 10)
    );
    assert!(!q
        .encoded_route
        .windows(8)
        .any(|bytes| bytes == B.value.to_le_bytes()));
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), 2_020_000_000);
    assert_eq!(f.in_favor(C, B), 2_000_000_000);
    let rows: Vec<_> = f
        .chain
        .open::<Receipt, Receipts>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(rows.len(), 3);
    let r = rows.iter().find(|r| r.owner == B).unwrap();
    assert_eq!(
        (
            r.kind,
            r.incoming,
            r.outgoing,
            r.received - r.sent,
            r.memo.as_str()
        ),
        (PASSED_ON, Some(A), Some(C), 20_000_000, "")
    );
    for user in [A, C] {
        assert_eq!(
            rows.iter().find(|r| r.owner == user).unwrap().memo,
            "private coffee note"
        );
    }
    f.reject(
        vec![q.action(A)],
        "This payment reference has already been used",
    );
    // settle and pay share the sender's nonce namespace.
    f.reject(
        vec![Wrapper::pack_from(A).settle(B, USD, S, q.reference)],
        "This payment reference has already been used",
    );
    f.ok(vec![Wrapper::pack_from(C).settle(B, USD, S, q.reference)]);
}

#[test]
fn tampered_context_ciphertext_and_action_substitutions_are_atomic() {
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, S, "tamper-0001", None);
    // The envelope's bytes (crypto.rs has the layout): what it says of the
    // favor, then the nonce, the seven layers and the tag.
    let at = |offset: usize, with: &[u8]| {
        let mut bad = q.encoded_route.clone();
        bad[offset..offset + with.len()].copy_from_slice(with);
        bad
    };
    let flipped = |offset: usize| {
        let mut bad = q.encoded_route.clone();
        bad[offset] ^= 1;
        bad
    };
    let (nonce, layers, tag) = (
        crypto::CONTEXT,
        crypto::CONTEXT + crypto::NONCE,
        crypto::ENVELOPE - crypto::TAG,
    );
    // Another payer, payee, unit, amount, total: each a value that is
    // good in itself.
    let mut variants = vec![
        at(8, &D.value.to_le_bytes()),
        at(16, &B.value.to_le_bytes()),
        at(24, &BTC.0.to_le_bytes()),
        at(26, &(2 * S).to_le_bytes()),
        at(34, &S.to_le_bytes()),
    ];
    // One bit of each field of the context (epoch, payer, payee, unit,
    // amount, total, expiry, whether there is a request, its name, the
    // reference's first byte and its last), of the nonce and of the tag.
    for offset in [0, 8, 16, 24, 26, 34, 42, 50, 51, 83, 98, nonce, tag] {
        variants.push(flipped(offset));
    }
    for slot in 0..crypto::SLOTS {
        variants.push(flipped(layers + slot * crypto::LAYER));
    }
    // What is no envelope: nothing, one byte short, text.
    variants.extend([
        Vec::new(),
        q.encoded_route[..crypto::ENVELOPE - 1].to_vec(),
        b"{}".to_vec(),
        b"not-an-envelope".to_vec(),
    ]);
    for encoded_route in variants {
        let mut bad = q.clone();
        bad.encoded_route = encoded_route;
        f.reject(vec![bad.action(A)], INVALID);
    }
    for bad in [
        Preview {
            payee: B,
            ..q.clone()
        },
        Preview {
            unit: BTC.0,
            ..q.clone()
        },
        Preview {
            amount: 2 * S,
            ..q.clone()
        },
        Preview {
            total: S,
            ..q.clone()
        },
        Preview {
            reference: refer("changed-ref"),
            ..q.clone()
        },
    ] {
        f.reject(vec![bad.action(A)], INVALID);
    }
    f.reject(vec![q.action(D)], INVALID);
    f.ok(vec![q.action(A)]);
}

#[test]
fn key_rotation_expiry_and_capacity_changes_revalidate_at_execution() {
    let f = Fixture::new();
    f.network();
    f.reject(
        vec![Wrapper::pack_from(A).rotate_key(bytes(&[1; 32]))],
        "Only the service owner can rotate routing keys",
    );
    for len in [0, 31] {
        f.reject(
            vec![Wrapper::pack().rotate_key(bytes(&vec![1; len]))],
            "A 256-bit routing key is required",
        );
    }
    let q = f.preview(A, C, S, "key-old-001", None);
    f.ok(vec![Wrapper::pack().rotate_key(bytes(&[43; 32]))]);
    f.reject(vec![q.action(A)], INVALID);
    let q = f.preview(A, C, S, "expired-001", None);
    f.chain.start_block_after(Seconds::from_ticks(61).into());
    f.reject(vec![q.action(A)], INVALID);
    let q = f.preview(A, C, S, "revision-01", None);
    f.line(B, A, 99 * S, 0, true);
    f.reject(vec![q.action(A)], INVALID);
    // A concurrent payment changes capacity but does not change settings/revision.
    let q = f.preview(A, C, 90 * S, "capacity-01", None);
    let other = f.preview(A, B, 10 * S, "concurrent-1", None);
    f.ok(vec![other.action(A)]);
    f.reject(vec![q.action(A)], INVALID);
}

#[test]
fn forwarding_pause_and_lowest_total_fee_with_alternative_paths() {
    let f = Fixture::new();
    f.network();
    f.line(D, A, 100 * S, 0, true);
    f.line(C, D, 100 * S, 0, true);
    f.line(D, C, 0, 5_000, true);
    let q = f.preview(A, C, 20 * S, "cheapest-01", None);
    assert_eq!(q.total, 201 * S / 10);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), 0);
    assert_eq!(f.in_favor(D, A), 2_010_000_000);
    let stale = f.preview(A, C, S, "pause-old-1", None);
    f.line(D, C, 0, 5_000, false);
    f.reject(vec![stale.action(A)], INVALID);
    let q = f.preview(A, C, S, "alternate-1", None);
    assert_eq!(q.total, 101 * S / 100);
    f.ok(vec![q.action(A)]);
    f.line(B, C, 0, 10_000, false);
    f.unavailable(A, C, USD, S, "all-paused-1", None);
    let q = f.preview(B, C, S, "own-paused-1", None);
    assert_eq!(q.total, S);
    f.ok(vec![q.action(B)]);
}

/// NOBODY PASSES A FAVOR ON OVER A TIE THEY HAVE NOT SET THEIR OWN SIDE OF.
/// D extends B a large limit, and B has said nothing toward D: B's side of
/// that tie extends nothing, keeps nothing and passes nothing on. A, whom B
/// extends good will, finds no way to D by way of B, and a way sealed with
/// the service's own key is refused where it is applied. B's own act over
/// the same tie is B's to make. Once B sets its side toward D, passing on
/// (a limit of 0 is enough), the way is found and recorded by way of B.
#[test]
fn nobody_passes_a_favor_on_over_a_tie_they_have_not_set_their_own_side_of() {
    let f = Fixture::new();
    // (D's own `set_line` and no more: B does not answer it.)
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        1000 * S,
        ALL,
        0,
        true,
    )]);
    f.line(B, A, 100 * S, 0, true);
    // B's side of its tie with D, as D's `set_line` left it: not set.
    let side_of_b = |f: &Fixture| {
        let l = f.row(B, D, USD);
        if l.low == B {
            (l.low_limit, l.low_fee, l.low_forward)
        } else {
            (l.high_limit, l.high_fee, l.high_forward)
        }
    };
    f.unavailable(A, D, USD, S, "unset-side-01", None);
    assert_eq!(side_of_b(&f), (0, 0, false));
    assert_eq!(f.tie(B, D, USD)["yourForwarding"], false);
    assert_eq!(f.tie(D, B, USD)["theirForwarding"], false);

    // The same way, sealed with the service's own key (the query refused
    // to): `pay` checks the one in between for itself, and refuses it.
    let direct = f.preview(A, B, S, "unset-side-02", None);
    let mut context = Envelope::parse(&direct.encoded_route).unwrap().context;
    context.payee = D.value;
    let by_way_of_b = |f: &Fixture, context: crypto::Context| {
        let (first, second) = (f.row(A, B, USD), f.row(B, D, USD));
        let hop = |line: &Line, end| Hop {
            line: line.id,
            amount: S,
            revision: line.revision,
            end,
        };
        Preview {
            payee: D,
            encoded_route: Envelope::seal(
                &[42; 32],
                context,
                &[(A.value, hop(&first, false)), (B.value, hop(&second, true))],
                &[31; crypto::RANDOM],
            )
            .unwrap(),
            ..direct.clone()
        }
    };
    f.reject(vec![by_way_of_b(&f, context.clone()).action(A)], INVALID);

    // B's own act over the tie it has not set. (Before a tie's side was
    // an offer and an acceptance, B could record a favor D showed it at
    // once: what D extended counted without B's word. Now what D extends
    // is an offer, and an offer nobody accepted carries nothing, B's own
    // favor included.)
    f.unavailable(B, D, USD, 2 * S, "own-act-0000", None);
    // B accepts it and says nothing else: it extends nothing, keeps
    // nothing and passes nothing on. Now B records a favor D showed it,
    // directly. That is no passing on.
    f.ok(vec![
        Wrapper::pack_from(B).set_line(D, USD, 0, ALL, 0, false)
    ]);
    let q = f.preview(B, D, 2 * S, "own-act-0001", None);
    f.ok(vec![q.action(B)]);
    assert_eq!(f.in_favor(D, B), 2 * S as i64);
    assert_eq!(side_of_b(&f), (0, 0, false));
    // And nothing between others goes by way of B over it, though there
    // is room on it now: B does not pass on. Not by a quote, and not by
    // the way sealed by hand, which fails on that alone here.
    f.unavailable(A, D, USD, S, "unset-side-03", None);
    f.reject(vec![by_way_of_b(&f, context.clone()).action(A)], INVALID);

    // B sets its own side toward D: it extends nothing and keeps nothing,
    // and passes favors on.
    f.line(B, D, 0, 0, true);
    assert_eq!(side_of_b(&f), (0, 0, true));
    let q = f.preview(A, D, S, "by-way-of-b-1", None);
    assert_eq!((q.total, q.fee), (S, 0));
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), S as i64);
    assert_eq!(f.in_favor(D, B), 3 * S as i64);
    let passed: Vec<Receipt> = f
        .chain
        .open::<Receipt, Receipts>()
        .get_index_pk()
        .iter()
        .filter(|r| r.owner == B && r.kind == PASSED_ON)
        .collect();
    assert_eq!(passed.len(), 1);
    assert_eq!(
        (passed[0].incoming, passed[0].outgoing, passed[0].sent),
        (Some(A), Some(D), S)
    );
    // And the way sealed by hand is good now, at the tie's new revision.
    context.reference = refer("by-way-of-b-2");
    let mut again = by_way_of_b(&f, context);
    again.reference = refer("by-way-of-b-2");
    f.ok(vec![again.action(A)]);
    // B stops passing on: the way is gone again.
    f.line(B, D, 0, 0, false);
    f.unavailable(A, D, USD, S, "unset-side-04", None);
}

/// An invite is the inviter's act: the inviter's side of the tie it makes
/// passes favors on, and the newcomer's side, which the newcomer never
/// set, passes nothing on until the newcomer sets it.
#[test]
fn an_invites_newcomer_passes_nothing_on_until_it_sets_its_own_side() {
    let f = Fixture::with_invite();
    // D is the newcomer, A the inviter.
    f.ok(vec![f.invite_favor(D, A, INVITED)]);
    let sides = |f: &Fixture| {
        let line = f.row(A, D, PSI);
        if line.low == A {
            (line.low_forward, line.high_forward)
        } else {
            (line.high_forward, line.low_forward)
        }
    };
    // A extends D more good will. (Before the acceptance there was, this
    // made room toward A at once. Now it is an offer: D accepted the
    // invite's 200 by taking it and has accepted no more, so no more is in
    // effect, and D's side is as the invite left it.)
    f.ok(vec![Wrapper::pack_from(A).set_line(
        D,
        PSI,
        2 * INVITED,
        ALL,
        0,
        true,
    )]);
    f.unavailable(D, A, PSI, 1, "newcomer-more-1", None);
    // So that the tie has room toward A without D saying anything: A
    // records two of the invite's favor returned. And D extends C good
    // will, which C accepts, so that C has a way as far as D.
    f.ok(vec![Wrapper::pack_from(A).settle(
        D,
        PSI,
        2 * S,
        refer("newcomer-room-1"),
    )]);
    f.ok(vec![Wrapper::pack_from(D).set_line(
        C,
        PSI,
        100 * S,
        ALL,
        0,
        true,
    )]);
    f.accept(C, D, PSI);
    // C to A by way of the newcomer D: over D's side of the invite's tie.
    f.unavailable(C, A, PSI, S, "newcomer-way-1", None);
    assert_eq!(
        sides(&f),
        (true, false),
        "the inviter's side, the newcomer's"
    );
    // D's own act over that tie is D's to make.
    let q = f.preview_psi(D, A, S, "newcomer-own-1");
    f.ok(vec![q.action(D)]);
    // The newcomer sets its own side (accepting what it accepted): now it
    // passes favors on.
    f.ok(vec![
        Wrapper::pack_from(D).set_line(A, PSI, 0, INVITED, 0, true)
    ]);
    assert_eq!(sides(&f), (true, true));
    let q = f.preview_psi(C, A, S, "newcomer-way-2");
    f.ok(vec![q.action(C)]);
    assert_eq!(f.in_favor_of(D, C), S as i64);
    // (The invite's 200, less the two returned, with D's own favor and the
    // one passed on: 200 again, all that D accepts. It was 202 when A's
    // further good will counted without D's word.)
    assert_eq!(f.in_favor_of(A, D), INVITED as i64);
    f.unavailable(C, A, PSI, 1, "newcomer-way-3", None);
}

#[test]
fn smallest_unit_fee_rounding_hundred_percent_and_max_amount() {
    let f = Fixture::new();
    f.network();
    f.line(B, C, 0, 1, true);
    let q = f.preview(A, C, 1, "rounding-01", None);
    assert_eq!((q.total, q.fee), (2, 1));
    f.ok(vec![q.action(A)]);
    f.line(B, C, 0, 1_000_000, true);
    let q = f.preview(A, C, S, "full-fee-01", None);
    assert_eq!(q.total, 2 * S);
    f.ok(vec![q.action(A)]);
    f.line(D, A, routing::MAX_AMOUNT, 0, true);
    let q = f.preview(A, D, routing::MAX_AMOUNT, "maximum-001", None);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(D, A), routing::MAX_AMOUNT as i64);
    for amount in [0, routing::MAX_AMOUNT + 1, 1 << 53, u64::MAX] {
        f.unavailable(A, C, USD, amount, "bad-amount-1", None);
    }
    f.line(B, A, routing::MAX_AMOUNT, 0, true);
    f.line(C, B, routing::MAX_AMOUNT, 0, true);
    f.unavailable(A, C, USD, routing::MAX_AMOUNT, "fee-overflow", None);
}

#[test]
fn request_validation_owner_authorization_and_receiving_settings() {
    let f = Fixture::new();
    f.network();
    let expiry = f.time() + 3600;
    let create = |h: [u8; 32], unit: Unit, amount: u64, time, payer| {
        Wrapper::pack_from(C).create_request(h, unit, amount, time, payer)
    };
    // A name is 32 bytes by its type: arguments that hold fewer are
    // refused where they are read, before the action runs. (No text is a
    // name any more, so no text is checked for being one.)
    let mut short = create([0xab; 32], USD, S, expiry, None);
    short.rawData = short.rawData[..short.rawData.len() - 1].to_vec().into();
    f.reject(vec![short], "invalid argument encoding for create_request");
    for time in [0, f.time(), f.time() + 30 * 86400 + 10] {
        f.reject(
            vec![create([0xab; 32], USD, S, time, None)],
            "Choose an expiry within 30 days",
        );
    }
    f.reject(
        vec![create([0xab; 32], NO_UNIT, S, expiry, None)],
        favor_core::UNKNOWN,
    );
    f.reject(
        vec![create(
            [0xab; 32],
            USD,
            routing::MAX_AMOUNT + 1,
            expiry,
            None,
        )],
        "Amount too large",
    );
    f.reject(
        vec![create([0xab; 32], USD, S, expiry, Some(C))],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![create([0xab; 32], USD, S, expiry, Some(account!("nobody")))],
        "Account does not exist",
    );
    let secret = f.request(C, 1, S, Some(A), 3600);
    let hash = crypto::secret_hash(&secret);
    f.reject(
        vec![create(hash, USD, S, expiry, None)],
        "Payment request already exists",
    );
    // A request is withdrawn by its owner only: the name is looked up
    // under the sender, and A has none under it.
    f.reject(
        vec![Wrapper::pack_from(A).revoke_request(hash)],
        "Payment request not found",
    );
    assert!(f.stored_request(C, &hash).is_some());
    f.reject(
        vec![Wrapper::pack_from(C).revoke_request([0; 32])],
        "Payment request not found",
    );
    f.ok(vec![Wrapper::pack_from(C).set_receiving(true)]);
    assert_eq!(
        f.query(Some(C), "{settings{requestOnly}}")["data"]["settings"]["requestOnly"],
        true
    );
    assert_eq!(
        f.query(Some(A), "{settings{requestOnly}}")["data"]["settings"]["requestOnly"],
        false
    );
    f.unavailable(A, C, USD, S, "needs-request", None);
    f.ok(vec![Wrapper::pack_from(C).set_receiving(false)]);
    f.preview(A, C, S, "open-receive", None);
    // Withdrawing is C's, and deletes the request: a second withdrawal
    // finds none.
    f.ok(vec![Wrapper::pack_from(C).revoke_request(hash)]);
    assert!(f.stored_request(C, &hash).is_none());
    f.reject(
        vec![Wrapper::pack_from(C).revoke_request(hash)],
        "Payment request not found",
    );
}

#[test]
fn fixed_flexible_and_restricted_requests_are_checked_in_query_and_payment() {
    let f = Fixture::new();
    f.network();
    f.line(C, D, 100 * S, 0, true); // wrong payer has a working route, so payer rejection is meaningful
    let secret = f.request(C, 2, 2 * S, Some(A), 3600);
    f.unavailable(D, C, USD, 2 * S, "wrong-payer1", Some(&secret));
    f.unavailable(A, C, USD, S, "wrong-value1", Some(&secret));
    f.unavailable(A, B, USD, 2 * S, "wrong-owner1", Some(&secret));
    f.ok(vec![Wrapper::pack_from(C).set_line(
        B,
        BTC,
        100 * S,
        ALL,
        0,
        true,
    )]);
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        BTC,
        100 * S,
        ALL,
        0,
        true,
    )]);
    f.accept(A, B, BTC);
    // B passes favors on toward C in BTC too (its own side, its own
    // `set_line`, which takes what C extends it): there is a way in BTC,
    // so that it is the request's unit that refuses, not the lack of a way.
    f.ok(vec![Wrapper::pack_from(B).set_line(C, BTC, 0, ALL, 0, true)]);
    let open = f.preview_result(A, C, BTC, 2 * S, "btc-way-0001", None);
    assert!(open.get("errors").is_none(), "{open}");
    f.unavailable(A, C, BTC, 2 * S, "wrong-unit-1", Some(&secret));
    f.unavailable(A, C, USD, 2 * S, "wrong-secret", Some(&[0; 32]));
    // A secret is 32 bytes: bytes of another length open nothing.
    for bytes in [&[][..], &[2; 3], &[2; 31], &[2; 33]] {
        let asked = f.query(
            Some(A),
            &format!(
                "{{quote(payee:\"carol\",unit:840,amount:{},reference:{},requestSecret:{}){{total}}}}",
                2 * S,
                answers::bytes(&refer("wrong-secret")),
                answers::bytes(bytes)
            ),
        );
        assert_eq!(asked["errors"][0]["message"], INVALID, "{asked}");
    }
    let q = f.preview(A, C, 2 * S, "invoice-pay1", Some(&secret));
    // The sealed way names the request by its hash, never by its secret.
    let (secret_bytes, hash_bytes) = (secret, crypto::secret_hash(&secret));
    let holds = |what: &[u8]| {
        q.encoded_route
            .windows(what.len())
            .any(|bytes| bytes == what)
    };
    assert!(holds(&hash_bytes) && !holds(&secret_bytes));
    f.ok(vec![q.action(A)]);
    f.unavailable(A, C, USD, 2 * S, "used-invoice", Some(&secret));
    let mut replay = q.clone();
    replay.reference = refer("invoice-pay2");
    // Re-sealing with the test-only master key reaches the request's check
    // (the request was used, so its row is gone), rather than failing on the
    // original reference or envelope authentication.
    let e = Envelope::parse(&q.encoded_route).unwrap();
    let mut c = e.context.clone();
    c.reference = replay.reference;
    let first = e.open(&[42; 32], A.value, 0).unwrap();
    let second = e.open(&[42; 32], B.value, 1).unwrap();
    replay.encoded_route = Envelope::seal(
        &[42; 32],
        c,
        &[(A.value, first), (B.value, second)],
        &[22; crypto::RANDOM],
    )
    .unwrap();
    f.reject(vec![replay.action(A)], INVALID);
    let flexible = f.request(C, 3, 0, None, 3600);
    let q = f.preview(D, C, 1, "flexible-001", Some(&flexible));
    f.ok(vec![q.action(D)]);
    // Used: its row is gone.
    assert!(f
        .stored_request(C, &crypto::secret_hash(&flexible))
        .is_none());
}

#[test]
fn policy_changes_revocation_and_request_expiry_invalidate_issued_routes() {
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, S, "policy-old-1", None);
    f.ok(vec![Wrapper::pack_from(C).set_receiving(true)]);
    f.reject(vec![q.action(A)], INVALID);
    let secret = f.request(C, 4, S, None, 3600);
    let q = f.preview(A, C, S, "revoke-old-1", Some(&secret));
    f.ok(vec![
        Wrapper::pack_from(C).revoke_request(crypto::secret_hash(&secret))
    ]);
    f.reject(vec![q.action(A)], INVALID);
    f.unavailable(A, C, USD, S, "revoked-query", Some(&secret));
    let secret = f.request(C, 5, S, None, 10);
    let q = f.preview(A, C, S, "expired-inv1", Some(&secret));
    let env = Envelope::parse(&q.encoded_route).unwrap();
    let request = f.stored_request(C, &crypto::secret_hash(&secret)).unwrap();
    assert_eq!(env.context.expires_at, request.expires_at);
    f.chain.start_block_after(Seconds::from_ticks(11).into());
    f.reject(vec![q.action(A)], INVALID);
    f.unavailable(A, C, USD, S, "expired-query", Some(&secret));
}

impl Fixture {
    /// The request `owner` made under `name`, as it is stored; none if
    /// there is none.
    fn stored_request(&self, owner: AccountNumber, name: &[u8; 32]) -> Option<Request> {
        self.chain
            .open::<Request, Requests>()
            .get_index_pk()
            .get(&(owner, *name))
    }
    /// The names of the requests the query lists for `owner`.
    fn listed_requests(&self, owner: AccountNumber) -> Vec<Value> {
        self.field(owner, "{requests(first:50){nodes{hash}}}", "requests")["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|node| node["hash"].clone())
            .collect()
    }
}

/// A request is its owner's, and is kept under (owner, name). A name is
/// public once its `create_request` is on its way; somebody who copies it
/// and creates it first takes nothing from the owner: the owner's own
/// `create_request` still succeeds, its secret still opens a quote on the
/// owner's terms, and the other's row opens nothing for the owner's payer.
#[test]
fn a_request_is_kept_under_its_owner_and_another_accounts_same_name_takes_nothing_from_it() {
    let f = Fixture::new();
    f.network();
    f.line(D, A, 100 * S, 0, true);
    let secret = [9; 32];
    let name = crypto::secret_hash(&secret);
    let create = |who, amount: u64, payer| {
        Wrapper::pack_from(who).create_request(name, USD, amount, f.time() + 3600, payer)
    };
    // D copies the name and creates it first, on terms of its own.
    f.ok(vec![create(D, S, None)]);
    // C's own request under that name is made all the same,
    f.ok(vec![create(C, 2 * S, Some(A))]);
    // and is refused only where C already has it.
    f.reject(
        vec![create(C, 3 * S, None)],
        "Payment request already exists",
    );
    assert_eq!(f.stored_request(C, &name).unwrap().amount, 2 * S);
    assert_eq!(f.stored_request(D, &name).unwrap().amount, S);
    // Each is listed its own, and only its own.
    assert_eq!(f.listed_requests(C), [json!(name)]);
    assert_eq!(f.listed_requests(D), [json!(name)]);
    assert!(f.listed_requests(A).is_empty());
    // C's secret opens a quote on C's terms for C's payer. D's row opens
    // nothing for it: what D's row says (any payer, S) is not asked.
    f.unavailable(A, C, USD, S, "not-ds-terms-1", Some(&secret));
    f.unavailable(B, C, USD, 2 * S, "not-ds-payer-1", Some(&secret));
    let q = f.preview(A, C, 2 * S, "own-request-01", Some(&secret));
    // Each withdraws its own, and only its own: D's leaves C's as it was,
    f.ok(vec![Wrapper::pack_from(D).revoke_request(name)]);
    assert!(f.stored_request(D, &name).is_none());
    assert_eq!(f.stored_request(C, &name).unwrap().amount, 2 * S);
    // and one who has none under the name has none to withdraw.
    f.reject(
        vec![Wrapper::pack_from(A).revoke_request(name)],
        "Payment request not found",
    );
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(C, B), 2 * S as i64);
}

/// A request's row is there while the request can be used, or has run out
/// and was not withdrawn. Used (in `pay`) or withdrawn, the row is
/// DELETED: what is left of a used one is the history entry of the favor.
/// One that ran out stays until its owner withdraws it.
#[test]
fn a_request_is_deleted_when_it_is_used_and_when_it_is_withdrawn() {
    let f = Fixture::new();
    f.network();
    let used = f.request(C, 11, S, None, 3600);
    let withdrawn = f.request(C, 12, S, None, 3600);
    let ran_out = f.request(C, 13, S, None, 10);
    let name = |secret: &[u8; 32]| crypto::secret_hash(secret);
    let withdraw = |secret: &[u8; 32]| Wrapper::pack_from(C).revoke_request(name(secret));
    assert_eq!(f.listed_requests(C).len(), 3);

    // Used: the row goes with the `pay` that used it.
    let q = f.preview(A, C, S, "used-request-1", Some(&used));
    f.ok(vec![q.action(A)]);
    assert!(f.stored_request(C, &name(&used)).is_none());
    f.unavailable(A, C, USD, S, "used-request-2", Some(&used));
    // There is nothing of it left to withdraw.
    f.reject(vec![withdraw(&used)], "Payment request not found");

    // Withdrawn: the row goes with the withdrawal; a quote made before it
    // is refused when it is applied, and a second withdrawal finds none.
    let q = f.preview(A, C, S, "withdrawn-001", Some(&withdrawn));
    f.ok(vec![withdraw(&withdrawn)]);
    assert!(f.stored_request(C, &name(&withdrawn)).is_none());
    f.reject(vec![q.action(A)], INVALID);
    f.unavailable(A, C, USD, S, "withdrawn-002", Some(&withdrawn));
    f.reject(vec![withdraw(&withdrawn)], "Payment request not found");

    // Run out: it opens nothing, and its row stays until C withdraws it.
    f.chain.start_block_after(Seconds::from_ticks(11).into());
    f.unavailable(A, C, USD, S, "ran-out-00001", Some(&ran_out));
    assert!(f.stored_request(C, &name(&ran_out)).is_some());
    assert_eq!(f.listed_requests(C), [json!(name(&ran_out))]);
    f.ok(vec![withdraw(&ran_out)]);
    assert!(f.stored_request(C, &name(&ran_out)).is_none());
    assert!(f.listed_requests(C).is_empty());
    assert_eq!(
        f.chain
            .open::<Request, Requests>()
            .get_index_pk()
            .iter()
            .count(),
        0
    );

    // What is left of the used one is the favor's entry in both histories.
    assert_eq!(f.told(A), [(SHOWN_TO_YOU, "carol".to_string(), S)]);
    assert_eq!(f.told(C), [(SHOWN_BY_YOU, "alice".to_string(), S)]);
}

#[test]
fn whole_transaction_rollback_restores_every_table_and_allows_retry() {
    let f = Fixture::new();
    f.network();
    let secret = f.request(C, 6, S, Some(A), 3600);
    let q = f.preview(A, C, S, "atomic-pay-1", Some(&secret));
    let fail = Wrapper::pack_from(A).set_line(A, USD, S, ALL, 0, true);
    f.reject(
        vec![
            q.action(A),
            Wrapper::pack_from(D).set_line(A, BTC, S, ALL, 0, true),
            Wrapper::pack_from(D).set_receiving(true),
            Wrapper::pack().rotate_key(bytes(&[99; 32])),
            fail.clone(),
        ],
        "Choose someone other than yourself",
    );
    assert!(f
        .chain
        .open::<Line, Lines>()
        .get_index_by_pair()
        .get(&pair_key(BTC, D, A))
        .is_none());
    // The same route/reference/request still succeeds: no counters, replay
    // markers, receipts, balances, keys, or invoice consumption leaked.
    f.ok(vec![q.action(A)]);
    // (The reference is kept as used: the one row of it.)
    assert_eq!(
        f.chain
            .open::<Payment, Payments>()
            .get_index_pk()
            .iter()
            .map(|row| (row.payer, row.nonce))
            .collect::<Vec<_>>(),
        [(A, q.reference)]
    );
    // And each of the three on the way has its first entry, numbered 1:
    // the refused transaction used up no number.
    for who in [A, B, C] {
        assert_eq!(
            f.field(who, "{history(first:5){nodes{id}}}", "history")["nodes"],
            json!([{ "id": 1 }]),
            "{who}"
        );
    }
    let settlement = Wrapper::pack_from(C).settle(B, USD, S, refer("atomic-settle"));
    f.reject(
        vec![settlement.clone(), fail.clone()],
        "Choose someone other than yourself",
    );
    f.ok(vec![settlement]);
    assert_eq!(f.in_favor(C, B), 0);
    let hash = [0xcc; 32];
    f.reject(
        vec![
            Wrapper::pack_from(C).create_request(hash, USD, 0, f.time() + 3600, None),
            Wrapper::pack_from(C).revoke_request(hash),
            fail,
        ],
        "Choose someone other than yourself",
    );
}

/// A receipt's number is its OWNER's own: each account's entries are
/// numbered 1, 2, 3 in the order they were recorded for it, with no gap,
/// whatever was recorded for others in between. (The number comes from a
/// row of the account's own, `Sequences`: no action reads `Receipts`.)
/// The two entries of one favor have each its owner's number, which need
/// not be the same.
#[test]
fn each_accounts_entries_are_numbered_one_two_three_whatever_is_recorded_for_others() {
    let f = Fixture::new();
    f.network();
    f.line(D, C, 100 * S, 0, true);
    let numbers = |who: AccountNumber| -> Vec<u64> {
        f.chain
            .open::<Receipt, Receipts>()
            .get_index_pk()
            .iter()
            .filter(|row| row.owner == who)
            .map(|row| row.id)
            .collect()
    };
    // 1. A records a favor B showed A: A's first, B's first.
    let q = f.preview(A, B, S, "numbered-0001", None);
    f.ok(vec![q.action(A)]);
    // 2. C records a favor D showed C: C's first, D's first.
    let q = f.preview(C, D, S, "numbered-0002", None);
    f.ok(vec![q.action(C)]);
    // 3. A records a favor C showed A, by way of B: the second of each of the three.
    let q = f.preview(A, C, S, "numbered-0003", None);
    f.ok(vec![q.action(A)]);
    // 4. D records that C returned a favor: D's second, C's third. The
    // action gives back the number of the SENDER's own entry.
    assert_eq!(
        Wrapper::push_from(&f.chain, D)
            .settle(C, USD, S, refer("numbered-0004"))
            .get()
            .unwrap(),
        2
    );
    f.chain.start_block();
    // 5. A records another favor B showed A: the third of each; `pay`
    // gives back the sender's too.
    let q = f.preview(A, B, S, "numbered-0005", None);
    assert_eq!(
        Wrapper::push_from(&f.chain, A)
            .pay(
                q.payee,
                Unit(q.unit),
                q.amount,
                q.total,
                bytes(&q.encoded_route),
                q.reference,
                text(""),
            )
            .get()
            .unwrap(),
        3
    );
    f.chain.start_block();
    assert_eq!(numbers(A), [1, 2, 3]);
    assert_eq!(numbers(B), [1, 2, 3]);
    assert_eq!(numbers(C), [1, 2, 3]);
    assert_eq!(numbers(D), [1, 2]);
    // The query answers the same numbers, AS NUMBERS, oldest first, with
    // what each is.
    let told = |who: AccountNumber| {
        f.field(who, "{history(first:10){nodes{id kind}}}", "history")["nodes"].clone()
    };
    assert_eq!(
        told(C),
        json!([
            { "id": 1, "kind": SHOWN_TO_YOU },
            { "id": 2, "kind": SHOWN_BY_YOU },
            { "id": 3, "kind": RETURNED },
        ])
    );
    assert_eq!(
        told(D),
        json!([
            { "id": 1, "kind": SHOWN_BY_YOU },
            { "id": 2, "kind": RETURN_RECORDED },
        ])
    );
    assert_eq!(
        told(B),
        json!([
            { "id": 1, "kind": SHOWN_BY_YOU },
            { "id": 2, "kind": PASSED_ON },
            { "id": 3, "kind": SHOWN_BY_YOU },
        ])
    );
}

#[test]
fn a_favor_returned_is_recorded_only_by_the_one_it_was_returned_to() {
    let f = Fixture::new();
    f.line(B, A, 10 * S, 0, true);
    let settle = |who, peer, unit: Unit, amount: u64, nonce: &str| {
        Wrapper::pack_from(who).settle(peer, unit, amount, refer(nonce))
    };
    f.reject(vec![settle(B, A, USD, S, "none-yet-001")], RETURN_TOO_MUCH);
    f.reject(
        vec![settle(A, C, USD, S, "no-line-001")],
        "No relationship with this person",
    );
    f.reject(
        vec![settle(A, A, USD, S, "self-settle1")],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![settle(A, account!("nobody"), USD, S, "bad-peer-001")],
        "Account does not exist",
    );
    f.reject(
        vec![settle(A, B, NO_UNIT, S, "bad-unit-0001")],
        favor_core::UNKNOWN,
    );
    let q = f.preview(A, B, 5 * S, "favor-pay-01", None);
    f.ok(vec![q.action(A)]);
    for amount in [0, 5 * S + 1, 6 * S] {
        f.reject(
            vec![settle(B, A, USD, amount, "over-return-1")],
            RETURN_TOO_MUCH,
        );
    }
    f.reject(
        vec![settle(B, A, USD, routing::MAX_AMOUNT + 1, "bad-return-01")],
        "Amount too large",
    );
    f.reject(vec![settle(A, B, USD, S, "wrong-side-1")], RETURN_TOO_MUCH);
    f.ok(vec![settle(B, A, USD, 2 * S, "return-part-1")]);
    assert_eq!(f.in_favor(B, A), 3 * S as i64);
    f.reject(
        vec![settle(B, A, USD, 2 * S, "return-part-1")],
        "This payment reference has already been used",
    );
    f.ok(vec![settle(B, A, USD, 3 * S, "return-full-1")]);
    assert_eq!(f.in_favor(B, A), 0);
    // The last return's two receipts: each one's own newest. (Nothing
    // pairs them by a number: each is numbered among its owner's own.)
    let newest = |who: AccountNumber| {
        f.chain
            .open::<Receipt, Receipts>()
            .get_index_pk()
            .range((who, 0)..=(who, u64::MAX))
            .last()
            .unwrap()
    };
    let (recorded, returned) = (newest(B), newest(A));
    assert_eq!(
        (recorded.kind, recorded.incoming),
        (RETURN_RECORDED, Some(A))
    );
    assert_eq!((returned.kind, returned.incoming), (RETURNED, Some(B)));
    for receipt in [&recorded, &returned] {
        assert!(receipt.memo.is_empty() && receipt.received == 3 * S);
    }
}

#[test]
fn seven_hops_succeed_eight_hops_fail_and_route_replays_on_fresh_chain() {
    let f = Fixture::new();
    let users = [
        A,
        B,
        C,
        D,
        account!("eve"),
        account!("frank"),
        account!("grace"),
        account!("heidi"),
        account!("ivan"),
    ];
    for user in &users[4..] {
        f.chain.new_account(*user).unwrap();
    }
    for i in 1..users.len() {
        f.line(users[i], users[i - 1], 100 * S, 0, true);
    }
    // Each one in between sets its own side toward the next: nobody
    // passes a favor on over a tie they have not set their own side of.
    // (The eighth too, so that what stops the longer way is its length.)
    for i in 1..users.len() - 1 {
        f.line(users[i], users[i + 1], 0, 0, true);
    }
    let g = Fixture {
        chain: f.chain.fork(),
    };
    // fork() advances only the child so repeated siblings share a timestamp.
    // Advance the parent once to give both transactions the same TAPOS context.
    f.chain.start_block();
    let q = f.preview(A, users[7], S, "seven-hops-1", None);
    f.unavailable(A, users[8], USD, S, "eight-hops-1", None);
    // g has never seen a query for this route. Its state matches f, including row
    // IDs/key epoch, and can execute the complete transaction without a cache.
    let transaction = f.pack_transaction(vec![q.action(A)]);
    let replay_transaction = g.pack_transaction(vec![q.action(A)]);
    assert_eq!(
        transaction.transaction, replay_transaction.transaction,
        "both chains must assemble identical transactions, including TAPOS"
    );
    g.chain.push(&transaction).ok().unwrap();
    f.chain.push(&transaction).ok().unwrap();
    g.chain.start_block();
    f.chain.start_block();
    for i in 1..=7 {
        assert_eq!(f.in_favor(users[i], users[i - 1]), S as i64);
        assert_eq!(g.in_favor(users[i], users[i - 1]), S as i64);
    }
    assert_eq!(f.in_favor(users[8], users[7]), 0);
    let receipts: Vec<_> = f
        .chain
        .open::<Receipt, Receipts>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(receipts.len(), 8);
    for i in 1..7 {
        let receipt = receipts.iter().find(|r| r.owner == users[i]).unwrap();
        assert_eq!(
            (receipt.incoming, receipt.outgoing),
            (Some(users[i - 1]), Some(users[i + 1]))
        );
        assert_eq!((receipt.received, receipt.sent), (S, S));
        assert!(receipt.memo.is_empty());
    }
    assert!(f.snapshot() == g.snapshot());
    // Units partition the ledger, including when the same people are linked
    // in both networks. A BTC payment cannot consume their USD capacity.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        BTC,
        2 * S,
        ALL,
        0,
        true,
    )]);
    f.accept(A, B, BTC);
    let result = f.preview_result(A, B, BTC, S, "bitcoin-0001", None);
    let bitcoin: Preview = serde_json::from_value(result["data"]["quote"].clone()).unwrap();
    f.ok(vec![bitcoin.action(A)]);
    assert_eq!(f.row(A, B, BTC).balance.unsigned_abs(), S);
    assert_eq!(f.in_favor(B, A), S as i64);
}

#[test]
fn signed_transactions_require_the_senders_key_and_valid_signature() {
    use p256::{
        ecdsa::{signature::Signer, Signature, SigningKey},
        pkcs8::EncodePublicKey,
    };
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, S, "signed-pay-1", None);
    let alice = SigningKey::from_bytes((&[1; 32]).into()).unwrap();
    let bob = SigningKey::from_bytes((&[2; 32]).into()).unwrap();
    let admin = SigningKey::from_bytes((&[3; 32]).into()).unwrap();
    let public = |key: &SigningKey| {
        key.verifying_key()
            .to_public_key_der()
            .unwrap()
            .as_bytes()
            .to_vec()
    };
    for (user, key) in [(A, &alice), (B, &bob), (Wrapper::SERVICE, &admin)] {
        f.ok(vec![
            services::auth_sig::Wrapper::pack_from(user).setKeys(
                services::auth_sig::KeySpec::of(public(key).into()),
                services::auth_sig::KeySpec::of(public(key).into()),
            ),
            services::accounts::Wrapper::pack_from(user).setAuthServ(services::auth_sig::SERVICE),
        ]);
    }
    let sign = |actions: Vec<Action>, claim: &SigningKey, signer: &SigningKey| {
        let mut signed = f.signed_transaction(actions);
        let mut tx = signed.transaction.decode().unwrap();
        tx.claims = vec![Claim {
            service: psibase::verifier_for(&public(claim)).unwrap(),
            rawData: public(claim).into(),
        }];
        let bytes = psio::to_pssz(&tx);
        let sig: Signature = signer.sign(&bytes);
        // The verifiers only accept the low-S form.
        let sig = sig.normalize_s().unwrap_or(sig);
        signed.transaction = psio::pssz::Nested::unchecked(bytes);
        signed.proofs = vec![sig.to_bytes().to_vec().into()];
        signed
    };
    let reject = |signed: SignedTransaction, error: &str| {
        let before = f.snapshot();
        let trace = f.chain.push(&signed);
        f.chain.start_block();
        assert!(
            trace
                .error_text()
                .as_deref()
                .is_some_and(|e| e.contains(error)),
            "expected {error}; got {:?}",
            trace.error
        );
        assert!(
            before == f.snapshot(),
            "failed authentication changed state"
        );
    };
    reject(
        f.signed_transaction(vec![q.action(A)]),
        "Authorization for alice -> favor::pay failed",
    );
    reject(
        sign(vec![q.action(A)], &bob, &bob),
        "Authorization for alice -> favor::pay failed",
    );
    reject(sign(vec![q.action(A)], &alice, &bob), "signature invalid");
    let mut corrupt = sign(vec![q.action(A)], &alice, &alice);
    corrupt.proofs[0][0] ^= 1;
    reject(corrupt, "signature invalid");
    // A correct signature on a different sender is still a forged identity.
    reject(
        sign(
            vec![Wrapper::pack_from(B).set_receiving(true)],
            &alice,
            &alice,
        ),
        &format!(
            "Authorization for bob -> favor::{} failed",
            method!("set_receiving")
        ),
    );
    f.chain
        .push(&sign(vec![q.action(A)], &alice, &alice))
        .ok()
        .unwrap();
    f.chain.start_block();
    assert_eq!(f.in_favor(B, A), 101_000_000);
    assert_eq!(f.in_favor(C, B), 100_000_000);
    f.chain
        .push(&sign(
            vec![Wrapper::pack_from(B).set_line(A, USD, 99 * S, ALL, 0, true)],
            &bob,
            &bob,
        ))
        .ok()
        .unwrap();
    f.chain.start_block();
    reject(
        sign(
            vec![Wrapper::pack().rotate_key(bytes(&[50; 32]))],
            &alice,
            &alice,
        ),
        &format!(
            "Authorization for favor -> favor::{} failed",
            method!("rotate_key")
        ),
    );
    f.chain
        .push(&sign(
            vec![Wrapper::pack().rotate_key(bytes(&[50; 32]))],
            &admin,
            &admin,
        ))
        .ok()
        .unwrap();
    f.chain.start_block();
    assert_eq!(
        f.chain
            .open::<RouteKey, RouteKeys>()
            .get_index_pk()
            .get(&0)
            .unwrap()
            .epoch,
        2
    );
}

#[test]
fn a_note_at_its_bound_and_any_16_bytes_as_each_senders_own_reference() {
    let f = Fixture::new();
    f.line(B, A, 100 * S, 0, true);
    f.line(A, B, 100 * S, 0, true);
    // A reference is 16 bytes: bytes of any other length are none, in
    // the query as in the envelope.
    for bytes in [&[][..], &[7; 8], &[7; 15], &[7; 17], &[7; 64]] {
        let asked = f.quote_under(A, B, USD, S, bytes, None);
        assert_eq!(asked["errors"][0]["message"], INVALID, "{asked}");
    }
    // Any 16 bytes are one: all zeros, all ones, bytes that are no text.
    // And a reference is its SENDER's: A and B each use the same one,
    // once.
    for (i, reference) in [[0; 16], [0xff; 16], [0x80; 16]].into_iter().enumerate() {
        let quote = |payer, payee| -> Preview {
            let asked = f.quote_under(payer, payee, USD, S, &reference, None);
            assert!(asked.get("errors").is_none(), "{asked}");
            serde_json::from_value(asked["data"]["quote"].clone()).unwrap()
        };
        let q = quote(A, B);
        assert_eq!(q.reference, reference);
        // A note of 256 bytes is the longest there is.
        f.ok(vec![q.with_note(
            A,
            &if i == 0 {
                "🙂".repeat(64)
            } else {
                String::new()
            },
        )]);
        let reverse = quote(B, A);
        f.ok(vec![reverse.action(B)]);
        // Each has used it now: the second use is refused, for both.
        for (payer, payee) in [(A, B), (B, A)] {
            f.reject(
                vec![quote(payer, payee).action(payer)],
                "This payment reference has already been used",
            );
        }
    }
    assert_eq!(f.in_favor(A, B), 0);
}

/// WHAT A REPEATED REFERENCE DOES: it is refused, by `pay` and by
/// `settle`, and nothing is recorded twice.
#[test]
fn a_reference_used_once_is_refused_the_second_time_by_pay_and_by_settle() {
    const USED: &str = "This payment reference has already been used";
    let f = Fixture::new();
    f.network();
    let records = || {
        (
            f.chain
                .open::<Receipt, Receipts>()
                .get_index_pk()
                .iter()
                .count(),
            f.chain
                .open::<Payment, Payments>()
                .get_index_pk()
                .iter()
                .count(),
        )
    };
    // `pay`, twice under one reference: recorded once.
    let q = f.preview(A, B, 2 * S, "one-record-01", None);
    f.ok(vec![q.action(A)]);
    assert_eq!((records(), f.in_favor(B, A)), ((2, 1), 2 * S as i64));
    f.reject(vec![q.action(A)], USED);
    // It is the reference that is used, not the envelope: a fresh quote
    // under the same one, for another amount, is refused as well.
    let again = f.preview(A, B, S, "one-record-01", None);
    assert_ne!(again.encoded_route, q.encoded_route);
    f.reject(vec![again.action(A)], USED);
    assert_eq!((records(), f.in_favor(B, A)), ((2, 1), 2 * S as i64));
    // What is kept of a used reference is its 16 bytes, under its sender.
    assert_eq!(
        f.chain
            .open::<Payment, Payments>()
            .get_index_pk()
            .get(&(A, refer("one-record-01")))
            .map(|row| (row.payer, row.nonce)),
        Some((A, refer("one-record-01")))
    );

    // `settle`, twice under one reference: recorded once.
    let back = |amount: u64, word: &str| Wrapper::pack_from(B).settle(A, USD, amount, refer(word));
    f.ok(vec![back(S, "one-return-01")]);
    assert_eq!((records(), f.in_favor(B, A)), ((4, 2), S as i64));
    f.reject(vec![back(S, "one-return-01")], USED);
    f.reject(vec![back(1, "one-return-01")], USED);
    assert_eq!((records(), f.in_favor(B, A)), ((4, 2), S as i64));
    // A reference is its sender's own: the one A used is B's first use.
    f.ok(vec![back(S, "one-record-01")]);
    assert_eq!((records(), f.in_favor(B, A)), ((6, 3), 0));
}

/// Independent small-graph oracle: enumerate every simple path and price it
/// backwards. This intentionally does not call routing::find_route/capacity.
fn oracle_total(
    payer: usize,
    payee: usize,
    amount: u64,
    shown: &[[i64; 4]; 4],
    limits: &[[u64; 4]; 4],
    fees: &[[u32; 4]; 4],
    forwards: &[[bool; 4]; 4],
) -> Option<u64> {
    fn visit(
        path: &mut Vec<usize>,
        payee: usize,
        amount: u64,
        shown: &[[i64; 4]; 4],
        limits: &[[u64; 4]; 4],
        fees: &[[u32; 4]; 4],
        forwards: &[[bool; 4]; 4],
        best: &mut Option<u64>,
    ) {
        let from = *path.last().unwrap();
        if from == payee {
            let mut cost = amount;
            for i in (0..path.len() - 1).rev() {
                let (a, b) = (path[i], path[i + 1]);
                if cost as i128 > (limits[b][a] as i128 + shown[a][b] as i128).max(0) {
                    return;
                }
                if i > 0 {
                    if !forwards[a][b] {
                        return;
                    }
                    cost += (cost * fees[a][b] as u64 + 999_999) / 1_000_000;
                }
            }
            *best = Some(best.map_or(cost, |old| old.min(cost)));
            return;
        }
        for next in 0..4 {
            if !path.contains(&next) {
                path.push(next);
                visit(path, payee, amount, shown, limits, fees, forwards, best);
                path.pop();
            }
        }
    }
    let mut best = None;
    visit(
        &mut vec![payer],
        payee,
        amount,
        shown,
        limits,
        fees,
        forwards,
        &mut best,
    );
    best
}

#[test]
fn randomized_transactions_match_independent_ledger_and_exhaustive_price_oracle() {
    let f = Fixture::new();
    let users = [A, B, C, D];
    let mut shown = [[0_i64; 4]; 4];
    let mut limits = [[0_u64; 4]; 4];
    let mut fees = [[0_u32; 4]; 4];
    let mut forwards = [[true; 4]; 4];
    let mut ids = std::collections::BTreeMap::new();
    let mut next_id = 1;
    for a in 0..4 {
        for b in 0..4 {
            if a == b {
                continue;
            }
            limits[a][b] = 10 * S;
            fees[a][b] = if (a + b) % 2 == 0 { 50_000 } else { 0 };
            f.line(users[a], users[b], 10 * S, fees[a][b], true);
            let key = (a.min(b), a.max(b));
            if !ids.contains_key(&key) {
                ids.insert(key, next_id);
                next_id += 1;
            }
        }
    }
    let mut rng = 0xd12a_7ed5_73af_19b9_u64;
    let mut draw = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut paid = 0;
    let mut denied = 0;
    let mut settled = 0;
    for step in 0..160 {
        let a = (draw() % 4) as usize;
        let mut b = (draw() % 3) as usize;
        if b >= a {
            b += 1;
        }
        let reference = format!("state-machine-{step:04}");
        if step % 5 == 0 {
            limits[a][b] = (draw() % 12) * S;
            fees[a][b] = [0, 1, 10_000, 1_000_000][(draw() % 4) as usize];
            forwards[a][b] = draw() % 3 != 0;
            f.line(users[a], users[b], limits[a][b], fees[a][b], forwards[a][b]);
        } else if step % 7 == 0 && shown[a][b] > 0 {
            let amount = (shown[a][b] as u64 / 2).max(1);
            f.ok(vec![Wrapper::pack_from(users[a]).settle(
                users[b],
                USD,
                amount,
                refer(&reference),
            )]);
            shown[a][b] -= amount as i64;
            shown[b][a] += amount as i64;
            settled += 1;
        } else {
            let amount = 1 + draw() % (5 * S);
            let expected = oracle_total(a, b, amount, &shown, &limits, &fees, &forwards);
            if let Some(total) = expected {
                let q = f.preview(users[a], users[b], amount, &reference, None);
                assert_eq!(q.total, total, "oracle disagrees at step {step}");
                if step % 3 == 0 {
                    let mut bad = q.clone();
                    bad.total = total - 1;
                    f.reject(vec![bad.action(users[a])], INVALID);
                }
                let e = Envelope::parse(&q.encoded_route).unwrap();
                let mut current = a;
                let mut path = Vec::new();
                for slot in 0..7 {
                    let hop = e.open(&[42; 32], users[current].value, slot).unwrap();
                    let (&(x, y), _) = ids.iter().find(|(_, id)| **id == hop.line).unwrap();
                    let next = if current == x {
                        y
                    } else {
                        assert_eq!(current, y);
                        x
                    };
                    assert!(!path.iter().any(|(from, _, _)| *from == next), "cycle");
                    assert!(
                        hop.amount as i128
                            <= (limits[next][current] as i128 + shown[current][next] as i128)
                                .max(0)
                    );
                    path.push((current, next, hop.amount));
                    current = next;
                    if hop.end {
                        break;
                    }
                }
                assert_eq!(current, b);
                assert_eq!(path[0].2, total);
                assert_eq!(path.last().unwrap().2, amount);
                for i in 1..path.len() {
                    let (from, to, outgoing) = path[i];
                    assert!(forwards[from][to]);
                    assert_eq!(
                        path[i - 1].2,
                        outgoing + (outgoing * fees[from][to] as u64 + 999_999) / 1_000_000
                    );
                }
                f.ok(vec![q.action(users[a])]);
                for (from, to, amount) in path {
                    shown[from][to] -= amount as i64;
                    shown[to][from] += amount as i64;
                }
                paid += 1;
            } else {
                f.unavailable(users[a], users[b], USD, amount, &reference, None);
                denied += 1;
            }
        }
        // Whatever the step wrote, the room index says what the rows say.
        f.rooms_agree();
        let mut net = [0_i128; 4];
        for x in 0..4 {
            for y in x + 1..4 {
                assert_eq!(shown[x][y], -shown[y][x]);
                assert_eq!(
                    f.in_favor(users[x], users[y]),
                    shown[x][y],
                    "ledger step {step}"
                );
                net[x] += shown[x][y] as i128;
                net[y] -= shown[x][y] as i128;
            }
        }
        assert_eq!(net.iter().sum::<i128>(), 0);
    }
    assert!(
        paid > 50 && denied > 0 && settled > 0,
        "fixture failed to exercise both outcomes: {paid}/{denied}/{settled}"
    );
    println!("state machine: {paid} payments, {denied} unavailable routes, {settled} favors returned; 160 transitions checked");
}

// ---- An invite's favor (`invite_favor`) ----------------------------------
//
// The invite service is C++ and is not on this chain: an account of its
// name sends what it would send. (The whole flow, with the real invite
// service, billing and keys, is in `invite_tests.rs`.)

const INVITE: AccountNumber = account!("invite");
/// What the invite of these tests passes: 200 of `S`, as every figure here
/// is a multiple of `S` whatever the unit. (The ledger counts steps and
/// never looks at a unit's places, so these tests say nothing of how many
/// PSI that is, and hold whatever PSI's places are: they are 4.)
const INVITED: u64 = 200 * S;

impl Fixture {
    fn with_invite() -> Self {
        let f = Self::new();
        f.chain.new_account(INVITE).unwrap();
        f
    }
    fn invite_favor(&self, newcomer: AccountNumber, inviter: AccountNumber, amount: u64) -> Action {
        Wrapper::pack_from(INVITE).invite_favor(newcomer, inviter, amount)
    }
    /// The PSI balance between the two, in `whose` favor (negative: in `peer`'s).
    fn in_favor_of(&self, whose: AccountNumber, peer: AccountNumber) -> i64 {
        let l = self.row(whose, peer, PSI);
        if whose == l.low {
            l.balance
        } else {
            -l.balance
        }
    }
    fn limit_psi(&self, of: AccountNumber, peer: AccountNumber) -> u64 {
        let l = self.row(of, peer, PSI);
        if of == l.low {
            l.low_limit
        } else {
            l.high_limit
        }
    }
    fn preview_psi(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        amount: u64,
        reference: &str,
    ) -> Preview {
        let result = self.preview_result(payer, payee, PSI, amount, reference, None);
        assert!(result.get("errors").is_none(), "{result}");
        serde_json::from_value(result["data"]["quote"].clone()).unwrap()
    }
}

/// The invite's favor is the line the inviter's own `set_line` and the
/// newcomer's drawing all of it would leave, row for row.
#[test]
fn an_invites_favor_is_an_ordinary_line_drawn_in_full() {
    // D is the newcomer, A the inviter.
    let f = Fixture::with_invite();
    f.ok(vec![f.invite_favor(D, A, INVITED)]);

    // The same by ordinary means, on a chain of its own: A extends D 200
    // PSI (and accepts nothing, there being nothing extended to it), D
    // accepts the 200 and says nothing else, and D pays A all of it.
    let g = Fixture::new();
    g.ok(vec![Wrapper::pack_from(A).set_line(
        D,
        PSI,
        200 * S,
        0,
        0,
        true,
    )]);
    g.ok(vec![Wrapper::pack_from(D).set_line(
        A,
        PSI,
        0,
        200 * S,
        0,
        false,
    )]);
    let q = g.preview_psi(D, A, 200 * S, "draw-it-all-1");
    g.ok(vec![q.action(D)]);

    let (invited, ordinary) = (f.row(A, D, PSI), g.row(A, D, PSI));
    // (By ordinary means the row was set twice, once by each: an invite is
    // the offer and its acceptance in one act. Row for row but for that.)
    assert_eq!((invited.revision, ordinary.revision), (1, 2));
    let ordinary = Line {
        revision: invited.revision,
        ..ordinary
    };
    assert_eq!(
        psio::to_pssz(&invited),
        psio::to_pssz(&ordinary),
        "{invited:?} {ordinary:?}"
    );
    assert_eq!(f.in_favor_of(A, D), INVITED as i64);
    assert_eq!((f.limit_psi(A, D), f.limit_psi(D, A)), (INVITED, 0));
    // It is in PSI, and it is the only tie there is.
    let lines: Vec<Line> = f
        .chain
        .open::<Line, Lines>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!((lines[0].unit, INVITE_UNIT), (Unit(1002), PSI));

    // Each of the two has the receipt of a payment of 200 from D to A,
    // but for its kind: an invite's two receipts are of kinds of their own.
    let receipts = |x: &Fixture,
                    owner: AccountNumber|
     -> Vec<(u8, Option<AccountNumber>, Option<AccountNumber>, u64, u64)> {
        x.chain
            .open::<Receipt, Receipts>()
            .get_index_pk()
            .iter()
            .filter(|r| r.owner == owner)
            .map(|r| (r.kind, r.incoming, r.outgoing, r.received, r.sent))
            .collect()
    };
    for (owner, invites, payments) in [
        (D, INVITE_SHOWN_TO_YOU, SHOWN_TO_YOU),
        (A, INVITE_SHOWN_BY_YOU, SHOWN_BY_YOU),
    ] {
        let (invited, ordinary) = (receipts(&f, owner), receipts(&g, owner));
        assert_eq!((invited.len(), ordinary.len()), (1, 1), "{owner}");
        assert_eq!(
            (invited[0].0, ordinary[0].0),
            (invites, payments),
            "{owner}"
        );
        assert_eq!(
            (invited[0].1, invited[0].2, invited[0].3, invited[0].4),
            (ordinary[0].1, ordinary[0].2, ordinary[0].3, ordinary[0].4),
            "{owner}"
        );
    }

    // The line is drawn in full: nothing more can be paid from the newcomer to the inviter.
    f.unavailable(D, A, PSI, 1, "one-more-0001", None);
}

#[test]
fn only_the_invite_service_records_an_invites_favor() {
    let f = Fixture::with_invite();
    for sender in [A, D, Wrapper::SERVICE, Q] {
        f.reject(
            vec![Wrapper::pack_from(sender).invite_favor(D, A, INVITED)],
            "Only the invite service records an invite's favor",
        );
    }
    f.ok(vec![f.invite_favor(D, A, INVITED)]);
}

/// Whatever the invite service sends, nothing is put on the balance of an
/// account that has any line here: the action applies to an account that is
/// new to this app and to no other.
#[test]
fn an_invites_favor_is_refused_for_an_account_that_has_a_line() {
    const NEW_ONLY: &str = "An invite's favor is recorded for a new account only";
    let f = Fixture::with_invite();
    // B has a line as the one who extends good will, C as the one extended to,
    // each in another denomination and with a third account.
    f.line(B, C, 100 * S, 0, true);
    f.reject(vec![f.invite_favor(B, A, INVITED)], NEW_ONLY);
    f.reject(vec![f.invite_favor(C, A, INVITED)], NEW_ONLY);
    // A second time for the same account (the first made its line).
    f.ok(vec![f.invite_favor(D, A, INVITED)]);
    f.reject(vec![f.invite_favor(D, A, INVITED)], NEW_ONLY);
    f.reject(vec![f.invite_favor(D, B, INVITED)], NEW_ONLY);

    let g = Fixture::with_invite();
    g.reject(
        vec![g.invite_favor(D, D, INVITED)],
        "Choose someone other than yourself",
    );
    g.reject(vec![g.invite_favor(D, A, 0)], "Amount too large");
    g.reject(
        vec![g.invite_favor(D, A, routing::MAX_AMOUNT + 1)],
        "Amount too large",
    );
    g.reject(
        vec![g.invite_favor(account!("nobodyhere"), A, INVITED)],
        "Account does not exist",
    );
    g.reject(
        vec![g.invite_favor(D, account!("nobodyhere"), INVITED)],
        "Account does not exist",
    );
    // An inviter who has lines of their own is no obstacle.
    g.line(A, B, 100 * S, 0, true);
    g.ok(vec![g.invite_favor(D, A, INVITED)]);
}

/// The newcomer's own good will: once it extends the inviter 200 (of `S`) with an
/// ordinary `set_line`, 400 can be paid across the pair FROM THE INVITER'S
/// SIDE TO THE NEWCOMER'S (200 that return the favor, 200 of the newcomer's
/// own good will), directly or by a third party routed through the
/// inviter, and not one unit more. Nothing more can be paid from the
/// newcomer to the inviter: the inviter's line is drawn in full.
#[test]
fn after_the_newcomers_good_will_400_crosses_the_pair_and_no_more() {
    let setup = || {
        let f = Fixture::with_invite();
        f.ok(vec![f.invite_favor(D, A, INVITED)]);
        // Before the newcomer says anything, the inviter can pay it the
        // 200 that return the favor and no more.
        f.unavailable(A, D, PSI, 200 * S + 1, "too-early-001", None);
        f.ok(vec![Wrapper::pack_from(D).set_line(
            A,
            PSI,
            200 * S,
            ALL,
            0,
            true,
        )]);
        // What the newcomer extends is an offer until the inviter accepts
        // it: still the 200 that return the favor, and no more.
        f.unavailable(A, D, PSI, 200 * S + 1, "too-early-002", None);
        f.ok(vec![
            Wrapper::pack_from(A).set_line(D, PSI, INVITED, ALL, 0, true)
        ]);
        assert_eq!((f.limit_psi(A, D), f.limit_psi(D, A)), (INVITED, INVITED));
        assert_eq!(
            f.in_favor_of(A, D),
            INVITED as i64,
            "set_line moved nothing"
        );
        f
    };

    // Directly: the inviter pays the newcomer.
    let f = setup();
    f.unavailable(A, D, PSI, 400 * S + 1, "direct-40001", None);
    f.unavailable(A, D, PSI, 401 * S, "direct-401-1", None);
    let q = f.preview_psi(A, D, 400 * S, "direct-400-1");
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.in_favor_of(D, A),
        INVITED as i64,
        "the balance is now 200 in the newcomer's favor"
    );
    f.unavailable(A, D, PSI, 1, "direct-more1", None);

    // A third party, routed through the inviter: C pays D by way of A, who
    // extends C good will.
    let f = setup();
    f.ok(vec![Wrapper::pack_from(A).set_line(
        C,
        PSI,
        1000 * S,
        ALL,
        0,
        true,
    )]);
    f.accept(C, A, PSI);
    f.unavailable(C, D, PSI, 401 * S, "routed-401-1", None);
    let q = f.preview_psi(C, D, 400 * S, "routed-400-1");
    f.ok(vec![q.action(C)]);
    assert_eq!(f.in_favor_of(D, A), INVITED as i64);
    assert_eq!(f.in_favor_of(A, C), 400 * S as i64);

    // The other way nothing was ever available beyond the line the invite
    // drew in full: the newcomer cannot pay the inviter.
    let f = setup();
    f.unavailable(D, A, PSI, S, "back-way-001", None);
}

// ---- The queries: who is answered, and a page at a time -------------------

/// The fields of a tie, as the client plugin asks for them.
const TIE: &str = crate::answers::TIE;

impl Fixture {
    fn login(&self, user: AccountNumber) -> String {
        self.chain.login(user, Wrapper::SERVICE).unwrap()
    }
    /// One field of a query's data as `user`, which must have come without an error.
    fn field(&self, user: AccountNumber, query: &str, field: &str) -> Value {
        let reply = self.query(Some(user), query);
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        reply["data"][field].clone()
    }
    fn tie(&self, user: AccountNumber, peer: AccountNumber, unit: Unit) -> Value {
        self.field(
            user,
            &format!(
                "{{ tie(peer: {}, unit: {}) {{ {TIE} }} }}",
                json!(peer),
                unit.0
            ),
            "tie",
        )
    }
    /// What `user`'s history says, oldest first: (kind, peer, amount).
    fn told(&self, user: AccountNumber) -> Vec<(u8, String, u64)> {
        let nodes = self.field(
            user,
            "{ history(first: 50) { nodes { kind peer amount } } }",
            "history",
        )["nodes"]
            .clone();
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        nodes
            .as_array()
            .unwrap()
            .iter()
            .map(|node| {
                (
                    u8::try_from(node["kind"].as_u64().expect("a kind is a number")).unwrap(),
                    text(&node["peer"]),
                    node["amount"].as_u64().expect("an amount is a number"),
                )
            })
            .collect()
    }
}

/// A tie as the plugin's query reads it. `accepts`: what you accept of
/// what they extend, and what they accept of what you extend.
fn tie_json(
    peer: &str,
    unit: Unit,
    figures: [u64; 6],
    accepts: [u64; 2],
    fees: [u32; 2],
    forwarding: [bool; 2],
) -> Value {
    json!({
        "peer": peer, "unit": unit.0,
        "shownToYou": figures[0], "shownByYou": figures[1], "youExtend": figures[2], "theyExtend": figures[3],
        "youAccept": accepts[0], "theyAccept": accepts[1],
        "canFlowToYou": figures[4], "canFlowToThem": figures[5],
        "yourFeePpm": fees[0], "theirFeePpm": fees[1], "yourForwarding": forwarding[0], "theirForwarding": forwarding[1],
    })
}

/// (g) Nobody, and another account's session, get nothing of somebody's
/// ties, history, requests, settings or quotes.
#[test]
fn only_the_signed_in_account_is_answered_and_only_about_itself() {
    let f = Fixture::new();
    f.network();
    f.line(D, A, 100 * S, 0, true);
    let secret = f.request(A, 9, 0, None, 3600);
    let q = f.preview(A, B, S, "private-0001", None);
    f.ok(vec![q.action(A)]);

    let every_field = [
        ("people", "people{nodes{peer}}"),
        ("offers", "offers{nodes{peer}}"),
        ("offersFromOthers", "offersFromOthers{nodes{peer}}"),
        ("putAside", "putAside{nodes{peer}}"),
        ("tie", "tie(peer:\"bob\",unit:840){peer}"),
        ("history", "history{nodes{id}}"),
        ("requests", "requests{nodes{hash}}"),
        ("settings", "settings{requestOnly}"),
        (
            "quote",
            "quote(payee:\"carol\",unit:840,amount:100000000,reference:\"000102030405060708090a0b0c0d0e0f\"){total}",
        ),
    ];
    // Signed out.
    for (name, field) in every_field {
        let r = f.query(None, &format!("{{{field}}}"));
        assert_eq!(r["errors"][0]["message"], SIGN_IN, "{r}");
        assert!(r["data"][name].is_null(), "{r}");
    }
    // A request another app's page makes through its own host
    // (`tokens/proxy/favor/pql`), with A's session there or with none:
    // the node hands it on from nobody, and nobody is what it is answered as.
    let elsewhere = f.chain.login(A, account!("tokens")).unwrap();
    for (name, field) in every_field {
        for login in [elsewhere.as_str(), ""] {
            let r = ask_through(
                &f.chain,
                Some(account!("tokens")),
                login,
                &[],
                &format!("{{{field}}}"),
            );
            assert!(
                r.get("errors").is_some() && r["data"][name].is_null(),
                "through another app: {r}"
            );
        }
    }
    println!(
        "through another app's host: {}",
        ask_through(
            &f.chain,
            Some(account!("tokens")),
            &elsewhere,
            &[],
            "{people{nodes{peer}}}"
        )
    );
    // NOT CHECKED HERE, because it is not this service's to decide: a
    // bearer token the node issued for a login with ANOTHER app, presented
    // at favor's own host. The node's login tokens name the network, not
    // an app (`aud` is the root host), so `http-server` says "alice" for
    // it and this service is told alice. What is printed is what happens.
    println!(
        "a token of a login with another app, at favor's own host: {}",
        ask_as(&f.chain, &elsewhere, &[], "{people{nodes{peer}}}")
    );
    // Only the node says which app a request came through: what a client
    // writes under that name is taken off, and changes nothing either way.
    let claimed = [HttpHeader::new("X-Psibase-Via", "tokens")];
    assert_eq!(
        ask_as(&f.chain, &f.login(A), &claimed, "{settings{requestOnly}}")["data"]["settings"],
        json!({"requestOnly": false})
    );
    assert_eq!(
        ask_as(&f.chain, "", &claimed, "{settings{requestOnly}}")["errors"][0]["message"],
        SIGN_IN
    );

    // Another account's session: its own rows, and none of A's.
    let out = f.query(Some(D), "{people{nodes{peer unit}} history{nodes{id}} requests{nodes{hash}} tie(peer:\"bob\",unit:840){peer}}");
    assert!(out.get("errors").is_none(), "{out}");
    assert_eq!(
        out["data"]["people"]["nodes"],
        json!([{"peer": "alice", "unit": 840}])
    );
    assert_eq!(out["data"]["history"]["nodes"], json!([]));
    assert_eq!(out["data"]["requests"]["nodes"], json!([]));
    assert!(
        out["data"]["tie"].is_null(),
        "A's tie with B is not D's to see"
    );
    // C sees its tie with B and nothing of A, B's and D's.
    let out = f.query(Some(C), "{people{nodes{peer}} history{nodes{id}}}");
    assert_eq!(out["data"]["people"]["nodes"], json!([{"peer": "bob"}]));
    assert_eq!(out["data"]["history"]["nodes"], json!([]));
    // A itself.
    let mine = f.query(
        Some(A),
        "{people{nodes{peer}} history{nodes{id kind peer}} requests{nodes{hash from}}}",
    );
    let mut peers: Vec<&str> = mine["data"]["people"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["peer"].as_str().unwrap())
        .collect();
    peers.sort();
    assert_eq!(peers, ["bob", "dan"]);
    assert_eq!(
        mine["data"]["history"]["nodes"],
        json!([{"id": 1, "kind": SHOWN_TO_YOU, "peer": "bob"}])
    );
    assert_eq!(
        mine["data"]["requests"]["nodes"],
        json!([{"hash": crypto::secret_hash(&secret), "from": null}])
    );

    // No field takes an account to answer about: the schema has no such argument.
    for query in [
        "{people(user:\"carol\"){nodes{peer}}}",
        "{history(owner:\"carol\"){nodes{id}}}",
        "{lines{nodes{peer}}}",
        "{activity{nodes{id}}}",
    ] {
        let r = f.query(Some(A), query);
        assert!(
            r.get("errors").is_some() && r.get("data").is_none(),
            "{query}: {r}"
        );
    }

    // Who is asking is http-server's word alone: an ordinary sender cannot assert user=C.
    #[derive(psio::PsszPack)]
    struct Serve {
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    }
    let action = Action {
        sender: A,
        service: Q,
        method: method!("serveSys"),
        rawData: psio::to_pssz(&Serve {
            request: HttpRequest {
                host: "favor.psibase.io".into(),
                method: "GET".into(),
                target: "/pql-schema".into(),
                contentType: "".into(),
                body: Vec::new().into(),
                headers: vec![],
            },
            socket: None,
            user: Some(C),
        })
        .into(),
    };
    f.reject(vec![action], "only 'http-server' may call serveSys");
}

/// (f) `people` across page boundaries, both ways, on a chain where one
/// account has more ties than a page holds; the two indexes are merged.
#[test]
fn people_are_paged_both_ways_across_page_boundaries() {
    let f = Fixture::new();
    let me = account!("middle");
    f.chain.new_account(me).unwrap();
    // 60 people in USD and 5 of them in hours as well: 65 ties. The list
    // is in the order of the unit's code and then of the peer's number.
    let mut expected: Vec<(u16, u64, String)> = Vec::new();
    for n in 0..60u8 {
        let name = format!("{}{}peer", (b'a' + n % 26) as char, (b'a' + n / 26) as char);
        let peer = AccountNumber::from_exact(&name).unwrap();
        f.chain.new_account(peer).unwrap();
        // Who opens the tie does not decide which index it is in: the two names do.
        let (from, to) = if n % 2 == 0 { (me, peer) } else { (peer, me) };
        // (And both act on it, so that it is among `me`'s people: what
        // somebody extended and `me` did not answer is in another list.)
        f.line_in(from, to, USD, 5 * S, 0, true);
        expected.push((USD.0, peer.value, name.clone()));
        if n % 12 == 0 {
            f.line_in(from, to, HOUR, S, 0, true);
            expected.push((HOUR.0, peer.value, name));
        }
    }
    f.chain.start_block();
    expected.sort();
    let (below, above) = (
        expected.iter().filter(|row| row.1 < me.value).count(),
        expected.iter().filter(|row| row.1 > me.value).count(),
    );
    assert!(
        below >= 5 && above >= 5,
        "both indexes hold ties of this account: {below} and {above}"
    );
    let expected: Vec<String> = expected
        .into_iter()
        .map(|(unit, _, name)| format!("{unit} {name}"))
        .collect();
    assert_eq!(expected.len(), 65);

    let login = f.login(me);
    let page = |args: &str| -> (Vec<String>, Value) {
        let reply = ask_as(&f.chain, &login, &[], &format!("{{ people({args}) {{ edges {{ cursor node {{ peer unit }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}"));
        assert!(reply.get("errors").is_none(), "{args}: {reply}");
        let page = &reply["data"]["people"];
        (
            page["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    format!(
                        "{} {}",
                        e["node"]["unit"].as_u64().unwrap(),
                        e["node"]["peer"].as_str().unwrap()
                    )
                })
                .collect(),
            page["pageInfo"].clone(),
        )
    };
    let cursor = |info: &Value, end: &str| info[end].as_str().unwrap().to_string();

    // No page is longer than 50, whatever is asked; none asked is 25.
    let (rows, info) = page("first: 1000");
    assert_eq!(rows, expected[..50]);
    assert_eq!(
        (info["hasNextPage"].clone(), info["hasPreviousPage"].clone()),
        (json!(true), json!(false))
    );
    let (rest, info) = page(&format!(
        "first: 1000, after: {}",
        json!(cursor(&info, "endCursor"))
    ));
    assert_eq!(rest, expected[50..]);
    assert_eq!(
        (info["hasNextPage"].clone(), info["hasPreviousPage"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(
        f.field(me, "{ people { nodes { peer } } }", "people")["nodes"]
            .as_array()
            .unwrap()
            .len(),
        25
    );

    // Forward, 7 at a time: every tie once, in key order.
    let (mut seen, mut after) = (Vec::new(), None::<String>);
    loop {
        let (rows, info) = page(&after.as_ref().map_or("first: 7".to_string(), |c| {
            format!("first: 7, after: {}", json!(c))
        }));
        assert_eq!(info["hasPreviousPage"], after.is_some());
        seen.extend(rows);
        if info["hasNextPage"] != true {
            break;
        }
        after = Some(cursor(&info, "endCursor"));
    }
    assert_eq!(seen, expected);

    // Backward, 7 at a time, from the end.
    let (mut seen, mut before) = (Vec::new(), None::<String>);
    loop {
        let (mut rows, info) = page(&before.as_ref().map_or("last: 7".to_string(), |c| {
            format!("last: 7, before: {}", json!(c))
        }));
        assert_eq!(info["hasNextPage"], before.is_some());
        rows.extend(seen);
        seen = rows;
        if info["hasPreviousPage"] != true {
            break;
        }
        before = Some(cursor(&info, "startCursor"));
    }
    assert_eq!(seen, expected);

    // Turning round at a boundary: the page before the third page's start is the second page.
    let (first, info1) = page("first: 7");
    let (second, info2) = page(&format!(
        "first: 7, after: {}",
        json!(cursor(&info1, "endCursor"))
    ));
    let (third, info3) = page(&format!(
        "first: 7, after: {}",
        json!(cursor(&info2, "endCursor"))
    ));
    assert_eq!(
        page(&format!(
            "last: 7, before: {}",
            json!(cursor(&info3, "startCursor"))
        ))
        .0,
        second
    );
    assert_eq!(
        page(&format!(
            "last: 7, before: {}",
            json!(cursor(&info2, "startCursor"))
        ))
        .0,
        first
    );
    assert_eq!([first, second, third].concat(), expected[..21]);

    // Text that is no cursor of this list; and both sizes at once.
    for bad in [
        "first: 1, after: \"zz\"",
        "first: 1, after: \"0000000000000001\"",
        "last: 1, before: \"\"",
        "first: 1, last: 1",
    ] {
        let reply = ask_as(
            &f.chain,
            &login,
            &[],
            &format!("{{ people({bad}) {{ nodes {{ peer }} }} }}"),
        );
        assert!(
            reply["errors"][0]["message"].as_str().is_some_and(|m| m
                == "not a cursor of this list"
                || m == "give `first` or `last`, not both"),
            "{bad}: {reply}"
        );
    }
    // A peer of this account sees one tie per unit, whichever index it is in.
    let one = AccountNumber::from_exact("aapeer").unwrap();
    assert_eq!(
        f.field(one, "{ people { nodes { peer unit } } }", "people")["nodes"],
        json!([{"peer": "middle", "unit": 840}, {"peer": "middle", "unit": 1003}])
    );
}

/// (f) `history` across page boundaries, both ways, with more entries
/// than a page holds; `requests` likewise (a few).
#[test]
fn history_and_requests_are_paged_both_ways_across_page_boundaries() {
    let f = Fixture::new();
    f.line(B, A, 1000 * S, 0, true);
    const ENTRIES: u64 = 57;
    for n in 0..ENTRIES {
        let q = f.preview(A, B, S, &format!("history-{n:04}"), None);
        f.ok(vec![q.action(A)]);
    }
    // Each of the two has its own entries, numbered 1 to 57: numbers.
    let all: Vec<Value> = (1..=ENTRIES).map(|id| json!(id)).collect();
    for (user, login) in [(A, f.login(A)), (B, f.login(B))] {
        let page = |args: &str| page_of(&f.chain, &login, "history", args, "id");
        let cursor = |info: &Value, end: &str| json!(info[end].as_str().unwrap());

        // The newest: the last page; then those before it, to the first.
        let (rows, info) = page("last: 1000");
        assert_eq!(rows, all[7..], "{user}: no page is longer than 50");
        assert_eq!(
            (info["hasPreviousPage"].clone(), info["hasNextPage"].clone()),
            (json!(true), json!(false))
        );
        let (rows, info) = page(&format!(
            "last: 1000, before: {}",
            cursor(&info, "startCursor")
        ));
        assert_eq!(rows, all[..7]);
        assert_eq!(
            (info["hasPreviousPage"].clone(), info["hasNextPage"].clone()),
            (json!(false), json!(true))
        );

        let (mut seen, mut before) = (Vec::new(), None::<Value>);
        loop {
            let (mut rows, info) = page(
                &before
                    .as_ref()
                    .map_or("last: 10".to_string(), |c| format!("last: 10, before: {c}")),
            );
            assert_eq!(info["hasNextPage"], before.is_some());
            rows.extend(seen);
            seen = rows;
            if info["hasPreviousPage"] != true {
                break;
            }
            before = Some(cursor(&info, "startCursor"));
        }
        assert_eq!(seen, all);

        let (mut seen, mut after) = (Vec::new(), None::<Value>);
        loop {
            let (rows, info) = page(&after.as_ref().map_or("first: 10".to_string(), |c| {
                format!("first: 10, after: {c}")
            }));
            assert_eq!(info["hasPreviousPage"], after.is_some());
            seen.extend(rows);
            if info["hasNextPage"] != true {
                break;
            }
            after = Some(cursor(&info, "endCursor"));
        }
        assert_eq!(seen, all);
        assert_eq!(page("").0, all[..25], "none asked: the first 25");
    }
    let r = f.query(Some(B), "{history(before:\"garbage\"){nodes{id}}}");
    assert_eq!(r["errors"][0]["message"], "not a cursor of this list");
    // What an entry says, for each of the two.
    assert_eq!(
        f.field(A, "{ history(last: 1) { nodes { id kind unit peer amount from to received sent earned memo } } }", "history")["nodes"],
        json!([{"id": 57, "kind": SHOWN_TO_YOU, "unit": 840, "peer": "bob", "amount": S, "from": null, "to": "bob", "received": S, "sent": S, "earned": 0, "memo": "private coffee note"}])
    );
    assert_eq!(
        f.field(B, "{ history(last: 1) { nodes { id kind unit peer amount from to received sent earned memo } } }", "history")["nodes"],
        json!([{"id": 57, "kind": SHOWN_BY_YOU, "unit": 840, "peer": "alice", "amount": S, "from": "alice", "to": null, "received": S, "sent": 0, "earned": 0, "memo": "private coffee note"}])
    );

    // Requests, by hash.
    let mut hashes = Vec::new();
    for n in 20..25 {
        hashes.push(crypto::secret_hash(&f.request(C, n, 0, None, 3600)));
    }
    // By name: the order of its bytes.
    hashes.sort();
    let hashes: Vec<Value> = hashes.iter().map(|hash| json!(hash)).collect();
    let login = f.login(C);
    let page = |args: &str| page_of(&f.chain, &login, "requests", args, "hash");
    let (first, info) = page("first: 2");
    assert_eq!(
        (
            first,
            info["hasNextPage"].clone(),
            info["hasPreviousPage"].clone()
        ),
        (hashes[..2].to_vec(), json!(true), json!(false))
    );
    let (second, info) = page(&format!("first: 2, after: {}", info["endCursor"]));
    assert_eq!(
        (second, info["hasNextPage"].clone()),
        (hashes[2..4].to_vec(), json!(true))
    );
    let (third, info) = page(&format!("first: 2, after: {}", info["endCursor"]));
    assert_eq!(
        (
            third,
            info["hasNextPage"].clone(),
            info["hasPreviousPage"].clone()
        ),
        (hashes[4..].to_vec(), json!(false), json!(true))
    );
    let (back, info) = page(&format!("last: 2, before: {}", info["startCursor"]));
    assert_eq!(
        (
            back,
            info["hasPreviousPage"].clone(),
            info["hasNextPage"].clone()
        ),
        (hashes[2..4].to_vec(), json!(true), json!(true))
    );
    assert_eq!(page("last: 50").0, hashes);
}

/// A favor that went by way of somebody, and a favor returned, as each of
/// those they are about is told.
#[test]
fn every_kind_of_entry_is_told_in_favor_words() {
    let f = Fixture::new();
    f.network();
    // A records a favor C showed it, by way of B (who keeps one in a hundred).
    let q = f.preview(A, C, 20 * S, "by-way-of-b-1", None);
    f.ok(vec![q.action(A)]);
    // C records that B returned 5 of the 20 B now stands with.
    f.ok(vec![Wrapper::pack_from(C).settle(
        B,
        USD,
        5 * S,
        refer("return-five-1"),
    )]);

    // The one who recorded it reads THE FAVOR'S SIZE, as the one who showed
    // it does: 20, not the 20.2 that was put on its side. Its record has
    // both: the favor as what reached it, and what went on its side (the
    // favor and what B kept). It kept nothing itself.
    assert_eq!(f.told(A), [(SHOWN_TO_YOU, "carol".into(), 20 * S)]);
    assert_eq!(
        f.field(A, "{ history(first: 1) { nodes { kind peer from to received sent earned amount memo } } }", "history")["nodes"],
        json!([{"kind": SHOWN_TO_YOU, "peer": "carol", "from": null, "to": "carol", "received": 20 * S, "sent": 202 * S / 10, "earned": 0, "amount": 20 * S, "memo": "private coffee note"}])
    );
    assert_eq!(
        f.told(C),
        [
            (SHOWN_BY_YOU, "alice".into(), 20 * S),
            (RETURN_RECORDED, "bob".into(), 5 * S)
        ]
    );
    assert_eq!(
        f.told(B),
        [
            (PASSED_ON, "".into(), 20 * S),
            (RETURNED, "carol".into(), 5 * S)
        ]
    );
    assert_eq!(
        f.field(B, "{ history(first: 1) { nodes { kind peer from to received sent earned amount memo } } }", "history")["nodes"],
        json!([{"kind": PASSED_ON, "peer": null, "from": "alice", "to": "carol", "received": 202 * S / 10, "sent": 20 * S, "earned": 2 * S / 10, "amount": 20 * S, "memo": ""}])
    );

    // The ties, as each sees them. B extends A 100 and C extends B 100,
    // and each accepts whatever the other extends. A's own side of its tie
    // with B says no more than that: it passes nothing on.
    assert_eq!(
        f.tie(A, B, USD),
        tie_json(
            "bob",
            USD,
            [202 * S / 10, 0, 0, 100 * S, 798 * S / 10, 202 * S / 10],
            [ALL, ALL],
            [0, 0],
            [false, true]
        )
    );
    assert_eq!(
        f.tie(B, A, USD),
        tie_json(
            "alice",
            USD,
            [0, 202 * S / 10, 100 * S, 0, 202 * S / 10, 798 * S / 10],
            [ALL, ALL],
            [0, 0],
            [true, false]
        )
    );
    assert_eq!(
        f.tie(B, C, USD),
        tie_json(
            "carol",
            USD,
            [15 * S, 0, 0, 100 * S, 85 * S, 15 * S],
            [ALL, ALL],
            [10_000, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(C, B, USD),
        tie_json(
            "bob",
            USD,
            [0, 15 * S, 100 * S, 0, 15 * S, 85 * S],
            [ALL, ALL],
            [0, 10_000],
            [true, true]
        )
    );
    assert!(f.tie(A, C, USD).is_null() && f.tie(A, B, PSI).is_null());
}

// ---- An invite's favor, as the queries tell it ----------------------------

/// (a)(b)(c)(d) with an account that sends what the invite service sends
/// (the whole flow with the real invite service is in `invite_tests.rs`).
#[test]
fn an_invites_favor_is_told_to_both_by_its_kind_and_no_note_is_reserved() {
    let f = Fixture::with_invite();
    f.ok(vec![f.invite_favor(D, A, INVITED)]);

    // (a) Both list the other, and both histories have the invite's entry.
    assert_eq!(
        f.field(
            D,
            &format!("{{ people {{ nodes {{ {TIE} }} }} }}"),
            "people"
        )["nodes"],
        json!([tie_json(
            "alice",
            PSI,
            [200 * S, 0, 0, 200 * S, 0, 200 * S],
            [INVITED, 0], // (Taking the invite accepted what the inviter extends.)
            [0, 0],       // The newcomer's side is not set; the inviter's passes on.
            [false, true]
        )])
    );
    assert_eq!(
        f.field(
            A,
            &format!("{{ people {{ nodes {{ {TIE} }} }} }}"),
            "people"
        )["nodes"],
        json!([tie_json(
            "dan",
            PSI,
            [0, 200 * S, 200 * S, 0, 200 * S, 0],
            [0, INVITED],
            [0, 0],
            [true, false]
        )])
    );
    assert_eq!(f.told(D), [(INVITE_SHOWN_TO_YOU, "alice".into(), 200 * S)]);
    assert_eq!(f.told(A), [(INVITE_SHOWN_BY_YOU, "dan".into(), 200 * S)]);
    assert_eq!(
        f.field(D, "{ history { nodes { memo unit } } }", "history")["nodes"],
        json!([{"memo": "", "unit": 1002}]),
        "an invite's favor is told by its kind: it carries no note"
    );
    // The two receipts, as they are stored: kinds of their own, no note.
    let stored: Vec<(AccountNumber, u8, String)> = f
        .chain
        .open::<Receipt, Receipts>()
        .get_index_pk()
        .iter()
        .map(|r| (r.owner, r.kind, r.memo))
        .collect();
    assert_eq!(stored.len(), 2);
    assert!(stored.contains(&(D, INVITE_SHOWN_TO_YOU, String::new())));
    assert!(stored.contains(&(A, INVITE_SHOWN_BY_YOU, String::new())));

    // (b) The newcomer extends the same good will back: both see it at
    // once. It is an offer until the inviter accepts it, and no more can
    // flow back than before. (Before a tie's side was an offer and an
    // acceptance this read 400 at once: what one extended counted
    // without the other's word.)
    f.ok(vec![Wrapper::pack_from(D).set_line(
        A,
        PSI,
        200 * S,
        ALL,
        0,
        true,
    )]);
    assert_eq!(
        f.tie(D, A, PSI),
        tie_json(
            "alice",
            PSI,
            [200 * S, 0, 200 * S, 200 * S, 0, 200 * S],
            [ALL, 0],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(A, D, PSI),
        tie_json(
            "dan",
            PSI,
            [0, 200 * S, 200 * S, 200 * S, 200 * S, 0],
            [0, ALL],
            [0, 0],
            [true, true]
        )
    );
    // The inviter accepts it (its side as it was, and whatever the
    // newcomer extends accepted): twice as much can flow back.
    f.ok(vec![Wrapper::pack_from(A).set_line(
        D,
        PSI,
        200 * S,
        ALL,
        0,
        true,
    )]);
    assert_eq!(
        f.tie(D, A, PSI),
        tie_json(
            "alice",
            PSI,
            [200 * S, 0, 200 * S, 200 * S, 0, 400 * S],
            [ALL, ALL],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(A, D, PSI),
        tie_json(
            "dan",
            PSI,
            [0, 200 * S, 200 * S, 200 * S, 400 * S, 0],
            [ALL, ALL],
            [0, 0],
            [true, true]
        )
    );

    // (d) No note is reserved. The words an invite's favor once carried
    // as its note are an ordinary note now: `pay` takes them, from
    // whoever sends them, and what is recorded is an ordinary entry.
    let words = "Invite: fuel and welcome gift";
    let q = f.preview_psi(A, D, S, "reserved-note-1");
    f.ok(vec![q.with_note(A, words)]);
    assert_eq!(
        f.field(A, "{ history(last: 1) { nodes { kind memo } } }", "history")["nodes"],
        json!([{"kind": SHOWN_TO_YOU, "memo": words}])
    );
    assert_eq!(
        f.field(D, "{ history(last: 1) { nodes { kind memo } } }", "history")["nodes"],
        json!([{"kind": SHOWN_BY_YOU, "memo": words}])
    );
    assert_eq!(
        f.told(A),
        [
            (INVITE_SHOWN_BY_YOU, "dan".into(), 200 * S),
            (SHOWN_TO_YOU, "dan".into(), S)
        ]
    );
    assert_eq!(
        f.told(D),
        [
            (INVITE_SHOWN_TO_YOU, "alice".into(), 200 * S),
            (SHOWN_BY_YOU, "alice".into(), S)
        ]
    );

    // (c) 399 more can flow back (400 in all), and not one unit beyond.
    assert_eq!(f.tie(A, D, PSI)["canFlowToYou"], json!(399 * S));
    f.unavailable(A, D, PSI, 399 * S + 1, "one-too-many", None);
    let q = f.preview_psi(A, D, 399 * S, "all-of-it-001");
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.tie(A, D, PSI),
        tie_json(
            "dan",
            PSI,
            [200 * S, 0, 200 * S, 200 * S, 0, 400 * S],
            [ALL, ALL],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(D, A, PSI),
        tie_json(
            "alice",
            PSI,
            [0, 200 * S, 200 * S, 200 * S, 400 * S, 0],
            [ALL, ALL],
            [0, 0],
            [true, true]
        )
    );
}

// ---- The client plugin's own text and reading -----------------------------

/// The client plugin's query text, as it builds it, meets the schema
/// (compiled as its host compiles it), and its own reader makes the
/// interface's records of the answers.
#[test]
fn the_client_plugins_queries_are_answered_and_read() {
    use crate::answers;
    use psibase_client_plugin::Page;
    let f = Fixture::with_invite();
    f.ok(vec![f.invite_favor(D, A, INVITED)]);
    f.line(B, A, 100 * S, 250, false);
    let q = f.preview(A, B, 3 * S, "plugin-read-01", None);
    f.ok(vec![q.action(A)]);
    let secret = f.request(A, 7, 25 * S / 10, Some(B), 3600);
    f.ok(vec![Wrapper::pack_from(A).set_receiving(true)]);

    let as_the_plugin = |user: Option<AccountNumber>, fields: String| {
        answers::data(&serde_json::to_vec(&f.query(user, &answers::query(&fields))).unwrap())
    };

    let people = answers::people_of(
        &as_the_plugin(Some(A), answers::people(&Page::first(10))).unwrap(),
        5,
    )
    .unwrap();
    assert_eq!(people.block, 5);
    assert_eq!(people.edges.len(), 2);
    assert!(!people.page_info.has_next_page && !people.page_info.end_cursor.is_empty());
    let with_dan = people.nodes().find(|tie| tie.peer == "dan").unwrap();
    assert_eq!(
        (
            with_dan.unit,
            with_dan.shown_by_you,
            with_dan.you_extend,
            with_dan.can_flow_to_you,
            with_dan.can_flow_to_them
        ),
        (PSI.0, INVITED, INVITED, INVITED, 0)
    );
    // The second page, from the plugin's own cursor: nothing more.
    let next = answers::people_of(
        &as_the_plugin(
            Some(A),
            answers::people(&Page::after(10, people.page_info.end_cursor.clone())),
        )
        .unwrap(),
        0,
    )
    .unwrap();
    assert!(next.edges.is_empty() && next.page_info.has_previous_page);

    let tie = answers::the_tie(&as_the_plugin(Some(A), answers::tie("bob", USD.0)).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        tie,
        crate::api::Tie {
            peer: "bob".into(),
            unit: USD.0,
            shown_to_you: 3 * S,
            shown_by_you: 0,
            you_extend: 0,
            they_extend: 100 * S,
            // Each takes whatever the other extends (the fixture's `line`).
            you_accept: crate::api::ACCEPT_ALL,
            they_accept: crate::api::ACCEPT_ALL,
            can_flow_to_you: 97 * S,
            can_flow_to_them: 3 * S,
            your_fee_ppm: 0,
            their_fee_ppm: 250,
            // A's own side says no more than that it accepts; B set its
            // own to pass nothing on.
            your_forwarding: false,
            their_forwarding: false,
        }
    );
    assert_eq!(crate::api::ACCEPT_ALL, ALL);
    assert_eq!(
        answers::the_tie(&as_the_plugin(Some(A), answers::tie("carol", USD.0)).unwrap()).unwrap(),
        None
    );

    // The history, the newest first, a page at a time.
    let newest = answers::history_of(
        &as_the_plugin(Some(A), answers::history(&Page::first(1))).unwrap(),
        0,
    )
    .unwrap();
    assert_eq!(newest.edges.len(), 1);
    let entry = &newest.edges[0].node;
    assert_eq!(
        (
            entry.id,
            entry.kind,
            entry.peer.as_str(),
            (entry.unit, entry.amount),
            entry.to.as_str(),
            entry.from.as_str(),
            entry.memo.as_str()
        ),
        (
            2,
            crate::api::kind::SHOWN_TO_YOU,
            "bob",
            (USD.0, 3 * S),
            "bob",
            "",
            "private coffee note"
        )
    );
    assert!(entry.time > 0);
    assert!(newest.page_info.has_next_page && !newest.page_info.has_previous_page);
    let older = answers::history_of(
        &as_the_plugin(
            Some(A),
            answers::history(&Page::after(1, newest.page_info.end_cursor.clone())),
        )
        .unwrap(),
        0,
    )
    .unwrap();
    assert_eq!(
        older
            .edges
            .iter()
            .map(|edge| (edge.node.id, edge.node.kind, edge.node.peer.as_str()))
            .collect::<Vec<_>>(),
        [(1, crate::api::kind::INVITE_SHOWN_BY_YOU, "dan")]
    );
    assert!(!older.page_info.has_next_page && older.page_info.has_previous_page);

    // The requests are asked for with the chain's own time in the same
    // answer: what the plugin holds a kept secret's expiry against.
    let listed = as_the_plugin(
        Some(A),
        answers::requests_at_the_chains_time(&Page::first(10)),
    )
    .unwrap();
    assert_eq!(
        i64::from(answers::the_settings(&listed).unwrap().server_time),
        f.time()
    );
    let requests = answers::requests_of(&listed, 0).unwrap();
    assert_eq!(requests.edges.len(), 1);
    let request = &requests.edges[0].node;
    assert_eq!(
        (
            request.hash,
            request.unit,
            request.amount,
            request.from.as_str(),
            request.secret
        ),
        (
            crypto::secret_hash(&secret),
            USD.0,
            25 * S / 10,
            "bob",
            None
        )
    );
    assert!(
        i64::from(request.expires_at) > f.time() + 3500
            && i64::from(request.expires_at) <= f.time() + 3600,
        "{}",
        request.expires_at
    );

    let settings =
        answers::the_settings(&as_the_plugin(Some(A), answers::settings()).unwrap()).unwrap();
    assert!(settings.request_only && settings.routing_ready && settings.server_time > 0);

    // A quote against the request, as B; and what the plugin then signs is good.
    let quote = answers::the_quote(
        &as_the_plugin(
            Some(B),
            answers::quote(
                "alice",
                USD.0,
                25 * S / 10,
                &refer("plugin-quote-01"),
                Some(&secret),
            ),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            quote.payee.as_str(),
            quote.unit,
            quote.amount,
            quote.fee,
            quote.total,
            quote.reference
        ),
        (
            "alice",
            USD.0,
            25 * S / 10,
            0,
            25 * S / 10,
            refer("plugin-quote-01")
        )
    );
    assert_eq!(quote.encoded_route.len(), crypto::ENVELOPE);
    assert!(i64::from(quote.expires_at) > f.time());
    f.ok(vec![Wrapper::pack_from(B).pay(
        A,
        Unit(quote.unit),
        quote.amount,
        quote.total,
        bytes(&quote.encoded_route),
        quote.reference,
        text("thanks"),
    )]);

    // A refusal is the failure, in the service's words.
    assert_eq!(
        as_the_plugin(None, answers::people(&Page::first(10)))
            .unwrap_err()
            .text(),
        SIGN_IN
    );
    assert_eq!(
        as_the_plugin(
            Some(B),
            answers::quote("alice", USD.0, 25 * S / 10, &refer("plugin-quote-02"), None,)
        )
        .unwrap_err()
        .text(),
        INVALID
    );

    // The three lists of what was extended to A and is no tie of its own,
    // asked and read as the people are: B, whom A has a tie with, extends
    // it hours; C, whom it has none with, USD and BTC, and A puts the BTC
    // aside. What A accepts of each is nothing; each of them accepts
    // whatever A extends.
    f.ok(vec![
        Wrapper::pack_from(B).set_line(A, HOUR, 5 * S, ALL, 0, true),
        Wrapper::pack_from(C).set_line(A, USD, 7 * S, ALL, 0, true),
        Wrapper::pack_from(C).set_line(A, BTC, 9 * S, ALL, 0, true),
        Wrapper::pack_from(A).set_aside(C, BTC),
    ]);
    for (list, expected) in [
        (answers::OFFERS, ("bob", HOUR.0, 5 * S)),
        (answers::OFFERS_FROM_OTHERS, ("carol", USD.0, 7 * S)),
        (answers::PUT_ASIDE, ("carol", BTC.0, 9 * S)),
    ] {
        let read = answers::ties_of(
            &as_the_plugin(Some(A), answers::ties(list, &Page::first(10))).unwrap(),
            list,
            5,
        )
        .unwrap();
        assert!(!read.page_info.has_next_page, "{list}");
        let rows: Vec<_> = read
            .nodes()
            .map(|tie| {
                (
                    tie.peer.as_str(),
                    tie.unit,
                    tie.they_extend,
                    tie.you_accept,
                    tie.they_accept,
                    tie.can_flow_to_you,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [(expected.0, expected.1, expected.2, 0, ALL, 0)],
            "{list}"
        );
        // Nobody signed in is refused, in the plugin's reading too.
        assert_eq!(
            as_the_plugin(None, answers::ties(list, &Page::first(10)))
                .unwrap_err()
                .text(),
            SIGN_IN
        );
    }
}

// ---- Units: the built-in ones, by their codes -------------------------------

/// The units a view is offered are the one table's, row for row; they are
/// about nobody, so anybody is told them.
#[test]
fn the_built_in_units_are_listed_from_the_one_table() {
    let f = Fixture::new();
    let listed = f.query(None, "{units{code letters name places}}");
    assert!(listed.get("errors").is_none(), "{listed}");
    let table: Vec<Value> = favor_core::UNITS
        .iter()
        .map(|row| {
            json!({"code": row.unit.0, "letters": row.letters, "name": row.name, "places": row.places})
        })
        .collect();
    assert_eq!(table.len(), favor_core::CODES.len());
    assert_eq!(listed["data"]["units"], Value::Array(table));
    let of = |code: u16| {
        listed["data"]["units"]
            .as_array()
            .unwrap()
            .iter()
            .find(|unit| unit["code"] == code)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(
        of(840),
        json!({"code": 840, "letters": "USD", "name": "US Dollar", "places": 2})
    );
    assert_eq!(of(392)["places"], 0);
    assert_eq!(of(959)["letters"], "XAU");
    assert_eq!(
        of(1003),
        json!({"code": 1003, "letters": "HOUR", "name": "hour", "places": 2})
    );
    assert!(of(999).is_null());
    // The signed-in account is told the same.
    assert_eq!(
        f.query(Some(A), "{units{code letters name places}}")["data"]["units"],
        listed["data"]["units"]
    );
}

/// A number that is no unit's code is refused by every action that takes
/// a unit, in one sentence, and by a quote in the same words.
#[test]
fn a_unit_that_is_not_built_in_is_refused_by_every_action_and_by_a_quote() {
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, B, S, "known-unit-01", None);
    let expiry = f.time() + 3600;
    for unit in [Unit(0), Unit(841), NO_UNIT, Unit(1004), Unit(u16::MAX)] {
        for action in [
            Wrapper::pack_from(A).set_line(B, unit, S, ALL, 0, true),
            Wrapper::pack_from(A).create_request([0xab; 32], unit, S, expiry, None),
            Wrapper::pack_from(A).pay(
                B,
                unit,
                q.amount,
                q.total,
                bytes(&q.encoded_route),
                q.reference,
                text(""),
            ),
            Wrapper::pack_from(B).settle(A, unit, S, refer("no-such-unit-1")),
        ] {
            f.reject(vec![action], favor_core::UNKNOWN);
        }
        let before = f.snapshot();
        let asked = f.preview_result(A, B, unit, S, "no-such-unit-2", None);
        assert_eq!(
            asked["errors"][0]["message"],
            favor_core::UNKNOWN,
            "{asked}"
        );
        assert!(before == f.snapshot());
        // There is no tie in it, and there never is one.
        assert!(f.tie(A, B, unit).is_null());
    }
    // (`invite_favor` takes no unit: an invite's favor is in PSI.)
    // What the refusals left is as it was: the quote is still good.
    f.ok(vec![q.action(A)]);
}

/// No amount is rounded anywhere: the smallest step of a unit, and the
/// most an amount may be less one step, go in and come out as they are,
/// in a unit of no places, of two, of three and of eight.
#[test]
fn the_smallest_step_of_a_unit_goes_in_and_comes_out_as_it_is() {
    use crate::answers;
    let f = Fixture::new();
    const KWD: Unit = Unit(414);
    let quoted = |unit: Unit, amount: u64, reference: &str| -> Preview {
        let result = f.preview_result(A, B, unit, amount, reference, None);
        assert!(result.get("errors").is_none(), "{result}");
        serde_json::from_value(result["data"]["quote"].clone()).unwrap()
    };
    for (unit, places) in [(favor_core::JPY, 0), (USD, 2), (KWD, 3), (BTC, 8)] {
        assert_eq!(favor_core::row(unit).unwrap().places, places);
        let code = unit.0;
        // B extends A the most there is less one step; A extends B one step.
        let most = routing::MAX_AMOUNT - 1;
        f.ok(vec![
            Wrapper::pack_from(B).set_line(A, unit, most, ALL, 0, true),
            Wrapper::pack_from(A).set_line(B, unit, 1, ALL, 0, true),
        ]);
        // One step of a favor.
        let q = quoted(unit, 1, &format!("one-step-{code}"));
        assert_eq!((q.unit, q.amount, q.total, q.fee), (code, 1, 1, 0));
        f.ok(vec![q.action(A)]);
        assert_eq!(f.row(A, B, unit).balance.unsigned_abs(), 1);
        assert_eq!(
            f.tie(A, B, unit),
            tie_json(
                "bob",
                unit,
                [1, 0, 1, most, most - 1, 2],
                [ALL, ALL],
                [0, 0],
                [true, true]
            )
        );
        // All the rest of it, to the last step: a number of sixteen digits.
        let rest = most - 1;
        let q = quoted(unit, rest, &format!("all-the-rest-{code}"));
        assert_eq!((q.amount, q.total, q.fee), (rest, rest, 0));
        f.ok(vec![q.action(A)]);
        assert_eq!(f.row(A, B, unit).balance.unsigned_abs(), most);
        f.unavailable(A, B, unit, 1, &format!("not-one-more-{code}"), None);
        // B records that A returned one step, and then one step less than all.
        f.ok(vec![Wrapper::pack_from(B).settle(
            A,
            unit,
            1,
            refer(&format!("one-step-back-{code}")),
        )]);
        assert_eq!(
            f.tie(A, B, unit),
            tie_json(
                "bob",
                unit,
                [rest, 0, 1, most, 1, rest + 1],
                [ALL, ALL],
                [0, 0],
                [true, true]
            )
        );
        assert_eq!(
            f.tie(B, A, unit),
            tie_json(
                "alice",
                unit,
                [0, rest, most, 1, rest + 1, 1],
                [ALL, ALL],
                [0, 0],
                [true, true]
            )
        );
        // The history has each amount as it was given.
        let told = f.told(A);
        assert_eq!(
            told[told.len() - 3..],
            [
                (SHOWN_TO_YOU, "bob".to_string(), 1),
                (SHOWN_TO_YOU, "bob".to_string(), rest),
                (RETURNED, "bob".to_string(), 1)
            ]
        );
        // And the client plugin's reading of the same answer is the same number.
        let read = answers::the_tie(
            &answers::data(
                &serde_json::to_vec(&f.query(Some(A), &answers::query(&answers::tie("bob", code))))
                    .unwrap(),
            )
            .unwrap(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            (
                read.unit,
                read.shown_to_you,
                read.they_extend,
                read.can_flow_to_them
            ),
            (code, rest, most, rest + 1)
        );
    }
    // Four units, four ties of the same two people: one each.
    assert_eq!(
        f.chain.open::<Line, Lines>().get_index_pk().iter().count(),
        4
    );
}

/// WHAT THE QUERY SERVICE REALLY GIVES FOR A 64-BIT NUMBER: a JSON number,
/// whatever its size. (A host writes the 64-bit integers of a pql answer
/// as numbers; this is psio's own reader in that mode, as the hosts use
/// it.) What can flow across a tie both of whose sides extend the most is
/// more than 2^53: it is a number still, not its digits in a string, and
/// the client plugin's reader, which takes a number and nothing else,
/// reads it exactly.
#[test]
fn a_figure_above_2_to_the_53_is_answered_as_a_number_and_read_exactly() {
    use crate::answers;
    let f = Fixture::new();
    let most = routing::MAX_AMOUNT;
    assert!(most < (1 << 53) && 2 * most > (1 << 53));
    f.line(B, A, most, 0, true);
    f.line(A, B, most, 0, true);
    let q = f.preview(A, B, most, "most-there-is-1", None);
    f.ok(vec![q.action(A)]);
    // B has shown A the most there is: twice that can flow back to B.
    let raw = f.tie(A, B, USD);
    for (figure, value) in [
        ("shownToYou", most),
        ("shownByYou", 0),
        ("youExtend", most),
        ("theyExtend", most),
        ("canFlowToYou", 0),
        ("canFlowToThem", 2 * most),
    ] {
        assert!(raw[figure].is_u64(), "{figure} is {}", raw[figure]);
        assert_eq!(raw[figure].as_u64(), Some(value), "{figure}");
    }
    let read = answers::the_tie(
        &answers::data(
            &serde_json::to_vec(&f.query(Some(A), &answers::query(&answers::tie("bob", USD.0))))
                .unwrap(),
        )
        .unwrap(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (
            read.shown_to_you,
            read.can_flow_to_you,
            read.can_flow_to_them
        ),
        (most, 0, 2 * most)
    );
    // The quote's own figures are numbers too.
    let quoted = f.preview_result(B, A, USD, 2 * S, "numbers-only-1", None);
    for figure in ["amount", "total", "fee"] {
        assert!(quoted["data"]["quote"][figure].is_u64(), "{quoted}");
    }
}

/// An account whose name is too long for its number to spell (the number
/// is a hash of the name) is named in full wherever an answer names it:
/// the spelling is the row Accounts keeps. (A row of Favor names no
/// account Accounts has no row for: the actions check each one when the
/// row is written. Were there one, the field fails in words and answers no
/// empty name: `words::spelled` and its test in the query service.)
#[test]
fn a_person_with_a_long_name_is_named_in_full_wherever_they_are_named() {
    const NAME: &str = "abcdefghijklmnopqrstuvwx";
    let f = Fixture::new();
    let long: psibase::AccountName = NAME.parse().unwrap();
    let l = long.number();
    assert!(l.is_hashed());
    f.chain.new_account(long).unwrap();
    // L extends A good will; A records a favor L showed them.
    f.line(l, A, 100 * S, 0, true);
    let quoted = f.preview_result(A, l, USD, 2 * S, "long-name-0001", None);
    assert_eq!(quoted["data"]["quote"]["payee"], NAME, "{quoted}");
    let q: Preview = serde_json::from_value(quoted["data"]["quote"].clone()).unwrap();
    assert_eq!(q.payee, l);
    f.ok(vec![q.action(A)]);
    // The tie, asked for by the name and listed.
    assert_eq!(f.tie(A, l, USD)["peer"], NAME);
    let people = f.field(A, "{people(first:5){nodes{peer}}}", "people");
    assert_eq!(people["nodes"], json!([{ "peer": NAME }]));
    // History: the one it is about, and who it went on to.
    let entries = "{history(first:5){nodes{kind peer from to}}}";
    assert_eq!(
        f.field(A, entries, "history")["nodes"],
        json!([{ "kind": SHOWN_TO_YOU, "peer": NAME, "from": null, "to": NAME }])
    );
    assert_eq!(
        f.field(l, entries, "history")["nodes"],
        json!([{ "kind": SHOWN_BY_YOU, "peer": "alice", "from": "alice", "to": null }])
    );
    // A request made for one account only names it.
    f.ok(vec![Wrapper::pack_from(A).create_request(
        crypto::secret_hash(&[7; 32]),
        USD,
        S,
        f.time() + 600,
        Some(l),
    )]);
    assert_eq!(
        f.field(A, "{requests(first:5){nodes{from}}}", "requests")["nodes"],
        json!([{ "from": NAME }])
    );
}

/// A favor that goes by way of somebody is in one unit from end to end:
/// it moves the ties of that unit and touches no tie of another, although
/// the same people are tied in the others, and more directly.
#[test]
fn a_favor_by_way_of_somebody_in_one_unit_touches_no_tie_in_another() {
    let f = Fixture::new();
    // In USD: A to C by way of B only (B keeps one in a hundred).
    f.network();
    // In EUR, BTC and gold: the same three, and A and C directly as well.
    let others = [favor_core::EUR, BTC, favor_core::XAU];
    for unit in others {
        f.ok(vec![
            Wrapper::pack_from(B).set_line(A, unit, 100 * S, ALL, 0, true),
            Wrapper::pack_from(C).set_line(B, unit, 100 * S, ALL, 0, true),
            Wrapper::pack_from(B).set_line(C, unit, 0, ALL, 10_000, true),
            Wrapper::pack_from(C).set_line(A, unit, 100 * S, ALL, 0, true),
            // (A takes what the two extend it, and says nothing else.)
            Wrapper::pack_from(A).set_line(B, unit, 0, ALL, 0, false),
            Wrapper::pack_from(A).set_line(C, unit, 0, ALL, 0, false),
        ]);
    }
    let ties = |f: &Fixture, usd: bool| -> Vec<Vec<u8>> {
        f.chain
            .open::<Line, Lines>()
            .get_index_pk()
            .iter()
            .filter(|line| (line.unit == USD) == usd)
            .map(|line| psio::to_pssz(&line))
            .collect()
    };
    let (usd_before, others_before) = (ties(&f, true), ties(&f, false));
    assert_eq!((usd_before.len(), others_before.len()), (2, 9));

    let q = f.preview(A, C, 20 * S, "one-unit-only-1", None);
    assert_eq!((q.unit, q.total, q.fee), (USD.0, 202 * S / 10, 2 * S / 10));
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), 2_020_000_000);
    assert_eq!(f.in_favor(C, B), 2_000_000_000);
    assert!(
        others_before == ties(&f, false),
        "a favor in USD changed a tie in another unit"
    );
    // No tie was made in USD for the favor either: A and C have none there.
    assert!(f
        .chain
        .open::<Line, Lines>()
        .get_index_by_pair()
        .get(&pair_key(USD, A, C))
        .is_none());
    // Every entry of it is in USD.
    for user in [A, B, C] {
        assert_eq!(
            f.field(user, "{ history { nodes { unit } } }", "history")["nodes"],
            json!([{"unit": 840}])
        );
    }
    // The good will of the other units is no good will in USD: of B's 100
    // to A, 79.8 is left, and no more than that flows, whatever the three
    // extend each other in EUR, BTC and gold.
    f.unavailable(A, C, USD, 80 * S, "not-from-others", None);
    // And the other way about: a favor in EUR (directly, which is the
    // cheapest way there) moves nothing in USD and nothing in BTC or gold.
    let usd_after = ties(&f, true);
    let result = f.preview_result(A, C, favor_core::EUR, 50 * S, "in-euro-only-1", None);
    let q: Preview = serde_json::from_value(result["data"]["quote"].clone()).unwrap();
    assert_eq!((q.unit, q.total, q.fee), (favor_core::EUR.0, 50 * S, 0));
    f.ok(vec![q.action(A)]);
    assert!(usd_after == ties(&f, true));
    assert_eq!(f.row(A, C, favor_core::EUR).balance.unsigned_abs(), 50 * S);
    for unit in [BTC, favor_core::XAU] {
        for (x, y) in [(A, B), (B, C), (A, C)] {
            assert_eq!(f.row(x, y, unit).balance, 0);
        }
    }
    assert_eq!(f.row(A, B, favor_core::EUR).balance, 0);
    assert_eq!(f.row(B, C, favor_core::EUR).balance, 0);
}

/// The hour is a built-in unit of two places (a hundredth of an hour): a
/// favor in hours is recorded and returned like a favor in any other.
#[test]
fn a_favor_in_hours_is_recorded_and_returned_like_any_other() {
    let f = Fixture::new();
    let hour = favor_core::row(HOUR).unwrap();
    assert_eq!(
        (HOUR, hour.letters, hour.name, hour.places),
        (Unit(1003), "HOUR", "hour", 2)
    );
    // B extends A good will of ten hours.
    f.ok(vec![
        Wrapper::pack_from(B).set_line(A, HOUR, 1000, ALL, 0, true)
    ]);
    f.accept(A, B, HOUR);
    // A records a favor of an hour and a half that B showed it.
    let result = f.preview_result(A, B, HOUR, 150, "an-hour-and-a-half", None);
    assert!(result.get("errors").is_none(), "{result}");
    let q: Preview = serde_json::from_value(result["data"]["quote"].clone()).unwrap();
    assert_eq!((q.unit, q.amount, q.total, q.fee), (1003, 150, 150, 0));
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.tie(A, B, HOUR),
        tie_json(
            "bob",
            HOUR,
            [150, 0, 0, 1000, 850, 150],
            [ALL, ALL],
            [0, 0], // A's own side says no more than that it accepts.
            [false, true]
        )
    );
    // B records that A returned half an hour; no more than was shown can be.
    let returned = |amount: u64, reference: &str| {
        Wrapper::pack_from(B).settle(A, HOUR, amount, refer(reference))
    };
    f.reject(vec![returned(151, "too-many-hours")], RETURN_TOO_MUCH);
    f.ok(vec![returned(50, "half-an-hour-back")]);
    assert_eq!(
        f.tie(B, A, HOUR),
        tie_json(
            "alice",
            HOUR,
            [0, 100, 1000, 0, 100, 900],
            [ALL, ALL],
            [0, 0],
            [true, false]
        )
    );
    assert_eq!(
        f.field(
            A,
            "{ history { nodes { kind unit peer amount } } }",
            "history"
        )["nodes"],
        json!([
            {"kind": SHOWN_TO_YOU, "unit": 1003, "peer": "bob", "amount": 150},
            {"kind": RETURNED, "unit": 1003, "peer": "bob", "amount": 50}
        ])
    );
    // A request in hours, used by the one it is for.
    let secret = [77; 32];
    f.ok(vec![Wrapper::pack_from(B).create_request(
        crypto::secret_hash(&secret),
        HOUR,
        25,
        f.time() + 3600,
        Some(A),
    )]);
    assert_eq!(
        f.field(B, "{ requests { nodes { unit amount from } } }", "requests")["nodes"],
        json!([{"unit": 1003, "amount": 25, "from": "alice"}])
    );
    let result = f.preview_result(A, B, HOUR, 25, "a-quarter-hour-1", Some(&secret));
    assert!(result.get("errors").is_none(), "{result}");
    let q: Preview = serde_json::from_value(result["data"]["quote"].clone()).unwrap();
    f.ok(vec![q.action(A)]);
    assert_eq!(f.row(A, B, HOUR).balance.unsigned_abs(), 125);
    // Hours are hours: the two have no tie in any other unit.
    assert!(f.tie(A, B, USD).is_null() && f.tie(A, B, PSI).is_null());
}

/// Every string and every list an action takes has a bound, and one that
/// is longer is refused where the arguments are read: the action does not
/// run, and nothing is changed.
#[test]
fn what_is_longer_than_its_bound_is_refused_where_the_arguments_are_read() {
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, S, "bounded-args-1", None);
    for (action, name, kind) in [
        // A note of 257 bytes.
        (
            q.with_note(A, &"x".repeat(MAX_MEMO + 1)),
            "pay",
            "BoundedString",
        ),
        // A sealed way one byte longer than an envelope.
        (
            Preview {
                encoded_route: vec![0; crypto::ENVELOPE + 1],
                ..q.clone()
            }
            .action(A),
            "pay",
            "BoundedList",
        ),
        // A key of 33 bytes.
        (
            Wrapper::pack().rotate_key(bytes(&[1; 33])),
            "rotate_key",
            "BoundedList",
        ),
    ] {
        f.reject(vec![action], &too_long(name, kind));
    }
    // (A reference and a request's name have no bound to be over: each
    // is its bytes, 16 and 32, by its type.)
    // At its bound a note is read: 256 bytes.
    let q = f.preview(A, C, S, "note-at-bound-1", None);
    f.ok(vec![q.with_note(A, &"x".repeat(MAX_MEMO))]);
}

// ---- Finding a way: what the search reads of the ties ---------------------
//
// The search itself is `routing`'s, and is tested there against every
// simple way of small networks. These are of what it is given on a chain:
// the ties into an account by room (`Lines`' `into_low` and `into_high`,
// read by `Reader`), which `put` keeps as favors move and sides are set.

impl Fixture {
    /// THE ROOM INDEX SAYS WHAT THE ROWS SAY. For every account that has
    /// a tie, in every unit it has one in: the ties into it as the search
    /// reads them are the ties whose other side passes on and has room,
    /// worked out here from the rows' own members: the roomiest first, of
    /// equal room the higher account first, and from an amount up the same
    /// list cut where the room falls below it. What the row keeps of its
    /// room for the index is what its other members say. A tie read by its two
    /// accounts says the same of each direction, room or none; and an
    /// account's neighbours with room are its ties in the order of their
    /// numbers.
    #[track_caller]
    fn rooms_agree(&self) {
        use routing::Ties;
        use std::collections::BTreeMap;
        let rows: Vec<Line> = self
            .chain
            .open::<Line, Lines>()
            .get_index_pk()
            .iter()
            .collect();
        // (into, unit) -> (room, from, what `from` keeps), where `from`
        // passes on and there is room; (from, unit) -> (to, room), any.
        let mut into = BTreeMap::<(u64, u16), Vec<(u64, u64, u32)>>::new();
        let mut out_of = BTreeMap::<(u64, u16), Vec<(u64, u64)>>::new();
        for row in &rows {
            let mut reader = Reader::new(self.chain.open::<Line, Lines>(), row.unit);
            // A row with nothing on it is not kept.
            assert!(
                row.low_limit > 0 || row.high_limit > 0 || row.balance != 0,
                "a row with nothing on it: {row:?}"
            );
            // The room for a favor from one of the two: what the OTHER
            // extends, as far as this one accepts it (the smaller of the
            // two), with what stands in this one's favor.
            for (from, to, room, passes, keeps, class) in [
                (
                    row.low,
                    row.high,
                    std::cmp::min(row.high_limit, row.low_accept) as i128 + row.balance as i128,
                    row.low_forward,
                    row.low_fee,
                    row.low_class,
                ),
                (
                    row.high,
                    row.low,
                    std::cmp::min(row.low_limit, row.high_accept) as i128 - row.balance as i128,
                    row.high_forward,
                    row.high_fee,
                    row.high_class,
                ),
            ] {
                let room = room.max(0) as u64;
                // There is room for a favor from an account only on a tie
                // whose side it set.
                assert!(class <= super::class::ASIDE, "a class there is none of");
                if class != super::class::OWN {
                    assert_eq!(room, 0, "room from {from}, who did not set its side");
                }
                // What the row keeps for the index: the room where `from`
                // passes on, and nothing where it does not.
                assert_eq!(
                    if to == row.low {
                        row.room_into_low
                    } else {
                        row.room_into_high
                    },
                    if passes { room } else { 0 },
                    "the room kept into {to} from {from}"
                );
                let list = into.entry((to.value, row.unit.0)).or_default();
                if passes && room > 0 {
                    list.push((room, from.value, keeps));
                }
                // (An account's neighbours are read of its own ties.)
                if class == super::class::OWN {
                    out_of
                        .entry((from.value, row.unit.0))
                        .or_default()
                        .push((to.value, room));
                }
                let (number, edge) = reader.between(from.value, to.value).unwrap().unwrap();
                // (The room of the tie itself, passed on or not.)
                assert_eq!(
                    edge,
                    routing::Edge {
                        from: from.value,
                        to: to.value,
                        capacity: room,
                        fee_ppm: keeps,
                        forwarding: passes,
                    }
                );
                let (named, goes_from) = reader.named(number);
                assert_eq!((named.id, goes_from), (row.id, from));
            }
        }
        for ((account, unit), mut list) in into {
            list.sort_by_key(|&(room, from, _)| std::cmp::Reverse((room, from)));
            let read = |least: u64, most: usize| -> Vec<(u64, u64, u32)> {
                let mut reader = Reader::new(self.chain.open::<Line, Lines>(), Unit(unit));
                let edges = reader.towards(account, least, most).unwrap();
                edges
                    .into_iter()
                    .map(|(number, edge)| {
                        assert!(edge.to == account && edge.forwarding);
                        let (named, goes_from) = reader.named(number);
                        assert_eq!(goes_from.value, edge.from);
                        assert!(named.unit == Unit(unit));
                        assert!(
                            [named.low.value, named.high.value]
                                == [edge.from.min(account), edge.from.max(account)]
                        );
                        (edge.capacity, edge.from, edge.fee_ppm)
                    })
                    .collect()
            };
            let who = AccountNumber::new(account);
            assert_eq!(read(1, usize::MAX), list, "into {who} in unit {unit}");
            if let Some(&(middle, ..)) = list.get(list.len() / 2) {
                let from_up = |least: u64| -> Vec<(u64, u64, u32)> {
                    list.iter().copied().filter(|l| l.0 >= least).collect()
                };
                for least in [middle, middle + 1, list[0].0, list[0].0 + 1] {
                    assert_eq!(
                        read(least, usize::MAX),
                        from_up(least),
                        "into {who} in unit {unit} from {least} up"
                    );
                }
                assert_eq!(read(1, 1), list[..1], "the first into {who}");
                assert!(read(1, 0).is_empty(), "none asked for into {who}");
            }
        }
        for ((account, unit), mut list) in out_of {
            list.sort();
            let who = AccountNumber::new(account);
            if list.len() > MAX_OWN_READ {
                continue;
            }
            for least in [0, 1, list[list.len() / 2].1, u64::MAX] {
                let with_room: Vec<u64> = list
                    .iter()
                    .filter(|(_, room)| *room >= least)
                    .map(|(to, _)| *to)
                    .collect();
                let mut reader = Reader::new(self.chain.open::<Line, Lines>(), Unit(unit));
                assert_eq!(
                    reader.out_of(account, least, usize::MAX).unwrap(),
                    with_room,
                    "out of {who} in unit {unit} from {least} up"
                );
                assert_eq!(
                    reader.out_of(account, least, 1).unwrap(),
                    with_room[..with_room.len().min(1)]
                );
            }
        }
    }
    /// The ties into `account` in USD as the search reads them: who the
    /// favor would come from, and the room.
    fn ties_into(
        &self,
        account: AccountNumber,
        least: u64,
        most: usize,
    ) -> Vec<(AccountNumber, u64)> {
        use routing::Ties;
        Reader::new(self.chain.open::<Line, Lines>(), USD)
            .towards(account.value, least, most)
            .unwrap()
            .into_iter()
            .map(|(_, edge)| (AccountNumber::new(edge.from), edge.capacity))
            .collect()
    }
}

/// THE TIES INTO AN ACCOUNT ARE READ THE ROOMIEST FIRST, AND NONE BELOW THE
/// AMOUNT. D extends A, B and C good will; the ties into D are those whose
/// other side passes on, in the order of their room, and asked for from an
/// amount up, a tie with less room is not among them. Each thing that
/// changes a tie's room or its passing on moves it at once: a side set, a
/// favor shown, a return recorded. A tie in another unit is in that unit's
/// list only, and each tie is in the list of the account the favor would
/// arrive at, not the other's.
#[test]
fn the_ties_into_an_account_are_read_the_roomiest_first_and_none_below_the_amount() {
    let f = Fixture::new();
    f.line(D, A, 30 * S, 0, true);
    f.line(A, D, 0, 1_000, true);
    f.line(D, B, 50 * S, 0, true);
    f.line(B, D, 0, 2_000, true);
    // C has said nothing toward D (D's own `set_line` and no more): its
    // side passes nothing on, and accepts nothing.
    f.ok(vec![Wrapper::pack_from(D).set_line(
        C,
        USD,
        40 * S,
        ALL,
        0,
        true,
    )]);
    f.rooms_agree();
    assert_eq!(f.ties_into(D, 1, 10), [(B, 50 * S), (A, 30 * S)]);
    assert_eq!(f.ties_into(D, 30 * S, 10), [(B, 50 * S), (A, 30 * S)]);
    assert_eq!(f.ties_into(D, 30 * S + 1, 10), [(B, 50 * S)]);
    assert_eq!(f.ties_into(D, 50 * S, 10), [(B, 50 * S)]);
    assert!(f.ties_into(D, 50 * S + 1, 10).is_empty());
    assert_eq!(f.ties_into(D, 1, 1), [(B, 50 * S)]);
    // Nothing is extended to D, and nothing stands in its favor: there is
    // no room into A, B or C.
    for other in [A, B, C] {
        assert!(f.ties_into(other, 1, 10).is_empty());
    }

    // C sets its side, passing on: it is in the list, by its room.
    f.line(C, D, 0, 0, true);
    f.rooms_agree();
    assert_eq!(
        f.ties_into(D, 1, 10),
        [(B, 50 * S), (C, 40 * S), (A, 30 * S)]
    );

    // A favor of 25 recorded from B to D: so much less room into D from
    // B, and as much room into B from D, though B extends D nothing.
    let q = f.preview(B, D, 25 * S, "room-moves-01", None);
    assert_eq!(q.total, 25 * S);
    f.ok(vec![q.action(B)]);
    f.rooms_agree();
    assert_eq!(
        f.ties_into(D, 1, 10),
        [(C, 40 * S), (A, 30 * S), (B, 25 * S)]
    );
    assert_eq!(f.ties_into(B, 1, 10), [(D, 25 * S)]);

    // D records 10 of it returned.
    f.ok(vec![Wrapper::pack_from(D).settle(
        B,
        USD,
        10 * S,
        refer("room-moves-02"),
    )]);
    f.rooms_agree();
    assert_eq!(
        f.ties_into(D, 1, 10),
        [(C, 40 * S), (B, 35 * S), (A, 30 * S)]
    );
    assert_eq!(f.ties_into(B, 1, 10), [(D, 15 * S)]);

    // Of equal room, the higher account first.
    f.line(D, A, 40 * S, 0, true);
    f.rooms_agree();
    let mut equal = [A, C];
    equal.sort_by_key(|account| std::cmp::Reverse(account.value));
    assert_eq!(
        f.ties_into(D, 1, 10),
        [(equal[0], 40 * S), (equal[1], 40 * S), (B, 35 * S)]
    );

    // A side that stops passing on leaves the list, whatever its room; a
    // limit taken to nothing leaves it too.
    f.line(B, D, 0, 2_000, false);
    f.line(D, C, 0, 0, true);
    f.rooms_agree();
    assert_eq!(f.ties_into(D, 1, 10), [(A, 40 * S)]);

    // A tie of the same two in hours is in the hours' list only.
    f.ok(vec![
        Wrapper::pack_from(D).set_line(B, HOUR, 7 * S, ALL, 0, true),
        Wrapper::pack_from(B).set_line(D, HOUR, 0, ALL, 0, true),
    ]);
    f.rooms_agree();
    assert_eq!(f.ties_into(D, 1, 10), [(A, 40 * S)]);
    {
        use routing::Ties;
        let hours: Vec<(u64, u64)> = Reader::new(f.chain.open::<Line, Lines>(), HOUR)
            .towards(D.value, 1, 10)
            .unwrap()
            .into_iter()
            .map(|(_, edge)| (edge.from, edge.capacity))
            .collect();
        assert_eq!(hours, [(B.value, 7 * S)]);
    }

    // And an invite's tie: the inviter's side passes on, the newcomer's
    // does not until it is set.
    let g = Fixture::with_invite();
    g.ok(vec![g.invite_favor(D, A, INVITED)]);
    g.rooms_agree();
}

/// A QUOTE TO AN ACCOUNT WITH MORE TIES THAN THE SEARCH LISTS. The hub
/// extends 260 accounts good will, and each of them passes on toward it:
/// more than the 256 ties the search lists into one account. A's one tie
/// is with the one of them that has the least room, which the list (the
/// roomiest first) leaves out. The way is found all the same: where a list
/// is full, the payer's own neighbours are looked up by their keys. So is
/// a way that goes on through the hub to somebody beyond it. A favor is
/// recorded over what was found.
///
/// What is NOT found is stated too: somebody whose only way reaches the
/// hub through a tie that is neither listed nor their own.
#[test]
fn a_quote_to_an_account_with_more_ties_than_are_listed_is_found() {
    let f = Fixture::new();
    let hub = account!("hub");
    f.chain.new_account(hub).unwrap();
    let peers: Vec<AccountNumber> = (0..260u16)
        .map(|n| {
            let name = format!(
                "{}{}peer",
                (b'a' + (n % 26) as u8) as char,
                (b'a' + (n / 26) as u8) as char
            );
            let peer = AccountNumber::from_exact(&name).unwrap();
            f.chain.new_account(peer).unwrap();
            peer
        })
        .collect();
    // The one with the least room; it keeps 1% of what it passes on.
    let last = peers[137];
    for some in peers.chunks(20) {
        f.ok(some
            .iter()
            .flat_map(|peer| {
                let room = if *peer == last { 5 * S } else { 10 * S };
                [
                    Wrapper::pack_from(hub).set_line(*peer, USD, room, ALL, 0, true),
                    Wrapper::pack_from(*peer).set_line(hub, USD, 0, ALL, 10_000, true),
                ]
            })
            .collect());
    }
    f.line(last, A, 100 * S, 0, true);
    // B's only tie is with C, and C's with the same one of the 260.
    f.line(C, B, 100 * S, 0, true);
    f.line(last, C, 100 * S, 0, true);
    f.line(C, last, 0, 0, true);
    // D is beyond the hub, which keeps 2% of what it passes on to D.
    f.line(D, hub, 100 * S, 0, true);
    f.line(hub, D, 0, 20_000, true);

    // The list into the hub is full, and the one A is tied to is not in it.
    let listed = f.ties_into(hub, 2 * S, routing::MAX_INTO);
    assert_eq!(listed.len(), routing::MAX_INTO);
    assert!(listed
        .iter()
        .all(|(from, room)| *from != last && *room == 10 * S));
    assert_eq!(f.ties_into(hub, 2 * S, usize::MAX).len(), 260);

    // To the hub: A, the one it is tied to, the hub.
    let q = f.preview(A, hub, 2 * S, "hub-quote-01", None);
    assert_eq!(q.total, 202 * S / 100);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(last, A), 202 * S as i64 / 100);
    assert_eq!(f.in_favor(hub, last), 2 * S as i64);

    // Through the hub to D: what the hub keeps, and then what the one A is
    // tied to keeps of that.
    let q = f.preview(A, D, S, "hub-quote-02", None);
    assert_eq!(q.total, S + S / 50 + (S + S / 50) / 100);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(D, hub), S as i64);
    assert_eq!(f.in_favor(hub, last), 2 * S as i64 + (S + S / 50) as i64);

    // B's way would be B, C, the one of the 260, the hub. That tie into
    // the hub is not listed and is not B's own, so no way is found. (The
    // other 259 have room for any amount this one could carry, so the
    // list is full whenever this tie could matter.)
    f.unavailable(B, hub, USD, S, "hub-quote-03", None);
    f.rooms_agree();
}

// ---- A tie's side is an offer and an acceptance ---------------------------
//
// What one of two extends the other is an OFFER; what the other takes of it
// is the ACCEPTANCE; the smaller of the two is in effect. Anybody may
// extend anybody any amount: it moves nothing and is in nobody's way until
// it is answered. These are of that rule on a chain: what carries and what
// does not, which list a tie is in for each of its two accounts, what
// putting an offer aside says to whom, and that a tie nothing is on is not
// kept.

/// The four lists of an account's ties: a tie is in exactly one of them
/// for each of its two accounts.
const TIE_LISTS: [&str; 4] = ["people", "offers", "offersFromOthers", "putAside"];

impl Fixture {
    /// The tie's row, where there is one.
    fn row_if(&self, a: AccountNumber, b: AccountNumber, unit: Unit) -> Option<Line> {
        self.chain
            .open::<Line, Lines>()
            .get_index_by_pair()
            .get(&pair_key(unit, a, b))
    }
    /// How many ties there are, of anybody's.
    fn ties(&self) -> usize {
        self.chain
            .open::<Line, Lines>()
            .get_index_pk()
            .iter()
            .count()
    }
    /// One of `user`'s lists of ties (`TIE_LISTS`): the peer and the
    /// unit's code of each row, in the list's order.
    fn listed(&self, user: AccountNumber, list: &str) -> Vec<(String, u16)> {
        let nodes = self.field(
            user,
            &format!("{{ {list} {{ nodes {{ peer unit }} }} }}"),
            list,
        )["nodes"]
            .clone();
        nodes
            .as_array()
            .unwrap()
            .iter()
            .map(|node| {
                (
                    node["peer"].as_str().unwrap().to_string(),
                    u16::try_from(node["unit"].as_u64().unwrap()).unwrap(),
                )
            })
            .collect()
    }
    /// The lists of `user` that have its tie with `peer` in `unit`.
    fn lists_with(&self, user: AccountNumber, peer: &str, unit: Unit) -> Vec<&'static str> {
        TIE_LISTS
            .into_iter()
            .filter(|list| {
                self.listed(user, list)
                    .contains(&(peer.to_string(), unit.0))
            })
            .collect()
    }
    /// As `tie` answers `user`: what `user` accepts of what `peer`
    /// extends it, and what `peer` accepts of what `user` extends.
    fn accepts(&self, user: AccountNumber, peer: AccountNumber, unit: Unit) -> (u64, u64) {
        let tie = self.field(
            user,
            &format!(
                "{{ tie(peer: {}, unit: {}) {{ youAccept theyAccept }} }}",
                json!(peer),
                unit.0
            ),
            "tie",
        );
        (
            tie["youAccept"].as_u64().expect("a number"),
            tie["theyAccept"].as_u64().expect("a number"),
        )
    }
    /// As `tie` answers `user`: how much more favor `peer` can show
    /// `user` now, and how much can flow back to `peer`.
    fn can_flow(&self, user: AccountNumber, peer: AccountNumber, unit: Unit) -> (u64, u64) {
        let tie = self.tie(user, peer, unit);
        (
            tie["canFlowToYou"].as_u64().expect("a number"),
            tie["canFlowToThem"].as_u64().expect("a number"),
        )
    }
    /// EVERYTHING `user` CAN ASK, as one value: each of its four lists
    /// with every figure of a tie, its tie with `peer` in `unit`, its
    /// history, its requests, its settings (but for the chain's time), and
    /// what it is told when it asks for a quote to `peer`.
    fn all_it_can_ask(&self, user: AccountNumber, peer: AccountNumber, unit: Unit) -> Value {
        let row = TIE;
        let said = self.query(
            Some(user),
            &format!(
                "{{ people {{ nodes {{ {row} }} }} offers {{ nodes {{ {row} }} }} \
                 offersFromOthers {{ nodes {{ {row} }} }} putAside {{ nodes {{ {row} }} }} \
                 tie(peer: {}, unit: {}) {{ {row} }} history {{ nodes {{ {} }} }} \
                 requests {{ nodes {{ hash }} }} settings {{ requestOnly routingReady }} }}",
                json!(peer),
                unit.0,
                crate::answers::ENTRY,
            ),
        );
        assert!(said.get("errors").is_none(), "{said}");
        // (A quote that is given is sealed anew each time; one that is
        // refused says the same words each time.)
        let quote = self.preview_result(user, peer, unit, 1, "all-it-can-ask", None);
        json!([said, quote["errors"], quote["data"]["quote"].is_null()])
    }
}

fn dan(unit: Unit) -> (String, u16) {
    ("dan".to_string(), unit.0)
}

/// AN OFFER NOBODY ACCEPTED CARRIES NOTHING, EITHER WAY. D extends B a
/// large limit and B does not answer. No quote finds a way over it, for
/// B's own favor or for anything the other way; a way over it sealed with
/// the service's own key is refused where it is applied; and nothing
/// changed. Once B accepts, the same way (at the tie's new revision) is
/// good: the acceptance was what was missing.
#[test]
fn an_offer_nobody_accepted_carries_nothing_either_way() {
    let f = Fixture::new();
    // A tie in effect, which B has a quote over (to seal another way from).
    f.line(A, B, 100 * S, 0, true);
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        1000 * S,
        ALL,
        0,
        true,
    )]);
    f.rooms_agree();
    let row = f.row(B, D, USD);
    assert_eq!((accept_of(&row, B), accept_of(&row, D)), (0, ALL));
    assert_eq!(f.accepts(B, D, USD), (0, ALL));
    assert_eq!(f.accepts(D, B, USD), (ALL, 0));
    assert_eq!(f.tie(B, D, USD)["theyExtend"], 1000 * S);
    assert_eq!(f.can_flow(B, D, USD), (0, 0));
    assert_eq!(f.can_flow(D, B, USD), (0, 0));
    // No quote: not for the least there is, not for all of it, and not
    // the other way.
    for amount in [1, S, 1000 * S] {
        f.unavailable(B, D, USD, amount, "no-accept-0001", None);
    }
    f.unavailable(D, B, USD, 1, "no-accept-0002", None);
    // The way sealed by hand, with the service's own key: B to D over
    // the tie. `pay` reads the room for itself, and refuses.
    let direct = f.preview(B, A, S, "no-accept-0003", None);
    let mut context = Envelope::parse(&direct.encoded_route).unwrap().context;
    context.payee = D.value;
    let sealed = |f: &Fixture| {
        let line = f.row(B, D, USD);
        Preview {
            payee: D,
            encoded_route: Envelope::seal(
                &[42; 32],
                context.clone(),
                &[(
                    B.value,
                    Hop {
                        line: line.id,
                        amount: S,
                        revision: line.revision,
                        end: true,
                    },
                )],
                &[31; crypto::RANDOM],
            )
            .unwrap(),
            ..direct.clone()
        }
    };
    f.reject(vec![sealed(&f).action(B)], INVALID);
    assert_eq!(f.row(B, D, USD).balance, 0);
    // B accepts it, and the same way is good.
    f.ok(vec![
        Wrapper::pack_from(B).set_line(D, USD, 0, ALL, 0, false)
    ]);
    f.ok(vec![sealed(&f).action(B)]);
    assert_eq!(f.in_favor(D, B), S as i64);
    f.rooms_agree();
}

/// ACCEPTING A PART OF AN OFFER MAKES EXACTLY THAT PART THE ROOM, in each
/// direction by itself, with nothing standing and with something. D
/// extends B 100 and B accepts 30 of it: 30 can be shown to B and no more,
/// and nothing the other way. With 20 standing, 10 more and the 20 back.
/// The other direction is an offer and an acceptance of its own (B extends
/// D 40, D accepts 15). What the row keeps of its room for the search
/// follows (`rooms_agree`, and the ties into each as the search reads
/// them). Accepting more than is extended adds nothing.
#[test]
fn accepting_a_part_of_an_offer_makes_exactly_that_part_the_room() {
    let f = Fixture::new();
    // (Both pass on, so that the tie is among the ties into each by its room.)
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        100 * S,
        ALL,
        0,
        true,
    )]);
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        0,
        30 * S,
        0,
        true,
    )]);
    f.rooms_agree();
    assert_eq!(f.accepts(B, D, USD), (30 * S, ALL));
    assert_eq!(f.accepts(D, B, USD), (ALL, 30 * S));
    assert_eq!(f.can_flow(B, D, USD), (30 * S, 0));
    assert_eq!(f.can_flow(D, B, USD), (0, 30 * S));
    assert_eq!(f.ties_into(D, 1, 10), [(B, 30 * S)]);
    assert!(f.ties_into(B, 1, 10).is_empty());
    f.unavailable(B, D, USD, 30 * S + 1, "part-0001", None);
    f.unavailable(D, B, USD, 1, "part-0002", None);

    // With 20 standing in D's favor: 10 more, and the 20 back.
    let q = f.preview(B, D, 20 * S, "part-0003", None);
    f.ok(vec![q.action(B)]);
    f.rooms_agree();
    assert_eq!(f.can_flow(B, D, USD), (10 * S, 20 * S));
    assert_eq!(f.can_flow(D, B, USD), (20 * S, 10 * S));
    assert_eq!(f.ties_into(D, 1, 10), [(B, 10 * S)]);
    assert_eq!(f.ties_into(B, 1, 10), [(D, 20 * S)]);
    f.unavailable(B, D, USD, 10 * S + 1, "part-0004", None);
    f.unavailable(D, B, USD, 20 * S + 1, "part-0005", None);
    f.preview(B, D, 10 * S, "part-0006", None);

    // The other direction: B extends D 40. D has taken whatever B extends,
    // so all of it is in effect, with the 20 that stand.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        40 * S,
        30 * S,
        0,
        true,
    )]);
    assert_eq!(f.can_flow(D, B, USD), (60 * S, 10 * S));
    // D accepts 15 of it: 15 and the 20 that stand.
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        100 * S,
        15 * S,
        0,
        true,
    )]);
    f.rooms_agree();
    assert_eq!(f.accepts(D, B, USD), (15 * S, 30 * S));
    assert_eq!(f.can_flow(D, B, USD), (35 * S, 10 * S));
    assert_eq!(f.can_flow(B, D, USD), (10 * S, 35 * S));
    assert_eq!(f.ties_into(B, 1, 10), [(D, 35 * S)]);
    f.unavailable(D, B, USD, 35 * S + 1, "part-0007", None);
    let q = f.preview(D, B, 35 * S, "part-0008", None);
    f.ok(vec![q.action(D)]);
    assert_eq!(f.in_favor(B, D), 15 * S as i64);
    f.rooms_agree();
    f.unavailable(D, B, USD, 1, "part-0009", None);

    // Accepting more than is extended adds nothing: what is extended decides.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        40 * S,
        ALL,
        0,
        true,
    )]);
    assert_eq!(f.can_flow(B, D, USD), (115 * S, 0));
    f.unavailable(B, D, USD, 115 * S + 1, "part-0010", None);
    f.rooms_agree();
}

/// LOWERING WHAT IS ACCEPTED BELOW WHAT STANDS STOPS MORE AND KEEPS WHAT
/// STANDS. 20 stand in D's favor when B lowers what it accepts of D's
/// good will to 5. Nothing more can be shown to B; the 20 stay, and can
/// be returned by a favor the other way or recorded as returned. Once
/// less than 5 stand, the difference can be shown again and no more. The
/// same where the one who extends lowers its offer.
#[test]
fn lowering_an_acceptance_below_what_stands_stops_more_and_keeps_what_stands() {
    let f = Fixture::new();
    f.line(D, B, 100 * S, 0, true);
    let q = f.preview(B, D, 20 * S, "lower-0001", None);
    f.ok(vec![q.action(B)]);
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        0,
        5 * S,
        0,
        false,
    )]);
    f.rooms_agree();
    assert_eq!(f.in_favor(D, B), 20 * S as i64);
    assert_eq!(f.can_flow(B, D, USD), (0, 20 * S));
    f.unavailable(B, D, USD, 1, "lower-0002", None);
    // Six of it return by a favor the other way: 14 stand, still above 5.
    let q = f.preview(D, B, 6 * S, "lower-0003", None);
    f.ok(vec![q.action(D)]);
    assert_eq!(f.in_favor(D, B), 14 * S as i64);
    f.unavailable(B, D, USD, 1, "lower-0004", None);
    // D records ten more returned: 4 stand, and 1 is under the 5 again.
    f.ok(vec![Wrapper::pack_from(D).settle(
        B,
        USD,
        10 * S,
        refer("lower-0005"),
    )]);
    f.rooms_agree();
    assert_eq!(f.in_favor(D, B), 4 * S as i64);
    assert_eq!(f.can_flow(B, D, USD), (S, 4 * S));
    f.unavailable(B, D, USD, S + 1, "lower-0006", None);
    let q = f.preview(B, D, S, "lower-0007", None);
    f.ok(vec![q.action(B)]);
    f.rooms_agree();
    // The one who extends lowers its offer under what stands: the same.
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        2 * S,
        ALL,
        0,
        true,
    )]);
    f.rooms_agree();
    assert_eq!(f.in_favor(D, B), 5 * S as i64);
    assert_eq!(f.can_flow(B, D, USD), (0, 5 * S));
    f.unavailable(B, D, USD, 1, "lower-0008", None);
}

/// A QUOTE MADE BEFORE WHAT IS ACCEPTED CHANGED IS REFUSED: it is of the
/// tie as it was. Where there is room for the favor still, and where
/// there is not.
#[test]
fn a_quote_made_before_an_acceptance_was_lowered_is_refused() {
    let f = Fixture::new();
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        100 * S,
        ALL,
        0,
        true,
    )]);
    let accepts = |amount: u64| Wrapper::pack_from(B).set_line(D, USD, 0, amount, 0, false);
    f.ok(vec![accepts(50 * S)]);
    // Lowered to 40: there is room for the 5 still, and the quote is of
    // the tie before.
    let q = f.preview(B, D, 5 * S, "lowered-0001", None);
    f.ok(vec![accepts(40 * S)]);
    f.reject(vec![q.action(B)], INVALID);
    // Lowered under the favor's size.
    let q = f.preview(B, D, 30 * S, "lowered-0002", None);
    f.ok(vec![accepts(10 * S)]);
    f.reject(vec![q.action(B)], INVALID);
    f.unavailable(B, D, USD, 30 * S, "lowered-0003", None);
    // A quote of the tie as it is now is good.
    let q = f.preview(B, D, 10 * S, "lowered-0004", None);
    f.ok(vec![q.action(B)]);
    assert_eq!(f.in_favor(D, B), 10 * S as i64);
}

/// AN OFFER IS AMONG THE OFFERER'S PEOPLE, AND IN EXACTLY ONE LIST OF THE
/// OTHER'S, which is not its people. D, whom B has no tie with, extends B
/// good will: the tie is D's own, and for B it is among what anybody else
/// extended. B's people are who they were. `tie` answers each of the two
/// whatever the list. Once B accepts, it is among B's people and in no
/// other list.
#[test]
fn an_offer_is_among_the_offerers_people_and_in_exactly_one_list_of_the_others() {
    let f = Fixture::new();
    f.network();
    let people = |f: &Fixture, user: AccountNumber| {
        let mut people = f.listed(user, "people");
        people.sort();
        people
    };
    let before = people(&f, B);
    assert_eq!(
        before,
        [("alice".to_string(), USD.0), ("carol".to_string(), USD.0)]
    );
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        50 * S,
        ALL,
        0,
        true,
    )]);
    f.rooms_agree();
    let row = f.row(B, D, USD);
    assert_eq!(
        (class_of(&row, D), class_of(&row, B)),
        (class::OWN, class::OFFERED_BY_OTHERS)
    );
    assert_eq!(f.lists_with(D, "bob", USD), ["people"]);
    assert_eq!(f.lists_with(B, "dan", USD), ["offersFromOthers"]);
    assert_eq!(people(&f, B), before);
    assert_eq!(f.listed(B, "offersFromOthers"), [dan(USD)]);
    assert!(f.listed(B, "offers").is_empty() && f.listed(B, "putAside").is_empty());
    // `tie` answers whatever the list.
    let tie = f.tie(B, D, USD);
    assert_eq!(
        (&tie["peer"], &tie["theyExtend"], &tie["youExtend"]),
        (&json!("dan"), &json!(50 * S), &json!(0))
    );
    assert_eq!(f.accepts(B, D, USD), (0, ALL));
    assert_eq!(f.can_flow(B, D, USD), (0, 0));
    // B accepts 20 of it: its own tie now, and in no other list.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        0,
        20 * S,
        0,
        false,
    )]);
    f.rooms_agree();
    assert_eq!(f.lists_with(B, "dan", USD), ["people"]);
    assert_eq!(f.lists_with(D, "bob", USD), ["people"]);
    assert_eq!(f.can_flow(B, D, USD), (20 * S, 0));
}

/// WHAT SOMEBODY THE ACCOUNT HAS A TIE OF ITS OWN WITH EXTENDS IS AMONG ITS
/// OFFERS; WHAT ANYBODY ELSE EXTENDS IS LISTED APART. D extends B good
/// will in three units, and B has no tie with D: all three are among what
/// anybody else extended. B makes a tie of its own with D in a fourth
/// unit: all three are B's offers, in every unit. That tie gone, they are
/// anybody's again. Accepting one of them makes it B's own and the others
/// its offers; and what is put aside is no tie of B's own.
#[test]
fn an_offer_is_listed_by_whether_the_account_has_a_tie_of_its_own_with_the_offerer() {
    let f = Fixture::new();
    let eur = favor_core::EUR;
    for unit in [HOUR, USD, BTC] {
        f.ok(vec![Wrapper::pack_from(D).set_line(
            B,
            unit,
            50 * S,
            ALL,
            0,
            true,
        )]);
    }
    // (The lists are in the order of the unit's code.)
    let all = [dan(USD), dan(BTC), dan(HOUR)];
    let nothing_in = |f: &Fixture, lists: &[&str]| {
        for list in lists {
            assert!(f.listed(B, list).is_empty(), "{list}");
        }
    };
    assert_eq!(f.listed(B, "offersFromOthers"), all);
    nothing_in(&f, &["people", "offers", "putAside"]);

    // B extends D one step of EUR: a tie of B's own with D.
    f.ok(vec![Wrapper::pack_from(B).set_line(D, eur, 1, 0, 0, false)]);
    f.rooms_agree();
    assert_eq!(f.listed(B, "people"), [dan(eur)]);
    assert_eq!(f.listed(B, "offers"), all);
    nothing_in(&f, &["offersFromOthers", "putAside"]);
    // (And to D, who has ties of its own with B, B's is the offer of
    // somebody it has a tie with at once.)
    assert_eq!(f.lists_with(D, "bob", eur), ["offers"]);

    // B extends nothing on it any more: nothing is on it, the row is
    // deleted, and B has no tie of its own with D.
    f.ok(vec![Wrapper::pack_from(B).set_line(D, eur, 0, 0, 0, false)]);
    f.rooms_agree();
    assert!(f.row_if(B, D, eur).is_none());
    assert_eq!(f.listed(B, "offersFromOthers"), all);
    nothing_in(&f, &["people", "offers", "putAside"]);

    // B accepts the one in USD: its own, and the other two its offers.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        0,
        10 * S,
        0,
        false,
    )]);
    f.rooms_agree();
    assert_eq!(f.listed(B, "people"), [dan(USD)]);
    assert_eq!(f.listed(B, "offers"), [dan(BTC), dan(HOUR)]);
    nothing_in(&f, &["offersFromOthers", "putAside"]);

    // B puts it aside: what is put aside is no tie of B's own.
    f.ok(vec![Wrapper::pack_from(B).set_aside(D, USD)]);
    f.rooms_agree();
    assert_eq!(f.listed(B, "putAside"), [dan(USD)]);
    assert_eq!(f.listed(B, "offersFromOthers"), [dan(BTC), dan(HOUR)]);
    nothing_in(&f, &["people", "offers"]);
    // D's people are the three, all along.
    assert_eq!(
        f.listed(D, "people"),
        [
            ("bob".to_string(), USD.0),
            ("bob".to_string(), BTC.0),
            ("bob".to_string(), HOUR.0)
        ]
    );
}

/// PUTTING AN OFFER ASIDE TELLS THE OFFERER NOTHING, AND OUTLASTS A RAISED
/// OFFER. D extends B good will and B puts it aside: everything D can ask
/// (its four lists with every figure, the tie, its history, its requests,
/// its settings, a quote) answers what it answered before. For B the tie
/// is in the list of what it put aside and in no other; nothing moves
/// over it. D raises its offer: it stays aside, and B reads the new
/// figure there. B takes it up again with `set_line`. A tie is put aside
/// only where the one who does extends nothing on it and nothing stands.
#[test]
fn putting_an_offer_aside_tells_the_offerer_nothing_and_outlasts_a_raised_offer() {
    let f = Fixture::new();
    f.network();
    // (So that D has a tie of its own and a history.)
    f.line(D, A, 100 * S, 0, true);
    let q = f.preview(A, D, S, "aside-0001", None);
    f.ok(vec![q.action(A)]);
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        50 * S,
        ALL,
        0,
        true,
    )]);
    assert_eq!(f.lists_with(B, "dan", USD), ["offersFromOthers"]);

    // What cannot be put aside: no tie; one the sender extends good will
    // on; one something stands on; one with oneself; in no unit.
    f.reject(vec![Wrapper::pack_from(B).set_aside(D, HOUR)], NO_TIE);
    f.reject(vec![Wrapper::pack_from(D).set_aside(B, USD)], NOT_ASIDE);
    f.reject(vec![Wrapper::pack_from(A).set_aside(D, USD)], NOT_ASIDE);
    f.reject(
        vec![Wrapper::pack_from(B).set_aside(B, USD)],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![Wrapper::pack_from(B).set_aside(D, NO_UNIT)],
        favor_core::UNKNOWN,
    );

    let before = f.all_it_can_ask(D, B, USD);
    let revision = f.row(B, D, USD).revision;
    f.ok(vec![Wrapper::pack_from(B).set_aside(D, USD)]);
    f.rooms_agree();
    let after = f.all_it_can_ask(D, B, USD);
    assert!(
        before == after,
        "the offerer is told something by it:\n{before}\n{after}"
    );
    let row = f.row(B, D, USD);
    assert_eq!(
        (class_of(&row, B), class_of(&row, D), accept_of(&row, B)),
        (class::ASIDE, class::OWN, 0)
    );
    // (It ends the quotes that used the tie, as every change of a side does.)
    assert_eq!(row.revision, revision + 1);
    assert_eq!(f.lists_with(B, "dan", USD), ["putAside"]);
    assert_eq!(f.lists_with(D, "bob", USD), ["people"]);
    f.unavailable(B, D, USD, 1, "aside-0002", None);

    // D raises its offer: aside still, with the new figure.
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        USD,
        80 * S,
        ALL,
        0,
        true,
    )]);
    f.rooms_agree();
    assert_eq!(f.lists_with(B, "dan", USD), ["putAside"]);
    assert_eq!(f.tie(B, D, USD)["theyExtend"], 80 * S);
    f.unavailable(B, D, USD, 1, "aside-0003", None);
    // (Putting aside is of one tie: what D extends in another unit is a
    // new offer.)
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        HOUR,
        3 * S,
        ALL,
        0,
        true,
    )]);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offersFromOthers"]);

    // B takes it up again, with its own `set_line`.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        0,
        10 * S,
        0,
        false,
    )]);
    f.rooms_agree();
    assert_eq!(f.lists_with(B, "dan", USD), ["people"]);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offers"]);
    assert_eq!(f.can_flow(B, D, USD), (10 * S, 0));
    // A tie B set its side of is put aside the same way: D reads that
    // nothing of what it extends is accepted, as of any offer.
    f.ok(vec![Wrapper::pack_from(B).set_aside(D, USD)]);
    f.rooms_agree();
    assert_eq!(f.accepts(D, B, USD), (ALL, 0));
    assert_eq!(f.lists_with(B, "dan", USD), ["putAside"]);
    assert_eq!(f.can_flow(B, D, USD), (0, 0));
}

/// A TIE NOTHING IS ON IS NOT KEPT, whatever either side accepted, kept,
/// passed on or put aside. Neither extends anything and nothing stands:
/// the row is deleted, or not made. After `set_line` (an acceptance with
/// no offer; an offer withdrawn, answered or not), after `set_aside` (the
/// row of what was put aside goes with the offer; that it was put aside
/// is kept beside it), after `settle` and after `pay` (the last of what stood is
/// returned on a tie nobody extends anything on any more). And where the
/// row that goes was an account's own tie with the other, what the other
/// extends it elsewhere is listed as anybody's again.
#[test]
fn a_tie_nothing_is_on_is_deleted_whatever_was_set_on_it() {
    let f = Fixture::new();
    let offers = |amount: u64| Wrapper::pack_from(D).set_line(B, USD, amount, ALL, 0, true);
    let takes = || Wrapper::pack_from(B).set_line(D, USD, 0, ALL, 5_000, true);
    // An acceptance with no offer is not kept: no row is made.
    f.ok(vec![takes()]);
    assert_eq!(f.ties(), 0);
    assert!(f.tie(B, D, USD).is_null());
    // `set_line`: an offer withdrawn, not answered and answered.
    f.ok(vec![offers(50 * S)]);
    assert_eq!(f.ties(), 1);
    f.ok(vec![offers(0)]);
    assert_eq!(f.ties(), 0);
    f.ok(vec![offers(50 * S)]);
    f.ok(vec![takes()]);
    assert_eq!(f.lists_with(B, "dan", USD), ["people"]);
    f.ok(vec![offers(0)]);
    assert_eq!(f.ties(), 0);
    assert!(f.listed(B, "people").is_empty() && f.listed(D, "people").is_empty());

    // `set_aside`: the row is kept while the offer stands, and goes with
    // it. Offered again, the new row is put aside still (the test after
    // this one), until B takes it up, as it does below.
    f.ok(vec![offers(50 * S)]);
    f.ok(vec![Wrapper::pack_from(B).set_aside(D, USD)]);
    assert_eq!(f.ties(), 1);
    f.rooms_agree();
    f.ok(vec![offers(0)]);
    assert_eq!(f.ties(), 0);
    f.reject(vec![Wrapper::pack_from(B).set_aside(D, USD)], NO_TIE);
    f.ok(vec![offers(50 * S)]);
    assert_eq!(f.lists_with(B, "dan", USD), ["putAside"]);

    // `settle`: 10 stand in D's favor on a tie D then extends nothing on.
    // The row is kept for what stands, and deleted when the last of it is
    // recorded as returned.
    f.ok(vec![takes()]);
    // (An offer of D's in hours, which B does not answer: B's offer while
    // B has its own tie with D.)
    f.ok(vec![Wrapper::pack_from(D).set_line(
        B,
        HOUR,
        3 * S,
        ALL,
        0,
        true,
    )]);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offers"]);
    let q = f.preview(B, D, 10 * S, "empty-0001", None);
    f.ok(vec![q.action(B)]);
    f.ok(vec![offers(0)]);
    assert_eq!(f.ties(), 2, "what stands is kept, whatever is extended");
    f.ok(vec![Wrapper::pack_from(D).settle(
        B,
        USD,
        4 * S,
        refer("empty-0002"),
    )]);
    assert_eq!(f.ties(), 2);
    f.rooms_agree();
    f.ok(vec![Wrapper::pack_from(D).settle(
        B,
        USD,
        6 * S,
        refer("empty-0003"),
    )]);
    assert!(f.row_if(B, D, USD).is_none());
    assert_eq!(f.ties(), 1);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offersFromOthers"]);
    f.rooms_agree();

    // `pay`: the same, where the last of it returns by a favor the other way.
    f.ok(vec![offers(50 * S)]);
    f.ok(vec![takes()]);
    let q = f.preview(B, D, 10 * S, "empty-0004", None);
    f.ok(vec![q.action(B)]);
    f.ok(vec![offers(0)]);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offers"]);
    let q = f.preview(D, B, 10 * S, "empty-0005", None);
    f.ok(vec![q.action(D)]);
    assert!(f.row_if(B, D, USD).is_none());
    assert_eq!(f.ties(), 1);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offersFromOthers"]);
    f.rooms_agree();
    // What was recorded stays recorded: the favors, the returns.
    assert_eq!(
        f.told(B),
        [
            (SHOWN_TO_YOU, "dan".to_string(), 10 * S),
            (RETURNED, "dan".to_string(), 4 * S),
            (RETURNED, "dan".to_string(), 6 * S),
            (SHOWN_TO_YOU, "dan".to_string(), 10 * S),
            (SHOWN_BY_YOU, "dan".to_string(), 10 * S),
        ]
    );
}

/// WHAT WAS PUT ASIDE STAYS ASIDE WHERE THE ONE WHO EXTENDS IT ENDS IT AND
/// EXTENDS IT AGAIN. The tie's row goes when nothing is on it, and what
/// B put aside is kept in a row of B's own (`Asides`), so the new row is
/// put aside for B from the start: in the list of what B put aside and in
/// no other, however often it is ended and extended, and whatever the
/// amount. The one who extends it is answered what it was answered of good
/// will nobody had answered. It is of one tie (another unit is another),
/// and B's own `set_line` for the tie takes it up: after that, what is
/// extended again is an offer again. The same for somebody B has a tie of
/// its own with, whose offers are shown unasked.
#[test]
fn what_was_put_aside_stays_aside_when_it_is_ended_and_extended_again() {
    let f = Fixture::new();
    f.network();
    let put_aside = |f: &Fixture| -> Vec<(AccountNumber, AccountNumber, Unit)> {
        f.chain
            .open::<Aside, Asides>()
            .get_index_pk()
            .iter()
            .map(|row| (row.owner, row.peer, row.unit))
            .collect()
    };
    // Somebody B has no tie with: D.
    let offers =
        |unit: Unit, amount: u64| Wrapper::pack_from(D).set_line(B, unit, amount, ALL, 0, true);
    f.ok(vec![offers(USD, 50 * S)]);
    assert_eq!(f.lists_with(B, "dan", USD), ["offersFromOthers"]);
    // (All D can ask, of good will nobody has answered.)
    let unanswered = f.all_it_can_ask(D, B, USD);
    assert!(put_aside(&f).is_empty());
    f.ok(vec![Wrapper::pack_from(B).set_aside(D, USD)]);
    assert_eq!(put_aside(&f), [(B, D, USD)]);
    // D ends it: the tie's row goes, and it is in no list of B's.
    f.ok(vec![offers(USD, 0)]);
    assert!(f.row_if(B, D, USD).is_none());
    assert!(f.lists_with(B, "dan", USD).is_empty());
    assert!(f.tie(D, B, USD).is_null());
    // D extends it again: put aside still, and D cannot tell.
    f.ok(vec![offers(USD, 50 * S)]);
    f.rooms_agree();
    assert_eq!(f.lists_with(B, "dan", USD), ["putAside"]);
    assert_eq!(class_of(&f.row(B, D, USD), B), class::ASIDE);
    let again = f.all_it_can_ask(D, B, USD);
    assert!(
        unanswered == again,
        "the one who extends it is told something:\n{unanswered}\n{again}"
    );
    // Ended and extended once more, ten times as much: aside still, and
    // nothing of it is in effect.
    f.ok(vec![offers(USD, 0)]);
    f.ok(vec![offers(USD, 500 * S)]);
    assert_eq!(f.lists_with(B, "dan", USD), ["putAside"]);
    f.unavailable(B, D, USD, 1, "stays-aside-01", None);
    // It is of one tie: what D extends in hours is an offer.
    f.ok(vec![offers(HOUR, 3 * S)]);
    assert_eq!(f.lists_with(B, "dan", HOUR), ["offersFromOthers"]);
    assert_eq!(put_aside(&f), [(B, D, USD)]);

    // B takes it up with its own `set_line`: its own tie, and no longer
    // put aside. What D ends and extends again after that is an offer.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        D,
        USD,
        0,
        10 * S,
        0,
        false,
    )]);
    assert_eq!(f.lists_with(B, "dan", USD), ["people"]);
    assert!(put_aside(&f).is_empty());
    f.ok(vec![offers(USD, 0), offers(HOUR, 0)]);
    assert!(f.row_if(B, D, USD).is_none() && f.row_if(B, D, HOUR).is_none());
    f.ok(vec![offers(USD, 50 * S)]);
    assert_eq!(f.lists_with(B, "dan", USD), ["offersFromOthers"]);

    // Somebody B has a tie of its own with: C extends B hours, which is
    // among B's offers, shown unasked. Put aside, it does not come back
    // there, at the same amount or at more.
    let hours = |amount: u64| Wrapper::pack_from(C).set_line(B, HOUR, amount, ALL, 0, true);
    f.ok(vec![hours(5 * S)]);
    assert_eq!(f.lists_with(B, "carol", HOUR), ["offers"]);
    f.ok(vec![Wrapper::pack_from(B).set_aside(C, HOUR)]);
    for amount in [5 * S, 6 * S] {
        f.ok(vec![hours(0)]);
        assert!(f.lists_with(B, "carol", HOUR).is_empty());
        f.ok(vec![hours(amount)]);
        assert_eq!(f.lists_with(B, "carol", HOUR), ["putAside"]);
    }
    // (B's tie with C in USD is where it was.)
    assert_eq!(f.lists_with(B, "carol", USD), ["people"]);
    f.rooms_agree();
    // Taken up while nothing is extended: no row is made, and it is no
    // longer put aside.
    f.ok(vec![hours(0)]);
    f.ok(vec![Wrapper::pack_from(B).set_line(C, HOUR, 0, 0, 0, false)]);
    assert!(f.row_if(B, C, HOUR).is_none());
    assert!(put_aside(&f).is_empty());
    f.ok(vec![hours(5 * S)]);
    assert_eq!(f.lists_with(B, "carol", HOUR), ["offers"]);
    f.rooms_agree();
}

/// AN INVITE'S TIE IS ACCEPTED BY TAKING THE INVITE. The newcomer accepts
/// what the inviter extends it, all of it, and the tie is the own tie of
/// both: among the people of each, in no list of offers. As the favor is
/// returned, as much can be shown again with no word of the newcomer's;
/// what the inviter extends beyond the invite is an offer like any other.
#[test]
fn an_invites_tie_is_accepted_by_taking_the_invite() {
    let f = Fixture::with_invite();
    f.ok(vec![f.invite_favor(D, A, INVITED)]);
    f.rooms_agree();
    let row = f.row(A, D, PSI);
    assert_eq!((accept_of(&row, D), accept_of(&row, A)), (INVITED, 0));
    assert_eq!(
        (class_of(&row, D), class_of(&row, A)),
        (class::OWN, class::OWN)
    );
    assert_eq!(f.accepts(D, A, PSI), (INVITED, 0));
    assert_eq!(f.accepts(A, D, PSI), (0, INVITED));
    assert_eq!(f.lists_with(D, "alice", PSI), ["people"]);
    assert_eq!(f.lists_with(A, "dan", PSI), ["people"]);
    // All of it is drawn. A records 50 of it returned: 50 can be shown
    // again, with no word of D's, and no more.
    f.unavailable(D, A, PSI, 1, "taken-0001", None);
    f.ok(vec![Wrapper::pack_from(A).settle(
        D,
        PSI,
        50 * S,
        refer("taken-0002"),
    )]);
    f.unavailable(D, A, PSI, 50 * S + 1, "taken-0003", None);
    let q = f.preview_psi(D, A, 50 * S, "taken-0004");
    f.ok(vec![q.action(D)]);
    assert_eq!(f.in_favor_of(A, D), INVITED as i64);
    // What the inviter extends beyond the invite is an offer.
    f.ok(vec![Wrapper::pack_from(A).set_line(
        D,
        PSI,
        3 * INVITED,
        ALL,
        0,
        true,
    )]);
    f.unavailable(D, A, PSI, 1, "taken-0005", None);
    assert_eq!(f.accepts(D, A, PSI), (INVITED, ALL));
    assert_eq!(f.tie(D, A, PSI)["theyExtend"], 3 * INVITED);
    f.rooms_agree();
}

/// THE LISTS OF WHAT WAS EXTENDED TO AN ACCOUNT ANSWER THAT ACCOUNT ONLY.
/// A has an offer of somebody it has a tie with, two of somebody else and
/// one it put aside. Each list answers A, a page at a time; nobody signed
/// in is refused; no argument names an account; and each of the others
/// reads its own lists, with nothing of A's in them.
#[test]
fn the_lists_of_what_was_extended_answer_the_signed_in_account_only() {
    let f = Fixture::new();
    f.network();
    f.ok(vec![
        Wrapper::pack_from(B).set_line(A, HOUR, 5 * S, ALL, 0, true),
        Wrapper::pack_from(D).set_line(A, USD, 7 * S, ALL, 0, true),
        Wrapper::pack_from(D).set_line(A, BTC, 8 * S, ALL, 0, true),
        Wrapper::pack_from(C).set_line(A, USD, 9 * S, ALL, 0, true),
        Wrapper::pack_from(A).set_aside(C, USD),
    ]);
    f.rooms_agree();
    let lists = ["offers", "offersFromOthers", "putAside"];
    assert_eq!(f.listed(A, "offers"), [("bob".to_string(), HOUR.0)]);
    assert_eq!(f.listed(A, "offersFromOthers"), [dan(USD), dan(BTC)]);
    assert_eq!(f.listed(A, "putAside"), [("carol".to_string(), USD.0)]);
    assert_eq!(f.listed(A, "people"), [("bob".to_string(), USD.0)]);
    // A page at a time, as the people are.
    let page = f.field(
        A,
        "{ offersFromOthers(first: 1) { nodes { peer unit } pageInfo { hasNextPage endCursor } } }",
        "offersFromOthers",
    );
    assert_eq!(page["nodes"], json!([{"peer": "dan", "unit": USD.0}]));
    assert_eq!(page["pageInfo"]["hasNextPage"], true);
    let rest = f.field(
        A,
        &format!(
            "{{ offersFromOthers(first: 5, after: {}) {{ nodes {{ peer unit }} pageInfo {{ hasNextPage }} }} }}",
            page["pageInfo"]["endCursor"]
        ),
        "offersFromOthers",
    );
    assert_eq!(rest["nodes"], json!([{"peer": "dan", "unit": BTC.0}]));
    assert_eq!(rest["pageInfo"]["hasNextPage"], false);
    let last = f.field(
        A,
        "{ offersFromOthers(last: 1) { nodes { peer unit } pageInfo { hasPreviousPage } } }",
        "offersFromOthers",
    );
    assert_eq!(last["nodes"], json!([{"peer": "dan", "unit": BTC.0}]));
    assert_eq!(last["pageInfo"]["hasPreviousPage"], true);

    for list in lists {
        // Nobody signed in.
        let r = f.query(None, &format!("{{ {list} {{ nodes {{ peer }} }} }}"));
        assert_eq!(r["errors"][0]["message"], SIGN_IN, "{r}");
        assert!(r["data"][list].is_null(), "{r}");
        // No argument names an account to answer about.
        let r = f.query(
            Some(D),
            &format!("{{ {list}(user: \"alice\") {{ nodes {{ peer }} }} }}"),
        );
        assert!(r.get("errors").is_some() && r.get("data").is_none(), "{r}");
        // Each of the others: what it extended A is among its own
        // people, and nothing of A's is in its lists.
        for other in [B, C, D] {
            assert!(f.listed(other, list).is_empty(), "{other} {list}");
        }
    }
    assert_eq!(
        f.listed(D, "people"),
        [("alice".to_string(), USD.0), ("alice".to_string(), BTC.0)]
    );
}
