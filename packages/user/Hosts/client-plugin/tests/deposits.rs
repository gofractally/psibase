//! The deposit actions: the arguments the plugin packs are the ones the
//! service unpacks, only the Hosts app's own page may ask, and nothing
//! that is not a name, an amount or a digest goes in.

use hosts_client_plugin::__dispatcher as plugin;
use hosts_client_plugin::{
    cap_action, cap_query, claim_action, host_action, my_hosts_action, read_cap, review_action,
};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{method, MethodNumber};

#[test]
fn the_plugin_packs_what_the_service_unpacks() {
    let account = |name: &str| name.parse::<AccountNumber>().unwrap();
    let notice: hosts::action_structs::giveNotice =
        psio::from_pssz(&host_action("hostb").unwrap()).unwrap();
    assert_eq!(notice.host, account("hostb"));
    let digest = [7u8; 32];
    let claim: hosts::action_structs::claim =
        psio::from_pssz(&claim_action("alice", "ipfs", 202612, "25000", &digest).unwrap()).unwrap();
    assert_eq!(
        (
            claim.account,
            claim.app,
            claim.period,
            claim.amount,
            claim.statement
        ),
        (
            account("alice"),
            account("ipfs"),
            202612,
            25000,
            digest.into()
        )
    );
    assert_eq!(
        psio::to_pssz(&hosts::action_structs::setNotice { seconds: 600 }),
        psio::to_pssz(&(600u32,))
    );
    for (who, app, period, amount, statement) in [
        ("Alice", "ipfs", 202612, "1", &digest[..]),
        ("alice", "", 202612, "1", &digest[..]),
        ("alice", "ipfs", 202613, "1", &digest[..]),
        ("alice", "ipfs", 202612, "0", &digest[..]),
        ("alice", "ipfs", 202612, "-5", &digest[..]),
        ("alice", "ipfs", 202612, "1", &digest[..31]),
    ] {
        assert!(
            claim_action(who, app, period, amount, statement).is_err(),
            "{who} {app} {period} {amount}"
        );
    }
    assert!(host_action("not a name").is_err());
    // The cap: digits, nothing or more; the service unpacks what is packed.
    let cap: hosts::action_structs::setCap =
        psio::from_pssz(&cap_action("hostb", "12500").unwrap()).unwrap();
    assert_eq!((cap.host, cap.cap), (account("hostb"), 12_500));
    assert_eq!(
        psio::from_pssz::<hosts::action_structs::setCap>(&cap_action("hostb", "0").unwrap())
            .unwrap()
            .cap,
        0
    );
    for (host, cap) in [
        ("Host B", "1"),
        ("hostb", ""),
        ("hostb", "-1"),
        ("hostb", "1.5"),
        ("hostb", "99999999999999999999999"),
        ("hostb", "1e3"),
    ] {
        assert!(cap_action(host, cap).is_err(), "{host} {cap}");
    }
    // Reading it: only names go into the query, and an answer about somebody else is an error.
    assert!(cap_query("alice", "hostb")
        .unwrap()
        .contains(r#"deposit(account: "alice", host: "hostb")"#));
    assert!(cap_query("alice", "a\"b").is_err() && cap_query("", "hostb").is_err());
    let answer = r#"{"data":{"deposit":{"account":"alice","host":"hostb","cap":"5000","capLower":"2000","capLowerFrom":202701,"month":202612,"drawnThisMonth":"300"}}}"#;
    let read = read_cap("alice", "hostb", answer).unwrap();
    assert_eq!(
        (
            read.cap.as_str(),
            read.lower.as_str(),
            read.lower_from,
            read.month,
            read.drawn.as_str()
        ),
        ("5000", "2000", 202701, 202612, "300")
    );
    assert!(
        read_cap("alice", "hosta", answer).is_err() && read_cap("bob", "hostb", answer).is_err()
    );
    assert!(read_cap("alice", "hostb", &answer.replace("\"5000\"", "\"lots\"")).is_err());
    // The account's own list and its review.
    let list: hosts::action_structs::setMyHosts =
        psio::from_pssz(&my_hosts_action(&["hostb".to_string(), "hosta".to_string()]).unwrap())
            .unwrap();
    assert_eq!(list.hosts, vec![account("hostb"), account("hosta")]);
    assert!(my_hosts_action(&["hosta".to_string(), "hosta".to_string()]).is_err());
    assert!(my_hosts_action(&(0..6).map(|i| format!("host{i}")).collect::<Vec<_>>()).is_err());
    let review: hosts::action_structs::review =
        psio::from_pssz(&review_action("hostb", 4, "steady").unwrap()).unwrap();
    assert_eq!(
        (review.host, review.stars, review.text.as_str()),
        (account("hostb"), 4, "steady")
    );
    assert!(review_action("hostb", 0, "").is_err() && review_action("hostb", 6, "").is_err());
}

/// Delivers a call and serves the host's part: a submitted transaction is
/// recorded and answered. An entry of `submitted` is an action by its
/// method's number, or (with no method) a query the chain was asked.
fn call(
    from: &str,
    origin: &str,
    request: u64,
    method: &str,
    body: Vec<u8>,
    submitted: &mut Vec<(Option<MethodNumber>, Vec<u8>)>,
) -> Result<Vec<u8>, String> {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(String::from_utf8_lossy(&envelope.body).to_string())
                };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "submit") => {
                    let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                    submitted.extend(
                        a.actions
                            .iter()
                            .map(|action| (Some(action.method), action.data.clone())),
                    );
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&psibase_client_plugin::host::Applied {
                            id: Some(TX1),
                            ..Default::default()
                        }),
                    );
                }
                (HOST, "subscribe") => {}
                // (The chain's answer to the cap query: recorded as asked, so that a test sees whether the
                // chain was asked at all.)
                (HOST, "query") => {
                    let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                    submitted.push((None, a.request.body.clone()));
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&CAP_ANSWER.as_bytes().to_vec()),
                    );
                }
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

