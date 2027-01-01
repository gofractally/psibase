mod common;
use accounts_client_plugin::api;
use common::Host;
use psibase::services::accounts::{action_structs, NewAccountMode};
use psibase::AccountNumber;

fn ask(host: &mut Host, origin: &str, caller: &str, slot: u8) -> Result<Vec<u8>, String> {
    host.call_on(
        origin,
        caller,
        "propose_child",
        psio::to_pssz(&api::api::args::propose_child {
            slot,
            label: "invites".into(),
        }),
    )
}

#[test]
fn child_requires_foreground_transaction_and_review() {
    let mut host = Host::start();
    assert!(ask(&mut host, "invite", "invite", 3).is_err());
    host.asker_opened = Some(17);
    assert!(ask(&mut host, "invite", "chat", 3).is_err());
    assert!(ask(&mut host, "invite", "invite/view", 3).is_err());
    assert!(ask(&mut host, "invite", "invite", 0).is_err());
    assert!(host.proposed.is_empty());
    ask(&mut host, "invite", "invite", 3).unwrap();
    assert!(host.submitted.is_empty() && host.allowed.is_empty());
    assert_eq!(host.proposed.len(), 2);
    for (handle, actions) in &host.proposed {
        assert_eq!(*handle, 17);
        assert_eq!(actions.len(), 1);
        assert!(actions[0].service.is_none());
    }
    let create: action_structs::newAccount = psio::from_pssz(&host.proposed[0].1[0].data).unwrap();
    let label: action_structs::setSubName = psio::from_pssz(&host.proposed[1].1[0].data).unwrap();
    assert_eq!(create.name, AccountNumber::from_text("alice+3").unwrap());
    assert_eq!(
        create.authService,
        AccountNumber::from_text("invite").unwrap()
    );
    assert_eq!(create.mode, NewAccountMode::RequireNew);
    assert_eq!(label.child, create.name);
    assert_eq!(label.label, "invites");
}
