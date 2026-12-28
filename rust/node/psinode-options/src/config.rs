//! The host configuration: the part of a node's options that services see
//! and may change (`programs/psinode/main.cpp:1308-1540`, `:1974-2033`,
//! `:2157-2248`).
//!
//! The node publishes its configuration to the services as one JSON
//! document, the `config` of the `HostConfigRow`:
//!
//! ```json
//! {"host": {"producer": "prod", "pkcs11_modules": [], "listen": [...],
//!           "tls": {"certificate": "", "key": "", "trustfiles": []},
//!           "http_timeout": 4000000, "service_threads": 4,
//!           "loggers": {"stderr": {"type": "console", ...}}},
//!  "service": {"argv": ["--host", "psibase.localhost"],
//!              "config": {"p2p": ["off"], "host": ["psibase.localhost"]}}}
//! ```
//!
//! A service (x-admin) may write the row. The node checks the document,
//! applies it, and rewrites `<database>/config` with [`ConfigFile`]:
//! options the document has are set, `key`, `mount`, `passphrase-file` and
//! the `database-*` options keep their lines, anything else that was
//! enabled is commented out.

use crate::listen::ListenSpec;
use crate::options::{ExtraConfigField, Options, ServiceConfig, Timeout, CONFIG_OPTIONS, VERSION};
use psibase::AccountNumber;
use psinode_config::config_file::ConfigFile;
use psinode_config::log;
use psio::json::{JsonNumber, JsonValue};
use std::path::Path;

/// C++ `TLSConfig`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TlsConfig {
    pub certificate: String,
    pub key: String,
    pub trustfiles: Vec<String>,
}

/// C++ `PsinodeConfig`
#[derive(Debug, Clone)]
pub struct PsinodeConfig {
    pub producer: AccountNumber,
    pub pkcs11_modules: Vec<String>,
    pub listen: Vec<ListenSpec>,
    pub tls: TlsConfig,
    pub http_timeout: Timeout,
    pub service_threads: u64,
    pub loggers: log::config::Config,
}

fn object() -> JsonValue {
    JsonValue::from(Vec::<(String, JsonValue)>::new())
}

fn strings(values: &[String]) -> JsonValue {
    JsonValue::from(
        values
            .iter()
            .map(|v| JsonValue::from(v.as_str()))
            .collect::<Vec<_>>(),
    )
}

fn number(value: u64) -> JsonValue {
    JsonValue::from(JsonNumber::new(value.to_string()).expect("digits are a number"))
}

/// A 64-bit integer as I-JSON has it: a number up to 2^53 - 1, a decimal
/// string beyond
fn ijson_integer(value: u64) -> JsonValue {
    if value < (1u64 << 53) {
        number(value)
    } else {
        JsonValue::from(value.to_string())
    }
}

/// A signed 64-bit integer as I-JSON has it
fn signed_integer(value: i64) -> JsonValue {
    if value.unsigned_abs() < (1u64 << 53) {
        JsonValue::from(JsonNumber::new(value.to_string()).expect("digits are a number"))
    } else {
        JsonValue::from(value.to_string())
    }
}

fn string_list(json: &JsonValue, what: &str) -> Result<Vec<String>, String> {
    let items = json
        .as_array()
        .ok_or_else(|| format!("host config: {what}: expected an array"))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(String::from)
                .ok_or_else(|| format!("host config: {what}: expected a string"))
        })
        .collect()
}

/// The JSON of a [`TlsConfig`] (C++ `TLSConfig`). The names of these
/// types are the C++ ones: PSIO's errors name them ("missing required
/// member \"key\" of TLSConfig").
#[allow(clippy::upper_case_acronyms)]
#[derive(psio::JsonText)]
struct TLSConfig {
    certificate: String,
    key: String,
    trustfiles: Vec<String>,
}

/// C++ `http::any_listen_spec`
#[allow(non_camel_case_types)]
#[derive(psio::JsonText)]
struct any_listen_spec {
    protocol: String,
    path: Option<String>,
    address: Option<String>,
    port: Option<u16>,
}

