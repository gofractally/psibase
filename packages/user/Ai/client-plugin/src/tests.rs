use super::*;

const REQ: &str =
    r#"{"purpose":"Play one turn","provider":"local","format":"chat","input":{"messages":[]}}"#;
fn station(provider: &str) -> Station {
    let mut s = Station::from_config(
        &json!({"model":"fixture","provider":provider,"origin":"http://localhost:9043"}),
    )
    .unwrap();
    s.id = "active".into();
    s.version = "test-version".into();
    s
}
fn online() -> Board {
    Board {
        user: "alice".into(),
        station: Some(station("local")),
        ..Board::default()
    }
}
fn prompt(b: &mut Board, app: &str, req: &str) -> String {
    let Accepted::Prompt(key) = b.submit(app.into(), req.into(), 1).unwrap() else {
        panic!("Missing prompt")
    };
    key
}
fn allow(b: &mut Board, calls: u32) {
    let key = prompt(b, "game", REQ);
    b.decide(&key, calls, 300, 2).unwrap();
    assert!(b.decide(&key, calls, 300, 3).is_err());
}
fn queue(b: &mut Board) -> String {
    let Accepted::Job(key) = b.submit("game".into(), REQ.into(), 3).unwrap() else {
        panic!("Missing job")
    };
    key
}
#[test]
fn restrictions_and_denial() {
    let mut b = online();
    for altered in [
        REQ.replace("local", "openai"),
        REQ.replace("chat", "responses"),
        REQ.replace("Play one turn", ""),
        REQ.replace("messages\":[]", "model\":\"other\""),
        "x".repeat(LIMIT + 1),
    ] {
        assert!(b.submit("game".into(), altered, 1).is_err());
    }
    allow(&mut b, 0);
    assert!(b.submit("game".into(), REQ.into(), 3).is_err());
    prompt(&mut b, "editor", REQ);
    b.forget("game");
    prompt(&mut b, "game", REQ);
}

