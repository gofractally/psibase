//! What a plan says for a build to hold itself to: the account each code
//! file is set as, and what a build refuses that the reader, which is
//! given names and no bytes, cannot.

use app_reader::{plan, read, App};

const FILES: [&str; 9] = [
    "service/a.cpp",
    "query/a.cpp",
    "index1/a.cpp",
    "index252/a.cpp",
    "validate/a.cpp",
    "nodelocal/a.cpp",
    "client-plugin/a.cpp",
    "cli/a.cpp",
    "site/index.html",
];

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &|file| {
        panic!("the reader asked for the text of {file}")
    })
    .unwrap_or_else(|fault| panic!("{fault}"))
}

/// THE PLAN NAMES, FOR EACH CODE FILE, THE ACCOUNT IT IS SET AS: the
/// app's own for `[service]`, `+1` for `[query]`, `+<N+1>` for
/// `[index.N]`, `+255` for `[validate]`. A part that is nobody's code
/// has none. The plan says too that a build holds each schema to that
/// account: the check is the build's, which has the schema's bytes.
#[test]
fn the_plan_names_the_account_each_code_file_is_set_as() {
    let app = taken(
        "account = \"tickets\"\n[service]\n[query]\n[index.1]\n[index.252]\n[validate]\n[nodelocal]\n[plugin]\n[cli]\n",
    );
    let set_as: Vec<(String, Option<String>)> = app
        .units
        .iter()
        .map(|unit| (unit.role.table(), app.set_as(unit.role)))
        .collect();
    let account = |name: &str| Some(name.to_string());
    assert_eq!(
        set_as,
        [
            ("service".to_string(), account("tickets")),
            ("query".to_string(), account("tickets+1")),
            ("index.1".to_string(), account("tickets+2")),
            ("index.252".to_string(), account("tickets+253")),
            ("validate".to_string(), account("tickets+255")),
            ("nodelocal".to_string(), None),
            ("plugin".to_string(), None),
            ("cli".to_string(), None),
        ]
    );
    let said = plan(&app);
    for (file, account) in [
        ("server/tickets", "tickets"),
        ("server/tickets-query", "tickets+1"),
        ("server/tickets-index1", "tickets+2"),
        ("server/tickets-index252", "tickets+253"),
        ("server/tickets-validate", "tickets+255"),
    ] {
        let line = format!(
            "          becomes {file}.wasm (the code of {account}), with {file}.schema.json beside it\n"
        );
        assert!(
            said.contains(&line),
            "the plan has no line {line:?}:\n{said}"
        );
    }
    assert!(
        said.contains(
            "a build   stops before the folder is made where:\n          a code file's schema names another account than the one the file is the code of\n"
        ),
        "{said}"
    );
    // (the notes stand before the manifest, which ends the plan)
    assert!(said.find("a build   ").unwrap() < said.find("\npsibase.json, as the build").unwrap());

    // an app with no code has no schema to hold to anything
    let pages_alone = plan(&taken("[pages]\n"));
    assert!(!pages_alone.contains("schema"), "{pages_alone}");
}
