//! What a psibase source tree gives the build of a C++ service: the kit.
//!
//! A C++ service is compiled against psibase's service library, and that
//! library is compiled from its sources by this build: nothing of it is
//! taken ready-made. WHICH FILES THAT IS is said once, as plain data, in
//! the tree itself ([`DESCRIPTION`]): psibase's own header folders, the
//! interface headers of the base services, where PSIO is and at which
//! commit, which Boost, and the libraries with their sources. How they
//! are compiled is not in it: the options are [`crate::cpp`]'s.
//!
//! The tree is NAMED by whoever builds, never looked for. Inside psibase's
//! own tree it is the tree; for an app elsewhere, the folder that app pins
//! psibase in.
//!
//! Two things of the kit are not in the tree's own files, and each is
//! held to what the description says before anything is compiled:
//! PSIO, which is at its pinned commit and unchanged or the build stops
//! ([`psio_is_at_its_pin`]; nothing is fetched here), and Boost, whose
//! folder is given and whose version is read ([`boost_is`]).

use std::path::{Path, PathBuf};
use std::process::Command;
use toml_edit::{ImDocument, Item, TableLike};

/// The kit's description, in a psibase source tree.
pub const DESCRIPTION: &str = "libraries/psibase/kit.toml";

/// What a psibase source tree gives, as its description says it. Every
/// path is from the root of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// psibase's own header folders.
    pub headers: Vec<String>,
    /// The header folders of the base services' interfaces.
    pub services: Vec<String>,
    pub psio: Psio,
    /// Boost's version, as `1.81`.
    pub boost: String,
    /// The libraries, in the order written.
    pub libraries: Vec<Made>,
}

/// PSIO in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Psio {
    pub folder: String,
    /// The commit the tree pins: forty hex digits.
    pub commit: String,
    /// Its header folders, within `folder`.
    pub headers: Vec<String>,
}

/// One static library, `lib<name>.a`, made of the sources named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub name: String,
    /// Its sources are compiled with every header folder of the kit.
    pub headers: bool,
    /// What its sources are told besides (`-D<each>`).
    pub defines: Vec<String>,
    pub sources: Vec<String>,
    /// Sources of the tree's library of this name that are not compiled
    /// here.
    pub left_out: Vec<String>,
    /// A library of the toolchain that this one is a changed copy of.
    pub changes: Option<Changes>,
}

/// A library of the toolchain, and the member that is taken out of the
/// copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// Its file name in the toolchain's library folder: `libc.a`.
    pub library: String,
    pub without: String,
}

impl Description {
    /// The header folders a source is compiled with, in the order the
    /// compiler is given them: the services', psibase's own, PSIO's,
    /// Boost's. It is the order of the tree's own build.
    pub fn header_folders(&self, tree: &Path, boost: &Path) -> Vec<PathBuf> {
        let psio = tree.join(&self.psio.folder);
        self.services
            .iter()
            .chain(&self.headers)
            .map(|folder| tree.join(folder))
            .chain(self.psio.headers.iter().map(|folder| psio.join(folder)))
            .chain([boost.to_path_buf()])
            .collect()
    }
}

/// Reads the kit's description in the psibase source tree `tree`, and
/// holds it to the tree's files: every folder and source it names is
/// there.
pub fn read(tree: &Path) -> Result<Description, String> {
    let file = tree.join(DESCRIPTION);
    let text = std::fs::read_to_string(&file).map_err(|why| {
        format!(
            "{} is not a psibase source tree this build can use: it has no {DESCRIPTION}, \
             which says what the tree gives the build of a C++ service ({why})",
            tree.display()
        )
    })?;
    Reader { tree, text: &text }.read()
}

struct Reader<'a> {
    tree: &'a Path,
    text: &'a str,
}

type Line = Option<usize>;

