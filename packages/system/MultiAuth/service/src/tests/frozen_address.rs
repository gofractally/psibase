use super::owner::as_owner;
use super::owner_change::alice_and_her_owner;
use super::owner_freeze::{freeze, hold, is_frozen};
use super::*;
use psibase::services::{http_server, r_ipfs, sites, x_http};
use std::collections::HashSet;

const HOST: &str = "psibase.io";

pub(super) fn request(account: AccountNumber, method: &str, target: &str) -> HttpRequest {
    HttpRequest {
        host: format!("{account}.{HOST}"),
        method: method.into(),
        target: target.into(),
        contentType: "".into(),
        body: Vec::new(),
        headers: Vec::new(),
    }
}

fn answer(chain: &Chain, request: &HttpRequest) -> HttpReply {
    chain.finish_block();
    chain.http(request).unwrap()
}

pub(super) fn get(chain: &Chain, account: AccountNumber, target: &str) -> HttpReply {
    answer(chain, &request(account, "GET", target))
}

fn text(reply: &HttpReply) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

fn header(reply: &HttpReply, name: &str) -> String {
    reply
        .headers
        .iter()
        .find(|header| header.matches(name))
        .map(|header| header.value.to_string_lossy().to_string())
        .unwrap_or_default()
}

pub(super) fn status_and_body(reply: &HttpReply) -> (u16, String) {
    (reply.status, text(reply))
}

fn frozen_words(account: AccountNumber) -> String {
    format!("{account} is frozen by its owner: its address answers nothing")
}

#[track_caller]
pub(super) fn answers_nothing(reply: &HttpReply, account: AccountNumber) {
    assert_eq!(status_and_body(reply), (404, frozen_words(account)));
    assert_eq!(reply.contentType, "text/plain");
    assert_eq!(header(reply, "Cache-Control"), "no-store");
    assert_eq!(header(reply, "Access-Control-Allow-Origin"), "*");
    assert_eq!(header(reply, "X-Content-Type-Options"), "nosniff");
}

fn her_owner_freezes_alice(chain: &Chain, owner: &SigningKey) {
    ok(push(chain, vec![as_owner(freeze(ALICE))], &[owner]));
    assert!(is_frozen(chain, ALICE));
}

fn registers_as_server(
    chain: &Chain,
    account: AccountNumber,
    key: &SigningKey,
    server: AccountNumber,
) {
    ok(push(
        chain,
        vec![http_server::Wrapper::pack_from(account).registerServer(server)],
        &[key],
    ));
}

fn keeps_at_sites(
    chain: &Chain,
    account: AccountNumber,
    key: &SigningKey,
    path: &str,
    content_type: &str,
    words: &str,
) {
    ok(push(
        chain,
        vec![sites::Wrapper::pack_from(account).storeSys(
            path.to_string().into(),
            content_type.into(),
            None,
            words.as_bytes().to_vec(),
        )],
        &[key],
    ));
}

