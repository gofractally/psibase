//! Fresh-chain contract tests. No running node, UI, plugins, or demo identities.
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
    symbol: String,
    amount: String,
    total: String,
    fee: String,
    reference: String,
    encoded_route: String,
}
impl Preview {
    fn action(&self, payer: AccountNumber) -> Action {
        Wrapper::pack_from(payer).pay(
            self.payee,
            self.symbol.clone(),
            self.amount.clone(),
            self.total.clone(),
            self.encoded_route.clone(),
            self.reference.clone(),
            "private coffee note".into(),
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
                .rotate_key(vec![42; 32].into())
                .get()
                .unwrap();
        }
        Self { chain }
    }
    fn line(
        &self,
        who: AccountNumber,
        peer: AccountNumber,
        amount: &str,
        fee: u32,
        forwarding: bool,
    ) {
        Wrapper::push_from(&self.chain, who)
            .set_line(peer, "USD".into(), amount.into(), fee, forwarding)
            .get()
            .unwrap();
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
        symbol: &str,
        amount: &str,
        reference: &str,
        secret: Option<&str>,
    ) -> Value {
        let secret = secret
            .map(|s| format!(",requestSecret:{}", json!(s)))
            .unwrap_or_default();
        self.query(Some(payer), &format!("{{quote(payee:{},symbol:{},amount:{},reference:{}{}){{payee symbol amount total fee reference encodedRoute}}}}", json!(payee), json!(symbol), json!(amount), json!(reference), secret))
    }
    fn preview(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        amount: &str,
        reference: &str,
        secret: Option<&str>,
    ) -> Preview {
        let result = self.preview_result(payer, payee, "USD", amount, reference, secret);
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
    fn row(&self, a: AccountNumber, b: AccountNumber, symbol: &str) -> Line {
        self.chain
            .open::<Line, Lines>()
            .get_index_by_pair()
            .get(&pair_key(symbol, a, b))
            .unwrap()
    }
    fn in_favor(&self, who: AccountNumber, peer: AccountNumber) -> i64 {
        let l = self.row(who, peer, "USD");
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
        amount: &str,
        payer: Option<AccountNumber>,
        duration: i64,
    ) -> String {
        let secret = crypto::hex(&[n; 32]);
        self.ok(vec![Wrapper::pack_from(owner).create_request(
            crypto::hash_secret(&secret).unwrap(),
            "USD".into(),
            amount.into(),
            self.time() + duration,
            payer,
        )]);
        secret
    }
    fn network(&self) {
        self.line(B, A, "100", 0, true);
        self.line(C, B, "100", 0, true);
        self.line(B, C, "0", 10_000, true);
    }
    #[track_caller]
    fn unavailable(
        &self,
        payer: AccountNumber,
        payee: AccountNumber,
        symbol: &str,
        amount: &str,
        reference: &str,
        secret: Option<&str>,
    ) {
        let before = self.snapshot();
        let result = self.preview_result(payer, payee, symbol, amount, reference, secret);
        assert_eq!(result["errors"][0]["message"], INVALID, "{result}");
        assert!(before == self.snapshot(), "query changed objective state");
    }
}

#[test]
fn smoke_deployed_contract_and_authenticated_query() {
    let f = Fixture::new();
    f.line(B, A, "100", 0, true);
    let result = f.query(
        Some(A),
        "{people{nodes{peer symbol theyExtend}} settings{routingReady}}",
    );
    assert_eq!(
        result["data"]["people"]["nodes"],
        json!([{"peer": "bob", "symbol": "USD", "theyExtend": "100"}])
    );
    assert_eq!(result["data"]["settings"]["routingReady"], true);
}

#[test]
fn missing_routing_key_fails_closed_until_owner_provisions_it() {
    let f = Fixture::with_key(false);
    let g = Fixture::new();
    f.line(B, A, "100", 0, true);
    g.line(B, A, "100", 0, true);
    assert_eq!(
        f.query(Some(A), "{settings{routingReady}}")["data"]["settings"]["routingReady"],
        false
    );
    f.unavailable(A, B, "USD", "1", "unkeyed-001", None);
    let q = g.preview(A, B, "1", "unkeyed-001", None);
    f.reject(vec![q.action(A)], INVALID);
    f.ok(vec![Wrapper::pack().rotate_key(vec![42; 32].into())]);
    let q = f.preview(A, B, "1", "key-ready-01", None);
    f.ok(vec![q.action(A)]);
}

#[test]
fn authenticated_invalid_routes_cannot_bypass_objective_validation() {
    let f = Fixture::new();
    f.network();
    f.line(D, C, "100", 0, true);
    let q = f.preview(A, C, "1", "bad-hop-0001", None);
    let e = Envelope::parse(&q.encoded_route).unwrap();
    let first = e.open(&[42; 32], &A.to_string(), 0).unwrap();
    let second = e.open(&[42; 32], &B.to_string(), 1).unwrap();
    let hops = vec![
        (A.to_string(), first.clone()),
        (B.to_string(), second.clone()),
    ];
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
    bad[0].1.line = f.row(C, D, "USD").id;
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
        bad.amount = routing::decimal(context.amount);
        bad.total = routing::decimal(context.total);
        bad.encoded_route = Envelope::seal(&[42; 32], context, &hops, &[31; 360]).unwrap();
        f.reject(vec![bad.action(A)], INVALID);
    }
    f.ok(vec![q.action(A)]);
}

#[test]
fn line_settings_are_bilateral_isolated_and_validate_inputs() {
    let f = Fixture::new();
    let set =
        |p, s: &str, a: &str, fee| Wrapper::pack_from(A).set_line(p, s.into(), a.into(), fee, true);
    f.reject(
        vec![set(A, "USD", "1", 0)],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![set(account!("nobody"), "USD", "1", 0)],
        "Account does not exist",
    );
    for s in ["U", "usd", "USD1", "ABCDEFGHIJKLM", "ÜSD"] {
        f.reject(
            vec![set(B, s, "1", 0)],
            "Use a symbol of 2–12 uppercase letters",
        );
    }
    for a in ["-1", "1.000000001", "1e2", "NaN", "1.", ".1", ""] {
        f.reject(vec![set(B, "USD", a, 0)], "Use a nonnegative amount");
    }
    for a in [
        "90000000.00000001",
        "18446744073709551616",
        "18446744073709551615",
    ] {
        f.reject(vec![set(B, "USD", a, 0)], "Amount too large");
    }
    f.reject(
        vec![set(B, "USD", "1", 1_000_001)],
        "Routing fee cannot exceed 100%",
    );
    f.line(A, B, "10", 12_345, false);
    f.line(B, A, "20", 54_321, true);
    let l = f.row(A, B, "USD");
    assert_eq!(l.revision, 2);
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
        (
            10 * routing::SCALE,
            20 * routing::SCALE,
            12_345,
            54_321,
            false
        )
    );
    f.ok(vec![set(B, "BTC", "90000000", 1_000_000)]);
    assert_eq!(f.row(A, B, "BTC").balance, 0);
    assert_eq!(f.row(A, B, "USD").revision, 2);
    f.ok(vec![
        set(B, "AB", "0", 0),
        set(B, "ABCDEFGHIJKL", "0.00000001", 0),
    ]);
}

#[test]
fn direct_mutual_payments_cross_zero_and_reduced_limits_preserve_the_balance() {
    let f = Fixture::new();
    f.line(B, A, "10", 0, false);
    let q = f.preview(A, B, "10", "direct-0001", None);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), 10 * routing::SCALE as i64);
    f.unavailable(A, B, "USD", "0.00000001", "no-capacity", None);
    f.line(B, A, "0", 0, false);
    assert_eq!(f.in_favor(B, A), 10 * routing::SCALE as i64);
    let q = f.preview(B, A, "4", "reverse-001", None);
    f.ok(vec![q.action(B)]);
    assert_eq!(f.in_favor(B, A), 6 * routing::SCALE as i64);
    f.line(A, B, "20", 0, false);
    let q = f.preview(B, A, "8", "cross-zero-1", None);
    f.ok(vec![q.action(B)]);
    assert_eq!(f.in_favor(A, B), 2 * routing::SCALE as i64);
    // A may return what stands on record although B extends no further good will.
    let q = f.preview(A, B, "2", "zero-again-1", None);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(A, B), 0);
    f.unavailable(A, B, "BTC", "1", "other-symbol", None);
}

