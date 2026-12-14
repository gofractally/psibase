use super::*;
use serde_json::json;

fn announce(offers: Value) -> Value {
    json!({ "action": "announce", "info_hash": "H", "peer_id": "A", "numwant": 5, "uploaded": 1, "downloaded": 2, "offers": offers })
}
fn offer(id: &str) -> Value {
    json!({ "offer_id": id, "offer": { "type": "offer", "sdp": format!("sdp of {id}") } })
}

#[test]
fn the_three_messages_are_read_and_nothing_else_is() {
    assert_eq!(
        read(&announce(json!([offer("o1"), offer("o2")])).to_string()),
        Some(Said::Announce {
            info_hash: "H".into(),
            peer_id: "A".into(),
            offers: vec![Offer { offer_id: "o1".into(), sdp: "sdp of o1".into() }, Offer { offer_id: "o2".into(), sdp: "sdp of o2".into() }],
        })
    );
    // An announce with no offers (the library's first), and one whose offers are not a list.
    assert_eq!(read(r#"{"action":"announce","info_hash":"H","peer_id":"A"}"#), Some(Said::Announce { info_hash: "H".into(), peer_id: "A".into(), offers: vec![] }));
    assert!(matches!(read(&announce(json!("x")).to_string()), Some(Said::Announce { offers, .. }) if offers.is_empty()));
    assert_eq!(
        read(r#"{"action":"announce","info_hash":"H","peer_id":"B","to_peer_id":"A","offer_id":"o1","answer":{"type":"answer","sdp":"s"}}"#),
        Some(Said::Answer { info_hash: "H".into(), peer_id: "B".into(), to_peer_id: "A".into(), offer_id: "o1".into(), sdp: "s".into() })
    );
    assert_eq!(read(r#"{"action":"announce","info_hash":"H","peer_id":"A","event":"stopped"}"#), Some(Said::Stopped { info_hash: "H".into(), peer_id: "A".into() }));

    for nothing in [
        "",
        "not json",
        "7",
        "null",
        r#"{"action":"scrape","info_hash":"H","peer_id":"A"}"#,
        r#"{"info_hash":"H","peer_id":"A"}"#,
        r#"{"action":"announce","peer_id":"A"}"#,
        r#"{"action":"announce","info_hash":"H"}"#,
        r#"{"action":"announce","info_hash":"","peer_id":"A"}"#,
        r#"{"action":"announce","info_hash":7,"peer_id":"A"}"#,
        // An answer that is not whole is nothing (it is not then taken for an announce).
        r#"{"action":"announce","info_hash":"H","peer_id":"B","to_peer_id":"A","offer_id":"o1"}"#,
        r#"{"action":"announce","info_hash":"H","peer_id":"B","to_peer_id":"A","offer_id":"o1","answer":{"type":"offer","sdp":"s"}}"#,
        r#"{"action":"announce","info_hash":"H","peer_id":"B","to_peer_id":7,"offer_id":"o1","answer":{"type":"answer","sdp":"s"}}"#,
    ] {
        assert_eq!(read(nothing), None, "{nothing}");
    }
}

#[test]
fn the_bounds_hold_at_the_bound_and_not_past_it() {
    let with_id = |id: &str| json!({ "action": "announce", "info_hash": id, "peer_id": "A" }).to_string();
    assert!(read(&with_id(&"h".repeat(MAX_ID))).is_some());
    assert!(read(&with_id(&"h".repeat(MAX_ID + 1))).is_none());
    // (An info hash is 20 bytes written as 20 characters, some of them above ASCII: counted as characters.)
    assert!(read(&with_id(&"\u{ff}".repeat(MAX_ID))).is_some());

    let sdp_of = |n: usize| json!([{ "offer_id": "o", "offer": { "type": "offer", "sdp": "s".repeat(n) } }]);
    assert!(matches!(read(&announce(sdp_of(MAX_SDP)).to_string()), Some(Said::Announce { offers, .. }) if offers.len() == 1));
    assert!(matches!(read(&announce(sdp_of(MAX_SDP + 1)).to_string()), Some(Said::Announce { offers, .. }) if offers.is_empty()), "an offer too long is dropped, the announce stands");

    // Ten offers are kept of twelve; an ill-made one among them is not counted.
    let many: Vec<Value> = (0..12).map(|n| if n == 1 { json!({ "offer_id": 7 }) } else { offer(&format!("o{n}")) }).collect();
    let Some(Said::Announce { offers, .. }) = read(&announce(json!(many)).to_string()) else { panic!() };
    assert_eq!(offers.iter().map(|o| o.offer_id.as_str()).collect::<Vec<_>>(), ["o0", "o2", "o3", "o4", "o5", "o6", "o7", "o8", "o9", "o10"]);

    let long = json!({ "action": "announce", "info_hash": "H", "peer_id": "A", "pad": "x".repeat(MAX_MESSAGE) }).to_string();
    assert!(read(&long).is_none(), "a message over the bound is nothing");
}

#[test]
fn what_is_passed_on_holds_only_the_known_members() {
    // A client's own members (here `media`, and a member inside the offer) reach nobody.
    let said = json!({ "action": "announce", "info_hash": "H", "peer_id": "A", "media": "x".repeat(500),
        "offers": [{ "offer_id": "o1", "extra": 1, "offer": { "type": "offer", "sdp": "S", "more": "y" } }] })
    .to_string();
    let Some(Said::Announce { info_hash, peer_id, offers }) = read(&said) else { panic!() };
    let passed: Value = serde_json::from_str(&offer_for(&info_hash, &peer_id, &offers[0])).unwrap();
    assert_eq!(passed, json!({ "action": "announce", "info_hash": "H", "peer_id": "A", "offer_id": "o1", "offer": { "type": "offer", "sdp": "S" } }));
    let answer: Value = serde_json::from_str(&answer_for("H", "B", "o1", "T")).unwrap();
    assert_eq!(answer, json!({ "action": "announce", "info_hash": "H", "peer_id": "B", "offer_id": "o1", "answer": { "type": "answer", "sdp": "T" } }));
    let told: Value = serde_json::from_str(&announced("H", 3)).unwrap();
    assert_eq!(told, json!({ "action": "announce", "info_hash": "H", "interval": 60, "complete": 0, "incomplete": 3 }));
    // Text that would end a JSON string is carried as text.
    let odd: Value = serde_json::from_str(&answer_for("H\"", "B\n", "o\\", "a\"}")).unwrap();
    assert_eq!((odd["info_hash"].as_str(), odd["answer"]["sdp"].as_str()), (Some("H\""), Some("a\"}")));
}

#[test]
fn offers_go_one_a_peer_and_the_choice_turns() {
    assert_eq!(handed(3, 0, 5), Vec::<usize>::new(), "alone in the room: nobody");
    assert_eq!(handed(2, 5, 0), [0, 1]);
    assert_eq!(handed(2, 5, 4), [4, 0], "the next announce starts further on, and wraps");
    assert_eq!(handed(5, 2, 1), [1, 0], "more offers than peers: one each, the rest go nowhere");
    let all = handed(5, 5, 7);
    let mut sorted = all.clone();
    sorted.sort();
    assert_eq!(sorted, [0, 1, 2, 3, 4], "never two offers to one peer: {all:?}");
}

#[test]
fn a_socket_has_a_burst_and_then_two_a_second() {
    let full = BURST * 1000;
    assert_eq!(units_at(full, 0, 1_000_000), full, "never over the burst");
    assert_eq!(units_at(0, 1000, 1000), 0);
    assert_eq!(units_at(0, 1000, 1500), 1000, "half a second: one message");
    assert_eq!(units_at(500, 1000, 1250), 1000);
    assert_eq!(units_at(0, 2000, 1000), 0, "a clock that went back gives nothing");
}

#[test]
fn the_handshake_is_the_standards() {
    // RFC 6455, 1.3: the example key and its answer.
    assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    let headers = |pairs: &'static [(&'static str, &'static str)]| move |name: &str| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
    const GOOD: &[(&str, &str)] = &[("upgrade", "websocket"), ("connection", "keep-alive, Upgrade"), ("sec-websocket-version", "13"), ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")];
    assert_eq!(handshake_key(headers(GOOD)), Some("dGhlIHNhbXBsZSBub25jZQ=="));
    const NO_UPGRADE: &[(&str, &str)] = &[("connection", "Upgrade"), ("sec-websocket-version", "13"), ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")];
    const OLD: &[(&str, &str)] = &[("upgrade", "websocket"), ("connection", "Upgrade"), ("sec-websocket-version", "8"), ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")];
    const SHORT_KEY: &[(&str, &str)] = &[("upgrade", "websocket"), ("connection", "Upgrade"), ("sec-websocket-version", "13"), ("sec-websocket-key", "c2hvcnQ=")];
    const PLAIN: &[(&str, &str)] = &[("accept", "*/*")];
    for bad in [NO_UPGRADE, OLD, SHORT_KEY, PLAIN] {
        assert_eq!(handshake_key(headers(bad)), None);
    }
}

/// THE FAULTS THIS CATCHES: a socket closed while it still announces on time (silence counted from one
/// interval, or from none); a silent socket never closed; a room that takes a peer past its bound, or
/// refuses the one that fills it.
#[test]
fn silence_is_two_intervals_and_a_room_is_full_at_its_bound() {
    let heard = 1_000_000;
    let two = 2 * INTERVAL_S as u64 * 1000;
    assert!(!silent(heard, heard));
    assert!(!silent(heard, heard + INTERVAL_S as u64 * 1000 + 5_000), "an announce a little late is not silence");
    assert!(!silent(heard, heard + two), "at two intervals to the millisecond: not yet");
    assert!(silent(heard, heard + two + 1));
    assert!(!silent(heard, heard - 5_000), "a clock that went back makes nobody silent");
    // The same edge, as the index is asked: heard strictly before `silent_before` is silent.
    assert_eq!(silent_before(heard + two + 1), Some(heard + 1));
    assert_eq!(silent_before(two - 1), None, "nobody can be silent yet");
    for (at, now) in [(heard, heard + two), (heard, heard + two + 1), (heard + 7, heard + two + 7), (0, two + 1)] {
        assert_eq!(silent(at, now), silent_before(now).is_some_and(|edge| at < edge), "the two say the same at {at}, {now}");
    }
    // With no setting of the operator's the bound is 2,000.
    let bound = room_bound(0);
    assert!(room_takes(0, bound) && room_takes(MAX_PEERS - 1, bound), "the peer that fills the room is taken");
    assert!(!room_takes(MAX_PEERS, bound) && !room_takes(MAX_PEERS + 1, bound) && !room_takes(u32::MAX, bound));
    assert_eq!((MAX_PEERS, SILENT_MS), (2000, 120_000));
    // The operator's setting is the bound, whatever the default.
    assert_eq!((room_bound(3), room_bound(1), room_bound(MAX_PEERS_SETTING)), (3, 1, 100_000));
    assert!(room_takes(2, room_bound(3)) && !room_takes(3, room_bound(3)));
    assert!(room_takes(2500, room_bound(5000)), "a larger bound takes what the default would not");
    assert!(bound_ok(0) && bound_ok(1) && bound_ok(100_000) && !bound_ok(100_001) && !bound_ok(u64::MAX));
}

/// THE FAULTS THIS CATCHES: a kept count "corrected" from a walk that did not reach the room's end (a room of
/// thousands written down as 65), or never corrected where the walk saw the whole room.
#[test]
fn a_rooms_size_is_known_only_from_a_walk_that_reached_its_end() {
    assert_eq!(whole_room(0), Some(0), "an empty room");
    assert_eq!(whole_room(1), Some(1));
    assert_eq!(whole_room(MAX_LOOKED), Some(MAX_LOOKED as u32), "every row asked for but the last: the end was reached");
    assert_eq!(whole_room(MAX_LOOKED + 1), None, "as many as were asked for: there may be more");
}

