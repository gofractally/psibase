//! A client plugin without a view: its methods called with JSON arguments,
//! its events printed as JSON. The conversion by the module's schema is the
//! broker crate's ([`psibase_broker::reflect`]), shared with every host.
//!
//! This is what scripts and tests use, and what makes every client plugin
//! usable from a command line the day it exists.

use crate::driver::Driver;
use anyhow::{anyhow, bail, Context, Result};
use psibase_broker::reflect::Reflect;
pub use psibase_broker::reflect::{describe, typescript};
use psibase_client_plugin::envelope::{view_address, ERROR};
use psio::pssz::schema_ir::Schema;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// An app's client plugin, started, with its schema.
pub struct Plugin {
    pub service: String,
    pub schema: Schema,
    reflect: Reflect,
}

impl Plugin {
    /// Starts the app's client plugin under the driver's broker.
    pub fn start(driver: &mut Driver, service: &str) -> Result<Plugin> {
        let mut running = driver.plugin(service)?.start()?;
        let schema = running.schema()?;
        let reflect = Reflect::of(service, schema.clone())?;
        driver.broker.add_plugin(service, Box::new(running));
        // Standing in for the app's view: its events come here.
        driver.broker.listen(service);
        driver.stand_in(service);
        driver.settle();
        Ok(Plugin {
            service: service.to_string(),
            schema,
            reflect,
        })
    }

    /// An app's client plugin under the driver's broker, for calls made
    /// as its own view: the one that runs there already (another plugin
    /// called it), or started now.
    pub fn join(driver: &mut Driver, service: &str) -> Result<Plugin> {
        if !driver.broker.has(service) {
            return Plugin::start(driver, service);
        }
        driver.stand_in(service);
        // (Only its schema is read from this instance; it is not added.)
        let schema = driver.plugin(service)?.start()?.schema()?;
        let reflect = Reflect::of(service, schema.clone())?;
        Ok(Plugin {
            service: service.to_string(),
            schema,
            reflect,
        })
    }

    /// Calls a method with its arguments as JSON (an object by parameter
    /// name, or an array in order) and returns the result as JSON.
    pub async fn call(
        &self,
        driver: &mut Driver,
        method: &str,
        json: &str,
        events: &mut VecDeque<String>,
    ) -> Result<String> {
        let body = self
            .reflect
            .request_body(method, json)
            .map_err(|e| anyhow!("{e:#} (see `psicl describe {}`)", self.service))?;
        // The person's command, which this run passes to the plugin in
        // its view's place: a moment of the app's, taken before the
        // plugin hears of it ([`Driver::moment`]).
        driver.moment(&self.service);
        let id =
            driver
                .broker
                .request_as(&view_address(&self.service), &self.service, method, body);
        loop {
            driver.settle();
            for message in driver.broker.take_outside() {
                match message.in_reply_to {
                    Some(reply) if reply == id => {
                        if message.method == ERROR {
                            bail!(
                                "{}",
                                psio::from_pssz::<String>(&message.body)
                                    .unwrap_or_else(|_| "failed".into())
                            );
                        }
                        return self.reflect.result_json(method, &message.body);
                    }
                    Some(_) => {}
                    None => events.push_back(self.event_json(&message.method, &message.body)),
                }
            }
            // (Until something comes, or a time somebody set: the answer
            // and the end of the request's time are both of that kind.
            // The wait has no clock of its own.)
            driver.step(crate::driver::NO_LIMIT).await;
        }
    }

