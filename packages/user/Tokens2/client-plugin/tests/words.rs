//! The wallet's words and readings, as functions: the cases of the page's
//! own unit tests (ui/src/lib/lib.test.ts) for amounts, links and names,
//! now that the logic they tested is the plugin's. (The sentences of a
//! movement and every refusal a form says are in tests/view_cases.rs.)

use tokens2_client_plugin::api::{self, draft as kind, Draft};
use tokens2_client_plugin::show;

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
    for bad in ["1,5", ",5", "1,0000", "1,000,", "1000,000", "1.000,5", "1.5,000"] {
        assert_eq!(show::to_units(bad, 4), None, "{bad}");
    }
    assert_eq!(show::normalize("1,5", 4), None);
    assert!(show::comma_hint("1,5").unwrap().contains("comma only groups thousands"));
    assert_eq!(show::comma_hint("1,000.5"), None);
    assert_eq!(show::comma_hint("1.5"), None);
    assert!(show::not_an_amount("1,5", Some(4)).contains("comma"));
    assert_eq!(show::not_an_amount("x", Some(4)), "Enter a number with at most 4 decimal places.");
    assert_eq!(show::not_an_amount("x", Some(0)), "Enter a whole number.");
    assert_eq!(show::not_an_amount("x", None), "Enter a number.");
    // The one refusal of a command's amount.
    assert_eq!(show::amount_units("1,5", 4), Err(show::COMMA_HINT.to_string()));
    assert_eq!(show::amount_units("0", 4), Err("Enter more than zero.".to_string()));
    assert_eq!(show::amount_units("x", 4), Err("Enter a number with at most 4 decimal places.".to_string()));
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
    for (bad, places) in [("", 4), (".", 4), ("-1", 4), ("1e3", 4), ("1.23", 1), ("18446744073709551616", 0)] {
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
    assert_eq!(show::normalize("12345678901.12345678", 8).as_deref(), Some("12345678901.12345678"));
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
    assert_eq!(show::sum(["9007199254740993.01", "0.01"], 2), "9007199254740993.02");
    // A memo is counted in bytes.
    assert_eq!(show::memo_problem(&"é".repeat(40)), None);
    assert!(show::memo_problem(&"é".repeat(41)).is_some());
    assert_eq!(show::days_text(1), "1 day");
    assert_eq!(show::days_text(30), "30 days");
}

#[test]
fn names_a_token_by_its_symbol_or_its_number_and_knows_what_may_be_typed_for_one() {
    assert_eq!(show::token_name(1, "cfe"), "CFE");
    assert_eq!(show::token_name(2, ""), "Token #2");
    for ok in ["3", "#3", "cfe", "CFE", "abcdefg"] {
        assert!(show::is_token_name(ok), "{ok}");
    }
    for bad in ["", "0", "ab", "abcdefgh", "cf3", "#cfe", "3 "] {
        assert!(!show::is_token_name(bad), "{bad}");
    }
    assert!(show::is_account("alice") && show::is_account("a-1") && !show::is_account("Alice") && !show::is_account("") && !show::is_account("-a"));
    assert!(!show::is_account("abcdefghijklmnopqrs"), "19 characters");
}

const ROOT: &str = "psibase.localhost:8080";

#[test]
fn a_payment_request_link_round_trips() {
    let asked = Draft { account: "alice".into(), token: 3, amount: "1.50".into(), memo: "lunch & coffee".into(), ..Draft::of(kind::SEND) };
    let link = show::link_to(&asked).unwrap();
    assert_eq!(link, "/send?to=alice&token=3&amount=1.50&memo=lunch+%26+coffee");
    let (route, query) = link.split_once('?').unwrap();
    let read = show::link(route, query, ROOT);
    assert_eq!((read.what.as_str(), read.problem.as_str()), (api::link::SEND, ""));
    assert_eq!(read.draft, Draft { token_text: "3".into(), ..asked });
}

#[test]
fn a_link_keeps_only_what_has_the_right_form() {
    let amount = |text: &str| show::link("/send", &format!("amount={text}"), ROOT).draft.amount;
    assert_eq!(amount(".1"), "0.1");
    assert_eq!(amount(".0500"), "0.0500");
    assert_eq!(amount("0.1"), "0.1");
    assert_eq!(amount("12"), "12");
    // Not amounts: a point alone, nothing after the point, two points.
    for bad in [".", "1.", "1..2", ".1.2"] {
        assert_eq!(amount(bad), "", "{bad}");
    }
    let nothing = Draft::of(kind::SEND);
    assert_eq!(show::link("/send", &format!("to=Not+An+Account&token=-1&amount=lots&memo={}", "x".repeat(81)), ROOT).draft, nothing);
    assert_eq!(show::link("/send", "token=0", ROOT).draft, nothing);
    // A token named by its symbol; not a symbol and not a number.
    assert_eq!(show::link("/send", "token=CFE", ROOT).draft.token_text, "cfe");
    assert_eq!(show::link("/send", "token=ab", ROOT).draft, nothing);
    assert_eq!(show::link("/send", "token=cf3", ROOT).draft, nothing);
}

