//! The wallet's words and readings, as functions: the cases of the page's
//! own unit tests (ui/src/lib/lib.test.ts) for amounts, links and names,
//! now that the logic they tested is the plugin's. (The sentences of a
//! movement and every refusal a form says are in tests/view_cases.rs.)

use tokens_client_plugin::api::{self, draft as kind, Draft};
use tokens_client_plugin::show;

#[test]
fn reads_what_a_person_types() {
    assert_eq!(show::to_units("1.5", 4), Some(15000));
    assert_eq!(show::to_units(" 1,000 ", 2), Some(100000));
    assert_eq!(show::to_units(".5", 1), Some(5));
    assert_eq!(show::to_units("7", 0), Some(7));
    assert_eq!(show::to_units("7.", 0), Some(7));
    assert_eq!(show::to_units("1,000.5", 2), Some(100050));
    assert_eq!(show::to_units("12,345,678", 0), Some(12345678));
    // ".1" and "0.1" are the same figure, everywhere.
    assert_eq!(show::to_units(".1", 4), show::to_units("0.1", 4));
    assert_eq!(show::amount_units(".1", 4), Ok(1000));
    assert_eq!(show::amount_units("0.1", 4), Ok(1000));
}

#[test]
fn never_reads_a_comma_as_anything_but_a_thousands_separator() {
    // A keyboard that writes decimals with a comma: not fifteen.
    for bad in [
        "1,5", ",5", "1,0000", "1,000,", "1000,000", "1.000,5", "1.5,000",
    ] {
        assert_eq!(show::to_units(bad, 4), None, "{bad}");
    }
    assert_eq!(show::normalize("1,5", 4), None);
    assert!(show::comma_hint("1,5")
        .unwrap()
        .contains("comma only groups thousands"));
    assert_eq!(show::comma_hint("1,000.5"), None);
    assert_eq!(show::comma_hint("1.5"), None);
    assert!(show::not_an_amount("1,5", Some(4)).contains("comma"));
    assert_eq!(
        show::not_an_amount("x", Some(4)),
        "Enter a number with at most 4 decimal places."
    );
    assert_eq!(show::not_an_amount("x", Some(0)), "Enter a whole number.");
    assert_eq!(show::not_an_amount("x", None), "Enter a number.");
    // The one refusal of a command's amount.
    assert_eq!(
        show::amount_units("1,5", 4),
        Err(show::COMMA_HINT.to_string())
    );
    assert_eq!(
        show::amount_units("0", 4),
        Err("Enter more than zero.".to_string())
    );
    assert_eq!(
        show::amount_units("x", 4),
        Err("Enter a number with at most 4 decimal places.".to_string())
    );
}

#[test]
fn reads_an_amount_for_a_token_whose_places_are_not_known() {
    assert_eq!(show::plain_amount(".1").as_deref(), Some("0.1"));
    assert_eq!(show::plain_amount("1.").as_deref(), Some("1"));
    assert_eq!(show::plain_amount(" 1,000.50 ").as_deref(), Some("1000.50"));
    assert_eq!(show::plain_amount("12").as_deref(), Some("12"));
    for bad in [".", "", "1,5", "lots"] {
        assert_eq!(show::plain_amount(bad), None, "{bad}");
    }
}

#[test]
fn refuses_what_the_token_cannot_hold() {
    for (bad, places) in [
        ("", 4),
        (".", 4),
        ("-1", 4),
        ("1e3", 4),
        ("1.23", 1),
        ("18446744073709551616", 0),
    ] {
        assert_eq!(show::to_units(bad, places), None, "{bad}");
    }
    assert_eq!(show::to_units("18446744073709551615", 0), Some(u64::MAX));
}

#[test]
fn writes_exactly_the_tokens_places_and_keeps_every_digit() {
    assert_eq!(show::from_units(15000, 4), "1.5000");
    assert_eq!(show::from_units(5, 4), "0.0005");
    assert_eq!(show::from_units(0, 2), "0.00");
    assert_eq!(show::from_units(42, 0), "42");
    assert_eq!(show::normalize("1.5", 4).as_deref(), Some("1.5000"));
    assert_eq!(show::normalize("x", 4), None);
    assert_eq!(show::largest_amount(18), "18.446744073709551615");
    assert_eq!(
        show::normalize("12345678901.12345678", 8).as_deref(),
        Some("12345678901.12345678")
    );
}

#[test]
fn formats_sums_and_recognises_zero() {
    assert_eq!(show::grouped("1234567.8900"), "1,234,567.8900");
    assert_eq!(show::grouped("999"), "999");
    assert_eq!(show::example_amount(0), "1,250");
    assert_eq!(show::example_amount(4), "1,250.5000");
    assert!(show::is_zero("0.0000"));
    assert!(!show::is_zero("0.0100"));
    assert_eq!(show::sum(["0.1000", "0.2000"], 4), "0.3000");
    assert_eq!(show::sum(["25.5000", "4.0000", "0.0001"], 4), "29.5001");
    assert_eq!(show::sum(["3", "4"], 0), "7");
    assert_eq!(show::sum([], 2), "0.00");
    // More than a double holds exactly.
    assert_eq!(
        show::sum(["9007199254740993.01", "0.01"], 2),
        "9007199254740993.02"
    );
    // A memo is counted in bytes.
    assert_eq!(show::memo_problem(&"é".repeat(40)), None);
    assert!(show::memo_problem(&"é".repeat(41)).is_some());
    assert_eq!(show::days_text(1), "1 day");
    assert_eq!(show::days_text(30), "30 days");
}