    /// The app's commands ([`psibase_client_plugin::command`]): the word
    /// of each, and how it is written on a command line.
    pub fn commands(&self) -> Vec<(String, String)> {
        use psibase_client_plugin::command::{NEXT, PREFIX};
        let mut out = Vec::new();
        for func in self
            .schema
            .interfaces
            .iter()
            .filter(|i| !i.name.ends_with(".events"))
            .flat_map(|i| i.funcs.iter())
        {
            let Some(word) = func.name.strip_prefix(PREFIX).filter(|_| func.name != NEXT) else {
                continue;
            };
            let mut usage = format!("psicl {} {}", self.service, word.replace('_', "-"));
            for param in &func.params {
                let ty = psibase_broker::reflect::type_text(&self.schema, &param.r#type);
                match ty.strip_suffix('?') {
                    Some(_) => usage.push_str(&format!(
                        " [--{} <{}>]",
                        param.name.replace('_', "-"),
                        param.name
                    )),
                    None => usage.push_str(&format!(" <{}>", param.name)),
                }
            }
            out.push((word.replace('_', "-"), usage));
        }
        out
    }

    /// One command line of the app, `psicl <app> <word> <words…>`, as the
    /// call it is: see [`CommandLine`].
    pub fn command_line(&self, word: &str, words: &[String]) -> Result<CommandLine> {
        let method = psibase_client_plugin::command::method_of(word);
        let Some((_, func)) = self.reflect.func(&method, false) else {
            let known: Vec<String> = self
                .commands()
                .into_iter()
                .map(|(_, usage)| format!("  {usage}"))
                .collect();
            if known.is_empty() {
                bail!("{} has no commands; `psicl {}` opens it, `psicl call {} <method> [json]` calls a method", self.service, self.service, self.service);
            }
            bail!(
                "{} has no command `{word}`. Its commands:\n{}\n{COMMAND_NOTE}",
                self.service,
                known.join("\n")
            );
        };
        let params: Vec<(String, String)> = func
            .params
            .iter()
            .map(|p| {
                (
                    p.name.clone(),
                    psibase_broker::reflect::type_text(&self.schema, &p.r#type),
                )
            })
            .collect();
        let mut values: Vec<Option<String>> = vec![None; params.len()];
        let mut line = CommandLine {
            method,
            json: String::new(),
            files: Vec::new(),
            save: None,
            yes: false,
        };
        let mut free: Vec<&String> = Vec::new();
        let mut at = 0;
        let mut only_words = false;
        while at < words.len() {
            let text = &words[at];
            at += 1;
            if only_words || !text.starts_with('-') || text == "-" {
                free.push(text);
                continue;
            }
            if text == "--" {
                only_words = true;
                continue;
            }
            if text == "--yes" {
                line.yes = true;
                continue;
            }
            let (name, mut value) = match text
                .strip_prefix("--")
                .and_then(|rest| rest.split_once('='))
            {
                Some((name, value)) => (name.to_string(), Some(value.to_string())),
                None => (text.trim_start_matches('-').to_string(), None),
            };
            let name = if text == "-o" {
                "output".to_string()
            } else {
                name.replace('-', "_")
            };
            let found = params.iter().position(|(param, _)| *param == name);
            if found.is_none() && name != "output" {
                bail!("`{word}` has no option {text}");
            }
            if value.is_none() {
                value = Some(
                    words
                        .get(at)
                        .ok_or_else(|| anyhow!("{text} needs a value"))?
                        .clone(),
                );
                at += 1;
            }
            match found {
                Some(index) => values[index] = value,
                None => line.save = value.map(std::path::PathBuf::from),
            }
        }
        // A required parameter is the next word; the words left over are
        // files of this computer, which the user named.
        let mut free = free.into_iter();
        let mut members = Vec::new();
        for ((name, ty), value) in params.iter().zip(values) {
            let optional = ty.ends_with('?');
            let value = match value {
                Some(value) => Some(value),
                None if optional => None,
                None => Some(
                    free.next()
                        .ok_or_else(|| anyhow!("`{word}` needs <{name}>"))?
                        .clone(),
                ),
            };
            let json = match value {
                None => "null".to_string(),
                Some(value) if ty.trim_end_matches('?') == "string" => {
                    psibase_broker::reflect::quoted(&value)
                }
                // A number, true or false: as it is written.
                Some(value) => match serde_json::from_str::<serde_json::Value>(&value) {
                    Ok(json) => json.to_string(),
                    Err(_) => psibase_broker::reflect::quoted(&value),
                },
            };
            members.push(format!("{}:{json}", psibase_broker::reflect::quoted(name)));
        }
        line.json = format!("{{{}}}", members.join(","));
        let here = std::env::current_dir().context("the current directory")?;
        for file in free {
            let path = here.join(file);
            if !path.exists() {
                bail!("there is no {file} here (a word that is not an option is a file or a folder of this computer)");
            }
            line.files.push(path);
        }
        Ok(line)
    }

    fn event_json(&self, name: &str, body: &[u8]) -> String {
        self.reflect.event_json(name, body)
    }

    /// Waits for an event named `name` (any, if empty), at most `limit`.
    pub async fn wait(
        &self,
        driver: &mut Driver,
        name: &str,
        limit: Duration,
        events: &mut VecDeque<String>,
    ) -> Result<String> {
        let wanted = format!("{{\"event\":{},", psibase_broker::reflect::quoted(name));
        let end = Instant::now() + limit;
        loop {
            driver.settle();
            for message in driver.broker.take_outside() {
                if message.in_reply_to.is_none() {
                    events.push_back(self.event_json(&message.method, &message.body));
                }
            }
            while let Some(event) = events.pop_front() {
                if name.is_empty() || event.starts_with(&wanted) {
                    return Ok(event);
                }
            }
            let now = Instant::now();
            if now >= end {
                bail!("no event `{name}` in {} s", limit.as_secs());
            }
            // (Until something comes or the caller's time is over, and
            // for nothing in between.)
            driver.step(end - now).await;
        }
    }
}

/// One line of an app's commands, read: the method and its arguments;
/// the files the user named, which the host takes as chosen by them (what
/// the plugin's `host.pick_files` then answers); where a file is to be
/// kept (`-o`, for its `host.save_file`); and `--yes`.
pub struct CommandLine {
    pub method: String,
    pub json: String,
    pub files: Vec<std::path::PathBuf>,
    pub save: Option<std::path::PathBuf>,
    pub yes: bool,
}

/// What is said with an app's list of commands.
pub const COMMAND_NOTE: &str = "A word that is not an option is a file or a folder of this computer: your shell completes it (Tab)\nand expands it (*.png, ~/site), and psicl takes each as chosen by you: the app reads those and no\nothers. -o <file> is where a file the command keeps goes. --yes approves its transactions.\npsicl's own options (-a <node>, --dev) go before the app's name.";

/// `psicl <app> <word> …`: one command of the app
/// ([`psibase_client_plugin::command`]). Its lines are printed as they
/// come; the plugin is asked again until the command is over.
pub async fn command(driver: &mut Driver, plugin: &Plugin, line: CommandLine) -> Result<()> {
    #[derive(serde::Deserialize)]
    struct Progress {
        lines: Vec<String>,
        done: bool,
    }
    let terminal = driver.terminal(0);
    terminal.given_files = (!line.files.is_empty()).then_some(line.files);
    terminal.given_save = line.save;
    let mut events = VecDeque::new();
    let mut answer = plugin
        .call(driver, &line.method, &line.json, &mut events)
        .await?;
    loop {
        let progress: Progress = serde_json::from_str(&answer).map_err(|_| {
            anyhow!(
                "{} is not a command: it does not answer with lines",
                line.method
            )
        })?;
        for text in progress.lines {
            println!("{text}");
        }
        if progress.done {
            return Ok(());
        }
        events.clear();
        answer = plugin
            .call(
                driver,
                psibase_client_plugin::command::NEXT,
                "",
                &mut events,
            )
            .await?;
    }
}

/// `psicl session`: commands on standard input, a line of JSON out for each.
///
/// ```text
/// call <method> [json]        {"ok": <result>}  or  {"error": "..."}
/// wait <event> [seconds]      {"event": "...", "args": {...}}  or  {"error": "..."}
/// events                      what was emitted and not yet reported, then {"ok": null}
/// ```
pub async fn session(driver: &mut Driver, plugin: &Plugin) -> Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            match line {
                Ok(line) => {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    session_on(driver, plugin, &mut rx).await
}

/// THE LOOP OF `psicl session`, on the lines it is given, until there are
/// no more. Between two lines the driver goes on (what the node sends,
/// what a module asked to be woken for). The loop WAITS FOR WHAT CAN
/// COME: a line, or the end of the driver's step, which ends when
/// something came or at a time somebody set. It has NO CLOCK OF ITS OWN:
/// while nothing happens it does not turn.
async fn session_on(
    driver: &mut Driver,
    plugin: &Plugin,
    lines: &mut tokio::sync::mpsc::UnboundedReceiver<String>,
) -> Result<()> {
    let mut events = VecDeque::new();
    let error = |e: anyhow::Error| {
        format!(
            "{{\"error\":{}}}",
            serde_json::Value::String(format!("{e:#}"))
        )
    };
    loop {
        let line = tokio::select! {
            line = lines.recv() => match line { Some(line) => line, None => return Ok(()) },
            _ = driver.step(crate::driver::NO_LIMIT) => continue,
        };
        let line = line.trim();
        let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
        let out = match command {
            "" => continue,
            "call" => {
                let (method, json) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
                match plugin.call(driver, method, json, &mut events).await {
                    Ok(result) => format!("{{\"ok\":{result}}}"),
                    Err(e) => error(e),
                }
            }
            "wait" => {
                let mut parts = rest.split_whitespace();
                let name = parts.next().unwrap_or("");
                let seconds: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(30);
                plugin
                    .wait(driver, name, Duration::from_secs(seconds), &mut events)
                    .await
                    .unwrap_or_else(error)
            }
            "events" => {
                for message in driver.broker.take_outside() {
                    if message.in_reply_to.is_none() {
                        events.push_back(plugin.event_json(&message.method, &message.body));
                    }
                }
                for event in events.drain(..) {
                    println!("{event}");
                }
                "{\"ok\":null}".to_string()
            }
            other => error(anyhow!("not a command: {other} (call, wait, events)")),
        };
        println!("{out}");
        use std::io::Write;
        std::io::stdout().flush().context("standard output")?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_client_plugin::command::Progress;

    mod probe {
        use super::Progress;
        psibase_client_plugin::interface! {
            pub trait Api = "probe" {
                fn cmd_upload(to: Option<String>) -> Progress;
                fn cmd_ls(path: String) -> Progress;
                fn cmd_resize(width: u32, name: Option<String>) -> Progress;
                fn cmd_next() -> Progress;
                fn other(x: u32);
            }
        }
    }

    fn plugin() -> Plugin {
        plugin_of("probe")
    }

    /// The probe's interface as the plugin of `service`.
    fn plugin_of(service: &str) -> Plugin {
        let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
        builder.insert_interface::<probe::api::Tag>().unwrap();
        builder.insert_argument_lists::<probe::api::Tag>().unwrap();
        let schema = builder.finish();
        Plugin {
            service: service.to_string(),
            schema: schema.clone(),
            reflect: Reflect::of(service, schema).unwrap(),
        }
    }

    /// A CALL THAT WAITS FOR ITS PLUGIN IS WOKEN BY NOTHING, AND ENDS WHEN
    /// THE ANSWER COMES. `Plugin::call` steps the driver until its answer
    /// is there; the step has no limit of the call's own. Seen as the
    /// call's task: while the plugin does not answer and nothing else
    /// happens, nothing wakes it. (One thing is due, four seconds on:
    /// the plugin, when it is asked, asks the host to wake it then. With
    /// that wake it answers the call.)
    ///
    /// FAULT CAUGHT: a limit of the call's own on the driver's step (as
    /// it was: a second).
    #[tokio::test]
    async fn a_call_that_waits_for_its_plugin_is_woken_by_nothing_and_ends_when_the_answer_comes() {
        use crate::driver::tests::{a_driver, at_rest_within, Polled};
        use psibase_client_plugin::envelope::{Envelope, HOST, OK};
        let (mut driver, shop, _home) = a_driver("call-rest", false);
        shop.will_send(HOST, 21, "sleep", &psio::to_pssz(&(4000u32,)));
        let plugin = plugin_of("shop");
        let (called, polls) = Polled::of(async move {
            let mut events = VecDeque::new();
            plugin
                .call(&mut driver, "other", r#"{"x":7}"#, &mut events)
                .await
        });
        let outside = async {
            let called = tokio::task::spawn_local(called);
            // THE PLUGIN DOES NOT ANSWER, and nothing else happens: nothing wakes the call.
            assert!(
                at_rest_within(&polls, 2).await,
                "the call's loop turns while it waits"
            );
            assert!(!called.is_finished(), "the call ended with no answer");
            let asked = shop
                .got()
                .into_iter()
                .rev()
                .find(|envelope| envelope.method == "other")
                .expect("the plugin was not asked");
            // THE ANSWER COMES, with the plugin's wake.
            shop.will_say(Envelope {
                instance: shop.instance(),
                in_reply_to: Some(asked.request),
                method: OK.to_string(),
                body: psio::to_pssz(&()),
                ..Envelope::default()
            });
            let answer = tokio::time::timeout(Duration::from_secs(10), called)
                .await
                .expect("the call did not end when its answer came")
                .unwrap();
            assert_eq!(answer.unwrap(), "null");
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// `call` is polled once and left: what it does before it first waits
    /// is done, and nothing is waited for.
    async fn once<F: std::future::Future>(call: F) {
        let mut call = std::pin::pin!(call);
        std::future::poll_fn(|cx| {
            let _ = std::future::Future::poll(call.as_mut(), cx);
            std::task::Poll::Ready(())
        })
        .await
    }

    /// A COMMAND THAT CALLS THE APP'S PLUGIN IS A MOMENT OF THAT APP, as a
    /// key in its view is: a subscription of the app's that is held since
    /// one came to nothing is asked for with it, where the wait is over.
    /// Inside the wait it asks nothing. (The plugin does not answer the
    /// command here: the call is polled once, which takes the moment and
    /// hands the plugin its request, and is left.)
    ///
    /// FAULT CAUGHT: a command's call that is no moment.
    #[tokio::test]
    async fn a_command_that_calls_the_apps_plugin_is_a_moment_of_that_app() {
        use crate::driver::tests::{Live, LIST, MARKET};
        let mut m = Live::of("command-moment", "alice", false);
        m.refused();
        let plugin = plugin_of(MARKET);
        let mut events = VecDeque::new();
        m.pass(1000);
        once(plugin.call(&mut m.driver, "other", r#"{"x":7}"#, &mut events)).await;
        assert!(m.sent().is_empty());
        m.pass(1000);
        once(plugin.call(&mut m.driver, "other", r#"{"x":7}"#, &mut events)).await;
        assert_eq!(m.sent(), [format!("ask 2 {LIST}")]);
    }

    /// A WAIT FOR AN EVENT IS WOKEN BY NOTHING WHILE NONE COMES, AND ENDS
    /// WHEN ITS TIME IS OVER. `Plugin::wait` steps the driver until the
    /// event is there or the caller's time has passed; the step has no
    /// limit of the wait's own in between. Seen as the wait's task:
    /// nothing wakes it for its four seconds, and then it says that no
    /// event came.
    ///
    /// FAULT CAUGHT: a limit of the wait's own on the driver's step (as
    /// it was: half a second).
    #[tokio::test]
    async fn a_wait_for_an_event_is_woken_by_nothing_while_none_comes_and_ends_when_its_time_is_over(
    ) {
        use crate::driver::tests::{a_driver, at_rest_within, Polled};
        let (mut driver, _shop, _home) = a_driver("wait-rest", false);
        let plugin = plugin_of("shop");
        let (waited, polls) = Polled::of(async move {
            let mut events = VecDeque::new();
            plugin
                .wait(&mut driver, "arrived", Duration::from_secs(4), &mut events)
                .await
        });
        let outside = async {
            let waited = tokio::task::spawn_local(waited);
            assert!(
                at_rest_within(&polls, 2).await,
                "the wait's loop turns while nothing comes"
            );
            assert!(!waited.is_finished(), "the wait ended before its time");
            let said = tokio::time::timeout(Duration::from_secs(10), waited)
                .await
                .expect("the wait did not end when its time was over")
                .unwrap();
            let said = format!("{:#}", said.expect_err("an event came"));
            assert_eq!(said, "no event `arrived` in 4 s");
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    /// A directory of this test's own with `a.txt` and `site/`; the test runs in it.
    fn here() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("psicl-command-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("site")).unwrap();
        std::fs::write(dir.join("a.txt"), b"a").unwrap();
        std::fs::write(dir.join("--odd"), b"o").unwrap();
        std::env::set_current_dir(&dir).unwrap();
        std::env::current_dir().unwrap()
    }

    /// WITH NOTHING HAPPENING, THE LOOP OF `psicl session` DOES NOT TURN.
    /// It waits for a line and for the driver's step, and has no clock of
    /// its own. Seen as the loop's task: nothing wakes it while no line
    /// comes; a line does (it is answered on standard output), and with
    /// no more lines the loop ends.
    ///
    /// FAULT CAUGHT: a limit of the loop's own on the driver's step (as
    /// it was: 200 ms).
    #[tokio::test]
    async fn the_loop_of_a_session_does_not_turn_while_nothing_happens() {
        use crate::driver::tests::{a_driver, at_rest, Polled};
        let (mut driver, _shop, _home) = a_driver("session-loop-rest", false);
        let plugin = plugin();
        let (lines, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let (looped, polls) =
            Polled::of(async move { session_on(&mut driver, &plugin, &mut rx).await });
        let outside = async {
            let looped = tokio::task::spawn_local(looped);
            assert!(at_rest(&polls).await, "the loop turns with nothing to do");
            lines.send("events".to_string()).unwrap();
            drop(lines);
            let ended = tokio::time::timeout(Duration::from_secs(10), looped).await;
            assert!(
                matches!(ended, Ok(Ok(Ok(())))),
                "the session's loop did not end with its lines"
            );
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    #[test]
    fn a_command_line_is_a_method_its_options_and_words_and_the_files_the_user_named() {
        let plugin = plugin();
        let dir = here();
        // An optional parameter is an option by name; the words left over are the user's files.
        let line = plugin
            .command_line("upload", &words("a.txt site --to @me/docs --yes"))
            .unwrap();
        assert_eq!(
            (line.method.as_str(), line.json.as_str(), line.yes),
            ("cmd_upload", r#"{"to":"@me/docs"}"#, true)
        );
        assert_eq!(line.files, [dir.join("a.txt"), dir.join("site")]);
        assert!(line.save.is_none());
        // Not given: null, written. `--name=value` is the same option.
        assert_eq!(
            plugin.command_line("upload", &words("a.txt")).unwrap().json,
            r#"{"to":null}"#
        );
        assert_eq!(
            plugin
                .command_line("upload", &words("--to=/x a.txt"))
                .unwrap()
                .json,
            r#"{"to":"/x"}"#
        );
        // A required parameter is the next word, and is not a file; `-o` is where a file is kept.
        let line = plugin
            .command_line("ls", &words("@bob/site -o out.bin"))
            .unwrap();
        assert_eq!(
            (line.json.as_str(), line.files.len(), line.save),
            (
                r#"{"path":"@bob/site"}"#,
                0,
                Some(std::path::PathBuf::from("out.bin"))
            )
        );
        // `#` is a character of a word like any other, first or inside (a file may be named by an account's
        // number, written `#` and 13 characters): the place reaches the plugin as it was typed.
        for place in ["@alice/to/#lahl5g6q6hxia", "to/a#b", "#lahl5g6q6hxia"] {
            let line = plugin.command_line("ls", &[place.to_string()]).unwrap();
            assert_eq!(
                (line.json, line.files.len()),
                (format!(r#"{{"path":"{place}"}}"#), 0)
            );
        }
        assert_eq!(
            plugin
                .command_line("upload", &words("a.txt --to @me/to/#box"))
                .unwrap()
                .json,
            r##"{"to":"@me/to/#box"}"##
        );
        // A number is written as one; text that looks like one stays text where text is asked for.
        assert_eq!(
            plugin
                .command_line("resize", &words("640 --name 7"))
                .unwrap()
                .json,
            r#"{"width":640,"name":"7"}"#
        );
        // After `--` everything is a word, whatever it begins with.
        assert_eq!(
            plugin
                .command_line("upload", &words("-- --odd"))
                .unwrap()
                .files,
            [dir.join("--odd")]
        );
        // What is wrong is said in words.
        let error = |word: &str, rest: &str| {
            format!(
                "{:#}",
                plugin.command_line(word, &words(rest)).err().unwrap()
            )
        };
        assert_eq!(error("ls", ""), "`ls` needs <path>");
        assert_eq!(error("upload", "--too x"), "`upload` has no option --too");
        assert_eq!(error("upload", "--to"), "--to needs a value");
        assert!(error("upload", "nothing.txt").starts_with("there is no nothing.txt here"));
        // A method that is not a command is not one; the commands are listed, with how files are named.
        let unknown = error("other", "");
        assert!(unknown.starts_with("probe has no command `other`. Its commands:\n  psicl probe upload [--to <to>]\n  psicl probe ls <path>\n  psicl probe resize <width> [--name <name>]\n"), "{unknown}");
        assert!(
            unknown.contains("your shell completes it (Tab)")
                && !unknown.contains("psicl probe next")
        );
        std::env::set_current_dir(std::env::temp_dir()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
