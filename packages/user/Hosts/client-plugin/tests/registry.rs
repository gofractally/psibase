//! How the plugin writes its queries and reads the registry's answers:
//! nothing that is not a name goes into a query's text, and an answer that
//! is not about what was asked is an error.

use hosts_client_plugin::{claimants_query, host_query, is_domain, read_accounts, read_host};
use psibase_names::MAX_ACCOUNT_NAME_LENGTH;

const ROW: &str = r#"{"data":{"host":{"account":"hosta","name":"Host A","pitch":"p","props":["a","b"],"about":"t","services":["files","relay"],"countries":["US"],"domains":["psinet.example"],"hostKey":"03657ea61ff28bbaf0d4651cb9b6e7d6d4c4274ac73d1bdc133bb9a708841ae4fc","storagePrice":"8000","netPrice":"200","cpuPrice":"4","creditLimit":"20000","since":1795342530,"rating":{"reviews":3,"tenths":43,"bars":[2,0,1,0,0]},"primary":7,"listed":9,"producer":false}}}"#;

#[test]
fn a_host_is_read_as_the_registry_wrote_it() {
    let host = read_host("hosta", ROW).unwrap().unwrap();
    assert_eq!(
        (
            host.name.as_str(),
            host.key.len(),
            host.domains.clone(),
            host.storage_price.as_str()
        ),
        ("Host A", 33, vec!["psinet.example".to_string()], "8000")
    );
    assert_eq!(
        (
            host.reviews,
            host.tenths,
            host.bars.clone(),
            host.primary,
            host.listed,
            host.producer
        ),
        (3, 43, vec![2, 0, 1, 0, 0], 7, 9, false)
    );
    // Not a host: an ordinary answer.
    assert_eq!(
        read_host("nobody", r#"{"data":{"host":null}}"#).unwrap(),
        None
    );
    // A row about another account than the one asked: refused.
    assert!(read_host("hostb", ROW).is_err());
    // A key that is not a key: refused, not passed on. No key at all: empty.
    assert!(read_host("hosta", &ROW.replace("03657ea6", "03")).is_err());
    let unkeyed = ROW.replace(
        "03657ea61ff28bbaf0d4651cb9b6e7d6d4c4274ac73d1bdc133bb9a708841ae4fc",
        "",
    );
    assert!(read_host("hosta", &unkeyed)
        .unwrap()
        .unwrap()
        .key
        .is_empty());
    assert!(read_host("hosta", r#"{"errors":[{"message":"no"}]}"#).is_err());
}

#[test]
fn only_names_go_into_a_query() {
    assert!(host_query("hosta")
        .unwrap()
        .contains("host(account: \"hosta\")"));
    // A name is as long as the rule for names says and no longer: the
    // longest goes into a query, one character more does not.
    let longest = "a".repeat(MAX_ACCOUNT_NAME_LENGTH as usize);
    let too_long = format!("{longest}a");
    assert!(host_query(&longest)
        .unwrap()
        .contains(&format!("host(account: \"{longest}\")")));
    for bad in [
        "",
        "Host",
        "a\"b",
        "a b",
        "a.b",
        "a\\",
        "waytoolongaccountname-xyz",
        &too_long,
    ] {
        assert!(host_query(bad).is_err(), "{bad:?}");
    }
    assert!(claimants_query("psinet.example")
        .unwrap()
        .contains("claimants(domain: \"psinet.example\")"));
    for bad in [
        "",
        "localhost",
        "a..b",
        "A.example",
        "a.example.",
        "a.example:8080",
        "a\".example",
        "-a.example",
        "a b.example",
        "x/.example",
    ] {
        assert!(!is_domain(bad) && claimants_query(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_list_of_accounts_holds_only_accounts() {
    assert_eq!(
        read_accounts("claimants", r#"{"data":{"claimants":["hosta","hostb"]}}"#).unwrap(),
        vec!["hosta", "hostb"]
    );
    assert!(read_accounts("claimants", r#"{"data":{"claimants":["host a"]}}"#).is_err());
    assert!(read_accounts("claimants", r#"{"data":{}}"#).is_err());
}
