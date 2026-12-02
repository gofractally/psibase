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
        let mut running = driver.apps.plugin(service)?.start()?;
        let schema = running.schema()?;
        let reflect = Reflect::of(service, schema.clone())?;
        driver.broker.add_plugin(service, Box::new(running));
        // Standing in for the app's view: its events come here.
        driver.broker.listen(service);
        driver.settle();
        Ok(Plugin { service: service.to_string(), schema, reflect })
    }

    /// Calls a method with its arguments as JSON (an object by parameter
    /// name, or an array in order) and returns the result as JSON.
    pub async fn call(&self, driver: &mut Driver, method: &str, json: &str, events: &mut VecDeque<String>) -> Result<String> {
        let body = self
            .reflect
            .request_body(method, json)
            .map_err(|e| anyhow!("{e:#} (see `clpsi describe {}`)", self.service))?;
        let id = driver.broker.request_as(&view_address(&self.service), &self.service, method, body);
        loop {
            driver.settle();
            for message in driver.broker.take_outside() {
                match message.in_reply_to {
                    Some(reply) if reply == id => {
                        if message.method == ERROR {
                            bail!("{}", psio::from_pssz::<String>(&message.body).unwrap_or_else(|_| "failed".into()));
                        }
                        return self.reflect.result_json(method, &message.body);
                    }
                    Some(_) => {}
                    None => events.push_back(self.event_json(&message.method, &message.body)),
                }
            }
            driver.step(Duration::from_secs(1)).await;
        }
    }

    fn event_json(&self, name: &str, body: &[u8]) -> String {
        self.reflect.event_json(name, body)
    }

    /// Waits for an event named `name` (any, if empty), at most `limit`.
    pub async fn wait(&self, driver: &mut Driver, name: &str, limit: Duration, events: &mut VecDeque<String>) -> Result<String> {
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
            driver.step((end - now).min(Duration::from_millis(500))).await;
        }
    }
}

/// `clpsi session`: commands on standard input, a line of JSON out for each.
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
    let mut events = VecDeque::new();
    let error = |e: anyhow::Error| format!("{{\"error\":{}}}", serde_json::Value::String(format!("{e:#}")));
    loop {
        let line = tokio::select! {
            line = rx.recv() => match line { Some(line) => line, None => return Ok(()) },
            _ = driver.step(Duration::from_millis(200)) => continue,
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
                plugin.wait(driver, name, Duration::from_secs(seconds), &mut events).await.unwrap_or_else(error)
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
