use super::*;
use psibase::account;
use std::collections::BTreeMap;

/// A chain in memory: tokens, their names and site files.
#[derive(Default)]
struct Mock {
    tokens: BTreeMap<u32, TokenRow>,
    names: BTreeMap<u32, Name>,
    files: BTreeMap<(AccountNumber, String), String>,
}

impl Chain for Mock {
    fn root_host(&self, host: &str) -> String {
        // The network's host is the last two labels here.
        let labels: Vec<&str> = host.split('.').collect();
        labels[labels.len().saturating_sub(2)..].join(".")
    }
    fn token(&self, id: u32) -> Option<TokenRow> {
        self.tokens.get(&id).cloned()
    }
    fn token_name(&self, id: u32) -> Option<Name> {
        self.names.get(&id).copied()
    }
    fn token_named(&self, issuer: AccountNumber, name: Name) -> Option<u32> {
        self.names
            .iter()
            .find(|(id, named)| **named == name && self.tokens[*id].issuer == issuer)
            .map(|(id, _)| *id)
    }
    fn site_text(&self, site: AccountNumber, path: &str) -> Option<String> {
        self.files.get(&(site, path.to_string())).cloned()
    }
}

/// The network token as the boot makes it: issued by the account `psi`
/// and named `psi`, every power given up, never proxied, all of it
/// minted.
fn psi() -> TokenRow {
    TokenRow {
        id: 1,
        precision: 4,
        flags: TokenSettings::UNRECALLABLE
            | TokenSettings::UNFREEZABLE
            | TokenSettings::UNCANCELLABLE,
        proxies: Proxies::NONE,
        may_proxy: Proxies::NONE,
        issuer: account!("psi"),
        issued: 1_000_000_000_0000,
        retired: 0,
        max_issued: 1_000_000_000_0000,
        cancelled: 0,
    }
}

/// A token whose issuer kept everything and routes transfers and holders.
fn fee() -> TokenRow {
    TokenRow {
        id: 7,
        precision: 2,
        flags: TokenSettings::ISSUER_SEES_ALL,
        proxies: Proxies::TRANSFER | Proxies::ACCEPT,
        may_proxy: Proxies::TRANSFER | Proxies::ACCEPT | Proxies::READ,
        issuer: account!("fee-issuer"),
        issued: 150_050,
        retired: 50,
        max_issued: 100_000_000,
        cancelled: 0,
    }
}

fn chain() -> Mock {
    let mut chain = Mock::default();
    chain.tokens.insert(1, psi());
    chain.names.insert(1, Name::from_exact("psi").unwrap());
    chain.tokens.insert(7, fee());
    chain
}

fn get(chain: &Mock, host: &str, target: &str) -> Option<HttpReply> {
    let request = HttpRequest {
        host: host.split(':').next().unwrap().to_string(),
        method: "GET".into(),
        target: target.into(),
        contentType: String::new(),
        headers: vec![HttpHeader::new("Host", host)],
        body: Vec::new().into(),
    };
    answer(chain, &request)
}

fn text(reply: &HttpReply) -> String {
    String::from_utf8(reply.body.to_vec()).unwrap()
}

fn header<'a>(reply: &'a HttpReply, name: &str) -> &'a str {
    reply
        .headers
        .iter()
        .find(|h| h.matches(name))
        .and_then(|h| h.value.to_str().ok())
        .unwrap_or("")
}