#[test]
fn an_invoice_says_who_is_paid_which_token_how_much_and_what_for() {
    let got = show::link("/invoice", "to=storeapp&token=3&amount=12.50&memo=order+17", ROOT);
    assert_eq!((got.what.as_str(), got.problem.as_str()), (api::link::INVOICE, ""));
    assert_eq!((got.draft.account.as_str(), got.draft.token, got.draft.amount.as_str(), got.draft.memo.as_str()), ("storeapp", 3, "12.50", "order 17"));
    assert_eq!(show::link("/invoice", "to=storeapp&token=CFE&amount=1", ROOT).draft.token_text, "cfe");
    let problem = |query: &str| show::link("/invoice", query, ROOT).problem;
    assert_eq!(problem("token=3&amount=1"), "It does not say who is to be paid.");
    assert_eq!(problem("to=NOT+AN+ACCOUNT&token=3&amount=1"), "It does not say who is to be paid.");
    assert_eq!(problem("to=storeapp&amount=1"), "It does not say which token.");
    for query in ["to=storeapp&token=3", "to=storeapp&token=3&amount=0.00", "to=storeapp&token=3&amount=-5"] {
        assert_eq!(problem(query), "It does not say how much.", "{query}");
    }
}

#[test]
fn the_way_back_is_followed_only_to_the_site_of_the_account_that_is_paid() {
    let back = |address: &str| {
        let got = show::link("/invoice", &format!("to=storeapp&token=3&amount=1&return={}", show::percent_encode(address)), ROOT);
        assert_eq!(got.problem, "", "{address}");
        (got.back, got.refused_back)
    };
    let ok = format!("https://storeapp.{ROOT}/thanks?order=17");
    assert_eq!(back(&ok), (ok, String::new()));
    for elsewhere in [
        format!("https://otherapp.{ROOT}/thanks"),               // another app of this network
        format!("https://storeapp.{ROOT}.evil.example/thanks"),  // the name inside another site's
        format!("https://evil.example/?x=storeapp.{ROOT}"),
        format!("http://storeapp.{ROOT}/thanks"),                // not https
        format!("https://{ROOT}/thanks"),                        // the network's own page
        format!("https://storeapp.{ROOT}@evil.example/thanks"),  // a user name that looks like the host
        format!("https://evil.example\\@storeapp.{ROOT}/thanks"), // a backslash a browser reads as a slash
        format!("https://storeapp.{ROOT}\\.evil.example/"),
        "javascript:alert(1)".to_string(),
        "/thanks".to_string(),
        "not an address".to_string(),
    ] {
        assert_eq!(back(&elsewhere), (String::new(), elsewhere.clone()), "{elsewhere}");
    }
    // With no root (a view that has no address) nothing is followed.
    assert_eq!(show::return_of(&format!("https://storeapp.{ROOT}/thanks"), "storeapp", "").0, "");
    // A site's bare address is its first page.
    assert_eq!(show::return_of(&format!("https://storeapp.{ROOT}"), "storeapp", ROOT).0, format!("https://storeapp.{ROOT}/"));
    // On the way back the wallet says what the user did, and keeps what
    // the app put in the address.
    assert_eq!(show::link_back("https://storeapp.x/thanks?order=17", "paid"), "https://storeapp.x/thanks?order=17&status=paid");
    assert_eq!(show::link_back("https://storeapp.x/thanks?status=paid", "declined"), "https://storeapp.x/thanks?status=declined");
    assert_eq!(show::link_back(&format!("https://exchange.{ROOT}/market/7"), "deposited"), format!("https://exchange.{ROOT}/market/7?status=deposited"));
    assert_eq!(show::link_back("https://a.x/p?tab=pay#top", "allowed"), "https://a.x/p?tab=pay&status=allowed#top");
}

