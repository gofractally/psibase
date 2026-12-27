//! The folder to deploy, made from parts that are ALREADY BUILT (the
//! folder's format: `packages/user/Ipfs/APP.md`). Nothing is compiled here.
//!
//! What is built is given in one folder, a file for each part, named by
//! the part's kind ([`Role::built`]), as [`crate::build`] leaves them:
//!
//! ```text
//! service.wasm   service.schema.json   -> server/service.wasm, server/service.schema.json
//! query.wasm     query.schema.json     -> server/query.wasm, server/query.schema.json
//! index1.wasm    index1.schema.json    -> server/index1.wasm, server/index1.schema.json
//! validate.wasm  validate.schema.json  -> server/validate.wasm, server/validate.schema.json
//! nodelocal.wasm                       -> server/nodelocal.wasm
//! plugin.wasm                          -> client/client-plugin.wasm.br
//! cli.wasm                             -> cli/cli.wasm.br
//! ```
//!
//! Code under `server/` is the module as compiled. The client plugin and
//! the terminal view are compressed with Brotli, as the file store
//! compresses ([`compressed`]). A
//! schema is written in one fixed layout, whatever spacing the build
//! left it in ([`schema_layout`]): the file is in the folder, so its
//! bytes are part of the folder's id.
//!
//! The pages are taken from where their own build left them
//! ([`crate::Pages::built`]), and the site's settings are written beside
//! them from the description: `_csp`, and `_spa` in single-page mode.
//! The project's `profile.json`, `terms-of-service.md` and `appstore/`
//! are copied as they are, and `psibase.json` is written from the
//! description ([`crate::manifest`]).

use crate::plan::schema_file;
use crate::{manifest, App, Role};
use std::fs;
use std::io::Write;
use std::path::Path;

/// Makes the folder `out` of the app described in `project`, from the
/// modules in `built`. `out` must not exist. Nothing is written unless
/// the whole folder can be made. The files written, by their path in
/// the folder, in the order of their names.
pub fn layout(project: &Path, app: &App, built: &Path, out: &Path) -> Result<Vec<String>, String> {
    if out.exists() {
        return Err(format!(
            "{} is there already: the folder to deploy is made new. Name another, or remove \
             that one first",
            out.display()
        ));
    }
    let files = folder(project, app, built)?;
    for (file, bytes) in &files {
        let path = out.join(file);
        let failed = |e: std::io::Error| format!("{} cannot be written ({e})", path.display());
        fs::create_dir_all(path.parent().unwrap_or(out)).map_err(failed)?;
        fs::write(&path, bytes).map_err(failed)?;
    }
    Ok(files.into_iter().map(|(file, _)| file).collect())
}

/// Every file of the folder to deploy: its path in the folder and its
/// bytes, in the order of the paths.
pub fn folder(project: &Path, app: &App, built: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    for unit in &app.units {
        let table = unit.role.table();
        let name = unit.role.built();
        let from = built.join(&name);
        let module = read(&from, &format!("the built [{table}]"))?;
        if !module.starts_with(b"\0asm") {
            return Err(format!(
                "{} is not a WebAssembly module (it does not begin with \\0asm)",
                from.display()
            ));
        }
        let file = unit.role.file();
        match unit.role {
            Role::Plugin | Role::Cli => files.push((file.clone(), compressed(&module))),
            _ => files.push((file.clone(), module)),
        }
        if unit.role.code_of().is_some() {
            let from = built.join(schema_file(&name));
            let schema = read(&from, &format!("the schema of [{table}]"))?;
            let schema = schema_layout(&schema)
                .map_err(|why| format!("{} is not JSON: {why}", from.display()))?;
            files.push((schema_file(&file), schema));
        }
    }

    if let Some(pages) = &app.pages {
        let from = project.join(pages.built());
        if !from.is_dir() {
            return Err(match &pages.build {
                Some(build) => format!(
                    "the pages are not built: {} is not there. Run `{build}` in {}/ first",
                    from.display(),
                    pages.source
                ),
                None => format!("the pages' folder {} is not there", from.display()),
            });
        }
        let first = files.len();
        copy_folder(&from, "site", &mut files)?;
        for setting in ["_csp", "_spa"] {
            if files[first..].iter().any(|(file, _)| file[5..] == *setting) {
                return Err(format!(
                    "the pages hold a file `{setting}`: the site's settings are written from \
                     app.toml ([pages] single-page, [pages.policy]). Take the file out of {}/",
                    pages.built()
                ));
            }
        }
        files.push(("site/_csp".to_string(), pages.policy.clone().into_bytes()));
        if pages.single_page {
            files.push(("site/_spa".to_string(), Vec::new()));
        }
    }

    for name in &app.carried {
        let from = project.join(name);
        if from.is_dir() {
            copy_folder(&from, name, &mut files)?;
        } else {
            files.push((name.clone(), read(&from, "the project's file")?));
        }
    }
    files.push(("psibase.json".to_string(), manifest(app).into_bytes()));
    files.sort();
    Ok(files)
}

