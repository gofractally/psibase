//! A tool for a walk with the terminal host (`clpsi call psi live`), which
//! takes a query as its prepared bytes and prints an answer as bytes: the
//! bytes of a query's text, and what an answer says, by the schema the
//! plugin publishes. (A view prepares its queries when it is built; this is
//! for a person at a shell.)
//!
//! Run from the top of the tree (under `packages/` cargo builds for wasm):
//!
//! ```sh
//! cargo run -r --manifest-path packages/user/Cargo.toml -p psi-client-plugin --example pql -- \
//!     request '{ totals { reserves } }'            # prints the request, hex
//! cargo run -r --manifest-path packages/user/Cargo.toml -p psi-client-plugin --example pql -- \
//!     read '{ totals { reserves } }' <answer hex>  # prints the answer, JSON
//! ```

use psio::graphql::{GqlSchema, Query, Variables};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    let text = text.trim();
    assert!(text.len() % 2 == 0 && text.is_ascii(), "not hex");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("not hex"))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "request <query text> | read <query text> <answer hex>";
    let (what, text) = (args.first().expect(usage), args.get(1).expect(usage));
    let schema =
        GqlSchema::from_bytes(psi_client_plugin::api::live::SCHEMA).expect("the published schema");
    let query = Query::prepare(&schema, text, None, &Variables::new(), None)
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
    match what.as_str() {
        "request" => println!(
            "{}",
            hex(&query
                .request(&schema, &Variables::new(), None)
                .expect("a request"))
        ),
        "read" => println!(
            "{}",
            query
                .response_json(&schema, None, &unhex(args.get(2).expect(usage)))
                .expect("an answer of this query")
        ),
        _ => panic!("{usage}"),
    }
}