#[test]
fn a_permission_request_says_everything_or_is_not_one() {
    const ALL: &str = "app=storeapp&token=3&each=5.00&total=50&days=30";
    let read = |query: &str| show::link("/permission-request", query, ROOT);
    let got = read(&format!("{ALL}&user=alice"));
    assert_eq!((got.what.as_str(), got.problem.as_str(), got.user.as_str()), (api::link::PERMISSION, "", "alice"));
    let d = &got.draft;
    assert_eq!((d.kind.as_str(), d.account.as_str(), d.token, d.each.as_str(), d.total.as_str(), d.days.as_str()), (kind::ALLOW, "storeapp", 3, "5.00", "50", "30"));
    // A token by its symbol, either way of naming it.
    for query in ["app=storeapp&token=CFE&each=1&total=2&days=1", "app=storeapp&symbol=CFE&each=1&total=2&days=1"] {
        let got = read(query);
        assert_eq!((got.draft.token, got.draft.token_text.as_str()), (0, "cfe"), "{query}");
    }
    let without = |name: &str| read(&ALL.split('&').filter(|part| !part.starts_with(&format!("{name}="))).collect::<Vec<_>>().join("&")).problem;
    assert_eq!(without("app"), "It does not say which app asks.");
    assert_eq!(read(&ALL.replace("storeapp", "Store+App")).problem, "It does not say which app asks.");
    assert_eq!(without("token"), "It does not say which token.");
    assert_eq!(without("each"), "It does not say how much one payment may be.");
    assert_eq!(without("total"), "It does not say how much may be taken in all.");
    for total in ["0", "0.00", "-5", "lots", "1e9"] {
        assert_eq!(read(&ALL.replace("total=50", &format!("total={total}"))).problem, "It does not say how much may be taken in all.", "{total}");
    }
    for days in ["", "0", "367", "1000", "30.5", "-1", "many"] {
        assert_eq!(read(&ALL.replace("days=30", &format!("days={days}"))).problem, "It does not say over how many days, from 1 to 366.", "{days}");
    }
    assert_eq!(read(&ALL.replace("days=30", "days=366")).draft.days, "366");
    assert_eq!(read(&format!("{ALL}&user=NOT+ONE")).problem, "It does not say whose account it asks about.");
    // Back only to the site of the app that asks.
    let back = |address: &str| read(&format!("{ALL}&return={}", show::percent_encode(address)));
    assert_eq!(back(&format!("https://storeapp.{ROOT}/account")).back, format!("https://storeapp.{ROOT}/account"));
    for elsewhere in [format!("https://otherapp.{ROOT}/account"), format!("https://storeapp.{ROOT}.evil.example/"), format!("http://storeapp.{ROOT}/account"), "javascript:alert(1)".to_string()] {
        let got = back(&elsewhere);
        assert_eq!((got.back.as_str(), got.refused_back.as_str()), ("", elsewhere.as_str()));
    }
}

#[test]
fn a_deposit_or_withdrawal_link_says_which_holding_and_nothing_else_is_read() {
    let read = |query: &str| show::link("/deposit", query, ROOT);
    let got = read("custodian=exchange&kind=16&token=3&amount=12.50");
    let d = &got.draft;
    assert_eq!((got.what.as_str(), d.kind.as_str(), d.account.as_str(), d.type_text.as_str(), d.token, d.amount.as_str()), (api::link::DEPOSIT, kind::DEPOSIT, "exchange", "16", 3, "12.50"));
    // Without an amount the user types one; a token by its symbol.
    let bare = show::link("/withdraw", "custodian=exchange&kind=255&token=CFE", ROOT);
    assert_eq!((bare.draft.kind.as_str(), bare.draft.type_text.as_str(), bare.draft.token_text.as_str(), bare.draft.amount.as_str()), (kind::WITHDRAW, "255", "cfe", ""));
    // An amount that is not one is dropped, not shown.
    assert_eq!(read("custodian=exchange&kind=16&token=3&amount=1e9").draft.amount, "");
    // No memo, no tag, nobody else to hold it for.
    let got = read("custodian=exchange&kind=16&token=3&memo=hello&tag=000000000000000000000000000000a7&beneficiary=mallory&to=mallory");
    assert_eq!(got.draft, Draft { account: "exchange".into(), type_text: "16".into(), token: 3, token_text: "3".into(), ..Draft::of(kind::DEPOSIT) });
    assert_eq!(read("kind=16&token=3").problem, "It does not say who holds it.");
    assert_eq!(read("custodian=NOT+AN+ACCOUNT&kind=16&token=3").problem, "It does not say who holds it.");
    for kind_ in ["", "x", "016", "256", "1000", "-1", "16.0"] {
        assert_eq!(read(&format!("custodian=exchange&kind={kind_}&token=3")).problem, "It does not say in which of its holdings.", "{kind_}");
    }
    assert_eq!(read("custodian=exchange&kind=16").problem, "It does not say which token.");
    // The network's own holdings: a transfer that waits, fuel, anything
    // below a keeper's types.
    for kind_ in [0, 1, 2, 15] {
        assert!(read(&format!("custodian=exchange&kind={kind_}&token=3")).problem.contains("not a custodian's"), "{kind_}");
    }
    // The wallet's own list links by the same address it reads.
    let link = show::link_to(&Draft { account: "exchange".into(), type_text: "16".into(), token: 3, ..Draft::of(kind::WITHDRAW) }).unwrap();
    assert_eq!(link, "/withdraw?custodian=exchange&kind=16&token=3");
    let again = show::link("/withdraw", link.split_once('?').unwrap().1, ROOT);
    assert_eq!((again.draft.account.as_str(), again.draft.type_text.as_str(), again.draft.token), ("exchange", "16", 3));
    // Back only to the keeper's own site.
    let back = |address: &str| read(&format!("custodian=exchange&kind=16&token=3&return={}", show::percent_encode(address)));
    assert_eq!(back(&format!("https://exchange.{ROOT}/market/7")).back, format!("https://exchange.{ROOT}/market/7"));
    for elsewhere in [format!("https://otherapp.{ROOT}/market/7"), format!("https://exchange.{ROOT}.evil.example/"), format!("http://exchange.{ROOT}/"), "javascript:alert(1)".to_string(), "/market/7".to_string()] {
        let got = back(&elsewhere);
        assert_eq!((got.back.as_str(), got.refused_back.as_str()), ("", elsewhere.as_str()));
    }
}

