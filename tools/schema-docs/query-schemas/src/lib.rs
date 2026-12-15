//! Asks each service's host for the query schema its query service publishes (`GET /pql-schema`), on a
//! tester chain booted with the build's packages, and prints what it was answered:
//!
//!     QUERY-SCHEMA <account> <http status> <the answer's bytes, hex>
//!     QUERY-SCHEMA <account> error <words>
//!
//! and, for an account whose host has no `/pql-schema`, what `GET /graphql` answered (a service of the
//! older kind publishes its schema there, as GraphQL SDL text):
//!
//!     GRAPHQL-SDL <account> <http status> <the answer's bytes, hex>
//!
//! `tools/schema-docs/schema-docs --extract-queries` runs it and reads those lines. Which packages are
//! booted and which accounts are asked are given at compile time (SCHEMA_DOCS_PACKAGES,
//! SCHEMA_DOCS_ACCOUNTS, comma-separated): a tester program has no arguments.

/// (A package needs a service; this one does nothing.)
#[psibase::service(name = "schemadocs")]
mod service {
    #[action]
    fn nop() {}
}

#[test]
fn query_schemas() {
    let packages: Vec<String> = env!("SCHEMA_DOCS_PACKAGES")
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    let chain = psibase::Chain::new();
    chain
        .boot_with(&psibase::Chain::test_registry(), &packages)
        .unwrap_or_else(|error| panic!("{packages:?} does not boot: {error:?}"));
    for account in env!("SCHEMA_DOCS_ACCOUNTS")
        .split(',')
        .filter(|name| !name.is_empty())
    {
        let name: psibase::AccountNumber = account.parse().unwrap();
        let hex =
            |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
        match chain.get(name, "/pql-schema") {
            Ok(reply) if reply.status == 200 => {
                println!("QUERY-SCHEMA {account} 200 {}", hex(&reply.body));
                continue;
            }
            Ok(reply) => println!("QUERY-SCHEMA {account} {}", reply.status),
            Err(error) => println!(
                "QUERY-SCHEMA {account} error {}",
                error.to_string().replace('\n', " ")
            ),
        }
        // A service of the older kind publishes its schema as GraphQL SDL text at `GET /graphql`.
        match chain.get(name, "/graphql") {
            Ok(reply) => println!(
                "GRAPHQL-SDL {account} {} {}",
                reply.status,
                hex(&reply.body)
            ),
            Err(error) => println!(
                "GRAPHQL-SDL {account} error {}",
                error.to_string().replace('\n', " ")
            ),
        }
    }
}
