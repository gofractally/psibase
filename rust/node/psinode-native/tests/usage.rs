//! The usage meter (`usage.rs`, `usage_meter.rs`): the cases of the C++
//! `libraries/psibase/native/tests/UsageMeterTests.cpp`, by their names
//! there. The run-origin cases (the `RunOriginRow` and `SocketIdentityRow`
//! messages) are in `tests/usage_meter.rs`.
//!
//! Not ported: "a flush racing subjective commits loses nothing on either
//! side" (it races the C++ run-queue and HTTP threads' sections with the
//! chain thread's flush; here every node-local write, the flush included,
//! is the node thread's), and the two cases the C++ suite does not run
//! either ("flush cost" `[.bench]`, "cost per request" `[.request]`).

mod common;
use common::Scratch;
use psibase::{
    IPAddress, IPV4Address, IPV6Address, SocketEndpoint, UsageConfigRow, UsageCounters, UsageRow,
};
use psinode_native::db::SharedDatabase;
use psinode_native::usage::{
    add, forwarded_for, is_zero, usage_units, IpPrefix, UsageField, UsageIdentity, UsageKind,
    UsageRetention,
};
use psinode_native::usage_meter::{
    row_identity, usage_key, Changes, UsageConnection, UsageMeter, UsageSettings,
};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn ip(text: &str) -> IPAddress {
    text.parse().unwrap()
}
fn tcp(address: &str) -> SocketEndpoint {
    let port = 4000;
    match ip(address) {
        IPAddress::IPV4Address(address) => {
            SocketEndpoint::IPV4Endpoint(psibase::IPV4Endpoint { address, port })
        }
        IPAddress::IPV6Address(address) => {
            SocketEndpoint::IPV6Endpoint(psibase::IPV6Endpoint { address, port })
        }
    }
}
fn unix(path: &str) -> SocketEndpoint {
    SocketEndpoint::LocalEndpoint(psibase::LocalEndpoint { path: path.into() })
}
fn id(text: &str) -> UsageIdentity {
    UsageIdentity::parse(text).unwrap_or_else(|| panic!("{text}"))
}
fn v4(a: u8, b: u8, c: u8, d: u8) -> IPAddress {
    IPAddress::IPV4Address(IPV4Address {
        bytes: [a, b, c, d],
    })
}

/// A meter with a clock the test moves.
struct TestMeter {
    now: Arc<AtomicU64>,
    meter: UsageMeter,
}
impl TestMeter {
    fn new(settings: UsageSettings) -> TestMeter {
        let now = Arc::new(AtomicU64::new(1_000_000));
        let clock = now.clone();
        TestMeter {
            now,
            meter: UsageMeter::with_clock(settings, move || clock.load(Ordering::Relaxed)),
        }
    }
    fn now(&self) -> u64 {
        self.now.load(Ordering::Relaxed)
    }
    fn set(&self, now: u64) {
        self.now.store(now, Ordering::Relaxed)
    }
    fn advance(&self, seconds: u64) {
        self.now.fetch_add(seconds, Ordering::Relaxed);
    }
    fn find(&self, text: &str) -> psinode_native::usage_meter::UsageHandle {
        self.meter.find(&id(text)).unwrap()
    }
}

/// What a reader of the table sees: the rows written so far.
#[derive(Default)]
struct Stored {
    rows: BTreeMap<UsageIdentity, UsageRow>,
}
impl Stored {
    fn apply(&mut self, changes: Changes) {
        for identity in &changes.removed {
            self.rows.remove(identity);
        }
        for row in changes.rows {
            self.rows.insert(row_identity(&row).unwrap(), row);
        }
    }
    fn total(&self) -> UsageCounters {
        sum(self.rows.values())
    }
    fn find(&self, text: &str) -> Option<&UsageRow> {
        self.rows.get(&id(text))
    }
    fn get(&self, text: &str) -> &UsageRow {
        self.find(text).unwrap_or_else(|| panic!("no row {text}"))
    }
}

fn sum<'a>(rows: impl IntoIterator<Item = &'a UsageRow>) -> UsageCounters {
    let mut result = UsageCounters::default();
    for row in rows {
        add(&mut result, &row.total);
    }
    result
}

#[test]
fn usage_identity_addresses() {
    assert_eq!(
        UsageIdentity::address(&ip("203.0.113.7")).to_string(),
        "ip:203.0.113.7"
    );
    // IPv6 is counted by /64
    assert_eq!(
        UsageIdentity::address(&ip("2001:db8:1:2:3:4:5:6")),
        UsageIdentity::address(&ip("2001:db8:1:2::1"))
    );
    assert_eq!(
        UsageIdentity::address(&ip("2001:db8:1:2:3:4:5:6")).to_string(),
        "ip:2001:db8:1:2::/64"
    );
    assert_ne!(
        UsageIdentity::address(&ip("2001:db8:1:3::1")),
        UsageIdentity::address(&ip("2001:db8:1:2::1"))
    );
    // IPv4-mapped IPv6 is the IPv4 address
    assert_eq!(
        UsageIdentity::address(&ip("::ffff:203.0.113.7")),
        UsageIdentity::address(&ip("203.0.113.7"))
    );
    // The zone is dropped
    let IPAddress::IPV6Address(plain) = ip("fe80::1") else {
        panic!()
    };
    let zoned = IPAddress::IPV6Address(IPV6Address {
        bytes: plain.bytes,
        zone: 7,
    });
    assert_eq!(
        UsageIdentity::address(&zoned),
        UsageIdentity::address(&ip("fe80::2"))
    );
}

