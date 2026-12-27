//! The options of `psinode` (`programs/psinode/main.cpp:2401-2700`): their
//! names, defaults, help texts and checks, and how the command line and the
//! config file are combined.
//!
//! ```text
//! psinode <database> [options]
//! ```
//!
//! The first argument is the database directory if it does not start with
//! `-`. Options come from the command line and then from
//! `<database>/config` (or, if that file does not exist yet, from the
//! template `share/psibase/config.in` of the installation). The command
//! line wins, except for the options that add up (`--mount`,
//! `--pkcs11-module`, `--usage-trusted-proxy`). Anything the node does not
//! know is kept for the services: command line arguments as they were
//! typed, config file keys as a map.

use crate::listen::ListenSpec;
use crate::program_options::{
    collect_unrecognized, parse_command_line, Error, Invalid, OptionDescription,
    OptionsDescription, ParsedOption, Semantic, VariablesMap,
};
use psinode_config::config_file::{parse_config_file, ConfigFileOptions};
use psinode_prover::Prover;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const USAGE: &str = "USAGE: psinode database [OPTIONS]";

/// The version this port follows: the C++ node's `PSIBASE_VERSION_*`
/// (`libraries/psibase/common/include/psibase/version.hpp`), which is what
/// its `--version` prints. `tests/version.rs` reads that header and the
/// top-level `CMakeLists.txt` and fails when this constant differs.
pub const VERSION: &str = "0.29.0";

/// The execution engines of this node (`psibase::vm::engines()`). The plan
/// has one.
pub const ENGINES: [&str; 1] = ["wasmtime"];

/// How psinode reads its config file (C++ `config_options`): shell commands
/// are processed by the shell and do not go through another round of
/// expansion; unknown keys are for the services.
pub const CONFIG_OPTIONS: ConfigFileOptions = ConfigFileOptions {
    expand_value: |key| !key.ends_with(".command"),
    allow_unregistered: true,
};

// ---- value types ---------------------------------------------------------

fn value_error(text: &str) -> Invalid {
    Invalid::Value(text.to_string())
}

/// `boost::lexical_cast` to an unsigned integer of `bits` bits: an
/// optional sign and digits; a minus sign negates modulo 2^bits (Boost's
/// behaviour: `-1` is the largest value).
fn lexical_cast_unsigned(s: &str, bits: u32) -> Option<u64> {
    psinode_config::log::filter::cast_unsigned(s.as_bytes(), bits).ok()
}

fn validate_u64(s: &str) -> Result<(), Invalid> {
    lexical_cast_unsigned(s, 64)
        .map(|_| ())
        .ok_or_else(|| value_error(s))
}

fn validate_on_off(s: &str) -> Result<(), Invalid> {
    matches!(s, "on" | "off")
        .then_some(())
        .ok_or_else(|| value_error(s))
}

fn validate_block_proofs(s: &str) -> Result<(), Invalid> {
    matches!(s, "keep" | "none")
        .then_some(())
        .ok_or_else(|| value_error(s))
}

fn validate_u32(s: &str) -> Result<(), Invalid> {
    lexical_cast_unsigned(s, 32)
        .map(|_| ())
        .ok_or_else(|| value_error(s))
}

/// Boost's `validate` for `bool`: `on yes 1 true` / `off no 0 false`, in
/// any case; an empty value is true
fn parse_bool(s: &str) -> Result<bool, Invalid> {
    let lower = s.to_ascii_lowercase();
    match lower.as_str() {
        "" | "on" | "yes" | "1" | "true" => Ok(true),
        "off" | "no" | "0" | "false" => Ok(false),
        _ => Err(Invalid::Bool(lower)),
    }
}

/// A size in bytes (C++ `byte_size`): a number and an optional unit, `B`,
/// `KiB` `MiB` `GiB` `TiB` (or `K` `M` `G` `T`) for powers of 1024, `KB`
/// `MB` `GB` `TB` for powers of 1000. A size that does not fit 64 bits
/// wraps, as in the C++.
pub fn parse_byte_size(s: &str) -> Result<u64, Invalid> {
    let digits = s.bytes().take_while(|c| c.is_ascii_digit()).count();
    let Some(mut value) = s[..digits].parse::<u64>().ok().filter(|_| digits > 0) else {
        return Err(value_error(s));
    };
    let rest = &s[digits..];
    if !rest.is_empty() {
        let unit = rest.trim_start_matches([' ', '\t']);
        match unit {
            "B" => {}
            "KiB" | "K" => value = value.wrapping_shl(10),
            "MiB" | "M" => value = value.wrapping_shl(20),
            "GiB" | "G" => value = value.wrapping_shl(30),
            "TiB" | "T" => value = value.wrapping_shl(40),
            "KB" => value = value.wrapping_mul(1000),
            "MB" => value = value.wrapping_mul(1_000_000),
            "GB" => value = value.wrapping_mul(1_000_000_000),
            "TB" => value = value.wrapping_mul(1_000_000_000_000),
            // The message names what is left of the value, not all of it.
            _ => return Err(value_error(unit)),
        }
    }
    Ok(value)
}

/// The longest an HTTP client may take to send or receive a message (C++
/// `Timeout`): a number of microseconds. No timeout is the value -1 s, as
/// in the C++ (`std::chrono::seconds(-1)`); every other value, negative
/// ones included, is a timeout. (A host configuration document can carry
/// any number; the node writes it to the config file as it is, see
/// `NOTES.md`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeout(pub i64);

impl Timeout {
    pub const NONE: Timeout = Timeout(-1_000_000);

    /// A number with an optional fraction and unit (`s`, `ms`, `us`, `µs`,
    /// `ns`; seconds without one), or `inf`, `off`, `no`, `false` or
    /// nothing for no timeout.
    pub fn parse(s: &str) -> Result<Timeout, Invalid> {
        if matches!(s, "" | "inf" | "off" | "no" | "false") {
            return Ok(Timeout::NONE);
        }
        let mut value: u64 = 0;
        let mut frac = false;
        let mut divisor: u64 = 1;
        let mut len = 0;
        for ch in s.bytes() {
            if ch == b'.' && !frac {
                frac = true;
            } else if ch.is_ascii_digit() {
                value = value.wrapping_mul(10).wrapping_add((ch - b'0') as u64);
                if frac {
                    divisor = divisor.wrapping_mul(10);
                }
            } else {
                break;
            }
            len += 1;
        }
        let rest = &s[len..];
        if !rest.is_empty() {
            let unit = rest.trim_start_matches([' ', '\t']);
            match unit {
                "s" => {}
                "ms" => divisor = divisor.wrapping_mul(1000),
                // U+00B5 MICRO SIGN and U+03BC GREEK SMALL LETTER MU
                "us" | "\u{b5}s" | "\u{3bc}s" => divisor = divisor.wrapping_mul(1_000_000),
                "ns" => divisor = divisor.wrapping_mul(1_000_000_000),
                _ => return Err(value_error(unit)),
            }
        }
        // A divisor that wrapped to zero would divide by zero in the C++.
        let micros = value
            .wrapping_mul(1_000_000)
            .checked_div(divisor)
            .ok_or_else(|| value_error(s))?;
        Ok(Timeout(micros as i64))
    }

    /// The JSON form: the number of microseconds; no timeout is null
    pub fn micros(&self) -> Option<i64> {
        (*self != Timeout::NONE).then_some(self.0)
    }
}

impl std::fmt::Display for Timeout {
    /// C++ `to_string(const Timeout&)`: what is written to the config file
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let us = self.0;
        if *self == Timeout::NONE {
            f.write_str("inf")
        } else if us % 1_000_000 == 0 {
            write!(f, "{} s", us / 1_000_000)
        } else if us % 1000 == 0 {
            write!(f, "{} ms", us / 1000)
        } else {
            write!(f, "{us} us")
        }
    }
}

/// `hostpath[:mountpath]` (C++ `MountArg`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountArg {
    pub host_path: String,
    pub mount_path: String,
}

impl MountArg {
    pub fn parse(s: &str) -> MountArg {
        match s.split_once(':') {
            None => MountArg {
                host_path: s.to_string(),
                mount_path: s.to_string(),
            },
            Some((host, mount)) => MountArg {
                host_path: host.to_string(),
                mount_path: mount.to_string(),
            },
        }
    }
}

// ---- the option table ----------------------------------------------------

fn any(_: &str) -> Result<(), Invalid> {
    Ok(())
}

const fn value(value_name: &'static str, validate: fn(&str) -> Result<(), Invalid>) -> Semantic {
    Semantic {
        value_name,
        default_text: "",
        default_value: None,
        multiple: false,
        composing: false,
        zero_tokens: false,
        validate,
    }
}

const fn with_default(
    mut s: Semantic,
    default_value: &'static str,
    default_text: &'static str,
) -> Semantic {
    s.default_value = Some(default_value);
    s.default_text = default_text;
    s
}

/// `std::vector<T>` with `default_value({}, "")`
const fn list(mut s: Semantic, composing: bool) -> Semantic {
    s.multiple = true;
    s.composing = composing;
    s.default_value = Some("");
    s
}

const fn switch(default_value: Option<&'static str>) -> Semantic {
    Semantic {
        value_name: "arg",
        default_text: "",
        default_value,
        multiple: false,
        composing: false,
        zero_tokens: true,
        validate: any,
    }
}

fn option(
    long_name: &'static str,
    short_name: &'static str,
    semantic: Semantic,
    description: &str,
) -> OptionDescription {
    OptionDescription {
        long_name,
        short_name,
        description: description.to_string(),
        semantic,
        exact_only: false,
    }
}

fn validate_key(s: &str) -> Result<(), Invalid> {
    psinode_prover::prover_from_key_option(s)
        .map(|_| ())
        .map_err(|e| Invalid::Other(e.to_string()))
}

fn validate_listen(s: &str) -> Result<(), Invalid> {
    ListenSpec::parse(s)
        .map(|_| ())
        .ok_or_else(|| value_error(s))
}