#[test]
fn names_a_token_by_its_issuers_name_and_knows_what_may_be_typed_for_one() {
    // THE ONE RULE (`api::TokenInfo::label`): the token's issuer's name
    // of it, whole and as it is given (never put in capitals here).
    let token = |label: &str| api::TokenInfo {
        id: 4,
        label: label.into(),
        ..Default::default()
    };
    assert_eq!(
        show::name_of(&token("bridge-a.btc-main")),
        "bridge-a.btc-main"
    );
    assert_eq!(show::name_of(&token("alice.gold")), "alice.gold");
    assert_eq!(show::name_of(&token("alice.#4")), "alice.#4");
    // A token nothing is known of: its number.
    assert_eq!(show::name_of(&token("")), "Token #4");
    assert_eq!(show::unknown_token(2), "Token #2");
    // What an issuer may call its token, as typed: capitals are read as
    // small letters, and the name is the text's exact code.
    let code = |text: &str| tokens_core::name::TokenName::parse(text).unwrap();
    assert_eq!(show::issuer_token_name(" gold "), Ok(code("gold")));
    assert_eq!(show::issuer_token_name("GOLD"), Ok(code("gold")));
    assert_eq!(show::issuer_token_name("a1"), Ok(code("a1")));
    assert_eq!(
        show::issuer_token_name("usd-savings"),
        Ok(code("usd-savings"))
    );
    // The code sent is the SDK's code of the same text.
    assert_eq!(
        code("usd-savings").number(),
        psibase::services::token_types::TokenName::from_exact("usd-savings")
            .unwrap()
            .value
    );
    // A text of a bad form: the rule, in words.
    for bad in [
        "",
        "1a",
        "-a",
        "a.b",
        "a b",
        "a_b",
        "a--b",
        "abcdefghijklmnopqrs",
    ] {
        assert_eq!(
            show::issuer_token_name(bad),
            Err("A token's name is 1 to 18 letters, digits and hyphens, starting with a letter, with no two hyphens together."),
            "{bad}"
        );
    }
    // A well-formed text whose code needs more than 64 bits.
    // (18 characters can fit: a name's code is shorter where its letters
    // are common ones or run on.)
    assert!(show::issuer_token_name("zzzzzzzzzzzzzzzzzz").is_ok());
    for long in ["q9q9q9q9q9q9q9q9q9", "qz9qz9qz9qz9", "aaaaaaaaaaaaaaaaaa"] {
        assert!(
            psibase::services::token_types::TokenName::from_exact(long).is_none(),
            "{long}"
        );
        assert_eq!(
            show::issuer_token_name(long),
            Err("That name is too long to store: a name is kept in 64 bits, and this one needs more. Try a shorter one."),
            "{long}"
        );
    }
    // WHAT MAY BE TYPED FOR A TOKEN: what it is called, or its number.
    // One word is the token of that name issued by the account of that
    // name; capitals are read as small letters.
    for ok in [
        "psi",
        "PSI",
        " psi ",
        "ab",
        "cf3",
        "mybank.usd-savings",
        "alice.gold",
        "Alice.Gold",
        "bridge-a.btc-main",
        "alice.#3",
        "3",
        "#3",
    ] {
        assert!(show::is_token_name(ok), "{ok}");
    }
    for bad in [
        "",
        "0",
        "#0",
        "alice.#0",
        "alice.",
        ".gold",
        "not a name",
        "#cfe",
        "1abc",
        "alice.1abc",
        "alice.a--b",
        "alice.abcdefghijklmnopqrs",
        // (A well-formed name whose code does not fit 64 bits.)
        "alice.q9q9q9q9q9q9q9q9q9",
    ] {
        assert!(!show::is_token_name(bad), "{bad}");
    }
    // The same reading, as what the plugin looks up.
    use tokens_core::name::Typed;
    let named = |issuer: &str, name: &str| Typed::Named {
        issuer: issuer.to_string(),
        name: code(name),
    };
    let read = |text: &str| tokens_client_plugin::logic::token_name(text).ok();
    assert_eq!(read("psi"), Some(named("psi", "psi")));
    assert_eq!(read("PSI"), Some(named("psi", "psi")));
    assert_eq!(
        read("mybank.usd-savings"),
        Some(named("mybank", "usd-savings"))
    );
    let number = |id: u32, issuer: Option<&str>| Typed::Number {
        id,
        issuer: issuer.map(str::to_string),
    };
    assert_eq!(read("alice.#3"), Some(number(3, Some("alice"))));
    assert_eq!(read("3"), Some(number(3, None)));
    assert_eq!(read("#3"), Some(number(3, None)));
    assert_eq!(read("not a name"), None);
    for name in [
        "alice",
        "a-1",
        "abcdefghijklmnopqrs",
        "abcdefghijklmnopqrstuvwx",
    ] {
        assert!(show::is_account(name), "{name}");
    }
    for bad in [
        "",
        "Alice",
        "-a",
        "a-",
        "a--b",
        "abcdefghijklmnopqrstuvwxy",
        "alice+1",
        "#ozfpdizuzqoya",
    ] {
        assert!(!show::is_account(bad), "{bad}");
    }
}

const ROOT: &str = "psibase.localhost:8080";

#[test]
fn a_payment_request_link_round_trips() {
    let asked = Draft {
        account: "alice".into(),
        token: 3,
        amount: "1.50".into(),
        memo: "lunch & coffee".into(),
        ..Draft::of(kind::SEND)
    };
    let link = show::link_to(&asked).unwrap();
    assert_eq!(
        link,
        "/send?to=alice&token=3&amount=1.50&memo=lunch+%26+coffee"
    );
    let (route, query) = link.split_once('?').unwrap();
    let read = show::link(route, query, ROOT);
    assert_eq!(
        (read.what.as_str(), read.problem.as_str()),
        (api::link::SEND, "")
    );
    assert_eq!(
        read.draft,
        Draft {
            token_text: "3".into(),
            ..asked
        }
    );
}