#[test]
fn usage_identity_text_form_is_validated() {
    for good in [
        "local:unix",
        "local:loopback",
        "local:node",
        "local:unknown",
        "ip:203.0.113.7",
        "ip:2001:db8:1:2::/64",
        "account:alice",
        "account:x-admin",
        "peer:203.0.113.9",
        "peer:loopback",
        "peer:unix",
        "overflow:ip",
        "expired:account",
    ] {
        assert_eq!(
            UsageIdentity::parse(good).map(|i| i.to_string()).as_deref(),
            Some(good),
            "{good}"
        );
    }
    let too_long = format!("account:{}", "a".repeat(200));
    for bad in [
        "",
        "ip",
        "ip:",
        ":alice",
        "bogus:alice",
        "local:root",
        "ip:999.1.1.1",
        "ip:203.0.113.007",
        "ip:2001:db8:1:2::1",
        "ip:2001:db8:1:2:3::/64",
        "ip:2001:db8::/48",
        "ip:::ffff:1.2.3.4/64",
        "account:Alice",
        "account:alice bob",
        "account:",
        "guest:abc",
        "overflow:overflow",
        "overflow:nothing",
        "ip:203.0.113.7\n",
        too_long.as_str(),
    ] {
        assert!(UsageIdentity::parse(bad).is_none(), "{bad:?}");
    }
    assert!(!UsageIdentity {
        kind: UsageKind::Account,
        id: "a\0b".into()
    }
    .is_valid());
    // (Not in the C++ case: the kinds added since, by their rules there.)
    assert!(id("host:tokens").is_valid());
    assert!(id("visitor:0123456789abcdef0123456789abcdef").is_valid());
    assert!(UsageIdentity::parse("visitor:0123456789ABCDEF0123456789abcdef").is_none());
    assert!(UsageIdentity::parse("visitor:0123").is_none());
}

#[test]
fn usage_identity_forwarding_headers_only_from_trusted_proxies() {
    let none: Vec<IpPrefix> = Vec::new();
    let proxies = vec![IpPrefix::parse("10.0.0.0/8").unwrap()];
    let resolve =
        |endpoint: Option<SocketEndpoint>, forwarded: &[Option<&str>], proxies: &[IpPrefix]| {
            let forwarded: Vec<Option<IPAddress>> =
                forwarded.iter().map(|entry| entry.map(ip)).collect();
            UsageIdentity::resolve(endpoint.as_ref(), &forwarded, proxies).to_string()
        };
    // No endpoint: nobody we can name
    assert_eq!(resolve(None, &[], &none), "local:unknown");
    // Local transports without headers
    assert_eq!(
        resolve(Some(unix("/run/psinode.sock")), &[], &none),
        "local:unix"
    );
    assert_eq!(
        resolve(Some(tcp("127.0.0.1")), &[], &none),
        "local:loopback"
    );
    assert_eq!(resolve(Some(tcp("::1")), &[], &none), "local:loopback");
    // A direct client
    assert_eq!(
        resolve(Some(tcp("203.0.113.7")), &[], &none),
        "ip:203.0.113.7"
    );

    // A direct client cannot name itself: its headers are ignored
    assert_eq!(
        resolve(Some(tcp("203.0.113.7")), &[Some("198.51.100.1")], &none),
        "ip:203.0.113.7"
    );
    assert_eq!(
        resolve(Some(tcp("203.0.113.7")), &[Some("127.0.0.1")], &proxies),
        "ip:203.0.113.7"
    );

    // Behind a local reverse proxy
    assert_eq!(
        resolve(Some(tcp("127.0.0.1")), &[Some("198.51.100.1")], &none),
        "ip:198.51.100.1"
    );
    assert_eq!(
        resolve(Some(unix("sock")), &[Some("198.51.100.1")], &none),
        "ip:198.51.100.1"
    );
    // The right-most address that is not itself a trusted proxy: what the
    // client wrote to the left of it is not believed.
    assert_eq!(
        resolve(
            Some(tcp("127.0.0.1")),
            &[Some("1.1.1.1"), Some("198.51.100.1")],
            &none
        ),
        "ip:198.51.100.1"
    );
    let three = [Some("1.1.1.1"), Some("198.51.100.1"), Some("10.1.2.3")];
    assert_eq!(
        resolve(Some(tcp("127.0.0.1")), &three, &proxies),
        "ip:198.51.100.1"
    );
    // An unconfigured intermediate is the nearest party we cannot vouch for
    assert_eq!(
        resolve(Some(tcp("127.0.0.1")), &three, &none),
        "ip:10.1.2.3"
    );
    // A configured proxy that is not local
    assert_eq!(
        resolve(Some(tcp("10.1.2.3")), &[Some("198.51.100.1")], &proxies),
        "ip:198.51.100.1"
    );
    assert_eq!(
        resolve(Some(tcp("10.1.2.3")), &[Some("198.51.100.1")], &none),
        "ip:10.1.2.3"
    );
    // Every hop trusted: the transport peer
    assert_eq!(
        resolve(
            Some(tcp("127.0.0.1")),
            &[Some("10.1.2.3"), Some("127.0.0.1")],
            &proxies
        ),
        "local:loopback"
    );
    assert_eq!(
        resolve(Some(tcp("10.1.2.3")), &[Some("10.9.9.9")], &proxies),
        "ip:10.1.2.3"
    );
    // An entry that is not an address ends the walk at the proxy
    assert_eq!(
        resolve(Some(tcp("127.0.0.1")), &[Some("198.51.100.1"), None], &none),
        "local:loopback"
    );
    // IPv6 clients behind a proxy are counted by /64
    assert_eq!(
        resolve(
            Some(tcp("127.0.0.1")),
            &[Some("2001:db8:1:2:3:4:5:6")],
            &none
        ),
        "ip:2001:db8:1:2::/64"
    );

    // Peer connections are named by the address of the connection
    assert_eq!(
        UsageIdentity::peer(Some(&tcp("203.0.113.9"))),
        id("peer:203.0.113.9")
    );
    assert_eq!(
        UsageIdentity::peer(Some(&tcp("127.0.0.1"))),
        id("peer:loopback")
    );
    assert_eq!(UsageIdentity::peer(Some(&unix("x"))), id("peer:unix"));
    assert_eq!(UsageIdentity::peer(None).to_string(), "peer:unknown");
}

