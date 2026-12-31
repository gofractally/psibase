//! `[[install]]`: the install steps, the actions an app's account sends
//! each time the app is installed, after its code is set.

use app_reader::{
    manifest, plan, read, App, Argument, Step, MOST_NESTING, MOST_STEPS, MOST_STEP_BYTES,
};

const FILES: [&str; 2] = ["service/a.cpp", "site/index.html"];

fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &no_text).unwrap_or_else(|fault| panic!("{fault}"))
}

fn refused(description: &str) -> String {
    match read(description.as_bytes(), FILES, &no_text) {
        Ok(app) => panic!("read without a fault:\n{}", plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

const APP: &str = "account = \"chat\"\n[service]\n";

fn text(text: &str) -> Argument {
    Argument::Text(text.to_string())
}

fn named(name: &str, value: Argument) -> (String, Argument) {
    (name.to_string(), value)
}

/// A STEP IS AN ACTION THE APP'S ACCOUNT SENDS. The steps are kept in the
/// order written. A step with no `service` is sent to the app's own
/// account, and one with no `arguments` has none.
#[test]
fn a_step_names_its_method_and_is_sent_to_the_apps_account_unless_it_names_another() {
    let app = taken(&format!(
        "{APP}[[install]]\nmethod = \"init\"\n\n[[install]]\nservice = \"tokens\"\nmethod = \"open\"\narguments = {{ token = \"psi\" }}\n"
    ));
    assert_eq!(
        app.install,
        [
            Step {
                service: "chat".to_string(),
                method: "init".to_string(),
                arguments: vec![],
            },
            Step {
                service: "tokens".to_string(),
                method: "open".to_string(),
                arguments: vec![named("token", text("psi"))],
            },
        ]
    );
    let said = plan(&app);
    assert!(
        said.contains("install   sends init to chat\ninstall   sends open to tokens, with token\n"),
        "{said}"
    );
}

/// THE ARGUMENTS ARE WRITTEN AS THEY ARE SAID: a text, a whole number,
/// yes or no, and lists and tables of those, each in the order written,
/// whichever of TOML's ways of writing a table or a list is used.
#[test]
fn arguments_are_texts_whole_numbers_yes_or_no_lists_and_tables() {
    let app = taken(&format!(
        "{APP}[[install]]\nmethod = \"setup\"\n[install.arguments]\nroom = \"everyone\"\nseats = 12\nfar = -9223372036854775808\nopen = true\nowners = [\"alice\", \"bob\"]\nnone = []\nlimits = {{ words = 500, strict = false }}\n[[install.arguments.rows]]\nname = \"a\"\n[[install.arguments.rows]]\nname = \"b\"\n"
    ));
    assert_eq!(
        app.install[0].arguments,
        [
            named("room", text("everyone")),
            named("seats", Argument::Whole(12)),
            named("far", Argument::Whole(i64::MIN)),
            named("open", Argument::Bool(true)),
            named("owners", Argument::List(vec![text("alice"), text("bob")])),
            named("none", Argument::List(vec![])),
            named(
                "limits",
                Argument::Table(vec![
                    named("words", Argument::Whole(500)),
                    named("strict", Argument::Bool(false)),
                ])
            ),
            named(
                "rows",
                Argument::List(vec![
                    Argument::Table(vec![named("name", text("a"))]),
                    Argument::Table(vec![named("name", text("b"))]),
                ])
            ),
        ]
    );
}

/// `psibase.json` SAYS THE STEPS LAST, as a list in the order written:
/// each the service, the method and, where it has any, the arguments.
#[test]
fn the_manifest_says_the_steps_last_and_in_order() {
    let app = taken(&format!(
        "{APP}[[install]]\nmethod = \"init\"\n[[install]]\nmethod = \"say\"\nservice = \"chat+1\"\narguments = {{ words = [\"a \\\"b\\\"\", \"c\"], times = 2, loud = false, to = {{ room = \"everyone\" }}, none = [] }}\n"
    ));
    assert_eq!(
        manifest(&app),
        r#"{
    "account": "chat",
    "code": {
        "server/chat.wasm": ""
    },
    "dependencies": {
        "ipfs": {
            "reason": "keeps the app's folder"
        },
        "setcode": {
            "reason": "sets the account's code when the folder is deployed"
        }
    },
    "install": [
        {
            "service": "chat",
            "method": "init"
        },
        {
            "service": "chat+1",
            "method": "say",
            "arguments": {
                "words": [
                    "a \"b\"",
                    "c"
                ],
                "times": 2,
                "loud": false,
                "to": {
                    "room": "everyone"
                },
                "none": []
            }
        }
    ]
}
"#
    );
}

/// AN APP WITH NO STEP HAS THE `psibase.json` IT HAD before a description
/// could say a step: byte for byte, with no member for the steps.
#[test]
fn an_app_with_no_step_has_the_manifest_it_had() {
    let app = taken(
        "account = \"chat\"\n[service]\n[pages]\nsingle-page = true\n[dependencies]\ntransact = \"runs the actions\"\n",
    );
    assert!(app.install.is_empty());
    assert_eq!(
        manifest(&app),
        r#"{
    "account": "chat",
    "code": {
        "server/chat.wasm": ""
    },
    "site": {
        "single-page": true,
        "content-policy": "default-src 'self';script-src 'self';style-src 'self' 'unsafe-inline';img-src 'self' data:;font-src 'self';connect-src 'self';frame-src supervisor.{{root}} vault.{{root}};frame-ancestors 'self' home.{{root}};base-uri 'none';form-action 'self';object-src 'none';"
    },
    "dependencies": {
        "ipfs": {
            "reason": "keeps the app's folder, and serves the site from it"
        },
        "setcode": {
            "reason": "sets the account's code when the folder is deployed"
        },
        "transact": {
            "reason": "runs the actions"
        }
    }
}
"#
    );
    assert!(!plan(&app).contains("install"));
}

/// A STEP THAT IS NOT WRITTEN AS ONE IS REFUSED IN WORDS, on its line.
#[test]
fn a_step_that_is_not_written_as_one_is_refused() {
    for (written, line, said) in [
        (
            "[install]\nmethod = \"init\"\n",
            3,
            "an install step is a table of its own: write [[install]] on a line, once for each step, and its keys under it (method = \"init\")",
        ),
        (
            "[[install]]\nservice = \"chat\"\n",
            3,
            "[[install]] names the action it sends: method = \"init\"",
        ),
        (
            "[[install]]\nmethod = \"\"\n",
            4,
            "[[install]] method is a text in quotes",
        ),
        (
            "[[install]]\nmethod = 7\n",
            4,
            "[[install]] method is a text in quotes",
        ),
        (
            "[[install]]\nmethod = \"init\"\nservice = \"\"\n",
            5,
            "[[install]] service is a text in quotes",
        ),
        (
            "[[install]]\nmethod = \"init\"\nservice = [\"chat\"]\n",
            5,
            "[[install]] service is a text in quotes",
        ),
        (
            "[[install]]\nmethod = \"init\"\nsender = \"alice\"\n",
            5,
            "[[install]] has no key `sender`: an install step is sent by the app's account and by no other. Take the line out",
        ),
        (
            "[[install]]\nmethod = \"init\"\nwhen = \"first\"\n",
            5,
            "[[install]] has no key `when`. A step's keys are: method, service, arguments",
        ),
        (
            "[[install]]\nmethod = \"init\"\narguments = [\"everyone\"]\n",
            5,
            "[[install]] arguments is a table of the action's arguments by name: arguments = { name = \"value\" }",
        ),
        (
            "[[install]]\nmethod = \"init\"\narguments = { share = 0.5 }\n",
            5,
            "[[install]] arguments: `share` holds a number with a fraction or a date, which a step does not say as such: write it as a text in quotes",
        ),
        (
            "[[install]]\nmethod = \"init\"\n[install.arguments]\nfrom = [1979-05-27]\n",
            6,
            "[[install]] arguments: `from` holds a number with a fraction or a date, which a step does not say as such: write it as a text in quotes",
        ),
    ] {
        assert_eq!(
            refused(&format!("{APP}{written}")),
            format!("app.toml line {line}: {said}"),
            "{written}"
        );
    }
    assert_eq!(
        refused(&format!("install = \"init\"\n{APP}")),
        "app.toml line 1: an install step is a table of its own: write [[install]] on a line, once for each step, and its keys under it (method = \"init\")"
    );
}

/// THE SENDER IS THE APP'S ACCOUNT, so an app with no account has no
/// step.
#[test]
fn an_app_with_no_account_has_no_step() {
    assert_eq!(
        refused("[pages]\n[[install]]\nmethod = \"init\"\n"),
        "app.toml line 2: an install step is sent by the app's account, and this app has none: write account = \"...\" at the top"
    );
}

/// AN APP HAS AT MOST [`MOST_STEPS`] STEPS. That many are taken; one more
/// is refused on its own line.
#[test]
fn an_app_has_at_most_so_many_steps() {
    assert_eq!(MOST_STEPS, 16);
    let steps = |count: usize| format!("{APP}{}", "[[install]]\nmethod = \"init\"\n".repeat(count));
    assert_eq!(taken(&steps(MOST_STEPS)).install.len(), MOST_STEPS);
    assert_eq!(
        refused(&steps(MOST_STEPS + 1)),
        format!(
            "app.toml line {}: an app has at most 16 install steps, and this is one more",
            3 + 2 * MOST_STEPS
        )
    );
}

/// A STEP IS AT MOST [`MOST_STEP_BYTES`] BYTES AS `psibase.json` SAYS IT,
/// from its opening brace to its closing one. A step of exactly that
/// many is taken, and is that text in the manifest; one byte more is
/// refused. The service's and the method's texts count as the arguments
/// do.
#[test]
fn a_step_is_at_most_so_many_bytes_as_the_manifest_says_it() {
    assert_eq!(MOST_STEP_BYTES, 4096);
    let said = |memo: &str| {
        format!("{{\n            \"service\": \"chat\",\n            \"method\": \"init\",\n            \"arguments\": {{\n                \"memo\": \"{memo}\"\n            }}\n        }}")
    };
    let room = MOST_STEP_BYTES - said("").len();
    let written = |memo: &str| {
        format!("{APP}[[install]]\nmethod = \"init\"\narguments = {{ memo = \"{memo}\" }}\n")
    };

    let fits = "m".repeat(room);
    assert_eq!(said(&fits).len(), MOST_STEP_BYTES);
    assert!(manifest(&taken(&written(&fits))).contains(&said(&fits)));

    assert_eq!(
        refused(&written(&"m".repeat(room + 1))),
        "app.toml line 3: this install step comes to 4097 bytes as psibase.json says it, and a step is at most 4096"
    );
    let long = "a".repeat(MOST_STEP_BYTES);
    for key in ["method", "service"] {
        let other = if key == "method" {
            ""
        } else {
            "method = \"init\"\n"
        };
        let fault = refused(&format!("{APP}[[install]]\n{other}{key} = \"{long}\"\n"));
        assert!(
            fault.starts_with("app.toml line 3: this install step comes to ")
                && fault.ends_with(" bytes as psibase.json says it, and a step is at most 4096"),
            "{key}: {fault}"
        );
    }
}

/// LISTS AND TABLES ARE AT MOST [`MOST_NESTING`] ONE INSIDE ANOTHER among
/// a step's arguments, the table `arguments` itself not counted. That
/// many are taken; one more is refused, by the argument's name.
#[test]
fn lists_and_tables_are_at_most_so_many_deep() {
    assert_eq!(MOST_NESTING, 8);
    let lists = |deep: usize| {
        format!(
            "{APP}[[install]]\nmethod = \"init\"\narguments = {{ rows = {}1{} }}\n",
            "[".repeat(deep),
            "]".repeat(deep)
        )
    };
    let mut innermost = &taken(&lists(MOST_NESTING)).install[0].arguments[0]
        .1
        .clone();
    let mut deep = 0;
    while let Argument::List(values) = innermost {
        innermost = &values[0];
        deep += 1;
    }
    assert_eq!((deep, innermost), (MOST_NESTING, &Argument::Whole(1)));
    let said =
        "app.toml line 5: [[install]] arguments: `rows` holds lists and tables more than 8 deep";
    assert_eq!(refused(&lists(MOST_NESTING + 1)), said);

    let tables = |deep: usize| {
        format!(
            "{APP}[[install]]\nmethod = \"init\"\narguments = {{ rows = {}{} }}\n",
            "{ rows = ".repeat(deep - 1) + "{ last = 1 ",
            "}".repeat(deep)
        )
    };
    taken(&tables(MOST_NESTING));
    assert_eq!(refused(&tables(MOST_NESTING + 1)), said);

    // (a list of tables written with [[...]] is a list and, inside it, a table)
    let rows = |under: usize| {
        let place = format!("install.arguments{}", ".in".repeat(under));
        format!("{APP}[[install]]\nmethod = \"init\"\n[[{place}.rows]]\nlast = 1\n")
    };
    taken(&rows(MOST_NESTING - 2));
    assert!(refused(&rows(MOST_NESTING - 1)).ends_with("holds lists and tables more than 8 deep"));
}

/// `[[install]]` IS AMONG WHAT A DESCRIPTION SAYS: a table that is not
/// known is told so.
#[test]
fn install_is_among_what_a_description_says() {
    assert!(refused(&format!("{APP}[instal]\n")).ends_with("[dependencies], [[install]]"));
}
