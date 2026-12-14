//! How the plugin writes its queries and reads the service's answers:
//! nothing that is not a name or a number goes into a query's text, and
//! an answer that is not about what was asked, or holds a member that is
//! not what it must be, is an error.

use psitube_client_plugin::{channel_query, latest_query, read_video, read_videos, video_query};
use serde_json::{json, Value};

const BLOCK: &str = "015512200909090909090909090909090909090909090909090909090909090909090909";
const FILE: &str = "017012200909090909090909090909090909090909090909090909090909090909090909";

fn row(id: u64, owner: &str) -> Value {
    json!({
        "id": id.to_string(), "owner": owner, "title": format!("Video {id}"),
        "manifest": BLOCK, "thumbnail": "", "description": BLOCK, "hosts": ["hosta"],
        "durationMs": 60000, "width": 640, "height": 360, "bytes": "7521747", "read": 2, "published": 2000000000u32,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn answer(data: Value) -> String {
    json!({ "data": data }).to_string()
}

#[test]
fn only_names_and_numbers_go_into_a_query() {
    assert!(video_query(7).contains("video(id: \"7\")"));
    assert!(channel_query("alice", 0).unwrap().contains("channel(owner: \"alice\", before: \"\")"));
    assert!(channel_query("alice", 12).unwrap().contains("before: \"12\""));
    assert!(latest_query(0).contains("latest(before: \"\")") && latest_query(5).contains("latest(before: \"5\")"));
    for bad in ["", "Bob", "a\"b", "a b", "a.b", "a\\", "waytoolongaccountname"] {
        assert!(channel_query(bad, 0).is_err(), "{bad:?}");
    }
}

#[test]
fn a_record_is_read_whole_or_not_at_all() {
    let video = read_video(7, &answer(json!({ "video": row(7, "alice") }))).unwrap().unwrap();
    assert_eq!((video.id, video.owner.as_str(), video.title.as_str(), video.bytes, video.read), (7, "alice", "Video 7", 7_521_747, 2));
    assert_eq!((video.manifest.len(), video.thumbnail.len(), video.description.len(), video.hosts.len()), (36, 0, 36, 1));
    // EVERY member, each from its own place in the answer (no two alike here, so one read for another shows).
    let mut other = vec![1u8, 0x55, 0x12, 0x20];
    other.extend([7u8; 32]);
    let mut all = row(7, "alice");
    all["thumbnail"] = json!(hex(&other));
    all["hosts"] = json!(["hosta", "hostb"]);
    all["width"] = json!(1280);
    all["height"] = json!(720);
    all["durationMs"] = json!(61_000);
    let mut block = vec![1u8, 0x55, 0x12, 0x20];
    block.extend([9u8; 32]);
    assert_eq!(
        read_video(7, &answer(json!({ "video": all }))).unwrap().unwrap(),
        psitube_client_plugin::api::Video {
            id: 7,
            owner: "alice".into(),
            title: "Video 7".into(),
            manifest: block.clone(),
            thumbnail: other,
            description: block,
            hosts: vec!["hosta".into(), "hostb".into()],
            duration_ms: 61_000,
            width: 1280,
            height: 720,
            bytes: 7_521_747,
            read: 2,
            published: 2_000_000_000,
        }
    );
    assert_eq!(read_video(7, &answer(json!({ "video": null }))).unwrap(), None);
    // Not the video that was asked for.
    assert!(read_video(8, &answer(json!({ "video": row(7, "alice") }))).is_err());

    let broken = |change: &dyn Fn(&mut Value)| {
        let mut r = row(7, "alice");
        change(&mut r);
        read_video(7, &answer(json!({ "video": r }))).is_err()
    };
    assert!(broken(&|r| r["manifest"] = json!(FILE)), "a file's id is not a block's");
    assert!(broken(&|r| r["manifest"] = json!("")));
    assert!(broken(&|r| r["thumbnail"] = json!("zz")));
    assert!(broken(&|r| r["owner"] = json!("Not A Name")));
    assert!(broken(&|r| r["hosts"] = json!([])));
    assert!(broken(&|r| r["hosts"] = json!(["a", "b", "c", "d", "e"])));
    assert!(broken(&|r| r["hosts"] = json!(["https://evil.example"])));
    assert!(broken(&|r| r["title"] = json!("two\nlines")));
    assert!(broken(&|r| r["title"] = json!("")));
    assert!(broken(&|r| r["read"] = json!(0)));
    assert!(broken(&|r| r["read"] = json!(4)));
    assert!(broken(&|r| r["width"] = json!(70000)));
    assert!(broken(&|r| r["durationMs"] = json!(0)));
    assert!(broken(&|r| r["bytes"] = json!(7521747)), "bytes come as text");
    assert!(broken(&|r| r["id"] = json!("0x7")));
    assert!(broken(&|r| { r.as_object_mut().unwrap().remove("published"); }));

    assert!(read_video(7, "not json").is_err());
    let refused = json!({ "errors": [{ "message": "permission denied: sign in" }] }).to_string();
    assert!(read_video(7, &refused).is_err());
}

#[test]
fn a_page_is_what_was_asked_for_and_goes_from_newer_to_older() {
    let page = |rows: Vec<Value>, more: bool, end: &str| answer(json!({ "channel": { "videos": rows, "hasNextPage": more, "endCursor": end } }));
    let got = read_videos("channel", Some("alice"), 0, &page(vec![row(9, "alice"), row(5, "alice")], true, "5")).unwrap();
    assert_eq!((got.videos.iter().map(|v| v.id).collect::<Vec<_>>(), got.next), (vec![9, 5], 5));
    let last = read_videos("channel", Some("alice"), 5, &page(vec![row(2, "alice")], false, "2")).unwrap();
    assert_eq!((last.videos.len(), last.next), (1, 0));
    let empty = read_videos("channel", Some("alice"), 0, &page(vec![], false, "")).unwrap();
    assert_eq!((empty.videos.len(), empty.next), (0, 0));
    // A page of rows the asker may not read, with more after it: no videos and a place to go on from.
    assert_eq!(read_videos("channel", Some("alice"), 0, &page(vec![], true, "40")).unwrap().next, 40);

    // Another channel's video; out of order; not before what was asked; a next page that goes nowhere.
    assert!(read_videos("channel", Some("alice"), 0, &page(vec![row(9, "bob")], false, "")).is_err());
    assert!(read_videos("channel", Some("alice"), 0, &page(vec![row(5, "alice"), row(9, "alice")], false, "")).is_err());
    assert!(read_videos("channel", Some("alice"), 5, &page(vec![row(5, "alice")], false, "")).is_err());
    assert!(read_videos("channel", Some("alice"), 0, &page(vec![row(9, "alice")], true, "")).is_err());
    assert!(read_videos("channel", Some("alice"), 0, &page(vec![row(9, "alice")], true, "12")).is_err());
    assert!(read_videos("channel", Some("alice"), 0, &page((1..=51).rev().map(|n| row(n, "alice")).collect(), false, "")).is_err());
    // The latest: any channel.
    let latest = answer(json!({ "latest": { "videos": [row(9, "bob"), row(5, "alice")], "hasNextPage": false, "endCursor": "5" } }));
    assert_eq!(read_videos("latest", None, 0, &latest).unwrap().videos.len(), 2);
}