#[test]
fn an_account_has_one_fixed_route() {
    let own = api::Address::own("alice");
    assert_eq!(show::route(3, &own), "/token/3/alice/0");
    assert_eq!(show::route(3, &api::Address::held("exchange", "alice", 16)), "/token/3/exchange/16");
    let named = api::Address { tag: api::tag_of_name("rainy day").unwrap(), kind: 16, ..own.clone() };
    assert_eq!(show::route(1, &named), "/token/1/alice/16/rainy+day");
    let hex = api::Address { tag: "9f86d081884c7d659a2feaa0c55ad015".into(), kind: 17, ..own };
    assert_eq!(show::route(1, &hex), "/token/1/alice/17/9f86d081884c7d659a2feaa0c55ad015");
}

#[test]
fn liveness_is_said_from_what_was_heard_and_when() {
    let live = show::liveness(api::sync::LIVE, "", 120, 120, 36_001_000, 36_002_000);
    assert_eq!((live.state.as_str(), live.label.as_str(), live.text.as_str()), (api::live::LIVE, "Live", "Live · head block 120 · heard 10:00:01 UTC"));
    // Open, and silent for longer than a stall.
    let silent = show::liveness(api::sync::LIVE, "", 120, 120, 36_001_000, 36_001_000 + api::live::STALL_MS + 1);
    assert_eq!((silent.state.as_str(), silent.label.as_str()), (api::live::SILENT, "Stalled"));
    assert!(silent.text.contains("no news since 10:00:01 UTC") && silent.text.contains("open and silent"));
    // Ended, a snapshot, refused, and before the first answer.
    let ended = show::liveness(api::sync::STALE, "the connection was lost", 120, 118, 36_001_000, 36_002_000);
    assert_eq!((ended.state.as_str(), ended.label.as_str()), (api::live::ENDED, "Reconnecting"));
    assert!(ended.text.contains("as of block 118, NOT current: the connection was lost"));
    assert_eq!(show::liveness(api::sync::ANSWERED, "busy", 120, 120, 1, 2).label, "Not live");
    assert!(show::liveness(api::sync::FAILED, "refused", 0, 0, 0, 2).text.contains("cannot be read now: refused"));
    assert_eq!(show::liveness(api::sync::STARTING, "", 0, 0, 0, 2).label, "Connecting");
    assert_eq!(show::receipt_text("Sent 5.0000 PSI to @bob", Some(12)), "Sent 5.0000 PSI to @bob: applied in block 12");
    // Applied, and the host named no block (it can: the node's reply had no `Psibase-In-Block`).
    assert_eq!(show::receipt_text("Saved", None), "Saved: applied");
    assert_eq!(show::receipt_text("Saved", Some(0)), "Saved: applied");
    // Not known to be applied is never "applied".
    let not_known = show::not_known_text("Sent 5.0000 PSI to @bob");
    assert_eq!(not_known, "Sent 5.0000 PSI to @bob; it is not known whether it was applied. Look at the token's activity before sending it again.");
    assert!(not_known.contains(tokens2_client_plugin::api::NOT_KNOWN));
    assert_eq!(show::waiting_text("Sent 5.0000 PSI to @bob"), "Sent 5.0000 PSI to @bob; waiting to hear that it was applied");
}
