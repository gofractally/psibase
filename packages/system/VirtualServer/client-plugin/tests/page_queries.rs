//! The queries this app's own page ships (`ui/src/queries/*.graphql`,
//! prepared when the page is built) and what the plugin answers them: the
//! request's bytes and the answers of a played session are kept as files
//! beside the page's tests (`ui/src/fixtures/`), which make the same
//! request bytes with the page's own tools and read these very answers. A
//! change of the plugin's answers fails here until the files are written
//! again (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against
//! what the plugin now says. Bytes stay bytes from the plugin to the view.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::OK;

const FUEL: &str = include_str!("../../ui/src/queries/fuel.graphql");
const OVERVIEW: &str = include_str!("../../ui/src/queries/overview.graphql");
const HOLDING: &str = include_str!("../../ui/src/queries/holding.graphql");
const HISTORY: &str = include_str!("../../ui/src/queries/history.graphql");
const QUOTE: &str = include_str!("../../ui/src/queries/quote.graphql");
// (Prepared here too, so that a query that no longer fits the schema fails in the plugin's own tests.)
const OTHERS: [&str; 5] = [
    include_str!("../../ui/src/queries/autoFill.graphql"),
    include_str!("../../ui/src/queries/bars.graphql"),
    include_str!("../../ui/src/queries/params.graphql"),
    include_str!("../../ui/src/queries/ownBars.graphql"),
    include_str!("../../ui/src/queries/seen.graphql"),
];

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// Plays the node (and the wallet's word of the first fuel) until the
/// plugin asks nothing more.
fn serve() {
    for _ in 0..12 {
        let mut any = false;
        for e in asked_wallet("first_fuel") {
            any = true;
            reply(e.request, OK, psio::to_pssz(&"50000000".to_string()));
        }
        for (request, query) in queries() {
            any = true;
            let answer = if query.contains("escrow") {
                r#""userResources":{"balance":"4812.4000","escrow":"12.5000"},"newAccountFuel":"2.7500""#
            } else if query.contains("diskAccount") {
                r#""billingToken":{"precision":4,"label":"psi"},"diskAccount":{"reserved":109800000,"paid":277900000,"accrued":0,"redeemable":0,"costBasis":"919.0260","costInUse":"2378.8240","avgCost":"8.3700","taken":1200000,"allowance":4194304,"surgePpm":0,"giveBackValue":"827.1234"},"diskState":{"spotPrice":"16.8200"},"diskParams":{"giveBackFeePpm":100000},"userResources":{"billingEvents":0},"getBillingConfig":{"historyPrice":100}"#
            } else if query.contains("networkPricing") {
                r#""billingToken":{"precision":4,"label":"psi"},"networkPricing":{"billableUnit":1000,"pricePerUnit":9,"avgUsagePct":"1.0"},"cpuPricing":{"billableUnit":1000000,"pricePerUnit":7,"avgUsagePct":"2.0"},"diskState":{"capacity":19000000000,"used":8800000000,"reserved":1500000000,"poolBytes":0,"unpaid":1100000000,"left":7600000000,"spotPrice":"16.8200","surgeFee":"0.0000","surgePpm":0,"index":"16.8000","indexWindowBlocks":3600,"block":40}"#
            } else {
                r#""getBillingConfig":{"enabled":true,"token":1}"#
            };
            reply(request, OK, data(answer));
        }
        if !any {
            break;
        }
    }
}

#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    let subscription = start("alice");
    for text in OTHERS.into_iter().chain([HISTORY, QUOTE]) {
        Prepared::new(text);
    }
    let (fuel, overview, holding) = (
        Prepared::new(FUEL),
        Prepared::new(OVERVIEW),
        Prepared::new(HOLDING),
    );
    kept("fuel.request", &fuel.request("{}"));
    kept("overview.request", &overview.request("{}"));
    kept("holding.request", &holding.request("{}"));
    kept(
        "history.request",
        &Prepared::new(HISTORY).request(r#"{"count":20,"before":""}"#),
    );
    // (A 64-bit variable: 2^53 + 1 bytes, which a float does not hold.)
    kept(
        "quote.request",
        &Prepared::new(QUOTE).request(r#"{"bytes":"9007199254740993"}"#),
    );
    let (a, b, c) = (
        open(7, fuel.request("{}")),
        open(8, overview.request("{}")),
        open(9, holding.request("{}")),
    );
    serve();
    let said = |query: &Prepared, request: u64, name: &str| {
        let item = items(request).pop().expect("an answer");
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
        kept(name, &item.answer);
        read
    };
    let read = said(&fuel, a, "fuel.answer");
    assert_eq!(read["data"]["fuel"]["balanceText"], "4812.4000", "{read}");
    assert_eq!(read["data"]["fuel"]["waiting"], "125000", "{read}");
    let read = said(&overview, b, "overview.answer");
    assert_eq!(
        read["data"]["overview"]["spotText"], "16.8200 psi / MB",
        "{read}"
    );
    let read = said(&holding, c, "holding.answer");
    assert_eq!(
        read["data"]["holding"]["reservedText"], "109.8 MB",
        "{read}"
    );
    // After a transaction alice paid for: the fuel as the billing event leaves it.
    block(subscription, 40, vec![]);
    items(a);
    block(
        subscription,
        42,
        vec![billed(47_990_000, 0, 109_800_000, 277_900_000)],
    );
    let item = items(a).pop().expect("the fuel after the transaction");
    kept("fuel.after.answer", &item.answer);
    // A read the node refuses: the field's failure, in words.
    let failing = open(
        11,
        Prepared::new(HISTORY).request(r#"{"count":20,"before":""}"#),
    );
    for (request, _) in queries() {
        reply(
            request,
            psibase_client_plugin::envelope::ERROR,
            psio::to_pssz(&"the node is not answering".to_string()),
        );
    }
    let item = items(failing).pop().expect("the failure");
    kept("history.failed.answer", &item.answer);
}
