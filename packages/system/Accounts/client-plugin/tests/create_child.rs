mod common;
use common::Host;
use psibase::services::accounts::{NewAccountMode, Wrapper};
use psibase::{AccountNumber, ServiceWrapper};
fn request(h: &mut Host, app: &str, sender: &str, n: u8) -> Result<bool, String> {
    let b = h.call_on(app, sender, "request_child", psio::to_pssz(&(n,)))?;
    Ok(psio::from_pssz(&b).unwrap())
}
#[test]
fn creates_only_an_unused_child_for_the_originating_app() {
    let mut h = Host::start();
    assert!(request(&mut h, "market", "market", 2).is_err());
    h.asker_opened = Some(33);
    assert!(request(&mut h, "other", "market", 2).is_err());
    assert!(request(&mut h, "market", "market", 0).is_err());
    assert!(request(&mut h, "market", "market/view", 2).is_err());
    assert!(h.presented.is_empty());
    for allow in [false, true] {
        assert!(request(&mut h, "market", "market", 2).is_err());
        let id = h.presented.last().unwrap().1.clone();
        let body = psio::to_pssz(&(id.clone(),));
        let text: String = psio::from_pssz(&h.view("child_question", body).unwrap()).unwrap();
        assert!(text.contains("@market") && text.contains("alice+2"));
        let answer = psio::to_pssz(&(id.clone(), allow));
        assert!(h
            .call_on("market", "market", "answer_child", answer.clone())
            .is_err());
        assert!(h
            .view("answer_child", psio::to_pssz(&("other", true)))
            .is_err());
        assert!(h.allowed.is_empty());
        h.view("answer_child", answer.clone()).unwrap();
        assert!(h.view("answer_child", answer).is_err());
        assert!(request(&mut h, "other", "other", 2).is_err());
        assert!(request(&mut h, "market", "market", 3).is_err());
        assert_eq!(request(&mut h, "market", "market", 2).unwrap(), allow);
    }
    assert_eq!(h.allowed.len(), 1);
    let (handle, actions, how) = &h.allowed[0];
    assert_eq!(*how, psibase_client_plugin::host::Allowed::Once as u8);
    assert_eq!(*handle, 33);
    assert_eq!(actions.len(), 1);
    let expected = Wrapper::pack_from(AccountNumber::from_exact("alice").unwrap()).newAccount(
        AccountNumber::from_exact("alice+2").unwrap(),
        AccountNumber::from_exact("market").unwrap(),
        NewAccountMode::RequireNew,
    );
    assert_eq!(actions[0].method, expected.method);
    assert_eq!(actions[0].data, expected.rawData.to_vec());
    assert!(actions[0].service.is_none());
    assert!(h.submitted.is_empty());
    h.sign_in("alice+3");
    assert!(request(&mut h, "market", "market", 5).is_err());
}