#[test]
fn multihop_fees_receipts_and_shared_reference_replay_checks() {
    let f = Fixture::new();
    f.network();
    let before = f.snapshot();
    let q = f.preview(A, C, "20", "multi-hop-01", None);
    assert!(before == f.snapshot(), "preview writes objective state");
    assert_eq!((q.total.as_str(), q.fee.as_str()), ("20.2", "0.2"));
    let envelope: Value = serde_json::from_str(&q.encoded_route).unwrap();
    assert_eq!(envelope["layers"].as_array().unwrap().len(), 7);
    assert!(!q.encoded_route.contains("bob"));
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
            r.kind.as_str(),
            r.incoming,
            r.outgoing,
            r.received - r.sent,
            r.memo.as_str()
        ),
        ("routed", Some(A), Some(C), 20_000_000, "")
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
        vec![Wrapper::pack_from(A).settle(B, "USD".into(), "1".into(), q.reference.clone())],
        "This payment reference has already been used",
    );
    f.ok(vec![Wrapper::pack_from(C).settle(
        B,
        "USD".into(),
        "1".into(),
        q.reference.clone(),
    )]);
}

#[test]
fn tampered_context_ciphertext_and_action_substitutions_are_atomic() {
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, "1", "tamper-0001", None);
    let mut variants = Vec::new();
    for field in [
        "epoch",
        "payer",
        "payee",
        "symbol",
        "amount",
        "total",
        "expires_at",
        "reference",
        "request",
        "version",
    ] {
        let mut e: Value = serde_json::from_str(&q.encoded_route).unwrap();
        e["context"][field] = match field {
            "payer" => json!(D),
            "payee" => json!(B),
            "symbol" => json!("BTC"),
            "reference" => json!("different-ref"),
            "request" => json!("00".repeat(32)),
            _ => json!(999),
        };
        variants.push(e.to_string());
    }
    for field in ["nonce", "tag"] {
        let mut e: Value = serde_json::from_str(&q.encoded_route).unwrap();
        let s = e[field].as_str().unwrap();
        e[field] = json!(format!(
            "{}{}",
            if &s[..1] == "0" { "1" } else { "0" },
            &s[1..]
        ));
        variants.push(e.to_string());
    }
    for slot in 0..7 {
        let mut e: Value = serde_json::from_str(&q.encoded_route).unwrap();
        let s = e["layers"][slot].as_str().unwrap();
        e["layers"][slot] = json!(format!(
            "{}{}",
            if &s[..1] == "0" { "1" } else { "0" },
            &s[1..]
        ));
        variants.push(e.to_string());
    }
    variants.extend(["{}".into(), "not-json".into(), "x".repeat(4097)]);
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
            symbol: "BTC".into(),
            ..q.clone()
        },
        Preview {
            amount: "2".into(),
            ..q.clone()
        },
        Preview {
            total: "1".into(),
            ..q.clone()
        },
        Preview {
            reference: "changed-ref".into(),
            ..q.clone()
        },
    ] {
        f.reject(vec![bad.action(A)], INVALID);
    }
    f.reject(vec![q.action(D)], INVALID);
    f.reject(
        vec![Wrapper::pack_from(A).pay(
            C,
            "USD".into(),
            "1".into(),
            q.total.clone(),
            q.encoded_route.clone(),
            q.reference.clone(),
            "x".repeat(257),
        )],
        "Payment note is too long",
    );
    f.reject(
        vec![Wrapper::pack_from(A).pay(
            C,
            "USD".into(),
            "1".into(),
            q.total.clone(),
            q.encoded_route.clone(),
            "bad!".into(),
            "".into(),
        )],
        "Invalid payment reference",
    );
    f.ok(vec![q.action(A)]);
}

#[test]
fn key_rotation_expiry_and_capacity_changes_revalidate_at_execution() {
    let f = Fixture::new();
    f.network();
    f.reject(
        vec![Wrapper::pack_from(A).rotate_key(vec![1; 32].into())],
        "Only the service owner can rotate routing keys",
    );
    for len in [0, 31, 33] {
        f.reject(
            vec![Wrapper::pack().rotate_key(vec![1; len].into())],
            "A 256-bit routing key is required",
        );
    }
    let q = f.preview(A, C, "1", "key-old-001", None);
    f.ok(vec![Wrapper::pack().rotate_key(vec![43; 32].into())]);
    f.reject(vec![q.action(A)], INVALID);
    let q = f.preview(A, C, "1", "expired-001", None);
    f.chain.start_block_after(Seconds::from_ticks(61).into());
    f.reject(vec![q.action(A)], INVALID);
    let q = f.preview(A, C, "1", "revision-01", None);
    f.line(B, A, "99", 0, true);
    f.reject(vec![q.action(A)], INVALID);
    // A concurrent payment changes capacity but does not change settings/revision.
    let q = f.preview(A, C, "90", "capacity-01", None);
    let other = f.preview(A, B, "10", "concurrent-1", None);
    f.ok(vec![other.action(A)]);
    f.reject(vec![q.action(A)], INVALID);
}

#[test]
fn forwarding_pause_and_lowest_total_fee_with_alternative_paths() {
    let f = Fixture::new();
    f.network();
    f.line(D, A, "100", 0, true);
    f.line(C, D, "100", 0, true);
    f.line(D, C, "0", 5_000, true);
    let q = f.preview(A, C, "20", "cheapest-01", None);
    assert_eq!(q.total, "20.1");
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(B, A), 0);
    assert_eq!(f.in_favor(D, A), 2_010_000_000);
    let stale = f.preview(A, C, "1", "pause-old-1", None);
    f.line(D, C, "0", 5_000, false);
    f.reject(vec![stale.action(A)], INVALID);
    let q = f.preview(A, C, "1", "alternate-1", None);
    assert_eq!(q.total, "1.01");
    f.ok(vec![q.action(A)]);
    f.line(B, C, "0", 10_000, false);
    f.unavailable(A, C, "USD", "1", "all-paused-1", None);
    let q = f.preview(B, C, "1", "own-paused-1", None);
    assert_eq!(q.total, "1");
    f.ok(vec![q.action(B)]);
}

#[test]
fn smallest_unit_fee_rounding_hundred_percent_and_max_amount() {
    let f = Fixture::new();
    f.network();
    f.line(B, C, "0", 1, true);
    let q = f.preview(A, C, "0.00000001", "rounding-01", None);
    assert_eq!(
        (q.total.as_str(), q.fee.as_str()),
        ("0.00000002", "0.00000001")
    );
    f.ok(vec![q.action(A)]);
    f.line(B, C, "0", 1_000_000, true);
    let q = f.preview(A, C, "1", "full-fee-01", None);
    assert_eq!(q.total, "2");
    f.ok(vec![q.action(A)]);
    f.line(D, A, "90000000", 0, true);
    let q = f.preview(A, D, "90000000", "maximum-001", None);
    f.ok(vec![q.action(A)]);
    assert_eq!(f.in_favor(D, A), routing::MAX_AMOUNT as i64);
    for amount in ["0", "-1", "90000000.00000001", "0.000000001"] {
        f.unavailable(A, C, "USD", amount, "bad-amount-1", None);
    }
    f.line(B, A, "90000000", 0, true);
    f.line(C, B, "90000000", 0, true);
    f.unavailable(A, C, "USD", "90000000", "fee-overflow", None);
}

