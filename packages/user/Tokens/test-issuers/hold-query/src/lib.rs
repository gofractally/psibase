//! THE QUERY SERVICE OF A TRUSTEE (`ti-hold+1`), as an escrow service's
//! would be: it reads, from tokens, the rows of the addresses its parent
//! is the trustee of and their stored transfers (memo and data included),
//! to serve them under its own check. Here it serves them to anybody: it
//! is a test's probe. `trustee` is a parameter so that a test can also ask
//! it about a trustee that is NOT its parent, which tokens refuses.
//!
//! - `GET /held?trustee=T&limit=N[&token=..&beneficiary=..&kind=..&tag=..]`
//!   (the last four: the row to start after)
//! - `GET /events?trustee=T&after=ROW&limit=N[&token=..&kind=..&tag=..]`
//! - `GET /escrow?token=K&trustee=T&beneficiary=B&kind=..[&tag=..]`
//!
//! BOTH QUERY DOORS, AND A SCHEMA THAT LACKS A FIELD. It also answers
//! `/graphql` (text, itself) and `/pql` (with `/pql-schema`) from one
//! root, as a service on its way from text to pql does, and one field
//! (`textOnly`) is `#[pql(skip)]`: in its own text door and NOT in the
//! schema it publishes. That is what Tokens' own query service was before
//! it answered pql only (`history`, `tokenHistory`, `accepted`), and what
//! the hosts and the node's virtual `/graphql` must not mistake for a
//! service that has no such field (tests.rs:
//! `a_field_only_the_services_own_text_door_has_is_answered_by_it`).
#![allow(non_snake_case)]

/// The root of the two doors.
#[derive(Default)]
pub struct Doors;

#[psio::graphql_object]
#[async_graphql::Object]
impl Doors {
    /// In the published schema and in the text door.
    async fn both(&self, n: u32) -> u32 {
        n + 1
    }
    /// In the text door only.
    #[pql(skip)]
    async fn textOnly(&self, n: u32) -> u32 {
        n + 2
    }
}

#[psibase::service(name = "ti-hold+1", query = "crate::Doors")]
mod service {
    use psibase::*;
    use std::collections::HashMap;

    fn account(q: &HashMap<String, String>, name: &str) -> AccountNumber {
        AccountNumber::from_exact(q.get(name).map_or("", |s| s.as_str()))
            .unwrap_or(AccountNumber::new(0))
    }
    fn number<T: std::str::FromStr>(q: &HashMap<String, String>, name: &str) -> Option<T> {
        q.get(name).and_then(|s| s.parse().ok())
    }
    /// A transfer as this test service writes it.
    fn transfer_json(t: &r_tokens::TransferRecord) -> serde_json::Value {
        let address = |a: &psibase::services::tokens::Address| {
            serde_json::json!({
                "trustee": a.trustee.to_string(), "beneficiary": a.beneficiary.to_string(),
                "kind": a.kind.0, "tag": a.tag.0.to_string(),
            })
        };
        serde_json::json!({
            "seq": t.seq.0.to_string(), "token": t.token_id, "from": address(&t.from), "to": address(&t.to),
            "amount": t.amount, "flags": t.flags.0, "by": t.by.to_string(), "memo": t.memo, "data": t.data,
        })
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if matches!(request.path().as_ref(), "/graphql" | "/pql" | "/pql-schema") {
            return serve_pql(&request, &crate::Doors)
                .or_else(|| serve_graphql(&request, crate::Doors));
        }
        let q = request.query();
        let trustee = account(&q, "trustee");
        let limit = number(&q, "limit").unwrap_or(100u32);
        let body = match request.path().as_ref() {
            "/held" => {
                let after = number::<u32>(&q, "token").map(|token_id| r_tokens::HeldKey {
                    token_id,
                    beneficiary: account(&q, "beneficiary"),
                    kind: tokens::Kind(number(&q, "kind").unwrap_or(0)),
                    tag: tokens::Tag(number(&q, "tag").unwrap_or(0)),
                });
                let page = r_tokens::Wrapper::call().heldBy(trustee, after, limit);
                let rows: Vec<serde_json::Value> = page
                    .rows
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "token": r.token_id, "beneficiary": r.beneficiary.to_string(), "kind": r.kind,
                            "tag": r.tag.0.to_string(), "amount": r.amount, "terms": r.terms, "orders": r.orders,
                        })
                    })
                    .collect();
                serde_json::json!({ "rows": rows, "more": page.more }).to_string()
            }
            // The trustee's own transfers after a number, ascending
            // (`transfersIn`), with the filters a caller may give.
            "/transfers" => {
                let page = r_tokens::Wrapper::call().transfersIn(
                    trustee,
                    number(&q, "token"),
                    q.get("counterparty").map(|_| account(&q, "counterparty")),
                    number(&q, "kind").map(tokens::Kind),
                    number(&q, "tagprefix"),
                    tokens::Seq(number(&q, "after").unwrap_or(0)),
                    limit,
                );
                let rows: Vec<serde_json::Value> =
                    page.transfers.iter().map(transfer_json).collect();
                serde_json::json!({ "transfers": rows, "last": page.last.0.to_string(), "more": page.more })
                    .to_string()
            }
            // The trustee's transfers by their numbers (`transfersOf`):
            // `seqs` is the numbers, separated by commas.
            "/transfer" => {
                let seqs: Vec<tokens::Seq> = q
                    .get("seqs")
                    .map_or("", |s| s.as_str())
                    .split(',')
                    .filter_map(|n| n.parse().ok().map(tokens::Seq))
                    .collect();
                let found = r_tokens::Wrapper::call().transfersOf(trustee, seqs);
                let rows: Vec<serde_json::Value> = found
                    .iter()
                    .map(|t| t.as_ref().map_or(serde_json::Value::Null, transfer_json))
                    .collect();
                serde_json::Value::Array(rows).to_string()
            }
            "/escrow" => {
                let address = tokens::Address {
                    trustee,
                    beneficiary: account(&q, "beneficiary"),
                    kind: tokens::Kind(number(&q, "kind").unwrap_or(0)),
                    tag: tokens::Tag(number(&q, "tag").unwrap_or(0)),
                };
                let amount =
                    tokens::Wrapper::call().getEscrow(number(&q, "token").unwrap_or(0), address);
                amount.amount.value.to_string()
            }
            _ => return None,
        };
        Some(HttpReply {
            status: 200,
            contentType: "application/json".into(),
            body: body.into_bytes().into(),
            headers: vec![],
        })
    }
}