impl any_listen_spec {
    /// C++ `from_any_listen_spec`
    fn to_listen_spec(&self) -> Result<ListenSpec, String> {
        let text = psio::json::encode::<psio::json::IJson, _>(self);
        let value = psio::json::decode::<psio::json::IJson, JsonValue>(&text)
            .map_err(|e| e.what.to_string())?;
        ListenSpec::from_json(&value)
    }
}

/// C++ `PsinodeConfigJson`: the `host` member of the configuration
/// document as PSIO reads it. Every member but `http_timeout` is required;
/// members it does not know are skipped.
#[derive(psio::JsonText)]
struct PsinodeConfigJson {
    producer: AccountNumber,
    pkcs11_modules: Vec<String>,
    listen: Vec<any_listen_spec>,
    tls: TLSConfig,
    /// microseconds
    http_timeout: Option<i64>,
    service_threads: u64,
    loggers: JsonValue,
}

/// C++ `PsinodeServiceConfig` as PSIO reads it
#[derive(psio::JsonText)]
struct PsinodeServiceConfig {
    argv: Option<Vec<String>>,
    config: JsonValue,
}

/// C++ `PsinodeCombinedConfigJson`
#[derive(psio::JsonText)]
struct PsinodeCombinedConfigJson {
    host: PsinodeConfigJson,
    service: PsinodeServiceConfig,
}