#[test]
fn request_validation_owner_authorization_and_receiving_settings() {
    let f = Fixture::new();
    f.network();
    let expiry = f.time() + 3600;
    let create = |h: &str, symbol: &str, amount: &str, time, payer| {
        Wrapper::pack_from(C).create_request(h.into(), symbol.into(), amount.into(), time, payer)
    };
    for hash in [
        "",
        "xyz",
        &"ab".repeat(31),
        &"AB".repeat(32),
        &"ab".repeat(33),
    ] {
        f.reject(
            vec![create(hash, "USD", "1", expiry, None)],
            "Invalid payment request",
        );
    }
    for time in [0, f.time(), f.time() + 30 * 86400 + 10] {
        f.reject(
            vec![create(&"ab".repeat(32), "USD", "1", time, None)],
            "Choose an expiry within 30 days",
        );
    }
    f.reject(
        vec![create(&"ab".repeat(32), "usd", "1", expiry, None)],
        "Use a symbol of 2–12 uppercase letters",
    );
    f.reject(
        vec![create(&"ab".repeat(32), "USD", "-1", expiry, None)],
        "Use a nonnegative amount",
    );
    f.reject(
        vec![create(&"ab".repeat(32), "USD", "1", expiry, Some(C))],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![create(
            &"ab".repeat(32),
            "USD",
            "1",
            expiry,
            Some(account!("nobody")),
        )],
        "Account does not exist",
    );
    let secret = f.request(C, 1, "1", Some(A), 3600);
    let hash = crypto::hash_secret(&secret).unwrap();
    f.reject(
        vec![create(&hash, "USD", "1", expiry, None)],
        "Payment request already exists",
    );
    f.reject(
        vec![Wrapper::pack_from(A).revoke_request(hash.clone())],
        "This payment request belongs to someone else",
    );
    f.reject(
        vec![Wrapper::pack_from(C).revoke_request("00".repeat(32))],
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
    f.unavailable(A, C, "USD", "1", "needs-request", None);
    f.ok(vec![Wrapper::pack_from(C).set_receiving(false)]);
    f.preview(A, C, "1", "open-receive", None);
    // Revocation is idempotent, owned by C, and does not erase the request.
    f.ok(vec![Wrapper::pack_from(C).revoke_request(hash.clone())]);
    f.ok(vec![Wrapper::pack_from(C).revoke_request(hash.clone())]);
    assert!(
        f.chain
            .open::<Request, Requests>()
            .get_index_pk()
            .get(&hash)
            .unwrap()
            .revoked
    );
}

#[test]
fn fixed_flexible_and_restricted_requests_are_checked_in_query_and_payment() {
    let f = Fixture::new();
    f.network();
    f.line(C, D, "100", 0, true); // wrong payer has a working route, so payer rejection is meaningful
    let secret = f.request(C, 2, "2", Some(A), 3600);
    f.unavailable(D, C, "USD", "2", "wrong-payer1", Some(&secret));
    f.unavailable(A, C, "USD", "1", "wrong-value1", Some(&secret));
    f.unavailable(A, B, "USD", "2", "wrong-owner1", Some(&secret));
    f.ok(vec![Wrapper::pack_from(C).set_line(
        B,
        "BTC".into(),
        "100".into(),
        0,
        true,
    )]);
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        "BTC".into(),
        "100".into(),
        0,
        true,
    )]);
    f.unavailable(A, C, "BTC", "2", "wrong-symbol", Some(&secret));
    for secret in ["bad", &"00".repeat(32)] {
        f.unavailable(A, C, "USD", "2", "wrong-secret", Some(secret));
    }
    let q = f.preview(A, C, "2", "invoice-pay1", Some(&secret));
    assert!(!q.encoded_route.contains(&secret));
    f.ok(vec![q.action(A)]);
    f.unavailable(A, C, "USD", "2", "used-invoice", Some(&secret));
    let mut replay = q.clone();
    replay.reference = "invoice-pay2".into();
    // Re-sealing with the test-only master key reaches the consumed-request check,
    // rather than failing on the original reference or envelope authentication.
    let e = Envelope::parse(&q.encoded_route).unwrap();
    let mut c = e.context.clone();
    c.reference = replay.reference.clone();
    let first = e.open(&[42; 32], &A.to_string(), 0).unwrap();
    let second = e.open(&[42; 32], &B.to_string(), 1).unwrap();
    replay.encoded_route = Envelope::seal(
        &[42; 32],
        c,
        &[(A.to_string(), first), (B.to_string(), second)],
        &[22; 360],
    )
    .unwrap();
    f.reject(vec![replay.action(A)], INVALID);
    let flexible = f.request(C, 3, "0", None, 3600);
    let q = f.preview(D, C, "0.00000001", "flexible-001", Some(&flexible));
    f.ok(vec![q.action(D)]);
    assert!(
        f.chain
            .open::<Request, Requests>()
            .get_index_pk()
            .get(&crypto::hash_secret(&flexible).unwrap())
            .unwrap()
            .consumed
    );
}

#[test]
fn policy_changes_revocation_and_request_expiry_invalidate_issued_routes() {
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, "1", "policy-old-1", None);
    f.ok(vec![Wrapper::pack_from(C).set_receiving(true)]);
    f.reject(vec![q.action(A)], INVALID);
    let secret = f.request(C, 4, "1", None, 3600);
    let q = f.preview(A, C, "1", "revoke-old-1", Some(&secret));
    f.ok(vec![
        Wrapper::pack_from(C).revoke_request(crypto::hash_secret(&secret).unwrap())
    ]);
    f.reject(vec![q.action(A)], INVALID);
    f.unavailable(A, C, "USD", "1", "revoked-query", Some(&secret));
    let secret = f.request(C, 5, "1", None, 10);
    let q = f.preview(A, C, "1", "expired-inv1", Some(&secret));
    let env = Envelope::parse(&q.encoded_route).unwrap();
    let request = f
        .chain
        .open::<Request, Requests>()
        .get_index_pk()
        .get(&crypto::hash_secret(&secret).unwrap())
        .unwrap();
    assert_eq!(env.context.expires_at, request.expires_at);
    f.chain.start_block_after(Seconds::from_ticks(11).into());
    f.reject(vec![q.action(A)], INVALID);
    f.unavailable(A, C, "USD", "1", "expired-query", Some(&secret));
}

#[test]
fn whole_transaction_rollback_restores_every_table_and_allows_retry() {
    let f = Fixture::new();
    f.network();
    let secret = f.request(C, 6, "1", Some(A), 3600);
    let q = f.preview(A, C, "1", "atomic-pay-1", Some(&secret));
    let fail = Wrapper::pack_from(A).set_line(A, "USD".into(), "1".into(), 0, true);
    f.reject(
        vec![
            q.action(A),
            Wrapper::pack_from(D).set_line(A, "BTC".into(), "1".into(), 0, true),
            Wrapper::pack_from(D).set_receiving(true),
            Wrapper::pack().rotate_key(vec![99; 32].into()),
            fail.clone(),
        ],
        "Choose someone other than yourself",
    );
    assert!(f
        .chain
        .open::<Line, Lines>()
        .get_index_by_pair()
        .get(&pair_key("BTC", D, A))
        .is_none());
    // The same route/reference/request still succeeds: no counters, replay
    // markers, receipts, balances, keys, or invoice consumption leaked.
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.chain
            .open::<Payment, Payments>()
            .get_index_pk()
            .get(&(A, q.reference.clone()))
            .unwrap()
            .id,
        1
    );
    let settlement =
        Wrapper::pack_from(C).settle(B, "USD".into(), "1".into(), "atomic-settle".into());
    f.reject(
        vec![settlement.clone(), fail.clone()],
        "Choose someone other than yourself",
    );
    f.ok(vec![settlement]);
    assert_eq!(f.in_favor(C, B), 0);
    let hash = "cc".repeat(32);
    f.reject(
        vec![
            Wrapper::pack_from(C).create_request(
                hash.clone(),
                "USD".into(),
                "0".into(),
                f.time() + 3600,
                None,
            ),
            Wrapper::pack_from(C).revoke_request(hash),
            fail,
        ],
        "Choose someone other than yourself",
    );
}

