//! What the terminal view says, as text: the account's hosts in its
//! order, a host in full, and each state that is not a list.

use hosts_cli_view::{detail, lines, rating, Model};
use hosts_client_api::Host;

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
    assert!(flat(&Model { failed: Some("sign in first".into()), ..Model::default() }).contains("could not be read: sign in first"));
    assert!(flat(&Model { mine: Some(vec![]), ..Model::default() }).contains("You list no hosts yet"));
    let two = Model { mine: Some(vec![host("nordhost"), Host { account: "kumo".into(), ..Host::default() }]), chosen: 1, typed: "x".into(), message: "x is not a registered host.".into(), ..Model::default() };
    let text = flat(&two);
    assert!(text.contains("  nordhost") && text.contains("> kumo"), "{text}");
    assert!(text.contains("(no listing)") && text.contains("no domain") && text.contains("no reviews yet"));
    assert!(text.contains("It has published no key: it cannot be verified"));
    assert!(text.contains("Look up a host: x\n  x is not a registered host."));
    // What the list is for, and who is told it: said under the list, and only where there is one.
    assert!(text.contains("This list is published: signed-in accounts are told it.") && text.contains("tries these hosts in this order, and the network itself after them."), "{text}");
    assert!(!flat(&Model { mine: Some(vec![]), ..Model::default() }).contains("published"));
}

#[test]
fn a_host_is_said_as_the_registry_has_it() {
    let said = detail(&host("nordhost")).join("\n");
    assert_eq!(rating(&host("nordhost")), "4.6 stars (12 reviews)");
    for part in ["nordhost  Nord Host", "Domains it claims: nordhost.example", "Offers: files, relay", "as it says: NO", "8000 for one GB kept thirty days, 200 for one GB", "run up 20000", "first choice of 7 accounts, listed by 9"] {
        assert!(said.contains(part), "{part}\n{said}");
    }
    assert!(!said.contains("block producers"));
}
