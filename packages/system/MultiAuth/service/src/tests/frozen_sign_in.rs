use super::owner::{as_owner, owner_key, take_owner};
use super::owner_freeze::{freeze, hold, is_frozen, signs_in};
use super::*;

const AN_OUTSIDE_ADDRESS: &str = "203.0.113.9";
const THE_ADMIN_PAGES_ORIGIN: &str = "https://x-admin.psibase.io";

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

pub(super) fn appoints(
    chain: &Chain,
    account: AccountNumber,
    admin: bool,
    token: Option<&str>,
) -> u16 {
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

pub(super) fn admins(chain: &Chain) -> Vec<String> {
    answer(chain, &request("x-admin", "GET", "/admin_accounts", ""))
        .json()
        .unwrap()
}

pub(super) fn reads_the_nodes_counts(chain: &Chain, token: &str) -> u16 {
    let asks_for_the_counts = signed_in(request("transact", "GET", "/stats", ""), token);
    answer(chain, &asks_for_the_counts).status
}

pub(super) fn account_of(chain: &Chain, token: &str) -> String {
    let asks_who_it_is = signed_in(request("accounts", "GET", "/common/whoami", ""), token);
    answer(chain, &asks_who_it_is).text().unwrap()
}

fn on_the_nodes_own_connection(mut request: HttpRequest, token: &str) -> HttpRequest {
    let sign_in = HttpHeader::new("Authorization", &format!("Bearer {token}"));
    request.headers = vec![sign_in];
    request
}

fn from_the_admin_page(mut request: HttpRequest) -> HttpRequest {
    let origin = HttpHeader::new("Origin", THE_ADMIN_PAGES_ORIGIN);
    request.headers.push(origin);
    request
}

fn page_token(chain: &Chain, ask: HttpRequest) -> String {
    let given: serde_json::Value = answer(chain, &from_the_admin_page(ask)).json().unwrap();
    given["token"].as_str().unwrap().to_string()
}

fn lists_the_nodes_peers(chain: &Chain, page_token: &str) -> u16 {
    let asks = request("x-peers", "GET", "/peers", "");
    let asks = signed_in(asks, &format!("padm.{page_token}"));
    answer(chain, &from_the_admin_page(asks)).status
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

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_admin_pages_token_of_an_account_ends_with_its_owners_freeze(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    chain.unlock_vault();
    for account in [ALICE, BOB] {
        assert_eq!(appoints(&chain, account, true, None), 200);
    }
    let alices = signs_in(&chain, ALICE, &[&a]).unwrap();
    let bobs = signs_in(&chain, BOB, &[&b]).unwrap();
    let asks = || request("x-admin", "POST", "/admin-login/token", "");
    let given_to_alice = page_token(&chain, signed_in(asks(), &alices));
    let given_to_bob = page_token(&chain, signed_in(asks(), &bobs));
    let given_to_the_node = page_token(&chain, on_the_nodes_own_connection(asks(), &alices));
    for token in [&given_to_alice, &given_to_bob, &given_to_the_node] {
        assert_eq!(lists_the_nodes_peers(&chain, token), 200);
    }

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    hold(&chain, BOB, true);
    assert!(is_frozen(&chain, ALICE));
    refused(push(&chain, vec![mint(BOB, 952)], &[&b]), "bob is held");

    assert_eq!(lists_the_nodes_peers(&chain, &given_to_alice), 401);
    assert_eq!(lists_the_nodes_peers(&chain, &given_to_bob), 200);
    assert_eq!(lists_the_nodes_peers(&chain, &given_to_the_node), 200);
    let asks_again = from_the_admin_page(signed_in(asks(), &alices));
    assert_eq!(answer(&chain, &asks_again).status, 401);
    Ok(())
}