/// The options that are in the config file and on the command line (C++
/// `common_opts`), in the order of the help text
pub fn common_options() -> OptionsDescription {
    let mut d = OptionsDescription::new("Options");
    d.add(option(
        "proof-timeout-ms",
        "",
        with_default(value("arg", validate_u64), "200", "200"),
        "Maximum proof-admission CPU time in milliseconds (default 200; independent of objective block CPU)",
    ));
    d.add(option(
        "producer",
        "-p",
        with_default(value("name", any), "", ""),
        "Name of this producer",
    ));
    d.add(option(
        "key",
        "-k",
        list(value("arg", validate_key), false),
        "A private key to use for block production",
    ));
    d.add(option(
        "passphrase-file",
        "",
        with_default(value("arg", any), "", ""),
        "A file containing a passphrase used to encrypt secrets",
    ));
    d.add(option(
        "listen",
        "-l",
        list(value("endpoint", validate_listen), false),
        "TCP or local socket endpoint on which the server accepts connections",
    ));
    d.add(option(
        "mount",
        "",
        list(value("hostpath[:mountpath]", any), true),
        "Makes files available to services",
    ));
    d.add(option(
        "database-template",
        "",
        with_default(value("arg", any), "XDefault", ""),
        "Template to install when initializing a new database",
    ));
    d.add(option(
        "database-cache-policy",
        "",
        with_default(value("arg", any), "disabled", "disabled"),
        "Generic psitri cache policy. This candidate supports disabled: read promotion off, pinned-cache budget 0 MiB. Performance qualification is pending.",
    ));
    d.add(option(
        "database-sync",
        "",
        with_default(value("arg", any), "none", "none"),
        "What a block's state publication waits for. none: never flush; state survives a process crash but not a power loss or kernel crash, which is recovered from peers. flush: fsync every publication and rebuild from flushed state after a power loss. full: also flush the drive cache.",
    ));
    d.add(option(
        "database-max-size",
        "",
        with_default(value("arg", |s| parse_byte_size(s).map(|_| ())), "0", "0"),
        "The most the database file may grow to, in bytes (suffixes as for other sizes). 0: no limit but the disk. A node that reaches it stops; set it at least 128 MiB above the database's size.",
    ));
    d.add(option(
        "database-min-free-space",
        "",
        with_default(
            value("arg", |s| parse_byte_size(s).map(|_| ())),
            "1 GiB",
            "1 GiB",
        ),
        "Space the database leaves free on its filesystem. A node that would need it stops.",
    ));
    d.add(option(
        "tls-trustfile",
        "",
        list(value("path", any), false),
        "A list of trusted Certification Authorities in PEM format",
    ));
    d.add(option(
        "tls-cert",
        "",
        with_default(value("path", any), "", ""),
        "The file containing the server's certificate in PEM format",
    ));
    d.add(option(
        "tls-key",
        "",
        with_default(value("path", any), "", ""),
        "The file containing the private key corresponding to --tls-cert in PEM format",
    ));
    d.add(option(
        "pkcs11-module",
        "",
        list(value("path", any), true),
        "Path to a PKCS #11 module to load",
    ));
    d.add(option(
        "http-timeout",
        "",
        with_default(value("seconds", |s| Timeout::parse(s).map(|_| ())), "", ""),
        "The maximum time for HTTP clients to send or receive a message",
    ));
    d.add(option(
        "service-threads",
        "",
        with_default(value("num", validate_u64), "1", ""),
        "The number of threads that run async actions posted by services",
    ));
    d.add(option(
        "max-websockets",
        "",
        with_default(value("num", validate_u32), "4096", "4096"),
        "The most WebSocket connections that are subscribed to events at once. One more is not subscribed: its queries are answered, and it is closed (1013, \"too many subscribers\") when it has asked nothing for 2 s, at the latest after 10 s; and no more of those are held at once than this number either. (When the thread that serves them falls more than 50 ms behind the chain, the hundredth of them with the most waiting is closed with the reason \"too slow\")",
    ));
    d.add(option(
        "socket-lag-budget",
        "",
        with_default(value("ms", validate_u32), "50", "50"),
        "How far the thread that serves event subscriptions may be behind the chain. The chain waits for it at most this long, once; and each transaction it comes to this late closes the hundredth of the subscribed connections with the most waiting (\"too slow\")",
    ));
    let boolean = |s: &str| parse_bool(s).map(|_| ());
    d.add(option(
        "ui-events",
        "",
        with_default(value("arg", boolean), "on", "on"),
        "Keep the UI events that services emit and deliver them to the WebSockets that subscribe. Off, a node keeps none and nobody can subscribe",
    ));
    d.add(option(
        "transaction-traces",
        "",
        with_default(value("arg", boolean), "on", "on"),
        "Keep a trace of every transaction: each action and nested call with its arguments, what it returned, its console output and how long it took. A developer's tool. Off, a transaction has its outcome and its result and nothing else, and whoever pushed it is sent only those",
    ));
    d.add(option(
        "usage-metering",
        "",
        with_default(value("arg", boolean), "on", "on"),
        "Record how much each connection identity (account, client address, peer) uses of this node. Node-local; nothing is refused",
    ));
    d.add(option(
        "usage-trusted-proxy",
        "",
        list(value("prefix", any), true),
        "An address or prefix (10.0.0.0/8) of a reverse proxy whose Forwarded and X-Forwarded-For headers name the client. Loopback and unix sockets are always trusted; from anyone else the headers are ignored",
    ));
    d.add(option(
        "usage-max-records",
        "",
        with_default(value("num", validate_u64), "4096", "4096"),
        "The most identities of one kind that have a usage record. When a kind is full the records that would expire soonest are folded into its overflow record",
    ));
    d.add(option(
        "usage-retention-base",
        "",
        with_default(value("seconds", validate_u64), "3600", "3600"),
        "How long a usage record that used nothing is kept after it was last seen",
    ));
    d.add(option(
        "usage-retention-per-unit",
        "",
        with_default(value("seconds", validate_u64), "60", "60"),
        "How much longer a usage record is kept for each unit it used (a request, a websocket message, a pushed transaction, a millisecond of node time, 64 KiB transferred)",
    ));
    d.add(option(
        "usage-retention-max",
        "",
        with_default(value("seconds", validate_u64), "2592000", "2592000"),
        "The longest a usage record is kept after it was last seen",
    ));
    d.add(option(
        "usage-window",
        "",
        with_default(value("seconds", validate_u64), "3600", "3600"),
        "The length of the window that recent use is reported for",
    ));
    d.add(option(
        "usage-flush-interval",
        "",
        with_default(value("seconds", validate_u64), "10", "10"),
        "How often the usage counters are written to the node's storage",
    ));
    d
}

/// `--help`, `--version`: command line only, shown in the help
fn command_only_options() -> Vec<OptionDescription> {
    vec![
        option("help", "-h", switch(None), "Show this message"),
        option("version", "-V", switch(None), "Print version information"),
    ]
}

/// `--skip-consensus-record-wait` (C++ `psinode`, `add_cmdonly`): the
/// producer this node is started as signs at once if it has no consensus
/// record on its chain, instead of waiting 5 to 10 minutes. Command line
/// only: it is the
/// operator's word about one start, and left in a config file it would
/// skip the wait after a record that is lost later. (The C++ shows it in
/// `--help`; here it is not in the help text, which is compared with the
/// help of the C++ build the fixtures were taken from.)
fn consensus_record_options() -> Vec<OptionDescription> {
    let mut o = option(
        "skip-consensus-record-wait",
        "",
        switch(None),
        "The producer this node is started as signs at once if it has no consensus record on its chain, instead of waiting 5 to 10 minutes (consensus-record-wait-min, consensus-record-wait-max). Only if it has signed nothing that is still undecided. Command line only",
    );
    // (by its whole name only, so that no abbreviation of another option
    // changes its meaning against the C++ build of the fixtures)
    o.exact_only = true;
    // `--insecure-test-mode` (the owner, 2026-12-13): a test node. Its
    // vault is made and unlocked at start from a constant every build
    // knows, with no passkey, and an admin's touch is not asked for. Only
    // on a node that nobody but this machine reaches (psinode refuses it
    // otherwise). Command line only: no config file turns a node into one
    // whose keys anybody can read.
    let mut t = option(
        "insecure-test-mode",
        "",
        switch(None),
        "A test node: the node's vault is unlocked without a passkey, from a value that is not secret. Refused on a node that listens beyond this machine or has a public host name. Command line only",
    );
    t.exact_only = true;
    vec![o, t]
}

/// `consensus-record-wait-min`, `consensus-record-wait-max` (C++ `psinode`,
/// in its common options): the bounds of the wait of a producer without a
/// consensus record, in seconds. Options like the others, of the command
/// line and of the config file, read when the node starts; not part of the
/// host configuration that x-admin shows and edits. (The C++ shows them in
/// `--help`; here they are not in the help text, which is compared with
/// the help of the C++ build the fixtures were taken from, and that build
/// is older than the options.)
pub const DEFAULT_CONSENSUS_RECORD_WAIT_MIN: u64 = 300;
pub const DEFAULT_CONSENSUS_RECORD_WAIT_MAX: u64 = 600;
fn consensus_record_wait_options() -> Vec<OptionDescription> {
    vec![
        option(
            "consensus-record-wait-min",
            "",
            with_default(value("seconds", validate_u32), "300", "300"),
            "A producer that finds no consensus record on its chain (and did not boot the chain itself) signs nothing for a time drawn at random between this and consensus-record-wait-max, from its start, so that what it signed before is decided or has timed out",
        ),
        option(
            "consensus-record-wait-max",
            "",
            with_default(value("seconds", validate_u32), "600", "600"),
            "The longest wait of a producer without a consensus record; not below consensus-record-wait-min. A maximum below the default minimum (0: no wait) lets a producer that lost its record sign before what it signed earlier is decided",
        ),
    ]
}

/// `health-span`, `health-recorder` (C++ `psinode`, in its common options;
/// gofractally/psibase#2400): the length of the health record
/// (`health.ring`, `doc/node-files/health-ring.md`) in seconds, and whether
/// the node keeps the record. Options of the command line and of the config
/// file, read when the node starts; not part of the host configuration
/// that x-admin shows and edits. `health-recorder` is also written to the
/// config file by the node, when the recorder is turned on or off through
/// `PUT /native/admin/health/recorder`. (Like the wait of a producer
/// without a consensus record, they are not in the help text, which is
/// compared with the help of the C++ build the fixtures were taken from.)
pub const DEFAULT_HEALTH_SPAN: u32 = 604_800;
pub const MIN_HEALTH_SPAN: u32 = 60;
pub const MAX_HEALTH_SPAN: u32 = 604_800;
pub const HEALTH_RECORDER_COMMENT: &str =
    "Whether the node keeps the health record (health.ring). Off: the file is removed";
fn health_options() -> Vec<OptionDescription> {
    let boolean = |s: &str| parse_bool(s).map(|_| ());
    vec![
        option(
            "health-span",
            "",
            with_default(value("seconds", any), "604800", "604800"),
            "How many seconds of health records the node keeps in health.ring (384 bytes a second): 60 to 604800 (a week), or 0 to keep none and have no file. A file of another length is made anew with the records that fit",
        ),
        option(
            "health-recorder",
            "",
            with_default(value("arg", boolean), "on", "on"),
            HEALTH_RECORDER_COMMENT,
        ),
    ]
}