#[test]
fn a_favor_returned_is_recorded_only_by_the_one_it_was_returned_to() {
    let f = Fixture::new();
    f.line(B, A, "10", 0, true);
    let settle = |who, peer, s: &str, amount: &str, nonce: &str| {
        Wrapper::pack_from(who).settle(peer, s.into(), amount.into(), nonce.into())
    };
    f.reject(
        vec![settle(B, A, "USD", "1", "none-yet-001")],
        RETURN_TOO_MUCH,
    );
    f.reject(
        vec![settle(A, C, "USD", "1", "no-line-001")],
        "No relationship with this person",
    );
    f.reject(
        vec![settle(A, A, "USD", "1", "self-settle1")],
        "Choose someone other than yourself",
    );
    f.reject(
        vec![settle(A, account!("nobody"), "USD", "1", "bad-peer-001")],
        "Account does not exist",
    );
    f.reject(
        vec![settle(A, B, "usd", "1", "bad-sym-0001")],
        "Use a symbol of 2–12 uppercase letters",
    );
    let q = f.preview(A, B, "5", "favor-pay-01", None);
    f.ok(vec![q.action(A)]);
    for amount in ["0", "5.00000001", "6"] {
        f.reject(
            vec![settle(B, A, "USD", amount, "over-return-1")],
            RETURN_TOO_MUCH,
        );
    }
    f.reject(
        vec![settle(B, A, "USD", "-1", "bad-return-01")],
        "Use a nonnegative amount",
    );
    f.reject(
        vec![settle(A, B, "USD", "1", "wrong-side-1")],
        RETURN_TOO_MUCH,
    );
    f.reject(
        vec![settle(B, A, "USD", "1", "bad!")],
        "Invalid payment reference",
    );
    f.ok(vec![settle(B, A, "USD", "2", "return-part-1")]);
    assert_eq!(f.in_favor(B, A), 3 * routing::SCALE as i64);
    f.reject(
        vec![settle(B, A, "USD", "2", "return-part-1")],
        "This payment reference has already been used",
    );
    f.ok(vec![settle(B, A, "USD", "3", "return-full-1")]);
    assert_eq!(f.in_favor(B, A), 0);
    let receipts: Vec<_> = f
        .chain
        .open::<Receipt, Receipts>()
        .get_index_pk()
        .iter()
        .filter(|r| r.id == 3)
        .collect();
    assert_eq!(receipts.len(), 2);
    assert_eq!(
        receipts.iter().find(|r| r.owner == B).unwrap().kind,
        "repayment-recorded"
    );
    assert_eq!(
        receipts.iter().find(|r| r.owner == A).unwrap().kind,
        "repaid"
    );
    assert!(receipts
        .iter()
        .all(|r| r.memo.is_empty() && r.received == 3 * routing::SCALE));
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
        f.line(users[i], users[i - 1], "100", 0, true);
    }
    let g = Fixture {
        chain: f.chain.fork(),
    };
    // fork() advances only the child so repeated siblings share a timestamp.
    // Advance the parent once to give both transactions the same TAPOS context.
    f.chain.start_block();
    let q = f.preview(A, users[7], "1", "seven-hops-1", None);
    f.unavailable(A, users[8], "USD", "1", "eight-hops-1", None);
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
        assert_eq!(f.in_favor(users[i], users[i - 1]), routing::SCALE as i64);
        assert_eq!(g.in_favor(users[i], users[i - 1]), routing::SCALE as i64);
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
        assert_eq!(
            (receipt.received, receipt.sent),
            (routing::SCALE, routing::SCALE)
        );
        assert!(receipt.memo.is_empty());
    }
    assert!(f.snapshot() == g.snapshot());
    // Symbols partition the ledger, including when the same people are linked
    // in both networks. A BTC payment cannot consume their USD capacity.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        "BTC".into(),
        "2".into(),
        0,
        true,
    )]);
    let result = f.preview_result(A, B, "BTC", "1", "bitcoin-0001", None);
    let bitcoin: Preview = serde_json::from_value(result["data"]["quote"].clone()).unwrap();
    f.ok(vec![bitcoin.action(A)]);
    assert_eq!(f.row(A, B, "BTC").balance.unsigned_abs(), routing::SCALE);
    assert_eq!(f.in_favor(B, A), routing::SCALE as i64);
}