/// Not a C++ case of this file: the reader of the two forwarding headers
/// (`HttpHeaders.cpp`, `forwardedFor`), which the connection test below
/// goes through, and the prefix test of `IPAddressPrefix::contains`.
#[test]
fn forwarding_headers_and_prefixes_are_read_as_the_cpp_reads_them() {
    let list = |headers: &[(&str, &str)]| -> Vec<Option<String>> {
        forwarded_for(
            headers
                .iter()
                .map(|(name, value)| (*name, value.as_bytes())),
        )
        .into_iter()
        .map(|entry| entry.map(|address| address.to_string()))
        .collect()
    };
    let some = |text: &str| Some(text.to_string());
    assert_eq!(
        list(&[("X-Forwarded-For", "198.51.100.7")]),
        [some("198.51.100.7")]
    );
    assert_eq!(
        list(&[("x-forwarded-for", "1.1.1.1, 2001:db8::1 ,unknown")]),
        [some("1.1.1.1"), some("2001:db8::1"), None]
    );
    // Forwarded first, whatever the order of the headers
    assert_eq!(
        list(&[
            ("X-Forwarded-For", "198.51.100.7"),
            ("Forwarded", "for=203.0.113.9;proto=https")
        ]),
        [some("203.0.113.9"), some("198.51.100.7")]
    );
    assert_eq!(
        list(&[(
            "Forwarded",
            "For=\"[2001:db8::1]:4711\", for=\"192.0.2.43:80\", for=_hidden, by=1.2.3.4"
        )]),
        [some("2001:db8::1"), some("192.0.2.43"), None, None]
    );
    // An address with a port has a colon, which no token has: unquoted, the
    // element names nobody
    assert_eq!(list(&[("Forwarded", "for=192.0.2.43:80")]), [None]);
    // A parameter twice, a value that is no token, a port that is none
    assert_eq!(list(&[("Forwarded", "for=1.2.3.4;for=1.2.3.5")]), [None]);
    assert_eq!(list(&[("Forwarded", "for=1.2.3.4;proto=a b")]), [None]);
    assert_eq!(list(&[("Forwarded", "for=\"1.2.3.4:99999\"")]), [None]);
    assert_eq!(
        list(&[("Forwarded", "for=\"1.2.3.4:_x\"")]),
        [some("1.2.3.4")]
    );
    // A comma inside a quoted string does not split
    assert_eq!(
        list(&[("Forwarded", "for=1.2.3.4;host=\"a,b\"")]),
        [some("1.2.3.4")]
    );
    assert_eq!(list(&[("Accept", "x")]), Vec::<Option<String>>::new());

    let contains =
        |prefix: &str, address: &str| IpPrefix::parse(prefix).unwrap().contains(&ip(address));
    assert!(contains("10.0.0.0/8", "10.200.1.1"));
    assert!(!contains("10.0.0.0/8", "11.0.0.1"));
    assert!(contains("172.16.0.0/12", "172.20.1.1"));
    assert!(!contains("172.16.0.0/12", "172.32.1.1"));
    assert!(contains("0.0.0.0/0", "8.8.8.8"));
    assert!(contains("203.0.113.7", "203.0.113.7"));
    assert!(!contains("203.0.113.7", "203.0.113.8"));
    assert!(contains("fd00::/8", "fd12::1"));
    assert!(!contains("fd00::/8", "fe80::1"));
    assert!(!contains("fd00::/8", "10.0.0.1"));
    // A prefix may be written with any address inside it.
    assert!(contains("10.1.2.3/12", "10.1.2.3"));
    assert!(contains("10.1.2.3/12", "10.0.0.1"));
    assert!(contains("10.1.2.3/12", "10.15.255.255"));
    assert!(!contains("10.1.2.3/12", "10.16.0.1"));
    assert!(contains("fd12:3456::1/10", "fd00::1"));
    assert!(!contains("fd12:3456::1/10", "fe00::1"));
    assert_eq!(IpPrefix::parse("10.0.0.0/8").unwrap().text(), "10.0.0.0/8");
    assert_eq!(IpPrefix::parse("::1").unwrap().text(), "::1/128");
    for bad in [
        "10.0.0.0/33",
        "10.0.0.0/",
        "10.0.0.0/+8",
        "localhost",
        "::1/129",
    ] {
        assert!(IpPrefix::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn usage_retention_grows_with_use_between_a_floor_and_a_cap() {
    let r = UsageRetention::default();
    assert_eq!(r.seconds(&UsageCounters::default()), r.base);
    let one = UsageCounters {
        requests: 1,
        requestNs: 2_500_000,
        bytesIn: 300,
        ..Default::default()
    };
    assert_eq!(usage_units(&one), 3);
    assert_eq!(r.seconds(&one), r.base + 3 * r.per_unit);
    let heavy = UsageCounters {
        bytesOut: 65536 * 1000,
        trxPushed: 50,
        trialNs: 400_000_000,
        ..one.clone()
    };
    assert_eq!(usage_units(&heavy), 3 + 1000 + 50 + 400);
    assert!(r.seconds(&heavy) > r.seconds(&one));
    let huge = UsageCounters {
        requests: u64::MAX,
        bytesIn: u64::MAX,
        ..Default::default()
    };
    assert_eq!(r.seconds(&huge), r.max);
}

#[test]
fn usage_meter_attribution() {
    let t = TestMeter::new(UsageSettings::default());
    let alice = t.find("account:alice");
    let addr = t.find("ip:203.0.113.7");
    assert!(!Arc::ptr_eq(&alice, &addr));
    assert!(Arc::ptr_eq(&t.find("account:alice"), &alice));
    assert!(Arc::ptr_eq(
        &t.meter
            .find_cached(&id("account:alice"), Some(&alice))
            .unwrap(),
        &alice
    ));
    assert!(Arc::ptr_eq(
        &t.meter
            .find_cached(&id("ip:203.0.113.7"), Some(&alice))
            .unwrap(),
        &addr
    ));
    // An identity that is not valid is not used as a key
    let invalid = UsageIdentity {
        kind: UsageKind::Account,
        id: "Not A Name".into(),
    };
    assert_eq!(
        t.meter.find(&invalid).unwrap().identity,
        id("local:unknown")
    );

    alice.add(UsageField::Requests, 2);
    alice.add(UsageField::BytesIn, 100);
    alice.add_time(UsageField::RequestNs, Duration::from_nanos(5000));
    alice.add_time(UsageField::RequestNs, Duration::ZERO); // ignored
    addr.add(UsageField::Requests, 1);

    let mut stored = Stored::default();
    stored.apply(t.meter.collect());
    let a = stored.get("account:alice");
    assert_eq!(a.total.requests, 2);
    assert_eq!(a.total.bytesIn, 100);
    assert_eq!(a.total.requestNs, 5000);
    assert_eq!(a.current, a.total);
    assert_eq!(a.firstSeen, t.now());
    assert_eq!(a.lastSeen, t.now());
    assert_eq!(
        a.keepUntil,
        t.now() + t.meter.settings().retention.seconds(&a.total)
    );
    assert_eq!(stored.get("ip:203.0.113.7").total.requests, 1);

    // Nothing changed: nothing is written
    let idle = t.meter.collect();
    assert!(idle.rows.is_empty() && idle.removed.is_empty());

    // A record that counted nothing is not written, and is forgotten once
    // nobody holds it: a client whose requests are all charged to an
    // account leaves no record of its address.
    {
        let unused = t.find("ip:203.0.113.99");
        let held = t.meter.collect();
        assert!(held.rows.is_empty());
        assert!(!unused.detached());
        assert!(Arc::ptr_eq(&t.find("ip:203.0.113.99"), &unused));
    }
    let dropped = t.meter.collect();
    assert!(dropped.rows.is_empty() && dropped.removed.is_empty());
    stored.apply(dropped);
    assert!(stored.find("ip:203.0.113.99").is_none());
    assert!(stored.find("expired:ip").is_none());
    assert_eq!(t.meter.totals()[1].records, 1);

    // Off: no handles at all
    let disabled = UsageMeter::new(UsageSettings {
        enabled: false,
        ..Default::default()
    });
    assert!(disabled.find(&id("account:alice")).is_none());
    assert!(disabled.node().is_none());
    assert!(disabled.run_origin(1).is_none());
    assert!(disabled.collect().rows.is_empty());
}

#[test]
fn usage_meter_a_request_with_no_session_is_counted_against_its_address_and_its_host() {
    let t = TestMeter::new(UsageSettings::default());
    let addr = t.find("ip:203.0.113.7");
    let host = t.find("host:tokens");
    let account = t.find("account:tokens");
    assert!(!Arc::ptr_eq(&host, &account));
    let both = t.meter.together(Some(&addr), Some(&host)).unwrap();
    assert!(!Arc::ptr_eq(&both, &addr));
    assert!(both.combined());
    assert!(!addr.combined());
    assert_eq!(both.identity, id("ip:203.0.113.7"));
    // It is not one of the meter's records
    assert!(Arc::ptr_eq(&t.find("ip:203.0.113.7"), &addr));
    assert!(Arc::ptr_eq(
        &t.meter
            .find_cached(&id("ip:203.0.113.7"), Some(&both))
            .unwrap(),
        &addr
    ));
    // Nothing to combine: the record itself
    assert!(Arc::ptr_eq(
        &t.meter.together(Some(&addr), None).unwrap(),
        &addr
    ));
    assert!(Arc::ptr_eq(
        &t.meter.together(Some(&addr), Some(&addr)).unwrap(),
        &addr
    ));
    assert!(t.meter.together(None, Some(&addr)).is_none());

    both.add(UsageField::Requests, 3);
    both.add(UsageField::BytesIn, 70);
    addr.add(UsageField::Requests, 1);
    // Combined again, each record is still counted once
    let other = t.find("host:symbol");
    t.meter
        .together(Some(&both), Some(&other))
        .unwrap()
        .add(UsageField::Requests, 10);

    let mut stored = Stored::default();
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("ip:203.0.113.7").total.requests, 14);
    assert_eq!(stored.get("ip:203.0.113.7").total.bytesIn, 70);
    assert_eq!(stored.get("host:tokens").total.requests, 13);
    assert_eq!(stored.get("host:tokens").total.bytesIn, 70);
    assert_eq!(stored.get("host:symbol").total.requests, 10);
    // The account of the same name is another identity, and was not charged
    assert!(stored
        .find("account:tokens")
        .is_none_or(|row| row.total.requests == 0));
}

#[test]
fn usage_meter_recent_windows() {
    let t = TestMeter::new(UsageSettings {
        window_seconds: 100,
        ..Default::default()
    });
    t.set(1000);
    let alice = t.find("account:alice");
    let mut stored = Stored::default();

    alice.add(UsageField::Requests, 3);
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("account:alice").window, 10);
    assert_eq!(stored.get("account:alice").current.requests, 3);
    assert_eq!(stored.get("account:alice").previous.requests, 0);

    t.set(1050);
    alice.add(UsageField::Requests, 2);
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("account:alice").current.requests, 5);

    // The next window
    t.set(1100);
    alice.add(UsageField::Requests, 7);
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("account:alice").window, 11);
    assert_eq!(stored.get("account:alice").current.requests, 7);
    assert_eq!(stored.get("account:alice").previous.requests, 5);
    assert_eq!(stored.get("account:alice").total.requests, 12);

    // Two windows later the earlier use is no longer recent
    t.set(1300);
    alice.add(UsageField::Requests, 1);
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("account:alice").window, 13);
    assert_eq!(stored.get("account:alice").current.requests, 1);
    assert_eq!(stored.get("account:alice").previous.requests, 0);
    assert_eq!(stored.get("account:alice").total.requests, 13);
}

