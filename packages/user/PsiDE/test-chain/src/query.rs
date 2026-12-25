//! The query service executes in a read-only fork. Compile the same PQL
//! against the schema it publishes, with the exact network scalar handlers.
use super::*;
use psibase::{HttpReply, HttpRequest, ServerWrapper, ServiceWrapper};
use psio::graphql::{self, service::Published};
use std::rc::Rc;
fn request(
    vm: &Rc<Runtime>,
    state: &Chain,
    user: Account,
    body: Option<Vec<u8>>,
    trace: &mut Vec<String>,
) -> R<Vec<u8>> {
    let (method, path) = if body.is_some() {
        ("POST", "/pql")
    } else {
        ("GET", "/pql-schema")
    };
    let req = HttpRequest {
        host: "tickets.psibase.io".into(),
        method: method.into(),
        target: path.into(),
        contentType: if body.is_some() {
            "application/octet-stream".into()
        } else {
            String::new()
        },
        headers: vec![],
        body: body.unwrap_or_default(),
    };
    let action = ServerWrapper::pack_from_to(
        psibase::services::http_server::SERVICE,
        account!("tickets+1"),
    )
    .serveSys(req, None, Some(user));
    let mut fork = state.clone();
    let call = vm.transact(&mut fork, &[action])?;
    if let Some(reason) = call.rejected {
        return Err(format!("RPC refused: {reason}"));
    }
    if state.rows != fork.rows || !call.events.is_empty() {
        return Err("RPC changed chain state".into());
    }
    trace.extend(call.trace);
    let reply = psio::from_pssz::<Option<HttpReply>>(&call.rets[0])
        .map_err(err)?
        .ok_or("Missing RPC response")?;
    if reply.status != 200 {
        return Err(format!("Tickets RPC {} HTTP {}", path, reply.status));
    }
    Ok(reply.body)
}
pub fn pql(
    vm: &Rc<Runtime>,
    state: &Chain,
    user: Account,
    text: &str,
    trace: &mut Vec<String>,
) -> R<Value> {
    if text.len() > 4096
        || text
            .bytes()
            .filter(|b| matches!(b, b'{' | b'(' | b'['))
            .count()
            > 40
    {
        return Err("Use a shorter PQL query".into());
    }
    let schema = Published::from_bytes(&request(vm, state, user, None, trace)?)
        .map_err(err)?
        .schema;
    let handlers = psibase::schema_handlers();
    let q = graphql::Query::new(
        &schema,
        text,
        None,
        &graphql::Variables::default(),
        Some(&handlers),
    )
    .map_err(|e| e.message)?;
    let bytes = graphql::service::request(&q).map_err(err)?;
    let reply = request(vm, state, user, Some(bytes), trace)?;
    let decoded = q
        .response_json(&schema, Some(&handlers), &reply)
        .map_err(err)?;
    let answer: Value = serde_json::from_str(&decoded).map_err(err)?;
    if let Some(errors) = answer.get("errors") {
        return Err(format!("PQL error: {errors}"));
    }
    answer
        .get("data")
        .cloned()
        .ok_or_else(|| "Missing PQL answer".to_string())
}

// Use the real Tickets scanner to recover the claim from the 72 optical
// bytes. Compare it with the reference and feed it to the live verifier Wasm.
pub fn evidence(
    vm: &Rc<Runtime>,
    state: &Chain,
    user: Account,
    raw: &str,
    trace: &mut Vec<String>,
) -> R<pass::Evidence> {
    let qr =
        pass::Presentation::decode(&hex(raw).map_err(err)?).map_err(|e| e.message().to_string())?;
    if qr.issued != state.clock {
        return Err("Wrong fixture presentation time".into());
    }
    let response = pql(
        vm,
        state,
        user,
        &format!(
            "{{ scan(event:1,id:{}) {{ id key context used eligible }} }}",
            qr.id
        ),
        trace,
    )?;
    let s = &response["scan"];
    let scan = tickets_core::Scan {
        event: 1,
        revision: 0,
        id: serde_json::from_value(s["id"].clone()).map_err(err)?,
        key: serde_json::from_value(s["key"].clone()).map_err(err)?,
        context: serde_json::from_value(s["context"].clone()).map_err(err)?,
        used: serde_json::from_value(s["used"].clone()).map_err(err)?,
        eligible: serde_json::from_value(s["eligible"].clone()).map_err(err)?,
    };
    qr.evidence(1, &scan).map_err(|e| e.message().to_string())
}
