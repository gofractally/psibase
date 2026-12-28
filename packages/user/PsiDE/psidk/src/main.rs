//! Explicit host tools for PsiDE. No path from a downloaded plugin to this process.
mod pside_agent;
mod pside_build;
mod pside_debug;
mod pside_deploy;
mod pside_deps;
mod pside_jobs;
mod pside_local;
mod pside_locate;
mod pside_profile;
mod pside_ui;
mod pside_verify;

use anyhow::{bail, Result};

fn run(words: &[String]) -> Result<()> {
    let Some((verb, args)) = words.split_first() else {
        return pside_local::help();
    };
    match verb.as_str() {
        "help" | "-h" | "--help" => pside_local::help(),
        "test" | "audit" => pside_local::run(verb, args),
        "deploy" => pside_deploy::run(args),
        "deps" => pside_deps::run(&pside_local::defaults(args)),
        "agent" => pside_agent::run(&pside_local::defaults(args)),
        "build" => pside_build::run(&pside_local::defaults(args)),
        "verify" => pside_verify::run(&pside_local::defaults(args)),
        "debug" => pside_debug::run(&pside_local::defaults(args)),
        "locate" => pside_locate::run(&pside_local::defaults(args)),
        "test-ui" | "efficiency" => {
            pside_ui::run(&pside_local::defaults(args), verb == "efficiency")
        }
        _ => bail!("Unknown command {verb:?}. Run psidk help."),
    }
}

fn main() -> Result<()> {
    run(&std::env::args().skip(1).collect::<Vec<_>>())
}
