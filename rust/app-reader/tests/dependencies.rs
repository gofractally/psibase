//! `[dependencies]`: what the app needs on the chain, and why. The build
//! writes three for every app that needs them (`http`, `ipfs`,
//! `setcode`), each with a sentence of its own; an app that says its own
//! sentence for one of them is taken at its word.

use app_reader::{read, App};

/// The files of a project with a service, a query service and pages.
const FILES: [&str; 3] = ["service/a.cpp", "query/q.cpp", "site/index.html"];

fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &no_text).unwrap_or_else(|fault| panic!("{fault}"))
}

/// Each dependency: the account, why, and whether the build wrote it.
fn needs(app: &App) -> Vec<(&str, &str, bool)> {
    app.dependencies
        .iter()
        .map(|d| (d.account.as_str(), d.reason.as_str(), d.by_build))
        .collect()
}

const HTTP: &str = "passes HTTP requests to the query service, and says who is asking";
const IPFS: &str = "keeps the app's folder, and serves the site from it";
const SETCODE: &str = "sets the account's code when the folder is deployed";

/// AN APP'S OWN SENTENCE STANDS IN PLACE OF THE BUILD'S. A line of
/// `[dependencies]` for `http`, `ipfs` or `setcode` is taken: the
/// dependency stays where the build writes it, first and in the build's
/// order, and says the app's words. Where the app says none, the build's
/// sentence, as before. Any other account (the hosts a page needs among
/// them) follows in the order written.
#[test]
fn an_apps_own_sentence_stands_in_place_of_the_builds() {
    let parts = "account = \"x\"\n[service]\n[query]\n[pages]\n";
    assert_eq!(
        needs(&taken(parts)),
        [
            ("http", HTTP, true),
            ("ipfs", IPFS, true),
            ("setcode", SETCODE, true)
        ]
    );

    let app = taken(&format!(
        "{parts}[dependencies]\ntokens = \"it moves tokens\"\nsetcode = \"puts new code in place\"\nhttp = \"answers the page's questions\"\nvault = \"holds your keys\"\nsupervisor = \"runs the plugins\"\n"
    ));
    assert_eq!(
        needs(&app),
        [
            ("http", "answers the page's questions", false),
            ("ipfs", IPFS, true),
            ("setcode", "puts new code in place", false),
            ("tokens", "it moves tokens", false),
            ("vault", "holds your keys", false),
            ("supervisor", "runs the plugins", false),
        ]
    );
    // psibase.json says each once, with the sentence that stands
    let manifest = app_reader::manifest(&app);
    for (account, reason) in [
        ("http", "answers the page's questions"),
        ("ipfs", IPFS),
        ("setcode", "puts new code in place"),
    ] {
        assert_eq!(
            manifest.matches(&format!("\"{account}\": {{")).count(),
            1,
            "{manifest}"
        );
        assert!(
            manifest.contains(&format!(
                "\"{account}\": {{\n            \"reason\": \"{reason}\"\n"
            )),
            "{manifest}"
        );
    }
    // and the plan says whose words they are
    let plan = app_reader::plan(&app);
    for line in [
        "needs     http: answers the page's questions\n".to_string(),
        format!("needs     ipfs: {IPFS} (written by the build)\n"),
        "needs     setcode: puts new code in place\n".to_string(),
    ] {
        assert!(plan.contains(&line), "{plan}");
    }
}

/// One of the three that the build does not write for this app (it has
/// no query service, so no `http`) is a dependency like any other.
#[test]
fn one_the_build_does_not_write_for_this_app_is_like_any_other() {
    let app = taken("[pages]\n[dependencies]\nhttp = \"asks another app\"\n");
    assert_eq!(
        needs(&app),
        [("ipfs", IPFS, true), ("http", "asks another app", false)]
    );
}

/// The app's sentence is still a sentence.
#[test]
fn an_apps_own_sentence_is_words() {
    for written in ["\"\"", "\"  \"", "5"] {
        let fault = read(
            format!("account = \"x\"\n[service]\n[dependencies]\nipfs = {written}\n").as_bytes(),
            FILES,
            &no_text,
        )
        .unwrap_err();
        assert_eq!(
            fault.to_string(),
            "app.toml line 4: [dependencies] ipfs says in words why the app needs it: ipfs = \"why\""
        );
    }
}
