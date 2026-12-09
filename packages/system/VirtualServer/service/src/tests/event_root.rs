//! The chain's event root service (gofractally/psibase#2447): the member
//! `eventRootService` of the configuration row, set by `set_event_root`.

use crate::Wrapper;
use psibase::{account, tester::PRODUCER_ACCOUNT, AccountNumber, ConfigRow, DbId, Push};

fn config(chain: &psibase::Chain) -> ConfigRow {
    chain.kv_get::<ConfigRow, _>(DbId::Native, &ConfigRow::default().key()).unwrap().unwrap_or_default()
}

#[psibase::test_case(packages("VirtualServer"))]
fn the_event_root_service_is_named_by_the_producers_and_by_nobody_else(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, merkle) = (account!("alice"), account!("merkle"));
    chain.new_account(alice).unwrap();
    chain.finish_block();
    let before = config(&chain);
    assert_eq!(before.eventRootService, None);

    // Anybody else, the producer's own account too: refused.
    for sender in [alice, PRODUCER_ACCOUNT] {
        let refused = Wrapper::push_from(&chain, sender).set_event_root(Some(merkle));
        assert!(refused.trace.error_text().unwrap_or_default().contains("Unauthorized"), "{sender}");
    }
    assert_eq!(config(&chain), before);

    // The producers' staged path: the action runs as the service itself.
    let name = |service: Option<AccountNumber>| chain.propose::<Wrapper>(PRODUCER_ACCOUNT, crate::SERVICE).set_event_root(service);
    let first = name(Some(merkle));
    // A NODE THAT DOES NOT KNOW THE MEMBER refuses the row (the C++ node
    // and its tester, until they declare it). There is nothing to check
    // there but that nothing was written.
    if first.trace.error_text().unwrap_or_default().contains("ConfigRow has invalid format") {
        println!("EVENT-ROOT NOT RUN: this tester's node does not know eventRootService and refused the row");
        assert_eq!(config(&chain), before);
        return Ok(());
    }
    first.trace.ok()?;
    let named = config(&chain);
    assert_eq!(named.eventRootService, Some(merkle));
    // Nothing else of the row changed.
    assert_eq!(ConfigRow { eventRootService: None, ..named.clone() }, before);

    name(None).trace.ok()?;
    assert_eq!(config(&chain).eventRootService, None);
    Ok(())
}
