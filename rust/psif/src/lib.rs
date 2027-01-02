//! The interface a service's wasm module carries, taken out of it.
//!
//! A module `cargo psibase` builds has a custom section for each part of
//! its service's interface ([`psibase::ModuleInterface`]): `service.psif`
//! (what a caller needs), `table.psif` (its tables) and `query.pqls` (the
//! schema of its packed queries). A file of one of those names is the
//! section's contents byte for byte.
//!
//! Every function here is given bytes and gives bytes or text: none reads
//! a file, a clock or the environment, so the program is the same on a
//! host and as a `wasm32-wasip1` module.

use psibase::{
    ContentsError, ModuleInterface, Psif, PsifError, QuerySchema, ServiceInterface, TablesSchema,
};

pub const USAGE: &str = "\
usage: psif extract <module.wasm> -o <out.psif | out.json>
       psif extract <module.wasm> --table -o <out.psif | out.json>
       psif extract <module.wasm> --query -o <out.pqls | out.json | out.graphql>
       psif extract <module.wasm> -o <directory>/
       psif show <module.wasm | file.psif | file.pqls>
       psif <file.pqls> -o <out.graphql>";

/// Why `psif <file.graphql> -o <out.pqls>` is refused.
pub const NOT_FROM_TEXT: &str = "a compiled query schema cannot be made from GraphQL text: the \
                                 text does not say the wire types of the leaves and arguments, \
                                 the signatures of the fields, or the slots a type hides";

/// A part of a module's interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Service,
    Table,
    Query,
}

impl Part {
    /// The name of the part's custom section, and of its file.
    pub fn section(self) -> &'static str {
        match self {
            Part::Service => ServiceInterface::SECTION,
            Part::Table => TablesSchema::SECTION,
            Part::Query => QuerySchema::SECTION,
        }
    }

    fn what(self) -> &'static str {
        match self {
            Part::Service => "interface",
            Part::Table => "tables",
            Part::Query => "query schema",
        }
    }

    fn endings(self) -> &'static [&'static str] {
        match self {
            Part::Service | Part::Table => &[".psif", ".json"],
            Part::Query => &[".pqls", ".json", ".graphql"],
        }
    }
}

/// What one run is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `psif extract <module> [--table | --query] -o <out>`
    Extract {
        module: String,
        part: Part,
        out: String,
    },
    /// `psif extract <module> -o <directory>/`
    ExtractAll { module: String, directory: String },
    /// `psif show <file>`
    Show { file: String },
    /// `psif <file.pqls> -o <out.graphql>`
    ToGraphql { file: String, out: String },
}

impl Command {
    /// The file the run reads.
    pub fn input(&self) -> &str {
        match self {
            Command::Extract { module, .. } | Command::ExtractAll { module, .. } => module,
            Command::Show { file } | Command::ToGraphql { file, .. } => file,
        }
    }
}

/// What one run gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Bytes for the file named.
    File { name: String, bytes: Vec<u8> },
    /// Files for the directory named, each by its name in it; and the
    /// names of the parts the module does not carry, of which the directory
    /// is to hold no file.
    Directory {
        directory: String,
        files: Vec<(&'static str, Vec<u8>)>,
        absent: Vec<&'static str>,
    },
    /// Text for standard output.
    Text(String),
}

fn extract_command(args: &[&str]) -> Result<Command, String> {
    let (mut module, mut out, mut part) = (None, None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let wrong = match *arg {
            "-o" => {
                let named = args.next().ok_or(USAGE)?;
                out.replace(*named).is_some()
            }
            "--table" => part.replace(Part::Table).is_some(),
            "--query" => part.replace(Part::Query).is_some(),
            option if option.starts_with('-') => true,
            file => module.replace(file).is_some(),
        };
        if wrong {
            return Err(USAGE.to_string());
        }
    }
    let (Some(module), Some(out)) = (module, out) else {
        return Err(USAGE.to_string());
    };
    if out.ends_with('/') {
        return match part {
            None => Ok(Command::ExtractAll {
                module: module.to_string(),
                directory: out.to_string(),
            }),
            Some(part) => Err(format!(
                "{out}: with --{} the output is one file, named {}",
                if part == Part::Table {
                    "table"
                } else {
                    "query"
                },
                part.endings().join(" or ")
            )),
        };
    }
    let part = part.unwrap_or(Part::Service);
    if !part.endings().iter().any(|ending| out.ends_with(ending)) {
        return Err(format!(
            "{out}: the output for a service's {} is named {}{}",
            part.what(),
            part.endings().join(" or "),
            if part == Part::Service {
                ", or is a directory, named with / at its end, for every part"
            } else {
                ""
            }
        ));
    }
    Ok(Command::Extract {
        module: module.to_string(),
        part,
        out: out.to_string(),
    })
}

