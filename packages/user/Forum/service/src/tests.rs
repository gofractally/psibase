//! The service and its queries on a test chain. The rules themselves are
//! tested without a chain in `forum_core`.

#![cfg(test)]

use crate::Wrapper;
use psibase::*;

const FORUM: AccountNumber = account!("forum");

fn text(words: &str) -> (bool, u16, Vec<u8>) {
    (false, words.len() as u16, words.as_bytes().to_vec())
}

fn refusal(result: ChainEmptyResult) -> String {
    result
        .get()
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

/// One request of the query service's pql doors, with `login` (empty: as
/// nobody): the reply's bytes.
fn door(chain: &Chain, login: &str, post: psio::graphql::Post) -> Result<Vec<u8>, String> {
    let reply = match post {
        psio::graphql::Post::Schema => chain.get_auth(FORUM, "/pql-schema", login),
        psio::graphql::Post::Query(body) => chain.post_auth(
            FORUM,
            "/pql",
            HttpBody {
                contentType: "application/octet-stream".into(),
                body: body.to_vec().into(),
            },
            login,
        ),
    }
    .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!(
            "status {}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    Ok(reply.body.to_vec())
}

/// A query as `user` (nobody, for `None`); the whole reply. It is sent as
/// pql, the only form the service takes: psio's client fetches the schema
/// the service publishes, compiles the text against it, posts the compiled
/// query to `/pql` and writes the pssz answer out as a GraphQL response
/// (`data`, and `errors` for the fields that were refused). The client is
/// given psibase's own leaf types: without them an account's name cannot
/// be written as an argument.
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let login = user
        .map(|user| chain.login(user, FORUM).unwrap())
        .unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            |post| door(chain, &login, post),
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
}

/// The reply's data, which must have come without an error.
fn answer(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let reply = ask(chain, user, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

/// Whether this chain's `http` has the virtual `/graphql` (its package
/// brings the one service that holds the GraphQL-to-pql compiler,
/// `http+2`). A chain booted from packages built before it has not: there
/// GraphQL text has no door at the forum's host at all.
fn has_virtual_graphql(chain: &Chain) -> bool {
    chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2")))
        .unwrap()
        .is_some_and(|row| row.codeHash != [0u8; 32])
}

/// A query in GraphQL TEXT, POSTed to the forum's `/graphql` as a tool
/// without a host does (curl, a script): the whole reply. The forum's
/// query service has no such door; `http` gives every service with a pql
/// door one (the text is compiled on the chain, the service's `/pql` is
/// asked, and the answer is written as a GraphQL response).
fn ask_as_text(chain: &Chain, user: Option<AccountNumber>, body: HttpBody) -> HttpReply {
    let login = user
        .map(|user| chain.login(user, FORUM).unwrap())
        .unwrap_or_default();
    chain.post_auth(FORUM, "/graphql", body, &login).unwrap()
}

/// The reply to `query` as text, which must be word for word the reply
/// to it as pql (the same data, the same errors with their paths and
/// places), as `application/graphql` and as `application/json`.
fn same_as_text(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let compiled = ask(chain, user, query);
    let json = serde_json::to_vec(&serde_json::json!({ "query": query })).unwrap();
    for body in [
        HttpBody::graphql(query),
        HttpBody {
            contentType: "application/json".into(),
            body: json.into(),
        },
    ] {
        let reply = ask_as_text(chain, user, body);
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, "application/json"),
            "{query}: {}",
            String::from_utf8_lossy(&reply.body)
        );
        let text: serde_json::Value =
            serde_json::from_slice(&reply.body).unwrap_or_else(|error| panic!("{query}: {error}"));
        assert_eq!(text, compiled, "{query}");
    }
    compiled
}

fn people(chain: &Chain) -> Result<[AccountNumber; 4], psibase::Error> {
    let all = [
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("mallory"),
    ];
    for account in all {
        chain.new_account(account)?;
    }
    Ok(all)
}

#[psibase::test_case(packages("Forum"))]
fn topics_replies_likes_and_pages(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let id = Wrapper::push_from(&chain, alice)
        .createCommunity(
            "psibase-dev".into(),
            0,
            210,
            "ψ".into(),
            "psibase dev".into(),
            "Building on psibase".into(),
        )
        .get()?;
    assert_eq!(id, 1);
    Wrapper::push_from(&chain, bob).join(id).get()?;
    Wrapper::push_from(&chain, carol).join(id).get()?;

    let mut topics = Vec::new();
    for n in 0..5 {
        let (brotli, len, body) = text("the first post");
        topics.push(
            Wrapper::push_from(&chain, alice)
                .newTopic(id, 1, format!("Topic {n}"), brotli, len, body)
                .get()?,
        );
        chain.start_block();
    }
    assert_eq!(topics, [1, 2, 3, 4, 5]);
    let (brotli, len, body) = text("a reply, with @carol");
    let number = Wrapper::push_from(&chain, bob)
        .reply(id, 2, 1, vec![carol], brotli, len, body)
        .get()?;
    assert_eq!(number, 2);
    Wrapper::push_from(&chain, carol)
        .like(id, 2, 2, true)
        .get()?;
    Wrapper::push_from(&chain, alice)
        .like(id, 2, 2, true)
        .get()?;

    // The wrong sender is refused.
    let (brotli, len, body) = text("spam");
    assert!(
        refusal(Wrapper::push_from(&chain, mallory).like(id, 2, 2, true))
            .contains("not a member of this community")
    );
    assert!(Wrapper::push_from(&chain, mallory)
        .reply(id, 2, 0, vec![], brotli, len, body)
        .get()
        .is_err());
    assert!(refusal(Wrapper::push_from(&chain, bob).setRole(id, carol, 1)).contains("admins only"));
    assert!(
        refusal(Wrapper::push_from(&chain, bob).like(id, 2, 2, true))
            .contains("a post is not liked by its author")
    );

    // The directory and a community, to anybody.
    let data = answer(&chain, None, "query { communities(first: 10) { edges { node { id slug name members topics posts } } pageInfo { hasNextPage } } community(slug: \"psibase-dev\") { owner membersOnly seq } }");
    assert_eq!(
        data["communities"]["edges"][0]["node"],
        serde_json::json!({"id": 1, "slug": "psibase-dev", "name": "psibase dev", "members": 3, "topics": 5, "posts": 6})
    );
    assert_eq!(data["community"]["owner"], "alice");

    // The topic list is a connection: most recent activity first, a page at a time, from either end.
    let page = |args: &str| {
        answer(&chain, None, &format!("query {{ topics(community: 1, {args}) {{ edges {{ cursor node {{ id replies likes lastPoster {{ account }} posters {{ account }} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}"))["topics"].clone()
    };
    let ids = |page: &serde_json::Value| -> Vec<u64> {
        page["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| edge["node"]["id"].as_u64().unwrap())
            .collect()
    };
    let first = page("first: 2");
    assert_eq!(ids(&first), [2, 5], "the reply moved topic 2 to the front");
    assert_eq!(
        first["edges"][0]["node"],
        serde_json::json!({"id": 2, "replies": 1, "likes": 2, "lastPoster": {"account": "bob"}, "posters": [{"account": "alice"}, {"account": "bob"}]})
    );
    assert_eq!(
        (
            first["pageInfo"]["hasNextPage"].clone(),
            first["pageInfo"]["hasPreviousPage"].clone()
        ),
        (true.into(), false.into())
    );
    let end = first["pageInfo"]["endCursor"].as_str().unwrap().to_string();
    assert_eq!(first["edges"][1]["cursor"], end.as_str());
    let second = page(&format!("first: 2, after: \"{end}\""));
    assert_eq!(ids(&second), [4, 3]);
    assert_eq!(
        (
            second["pageInfo"]["hasNextPage"].clone(),
            second["pageInfo"]["hasPreviousPage"].clone()
        ),
        (true.into(), true.into())
    );
    let last = page("last: 2");
    assert_eq!(ids(&last), [3, 1]);
    assert_eq!(
        (
            last["pageInfo"]["hasNextPage"].clone(),
            last["pageInfo"]["hasPreviousPage"].clone()
        ),
        (false.into(), true.into())
    );
    let start = last["pageInfo"]["startCursor"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        ids(&page(&format!("last: 10, before: \"{start}\""))),
        [2, 5, 4]
    );
    assert_eq!(ids(&page("category: 1, first: 50")), [2, 5, 4, 3, 1]);
    let bad = ask(
        &chain,
        None,
        "query { topics(community: 1, after: \"zz\") { edges { cursor } } }",
    );
    assert!(
        bad["errors"]
            .to_string()
            .contains("not a cursor of this list"),
        "{bad}"
    );

    // Posts, with the asker's own like.
    let posts = answer(&chain, Some(carol), "query { posts(community: 1, topic: 2, first: 10) { edges { cursor node { number author { no account } replyTo brotli textLen body mentions { account } likes liked } } } }");
    let reply = &posts["posts"]["edges"][1];
    assert_eq!(reply["cursor"], "0002");
    assert_eq!(
        reply["node"],
        serde_json::json!({"number": 2, "author": {"no": 2, "account": "bob"}, "replyTo": 1, "brotli": false, "textLen": 20, "body": psio::hex::to_hex_lower(b"a reply, with @carol"), "mentions": [{"account": "carol"}], "likes": 2, "liked": true})
    );
    let posts = answer(&chain, Some(bob), "query { posts(community: 1, topic: 2, last: 1) { nodes { number liked } } likes(community: 1, topic: 2, post: 2) { nodes { account } } }");
    assert_eq!(
        posts["posts"]["nodes"],
        serde_json::json!([{"number": 2, "liked": false}])
    );
    assert_eq!(
        posts["likes"]["nodes"],
        serde_json::json!([{"account": "alice"}, {"account": "carol"}])
    );

    // Notifications are the reader's own.
    let mine = answer(&chain, Some(carol), "query { notifications(community: 1, user: \"carol\", last: 5) { nodes { kind actor { account } topic post title } } }");
    assert_eq!(
        mine["notifications"]["nodes"],
        serde_json::json!([{"kind": 2, "actor": {"account": "bob"}, "topic": 2, "post": 2, "title": "Topic 1"}])
    );
    assert!(ask(
        &chain,
        Some(bob),
        "query { notifications(community: 1, user: \"carol\") { nodes { kind } } }"
    )["errors"]
        .to_string()
        .contains("permission denied"));
    let members = answer(&chain, None, "query { members(community: 1) { nodes { no account role posts likesReceived } } staff(community: 1) { nodes { account } } memberPosts(community: 1, member: 2) { nodes { topic post title } } }");
    assert_eq!(
        members["members"]["nodes"][1],
        serde_json::json!({"no": 2, "account": "bob", "role": 0, "posts": 1, "likesReceived": 2})
    );
    assert_eq!(
        members["staff"]["nodes"],
        serde_json::json!([{"account": "alice"}])
    );
    assert_eq!(
        members["memberPosts"]["nodes"],
        serde_json::json!([{"topic": 2, "post": 2, "title": "Topic 1"}])
    );
    Ok(())
}

#[psibase::test_case(packages("Forum"))]
fn members_only_and_staff_only_are_kept(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, mallory] = people(&chain)?;
    // Members only (1), invite only (2).
    let id = Wrapper::push_from(&chain, alice)
        .createCommunity(
            "founders".into(),
            3,
            0,
            "F".into(),
            "Founders".into(),
            "".into(),
        )
        .get()?;
    assert!(
        refusal(Wrapper::push_from(&chain, bob).join(id)).contains("this community is invite only")
    );
    Wrapper::push_from(&chain, alice).invite(id, bob).get()?;
    assert!(
        refusal(Wrapper::push_from(&chain, alice).invite(id, account!("nobody")))
            .contains("no such account")
    );
    let waiting = answer(
        &chain,
        Some(bob),
        "query { myCommunities(user: \"bob\") { nodes { slug standing memberNo } } }",
    );
    assert_eq!(
        waiting["myCommunities"]["nodes"],
        serde_json::json!([{"slug": "founders", "standing": 3, "memberNo": 1}])
    );
    Wrapper::push_from(&chain, bob).acceptInvite(id).get()?;
    let (brotli, len, body) = text("for members");
    Wrapper::push_from(&chain, alice)
        .newTopic(id, 1, "Private".into(), brotli, len, body)
        .get()?;

    let read = "query { topics(community: 1) { nodes { title } } posts(community: 1, topic: 1) { nodes { number } } }";
    for outsider in [None, Some(carol)] {
        let reply = ask(&chain, outsider, read);
        assert!(
            reply["errors"].to_string().contains("members only"),
            "{reply}"
        );
    }
    assert_eq!(
        answer(&chain, Some(bob), read)["topics"]["nodes"],
        serde_json::json!([{"title": "Private"}])
    );
    // Anybody is told that it exists.
    assert_eq!(
        answer(
            &chain,
            None,
            "query { community(slug: \"founders\") { name membersOnly inviteOnly members } }"
        )["community"],
        serde_json::json!({"name": "Founders", "membersOnly": true, "inviteOnly": true, "members": 2})
    );

    // A flag, the review queue (staff only), a hidden post.
    Wrapper::push_from(&chain, alice)
        .invite(id, mallory)
        .get()?;
    Wrapper::push_from(&chain, mallory).acceptInvite(id).get()?;
    let (brotli, len, body) = text("buy now");
    Wrapper::push_from(&chain, mallory)
        .reply(id, 1, 0, vec![], brotli, len, body)
        .get()?;
    Wrapper::push_from(&chain, bob).flag(id, 1, 2, 1).get()?;
    let queue =
        "query { reviewQueue(community: 1) { nodes { topic post reporter { account } reason } } }";
    assert!(ask(&chain, Some(bob), queue)["errors"]
        .to_string()
        .contains("staff only"));
    assert_eq!(
        answer(&chain, Some(alice), queue)["reviewQueue"]["nodes"],
        serde_json::json!([{"topic": 1, "post": 2, "reporter": {"account": "bob"}, "reason": 1}])
    );
    assert!(
        refusal(Wrapper::push_from(&chain, bob).hidePost(id, 1, 2, true)).contains("staff only")
    );
    Wrapper::push_from(&chain, alice)
        .hidePost(id, 1, 2, true)
        .get()?;
    let hidden = "query { posts(community: 1, topic: 1, last: 1) { nodes { hidden body } } }";
    assert_eq!(
        answer(&chain, Some(bob), hidden)["posts"]["nodes"],
        serde_json::json!([{"hidden": true, "body": ""}])
    );
    assert_ne!(
        answer(&chain, Some(alice), hidden)["posts"]["nodes"][0]["body"],
        ""
    );
    assert_eq!(answer(&chain, Some(alice), "query { reviewQueue(community: 1) { nodes { post } } staffLog(community: 1, last: 1) { nodes { kind actor { account } target { account } } } }")["staffLog"]["nodes"], serde_json::json!([{"kind": 1, "actor": {"account": "alice"}, "target": {"account": "mallory"}}]));
    Ok(())
}

/// The query service has two doors and no other: `POST /pql` and
/// `GET /pql-schema`. Every field of the schema is answered there, the
/// refusals are the fields' errors, and there is no `/graphql`: query text
/// is not parsed by the service.
#[psibase::test_case(packages("Forum"))]
fn the_query_service_answers_pql_and_nothing_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol, _] = people(&chain)?;
    let id = Wrapper::push_from(&chain, alice)
        .createCommunity(
            "founders".into(),
            1,
            30,
            "F".into(),
            "Founders".into(),
            "A few".into(),
        )
        .get()?;
    Wrapper::push_from(&chain, bob).join(id).get()?;
    for n in 0..3 {
        let (brotli, len, body) = text("hello");
        Wrapper::push_from(&chain, alice)
            .newTopic(id, 1, format!("Topic {n}"), brotli, len, body)
            .get()?;
        chain.start_block();
    }
    let (brotli, len, body) = text("a reply");
    Wrapper::push_from(&chain, bob)
        .reply(id, 1, 1, vec![alice], brotli, len, body)
        .get()?;
    Wrapper::push_from(&chain, alice)
        .like(id, 1, 2, true)
        .get()?;

    for query in [
        "{ communities(first: 5) { edges { cursor node { id slug name glyph hue description owner membersOnly inviteOnly membersInvite members topics posts } } pageInfo { hasNextPage hasPreviousPage startCursor endCursor } } }",
        "{ community(slug: \"founders\") { id name seq } communityById(id: 9) { id } pulse(community: 1) }",
        "{ categories(community: 1) { id name description hue staffOnly topics } pinned(community: 1) { id } }",
        "{ topics(community: 1, first: 2) { edges { cursor node { id category title pinned closed unlisted author { no account } created bumped replies likes lastPoster { no account } posters { no account } } } pageInfo { hasNextPage endCursor } } }",
        "{ topics(community: 1, category: 1, last: 1) { nodes { id title } pageInfo { hasPreviousPage startCursor } } topic(community: 1, id: 1) { title replies } }",
        "{ posts(community: 1, topic: 1, first: 10) { edges { cursor node { number author { no account } time replyTo edited deleted hidden brotli textLen body mentions { no account } likes liked } } } }",
        "{ likes(community: 1, topic: 1, post: 2) { nodes { no account } } members(community: 1) { nodes { no account role topics posts likesReceived lastPost } } staff(community: 1) { nodes { account } } }",
        "{ member(community: 1, account: \"bob\") { no posts } memberPosts(community: 1, member: 2) { nodes { topic post time title } } }",
        "{ myCommunities(user: \"bob\") { nodes { community slug name glyph hue memberNo role standing until owner } } membership(community: 1, user: \"bob\") { role } }",
    ] {
        let reply = ask(&chain, Some(bob), query);
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        let data = reply["data"].as_object().unwrap_or_else(|| panic!("{query}: {reply}"));
        // Every field that was asked for is there, under its own name.
        assert!(!data.is_empty() && data.keys().all(|key| query.contains(key.as_str())), "{query}: {reply}");
    }
    let one = ask(&chain, Some(bob), "{ community(slug: \"founders\") { id name owner members topics posts } communityById(id: 9) { id } pulse(community: 1) member(community: 1, account: \"bob\") { no posts } }");
    assert_eq!(
        one["data"]["community"],
        serde_json::json!({"id": 1, "name": "Founders", "owner": "alice", "members": 2, "topics": 3, "posts": 4})
    );
    assert_eq!(
        (
            one["data"]["communityById"].clone(),
            one["data"]["member"].clone()
        ),
        (
            serde_json::Value::Null,
            serde_json::json!({"no": 2, "posts": 1})
        )
    );
    assert!(
        one["data"]["pulse"].as_u64().is_some_and(|seq| seq > 0),
        "{one}"
    );

    // A members-only community stays shut: the refused field is null and
    // its error says why; a field beside it that may be read is answered.
    for query in [
        "{ topics(community: 1) { nodes { title } } }",
        "{ notifications(community: 1, user: \"bob\") { nodes { kind } } }",
    ] {
        let refused = ask(&chain, Some(carol), query);
        assert!(
            refused["errors"].to_string().contains("permission denied"),
            "{query}: {refused}"
        );
    }
    let partly = ask(
        &chain,
        None,
        "{ topics(community: 1) { nodes { title } } community(slug: \"founders\") { name } }",
    );
    assert_eq!(
        partly["data"],
        serde_json::json!({"topics": null, "community": {"name": "Founders"}})
    );
    assert_eq!(
        partly["errors"][0]["message"],
        "permission denied: this community shows its content to members only"
    );
    assert_eq!(partly["errors"][0]["path"], serde_json::json!(["topics"]));
    // A query that does not meet the schema is refused by the client, unsent.
    assert!(ask(&chain, Some(bob), "{ noSuchField }")["errors"]
        .to_string()
        .contains("noSuchField"));

    // The doors. A body that is no pql request is refused in the answer;
    // GraphQL text has no door at all, nor has GraphiQL.
    let login = chain.login(bob, FORUM)?;
    assert_eq!(chain.get(FORUM, "/pql-schema")?.status, 200);
    let not_pql = chain.post_auth(
        FORUM,
        "/pql",
        HttpBody {
            contentType: "application/octet-stream".into(),
            body: b"{ pulse }".to_vec().into(),
        },
        &login,
    )?;
    assert_eq!(
        (not_pql.status, not_pql.body.first().copied()),
        (200, Some(1)),
        "refused, in the answer"
    );
    // (The query service itself has none. Where the chain's `http` has the
    // virtual `/graphql`, text is answered there, through `/pql`: the next test.)
    if !has_virtual_graphql(&chain) {
        let as_text = chain.post_auth(
            FORUM,
            "/graphql",
            HttpBody::graphql("{ pulse(community: 1) }"),
            &login,
        )?;
        assert_eq!(
            as_text.status,
            404,
            "{}",
            String::from_utf8_lossy(&as_text.body)
        );
    }
    assert_eq!(chain.get(FORUM, "/graphiql.html")?.status, 404);

    // The site is kept in Files (the folder `site` of the forum's files),
    // not in `sites`: the query service serves the page, the client
    // plugin and the terminal view from there.
    for file in ["/index.html", "/client/client-plugin.wasm", "/cli/cli.wasm"] {
        // Files keeps them compressed, so they are asked for as a browser asks.
        let reply = chain.http(&HttpRequest {
            host: "forum.psibase.io".into(),
            method: "GET".into(),
            target: file.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new(
                "Accept-Encoding",
                "gzip, deflate, br, zstd",
            )],
        })?;
        assert_eq!(reply.status, 200, "{file}");
    }
    Ok(())
}