#[test]
fn a_link_keeps_only_what_has_the_right_form() {
    let amount = |text: &str| {
        show::link("/send", &format!("amount={text}"), ROOT)
            .draft
            .amount
    };
    assert_eq!(amount(".1"), "0.1");
    assert_eq!(amount(".0500"), "0.0500");
    assert_eq!(amount("0.1"), "0.1");
    assert_eq!(amount("12"), "12");
    // Not amounts: a point alone, nothing after the point, two points.
    for bad in [".", "1.", "1..2", ".1.2"] {
        assert_eq!(amount(bad), "", "{bad}");
    }
    let nothing = Draft::of(kind::SEND);
    assert_eq!(
        show::link(
            "/send",
            &format!(
                "to=Not+An+Account&token=-1&amount=lots&memo={}",
                "x".repeat(81)
            ),
            ROOT
        )
        .draft,
        nothing
    );
    assert_eq!(show::link("/send", "token=0", ROOT).draft, nothing);
}

#[test]
fn an_invoice_says_who_is_paid_which_token_how_much_and_what_for() {
    let got = show::link(
        "/invoice",
        "to=storeapp&token=3&amount=12.50&memo=order+17",
        ROOT,
    );
    assert_eq!(
        (got.what.as_str(), got.problem.as_str()),
        (api::link::INVOICE, "")
    );
    assert_eq!(
        (
            got.draft.account.as_str(),
            got.draft.token,
            got.draft.amount.as_str(),
            got.draft.memo.as_str()
        ),
        ("storeapp", 3, "12.50", "order 17")
    );
    let problem = |query: &str| show::link("/invoice", query, ROOT).problem;
    assert_eq!(
        problem("token=3&amount=1"),
        "It does not say who is to be paid."
    );
    assert_eq!(
        problem("to=NOT+AN+ACCOUNT&token=3&amount=1"),
        "It does not say who is to be paid."
    );
    assert_eq!(
        problem("to=storeapp&amount=1"),
        "It does not say which token."
    );
    for query in [
        "to=storeapp&token=3",
        "to=storeapp&token=3&amount=0.00",
        "to=storeapp&token=3&amount=-5",
    ] {
        assert_eq!(problem(query), "It does not say how much.", "{query}");
    }
}

#[test]
fn the_way_back_is_followed_only_to_the_site_of_the_account_that_is_paid() {
    let back = |address: &str| {
        let got = show::link(
            "/invoice",
            &format!(
                "to=storeapp&token=3&amount=1&return={}",
                show::percent_encode(address)
            ),
            ROOT,
        );
        assert_eq!(got.problem, "", "{address}");
        (got.back, got.back_refused)
    };
    let ok = format!("https://storeapp.{ROOT}/thanks?order=17");
    assert_eq!(back(&ok), (ok, false));
    for elsewhere in [
        format!("https://otherapp.{ROOT}/thanks"), // another app of this network
        format!("https://storeapp.{ROOT}.evil.example/thanks"), // the name inside another site's
        format!("https://evil.example/?x=storeapp.{ROOT}"),
        format!("http://storeapp.{ROOT}/thanks"), // not https
        format!("https://{ROOT}/thanks"),         // the network's own page
        format!("https://storeapp.{ROOT}@evil.example/thanks"), // a user name that looks like the host
        format!("https://evil.example\\@storeapp.{ROOT}/thanks"), // a backslash a browser reads as a slash
        format!("https://storeapp.{ROOT}\\.evil.example/"),
        "javascript:alert(1)".to_string(),
        "/thanks".to_string(),
        "not an address".to_string(),
    ] {
        assert_eq!(back(&elsewhere), (String::new(), true), "{elsewhere}");
    }
    // With no root (a view that has no address) nothing is followed.
    assert_eq!(
        show::return_of(&format!("https://storeapp.{ROOT}/thanks"), "storeapp", "").0,
        ""
    );
    // A site's bare address is its first page.
    assert_eq!(
        show::return_of(&format!("https://storeapp.{ROOT}"), "storeapp", ROOT).0,
        format!("https://storeapp.{ROOT}/")
    );
    // On the way back the wallet says what the user did, and keeps what
    // the app put in the address.
    assert_eq!(
        show::link_back("https://storeapp.x/thanks?order=17", "paid"),
        "https://storeapp.x/thanks?order=17&status=paid"
    );
    assert_eq!(
        show::link_back("https://storeapp.x/thanks?status=paid", "declined"),
        "https://storeapp.x/thanks?status=declined"
    );
    assert_eq!(
        show::link_back(&format!("https://exchange.{ROOT}/market/7"), "deposited"),
        format!("https://exchange.{ROOT}/market/7?status=deposited")
    );
    assert_eq!(
        show::link_back("https://a.x/p?tab=pay#top", "allowed"),
        "https://a.x/p?tab=pay&status=allowed#top"
    );
}

