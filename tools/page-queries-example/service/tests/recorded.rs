//! `../recorded/rows.request.bin` and `rows.answer.bin` are a request the
//! Rust client (`pql_query!`) makes for `../queries/rows.graphql` and the
//! bytes this service answered it with. `PSIO_WRITE_FIXTURES=1` writes them.
//!
//! The fault this catches: the recorded answer is no longer what the
//! service says, so the page's test would hold the TypeScript reader to
//! bytes nothing writes; or the query file and the text the Rust client
//! prepared have come apart.

use page_queries_example_service::{Query, FIRST_ROW};
use psio::graphql::service::answer;
use psio::graphql::Limits;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

psio_pql_macros::pql_query! {
    mod rows,
    schema = "../schema.bin",
    query = "query($first: Int = 2, $after: UInt64) {\n  rows(first: $first, after: $after) {\n    edges { cursor node { id name payload } }\n    pageInfo { hasNextPage endCursor }\n  }\n}\n",
}

fn held(file: &str, bytes: &[u8]) {
    let path = format!("{DIR}/{file}");
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{file} is not what the service says: write it again (PSIO_WRITE_FIXTURES=1) and build the page again"
    );
}

#[test]
fn the_recorded_request_and_answer_are_this_services() {
    // The text the Rust client prepared is the page's query file.
    assert_eq!(
        rows::TEXT,
        std::fs::read_to_string(format!("{DIR}/queries/rows.graphql")).unwrap()
    );
    // The second page: three rows after the second one, by its cursor.
    let request = rows::Variables {
        first: Some(3),
        after: Some(FIRST_ROW + 1),
    }
    .request()
    .unwrap();
    let answered = answer(&Query, &request, &Limits::default());
    held("recorded/rows.request.bin", &request);
    held("recorded/rows.answer.bin", &answered);
    let rows::Answer::Data {
        data: Some(data),
        errors,
    } = rows::read(&answered).unwrap()
    else {
        panic!("refused")
    };
    assert!(errors.is_empty());
    let page = &data.rows;
    assert_eq!(page.edges.len(), 3);
    assert_eq!(page.edges[0].cursor, FIRST_ROW + 2);
    assert_eq!(page.edges[0].node.payload, vec![200, 237, 18, 55, 92, 129]);
    assert_eq!(page.page_info.end_cursor, Some(FIRST_ROW + 4));
    assert!(!page.page_info.has_next_page);
}
