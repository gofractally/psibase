use super::*;

const REQ: &str =
    r#"{"purpose":"Play one turn","provider":"local","format":"chat","input":{"messages":[]}}"#;
fn online() -> Board {
    Board {
        user: "alice".into(),
        station: Some(Station {
            id: "owner".into(),
            provider: "local".into(),
            model: "fixture".into(),
            deadline: 30 * MINUTE,
            seen: 0,
            remaining: 12,
        }),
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
    assert_eq!(b.provider().unwrap().remaining, 12);
}
#[test]
fn separate_scopes_quota_and_replay() {
    let mut b = online();
    allow(&mut b, 1);
    for altered in [
        REQ.replace("turn", "game"),
        REQ.replace("\"messages\"", "\"tools\":[],\"messages\""),
        REQ.replace("[]", r#"[{"image_url":"..."}]"#),
    ] {
        prompt(&mut b, "game", &altered);
    }
    prompt(&mut b, "editor", REQ);
    let job = queue(&mut b);
    assert_eq!(b.provider().unwrap().remaining, 11);
    b.cleanup("alice", 4);
    prompt(&mut b, "game", REQ);
    assert!(b.result("editor", &job).is_err());
    assert_eq!(b.result("game", &job).unwrap()["state"], "queued");
    assert!(b.next("stale", 4).is_err());
    assert!(b
        .complete("owner", &job, "unclaimed".into(), false, 4)
        .is_err());
    assert_eq!(b.next("owner", 4).unwrap()["job"]["request"], REQ);
    assert_eq!(b.next("owner", 5).unwrap()["running"], job);
    assert!(b.complete("stale", &job, "bad".into(), false, 5).is_err());
    b.complete("owner", &job, "answer".into(), false, 6)
        .unwrap();
    assert!(b
        .complete("owner", &job, "second".into(), false, 7)
        .is_err());
    assert!(b.result("editor", &job).is_err());
    assert_eq!(b.result("game", &job).unwrap()["reply"], "answer");
    assert!(b.result("game", &job).is_err());
}
#[test]
fn revocation_in_flight_and_session_boundaries() {
    let mut b = online();
    allow(&mut b, 12);
    let job = queue(&mut b);
    b.next("owner", 8).unwrap();
    b.forget("game");
    assert!(b.complete("owner", &job, "stale".into(), false, 9).is_err());
    assert!(b.result("game", &job).is_err());
    allow(&mut b, 12);
    let _ = queue(&mut b);
    b.cleanup("bob", 10);
    assert!(b.grants.is_empty() && b.jobs.is_empty() && b.provider().is_err());
    let mut b = online();
    allow(&mut b, 12);
    b.cleanup("alice", MINUTE);
    assert!(b.grants.is_empty() && b.provider().is_err());
}
#[test]
fn expiration_and_backpressure() {
    let mut b = online();
    allow(&mut b, 12);
    for _ in 0..4 {
        queue(&mut b);
    }
    assert!(b.submit("game".into(), REQ.into(), 4).is_err());
    assert_eq!(b.provider().unwrap().remaining, 8);
    let key = prompt(&mut b, "editor", REQ);
    assert!(b.decide(&key, 900, 300, 4).is_err());
    for i in 1..=18 {
        let t = i * MINUTE / 2;
        b.cleanup("alice", t);
        b.next("owner", t).unwrap();
    }
    assert!(b.decide(&key, 12, 300, 10 * MINUTE).is_err());
    prompt(&mut b, "game", REQ);
}
#[test]
fn model_changes_invalidate_access_even_for_the_same_user() {
    let mut b = online();
    allow(&mut b, 12);
    let job = queue(&mut b);
    let ask = prompt(&mut b, "editor", REQ);
    let mut another = online().station.unwrap();
    another.id = "replacement".into();
    another.model = "different".into();
    b.connect(another);
    assert!(b.next("owner", 5).is_err());
    assert!(b.result("game", &job).is_err());
    assert!(b.decide(&ask, 12, 300, 6).is_err());
    assert!(b
        .submit(
            "game".into(),
            REQ.replace("messages\":[]", "model\":\"fixture\""),
            6
        )
        .is_err());
    prompt(&mut b, "game", REQ);
}
#[test]
fn waiting_requests_must_start_before_approval_expires() {
    let mut b = online();
    let key = prompt(&mut b, "game", REQ);
    b.decide(&key, 12, 60, 2).unwrap();
    let first = queue(&mut b);
    let waiting = queue(&mut b);
    assert_eq!(b.next("owner", 5).unwrap()["job"]["id"], first);
    b.cleanup("alice", MINUTE + 3);
    assert!(b.result("game", &waiting).is_err());
    b.complete("owner", &first, "done".into(), false, MINUTE + 4)
        .unwrap();
    assert_eq!(b.result("game", &first).unwrap()["reply"], "done");
}
