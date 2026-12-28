//! Run the real exported streams over an isolated broker table store.
use git_client_plugin::{__dispatcher as plugin, live::Query};
use psibase_client_plugin::{
    envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK},
    host::api::args,
    live::Live,
    rt::testing as broker,
    store::Store,
};
use psio::graphql as gql;
use serde_json::{json, Value};

fn drain(store: &mut Store) -> Vec<Envelope> {
    let mut answers = Vec::new();
    loop {
        let out = broker::sent();
        if out.is_empty() {
            return answers;
        }
        for e in out {
            if e.in_reply_to.is_some() {
                answers.push(e);
                continue;
            }
            assert_eq!(e.to, HOST);
            let body = match e.method.as_str() {
                "card_changed" if e.request == 0 => continue,
                "table_get" => {
                    let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                    psio::to_pssz(&store.get(&a.table, &a.key))
                }
                "table_apply" => {
                    let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                    psio::to_pssz(&store.apply(&a.writes))
                }
                _ => panic!("unexpected host request {}", e.method),
            };
            broker::reply(plugin, e.request, OK, body);
        }
    }
}

fn write(store: &mut Store, from: &str, op: Value) -> Vec<Envelope> {
    broker::request(
        plugin,
        from,
        9,
        "repository",
        psio::to_pssz(&(op.to_string(),)),
    );
    let mut replies = drain(store);
    let result = replies.remove(
        replies
            .iter()
            .position(|e| e.in_reply_to == Some(9))
            .unwrap(),
    );
    assert_eq!(result.method, OK, "{result:?}");
    replies
}

fn update(id: u64, replies: &[Envelope]) -> &[u8] {
    let found: Vec<_> = replies
        .iter()
        .filter(|e| e.in_reply_to == Some(id))
        .collect();
    assert_eq!(found.len(), 1, "{replies:?}");
    assert_eq!(found[0].method, NEXT);
    &found[0].body
}

#[test]
fn owner_and_grantee_receive_only_changes_to_their_selections() {
    const VIEW: &str = "git/view";
    broker::reset();
    broker::login(plugin, "alice", "git", "c0ffee");
    let mut store = Store::default();
    drain(&mut store);
    let schema = gql::schema_of::<Query>().unwrap();
    let query = gql::Query::prepare(
        &schema,
        include_str!("../queries/repositories.graphql"),
        None,
        &gql::Variables::new(),
        None,
    )
    .unwrap();
    let request = query
        .request(
            &schema,
            &gql::variables_from_json(r#"{"name":"project"}"#).unwrap(),
            None,
        )
        .unwrap();
    let view = |replies: &[Envelope], key: &str| {
        let live: Live = psio::from_pssz(update(1, replies)).unwrap();
        assert!(live.followed);
        if let Some(dir) = std::env::var_os("GIT_QUERY_FIXTURES") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{key}.answer")),
                &live.answer,
            )
            .unwrap();
        }
        serde_json::from_str::<Value>(&query.response_json(&schema, None, &live.answer).unwrap())
            .unwrap()["data"]
            .clone()
    };
    let shared = |replies: &[Envelope]| psio::from_pssz::<Vec<String>>(update(2, replies)).unwrap();
    let body = psio::to_pssz(&(request,));
    broker::request(plugin, "pside", 7, "live", body.clone());
    assert_eq!(drain(&mut store)[0].method, ERROR);
    broker::request(plugin, VIEW, 1, "live", body);
    assert_eq!(view(&drain(&mut store), "empty")["repositories"], json!([]));
    broker::request(
        plugin,
        "pside",
        2,
        "shared_repositories",
        psio::to_pssz(&()),
    );
    assert!(shared(&drain(&mut store)).is_empty());
    let created = write(&mut store, VIEW, json!({"op":"create","name":"project"}));
    assert_eq!(created.len(), 1);
    assert_eq!(view(&created, "created")["repository"]["name"], "project");
    let request = json!({"op":"request","access":"read"});
    let asked = write(&mut store, "pside", request.clone());
    assert_eq!(view(&asked, "asked")["requests"][0]["app"], "pside");
    assert!(write(&mut store, "pside", request).is_empty());
    let grant = write(
        &mut store,
        VIEW,
        json!({"op":"grant","app":"pside","name":"project","access":"read"}),
    );
    assert_eq!(shared(&grant), ["project"]);
    let owner = view(&grant, "granted");
    assert_eq!(owner["repository"]["grants"][0]["access"], "read");
    assert_eq!(owner["requests"], json!([]));
    let revoke = write(
        &mut store,
        VIEW,
        json!({"op":"grant","app":"pside","name":"project","access":"none"}),
    );
    assert!(shared(&revoke).is_empty());
    assert_eq!(view(&revoke, "revoked")["repository"]["grants"], json!([]));
    broker::request(plugin, HOST, 0, CANCEL, psio::to_pssz(&1u64));
    broker::request(plugin, HOST, 0, CANCEL, psio::to_pssz(&2u64));
    drain(&mut store);
    assert!(write(&mut store, VIEW, json!({"op":"create","name":"other"})).is_empty());
}

#[test]
fn only_owner_can_ask_for_terminal_files_or_keys() {
    broker::reset();
    broker::login(plugin, "alice", "git", "c0ffee");
    let mut store = Store::default();
    drain(&mut store);
    write(
        &mut store,
        "git/view",
        json!({"op":"create","name":"project"}),
    );
    write(
        &mut store,
        "git/view",
        json!({"op":"grant","app":"pside","name":"project","access":"write"}),
    );
    for method in ["cmd_save", "cmd_fetch", "cmd_public_key"] {
        let body = if method == "cmd_public_key" {
            psio::to_pssz(&())
        } else {
            psio::to_pssz(&("project".to_string(), None::<String>))
        };
        broker::request(plugin, "pside", 7, method, body);
        // The test broker accepts only table calls. Reaching the picker or key broker fails the test.
        assert_eq!(drain(&mut store)[0].method, ERROR);
    }
}
