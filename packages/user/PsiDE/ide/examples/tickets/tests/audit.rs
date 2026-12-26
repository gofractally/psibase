//! The same prepared queries run against the plugin and the chain for
//! each party. The runner delivers only this account's UI events.
use super::*;
use client_state_audit::{Scenario, Step, Subsets};
use tickets_client_plugin::{pass::Presentation, picture};
use tickets_core::Scan;

fn queries(_: AccountNumber) -> Vec<Subsets> {
    vec![Subsets{
        full:"{ desk {
            events { id organizer title venue zone starts ends sale capacity issued revision prices { token amount } }
            tickets { id event serial owner offered revision key context used }
            listings { id event seller revision prices { token amount } }
            ushers { event account }
            stats { event admitted }
        } }".into(),
        subsets:vec![
            "{ desk { events { id issued } listings { id revision } } }".into(),
            "{ desk { tickets { id offered key used } } }".into(),
            "{ desk { stats { event admitted } ushers { account } } }".into()
        ],
    }]
}

fn step<'a>(name: &'a str, run: impl Fn(&Chain) + 'a) -> Step<'a> {
    Step {
        name,
        run: Box::new(run),
        may_fetch: None,
    }
}

#[psibase::test_case(packages("Tokens", "Nft", "Tickets"))]
fn ticket_picture(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = funded(&chain)?;
    let event = make(&chain, token, 2)?;
    chain.start_block();
    let scenario = Scenario {
        package: "Tickets",
        service: TICKETS,
        plugin: tickets_client_plugin::__dispatcher,
        reload: picture::as_new,
        read: "pql",
        accounts: &[HOST, BUYER, SECOND, DOOR],
        outsider: OTHER,
        queries,
        steps: vec![
            step("appoint an usher", |c| {
                Wrapper::push_from(c, HOST)
                    .assign(event, DOOR, true)
                    .get()
                    .unwrap();
            }),
            step("buy and bind", |c| {
                send(c, buy(BUYER, event, NFT, token, 1, false, 100), None)
                    .ok()
                    .unwrap();
            }),
            step("offer to a friend", |c| {
                nft::Wrapper::push_from(c, BUYER)
                    .credit(NFT, SECOND, Memo::default())
                    .get()
                    .unwrap();
            }),
            step("withdraw the offer", |c| {
                nft::Wrapper::push_from(c, BUYER)
                    .uncredit(NFT, Memo::default())
                    .get()
                    .unwrap();
            }),
            step("offer for resale", |c| {
                nft::Wrapper::push_from(c, BUYER)
                    .credit(NFT, TICKETS, Memo::default())
                    .get()
                    .unwrap();
                Wrapper::push_from(c, BUYER)
                    .list(NFT, vec![Price { token, amount: 173 }])
                    .get()
                    .unwrap();
            }),
            step("buy the resale", |c| {
                send(
                    c,
                    buy(SECOND, event, NFT, token, ticket(c).revision, true, 173),
                    None,
                )
                .ok()
                .unwrap();
            }),
            step("scan the code", |c| {
                let t = ticket(c);
                let issued = now(c);
                let (claim, proof) = evidence(&t, issued);
                let code = [&NFT.to_le_bytes()[..], &issued.to_le_bytes(), &proof[33..]].concat();
                let scanned = Presentation::decode(&code)
                    .unwrap()
                    .evidence(
                        event,
                        &Scan {
                            event,
                            id: NFT,
                            key: t.key,
                            context: t.context,
                            revision: t.revision,
                            used: t.used,
                            eligible: true,
                        },
                    )
                    .unwrap();
                assert_eq!(scanned.claim, claim.rawData);
                assert_eq!(scanned.proof, proof);
                send(
                    c,
                    vec![Wrapper::pack_from(DOOR).consume(event, NFT, issued, 33)],
                    Some((claim, scanned.proof)),
                )
                .ok()
                .unwrap();
            }),
            step("revoke the usher", |c| {
                Wrapper::push_from(c, HOST)
                    .assign(event, DOOR, false)
                    .get()
                    .unwrap();
            }),
        ],
        event_about: |_, _| vec![],
        event_is_pssz: |index, data| {
            Some(TicketsUi::decode(1u64.checked_shl(index.into())?, data).is_some())
        },
        // A cap for these scripted operations with their fixed fixture values.
        budget: Some(client_state_audit::Budget {
            events_per_step: 8,
            bytes_per_step: 2048,
        }),
        faults: Default::default(),
    };
    let report = client_state_audit::run(&chain, &scenario);
    report.print();
    report.write();
    assert_eq!(report.failed().len(), 0);
    Ok(())
}

/// A client plugin does not link the chain service. Check its argument
/// layouts against the generated service action wrappers.
#[test]
fn action_payloads_match_the_service() {
    use psio::to_pssz;
    let app = Wrapper::pack_from(BUYER);
    let title = String::from("Title");
    let venue = String::from("Venue");
    let zone = String::from("UTC");
    let brochure = String::from("# Details");
    let prices = vec![Price {
        token: 3,
        amount: 100,
    }];
    assert_eq!(
        app.create(
            title.clone(),
            venue.clone(),
            zone.clone(),
            54,
            77,
            2,
            5,
            prices.clone(),
            brochure.clone()
        )
        .rawData,
        to_pssz(&(
            title,
            venue,
            zone,
            54u32,
            77u32,
            2u32,
            5u32,
            prices.clone(),
            brochure
        ))
    );
    assert_eq!(app.open(3).rawData, to_pssz(&(3u32,)));
    assert_eq!(
        app.buy(1, NFT, 2, true, 3, 100).rawData,
        to_pssz(&(1u64, NFT, 2u64, true, 3u32, 100u64))
    );
    assert_eq!(
        app.list(NFT, prices.clone()).rawData,
        to_pssz(&(NFT, prices))
    );
    assert_eq!(
        app.assign(1, DOOR, true).rawData,
        to_pssz(&(1u64, DOOR, true))
    );
    assert_eq!(
        app.bind(NFT, 0, hash()).rawData,
        to_pssz(&(NFT, 0u64, hash()))
    );
    assert_eq!(
        app.consume(1, NFT, 54, 8).rawData,
        to_pssz(&(1u64, NFT, 54u32, 8u64))
    );
}