#[test]
fn a_permission_request_says_everything_or_is_not_one() {
    const ALL: &str = "app=storeapp&token=3&each=5.00&total=50&days=30";
    let read = |query: &str| show::link("/permission-request", query, ROOT);
    let got = read(&format!("{ALL}&user=alice"));
    assert_eq!(
        (got.what.as_str(), got.problem.as_str(), got.user.as_str()),
        (api::link::PERMISSION, "", "alice")
    );
    let d = &got.draft;
    assert_eq!(
        (
            d.kind.as_str(),
            d.account.as_str(),
            d.token,
            d.each.as_str(),
            d.total.as_str(),
            d.days.as_str()
        ),
        (kind::ALLOW, "storeapp", 3, "5.00", "50", "30")
    );
    let without = |name: &str| {
        read(
            &ALL.split('&')
                .filter(|part| !part.starts_with(&format!("{name}=")))
                .collect::<Vec<_>>()
                .join("&"),
        )
        .problem
    };
    assert_eq!(without("app"), "It does not say which app asks.");
    assert_eq!(
        read(&ALL.replace("storeapp", "Store+App")).problem,
        "It does not say which app asks."
    );
    assert_eq!(without("token"), "It does not say which token.");
    assert_eq!(
        without("each"),
        "It does not say how much one payment may be."
    );
    assert_eq!(
        without("total"),
        "It does not say how much may be taken in all."
    );
    for total in ["0", "0.00", "-5", "lots", "1e9"] {
        assert_eq!(
            read(&ALL.replace("total=50", &format!("total={total}"))).problem,
            "It does not say how much may be taken in all.",
            "{total}"
        );
    }
    for days in ["", "0", "367", "1000", "30.5", "-1", "many"] {
        assert_eq!(
            read(&ALL.replace("days=30", &format!("days={days}"))).problem,
            "It does not say over how many days, from 1 to 366.",
            "{days}"
        );
    }
    assert_eq!(read(&ALL.replace("days=30", "days=366")).draft.days, "366");
    assert_eq!(
        read(&format!("{ALL}&user=NOT+ONE")).problem,
        "It does not say whose account it asks about."
    );
    // Back only to the site of the app that asks.
    let back = |address: &str| read(&format!("{ALL}&return={}", show::percent_encode(address)));
    assert_eq!(
        back(&format!("https://storeapp.{ROOT}/account")).back,
        format!("https://storeapp.{ROOT}/account")
    );
    for elsewhere in [
        format!("https://otherapp.{ROOT}/account"),
        format!("https://storeapp.{ROOT}.evil.example/"),
        format!("http://storeapp.{ROOT}/account"),
        "javascript:alert(1)".to_string(),
    ] {
        let got = back(&elsewhere);
        assert_eq!(
            (got.back.as_str(), got.back_refused),
            ("", true),
            "{elsewhere}"
        );
    }
}

#[test]
fn a_deposit_or_withdrawal_link_says_which_holding_and_nothing_else_is_read() {
    let read = |query: &str| show::link("/deposit", query, ROOT);
    let got = read("custodian=exchange&kind=16&token=3&amount=12.50");
    let d = &got.draft;
    assert_eq!(
        (
            got.what.as_str(),
            d.kind.as_str(),
            d.account.as_str(),
            d.type_text.as_str(),
            d.token,
            d.amount.as_str()
        ),
        (
            api::link::DEPOSIT,
            kind::DEPOSIT,
            "exchange",
            "16",
            3,
            "12.50"
        )
    );
    // Without an amount the user types one.
    let bare = show::link("/withdraw", "custodian=exchange&kind=255&token=3", ROOT);
    assert_eq!(
        (
            bare.draft.kind.as_str(),
            bare.draft.type_text.as_str(),
            bare.draft.token,
            bare.draft.amount.as_str()
        ),
        (kind::WITHDRAW, "255", 3, "")
    );
    // An amount that is not one is dropped, not shown.
    assert_eq!(
        read("custodian=exchange&kind=16&token=3&amount=1e9")
            .draft
            .amount,
        ""
    );
    // No memo, no tag, nobody else to hold it for.
    let got = read(
        "custodian=exchange&kind=16&token=3&memo=hello&tag=161&beneficiary=mallory&to=mallory",
    );
    let fixed = Some(
        ["token", "account", "type", "memo"]
            .map(String::from)
            .to_vec(),
    );
    assert_eq!(
        got.draft,
        Draft {
            account: "exchange".into(),
            type_text: "16".into(),
            token: 3,
            token_text: "3".into(),
            fixed,
            ..Draft::of(kind::DEPOSIT)
        }
    );
    assert_eq!(
        read("kind=16&token=3").problem,
        "It does not say who holds it."
    );
    assert_eq!(
        read("custodian=NOT+AN+ACCOUNT&kind=16&token=3").problem,
        "It does not say who holds it."
    );
    for kind_ in ["", "x", "016", "256", "1000", "-1", "16.0"] {
        assert_eq!(
            read(&format!("custodian=exchange&kind={kind_}&token=3")).problem,
            "It does not say in which of its holdings.",
            "{kind_}"
        );
    }
    assert_eq!(
        read("custodian=exchange&kind=16").problem,
        "It does not say which token."
    );
    // The token rule's own kinds: a transfer that waits, unissued,
    // retired, anything below a keeper's types.
    for kind_ in [0, 1, 2, 3, 15] {
        assert!(
            read(&format!("custodian=exchange&kind={kind_}&token=3"))
                .problem
                .contains("not a custodian's"),
            "{kind_}"
        );
    }
    // The wallet's own list links by the same address it reads.
    let link = show::link_to(&Draft {
        account: "exchange".into(),
        type_text: "16".into(),
        token: 3,
        ..Draft::of(kind::WITHDRAW)
    })
    .unwrap();
    assert_eq!(link, "/withdraw?custodian=exchange&kind=16&token=3");
    let again = show::link("/withdraw", link.split_once('?').unwrap().1, ROOT);
    assert_eq!(
        (
            again.draft.account.as_str(),
            again.draft.type_text.as_str(),
            again.draft.token
        ),
        ("exchange", "16", 3)
    );
    // Back only to the keeper's own site.
    let back = |address: &str| {
        read(&format!(
            "custodian=exchange&kind=16&token=3&return={}",
            show::percent_encode(address)
        ))
    };
    assert_eq!(
        back(&format!("https://exchange.{ROOT}/market/7")).back,
        format!("https://exchange.{ROOT}/market/7")
    );
    for elsewhere in [
        format!("https://otherapp.{ROOT}/market/7"),
        format!("https://exchange.{ROOT}.evil.example/"),
        format!("http://exchange.{ROOT}/"),
        "javascript:alert(1)".to_string(),
        "/market/7".to_string(),
    ] {
        let got = back(&elsewhere);
        assert_eq!(
            (got.back.as_str(), got.back_refused),
            ("", true),
            "{elsewhere}"
        );
    }
}

