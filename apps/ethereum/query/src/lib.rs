//! The ETH bridge's query service. What is one account's (its deposits,
//! its withdrawals, what the bridge holds for it) is answered to that
//! account, signed in on this app's own host, and to nobody else; what is
//! the bridge's own (settings, totals, custody keys, the relay, batches
//! without their requests) is answered to anybody. See `graphql.rs`.
//! No transaction construction or account impersonation.
pub mod graphql;
#[psibase::service(name = "ethbridge+1")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;
    use serde_json::{json, Value};
    // Preserve u64 identifiers/amounts through JavaScript JSON consumers.
    // Ordinary small counters remain numbers; values above 2^53-1 are decimal strings.
    fn browser_safe(value: Value) -> Value {
        match value {
            Value::Number(n) if n.as_u64().is_some_and(|n| n > 9_007_199_254_740_991) => {
                Value::String(n.to_string())
            }
            Value::Array(values) => Value::Array(values.into_iter().map(browser_safe).collect()),
            Value::Object(values) => Value::Object(
                values
                    .into_iter()
                    .map(|(key, value)| (key, browser_safe(value)))
                    .collect(),
            ),
            value => value,
        }
    }
    fn reply(status: u16, value: Value) -> Option<HttpReply> {
        let value = browser_safe(value);
        Some(HttpReply {
            status,
            contentType: "application/json".into(),
            body: value.to_string().into_bytes().into(),
            headers: vec![HttpHeader {
                name: "Cache-Control".into(),
                value: "no-store".into(),
            }],
        })
    }
    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "Native HTTP server required"
        );
        let target = request.target.to_string_lossy();
        let (path, _) = target.split_once('?').unwrap_or((&target, ""));
        // Who is asking, for what is one account's own: the session of
        // THIS app's host, and not a request another app's page made
        // through the node (`/proxy/ethbridge/...`).
        let root = psibase::services::http_server::Wrapper::call().rootHost(request.host.clone());
        let own_user = (!request.headers.iter().any(|h| h.matches("X-Psibase-Via"))
            && request
                .host
                .eq_ignore_ascii_case(&format!("ethbridge.{}", root.to_string_lossy())))
        .then_some(user)
        .flatten();
        if request.method == "GET" {
            if let Some(id) = request
                .target
                .to_string_lossy()
                .strip_prefix("/header?hash=")
            {
                if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return reply(400, json!({"error":"Invalid Ethereum hash"}));
                }
                return reply(
                    200,
                    // The relay's row, asked of the relay: another service's
                    // tables are not this one's to open.
                    json!(ethrelay::Wrapper::call().findHeader(id.to_lowercase())),
                );
            }
            // What the bridge holds for the signed-in account, for that
            // account only. (An account's balance is the token service's to
            // say, to that account: nothing here reads one.)
            if path == "/held" {
                let Some(owner) = own_user else {
                    return reply(401, json!({"error":"Sign in to this app"}));
                };
                let config = ethbridge::ConfigTable::read().get_index_pk().get(&())?;
                let units = ethbridge::Wrapper::call().heldFor(owner);
                return reply(
                    200,
                    json!({"owner":owner,"token":config.token,"units":units.to_string()}),
                );
            }
            if path == "/snapshot" {
                return reply(
                    200,
                    json!({"config":ethbridge::ConfigTable::read().get_index_pk().get(&()),"amounts":ethbridge::ConfigTable::read().get_index_pk().get(&()).map(|c|json!({"reserve":c.reserve.to_string(),"liability":c.liability.to_string(),"withdrawal_fee":c.withdrawal_fee.to_string()})),"custody":ethbridge::CustodyTable::read().get_index_pk().iter().take(3).collect::<Vec<_>>(),"relay":ethrelay::Wrapper::call().findState(),"depositSelector":"13765838","vaultCodeHash":ethbridge::VAULT_CODE_HASH.trim(),"now":psibase::services::transact::Wrapper::call().currentBlock().time.floor::<psibase::psio::time::Seconds>().ticks()}),
                );
            }
            // There is no REST list and no REST row: the lists the legacy
            // page read here (`/deposits`, `/withdrawals`, `/batches`,
            // `/deposit?id=`) answered anybody with every account's rows.
            // GraphQL below answers an account its own.
        }
        // What a client plugin reads: one root for both doors (pql packed,
        // GraphQL as text).
        let root = crate::graphql::Query { user: own_user };
        None.or_else(|| serve_pql(&request, &root))
            .or_else(|| serve_graphql(&request, root))
            .or_else(|| serve_graphiql(&request))
            .or_else(|| serve_action_templates::<ethbridge::Wrapper>(&request))
            .or_else(|| serve_pack_action::<ethbridge::Wrapper>(&request))
            .or_else(|| serve_action_templates::<ethrelay::Wrapper>(&request))
            .or_else(|| serve_pack_action::<ethrelay::Wrapper>(&request))
            // Last, the app's folder: its pages (under site/), and its
            // plugin, terminal view, listing and schemas from their places.
            .or_else(|| serve_site(&request, "site"))
    }
}