impl Reader<'_> {
    fn fault<T>(&self, line: Line, text: impl AsRef<str>) -> Result<T, String> {
        Err(match line {
            Some(line) => format!("{DESCRIPTION} line {line}: {}", text.as_ref()),
            None => format!("{DESCRIPTION}: {}", text.as_ref()),
        })
    }

    fn line_at(&self, offset: usize) -> usize {
        self.text[..offset].matches('\n').count() + 1
    }

    fn line_of(&self, table: &dyn TableLike, key: &str) -> Line {
        let (key, item) = table.get_key_value(key)?;
        let span = key.span().or_else(|| item.span())?;
        Some(self.line_at(span.start))
    }

    fn read(&self) -> Result<Description, String> {
        let doc = match ImDocument::parse(self.text) {
            Ok(doc) => doc,
            Err(error) => {
                let line = error.span().map(|span| self.line_at(span.start));
                let said = error.message().lines().collect::<Vec<_>>().join("; ");
                return self.fault(line, format!("this is not TOML ({said})"));
            }
        };
        let root = doc.as_table();
        let (mut headers, mut services, mut psio, mut boost) = (None, None, None, None);
        let mut libraries: Vec<Made> = Vec::new();
        for (key, item) in root.iter() {
            let line = self.line_of(root, key);
            match key {
                "headers" => headers = Some(self.folders(item, line, "headers", self.tree)?),
                "services" => services = Some(self.folders(item, line, "services", self.tree)?),
                "psio" => psio = Some(self.psio(item, line)?),
                "boost" => boost = Some(self.boost(item, line)?),
                "library" => {
                    let Some(tables) = item.as_array_of_tables() else {
                        return self.fault(line, "a library is written [[library]]");
                    };
                    for table in tables.iter() {
                        // (each is on its own line: where it begins)
                        let line = table.span().map(|span| self.line_at(span.start)).or(line);
                        let made = self.library(table, line)?;
                        if libraries.iter().any(|other| other.name == made.name) {
                            return self.fault(
                                line,
                                format!("the library `{}` is written twice", made.name),
                            );
                        }
                        libraries.push(made);
                    }
                }
                other => {
                    return self.fault(
                        line,
                        format!(
                            "`{other}` is not something the kit says. What it says: headers, \
                             services, [psio], [boost], [[library]]"
                        ),
                    )
                }
            }
        }
        Ok(Description {
            headers: self.said(headers, "headers")?,
            services: self.said(services, "services")?,
            psio: self.said(psio, "[psio]")?,
            boost: self.said(boost, "[boost]")?,
            libraries,
        })
    }

    fn said<T>(&self, value: Option<T>, what: &str) -> Result<T, String> {
        match value {
            Some(value) => Ok(value),
            None => self.fault(None, format!("it does not say `{what}`")),
        }
    }

    /// A path of the tree as written: from its root, never out of it.
    fn path(&self, item: &Item, line: Line, what: &str) -> Result<String, String> {
        let inside = |text: &str| {
            !text.is_empty()
                && text
                    .split('/')
                    .all(|name| !name.is_empty() && name != "." && name != "..")
        };
        match item.as_str() {
            Some(text) if inside(text) => Ok(text.to_string()),
            Some(text) => self.fault(
                line,
                format!("{what} names `{text}`, which is not a path from the root of the tree"),
            ),
            None => self.fault(line, format!("{what} is a path in quotes")),
        }
    }

    fn strings(&self, item: &Item, line: Line, what: &str) -> Result<Vec<String>, String> {
        let Some(array) = item.as_array() else {
            return self.fault(line, format!("{what} is a list: [\"...\", \"...\"]"));
        };
        let mut all = Vec::new();
        for value in array.iter() {
            match value.as_str() {
                Some(text) if !text.is_empty() => all.push(text.to_string()),
                _ => return self.fault(line, format!("{what} is a list of names in quotes")),
            }
        }
        Ok(all)
    }

    /// A list of paths, each of which is there under `under`.
    fn paths(
        &self,
        item: &Item,
        line: Line,
        what: &str,
        under: &Path,
        folders: bool,
    ) -> Result<Vec<String>, String> {
        let all = self.strings(item, line, what)?;
        for text in &all {
            let inside = text
                .split('/')
                .all(|name| !name.is_empty() && name != "." && name != "..");
            if !inside {
                return self.fault(
                    line,
                    format!("{what} names `{text}`, which is not a path from the root of the tree"),
                );
            }
            let there = under.join(text);
            if folders && !there.is_dir() {
                return self.fault(
                    line,
                    format!("{what} names the folder `{text}`, which is not in the tree"),
                );
            }
            if !folders && !there.is_file() {
                return self.fault(
                    line,
                    format!("{what} names the file `{text}`, which is not in the tree"),
                );
            }
        }
        Ok(all)
    }

    fn folders(
        &self,
        item: &Item,
        line: Line,
        what: &str,
        under: &Path,
    ) -> Result<Vec<String>, String> {
        self.paths(item, line, what, under, true)
    }

    fn psio(&self, item: &Item, line: Line) -> Result<Psio, String> {
        let Some(table) = item.as_table_like() else {
            return self.fault(line, "[psio] is a table");
        };
        let (mut folder, mut commit, mut headers) = (None, None, None);
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match key {
                "folder" => folder = Some(self.path(value, line, "[psio] folder")?),
                "commit" => match value.as_str() {
                    Some(text)
                        if text.len() == 40
                            && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) =>
                    {
                        commit = Some(text.to_string())
                    }
                    _ => {
                        return self.fault(
                            line,
                            "[psio] commit is the whole name of a commit: forty digits, 0 to f",
                        )
                    }
                },
                // (held to PSIO's own files where they are used: PSIO is
                // not a file of this tree)
                "headers" => headers = Some(self.strings(value, line, "[psio] headers")?),
                other => {
                    return self.fault(
                        line,
                        format!("[psio] has no key `{other}`. Its keys: folder, commit, headers"),
                    )
                }
            }
        }
        match (folder, commit, headers) {
            (Some(folder), Some(commit), Some(headers)) => Ok(Psio {
                folder,
                commit,
                headers,
            }),
            _ => self.fault(line, "[psio] says all of: folder, commit, headers"),
        }
    }

    fn boost(&self, item: &Item, line: Line) -> Result<String, String> {
        let Some(table) = item.as_table_like() else {
            return self.fault(line, "[boost] is a table");
        };
        let mut version = None;
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match (key, value.as_str()) {
                ("version", Some(text))
                    if text.split('.').count() == 2
                        && text
                            .split('.')
                            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) =>
                {
                    version = Some(text.to_string())
                }
                ("version", _) => {
                    return self.fault(line, "[boost] version is two numbers: version = \"1.81\"")
                }
                (other, _) => {
                    return self.fault(
                        line,
                        format!("[boost] has no key `{other}`. Its key: version"),
                    )
                }
            }
        }
        match version {
            Some(version) => Ok(version),
            None => self.fault(line, "[boost] says its version: version = \"1.81\""),
        }
    }

    fn library(&self, table: &dyn TableLike, line: Line) -> Result<Made, String> {
        let mut made = Made {
            name: String::new(),
            headers: false,
            defines: Vec::new(),
            sources: Vec::new(),
            left_out: Vec::new(),
            changes: None,
        };
        let (mut changes, mut without) = (None, None);
        for (key, value) in table.iter() {
            let line = self.line_of(table, key).or(line);
            match key {
                "name" => match value.as_str() {
                    Some(text) if names_a_library(text) => made.name = text.to_string(),
                    _ => {
                        return self.fault(
                            line,
                            "a library's name is in quotes, and names a file: \"psibase\"",
                        )
                    }
                },
                "headers" => match value.as_bool() {
                    Some(given) => made.headers = given,
                    None => return self.fault(line, "`headers` is true or false"),
                },
                "defines" => made.defines = self.strings(value, line, "defines")?,
                "sources" => {
                    made.sources = self.paths(value, line, "sources", self.tree, false)?;
                    if let Some(other) = made
                        .sources
                        .iter()
                        .find(|source| !source.ends_with(".cpp") && !source.ends_with(".c"))
                    {
                        return self.fault(
                            line,
                            format!(
                                "sources names `{other}`, which is neither a .cpp nor a .c file"
                            ),
                        );
                    }
                }
                "left-out" => {
                    made.left_out = self.paths(value, line, "left-out", self.tree, false)?
                }
                "changes" => {
                    match value.as_str() {
                        Some(text) if names_a_library(text) => changes = Some(text.to_string()),
                        _ => return self.fault(
                            line,
                            "`changes` is the file name of a library of the toolchain: \"libc.a\"",
                        ),
                    }
                }
                "without" => match value.as_str() {
                    Some(text) if names_a_library(text) => without = Some(text.to_string()),
                    _ => {
                        return self.fault(
                            line,
                            "`without` is the name of a member of that library: \"dlmalloc.o\"",
                        )
                    }
                },
                other => {
                    return self.fault(
                        line,
                        format!(
                            "a library has no key `{other}`. Its keys: name, headers, defines, \
                             sources, left-out, changes, without"
                        ),
                    )
                }
            }
        }
        if made.name.is_empty() {
            return self.fault(line, "a library says its name: name = \"psibase\"");
        }
        if made.sources.is_empty() {
            return self.fault(line, format!("the library `{}` names no source", made.name));
        }
        made.changes = match (changes, without) {
            (Some(library), Some(without)) => Some(Changes { library, without }),
            (None, None) => None,
            _ => {
                return self.fault(
                    line,
                    format!(
                        "the library `{}` says one of `changes` and `without`: a changed copy \
                         of a library of the toolchain says both, which library and which \
                         member is taken out",
                        made.name
                    ),
                )
            }
        };
        Ok(made)
    }
}