#[test]
fn an_account_has_one_fixed_route() {
    let own = api::Address::own("alice");
    assert_eq!(show::route("alice", 3, &own), "/token/3/alice/0");
    assert_eq!(
        show::route("alice", 3, &api::Address::held("exchange", "alice", 16)),
        "/token/3/exchange/16"
    );
    // An app's tag is its number, whatever word it is the code of (3 is
    // "ends5"'s code, 8 is "arerd"'s): an exchange's market 3, an
    // escrow's ticket 8.
    let market = api::Address {
        tag: 3,
        ..api::Address::held("exchange", "alice", 16)
    };
    assert_eq!(show::route("alice", 3, &market), "/token/3/exchange/16/3");
    let ticket = api::Address {
        tag: 8,
        ..api::Address::held("escrow", "alice", 20)
    };
    assert_eq!(show::route("alice", 3, &ticket), "/token/3/escrow/20/8");
    // THE TYPE'S NUMBER IS NOT IN THE NAME (it is a mark of the row): an
    // app's numbering is nothing a person reads.
    assert_eq!(show::holding_name(&market, &[]), "Holding 3");
    assert_eq!(
        show::type_mark(&market).map(|mark| mark.text),
        Some("Account type 16".to_string())
    );
    // Where its keeper's plugin named the kind, it is called that; a
    // name for another kind names nothing here.
    let kind = |kind: u8, name: &str| psibase_client_plugin::account_kinds::AccountKind {
        kind,
        name: name.to_string(),
    };
    assert_eq!(
        show::holding_name(&market, &[kind(17, "Savings"), kind(16, "Trading balance")]),
        "Trading balance 3"
    );
    assert_eq!(
        show::holding_name(&market, &[kind(17, "Savings")]),
        "Holding 3"
    );
    let untagged = api::Address::held("exchange", "alice", 16);
    assert_eq!(
        show::holding_name(&untagged, &[kind(16, "Trading balance")]),
        "Trading balance"
    );
    assert_eq!(show::holding_name(&untagged, &[]), "Holding");
    // An escrow of no type has no type to say.
    assert_eq!(
        show::type_mark(&api::Address::held("exchange", "alice", 0)),
        None
    );
    let named = api::Address {
        tag: api::tag_of_name("rainy-day").unwrap(),
        kind: 16,
        ..own.clone()
    };
    assert_eq!(
        show::route("alice", 1, &named),
        "/token/1/alice/16/rainy-day"
    );
    // A tag that is no name's code: its decimal digits, never hex. One above
    // 2^53 (a number a page must not round).
    let numbered = api::Address {
        tag: 0x9f86_d081_884c_7d65,
        kind: 17,
        ..own
    };
    assert_eq!(
        show::route("alice", 1, &numbered),
        "/token/1/alice/17/11495104353665842533"
    );
}

#[test]
fn liveness_is_said_from_what_was_heard_and_when() {
    let live = show::liveness(api::sync::LIVE, "", 120, 120, 36_001_000, 36_002_000);
    assert_eq!(
        (live.state.as_str(), live.label.as_str(), live.text.as_str()),
        (
            api::live::LIVE,
            "Live",
            "Live · head block 120 · heard 10:00:01 UTC"
        )
    );
    // Open, and silent for longer than a stall.
    let silent = show::liveness(
        api::sync::LIVE,
        "",
        120,
        120,
        36_001_000,
        36_001_000 + api::live::STALL_MS + 1,
    );
    assert_eq!(
        (silent.state.as_str(), silent.label.as_str()),
        (api::live::SILENT, "Stalled")
    );
    assert!(
        silent.text.contains("no news since 10:00:01 UTC")
            && silent.text.contains("open and silent")
    );
    // Ended, a snapshot, refused, and before the first answer.
    let ended = show::liveness(
        api::sync::STALE,
        "the connection was lost",
        120,
        118,
        36_001_000,
        36_002_000,
    );
    assert_eq!(
        (ended.state.as_str(), ended.label.as_str()),
        (api::live::ENDED, "Reconnecting")
    );
    assert!(ended
        .text
        .contains("as of block 118, NOT current: the connection was lost"));
    assert_eq!(
        show::liveness(api::sync::ANSWERED, "busy", 120, 120, 1, 2).label,
        "Not live"
    );
    assert!(show::liveness(api::sync::FAILED, "refused", 0, 0, 0, 2)
        .text
        .contains("cannot be read now: refused"));
    assert_eq!(
        show::liveness(api::sync::STARTING, "", 0, 0, 0, 2).label,
        "Connecting"
    );
    assert_eq!(
        show::receipt_text("Sent 5.0000 psi to @bob", Some(12)),
        "Sent 5.0000 psi to @bob: applied in block 12"
    );
    // Applied, and the host named no block (`host::Applied::block` is optional).
    assert_eq!(show::receipt_text("Saved", None), "Saved: applied");
    assert_eq!(show::receipt_text("Saved", Some(0)), "Saved: applied");
    // Not known to be applied is never "applied".
    // A send's ending is its own; every other verb's is "trying again".
    let not_known = show::not_known_text("Sent 5.0000 psi to @bob", true);
    assert_eq!(not_known, "Sent 5.0000 psi to @bob; it is not known whether it was applied. Look at the token's activity before sending it again.");
    assert_eq!(
        show::not_known_text("Deposited 5.0000 psi with @exchange", false),
        "Deposited 5.0000 psi with @exchange; it is not known whether it was applied. Look at the token's activity before trying again."
    );
    assert!(not_known.contains(tokens_client_plugin::api::NOT_KNOWN));
    assert_eq!(
        show::waiting_text("Sent 5.0000 psi to @bob"),
        "Sent 5.0000 psi to @bob; waiting to hear that it was applied"
    );
}