impl PsinodeConfig {
    /// The host configuration of a node that starts with these options
    /// (`main.cpp:1722-1740`). `root` is the database directory, which the
    /// file names of loggers are relative to.
    pub fn from_options(options: &Options, root: &Path) -> Result<PsinodeConfig, log::LogError> {
        let loggers = log::config::Config::from_options(
            options
                .loggers
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str())),
            root,
        )?;
        Ok(PsinodeConfig {
            // AccountNumber{producer}: a name that is not one is no producer
            producer: options.producer.parse().unwrap_or(AccountNumber::new(0)),
            pkcs11_modules: options.pkcs11_modules.clone(),
            listen: options.listen.clone(),
            tls: TlsConfig {
                certificate: options.tls_cert.clone(),
                key: options.tls_key.clone(),
                trustfiles: options.tls_trustfile.clone(),
            },
            http_timeout: options.http_timeout,
            service_threads: options.service_threads,
            loggers,
        })
    }

    /// C++ `toJson(const PsinodeConfig&)`: the `host` member of the
    /// document
    pub fn to_json(&self) -> JsonValue {
        let mut out = object();
        out.set("producer", self.producer.to_string());
        out.set("pkcs11_modules", strings(&self.pkcs11_modules));
        out.set(
            "listen",
            JsonValue::from(
                self.listen
                    .iter()
                    .map(ListenSpec::to_json)
                    .collect::<Vec<_>>(),
            ),
        );
        let mut tls = object();
        tls.set("certificate", self.tls.certificate.as_str());
        tls.set("key", self.tls.key.as_str());
        tls.set("trustfiles", strings(&self.tls.trustfiles));
        out.set("tls", tls);
        out.set(
            "http_timeout",
            match self.http_timeout.micros() {
                Some(us) => signed_integer(us),
                None => JsonValue::from(None::<String>),
            },
        );
        out.set("service_threads", ijson_integer(self.service_threads));
        out.set("loggers", self.loggers.to_json());
        out
    }

    /// C++ `fromJson(PsinodeConfigJson&&)`: the host configuration of a
    /// document that PSIO has read. Fails with the C++ texts for a listen
    /// entry or a logger configuration that is not valid.
    fn from_decoded(json: PsinodeConfigJson, root: &Path) -> Result<PsinodeConfig, String> {
        let mut listen = Vec::new();
        for item in &json.listen {
            listen.push(item.to_listen_spec()?);
        }
        Ok(PsinodeConfig {
            producer: json.producer,
            pkcs11_modules: json.pkcs11_modules,
            listen,
            tls: TlsConfig {
                certificate: json.tls.certificate,
                key: json.tls.key,
                trustfiles: json.tls.trustfiles,
            },
            // timeoutFromJson: the number of microseconds, whatever it is
            // (the one value that means "none" included)
            http_timeout: match json.http_timeout {
                Some(us) => Timeout(us),
                None => Timeout::NONE,
            },
            service_threads: json.service_threads,
            loggers: log::config::Config::from_json(&json.loggers, root).map_err(|e| e.0)?,
        })
    }

    /// Whether a line of the config file (`section.key`) is the
    /// document's to write (C++ `isDocumentKey`): an option of the host
    /// configuration, a logger, or a service option that the document has
    /// (under either spelling: `key` or `[service] key`). Every other line
    /// is kept as it is when the file is rewritten.
    pub fn is_document_key(key: &[u8], service_has: impl Fn(&str) -> bool) -> bool {
        const OPTS: [&[u8]; 8] = [
            b"producer",
            b"pkcs11-module",
            b"listen",
            b"tls-key",
            b"tls-cert",
            b"tls-trustfile",
            b"http-timeout",
            b"service-threads",
        ];
        if OPTS.contains(&key) || key.starts_with(b"logger.") {
            return true;
        }
        let key = key.strip_prefix(b"service.").unwrap_or(key);
        std::str::from_utf8(key).is_ok_and(service_has)
    }

    /// Whether a config file key is the node's own (C++ `isNative`): a
    /// service option with such a name is written in the `[service]`
    /// section.
    pub fn is_native(name: &str) -> bool {
        const OPTS: [&str; 19] = [
            "producer",
            "pkcs11-modules",
            "listen",
            "tls-key",
            "tls-cert",
            "tls-trustfile",
            "http-timeout",
            "service-threads",
            "key",
            "database-cache-policy",
            "mount",
            "passphrase-file",
            "database-sync",
            "database-max-size",
            "database-min-free-space",
            "consensus-record-wait-min",
            "consensus-record-wait-max",
            "health-span",
            "health-recorder",
        ];
        OPTS.contains(&name)
            || crate::options::THREAD_OPTIONS.contains(&name)
            || crate::options::BLOCK_OPTIONS.contains(&name)
            || name.starts_with("logger.")
            || name.starts_with("service.")
    }

    /// C++ `to_config(const PsinodeConfig&, ConfigFile&)`
    fn to_config(&self, file: &mut ConfigFile) -> Result<(), String> {
        let e = |e: psinode_config::config_file::ConfigFileError| e.0;
        let same = |text: &str| text.to_string();
        if self.producer != AccountNumber::new(0) {
            file.set(
                "",
                "producer",
                &self.producer.to_string(),
                "The name to use for block production",
            )
            .map_err(e)?;
        }
        if !self.pkcs11_modules.is_empty() {
            file.set_multi(
                "",
                "pkcs11-module",
                &self.pkcs11_modules,
                same,
                "PKCS #11 modules to load",
            )
            .map_err(e)?;
        }
        if !self.listen.is_empty() {
            let listen: Vec<String> = self.listen.iter().map(|l| l.to_string()).collect();
            file.set_multi(
                "",
                "listen",
                &listen,
                same,
                "TCP or local socket endpoint on which the server accepts connections",
            )
            .map_err(e)?;
        }
        if !self.tls.certificate.is_empty() {
            file.set(
                "",
                "tls-cert",
                &self.tls.certificate,
                "A file containing the server's certificate chain",
            )
            .map_err(e)?;
        }
        if !self.tls.key.is_empty() {
            file.set(
                "",
                "tls-key",
                &self.tls.key,
                "A file containing the key corresponding to tls-cert",
            )
            .map_err(e)?;
        }
        if !self.tls.trustfiles.is_empty() {
            file.set_multi(
                "",
                "tls-trustfile",
                &self.tls.trustfiles,
                same,
                "A file containing trusted certificate authorities",
            )
            .map_err(e)?;
        }
        if self.http_timeout != Timeout::NONE {
            file.set(
                "",
                "http-timeout",
                &self.http_timeout.to_string(),
                "The maximum time for HTTP clients to send or receive a message",
            )
            .map_err(e)?;
        }
        file.set(
            "",
            "service-threads",
            &self.service_threads.to_string(),
            "The number of threads that run async actions posted by services",
        )
        .map_err(e)?;
        // Not editable through the host configuration: the keys (it would
        // reveal them) and what is only read when the node starts.
        for key in [
            "key",
            "database-cache-policy",
            "database-sync",
            "database-max-size",
            "database-min-free-space",
            "mount",
            "passphrase-file",
            "consensus-record-wait-min",
            "consensus-record-wait-max",
            // (`health-recorder` is the node's to write, when the recorder
            // is turned on or off: `rewrite_health_recorder`)
            "health-span",
            "health-recorder",
        ] {
            file.keep("", key);
        }
        // Plan T32: the thread options of psinode-rs are the operator's
        // and are not in the host configuration either.
        for key in crate::options::THREAD_OPTIONS {
            file.keep("", key);
        }
        // Whether the node takes blocks with their proofs: the operator's too.
        for key in crate::options::BLOCK_OPTIONS {
            file.keep("", key);
        }
        self.loggers.to_config(file).map_err(e)
    }
}

