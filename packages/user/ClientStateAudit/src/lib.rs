//! THE DYNAMIC HALF OF THE CLIENT-STATE AUDIT: a service on a tester chain
//! and its client plugin, linked into the test, held to the rules of the
//! picture (the skill `psibase-client-state`).
//!
//! A package supplies a [`Scenario`] where its chain tests are (a unit test
//! of its service crate, run by `cargo psibase test`): who the accounts
//! are, what happens step by step, and what is asked. [`run`] plays it once
//! for each account, with the plugin signed in as that account, and holds
//! the plugin to each check:
//!
//! | | the check | a fault that fails it |
//! |---|---|---|
//! | D1 | a query, then queries that select less of the same: nothing asked of the node for these, and each answer the query service's, byte for byte | a read that goes to the node though what it selects is held |
//! | D2 | after every step, for EVERY account, each query answered with nothing asked of the node and equal to the query service's | an event that leaves an account out; a fold that differs from the service |
//! | D3 | after events a plugin reads the node only for what it has never held (the plugin is the model of what its views will show, and may fetch on first sight what they will need): no read after events repeats a request this instance already made, and events of a kind about entities it has been sent before cause no read at all | a fold that reads again what it holds; a read on every movement |
//! | D4 | a new instance starts empty: it asks the node before it answers | a picture that outlives the reload |
//! | D5 | what the plugin asks of the node is compiled (pql), never query text | GraphQL text sent, JSON parsed |
//! | D6 | exactly one subscription, made before the first step | a plugin that subscribes again, or never |
//! | D7 | the outsider is sent nothing addressed | an audience widened by mistake |
//! | D8 | each UI event's data is the PSSZ of the type the package declares for it | a hand-packed layout |
//! | D9 | the play again with the HOST holding every answer the plugin gives from its picture to the query service's, as of the same block (the host's debug mode; the plugin only says what it answered): none differs | any difference between the picture and the service, caught where it is answered |
//! | D10 | a plugin never blocks: every entry into it returned before this host answered anything it posted | a host or a runtime that answers inside an entry (a plugin's only import is `psi.send`, which returns nothing: a plugin by itself cannot fail this here) |
//! | R3 | events and bytes per step: reported; fails only above the package's own budget | a second event for what the first implies |
//!
//! Nothing here knows a service. This crate is for tests only (see its
//! manifest): it turns on the plugin runtime's test host.

pub mod bridge;

pub use bridge::{Asked, Emitted, Host, Tables, Validated};
pub use event_wire::Audience;

use psibase::{AccountNumber, Chain};
use psibase_client_plugin::host::{PQL, PQL_SCHEMA};
use psibase_client_plugin::rt::Dispatcher;

/// A query, and queries that select less of what it selects (GraphQL text:
/// compiled here against the schema the query service publishes).
#[derive(Debug, Clone)]
pub struct Subsets {
    pub full: String,
    pub subsets: Vec<String>,
}

/// One step: some actions, pushed to the chain.
pub struct Step<'a> {
    pub name: &'a str,
    pub run: Box<dyn Fn(&Chain) + 'a>,
    /// The plugin of an account may read the node after this step's
    /// events, and why (shown in the report). `None`: it may not.
    pub may_fetch: Option<&'a str>,
}

/// The most a step may emit, as the package states it.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub events_per_step: usize,
    pub bytes_per_step: usize,
}

/// A FAULT PUT IN BY THE HARNESS, for the audit's own negative tests: what
/// a fault of a service or a client would look like from here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Faults {
    /// Events addressed to this account are not delivered to its plugin.
    pub withhold_from: Option<AccountNumber>,
    /// The plugin's memory is not made new for the reload of D4.
    pub memory_outlives_reload: bool,
}