/// Everything a view may draw of a link: the record `link` answers, and
/// the form of its draft.
fn drawn(linked: &api::Linked) -> String {
    use tokens_client_plugin::ticket::{self, Context};
    let psi = api::TokenInfo {
        id: 3,
        label: "alice.cfe".into(),
        precision: 2,
        ..Default::default()
    };
    let ctx = Context {
        user: "alice".into(),
        token: Some(psi),
        balance: Some("100.00".into()),
        basis: Some(120),
        ..Context::default()
    };
    format!(
        "{}\n{}",
        psio::to_json(linked),
        psio::to_json(&ticket::form(&linked.draft, &ctx))
    )
}

#[test]
fn nothing_of_a_return_address_that_is_refused_reaches_what_a_view_draws() {
    // Text chosen by whoever wrote the link: an address made to read as a
    // sentence, markup, a script. Each is refused; none of it is in the
    // record a view shows, in what the record says, or in the form.
    const MARK: &str = "zq9731";
    let hostile = [
        format!("https://evil.example/{MARK}/Your+wallet+is+locked.+Call+555-0100"),
        format!("javascript:alert('{MARK}')"),
        format!("<script>{MARK}</script>"),
        format!("{MARK} is where you go next, press Pay to continue"),
        format!("https://storeapp.{ROOT}.{MARK}.example/thanks"),
        format!("https://storeapp.{ROOT}@{MARK}.example/"),
        format!("http://storeapp.{ROOT}/{MARK}"),
        format!("https://storeapp.{ROOT} /{MARK}"),
        format!("https://otherapp.{ROOT}/{MARK}"),
        "x".repeat(150) + MARK,
    ];
    let links = [
        ("/invoice", "to=storeapp&token=3&amount=1", "storeapp"),
        (
            "/permission-request",
            "app=storeapp&token=3&each=5.00&total=50&days=30",
            "storeapp",
        ),
        ("/deposit", "custodian=exchange&kind=16&token=3", "exchange"),
        (
            "/withdraw",
            "custodian=exchange&kind=16&token=3",
            "exchange",
        ),
    ];
    for address in &hostile {
        for (route, query, of) in links {
            let got = show::link(
                route,
                &format!("{query}&return={}", show::percent_encode(address)),
                ROOT,
            );
            assert_eq!(
                (got.problem.as_str(), got.back.as_str(), got.back_refused),
                ("", "", true),
                "{route} {address}"
            );
            assert_eq!(
                got.back_note,
                format!("It asked to send you on to another address afterwards. That address is not the site of @{of}, so you will stay in your wallet."),
                "the sentence names the app the link is of, and nothing else"
            );
            assert_eq!(got.names, [of]);
            let all = drawn(&got);
            assert!(
                !all.contains(MARK) && !all.contains("evil") && !all.contains("script"),
                "{route} {address}: {all}"
            );
            // The same with the sentence about whose account is asked about.
            let all = drawn(&show::asked_as(got, "alice"));
            assert!(!all.contains(MARK), "{route} {address}: {all}");
        }
    }
    // A return that is followed is the app's own site; none: said too.
    let followed = show::link(
        "/invoice",
        &format!(
            "to=storeapp&token=3&amount=1&return={}",
            show::percent_encode(&format!("https://storeapp.{ROOT}/thanks"))
        ),
        ROOT,
    );
    assert_eq!(
        (followed.back_note.as_str(), followed.back_refused),
        ("Afterwards you go back to @storeapp.", false)
    );
    assert_eq!(
        show::link("/invoice", "to=storeapp&token=3&amount=1", ROOT).back_note,
        "Afterwards you stay in your wallet."
    );
    // A plain /send link asks to go nowhere and says nothing of it; nor does a link with a problem.
    assert_eq!(
        show::link("/send", &format!("to=bob&return={MARK}"), ROOT).back_note,
        ""
    );
    assert_eq!(
        show::link("/invoice", &format!("to=storeapp&return={MARK}"), ROOT).back_note,
        ""
    );
}

