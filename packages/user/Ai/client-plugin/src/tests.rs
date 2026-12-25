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
fn shared(station: Station) -> Catalog {
    Catalog {
        models: vec![catalog::Model {
            station,
            apps: vec!["game".into(), "editor".into()],
        }],
    }
}
fn online() -> Board {
    Board {
        user: "alice".into(),
        catalog: shared(station("local")),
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
    assert_eq!(b.forget("game"), [("local".into(), running.clone())]);
    assert!(b.drop_job("game", &running).is_err());
    assert!(b.take("game", &waiting, 10).is_err());
    allow(&mut b, 12);
    let _ = queue(&mut b);
    b.cleanup("bob", 10);
    assert!(b.grants.is_empty() && b.jobs.is_empty() && b.catalog.models.is_empty());
}
#[test]
fn no_page_heartbeat_or_permission_persistence() {
    let mut b = online();
    allow(&mut b, 12);
    b.cleanup("alice", 2 * MINUTE);
    assert!(!b.catalog.models.is_empty());
    assert_eq!(b.grants.len(), 1);
    b.cleanup("alice", 2 * 60 * MINUTE);
    assert!(b.grants.is_empty());
    assert!(!b.catalog.models.is_empty());
    let mut fresh = Board::default();
    fresh.sync(b.catalog);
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
        let mut another = b.catalog.get("active").unwrap().clone();
        match replaced {
            0 => another.id = "replacement".into(),
            1 => another.version = "replacement".into(),
            2 => another.model = "different".into(),
            _ => another.connected = false,
        }
        b.sync(shared(another));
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
        json!([{"method":"POST","path":"/v1/chat/completions"},{"method":"POST","path":"/v1/responses"},{"method":"GET","path":"/v1/models"}])
    );
    let local = station("local");
    assert_eq!(local.policy()["auth"], "none");
    assert_eq!(local.policy()["routes"].as_array().unwrap().len(), 2);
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

#[test]
fn metered_jobs_serialize_and_debit_exactly_once() {
    let mut b = online();
    let approval = prompt(&mut b, "game", REQ);
    assert!(b.authorize(&approval, 12, 300, 100_000_001, 2).is_err());
    b.authorize(&approval, 12, 300, 500, 2).unwrap();
    let first = queue(&mut b);
    assert!(b.submit("game".into(), REQ.into(), 4).is_err());
    let task = b.take("game", &first, 5).unwrap().unwrap();
    assert_eq!(parse(&task.body).unwrap()["max_tokens"], 500);
    assert!(b.submit("game".into(), REQ.into(), 6).is_err());
    let counts = Some(Counts {
        input: 300,
        output: 75,
    });
    assert!(b.finish("editor", &first, counts).is_err());
    assert!(b.finish("game", &first, counts).unwrap());
    assert!(b.finish("game", &first, counts).is_err());
    let second = queue(&mut b);
    let task = b.take("game", &second, 7).unwrap().unwrap();
    assert_eq!(parse(&task.body).unwrap()["max_tokens"], 125);
    b.finish(
        "game",
        &second,
        Some(Counts {
            input: 140,
            output: 35,
        }),
    )
    .unwrap();
    assert!(b.submit("game".into(), REQ.into(), 8).is_err());
    let totals = b.usage.values().next().unwrap().fields();
    assert_eq!(
        totals,
        json!({"calls":2,"inputTokens":440,"outputTokens":110,"unreported":0})
    );
    prompt(&mut b, "editor", REQ);
    b.forget("game");
    assert_eq!(b.usage.len(), 1);
    b.sync(shared(station("grok")));
    assert_eq!(b.usage.len(), 1);
    b.cleanup("bob", 10);
    assert!(b.usage.is_empty());
}

#[test]
fn unknown_usage_blocks_only_metered_calls_and_queued_cancellation_costs_no_tokens() {
    for limit in [0, 500] {
        let mut b = online();
        let key = prompt(&mut b, "game", REQ);
        b.authorize(&key, 12, 300, limit, 2).unwrap();
        let queued = queue(&mut b);
        assert!(!b.drop_job("game", &queued).unwrap());
        assert!(b.usage.is_empty());
        let running = queue(&mut b);
        b.take("game", &running, 7).unwrap();
        b.drop_job("game", &running).unwrap();
        assert_eq!(b.usage.values().next().unwrap().unreported, 1);
        assert_eq!(b.submit("game".into(), REQ.into(), 9).is_ok(), limit == 0);
    }
}

#[test]
fn distinct_provider_keys_and_routes_never_follow_callers() {
    let mut names = std::collections::BTreeSet::new();
    for (provider, origin, path, auth) in [
        (
            "claude",
            "https://api.anthropic.com",
            "/v1/messages",
            "x-api-key",
        ),
        (
            "gemini",
            "https://generativelanguage.googleapis.com",
            "/v1beta/openai/chat/completions",
            "bearer",
        ),
        ("grok", "https://api.x.ai", "/v1/chat/completions", "bearer"),
        ("openai", OPENAI, "/v1/chat/completions", "bearer"),
    ] {
        let s = station(provider);
        assert!(names.insert(slot(provider).unwrap()));
        assert_eq!(s.origin, origin);
        assert_eq!(s.route("chat"), path);
        assert_eq!(s.policy()["auth"], auth);
        let mut reply = json!({"ready":true,"policy":s.policy()});
        reply["policy"]["routes"][0]["prefix"] = json!(true);
        assert!(!s.matches(&reply));
        let input =
            json!({"messages":[{"role":"user","content":"Hi"}],"max_completion_tokens":256});
        let req = json!({"purpose":"ask","format":"chat","provider":provider,"input":input});
        let scope = Scope::new("game".into(), &req, &s).unwrap();
        let body = provider::payload(&input, &s, &scope).unwrap();
        let bounded = parse(&provider::cap(body, Some(1024)).unwrap()).unwrap();
        assert_eq!(
            bounded[if matches!(provider, "openai" | "grok") {
                "max_completion_tokens"
            } else {
                "max_tokens"
            }],
            256
        );
    }
    assert!(names.insert(slot("local").unwrap()));
    assert!(slot("other").is_err());
}

#[test]
fn models_start_private_and_each_caller_has_an_independent_list() {
    let mut c = Catalog::default();
    let first = station("local");
    c.add(first.clone()).unwrap();
    let mut second = first.clone();
    second.id = "other".into();
    second.model = "another".into();
    c.add(second.clone()).unwrap();
    let mut third = station("claude");
    third.id = "cloud".into();
    c.add(third.clone()).unwrap();
    let mut r = parse(REQ).unwrap();
    assert!(c.select("editor", &r).is_err());
    c.set_share("editor", &[first.id.clone(), second.id.clone()])
        .unwrap();
    c.set_share("game", &[third.id.clone()]).unwrap();
    assert_eq!(c.shared("game").count(), 1);
    assert_eq!(c.shared("editor").count(), 2);
    assert_eq!(c.shared("other").count(), 0);
    assert!(c.select("editor", &r).is_err()); // Ambiguous within the provider.
    r["connection"] = json!("other");
    assert_eq!(c.select("editor", &r).unwrap().model, "another");
    r["input"]["model"] = json!("fixture");
    assert!(c.select("editor", &r).is_err());
    r["connection"] = json!("active");
    assert!(c.select("game", &r).is_err());
    r["provider"] = json!("claude");
    r["connection"] = json!("cloud");
    assert!(c.select("editor", &r).is_err());
    assert_eq!(c.select("game", &r).unwrap().provider, "claude");
    assert!(c.set_share("editor", &["forged".into()]).is_err());
    assert_eq!(c.shared("editor").count(), 2);
    let public = catalog::describe(
        &first,
        &json!({"ready":true,"policy":first.policy(),"version":first.version}),
        false,
    );
    assert_eq!(public["ready"], true);
    for field in ["origin", "apps", "version", "policy", "id"] {
        assert!(public.get(field).is_none());
    }
}

#[test]
fn revoking_one_share_drops_its_jobs_and_preserves_other_model_budgets() {
    let mut b = online();
    let mut catalog = b.catalog.clone();
    let mut other = station("local");
    other.model = "second".into();
    other.id = "another".into();
    catalog.add(other.clone()).unwrap();
    catalog
        .set_share("game", &["active".into(), "another".into()])
        .unwrap();
    b.sync(catalog.clone());
    let enqueue = |b: &mut Board, connection: &str| {
        let mut r = parse(REQ).unwrap();
        r["connection"] = json!(connection);
        let key = prompt(b, "game", &r.to_string());
        b.authorize(&key, 12, 300, 50, 2).unwrap();
        let Accepted::Job(j) = b.submit("game".into(), r.to_string(), 3).unwrap() else {
            panic!()
        };
        b.take("game", &j, 4).unwrap();
        j
    };
    let a = enqueue(&mut b, "active");
    let z = enqueue(&mut b, "another");
    assert_eq!(b.grants.len(), 2);
    catalog.set_share("game", &["another".into()]).unwrap();
    assert_eq!(b.sync(catalog), [("local".to_string(), a.clone())]);
    assert!(b.finish("game", &a, None).is_err());
    b.finish(
        "game",
        &z,
        Some(Counts {
            input: 20,
            output: 10,
        }),
    )
    .unwrap();
    assert_eq!(b.usage.len(), 2);
    assert_eq!(b.grants.len(), 1);
    assert_eq!(
        b.grants.values().next().unwrap().meter.left(50).unwrap(),
        Some(20)
    );
}

#[test]
fn replacing_a_provider_key_invalidates_all_of_its_shares_only() {
    let mut c = shared(station("openai"));
    let mut next = station("openai");
    next.model = "other".into();
    next.id = "new".into();
    c.add(next.clone()).unwrap();
    let mut independent = station("gemini");
    independent.id = "independent".into();
    c.add(independent).unwrap();
    c.set_share(
        "game",
        &["active".into(), "new".into(), "independent".into()],
    )
    .unwrap();
    next.id = "another".into();
    next.version = "replacement".into();
    c.add(next).unwrap();
    assert!(c.get("active").is_none() && c.get("new").is_none());
    assert_eq!(c.shared("game").count(), 1);
    assert_eq!(c.shared("game").next().unwrap().id, "independent");
    assert_eq!(c.shared("editor").count(), 0);
}

#[test]
fn sharing_prompts_for_unrelated_apps_can_coexist() {
    let mut b = Board::default();
    let mut c = Catalog::default();
    c.add(station("local")).unwrap();
    b.sync(c.clone());
    for app in ["game", "editor"] {
        b.sharing.insert(
            app.into(),
            Sharing {
                app: app.into(),
                expires: 100,
                options: vec![json!({"connection":"active"})],
            },
        );
    }
    c.set_share("game", &["active".into()]).unwrap();
    b.sync(c.clone());
    assert!(!b.sharing.contains_key("game"));
    assert!(b.sharing.contains_key("editor"));
    c.models.clear();
    b.sync(c);
    assert!(b.sharing.is_empty());
}