#[test]
fn a_terms_address_names_a_token_by_its_number_or_its_issuers_name_of_it() {
    assert_eq!(
        name_in_path("/token/7/terms"),
        Some(Some(TokenName::Number(7)))
    );
    let named = |text: &str| Some(Some(TokenName::Named(Name::from_exact(text).unwrap())));
    assert_eq!(name_in_path("/token/psi/terms"), named("psi"));
    assert_eq!(
        name_in_path("/token/usd-savings/terms"),
        named("usd-savings")
    );
    assert_eq!(
        name_in_path("/token/4294967295/terms"),
        Some(Some(TokenName::Number(u32::MAX)))
    );
    // A terms address, of nothing that is a token's name.
    for bad in [
        "/token/0/terms",
        "/token/4294967296/terms",
        "/token/99999999999/terms",
        "/token/a%20b/terms",
        "/token/-1/terms",
        "/token/+1/terms",
        "/token/no such/terms",
        // A name is written in small letters, as it is stored.
        "/token/PSI/terms",
        "/token/p--si/terms",
        "/token/abcdefghijklmnopqrs/terms",
    ] {
        assert_eq!(name_in_path(bad), Some(None), "{bad}");
    }
    // Not a terms address at all: the request is somebody else's.
    for other in [
        "/",
        "/token/1",
        "/token/1/terms/",
        "/token//terms",
        "/token/a/b/terms",
        "/tokens/1/terms",
        "/token/terms",
        "/token/terms.js",
        "/graphql",
    ] {
        assert_eq!(name_in_path(other), None, "{other}");
    }
}

#[test]
fn the_terms_address_is_spelled_in_one_place() {
    assert_eq!(
        terms_address("psibase.io", account!("psi"), "psi"),
        "//psi.psibase.io/token/psi/terms"
    );
    assert_eq!(
        terms_address("net.localhost:8080", account!("fee-issuer"), "7"),
        "//fee-issuer.net.localhost:8080/token/7/terms"
    );
    // By the name its issuer gave it, which never changes; by its number
    // while it has none.
    assert_eq!(address_name(1, Name::from_exact("psi").as_ref()), "psi");
    assert_eq!(address_name(7, None), "7");
}

#[test]
fn an_amount_is_written_with_the_tokens_places() {
    assert_eq!(amount(1_000_000_000_0000, 4), "1,000,000,000.0000");
    assert_eq!(amount(0, 4), "0.0000");
    assert_eq!(amount(5, 4), "0.0005");
    assert_eq!(amount(12_345, 2), "123.45");
    assert_eq!(amount(1_234_567, 0), "1,234,567");
    assert_eq!(amount(999, 0), "999");
    assert_eq!(amount(u64::MAX, 8), "184,467,440,737.09551615");
}

#[test]
fn each_right_of_the_issuer_is_said_as_it_is_set() {
    let held = |token: &TokenRow| -> Vec<(&'static str, bool)> {
        rights(token).iter().map(|r| (r.key, r.held)).collect()
    };
    // The network token: its issuer holds nothing.
    assert_eq!(
        held(&psi()),
        [
            ("proxies", false),
            ("take", false),
            ("freeze", false),
            ("cancel", false),
            ("holders", false),
            ("sees", false)
        ]
    );
    let said: Vec<String> = rights(&psi()).into_iter().map(|r| r.text).collect();
    assert!(said[0].contains("its issuer's contract is never asked"));
    assert!(said[1].contains("can never take this token"));
    assert!(said[2].contains("can never freeze"));
    assert!(said[3].contains("can never cancel"));
    assert!(said[4].contains("anyone may accept this token"));
    assert!(said[5].contains("cannot see your balance"));

    // A proxied token: its issuer holds everything, and the page says
    // which groups its contract is asked about now and may come to be.
    assert_eq!(
        held(&fee()),
        [
            ("proxies", true),
            ("take", true),
            ("freeze", true),
            ("cancel", true),
            ("holders", true),
            ("sees", true)
        ]
    );
    let said: Vec<String> = rights(&fee()).into_iter().map(|r| r.text).collect();
    assert!(said[0].contains(RUN_BY_ISSUER));
    assert!(said[0].contains("Asked now about: transfers, who may hold it."));
    assert!(said[0].contains("May come to be asked about: transfers, who may hold it, balances."));
    assert!(said[1].contains("yours included"));
    assert!(said[4].contains("only if the issuer approves your account"));
    assert!(said[5].contains("can see your balance"));

    // A say over holders kept but not used; and a cancelled token.
    let mut token = fee();
    token.proxies = Proxies::TRANSFER;
    assert!(rights(&token)[4]
        .text
        .contains("unless the issuer rejects their account first"));
    token.cancelled = 1_800_000_000;
    assert!(rights(&token)[3].text.contains("has cancelled this token"));
    assert_eq!(proxy_words(Proxies::NONE), "nothing");
    assert_eq!(
        proxy_words(Proxies::SET_UP | Proxies::READ),
        "setting up escrows and offers, balances"
    );
}

