use super::*;

const REPO: &str = "team/tools";
const OID: &str = "1234567890abcdef1234567890abcdef12345678";
fn build(write: bool, op: Value) -> Result<Value> {
    operation::request(REPO, write, &op.to_string())
}
#[test]
fn caller_must_be_the_initiating_plugin() {
    assert_eq!(origin("pside", "pside").unwrap(), "pside");
    for sender in ["", "pside/view", SERVICE, envelope::HOST] {
        assert!(origin(sender, sender).is_err());
    }
    assert!(origin("pside", "impostor").is_err());
}
#[test]
fn grant_rotation_and_revocation_are_scoped() {
    let mut c = Catalog::default();
    let v = random().unwrap();
    c.bind(REPO, &v, true).unwrap();
    let mut a = Ask {
        who: "alice".into(),
        deciding: false,
        app: "pside".into(),
        repo: REPO.into(),
        write: false,
        expires: 1,
        answer: None,
    };
    c.allow(&a, &v).unwrap();
    let first = c.access(REPO, "pside").unwrap().1.id.clone();
    assert!(c.access(REPO, "git").is_none());
    assert!(c.access("elsewhere/repo", "pside").is_none());
    a.app = "git".into();
    a.write = true;
    c.allow(&a, &v).unwrap();
    assert!(c.access(REPO, "git").unwrap().1.write);
    assert!(!c.access(REPO, "pside").unwrap().1.write);
    c.revoke(REPO, "git");
    assert!(c.access(REPO, "git").is_none());
    assert_eq!(c.access(REPO, "pside").unwrap().1.id, first);
    let new = random().unwrap();
    c.bind(REPO, &new, false).unwrap();
    assert!(c.access(REPO, "pside").is_none());
    assert!(c.allow(&a, &new).is_err());
    a.write = false;
    assert!(c.allow(&a, &v).is_err());
}
#[test]
fn delegated_vault_policy_is_exactly_one_repo() {
    assert_eq!(repository("Team/Tools").unwrap(), REPO);
    for bad in [
        "../x",
        "x/..",
        "x/y/extra",
        "foo/?",
        "a/b#x",
        "a/%2f",
        "a/github_pat_example",
    ] {
        assert!(repository(bad).is_err());
    }
    assert_ne!(slot(REPO), slot("team/tools-extra"));
    let r = policy(REPO, false);
    let w = policy(REPO, true);
    assert_eq!(r["delegated"], true);
    assert_eq!(r["origin"], "https://api.github.com");
    assert!(r["routes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["method"] == "GET"));
    assert!(w["routes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["path"].as_str().unwrap().starts_with("/repos/team/tools")));
    let approval = json!({"ready":true,"policy":w});
    assert!(matches_policy(REPO, true, &approval));
    assert!(!matches_policy(REPO, false, &approval));
    assert!(!matches_policy("team/other", true, &approval));
}
#[test]
fn typed_reads_are_pinned_and_escape_branch_segments() {
    for (op, path) in [
        (json!({"op":"repository"}), String::new()),
        (
            json!({"op":"branches","page":2}),
            "/branches?per_page=100&page=2".into(),
        ),
        (
            json!({"op":"branch","branch":"a/Ω"}),
            "/branches/a%2F%CE%A9".into(),
        ),
        (
            json!({"op":"ref","branch":"a/b"}),
            "/git/ref/heads/a/b".into(),
        ),
        (
            json!({"op":"history","page":1,"sha":OID}),
            format!("/commits?sha={OID}&per_page=30&page=1"),
        ),
        (
            json!({"op":"compare","base":OID,"head":OID}),
            format!("/compare/{OID}...{OID}?per_page=1"),
        ),
        (
            json!({"op":"tree","sha":OID,"recursive":true}),
            format!("/git/trees/{OID}?recursive=1"),
        ),
        (
            json!({"op":"commit","sha":OID}),
            format!("/git/commits/{OID}"),
        ),
        (json!({"op":"blob","sha":OID}), format!("/git/blobs/{OID}")),
    ] {
        let req = build(false, op).unwrap();
        assert_eq!(req["path"], format!("/repos/{REPO}{path}"));
        assert_eq!(req["method"], "GET");
        assert!(req["headers"].get("authorization").is_none());
    }
}
#[test]
fn typed_writes_are_non_forcing_and_preserve_signatures() {
    let signature = "-----BEGIN SSH SIGNATURE-----\nYWJj\n-----END SSH SIGNATURE-----\n";
    for op in [
        json!({"op":"putBlob","content":"YWJj"}),
        json!({"op":"putTree","base_tree":OID,"tree":[{"path":"src/main.rs","mode":"100644","type":"blob","sha":null}]}),
        json!({"op":"putCommit","message":"Signed\n","parents":[OID],"tree":OID,"signature":signature,"author":{"name":"Ada","email":"ada@example.test","date":"2024-01-01T00:00:00Z"}}),
        json!({"op":"createBranch","branch":"topic/new","sha":OID}),
        json!({"op":"advanceBranch","branch":"topic/new","sha":OID}),
    ] {
        assert!(build(false, op.clone()).is_err());
        let req = build(true, op.clone()).unwrap();
        let body: Value = serde_json::from_str(req["body"].as_str().unwrap()).unwrap();
        match op["op"].as_str().unwrap() {
            "putCommit" => assert_eq!(body["signature"], signature),
            "advanceBranch" => assert_eq!(body["force"], false),
            "createBranch" => assert_eq!(body["ref"], "refs/heads/topic/new"),
            _ => {}
        }
    }
}
#[test]
fn rejects_arbitrary_routes_and_malformed_operations() {
    for bad in [
        json!({"op":"request","path":"evil"}),
        json!({"op":"repository","path":"evil"}),
        json!({"op":"advanceBranch","sha":OID,"branch":"main","force":true}),
        json!({"op":"createBranch","sha":"bad","branch":"main"}),
        json!({"op":"branches","page":0}),
        json!({"op":"ref","branch":"../other"}),
        json!({"op":"ref","branch":"a/%252e%252e"}),
        json!({"op":"branch","branch":"main?per_page=200"}),
        json!({"op":"putTree","tree":[{"path":"../a","mode":"100644","type":"blob","sha":OID}]}),
        json!({"op":"putTree","tree":[{"path":"link","mode":"120000","type":"blob","sha":OID}]}),
        json!({"op":"putBlob","content":"test","headers":{"authorization":"secret"}}),
    ] {
        assert!(build(true, bad.clone()).is_err(), "{bad}");
    }
    let sanitized =
        response(json!({"status":403,"body":"private error","headers":{"authorization":"secret"}}))
            .unwrap();
    assert!(!sanitized.contains("private") && !sanitized.contains("secret"));
}
