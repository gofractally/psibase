//! What `main` and `run` (`programs/psinode/main.cpp:1588`) do with the
//! options before a database is opened: pick the execution engine, build
//! the host configuration the services will see. And the effective
//! configuration as one JSON object, which is how the differential check
//! (`capture/config_check.py`) looks at what was read.

use crate::config::{host_version, CombinedConfig};
use crate::options::{Options, ENGINES};
use psio::json::{JsonNumber, JsonValue};
use std::path::Path;

/// What a node started with these options runs with, beyond the options
/// themselves
pub struct Startup {
    /// Where relative paths of options start: the working directory
    pub current_dir: std::path::PathBuf,
    /// The directory logger file names are relative to: the database
    /// directory (C++ `loggers::set_path`)
    pub root: std::path::PathBuf,
    /// `--vm-engine`, or `PSIBASE_VM_ENGINE`, or the first engine
    pub vm_engine: String,
    /// `--debug-services`, or `PSIBASE_DEBUG_SERVICES` set to something
    /// other than `0`
    pub debug_services: bool,
    /// The document published to the services (`HostConfigRow::config`)
    pub config: CombinedConfig,
}

/// The part of starting a node that only looks at its options. An `Err` is
/// what the C++ logs before it exits with status 1.
pub fn prepare(
    options: &Options,
    current_dir: &Path,
    vm_engine_env: Option<&str>,
    debug_services_env: Option<&str>,
) -> Result<Startup, String> {
    // psibase::vm: the choice is made when an engine is first asked for.
    let vm_engine = match (&options.vm_engine, vm_engine_env) {
        (_, Some(name)) if !name.is_empty() && !ENGINES.contains(&name) => {
            return Err(format!(
                "PSIBASE_VM_ENGINE={} is not an engine in this build ({})",
                name,
                ENGINES.join(", ")
            ));
        }
        (Some(name), _) => name.clone(),
        (None, Some(name)) if !name.is_empty() => name.to_string(),
        _ => ENGINES[0].to_string(),
    };
    let debug_services =
        options.debug_services || debug_services_env.is_some_and(|v| !v.is_empty() && v != "0");
    let root = current_dir.join(&options.database);
    let config = CombinedConfig::from_options(options, &root).map_err(|e| e.0)?;
    if options.not_utf8_in_document {
        // toHostConfig: psio::to_ijson of the document
        return Err("json: string is not valid UTF-8".into());
    }
    Ok(Startup {
        current_dir: current_dir.to_path_buf(),
        root,
        vm_engine,
        debug_services,
        config,
    })
}

impl Startup {
    /// A path of an option as the process would open it
    pub fn current_dir_join(&self, path: &str) -> std::path::PathBuf {
        self.current_dir.join(path)
    }
}

fn number(value: u64) -> JsonValue {
    JsonValue::from(JsonNumber::new(value.to_string()).expect("digits are a number"))
}

fn strings(values: &[String]) -> JsonValue {
    JsonValue::from(
        values
            .iter()
            .map(|v| JsonValue::from(v.as_str()))
            .collect::<Vec<_>>(),
    )
}

/// The effective configuration as one JSON object:
///
/// * `database`: the database directory as it was given
/// * `hostVersion`, `config`: the `HostConfigRow` the node would publish;
///   `config` is the document itself, not its text
/// * `options`: every option by its name with the value the node runs
///   with. Sizes are bytes, `http-timeout` is its config file text, keys
///   are their claims (never the private key), and the passphrase is only
///   said to be set or not.
pub fn effective_configuration(options: &Options, startup: &Startup) -> JsonValue {
    let mut opts = JsonValue::from(Vec::<(String, JsonValue)>::new());
    opts.set("proof-timeout-ms", number(options.proof_timeout_ms));
    opts.set("producer", options.producer.as_str());
    opts.set(
        "key",
        JsonValue::from(
            options
                .key_claims()
                .iter()
                .map(|claim| {
                    let text = psio::json::encode::<psio::json::IJson, _>(claim);
                    psio::json::decode::<psio::json::IJson, JsonValue>(&text)
                        .expect("a claim is JSON")
                })
                .collect::<Vec<_>>(),
        ),
    );
    opts.set("passphrase-file", options.passphrase_file.as_str());
    opts.set("passphrase-set", !options.passphrase.is_empty());
    opts.set(
        "listen",
        strings(
            &options
                .listen
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>(),
        ),
    );
    opts.set(
        "mount",
        JsonValue::from(
            options
                .mount
                .iter()
                .map(|m| {
                    let mut o = JsonValue::from(Vec::<(String, JsonValue)>::new());
                    o.set("hostPath", m.host_path.as_str());
                    o.set("mountPath", m.mount_path.as_str());
                    o
                })
                .collect::<Vec<_>>(),
        ),
    );
    opts.set("database-template", options.database_template.as_str());
    opts.set(
        "database-cache-policy",
        options.database_cache_policy.as_str(),
    );
    opts.set("database-sync", options.database_sync.as_str());
    opts.set("database-max-size", options.database_max_size.to_string());
    opts.set(
        "database-min-free-space",
        options.database_min_free_space.to_string(),
    );
    opts.set("tls-trustfile", strings(&options.tls_trustfile));
    opts.set("tls-cert", options.tls_cert.as_str());
    opts.set("tls-key", options.tls_key.as_str());
    opts.set("pkcs11-module", strings(&options.pkcs11_modules));
    opts.set("http-timeout", options.http_timeout.to_string());
    opts.set("service-threads", options.service_threads.to_string());
    opts.set("max-websockets", number(options.max_websockets as u64));
    opts.set(
        "socket-lag-budget",
        number(options.socket_lag_budget as u64),
    );
    opts.set("ui-events", options.ui_events);
    opts.set("transaction-traces", options.transaction_traces);
    opts.set("usage-metering", options.usage_metering);
    opts.set("usage-trusted-proxy", strings(&options.usage_trusted_proxy));
    opts.set("usage-max-records", options.usage_max_records.to_string());
    opts.set(
        "usage-retention-base",
        options.usage_retention_base.to_string(),
    );
    opts.set(
        "usage-retention-per-unit",
        options.usage_retention_per_unit.to_string(),
    );
    opts.set(
        "usage-retention-max",
        options.usage_retention_max.to_string(),
    );
    opts.set("usage-window", options.usage_window.to_string());
    opts.set(
        "usage-flush-interval",
        options.usage_flush_interval.to_string(),
    );
    opts.set("vm-engine", startup.vm_engine.as_str());
    opts.set("debug-services", startup.debug_services);

    let mut out = JsonValue::from(Vec::<(String, JsonValue)>::new());
    out.set("database", options.database.as_str());
    out.set("hostVersion", host_version());
    out.set("config", startup.config.to_json());
    out.set("options", opts);
    out
}

/// [`effective_configuration`] as one line of text
pub fn effective_configuration_text(options: &Options, startup: &Startup) -> String {
    psio::json::encode::<psio::json::IJson, JsonValue>(&effective_configuration(options, startup))
}
