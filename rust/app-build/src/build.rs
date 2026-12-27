//! Compiling the parts.
//!
//! So far one kind of part is compiled: a service written in Rust whose
//! module a deploy sets as an account's code (a service, a query service,
//! an index service, a validating service). An app with any other part
//! to compile is refused before anything is run.
//!
//! A Rust service is built by `cargo-psibase`, which compiles the crate
//! and makes the service's module and its schema from it; nothing of that
//! is done again here. What this command adds is where it is run and what
//! it is told ([`steps`]):
//!
//! ```text
//! in <project>/<the part's source>:
//!     <cargo-psibase> build -p <the crate's name> --target-dir <target>
//! ```
//!
//! IT IS RUN IN THE CRATE'S OWN FOLDER, on purpose. Cargo reads a crate's
//! settings (`.cargo/config.toml`, and with rustup the compiler a
//! `rust-toolchain.toml` names) from the folder it is started in and the
//! folders above it, never from the folder of a manifest it is pointed
//! at. A service that sets the size of its stack there is another module
//! when it is built from anywhere else.
//!
//! `<target>` is cargo's target folder. It is outside the crate's folder
//! and may be one folder for many apps: crates two of them share are then
//! compiled once.
//!
//! The module and the schema are then copied to the folder of what is
//! built, under the name of the part's kind ([`Role::built`]).

use crate::plan::schema_file;
use crate::{App, Language, Role};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// One run of the builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub role: Role,
    /// The folder the builder is run in: the crate's own.
    pub folder: PathBuf,
    pub program: PathBuf,
    pub args: Vec<String>,
    /// The module the builder leaves, and the schema beside it.
    pub module: PathBuf,
    pub schema: PathBuf,
}

/// What [`build`] runs for the app, in the order of its parts. `builder`
/// is the `cargo-psibase` to run. A path that is not whole is made whole
/// here, from the folder this program was started in: the builder is run
/// in another.
pub fn steps(
    project: &Path,
    app: &App,
    target: &Path,
    builder: &Path,
) -> Result<Vec<Step>, String> {
    let not_yet: Vec<String> = app
        .units
        .iter()
        .filter(|unit| {
            !matches!(unit.language, Language::Rust { .. }) || unit.role.code_of().is_none()
        })
        .map(|unit| format!("[{}]", unit.role.table()))
        .collect();
    if !not_yet.is_empty() {
        return Err(format!(
            "this command compiles Rust services only so far, and the app has {} besides. \
             Nothing was run",
            not_yet.join(", ")
        ));
    }
    if app.units.is_empty() {
        return Err("the app has no part to compile. Nothing was run".to_string());
    }
    let whole =
        |path: &Path| std::path::absolute(path).map_err(|why| format!("{}: {why}", path.display()));
    let (project, target, builder) = (whole(project)?, whole(target)?, whole(builder)?);
    let mut steps = Vec::new();
    for unit in &app.units {
        let Language::Rust { package } = &unit.language else {
            unreachable!("refused above")
        };
        let made = target.join("wasm32-wasip1/release");
        let module = made.join(format!("{package}.wasm"));
        steps.push(Step {
            role: unit.role,
            folder: project.join(&unit.source),
            program: builder.clone(),
            args: vec![
                "build".to_string(),
                "-p".to_string(),
                package.clone(),
                "--target-dir".to_string(),
                target.display().to_string(),
            ],
            schema: module.with_extension("schema.json"),
            module,
        });
    }
    Ok(steps)
}

/// Compiles the app's parts and copies each module, and its schema, into
/// `built` under the name of the part's kind. What was run and what was
/// written, a line each.
pub fn build(
    project: &Path,
    app: &App,
    built: &Path,
    target: &Path,
    builder: &Path,
) -> Result<Vec<String>, String> {
    let steps = steps(project, app, target, builder)?;
    let mut said = Vec::new();
    for step in &steps {
        let table = step.role.table();
        said.push(format!(
            "[{table}] in {}: {} {}",
            step.folder.display(),
            step.program.display(),
            step.args.join(" ")
        ));
        let status = Command::new(&step.program)
            .args(&step.args)
            .current_dir(&step.folder)
            .status()
            .map_err(|why| format!("{} could not be run: {why}", step.program.display()))?;
        if !status.success() {
            return Err(format!(
                "[{table}] was not built: `{} {}`, run in {}, ended with {status}. \
                 What it said is above",
                step.program.display(),
                step.args.join(" "),
                step.folder.display()
            ));
        }
        fs::create_dir_all(built).map_err(|why| format!("{}: {why}", built.display()))?;
        let name = step.role.built();
        for (from, to) in [
            (&step.module, name.clone()),
            (&step.schema, schema_file(&name)),
        ] {
            let to = built.join(to);
            let bytes = fs::copy(from, &to).map_err(|why| {
                format!(
                    "[{table}] was built, and {} is not there ({why})",
                    from.display()
                )
            })?;
            said.push(format!("{}  {bytes} bytes", to.display()));
        }
    }
    Ok(said)
}