/// The text of `health-span` as a span: a whole number of seconds, digits
/// only, 0 (no record) or 60 to 604800. `Err` is what the node says before
/// it does not start.
pub fn parse_health_span(text: &str) -> Result<u32, String> {
    let given = text.trim();
    let refused = || {
        format!(
            "health-span is {given}: it is a number of seconds, {MIN_HEALTH_SPAN} to {MAX_HEALTH_SPAN} (a week), or 0 for no health record. The node does not start"
        )
    };
    if given.is_empty() || given.len() > 9 || !given.bytes().all(|b| b.is_ascii_digit()) {
        return Err(refused());
    }
    match given.parse::<u32>() {
        Ok(0) => Ok(0),
        Ok(span) if (MIN_HEALTH_SPAN..=MAX_HEALTH_SPAN).contains(&span) => Ok(span),
        _ => Err(refused()),
    }
}

/// The options of this node only, not of the chain: every engine computes
/// the same results, so a config file should not pin one (C++
/// `engine_opts`)
pub fn engine_options() -> OptionsDescription {
    let mut d = OptionsDescription::new("Execution engine");
    d.add(option(
        "vm-engine",
        "",
        value("name", any),
        &format!(
            "Execution engine for services. This build has: {}. Default: the first, or PSIBASE_VM_ENGINE",
            ENGINES.join(", ")
        ),
    ));
    d.add(option(
        "debug-services",
        "",
        switch(Some("0")),
        "Run services with debugging support: log where in a service a failed call was, and register compiled services with an attached debugger (gdb, lldb). Slower. Needs the wasmtime engine. Default: off, or PSIBASE_DEBUG_SERVICES",
    ));
    d
}

/// Removed controls, read only to give existing configuration files a
/// useful migration error (C++ `legacy_opts`)
fn legacy_options() -> Vec<OptionDescription> {
    vec![option("database-cache-size", "", value("arg", any), "")]
}

fn validate_dbs(s: &str) -> Result<(), Invalid> {
    parse_dbs(s).map(|_| ()).ok_or_else(|| value_error(s))
}

fn parse_dbs(s: &str) -> Option<Vec<u32>> {
    s.split(',').map(|n| n.parse::<u32>().ok()).collect()
}

/// The options `psinode-rs` has and the C++ `psinode` does not. They are
/// on the command line only, are not in `--help` (so that the help stays
/// the C++ text), and are found only by their whole name
/// ([`OptionDescription::exact_only`]): the C++ would keep each of them as
/// an argument for the services, where x-admin refuses it and the node
/// does not come up, so no command line a C++ node runs with changes its
/// meaning. [`rust_only_help`] is their help.
///
/// `--peer` is not here: the C++ takes it (it is x-admin's, see
/// [`AdminOptions`]).
pub fn rust_only_options() -> OptionsDescription {
    let mut d = OptionsDescription::new("psinode-rs only");
    let mut add = |name, semantic, description: &str| {
        let mut o = option(name, "", semantic, description);
        o.exact_only = true;
        d.add(o);
    };
    add(
        "status-interval",
        with_default(value("seconds", validate_u64), "0", "0"),
        "Print a status line on standard output when it changed, at most this often. 0: never",
    );
    add(
        "dump-state",
        value("file", any),
        "Write the state at the stored head to a file (the format of psinode-difftest's state-dump) and exit",
    );
    add(
        "dump-dbs",
        with_default(value("n,n,...", validate_dbs), "0,2", "0,2"),
        "The databases --dump-state writes: 0 service, 2 native, ...",
    );
    add(
        "artifacts",
        value("dir", any),
        "Where compiled services are kept. Default: <database>/native-aot-rs. none: not kept",
    );
    add(
        "reconnect-seconds",
        with_default(value("n", validate_u64), "30", "30"),
        "Base and step of the delay before a lost peer is tried again (30 in the C++ x-peers)",
    );
    add(
        "stop-at-block",
        value("n", validate_u32),
        "For tests: stop cleanly when the head reaches this block",
    );
    add(
        DELTA_SYNC_FROM,
        value("address", any),
        "Before the node starts, bring its database to the block before --trusted-head by state deltas taken from the node at this address (host:port of its HTTP listener, or the path of its unix socket; this node must be allowed that node's admin targets): a database with no state takes that node's delta set and the block deltas after it, one with a state the block deltas after its head if it is more than --delta-sync-threshold blocks behind. No service runs. The node then runs blocks from its peers. Needs --trusted-head",
    );
    add(
        TRUSTED_HEAD,
        value("block id", validate_block_id),
        "With --delta-sync-from: the id of a block of the chain that the operator vouches for, 64 hexadecimal digits. The headers that come with the deltas must lead to it, and no delta of that block or a later one is applied",
    );
    add(
        TRUSTED_GENESIS,
        value("block id", validate_block_id),
        "With --delta-sync-from: the id of the chain's first block (the chain id), 64 hexadecimal digits. A database with no state then takes only a delta set that the chain's producers attested: the node at --delta-sync-from must show, from that first block on, every change of the producers and an irreversible block whose header names the set. Nothing else is trusted. If that node has no attested set, --trusted-head is used when it is given too",
    );
    add(
        DELTA_SYNC_THRESHOLD,
        with_default(value("blocks", validate_u32), "256", "256"),
        "With --delta-sync-from: a database that has a state takes deltas only if its head is more than this many blocks before the block before --trusted-head; otherwise it catches up by running blocks",
    );
    add(
        DELTA_SYNC_HOST,
        value("name", any),
        "With --delta-sync-from: the host name of x-admin on that node. Default: x-admin.<address> for host:port, x-admin.psibase.localhost for a unix socket",
    );
    d
}

/// `delta-sync-from`, `trusted-head`, `delta-sync-threshold`,
/// `delta-sync-host`: a node that joins by state deltas itself
/// (`doc/consensus/state-deltas.md`, section 12, "In the node").
pub const DELTA_SYNC_FROM: &str = "delta-sync-from";
pub const TRUSTED_HEAD: &str = "trusted-head";
pub const TRUSTED_GENESIS: &str = "trusted-genesis";
pub const DELTA_SYNC_THRESHOLD: &str = "delta-sync-threshold";
pub const DELTA_SYNC_HOST: &str = "delta-sync-host";

fn parse_block_id(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut id = [0u8; 32];
    for (i, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(id)
}

fn validate_block_id(s: &str) -> Result<(), Invalid> {
    parse_block_id(s).map(|_| ()).ok_or_else(|| value_error(s))
}

/// The values of the `delta-sync-*` options and `trusted-head`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaSync {
    /// `--delta-sync-from`
    pub from: Option<String>,
    /// `--trusted-head`
    pub trusted_head: Option<[u8; 32]>,
    /// `--trusted-genesis`
    pub trusted_genesis: Option<[u8; 32]>,
    /// `--delta-sync-threshold`
    pub threshold: u32,
    /// `--delta-sync-host`
    pub host: Option<String>,
}

impl Default for DeltaSync {
    fn default() -> Self {
        DeltaSync {
            from: None,
            trusted_head: None,
            trusted_genesis: None,
            threshold: 256,
            host: None,
        }
    }
}

/// `block-proofs`: whether the node takes blocks with the proofs of their
/// transactions (doc/consensus/block-sections.md, section 4). Of
/// `psinode-rs` only, and, as [`thread_options`], read from the config file
/// too and kept when the node rewrites the file; the command line wins.
/// Not in the host configuration document the services read.
pub const BLOCK_PROOFS: &str = "block-proofs";
/// `block-log-compression`: whether the node compresses the rows of its
/// block log (`psinode_native::block_compressor`). As `block-proofs`: the
/// command line and the config file.
pub const BLOCK_LOG_COMPRESSION: &str = "block-log-compression";
/// `block-compression`: whether the node asks its peers for blocks in
/// compressed parts (doc/consensus/block-sections.md, section 12). As
/// `block-proofs`: the command line and the config file.
pub const BLOCK_COMPRESSION: &str = "block-compression";
/// The options of [`block_proofs_options`]
pub const BLOCK_OPTIONS: [&str; 3] = [BLOCK_COMPRESSION, BLOCK_LOG_COMPRESSION, BLOCK_PROOFS];

pub fn block_proofs_options() -> OptionsDescription {
    let mut d = OptionsDescription::new("psinode-rs only: blocks");
    let mut o = option(
        BLOCK_PROOFS,
        "",
        with_default(value("keep|none", validate_block_proofs), "keep", "keep"),
        "keep: this node is sent every block with the proofs of its transactions, verifies them and passes them on. none: it asks its peers for blocks without them and takes the producers' word that the transactions were signed; it still verifies each block's signature and executes each block. A node with a producer's name or a signing key is not run with none",
    );
    o.exact_only = true;
    d.add(o);
    let mut o = option(
        BLOCK_COMPRESSION,
        "",
        with_default(value("on|off", validate_on_off), "on", "on"),
        "on: this node asks its peers to send it blocks in compressed parts, and stores and passes on the parts as they came. off: it asks for blocks as they are. Either way it sends each peer what that peer asked for",
    );
    o.exact_only = true;
    d.add(o);
    let mut o = option(
        BLOCK_LOG_COMPRESSION,
        "",
        with_default(value("on|off", validate_on_off), "on", "on"),
        "on: the rows of the block log are compressed, by a thread of their own, after each block is written. off: they stay as they are written",
    );
    o.exact_only = true;
    d.add(o);
    d
}

/// The names of [`thread_options`], in order of name.
pub const THREAD_OPTIONS: [&str; 8] = [
    "confirm-retention",
    "connection-idle-buffer",
    "connection-recv-buffer",
    "connection-send-buffer",
    "node-queue-size",
    "query-inline-budget",
    "query-queue-size",
    "query-threads",
];

/// Plan T32: how `psinode-rs` spreads queries over threads. Not in the C++
/// node (each is listed in `doc/rust-node-review-notes.md`). Unlike the
/// other options of `psinode-rs` only, these are read from the config file
/// too, and the node keeps them when it rewrites the file; they are not in
/// the host configuration document the services read (x-admin stops a node
/// on a key it does not know). No abbreviation, as [`rust_only_options`].
pub fn thread_options() -> OptionsDescription {
    let mut d = OptionsDescription::new("psinode-rs only: queries and connections");
    let mut add = |name, semantic, description: &str| {
        let mut o = option(name, "", semantic, description);
        o.exact_only = true;
        d.add(o);
    };
    // Not a thread option: the one other option of psinode-rs only that
    // the config file has too, and it is read, kept and hidden from the
    // services the same way (`LIGHT-RECORDS.md`).
    add(
        "confirm-retention",
        with_default(value("seconds", validate_u64), "2592000", "2592000"),
        "How long the node keeps the BlockConfirm of an irreversible block for services to read (database blockConfirm), by block time. The confirm a change of producers rests on is kept for good. 0: every confirm is kept for good",
    );
    add(
        "query-threads",
        with_default(value("num", validate_u32), "2", "2"),
        "Threads that run the queries a service thread does not run itself (see query-inline-budget). They hold no connections. 0: such queries run on the node's own thread, between blocks",
    );
    add(
        "query-inline-budget",
        with_default(value("microseconds", validate_u64), "4000", "4000"),
        "How long a query may run on the thread that holds its connection (service-threads). A query that is cut off there runs again on a query thread; a request that says how long it may take (the header Psibase-Query-Budget, in milliseconds) goes to a query thread at once if that is longer, and is cut off at what it said (at most http-timeout)",
    );
    add(
        "query-queue-size",
        with_default(value("num", validate_u32), "64", "64"),
        "Queries one service thread may have waiting at one query thread. One more is answered 503",
    );
    add(
        "node-queue-size",
        with_default(value("num", validate_u32), "1024", "1024"),
        "Requests one service thread may have waiting for the node's own thread (transactions, native endpoints, what writes node-local state). One more is answered 503",
    );
    add(
        "connection-idle-buffer",
        with_default(value("bytes", validate_u32), "0", "0"),
        "Bytes of read buffer a connection keeps while it has no request or message in hand. Above that its buffer is its thread's, borrowed while bytes arrive",
    );
    add(
        "connection-send-buffer",
        with_default(value("bytes", validate_u32), "65536", "65536"),
        "The kernel's send buffer of each accepted connection (SO_SNDBUF). 0: the system's default",
    );
    add(
        "connection-recv-buffer",
        with_default(value("bytes", validate_u32), "16384", "16384"),
        "The kernel's receive buffer of each accepted connection (SO_RCVBUF). 0: the system's default",
    );
    d
}