/// C++ `PsinodeCombinedConfig`: the host configuration and what the
/// services get
#[derive(Debug, Clone)]
pub struct CombinedConfig {
    pub host: PsinodeConfig,
    pub service: ServiceConfig,
}

fn service_to_json(service: &ServiceConfig) -> JsonValue {
    let mut out = object();
    out.set(
        "argv",
        match &service.argv {
            Some(argv) => strings(argv),
            None => JsonValue::from(None::<String>),
        },
    );
    let mut config = object();
    for (key, value) in &service.config {
        config.set(
            key.as_str(),
            match value {
                ExtraConfigField::String(s) => JsonValue::from(s.as_str()),
                ExtraConfigField::List(list) => strings(list),
            },
        );
    }
    out.set("config", config);
    out
}

fn service_from_decoded(json: PsinodeServiceConfig) -> Result<ServiceConfig, String> {
    let mut config = std::collections::BTreeMap::new();
    // ExtraConfigFields: a map of string or list of strings
    let members = json
        .config
        .as_object()
        .ok_or("host config: json: expected '{'")?;
    for (key, value) in members {
        let field = match value.as_str() {
            Some(s) => ExtraConfigField::String(s.to_string()),
            None => ExtraConfigField::List(string_list(value, "service.config")?),
        };
        config.insert(key.clone(), field);
    }
    Ok(ServiceConfig {
        argv: json.argv,
        config,
    })
}

impl CombinedConfig {
    pub fn from_options(options: &Options, root: &Path) -> Result<CombinedConfig, log::LogError> {
        Ok(CombinedConfig {
            host: PsinodeConfig::from_options(options, root)?,
            service: options.service.clone(),
        })
    }

    /// The configuration document: `{"host": ..., "service": ...}`
    pub fn to_json(&self) -> JsonValue {
        let mut out = object();
        out.set("host", self.host.to_json());
        out.set("service", service_to_json(&self.service));
        out
    }

    /// The text of the document, as it is stored in `HostConfigRow::config`
    pub fn to_json_text(&self) -> String {
        psio::json::encode::<psio::json::IJson, JsonValue>(&self.to_json())
    }

    /// Reads the configuration document (C++ `parseCombinedConfig`). Fails
    /// with the reason when `text` is not one; the node refuses a write of
    /// the `HostConfigRow` that does not pass this.
    pub fn parse(text: &str, root: &Path) -> Result<CombinedConfig, String> {
        // PSIO reads the document as the C++ does: the same members are
        // required, the same values are refused, with the same words.
        let json = psio::json::decode::<psio::json::IJson, PsinodeCombinedConfigJson>(text)
            .map_err(|e| format!("host config: {}", e.what))?;
        Ok(CombinedConfig {
            host: PsinodeConfig::from_decoded(json.host, root)?,
            service: service_from_decoded(json.service)?,
        })
    }

