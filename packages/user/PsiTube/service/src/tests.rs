#![allow(non_snake_case)]

use crate::tables::*;
use crate::{Publish, Wrapper, LIST, MAX_DURATION_MS, PUBLIC, SIGNED_IN};
use psibase::*;

const PSITUBE: AccountNumber = Wrapper::SERVICE;
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const HOST: AccountNumber = account!("hosta");
const OTHER: AccountNumber = account!("hostb");

macro_rules! error {
    ($result:expr) => {
        $result.trace.error_text().unwrap_or_default()
    };
}

fn people(chain: &Chain) {
    for who in [ALICE, BOB] {
        chain.new_account(who).unwrap();
    }
}

/// The content id of a raw block whose digest is all `n`.
fn block(n: u8) -> [u8; 36] {
    let mut id = [n; 36];
    id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
    id
}

/// A file's id (dag-pb) over the same digest: not a block's.
fn file(n: u8) -> [u8; 36] {
    let mut id = block(n);
    id[1] = 0x70;
    id
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn video(title: &str, n: u8, read: u8) -> Publish {
    Publish {
        title: title.to_string(),
        manifest: block(n),
        thumbnail: block(n + 100).to_vec(),
        description: Vec::new(),
        hosts: vec![HOST],
        duration_ms: 60_000,
        width: 640,
        height: 360,
        bytes: 7_521_747,
        read,
    }
}

fn row(id: u64) -> Option<Video> {
    VideoTable::with_service(PSITUBE).get_index_pk().get(&id)
}

/// The answer to a query asked by `user` (None: nobody signed in).
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let session = user
        .map(|user| chain.login(user, PSITUBE).unwrap())
        .unwrap_or_default();
    let reply: serde_json::Value = chain.graphql_auth(PSITUBE, query, &session).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

/// The same question asked THROUGH ANOTHER APP'S HOST, where `user` is signed in: what another app's
/// page can do with its user's session. The node hands it on as a request from nobody.
fn passed_on(chain: &Chain, through: AccountNumber, user: AccountNumber, query: &str) -> serde_json::Value {
    let session = chain.login(user, through).unwrap();
    let body = HttpBody::graphql(query);
    let reply = chain
        .http(&HttpRequest {
            host: format!("{through}.psibase.io"),
            method: "POST".into(),
            target: format!("/proxy/{PSITUBE}/graphql").into(),
            contentType: body.contentType,
            body: body.body,
            headers: vec![HttpHeader::new("Authorization", &format!("Bearer {session}"))],
        })
        .unwrap();
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

fn ids(page: &serde_json::Value) -> Vec<String> {
    page["videos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap().to_string())
        .collect()
}

const FIELDS: &str = "id owner title manifest thumbnail description hosts durationMs width height bytes read published";

#[psibase::test_case(packages("PsiTube"))]
fn a_video_is_published_by_its_owner_and_read_back_whole(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    let id = Wrapper::push_from(&chain, ALICE).publish(video("First light", 1, SIGNED_IN)).get()?;
    assert_eq!(id, 1);
    let second = Wrapper::push_from(&chain, BOB)
        .publish(Publish { hosts: vec![HOST, OTHER], description: block(9).to_vec(), ..video("Bob's", 2, PUBLIC) })
        .get()?;
    assert_eq!(second, 2, "ids come from one counter");

    let kept = row(1).unwrap();
    assert_eq!((kept.owner, kept.title.as_str(), kept.manifest, kept.read), (ALICE, "First light", block(1), SIGNED_IN));
    assert!(kept.published > 0);

    // One question answers everything a page needs to start it.
    let got = ask(&chain, Some(BOB), &format!("{{ video(id: \"1\") {{ {FIELDS} }} }}"));
    assert_eq!(
        got["video"],
        serde_json::json!({
            "id": "1", "owner": "alice", "title": "First light",
            "manifest": hex(&block(1)), "thumbnail": hex(&block(101)), "description": "",
            "hosts": ["hosta"], "durationMs": 60000, "width": 640, "height": 360,
            "bytes": "7521747", "read": 2, "published": kept.published,
        })
    );
    let got = ask(&chain, Some(ALICE), "{ video(id: \"2\") { hosts description } }");
    assert_eq!(got["video"], serde_json::json!({ "hosts": ["hosta", "hostb"], "description": hex(&block(9)) }));
    Ok(())
}

#[psibase::test_case(packages("PsiTube"))]
fn what_is_not_a_record_is_refused_and_nothing_is_written(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    let good = video("A title", 1, SIGNED_IN);
    let refused = |change: &dyn Fn(&mut Publish)| {
        let mut bad = good.clone();
        change(&mut bad);
        error!(Wrapper::push_from(&chain, ALICE).publish(bad))
    };
    assert!(refused(&|v| v.title = "  ".into()).contains("a video has a title"));
    assert!(refused(&|v| v.title = "x".repeat(201)).contains("at most 200 bytes"));
    assert!(refused(&|v| v.title = "two\nlines".into()).contains("one line of text"));
    assert!(refused(&|v| v.manifest = file(1)).contains("the manifest is a raw block's content id"));
    assert!(refused(&|v| v.manifest = [0; 36]).contains("the manifest is a raw block's content id"));
    assert!(refused(&|v| v.thumbnail = file(2).to_vec()).contains("the thumbnail is a raw block's content id, or empty"));
    assert!(refused(&|v| v.thumbnail = vec![1, 2, 3]).contains("the thumbnail is a raw block's content id, or empty"));
    assert!(refused(&|v| v.description = vec![7; 36]).contains("the description is a raw block's content id, or empty"));
    assert!(refused(&|v| v.hosts.clear()).contains("one to four hosts"));
    assert!(refused(&|v| v.hosts = vec![HOST; 5]).contains("one to four hosts"));
    assert!(refused(&|v| v.hosts = vec![HOST, HOST]).contains("named once"));
    assert!(refused(&|v| v.hosts = vec![AccountNumber::new(0)]).contains("each host is an account"));
    assert!(refused(&|v| v.duration_ms = 0).contains("up to four hours"));
    assert!(refused(&|v| v.duration_ms = MAX_DURATION_MS + 1).contains("up to four hours"));
    assert!(refused(&|v| v.width = 0).contains("a video has a size"));
    assert!(refused(&|v| v.bytes = 0).contains("a video has bytes"));
    assert!(refused(&|v| v.read = 0).contains("read is 1"));
    assert!(refused(&|v| v.read = 4).contains("read is 1"));
    assert!(row(1).is_none(), "nothing was written");
    // At the bounds it is taken; the first id is still 1.
    let id = Wrapper::push_from(&chain, ALICE)
        .publish(Publish { title: "x".repeat(200), duration_ms: MAX_DURATION_MS, thumbnail: Vec::new(), hosts: vec![HOST, OTHER, ALICE, BOB], ..good.clone() })
        .get()?;
    assert_eq!(id, 1);
    Ok(())
}

#[psibase::test_case(packages("PsiTube"))]
fn only_its_owner_edits_or_removes_a_video(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    Wrapper::push_from(&chain, ALICE).publish(video("Mine", 1, SIGNED_IN)).get()?;
    let before = row(1).unwrap();

    assert!(error!(Wrapper::push_from(&chain, BOB).edit(1, "Bob's now".into(), vec![], vec![], PUBLIC)).contains("only its owner"));
    assert!(error!(Wrapper::push_from(&chain, BOB).remove(1)).contains("only its owner"));
    assert!(error!(Wrapper::push_from(&chain, ALICE).edit(7, "x".into(), vec![], vec![], PUBLIC)).contains("no such video"));
    assert!(error!(Wrapper::push_from(&chain, ALICE).edit(1, "".into(), vec![], vec![], PUBLIC)).contains("a video has a title"));
    assert!(error!(Wrapper::push_from(&chain, ALICE).edit(1, "x".into(), vec![], vec![], 9)).contains("read is 1"));
    assert_eq!(row(1).unwrap(), before, "a refusal changed nothing");

    Wrapper::push_from(&chain, ALICE).edit(1, "Renamed".into(), vec![], block(5).to_vec(), LIST).get()?;
    let after = row(1).unwrap();
    assert_eq!((after.title.as_str(), after.thumbnail.len(), after.description, after.read), ("Renamed", 0, block(5).to_vec(), LIST));
    // The video itself is as it was.
    assert_eq!((after.manifest, after.duration_ms, after.bytes, after.published, after.owner), (before.manifest, before.duration_ms, before.bytes, before.published, ALICE));

    Wrapper::push_from(&chain, ALICE).remove(1).get()?;
    assert!(row(1).is_none());
    assert!(error!(Wrapper::push_from(&chain, ALICE).remove(1)).contains("no such video"));
    // An id is never given twice.
    assert_eq!(Wrapper::push_from(&chain, BOB).publish(video("Next", 2, PUBLIC)).get()?, 2);
    Ok(())
}

#[psibase::test_case(packages("PsiTube"))]
fn records_are_answered_by_who_asks(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    Wrapper::push_from(&chain, ALICE).publish(video("Public", 1, PUBLIC)).get()?;
    Wrapper::push_from(&chain, ALICE).publish(video("Signed in", 2, SIGNED_IN)).get()?;
    Wrapper::push_from(&chain, ALICE).publish(video("Listed", 3, LIST)).get()?;
    Wrapper::push_from(&chain, BOB).publish(video("Bob's", 4, SIGNED_IN)).get()?;
    let one = |id: u64| format!("{{ video(id: \"{id}\") {{ title }} }}");
    let latest = "{ latest { videos { id } hasNextPage } }";
    let channel = "{ channel(owner: \"alice\") { videos { id } hasNextPage } }";

    // NOBODY SIGNED IN (a guest): the records of PUBLIC videos, and no other.
    assert_eq!(ask(&chain, None, &one(1))["video"]["title"], "Public");
    for id in 2..=4 {
        assert!(ask(&chain, None, &one(id))["video"].is_null(), "video {id} is not a guest's to read");
    }
    assert_eq!(ids(&ask(&chain, None, latest)["latest"]), ["1"]);
    assert_eq!(ids(&ask(&chain, None, channel)["channel"]), ["1"]);
    assert_eq!(ids(&ask(&chain, None, "{ channel(owner: \"bob\") { videos { id } } }")["channel"]), Vec::<String>::new());

    // ANOTHER APP'S PAGE, with its user's session: the node hands it on from nobody, so it is a guest
    // and no more (the user's session there opens nothing here).
    assert_eq!(passed_on(&chain, account!("tokens"), ALICE, &one(1))["video"]["title"], "Public");
    for id in 2..=4 {
        assert!(passed_on(&chain, account!("tokens"), ALICE, &one(id))["video"].is_null());
    }
    assert_eq!(ids(&passed_on(&chain, account!("tokens"), ALICE, latest)["latest"]), ["1"]);

    // A SIGNED-IN ACCOUNT: levels 1 and 2; a listed video only as its owner.
    assert_eq!(ask(&chain, Some(BOB), &one(1))["video"]["title"], "Public");
    assert_eq!(ask(&chain, Some(BOB), &one(2))["video"]["title"], "Signed in");
    assert!(ask(&chain, Some(BOB), &one(3))["video"].is_null(), "a listed video is its owner's alone to read here");
    assert!(ask(&chain, Some(BOB), &one(99))["video"].is_null(), "and none is answered the same");
    assert_eq!(ask(&chain, Some(ALICE), &one(3))["video"]["title"], "Listed");
    assert_eq!(ids(&ask(&chain, Some(BOB), latest)["latest"]), ["4", "2", "1"]);
    assert_eq!(ids(&ask(&chain, Some(ALICE), latest)["latest"]), ["4", "3", "2", "1"]);
    assert_eq!(ids(&ask(&chain, Some(BOB), channel)["channel"]), ["2", "1"]);
    assert_eq!(ids(&ask(&chain, Some(ALICE), channel)["channel"]), ["3", "2", "1"]);
    assert_eq!(ids(&ask(&chain, Some(ALICE), "{ channel(owner: \"bob\") { videos { id } } }")["channel"]), ["4"]);
    assert_eq!(ids(&ask(&chain, Some(ALICE), "{ channel(owner: \"Not A Name\") { videos { id } } }")["channel"]), Vec::<String>::new());

    // What is not an id is no video.
    for junk in ["", "1 ", "+1", "0x1", "-1", "18446744073709551616"] {
        assert!(ask(&chain, Some(ALICE), &format!("{{ video(id: \"{junk}\") {{ title }} }}"))["video"].is_null());
    }
    Ok(())
}

#[psibase::test_case(packages("PsiTube"))]
fn pages_go_back_from_the_newest(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    for n in 1..=7u8 {
        let who = if n % 2 == 0 { BOB } else { ALICE };
        Wrapper::push_from(&chain, who).publish(video(&format!("Video {n}"), n, SIGNED_IN)).get()?;
    }
    let first = ask(&chain, Some(BOB), "{ latest(first: 3) { videos { id } hasNextPage endCursor } }");
    assert_eq!(ids(&first["latest"]), ["7", "6", "5"]);
    assert_eq!((first["latest"]["hasNextPage"].as_bool(), first["latest"]["endCursor"].as_str()), (Some(true), Some("5")));
    let next = ask(&chain, Some(BOB), "{ latest(first: 3, before: \"5\") { videos { id } hasNextPage endCursor } }");
    assert_eq!(ids(&next["latest"]), ["4", "3", "2"]);
    let last = ask(&chain, Some(BOB), "{ latest(first: 3, before: \"2\") { videos { id } hasNextPage } }");
    assert_eq!(ids(&last["latest"]), ["1"]);
    assert_eq!(last["latest"]["hasNextPage"], false);

    let mine = ask(&chain, Some(BOB), "{ channel(owner: \"alice\", first: 2) { videos { id } hasNextPage endCursor } }");
    assert_eq!(ids(&mine["channel"]), ["7", "5"]);
    assert_eq!(mine["channel"]["endCursor"], "5");
    let more = ask(&chain, Some(BOB), "{ channel(owner: \"alice\", first: 2, before: \"5\") { videos { id } hasNextPage } }");
    assert_eq!(ids(&more["channel"]), ["3", "1"]);
    assert_eq!(more["channel"]["hasNextPage"], false);

    let session = chain.login(BOB, PSITUBE).unwrap();
    let reply: serde_json::Value = chain.graphql_auth(PSITUBE, "{ latest(before: \"five\") { videos { id } } }", &session).unwrap();
    assert!(reply["errors"].to_string().contains("before is not a page's end"), "{reply}");
    Ok(())
}
