//! THE QUERY SERVICE OF A TRUSTEE (`t2-hold+1`), as an escrow service's
//! would be: it reads, from tokens2, the rows of the addresses its parent
//! is the trustee of and their stored transfers (memo and data included),
//! to serve them under its own check. Here it serves them to anybody: it
//! is a test's probe. `trustee` is a parameter so that a test can also ask
//! it about a trustee that is NOT its parent, which tokens2 refuses.
//!
//! - `GET /held?trustee=T&limit=N[&token=..&beneficiary=..&kind=..&tag=..]`
//!   (the last four: the row to start after)
//! - `GET /events?trustee=T&after=ROW&limit=N[&token=..&kind=..&tag=..]`
//! - `GET /escrow?token=K&trustee=T&beneficiary=B&kind=..[&tag=..]`
#![allow(non_snake_case)]

#[psibase::service(name = "t2-hold+1")]
mod service {
    use psibase::*;
    use std::collections::HashMap;

    fn account(q: &HashMap<String, String>, name: &str) -> AccountNumber {
        AccountNumber::from_exact(q.get(name).map_or("", |s| s.as_str())).unwrap_or(AccountNumber::new(0))
    }
    fn number<T: std::str::FromStr>(q: &HashMap<String, String>, name: &str) -> Option<T> {
        q.get(name).and_then(|s| s.parse().ok())
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        let q = request.query();
        let trustee = account(&q, "trustee");
        let limit = number(&q, "limit").unwrap_or(100u32);
        let body = match request.path().as_ref() {
            "/held" => {
                let after = number::<u32>(&q, "token").map(|token_id| r_tokens2::HeldKey {
                    token_id,
                    beneficiary: account(&q, "beneficiary"),
                    kind: number(&q, "kind").unwrap_or(0),
                    tag: q.get("tag").cloned().unwrap_or_default(),
                });
                let page = r_tokens2::Wrapper::call().heldBy(trustee, after, limit);
                let rows: Vec<serde_json::Value> = page
                    .rows
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "token": r.token_id, "beneficiary": r.beneficiary.to_string(), "kind": r.kind,
                            "tag": r.tag, "amount": r.amount, "terms": r.terms, "orders": r.orders,
                        })
                    })
                    .collect();
                serde_json::json!({ "rows": rows, "more": page.more }).to_string()
            }
            "/events" => r_tokens2::Wrapper::call().eventsOf(
                trustee,
                number(&q, "token"),
                number(&q, "kind"),
                q.get("tag").cloned(),
                number(&q, "after").unwrap_or(0),
                limit,
            ),
            "/escrow" => {
                let address = tokens2::Address {
                    trustee,
                    beneficiary: account(&q, "beneficiary"),
                    kind: number(&q, "kind").unwrap_or(0),
                    tag: q.get("tag").cloned().unwrap_or_default(),
                };
                let amount = tokens2::Wrapper::call().getEscrow(number(&q, "token").unwrap_or(0), address);
                amount.amount.value.to_string()
            }
            _ => return None,
        };
        Some(HttpReply { status: 200, contentType: "application/json".into(), body: body.into_bytes().into(), headers: vec![] })
    }
}