#[test]
fn usage_meter_small_visitors_are_dropped_first_heavier_ones_kept_longer() {
    let t = TestMeter::new(UsageSettings {
        retention: UsageRetention {
            base: 100,
            per_unit: 10,
            max: 1000,
        },
        ..Default::default()
    });
    let mut stored = Stored::default();
    let charge = |who: &str, requests: u64| t.find(who).add(UsageField::Requests, requests);
    charge("ip:203.0.113.1", 1); // kept 110 s
    charge("ip:203.0.113.2", 20); // kept 300 s
    charge("account:alice", 5000); // kept 1000 s (the cap)
    stored.apply(t.meter.collect());
    let all = stored.total();
    assert_eq!(all.requests, 5021);
    assert_eq!(stored.get("ip:203.0.113.1").keepUntil, t.now() + 110);
    assert_eq!(stored.get("ip:203.0.113.2").keepUntil, t.now() + 300);
    assert_eq!(stored.get("account:alice").keepUntil, t.now() + 1000);

    t.advance(109);
    stored.apply(t.meter.collect());
    assert!(stored.find("ip:203.0.113.1").is_some());
    t.advance(1);
    stored.apply(t.meter.collect());
    assert!(stored.find("ip:203.0.113.1").is_none());
    assert!(stored.find("ip:203.0.113.2").is_some());
    // Its counts are in the kind's `expired` row: the totals are unchanged
    assert_eq!(stored.get("expired:ip").total.requests, 1);
    assert_eq!(stored.get("expired:ip").keepUntil, 0);
    // ... as old use, not as recent use
    assert!(is_zero(&stored.get("expired:ip").current));
    assert_eq!(stored.total(), all);

    // Coming back resets the wait
    t.advance(150);
    charge("ip:203.0.113.2", 1);
    stored.apply(t.meter.collect());
    t.advance(250);
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("ip:203.0.113.2").total.requests, 21);
    t.advance(100);
    stored.apply(t.meter.collect());
    assert!(stored.find("ip:203.0.113.2").is_none());
    assert_eq!(stored.get("expired:ip").total.requests, 22);
    assert!(stored.find("account:alice").is_some());

    t.advance(1000);
    stored.apply(t.meter.collect());
    assert!(stored.find("account:alice").is_none());
    assert_eq!(stored.get("expired:account").total.requests, 5000);
    assert_eq!(stored.total().requests, 5022);

    // A dropped visitor who returns starts a new record
    charge("ip:203.0.113.1", 4);
    stored.apply(t.meter.collect());
    assert_eq!(stored.get("ip:203.0.113.1").total.requests, 4);
    assert_eq!(stored.get("ip:203.0.113.1").firstSeen, t.now());
    assert_eq!(stored.total().requests, 5026);
}

