//! `[[install]]`: the install steps, the actions an app's account sends
//! each time the app is installed, after its code is set.

use app_reader::{
    manifest, plan, read, App, Argument, Step, MOST_DESCRIPTION_BYTES, MOST_MANIFEST_BYTES,
    MOST_NESTING, MOST_STEPS, MOST_STEP_BYTES,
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
        "{APP}[[install]]\nmethod = \"setup\"\n[install.arguments]\nroom = \"everyone\"\nseats = 12\nfar = -9007199254740991\nopen = true\nowners = [\"alice\", \"bob\"]\nnone = []\nlimits = {{ words = 500, strict = false }}\n[[install.arguments.rows]]\nname = \"a\"\n[[install.arguments.rows]]\nname = \"b\"\n"
    ));
    assert_eq!(
        app.install[0].arguments,
        [
            named("room", text("everyone")),
            named("seats", Argument::Whole(12)),
            named("far", Argument::Whole(-9_007_199_254_740_991)),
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
        "{APP}[[install]]\nmethod = \"init\"\n[[install]]\nmethod = \"say\"\nservice = \"rooms+1\"\narguments = {{ words = [\"a \\\"b\\\"\", \"c\"], times = 2, loud = false, to = {{ room = \"everyone\" }}, none = [] }}\n"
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
            "service": "rooms+1",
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
            "[[install]] method is empty: name the action the step sends",
        ),
        (
            "[[install]]\nmethod = 7\n",
            4,
            "[[install]] method is a text in quotes",
        ),
        (
            "[[install]]\nmethod = \"#kujd\"\n",
            4,
            "[[install]] method \"#kujd\" begins with `#`, which is how a method's number is written: a step names the action it sends by its name",
        ),
        (
            "[[install]]\nservice = \"tokens\"\nmethod = \"#\"\n",
            5,
            "[[install]] method \"#\" begins with `#`, which is how a method's number is written: a step names the action it sends by its name",
        ),
        (
            "[[install]]\nmethod = \"init\"\nservice = \"\"\n",
            5,
            "[[install]] service is empty: name the account the step is sent to, or take the line out and it is the app's own",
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
            "[[install]]\nmethod = \"init\"\nsender = { name = \"alice\" }\n",
            5,
            "[[install]] has no key `sender`: an install step is sent by the app's account and by no other. Take the line out",
        ),
        (
            "[[install]]\nmethod = \"init\"\nsender.name = \"alice\"\n",
            5,
            "[[install]] has no key `sender`: an install step is sent by the app's account and by no other. Take the line out",
        ),
        (
            "[[install]]\nmethod = \"init\"\n[install.sender]\nname = \"alice\"\n",
            5,
            "[[install]] has no key `sender`: an install step is sent by the app's account and by no other. Take the line out",
        ),
        (
            "[[install]]\nmethod = \"init\"\n[[install.arguments]]\nroom = \"everyone\"\n",
            5,
            "[[install]] arguments is a table of the action's arguments by name: arguments = { name = \"value\" }",
        ),
    ] {
        assert_eq!(
            refused(&format!("{APP}{written}")),
            format!("app.toml line {line}: {said}"),
            "{written}"
        );
    }
    for written in ["install = \"init\"", "install = [{ method = \"init\" }]"] {
        assert_eq!(
            refused(&format!("{written}\n{APP}")),
            "app.toml line 1: an install step is a table of its own: write [[install]] on a line, once for each step, and its keys under it (method = \"init\")",
            "{written}"
        );
    }
}