/// What can be a file's name here: no stroke, and not a step up.
fn names_a_library(text: &str) -> bool {
    !text.is_empty() && !text.contains('/') && text != "." && text != ".."
}

/// PSIO is at the commit the tree pins, with no file of it changed: else
/// the build stops and names the pin. Nothing is fetched and nothing is
/// checked out here; `git` is asked what is there.
pub fn psio_is_at_its_pin(tree: &Path, kit: &Description) -> Result<(), String> {
    let folder = tree.join(&kit.psio.folder);
    let pin = &kit.psio.commit;
    let stop = |what: String| {
        format!(
            "PSIO is not at its pin: {what}. psibase pins the commit {pin} of PSIO, in {} \
             ({DESCRIPTION}). Check that commit out there; this build fetches nothing",
            kit.psio.folder
        )
    };
    let ask = |args: &[&str]| -> Result<String, String> {
        let said = Command::new("git")
            .arg("-C")
            .arg(&folder)
            .args(args)
            .output()
            .map_err(|why| stop(format!("git could not be run ({why})")))?;
        if !said.status.success() {
            return Err(stop(format!(
                "{} is not a git repository that can be asked",
                folder.display()
            )));
        }
        Ok(String::from_utf8_lossy(&said.stdout).trim().to_string())
    };
    if !folder.is_dir() {
        return Err(stop(format!("{} is not there", folder.display())));
    }
    // (the folder itself, and not a repository above it)
    let top = ask(&["rev-parse", "--show-prefix"])?;
    if !top.is_empty() {
        return Err(stop(format!(
            "{} is not a git repository of its own",
            folder.display()
        )));
    }
    let head = ask(&["rev-parse", "HEAD"])?;
    if head != *pin {
        return Err(stop(format!("{} is at {head}", folder.display())));
    }
    let changed = ask(&["status", "--porcelain", "--untracked-files=no"])?;
    if let Some(first) = changed.lines().next() {
        return Err(stop(format!(
            "{} is at that commit with files changed (the first: {})",
            folder.display(),
            first.trim()
        )));
    }
    for headers in &kit.psio.headers {
        if !folder.join(headers).is_dir() {
            return Err(format!(
                "{DESCRIPTION}: [psio] headers names the folder `{headers}`, which is not in {}",
                folder.display()
            ));
        }
    }
    Ok(())
}

