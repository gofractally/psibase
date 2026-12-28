//! The command.
//!
//! `app-build plan [<project>]` reads the project's `app.toml` and prints
//! what it comes to; nothing is compiled. `app-build build <project>
//! <built> <target> <cargo-psibase>` compiles the app's Rust services.
//! `app-build build-cpp <project> <built> [options]` compiles its C++
//! services, with psibase's own library, from places that are each named.
//! `app-build layout <project> <built> <folder>` makes the folder to
//! deploy from parts that are built.

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: app-build plan [<project>]
       app-build build <project> <built> <target> <cargo-psibase>
       app-build build-cpp <project> <built> [--toolchain <folder>]
                 [--psibase <folder>] [--boost <folder>] [--cache <folder>]
                 [--archives <folder>] [--wasm-opt <program> | --not-optimised]
                 [--jobs <number>]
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
  build-cpp
          compile the app's C++ services into <built>: psibase's own
          library from its sources, the sources of each outside library a
          service uses, each service's sources, the link, and the
          optimiser. Every command is printed before it is run. EVERY
          PLACE IS NAMED, by its option or else by its variable, and none
          is looked for: the toolchain's folder, a WASI SDK (--toolchain,
          WASI_SDK_PREFIX); the psibase source tree, with PSIO at its pin
          in external/psio (--psibase, APP_BUILD_PSIBASE); the folder of
          an unpacked Boost that holds `boost` (--boost, APP_BUILD_BOOST);
          the folder in which the compiled library is kept (--cache,
          APP_BUILD_CACHE); Binaryen's wasm-opt, the program itself, never
          the one of PATH (--wasm-opt, APP_BUILD_WASM_OPT). With no
          optimiser named the build refuses, unless --not-optimised is
          said: then it stops after the link, and what it leaves is named
          <kind>.not-optimised.wasm, which is not what a deploy takes.
          A service that uses an outside library ([lib.NAME]) needs one
          place more: the folder that holds the library's archive, as the
          file <name>-<handle>.tar.gz (--archives, APP_BUILD_ARCHIVES);
          the handle is the one its table names, as `psibase files id`
          prints it of the archive. Nothing is fetched: the archive is
          held to that handle and unpacked into <built>/outside/, and
          where it is not there the build says the locations the table
          names. Not built yet: a library that is a folder of the
          project, and an outside library with include-as.
          --jobs says how many compilers may run at one time (unsaid: 1).
  layout  make <folder>, the folder to deploy, from the modules in <built>
          (a file for each part the app has: service.wasm and
          service.schema.json, query.wasm and its schema, plugin.wasm,
          cli.wasm), the pages that are a folder taken as it is ([pages]
          source), and the project's profile.json, terms-of-service.md
          and appstore/. psibase.json is written from the description.
          <folder> must not exist yet. Nothing is compiled, and no
          bundler runs: pages bundled from a file ([pages] entry) are the
          toolkit's to build, and an app that has them is refused here.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["plan"] => plan("."),
        ["plan", project] => plan(project),
        ["build", project, built, target, builder] => build(project, built, target, builder),
        ["build-cpp", project, built, options @ ..] => build_cpp(project, built, options),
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

fn build_cpp(project: &str, built: &str, options: &[&str]) -> Result<(), String> {
    use app_build::cpp_build::{build, environment, places, Given};
    let given = Given::from_words(options)?;
    let app = read(project)?;
    let places = places(&given, &environment)?;
    let made = build(
        Path::new(project),
        &app,
        Path::new(built),
        &places,
        given.jobs.unwrap_or(1),
        &mut |line| println!("{line}"),
    )?;
    for module in made {
        println!("{module}");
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
