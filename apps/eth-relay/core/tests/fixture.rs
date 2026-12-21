//! The checked-in test evidence is what its generator writes now.
#[allow(dead_code)]
#[path = "../examples/make_fixture.rs"]
mod make_fixture;

/// `fixtures/relay-fixture.json` is, byte for byte, what `make_fixture`
/// makes of the bridge's test chain as it is checked in. When this fails,
/// one of the two files was changed without the other:
/// `apps/eth-bridge/build.sh fixtures` makes both again.
#[test]
fn the_checked_in_relay_fixture_is_what_make_fixture_writes() {
    let read = |path: &str| std::fs::read_to_string(path).unwrap();
    let evm = serde_json::from_str(&read(make_fixture::VAULT_FIXTURE)).unwrap();
    let made = make_fixture::build(evm);
    // Not assert_eq: the file is 450 kB.
    assert!(
        made == read(make_fixture::RELAY_FIXTURE),
        "core/fixtures/relay-fixture.json is not what make_fixture writes now"
    );
}
