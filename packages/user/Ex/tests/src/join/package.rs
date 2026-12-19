//! THE PACKAGE AS IT IS INSTALLED. `Ex.psi` carries, beside the three
//! services, the app's SITE: the page, the client plugin and the terminal
//! view, kept as the folder `site` of the `ex` account's files in Files
//! and answered by the query service for every request that is no query
//! (../../../service/Cargo.toml `site-store`, `data`;
//! ../../../query-service/src/lib.rs `serve_site`).
//!
//! The chain of this test is one the tester booted and installed `Tokens`
//! and `Ex` on, with the packages they name (Files among them). What is
//! asked here is what a browser, or clpsi, asks first of `ex`'s host.
//!
//! WHAT THIS DOES NOT SHOW: that the modules run. The tester has no
//! supervisor, no browser and no clpsi; `walk` runs the same crates'
//! code linked into the test, not the modules served here.

use super::super::bench::EX;
use psibase::{HttpHeader, HttpReply, HttpRequest, HttpRows, Push};

fn get(chain: &psibase::Chain, target: &str) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: format!("{EX}.psibase.io"),
            method: "GET".into(),
            target: target.into(),
            contentType: "".into(),
            body: <Vec<u8>>::new().into(),
            headers: vec![HttpHeader::new("Accept-Encoding", "gzip, br")],
        })
        .unwrap_or_else(|e| panic!("GET {target}: {e}"))
}

fn header(reply: &HttpReply, name: &str) -> String {
    reply
        .headers
        .iter()
        .find(|h| h.matches(name))
        .map(|h| h.value.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// A file of the site as Files answers it: the bytes it is stored as.
fn stored(chain: &psibase::Chain, target: &str, content_type: &str) -> u64 {
    let reply = get(chain, target);
    assert_eq!(
        reply.status,
        200,
        "{target}: {}",
        String::from_utf8_lossy(&reply.body)
    );
    assert_eq!(reply.contentType, content_type, "{target}");
    assert!(
        !header(&reply, "Psibase-Site-Version").is_empty(),
        "{target}: answered by Files, for the folder `site`"
    );
    // The page's own content policy (../../../site-settings/_csp), with the network's host in it.
    let policy = header(&reply, "Content-Security-Policy");
    assert_eq!(
        policy,
        include_str!("../../../site-settings/_csp").replace("{{root}}", "psibase.io"),
        "{target}: the site's own content policy"
    );
    // The body is the stored bytes, or the record of the rows the node sends in their place (Files decides).
    if header(&reply, "X-Psibase-Send-Rows") != "1" {
        return reply.body.len() as u64;
    }
    let rows: HttpRows = psio::from_pssz(&reply.body)
        .unwrap_or_else(|_| panic!("{target}: the body is not the record of rows"));
    assert_eq!(
        rows.rows.len() as u64,
        rows.size.div_ceil(rows.rowSize),
        "{target}"
    );
    rows.size
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_installed_package_serves_the_page_the_plugin_and_the_terminal_view(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // The page: `/` is the folder's index.html, and it names its script and style, which are there.
    let page = stored(&chain, "/", "text/html");
    assert!(page > 0, "the page");
    let html = include_str!("../../../ui/dist/index.html");
    assert!(
        html.contains("<title>Exchange</title>"),
        "the built page is the exchange's"
    );
    let mut named = 0;
    for part in html.split('"').filter(|p| p.starts_with("/assets/")) {
        let content_type = if part.ends_with(".css") {
            "text/css"
        } else {
            "text/javascript"
        };
        assert!(stored(&chain, part, content_type) > 0, "{part}");
        named += 1;
    }
    assert!(
        named >= 2,
        "the page names its script and its style: {html}"
    );

    // The client plugin and the terminal view, at the paths the supervisor and clpsi ask an app's host for.
    // (Stored compressed: a module is some hundred thousand bytes of it.)
    let plugin = stored(&chain, "/client/client-plugin.wasm", "application/wasm");
    let view = stored(&chain, "/cli/cli.wasm", "application/wasm");
    assert!(
        plugin > 100_000 && view > 50_000,
        "the modules: {plugin} and {view} bytes stored"
    );

    // What the site has not got is not answered with the page (no single-page setting: the page has one address).
    assert_eq!(get(&chain, "/assets/nothing-here.js").status, 404);
    assert_eq!(get(&chain, "/client/nothing.wasm").status, 404);

    // THE PAGE IS THE PACKAGE'S, whatever the old store `sites` holds for the account: the query service answers
    // its own site (the first of those asked for a host), so a row of `sites` does not stand in front of it.
    psibase::services::sites::Wrapper::push_from(&chain, EX)
        .storeSys(
            "/index.html".to_string().into(),
            "text/html".into(),
            None,
            b"<title>not the exchange</title>".to_vec().into(),
        )
        .get()?;
    chain.finish_block();
    assert_eq!(
        stored(&chain, "/", "text/html"),
        page,
        "the page is still the one the package carries, from Files"
    );

    // And the queries are still the query service's own: a query is not a file.
    let answer = chain
        .post(
            EX,
            "/graphql",
            psibase::HttpBody::graphql(
                "{ public { markets(first: 1) { edges { node { id } } } } }",
            ),
        )
        .unwrap();
    assert_eq!(
        answer.status,
        200,
        "{}",
        String::from_utf8_lossy(&answer.body)
    );
    assert!(
        String::from_utf8_lossy(&answer.body).contains("\"edges\":[]"),
        "{}",
        String::from_utf8_lossy(&answer.body)
    );
    Ok(())
}
