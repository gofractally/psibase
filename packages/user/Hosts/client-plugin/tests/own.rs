//! The account's own list and review: the arguments the plugin packs are
//! the ones the service unpacks, and only the Hosts app's own page may ask.

use hosts_client_plugin::__dispatcher as plugin;
use hosts_client_plugin::{host_action, my_hosts_action, review_action};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};

#[test]
fn the_plugin_packs_what_the_service_unpacks() {
    let account = |name: &str| name.parse::<AccountNumber>().unwrap();
    let removed: hosts::action_structs::removeReview = psio::from_pssz(&host_action("hostb").unwrap()).unwrap();
    assert_eq!(removed.host, account("hostb"));
    assert!(host_action("not a name").is_err());
    // The account's own list and its review.
    let list: hosts::action_structs::setMyHosts = psio::from_pssz(&my_hosts_action(&["hostb".to_string(), "hosta".to_string()]).unwrap()).unwrap();
    assert_eq!(list.hosts, vec![account("hostb"), account("hosta")]);
    assert!(my_hosts_action(&["hosta".to_string(), "hosta".to_string()]).is_err());
    assert!(my_hosts_action(&(0..6).map(|i| format!("host{i}")).collect::<Vec<_>>()).is_err());
    let review: hosts::action_structs::review = psio::from_pssz(&review_action("hostb", 4, "steady").unwrap()).unwrap();
    assert_eq!((review.host, review.stars, review.text.as_str()), (account("hostb"), 4, "steady"));
    assert!(review_action("hostb", 0, "").is_err() && review_action("hostb", 6, "").is_err());
}

/// Delivers a call and serves the host's part: a submitted transaction is
/// recorded and answered.
fn call(from: &str, origin: &str, request: u64, method: &str, body: Vec<u8>, submitted: &mut Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
    rt::deliver(Envelope { instance: rt::instance(), request, from: from.to_string(), origin: Some(origin.to_string()), method: method.to_string(), body, ..Envelope::default() }, plugin);
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK { Ok(envelope.body) } else { Err(String::from_utf8_lossy(&envelope.body).to_string()) };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "submit") => {
                    let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                    submitted.extend(a.actions.iter().map(|action| (action.method.clone(), action.data.clone())));
                    broker::reply(plugin, envelope.request, OK, psio::to_pssz(&psibase_client_plugin::host::Applied { id: "tx1".into(), ..Default::default() }));
                }
                (HOST, "subscribe") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

#[test]
fn only_the_hosts_apps_own_page_changes_the_accounts_list_and_review() {
    broker::reset();
    broker::login(plugin, "alice", "hosts", "0707070707070707070707070707070707070707070707070707070707070707");
    let mut submitted = Vec::new();
    let host = psio::to_pssz(&("hostb".to_string(),));
    for (from, origin) in [("ipfs/view", "ipfs"), ("ipfs", "ipfs"), ("ipfs", "hosts"), ("hosts", "hosts")] {
        assert!(call(from, origin, 5, "remove_review", host.clone(), &mut submitted).unwrap_err().contains("own page only"), "remove_review by {from} from {origin}");
        assert!(call(from, origin, 5, "set_my_hosts", psio::to_pssz(&(vec!["hostb".to_string()],)), &mut submitted).is_err());
        assert!(call(from, origin, 5, "post_review", psio::to_pssz(&("hostb".to_string(), 5u8, "good".to_string())), &mut submitted).is_err());
    }
    assert!(submitted.is_empty(), "nothing was submitted for anybody else");
    // Its own page: one action each, as the service names them.
    let id: String = psio::from_pssz(&call("hosts/view", "hosts", 10, "set_my_hosts", psio::to_pssz(&(vec!["hostb".to_string()],)), &mut submitted).unwrap()).unwrap();
    assert_eq!(id, "tx1");
    call("hosts/view", "hosts", 11, "post_review", psio::to_pssz(&("hostb".to_string(), 5u8, "good".to_string())), &mut submitted).unwrap();
    call("hosts/view", "hosts", 12, "remove_review", host.clone(), &mut submitted).unwrap();
    assert_eq!(submitted.iter().map(|(method, _)| method.as_str()).collect::<Vec<_>>(), ["setMyHosts", "review", "removeReview"]);
    assert_eq!(submitted[2].1, host_action("hostb").unwrap());
}
