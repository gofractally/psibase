//! How the plugin writes its queries and reads the service's answers:
//! nothing that is not a name goes into a query's text, and an answer that
//! is not about what was asked is an error.

use mailbox_client_plugin::api::{Link, Slot};
use mailbox_client_plugin::api::{MAX_PAGES, MAX_SLOTS};
use mailbox_client_plugin::{
    link_query, links_query, read_link, read_links, read_sent, read_slots, sent_query, slots_query,
    Pages,
};
use psibase_names::MAX_ACCOUNT_NAME_LENGTH;

const ROOT: &str = "017012200909090909090909090909090909090909090909090909090909090909090909";

#[test]
fn only_names_go_into_a_query() {
    assert!(slots_query("").unwrap().contains("mySlots(after: \"\")"));
    assert!(slots_query("alice")
        .unwrap()
        .contains("mySlots(after: \"alice\")"));
    assert!(sent_query("bob").unwrap().contains("sentSlot(to: \"bob\")"));
    assert!(link_query("bob")
        .unwrap()
        .contains("link(account: \"bob\")"));
    assert!(links_query(&["bob".into(), "carol".into()])
        .unwrap()
        .contains("links(accounts: [\"bob\", \"carol\"])"));
    assert!(links_query(&[]).unwrap().contains("links(accounts: [])"));
    // A name is as long as the rule for names says and no longer: the
    // longest goes into every query, one character more into none.
    let longest = "a".repeat(MAX_ACCOUNT_NAME_LENGTH as usize);
    let too_long = format!("{longest}a");
    assert!(slots_query(&longest)
        .unwrap()
        .contains(&format!("mySlots(after: \"{longest}\")")));
    assert!(sent_query(&longest)
        .unwrap()
        .contains(&format!("sentSlot(to: \"{longest}\")")));
    assert!(link_query(&longest)
        .unwrap()
        .contains(&format!("link(account: \"{longest}\")")));
    assert!(links_query(&["bob".into(), longest.clone()])
        .unwrap()
        .contains(&format!("links(accounts: [\"bob\", \"{longest}\"])")));
    for bad in [
        "Bob",
        "a\"b",
        "a b",
        "a.b",
        "a\\",
        "waytoolongaccountname-xyz",
        &too_long,
    ] {
        assert!(
            slots_query(bad).is_err()
                && sent_query(bad).is_err()
                && link_query(bad).is_err()
                && links_query(&["bob".into(), bad.into()]).is_err(),
            "{bad:?}"
        );
    }
    assert!(sent_query("").is_err() && link_query("").is_err());
    assert!(links_query(&vec!["bob".to_string(); 65]).is_err());
}