#[test]
fn the_issuers_text_is_shown_as_text() {
    assert_eq!(
        paragraphs("One.\n\nTwo\nlines.\r\n\r\n  \n\nThree."),
        "<p>One.</p><p>Two<br>lines.</p><p>Three.</p>"
    );
    // Nothing in it is markup.
    assert_eq!(
        paragraphs("<script>alert(1)</script> & \"quotes\" 'too'"),
        "<p>&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;quotes&quot; &#39;too&#39;</p>"
    );
    assert_eq!(paragraphs(" \n\n "), "");
    // No more than the page shows, cut at a character.
    let long = "é".repeat(MAX_TEXT);
    let shown = paragraphs(&long);
    assert!(shown.contains("longer than this page shows"));
    assert!(shown.matches('é').count() == MAX_TEXT / 2);
}

#[test]
fn an_issuer_serves_the_terms_of_its_own_token_by_name_and_by_number() {
    let mut chain = chain();
    chain.files.insert(
        (account!("psi"), TEXT_PATH.to_string()),
        "PSI is the network's token.\n\nSecond paragraph.".to_string(),
    );
    for target in [
        "/token/psi/terms",
        "/token/1/terms",
        "/token/psi/terms?return=https%3A%2F%2Fexchange.net.test%2F",
    ] {
        let reply = get(&chain, "psi.net.test", target).expect(target);
        assert_eq!(reply.status, 200, "{target}");
        assert_eq!(reply.contentType, "text/html");
        let page = text(&reply);
        assert!(
            page.contains("<h1 data-testid=\"terms-title\">psi</h1>"),
            "{target}"
        );
        assert!(page.contains("Token #1, issued by <b>psi</b>"));
        // The six rights, each marked held or given up.
        for key in ["proxies", "take", "freeze", "cancel", "holders", "sees"] {
            assert!(
                page.contains(&format!("<li data-right=\"{key}\" data-held=\"false\">")),
                "{key}"
            );
        }
        assert!(page.contains("<dt>In circulation</dt><dd>1,000,000,000.0000</dd>"));
        assert!(page.contains("<dt>Decimal places</dt><dd>4</dd>"));
        assert!(page.contains("All that can ever be minted has been minted."));
        assert!(page.contains("<div data-testid=\"terms-text\"><p>PSI is the network&#39;s token.</p><p>Second paragraph.</p></div>"));
        // What the script reads, the two buttons, and the script itself.
        assert!(page.contains("<body data-token=\"1\" data-name=\"psi\" data-issuer=\"psi\" data-cancelled=\"false\" data-approves=\"false\">"));
        assert!(page.contains("id=\"accept\"") && page.contains("id=\"reject\""));
        assert!(page.contains("<script type=\"module\" src=\"/token/terms.js\"></script>"));
        assert!(page.contains("href=\"//tokens.net.test/token/1\""));
        // Nothing of the request is written into the page: the return
        // address is the script's to read and to check.
        assert!(!page.contains("exchange"), "{target}");
    }
}