#[test]
fn every_page_of_the_wallets_is_an_address_it_reads() {
    // ui/src/router.tsx, route by route.
    let what = |route: &str| {
        let got = show::link(route, "", ROOT);
        (got.what, got.problem)
    };
    for (route, is) in [
        ("/", api::link::HOME),
        ("", api::link::HOME),
        ("/send", api::link::SEND),
        ("/receive", api::link::RECEIVE),
        ("/receive/", api::link::RECEIVE),
        ("/request", api::link::REQUEST),
        ("/history", api::link::HISTORY),
        ("/settings", api::link::SETTINGS),
        ("/issuer", api::link::ISSUER),
        ("/token/3", api::link::TOKEN),
    ] {
        assert_eq!(what(route), (is.to_string(), String::new()), "{route}");
    }
    // Those that ask for something say what is missing.
    for (route, is) in [
        ("/invoice", api::link::INVOICE),
        ("/deposit", api::link::DEPOSIT),
        ("/withdraw", api::link::WITHDRAW),
        ("/permission-request", api::link::PERMISSION),
    ] {
        let (kind_, problem) = what(route);
        assert!(kind_ == is && !problem.is_empty(), "{route}");
    }
    // A token's screen, by its number; an account's own route (what
    // `accounts` answers as `route`) is its token's screen.
    assert_eq!(show::link("/token/3", "", ROOT).draft.token, 3);
    assert_eq!(show::link("/token/3/exchange/16", "", ROOT).draft.token, 3);
    // Or by what it is called, IN THE QUERY (`/token?token=`): a label, in
    // either case, kept as its text in small letters with no number (the
    // form finds the token by it). A number there is the number.
    assert_eq!(show::link("/token", "token=3", ROOT).draft.token, 3);
    for (query, text) in [
        ("token=psi", "psi"),
        ("token=PSI", "psi"),
        ("token=mybank.usd-savings", "mybank.usd-savings"),
        ("token=alice.%233", "alice.#3"),
        ("token=%233", "#3"),
    ] {
        let got = show::link("/token", query, ROOT);
        assert_eq!(
            (
                got.what.as_str(),
                got.problem.as_str(),
                got.draft.token,
                got.draft.token_text.as_str()
            ),
            (api::link::TOKEN, "", 0, text),
            "{query}"
        );
    }
    // NEVER IN THE PATH: a label has a dot wherever it is `issuer.name`,
    // and a site answers such a path as a file's, so the address could
    // not be opened. A path names a token by its number.
    for route in [
        "/token/psi",
        "/token/mybank.usd-savings",
        "/token/alice.#3",
        "/token/#3",
    ] {
        assert_eq!(
            what(route),
            (
                api::link::TOKEN.to_string(),
                "It does not say which token.".to_string()
            ),
            "{route}"
        );
    }
    // In a query the token is percent-decoded: `token=alice.%233`.
    for (query, id, text) in [
        ("to=bob&token=psi", 0, "psi"),
        ("to=bob&token=alice.%233", 0, "alice.#3"),
        ("to=bob&token=Mybank.USD-savings", 0, "mybank.usd-savings"),
        ("to=bob&token=3", 3, "3"),
        // Names no token: nothing is kept, and the payer picks one.
        ("to=bob&token=a--b", 0, ""),
        ("to=bob&token=two words", 0, ""),
        ("to=bob&token=007", 0, ""),
    ] {
        let got = show::link("/send", query, ROOT);
        assert_eq!(
            (got.draft.token, got.draft.token_text.as_str()),
            (id, text),
            "{query}"
        );
    }
    // What is no token's name or number says so.
    for route in ["/token/a--b", "/token/two words", "/token/0", "/token/007"] {
        assert_eq!(
            what(route),
            (
                api::link::TOKEN.to_string(),
                "It does not say which token.".to_string()
            ),
            "{route}"
        );
    }
    for query in ["", "token=", "token=a--b", "token=007", "name=psi"] {
        let got = show::link("/token", query, ROOT);
        assert_eq!(
            (got.what.as_str(), got.problem.as_str()),
            (api::link::TOKEN, "It does not say which token."),
            "{query}"
        );
    }
    // Not a page (the page's router shows its first screen for these).
    for route in ["/nowhere", "/sendx", "/receive/more", "send"] {
        assert_eq!(
            what(route),
            (String::new(), show::NOT_A_LINK.to_string()),
            "{route}"
        );
    }
}

#[test]
fn a_link_that_asks_for_a_payment_fixes_what_it_asks() {
    use tokens_client_plugin::ticket::{self, Context};
    let token = api::TokenInfo {
        id: 3,
        label: "alice.cfe".into(),
        precision: 2,
        ..Default::default()
    };
    let ctx = Context {
        user: "alice".into(),
        token: Some(token),
        balance: Some("100.00".into()),
        basis: Some(120),
        ..Context::default()
    };
    let fixed = |form: &api::Form| {
        form.fields
            .iter()
            .filter(|f| f.fixed == Some(true))
            .map(|f| f.name.clone())
            .collect::<Vec<_>>()
    };
    // An invoice: who, how much, of what and what for are the asker's.
    let invoice = show::link(
        "/invoice",
        "to=storeapp&token=3&amount=12.5&memo=order+17",
        ROOT,
    );
    let form = ticket::form(&invoice.draft, &ctx);
    assert_eq!(fixed(&form), ["account", "amount", "token", "memo"]);
    assert_eq!(form.fields.len(), 4, "nothing of it is left to type");
    assert_eq!(
        (
            form.title.as_str(),
            form.asks.as_deref(),
            form.action.as_str(),
            form.decline.as_deref(),
            form.ready
        ),
        (
            "Payment request",
            Some("@storeapp asks you to pay. Nothing is sent until you press Pay."),
            "Pay 12.50 alice.cfe",
            Some("Decline"),
            true
        )
    );
    assert_eq!(
        (
            form.doing.as_str(),
            form.done.as_str(),
            form.failed.as_str()
        ),
        ("Paying", "Paid", "Could not pay")
    );
    assert_eq!(form.names, ["storeapp"]);
    // What cannot be paid as asked is said of the request: the user cannot type it right.
    let problem = |query: &str, ctx: &Context| {
        ticket::refusal(&ticket::form(
            &show::link("/invoice", query, ROOT).draft,
            ctx,
        ))
        .unwrap_or_default()
    };
    assert_eq!(
        problem("to=alice&token=3&amount=1", &ctx),
        "To: It asks you to pay yourself."
    );
    assert_eq!(
        problem("to=storeapp&token=3&amount=1.234", &ctx),
        "Amount: alice.cfe has 2 decimal places, and the amount asked has more."
    );
    assert_eq!(
        problem("to=storeapp&token=3&amount=100.01", &ctx),
        "Amount: You have 100.00 alice.cfe as of block 120, which is less than it asks."
    );
    assert_eq!(
        problem(
            "to=storeapp&token=3&amount=1",
            &Context {
                balance: Some("0.00".into()),
                ..ctx.clone()
            }
        ),
        "Token: You have no alice.cfe as of block 120."
    );
    assert_eq!(
        problem(
            "to=storeapp&token=3&amount=100.01",
            &Context {
                basis: None,
                ..ctx.clone()
            }
        ),
        "",
        "without a basis the chain decides"
    );
    // A permission request: the app, the token and the three limits.
    let asked = show::link(
        "/permission-request",
        "app=storeapp&token=3&each=5.00&total=50&days=30",
        ROOT,
    );
    let form = ticket::form(&asked.draft, &ctx);
    assert_eq!(fixed(&form), ["account", "token", "each", "total", "days"]);
    assert_eq!(form.fields.len(), 5);
    assert_eq!(
        (form.title.as_str(), form.asks.as_deref(), form.action.as_str(), form.decline.as_deref(), form.ready),
        (
            "Payments without asking",
            Some("@storeapp asks to take payments from your balance without asking you each time. Nothing is allowed until you press Allow."),
            "Allow",
            Some("Decline"),
            true
        )
    );
    let problem = |query: &str| {
        ticket::refusal(&ticket::form(
            &show::link("/permission-request", query, ROOT).draft,
            &ctx,
        ))
        .unwrap_or_default()
    };
    assert_eq!(
        problem("app=alice&token=3&each=5.00&total=50&days=30"),
        "App: It asks for payments to your own account."
    );
    assert_eq!(
        problem("app=storeapp&token=3&each=5.00&total=4&days=30"),
        "It asks for less in all than for one payment."
    );
    assert_eq!(
        problem("app=storeapp&token=3&each=5.001&total=50&days=30"),
        "Each: alice.cfe has 2 decimal places, and an amount asked has more."
    );
    // About another account than the one signed in: said, with the names.
    let other = show::asked_as(
        show::link(
            "/permission-request",
            "app=storeapp&token=3&each=5.00&total=50&days=30&user=bob",
            ROOT,
        ),
        "alice",
    );
    assert_eq!(other.user_note, "@storeapp asked as @bob, and this wallet is @alice. A permission given here would be @alice's, which is not who @storeapp would take payments from.");
    assert_eq!(other.names, ["storeapp", "bob", "alice"]);
    assert_eq!(
        show::asked_as(
            show::link(
                "/permission-request",
                "app=storeapp&token=3&each=5.00&total=50&days=30&user=alice",
                ROOT
            ),
            "alice"
        )
        .user_note,
        ""
    );
    // A keeper's link: who holds it, in which holding and which token are
    // fixed, and there is no memo or tag to add; how much is the user's.
    let terms = |held: &str| {
        Some(Ok(api::CustodyTerms {
            takes_deposits: true,
            withdrawable: true,
            whole_only: false,
            opened: true,
            held: held.into(),
            block: 120,
            frozen: false,
        }))
    };
    let ctx = Context {
        custody: terms("12.50"),
        ..ctx
    };
    for (route, names, asks, action) in [
        ("/deposit", ["token", "account", "type", "memo"], "Move some of your balance into what @exchange holds for you. Check who will hold it and how much: nothing moves until you press Deposit.", "Deposit"),
        ("/withdraw", ["token", "account", "type", "tag"], "Take back into your balance what @exchange holds for you. Nothing moves until you press Withdraw.", "Withdraw"),
    ] {
        let asked = show::link(route, "custodian=exchange&kind=16&token=3&amount=2.5", ROOT);
        let form = ticket::form(&asked.draft, &ctx);
        assert_eq!(fixed(&form), names, "{route}");
        let amount = form.fields.iter().find(|f| f.name == "amount").unwrap();
        assert_eq!((amount.fixed, amount.value.as_str()), (None, "2.5"), "the amount a link names fills the field in, and stays the user's");
        assert_eq!((form.asks.as_deref(), form.action.as_str(), form.decline.as_deref(), form.ready), (Some(asks), action, Some("Cancel"), true), "{route}");
    }
    // An ordinary form fixes nothing and has no such words.
    let plain = ticket::form(
        &Draft {
            account: "bob".into(),
            amount: "1".into(),
            token: 3,
            ..Draft::of(kind::SEND)
        },
        &ctx,
    );
    assert!(
        plain.fields.iter().all(|f| f.fixed.is_none())
            && plain.asks.is_none()
            && plain.decline.is_none()
            && plain.title == "Send"
            && plain.action == "Send"
    );
    // A plain /send link fills an ordinary form in.
    assert_eq!(
        show::link("/send", "to=bob&token=3&amount=1", ROOT)
            .draft
            .fixed,
        None
    );
}