#[test]
fn signed_transactions_require_the_senders_key_and_valid_signature() {
    use p256::{
        ecdsa::{signature::Signer, Signature, SigningKey},
        pkcs8::EncodePublicKey,
    };
    let f = Fixture::new();
    f.network();
    let q = f.preview(A, C, "1", "signed-pay-1", None);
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
            vec![Wrapper::pack_from(B).set_line(A, "USD".into(), "99".into(), 0, true)],
            &bob,
            &bob,
        ))
        .ok()
        .unwrap();
    f.chain.start_block();
    reject(
        sign(
            vec![Wrapper::pack().rotate_key(vec![50; 32].into())],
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
            vec![Wrapper::pack().rotate_key(vec![50; 32].into())],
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
fn memo_and_reference_boundaries_and_sender_nonce_scope() {
    let f = Fixture::new();
    f.line(B, A, "100", 0, true);
    f.line(A, B, "100", 0, true);
    for reference in ["short", &"a".repeat(65), "invalid_ref", "unicode-é"] {
        f.unavailable(A, B, "USD", "1", reference, None);
        let q = f.preview(A, B, "1", "valid-ref-01", None);
        let mut bad = q.clone();
        bad.reference = reference.into();
        f.reject(vec![bad.action(A)], "Invalid payment reference");
    }
    for (i, reference) in ["12345678".to_string(), "a".repeat(64)]
        .into_iter()
        .enumerate()
    {
        let q = f.preview(A, B, "1", &reference, None);
        f.ok(vec![Wrapper::pack_from(A).pay(
            B,
            "USD".into(),
            q.amount.clone(),
            q.total.clone(),
            q.encoded_route.clone(),
            q.reference.clone(),
            if i == 0 {
                "🙂".repeat(64)
            } else {
                String::new()
            },
        )]);
        let reverse = f.preview(B, A, "1", &reference, None);
        f.ok(vec![reverse.action(B)]);
    }
    assert_eq!(f.in_favor(A, B), 0);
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
            limits[a][b] = 10 * routing::SCALE;
            fees[a][b] = if (a + b) % 2 == 0 { 50_000 } else { 0 };
            f.line(users[a], users[b], "10", fees[a][b], true);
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
            limits[a][b] = (draw() % 12) * routing::SCALE;
            fees[a][b] = [0, 1, 10_000, 1_000_000][(draw() % 4) as usize];
            forwards[a][b] = draw() % 3 != 0;
            f.line(
                users[a],
                users[b],
                &routing::decimal(limits[a][b]),
                fees[a][b],
                forwards[a][b],
            );
        } else if step % 7 == 0 && shown[a][b] > 0 {
            let amount = (shown[a][b] as u64 / 2).max(1);
            f.ok(vec![Wrapper::pack_from(users[a]).settle(
                users[b],
                "USD".into(),
                routing::decimal(amount),
                reference,
            )]);
            shown[a][b] -= amount as i64;
            shown[b][a] += amount as i64;
            settled += 1;
        } else {
            let amount = 1 + draw() % (5 * routing::SCALE);
            let expected = oracle_total(a, b, amount, &shown, &limits, &fees, &forwards);
            if let Some(total) = expected {
                let q = f.preview(
                    users[a],
                    users[b],
                    &routing::decimal(amount),
                    &reference,
                    None,
                );
                assert_eq!(
                    routing::units(&q.total).unwrap(),
                    total,
                    "oracle disagrees at step {step}"
                );
                if step % 3 == 0 {
                    let mut bad = q.clone();
                    bad.total = routing::decimal(total - 1);
                    f.reject(vec![bad.action(users[a])], INVALID);
                }
                let e = Envelope::parse(&q.encoded_route).unwrap();
                let mut current = a;
                let mut path = Vec::new();
                for slot in 0..7 {
                    let hop = e
                        .open(&[42; 32], &users[current].to_string(), slot)
                        .unwrap();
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
                f.unavailable(
                    users[a],
                    users[b],
                    "USD",
                    &routing::decimal(amount),
                    &reference,
                    None,
                );
                denied += 1;
            }
        }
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
const PSI_200: u64 = 200 * routing::SCALE;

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
        let l = self.row(whose, peer, "PSI");
        if whose == l.low {
            l.balance
        } else {
            -l.balance
        }
    }
    fn limit_psi(&self, of: AccountNumber, peer: AccountNumber) -> u64 {
        let l = self.row(of, peer, "PSI");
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
        amount: &str,
        reference: &str,
    ) -> Preview {
        let result = self.preview_result(payer, payee, "PSI", amount, reference, None);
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
    f.ok(vec![f.invite_favor(D, A, PSI_200)]);

    // The same by ordinary means, on a chain of its own: A extends D 200
    // PSI and D pays A all of it.
    let g = Fixture::new();
    g.ok(vec![Wrapper::pack_from(A).set_line(
        D,
        "PSI".into(),
        "200".into(),
        0,
        true,
    )]);
    let q = g.preview_psi(D, A, "200", "draw-it-all-1");
    g.ok(vec![q.action(D)]);

    let (invited, ordinary) = (f.row(A, D, "PSI"), g.row(A, D, "PSI"));
    assert_eq!(
        psio::to_pssz(&invited),
        psio::to_pssz(&ordinary),
        "{invited:?} {ordinary:?}"
    );
    assert_eq!(f.in_favor_of(A, D), PSI_200 as i64);
    assert_eq!((f.limit_psi(A, D), f.limit_psi(D, A)), (PSI_200, 0));

    // Each of the two has the receipt of a payment of 200 from D to A.
    let receipts = |x: &Fixture,
                    owner: AccountNumber|
     -> Vec<(
        String,
        Option<AccountNumber>,
        Option<AccountNumber>,
        u64,
        u64,
    )> {
        x.chain
            .open::<Receipt, Receipts>()
            .get_index_pk()
            .iter()
            .filter(|r| r.owner == owner)
            .map(|r| (r.kind, r.incoming, r.outgoing, r.received, r.sent))
            .collect()
    };
    for owner in [A, D] {
        assert_eq!(receipts(&f, owner), receipts(&g, owner), "{owner}");
        assert_eq!(receipts(&f, owner).len(), 1);
    }

    // The line is drawn in full: nothing more can be paid from the newcomer to the inviter.
    f.unavailable(D, A, "PSI", "0.00000001", "one-more-0001", None);
}

#[test]
fn only_the_invite_service_records_an_invites_favor() {
    let f = Fixture::with_invite();
    for sender in [A, D, Wrapper::SERVICE, Q] {
        f.reject(
            vec![Wrapper::pack_from(sender).invite_favor(D, A, PSI_200)],
            "Only the invite service records an invite's favor",
        );
    }
    f.ok(vec![f.invite_favor(D, A, PSI_200)]);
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
    f.line(B, C, "100", 0, true);
    f.reject(vec![f.invite_favor(B, A, PSI_200)], NEW_ONLY);
    f.reject(vec![f.invite_favor(C, A, PSI_200)], NEW_ONLY);
    // A second time for the same account (the first made its line).
    f.ok(vec![f.invite_favor(D, A, PSI_200)]);
    f.reject(vec![f.invite_favor(D, A, PSI_200)], NEW_ONLY);
    f.reject(vec![f.invite_favor(D, B, PSI_200)], NEW_ONLY);

    let g = Fixture::with_invite();
    g.reject(
        vec![g.invite_favor(D, D, PSI_200)],
        "Choose someone other than yourself",
    );
    g.reject(vec![g.invite_favor(D, A, 0)], "Amount too large");
    g.reject(
        vec![g.invite_favor(D, A, routing::MAX_AMOUNT + 1)],
        "Amount too large",
    );
    g.reject(
        vec![g.invite_favor(account!("nobodyhere"), A, PSI_200)],
        "Account does not exist",
    );
    g.reject(
        vec![g.invite_favor(D, account!("nobodyhere"), PSI_200)],
        "Account does not exist",
    );
    // An inviter who has lines of their own is no obstacle.
    g.line(A, B, "100", 0, true);
    g.ok(vec![g.invite_favor(D, A, PSI_200)]);
}

/// The newcomer's own good will: once it extends the inviter 200 PSI with an
/// ordinary `set_line`, 400 can be paid across the pair FROM THE INVITER'S
/// SIDE TO THE NEWCOMER'S (200 that return the favor, 200 of the newcomer's
/// own good will), directly or by a third party routed through the
/// inviter, and not one unit more. Nothing more can be paid from the
/// newcomer to the inviter: the inviter's line is drawn in full.
#[test]
fn after_the_newcomers_good_will_400_crosses_the_pair_and_no_more() {
    let setup = || {
        let f = Fixture::with_invite();
        f.ok(vec![f.invite_favor(D, A, PSI_200)]);
        // Before the newcomer says anything, the inviter can pay it the
        // 200 that return the favor and no more.
        f.unavailable(A, D, "PSI", "200.00000001", "too-early-001", None);
        f.ok(vec![Wrapper::pack_from(D).set_line(
            A,
            "PSI".into(),
            "200".into(),
            0,
            true,
        )]);
        assert_eq!((f.limit_psi(A, D), f.limit_psi(D, A)), (PSI_200, PSI_200));
        assert_eq!(
            f.in_favor_of(A, D),
            PSI_200 as i64,
            "set_line moved nothing"
        );
        f
    };

    // Directly: the inviter pays the newcomer.
    let f = setup();
    f.unavailable(A, D, "PSI", "400.00000001", "direct-40001", None);
    f.unavailable(A, D, "PSI", "401", "direct-401-1", None);
    let q = f.preview_psi(A, D, "400", "direct-400-1");
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.in_favor_of(D, A),
        PSI_200 as i64,
        "the balance is now 200 in the newcomer's favor"
    );
    f.unavailable(A, D, "PSI", "0.00000001", "direct-more1", None);

    // A third party, routed through the inviter: C pays D by way of A, who
    // extends C good will.
    let f = setup();
    f.ok(vec![Wrapper::pack_from(A).set_line(
        C,
        "PSI".into(),
        "1000".into(),
        0,
        true,
    )]);
    f.unavailable(C, D, "PSI", "401", "routed-401-1", None);
    let q = f.preview_psi(C, D, "400", "routed-400-1");
    f.ok(vec![q.action(C)]);
    assert_eq!(f.in_favor_of(D, A), PSI_200 as i64);
    assert_eq!(f.in_favor_of(A, C), 400 * routing::SCALE as i64);

    // The other way nothing was ever available beyond the line the invite
    // drew in full: the newcomer cannot pay the inviter.
    let f = setup();
    f.unavailable(D, A, "PSI", "1", "back-way-001", None);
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
    fn tie(&self, user: AccountNumber, peer: AccountNumber, symbol: &str) -> Value {
        self.field(
            user,
            &format!(
                "{{ tie(peer: {}, symbol: {}) {{ {TIE} }} }}",
                json!(peer),
                json!(symbol)
            ),
            "tie",
        )
    }
    /// What `user`'s history says, oldest first: (kind, peer, amount).
    fn told(&self, user: AccountNumber) -> Vec<(String, String, String)> {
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
                    text(&node["kind"]),
                    text(&node["peer"]),
                    text(&node["amount"]),
                )
            })
            .collect()
    }
}