    /// C++ `to_config(const PsinodeCombinedConfig&, ConfigFile&)`
    pub fn to_config(&self, file: &mut ConfigFile) -> Result<(), String> {
        self.host.to_config(file)?;
        for (key, value) in &self.service.config {
            // In `[service]` if its name is one of the node's own, or if
            // that is where the file has it (and only there): a line is
            // edited where it stands, not written a second time at the
            // top level.
            let in_service =
                PsinodeConfig::is_native(key) || (file.has("service", key) && !file.has("", key));
            let section = if in_service { "service" } else { "" };
            match value {
                ExtraConfigField::String(s) => file.set(section, key, s, "Service defined option"),
                ExtraConfigField::List(list) => file.set_multi(
                    section,
                    key,
                    list,
                    |text| text.to_string(),
                    "Service defined option",
                ),
            }
            .map_err(|e| e.0)?;
        }
        // A rewrite keeps every line it read and does not own
        // (gofractally/psibase#2389; C++ `to_config`, the same rule): only
        // a key of the document that the document no longer has is
        // commented out. Before this every option that was not listed in
        // `PsinodeConfig::to_config` (usage-*, ui-events,
        // transaction-traces, proof-timeout-ms, max-websockets, ..., and
        // any key the node does not know) was commented out by the first
        // change made through x-admin.
        let service = &self.service.config;
        file.keep_if(|key| !PsinodeConfig::is_document_key(key, |name| service.contains_key(name)));
        Ok(())
    }

    /// The config file after this configuration was applied to it: what
    /// the node writes to `<database>/config` when a service changes the
    /// host configuration (`main.cpp:2013-2028`).
    pub fn rewrite_config_file(&self, existing: &[u8]) -> Result<Vec<u8>, String> {
        let mut file = ConfigFile::new(CONFIG_OPTIONS);
        file.parse(existing);
        self.to_config(&mut file)?;
        Ok(file.write(false))
    }
}

/// `hostVersion` of the `HostConfigRow`
pub fn host_version() -> String {
    format!("psinode-{VERSION}")
}

/// The config file after the node's keys changed: every key the node holds
/// in its config file form, everything else as it was (`main.cpp:2222-
/// 2240`, where a key is added through `/native/admin/keys`).
pub fn rewrite_keys(existing: &[u8], keys: &dyn psinode_prover::Prover) -> Result<Vec<u8>, String> {
    let mut all_keys = Vec::new();
    keys.get_claim_keys(&mut all_keys);
    let string_keys: Vec<String> = all_keys
        .iter()
        .map(psio::json::encode::<psio::json::IJson, psibase::ClaimKey>)
        .collect();
    let mut file = ConfigFile::new(CONFIG_OPTIONS);
    file.parse(existing);
    file.set_multi("", "key", &string_keys, |s| s.to_string(), "")
        .map_err(|e| e.0)?;
    Ok(file.write(true))
}

/// The config file after the health recorder was turned on or off through
/// `PUT /native/admin/health/recorder` (gofractally/psibase#2400):
/// `health-recorder = on` or `off`, everything else as it was.
pub fn rewrite_health_recorder(existing: &[u8], enabled: bool) -> Result<Vec<u8>, String> {
    let mut file = ConfigFile::new(CONFIG_OPTIONS);
    file.parse(existing);
    file.set(
        "",
        "health-recorder",
        if enabled { "on" } else { "off" },
        crate::options::HEALTH_RECORDER_COMMENT,
    )
    .map_err(|e| e.0)?;
    Ok(file.write(true))
}

