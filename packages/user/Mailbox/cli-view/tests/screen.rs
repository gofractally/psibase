//! What the terminal view says, as text, in each state.

use mailbox_cli_view::{day, lines, short, Model};
use mailbox_client_api::{Link, Slot};

#[test]
fn a_time_is_said_as_a_day() {
    assert_eq!(day(0), "1970-01-01");
    assert_eq!(day(951_782_400), "2000-02-29");
    assert_eq!(day(2_000_000_000), "2033-05-18");
    assert_eq!(day(u32::MAX), "2106-02-07");
}

#[test]
fn the_screen_says_each_state_in_words() {
    let flat = |m: &Model| lines(m).join("\n");
    let reading = flat(&Model::default());
    assert_eq!(reading.matches("Reading…").count(), 2, "{reading}");
    let failed = flat(&Model {
        failed: Some("sign in first".into()),
        ..Model::default()
    });
    assert!(
        failed.contains("could not be read: sign in first") && !failed.contains("Reading"),
        "{failed}"
    );

    let none = flat(&Model {
        link: Some(None),
        slots: Some(vec![]),
        ..Model::default()
    });
    assert!(
        none.contains("None. Nothing of yours is waiting") && none.contains("  Nobody."),
        "{none}"
    );
    assert!(!none.contains("records for good"));

    let mut root = vec![9u8; 36];
    root[..4].copy_from_slice(&[1, 0x70, 0x12, 0x20]);
    assert_eq!(short(&root), "017012200909…09090909");
    let link = Link {
        account: "alice".into(),
        root,
        at: "hostb".into(),
        version: 41,
    };
    let slots = vec![
        Slot {
            from: "bob".into(),
            expires: 2_000_000_000,
        },
        Slot {
            from: "carol".into(),
            expires: 2_000_086_400,
        },
    ];
    let full = flat(&Model {
        link: Some(Some(link.clone())),
        slots: Some(slots),
        ..Model::default()
    });
    assert!(
        full.contains(
            "017012200909…09090909  pinned at the host hostb, as you said it  written in block 41"
        ),
        "{full}"
    );
    assert!(
        full.contains("  bob                until 2033-05-18 (UTC)")
            && full.contains("  carol              until 2033-05-19 (UTC)"),
        "{full}"
    );
    assert!(full.contains(
        "The network records for good that each of them wrote to you. It holds no message"
    ));
    // No host: the network's own Files.
    let on_chain = flat(&Model {
        link: Some(Some(Link {
            at: String::new(),
            ..link
        })),
        slots: Some(vec![]),
        ..Model::default()
    });
    assert!(
        on_chain.contains("pinned in the network's own Files"),
        "{on_chain}"
    );
    // Nothing is wider than a terminal of 100 columns.
    assert!(
        full.lines().all(|line| line.chars().count() <= 100),
        "{full}"
    );
}
