//! The query service executes in a read-only fork. Compile the same PQL
//! against the schema it publishes, with the exact network scalar handlers.
use super::*;
use psibase::{HttpReply, HttpRequest, ServerWrapper, ServiceWrapper};
use psio::graphql::{self, service::Published};
use std::rc::Rc;

// Raw host requests from the broker. The pinned Accounts module is from
// before its PQL endpoint, so clients must use its legacy text route.
#[cfg(feature = "live")]
pub fn serve(
    vm: &Rc<Runtime>,
    state: &Chain,
    service: &str,
    user: Option<Account>,
    path: &str,
    body: Vec<u8>,
    trace: &mut Vec<String>,
) -> R<(u16, Vec<u8>)> {
    let reply = match path {
        "/pql-schema" | "/pql" if service == "accounts" => return Ok((404, Vec::new())),
        "/pql-schema" if body.is_empty() => request(vm, state, service, user, None, trace)?,
        "/pql" => request(vm, state, service, user, Some(body), trace)?,
        "/graphql" => {
            let text = std::str::from_utf8(&body).map_err(err)?;
            limit(text, 16384, 128)?;
            if service != "accounts" {
                return Ok((
                    200,
                    compile_and_read(vm, state, service, user, text, trace)?.into_bytes(),
                ));
            }
            request(vm, state, service, user, Some(body), trace)?
        }
        _ => return Err("Unsupported RPC path".into()),
    };
    Ok((reply.status, reply.body))
}

fn limit(text: &str, bytes: usize, nodes: usize) -> R<()> {
    if text.len() > bytes
        || text
            .bytes()
            .filter(|b| matches!(b, b'{' | b'(' | b'['))
            .count()
            > nodes
    {
        return Err("Use a shorter PQL query".into());
    }
    Ok(())
}

fn request(
    vm: &Rc<Runtime>,
    state: &Chain,
    service: &str,
    user: Option<Account>,
    body: Option<Vec<u8>>,
    trace: &mut Vec<String>,
) -> R<HttpReply> {
    let (method, path, content) = match (service, body.is_some()) {
        ("accounts", true) => ("POST", "/graphql", "application/graphql"),
        (_, true) => ("POST", "/pql", "application/octet-stream"),
        (_, false) => ("GET", "/pql-schema", ""),
    };
    let request_bytes = body.as_ref().map_or(0, Vec::len);
    let req = HttpRequest {
        host: format!("{service}.psibase.io"),
        method: method.into(),
        target: path.into(),
        contentType: content.into(),
        headers: vec![],
        body: body.unwrap_or_default(),
    };
    let action = ServerWrapper::pack_from_to(
        psibase::services::http_server::SERVICE,
        Account::from_exact(&format!("{service}+1")).map_err(err)?,
    )
    .serveSys(req, None, user);
    let mut fork = state.clone();
    let call = vm.transact(&mut fork, &[action])?;
    if let Some(reason) = call.rejected {
        return Err(format!("{service} RPC refused: {reason}"));
    }
    if state.rows != fork.rows || !call.events.is_empty() {
        return Err("RPC changed chain state".into());
    }
    trace.extend(call.trace);
    let reply = psio::from_pssz::<Option<HttpReply>>(&call.rets[0])
        .map_err(err)?
        .ok_or_else(|| "Missing RPC response".to_owned())?;
    let kind = match path {
        "/pql" => "pql",
        "/pql-schema" => "schema",
        _ => "graphql",
    };
    vm.meter.borrow_mut().queries.push((
        format!("{service}+1 {kind}"),
        request_bytes,
        reply.body.len(),
    ));
    Ok(reply)
}

fn compile_and_read(
    vm: &Rc<Runtime>,
    state: &Chain,
    service: &str,
    user: Option<Account>,
    text: &str,
    trace: &mut Vec<String>,
) -> R<String> {
    let mut fetch = |body| {
        let reply = request(vm, state, service, user, body, trace)?;
        if reply.status != 200 {
            return Err(format!("{service} RPC HTTP {}", reply.status));
        }
        Ok(reply.body)
    };
    let schema = Published::from_bytes(&fetch(None)?).map_err(err)?.schema;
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
    let reply = fetch(Some(bytes))?;
    q.response_json(&schema, Some(&handlers), &reply)
        .map_err(err)
}

pub fn pql(
    vm: &Rc<Runtime>,
    state: &Chain,
    user: Account,
    text: &str,
    trace: &mut Vec<String>,
) -> R<Value> {
    limit(text, 4096, 40)?;
    let decoded = compile_and_read(vm, state, "tickets", Some(user), text, trace)?;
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
