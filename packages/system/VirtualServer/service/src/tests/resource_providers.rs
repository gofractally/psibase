use psibase::{account, services::producers, tester::PRODUCER_ACCOUNT, Claim, Producer, Push};
use serde::Deserialize;

use crate::Wrapper;

use super::helpers::assert_error;
use super::query;

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
struct ResourceProviderNode {
    provider: String,
    app: String,
    accepted: Vec<String>,
    endpoint: Option<String>,
    activeInfraProvider: bool,
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
struct ResourceProvidersConnection {
    edges: Vec<ResourceProviderEdge>,
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
struct ResourceProviderEdge {
    node: ResourceProviderNode,
}

fn resource_providers(chain: &psibase::Chain) -> Result<Vec<ResourceProviderNode>, psibase::Error> {
    let conn: ResourceProvidersConnection = query::query(
        chain,
        Wrapper::SERVICE,
        "resourceProviders",
        r#"query {
            resourceProviders {
                edges {
                    node {
                        provider
                        app
                        accepted
                        endpoint
                        activeInfraProvider
                    }
                }
            }
        }"#,
    )?;
    Ok(conn.edges.into_iter().map(|e| e.node).collect())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn register_and_query_resource_provider(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let producers = producers::SERVICE;
    let auth = Claim::default();

    producers::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .regCandidate("https://prod.example.com".into(), auth.clone(), vec![])
        .get()?;

    let portal = account!("x-portal");
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .reg_res_provider(portal, vec!["USD".into(), "EUR".into()])
        .get()?;

    let providers = resource_providers(&chain)?;
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].provider, PRODUCER_ACCOUNT.to_string());
    assert_eq!(providers[0].app, "x-portal");
    assert_eq!(providers[0].accepted, vec!["usd", "eur"]);
    assert_eq!(
        providers[0].endpoint.as_deref(),
        Some("https://x-portal.prod.example.com")
    );
    assert!(providers[0].activeInfraProvider);

    // Update (upsert)
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .reg_res_provider(portal, vec!["GBP".into()])
        .get()?;
    let providers = resource_providers(&chain)?;
    assert_eq!(providers[0].accepted, vec!["gbp"]);

    // Unregister
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .unreg_res_provider()
        .get()?;
    assert!(resource_providers(&chain)?.is_empty());

    // Currency codes are free-form but capped at 6 characters
    assert_error(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .reg_res_provider(portal, vec!["TOOLONG".into()]),
        "currency name invalid",
    );

    // Non-producer cannot register
    let alice = account!("alice");
    chain.new_account(alice)?;
    producers::Wrapper::push_from(&chain, alice)
        .regCandidate("https://alice.example.com".into(), auth, vec![])
        .get()?;
    assert_error(
        Wrapper::push_from(&chain, alice).reg_res_provider(portal, vec!["USD".into()]),
        "only active producers",
    );

    // Inactive producer remains in the query with activeInfraProvider=false
    chain.new_account(account!("prod2"))?;
    producers::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .regCandidate("https://prod.example.com".into(), Claim::default(), vec![])
        .get()?;
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .reg_res_provider(portal, vec!["USD".into()])
        .get()?;
    assert_eq!(resource_providers(&chain)?.len(), 1);

    producers::Wrapper::push_from(&chain, producers)
        .setProducers(vec![Producer {
            name: account!("prod2"),
            auth: Claim::default(),
            finality: None,
        }])
        .get()?;
    // Consensus updates land on `current` after several blocks (see Producers tests).
    chain.start_block();
    chain.start_block();
    chain.start_block();

    let active = producers::Wrapper::push(&chain).getProducers().get()?;
    assert!(
        !active.contains(&PRODUCER_ACCOUNT),
        "expected producer rotation; still active: {active:?}"
    );

    let providers = resource_providers(&chain)?;
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].provider, PRODUCER_ACCOUNT.to_string());
    assert!(
        !providers[0].activeInfraProvider,
        "inactive producers must report activeInfraProvider=false"
    );
    assert_eq!(
        providers[0].endpoint.as_deref(),
        Some("https://x-portal.prod.example.com")
    );

    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .unreg_res_provider()
        .get()?;

    Ok(())
}