/// The command in the program's arguments (without the program's name), or
/// what to say of them.
pub fn command(args: &[String]) -> Result<Command, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["extract", rest @ ..] => extract_command(rest),
        ["show", file] => Ok(Command::Show {
            file: file.to_string(),
        }),
        [file, "-o", out] | ["-o", out, file] => {
            if file.ends_with(".pqls") && out.ends_with(".graphql") {
                Ok(Command::ToGraphql {
                    file: file.to_string(),
                    out: out.to_string(),
                })
            } else if file.ends_with(".graphql") && out.ends_with(".pqls") {
                Err(format!("{file}: {NOT_FROM_TEXT}"))
            } else {
                Err(USAGE.to_string())
            }
        }
        _ => Err(USAGE.to_string()),
    }
}

fn in_module(file: &str) -> impl Fn(PsifError) -> String + '_ {
    move |error| match error {
        PsifError::NoSection(section) => {
            format!("{file} carries no interface: it has no custom section named {section}")
        }
        error => format!("{file}: {error}"),
    }
}

fn in_file(file: &str) -> impl Fn(ContentsError) -> String + '_ {
    move |error| format!("{file} {error}")
}

fn is_module(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\0asm")
}

fn line(mut text: String) -> String {
    text.push('\n');
    text
}

fn extracted(module: &[u8], part: Part, out: &str, file: &str) -> Result<Vec<u8>, String> {
    let section = part.section();
    let contents = ModuleInterface::section_of(module, section)
        .map_err(in_module(file))?
        .ok_or_else(|| {
            format!(
                "{file} carries no {}: it has no custom section named {section}",
                part.what()
            )
        })?;
    let wrong = |error| in_module(file)(PsifError::Section(section, error));
    let (json, graphql) = match part {
        Part::Service => {
            let service = ServiceInterface::from_section(contents).map_err(wrong)?;
            (service.to_json(), None)
        }
        Part::Table => {
            let tables = TablesSchema::from_section(contents).map_err(wrong)?;
            (tables.to_json(), None)
        }
        Part::Query => {
            let query = QuerySchema::from_section(contents).map_err(wrong)?;
            (query.to_json(), Some(query.sdl()))
        }
    };
    Ok(match graphql {
        _ if out.ends_with(".json") => line(json).into_bytes(),
        Some(graphql) if out.ends_with(".graphql") => graphql.into_bytes(),
        _ => contents.to_vec(),
    })
}

/// One run: `command` with the bytes of the file it reads. An error is a
/// sentence for standard error.
pub fn run(command: &Command, input: &[u8]) -> Result<Output, String> {
    let file = command.input();
    match command {
        Command::Extract { part, out, .. } => Ok(Output::File {
            name: out.clone(),
            bytes: extracted(input, *part, out, file)?,
        }),
        Command::ExtractAll { directory, .. } => {
            ModuleInterface::from_module(input).map_err(in_module(file))?;
            let mut files = Vec::new();
            let mut absent = Vec::new();
            for section in ModuleInterface::SECTIONS {
                match ModuleInterface::section_of(input, section).map_err(in_module(file))? {
                    Some(contents) => files.push((section, contents.to_vec())),
                    None => absent.push(section),
                }
            }
            Ok(Output::Directory {
                directory: directory.clone(),
                files,
                absent,
            })
        }
        Command::Show { .. } => Ok(Output::Text(line(if is_module(input) {
            ModuleInterface::from_module(input)
                .map_err(in_module(file))?
                .to_json()
        } else if file.ends_with(".pqls") {
            QuerySchema::from_section(input)
                .map_err(in_file(file))?
                .to_json()
        } else {
            Psif::from_section(input).map_err(in_file(file))?.to_json()
        }))),
        Command::ToGraphql { out, .. } => Ok(Output::File {
            name: out.clone(),
            bytes: QuerySchema::from_section(input)
                .map_err(in_file(file))?
                .sdl()
                .into_bytes(),
        }),
    }
}