fn tie_json(
    peer: &str,
    symbol: &str,
    figures: [&str; 6],
    fees: [u32; 2],
    forwarding: [bool; 2],
) -> Value {
    json!({
        "peer": peer, "symbol": symbol,
        "shownToYou": figures[0], "shownByYou": figures[1], "youExtend": figures[2], "theyExtend": figures[3],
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
    f.line(D, A, "100", 0, true);
    let secret = f.request(A, 9, "0", None, 3600);
    let q = f.preview(A, B, "1", "private-0001", None);
    f.ok(vec![q.action(A)]);

    let every_field = [
        ("people", "people{nodes{peer}}"),
        ("tie", "tie(peer:\"bob\",symbol:\"USD\"){peer}"),
        ("history", "history{nodes{id}}"),
        ("requests", "requests{nodes{hash}}"),
        ("settings", "settings{requestOnly}"),
        (
            "quote",
            "quote(payee:\"carol\",symbol:\"USD\",amount:\"1\",reference:\"anonymous-01\"){total}",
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
    let out = f.query(Some(D), "{people{nodes{peer symbol}} history{nodes{id}} requests{nodes{hash}} tie(peer:\"bob\",symbol:\"USD\"){peer}}");
    assert!(out.get("errors").is_none(), "{out}");
    assert_eq!(
        out["data"]["people"]["nodes"],
        json!([{"peer": "alice", "symbol": "USD"}])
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
    let mine = f.query(Some(A), "{people{nodes{peer}} history{nodes{id kind peer}} requests{nodes{hash from used revoked}}}");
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
        json!([{"id": "1", "kind": "SHOWN_TO_YOU", "peer": "bob"}])
    );
    assert_eq!(
        mine["data"]["requests"]["nodes"],
        json!([{"hash": crypto::hash_secret(&secret).unwrap(), "from": null, "used": false, "revoked": false}])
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
    // 60 people in USD and 5 of them in HOURS as well: 65 ties.
    let mut expected: Vec<(String, u64, String)> = Vec::new();
    for n in 0..60u8 {
        let name = format!("{}{}peer", (b'a' + n % 26) as char, (b'a' + n / 26) as char);
        let peer = AccountNumber::from_exact(&name).unwrap();
        f.chain.new_account(peer).unwrap();
        // Who opens the tie does not decide which index it is in: the two names do.
        let (from, to) = if n % 2 == 0 { (me, peer) } else { (peer, me) };
        Wrapper::push_from(&f.chain, from)
            .set_line(to, "USD".into(), "5".into(), 0, true)
            .get()
            .unwrap();
        expected.push(("USD".into(), peer.value, name.clone()));
        if n % 12 == 0 {
            Wrapper::push_from(&f.chain, from)
                .set_line(to, "HOURS".into(), "1".into(), 0, true)
                .get()
                .unwrap();
            expected.push(("HOURS".into(), peer.value, name));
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
        .map(|(symbol, _, name)| format!("{symbol} {name}"))
        .collect();
    assert_eq!(expected.len(), 65);

    let login = f.login(me);
    let page = |args: &str| -> (Vec<String>, Value) {
        let reply = ask_as(&f.chain, &login, &[], &format!("{{ people({args}) {{ edges {{ cursor node {{ peer symbol }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}"));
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
                        e["node"]["symbol"].as_str().unwrap(),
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
    // A peer of this account sees one tie per symbol, whichever index it is in.
    let one = AccountNumber::from_exact("aapeer").unwrap();
    assert_eq!(
        f.field(one, "{ people { nodes { peer symbol } } }", "people")["nodes"],
        json!([{"peer": "middle", "symbol": "HOURS"}, {"peer": "middle", "symbol": "USD"}])
    );
}

/// (f) `history` across page boundaries, both ways, with more entries
/// than a page holds; `requests` likewise (a few).
#[test]
fn history_and_requests_are_paged_both_ways_across_page_boundaries() {
    let f = Fixture::new();
    f.line(B, A, "1000", 0, true);
    const ENTRIES: u64 = 57;
    for n in 0..ENTRIES {
        let q = f.preview(A, B, "1", &format!("history-{n:04}"), None);
        f.ok(vec![q.action(A)]);
    }
    let all: Vec<Value> = (1..=ENTRIES).map(|id| json!(id.to_string())).collect();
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
        f.field(A, "{ history(last: 1) { nodes { id kind symbol peer amount from to received sent earned memo } } }", "history")["nodes"],
        json!([{"id": "57", "kind": "SHOWN_TO_YOU", "symbol": "USD", "peer": "bob", "amount": "1", "from": null, "to": "bob", "received": "0", "sent": "1", "earned": "0", "memo": "private coffee note"}])
    );
    assert_eq!(
        f.field(B, "{ history(last: 1) { nodes { id kind symbol peer amount from to received sent earned memo } } }", "history")["nodes"],
        json!([{"id": "57", "kind": "SHOWN_BY_YOU", "symbol": "USD", "peer": "alice", "amount": "1", "from": "alice", "to": null, "received": "1", "sent": "0", "earned": "0", "memo": "private coffee note"}])
    );

    // Requests, by hash.
    let mut hashes = Vec::new();
    for n in 20..25 {
        hashes.push(json!(crypto::hash_secret(
            &f.request(C, n, "0", None, 3600)
        )
        .unwrap()));
    }
    hashes.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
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
    let q = f.preview(A, C, "20", "by-way-of-b-1", None);
    f.ok(vec![q.action(A)]);
    // C records that B returned 5 of the 20 B now stands with.
    f.ok(vec![Wrapper::pack_from(C).settle(
        B,
        "USD".into(),
        "5".into(),
        "return-five-1".into(),
    )]);

    assert_eq!(
        f.told(A),
        [("SHOWN_TO_YOU".into(), "carol".into(), "20.2".into())]
    );
    assert_eq!(
        f.told(C),
        [
            ("SHOWN_BY_YOU".into(), "alice".into(), "20".into()),
            ("RETURN_RECORDED".into(), "bob".into(), "5".into())
        ]
    );
    assert_eq!(
        f.told(B),
        [
            ("PASSED_ON".into(), "".into(), "20".into()),
            ("RETURNED".into(), "carol".into(), "5".into())
        ]
    );
    assert_eq!(
        f.field(B, "{ history(first: 1) { nodes { kind peer from to received sent earned amount memo } } }", "history")["nodes"],
        json!([{"kind": "PASSED_ON", "peer": null, "from": "alice", "to": "carol", "received": "20.2", "sent": "20", "earned": "0.2", "amount": "20", "memo": ""}])
    );

    // The ties, as each sees them. B extends A 100 and C extends B 100.
    assert_eq!(
        f.tie(A, B, "USD"),
        tie_json(
            "bob",
            "USD",
            ["20.2", "0", "0", "100", "79.8", "20.2"],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(B, A, "USD"),
        tie_json(
            "alice",
            "USD",
            ["0", "20.2", "100", "0", "20.2", "79.8"],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(B, C, "USD"),
        tie_json(
            "carol",
            "USD",
            ["15", "0", "0", "100", "85", "15"],
            [10_000, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(C, B, "USD"),
        tie_json(
            "bob",
            "USD",
            ["0", "15", "100", "0", "15", "85"],
            [0, 10_000],
            [true, true]
        )
    );
    assert!(f.tie(A, C, "USD").is_null() && f.tie(A, B, "PSI").is_null());
}

// ---- An invite's favor, as the queries tell it ----------------------------

/// (a)(b)(c)(d) with an account that sends what the invite service sends
/// (the whole flow with the real invite service is in `invite_tests.rs`).
#[test]
fn an_invites_favor_is_told_to_both_and_its_note_is_reserved() {
    let f = Fixture::with_invite();
    f.ok(vec![f.invite_favor(D, A, PSI_200)]);

    // (a) Both list the other, and both histories have the invite's entry.
    assert_eq!(
        f.field(
            D,
            &format!("{{ people {{ nodes {{ {TIE} }} }} }}"),
            "people"
        )["nodes"],
        json!([tie_json(
            "alice",
            "PSI",
            ["200", "0", "0", "200", "0", "200"],
            [0, 0],
            [true, true]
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
            "PSI",
            ["0", "200", "200", "0", "200", "0"],
            [0, 0],
            [true, true]
        )])
    );
    assert_eq!(
        f.told(D),
        [("INVITE_SHOWN_TO_YOU".into(), "alice".into(), "200".into())]
    );
    assert_eq!(
        f.told(A),
        [("INVITE_SHOWN_BY_YOU".into(), "dan".into(), "200".into())]
    );
    assert_eq!(
        f.field(D, "{ history { nodes { memo symbol } } }", "history")["nodes"],
        json!([{"memo": INVITE_MEMO, "symbol": "PSI"}])
    );

    // (b) The newcomer extends the same good will back: both see it at once.
    f.ok(vec![Wrapper::pack_from(D).set_line(
        A,
        "PSI".into(),
        "200".into(),
        0,
        true,
    )]);
    assert_eq!(
        f.tie(D, A, "PSI"),
        tie_json(
            "alice",
            "PSI",
            ["200", "0", "200", "200", "0", "400"],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(A, D, "PSI"),
        tie_json(
            "dan",
            "PSI",
            ["0", "200", "200", "200", "400", "0"],
            [0, 0],
            [true, true]
        )
    );

    // (d) The invite's note is reserved: `pay` refuses it, whoever sends it.
    let q = f.preview_psi(A, D, "1", "reserved-note-1");
    let with_note = |q: &Preview, memo: &str| {
        Wrapper::pack_from(A).pay(
            q.payee,
            q.symbol.clone(),
            q.amount.clone(),
            q.total.clone(),
            q.encoded_route.clone(),
            q.reference.clone(),
            memo.into(),
        )
    };
    f.reject(
        vec![with_note(&q, INVITE_MEMO)],
        "This note is reserved for an invite's favor",
    );
    // The same quote with any other note is good, a letter apart or longer.
    f.ok(vec![with_note(&q, &format!("{INVITE_MEMO}."))]);
    assert_eq!(
        f.told(A),
        [
            ("INVITE_SHOWN_BY_YOU".into(), "dan".into(), "200".into()),
            ("SHOWN_TO_YOU".into(), "dan".into(), "1".into())
        ]
    );
    assert_eq!(
        f.told(D),
        [
            ("INVITE_SHOWN_TO_YOU".into(), "alice".into(), "200".into()),
            ("SHOWN_BY_YOU".into(), "alice".into(), "1".into())
        ]
    );

    // (c) 399 more can flow back (400 in all), and not one unit beyond.
    assert_eq!(f.tie(A, D, "PSI")["canFlowToYou"], "399");
    f.unavailable(A, D, "PSI", "399.00000001", "one-too-many", None);
    let q = f.preview_psi(A, D, "399", "all-of-it-001");
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.tie(A, D, "PSI"),
        tie_json(
            "dan",
            "PSI",
            ["200", "0", "200", "200", "0", "400"],
            [0, 0],
            [true, true]
        )
    );
    assert_eq!(
        f.tie(D, A, "PSI"),
        tie_json(
            "alice",
            "PSI",
            ["0", "200", "200", "200", "400", "0"],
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
    f.ok(vec![f.invite_favor(D, A, PSI_200)]);
    f.line(B, A, "100", 250, false);
    let q = f.preview(A, B, "3", "plugin-read-01", None);
    f.ok(vec![q.action(A)]);
    let secret = f.request(A, 7, "2.5", Some(B), 3600);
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
            with_dan.symbol.as_str(),
            with_dan.shown_by_you.as_str(),
            with_dan.you_extend.as_str(),
            with_dan.can_flow_to_you.as_str(),
            with_dan.can_flow_to_them.as_str()
        ),
        ("PSI", "200", "200", "200", "0")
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

    let tie = answers::the_tie(&as_the_plugin(Some(A), answers::tie("bob", "USD")).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        tie,
        crate::api::Tie {
            peer: "bob".into(),
            symbol: "USD".into(),
            shown_to_you: "3".into(),
            shown_by_you: "0".into(),
            you_extend: "0".into(),
            they_extend: "100".into(),
            can_flow_to_you: "97".into(),
            can_flow_to_them: "3".into(),
            your_fee_ppm: 0,
            their_fee_ppm: 250,
            your_forwarding: true,
            their_forwarding: false,
        }
    );
    assert_eq!(
        answers::the_tie(&as_the_plugin(Some(A), answers::tie("carol", "USD")).unwrap()).unwrap(),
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
            entry.id.as_str(),
            entry.kind.as_str(),
            entry.peer.as_str(),
            entry.amount.as_str(),
            entry.to.as_str(),
            entry.from.as_str(),
            entry.memo.as_str()
        ),
        (
            "2",
            crate::api::kind::SHOWN_TO_YOU,
            "bob",
            "3",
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
            .map(|edge| (
                edge.node.id.as_str(),
                edge.node.kind.as_str(),
                edge.node.peer.as_str()
            ))
            .collect::<Vec<_>>(),
        [("1", crate::api::kind::INVITE_SHOWN_BY_YOU, "dan")]
    );
    assert!(!older.page_info.has_next_page && older.page_info.has_previous_page);

    let requests = answers::requests_of(
        &as_the_plugin(Some(A), answers::requests(&Page::first(10))).unwrap(),
        0,
    )
    .unwrap();
    assert_eq!(requests.edges.len(), 1);
    let request = &requests.edges[0].node;
    assert_eq!(
        (
            request.hash.clone(),
            request.symbol.as_str(),
            request.amount.as_str(),
            request.from.as_str(),
            request.used,
            request.revoked,
            request.secret.as_str()
        ),
        (
            crypto::hash_secret(&secret).unwrap(),
            "USD",
            "2.5",
            "bob",
            false,
            false,
            ""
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
            answers::quote("alice", "USD", "2.5", "plugin-quote-01", &secret),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            quote.payee.as_str(),
            quote.symbol.as_str(),
            quote.amount.as_str(),
            quote.fee.as_str(),
            quote.total.as_str(),
            quote.reference.as_str()
        ),
        ("alice", "USD", "2.5", "0", "2.5", "plugin-quote-01")
    );
    assert!(i64::from(quote.expires_at) > f.time());
    f.ok(vec![Wrapper::pack_from(B).pay(
        A,
        quote.symbol.clone(),
        quote.amount.clone(),
        quote.total.clone(),
        quote.encoded_route.clone(),
        quote.reference.clone(),
        "thanks".into(),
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
            answers::quote("alice", "USD", "2.5", "plugin-quote-02", "")
        )
        .unwrap_err()
        .text(),
        INVALID
    );
}

// ---- Upgrade: the rows the live chain's code wrote, read by this code -----

/// (e) The service code the live chain runs today writes rows; then this
/// tree's code is set on `favor` and `favor+1`, with no migration, and
/// every one of those rows is read correctly by the new queries.
///
/// The old code is not in this tree: `FAVOR_TEST_OLD_DIR` names a directory
/// with `favor.wasm` and `r-favor.wasm` taken from the package the live
/// chain was installed from. Without it the test says so and checks nothing.
#[test]
fn rows_written_by_the_live_chains_code_are_read_by_this_code() {
    let Ok(dir) = std::env::var("FAVOR_TEST_OLD_DIR") else {
        println!("SKIPPED: FAVOR_TEST_OLD_DIR is not set (a directory with the live chain's favor.wasm and r-favor.wasm); the upgrade is NOT checked.");
        return;
    };
    let read = |name: &str| {
        std::fs::read(format!("{dir}/{name}"))
            .unwrap_or_else(|error| panic!("{dir}/{name}: {error}"))
    };
    let (old_service, old_queries) = (read("favor.wasm"), read("r-favor.wasm"));
    let new_service: &[u8] = include_bytes!(env!("FAVOR_TEST_SERVICE"));
    let new_queries: &[u8] = include_bytes!(env!("FAVOR_TEST_QUERY_SERVICE"));
    assert_ne!(
        psibase::sha256(&old_service),
        psibase::sha256(new_service),
        "the old code is this tree's"
    );

    let f = Fixture::with_code(&old_service, &old_queries, true);
    f.chain.new_account(INVITE).unwrap();
    // The old query service takes GraphQL text at /graphql: its quotes.
    let old_quote = |payer: AccountNumber,
                     payee: AccountNumber,
                     amount: &str,
                     reference: &str|
     -> Preview {
        let query = format!("{{quote(payee:{},symbol:\"USD\",amount:{},reference:{}){{payee symbol amount total fee reference encodedRoute}}}}", json!(payee), json!(amount), json!(reference));
        let reply: Value = f
            .chain
            .graphql_auth(Wrapper::SERVICE, &query, &f.login(payer))
            .unwrap();
        assert!(reply.get("errors").is_none(), "{reply}");
        serde_json::from_value(reply["data"]["quote"].clone()).unwrap()
    };

    // Good will both ways, each side's own fee and forwarding.
    f.ok(vec![Wrapper::pack_from(A).set_line(
        B,
        "USD".into(),
        "100".into(),
        2500,
        true,
    )]);
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        "USD".into(),
        "40".into(),
        0,
        false,
    )]);
    f.ok(vec![Wrapper::pack_from(C).set_line(
        B,
        "USD".into(),
        "50".into(),
        0,
        true,
    )]);
    // A favor B showed A; B records that A returned part; a favor C showed A, by way of B.
    f.ok(vec![old_quote(A, B, "7", "old-direct-01").action(A)]);
    f.ok(vec![Wrapper::pack_from(B).settle(
        A,
        "USD".into(),
        "2".into(),
        "old-return-01".into(),
    )]);
    f.ok(vec![old_quote(A, C, "3", "old-by-way-01").action(A)]);
    // An invite's favor; a request; a setting.
    f.ok(vec![f.invite_favor(D, A, PSI_200)]);
    let old_time: Value = f
        .chain
        .graphql_auth(Wrapper::SERVICE, "{settings{serverTime}}", &f.login(A))
        .unwrap();
    let old_time: i64 = old_time["data"]["settings"]["serverTime"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let secret = crypto::hex(&[31; 32]);
    f.ok(vec![Wrapper::pack_from(C).create_request(
        crypto::hash_secret(&secret).unwrap(),
        "USD".into(),
        "4".into(),
        old_time + 3600,
        Some(A),
    )]);
    f.ok(vec![Wrapper::pack_from(C).set_receiving(true)]);
    let old_answer: Value = f
        .chain
        .graphql_auth(
            Wrapper::SERVICE,
            "{lines{nodes{peer symbol theyOwe youOwe}}}",
            &f.login(A),
        )
        .unwrap();
    assert_eq!(
        old_answer["data"]["lines"]["nodes"]
            .as_array()
            .map(Vec::len),
        Some(2),
        "the old code's own reading: {old_answer}"
    );

    // THE UPGRADE: new code on both accounts, and nothing else.
    let before = f.snapshot();
    assert_eq!(
        before.iter().map(Vec::len).collect::<Vec<_>>(),
        [3, 9, 2, 3, 1, 1, 1],
        "lines, receipts, counters, payments, keys, preferences, requests"
    );
    for (account, code) in [(Wrapper::SERVICE, new_service), (Q, new_queries)] {
        services::setcode::Wrapper::push_from(&f.chain, account)
            .setCode(account, 0, 0, code.to_vec().into())
            .get()
            .unwrap();
    }
    f.chain.start_block();
    assert!(before == f.snapshot(), "setting the code changed no row");

    // Every line, as each of its two accounts is told it.
    // (By symbol and then by the peer's name, for the comparison: the list's own order is by the peer's number.)
    let people = |user: AccountNumber| {
        let mut nodes = f.field(
            user,
            &format!("{{ people {{ nodes {{ {TIE} }} }} }}"),
            "people",
        )["nodes"]
            .as_array()
            .unwrap()
            .clone();
        nodes.sort_by_key(|node| {
            (
                node["symbol"].as_str().unwrap().to_string(),
                node["peer"].as_str().unwrap().to_string(),
            )
        });
        Value::Array(nodes)
    };
    assert_eq!(
        people(A),
        json!([
            tie_json(
                "dan",
                "PSI",
                ["0", "200", "200", "0", "200", "0"],
                [0, 0],
                [true, true]
            ),
            tie_json(
                "bob",
                "USD",
                ["8", "0", "100", "40", "32", "108"],
                [2500, 0],
                [true, false]
            ),
        ])
    );
    assert_eq!(
        people(B),
        json!([
            tie_json(
                "alice",
                "USD",
                ["0", "8", "40", "100", "108", "32"],
                [0, 2500],
                [false, true]
            ),
            tie_json(
                "carol",
                "USD",
                ["3", "0", "0", "50", "47", "3"],
                [0, 0],
                [true, true]
            ),
        ])
    );
    assert_eq!(
        people(C),
        json!([tie_json(
            "bob",
            "USD",
            ["0", "3", "50", "0", "3", "47"],
            [0, 0],
            [true, true]
        )])
    );
    assert_eq!(
        people(D),
        json!([tie_json(
            "alice",
            "PSI",
            ["200", "0", "0", "200", "0", "200"],
            [0, 0],
            [true, true]
        )])
    );

    // Every receipt, as its owner is told it.
    let s = |text: &str| text.to_string();
    assert_eq!(
        f.told(A),
        [
            (s("SHOWN_TO_YOU"), s("bob"), s("7")),
            (s("RETURNED"), s("bob"), s("2")),
            (s("SHOWN_TO_YOU"), s("carol"), s("3")),
            (s("INVITE_SHOWN_BY_YOU"), s("dan"), s("200"))
        ]
    );
    assert_eq!(
        f.told(B),
        [
            (s("SHOWN_BY_YOU"), s("alice"), s("7")),
            (s("RETURN_RECORDED"), s("alice"), s("2")),
            (s("PASSED_ON"), s(""), s("3"))
        ]
    );
    assert_eq!(f.told(C), [(s("SHOWN_BY_YOU"), s("alice"), s("3"))]);
    assert_eq!(
        f.told(D),
        [(s("INVITE_SHOWN_TO_YOU"), s("alice"), s("200"))]
    );
    assert_eq!(
        f.field(A, "{ history(first: 1) { nodes { id kind symbol peer amount from to received sent earned memo } } }", "history")["nodes"],
        json!([{"id": "1", "kind": "SHOWN_TO_YOU", "symbol": "USD", "peer": "bob", "amount": "7", "from": null, "to": "bob", "received": "0", "sent": "7", "earned": "0", "memo": "private coffee note"}])
    );
    // The request, the setting, the routing key.
    assert_eq!(
        f.field(
            C,
            "{ requests { nodes { hash symbol amount from used revoked } } }",
            "requests"
        )["nodes"],
        json!([{"hash": crypto::hash_secret(&secret).unwrap(), "symbol": "USD", "amount": "4", "from": "alice", "used": false, "revoked": false}])
    );
    assert_eq!(
        f.field(C, "{ settings { requestOnly routingReady } }", "settings"),
        json!({"requestOnly": true, "routingReady": true})
    );
    assert_eq!(
        f.field(A, "{ settings { requestOnly routingReady } }", "settings"),
        json!({"requestOnly": false, "routingReady": true})
    );

    // And the new code goes on from the old rows: the request is used, the
    // newcomer extends good will back and 400 flows back, the references
    // the old code took are still taken, the reserved note is refused.
    let q = f.preview(A, C, "4", "new-on-old-001", Some(&secret));
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.field(C, "{ requests { nodes { used } } }", "requests")["nodes"],
        json!([{"used": true}])
    );
    f.reject(
        vec![Wrapper::pack_from(B).settle(A, "USD".into(), "1".into(), "old-return-01".into())],
        "This payment reference has already been used",
    );
    f.ok(vec![Wrapper::pack_from(D).set_line(
        A,
        "PSI".into(),
        "200".into(),
        0,
        true,
    )]);
    f.unavailable(A, D, "PSI", "401", "over-the-top-1", None);
    let q = f.preview_psi(A, D, "400", "flows-back-001");
    f.reject(
        vec![Wrapper::pack_from(A).pay(
            q.payee,
            q.symbol.clone(),
            q.amount.clone(),
            q.total.clone(),
            q.encoded_route.clone(),
            q.reference.clone(),
            INVITE_MEMO.into(),
        )],
        "This note is reserved for an invite's favor",
    );
    f.ok(vec![q.action(A)]);
    assert_eq!(
        f.tie(D, A, "PSI"),
        tie_json(
            "alice",
            "PSI",
            ["0", "200", "200", "200", "400", "0"],
            [0, 0],
            [true, true]
        )
    );
}