/// Adds keys (values of `--key`) to the keys the node holds and returns the
/// rewritten config file and the keys that were added, as a prover lists
/// them (the type's name and the public half; a key and no claim): what
/// the node does for `POST /native/admin/keys` with a software key
/// (`main.cpp:2157-2248`). A key the node already holds is not added again.
pub fn add_keys(
    existing: &[u8],
    held: &psinode_prover::CompoundProver,
    keys: &[String],
) -> Result<(Vec<u8>, Vec<psinode_prover::HeldKey>), String> {
    use psinode_prover::Prover;
    let mut added = Vec::new();
    for key in keys {
        let prover = psinode_prover::prover_from_key_option(key).map_err(|e| e.to_string())?;
        let mut have = Vec::new();
        held.get_keys(&mut have);
        if have.contains(&prover.key()) {
            continue;
        }
        added.push(prover.key());
        held.add(std::sync::Arc::new(prover));
    }
    Ok((rewrite_keys(existing, held)?, added))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recorder's setting is one line of the config file that the node
    /// writes itself; the span is the operator's. Neither is part of the
    /// host configuration: its rewrite leaves both.
    #[test]
    fn the_health_recorder_is_written_to_the_config_file_and_stays_there() {
        let existing = b"producer = old\nhealth-span = 86400\nservice-threads = 1\n";
        let off = String::from_utf8(rewrite_health_recorder(existing, false).unwrap()).unwrap();
        assert!(off.contains("\nhealth-recorder = off\n"), "{off}");
        assert!(
            off.contains("producer = old\nhealth-span = 86400\nservice-threads = 1\n"),
            "{off}"
        );
        let on = String::from_utf8(rewrite_health_recorder(off.as_bytes(), true).unwrap()).unwrap();
        assert!(
            on.contains("\nhealth-recorder = on\n") && !on.contains("= off"),
            "{on}"
        );
        assert_eq!(on.matches("health-recorder").count(), 1, "{on}");
        // a host configuration written by x-admin leaves both lines
        let config = CombinedConfig {
            host: PsinodeConfig {
                producer: "prod".parse().unwrap(),
                pkcs11_modules: Vec::new(),
                listen: Vec::new(),
                tls: TlsConfig::default(),
                http_timeout: Timeout::NONE,
                service_threads: 1,
                loggers: Default::default(),
            },
            service: ServiceConfig::default(),
        };
        let written =
            String::from_utf8(config.rewrite_config_file(off.as_bytes()).unwrap()).unwrap();
        assert!(written.contains("\nhealth-span = 86400\n"), "{written}");
        assert!(written.contains("\nhealth-recorder = off\n"), "{written}");
        assert!(
            PsinodeConfig::is_native("health-span") && PsinodeConfig::is_native("health-recorder")
        );
    }

    /// The bounds of the wait of a producer without a consensus record are
    /// read when the node starts and are not part of the host
    /// configuration: when a service changes that and the node writes its
    /// config file again, their lines stay.
    #[test]
    fn the_wait_bounds_stay_in_a_config_file_that_is_written_again() {
        let config = CombinedConfig {
            host: PsinodeConfig {
                producer: "prod".parse().unwrap(),
                pkcs11_modules: Vec::new(),
                listen: Vec::new(),
                tls: TlsConfig::default(),
                http_timeout: Timeout::NONE,
                service_threads: 3,
                loggers: Default::default(),
            },
            service: ServiceConfig::default(),
        };
        let existing = b"producer = old\nconsensus-record-wait-min = 11\nconsensus-record-wait-max = 12\nservice-threads = 1\n";
        let written = String::from_utf8(config.rewrite_config_file(existing).unwrap()).unwrap();
        assert!(
            written.contains("\nconsensus-record-wait-min = 11\n"),
            "{written}"
        );
        assert!(
            written.contains("\nconsensus-record-wait-max = 12\n"),
            "{written}"
        );
        assert!(written.contains("producer = prod"), "{written}");
        assert!(written.contains("service-threads = 3"), "{written}");
        // (the node's own names: a service option of that name would go
        // to the [service] section)
        assert!(PsinodeConfig::is_native("consensus-record-wait-min"));
        assert!(PsinodeConfig::is_native("consensus-record-wait-max"));
    }

    fn options_of(name: &str, file: &str) -> (Box<Options>, std::path::PathBuf) {
        use crate::options::{parse, Environment, Outcome};
        let dir = std::env::temp_dir().join(format!(
            "psinode-rs-config-roundtrip-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("db")).unwrap();
        std::fs::write(dir.join("db/config"), file).unwrap();
        let env = Environment {
            current_dir: dir.clone(),
            prefix: dir.join("no-installation"),
            passphrase: None,
        };
        match parse(&["db".to_string()], &env) {
            Outcome::Run(options) => (options, dir),
            Outcome::Error(message) => panic!("{message}"),
            _ => panic!("help or version"),
        }
    }

    /// A config file with every kind of option the node has (a name, a
    /// number, a size with a unit, a duration, a boolean, a path with a
    /// variable, a quoted value with a `#`, options that repeat, a
    /// commented-out option, two loggers), keys of the services
    /// under both spellings, a key nobody knows, comments and blank lines.
    const EVERYTHING: &str = "# psinode configuration\n\
        \n\
        # services\n\
        p2p      = on\n\
        host     = psibase.localhost\n\
        host     = second.example\n\
        peer     = http://one.example:8080/\n\
        # the node\n\
        producer = prod\n\
        # key      = <private key>\n\
        listen   = 0.0.0.0:8080\n\
        listen   = /tmp/psinode.sock\n\
        mount    = $PSIBASE_DATADIR/packages\n\
        mount    = /srv/site:/site\n\
        database-cache-policy = disabled\n\
        database-sync = flush\n\
        database-max-size = 64 GiB   # with a comment after the value\n\
        database-min-free-space = 2G\n\
        service-threads = 4\n\
        http-timeout = 4 s\n\
        proof-timeout-ms = 300\n\
        ui-events = off\n\
        transaction-traces = no\n\
        max-websockets = 100\n\
        socket-lag-budget = 20\n\
        usage-metering = on\n\
        usage-trusted-proxy = 10.0.0.0/8\n\
        usage-trusted-proxy = 192.168.1.1\n\
        usage-max-records = 100\n\
        usage-window = 1800\n\
        usage-flush-interval = 5\n\
        consensus-record-wait-min = 11\n\
        consensus-record-wait-max = 12\n\
        health-span = 3600\n\
        health-recorder = off\n\
        query-threads = 3\n\
        no-such-option = \"a # b\"   # a key nobody knows\n\
        \n\
        [service]\n\
        another-unknown = 1\n\
        \n\
        [logger.stderr]\n\
        type   = console\n\
        filter = Severity >= info\n\
        format = [{TimeStamp}] [{Severity}]: {Message}\n\
        \n\
        [logger.errors]\n\
        type   = console\n\
        filter = Severity >= error\n\
        format = {Message}\n";

    /// A file logger is the exception to "a line whose value did not
    /// change keeps its spelling": the document holds its file names made
    /// absolute and its sizes in bytes, so the first rewrite respells
    /// those lines (the C++ node, the same: `log.cpp`). Nothing is lost.
    #[test]
    fn a_file_logger_is_respelled_by_the_first_rewrite() {
        let file = "service-threads = 1\n\n[logger.file]\ntype     = file\nfilter   = Severity >= warning\nformat   = {Message}\n\
            filename = psinode.log\ntarget   = psinode-%N.log\nrotationSize = 64 MiB\nmaxFiles = 10\nflush    = on\n";
        let (options, dir) = options_of("file-logger", file);
        let root = dir.join("db");
        let config = CombinedConfig::from_options(&options, &root).unwrap();
        let written =
            String::from_utf8(config.rewrite_config_file(file.as_bytes()).unwrap()).unwrap();
        assert!(
            written.contains("\nfilename = /") && written.contains("/db/psinode.log\n"),
            "{written}"
        );
        let _ = &root;
        assert!(written.contains("\nrotationSize = 67108864\n"), "{written}");
        assert!(
            written.contains("\ntype     = file\n") && written.contains("\nmaxFiles = 10\n"),
            "{written}"
        );
        // The second rewrite changes nothing.
        let again =
            String::from_utf8(config.rewrite_config_file(written.as_bytes()).unwrap()).unwrap();
        assert_eq!(again, written);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Read, turned into the document, and written back: not one byte of
    /// the file changes. (gofractally/psibase#2389: before `keep_if` the
    /// options that are not the document's were commented out.)
    #[test]
    fn a_config_file_written_back_with_its_own_document_is_unchanged() {
        let (options, dir) = options_of("same", EVERYTHING);
        let config = CombinedConfig::from_options(&options, &dir.join("db")).unwrap();
        // (x-admin and the node agree on what the file's service keys are)
        assert_eq!(
            config.service.config.keys().collect::<Vec<_>>(),
            ["another-unknown", "host", "no-such-option", "p2p", "peer"]
        );
        let written =
            String::from_utf8(config.rewrite_config_file(EVERYTHING.as_bytes()).unwrap()).unwrap();
        assert_eq!(written, EVERYTHING);
        // And through the JSON a service reads and writes.
        let again = CombinedConfig::parse(&config.to_json_text(), &dir.join("db")).unwrap();
        let written =
            String::from_utf8(again.rewrite_config_file(EVERYTHING.as_bytes()).unwrap()).unwrap();
        assert_eq!(written, EVERYTHING);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The document x-admin writes for a `PUT /config` has the host options
    /// and three service keys (`p2p`, `host`, `peer`), nothing else. With
    /// every document option changed, the lines that change are those
    /// options' and no other.
    #[test]
    fn a_change_of_every_document_option_changes_only_their_lines() {
        let (options, dir) = options_of("change", EVERYTHING);
        let root = dir.join("db");
        let mut config = CombinedConfig::from_options(&options, &root).unwrap();
        config.host.producer = "other".parse().unwrap();
        config.host.listen = vec![
            ListenSpec::parse("/tmp/psinode.sock").unwrap(),
            ListenSpec::parse("127.0.0.1:9090").unwrap(),
        ];
        config.host.http_timeout = Timeout(1_500_000);
        config.host.service_threads = 8;
        config.host.tls.certificate = "cert.pem".into();
        config.host.tls.key = "key.pem".into();
        config.host.loggers = log::config::Config::from_options(
            [
                ("logger.stderr.type", "console"),
                ("logger.stderr.filter", "Severity >= debug"),
                (
                    "logger.stderr.format",
                    "[{TimeStamp}] [{Severity}]: {Message}",
                ),
            ],
            &root,
        )
        .unwrap();
        config.service = ServiceConfig {
            argv: None,
            config: [
                ("p2p".to_string(), ExtraConfigField::String("off".into())),
                (
                    "host".to_string(),
                    ExtraConfigField::List(vec!["second.example".into(), "third.example".into()]),
                ),
                ("peer".to_string(), ExtraConfigField::List(vec![])),
            ]
            .into(),
        };
        let written =
            String::from_utf8(config.rewrite_config_file(EVERYTHING.as_bytes()).unwrap()).unwrap();
        let expected = EVERYTHING
            .replace("p2p      = on\n", "p2p = off\n")
            .replace("host     = psibase.localhost\nhost     = second.example\n", "host     = second.example\nhost = third.example\n")
            .replace("peer     = http://one.example:8080/\n", "")
            // (a new option goes after the last one that was set before
            // it: the certificate and its key after the producer)
            .replace(
                "producer = prod\n",
                "producer = other\n# A file containing the server's certificate chain\ntls-cert = cert.pem\n# A file containing the key corresponding to tls-cert\ntls-key = key.pem\n",
            )
            .replace(
                "listen   = 0.0.0.0:8080\nlisten   = /tmp/psinode.sock\n",
                "listen   = /tmp/psinode.sock\nlisten = 127.0.0.1:9090\n",
            )
            .replace(
                "service-threads = 4\nhttp-timeout = 4 s\n",
                "service-threads = 8\nhttp-timeout = 1500 ms\n",
            )
            .replace("filter = Severity >= info\n", "filter = Severity >= debug\n");
        // The second logger is gone from the document: its section is too.
        let expected = &expected[..expected.find("\n[logger.errors]").unwrap()];
        assert_eq!(written, expected);
        // What is written reads back as the same document.
        let (reread, dir2) = options_of("reread", &written);
        let host = CombinedConfig::from_options(&reread, &dir2.join("db"))
            .unwrap()
            .host;
        assert_eq!(host.to_json(), {
            // (logger file names are relative to the directory)
            let mut expected = config.host.clone();
            expected.loggers = host.loggers.clone();
            expected.to_json()
        });
        assert_eq!(host.loggers.sinks.keys().collect::<Vec<_>>(), ["stderr"]);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&dir2).unwrap();
    }
}