#[test]
fn separate_scopes_quota_and_replay() {
    let mut b = online();
    allow(&mut b, 1);
    for altered in [
        REQ.replace("turn", "game"),
        REQ.replace("\"messages\"", "\"tools\":[],\"messages\""),
        REQ.replace("[]", r#"[{"image_url":"data:image/png;base64,QQ=="}]"#),
    ] {
        prompt(&mut b, "game", &altered);
    }
    prompt(&mut b, "editor", REQ);
    let job = queue(&mut b);
    b.cleanup("alice", 4);
    prompt(&mut b, "game", REQ);
    assert!(b.take("editor", &job, 5).is_err());
    let call = b.take("game", &job, 6).unwrap().unwrap();
    assert_eq!(call.path, "/v1/chat/completions");
    assert_eq!(
        parse(&call.body).unwrap(),
        json!({"messages":[],"model":"fixture","max_tokens":4096})
    );
    assert!(b.take("game", &job, 7).unwrap().is_none());
    assert!(b.drop_job("editor", &job).is_err());
    assert!(b.drop_job("game", &job).unwrap());
    assert!(b.drop_job("game", &job).is_err());
    assert!(b.take("game", &job, 8).is_err());
}
#[test]
fn revocation_in_flight_and_session_boundaries() {
    let mut b = online();
    allow(&mut b, 12);
    let running = queue(&mut b);
    let waiting = queue(&mut b);
    b.take("game", &running, 8).unwrap();
    assert_eq!(b.forget("game"), [running.clone()]);
    assert!(b.drop_job("game", &running).is_err());
    assert!(b.take("game", &waiting, 10).is_err());
    allow(&mut b, 12);
    let _ = queue(&mut b);
    b.cleanup("bob", 10);
    assert!(b.grants.is_empty() && b.jobs.is_empty() && b.provider().is_err());
}
#[test]
fn no_page_heartbeat_or_permission_persistence() {
    let mut b = online();
    allow(&mut b, 12);
    b.cleanup("alice", 2 * MINUTE);
    assert!(b.provider().is_ok());
    assert_eq!(b.grants.len(), 1);
    b.cleanup("alice", 2 * 60 * MINUTE);
    assert!(b.grants.is_empty());
    assert!(b.provider().is_ok());
    let mut fresh = Board::default();
    fresh.sync(b.station);
    prompt(&mut fresh, "game", REQ);
}
#[test]
fn expiration_and_backpressure() {
    let mut b = online();
    allow(&mut b, 12);
    for _ in 0..4 {
        queue(&mut b);
    }
    assert!(b.submit("game".into(), REQ.into(), 4).is_err());
    let key = prompt(&mut b, "editor", REQ);
    assert!(b.decide(&key, 900, 300, 4).is_err());
    assert!(b.decide(&key, 12, 300, 10 * MINUTE).is_err());
    b.cleanup("alice", 6 * MINUTE);
    assert!(b.jobs.is_empty() && b.grants.is_empty());
}
#[test]
fn changes_invalidate_access_even_for_the_same_user() {
    for replaced in 0..4 {
        let mut b = online();
        allow(&mut b, 12);
        let job = queue(&mut b);
        let ask = prompt(&mut b, "editor", REQ);
        let mut another = b.station.clone().unwrap();
        match replaced {
            0 => another.id = "replacement".into(),
            1 => another.version = "replacement".into(),
            2 => another.model = "different".into(),
            _ => another.connected = false,
        }
        b.sync(Some(another));
        assert!(b.take("game", &job, 4).is_err());
        assert!(b.decide(&ask, 12, 300, 5).is_err());
        assert!(b.grants.is_empty());
    }
}
#[test]
fn waiting_requests_must_start_before_approval_expires() {
    let mut b = online();
    let key = prompt(&mut b, "game", REQ);
    b.decide(&key, 12, 60, 2).unwrap();
    let first = queue(&mut b);
    let waiting = queue(&mut b);
    assert!(b.take("game", &first, 5).unwrap().is_some());
    b.cleanup("alice", MINUTE + 3);
    assert!(b.take("game", &waiting, MINUTE + 3).is_err());
    assert!(b.drop_job("game", &first).unwrap());
}
#[test]
fn provider_destinations_and_vault_policy() {
    let o = station("openai");
    assert_eq!(o.origin, OPENAI);
    let p = o.policy();
    assert_eq!(p["auth"], "bearer");
    assert_eq!(
        p["routes"],
        json!([{"method":"POST","path":"/v1/chat/completions"},{"method":"POST","path":"/v1/responses"}])
    );
    let local = station("local");
    assert_eq!(local.policy()["auth"], "none");
    assert_eq!(local.policy()["routes"].as_array().unwrap().len(), 1);
    let mut status = json!({"ready":true,"policy":p,"version":"one"});
    assert!(o.matches(&status));
    assert!(!local.matches(&status));
    status["policy"]["delegated"] = json!(false);
    assert!(!o.matches(&status));
    for url in [
        "https://other.org",
        "http://localhost:80/other",
        "http://localhost:3333@other.com",
        "http://127.0.0.1:0",
        "http://[::1]:9000",
        "http://localhost:65536",
    ] {
        assert!(
            Station::from_config(&json!({"provider":"local","model":"local","origin":url}))
                .is_err()
        );
    }
}
#[test]
fn native_functions_and_bounded_output_without_remote_references() {
    let s = station("openai");
    let mut req = json!({"purpose":"Debug","format":"responses","provider":"openai","input":{"input":"test","tools":[{"type":"function","name":"debug","parameters":{"type":"object"}}]}});
    let scope = Scope::new("pside".into(), &req, &s).unwrap();
    assert!(scope.tools);
    let body = parse(&provider::payload(&req["input"], &s, &scope).unwrap()).unwrap();
    assert_eq!(body["max_output_tokens"], 4096);
    assert_eq!(body["store"], false);
    assert_eq!(body["tools"], req["input"]["tools"]);
    for bad in [
        json!({"input":"x","conversation":"test"}),
        json!({"input":"x","previous_response_id":"test"}),
        json!({"input":"x","store":true}),
        json!({"input":"x","stream":true}),
        json!({"input":"x","max_output_tokens":200000}),
        json!({"input":"x","tools":[{"type":"web_search"}]}),
        json!({"input":"x","tools":[{"type":"mcp"}]}),
        json!({"input":[{"type":"item_reference","id":"item"}]}),
        json!({"input":[{"type":"message","content":[{"file_id":"xyz"}]}]}),
        json!({"input":[{"type":"message","content":[{"image_url":"https://example.org/x"}]}]}),
        json!({"input":[{"image_url":{"url":"file://x"}}]}),
        json!({"input":"x","headers":{"Authorization":"Bearer xx"}}),
        json!({"input":"x","base_url":"https://other.org"}),
    ] {
        req["input"] = bad;
        assert!(provider::payload(&req["input"], &s, &scope).is_err());
    }
}
#[test]
fn provider_error_and_incomplete_response_are_sanitized() {
    assert!(provider::answer(200, "{}".into()).is_ok());
    for (status, body) in [
        (401, "redacted"),
        (500, "redacted"),
        (200, "redacted"),
        (200, "{\"error\":\"redacted\"}"),
    ] {
        let e = provider::answer(status, body.into()).unwrap_err();
        assert!(!e.to_string().contains("redacted"));
    }
}

#[test]
fn pinned_connection_rejects_provider_replacement() {
    let selected = station("local");
    let mut request: Value = serde_json::from_str(REQ).unwrap();
    request["connection"] = selected.config()["connection"].clone();
    assert!(Scope::new("pside".into(), &request, &selected).is_ok());
    request["connection"] = json!("old");
    assert!(Scope::new("pside".into(), &request, &selected).is_err());
}
