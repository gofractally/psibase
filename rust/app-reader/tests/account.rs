//! The top of a description: the account the app runs as, which is a
//! primary account, and what a description does not say at all.

use app_reader::read;

const FILES: [&str; 3] = ["service/a.cpp", "validate/v.cpp", "site/index.html"];

fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

fn refused(description: &str) -> String {
    match read(description.as_bytes(), FILES, &no_text) {
        Ok(app) => panic!("read without a fault:\n{}", app_reader::plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

/// AN APP IS ONE PRIMARY ACCOUNT. A sub-account's name as the app's
/// account is refused where the description is read, whatever parts the
/// app has and whether it names its project or not: an app has its
/// sub-accounts through its parts.
#[test]
fn an_account_that_is_a_sub_account_is_refused() {
    let said = |account: &str| {
        format!("app.toml line 2: `account` is a primary account's name, and `{account}` is a sub-account: an app has its sub-accounts through its parts ([query] is +1, [index.N] is +<N+1>, [validate] is +255)")
    };
    for account in ["tickets+255", "tickets+1", "tickets+", "+255", "a+b+c"] {
        // with code and a project's name (which the code files take)
        assert_eq!(
            refused(&format!(
                "name = \"tickets-check\"\naccount = \"{account}\"\n[service]\n"
            )),
            said(account)
        );
        // with code and no name
        assert_eq!(
            refused(&format!("# an app\naccount = \"{account}\"\n[validate]\n")),
            said(account)
        );
        // with pages alone
        assert_eq!(
            refused(&format!("# an app\naccount = \"{account}\"\n[pages]\n")),
            said(account)
        );
    }
    // (a primary account is taken, and has that sub-account through its part)
    let app = read(
        b"account = \"tickets\"\n[service]\n[validate]\n",
        FILES,
        &no_text,
    )
    .unwrap_or_else(|fault| panic!("{fault}"));
    assert_eq!(
        app.code(),
        [
            ("server/tickets.wasm".to_string(), String::new()),
            (
                "server/tickets-validate.wasm".to_string(),
                "+255".to_string()
            )
        ]
    );
}

/// NOTHING IN A DESCRIPTION IS ABOUT TESTS. A `tests` table or key is
/// refused as any unknown one is, and told where an app's tests are.
#[test]
fn a_description_says_nothing_of_tests() {
    let says = "account, name, [service], [query], [index.N], [validate], [nodelocal], [plugin], [cli], [pages], [module.NAME], [lib.NAME], [dependencies], [[install]]";
    let said = format!("`tests` is not something an app.toml says. What it can say: {says}. An app's tests are the file tests/web.ts; nothing here describes them");
    for written in ["[tests]\nentry = \"tests/web.ts\"\n", "[tests.browser]\n"] {
        assert_eq!(
            refused(&format!("account = \"x\"\n[service]\n{written}")),
            format!("app.toml line 3: {said}")
        );
    }
    // (a key of that name, which is written above the first table)
    assert_eq!(
        refused("account = \"x\"\ntests = \"tests/web.ts\"\n[service]\n"),
        format!("app.toml line 2: {said}")
    );
    // (another unknown table is told the list, and no more)
    assert_eq!(
        refused("account = \"x\"\n[service]\n[test]\n"),
        format!(
            "app.toml line 3: `test` is not something an app.toml says. What it can say: {says}"
        )
    );
}
