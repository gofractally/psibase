#![allow(non_snake_case)]

use crate::tables::*;
use crate::{host_key_ok, offers, valid_address, valid_country, valid_domain, Wrapper};
use psibase::*;

const HOSTS: AccountNumber = Wrapper::SERVICE;
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");
const PROD: AccountNumber = account!("prod");

macro_rules! error {
    ($result:expr) => {
        $result.trace.error_text().unwrap_or_default()
    };
}

/// What an account paid a host in advance is at an address of its own:
/// the tag is the host's account number, so two hosts an account pays are
/// two addresses, and two accounts paying one host are two as well.
#[test]
fn a_deposit_is_at_an_address_of_its_own_for_each_account_and_host() {
    use crate::deposits::address;
    use psibase::services::tokens::Tag;
    let at = address(HOSTS, BOB, ALICE);
    assert_eq!(
        (at.trustee, at.beneficiary, at.tag),
        (HOSTS, BOB, Tag(ALICE.value))
    );
    // (A tag of 0 is "no tag"; no account has the number 0.)
    assert!(!at.tag.is_none());
    let mut seen = std::collections::BTreeSet::new();
    for account in [ALICE, BOB, CAROL] {
        for host in [ALICE, BOB, CAROL, PROD] {
            let at = address(HOSTS, account, host);
            assert!(
                seen.insert((at.trustee, at.beneficiary, at.kind.0, at.tag)),
                "{account} {host}"
            );
        }
    }
}

#[test]
fn host_names() {
    for d in ["psiber.net", "a.b-c.example", "x1.io"] {
        assert!(valid_domain(d), "{d}");
    }
    for d in [
        "",
        "localhost",
        "Psiber.net",
        "psiber.net.",
        "psiber.net:8080",
        "-a.net",
        "a-.net",
        "a..net",
        "a_b.net",
        "https://a.net",
        "a.net/x",
    ] {
        assert!(!valid_domain(d), "{d}");
    }
    assert!(!valid_domain(&format!("{}.net", "a".repeat(64))));
}

#[test]
fn addresses_and_countries() {
    for a in ["203.0.113.7", "2001:db8::1"] {
        assert!(valid_address(a), "{a}");
    }
    for a in [
        "",
        "203.0.113.7:8080",
        "[2001:db8::1]",
        "psiber.net",
        "1.2.3",
    ] {
        assert!(!valid_address(a), "{a}");
    }
    assert!(valid_country("DE") && valid_country("US"));
    for c in ["", "de", "DEU", "D", "D1", "🇩🇪"] {
        assert!(!valid_country(c), "{c}");
    }
}

fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let session = user
        .map(|user| chain.login(user, HOSTS).unwrap())
        .unwrap_or_default();
    let reply: serde_json::Value = chain.graphql_auth(HOSTS, query, &session).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

/// What a refused question is answered with.
fn refused(chain: &Chain, user: Option<AccountNumber>, query: &str) -> String {
    let session = user
        .map(|user| chain.login(user, HOSTS).unwrap())
        .unwrap_or_default();
    let reply: serde_json::Value = chain.graphql_auth(HOSTS, query, &session).unwrap();
    assert!(reply.get("errors").is_some(), "it was answered: {reply}");
    reply["errors"].to_string()
}