/// The help of [`rust_only_options`] and [`thread_options`]. `psinode-rs
/// --help` does not print it; it is in `NOTES.md` and printed for
/// `PSINODE_RS_HELP=1`.
pub fn rust_only_help() -> String {
    format!(
        "{}
{}
{}",
        rust_only_options().print(),
        block_proofs_options().print(),
        thread_options().print()
    )
}

/// Everything the command line knows (C++ `desc`), and the options of
/// `psinode-rs` only
pub fn command_line_options() -> OptionsDescription {
    let mut d = common_options();
    d.options.extend(command_only_options());
    d.options.extend(consensus_record_options());
    d.options.extend(consensus_record_wait_options());
    d.options.extend(health_options());
    d.add_all(&engine_options());
    d.options.extend(legacy_options());
    d.add_all(&rust_only_options());
    d.add_all(&block_proofs_options());
    d.add_all(&thread_options());
    d
}

/// Everything the config file knows (C++ `cfg_opts`)
pub fn config_file_options() -> OptionsDescription {
    let mut d = common_options();
    d.options.extend(consensus_record_wait_options());
    d.options.extend(health_options());
    d.add(option(
        "logger.*",
        "",
        value("arg", any),
        "Log configuration",
    ));
    d.options.extend(legacy_options());
    d.options.extend(block_proofs_options().options);
    d.options.extend(thread_options().options);
    d
}

/// What `psinode --help` prints (to standard error, with exit status 1)
pub fn help_text() -> String {
    let mut common = common_options();
    common.options.extend(command_only_options());
    format!(
        "{USAGE}\n\n{}\n{}\n",
        common.print(),
        engine_options().print()
    )
}

/// What `psinode --version` prints (to standard error, with exit status 1)
pub fn version_text() -> String {
    format!("psinode {VERSION}\n")
}

// ---- the result ----------------------------------------------------------

/// The value of a service-defined option: a string, or a list of strings
/// for an option that was given more than once (C++ `ExtraConfigField`).
/// What the config file gives is always the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtraConfigField {
    String(String),
    List(Vec<String>),
}

/// C++ `PsinodeServiceConfig`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceConfig {
    /// The command line arguments that psinode did not recognize. A
    /// configuration written through x-admin does not carry them.
    pub argv: Option<Vec<String>>,
    /// The config file keys that psinode did not recognize
    pub config: BTreeMap<String, ExtraConfigField>,
}

/// C++ `extraConfig`: the unregistered keys of a config file, without a
/// leading `service.`
fn extra_config(options: &[ParsedOption]) -> BTreeMap<String, ExtraConfigField> {
    let mut result: BTreeMap<String, ExtraConfigField> = BTreeMap::new();
    for option in options {
        if !option.unregistered || option.value.is_empty() {
            continue;
        }
        let key = option
            .string_key
            .strip_prefix("service.")
            .unwrap_or(&option.string_key);
        match result.get_mut(key) {
            Some(ExtraConfigField::List(list)) => list.extend(option.value.iter().cloned()),
            _ => {
                result.insert(
                    key.to_string(),
                    ExtraConfigField::List(option.value.clone()),
                );
            }
        }
    }
    result
}

/// Every option of a node, with the value it runs with
pub struct Options {
    pub database: String,
    pub proof_timeout_ms: u64,
    pub producer: String,
    /// The keys of `--key`, in order
    pub keys: Arc<psinode_prover::CompoundProver>,
    /// The passphrase that encrypts `<database>/secrets`: the contents of
    /// `--passphrase-file` without its trailing newlines, or
    /// `PSIBASE_PASSPHRASE`, or empty
    pub passphrase: String,
    pub passphrase_file: String,
    pub listen: Vec<ListenSpec>,
    pub mount: Vec<MountArg>,
    pub database_template: String,
    pub database_cache_policy: String,
    pub database_sync: String,
    pub database_max_size: u64,
    pub database_min_free_space: u64,
    pub tls_trustfile: Vec<String>,
    pub tls_cert: String,
    pub tls_key: String,
    pub pkcs11_modules: Vec<String>,
    pub http_timeout: Timeout,
    pub service_threads: u64,
    pub max_websockets: u32,
    pub socket_lag_budget: u32,
    pub ui_events: bool,
    pub transaction_traces: bool,
    pub usage_metering: bool,
    pub usage_trusted_proxy: Vec<String>,
    pub usage_max_records: u64,
    pub usage_retention_base: u64,
    pub usage_retention_per_unit: u64,
    pub usage_retention_max: u64,
    pub usage_window: u64,
    pub usage_flush_interval: u64,
    /// `--vm-engine`, if it was given
    pub vm_engine: Option<String>,
    /// `--debug-services` was given
    pub debug_services: bool,
    /// `--skip-consensus-record-wait` was given (on the command line: the
    /// config file does not have it)
    pub skip_consensus_record_wait: bool,
    /// `--insecure-test-mode` was given (on the command line: the config
    /// file does not have it)
    pub insecure_test_mode: bool,
    /// `consensus-record-wait-min`, `consensus-record-wait-max`: the bounds
    /// of the wait of a producer without a consensus record, in seconds
    pub consensus_record_wait_min: u64,
    pub consensus_record_wait_max: u64,
    /// `health-span`: seconds of health records the node keeps; 0: none
    pub health_span: u32,
    /// `health-recorder`: whether the node keeps the health record
    pub health_recorder: bool,
    /// `logger.<name>.<option>` of the config file, in order of name
    pub loggers: Vec<(String, String)>,
    /// What the node does not know and the services get
    pub service: ServiceConfig,
    /// The command line as it was read, for a restart (C++ `original_args`)
    pub command_line: Vec<ParsedOption>,
    /// A config file value that the host configuration document would hold
    /// is not UTF-8. The C++ node reads such a file and then fails when it
    /// writes the document ("json: string is not valid UTF-8").
    pub not_utf8_in_document: bool,
    /// The names of the options that were given, on the command line or in
    /// the config file (not those that only have their default), in order
    /// of name. `logger.*` options are not listed.
    pub given: Vec<String>,
    /// The options of `psinode-rs` only ([`rust_only_options`])
    pub rust: RustOnly,
}

/// The values of [`rust_only_options`]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustOnly {
    pub status_interval: u64,
    pub dump_state: Option<String>,
    pub dump_dbs: Vec<u32>,
    /// `--artifacts` as it was given; `None`: the default
    pub artifacts: Option<String>,
    pub reconnect_seconds: u64,
    pub stop_at_block: Option<u32>,
    /// `delta-sync-from` and what goes with it
    pub delta_sync: DeltaSync,
    /// `confirm-retention`, seconds; 0: for good. Command line and config
    /// file.
    pub confirm_retention: u64,
    /// `--block-proofs none`: the node takes blocks without their proofs
    /// sections (doc/consensus/block-sections.md, section 4)
    pub without_proofs: bool,
    /// `--block-log-compression off`: the rows of the block log stay as
    /// they are written
    pub block_log_plain: bool,
    /// `--block-compression off`: the node asks its peers for blocks as
    /// they are
    pub blocks_uncompressed: bool,
    /// [`thread_options`]
    pub threads: ThreadOptions,
}

/// The values of [`thread_options`]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadOptions {
    pub query_threads: u32,
    pub query_inline_budget_us: u64,
    pub query_queue_size: u32,
    pub node_queue_size: u32,
    pub connection_idle_buffer: u32,
    pub connection_send_buffer: u32,
    pub connection_recv_buffer: u32,
}

impl Default for ThreadOptions {
    fn default() -> Self {
        ThreadOptions {
            query_threads: 2,
            query_inline_budget_us: 4000,
            query_queue_size: 64,
            node_queue_size: 1024,
            connection_idle_buffer: 0,
            connection_send_buffer: 65536,
            connection_recv_buffer: 16384,
        }
    }
}

impl Default for RustOnly {
    fn default() -> Self {
        RustOnly {
            status_interval: 0,
            dump_state: None,
            dump_dbs: vec![0, 2],
            artifacts: None,
            reconnect_seconds: 30,
            stop_at_block: None,
            delta_sync: DeltaSync::default(),
            confirm_retention: 30 * 24 * 60 * 60,
            without_proofs: false,
            block_log_plain: false,
            blocks_uncompressed: false,
            threads: ThreadOptions::default(),
        }
    }
}

/// The command-line flags of x-admin that mean nothing to the node itself.
/// The node only has to let them through to the service (they reach it in
/// `service.argv` of the host configuration document, like every argument
/// the node does not know); x-admin acts on them in `startSession`. This is
/// the one place that names them: `AdminOptions::of` refuses an argument
/// that is neither here nor one of `--host` / `-o`, `--peer`, `--p2p`, as
/// x-admin does, so that a node without services stops on it too. A package
/// whose x-admin is older than a flag still stops the node on it itself.
///
/// `--admin-reset-passkey`: forget the admin passkey at start
/// (`AdminLogin::resetOption`, gofractally/psibase#2395).
pub const XADMIN_OWN_FLAGS: &[&str] = &["--admin-reset-passkey"];

/// What x-admin makes of the options the node does not know (C++
/// `XAdmin::startSession`, `packages/local/XAdmin/src/XAdmin.cpp:636-700`):
/// `--host` / `-o`, `--peer` and `--p2p` of the command line, `host`,
/// `peer` and `p2p` of the config file. The command line's hosts and peers
/// hide the file's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminOptions {
    pub p2p: bool,
    pub hosts: Vec<String>,
    pub peers: Vec<String>,
}

