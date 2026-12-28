//! Drive the exported view protocol, including the request that would open
//! the host's file chooser. The plugin tests cover generation and saving.
use psibase_client_plugin::{
    command::Progress,
    envelope::{Envelope, ERROR, HOST, OK},
    rt::testing as broker,
    term::{Frame, Key},
};
use pside_cli_view::__dispatcher as terminal;
use psio::{from_pssz, to_pssz};

fn press(codes: &[&str]) -> Vec<Envelope> {
    for (i, code) in codes.iter().enumerate() {
        let key = Key {
            code: code.to_string(),
            ..Default::default()
        };
        broker::request(terminal, HOST, 20 + i as u64, "key", to_pssz(&(key,)));
    }
    broker::sent()
}

fn screen(sent: &[Envelope]) -> String {
    let frame = sent.iter().rev().find(|e| e.method == "frame").unwrap();
    let (frame,) = from_pssz::<(Frame,)>(&frame.body).unwrap();
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            rows[usize::from(run.y)][usize::from(run.x) + i] = ch;
        }
    }
    rows.into_iter()
        .map(|r| r.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn selection_and_account_reach_the_project_command_only_on_enter() {
    broker::reset();
    broker::login(terminal, "", "pside", "aabb");
    broker::request(terminal, HOST, 1, "resize", to_pssz(&(100u16, 26u16)));
    let initial = screen(&broker::sent());
    assert!(initial.contains("New project"));
    assert!(initial.contains("> React"));
    let empty = press(&["Enter"]);
    assert!(!empty.iter().any(|e| e.method == "cmd_new"));
    let chosen = press(&["Down", "Tab", "a", "p", "q", "Backspace", "p"]);
    assert!(screen(&chosen).contains("services/app.rs"));
    assert!(screen(&chosen).contains("ui/App.tsx"));
    assert!(!chosen.iter().any(|e| e.method == "cmd_new"));

    for (template, keys) in [("rust", vec!["Enter"]), ("cpp", vec!["Down", "Enter"])] {
        let sent = press(&keys);
        let intent = sent.iter().find(|e| e.method == "cmd_new").unwrap();
        assert_eq!(intent.to, "pside");
        let (name, actual) = from_pssz::<(String, Option<String>)>(&intent.body).unwrap();
        assert_eq!(name, "app");
        assert_eq!(actual.as_deref(), Some(template));
        assert!(!press(&["Enter"]).iter().any(|e| e.method == "cmd_new"));
        if template == "rust" {
            broker::reply(
                terminal,
                intent.request,
                ERROR,
                to_pssz(&"Disk full".to_string()),
            );
            assert!(screen(&broker::sent()).contains("Disk full"));
        } else {
            let done = Progress::done(vec!["Saved app.zip".into()]);
            broker::reply(terminal, intent.request, OK, to_pssz(&done));
            assert!(screen(&broker::sent()).contains("Saved app.zip"));
        }
    }
    broker::reset();
}

#[test]
fn terminal_tools_call_the_plugin_and_keep_the_project_draft() {
    broker::reset();
    broker::login(terminal, "", "pside", "aabb");
    broker::request(terminal, HOST, 1, "resize", to_pssz(&(100u16, 26u16)));
    broker::sent();
    press(&["a", "p", "p"]);
    for (key, method) in [
        ("?", "cmd_help"),
        ("F2", "cmd_audit"),
        ("F3", "cmd_deps"),
        ("F4", "cmd_sdk"),
        ("F5", "cmd_test"),
    ] {
        let sent = press(&[key]);
        let intent = sent.iter().find(|e| e.method == method).unwrap();
        assert_eq!(intent.to, "pside");
        if key == "F5" {
            let args = from_pssz::<(String, Option<String>)>(&intent.body).unwrap();
            assert_eq!(args, ("tickets".into(), None));
        }
        assert!(!press(&["Enter"])
            .iter()
            .any(|e| e.method.starts_with("cmd_")));
        broker::reply(
            terminal,
            intent.request,
            OK,
            to_pssz(&Progress::done(vec!["Report from plugin".into()])),
        );
        assert!(screen(&broker::sent()).contains("Report from plugin"));
    }
    assert!(screen(&press(&["Esc"])).contains("app.zip"));
    broker::reset();
}
