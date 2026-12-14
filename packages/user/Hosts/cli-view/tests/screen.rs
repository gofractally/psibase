//! What the terminal view says, as text: the account's hosts in its
//! order, a host in full, and each state that is not a list.

use hosts_cli_view::{cap_lines, detail, lines, month, rating, Model};
use hosts_client_api::{Cap, Host};

fn host(account: &str) -> Host {
    Host {
        account: account.into(),
        name: "Nord Host".into(),
        pitch: "Quiet disks in the north".into(),
        services: vec!["files".into(), "relay".into()],
        countries: vec!["NO".into()],
        domains: vec!["nordhost.example".into()],
        key: vec![3; 33],
        storage_price: "8000".into(),
        net_price: "200".into(),
        credit_limit: "20000".into(),
        reviews: 12,
        tenths: 46,
        primary: 7,
        listed: 9,
        ..Host::default()
    }
}

#[test]
fn the_screen_says_each_state_in_words() {
    let flat = |m: &Model| lines(m).join("\n");
    assert!(flat(&Model::default()).contains("Reading…"));
    assert!(flat(&Model {
        failed: Some("sign in first".into()),
        ..Model::default()
    })
    .contains("could not be read: sign in first"));
    assert!(flat(&Model {
        mine: Some(vec![]),
        ..Model::default()
    })
    .contains("You list no hosts yet"));
    let two = Model {
        mine: Some(vec![
            host("nordhost"),
            Host {
                account: "kumo".into(),
                ..Host::default()
            },
        ]),
        chosen: 1,
        typed: "x".into(),
        message: "x is not a registered host.".into(),
        ..Model::default()
    };
    let text = flat(&two);
    assert!(
        text.contains("  nordhost") && text.contains("> kumo"),
        "{text}"
    );
    assert!(
        text.contains("(no listing)")
            && text.contains("no domain")
            && text.contains("no reviews yet")
    );
    assert!(text.contains("It has published no key: it cannot be verified"));
    assert!(text.contains("Look up a host: x\n  x is not a registered host."));
    // What the list is for, and who is told it: said under the list, and only where there is one.
    assert!(
        text.contains("This list is published: signed-in accounts are told it.")
            && text.contains("tries these hosts in this order, and the network itself after them."),
        "{text}"
    );
    assert!(!flat(&Model {
        mine: Some(vec![]),
        ..Model::default()
    })
    .contains("published"));
}

#[test]
fn a_host_is_said_as_the_registry_has_it() {
    let said = detail(&host("nordhost")).join("\n");
    assert_eq!(rating(&host("nordhost")), "4.6 stars (12 reviews)");
    for part in [
        "nordhost  Nord Host",
        "Domains it claims: nordhost.example",
        "Offers: files, relay",
        "as it says: NO",
        "8000 for one GB kept thirty days, 200 for one GB",
        "run up 20000",
        "first choice of 7 accounts, listed by 9",
    ] {
        assert!(said.contains(part), "{part}\n{said}");
    }
    assert!(!said.contains("block producers"));
}

#[test]
fn the_cap_is_said_in_words() {
    let cap = |cap: &str, lower: &str, lower_from: u32| Cap {
        cap: cap.into(),
        lower: lower.into(),
        lower_from,
        month: 202612,
        drawn: "300".into(),
    };
    assert_eq!(month(202701), "2027-01");
    let none = cap_lines(Some(&cap("0", "0", 0))).join("\n");
    assert!(
        none.contains("You set no cap for it: it can draw nothing")
            && none.contains("counts none of it"),
        "{none}"
    );
    assert_eq!(
        cap_lines(Some(&cap("5000", "0", 0))),
        vec![
            "Your cap for it: it may draw at most 5000 in one month. In 2026-12 it has drawn 300."
        ]
    );
    let lower = cap_lines(Some(&cap("5000", "2000", 202701))).join("\n");
    assert!(
        lower.contains("at most 5000 in one month")
            && lower.contains("From 2027-01 the cap is 2000"),
        "{lower}"
    );
    assert!(cap_lines(Some(&cap("5000", "0", 202701)))
        .join("\n")
        .contains("From 2027-01 it may draw nothing"));
    assert!(cap_lines(None)[0].contains("could not be read"));
    // On the screen: under the chosen host, where it is a registered one.
    let shown = Model {
        mine: Some(vec![host("nordhost")]),
        caps: vec![Some(cap("5000", "0", 0))],
        ..Model::default()
    };
    assert!(lines(&shown)
        .join("\n")
        .contains("  Your cap for it: it may draw at most 5000"));
    let gone = Model {
        mine: Some(vec![Host {
            account: "gone".into(),
            ..Host::default()
        }]),
        caps: vec![None],
        ..Model::default()
    };
    assert!(!lines(&gone).join("\n").contains("cap"));
}