#[test]
fn the_page_is_served_under_a_strict_policy_and_is_never_kept() {
    let reply = get(&chain(), "psi.net.test:8080", "/token/1/terms").unwrap();
    let policy = header(&reply, "Content-Security-Policy");
    assert_eq!(policy, content_policy("net.test:8080"));
    for part in [
        "default-src 'none';",
        "script-src 'self';",
        "connect-src 'self';",
        "frame-src supervisor.net.test:8080 vault.net.test:8080;",
        "frame-ancestors 'none';",
        "base-uri 'none';",
        "form-action 'none';",
        "object-src 'none';",
    ] {
        assert!(policy.contains(part), "{part} in {policy}");
    }
    // No script but this host's files, and none written into the page.
    assert!(
        !policy.contains("script-src 'self' ")
            && !policy.contains("unsafe-eval")
            && !policy.contains('*')
    );
    let page = text(&reply);
    assert_eq!(page.matches("<script").count(), 1);
    assert!(!page.contains(" onclick=") && !page.contains("javascript:"));
    assert_eq!(header(&reply, "Cache-Control"), "no-store");
    assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff");
    // Links to other hosts carry the port the visitor came on.
    assert!(page.contains("href=\"//tokens.net.test:8080/token/1\""));
    // Every header is one the http service lets a service's reply carry.
    for h in &reply.headers {
        assert!(
            [
                "Cache-Control",
                "Content-Security-Policy",
                "X-Content-Type-Options"
            ]
            .contains(&h.name.as_str()),
            "{}",
            h.name
        );
    }
}

#[test]
fn another_issuers_token_is_answered_with_the_right_issuers_address() {
    let chain = chain();
    // (Asked by number: a name on this host is this issuer's own token of
    // that name, or none. The link is by the token's name.)
    for (target, link) in [("/token/1/terms", "//psi.net.test:8080/token/psi/terms")] {
        let reply = get(&chain, "fee-issuer.net.test:8080", target).unwrap();
        assert_eq!(reply.status, 404, "{target}");
        let page = text(&reply);
        assert!(
            page.contains("Not this issuer's token")
                || page.contains("Not this issuer&#39;s token")
        );
        assert!(page.contains("psi (token #1) is issued by <b>psi</b>, not by <b>fee-issuer</b>."));
        assert!(
            page.contains(&format!(
                "<a data-testid=\"terms-right-issuer\" href=\"{link}\">"
            )),
            "{page}"
        );
        // No buttons and no script on a page that is not the token's.
        assert!(!page.contains("<script") && !page.contains("<button"));
    }
    // And the other way round.
    let page = text(&get(&chain, "psi.net.test", "/token/7/terms").unwrap());
    assert!(page
        .contains("fee-issuer.#7 (token #7) is issued by <b>fee-issuer</b>, not by <b>psi</b>."));
    assert!(page.contains("href=\"//fee-issuer.net.test/token/7/terms\""));
}

#[test]
fn a_name_that_is_no_tokens_is_answered_so() {
    let chain = chain();
    for (host, target, why) in [
        (
            "psi.net.test",
            "/token/99/terms",
            "There is no token with that number.",
        ),
        (
            "psi.net.test",
            "/token/dog/terms",
            "This issuer has no token of that name.",
        ),
        // Another issuer's name for its token is not this issuer's: a
        // name says a token only together with the host's account.
        (
            "fee-issuer.net.test",
            "/token/psi/terms",
            "This issuer has no token of that name.",
        ),
        (
            "psi.net.test",
            "/token/0/terms",
            "That is neither a token&#39;s number nor a token&#39;s name.",
        ),
    ] {
        let reply = get(&chain, host, target).unwrap();
        assert_eq!(reply.status, 404, "{target}");
        let page = text(&reply);
        assert!(
            page.contains("No such token") && page.contains(why),
            "{target}: {page}"
        );
        assert!(!page.contains("<script") && !page.contains("<button"));
    }
}