#[test]
fn slots_are_read_by_pages() {
    let page = r#"{"data":{"mySlots":{"slots":[{"from":"alice","expires":2000001000},{"from":"carol","expires":2000000030}],"hasNextPage":true,"endCursor":"carol"}}}"#;
    assert_eq!(
        read_slots(page).unwrap(),
        (
            vec![
                Slot {
                    from: "alice".into(),
                    expires: 2000001000
                },
                Slot {
                    from: "carol".into(),
                    expires: 2000000030
                }
            ],
            Some("carol".to_string())
        )
    );
    assert_eq!(
        read_slots(r#"{"data":{"mySlots":{"slots":[],"hasNextPage":false,"endCursor":""}}}"#)
            .unwrap(),
        (vec![], None)
    );
    for bad in [
        r#"{"data":{"mySlots":{"slots":[{"from":"Not A Name","expires":1}],"hasNextPage":false,"endCursor":""}}}"#,
        r#"{"data":{"mySlots":{"slots":[{"from":"alice","expires":"soon"}],"hasNextPage":false,"endCursor":""}}}"#,
        r#"{"data":{"mySlots":{"slots":[],"hasNextPage":true,"endCursor":""}}}"#,
        r#"{"data":{}}"#,
        r#"{"errors":[{"message":"no"}]}"#,
        "not json",
    ] {
        assert!(read_slots(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_sent_slot_and_a_link_are_of_the_account_asked_about() {
    assert_eq!(
        read_sent("bob", r#"{"data":{"sentSlot":{"to":"bob","expires":77}}}"#).unwrap(),
        Some(77)
    );
    assert_eq!(
        read_sent("bob", r#"{"data":{"sentSlot":null}}"#).unwrap(),
        None
    );
    assert!(read_sent(
        "carol",
        r#"{"data":{"sentSlot":{"to":"bob","expires":77}}}"#
    )
    .is_err());

    let row = format!(r#"{{"account":"alice","root":"{ROOT}","at":"hostb","version":41}}"#);
    let link = read_link("alice", &format!(r#"{{"data":{{"link":{row}}}}}"#))
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            link.root.len(),
            &link.root[..4],
            link.at.as_str(),
            link.version
        ),
        (36, &[1u8, 0x70, 0x12, 0x20][..], "hostb", 41)
    );
    assert_eq!(
        read_link("alice", r#"{"data":{"link":null}}"#).unwrap(),
        None
    );
    assert!(
        read_link("bob", &format!(r#"{{"data":{{"link":{row}}}}}"#)).is_err(),
        "a link of another account than the one asked"
    );
    // The chain's own Files: no host. A root that is not 36 bytes, a host that is not a name: refused.
    let on_chain = read_link(
        "alice",
        &format!(r#"{{"data":{{"link":{}}}}}"#, row.replace("hostb", "")),
    )
    .unwrap()
    .unwrap();
    assert_eq!(on_chain.at, "");
    assert!(read_link(
        "alice",
        &format!(r#"{{"data":{{"link":{}}}}}"#, row.replace(ROOT, "0170"))
    )
    .is_err());
    assert!(read_link(
        "alice",
        &format!(
            r#"{{"data":{{"link":{}}}}}"#,
            row.replace("hostb", "Host B")
        )
    )
    .is_err());

    let asked = vec!["alice".to_string(), "bob".to_string()];
    let links: Vec<Link> =
        read_links(&asked, &format!(r#"{{"data":{{"links":[{row}]}}}}"#)).unwrap();
    assert_eq!(links.len(), 1);
    assert!(
        read_links(
            &["bob".to_string()],
            &format!(r#"{{"data":{{"links":[{row}]}}}}"#)
        )
        .is_err(),
        "a link nobody asked for"
    );
    assert_eq!(
        read_links(&asked, r#"{"data":{"links":[]}}"#).unwrap(),
        vec![]
    );
}

/// A page as the service answers it: `n` slots from senders named after `start`, and whether more follow.
fn page(start: usize, n: usize, cursor: &str, more: bool) -> String {
    let slots: Vec<String> = (start..start + n)
        .map(|i| {
            let name: String = format!("{i:05}")
                .bytes()
                .map(|digit| (b'a' + digit - b'0') as char)
                .collect();
            format!(r#"{{"from":"s{name}","expires":9}}"#)
        })
        .collect();
    format!(
        r#"{{"data":{{"mySlots":{{"slots":[{}],"hasNextPage":{more},"endCursor":"{cursor}"}}}}}}"#,
        slots.join(",")
    )
}

#[test]
fn the_asking_stops_after_ten_pages_whatever_they_held() {
    assert_eq!((MAX_PAGES, MAX_SLOTS), (10, 1000));
    // A RECEIVER WHOSE SLOTS HAVE ALL EXPIRED AND WERE NEVER SWEPT: every page is empty and says "more".
    // Ten are asked for, each after the one before, and no eleventh.
    let mut pages = Pages::default();
    let mut asked = Vec::new();
    while let Some(after) = pages.next() {
        asked.push(after);
        assert!(asked.len() <= 50, "it never stops");
        let cursor = format!("p{}", (b'a' + asked.len() as u8) as char);
        pages.take(&page(0, 0, &cursor, true)).unwrap();
    }
    assert_eq!(
        asked,
        ["", "pb", "pc", "pd", "pe", "pf", "pg", "ph", "pi", "pj"]
    );
    assert!(pages.slots.is_empty());

    // The last page ends it, with what the pages held, in their order.
    let mut pages = Pages::default();
    assert_eq!(pages.next().as_deref(), Some(""));
    pages.take(&page(0, 2, "saaaab", true)).unwrap();
    assert_eq!(pages.next().as_deref(), Some("saaaab"));
    pages.take(&page(2, 1, "saaaac", false)).unwrap();
    assert_eq!(pages.next(), None);
    let from: Vec<&str> = pages.slots.iter().map(|slot| slot.from.as_str()).collect();
    assert_eq!(from, ["saaaaa", "saaaab", "saaaac"]);

    // A thousand slots end it, and no more than a thousand are given.
    let mut pages = Pages::default();
    let mut count = 0;
    while pages.next().is_some() {
        pages
            .take(&page(
                count * 300,
                300,
                &format!("q{}", (b'a' + count as u8) as char),
                true,
            ))
            .unwrap();
        count += 1;
    }
    assert_eq!((count, pages.slots.len()), (4, 1000));

    // A page that ends where it began (a service that does not move on) ends it.
    let mut pages = Pages::default();
    pages.take(&page(0, 1, "saaaaa", true)).unwrap();
    pages.take(&page(0, 1, "saaaaa", true)).unwrap();
    assert_eq!(pages.next(), None);
    // A page that cannot be read is an error, not an end.
    assert!(Pages::default().take("not json").is_err());
}
