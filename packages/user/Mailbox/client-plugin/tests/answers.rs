//! How the plugin writes its queries and reads the service's answers:
//! nothing that is not a name goes into a query's text, and an answer that
//! is not about what was asked is an error.

use mailbox_client_plugin::api::{Link, Slot};
use mailbox_client_plugin::{
    link_query, links_query, read_link, read_links, read_sent, read_slots, sent_query, slots_query,
};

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
    for bad in ["Bob", "a\"b", "a b", "a.b", "a\\", "waytoolongaccountname"] {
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