fn publishes_a_page(chain: &Chain, account: AccountNumber, key: &SigningKey, page: &str) {
    let plan = SitePlan::new(
        account,
        vec![("/index.html".to_string(), page.as_bytes().to_vec())],
    )
    .unwrap();
    let nothing = HashSet::new();
    let mut stored = plan.chunk_actions(account, &nothing);
    stored.extend(plan.structure_actions(account, &nothing));
    for action in stored {
        ok(push(chain, vec![action], &[key]));
    }
    ok(push(chain, plan.switch_actions(account), &[key]));
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_redirect_of_a_frozen_account_leads_nowhere(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    for (account, key) in [(ALICE, &a), (CAROL, &c)] {
        ok(push(
            &chain,
            vec![http_server::Wrapper::pack_from(account).setRedirect(BOB)],
            &[key],
        ));
    }
    let leads_to_bob = |account: AccountNumber| {
        let reply = get(&chain, account, "/page?x=1");
        assert_eq!(reply.status, 307, "{account}: {}", text(&reply));
        let to = header(&reply, "Location");
        assert!(
            to.ends_with(&format!("://{BOB}.{HOST}/page?x=1")),
            "{account}: {to}"
        );
    };
    leads_to_bob(ALICE);
    leads_to_bob(CAROL);

    her_owner_freezes_alice(&chain, &owner);
    answers_nothing(&get(&chain, ALICE, "/page?x=1"), ALICE);
    leads_to_bob(CAROL);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_server_a_frozen_account_registered_is_not_asked(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    let query_service_of_auth_multi = account!("auth-multi+1");
    registers_as_server(&chain, ALICE, &a, query_service_of_auth_multi);
    registers_as_server(&chain, CAROL, &c, query_service_of_auth_multi);
    let asked_a_question_it_answers_anybody = |account: AccountNumber| {
        let question = HttpBody::graphql(r#"query { standing(account: "bob") }"#);
        let mut request = request(account, "POST", "/graphql");
        request.contentType = question.contentType;
        request.body = question.body;
        answer(&chain, &request)
    };
    let the_server_answers = |account: AccountNumber| {
        let reply = asked_a_question_it_answers_anybody(account);
        assert_eq!(reply.status, 200, "{account}: {}", text(&reply));
        assert!(
            text(&reply).contains("no-session"),
            "{account}: {}",
            text(&reply)
        );
    };
    the_server_answers(Wrapper::SERVICE);
    the_server_answers(ALICE);
    the_server_answers(CAROL);

    her_owner_freezes_alice(&chain, &owner);
    answers_nothing(&asked_a_question_it_answers_anybody(ALICE), ALICE);
    the_server_answers(CAROL);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_address_of_an_account_whose_server_is_a_frozen_account_answers_as_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([_, _, c, _], owner) = alice_and_her_owner(&chain);
    registers_as_server(&chain, CAROL, &c, ALICE);
    let before = status_and_body(&get(&chain, CAROL, "/page"));

    her_owner_freezes_alice(&chain, &owner);
    let after = status_and_body(&get(&chain, CAROL, "/page"));
    assert_eq!(after, before);
    assert!(!after.1.contains("is frozen by its owner"), "{after:?}");
    Ok(())
}

fn asked_directly(chain: &Chain, action: Action) -> TransactionTrace {
    chain.finish_block();
    chain.run_action(RunMode::RPC, true, action)
}

fn server_named_for(chain: &Chain, account: AccountNumber) -> Option<AccountNumber> {
    let trace = asked_directly(
        chain,
        http_server::Wrapper::pack_from(BOB).getServer(account),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz(&trace.action_traces[0].raw_retval).unwrap()
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn no_server_is_named_for_a_frozen_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    registers_as_server(&chain, ALICE, &a, BOB);
    registers_as_server(&chain, CAROL, &c, DAVE);
    assert_eq!(server_named_for(&chain, ALICE), Some(BOB));
    assert_eq!(server_named_for(&chain, CAROL), Some(DAVE));

    her_owner_freezes_alice(&chain, &owner);
    assert_eq!(server_named_for(&chain, ALICE), None);
    assert_eq!(server_named_for(&chain, CAROL), Some(DAVE));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_server_of_a_frozen_account_is_given_no_file_of_its_folder_in_a_persons_files(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    registers_as_server(&chain, ALICE, &a, BOB);
    registers_as_server(&chain, CAROL, &c, BOB);
    let bob_asks_as_the_server_of = |app: AccountNumber| {
        asked_directly(
            &chain,
            r_ipfs::Wrapper::pack_from(BOB).serveAppFile(
                app,
                DAVE,
                "picture.png".to_string(),
                request(app, "GET", "/picture.png"),
            ),
        )
    };
    let taken_as_the_server = |trace: TransactionTrace| {
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
    };
    taken_as_the_server(bob_asks_as_the_server_of(ALICE));
    taken_as_the_server(bob_asks_as_the_server_of(CAROL));

    her_owner_freezes_alice(&chain, &owner);
    let refused = bob_asks_as_the_server_of(ALICE)
        .error_text()
        .unwrap_or_default();
    assert!(
        refused.contains("bob is not the app alice nor its server"),
        "{refused}"
    );
    taken_as_the_server(bob_asks_as_the_server_of(CAROL));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_stand_in_of_a_frozen_account_at_sites_is_not_asked(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, b, c, _], owner) = alice_and_her_owner(&chain);
    let bob_keeps = |words: &str| keeps_at_sites(&chain, BOB, &b, "/word.txt", "text/plain", words);
    bob_keeps("bob's first word");
    for (account, key) in [(ALICE, &a), (CAROL, &c)] {
        ok(push(
            &chain,
            vec![sites::Wrapper::pack_from(account).setProxy(BOB)],
            &[key],
        ));
    }
    let word_at = |account: AccountNumber| status_and_body(&get(&chain, account, "/word.txt"));
    for account in [ALICE, BOB, CAROL] {
        assert_eq!(
            word_at(account),
            (200, "bob's first word".to_string()),
            "{account}"
        );
    }
    bob_keeps("bob's second word");
    assert_eq!(word_at(ALICE), (200, "bob's second word".to_string()));

    her_owner_freezes_alice(&chain, &owner);
    bob_keeps("bob's third word");
    answers_nothing(&get(&chain, ALICE, "/word.txt"), ALICE);
    for account in [BOB, CAROL] {
        assert_eq!(
            word_at(account),
            (200, "bob's third word".to_string()),
            "{account}"
        );
    }
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_folder_a_frozen_account_published_is_not_served(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    publishes_a_page(&chain, ALICE, &a, "<p>alice's page</p>");
    publishes_a_page(&chain, CAROL, &c, "<p>carol's page</p>");
    let page_at = |account: AccountNumber| status_and_body(&get(&chain, account, "/"));
    assert_eq!(page_at(ALICE), (200, "<p>alice's page</p>".to_string()));
    assert_eq!(page_at(CAROL), (200, "<p>carol's page</p>".to_string()));

    her_owner_freezes_alice(&chain, &owner);
    answers_nothing(&get(&chain, ALICE, "/"), ALICE);
    answers_nothing(&get(&chain, ALICE, "/index.html"), ALICE);
    assert_eq!(page_at(CAROL), (200, "<p>carol's page</p>".to_string()));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_address_of_an_account_the_administration_holds_answers_as_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    keeps_at_sites(&chain, ALICE, &a, "/word.txt", "text/plain", "alice's word");
    keeps_at_sites(&chain, CAROL, &c, "/word.txt", "text/plain", "carol's word");
    let word_at = |account: AccountNumber| status_and_body(&get(&chain, account, "/word.txt"));
    assert_eq!(word_at(ALICE), (200, "alice's word".to_string()));
    assert_eq!(word_at(CAROL), (200, "carol's word".to_string()));

    hold(&chain, CAROL, true);
    refused(push(&chain, vec![mint(CAROL, 991)], &[&c]), "carol is held");
    her_owner_freezes_alice(&chain, &owner);
    answers_nothing(&get(&chain, ALICE, "/word.txt"), ALICE);
    assert_eq!(word_at(CAROL), (200, "carol's word".to_string()));
    Ok(())
}

fn asked_through_bobs_host(chain: &Chain, account: AccountNumber) -> HttpReply {
    get(chain, BOB, &format!("/proxy/{account}/word.json"))
}

#[track_caller]
fn answers_nothing_through_bobs_host(chain: &Chain, asked: AccountNumber, frozen: AccountNumber) {
    let reply = asked_through_bobs_host(chain, asked);
    assert_eq!(
        status_and_body(&reply),
        (404, frozen_words(frozen)),
        "{asked}"
    );
    assert_eq!(header(&reply, "Cache-Control"), "no-store", "{asked}");
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_account_is_not_asked_through_another_apps_host(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, _, d], owner) = alice_and_her_owner(&chain);
    let alices = r#"{"word":"alice's"}"#;
    let daves = r#"{"word":"dave's"}"#;
    keeps_at_sites(&chain, ALICE, &a, "/word.json", "application/json", alices);
    keeps_at_sites(&chain, DAVE, &d, "/word.json", "application/json", daves);
    let word_of =
        |account: AccountNumber| status_and_body(&asked_through_bobs_host(&chain, account));
    assert_eq!(word_of(ALICE), (200, alices.to_string()));
    assert_eq!(word_of(DAVE), (200, daves.to_string()));

    her_owner_freezes_alice(&chain, &owner);
    answers_nothing_through_bobs_host(&chain, ALICE, ALICE);
    assert_eq!(word_of(DAVE), (200, daves.to_string()));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_account_is_not_asked_through_a_redirect_at_another_apps_host(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    let alices = r#"{"word":"alice's"}"#;
    keeps_at_sites(&chain, ALICE, &a, "/word.json", "application/json", alices);
    ok(push(
        &chain,
        vec![http_server::Wrapper::pack_from(CAROL).setRedirect(ALICE)],
        &[&c],
    ));
    assert_eq!(
        status_and_body(&asked_through_bobs_host(&chain, CAROL)),
        (200, alices.to_string())
    );

    her_owner_freezes_alice(&chain, &owner);
    assert!(!is_frozen(&chain, CAROL));
    answers_nothing_through_bobs_host(&chain, CAROL, ALICE);
    Ok(())
}

fn queried_as_the_events_socket_asks(chain: &Chain, request: HttpRequest) -> Option<HttpReply> {
    chain.finish_block();
    let trace = chain.run_action(
        RunMode::RPC,
        true,
        x_http::Wrapper::pack_from(account!("x-events")).query(request),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz(&trace.action_traces[0].raw_retval).unwrap()
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_query_over_the_events_socket_at_a_frozen_address_answers_nothing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, _, d], owner) = alice_and_her_owner(&chain);
    let alices = r#"{"word":"alice's"}"#;
    let daves = r#"{"word":"dave's"}"#;
    keeps_at_sites(&chain, ALICE, &a, "/word.json", "application/json", alices);
    keeps_at_sites(&chain, DAVE, &d, "/word.json", "application/json", daves);
    let word_of = |account: AccountNumber| {
        let reply =
            queried_as_the_events_socket_asks(&chain, request(account, "GET", "/word.json"))
                .unwrap_or_else(|| panic!("{account}: the query was given no reply"));
        status_and_body(&reply)
    };
    assert_eq!(word_of(ALICE), (200, alices.to_string()));
    assert_eq!(word_of(DAVE), (200, daves.to_string()));

    her_owner_freezes_alice(&chain, &owner);
    let reply = queried_as_the_events_socket_asks(&chain, request(ALICE, "GET", "/word.json"))
        .expect("a query at a frozen address is given the refusal");
    answers_nothing(&reply, ALICE);
    assert_eq!(word_of(DAVE), (200, daves.to_string()));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_paths_every_host_answers_answer_nothing_at_a_frozen_address(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    let answered_by_the_http_service = "/common/whoami";
    let answered_by_common_api = "/common/thisservice";
    let shared_paths_at = |account: AccountNumber| {
        [
            status_and_body(&get(&chain, account, answered_by_the_http_service)),
            status_and_body(&get(&chain, account, answered_by_common_api)),
        ]
    };
    let as_for_any_account = |account: AccountNumber| {
        [
            (200u16, r#"{"account":null}"#.to_string()),
            (200u16, format!(r#""{account}""#)),
        ]
    };
    assert_eq!(shared_paths_at(ALICE), as_for_any_account(ALICE));
    assert_eq!(shared_paths_at(BOB), as_for_any_account(BOB));

    her_owner_freezes_alice(&chain, &owner);
    for target in [answered_by_the_http_service, answered_by_common_api] {
        answers_nothing(&get(&chain, ALICE, target), ALICE);
    }
    assert_eq!(shared_paths_at(BOB), as_for_any_account(BOB));
    Ok(())
}

fn the_node_asks_for_a_sign_in(chain: &Chain) {
    chain.unlock_vault();
    let mut rule = request(account!("x-http"), "PUT", "/identity_gate");
    rule.contentType = "application/json".into();
    rule.body = br#"{"required":true}"#.to_vec();
    let reply = answer(chain, &rule);
    assert_eq!(reply.status, 200, "{}", text(&reply));
}

fn page_load_by_nobody(chain: &Chain, account: AccountNumber) -> HttpReply {
    let mut request = request(account, "GET", "/");
    request.headers = vec![HttpHeader::new(
        "Accept",
        "text/html,application/xhtml+xml,*/*;q=0.8",
    )];
    answer(chain, &request)
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_address_answers_its_refusal_ahead_of_the_sign_in(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    her_owner_freezes_alice(&chain, &owner);
    the_node_asks_for_a_sign_in(&chain);

    let sent_to_sign_in = page_load_by_nobody(&chain, BOB);
    assert_eq!(sent_to_sign_in.status, 302, "{}", text(&sent_to_sign_in));
    assert_eq!(
        status_and_body(&get(&chain, BOB, "/word.txt")),
        (401, r#"{"error":"sign-in required"}"#.to_string())
    );

    answers_nothing(&page_load_by_nobody(&chain, ALICE), ALICE);
    answers_nothing(&get(&chain, ALICE, "/word.txt"), ALICE);
    Ok(())
}