#[test]
fn usage_meter_the_table_is_bounded_and_eviction_keeps_totals_exact() {
    let t = TestMeter::new(UsageSettings {
        max_records: 16,
        ..Default::default()
    });
    let mut stored = Stored::default();
    let charged = std::cell::Cell::new(0u64);
    let charge = |who: &UsageIdentity, requests: u64| {
        let handle = t.meter.find(who).unwrap();
        handle.add(UsageField::Requests, requests);
        charged.set(charged.get() + requests);
        handle
    };
    let address = |n: u32| UsageIdentity::address(&v4(198, 51, (n >> 8) as u8, n as u8));

    // A heavy consumer, then a flood of one-request addresses
    let heavy = charge(&id("ip:203.0.113.7"), 100_000);
    charge(&id("account:alice"), 3);
    for n in 0..15 {
        charge(&address(n), 1);
    }
    // The kind is full: a newcomer is counted in the overflow record
    let over = charge(&address(1000), 1);
    assert_eq!(over.identity, id("overflow:ip"));
    assert_eq!(t.meter.totals()[1].kind, UsageKind::Ip);
    assert_eq!(t.meter.totals()[1].records, 16);
    // Other kinds are not affected by a full one
    assert_eq!(t.find("account:bob").identity, id("account:bob"));

    stored.apply(t.meter.collect());
    assert_eq!(stored.total().requests, charged.get());
    // The flush made room: an eighth of the kind, the soonest to expire
    assert_eq!(t.meter.totals()[1].records, 14);
    assert!(stored.find("ip:203.0.113.7").is_some());
    assert_eq!(stored.get("overflow:ip").total.requests, 3);
    assert!(Arc::ptr_eq(
        &heavy,
        &t.meter
            .find_cached(&id("ip:203.0.113.7"), Some(&heavy))
            .unwrap()
    ));

    // The flood continues for many flushes: never more than the bound, the
    // heavy consumer stays, and every request is still in the totals.
    for round in 0..50 {
        t.advance(10);
        for n in 0..40 {
            charge(&address(2000 + round * 40 + n), 1);
        }
        charge(&id("ip:203.0.113.7"), 10);
        stored.apply(t.meter.collect());
        let ips = stored
            .rows
            .keys()
            .filter(|identity| identity.kind == UsageKind::Ip)
            .count();
        assert!(ips <= 16);
        assert_eq!(stored.total().requests, charged.get());
    }
    assert_eq!(stored.get("ip:203.0.113.7").total.requests, 100_500);
    assert_eq!(stored.get("account:alice").total.requests, 3);
    assert_eq!(sum(&t.meter.rows()).requests, charged.get());
    let by_kind: u64 = t
        .meter
        .totals()
        .iter()
        .map(|kind| kind.total.requests)
        .sum();
    assert_eq!(by_kind, charged.get());
}