/// The id the host states of every transaction it applies here.
const TX1: [u8; 32] = [0x71; 32];

const CAP_ANSWER: &str = r#"{"data":{"deposit":{"account":"alice","host":"hostb","cap":"700","capLower":"0","capLowerFrom":0,"month":202612,"drawnThisMonth":"250"}}}"#;

/// THE PERSON'S CAP AND WHAT A HOST DREW ARE TOLD TO THE HOSTS APP'S OWN PAGE, and to no other caller (S2 of
/// the landing review: any app's plugin could ask, signed in). A gate that lets any signed-in caller through,
/// or one that asks the chain before it looks who asks, fails here. NO CALLER PASSES BY ITS NAME: the plugin of
/// `home` (the dock) is any other app here, as is a page of the dock's and the app of the name the landing page
/// had before (`www`). A gate that lets the plugin of the account named `home` through fails here.
#[test]
fn the_cap_is_told_to_the_own_page_only() {
    broker::reset();
    broker::login(
        plugin,
        "alice",
        "hosts",
        "0707070707070707070707070707070707070707070707070707070707070707",
    );
    let mut asked = Vec::new();
    let host = psio::to_pssz(&("hostb".to_string(),));
    for (from, origin) in [
        ("ipfs/view", "ipfs"),
        ("ipfs", "ipfs"),
        ("ipfs", "hosts"),
        ("chat", "home"),
        ("www", "www"),
        ("home/view", "home"),
        ("home", "home"),
        ("home", "hosts"),
        ("hosts", "hosts"),
    ] {
        let said = call(from, origin, 5, "my_cap", host.clone(), &mut asked);
        assert!(
            matches!(&said, Err(words) if words.contains("own page only")),
            "{from} from {origin} was not refused: {said:?}"
        );
    }
    assert!(asked.is_empty(), "and the chain was not asked for them");
    let cap: hosts_client_api::Cap = psio::from_pssz(
        &call("hosts/view", "hosts", 6, "my_cap", host.clone(), &mut asked).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (cap.cap.as_str(), cap.drawn.as_str(), cap.month),
        ("700", "250", 202612)
    );
    assert_eq!(asked.len(), 1);
}