/// The same question ASKED THROUGH ANOTHER APP'S HOST (`/proxy/hosts/...` at `through`, where `user` is signed
/// in): what another app's page can do with its user's session. The node hands it on as a request from nobody.
fn passed_on(
    chain: &Chain,
    through: AccountNumber,
    user: AccountNumber,
    query: &str,
) -> serde_json::Value {
    let session = chain.login(user, through).unwrap();
    let body = HttpBody::graphql(query);
    let reply = chain
        .http(&HttpRequest {
            host: format!("{through}.psibase.io"),
            method: "POST".into(),
            target: format!("/proxy/{HOSTS}/graphql").into(),
            contentType: body.contentType,
            body: body.body,
            headers: vec![HttpHeader::new(
                "Authorization",
                &format!("Bearer {session}"),
            )],
        })
        .unwrap();
    assert_eq!(
        reply.status,
        200,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

fn people(chain: &Chain) {
    for who in [ALICE, BOB, CAROL] {
        chain.new_account(who).unwrap();
    }
}

fn chosen(chain: &Chain, host: AccountNumber) -> (u32, u32) {
    let _ = chain;
    ChosenTable::with_service(HOSTS)
        .get_index_pk()
        .get(&host)
        .map_or((0, 0), |row| (row.primary, row.listed))
}

#[psibase::test_case(packages("Hosts"))]
fn registry(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);

    // Nothing is registered for an account that is not a host.
    let e = Wrapper::push_from(&chain, ALICE)
        .addDomain("psiber.net".into())
        .get()
        .unwrap_err();
    assert!(e.to_string().contains("not a registered host"), "{e}");

    Wrapper::push_from(&chain, ALICE)
        .register(10, 20, 30, 1000)
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .addDomain("psiber.net".into())
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .addDomain("psiber.net".into())
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .setAddresses(vec!["203.0.113.7".into(), "2001:db8::1".into()])
        .get()?;
    for bad in ["Psiber.net", "psiber.net:8080", "localhost"] {
        assert!(
            Wrapper::push_from(&chain, ALICE)
                .addDomain(bad.into())
                .get()
                .is_err(),
            "{bad}"
        );
    }
    assert!(Wrapper::push_from(&chain, ALICE)
        .setAddresses(vec!["1.2.3.4".into(), "1.2.3.4".into()])
        .get()
        .is_err());

    // A second account may claim the same domain: a claim is not a title.
    Wrapper::push_from(&chain, BOB).register(1, 2, 3, 4).get()?;
    Wrapper::push_from(&chain, BOB)
        .addDomain("psiber.net".into())
        .get()?;
    let data = ask(
        &chain,
        None,
        r#"query { claimants(domain: "psiber.net") a: claims(host: "alice", domain: "psiber.net") b: claims(host: "carol", domain: "psiber.net") }"#,
    );
    assert_eq!(data["claimants"], serde_json::json!(["alice", "bob"]));
    assert_eq!(
        (data["a"].as_bool(), data["b"].as_bool()),
        (Some(true), Some(false))
    );

    // The listing: whole, bounded, the host's own statement.
    // (A point of the curve: x = 5 has a y.)
    let key = {
        let mut k = vec![2u8; 1];
        k.extend([0u8; 31]);
        k.push(5);
        k
    };
    Wrapper::push_from(&chain, ALICE)
        .setListing(
            "Psiber".into(),
            "Fast nodes in two countries".into(),
            vec!["Daily backups".into(), "No logs".into()],
            "We run our own machines.\n\nAsk us anything.".into(),
            offers::FILES | offers::RELAY,
            vec!["DE".into(), "US".into()],
        )
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .setKey(key.clone())
        .get()?;
    for (what, result) in [
        (
            "a long name",
            Wrapper::push_from(&chain, ALICE).setListing(
                "x".repeat(41),
                "".into(),
                vec![],
                "".into(),
                0,
                vec![],
            ),
        ),
        (
            "a name of two lines",
            Wrapper::push_from(&chain, ALICE).setListing(
                "a\nb".into(),
                "".into(),
                vec![],
                "".into(),
                0,
                vec![],
            ),
        ),
        (
            "seven points",
            Wrapper::push_from(&chain, ALICE).setListing(
                "".into(),
                "".into(),
                vec!["p".into(); 7],
                "".into(),
                0,
                vec![],
            ),
        ),
        (
            "an unknown service",
            Wrapper::push_from(&chain, ALICE).setListing(
                "".into(),
                "".into(),
                vec![],
                "".into(),
                8,
                vec![],
            ),
        ),
        (
            "a country in small letters",
            Wrapper::push_from(&chain, ALICE).setListing(
                "".into(),
                "".into(),
                vec![],
                "".into(),
                0,
                vec!["de".into()],
            ),
        ),
        (
            "a country twice",
            Wrapper::push_from(&chain, ALICE).setListing(
                "".into(),
                "".into(),
                vec![],
                "".into(),
                0,
                vec!["DE".into(), "DE".into()],
            ),
        ),
    ] {
        assert!(result.get().is_err(), "{what} was taken");
    }
    assert!(Wrapper::push_from(&chain, ALICE)
        .setKey(vec![4u8; 33])
        .get()
        .is_err());
    // BYTES THAT ARE NO KEY ARE REFUSED (M7 of the review: any 33 bytes beginning 2 or 3 were taken, and a
    // host with such a key is one nobody can verify): an x with no point of the curve (1; 0x0707..07), and an
    // x that is not below the field's prime (the prime itself plus five, which would read as the point of 5).
    let with_x = |x: &[u8; 32]| {
        let mut k = vec![3u8];
        k.extend(x);
        k
    };
    let mut one = [0u8; 32];
    one[31] = 1;
    // (The prime is ffffffff 00000001 00000000 00000000 00000000 ffffffff ffffffff ffffffff.)
    let mut p_plus_5 = [0u8; 32];
    p_plus_5[0..4].copy_from_slice(&[0xff; 4]);
    p_plus_5[7] = 1;
    p_plus_5[19] = 1;
    p_plus_5[31] = 4;
    for (what, x) in [
        ("x = 1", one),
        ("x = 07..07", [7u8; 32]),
        ("x = p + 5", p_plus_5),
    ] {
        assert!(
            error!(Wrapper::push_from(&chain, ALICE).setKey(with_x(&x)))
                .contains("compressed P-256 public key"),
            "{what} was taken for a key"
        );
        assert!(!host_key_ok(&with_x(&x)), "{what}");
    }
    assert!(host_key_ok(&key) && host_key_ok(&[]));
    // EVERY CHANGE OF THE KEY IS AN EVENT, and a refusal or the same key again is none: the host withdraws its
    // key, publishes the other point of the same x, and whoever asks reads the three changes, the latest first.
    let other = with_x(&{
        let mut five = [0u8; 32];
        five[31] = 5;
        five
    });
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Wrapper::push_from(&chain, ALICE)
        .setKey(key.clone())
        .get()?;
    Wrapper::push_from(&chain, ALICE).setKey(vec![]).get()?;
    Wrapper::push_from(&chain, ALICE)
        .setKey(other.clone())
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .setKey(key.clone())
        .get()?;
    chain.finish_block();
    let changes = ask(
        &chain,
        None,
        r#"query { keys(host: "alice") { key time } }"#,
    );
    let told: Vec<&str> = changes["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        told,
        vec![hex(&key), hex(&other), String::new(), hex(&key)],
        "{changes}"
    );
    assert!(changes["keys"][0]["time"].as_u64().unwrap() > 0);
    assert_eq!(
        ask(&chain, None, r#"query { keys(host: "carol") { key } }"#)["keys"],
        serde_json::json!([])
    );
    assert!(Wrapper::push_from(&chain, ALICE)
        .setKey(vec![2u8; 32])
        .get()
        .is_err());
    assert!(
        Wrapper::push_from(&chain, CAROL)
            .setKey(key.clone())
            .get()
            .is_err(),
        "carol is no host"
    );

    let data = ask(
        &chain,
        None,
        r#"query { host(account: "alice") { account name pitch props about services countries domains addresses cpuPrice netPrice storagePrice creditLimit hostKey primary listed producer rating { reviews average } asking { state } } none: host(account: "carol") { account } totals { hosts producers both } countries }"#,
    );
    let host = &data["host"];
    assert_eq!(host["name"], "Psiber");
    assert_eq!(host["services"], serde_json::json!(["files", "relay"]));
    assert_eq!(host["countries"], serde_json::json!(["DE", "US"]));
    assert_eq!(host["domains"], serde_json::json!(["psiber.net"]));
    assert_eq!(
        (
            host["cpuPrice"].as_str(),
            host["storagePrice"].as_str(),
            host["creditLimit"].as_str()
        ),
        (Some("10"), Some("30"), Some("1000"))
    );
    assert_eq!(
        host["hostKey"].as_str().unwrap(),
        format!("02{}05", "00".repeat(31))
    );
    assert_eq!(host["producer"], false);
    assert!(host["asking"].is_null() && data["none"].is_null());
    assert_eq!(
        data["totals"],
        serde_json::json!({ "hosts": 2, "producers": 1, "both": 0 })
    );
    assert_eq!(data["countries"], serde_json::json!(["DE", "US"]));

    // Prices again keep the listing and the key.
    Wrapper::push_from(&chain, ALICE)
        .register(11, 20, 30, 1000)
        .get()?;
    let row = HostTable::with_service(HOSTS)
        .get_index_pk()
        .get(&ALICE)
        .unwrap();
    assert_eq!(
        (
            row.cpu_price,
            row.name.as_str(),
            row.host_key.len(),
            row.addresses.len()
        ),
        (11, "Psiber", 33, 2)
    );

    // Filters and orders.
    Wrapper::push_from(&chain, BOB)
        .setListing(
            "".into(),
            "".into(),
            vec![],
            "".into(),
            offers::MAILBOX,
            vec!["JP".into()],
        )
        .get()?;
    let list = |arguments: &str| -> Vec<String> {
        ask(
            &chain,
            None,
            &format!("query {{ hosts{arguments} {{ hosts {{ account }} matched }} }}"),
        )["hosts"]["hosts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["account"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(list(""), ["alice", "bob"]);
    assert_eq!(list(r#"(country: "JP")"#), ["bob"]);
    assert_eq!(list(r#"(service: "files")"#), ["alice"]);
    assert_eq!(list(r#"(sort: "storage")"#), ["bob", "alice"]);
    assert_eq!(list(r#"(sort: "name", first: 1, skip: 1)"#), ["bob"]);

    // Unregistering removes the row and the domains.
    Wrapper::push_from(&chain, ALICE).unregister().get()?;
    let data = ask(
        &chain,
        None,
        r#"query { host(account: "alice") { account } claimants(domain: "psiber.net") }"#,
    );
    assert!(data["host"].is_null());
    assert_eq!(data["claimants"], serde_json::json!(["bob"]));
    // A HOST THAT LEAVES WITH A KEY HAS WITHDRAWN IT: the latest of its key changes is "none", not the key it
    // had (the four changes above, and this one). A host that leaves with no key changed no key.
    Wrapper::push_from(&chain, BOB).unregister().get()?;
    chain.finish_block();
    let left = ask(
        &chain,
        None,
        r#"query { keys(host: "alice") { key } bob: keys(host: "bob") { key } }"#,
    );
    let told: Vec<&str> = left["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["key"].as_str().unwrap())
        .collect();
    assert_eq!(told.len(), 5, "{left}");
    assert_eq!(
        (told[0], told[1].len()),
        ("", 66),
        "the host left, and its key with it: {left}"
    );
    assert_eq!(left["bob"], serde_json::json!([]), "bob never had a key");
    Ok(())
}

#[psibase::test_case(packages("Hosts"))]
fn reviews(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    Wrapper::push_from(&chain, ALICE)
        .register(1, 1, 1, 1)
        .get()?;

    assert!(
        error!(Wrapper::push_from(&chain, BOB).review(CAROL, 5, "".into()))
            .contains("not a registered host")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).review(ALICE, 5, "".into()))
            .contains("does not review itself")
    );
    assert!(error!(Wrapper::push_from(&chain, BOB).review(ALICE, 6, "".into())).contains("1 to 5"));
    assert!(
        error!(Wrapper::push_from(&chain, BOB).review(ALICE, 5, " padded".into()))
            .contains("space")
    );
    assert!(
        error!(Wrapper::push_from(&chain, BOB).removeReview(ALICE)).contains("have not reviewed")
    );

    Wrapper::push_from(&chain, BOB)
        .review(ALICE, 5, "Never down.".into())
        .get()?;
    chain.start_block();
    Wrapper::push_from(&chain, CAROL)
        .review(ALICE, 2, "".into())
        .get()?;
    let data = ask(
        &chain,
        Some(BOB),
        r#"query { rating(host: "alice") { reviews tenths average bars } reviews(host: "alice") { reviews { account stars text } hasNextPage } myReview(host: "alice") { stars text } }"#,
    );
    assert_eq!(
        data["rating"],
        serde_json::json!({ "reviews": 2, "tenths": 35, "average": "3.5", "bars": [1, 0, 0, 1, 0] })
    );
    assert_eq!(
        data["reviews"]["reviews"],
        serde_json::json!([{ "account": "carol", "stars": 2, "text": "" }, { "account": "bob", "stars": 5, "text": "Never down." }])
    );
    assert_eq!(
        data["myReview"],
        serde_json::json!({ "stars": 5, "text": "Never down." })
    );

    // Again: replaced, one review for each account.
    Wrapper::push_from(&chain, BOB)
        .review(ALICE, 4, "Down once.".into())
        .get()?;
    let data = ask(
        &chain,
        None,
        r#"query { rating(host: "alice") { reviews tenths bars } myReview(host: "alice") { stars } }"#,
    );
    assert_eq!(
        data["rating"],
        serde_json::json!({ "reviews": 2, "tenths": 30, "bars": [0, 1, 0, 1, 0] })
    );
    assert!(data["myReview"].is_null(), "a visitor has no review");

    // Only the author removes; the host cannot.
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).removeReview(ALICE)).contains("have not reviewed")
    );
    // A host that leaves and returns still has what was written about it.
    Wrapper::push_from(&chain, ALICE).unregister().get()?;
    Wrapper::push_from(&chain, ALICE)
        .register(1, 1, 1, 1)
        .get()?;
    assert_eq!(
        ask(
            &chain,
            None,
            r#"query { rating(host: "alice") { reviews } }"#
        )["rating"]["reviews"],
        2
    );
    Wrapper::push_from(&chain, BOB).removeReview(ALICE).get()?;
    Wrapper::push_from(&chain, CAROL)
        .removeReview(ALICE)
        .get()?;
    assert!(
        RatingTable::with_service(HOSTS)
            .get_index_pk()
            .get(&ALICE)
            .is_none(),
        "the rating goes with the last review"
    );
    Ok(())
}

#[psibase::test_case(packages("Hosts"))]
fn my_hosts(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    let dave = account!("dave");
    chain.new_account(dave)?;
    for host in [ALICE, BOB, CAROL] {
        Wrapper::push_from(&chain, host)
            .register(1, 1, 1, 1)
            .get()?;
    }
    assert!(
        error!(Wrapper::push_from(&chain, dave).setMyHosts(vec![ALICE, ALICE]))
            .contains("listed once")
    );
    assert!(
        error!(Wrapper::push_from(&chain, dave).setMyHosts(vec![dave]))
            .contains("not a registered host")
    );
    assert!(
        error!(Wrapper::push_from(&chain, dave).setMyHosts(vec![ALICE; 6])).contains("at most 5")
    );

    Wrapper::push_from(&chain, dave)
        .setMyHosts(vec![ALICE, BOB])
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .setMyHosts(vec![BOB, ALICE, CAROL])
        .get()?;
    assert_eq!(
        [
            chosen(&chain, ALICE),
            chosen(&chain, BOB),
            chosen(&chain, CAROL)
        ],
        [(1, 2), (1, 2), (0, 1)]
    );

    // Reordered: the first changes, nobody is listed more or less.
    Wrapper::push_from(&chain, dave)
        .setMyHosts(vec![BOB, ALICE])
        .get()?;
    assert_eq!(
        [chosen(&chain, ALICE), chosen(&chain, BOB)],
        [(0, 2), (2, 2)]
    );
    // One dropped, one new.
    Wrapper::push_from(&chain, dave)
        .setMyHosts(vec![CAROL, BOB])
        .get()?;
    assert_eq!(
        [
            chosen(&chain, ALICE),
            chosen(&chain, BOB),
            chosen(&chain, CAROL)
        ],
        [(0, 1), (1, 2), (1, 2)]
    );

    let data = ask(
        &chain,
        Some(dave),
        r#"query { myHosts hostsOf(account: "carol") byPrimary: hosts(sort: "primary") { hosts { account primary listed } } byListed: hosts(sort: "listed") { hosts { account } } }"#,
    );
    assert_eq!(data["myHosts"], serde_json::json!(["carol", "bob"]));
    // AN ACCOUNT'S HOSTS ARE PUBLISHED: the whole list, in its order, to any signed-in account (one who writes
    // to it tries them in that order). Carol's list is bob, alice, carol: she, another account, a host of the
    // list and a host not of it are all told the same; NOBODY NOT SIGNED IN IS TOLD ANYTHING.
    let whole = serde_json::json!(["bob", "alice", "carol"]);
    assert_eq!(
        data["hostsOf"], whole,
        "another signed-in account is told the whole list"
    );
    let carols = r#"query { hostsOf(account: "carol") }"#;
    assert_eq!(ask(&chain, Some(CAROL), carols)["hostsOf"], whole);
    assert_eq!(ask(&chain, Some(BOB), carols)["hostsOf"], whole);
    assert_eq!(ask(&chain, Some(ALICE), carols)["hostsOf"], whole);
    assert_eq!(
        ask(&chain, None, carols)["hostsOf"],
        serde_json::json!([]),
        "nobody not signed in is told"
    );
    // A REQUEST ANOTHER APP'S PAGE PASSED ON IS ANSWERED AS NOBODY, whoever is signed in at that app: carol's
    // own list, asked for through another app's host with her session there, is not told; nor is "my hosts".
    let through = passed_on(
        &chain,
        account!("accounts"),
        CAROL,
        r#"query { myHosts hostsOf(account: "carol") }"#,
    );
    assert_eq!(
        (&through["hostsOf"], &through["myHosts"]),
        (&serde_json::json!([]), &serde_json::json!([]))
    );
    assert_eq!(
        ask(&chain, Some(CAROL), r#"query { myHosts }"#)["myHosts"],
        whole,
        "asked directly she is told"
    );
    // The order is the account's and follows its list; an account with no list, or no such account: none.
    Wrapper::push_from(&chain, CAROL)
        .setMyHosts(vec![CAROL, BOB])
        .get()?;
    assert_eq!(
        ask(&chain, Some(dave), carols)["hostsOf"],
        serde_json::json!(["carol", "bob"])
    );
    Wrapper::push_from(&chain, CAROL)
        .setMyHosts(vec![BOB, ALICE, CAROL])
        .get()?;
    assert_eq!(ask(&chain, Some(dave), carols)["hostsOf"], whole);
    assert_eq!(
        ask(&chain, Some(dave), r#"query { hostsOf(account: "alice") }"#)["hostsOf"],
        serde_json::json!([])
    );
    assert_eq!(
        ask(
            &chain,
            Some(dave),
            r#"query { hostsOf(account: "No Such") }"#
        )["hostsOf"],
        serde_json::json!([])
    );
    // What is gone is refused: there is nothing to show or hide of a published list, and no one inbox host.
    for gone in ["myShown", "myInboxHidden", r#"inboxOf(account: "carol")"#] {
        assert!(
            !refused(&chain, Some(CAROL), &format!("query {{ {gone} }}")).is_empty(),
            "{gone} is answered no more"
        );
    }
    assert_eq!(
        data["byPrimary"]["hosts"],
        serde_json::json!([{ "account": "bob", "primary": 1, "listed": 2 }, { "account": "carol", "primary": 1, "listed": 2 }, { "account": "alice", "primary": 0, "listed": 1 }])
    );

    // A host leaves: the lists are not rewritten; it is not shown in them,
    // and its counts stand for the lists that still name it.
    Wrapper::push_from(&chain, BOB).unregister().get()?;
    let data = ask(&chain, Some(dave), r#"query { myHosts }"#);
    assert_eq!(data["myHosts"], serde_json::json!(["carol"]));
    assert_eq!(chosen(&chain, BOB), (1, 2));
    // The next change of a list cannot keep it, and the counts follow exactly.
    assert!(
        error!(Wrapper::push_from(&chain, dave).setMyHosts(vec![BOB, CAROL]))
            .contains("not a registered host")
    );
    Wrapper::push_from(&chain, dave)
        .setMyHosts(vec![CAROL])
        .get()?;
    assert_eq!(chosen(&chain, BOB), (1, 1));
    Wrapper::push_from(&chain, CAROL).setMyHosts(vec![]).get()?;
    assert_eq!(
        [
            chosen(&chain, ALICE),
            chosen(&chain, BOB),
            chosen(&chain, CAROL)
        ],
        [(0, 0), (0, 0), (1, 1)]
    );
    assert!(
        ChosenTable::with_service(HOSTS)
            .get_index_pk()
            .get(&BOB)
            .is_none(),
        "a count of nothing is no row"
    );
    assert!(MyHostsTable::with_service(HOSTS)
        .get_index_pk()
        .get(&CAROL)
        .is_none());
    Ok(())
}

/// The count of the producers' votes. Nothing here changes the consensus
/// set: the chain has its one producer before and after.
#[psibase::test_case(packages("Hosts"))]
fn asking_to_produce(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    let before = psibase::services::producers::Wrapper::push(&chain)
        .getProducers()
        .get()?;
    assert_eq!(before, vec![PROD]);

    assert!(
        error!(Wrapper::push_from(&chain, ALICE).askProduce()).contains("not a registered host")
    );
    Wrapper::push_from(&chain, ALICE)
        .register(1, 1, 1, 1)
        .get()?;
    assert!(error!(Wrapper::push_from(&chain, ALICE).acceptNom()).contains("has not asked"));
    assert!(
        error!(Wrapper::push_from(&chain, PROD).voteHost(ALICE, true)).contains("has not asked")
    );
    Wrapper::push_from(&chain, ALICE).askProduce().get()?;
    assert!(
        error!(Wrapper::push_from(&chain, BOB).voteHost(ALICE, true)).contains("only a producer")
    );
    assert!(error!(Wrapper::push_from(&chain, ALICE).acceptNom()).contains("still voting"));

    let asking = |user| {
        ask(
            &chain,
            user,
            r#"query { host(account: "alice") { asking { state yes no producers quorum outcome myVote } } iProduce }"#,
        )
    };
    let data = asking(Some(PROD));
    assert_eq!(
        data["host"]["asking"],
        serde_json::json!({ "state": "asked", "yes": 0, "no": 0, "producers": 1, "quorum": 1, "outcome": "open", "myVote": "" })
    );
    assert_eq!(data["iProduce"], true);
    assert_eq!(asking(Some(BOB))["iProduce"], false);

    // No: refused. Voted again: replaced.
    Wrapper::push_from(&chain, PROD)
        .voteHost(ALICE, false)
        .get()?;
    assert_eq!(asking(Some(PROD))["host"]["asking"]["outcome"], "refused");
    assert!(error!(Wrapper::push_from(&chain, ALICE).acceptNom()).contains("did not admit"));
    chain.start_block();
    Wrapper::push_from(&chain, PROD)
        .voteHost(ALICE, true)
        .get()?;
    let data = asking(Some(PROD));
    assert_eq!(
        (
            data["host"]["asking"]["outcome"].as_str(),
            data["host"]["asking"]["myVote"].as_str(),
            data["host"]["asking"]["yes"].as_u64()
        ),
        (Some("admitted"), Some("yes"), Some(1))
    );

    // Only the host accepts, once; then the voting is over.
    assert!(error!(Wrapper::push_from(&chain, BOB).acceptNom()).contains("has not asked"));
    Wrapper::push_from(&chain, ALICE).acceptNom().get()?;
    assert_eq!(asking(None)["host"]["asking"]["state"], "accepted");
    assert!(error!(Wrapper::push_from(&chain, ALICE).acceptNom()).contains("already accepted"));
    chain.start_block();
    assert!(error!(Wrapper::push_from(&chain, PROD).voteHost(ALICE, false)).contains("is over"));

    // THE SET DID NOT CHANGE: this service counts and nothing more.
    assert_eq!(
        psibase::services::producers::Wrapper::push(&chain)
            .getProducers()
            .get()?,
        before
    );

    // Asking again starts over; the window closes after seven days.
    Wrapper::push_from(&chain, ALICE).askProduce().get()?;
    assert_eq!(asking(None)["host"]["asking"]["yes"], 0);
    chain.start_block_after(MicroSeconds::from_ticks(8 * 24 * 3600 * 1_000_000));
    assert!(error!(Wrapper::push_from(&chain, PROD).voteHost(ALICE, true)).contains("is over"));
    assert_eq!(asking(None)["host"]["asking"]["outcome"], "refused");
    Wrapper::push_from(&chain, ALICE).withdraw().get()?;
    assert!(asking(None)["host"]["asking"].is_null());
    // Unregistering takes the asking and its votes with it.
    Wrapper::push_from(&chain, ALICE).askProduce().get()?;
    Wrapper::push_from(&chain, PROD)
        .voteHost(ALICE, true)
        .get()?;
    Wrapper::push_from(&chain, ALICE).unregister().get()?;
    assert!(CandidacyTable::with_service(HOSTS)
        .get_index_pk()
        .get(&ALICE)
        .is_none());
    assert!(VoteTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(ALICE, PROD))
        .is_none());
    Ok(())
}

fn host_row(chain: &psibase::Chain, host: AccountNumber) -> Host {
    let _ = chain;
    HostTable::with_service(HOSTS)
        .get_index_pk()
        .get(&host)
        .unwrap()
}

#[psibase::test_case(packages("Hosts"))]
fn paid_in_advance(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::deposits;
    use psibase::services::token_types::Precision;
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    people(&chain);
    let app = account!("ipfs");
    let digest = Checksum256::from([7u8; 32]);
    // (The ledger tells a balance only to its parties.)
    let own = |who: AccountNumber, token: u32| {
        Tokens::push_from(&chain, who)
            .getBalance(token, who)
            .get()
            .unwrap()
            .value
    };
    let held = |token: u32, at: &Address| {
        Tokens::push_from(&chain, BOB)
            .getEscrow(token, at.clone())
            .get()
            .unwrap()
            .amount
            .value
    };

    // A token (carol's), and bob with some of it.
    let token = Tokens::push_from(&chain, CAROL)
        .create(Precision::new(4).unwrap(), 1_000_000_000.into())
        .get()?;
    Tokens::push_from(&chain, CAROL)
        .mint(token, 1_000_000.into(), "".into())
        .get()?;
    for who in [ALICE, BOB] {
        Tokens::push_from(&chain, who).accept(token).get()?;
        // (What others pay them lands; without this it waits to be taken, as any first payment does.)
        Tokens::push_from(&chain, who)
            .setState(token, psibase::services::tokens::STATE_ACCEPT)
            .get()?;
    }
    Tokens::push_from(&chain, CAROL)
        .transfer(
            token,
            Address::own(CAROL),
            Address::own(BOB),
            50_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Tokens::push_from(&chain, CAROL)
        .transfer(
            token,
            Address::own(CAROL),
            Address::own(ALICE),
            1_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .register(1, 2, 3, 4)
        .get()?;
    let at = deposits::address(HOSTS, BOB, ALICE);

    // NOTHING BEFORE THE TOKEN IS SAID, and only this service's own account says it, once.
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).claim(BOB, app, 202612, 1, digest.clone()))
            .contains("not set up")
    );
    assert!(
        Tokens::push_from(&chain, BOB)
            .transfer(
                token,
                Address::own(BOB),
                at.clone(),
                10_000.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE
            )
            .get()
            .is_err(),
        "no offer yet: no address opens"
    );
    assert!(error!(Wrapper::push_from(&chain, ALICE).setToken(token)).contains("own account"));
    Wrapper::push_from(&chain, HOSTS).setToken(token).get()?;
    assert!(error!(Wrapper::push_from(&chain, HOSTS).setToken(token)).contains("for good"));

    // A DEPOSIT IS THE ACCOUNT'S OWN TRANSFER to its address for that host. Nobody else pays into it, and the
    // account does not take from it by itself.
    Tokens::push_from(&chain, BOB)
        .transfer(
            token,
            Address::own(BOB),
            at.clone(),
            10_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    assert_eq!((held(token, &at), own(BOB, token)), (10_000, 40_000));
    // (A stranger: here the host itself, which has funds. The token's ISSUER may pay into any address of its
    // token: that is the token's rule, not this service's.)
    assert!(
        Tokens::push_from(&chain, ALICE)
            .transfer(
                token,
                Address::own(ALICE),
                at.clone(),
                5.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE
            )
            .get()
            .is_err(),
        "a stranger's deposit"
    );
    assert!(
        Tokens::push_from(&chain, BOB)
            .transfer(
                token,
                at.clone(),
                Address::own(BOB),
                5.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE
            )
            .get()
            .is_err(),
        "the account takes nothing out by itself"
    );
    assert!(
        Tokens::push_from(&chain, ALICE)
            .transfer(
                token,
                at.clone(),
                Address::own(ALICE),
                5.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE
            )
            .get()
            .is_err(),
        "nor does the host, but by a claim"
    );

    // (The account's cap comes first, and has a test of its own: `the_accounts_cap`. Here it is out of the way.)
    assert!(error!(Wrapper::push_from(&chain, ALICE).claim(
        BOB,
        app,
        202612,
        4_000,
        digest.clone()
    ))
    .contains("set no cap"));
    Wrapper::push_from(&chain, BOB)
        .setCap(ALICE, 1_000_000)
        .get()?;
    // THE HOST ALONE DRAWS, naming the month and its statement; never beyond what is there.
    Wrapper::push_from(&chain, ALICE)
        .claim(BOB, app, 202612, 4_000, digest.clone())
        .get()?;
    assert_eq!((held(token, &at), own(ALICE, token)), (6_000, 5_000));
    Wrapper::push_from(&chain, ALICE)
        .claim(BOB, app, 202612, 1_000, Checksum256::from([8u8; 32]))
        .get()?;
    assert_eq!(
        ClaimedTable::with_service(HOSTS)
            .get_index_pk()
            .get(&(ALICE, BOB))
            .unwrap()
            .total,
        5_000
    );
    assert!(
        Wrapper::push_from(&chain, ALICE)
            .claim(BOB, app, 202612, 5_001, digest.clone())
            .get()
            .is_err(),
        "more than is there"
    );
    // WHAT AN ACCOUNT PAID A HOST AND WHAT THE HOST DREW IS TOLD TO THE TWO OF THEM AND NOBODY ELSE: bob (the
    // account) and alice (the host) are answered; carol (another account) and nobody (not signed in) are refused,
    // each question.
    let deposit = r#"query { deposit(account: "bob", host: "alice") { claimed noticeGiven tag } }"#;
    let drawn = r#"query { drawn(account: "bob", host: "alice") { app period amount statement } }"#;
    for party in [BOB, ALICE] {
        assert_eq!(
            ask(&chain, Some(party), deposit)["deposit"]["claimed"],
            "5000"
        );
        assert_eq!(
            ask(&chain, Some(party), drawn)["drawn"],
            serde_json::json!([{ "app": app.to_string(), "period": 202612, "amount": "5000", "statement": "08".repeat(32) }])
        );
    }
    for question in [deposit, drawn] {
        assert!(
            refused(&chain, Some(CAROL), question)
                .contains("told only to the account and to the host"),
            "{question}"
        );
        assert!(
            refused(&chain, None, question).contains("sign in"),
            "{question}"
        );
    }
    assert_eq!(held(token, &at), 5_000);
    assert!(
        error!(Wrapper::push_from(&chain, CAROL).claim(BOB, app, 202612, 1, digest.clone()))
            .contains("not a registered host")
    );
    // Another host has no claim on what was paid to this one.
    Wrapper::push_from(&chain, CAROL)
        .register(1, 2, 3, 4)
        .get()?;
    assert!(Wrapper::push_from(&chain, CAROL)
        .claim(BOB, app, 202612, 1, digest.clone())
        .get()
        .is_err());
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).claim(BOB, app, 202613, 1, digest.clone()))
            .contains("year * 100 + month")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).claim(BOB, app, 202612, 0, digest.clone()))
            .contains("nothing to draw")
    );

    // TAKING IT BACK: by notice, and the host's published wait. Meanwhile the host still draws.
    assert!(error!(Wrapper::push_from(&chain, BOB).takeBack(ALICE)).contains("give notice first"));
    // A NOTICE IS FOR WHAT IS DEPOSITED: with nothing there, none is given (so none can be kept ready for a
    // deposit made later).
    assert!(error!(Wrapper::push_from(&chain, CAROL).giveNotice(ALICE))
        .contains("nothing is deposited"));
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).setNotice(deposits::MAX_NOTICE + 1))
            .contains("ninety days")
    );
    // A NEW HOST HAS NO NOTICE IN ITS FIRST SEVEN DAYS, and the seven days every host comes to WAITING for the
    // eighth, told to the account: registering never puts a wait in force at once (`a_host_that_returns`).
    let new = host_row(&chain, ALICE);
    assert_eq!(
        (new.notice_secs, new.notice_next, new.notice_from),
        (
            0,
            deposits::DEFAULT_NOTICE,
            new.since + deposits::DEFAULT_NOTICE
        )
    );
    assert_eq!(
        ask(
            &chain,
            Some(BOB),
            r#"query { deposit(account: "bob", host: "alice") { noticeSecs noticeNext noticeFrom } }"#
        )["deposit"],
        serde_json::json!({ "noticeSecs": 0, "noticeNext": deposits::DEFAULT_NOTICE, "noticeFrom": new.notice_from })
    );
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    let early = NoticeTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(BOB, ALICE))
        .unwrap();
    assert_eq!(
        early.until, early.given,
        "in a host's first week no account waits"
    );
    Wrapper::push_from(&chain, BOB).cancelNotice(ALICE).get()?;
    chain.start_block_after(MicroSeconds::from_ticks(
        (deposits::DEFAULT_NOTICE as i64 + 10) * 1_000_000,
    ));
    // FROM THE EIGHTH DAY, A HOST THAT SAID NOTHING HAS SEVEN DAYS, told to the account before it gives notice.
    assert_eq!(
        ask(
            &chain,
            Some(BOB),
            r#"query { deposit(account: "bob", host: "alice") { noticeSecs } }"#
        )["deposit"]["noticeSecs"],
        deposits::DEFAULT_NOTICE
    );
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    let begun = NoticeTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(BOB, ALICE))
        .unwrap();
    assert_eq!(begun.until - begun.given, deposits::DEFAULT_NOTICE);
    assert!(error!(Wrapper::push_from(&chain, BOB).takeBack(ALICE)).contains("notice"));
    Wrapper::push_from(&chain, BOB).cancelNotice(ALICE).get()?;
    Wrapper::push_from(&chain, ALICE).setNotice(3_600).get()?;
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    assert!(error!(Wrapper::push_from(&chain, BOB).giveNotice(ALICE)).contains("already"));
    let given = NoticeTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(BOB, ALICE))
        .unwrap();
    assert_eq!(given.until - given.given, 3_600);
    // (A longer wait set afterwards does not hold for a notice already given.)
    Wrapper::push_from(&chain, ALICE)
        .setNotice(deposits::MAX_NOTICE)
        .get()?;
    // A LONGER WAIT DOES NOT HOLD AT ONCE FOR ANYBODY (M7 of the review: a host could lengthen its notice to
    // ninety days after an account had paid in). It waits: the notice in force stays the hour, and the account
    // is told what is coming and from when, seven days at the least after it was said.
    let said = host_row(&chain, ALICE);
    assert_eq!(
        (said.notice_secs, said.notice_next, said.notice_from > 0),
        (3_600, deposits::MAX_NOTICE, true)
    );
    let told = ask(
        &chain,
        Some(BOB),
        r#"query { deposit(account: "bob", host: "alice") { noticeSecs noticeNext noticeFrom } }"#,
    )["deposit"]
        .clone();
    assert_eq!(
        told,
        serde_json::json!({ "noticeSecs": 3_600, "noticeNext": deposits::MAX_NOTICE, "noticeFrom": said.notice_from })
    );
    assert_eq!(
        (
            deposits::lengthening_from(1_000, 3_600),
            deposits::lengthening_from(1_000, 0),
            deposits::lengthening_from(1_000, 30 * 86_400)
        ),
        (
            1_000 + deposits::DEFAULT_NOTICE,
            1_000 + deposits::DEFAULT_NOTICE,
            1_000 + 30 * 86_400
        ),
        "after the notice in force, never sooner than seven days"
    );
    assert!(error!(Wrapper::push_from(&chain, BOB).takeBack(ALICE)).contains("not run out"));
    Wrapper::push_from(&chain, ALICE)
        .claim(BOB, app, 202701, 1_000, digest.clone())
        .get()?;
    chain.start_block_after(MicroSeconds::from_ticks(3_601 * 1_000_000));
    Wrapper::push_from(&chain, BOB).takeBack(ALICE).get()?;
    assert_eq!((held(token, &at), own(BOB, token)), (0, 44_000));
    assert!(NoticeTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(BOB, ALICE))
        .is_none());
    // WHAT IS PAID IN AFTER A NOTICE IS NOT FREED BY IT. The review's case: notice first, the deposit later,
    // use against it, and all of it taken back in the block before the host claims. Now: the notice frees what
    // was there when it was given, less what the host drew since; the later deposit stays for the host to draw.
    Tokens::push_from(&chain, BOB)
        .transfer(
            token,
            Address::own(BOB),
            at.clone(),
            1_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    let given = NoticeTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(BOB, ALICE))
        .unwrap();
    assert_eq!((given.amount, given.claimed), (1_000, 6_000));
    // THE NOTICE GIVEN WHILE THE HOST'S LONGER ONE WAITS IS THE ONE IN FORCE: the hour, not the ninety days the
    // host said after bob paid in.
    assert_eq!(
        given.until - given.given,
        3_600,
        "a longer notice that still waits caught an account"
    );
    Tokens::push_from(&chain, BOB)
        .transfer(
            token,
            Address::own(BOB),
            at.clone(),
            9_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    assert_eq!(
        deposits::relied_on(10_000, Some((given.amount, given.claimed)), 6_000),
        9_000,
        "what the host can rely on: the later deposit"
    );
    Wrapper::push_from(&chain, ALICE)
        .claim(BOB, app, 202702, 300, digest.clone())
        .get()?;
    chain.start_block_after(MicroSeconds::from_ticks(
        (deposits::MAX_NOTICE as i64 + 1) * 1_000_000,
    ));
    let before = own(BOB, token);
    Wrapper::push_from(&chain, BOB).takeBack(ALICE).get()?;
    assert_eq!(
        (own(BOB, token) - before, held(token, &at)),
        (700, 9_000),
        "the noticed 1,000 less the 300 drawn; the 9,000 paid in later stay"
    );
    assert!(error!(Wrapper::push_from(&chain, BOB).takeBack(ALICE)).contains("give notice first"));
    Wrapper::push_from(&chain, ALICE)
        .claim(BOB, app, 202702, 9_000, digest.clone())
        .get()?;
    assert_eq!(held(token, &at), 0);
    assert_eq!(
        (
            deposits::freed(1_000, 0, 0),
            deposits::freed(1_000, 5, 2_000),
            deposits::relied_on(500, None, 9),
            deposits::relied_on(500, Some((800, 0)), 0)
        ),
        (1_000, 0, 500, 0)
    );
    // A notice taken back: the deposit stays where it is.
    Tokens::push_from(&chain, BOB)
        .transfer(
            token,
            Address::own(BOB),
            at.clone(),
            2_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    Wrapper::push_from(&chain, BOB).cancelNotice(ALICE).get()?;
    assert!(error!(Wrapper::push_from(&chain, BOB).takeBack(ALICE)).contains("give notice first"));
    assert_eq!(held(token, &at), 2_000);

    // ---- THE LONGER NOTICE, WHEN ITS TIME HAS COME. Before it: an account that gives notice waits the hour
    // (as bob did above, after the host had said ninety days). After it: ninety days, and nothing waits.
    let before = host_row(&chain, ALICE);
    assert_eq!(
        (
            before.notice_at(before.notice_from - 1),
            before.notice_at(before.notice_from)
        ),
        (3_600, deposits::MAX_NOTICE)
    );
    chain.start_block_after(MicroSeconds::from_ticks(
        (deposits::DEFAULT_NOTICE as i64 + 10) * 1_000_000,
    ));
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    let long = NoticeTable::with_service(HOSTS)
        .get_index_pk()
        .get(&(BOB, ALICE))
        .unwrap();
    assert_eq!(long.until - long.given, deposits::MAX_NOTICE);
    assert_eq!(
        ask(
            &chain,
            Some(BOB),
            r#"query { deposit(account: "bob", host: "alice") { noticeSecs noticeNext noticeFrom } }"#,
        )["deposit"],
        serde_json::json!({ "noticeSecs": deposits::MAX_NOTICE, "noticeNext": 0, "noticeFrom": 0 })
    );
    Wrapper::push_from(&chain, BOB).cancelNotice(ALICE).get()?;
    // SHORTER IS AT ONCE, and a longer one said while another waits starts its own wait.
    Wrapper::push_from(&chain, ALICE).setNotice(600).get()?;
    let short = host_row(&chain, ALICE);
    assert_eq!(
        (short.notice_secs, short.notice_next, short.notice_from),
        (600, 0, 0)
    );

    // ---- THE RECORD OF A CLAIM IS ITS EVENT, with the app, the month and the statement's digest, and `drawn`
    // is read from the events: by app and month, the latest month first, of THIS host on THIS account. (No
    // row is kept of a claim: S4 of the landing review.) A second host draws from bob, and from a second
    // account, and alice draws from bob against another month.
    let chat = account!("chat");
    for (payer, amount) in [(BOB, 500u64), (ALICE, 100u64)] {
        Tokens::push_from(&chain, payer)
            .transfer(
                token,
                Address::own(payer),
                deposits::address(HOSTS, payer, CAROL),
                amount.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
            .get()?;
        Wrapper::push_from(&chain, payer)
            .setCap(CAROL, amount)
            .get()?;
    }
    Wrapper::push_from(&chain, CAROL)
        .claim(BOB, chat, 202611, 300, Checksum256::from([9u8; 32]))
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .claim(ALICE, app, 202612, 100, Checksum256::from([6u8; 32]))
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .claim(BOB, app, 202701, 700, Checksum256::from([5u8; 32]))
        .get()?;
    chain.start_block();
    let drawn_of = |asker: AccountNumber, account: &str, host: &str| {
        ask(
            &chain,
            Some(asker),
            &format!(
                r#"query {{ drawn(account: "{account}", host: "{host}") {{ host account app period amount statement }} }}"#
            ),
        )["drawn"]
            .clone()
    };
    for asker in [BOB, ALICE] {
        assert_eq!(
            drawn_of(asker, "bob", "alice"),
            serde_json::json!([
                // (Earlier in this test alice drew 9,300 against 2027-02 and 1,000 against 2027-01; the 700 of
                // just now are added to that month, and the statement named last is the month's.)
                { "host": "alice", "account": "bob", "app": app.to_string(), "period": 202702, "amount": "9300", "statement": "07".repeat(32) },
                { "host": "alice", "account": "bob", "app": app.to_string(), "period": 202701, "amount": "1700", "statement": "05".repeat(32) },
                { "host": "alice", "account": "bob", "app": app.to_string(), "period": 202612, "amount": "5000", "statement": "08".repeat(32) },
            ]),
            "alice's claims on bob, and nobody else's"
        );
    }
    assert_eq!(
        drawn_of(CAROL, "bob", "carol"),
        serde_json::json!([{ "host": "carol", "account": "bob", "app": "chat", "period": 202611, "amount": "300", "statement": "09".repeat(32) }])
    );
    assert_eq!(
        drawn_of(ALICE, "alice", "carol"),
        serde_json::json!([{ "host": "carol", "account": "alice", "app": app.to_string(), "period": 202612, "amount": "100", "statement": "06".repeat(32) }])
    );
    assert!(refused(
        &chain,
        Some(ALICE),
        r#"query { drawn(account: "bob", host: "carol") { amount } }"#
    )
    .contains("told only to the account and to the host"));
    Ok(())
}

/// THE ACCOUNT'S CAP: the most a host draws from one account's deposit in
/// one calendar month. No cap, nothing drawn and nothing counted; raised at
/// once; lowered from the next month.
/// A HOST THAT LEAVES AND RETURNS LENGTHENS NOBODY'S WAIT AT ONCE. Nothing remembers a host that unregistered,
/// so its new row begins with NO notice in force and the seven-day default waiting seven days, as any longer
/// notice waits: a host on an hour's notice cannot, by leaving and returning (in one transaction, even), hold
/// an account that paid in under the hour to seven days. A notice given before it left keeps its end.
#[psibase::test_case(packages("Hosts"))]
fn a_host_that_returns(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::deposits;
    use psibase::services::token_types::Precision;
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    people(&chain);
    let token = Tokens::push_from(&chain, CAROL)
        .create(Precision::new(4).unwrap(), 1_000_000_000.into())
        .get()?;
    Tokens::push_from(&chain, CAROL)
        .mint(token, 1_000_000.into(), "".into())
        .get()?;
    Tokens::push_from(&chain, BOB).accept(token).get()?;
    Tokens::push_from(&chain, BOB)
        .setState(token, psibase::services::tokens::STATE_ACCEPT)
        .get()?;
    Tokens::push_from(&chain, CAROL)
        .transfer(
            token,
            Address::own(CAROL),
            Address::own(BOB),
            50_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Wrapper::push_from(&chain, HOSTS).setToken(token).get()?;
    Wrapper::push_from(&chain, ALICE)
        .register(1, 2, 3, 4)
        .get()?;
    let notice_of = |who: AccountNumber| {
        NoticeTable::with_service(HOSTS)
            .get_index_pk()
            .get(&(who, ALICE))
            .unwrap()
    };
    let week = deposits::DEFAULT_NOTICE;
    let pass = |seconds: u32| {
        chain.start_block_after(MicroSeconds::from_ticks(seconds as i64 * 1_000_000));
    };

    // ---- WHAT A HOST SAYS IN ITS FIRST WEEK WAITS AS ANY LONGER NOTICE DOES (no figure but none is "shorter"
    // than none): an hour does not hold at once, though it is less than the seven days that wait; ninety days
    // hold seven days after they are SAID, which is never before the row's own seven days are over; and none
    // holds at once and nothing waits.
    let new = host_row(&chain, ALICE);
    assert_eq!(
        (new.notice_secs, new.notice_next, new.notice_from),
        (0, week, new.since + week)
    );
    pass(100);
    Wrapper::push_from(&chain, ALICE)
        .setNotice(deposits::MAX_NOTICE)
        .get()?;
    let long = host_row(&chain, ALICE);
    assert_eq!(
        (long.notice_secs, long.notice_next),
        (0, deposits::MAX_NOTICE)
    );
    assert!(
        long.notice_from >= new.notice_from + 100 && long.notice_from <= new.notice_from + 120,
        "seven days after it was said: {} {}",
        long.notice_from,
        new.notice_from
    );
    Wrapper::push_from(&chain, ALICE).setNotice(0).get()?;
    let none = host_row(&chain, ALICE);
    assert_eq!(
        (none.notice_secs, none.notice_next, none.notice_from),
        (0, 0, 0)
    );
    Wrapper::push_from(&chain, ALICE).setNotice(3_600).get()?;
    let hour = host_row(&chain, ALICE);
    assert_eq!((hour.notice_secs, hour.notice_next), (0, 3_600));
    assert!(hour.notice_from >= long.notice_from);
    assert_eq!(hour.notice_at(hour.notice_from - 1), 0);
    // The week passes: the host's notice is an hour, and bob and carol pay in seeing it.
    pass(week + 10);
    assert_eq!(
        host_row(&chain, ALICE).notice_at(hour.notice_from + 10),
        3_600
    );
    for who in [BOB, CAROL] {
        Tokens::push_from(&chain, who)
            .transfer(
                token,
                Address::own(who),
                deposits::address(HOSTS, who, ALICE),
                10_000.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
            .get()?;
    }
    // Carol gives notice under the hour.
    Wrapper::push_from(&chain, CAROL).giveNotice(ALICE).get()?;
    let carols = notice_of(CAROL);
    assert_eq!(carols.until - carols.given, 3_600);

    // ---- THE HOST LEAVES AND RETURNS IN ONE TRANSACTION.
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![
            Action {
                sender: ALICE,
                service: HOSTS,
                method: MethodNumber::from("unregister"),
                rawData: psio::to_pssz(&crate::action_structs::unregister {}).into(),
            },
            Action {
                sender: ALICE,
                service: HOSTS,
                method: MethodNumber::from("register"),
                rawData: psio::to_pssz(&crate::action_structs::register {
                    cpu_price: 1,
                    net_price: 2,
                    storage_price: 3,
                    credit_limit: 4,
                })
                .into(),
            },
        ],
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    assert!(trace.error.is_none(), "{:?}", trace.error);
    chain.start_block();
    // ITS ROW IS A NEW HOST'S, whole: no notice in force, seven days waiting seven days, nothing of the hour.
    let back = host_row(&chain, ALICE);
    assert!(back.since > hour.notice_from);
    assert_eq!(
        back,
        Host {
            account: ALICE,
            since: back.since,
            cpu_price: 1,
            net_price: 2,
            storage_price: 3,
            credit_limit: 4,
            notice_secs: 0,
            notice_next: week,
            notice_from: back.since + week,
            ..Default::default()
        }
    );
    // A NOTICE GIVEN BEFORE IT LEFT ENDS WHEN IT DID: not later (and not sooner).
    let still = notice_of(CAROL);
    assert_eq!(
        (still.given, still.until, still.amount),
        (carols.given, carols.until, carols.amount)
    );
    // BOB, WHO PAID IN SEEING AN HOUR, gives notice in the next block and waits NOTHING: not the seven days a
    // new row once began with, which he never saw. He takes back at once.
    Wrapper::push_from(&chain, BOB).giveNotice(ALICE).get()?;
    let bobs = notice_of(BOB);
    assert_eq!(
        bobs.until, bobs.given,
        "a host that returned held an account to a wait it had not seen"
    );
    Wrapper::push_from(&chain, BOB).takeBack(ALICE).get()?;
    assert_eq!(
        Tokens::push_from(&chain, BOB)
            .getBalance(token, BOB)
            .get()?
            .value,
        50_000
    );
    // Carol's hour is still an hour.
    assert!(error!(Wrapper::push_from(&chain, CAROL).takeBack(ALICE)).contains("not run out"));
    pass(3_601);
    Wrapper::push_from(&chain, CAROL).takeBack(ALICE).get()?;
    // LEFT AND RETURNED IN TWO TRANSACTIONS: the same row (but for when).
    Wrapper::push_from(&chain, ALICE).unregister().get()?;
    Wrapper::push_from(&chain, ALICE)
        .register(1, 2, 3, 4)
        .get()?;
    let again = host_row(&chain, ALICE);
    assert_eq!(
        Host {
            since: back.since,
            notice_from: back.notice_from,
            ..again.clone()
        },
        back
    );
    assert_eq!(again.notice_from, again.since + week);
    // And from its eighth day the returned host has the seven days, with nothing said.
    pass(week + 1);
    let later = host_row(&chain, ALICE);
    assert_eq!(later.notice_at(later.notice_from), week);
    Ok(())
}

#[psibase::test_case(packages("Hosts"))]
fn the_accounts_cap(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::deposits::{self, counted, next_period, period_of, proposed_cap};
    use psibase::services::token_types::Precision;
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    // THE MONTH OF A TIME, and the one after it.
    assert_eq!(
        (
            period_of(0),
            period_of(1_709_251_199),
            period_of(1_709_251_200)
        ),
        (197001, 202402, 202403)
    );
    assert_eq!(
        (period_of(1_798_761_599), period_of(1_798_761_600)),
        (202612, 202701)
    );
    assert_eq!(
        (period_of(4_107_499_200), period_of(4_107_542_400)),
        (210002, 210003),
        "2100 is no leap year"
    );
    assert_eq!((next_period(202611), next_period(202612)), (202612, 202701));
    // WHAT HOME PROPOSES: the host's posted price for the whole quota for a month, and a quarter more.
    assert_eq!(proposed_cap(4_000, 10_000_000_000), 50_000);
    assert_eq!(
        (
            proposed_cap(3, 1_000_000_000),
            proposed_cap(0, 5_000_000_000),
            proposed_cap(u64::MAX, u64::MAX)
        ),
        (4, 1, u64::MAX)
    );
    // WHAT COUNTS: nothing without a cap.
    assert_eq!(
        (
            counted(700, None),
            counted(700, Some(0)),
            counted(700, Some(1))
        ),
        (0, 0, 700)
    );

    people(&chain);
    let app = account!("ipfs");
    let digest = Checksum256::from([7u8; 32]);
    let token = Tokens::push_from(&chain, CAROL)
        .create(Precision::new(4).unwrap(), 1_000_000_000.into())
        .get()?;
    Tokens::push_from(&chain, CAROL)
        .mint(token, 1_000_000.into(), "".into())
        .get()?;
    for who in [ALICE, BOB] {
        Tokens::push_from(&chain, who).accept(token).get()?;
        Tokens::push_from(&chain, who)
            .setState(token, psibase::services::tokens::STATE_ACCEPT)
            .get()?;
    }
    Tokens::push_from(&chain, CAROL)
        .transfer(
            token,
            Address::own(CAROL),
            Address::own(BOB),
            50_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .register(1, 2, 3, 4)
        .get()?;
    Wrapper::push_from(&chain, HOSTS).setToken(token).get()?;
    let at = deposits::address(HOSTS, BOB, ALICE);
    let held = |at: &Address| {
        Tokens::push_from(&chain, BOB)
            .getEscrow(token, at.clone())
            .get()
            .unwrap()
            .amount
            .value
    };
    let claim = |amount: u64| {
        Wrapper::push_from(&chain, ALICE).claim(BOB, app, 202612, amount, digest.clone())
    };
    let row = || {
        CapTable::with_service(HOSTS)
            .get_index_pk()
            .get(&(BOB, ALICE))
    };
    let told = |who: AccountNumber| {
        ask(&chain, Some(who), r#"query { deposit(account: "bob", host: "alice") { cap capLower capLowerFrom month drawnThisMonth } }"#)["deposit"].clone()
    };

    // A DEPOSIT WITHOUT A CAP: the transfer is the account's own and lands, and the host draws none of it.
    Tokens::push_from(&chain, BOB)
        .transfer(
            token,
            Address::own(BOB),
            at.clone(),
            30_000.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    assert!(error!(claim(1)).contains("set no cap for this host: nothing may be drawn"));
    assert_eq!((held(&at), row()), (30_000, None));
    assert_eq!(told(BOB)["cap"], "0");
    assert_eq!(
        counted(
            deposits::relied_on(held(&at), None, 0),
            row().map(|r| r.cap)
        ),
        0,
        "nor does its node count it"
    );
    // A first cap is more than nothing; and the host does not set it (what alice sets is her own, for herself).
    assert!(error!(Wrapper::push_from(&chain, BOB).setCap(ALICE, 0)).contains("more than nothing"));
    Wrapper::push_from(&chain, ALICE)
        .setCap(ALICE, 1_000_000)
        .get()?;
    assert!(row().is_none() && error!(claim(1)).contains("set no cap"));

    // AT THE CAP, AND ONE ABOVE IT.
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 5_000).get()?;
    assert!(error!(claim(5_001)).contains("over the account's cap for this month"));
    claim(5_000).get()?;
    assert!(error!(claim(1)).contains("over the account's cap"));
    assert_eq!(held(&at), 25_000);
    // (Naming another month of use does not open another cap: the cap is of the month the claim is made in.)
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).claim(BOB, app, 202611, 1, digest.clone()))
            .contains("over the account's cap")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).claim(
            BOB,
            account!("chat"),
            202612,
            1,
            digest.clone()
        ))
        .contains("over the account's cap"),
        "nor another app"
    );
    // RAISED AT ONCE; and two claims that together pass it: the second is refused.
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 8_000).get()?;
    claim(2_000).get()?;
    assert!(error!(claim(1_001)).contains("over the account's cap"));
    claim(1_000).get()?;
    assert!(error!(claim(1)).contains("over the account's cap"));
    assert_eq!(held(&at), 22_000);
    assert!(
        error!(claim(u64::MAX)).contains("over the account's cap"),
        "no overflow past it"
    );

    // LOWERED FROM THE NEXT MONTH. This month the host still has what it was promised.
    let month = row().unwrap().period;
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 3_000).get()?;
    assert_eq!(
        row().unwrap(),
        Cap {
            account: BOB,
            host: ALICE,
            cap: 8_000,
            lower: 3_000,
            lower_from: next_period(month),
            period: month,
            drawn: 8_000
        }
    );
    // (Raising withdraws a lowering that has not begun.)
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 9_000).get()?;
    assert_eq!((row().unwrap().cap, row().unwrap().lower_from), (9_000, 0));
    claim(1_000).get()?;
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 3_000).get()?;
    for party in [BOB, ALICE] {
        assert_eq!(
            told(party),
            serde_json::json!({ "cap": "9000", "capLower": "3000", "capLowerFrom": next_period(month), "month": month, "drawnThisMonth": "9000" })
        );
    }
    assert!(refused(
        &chain,
        Some(CAROL),
        r#"query { deposit(account: "bob", host: "alice") { cap } }"#
    )
    .contains("told only to the account and to the host"));
    assert!(error!(claim(1)).contains("over the account's cap"));
    // The next month (or a later one): the lower cap is the cap, and nothing is drawn yet.
    chain.start_block_after(MicroSeconds::from_ticks(32 * 86_400 * 1_000_000));
    let later = told(BOB);
    assert!(later["month"].as_u64().unwrap() > month as u64);
    assert_eq!(
        (
            &later["cap"],
            &later["capLower"],
            &later["capLowerFrom"],
            &later["drawnThisMonth"]
        ),
        (&"3000".into(), &"0".into(), &0.into(), &"0".into())
    );
    assert!(error!(claim(3_001)).contains("over the account's cap"));
    claim(3_000).get()?;
    assert!(error!(claim(1)).contains("over the account's cap"));
    assert_eq!(
        (
            held(&at),
            row().unwrap().cap,
            row().unwrap().lower_from,
            row().unwrap().drawn
        ),
        (18_000, 3_000, 0, 3_000)
    );

    // NOTHING IS A LOWER CAP TOO: from the month after, the host draws nothing and counts nothing.
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 0).get()?;
    chain.start_block_after(MicroSeconds::from_ticks(32 * 86_400 * 1_000_000));
    assert!(error!(claim(1)).contains("set no cap"));
    assert_eq!(told(ALICE)["cap"], "0");
    let now = told(ALICE)["month"].as_u64().unwrap() as u32;
    assert_eq!(counted(18_000, row().map(|r| r.at(now).cap)), 0);
    // And a cap again, at once.
    Wrapper::push_from(&chain, BOB).setCap(ALICE, 10).get()?;
    claim(10).get()?;
    assert!(error!(claim(1)).contains("over the account's cap"));
    assert_eq!(held(&at), 17_990);
    Ok(())
}