/// The file of an unpacked Boost that says its version.
pub const BOOST_VERSION_FILE: &str = "boost/version.hpp";

/// `folder` holds the headers of the Boost the kit says: its own file
/// says so. The folder is given, never looked for.
pub fn boost_is(folder: &Path, kit: &Description) -> Result<(), String> {
    let wanted = kit.boost.replace('.', "_");
    let text = std::fs::read_to_string(folder.join(BOOST_VERSION_FILE)).map_err(|why| {
        format!(
            "{} does not hold Boost's headers: {BOOST_VERSION_FILE} is not there ({why}). \
             Name the folder of an unpacked Boost {} that holds the folder `boost`",
            folder.display(),
            kit.boost
        )
    })?;
    // #define BOOST_LIB_VERSION "1_81"
    let found = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("#define BOOST_LIB_VERSION"))
        .find_map(|rest| rest.trim().strip_prefix('"')?.strip_suffix('"'));
    match found {
        Some(version) if version == wanted => Ok(()),
        Some(version) => Err(format!(
            "{} holds Boost {}, and psibase is built with Boost {} ({DESCRIPTION}). Name the \
             folder of that one",
            folder.display(),
            version.replace('_', "."),
            kit.boost
        )),
        None => Err(format!(
            "{}/{BOOST_VERSION_FILE} does not say which Boost it is (no BOOST_LIB_VERSION)",
            folder.display()
        )),
    }
}
