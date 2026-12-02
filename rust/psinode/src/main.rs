//! `psinode-rs <database> [options]`: reads the command line and the
//! config file as the C++ `psinode` does and, for now, prints the
//! configuration a node would run with instead of running one
//! (`psinode::run`).
//!
//! As in the C++: `--help` and `--version` print to standard error and
//! exit with status 1; so does an error.

use psinode::options::{self, Environment, Outcome};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let env = match Environment::of_process() {
        Ok(env) => env,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // Must run before the config file is read: it may use these (C++ main).
    std::env::set_var("PREFIX", &env.prefix);
    std::env::set_var("PSIBASE_DATADIR", env.prefix.join("share").join("psibase"));
    match options::parse(&args, &env) {
        Outcome::Help => {
            eprint!("{}", options::help_text());
            ExitCode::FAILURE
        }
        Outcome::Version => {
            eprint!("{}", options::version_text());
            ExitCode::FAILURE
        }
        Outcome::Error(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
        Outcome::Run(options) => {
            let vm_engine = std::env::var("PSIBASE_VM_ENGINE").ok();
            let debug = std::env::var("PSIBASE_DEBUG_SERVICES").ok();
            let result = psinode::run::prepare(&options, &env.current_dir, vm_engine.as_deref(), debug.as_deref())
                .and_then(|startup| psinode::run::run(&options, &startup));
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    // The C++ logs this as an error (if a logger is
                    // configured by then) and exits with status 1.
                    eprintln!("{message}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}
