//! A command line over the configuration code for the differential tests
//! (`capture/config_check.py`). Not installed.
//!
//! ```text
//! psinode-config-tool apply DATABASE DOCUMENT.json
//!     Rewrites DATABASE/config as the node does when a service writes the
//!     host configuration DOCUMENT ({"host":...,"service":...}).
//! psinode-config-tool add-key DATABASE KEY...
//!     Adds keys (--key values) to the keys of DATABASE/config and rewrites
//!     the file as the node does when a key is added through its admin API.
//! psinode-config-tool check-document DATABASE DOCUMENT.json
//!     Whether the node would accept the document: prints "ok" or the reason.
//! ```

use psinode_options::config::{add_keys, CombinedConfig};
use psinode_options::options::{self, Environment, Outcome};
use std::process::ExitCode;

fn run(args: &[String]) -> Result<String, String> {
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or("missing argument");
    let env = Environment::of_process().map_err(|e| e.to_string())?;
    let database = arg(1)?;
    let root = env.current_dir.join(database);
    let config_path = root.join("config");
    match arg(0)? {
        "apply" | "check-document" => {
            let text = std::fs::read_to_string(arg(2)?).map_err(|e| e.to_string())?;
            let config = CombinedConfig::parse(&text, &root)?;
            if arg(0)? == "check-document" {
                return Ok("ok".into());
            }
            let existing = std::fs::read(&config_path).unwrap_or_default();
            let rewritten = config.rewrite_config_file(&existing)?;
            std::fs::write(&config_path, rewritten).map_err(|e| e.to_string())?;
            Ok(String::new())
        }
        "add-key" => {
            // The keys the node holds: those of its config file
            let options = match options::parse(&[database.to_string()], &env) {
                Outcome::Run(options) => options,
                Outcome::Error(e) => return Err(e),
                _ => return Err("unexpected".into()),
            };
            let existing = std::fs::read(&config_path).unwrap_or_default();
            let (rewritten, added) = add_keys(&existing, &options.keys, &args[2..])?;
            std::fs::write(&config_path, rewritten).map_err(|e| e.to_string())?;
            Ok(added
                .iter()
                .map(psio::json::encode::<psio::json::IJson, psinode_prover::HeldKey>)
                .collect::<Vec<_>>()
                .join("\n"))
        }
        other => Err(format!("unknown command {other}")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