/// WHAT A STEP DOES NOT SAY AS SUCH IS SAID AS A TEXT: a number that is not
/// whole, a date, a time, and a whole number that a script reading
/// `psibase.json` cannot hold. The greatest whole number either side of
/// nought is 2^53 - 1.
#[test]
fn an_argument_a_step_does_not_say_as_such_is_refused() {
    let with = |value: &str| {
        format!("{APP}[[install]]\nmethod = \"init\"\narguments = {{ share = {value} }}\n")
    };
    for whole in [9_007_199_254_740_991_i64, -9_007_199_254_740_991] {
        assert_eq!(
            taken(&with(&whole.to_string())).install[0].arguments,
            [named("share", Argument::Whole(whole))]
        );
    }
    // (`1e3` and `2.0` are whole and are not written as whole numbers)
    for value in ["0.5", "1e3", "2.0", "inf", "nan"] {
        assert_eq!(
            refused(&with(value)),
            "app.toml line 5: [[install]] arguments: `share` holds a number that is not written as a whole number, which a step does not say as such: write a whole number with no point and no exponent, and any other as a text in quotes",
            "{value}"
        );
    }
    for value in ["[1979-05-27]", "07:32:00"] {
        assert_eq!(
            refused(&with(value)),
            "app.toml line 5: [[install]] arguments: `share` holds a date or a time, which a step does not say as such: write it as a text in quotes",
            "{value}"
        );
    }
    for value in [
        "9007199254740992",
        "-9007199254740992",
        "9223372036854775807",
        "-9223372036854775808",
        "[1, 9007199254740993]",
    ] {
        assert_eq!(
            refused(&with(value)),
            "app.toml line 5: [[install]] arguments: `share` holds a whole number of 2^53 or more either side of nought, which a script that reads psibase.json cannot hold: write it as a text in quotes",
            "{value}"
        );
    }
}

/// EVERY TEXT IS WRITTEN SO THAT `psibase.json` IS READ BACK AS IT WAS
/// SAID: a quote, a backslash and a control character by their escapes,
/// in a name as in a value; any other character as it is.
#[test]
fn the_manifest_says_each_argument_as_json() {
    let app = taken(&format!(
        "{APP}[[install]]\nmethod = \"init\"\n[install.arguments]\n\"a \\\"name\\\"\" = \"C:\\\\rooms\\t\\u0001\\u007F\\u009B\"\ngreeting = \"sch\u{f6}n, \u{4f60}\u{597d}\"\nowed = -12\nempty = {{}}\n[[install.arguments.rows]]\n[[install.arguments.rows]]\nname = \"b\"\n"
    ));
    assert_eq!(
        manifest(&app)
            .split_once("    \"install\": ")
            .expect("the manifest says the steps")
            .1,
        "[\n        {\n            \"service\": \"chat\",\n            \"method\": \"init\",\n            \"arguments\": {\n                \"a \\\"name\\\"\": \"C:\\\\rooms\\t\\u0001\\u007f\\u009b\",\n                \"greeting\": \"sch\u{f6}n, \u{4f60}\u{597d}\",\n                \"owed\": -12,\n                \"empty\": {},\n                \"rows\": [\n                    {},\n                    {\n                        \"name\": \"b\"\n                    }\n                ]\n            }\n        }\n    ]\n}\n"
    );
}