pub struct Scenario<'a> {
    /// The package's name, for the report.
    pub package: &'a str,
    /// The service the plugin is the client of.
    pub service: AccountNumber,
    /// The plugin: its dispatcher (`<crate>::__dispatcher`).
    pub plugin: Dispatcher,
    /// What a RELOAD of the plugin's module does to its memory: every
    /// static as a newly loaded module has it. (A chain test is one
    /// module; the plugin linked into it is not loaded anew by itself.)
    pub reload: fn(),
    /// The plugin's method that takes a compiled query (the body a client
    /// posts to the service's `/pql`) and returns the answer's bytes.
    pub read: &'a str,
    /// The accounts the steps are about: the plugin is run as each.
    pub accounts: &'a [AccountNumber],
    /// An account that is party to nothing.
    pub outsider: AccountNumber,
    /// What is asked, as an account.
    pub queries: fn(AccountNumber) -> Vec<Subsets>,
    pub steps: Vec<Step<'a>>,
    /// WHAT A UI EVENT IS ABOUT: a key for the entities the event numbered
    /// `index` concerns (a token's number, say), as the package sees it.
    /// Events of one kind with one key are "the same kind of event about
    /// the same entities": the first a plugin is sent may make it read
    /// what it never held; a later one may not (D3). An empty key: the
    /// kind alone.
    pub event_about: fn(index: u8, data: &[u8]) -> Vec<u8>,
    /// THE DECLARED TYPE OF A UI EVENT: whether `data` is the PSSZ of the
    /// type the package declares for the event numbered `index`. `None`:
    /// no type is declared for it.
    pub event_is_pssz: fn(index: u8, data: &[u8]) -> Option<bool>,
    pub budget: Option<Budget>,
    pub faults: Faults,
}

/// What became of one check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    /// With the first thing that was not so.
    Fail(String),
    /// With why: this is not a pass.
    NotRun(String),
    /// A figure, not a judgement.
    Reported(String),
}

impl Outcome {
    pub fn cell(&self) -> &'static str {
        match self {
            Outcome::Pass => "P",
            Outcome::Fail(_) => "F",
            Outcome::NotRun(_) => "-",
            Outcome::Reported(_) => "r",
        }
    }
    fn fail(&mut self, why: String) {
        if !matches!(self, Outcome::Fail(_)) {
            *self = Outcome::Fail(why);
        }
    }
}

pub const CHECKS: [&str; 11] = [
    "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "R3",
];

/// The result of a run: one outcome for each of [`CHECKS`].
#[derive(Debug, Clone)]
pub struct Report {
    pub package: String,
    pub outcomes: Vec<(&'static str, Outcome)>,
    /// The most UI events one step emitted, and the most bytes (the packed
    /// records, readers and all).
    pub events_per_step: usize,
    pub bytes_per_step: usize,
    /// The steps after which a plugin may read the node, with the reason.
    pub may_fetch: Vec<String>,
    /// D3: the reads of the node that events caused and that are allowed,
    /// each a first sight (who, after which step, how many).
    pub first_sights: Vec<String>,
    /// D9: how many answers from the picture the host held to the query
    /// service's and found equal, found different, could not compare.
    pub guard: (u32, u32, u32),
}

impl Report {
    pub fn outcome(&self, check: &str) -> &Outcome {
        &self
            .outcomes
            .iter()
            .find(|(id, _)| *id == check)
            .unwrap_or_else(|| panic!("no check {check}"))
            .1
    }
    /// The checks that failed.
    pub fn failed(&self) -> Vec<&'static str> {
        self.outcomes
            .iter()
            .filter(|(_, o)| matches!(o, Outcome::Fail(_)))
            .map(|(id, _)| *id)
            .collect()
    }
    /// The package's row of the audit's table: the dynamic cells.
    pub fn row(&self) -> String {
        let cells: Vec<String> = self
            .outcomes
            .iter()
            .map(|(id, o)| format!("{id} {}", o.cell()))
            .collect();
        format!(
            "{}  picture | {} | events/step {}  bytes/step {}",
            self.package,
            cells.join("  "),
            self.events_per_step,
            self.bytes_per_step
        )
    }
    /// The row, then each check that did not simply pass, with why.
    pub fn print(&self) {
        println!("CLIENT-STATE {}", self.row());
        for (id, outcome) in &self.outcomes {
            match outcome {
                Outcome::Pass => {}
                Outcome::Fail(why) => println!("CLIENT-STATE {} {id} FAIL: {why}", self.package),
                Outcome::NotRun(why) => {
                    println!("CLIENT-STATE {} {id} not run: {why}", self.package)
                }
                Outcome::Reported(what) => println!("CLIENT-STATE {} {id}: {what}", self.package),
            }
        }
        for line in &self.first_sights {
            println!("CLIENT-STATE {} first sight: {line}", self.package);
        }
        for line in &self.may_fetch {
            println!("CLIENT-STATE {} may fetch: {line}", self.package);
        }
        println!(
            "CLIENT-STATE {} D9: the host held {} answers from the picture to the query service's and found them equal, {} different, {} not compared",
            self.package, self.guard.0, self.guard.1, self.guard.2
        );
    }