impl AdminOptions {
    /// `service` without its peers: no `--peer` argument, no `peer` key.
    /// For a node that connects to its peers itself: x-admin gives the
    /// peers it reads to x-peers, which opens the connections, and a node
    /// whose services cannot open sockets must not ask them to.
    pub fn without_peers(service: &ServiceConfig) -> ServiceConfig {
        let mut out = service.clone();
        out.config.remove("peer");
        if let Some(argv) = &service.argv {
            let mut kept = Vec::new();
            let mut i = 0;
            while i < argv.len() {
                let arg = &argv[i];
                if arg == "--peer" && i + 1 < argv.len() {
                    i += 2;
                } else if arg.starts_with("--peer=") {
                    i += 1;
                } else {
                    kept.push(arg.clone());
                    i += 1;
                }
            }
            out.argv = Some(kept);
        }
        out
    }

    /// The keys of the config file that neither the node nor x-admin knows,
    /// in order of name. They do not stop the node (x-admin logs a warning
    /// for each when the node starts, "Unknown option in the config file:
    /// ..."; a node without services says it itself), and their lines stay
    /// in the file when the node rewrites it.
    pub fn unknown_keys(service: &ServiceConfig) -> Vec<&str> {
        service
            .config
            .keys()
            .map(String::as_str)
            .filter(|key| !matches!(*key, "p2p" | "host" | "peer"))
            .collect()
    }

    /// x-admin's warning for a key of [`AdminOptions::unknown_keys`]
    pub fn unknown_key_warning(key: &str) -> String {
        format!("Unknown option in the config file: {key} (ignored; the line is kept)")
    }

    /// `Err` is x-admin's message for an argument of the command line it
    /// does not know ("Unknown option: ..."), with which the node does not
    /// come up. A key of the config file it does not know is not an error
    /// ([`AdminOptions::unknown_keys`]).
    pub fn of(service: &ServiceConfig) -> Result<AdminOptions, String> {
        fn truth(value: &str, default: bool) -> bool {
            match value {
                "yes" | "true" | "on" | "1" => true,
                "no" | "false" | "off" | "0" => false,
                _ => default,
            }
        }
        fn items(field: &ExtraConfigField) -> Option<&[String]> {
            match field {
                ExtraConfigField::List(list) => Some(list),
                ExtraConfigField::String(_) => None,
            }
        }
        // parseOption(name, iter, end, vector&): "--name value",
        // "--name=value", and for a two-character name "-ovalue"
        fn take_list(
            names: &[&str],
            argv: &[String],
            i: &mut usize,
            out: &mut Vec<String>,
        ) -> bool {
            for name in names {
                let Some(rest) = argv[*i].strip_prefix(name) else {
                    continue;
                };
                if rest.is_empty() {
                    if *i + 1 >= argv.len() {
                        continue;
                    }
                    out.push(argv[*i + 1].clone());
                    *i += 2;
                    return true;
                }
                if name.len() == 2 {
                    out.push(rest.to_string());
                    *i += 1;
                    return true;
                }
                if let Some(value) = rest.strip_prefix('=') {
                    out.push(value.to_string());
                    *i += 1;
                    return true;
                }
            }
            false
        }
        let mut result = AdminOptions::default();
        for (key, field) in &service.config {
            match key.as_str() {
                // parseOptionList(value, false): the last one; a value that
                // is no boolean is the default
                "p2p" => {
                    result.p2p = items(field)
                        .and_then(|l| l.last())
                        .is_some_and(|v| truth(v, false))
                }
                "host" => result.hosts = items(field).map(<[String]>::to_vec).unwrap_or_default(),
                "peer" => result.peers = items(field).map(<[String]>::to_vec).unwrap_or_default(),
                // A key of the config file that nobody knows does not
                // stop the node (gofractally/psibase#2389; x-admin, the
                // same): [`AdminOptions::unknown_keys`] is what to say.
                _ => {}
            }
        }
        let (mut hosts, mut peers) = (Vec::new(), Vec::new());
        let argv = service.argv.as_deref().unwrap_or_default();
        let mut i = 0;
        while i < argv.len() {
            if take_list(&["-o", "--host"], argv, &mut i, &mut hosts)
                || take_list(&["--peer"], argv, &mut i, &mut peers)
            {
                continue;
            }
            // parseOption(name, arg, bool&): "--name" or "--name=value"
            let flag = |name: &str| match argv[i].strip_prefix(name) {
                Some("") => Some(true),
                Some(rest) if rest.starts_with('=') => Some(truth(&rest[1..], false)),
                _ => None,
            };
            if let Some(value) = flag("--p2p") {
                result.p2p = value;
            } else if !XADMIN_OWN_FLAGS.iter().any(|name| flag(name).is_some()) {
                return Err(format!("Unknown option: {}", argv[i]));
            }
            i += 1;
        }
        if !hosts.is_empty() {
            result.hosts = hosts;
        }
        if !peers.is_empty() {
            result.peers = peers;
        }
        Ok(result)
    }
}

/// How reading the options ended
pub enum Outcome {
    Run(Box<Options>),
    /// `--help`: print [`help_text`] to standard error, exit 1
    Help,
    /// `--version`: print [`version_text`] to standard error, exit 1
    Version,
    /// Print the message to standard error, exit 1
    Error(String),
}

/// What the options need from the process: the working directory, the
/// environment and the installation. A test gives its own.
pub struct Environment {
    /// Where relative paths start (C++ `std::filesystem::current_path()`)
    pub current_dir: PathBuf,
    /// The installation prefix: `share/psibase/config.in` under it is the
    /// config template
    pub prefix: PathBuf,
    /// `PSIBASE_PASSPHRASE`
    pub passphrase: Option<String>,
}

impl Environment {
    pub fn of_process() -> std::io::Result<Environment> {
        Ok(Environment {
            current_dir: std::env::current_dir()?,
            prefix: psinode_config::prefix::install_prefix()?,
            passphrase: std::env::var("PSIBASE_PASSPHRASE").ok(),
        })
    }

    /// C++ `config_template_path`: what a database without a config file
    /// starts with
    pub fn config_template_path(&self) -> PathBuf {
        self.prefix.join("share").join("psibase").join("config.in")
    }

    /// C++ `database_template_path`: the local services a new database is
    /// initialized from
    pub fn database_template_path(&self) -> PathBuf {
        self.prefix.join("share").join("psibase").join("services")
    }

    /// C++ `package_path`
    pub fn package_path(&self) -> PathBuf {
        self.prefix.join("share").join("psibase").join("packages")
    }
}

fn names(desc: &OptionsDescription) -> Vec<&str> {
    desc.options.iter().map(|o| o.long_name).collect()
}

/// C++ `psibase::parse_config_file` into the options of
/// `boost::program_options`
fn read_config_file(
    contents: &[u8],
    desc: &OptionsDescription,
    path: &Path,
) -> Result<Vec<ParsedOption>, Error> {
    let options = parse_config_file(
        contents,
        &names(desc),
        &CONFIG_OPTIONS,
        &path.to_string_lossy(),
    )
    .map_err(|e| Error(e.0))?;
    Ok(options
        .into_iter()
        .map(|o| ParsedOption {
            string_key: o.key.clone(),
            value: vec![o.value],
            original_tokens: vec![o.key, o.original_value],
            unregistered: o.unregistered,
            not_utf8: !o.valid_utf8,
            ..Default::default()
        })
        .collect())
}

