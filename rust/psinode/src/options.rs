//! The command line of `psinode-rs`.
//!
//! Options that the C++ `psinode` has keep its names and meaning
//! (`programs/psinode/main.cpp:2440-2630`), so that this parser can be
//! replaced by the configuration crate without changing how the binary is
//! called. Options the C++ does not have are marked "Rust only".
//!
//! | Option | C++ | Meaning here |
//! |---|---|---|
//! | `<database>` | positional `database` | the database directory; created if it does not exist |
//! | `-p`, `--producer <name>` | same | must be empty: this node does not produce (plan M3) |
//! | `-l`, `--listen <path>` | same (`endpoint`) | a unix socket path for the status endpoint; TCP endpoints are refused |
//! | `--peer <url>` | the `peer` key of old configuration files; today the `x-peers` service's URL table | a peer to stay connected to: a unix socket path, `host:port`, `http://host:port`. May be repeated |
//! | `--database-sync <none\|flush\|full>` | same | as the C++ |
//! | `--database-max-size <bytes>` | same | as the C++ (plain number of bytes) |
//! | `--database-min-free-space <bytes>` | same | as the C++ (plain number of bytes) |
//! | `-h`, `--help`; `-V`, `--version` | same | |
//! | `--log-level <level>` | no (`[logger.*]` sections) | Rust only: `error`, `warning`, `info`, `debug`, `trace`; default `info` |
//! | `--status-interval <seconds>` | no | Rust only: a status line on stdout this often (default 1; 0: never) |
//! | `--dump-state <file>` | no | Rust only: write the state at the stored head to a file and exit |
//! | `--dump-dbs <n,n,...>` | no | Rust only: the databases to dump (default `0,2`: `service`, `native`) |
//! | `--artifacts <dir>` | no (the C++ cache is `~/.cache/psibase/native-aot`) | Rust only: where compiled services are kept (default `<database>/native-aot-rs`; `none`: not kept) |
//! | `--reconnect-seconds <n>` | no (30 in `x-peers`) | Rust only: the base of the reconnect delay |
//! | `--stop-at-block <n>` | no | Rust only, for tests: stop cleanly when the head reaches block `n` |
//!
//! Not parsed at all: keys, TLS, mounts, HTTP, usage metering, service
//! threads, the database template (no local services are installed).

use psinode_storage::Durability;
use std::path::PathBuf;

pub const USAGE: &str = "\
psinode-rs <database> [options]

  A psibase node that syncs a chain from the given peers, follows it and
  verifies every block. It does not produce blocks and serves no HTTP.

Options:
  -p, --producer <name>             must be empty (this node does not produce)
  -l, --listen <path>               unix socket for GET /native/admin/status
      --peer <url>                  peer to stay connected to (repeatable):
                                    a unix socket path, host:port or http://host:port
      --database-sync <mode>        none (default), flush or full
      --database-max-size <bytes>   0 (default): no limit
      --database-min-free-space <bytes>
      --log-level <level>           error, warning, info (default), debug, trace
      --status-interval <seconds>   status line on stdout (default 1, 0: off)
      --dump-state <file>           write the state at the stored head and exit
      --dump-dbs <n,n,...>          databases to dump (default 0,2)
      --artifacts <dir>             compiled services (default <database>/native-aot-rs)
      --reconnect-seconds <n>       base reconnect delay (default 30)
      --stop-at-block <n>           stop cleanly at this head (tests)
  -h, --help
  -V, --version
";

#[derive(Debug, Clone)]
pub struct Options {
    pub database: PathBuf,
    pub producer: String,
    pub listen: Option<PathBuf>,
    pub peers: Vec<String>,
    pub database_sync: Durability,
    pub database_max_size: u64,
    pub database_min_free_space: u64,
    pub log_level: log::LevelFilter,
    pub status_interval: u64,
    pub dump_state: Option<PathBuf>,
    pub dump_dbs: Vec<u32>,
    /// `None`: compiled services are not kept on disk.
    pub artifacts: Option<PathBuf>,
    pub reconnect_seconds: u64,
    pub stop_at_block: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Box<OptionsEq>),
    Help,
    Version,
}

/// [`Options`] behind a comparison by text, so that [`Parsed`] can be
/// compared in tests.
#[derive(Debug)]
pub struct OptionsEq(pub Options);
impl PartialEq for OptionsEq {
    fn eq(&self, other: &Self) -> bool {
        format!("{:?}", self.0) == format!("{:?}", other.0)
    }
}
impl Eq for OptionsEq {}

fn number(name: &str, value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("the argument ('{value}') for option '--{name}' is invalid"))
}

pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Parsed, String> {
    let mut database: Option<PathBuf> = None;
    let mut options = Options {
        database: PathBuf::new(),
        producer: String::new(),
        listen: None,
        peers: Vec::new(),
        database_sync: Durability::None,
        database_max_size: 0,
        database_min_free_space: 1 << 30,
        log_level: log::LevelFilter::Info,
        status_interval: 1,
        dump_state: None,
        dump_dbs: vec![0, 2],
        artifacts: None,
        reconnect_seconds: 30,
        stop_at_block: None,
    };
    let mut artifacts: Option<String> = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        // `--name=value` and `--name value`
        let (name, mut inline) = match arg.strip_prefix("--") {
            Some(rest) => match rest.split_once('=') {
                Some((name, value)) => (name.to_string(), Some(value.to_string())),
                None => (rest.to_string(), None),
            },
            None => match arg.as_str() {
                "-p" => ("producer".to_string(), None),
                "-l" => ("listen".to_string(), None),
                "-h" => ("help".to_string(), None),
                "-V" => ("version".to_string(), None),
                _ if arg.starts_with('-') && arg.len() > 1 => {
                    return Err(format!("unrecognised option '{arg}'"));
                }
                _ => {
                    if database.is_some() {
                        return Err(format!("too many positional options: '{arg}'"));
                    }
                    database = Some(PathBuf::from(arg));
                    continue;
                }
            },
        };
        let mut value = |name: &str| -> Result<String, String> {
            match inline.take() {
                Some(value) => Ok(value),
                None => args
                    .next()
                    .ok_or_else(|| format!("the required argument for option '--{name}' is missing")),
            }
        };
        match name.as_str() {
            "help" => return Ok(Parsed::Help),
            "version" => return Ok(Parsed::Version),
            "producer" => options.producer = value("producer")?,
            "listen" => options.listen = Some(PathBuf::from(value("listen")?)),
            "peer" => options.peers.push(value("peer")?),
            "database-sync" => {
                options.database_sync = match value("database-sync")?.as_str() {
                    "none" => Durability::None,
                    "flush" => Durability::Flush,
                    "full" => Durability::Full,
                    other => return Err(format!("Unknown database-sync: {other}")),
                }
            }
            "database-max-size" => {
                options.database_max_size = number("database-max-size", &value("database-max-size")?)?
            }
            "database-min-free-space" => {
                options.database_min_free_space =
                    number("database-min-free-space", &value("database-min-free-space")?)?
            }
            "log-level" => {
                let text = value("log-level")?;
                options.log_level = crate::logger::parse_level(&text)
                    .ok_or_else(|| format!("the argument ('{text}') for option '--log-level' is invalid"))?
            }
            "status-interval" => {
                options.status_interval = number("status-interval", &value("status-interval")?)?
            }
            "dump-state" => options.dump_state = Some(PathBuf::from(value("dump-state")?)),
            "dump-dbs" => {
                let text = value("dump-dbs")?;
                options.dump_dbs = text
                    .split(',')
                    .map(|n| n.parse::<u32>())
                    .collect::<Result<Vec<u32>, _>>()
                    .map_err(|_| format!("the argument ('{text}') for option '--dump-dbs' is invalid"))?
            }
            "artifacts" => artifacts = Some(value("artifacts")?),
            "reconnect-seconds" => {
                options.reconnect_seconds = number("reconnect-seconds", &value("reconnect-seconds")?)?
            }
            "stop-at-block" => {
                options.stop_at_block = Some(number("stop-at-block", &value("stop-at-block")?)? as u32)
            }
            other => return Err(format!("unrecognised option '--{other}'")),
        }
    }
    let Some(database) = database else {
        return Err("the option '--database' is required but missing".to_string());
    };
    if !options.producer.is_empty() {
        return Err(format!(
            "--producer {}: this node does not produce blocks; leave the name empty",
            options.producer
        ));
    }
    if let Some(listen) = &options.listen {
        let text = listen.to_string_lossy();
        if !text.contains('/') {
            return Err(format!(
                "--listen {text}: only a unix socket path (containing '/') is supported"
            ));
        }
    }
    options.artifacts = match artifacts.as_deref() {
        Some("none") => None,
        Some(dir) => Some(PathBuf::from(dir)),
        None => Some(database.join("native-aot-rs")),
    };
    options.database = database;
    Ok(Parsed::Run(Box::new(OptionsEq(options))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Options, String> {
        match parse(args.iter().map(|s| s.to_string()))? {
            Parsed::Run(options) => Ok(options.0),
            other => Err(format!("{other:?}")),
        }
    }

    #[test]
    fn the_cpp_forms() {
        let o = run(&["db", "-l", "db/socket", "--peer", "/tmp/a/socket", "--peer=localhost:8080", "--database-sync", "flush"]).unwrap();
        assert_eq!(o.database, PathBuf::from("db"));
        assert_eq!(o.listen, Some(PathBuf::from("db/socket")));
        assert_eq!(o.peers, vec!["/tmp/a/socket", "localhost:8080"]);
        assert_eq!(o.database_sync, Durability::Flush);
        assert_eq!(o.artifacts, Some(PathBuf::from("db/native-aot-rs")));
        assert_eq!(parse(["-h".to_string()]), Ok(Parsed::Help));
        assert_eq!(parse(["db".to_string(), "--version".to_string()]), Ok(Parsed::Version));
    }

    #[test]
    fn refusals() {
        assert!(run(&[]).unwrap_err().contains("--database"));
        assert!(run(&["db", "-p", "prod"]).unwrap_err().contains("does not produce"));
        assert!(run(&["db", "-p", ""]).is_ok());
        assert!(run(&["db", "--listen", "8080"]).unwrap_err().contains("unix socket"));
        assert!(run(&["db", "--nonsense"]).unwrap_err().contains("unrecognised"));
        assert!(run(&["db", "--peer"]).unwrap_err().contains("missing"));
        assert!(run(&["db", "other"]).unwrap_err().contains("too many"));
        assert!(run(&["db", "--database-sync", "maybe"]).is_err());
        assert_eq!(run(&["db", "--artifacts", "none"]).unwrap().artifacts, None);
    }
}