    /// THE RESULT FILE the audit collates (`tools/client-state-audit`):
    /// `<build>/client-state/<Package>.json`, a member for each check:
    /// "pass", "not-run", or the first difference in words. The build
    /// directory is the one the test's `PSIBASE_DATADIR` is in
    /// (`<build>/share/psibase`, as ctest sets it), or `CLIENT_STATE_DIR`
    /// names the directory itself. Returns where it was written; `None`:
    /// neither is set, or it could not be written (said in the output: a
    /// missing file is "not run", never a pass).
    pub fn write(&self) -> Option<String> {
        let dir = std::env::var("CLIENT_STATE_DIR").ok().or_else(|| {
            let data = std::env::var("PSIBASE_DATADIR").ok()?;
            let build = data.trim_end_matches('/').strip_suffix("/share/psibase")?;
            Some(format!("{build}/client-state"))
        });
        let Some(dir) = dir else {
            println!(
                "CLIENT-STATE {}: no result file (PSIBASE_DATADIR is not a build's)",
                self.package
            );
            return None;
        };
        // (The tester gives a test module files, not directories.)
        make_directory(&dir);
        let path = format!("{dir}/{}.json", self.package);
        match std::fs::write(&path, self.result_json()) {
            Ok(()) => Some(path),
            Err(error) => {
                println!(
                    "CLIENT-STATE {}: {path} was not written: {error}",
                    self.package
                );
                None
            }
        }
    }

    fn result_json(&self) -> String {
        let members: Vec<String> = self
            .outcomes
            .iter()
            .map(|(id, outcome)| {
                let said = match outcome {
                    Outcome::Pass | Outcome::Reported(_) => "pass".to_string(),
                    Outcome::NotRun(_) => "not-run".to_string(),
                    Outcome::Fail(why) => why.clone(),
                };
                format!("  {}: {}", quoted(id), quoted(&said))
            })
            .collect();
        format!(
            "{{\n{},\n  \"eventsPerStep\": {},\n  \"bytesPerStep\": {}\n}}\n",
            members.join(",\n"),
            self.events_per_step,
            self.bytes_per_step
        )
    }
}

