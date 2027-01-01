//! THE PAGE'S COPY OF THE LIST OF CONTROL ACTIONS IS THE SERVICE'S LIST.
//!
//! The page asks for the approvals of a change of control where
//! `is_control` of `src/logic.rs` says so; the service decides by
//! `is_control_pattern` of `../service/src/lib.rs`. A name that one has and
//! the other lacks is an action the page asks too few approvals for (the
//! send is then refused), or too many. Both sources hold their list
//! between two lines that mark it (`// control list: begin`, `// control
//! list: end`), and this test reads both: it fails where either has a
//! name the other lacks, and says which.

#[allow(dead_code)]
#[path = "../src/logic.rs"]
mod logic;

use std::collections::BTreeSet;

/// The service, as its source lies in the tree
const SERVICE_SOURCE: &str = include_str!("../../service/src/lib.rs");
/// The plugin's own source, for the names its copy holds
const COPY_SOURCE: &str = include_str!("../src/logic.rs");

/// What lies between the two marking lines of `source`, each of which is
/// there once; comment lines are left out.
fn marked(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let at = |mark: &str| {
        let found: Vec<usize> = (0..lines.len())
            .filter(|n| lines[*n].trim() == mark)
            .collect();
        assert_eq!(found.len(), 1, "the line `{mark}`, once");
        found[0]
    };
    let (begin, end) = (at("// control list: begin"), at("// control list: end"));
    assert!(begin < end, "the list begins before it ends");
    lines[begin + 1..end]
        .iter()
        .filter(|line| !line.trim_start().starts_with("//"))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The names in quotes of `text`, in order: every second piece between
/// quotes.
fn quoted(text: &str) -> Vec<String> {
    text.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// THE SERVICE'S LIST, each name with its service. A clause of it is
/// `service == <the service> && ..`, with the names in quotes after it; the
/// service is written as the source names it, and one this does not know
/// fails here.
fn of_the_service() -> BTreeSet<(String, String)> {
    let code = marked(SERVICE_SOURCE);
    let mut clauses = code.split("service ==");
    assert!(
        quoted(clauses.next().unwrap()).is_empty(),
        "a name before the first clause"
    );
    let mut list = BTreeSet::new();
    for clause in clauses {
        let (written, rest) = clause.split_once("&&").expect("a clause names its service");
        let service = match written.trim() {
            "SERVICE" => "auth-multi",
            "accounts::SERVICE" => "accounts",
            "transact::SERVICE" => "transact",
            "psibase::services::auth_delegate::SERVICE" => "auth-delg",
            "auth_sig::SERVICE" => "auth-sig",
            "auth_dyn::SERVICE" => "auth-dyn",
            other => panic!("a clause of a service this test cannot read: {other}"),
        };
        let names = quoted(rest);
        assert!(!names.is_empty(), "a clause without a name: {service}");
        for name in names {
            assert!(
                list.insert((service.to_string(), name.clone())),
                "{service}::{name} twice"
            );
        }
    }
    list
}

/// THE COPY'S LIST, each name with its service. A service is a string
/// that is followed by `, &[`; every other string is a name of the
/// service before it.
fn of_the_copy() -> BTreeSet<(String, String)> {
    let code = marked(COPY_SOURCE);
    let pieces: Vec<&str> = code.split('"').collect();
    assert!(pieces.len() % 2 == 1, "a quote that is not closed");
    let mut list = BTreeSet::new();
    let mut service: Option<&str> = None;
    for at in (1..pieces.len()).step_by(2) {
        let after: String = pieces[at + 1].split_whitespace().collect();
        if after.starts_with(",&[") {
            service = Some(pieces[at]);
        } else {
            let service = service.expect("a name before the first service");
            assert!(
                list.insert((service.to_string(), pieces[at].to_string())),
                "{service}::{} twice",
                pieces[at]
            );
        }
    }
    list
}

fn act(service: &str, method: &str) -> logic::Act {
    logic::Act {
        sender: "larimerllc".to_string(),
        service: service.to_string(),
        method: method.to_string(),
        data: Vec::new(),
    }
}

#[test]
fn the_pages_list_of_control_actions_is_the_services() {
    let (service, copy) = (of_the_service(), of_the_copy());
    // (something was read: the names both have had from the start)
    for (of, name) in [
        ("auth-multi", "setRecord"),
        ("accounts", "setAuthServ"),
        ("transact", "runAs"),
    ] {
        let pair = (of.to_string(), name.to_string());
        assert!(
            service.contains(&pair) && copy.contains(&pair),
            "{of}::{name}"
        );
    }
    let only_the_service: Vec<_> = service.difference(&copy).collect();
    let only_the_copy: Vec<_> = copy.difference(&service).collect();
    assert!(
        only_the_service.is_empty() && only_the_copy.is_empty(),
        "the service's list alone has {only_the_service:?}; the page's copy alone has \
         {only_the_copy:?}"
    );

    // THE FUNCTION GOES BY THE LIST IT HOLDS: each name of it is a control
    // action, written as the name and as its number is written (an action
    // is its number: the service compares numbers)
    for (of, name) in &copy {
        assert!(logic::is_control(&[act(of, name)]), "{of}::{name}");
        let number = psibase::MethodNumber::from(name.as_str()).to_string();
        assert!(
            logic::is_control(&[act(of, &number)]),
            "{of}::{name}, as {number}"
        );
        // ... among other actions too, and it is that service's alone
        assert!(logic::is_control(&[act("tokens", "credit"), act(of, name)]));
        assert!(!logic::is_control(&[act("tokens", name)]), "tokens::{name}");
    }
    // An action of a listed service that is not on the list is none
    for (of, name) in [
        ("auth-multi", "approve"),
        ("accounts", "signOut"),
        ("auth-sig", "confirm"),
    ] {
        assert!(!copy.contains(&(of.to_string(), name.to_string())));
        assert!(!logic::is_control(&[act(of, name)]), "{of}::{name}");
    }
}
