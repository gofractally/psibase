//! The command.
//!
//! `app-build plan [<project>]` reads the project's `app.toml` and prints
//! what it comes to; nothing is compiled. `app-build build <project>
//! <built> <target> <cargo-psibase>` compiles the app's Rust services.
//! `app-build layout <project> <built> <folder>` makes the folder to
//! deploy from parts that are built.

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: app-build plan [<project>]
       app-build build <project> <built> <target> <cargo-psibase>
       app-build layout <project> <built> <folder>

  plan    read the project's app.toml and print every part, where its source
          is, which file of the folder to deploy it becomes, and the
          psibase.json the build writes. Nothing is compiled.
  build   compile the app's parts. So far: Rust services, each by
          <cargo-psibase> (the program, by its path) run in the crate's own
          folder, so that the crate's own cargo settings are read. <target>
          is cargo's target folder; it may be one folder for many apps.
          Each module and its schema are copied into <built>, named by the
          part's kind (service.wasm, service.schema.json, query.wasm, ...).
          cargo-psibase writes the schema with the tester: it finds it as
          it always does (CARGO_PSIBASE_PSITEST, or psitest beside it).
  layout  make <folder>, the folder to deploy, from the modules in <built>
          (a file for each part the app has: service.wasm and
          service.schema.json, query.wasm and its schema, plugin.wasm,
          cli.wasm), the pages where their own build left them, and the
          project's profile.json, terms-of-service.md and appstore/.
          psibase.json is written from the description. <folder> must not
          exist yet. Nothing is compiled.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["plan"] => plan("."),
        ["plan", project] => plan(project),
        ["build", project, built, target, builder] => build(project, built, target, builder),
        ["layout", project, built, folder] => layout(project, built, folder),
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

fn build(project: &str, built: &str, target: &str, builder: &str) -> Result<(), String> {
    let app = read(project)?;
    let said = app_build::build(
        Path::new(project),
        &app,
        Path::new(built),
        Path::new(target),
        Path::new(builder),
    )?;
    for line in said {
        println!("{line}");
    }
    Ok(())
}

fn layout(project: &str, built: &str, folder: &str) -> Result<(), String> {
    let app = read(project)?;
    let files = app_build::layout(
        Path::new(project),
        &app,
        Path::new(built),
        Path::new(folder),
    )?;
    for file in files {
        println!("{}/{file}", folder.trim_end_matches('/'));
    }
    Ok(())
}
