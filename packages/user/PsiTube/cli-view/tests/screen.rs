//! What the terminal view says, as text, in each state.

use psitube_cli_view::{clock, day, lines, size, who_pays, List, Model};
use psitube_client_api::Video;

fn video(id: u64, owner: &str, read: u8) -> Video {
    Video {
        id,
        owner: owner.into(),
        title: format!("Video {id}"),
        manifest: vec![1; 36],
        hosts: vec!["hosta".into(), "hostb".into()],
        duration_ms: 3_723_000,
        width: 1280,
        height: 720,
        bytes: 1_200_000_000,
        read,
        published: 2_000_000_000,
        ..Video::default()
    }
}

#[test]
fn lengths_sizes_and_days_are_said_plainly() {
    assert_eq!((clock(0), clock(65_000), clock(3_723_000)), ("0:00".into(), "1:05".into(), "1:02:03".into()));
    assert_eq!((size(999), size(7_521_747), size(1_200_000_000)), ("1 KB".into(), "7.5 MB".into(), "1.20 GB".into()));
    assert_eq!((day(0), day(2_000_000_000)), ("1970-01-01".into(), "2033-05-18".into()));
}

#[test]
fn who_pays_is_said_for_each_level_and_each_side() {
    assert_eq!(who_pays(&video(1, "alice", 1), "alice"), "Anyone can watch this. You pay the host for views by people who are not signed in.");
    assert_eq!(who_pays(&video(1, "alice", 1), "bob"), "Anyone can watch this. You pay the host for what you watch from it.", "signed in: the reader pays, on a public video too");
    assert_eq!(who_pays(&video(1, "alice", 1), ""), "Anyone can watch this. The channel pays the host for what you watch.", "nobody signed in: the channel");
    assert_eq!(who_pays(&video(1, "", 1), ""), "Anyone can watch this. The channel pays the host for what you watch.", "a guest owns nothing");
    assert_eq!(who_pays(&video(1, "alice", 2), "bob"), "You pay the host for what you watch from it.");
    assert!(who_pays(&video(1, "alice", 2), "alice").starts_with("Anyone signed in can watch."));
    assert!(who_pays(&video(1, "alice", 3), "alice").starts_with("Only the accounts you listed"));
    assert_eq!(who_pays(&video(1, "alice", 3), "bob"), "Only listed accounts can watch.");
}

#[test]
fn the_screen_says_each_state_in_words() {
    let flat = |m: &Model| lines(m, "bob").join("\n");
    assert!(flat(&Model::default()).contains("the latest videos") && flat(&Model::default()).contains("Reading…"));
    let failed = flat(&Model { failed: Some("sign in first".into()), ..Model::default() });
    assert!(failed.contains("could not be read: sign in first") && !failed.contains("Reading"));
    assert!(flat(&Model { videos: Some(vec![]), ..Model::default() }).contains("No videos yet."));
    let mine = flat(&Model { list: List::Mine, videos: Some(vec![]), ..Model::default() });
    assert!(mine.contains("your channel") && mine.contains("You have published no video."));

    let shown = flat(&Model { videos: Some(vec![video(9, "alice", 2), video(5, "carol", 1)]), next: 5, chosen: 1, ..Model::default() });
    let rows: Vec<&str> = shown.lines().collect();
    assert!(rows[2].starts_with("  Video 9") && rows[2].contains("1:02:03") && rows[2].contains("alice") && rows[2].ends_with("2033-05-18"), "{shown}");
    assert!(rows[3].starts_with("> Video 5"), "the chosen one is marked");
    assert!(shown.contains("(n: older videos)"));
    // The chosen video: what it is, where it is kept, who pays, and that sharing is off until turned on.
    assert!(shown.contains("Video 5  (1:02:03 by carol, 1280x720, 1.20 GB)"));
    assert!(shown.contains("Kept at: hosta, hostb"));
    assert!(shown.contains("Anyone can watch this. You pay the host for what you watch from it."));
    assert!(shown.contains("it is off until you turn it on"));
    assert!(!flat(&Model { videos: Some(vec![video(9, "alice", 2)]), ..Model::default() }).contains("older videos"));
}

/// THE FAULT THIS CATCHES: two types of one name among the interfaces the
/// view exports: a view that cannot state its schema never starts.
#[test]
fn the_view_states_its_schema() {
    assert!(!psitube_cli_view::__schema().is_empty());
}