/// The checks the C++ runs as notifiers, in order of the option's name,
/// and the values they produce
fn notify(vm: &VariablesMap, env: &Environment, out: &mut Options) -> Result<(), String> {
    let cast = |name: &str, bits: u32| -> u64 {
        vm.value(name)
            .and_then(|v| lexical_cast_unsigned(v, bits))
            .unwrap_or(0)
    };
    let text = |name: &str| vm.value(name).unwrap_or("").to_string();
    let list = |name: &str| vm.get(name).map(|v| v.values.clone()).unwrap_or_default();
    let boolean = |name: &str| {
        vm.value(name)
            .map_or(true, |v| parse_bool(v).unwrap_or(true))
    };
    for (name, variable) in vm.iter() {
        if !variable.defaulted && !name.starts_with("logger.") {
            out.given.push(name.to_string());
        }
        match name {
            "skip-consensus-record-wait" => out.skip_consensus_record_wait = true,
            "insecure-test-mode" => out.insecure_test_mode = true,
            "consensus-record-wait-min" => out.consensus_record_wait_min = cast(name, 32),
            "consensus-record-wait-max" => out.consensus_record_wait_max = cast(name, 32),
            "health-span" => out.health_span = parse_health_span(&text(name))?,
            "health-recorder" => out.health_recorder = boolean(name),
            "artifacts" => out.rust.artifacts = Some(text(name)),
            "dump-dbs" => out.rust.dump_dbs = parse_dbs(&text(name)).unwrap_or_default(),
            "dump-state" => out.rust.dump_state = Some(text(name)),
            "reconnect-seconds" => out.rust.reconnect_seconds = cast(name, 64),
            "status-interval" => out.rust.status_interval = cast(name, 64),
            "stop-at-block" => out.rust.stop_at_block = Some(cast(name, 32) as u32),
            "delta-sync-from" => out.rust.delta_sync.from = Some(text(name)),
            "trusted-head" => out.rust.delta_sync.trusted_head = parse_block_id(&text(name)),
            "trusted-genesis" => out.rust.delta_sync.trusted_genesis = parse_block_id(&text(name)),
            "delta-sync-threshold" => out.rust.delta_sync.threshold = cast(name, 32) as u32,
            "delta-sync-host" => out.rust.delta_sync.host = Some(text(name)),
            "confirm-retention" => out.rust.confirm_retention = cast(name, 64),
            "block-proofs" => out.rust.without_proofs = text(name) == "none",
            "block-log-compression" => out.rust.block_log_plain = text(name) == "off",
            "block-compression" => out.rust.blocks_uncompressed = text(name) == "off",
            "query-threads" => out.rust.threads.query_threads = cast(name, 32) as u32,
            "query-inline-budget" => out.rust.threads.query_inline_budget_us = cast(name, 64),
            "query-queue-size" => out.rust.threads.query_queue_size = cast(name, 32) as u32,
            "node-queue-size" => out.rust.threads.node_queue_size = cast(name, 32) as u32,
            "connection-idle-buffer" => {
                out.rust.threads.connection_idle_buffer = cast(name, 32) as u32
            }
            "connection-send-buffer" => {
                out.rust.threads.connection_send_buffer = cast(name, 32) as u32
            }
            "connection-recv-buffer" => {
                out.rust.threads.connection_recv_buffer = cast(name, 32) as u32
            }
            "database-cache-policy" => {
                out.database_cache_policy = text(name);
                if out.database_cache_policy != "disabled" {
                    return Err(
                        "Unsupported database-cache-policy; this candidate supports only disabled"
                            .into(),
                    );
                }
            }
            "database-cache-size" => {
                return Err("database-cache-size is a removed control; replace it with database-cache-policy=disabled (psitri read promotion off, pinned-cache budget 0 MiB)".into());
            }
            "database-max-size" => {
                out.database_max_size = parse_byte_size(&text(name)).unwrap_or(0);
            }
            "database-min-free-space" => {
                out.database_min_free_space = parse_byte_size(&text(name)).unwrap_or(0);
            }
            "database-sync" => {
                out.database_sync = text(name);
                if !matches!(out.database_sync.as_str(), "none" | "flush" | "full") {
                    return Err("Unsupported database-sync; expected none, flush, or full".into());
                }
            }
            "database-template" => out.database_template = text(name),
            "debug-services" => out.debug_services = !variable.defaulted,
            "http-timeout" => {
                out.http_timeout = Timeout::parse(&text(name)).unwrap_or(Timeout::NONE)
            }
            "key" => {
                for key in &variable.values {
                    let prover =
                        psinode_prover::prover_from_key_option(key).map_err(|e| e.to_string())?;
                    out.keys.add(Arc::new(prover));
                }
            }
            "listen" => {
                out.listen = variable
                    .values
                    .iter()
                    .filter_map(|v| ListenSpec::parse(v))
                    .collect();
            }
            "max-websockets" => out.max_websockets = cast(name, 32) as u32,
            "mount" => out.mount = variable.values.iter().map(|v| MountArg::parse(v)).collect(),
            "passphrase-file" => {
                out.passphrase_file = text(name);
                if !out.passphrase_file.is_empty() {
                    // Relative to the working directory, as open(2) has it
                    let path = env.current_dir.join(&out.passphrase_file);
                    let mut contents = std::fs::read(&path)
                        .map_err(|_| format!("read {} failed", out.passphrase_file))?;
                    while matches!(contents.last(), Some(b'\r' | b'\n')) {
                        contents.pop();
                    }
                    out.passphrase = String::from_utf8_lossy(&contents).into_owned();
                } else {
                    out.passphrase = env.passphrase.clone().unwrap_or_default();
                }
            }
            "pkcs11-module" => out.pkcs11_modules = list(name),
            "producer" => out.producer = text(name),
            "proof-timeout-ms" => {
                out.proof_timeout_ms = cast(name, 64);
                if out.proof_timeout_ms == 0 || out.proof_timeout_ms > 60000 {
                    return Err("proof-timeout-ms must be between 1 and 60000".into());
                }
            }
            "service-threads" => out.service_threads = cast(name, 64),
            "socket-lag-budget" => out.socket_lag_budget = cast(name, 32) as u32,
            "tls-cert" => out.tls_cert = text(name),
            "tls-key" => out.tls_key = text(name),
            "tls-trustfile" => out.tls_trustfile = list(name),
            "transaction-traces" => out.transaction_traces = boolean(name),
            "ui-events" => out.ui_events = boolean(name),
            "usage-flush-interval" => out.usage_flush_interval = cast(name, 64),
            "usage-max-records" => out.usage_max_records = cast(name, 64),
            "usage-metering" => out.usage_metering = boolean(name),
            "usage-retention-base" => out.usage_retention_base = cast(name, 64),
            "usage-retention-max" => out.usage_retention_max = cast(name, 64),
            "usage-retention-per-unit" => out.usage_retention_per_unit = cast(name, 64),
            "usage-trusted-proxy" => out.usage_trusted_proxy = list(name),
            "usage-window" => out.usage_window = cast(name, 64),
            "vm-engine" => {
                let engine = text(name);
                if !ENGINES.contains(&engine.as_str()) {
                    return Err(format!(
                        "no execution engine named {} in this build ({})",
                        engine,
                        ENGINES.join(", ")
                    ));
                }
                out.vm_engine = Some(engine);
            }
            _ if name.starts_with("logger.") => {
                out.loggers.push((
                    name.to_string(),
                    variable.values.first().cloned().unwrap_or_default(),
                ));
            }
            // help, version
            _ => {}
        }
    }
    // The wait of a producer without a consensus record (C++ `main`)
    // (An unsigned option reads "-5" as a number near 2^32, a wait of 136
    // years, without a word: a negative value is refused, and so is one
    // above ten years.)
    for (name, value) in [
        ("consensus-record-wait-min", out.consensus_record_wait_min),
        ("consensus-record-wait-max", out.consensus_record_wait_max),
    ] {
        let given = vm.value(name).map_or("", str::trim);
        if given.starts_with('-') || value > 315_360_000 {
            let shown = if given.starts_with('-') {
                given.to_string()
            } else {
                value.to_string()
            };
            return Err(format!(
                "{name} is {shown}: it is a number of seconds, 0 or more (and at most 315360000). The node does not start"
            ));
        }
    }
    if out.consensus_record_wait_max < out.consensus_record_wait_min {
        return Err(format!(
            "consensus-record-wait-max ({} s) is less than consensus-record-wait-min ({} s): the wait of a producer without a consensus record is drawn between the two. The node does not start",
            out.consensus_record_wait_max, out.consensus_record_wait_min
        ));
    }
    // After the notifiers (C++ parse_args)
    for prefix in &out.usage_trusted_proxy {
        if crate::ip::parse_ip_address_prefix(prefix).is_none() {
            return Err(format!(
                "usage-trusted-proxy: not an address prefix: {prefix}"
            ));
        }
    }
    Ok(())
}

fn new_options(database: String) -> Options {
    Options {
        database,
        proof_timeout_ms: 0,
        producer: String::new(),
        keys: Arc::new(psinode_prover::CompoundProver::new()),
        passphrase: String::new(),
        passphrase_file: String::new(),
        listen: Vec::new(),
        mount: Vec::new(),
        database_template: String::new(),
        database_cache_policy: String::new(),
        database_sync: String::new(),
        database_max_size: 0,
        database_min_free_space: 0,
        tls_trustfile: Vec::new(),
        tls_cert: String::new(),
        tls_key: String::new(),
        pkcs11_modules: Vec::new(),
        http_timeout: Timeout::NONE,
        service_threads: 0,
        max_websockets: 0,
        socket_lag_budget: 0,
        ui_events: true,
        transaction_traces: true,
        usage_metering: true,
        usage_trusted_proxy: Vec::new(),
        usage_max_records: 0,
        usage_retention_base: 0,
        usage_retention_per_unit: 0,
        usage_retention_max: 0,
        usage_window: 0,
        usage_flush_interval: 0,
        vm_engine: None,
        debug_services: false,
        skip_consensus_record_wait: false,
        insecure_test_mode: false,
        consensus_record_wait_min: DEFAULT_CONSENSUS_RECORD_WAIT_MIN,
        consensus_record_wait_max: DEFAULT_CONSENSUS_RECORD_WAIT_MAX,
        health_span: DEFAULT_HEALTH_SPAN,
        health_recorder: true,
        loggers: Vec::new(),
        service: ServiceConfig::default(),
        command_line: Vec::new(),
        not_utf8_in_document: false,
        given: Vec::new(),
        rust: RustOnly::default(),
    }
}

/// Reads the options of a node from its command line (`argv` without the
/// program name) and its config file, as `main` of the C++ does up to the
/// point where it would start the node.
pub fn parse(argv: &[String], env: &Environment) -> Outcome {
    // The database is the first argument, if that is not an option.
    let (database, args) = match argv.first() {
        Some(first) if !first.starts_with('-') => (Some(first.clone()), &argv[1..]),
        _ => (None, argv),
    };
    let desc = command_line_options();
    let cfg_opts = config_file_options();
    let mut vm = VariablesMap::default();
    let mut options = new_options(database.clone().unwrap_or_default());

    let result = (|| -> Result<(), String> {
        let parsed = parse_command_line(&desc, args).map_err(|e| e.0)?;
        options.service.argv = Some(collect_unrecognized(&parsed));
        vm.store(&parsed, &desc, true).map_err(|e| e.0)?;
        options.command_line = parsed;
        let Some(database) = &database else {
            return Err("database is required".into());
        };
        let config_path = Path::new(database).join("config");
        let absolute = env.current_dir.join(&config_path);
        // std::filesystem::is_regular_file follows symlinks; exists() too.
        let source = if absolute.is_file() {
            Some(absolute)
        } else if !absolute.exists() {
            let template = env.config_template_path();
            template.is_file().then_some(template)
        } else {
            None
        };
        if let Some(source) = source {
            // An unreadable file reads as an empty one, as a failed
            // std::ifstream does.
            let contents = std::fs::read(&source).unwrap_or_default();
            // The messages name the config file of the database, also when
            // the template is what is read.
            let parsed = read_config_file(&contents, &cfg_opts, &config_path).map_err(|e| e.0)?;
            options.service.config = extra_config(&parsed);
            // What of the file ends up in the host configuration document:
            // the service options, and the node's own that are part of it.
            options.not_utf8_in_document = parsed.iter().any(|o| {
                o.not_utf8
                    && ((o.unregistered && !o.value.is_empty())
                        || o.string_key.starts_with("logger.")
                        || matches!(
                            o.string_key.as_str(),
                            "listen" | "pkcs11-module" | "tls-cert" | "tls-key" | "tls-trustfile"
                        ))
            });
            vm.store(&parsed, &cfg_opts, false).map_err(|e| e.0)?;
        }
        notify(&vm, env, &mut options)
    })();

    if let Err(message) = result {
        if vm.count("help") == 0 && vm.count("version") == 0 {
            return Outcome::Error(message);
        }
    }
    if vm.count("help") != 0 {
        return Outcome::Help;
    }
    if vm.count("version") != 0 {
        return Outcome::Version;
    }
    Outcome::Run(Box::new(options))
}