#[test]
fn only_the_hosts_apps_own_page_changes_a_deposit() {
    broker::reset();
    broker::login(
        plugin,
        "alice",
        "hosts",
        "0707070707070707070707070707070707070707070707070707070707070707",
    );
    let mut submitted = Vec::new();
    let host = psio::to_pssz(&("hostb".to_string(),));
    for (from, origin) in [
        ("ipfs/view", "ipfs"),
        ("ipfs", "ipfs"),
        ("ipfs", "hosts"),
        ("hosts", "hosts"),
    ] {
        assert!(call(
            from,
            origin,
            5,
            "set_cap",
            psio::to_pssz(&("hostb".to_string(), "100".to_string())),
            &mut submitted
        )
        .unwrap_err()
        .contains("own page only"));
        for method in ["give_notice", "cancel_notice", "take_back"] {
            assert!(
                call(from, origin, 5, method, host.clone(), &mut submitted)
                    .unwrap_err()
                    .contains("own page only"),
                "{method} by {from} from {origin}"
            );
        }
        assert!(call(
            from,
            origin,
            5,
            "set_notice",
            psio::to_pssz(&(0u32,)),
            &mut submitted
        )
        .is_err());
        assert!(call(
            from,
            origin,
            5,
            "claim",
            psio::to_pssz(&(
                "alice".to_string(),
                "ipfs".to_string(),
                202612u32,
                "1".to_string(),
                vec![7u8; 32]
            )),
            &mut submitted
        )
        .is_err());
        assert!(call(
            from,
            origin,
            5,
            "set_my_hosts",
            psio::to_pssz(&(vec!["hostb".to_string()],)),
            &mut submitted
        )
        .is_err());
        assert!(call(
            from,
            origin,
            5,
            "post_review",
            psio::to_pssz(&("hostb".to_string(), 5u8, "good".to_string())),
            &mut submitted
        )
        .is_err());
    }
    assert!(
        submitted.is_empty(),
        "nothing was submitted for anybody else"
    );
    // Its own page: one action each, as the service names them.
    let id: String = psio::from_pssz(
        &call(
            "hosts/view",
            "hosts",
            6,
            "give_notice",
            host.clone(),
            &mut submitted,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(id, "71".repeat(32));
    call(
        "hosts/view",
        "hosts",
        7,
        "take_back",
        host.clone(),
        &mut submitted,
    )
    .unwrap();
    call(
        "hosts/view",
        "hosts",
        8,
        "claim",
        psio::to_pssz(&(
            "alice".to_string(),
            "ipfs".to_string(),
            202612u32,
            "25000".to_string(),
            vec![7u8; 32],
        )),
        &mut submitted,
    )
    .unwrap();
    assert!(call(
        "hosts/view",
        "hosts",
        9,
        "set_notice",
        psio::to_pssz(&(91u32 * 86_400,)),
        &mut submitted
    )
    .is_err());
    call(
        "hosts/view",
        "hosts",
        10,
        "set_my_hosts",
        psio::to_pssz(&(vec!["hostb".to_string()],)),
        &mut submitted,
    )
    .unwrap();
    // What is gone is not a call: there is nothing to show or hide of a published list.
    for (method, body) in [
        ("show_hosts", psio::to_pssz(&(vec!["hostb".to_string()],))),
        ("hide_inbox", psio::to_pssz(&(true,))),
        ("set_inbox", psio::to_pssz(&("hostb".to_string(),))),
        ("inbox_of", psio::to_pssz(&("alice".to_string(),))),
    ] {
        assert!(
            call("hosts/view", "hosts", 13, method, body, &mut submitted).is_err(),
            "{method}"
        );
    }
    call(
        "hosts/view",
        "hosts",
        11,
        "post_review",
        psio::to_pssz(&("hostb".to_string(), 5u8, "good".to_string())),
        &mut submitted,
    )
    .unwrap();
    call(
        "hosts/view",
        "hosts",
        12,
        "remove_review",
        host.clone(),
        &mut submitted,
    )
    .unwrap();
    assert_eq!(
        submitted
            .iter()
            .map(|(method, _)| *method)
            .collect::<Vec<_>>(),
        [
            method!("giveNotice"),
            method!("takeBack"),
            method!("claim"),
            method!("setMyHosts"),
            method!("review"),
            method!("removeReview")
        ]
        .map(Some)
    );
    assert_eq!(submitted[0].1, host_action("hostb").unwrap());
}