#[test]
fn usage_meter_counts_added_to_an_evicted_record_are_not_lost() {
    let t = TestMeter::new(UsageSettings {
        max_records: 8,
        ..Default::default()
    });
    let mut stored = Stored::default();
    // A connection keeps its handle
    let held = t.find("ip:198.51.100.1");
    held.add(UsageField::BytesIn, 10);
    stored.apply(t.meter.collect());
    t.advance(5);
    for n in 2..10 {
        t.meter
            .find(&UsageIdentity::address(&v4(198, 51, 100, n)))
            .unwrap()
            .add(UsageField::BytesIn, 1000);
    }
    stored.apply(t.meter.collect());
    assert!(held.detached());
    assert!(stored.find("ip:198.51.100.1").is_none());
    assert_eq!(stored.total().bytesIn, 10 + 7 * 1000 + 1000);

    held.add(UsageField::BytesIn, 5);
    assert_eq!(sum(&t.meter.rows()).bytesIn, 8015);
    stored.apply(t.meter.collect());
    assert_eq!(stored.total().bytesIn, 8015);
    // Whoever can look the identity up again gets a live record
    let again = t
        .meter
        .find_cached(&id("ip:198.51.100.1"), Some(&held))
        .unwrap();
    assert!(!Arc::ptr_eq(&again, &held));
    held.add(UsageField::BytesIn, 1);
    drop(held);
    stored.apply(t.meter.collect());
    stored.apply(t.meter.collect());
    assert_eq!(stored.total().bytesIn, 8016);
}

#[test]
fn usage_meter_run_origins() {
    let t = TestMeter::new(UsageSettings::default());
    let alice = t.find("account:alice");
    t.meter.set_run_origin(7, Some(&alice));
    assert!(Arc::ptr_eq(&t.meter.run_origin(7).unwrap(), &alice));
    assert!(Arc::ptr_eq(&t.meter.run_origin(7).unwrap(), &alice)); // a run may execute more than once
                                                                   // A run nobody remembers (posted before a restart)
    assert_eq!(t.meter.run_origin(8).unwrap().identity, id("local:unknown"));
    t.meter.clear_run_origin(7);
    assert_eq!(t.meter.run_origin(7).unwrap().identity, id("local:unknown"));
    assert_eq!(t.meter.node().unwrap().identity, id("local:node"));
    // (Not in the C++ case: no origin given changes nothing.)
    t.meter.set_run_origin(8, None);
    assert_eq!(t.meter.run_origin(8).unwrap().identity, id("local:unknown"));
}