/// GraphQL text POSTed to the forum's `/graphql` (a tool without a host)
/// is answered by the node's virtual door: `http` has the text compiled,
/// asks the forum's `/pql` as the request would have been delivered (the
/// same host and session), and the answer is the GraphQL response the same
/// query gets as pql. The forum's own code has no part in it. A service
/// that answers `/graphql` itself is asked as it always was.
#[psibase::test_case(packages("Forum"))]
fn graphql_text_is_answered_through_the_nodes_virtual_door(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    if !has_virtual_graphql(&chain) {
        // Packages from before the virtual door (see `has_virtual_graphql`).
        println!("SKIPPED: this chain's http package has no virtual /graphql (no http+2)");
        return Ok(());
    }
    let [alice, bob, carol, _] = people(&chain)?;
    // Members only: what it holds is refused to anybody else.
    let id = Wrapper::push_from(&chain, alice)
        .createCommunity(
            "founders".into(),
            1,
            30,
            "F".into(),
            "Founders".into(),
            "A few".into(),
        )
        .get()?;
    Wrapper::push_from(&chain, bob).join(id).get()?;
    for n in 0..5 {
        let (brotli, len, body) = text("hello");
        Wrapper::push_from(&chain, alice)
            .newTopic(id, 1, format!("Topic {n}"), brotli, len, body)
            .get()?;
        chain.start_block();
    }

    // Not signed in: what anybody may read, 64-bit numbers and accounts as a text door writes them.
    let open = same_as_text(&chain, None, "{ communities(first: 5) { edges { cursor node { id slug name owner members topics posts } } pageInfo { hasNextPage endCursor } } pulse(community: 1) }");
    assert_eq!(
        open["data"]["communities"]["edges"][0]["node"]["owner"],
        "alice"
    );
    assert!(open.get("errors").is_none(), "{open}");

    // Signed in, as a member: the session reaches the service with the
    // query. A connection, a page at a time, by its cursors.
    let page = |args: &str| {
        same_as_text(&chain, Some(bob), &format!("query {{ topics(community: 1, {args}) {{ edges {{ cursor node {{ id title author {{ account }} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}"))["data"]["topics"].clone()
    };
    let ids = |page: &serde_json::Value| -> Vec<u64> {
        page["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| edge["node"]["id"].as_u64().unwrap())
            .collect()
    };
    let first = page("first: 2");
    assert_eq!(
        (ids(&first), first["pageInfo"]["hasNextPage"].clone()),
        (vec![5, 4], true.into())
    );
    let end = first["pageInfo"]["endCursor"].as_str().unwrap().to_string();
    let second = page(&format!("first: 2, after: \"{end}\""));
    assert_eq!(
        (ids(&second), second["pageInfo"]["hasPreviousPage"].clone()),
        (vec![3, 2], true.into())
    );
    assert_eq!(ids(&page("last: 1")), [1]);
    // An argument that is an account, and what is the asker's own.
    let mine = same_as_text(&chain, Some(bob), "{ myCommunities(user: \"bob\") { nodes { slug role } } member(community: 1, account: \"bob\") { no } }");
    assert_eq!(
        mine["data"]["myCommunities"]["nodes"][0]["slug"],
        "founders"
    );

    // A private query is refused to another and to nobody, in the service's
    // words and at the field's path; what may be read beside it is answered.
    for (user, why) in [
        (Some(carol), "permission denied"),
        (
            None,
            "permission denied: this community shows its content to members only",
        ),
    ] {
        let refused = same_as_text(
            &chain,
            user,
            "{ topics(community: 1) { nodes { title } } community(slug: \"founders\") { name } }",
        );
        assert_eq!(
            refused["data"],
            serde_json::json!({"topics": null, "community": {"name": "Founders"}})
        );
        assert!(
            refused["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains(why),
            "{refused}"
        );
        assert_eq!(refused["errors"][0]["path"], serde_json::json!(["topics"]));
    }
    let anothers = same_as_text(
        &chain,
        Some(carol),
        "{ notifications(community: 1, user: \"bob\") { nodes { kind } } }",
    );
    assert!(
        anothers["errors"].to_string().contains("permission denied"),
        "{anothers}"
    );
    // A cursor that is none of the list's: the service's field error.
    assert!(same_as_text(
        &chain,
        Some(bob),
        "{ topics(community: 1, after: \"zz\") { edges { cursor } } }"
    )["errors"]
        .to_string()
        .contains("not a cursor of this list"));

    // A query the schema does not have: a GraphQL response that says what
    // and where, with no data; nothing was asked of the service.
    let bad = ask_as_text(
        &chain,
        Some(bob),
        HttpBody::graphql("{ pulse(community: 1)\n  noSuchField }"),
    );
    let said: serde_json::Value = serde_json::from_slice(&bad.body).unwrap();
    assert_eq!((bad.status, said.get("data")), (200, None), "{said}");
    let message = said["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("noSuchField") && message.contains("line 2"),
        "{said}"
    );
    let not_graphql: serde_json::Value = serde_json::from_slice(
        &ask_as_text(&chain, None, HttpBody::graphql("{ pulse(community: 1) ")).body,
    )
    .unwrap();
    assert!(
        not_graphql.get("data").is_none() && not_graphql["errors"][0]["message"].is_string(),
        "{not_graphql}"
    );
    // A text nested deeper than a query may be is refused in words, whatever it nests.
    for deep in [
        format!(
            "{}pulse(community: 1){}",
            "{ a ".repeat(200),
            " }".repeat(200)
        ),
        format!(
            "{{ communities(first: {}1{}) {{ nodes {{ id }} }} }}",
            "[".repeat(300),
            "]".repeat(300)
        ),
    ] {
        let reply = ask_as_text(&chain, None, HttpBody::graphql(&deep));
        let said: serde_json::Value = serde_json::from_slice(&reply.body).unwrap_or_else(|error| {
            panic!(
                "{error}: {} {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            )
        });
        assert!(
            reply.status == 200
                && said.get("data").is_none()
                && said["errors"][0]["message"].is_string(),
            "{said}"
        );
    }
    // Too large a text is refused before it is parsed.
    let large: serde_json::Value = serde_json::from_slice(
        &ask_as_text(
            &chain,
            None,
            HttpBody::graphql(&format!(
                "{{ pulse(community: 1) }} #{}",
                "x".repeat(70_000)
            )),
        )
        .body,
    )
    .unwrap();
    assert!(
        large["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("larger than"),
        "{large}"
    );

    // Variables and an operation's name, as `application/json`.
    let with_variables = serde_json::json!({ "query": "query A { pulse(community: 1) } query B($slug: String!) { community(slug: $slug) { name } }", "variables": { "slug": "founders" }, "operationName": "B" });
    let reply = ask_as_text(
        &chain,
        None,
        HttpBody {
            contentType: "application/json".into(),
            body: serde_json::to_vec(&with_variables).unwrap().into(),
        },
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&reply.body).unwrap(),
        serde_json::json!({"data": {"community": {"name": "Founders"}}})
    );

    // What a GraphQL tool asks first: the schema as SDL (`GET`), and introspection; both from the schema the service publishes.
    let sdl = chain.get(FORUM, "/graphql")?;
    assert!(
        sdl.status == 200
            && sdl.contentType == "text/plain"
            && String::from_utf8_lossy(&sdl.body).contains("communities("),
        "{}",
        String::from_utf8_lossy(&sdl.body)
    );
    let types = ask_as_text(
        &chain,
        None,
        HttpBody::graphql("{ __schema { queryType { name } } }"),
    );
    let types: serde_json::Value = serde_json::from_slice(&types.body).unwrap_or_else(|error| {
        panic!(
            "{error}: {} {}",
            types.status,
            String::from_utf8_lossy(&types.body)
        )
    });
    assert!(
        types["data"]["__schema"]["queryType"]["name"].is_string(),
        "{types}"
    );

    // The forum's own doors are what they were: pql for a client's host.
    assert_eq!(chain.get(FORUM, "/pql-schema")?.status, 200);
    assert_eq!(
        answer(&chain, Some(bob), "{ pulse(community: 1) }")["pulse"]
            .as_u64()
            .map(|seq| seq > 0),
        Some(true)
    );

    // A service that answers `/graphql` itself (it publishes no pql schema)
    // is asked as it always was: its own engine's answer, and its own
    // words for a query it does not have. The service is `producers`: one
    // of the C++ query services not yet moved to compiled queries
    // (gofractally/psibase#3079; `accounts` was the example here until it
    // was). When `producers` is moved, this part moves to another such
    // service or, when none is left, goes. Its answer is the test chain's
    // one producer, the account the tester boots the chain with.
    #[derive(serde::Deserialize)]
    struct Producer {
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Data {
        producers: Vec<Producer>,
    }
    #[derive(serde::Deserialize)]
    struct Reply {
        data: Data,
    }
    for _ in 0..2 {
        let own: Reply = chain.graphql(account!("producers"), "query { producers { name } }")?;
        assert_eq!(
            own.data
                .producers
                .iter()
                .map(|producer| producer.name.as_str())
                .collect::<Vec<_>>(),
            [psibase::tester::PRODUCER_ACCOUNT.to_string()]
        );
    }
    let no_schema = chain.get(account!("producers"), "/pql-schema")?;
    assert!(
        no_schema.status != 200 || no_schema.contentType != "application/octet-stream",
        "producers publishes no pql schema"
    );
    let own_refusal = chain.post(
        account!("producers"),
        "/graphql",
        HttpBody::graphql("{ noSuchField }"),
    )?;
    assert!(
        String::from_utf8_lossy(&own_refusal.body).contains("noSuchField"),
        "{}",
        String::from_utf8_lossy(&own_refusal.body)
    );
    Ok(())
}

/// A query as the client plugin asks it: GraphQL text to its host, which
/// compiles it and asks the forum's `/pql` (here psio's client over the
/// test chain, as in [`ask`]), and the GraphQL answer read by the plugin's
/// own reader (`answers::data`): `whole`, a refused field is the failure.
fn as_the_plugin(
    chain: &Chain,
    user: AccountNumber,
    query: &str,
    whole: bool,
) -> psibase_client_plugin::Result<serde_json::Value> {
    crate::answers::data(
        &serde_json::to_vec(&ask(chain, Some(user), query)).unwrap(),
        whole,
    )
}

/// The client plugin's own query text, as it builds it, meets the schema
/// (compiled as its host compiles it): every list it asks for is answered
/// without an error, and a refusal is the error.
#[psibase::test_case(packages("Forum"))]
fn the_client_plugins_queries_are_answered(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::answers::{self, paged};
    use psibase_client_plugin::Page;
    let [alice, bob, _, _] = people(&chain)?;
    let id = Wrapper::push_from(&chain, alice)
        .createCommunity(
            "psibase-dev".into(),
            0,
            210,
            "ψ".into(),
            "psibase dev".into(),
            "".into(),
        )
        .get()?;
    Wrapper::push_from(&chain, bob).join(id).get()?;
    let (brotli, len, body) = text("hello");
    Wrapper::push_from(&chain, alice)
        .newTopic(id, 1, "One".into(), brotli, len, body)
        .get()?;
    let (brotli, len, body) = text("a reply");
    Wrapper::push_from(&chain, bob)
        .reply(id, 1, 1, vec![alice], brotli, len, body)
        .get()?;
    Wrapper::push_from(&chain, bob).flag(id, 1, 1, 1).get()?;
    Wrapper::push_from(&chain, alice)
        .setRole(id, bob, 1)
        .get()?;

    let first = Page::first(10);
    let last = answers::from_the_end(&first);
    let community = format!("community: {id}");
    let user = format!("user: {}", answers::quoted("alice"));
    for (asked, rows) in [
        (paged("communities", "", &first, answers::COMMUNITY), 1),
        (
            paged("myCommunities", &user, &first, answers::MEMBERSHIP),
            1,
        ),
        (paged("staff", &community, &first, answers::MEMBER), 2),
        (paged("topics", &community, &first, answers::TOPIC), 1),
        (
            paged(
                "topics",
                &format!("{community}, category: 1"),
                &first,
                answers::TOPIC,
            ),
            1,
        ),
        (
            paged(
                "posts",
                &format!("{community}, topic: 1"),
                &first,
                answers::POST,
            ),
            2,
        ),
        (
            paged(
                "likes",
                &format!("{community}, topic: 1, post: 1"),
                &first,
                answers::MEMBER_REF,
            ),
            0,
        ),
        (paged("members", &community, &first, answers::MEMBER), 2),
        (
            paged(
                "memberPosts",
                &format!("{community}, member: 2"),
                &first,
                answers::POST_REF,
            ),
            1,
        ),
        (
            paged(
                "notifications",
                &format!("{community}, {user}"),
                &last,
                answers::NOTIFICATION,
            ),
            1,
        ),
        (paged("reviewQueue", &community, &first, answers::FLAG), 1),
        (paged("staffLog", &community, &last, answers::LOG_ENTRY), 1),
    ] {
        let data = as_the_plugin(&chain, alice, &format!("query {{ {asked} }}"), true)
            .unwrap_or_else(|error| panic!("{asked}: {error}"));
        let (name, list) = data.as_object().unwrap().iter().next().unwrap();
        assert_eq!(
            list["edges"].as_array().map(|edges| edges.len()),
            Some(rows),
            "{asked}: {data}"
        );
        // And the plugin's own reading of it takes every row.
        assert_eq!(
            answers::page(&data, name, 0, |row: serde_json::Value| row)
                .unwrap()
                .edges
                .len(),
            rows,
            "{asked}"
        );
    }
    let seqs = as_the_plugin(
        &chain,
        alice,
        &format!("query {{ {} }}", answers::newest_seqs("alice", &[id])),
        true,
    )
    .unwrap();
    assert_eq!(answers::seqs(&seqs, id), [1]);
    // The subscription's query, and a single row with an account as its argument.
    assert!(as_the_plugin(&chain, alice, "query { pulse(community: 0) }", true).is_ok());
    let member = as_the_plugin(
        &chain,
        alice,
        &format!(
            "query {{ member(community: {id}, account: {}) {{ {} }} }}",
            answers::quoted("bob"),
            answers::MEMBER
        ),
        true,
    )
    .unwrap();
    assert_eq!(
        (
            member["member"]["no"].clone(),
            member["member"]["role"].clone()
        ),
        (2.into(), 1.into())
    );
    // What is another's is refused, and the refusal is the failure: whole,
    // it is the error; asked for in part, the field is null beside the rest.
    let anothers = format!(
        "query {{ {} {} }}",
        paged(
            "myCommunities",
            &format!("user: {}", answers::quoted("bob")),
            &first,
            answers::MEMBERSHIP
        ),
        paged("staff", &community, &first, answers::MEMBER)
    );
    assert_eq!(
        as_the_plugin(&chain, alice, &anothers, true)
            .unwrap_err()
            .to_string(),
        "permission denied: this is answered to 'bob' only, signed in to forum"
    );
    let rest = as_the_plugin(&chain, alice, &anothers, false).unwrap();
    assert!(
        rest["myCommunities"].is_null()
            && rest["staff"]["edges"]
                .as_array()
                .is_some_and(|staff| staff.len() == 2),
        "{rest}"
    );
    Ok(())
}

/// `Db`'s `next` and `prev` (the searches `kv_first` and `kv_last`) against
/// `forum_core`'s map, on the chain's database: every key of a small set
/// and some that are not rows, with every length of prefix, over the empty
/// database, the full one and some between. The keys hold what the bounds
/// turn on: the empty key, a key that is another's prefix, 0 and 255 at
/// the end, and a prefix of 255s only, which has no end.
#[psibase::test_case(packages("Forum"))]
fn a_keys_neighbours_are_the_maps_at_every_bound(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use forum_core::store::{Mem, Read, Store};
    // A test writes the chain's rows between blocks only.
    chain.finish_block();
    chain.select_chain();
    let mut db = crate::Db::open(KvMode::ReadWrite);
    // Nothing was done yet: the service has no row.
    assert_eq!(db.next(&[], 0), None);
    assert_eq!(db.prev(&[255, 255, 255, 255], 0), None);

    let keys: [&[u8]; 11] = [
        &[],
        &[0],
        &[0, 0],
        &[1],
        &[1, 0],
        &[1, 255],
        &[1, 255, 0],
        &[2],
        &[255],
        &[255, 255],
        &[255, 255, 7],
    ];
    let asked: [&[u8]; 6] = [
        &[0, 1],
        &[1, 1],
        &[1, 254, 255],
        &[3],
        &[255, 0],
        &[255, 255, 255],
    ];
    let mut mem = Mem::default();
    let mut compared = 0;
    for present in [
        0u32,
        1,
        1 << 3,
        1 << 10,
        0b101_0101_0101,
        0b010_1010_1010,
        0b000_0111_1000,
        0b111_0000_0000,
        0b111_1111_1111,
    ] {
        for (i, key) in keys.iter().enumerate() {
            if present & (1 << i) != 0 {
                db.put(key, &[i as u8]);
                mem.put(key, &[i as u8]);
            } else {
                db.remove(key);
                mem.remove(key);
            }
            assert_eq!(db.get(key), mem.get(key), "{key:?} in {present:b}");
        }
        for at in keys.iter().chain(&asked) {
            for prefix in 0..=at.len() {
                assert_eq!(
                    db.next(at, prefix),
                    mem.next(at, prefix),
                    "next({at:?}, {prefix}) in {present:b}"
                );
                assert_eq!(
                    db.prev(at, prefix),
                    mem.prev(at, prefix),
                    "prev({at:?}, {prefix}) in {present:b}"
                );
                compared += 2;
            }
        }
    }
    // 9 sets of rows, 2 searches, and a prefix of every length of the 17 keys.
    assert_eq!(compared, 9 * 2 * 48);
    Ok(())
}

/// The same bounds through the query service, whose searches the node
/// answers: a list between two others' rows is empty while it has none,
/// and is its own rows only, from either end, when it has some.
#[psibase::test_case(packages("Forum"))]
fn a_list_ends_where_its_neighbours_begin(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [alice, ..] = people(&chain)?;
    for (n, slug) in ["before", "between", "after"].into_iter().enumerate() {
        let id = Wrapper::push_from(&chain, alice)
            .createCommunity(slug.into(), 0, 210, "ψ".into(), slug.into(), "".into())
            .get()?;
        assert_eq!(id as usize, n + 1);
    }
    let topic = |community: u32, title: &str| -> Result<u32, psibase::Error> {
        let (brotli, len, body) = text("the first post");
        let id = Wrapper::push_from(&chain, alice)
            .newTopic(community, 1, title.into(), brotli, len, body)
            .get()?;
        chain.start_block();
        Ok(id)
    };
    for community in [1, 3] {
        for n in 0..2 {
            topic(community, &format!("of {community}, {n}"))?;
        }
    }
    let page = |args: &str| {
        answer(&chain, None, &format!("query {{ topics(community: 2, {args}) {{ edges {{ cursor node {{ title }} }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"))["topics"].clone()
    };
    let titles = |page: &serde_json::Value| -> Vec<String> {
        page["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| edge["node"]["title"].as_str().unwrap().to_string())
            .collect()
    };
    let more = |page: &serde_json::Value| {
        (
            page["pageInfo"]["hasPreviousPage"].as_bool().unwrap(),
            page["pageInfo"]["hasNextPage"].as_bool().unwrap(),
        )
    };

    // No row of its own, rows on both sides.
    for args in [
        "first: 10",
        "last: 10",
        "category: 1, first: 10",
        "category: 1, last: 10",
    ] {
        let none = page(args);
        assert_eq!(
            (titles(&none), more(&none)),
            (vec![], (false, false)),
            "{args}"
        );
    }

    for title in ["a", "b", "c"] {
        topic(2, title)?;
    }
    // Most recent first.
    let all = page("first: 10");
    assert_eq!(
        (titles(&all), more(&all)),
        (
            vec!["c".to_string(), "b".into(), "a".into()],
            (false, false)
        )
    );
    assert_eq!(page("last: 10"), all);
    assert_eq!(page("category: 1, last: 10"), all);
    let cursor = |n: usize| all["edges"][n]["cursor"].as_str().unwrap().to_string();
    // The first row and the last, and what is beyond each: nothing.
    let first = page("first: 1");
    assert_eq!(
        (titles(&first), more(&first)),
        (vec!["c".to_string()], (false, true))
    );
    let last = page("last: 1");
    assert_eq!(
        (titles(&last), more(&last)),
        (vec!["a".to_string()], (true, false))
    );
    assert_eq!(
        titles(&page(&format!("last: 10, before: \"{}\"", cursor(0)))),
        Vec::<String>::new()
    );
    assert_eq!(
        titles(&page(&format!("first: 10, after: \"{}\"", cursor(2)))),
        Vec::<String>::new()
    );
    // And from a row toward each end.
    assert_eq!(
        titles(&page(&format!("first: 10, after: \"{}\"", cursor(0)))),
        ["b", "a"]
    );
    assert_eq!(
        titles(&page(&format!("last: 10, before: \"{}\"", cursor(2)))),
        ["c", "b"]
    );
    assert_eq!(
        titles(&page(&format!("last: 1, before: \"{}\"", cursor(1)))),
        ["c"]
    );
    assert_eq!(
        titles(&page(&format!("first: 1, after: \"{}\"", cursor(1)))),
        ["a"]
    );
    Ok(())
}