/// `mkdir -p`, by the tester's call that runs a command of the host.
/// (`psibase::execute` is that call, but as the SDK declares it, it names
/// no import module and does not link.)
fn make_directory(dir: &str) {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn testerExecute(command: *const u8, command_size: usize) -> i32;
    }
    let command = format!("mkdir -p '{dir}'");
    unsafe {
        testerExecute(command.as_ptr(), command.len());
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Query text compiled against the schema the query service publishes.
struct Compiler {
    schema: psio::graphql::GqlSchema,
    handlers: psio::pssz::dynamic::json::CustomHandlers,
}

struct Compiled {
    text: String,
    query: psio::graphql::Query,
    body: Vec<u8>,
}

impl Compiler {
    fn new(chain: &Chain, service: AccountNumber) -> Result<Compiler, String> {
        let reply = chain
            .get(service, "/pql-schema")
            .map_err(|e| format!("{e:#}"))?;
        if reply.status != 200 {
            return Err(format!(
                "{service} publishes no pql schema ({})",
                reply.status
            ));
        }
        let bytes: Vec<u8> = reply.body.into();
        Ok(Compiler {
            schema: psio::graphql::service::Published::from_bytes(&bytes)
                .map_err(|e| format!("{service}'s pql schema: {e:?}"))?
                .schema,
            handlers: psibase::schema_handlers(),
        })
    }
    fn compile(&self, text: &str) -> Compiled {
        let query = psio::graphql::Query::new(
            &self.schema,
            text,
            None,
            &psio::graphql::Variables::default(),
            Some(&self.handlers),
        )
        .unwrap_or_else(|e| {
            panic!(
                "the scenario's query does not compile: {text}: {}",
                e.message
            )
        });
        let body = psio::graphql::service::request(&query).expect("a request");
        Compiled {
            text: text.to_string(),
            query,
            body,
        }
    }
    fn words(&self, query: &Compiled, answer: &[u8]) -> String {
        query
            .query
            .response_json(&self.schema, Some(&self.handlers), answer)
            .unwrap_or_else(|e| format!("(unreadable: {e})"))
    }
}

/// How many requests for an answer the plugin made of the node since `from`.
fn reads(host: &Host, from: usize) -> usize {
    host.asked[from..].iter().filter(|a| a.is_read()).count()
}

/// The plugin's answer to a query, held to the query service's: how many
/// reads of the node it took, or why the two differ.
fn ask(
    host: &mut Host,
    compiler: &Compiler,
    read: &str,
    query: &Compiled,
) -> Result<usize, String> {
    let from = host.asked.len();
    let plugins: Vec<u8> = host
        .call(read, psio::to_pssz(&(query.body.clone(),)))
        .map_err(|e| format!("the plugin refused {}: {e}", query.text))?;
    let took = reads(host, from);
    let services = host.service_says(PQL, &query.body);
    if plugins != services {
        return Err(format!(
            "the plugin's answer is not the query service's for {}: plugin {} | service {}",
            query.text,
            compiler.words(query, &plugins),
            compiler.words(query, &services),
        ));
    }
    Ok(took)
}

/// Plays the scenario for each of its accounts and holds the plugin to
/// every check. `chain` is as the scenario's steps expect to find it; it is
/// not changed (each account's play is on a fork of it).
pub fn run(chain: &Chain, scenario: &Scenario) -> Report {
    let mut out: Vec<(&'static str, Outcome)> =
        CHECKS.iter().map(|id| (*id, Outcome::Pass)).collect();
    let mut set = |id: &str, why: String| {
        out.iter_mut().find(|(i, _)| *i == id).unwrap().1.fail(why);
    };
    let (mut most_events, mut most_bytes) = (0usize, 0usize);
    let mut undeclared: Vec<u8> = Vec::new();
    let mut first_sights: Vec<String> = Vec::new();

    for (nth, account) in scenario.accounts.iter().enumerate() {
        let me = *account;
        let chain = chain.fork();
        let compiler = match Compiler::new(&chain, scenario.service) {
            Ok(compiler) => compiler,
            Err(why) => {
                for id in ["D1", "D2", "D3", "D4"] {
                    set(id, why.clone());
                }
                continue;
            }
        };
        let queries: Vec<(Compiled, Vec<Compiled>)> = (scenario.queries)(me)
            .iter()
            .map(|q| {
                (
                    compiler.compile(&q.full),
                    q.subsets.iter().map(|s| compiler.compile(s)).collect(),
                )
            })
            .collect();

        (scenario.reload)();
        let mut host = Host::start(&chain, scenario.plugin, scenario.service, me);
        host.withhold_from = scenario.faults.withhold_from;

        // D1: the query whole (the plugin may read the node for it, once),
        // then each that selects less: nothing read, and the same answer.
        for (full, subsets) in &queries {
            match ask(&mut host, &compiler, scenario.read, full) {
                Ok(took) if took > 1 => set(
                    "D1",
                    format!(
                        "as {me}: {took} reads of the node for one query: {}",
                        full.text
                    ),
                ),
                Ok(_) => {}
                Err(why) => set("D1", format!("as {me}: {why}")),
            }
            for subset in subsets {
                match ask(&mut host, &compiler, scenario.read, subset) {
                    Ok(0) => {}
                    Ok(took) => set("D1", format!("as {me}: {took} reads of the node for a query that selects less of what was just answered: {}", subset.text)),
                    Err(why) => set("D1", format!("as {me}: {why}")),
                }
            }
        }

        // D6, first half: subscribed, once, before anything happens.
        if host.subscriptions != 1 {
            set(
                "D6",
                format!(
                    "as {me}: {} subscriptions before the first step",
                    host.subscriptions
                ),
            );
        }

        // (D3) The kinds of event, each with what it is about, that this
        // instance has been sent.
        let mut sent_before: Vec<(u8, Vec<u8>)> = Vec::new();
        for step in &scenario.steps {
            (step.run)(&chain);
            let before = host.asked.len();
            let emitted = host.deliver();

            // R3, D7, D8: of what the service emitted. (The same for every
            // account's play: counted in the first.)
            if nth == 0 {
                let bytes: usize = emitted.iter().map(|e| e.packed).sum();
                most_events = most_events.max(emitted.len());
                most_bytes = most_bytes.max(bytes);
                if let Some(budget) = scenario.budget {
                    if emitted.len() > budget.events_per_step || bytes > budget.bytes_per_step {
                        set("R3", format!(
                            "{}: {} events, {bytes} bytes; the package's budget is {} events, {} bytes a step",
                            step.name, emitted.len(), budget.events_per_step, budget.bytes_per_step
                        ));
                    }
                }
                for event in &emitted {
                    if event.audience != Audience::Public
                        && event.audience.includes(Some(scenario.outsider.value))
                    {
                        set(
                            "D7",
                            format!(
                                "{}: an event is addressed to {}, who is party to nothing",
                                step.name, scenario.outsider
                            ),
                        );
                    }
                    match event_wire::unpack_body(&event.body) {
                        Some((_, index, data)) => match (scenario.event_is_pssz)(index, data) {
                            Some(true) => {}
                            Some(false) => set("D8", format!("{}: the data of event {index} is not the PSSZ of its declared type", step.name)),
                            None => {
                                if !undeclared.contains(&index) {
                                    undeclared.push(index);
                                }
                            }
                        },
                        None => set("D8", format!("{}: an event's body is not a body", step.name)),
                    }
                }
            }

            // D3: after events, the node is read only for what was never
            // held. (a) No read repeats a request this instance made
            // before. (b) Events of kinds, about entities, that it was sent
            // before cause no read at all: the first sight may, the second
            // may not.
            let mine: Vec<(u8, Vec<u8>)> = emitted
                .iter()
                .filter(|e| e.audience.includes(Some(me.value)))
                .filter_map(|e| event_wire::unpack_body(&e.body))
                .map(|(_, index, data)| (index, (scenario.event_about)(index, data)))
                .collect();
            let new_sight = mine.iter().any(|kind| !sent_before.contains(kind));
            for kind in mine {
                if !sent_before.contains(&kind) {
                    sent_before.push(kind);
                }
            }
            let after: Vec<&Asked> = host.asked[before..]
                .iter()
                .filter(|a| a.is_read())
                .collect();
            if !after.is_empty() && step.may_fetch.is_none() {
                let said = |a: &Asked| {
                    format!(
                        "{} {} {}",
                        a.how,
                        a.content_type,
                        String::from_utf8_lossy(&a.body)
                            .chars()
                            .take(120)
                            .collect::<String>()
                    )
                };
                let again = after.iter().find(|a| {
                    host.asked[..before]
                        .iter()
                        .any(|b| b.content_type == a.content_type && b.body == a.body)
                });
                if let Some(again) = again {
                    set("D3", format!("as {me}, after \"{}\": the events made the plugin ask the node again what it had asked before ({})", step.name, said(again)));
                } else if !new_sight {
                    set("D3", format!("as {me}, after \"{}\": events of kinds, about entities, the plugin was sent before made it read the node ({})", step.name, said(after[0])));
                } else {
                    first_sights.push(format!(
                        "as {me}, after \"{}\": {} read(s) of what was never held ({})",
                        step.name,
                        after.len(),
                        said(after[0])
                    ));
                }
            }

            // D2: every query, from memory, and the query service's answer.
            for (full, subsets) in &queries {
                for query in std::iter::once(full).chain(subsets) {
                    match ask(&mut host, &compiler, scenario.read, query) {
                        Ok(0) => {}
                        Ok(took) => set(
                            "D2",
                            format!(
                                "as {me}, after \"{}\": {took} reads of the node for {}",
                                step.name, query.text
                            ),
                        ),
                        Err(why) => set("D2", format!("as {me}, after \"{}\": {why}", step.name)),
                    }
                }
            }
        }

        // D10: nothing was answered inside an entry into the plugin.
        if host.answered_inside_an_entry > 0 {
            set(
                "D10",
                format!(
                    "as {me}: the host answered {} times inside an entry into the plugin",
                    host.answered_inside_an_entry
                ),
            );
        }
        // D6, second half: and no other subscription since.
        if host.subscriptions != 1 {
            set(
                "D6",
                format!("as {me}: {} subscriptions by the end", host.subscriptions),
            );
        }
        // D5: whatever was asked of the node was a compiled query.
        if let Some(asked) = host
            .asked
            .iter()
            .find(|a| a.content_type != PQL && a.content_type != PQL_SCHEMA)
        {
            let count = host
                .asked
                .iter()
                .filter(|a| a.content_type != PQL && a.content_type != PQL_SCHEMA)
                .count();
            set(
                "D5",
                format!(
                    "as {me}: {count} of {} requests are not compiled queries; the first: {} of {}",
                    host.asked.len(),
                    asked.how,
                    asked.content_type
                ),
            );
        }

        // D4: a new instance, with the tables the old one left: it asks
        // the node before it answers, and answers as the query service.
        let tables = host.into_tables();
        if !scenario.faults.memory_outlives_reload {
            (scenario.reload)();
        }
        let mut host = Host::start_with(&chain, scenario.plugin, scenario.service, me, tables);
        if let Some((full, _)) = queries.first() {
            match ask(&mut host, &compiler, scenario.read, full) {
                Ok(_) if host.asked.is_empty() => set(
                    "D4",
                    format!(
                        "as {me}: a new instance answered {} with nothing asked of the node",
                        full.text
                    ),
                ),
                Ok(_) => {}
                Err(why) => set("D4", format!("as {me}, after a reload: {why}")),
            }
        }
    }

    // D9: the play again, with THE HOST holding each answer the plugin
    // gives from its picture to the query service's answer to the same
    // compiled query, as of the same block (the host's debug mode: the
    // plugin only says what it answered).
    let mut guard = Validated::default();
    let mut said: Option<String> = None;
    for account in scenario.accounts {
        let me = *account;
        let chain = chain.fork();
        let Ok(compiler) = Compiler::new(&chain, scenario.service) else {
            continue;
        };
        let queries: Vec<Compiled> = (scenario.queries)(me)
            .iter()
            .flat_map(|q| std::iter::once(&q.full).chain(&q.subsets))
            .map(|text| compiler.compile(text))
            .collect();
        (scenario.reload)();
        let mut host = Host::start(&chain, scenario.plugin, scenario.service, me);
        host.withhold_from = scenario.faults.withhold_from;
        host.validate_answers();
        let ask_all = |host: &mut Host| {
            for query in &queries {
                let _: Result<Vec<u8>, String> =
                    host.call(scenario.read, psio::to_pssz(&(query.body.clone(),)));
            }
        };
        ask_all(&mut host);
        for step in &scenario.steps {
            (step.run)(&chain);
            host.deliver();
            ask_all(&mut host);
        }
        guard.equal += host.validated.equal;
        guard.different += host.validated.different;
        guard.not_compared += host.validated.not_compared;
        if said.is_none() {
            said = host
                .differences
                .first()
                .map(|line| line.chars().take(400).collect());
        }
    }
    (scenario.reload)();
    if guard.different > 0 {
        set(
            "D9",
            format!(
                "the host found {} of {} answers from the picture that are not the query service's; the first: {}",
                guard.different,
                guard.different + guard.equal,
                said.unwrap_or_default()
            ),
        );
    } else if guard.equal == 0 {
        set(
            "D9",
            format!(
                "the host was told of no answer from the picture that it could compare ({} were of another block): the plugin does not answer through client_picture, or does not report",
                guard.not_compared
            ),
        );
    }

    if !undeclared.is_empty() {
        undeclared.sort_unstable();
        set(
            "D8",
            format!("no PSSZ type is declared for the UI events numbered {undeclared:?}"),
        );
    }
    let r3 = out.iter_mut().find(|(id, _)| *id == "R3").unwrap();
    if r3.1 == Outcome::Pass {
        r3.1 = match scenario.budget {
            Some(budget) => Outcome::Reported(format!(
                "at most {most_events} events and {most_bytes} bytes a step; the package's budget is {} and {}",
                budget.events_per_step, budget.bytes_per_step
            )),
            None => Outcome::Reported(format!(
                "at most {most_events} events and {most_bytes} bytes a step; the package states no budget"
            )),
        };
    }
    Report {
        package: scenario.package.to_string(),
        outcomes: out,
        events_per_step: most_events,
        bytes_per_step: most_bytes,
        first_sights,
        guard: (guard.equal, guard.different, guard.not_compared),
        may_fetch: scenario
            .steps
            .iter()
            .filter_map(|s| s.may_fetch.map(|why| format!("{}: {why}", s.name)))
            .collect(),
    }
}