/// WHAT IS PRINTED OF A DESCRIPTION CANNOT MOVE THE TERMINAL'S CURSOR OR
/// END ITS LINE: such a character of a text is printed as its number, in
/// the plan and in a fault.
#[test]
fn a_text_is_printed_with_no_character_that_moves_the_cursor() {
    let app = taken(&format!(
        "{APP}[[install]]\nmethod = \"init\\u001b[2K\\nneeds     tokens\"\nservice = \"tokens\"\narguments = {{ \"a\\rb\" = 1 }}\n"
    ));
    let said = plan(&app);
    assert!(
        said.contains(
            "install   sends init\\u{1b}[2K\\u{a}needs     tokens to tokens, with a\\u{d}b\n"
        ),
        "{said}"
    );
    assert_eq!(said.matches(['\u{1b}', '\r']).count(), 0, "{said}");

    // (and none that turns the reading order, in the plan's lines and in
    // the psibase.json under them: the file holds each as its escape)
    let turned = "pays \u{202e}seef\u{2069} \u{200f}\u{061c}\u{2028}";
    let app = taken(&format!("{APP}[dependencies]\ntokens = \"{turned}\"\n"));
    assert!(app
        .dependencies
        .iter()
        .any(|needs| needs.account == "tokens" && needs.reason == turned));
    let said = plan(&app);
    assert!(
        said.contains("\"reason\": \"pays \\u202eseef\\u2069 \\u200f\\u061c\\u2028\""),
        "{said}"
    );
    assert!(
        said.contains("pays \\u{202e}seef\\u{2069} \\u{200f}\\u{61c}\\u{2028}"),
        "{said}"
    );
    assert_eq!(
        said.matches(|c: char| turned.contains(c) && !c.is_ascii())
            .count(),
        0,
        "{said}"
    );
    assert_eq!(
        refused(&format!(
            "{APP}[[install]]\nmethod = \"init\"\n\"wh\\u001ben\" = 1\n"
        )),
        "app.toml line 5: [[install]] has no key `wh\\u{1b}en`. A step's keys are: method, service, arguments"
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

/// A STEP SENT TO AN ACCOUNT OF THE APP IS SENT TO CODE THE APP HAS: the
/// app's own account is the code of `[service]`, `+1` of `[query]`,
/// `+<N+1>` of `[index.N]` and `+255` of `[validate]`. A step to another
/// app's account is that app's to answer.
#[test]
fn a_step_to_an_account_of_the_app_is_sent_to_code_it_has() {
    let files = ["query/q.cpp", "site/index.html"];
    let read = |description: &str| {
        read(description.as_bytes(), files, &no_text)
            .map(|app| app.install[0].service.clone())
            .map_err(|fault| fault.to_string())
    };
    let step = "[[install]]\nmethod = \"init\"\n";
    assert_eq!(
        read(&format!("account = \"chat\"\n[pages]\n{step}")),
        Err("app.toml line 3: this install step is sent to chat, which is read as an account of this app, and no part of the app is that account's code ([service] is the app's own account, [query] is +1, [index.N] is +<N+1>, [validate] is +255)".to_string())
    );
    assert_eq!(
        read(&format!("account = \"chat\"\n[query]\n{step}service = \"chat+2\"\n")),
        Err("app.toml line 3: this install step is sent to chat+2, which is read as an account of this app, and no part of the app is that account's code ([service] is the app's own account, [query] is +1, [index.N] is +<N+1>, [validate] is +255)".to_string())
    );
    assert_eq!(
        read(&format!(
            "account = \"chat\"\n[query]\n{step}service = \"chat+1\"\n"
        )),
        Ok("chat+1".to_string())
    );
    for other in ["chatter", "chat-rooms", "tokens"] {
        assert_eq!(
            read(&format!(
                "account = \"chat\"\n[pages]\n{step}service = \"{other}\"\n"
            )),
            Ok(other.to_string())
        );
    }

    let files = ["index3/i.cpp", "validate/v.cpp", "site/index.html"];
    let sent = |service: &str| {
        app_reader::read(
            format!("account = \"chat\"\n[index.3]\n[validate]\n{step}service = \"{service}\"\n")
                .as_bytes(),
            files,
            &no_text,
        )
        .map(|app| app.install[0].service.clone())
        .map_err(|fault| fault.to_string())
    };
    for has in ["chat+4", "chat+255"] {
        assert_eq!(sent(has), Ok(has.to_string()));
    }
    // (what follows the `+` is compared as written: no sub-account is
    // written `+`, `+04` or `+3`, the number of the table)
    for has_not in ["chat", "chat+1", "chat+3", "chat+", "chat+04"] {
        assert_eq!(
            sent(has_not),
            Err(format!("app.toml line 4: this install step is sent to {has_not}, which is read as an account of this app, and no part of the app is that account's code ([service] is the app's own account, [query] is +1, [index.N] is +<N+1>, [validate] is +255)")),
        );
    }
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
    assert!(manifest(&taken(&written(&fits))).contains(&said(&fits)));

    // (bytes, not characters: each of these is two)
    let wide = "\u{e9}".repeat(room / 2) + &"m".repeat(room % 2);
    assert!(manifest(&taken(&written(&wide))).contains(&said(&wide)));
    assert_eq!(
        refused(&written(&format!("{wide}\u{e9}"))),
        "app.toml line 3: this install step comes to 4098 bytes as psibase.json says it, and a step is at most 4096"
    );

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

/// `psibase.json` IS AT MOST [`MOST_MANIFEST_BYTES`] BYTES, steps and all:
/// that many are taken, and one more is refused, of the whole file.
#[test]
fn the_manifest_is_at_most_so_many_bytes() {
    assert_eq!(MOST_MANIFEST_BYTES, 16_384);
    let written = |reason: usize| {
        format!(
            "{APP}[dependencies]\ntransact = \"{}\"\n",
            "r".repeat(reason)
        )
    };
    let room = MOST_MANIFEST_BYTES + 1 - manifest(&taken(&written(1))).len();
    assert_eq!(manifest(&taken(&written(room))).len(), MOST_MANIFEST_BYTES);
    assert_eq!(
        refused(&written(room + 1)),
        "app.toml: the psibase.json of this description comes to 16385 bytes, and one is at most 16384, which is what the App Store reads of it. What makes it long: the pages' policy, the reasons of [dependencies] and the [[install]] steps"
    );

    // (four steps, each as long as a step may be, are past it together)
    let step = format!(
        "[[install]]\nmethod = \"init\"\narguments = {{ memo = \"{}\" }}\n",
        "m".repeat(MOST_STEP_BYTES - 200)
    );
    taken(&format!("{APP}{}", step.repeat(3)));
    assert!(refused(&format!("{APP}{}", step.repeat(4)))
        .starts_with("app.toml: the psibase.json of this description comes to "));
}

/// A STEP AT THE MOST, AND WHAT THE READER WRITES OF IT, ARE TWO FILES
/// (`tests/step-at-the-most/`): the description of one step of exactly
/// [`MOST_STEP_BYTES`] bytes whose arguments go [`MOST_NESTING`] deep, and
/// its `psibase.json`, byte for byte. Whoever else measures a step reads
/// the same two files, so the measures cannot part unseen: the step's
/// first text holds each kind of character that this reader writes in a
/// way of its own, and every one that it names beyond the controls.
#[test]
fn a_step_at_the_most_is_written_as_the_file_beside_it() {
    const DESCRIPTION: &str = include_str!("step-at-the-most/app.toml");
    const WRITTEN: &str = include_str!("step-at-the-most/psibase.json");
    assert_eq!(manifest(&taken(DESCRIPTION)), WRITTEN);

    // (the step, from its opening brace to its closing one, in bytes:
    // it holds characters of more than one byte, and escapes)
    let step = WRITTEN
        .split_once("    \"install\": [\n        ")
        .and_then(|(_, steps)| steps.strip_suffix("\n    ]\n}\n"))
        .expect("the file ends with its one step");
    assert_eq!(step.len(), MOST_STEP_BYTES);
    assert!(step.chars().count() < step.len());
    assert!(step.starts_with('{') && step.ends_with("        }"));
    // (U+0008 and U+000C by their numbers, never `\b` and `\f`; U+007F
    // to U+009F and what turns the reading order escaped; lower-case hex;
    // a character of four bytes as it is)
    assert!(
        step.contains(
            "\"C:\\\\rooms\\t\\u0001\\u0008\\u000c\\u007f\\u0085\\u061c\\u200e\\u200f\\u2028\\u2029\\u202a\\u202b\\u202c\\u202d\\u202e\\u2066\\u2067\\u2068\\u2069 sch\u{f6}n, \u{4f60}\u{597d} \u{1f600}\","
        ),
        "{step}"
    );

    assert_eq!(
        refused(&DESCRIPTION.replacen("fill = \"m", "fill = \"mm", 1)),
        "app.toml line 19: this install step comes to 4097 bytes as psibase.json says it, and a step is at most 4096"
    );
    for (innermost, deeper, line, name) in [
        ("[1, \"x\"]", "[[1, \"x\"]]", 29, "deep"),
        ("[\"eight\"]", "[[\"eight\"]]", 30, "d"),
    ] {
        assert_eq!(DESCRIPTION.matches(innermost).count(), 1);
        assert_eq!(
            refused(&DESCRIPTION.replacen(innermost, deeper, 1)),
            format!("app.toml line {line}: [[install]] arguments: `{name}` holds lists and tables more than {MOST_NESTING} deep")
        );
    }
}

/// A DESCRIPTION IS AT MOST [`MOST_DESCRIPTION_BYTES`] BYTES. One that is
/// longer is refused before it is read, whatever it holds.
#[test]
fn a_description_is_at_most_so_many_bytes() {
    assert_eq!(MOST_DESCRIPTION_BYTES, 65_536);
    let padded = |bytes: usize| format!("{APP}#{}\n", "c".repeat(bytes - APP.len() - 2));
    assert_eq!(padded(MOST_DESCRIPTION_BYTES).len(), MOST_DESCRIPTION_BYTES);
    taken(&padded(MOST_DESCRIPTION_BYTES));
    assert_eq!(
        refused(&padded(MOST_DESCRIPTION_BYTES + 1)),
        "app.toml: it is 65537 bytes, and a description is at most 65536"
    );

    // (one line of very many values is refused as the long step it is)
    let values = "0,".repeat(30_000);
    assert!(refused(&format!(
        "{APP}[[install]]\nmethod = \"init\"\narguments = {{ rows = [{values}] }}\n"
    ))
    .ends_with(" bytes as psibase.json says it, and a step is at most 4096"));
}