#[test]
fn a_token_with_powers_says_so_and_has_its_own_text_or_says_there_is_none() {
    let mut chain = chain();
    let reply = get(&chain, "fee-issuer.net.test", "/token/7/terms").unwrap();
    assert_eq!(reply.status, 200);
    let page = text(&reply);
    assert!(page.contains("<h1 data-testid=\"terms-title\">fee-issuer.#7</h1>"));
    for key in ["proxies", "take", "freeze", "cancel", "holders", "sees"] {
        assert!(
            page.contains(&format!("<li data-right=\"{key}\" data-held=\"true\">")),
            "{key}"
        );
    }
    assert!(page.contains(&escape(RUN_BY_ISSUER)));
    assert!(page.contains("<dt>In circulation</dt><dd>1,500.00</dd>"));
    assert!(page.contains("<dt>Destroyed (burned, or taken by the issuer)</dt><dd>0.50</dd>"));
    assert!(!page.contains("All that can ever be minted has been minted."));
    assert!(page.contains("data-approves=\"true\""));
    assert!(page.contains("<p class=\"muted\" data-testid=\"terms-no-text\">fee-issuer has published no text of its own for this token.</p>"));

    // The issuer's text for all of its tokens; one token's own in its place.
    chain.files.insert(
        (account!("fee-issuer"), TEXT_PATH.to_string()),
        "For every token.".to_string(),
    );
    assert!(
        text(&get(&chain, "fee-issuer.net.test", "/token/7/terms").unwrap())
            .contains("<p>For every token.</p>")
    );
    chain.files.insert(
        (account!("fee-issuer"), text_path(7)),
        "For token seven.".to_string(),
    );
    let page = text(&get(&chain, "fee-issuer.net.test", "/token/7/terms").unwrap());
    assert!(page.contains("<p>For token seven.</p>") && !page.contains("For every token."));
    // Another site's file is not this issuer's text.
    chain.files.insert(
        (account!("mallory"), TEXT_PATH.to_string()),
        "Not mine.".to_string(),
    );
    assert!(!text(&get(&chain, "psi.net.test", "/token/1/terms").unwrap()).contains("Not mine."));

    // A cancelled token: the page says so to its script too.
    chain.tokens.get_mut(&7).unwrap().cancelled = 1_800_000_000;
    let page = text(&get(&chain, "fee-issuer.net.test", "/token/7/terms").unwrap());
    assert!(page.contains("data-cancelled=\"true\"") && page.contains("has cancelled this token"));
}

#[test]
fn the_pages_files_are_served_and_every_other_request_is_left_alone() {
    let chain = chain();
    for (target, kind, part) in [
        (
            SCRIPT_PATH,
            "text/javascript",
            "import { account } from \"/common/account.js\";",
        ),
        (LOGIC_PATH, "text/javascript", "export const view"),
        (STYLE_PATH, "text/css", "color-scheme"),
    ] {
        let reply = get(&chain, "psi.net.test", target).expect(target);
        assert_eq!((reply.status, reply.contentType.as_str()), (200, kind));
        assert!(text(&reply).contains(part), "{target}");
        assert_eq!(header(&reply, "Cache-Control"), "no-cache");
        assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff");
    }
    // The script asks for nothing but this host's files and the node's shared ones.
    let script = text(&get(&chain, "psi.net.test", SCRIPT_PATH).unwrap());
    for import in script
        .lines()
        .filter(|l| l.contains("import"))
        .filter(|l| l.contains('"'))
    {
        assert!(
            import.contains("\"/common/")
                || import.contains("\"/token/")
                || import.contains("\"./terms-logic.js\""),
            "{import}"
        );
    }
    assert!(
        !script.contains("http://") && !script.contains("https://") && !script.contains("cookie")
    );

    // Anything else is the account's own server's or its site's.
    for target in [
        "/",
        "/token/terms.txt",
        "/token/7/terms.txt",
        "/graphql",
        "/token/1",
        "/common/enter",
    ] {
        assert!(get(&chain, "psi.net.test", target).is_none(), "{target}");
    }
    // Only a read; and only on a host of an account of the network.
    let mut post = HttpRequest {
        host: "psi.net.test".into(),
        method: "POST".into(),
        target: "/token/1/terms".into(),
        contentType: String::new(),
        headers: vec![],
        body: Vec::new().into(),
    };
    assert!(answer(&chain, &post).is_none());
    post.method = "HEAD".into();
    assert!(answer(&chain, &post).is_some());
    assert!(get(&chain, "net.test", "/token/1/terms").is_none());
}