impl Options {
    /// The keys the node holds, as a prover lists them: the type's name
    /// and the public half. Keys and no claims.
    pub fn held_keys(&self) -> Vec<psinode_prover::HeldKey> {
        let mut keys = Vec::new();
        self.keys.get_keys(&mut keys);
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_byte_size("0").unwrap(), 0);
        assert_eq!(parse_byte_size("1 GiB").unwrap(), 1 << 30);
        assert_eq!(parse_byte_size("1G").unwrap(), 1 << 30);
        assert_eq!(parse_byte_size("3MB").unwrap(), 3_000_000);
        assert_eq!(parse_byte_size("7\t K").unwrap(), 7 << 10);
        assert_eq!(parse_byte_size("5B").unwrap(), 5);
        assert_eq!(
            parse_byte_size("5 ").unwrap_err(),
            Invalid::Value("".into())
        );
        assert_eq!(
            parse_byte_size("5 gib").unwrap_err(),
            Invalid::Value("gib".into())
        );
        assert_eq!(
            parse_byte_size("x").unwrap_err(),
            Invalid::Value("x".into())
        );
        assert_eq!(
            parse_byte_size("-1").unwrap_err(),
            Invalid::Value("-1".into())
        );
        assert_eq!(parse_byte_size("").unwrap_err(), Invalid::Value("".into()));
        assert!(parse_byte_size("18446744073709551616").is_err());
    }

    #[test]
    fn timeouts() {
        let t = |s: &str| Timeout::parse(s).unwrap();
        assert_eq!(t(""), Timeout::NONE);
        assert_eq!(t("inf"), Timeout::NONE);
        assert_eq!(t("off"), Timeout::NONE);
        assert_eq!(t("4"), Timeout(4_000_000));
        assert_eq!(t("4s"), Timeout(4_000_000));
        assert_eq!(t("4 s"), Timeout(4_000_000));
        assert_eq!(t("1.5"), Timeout(1_500_000));
        assert_eq!(t("250ms"), Timeout(250_000));
        assert_eq!(t("250 \u{b5}s"), Timeout(250));
        assert_eq!(t("250\u{3bc}s"), Timeout(250));
        assert_eq!(t("1500ns"), Timeout(1));
        assert_eq!(t("s"), Timeout(0));
        // one decimal point; what follows the number has to be a unit
        assert_eq!(
            Timeout::parse("1.2.3").unwrap_err(),
            Invalid::Value(".3".into())
        );
        assert_eq!(
            Timeout::parse("4 minutes").unwrap_err(),
            Invalid::Value("minutes".into())
        );
        assert_eq!(Timeout::parse("x").unwrap_err(), Invalid::Value("x".into()));
        assert_eq!(Timeout(4_000_000).to_string(), "4 s");
        assert_eq!(Timeout(1_500_000).to_string(), "1500 ms");
        assert_eq!(Timeout(250).to_string(), "250 us");
        assert_eq!(Timeout::NONE.to_string(), "inf");
        assert_eq!(Timeout(0).to_string(), "0 s");
        // What a host configuration document can put there
        assert_eq!(Timeout(-1).to_string(), "-1 us");
        assert_eq!(Timeout(-1).micros(), Some(-1));
        assert_eq!(Timeout::NONE.micros(), None);
    }

    #[test]
    fn bools_and_mounts() {
        assert_eq!(parse_bool("ON"), Ok(true));
        assert_eq!(parse_bool("No"), Ok(false));
        assert_eq!(parse_bool(""), Ok(true));
        assert_eq!(parse_bool("Maybe"), Err(Invalid::Bool("maybe".into())));
        assert_eq!(
            MountArg::parse("/a:/b:c"),
            MountArg {
                host_path: "/a".into(),
                mount_path: "/b:c".into()
            }
        );
        assert_eq!(
            MountArg::parse("/a"),
            MountArg {
                host_path: "/a".into(),
                mount_path: "/a".into()
            }
        );
    }

    /// The folder a test reads its options in: one for each test (a test
    /// runs on a thread of its own), so that a test removes only its own.
    fn integ_dir() -> std::path::PathBuf {
        let thread: String = format!("{:?}", std::thread::current().id())
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        std::env::temp_dir().join(format!(
            "psinode-rs-integ-options-{}-{thread}",
            std::process::id()
        ))
    }

    /// Removes a test's folder when the test ends, passed or failed.
    struct Removed(std::path::PathBuf);
    impl Drop for Removed {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn read(args: &[&str]) -> Result<Box<Options>, String> {
        let dir = integ_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let env = Environment {
            current_dir: dir.clone(),
            prefix: dir.join("no-installation"),
            passphrase: None,
        };
        let argv: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let outcome = parse(&argv, &env);
        // (removed here where it is empty; a test that wrote a config file
        // into it removes it with the file: `Removed`)
        let _ = std::fs::remove_dir(&dir);
        match outcome {
            Outcome::Run(options) => Ok(options),
            Outcome::Error(message) => Err(message),
            Outcome::Help => Err("<help>".into()),
            Outcome::Version => Err("<version>".into()),
        }
    }

    /// `consensus-record-wait-min`, `consensus-record-wait-max`: the
    /// command line, the config file, the defaults, and what is refused.
    #[test]
    fn the_wait_of_a_producer_without_a_consensus_record_is_configured() {
        let o = read(&["db-wait"]).unwrap();
        assert_eq!(
            (o.consensus_record_wait_min, o.consensus_record_wait_max),
            (300, 600)
        );
        assert_eq!(
            (
                DEFAULT_CONSENSUS_RECORD_WAIT_MIN,
                DEFAULT_CONSENSUS_RECORD_WAIT_MAX
            ),
            (300, 600)
        );
        let o = read(&[
            "db-wait",
            "--consensus-record-wait-min",
            "5",
            "--consensus-record-wait-max=7",
        ])
        .unwrap();
        assert_eq!(
            (o.consensus_record_wait_min, o.consensus_record_wait_max),
            (5, 7)
        );
        // (the node knows them: they are not handed to the services)
        assert!(o.service.config.is_empty(), "{:?}", o.service.config);
        assert!(
            o.service.argv.as_ref().is_none_or(|argv| argv.is_empty()),
            "{:?}",
            o.service.argv
        );
        // No wait at all can be configured
        let o = read(&[
            "db-wait",
            "--consensus-record-wait-min",
            "0",
            "--consensus-record-wait-max",
            "0",
        ])
        .unwrap();
        assert_eq!(
            (o.consensus_record_wait_min, o.consensus_record_wait_max),
            (0, 0)
        );

        // The config file, and the command line over it
        let dir = integ_dir();
        let _removed = Removed(dir.clone());
        std::fs::create_dir_all(dir.join("db-wait-file")).unwrap();
        std::fs::write(
            dir.join("db-wait-file/config"),
            "consensus-record-wait-min = 11\nconsensus-record-wait-max = 12\n",
        )
        .unwrap();
        let o = read(&["db-wait-file"]).unwrap();
        assert_eq!(
            (o.consensus_record_wait_min, o.consensus_record_wait_max),
            (11, 12)
        );
        assert!(o.service.config.is_empty(), "{:?}", o.service.config);
        let o = read(&["db-wait-file", "--consensus-record-wait-max", "20"]).unwrap();
        assert_eq!(
            (o.consensus_record_wait_min, o.consensus_record_wait_max),
            (11, 20)
        );

        // The maximum is not below the minimum
        assert_eq!(
            read(&["db-wait", "--consensus-record-wait-min", "10", "--consensus-record-wait-max", "9"]).err().unwrap(),
            "consensus-record-wait-max (9 s) is less than consensus-record-wait-min (10 s): the wait of a producer without a consensus record is drawn between the two. The node does not start"
        );
        assert!(read(&["db-wait-file", "--consensus-record-wait-max", "10"]).is_err());
        assert!(read(&["db-wait", "--consensus-record-wait-min", "x"]).is_err());

        // A negative value, in the config file (an unsigned option would
        // read it as a wait of 136 years), and one above ten years
        for name in ["consensus-record-wait-min", "consensus-record-wait-max"] {
            std::fs::write(dir.join("db-wait-file/config"), format!("{name} = -5\n")).unwrap();
            assert_eq!(
                read(&["db-wait-file"]).err().unwrap(),
                format!("{name} is -5: it is a number of seconds, 0 or more (and at most 315360000). The node does not start")
            );
        }
        std::fs::write(dir.join("db-wait-file/config"), "").unwrap();
        assert_eq!(
            read(&["db-wait", "--consensus-record-wait-max=315360001"]).err().unwrap(),
            "consensus-record-wait-max is 315360001: it is a number of seconds, 0 or more (and at most 315360000). The node does not start"
        );
        assert!(read(&["db-wait", "--consensus-record-wait-max=315360000"]).is_ok());

        // Not in the help text, which is the reference build's
        assert!(!help_text().contains("consensus-record-wait"));
        // Both the command line and the config file know them
        for name in ["consensus-record-wait-min", "consensus-record-wait-max"] {
            assert!(command_line_options()
                .options
                .iter()
                .any(|o| o.long_name == name));
            assert!(config_file_options()
                .options
                .iter()
                .any(|o| o.long_name == name));
        }
    }

    /// `health-span`, `health-recorder` (gofractally/psibase#2400)
    #[test]
    fn the_span_of_the_health_record_is_configured_and_out_of_range_does_not_start() {
        let o = read(&["db-health"]).unwrap();
        assert_eq!((o.health_span, o.health_recorder), (604_800, true));
        assert!(!o.given.iter().any(|g| g.starts_with("health-")));
        for (text, span) in [
            ("0", 0),
            ("60", 60),
            ("120", 120),
            ("86400", 86_400),
            ("604800", 604_800),
        ] {
            assert_eq!(
                read(&["db-health", "--health-span", text])
                    .unwrap()
                    .health_span,
                span,
                "{text}"
            );
        }
        for text in [
            "1",
            "59",
            "604801",
            "4294967296",
            "-5",
            "1h",
            "120s",
            "12.5",
            "x",
        ] {
            assert_eq!(
                read(&["db-health", &format!("--health-span={text}")]).err().unwrap(),
                format!("health-span is {text}: it is a number of seconds, 60 to 604800 (a week), or 0 for no health record. The node does not start"),
            );
        }
        let o = read(&[
            "db-health",
            "--health-recorder",
            "off",
            "--health-span=3600",
        ])
        .unwrap();
        assert_eq!((o.health_span, o.health_recorder), (3600, false));
        assert!(read(&["db-health", "--health-recorder", "perhaps"]).is_err());

        // The config file, and the command line over it
        let dir = integ_dir();
        let _removed = Removed(dir.clone());
        std::fs::create_dir_all(dir.join("db-health-file")).unwrap();
        std::fs::write(
            dir.join("db-health-file/config"),
            "health-span = 86400\nhealth-recorder = off\n",
        )
        .unwrap();
        let o = read(&["db-health-file"]).unwrap();
        assert_eq!((o.health_span, o.health_recorder), (86_400, false));
        let o = read(&[
            "db-health-file",
            "--health-span",
            "120",
            "--health-recorder=on",
        ])
        .unwrap();
        assert_eq!((o.health_span, o.health_recorder), (120, true));
        std::fs::write(dir.join("db-health-file/config"), "health-span = 30\n").unwrap();
        assert_eq!(
            read(&["db-health-file"]).err().unwrap(),
            "health-span is 30: it is a number of seconds, 60 to 604800 (a week), or 0 for no health record. The node does not start"
        );
        std::fs::write(dir.join("db-health-file/config"), "").unwrap();

        // Not in the help text, which is the reference build's
        assert!(!help_text().contains("health-"));
        for name in ["health-span", "health-recorder"] {
            assert!(command_line_options()
                .options
                .iter()
                .any(|o| o.long_name == name));
            assert!(config_file_options()
                .options
                .iter()
                .any(|o| o.long_name == name));
        }
    }

    #[test]
    fn options_of_psinode_rs_only_leave_the_cpp_command_line_as_it_is() {
        // By their whole name, with the value after them or after '='
        let o = read(&[
            "db",
            "--status-interval",
            "3",
            "--dump-dbs=0,1,2",
            "--stop-at-block",
            "7",
            "--artifacts",
            "none",
        ])
        .unwrap();
        assert_eq!(o.rust.status_interval, 3);
        assert_eq!(o.rust.dump_dbs, vec![0, 1, 2]);
        assert_eq!(o.rust.stop_at_block, Some(7));
        assert_eq!(o.rust.artifacts.as_deref(), Some("none"));
        assert_eq!(o.service.argv.as_deref(), Some(&[][..]));
        assert_eq!(
            o.given,
            ["artifacts", "dump-dbs", "status-interval", "stop-at-block"]
        );
        assert_eq!(read(&["db"]).unwrap().rust, RustOnly::default());
        assert_eq!(
            read(&["db", "--status-interval", "x"]).err().unwrap(),
            "the argument ('x') for option '--status-interval' is invalid"
        );
        // Not by a prefix: the C++ keeps these for the services, and so
        // does this (x-admin then refuses them)
        let o = read(&["db", "--status", "3", "--dump", "--stop-at"]).unwrap();
        assert_eq!(o.rust, RustOnly::default());
        assert_eq!(
            o.service.argv.as_deref().unwrap(),
            ["--status", "3", "--dump", "--stop-at"]
        );
        // And they do not make a prefix of a C++ option ambiguous, or
        // change the text when it is: the C++ messages, word for word
        assert_eq!(
            read(&["db", "--s", "1"]).err().unwrap(),
            "option '--s' is ambiguous and matches '--service-threads', and '--socket-lag-budget'"
        );
        assert_eq!(read(&["db", "--serv", "9"]).unwrap().service_threads, 9);
        assert_eq!(
            read(&["db", "--database-s", "flush"])
                .unwrap()
                .database_sync,
            "flush"
        );
        // The operator's word about one start: on the command line, not
        // in the config file
        assert!(!read(&["db"]).unwrap().skip_consensus_record_wait);
        assert!(
            read(&["db", "--skip-consensus-record-wait"])
                .unwrap()
                .skip_consensus_record_wait
        );
        assert!(config_file_options()
            .options
            .iter()
            .all(|o| o.long_name != "skip-consensus-record-wait"));
        // A test node is one by its command line alone
        assert!(!read(&["db"]).unwrap().insecure_test_mode);
        assert!(
            read(&["db", "--insecure-test-mode"])
                .unwrap()
                .insecure_test_mode
        );
        // (by its whole name only)
        assert!(!read(&["db", "--insecure"]).is_ok_and(|o| o.insecure_test_mode));
        assert!(config_file_options()
            .options
            .iter()
            .all(|o| o.long_name != "insecure-test-mode"));
        // Not in the help, not in the config file
        assert!(!help_text().contains("status-interval"));
        // (the thread options of plan T32 are the exception: next test)
        assert!(config_file_options().options.iter().all(|o| !o.exact_only
            || BLOCK_OPTIONS.contains(&o.long_name)
            || THREAD_OPTIONS.iter().any(|name| o.long_name == *name)));
    }

    #[test]
    fn thread_options_are_read_from_the_command_line_and_the_config_file() {
        // Defaults
        let o = read(&["db"]).unwrap();
        assert_eq!(o.rust.threads, ThreadOptions::default());
        assert_eq!(
            o.rust.threads,
            ThreadOptions {
                query_threads: 2,
                query_inline_budget_us: 4000,
                query_queue_size: 64,
                node_queue_size: 1024,
                connection_idle_buffer: 0,
                connection_send_buffer: 65536,
                connection_recv_buffer: 16384,
            }
        );
        // The command line
        let o = read(&[
            "db",
            "--query-threads",
            "3",
            "--query-inline-budget=500",
            "--query-queue-size",
            "8",
            "--node-queue-size",
            "9",
            "--connection-idle-buffer",
            "1024",
            "--connection-send-buffer",
            "0",
            "--connection-recv-buffer",
            "4096",
        ])
        .unwrap();
        assert_eq!(
            o.rust.threads,
            ThreadOptions {
                query_threads: 3,
                query_inline_budget_us: 500,
                query_queue_size: 8,
                node_queue_size: 9,
                connection_idle_buffer: 1024,
                connection_send_buffer: 0,
                connection_recv_buffer: 4096,
            }
        );
        // Nothing of them is an argument for the services
        assert_eq!(o.service.argv.as_deref(), Some(&[][..]));
        assert_eq!(
            read(&["db", "--query-threads", "many"]).err().unwrap(),
            "the argument ('many') for option '--query-threads' is invalid"
        );
        // Not by a prefix, and no prefix of a C++ option changes
        let o = read(&["db", "--query-thr", "3"]).unwrap();
        assert_eq!(o.rust.threads, ThreadOptions::default());
        assert_eq!(
            read(&["db", "--http", "9"]).unwrap().http_timeout,
            Timeout(9_000_000)
        );
        // The config file; the command line wins
        let dir = integ_dir();
        let _removed = Removed(dir.clone());
        std::fs::create_dir_all(dir.join("dbt")).unwrap();
        std::fs::write(
            dir.join("dbt").join("config"),
            "query-threads = 5\nquery-inline-budget = 750\nconnection-recv-buffer = 2048\n",
        )
        .unwrap();
        let o = read(&["dbt", "--query-inline-budget", "900"]).unwrap();
        assert_eq!(o.rust.threads.query_threads, 5);
        assert_eq!(o.rust.threads.query_inline_budget_us, 900);
        assert_eq!(o.rust.threads.connection_recv_buffer, 2048);
        assert_eq!(o.rust.threads.query_queue_size, 64);
        // confirm-retention: the default, the command line, the config file
        assert_eq!(read(&["db"]).unwrap().rust.confirm_retention, 2_592_000);
        assert_eq!(
            read(&["db", "--confirm-retention", "0"])
                .unwrap()
                .rust
                .confirm_retention,
            0
        );
        std::fs::write(
            dir.join("dbt").join("config"),
            "confirm-retention = 86400\n",
        )
        .unwrap();
        assert_eq!(read(&["dbt"]).unwrap().rust.confirm_retention, 86400);
        assert_eq!(
            read(&["dbt", "--confirm-retention=60"])
                .unwrap()
                .rust
                .confirm_retention,
            60
        );
        assert_eq!(
            read(&["db", "--confirm-retention", "long"]).err().unwrap(),
            "the argument ('long') for option '--confirm-retention' is invalid"
        );
        // A key the services never see (x-admin stops a node on a key it
        // does not know): not among the service options
        assert!(o
            .service
            .config
            .keys()
            .all(|name| !THREAD_OPTIONS.iter().any(|t| name == t)));
        // Not in the C++ help; in the help of psinode-rs's own options
        for name in THREAD_OPTIONS {
            assert!(!help_text().contains(name), "{name}");
            assert!(rust_only_help().contains(&format!("--{name} ")), "{name}");
            assert!(crate::config::PsinodeConfig::is_native(name));
        }
    }

    #[test]
    fn what_x_admin_makes_of_the_service_options() {
        let o = read(&[
            "db",
            "--peer",
            "/tmp/a/socket",
            "--peer=localhost:8080",
            "--host",
            "a.example",
            "-ob.example",
            "--p2p",
        ])
        .unwrap();
        assert_eq!(
            AdminOptions::of(&o.service).unwrap(),
            AdminOptions {
                p2p: true,
                hosts: vec!["a.example".into(), "b.example".into()],
                peers: vec!["/tmp/a/socket".into(), "localhost:8080".into()],
            }
        );
        let service = |argv: &[&str], config: &[(&str, &[&str])]| ServiceConfig {
            argv: Some(argv.iter().map(|a| a.to_string()).collect()),
            config: config
                .iter()
                .map(|(k, v)| {
                    (
                        k.to_string(),
                        ExtraConfigField::List(v.iter().map(|x| x.to_string()).collect()),
                    )
                })
                .collect(),
        };
        // The config file's, unless the command line has its own
        let file: &[(&str, &[&str])] = &[
            ("p2p", &["off", "on"]),
            ("host", &["h1", "h2"]),
            ("peer", &["p1"]),
        ];
        assert_eq!(
            AdminOptions::of(&service(&[], file)).unwrap(),
            AdminOptions {
                p2p: true,
                hosts: vec!["h1".into(), "h2".into()],
                peers: vec!["p1".into()]
            }
        );
        assert_eq!(
            AdminOptions::of(&service(&["--peer", "p2", "--p2p=no"], file)).unwrap(),
            AdminOptions {
                p2p: false,
                hosts: vec!["h1".into(), "h2".into()],
                peers: vec!["p2".into()]
            }
        );
        // x-admin's own flags pass, and are nothing to the node
        for argv in [
            &["--admin-reset-passkey"][..],
            &["--admin-reset-passkey=no", "--p2p"][..],
        ] {
            let got = AdminOptions::of(&service(argv, &[])).unwrap();
            assert_eq!(
                got,
                AdminOptions {
                    p2p: argv.len() == 2,
                    ..AdminOptions::default()
                }
            );
        }
        // What it does not know stops the node
        for (argv, text) in [
            (&["--pear", "x"][..], "Unknown option: --pear"),
            (&["stray"][..], "Unknown option: stray"),
            (&["--peer"][..], "Unknown option: --peer"),
            (&["--p2px"][..], "Unknown option: --p2px"),
            (&["--hostname=x"][..], "Unknown option: --hostname=x"),
            (
                &["--admin-reset-passkeys"][..],
                "Unknown option: --admin-reset-passkeys",
            ),
        ] {
            assert_eq!(AdminOptions::of(&service(argv, &[])).unwrap_err(), text);
        }
        // Without its peers
        let stripped = AdminOptions::without_peers(&service(
            &["--host", "h", "--peer", "p1", "--peer=p2", "--p2p"],
            file,
        ));
        assert_eq!(stripped.argv.as_deref().unwrap(), ["--host", "h", "--p2p"]);
        assert!(!stripped.config.contains_key("peer") && stripped.config.contains_key("host"));
        assert_eq!(
            AdminOptions::of(&stripped).unwrap().peers,
            Vec::<String>::new()
        );
        // A key of the config file that nobody knows is not an error
        // (gofractally/psibase#2389): it is named, for a warning, and the
        // options x-admin does know are read as if it were not there.
        let odd = service(
            &["--p2p"],
            &[
                ("Producer", &["x"]),
                ("host", &["h1"]),
                ("no-such-option", &["1", "2"]),
            ],
        );
        assert_eq!(
            AdminOptions::of(&odd).unwrap(),
            AdminOptions {
                p2p: true,
                hosts: vec!["h1".into()],
                peers: vec![]
            }
        );
        assert_eq!(
            AdminOptions::unknown_keys(&odd),
            ["Producer", "no-such-option"]
        );
        assert_eq!(
            AdminOptions::unknown_key_warning("Producer"),
            "Unknown option in the config file: Producer (ignored; the line is kept)"
        );
        assert!(AdminOptions::unknown_keys(&service(&["--no-such"], file)).is_empty());
    }
}