#[test]
fn usage_meter_concurrent_charges() {
    let t = TestMeter::new(UsageSettings::default());
    let done = AtomicBool::new(false);
    let mut stored = Stored::default();
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4u64)
            .map(|n| {
                let meter = &t.meter;
                scope.spawn(move || {
                    for i in 0..20000u32 {
                        let who = UsageIdentity::address(&v4(10, 0, 0, (i % 8) as u8));
                        meter.find(&who).unwrap().add(UsageField::Requests, 1);
                        meter
                            .find(&id("account:alice"))
                            .unwrap()
                            .add(UsageField::BytesOut, n + 1);
                    }
                })
            })
            .collect();
        let flusher = scope.spawn(|| {
            let mut stored = Stored::default();
            while !done.load(Ordering::Relaxed) {
                stored.apply(t.meter.collect());
            }
            stored
        });
        for thread in threads {
            thread.join().unwrap();
        }
        done.store(true, Ordering::Relaxed);
        stored = flusher.join().unwrap();
    });
    stored.apply(t.meter.collect());
    assert_eq!(stored.total().requests, 80000);
    assert_eq!(stored.total().bytesOut, 20000 * (1 + 2 + 3 + 4));
}

#[test]
fn usage_meter_flush_restart_reload() {
    let scratch = Scratch::new("usage-reload");
    let path = scratch.join("db");
    let settings = UsageSettings {
        retention: UsageRetention {
            base: 100,
            per_unit: 10,
            max: 1000,
        },
        trusted_proxies: vec![IpPrefix::parse("10.0.0.0/8").unwrap()],
        ..Default::default()
    };
    let now = Arc::new(AtomicU64::new(5000));
    let meter_at = |now: &Arc<AtomicU64>| {
        let clock = now.clone();
        UsageMeter::with_clock(settings.clone(), move || clock.load(Ordering::Relaxed))
    };
    let stored_row = |shared: &SharedDatabase, text: &str| {
        shared
            .kv_get_subjective(&shared.create_writer(), UsageRow::DB, &usage_key(&id(text)))
            .unwrap()
    };
    let before;
    {
        let shared = SharedDatabase::open(
            &path,
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let writer = shared.create_writer();
        let meter = meter_at(&now);
        meter.load(&shared, &writer).unwrap();
        meter.publish_settings(&shared, &writer).unwrap();
        let config = shared
            .kv_get_subjective(
                &writer,
                UsageConfigRow::DB,
                &psio::to_key(&psibase::usage_config_key()),
            )
            .unwrap()
            .expect("the settings are published");
        let config: UsageConfigRow = psio::from_pssz(&config).unwrap();
        assert_eq!(config.retentionBase, 100);
        assert_eq!(config.maxRecords, 4096);
        assert_eq!(
            config.trustedProxies,
            vec![psio::pssz::RawString::from("10.0.0.0/8")]
        );

        meter
            .find(&id("account:alice"))
            .unwrap()
            .add(UsageField::Requests, 5);
        meter
            .find(&id("account:alice"))
            .unwrap()
            .add(UsageField::TrialNs, 123456789);
        meter
            .find(&id("ip:203.0.113.7"))
            .unwrap()
            .add(UsageField::BytesIn, 77);
        meter
            .find(&id("ip:203.0.113.8"))
            .unwrap()
            .add(UsageField::Requests, 1);
        for n in 0..300u32 {
            // more than one write batch
            meter
                .find(&UsageIdentity::address(&v4(10, 1, (n >> 8) as u8, n as u8)))
                .unwrap()
                .add(UsageField::Requests, 1);
        }
        let first = meter.flush(&shared, &writer).unwrap();
        assert_eq!(first.written, 303);
        assert_eq!(first.batches, 3);
        assert_eq!(first.remaining, 0);
        now.fetch_add(115, Ordering::Relaxed); // the one-request visitors expire (110 s); alice does not
        meter
            .find(&id("account:alice"))
            .unwrap()
            .add(UsageField::Requests, 1);
        meter.flush(&shared, &writer).unwrap();
        before = sum(&meter.rows());
        assert_eq!(before.requests, 307);

        // The stored row is what a reader gets
        let row: UsageRow =
            psio::from_pssz(&stored_row(&shared, "account:alice").unwrap()).unwrap();
        assert_eq!(row_identity(&row), Some(id("account:alice")));
        assert_eq!(row.total.requests, 6);
        assert_eq!(row.total.trialNs, 123456789);
        assert!(stored_row(&shared, "ip:203.0.113.8").is_none());
        // Something counted and never flushed is lost with the process: at
        // most one flush interval.
        meter
            .find(&id("account:alice"))
            .unwrap()
            .add(UsageField::Requests, 1000);
    }
    {
        let shared = SharedDatabase::open(
            &path,
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::ReadWrite,
        )
        .unwrap();
        let writer = shared.create_writer();
        let meter = meter_at(&now);
        meter.load(&shared, &writer).unwrap();
        assert_eq!(sum(&meter.rows()), before);
        let rows: BTreeMap<UsageIdentity, UsageRow> = meter
            .rows()
            .into_iter()
            .map(|row| (row_identity(&row).unwrap(), row))
            .collect();
        assert_eq!(rows.len(), 2); // alice and expired:ip
        assert_eq!(rows[&id("account:alice")].total.requests, 6);
        assert_eq!(rows[&id("account:alice")].firstSeen, 5000);
        assert_eq!(rows[&id("account:alice")].lastSeen, 5115);
        assert_eq!(rows[&id("expired:ip")].total.requests, 301);
        assert_eq!(rows[&id("expired:ip")].total.bytesIn, 77);

        // Counting continues on the loaded record, and nothing is rewritten
        // until something changes.
        assert!(meter.collect().rows.is_empty());
        meter
            .find(&id("account:alice"))
            .unwrap()
            .add(UsageField::Requests, 4);
        // The two halves, a batch at a time
        assert_eq!(meter.prepare_flush().0, 1);
        assert_eq!(meter.prepare_flush(), (1, None));
        assert_eq!(
            meter
                .write_flush(&shared, &writer, UsageMeter::BATCH_ROWS)
                .unwrap()
                .remaining,
            0
        );
        let row: UsageRow =
            psio::from_pssz(&stored_row(&shared, "account:alice").unwrap()).unwrap();
        assert_eq!(row.total.requests, 10);

        // A row that is not a valid record is removed at load, not trusted
        let key = usage_key(&UsageIdentity {
            kind: UsageKind::Ip,
            id: "not-an-address".into(),
        });
        shared
            .kv_put_subjective(&writer, UsageRow::DB, &key, b"junk")
            .unwrap();
        let again = meter_at(&now);
        again.load(&shared, &writer).unwrap();
        assert!(shared
            .kv_get_subjective(&writer, UsageRow::DB, &key)
            .unwrap()
            .is_none());
        assert_eq!(sum(&again.rows()).requests, before.requests + 4);
    }
}

#[test]
fn usage_connection_the_identity_is_resolved_once_and_follows_the_forwarding_headers() {
    let t = TestMeter::new(UsageSettings::default());
    let lookups = std::cell::Cell::new(0);
    let loopback = || {
        lookups.set(lookups.get() + 1);
        Some(tcp("127.0.0.1"))
    };
    let who = |record: Option<&psinode_native::usage_meter::UsageHandle>| {
        record.unwrap().identity.to_string()
    };
    let mut proxied = UsageConnection::default();
    assert!(proxied.trusted(&t.meter, loopback));
    assert_eq!(who(proxied.record(&t.meter, &[])), "local:loopback");
    let one: [(&str, &[u8]); 1] = [("X-Forwarded-For", b"198.51.100.7")];
    let first = proxied.record(&t.meter, &one).unwrap().clone();
    assert_eq!(first.identity, id("ip:198.51.100.7"));
    // The same headers again: the same record, the peer is not asked again
    for _ in 0..3 {
        assert!(proxied.trusted(&t.meter, loopback));
        assert!(Arc::ptr_eq(proxied.record(&t.meter, &one).unwrap(), &first));
    }
    assert_eq!(lookups.get(), 1);
    // Another client through the same proxy connection
    let other: [(&str, &[u8]); 1] = [("X-Forwarded-For", b"198.51.100.8")];
    assert_eq!(who(proxied.record(&t.meter, &other)), "ip:198.51.100.8");
    assert!(Arc::ptr_eq(proxied.record(&t.meter, &one).unwrap(), &first));
    let two: [(&str, &[u8]); 2] = [
        ("Forwarded", b"for=203.0.113.9"),
        ("X-Forwarded-For", b"198.51.100.7"),
    ];
    assert_eq!(who(proxied.record(&t.meter, &two)), "ip:198.51.100.7");
    // No headers: the proxy itself again
    assert_eq!(who(proxied.record(&t.meter, &[])), "local:loopback");

    // A direct client: its headers are never asked for
    let mut direct = UsageConnection::default();
    assert!(!direct.trusted(&t.meter, || Some(tcp("203.0.113.7"))));
    let mine = direct.record(&t.meter, &[]).unwrap().clone();
    assert_eq!(mine.identity, id("ip:203.0.113.7"));
    assert!(Arc::ptr_eq(direct.record(&t.meter, &[]).unwrap(), &mine));

    // A kept record that was dropped is looked up again
    mine.add(UsageField::Requests, 1);
    t.meter.collect();
    t.advance(100 * 24 * 3600);
    t.meter.collect();
    assert!(mine.detached());
    let again = direct.record(&t.meter, &[]).unwrap().clone();
    assert!(!Arc::ptr_eq(&again, &mine));
    assert_eq!(again.identity, id("ip:203.0.113.7"));

    // Off: nothing
    let disabled = UsageMeter::new(UsageSettings {
        enabled: false,
        ..Default::default()
    });
    let mut none = UsageConnection::default();
    none.trusted(&disabled, loopback);
    assert!(none.record(&disabled, &one).is_none());
}
