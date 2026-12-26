use super::*;
use operation::repository;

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
        reviewed: None,
        subject: None,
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

fn ask_for(repo: &str, write: bool) -> Ask {
    Ask {
        who: "alice".into(),
        deciding: false,
        reviewed: None,
        subject: None,
        app: "pside".into(),
        repo: repo.into(),
        write,
        expires: 1,
        answer: None,
    }
}

#[test]
fn account_policy_and_listing_are_explicit_and_distinct_from_repo_actions() {
    assert_eq!(scope("*").unwrap(), ALL);
    for bad in ["", " *", "*/x", "team/*", ":owner/:repo", "/user/repos"] {
        assert!(scope(bad).is_err());
    }
    assert_eq!(slot(ALL), "github-account");
    assert_ne!(slot(REPO), slot(ALL));
    let read = policy(ALL, false);
    let write = policy(ALL, true);
    assert_eq!(
        read["routes"][0],
        json!({"method":"GET","path":"/user/repos"})
    );
    assert!(read["routes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["method"] == "GET"));
    assert_eq!(
        write["routes"].as_array().unwrap()[1..],
        policy(":owner/:repo", true)["routes"].as_array().unwrap()[..]
    );
    let status = json!({"ready":true, "policy":write});
    assert!(matches_policy(ALL, true, &status));
    assert!(!matches_policy(REPO, true, &status));
    assert!(!matches_policy(ALL, false, &status));

    let list = json!({"op":"repositories","page":2});
    let request = operation::request(ALL, false, &list.to_string()).unwrap();
    assert_eq!(
        request["path"],
        "/user/repos?per_page=100&page=2&sort=full_name&direction=asc"
    );
    assert_eq!(request["method"], "GET");
    assert!(build(true, list).is_err());
    for op in [
        json!({"op":"repository"}),
        json!({"op":"repositories","page":0}),
        json!({"op":"repositories","page":1,"repo":REPO}),
        json!({"op":"branches","page":1}),
        json!({"op":"putBlob","content":"YWJj"}),
    ] {
        assert!(operation::request(ALL, true, &op.to_string()).is_err());
    }
    assert!(operation::request("team/*", false, r#"{"op":"repository"}"#).is_err());
}

#[test]
fn one_token_can_grant_one_repo_without_account_discovery() {
    let mut catalog = Catalog::default();
    let version = random().unwrap();
    catalog.bind(ALL, &version, true).unwrap();
    assert!(catalog.access(REPO, "pside").is_none());
    catalog.allow(&ask_for(REPO, false), &version).unwrap();
    let (connection, grant) = catalog.access(REPO, "pside").unwrap();
    assert_eq!(connection.repo, ALL);
    assert_eq!(grant.parts(connection), ("pside", REPO));
    assert!(!grant.write);
    for repo in [ALL, "team/private", "other/repo"] {
        assert!(catalog.access(repo, "pside").is_none());
    }
    assert!(catalog.access(REPO, "git").is_none());
    assert!(origin("pside/team/tools", "pside/team/tools").is_err());
    assert!(catalog
        .allow(
            &Ask {
                app: "pside/team/tools".into(),
                ..ask_for(ALL, true)
            },
            &version
        )
        .is_err());
    catalog.revoke(REPO, "pside");
    assert!(catalog.access(REPO, "pside").is_none());
}

#[test]
fn blanket_access_and_single_repo_grants_have_independent_lifetimes() {
    let mut catalog = Catalog::default();
    let (account, token) = (random().unwrap(), random().unwrap());
    catalog.bind(ALL, &account, true).unwrap();
    catalog.allow(&ask_for(ALL, false), &account).unwrap();
    let all = catalog.access(ALL, "pside").unwrap().1.clone();
    assert!(!all.write);
    assert_eq!(catalog.access("team/new", "pside").unwrap().1.id, all.id);
    catalog.allow(&ask_for(REPO, true), &account).unwrap();
    let exact = catalog.access(REPO, "pside").unwrap().1.clone();
    assert!(exact.write);
    assert_ne!(exact.id, all.id);
    assert_eq!(catalog.access(ALL, "pside").unwrap().1.id, all.id);
    catalog.revoke(ALL, "pside");
    assert!(catalog.access(ALL, "pside").is_none());
    assert!(catalog.access("team/new", "pside").is_none());
    assert_eq!(catalog.access(REPO, "pside").unwrap().1.id, exact.id);
    catalog.bind("team/new", &token, true).unwrap();
    catalog.allow(&ask_for("team/new", false), &token).unwrap();
    catalog.bind(ALL, &random().unwrap(), false).unwrap();
    assert!(catalog.access(REPO, "pside").is_none());
    assert!(catalog.access("team/new", "pside").is_some());
    assert!(catalog.allow(&ask_for(ALL, false), &account).is_err());
}

#[test]
fn read_only_token_cannot_be_upgraded_by_grants_and_separate_connection_wins() {
    let mut c = Catalog::default();
    let (all, own) = (random().unwrap(), random().unwrap());
    c.bind(ALL, &all, false).unwrap();
    for repo in [ALL, REPO] {
        assert!(c.allow(&ask_for(repo, true), &all).is_err());
    }
    c.allow(&ask_for(REPO, false), &all).unwrap();
    c.bind(REPO, &own, true).unwrap();
    assert!(c.allow(&ask_for(REPO, false), &all).is_err());
    c.allow(&ask_for(REPO, true), &own).unwrap();
    let (connection, g) = c.access(REPO, "pside").unwrap();
    assert!(g.write);
    assert_eq!(connection.repo, REPO);
    c.revoke(REPO, "pside");
    assert!(c.access(REPO, "pside").is_none());
}

#[test]
fn reviewing_a_grant_does_not_approve_a_replacement_credential() {
    let mut catalog = Catalog::default();
    let version = random().unwrap();
    catalog.bind(ALL, &version, true).unwrap();
    let mut ask = ask_for(REPO, false);
    assert!(!reviewed(&ask, catalog.connection(REPO).unwrap()));
    ask.reviewed = Some((ALL.into(), version.clone()));
    assert!(reviewed(&ask, catalog.connection(REPO).unwrap()));
    catalog.bind(ALL, &random().unwrap(), true).unwrap();
    assert!(!reviewed(&ask, catalog.connection(REPO).unwrap()));
    catalog.bind(REPO, &version, true).unwrap();
    assert!(!reviewed(&ask, catalog.connection(REPO).unwrap()));
}

#[test]
fn account_results_expose_only_names_and_privacy_not_grant_metadata() {
    let reply = |rows: Value| {
        discovery(json!({"status":200,"body":rows.to_string(),"headers":{"link":"not used"}}))
    };
    let result = reply(json!([{"full_name":"Example/Tools","private":false,
        "permissions":{"push":true},"owner":{"login":"private metadata"},"write":true},
        {"full_name":"example/notes"}]))
    .unwrap();
    let body: Value = serde_json::from_str(result["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        body,
        json!([{"full_name":"example/tools","private":false},{"full_name":"example/notes","private":true}])
    );
    assert_eq!(result["headers"], json!({}));
    assert!(reply(json!([{"full_name":"*"}])).is_err());
    assert!(reply(json!([{"full_name":"other/repo/xxx"}])).is_err());
    assert!(reply(json!([{"full_name":"https://github.com/owner/repo"}])).is_err());
    assert!(reply(json!(vec![json!({"full_name":REPO}); 101])).is_err());
}

#[test]
fn identity_is_one_reviewed_answer_not_a_grant() {
    let raw = json!({"id":87654,"login":"Octo-Cat","email":"private","name":"Test","followers":4,"plan":{"name":"private"}});
    let profile = public_profile(&raw).unwrap();
    assert_eq!(
        profile,
        json!({"login":"Octo-Cat","id":"87654","name":"Test","followers":4})
    );
    let mut ask = ask_for("", false);
    ask.subject = Some(claim(&profile, 123).unwrap());
    let mut cat = Catalog::default();
    let v = random().unwrap();
    cat.bind(ALL, &v, true).unwrap();
    let c = identity_source(&cat).unwrap();
    assert!(assertion(&ask, c).is_err());
    ask.reviewed = Some((ALL.into(), v));
    assert!(assertion(&ask, c).is_err());
    ask.answer = Some(true);
    let disclosure: Value = serde_json::from_str(&assertion(&ask, c).unwrap()).unwrap();
    assert_eq!(
        disclosure["identity"],
        json!({"id":"87654","login":"Octo-Cat","provider":"github.com","checkedAt":123})
    );
    assert_eq!(disclosure["audience"], ask.app);
    assert_eq!(disclosure["account"], ask.who);
    assert!(cat.access(ALL, &ask.app).is_none());
    cat.bind(ALL, &random().unwrap(), true).unwrap();
    assert!(assertion(&ask, identity_source(&cat).unwrap()).is_err());
    for bad in [
        json!({"login":"invalid/a","id":4}),
        json!({"login":"valid","id":0}),
        json!({"login":"test"}),
        json!({"id":9}),
    ] {
        assert!(public_profile(&bad).is_err());
    }
}
#[test]
fn profile_route_is_exact_read_only_and_separately_approved() {
    for repo in [ALL, REPO] {
        for write in [false, true] {
            let legacy = json!({"ready":true,"policy":policy(repo,write)});
            assert!(matches_policy(repo, write, &legacy) && !matches_profile(repo, write, &legacy));
            let mut value = json!({"ready":true,"policy":with_profile(repo,write)});
            assert!(matches_profile(repo, write, &value) && matches_policy(repo, write, &value));
            assert!(!matches_policy(repo, !write, &value));
            value["policy"]["routes"]
                .as_array_mut()
                .unwrap()
                .last_mut()
                .unwrap()["prefix"] = json!(true);
            assert!(!matches_policy(repo, write, &value));
            assert!(operation::request(repo, write, r#"{"op":"profile"}"#).is_err());
        }
    }
}
#[test]
fn richer_owner_metadata_never_reaches_delegated_list() {
    let data = json!({"status":200,"body":json!([{"full_name":"Studio/Test","owner":{"type":"Organization","login":"private"},"language":"Rust","private":true,"permissions":{"admin":true},"url":"https://example.org"}]).to_string()});
    let read = |v: Value| serde_json::from_str::<Value>(v["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        read(owner_list(data.clone()).unwrap()),
        json!([{"full_name":"studio/test","organization":true,"language":"Rust","private":true}])
    );
    assert_eq!(
        read(discovery(data).unwrap()),
        json!([{"full_name":"studio/test","private":true}])
    );
}

#[test]
fn clone_door_can_only_create_and_populate_new_local_branches() {
    for q in [
        json!({"op":"create","name":"hello"}),
        json!({"op":"request","access":"create","name":""}),
        json!({"op":"advance","name":"github/test","expected":null}),
    ] {
        assert!(clone_request(&q));
    }
    for q in [
        json!({"op":"create","name":"git/test"}),
        json!({"op":"grant","name":"github/test"}),
        json!({"op":"request","access":"write","name":""}),
        json!({"op":"get","name":"github/test"}),
        json!({"op":"put","name":"pside/test"}),
        json!({"op":"advance","name":"github/test","expected":"nonempty"}),
    ] {
        assert!(!clone_request(&q));
    }
}

#[test]
fn access_revision_tracks_only_the_callers_grants() {
    let mut catalog = Catalog::default();
    let snapshot = |c: &Catalog| live::revision(c, "pside");
    let empty = snapshot(&catalog);
    assert_eq!(empty.len(), 64);
    assert!(empty
        .bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));

    let version = random().unwrap();
    catalog.bind(ALL, &version, true).unwrap();
    let mut request = Ask {
        who: "alice".into(),
        deciding: false,
        reviewed: None,
        subject: None,
        app: "pside2".into(),
        repo: REPO.into(),
        write: false,
        expires: 1,
        answer: None,
    };
    catalog.allow(&request, &version).unwrap();
    assert_eq!(snapshot(&catalog), empty);

    // A narrow grant on a broad token uses the composite app/repo key.
    request.app = "pside".into();
    catalog.allow(&request, &version).unwrap();
    let narrow = snapshot(&catalog);
    assert_ne!(narrow, empty);
    request.repo = ALL.into();
    catalog.allow(&request, &version).unwrap();
    let both = snapshot(&catalog);
    assert_ne!(both, narrow);
    catalog.revoke(REPO, "pside2");
    catalog
        .bind("other/private", &random().unwrap(), false)
        .unwrap();
    catalog.connections[0].grants.reverse();
    catalog.connections.reverse();
    assert_eq!(snapshot(&catalog), both);

    let mut changed = catalog.clone();
    changed.connections.last_mut().unwrap().version = random().unwrap();
    assert_ne!(snapshot(&changed), both);
    catalog.allow(&request, &version).unwrap();
    assert_ne!(snapshot(&catalog), both);
    catalog.revoke(ALL, "pside");
    assert_eq!(snapshot(&catalog), narrow);
    catalog.revoke(REPO, "pside");
    assert_eq!(snapshot(&catalog), empty);
}
