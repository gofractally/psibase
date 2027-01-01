use super::owner::{as_owner, owner_key, take_owner};
use super::owner_freeze::{freeze, hold, is_frozen, signs_in};
use super::*;

const AN_OUTSIDE_ADDRESS: &str = "203.0.113.9";

fn request(service: &str, method: &str, target: &str, json: &str) -> HttpRequest {
    HttpRequest {
        host: format!("{service}.psibase.io"),
        method: method.into(),
        target: target.into(),
        contentType: if json.is_empty() {
            "".into()
        } else {
            "application/json".into()
        },
        body: json.as_bytes().to_vec(),
        headers: Vec::new(),
    }
}

fn signed_in(mut request: HttpRequest, token: &str) -> HttpRequest {
    request.headers = vec![
        HttpHeader::new("X-Forwarded-For", AN_OUTSIDE_ADDRESS),
        HttpHeader::new("Authorization", &format!("Bearer {token}")),
    ];
    request
}

fn answer(chain: &Chain, request: &HttpRequest) -> HttpReply {
    chain.finish_block();
    chain.http(request).unwrap()
}

fn appoints(chain: &Chain, account: AccountNumber, admin: bool, token: Option<&str>) -> u16 {
    let ask = request(
        "x-admin",
        "POST",
        "/admin_accounts",
        &format!(r#"{{"account":"{account}","admin":{admin}}}"#),
    );
    let ask = match token {
        Some(token) => signed_in(ask, token),
        None => ask,
    };
    answer(chain, &ask).status
}

fn admins(chain: &Chain) -> Vec<String> {
    answer(chain, &request("x-admin", "GET", "/admin_accounts", ""))
        .json()
        .unwrap()
}

fn reads_the_nodes_counts(chain: &Chain, token: &str) -> u16 {
    let asks_for_the_counts = signed_in(request("transact", "GET", "/stats", ""), token);
    answer(chain, &asks_for_the_counts).status
}

fn account_of(chain: &Chain, token: &str) -> String {
    let asks_who_it_is = signed_in(request("accounts", "GET", "/common/whoami", ""), token);
    answer(chain, &asks_who_it_is).text().unwrap()
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_admin_account_its_owner_froze_is_no_admin_of_the_node(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    chain.unlock_vault();
    for account in [ALICE, BOB] {
        assert_eq!(appoints(&chain, account, true, None), 200);
    }
    let appoints_carol_and_reads_counts = |token: &str| {
        let appointed = appoints(&chain, CAROL, true, Some(token));
        let listed = admins(&chain).contains(&CAROL.to_string());
        assert_eq!(appoints(&chain, CAROL, false, None), 200);
        (appointed, listed, reads_the_nodes_counts(&chain, token))
    };
    const AS_AN_ADMIN: (u16, bool, u16) = (200, true, 200);
    const AS_NO_ADMIN: (u16, bool, u16) = (403, false, 403);
    let alices = signs_in(&chain, ALICE, &[&a]).unwrap();
    let bobs = signs_in(&chain, BOB, &[&b]).unwrap();
    assert_eq!(appoints_carol_and_reads_counts(&alices), AS_AN_ADMIN);
    assert_eq!(appoints_carol_and_reads_counts(&bobs), AS_AN_ADMIN);

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    hold(&chain, BOB, true);
    assert!(is_frozen(&chain, ALICE));
    refused(push(&chain, vec![mint(BOB, 951)], &[&b]), "bob is held");

    let alices_after = signs_in(&chain, ALICE, &[&a]).unwrap();
    for token in [&alices, &alices_after] {
        assert_eq!(appoints_carol_and_reads_counts(token), AS_NO_ADMIN);
        assert_eq!(account_of(&chain, token), r#"{"account":"alice"}"#);
    }
    let bobs_after = signs_in(&chain, BOB, &[&b]).unwrap();
    for token in [&bobs, &bobs_after] {
        assert_eq!(appoints_carol_and_reads_counts(token), AS_AN_ADMIN);
    }
    Ok(())
}