#[test]
fn a_send_that_names_no_token_is_of_the_one_held_or_of_none() {
    use tokens_client_plugin::ticket;
    let token = |id: u32, label: &str| api::TokenInfo {
        id,
        label: label.into(),
        precision: 4,
        ..Default::default()
    };
    let (one, two) = (
        vec![(token(7, "alice.cat"), "1.0000".to_string())],
        vec![
            (token(1, "psi"), "1.0000".to_string()),
            (token(7, "alice.cat"), "1.0000".to_string()),
        ],
    );
    let send = Draft::of(kind::SEND);
    assert_eq!(ticket::token_chosen(&send, &one), "7");
    assert_eq!(
        ticket::token_chosen(&send, &two),
        "",
        "several held: the user says which (never token 1 unasked)"
    );
    assert_eq!(ticket::token_chosen(&send, &[]), "");
    // One that is named is the one named; no other form has a token of its own.
    assert_eq!(
        ticket::token_chosen(
            &Draft {
                token_text: "psi".into(),
                ..send.clone()
            },
            &one
        ),
        "psi"
    );
    assert_eq!(ticket::token_chosen(&Draft { token: 1, ..send }, &one), "1");
    for kind_ in ticket::KINDS.iter().filter(|k| **k != kind::SEND) {
        assert_eq!(ticket::token_chosen(&Draft::of(kind_), &one), "", "{kind_}");
    }
}

#[test]
fn a_receiver_on_another_network_is_known_for_what_it_is() {
    assert_eq!(
        show::elsewhere("bob@closed.localhost"),
        Some(("bob".to_string(), "closed.localhost".to_string()))
    );
    assert_eq!(
        show::elsewhere(" Bob@Closed.Localhost:8852 "),
        Some(("bob".to_string(), "closed.localhost:8852".to_string()))
    );
    for not in [
        "bob",
        "",
        "@closed",
        "bob@",
        "bob@@closed",
        "bob@closed/x",
        "bob@-x",
        "bob@a b",
        "bob@closed:",
        "bob@closed:port",
    ] {
        assert_eq!(show::elsewhere(not), None, "{not}");
    }
    assert_eq!(show::on_another_network("bob", "closed.localhost"), "bob is on another network, closed.localhost. Send it with the Bridge app (Enter opens it).");
}
