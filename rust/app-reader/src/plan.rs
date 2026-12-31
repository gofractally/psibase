//! What a description comes to, in words: every part, what it is written
//! in, where its source is and which file of the folder it becomes; the
//! libraries; where the pages come from; what is carried as it is; what
//! the app needs on the chain; its install steps; what a build refuses
//! that the reader, which is given names and no bytes, cannot; and the
//! `psibase.json` the build writes.

use crate::{manifest, shown, App, Language, Made, Origin, Role};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The plan of `app`, as text for a person.
pub fn plan(app: &App) -> String {
    let mut out = String::new();
    let mut say = |name: &str, text: String| {
        out.push_str(&format!("{name:<10}{}\n", shown(&text)));
    };
    match (&app.account, &app.name) {
        (Some(account), Some(name)) => say(
            "app",
            format!("the account {account}; the project is named {name}"),
        ),
        (Some(account), None) => say("app", format!("the account {account}")),
        (None, _) => say("app", "no account of its own (pages only)".to_string()),
    }

    for unit in &app.units {
        let name = unit.role.table();
        match &unit.language {
            Language::Rust { package } => say(
                &name,
                format!("Rust: the crate {package}, in {}/", unit.source),
            ),
            Language::Cpp { sources } => {
                say(&name, format!("C++: {}", sources.join(", ")));
                let own = match &unit.own_headers {
                    Some(folder) => format!(" and the app's own {folder}/"),
                    None => String::new(),
                };
                say("", format!("given unasked: psibase's library{own}"));
                if !unit.uses.is_empty() {
                    say("", format!("uses: {}", unit.uses.join(", ")));
                }
                if let Some(bytes) = unit.stack_size {
                    say("", format!("stack: {bytes} bytes"));
                }
            }
        }
        let file = app.file(unit.role);
        let becomes = match app.set_as(unit.role) {
            Some(account) => format!(
                "{file} (the code of {account}), with {} beside it",
                schema_file(&file)
            ),
            None if unit.role == Role::NodeLocal => {
                format!("{file} (runs on a node; a deploy never installs it)")
            }
            None => format!("{file} (compressed)"),
        };
        say("", format!("becomes {becomes}"));
    }

    if let Some(pages) = &app.pages {
        let mut name = "pages";
        if let Some(source) = &pages.source {
            say(name, format!("{source}/, as it is, becomes site/"));
            name = "";
        }
        if let (Some(entry), Some(shell)) = (&pages.entry, pages.shell()) {
            say(
                name,
                format!("bundled from {entry} by the toolkit; the bundle becomes site/"),
            );
            say("", format!("the bundle's shell: {shell}"));
        }
        for script in &pages.scripts {
            say(
                "",
                format!(
                    "script site/{}, bundled from {} by the toolkit",
                    script.name, script.file
                ),
            );
        }
        let mode = if pages.single_page {
            "yes (site/_spa)"
        } else {
            "no"
        };
        say("", format!("single-page: {mode}"));
        say("", format!("policy (site/_csp): {}", pages.policy));
    }

    for module in &app.modules {
        let nobodys = "(nobody's code: no schema, and psibase.json does not name it)";
        match &module.made {
            Made::Built {
                source,
                language,
                uses,
                stack_size,
                own_headers,
            } => {
                match language {
                    Language::Rust { package } => say(
                        "module",
                        format!("{}: Rust: the crate {package}, in {source}/", module.name),
                    ),
                    Language::Cpp { sources } => {
                        say(
                            "module",
                            format!("{}: C++: {}", module.name, sources.join(", ")),
                        );
                        if let Some(folder) = own_headers {
                            say("", format!("given unasked: the app's own {folder}/"));
                        }
                        if !uses.is_empty() {
                            say("", format!("uses: {}", uses.join(", ")));
                        }
                        if let Some(bytes) = stack_size {
                            say("", format!("stack: {bytes} bytes"));
                        }
                    }
                }
                say("", format!("becomes {} {nobodys}", module.file()));
            }
            Made::Carried { handle, locations } => {
                say(
                    "module",
                    format!("{}: not built here: the file {handle}", module.name),
                );
                for location in locations {
                    say("", format!("to be had from {location}"));
                }
                say("", format!("carried as {} {nobodys}", module.file()));
            }
        }
    }

    for library in &app.libraries {
        let mut users: Vec<String> = library.used_by.iter().map(Role::table).collect();
        users.extend(
            library
                .used_by_modules
                .iter()
                .map(|module| format!("module.{module}")),
        );
        match &library.origin {
            Origin::Project { folder } => say(
                "library",
                format!("{}: the project's own, in {folder}/", library.name),
            ),
            Origin::Outside {
                handle,
                locations,
                include,
                include_as,
                sources,
                defines,
            } => {
                say("library", format!("{}: the archive {handle}", library.name));
                for location in locations {
                    say("", format!("to be had from {location}"));
                }
                let asked = match include_as {
                    Some(name) => format!(", asked for as <{name}/...>"),
                    None => String::new(),
                };
                say("", format!("headers: {include}/{asked}"));
                match sources {
                    Some(files) => say("", format!("sources: {}", files.join(", "))),
                    None => say("", "sources: every .c and .cpp file under src/".to_string()),
                }
                if !defines.is_empty() {
                    say("", format!("defines: {}", defines.join(", ")));
                }
            }
        }
        say("", format!("compiled into: {}", users.join(", ")));
    }

    if !app.carried.is_empty() {
        say(
            "carried",
            format!("as they are: {}", app.carried.join(", ")),
        );
    }
    for dependency in &app.dependencies {
        let by = if dependency.by_build {
            " (written by the build)"
        } else {
            ""
        };
        say(
            "needs",
            format!("{}: {}{by}", dependency.account, dependency.reason),
        );
    }
    for step in &app.install {
        let with = if step.arguments.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = step
                .arguments
                .iter()
                .map(|(name, _)| name.as_str())
                .collect();
            format!(", with {}", names.join(", "))
        };
        say(
            "install",
            format!("sends {} to {}{with}", step.method, step.service),
        );
    }

    // What is a build's to refuse: it has the bytes, the reader has not.
    let mut refused: Vec<String> = Vec::new();
    if !app.code().is_empty() {
        refused.push(
            "a code file's schema names another account than the one the file is the code of"
                .to_string(),
        );
    }
    if let Some(source) = app.pages.as_ref().and_then(|pages| pages.source.as_ref()) {
        refused.push(format!(
            "a compiled file (.wasm) is among the source of the pages ({source}/): build it as [module.NAME], or name it by its handle"
        ));
    }
    if !app.modules.is_empty() {
        let files: Vec<String> = app.modules.iter().map(|module| module.file()).collect();
        refused.push(format!(
            "the pages hold a file of the name a module becomes ({})",
            files.join(", ")
        ));
    }
    if let Some(pages) = app.pages.as_ref().filter(|pages| !pages.scripts.is_empty()) {
        let names: Vec<String> = pages
            .scripts
            .iter()
            .map(|script| format!("site/{}", script.name))
            .collect();
        refused.push(format!(
            "the pages hold a file of the name a script becomes ({})",
            names.join(", ")
        ));
    }
    if !refused.is_empty() {
        say(
            "a build",
            "stops before the folder is made where:".to_string(),
        );
        for what in refused {
            say("", what);
        }
    }

    out.push_str("\npsibase.json, as the build writes it:\n");
    out.push_str(&manifest(app));
    out
}

/// The schema of a code file is the file beside it.
pub fn schema_file(wasm: &str) -> String {
    format!("{}.schema.json", wasm.trim_end_matches(".wasm"))
}
