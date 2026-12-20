//! The queries this app's own page ships (`ui/src/queries/*.graphql`,
//! prepared when the page is built) and what the plugin answers them: the
//! request's bytes and the answers of a played session are kept as files
//! beside the page's tests (`ui/src/fixtures/`), which make the same
//! request bytes with the page's own tools and read these very answers. A
//! change of the plugin's answers fails here until the files are written
//! again (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against
//! what the plugin now says. Bytes stay bytes from the plugin to the view.

mod live_host;

use appstore::ui::AppStoreUi;
use live_host::*;

const CATEGORIES: &str = include_str!("../../ui/src/queries/categories.graphql");
const FEATURED: &str = include_str!("../../ui/src/queries/featured.graphql");
const APPS: &str = include_str!("../../ui/src/queries/apps.graphql");
const APP: &str = include_str!("../../ui/src/queries/app.graphql");
const REVIEWS: &str = include_str!("../../ui/src/queries/reviews.graphql");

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

fn node(query: &str) -> Result<String, String> {
    let todo = card("todo", "To do", 2, false);
    Ok(if query.contains("featured") {
        format!(r#""featured":[{todo}]"#)
    } else if query.contains("apps(") {
        format!(
            r#""apps":{{"edges":[{{"node":{todo},"cursor":"todo"}},{{"node":{},"cursor":"tokens"}}],"hasNextPage":false,"endCursor":"tokens"}}"#,
            card("tokens", "Wallet", 0, true)
        )
    } else if query.contains("reviews(app") {
        format!(
            r#""reviews":{{"reviews":[{}],"hasNextPage":false,"endCursor":"bob"}}"#,
            review("bob", 5, "Good\\nTwo lines")
        )
    } else if query.contains(r#"app(account: "todo")"#) {
        format!(r#""app":{}"#, page(&todo, false, "null"))
    } else if query.contains("app(account") {
        r#""app":null"#.to_string()
    } else {
        return Err("the node is not answering".to_string());
    })
}

#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    start("alice");
    let (categories, featured, apps, app, reviews) = (
        Prepared::new(CATEGORIES),
        Prepared::new(FEATURED),
        Prepared::new(APPS),
        Prepared::new(APP),
        Prepared::new(REVIEWS),
    );
    let listed = r#"{"first":24,"category":"","search":""}"#;
    kept("categories.request", &categories.request("{}"));
    kept("featured.request", &featured.request("{}"));
    kept("apps.request", &apps.request(listed));
    kept("app.request", &app.request(r#"{"account":"todo"}"#));
    kept(
        "reviews.request",
        &reviews.request(r#"{"app":"todo","first":20}"#),
    );
    let (c, f, l, a, r, none) = (
        open(7, categories.request("{}")),
        open(8, featured.request("{}")),
        open(9, apps.request(listed)),
        open(10, app.request(r#"{"account":"todo"}"#)),
        open(11, reviews.request(r#"{"app":"todo","first":20}"#)),
        open(12, app.request(r#"{"account":"nosuch"}"#)),
    );
    let subscription = subscription();
    serve_with(&node);
    let said = |query: &Prepared, request: u64, name: &str| {
        let item = items(request).pop().expect("an answer");
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
        kept(name, &item.answer);
        read
    };
    let read = said(&categories, c, "categories.answer");
    assert_eq!(read["data"]["categories"][0], "games", "{read}");
    let read = said(&featured, f, "featured.answer");
    assert_eq!(
        read["data"]["featured"][0]["icon"], "/listing/todo/icon?v=v1",
        "{read}"
    );
    let read = said(&apps, l, "apps.answer");
    assert_eq!(read["data"]["apps"]["hasNextPage"], false, "{read}");
    assert_eq!(
        read["data"]["apps"]["edges"].as_array().map(Vec::len),
        Some(2),
        "{read}"
    );
    let read = said(&app, a, "app.answer");
    assert_eq!(read["data"]["app"]["mine"], false, "{read}");
    assert_eq!(
        read["data"]["app"]["shots"][0], "/listing/todo/shot/1?v=v1",
        "{read}"
    );
    let read = said(&reviews, r, "reviews.answer");
    assert_eq!(
        read["data"]["reviews"]["reviews"][0]["text"], "Good\nTwo lines",
        "{read}"
    );
    let read = said(&app, none, "app.none.answer");
    assert_eq!(read["data"]["app"], serde_json::Value::Null, "{read}");
    // After alice added it somewhere: the page as the service's event leaves it.
    block(subscription, 40, vec![]);
    items(a);
    block(
        subscription,
        42,
        vec![event(AppStoreUi::Mine {
            account: account("alice"),
            app: account("todo"),
            on: true,
            added: 3,
        })],
    );
    let item = items(a).pop().expect("the page after the add");
    kept("app.added.answer", &item.answer);
    // A read the node refuses: the field's failure, in words.
    let failing = open(13, app.request(r#"{"account":"chat"}"#));
    serve_with(&|_| Err("the node is not answering".to_string()));
    let item = items(failing).pop().expect("the failure");
    kept("app.failed.answer", &item.answer);
}