/// The quality and the window (as a power of two) of the compressed
/// form: the file store's own, for a file compressed once where it is
/// built (`packages/user/Ipfs/core`, `files_format::BEST` and `WINDOW`).
pub const QUALITY: u32 = 11;
pub const WINDOW: u32 = 22;

/// A module as a client fetches it: one Brotli stream, made as the file
/// store makes the stored form of any file (`files_format::compress`),
/// so that a module has ONE compressed form in the tree, whichever tool
/// made it.
pub fn compressed(module: &[u8]) -> Vec<u8> {
    let mut stream = brotli::CompressorWriter::new(Vec::new(), 1 << 16, QUALITY, WINDOW);
    stream
        .write_all(module)
        .expect("writing to memory does not fail");
    stream.into_inner()
}

/// A schema in the folder's fixed layout: two spaces a level, a member
/// or an element a line, the members in the order they were written, an
/// empty object or list closed where it opens, one line break at the
/// end. Every text and number is copied as the build wrote it; only the
/// spacing between them is made new.
pub fn schema_layout(json: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(json.len() * 3);
    let mut open: Vec<u8> = Vec::new();
    let line = |out: &mut Vec<u8>, depth: usize| {
        out.push(b'\n');
        out.resize(out.len() + 2 * depth, b' ');
    };
    let mut at = 0;
    while at < json.len() {
        let byte = json[at];
        at += 1;
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' => {}
            b'{' | b'[' => {
                let close = if byte == b'{' { b'}' } else { b']' };
                let next = json[at..].iter().position(|b| !b.is_ascii_whitespace());
                out.push(byte);
                match next {
                    Some(next) if json[at + next] == close => {
                        out.push(close);
                        at += next + 1;
                    }
                    _ => {
                        open.push(close);
                        line(&mut out, open.len());
                    }
                }
            }
            b'}' | b']' => {
                if open.pop() != Some(byte) {
                    return Err(format!("a `{}` closes nothing, at byte {at}", byte as char));
                }
                line(&mut out, open.len());
                out.push(byte);
            }
            b',' => {
                out.push(byte);
                line(&mut out, open.len());
            }
            b':' => out.extend(b": "),
            b'"' => {
                let from = at - 1;
                loop {
                    match json.get(at) {
                        None => return Err("a text is not closed".to_string()),
                        Some(b'\\') => at += 2,
                        Some(b'"') => break,
                        Some(_) => at += 1,
                    }
                }
                at += 1;
                out.extend(&json[from..at]);
            }
            _ => {
                let from = at - 1;
                while json
                    .get(at)
                    .is_some_and(|b| !b" \t\n\r{}[],:\"".contains(b))
                {
                    at += 1;
                }
                out.extend(&json[from..at]);
            }
        }
    }
    if !open.is_empty() {
        return Err(format!("{} `{{` or `[` are not closed", open.len()));
    }
    if out.is_empty() {
        return Err("it is empty".to_string());
    }
    out.push(b'\n');
    Ok(out)
}

fn read(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{what} is not there to take: {} ({e})", path.display()))
}

/// Every file of `from`, at any depth, as `<to>/...`, as it is.
fn copy_folder(from: &Path, to: &str, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let cannot = |e: std::io::Error| format!("{} cannot be read ({e})", from.display());
    for entry in fs::read_dir(from).map_err(cannot)? {
        let entry = entry.map_err(cannot)?;
        let name = format!("{to}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &name, files)?;
        } else {
            files.push((name, read(&entry.path(), "a file")?));
        }
    }
    Ok(())
}
