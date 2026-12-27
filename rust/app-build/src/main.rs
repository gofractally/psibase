//! The command: `app-build plan [<project>]` reads the project's
//! `app.toml` and prints what it comes to. Nothing is compiled.

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: app-build plan [<project>]

  plan    read the project's app.toml and print every part, where its source
          is, which file of the folder to deploy it becomes, and the
          psibase.json the build writes. Nothing is compiled.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["plan"] => plan("."),
        ["plan", project] => plan(project),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn read(project: &str) -> Result<app_build::App, String> {
    app_build::read(Path::new(project)).map_err(|fault| match project.trim_end_matches('/') {
        "." | "" => fault.to_string(),
        project => format!("{project}/{fault}"),
    })
}

fn plan(project: &str) -> Result<(), String> {
    print!("{}", app_build::plan(&read(project)?));
    Ok(())
}
