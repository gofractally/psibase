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
        driver.command_begins(id, &self.service);
        loop {
            let left = driver.settle();
            for message in driver.broker.take_outside() {
                match message.in_reply_to {
                    Some(reply) if reply == id => {
                        driver.command_over(id);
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
            // THE ANSWER IS NOT THERE. Where a subscription that is this
            // command's own is held (one made for its request, or one of
            // the app it was sent to) and nothing is on its way that
            // could bring the answer, the command ends here, told that
            // the app is not live: no view of this run has a bar to say
            // so, and waiting for the request's time would say nothing
            // ([`Driver::not_live`]). The next command is the moment that
            // asks again.
            // THE LOOK IS MADE ONLY WHERE THE BURST ABOVE LEFT NO WORK.
            // What a burst left at its most is on its way and is in no
            // list the look reads: a plugin that asks the host one thing
            // after another, each answered at once, has no call open
            // between two bursts, and its next one lies in the broker's
            // queue. A command is not told "not live" in the middle of
            // such a chain: the step below carries it on.
            // ITS REQUEST IS WITHDRAWN BEFORE IT ENDS, as a view's that
            // the view lets go of (`views.rs`): the broker keeps nothing
            // of it, what still comes for it is dropped, and the plugin
            // that serves it is told that nobody waits for it.
            if !left {
                if let Some(words) = driver.not_live(id) {
                    driver.broker.cancel_as(&view_address(&self.service), id);
                    driver.settle();
                    bail!("{words}");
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
///
/// THE `error` LINE OF A `call` says beside `error` what is known of the
/// transactions that were sent while that call ran ([`sent_members`]):
///
/// ```text
/// {"error": "...", "transaction": "applied", "block": N}    one was applied
/// {"error": "...", "transaction": "unknown-outcome"}        none is known to be
///                                                           applied, and the outcome
///                                                           of one is not known
/// {"error": "..."}                                          neither
/// ```
///
/// An `ok` line says nothing of them.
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
    loop {
        let line = tokio::select! {
            line = lines.recv() => match line { Some(line) => line, None => return Ok(()) },
            _ = driver.step(crate::driver::NO_LIMIT) => continue,
        };
        for out in session_line(driver, plugin, &line, &mut events).await {
            println!("{out}");
        }
        use std::io::Write;
        std::io::stdout().flush().context("standard output")?;
    }
}

/// ONE LINE OF `psicl session` IS CARRIED OUT: the lines it is answered
/// with, in their order (none for an empty line).
///
/// A `call` IS A COMMAND OF ITS OWN: what its `error` line says of a
/// transaction is of those that were sent while THIS call ran, so the
/// record of them begins anew with it ([`Driver::new_command`]) and is
/// read when it ends ([`Driver::known`]).
pub(crate) async fn session_line(
    driver: &mut Driver,
    plugin: &Plugin,
    line: &str,
    events: &mut VecDeque<String>,
) -> Vec<String> {
    let error = |e: anyhow::Error, members: &str| {
        format!(
            "{{\"error\":{}{members}}}",
            serde_json::Value::String(format!("{e:#}"))
        )
    };
    let line = line.trim();
    let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
    match command {
        "" => Vec::new(),
        "call" => {
            let (method, json) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
            driver.new_command();
            match plugin.call(driver, method, json, events).await {
                Ok(result) => vec![format!("{{\"ok\":{result}}}")],
                Err(e) => vec![error(e, &sent_members(&driver.known()))],
            }
        }
        "wait" => {
            let mut parts = rest.split_whitespace();
            let name = parts.next().unwrap_or("");
            let seconds: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(30);
            let waited = plugin
                .wait(driver, name, Duration::from_secs(seconds), events)
                .await;
            vec![waited.unwrap_or_else(|e| error(e, ""))]
        }
        "events" => {
            for message in driver.broker.take_outside() {
                if message.in_reply_to.is_none() {
                    events.push_back(plugin.event_json(&message.method, &message.body));
                }
            }
            let mut out: Vec<String> = events.drain(..).collect();
            out.push("{\"ok\":null}".to_string());
            out
        }
        other => vec![error(
            anyhow!("not a command: {other} (call, wait, events)"),
            "",
        )],
    }
}

/// WHAT THE `error` LINE OF A SESSION'S `call` SAYS BESIDE `error` of the
/// transactions that were sent while the call ran (`known`), as members
/// of the line's object, each after a comma:
///   - one WAS APPLIED: `"transaction":"applied","block":N`, the newest
///     block one of them is in. (Also where the outcome of another is not
///     known.) It is the same for one the call's own request sent and for
///     one a plugin sent of its own accord meanwhile;
///   - none is known to be applied and THE OUTCOME OF ONE IS NOT KNOWN:
///     `"transaction":"unknown-outcome"`;
///   - neither: nothing.
fn sent_members(known: &crate::driver::Known) -> String {
    use psibase_client_plugin::kind::UNKNOWN_OUTCOME;
    match (known.block(), known.not_known) {
        (Some(block), _) => format!(",\"transaction\":\"{APPLIED}\",\"block\":{block}"),
        (None, 0) => String::new(),
        (None, _) => format!(",\"transaction\":\"{UNKNOWN_OUTCOME}\""),
    }
}

/// What `transaction` is on a session's `error` line where one was
/// applied ([`sent_members`]).
const APPLIED: &str = "applied";

#[cfg(test)]
pub(crate) mod tests {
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
    pub(crate) fn plugin_of(service: &str) -> Plugin {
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

    // -----------------------------------------------------------------
    // A command that waits for its plugin while a subscription of its own
    // is held (one made for its request, or one of the app it was sent
    // to): where nothing is on its way that could bring its answer it
    // ends at once, told that the app is not live (`Driver::not_live`).
    // In most of these the command is sent to the bank, whose own
    // subscription is held, and what is or is not on its way is a
    // subscription of the market's.

    /// What such a command is told, where the held subscription is
    /// `app`'s: AS A RUN OF ONE COMMAND IS TOLD IT, which these tests'
    /// calls are (none begins as a session's line does).
    fn not_live(app: &str) -> Option<Came> {
        Some(Err(format!("{}{A_NEW_RUN_ASKS}", on_hold(app))))
    }

    /// The words of an end at the hold up to who asks again.
    fn on_hold(app: &str) -> String {
        format!("not-live: updates of {app} are on hold since a subscription came to nothing, and this command has no answer.")
    }

    /// Who asks again, as a run of one command is told it.
    const A_NEW_RUN_ASKS: &str = " This run does not ask again; a new run asks again at once.";

    /// The `error` line of a session's `call` that ended in `words`.
    fn error_line(words: &str) -> Vec<String> {
        vec![format!(
            "{{\"error\":{}}}",
            serde_json::Value::String(words.to_string())
        )]
    }

    /// `line` of a session is carried out, with nothing waited for: the
    /// lines it is answered with. None: it waits.
    async fn a_line(m: &mut crate::driver::tests::Live, app: &str, line: &str) -> Vec<String> {
        let plugin = plugin_of(app);
        let mut events = VecDeque::new();
        let mut carried_out =
            std::pin::pin!(session_line(&mut m.driver, &plugin, line, &mut events));
        for _ in 0..3 {
            let polled = std::future::poll_fn(|cx| {
                std::task::Poll::Ready(std::future::Future::poll(carried_out.as_mut(), cx))
            })
            .await;
            if let std::task::Poll::Ready(lines) = polled {
                return lines;
            }
        }
        vec!["it waits".to_string()]
    }

    /// IN A SESSION THE WORDS NAME WHAT IS LEFT OF THE WAIT, in whole
    /// seconds rounded up, and in a run of one command they name none.
    /// The bank's subscription was refused and its next one is held: the
    /// wait is 2 s from the refusal. Half a second later a session's
    /// `call` line ends at the hold: 1.5 s are left, and the line says
    /// that a command in 2 seconds or later asks again. A second after
    /// that (half a second is left): in 1 second or later. THE SAME
    /// COMMAND AS A RUN OF ITS OWN, before either: no wait is named; this
    /// run does not ask again, and a new run asks at once.
    /// THE FAULTS: a session's line told as a run of one command is (and
    /// the other way round); what is left of the wait rounded down; and
    /// the whole wait named, not what is left of it.
    #[tokio::test]
    async fn a_sessions_line_names_what_is_left_of_the_wait_and_a_run_of_one_command_names_none() {
        let mut m = a_bank_at_its_own_hold("command-wait-named", Answers::WhenLive);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let one_run = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        m.pass(500);
        let first = a_line(&mut m, "bank", r#"call other {"x":7}"#).await;
        m.pass(1000);
        let second = a_line(&mut m, "bank", r#"call other {"x":7}"#).await;
        let in_a_session = |wait: &str| {
            error_line(&format!(
                "{} A command sent in {wait} or later asks again.",
                on_hold("bank")
            ))
        };
        assert_eq!(
            (one_run, first, second, m.sent()),
            (
                not_live("bank"),
                in_a_session("2 seconds"),
                in_a_session("1 second"),
                Vec::<String>::new()
            )
        );
    }

    /// A GUEST'S COMMAND IS NOT TOLD THAT ANYTHING ASKS AGAIN: IT IS TOLD
    /// THAT NOBODY IS SIGNED IN AND THAT SIGNING IN COMES FIRST. Nobody is
    /// signed in and the node knows this client as a guest. The bank's
    /// plugin subscribes: failed at once as not signed in; it asks again
    /// at once, and that one is held. A command to the bank ends at the
    /// hold, in the guest's words; in a session's line the same words,
    /// and no wait is named. The node was asked nothing.
    /// THE FAULTS: a guest told what a signed-in person is (that a run,
    /// or a later command, asks again).
    #[tokio::test]
    async fn a_guests_command_at_the_hold_is_told_to_sign_in_first_and_not_that_anything_asks_again(
    ) {
        let mut m = crate::driver::tests::Live::of("command-guest", "", false);
        m.known_as_a_guest();
        m.live();
        let asks = crate::driver::tests::a_subscription_to;
        let bank = keeps_up_and_tells(asks, ACCOUNTS, Answers::WhenLive, Met::default());
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        poked(&mut m, "bank");
        m.sent();
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let one_run = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        let in_a_session = a_line(&mut m, "bank", r#"call other {"x":7}"#).await;
        let words = "not-live: nobody is signed in, so updates of bank are not followed, and this command has no answer. Sign in first.";
        assert_eq!(
            (one_run, in_a_session, m.sent()),
            (
                Some(Err(words.to_string())),
                error_line(words),
                Vec::<String>::new()
            )
        );
    }

    /// HOW A PLAYED PLUGIN ANSWERS A COMMAND (the probe's `other`).
    #[derive(Clone, Copy, PartialEq)]
    pub(crate) enum Answers {
        /// At once.
        AtOnce,
        /// When its subscription has its first answer: every command that
        /// waits is answered then. Asked while it has no subscription, it
        /// subscribes.
        WhenLive,
        /// Never.
        Never,
    }

    /// A PLUGIN THAT KEEPS ITS SUBSCRIPTION UP, played
    /// (`crate::driver::tests::Acting`): it subscribes to the pql request
    /// `query` when the host pokes it, and AGAIN AT ONCE whenever its
    /// subscription fails or ends, as plugins do. A command is answered as
    /// `answers` says.
    pub(crate) fn keeps_up(
        query: &'static str,
        answers: Answers,
    ) -> impl psibase_broker::ModuleIo + 'static {
        keeps_up_as(crate::driver::tests::a_subscription_to, query, answers)
    }

    /// [`keeps_up`], its subscription made by `asks` (the plugin's
    /// instance, its request's number, the query).
    pub(crate) fn keeps_up_as(
        asks: fn(u64, u64, &str) -> psibase_client_plugin::envelope::Envelope,
        query: &'static str,
        answers: Answers,
    ) -> impl psibase_broker::ModuleIo + 'static {
        keeps_up_and_tells(asks, query, answers, Met::default())
    }

    /// WHAT A PLAYED PLUGIN THAT KEEPS ITS SUBSCRIPTION UP MET OF COMMANDS
    /// ([`keeps_up_and_tells`]), each by its request's number as the
    /// plugin was given it, in the order it happened: the commands it was
    /// asked; those of them it was told that nobody waits for any more
    /// (the host's `cancel`); and those it answered.
    #[derive(Clone, Default)]
    struct Met {
        asked: std::rc::Rc<std::cell::RefCell<Vec<u64>>>,
        withdrawn: std::rc::Rc<std::cell::RefCell<Vec<u64>>>,
        answered: std::rc::Rc<std::cell::RefCell<Vec<u64>>>,
    }

    /// [`keeps_up_as`], and what the plugin meets of commands is written
    /// into `met`. A COMMAND IT IS TOLD NOBODY WAITS FOR ANY MORE IS
    /// ANSWERED NO MORE: it leaves those that wait for the subscription.
    fn keeps_up_and_tells(
        asks: fn(u64, u64, &str) -> psibase_client_plugin::envelope::Envelope,
        query: &'static str,
        answers: Answers,
        met: Met,
    ) -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{its_answer_to, Acting};
        use psibase_client_plugin::envelope::{CANCEL, NEXT};
        // Its last request; the request its subscription is; whether that
        // one was answered; and the commands that wait for it.
        let (mut number, mut sub, mut live) = (200u64, None::<u64>, false);
        let mut waiting: Vec<u64> = Vec::new();
        Acting::of(move |instance, heard| {
            let mut says = Vec::new();
            let answer = |request: u64| {
                met.answered.borrow_mut().push(request);
                its_answer_to(instance, request)
            };
            let subscribes = match (heard.in_reply_to, heard.method.as_str()) {
                (None, "poke") => sub.is_none(),
                (None, "other") => {
                    met.asked.borrow_mut().push(heard.request);
                    match answers {
                        Answers::Never => false,
                        Answers::WhenLive if !live => {
                            waiting.push(heard.request);
                            sub.is_none()
                        }
                        _ => {
                            says.push(answer(heard.request));
                            false
                        }
                    }
                }
                // Nobody waits for a command any more: it is not answered.
                (None, CANCEL) => {
                    if let Ok(request) = psio::from_pssz::<u64>(&heard.body) {
                        met.withdrawn.borrow_mut().push(request);
                        waiting.retain(|waits| *waits != request);
                    }
                    false
                }
                // Its subscription failed, or ended: it asks again at once.
                (of, ERROR) if of.is_some() && of == sub => true,
                // Its subscription's answer.
                (of, NEXT) if of.is_some() && of == sub => {
                    live = true;
                    says.extend(waiting.drain(..).map(&answer));
                    false
                }
                _ => false,
            };
            if subscribes {
                number += 1;
                (sub, live) = (Some(number), false);
                says.push(asks(instance, number, query));
            }
            says
        })
    }

    /// What the bank's plugin of these tests subscribes to.
    const ACCOUNTS: &str = "{ accounts }";

    /// A psicl with a broker of its own (the event socket played, and
    /// live) and THE BANK'S PLUGIN, PLAYED ([`keeps_up`]): it keeps up a
    /// subscription of its own and answers a command as `answers` says.
    /// THE BANK HAS NO VIEW HERE: this run's command stands in for it, and
    /// is answered as a command's run is. (The market, which the driver of
    /// these tests comes with, has a view at the one terminal.)
    fn a_bank(name: &str, answers: Answers) -> crate::driver::tests::Live {
        a_bank_that_tells(name, answers).0
    }

    /// [`a_bank`], and what its plugin meets of commands ([`Met`]).
    fn a_bank_that_tells(name: &str, answers: Answers) -> (crate::driver::tests::Live, Met) {
        let mut m = crate::driver::tests::Live::of(name, "alice", false);
        m.live();
        let met = Met::default();
        let asks = crate::driver::tests::a_subscription_to;
        let bank = keeps_up_and_tells(asks, ACCOUNTS, answers, met.clone());
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        (m, met)
    }

    /// Every request that is open in the broker, and how many of them
    /// are calls to the host: where the two are the same, NO REQUEST TO A
    /// PLUGIN IS OPEN.
    fn open(m: &crate::driver::tests::Live) -> (usize, usize) {
        let broker = &m.driver.broker;
        (broker.open_requests(), broker.open_host_calls().len())
    }

    /// [`a_bank`], AND THE MARKET'S SUBSCRIPTION WAS REFUSED AND ITS
    /// PLUGIN'S NEXT ONE IS HELD (`Live::refused`): a hold that is not of
    /// the app a command of these tests is sent to, and that the market's
    /// plugin made of its own accord.
    fn a_bank_beside_the_held_market(name: &str, answers: Answers) -> crate::driver::tests::Live {
        let mut m = a_bank(name, answers);
        m.refused();
        m
    }

    /// [`a_bank`], AND THE BANK'S OWN SUBSCRIPTION WAS REFUSED AND ITS
    /// PLUGIN'S NEXT ONE IS HELD: the hold is of the app a command of
    /// these tests is sent to. (What the socket was sent for it is taken
    /// here: a test reads what came after.)
    fn a_bank_at_its_own_hold(name: &str, answers: Answers) -> crate::driver::tests::Live {
        let mut m = a_bank(name, answers);
        poked(&mut m, "bank");
        m.refuses(1);
        m.sent();
        m
    }

    /// The host pokes `app`'s plugin: one that keeps a subscription up
    /// subscribes.
    fn poked(m: &mut crate::driver::tests::Live, app: &str) {
        m.driver.broker.notify(app, "poke", vec![]);
        m.driver.settle();
    }

    /// What a call came to, with an error as its words.
    type Came = std::result::Result<String, String>;

    /// `call` is polled up to three times with nothing waited for in
    /// between: what it comes to AT ONCE, with what is there already.
    /// None: it waits for something that is not there. (No time passes:
    /// a call that ends here did not end by a limit.)
    async fn at_once<F>(mut call: std::pin::Pin<&mut F>) -> Option<Came>
    where
        F: std::future::Future<Output = Result<String>>,
    {
        for _ in 0..3 {
            let polled = std::future::poll_fn(|cx| {
                std::task::Poll::Ready(std::future::Future::poll(call.as_mut(), cx))
            })
            .await;
            if let std::task::Poll::Ready(came) = polled {
                return Some(came.map_err(|error| format!("{error:#}")));
            }
        }
        None
    }

    /// `call` is polled at once ([`at_once`]); where it waits, `then`
    /// happens and it is polled at once again. Whether it waited, and what
    /// it came to.
    async fn waits_until<F>(
        mut call: std::pin::Pin<&mut F>,
        then: impl FnOnce(),
    ) -> (bool, Option<Came>)
    where
        F: std::future::Future<Output = Result<String>>,
    {
        match at_once(call.as_mut()).await {
            Some(came) => (false, Some(came)),
            None => {
                then();
                (true, at_once(call).await)
            }
        }
    }

    /// What the socket was sent, as `Live::sent` tells it.
    fn lines(said: &[&str]) -> Vec<String> {
        said.iter().map(|said| said.to_string()).collect()
    }

    /// A COMMAND WHOSE PLUGIN'S SUBSCRIPTION IS REFUSED ENDS AT ONCE, TOLD
    /// THAT THE APP IS NOT LIVE. The command asks the bank's plugin, which
    /// subscribes and will answer when its first answer is there. The
    /// node refuses the subscription; the plugin asks again at once, and
    /// that one is held. Nothing is on its way now that could bring the
    /// command its answer: it ends as failed, in the fixed words, with no
    /// time passed (it did not wait for its request's time). AND THE
    /// PLUGIN DID NOT TURN: the node was asked once.
    /// THE FAULTS: a command that does not look (it waits on); and no hold
    /// (the plugin's next one is asked for, and the command waits for it).
    #[tokio::test]
    async fn a_command_whose_plugins_subscription_is_refused_and_held_ends_at_once_told_not_live() {
        let mut m = a_bank("command-refused", Answers::WhenLive);
        // (What the node will say of the subscription 1.)
        m.wire().refuses(1);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (ended, m.sent(), m.held()),
            (
                not_live("bank"),
                lines(&["ask 1 { accounts }", "stop 1"]),
                1
            )
        );
    }

    /// A COMMAND WHOSE ANSWER COMES IN THE SAME STEP IS ANSWERED, THOUGH A
    /// SUBSCRIPTION IS HELD. The bank's subscription was refused and its
    /// next one is held; the command asks the plugin something it answers
    /// at once. THE FAULT: the look made before the answer is taken: the
    /// command ends as "not live" with its answer there.
    #[tokio::test]
    async fn a_command_whose_answer_comes_in_the_same_step_is_answered_though_one_is_held() {
        let mut m = a_bank("command-answered", Answers::AtOnce);
        poked(&mut m, "bank");
        m.refuses(1);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let answered = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!((m.held(), answered), (1, Some(Ok("null".to_string()))));
    }

    /// THE BANK'S PLUGIN WITH A CHAIN THROUGH THE HOST, played. It keeps a
    /// subscription of its own up, as [`keeps_up`] does: asked for when
    /// the host pokes it, and again at once when it fails. A COMMAND IS
    /// ANSWERED AFTER `links` CALLS TO THE HOST, each made for it when the
    /// one before was answered: EVERY CHAIN HAS AN END, so that a case in
    /// which nothing else ends the chain ends too, and says so. The host
    /// answers each at once and asks the node nothing (whose account a
    /// spelling is that is no name: nobody's), so a link is one turn of a
    /// burst, and between two bursts the plugin has no call open: its
    /// next one lies in the broker's queue.
    fn chains(links: u64) -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{a_subscription_to, its_answer_to, to_the_host, Acting};
        // Its last request; the request its subscription is; the command
        // it serves, the links made for it, and the one that is open.
        let (mut number, mut sub) = (200u64, None::<u64>);
        let (mut command, mut made, mut link) = (None::<u64>, 0u64, None::<u64>);
        Acting::of(move |instance, heard| {
            let mut says = Vec::new();
            let subscribes = match (heard.in_reply_to, heard.method.as_str()) {
                (None, "poke") => sub.is_none(),
                (of, ERROR) => of.is_some() && of == sub,
                _ => false,
            };
            if subscribes {
                number += 1;
                sub = Some(number);
                says.push(a_subscription_to(instance, number, ACCOUNTS));
            }
            let goes_on = match (heard.in_reply_to, heard.method.as_str()) {
                (None, "other") => {
                    (command, made) = (Some(heard.request), 0);
                    true
                }
                (of, _) => of.is_some() && of == link,
            };
            if let (true, Some(request)) = (goes_on, command) {
                if links == made {
                    (command, link) = (None, None);
                    says.push(its_answer_to(instance, request));
                } else {
                    number += 1;
                    made += 1;
                    link = Some(number);
                    let nobody = psio::to_pssz(&("#1".to_string(),));
                    says.push(to_the_host(
                        instance,
                        Some(request),
                        number,
                        "account_of",
                        nobody,
                    ));
                }
            }
            says
        })
    }

    /// A psicl with a broker of its own (the event socket played, and
    /// live) and the bank's plugin with a chain through the host
    /// ([`chains`]).
    fn a_bank_with_a_chain(name: &str, links: u64) -> crate::driver::tests::Live {
        let mut m = crate::driver::tests::Live::of(name, "alice", false);
        m.live();
        m.driver.broker.add_plugin("bank", Box::new(chains(links)));
        m.driver.settle();
        m
    }

    /// The turns of one burst (`Driver::settle`): the broker's figure.
    const BURST: u64 = psibase_broker::broker::MAX_IN_A_PASS as u64;

    /// A COMMAND WHOSE ANSWER COMES AT THE END OF A CHAIN LONGER THAN A
    /// BURST IS ANSWERED, THOUGH A SUBSCRIPTION OF ITS OWN IS HELD. The
    /// bank's subscription was refused and its next one is held. The
    /// command asks the plugin, which asks the host one thing after
    /// another, a burst and a little of them, each answered at once, and
    /// then answers. When the command's own burst is over the chain is in
    /// its middle: no call to the host is open but the held one, and the
    /// plugin's next call lies in the broker's queue. THE COMMAND DOES NOT
    /// LOOK THERE: it steps, the chain comes to its end, and the answer
    /// is taken, with nothing waited for.
    ///
    /// FAULT CAUGHT: the look made whatever the burst said (the command is
    /// told "not live" in the middle of the chain, and its request is
    /// withdrawn).
    #[tokio::test]
    async fn a_command_whose_answer_ends_a_chain_longer_than_a_burst_is_answered_though_one_is_held(
    ) {
        let mut m = a_bank_with_a_chain("command-chain", BURST + 7);
        poked(&mut m, "bank");
        m.refuses(1);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let answered = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!((m.held(), answered), (1, Some(Ok("null".to_string()))));
    }

    /// A COMMAND WHOSE PLUGIN'S CHAIN GOES ON PAST ITS REQUEST'S TIME IS
    /// ENDED AT THAT TIME, in the broker's words. The plugin asks the
    /// host one thing after another for the command, for many bursts
    /// before it would answer: every burst the command lives to see
    /// leaves work, and every step of the driver is over after its one
    /// burst. Such a step tells the broker the time as every other does,
    /// and the command's request, whose time is over, is ended there: the
    /// command fails with "timed out". (No time passes here. The driver's
    /// clock is moved past a request's time before the command begins,
    /// after a burst told the broker the time: the request is given its
    /// time from what the broker knows, and the time is over when the
    /// broker is next told it, in the command's first step.)
    ///
    /// FAULTS CAUGHT: the time not told in a step whose burst left work
    /// (the command goes on with the chain, and is not ended in the
    /// steps it is given here); the count of a burst lost (the command's
    /// own burst takes the chain to its end, and the command is
    /// answered: with a chain that has no end that burst would not come
    /// back).
    #[tokio::test]
    async fn a_command_whose_plugins_chain_goes_on_past_its_requests_time_is_ended_at_that_time() {
        use psibase_broker::broker::REQUEST_TIMEOUT_MS;
        let mut m = a_bank_with_a_chain("command-chain-past-its-time", 64 * BURST);
        m.pass(REQUEST_TIMEOUT_MS + 1);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(ended, Some(Err("timed out".to_string())));
    }

    /// THE NEXT COMMAND INSIDE THE WAIT ENDS IN THE SAME WORDS AND ASKS THE
    /// NODE NOTHING; ONE AFTER THE WAIT IS ANSWERED. The bank's
    /// subscription was refused and its next one is held. A command a
    /// second later is a moment inside the wait: nothing is passed on, and
    /// it ends in the words. A command after the wait is the moment that
    /// passes the held one on: the node answers it, the plugin answers
    /// the command. AND THE COMMAND THAT ENDED WAS WITHDRAWN: the plugin
    /// was told that nobody waits for the first, and it answers ONE
    /// command, the second. THE FAULTS: a command that does not look:
    /// inside the wait it waits on for an answer nothing brings; and a
    /// command that ends at the hold and leaves its request standing: the
    /// plugin is told nothing and answers both.
    #[tokio::test]
    async fn the_next_command_inside_the_wait_ends_in_the_words_and_one_after_it_is_answered() {
        let (mut m, met) = a_bank_that_tells("command-next", Answers::WhenLive);
        poked(&mut m, "bank");
        m.refuses(1);
        m.sent();
        let (plugin, wire) = (plugin_of("bank"), m.wire());
        let mut events = VecDeque::new();
        m.pass(1000);
        let inside = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        let asked_inside = m.sent();
        m.pass(1000);
        // (What the node will say of the subscription that is passed on.)
        wire.answers(2);
        let after = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        // (The two commands, as the plugin was given them.)
        let asked = met.asked.borrow().clone();
        let (first, second) = asked.split_at(asked.len().min(1));
        assert_eq!(
            (
                (inside, asked_inside, after, m.sent()),
                asked.len(),
                met.withdrawn.borrow().as_slice(),
                met.answered.borrow().as_slice()
            ),
            (
                (
                    not_live("bank"),
                    lines(&[]),
                    Some(Ok("null".to_string())),
                    lines(&["ask 2 { accounts }"])
                ),
                2,
                first,
                second
            )
        );
    }

    /// A COMMAND THAT ENDS AT THE HOLD LEAVES NO REQUEST OF ITS OWN IN THE
    /// BROKER. The bank's subscription was refused and its next one is
    /// held: that call to the host is the one request that is open. A
    /// command inside the wait ends in the words; the same sent again
    /// ends in them too. After each, what the broker holds is what it
    /// held before: the held call, and no request to a plugin. THE FAULT:
    /// a command that ends at the hold and leaves its request standing:
    /// one more is open after each.
    #[tokio::test]
    async fn a_command_that_ends_at_the_hold_leaves_no_request_of_its_own_in_the_broker() {
        let mut m = a_bank("command-withdrawn", Answers::WhenLive);
        poked(&mut m, "bank");
        m.refuses(1);
        let before = open(&m);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        m.pass(1000);
        let first = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        let after_one = open(&m);
        let again = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            ((first, after_one), (again, open(&m)), before),
            (
                (not_live("bank"), (1, 1)),
                (not_live("bank"), (1, 1)),
                (1, 1)
            )
        );
    }

    /// WHAT THE PLUGIN DOES WHEN IT IS TOLD IS DONE BEFORE THE COMMAND
    /// ENDS. The bank's plugin, played, lets go of its subscription when
    /// it is told that nobody waits for a command. Its subscription was
    /// refused and its next one is held; a command inside the wait ends
    /// in the words. By then the held call is let go of too: nothing is
    /// open in the broker. THE FAULT: the plugin told, and what it sends
    /// in the same turn left for a later step of the driver: the held
    /// call is still open when the command has ended.
    #[tokio::test]
    async fn what_a_plugin_does_when_its_command_is_withdrawn_is_done_before_the_command_ends() {
        use crate::driver::tests::{a_subscription_to, to_the_host, Acting, Live};
        use psibase_client_plugin::envelope::CANCEL;
        let mut m = Live::of("command-withdrawn-turn", "alice", false);
        m.live();
        // (Its last request: its subscription, made when it is poked and
        // again when one fails.)
        let mut number = 200u64;
        let bank = Acting::of(move |instance, heard| {
            let its_own = psio::to_pssz(&number);
            match (heard.in_reply_to, heard.method.as_str()) {
                (None, "poke") | (Some(_), ERROR) => {
                    number += 1;
                    vec![a_subscription_to(instance, number, ACCOUNTS)]
                }
                (None, CANCEL) => vec![to_the_host(instance, None, 0, CANCEL, its_own)],
                _ => Vec::new(),
            }
        });
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        poked(&mut m, "bank");
        m.refuses(1);
        let before = open(&m);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (before, ended, open(&m)),
            ((1, 1), not_live("bank"), (0, 0))
        );
    }

    /// A SUBSCRIPTION THAT WAS SENT AND HAS NO ANSWER YET IS WAITED FOR:
    /// THE NODE OWES IT ITS FIRST ANSWER. The bank's own subscription is
    /// held, and the market's plugin has subscribed (sent). The command
    /// asks the bank's plugin, which waits for its subscription: THE
    /// COMMAND WAITS while the node owes the market's its first answer.
    /// The node answers it; nothing is on its way any more, and the
    /// command ends at the hold, in the words. THE FAULT: no subscription
    /// is owed anything: the command ends at once, while an answer is on
    /// its way.
    #[tokio::test]
    async fn a_command_waits_for_the_first_answer_of_a_subscription_that_was_sent() {
        use crate::driver::tests::LIST;
        let mut m = a_bank_at_its_own_hold("command-owed", Answers::WhenLive);
        m.subscribes(LIST);
        let (plugin, wire) = (plugin_of("bank"), m.wire());
        let mut events = VecDeque::new();
        let (waited, ended) = waits_until(
            std::pin::pin!(plugin.call(&mut m.driver, "other", r#"{"x":7}"#, &mut events)),
            || wire.answers(2),
        )
        .await;
        assert_eq!(
            (waited, ended, m.sent(), m.held()),
            (true, not_live("bank"), lines(&["ask 2 { markets }"]), 1)
        );
    }

    /// ... AND NOT WHEN ITS SOCKET HAS CLOSED AND NO CONNECTION IS BEING
    /// MADE. The same, and the connection drops before the node answered:
    /// the market's subscription is over (its plugin asks again at once,
    /// and the socket keeps that one for its next connection), and the
    /// socket pauses before it connects again, on its own clock. Nothing
    /// is on its way: the command ends at the hold, in the words. THE
    /// FAULT: the socket's word not looked at: a subscription with no
    /// answer is owed one after its socket closed, and the command waits
    /// on.
    #[tokio::test]
    async fn a_command_does_not_wait_for_a_subscription_whose_socket_closed_and_pauses() {
        use crate::driver::tests::LIST;
        use crate::events::{Connection, Event};
        let mut m = a_bank_at_its_own_hold("command-closed", Answers::WhenLive);
        m.subscribes(LIST);
        // (The market's plugin keeps its subscription up.)
        m.will_subscribe(LIST);
        let (plugin, wire) = (plugin_of("bank"), m.wire());
        let lost = psibase_client_plugin::failure(
            psibase_client_plugin::kind::LOST,
            "the connection dropped",
        );
        let mut events = VecDeque::new();
        let (waited, ended) = waits_until(
            std::pin::pin!(plugin.call(&mut m.driver, "other", r#"{"x":7}"#, &mut events)),
            || {
                let reason = lost.clone();
                wire.says(Event::Ended { sub: 2, reason });
                wire.says(Event::State(Connection::Reconnecting(lost.clone())));
            },
        )
        .await;
        assert_eq!(
            (waited, ended, m.sent()),
            (
                true,
                not_live("bank"),
                lines(&["ask 2 { markets }", "ask 3 { markets }"])
            )
        );
    }

    /// WHEN THE SOCKET HAS SAID THAT ITS PAUSE IS OVER, A CONNECTION IS ON
    /// ITS WAY, AND A COMMAND WAITS FOR IT. The bank's own subscription is
    /// held. The connection had dropped, and the socket has said that it
    /// connects again; the market's plugin subscribes (kept for that
    /// connection). The command asks the bank's plugin: THE COMMAND
    /// WAITS. The connection lives and the node answers the market's;
    /// nothing is on its way any more, and the command ends at the hold,
    /// in the words. THE FAULT: only the state's word looked at
    /// ("connecting again" stands for the pause too): the command ends
    /// at once, while a connection is being made.
    #[tokio::test]
    async fn a_command_waits_while_the_socket_makes_its_next_connection() {
        use crate::driver::tests::LIST;
        use crate::events::{Connection, Event};
        let mut m = a_bank_at_its_own_hold("command-connects", Answers::WhenLive);
        let lost = psibase_client_plugin::failure(
            psibase_client_plugin::kind::LOST,
            "the connection dropped",
        );
        m.socket_says(Event::State(Connection::Reconnecting(lost)));
        m.socket_says(Event::Connects);
        m.subscribes(LIST);
        let (plugin, wire) = (plugin_of("bank"), m.wire());
        let mut events = VecDeque::new();
        let (waited, ended) = waits_until(
            std::pin::pin!(plugin.call(&mut m.driver, "other", r#"{"x":7}"#, &mut events)),
            || {
                wire.says(Event::State(Connection::Live));
                wire.answers(2);
            },
        )
        .await;
        assert_eq!((waited, ended), (true, not_live("bank")));
    }

    /// A PAUSE THAT COMES AFTER A CONNECTION THAT WAS BEING MADE IS A PAUSE
    /// AGAIN. The bank's own subscription is held. The connection had
    /// dropped; the socket said that its pause is over and that it
    /// connects; that connection came to nothing too, and the socket
    /// pauses once more. The market's plugin subscribes: the socket keeps
    /// that for its next connection, and nothing is on its way. The
    /// command asks the bank's plugin and ends at the hold, in the words,
    /// with no time passed. THE FAULT: the socket's word that it connects
    /// kept through its later states: a subscription with no answer is
    /// owed one through every later pause, and the command waits on.
    #[tokio::test]
    async fn a_command_does_not_wait_through_a_pause_that_follows_a_connection_being_made() {
        use crate::driver::tests::LIST;
        use crate::events::{Connection, Event};
        let mut m = a_bank_at_its_own_hold("command-pause-again", Answers::WhenLive);
        let lost = psibase_client_plugin::failure(
            psibase_client_plugin::kind::LOST,
            "the connection dropped",
        );
        m.socket_says(Event::State(Connection::Reconnecting(lost.clone())));
        m.socket_says(Event::Connects);
        m.socket_says(Event::State(Connection::Reconnecting(lost)));
        m.subscribes(LIST);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (ended, m.sent()),
            (not_live("bank"), lines(&["ask 2 { markets }"]))
        );
    }

    /// A SOCKET THAT HAS SAID NO WORD YET IS BEING MADE: WHAT IT WAS GIVEN
    /// IS WAITED FOR. The socket has said nothing: its first connection is
    /// being made. The bank's own subscription is held, and the market's
    /// plugin subscribes: that one is given the socket. The command asks
    /// the bank's plugin: THE COMMAND WAITS, for the node owes that
    /// subscription its first answer. The socket lives and the node
    /// answers it; nothing is on its way any more, and the command ends
    /// at the hold, in the words. THE FAULT: a socket that has said no
    /// word taken for one that brings nothing: the command ends at once,
    /// while the first connection is being made.
    #[tokio::test]
    async fn a_command_waits_while_the_sockets_first_connection_is_being_made() {
        use crate::driver::tests::{Live, LIST};
        use crate::events::{Connection, Event};
        let mut m = Live::of("command-first-connection", "alice", false);
        let bank = keeps_up(ACCOUNTS, Answers::WhenLive);
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        poked(&mut m, "bank");
        m.refuses(1);
        m.subscribes(LIST);
        let (plugin, wire) = (plugin_of("bank"), m.wire());
        let mut events = VecDeque::new();
        let (waited, ended) = waits_until(
            std::pin::pin!(plugin.call(&mut m.driver, "other", r#"{"x":7}"#, &mut events)),
            || {
                wire.says(Event::State(Connection::Live));
                wire.answers(2);
            },
        )
        .await;
        assert_eq!((waited, ended), (true, not_live("bank")));
    }

    /// A SUBSCRIPTION THAT WAS ANSWERED IS NOT WAITED FOR. The bank's own
    /// subscription is held; the market's was answered and stands. The
    /// command asks the bank's plugin something it never answers: nothing
    /// is owed (one that stands may be updated, and nothing says when),
    /// and the command ends in the words. THE FAULT: a subscription owed
    /// an answer for as long as it stands: the command waits on.
    #[tokio::test]
    async fn a_command_does_not_wait_for_a_subscription_that_was_answered_and_stands() {
        use crate::driver::tests::LIST;
        let mut m = a_bank_at_its_own_hold("command-standing", Answers::Never);
        m.subscribes(LIST);
        m.answers(2);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (ended, m.sent()),
            (not_live("bank"), lines(&["ask 2 { markets }"]))
        );
    }

    /// THE BANK'S PLUGIN, PLAYED, WITH A CLOCK OF ITS OWN. It subscribes
    /// when the host pokes it, and again at once when its subscription
    /// fails. Asked by a command (the probe's `other`) it asks the host
    /// `clock`, with `body`, while it serves the command, and does not
    /// answer the command.
    fn a_bank_with_a_clock(
        clock: &'static str,
        body: Vec<u8>,
    ) -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{a_subscription_to, to_the_host, Acting};
        // (Its last subscription's request.)
        let mut number = 200u64;
        Acting::of(move |instance, heard| {
            match (heard.in_reply_to, heard.method.as_str()) {
                (None, "other") => {
                    let serving = Some(heard.request);
                    vec![to_the_host(instance, serving, 21, clock, body.clone())]
                }
                // Poked, or its subscription failed: it subscribes.
                (None, "poke") => {
                    number += 1;
                    vec![a_subscription_to(instance, number, ACCOUNTS)]
                }
                (of, ERROR) if of == Some(number) => {
                    number += 1;
                    vec![a_subscription_to(instance, number, ACCOUNTS)]
                }
                _ => Vec::new(),
            }
        })
    }

    /// A PLUGIN'S OWN CLOCK IS NOT WAITED FOR. The bank's own subscription
    /// is held. Asked by the command, the bank's plugin asks the host to
    /// wake it in a minute (`sleep`) and does not answer: the command ends
    /// in the words. THE FAULT: a clock of the plugin's counted as
    /// something owed: the command waits for the minute.
    #[tokio::test]
    async fn a_command_does_not_wait_for_a_clock_of_its_plugins() {
        let mut m = crate::driver::tests::Live::of("command-clock", "alice", false);
        m.live();
        let bank = a_bank_with_a_clock("sleep", psio::to_pssz(&(60_000u32,)));
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        poked(&mut m, "bank");
        m.refuses(1);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(ended, not_live("bank"));
    }

    /// NOR IS A WAKE ITS PLUGIN ASKED FOR. The bank's own subscription is
    /// held. Asked by the command, the bank's plugin asks the host to wake
    /// it in a minute (`wake_at`) and does not answer: the command ends in
    /// the words, and the wake is still the plugin's (two calls to the
    /// host are open: the held one and the wake). THE FAULT: a wake
    /// counted as something owed: the command waits for the minute.
    #[tokio::test]
    async fn a_command_does_not_wait_for_a_wake_its_plugin_asked_for() {
        let mut m = crate::driver::tests::Live::of("command-wake", "alice", false);
        m.live();
        // (A wake is kept while a view of the app is open: a command of
        // this run stands in for the bank's.)
        m.driver.stand_in("bank");
        let in_a_minute = crate::driver::now_ms() / 1000 + 60;
        let bank = a_bank_with_a_clock("wake_at", psio::to_pssz(&(in_a_minute,)));
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        poked(&mut m, "bank");
        m.refuses(1);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!((ended, open(&m)), (not_live("bank"), (2, 2)));
    }

    /// A HELD CALL WHOSE ASKER ENDED ENDS NO COMMAND. The bank's own
    /// subscription is held; then the bank's plugin is started again, and
    /// the held call is nobody's. The command asks the new plugin
    /// something it never answers: it waits, as a command does where
    /// nothing is held. THE FAULT: a held call counted though nobody waits
    /// for it: the command ends as "not live".
    #[tokio::test]
    async fn a_held_call_whose_asker_ended_ends_no_command() {
        let mut m = a_bank_at_its_own_hold("command-dead-hold", Answers::Never);
        let again = keeps_up(ACCOUNTS, Answers::Never);
        m.driver.broker.add_plugin("bank", Box::new(again));
        m.driver.settle();
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!((m.held(), ended), (1, None));
    }

    // -----------------------------------------------------------------
    // Which held subscriptions are a command's own: one of the app it was
    // sent to, and one that was made for its request.

    /// A HELD SUBSCRIPTION THAT ITS PLUGIN MADE OF ITS OWN ACCORD ENDS A
    /// COMMAND OF THAT APP. The bank's plugin subscribed when the host
    /// poked it, before any command: no request is at the root of that
    /// call, nor of the one it made when the node refused. That one is
    /// held. A command to the bank, which its plugin never answers, ends
    /// in the words. THE FAULT: a held call counted only where it was
    /// made for the command's request: the command waits on.
    #[tokio::test]
    async fn a_held_subscription_its_plugin_made_of_its_own_accord_ends_a_command_of_that_app() {
        let mut m = a_bank_at_its_own_hold("command-own-accord", Answers::Never);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!((m.held(), ended), (1, not_live("bank")));
    }

    /// ANOTHER APP'S HELD SUBSCRIPTION ENDS NO COMMAND. The market's
    /// subscription is held (its plugin made it of its own accord); the
    /// bank's was answered and stands. The command asks the bank's plugin
    /// something it never answers: IT WAITS, as a command does where
    /// nothing is held: the market's updates are nothing it asked for.
    /// THE FAULT: any app's held call ends a command: it ends in words
    /// that name the market.
    #[tokio::test]
    async fn another_apps_held_subscription_ends_no_command() {
        let mut m = a_bank_beside_the_held_market("command-anothers-hold", Answers::Never);
        poked(&mut m, "bank");
        m.answers(2);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (m.held(), ended, m.sent()),
            (1, None, lines(&["ask 2 { accounts }"]))
        );
    }

    /// NOR ONE WHOSE PLUGIN WAITS ON A CLOCK OF ITS OWN. The market's
    /// subscription is held. Asked by the command, the bank's plugin asks
    /// the host to wake it in a minute (`sleep`) and does not answer: the
    /// command waits. THE FAULT: the same: it ends in words that name the
    /// market.
    #[tokio::test]
    async fn another_apps_held_subscription_ends_no_command_whose_plugin_waits_on_its_clock() {
        let mut m = crate::driver::tests::Live::of("command-anothers-clock", "alice", false);
        m.live();
        m.refused();
        let bank = a_bank_with_a_clock("sleep", psio::to_pssz(&(60_000u32,)));
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!((m.held(), ended), (1, None));
    }

    /// What shop's plugin of these tests subscribes to.
    const ORDERS: &str = "{ orders }";

    /// SHOP'S PLUGIN, PLAYED, FOR A SUBSCRIPTION THAT IS MADE FOR A
    /// REQUEST. Poked by the host it subscribes of its own accord. Asked
    /// its `price` (by its view, or by another app's plugin) it
    /// subscribes WHILE IT SERVES THAT REQUEST, and does not answer it.
    /// It does not ask again when a subscription fails.
    fn a_shop_that_follows_for_a_request() -> impl psibase_broker::ModuleIo + 'static {
        use crate::driver::tests::{a_subscription_to, Acting};
        use psibase_client_plugin::envelope::Envelope;
        let mut number = 300u64;
        Acting::of(move |instance, heard| {
            let serving = match (heard.in_reply_to, heard.method.as_str()) {
                (None, "poke") => None,
                (None, "price") => Some(heard.request),
                _ => return Vec::new(),
            };
            number += 1;
            vec![Envelope {
                on_behalf_of: serving,
                ..a_subscription_to(instance, number, ORDERS)
            }]
        })
    }

    /// A psicl with a broker of its own (the event socket played, and
    /// live), shop's plugin ([`a_shop_that_follows_for_a_request`]) and
    /// the bank's, played as `bank`. ONE OF SHOP'S SUBSCRIPTIONS CAME TO
    /// NOTHING: the node refused the one it made when it was poked, so
    /// its next one is held. (What the socket was sent for it is taken
    /// here.)
    fn a_bank_beside_a_shop_whose_next_is_held(
        name: &str,
        bank: impl psibase_broker::ModuleIo + 'static,
    ) -> crate::driver::tests::Live {
        let mut m = crate::driver::tests::Live::of(name, "alice", false);
        m.live();
        let shop = a_shop_that_follows_for_a_request();
        m.driver.broker.add_plugin("shop", Box::new(shop));
        m.driver.broker.add_plugin("bank", Box::new(bank));
        m.driver.settle();
        poked(&mut m, "shop");
        m.refuses(1);
        m.sent();
        m
    }

    /// ANOTHER APP'S HELD SUBSCRIPTION THAT WAS MADE FOR THE COMMAND'S
    /// REQUEST ENDS IT, AND THAT APP IS NAMED. One of shop's subscriptions
    /// came to nothing. Asked by the command, the bank's plugin asks
    /// shop's plugin its price while it serves the command; shop's plugin
    /// subscribes while it serves that, and its subscription is held: the
    /// command's request is at the root of that call. Nothing is on its
    /// way: the command to the bank ends in the words, which name shop.
    /// THE FAULT: only a held call of the app the command was sent to
    /// counted: the command waits on for an answer nothing brings.
    #[tokio::test]
    async fn another_apps_held_subscription_that_was_made_for_the_commands_request_ends_it() {
        use crate::driver::tests::Acting;
        use psibase_client_plugin::envelope::Envelope;
        let bank = Acting::of(|instance, heard| match heard.method.as_str() {
            "other" => vec![Envelope {
                instance,
                request: 31,
                to: "shop".to_string(),
                method: "price".to_string(),
                on_behalf_of: Some(heard.request),
                ..Envelope::default()
            }],
            _ => Vec::new(),
        });
        let mut m = a_bank_beside_a_shop_whose_next_is_held("command-asks-another", bank);
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let ended = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (m.held(), ended, m.sent()),
            (1, not_live("shop"), lines(&[]))
        );
    }

    /// ANOTHER APP'S HELD SUBSCRIPTION THAT WAS MADE FOR ANOTHER REQUEST
    /// NEITHER ENDS A COMMAND NOR IS NAMED IN ITS WORDS. One of shop's
    /// subscriptions came to nothing. Shop's plugin is asked its price as
    /// shop's view would ask it: it subscribes while it serves that
    /// request, and its subscription is held. A command to the bank,
    /// whose plugin never answers it, WAITS: the held call is neither the
    /// bank's nor was it made for this command. Then the bank's own
    /// subscription is refused and its next one is held: a command to the
    /// bank ends in the words, WHICH NAME THE BANK ALONE. THE FAULTS: any
    /// app's held call ends a command (the first ends, in words that name
    /// shop); and every app that has a held call named once the command
    /// has one of its own (the second is told of shop too).
    #[tokio::test]
    async fn another_apps_held_subscription_made_for_another_request_neither_ends_nor_is_named() {
        let bank = keeps_up(ACCOUNTS, Answers::Never);
        let mut m = a_bank_beside_a_shop_whose_next_is_held("command-anothers-request", bank);
        // The other request: no command of this run waits for it.
        let shops_view = view_address("shop");
        m.driver
            .broker
            .request_as(&shops_view, "shop", "price", Vec::new());
        m.driver.settle();
        let held = m.held();
        let plugin = plugin_of("bank");
        let mut events = VecDeque::new();
        let beside = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        poked(&mut m, "bank");
        m.refuses(2);
        let at_its_own = at_once(std::pin::pin!(plugin.call(
            &mut m.driver,
            "other",
            r#"{"x":7}"#,
            &mut events
        )))
        .await;
        assert_eq!(
            (held, beside, m.held(), at_its_own),
            (1, None, 2, not_live("bank"))
        );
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
